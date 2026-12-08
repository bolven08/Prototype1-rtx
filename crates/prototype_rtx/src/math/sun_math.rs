#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SunPose {
    pub ray: [f32; 3],
    pub elevation: f32,
    pub rotation: f32,
}

/// Live sky palette sampled from Prototype's skydome pixel shader (`ps 1559FD7CEBA2424E`):
/// `c0` (`p3dProto_Cloud_UpperColour`), `c4` (`p3dProtoSky_DecayColour`),
/// `c5` (`p3dProtoSky_SkyParams`), and `c6` (`p3dProtoSky_HorizonParams`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SkydomePalette {
    pub sky_rgb: [f32; 3],
    pub horizon_rgb: [f32; 3],
    pub cloud_rgb: [f32; 3],
    pub decay_rgb: [f32; 3],
}

/// Physical atmospheric, moon, and weather parameters pushed to Remix Plus Numos (`rtx.skyMode > 0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NumosAtmosphereParams {
    pub sun_elevation_deg: f32,
    pub sun_rotation_deg: f32,
    pub sun_intensity: f32,
    pub sun_illuminance: [f32; 3],
    // Extended moon (`rtx.atmosphere.moon0.*`) sync for Prototype's night directional rig.
    pub moon_enabled: bool,
    pub moon_elevation_deg: f32,
    pub moon_rotation_deg: f32,
    pub moon_color: [f32; 3],
    pub moon_angular_diameter_deg: f32,
    pub moon_phase: f32,
    // Extended physical atmosphere/haze sync driven by live Prototype sun + ambient + skydome ToD signal.
    pub aerosol_density: f32,
    pub air_tint: [f32; 3],
    pub aerosol_tint: [f32; 3],
    pub cloud_color: [f32; 3],
    pub ground_albedo: [f32; 3],
    pub sky_indirect_radiance_scale: f32,
    pub sun_shadow_softness_deg: f32,
    // Semantic weather classification published to `rtx.weather.gameWeather`.
    pub weather_id: &'static str,
}

impl Default for NumosAtmosphereParams {
    fn default() -> Self {
        Self {
            sun_elevation_deg: 0.0,
            sun_rotation_deg: 0.0,
            sun_intensity: 1.0,
            sun_illuminance: [15.0, 15.0, 15.0],
            moon_enabled: false,
            moon_elevation_deg: 35.0,
            moon_rotation_deg: 180.0,
            moon_color: [0.95, 1.0, 1.15],
            moon_angular_diameter_deg: 1.15,
            moon_phase: 0.46,
            aerosol_density: 1.0,
            air_tint: [1.0, 1.0, 1.0],
            aerosol_tint: [1.0, 1.0, 1.0],
            cloud_color: [1.0, 1.0, 1.0],
            ground_albedo: [0.22, 0.22, 0.23],
            sky_indirect_radiance_scale: 1.0,
            sun_shadow_softness_deg: 0.70,
            weather_id: "fair",
        }
    }
}

/// Converts a world-space directional light travel vector (`ray`, pointing FROM the sun
/// TOWARD the lit scene in Prototype's Y-up coordinate space) into a `SunPose`.
///
/// Verified against Remix Plus v2.0.0 Numos (`rtx.zUp = False`, `rtx.atmosphere.flipUpAxis = False`,
/// `rtx.atmosphere.timeCycleEnable = False`):
///   `to_sun = -ray = (cos(el) * sin(rot), sin(el), cos(el) * cos(rot))`
pub fn sun_pose_from_ray(ray: &[f32; 3], result: &mut SunPose) -> bool {
    for &v in ray {
        if !v.is_finite() {
            return false;
        }
    }
    let len_sq = ray[0] * ray[0] + ray[1] * ray[1] + ray[2] * ray[2];
    if !len_sq.is_finite() || len_sq < 1.0e-12 {
        return false;
    }
    let inv_len = 1.0 / len_sq.sqrt();
    let mut value = SunPose {
        ray: [ray[0] * inv_len, ray[1] * inv_len, ray[2] * inv_len],
        elevation: 0.0,
        rotation: 0.0,
    };
    const DEGREES: f32 = 57.29577951308232;
    value.elevation = (-value.ray[1]).clamp(-1.0, 1.0).asin() * DEGREES;
    value.rotation = (-value.ray[0]).atan2(-value.ray[2]) * DEGREES;
    if value.rotation < 0.0 {
        value.rotation += 360.0;
    }
    if value.rotation >= 360.0 {
        value.rotation -= 360.0;
    }
    *result = value;
    true
}

pub fn recover_sky_sun(light: &[f32; 3], world: &[f32; 16], result: &mut SunPose) -> bool {
    for &v in light {
        if !v.is_finite() {
            return false;
        }
    }
    let raw_length = light[0] * light[0] + light[1] * light[1] + light[2] * light[2];
    if !(0.25..=4.0).contains(&raw_length) {
        return false;
    }
    for &v in world {
        if !v.is_finite() {
            return false;
        }
    }
    let local = [light[0], light[1] + 0.5, light[2]];
    let mut world_ray = [0.0f32; 3];
    for i in 0..3 {
        world_ray[i] = local[0] * world[i] + local[1] * world[4 + i] + local[2] * world[8 + i];
    }
    sun_pose_from_ray(&world_ray, result)
}

pub fn sky_sun_radiance(color: &[f32; 3], scale: f32, result: &mut [f32; 3]) -> bool {
    if !scale.is_finite() || !(0.0..=100.0).contains(&scale) {
        return false;
    }
    for &c in color {
        if !c.is_finite() || !(0.0..=16.0).contains(&c) {
            return false;
        }
    }
    for i in 0..3 {
        result[i] = color[i] * scale;
    }
    true
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() < 1.0e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Shortest signed/unsigned angular separation in degrees across the 0°/360° seam.
#[inline]
pub fn angular_delta_deg(a: f32, b: f32) -> f32 {
    let mut d = (a - b).rem_euclid(360.0);
    if d > 180.0 {
        d = 360.0 - d;
    }
    d
}

/// Maps Prototype's live `SunPose`, unscaled sun color (`ps c3` or `Directional` ToD light),
/// optional `Ambient` ToD light, and user `intensity_scale` into calibrated Numos
/// `rtx.atmosphere.*` values.
///
/// Key properties:
/// - Daytime & golden-hour / sunset elevations pass through directly (`[-89..89]°`) so physical
///   Numos Rayleigh/Mie scattering matches the game's true sun angle and shadow direction.
/// - Prototype's nighttime moon rig (very low luma `< 0.22` while elevated above horizon, e.g.
///   `+35°` with `[0.06, 0.08, 0.12]`) smoothly transitions `sun_elevation_deg` below the horizon
///   (down to `-8.0°`) so Numos renders an authentic twilight/night sky rather than bright noon.
/// - `sun_illuminance` stays anchored inside Numos's physical range (`[2.0..24.0]`, matching
///   Remix Plus weather presets `clear=20`, `hazy=16`, `overcast=9`, `foggy=6`, `rainstorm=3`)
///   with gentle tint preservation so Numos's own atmospheric reddening is not over-saturated.
#[inline]
fn normalize_rgb_max(rgb: [f32; 3]) -> Option<[f32; 3]> {
    if !rgb[0].is_finite() || !rgb[1].is_finite() || !rgb[2].is_finite() {
        return None;
    }
    let r = rgb[0].max(0.0);
    let g = rgb[1].max(0.0);
    let b = rgb[2].max(0.0);
    let m = r.max(g).max(b);
    if m <= 1.0e-4 {
        return None;
    }
    Some([r / m, g / m, b / m])
}

#[inline]
fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let w = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * w,
        a[1] + (b[1] - a[1]) * w,
        a[2] + (b[2] - a[2]) * w,
    ]
}

pub fn compute_numos_atmosphere_params(
    pose: &SunPose,
    raw_sun_rgb: [f32; 3],
    ambient_rgb: Option<[f32; 3]>,
    intensity_scale: f32,
) -> Option<NumosAtmosphereParams> {
    compute_numos_atmosphere_params_with_palette(
        pose,
        raw_sun_rgb,
        ambient_rgb,
        None,
        intensity_scale,
    )
}

/// Full Numos atmosphere mapping that additionally incorporates Prototype's live skydome
/// palette (`c0` clouds, `c4` decay, `c5` sky body, `c6` horizon) so warm golden/amber intro
/// skies, crimson Red Zones, and rosy sunsets translate faithfully to `airTint`, `aerosolTint`,
/// `cloudColor`, and `sunIlluminance` while keeping clear daytime skies pure physical Earth blue.
pub fn compute_numos_atmosphere_params_with_palette(
    pose: &SunPose,
    raw_sun_rgb: [f32; 3],
    ambient_rgb: Option<[f32; 3]>,
    palette: Option<SkydomePalette>,
    intensity_scale: f32,
) -> Option<NumosAtmosphereParams> {
    if !pose.elevation.is_finite()
        || !pose.rotation.is_finite()
        || !intensity_scale.is_finite()
        || !raw_sun_rgb[0].is_finite()
        || !raw_sun_rgb[1].is_finite()
        || !raw_sun_rgb[2].is_finite()
    {
        return None;
    }

    let scale = intensity_scale.clamp(0.10, 4.0);
    let r = raw_sun_rgb[0].max(0.0);
    let g = raw_sun_rgb[1].max(0.0);
    let b = raw_sun_rgb[2].max(0.0);
    let raw_luma = (0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.0, 8.0);

    let base_elev = pose.elevation.clamp(-89.0, 89.0);
    let sun_elevation_deg = if base_elev > 0.0 && raw_luma < 0.22 {
        let night_blend = 1.0 - smoothstep(0.06, 0.22, raw_luma);
        (base_elev * (1.0 - night_blend) + (-8.0) * night_blend).clamp(-89.0, 89.0)
    } else {
        base_elev
    };

    let mut sun_rotation_deg = pose.rotation.rem_euclid(360.0);
    if !sun_rotation_deg.is_finite() {
        sun_rotation_deg = 0.0;
    }

    // Smooth daytime intensity curve anchored near Prototype's rtx.conf baseline (1.50 at midday).
    let day_factor = smoothstep(0.05, 0.85, raw_luma);
    let base_intensity = 0.30 + 1.20 * day_factor;
    let sun_intensity = (base_intensity * scale).clamp(0.05, 8.0);

    // Preserve Prototype's ToD chromaticity faithfully for high-sun stylized amber/infected skies
    // (where Numos's physical Rayleigh adds zero sunset reddening), while easing back at low sun
    // elevations so Numos's own atmospheric reddening is not doubled.
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    let low_sun = 1.0 - smoothstep(4.0, 20.0, sun_elevation_deg);
    let sun_norm = if max_c > 1.0e-4 {
        [r / max_c, g / max_c, b / max_c]
    } else {
        [0.75, 0.82, 1.0]
    };
    let sun_chroma = if max_c > 1.0e-4 {
        ((max_c - min_c) / max_c).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let white_floor =
        (0.42 - 0.28 * smoothstep(0.18, 0.68, sun_chroma) * (1.0 - 0.60 * low_sun))
            .clamp(0.14, 0.45);
    let mut tint = if max_c > 1.0e-4 {
        [
            white_floor + (1.0 - white_floor) * sun_norm[0],
            white_floor + (1.0 - white_floor) * sun_norm[1],
            white_floor + (1.0 - white_floor) * sun_norm[2],
        ]
    } else {
        [0.75, 0.82, 1.0]
    };

    if let Some(amb) = ambient_rgb {
        if let Some(an) = normalize_rgb_max(amb) {
            let w = 0.15 * low_sun;
            let amb_tint = [
                0.42 + 0.58 * an[0],
                0.42 + 0.58 * an[1],
                0.42 + 0.58 * an[2],
            ];
            tint = lerp_rgb(tint, amb_tint, w);
        }
    }

    let mag = (3.5 + 15.5 * (raw_luma / 1.15).clamp(0.0, 1.35)).clamp(2.0, 24.0);
    let sun_illuminance = [
        (tint[0] * mag).clamp(1.0, 28.0),
        (tint[1] * mag).clamp(1.0, 28.0),
        (tint[2] * mag).clamp(1.0, 28.0),
    ];

    // === Extended Moon0 Sync (`rtx.atmosphere.moon0.*`) ===
    // Prototype simulates night using either an elevated dim cool directional light (`raw_luma < 0.22`)
    // or a low/sub-horizon sun (`sun_elevation_deg < 2°`). Drive `moon0` directly from that rig so
    // Manhattan nights get physically aligned moonlight & visible lunar disc instead of an empty sky.
    let night_from_luma = if base_elev > 0.0 {
        1.0 - smoothstep(0.06, 0.24, raw_luma)
    } else {
        1.0 - smoothstep(0.08, 0.30, raw_luma)
    };
    let night_from_elev = 1.0 - smoothstep(-6.0, 6.0, sun_elevation_deg);
    let night_factor = night_from_luma.max(night_from_elev).clamp(0.0, 1.0);
    let moon_enabled = night_factor >= 0.12;
    let is_elevated_moon_rig = base_elev > 4.0 && raw_luma < 0.24;
    let moon_elevation_deg = if is_elevated_moon_rig {
        base_elev.clamp(10.0, 75.0)
    } else {
        // Place moon gracefully across the sky when sun naturally sets below horizon.
        (18.0 + (-sun_elevation_deg).max(0.0) * 1.4).clamp(16.0, 58.0)
    };
    let moon_rotation_deg = if is_elevated_moon_rig {
        sun_rotation_deg
    } else {
        (sun_rotation_deg + 180.0).rem_euclid(360.0)
    };
    let lunar_strength = (0.65 + 1.85 * smoothstep(0.12, 0.75, night_factor)).clamp(0.0, 2.50);
    let moon_tint = if max_c > 1.0e-4 {
        [
            0.70 + 0.20 * sun_norm[0],
            0.80 + 0.20 * sun_norm[1],
            0.98 + 0.22 * sun_norm[2],
        ]
    } else {
        [0.86, 0.98, 1.20]
    };
    let moon_color = [
        (moon_tint[0] * lunar_strength).clamp(0.20, 2.35),
        (moon_tint[1] * lunar_strength).clamp(0.20, 2.55),
        (moon_tint[2] * lunar_strength).clamp(0.28, 3.05),
    ];

    // === Extended Physical Atmosphere, Sky Tint & Haze Sync ===
    // Extract clean ambient chromaticity & sun-to-ambient contrast (overcast / haze / Red Zone proxy).
    let (amb_luma, amb_norm) = match ambient_rgb {
        Some(amb) if amb[0].is_finite() && amb[1].is_finite() && amb[2].is_finite() => {
            let ar = amb[0].max(0.0);
            let ag = amb[1].max(0.0);
            let ab = amb[2].max(0.0);
            let al = (0.2126 * ar + 0.7152 * ag + 0.0722 * ab).clamp(0.0, 4.0);
            let an = normalize_rgb_max(amb).unwrap_or([0.95, 0.97, 1.0]);
            (Some(al), an)
        }
        _ => (None, [0.95, 0.97, 1.0]),
    };

    // High ambient relative to direct sun => diffuse/overcast/smoky Manhattan sky.
    let overcast_factor = match amb_luma {
        Some(al) if night_factor < 0.65 => {
            let ratio = al / (raw_luma + 0.15);
            smoothstep(0.28, 0.95, ratio)
        }
        _ => 0.0,
    };

    // Derive normalized sky/horizon/cloud targets from live skydome shader when available,
    // gracefully falling back to sun+ambient chromaticity in EngineToD mode.
    let pal_sky = palette.and_then(|p| normalize_rgb_max(p.sky_rgb));
    let pal_decay = palette.and_then(|p| normalize_rgb_max(p.decay_rgb));
    let pal_horizon = palette.and_then(|p| normalize_rgb_max(p.horizon_rgb));
    let pal_cloud = palette.and_then(|p| normalize_rgb_max(p.cloud_rgb));

    let sky_ref = match (pal_sky, pal_decay) {
        (Some(s), Some(d)) => lerp_rgb(s, d, 0.25),
        (Some(s), None) => s,
        (None, Some(d)) => lerp_rgb(sun_norm, d, 0.50),
        (None, None) => {
            if amb_luma.is_some() {
                lerp_rgb(sun_norm, amb_norm, 0.40)
            } else {
                sun_norm
            }
        }
    };
    let horizon_ref = match (pal_horizon, pal_sky) {
        (Some(h), Some(s)) => lerp_rgb(h, s, 0.45),
        (Some(h), None) => h,
        (None, Some(s)) => s,
        (None, None) => sun_norm,
    };
    let cloud_ref = pal_cloud.unwrap_or(sun_norm);

    // Detect Prototype's iconic golden-amber intro / Red Zone viral atmosphere tint.
    let warmth_sun = if max_c > 1.0e-4 {
        ((r - b) / max_c).max(0.0)
    } else {
        0.0
    };
    let warmth_amb = (amb_norm[0] - amb_norm[2]).max(0.0);
    let warmth_sky = (sky_ref[0] - sky_ref[2]).max(0.0);
    let secondary_warmth = if pal_sky.is_some() {
        warmth_amb.max(warmth_sky)
    } else {
        warmth_amb
    };
    let low_sun_factor = 1.0 - smoothstep(2.0, 24.0, sun_elevation_deg.max(0.0));
    let infected_score =
        (0.55 * warmth_sun + 0.45 * secondary_warmth) * (1.0 - 0.55 * night_factor);
    let haze_driver = (0.55 * overcast_factor + 0.35 * low_sun_factor + 0.65 * infected_score)
        .clamp(0.0, 1.0);

    // Keep aerosol density restrained (`0.60..1.65`) so Numos preserves crisp distant building
    // silhouettes instead of washing the Manhattan horizon into bright milky white fog.
    let aerosol_density = (0.72 + 0.93 * haze_driver).clamp(0.60, 1.65);

    // Per-channel multipliers for `rtx.atmosphere.airTint` & `aerosolTint` (`1,1,1` = Earth sky).
    // Clear blue midday stays strictly `[1, 1, 1]`; stylized amber/infected skies damp excess blue
    // Rayleigh/Mie scattering so high-sun missions match Prototype's warm apocalyptic sky dome.
    let air_drive =
        smoothstep(0.12, 0.58, warmth_sky) * (1.0 - 0.55 * low_sun) * (1.0 - 0.90 * night_factor);
    let air_target = [
        sky_ref[0].clamp(0.18, 1.0),
        sky_ref[1].clamp(0.18, 1.0),
        sky_ref[2].clamp(0.18, 1.0),
    ];
    let day_air_tint = lerp_rgb([1.0, 1.0, 1.0], air_target, air_drive);
    let air_tint = lerp_rgb(day_air_tint, [0.68, 0.84, 1.0], smoothstep(0.45, 0.90, night_factor));

    let warmth_hor = (horizon_ref[0] - horizon_ref[2]).max(0.0);
    let aero_drive =
        0.78 * smoothstep(0.10, 0.52, warmth_hor) * (1.0 - 0.85 * night_factor);
    let aero_target = [
        horizon_ref[0].clamp(0.32, 1.0),
        horizon_ref[1].clamp(0.32, 1.0),
        horizon_ref[2].clamp(0.32, 1.0),
    ];
    let day_aero_tint = lerp_rgb([1.0, 1.0, 1.0], aero_target, aero_drive);
    let aerosol_tint = lerp_rgb(
        day_aero_tint,
        [0.70, 0.84, 1.0],
        smoothstep(0.45, 0.90, night_factor),
    );

    // Gentle cloud tint (`sunIlluminance` already colors sunlit cloud faces; this warms/tints the
    // shadowed undersides to match Prototype's painted upper-cloud deck without over-saturating).
    let cloud_chroma =
        (cloud_ref[0].max(cloud_ref[1]).max(cloud_ref[2]) - cloud_ref[0].min(cloud_ref[1]).min(cloud_ref[2]))
            .max(0.0);
    let cloud_drive =
        0.38 * smoothstep(0.12, 0.55, cloud_chroma) * (1.0 - 0.85 * night_factor);
    let cloud_target = [
        cloud_ref[0].clamp(0.55, 1.0),
        cloud_ref[1].clamp(0.55, 1.0),
        cloud_ref[2].clamp(0.55, 1.0),
    ];
    let day_cloud_color = lerp_rgb([1.0, 1.0, 1.0], cloud_target, cloud_drive);
    let cloud_color = lerp_rgb(
        day_cloud_color,
        [0.92, 0.96, 1.0],
        smoothstep(0.45, 0.90, night_factor),
    );

    // Urban concrete/asphalt bounce tinted gently by Prototype's ambient/horizon light (`[0.11..0.38]`).
    let ground_ref = if amb_luma.is_some() { amb_norm } else { horizon_ref };
    let base_ground = 0.24 + 0.03 * (1.0 - night_factor);
    let ground_albedo = [
        (base_ground * (0.68 + 0.42 * ground_ref[0])).clamp(0.11, 0.38),
        (base_ground * (0.68 + 0.42 * ground_ref[1])).clamp(0.11, 0.38),
        (base_ground * (0.68 + 0.42 * ground_ref[2])).clamp(0.11, 0.38),
    ];

    // Lift diffuse sky GI gently on overcast and twilight skies; keep night indirect restrained
    // (~1.00) so higher `nightGainStops` enriches sky/clouds/stars without washing out alleys
    // or distant horizon silhouettes.
    let sky_indirect_radiance_scale = (0.95
        + 0.25 * overcast_factor
        + 0.12 * low_sun_factor * (1.0 - night_factor)
        + 0.05 * smoothstep(0.35, 0.90, night_factor))
    .clamp(0.80, 1.35);

    // Crisp sun shadows in clear midday (0.55°), softer penumbras in overcast/low-sun haze (up to 1.85°).
    let sun_shadow_softness_deg =
        (0.55 + 0.85 * overcast_factor + 0.45 * low_sun_factor).clamp(0.45, 1.95);

    // Semantic Prototype weather ID for `rtx.weather.gameWeather` (used when `rtx.weather.followGame = True`).
    let weather_id = if night_factor >= 0.65 {
        "night"
    } else if sun_elevation_deg >= 12.0 && infected_score >= 0.42 {
        "infected"
    } else if overcast_factor >= 0.68 {
        "overcast"
    } else if sun_elevation_deg < 11.0 {
        "dusk"
    } else if overcast_factor >= 0.38 || infected_score >= 0.26 {
        "haze"
    } else if raw_luma >= 0.90 && overcast_factor < 0.18 {
        "clear"
    } else {
        "fair"
    };

    Some(NumosAtmosphereParams {
        sun_elevation_deg,
        sun_rotation_deg,
        sun_intensity,
        sun_illuminance,
        moon_enabled,
        moon_elevation_deg,
        moon_rotation_deg,
        moon_color,
        moon_angular_diameter_deg: 1.15,
        moon_phase: 0.48,
        aerosol_density,
        air_tint,
        aerosol_tint,
        cloud_color,
        ground_albedo,
        sky_indirect_radiance_scale,
        sun_shadow_softness_deg,
        weather_id,
    })
}
