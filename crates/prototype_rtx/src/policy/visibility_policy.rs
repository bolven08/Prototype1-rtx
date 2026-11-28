#[derive(Clone, Copy, Debug, Default)]
pub struct VisibilityFrameBudget {
    pub tasks: u32,
    pub milliseconds: f64,
}

impl VisibilityFrameBudget {
    pub fn admit(&mut self, eligible: bool) -> bool {
        if !eligible || self.tasks >= 4 || self.milliseconds >= 0.5 {
            return false;
        }
        self.tasks += 1;
        true
    }

    pub fn finish(&mut self, elapsed: f64) {
        if !elapsed.is_finite() || elapsed < 0.0 {
            self.milliseconds = 0.5;
        } else {
            self.milliseconds += elapsed;
        }
    }
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisibilityReject {
    None = 0,
    MissingTask = 1,
    Count = 2,
    Planes = 3,
    Output = 4,
    InvalidPlanes = 5,
    MemoryFault = 6,
    Camera = 7,
    Bounds = 8,
    Size = 9,
}

pub fn expand_visibility_planes(planes: &mut [f32], count: u32, margin: f32) -> bool {
    if count != 6 || !margin.is_finite() || !(0.0..=20.0).contains(&margin) {
        return false;
    }
    if planes.len() < 24 {
        return false;
    }
    for &v in &planes[..24] {
        if !v.is_finite() {
            return false;
        }
    }
    for i in 0..6 {
        let base = 4 * i;
        let p0 = planes[base];
        let p1 = planes[base + 1];
        let p2 = planes[base + 2];
        let n = (p0 * p0 + p1 * p1 + p2 * p2).sqrt();
        if !(1e-6..=10000.0).contains(&n) {
            return false;
        }
        planes[base + 3] -= margin * n;
    }
    true
}

#[inline]
pub fn validate_visibility_task(count: u32, planes: u32, output: bool) -> VisibilityReject {
    if count == 0 || count > 4096 {
        return VisibilityReject::Count;
    }
    if planes != 6 {
        return VisibilityReject::Planes;
    }
    if !output {
        return VisibilityReject::Output;
    }
    VisibilityReject::None
}

pub fn merge_visibility_margin(
    original: &mut [u32],
    expanded: &[u32],
    count: u32,
    max_added: u32,
) -> u32 {
    if count > 65536 {
        return 0;
    }
    let words = ((count + 31) / 32) as usize;
    if original.len() < words || expanded.len() < words {
        return 0;
    }
    let mut visible = 0u32;
    for i in 0..count {
        visible += (original[(i / 32) as usize] >> (i % 32)) & 1;
    }
    let budget = max_added.min(128u32.min(8u32.max(visible / 4)));
    let mut added = 0u32;
    for i in 0..count {
        if added >= budget {
            break;
        }
        let mask = 1u32 << (i % 32);
        let word = (i / 32) as usize;
        if (original[word] & mask) == 0 && (expanded[word] & mask) != 0 {
            original[word] |= mask;
            added += 1;
        }
    }
    added
}

pub fn camera_matches_visibility_planes(
    planes: &[f32],
    eye: &[f32; 3],
    age_ms: u32,
    tolerance: f32,
) -> bool {
    if planes.len() < 24 || age_ms > 100 {
        return false;
    }
    if !tolerance.is_finite() || !(0.0..=16.0).contains(&tolerance) {
        return false;
    }
    for &e in eye {
        if !e.is_finite() || e.abs() > 1_000_000.0 {
            return false;
        }
    }
    let mut sides = 0usize;
    let mut normals = [[0.0f32; 3]; 6];
    for i in 0..6 {
        let p = &planes[4 * i..4 * i + 4];
        for &v in p {
            if !v.is_finite() {
                return false;
            }
        }
        let n = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        if !(1e-6..=10000.0).contains(&n) {
            return false;
        }
        let distance = (p[0] * eye[0] + p[1] * eye[1] + p[2] * eye[2] + p[3]) / n;
        if distance.abs() <= tolerance {
            for j in 0..3 {
                normals[sides][j] = p[j] / n;
            }
            sides += 1;
        }
    }
    if sides < 4 {
        return false;
    }
    let mut volume = 0.0f32;
    for i in 0..sides {
        for j in (i + 1)..sides {
            for k in (j + 1)..sides {
                let (a, b, c) = (normals[i], normals[j], normals[k]);
                let det = a[0] * (b[1] * c[2] - b[2] * c[1])
                    - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]);
                volume = volume.max(det.abs());
            }
        }
    }
    volume > 0.05
}

pub fn is_full_visibility_view(planes: &[f32], eye: &[f32; 3], age_ms: u32) -> bool {
    if !camera_matches_visibility_planes(planes, eye, age_ms, 8.0) {
        return false;
    }
    let mut far_distance = 0.0f32;
    for i in 0..6 {
        let p = &planes[4 * i..4 * i + 4];
        let n = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        far_distance =
            far_distance.max(-(p[0] * eye[0] + p[1] * eye[1] + p[2] * eye[2] + p[3]) / n);
    }
    (128.0..=100_000.0).contains(&far_distance)
}

pub fn is_renderer_perspective_view(planes: &[f32], count: u32, min_size: f32) -> bool {
    if planes.len() < 24 || count != 6 || !min_size.is_finite() || min_size < 0.0 {
        return false;
    }
    let mut p = [[0.0f64; 4]; 6];
    for i in 0..6 {
        let mut n = 0.0f64;
        for j in 0..4 {
            let v = planes[4 * i + j];
            if !v.is_finite() {
                return false;
            }
            p[i][j] = v as f64;
            if j < 3 {
                n += p[i][j] * p[i][j];
            }
        }
        n = n.sqrt();
        if !(1e-6..=10000.0).contains(&n) {
            return false;
        }
        for j in 0..4 {
            p[i][j] /= n;
        }
    }
    let dot = |a: &[f64], b: &[f64]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: &[f64], b: &[f64]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    if dot(&p[4], &p[5]) > -0.9999 {
        return false;
    }
    let bc = cross(&p[1], &p[2]);
    let ca = cross(&p[2], &p[0]);
    let ab = cross(&p[0], &p[1]);
    let determinant = dot(&p[0], &bc);
    if determinant.abs() < 1e-8 {
        return false;
    }
    let mut eye = [0.0f64; 3];
    let mut largest = 0.0f64;
    for j in 0..3 {
        eye[j] = (-p[0][3] * bc[j] - p[1][3] * ca[j] - p[2][3] * ab[j]) / determinant;
        if !eye[j].is_finite() || eye[j].abs() > 1_000_000.0 {
            return false;
        }
        largest = largest.max(eye[j].abs());
    }
    if (dot(&p[3], &eye) + p[3][3]).abs() > 0.02 + largest * 1e-6 {
        return false;
    }
    for i in 0..4 {
        if dot(&p[i], &p[5]) >= -1e-5 {
            return false;
        }
    }
    let near_z = dot(&p[4], &eye) + p[4][3];
    let far_z = -(dot(&p[5], &eye) + p[5][3]);
    near_z > 0.0 && far_z > near_z && far_z <= 1_000_000.0
}

pub fn make_local_visibility_planes(planes: &mut [f32], eye: &[f32; 3], radius: f32) -> bool {
    if planes.len() < 24 || !radius.is_finite() || !(4.0..=64.0).contains(&radius) {
        return false;
    }
    for &e in eye {
        if !e.is_finite() {
            return false;
        }
    }
    planes[..24].fill(0.0);
    for j in 0..3 {
        planes[8 * j + j] = 1.0;
        planes[8 * j + 3] = -eye[j] - radius;
        planes[8 * j + 4 + j] = -1.0;
        planes[8 * j + 7] = eye[j] - radius;
    }
    true
}

pub fn merge_nearby_visibility(
    output: &mut [u32],
    nearby: &[u32],
    bounds: &[f32],
    count: u32,
    eye: &[f32; 3],
    radius: f32,
    max_added: u32,
) -> u32 {
    if count > 4096 || !radius.is_finite() || !(4.0..=64.0).contains(&radius) {
        return 0;
    }
    let words = ((count + 31) / 32) as usize;
    if output.len() < words || nearby.len() < words || bounds.len() < (count as usize) * 6 {
        return 0;
    }
    let cap = max_added.min(32) as usize;
    let mut ids = [0u32; 32];
    let mut distances = [0.0f32; 32];
    let mut used = 0usize;
    for i in 0..count {
        if cap == 0 {
            break;
        }
        let bit = 1u32 << (i % 32);
        let word = (i / 32) as usize;
        if (output[word] & bit) != 0 || (nearby[word] & bit) == 0 {
            continue;
        }
        let box_slice = &bounds[(6 * i) as usize..(6 * i + 6) as usize];
        let mut valid = true;
        let mut distance = 0.0f32;
        for j in 0..3 {
            if !box_slice[j].is_finite()
                || !box_slice[j + 3].is_finite()
                || box_slice[j] > box_slice[j + 3]
            {
                valid = false;
                break;
            }
            let d = (box_slice[j] - eye[j]).max(0.0f32.max(eye[j] - box_slice[j + 3]));
            distance += d * d;
        }
        if !valid || !distance.is_finite() || distance > radius * radius {
            continue;
        }
        let mut pos = 0usize;
        while pos < used && distances[pos] <= distance {
            pos += 1;
        }
        if pos >= cap {
            continue;
        }
        let end = used.min(cap - 1);
        for j in (pos + 1..=end).rev() {
            ids[j] = ids[j - 1];
            distances[j] = distances[j - 1];
        }
        ids[pos] = i;
        distances[pos] = distance;
        used = (used + 1).min(cap);
    }
    for j in 0..used {
        let id = ids[j];
        output[(id / 32) as usize] |= 1u32 << (id % 32);
    }
    used as u32
}

pub unsafe fn copy_visibility_candidates(
    input: *const u32,
    output: *mut u32,
    count: u32,
) -> bool {
    if count > 1_048_576 || (count != 0 && (input.is_null() || output.is_null())) {
        return false;
    }
    let words = ((count + 31) / 32) as usize;
    if words != 0 {
        std::ptr::copy(input, output, words);
        if count % 32 != 0 {
            let last = output.add(words - 1);
            *last &= (1u32 << (count % 32)) - 1;
        }
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Smart360Config {
    pub enabled: bool,
    pub native_shadow_optimization: bool,
    pub depth_pass_optimization: bool,
    pub offscreen_depth_skip: bool,
    pub depth_min_primitives: u32,
    pub cull_rear_particles: bool,
    pub near_distance: f32,
    pub medium_distance: f32,
    pub far_distance: f32,
    pub close_min_radius: f32,
    pub near_min_radius: f32,
    pub medium_min_radius: f32,
    pub far_min_radius: f32,
    pub hysteresis: f32,
    pub sun_aware: bool,
    pub preserve_reflections: bool,
    pub preserve_lights: bool,
    pub preserve_emissives: bool,
    pub architecture_lod: bool,
    pub emissive_lod: bool,
    pub diagnostics: bool,
}

impl Default for Smart360Config {
    fn default() -> Self {
        Self {
            enabled: true,
            native_shadow_optimization: true,
            depth_pass_optimization: true,
            offscreen_depth_skip: true,
            depth_min_primitives: 0,
            cull_rear_particles: true,
            near_distance: 40.0,
            medium_distance: 150.0,
            far_distance: 350.0,
            close_min_radius: 0.45,
            near_min_radius: 2.0,
            medium_min_radius: 7.5,
            far_min_radius: 20.0,
            hysteresis: 0.15,
            sun_aware: true,
            preserve_reflections: true,
            preserve_lights: true,
            preserve_emissives: true,
            architecture_lod: true,
            emissive_lod: true,
            diagnostics: true,
        }
    }
}

impl Smart360Config {
    pub fn sanitized(mut self) -> Self {
        let clamp_f = |v: f32, lo: f32, hi: f32, fallback: f32| -> f32 {
            if v.is_finite() {
                v.clamp(lo, hi)
            } else {
                fallback
            }
        };
        self.depth_min_primitives = self.depth_min_primitives.min(4096);
        self.near_distance = clamp_f(self.near_distance, 5.0, 200.0, 40.0);
        self.medium_distance = clamp_f(
            self.medium_distance,
            self.near_distance + 20.0,
            1000.0,
            150.0f32.max(self.near_distance + 20.0),
        );
        self.far_distance = clamp_f(
            self.far_distance,
            self.medium_distance + 50.0,
            5000.0,
            350.0f32.max(self.medium_distance + 50.0),
        );
        self.close_min_radius = clamp_f(self.close_min_radius, 0.0, 5.0, 0.45);
        self.near_min_radius = clamp_f(
            self.near_min_radius,
            self.close_min_radius,
            20.0,
            2.0f32.max(self.close_min_radius),
        );
        self.medium_min_radius = clamp_f(
            self.medium_min_radius,
            self.near_min_radius,
            50.0,
            7.5f32.max(self.near_min_radius),
        );
        self.far_min_radius = clamp_f(
            self.far_min_radius,
            self.medium_min_radius,
            150.0,
            20.0f32.max(self.medium_min_radius),
        );
        self.hysteresis = clamp_f(self.hysteresis, 0.0, 0.45, 0.15);
        self
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Smart360Camera {
    pub eye: [f32; 3],
    pub forward: [f32; 3],
    pub near_z: f32,
    pub far_z: f32,
    /// Normalized outward-facing frustum planes (`dot(n, p) + d <= 0` is inside).
    pub planes: [[f32; 4]; 6],
}

#[derive(Clone, Copy, Debug)]
pub struct Smart360Sun {
    /// Unit light travel vector pointing FROM the sun TOWARD the scene (`ray[1] < 0` above horizon).
    pub ray: [f32; 3],
    /// Sun elevation above horizon in degrees (`0..90` daytime).
    pub elevation_deg: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Smart360Stats {
    pub total_candidates: u64,
    pub visible_candidates: u64,
    pub reflection_candidates: u64,
    pub shadow_casters: u64,
    pub emissive_candidates: u64,
    pub rejected_by_distance: u64,
    pub rejected_by_size: u64,
    pub rejected_by_contribution: u64,
    pub invalid_bounds: u64,
    pub cache_hits: u64,
    pub cache_misses: u64,
}

#[derive(Default)]
pub struct Smart360History {
    pub valid: bool,
    pub last_eye: [f32; 3],
    pub last_forward: [f32; 3],
    pub last_bounds_id: usize,
    pub last_count: u32,
    pub last_tick: u32,
    pub kept_bits: Vec<u32>,
}

impl Smart360History {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn invalidate(&mut self) {
        self.valid = false;
        self.kept_bits.fill(0);
    }

    /// Returns `true` if prior frame's temporal state is coherent and usable for hysteresis.
    /// Immediately resets on sharp camera turns (>45°), teleports (>25m), stale gaps (>250ms),
    /// or candidate buffer changes.
    pub fn prepare_frame(
        &mut self,
        eye: [f32; 3],
        forward: [f32; 3],
        bounds_id: usize,
        count: u32,
        now_tick: u32,
    ) -> bool {
        let words = ((count + 31) / 32) as usize;
        if self.kept_bits.len() < words {
            self.kept_bits.resize(words, 0);
        }
        let coherent = if self.valid
            && self.last_bounds_id == bounds_id
            && self.last_count == count
            && now_tick.wrapping_sub(self.last_tick) <= 250
        {
            let dx = eye[0] - self.last_eye[0];
            let dy = eye[1] - self.last_eye[1];
            let dz = eye[2] - self.last_eye[2];
            let move_sq = dx * dx + dy * dy + dz * dz;
            let cos_turn = forward[0] * self.last_forward[0]
                + forward[1] * self.last_forward[1]
                + forward[2] * self.last_forward[2];
            move_sq <= 25.0 * 25.0 && cos_turn >= 0.70710677
        } else {
            false
        };
        if !coherent {
            self.kept_bits[..words].fill(0);
            self.valid = false;
        }
        coherent
    }

    pub fn commit_frame(
        &mut self,
        eye: [f32; 3],
        forward: [f32; 3],
        bounds_id: usize,
        count: u32,
        now_tick: u32,
    ) {
        self.last_eye = eye;
        self.last_forward = forward;
        self.last_bounds_id = bounds_id;
        self.last_count = count;
        self.last_tick = now_tick;
        self.valid = true;
    }
}

/// V57 F6 mode cycle: `0 <-> 4` (Native <-> Smart 360°) when Smart 360° is enabled,
/// else `0 <-> 3`. Mode 3 remains available via manual `Mode=3` in `prototype_rtx.ini`.
#[inline]
pub fn next_f6_visibility_mode(current: i32, smart360_enabled: bool) -> i32 {
    if smart360_enabled {
        if current == 4 {
            0
        } else {
            4
        }
    } else if current != 0 {
        0
    } else {
        3
    }
}

/// Extract exact camera pose and normalized outward-facing frustum planes from a verified
/// perspective visibility task's 6 planes (`is_renderer_perspective_view` math).
pub fn extract_smart360_camera(planes: &[f32]) -> Option<Smart360Camera> {
    if planes.len() < 24 {
        return None;
    }
    let mut p = [[0.0f64; 4]; 6];
    let mut norm_f32 = [[0.0f32; 4]; 6];
    for i in 0..6 {
        let mut n = 0.0f64;
        for j in 0..4 {
            let v = planes[4 * i + j];
            if !v.is_finite() {
                return None;
            }
            p[i][j] = v as f64;
            if j < 3 {
                n += p[i][j] * p[i][j];
            }
        }
        n = n.sqrt();
        if !(1e-6..=10000.0).contains(&n) {
            return None;
        }
        for j in 0..4 {
            p[i][j] /= n;
            norm_f32[i][j] = p[i][j] as f32;
        }
    }
    let dot = |a: &[f64], b: &[f64]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: &[f64], b: &[f64]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    if dot(&p[4], &p[5]) > -0.9999 {
        return None;
    }
    let bc = cross(&p[1], &p[2]);
    let ca = cross(&p[2], &p[0]);
    let ab = cross(&p[0], &p[1]);
    let determinant = dot(&p[0], &bc);
    if determinant.abs() < 1e-8 {
        return None;
    }
    let mut eye = [0.0f64; 3];
    let mut largest = 0.0f64;
    for j in 0..3 {
        eye[j] = (-p[0][3] * bc[j] - p[1][3] * ca[j] - p[2][3] * ab[j]) / determinant;
        if !eye[j].is_finite() || eye[j].abs() > 1_000_000.0 {
            return None;
        }
        largest = largest.max(eye[j].abs());
    }
    if (dot(&p[3], &eye) + p[3][3]).abs() > 0.02 + largest * 1e-6 {
        return None;
    }
    let near_z = dot(&p[4], &eye) + p[4][3];
    let far_z = -(dot(&p[5], &eye) + p[5][3]);
    if !(near_z > 0.0 && far_z > near_z && far_z <= 1_000_000.0) {
        return None;
    }
    // Plane 5 is the outward-facing far plane, so its normal equals the camera forward vector.
    let fwd = [norm_f32[5][0], norm_f32[5][1], norm_f32[5][2]];
    let fwd_len = (fwd[0] * fwd[0] + fwd[1] * fwd[1] + fwd[2] * fwd[2]).sqrt();
    if !fwd_len.is_finite() || fwd_len < 1e-5 {
        return None;
    }
    Some(Smart360Camera {
        eye: [eye[0] as f32, eye[1] as f32, eye[2] as f32],
        forward: [fwd[0] / fwd_len, fwd[1] / fwd_len, fwd[2] / fwd_len],
        near_z: near_z as f32,
        far_z: far_z as f32,
        planes: norm_f32,
    })
}

/// V57 tightened stepped distance -> minimum bounding-sphere radius threshold outside the primary
/// frustum:
///   0-40 m -> 0.45 m | 40-150 m -> 2.0 m | 150-350 m -> 7.5 m | >350 m -> 20.0 m
#[inline]
pub fn smart360_min_radius(distance: f32, cfg: &Smart360Config) -> f32 {
    if distance <= cfg.near_distance {
        return cfg.close_min_radius;
    }
    if distance <= cfg.medium_distance {
        return cfg.near_min_radius;
    }
    if distance <= cfg.far_distance {
        return cfg.medium_min_radius;
    }
    cfg.far_min_radius
}

/// Sun-aware shadow caster test for objects behind or outside the camera frustum.
/// Projects the object's bounding volume along `sun.ray` (sun -> ground) using dynamic shadow length
/// from object height and sun elevation (no short hard radius cap) and clips the swept ray against
/// the camera's 6 frustum planes and the near-player bubble.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn is_sun_shadow_caster(
    min_y: f32,
    max_y: f32,
    center: [f32; 3],
    radius: f32,
    dist_to_eye: f32,
    camera: &Smart360Camera,
    sun: &Smart360Sun,
    cfg: &Smart360Config,
    hysteresis_scale: f32,
) -> bool {
    // Sun must be above the horizon (`ray.y < -0.02`, pointing downward).
    let sin_el = -sun.ray[1];
    if !sin_el.is_finite() || sin_el < 0.02 {
        return false;
    }
    let height = (max_y - min_y).max(0.0);
    // Low-sun boost (<25°): expand reach and relax caster size for skyscrapers at sunset/sunrise.
    let low_sun_factor = ((25.0 - sun.elevation_deg) / 20.0).clamp(0.0, 1.0);
    let min_caster_r = if dist_to_eye <= 80.0 {
        0.55
    } else if dist_to_eye <= 240.0 {
        1.5
    } else if dist_to_eye <= 600.0 {
        4.0 - 1.2 * low_sun_factor
    } else {
        8.0 - 2.5 * low_sun_factor
    } * hysteresis_scale;

    // Require meaningful physical size so distant tiny debris never triggers shadow preservation.
    if radius < min_caster_r && height < min_caster_r * 1.5 {
        return false;
    }

    // Dynamic shadow cast length: height / sin(elevation), also accounting for buildings towering
    // above the player when gliding/wall-running.
    let sin_clamped = sin_el.clamp(0.045, 1.0);
    let rel_top = (max_y - (camera.eye[1] - 45.0)).max(height).max(radius);
    let max_reach = 1400.0 + 1200.0 * low_sun_factor;
    let shadow_len = (rel_top / sin_clamped).min(max_reach) * (2.0 - hysteresis_scale);
    if shadow_len <= 0.5 {
        return false;
    }

    // 1) Does the shadow ray pass through the near-player bubble?
    let bubble_r = (cfg.near_distance.max(55.0) + 35.0 * low_sun_factor) * (2.0 - hysteresis_scale);
    let to_eye = [
        camera.eye[0] - center[0],
        camera.eye[1] - center[1],
        camera.eye[2] - center[2],
    ];
    let t_eye = (to_eye[0] * sun.ray[0] + to_eye[1] * sun.ray[1] + to_eye[2] * sun.ray[2])
        .clamp(0.0, shadow_len);
    let rx = to_eye[0] - t_eye * sun.ray[0];
    let ry = to_eye[1] - t_eye * sun.ray[1];
    let rz = to_eye[2] - t_eye * sun.ray[2];
    let hit_r = radius + bubble_r;
    if rx * rx + ry * ry + rz * rz <= hit_r * hit_r {
        return true;
    }

    // 2) Exact 6-plane Cyrus-Beck clip of the inflated shadow ray segment against the visible
    // camera frustum up to a dynamic shadow-receiver horizon (widened at low sun elevation).
    let receiver_dist = (280.0 + 620.0 * low_sun_factor).min(camera.far_z);
    let inflate = radius * (1.15 + 0.35 * low_sun_factor) * (2.0 - hysteresis_scale);
    let mut t_min = 0.0f32;
    let mut t_max = shadow_len;
    for i in 0..6usize {
        let pl = camera.planes[i];
        let mut d_plane = pl[3];
        if i == 5 && camera.far_z > receiver_dist {
            // Pull outward far plane closer to `receiver_dist` from eye.
            d_plane += camera.far_z - receiver_dist;
        }
        let dist0 = pl[0] * center[0] + pl[1] * center[1] + pl[2] * center[2] + d_plane - inflate;
        let denom = pl[0] * sun.ray[0] + pl[1] * sun.ray[1] + pl[2] * sun.ray[2];
        if denom.abs() < 1e-6 {
            if dist0 > 0.0 {
                return false;
            }
        } else if denom > 0.0 {
            let t = -dist0 / denom;
            if t < t_max {
                t_max = t;
            }
        } else {
            let t = -dist0 / denom;
            if t > t_min {
                t_min = t;
            }
        }
        if t_min > t_max {
            return false;
        }
    }
    true
}

/// Evaluate Smart 360° culling over active `input` candidates given the exact native frustum
/// bitmask (`native_visible`) and per-candidate AABBs (`bounds`, 6 floats per candidate).
///
/// Guarantees:
/// - 100% lossless retention of every bit in `native_visible`.
/// - Safe KEEP fallback ONLY for invalid/corrupt bounds (NaN/Inf, inverted min>max, zero radius).
/// - Real stepped distance/radius culling for valid bounds outside the primary frustum.
/// - Dynamic sun-aware shadow casters, architectural reflections, emissives, and temporal hysteresis.
/// - Zero heap allocations.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_smart360_candidates(
    input: &[u32],
    native_visible: &[u32],
    bounds: &[f32],
    count: u32,
    camera: &Smart360Camera,
    sun: Option<Smart360Sun>,
    cfg: &Smart360Config,
    mut history: Option<&mut Smart360History>,
    now_tick: u32,
    bounds_id: usize,
    out_combined: &mut [u32],
    out_extra: &mut [u32],
) -> Smart360Stats {
    let mut stats = Smart360Stats::default();
    let words = ((count + 31) / 32) as usize;
    if count == 0
        || input.len() < words
        || native_visible.len() < words
        || out_combined.len() < words
        || out_extra.len() < words
        || bounds.len() < (count as usize) * 6
    {
        return stats;
    }

    let coherent = match history.as_deref_mut() {
        Some(h) => h.prepare_frame(camera.eye, camera.forward, bounds_id, count, now_tick),
        None => false,
    };
    let hyst_keep = 1.0 - cfg.hysteresis;
    let hyst_dist = 1.0 + cfg.hysteresis;
    let tail_mask = if count % 32 == 0 {
        u32::MAX
    } else {
        (1u32 << (count % 32)) - 1
    };

    for w in 0..words {
        let valid_bits = if w + 1 == words { tail_mask } else { u32::MAX };
        let active_word = input[w] & valid_bits;
        let native_word = native_visible[w] & active_word;
        let prev_word = if coherent {
            history.as_deref().map_or(0, |h| h.kept_bits[w])
        } else {
            0
        };

        let mut combined_word = native_word;
        let mut extra_word = 0u32;
        let mut next_hist_word = 0u32;

        let mut rem = active_word;
        while rem != 0 {
            let bit_idx = rem.trailing_zeros();
            let bit = 1u32 << bit_idx;
            rem &= rem - 1;
            let idx = (w as u32) * 32 + bit_idx;
            stats.total_candidates += 1;

            let in_frustum = (native_word & bit) != 0;
            if in_frustum {
                // Primary camera frustum stays 100% lossless in `combined_word` (already seeded
                // from `native_word`), while staying out of `extra_word` so native forward
                // occlusion culling continues to remove occluded forward clutter.
                stats.visible_candidates += 1;
                continue;
            }

            let b = &bounds[(6 * idx) as usize..(6 * idx + 6) as usize];
            let (min_x, min_y, min_z, max_x, max_y, max_z) = (b[0], b[1], b[2], b[3], b[4], b[5]);
            let valid_box = min_x.is_finite()
                && min_y.is_finite()
                && min_z.is_finite()
                && max_x.is_finite()
                && max_y.is_finite()
                && max_z.is_finite()
                && min_x <= max_x
                && min_y <= max_y
                && min_z <= max_z;

            if !valid_box {
                stats.invalid_bounds += 1;
                combined_word |= bit;
                extra_word |= bit;
                continue;
            }

            let ex = (max_x - min_x) * 0.5;
            let ey = (max_y - min_y) * 0.5;
            let ez = (max_z - min_z) * 0.5;
            let radius_sq = ex * ex + ey * ey + ez * ez;
            if !radius_sq.is_finite() || radius_sq <= 0.0 {
                // Corrupt/zero-volume bounds: safe fallback KEEP.
                stats.invalid_bounds += 1;
                combined_word |= bit;
                extra_word |= bit;
                continue;
            }
            let radius = radius_sq.sqrt();
            if !radius.is_finite() || radius <= 0.0 {
                stats.invalid_bounds += 1;
                combined_word |= bit;
                extra_word |= bit;
                continue;
            }

            // Nearest-point distance from camera eye to AABB.
            let dx = (min_x - camera.eye[0]).max(0.0f32.max(camera.eye[0] - max_x));
            let dy = (min_y - camera.eye[1]).max(0.0f32.max(camera.eye[1] - max_y));
            let dz = (min_z - camera.eye[2]).max(0.0f32.max(camera.eye[2] - max_z));
            let dist_sq = dx * dx + dy * dy + dz * dz;
            if !dist_sq.is_finite() {
                stats.invalid_bounds += 1;
                combined_word |= bit;
                extra_word |= bit;
                continue;
            }
            let dist = dist_sq.sqrt();

            // Track hysteresis coherence for candidates outside the primary frustum.
            let was_kept = (prev_word & bit) != 0;
            if coherent {
                stats.cache_hits += 1;
            } else {
                stats.cache_misses += 1;
            }
            let h_scale = if was_kept { hyst_keep } else { 1.0 };
            let effective_dist = if was_kept { dist / hyst_dist } else { dist };
            let height = max_y - min_y;
            let horiz = (max_x - min_x).max(max_z - min_z);
            let center = [min_x + ex, min_y + ey, min_z + ez];

            // 0) V59 Close interior / USD lamp-anchor protection bubble & road/horizon safety:
            //    - Never drop near objects inside 16 m (32 m diameter room!) by `minR` when
            //      `preserve_lights` is enabled: small ceiling lamps (e.g., Morgue), light
            //      fixtures, vehicle chassis parts, and custom USD light anchors stay alive
            //      when the player turns away, while distant 20-40 m outdoor clutter still culls.
            //    - Never drop large road/terrain/horizon meshes (`radius >= 45 m` at any distance,
            //      or flat road slabs `horiz >= 24 m` within `far_distance * 1.25`) so roads
            //      beneath the player and distant skyline horizon blocks never flicker or vanish.
            let close_anchor_bubble = if cfg.preserve_lights { 16.0 } else { 0.0 };
            let protected_anchor = dist <= close_anchor_bubble
                || radius >= 45.0
                || (horiz >= 24.0 && effective_dist <= cfg.far_distance * 1.25);

            // 1) Stepped distance / bounding-radius rule (outside the close anchor bubble).
            let req_radius = smart360_min_radius(effective_dist, cfg) * h_scale;
            let mut keep_smart = protected_anchor || radius >= req_radius;
            let mut rejected_contrib = false;

            // Architecture LOD angular-contribution gate beyond far horizon (750m): prevents tiny
            // distant slivers 1.5-3 km behind the camera from slipping through.
            let arch_lod_dist = cfg.far_distance.max(750.0);
            if keep_smart && !protected_anchor && cfg.architecture_lod && effective_dist > arch_lod_dist {
                let min_angular = 0.028 * h_scale;
                if radius < dist * min_angular {
                    keep_smart = false;
                    rejected_contrib = true;
                }
            }

            let mut is_reflection = false;
            let mut is_shadow = false;
            let mut is_emissive = false;

            if keep_smart {
                if cfg.preserve_reflections && (height >= 20.0 || radius >= 15.0) {
                    is_reflection = true;
                }
            } else {
                // 2) Dominant architectural reflection casters (skyline towers for glass/water/cars).
                if cfg.preserve_reflections {
                    let refl_ok = if effective_dist <= cfg.far_distance {
                        height >= 28.0 * h_scale && radius >= 12.0 * h_scale
                    } else if effective_dist <= arch_lod_dist {
                        height >= 42.0 * h_scale && radius >= 18.0 * h_scale
                    } else if !cfg.architecture_lod {
                        height >= 55.0 * h_scale && radius >= cfg.far_min_radius * h_scale
                    } else {
                        height >= 65.0 * h_scale
                            && radius >= (dist * 0.032 * h_scale).max(24.0 * h_scale)
                    };
                    if refl_ok {
                        keep_smart = true;
                        is_reflection = true;
                    }
                }

                // 3) Sun-aware shadow casters (dynamic height + elevation ray intersection).
                if !keep_smart && cfg.sun_aware {
                    if let Some(ref s) = sun {
                        if is_sun_shadow_caster(
                            min_y,
                            max_y,
                            center,
                            radius,
                            dist,
                            camera,
                            s,
                            cfg,
                            h_scale,
                        ) {
                            keep_smart = true;
                            is_shadow = true;
                        }
                    }
                }

                // 4) Large architectural emissive facades (windows / city skyline glow).
                if !keep_smart && cfg.preserve_emissives {
                    let max_emissive_dist = if cfg.emissive_lod {
                        cfg.medium_distance.max(200.0) * (if was_kept { hyst_dist } else { 1.0 })
                    } else {
                        cfg.far_distance * (if was_kept { hyst_dist } else { 1.0 })
                    };
                    if dist <= max_emissive_dist
                        && height >= 16.0 * h_scale
                        && horiz >= 10.0 * h_scale
                    {
                        keep_smart = true;
                        is_emissive = true;
                    }
                }
            }

            if keep_smart {
                combined_word |= bit;
                extra_word |= bit;
                next_hist_word |= bit;
                if is_reflection {
                    stats.reflection_candidates += 1;
                }
                if is_shadow {
                    stats.shadow_casters += 1;
                }
                if is_emissive {
                    stats.emissive_candidates += 1;
                }
            } else if rejected_contrib {
                stats.rejected_by_contribution += 1;
            } else if dist > cfg.far_distance {
                stats.rejected_by_distance += 1;
            } else {
                stats.rejected_by_size += 1;
            }
        }

        out_combined[w] = combined_word;
        out_extra[w] = extra_word;
        if let Some(h) = history.as_deref_mut() {
            h.kept_bits[w] = next_hist_word;
        }
    }

    if let Some(h) = history {
        h.commit_frame(camera.eye, camera.forward, bounds_id, count, now_tick);
    }
    stats
}

/// Behind-camera distance LOD filter for extra additive `facade_glow` overlay passes in Smart 360°.
/// Never culls facades in the forward hemisphere (`dot >= -0.25 * dist`) or near/midground facades.
#[inline]
pub fn should_cull_rear_emissive(
    world_pos: [f32; 3],
    cam_eye: [f32; 3],
    cam_forward: [f32; 3],
    lod: bool,
    cfg: &Smart360Config,
) -> bool {
    if !cfg.emissive_lod {
        return false;
    }
    for &v in world_pos.iter().chain(cam_eye.iter()).chain(cam_forward.iter()) {
        if !v.is_finite() {
            return false;
        }
    }
    let dx = world_pos[0] - cam_eye[0];
    let dy = world_pos[1] - cam_eye[1];
    let dz = world_pos[2] - cam_eye[2];
    let dist_sq = dx * dx + dy * dy + dz * dz;
    let dist = dist_sq.sqrt();
    if dist <= cfg.near_distance {
        return false;
    }
    let dot_fwd = dx * cam_forward[0] + dy * cam_forward[1] + dz * cam_forward[2];
    // Preserve everything in front or to the sides (forward ~210° arc).
    if dot_fwd >= -0.25 * dist {
        return false;
    }
    if !cfg.preserve_emissives {
        return true;
    }
    // Behind camera: keep near/midground LOD glowing facades for reflections and ambient city glow,
    // cull distant rear LOD facade overlay spam beyond `medium_distance` (150-220m).
    let max_rear_dist = if lod {
        cfg.medium_distance.max(180.0)
    } else {
        cfg.medium_distance.max(220.0)
    };
    dist > max_rear_dist
}

/// Returns `Some([tx, ty, tz])` ONLY for placed/instanced world matrices whose translation is
/// non-origin. World-space baked city chunks (such as `60F8D2801374E3BB` LOD facades) pass an
/// identity world matrix (`translation = [0, 0, 0]`); returning `None` prevents misclassifying
/// buildings directly in front of the camera as being located at the map origin `(0, 0, 0)`.
#[inline]
pub fn world_pos_if_placed(world: &[[f32; 4]; 4]) -> Option<[f32; 3]> {
    let tx = world[3][0];
    let ty = world[3][1];
    let tz = world[3][2];
    if !tx.is_finite() || !ty.is_finite() || !tz.is_finite() {
        return None;
    }
    if tx.abs() < 1.0e-3 && ty.abs() < 1.0e-3 && tz.abs() < 1.0e-3 {
        return None;
    }
    Some([tx, ty, tz])
}

/// Conservative clip-space offscreen test for `zfill` (`p3dWorldViewProjectionMatrix`) draws.
/// - If `wvp == main_vp` (world-space baked geometry with identity world matrix), returns `false`.
/// - Otherwise (`World != I`), checks whether the object's transformed local origin `(wvp[3])` is
///   strictly behind or far outside the screen frustum with a generous safety margin (`35 m` + 45%).
#[inline]
pub fn is_zfill_wvp_offscreen(wvp: &[[f32; 4]; 4], main_vp: &[[f32; 4]; 4]) -> bool {
    let mut same_as_vp = true;
    for r in 0..4 {
        for c in 0..4 {
            let a = wvp[r][c];
            let b = main_vp[r][c];
            if !a.is_finite() || !b.is_finite() {
                return false;
            }
            if (a - b).abs() > 1.0e-3 * (1.0 + b.abs()) {
                same_as_vp = false;
            }
        }
    }
    if same_as_vp {
        return false;
    }
    let cx = wvp[3][0];
    let cy = wvp[3][1];
    let cw = wvp[3][3];
    // Account for world-matrix scale on local bounds (conservative 35m local half-extent).
    let row_scale = |row: &[f32; 4]| {
        (row[0] * row[0] + row[1] * row[1] + row[2] * row[2] + row[3] * row[3]).sqrt()
    };
    let max_scale = row_scale(&wvp[0])
        .max(row_scale(&wvp[1]))
        .max(row_scale(&wvp[2]))
        .clamp(1.0, 20.0);
    let margin = 35.0 * max_scale;
    if cw < -margin {
        return true;
    }
    let bound = cw.max(0.0) * 1.45 + margin;
    cx.abs() > bound || cy.abs() > bound
}

/// Behind-camera filter for heavy translucent particles (`smoke_bridge`, `softSprites`, `directSprites`).
/// Always preserves everything in front, to the sides, and within 25 m around the player.
#[inline]
pub fn should_cull_rear_particle(
    world_pos: [f32; 3],
    cam_eye: [f32; 3],
    cam_forward: [f32; 3],
    cfg: &Smart360Config,
) -> bool {
    if !cfg.cull_rear_particles {
        return false;
    }
    for &v in world_pos.iter().chain(cam_eye.iter()).chain(cam_forward.iter()) {
        if !v.is_finite() {
            return false;
        }
    }
    let dx = world_pos[0] - cam_eye[0];
    let dy = world_pos[1] - cam_eye[1];
    let dz = world_pos[2] - cam_eye[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    if dist <= 25.0 {
        return false;
    }
    let dot_fwd = dx * cam_forward[0] + dy * cam_forward[1] + dz * cam_forward[2];
    dot_fwd < -0.35 * dist
}
