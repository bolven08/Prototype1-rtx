#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SunPose {
    pub ray: [f32; 3],
    pub elevation: f32,
    pub rotation: f32,
}

/// Physical atmospheric parameters pushed to Remix Plus Numos (`rtx.skyMode > 0`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NumosAtmosphereParams {
    pub sun_elevation_deg: f32,
    pub sun_rotation_deg: f32,
    pub sun_intensity: f32,
    pub sun_illuminance: [f32; 3],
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
pub fn compute_numos_atmosphere_params(
    pose: &SunPose,
    raw_sun_rgb: [f32; 3],
    ambient_rgb: Option<[f32; 3]>,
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

    // Preserve Prototype's ToD chromaticity gently without fighting Numos's physical Rayleigh tint.
    let max_c = r.max(g).max(b);
    let mut tint = if max_c > 1.0e-4 {
        [
            0.45 + 0.55 * (r / max_c),
            0.45 + 0.55 * (g / max_c),
            0.45 + 0.55 * (b / max_c),
        ]
    } else {
        [0.75, 0.82, 1.0]
    };

    if let Some(amb) = ambient_rgb {
        if amb[0].is_finite() && amb[1].is_finite() && amb[2].is_finite() {
            let ar = amb[0].max(0.0);
            let ag = amb[1].max(0.0);
            let ab = amb[2].max(0.0);
            let amax = ar.max(ag).max(ab);
            if amax > 1.0e-4 {
                let low_sun = 1.0 - smoothstep(4.0, 20.0, sun_elevation_deg);
                let w = 0.15 * low_sun;
                tint[0] = tint[0] * (1.0 - w) + (0.45 + 0.55 * (ar / amax)) * w;
                tint[1] = tint[1] * (1.0 - w) + (0.45 + 0.55 * (ag / amax)) * w;
                tint[2] = tint[2] * (1.0 - w) + (0.45 + 0.55 * (ab / amax)) * w;
            }
        }
    }

    let mag = (3.5 + 15.5 * (raw_luma / 1.15).clamp(0.0, 1.35)).clamp(2.0, 24.0);
    let sun_illuminance = [
        (tint[0] * mag).clamp(1.0, 28.0),
        (tint[1] * mag).clamp(1.0, 28.0),
        (tint[2] * mag).clamp(1.0, 28.0),
    ];

    Some(NumosAtmosphereParams {
        sun_elevation_deg,
        sun_rotation_deg,
        sun_intensity,
        sun_illuminance,
    })
}
