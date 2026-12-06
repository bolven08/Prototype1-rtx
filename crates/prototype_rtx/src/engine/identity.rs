use crate::ffi::seh::seh_try;
use crate::log_msg;
use std::sync::OnceLock;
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
use windows_sys::Win32::System::Memory::{
    VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_EXECUTE_READ,
    PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, PAGE_READONLY,
    PAGE_READWRITE, PAGE_WRITECOPY,
};

const GENERIC_READ: u32 = 0x8000_0000;
const IMAGE_DOS_SIGNATURE: u16 = 0x5A4D;
const IMAGE_NT_SIGNATURE: u32 = 0x0000_4550;
const IMAGE_FILE_MACHINE_I386: u16 = 0x014C;
const IMAGE_NT_OPTIONAL_HDR32_MAGIC: u16 = 0x010B;
const IMAGE_SCN_MEM_EXECUTE: u32 = 0x2000_0000;
const IMAGE_SCN_MEM_READ: u32 = 0x4000_0000;
const IMAGE_SCN_MEM_WRITE: u32 = 0x8000_0000;

pub const ENGINE_SHA256_18E4: &str =
    "18E4219525509CCB2E5F0D81D4BCA2CC41C113F9D261CC6DCC8937CE2E56A84B";
pub const ENGINE_SHA256_D331: &str =
    "D331BE205BDDE99897952EE88261AB7E63C5C65E36A4660E2A367886A3537071";

// Verified 32-bit Remix bridge (`d3d9.dll`) hashes
pub const REMIX_BRIDGE_V1_SHA256: &str =
    "2A0CA687B07DFADD2F91D8ED433A673ED671022FB4A400AEC44179FFA1888CAC";
pub const REMIX_BRIDGE_V2_0_0_SHA256: &str =
    "DE1A57DC85B4546177F41FECE3A0A248B935CC26F0E31CDCD20FA1853815B4EC";
pub const REMIX_BRIDGE_V2_0_0_SIZE: u64 = 1_013_248;
// Verified 32-bit GTA IV RTX Remix Runtime 1.8.0 (xoxor4d fork, `remix-main+31ca5867`) bridge
pub const REMIX_BRIDGE_GTA4_1_8_0_SHA256: &str =
    "F1B615E7C1CF73C90A81CB3331CB97C752B283DE8A3C53C8DB4A35EF2A1B6992";
pub const REMIX_BRIDGE_GTA4_1_8_0_SIZE: u64 = 977_920;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemixBridgeIdentity {
    VerifiedV2,
    VerifiedV1,
    VerifiedGta4Fork,
    ExportFallback,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineResolveMode {
    KnownProfile,
    SignatureScan,
    Fallback,
}

impl EngineResolveMode {
    #[inline]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::KnownProfile => "KnownProfile",
            Self::SignatureScan => "SignatureScan",
            Self::Fallback => "Fallback",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct EngineLayout {
    pub sha256: &'static str,
    pub main_view_rva: usize,
    pub main_view_bytes: [u8; 8],
    pub main_renderer_call_rva: usize,
    pub main_renderer_call_bytes: [u8; 5],
    pub visibility_rva: usize,
    pub visibility_bytes: [u8; 11],
    pub occlusion_rva: usize,
    pub occlusion_bytes: [u8; 9],
    pub sphere_rva: usize,
    pub sphere_bytes: [u8; 10],
    pub prep_call_a_rva: usize,
    pub prep_call_a_bytes: [u8; 5],
    pub prep_call_b_rva: usize,
    pub prep_call_b_bytes: [u8; 5],
    pub create_rva: usize,
    pub create_bytes: [u8; 10],
    pub renderer_call_a_rva: usize,
    pub renderer_call_a_bytes: [u8; 5],
    pub renderer_call_b_rva: usize,
    pub renderer_call_b_bytes: [u8; 5],
    pub combined_rva: usize,
    pub combined_bytes: [u8; 10],
    pub collect_frame_lights_rva: usize,
    pub collect_frame_lights_bytes: [u8; 14],
}

pub static ENGINE_LAYOUT_18E4: EngineLayout = EngineLayout {
    sha256: ENGINE_SHA256_18E4,
    main_view_rva: 0x73ba80,
    main_view_bytes: [0x83, 0xec, 0x6c, 0x53, 0x8b, 0x5c, 0x24, 0x74],
    main_renderer_call_rva: 0x73bb6a,
    main_renderer_call_bytes: [0xe8, 0x21, 0xad, 0xfc, 0xff],
    visibility_rva: 0x705e50,
    visibility_bytes: [0x83, 0xec, 0x1c, 0x55, 0x8b, 0x6c, 0x24, 0x24, 0x8b, 0x4d, 0x08],
    occlusion_rva: 0x706450,
    occlusion_bytes: [0x83, 0xec, 0x20, 0x53, 0x55, 0x56, 0x8b, 0xf1, 0x57],
    sphere_rva: 0x6bc790,
    sphere_bytes: [0x83, 0xec, 0x0c, 0x56, 0x8b, 0xf1, 0x8b, 0x4c, 0x24, 0x14],
    prep_call_a_rva: 0x744ddf,
    prep_call_a_bytes: [0xe8, 0xac, 0x79, 0xf7, 0xff],
    prep_call_b_rva: 0x7452fa,
    prep_call_b_bytes: [0xe8, 0x91, 0x74, 0xf7, 0xff],
    create_rva: 0x706250,
    create_bytes: [0x83, 0xec, 0x08, 0x56, 0x57, 0x83, 0xc8, 0xff, 0x8b, 0xf9],
    renderer_call_a_rva: 0x73ece3,
    renderer_call_a_bytes: [0xe8, 0x68, 0x75, 0xfc, 0xff],
    renderer_call_b_rva: 0x789bf3,
    renderer_call_b_bytes: [0xe8, 0x58, 0xc6, 0xf7, 0xff],
    combined_rva: 0x706890,
    combined_bytes: [0x83, 0xec, 0x08, 0x55, 0x56, 0x83, 0xc8, 0xff, 0x8b, 0xf1],
    collect_frame_lights_rva: 0x6f6710,
    collect_frame_lights_bytes: [
        0xb8, 0x1c, 0x20, 0x00, 0x00, 0xe8, 0xb6, 0x89, 0x39, 0x00, 0x53, 0x55, 0x56, 0x8b,
    ],
};

pub static ENGINE_LAYOUT_D331: EngineLayout = EngineLayout {
    sha256: ENGINE_SHA256_D331,
    main_view_rva: 0x754d50,
    main_view_bytes: [0x83, 0xec, 0x6c, 0x53, 0x8b, 0x5c, 0x24, 0x74],
    main_renderer_call_rva: 0x754e3a,
    main_renderer_call_bytes: [0xe8, 0xf1, 0x3f, 0xfd, 0xff],
    visibility_rva: 0x7283a0,
    visibility_bytes: [0x83, 0xec, 0x24, 0x53, 0x8b, 0x5c, 0x24, 0x2c, 0x8b, 0x53, 0x14],
    occlusion_rva: 0x7289f0,
    occlusion_bytes: [0x83, 0xec, 0x20, 0x53, 0x55, 0x56, 0x8b, 0xf1, 0x57],
    sphere_rva: 0x6dcd70,
    sphere_bytes: [0x83, 0xec, 0x0c, 0x56, 0x8b, 0xf1, 0x8b, 0x4c, 0x24, 0x14],
    prep_call_a_rva: 0x76dbef,
    prep_call_a_bytes: [0xe8, 0x7c, 0xf1, 0xf6, 0xff],
    prep_call_b_rva: 0x76e10a,
    prep_call_b_bytes: [0xe8, 0x61, 0xec, 0xf6, 0xff],
    create_rva: 0x7287d0,
    create_bytes: [0x51, 0x53, 0x56, 0x57, 0x8b, 0xf9, 0x8d, 0x9f, 0xfc, 0x01],
    renderer_call_a_rva: 0x767af3,
    renderer_call_a_bytes: [0xe8, 0xd8, 0x0c, 0xfc, 0xff],
    renderer_call_b_rva: 0x7b0f63,
    renderer_call_b_bytes: [0xe8, 0x68, 0x78, 0xf7, 0xff],
    combined_rva: 0x728e30,
    combined_bytes: [0x51, 0x55, 0x56, 0x8b, 0xf1, 0x57, 0x8d, 0xbe, 0xfc, 0x01],
    collect_frame_lights_rva: 0x718b30,
    collect_frame_lights_bytes: [
        0xb8, 0x1c, 0x20, 0x00, 0x00, 0xe8, 0x76, 0xf8, 0x36, 0x00, 0x53, 0x55, 0x56, 0x8b,
    ],
};

static ENGINE_LAYOUTS: [&EngineLayout; 2] = [&ENGINE_LAYOUT_18E4, &ENGINE_LAYOUT_D331];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MainViewOffsets {
    pub main_view_rva: usize,
    pub main_renderer_call_rva: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VisibilityOffsets {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LightsOffsets {
    pub collect_frame_lights_rva: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EngineScanResult {
    pub main_view: Option<MainViewOffsets>,
    pub main_view_status: &'static str,
    pub visibility: Option<VisibilityOffsets>,
    pub visibility_status: &'static str,
    pub lights: Option<LightsOffsets>,
    pub lights_status: &'static str,
}

#[derive(Clone, Debug)]
pub struct EngineIdentity {
    pub module_base: usize,
    pub size: u64,
    pub sha256: String,
    pub mode: EngineResolveMode,
    pub known_profile: Option<&'static EngineLayout>,
    pub main_view: Option<MainViewOffsets>,
    pub main_view_status: &'static str,
    pub visibility: Option<VisibilityOffsets>,
    pub visibility_status: &'static str,
    pub lights: Option<LightsOffsets>,
    pub lights_status: &'static str,
}

// ============================================================================
// Pure PE32 Section Parser, AoB Scanner, Rel32 Decoder & Xref Finder
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeSectionRange {
    pub name: [u8; 8],
    pub virtual_address: usize,
    pub virtual_size: usize,
    pub raw_offset: usize,
    pub raw_size: usize,
    pub characteristics: u32,
}

impl PeSectionRange {
    #[inline]
    pub fn contains_rva(&self, rva: usize) -> bool {
        rva >= self.virtual_address && rva - self.virtual_address < self.virtual_size
    }

    #[inline]
    pub fn name_eq(&self, target: &[u8]) -> bool {
        let len = self.name.iter().position(|&b| b == 0).unwrap_or(8);
        &self.name[..len] == target
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeSectionsInfo {
    pub image_base: u32,
    pub size_of_image: usize,
    pub text: PeSectionRange,
    pub rdata: PeSectionRange,
    pub data: Option<PeSectionRange>,
}

/// Pure, bounds-checked PE32 header parser that extracts `.text`, `.rdata`, and `.data` section
/// ranges strictly validated against `SizeOfImage`.
pub fn parse_pe32_sections_from_headers(headers: &[u8]) -> Option<PeSectionsInfo> {
    if headers.len() < 0x40 {
        return None;
    }
    let dos_sig = u16::from_le_bytes([headers[0], headers[1]]);
    if dos_sig != IMAGE_DOS_SIGNATURE {
        return None;
    }
    let e_lfanew = u32::from_le_bytes([headers[0x3C], headers[0x3D], headers[0x3E], headers[0x3F]])
        as usize;
    if e_lfanew < 0x40 || e_lfanew.checked_add(24)? > headers.len() {
        return None;
    }
    let nt_sig = u32::from_le_bytes([
        headers[e_lfanew],
        headers[e_lfanew + 1],
        headers[e_lfanew + 2],
        headers[e_lfanew + 3],
    ]);
    if nt_sig != IMAGE_NT_SIGNATURE {
        return None;
    }
    let machine = u16::from_le_bytes([headers[e_lfanew + 4], headers[e_lfanew + 5]]);
    if machine != IMAGE_FILE_MACHINE_I386 {
        return None;
    }
    let num_sections = u16::from_le_bytes([headers[e_lfanew + 6], headers[e_lfanew + 7]]) as usize;
    let opt_size = u16::from_le_bytes([headers[e_lfanew + 20], headers[e_lfanew + 21]]) as usize;
    if num_sections == 0 || num_sections > 96 || opt_size < 96 {
        return None;
    }
    let opt_off = e_lfanew + 24;
    let sec_table_off = opt_off.checked_add(opt_size)?;
    let sec_table_end = sec_table_off.checked_add(num_sections.checked_mul(40)?)?;
    if sec_table_end > headers.len() {
        return None;
    }
    let opt_magic = u16::from_le_bytes([headers[opt_off], headers[opt_off + 1]]);
    if opt_magic != IMAGE_NT_OPTIONAL_HDR32_MAGIC {
        return None;
    }
    let image_base = u32::from_le_bytes([
        headers[opt_off + 28],
        headers[opt_off + 29],
        headers[opt_off + 30],
        headers[opt_off + 31],
    ]);
    let size_of_image = u32::from_le_bytes([
        headers[opt_off + 56],
        headers[opt_off + 57],
        headers[opt_off + 58],
        headers[opt_off + 59],
    ]) as usize;
    if size_of_image < 0x1000 {
        return None;
    }

    let mut text: Option<PeSectionRange> = None;
    let mut text_fallback: Option<PeSectionRange> = None;
    let mut rdata: Option<PeSectionRange> = None;
    let mut rdata_fallback: Option<PeSectionRange> = None;
    let mut data_sec: Option<PeSectionRange> = None;

    for i in 0..num_sections {
        let o = sec_table_off + i * 40;
        let mut name = [0u8; 8];
        name.copy_from_slice(&headers[o..o + 8]);
        let virtual_size = u32::from_le_bytes([
            headers[o + 8],
            headers[o + 9],
            headers[o + 10],
            headers[o + 11],
        ]) as usize;
        let virtual_address = u32::from_le_bytes([
            headers[o + 12],
            headers[o + 13],
            headers[o + 14],
            headers[o + 15],
        ]) as usize;
        let raw_size = u32::from_le_bytes([
            headers[o + 16],
            headers[o + 17],
            headers[o + 18],
            headers[o + 19],
        ]) as usize;
        let raw_offset = u32::from_le_bytes([
            headers[o + 20],
            headers[o + 21],
            headers[o + 22],
            headers[o + 23],
        ]) as usize;
        let characteristics = u32::from_le_bytes([
            headers[o + 36],
            headers[o + 37],
            headers[o + 38],
            headers[o + 39],
        ]);

        let eff_vsize = if virtual_size > 0 { virtual_size } else { raw_size };
        if virtual_address == 0 || eff_vsize == 0 {
            continue;
        }
        if virtual_address.checked_add(eff_vsize)? > size_of_image {
            continue;
        }
        let sec = PeSectionRange {
            name,
            virtual_address,
            virtual_size: eff_vsize,
            raw_offset,
            raw_size,
            characteristics,
        };
        if sec.name_eq(b".text") {
            text = Some(sec);
        } else if text_fallback.is_none() && (characteristics & IMAGE_SCN_MEM_EXECUTE) != 0 {
            text_fallback = Some(sec);
        }
        if sec.name_eq(b".rdata") {
            rdata = Some(sec);
        } else if rdata_fallback.is_none()
            && (characteristics & IMAGE_SCN_MEM_READ) != 0
            && (characteristics & (IMAGE_SCN_MEM_EXECUTE | IMAGE_SCN_MEM_WRITE)) == 0
        {
            rdata_fallback = Some(sec);
        }
        if sec.name_eq(b".data") {
            data_sec = Some(sec);
        }
    }

    Some(PeSectionsInfo {
        image_base,
        size_of_image,
        text: text.or(text_fallback)?,
        rdata: rdata.or(rdata_fallback)?,
        data: data_sec,
    })
}

/// Borrowed view over a PE32 module's validated `.text`, `.rdata`, and initialized `.data` bytes,
/// usable identically on both live in-memory `HMODULE` mappings and raw disk PE images.
pub struct PeImageView<'a> {
    pub info: PeSectionsInfo,
    /// Base address where the module is currently mapped (`info.image_base` for raw disk files).
    pub runtime_base: u32,
    pub text: &'a [u8],
    pub rdata: &'a [u8],
    pub data: &'a [u8],
}

impl<'a> PeImageView<'a> {
    pub fn from_raw_pe_file(file_bytes: &'a [u8]) -> Option<Self> {
        let info = parse_pe32_sections_from_headers(file_bytes)?;
        let slice_sec = |s: PeSectionRange| -> Option<&'a [u8]> {
            let len = s.virtual_size.min(s.raw_size);
            let end = s.raw_offset.checked_add(len)?;
            if end <= file_bytes.len() && len > 0 {
                Some(&file_bytes[s.raw_offset..end])
            } else {
                None
            }
        };
        let text = slice_sec(info.text)?;
        let rdata = slice_sec(info.rdata)?;
        let data = info.data.and_then(slice_sec).unwrap_or(&[]);
        Some(Self {
            info,
            runtime_base: info.image_base,
            text,
            rdata,
            data,
        })
    }

    /// Safely inspects a mapped Windows PE32 module after checking committed readable memory pages
    /// via `VirtualQuery` for the PE header and each section slice.
    pub unsafe fn from_mapped_module(module: HMODULE) -> Option<Self> {
        if module.is_null() {
            return None;
        }
        let base = module as *const u8;
        if !is_readable_committed_range(base, 0x1000) {
            return None;
        }
        let hdr_slice = std::slice::from_raw_parts(base, 0x1000);
        let info = parse_pe32_sections_from_headers(hdr_slice)?;
        let text_len = info.text.virtual_size;
        let rdata_len = info.rdata.virtual_size;
        if !is_readable_committed_range(base.add(info.text.virtual_address), text_len)
            || !is_readable_committed_range(base.add(info.rdata.virtual_address), rdata_len)
        {
            return None;
        }
        let text = std::slice::from_raw_parts(base.add(info.text.virtual_address), text_len);
        let rdata = std::slice::from_raw_parts(base.add(info.rdata.virtual_address), rdata_len);
        let data = if let Some(ds) = info.data {
            let dlen = ds.virtual_size.min(ds.raw_size);
            if dlen > 0 && is_readable_committed_range(base.add(ds.virtual_address), dlen) {
                std::slice::from_raw_parts(base.add(ds.virtual_address), dlen)
            } else {
                &[]
            }
        } else {
            &[]
        };
        Some(Self {
            info,
            runtime_base: (module as usize) as u32,
            text,
            rdata,
            data,
        })
    }

    #[inline]
    pub fn text_va(&self) -> usize {
        self.info.text.virtual_address
    }

    #[inline]
    pub fn in_text(&self, rva: usize) -> bool {
        rva >= self.text_va() && (rva - self.text_va()) < self.text.len()
    }

    #[inline]
    pub fn in_data(&self, rva: usize) -> bool {
        self.info.data.is_some_and(|d| d.contains_rva(rva))
    }

    #[inline]
    pub fn text_slice(&self, rva: usize, len: usize) -> Option<&'a [u8]> {
        if rva < self.text_va() {
            return None;
        }
        let off = rva - self.text_va();
        let end = off.checked_add(len)?;
        self.text.get(off..end)
    }

    /// Candidate base addresses used by absolute `imm32` operands inside `.text`:
    /// - `runtime_base` first (live relocated DLL loaded by Windows),
    /// - `info.image_base` second when distinct (e.g. `DONT_RESOLVE_DLL_REFERENCES` or raw disk file).
    #[inline]
    fn candidate_bases(&self) -> ([u32; 2], usize) {
        if self.runtime_base != self.info.image_base {
            ([self.runtime_base, self.info.image_base], 2)
        } else {
            ([self.runtime_base, 0], 1)
        }
    }
}

unsafe fn is_readable_committed_range(ptr: *const u8, len: usize) -> bool {
    if ptr.is_null() || len == 0 {
        return false;
    }
    const READABLE_MASK: u32 = PAGE_READONLY
        | PAGE_READWRITE
        | PAGE_WRITECOPY
        | PAGE_EXECUTE_READ
        | PAGE_EXECUTE_READWRITE
        | PAGE_EXECUTE_WRITECOPY;
    let start = ptr as usize;
    let Some(end) = start.checked_add(len) else {
        return false;
    };
    let mut cur = start;
    while cur < end {
        let mut mbi: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
        if VirtualQuery(
            cur as *const std::ffi::c_void,
            &mut mbi,
            std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
        ) == 0
        {
            return false;
        }
        if mbi.State != MEM_COMMIT
            || (mbi.Protect & (PAGE_NOACCESS | PAGE_GUARD)) != 0
            || (mbi.Protect & READABLE_MASK) == 0
        {
            return false;
        }
        let region_end = (mbi.BaseAddress as usize).saturating_add(mbi.RegionSize);
        if region_end <= cur {
            return false;
        }
        cur = region_end;
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UniqueMatch {
    Found(usize),
    NotFound,
    Ambiguous(usize),
}

/// Fast masked Array-of-Bytes search returning all matching byte offsets inside `haystack`.
pub fn find_aob_all(haystack: &[u8], pattern: &[Option<u8>]) -> Vec<usize> {
    let mut out = Vec::new();
    let plen = pattern.len();
    if plen == 0 || plen > haystack.len() {
        return out;
    }
    let Some((anchor_idx, anchor_byte)) = pattern
        .iter()
        .enumerate()
        .find_map(|(i, b)| b.map(|v| (i, v)))
    else {
        return out;
    };
    let tail_after_anchor = plen - anchor_idx;
    let limit = haystack.len() - tail_after_anchor + 1;
    let mut pos = anchor_idx;
    while pos < limit {
        let Some(rel) = haystack[pos..limit].iter().position(|&b| b == anchor_byte) else {
            break;
        };
        let hit = pos + rel;
        let start = hit - anchor_idx;
        let window = &haystack[start..start + plen];
        let mut matched = true;
        for (j, want) in pattern.iter().enumerate() {
            if let Some(b) = *want {
                if window[j] != b {
                    matched = false;
                    break;
                }
            }
        }
        if matched {
            out.push(start);
        }
        pos = hit + 1;
    }
    out
}

/// Masked Array-of-Bytes search requiring strict uniqueness (`count == 1`).
/// Stops early once a second match is found so ambiguous patterns never scan needlessly.
pub fn find_aob_unique(haystack: &[u8], pattern: &[Option<u8>]) -> UniqueMatch {
    let plen = pattern.len();
    if plen == 0 || plen > haystack.len() {
        return UniqueMatch::NotFound;
    }
    let Some((anchor_idx, anchor_byte)) = pattern
        .iter()
        .enumerate()
        .find_map(|(i, b)| b.map(|v| (i, v)))
    else {
        return UniqueMatch::NotFound;
    };
    let tail_after_anchor = plen - anchor_idx;
    let limit = haystack.len() - tail_after_anchor + 1;
    let mut pos = anchor_idx;
    let mut first: Option<usize> = None;
    let mut count = 0usize;
    while pos < limit {
        let Some(rel) = haystack[pos..limit].iter().position(|&b| b == anchor_byte) else {
            break;
        };
        let hit = pos + rel;
        let start = hit - anchor_idx;
        let window = &haystack[start..start + plen];
        let mut matched = true;
        for (j, want) in pattern.iter().enumerate() {
            if let Some(b) = *want {
                if window[j] != b {
                    matched = false;
                    break;
                }
            }
        }
        if matched {
            count += 1;
            if first.is_none() {
                first = Some(start);
            } else {
                return UniqueMatch::Ambiguous(count);
            }
        }
        pos = hit + 1;
    }
    match first {
        Some(off) => UniqueMatch::Found(off),
        None => UniqueMatch::NotFound,
    }
}

/// Fast exact byte-sequence search returning all offsets in `haystack`.
pub fn find_bytes_all(haystack: &[u8], needle: &[u8]) -> Vec<usize> {
    let mut out = Vec::new();
    let nlen = needle.len();
    if nlen == 0 || nlen > haystack.len() {
        return out;
    }
    let first = needle[0];
    let limit = haystack.len() - nlen + 1;
    let mut pos = 0usize;
    while pos < limit {
        let Some(rel) = haystack[pos..limit].iter().position(|&b| b == first) else {
            break;
        };
        let start = pos + rel;
        if &haystack[start..start + nlen] == needle {
            out.push(start);
        }
        pos = start + 1;
    }
    out
}

#[inline]
fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    let nlen = needle.len();
    if nlen == 0 || nlen > haystack.len() {
        return false;
    }
    let first = needle[0];
    let limit = haystack.len() - nlen + 1;
    let mut pos = 0usize;
    while pos < limit {
        let Some(rel) = haystack[pos..limit].iter().position(|&b| b == first) else {
            return false;
        };
        let start = pos + rel;
        if &haystack[start..start + nlen] == needle {
            return true;
        }
        pos = start + 1;
    }
    false
}

/// Decodes a 5-byte x86 relative branch (`E8 rel32` CALL or `E9 rel32` JMP) at `instr_rva` inside
/// `.text`, returning `(opcode, target_rva)` ONLY if the decoded target falls strictly inside `.text`.
#[inline]
pub fn decode_rel32_branch(text: &[u8], text_va: usize, instr_rva: usize) -> Option<(u8, usize)> {
    if instr_rva < text_va {
        return None;
    }
    let off = instr_rva - text_va;
    let slice = text.get(off..off.checked_add(5)?)?;
    let op = slice[0];
    if op != 0xE8 && op != 0xE9 {
        return None;
    }
    let rel = i32::from_le_bytes([slice[1], slice[2], slice[3], slice[4]]) as i64;
    let target = (instr_rva as i64).checked_add(5)?.checked_add(rel)?;
    if target < text_va as i64 {
        return None;
    }
    let target_rva = target as usize;
    if target_rva - text_va < text.len() {
        Some((op, target_rva))
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextXrefKind {
    PushImm32,
    MovRegImm32(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextXref {
    pub instr_rva: usize,
    pub kind: TextXrefKind,
}

/// Scans `.text` for `push imm32` (`68 <target_va>`) and `mov r32, imm32` (`B8..BF <target_va>`)
/// referencing an exact 32-bit virtual address (e.g. a `.rdata` string or `.data` RTTI/global).
pub fn find_imm32_xrefs_in_text(text: &[u8], text_va: usize, target_va: u32) -> Vec<TextXref> {
    let imm = target_va.to_le_bytes();
    let mut out = Vec::new();
    for off in find_bytes_all(text, &imm) {
        if off == 0 {
            continue;
        }
        let op = text[off - 1];
        let kind = if op == 0x68 {
            Some(TextXrefKind::PushImm32)
        } else if (0xB8..=0xBF).contains(&op) {
            Some(TextXrefKind::MovRegImm32(op - 0xB8))
        } else {
            None
        };
        if let Some(kind) = kind {
            out.push(TextXref {
                instr_rva: text_va + off - 1,
                kind,
            });
        }
    }
    out
}

/// Finds a unique exact NUL-terminated ASCII string in `.rdata`, ignoring suffixes embedded inside
/// a longer printable ASCII string (`0x20..=0x7E` immediately preceding) while accepting strings
/// placed right after NUL padding or binary constants/vtables (e.g. a 32-bit pointer ending in `0x10`).
pub fn find_rdata_cstr_unique(image: &PeImageView<'_>, needle_with_nul: &[u8]) -> UniqueMatch {
    let hits = find_bytes_all(image.rdata, needle_with_nul);
    let mut first: Option<usize> = None;
    let mut count = 0usize;
    for off in hits {
        if off > 0 && (0x20..=0x7E).contains(&image.rdata[off - 1]) {
            continue;
        }
        count += 1;
        if first.is_none() {
            first = Some(image.info.rdata.virtual_address + off);
        } else {
            return UniqueMatch::Ambiguous(count);
        }
    }
    match first {
        Some(rva) => UniqueMatch::Found(rva),
        None => UniqueMatch::NotFound,
    }
}

/// Finds all direct `E8 rel32` CALL sites in `.text` whose target equals `target_rva`.
pub fn find_e8_callers_in_text(text: &[u8], text_va: usize, target_rva: usize) -> Vec<usize> {
    let mut out = Vec::new();
    if text.len() < 5 {
        return out;
    }
    let limit = text.len() - 4;
    let mut pos = 0usize;
    while pos < limit {
        let Some(rel_pos) = text[pos..limit].iter().position(|&b| b == 0xE8) else {
            break;
        };
        let off = pos + rel_pos;
        let rel = i32::from_le_bytes([text[off + 1], text[off + 2], text[off + 3], text[off + 4]])
            as i64;
        let call_rva = text_va + off;
        let dst = (call_rva as i64) + 5 + rel;
        if dst == target_rva as i64 {
            out.push(call_rva);
        }
        pos = off + 1;
    }
    out
}

/// Checks whether at least one direct `E8 rel32` call in `.text` targets `target_rva`.
fn has_any_e8_caller(text: &[u8], text_va: usize, target_rva: usize) -> bool {
    if text.len() < 5 {
        return false;
    }
    let limit = text.len() - 4;
    let mut pos = 0usize;
    while pos < limit {
        let Some(rel_pos) = text[pos..limit].iter().position(|&b| b == 0xE8) else {
            break;
        };
        let off = pos + rel_pos;
        let rel = i32::from_le_bytes([text[off + 1], text[off + 2], text[off + 3], text[off + 4]])
            as i64;
        if (text_va as i64) + (off as i64) + 5 + rel == target_rva as i64 {
            return true;
        }
        pos = off + 1;
    }
    false
}

/// Walks backward from `inside_rva` (up to `max_back` bytes) to find the enclosing function's
/// entry RVA, confirmed by BOTH a function padding/epilogue boundary (`0xCC`/`0x90`/`0xC3`/
/// `ret imm16`) AND at least one direct `E8` caller in `.text`.
fn find_enclosing_func_start(
    image: &PeImageView<'_>,
    inside_rva: usize,
    max_back: usize,
) -> Option<usize> {
    let text_va = image.text_va();
    if inside_rva < text_va || inside_rva - text_va >= image.text.len() {
        return None;
    }
    let start_off = inside_rva - text_va;
    let lo_off = start_off.saturating_sub(max_back);
    for off in (lo_off..=start_off).rev() {
        let rva = text_va + off;
        let is_boundary = if off == 0 {
            true
        } else {
            let prev = image.text[off - 1];
            let prev_is_ret_imm =
                off >= 3 && image.text[off - 3] == 0xC2 && image.text[off - 1] == 0x00;
            prev == 0xCC
                || ((rva & 0xF) == 0 && (prev == 0x90 || prev == 0xC3 || prev_is_ret_imm))
        };
        if is_boundary && has_any_e8_caller(image.text, text_va, rva) {
            return Some(rva);
        }
    }
    None
}

// ============================================================================
// Prototype Engine Subsystem Resolvers (Pure, Compiler-Resilient, Unique-Only)
// ============================================================================

/// Primary AoB for `LightingManager::CollectFrameLights` (`mov eax, 0x201C; call __chkstk; ...`
/// clearing `all_lights`, `active_lights`, and `sorted_point_lights`). Identical on `18E4` & `D331`.
const COLLECT_LIGHTS_AOB_PRIMARY: &[Option<u8>] = &[
    Some(0xB8), Some(0x1C), Some(0x20), Some(0x00), Some(0x00), // mov eax, 201Ch
    Some(0xE8), None, None, None, None,                         // call __chkstk
    Some(0x53), Some(0x55), Some(0x56), Some(0x8B), Some(0xF1), // push ebx; push ebp; push esi; mov esi, ecx
    Some(0x8B), Some(0x46), Some(0x04),                         // mov eax, [esi+4]
    Some(0x57),                                                 // push edi
    Some(0x8D), Some(0x7E), Some(0x04),                         // lea edi, [esi+4]
    Some(0x89), Some(0x47), Some(0x04),                         // mov [edi+4], eax
    Some(0x8B), Some(0x4E), Some(0x14),                         // mov ecx, [esi+14h]
];

/// Primary AoB for `Frustum::TestSphereWorld` (`sphere_rva`). Identical on `18E4` & `D331`.
const SPHERE_AOB_PRIMARY: &[Option<u8>] = &[
    Some(0x83), Some(0xEC), Some(0x0C),             // sub esp, 0Ch
    Some(0x56),                                     // push esi
    Some(0x8B), Some(0xF1),                         // mov esi, ecx
    Some(0x8B), Some(0x4C), Some(0x24), Some(0x14), // mov ecx, [esp+14h]
    Some(0x8D), Some(0x44), Some(0x24), Some(0x04), // lea eax, [esp+4]
    Some(0x50), Some(0x51),                         // push eax; push ecx
    Some(0x8D), Some(0x4E), Some(0x50),             // lea ecx, [esi+50h]
    Some(0xE8), None, None, None, None,             // call Matrix::TransformPoint
    Some(0xD9), Some(0x44), Some(0x24), Some(0x18), // fld dword ptr [esp+18h]
    Some(0x51),                                     // push ecx
    Some(0xD9), Some(0x1C), Some(0x24),             // fstp dword ptr [esp]
    Some(0x8D), Some(0x54), Some(0x24), Some(0x08), // lea edx, [esp+8]
    Some(0x52),                                     // push edx
    Some(0x8B), Some(0xCE),                         // mov ecx, esi
    Some(0xE8), None, None, None, None,             // call Frustum::TestSphereViewSpace
    Some(0x5E),                                     // pop esi
    Some(0x83), Some(0xC4), Some(0x0C),             // add esp, 0Ch
    Some(0xC2), Some(0x08), Some(0x00),             // ret 8
];

/// Register-agnostic fallback AoB for `Frustum::TestSphereWorld` (`sphere_rva`).
const SPHERE_AOB_RELAXED: &[Option<u8>] = &[
    Some(0x83), Some(0xEC), Some(0x0C),
    None,
    Some(0x8B), None,
    Some(0x8B), None, Some(0x24), Some(0x14),
    Some(0x8D), None, Some(0x24), Some(0x04),
    None, None,
    Some(0x8D), None, Some(0x50),
    Some(0xE8), None, None, None, None,
    Some(0xD9), Some(0x44), Some(0x24), Some(0x18),
    None,
    Some(0xD9), Some(0x1C), Some(0x24),
    Some(0x8D), None, Some(0x24), Some(0x08),
    None,
    Some(0x8B), None,
    Some(0xE8), None, None, None, None,
    None,
    Some(0x83), Some(0xC4), Some(0x0C),
    Some(0xC2), Some(0x08), Some(0x00),
];

/// Prologue AoB for `MainRenderer::RenderMainView` (`main_view_rva`), used only as a fallback
/// when the `combined_rva` call-graph anchor is unavailable.
const MAIN_VIEW_PROLOGUE_AOB: &[Option<u8>] = &[
    Some(0x83), Some(0xEC), Some(0x6C),             // sub esp, 6Ch
    Some(0x53),                                     // push ebx
    Some(0x8B), Some(0x5C), Some(0x24), Some(0x74), // mov ebx, [esp+74h]
];

fn resolve_lights_in_pe(image: &PeImageView<'_>) -> Result<LightsOffsets, &'static str> {
    let text_va = image.text_va();
    let validate_lights_fn = |fn_rva: usize| -> bool {
        let Some(body) = image.text_slice(fn_rva, 0x160) else {
            return false;
        };
        if body[0] != 0xB8 || body[5] != 0xE8 {
            return false;
        }
        let frame_size = u32::from_le_bytes([body[1], body[2], body[3], body[4]]);
        if !(0x2000..=0x2200).contains(&frame_size) {
            return false;
        }
        if decode_rel32_branch(image.text, text_va, fn_rva + 5).is_none() {
            return false;
        }
        // Confirm `pure3d::Light::light_type` (+0x18C) inspection inside CollectFrameLights.
        contains_bytes(body, &[0x8C, 0x01, 0x00, 0x00])
    };

    // Strategy 1: Masked AoB on CollectFrameLights prologue + vector clears.
    match find_aob_unique(image.text, COLLECT_LIGHTS_AOB_PRIMARY) {
        UniqueMatch::Found(off) => {
            let rva = text_va + off;
            if validate_lights_fn(rva) {
                return Ok(LightsOffsets {
                    collect_frame_lights_rva: rva,
                });
            }
            return Err("lights_validation_failed");
        }
        UniqueMatch::Ambiguous(_) => return Err("lights_aob_ambiguous"),
        UniqueMatch::NotFound => {}
    }

    // Strategy 2: RTTI TypeDescriptor xref fallback (`.?AVProtoLightUserData@pure3d@@` +
    // `.?AVLightUserData@pure3d@@` dynamic_cast inside CollectFrameLights).
    // Tolerates stack-frame size variation (`0x2000..=0x2200`) across builds.
    let Some(data_sec) = image.info.data else {
        return Err("lights_not_found");
    };
    let light_hits = find_bytes_all(image.data, b".?AVLightUserData@pure3d@@\0");
    let proto_hits = find_bytes_all(image.data, b".?AVProtoLightUserData@pure3d@@\0");
    if light_hits.len() != 1 || proto_hits.len() != 1 || light_hits[0] < 8 || proto_hits[0] < 8 {
        return Err("lights_not_found");
    }
    let td_light_rva = data_sec.virtual_address + light_hits[0] - 8;
    let td_proto_rva = data_sec.virtual_address + proto_hits[0] - 8;

    let (bases, base_count) = image.candidate_bases();
    let mut found_rvas = Vec::new();
    for &ref_base in &bases[..base_count] {
        let mut seq = [0u8; 14];
        seq[0] = 0x6A;
        seq[1] = 0x00;
        seq[2] = 0x68;
        seq[3..7].copy_from_slice(&ref_base.wrapping_add(td_proto_rva as u32).to_le_bytes());
        seq[7] = 0x68;
        seq[8..12].copy_from_slice(&ref_base.wrapping_add(td_light_rva as u32).to_le_bytes());
        seq[12] = 0x6A;
        seq[13] = 0x00;

        for hit_off in find_bytes_all(image.text, &seq) {
            let lo = hit_off.saturating_sub(0x240);
            for off in (lo..=hit_off.saturating_sub(10)).rev() {
                if image.text[off] == 0xB8 && image.text[off + 5] == 0xE8 {
                    let fn_rva = text_va + off;
                    if validate_lights_fn(fn_rva) {
                        if !found_rvas.contains(&fn_rva) {
                            found_rvas.push(fn_rva);
                        }
                        break;
                    }
                }
            }
        }
        if !found_rvas.is_empty() {
            break;
        }
    }
    match found_rvas.len() {
        1 => Ok(LightsOffsets {
            collect_frame_lights_rva: found_rvas[0],
        }),
        0 => Err("lights_not_found"),
        _ => Err("lights_rtti_ambiguous"),
    }
}

struct TaskRegSite {
    ref_base: u32,
    global_id_rva: usize,
    entry_rva: usize,
}

/// Resolves `push &g_task_id; push task_entry; push "<task_name>"; call RegisterTask` via `.rdata`
/// string xref in `.text`, handling relocated runtime bases, un-relocated disk bases, vtable-adjacent
/// strings without leading NUL, and MSVC `/GF` string tail-merging while enforcing strict xref uniqueness.
fn resolve_task_registration(
    image: &PeImageView<'_>,
    task_name_nul: &[u8],
) -> Result<TaskRegSite, &'static str> {
    let str_offs = find_bytes_all(image.rdata, task_name_nul);
    if str_offs.is_empty() {
        return Err("task_str_missing");
    }
    let text_va = image.text_va();
    let (bases, base_count) = image.candidate_bases();
    for &ref_base in &bases[..base_count] {
        let mut xrefs: Vec<TextXref> = Vec::new();
        for &off in &str_offs {
            let str_rva = image.info.rdata.virtual_address + off;
            let str_va = ref_base.wrapping_add(str_rva as u32);
            for x in find_imm32_xrefs_in_text(image.text, text_va, str_va) {
                if matches!(x.kind, TextXrefKind::PushImm32) {
                    xrefs.push(x);
                }
            }
        }
        if xrefs.is_empty() {
            continue;
        }
        if xrefs.len() > 1 {
            return Err("task_xref_ambiguous");
        }
        let reg_rva = xrefs[0].instr_rva;
        // Verify RegisterTask call immediately follows `push "<name>"` (within +5..+12 bytes).
        let has_call = (5..=12usize)
            .any(|d| decode_rel32_branch(image.text, text_va, reg_rva + d).is_some_and(|(op, _)| op == 0xE8));
        if !has_call {
            return Err("task_reg_no_call");
        }

        // Fast exact adjacent form: `push &g_id` (-10), `push entry` (-5), `push name` (0).
        if let Some(pre) = image.text_slice(reg_rva.saturating_sub(10), 10) {
            if pre[0] == 0x68 && pre[5] == 0x68 {
                let g_va = u32::from_le_bytes([pre[1], pre[2], pre[3], pre[4]]);
                let fn_va = u32::from_le_bytes([pre[6], pre[7], pre[8], pre[9]]);
                let g_rva = g_va.wrapping_sub(ref_base) as usize;
                let fn_rva = fn_va.wrapping_sub(ref_base) as usize;
                if image.in_data(g_rva) && image.in_text(fn_rva) {
                    return Ok(TaskRegSite {
                        ref_base,
                        global_id_rva: g_rva,
                        entry_rva: fn_rva,
                    });
                }
            }
        }

        // General fallback: scan `[-24..0)` before `push name` for one `.data` push and one `.text` push.
        if let Some(pre) = image.text_slice(reg_rva.saturating_sub(24), 24) {
            let mut g_rvas = Vec::new();
            let mut fn_rvas = Vec::new();
            for i in 0..=pre.len().saturating_sub(5) {
                if pre[i] == 0x68 {
                    let va = u32::from_le_bytes([pre[i + 1], pre[i + 2], pre[i + 3], pre[i + 4]]);
                    let rva = va.wrapping_sub(ref_base) as usize;
                    if image.in_data(rva) && !g_rvas.contains(&rva) {
                        g_rvas.push(rva);
                    } else if image.in_text(rva) && !fn_rvas.contains(&rva) {
                        fn_rvas.push(rva);
                    }
                }
            }
            if g_rvas.len() == 1 && fn_rvas.len() == 1 {
                return Ok(TaskRegSite {
                    ref_base,
                    global_id_rva: g_rvas[0],
                    entry_rva: fn_rvas[0],
                });
            }
        }
        return Err("task_reg_layout_mismatch");
    }
    Err("task_xref_missing")
}

fn collect_e8_calls_before_ret(
    image: &PeImageView<'_>,
    fn_rva: usize,
    max_len: usize,
) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let Some(body) = image.text_slice(fn_rva, max_len) else {
        return out;
    };
    let text_va = image.text_va();
    for k in 0..body.len() {
        if body[k] == 0xC3 {
            break;
        }
        if body[k] == 0xE8 {
            if let Some((0xE8, tgt)) = decode_rel32_branch(image.text, text_va, fn_rva + k) {
                out.push((fn_rva + k, tgt));
            }
        }
    }
    out
}

/// Finds the unique task-creator function (`create_rva` or `combined_rva`) referencing `global_id_rva`
/// alongside the task slot stride (`imul reg, reg, 0xE0`) and descriptor base (`+0x4A0`).
fn resolve_task_creator_from_global(
    image: &PeImageView<'_>,
    ref_base: u32,
    global_id_rva: usize,
) -> Result<usize, &'static str> {
    let target_va = ref_base.wrapping_add(global_id_rva as u32);
    let pat = target_va.to_le_bytes();
    let text_va = image.text_va();
    let mut hits = Vec::new();
    for off in find_bytes_all(image.text, &pat) {
        let rva = text_va + off;
        let Some(ctx) = image.text_slice(rva.saturating_sub(0x40), 0x60) else {
            continue;
        };
        if contains_bytes(ctx, &[0xE0, 0x00, 0x00, 0x00])
            && contains_bytes(ctx, &[0xA0, 0x04, 0x00, 0x00])
        {
            if let Some(fn_start) = find_enclosing_func_start(image, rva, 0xA0) {
                if !hits.contains(&fn_start) {
                    hits.push(fn_start);
                }
            }
        }
    }
    match hits.len() {
        1 => Ok(hits[0]),
        0 => Err("creator_not_found"),
        _ => Err("creator_ambiguous"),
    }
}

fn resolve_main_view_from_combined(
    image: &PeImageView<'_>,
    combined_rva: usize,
) -> Result<MainViewOffsets, &'static str> {
    let callers = find_e8_callers_in_text(image.text, image.text_va(), combined_rva);
    let mut hits = Vec::new();
    for call_rva in callers {
        let Some(post) = image.text_slice(call_rva + 5, 0x24) else {
            continue;
        };
        let Some(pre) = image.text_slice(call_rva.saturating_sub(0x100), 0x100) else {
            continue;
        };
        // Main view extracts all 6 frustum planes (`push 10h, 20h, 8, 4, 1, 2`), passes `push 6`,
        // calls `combined_rva`, and returns `ret 8` (`C2 08 00`).
        let has_planes = contains_bytes(pre, &[0x6A, 0x10])
            && contains_bytes(pre, &[0x6A, 0x20])
            && contains_bytes(pre, &[0x6A, 0x08])
            && contains_bytes(pre, &[0x6A, 0x04])
            && contains_bytes(pre, &[0x6A, 0x01])
            && contains_bytes(pre, &[0x6A, 0x02])
            && contains_bytes(pre, &[0x6A, 0x06]);
        if has_planes && contains_bytes(post, &[0xC2, 0x08, 0x00]) {
            if let Some(fn_rva) = find_enclosing_func_start(image, call_rva, 0x140) {
                let entry = MainViewOffsets {
                    main_view_rva: fn_rva,
                    main_renderer_call_rva: call_rva,
                };
                if !hits.contains(&entry) {
                    hits.push(entry);
                }
            }
        }
    }
    match hits.len() {
        1 => Ok(hits[0]),
        0 => Err("main_view_not_found"),
        _ => Err("main_view_ambiguous"),
    }
}

fn resolve_main_view_standalone(image: &PeImageView<'_>) -> Result<MainViewOffsets, &'static str> {
    let text_va = image.text_va();
    let mut hits = Vec::new();
    for off in find_aob_all(image.text, MAIN_VIEW_PROLOGUE_AOB) {
        let fn_rva = text_va + off;
        let Some(body) = image.text_slice(fn_rva, 0x110) else {
            continue;
        };
        let has_planes = contains_bytes(body, &[0x6A, 0x10])
            && contains_bytes(body, &[0x6A, 0x20])
            && contains_bytes(body, &[0x6A, 0x08])
            && contains_bytes(body, &[0x6A, 0x04])
            && contains_bytes(body, &[0x6A, 0x01])
            && contains_bytes(body, &[0x6A, 0x02])
            && contains_bytes(body, &[0x6A, 0x06]);
        if !has_planes {
            continue;
        }
        let Some(ret_off) = find_bytes_all(body, &[0xC2, 0x08, 0x00]).into_iter().next() else {
            continue;
        };
        let lo = ret_off.saturating_sub(0x30);
        let mut call_rva = None;
        for k in (lo..=ret_off.saturating_sub(5)).rev() {
            if body[k] == 0xE8
                && decode_rel32_branch(image.text, text_va, fn_rva + k).is_some()
            {
                call_rva = Some(fn_rva + k);
                break;
            }
        }
        if let Some(c) = call_rva {
            hits.push(MainViewOffsets {
                main_view_rva: fn_rva,
                main_renderer_call_rva: c,
            });
        }
    }
    match hits.len() {
        1 => Ok(hits[0]),
        0 => Err("main_view_not_found"),
        _ => Err("main_view_ambiguous"),
    }
}

fn resolve_sphere_and_prep_calls(
    image: &PeImageView<'_>,
) -> Result<(usize, usize, usize), &'static str> {
    let text_va = image.text_va();
    let sphere_rva = match find_aob_unique(image.text, SPHERE_AOB_PRIMARY) {
        UniqueMatch::Found(off) => text_va + off,
        UniqueMatch::Ambiguous(_) => return Err("sphere_aob_ambiguous"),
        UniqueMatch::NotFound => match find_aob_unique(image.text, SPHERE_AOB_RELAXED) {
            UniqueMatch::Found(off) => text_va + off,
            UniqueMatch::NotFound => return Err("sphere_not_found"),
            UniqueMatch::Ambiguous(_) => return Err("sphere_aob_ambiguous"),
        },
    };
    // Structural check: both internal calls (`+0x13` TransformPoint and `+0x27` ViewSpace test)
    // must decode cleanly into `.text`.
    if decode_rel32_branch(image.text, text_va, sphere_rva + 0x13).is_none()
        || decode_rel32_branch(image.text, text_va, sphere_rva + 0x27).is_none()
    {
        return Err("sphere_branch_invalid");
    }

    let callers = find_e8_callers_in_text(image.text, text_va, sphere_rva);
    let mut prep_calls = Vec::new();
    for call_rva in callers {
        let Some(pre) = image.text_slice(call_rva.saturating_sub(0x58), 0x58) else {
            continue;
        };
        let Some(post) = image.text_slice(call_rva + 5, 0x18) else {
            continue;
        };
        // Both light-preparation callers load the light bounding sphere `[reg+0xE8..0xF4]`
        // and immediately branch via `test al, al; je rel32` (`84 C0 0F 84`).
        let loads_sphere = contains_bytes(pre, &[0xE8, 0x00, 0x00, 0x00])
            && contains_bytes(pre, &[0xEC, 0x00, 0x00, 0x00])
            && contains_bytes(pre, &[0xF0, 0x00, 0x00, 0x00])
            && contains_bytes(pre, &[0xF4, 0x00, 0x00, 0x00]);
        if loads_sphere && post.len() >= 4 && post[..4] == [0x84, 0xC0, 0x0F, 0x84] {
            prep_calls.push(call_rva);
        }
    }
    prep_calls.sort_unstable();
    if prep_calls.len() != 2 {
        return Err(if prep_calls.is_empty() {
            "prep_calls_not_found"
        } else {
            "prep_calls_count_mismatch"
        });
    }
    Ok((sphere_rva, prep_calls[0], prep_calls[1]))
}

/// Pure signature + call-graph resolver operating solely on a validated `PeImageView` (zero
/// hardcoded RVAs, strict uniqueness checking, isolated per-subsystem failure reporting).
pub fn scan_engine_pe_image(image: &PeImageView<'_>) -> EngineScanResult {
    let (lights, lights_status) = match resolve_lights_in_pe(image) {
        Ok(l) => (Some(l), "ok"),
        Err(reason) => (None, reason),
    };

    // Resolve task-registration anchors (`pure3dVisibilityTest` & `pure3dVisibilityOcclusionTest`).
    let task_graph: Result<(usize, usize, usize, usize, usize, usize), &'static str> = (|| {
        let vis_reg = resolve_task_registration(image, b"pure3dVisibilityTest\0")?;
        let occ_reg = resolve_task_registration(image, b"pure3dVisibilityOcclusionTest\0")?;

        let vis_calls = collect_e8_calls_before_ret(image, vis_reg.entry_rva, 0x30);
        let comb_calls = collect_e8_calls_before_ret(image, occ_reg.entry_rva, 0x60);
        let visibility_rva = vis_calls
            .first()
            .map(|&(_, t)| t)
            .ok_or("vis_entry_no_call")?;
        if comb_calls.first().map(|&(_, t)| t) != Some(visibility_rva) {
            return Err("vis_entry_mismatch");
        }
        // Structural validation of `visibility_rva`: bitmask word-count calculation
        // (`shr r32, 3` (`C1 E8..EF 03`) and `shr r32, 2` (`C1 E8..EF 02`)) — register- and
        // scheduling-agnostic across compiler builds.
        let vis_body = image
            .text_slice(visibility_rva, 0x50)
            .ok_or("vis_body_oob")?;
        let has_shr_imm = |imm: u8| -> bool {
            vis_body
                .windows(3)
                .any(|w| w[0] == 0xC1 && (0xE8..=0xEF).contains(&w[1]) && w[2] == imm)
        };
        if !has_shr_imm(3) || !has_shr_imm(2) {
            return Err("vis_body_invalid");
        }

        // Resolve `occlusion_rva` by walking callees of `occ_reg.entry_rva` and finding the unique
        // inner callee containing the occluder-entry division magic `0xDD67C8A7` (`sizeof = 0x94`).
        let mut occ_hits = Vec::new();
        for &(_, callee) in comb_calls.iter().skip(1) {
            let Some(body) = image.text_slice(callee, 0x1C0) else {
                continue;
            };
            if !contains_bytes(body, &[0xA7, 0xC8, 0x67, 0xDD]) {
                continue;
            }
            for k in 0..body.len().saturating_sub(5) {
                if body[k] == 0xE8 {
                    if let Some((0xE8, tgt)) =
                        decode_rel32_branch(image.text, image.text_va(), callee + k)
                    {
                        if let Some(tb) = image.text_slice(tgt, 0x40) {
                            if contains_bytes(tb, &[0xA7, 0xC8, 0x67, 0xDD])
                                && !occ_hits.contains(&tgt)
                            {
                                occ_hits.push(tgt);
                            }
                        }
                    }
                }
            }
        }
        if occ_hits.len() != 1 {
            return Err(if occ_hits.is_empty() {
                "occlusion_not_found"
            } else {
                "occlusion_ambiguous"
            });
        }
        let occlusion_rva = occ_hits[0];

        let create_rva =
            resolve_task_creator_from_global(image, vis_reg.ref_base, vis_reg.global_id_rva)?;
        let combined_rva =
            resolve_task_creator_from_global(image, occ_reg.ref_base, occ_reg.global_id_rva)?;

        // Resolve the 2 alternate renderer task-creation callers of `create_rva`
        // (both store into `[obj + idx*4 + 0x148]` and end with `ret 0Ch`).
        let create_callers = find_e8_callers_in_text(image.text, image.text_va(), create_rva);
        let mut rend_calls = Vec::new();
        for c in create_callers {
            if let Some(post) = image.text_slice(c + 5, 0x24) {
                if contains_bytes(post, &[0x48, 0x01, 0x00, 0x00])
                    && contains_bytes(post, &[0xC2, 0x0C, 0x00])
                {
                    rend_calls.push(c);
                }
            }
        }
        rend_calls.sort_unstable();
        if rend_calls.len() != 2 {
            return Err(if rend_calls.is_empty() {
                "renderer_calls_not_found"
            } else {
                "renderer_calls_count_mismatch"
            });
        }

        Ok((
            visibility_rva,
            occlusion_rva,
            create_rva,
            combined_rva,
            rend_calls[0],
            rend_calls[1],
        ))
    })();

    // MainView resolves via `combined_rva` call-graph first, or standalone AoB fallback if culling
    // task strings were absent — keeping `[V51-MAIN-VIEW]` isolated from culling failures.
    let (main_view, main_view_status) = match task_graph {
        Ok((_, _, _, combined_rva, _, _)) => {
            match resolve_main_view_from_combined(image, combined_rva) {
                Ok(mv) => (Some(mv), "ok"),
                Err(reason) => match resolve_main_view_standalone(image) {
                    Ok(mv) => (Some(mv), "ok"),
                    Err(_) => (None, reason),
                },
            }
        }
        Err(_) => match resolve_main_view_standalone(image) {
            Ok(mv) => (Some(mv), "ok"),
            Err(reason) => (None, reason),
        },
    };

    let (visibility, visibility_status) = match (task_graph, main_view) {
        (
            Ok((
                visibility_rva,
                occlusion_rva,
                create_rva,
                combined_rva,
                renderer_call_a_rva,
                renderer_call_b_rva,
            )),
            Some(mv),
        ) => {
            // Confirm `main_renderer_call_rva` actually calls `combined_rva`.
            let main_call_ok =
                decode_rel32_branch(image.text, image.text_va(), mv.main_renderer_call_rva)
                    == Some((0xE8, combined_rva));
            if !main_call_ok {
                (None, "main_call_target_mismatch")
            } else {
                match resolve_sphere_and_prep_calls(image) {
                    Ok((sphere_rva, prep_call_a_rva, prep_call_b_rva)) => (
                        Some(VisibilityOffsets {
                            main_renderer_call_rva: mv.main_renderer_call_rva,
                            visibility_rva,
                            occlusion_rva,
                            sphere_rva,
                            prep_call_a_rva,
                            prep_call_b_rva,
                            create_rva,
                            renderer_call_a_rva,
                            renderer_call_b_rva,
                            combined_rva,
                        }),
                        "ok",
                    ),
                    Err(reason) => (None, reason),
                }
            }
        }
        (Err(reason), _) => (None, reason),
        (Ok(_), None) => (None, "main_view_missing"),
    };

    EngineScanResult {
        main_view,
        main_view_status,
        visibility,
        visibility_status,
        lights,
        lights_status,
    }
}

/// Validates a verified `KnownProfile` against live module memory on a per-subsystem basis.
fn verify_known_profile_in_module(module: HMODULE, layout: &'static EngineLayout) -> EngineScanResult {
    let base = module as *const u8;
    let check = |rva: usize, expected: &[u8]| -> bool {
        unsafe {
            let ptr = base.add(rva);
            is_readable_committed_range(ptr, expected.len())
                && std::slice::from_raw_parts(ptr, expected.len()) == expected
        }
    };

    let main_view_ok = check(layout.main_view_rva, &layout.main_view_bytes)
        && check(layout.main_renderer_call_rva, &layout.main_renderer_call_bytes);
    let main_view = main_view_ok.then_some(MainViewOffsets {
        main_view_rva: layout.main_view_rva,
        main_renderer_call_rva: layout.main_renderer_call_rva,
    });

    let vis_ok = check(layout.visibility_rva, &layout.visibility_bytes)
        && check(layout.occlusion_rva, &layout.occlusion_bytes)
        && check(layout.sphere_rva, &layout.sphere_bytes)
        && check(layout.prep_call_a_rva, &layout.prep_call_a_bytes)
        && check(layout.prep_call_b_rva, &layout.prep_call_b_bytes)
        && check(layout.create_rva, &layout.create_bytes)
        && check(layout.renderer_call_a_rva, &layout.renderer_call_a_bytes)
        && check(layout.renderer_call_b_rva, &layout.renderer_call_b_bytes)
        && check(layout.combined_rva, &layout.combined_bytes)
        && check(layout.main_renderer_call_rva, &layout.main_renderer_call_bytes);
    let visibility = vis_ok.then_some(VisibilityOffsets {
        main_renderer_call_rva: layout.main_renderer_call_rva,
        visibility_rva: layout.visibility_rva,
        occlusion_rva: layout.occlusion_rva,
        sphere_rva: layout.sphere_rva,
        prep_call_a_rva: layout.prep_call_a_rva,
        prep_call_b_rva: layout.prep_call_b_rva,
        create_rva: layout.create_rva,
        renderer_call_a_rva: layout.renderer_call_a_rva,
        renderer_call_b_rva: layout.renderer_call_b_rva,
        combined_rva: layout.combined_rva,
    });

    let lights_ok = check(
        layout.collect_frame_lights_rva,
        &layout.collect_frame_lights_bytes,
    );
    let lights = lights_ok.then_some(LightsOffsets {
        collect_frame_lights_rva: layout.collect_frame_lights_rva,
    });

    EngineScanResult {
        main_view,
        main_view_status: if main_view_ok { "ok" } else { "profile_bytes_mismatch" },
        visibility,
        visibility_status: if vis_ok { "ok" } else { "profile_bytes_mismatch" },
        lights,
        lights_status: if lights_ok { "ok" } else { "profile_bytes_mismatch" },
    }
}

fn scan_mapped_module_safely(module: HMODULE) -> EngineScanResult {
    let res = unsafe {
        seh_try(|| {
            let Some(view) = PeImageView::from_mapped_module(module) else {
                return EngineScanResult {
                    main_view: None,
                    main_view_status: "pe_parse_failed",
                    visibility: None,
                    visibility_status: "pe_parse_failed",
                    lights: None,
                    lights_status: "pe_parse_failed",
                };
            };
            scan_engine_pe_image(&view)
        })
    };
    match res {
        Ok(r) => r,
        Err(()) => EngineScanResult {
            main_view: None,
            main_view_status: "seh_fault",
            visibility: None,
            visibility_status: "seh_fault",
            lights: None,
            lights_status: "seh_fault",
        },
    }
}

/// Resolves `prototypeenginef.dll` without touching the global `OnceLock` cache.
/// When `force_signature_scan` is `true`, bypasses `KnownProfile` and runs the live PE signature
/// scanner directly (used by integration tests verifying 100% parity against the reference DLL).
pub fn resolve_engine_identity_for_module(
    module: HMODULE,
    force_signature_scan: bool,
) -> EngineIdentity {
    if module.is_null() {
        return EngineIdentity {
            module_base: 0,
            size: 0,
            sha256: String::from("unavailable"),
            mode: EngineResolveMode::Fallback,
            known_profile: None,
            main_view: None,
            main_view_status: "null_module",
            visibility: None,
            visibility_status: "null_module",
            lights: None,
            lights_status: "null_module",
        };
    }

    let (size, sha256) = match read_module_sha256(module) {
        Some((sz, hex)) => (sz, hex),
        None => (0, String::from("unavailable")),
    };

    let known = if !force_signature_scan {
        ENGINE_LAYOUTS.iter().copied().find(|l| l.sha256 == sha256)
    } else {
        None
    };

    if let Some(profile) = known {
        let verified = verify_known_profile_in_module(module, profile);
        let any_ok =
            verified.main_view.is_some() || verified.visibility.is_some() || verified.lights.is_some();
        return EngineIdentity {
            module_base: module as usize,
            size,
            sha256,
            mode: if any_ok {
                EngineResolveMode::KnownProfile
            } else {
                EngineResolveMode::Fallback
            },
            known_profile: Some(profile),
            main_view: verified.main_view,
            main_view_status: verified.main_view_status,
            visibility: verified.visibility,
            visibility_status: verified.visibility_status,
            lights: verified.lights,
            lights_status: verified.lights_status,
        };
    }

    let scanned = scan_mapped_module_safely(module);
    let any_ok =
        scanned.main_view.is_some() || scanned.visibility.is_some() || scanned.lights.is_some();
    EngineIdentity {
        module_base: module as usize,
        size,
        sha256,
        mode: if any_ok {
            EngineResolveMode::SignatureScan
        } else {
            EngineResolveMode::Fallback
        },
        known_profile: None,
        main_view: scanned.main_view,
        main_view_status: scanned.main_view_status,
        visibility: scanned.visibility,
        visibility_status: scanned.visibility_status,
        lights: scanned.lights,
        lights_status: scanned.lights_status,
    }
}

static CACHED_ENGINE_IDENTITY: OnceLock<EngineIdentity> = OnceLock::new();

fn format_engine_identity_log(id: &EngineIdentity) -> String {
    let mv_str = match id.main_view {
        Some(mv) => format!("0x{:X}(call=0x{:X})", mv.main_view_rva, mv.main_renderer_call_rva),
        None => format!("missing({})", id.main_view_status),
    };
    let cull_str = match id.visibility {
        Some(v) => format!(
            "ok(vis=0x{:X},occ=0x{:X},sph=0x{:X},prep=0x{:X}/0x{:X},crt=0x{:X},rnd=0x{:X}/0x{:X},cmb=0x{:X})",
            v.visibility_rva,
            v.occlusion_rva,
            v.sphere_rva,
            v.prep_call_a_rva,
            v.prep_call_b_rva,
            v.create_rva,
            v.renderer_call_a_rva,
            v.renderer_call_b_rva,
            v.combined_rva
        ),
        None => format!("missing({})", id.visibility_status),
    };
    let lights_str = match id.lights {
        Some(l) => format!("0x{:X}", l.collect_frame_lights_rva),
        None => format!("missing({})", id.lights_status),
    };
    format!(
        "[V22-IDENTITY] size={} sha256={} mode={} mainView={} cull={} lights={}\n",
        id.size,
        id.sha256.as_str(),
        id.mode.as_str(),
        mv_str,
        cull_str,
        lights_str
    )
}

/// Identifies and resolves `prototypeenginef.dll` strictly ONCE per process (cached in `OnceLock`),
/// emitting a single diagnostic `[V22-IDENTITY]` summary line with per-subsystem RVAs / status.
pub fn resolve_engine_identity(module: HMODULE) -> &'static EngineIdentity {
    CACHED_ENGINE_IDENTITY.get_or_init(|| {
        let id = resolve_engine_identity_for_module(module, false);
        let line = format_engine_identity_log(&id);
        log_msg!("{}", line);
        id
    })
}

// ============================================================================
// SHA-256 Fingerprinting & Backward-Compatible Wrappers
// ============================================================================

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
        log_msg!("[V22-ENGINE] Cannot read DLL fingerprint; falling back to in-memory signature scan\n");
        return None;
    }

    let mut size: i64 = 0;
    let mut ok = unsafe { GetFileSizeEx(file, &mut size) } != 0;
    let mut algorithm: BCRYPT_ALG_HANDLE = std::ptr::null_mut();
    let mut hash: BCRYPT_HASH_HANDLE = std::ptr::null_mut();
    if ok {
        ok = unsafe {
            BCryptOpenAlgorithmProvider(&mut algorithm, BCRYPT_SHA256_ALGORITHM, std::ptr::null(), 0)
        } >= 0;
    }
    if ok {
        ok = unsafe {
            BCryptCreateHash(algorithm, &mut hash, std::ptr::null_mut(), 0, std::ptr::null_mut(), 0, 0)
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
    let id = resolve_engine_identity(module);
    id.sha256 == expected
}

pub fn resolve_engine_layout(module: HMODULE) -> Option<&'static EngineLayout> {
    resolve_engine_identity(module).known_profile
}

pub fn is_verified_engine(module: HMODULE) -> bool {
    resolve_engine_identity(module).sha256 == ENGINE_SHA256_D331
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
    if hex == REMIX_BRIDGE_GTA4_1_8_0_SHA256 {
        log_msg!(
            "[V57-BRIDGE] Verified GTA IV RTX Remix 1.8.0 (xoxor4d fork) bridge size={} sha256={}\n",
            size,
            hex.as_str()
        );
        return RemixBridgeIdentity::VerifiedGta4Fork;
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
