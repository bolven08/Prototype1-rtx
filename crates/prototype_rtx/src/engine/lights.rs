// V59 Direct Engine Light Extractor for `prototypeenginef.dll` (BOTH `18E4` & `D331` builds).
// Hooks `LightingManager::CollectFrameLights` via a C `__fastcall` trampoline so x86 `__thiscall`
// ABI (`ECX = LightingManager*`, `[esp+4] = render_ctx`, `ret 4`) is preserved verbatim.
//
// Binary-verified `LightingManager` layout (identical on `18E4` & `D331`):
//   +0x00  u32         lighting_mode (0/1/2/3; PC Deferred = 3)
//   +0x04  usize       all_lights.begin (`*const *const pure3d::Light`)
//   +0x08  usize       all_lights.end
//   +0x14  usize       active_lights.begin (spot + directional/ambient + point)
//   +0x18  usize       active_lights.end
//   +0x24  usize       sorted_point_lights.begin (distance-sorted point lights)
//   +0x28  usize       sorted_point_lights.end
//
// Binary-verified `pure3d::Light` layout (identical on `18E4` & `D331`):
//   +0x04  u32         object_id
//   +0x08  *const u8   name_obj (optional; u32 name_hash at [name_obj + 0x04])
//   +0xC8  [f32; 3]    color_rgb
//   +0xD4  f32         intensity
//   +0xD8  [f32; 3]    world position (Y-up meters, matching V51-MAIN-VIEW camera eye)
//   +0xE4  [f32; 3]    world forward direction (pointing FROM light TOWARD lit surface)
//   +0xF0  [f32; 3]    world up vector
//   +0xFC  [f32; 3]    world right vector (lateral axis for paired vehicle headlights)
//   +0x108 u32         atten_type (0 = unattenuated, nonzero = finite range)
//   +0x10C f32         range_start
//   +0x110 f32         range_end (outer falloff radius in meters)
//   +0x120 f32         inner_cone_full_angle_rad (`half_inner = val * 0.5`)
//   +0x124 f32         outer_cone_delta_rad (`half_outer = half_inner + val`)
//   +0x128 f32         softness / ambient factor
//   +0x158 u8          enabled (`!= 0` means active)
//   +0x18C u32         light_type (`1`/`2`=directional/ambient, `3`=Point, `4`=Spot)
//   +0x210 *const u8   light_extra (optional polymorphic UserData*; f32 diffuse_mult at [extra + 0x0C])

use crate::bridge::remix_api_client::remix_api_config;
use crate::engine::identity::resolve_engine_layout;
use crate::engine::visibility::is_smart360_active;
use crate::ffi::minhook::{MH_CreateHook, MH_EnableHook, MH_RemoveHook, MH_OK};
use crate::ffi::seh::{proto_hook_collect_frame_lights, seh_try};
use crate::log_msg;
use crate::policy::api_lights_policy::{EngineLightType, RawEngineLight};
use crate::sync::SrwLock;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};
use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::SystemInformation::GetTickCount;

type CollectFrameLightsFn = unsafe extern "thiscall" fn(*mut c_void, *mut c_void);

pub const MAX_READ_LIGHTS: usize = 512;
pub const LIGHT_CORE_BYTES: usize = 0x194;
const MAX_VECTOR_ENTRIES: usize = 8192;

static ORIG_COLLECT_FRAME_LIGHTS: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static INSTALLED: AtomicBool = AtomicBool::new(false);
static HEADER_FAULTS: AtomicU32 = AtomicU32::new(0);
static LIGHT_FAULTS: AtomicU32 = AtomicU32::new(0);
static COLLECT_CALLS: AtomicU32 = AtomicU32::new(0);
static FIRST_LIVE_LOGGED: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug, Default)]
pub struct EngineLightSnapshot {
    pub sequence: u32,
    pub tick: u32,
    pub lighting_mode: u32,
    pub total_vector_entries: u32,
    pub lights: Vec<RawEngineLight>,
}

static SNAPSHOT: SrwLock<EngineLightSnapshot> = SrwLock::new(EngineLightSnapshot {
    sequence: 0,
    tick: 0,
    lighting_mode: 0,
    total_vector_entries: 0,
    lights: Vec::new(),
});

/// Pure validation helper for a 32-bit user-mode heap/static pointer.
#[inline]
pub fn is_plausible_user_ptr(addr: usize) -> bool {
    addr >= 0x10000 && addr < 0xFFFE_0000 && (addr & 3) == 0
}

/// Pure validation helper for a contiguous `std::vector<Light*>` `[begin, end)` range.
/// Returns `Some(entry_count)` clamped to `MAX_VECTOR_ENTRIES` if structurally valid.
#[inline]
pub fn validate_light_vector_range(begin: usize, end: usize) -> Option<usize> {
    if begin == 0 && end == 0 {
        return Some(0);
    }
    if !is_plausible_user_ptr(begin) || end < begin {
        return None;
    }
    let byte_len = end.checked_sub(begin)?;
    if (byte_len & 3) != 0 {
        return None;
    }
    let count = byte_len / 4;
    if count > MAX_VECTOR_ENTRIES {
        return None;
    }
    Some(count)
}

#[inline]
fn read_u32_le(buf: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        buf[offset],
        buf[offset + 1],
        buf[offset + 2],
        buf[offset + 3],
    ])
}

#[inline]
fn read_f32_le(buf: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes([
        buf[offset],
        buf[offset + 1],
        buf[offset + 2],
        buf[offset + 3],
    ])
}

/// Pure, allocation-free parser for the first `LIGHT_CORE_BYTES` (`0x194`) of a `pure3d::Light`.
/// Separates binary field decoding from raw pointer dereferencing so optional sub-pointers
/// (`name_ptr`, `extra_ptr`) can be probed independently without aborting valid lights.
pub fn parse_light_core_bytes(
    buf: &[u8; LIGHT_CORE_BYTES],
    light_addr: usize,
    name_hash_override: Option<u32>,
    diffuse_mult: f32,
) -> Option<RawEngineLight> {
    let enabled = buf[0x158];
    if enabled == 0 {
        return None;
    }
    let raw_type = read_u32_le(buf, 0x18C);
    let light_type = match raw_type {
        3 => EngineLightType::Point,
        4 => EngineLightType::Spot,
        _ => return None,
    };

    let color_rgb = [
        read_f32_le(buf, 0xC8),
        read_f32_le(buf, 0xCC),
        read_f32_le(buf, 0xD0),
    ];
    let intensity = read_f32_le(buf, 0xD4);
    let position = [
        read_f32_le(buf, 0xD8),
        read_f32_le(buf, 0xDC),
        read_f32_le(buf, 0xE0),
    ];
    let direction = [
        read_f32_le(buf, 0xE4),
        read_f32_le(buf, 0xE8),
        read_f32_le(buf, 0xEC),
    ];
    let right = [
        read_f32_le(buf, 0xFC),
        read_f32_le(buf, 0x100),
        read_f32_le(buf, 0x104),
    ];
    let atten_type = read_u32_le(buf, 0x108);
    let range_start = read_f32_le(buf, 0x10C);
    let range_end = read_f32_le(buf, 0x110);
    let inner_cone_full_rad = read_f32_le(buf, 0x120);
    let outer_cone_delta_rad = read_f32_le(buf, 0x124);
    let softness = read_f32_le(buf, 0x128);

    // Reject corrupted/non-finite transforms or intensities right at extraction time.
    if !intensity.is_finite()
        || !position[0].is_finite()
        || !position[1].is_finite()
        || !position[2].is_finite()
        || !color_rgb[0].is_finite()
        || !color_rgb[1].is_finite()
        || !color_rgb[2].is_finite()
    {
        return None;
    }

    let obj_id = read_u32_le(buf, 0x04);
    let name_hash = name_hash_override.unwrap_or(obj_id);
    let safe_diffuse_mult = if diffuse_mult.is_finite() && diffuse_mult > 0.0 && diffuse_mult <= 64.0 {
        diffuse_mult
    } else {
        1.0
    };

    let ptr_bits = light_addr as u64;
    let source_id = ptr_bits
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ ((name_hash as u64) << 16)
        ^ (raw_type as u64);

    Some(RawEngineLight {
        source_id,
        name_hash,
        light_type,
        position,
        direction,
        right,
        color_rgb,
        intensity,
        diffuse_mult: safe_diffuse_mult,
        atten_type,
        range_start,
        range_end,
        inner_cone_full_rad,
        outer_cone_delta_rad,
        softness,
        is_dynamic: light_type == EngineLightType::Spot,
    })
}

/// Copies a single `pure3d::Light` safely using isolated, Drop-free SEH probes.
/// A fault on an optional field (`name_ptr` or `extra_ptr`) degrades cleanly to safe defaults
/// instead of aborting the light or the rest of the frame's light list.
unsafe fn read_single_light_safe(light_addr: usize) -> Result<Option<RawEngineLight>, u32> {
    if !is_plausible_user_ptr(light_addr) {
        return Ok(None);
    }
    let mut core = [0u8; LIGHT_CORE_BYTES];
    let core_ok = seh_try(|| {
        std::ptr::copy_nonoverlapping(light_addr as *const u8, core.as_mut_ptr(), LIGHT_CORE_BYTES);
    });
    if core_ok.is_err() {
        return Err(1);
    }

    // Fast pre-check before touching optional sub-pointers (`name_ptr` / `extra_ptr`).
    if core[0x158] == 0 {
        return Ok(None);
    }
    let raw_type = read_u32_le(&core, 0x18C);
    if raw_type != 3 && raw_type != 4 {
        return Ok(None);
    }

    let name_ptr = read_u32_le(&core, 0x08) as usize;
    let name_hash_override = if is_plausible_user_ptr(name_ptr) {
        let mut h = 0u32;
        if seh_try(|| {
            h = *((name_ptr + 0x04) as *const u32);
        })
        .is_ok()
        {
            Some(h)
        } else {
            None
        }
    } else {
        None
    };

    // `[light + 0x210]` is an optional polymorphic `UserData*` (`LightExtra*`).
    // Read both the pointer slot and its `+0x0C` diffuse multiplier inside isolated SEH probes
    // so light subclasses without `+0x210` or with smaller user-data never fault extraction.
    let mut diffuse_mult = 1.0f32;
    let mut extra_ptr = 0usize;
    if seh_try(|| {
        extra_ptr = *((light_addr + 0x210) as *const usize);
    })
    .is_ok()
        && is_plausible_user_ptr(extra_ptr)
    {
        let mut m = 1.0f32;
        if seh_try(|| {
            m = *((extra_ptr + 0x0C) as *const f32);
        })
        .is_ok()
            && m.is_finite()
            && m > 0.01
            && m <= 64.0
        {
            diffuse_mult = m;
        }
    }

    Ok(parse_light_core_bytes(
        &core,
        light_addr,
        name_hash_override,
        diffuse_mult,
    ))
}

unsafe fn copy_vector_pointers(
    begin: usize,
    end: usize,
    out: &mut [usize; MAX_READ_LIGHTS],
    out_len: &mut usize,
) -> Result<usize, ()> {
    let Some(count) = validate_light_vector_range(begin, end) else {
        return Ok(0);
    };
    if count == 0 {
        return Ok(0);
    }
    let remaining = MAX_READ_LIGHTS.saturating_sub(*out_len);
    let to_read = count.min(remaining);
    if to_read == 0 {
        return Ok(count);
    }
    let mut tmp = [0usize; MAX_READ_LIGHTS];
    seh_try(|| {
        std::ptr::copy_nonoverlapping(begin as *const usize, tmp.as_mut_ptr(), to_read);
    })?;
    for &p in &tmp[..to_read] {
        if !is_plausible_user_ptr(p) {
            continue;
        }
        // Deduplicate pointers if merging primary + fallback vectors.
        if !out[..*out_len].contains(&p) && *out_len < MAX_READ_LIGHTS {
            out[*out_len] = p;
            *out_len += 1;
        }
    }
    Ok(count)
}

unsafe fn capture_lighting_manager(lighting_mgr: *mut c_void) {
    let mgr_addr = lighting_mgr as usize;
    if !is_plausible_user_ptr(mgr_addr) {
        return;
    }

    // Step 1: Read LightingManager vector headers in a small Drop-free SEH guard.
    let mut lighting_mode = 0u32;
    let mut all_begin = 0usize;
    let mut all_end = 0usize;
    let mut active_begin = 0usize;
    let mut active_end = 0usize;
    let mut sorted_begin = 0usize;
    let mut sorted_end = 0usize;

    let hdr_ok = seh_try(|| {
        let mgr = mgr_addr as *const u8;
        lighting_mode = *(mgr as *const u32);
        all_begin = *(mgr.add(0x04) as *const usize);
        all_end = *(mgr.add(0x08) as *const usize);
        active_begin = *(mgr.add(0x14) as *const usize);
        active_end = *(mgr.add(0x18) as *const usize);
        sorted_begin = *(mgr.add(0x24) as *const usize);
        sorted_end = *(mgr.add(0x28) as *const usize);
    });
    if hdr_ok.is_err() {
        let f = HEADER_FAULTS.fetch_add(1, Ordering::Relaxed);
        if f < 4 {
            log_msg!(
                "[V59-LIGHTS] SEH fault reading LightingManager header mgr={:p}\n",
                lighting_mgr
            );
        }
        return;
    }

    // Step 2: Copy light pointers out of `all_lights` (and fallback active/sorted vectors if empty).
    let mut ptrs = [0usize; MAX_READ_LIGHTS];
    let mut ptr_count = 0usize;
    let mut total_entries = 0usize;

    match copy_vector_pointers(all_begin, all_end, &mut ptrs, &mut ptr_count) {
        Ok(n) => total_entries = n,
        Err(()) => {
            let f = HEADER_FAULTS.fetch_add(1, Ordering::Relaxed);
            if f < 4 {
                log_msg!(
                    "[V59-LIGHTS] SEH fault copying all_lights mgr={:p} begin={:#X} end={:#X}\n",
                    lighting_mgr,
                    all_begin,
                    all_end
                );
            }
        }
    }
    if ptr_count == 0 {
        if let Ok(n) = copy_vector_pointers(active_begin, active_end, &mut ptrs, &mut ptr_count) {
            total_entries = total_entries.max(n);
        }
        if let Ok(n) = copy_vector_pointers(sorted_begin, sorted_end, &mut ptrs, &mut ptr_count) {
            total_entries = total_entries.max(n);
        }
    }

    // Step 3: Decode each light independently (NO Vec mutation inside SEH!).
    let mut extracted = Vec::<RawEngineLight>::with_capacity(ptr_count.min(128));
    for (idx, &p) in ptrs[..ptr_count].iter().enumerate() {
        match read_single_light_safe(p) {
            Ok(Some(light)) => extracted.push(light),
            Ok(None) => {}
            Err(step) => {
                let f = LIGHT_FAULTS.fetch_add(1, Ordering::Relaxed);
                if f < 4 {
                    log_msg!(
                        "[V59-LIGHTS] SEH fault reading light step={} idx={}/{} ptr={:#X} mgr={:p}\n",
                        step,
                        idx,
                        ptr_count,
                        p,
                        lighting_mgr
                    );
                }
            }
        }
    }

    if !extracted.is_empty() && !FIRST_LIVE_LOGGED.swap(true, Ordering::Relaxed) {
        log_msg!(
            "[V59-LIGHTS] First live engine light capture OK: mode={} vectorEntries={} activePointSpot={}\n",
            lighting_mode,
            total_entries,
            extracted.len()
        );
    }

    let now = GetTickCount();
    let mut snap = SNAPSHOT.write();
    snap.sequence = snap.sequence.wrapping_add(1);
    snap.tick = now;
    snap.lighting_mode = lighting_mode;
    snap.total_vector_entries = total_entries as u32;
    snap.lights = extracted;
}

#[no_mangle]
pub unsafe extern "C" fn proto_rust_collect_frame_lights(
    lighting_mgr: *mut c_void,
    render_ctx: *mut c_void,
) {
    let orig_ptr = ORIG_COLLECT_FRAME_LIGHTS.load(Ordering::Acquire);
    if !orig_ptr.is_null() {
        let orig: CollectFrameLightsFn = std::mem::transmute(orig_ptr);
        orig(lighting_mgr, render_ctx);
    }
    COLLECT_CALLS.fetch_add(1, Ordering::Relaxed);
    let need_lights = remix_api_config().api_lights_enabled || is_smart360_active();
    if need_lights {
        capture_lighting_manager(lighting_mgr);
    }
}

pub fn install_engine_lights_hook(engine: HMODULE) -> bool {
    if engine.is_null() || INSTALLED.load(Ordering::Acquire) {
        return INSTALLED.load(Ordering::Acquire);
    }
    let Some(layout) = resolve_engine_layout(engine) else {
        log_msg!("[V58-LIGHTS] Unsupported engine SHA256; direct engine light hook disabled\n");
        return false;
    };
    let base = engine as *const u8;
    unsafe {
        let target = base.add(layout.collect_frame_lights_rva) as *mut c_void;
        let actual = std::slice::from_raw_parts(
            target as *const u8,
            layout.collect_frame_lights_bytes.len(),
        );
        if actual != layout.collect_frame_lights_bytes {
            log_msg!(
                "[V58-LIGHTS] CollectFrameLights prologue mismatch at rva={:#X}; disabled\n",
                layout.collect_frame_lights_rva
            );
            return false;
        }
        let mut orig: *mut c_void = std::ptr::null_mut();
        let status = MH_CreateHook(
            target,
            proto_hook_collect_frame_lights as *mut c_void,
            &mut orig,
        );
        if status != MH_OK {
            log_msg!("[V58-LIGHTS] MH_CreateHook failed status={}\n", status);
            return false;
        }
        ORIG_COLLECT_FRAME_LIGHTS.store(orig, Ordering::Release);
        if MH_EnableHook(target) != MH_OK {
            MH_RemoveHook(target);
            ORIG_COLLECT_FRAME_LIGHTS.store(std::ptr::null_mut(), Ordering::Release);
            log_msg!("[V58-LIGHTS] MH_EnableHook failed\n");
            return false;
        }
        INSTALLED.store(true, Ordering::Release);
        log_msg!(
            "[V58-LIGHTS] Hooked LightingManager::CollectFrameLights at {:p} (rva={:#X})\n",
            target,
            layout.collect_frame_lights_rva
        );
        true
    }
}

pub fn engine_lights_hook_installed() -> bool {
    INSTALLED.load(Ordering::Acquire)
}

pub fn engine_lights_fault_counts() -> (u32, u32) {
    (
        HEADER_FAULTS.load(Ordering::Relaxed),
        LIGHT_FAULTS.load(Ordering::Relaxed),
    )
}

/// Returns a cloned snapshot of the latest captured `pure3d::Light` entries if fresh (`<= max_age_ms`).
pub fn snapshot_engine_lights(max_age_ms: u32) -> Option<EngineLightSnapshot> {
    let snap = SNAPSHOT.read();
    if snap.sequence == 0 {
        return None;
    }
    let now = unsafe { GetTickCount() };
    if now.wrapping_sub(snap.tick) > max_age_ms {
        return None;
    }
    Some(snap.clone())
}

pub fn clear_engine_lights_snapshot() {
    let mut snap = SNAPSHOT.write();
    snap.lights.clear();
    snap.total_vector_entries = 0;
}
