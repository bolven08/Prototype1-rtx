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

#[derive(Clone, Copy)]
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
        log_msg!("[V22-ENGINE] Cannot read DLL fingerprint; fixed offsets disabled\n");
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

pub fn resolve_engine_layout(module: HMODULE) -> Option<&'static EngineLayout> {
    match read_module_sha256(module) {
        Some((size, hex)) => {
            let found = ENGINE_LAYOUTS.iter().copied().find(|l| l.sha256 == hex);
            log_msg!(
                "[V22-IDENTITY] size={} sha256={} matched={}\n",
                size,
                hex.as_str(),
                found.is_some() as i32
            );
            found
        }
        None => {
            log_msg!("[V22-IDENTITY] size=0 sha256=unavailable matched=0\n");
            None
        }
    }
}

pub fn is_verified_engine(module: HMODULE) -> bool {
    module_matches_sha256(module, ENGINE_SHA256_D331)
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
