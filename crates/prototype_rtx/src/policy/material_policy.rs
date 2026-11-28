#[inline]
pub fn choose_material_sampler(
    enabled: bool,
    explicit_stage: i32,
    usage_known: bool,
    used_samplers: u16,
    eligible_samplers: u16,
) -> i32 {
    if !enabled {
        return -1;
    }
    if (0..16).contains(&explicit_stage) {
        return if (eligible_samplers & (1u16 << explicit_stage)) != 0 {
            explicit_stage
        } else {
            -1
        };
    }
    if !usage_known || used_samplers == 0 || (used_samplers & (used_samplers - 1)) != 0 {
        return -1;
    }
    if (used_samplers & eligible_samplers) == 0 {
        return -1;
    }
    for stage in 0..16i32 {
        if used_samplers == (1u16 << stage) {
            return stage;
        }
    }
    -1
}

#[inline]
pub fn is_horizontal_fov_valid(fov: f32, aspect: f32, near_z: f32, far_z: f32) -> bool {
    fov > 0.01
        && fov < 3.13
        && aspect > 0.1
        && aspect < 16.0
        && near_z > 0.001
        && far_z > near_z
        && far_z < 1.0e8
}

#[inline]
pub fn should_capture_material(
    detailed: bool,
    seen: bool,
    count: u32,
    limit: u32,
    frame: u32,
    frame_samples: u32,
    total: u32,
) -> bool {
    if frame_samples >= 12 || total >= 1024 {
        return false;
    }
    if detailed {
        return !seen && count < 32;
    }
    count < limit && (count == 0 || frame % 60 == count % 60)
}
