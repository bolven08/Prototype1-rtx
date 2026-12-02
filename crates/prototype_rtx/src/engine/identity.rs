use crate::log_msg;
use windows_sys::Win32::Foundation::{CloseHandle, HMODULE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Security::Cryptography::{
    BCryptCloseAlgorithmProvider, BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash,
    BCryptHashData, BCryptOpenAlgorithmProvider, BCRYPT_ALG_HANDLE, BCRYPT_HASH_HANDLE,
    BCRYPT_SHA256_ALGORITHM,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, GetFileSizeEx, ReadFile, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExA, GetProcAddress, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
    GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};

const GENERIC_READ: u32 = 0x8000_0000;

pub const ENGINE_SHA256_18E4: &str =
    "18E4219525509CCB2E5F0D81D4BCA2CC41C113F9D261CC6DCC8937CE2E56A84B";
pub const ENGINE_SHA256_D331: &str =
    "D331BE205BDDE99897952EE88261AB7E63C5C65E36A4660E2A367886A3537071";

// Verified 32-bit Remix Plus bridge (`d3d9.dll`) hashes
pub const REMIX_BRIDGE_V1_SHA256: &str =
    "2A0CA687B07DFADD2F91D8ED433A673ED671022FB4A400AEC44179FFA1888CAC";
pub const REMIX_BRIDGE_V2_0_0_SHA256: &str =
    "DE1A57DC85B4546177F41FECE3A0A248B935CC26F0E31CDCD20FA1853815B4EC";
pub const REMIX_BRIDGE_V2_0_0_SIZE: u64 = 1_013_248;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemixBridgeIdentity {
    VerifiedV2,
    VerifiedV1,
    ExportFallback,
    Unknown,
}

#[path = "pattern_scan.rs"]
mod pattern_scan;

include!("hook_patterns.rs");

#[derive(Default)]
pub struct EngineLayout {
    pub camera_rva: Option<usize>,
    pub d3d_device_slot_rva: Option<usize>,
    pub visibility: Option<VisibilityLayout>,
    pub collect_frame_lights_rva: Option<usize>,
}

pub struct VisibilityLayout {
    pub main_renderer_call_rva: usize,
    pub visibility_rva: usize,
    pub occlusion_rva: usize,
    pub sphere_rva: usize,
    pub prep_call_a_rva: usize,
    pub prep_call_b_rva: usize,
    pub create_rva: usize,
    pub renderer_call_a_rva: usize,
    pub renderer_call_b_rva: usize,
    pub combined_rva: usize,
}

/// Resolves the loaded x86 image before MinHook modifies any function prologue.
///
/// # Safety
/// The module must remain mapped for the duration of the scan.
pub unsafe fn resolve_engine_layout(module: HMODULE) -> EngineLayout {
    let Some(matches) = pattern_scan::scan(module, &PATTERNS) else {
        log_msg!("[ENGINE-SCAN] No readable executable PE32 sections\n");
        return EngineLayout::default();
    };
    log_msg!(
        "[ENGINE-SCAN] Matched {}/{} unique signatures (before CALL validation)\n",
        matches.iter().flatten().count(),
        PATTERNS.len(),
    );
    let [main_view, main_call, worker, occlusion, sphere, prep_a, prep_b, create, render_a, render_b, combined, lights, device_slot_writer] =
        matches.as_slice()
    else {
        return EngineLayout::default();
    };

    // A CALL signature covers its five bytes. Confirm that the wildcarded rel32
    // reaches the corresponding resolved function before using its return address.
    let calls = |call: Option<usize>, target: Option<usize>| match (call, target) {
        (Some(call), Some(target)) => {
            let instruction = (module as *const u8).wrapping_add(call);
            let displacement = unsafe { instruction.add(1).cast::<i32>().read_unaligned() };
            (call + 5).checked_add_signed(i32::from_le(displacement) as isize) == Some(target)
        }
        _ => false,
    };
    let main_call_valid = calls(*main_call, *combined);
    let visibility = (|| {
        let layout = VisibilityLayout {
            main_renderer_call_rva: (*main_call)?,
            visibility_rva: (*worker)?,
            occlusion_rva: (*occlusion)?,
            sphere_rva: (*sphere)?,
            prep_call_a_rva: (*prep_a)?,
            prep_call_b_rva: (*prep_b)?,
            create_rva: (*create)?,
            renderer_call_a_rva: (*render_a)?,
            renderer_call_b_rva: (*render_b)?,
            combined_rva: (*combined)?,
        };
        if main_call_valid
            && calls(*prep_a, *sphere)
            && calls(*prep_b, *sphere)
            && calls(*render_a, *create)
            && calls(*render_b, *create)
        {
            return Some(layout);
        }
        log_msg!("[ENGINE-SCAN] Visibility CALL target mismatch\n");
        None
    })();
    let d3d_device_slot_rva = device_slot_writer.and_then(|writer| {
        // 89 0D imm32 writes the COM pointer received through CreateDevice's out parameter.
        const ABSOLUTE_OPERAND: usize = 27;
        let operand = (module as *const u8).wrapping_add(writer + ABSOLUTE_OPERAND);
        let address = unsafe { operand.cast::<u32>().read_unaligned() } as usize;
        if !pattern_scan::writable_image_cell(module, address) {
            log_msg!("[ENGINE-SCAN] D3D9 device slot {:#X} is not writable image data\n", address);
            return None;
        }
        let rva = address - module as usize;
        log_msg!("[ENGINE-SCAN] D3D9 device slot decoded at RVA {:#X}\n", rva);
        Some(rva)
    });
    EngineLayout {
        d3d_device_slot_rva,
        camera_rva: main_view.filter(|_| main_call_valid),
        visibility,
        collect_frame_lights_rva: *lights,
    }
}

fn read_module_sha256(module: HMODULE) -> Option<(u64, String)> {
    let mut path = [0u16; 260];
    let path_size =
        unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) } as usize;
    if path_size == 0 || path_size >= path.len() {
        return None;
    }
    let file = unsafe {
        CreateFileW(
            path.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        )
    };
    if file == INVALID_HANDLE_VALUE {
        log_msg!("[V22-ENGINE] Cannot read DLL fingerprint\n");
        return None;
    }

    let mut size: i64 = 0;
    let mut ok = unsafe { GetFileSizeEx(file, &mut size) } != 0;
    let mut algorithm: BCRYPT_ALG_HANDLE = std::ptr::null_mut();
    let mut hash: BCRYPT_HASH_HANDLE = std::ptr::null_mut();
    if ok {
        ok = unsafe {
            BCryptOpenAlgorithmProvider(
                &mut algorithm,
                BCRYPT_SHA256_ALGORITHM,
                std::ptr::null(),
                0,
            )
        } >= 0;
    }
    if ok {
        ok = unsafe {
            BCryptCreateHash(
                algorithm,
                &mut hash,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
                0,
            )
        } >= 0;
    }

    let mut buffer = [0u8; 16384];
    let mut digest = [0u8; 32];
    let mut bytes: u32 = 0;
    while ok {
        if unsafe {
            ReadFile(
                file,
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                &mut bytes,
                std::ptr::null_mut(),
            )
        } == 0
        {
            ok = false;
            break;
        }
        if bytes == 0 {
            break;
        }
        ok = unsafe { BCryptHashData(hash, buffer.as_mut_ptr(), bytes, 0) } >= 0;
    }
    if ok {
        ok = unsafe { BCryptFinishHash(hash, digest.as_mut_ptr(), digest.len() as u32, 0) } >= 0;
    }
    if !hash.is_null() {
        unsafe { BCryptDestroyHash(hash) };
    }
    if !algorithm.is_null() {
        unsafe { BCryptCloseAlgorithmProvider(algorithm, 0) };
    }
    unsafe { CloseHandle(file) };

    if !ok {
        return None;
    }
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02X}");
    }
    Some((size as u64, hex))
}

pub fn module_matches_sha256(module: HMODULE, expected: &str) -> bool {
    match read_module_sha256(module) {
        Some((size, hex)) => {
            let known = hex == expected;
            log_msg!(
                "[V22-IDENTITY] size={} sha256={} matched={}\n",
                size,
                hex.as_str(),
                known as i32
            );
            known
        }
        None => {
            log_msg!("[V22-IDENTITY] size=0 sha256=unavailable matched=0\n");
            false
        }
    }
}

/// Identifies a loaded Remix Plus `d3d9.dll` bridge by verified SHA-256 first, with a safe
/// export-signature fallback (`remixapi_InitializeLibrary` + Remix Plus bridge/API exports)
/// so future Remix Plus v2.x patches keep working without breaking integration.
pub fn identify_remix_bridge(module: HMODULE) -> RemixBridgeIdentity {
    if module.is_null() {
        return RemixBridgeIdentity::Unknown;
    }
    let (size, hex) = match read_module_sha256(module) {
        Some(v) => v,
        None => (0, String::from("unavailable")),
    };
    if hex == REMIX_BRIDGE_V2_0_0_SHA256 {
        log_msg!(
            "[V57-BRIDGE] Verified Remix Plus v2.0.0 bridge size={} sha256={}\n",
            size,
            hex.as_str()
        );
        return RemixBridgeIdentity::VerifiedV2;
    }
    if hex == REMIX_BRIDGE_V1_SHA256 {
        log_msg!(
            "[V57-BRIDGE] Verified Remix Plus v1 bridge size={} sha256={}\n",
            size,
            hex.as_str()
        );
        return RemixBridgeIdentity::VerifiedV1;
    }
    let has_init =
        unsafe { GetProcAddress(module, b"remixapi_InitializeLibrary\0".as_ptr()).is_some() };
    let has_bridge_export = unsafe {
        GetProcAddress(module, b"BridgeClient_SetOuterDevice\0".as_ptr()).is_some()
            || GetProcAddress(module, b"remixapi_RegisterCallbacks\0".as_ptr()).is_some()
            || GetProcAddress(module, b"remixapi_SetColorGradePreset\0".as_ptr()).is_some()
    };
    if has_init && has_bridge_export {
        log_msg!(
            "[V57-BRIDGE] Remix Plus bridge accepted via export fallback size={} sha256={}\n",
            size,
            hex.as_str()
        );
        return RemixBridgeIdentity::ExportFallback;
    }
    log_msg!(
        "[V57-BRIDGE] Unknown d3d9.dll size={} sha256={} hasInit={} hasRemixExports={}\n",
        size,
        hex.as_str(),
        has_init as i32,
        has_bridge_export as i32
    );
    RemixBridgeIdentity::Unknown
}

/// Verifies that a function pointer returned by `remixapi_InitializeLibrary` actually lives
/// inside the expected `d3d9.dll` module image before calling through it.
pub fn ptr_in_module(module: HMODULE, ptr: *const std::ffi::c_void) -> bool {
    if module.is_null() || ptr.is_null() {
        return false;
    }
    let mut owner: HMODULE = std::ptr::null_mut();
    let ok = unsafe {
        GetModuleHandleExA(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            ptr as *const u8,
            &mut owner,
        )
    };
    ok != 0 && owner == module
}
