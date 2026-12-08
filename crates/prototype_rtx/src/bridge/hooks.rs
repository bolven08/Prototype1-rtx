use crate::bridge::api_atmosphere::{
    force_atmosphere_resync, observe_world_fog_once, reset_api_atmosphere, update_api_atmosphere,
};
use crate::bridge::api_camera::{request_nrc_history_reset, reset_api_camera, update_api_camera};
use crate::bridge::api_lights::{reset_api_lights, update_api_lights};
use crate::bridge::sun_bridge::{
    force_sun_resync, is_vanilla_passthrough_active, poll_runtime_remix_state,
};
use crate::bridge::particle_probe::initialize_particle_probe;
use crate::bridge::particle_query_replay::{
    initialize_particle_query_replay, is_particle_query_replay, shutdown_particle_query_replay,
};
use crate::bridge::remix_api_client::{record_frame_tick, report_remix_api_telemetry};
use crate::bridge::render_performance::{
    render_optimizations_enabled, render_performance_frame, reset_render_performance, DrawPhase,
    FrameRegion, RenderDrawSample, RenderFrameRegion,
};
use crate::bridge::submission_diagnostics::{
    initialize_submission_diagnostics, shutdown_submission_diagnostics,
    submission_diagnostics_frame, submission_order,
};
use crate::bridge::texture_bridge::{
    can_skip_native_shadow_draw, configure_depth_batching, end_depth_batch,
    initialize_texture_bridge, is_current_depth_disabled_world_effect, match_native_shadow_draw,
    read_current_shader_matrices, reset_texture_bridge, sync_texture_bridge_frame,
    texture_bridge_capture_active, texture_bridge_frame, warmup_texture_bridge_effects,
    DepthColorDraw, DepthDecision, DrawCallInfo, MaterialDrawScope, ShaderMatrices,
};
use crate::bridge::vertex_range_guard::{
    initialize_vertex_range_guard, invalidate_vertex_range_shadow_state, reset_vertex_range_guard,
    shutdown_vertex_range_guard, vertex_range_guard_frame, VertexRangeGuard,
};
use crate::engine::identity::{is_verified_engine, resolve_engine_identity};
use crate::engine::main_camera::{
    current_main_renderer_camera, install_main_renderer_camera, invalidate_main_renderer_camera,
    report_main_renderer_camera,
};
use crate::engine::visibility::{
    publish_engine_visibility_eye, record_native_pass_skipped, record_submitted_draw,
    set_world_camera_active,
};
use crate::ffi::d3d9::{
    com_add_ref, com_release, com_vtable, dev_get_back_buffer, dev_get_creation_parameters,
    dev_get_render_state, dev_get_render_target, dev_get_vertex_declaration, dev_get_viewport,
    failed, succeeded, surf_get_desc, vdecl_get_declaration, ComRef, D3DBACKBUFFER_TYPE_MONO,
    D3DCOLOR, D3DDECLUSAGE_POSITIONT, D3DDEVICE_CREATION_PARAMETERS, D3DFMT_A16B16G16R16F,
    D3DFMT_UNKNOWN, D3DFORMAT, D3DMATRIX, D3DPRESENT_PARAMETERS, D3DPRIMITIVETYPE,
    D3DPT_TRIANGLEFAN, D3DPT_TRIANGLELIST, D3DPT_TRIANGLESTRIP, D3DRECT, D3DRS_COLORWRITEENABLE,
    D3DRS_ZENABLE, D3DSURFACE_DESC, D3DTEXTUREFILTERTYPE, D3DUSAGE_RENDERTARGET, D3DVERTEXELEMENT9,
    D3DVIEWPORT9, D3DZB_FALSE, D3DZB_TRUE, DWORD, E_FAIL, HRESULT, IDirect3DDevice9,
    IDirect3DSurface9, IDirect3DVertexBuffer9, IDirect3DVertexDeclaration9, IDirect3DVertexShader9,
    INT, MAXD3DDECLLENGTH, S_OK, UINT,
};
use crate::ffi::minhook::{
    MH_CreateHook, MH_DisableHook, MH_EnableHook, MH_RemoveHook, MH_ALL_HOOKS, MH_OK,
};
use crate::ffi::seh::seh_try;
use crate::log_msg;
use crate::math::camera_cache::CameraRecoveryCache;
use crate::math::camera_math::{
    camera_matches_wvp, matches_main_renderer_camera, recover_camera, recover_world_for_camera,
    recover_world_with_draw_depth, RecoveredCamera, ViewInverseCache,
};
use crate::math::matrix;
use crate::policy::material_policy::is_horizontal_fov_valid;
use crate::policy::visibility_policy::world_pos_if_placed;
use crate::scopes::draw_state_scope::CameraTransformScope;
use crate::sync::SrwLock;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, Ordering};
use windows_sys::Win32::Foundation::{HMODULE, RECT};
use windows_sys::Win32::System::Memory::{
    VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_EXECUTE, PAGE_EXECUTE_READ,
    PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY,
};

pub static G_DEVICE: AtomicPtr<IDirect3DDevice9> = AtomicPtr::new(std::ptr::null_mut());

#[inline]
pub fn active_device() -> *mut IDirect3DDevice9 {
    G_DEVICE.load(Ordering::Acquire)
}

type ViewSetupRenderFn = unsafe extern "fastcall" fn(*mut c_void, *mut c_void);
type MainWorldRenderFn = unsafe extern "thiscall" fn(*mut c_void, i32) -> i32;
type SetViewMatrixFn = unsafe extern "thiscall" fn(*mut c_void, *const D3DMATRIX);

type DrawPrimitiveFn =
    unsafe extern "system" fn(*mut IDirect3DDevice9, D3DPRIMITIVETYPE, UINT, UINT) -> HRESULT;
type DrawIndexedPrimitiveFn = unsafe extern "system" fn(
    *mut IDirect3DDevice9,
    D3DPRIMITIVETYPE,
    INT,
    UINT,
    UINT,
    UINT,
    UINT,
) -> HRESULT;
type DrawPrimitiveUpFn = unsafe extern "system" fn(
    *mut IDirect3DDevice9,
    D3DPRIMITIVETYPE,
    UINT,
    *const c_void,
    UINT,
) -> HRESULT;
type DrawIndexedPrimitiveUpFn = unsafe extern "system" fn(
    *mut IDirect3DDevice9,
    D3DPRIMITIVETYPE,
    UINT,
    UINT,
    UINT,
    *const c_void,
    D3DFORMAT,
    *const c_void,
    UINT,
) -> HRESULT;
type ResetFn =
    unsafe extern "system" fn(*mut IDirect3DDevice9, *mut D3DPRESENT_PARAMETERS) -> HRESULT;

static ORIG_VIEW_SETUP_RENDER: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_MAIN_WORLD_RENDER: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_SET_VIEW_MATRIX: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

static ORIG_DRAW_PRIM: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_DRAW_INDEXED: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_DRAW_PRIM_UP: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_DRAW_INDEXED_UP: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_RESET: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

static HOOKS_INSTALLED: AtomicBool = AtomicBool::new(false);
static HOOKED_DEVICE_VTABLE: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static IN_VIEW_SETUP: AtomicBool = AtomicBool::new(false);
static PUBLISHED_VIS_FRAME: AtomicU32 = AtomicU32::new(u32::MAX);

// Lock-free hot-path mirror values & counters to avoid per-draw SrwLock contention.
static MAIN_TARGET_WIDTH: AtomicU32 = AtomicU32::new(0);
static MAIN_TARGET_HEIGHT: AtomicU32 = AtomicU32::new(0);
static FRAME_COUNT: AtomicU32 = AtomicU32::new(0);
static REMIX_READY: AtomicBool = AtomicBool::new(false);
static HAS_SHADER_CAMERA: AtomicBool = AtomicBool::new(false);
static DIRECT_CAMERA_DRAWS: AtomicU64 = AtomicU64::new(0);
static DIRECT_CAMERA_MISSES: AtomicU64 = AtomicU64::new(0);
static SHADER_CAMERAS: AtomicU64 = AtomicU64::new(0);
static ENGINE_MATCHES: AtomicU64 = AtomicU64::new(0);
static CAMERA_FAILURES: AtomicU64 = AtomicU64::new(0);
static CACHED_CAMERAS: AtomicU64 = AtomicU64::new(0);
static DRAW_DEPTH_CAMERAS: AtomicU64 = AtomicU64::new(0);
static UP_DRAWS: AtomicU64 = AtomicU64::new(0);
static UP_WORLD_DRAWS: AtomicU64 = AtomicU64::new(0);
static DIRECT_CACHE_FRAME: AtomicU32 = AtomicU32::new(u32::MAX);
static WORLD_DRAWS_THIS_FRAME: AtomicU64 = AtomicU64::new(0);
static NON_WORLD_FRAME_STREAK: AtomicU32 = AtomicU32::new(0);
static WAS_VANILLA_PASSTHROUGH: AtomicBool = AtomicBool::new(false);

// V59: Zero-bridge-call shadow tracking for RT0 & DepthStencilSurface (eliminates ~5,500-6,000
// `Device9Ex_GetRenderTarget` IPC calls/frame in `is_world_draw` and `match_native_shadow_draw`).
static SHADOW_RT0_VALID: AtomicBool = AtomicBool::new(false);
static SHADOW_RT0_PTR: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static SHADOW_RT0_WIDTH: AtomicU32 = AtomicU32::new(0);
static SHADOW_RT0_HEIGHT: AtomicU32 = AtomicU32::new(0);
static SHADOW_RT0_FORMAT: AtomicU32 = AtomicU32::new(0);
static SHADOW_RT0_USAGE: AtomicU32 = AtomicU32::new(0);
static SHADOW_DS_VALID: AtomicBool = AtomicBool::new(false);
static SHADOW_DS_PTR: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[inline]
pub fn invalidate_shadow_render_targets() {
    SHADOW_RT0_VALID.store(false, Ordering::Release);
    SHADOW_RT0_PTR.store(0, Ordering::Relaxed);
    SHADOW_DS_VALID.store(false, Ordering::Release);
    SHADOW_DS_PTR.store(0, Ordering::Relaxed);
}

#[inline]
pub unsafe fn get_shadow_rt0_desc(dev: *mut IDirect3DDevice9) -> Option<D3DSURFACE_DESC> {
    if SHADOW_RT0_VALID.load(Ordering::Acquire) {
        let mut d = D3DSURFACE_DESC::default();
        d.width = SHADOW_RT0_WIDTH.load(Ordering::Relaxed);
        d.height = SHADOW_RT0_HEIGHT.load(Ordering::Relaxed);
        d.format = SHADOW_RT0_FORMAT.load(Ordering::Relaxed);
        d.usage = SHADOW_RT0_USAGE.load(Ordering::Relaxed);
        return Some(d);
    }
    let mut target: *mut IDirect3DSurface9 = std::ptr::null_mut();
    if failed(dev_get_render_target(dev, 0, &mut target)) || target.is_null() {
        return None;
    }
    let mut d = D3DSURFACE_DESC::default();
    let hr = surf_get_desc(target, &mut d);
    let ptr_addr = target as usize;
    com_release(target);
    if failed(hr) {
        return None;
    }
    SHADOW_RT0_PTR.store(ptr_addr, Ordering::Relaxed);
    SHADOW_RT0_WIDTH.store(d.width, Ordering::Relaxed);
    SHADOW_RT0_HEIGHT.store(d.height, Ordering::Relaxed);
    SHADOW_RT0_FORMAT.store(d.format, Ordering::Relaxed);
    SHADOW_RT0_USAGE.store(d.usage, Ordering::Relaxed);
    SHADOW_RT0_VALID.store(true, Ordering::Release);
    Some(d)
}

#[derive(Clone, Copy)]
struct PretransformedDeclEntry {
    decl: *mut IDirect3DVertexDeclaration9,
    pretransformed: bool,
}

unsafe impl Send for PretransformedDeclEntry {}

impl PretransformedDeclEntry {
    const fn empty() -> Self {
        Self {
            decl: std::ptr::null_mut(),
            pretransformed: false,
        }
    }
}

struct PretransformedCache {
    entries: [PretransformedDeclEntry; 64],
    count: usize,
}

static PRETRANSFORMED_CACHE: SrwLock<PretransformedCache> = SrwLock::new(PretransformedCache {
    entries: [PretransformedDeclEntry::empty(); 64],
    count: 0,
});

unsafe fn clear_pretransformed_cache() {
    let mut cache = PRETRANSFORMED_CACHE.write();
    for i in 0..cache.count {
        com_release(cache.entries[i].decl);
        cache.entries[i] = PretransformedDeclEntry::empty();
    }
    cache.count = 0;
}

struct HookState {
    remix_ready: bool,
    mat_view: D3DMATRIX,
    mat_proj: D3DMATRIX,
    mat_world: D3DMATRIX,
    raw_engine_view: D3DMATRIX,
    mat_ortho_ui: D3DMATRIX,
    cam_fov_x: f32,
    cam_aspect: f32,
    cam_near: f32,
    cam_far: f32,
    has_engine_camera: bool,
    real_camera_dumped: bool,
    main_target_width: UINT,
    main_target_height: UINT,
    frame_count: UINT,
    engine_frame: UINT,
    shader_frame: UINT,
    has_shader_camera: bool,
    engine_view_hits: u64,
    engine_setup_hits: u64,
    last_camera: RecoveredCamera,
    camera_samples: u32,
    device_hooks: Vec<usize>,
}

impl HookState {
    const fn new() -> Self {
        let zero = D3DMATRIX { m: [[0.0; 4]; 4] };
        Self {
            remix_ready: false,
            mat_view: zero,
            mat_proj: zero,
            mat_world: zero,
            raw_engine_view: zero,
            mat_ortho_ui: zero,
            cam_fov_x: 0.0,
            cam_aspect: 0.0,
            cam_near: 0.0,
            cam_far: 0.0,
            has_engine_camera: false,
            real_camera_dumped: false,
            main_target_width: 0,
            main_target_height: 0,
            frame_count: 0,
            engine_frame: 0,
            shader_frame: 0,
            has_shader_camera: false,
            engine_view_hits: 0,
            engine_setup_hits: 0,
            last_camera: RecoveredCamera {
                view: zero,
                projection: zero,
                fov_y: 0.0,
                aspect: 0.0,
                near_z: 0.0,
                far_z: 0.0,
                reconstruction_error: 0.0,
            },
            camera_samples: 0,
            device_hooks: Vec::new(),
        }
    }
}

static STATE: SrwLock<HookState> = SrwLock::new(HookState::new());

thread_local! {
    static DRAW_DEPTH: Cell<u32> = const { Cell::new(0) };
    static CAMERA_RECOVERY_CACHE: RefCell<CameraRecoveryCache> = RefCell::new(CameraRecoveryCache::new());
    static VIEW_INVERSE: RefCell<ViewInverseCache> = RefCell::new(ViewInverseCache::default());
}

pub struct DrawDepthScope;
impl DrawDepthScope {
    pub fn enter() -> Self {
        DRAW_DEPTH.with(|c| c.set(c.get() + 1));
        Self
    }
}
impl Drop for DrawDepthScope {
    fn drop(&mut self) {
        DRAW_DEPTH.with(|c| c.set(c.get() - 1));
    }
}

pub fn enter_internal_draw() -> DrawDepthScope {
    DrawDepthScope::enter()
}

pub fn main_target_dimensions() -> (u32, u32) {
    (
        MAIN_TARGET_WIDTH.load(Ordering::Relaxed),
        MAIN_TARGET_HEIGHT.load(Ordering::Relaxed),
    )
}

macro_rules! define_depth_boundary {
    ($mod_name:ident, $slot:expr, ($($arg:ident : $ty:ty),*)) => {
        mod $mod_name {
            use super::*;
            type Method = unsafe extern "system" fn(*mut IDirect3DDevice9 $(, $ty)*) -> HRESULT;
            static NEXT: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

            unsafe extern "system" fn call(device: *mut IDirect3DDevice9 $(, $arg: $ty)*) -> HRESULT {
                let next: Method = std::mem::transmute(NEXT.load(Ordering::Acquire));
                if device != active_device() {
                    return next(device $(, $arg)*);
                }
                let _order = submission_order().lock();
                end_depth_batch();
                next(device $(, $arg)*)
            }

            pub unsafe fn install(table: *const *mut c_void, created: &mut Vec<*mut c_void>) -> bool {
                let target = *table.add($slot);
                let mut orig: *mut c_void = std::ptr::null_mut();
                let status = MH_CreateHook(target, call as *mut c_void, &mut orig);
                if status != MH_OK {
                    log_msg!("[V53-DEPTH] boundary slot {} unavailable ({})\n", $slot, status);
                    return false;
                }
                NEXT.store(orig, Ordering::Release);
                created.push(target);
                MH_EnableHook(target) == MH_OK
            }
        }
    };
}

define_depth_boundary!(boundary_end_scene, 42, ());

mod boundary_set_rt {
    use super::*;
    type Method =
        unsafe extern "system" fn(*mut IDirect3DDevice9, DWORD, *mut IDirect3DSurface9) -> HRESULT;
    static NEXT: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

    unsafe extern "system" fn call(
        device: *mut IDirect3DDevice9,
        idx: DWORD,
        surf: *mut IDirect3DSurface9,
    ) -> HRESULT {
        let next: Method = std::mem::transmute(NEXT.load(Ordering::Acquire));
        if device != active_device() {
            return next(device, idx, surf);
        }
        let _order = submission_order().lock();
        end_depth_batch();
        let hr = next(device, idx, surf);
        if succeeded(hr) && idx == 0 {
            if surf.is_null() {
                SHADOW_RT0_VALID.store(false, Ordering::Release);
                SHADOW_RT0_PTR.store(0, Ordering::Relaxed);
            } else {
                let addr = surf as usize;
                if !SHADOW_RT0_VALID.load(Ordering::Relaxed)
                    || SHADOW_RT0_PTR.load(Ordering::Relaxed) != addr
                {
                    let mut d = D3DSURFACE_DESC::default();
                    if succeeded(surf_get_desc(surf, &mut d)) {
                        SHADOW_RT0_PTR.store(addr, Ordering::Relaxed);
                        SHADOW_RT0_WIDTH.store(d.width, Ordering::Relaxed);
                        SHADOW_RT0_HEIGHT.store(d.height, Ordering::Relaxed);
                        SHADOW_RT0_FORMAT.store(d.format, Ordering::Relaxed);
                        SHADOW_RT0_USAGE.store(d.usage, Ordering::Relaxed);
                        SHADOW_RT0_VALID.store(true, Ordering::Release);
                    } else {
                        SHADOW_RT0_VALID.store(false, Ordering::Release);
                    }
                }
            }
        }
        hr
    }

    pub unsafe fn install(table: *const *mut c_void, created: &mut Vec<*mut c_void>) -> bool {
        let target = *table.add(37);
        let mut orig: *mut c_void = std::ptr::null_mut();
        let status = MH_CreateHook(target, call as *mut c_void, &mut orig);
        if status != MH_OK {
            log_msg!("[V53-DEPTH] boundary slot 37 unavailable ({})\n", status);
            return false;
        }
        NEXT.store(orig, Ordering::Release);
        created.push(target);
        MH_EnableHook(target) == MH_OK
    }
}

mod boundary_set_ds {
    use super::*;
    type Method =
        unsafe extern "system" fn(*mut IDirect3DDevice9, *mut IDirect3DSurface9) -> HRESULT;
    static NEXT: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

    unsafe extern "system" fn call(
        device: *mut IDirect3DDevice9,
        surf: *mut IDirect3DSurface9,
    ) -> HRESULT {
        let next: Method = std::mem::transmute(NEXT.load(Ordering::Acquire));
        if device != active_device() {
            return next(device, surf);
        }
        let hr = next(device, surf);
        if succeeded(hr) {
            SHADOW_DS_PTR.store(surf as usize, Ordering::Relaxed);
            SHADOW_DS_VALID.store(true, Ordering::Release);
        }
        hr
    }

    pub unsafe fn install(table: *const *mut c_void, created: &mut Vec<*mut c_void>) -> bool {
        let target = *table.add(39);
        let mut orig: *mut c_void = std::ptr::null_mut();
        let status = MH_CreateHook(target, call as *mut c_void, &mut orig);
        if status != MH_OK {
            log_msg!("[V59-RT-SHADOW] slot 39 unavailable ({})\n", status);
            return false;
        }
        NEXT.store(orig, Ordering::Release);
        created.push(target);
        MH_EnableHook(target) == MH_OK
    }
}
define_depth_boundary!(boundary_clear, 43, (count: DWORD, rects: *const D3DRECT, flags: DWORD, color: D3DCOLOR, z: f32, stencil: DWORD));
define_depth_boundary!(boundary_stretch_rect, 34, (src: *mut IDirect3DSurface9, src_r: *const RECT, dst: *mut IDirect3DSurface9, dst_r: *const RECT, filter: D3DTEXTUREFILTERTYPE));
define_depth_boundary!(boundary_color_fill, 35, (surf: *mut IDirect3DSurface9, rect: *const RECT, color: D3DCOLOR));
define_depth_boundary!(boundary_process_vertices, 85, (src_start: UINT, dst_idx: UINT, vcount: UINT, dst_vb: *mut IDirect3DVertexBuffer9, decl: *mut IDirect3DVertexDeclaration9, flags: DWORD));
define_depth_boundary!(boundary_rect_patch, 115, (handle: UINT, segs: *const f32, info: *const c_void));
define_depth_boundary!(boundary_tri_patch, 116, (handle: UINT, segs: *const f32, info: *const c_void));

unsafe fn install_depth_boundaries(dev: *mut IDirect3DDevice9) -> bool {
    let mut parameters = D3DDEVICE_CREATION_PARAMETERS::default();
    if failed(dev_get_creation_parameters(dev, &mut parameters)) {
        return false;
    }
    log_msg!("[V53-DEPTH] deviceFlags={:08X}\n", parameters.behavior_flags);
    let table = com_vtable(dev.cast());
    let mut created = Vec::new();
    let ok = boundary_end_scene::install(table, &mut created)
        && boundary_set_rt::install(table, &mut created)
        && boundary_clear::install(table, &mut created)
        && boundary_stretch_rect::install(table, &mut created)
        && boundary_color_fill::install(table, &mut created)
        && boundary_process_vertices::install(table, &mut created)
        && boundary_rect_patch::install(table, &mut created)
        && (*table.add(115) == *table.add(116) || boundary_tri_patch::install(table, &mut created));
    if ok {
        let _ = boundary_set_ds::install(table, &mut created);
    }
    if !ok {
        for target in created {
            MH_DisableHook(target);
            MH_RemoveHook(target);
        }
    }
    ok
}

// Engine stable-camera hooks

unsafe extern "thiscall" fn hooked_main_world_render(p_this: *mut c_void, param_2: i32) -> i32 {
    let orig = ORIG_MAIN_WORLD_RENDER.load(Ordering::Acquire);
    if !orig.is_null() {
        let _timer = RenderFrameRegion::new(FrameRegion::EngineWorld);
        let f: MainWorldRenderFn = std::mem::transmute(orig);
        return f(p_this, param_2);
    }
    0
}

unsafe extern "thiscall" fn hooked_set_view_matrix(
    p_this: *mut c_void,
    p_matrix: *const D3DMATRIX,
) {
    if IN_VIEW_SETUP.load(Ordering::Relaxed) && !p_matrix.is_null() {
        let mat = *p_matrix;
        if matrix::is_matrix_safe(&mat) {
            let det = matrix::determinant(&mat);
            if det.abs() > 0.0001 {
                let mut st = STATE.write();
                st.raw_engine_view = mat;
                st.has_engine_camera = true;
                st.engine_frame = st.frame_count;
                st.engine_view_hits += 1;
            }
        }
    }
    let orig = ORIG_SET_VIEW_MATRIX.load(Ordering::Acquire);
    if !orig.is_null() {
        let f: SetViewMatrixFn = std::mem::transmute(orig);
        f(p_this, p_matrix);
    }
}

unsafe extern "fastcall" fn hooked_view_setup_render(p_this: *mut c_void, edx: *mut c_void) {
    STATE.write().engine_setup_hits += 1;
    IN_VIEW_SETUP.store(true, Ordering::Relaxed);

    let orig = ORIG_VIEW_SETUP_RENDER.load(Ordering::Acquire);
    if !orig.is_null() {
        let f: ViewSetupRenderFn = std::mem::transmute(orig);
        f(p_this, edx);
    }

    IN_VIEW_SETUP.store(false, Ordering::Relaxed);

    if !p_this.is_null() {
        let params = seh_try(|| -> Option<(f32, f32, f32, f32)> {
            let p_camera = *((p_this as *const u8).add(0x18) as *const usize);
            if p_camera == 0 {
                return None;
            }
            let cam = p_camera as *const u8;
            let proj_mode = *(cam.add(0x10) as *const i8);
            let fov_h = *(cam.add(0x14) as *const f32);
            let aspect = *(cam.add(0x1C) as *const f32);
            let near_plane = *(cam.add(0x20) as *const f32);
            let far_plane = *(cam.add(0x24) as *const f32);
            if proj_mode == 0
                && fov_h > 0.01
                && aspect >= 1.3
                && is_horizontal_fov_valid(fov_h, aspect, near_plane, far_plane)
            {
                Some((fov_h, aspect, near_plane, far_plane))
            } else {
                None
            }
        })
        .ok()
        .flatten();

        if let Some((fov_h, aspect, near_plane, far_plane)) = params {
            let mut st = STATE.write();
            st.cam_fov_x = fov_h;
            st.cam_aspect = aspect;
            st.cam_near = near_plane;
            st.cam_far = far_plane;
            if !st.real_camera_dumped && st.has_engine_camera {
                let fov_v = 2.0 * ((fov_h * 0.5).tan() / aspect).atan();
                log_msg!(
                    "[REAL-CAM] Camera: HorizFOV={:.2} deg, VertFOV={:.2} deg, Aspect={:.3}, Near={:.2}, Far={:.1}\n",
                    fov_h * (180.0 / 3.14159265f32),
                    fov_v * (180.0 / 3.14159265f32),
                    aspect,
                    near_plane,
                    far_plane
                );
                st.real_camera_dumped = true;
            }
        }
    }
}

pub fn install_engine_camera_hook(h_engine: HMODULE) -> bool {
    if h_engine.is_null() {
        return false;
    }
    if resolve_engine_identity(h_engine).main_view.is_some() {
        let installed = install_main_renderer_camera(h_engine);
        log_msg!(
            "[V51-MAIN-VIEW] engine main-view hook installed={}\n",
            installed as i32
        );
        return installed;
    }
    if !is_verified_engine(h_engine) {
        return false;
    }
    let hooks: [(usize, *mut c_void, &AtomicPtr<c_void>); 3] = [
        (
            0x73A490,
            hooked_view_setup_render as *mut c_void,
            &ORIG_VIEW_SETUP_RENDER,
        ),
        (
            0x768670,
            hooked_main_world_render as *mut c_void,
            &ORIG_MAIN_WORLD_RENDER,
        ),
        (
            0x615390,
            hooked_set_view_matrix as *mut c_void,
            &ORIG_SET_VIEW_MATRIX,
        ),
    ];
    let mut created = Vec::with_capacity(3);
    let mut ok = true;
    unsafe {
        for &(rva, detour, slot) in &hooks {
            let address = (h_engine as *const u8).add(rva) as *mut c_void;
            let mut memory: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            let exec_mask =
                PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY;
            let mut orig: *mut c_void = std::ptr::null_mut();
            if VirtualQuery(
                address,
                &mut memory,
                std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
            ) == 0
                || memory.State != MEM_COMMIT
                || (memory.Protect & exec_mask) == 0
                || MH_CreateHook(address, detour, &mut orig) != MH_OK
            {
                ok = false;
                break;
            }
            slot.store(orig, Ordering::Release);
            created.push(address);
        }
        if ok {
            for &addr in &created {
                if MH_EnableHook(addr) != MH_OK {
                    ok = false;
                    break;
                }
            }
        }
        if !ok {
            for &addr in &created {
                MH_DisableHook(addr);
                MH_RemoveHook(addr);
            }
        }
    }
    log_msg!(
        "[V24-ENGINE] Fixed camera hooks enabled={}; shader camera remains available\n",
        ok as i32
    );
    ok
}

unsafe fn refresh_target(dev: *mut IDirect3DDevice9) {
    invalidate_shadow_render_targets();
    let mut surface: *mut IDirect3DSurface9 = std::ptr::null_mut();
    let mut width = 0u32;
    let mut height = 0u32;
    if succeeded(dev_get_back_buffer(
        dev,
        0,
        0,
        D3DBACKBUFFER_TYPE_MONO,
        &mut surface,
    )) && !surface.is_null()
    {
        let mut desc = D3DSURFACE_DESC::default();
        if succeeded(surf_get_desc(surface, &mut desc)) {
            width = desc.width;
            height = desc.height;
        }
        com_release(surface);
    }
    let mut st = STATE.write();
    if width != 0 && height != 0 {
        st.main_target_width = width;
        st.main_target_height = height;
        MAIN_TARGET_WIDTH.store(width, Ordering::Relaxed);
        MAIN_TARGET_HEIGHT.store(height, Ordering::Relaxed);
    }
    let w = if st.main_target_width != 0 {
        st.main_target_width as f32
    } else {
        2560.0
    };
    let h = if st.main_target_height != 0 {
        st.main_target_height as f32
    } else {
        1440.0
    };
    st.mat_ortho_ui = matrix::ortho_lh(w, h, 0.0, 1.0);
}

fn camera_ready() -> bool {
    if HAS_SHADER_CAMERA.load(Ordering::Relaxed) {
        return true;
    }
    let st = STATE.read();
    st.has_shader_camera
        || (st.has_engine_camera
            && is_horizontal_fov_valid(st.cam_fov_x, st.cam_aspect, st.cam_near, st.cam_far))
}

unsafe fn pretransformed(dev: *mut IDirect3DDevice9) -> bool {
    let mut declaration: *mut IDirect3DVertexDeclaration9 = std::ptr::null_mut();
    if failed(dev_get_vertex_declaration(dev, &mut declaration)) || declaration.is_null() {
        return false;
    }
    {
        let cache = PRETRANSFORMED_CACHE.read();
        for i in 0..cache.count {
            if cache.entries[i].decl == declaration {
                let hit = cache.entries[i].pretransformed;
                com_release(declaration);
                return hit;
            }
        }
    }
    let mut result = false;
    let mut elements = [D3DVERTEXELEMENT9::default(); MAXD3DDECLLENGTH + 1];
    let mut count = elements.len() as UINT;
    if succeeded(vdecl_get_declaration(
        declaration,
        elements.as_mut_ptr(),
        &mut count,
    )) {
        for el in elements.iter().take(count as usize) {
            if el.usage == D3DDECLUSAGE_POSITIONT {
                result = true;
                break;
            }
        }
        let mut cache = PRETRANSFORMED_CACHE.write();
        let exists = cache.entries[..cache.count]
            .iter()
            .any(|e| e.decl == declaration);
        if !exists && cache.count < cache.entries.len() {
            com_add_ref(declaration);
            let idx = cache.count;
            cache.entries[idx] = PretransformedDeclEntry {
                decl: declaration,
                pretransformed: result,
            };
            cache.count += 1;
        }
    }
    com_release(declaration);
    result
}

struct DrawDestination {
    format: D3DFORMAT,
    shadow_ps: u64,
    shadow_vs: u64,
    masked_depth_target: bool,
}

impl Default for DrawDestination {
    fn default() -> Self {
        Self {
            format: D3DFMT_UNKNOWN,
            shadow_ps: 0,
            shadow_vs: 0,
            masked_depth_target: false,
        }
    }
}

unsafe fn is_world_draw(
    dev: *mut IDirect3DDevice9,
    prim_type: D3DPRIMITIVETYPE,
    count: UINT,
    dst: &mut DrawDestination,
    check_shadow: bool,
) -> bool {
    if count == 0
        || (prim_type != D3DPT_TRIANGLELIST
            && prim_type != D3DPT_TRIANGLESTRIP
            && prim_type != D3DPT_TRIANGLEFAN)
    {
        return false;
    }
    let optimize = render_optimizations_enabled();
    if !optimize && pretransformed(dev) {
        return false;
    }
    let mut viewport = D3DVIEWPORT9::default();
    if failed(dev_get_viewport(dev, &mut viewport)) {
        return false;
    }
    let main_w = MAIN_TARGET_WIDTH.load(Ordering::Relaxed);
    let main_h = MAIN_TARGET_HEIGHT.load(Ordering::Relaxed);
    if viewport.x != 0 || viewport.y != 0 || viewport.width != main_w || viewport.height != main_h {
        if check_shadow
            && optimize
            && crate::shaders::shader_fixes::is_captured_shadow_viewport(&viewport)
        {
            match_native_shadow_draw(dev, &mut dst.shadow_ps, &mut dst.shadow_vs);
        }
        return false;
    }
    let Some(d) = get_shadow_rt0_desc(dev) else {
        return false;
    };
    if d.width != main_w || d.height != main_h {
        return false;
    }
    let (mut z, mut color) = (0u32, 0u32);
    if failed(dev_get_render_state(dev, D3DRS_ZENABLE, &mut z)) {
        return false;
    }
    if z == D3DZB_FALSE && !is_current_depth_disabled_world_effect(dev) {
        return false;
    }
    if failed(dev_get_render_state(dev, D3DRS_COLORWRITEENABLE, &mut color)) {
        return false;
    }
    if (color & 7) != 7 {
        dst.masked_depth_target = check_shadow
            && optimize
            && color == 0
            && z == D3DZB_TRUE
            && d.format == D3DFMT_A16B16G16R16F
            && (d.usage & D3DUSAGE_RENDERTARGET) != 0;
        return false;
    }
    if optimize && pretransformed(dev) {
        return false;
    }
    dst.format = d.format;
    true
}

struct CameraDrawScope {
    current_vs: ComRef<IDirect3DVertexShader9>,
    transforms: CameraTransformScope<*mut IDirect3DDevice9>,
    world_applied: bool,
    non_scene_camera: bool,
    world_pos: Option<[f32; 3]>,
    world_matrix: Option<D3DMATRIX>,
}

impl CameraDrawScope {
    unsafe fn new(dev: *mut IDirect3DDevice9, candidate: bool) -> Self {
        let mut current_vs: ComRef<IDirect3DVertexShader9> = ComRef::null();
        let mut transforms = CameraTransformScope::new(dev);
        let mut have_camera = false;
        let mut non_scene_camera = false;
        let mut matrices = ShaderMatrices::default();
        let mut camera = RecoveredCamera::default();
        let frame_now = FRAME_COUNT.load(Ordering::Relaxed);

        if candidate {
            matrices = read_current_shader_matrices(dev, current_vs.out_ptr());
            let scene_pass =
                matrices.hash != 0x7213_F080_B725_08C8 && matrices.hash != 0x7800_59C2_ECAF_5BBE;
            let engine_camera = if scene_pass && matrices.has_world && matrices.has_wvp {
                current_main_renderer_camera()
            } else {
                None
            };
            let mut engine_error = -1.0f32;
            let direct = engine_camera.as_ref().is_some_and(|ec| {
                matches_main_renderer_camera(&matrices.world, &matrices.wvp, ec, Some(&mut engine_error))
            });
            non_scene_camera = !scene_pass || (engine_camera.is_some() && !direct);
            if engine_camera.is_some() && !direct {
                DIRECT_CAMERA_MISSES.fetch_add(1, Ordering::Relaxed);
            }
            let recovered = if direct {
                true
            } else if matrices.has_world && matrices.has_wvp {
                if render_optimizations_enabled() {
                    CAMERA_RECOVERY_CACHE.with(|c| {
                        c.borrow_mut()
                            .recover(&matrices.world, &matrices.wvp, &mut camera)
                    })
                } else {
                    recover_camera(&matrices.world, &matrices.wvp, &mut camera)
                }
            } else {
                false
            };

            if recovered {
                have_camera = true;
                if direct {
                    camera = engine_camera.unwrap();
                    DIRECT_CAMERA_DRAWS.fetch_add(1, Ordering::Relaxed);
                    ENGINE_MATCHES.fetch_add(1, Ordering::Relaxed);
                } else {
                    SHADER_CAMERAS.fetch_add(1, Ordering::Relaxed);
                }
                let need_state_update = !direct
                    || DIRECT_CACHE_FRAME.load(Ordering::Relaxed) != frame_now
                    || !HAS_SHADER_CAMERA.load(Ordering::Relaxed)
                    || PUBLISHED_VIS_FRAME.load(Ordering::Relaxed) != frame_now;
                let mut publish_eye: Option<[f32; 3]> = None;
                if need_state_update {
                    let mut st = STATE.write();
                    let matched = !direct
                        && st.has_engine_camera
                        && st.engine_frame == st.frame_count
                        && camera_matches_wvp(
                            &matrices.world,
                            &st.raw_engine_view,
                            &camera.projection,
                            &matrices.wvp,
                            Some(&mut engine_error),
                        );
                    if matched {
                        camera.view = st.raw_engine_view;
                        ENGINE_MATCHES.fetch_add(1, Ordering::Relaxed);
                    }
                    if scene_pass {
                        st.last_camera = camera;
                        st.shader_frame = st.frame_count;
                        st.has_shader_camera = true;
                        HAS_SHADER_CAMERA.store(true, Ordering::Relaxed);
                        if direct {
                            DIRECT_CACHE_FRAME.store(frame_now, Ordering::Relaxed);
                        }
                        if PUBLISHED_VIS_FRAME.load(Ordering::Relaxed) != st.frame_count {
                            if let Some(inv) = matrix::inverse(&camera.view) {
                                publish_eye = Some([inv.m[3][0], inv.m[3][1], inv.m[3][2]]);
                            }
                        }
                    }
                    if st.camera_samples < 6 {
                        st.camera_samples += 1;
                        log_msg!(
                            "[V24-CAMERA] vs={:016X} fovY={:.5} aspect={:.6} near={:.6} farEstimate={:.2} residual={:.8} engineViewMatch={} engineResidual={:.8} hookFovX={:.4} hookNear={:.4} hookFar={:.2}\n",
                            matrices.hash,
                            camera.fov_y * 57.2957795f32,
                            camera.aspect,
                            camera.near_z,
                            camera.far_z,
                            if direct { engine_error } else { camera.reconstruction_error },
                            (matched || direct) as i32,
                            engine_error,
                            if direct {
                                2.0 * (1.0 / camera.projection.m[0][0]).atan() * 57.2957795f32
                            } else {
                                st.cam_fov_x * 57.2957795f32
                            },
                            if direct { camera.near_z } else { st.cam_near },
                            if direct { camera.far_z } else { st.cam_far }
                        );
                        if let Some(ec) = engine_camera {
                            if !direct {
                                log_msg!(
                                    "[V51-COMPARE] VS view row0={:.4} {:.4} {:.4} t={:.4} {:.4} {:.4} lens={:.4} {:.4}; engine row0={:.4} {:.4} {:.4} t={:.4} {:.4} {:.4} lens={:.4} {:.4}\n",
                                    camera.view.m[0][0], camera.view.m[0][1], camera.view.m[0][2],
                                    camera.view.m[3][0], camera.view.m[3][1], camera.view.m[3][2],
                                    camera.projection.m[0][0], camera.projection.m[1][1],
                                    ec.view.m[0][0], ec.view.m[0][1], ec.view.m[0][2],
                                    ec.view.m[3][0], ec.view.m[3][1], ec.view.m[3][2],
                                    ec.projection.m[0][0], ec.projection.m[1][1]
                                );
                            }
                        }
                    }
                }
                if let Some(eye) = publish_eye {
                    if publish_engine_visibility_eye(&eye) {
                        PUBLISHED_VIS_FRAME.store(frame_now, Ordering::Relaxed);
                    }
                }
            } else {
                let fallback_cam = {
                    let st = STATE.read();
                    if st.has_shader_camera
                        && st.shader_frame == st.frame_count
                        && (matrices.has_world || matrices.has_wvp)
                    {
                        Some(st.last_camera)
                    } else {
                        None
                    }
                };
                if let Some(last_cam) = fallback_cam {
                    camera = last_cam;
                    let mut world_valid = if matrices.has_world {
                        !matrices.has_wvp
                            || camera_matches_wvp(
                                &matrices.world,
                                &camera.view,
                                &camera.projection,
                                &matrices.wvp,
                                None,
                            )
                    } else if render_optimizations_enabled() {
                        VIEW_INVERSE.with(|vi| {
                            recover_world_for_camera(
                                &matrices.wvp,
                                &camera,
                                &mut matrices.world,
                                Some(&mut *vi.borrow_mut()),
                            )
                        })
                    } else {
                        recover_world_for_camera(&matrices.wvp, &camera, &mut matrices.world, None)
                    };
                    if !matrices.has_world
                        && !world_valid
                        && matrices.hash == 0x29D7_237D_7CB0_7992
                        && recover_world_with_draw_depth(
                            &matrices.wvp,
                            &last_cam,
                            &mut camera,
                            &mut matrices.world,
                        )
                    {
                        world_valid = true;
                        DRAW_DEPTH_CAMERAS.fetch_add(1, Ordering::Relaxed);
                    }
                    if world_valid {
                        have_camera = true;
                        CACHED_CAMERAS.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
            if !have_camera {
                CAMERA_FAILURES.fetch_add(1, Ordering::Relaxed);
            }
        }

        if !have_camera && !camera_ready() {
            return Self {
                current_vs,
                transforms,
                world_applied: false,
                non_scene_camera,
                world_pos: None,
                world_matrix: None,
            };
        }
        if !transforms.save() {
            return Self {
                current_vs,
                transforms,
                world_applied: false,
                non_scene_camera,
                world_pos: None,
                world_matrix: None,
            };
        }
        let skip_identical = render_optimizations_enabled();
        if !have_camera {
            let id = matrix::identity();
            let ortho = STATE.read().mat_ortho_ui;
            transforms.apply(&id, &ortho, &id, skip_identical);
            return Self {
                current_vs,
                transforms,
                world_applied: false,
                non_scene_camera,
                world_pos: None,
                world_matrix: None,
            };
        }
        let camera_valid = matrix::is_matrix_safe(&camera.view)
            && matrix::is_matrix_safe(&camera.projection)
            && camera.projection.m[0][0].abs() > 1.0e-4
            && camera.projection.m[1][1].abs() > 1.0e-4
            && matrix::is_matrix_safe(&matrices.world);
        if !camera_valid {
            transforms.restore();
            return Self {
                current_vs,
                transforms,
                world_applied: false,
                non_scene_camera,
                world_pos: None,
                world_matrix: None,
            };
        }
        let world_pos = world_pos_if_placed(&matrices.world.m);
        let world_applied =
            transforms.apply(&camera.view, &camera.projection, &matrices.world, skip_identical);
        if !world_applied {
            transforms.restore();
        } else {
            WORLD_DRAWS_THIS_FRAME.fetch_add(1, Ordering::Relaxed);
            set_world_camera_active(true);
            observe_world_fog_once(dev, frame_now);
            if !REMIX_READY.load(Ordering::Relaxed) {
                REMIX_READY.store(true, Ordering::Relaxed);
                STATE.write().remix_ready = true;
            }
        }
        Self {
            current_vs,
            transforms,
            world_applied,
            non_scene_camera,
            world_pos,
            world_matrix: if world_applied {
                Some(matrices.world)
            } else {
                None
            },
        }
    }
}

unsafe extern "system" fn hooked_draw_indexed_primitive(
    dev: *mut IDirect3DDevice9,
    prim_type: D3DPRIMITIVETYPE,
    base: INT,
    min: UINT,
    vertices: UINT,
    start: UINT,
    count: UINT,
) -> HRESULT {
    let orig: DrawIndexedPrimitiveFn = std::mem::transmute(ORIG_DRAW_INDEXED.load(Ordering::Acquire));
    if dev != active_device() {
        return orig(dev, prim_type, base, min, vertices, start, count);
    }
    if is_vanilla_passthrough_active() {
        return orig(dev, prim_type, base, min, vertices, start, count);
    }
    let _order = submission_order().lock();
    if DRAW_DEPTH.with(|c| c.get() != 0) || is_particle_query_replay() {
        end_depth_batch();
        return orig(dev, prim_type, base, min, vertices, start, count);
    }
    let _depth = DrawDepthScope::enter();
    let mut performance = RenderDrawSample::new(count);
    let mut dst = DrawDestination::default();
    let world = is_world_draw(dev, prim_type, count, &mut dst, true);
    performance.classified(dev, world);
    if dst.shadow_ps != 0 {
        end_depth_batch();
        performance.tag(dst.shadow_ps, dst.shadow_vs);
        if can_skip_native_shadow_draw() {
            record_native_pass_skipped();
            performance.mark(DrawPhase::Submit);
            return S_OK;
        }
        let hr = orig(dev, prim_type, base, min, vertices, start, count);
        record_submitted_draw(count);
        performance.mark(DrawPhase::Submit);
        return hr;
    }
    let mut depth_color = DepthColorDraw::new();
    let info = DrawCallInfo::buffered(prim_type, true, base, min, vertices, start, count);
    if dst.masked_depth_target || dst.format == D3DFMT_A16B16G16R16F {
        match depth_color.begin(dev, &info, world) {
            DepthDecision::Skip => {
                performance.tag(depth_color.ps, depth_color.vs);
                performance.camera_prepared(0);
                performance.mark(DrawPhase::Submit);
                return S_OK;
            }
            DepthDecision::Submit => {
                performance.tag(depth_color.ps, depth_color.vs);
                performance.camera_prepared(0);
                let hr = orig(dev, prim_type, base, min, vertices, start, count);
                record_submitted_draw(count);
                performance.mark(DrawPhase::Submit);
                depth_color.trace(dev, world);
                if failed(hr) {
                    end_depth_batch();
                }
                return hr;
            }
            DepthDecision::None => {}
        }
    }
    end_depth_batch();
    let camera = CameraDrawScope::new(dev, world);
    performance.camera_prepared(camera.transforms.avoided_writes);
    let mut result = E_FAIL;
    let submitted = Cell::new(false);
    let caught = catch_unwind(AssertUnwindSafe(|| {
        let mut material = MaterialDrawScope::new(
            dev,
            camera.world_applied,
            camera.non_scene_camera,
            &info,
            dst.format,
            camera.current_vs.as_ptr(),
            camera.world_pos,
        );
        performance.tag(material.original_ps(), material.original_vs());
        performance.mark(DrawPhase::Material);
        submitted.set(true);
        if material.should_skip_draw() {
            result = S_OK;
            performance.mark(DrawPhase::Submit);
            return;
        }
        if camera.world_applied && !camera.non_scene_camera {
            if let Some(ref world_m) = camera.world_matrix {
                crate::street_lamps::observe_world_draw(
                    dev,
                    world_m,
                    vertices,
                    count,
                    material.albedo_texture(),
                );
            }
        }
        let (vr_guard, plan) = VertexRangeGuard::prepare_indexed(
            dev,
            camera.world_applied,
            material.original_ps(),
            material.original_vs(),
            prim_type,
            base,
            min,
            vertices,
            start,
            count,
        );
        if plan.skip {
            drop(vr_guard);
            result = S_OK;
            performance.mark(DrawPhase::Submit);
            return;
        }
        let vr_overrode = vr_guard.has_temporary_override();
        let plan_changed = plan.prim_type != prim_type
            || plan.base_vertex != base
            || plan.min_vertex != min
            || plan.num_vertices != vertices
            || plan.start_index != start
            || plan.prim_count != count;
        // Evaluate & apply StaticFfpBypass AFTER VertexRangeGuard finalized `plan`, so strict
        // `offset + elem_size <= stride`, `BaseVertexIndex + MinVertexIndex + NumVertices`,
        // permanent Lock-mutation exclusion, and global-IB checks always inspect the final plan
        // and never overlap `vr_guard`'s saved VertexDeclaration or admit `slicePass` draws.
        material.finalize_static_ffp_bypass(
            &plan,
            vr_overrode,
            plan_changed,
            vr_guard.is_exact_verified(),
            vr_guard.used_slice_fallback(),
        );
        result = orig(
            dev,
            plan.prim_type,
            plan.base_vertex,
            plan.min_vertex,
            plan.num_vertices,
            plan.start_index,
            plan.prim_count,
        );
        drop(vr_guard);
        record_submitted_draw(plan.prim_count);
        performance.mark(DrawPhase::Submit);
        if succeeded(result) {
            if !vr_overrode {
                let guarded_info = DrawCallInfo::buffered(
                    plan.prim_type,
                    true,
                    plan.base_vertex,
                    plan.min_vertex,
                    plan.num_vertices,
                    plan.start_index,
                    plan.prim_count,
                );
                material.record_query_draw(&guarded_info);
            }
            if material.begin_particle_residual() {
                let (res_guard, res_plan) = VertexRangeGuard::prepare_indexed(
                    dev,
                    camera.world_applied,
                    material.original_ps(),
                    material.original_vs(),
                    prim_type,
                    base,
                    min,
                    vertices,
                    start,
                    count,
                );
                let res_overrode = res_guard.has_temporary_override();
                if !res_plan.skip
                    && succeeded(orig(
                        dev,
                        res_plan.prim_type,
                        res_plan.base_vertex,
                        res_plan.min_vertex,
                        res_plan.num_vertices,
                        res_plan.start_index,
                        res_plan.prim_count,
                    ))
                {
                    drop(res_guard);
                    record_submitted_draw(res_plan.prim_count);
                    if !res_overrode {
                        let guarded_res_info = DrawCallInfo::buffered(
                            res_plan.prim_type,
                            true,
                            res_plan.base_vertex,
                            res_plan.min_vertex,
                            res_plan.num_vertices,
                            res_plan.start_index,
                            res_plan.prim_count,
                        );
                        material.record_query_draw(&guarded_res_info);
                    }
                } else {
                    drop(res_guard);
                }
            }
            if material.begin_facade_glow() {
                let (fg_guard, fg_plan) = VertexRangeGuard::prepare_indexed(
                    dev,
                    camera.world_applied,
                    material.original_ps(),
                    material.original_vs(),
                    prim_type,
                    base,
                    min,
                    vertices,
                    start,
                    count,
                );
                if !fg_plan.skip {
                    orig(
                        dev,
                        fg_plan.prim_type,
                        fg_plan.base_vertex,
                        fg_plan.min_vertex,
                        fg_plan.num_vertices,
                        fg_plan.start_index,
                        fg_plan.prim_count,
                    );
                    record_submitted_draw(fg_plan.prim_count);
                }
                drop(fg_guard);
            }
        }
        performance.mark(DrawPhase::Extras);
    }));
    if caught.is_err() {
        log_msg!(
            "[V24] Material processing exception (indexed), submitted={}\n",
            submitted.get() as i32
        );
        if !submitted.get() {
            result = orig(dev, prim_type, base, min, vertices, start, count);
            record_submitted_draw(count);
        }
    }
    result
}

unsafe extern "system" fn hooked_draw_primitive(
    dev: *mut IDirect3DDevice9,
    prim_type: D3DPRIMITIVETYPE,
    start: UINT,
    count: UINT,
) -> HRESULT {
    let orig: DrawPrimitiveFn = std::mem::transmute(ORIG_DRAW_PRIM.load(Ordering::Acquire));
    let _order = submission_order().lock();
    if dev == active_device() {
        end_depth_batch();
    }
    if dev != active_device()
        || is_vanilla_passthrough_active()
        || DRAW_DEPTH.with(|c| c.get() != 0)
        || is_particle_query_replay()
    {
        return orig(dev, prim_type, start, count);
    }
    let _depth = DrawDepthScope::enter();
    let mut performance = RenderDrawSample::new(count);
    let mut dst = DrawDestination::default();
    let world = is_world_draw(dev, prim_type, count, &mut dst, false);
    performance.classified(dev, world);
    let camera = CameraDrawScope::new(dev, world);
    performance.camera_prepared(camera.transforms.avoided_writes);
    let mut result = E_FAIL;
    let submitted = Cell::new(false);
    let caught = catch_unwind(AssertUnwindSafe(|| {
        let info = DrawCallInfo::buffered(prim_type, false, 0, 0, 0, start, count);
        let mut material = MaterialDrawScope::new(
            dev,
            camera.world_applied,
            camera.non_scene_camera,
            &info,
            dst.format,
            camera.current_vs.as_ptr(),
            camera.world_pos,
        );
        performance.tag(material.original_ps(), material.original_vs());
        performance.mark(DrawPhase::Material);
        submitted.set(true);
        if material.should_skip_draw() {
            result = S_OK;
            performance.mark(DrawPhase::Submit);
            return;
        }
        let (vr_guard, safe_count) = VertexRangeGuard::prepare_non_indexed(
            dev,
            camera.world_applied,
            material.original_ps(),
            material.original_vs(),
            prim_type,
            start,
            count,
        );
        if safe_count == 0 {
            drop(vr_guard);
            result = S_OK;
            performance.mark(DrawPhase::Submit);
            return;
        }
        let vr_overrode = vr_guard.has_temporary_override();
        if vr_overrode || safe_count != count || !vr_guard.is_exact_verified() {
            material.revert_static_ffp_bypass();
        }
        result = orig(dev, prim_type, start, safe_count);
        drop(vr_guard);
        record_submitted_draw(safe_count);
        performance.mark(DrawPhase::Submit);
        if succeeded(result) {
            if !vr_overrode {
                let guarded_info =
                    DrawCallInfo::buffered(prim_type, false, 0, 0, 0, start, safe_count);
                material.record_query_draw(&guarded_info);
            }
            if material.begin_particle_residual() {
                let (res_guard, res_count) = VertexRangeGuard::prepare_non_indexed(
                    dev,
                    camera.world_applied,
                    material.original_ps(),
                    material.original_vs(),
                    prim_type,
                    start,
                    count,
                );
                let res_overrode = res_guard.has_temporary_override();
                if res_count > 0 && succeeded(orig(dev, prim_type, start, res_count)) {
                    drop(res_guard);
                    record_submitted_draw(res_count);
                    if !res_overrode {
                        let guarded_res_info =
                            DrawCallInfo::buffered(prim_type, false, 0, 0, 0, start, res_count);
                        material.record_query_draw(&guarded_res_info);
                    }
                } else {
                    drop(res_guard);
                }
            }
            if material.begin_facade_glow() {
                let (fg_guard, fg_count) = VertexRangeGuard::prepare_non_indexed(
                    dev,
                    camera.world_applied,
                    material.original_ps(),
                    material.original_vs(),
                    prim_type,
                    start,
                    count,
                );
                if fg_count > 0 {
                    orig(dev, prim_type, start, fg_count);
                    record_submitted_draw(fg_count);
                }
                drop(fg_guard);
            }
        }
        performance.mark(DrawPhase::Extras);
    }));
    if caught.is_err() {
        log_msg!(
            "[V24] Material processing exception, submitted={}\n",
            submitted.get() as i32
        );
        if !submitted.get() {
            result = orig(dev, prim_type, start, count);
            record_submitted_draw(count);
        }
    }
    result
}

unsafe extern "system" fn hooked_draw_primitive_up(
    dev: *mut IDirect3DDevice9,
    prim_type: D3DPRIMITIVETYPE,
    count: UINT,
    vertices: *const c_void,
    stride: UINT,
) -> HRESULT {
    let orig: DrawPrimitiveUpFn = std::mem::transmute(ORIG_DRAW_PRIM_UP.load(Ordering::Acquire));
    let _order = submission_order().lock();
    if dev == active_device() {
        end_depth_batch();
    }
    if dev != active_device() || is_vanilla_passthrough_active() || DRAW_DEPTH.with(|c| c.get() != 0)
    {
        return orig(dev, prim_type, count, vertices, stride);
    }
    let _depth = DrawDepthScope::enter();
    let mut performance = RenderDrawSample::new(count);
    let mut dst = DrawDestination::default();
    let world = is_world_draw(dev, prim_type, count, &mut dst, false);
    performance.classified(dev, world);
    let camera = CameraDrawScope::new(dev, world);
    performance.camera_prepared(camera.transforms.avoided_writes);
    UP_DRAWS.fetch_add(1, Ordering::Relaxed);
    if camera.world_applied {
        UP_WORLD_DRAWS.fetch_add(1, Ordering::Relaxed);
    }
    let mut result = E_FAIL;
    let submitted = Cell::new(false);
    let caught = catch_unwind(AssertUnwindSafe(|| {
        let info = DrawCallInfo {
            prim_type,
            indexed: false,
            base_vertex: 0,
            min_vertex: 0,
            vertex_count: 0,
            start_element: 0,
            primitive_count: count,
            user_memory: true,
            user_vertices: vertices,
            user_indices: std::ptr::null(),
            user_stride: stride,
            user_index_format: D3DFMT_UNKNOWN,
        };
        let material = MaterialDrawScope::new(
            dev,
            camera.world_applied,
            camera.non_scene_camera,
            &info,
            dst.format,
            camera.current_vs.as_ptr(),
            camera.world_pos,
        );
        performance.tag(material.original_ps(), material.original_vs());
        performance.mark(DrawPhase::Material);
        submitted.set(true);
        if material.should_skip_draw() {
            result = S_OK;
            performance.mark(DrawPhase::Submit);
            return;
        }
        result = orig(dev, prim_type, count, vertices, stride);
        record_submitted_draw(count);
        performance.mark(DrawPhase::Submit);
    }));
    if caught.is_err() {
        log_msg!(
            "[V24] Material exception (UP), submitted={}\n",
            submitted.get() as i32
        );
        if !submitted.get() {
            result = orig(dev, prim_type, count, vertices, stride);
            record_submitted_draw(count);
        }
    }
    result
}

unsafe extern "system" fn hooked_draw_indexed_primitive_up(
    dev: *mut IDirect3DDevice9,
    prim_type: D3DPRIMITIVETYPE,
    min: UINT,
    vertex_count: UINT,
    count: UINT,
    indices: *const c_void,
    format: D3DFORMAT,
    vertices: *const c_void,
    stride: UINT,
) -> HRESULT {
    let orig: DrawIndexedPrimitiveUpFn =
        std::mem::transmute(ORIG_DRAW_INDEXED_UP.load(Ordering::Acquire));
    let _order = submission_order().lock();
    if dev == active_device() {
        end_depth_batch();
    }
    if dev != active_device() || is_vanilla_passthrough_active() || DRAW_DEPTH.with(|c| c.get() != 0)
    {
        return orig(
            dev,
            prim_type,
            min,
            vertex_count,
            count,
            indices,
            format,
            vertices,
            stride,
        );
    }
    let _depth = DrawDepthScope::enter();
    let mut performance = RenderDrawSample::new(count);
    let mut dst = DrawDestination::default();
    let world = is_world_draw(dev, prim_type, count, &mut dst, false);
    performance.classified(dev, world);
    let camera = CameraDrawScope::new(dev, world);
    performance.camera_prepared(camera.transforms.avoided_writes);
    UP_DRAWS.fetch_add(1, Ordering::Relaxed);
    if camera.world_applied {
        UP_WORLD_DRAWS.fetch_add(1, Ordering::Relaxed);
    }
    let mut result = E_FAIL;
    let submitted = Cell::new(false);
    let caught = catch_unwind(AssertUnwindSafe(|| {
        let info = DrawCallInfo {
            prim_type,
            indexed: true,
            base_vertex: 0,
            min_vertex: min,
            vertex_count,
            start_element: 0,
            primitive_count: count,
            user_memory: true,
            user_vertices: vertices,
            user_indices: indices,
            user_stride: stride,
            user_index_format: format,
        };
        let material = MaterialDrawScope::new(
            dev,
            camera.world_applied,
            camera.non_scene_camera,
            &info,
            dst.format,
            camera.current_vs.as_ptr(),
            camera.world_pos,
        );
        performance.tag(material.original_ps(), material.original_vs());
        performance.mark(DrawPhase::Material);
        submitted.set(true);
        if material.should_skip_draw() {
            result = S_OK;
            performance.mark(DrawPhase::Submit);
            return;
        }
        result = orig(
            dev,
            prim_type,
            min,
            vertex_count,
            count,
            indices,
            format,
            vertices,
            stride,
        );
        record_submitted_draw(count);
        performance.mark(DrawPhase::Submit);
    }));
    if caught.is_err() {
        log_msg!(
            "[V24] Material exception (indexed UP), submitted={}\n",
            submitted.get() as i32
        );
        if !submitted.get() {
            result = orig(
                dev,
                prim_type,
                min,
                vertex_count,
                count,
                indices,
                format,
                vertices,
                stride,
            );
            record_submitted_draw(count);
        }
    }
    result
}

unsafe extern "system" fn hooked_reset(
    dev: *mut IDirect3DDevice9,
    parameters: *mut D3DPRESENT_PARAMETERS,
) -> HRESULT {
    let orig: ResetFn = std::mem::transmute(ORIG_RESET.load(Ordering::Acquire));
    if dev != active_device() {
        return orig(dev, parameters);
    }
    let _order = submission_order().lock();
    invalidate_shadow_render_targets();
    crate::overlay::imgui_menu::invalidate_overlay_device_objects();
    reset_api_lights();
    crate::street_lamps::reset_street_lamps();
    reset_api_atmosphere();
    reset_api_camera();
    set_world_camera_active(false);
    WORLD_DRAWS_THIS_FRAME.store(0, Ordering::Relaxed);
    NON_WORLD_FRAME_STREAK.store(0, Ordering::Relaxed);
    reset_texture_bridge();
    reset_vertex_range_guard();
    crate::bridge::vram_guard::flush_all_deferred_releases();
    crate::bridge::vram_guard::reset_heavy_texture_budget();
    crate::bridge::vram_guard::trigger_transition_cooldown(
        crate::policy::static_ffp_policy::STATIC_FFP_COOLDOWN_FRAMES,
    );
    clear_pretransformed_cache();
    CAMERA_RECOVERY_CACHE.with(|c| c.borrow_mut().clear());
    reset_render_performance();
    invalidate_main_renderer_camera();
    VIEW_INVERSE.with(|vi| {
        let mut v = vi.borrow_mut();
        v.initialized = false;
        v.hits = 0;
        v.misses = 0;
    });
    REMIX_READY.store(false, Ordering::Relaxed);
    HAS_SHADER_CAMERA.store(false, Ordering::Relaxed);
    DIRECT_CACHE_FRAME.store(u32::MAX, Ordering::Relaxed);
    {
        let mut st = STATE.write();
        st.remix_ready = false;
        st.has_engine_camera = false;
        st.has_shader_camera = false;
        st.camera_samples = 0;
        st.mat_world = matrix::identity();
    }
    let hr = orig(dev, parameters);
    if succeeded(hr) {
        refresh_target(dev);
        warmup_texture_bridge_effects(dev);
    }
    let (w, h) = (
        MAIN_TARGET_WIDTH.load(Ordering::Relaxed),
        MAIN_TARGET_HEIGHT.load(Ordering::Relaxed),
    );
    log_msg!("[V24] Reset hr={:08X} target={}x{}\n", hr as u32, w, h);
    hr
}

pub fn on_frame_begin(dev: *mut IDirect3DDevice9) {
    if dev != active_device() {
        return;
    }
    let frame_count = {
        let mut st = STATE.write();
        st.frame_count += 1;
        st.frame_count
    };
    FRAME_COUNT.store(frame_count, Ordering::Relaxed);
    crate::bridge::vram_guard::set_current_vram_frame(frame_count);
    invalidate_vertex_range_shadow_state();
    submission_diagnostics_frame(frame_count);

    // Refresh live Remix Plus runtime state (`skyMode` + `enableRaytracing`) right at frame start
    // so both Numos <-> Original sky switches and RT ON <-> OFF (vanilla passthrough) apply with
    // zero extra frame of latency.
    let (_live_sky_mode, vanilla_now) = poll_runtime_remix_state();
    let was_vanilla = WAS_VANILLA_PASSTHROUGH.swap(vanilla_now, Ordering::AcqRel);
    if vanilla_now {
        if !was_vanilla {
            end_depth_batch();
            set_world_camera_active(false);
            reset_api_lights();
            crate::street_lamps::reset_street_lamps();
            reset_api_atmosphere();
            crate::engine::visibility::invalidate_smart360_history();
            log_msg!(
                "[PROTO-RTX] Ray tracing disabled (rtx.enableRaytracing=False or manual override) — clean vanilla D3D9 passthrough active\n"
            );
        }
        WORLD_DRAWS_THIS_FRAME.store(0, Ordering::Relaxed);
        invalidate_main_renderer_camera();
        // Keep deferred retirement & buffer keepalive pumping so prior RT pins release cleanly,
        // without evicting warm facade/paint/atlas caches during high-FPS vanilla rendering.
        let _ = catch_unwind(AssertUnwindSafe(|| {
            vertex_range_guard_frame();
            unsafe { crate::bridge::vram_guard::vram_guard_vanilla_frame(frame_count) };
        }));
        return;
    } else if was_vanilla {
        sync_texture_bridge_frame(frame_count);
        crate::bridge::vram_guard::touch_plugin_caches_for_resume(frame_count);
        reset_render_performance();
        invalidate_shadow_render_targets();
        invalidate_vertex_range_shadow_state();
        crate::bridge::vertex_range_guard::bump_fast_pass_generation();
        crate::engine::visibility::invalidate_smart360_history();
        crate::bridge::vram_guard::trigger_transition_cooldown(
            crate::policy::static_ffp_policy::STATIC_FFP_COOLDOWN_FRAMES,
        );
        force_sun_resync();
        force_atmosphere_resync();
        request_nrc_history_reset();
        log_msg!(
            "[PROTO-RTX] Ray tracing enabled — resuming RTX compatibility bridge\n"
        );
    }
    let world_draws_last_frame = WORLD_DRAWS_THIS_FRAME.swap(0, Ordering::Relaxed);
    let in_world = camera_ready() && world_draws_last_frame >= 4;
    if in_world {
        NON_WORLD_FRAME_STREAK.store(0, Ordering::Relaxed);
        set_world_camera_active(true);
    } else {
        let streak = NON_WORLD_FRAME_STREAK
            .fetch_add(1, Ordering::Relaxed)
            .saturating_add(1);
        if streak >= 3 {
            set_world_camera_active(false);
        }
    }
    // Tick transition cooldown BEFORE update_api_camera so any new camera_cut re-arms 5 full frames.
    crate::bridge::vram_guard::tick_transition_cooldown(in_world);
    record_frame_tick();
    // Run V58 Remix API camera/cut, atmosphere, and engine light sync BEFORE clearing the
    // main renderer camera for the next frame.
    if catch_unwind(AssertUnwindSafe(|| {
        update_api_camera(world_draws_last_frame, camera_ready());
        update_api_atmosphere(in_world);
        update_api_lights(in_world);
        crate::street_lamps::update_street_lamps(in_world);
    }))
    .is_err()
    {
        log_msg!("[V58-REMIX-API] Frame sync exception caught\n");
    }
    invalidate_main_renderer_camera();
    if frame_count % 300 == 0 {
        report_remix_api_telemetry();
        let (cache_hits, cache_misses) = CAMERA_RECOVERY_CACHE.with(|c| {
            let mut b = c.borrow_mut();
            let res = (b.hits, b.misses);
            b.hits = 0;
            b.misses = 0;
            res
        });
        let (inv_hits, inv_misses) = VIEW_INVERSE.with(|vi| {
            let mut v = vi.borrow_mut();
            let res = (v.hits, v.misses);
            v.hits = 0;
            v.misses = 0;
            res
        });
        log_msg!(
            "[V42-CAMERA-CACHE] exactHits={} recoveries={} enabled={}\n",
            cache_hits,
            cache_misses,
            render_optimizations_enabled() as i32
        );
        report_main_renderer_camera();
        let direct = DIRECT_CAMERA_DRAWS.swap(0, Ordering::Relaxed);
        let mismatched = DIRECT_CAMERA_MISSES.swap(0, Ordering::Relaxed);
        let shader = SHADER_CAMERAS.swap(0, Ordering::Relaxed);
        let engine_matched = ENGINE_MATCHES.swap(0, Ordering::Relaxed);
        let cached = CACHED_CAMERAS.swap(0, Ordering::Relaxed);
        let rejected = CAMERA_FAILURES.swap(0, Ordering::Relaxed);
        let depth_adj = DRAW_DEPTH_CAMERAS.swap(0, Ordering::Relaxed);
        let up_draws = UP_DRAWS.swap(0, Ordering::Relaxed);
        let up_world = UP_WORLD_DRAWS.swap(0, Ordering::Relaxed);
        let (setup_hits, view_hits) = {
            let st = STATE.read();
            (st.engine_setup_hits, st.engine_view_hits)
        };
        log_msg!(
            "[V51-CAMERA-DRAWS] direct={} mismatched={} shaderRecovered={}\n",
            direct,
            mismatched,
            shader
        );
        log_msg!(
            "[V46-CAMERA] inverseHits={} inverseMisses={}\n",
            inv_hits,
            inv_misses
        );
        log_msg!("[V24-UP] draws={} world={}\n", up_draws, up_world);
        log_msg!(
            "[V24-CAMERA-STATS] frame={} shader={} engineMatched={} cached={} rejected={} engineSetupHits={} engineViewHits={} effectDepthAdjusted={}\n",
            frame_count,
            shader,
            engine_matched,
            cached,
            rejected,
            setup_hits,
            view_hits,
            depth_adj
        );
    }
    if catch_unwind(AssertUnwindSafe(|| {
        texture_bridge_frame(camera_ready());
        vertex_range_guard_frame();
        unsafe { crate::bridge::vram_guard::vram_guard_frame(frame_count) };
    }))
    .is_err()
    {
        log_msg!("[V24] Frame diagnostic exception\n");
    }
    render_performance_frame(texture_bridge_capture_active());
}

pub unsafe fn refresh_active_device_target(dev: *mut IDirect3DDevice9) {
    if !dev.is_null() {
        refresh_target(dev);
    }
}

pub unsafe fn rebind_device_hooks_if_needed(dev: *mut IDirect3DDevice9) -> bool {
    if dev.is_null() {
        return false;
    }
    let vtbl_addr = com_vtable(dev.cast()) as usize;
    if HOOKS_INSTALLED.load(Ordering::Acquire) {
        if HOOKED_DEVICE_VTABLE.load(Ordering::Acquire) == vtbl_addr {
            refresh_target(dev);
            return true;
        }
        // Upgrading from an outer COM wrapper vtable to the real `d3d9.dll` device vtable:
        // remove ONLY the previous 5 device vtable hooks (keeping engine & CreateDevice hooks intact).
        let old_hooks: Vec<usize> = {
            let mut st = STATE.write();
            std::mem::take(&mut st.device_hooks)
        };
        for addr in old_hooks {
            let p = addr as *mut c_void;
            MH_DisableHook(p);
            MH_RemoveHook(p);
        }
        ORIG_RESET.store(std::ptr::null_mut(), Ordering::Release);
        ORIG_DRAW_PRIM.store(std::ptr::null_mut(), Ordering::Release);
        ORIG_DRAW_INDEXED.store(std::ptr::null_mut(), Ordering::Release);
        ORIG_DRAW_PRIM_UP.store(std::ptr::null_mut(), Ordering::Release);
        ORIG_DRAW_INDEXED_UP.store(std::ptr::null_mut(), Ordering::Release);
        HOOKED_DEVICE_VTABLE.store(0, Ordering::Release);
        HOOKS_INSTALLED.store(false, Ordering::Release);
        log_msg!(
            "[PROTO-RTX] Rebinding device hooks to new vtable {:p}\n",
            vtbl_addr as *const c_void
        );
    }
    install_hooks(dev)
}

pub unsafe fn install_hooks(dev: *mut IDirect3DDevice9) -> bool {
    if HOOKS_INSTALLED.load(Ordering::Acquire) {
        return true;
    }
    if dev.is_null() {
        return false;
    }
    {
        let mut st = STATE.write();
        st.mat_world = matrix::identity();
        st.mat_view = matrix::identity();
        st.mat_proj = matrix::identity();
    }
    refresh_target(dev);
    initialize_texture_bridge();
    crate::bridge::vram_guard::trigger_transition_cooldown(
        crate::policy::static_ffp_policy::STATIC_FFP_COOLDOWN_FRAMES,
    );

    let table = com_vtable(dev.cast());
    log_msg!(
        "[PROTO-RTX] Installing device hooks on vtable={:p} Reset={} DIP={}\n",
        table,
        crate::policy::d3d9_hook_policy::describe_code_addr(*table.add(16)),
        crate::policy::d3d9_hook_policy::describe_code_addr(*table.add(82))
    );
    let specs: [(usize, *mut c_void, &AtomicPtr<c_void>); 5] = [
        (16, hooked_reset as *mut c_void, &ORIG_RESET),
        (81, hooked_draw_primitive as *mut c_void, &ORIG_DRAW_PRIM),
        (
            82,
            hooked_draw_indexed_primitive as *mut c_void,
            &ORIG_DRAW_INDEXED,
        ),
        (
            83,
            hooked_draw_primitive_up as *mut c_void,
            &ORIG_DRAW_PRIM_UP,
        ),
        (
            84,
            hooked_draw_indexed_primitive_up as *mut c_void,
            &ORIG_DRAW_INDEXED_UP,
        ),
    ];
    let mut created = Vec::with_capacity(5);
    for &(index, detour, slot) in &specs {
        let address = *table.add(index);
        let mut orig: *mut c_void = std::ptr::null_mut();
        let hr = MH_CreateHook(address, detour, &mut orig);
        if hr != MH_OK {
            log_msg!(
                "[V24] CreateHook index={} addr={} failed={}\n",
                index,
                crate::policy::d3d9_hook_policy::describe_code_addr(address),
                hr
            );
            for addr in created {
                MH_RemoveHook(addr);
            }
            return false;
        }
        slot.store(orig, Ordering::Release);
        created.push(address);
    }
    let mut ok = true;
    for &address in &created {
        if MH_EnableHook(address) != MH_OK {
            ok = false;
        }
    }
    if !ok {
        for &address in &created {
            MH_DisableHook(address);
            MH_RemoveHook(address);
        }
        log_msg!("[V24] Hook enable failed; rolled back device hooks\n");
        return false;
    }
    STATE.write().device_hooks = created.into_iter().map(|p| p as usize).collect();
    HOOKED_DEVICE_VTABLE.store(table as usize, Ordering::Release);
    HOOKS_INSTALLED.store(true, Ordering::Release);
    initialize_particle_probe(dev);
    let query_observation = initialize_submission_diagnostics(dev);
    initialize_particle_query_replay(dev);
    initialize_vertex_range_guard(dev);
    configure_depth_batching(query_observation && install_depth_boundaries(dev));
    warmup_texture_bridge_effects(dev);
    crate::overlay::imgui_menu::initialize_overlay(dev);
    log_msg!("[Prototype1-rtx] Active: Engine Camera + Material Routing v60 (Smart 360° + Remix API 1.0.0 + Stage 0 Static FFP Bypass + TTF Overlay)\n");
    true
}

pub unsafe fn uninstall_hooks() {
    crate::overlay::imgui_menu::shutdown_overlay();
    MH_DisableHook(MH_ALL_HOOKS);
    reset_api_lights();
    crate::street_lamps::reset_street_lamps();
    reset_api_atmosphere();
    reset_api_camera();
    set_world_camera_active(false);
    reset_texture_bridge();
    crate::bridge::vram_guard::flush_all_deferred_releases();
    clear_pretransformed_cache();
    shutdown_vertex_range_guard();
    shutdown_particle_query_replay();
    shutdown_submission_diagnostics();
    MH_RemoveHook(MH_ALL_HOOKS);
    STATE.write().device_hooks.clear();
    HOOKED_DEVICE_VTABLE.store(0, Ordering::Release);
    HOOKS_INSTALLED.store(false, Ordering::Release);
}
