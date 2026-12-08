// V58 Atmosphere, Fog & ColorGrade synchronization over verified Remix API 1.0.0 calls:
// - `SetConfigVariable` (`rtx.volumetrics.transmittanceColor`, ONLY when `skyMode == 0` so NUMOS stays untouched)
// - `SetGameValue` (`__proto.in_world`, `__proto.sun_elevation`, `__proto.fog_density`)
// - `remixapi_SetColorGrade` (async IPC on 32-bit bridge, verified `sType=0x4E560004, version=1`)
// Strictly epsilon dirty-checked via `AtmosphereSyncPolicy` so idle/steady frames emit ZERO IPC.

use crate::bridge::remix_api_client::{
    capabilities, ensure_connected, record_atmosphere_updates, remix_api_config, set_color_grade,
    set_config_variable, set_game_value,
};
use crate::bridge::sun_bridge::{current_runtime_sky_mode, current_sun_pose_and_radiance};
use crate::ffi::d3d9::{
    dev_get_render_state, succeeded, D3DRS_FOGCOLOR, D3DRS_FOGDENSITY, D3DRS_FOGENABLE,
    D3DRS_FOGEND, D3DRS_FOGSTART, DWORD, IDirect3DDevice9,
};
use crate::ffi::remix_api::{RemixApiColorGradeEXT, REMIXAPI_COLOR_GRADE_VERSION, REMIXAPI_STRUCT_TYPE_COLOR_GRADE_EXT};
use crate::policy::remix_api_policy::{AtmosphereSample, AtmosphereSyncPolicy, ColorGradeValues};
use crate::sync::SrwLock;
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Clone, Copy)]
struct ObservedFog {
    valid: bool,
    enabled: bool,
    color_rgb: [f32; 3],
    start: f32,
    end: f32,
    density: f32,
}

impl ObservedFog {
    const fn empty() -> Self {
        Self {
            valid: false,
            enabled: false,
            color_rgb: [0.5, 0.5, 0.5],
            start: 50.0,
            end: 500.0,
            density: 0.0,
        }
    }
}

struct ApiAtmosphereState {
    policy: AtmosphereSyncPolicy,
    fog: ObservedFog,
}

impl ApiAtmosphereState {
    const fn new() -> Self {
        Self {
            policy: AtmosphereSyncPolicy::new(),
            fog: ObservedFog::empty(),
        }
    }
}

static STATE: SrwLock<ApiAtmosphereState> = SrwLock::new(ApiAtmosphereState::new());
static LAST_FOG_FRAME: AtomicU32 = AtomicU32::new(u32::MAX);

/// Captures D3D9 world fog state ONCE per frame on the first world draw (before post-processing / UI
/// disable fog), with zero per-draw overhead after the first world draw of the frame.
pub unsafe fn observe_world_fog_once(dev: *mut IDirect3DDevice9, frame: u32) {
    if dev.is_null() || LAST_FOG_FRAME.load(Ordering::Relaxed) == frame {
        return;
    }
    if !remix_api_config().api_atmosphere_enabled {
        return;
    }
    LAST_FOG_FRAME.store(frame, Ordering::Relaxed);

    let (mut fog_en, mut fog_col, mut fog_start_bits, mut fog_end_bits, mut fog_dens_bits): (
        DWORD,
        DWORD,
        DWORD,
        DWORD,
        DWORD,
    ) = (0, 0, 0, 0, 0);

    let ok_en = succeeded(dev_get_render_state(dev, D3DRS_FOGENABLE, &mut fog_en));
    if !ok_en {
        return;
    }
    let _ = dev_get_render_state(dev, D3DRS_FOGCOLOR, &mut fog_col);
    let _ = dev_get_render_state(dev, D3DRS_FOGSTART, &mut fog_start_bits);
    let _ = dev_get_render_state(dev, D3DRS_FOGEND, &mut fog_end_bits);
    let _ = dev_get_render_state(dev, D3DRS_FOGDENSITY, &mut fog_dens_bits);

    let r = (((fog_col >> 16) & 0xFF) as f32) / 255.0;
    let g = (((fog_col >> 8) & 0xFF) as f32) / 255.0;
    let b = ((fog_col & 0xFF) as f32) / 255.0;
    let start = f32::from_bits(fog_start_bits);
    let end = f32::from_bits(fog_end_bits);
    let density = f32::from_bits(fog_dens_bits);

    let mut st = STATE.write();
    st.fog = ObservedFog {
        valid: true,
        enabled: fog_en != 0,
        color_rgb: [r, g, b],
        start: if start.is_finite() { start } else { 50.0 },
        end: if end.is_finite() { end } else { 500.0 },
        density: if density.is_finite() { density } else { 0.0 },
    };
}

fn to_remix_color_grade(values: &ColorGradeValues) -> RemixApiColorGradeEXT {
    RemixApiColorGradeEXT {
        s_type: REMIXAPI_STRUCT_TYPE_COLOR_GRADE_EXT,
        p_next: std::ptr::null_mut(),
        version: REMIXAPI_COLOR_GRADE_VERSION,
        matrix: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        balance: values.balance,
        saturation: values.saturation,
        contrast: values.contrast,
        anchor: values.anchor,
        shoulder: values.shoulder,
    }
}

/// Synchronizes fog, time-of-day color grading, and `__proto.*` game values once per frame,
/// strictly gated by `AtmosphereSyncPolicy` epsilon dirty-checking.
pub fn update_api_atmosphere(in_world: bool) {
    let cfg = remix_api_config();
    if !cfg.api_atmosphere_enabled {
        let reset_grade = STATE.write().policy.build_neutral_reset();
        if let Some(neutral) = reset_grade {
            if capabilities().color_grade {
                let ext = to_remix_color_grade(&neutral);
                let _ = set_color_grade(&ext);
                record_atmosphere_updates(1);
            }
        }
        return;
    }

    if !ensure_connected() {
        return;
    }
    let caps = capabilities();
    let sun_info = current_sun_pose_and_radiance();
    let sky_mode = current_runtime_sky_mode();

    let diff = {
        let mut st = STATE.write();
        let fog = st.fog;
        let sample = AtmosphereSample {
            in_world,
            sky_mode,
            fog_enabled: fog.valid && fog.enabled,
            fog_color_rgb: fog.color_rgb,
            fog_start: fog.start,
            fog_end: fog.end,
            fog_density: fog.density,
            sun_valid: sun_info.is_some(),
            sun_elevation_deg: sun_info.map_or(45.0, |(p, _)| p.elevation),
            sun_radiance_rgb: sun_info.map_or([1.0, 1.0, 1.0], |(_, rad)| rad),
        };
        st.policy.compute_diff(&sample, &cfg)
    };

    if diff.is_empty() {
        return;
    }

    let mut applied = 0u32;
    if let Some(trans) = diff.volumetric_transmittance {
        if caps.set_config {
            let val = format!("{:.4}, {:.4}, {:.4}", trans[0], trans[1], trans[2]);
            if set_config_variable("rtx.volumetrics.transmittanceColor", &val) {
                applied += 1;
            }
        }
    }
    if let Some(grade) = diff.color_grade {
        if caps.color_grade {
            let ext = to_remix_color_grade(&grade);
            if set_color_grade(&ext) {
                applied += 1;
            }
        }
    }
    if caps.set_game_value {
        for (key, value) in &diff.game_values {
            if set_game_value(key, value) {
                applied += 1;
            }
        }
    }
    record_atmosphere_updates(applied);
}

/// Clears cached atmosphere dirty state so the next `update_api_atmosphere` immediately
/// re-pushes transmittance / color grade (e.g., right after Numos -> Original sky switch).
pub fn force_atmosphere_resync() {
    LAST_FOG_FRAME.store(u32::MAX, Ordering::Relaxed);
    STATE.write().policy.reset();
}

pub fn reset_api_atmosphere() {
    LAST_FOG_FRAME.store(u32::MAX, Ordering::Relaxed);
    let reset_grade = {
        let mut st = STATE.write();
        st.fog = ObservedFog::empty();
        let g = st.policy.build_neutral_reset();
        st.policy.reset();
        g
    };
    if let Some(neutral) = reset_grade {
        if capabilities().color_grade {
            let ext = to_remix_color_grade(&neutral);
            let _ = set_color_grade(&ext);
        }
    }
}
