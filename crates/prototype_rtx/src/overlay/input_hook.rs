// V60 Overlay Input Blocker & Hardware Cursor Manager.
//
// Guarantees while the in-game overlay (`Insert` / `F10`) is open:
// 1. DirectInput8 mouse input (`IDirectInputDevice8::GetDeviceState` / `GetDeviceData`)
//    is flushed (so no camera snap happens on menu close) and zeroed before returning to the game.
// 2. Win32 RawInput mouse packets (`GetRawInputData` with `RIM_TYPEMOUSE`) are zeroed.
// 3. Game calls to `SetCursorPos`, `ClipCursor`, and `ShowCursor` are intercepted so the game
//    cannot recenter, trap, hide, or fight the single smooth Win32 hardware arrow cursor.
// 4. `ShowCursor` interception returns a decreasing/increasing virtual counter so game loops
//    such as `while (ShowCursor(FALSE) >= 0) {}` always terminate on the first iteration.
// 5. On menu close, the exact Win32 cursor display counter delta added on open is unwound on the
//    window-owner thread so gameplay camera & cursor hiding return seamlessly.

use crate::ffi::minhook::{
    MH_CreateHook, MH_DisableHook, MH_EnableHook, MH_RemoveHook, MH_ERROR_ALREADY_CREATED, MH_OK,
};
use crate::log_msg;
use crate::policy::d3d9_hook_policy::{
    collect_unique_non_null, describe_code_addr, resolve_pe_export_in_module,
};
use crate::sync::SrwLock;
use std::cell::Cell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU32, Ordering};
use windows_sys::Win32::Foundation::{BOOL, FALSE, HMODULE, HWND, POINT, RECT, TRUE};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetCursorPos, GetWindowThreadProcessId, LoadCursorW, PostMessageW, SetCursor,
    IDC_ARROW, WM_APP,
};

/// Custom window message posted to the window-owner thread to sync Win32 cursor visibility.
pub const WM_OVERLAY_SYNC_CURSOR: u32 = WM_APP + 0x57;

const RID_INPUT: u32 = 0x1000_0003;
const RIM_TYPEMOUSE: u32 = 0;
const DIRECTINPUT_VERSION: u32 = 0x0800;
const DI8DEVTYPE_MOUSE: u32 = 0x12;
const DIDEVTYPE_MOUSE_LEGACY: u32 = 0x02;

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}

// {BF798030-483A-4DA2-AA99-5D64ED369700}
const IID_IDIRECTINPUT8A: Guid = Guid {
    d1: 0xBF79_8030,
    d2: 0x483A,
    d3: 0x4DA2,
    d4: [0xAA, 0x99, 0x5D, 0x64, 0xED, 0x36, 0x97, 0x00],
};

// {6F1D2B60-D5A0-11CF-BFC7-444553540000}
const GUID_SYSMOUSE: Guid = Guid {
    d1: 0x6F1D_2B60,
    d2: 0xD5A0,
    d3: 0x11CF,
    d4: [0xBF, 0xC7, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00],
};

#[repr(C)]
struct DiDevCaps {
    dw_size: u32,
    dw_flags: u32,
    dw_dev_type: u32,
    dw_axes: u32,
    dw_buttons: u32,
    dw_povs: u32,
    dw_ff_sample_period: u32,
    dw_ff_min_time_resolution: u32,
    dw_firmware_revision: u32,
    dw_hardware_revision: u32,
    dw_ff_driver_version: u32,
}

#[repr(C)]
struct RawInputHeader {
    dw_type: u32,
    dw_size: u32,
    h_device: *mut c_void,
    w_param: usize,
}

type SetCursorPosFn = unsafe extern "system" fn(i32, i32) -> BOOL;
type ClipCursorFn = unsafe extern "system" fn(*const RECT) -> BOOL;
type ShowCursorFn = unsafe extern "system" fn(BOOL) -> i32;
type GetRawInputDataFn =
    unsafe extern "system" fn(*mut c_void, u32, *mut c_void, *mut u32, u32) -> u32;
type DiGetDeviceStateFn = unsafe extern "system" fn(*mut c_void, u32, *mut c_void) -> i32;
type DiGetDeviceDataFn =
    unsafe extern "system" fn(*mut c_void, u32, *mut c_void, *mut u32, u32) -> i32;
type DirectInput8CreateFn = unsafe extern "system" fn(
    HMODULE,
    u32,
    *const Guid,
    *mut *mut c_void,
    *mut c_void,
) -> i32;

static INPUT_BLOCKED: AtomicBool = AtomicBool::new(false);
static WIN32_HOOKS_INSTALLED: AtomicBool = AtomicBool::new(false);
static DINPUT_HOOKS_INSTALLED: AtomicBool = AtomicBool::new(false);
static DINPUT_HOOK_ATTEMPTED: AtomicBool = AtomicBool::new(false);

static ORIG_SET_CURSOR_POS: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_CLIP_CURSOR: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_SHOW_CURSOR: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_GET_RAW_INPUT_DATA: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_DI_GET_DEVICE_STATE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_DI_GET_DEVICE_DATA: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_DI_GET_DEVICE_STATE_ALT: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_DI_GET_DEVICE_DATA_ALT: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static TARGET_DI_GET_DEVICE_STATE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static TARGET_DI_GET_DEVICE_DATA: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

static TRACKED_HWND: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static WND_OWNER_TID: AtomicU32 = AtomicU32::new(0);
static CURSOR_VISIBLE_APPLIED: AtomicBool = AtomicBool::new(false);
static ADDED_SHOW_CURSOR_COUNT: AtomicI32 = AtomicI32::new(0);
static VIRTUAL_GAME_CURSOR_COUNT: AtomicI32 = AtomicI32::new(-1);

static HOOKED_TARGETS: SrwLock<Vec<usize>> = SrwLock::new(Vec::new());
// Tiny cache of (IDirectInputDevice8* -> is_mouse) to avoid calling GetCapabilities per frame.
static DI_DEVICE_CACHE: SrwLock<Vec<(usize, bool)>> = SrwLock::new(Vec::new());

thread_local! {
    static IN_INTERNAL_CURSOR_CALL: Cell<u32> = const { Cell::new(0) };
}

struct InternalCursorGuard;

impl InternalCursorGuard {
    fn enter() -> Self {
        IN_INTERNAL_CURSOR_CALL.with(|c| c.set(c.get().saturating_add(1)));
        Self
    }
}

impl Drop for InternalCursorGuard {
    fn drop(&mut self) {
        IN_INTERNAL_CURSOR_CALL.with(|c| c.set(c.get().saturating_sub(1)));
    }
}

#[inline]
fn in_internal_cursor_call() -> bool {
    IN_INTERNAL_CURSOR_CALL.with(|c| c.get() != 0)
}

#[inline]
pub fn is_input_blocked() -> bool {
    INPUT_BLOCKED.load(Ordering::Acquire)
}

// ============================================================================
// Pure Policy Helpers (Unit-Testable Without Live Hooks)
// ============================================================================

/// Pure counter step for `ShowCursor` interception while the overlay is open.
/// Ensures `while (ShowCursor(FALSE) >= 0) {}` terminates on the very first call.
#[inline]
pub fn virtual_show_cursor_step(prev_count: i32, show: bool) -> i32 {
    if show {
        prev_count.saturating_add(1).clamp(0, 64)
    } else {
        prev_count.min(0).saturating_sub(1).clamp(-64, -1)
    }
}

/// Scales a Win32 client-area cursor coordinate `(cx, cy)` inside `(client_w, client_h)`
/// into D3D9 backbuffer dimensions `(backbuffer_w, backbuffer_h)`.
#[inline]
pub fn scale_client_to_backbuffer(
    cx: f32,
    cy: f32,
    client_w: f32,
    client_h: f32,
    backbuffer_w: f32,
    backbuffer_h: f32,
) -> (f32, f32) {
    let sx = if client_w > 0.5 && backbuffer_w > 0.5 {
        (cx * (backbuffer_w / client_w)).clamp(0.0, backbuffer_w)
    } else {
        cx.clamp(0.0, backbuffer_w.max(1.0))
    };
    let sy = if client_h > 0.5 && backbuffer_h > 0.5 {
        (cy * (backbuffer_h / client_h)).clamp(0.0, backbuffer_h)
    } else {
        cy.clamp(0.0, backbuffer_h.max(1.0))
    };
    (sx, sy)
}

// ============================================================================
// Win32 Cursor & RawInput Detours
// ============================================================================

unsafe extern "system" fn hooked_set_cursor_pos(x: i32, y: i32) -> BOOL {
    if INPUT_BLOCKED.load(Ordering::Acquire) && !in_internal_cursor_call() {
        return TRUE;
    }
    let orig_ptr = ORIG_SET_CURSOR_POS.load(Ordering::Acquire);
    if orig_ptr.is_null() {
        return TRUE;
    }
    let orig: SetCursorPosFn = std::mem::transmute(orig_ptr);
    orig(x, y)
}

unsafe extern "system" fn hooked_clip_cursor(lp_rect: *const RECT) -> BOOL {
    if INPUT_BLOCKED.load(Ordering::Acquire) && !in_internal_cursor_call() {
        return TRUE;
    }
    let orig_ptr = ORIG_CLIP_CURSOR.load(Ordering::Acquire);
    if orig_ptr.is_null() {
        return TRUE;
    }
    let orig: ClipCursorFn = std::mem::transmute(orig_ptr);
    orig(lp_rect)
}

unsafe extern "system" fn hooked_show_cursor(b_show: BOOL) -> i32 {
    if INPUT_BLOCKED.load(Ordering::Acquire) && !in_internal_cursor_call() {
        let prev = VIRTUAL_GAME_CURSOR_COUNT.load(Ordering::Relaxed);
        let next = virtual_show_cursor_step(prev, b_show != 0);
        VIRTUAL_GAME_CURSOR_COUNT.store(next, Ordering::Relaxed);
        return next;
    }
    let orig_ptr = ORIG_SHOW_CURSOR.load(Ordering::Acquire);
    if orig_ptr.is_null() {
        return if b_show != 0 { 0 } else { -1 };
    }
    let orig: ShowCursorFn = std::mem::transmute(orig_ptr);
    orig(b_show)
}

unsafe extern "system" fn hooked_get_raw_input_data(
    h_raw_input: *mut c_void,
    ui_command: u32,
    p_data: *mut c_void,
    pcb_size: *mut u32,
    cb_size_header: u32,
) -> u32 {
    let orig_ptr = ORIG_GET_RAW_INPUT_DATA.load(Ordering::Acquire);
    if orig_ptr.is_null() {
        return u32::MAX;
    }
    let orig: GetRawInputDataFn = std::mem::transmute(orig_ptr);
    let res = orig(h_raw_input, ui_command, p_data, pcb_size, cb_size_header);
    if INPUT_BLOCKED.load(Ordering::Acquire)
        && res != u32::MAX
        && ui_command == RID_INPUT
        && !p_data.is_null()
        && (cb_size_header as usize) >= std::mem::size_of::<RawInputHeader>()
        && (res as usize) > (cb_size_header as usize)
    {
        let hdr = &*(p_data as *const RawInputHeader);
        if hdr.dw_type == RIM_TYPEMOUSE {
            let payload = (p_data as *mut u8).add(cb_size_header as usize);
            let payload_len = (res as usize) - (cb_size_header as usize);
            std::ptr::write_bytes(payload, 0, payload_len);
        }
    }
    res
}

// ============================================================================
// DirectInput8 Mouse Detours
// ============================================================================

unsafe fn is_di_mouse_device(dev: *mut c_void) -> bool {
    if dev.is_null() {
        return false;
    }
    let key = dev as usize;
    {
        let cache = DI_DEVICE_CACHE.read();
        for &(k, is_m) in cache.iter() {
            if k == key {
                return is_m;
            }
        }
    }
    // Query IDirectInputDevice8::GetCapabilities (vtable slot 3) once per unique interface pointer.
    let vtbl = *(dev as *const *const *mut c_void);
    if vtbl.is_null() {
        return false;
    }
    let get_caps: unsafe extern "system" fn(*mut c_void, *mut DiDevCaps) -> i32 =
        std::mem::transmute(*vtbl.add(3));
    let mut caps: DiDevCaps = std::mem::zeroed();
    caps.dw_size = std::mem::size_of::<DiDevCaps>() as u32;
    let hr = get_caps(dev, &mut caps);
    let dev_type_low = caps.dw_dev_type & 0xFF;
    let is_mouse = hr >= 0 && (dev_type_low == DI8DEVTYPE_MOUSE || dev_type_low == DIDEVTYPE_MOUSE_LEGACY);
    {
        let mut cache = DI_DEVICE_CACHE.write();
        if cache.len() >= 32 {
            cache.clear();
        }
        cache.push((key, is_mouse));
    }
    is_mouse
}

unsafe fn hooked_di_get_device_state_common(
    orig_slot: &AtomicPtr<c_void>,
    this: *mut c_void,
    cb_data: u32,
    lpv_data: *mut c_void,
) -> i32 {
    let orig_ptr = orig_slot.load(Ordering::Acquire);
    if orig_ptr.is_null() {
        return 0;
    }
    let orig: DiGetDeviceStateFn = std::mem::transmute(orig_ptr);
    // Always call orig first to drain DirectInput's relative mouse delta accumulator so closing
    // the menu never snaps the game camera by accumulated motion.
    let hr = orig(this, cb_data, lpv_data);
    if hr >= 0 && INPUT_BLOCKED.load(Ordering::Acquire) && !lpv_data.is_null() {
        // DIMOUSESTATE = 16 bytes, DIMOUSESTATE2 = 20 bytes.
        if cb_data == 16 || cb_data == 20 || is_di_mouse_device(this) {
            std::ptr::write_bytes(lpv_data as *mut u8, 0, cb_data as usize);
        }
    }
    hr
}

unsafe extern "system" fn hooked_di_get_device_state(
    this: *mut c_void,
    cb_data: u32,
    lpv_data: *mut c_void,
) -> i32 {
    hooked_di_get_device_state_common(&ORIG_DI_GET_DEVICE_STATE, this, cb_data, lpv_data)
}

unsafe extern "system" fn hooked_di_get_device_state_alt(
    this: *mut c_void,
    cb_data: u32,
    lpv_data: *mut c_void,
) -> i32 {
    hooked_di_get_device_state_common(&ORIG_DI_GET_DEVICE_STATE_ALT, this, cb_data, lpv_data)
}

unsafe fn hooked_di_get_device_data_common(
    orig_slot: &AtomicPtr<c_void>,
    this: *mut c_void,
    cb_object_data: u32,
    rgdod: *mut c_void,
    pdw_in_out: *mut u32,
    dw_flags: u32,
) -> i32 {
    let orig_ptr = orig_slot.load(Ordering::Acquire);
    if orig_ptr.is_null() {
        return 0;
    }
    let orig: DiGetDeviceDataFn = std::mem::transmute(orig_ptr);
    let hr = orig(this, cb_object_data, rgdod, pdw_in_out, dw_flags);
    if hr >= 0 && INPUT_BLOCKED.load(Ordering::Acquire) && is_di_mouse_device(this) {
        if !pdw_in_out.is_null() {
            *pdw_in_out = 0;
        }
        return 0; // DI_OK (also suppresses DI_BUFFEROVERFLOW while blocked)
    }
    hr
}

unsafe extern "system" fn hooked_di_get_device_data(
    this: *mut c_void,
    cb_object_data: u32,
    rgdod: *mut c_void,
    pdw_in_out: *mut u32,
    dw_flags: u32,
) -> i32 {
    hooked_di_get_device_data_common(
        &ORIG_DI_GET_DEVICE_DATA,
        this,
        cb_object_data,
        rgdod,
        pdw_in_out,
        dw_flags,
    )
}

unsafe extern "system" fn hooked_di_get_device_data_alt(
    this: *mut c_void,
    cb_object_data: u32,
    rgdod: *mut c_void,
    pdw_in_out: *mut u32,
    dw_flags: u32,
) -> i32 {
    hooked_di_get_device_data_common(
        &ORIG_DI_GET_DEVICE_DATA_ALT,
        this,
        cb_object_data,
        rgdod,
        pdw_in_out,
        dw_flags,
    )
}

// ============================================================================
// Hook Installation & Cursor Visibility Sync
// ============================================================================

unsafe fn install_one_hook(
    target: *mut c_void,
    detour: *mut c_void,
    orig_slot: &AtomicPtr<c_void>,
) -> bool {
    if target.is_null() || !orig_slot.load(Ordering::Acquire).is_null() {
        return !orig_slot.load(Ordering::Acquire).is_null();
    }
    let mut orig: *mut c_void = std::ptr::null_mut();
    let st = MH_CreateHook(target, detour, &mut orig);
    if st != MH_OK && st != MH_ERROR_ALREADY_CREATED {
        return false;
    }
    if st == MH_OK {
        orig_slot.store(orig, Ordering::Release);
        if MH_EnableHook(target) != MH_OK {
            let _ = MH_RemoveHook(target);
            orig_slot.store(std::ptr::null_mut(), Ordering::Release);
            return false;
        }
        HOOKED_TARGETS.write().push(target as usize);
        true
    } else {
        false
    }
}

pub unsafe fn initialize_input_hooks(hwnd: HWND) {
    TRACKED_HWND.store(hwnd, Ordering::Release);
    if !hwnd.is_null() {
        let tid = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
        WND_OWNER_TID.store(tid, Ordering::Release);
    }

    if !WIN32_HOOKS_INSTALLED.swap(true, Ordering::AcqRel) {
        let user32 = GetModuleHandleA(b"user32.dll\0".as_ptr());
        if !user32.is_null() {
            let p_set_pos = GetProcAddress(user32, b"SetCursorPos\0".as_ptr());
            let p_clip = GetProcAddress(user32, b"ClipCursor\0".as_ptr());
            let p_show = GetProcAddress(user32, b"ShowCursor\0".as_ptr());
            let p_raw = GetProcAddress(user32, b"GetRawInputData\0".as_ptr());
            let h1 = p_set_pos
                .map(|f| install_one_hook(f as *mut c_void, hooked_set_cursor_pos as *mut c_void, &ORIG_SET_CURSOR_POS))
                .unwrap_or(false);
            let h2 = p_clip
                .map(|f| install_one_hook(f as *mut c_void, hooked_clip_cursor as *mut c_void, &ORIG_CLIP_CURSOR))
                .unwrap_or(false);
            let h3 = p_show
                .map(|f| install_one_hook(f as *mut c_void, hooked_show_cursor as *mut c_void, &ORIG_SHOW_CURSOR))
                .unwrap_or(false);
            let h4 = p_raw
                .map(|f| {
                    install_one_hook(
                        f as *mut c_void,
                        hooked_get_raw_input_data as *mut c_void,
                        &ORIG_GET_RAW_INPUT_DATA,
                    )
                })
                .unwrap_or(false);
            log_msg!(
                "[V60-INPUT] Win32 cursor/raw hooks: SetCursorPos={} ClipCursor={} ShowCursor={} GetRawInputData={}\n",
                h1 as i32,
                h2 as i32,
                h3 as i32,
                h4 as i32
            );
        }
    }

    ensure_dinput_hooks_installed();
}

/// Lazily hooks `IDirectInputDevice8::GetDeviceState` & `GetDeviceData` once `dinput8.dll`
/// is loaded in the process. Resolves BOTH the real PE export inside `dinput8.dll` AND
/// `GetProcAddress` so overlays that hook `GetProcAddress` (e.g. Steam Overlay) cannot cause us
/// to miss the real `dinput8.dll` device vtable.
pub unsafe fn ensure_dinput_hooks_installed() {
    if DINPUT_HOOKS_INSTALLED.load(Ordering::Acquire) {
        return;
    }
    let dinput8 = GetModuleHandleA(b"dinput8.dll\0".as_ptr());
    if dinput8.is_null() {
        return;
    }
    if DINPUT_HOOK_ATTEMPTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let (pe_sym, _) = resolve_pe_export_in_module(dinput8, "DirectInput8Create");
    let gpa_sym =
        GetProcAddress(dinput8, b"DirectInput8Create\0".as_ptr()).map(|f| f as *mut c_void);
    let (probes, probe_len) = collect_unique_non_null::<2>(&[
        pe_sym.unwrap_or(std::ptr::null_mut()),
        gpa_sym.unwrap_or(std::ptr::null_mut()),
    ]);
    if probe_len == 0 {
        return;
    }
    log_msg!(
        "[V60-INPUT] DirectInput8Create candidates: pe={} gpa={}\n",
        describe_code_addr(pe_sym.unwrap_or(std::ptr::null_mut())),
        describe_code_addr(gpa_sym.unwrap_or(std::ptr::null_mut()))
    );

    let exe_hinst = GetModuleHandleA(std::ptr::null());
    for &create_ptr in &probes[..probe_len] {
        let create_di8: DirectInput8CreateFn = std::mem::transmute(create_ptr);
        let mut di8: *mut c_void = std::ptr::null_mut();
        let hr = create_di8(
            exe_hinst,
            DIRECTINPUT_VERSION,
            &IID_IDIRECTINPUT8A,
            &mut di8,
            std::ptr::null_mut(),
        );
        if hr < 0 || di8.is_null() {
            log_msg!(
                "[V60-INPUT] DirectInput8Create probe failed at {} hr={:#010X}\n",
                describe_code_addr(create_ptr),
                hr as u32
            );
            continue;
        }

        let di8_vtbl = *(di8 as *const *const *mut c_void);
        let create_dev: unsafe extern "system" fn(
            *mut c_void,
            *const Guid,
            *mut *mut c_void,
            *mut c_void,
        ) -> i32 = std::mem::transmute(*di8_vtbl.add(3));
        let di8_release: unsafe extern "system" fn(*mut c_void) -> u32 =
            std::mem::transmute(*di8_vtbl.add(2));

        let mut mouse: *mut c_void = std::ptr::null_mut();
        let hr_dev = create_dev(di8, &GUID_SYSMOUSE, &mut mouse, std::ptr::null_mut());
        if hr_dev >= 0 && !mouse.is_null() {
            let dev_vtbl = *(mouse as *const *const *mut c_void);
            let addr_get_state = *dev_vtbl.add(9);
            let addr_get_data = *dev_vtbl.add(10);
            let dev_release: unsafe extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*dev_vtbl.add(2));
            dev_release(mouse);

            let prev_state = TARGET_DI_GET_DEVICE_STATE.load(Ordering::Acquire);
            let h_state = if prev_state.is_null() {
                let ok = install_one_hook(
                    addr_get_state,
                    hooked_di_get_device_state as *mut c_void,
                    &ORIG_DI_GET_DEVICE_STATE,
                );
                if ok {
                    TARGET_DI_GET_DEVICE_STATE.store(addr_get_state, Ordering::Release);
                }
                ok
            } else if prev_state != addr_get_state {
                install_one_hook(
                    addr_get_state,
                    hooked_di_get_device_state_alt as *mut c_void,
                    &ORIG_DI_GET_DEVICE_STATE_ALT,
                )
            } else {
                true
            };

            let prev_data = TARGET_DI_GET_DEVICE_DATA.load(Ordering::Acquire);
            let h_data = if prev_data.is_null() {
                let ok = install_one_hook(
                    addr_get_data,
                    hooked_di_get_device_data as *mut c_void,
                    &ORIG_DI_GET_DEVICE_DATA,
                );
                if ok {
                    TARGET_DI_GET_DEVICE_DATA.store(addr_get_data, Ordering::Release);
                }
                ok
            } else if prev_data != addr_get_data {
                install_one_hook(
                    addr_get_data,
                    hooked_di_get_device_data_alt as *mut c_void,
                    &ORIG_DI_GET_DEVICE_DATA_ALT,
                )
            } else {
                true
            };

            if h_state || h_data {
                DINPUT_HOOKS_INSTALLED.store(true, Ordering::Release);
            }
            log_msg!(
                "[V60-INPUT] DirectInput8 mouse hooks (via {}): GetDeviceState={} ({}) GetDeviceData={} ({})\n",
                describe_code_addr(create_ptr),
                h_state as i32,
                describe_code_addr(addr_get_state),
                h_data as i32,
                describe_code_addr(addr_get_data)
            );
        } else {
            log_msg!(
                "[V60-INPUT] DirectInput8 CreateDevice(SysMouse) probe failed via {} hr={:#010X}\n",
                describe_code_addr(create_ptr),
                hr_dev as u32
            );
        }
        di8_release(di8);
    }
}

unsafe fn call_orig_show_cursor(show: BOOL) -> i32 {
    let _g = InternalCursorGuard::enter();
    let orig_ptr = ORIG_SHOW_CURSOR.load(Ordering::Acquire);
    if !orig_ptr.is_null() {
        let orig: ShowCursorFn = std::mem::transmute(orig_ptr);
        orig(show)
    } else {
        windows_sys::Win32::UI::WindowsAndMessaging::ShowCursor(show)
    }
}

unsafe fn call_orig_clip_cursor(rect: *const RECT) {
    let _g = InternalCursorGuard::enter();
    let orig_ptr = ORIG_CLIP_CURSOR.load(Ordering::Acquire);
    if !orig_ptr.is_null() {
        let orig: ClipCursorFn = std::mem::transmute(orig_ptr);
        let _ = orig(rect);
    } else {
        let _ = windows_sys::Win32::UI::WindowsAndMessaging::ClipCursor(rect);
    }
}

/// Applies the hardware arrow cursor immediately (call from `WM_SETCURSOR` on window thread).
pub unsafe fn apply_overlay_arrow_cursor() {
    let arrow = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
    if !arrow.is_null() {
        SetCursor(arrow);
    }
}

/// Synchronizes Win32 cursor visibility/clipping on the window-owner thread.
pub unsafe fn sync_cursor_state_on_wnd_thread() {
    let want_visible = INPUT_BLOCKED.load(Ordering::Acquire);
    let currently_applied = CURSOR_VISIBLE_APPLIED.load(Ordering::Acquire);
    if want_visible {
        if !currently_applied {
            call_orig_clip_cursor(std::ptr::null());
            let mut added = 0i32;
            loop {
                let cnt = call_orig_show_cursor(TRUE);
                added += 1;
                if cnt >= 0 || added >= 32 {
                    break;
                }
            }
            ADDED_SHOW_CURSOR_COUNT.store(added, Ordering::Release);
            VIRTUAL_GAME_CURSOR_COUNT.store(-1, Ordering::Relaxed);
            CURSOR_VISIBLE_APPLIED.store(true, Ordering::Release);
        }
        apply_overlay_arrow_cursor();
    } else if currently_applied {
        CURSOR_VISIBLE_APPLIED.store(false, Ordering::Release);
        let added = ADDED_SHOW_CURSOR_COUNT.swap(0, Ordering::AcqRel);
        for _ in 0..added.clamp(0, 32) {
            let _ = call_orig_show_cursor(FALSE);
        }
    }
}

/// Called whenever the overlay menu opens or closes (from either WndProc or Present thread).
pub unsafe fn set_overlay_input_blocked(blocked: bool) {
    if blocked {
        ensure_dinput_hooks_installed();
    }
    INPUT_BLOCKED.store(blocked, Ordering::Release);
    let wnd_tid = WND_OWNER_TID.load(Ordering::Acquire);
    let cur_tid = GetCurrentThreadId();
    if wnd_tid == 0 || cur_tid == wnd_tid {
        sync_cursor_state_on_wnd_thread();
    } else {
        let hwnd = TRACKED_HWND.load(Ordering::Acquire);
        if !hwnd.is_null() {
            let _ = PostMessageW(hwnd, WM_OVERLAY_SYNC_CURSOR, 0, 0);
        }
    }
}

/// Reads the live Win32 hardware cursor position mapped into D3D9 backbuffer pixels `(sw, sh)`.
pub unsafe fn query_hardware_cursor_in_backbuffer(
    hwnd: HWND,
    sw: f32,
    sh: f32,
) -> Option<(f32, f32)> {
    if hwnd.is_null() {
        return None;
    }
    let mut pt = POINT { x: 0, y: 0 };
    if GetCursorPos(&mut pt) == 0 {
        return None;
    }
    if ScreenToClient(hwnd, &mut pt) == 0 {
        return None;
    }
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if GetClientRect(hwnd, &mut rc) == 0 {
        return Some((pt.x as f32, pt.y as f32));
    }
    let cw = (rc.right - rc.left) as f32;
    let ch = (rc.bottom - rc.top) as f32;
    Some(scale_client_to_backbuffer(
        pt.x as f32,
        pt.y as f32,
        cw,
        ch,
        sw,
        sh,
    ))
}

pub unsafe fn shutdown_input_hooks() {
    INPUT_BLOCKED.store(false, Ordering::Release);
    sync_cursor_state_on_wnd_thread();
    let targets: Vec<usize> = {
        let mut g = HOOKED_TARGETS.write();
        std::mem::take(&mut *g)
    };
    for addr in targets {
        let p = addr as *mut c_void;
        let _ = MH_DisableHook(p);
        let _ = MH_RemoveHook(p);
    }
    ORIG_SET_CURSOR_POS.store(std::ptr::null_mut(), Ordering::Release);
    ORIG_CLIP_CURSOR.store(std::ptr::null_mut(), Ordering::Release);
    ORIG_SHOW_CURSOR.store(std::ptr::null_mut(), Ordering::Release);
    ORIG_GET_RAW_INPUT_DATA.store(std::ptr::null_mut(), Ordering::Release);
    ORIG_DI_GET_DEVICE_STATE.store(std::ptr::null_mut(), Ordering::Release);
    ORIG_DI_GET_DEVICE_DATA.store(std::ptr::null_mut(), Ordering::Release);
    ORIG_DI_GET_DEVICE_STATE_ALT.store(std::ptr::null_mut(), Ordering::Release);
    ORIG_DI_GET_DEVICE_DATA_ALT.store(std::ptr::null_mut(), Ordering::Release);
    TARGET_DI_GET_DEVICE_STATE.store(std::ptr::null_mut(), Ordering::Release);
    TARGET_DI_GET_DEVICE_DATA.store(std::ptr::null_mut(), Ordering::Release);
    WIN32_HOOKS_INSTALLED.store(false, Ordering::Release);
    DINPUT_HOOKS_INSTALLED.store(false, Ordering::Release);
    DINPUT_HOOK_ATTEMPTED.store(false, Ordering::Release);
    TRACKED_HWND.store(std::ptr::null_mut(), Ordering::Release);
    WND_OWNER_TID.store(0, Ordering::Release);
    DI_DEVICE_CACHE.write().clear();
}
