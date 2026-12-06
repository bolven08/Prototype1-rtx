use crate::bridge::render_performance::{FrameRegion, RenderFrameRegion};
use crate::engine::identity::resolve_engine_identity;
use crate::engine::visibility::publish_engine_visibility_eye;
use crate::ffi::minhook::{MH_CreateHook, MH_EnableHook, MH_RemoveHook, MH_OK};
use crate::ffi::seh::seh_try;
use crate::log_msg;
use crate::math::camera_math::RecoveredCamera;
use crate::math::matrix;
use crate::sync::SrwLock;
use std::cell::Cell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};
use windows_sys::Win32::Foundation::HMODULE;

type RenderViewFn = unsafe extern "stdcall" fn(*mut c_void, u8);

static ORIGINAL_RENDER_VIEW: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static CAMERA_STATE: SrwLock<(bool, RecoveredCamera)> = SrwLock::new((
    false,
    RecoveredCamera {
        view: crate::ffi::d3d9::D3DMATRIX { m: [[0.0; 4]; 4] },
        projection: crate::ffi::d3d9::D3DMATRIX { m: [[0.0; 4]; 4] },
        fov_y: 0.0,
        aspect: 0.0,
        near_z: 0.0,
        far_z: 0.0,
        reconstruction_error: 0.0,
    },
));
static REVISION: AtomicU32 = AtomicU32::new(0);
static PUBLISHED: AtomicU32 = AtomicU32::new(0);
static REJECTED: AtomicU32 = AtomicU32::new(0);

unsafe fn read_view_inner(context: *mut c_void) -> Option<RecoveredCamera> {
    if context.is_null() {
        return None;
    }
    let views = context as *const *const u8;
    let alt = *views.add(2);
    let data = if !alt.is_null() { alt } else { *views.add(1) };
    if data.is_null() || *data.add(0x10) != 0 {
        return None;
    }
    let field = data as *const f32;
    let near_z = *field.add(0x20 / 4);
    let far_z = *field.add(0x24 / 4);
    let sx = (*field.add(0x30 / 4) / *field.add(0x34 / 4)).abs();
    let sy = (*field.add(0x40 / 4) / *field.add(0x44 / 4)).abs();
    if !(near_z >= 0.001
        && far_z > near_z
        && far_z <= 1e8
        && sx > 0.01
        && sx < 100.0
        && sy > 0.01
        && sy < 100.0)
    {
        return None;
    }

    let mut result = RecoveredCamera {
        view: matrix::identity(),
        projection: matrix::identity(),
        ..Default::default()
    };
    for r in 0..4 {
        for c in 0..3 {
            let v = *field.add(0x50 / 4 + 4 * r + c);
            if !v.is_finite() {
                return None;
            }
            result.view.m[r][c] = v;
        }
    }
    for a in 0..3 {
        for b in a..3 {
            let mut product = 0.0f32;
            for r in 0..3 {
                product += result.view.m[r][a] * result.view.m[r][b];
            }
            let expected = if a == b { 1.0f32 } else { 0.0f32 };
            if (product - expected).abs() > 0.001 {
                return None;
            }
        }
    }
    result.projection.m[0][0] = sx;
    result.projection.m[1][1] = sy;
    result.projection.m[2][2] = far_z / (far_z - near_z);
    result.projection.m[2][3] = 1.0;
    result.projection.m[3][2] = -near_z * result.projection.m[2][2];
    result.projection.m[3][3] = 0.0;
    result.near_z = near_z;
    result.far_z = far_z;
    result.aspect = sy / sx;
    result.fov_y = 2.0 * (1.0 / sy).atan();
    Some(result)
}

unsafe extern "stdcall" fn render_main_view(context: *mut c_void, flag: u8) {
    let camera = seh_try(|| read_view_inner(context)).ok().flatten();
    {
        let mut guard = CAMERA_STATE.write();
        guard.0 = camera.is_some();
        if let Some(cam) = camera {
            guard.1 = cam;
        }
        REVISION.fetch_add(1, Ordering::Release);
    }
    if let Some(cam) = camera {
        PUBLISHED.fetch_add(1, Ordering::Relaxed);
        // Publish engine eye immediately so visibility tasks on the very same frame have a fresh
        // camera timestamp (prevents stale/unknown `cameraAge=4294967295` during scene entry).
        let v = &cam.view.m;
        let tx = v[3][0];
        let ty = v[3][1];
        let tz = v[3][2];
        let eye = [
            -(tx * v[0][0] + ty * v[0][1] + tz * v[0][2]),
            -(tx * v[1][0] + ty * v[1][1] + tz * v[1][2]),
            -(tx * v[2][0] + ty * v[2][1] + tz * v[2][2]),
        ];
        let _ = publish_engine_visibility_eye(&eye);
    } else {
        REJECTED.fetch_add(1, Ordering::Relaxed);
    }
    let orig = ORIGINAL_RENDER_VIEW.load(Ordering::Acquire);
    if !orig.is_null() {
        let _timer = RenderFrameRegion::new(FrameRegion::EngineWorld);
        let f: RenderViewFn = std::mem::transmute(orig);
        f(context, flag);
    }
}

pub fn install_main_renderer_camera(engine: HMODULE) -> bool {
    if engine.is_null() {
        return false;
    }
    let identity = resolve_engine_identity(engine);
    let Some(mv) = identity.main_view else {
        log_msg!(
            "[V51-MAIN-VIEW] Main view offsets unavailable ({}); shader camera fallback active\n",
            identity.main_view_status
        );
        return false;
    };
    let base = engine as *const u8;
    unsafe {
        let target = base.add(mv.main_view_rva) as *mut c_void;
        if *base.add(mv.main_renderer_call_rva) != 0xE8 {
            log_msg!(
                "[V51-MAIN-VIEW] Main renderer call opcode mismatch at rva={:#X}; disabled\n",
                mv.main_renderer_call_rva
            );
            return false;
        }
        let mut orig: *mut c_void = std::ptr::null_mut();
        if MH_CreateHook(target, render_main_view as *mut c_void, &mut orig) != MH_OK {
            return false;
        }
        ORIGINAL_RENDER_VIEW.store(orig, Ordering::Release);
        if MH_EnableHook(target) == MH_OK {
            log_msg!(
                "[V51-MAIN-VIEW] Hooked RenderMainView at {:p} (rva={:#X}, mode={})\n",
                target,
                mv.main_view_rva,
                identity.mode.as_str()
            );
            return true;
        }
        MH_RemoveHook(target);
        false
    }
}

thread_local! {
    static TLS_CAMERA: Cell<(u32, bool, RecoveredCamera)> = const {
        Cell::new((
            0,
            false,
            RecoveredCamera {
                view: crate::ffi::d3d9::D3DMATRIX { m: [[0.0; 4]; 4] },
                projection: crate::ffi::d3d9::D3DMATRIX { m: [[0.0; 4]; 4] },
                fov_y: 0.0,
                aspect: 0.0,
                near_z: 0.0,
                far_z: 0.0,
                reconstruction_error: 0.0,
            },
        ))
    };
}

pub fn current_main_renderer_camera() -> Option<RecoveredCamera> {
    TLS_CAMERA.with(|cell| {
        let (mut seen, mut available, mut camera) = cell.get();
        let rev = REVISION.load(Ordering::Acquire);
        if seen != rev {
            let guard = CAMERA_STATE.read();
            seen = REVISION.load(Ordering::Relaxed);
            available = guard.0;
            if available {
                camera = guard.1;
            }
            cell.set((seen, available, camera));
        }
        if available {
            Some(camera)
        } else {
            None
        }
    })
}

pub fn current_main_camera_vp() -> Option<crate::ffi::d3d9::D3DMATRIX> {
    let cam = current_main_renderer_camera()?;
    Some(matrix::mul(&cam.view, &cam.projection))
}

pub fn current_main_camera_eye_forward() -> Option<([f32; 3], [f32; 3])> {
    let cam = current_main_renderer_camera()?;
    let v = &cam.view.m;
    let tx = v[3][0];
    let ty = v[3][1];
    let tz = v[3][2];
    let eye = [
        -(tx * v[0][0] + ty * v[0][1] + tz * v[0][2]),
        -(tx * v[1][0] + ty * v[1][1] + tz * v[1][2]),
        -(tx * v[2][0] + ty * v[2][1] + tz * v[2][2]),
    ];
    let forward = [v[0][2], v[1][2], v[2][2]];
    Some((eye, forward))
}

pub fn invalidate_main_renderer_camera() {
    let mut guard = CAMERA_STATE.write();
    guard.0 = false;
    REVISION.fetch_add(1, Ordering::Release);
}

pub fn report_main_renderer_camera() {
    log_msg!(
        "[V51-MAIN-VIEW] published={} rejected={}\n",
        PUBLISHED.swap(0, Ordering::Relaxed),
        REJECTED.swap(0, Ordering::Relaxed)
    );
}
