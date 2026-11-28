#![allow(clippy::missing_safety_doc)]

pub mod bridge;
pub mod engine;
pub mod ffi;
pub mod log;
pub mod math;
pub mod overlay;
pub mod policy;
pub mod scopes;
pub mod shaders;
pub mod sync;

use crate::bridge::hooks::{
    active_device, install_engine_camera_hook, install_hooks, on_frame_begin, uninstall_hooks,
    G_DEVICE,
};
use crate::bridge::render_performance::{FrameRegion, RenderFrameRegion};
use crate::bridge::submission_diagnostics::submission_order;
use crate::engine::lights::install_engine_lights_hook;
use crate::engine::visibility::install_engine_visibility_hooks;
use crate::ffi::d3d9::{
    com_release, com_vtable, succeeded, D3DDEVTYPE, D3DPRESENT_PARAMETERS, DWORD, HRESULT,
    IDirect3D9, IDirect3DDevice9, D3D_SDK_VERSION, S_OK, UINT,
};
use crate::ffi::minhook::{
    MH_CreateHook, MH_EnableHook, MH_Initialize, MH_ERROR_ALREADY_INITIALIZED, MH_OK,
};
use std::ffi::c_void;
use std::sync::atomic::{AtomicPtr, Ordering};
use windows_sys::Win32::Foundation::{BOOL, CloseHandle, HINSTANCE, HMODULE, HWND, RECT, TRUE};
use windows_sys::Win32::System::LibraryLoader::{
    DisableThreadLibraryCalls, GetModuleHandleA, GetProcAddress,
};
use windows_sys::Win32::System::SystemServices::{DLL_PROCESS_ATTACH, DLL_PROCESS_DETACH};
use windows_sys::Win32::System::Threading::{CreateThread, Sleep};

type PresentFn = unsafe extern "system" fn(
    *mut IDirect3DDevice9,
    *const RECT,
    *const RECT,
    HWND,
    *const c_void,
) -> HRESULT;

type CreateDeviceFn = unsafe extern "system" fn(
    *mut IDirect3D9,
    UINT,
    D3DDEVTYPE,
    HWND,
    DWORD,
    *mut D3DPRESENT_PARAMETERS,
    *mut *mut IDirect3DDevice9,
) -> HRESULT;

type Direct3DCreate9Fn = unsafe extern "system" fn(UINT) -> *mut IDirect3D9;

static ORIG_PRESENT: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_CREATE_DEVICE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_D3D_CREATE9: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

unsafe extern "system" fn hooked_present(
    p_dev: *mut IDirect3DDevice9,
    a: *const RECT,
    b: *const RECT,
    c: HWND,
    d: *const c_void,
) -> HRESULT {
    let orig_ptr = ORIG_PRESENT.load(Ordering::Acquire);
    if !orig_ptr.is_null() {
        let orig: PresentFn = std::mem::transmute(orig_ptr);
        if p_dev == active_device() {
            let _order = submission_order().lock();
            crate::overlay::imgui_menu::render_overlay_on_present(p_dev);
            on_frame_begin(p_dev);
            let _timer = RenderFrameRegion::new(FrameRegion::Present);
            return orig(p_dev, a, b, c, d);
        }
        return orig(p_dev, a, b, c, d);
    }
    S_OK
}

unsafe fn hook_present_from_real_device(p_dev: *mut IDirect3DDevice9) {
    if p_dev.is_null() || !ORIG_PRESENT.load(Ordering::Acquire).is_null() {
        return;
    }
    let present_addr = *com_vtable(p_dev.cast()).add(17);
    let mut orig: *mut c_void = std::ptr::null_mut();
    if MH_CreateHook(present_addr, hooked_present as *mut c_void, &mut orig) == MH_OK {
        ORIG_PRESENT.store(orig, Ordering::Release);
        MH_EnableHook(present_addr);
        log_msg!("[PROTO-RTX] Hooked Present at {:p}\n", present_addr);
    }
}

unsafe fn on_device_created(p_dev: *mut IDirect3DDevice9) {
    if p_dev.is_null() || !active_device().is_null() {
        return;
    }
    G_DEVICE.store(p_dev, Ordering::Release);
    log_msg!("[PROTO-RTX] Captured real D3D9 Device: {:p}\n", p_dev);
    if install_hooks(p_dev) {
        hook_present_from_real_device(p_dev);
    } else {
        log_msg!("[V22] Device hook installation failed\n");
    }
}

unsafe extern "system" fn hooked_create_device(
    p_d3d: *mut IDirect3D9,
    adapter: UINT,
    device_type: D3DDEVTYPE,
    h_focus_window: HWND,
    behavior_flags: DWORD,
    p_presentation_parameters: *mut D3DPRESENT_PARAMETERS,
    pp_returned_device_interface: *mut *mut IDirect3DDevice9,
) -> HRESULT {
    let orig: CreateDeviceFn = std::mem::transmute(ORIG_CREATE_DEVICE.load(Ordering::Acquire));
    let hr = orig(
        p_d3d,
        adapter,
        device_type,
        h_focus_window,
        behavior_flags,
        p_presentation_parameters,
        pp_returned_device_interface,
    );
    if succeeded(hr)
        && !pp_returned_device_interface.is_null()
        && !(*pp_returned_device_interface).is_null()
    {
        on_device_created(*pp_returned_device_interface);
    }
    hr
}

unsafe extern "system" fn hooked_direct3d_create9(sdk_version: UINT) -> *mut IDirect3D9 {
    log_msg!("[PROTO-RTX] Game called Direct3DCreate9({})\n", sdk_version);
    let orig: Direct3DCreate9Fn = std::mem::transmute(ORIG_D3D_CREATE9.load(Ordering::Acquire));
    let p_d3d = orig(sdk_version);
    if !p_d3d.is_null() && ORIG_CREATE_DEVICE.load(Ordering::Acquire).is_null() {
        let p_create_device = *com_vtable(p_d3d.cast()).add(16);
        let mut orig_cd: *mut c_void = std::ptr::null_mut();
        if MH_CreateHook(
            p_create_device,
            hooked_create_device as *mut c_void,
            &mut orig_cd,
        ) == MH_OK
        {
            ORIG_CREATE_DEVICE.store(orig_cd, Ordering::Release);
            MH_EnableHook(p_create_device);
            log_msg!(
                "[PROTO-RTX] Hooked IDirect3D9::CreateDevice at {:p}\n",
                p_create_device
            );
        }
    }
    p_d3d
}

unsafe extern "system" fn init_hook_thread(_: *mut c_void) -> DWORD {
    log_msg!("[PROTO-RTX] Background initialization thread started.\n");

    let mut h_engine: HMODULE = std::ptr::null_mut();
    let mut h_d3d9: HMODULE = std::ptr::null_mut();

    for _ in 0..200 {
        if h_engine.is_null() {
            h_engine = GetModuleHandleA(b"prototypeenginef.dll\0".as_ptr());
        }
        if h_d3d9.is_null() {
            h_d3d9 = GetModuleHandleA(b"d3d9.dll\0".as_ptr());
        }
        if !h_engine.is_null() && !h_d3d9.is_null() {
            break;
        }
        Sleep(25);
    }

    let initialize_status = MH_Initialize();
    if initialize_status != MH_OK && initialize_status != MH_ERROR_ALREADY_INITIALIZED {
        log_msg!(
            "[V22] MinHook initialization failed: {}\n",
            initialize_status
        );
        return 1;
    }

    if !h_engine.is_null() {
        log_msg!(
            "[PROTO-RTX] Found prototypeenginef.dll at {:p}\n",
            h_engine
        );
        install_engine_camera_hook(h_engine);
        install_engine_visibility_hooks(h_engine);
        install_engine_lights_hook(h_engine);
    } else {
        log_msg!("[PROTO-RTX] ERROR: prototypeenginef.dll not found!\n");
    }

    if !h_d3d9.is_null() {
        log_msg!("[PROTO-RTX] Found d3d9.dll at {:p}\n", h_d3d9);

        if let Some(p_create9_fn) = GetProcAddress(h_d3d9, b"Direct3DCreate9\0".as_ptr()) {
            let p_create9 = p_create9_fn as *mut c_void;
            let mut orig_c9: *mut c_void = std::ptr::null_mut();
            if MH_CreateHook(
                p_create9,
                hooked_direct3d_create9 as *mut c_void,
                &mut orig_c9,
            ) == MH_OK
            {
                ORIG_D3D_CREATE9.store(orig_c9, Ordering::Release);
                MH_EnableHook(p_create9);
                log_msg!("[PROTO-RTX] Hooked Direct3DCreate9 export at {:p}\n", p_create9);
            }

            // Pre-hook IDirect3D9::CreateDevice in vtable
            let fn_create9: Direct3DCreate9Fn = std::mem::transmute(p_create9);
            let p_temp_d3d = fn_create9(D3D_SDK_VERSION);
            if !p_temp_d3d.is_null() {
                let p_create_device = *com_vtable(p_temp_d3d.cast()).add(16);
                let mut orig_cd: *mut c_void = std::ptr::null_mut();
                if MH_CreateHook(
                    p_create_device,
                    hooked_create_device as *mut c_void,
                    &mut orig_cd,
                ) == MH_OK
                {
                    ORIG_CREATE_DEVICE.store(orig_cd, Ordering::Release);
                    MH_EnableHook(p_create_device);
                    log_msg!(
                        "[PROTO-RTX] Hooked IDirect3D9::CreateDevice vtable at {:p}\n",
                        p_create_device
                    );
                }
                com_release(p_temp_d3d);
            }
        }
    } else {
        log_msg!("[PROTO-RTX] ERROR: d3d9.dll not found!\n");
    }

    0
}

#[no_mangle]
pub unsafe extern "system" fn DllMain(
    h_inst: HINSTANCE,
    reason: DWORD,
    reserved: *mut c_void,
) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        DisableThreadLibraryCalls(h_inst);
        log_msg!("[PROTO-RTX] DLL attached.\n");
        let thread = CreateThread(
            std::ptr::null(),
            0,
            Some(init_hook_thread),
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
        );
        if !thread.is_null() {
            CloseHandle(thread);
        }
    } else if reason == DLL_PROCESS_DETACH {
        // COM/runtime teardown order is undefined at process termination.
        // Explicit unloading still restores hooks and releases owned resources.
        if reserved.is_null() {
            uninstall_hooks();
        }
        log_msg!("[PROTO-RTX] DLL detached.\n");
    }
    TRUE
}
