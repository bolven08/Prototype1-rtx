// V59 Comment-Preserving INI Round-Trip Serializer for `prototype_rtx.ini`.
// Pure string transformation (no Win32 / filesystem dependency) so full INI round-trip
// save/load can be verified deterministically in unit tests.

use crate::policy::particles_policy::ParticlesConfig;
use crate::policy::remix_api_policy::RemixApiConfig;
use crate::policy::static_ffp_policy::format_vs_hash_list;
use crate::policy::visibility_policy::Smart360Config;

#[derive(Clone, Debug, PartialEq)]
pub struct IniSettingsBundle {
    pub visibility_mode: i32,
    pub smart360: Smart360Config,
    pub particles: ParticlesConfig,
    pub remix_api: RemixApiConfig,
    pub route_facade_glow: bool,
    pub route_window_glow: bool,
    pub fix_vertex_buffer_range: bool,
    pub throttle_query_get_data: bool,
}

impl Default for IniSettingsBundle {
    fn default() -> Self {
        Self {
            visibility_mode: 0,
            smart360: Smart360Config::default(),
            particles: ParticlesConfig::default(),
            remix_api: RemixApiConfig::default(),
            route_facade_glow: true,
            route_window_glow: true,
            fix_vertex_buffer_range: true,
            throttle_query_get_data: true,
        }
    }
}

fn b01(v: bool) -> &'static str {
    if v { "1" } else { "0" }
}

fn f2(v: f32) -> String {
    format!("{:.2}", v)
}

fn rgb_str(rgb: [f32; 3]) -> String {
    format!("{:.2}, {:.2}, {:.2}", rgb[0], rgb[1], rgb[2])
}

/// Updates existing `prototype_rtx.ini` text in-place while preserving ALL user comments,
/// `[PS_*]` per-shader overrides, `[Sun]`, `[Textures]`, `[Diagnostics]`, and unknown keys.
pub fn update_ini_text(existing: &str, bundle: &IniSettingsBundle) -> String {
    let s360 = bundle.smart360.sanitized();
    let part = bundle.particles.sanitized();
    let api = bundle.remix_api.sanitized();

    let sections: Vec<(&str, Vec<(&str, String)>)> = vec![
        (
            "Compatibility",
            vec![
                ("RouteWindowGlow", b01(bundle.route_window_glow).to_owned()),
                ("RouteFacadeGlow", b01(bundle.route_facade_glow).to_owned()),
                (
                    "FixVertexBufferRange",
                    b01(bundle.fix_vertex_buffer_range).to_owned(),
                ),
            ],
        ),
        (
            "Performance",
            vec![(
                "ThrottleQueryGetData",
                b01(bundle.throttle_query_get_data).to_owned(),
            )],
        ),
        (
            "Visibility",
            vec![("Mode", bundle.visibility_mode.clamp(0, 4).to_string())],
        ),
        (
            "Smart360",
            vec![
                ("Smart360Enabled", b01(s360.enabled).to_owned()),
                (
                    "NativeShadowOptimization",
                    b01(s360.native_shadow_optimization).to_owned(),
                ),
                (
                    "DepthPassOptimization",
                    b01(s360.depth_pass_optimization).to_owned(),
                ),
                (
                    "Smart360OffscreenDepthSkip",
                    b01(s360.offscreen_depth_skip).to_owned(),
                ),
                (
                    "Smart360DepthMinPrimitives",
                    s360.depth_min_primitives.to_string(),
                ),
                (
                    "Smart360CullRearParticles",
                    b01(s360.cull_rear_particles).to_owned(),
                ),
                ("Smart360NearDistance", f2(s360.near_distance)),
                ("Smart360MediumDistance", f2(s360.medium_distance)),
                ("Smart360FarDistance", f2(s360.far_distance)),
                ("Smart360CloseMinRadius", f2(s360.close_min_radius)),
                ("Smart360NearMinRadius", f2(s360.near_min_radius)),
                ("Smart360MediumMinRadius", f2(s360.medium_min_radius)),
                ("Smart360FarMinRadius", f2(s360.far_min_radius)),
                ("Smart360Hysteresis", f2(s360.hysteresis)),
                ("Smart360SunAware", b01(s360.sun_aware).to_owned()),
                (
                    "Smart360PreserveReflections",
                    b01(s360.preserve_reflections).to_owned(),
                ),
                (
                    "Smart360PreserveLights",
                    b01(s360.preserve_lights).to_owned(),
                ),
                (
                    "Smart360PreserveEmissives",
                    b01(s360.preserve_emissives).to_owned(),
                ),
                (
                    "Smart360ArchitectureLOD",
                    b01(s360.architecture_lod).to_owned(),
                ),
                ("Smart360EmissiveLOD", b01(s360.emissive_lod).to_owned()),
                ("Smart360Diagnostics", b01(s360.diagnostics).to_owned()),
            ],
        ),
        (
            "Particles",
            vec![
                ("DisableSmoke", b01(part.disable_smoke).to_owned()),
                ("DisableFire", b01(part.disable_fire).to_owned()),
                (
                    "DisableDustAndSprites",
                    b01(part.disable_dust_and_sprites).to_owned(),
                ),
                (
                    "DisableParticleQueryReplay",
                    b01(part.disable_particle_query_replay).to_owned(),
                ),
                ("ParticleMaxDistance", f2(part.particle_max_distance)),
                (
                    "ParticleMaxDrawsPerFrame",
                    part.particle_max_draws_per_frame.to_string(),
                ),
            ],
        ),
        (
            "RemixApi",
            vec![
                ("ApiCameraEnabled", b01(api.api_camera_enabled).to_owned()),
                (
                    "ApiCameraCutEnabled",
                    b01(api.api_camera_cut_enabled).to_owned(),
                ),
                ("ApiLightsEnabled", b01(api.api_lights_enabled).to_owned()),
                (
                    "ApiAtmosphereEnabled",
                    b01(api.api_atmosphere_enabled).to_owned(),
                ),
                ("StaticFfpBypass", b01(api.static_ffp_bypass).to_owned()),
                (
                    "StaticFfpExcludeVs",
                    format_vs_hash_list(&api.static_ffp_exclude_vs, api.static_ffp_exclude_vs_count),
                ),
                ("ApiWaterEnabled", b01(api.api_water_enabled).to_owned()),
                (
                    "ApiStaticWorldEnabled",
                    b01(api.api_static_world_enabled).to_owned(),
                ),
                (
                    "ApiCameraCutTeleportMeters",
                    f2(api.camera_cut_teleport_meters),
                ),
                ("ApiCameraCutAngleDegrees", f2(api.camera_cut_angle_degrees)),
                (
                    "ApiCameraCutFovDeltaDegrees",
                    f2(api.camera_cut_fov_delta_degrees),
                ),
                (
                    "ApiCameraCutMenuIdleFrames",
                    api.camera_cut_menu_idle_frames.to_string(),
                ),
                ("ApiLightsMaxCount", api.lights_max_count.to_string()),
                ("ApiLightsRadius", f2(api.lights_radius)),
                ("ApiRearLightsRadius", f2(api.rear_lights_radius)),
                (
                    "ApiPointLightIntensityScale",
                    f2(api.point_light_intensity_scale),
                ),
                (
                    "ApiSpotLightIntensityScale",
                    f2(api.spot_light_intensity_scale),
                ),
                ("ApiLightsMinRadius", f2(api.lights_min_radius)),
                (
                    "ApiLightsSuppressNativePointPass",
                    b01(api.lights_suppress_native_point_pass).to_owned(),
                ),
                (
                    "ApiLightsSplitVehicleHeadlights",
                    b01(api.lights_split_vehicle_headlights).to_owned(),
                ),
                (
                    "ApiLightsVehicleHeadlightHalfSpacing",
                    f2(api.lights_vehicle_headlight_half_spacing),
                ),
                ("ApiPointLightRadiusScale", f2(api.point_light_radius_scale)),
                ("ApiSpotLightRadiusScale", f2(api.spot_light_radius_scale)),
                ("ApiPointLightColorScale", rgb_str(api.point_light_color_scale)),
                ("ApiSpotLightColorScale", rgb_str(api.spot_light_color_scale)),
                (
                    "ApiDynamicLightIntensityScale",
                    f2(api.dynamic_light_intensity_scale),
                ),
                (
                    "ApiDynamicLightRadiusScale",
                    f2(api.dynamic_light_radius_scale),
                ),
                ("ApiLightVolumetricScale", f2(api.light_volumetric_scale)),
                (
                    "ApiAtmosphereSyncFog",
                    b01(api.atmosphere_sync_fog).to_owned(),
                ),
                (
                    "ApiAtmosphereSyncColorGrade",
                    b01(api.atmosphere_sync_color_grade).to_owned(),
                ),
                (
                    "ApiAtmosphereSyncGameValues",
                    b01(api.atmosphere_sync_game_values).to_owned(),
                ),
                (
                    "ApiAtmosphereDirtyEpsilon",
                    format!("{:.3}", api.atmosphere_dirty_epsilon),
                ),
                (
                    "ApiAtmosphereFogColorStrength",
                    f2(api.atmosphere_fog_color_strength),
                ),
                (
                    "ApiAtmosphereGradeStrength",
                    f2(api.atmosphere_grade_strength),
                ),
            ],
        ),
    ];

    let mut written: Vec<Vec<bool>> = sections
        .iter()
        .map(|(_, kvs)| vec![false; kvs.len()])
        .collect();
    let mut section_seen: Vec<bool> = vec![false; sections.len()];

    let mut out_lines: Vec<String> = Vec::new();
    let mut current_sec: Option<usize> = None;

    let flush_missing_in_section = |sec_idx: usize,
                                    out: &mut Vec<String>,
                                    written: &mut [Vec<bool>],
                                    sections: &[(&str, Vec<(&str, String)>)]| {
        for (ki, (k, v)) in sections[sec_idx].1.iter().enumerate() {
            if !written[sec_idx][ki] {
                out.push(format!("{k}={v}"));
                written[sec_idx][ki] = true;
            }
        }
    };

    for raw_line in existing.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if let Some(prev) = current_sec {
                flush_missing_in_section(prev, &mut out_lines, &mut written, &sections);
            }
            let sec_name = trimmed[1..trimmed.len() - 1].trim();
            current_sec = sections
                .iter()
                .position(|(name, _)| name.eq_ignore_ascii_case(sec_name));
            if let Some(si) = current_sec {
                section_seen[si] = true;
            }
            out_lines.push(raw_line.to_owned());
            continue;
        }

        if let Some(si) = current_sec {
            if !trimmed.is_empty() && !trimmed.starts_with(';') && !trimmed.starts_with('#') {
                if let Some((k_part, _)) = trimmed.split_once('=') {
                    let key_trimmed = k_part.trim();
                    if let Some(ki) = sections[si]
                        .1
                        .iter()
                        .position(|(k, _)| k.eq_ignore_ascii_case(key_trimmed))
                    {
                        if !written[si][ki] {
                            let (k, ref v) = sections[si].1[ki];
                            out_lines.push(format!("{k}={v}"));
                            written[si][ki] = true;
                        }
                        continue;
                    }
                }
            }
        }
        out_lines.push(raw_line.to_owned());
    }

    if let Some(prev) = current_sec {
        flush_missing_in_section(prev, &mut out_lines, &mut written, &sections);
    }

    for si in 0..sections.len() {
        if !section_seen[si] {
            if !out_lines.is_empty() && !out_lines.last().is_none_or(|l| l.is_empty()) {
                out_lines.push(String::new());
            }
            out_lines.push(format!("[{}]", sections[si].0));
            flush_missing_in_section(si, &mut out_lines, &mut written, &sections);
        }
    }

    let mut result = out_lines.join("\r\n");
    if !result.ends_with("\r\n") {
        result.push_str("\r\n");
    }
    result
}
