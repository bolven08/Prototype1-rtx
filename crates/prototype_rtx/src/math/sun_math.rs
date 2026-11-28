#[derive(Clone, Copy, Debug, Default)]
pub struct SunPose {
    pub ray: [f32; 3],
    pub elevation: f32,
    pub rotation: f32,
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
    let mut value = SunPose::default();
    for i in 0..3 {
        value.ray[i] = local[0] * world[i] + local[1] * world[4 + i] + local[2] * world[8 + i];
    }
    let mut length = value.ray[0] * value.ray[0]
        + value.ray[1] * value.ray[1]
        + value.ray[2] * value.ray[2];
    if !length.is_finite() || length < 1.0e-12 {
        return false;
    }
    length = length.sqrt();
    for v in &mut value.ray {
        *v /= length;
    }
    const DEGREES: f32 = 57.29577951308232;
    value.elevation = (-value.ray[1]).clamp(-1.0, 1.0).asin() * DEGREES;
    value.rotation = (-value.ray[0]).atan2(-value.ray[2]) * DEGREES;
    if value.rotation < 0.0 {
        value.rotation += 360.0;
    }
    *result = value;
    true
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
