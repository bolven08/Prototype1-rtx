#![allow(non_camel_case_types, dead_code)]

use std::ffi::c_void;

pub type MH_STATUS = i32;

pub const MH_UNKNOWN: MH_STATUS = -1;
pub const MH_OK: MH_STATUS = 0;
pub const MH_ERROR_ALREADY_INITIALIZED: MH_STATUS = 1;
pub const MH_ERROR_NOT_INITIALIZED: MH_STATUS = 2;
pub const MH_ERROR_ALREADY_CREATED: MH_STATUS = 3;
pub const MH_ERROR_NOT_CREATED: MH_STATUS = 4;
pub const MH_ERROR_ENABLED: MH_STATUS = 5;
pub const MH_ERROR_DISABLED: MH_STATUS = 6;
pub const MH_ERROR_NOT_EXECUTABLE: MH_STATUS = 7;
pub const MH_ERROR_UNSUPPORTED_FUNCTION: MH_STATUS = 8;
pub const MH_ERROR_MEMORY_ALLOC: MH_STATUS = 9;
pub const MH_ERROR_MEMORY_PROTECT: MH_STATUS = 10;
pub const MH_ERROR_MODULE_NOT_FOUND: MH_STATUS = 11;
pub const MH_ERROR_FUNCTION_NOT_FOUND: MH_STATUS = 12;

pub const MH_ALL_HOOKS: *mut c_void = std::ptr::null_mut();

extern "system" {
    fn MH_StatusToString(status: MH_STATUS) -> *const std::ffi::c_char;
    pub fn MH_Initialize() -> MH_STATUS;
    pub fn MH_Uninitialize() -> MH_STATUS;
    pub fn MH_CreateHook(
        p_target: *mut c_void,
        p_detour: *mut c_void,
        pp_original: *mut *mut c_void,
    ) -> MH_STATUS;
    pub fn MH_RemoveHook(p_target: *mut c_void) -> MH_STATUS;
    pub fn MH_EnableHook(p_target: *mut c_void) -> MH_STATUS;
    pub fn MH_DisableHook(p_target: *mut c_void) -> MH_STATUS;
}

pub(crate) fn report_stage(name: &str, stage: &str, address: *mut c_void, status: MH_STATUS) {
    let status_name = unsafe { std::ffi::CStr::from_ptr(MH_StatusToString(status)) }
        .to_string_lossy();
    crate::log_msg!("[HOOKS] {} {} at {:p}: {} ({})\n", stage, name, address, status_name, status);
}

pub(crate) unsafe fn create_tracked(
    name: &str,
    target: *mut c_void,
    detour: *mut c_void,
    original: *mut *mut c_void,
) -> MH_STATUS {
    let status = MH_CreateHook(target, detour, original);
    report_stage(name, "CREATE", target, status);
    status
}

pub(crate) unsafe fn enable_tracked(name: &str, target: *mut c_void) -> MH_STATUS {
    let status = MH_EnableHook(target);
    report_stage(name, "ENABLE", target, status);
    status
}
