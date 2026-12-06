// Pure policy for translating `prototypeenginef.dll` `pure3d::Light` entries into
// Remix Plus v2.0.0 (`Remix API 1.0.0`) sphere/spot lights:
// - NaN/Inf/degenerate rejection
// - Paired vehicle headlight/taillight splitting along `±right`
// - Smart 360° front/rear distance budgeting & `intensity / dist²` prioritization
// - Handle lifecycle cache (`LightHandleCache`) honoring the 32-bit bridge lifetime rule
//   (`Present` drops same-frame `CreateLight` matching a destroyed `hash`, so updated lights
//   always bump their generation into `api_hash`).

use crate::policy::remix_api_policy::RemixApiConfig;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineLightType {
    Point = 3,
    Spot = 4,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RawEngineLight {
    pub source_id: u64,
    pub name_hash: u32,
    /// Pure3D 64-bit entity `tUID` (`pure3d::Light + 0x08..+0x0F`). `0` on anonymous map fill lights.
    pub tuid: u64,
    pub light_type: EngineLightType,
    pub position: [f32; 3],
    pub direction: [f32; 3],
    pub right: [f32; 3],
    pub color_rgb: [f32; 3],
    pub intensity: f32,
    pub diffuse_mult: f32,
    pub atten_type: u32,
    pub range_start: f32,
    pub range_end: f32,
    pub inner_cone_full_rad: f32,
    pub outer_cone_delta_rad: f32,
    pub softness: f32,
    pub is_dynamic: bool,
    /// `pure3d::Light + 0x160`: casts native shadows (`sh160 != 0`).
    pub is_shadow_caster: bool,
    /// `pure3d::Light + 0x190`: static map light flag set by `LightLoader` (`1` on static map lights).
    pub flag_190: u8,
    /// `pure3d::Light + 0x20C`: light group/layer mask (`0` on anonymous fill spheres; `0xFFFFFFFF` on prop lamps).
    pub light_group: u32,
    /// `pure3d::Light + 0x216`: auxiliary prop/attachment flag (`0` on anonymous fill spheres; `1` on prop lamps).
    pub flag_216: u8,
    /// `pure3d::Light + 0x210 != NULL`: has `LightUserData` / `ProtoLightUserData` (FX `cat18=0` or TOD `cat18=1`).
    pub has_user_data: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConvertedApiLight {
    pub stable_id: u64,
    pub is_spot: bool,
    pub is_dynamic: bool,
    pub is_rear: bool,
    pub position: [f32; 3],
    pub radius: f32,
    pub radiance: [f32; 3],
    pub direction: [f32; 3],
    pub cone_angle_deg: f32,
    pub cone_softness: f32,
    pub focus_exponent: f32,
    pub volumetric_scale: f32,
    pub priority_score: f32,
}

#[derive(Clone, Debug, Default)]
pub struct LightBudgetResult {
    pub lights: Vec<ConvertedApiLight>,
    pub point_count: u32,
    pub spot_count: u32,
    pub rear_kept: u32,
    pub rejected_invalid: u32,
    pub rejected_distance: u32,
    pub filtered_road_fill: u32,
    pub split_pairs: u32,
}

#[derive(Clone, Copy, Debug)]
struct TrackedPointState {
    last_pos: [f32; 3],
    last_intensity: f32,
    dynamic_seen: bool,
    last_seen_frame: u64,
}

/// Cross-frame motion & flicker detector for `EngineLightType::Point` lights.
/// Marks any Point light that moves (`> 0.08 m`) or fluctuates in intensity (`> 6%`) as dynamic
/// (explosions, fire, gunfire, vehicles, sirens) so it is NEVER touched by the static road-fill filter.
#[derive(Clone, Debug, Default)]
pub struct DynamicPointTracker {
    frame: u64,
    entries: HashMap<u64, TrackedPointState>,
}

impl DynamicPointTracker {
    pub fn new() -> Self {
        Self {
            frame: 0,
            entries: HashMap::with_capacity(128),
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.frame = 0;
    }

    pub fn begin_frame(&mut self) {
        self.frame = self.frame.wrapping_add(1);
    }

    pub fn observe_point(&mut self, source_id: u64, pos: [f32; 3], intensity: f32) -> bool {
        let cur = self.frame;
        if let Some(st) = self.entries.get_mut(&source_id) {
            st.last_seen_frame = cur;
            let dx = pos[0] - st.last_pos[0];
            let dy = pos[1] - st.last_pos[1];
            let dz = pos[2] - st.last_pos[2];
            let moved_sq = dx * dx + dy * dy + dz * dz;
            let int_diff = (intensity - st.last_intensity).abs();
            let int_base = intensity.abs().max(st.last_intensity.abs()).max(1e-3);
            if moved_sq > 0.08 * 0.08 || int_diff > int_base * 0.06 {
                st.dynamic_seen = true;
            }
            st.last_pos = pos;
            st.last_intensity = intensity;
            st.dynamic_seen
        } else {
            self.entries.insert(
                source_id,
                TrackedPointState {
                    last_pos: pos,
                    last_intensity: intensity,
                    dynamic_seen: false,
                    last_seen_frame: cur,
                },
            );
            false
        }
    }

    pub fn sweep_stale(&mut self) {
        let cur = self.frame;
        self.entries
            .retain(|_, st| cur.saturating_sub(st.last_seen_frame) <= 30);
    }

    #[inline]
    pub fn is_dynamic_seen(&self, source_id: u64) -> bool {
        self.entries
            .get(&source_id)
            .map_or(false, |st| st.dynamic_seen)
    }
}

/// Computes normalized RGB saturation `(max - min) / max` in `[0.0, 1.0]`.
#[inline]
pub fn rgb_saturation(rgb: [f32; 3]) -> f32 {
    let r = rgb[0].max(0.0);
    let g = rgb[1].max(0.0);
    let b = rgb[2].max(0.0);
    let mx = r.max(g).max(b);
    if !mx.is_finite() || mx <= 1e-5 {
        return 0.0;
    }
    let mn = r.min(g).min(b);
    ((mx - mn) / mx).clamp(0.0, 1.0)
}

/// Returns `true` if the `pure3d::Light` engine metadata matches an anonymous static non-shadow
/// city fill sphere (`userData == null`, `f190 == 1`, `tUID == 0`, `grp20C == 0`, `f216 == 0`,
/// `sh160 == 0`). Any light with a `tUID`, group mask, prop flag, shadow caster flag, `f190 == 0`,
/// or `ProtoLightUserData` (FX/TimeOfDay) returns `false` and is ALWAYS preserved.
#[inline]
pub fn is_anonymous_static_fill_metadata(raw: &RawEngineLight) -> bool {
    !raw.has_user_data
        && raw.flag_190 == 1
        && raw.tuid == 0
        && raw.light_group == 0
        && raw.flag_216 == 0
        && !raw.is_shadow_caster
}

/// Surgical filter for Prototype's anonymous static road/high-altitude city fill Point spheres.
/// Verified against live `[LIGHT-DUMP]` captures:
/// - Drops ONLY static `Point` (`raw_type == 3`) lights where ALL conditions hold simultaneously:
///   1. `userData == null` (not FX `cat18=0` and not TimeOfDay `cat18=1`);
///   2. `f190 == 1` and stationary (`!is_moving_or_flickering`);
///   3. `tUID == 0 && grp20C == 0 && f216 == 0 && sh160 == 0`;
///   4. `effective_range >= cfg.lights_road_fill_min_range` (default `25.0 m`);
///   5. `rgb_saturation(color_rgb) <= cfg.lights_road_fill_max_saturation` (default `0.60`);
///   6. `intensity <= 4.0` (never touches extreme flash cores).
/// - Preserves ALL Spot lights (entrances, storefronts, headlights), ALL prop/named/grouped/shadow
///   lights, ALL FX lights (`userData != null` or `f190 == 0`), ALL moving/flickering lights, and
///   ALL compact local/neon Point lamps (`end < min_range` or `sat > max_sat`).
#[inline]
pub fn is_fake_road_fill_point_light(
    raw: &RawEngineLight,
    effective_range: f32,
    is_moving_or_flickering: bool,
    cfg: &RemixApiConfig,
) -> bool {
    if !cfg.lights_filter_road_fill
        || raw.light_type != EngineLightType::Point
        || is_moving_or_flickering
    {
        return false;
    }
    if !is_anonymous_static_fill_metadata(raw) {
        return false;
    }
    if effective_range < cfg.lights_road_fill_min_range {
        return false;
    }
    if raw.intensity > 4.0 {
        return false;
    }
    rgb_saturation(raw.color_rgb) <= cfg.lights_road_fill_max_saturation
}

#[inline]
fn vec3_finite(v: &[f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

#[inline]
fn vec3_normalize(v: &[f32; 3]) -> Option<[f32; 3]> {
    if !vec3_finite(v) {
        return None;
    }
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if !len_sq.is_finite() || len_sq < 1e-8 {
        return None;
    }
    let inv = len_sq.sqrt().recip();
    Some([v[0] * inv, v[1] * inv, v[2] * inv])
}

#[inline]
fn dot3(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn mix_split_id(base: u64, lane: u64) -> u64 {
    base ^ lane.wrapping_mul(0x517C_C1B7_2722_0A95)
}

/// Heuristic detecting a single centered vehicle headlight/taillight spot beam that should be
/// split into left/right emitters along `±right * half_spacing`.
/// Rejects vertical streetlamps (`|dir.y| >= 0.45`) and steep searchlights.
pub fn is_splittable_vehicle_beam(
    light: &RawEngineLight,
    dir_unit: &[f32; 3],
    right_unit: Option<[f32; 3]>,
    effective_range: f32,
) -> Option<[f32; 3]> {
    if light.light_type != EngineLightType::Spot {
        return None;
    }
    let right = right_unit?;
    // Vehicle headlights/taillights point predominantly horizontally along the road
    // and have a near-horizontal lateral `right` axis and moderate beam range (6..85 m).
    if dir_unit[1].abs() >= 0.45 || right[1].abs() >= 0.45 {
        return None;
    }
    if !(6.0..=85.0).contains(&effective_range) {
        return None;
    }
    Some(right)
}

/// Converts raw `pure3d::Light` entries from `prototypeenginef.dll` into prioritized, budgeted
/// Remix API sphere/spot light definitions with Smart 360° behind-camera retention and NaN safety.
pub fn convert_and_budget_lights(
    raw_lights: &[RawEngineLight],
    camera_eye: &[f32; 3],
    camera_forward: &[f32; 3],
    smart360_active: bool,
    preserve_rear_lights: bool,
    cfg: &RemixApiConfig,
) -> LightBudgetResult {
    convert_and_budget_lights_tracked(
        raw_lights,
        camera_eye,
        camera_forward,
        smart360_active,
        preserve_rear_lights,
        cfg,
        None,
    )
}

pub fn convert_and_budget_lights_tracked(
    raw_lights: &[RawEngineLight],
    camera_eye: &[f32; 3],
    camera_forward: &[f32; 3],
    smart360_active: bool,
    preserve_rear_lights: bool,
    cfg: &RemixApiConfig,
    mut point_tracker: Option<&mut DynamicPointTracker>,
) -> LightBudgetResult {
    let mut out = LightBudgetResult::default();
    if let Some(tr) = point_tracker.as_deref_mut() {
        tr.begin_frame();
    }
    if cfg.lights_max_count == 0 || !vec3_finite(camera_eye) {
        if let Some(tr) = point_tracker {
            tr.sweep_stale();
        }
        return out;
    }
    let cam_fwd = vec3_normalize(camera_forward).unwrap_or([0.0, 0.0, 1.0]);
    let front_max_dist = cfg.lights_radius;
    let rear_max_dist = if smart360_active {
        if preserve_rear_lights {
            cfg.rear_lights_radius
        } else {
            0.0
        }
    } else {
        // In native mode still keep nearby lights immediately behind the player so they cast
        // truthful reflections and spill onto walls visible in front of the camera.
        cfg.rear_lights_radius.min(45.0)
    };

    let mut candidates = Vec::<ConvertedApiLight>::with_capacity(raw_lights.len().min(256));

    for raw in raw_lights {
        if !vec3_finite(&raw.position)
            || !vec3_finite(&raw.color_rgb)
            || !raw.intensity.is_finite()
            || !raw.diffuse_mult.is_finite()
            || !raw.range_end.is_finite()
        {
            out.rejected_invalid += 1;
            continue;
        }
        if raw.position[0].abs() > 1e6
            || raw.position[1].abs() > 1e6
            || raw.position[2].abs() > 1e6
        {
            out.rejected_invalid += 1;
            continue;
        }
        if raw.intensity <= 1e-4 || raw.diffuse_mult <= 1e-4 {
            out.rejected_invalid += 1;
            continue;
        }
        let r = raw.color_rgb[0].max(0.0);
        let g = raw.color_rgb[1].max(0.0);
        let b = raw.color_rgb[2].max(0.0);
        if r + g + b <= 1e-4 {
            out.rejected_invalid += 1;
            continue;
        }

        let effective_range = if raw.atten_type != 0 {
            if raw.range_end <= 0.15 {
                out.rejected_invalid += 1;
                continue;
            }
            raw.range_end.clamp(0.5, 250.0)
        } else {
            // Unattenuated fallback range if a local light doesn't set atten_type.
            if raw.range_end > 0.5 && raw.range_end <= 250.0 {
                raw.range_end
            } else {
                20.0
            }
        };

        let is_point_dynamic = if raw.light_type == EngineLightType::Point {
            if let Some(tr) = point_tracker.as_deref_mut() {
                tr.observe_point(raw.source_id, raw.position, raw.intensity)
            } else {
                raw.is_dynamic
            }
        } else {
            raw.is_dynamic
        };
        if is_fake_road_fill_point_light(raw, effective_range, is_point_dynamic, cfg) {
            out.filtered_road_fill += 1;
            continue;
        }

        let to_light = [
            raw.position[0] - camera_eye[0],
            raw.position[1] - camera_eye[1],
            raw.position[2] - camera_eye[2],
        ];
        let dist_sq = dot3(&to_light, &to_light);
        if !dist_sq.is_finite() {
            out.rejected_invalid += 1;
            continue;
        }
        let dist = dist_sq.sqrt();
        let dir_to_light = if dist > 1e-3 {
            [to_light[0] / dist, to_light[1] / dist, to_light[2] / dist]
        } else {
            cam_fwd
        };
        let is_rear = dist > 2.5 && dot3(&dir_to_light, &cam_fwd) < -0.15;

        // Effective cutoff includes a capped portion of the light's own illumination radius
        // so bright lamps just outside the sphere still contribute onto nearby walls.
        let radius_bonus = (effective_range * 0.35).min(25.0);
        let max_dist = if is_rear {
            if rear_max_dist <= 0.0 {
                out.rejected_distance += 1;
                continue;
            }
            rear_max_dist + radius_bonus
        } else {
            front_max_dist + radius_bonus
        };
        if dist > max_dist {
            out.rejected_distance += 1;
            continue;
        }

        let is_spot = raw.light_type == EngineLightType::Spot;
        let spot_dir = if is_spot {
            match vec3_normalize(&raw.direction) {
                Some(d) => d,
                None => {
                    out.rejected_invalid += 1;
                    continue;
                }
            }
        } else {
            [0.0, -1.0, 0.0]
        };

        let (cone_angle_deg, cone_softness, focus_exponent) = if is_spot {
            // Binary-verified `pure3d::Light::GetSpotParams` (`10758D10`):
            // half_inner = [0x120] * 0.5, half_outer = half_inner + [0x124].
            let half_inner = if raw.inner_cone_full_rad.is_finite() && raw.inner_cone_full_rad > 0.0
            {
                (raw.inner_cone_full_rad * 0.5).clamp(0.03, 1.45)
            } else {
                0.35
            };
            let delta = if raw.outer_cone_delta_rad.is_finite() && raw.outer_cone_delta_rad > 0.0 {
                raw.outer_cone_delta_rad
            } else {
                0.15
            };
            let half_outer = (half_inner + delta).clamp(half_inner + 0.02, 1.50);
            let angle_deg = half_outer.to_degrees().clamp(3.0, 88.0);
            let geom_soft = ((half_outer - half_inner) / half_outer.max(1e-3)).clamp(0.05, 1.0);
            let extra_soft = if raw.softness.is_finite() && raw.softness > 0.0 {
                raw.softness.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let softness = geom_soft.max(extra_soft * 0.5).clamp(0.05, 1.0);
            (angle_deg, softness, 1.0)
        } else {
            (180.0, 0.0, 1.0)
        };

        let dyn_int = if raw.is_dynamic {
            cfg.dynamic_light_intensity_scale
        } else {
            1.0
        };
        let dyn_rad = if raw.is_dynamic {
            cfg.dynamic_light_radius_scale
        } else {
            1.0
        };
        let (type_int, type_rad, type_col, base_frac, max_bulb) = if is_spot {
            (
                cfg.spot_light_intensity_scale,
                cfg.spot_light_radius_scale,
                cfg.spot_light_color_scale,
                0.015f32,
                0.35f32,
            )
        } else {
            (
                cfg.point_light_intensity_scale,
                cfg.point_light_radius_scale,
                cfg.point_light_color_scale,
                0.028f32,
                0.65f32,
            )
        };

        let radius = (effective_range * base_frac * type_rad * dyn_rad)
            .clamp(cfg.lights_min_radius, max_bulb.max(cfg.lights_min_radius));

        // Calibrate physical Remix radiance from Prototype's non-physical intensity + range.
        let range_power = (effective_range / 8.0).clamp(0.4, 4.0);
        let power = raw.intensity * raw.diffuse_mult.clamp(0.1, 4.0) * range_power * type_int * dyn_int * 18.0;
        if !power.is_finite() || power <= 1e-4 {
            out.rejected_invalid += 1;
            continue;
        }
        let radiance = [
            (r * type_col[0] * power).clamp(0.0, 4000.0),
            (g * type_col[1] * power).clamp(0.0, 4000.0),
            (b * type_col[2] * power).clamp(0.0, 4000.0),
        ];
        let lum = 0.2126 * radiance[0] + 0.7152 * radiance[1] + 0.0722 * radiance[2];
        if lum <= 1e-3 {
            out.rejected_invalid += 1;
            continue;
        }

        // Contribution priority: `intensity / dist²` (with slight front preference on ties).
        let rear_weight = if is_rear { 0.75 } else { 1.0 };
        let priority_score =
            (lum * (effective_range * 0.25 + 1.0) * rear_weight) / (dist_sq + 4.0);

        let split_right = if cfg.lights_split_vehicle_headlights {
            is_splittable_vehicle_beam(raw, &spot_dir, vec3_normalize(&raw.right), effective_range)
        } else {
            None
        };

        if let Some(right_u) = split_right {
            let offset = cfg.lights_vehicle_headlight_half_spacing;
            let split_rad = [
                radiance[0] * 0.55,
                radiance[1] * 0.55,
                radiance[2] * 0.55,
            ];
            let left_pos = [
                raw.position[0] - right_u[0] * offset,
                raw.position[1] - right_u[1] * offset,
                raw.position[2] - right_u[2] * offset,
            ];
            let right_pos = [
                raw.position[0] + right_u[0] * offset,
                raw.position[1] + right_u[1] * offset,
                raw.position[2] + right_u[2] * offset,
            ];
            out.split_pairs += 1;
            for (lane, pos) in [(1u64, left_pos), (2u64, right_pos)] {
                candidates.push(ConvertedApiLight {
                    stable_id: mix_split_id(raw.source_id, lane),
                    is_spot: true,
                    is_dynamic: raw.is_dynamic,
                    is_rear,
                    position: pos,
                    radius,
                    radiance: split_rad,
                    direction: spot_dir,
                    cone_angle_deg,
                    cone_softness,
                    focus_exponent,
                    volumetric_scale: cfg.light_volumetric_scale,
                    priority_score,
                });
            }
        } else {
            candidates.push(ConvertedApiLight {
                stable_id: raw.source_id,
                is_spot,
                is_dynamic: raw.is_dynamic,
                is_rear,
                position: raw.position,
                radius,
                radiance,
                direction: spot_dir,
                cone_angle_deg,
                cone_softness,
                focus_exponent,
                volumetric_scale: cfg.light_volumetric_scale,
                priority_score,
            });
        }
    }

    candidates.sort_by(|a, b| {
        b.priority_score
            .total_cmp(&a.priority_score)
            .then_with(|| a.stable_id.cmp(&b.stable_id))
    });
    candidates.truncate(cfg.lights_max_count as usize);

    for l in &candidates {
        if l.is_spot {
            out.spot_count += 1;
        } else {
            out.point_count += 1;
        }
        if l.is_rear {
            out.rear_kept += 1;
        }
    }
    if let Some(tr) = point_tracker {
        tr.sweep_stale();
    }
    out.lights = candidates;
    out
}

// ============================================================================
// Persistent Light Handle Cache (generation-bumped hash for safe 32-bit bridge updates)
// ============================================================================

#[inline]
pub fn make_api_light_hash(stable_id: u64, generation: u16) -> u64 {
    // Prefix tag `0x5052_0000_0000_0000` ("PR") mixed with generation in bits 48..63 so
    // recreated lights NEVER collide with a hash destroyed in the same frame!
    let base = (stable_id & 0x0000_FFFF_FFFF_FFFF) ^ 0x0000_A5A5_5A5A_1337;
    let gen_bits = ((generation as u64).wrapping_add(0x5052)) << 48;
    (gen_bits ^ base).max(1)
}

fn light_params_dirty(a: &ConvertedApiLight, b: &ConvertedApiLight) -> bool {
    if a.is_spot != b.is_spot {
        return true;
    }
    let dx = a.position[0] - b.position[0];
    let dy = a.position[1] - b.position[1];
    let dz = a.position[2] - b.position[2];
    if dx * dx + dy * dy + dz * dz > 0.05 * 0.05 {
        return true;
    }
    if (a.radius - b.radius).abs() > 0.02 {
        return true;
    }
    if (a.volumetric_scale - b.volumetric_scale).abs() > 0.05 {
        return true;
    }
    for i in 0..3 {
        let base = a.radiance[i].max(b.radiance[i]).max(1.0);
        if (a.radiance[i] - b.radiance[i]).abs() > base * 0.04 {
            return true;
        }
    }
    if a.is_spot {
        let d = dot3(&a.direction, &b.direction);
        if d < 0.9985 {
            return true;
        }
        if (a.cone_angle_deg - b.cone_angle_deg).abs() > 1.0
            || (a.cone_softness - b.cone_softness).abs() > 0.05
        {
            return true;
        }
    }
    false
}

#[derive(Clone, Copy, Debug)]
struct CachedLightEntry<H: Copy> {
    handle: H,
    generation: u16,
    api_hash: u64,
    params: ConvertedApiLight,
    last_seen_frame: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LightCacheStepStats {
    pub active_drawn: u32,
    pub cache_hits: u32,
    pub created: u32,
    pub recreated: u32,
    pub destroyed: u32,
    pub total_cached: u32,
}

/// Manages persistent `remixapi_LightHandle` lifecycle across frames.
/// - Reuses handles with zero `CreateLight`/`DestroyLight` calls while unchanged.
/// - Recreates dirty/moving lights with a bumped generation hash so Remix Plus v2.0.0's
///   `Present` (which processes `DestroyLight` before `CreateLight` and drops matching hashes)
///   never drops an updated light.
/// - Grace-expires lights missing for `> expire_grace_frames` to avoid flicker on transient drops.
pub struct LightHandleCache<H: Copy> {
    entries: HashMap<u64, CachedLightEntry<H>>,
    frame: u32,
    expire_grace_frames: u32,
}

impl<H: Copy> Default for LightHandleCache<H> {
    fn default() -> Self {
        Self::new(2)
    }
}

impl<H: Copy> LightHandleCache<H> {
    pub fn new(expire_grace_frames: u32) -> Self {
        Self {
            entries: HashMap::with_capacity(128),
            frame: 0,
            expire_grace_frames,
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn sync<FC, FD, FI>(
        &mut self,
        desired: &[ConvertedApiLight],
        mut create_fn: FC,
        mut destroy_fn: FD,
        mut draw_fn: FI,
    ) -> LightCacheStepStats
    where
        FC: FnMut(u64, &ConvertedApiLight) -> Option<H>,
        FD: FnMut(H),
        FI: FnMut(H),
    {
        self.frame = self.frame.wrapping_add(1);
        let cur_frame = self.frame;
        let mut stats = LightCacheStepStats::default();

        for light in desired {
            if let Some(entry) = self.entries.get_mut(&light.stable_id) {
                entry.last_seen_frame = cur_frame;
                if !light_params_dirty(&entry.params, light) {
                    draw_fn(entry.handle);
                    stats.cache_hits += 1;
                    stats.active_drawn += 1;
                } else {
                    // Dirty light: destroy old handle and recreate with bumped generation hash
                    // (avoiding same-frame Destroy+Create hash collision on 32-bit bridge).
                    let old_handle = entry.handle;
                    let next_gen = entry.generation.wrapping_add(1);
                    let mut updated = *light;
                    updated.is_dynamic = true;
                    let next_hash = make_api_light_hash(light.stable_id, next_gen);
                    destroy_fn(old_handle);
                    stats.destroyed += 1;
                    if let Some(new_handle) = create_fn(next_hash, &updated) {
                        entry.handle = new_handle;
                        entry.generation = next_gen;
                        entry.api_hash = next_hash;
                        entry.params = updated;
                        draw_fn(new_handle);
                        stats.created += 1;
                        stats.recreated += 1;
                        stats.active_drawn += 1;
                    } else {
                        self.entries.remove(&light.stable_id);
                    }
                }
            } else {
                let api_hash = make_api_light_hash(light.stable_id, 0);
                if let Some(handle) = create_fn(api_hash, light) {
                    draw_fn(handle);
                    self.entries.insert(
                        light.stable_id,
                        CachedLightEntry {
                            handle,
                            generation: 0,
                            api_hash,
                            params: *light,
                            last_seen_frame: cur_frame,
                        },
                    );
                    stats.created += 1;
                    stats.active_drawn += 1;
                }
            }
        }

        // Destroy lights absent longer than grace window.
        let grace = self.expire_grace_frames;
        let mut stale_ids = Vec::<u64>::new();
        for (&id, entry) in &self.entries {
            if cur_frame.wrapping_sub(entry.last_seen_frame) > grace {
                stale_ids.push(id);
            }
        }
        for id in stale_ids {
            if let Some(entry) = self.entries.remove(&id) {
                destroy_fn(entry.handle);
                stats.destroyed += 1;
            }
        }

        stats.total_cached = self.entries.len() as u32;
        stats
    }

    pub fn clear_all<FD: FnMut(H)>(&mut self, mut destroy_fn: FD) -> u32 {
        let mut destroyed = 0u32;
        for (_, entry) in self.entries.drain() {
            destroy_fn(entry.handle);
            destroyed += 1;
        }
        destroyed
    }

    pub fn entry_api_hash(&self, stable_id: u64) -> Option<u64> {
        self.entries.get(&stable_id).map(|e| e.api_hash)
    }
}

// ============================================================================
// Pure Diagnostic Helpers for `[LIGHT-DUMP]` (F11 / Overlay Nearest-15 Dump)
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightFilterVerdict {
    pub valid: bool,
    pub invalid_reason: &'static str,
    pub effective_range: f32,
    pub saturation: f32,
    pub is_dynamic_point: bool,
    pub anon_fill_metadata_match: bool,
    pub road_fill_heuristic_match: bool,
    pub filtered_by_road_fill: bool,
    pub is_rear: bool,
    pub dist_m: f32,
    pub max_dist_m: f32,
    pub rejected_by_distance: bool,
    pub rear_kept: bool,
    pub split_vehicle_beam: bool,
    pub inner_cone_deg: f32,
    pub outer_cone_deg: f32,
    pub final_radius: f32,
    pub final_radiance: [f32; 3],
    pub final_luminance: f32,
    pub final_flux: f32,
    pub would_pass_filters: bool,
}

/// Evaluates a single `RawEngineLight` through the exact same validation, `FilterRoadFillPoints`,
/// `rear360`, headlight-split, radius, and Remix radiance/flux math as `convert_and_budget_lights_tracked`.
pub fn evaluate_light_verdict(
    raw: &RawEngineLight,
    camera_eye: &[f32; 3],
    camera_forward: &[f32; 3],
    smart360_active: bool,
    preserve_rear_lights: bool,
    is_point_dynamic: bool,
    cfg: &RemixApiConfig,
) -> LightFilterVerdict {
    let mut v = LightFilterVerdict {
        valid: false,
        invalid_reason: "none",
        effective_range: 0.0,
        saturation: rgb_saturation(raw.color_rgb),
        is_dynamic_point: is_point_dynamic,
        anon_fill_metadata_match: is_anonymous_static_fill_metadata(raw),
        road_fill_heuristic_match: false,
        filtered_by_road_fill: false,
        is_rear: false,
        dist_m: f32::INFINITY,
        max_dist_m: 0.0,
        rejected_by_distance: false,
        rear_kept: false,
        split_vehicle_beam: false,
        inner_cone_deg: 360.0,
        outer_cone_deg: 360.0,
        final_radius: 0.0,
        final_radiance: [0.0; 3],
        final_luminance: 0.0,
        final_flux: 0.0,
        would_pass_filters: false,
    };

    if !vec3_finite(&raw.position)
        || !vec3_finite(&raw.color_rgb)
        || !raw.intensity.is_finite()
        || !raw.diffuse_mult.is_finite()
        || !raw.range_end.is_finite()
    {
        v.invalid_reason = "non_finite";
        return v;
    }
    if raw.position[0].abs() > 1e6 || raw.position[1].abs() > 1e6 || raw.position[2].abs() > 1e6 {
        v.invalid_reason = "pos_oob";
        return v;
    }

    let cam_fwd = vec3_normalize(camera_forward).unwrap_or([0.0, 0.0, 1.0]);
    if vec3_finite(camera_eye) {
        let to_light = [
            raw.position[0] - camera_eye[0],
            raw.position[1] - camera_eye[1],
            raw.position[2] - camera_eye[2],
        ];
        let dist_sq = dot3(&to_light, &to_light);
        if dist_sq.is_finite() {
            v.dist_m = dist_sq.sqrt();
            let dir_to_light = if v.dist_m > 1e-3 {
                [
                    to_light[0] / v.dist_m,
                    to_light[1] / v.dist_m,
                    to_light[2] / v.dist_m,
                ]
            } else {
                cam_fwd
            };
            v.is_rear = v.dist_m > 2.5 && dot3(&dir_to_light, &cam_fwd) < -0.15;
        }
    }

    if raw.intensity <= 1e-4 || raw.diffuse_mult <= 1e-4 {
        v.invalid_reason = "zero_intensity";
        return v;
    }
    let r = raw.color_rgb[0].max(0.0);
    let g = raw.color_rgb[1].max(0.0);
    let b = raw.color_rgb[2].max(0.0);
    if r + g + b <= 1e-4 {
        v.invalid_reason = "zero_rgb";
        return v;
    }

    let effective_range = if raw.atten_type != 0 {
        if raw.range_end <= 0.15 {
            v.invalid_reason = "range_too_small";
            return v;
        }
        raw.range_end.clamp(0.5, 250.0)
    } else if raw.range_end > 0.5 && raw.range_end <= 250.0 {
        raw.range_end
    } else {
        20.0
    };
    v.effective_range = effective_range;

    let mut force_filter_cfg = *cfg;
    force_filter_cfg.lights_filter_road_fill = true;
    v.road_fill_heuristic_match =
        is_fake_road_fill_point_light(raw, effective_range, is_point_dynamic, &force_filter_cfg);
    v.filtered_by_road_fill =
        is_fake_road_fill_point_light(raw, effective_range, is_point_dynamic, cfg);

    let front_max_dist = cfg.lights_radius;
    let rear_max_dist = if smart360_active {
        if preserve_rear_lights {
            cfg.rear_lights_radius
        } else {
            0.0
        }
    } else {
        cfg.rear_lights_radius.min(45.0)
    };
    let radius_bonus = (effective_range * 0.35).min(25.0);
    v.max_dist_m = if v.is_rear {
        if rear_max_dist <= 0.0 {
            0.0
        } else {
            rear_max_dist + radius_bonus
        }
    } else {
        front_max_dist + radius_bonus
    };
    v.rejected_by_distance = !v.dist_m.is_finite() || v.max_dist_m <= 0.0 || v.dist_m > v.max_dist_m;
    v.rear_kept = v.is_rear && !v.rejected_by_distance && !v.filtered_by_road_fill;

    let is_spot = raw.light_type == EngineLightType::Spot;
    let spot_dir = if is_spot {
        match vec3_normalize(&raw.direction) {
            Some(d) => d,
            None => {
                v.invalid_reason = "degenerate_spot_dir";
                return v;
            }
        }
    } else {
        [0.0, -1.0, 0.0]
    };

    if is_spot {
        let half_inner = if raw.inner_cone_full_rad.is_finite() && raw.inner_cone_full_rad > 0.0 {
            (raw.inner_cone_full_rad * 0.5).clamp(0.03, 1.45)
        } else {
            0.35
        };
        let delta = if raw.outer_cone_delta_rad.is_finite() && raw.outer_cone_delta_rad > 0.0 {
            raw.outer_cone_delta_rad
        } else {
            0.15
        };
        let half_outer = (half_inner + delta).clamp(half_inner + 0.02, 1.50);
        v.inner_cone_deg = half_inner.to_degrees();
        v.outer_cone_deg = half_outer.to_degrees().clamp(3.0, 88.0);
    }

    let dyn_int = if raw.is_dynamic {
        cfg.dynamic_light_intensity_scale
    } else {
        1.0
    };
    let dyn_rad = if raw.is_dynamic {
        cfg.dynamic_light_radius_scale
    } else {
        1.0
    };
    let (type_int, type_rad, type_col, base_frac, max_bulb) = if is_spot {
        (
            cfg.spot_light_intensity_scale,
            cfg.spot_light_radius_scale,
            cfg.spot_light_color_scale,
            0.015f32,
            0.35f32,
        )
    } else {
        (
            cfg.point_light_intensity_scale,
            cfg.point_light_radius_scale,
            cfg.point_light_color_scale,
            0.028f32,
            0.65f32,
        )
    };

    let radius = (effective_range * base_frac * type_rad * dyn_rad)
        .clamp(cfg.lights_min_radius, max_bulb.max(cfg.lights_min_radius));
    let range_power = (effective_range / 8.0).clamp(0.4, 4.0);
    let power =
        raw.intensity * raw.diffuse_mult.clamp(0.1, 4.0) * range_power * type_int * dyn_int * 18.0;
    if !power.is_finite() || power <= 1e-4 {
        v.invalid_reason = "zero_power";
        return v;
    }
    let mut radiance = [
        (r * type_col[0] * power).clamp(0.0, 4000.0),
        (g * type_col[1] * power).clamp(0.0, 4000.0),
        (b * type_col[2] * power).clamp(0.0, 4000.0),
    ];
    let lum_raw = 0.2126 * radiance[0] + 0.7152 * radiance[1] + 0.0722 * radiance[2];
    if lum_raw <= 1e-3 {
        v.invalid_reason = "zero_lum";
        return v;
    }

    let split = cfg.lights_split_vehicle_headlights
        && is_splittable_vehicle_beam(raw, &spot_dir, vec3_normalize(&raw.right), effective_range)
            .is_some();
    if split {
        radiance[0] *= 0.55;
        radiance[1] *= 0.55;
        radiance[2] *= 0.55;
    }
    let lum = 0.2126 * radiance[0] + 0.7152 * radiance[1] + 0.0722 * radiance[2];
    // Total sphere luminous flux for Remix SphereLight: Phi = 4 * pi^2 * r^2 * L.
    let flux = 4.0 * std::f32::consts::PI * std::f32::consts::PI * radius * radius * lum;

    v.valid = true;
    v.split_vehicle_beam = split;
    v.final_radius = radius;
    v.final_radiance = radiance;
    v.final_luminance = lum;
    v.final_flux = flux;
    v.would_pass_filters = !v.filtered_by_road_fill && !v.rejected_by_distance && cfg.lights_max_count > 0;
    v
}

/// Selects the `limit` nearest item indices sorted by ascending finite distance (non-finite last).
pub fn select_nearest_indices<T>(
    items: &[T],
    dist_fn: impl Fn(&T) -> f32,
    tie_fn: impl Fn(&T) -> usize,
    limit: usize,
) -> Vec<(usize, f32)> {
    let mut ranked: Vec<(usize, f32, usize)> = items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let d = dist_fn(item);
            let sort_d = if d.is_finite() { d } else { f32::INFINITY };
            (i, sort_d, tie_fn(item))
        })
        .collect();
    ranked.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.2.cmp(&b.2)));
    ranked.truncate(limit);
    ranked.into_iter().map(|(i, d, _)| (i, d)).collect()
}

/// Formats a byte buffer into 16-byte lines: `"+0x00: aa bb cc ... ff"`.
pub fn format_hex_dump_lines(bytes: &[u8]) -> Vec<String> {
    let mut lines = Vec::with_capacity((bytes.len() + 15) / 16);
    for (row, chunk) in bytes.chunks(16).enumerate() {
        let mut s = format!("+0x{:02X}:", row * 16);
        for &b in chunk {
            s.push_str(&format!(" {:02X}", b));
        }
        lines.push(s);
    }
    lines
}
