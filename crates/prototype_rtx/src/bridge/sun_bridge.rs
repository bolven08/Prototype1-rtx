use crate::bridge::api_atmosphere::force_atmosphere_resync;
use crate::bridge::api_camera::request_nrc_history_reset;
use crate::bridge::remix_api_client::{
    capabilities, ensure_connected, is_connected, set_config_variable,
};
use crate::bridge::sky_reader_client::read_remix_sky_mode;
use crate::engine::lights::{clear_engine_sky_light, snapshot_engine_sky_light};
use crate::ffi::d3d9::{
    dev_get_pixel_shader_constant_f, dev_get_vertex_shader_constant_f, failed, IDirect3DDevice9,
};
use crate::log_msg;
use crate::math::sun_math::{
    angular_delta_deg, compute_numos_atmosphere_params_with_palette, recover_sky_sun,
    sky_sun_radiance, sun_pose_from_ray, NumosAtmosphereParams, SkydomePalette, SunPose,
};
use crate::policy::sky_reader_protocol::{is_numos_sky, is_original_sky, SkyReaderSnapshot};
use crate::sync::SrwLock;
use std::ffi::CString;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::WindowsProgramming::{
    GetPrivateProfileIntA, GetPrivateProfileStringA,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunConfig {
    pub enabled: bool,
    pub sync_numos: bool,
    pub sync_numos_moon: bool,
    pub sync_numos_atmosphere: bool,
    pub sync_numos_weather: bool,
    pub enable_fallback: bool,
    pub radiance_scale: f32,
    pub numos_intensity_scale: f32,
}

impl Default for SunConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            sync_numos: true,
            sync_numos_moon: true,
            sync_numos_atmosphere: true,
            sync_numos_weather: true,
            enable_fallback: true,
            radiance_scale: 2.0,
            numos_intensity_scale: 1.0,
        }
    }
}

impl SunConfig {
    pub fn sanitized(mut self) -> Self {
        if !self.radiance_scale.is_finite() {
            self.radiance_scale = 2.0;
        }
        self.radiance_scale = self.radiance_scale.clamp(0.0, 100.0);
        if !self.numos_intensity_scale.is_finite() {
            self.numos_intensity_scale = 1.0;
        }
        self.numos_intensity_scale = self.numos_intensity_scale.clamp(0.1, 4.0);
        self
    }
}

/// Pure INI parser for `[Sun]` section (used by unit tests for full INI round-trip verification).
pub fn parse_sun_ini(text: &str) -> SunConfig {
    let mut cfg = SunConfig::default();
    let mut in_sun = false;
    let mut explicit_sync_numos = false;
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let sec = line[1..line.len() - 1].trim();
            in_sun = sec.eq_ignore_ascii_case("Sun");
            continue;
        }
        if !in_sun {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.split(';').next().unwrap_or("").trim();
        if key.eq_ignore_ascii_case("Enabled") {
            if let Ok(i) = val.parse::<i32>() {
                cfg.enabled = i != 0;
            }
        } else if key.eq_ignore_ascii_case("SyncNumos") {
            if let Ok(i) = val.parse::<i32>() {
                cfg.sync_numos = i != 0;
                explicit_sync_numos = true;
            }
        } else if key.eq_ignore_ascii_case("SyncNumosSky") && !explicit_sync_numos {
            if let Ok(i) = val.parse::<i32>() {
                cfg.sync_numos = i != 0;
            }
        } else if key.eq_ignore_ascii_case("SyncNumosMoon") {
            if let Ok(i) = val.parse::<i32>() {
                cfg.sync_numos_moon = i != 0;
            }
        } else if key.eq_ignore_ascii_case("SyncNumosAtmosphere") {
            if let Ok(i) = val.parse::<i32>() {
                cfg.sync_numos_atmosphere = i != 0;
            }
        } else if key.eq_ignore_ascii_case("SyncNumosWeather") {
            if let Ok(i) = val.parse::<i32>() {
                cfg.sync_numos_weather = i != 0;
            }
        } else if key.eq_ignore_ascii_case("EnableFallbackLight") {
            if let Ok(i) = val.parse::<i32>() {
                cfg.enable_fallback = i != 0;
            }
        } else if key.eq_ignore_ascii_case("RadianceScale") {
            if let Ok(f) = val.parse::<f32>() {
                if f.is_finite() {
                    cfg.radiance_scale = f;
                }
            }
        } else if key.eq_ignore_ascii_case("NumosSunIntensityScale") {
            if let Ok(f) = val.parse::<f32>() {
                if f.is_finite() {
                    cfg.numos_intensity_scale = f;
                }
            }
        }
    }
    cfg.sanitized()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SunSource {
    #[default]
    None,
    Skydome,
    EngineToD,
}

impl SunSource {
    pub fn label(self) -> &'static str {
        match self {
            SunSource::None => "None",
            SunSource::Skydome => "Skydome",
            SunSource::EngineToD => "EngineToD",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SunBridgeLiveStatus {
    pub sky_mode: i32,
    pub sky_reader_status: u32,
    pub rt_enabled: i32,
    pub vanilla_passthrough: bool,
    pub enabled: bool,
    pub sync_numos: bool,
    pub sync_active: bool,
    pub numos_active: bool,
    pub source: SunSource,
    pub elevation_deg: f32,
    pub rotation_deg: f32,
    pub numos_elevation_deg: f32,
    pub numos_intensity: f32,
    pub numos_moon_enabled: bool,
    pub numos_aerosol: f32,
    pub numos_weather: &'static str,
    pub updates: u32,
    pub numos_updates: u32,
}

impl Default for SunBridgeLiveStatus {
    fn default() -> Self {
        Self {
            sky_mode: -1,
            sky_reader_status: 0,
            rt_enabled: -1,
            vanilla_passthrough: false,
            enabled: true,
            sync_numos: true,
            sync_active: false,
            numos_active: false,
            source: SunSource::None,
            elevation_deg: 0.0,
            rotation_deg: 0.0,
            numos_elevation_deg: 0.0,
            numos_intensity: 0.0,
            numos_moon_enabled: false,
            numos_aerosol: 1.0,
            numos_weather: "fair",
            updates: 0,
            numos_updates: 0,
        }
    }
}

struct SunState {
    config: SunConfig,
    connected_logged: bool,
    skydome_raw_rgb: [f32; 3],
    skydome_radiance: [f32; 3],
    skydome_palette: Option<SkydomePalette>,
    sent_radiance: [f32; 3],
    last_valid_pose: SunPose,
    last_valid_raw_rgb: [f32; 3],
    last_valid_scaled_rad: [f32; 3],
    last_valid_palette: Option<SkydomePalette>,
    have_last_valid: bool,
    last_sky_mode: i32,
    last_sky_status: u32,
    last_rt_enabled: i32,
    cached_snapshot: SkyReaderSnapshot,
    cached_snapshot_ok: bool,
    owns_fallback: bool,
    fallback_disabled_for_numos: bool,
    have_skydome: bool,
    have_sent: bool,
    have_sent_numos: bool,
    numos_time_cycle_disabled: bool,
    numos_moon_init_sent: bool,
    numos_atmo_sent: bool,
    sent_weather: Option<&'static str>,
    pending_weather: Option<&'static str>,
    pending_weather_since: u32,
    stale_reported: bool,
    tod_fallback_logged: bool,
    last_source: SunSource,
    skydome_pose: SunPose,
    sent: SunPose,
    sent_numos: NumosAtmosphereParams,
    skydome_time: u32,
    last_send: u32,
    updates: u32,
    numos_updates: u32,
    send_failures: u32,
    live_status: SunBridgeLiveStatus,
}

unsafe impl Send for SunState {}

impl SunState {
    fn new() -> Self {
        let cfg = SunConfig::default();
        Self {
            config: cfg,
            connected_logged: false,
            skydome_raw_rgb: [0.0; 3],
            skydome_radiance: [0.0; 3],
            skydome_palette: None,
            sent_radiance: [0.0; 3],
            last_valid_pose: SunPose::default(),
            last_valid_raw_rgb: [0.0; 3],
            last_valid_scaled_rad: [0.0; 3],
            last_valid_palette: None,
            have_last_valid: false,
            last_sky_mode: -99,
            last_sky_status: 0,
            last_rt_enabled: -99,
            cached_snapshot: SkyReaderSnapshot::default(),
            cached_snapshot_ok: false,
            owns_fallback: false,
            fallback_disabled_for_numos: false,
            have_skydome: false,
            have_sent: false,
            have_sent_numos: false,
            numos_time_cycle_disabled: false,
            numos_moon_init_sent: false,
            numos_atmo_sent: false,
            sent_weather: None,
            pending_weather: None,
            pending_weather_since: 0,
            stale_reported: false,
            tod_fallback_logged: false,
            last_source: SunSource::None,
            skydome_pose: SunPose::default(),
            sent: SunPose::default(),
            sent_numos: NumosAtmosphereParams::default(),
            skydome_time: 0,
            last_send: 0,
            updates: 0,
            numos_updates: 0,
            send_failures: 0,
            live_status: SunBridgeLiveStatus {
                sky_mode: -1,
                rt_enabled: -1,
                enabled: cfg.enabled,
                sync_numos: cfg.sync_numos,
                ..SunBridgeLiveStatus::default()
            },
        }
    }
}

static STATE: SrwLock<Option<SunState>> = SrwLock::new(None);

fn with_sun_state<R>(f: impl FnOnce(&mut SunState) -> R) -> R {
    let mut guard = STATE.write();
    let st = guard.get_or_insert_with(SunState::new);
    f(st)
}

// Lock-free sun pose + radiance mirror for engine visibility worker threads (Smart 360°),
// street lamps day/night cycle (`street_lamps`), and atmosphere/color-grade sync (`api_atmosphere`).
// Seq-lock style generation counter avoids torn reads across the floats.
static LIVE_SUN_SEQ: AtomicU32 = AtomicU32::new(0);
static LIVE_SUN_VALID: AtomicBool = AtomicBool::new(false);
static LIVE_SUN_RAY_X: AtomicU32 = AtomicU32::new(0);
static LIVE_SUN_RAY_Y: AtomicU32 = AtomicU32::new(0);
static LIVE_SUN_RAY_Z: AtomicU32 = AtomicU32::new(0);
static LIVE_SUN_ELEVATION: AtomicU32 = AtomicU32::new(0);
static LIVE_SUN_ROTATION: AtomicU32 = AtomicU32::new(0);
static LIVE_SUN_RAD_R: AtomicU32 = AtomicU32::new(0);
static LIVE_SUN_RAD_G: AtomicU32 = AtomicU32::new(0);
static LIVE_SUN_RAD_B: AtomicU32 = AtomicU32::new(0);
static LIVE_SUN_RAW_R: AtomicU32 = AtomicU32::new(0);
static LIVE_SUN_RAW_G: AtomicU32 = AtomicU32::new(0);
static LIVE_SUN_RAW_B: AtomicU32 = AtomicU32::new(0);
static LIVE_SKY_MODE: AtomicI32 = AtomicI32::new(0);
static LIVE_RT_ENABLED: AtomicI32 = AtomicI32::new(-1);
static MANUAL_VANILLA_PASSTHROUGH: AtomicBool = AtomicBool::new(false);
static VANILLA_PASSTHROUGH_ACTIVE: AtomicBool = AtomicBool::new(false);
static LIVE_SKYDOME_VALID: AtomicBool = AtomicBool::new(false);
static LIVE_SKYDOME_TICK: AtomicU32 = AtomicU32::new(0);
static ENGINE_SKY_CAPTURE_NEEDED: AtomicBool = AtomicBool::new(true);

#[inline]
fn refresh_vanilla_flag() -> bool {
    let manual = MANUAL_VANILLA_PASSTHROUGH.load(Ordering::Relaxed);
    let rt_off = LIVE_RT_ENABLED.load(Ordering::Relaxed) == 0;
    let active = manual || rt_off;
    VANILLA_PASSTHROUGH_ACTIVE.store(active, Ordering::Release);
    active
}

/// Ultra-fast lock-free check used at the top of D3D9 draw & engine visibility hooks.
/// Returns `true` when `rtx.enableRaytracing == False` (read live from Remix Plus) OR when
/// the user enabled the manual vanilla passthrough toggle in the overlay menu.
#[inline]
pub fn is_vanilla_passthrough_active() -> bool {
    VANILLA_PASSTHROUGH_ACTIVE.load(Ordering::Relaxed)
}

#[inline]
pub fn current_runtime_rt_enabled() -> i32 {
    LIVE_RT_ENABLED.load(Ordering::Relaxed)
}

#[inline]
pub fn manual_vanilla_passthrough() -> bool {
    MANUAL_VANILLA_PASSTHROUGH.load(Ordering::Relaxed)
}

pub fn set_manual_vanilla_passthrough(enabled: bool) {
    MANUAL_VANILLA_PASSTHROUGH.store(enabled, Ordering::Release);
    let active = refresh_vanilla_flag();
    with_sun_state(|st| {
        st.live_status.vanilla_passthrough = active;
    });
}

/// Forces immediate sun/Numos/fallback re-synchronization on the next `update_sun_bridge()` tick
/// (called when leaving vanilla passthrough or manually requesting a sky refresh).
pub fn force_sun_resync() {
    let now = unsafe { GetTickCount() };
    with_sun_state(|st| {
        // Hold the last verified Skydome sample briefly across pause / Vanilla->RT resume so
        // night scenes don't momentarily flash to EngineToD midday defaults on frame 0.
        if st.have_skydome {
            st.skydome_time = now;
        }
        st.have_sent = false;
        st.have_sent_numos = false;
        st.numos_time_cycle_disabled = false;
        st.numos_moon_init_sent = false;
        st.numos_atmo_sent = false;
        st.fallback_disabled_for_numos = false;
        st.sent_weather = None;
        st.last_send = 0;
    });
}

/// Lightweight frame-start poll of `prototype_sky_reader.exe` shared memory so both `skyMode`
/// and `enableRaytracing` are fresh BEFORE camera/atmosphere/lights sync and before the next
/// frame's D3D9 draw calls execute. Returns `(live_sky_mode, vanilla_passthrough_active)`.
pub fn poll_runtime_remix_state() -> (i32, bool) {
    let now = unsafe { GetTickCount() };
    let mut sky = SkyReaderSnapshot::default();
    let read = read_remix_sky_mode(&mut sky);
    let age = now.wrapping_sub(sky.tick);
    let mode = if read && sky.status == 1 {
        sky.sky_mode
    } else {
        -1
    };
    let rt_val = if read && sky.status == 1 && age <= 1500 {
        sky.rt_enabled
    } else {
        -1
    };
    if mode >= 0 {
        LIVE_SKY_MODE.store(mode, Ordering::Relaxed);
    }
    if rt_val >= 0 {
        LIVE_RT_ENABLED.store(rt_val, Ordering::Relaxed);
    } else if !read || sky.status != 1 || age > 1500 {
        // Unknown / helper disconnected: default safely to RTX active (-1 -> not 0).
        LIVE_RT_ENABLED.store(-1, Ordering::Relaxed);
    }
    let vanilla = refresh_vanilla_flag();
    with_sun_state(|st| {
        st.cached_snapshot = sky;
        st.cached_snapshot_ok = read;
        st.live_status.rt_enabled = rt_val;
        st.live_status.vanilla_passthrough = vanilla;
        if rt_val != st.last_rt_enabled {
            if st.last_rt_enabled != -99 || rt_val >= 0 {
                log_msg!(
                    "[V19-SUN] runtime enableRaytracing={} (1=RT on, 0=Vanilla, -1=unknown)\n",
                    rt_val
                );
            }
            st.last_rt_enabled = rt_val;
        }
    });
    (mode, vanilla)
}

fn publish_live_sun(pose: Option<SunPose>, radiance: [f32; 3], raw_color: [f32; 3]) {
    LIVE_SUN_SEQ.fetch_add(1, Ordering::AcqRel);
    match pose {
        Some(p) => {
            LIVE_SUN_RAY_X.store(p.ray[0].to_bits(), Ordering::Relaxed);
            LIVE_SUN_RAY_Y.store(p.ray[1].to_bits(), Ordering::Relaxed);
            LIVE_SUN_RAY_Z.store(p.ray[2].to_bits(), Ordering::Relaxed);
            LIVE_SUN_ELEVATION.store(p.elevation.to_bits(), Ordering::Relaxed);
            LIVE_SUN_ROTATION.store(p.rotation.to_bits(), Ordering::Relaxed);
            LIVE_SUN_RAD_R.store(radiance[0].to_bits(), Ordering::Relaxed);
            LIVE_SUN_RAD_G.store(radiance[1].to_bits(), Ordering::Relaxed);
            LIVE_SUN_RAD_B.store(radiance[2].to_bits(), Ordering::Relaxed);
            LIVE_SUN_RAW_R.store(raw_color[0].to_bits(), Ordering::Relaxed);
            LIVE_SUN_RAW_G.store(raw_color[1].to_bits(), Ordering::Relaxed);
            LIVE_SUN_RAW_B.store(raw_color[2].to_bits(), Ordering::Relaxed);
            LIVE_SUN_VALID.store(true, Ordering::Release);
        }
        None => {
            LIVE_SUN_VALID.store(false, Ordering::Release);
        }
    }
    LIVE_SUN_SEQ.fetch_add(1, Ordering::Release);
}

#[inline]
pub fn needs_engine_sky_capture() -> bool {
    ENGINE_SKY_CAPTURE_NEEDED.load(Ordering::Relaxed)
}

/// Returns `true` only when Prototype's outdoor skydome shader (`ps 1559FD7CEBA2424E`) was drawn
/// recently (`<= 2500 ms`). Used by the zfill offscreen skip guard so interior maps (e.g. Morgue)
/// never skip zfill even if `CollectFrameLights` reports a directional light.
pub fn has_fresh_skydome_sample() -> bool {
    if !LIVE_SKYDOME_VALID.load(Ordering::Acquire) {
        return false;
    }
    let now = unsafe { GetTickCount() };
    let tick = LIVE_SKYDOME_TICK.load(Ordering::Relaxed);
    now.wrapping_sub(tick) <= 2500
}

pub fn current_sun_pose() -> Option<SunPose> {
    current_sun_pose_and_radiance().map(|(pose, _)| pose)
}

pub fn current_sun_pose_and_radiance() -> Option<(SunPose, [f32; 3])> {
    current_sky_signal().map(|(pose, rad, _)| (pose, rad))
}

/// Returns `(SunPose, scaled_radiance_rgb, raw_unscaled_rgb)` from the active hybrid sun source
/// (Prototype's skydome shader when fresh, or `LightingManager::CollectFrameLights` primary
/// `Directional` TimeOfDay light when the skydome draw is absent/hidden in Numos).
pub fn current_sky_signal() -> Option<(SunPose, [f32; 3], [f32; 3])> {
    if !LIVE_SUN_VALID.load(Ordering::Acquire) {
        return None;
    }
    for _ in 0..4 {
        let s0 = LIVE_SUN_SEQ.load(Ordering::Acquire);
        if (s0 & 1) != 0 {
            continue;
        }
        if !LIVE_SUN_VALID.load(Ordering::Acquire) {
            return None;
        }
        let pose = SunPose {
            ray: [
                f32::from_bits(LIVE_SUN_RAY_X.load(Ordering::Relaxed)),
                f32::from_bits(LIVE_SUN_RAY_Y.load(Ordering::Relaxed)),
                f32::from_bits(LIVE_SUN_RAY_Z.load(Ordering::Relaxed)),
            ],
            elevation: f32::from_bits(LIVE_SUN_ELEVATION.load(Ordering::Relaxed)),
            rotation: f32::from_bits(LIVE_SUN_ROTATION.load(Ordering::Relaxed)),
        };
        let rad = [
            f32::from_bits(LIVE_SUN_RAD_R.load(Ordering::Relaxed)),
            f32::from_bits(LIVE_SUN_RAD_G.load(Ordering::Relaxed)),
            f32::from_bits(LIVE_SUN_RAD_B.load(Ordering::Relaxed)),
        ];
        let raw = [
            f32::from_bits(LIVE_SUN_RAW_R.load(Ordering::Relaxed)),
            f32::from_bits(LIVE_SUN_RAW_G.load(Ordering::Relaxed)),
            f32::from_bits(LIVE_SUN_RAW_B.load(Ordering::Relaxed)),
        ];
        let s1 = LIVE_SUN_SEQ.load(Ordering::Acquire);
        if s0 == s1 {
            return Some((pose, rad, raw));
        }
    }
    None
}

pub fn current_runtime_sky_mode() -> i32 {
    LIVE_SKY_MODE.load(Ordering::Relaxed)
}

pub fn sun_config() -> SunConfig {
    let guard = STATE.read();
    guard.as_ref().map_or_else(SunConfig::default, |s| s.config)
}

pub fn set_sun_config(cfg: SunConfig) {
    let clean = cfg.sanitized();
    with_sun_state(|state| {
        let changed = state.config != clean;
        state.config = clean;
        ENGINE_SKY_CAPTURE_NEEDED.store(clean.enabled || clean.sync_numos, Ordering::Relaxed);
        if changed {
            if state.have_skydome {
                let mut rad = [0.0f32; 3];
                if sky_sun_radiance(&state.skydome_raw_rgb, clean.radiance_scale, &mut rad) {
                    state.skydome_radiance = rad;
                    publish_live_sun(Some(state.skydome_pose), rad, state.skydome_raw_rgb);
                }
            }
            state.have_sent = false;
            state.have_sent_numos = false;
            state.numos_time_cycle_disabled = false;
            state.numos_moon_init_sent = false;
            state.numos_atmo_sent = false;
            state.sent_weather = None;
            state.last_send = 0;
            state.live_status.enabled = clean.enabled;
            state.live_status.sync_numos = clean.sync_numos;
            log_msg!(
                "[V19-SUN] Live config updated: enabled={} syncNumos={} moon={} atmo={} weather={} fallback={} radianceScale={:.3} numosIntensityScale={:.3}\n",
                clean.enabled as i32,
                clean.sync_numos as i32,
                clean.sync_numos_moon as i32,
                clean.sync_numos_atmosphere as i32,
                clean.sync_numos_weather as i32,
                clean.enable_fallback as i32,
                clean.radiance_scale,
                clean.numos_intensity_scale
            );
        }
    });
}

pub fn sun_bridge_live_status() -> SunBridgeLiveStatus {
    let guard = STATE.read();
    guard
        .as_ref()
        .map_or_else(SunBridgeLiveStatus::default, |s| s.live_status)
}

pub fn set_sun_pose_for_test(pose: Option<SunPose>) {
    publish_live_sun(pose, [1.0, 1.0, 1.0], [1.0, 1.0, 1.0]);
    if pose.is_some() {
        LIVE_SKYDOME_TICK.store(unsafe { GetTickCount() }, Ordering::Relaxed);
        LIVE_SKYDOME_VALID.store(true, Ordering::Release);
    } else {
        LIVE_SKYDOME_VALID.store(false, Ordering::Release);
    }
}

pub fn remix_api_connected() -> bool {
    is_connected()
}

fn initialize_api(state: &mut SunState) -> bool {
    if !ensure_connected() {
        return false;
    }
    if !state.connected_logged {
        state.connected_logged = true;
        let caps = capabilities();
        log_msg!(
            "[V19-SUN] Verified Remix API connected (api={}.{}.{}, gta4Fork={}, setConfigLayer={})\n",
            caps.api_major,
            caps.api_minor,
            caps.api_patch,
            caps.is_gta4_fork as i32,
            if caps.needs_user_layer_prefix { "user_prefix" } else { "default" }
        );
    }
    true
}

fn format_number(x: f32) -> String {
    format!("{:.7}", x)
}

fn read_ini_f32(c_ini: &CString, key: &[u8], default_str: &[u8], default_val: f32) -> f32 {
    let mut buf = [0u8; 64];
    let len = unsafe {
        GetPrivateProfileStringA(
            b"Sun\0".as_ptr(),
            key.as_ptr(),
            default_str.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            c_ini.as_ptr() as *const u8,
        ) as usize
    };
    let s = std::str::from_utf8(&buf[..len.min(buf.len())])
        .unwrap_or("")
        .trim();
    let v = s.parse::<f32>().unwrap_or(default_val);
    if v.is_finite() { v } else { default_val }
}

/// Optional Remix Plus v2.0.0 helper: notifies the runtime via `rtx.skyProvider.worldChangeCount`
/// when a major scene/world reset occurs (e.g. device reset or teleport) ONLY when Numos
/// (`skyMode > 0`) is active. Skipped on GTA IV 1.8.0 (xoxor4d fork) where `rtx.skyProvider.*`
/// does not exist.
pub fn notify_world_change(generation: u32) {
    if is_connected() && !capabilities().is_gta4_fork && LIVE_SKY_MODE.load(Ordering::Relaxed) > 0 {
        let val = generation.to_string();
        let _ = set_config_variable("rtx.skyProvider.worldChangeCount", &val);
    }
}

pub fn configure_sun_bridge(ini: &str) {
    let Ok(c_ini) = CString::new(ini) else {
        return;
    };
    with_sun_state(|state| {
        let cfg = unsafe {
            let enabled = GetPrivateProfileIntA(
                b"Sun\0".as_ptr(),
                b"Enabled\0".as_ptr(),
                1,
                c_ini.as_ptr() as *const u8,
            ) != 0;
            // Support both `SyncNumos` (canonical) and `SyncNumosSky` alias; default enabled (1).
            let raw_sync_numos = GetPrivateProfileIntA(
                b"Sun\0".as_ptr(),
                b"SyncNumos\0".as_ptr(),
                -1,
                c_ini.as_ptr() as *const u8,
            );
            let sync_numos = if raw_sync_numos != u32::MAX {
                raw_sync_numos != 0
            } else {
                GetPrivateProfileIntA(
                    b"Sun\0".as_ptr(),
                    b"SyncNumosSky\0".as_ptr(),
                    1,
                    c_ini.as_ptr() as *const u8,
                ) != 0
            };
            let sync_numos_moon = GetPrivateProfileIntA(
                b"Sun\0".as_ptr(),
                b"SyncNumosMoon\0".as_ptr(),
                1,
                c_ini.as_ptr() as *const u8,
            ) != 0;
            let sync_numos_atmosphere = GetPrivateProfileIntA(
                b"Sun\0".as_ptr(),
                b"SyncNumosAtmosphere\0".as_ptr(),
                1,
                c_ini.as_ptr() as *const u8,
            ) != 0;
            let sync_numos_weather = GetPrivateProfileIntA(
                b"Sun\0".as_ptr(),
                b"SyncNumosWeather\0".as_ptr(),
                1,
                c_ini.as_ptr() as *const u8,
            ) != 0;
            let enable_fallback = GetPrivateProfileIntA(
                b"Sun\0".as_ptr(),
                b"EnableFallbackLight\0".as_ptr(),
                1,
                c_ini.as_ptr() as *const u8,
            ) != 0;
            let radiance_scale = read_ini_f32(&c_ini, b"RadianceScale\0", b"2.0\0", 2.0);
            let numos_intensity_scale =
                read_ini_f32(&c_ini, b"NumosSunIntensityScale\0", b"1.0\0", 1.0);
            SunConfig {
                enabled,
                sync_numos,
                sync_numos_moon,
                sync_numos_atmosphere,
                sync_numos_weather,
                enable_fallback,
                radiance_scale,
                numos_intensity_scale,
            }
            .sanitized()
        };
        state.config = cfg;
        ENGINE_SKY_CAPTURE_NEEDED.store(cfg.enabled || cfg.sync_numos, Ordering::Relaxed);
        state.have_sent = false;
        state.have_sent_numos = false;
        state.numos_time_cycle_disabled = false;
        state.numos_moon_init_sent = false;
        state.numos_atmo_sent = false;
        state.sent_weather = None;
        state.last_send = 0;
        state.live_status.enabled = cfg.enabled;
        state.live_status.sync_numos = cfg.sync_numos;
        log_msg!(
            "[V19-SUN] enabled={} syncNumos={} moon={} atmo={} weather={} fallback={} radianceScale={:.3} numosIntensityScale={:.3} (Original + Numos ToD sync)\n",
            cfg.enabled as i32,
            cfg.sync_numos as i32,
            cfg.sync_numos_moon as i32,
            cfg.sync_numos_atmosphere as i32,
            cfg.sync_numos_weather as i32,
            cfg.enable_fallback as i32,
            cfg.radiance_scale,
            cfg.numos_intensity_scale
        );
    });
}

pub unsafe fn observe_sky_sun(device: *mut IDirect3DDevice9, ps: u64, vs: u64) {
    if ps != 0x1559_FD7C_EBA2_424E || vs != 0x7213_F080_B725_08C8 {
        return;
    }
    with_sun_state(|state| {
        let mut light = [0.0f32; 4];
        // Read `ps c0..c6` in one contiguous call:
        // c0 = Cloud_UpperColour, c3 = SunColour, c4 = DecayColour, c5 = SkyParams, c6 = HorizonParams.
        let mut sky_consts = [0.0f32; 28];
        let mut world = [0.0f32; 16];
        if failed(dev_get_pixel_shader_constant_f(
            device,
            12,
            light.as_mut_ptr(),
            1,
        )) || failed(dev_get_pixel_shader_constant_f(
            device,
            0,
            sky_consts.as_mut_ptr(),
            7,
        )) || failed(dev_get_vertex_shader_constant_f(
            device,
            4,
            world.as_mut_ptr(),
            4,
        )) {
            return;
        }
        let mut value = SunPose::default();
        let mut radiance = [0.0f32; 3];
        let light3 = [light[0], light[1], light[2]];
        let color3 = [sky_consts[12], sky_consts[13], sky_consts[14]];
        let palette = SkydomePalette {
            cloud_rgb: [sky_consts[0], sky_consts[1], sky_consts[2]],
            decay_rgb: [sky_consts[16], sky_consts[17], sky_consts[18]],
            sky_rgb: [sky_consts[20], sky_consts[21], sky_consts[22]],
            horizon_rgb: [sky_consts[24], sky_consts[25], sky_consts[26]],
        };
        if recover_sky_sun(&light3, &world, &mut value)
            && sky_sun_radiance(&color3, state.config.radiance_scale, &mut radiance)
        {
            let now = GetTickCount();
            LIVE_SKYDOME_TICK.store(now, Ordering::Relaxed);
            LIVE_SKYDOME_VALID.store(true, Ordering::Release);
            publish_live_sun(Some(value), radiance, color3);
            if state.stale_reported {
                log_msg!("[V19-SUN] Sky samples resumed\n");
            }
            state.stale_reported = false;
            state.tod_fallback_logged = false;
            state.skydome_pose = value;
            state.skydome_raw_rgb = color3;
            state.skydome_radiance = radiance;
            state.skydome_palette = Some(palette);
            state.skydome_time = now;
            state.have_skydome = true;
        }
    });
}

fn disable_fallback_light_if_owned(state: &mut SunState, reason: &str) {
    if !state.owns_fallback && state.fallback_disabled_for_numos {
        return;
    }
    if initialize_api(state) && set_config_variable("rtx.fallbackLightMode", "0") {
        state.owns_fallback = false;
        state.fallback_disabled_for_numos = true;
        log_msg!("[V19-SUN] Original-sky fallback off ({})\n", reason);
    }
}

pub fn update_sun_bridge() {
    let mut need_nrc_reset = false;
    let mut need_atmo_resync = false;
    with_sun_state(|state| unsafe {
        if is_vanilla_passthrough_active() {
            state.live_status.sync_active = false;
            state.live_status.numos_active = false;
            state.live_status.vanilla_passthrough = true;
            return;
        }
        let now = GetTickCount();
        let mut sky = SkyReaderSnapshot::default();
        let read = if state.cached_snapshot_ok
            && now.wrapping_sub(state.cached_snapshot.tick) <= 60
        {
            sky = state.cached_snapshot;
            true
        } else {
            let ok = read_remix_sky_mode(&mut sky);
            state.cached_snapshot = sky;
            state.cached_snapshot_ok = ok;
            ok
        };
        let age = now.wrapping_sub(sky.tick);
        let mode = if read && sky.status == 1 {
            sky.sky_mode
        } else {
            -1
        };
        let rt_val = if read && sky.status == 1 && age <= 1500 {
            sky.rt_enabled
        } else {
            -1
        };
        if mode >= 0 {
            LIVE_SKY_MODE.store(mode, Ordering::Relaxed);
        }
        if rt_val >= 0 {
            LIVE_RT_ENABLED.store(rt_val, Ordering::Relaxed);
            if refresh_vanilla_flag() {
                state.live_status.rt_enabled = rt_val;
                state.live_status.vanilla_passthrough = true;
                state.live_status.sync_active = false;
                state.live_status.numos_active = false;
                return;
            }
        }
        let prev_mode = state.last_sky_mode;
        let switched_numos_to_original = prev_mode > 0 && mode == 0;
        let switched_original_to_numos = prev_mode == 0 && mode > 0;
        let mode_switched = mode != prev_mode && mode >= 0;
        if mode != state.last_sky_mode || sky.status != state.last_sky_status {
            if mode != state.last_sky_mode {
                log_msg!(
                    "[V19-SUN] runtime skyMode={} status={} (0=Original, >0=Numos; syncNumos={})\n",
                    mode,
                    sky.status,
                    state.config.sync_numos as i32
                );
                // Reset throttle timer `last_send = 0` so mode switches apply on the VERY FIRST frame
                // with zero 250 ms delay (fixes slow Original sky/sun restoration after leaving Numos).
                state.have_sent = false;
                state.have_sent_numos = false;
                state.numos_time_cycle_disabled = false;
                state.numos_moon_init_sent = false;
                state.numos_atmo_sent = false;
                state.fallback_disabled_for_numos = false;
                state.sent_weather = None;
                state.pending_weather = None;
                state.last_send = 0;
                if switched_numos_to_original {
                    need_nrc_reset = true;
                    need_atmo_resync = true;
                    log_msg!(
                        "[V19-SUN] Sky switched Numos -> Original: restoring fallback sun & flushing NRC history immediately\n"
                    );
                } else if switched_original_to_numos {
                    need_nrc_reset = true;
                    log_msg!(
                        "[V19-SUN] Sky switched Original -> Numos: syncing atmosphere & flushing NRC history immediately\n"
                    );
                }
            }
            state.last_sky_mode = mode;
            state.last_sky_status = sky.status;
        }

        // Hybrid TimeOfDay sun acquisition:
        // 1) Prefer Prototype's live skydome shader draw (`ps c12`/`c3` + `vs c4`) when fresh.
        // 2) Fall back seamlessly to `LightingManager::CollectFrameLights` primary `Directional`
        //    (`raw_type == 2`) + `Ambient` (`raw_type == 1`) lights whenever the vanilla skydome
        //    mesh is absent/hidden (e.g. Numos sky replacement, camera angle, cutscene).
        let skydome_fresh = state.have_skydome && now.wrapping_sub(state.skydome_time) <= 2000;
        let engine_sky = snapshot_engine_sky_light(2000);
        let ambient_rgb = engine_sky.and_then(|g| g.has_ambient.then_some(g.ambient_rgb));

        let mut active_source = SunSource::None;
        let mut active_pose = SunPose::default();
        let mut active_raw_rgb = [0.0f32; 3];
        let mut active_scaled_rad = [0.0f32; 3];
        let mut active_palette: Option<SkydomePalette> = None;

        if skydome_fresh {
            active_source = SunSource::Skydome;
            active_pose = state.skydome_pose;
            active_raw_rgb = state.skydome_raw_rgb;
            active_scaled_rad = state.skydome_radiance;
            active_palette = state.skydome_palette;
        } else if let Some(g) = engine_sky {
            if g.has_directional {
                let mut pose = SunPose::default();
                let mut rad = [0.0f32; 3];
                if sun_pose_from_ray(&g.dir_forward, &mut pose)
                    && sky_sun_radiance(&g.dir_color_rgb, state.config.radiance_scale, &mut rad)
                {
                    active_source = SunSource::EngineToD;
                    active_pose = pose;
                    active_raw_rgb = g.dir_color_rgb;
                    active_scaled_rad = rad;
                    // Keep `street_lamps`, `api_atmosphere`, and `visibility` fed with live ToD!
                    publish_live_sun(Some(pose), rad, g.dir_color_rgb);
                    if !state.tod_fallback_logged {
                        state.tod_fallback_logged = true;
                        log_msg!(
                            "[V19-SUN] Using LightingManager::CollectFrameLights Directional ToD source (elev={:.2} rot={:.2} shadow={})\n",
                            pose.elevation,
                            pose.rotation,
                            g.dir_is_shadow_caster as i32
                        );
                    }
                }
            }
        }

        if active_source != SunSource::None {
            state.last_valid_pose = active_pose;
            state.last_valid_raw_rgb = active_raw_rgb;
            state.last_valid_scaled_rad = active_scaled_rad;
            if active_palette.is_some() {
                state.last_valid_palette = active_palette;
            }
            state.have_last_valid = true;
        }

        let original = read && is_original_sky(sky.status, sky.sky_mode, age);
        let numos =
            read && is_numos_sky(sky.status, sky.sky_mode, age) && !capabilities().is_gta4_fork;

        // Refresh live status snapshot for overlay UI before early returns.
        state.live_status.sky_mode = mode;
        state.live_status.sky_reader_status = sky.status;
        state.live_status.rt_enabled = rt_val;
        state.live_status.vanilla_passthrough = false;
        state.live_status.enabled = state.config.enabled;
        state.live_status.sync_numos = state.config.sync_numos;
        state.live_status.source = active_source;
        state.live_status.updates = state.updates;
        state.live_status.numos_updates = state.numos_updates;
        if active_source != SunSource::None {
            state.live_status.elevation_deg = active_pose.elevation;
            state.live_status.rotation_deg = active_pose.rotation;
        }

        if !state.config.enabled {
            state.live_status.sync_active = false;
            state.live_status.numos_active = false;
            if state.owns_fallback {
                disable_fallback_light_if_owned(state, "Sun sync disabled");
            }
            return;
        }

        // === NUMOS PROCEDURAL SKY MODE (rtx.skyMode > 0 on Remix Plus 2.0+) ===
        if numos {
            // Always disable Original-sky fallback directional light so there is never a double sun.
            if state.owns_fallback
                || ((state.config.enable_fallback || state.config.sync_numos)
                    && !state.fallback_disabled_for_numos)
            {
                disable_fallback_light_if_owned(state, "Numos active");
            }

            if !state.config.sync_numos {
                state.live_status.sync_active = false;
                state.live_status.numos_active = false;
                return;
            }

            // If user switched Original -> Numos while paused in Remix menu (no fresh draw in last 2s),
            // immediately seed Numos from `last_valid_pose` so the sky matches right away.
            if active_source == SunSource::None {
                if mode_switched && state.have_last_valid {
                    active_source = SunSource::Skydome;
                    active_pose = state.last_valid_pose;
                    active_raw_rgb = state.last_valid_raw_rgb;
                    active_palette = state.last_valid_palette;
                } else {
                    state.live_status.numos_active = true;
                    state.live_status.sync_active = false;
                    if state.have_skydome && !state.stale_reported {
                        log_msg!(
                            "[V19-SUN-NUMOS] No live Skydome or EngineToD sun sample; holding last Numos atmosphere\n"
                        );
                        state.stale_reported = true;
                    }
                    return;
                }
            }

            state.live_status.numos_active = true;
            state.live_status.sync_active = true;

            if !mode_switched && state.last_send != 0 && now.wrapping_sub(state.last_send) < 250 {
                return;
            }

            let Some(params) = compute_numos_atmosphere_params_with_palette(
                &active_pose,
                active_raw_rgb,
                ambient_rgb,
                active_palette,
                state.config.numos_intensity_scale,
            ) else {
                return;
            };
            state.live_status.numos_elevation_deg = params.sun_elevation_deg;
            state.live_status.numos_intensity = params.sun_intensity;
            state.live_status.numos_moon_enabled = params.moon_enabled;
            state.live_status.numos_aerosol = params.aerosol_density;
            state.live_status.numos_weather = params.weather_id;

            let source_changed = active_source != state.last_source;
            let force_keepalive =
                mode_switched || state.last_send == 0 || now.wrapping_sub(state.last_send) >= 5000;

            let sun_dirty = !state.have_sent_numos
                || !state.numos_time_cycle_disabled
                || source_changed
                || force_keepalive
                || (params.sun_elevation_deg - state.sent_numos.sun_elevation_deg).abs() >= 0.05
                || angular_delta_deg(params.sun_rotation_deg, state.sent_numos.sun_rotation_deg)
                    >= 0.05
                || (params.sun_intensity - state.sent_numos.sun_intensity).abs() >= 0.01
                || (params.sun_illuminance[0] - state.sent_numos.sun_illuminance[0])
                    .abs()
                    .max((params.sun_illuminance[1] - state.sent_numos.sun_illuminance[1]).abs())
                    .max((params.sun_illuminance[2] - state.sent_numos.sun_illuminance[2]).abs())
                    >= 0.05;

            let moon_dirty = state.config.sync_numos_moon
                && (!state.numos_moon_init_sent
                    || force_keepalive
                    || params.moon_enabled != state.sent_numos.moon_enabled
                    || (params.moon_enabled
                        && ((params.moon_elevation_deg - state.sent_numos.moon_elevation_deg)
                            .abs()
                            >= 0.15
                            || angular_delta_deg(
                                params.moon_rotation_deg,
                                state.sent_numos.moon_rotation_deg,
                            ) >= 0.15
                            || (params.moon_color[0] - state.sent_numos.moon_color[0])
                                .abs()
                                .max((params.moon_color[1] - state.sent_numos.moon_color[1]).abs())
                                .max((params.moon_color[2] - state.sent_numos.moon_color[2]).abs())
                                >= 0.03)));

            let max3_delta = |a: [f32; 3], b: [f32; 3]| -> f32 {
                (a[0] - b[0])
                    .abs()
                    .max((a[1] - b[1]).abs())
                    .max((a[2] - b[2]).abs())
            };
            let atmo_dirty = state.config.sync_numos_atmosphere
                && (!state.numos_atmo_sent
                    || force_keepalive
                    || (params.aerosol_density - state.sent_numos.aerosol_density).abs() >= 0.04
                    || max3_delta(params.air_tint, state.sent_numos.air_tint) >= 0.02
                    || max3_delta(params.aerosol_tint, state.sent_numos.aerosol_tint) >= 0.02
                    || max3_delta(params.cloud_color, state.sent_numos.cloud_color) >= 0.02
                    || max3_delta(params.ground_albedo, state.sent_numos.ground_albedo) >= 0.015
                    || (params.sky_indirect_radiance_scale
                        - state.sent_numos.sky_indirect_radiance_scale)
                        .abs()
                        >= 0.02
                    || (params.sun_shadow_softness_deg - state.sent_numos.sun_shadow_softness_deg)
                        .abs()
                        >= 0.05);

            // 3-second stability hysteresis on `rtx.weather.gameWeather` so transient flashes never ping-pong presets.
            let mut weather_to_push: Option<&'static str> = None;
            if state.config.sync_numos_weather {
                if state.sent_weather.is_none() || mode_switched {
                    weather_to_push = Some(params.weather_id);
                    state.pending_weather = None;
                } else if state.sent_weather != Some(params.weather_id) {
                    if state.pending_weather != Some(params.weather_id) {
                        state.pending_weather = Some(params.weather_id);
                        state.pending_weather_since = now;
                    } else if now.wrapping_sub(state.pending_weather_since) >= 3000 {
                        weather_to_push = Some(params.weather_id);
                        state.pending_weather = None;
                    }
                } else {
                    state.pending_weather = None;
                }
            }

            if !sun_dirty && !moon_dirty && !atmo_dirty && weather_to_push.is_none() {
                return;
            }

            if !initialize_api(state) {
                return;
            }
            state.last_send = now;

            let mut ok = true;
            if !state.numos_time_cycle_disabled || force_keepalive {
                ok = set_config_variable("rtx.atmosphere.timeCycleEnable", "False") && ok;
            }
            if sun_dirty {
                let elev_str = format!("{:.4}", params.sun_elevation_deg);
                let rot_str = format!("{:.4}", params.sun_rotation_deg);
                let int_str = format!("{:.4}", params.sun_intensity);
                let illum_str = format!(
                    "{:.4}, {:.4}, {:.4}",
                    params.sun_illuminance[0],
                    params.sun_illuminance[1],
                    params.sun_illuminance[2]
                );
                ok = set_config_variable("rtx.atmosphere.sunElevation", &elev_str) && ok;
                ok = set_config_variable("rtx.atmosphere.sunRotation", &rot_str) && ok;
                ok = set_config_variable("rtx.atmosphere.sunIntensity", &int_str) && ok;
                ok = set_config_variable("rtx.atmosphere.sunIlluminance", &illum_str) && ok;
            }
            if moon_dirty {
                if !state.numos_moon_init_sent || force_keepalive {
                    let _ = set_config_variable("rtx.atmosphere.realMoonEnabled", "False");
                    let _ = set_config_variable("rtx.atmosphere.moon1.enabled", "False");
                    let diam_str = format!("{:.3}", params.moon_angular_diameter_deg);
                    let phase_str = format!("{:.3}", params.moon_phase);
                    let _ = set_config_variable("rtx.atmosphere.moon0.angularDiameter", &diam_str);
                    let _ = set_config_variable("rtx.atmosphere.moon0.phase", &phase_str);
                }
                let _ = set_config_variable(
                    "rtx.atmosphere.moon0.enabled",
                    if params.moon_enabled { "True" } else { "False" },
                );
                if params.moon_enabled {
                    let m_elev = format!("{:.3}", params.moon_elevation_deg);
                    let m_rot = format!("{:.3}", params.moon_rotation_deg);
                    let m_col = format!(
                        "{:.3}, {:.3}, {:.3}",
                        params.moon_color[0], params.moon_color[1], params.moon_color[2]
                    );
                    let _ = set_config_variable("rtx.atmosphere.moon0.elevation", &m_elev);
                    let _ = set_config_variable("rtx.atmosphere.moon0.rotation", &m_rot);
                    let _ = set_config_variable("rtx.atmosphere.moon0.color", &m_col);
                }
                state.numos_moon_init_sent = true;
            }
            if atmo_dirty {
                let aer_str = format!("{:.3}", params.aerosol_density);
                let air_tint_str = format!(
                    "{:.4}, {:.4}, {:.4}",
                    params.air_tint[0], params.air_tint[1], params.air_tint[2]
                );
                let aero_tint_str = format!(
                    "{:.4}, {:.4}, {:.4}",
                    params.aerosol_tint[0], params.aerosol_tint[1], params.aerosol_tint[2]
                );
                let cloud_col_str = format!(
                    "{:.4}, {:.4}, {:.4}",
                    params.cloud_color[0], params.cloud_color[1], params.cloud_color[2]
                );
                let gnd_str = format!(
                    "{:.4}, {:.4}, {:.4}",
                    params.ground_albedo[0], params.ground_albedo[1], params.ground_albedo[2]
                );
                let ind_str = format!("{:.3}", params.sky_indirect_radiance_scale);
                let soft_str = format!("{:.3}", params.sun_shadow_softness_deg);
                let _ = set_config_variable("rtx.atmosphere.aerosolDensity", &aer_str);
                let _ = set_config_variable("rtx.atmosphere.airTint", &air_tint_str);
                let _ = set_config_variable("rtx.atmosphere.aerosolTint", &aero_tint_str);
                let _ = set_config_variable("rtx.atmosphere.cloudColor", &cloud_col_str);
                let _ = set_config_variable("rtx.atmosphere.groundAlbedo", &gnd_str);
                let _ = set_config_variable("rtx.atmosphere.skyIndirectRadianceScale", &ind_str);
                let _ = set_config_variable("rtx.atmosphere.sunShadowSoftnessDeg", &soft_str);
                state.numos_atmo_sent = true;
            }
            if let Some(wid) = weather_to_push {
                if set_config_variable("rtx.weather.gameWeather", wid) {
                    if state.sent_weather != Some(wid) {
                        log_msg!(
                            "[V19-SUN-NUMOS] gameWeather={} (elev={:.1} aerosol={:.2} moon={})\n",
                            wid,
                            params.sun_elevation_deg,
                            params.aerosol_density,
                            params.moon_enabled as i32
                        );
                    }
                    state.sent_weather = Some(wid);
                }
            }

            if ok {
                state.sent_numos = params;
                state.have_sent_numos = true;
                state.numos_time_cycle_disabled = true;
                state.last_source = active_source;
                let u = state.numos_updates;
                state.numos_updates += 1;
                state.updates += 1;
                state.live_status.updates = state.updates;
                state.live_status.numos_updates = state.numos_updates;
                if u < 4 || source_changed || mode_switched || state.numos_updates % 120 == 0 {
                    let layer = if capabilities().needs_user_layer_prefix {
                        "user_prefix"
                    } else {
                        "default"
                    };
                    log_msg!(
                        "[V19-SUN-NUMOS] skyMode={} source={} elev={:.2} (raw={:.2}) rot={:.2} intensity={:.3} illuminance={:.2},{:.2},{:.2} airTint={:.2},{:.2},{:.2} aeroTint={:.2},{:.2},{:.2} cloud={:.2},{:.2},{:.2} moon={}({:.1}°) aerosol={:.2} weather={} timeCycle=False fallback=0 updates={} layer={}\n",
                        mode,
                        active_source.label(),
                        params.sun_elevation_deg,
                        active_pose.elevation,
                        params.sun_rotation_deg,
                        params.sun_intensity,
                        params.sun_illuminance[0],
                        params.sun_illuminance[1],
                        params.sun_illuminance[2],
                        params.air_tint[0],
                        params.air_tint[1],
                        params.air_tint[2],
                        params.aerosol_tint[0],
                        params.aerosol_tint[1],
                        params.aerosol_tint[2],
                        params.cloud_color[0],
                        params.cloud_color[1],
                        params.cloud_color[2],
                        params.moon_enabled as i32,
                        params.moon_elevation_deg,
                        params.aerosol_density,
                        params.weather_id,
                        state.numos_updates,
                        layer
                    );
                }
            } else {
                let f = state.send_failures;
                state.send_failures = state.send_failures.saturating_add(1);
                if f < 4 || state.send_failures % 60 == 0 {
                    let layer = if capabilities().needs_user_layer_prefix {
                        "user_prefix"
                    } else {
                        "default"
                    };
                    log_msg!(
                        "[V19-SUN-NUMOS] Failed to push Numos atmosphere config to Remix API (layer={} failures={})\n",
                        layer,
                        state.send_failures
                    );
                }
            }
            return;
        }

        // === UNKNOWN / WAITING SKY MODE ===
        if !original {
            state.live_status.sync_active = false;
            state.live_status.numos_active = false;
            if state.owns_fallback && mode > 0 {
                disable_fallback_light_if_owned(state, "Non-original sky mode");
            }
            return;
        }

        // === ORIGINAL SKYBOX MODE (rtx.skyMode == 0) ===
        state.live_status.numos_active = false;
        state.fallback_disabled_for_numos = false;

        // Instant restore when switching Numos -> Original even if the user paused inside Remix UI
        // (no fresh skydome draw in the last 2s): re-enable fallback sun immediately from cached pose!
        if active_source == SunSource::None {
            if (switched_numos_to_original || !state.have_sent) && state.have_last_valid {
                active_source = SunSource::Skydome;
                active_pose = state.last_valid_pose;
                active_scaled_rad = state.last_valid_scaled_rad;
            } else if switched_numos_to_original && state.config.enable_fallback {
                if initialize_api(state) {
                    let _ = set_config_variable("rtx.fallbackLightType", "0");
                    if set_config_variable("rtx.fallbackLightMode", "2") {
                        state.owns_fallback = true;
                    }
                }
                state.live_status.sync_active = false;
                return;
            } else {
                state.live_status.sync_active = false;
                if state.have_skydome && !state.stale_reported {
                    log_msg!("[V19-SUN] No sky draw for 2s; holding last original-sky light (cutscene/interior/loading)\n");
                    state.stale_reported = true;
                }
                return;
            }
        }
        state.live_status.sync_active = true;
        if !mode_switched && state.last_send != 0 && now.wrapping_sub(state.last_send) < 250 {
            return;
        }
        if state.have_sent && !mode_switched {
            let mut difference = 0.0f32;
            for i in 0..3 {
                difference += (active_pose.ray[i] - state.sent.ray[i]).abs()
                    + (active_scaled_rad[i] - state.sent_radiance[i]).abs();
            }
            if difference < 0.0001 && now.wrapping_sub(state.last_send) < 5000 {
                return;
            }
        }
        if !initialize_api(state) {
            return;
        }
        state.last_send = now;
        let dir_str = format!(
            "{}, {}, {}",
            format_number(active_pose.ray[0]),
            format_number(active_pose.ray[1]),
            format_number(active_pose.ray[2])
        );
        let rad_str = format!(
            "{}, {}, {}",
            format_number(active_scaled_rad[0]),
            format_number(active_scaled_rad[1]),
            format_number(active_scaled_rad[2])
        );
        let mut ok = set_config_variable("rtx.fallbackLightDirection", &dir_str);
        ok = set_config_variable("rtx.fallbackLightRadiance", &rad_str) && ok;
        if state.config.enable_fallback {
            ok = set_config_variable("rtx.fallbackLightType", "0") && ok;
            let active = set_config_variable("rtx.fallbackLightMode", "2");
            state.owns_fallback = state.owns_fallback || active;
            ok = active && ok;
        }
        if ok {
            state.sent = active_pose;
            state.sent_radiance = active_scaled_rad;
            state.have_sent = true;
            state.last_source = active_source;
            let u = state.updates;
            state.updates += 1;
            state.live_status.updates = state.updates;
            if u < 4 || mode_switched || state.updates % 120 == 0 {
                let layer = if capabilities().needs_user_layer_prefix {
                    "user_prefix"
                } else {
                    "default"
                };
                log_msg!(
                    "[V19-SUN] direction={:.6},{:.6},{:.6} radiance={:.4},{:.4},{:.4} source={} updates={} layer={}\n",
                    active_pose.ray[0],
                    active_pose.ray[1],
                    active_pose.ray[2],
                    active_scaled_rad[0],
                    active_scaled_rad[1],
                    active_scaled_rad[2],
                    active_source.label(),
                    state.updates,
                    layer
                );
            }
        } else {
            let f = state.send_failures;
            state.send_failures = state.send_failures.saturating_add(1);
            if f < 4 || state.send_failures % 60 == 0 {
                let layer = if capabilities().needs_user_layer_prefix {
                    "user_prefix"
                } else {
                    "default"
                };
                log_msg!(
                    "[V19-SUN] Failed to push fallback sun config to Remix API (layer={} failures={})\n",
                    layer,
                    state.send_failures
                );
            }
        }
    });
    if need_atmo_resync {
        force_atmosphere_resync();
    }
    if need_nrc_reset {
        request_nrc_history_reset();
    }
}

pub fn reset_sun_observation() {
    with_sun_state(|state| {
        state.have_skydome = false;
        state.skydome_palette = None;
        state.have_sent = false;
        state.have_sent_numos = false;
        state.numos_time_cycle_disabled = false;
        state.numos_moon_init_sent = false;
        state.numos_atmo_sent = false;
        state.sent_weather = None;
        state.pending_weather = None;
        state.last_send = 0;
        state.stale_reported = false;
        state.tod_fallback_logged = false;
        state.last_source = SunSource::None;
        state.live_status.source = SunSource::None;
        state.live_status.sync_active = false;
    });
    LIVE_SKYDOME_VALID.store(false, Ordering::Release);
    publish_live_sun(None, [0.0; 3], [0.0; 3]);
    clear_engine_sky_light();
}
