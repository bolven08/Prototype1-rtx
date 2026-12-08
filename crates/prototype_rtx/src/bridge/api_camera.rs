// V58 Direct Camera & Camera Cut integration for Remix Plus v2.0.0 (`Remix API 1.0.0`).
// - Consumes verified `V51-MAIN-VIEW` matrices (`engine::main_camera`) under `ApiCameraEnabled`.
// - Calls `remixapi_Interface::SetupCamera` + `RemixApiCameraInfoFrameEventsEXT` whenever the
//   loaded bridge exports `SetupCamera`, and cleanly falls back to verified D3D9 `SetTransform`
//   + `SetConfigVariable`/`SetGameValue` history reset on the 32-bit bridge where `SetupCamera == NULL`.
// - Runs `CameraCutDetector` under `ApiCameraCutEnabled` to flush SHaRC / NRC / Smart 360°
//   history instantaneously on teleports (>25m), sharp camera cuts, or menu/loading exits.

use crate::bridge::remix_api_client::{
    capabilities, ensure_connected, record_camera_cut, remix_api_config, set_config_variable,
    set_game_value, setup_camera,
};
use crate::bridge::sun_bridge::notify_world_change;
use crate::engine::main_camera::current_main_renderer_camera;
use crate::engine::visibility::invalidate_smart360_history;
use crate::ffi::remix_api::{
    RemixApiCameraInfo, RemixApiCameraInfoFrameEventsEXT, RemixApiFloat3D,
    REMIXAPI_CAMERA_FRAME_EVENT_CAMERA_CUT, REMIXAPI_CAMERA_FRAME_EVENT_HISTORY_INVALID,
    REMIXAPI_CAMERA_TYPE_WORLD, REMIXAPI_STRUCT_TYPE_CAMERA_INFO,
    REMIXAPI_STRUCT_TYPE_CAMERA_INFO_FRAME_EVENTS_EXT,
};
use crate::log_msg;
use crate::math::camera_math::RecoveredCamera;
use crate::policy::remix_api_policy::{CameraCutDetector, CameraCutReason, CameraCutSample};
use crate::sync::SrwLock;
use std::ffi::c_void;

struct ApiCameraState {
    detector: CameraCutDetector,
    nrc_reset_pulse_active: bool,
    world_change_gen: u32,
    fallback_logged: bool,
    direct_logged: bool,
    cuts_logged: u32,
}

impl ApiCameraState {
    const fn new() -> Self {
        Self {
            detector: CameraCutDetector::new(),
            nrc_reset_pulse_active: false,
            world_change_gen: 0,
            fallback_logged: false,
            direct_logged: false,
            cuts_logged: 0,
        }
    }
}

static STATE: SrwLock<ApiCameraState> = SrwLock::new(ApiCameraState::new());

fn camera_eye_and_forward(cam: &RecoveredCamera) -> ([f32; 3], [f32; 3]) {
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
    (eye, forward)
}

fn reason_label(reason: CameraCutReason) -> &'static str {
    match reason {
        CameraCutReason::Teleport => "teleport",
        CameraCutReason::RotationFlip => "rotation",
        CameraCutReason::FovJump => "fov",
        CameraCutReason::MenuResume => "menu_resume",
        CameraCutReason::DeviceReset => "device_reset",
    }
}

/// Called once per frame from `on_frame_begin` (before `invalidate_main_renderer_camera()`).
/// Evaluates camera cut discontinuities and submits direct API camera / reset events.
pub fn update_api_camera(world_draws_last_frame: u64, camera_ready: bool) {
    let cfg = remix_api_config();
    if !cfg.api_camera_enabled && !cfg.api_camera_cut_enabled {
        let mut st = STATE.write();
        if st.nrc_reset_pulse_active {
            st.nrc_reset_pulse_active = false;
            drop(st);
            let _ = set_config_variable("rtx.neuralRadianceCache.resetHistory", "False");
        }
        return;
    }

    // Clear previous frame's one-shot NRC history reset pulse cleanly.
    let clear_pulse = {
        let mut st = STATE.write();
        if st.nrc_reset_pulse_active {
            st.nrc_reset_pulse_active = false;
            true
        } else {
            false
        }
    };
    if clear_pulse {
        let _ = set_config_variable("rtx.neuralRadianceCache.resetHistory", "False");
    }

    let main_cam = current_main_renderer_camera();
    let in_world = camera_ready && world_draws_last_frame >= 4 && main_cam.is_some();

    let (sample, cam_opt) = match main_cam {
        Some(cam) if in_world => {
            let (eye, forward) = camera_eye_and_forward(&cam);
            (
                CameraCutSample {
                    in_world: true,
                    eye,
                    forward,
                    fov_y_deg: cam.fov_y.to_degrees(),
                },
                Some(cam),
            )
        }
        _ => (
            CameraCutSample {
                in_world: false,
                eye: [0.0; 3],
                forward: [0.0, 0.0, 1.0],
                fov_y_deg: 60.0,
            },
            None,
        ),
    };

    let cut_reason = if cfg.api_camera_cut_enabled {
        let mut st = STATE.write();
        st.detector.evaluate(&sample, &cfg)
    } else {
        None
    };

    if !in_world {
        return;
    }

    let connected = ensure_connected();
    let caps = capabilities();

    // 1. Direct `SetupCamera` path when supported by the loaded bridge, or verified D3D9 fallback.
    if cfg.api_camera_enabled {
        if connected && caps.setup_camera {
            if let Some(cam) = cam_opt {
                let mut frame_events = RemixApiCameraInfoFrameEventsEXT {
                    s_type: REMIXAPI_STRUCT_TYPE_CAMERA_INFO_FRAME_EVENTS_EXT,
                    p_next: std::ptr::null_mut(),
                    flags: REMIXAPI_CAMERA_FRAME_EVENT_CAMERA_CUT
                        | REMIXAPI_CAMERA_FRAME_EVENT_HISTORY_INVALID,
                    origin_shift: RemixApiFloat3D::default(),
                };
                let p_next = if cut_reason.is_some() {
                    (&mut frame_events as *mut RemixApiCameraInfoFrameEventsEXT).cast::<c_void>()
                } else {
                    std::ptr::null_mut()
                };
                let cam_info = RemixApiCameraInfo {
                    s_type: REMIXAPI_STRUCT_TYPE_CAMERA_INFO,
                    p_next,
                    camera_type: REMIXAPI_CAMERA_TYPE_WORLD,
                    view: cam.view.m,
                    projection: cam.projection.m,
                };
                if setup_camera(&cam_info) {
                    let mut st = STATE.write();
                    if !st.direct_logged {
                        st.direct_logged = true;
                        log_msg!("[V58-CAMERA] Direct Remix API SetupCamera active\n");
                    }
                }
            }
        } else if connected {
            let mut st = STATE.write();
            if !st.fallback_logged {
                st.fallback_logged = true;
                if caps.is_gta4_fork {
                    log_msg!("[V58-CAMERA] GTA IV / xoxor4d fork detected: bypassing SetupCamera; using verified V51 D3D9 SetTransform camera + API camera-cut reset\n");
                } else {
                    log_msg!("[V58-CAMERA] SetupCamera=NULL on 32-bit bridge; using verified V51 D3D9 SetTransform camera + API camera-cut reset\n");
                }
            }
        }
    }

    // 2. Camera cut event handling: clear Smart 360° temporal history + trigger Remix NRC/history reset
    //    and arm the 5-frame transition cooldown for StaticFfpBypass & heavy texture bakes.
    if let Some(reason) = cut_reason {
        crate::bridge::vram_guard::trigger_transition_cooldown(
            crate::policy::static_ffp_policy::STATIC_FFP_COOLDOWN_FRAMES,
        );
        record_camera_cut();
        invalidate_smart360_history();

        let (logged_count, next_gen) = {
            let mut st = STATE.write();
            let c = st.cuts_logged;
            st.cuts_logged = st.cuts_logged.saturating_add(1);
            st.world_change_gen = st.world_change_gen.wrapping_add(1);
            (c, st.world_change_gen)
        };

        if connected {
            if caps.set_config && set_config_variable("rtx.neuralRadianceCache.resetHistory", "True")
            {
                STATE.write().nrc_reset_pulse_active = true;
            }
            if caps.set_game_value {
                let val = format!("{}:{}", reason_label(reason), next_gen);
                let _ = set_game_value("__proto.camera_cut", &val);
            }
            if matches!(
                reason,
                CameraCutReason::Teleport
                    | CameraCutReason::MenuResume
                    | CameraCutReason::DeviceReset
            ) {
                // Only writes `rtx.skyProvider.worldChangeCount` when NUMOS (`skyMode > 0`) is active.
                notify_world_change(next_gen);
                let frame = crate::bridge::vram_guard::current_vram_frame();
                if frame > 180 {
                    unsafe {
                        crate::bridge::vram_guard::trim_stale_plugin_caches(frame, 180);
                    }
                }
            }
        }

        if logged_count < 16 || logged_count % 30 == 0 {
            log_msg!(
                "[V58-CAMERA-CUT] reason={} eye=({:.1},{:.1},{:.1}) fov={:.1} gen={}\n",
                reason_label(reason),
                sample.eye[0],
                sample.eye[1],
                sample.eye[2],
                sample.fov_y_deg,
                next_gen
            );
        }
    }
}

/// Triggers a one-frame `rtx.neuralRadianceCache.resetHistory = True` pulse (automatically
/// cleared back to `False` on the next `update_api_camera` call) so stale sky/GI radiance
/// flushes immediately on `Original <-> Numos` sky switches or `Vanilla -> RT` transitions.
pub fn request_nrc_history_reset() {
    if ensure_connected()
        && capabilities().set_config
        && set_config_variable("rtx.neuralRadianceCache.resetHistory", "True")
    {
        STATE.write().nrc_reset_pulse_active = true;
    }
}

pub fn reset_api_camera() {
    crate::bridge::vram_guard::trigger_transition_cooldown(
        crate::policy::static_ffp_policy::STATIC_FFP_COOLDOWN_FRAMES,
    );
    let clear_pulse = {
        let mut st = STATE.write();
        st.detector.notify_device_reset();
        let was_active = st.nrc_reset_pulse_active;
        st.nrc_reset_pulse_active = false;
        was_active
    };
    if clear_pulse {
        let _ = set_config_variable("rtx.neuralRadianceCache.resetHistory", "False");
    }
}
