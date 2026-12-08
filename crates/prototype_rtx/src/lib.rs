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
pub mod street_lamps;
pub mod sync;

use crate::bridge::hooks::{
    active_device, install_engine_camera_hook, on_frame_begin, rebind_device_hooks_if_needed,
    uninstall_hooks, G_DEVICE,
};
use crate::bridge::render_performance::{FrameRegion, RenderFrameRegion};
use crate::bridge::submission_diagnostics::submission_order;
use crate::engine::identity::{identify_remix_bridge, ptr_in_module, RemixBridgeIdentity};
use crate::engine::lights::install_engine_lights_hook;
use crate::engine::visibility::install_engine_visibility_hooks;
use crate::ffi::d3d9::{
    com_query_interface, com_release, com_vtable, dev_get_back_buffer, dev_get_creation_parameters,
    succeeded, surf_get_desc, D3DBACKBUFFER_TYPE_MONO, D3DDEVICE_CREATION_PARAMETERS,
    D3DDISPLAYMODEEX, D3DDEVTYPE, D3DPRESENT_PARAMETERS, D3DSURFACE_DESC, DWORD, HRESULT,
    IDirect3D9, IDirect3D9Ex, IDirect3DDevice9, IDirect3DDevice9Ex, IDirect3DSurface9,
    IID_IDIRECT3D9EX, IID_IDIRECT3DDEVICE9EX, D3D_SDK_VERSION, E_FAIL, S_OK, UINT,
};
use crate::ffi::minhook::{
    MH_CreateHook, MH_EnableHook, MH_Initialize, MH_RemoveHook, MH_ERROR_ALREADY_INITIALIZED, MH_OK,
};
use crate::policy::d3d9_hook_policy::{
    collect_unique_non_null, decide_device_adoption, describe_code_addr, is_dummy_probe_device,
    read_code_prefix_hex, resolve_pe_export_in_module, resolve_pe_iat_target,
    resolve_remix_bridge_vtable_targets, DeviceAdoptionDecision, PeExportLookup,
};
use crate::sync::SrwLock;
use std::cell::Cell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};
use windows_sys::Win32::Foundation::{BOOL, CloseHandle, HINSTANCE, HMODULE, HWND, RECT, TRUE};
use windows_sys::Win32::System::LibraryLoader::{
    DisableThreadLibraryCalls, GetModuleHandleA, GetProcAddress,
};
use windows_sys::Win32::System::SystemServices::{DLL_PROCESS_ATTACH, DLL_PROCESS_DETACH};
use windows_sys::Win32::System::Threading::{CreateThread, Sleep};

const HOOK_SLOTS: usize = 4;

type PresentFn = unsafe extern "system" fn(
    *mut IDirect3DDevice9,
    *const RECT,
    *const RECT,
    HWND,
    *const c_void,
) -> HRESULT;

type PresentExFn = unsafe extern "system" fn(
    *mut IDirect3DDevice9Ex,
    *const RECT,
    *const RECT,
    HWND,
    *const c_void,
    DWORD,
) -> HRESULT;

type BeginSceneFn = unsafe extern "system" fn(*mut IDirect3DDevice9) -> HRESULT;

type SwapChainPresentFn = unsafe extern "system" fn(
    *mut c_void,
    *const RECT,
    *const RECT,
    HWND,
    *const c_void,
    DWORD,
) -> HRESULT;

type SwapChainGetDeviceFn =
    unsafe extern "system" fn(*mut c_void, *mut *mut IDirect3DDevice9) -> HRESULT;

type CreateDeviceFn = unsafe extern "system" fn(
    *mut IDirect3D9,
    UINT,
    D3DDEVTYPE,
    HWND,
    DWORD,
    *mut D3DPRESENT_PARAMETERS,
    *mut *mut IDirect3DDevice9,
) -> HRESULT;

type CreateDeviceExFn = unsafe extern "system" fn(
    *mut IDirect3D9Ex,
    UINT,
    D3DDEVTYPE,
    HWND,
    DWORD,
    *mut D3DPRESENT_PARAMETERS,
    *mut D3DDISPLAYMODEEX,
    *mut *mut IDirect3DDevice9Ex,
) -> HRESULT;

type Direct3DCreate9Fn = unsafe extern "system" fn(UINT) -> *mut IDirect3D9;
type Direct3DCreate9ExFn = unsafe extern "system" fn(UINT, *mut *mut IDirect3D9Ex) -> HRESULT;

struct MultiHookTable {
    targets: [AtomicPtr<c_void>; HOOK_SLOTS],
    origs: [AtomicPtr<c_void>; HOOK_SLOTS],
}

impl MultiHookTable {
    const fn new() -> Self {
        Self {
            targets: [
                AtomicPtr::new(std::ptr::null_mut()),
                AtomicPtr::new(std::ptr::null_mut()),
                AtomicPtr::new(std::ptr::null_mut()),
                AtomicPtr::new(std::ptr::null_mut()),
            ],
            origs: [
                AtomicPtr::new(std::ptr::null_mut()),
                AtomicPtr::new(std::ptr::null_mut()),
                AtomicPtr::new(std::ptr::null_mut()),
                AtomicPtr::new(std::ptr::null_mut()),
            ],
        }
    }

    #[inline]
    fn orig(&self, slot: usize) -> *mut c_void {
        self.origs[slot].load(Ordering::Acquire)
    }
}

static HOOK_REG_LOCK: SrwLock<()> = SrwLock::new(());
static D3D9_MODULE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ACTIVE_DEVICE_IN_D3D9: AtomicBool = AtomicBool::new(false);
static ACTIVE_DEVICE_IS_DUMMY: AtomicBool = AtomicBool::new(false);

static D3D_CREATE9_HOOKS: MultiHookTable = MultiHookTable::new();
static D3D_CREATE9_EX_HOOKS: MultiHookTable = MultiHookTable::new();
static CREATE_DEVICE_HOOKS: MultiHookTable = MultiHookTable::new();
static CREATE_DEVICE_EX_HOOKS: MultiHookTable = MultiHookTable::new();
static PRESENT_HOOKS: MultiHookTable = MultiHookTable::new();
static PRESENT_EX_HOOKS: MultiHookTable = MultiHookTable::new();
static BEGIN_SCENE_HOOKS: MultiHookTable = MultiHookTable::new();
static SWAPCHAIN_PRESENT_HOOKS: MultiHookTable = MultiHookTable::new();

static LATE_ADOPT_IN_PROGRESS: AtomicBool = AtomicBool::new(false);
static PRESENT_SEEN: AtomicBool = AtomicBool::new(false);
static LATE_ADOPT_DIAG_LOGS: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static IN_INTERNAL_D3D_PROBE: Cell<u32> = const { Cell::new(0) };
    static IN_CREATE_DEVICE: Cell<u32> = const { Cell::new(0) };
    static IN_PRESENT_HOOK: Cell<u32> = const { Cell::new(0) };
}

struct ThreadCounterGuard(&'static std::thread::LocalKey<Cell<u32>>);

impl ThreadCounterGuard {
    fn enter(key: &'static std::thread::LocalKey<Cell<u32>>) -> Self {
        key.with(|c| c.set(c.get().saturating_add(1)));
        Self(key)
    }
}

impl Drop for ThreadCounterGuard {
    fn drop(&mut self) {
        self.0.with(|c| c.set(c.get().saturating_sub(1)));
    }
}

#[inline]
fn in_internal_d3d_probe() -> bool {
    IN_INTERNAL_D3D_PROBE.with(|c| c.get() != 0)
}

#[inline]
fn in_create_device() -> bool {
    IN_CREATE_DEVICE.with(|c| c.get() != 0)
}

struct AtomicFlagGuard(&'static AtomicBool);

impl AtomicFlagGuard {
    fn try_acquire(flag: &'static AtomicBool) -> Option<Self> {
        if flag
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            Some(Self(flag))
        } else {
            None
        }
    }
}

impl Drop for AtomicFlagGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Safely adopts an already-created `IDirect3DDevice9*` from the game's render thread whenever
/// `CreateDevice` executed before our background init thread installed its hook, or was bypassed
/// by an ASI loader / third-party overlay wrapper. Always invoked strictly outside
/// `BeginScene..EndScene` (before `BeginScene`, or inside `Present` / `PresentEx` / `SwapChain::Present`).
unsafe fn try_adopt_late_device(p_dev: *mut IDirect3DDevice9, source: &str) {
    if p_dev.is_null() || in_internal_d3d_probe() || in_create_device() {
        return;
    }
    let cur = active_device();
    if !cur.is_null() {
        if cur == p_dev || ACTIVE_DEVICE_IN_D3D9.load(Ordering::Acquire) {
            return;
        }
        let d3d9_mod = D3D9_MODULE.load(Ordering::Acquire) as HMODULE;
        let vtbl = com_vtable(p_dev.cast());
        if vtbl.is_null() || d3d9_mod.is_null() || !ptr_in_module(d3d9_mod, *vtbl.add(17)) {
            return;
        }
    }
    let Some(_guard) = AtomicFlagGuard::try_acquire(&LATE_ADOPT_IN_PROGRESS) else {
        return;
    };
    let mut bb: *mut IDirect3DSurface9 = std::ptr::null_mut();
    let hr_bb = dev_get_back_buffer(p_dev, 0, 0, D3DBACKBUFFER_TYPE_MONO, &mut bb);
    if !succeeded(hr_bb) || bb.is_null() {
        if LATE_ADOPT_DIAG_LOGS.fetch_add(1, Ordering::Relaxed) < 4 {
            log_msg!(
                "[PROTO-RTX] Late adoption ({}) deferred: dev={:p} GetBackBuffer hr={:#010X}\n",
                source,
                p_dev,
                hr_bb as u32
            );
        }
        return;
    }
    let mut desc = D3DSURFACE_DESC::default();
    let hr_desc = surf_get_desc(bb, &mut desc);
    com_release(bb);
    if !succeeded(hr_desc) {
        if LATE_ADOPT_DIAG_LOGS.fetch_add(1, Ordering::Relaxed) < 4 {
            log_msg!(
                "[PROTO-RTX] Late adoption ({}) deferred: dev={:p} GetDesc hr={:#010X}\n",
                source,
                p_dev,
                hr_desc as u32
            );
        }
        return;
    }
    let mut cp = D3DDEVICE_CREATION_PARAMETERS::default();
    let device_type = if succeeded(dev_get_creation_parameters(p_dev, &mut cp)) {
        cp.device_type
    } else {
        1 // D3DDEVTYPE_HAL
    };
    if is_dummy_probe_device(desc.width, desc.height, device_type) {
        if LATE_ADOPT_DIAG_LOGS.fetch_add(1, Ordering::Relaxed) < 2 {
            log_msg!(
                "[PROTO-RTX] Late adoption ({}) ignoring dummy probe dev={:p} bb={}x{} type={}\n",
                source,
                p_dev,
                desc.width,
                desc.height,
                device_type
            );
        }
        return;
    }
    on_device_created(p_dev, desc.width, desc.height, device_type, source);
}

unsafe fn install_multi_hook(
    table: &MultiHookTable,
    stubs: [*mut c_void; HOOK_SLOTS],
    target: *mut c_void,
    label: &str,
) -> Option<*mut c_void> {
    if target.is_null() {
        return None;
    }
    let _guard = HOOK_REG_LOCK.write();
    for i in 0..HOOK_SLOTS {
        if table.targets[i].load(Ordering::Acquire) == target {
            return Some(table.origs[i].load(Ordering::Acquire));
        }
    }
    let Some(slot) = (0..HOOK_SLOTS).find(|&i| table.targets[i].load(Ordering::Acquire).is_null())
    else {
        log_msg!(
            "[PROTO-RTX] WARNING: {} hook table full ({} slots), cannot hook {}\n",
            label,
            HOOK_SLOTS,
            describe_code_addr(target)
        );
        return None;
    };
    let mut orig: *mut c_void = std::ptr::null_mut();
    let st = MH_CreateHook(target, stubs[slot], &mut orig);
    if st != MH_OK {
        log_msg!(
            "[PROTO-RTX] WARNING: MH_CreateHook failed for {} [slot={}] at {} status={}\n",
            label,
            slot,
            describe_code_addr(target),
            st
        );
        return None;
    }
    table.origs[slot].store(orig, Ordering::Release);
    let en = MH_EnableHook(target);
    if en != MH_OK {
        let _ = MH_RemoveHook(target);
        table.origs[slot].store(std::ptr::null_mut(), Ordering::Release);
        log_msg!(
            "[PROTO-RTX] WARNING: MH_EnableHook failed for {} [slot={}] at {} status={}\n",
            label,
            slot,
            describe_code_addr(target),
            en
        );
        return None;
    }
    table.targets[slot].store(target, Ordering::Release);
    log_msg!(
        "[PROTO-RTX] Hooked {} [slot={}] at {} (orig={:p})\n",
        label,
        slot,
        describe_code_addr(target),
        orig
    );
    Some(orig)
}

// ============================================================================
// Present / PresentEx / BeginScene / SwapChain::Present Multi-Slot Detours
// (With Re-entrancy Guard & Late Device Adoption — Never Self-Unhooks)
// ============================================================================

#[inline]
unsafe fn maybe_trigger_late_adopt(p_dev: *mut IDirect3DDevice9, source: &str) {
    let cur = active_device();
    if cur.is_null() || (!ACTIVE_DEVICE_IN_D3D9.load(Ordering::Relaxed) && cur != p_dev) {
        try_adopt_late_device(p_dev, source);
    }
}

unsafe fn hooked_present_common(
    slot: usize,
    p_dev: *mut IDirect3DDevice9,
    a: *const RECT,
    b: *const RECT,
    c: HWND,
    d: *const c_void,
) -> HRESULT {
    let orig_ptr = PRESENT_HOOKS.orig(slot);
    if orig_ptr.is_null() {
        return S_OK;
    }
    let orig: PresentFn = std::mem::transmute(orig_ptr);
    let outer_present = IN_PRESENT_HOOK.with(|g| g.get() == 0);
    if outer_present {
        maybe_trigger_late_adopt(p_dev, "LatePresent");
        if p_dev == active_device() {
            PRESENT_SEEN.store(true, Ordering::Relaxed);
            let _reent = ThreadCounterGuard::enter(&IN_PRESENT_HOOK);
            let _order = submission_order().lock();
            crate::overlay::imgui_menu::render_overlay_on_present(p_dev);
            on_frame_begin(p_dev);
            let _timer = RenderFrameRegion::new(FrameRegion::Present);
            return orig(p_dev, a, b, c, d);
        }
    }
    orig(p_dev, a, b, c, d)
}

unsafe fn hooked_present_ex_common(
    slot: usize,
    p_dev_ex: *mut IDirect3DDevice9Ex,
    a: *const RECT,
    b: *const RECT,
    c: HWND,
    d: *const c_void,
    flags: DWORD,
) -> HRESULT {
    let orig_ptr = PRESENT_EX_HOOKS.orig(slot);
    if orig_ptr.is_null() {
        return S_OK;
    }
    let orig: PresentExFn = std::mem::transmute(orig_ptr);
    let p_dev = p_dev_ex as *mut IDirect3DDevice9;
    let outer_present = IN_PRESENT_HOOK.with(|g| g.get() == 0);
    if outer_present {
        maybe_trigger_late_adopt(p_dev, "LatePresentEx");
        if p_dev == active_device() {
            PRESENT_SEEN.store(true, Ordering::Relaxed);
            let _reent = ThreadCounterGuard::enter(&IN_PRESENT_HOOK);
            let _order = submission_order().lock();
            crate::overlay::imgui_menu::render_overlay_on_present(p_dev);
            on_frame_begin(p_dev);
            let _timer = RenderFrameRegion::new(FrameRegion::Present);
            return orig(p_dev_ex, a, b, c, d, flags);
        }
    }
    orig(p_dev_ex, a, b, c, d, flags)
}

unsafe fn hooked_begin_scene_common(slot: usize, p_dev: *mut IDirect3DDevice9) -> HRESULT {
    let orig_ptr = BEGIN_SCENE_HOOKS.orig(slot);
    if orig_ptr.is_null() {
        return S_OK;
    }
    // Single-branch fast path once the real device is active; runs strictly before BeginScene
    // so late adoption occurs outside BeginScene..EndScene and routes frame 1 immediately.
    maybe_trigger_late_adopt(p_dev, "LateBeginScene");
    let orig: BeginSceneFn = std::mem::transmute(orig_ptr);
    orig(p_dev)
}

unsafe fn hooked_swapchain_present_common(
    slot: usize,
    p_sc: *mut c_void,
    a: *const RECT,
    b: *const RECT,
    c: HWND,
    d: *const c_void,
    flags: DWORD,
) -> HRESULT {
    let orig_ptr = SWAPCHAIN_PRESENT_HOOKS.orig(slot);
    if orig_ptr.is_null() {
        return S_OK;
    }
    let orig: SwapChainPresentFn = std::mem::transmute(orig_ptr);
    let outer_present = IN_PRESENT_HOOK.with(|g| g.get() == 0);
    if outer_present && !p_sc.is_null() {
        let cur = active_device();
        let need_device_lookup = cur.is_null()
            || !ACTIVE_DEVICE_IN_D3D9.load(Ordering::Relaxed)
            || !PRESENT_SEEN.load(Ordering::Relaxed);
        if need_device_lookup && !in_internal_d3d_probe() && !in_create_device() {
            let vtbl = com_vtable(p_sc);
            if !vtbl.is_null() {
                let get_dev: SwapChainGetDeviceFn = std::mem::transmute(*vtbl.add(8));
                let mut p_dev: *mut IDirect3DDevice9 = std::ptr::null_mut();
                if succeeded(get_dev(p_sc, &mut p_dev)) && !p_dev.is_null() {
                    maybe_trigger_late_adopt(p_dev, "LateSwapChainPresent");
                    let should_drive_frame =
                        !PRESENT_SEEN.load(Ordering::Relaxed) && p_dev == active_device();
                    if should_drive_frame {
                        let _reent = ThreadCounterGuard::enter(&IN_PRESENT_HOOK);
                        let _order = submission_order().lock();
                        crate::overlay::imgui_menu::render_overlay_on_present(p_dev);
                        on_frame_begin(p_dev);
                        com_release(p_dev);
                        let _timer = RenderFrameRegion::new(FrameRegion::Present);
                        return orig(p_sc, a, b, c, d, flags);
                    }
                    com_release(p_dev);
                }
            }
        }
    }
    orig(p_sc, a, b, c, d, flags)
}

macro_rules! define_present_stub {
    ($name:ident, $slot:expr) => {
        unsafe extern "system" fn $name(
            p_dev: *mut IDirect3DDevice9,
            a: *const RECT,
            b: *const RECT,
            c: HWND,
            d: *const c_void,
        ) -> HRESULT {
            hooked_present_common($slot, p_dev, a, b, c, d)
        }
    };
}

macro_rules! define_present_ex_stub {
    ($name:ident, $slot:expr) => {
        unsafe extern "system" fn $name(
            p_dev_ex: *mut IDirect3DDevice9Ex,
            a: *const RECT,
            b: *const RECT,
            c: HWND,
            d: *const c_void,
            flags: DWORD,
        ) -> HRESULT {
            hooked_present_ex_common($slot, p_dev_ex, a, b, c, d, flags)
        }
    };
}

macro_rules! define_begin_scene_stub {
    ($name:ident, $slot:expr) => {
        unsafe extern "system" fn $name(p_dev: *mut IDirect3DDevice9) -> HRESULT {
            hooked_begin_scene_common($slot, p_dev)
        }
    };
}

macro_rules! define_swapchain_present_stub {
    ($name:ident, $slot:expr) => {
        unsafe extern "system" fn $name(
            p_sc: *mut c_void,
            a: *const RECT,
            b: *const RECT,
            c: HWND,
            d: *const c_void,
            flags: DWORD,
        ) -> HRESULT {
            hooked_swapchain_present_common($slot, p_sc, a, b, c, d, flags)
        }
    };
}

define_present_stub!(hooked_present_0, 0);
define_present_stub!(hooked_present_1, 1);
define_present_stub!(hooked_present_2, 2);
define_present_stub!(hooked_present_3, 3);

define_present_ex_stub!(hooked_present_ex_0, 0);
define_present_ex_stub!(hooked_present_ex_1, 1);
define_present_ex_stub!(hooked_present_ex_2, 2);
define_present_ex_stub!(hooked_present_ex_3, 3);

define_begin_scene_stub!(hooked_begin_scene_0, 0);
define_begin_scene_stub!(hooked_begin_scene_1, 1);
define_begin_scene_stub!(hooked_begin_scene_2, 2);
define_begin_scene_stub!(hooked_begin_scene_3, 3);

define_swapchain_present_stub!(hooked_swapchain_present_0, 0);
define_swapchain_present_stub!(hooked_swapchain_present_1, 1);
define_swapchain_present_stub!(hooked_swapchain_present_2, 2);
define_swapchain_present_stub!(hooked_swapchain_present_3, 3);

unsafe fn hook_present_target(target: *mut c_void) {
    let stubs = [
        hooked_present_0 as *mut c_void,
        hooked_present_1 as *mut c_void,
        hooked_present_2 as *mut c_void,
        hooked_present_3 as *mut c_void,
    ];
    let _ = install_multi_hook(&PRESENT_HOOKS, stubs, target, "Present");
}

unsafe fn hook_present_ex_target(target: *mut c_void) {
    let stubs = [
        hooked_present_ex_0 as *mut c_void,
        hooked_present_ex_1 as *mut c_void,
        hooked_present_ex_2 as *mut c_void,
        hooked_present_ex_3 as *mut c_void,
    ];
    let _ = install_multi_hook(&PRESENT_EX_HOOKS, stubs, target, "PresentEx");
}

unsafe fn hook_begin_scene_target(target: *mut c_void) {
    let stubs = [
        hooked_begin_scene_0 as *mut c_void,
        hooked_begin_scene_1 as *mut c_void,
        hooked_begin_scene_2 as *mut c_void,
        hooked_begin_scene_3 as *mut c_void,
    ];
    let _ = install_multi_hook(&BEGIN_SCENE_HOOKS, stubs, target, "BeginScene");
}

unsafe fn hook_swapchain_present_target(target: *mut c_void) {
    let stubs = [
        hooked_swapchain_present_0 as *mut c_void,
        hooked_swapchain_present_1 as *mut c_void,
        hooked_swapchain_present_2 as *mut c_void,
        hooked_swapchain_present_3 as *mut c_void,
    ];
    let _ = install_multi_hook(&SWAPCHAIN_PRESENT_HOOKS, stubs, target, "SwapChain::Present");
}

unsafe fn rebind_present_hooks(p_dev: *mut IDirect3DDevice9) {
    if p_dev.is_null() {
        return;
    }
    let present_addr = *com_vtable(p_dev.cast()).add(17);
    hook_present_target(present_addr);

    // If the device implements IDirect3DDevice9Ex, also hook PresentEx (vtable slot 121)
    // whenever it points to a distinct function from Present.
    if let Some(p_ex) = com_query_interface(p_dev.cast(), &IID_IDIRECT3DDEVICE9EX) {
        let present_ex_addr = *com_vtable(p_ex).add(121);
        com_release(p_ex);
        if !present_ex_addr.is_null() && present_ex_addr != present_addr {
            hook_present_ex_target(present_ex_addr);
        }
    }
}

// ============================================================================
// Device Adoption & IDirect3D9/Ex Vtable Hooking
// ============================================================================

unsafe fn on_device_created(
    p_dev: *mut IDirect3DDevice9,
    bb_w: u32,
    bb_h: u32,
    device_type: u32,
    source: &str,
) {
    if p_dev.is_null() {
        log_msg!("[PROTO-RTX] on_device_created({}) skipped: null device\n", source);
        return;
    }
    let present_addr = *com_vtable(p_dev.cast()).add(17);
    let d3d9_mod = D3D9_MODULE.load(Ordering::Acquire) as HMODULE;
    let new_in_d3d9 = !d3d9_mod.is_null() && ptr_in_module(d3d9_mod, present_addr);
    let new_is_dummy = is_dummy_probe_device(bb_w, bb_h, device_type);
    let cur_dev = active_device();
    let decision = decide_device_adoption(
        !cur_dev.is_null(),
        ACTIVE_DEVICE_IN_D3D9.load(Ordering::Acquire),
        ACTIVE_DEVICE_IS_DUMMY.load(Ordering::Acquire),
        p_dev == cur_dev,
        new_in_d3d9,
        new_is_dummy,
    );

    match decision {
        DeviceAdoptionDecision::KeepExisting(reason) => {
            log_msg!(
                "[PROTO-RTX] Skipping D3D9 device {:p} (source={} reason={} active={:p} bb={}x{} type={} vtable_Present={} inD3d9={})\n",
                p_dev,
                source,
                reason,
                cur_dev,
                bb_w,
                bb_h,
                device_type,
                describe_code_addr(present_addr),
                new_in_d3d9 as i32
            );
        }
        DeviceAdoptionDecision::AdoptInitial
        | DeviceAdoptionDecision::UpgradeToRealD3d9
        | DeviceAdoptionDecision::ReplaceDevice => {
            G_DEVICE.store(p_dev, Ordering::Release);
            ACTIVE_DEVICE_IN_D3D9.store(new_in_d3d9, Ordering::Release);
            ACTIVE_DEVICE_IS_DUMMY.store(new_is_dummy, Ordering::Release);
            log_msg!(
                "[PROTO-RTX] Captured real D3D9 Device: {:p} (decision={:?} source={} bb={}x{} vtable_Present={} inD3d9={})\n",
                p_dev,
                decision,
                source,
                bb_w,
                bb_h,
                describe_code_addr(present_addr),
                new_in_d3d9 as i32
            );
            if rebind_device_hooks_if_needed(p_dev) {
                rebind_present_hooks(p_dev);
            } else {
                log_msg!("[V22] Device hook installation failed\n");
            }
        }
    }
}

unsafe fn hook_create_device_target(target: *mut c_void) {
    let stubs = [
        hooked_create_device_0 as *mut c_void,
        hooked_create_device_1 as *mut c_void,
        hooked_create_device_2 as *mut c_void,
        hooked_create_device_3 as *mut c_void,
    ];
    let _ = install_multi_hook(&CREATE_DEVICE_HOOKS, stubs, target, "IDirect3D9::CreateDevice");
}

unsafe fn hook_create_device_ex_target(target: *mut c_void) {
    let stubs = [
        hooked_create_device_ex_0 as *mut c_void,
        hooked_create_device_ex_1 as *mut c_void,
        hooked_create_device_ex_2 as *mut c_void,
        hooked_create_device_ex_3 as *mut c_void,
    ];
    let _ = install_multi_hook(
        &CREATE_DEVICE_EX_HOOKS,
        stubs,
        target,
        "IDirect3D9Ex::CreateDeviceEx",
    );
}

unsafe fn hook_d3d9_vtable_from_obj(p_d3d: *mut c_void, is_ex_known: bool) {
    if p_d3d.is_null() {
        return;
    }
    let vtbl = com_vtable(p_d3d);
    if vtbl.is_null() {
        return;
    }
    hook_create_device_target(*vtbl.add(16));
    if is_ex_known {
        hook_create_device_ex_target(*vtbl.add(20));
    } else if let Some(p_ex) = com_query_interface(p_d3d, &IID_IDIRECT3D9EX) {
        let ex_vtbl = com_vtable(p_ex);
        if !ex_vtbl.is_null() {
            hook_create_device_target(*ex_vtbl.add(16));
            hook_create_device_ex_target(*ex_vtbl.add(20));
        }
        com_release(p_ex);
    }
}

// ============================================================================
// Multi-Slot CreateDevice / CreateDeviceEx / Direct3DCreate9 / Direct3DCreate9Ex Detours
// ============================================================================

unsafe fn hooked_create_device_common(
    slot: usize,
    p_d3d: *mut IDirect3D9,
    adapter: UINT,
    device_type: D3DDEVTYPE,
    h_focus_window: HWND,
    behavior_flags: DWORD,
    p_presentation_parameters: *mut D3DPRESENT_PARAMETERS,
    pp_returned_device_interface: *mut *mut IDirect3DDevice9,
) -> HRESULT {
    let orig_ptr = CREATE_DEVICE_HOOKS.orig(slot);
    if orig_ptr.is_null() {
        log_msg!(
            "[PROTO-RTX] ERROR: CreateDevice [slot={}] has null orig trampoline\n",
            slot
        );
        return E_FAIL;
    }
    let (req_w, req_h, req_win) = if !p_presentation_parameters.is_null() {
        let pp = &*p_presentation_parameters;
        (pp.back_buffer_width, pp.back_buffer_height, pp.windowed)
    } else {
        (0, 0, 0)
    };
    let orig: CreateDeviceFn = std::mem::transmute(orig_ptr);
    let hr = {
        let _in_cd = ThreadCounterGuard::enter(&IN_CREATE_DEVICE);
        orig(
            p_d3d,
            adapter,
            device_type,
            h_focus_window,
            behavior_flags,
            p_presentation_parameters,
            pp_returned_device_interface,
        )
    };
    let out_dev = if !pp_returned_device_interface.is_null() {
        *pp_returned_device_interface
    } else {
        std::ptr::null_mut()
    };
    log_msg!(
        "[PROTO-RTX] CreateDevice [slot={}] d3d={:p} adapter={} type={} hwnd={:p} flags={:#X} bb={}x{} win={} -> hr={:#010X} dev={:p}\n",
        slot,
        p_d3d,
        adapter,
        device_type,
        h_focus_window,
        behavior_flags,
        req_w,
        req_h,
        req_win,
        hr as u32,
        out_dev
    );
    if succeeded(hr) && !out_dev.is_null() {
        let (final_w, final_h) = if !p_presentation_parameters.is_null() {
            let pp = &*p_presentation_parameters;
            (pp.back_buffer_width, pp.back_buffer_height)
        } else {
            (req_w, req_h)
        };
        on_device_created(out_dev, final_w, final_h, device_type, "CreateDevice");
    } else {
        log_msg!(
            "[PROTO-RTX] CreateDevice [slot={}] early exit: hr={:#010X} out_dev={:p}\n",
            slot,
            hr as u32,
            out_dev
        );
    }
    hr
}

unsafe fn hooked_create_device_ex_common(
    slot: usize,
    p_d3d: *mut IDirect3D9Ex,
    adapter: UINT,
    device_type: D3DDEVTYPE,
    h_focus_window: HWND,
    behavior_flags: DWORD,
    p_presentation_parameters: *mut D3DPRESENT_PARAMETERS,
    p_fullscreen_display_mode: *mut D3DDISPLAYMODEEX,
    pp_returned_device_interface: *mut *mut IDirect3DDevice9Ex,
) -> HRESULT {
    let orig_ptr = CREATE_DEVICE_EX_HOOKS.orig(slot);
    if orig_ptr.is_null() {
        log_msg!(
            "[PROTO-RTX] ERROR: CreateDeviceEx [slot={}] has null orig trampoline\n",
            slot
        );
        return E_FAIL;
    }
    let (req_w, req_h, req_win) = if !p_presentation_parameters.is_null() {
        let pp = &*p_presentation_parameters;
        (pp.back_buffer_width, pp.back_buffer_height, pp.windowed)
    } else {
        (0, 0, 0)
    };
    let orig: CreateDeviceExFn = std::mem::transmute(orig_ptr);
    let hr = {
        let _in_cd = ThreadCounterGuard::enter(&IN_CREATE_DEVICE);
        orig(
            p_d3d,
            adapter,
            device_type,
            h_focus_window,
            behavior_flags,
            p_presentation_parameters,
            p_fullscreen_display_mode,
            pp_returned_device_interface,
        )
    };
    let out_dev = if !pp_returned_device_interface.is_null() {
        *pp_returned_device_interface as *mut IDirect3DDevice9
    } else {
        std::ptr::null_mut()
    };
    log_msg!(
        "[PROTO-RTX] CreateDeviceEx [slot={}] d3dEx={:p} adapter={} type={} hwnd={:p} flags={:#X} bb={}x{} win={} -> hr={:#010X} dev={:p}\n",
        slot,
        p_d3d,
        adapter,
        device_type,
        h_focus_window,
        behavior_flags,
        req_w,
        req_h,
        req_win,
        hr as u32,
        out_dev
    );
    if succeeded(hr) && !out_dev.is_null() {
        let (final_w, final_h) = if !p_presentation_parameters.is_null() {
            let pp = &*p_presentation_parameters;
            (pp.back_buffer_width, pp.back_buffer_height)
        } else {
            (req_w, req_h)
        };
        on_device_created(out_dev, final_w, final_h, device_type, "CreateDeviceEx");
    } else {
        log_msg!(
            "[PROTO-RTX] CreateDeviceEx [slot={}] early exit: hr={:#010X} out_dev={:p}\n",
            slot,
            hr as u32,
            out_dev
        );
    }
    hr
}

unsafe fn hooked_direct3d_create9_common(slot: usize, sdk_version: UINT) -> *mut IDirect3D9 {
    let orig_ptr = D3D_CREATE9_HOOKS.orig(slot);
    if orig_ptr.is_null() {
        return std::ptr::null_mut();
    }
    let internal = in_internal_d3d_probe();
    let orig: Direct3DCreate9Fn = std::mem::transmute(orig_ptr);
    let p_d3d = orig(sdk_version);
    if !internal {
        let cd_desc = if !p_d3d.is_null() {
            describe_code_addr(*com_vtable(p_d3d.cast()).add(16))
        } else {
            String::from("0x0 (<null>)")
        };
        log_msg!(
            "[PROTO-RTX] Direct3DCreate9({}) [slot={}] -> d3d={:p} vtable_CreateDevice={}\n",
            sdk_version,
            slot,
            p_d3d,
            cd_desc
        );
    }
    if !p_d3d.is_null() {
        hook_d3d9_vtable_from_obj(p_d3d.cast(), false);
    }
    p_d3d
}

unsafe fn hooked_direct3d_create9_ex_common(
    slot: usize,
    sdk_version: UINT,
    pp_d3d_ex: *mut *mut IDirect3D9Ex,
) -> HRESULT {
    let orig_ptr = D3D_CREATE9_EX_HOOKS.orig(slot);
    if orig_ptr.is_null() {
        return E_FAIL;
    }
    let internal = in_internal_d3d_probe();
    let orig: Direct3DCreate9ExFn = std::mem::transmute(orig_ptr);
    let hr = orig(sdk_version, pp_d3d_ex);
    let p_d3d_ex = if !pp_d3d_ex.is_null() {
        *pp_d3d_ex
    } else {
        std::ptr::null_mut()
    };
    if !internal {
        let (cd_desc, cdex_desc) = if succeeded(hr) && !p_d3d_ex.is_null() {
            let vtbl = com_vtable(p_d3d_ex.cast());
            (
                describe_code_addr(*vtbl.add(16)),
                describe_code_addr(*vtbl.add(20)),
            )
        } else {
            (String::from("0x0 (<null>)"), String::from("0x0 (<null>)"))
        };
        log_msg!(
            "[PROTO-RTX] Direct3DCreate9Ex({}) [slot={}] hr={:#010X} -> d3dEx={:p} CreateDevice={} CreateDeviceEx={}\n",
            sdk_version,
            slot,
            hr as u32,
            p_d3d_ex,
            cd_desc,
            cdex_desc
        );
    }
    if succeeded(hr) && !p_d3d_ex.is_null() {
        hook_d3d9_vtable_from_obj(p_d3d_ex.cast(), true);
    }
    hr
}

macro_rules! define_create_device_stub {
    ($name:ident, $slot:expr) => {
        unsafe extern "system" fn $name(
            p_d3d: *mut IDirect3D9,
            adapter: UINT,
            device_type: D3DDEVTYPE,
            h_focus_window: HWND,
            behavior_flags: DWORD,
            p_presentation_parameters: *mut D3DPRESENT_PARAMETERS,
            pp_returned_device_interface: *mut *mut IDirect3DDevice9,
        ) -> HRESULT {
            hooked_create_device_common(
                $slot,
                p_d3d,
                adapter,
                device_type,
                h_focus_window,
                behavior_flags,
                p_presentation_parameters,
                pp_returned_device_interface,
            )
        }
    };
}

macro_rules! define_create_device_ex_stub {
    ($name:ident, $slot:expr) => {
        unsafe extern "system" fn $name(
            p_d3d: *mut IDirect3D9Ex,
            adapter: UINT,
            device_type: D3DDEVTYPE,
            h_focus_window: HWND,
            behavior_flags: DWORD,
            p_presentation_parameters: *mut D3DPRESENT_PARAMETERS,
            p_fullscreen_display_mode: *mut D3DDISPLAYMODEEX,
            pp_returned_device_interface: *mut *mut IDirect3DDevice9Ex,
        ) -> HRESULT {
            hooked_create_device_ex_common(
                $slot,
                p_d3d,
                adapter,
                device_type,
                h_focus_window,
                behavior_flags,
                p_presentation_parameters,
                p_fullscreen_display_mode,
                pp_returned_device_interface,
            )
        }
    };
}

macro_rules! define_d3d_create9_stub {
    ($name:ident, $slot:expr) => {
        unsafe extern "system" fn $name(sdk_version: UINT) -> *mut IDirect3D9 {
            hooked_direct3d_create9_common($slot, sdk_version)
        }
    };
}

macro_rules! define_d3d_create9_ex_stub {
    ($name:ident, $slot:expr) => {
        unsafe extern "system" fn $name(
            sdk_version: UINT,
            pp_d3d_ex: *mut *mut IDirect3D9Ex,
        ) -> HRESULT {
            hooked_direct3d_create9_ex_common($slot, sdk_version, pp_d3d_ex)
        }
    };
}

define_create_device_stub!(hooked_create_device_0, 0);
define_create_device_stub!(hooked_create_device_1, 1);
define_create_device_stub!(hooked_create_device_2, 2);
define_create_device_stub!(hooked_create_device_3, 3);

define_create_device_ex_stub!(hooked_create_device_ex_0, 0);
define_create_device_ex_stub!(hooked_create_device_ex_1, 1);
define_create_device_ex_stub!(hooked_create_device_ex_2, 2);
define_create_device_ex_stub!(hooked_create_device_ex_3, 3);

define_d3d_create9_stub!(hooked_direct3d_create9_0, 0);
define_d3d_create9_stub!(hooked_direct3d_create9_1, 1);
define_d3d_create9_stub!(hooked_direct3d_create9_2, 2);
define_d3d_create9_stub!(hooked_direct3d_create9_3, 3);

define_d3d_create9_ex_stub!(hooked_direct3d_create9_ex_0, 0);
define_d3d_create9_ex_stub!(hooked_direct3d_create9_ex_1, 1);
define_d3d_create9_ex_stub!(hooked_direct3d_create9_ex_2, 2);
define_d3d_create9_ex_stub!(hooked_direct3d_create9_ex_3, 3);

// ============================================================================
// D3D9 / D3D9Ex Discovery & Pre-Hooking (Immune to GetProcAddress / EAT Redirection)
// ============================================================================

unsafe fn hook_d3d9_create_candidates(
    h_d3d9: HMODULE,
    h_engine: HMODULE,
    probe_vtables: bool,
) {
    let (pe_c9, pe_c9_lookup) = resolve_pe_export_in_module(h_d3d9, "Direct3DCreate9");
    let (pe_c9ex, pe_c9ex_lookup) = resolve_pe_export_in_module(h_d3d9, "Direct3DCreate9Ex");
    let iat_c9 = resolve_pe_iat_target(h_engine, "d3d9.dll", "Direct3DCreate9");
    let iat_c9ex = resolve_pe_iat_target(h_engine, "d3d9.dll", "Direct3DCreate9Ex");
    let gpa_c9 = GetProcAddress(h_d3d9, b"Direct3DCreate9\0".as_ptr()).map(|f| f as *mut c_void);
    let gpa_c9ex =
        GetProcAddress(h_d3d9, b"Direct3DCreate9Ex\0".as_ptr()).map(|f| f as *mut c_void);

    // If an external EAT hook patched d3d9.dll's export RVA outside the image, fall back to
    // binary-verified Remix Bridge RVAs so the real d3d9.dll path is still hooked.
    let mut fallback_c9 = std::ptr::null_mut();
    let mut fallback_c9ex = std::ptr::null_mut();
    let mut fallback_cd = std::ptr::null_mut();
    let mut fallback_cdex = std::ptr::null_mut();
    if matches!(pe_c9_lookup, PeExportLookup::OutsideImage { .. })
        || matches!(pe_c9ex_lookup, PeExportLookup::OutsideImage { .. })
    {
        log_msg!(
            "[PROTO-RTX] WARNING: d3d9.dll PE EAT redirection detected (c9={:?} c9ex={:?})\n",
            pe_c9_lookup,
            pe_c9ex_lookup
        );
        let base = h_d3d9 as *const u8;
        match identify_remix_bridge(h_d3d9) {
            RemixBridgeIdentity::VerifiedV2 => {
                fallback_c9 = base.add(0x50940) as *mut c_void;
                fallback_c9ex = base.add(0x50A20) as *mut c_void;
                fallback_cd = base.add(0x52D40) as *mut c_void;
                fallback_cdex = base.add(0x52DA0) as *mut c_void;
            }
            RemixBridgeIdentity::VerifiedGta4Fork => {
                fallback_c9 = base.add(0x51460) as *mut c_void;
                fallback_c9ex = base.add(0x51540) as *mut c_void;
                fallback_cd = base.add(0x53900) as *mut c_void;
                fallback_cdex = base.add(0x53960) as *mut c_void;
            }
            _ => {}
        }
    }

    log_msg!(
        "[PROTO-RTX] Direct3DCreate9 candidates: pe={} iat={} gpa={}\n",
        describe_code_addr(pe_c9.unwrap_or(std::ptr::null_mut())),
        describe_code_addr(iat_c9.unwrap_or(std::ptr::null_mut())),
        describe_code_addr(gpa_c9.unwrap_or(std::ptr::null_mut()))
    );
    log_msg!(
        "[PROTO-RTX] Direct3DCreate9Ex candidates: pe={} iat={} gpa={}\n",
        describe_code_addr(pe_c9ex.unwrap_or(std::ptr::null_mut())),
        describe_code_addr(iat_c9ex.unwrap_or(std::ptr::null_mut())),
        describe_code_addr(gpa_c9ex.unwrap_or(std::ptr::null_mut()))
    );

    let c9_stubs = [
        hooked_direct3d_create9_0 as *mut c_void,
        hooked_direct3d_create9_1 as *mut c_void,
        hooked_direct3d_create9_2 as *mut c_void,
        hooked_direct3d_create9_3 as *mut c_void,
    ];
    let c9ex_stubs = [
        hooked_direct3d_create9_ex_0 as *mut c_void,
        hooked_direct3d_create9_ex_1 as *mut c_void,
        hooked_direct3d_create9_ex_2 as *mut c_void,
        hooked_direct3d_create9_ex_3 as *mut c_void,
    ];

    // Order puts real d3d9.dll PE export & game IAT FIRST so slot 0 is the real d3d9.dll path.
    let (c9_unique, c9_len) = collect_unique_non_null::<HOOK_SLOTS>(&[
        pe_c9.unwrap_or(std::ptr::null_mut()),
        iat_c9.unwrap_or(std::ptr::null_mut()),
        gpa_c9.unwrap_or(std::ptr::null_mut()),
        fallback_c9,
    ]);
    let mut c9_origs = [std::ptr::null_mut(); HOOK_SLOTS];
    let mut c9_orig_len = 0usize;
    for &target in &c9_unique[..c9_len] {
        if let Some(orig) = install_multi_hook(&D3D_CREATE9_HOOKS, c9_stubs, target, "Direct3DCreate9")
        {
            if !orig.is_null() && c9_orig_len < HOOK_SLOTS {
                c9_origs[c9_orig_len] = orig;
                c9_orig_len += 1;
            }
        }
    }

    let (c9ex_unique, c9ex_len) = collect_unique_non_null::<HOOK_SLOTS>(&[
        pe_c9ex.unwrap_or(std::ptr::null_mut()),
        iat_c9ex.unwrap_or(std::ptr::null_mut()),
        gpa_c9ex.unwrap_or(std::ptr::null_mut()),
        fallback_c9ex,
    ]);
    let mut c9ex_origs = [std::ptr::null_mut(); HOOK_SLOTS];
    let mut c9ex_orig_len = 0usize;
    for &target in &c9ex_unique[..c9ex_len] {
        if let Some(orig) =
            install_multi_hook(&D3D_CREATE9_EX_HOOKS, c9ex_stubs, target, "Direct3DCreate9Ex")
        {
            if !orig.is_null() && c9ex_orig_len < HOOK_SLOTS {
                c9ex_origs[c9ex_orig_len] = orig;
                c9ex_orig_len += 1;
            }
        }
    }

    if !fallback_cd.is_null() {
        hook_create_device_target(fallback_cd);
    }
    if !fallback_cdex.is_null() {
        hook_create_device_ex_target(fallback_cdex);
    }

    // Resolve Remix Bridge COM vtables directly from in-memory MSVC x86 RTTI in <0.2 ms with ZERO
    // IPC or dummy device creation. Pre-hooking CreateDevice/CreateDeviceEx AND Present/PresentEx/
    // BeginScene/SwapChain::Present before any Direct3DCreate9 probe eliminates both the startup
    // race against the main thread and silent failure when CreateDevice already ran or was wrapped.
    let base = h_d3d9 as *const u8;
    let rtti = resolve_remix_bridge_vtable_targets(h_d3d9);
    let mut rtti_found_cd = false;
    let mut rtti_found_device = false;
    if let Some(rva) = rtti.create_device {
        hook_create_device_target(base.add(rva) as *mut c_void);
        rtti_found_cd = true;
    }
    if let Some(rva) = rtti.create_device_ex {
        hook_create_device_ex_target(base.add(rva) as *mut c_void);
    }
    for rva in rtti.present.into_iter().flatten() {
        hook_present_target(base.add(rva) as *mut c_void);
        rtti_found_device = true;
    }
    for rva in rtti.present_ex.into_iter().flatten() {
        hook_present_ex_target(base.add(rva) as *mut c_void);
        rtti_found_device = true;
    }
    for rva in rtti.begin_scene.into_iter().flatten() {
        hook_begin_scene_target(base.add(rva) as *mut c_void);
        rtti_found_device = true;
    }
    if let Some(rva) = rtti.swapchain_present {
        hook_swapchain_present_target(base.add(rva) as *mut c_void);
        rtti_found_device = true;
    }

    // Verified static RVA fallback if RTTI was stripped in a known Remix Bridge binary.
    if !rtti_found_cd || !rtti_found_device {
        match identify_remix_bridge(h_d3d9) {
            RemixBridgeIdentity::VerifiedV2 => {
                if !rtti_found_cd {
                    hook_create_device_target(base.add(0x52D40) as *mut c_void);
                    hook_create_device_ex_target(base.add(0x52DA0) as *mut c_void);
                    rtti_found_cd = true;
                }
                if !rtti_found_device {
                    hook_present_target(base.add(0x31610) as *mut c_void);
                    hook_present_ex_target(base.add(0x31660) as *mut c_void);
                    hook_begin_scene_target(base.add(0x27C60) as *mut c_void);
                    hook_begin_scene_target(base.add(0x27E80) as *mut c_void);
                    hook_swapchain_present_target(base.add(0x5A950) as *mut c_void);
                    rtti_found_device = true;
                }
            }
            RemixBridgeIdentity::VerifiedV1 => {
                if !rtti_found_cd {
                    hook_create_device_target(base.add(0x51720) as *mut c_void);
                    hook_create_device_ex_target(base.add(0x51780) as *mut c_void);
                    rtti_found_cd = true;
                }
                if !rtti_found_device {
                    hook_present_target(base.add(0x2FA00) as *mut c_void);
                    hook_present_ex_target(base.add(0x2FA50) as *mut c_void);
                    hook_begin_scene_target(base.add(0x263D0) as *mut c_void);
                    hook_begin_scene_target(base.add(0x26630) as *mut c_void);
                    hook_swapchain_present_target(base.add(0x57F40) as *mut c_void);
                    rtti_found_device = true;
                }
            }
            RemixBridgeIdentity::VerifiedGta4Fork => {
                if !rtti_found_cd {
                    hook_create_device_target(base.add(0x53900) as *mut c_void);
                    hook_create_device_ex_target(base.add(0x53960) as *mut c_void);
                    rtti_found_cd = true;
                }
            }
            _ => {}
        }
    }
    log_msg!(
        "[PROTO-RTX] Late-device pre-hooks ready (rttiCd={} rttiDev={} present={} presentEx={} beginScene={} swapChain={})\n",
        rtti_found_cd as i32,
        rtti_found_device as i32,
        !PRESENT_HOOKS.targets[0].load(Ordering::Acquire).is_null() as i32,
        !PRESENT_EX_HOOKS.targets[0].load(Ordering::Acquire).is_null() as i32,
        !BEGIN_SCENE_HOOKS.targets[0].load(Ordering::Acquire).is_null() as i32,
        !SWAPCHAIN_PRESENT_HOOKS.targets[0].load(Ordering::Acquire).is_null() as i32
    );

    // Only probe Direct3DCreate9/Ex trampolines when CreateDevice was not resolved from RTTI/table
    // OR when an external wrapper redirected IAT/GPA away from pe_c9 (skip slot 0 if already known
    // so we avoid an unnecessary cross-thread Remix bridge call racing against the main thread).
    if probe_vtables && (!rtti_found_cd || c9_orig_len > 1 || c9ex_orig_len > 1) {
        let _probe = ThreadCounterGuard::enter(&IN_INTERNAL_D3D_PROBE);
        let c9_start = if rtti_found_cd && pe_c9.is_some() { 1 } else { 0 };
        for &orig_c9 in &c9_origs[c9_start..c9_orig_len] {
            let fn_c9: Direct3DCreate9Fn = std::mem::transmute(orig_c9);
            let p_temp = fn_c9(D3D_SDK_VERSION);
            if !p_temp.is_null() {
                hook_d3d9_vtable_from_obj(p_temp.cast(), false);
                com_release(p_temp);
            }
        }
        let c9ex_start = if rtti_found_cd && pe_c9ex.is_some() { 1 } else { 0 };
        for &orig_c9ex in &c9ex_origs[c9ex_start..c9ex_orig_len] {
            let fn_c9ex: Direct3DCreate9ExFn = std::mem::transmute(orig_c9ex);
            let mut p_temp_ex: *mut IDirect3D9Ex = std::ptr::null_mut();
            let hr = fn_c9ex(D3D_SDK_VERSION, &mut p_temp_ex);
            if succeeded(hr) && !p_temp_ex.is_null() {
                hook_d3d9_vtable_from_obj(p_temp_ex.cast(), true);
                com_release(p_temp_ex);
            }
        }
    }
}

unsafe fn log_missing_device_diagnostic(h_d3d9: HMODULE, h_engine: HMODULE) {
    let bridge_id = if !h_d3d9.is_null() {
        identify_remix_bridge(h_d3d9)
    } else {
        RemixBridgeIdentity::Unknown
    };
    let iat_now = if !h_engine.is_null() {
        resolve_pe_iat_target(h_engine, "d3d9.dll", "Direct3DCreate9")
    } else {
        None
    };
    if let Some(iat_c9) = iat_now {
        let c9_stubs = [
            hooked_direct3d_create9_0 as *mut c_void,
            hooked_direct3d_create9_1 as *mut c_void,
            hooked_direct3d_create9_2 as *mut c_void,
            hooked_direct3d_create9_3 as *mut c_void,
        ];
        let _ = install_multi_hook(
            &D3D_CREATE9_HOOKS,
            c9_stubs,
            iat_c9,
            "Direct3DCreate9(watchdogIAT)",
        );
    }
    let c9_t = D3D_CREATE9_HOOKS.targets[0].load(Ordering::Acquire);
    let cd_t = CREATE_DEVICE_HOOKS.targets[0].load(Ordering::Acquire);
    let pr_t = PRESENT_HOOKS.targets[0].load(Ordering::Acquire);
    let bs_t = BEGIN_SCENE_HOOKS.targets[0].load(Ordering::Acquire);
    let sc_t = SWAPCHAIN_PRESENT_HOOKS.targets[0].load(Ordering::Acquire);

    const PROBE_MODS: [&[u8]; 16] = [
        b"GameOverlayRenderer.dll\0",
        b"RTSSHooks.dll\0",
        b"DiscordHook.dll\0",
        b"nvspcap.dll\0",
        b"OWClient.dll\0",
        b"graphics-hook32.dll\0",
        b"SpecialK32.dll\0",
        b"ReShade32.dll\0",
        b"fraps32.dll\0",
        b"bdcam.dll\0",
        b"amdihk32.dll\0",
        b"dxgi.dll\0",
        b"dinput8.dll\0",
        b"binkw32.dll\0",
        b"prototype_fix.asi\0",
        b"nvd3dum.dll\0",
    ];
    let mut loaded = Vec::new();
    for &m in &PROBE_MODS {
        if !GetModuleHandleA(m.as_ptr()).is_null() {
            if let Ok(s) = std::str::from_utf8(&m[..m.len() - 1]) {
                loaded.push(s);
            }
        }
    }
    log_msg!(
        "[PROTO-RTX] DIAGNOSTIC: No D3D9 device captured after 12000ms (bridge={:?} iat={} bytes[c9={} cd={} present={} beginScene={} swapChain={}] mods=[{}])\n",
        bridge_id,
        describe_code_addr(iat_now.unwrap_or(std::ptr::null_mut())),
        read_code_prefix_hex(c9_t, 6),
        read_code_prefix_hex(cd_t, 6),
        read_code_prefix_hex(pr_t, 6),
        read_code_prefix_hex(bs_t, 6),
        read_code_prefix_hex(sc_t, 6),
        loaded.join(",")
    );
}

unsafe extern "system" fn init_hook_thread(_: *mut c_void) -> DWORD {
    log_msg!("[PROTO-RTX] Background initialization thread started.\n");

    let initialize_status = MH_Initialize();
    if initialize_status != MH_OK && initialize_status != MH_ERROR_ALREADY_INITIALIZED {
        log_msg!(
            "[V22] MinHook initialization failed: {}\n",
            initialize_status
        );
        return 1;
    }

    let mut h_engine: HMODULE = std::ptr::null_mut();
    let mut h_d3d9: HMODULE = std::ptr::null_mut();
    let mut d3d9_hooked = false;
    let mut engine_hooked = false;

    for _ in 0..200 {
        if h_d3d9.is_null() {
            h_d3d9 = GetModuleHandleA(b"d3d9.dll\0".as_ptr());
        }
        if h_engine.is_null() {
            h_engine = GetModuleHandleA(b"prototypeenginef.dll\0".as_ptr());
        }

        // Hook d3d9.dll FIRST as soon as it is loaded (before 4x 20MB engine SHA-256 disk reads)
        // so early Direct3DCreate9 / CreateDevice calls are never missed under ASI loader delays.
        if !d3d9_hooked && !h_d3d9.is_null() {
            d3d9_hooked = true;
            D3D9_MODULE.store(h_d3d9 as *mut c_void, Ordering::Release);
            log_msg!(
                "[PROTO-RTX] Found d3d9.dll at {} (base={:p})\n",
                describe_code_addr(h_d3d9 as *const c_void),
                h_d3d9
            );
            hook_d3d9_create_candidates(h_d3d9, h_engine, true);
        }

        if !engine_hooked && !h_engine.is_null() {
            engine_hooked = true;
            // Re-check prototypeenginef.dll IAT in case it loaded after d3d9.dll was first hooked.
            if d3d9_hooked && !h_d3d9.is_null() {
                if let Some(iat_c9) = resolve_pe_iat_target(h_engine, "d3d9.dll", "Direct3DCreate9")
                {
                    let c9_stubs = [
                        hooked_direct3d_create9_0 as *mut c_void,
                        hooked_direct3d_create9_1 as *mut c_void,
                        hooked_direct3d_create9_2 as *mut c_void,
                        hooked_direct3d_create9_3 as *mut c_void,
                    ];
                    let _ = install_multi_hook(
                        &D3D_CREATE9_HOOKS,
                        c9_stubs,
                        iat_c9,
                        "Direct3DCreate9(engineIAT)",
                    );
                }
                if let Some(iat_c9ex) =
                    resolve_pe_iat_target(h_engine, "d3d9.dll", "Direct3DCreate9Ex")
                {
                    let c9ex_stubs = [
                        hooked_direct3d_create9_ex_0 as *mut c_void,
                        hooked_direct3d_create9_ex_1 as *mut c_void,
                        hooked_direct3d_create9_ex_2 as *mut c_void,
                        hooked_direct3d_create9_ex_3 as *mut c_void,
                    ];
                    let _ = install_multi_hook(
                        &D3D_CREATE9_EX_HOOKS,
                        c9ex_stubs,
                        iat_c9ex,
                        "Direct3DCreate9Ex(engineIAT)",
                    );
                }
            }

            log_msg!(
                "[PROTO-RTX] Found prototypeenginef.dll at {:p}\n",
                h_engine
            );
            install_engine_camera_hook(h_engine);
            install_engine_visibility_hooks(h_engine);
            install_engine_lights_hook(h_engine);
        }

        if d3d9_hooked && engine_hooked {
            break;
        }
        Sleep(25);
    }

    if !engine_hooked {
        log_msg!("[PROTO-RTX] ERROR: prototypeenginef.dll not found!\n");
    }
    if !d3d9_hooked {
        log_msg!("[PROTO-RTX] ERROR: d3d9.dll not found!\n");
    } else {
        // Lightweight one-shot watchdog: exits silently as soon as CreateDevice or late Present/
        // BeginScene/SwapChain adoption captures the real device. If still missing after 12 s
        // (past normal 5-8 s Remix shader prewarm), logs exact prologue bytes and loaded overlay
        // DLL basenames once to expose post-hook overwrites or alternate d3d9 wrappers.
        for tick in 0..52u32 {
            if !active_device().is_null() {
                break;
            }
            if tick == 48 {
                log_missing_device_diagnostic(h_d3d9, h_engine);
            }
            Sleep(250);
        }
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
