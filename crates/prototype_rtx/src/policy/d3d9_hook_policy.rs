//! Pure PE32 export/IAT inspection, module-name diagnostics, and D3D9 device-capture policy.
//!
//! Solves D3D9 hook conflicts when overlays or wrapper loaders (Steam `GameOverlayRenderer.dll`,
//! RTSS, OBS, ASI loader / `PrototypeFix` load-order shifts) hook `GetProcAddress`, patch the
//! Export Address Table, or wrap `IDirect3D9` / `IDirect3DDevice9`:
//! - Reads `d3d9.dll`'s (and `dinput8.dll`'s) real in-memory PE Export Directory directly,
//!   immune to `GetProcAddress` hooks.
//! - Reads `prototypeenginef.dll`'s live Import Address Table (IAT) to discover the exact
//!   `Direct3DCreate9` / `Direct3DCreate9Ex` function pointer the game statically calls.
//! - Provides pure device-adoption rules prioritizing real `d3d9.dll` devices over outer COM
//!   wrappers and ignoring 1x1 dummy probe / `NULLREF` devices.

use crate::ffi::seh::seh_try;
use std::ffi::c_void;
use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameA, GetModuleHandleExA, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
    GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};

pub const D3DDEVTYPE_NULLREF: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeExportLookup {
    Found { rva: usize },
    Forwarded { rva: usize },
    OutsideImage { rva: usize },
    NotFound,
    InvalidPe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceAdoptionDecision {
    /// No device captured yet: capture and install all device hooks.
    AdoptInitial,
    /// Previous device was an outer COM wrapper (vtable outside `d3d9.dll`) and the real
    /// `d3d9.dll` device is now available: switch active device and rebind hooks if needed.
    UpgradeToRealD3d9,
    /// A new real `d3d9.dll` device replaced an earlier dummy or previous real device.
    ReplaceDevice,
    /// Keep the existing active device (reason logged for diagnostics).
    KeepExisting(&'static str),
}

#[inline]
fn read_u16_le(buf: &[u8], off: usize) -> Option<u16> {
    let b: [u8; 2] = buf.get(off..off + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(b))
}

#[inline]
fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
    let b: [u8; 4] = buf.get(off..off + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(b))
}

fn read_cstr_ascii(buf: &[u8], rva: usize, max_len: usize) -> Option<&str> {
    let tail = buf.get(rva..)?;
    let limit = tail.len().min(max_len);
    let end = tail[..limit].iter().position(|&b| b == 0)?;
    std::str::from_utf8(&tail[..end]).ok()
}

/// Parses an in-memory mapped PE32 image (`&[u8]` sized to `SizeOfImage`) and looks up an
/// exported function by exact ASCII name, detecting PE forwarders and EAT hooks pointing outside
/// the module image.
pub fn parse_pe32_export_rva(image: &[u8], proc_name: &str) -> PeExportLookup {
    if image.len() < 0x100 || &image[0..2] != b"MZ" {
        return PeExportLookup::InvalidPe;
    }
    let Some(e_lfanew) = read_u32_le(image, 0x3C).map(|v| v as usize) else {
        return PeExportLookup::InvalidPe;
    };
    if e_lfanew.saturating_add(0x78 + 8) > image.len() || &image[e_lfanew..e_lfanew + 4] != b"PE\0\0"
    {
        return PeExportLookup::InvalidPe;
    }
    let opt = e_lfanew + 24;
    let Some(magic) = read_u16_le(image, opt) else {
        return PeExportLookup::InvalidPe;
    };
    if magic != 0x010B {
        // Not PE32 (32-bit x86)
        return PeExportLookup::InvalidPe;
    }
    let Some(size_of_image) = read_u32_le(image, opt + 56).map(|v| v as usize) else {
        return PeExportLookup::InvalidPe;
    };
    let effective_len = image.len().min(size_of_image);
    let Some(exp_rva) = read_u32_le(image, opt + 96).map(|v| v as usize) else {
        return PeExportLookup::InvalidPe;
    };
    let Some(exp_size) = read_u32_le(image, opt + 100).map(|v| v as usize) else {
        return PeExportLookup::InvalidPe;
    };
    if exp_rva == 0 || exp_size < 40 || exp_rva.saturating_add(40) > effective_len {
        return PeExportLookup::NotFound;
    }

    let Some(num_funcs) = read_u32_le(image, exp_rva + 20).map(|v| v as usize) else {
        return PeExportLookup::InvalidPe;
    };
    let Some(num_names) = read_u32_le(image, exp_rva + 24).map(|v| v as usize) else {
        return PeExportLookup::InvalidPe;
    };
    let Some(addr_funcs) = read_u32_le(image, exp_rva + 28).map(|v| v as usize) else {
        return PeExportLookup::InvalidPe;
    };
    let Some(addr_names) = read_u32_le(image, exp_rva + 32).map(|v| v as usize) else {
        return PeExportLookup::InvalidPe;
    };
    let Some(addr_ords) = read_u32_le(image, exp_rva + 36).map(|v| v as usize) else {
        return PeExportLookup::InvalidPe;
    };

    if num_names == 0
        || num_funcs == 0
        || num_names > 65_536
        || addr_names.saturating_add(num_names.saturating_mul(4)) > effective_len
        || addr_ords.saturating_add(num_names.saturating_mul(2)) > effective_len
        || addr_funcs.saturating_add(num_funcs.saturating_mul(4)) > effective_len
    {
        return PeExportLookup::InvalidPe;
    }

    for i in 0..num_names {
        let Some(name_rva) = read_u32_le(image, addr_names + i * 4).map(|v| v as usize) else {
            continue;
        };
        let Some(name) = read_cstr_ascii(image, name_rva, 128) else {
            continue;
        };
        if name == proc_name {
            let Some(ord) = read_u16_le(image, addr_ords + i * 2).map(|v| v as usize) else {
                return PeExportLookup::InvalidPe;
            };
            if ord >= num_funcs {
                return PeExportLookup::InvalidPe;
            }
            let Some(func_rva) = read_u32_le(image, addr_funcs + ord * 4).map(|v| v as usize)
            else {
                return PeExportLookup::InvalidPe;
            };
            if func_rva == 0 {
                return PeExportLookup::NotFound;
            }
            if func_rva >= exp_rva && func_rva < exp_rva.saturating_add(exp_size) {
                return PeExportLookup::Forwarded { rva: func_rva };
            }
            if func_rva >= size_of_image {
                return PeExportLookup::OutsideImage { rva: func_rva };
            }
            return PeExportLookup::Found { rva: func_rva };
        }
    }
    PeExportLookup::NotFound
}

fn parse_pe32_iat_pair(
    image: &[u8],
    dll_name: &str,
    func_name: &str,
) -> Option<(usize, usize)> {
    if image.len() < 0x100 || &image[0..2] != b"MZ" {
        return None;
    }
    let e_lfanew = read_u32_le(image, 0x3C)? as usize;
    if e_lfanew.saturating_add(0x80 + 8) > image.len() || &image[e_lfanew..e_lfanew + 4] != b"PE\0\0"
    {
        return None;
    }
    let opt = e_lfanew + 24;
    if read_u16_le(image, opt)? != 0x010B {
        return None;
    }
    let size_of_image = read_u32_le(image, opt + 56)? as usize;
    let effective_len = image.len().min(size_of_image);
    // DataDirectory[1] = Import Directory at opt + 104
    let imp_rva = read_u32_le(image, opt + 104)? as usize;
    let imp_size = read_u32_le(image, opt + 108)? as usize;
    if imp_rva == 0 || imp_size < 20 || imp_rva.saturating_add(20) > effective_len {
        return None;
    }

    let max_descs = (imp_size / 20).min(256);
    for idx in 0..max_descs {
        let off = imp_rva + idx * 20;
        if off + 20 > effective_len {
            break;
        }
        let orig_first_thunk = read_u32_le(image, off)? as usize;
        let name_rva = read_u32_le(image, off + 12)? as usize;
        let first_thunk = read_u32_le(image, off + 16)? as usize;
        if orig_first_thunk == 0 && name_rva == 0 && first_thunk == 0 {
            break;
        }
        if name_rva == 0 || first_thunk == 0 || orig_first_thunk == 0 {
            continue;
        }
        let Some(mod_name) = read_cstr_ascii(image, name_rva, 128) else {
            continue;
        };
        if !mod_name.eq_ignore_ascii_case(dll_name) {
            continue;
        }
        let mut i = 0usize;
        while i < 4096 {
            let int_off = orig_first_thunk.saturating_add(i * 4);
            let iat_off = first_thunk.saturating_add(i * 4);
            if int_off + 4 > effective_len || iat_off + 4 > effective_len {
                break;
            }
            let thunk = read_u32_le(image, int_off)?;
            if thunk == 0 {
                break;
            }
            // Skip ordinal imports (bit 31 set)
            if (thunk & 0x8000_0000) == 0 {
                let by_name_rva = (thunk as usize).saturating_add(2);
                if let Some(imported) = read_cstr_ascii(image, by_name_rva, 128) {
                    if imported == func_name {
                        return Some((int_off, iat_off));
                    }
                }
            }
            i += 1;
        }
    }
    None
}

/// Parses an in-memory mapped PE32 image and returns the RVA of the live Import Address Table
/// (IAT) slot for `(dll_name, func_name)` (matching `dll_name` ASCII case-insensitively and
/// `func_name` exactly). Reading the 32-bit pointer at `base + iat_slot_rva` yields the exact
/// function address the module statically invokes.
pub fn parse_pe32_iat_entry_rva(
    image: &[u8],
    dll_name: &str,
    func_name: &str,
) -> Option<usize> {
    parse_pe32_iat_pair(image, dll_name, func_name).map(|(_, iat_off)| iat_off)
}

/// Returns `true` for 1x1..16x16 hidden probe devices or `D3DDEVTYPE_NULLREF` devices that overlays
/// sometimes create temporarily just to read vtable pointers before the game creates its device.
/// Note: `0x0` in `D3DPRESENT_PARAMETERS` is valid in windowed mode (means "use window client
/// size"), so `0x0` is explicitly treated as a REAL device, NOT a dummy probe!
#[inline]
pub fn is_dummy_probe_device(
    back_buffer_width: u32,
    back_buffer_height: u32,
    device_type: u32,
) -> bool {
    if device_type == D3DDEVTYPE_NULLREF {
        return true;
    }
    back_buffer_width > 0
        && back_buffer_width <= 16
        && back_buffer_height > 0
        && back_buffer_height <= 16
}

/// Pure policy deciding whether a newly returned `IDirect3DDevice9*` from `CreateDevice` or
/// `CreateDeviceEx` should become the active hooked device.
pub fn decide_device_adoption(
    cur_active_present: bool,
    cur_in_d3d9: bool,
    cur_is_dummy: bool,
    new_same_ptr: bool,
    new_in_d3d9: bool,
    new_is_dummy: bool,
) -> DeviceAdoptionDecision {
    if new_same_ptr {
        return DeviceAdoptionDecision::KeepExisting("same_device_ptr");
    }
    if new_is_dummy {
        return DeviceAdoptionDecision::KeepExisting("dummy_or_nullref_device");
    }
    if !cur_active_present {
        return DeviceAdoptionDecision::AdoptInitial;
    }
    if cur_in_d3d9 && !new_in_d3d9 {
        // Nested wrapper CreateDevice returning after inner d3d9.dll CreateDevice already captured
        // the unwrapped Remix bridge device.
        return DeviceAdoptionDecision::KeepExisting("keep_inner_d3d9_over_outer_wrapper");
    }
    if !cur_in_d3d9 && new_in_d3d9 {
        return DeviceAdoptionDecision::UpgradeToRealD3d9;
    }
    if cur_is_dummy {
        return DeviceAdoptionDecision::ReplaceDevice;
    }
    if new_in_d3d9 {
        return DeviceAdoptionDecision::ReplaceDevice;
    }
    DeviceAdoptionDecision::KeepExisting("already_captured")
}

/// Deduplicates non-null candidate pointers into a fixed stack array while preserving order.
pub fn collect_unique_non_null<const N: usize>(candidates: &[*mut c_void]) -> ([*mut c_void; N], usize) {
    let mut out = [std::ptr::null_mut(); N];
    let mut len = 0usize;
    for &p in candidates {
        if p.is_null() {
            continue;
        }
        if out[..len].contains(&p) {
            continue;
        }
        if len < N {
            out[len] = p;
            len += 1;
        }
    }
    (out, len)
}

unsafe fn mapped_pe32_image_slice(module: HMODULE) -> Option<&'static [u8]> {
    if module.is_null() {
        return None;
    }
    let base = module as *const u8;
    let dos = std::slice::from_raw_parts(base, 0x100);
    if &dos[0..2] != b"MZ" {
        return None;
    }
    let e_lfanew = read_u32_le(dos, 0x3C)? as usize;
    if e_lfanew > 0x4000 {
        return None;
    }
    let nt_hdr = std::slice::from_raw_parts(base.add(e_lfanew), 0x80);
    if &nt_hdr[0..4] != b"PE\0\0" || read_u16_le(nt_hdr, 24)? != 0x010B {
        return None;
    }
    let size_of_image = read_u32_le(nt_hdr, 24 + 56)? as usize;
    if size_of_image < 0x1000 || size_of_image > 512 * 1024 * 1024 {
        return None;
    }
    Some(std::slice::from_raw_parts(base, size_of_image))
}

/// Resolves an export directly from `module`'s in-memory PE32 Export Table without calling
/// `GetProcAddress` (bypassing `GetProcAddress` hooks installed by overlays or wrappers).
pub unsafe fn resolve_pe_export_in_module(
    module: HMODULE,
    proc_name: &str,
) -> (Option<*mut c_void>, PeExportLookup) {
    let base = module as usize;
    let name_ptr = proc_name.as_ptr();
    let name_len = proc_name.len();
    match seh_try(|| {
        let m = base as HMODULE;
        let name = std::str::from_utf8_unchecked(std::slice::from_raw_parts(name_ptr, name_len));
        let Some(img) = mapped_pe32_image_slice(m) else {
            return (0usize, PeExportLookup::InvalidPe);
        };
        let lookup = parse_pe32_export_rva(img, name);
        match lookup {
            PeExportLookup::Found { rva } => (base.wrapping_add(rva), lookup),
            other => (0usize, other),
        }
    }) {
        Ok((addr, lookup)) if addr != 0 => (Some(addr as *mut c_void), lookup),
        Ok((_, lookup)) => (None, lookup),
        Err(()) => (None, PeExportLookup::InvalidPe),
    }
}

/// Locates the RVA of the Import Address Table (IAT) slot for `(dll_name, func_name)` inside a
/// mapped PE32 module (works even when the module is mapped with `DONT_RESOLVE_DLL_REFERENCES`).
pub unsafe fn resolve_pe_iat_slot_rva(
    module: HMODULE,
    dll_name: &str,
    func_name: &str,
) -> Option<usize> {
    let base = module as usize;
    let dll_ptr = dll_name.as_ptr();
    let dll_len = dll_name.len();
    let fn_ptr = func_name.as_ptr();
    let fn_len = func_name.len();
    match seh_try(|| {
        let m = base as HMODULE;
        let dll = std::str::from_utf8_unchecked(std::slice::from_raw_parts(dll_ptr, dll_len));
        let func = std::str::from_utf8_unchecked(std::slice::from_raw_parts(fn_ptr, fn_len));
        let img = mapped_pe32_image_slice(m)?;
        parse_pe32_iat_entry_rva(img, dll, func)
    }) {
        Ok(rva) => rva,
        Err(()) => None,
    }
}

/// Reads the live resolved function pointer from `module`'s Import Address Table (IAT) for
/// `(dll_name, func_name)`. On 32-bit x86 Windows this returns the exact code address `module`
/// jumps to when calling that imported API. Returns `None` if the IAT entry is still unbound.
pub unsafe fn resolve_pe_iat_target(
    module: HMODULE,
    dll_name: &str,
    func_name: &str,
) -> Option<*mut c_void> {
    let base = module as usize;
    let dll_ptr = dll_name.as_ptr();
    let dll_len = dll_name.len();
    let fn_ptr = func_name.as_ptr();
    let fn_len = func_name.len();
    match seh_try(|| {
        let m = base as HMODULE;
        let dll = std::str::from_utf8_unchecked(std::slice::from_raw_parts(dll_ptr, dll_len));
        let func = std::str::from_utf8_unchecked(std::slice::from_raw_parts(fn_ptr, fn_len));
        let Some(img) = mapped_pe32_image_slice(m) else {
            return 0usize;
        };
        let Some((int_rva, iat_rva)) = parse_pe32_iat_pair(img, dll, func) else {
            return 0usize;
        };
        let int_val = read_u32_le(img, int_rva).unwrap_or(0) as usize;
        let iat_val = read_u32_le(img, iat_rva).unwrap_or(0) as usize;
        if iat_val < 0x10000 || iat_val == int_val {
            return 0usize;
        }
        iat_val
    }) {
        Ok(addr) if addr != 0 => Some(addr as *mut c_void),
        _ => None,
    }
}

/// Formats a code address with its owning DLL basename and RVA offset, e.g.
/// `0x722E1460 (d3d9.dll+0x51460)` or `0x5C0E12D0 (GameOverlayRenderer.dll+0x412D0)`.
/// Logs only the file basename (never full filesystem paths).
pub unsafe fn describe_code_addr(addr: *const c_void) -> String {
    if addr.is_null() {
        return String::from("0x0 (<null>)");
    }
    let mut hmod: HMODULE = std::ptr::null_mut();
    let ok = GetModuleHandleExA(
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        addr as *const u8,
        &mut hmod,
    );
    if ok == 0 || hmod.is_null() {
        return format!("{:p} (<unknown>)", addr);
    }
    let mut buf = [0u8; 260];
    let n = GetModuleFileNameA(hmod, buf.as_mut_ptr(), buf.len() as u32) as usize;
    let rva = (addr as usize).wrapping_sub(hmod as usize);
    if n == 0 || n >= buf.len() {
        return format!("{:p} (mod={:p}+0x{:X})", addr, hmod, rva);
    }
    let full = std::str::from_utf8(&buf[..n]).unwrap_or("<non-utf8>");
    let base_name = full.rsplit(['\\', '/']).next().unwrap_or(full);
    format!("{:p} ({}+0x{:X})", addr, base_name, rva)
}

/// Discovered Remix Bridge COM vtable method RVAs inside `d3d9.dll` (resolved directly from
/// in-memory MSVC x86 RTTI without calling `Direct3DCreate9` or creating a dummy D3D9 device).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RemixBridgeVtableTargets {
    pub create_device: Option<usize>,
    pub create_device_ex: Option<usize>,
    pub present: [Option<usize>; 2],
    pub present_ex: [Option<usize>; 2],
    pub begin_scene: [Option<usize>; 2],
    pub swapchain_present: Option<usize>,
}

const IMAGE_SCN_MEM_EXECUTE: u32 = 0x2000_0000;
const IMAGE_SCN_MEM_READ: u32 = 0x4000_0000;
const IMAGE_SCN_MEM_WRITE: u32 = 0x8000_0000;

#[derive(Clone, Copy)]
struct Pe32Sec {
    va: usize,
    size: usize,
    chars: u32,
}

fn parse_pe32_mapped_sections(image: &[u8]) -> Option<(usize, Vec<Pe32Sec>)> {
    if image.len() < 0x100 || &image[0..2] != b"MZ" {
        return None;
    }
    let e_lfanew = read_u32_le(image, 0x3C)? as usize;
    if e_lfanew.saturating_add(24 + 96) > image.len() || &image[e_lfanew..e_lfanew + 4] != b"PE\0\0"
    {
        return None;
    }
    let machine = read_u16_le(image, e_lfanew + 4)?;
    if machine != 0x014C {
        return None;
    }
    let num_secs = read_u16_le(image, e_lfanew + 6)? as usize;
    let opt_size = read_u16_le(image, e_lfanew + 20)? as usize;
    let opt = e_lfanew + 24;
    if read_u16_le(image, opt)? != 0x010B || num_secs == 0 || num_secs > 96 {
        return None;
    }
    let size_of_image = read_u32_le(image, opt + 56)? as usize;
    let effective_len = image.len().min(size_of_image);
    let sec_off = opt.checked_add(opt_size)?;
    if sec_off.checked_add(num_secs.checked_mul(40)?)? > effective_len {
        return None;
    }
    let mut secs = Vec::with_capacity(num_secs);
    for i in 0..num_secs {
        let o = sec_off + i * 40;
        let vsize = read_u32_le(image, o + 8)? as usize;
        let va = read_u32_le(image, o + 12)? as usize;
        let rsize = read_u32_le(image, o + 16)? as usize;
        let chars = read_u32_le(image, o + 36)?;
        let span = vsize.max(rsize);
        if va < effective_len && span > 0 {
            secs.push(Pe32Sec {
                va,
                size: span.min(effective_len - va),
                chars,
            });
        }
    }
    Some((effective_len, secs))
}

#[inline]
fn is_exec_rva(secs: &[Pe32Sec], rva: usize) -> bool {
    secs.iter()
        .any(|s| (s.chars & IMAGE_SCN_MEM_EXECUTE) != 0 && rva >= s.va && rva - s.va < s.size)
}

#[inline]
fn read_exec_vtable_slot_rva(
    image: &[u8],
    effective_len: usize,
    secs: &[Pe32Sec],
    runtime_base: u32,
    vtbl_rva: usize,
    slot: usize,
) -> Option<usize> {
    let off = vtbl_rva.checked_add(slot.checked_mul(4)?)?;
    if off.checked_add(4)? > effective_len {
        return None;
    }
    let va = read_u32_le(image, off)?;
    let rva = va.wrapping_sub(runtime_base) as usize;
    if rva < effective_len && is_exec_rva(secs, rva) {
        Some(rva)
    } else {
        None
    }
}

fn find_bytes_in_slice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Pure MSVC 32-bit x86 RTTI vtable resolver operating on a mapped PE32 image slice relocated to
/// `runtime_base`. Locates the primary (`offset == 0`) vtable RVA for `mangled_rtti_name`
/// (e.g. `b".?AVDirect3D9Ex_LSS@@"`), validating that slot 0 resides in an executable section.
pub fn parse_pe32_rtti_vtable_rva(
    image: &[u8],
    runtime_base: u32,
    mangled_rtti_name: &[u8],
) -> Option<usize> {
    if mangled_rtti_name.is_empty() {
        return None;
    }
    let (effective_len, secs) = parse_pe32_mapped_sections(image)?;

    // Build NUL-terminated search needle so prefix-similar mangled names cannot false-match.
    let mut needle = Vec::with_capacity(mangled_rtti_name.len() + 1);
    needle.extend_from_slice(mangled_rtti_name);
    needle.push(0);

    // MSVC TypeDescriptor (`{ pVFTable: u32, spare: u32, name: [u8] }`) normally sits in `.data`
    // (readable+writable), so search writable data sections first, then read-only data sections.
    let mut td_rva: Option<usize> = None;
    for want_write in [true, false] {
        for s in &secs {
            if (s.chars & IMAGE_SCN_MEM_EXECUTE) != 0 || (s.chars & IMAGE_SCN_MEM_READ) == 0 {
                continue;
            }
            let is_write = (s.chars & IMAGE_SCN_MEM_WRITE) != 0;
            if is_write != want_write {
                continue;
            }
            if let Some(rel) = find_bytes_in_slice(&image[s.va..s.va + s.size], &needle) {
                let name_rva = s.va + rel;
                if name_rva >= s.va + 8 {
                    td_rva = Some(name_rva - 8);
                    break;
                }
            }
        }
        if td_rva.is_some() {
            break;
        }
    }
    let td_va = runtime_base.wrapping_add(td_rva? as u32);
    let td_bytes = td_va.to_le_bytes();

    // Scan read-only data sections for RTTICompleteObjectLocator (`sig=0, offset=0, cd_offset=0,
    // pTypeDescriptor=td_va, pClassDescriptor in image`), then find its `vtbl[-1]` pointer.
    for s in &secs {
        if (s.chars & IMAGE_SCN_MEM_EXECUTE) != 0
            || (s.chars & IMAGE_SCN_MEM_READ) == 0
            || (s.chars & IMAGE_SCN_MEM_WRITE) != 0
            || s.size < 20
        {
            continue;
        }
        let end = s.va + s.size;
        let mut off = (s.va + 12 + 3) & !3;
        while off + 8 <= end {
            if image[off..off + 4] == td_bytes {
                let col_rva = off - 12;
                if col_rva >= s.va {
                    let sig = read_u32_le(image, col_rva)?;
                    let offset = read_u32_le(image, col_rva + 4)?;
                    let cd_offset = read_u32_le(image, col_rva + 8)?;
                    let p_chd = read_u32_le(image, col_rva + 16)?;
                    if sig == 0
                        && offset == 0
                        && cd_offset == 0
                        && (p_chd.wrapping_sub(runtime_base) as usize) < effective_len
                    {
                        let col_va = runtime_base.wrapping_add(col_rva as u32);
                        let col_bytes = col_va.to_le_bytes();
                        for rs in &secs {
                            if (rs.chars & IMAGE_SCN_MEM_EXECUTE) != 0
                                || (rs.chars & IMAGE_SCN_MEM_READ) == 0
                                || (rs.chars & IMAGE_SCN_MEM_WRITE) != 0
                                || rs.size < 16
                            {
                                continue;
                            }
                            let rend = rs.va + rs.size;
                            let mut roff = (rs.va + 3) & !3;
                            while roff + 16 <= rend {
                                if image[roff..roff + 4] == col_bytes {
                                    let vtbl_rva = roff + 4;
                                    if read_exec_vtable_slot_rva(
                                        image,
                                        effective_len,
                                        &secs,
                                        runtime_base,
                                        vtbl_rva,
                                        0,
                                    )
                                    .is_some()
                                    {
                                        return Some(vtbl_rva);
                                    }
                                }
                                roff += 4;
                            }
                        }
                    }
                }
            }
            off += 4;
        }
    }
    None
}

/// Discovers `Direct3D9Ex_LSS`, `Direct3DDevice9Ex_LSS<false/true>`, and `Direct3DSwapChain9_LSS`
/// hookable vtable method RVAs in any MSVC x86 RTX Remix Bridge `d3d9.dll` (v1, v2.0.0, forks).
pub fn parse_remix_bridge_vtable_targets(
    image: &[u8],
    runtime_base: u32,
) -> RemixBridgeVtableTargets {
    let mut out = RemixBridgeVtableTargets::default();
    let Some((effective_len, secs)) = parse_pe32_mapped_sections(image) else {
        return out;
    };
    if let Some(d3d_vtbl) =
        parse_pe32_rtti_vtable_rva(image, runtime_base, b".?AVDirect3D9Ex_LSS@@")
    {
        out.create_device =
            read_exec_vtable_slot_rva(image, effective_len, &secs, runtime_base, d3d_vtbl, 16);
        out.create_device_ex =
            read_exec_vtable_slot_rva(image, effective_len, &secs, runtime_base, d3d_vtbl, 20);
    }
    let dev_classes: [&[u8]; 2] = [
        b".?AV?$Direct3DDevice9Ex_LSS@$0A@@@",
        b".?AV?$Direct3DDevice9Ex_LSS@$00@@",
    ];
    for (idx, cls) in dev_classes.iter().enumerate() {
        if let Some(dev_vtbl) = parse_pe32_rtti_vtable_rva(image, runtime_base, cls) {
            out.present[idx] =
                read_exec_vtable_slot_rva(image, effective_len, &secs, runtime_base, dev_vtbl, 17);
            out.present_ex[idx] =
                read_exec_vtable_slot_rva(image, effective_len, &secs, runtime_base, dev_vtbl, 121);
            out.begin_scene[idx] =
                read_exec_vtable_slot_rva(image, effective_len, &secs, runtime_base, dev_vtbl, 41);
        }
    }
    if let Some(sc_vtbl) =
        parse_pe32_rtti_vtable_rva(image, runtime_base, b".?AVDirect3DSwapChain9_LSS@@")
    {
        out.swapchain_present =
            read_exec_vtable_slot_rva(image, effective_len, &secs, runtime_base, sc_vtbl, 3);
    }
    out
}

/// SEH-guarded in-memory RTTI vtable discovery for the loaded Remix Bridge `d3d9.dll`.
pub unsafe fn resolve_remix_bridge_vtable_targets(module: HMODULE) -> RemixBridgeVtableTargets {
    let base = module as usize;
    match seh_try(|| {
        let Some(img) = mapped_pe32_image_slice(base as HMODULE) else {
            return RemixBridgeVtableTargets::default();
        };
        parse_remix_bridge_vtable_targets(img, base as u32)
    }) {
        Ok(targets) => targets,
        Err(()) => RemixBridgeVtableTargets::default(),
    }
}

/// SEH-guarded helper formatting the first `len` (up to 16) code bytes at `addr` as uppercase hex
/// so watchdog diagnostics can immediately reveal if an overlay overwrote a hook prologue.
pub unsafe fn read_code_prefix_hex(addr: *const c_void, len: usize) -> String {
    if addr.is_null() || len == 0 {
        return String::from("<null>");
    }
    let n = len.min(16);
    let p = addr as usize;
    match seh_try(|| {
        let mut out = [0u8; 16];
        let src = std::slice::from_raw_parts(p as *const u8, n);
        out[..n].copy_from_slice(src);
        out
    }) {
        Ok(bytes) => {
            let mut s = String::with_capacity(n * 2);
            for &b in &bytes[..n] {
                let _ = std::fmt::Write::write_fmt(&mut s, format_args!("{:02X}", b));
            }
            s
        }
        Err(()) => String::from("<unreadable>"),
    }
}
