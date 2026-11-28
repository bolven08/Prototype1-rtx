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
