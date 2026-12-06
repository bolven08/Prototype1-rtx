// Pure policy module for V58 Remix API 1.0.0 integration:
// - `[RemixApi]` INI configuration and sanitization (hot-reloadable via F9)
// - Camera cut detection (teleport, rotation flip, FOV jump, menu/loading resume)
// - Atmosphere & ColorGrade dirty-checking (epsilon-gated IPC)

use crate::policy::static_ffp_policy::{parse_vs_hash_list, MAX_STATIC_FFP_EXCLUDES};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RemixApiConfig {
    // Category master switches (independent D3D9 fallback when disabled)
    pub api_camera_enabled: bool,
    pub api_camera_cut_enabled: bool,
    pub api_lights_enabled: bool,
    pub api_atmosphere_enabled: bool,
    // V60 Stage 0: D3D9 FFP Static Bypass (`SetVertexShader(NULL)` + `SetPixelShader(NULL)`
    // on verified opaque static geometry — default OFF for clean A/B benchmarking)
    pub static_ffp_bypass: bool,
    pub static_ffp_exclude_vs: [u64; MAX_STATIC_FFP_EXCLUDES],
    pub static_ffp_exclude_vs_count: u8,
    // Reserved for Phase 2 (default disabled)
    pub api_water_enabled: bool,
    pub api_static_world_enabled: bool,

    // Camera cut detection thresholds
    pub camera_cut_teleport_meters: f32,
    pub camera_cut_angle_degrees: f32,
    pub camera_cut_fov_delta_degrees: f32,
    pub camera_cut_menu_idle_frames: u32,

    // Direct engine lights tuning & Smart 360° budgeting
    pub lights_max_count: u32,
    pub lights_radius: f32,
    pub rear_lights_radius: f32,
    pub point_light_intensity_scale: f32,
    pub spot_light_intensity_scale: f32,
    pub lights_min_radius: f32,
    pub lights_suppress_native_point_pass: bool,
    pub lights_split_vehicle_headlights: bool,
    pub lights_vehicle_headlight_half_spacing: f32,
    // Surgical filter for Prototype's static floating road-center ambient fill Point spheres
    pub lights_filter_road_fill: bool,
    pub lights_road_fill_min_range: f32,
    pub lights_road_fill_max_saturation: f32,
    // Lightweight per-type overrides
    pub point_light_radius_scale: f32,
    pub spot_light_radius_scale: f32,
    pub point_light_color_scale: [f32; 3],
    pub spot_light_color_scale: [f32; 3],
    pub dynamic_light_intensity_scale: f32,
    pub dynamic_light_radius_scale: f32,
    pub light_volumetric_scale: f32,

    // Atmosphere & ColorGrade sync tuning
    pub atmosphere_sync_fog: bool,
    pub atmosphere_sync_color_grade: bool,
    pub atmosphere_sync_game_values: bool,
    pub atmosphere_dirty_epsilon: f32,
    pub atmosphere_fog_color_strength: f32,
    pub atmosphere_grade_strength: f32,
}

impl Default for RemixApiConfig {
    fn default() -> Self {
        Self {
            api_camera_enabled: true,
            api_camera_cut_enabled: true,
            api_lights_enabled: true,
            api_atmosphere_enabled: true,
            static_ffp_bypass: false,
            static_ffp_exclude_vs: [0u64; MAX_STATIC_FFP_EXCLUDES],
            static_ffp_exclude_vs_count: 0,
            api_water_enabled: false,
            api_static_world_enabled: false,
            camera_cut_teleport_meters: 25.0,
            camera_cut_angle_degrees: 70.0,
            camera_cut_fov_delta_degrees: 12.0,
            camera_cut_menu_idle_frames: 3,
            lights_max_count: 96,
            lights_radius: 140.0,
            rear_lights_radius: 75.0,
            point_light_intensity_scale: 1.0,
            spot_light_intensity_scale: 1.35,
            lights_min_radius: 0.08,
            lights_suppress_native_point_pass: true,
            lights_split_vehicle_headlights: true,
            lights_vehicle_headlight_half_spacing: 0.72,
            lights_filter_road_fill: true,
            lights_road_fill_min_range: 25.0,
            lights_road_fill_max_saturation: 0.60,
            point_light_radius_scale: 1.0,
            spot_light_radius_scale: 1.0,
            point_light_color_scale: [1.0, 1.0, 1.0],
            spot_light_color_scale: [1.0, 1.0, 1.0],
            dynamic_light_intensity_scale: 1.15,
            dynamic_light_radius_scale: 1.0,
            light_volumetric_scale: 1.0,
            atmosphere_sync_fog: true,
            atmosphere_sync_color_grade: true,
            atmosphere_sync_game_values: true,
            atmosphere_dirty_epsilon: 0.01,
            atmosphere_fog_color_strength: 1.0,
            atmosphere_grade_strength: 0.2,
        }
    }
}

impl RemixApiConfig {
    pub fn sanitized(mut self) -> Self {
        self.camera_cut_teleport_meters =
            sanitize_f32(self.camera_cut_teleport_meters, 25.0, 2.0, 500.0);
        self.camera_cut_angle_degrees =
            sanitize_f32(self.camera_cut_angle_degrees, 70.0, 15.0, 179.0);
        self.camera_cut_fov_delta_degrees =
            sanitize_f32(self.camera_cut_fov_delta_degrees, 12.0, 2.0, 90.0);
        self.camera_cut_menu_idle_frames = self.camera_cut_menu_idle_frames.clamp(1, 120);

        self.lights_max_count = self.lights_max_count.clamp(0, 512);
        self.lights_radius = sanitize_f32(self.lights_radius, 140.0, 10.0, 1000.0);
        self.rear_lights_radius = sanitize_f32(self.rear_lights_radius, 75.0, 0.0, 1000.0);
        self.point_light_intensity_scale =
            sanitize_f32(self.point_light_intensity_scale, 1.0, 0.0, 100.0);
        self.spot_light_intensity_scale =
            sanitize_f32(self.spot_light_intensity_scale, 1.35, 0.0, 100.0);
        self.lights_min_radius = sanitize_f32(self.lights_min_radius, 0.08, 0.01, 2.0);
        self.lights_vehicle_headlight_half_spacing =
            sanitize_f32(self.lights_vehicle_headlight_half_spacing, 0.72, 0.15, 2.5);
        self.lights_road_fill_min_range =
            sanitize_f32(self.lights_road_fill_min_range, 25.0, 4.0, 80.0);
        self.lights_road_fill_max_saturation =
            sanitize_f32(self.lights_road_fill_max_saturation, 0.60, 0.02, 0.90);
        self.point_light_radius_scale =
            sanitize_f32(self.point_light_radius_scale, 1.0, 0.05, 10.0);
        self.spot_light_radius_scale = sanitize_f32(self.spot_light_radius_scale, 1.0, 0.05, 10.0);
        for c in &mut self.point_light_color_scale {
            *c = sanitize_f32(*c, 1.0, 0.0, 4.0);
        }
        for c in &mut self.spot_light_color_scale {
            *c = sanitize_f32(*c, 1.0, 0.0, 4.0);
        }
        self.dynamic_light_intensity_scale =
            sanitize_f32(self.dynamic_light_intensity_scale, 1.15, 0.0, 100.0);
        self.dynamic_light_radius_scale =
            sanitize_f32(self.dynamic_light_radius_scale, 1.0, 0.05, 10.0);
        self.light_volumetric_scale = sanitize_f32(self.light_volumetric_scale, 1.0, 0.0, 10.0);

        self.atmosphere_dirty_epsilon =
            sanitize_f32(self.atmosphere_dirty_epsilon, 0.01, 0.0005, 0.5);
        self.atmosphere_fog_color_strength =
            sanitize_f32(self.atmosphere_fog_color_strength, 1.0, 0.0, 2.0);
        self.atmosphere_grade_strength =
            sanitize_f32(self.atmosphere_grade_strength, 0.2, 0.0, 1.0);
        self
    }
}

#[inline]
fn sanitize_f32(val: f32, default: f32, min: f32, max: f32) -> f32 {
    if val.is_finite() {
        val.clamp(min, max)
    } else {
        default
    }
}

fn parse_bool(val: &str, default: bool) -> bool {
    let trimmed = val.trim();
    if trimmed.eq_ignore_ascii_case("true")
        || trimmed.eq_ignore_ascii_case("yes")
        || trimmed.eq_ignore_ascii_case("on")
    {
        return true;
    }
    if trimmed.eq_ignore_ascii_case("false")
        || trimmed.eq_ignore_ascii_case("no")
        || trimmed.eq_ignore_ascii_case("off")
    {
        return false;
    }
    match trimmed.parse::<i32>() {
        Ok(v) => v != 0,
        Err(_) => default,
    }
}

fn parse_rgb3(val: &str, default: [f32; 3]) -> [f32; 3] {
    let parts: Vec<&str> = val
        .split(|c: char| c == ',' || c == ';' || c.is_ascii_whitespace())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() < 3 {
        return default;
    }
    let r = parts[0].parse::<f32>().ok().filter(|v| v.is_finite());
    let g = parts[1].parse::<f32>().ok().filter(|v| v.is_finite());
    let b = parts[2].parse::<f32>().ok().filter(|v| v.is_finite());
    match (r, g, b) {
        (Some(r), Some(g), Some(b)) => [r, g, b],
        _ => default,
    }
}

/// Pure INI parser for the `[RemixApi]` section. Ignores unrelated sections, comments, and
/// whitespace; clamps and sanitizes every numeric value.
pub fn parse_remix_api_ini(ini_text: &str) -> RemixApiConfig {
    let mut cfg = RemixApiConfig::default();
    let mut in_section = false;
    for raw_line in ini_text.lines() {
        let line = raw_line
            .split(';')
            .next()
            .unwrap_or("")
            .split('#')
            .next()
            .unwrap_or("")
            .trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let sec = line[1..line.len() - 1].trim();
            in_section = sec.eq_ignore_ascii_case("RemixApi");
            continue;
        }
        if !in_section {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if key.eq_ignore_ascii_case("ApiCameraEnabled") {
            cfg.api_camera_enabled = parse_bool(val, cfg.api_camera_enabled);
        } else if key.eq_ignore_ascii_case("ApiCameraCutEnabled") {
            cfg.api_camera_cut_enabled = parse_bool(val, cfg.api_camera_cut_enabled);
        } else if key.eq_ignore_ascii_case("ApiLightsEnabled") {
            cfg.api_lights_enabled = parse_bool(val, cfg.api_lights_enabled);
        } else if key.eq_ignore_ascii_case("ApiAtmosphereEnabled") {
            cfg.api_atmosphere_enabled = parse_bool(val, cfg.api_atmosphere_enabled);
        } else if key.eq_ignore_ascii_case("StaticFfpBypass") {
            cfg.static_ffp_bypass = parse_bool(val, cfg.static_ffp_bypass);
        } else if key.eq_ignore_ascii_case("StaticFfpExcludeVs") {
            let (hashes, cnt) = parse_vs_hash_list(val);
            cfg.static_ffp_exclude_vs = hashes;
            cfg.static_ffp_exclude_vs_count = cnt;
        } else if key.eq_ignore_ascii_case("ApiWaterEnabled") {
            cfg.api_water_enabled = parse_bool(val, cfg.api_water_enabled);
        } else if key.eq_ignore_ascii_case("ApiStaticWorldEnabled") {
            cfg.api_static_world_enabled = parse_bool(val, cfg.api_static_world_enabled);
        } else if key.eq_ignore_ascii_case("ApiCameraCutTeleportMeters") {
            if let Ok(x) = val.parse::<f32>() {
                cfg.camera_cut_teleport_meters = x;
            }
        } else if key.eq_ignore_ascii_case("ApiCameraCutAngleDegrees") {
            if let Ok(x) = val.parse::<f32>() {
                cfg.camera_cut_angle_degrees = x;
            }
        } else if key.eq_ignore_ascii_case("ApiCameraCutFovDeltaDegrees") {
            if let Ok(x) = val.parse::<f32>() {
                cfg.camera_cut_fov_delta_degrees = x;
            }
        } else if key.eq_ignore_ascii_case("ApiCameraCutMenuIdleFrames") {
            if let Ok(x) = val.parse::<u32>() {
                cfg.camera_cut_menu_idle_frames = x;
            }
        } else if key.eq_ignore_ascii_case("ApiLightsMaxCount") {
            if let Ok(x) = val.parse::<u32>() {
                cfg.lights_max_count = x;
            }
        } else if key.eq_ignore_ascii_case("ApiLightsRadius") {
            if let Ok(x) = val.parse::<f32>() {
                cfg.lights_radius = x;
            }
        } else if key.eq_ignore_ascii_case("ApiRearLightsRadius") {
            if let Ok(x) = val.parse::<f32>() {
                cfg.rear_lights_radius = x;
            }
        } else if key.eq_ignore_ascii_case("ApiPointLightIntensityScale") {
            if let Ok(x) = val.parse::<f32>() {
                cfg.point_light_intensity_scale = x;
            }
        } else if key.eq_ignore_ascii_case("ApiSpotLightIntensityScale") {
            if let Ok(x) = val.parse::<f32>() {
                cfg.spot_light_intensity_scale = x;
            }
        } else if key.eq_ignore_ascii_case("ApiLightsMinRadius") {
            if let Ok(x) = val.parse::<f32>() {
                cfg.lights_min_radius = x;
            }
        } else if key.eq_ignore_ascii_case("ApiLightsSuppressNativePointPass") {
            cfg.lights_suppress_native_point_pass =
                parse_bool(val, cfg.lights_suppress_native_point_pass);
        } else if key.eq_ignore_ascii_case("ApiLightsSplitVehicleHeadlights") {
            cfg.lights_split_vehicle_headlights =
                parse_bool(val, cfg.lights_split_vehicle_headlights);
        } else if key.eq_ignore_ascii_case("ApiLightsVehicleHeadlightHalfSpacing") {
            if let Ok(x) = val.parse::<f32>() {
                cfg.lights_vehicle_headlight_half_spacing = x;
            }
        } else if key.eq_ignore_ascii_case("ApiLightsFilterRoadFill")
            || key.eq_ignore_ascii_case("ApiLightsFilterRoadFillPoints")
        {
            cfg.lights_filter_road_fill = parse_bool(val, cfg.lights_filter_road_fill);
        } else if key.eq_ignore_ascii_case("ApiLightsRoadFillMinRange") {
            if let Ok(x) = val.parse::<f32>() {
                cfg.lights_road_fill_min_range = x;
            }
        } else if key.eq_ignore_ascii_case("ApiLightsRoadFillMaxSaturation")
            || key.eq_ignore_ascii_case("ApiLightsRoadFillMaxSat")
        {
            if let Ok(x) = val.parse::<f32>() {
                cfg.lights_road_fill_max_saturation = x;
            }
        } else if key.eq_ignore_ascii_case("ApiPointLightRadiusScale") {
            if let Ok(x) = val.parse::<f32>() {
                cfg.point_light_radius_scale = x;
            }
        } else if key.eq_ignore_ascii_case("ApiSpotLightRadiusScale") {
            if let Ok(x) = val.parse::<f32>() {
                cfg.spot_light_radius_scale = x;
            }
        } else if key.eq_ignore_ascii_case("ApiPointLightColorScale") {
            cfg.point_light_color_scale = parse_rgb3(val, cfg.point_light_color_scale);
        } else if key.eq_ignore_ascii_case("ApiSpotLightColorScale") {
            cfg.spot_light_color_scale = parse_rgb3(val, cfg.spot_light_color_scale);
        } else if key.eq_ignore_ascii_case("ApiDynamicLightIntensityScale") {
            if let Ok(x) = val.parse::<f32>() {
                cfg.dynamic_light_intensity_scale = x;
            }
        } else if key.eq_ignore_ascii_case("ApiDynamicLightRadiusScale") {
            if let Ok(x) = val.parse::<f32>() {
                cfg.dynamic_light_radius_scale = x;
            }
        } else if key.eq_ignore_ascii_case("ApiLightVolumetricScale") {
            if let Ok(x) = val.parse::<f32>() {
                cfg.light_volumetric_scale = x;
            }
        } else if key.eq_ignore_ascii_case("ApiAtmosphereSyncFog") {
            cfg.atmosphere_sync_fog = parse_bool(val, cfg.atmosphere_sync_fog);
        } else if key.eq_ignore_ascii_case("ApiAtmosphereSyncColorGrade") {
            cfg.atmosphere_sync_color_grade = parse_bool(val, cfg.atmosphere_sync_color_grade);
        } else if key.eq_ignore_ascii_case("ApiAtmosphereSyncGameValues") {
            cfg.atmosphere_sync_game_values = parse_bool(val, cfg.atmosphere_sync_game_values);
        } else if key.eq_ignore_ascii_case("ApiAtmosphereDirtyEpsilon") {
            if let Ok(x) = val.parse::<f32>() {
                cfg.atmosphere_dirty_epsilon = x;
            }
        } else if key.eq_ignore_ascii_case("ApiAtmosphereFogColorStrength") {
            if let Ok(x) = val.parse::<f32>() {
                cfg.atmosphere_fog_color_strength = x;
            }
        } else if key.eq_ignore_ascii_case("ApiAtmosphereGradeStrength") {
            if let Ok(x) = val.parse::<f32>() {
                cfg.atmosphere_grade_strength = x;
            }
        }
    }
    cfg.sanitized()
}

// ============================================================================
// Camera Cut Detection (pure state machine)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraCutReason {
    Teleport,
    RotationFlip,
    FovJump,
    MenuResume,
    DeviceReset,
}

#[derive(Clone, Copy, Debug)]
pub struct CameraCutSample {
    pub in_world: bool,
    pub eye: [f32; 3],
    pub forward: [f32; 3],
    pub fov_y_deg: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CameraCutDetector {
    has_prev: bool,
    prev_eye: [f32; 3],
    prev_forward: [f32; 3],
    prev_fov_y_deg: f32,
    non_world_streak: u32,
    pending_reset: bool,
}

impl CameraCutDetector {
    pub const fn new() -> Self {
        Self {
            has_prev: false,
            prev_eye: [0.0; 3],
            prev_forward: [0.0, 0.0, 1.0],
            prev_fov_y_deg: 60.0,
            non_world_streak: 0,
            pending_reset: false,
        }
    }

    pub fn notify_device_reset(&mut self) {
        self.has_prev = false;
        self.non_world_streak = 0;
        self.pending_reset = true;
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Evaluates the current frame's camera sample against the previous valid world frame.
    /// Returns `Some(CameraCutReason)` only on a genuine discontinuity (never on normal gameplay
    /// movement, sprinting, gliding, or smooth camera turning).
    pub fn evaluate(
        &mut self,
        sample: &CameraCutSample,
        cfg: &RemixApiConfig,
    ) -> Option<CameraCutReason> {
        if !sample.in_world {
            self.non_world_streak = self.non_world_streak.saturating_add(1);
            return None;
        }
        if !is_vec3_finite(&sample.eye)
            || !is_vec3_finite(&sample.forward)
            || !sample.fov_y_deg.is_finite()
            || !(1.0..=179.0).contains(&sample.fov_y_deg)
        {
            return None;
        }
        let fwd_len = vec3_len(&sample.forward);
        if fwd_len < 1e-4 {
            return None;
        }
        let fwd = [
            sample.forward[0] / fwd_len,
            sample.forward[1] / fwd_len,
            sample.forward[2] / fwd_len,
        ];

        let mut reason = None;
        if self.pending_reset {
            self.pending_reset = false;
            reason = Some(CameraCutReason::DeviceReset);
        } else if self.non_world_streak >= cfg.camera_cut_menu_idle_frames.max(1) {
            reason = Some(CameraCutReason::MenuResume);
        } else if self.has_prev {
            let dx = sample.eye[0] - self.prev_eye[0];
            let dy = sample.eye[1] - self.prev_eye[1];
            let dz = sample.eye[2] - self.prev_eye[2];
            let dist_sq = dx * dx + dy * dy + dz * dz;
            let tele = cfg.camera_cut_teleport_meters;
            if dist_sq > tele * tele {
                reason = Some(CameraCutReason::Teleport);
            } else {
                let dot = (fwd[0] * self.prev_forward[0]
                    + fwd[1] * self.prev_forward[1]
                    + fwd[2] * self.prev_forward[2])
                    .clamp(-1.0, 1.0);
                let angle_deg = dot.acos().to_degrees();
                if angle_deg > cfg.camera_cut_angle_degrees {
                    reason = Some(CameraCutReason::RotationFlip);
                } else if (sample.fov_y_deg - self.prev_fov_y_deg).abs()
                    > cfg.camera_cut_fov_delta_degrees
                {
                    reason = Some(CameraCutReason::FovJump);
                }
            }
        }

        self.has_prev = true;
        self.prev_eye = sample.eye;
        self.prev_forward = fwd;
        self.prev_fov_y_deg = sample.fov_y_deg;
        self.non_world_streak = 0;
        reason
    }
}

#[inline]
fn is_vec3_finite(v: &[f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

#[inline]
fn vec3_len(v: &[f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

// ============================================================================
// Atmosphere & Color Grade Dirty-Checking Policy
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtmosphereSample {
    pub in_world: bool,
    /// `0` = original game sky, `> 0` = NUMOS / external sky provider (do not override sky/fog!).
    pub sky_mode: i32,
    pub fog_enabled: bool,
    pub fog_color_rgb: [f32; 3],
    pub fog_start: f32,
    pub fog_end: f32,
    pub fog_density: f32,
    pub sun_valid: bool,
    pub sun_elevation_deg: f32,
    pub sun_radiance_rgb: [f32; 3],
}

impl Default for AtmosphereSample {
    fn default() -> Self {
        Self {
            in_world: false,
            sky_mode: 0,
            fog_enabled: false,
            fog_color_rgb: [0.5, 0.5, 0.5],
            fog_start: 50.0,
            fog_end: 500.0,
            fog_density: 0.0,
            sun_valid: false,
            sun_elevation_deg: 45.0,
            sun_radiance_rgb: [1.0, 1.0, 1.0],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorGradeValues {
    pub balance: [f32; 3],
    pub saturation: f32,
    pub contrast: f32,
    pub anchor: f32,
    pub shoulder: f32,
}

impl Default for ColorGradeValues {
    fn default() -> Self {
        Self::neutral()
    }
}

impl ColorGradeValues {
    pub const fn neutral() -> Self {
        Self {
            balance: [1.0, 1.0, 1.0],
            saturation: 1.0,
            contrast: 1.0,
            anchor: 0.18,
            shoulder: 0.0,
        }
    }

    pub fn max_delta(&self, other: &Self) -> f32 {
        let mut m = 0.0f32;
        for i in 0..3 {
            m = m.max((self.balance[i] - other.balance[i]).abs());
        }
        m = m.max((self.saturation - other.saturation).abs());
        m = m.max((self.contrast - other.contrast).abs());
        m = m.max((self.anchor - other.anchor).abs());
        m = m.max((self.shoulder - other.shoulder).abs());
        m
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AtmosphereDiff {
    pub volumetric_transmittance: Option<[f32; 3]>,
    pub color_grade: Option<ColorGradeValues>,
    pub game_values: Vec<(&'static str, String)>,
}

impl AtmosphereDiff {
    pub fn is_empty(&self) -> bool {
        self.volumetric_transmittance.is_none()
            && self.color_grade.is_none()
            && self.game_values.is_empty()
    }

    pub fn update_count(&self) -> u32 {
        (self.volumetric_transmittance.is_some() as u32)
            + (self.color_grade.is_some() as u32)
            + (self.game_values.len() as u32)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AtmosphereSyncPolicy {
    has_transmittance: bool,
    last_transmittance: [f32; 3],
    has_grade: bool,
    last_grade: ColorGradeValues,
    has_in_world: bool,
    last_in_world: bool,
    has_sun_elev: bool,
    last_sun_elev: f32,
    has_fog_density: bool,
    last_fog_density: f32,
}

impl AtmosphereSyncPolicy {
    pub const fn new() -> Self {
        Self {
            has_transmittance: false,
            last_transmittance: [1.0, 1.0, 1.0],
            has_grade: false,
            last_grade: ColorGradeValues::neutral(),
            has_in_world: false,
            last_in_world: false,
            has_sun_elev: false,
            last_sun_elev: 0.0,
            has_fog_density: false,
            last_fog_density: 0.0,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Computes minimal epsilon-gated IPC updates from the current game atmosphere sample.
    /// Guarantees:
    /// - Never emits NUMOS/fog config overrides when `sample.sky_mode > 0`.
    /// - Returns an empty diff when no value changed beyond `cfg.atmosphere_dirty_epsilon`.
    /// - Resets color grade cleanly back to neutral when leaving world gameplay.
    pub fn compute_diff(
        &mut self,
        sample: &AtmosphereSample,
        cfg: &RemixApiConfig,
    ) -> AtmosphereDiff {
        let mut diff = AtmosphereDiff::default();
        let eps = cfg.atmosphere_dirty_epsilon.max(1e-4);

        // 1. Game values (lightweight state for Remix Graph / diagnostics, always safe with NUMOS)
        if cfg.atmosphere_sync_game_values {
            if !self.has_in_world || self.last_in_world != sample.in_world {
                self.has_in_world = true;
                self.last_in_world = sample.in_world;
                diff.game_values.push((
                    "__proto.in_world",
                    if sample.in_world { "1" } else { "0" }.to_string(),
                ));
            }
            if sample.in_world && sample.sun_valid && sample.sun_elevation_deg.is_finite() {
                let elev = sample.sun_elevation_deg.clamp(-90.0, 90.0);
                // 0.5 deg floor avoids constant IPC jitter from micro camera/shader noise.
                let elev_eps = (eps * 50.0).max(0.25);
                if !self.has_sun_elev || (elev - self.last_sun_elev).abs() >= elev_eps {
                    self.has_sun_elev = true;
                    self.last_sun_elev = elev;
                    diff.game_values
                        .push(("__proto.sun_elevation", format!("{elev:.2}")));
                }
            }
            let effective_density = compute_effective_fog_density(sample);
            if !self.has_fog_density || (effective_density - self.last_fog_density).abs() >= eps {
                self.has_fog_density = true;
                self.last_fog_density = effective_density;
                diff.game_values
                    .push(("__proto.fog_density", format!("{effective_density:.4}")));
            }
        }

        // 2. Volumetric fog transmittance tint (ORIGINAL SKY ONLY: sky_mode == 0 -> NUMOS untouched!)
        if cfg.atmosphere_sync_fog && sample.in_world && sample.sky_mode == 0 && sample.fog_enabled {
            let s = cfg.atmosphere_fog_color_strength.clamp(0.0, 2.0);
            if s > 0.0 && is_vec3_finite(&sample.fog_color_rgb) {
                let target = [
                    (1.0 + (sample.fog_color_rgb[0].clamp(0.05, 1.0) - 1.0) * s).clamp(0.1, 1.0),
                    (1.0 + (sample.fog_color_rgb[1].clamp(0.05, 1.0) - 1.0) * s).clamp(0.1, 1.0),
                    (1.0 + (sample.fog_color_rgb[2].clamp(0.05, 1.0) - 1.0) * s).clamp(0.1, 1.0),
                ];
                let delta = max_rgb_delta(&target, &self.last_transmittance);
                if !self.has_transmittance || delta >= eps {
                    self.has_transmittance = true;
                    self.last_transmittance = target;
                    diff.volumetric_transmittance = Some(target);
                }
            }
        }

        // 3. Subtle atmosphere color grade (strictly neutral outside world or when strength == 0)
        if cfg.atmosphere_sync_color_grade {
            let target_grade = compute_target_color_grade(sample, cfg.atmosphere_grade_strength);
            if !self.has_grade || target_grade.max_delta(&self.last_grade) >= eps {
                self.has_grade = true;
                self.last_grade = target_grade;
                diff.color_grade = Some(target_grade);
            }
        }

        diff
    }

    /// Emits a neutral reset grade if a non-neutral grade was previously applied.
    pub fn build_neutral_reset(&mut self) -> Option<ColorGradeValues> {
        let neutral = ColorGradeValues::neutral();
        if self.has_grade && self.last_grade.max_delta(&neutral) > 1e-4 {
            self.last_grade = neutral;
            Some(neutral)
        } else {
            None
        }
    }
}

fn compute_effective_fog_density(sample: &AtmosphereSample) -> f32 {
    if !sample.in_world || !sample.fog_enabled {
        return 0.0;
    }
    if sample.fog_density.is_finite() && sample.fog_density > 0.0 {
        return sample.fog_density.clamp(0.0, 1.0);
    }
    if sample.fog_start.is_finite()
        && sample.fog_end.is_finite()
        && sample.fog_end > sample.fog_start + 1.0
    {
        let span = sample.fog_end - sample.fog_start;
        // Normalized linear haze proxy in [0, 1] (50m span -> ~1.0, 1000m span -> 0.05)
        return (50.0 / span).clamp(0.0, 1.0);
    }
    0.0
}

fn compute_target_color_grade(sample: &AtmosphereSample, strength: f32) -> ColorGradeValues {
    let neutral = ColorGradeValues::neutral();
    let s = strength.clamp(0.0, 1.0);
    if !sample.in_world || s <= 1e-4 || !sample.sun_valid || !is_vec3_finite(&sample.sun_radiance_rgb)
    {
        return neutral;
    }
    let avg = (sample.sun_radiance_rgb[0]
        + sample.sun_radiance_rgb[1]
        + sample.sun_radiance_rgb[2])
        / 3.0;
    if !avg.is_finite() || avg <= 1e-4 {
        return neutral;
    }
    // Derive a subtle normalized color balance shift from Prototype's time-of-day / zone palette
    // (day = crisp neutral, dusk = warm amber, red-zone = reddish tint, night = cool blue-slate)
    // while keeping average luminance = 1.0 so exposure never shifts or blows out.
    let mut norm = [
        (sample.sun_radiance_rgb[0] / avg).clamp(0.75, 1.25),
        (sample.sun_radiance_rgb[1] / avg).clamp(0.75, 1.25),
        (sample.sun_radiance_rgb[2] / avg).clamp(0.75, 1.25),
    ];
    for c in &mut norm {
        *c = 1.0 + (*c - 1.0) * s;
    }
    // Slight contrast lift at low sun elevation (dusk/night), neutral at midday.
    let elev_factor = (1.0 - (sample.sun_elevation_deg.clamp(0.0, 60.0) / 60.0)) * s;
    let contrast = (1.0 + 0.06 * elev_factor).clamp(0.95, 1.12);
    let saturation = (1.0 + 0.04 * s).clamp(0.95, 1.10);
    ColorGradeValues {
        balance: norm,
        saturation,
        contrast,
        anchor: 0.18,
        shoulder: 0.0,
    }
}

#[inline]
fn max_rgb_delta(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    (a[0] - b[0])
        .abs()
        .max((a[1] - b[1]).abs())
        .max((a[2] - b[2]).abs())
}
