// V58 Direct Engine Lights Bridge over Remix API 1.0.0 (`CreateLight` / `DestroyLight` / `DrawLightInstance`).
// - Consumes unculled 360° `pure3d::Light` snapshots captured directly from `prototypeenginef.dll`
//   (`engine::lights`, LightingManager::CollectFrameLights) — never scrapes D3D9 shader constants.
// - Applies Smart 360° rear light budgeting, `intensity / dist²` prioritization, paired vehicle
//   headlight splitting, and persistent `LightHandleCache` reuse.
// - Exposes `should_suppress_native_additive_light_pass()` so native D3D9 additive light passes
//   are suppressed cleanly while API lights are active (preventing double lighting) and restored
//   immediately on D3D9 fallback (`ApiLightsEnabled=0`).

use crate::bridge::remix_api_client::{
    capabilities, create_light, destroy_light, draw_light_instance, ensure_connected,
    record_lights_frame_snapshot, remix_api_config,
};
use crate::engine::lights::{
    arm_engine_light_dump_capture, clear_engine_lights_snapshot, snapshot_engine_lights,
    take_engine_light_dump_capture, EngineLightDumpCapture, RawLightDumpEntry,
};
use crate::engine::main_camera::current_main_camera_eye_forward;
use crate::engine::visibility::{
    add_preserved_lights, is_smart360_active, smart360_config_snapshot,
};
use crate::ffi::remix_api::{
    RemixApiFloat3D, RemixApiLightHandle, RemixApiLightInfo, RemixApiLightInfoSphereEXT,
    REMIXAPI_STRUCT_TYPE_LIGHT_INFO, REMIXAPI_STRUCT_TYPE_LIGHT_INFO_SPHERE_EXT,
};
use crate::log_msg;
use crate::policy::api_lights_policy::{
    convert_and_budget_lights, convert_and_budget_lights_tracked, evaluate_light_verdict,
    format_hex_dump_lines, rgb_saturation, select_nearest_indices, ConvertedApiLight,
    DynamicPointTracker, LightHandleCache,
};
use crate::policy::remix_api_policy::RemixApiConfig;
use crate::sync::SrwLock;
use std::collections::HashSet;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

const LIGHT_DUMP_TOP_K: usize = 15;

struct ApiLightsState {
    cache: LightHandleCache<RemixApiLightHandle>,
    point_tracker: DynamicPointTracker,
}

unsafe impl Send for ApiLightsState {}

impl ApiLightsState {
    fn new() -> Self {
        Self {
            cache: LightHandleCache::new(2),
            point_tracker: DynamicPointTracker::new(),
        }
    }
}

static STATE: SrwLock<Option<ApiLightsState>> = SrwLock::new(None);
static SUPPRESS_NATIVE_ADDITIVE: AtomicBool = AtomicBool::new(false);
static LAST_FILTERED_ROAD_FILL: AtomicU32 = AtomicU32::new(0);

pub fn last_filtered_road_fill_count() -> u32 {
    LAST_FILTERED_ROAD_FILL.load(Ordering::Relaxed)
}

/// Arms a one-shot `[LIGHT-DUMP]` of the 15 nearest active `pure3d::Light` entries
/// on the next `CollectFrameLights` frame (debounced to prevent spam).
pub fn request_engine_lights_dump() -> bool {
    if arm_engine_light_dump_capture() {
        log_msg!(
            "[LIGHT-DUMP] Armed one-shot capture of top-{} nearest active lights (next CollectFrameLights frame)\n",
            LIGHT_DUMP_TOP_K
        );
        true
    } else {
        false
    }
}

fn light_type_label(raw_type: u32) -> &'static str {
    match raw_type {
        1 => "Ambient",
        2 => "Directional",
        3 => "Point",
        4 => "Spot",
        5 => "Area5",
        6 => "Area6",
        _ => "Unknown",
    }
}

fn format_vec_mask(mask: u8) -> String {
    let mut parts = Vec::with_capacity(3);
    if (mask & 1) != 0 {
        parts.push("all");
    }
    if (mask & 2) != 0 {
        parts.push("act");
    }
    if (mask & 4) != 0 {
        parts.push("sortPt");
    }
    if parts.is_empty() {
        String::from("none")
    } else {
        parts.join("|")
    }
}

fn format_rva(rva: Option<usize>) -> String {
    match rva {
        Some(off) => format!("prototypeenginef.dll+0x{:X}", off),
        None => String::from("<outside>"),
    }
}

fn emit_nearest_lights_dump(
    cap: &EngineLightDumpCapture,
    eye: &[f32; 3],
    fwd: &[f32; 3],
    smart360: bool,
    preserve_rear: bool,
    cfg: &RemixApiConfig,
    submitted_ids: Option<&HashSet<u64>>,
    point_tracker: Option<&DynamicPointTracker>,
) {
    let ranked = select_nearest_indices(
        &cap.entries,
        |e: &RawLightDumpEntry| {
            let dx = e.position[0] - eye[0];
            let dy = e.position[1] - eye[1];
            let dz = e.position[2] - eye[2];
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2.is_finite() {
                d2.sqrt()
            } else {
                f32::INFINITY
            }
        },
        |e| e.light_ptr,
        LIGHT_DUMP_TOP_K,
    );

    log_msg!(
        "[LIGHT-DUMP] ==== BEGIN top={}/{} seq={} mode={} vecs(all={} act={} sortPt={}) skippedAmbDir={} eye=({:.2},{:.2},{:.2}) fwd=({:.2},{:.2},{:.2}) filterRoadFill={} minRange={:.1} maxSat={:.2} smart360={} preserveRear={} maxLights={} ====\n",
        ranked.len(),
        cap.entries.len(),
        cap.sequence,
        cap.lighting_mode,
        cap.total_all,
        cap.total_active,
        cap.total_sorted_point,
        cap.skipped_global_amb_dir,
        eye[0],
        eye[1],
        eye[2],
        fwd[0],
        fwd[1],
        fwd[2],
        cfg.lights_filter_road_fill as i32,
        cfg.lights_road_fill_min_range,
        cfg.lights_road_fill_max_saturation,
        smart360 as i32,
        preserve_rear as i32,
        cfg.lights_max_count
    );

    for (rank, &(entry_idx, dist)) in ranked.iter().enumerate() {
        let e = &cap.entries[entry_idx];
        let sat = rgb_saturation(e.color_rgb);
        let raw_inner_deg = if e.inner_cone_full_rad.is_finite() {
            (e.inner_cone_full_rad * 0.5).to_degrees()
        } else {
            f32::NAN
        };
        let raw_outer_deg =
            if e.inner_cone_full_rad.is_finite() && e.outer_cone_delta_rad.is_finite() {
                (e.inner_cone_full_rad * 0.5 + e.outer_cone_delta_rad).to_degrees()
            } else {
                f32::NAN
            };

        log_msg!(
            "[LIGHT-DUMP] #{:02} dist={:.2}m pos=({:.2},{:.2},{:.2}) fwd=({:.3},{:.3},{:.3}) right=({:.3},{:.3},{:.3})\n",
            rank,
            dist,
            e.position[0],
            e.position[1],
            e.position[2],
            e.forward[0],
            e.forward[1],
            e.forward[2],
            e.right[0],
            e.right[1],
            e.right[2]
        );
        log_msg!(
            "[LIGHT-DUMP] #{:02} type={}(raw={}) rgb=({:.3},{:.3},{:.3}) sat={:.2} int={:.3} dMult={:.3} atten(type={} start={:.2} end={:.2} falloff114={:.3} mode118={}) cone(halfIn={:.1}deg halfOut={:.1}deg rawInRad={:.3} rawDeltaRad={:.3} soft={:.3})\n",
            rank,
            light_type_label(e.raw_type),
            e.raw_type,
            e.color_rgb[0],
            e.color_rgb[1],
            e.color_rgb[2],
            sat,
            e.intensity,
            e.diffuse_mult,
            e.atten_type,
            e.range_start,
            e.range_end,
            e.atten_falloff_114,
            e.atten_mode_118,
            raw_inner_deg,
            raw_outer_deg,
            e.inner_cone_full_rad,
            e.outer_cone_delta_rad,
            e.softness
        );

        let ud_desc = if e.user_data_ptr == 0 {
            String::from("null")
        } else {
            let f_str = match e.user_data_floats {
                Some(f) => format!("[{:.2},{:.2},{:.2},{:.2}]", f[0], f[1], f[2], f[3]),
                None => String::from("<unreadable>"),
            };
            let cat_str = match e.user_data_cat_18 {
                Some(c) => format!("{}", c),
                None => String::from("?"),
            };
            format!(
                "ptr=0x{:08X} vtbl=0x{:08X}({}) cat18={} f08..14={}",
                e.user_data_ptr,
                e.user_data_vtable,
                format_rva(e.user_data_vtable_rva),
                cat_str,
                f_str
            )
        };
        let grp_str = match e.light_group_20c {
            Some(g) => format!("0x{:08X}", g),
            None => String::from("?"),
        };
        let pool_str = match e.pool_idx_214 {
            Some(p) => format!("0x{:04X}", p),
            None => String::from("?"),
        };
        let f216_str = match e.flag_216 {
            Some(v) => format!("{}", v),
            None => String::from("?"),
        };
        let decay_str = match e.decay_194 {
            Some(d) => format!("({:.2},{:.2},{:.2})", d[0], d[1], d[2]),
            None => String::from("?"),
        };
        log_msg!(
            "[LIGHT-DUMP] #{:02} ptr=0x{:08X} vtable=0x{:08X} ({}) ref={} tUID=0x{:016X} serial={} vecs={} flags(en158={} sh160={} shRes164={} f130={} f170={} dirty174=0x{:02X} f188={} f190={} grp20C={} pool214={} f216={} cookie134=0x{:X} tex138=0x{:X} shMap15C=0x{:X} decay194={}) userData=({})\n",
            rank,
            e.light_ptr,
            e.vtable_ptr,
            format_rva(e.vtable_rva),
            e.ref_count,
            e.tuid,
            e.serial_id_178,
            format_vec_mask(e.vec_mask),
            e.enabled,
            e.is_shadow_caster_160,
            e.shadow_res_164,
            e.flag_130,
            e.flag_170,
            e.dirty_flags_174,
            e.flag_188,
            e.flag_190,
            grp_str,
            pool_str,
            f216_str,
            e.cookie_134,
            e.tex_138,
            e.shadow_map_15c,
            decay_str,
            ud_desc
        );

        if let Some(ref raw) = e.parsed {
            let is_dyn_pt = point_tracker
                .map(|tr| tr.is_dynamic_seen(raw.source_id))
                .unwrap_or(raw.is_dynamic);
            let v = evaluate_light_verdict(
                raw,
                eye,
                fwd,
                smart360,
                preserve_rear,
                is_dyn_pt,
                cfg,
            );
            let submitted = submitted_ids.map_or(false, |ids| {
                ids.contains(&raw.source_id)
                    || ids.contains(&(raw.source_id ^ 0x517C_C1B7_2722_0A95))
                    || ids.contains(&(raw.source_id ^ (2u64.wrapping_mul(0x517C_C1B7_2722_0A95))))
            });
            let rf_action = if v.filtered_by_road_fill {
                "DROP"
            } else if v.road_fill_heuristic_match {
                "MATCH_OFF"
            } else {
                "KEEP"
            };
            log_msg!(
                "[LIGHT-DUMP] #{:02} verdict: valid={}({}) FilterRoadFillPoints={}(match={} anonFill={} en={} dynPt={}) rear360(isRear={} kept={} distRej={} maxDist={:.1}m) split={} submitted={} remix(radius={:.3}m radiance=({:.2},{:.2},{:.2}) lum={:.2} flux={:.2} coneOut={:.1}deg)\n",
                rank,
                v.valid as i32,
                v.invalid_reason,
                rf_action,
                v.road_fill_heuristic_match as i32,
                v.anon_fill_metadata_match as i32,
                cfg.lights_filter_road_fill as i32,
                v.is_dynamic_point as i32,
                v.is_rear as i32,
                v.rear_kept as i32,
                v.rejected_by_distance as i32,
                v.max_dist_m,
                v.split_vehicle_beam as i32,
                submitted as i32,
                v.final_radius,
                v.final_radiance[0],
                v.final_radiance[1],
                v.final_radiance[2],
                v.final_luminance,
                v.final_flux,
                v.outer_cone_deg
            );
        } else {
            log_msg!(
                "[LIGHT-DUMP] #{:02} verdict: skipped_by_parser (unsupported rawType={} or non-finite)\n",
                rank,
                e.raw_type
            );
        }

        for hex_line in format_hex_dump_lines(&e.raw_head) {
            log_msg!("[LIGHT-DUMP] #{:02} {}\n", rank, hex_line);
        }
    }
    log_msg!("[LIGHT-DUMP] ==== END ====\n");
}

fn with_lights_state<R>(f: impl FnOnce(&mut ApiLightsState) -> R) -> R {
    let mut guard = STATE.write();
    let st = guard.get_or_insert_with(ApiLightsState::new);
    f(st)
}

#[inline]
pub fn should_suppress_native_additive_light_pass() -> bool {
    SUPPRESS_NATIVE_ADDITIVE.load(Ordering::Relaxed)
}

fn create_remix_sphere_light(
    api_hash: u64,
    light: &ConvertedApiLight,
) -> Option<RemixApiLightHandle> {
    let mut sphere_ext = RemixApiLightInfoSphereEXT {
        s_type: REMIXAPI_STRUCT_TYPE_LIGHT_INFO_SPHERE_EXT,
        p_next: std::ptr::null_mut(),
        position: RemixApiFloat3D {
            x: light.position[0],
            y: light.position[1],
            z: light.position[2],
        },
        radius: light.radius,
        shaping_hasvalue: if light.is_spot { 1 } else { 0 },
        shaping_direction: RemixApiFloat3D {
            x: light.direction[0],
            y: light.direction[1],
            z: light.direction[2],
        },
        shaping_cone_angle_degrees: light.cone_angle_deg,
        shaping_cone_softness: light.cone_softness,
        shaping_focus_exponent: light.focus_exponent,
        volumetric_radiance_scale: light.volumetric_scale,
    };

    let info = RemixApiLightInfo {
        s_type: REMIXAPI_STRUCT_TYPE_LIGHT_INFO,
        p_next: (&mut sphere_ext as *mut RemixApiLightInfoSphereEXT).cast::<c_void>(),
        hash: api_hash,
        radiance: RemixApiFloat3D {
            x: light.radiance[0],
            y: light.radiance[1],
            z: light.radiance[2],
        },
        is_dynamic: if light.is_dynamic { 1 } else { 0 },
        ignore_view_model: 0,
    };

    create_light(&info)
}

/// Synchronizes engine lights into Remix API 1.0.0 once per frame.
/// Cleanly destroys all API handles when disabled via INI/F9, in menus, or disconnected.
pub fn update_api_lights(in_world: bool) {
    let cfg = remix_api_config();
    let smart360 = is_smart360_active();
    let preserve_rear = smart360_config_snapshot().preserve_lights;

    // Even if ApiLightsEnabled=0, keep Smart 360° `PreservedLights` telemetry accurate in mode=4
    // when deferred LightingMode==3 bypasses V39-LIGHT-PREP.
    let snap_opt = if in_world && (cfg.api_lights_enabled || smart360) {
        snapshot_engine_lights(500)
    } else {
        None
    };

    let cam_opt = current_main_camera_eye_forward();

    if !cfg.api_lights_enabled || !in_world {
        SUPPRESS_NATIVE_ADDITIVE.store(false, Ordering::Relaxed);
        let destroyed = with_lights_state(|st| {
            if let Some(cap) = take_engine_light_dump_capture() {
                let (eye, fwd) = cam_opt.unwrap_or(([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
                emit_nearest_lights_dump(
                    &cap,
                    &eye,
                    &fwd,
                    smart360,
                    preserve_rear,
                    &cfg,
                    None,
                    Some(&st.point_tracker),
                );
            }
            if st.cache.is_empty() {
                0
            } else {
                st.cache.clear_all(|h| {
                    let _ = destroy_light(h);
                })
            }
        });
        let raw_count = snap_opt.as_ref().map_or(0, |s| s.lights.len() as u32);
        if smart360 && preserve_rear {
            if let (Some(snap), Some((eye, fwd))) = (&snap_opt, cam_opt) {
                let budget = convert_and_budget_lights(
                    &snap.lights,
                    &eye,
                    &fwd,
                    true,
                    true,
                    &cfg,
                );
                add_preserved_lights(budget.rear_kept);
            }
        }
        record_lights_frame_snapshot(raw_count, 0, 0, 0, 0, destroyed, 0);
        return;
    }

    if !ensure_connected() {
        SUPPRESS_NATIVE_ADDITIVE.store(false, Ordering::Relaxed);
        if let Some(cap) = take_engine_light_dump_capture() {
            let (eye, fwd) = cam_opt.unwrap_or(([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
            with_lights_state(|st| {
                emit_nearest_lights_dump(
                    &cap,
                    &eye,
                    &fwd,
                    smart360,
                    preserve_rear,
                    &cfg,
                    None,
                    Some(&st.point_tracker),
                );
            });
        }
        return;
    }
    let caps = capabilities();
    if !(caps.create_light && caps.destroy_light && caps.draw_light_instance) {
        SUPPRESS_NATIVE_ADDITIVE.store(false, Ordering::Relaxed);
        if let Some(cap) = take_engine_light_dump_capture() {
            let (eye, fwd) = cam_opt.unwrap_or(([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
            with_lights_state(|st| {
                emit_nearest_lights_dump(
                    &cap,
                    &eye,
                    &fwd,
                    smart360,
                    preserve_rear,
                    &cfg,
                    None,
                    Some(&st.point_tracker),
                );
            });
        }
        return;
    }

    let Some((eye, fwd)) = cam_opt else {
        SUPPRESS_NATIVE_ADDITIVE.store(false, Ordering::Relaxed);
        return;
    };
    let Some(snap) = snap_opt else {
        SUPPRESS_NATIVE_ADDITIVE.store(false, Ordering::Relaxed);
        if let Some(cap) = take_engine_light_dump_capture() {
            with_lights_state(|st| {
                emit_nearest_lights_dump(
                    &cap,
                    &eye,
                    &fwd,
                    smart360,
                    preserve_rear,
                    &cfg,
                    None,
                    Some(&st.point_tracker),
                );
            });
        }
        return;
    };

    let raw_count = snap.lights.len() as u32;
    let pending_dump = take_engine_light_dump_capture();

    let (budget, step) = with_lights_state(|st| {
        let budget = convert_and_budget_lights_tracked(
            &snap.lights,
            &eye,
            &fwd,
            smart360,
            preserve_rear,
            &cfg,
            Some(&mut st.point_tracker),
        );
        if let Some(cap) = pending_dump.as_ref() {
            let submitted_ids: HashSet<u64> = budget.lights.iter().map(|l| l.stable_id).collect();
            emit_nearest_lights_dump(
                cap,
                &eye,
                &fwd,
                smart360,
                preserve_rear,
                &cfg,
                Some(&submitted_ids),
                Some(&st.point_tracker),
            );
        }
        let step = st.cache.sync(
            &budget.lights,
            |api_hash, l| create_remix_sphere_light(api_hash, l),
            |h| {
                let _ = destroy_light(h);
            },
            |h| {
                let _ = draw_light_instance(h);
            },
        );
        (budget, step)
    });
    if smart360 && preserve_rear {
        add_preserved_lights(budget.rear_kept);
    }
    LAST_FILTERED_ROAD_FILL.store(budget.filtered_road_fill, Ordering::Relaxed);

    SUPPRESS_NATIVE_ADDITIVE.store(
        cfg.lights_suppress_native_point_pass && step.active_drawn > 0,
        Ordering::Relaxed,
    );

    record_lights_frame_snapshot(
        raw_count,
        budget.point_count,
        budget.spot_count,
        step.total_cached,
        step.created,
        step.destroyed,
        budget.rear_kept,
    );
}

pub fn reset_api_lights() {
    SUPPRESS_NATIVE_ADDITIVE.store(false, Ordering::Relaxed);
    LAST_FILTERED_ROAD_FILL.store(0, Ordering::Relaxed);
    clear_engine_lights_snapshot();
    with_lights_state(|st| {
        st.point_tracker.clear();
        let destroyed = st.cache.clear_all(|h| {
            let _ = destroy_light(h);
        });
        if destroyed > 0 {
            record_lights_frame_snapshot(0, 0, 0, 0, 0, destroyed, 0);
        }
    });
}
