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
use crate::engine::identity::{ptr_in_module, resolve_engine_identity};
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
pub const LIGHT_RAW_DUMP_BYTES: usize = 0xC0;
const MAX_VECTOR_ENTRIES: usize = 8192;
const DUMP_ARM_DEBOUNCE_MS: u32 = 250;

static ORIG_COLLECT_FRAME_LIGHTS: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ENGINE_MODULE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static INSTALLED: AtomicBool = AtomicBool::new(false);
static HEADER_FAULTS: AtomicU32 = AtomicU32::new(0);
static LIGHT_FAULTS: AtomicU32 = AtomicU32::new(0);
static COLLECT_CALLS: AtomicU32 = AtomicU32::new(0);
static FIRST_LIVE_LOGGED: AtomicBool = AtomicBool::new(false);
static FIRST_SKY_LIGHT_LOGGED: AtomicBool = AtomicBool::new(false);
static DUMP_CAPTURE_ARMED: AtomicBool = AtomicBool::new(false);
static LAST_DUMP_ARM_TICK: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Debug)]
pub struct RawLightDumpEntry {
    pub light_ptr: usize,
    pub vtable_ptr: usize,
    pub vtable_rva: Option<usize>,
    pub ref_count: u32,
    pub tuid: u64,
    pub raw_type: u32,
    pub enabled: u8,
    pub position: [f32; 3],
    pub forward: [f32; 3],
    pub right: [f32; 3],
    pub color_rgb: [f32; 3],
    pub intensity: f32,
    pub diffuse_mult: f32,
    pub atten_type: u32,
    pub range_start: f32,
    pub range_end: f32,
    pub atten_falloff_114: f32,
    pub atten_mode_118: u32,
    pub inner_cone_full_rad: f32,
    pub outer_cone_delta_rad: f32,
    pub softness: f32,
    pub flag_130: u8,
    pub cookie_134: usize,
    pub tex_138: usize,
    pub shadow_map_15c: usize,
    pub is_shadow_caster_160: u8,
    pub shadow_res_164: u32,
    pub flag_170: u8,
    pub dirty_flags_174: u32,
    pub serial_id_178: u32,
    pub flag_188: u8,
    pub flag_190: u8,
    pub decay_194: Option<[f32; 3]>,
    pub light_group_20c: Option<u32>,
    pub user_data_ptr: usize,
    pub user_data_vtable: usize,
    pub user_data_vtable_rva: Option<usize>,
    pub user_data_floats: Option<[f32; 4]>,
    pub user_data_cat_18: Option<u32>,
    pub pool_idx_214: Option<u16>,
    pub flag_216: Option<u8>,
    /// Bitmask of `LightingManager` vectors containing this pointer:
    /// bit 0 = `all_lights` (`+0x04`), bit 1 = `active_lights` (`+0x14`), bit 2 = `sorted_point_lights` (`+0x24`).
    pub vec_mask: u8,
    pub raw_head: [u8; LIGHT_RAW_DUMP_BYTES],
    pub parsed: Option<RawEngineLight>,
}

#[derive(Clone, Debug, Default)]
pub struct EngineLightDumpCapture {
    pub sequence: u32,
    pub tick: u32,
    pub lighting_mode: u32,
    pub total_all: u32,
    pub total_active: u32,
    pub total_sorted_point: u32,
    pub skipped_global_amb_dir: u32,
    pub entries: Vec<RawLightDumpEntry>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParsedGlobalLight {
    Ambient {
        color_rgb: [f32; 3],
        intensity: f32,
        diffuse_mult: f32,
    },
    Directional {
        forward: [f32; 3],
        color_rgb: [f32; 3],
        intensity: f32,
        diffuse_mult: f32,
        is_shadow_caster: bool,
        flag_190: u8,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EngineGlobalSkyLight {
    pub sequence: u32,
    pub tick: u32,
    pub lighting_mode: u32,
    pub has_directional: bool,
    pub dir_forward: [f32; 3],
    pub dir_color_rgb: [f32; 3],
    pub dir_intensity: f32,
    pub dir_is_shadow_caster: bool,
    pub directional_count: u32,
    pub has_ambient: bool,
    pub ambient_rgb: [f32; 3],
    pub ambient_count: u32,
}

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

static GLOBAL_SKY_LIGHT: SrwLock<EngineGlobalSkyLight> = SrwLock::new(EngineGlobalSkyLight {
    sequence: 0,
    tick: 0,
    lighting_mode: 0,
    has_directional: false,
    dir_forward: [0.0; 3],
    dir_color_rgb: [0.0; 3],
    dir_intensity: 0.0,
    dir_is_shadow_caster: false,
    directional_count: 0,
    has_ambient: false,
    ambient_rgb: [0.0; 3],
    ambient_count: 0,
});

static PENDING_DUMP: SrwLock<Option<EngineLightDumpCapture>> = SrwLock::new(None);

/// Arms a one-shot deep capture of active `pure3d::Light` objects on the next
/// `LightingManager::CollectFrameLights` call, debounced to avoid log spam.
pub fn arm_engine_light_dump_capture() -> bool {
    let now = unsafe { GetTickCount() };
    let prev_tick = LAST_DUMP_ARM_TICK.load(Ordering::Relaxed);
    if prev_tick != 0 && now.wrapping_sub(prev_tick) < DUMP_ARM_DEBOUNCE_MS {
        return false;
    }
    if DUMP_CAPTURE_ARMED.swap(true, Ordering::AcqRel) {
        return false;
    }
    LAST_DUMP_ARM_TICK.store(now, Ordering::Relaxed);
    true
}

#[inline]
pub fn is_engine_light_dump_armed() -> bool {
    DUMP_CAPTURE_ARMED.load(Ordering::Acquire)
}

pub fn take_engine_light_dump_capture() -> Option<EngineLightDumpCapture> {
    PENDING_DUMP.write().take()
}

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

/// Pure, allocation-free parser for the first `LIGHT_CORE_BYTES` (`0x194`) of a `pure3d::Light`
/// combined with SEH-probed tail metadata (`light_group` at `+0x20C`, `flag_216` at `+0x216`,
/// and `has_user_data` from `+0x210 != NULL`).
pub fn parse_light_core_bytes_with_tail(
    buf: &[u8; LIGHT_CORE_BYTES],
    light_addr: usize,
    name_hash_override: Option<u32>,
    diffuse_mult: f32,
    light_group: u32,
    flag_216: u8,
    has_user_data: bool,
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
    let tuid_lo = read_u32_le(buf, 0x08) as u64;
    let tuid_hi = read_u32_le(buf, 0x0C) as u64;
    let tuid = tuid_lo | (tuid_hi << 32);
    let is_shadow_caster = buf[0x160] != 0;
    let flag_190 = buf[0x190];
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
        tuid,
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
        is_shadow_caster,
        flag_190,
        light_group,
        flag_216,
        has_user_data,
    })
}

/// Convenience wrapper for core-only tests (defaults tail metadata to anonymous/null-userdata).
pub fn parse_light_core_bytes(
    buf: &[u8; LIGHT_CORE_BYTES],
    light_addr: usize,
    name_hash_override: Option<u32>,
    diffuse_mult: f32,
) -> Option<RawEngineLight> {
    parse_light_core_bytes_with_tail(buf, light_addr, name_hash_override, diffuse_mult, 0, 0, false)
}

/// Pure, allocation-free parser for global `Ambient` (`raw_type == 1`) and `Directional`
/// (`raw_type == 2`) lights inside `LightingManager::CollectFrameLights`.
/// Verified against `prototypeenginef.dll` reflection table (`0x111D4650`: `1=Ambient`, `2=Directional`).
pub fn parse_global_amb_dir_core_bytes(
    buf: &[u8; LIGHT_CORE_BYTES],
    diffuse_mult: f32,
) -> Option<ParsedGlobalLight> {
    if buf[0x158] == 0 {
        return None;
    }
    let raw_type = read_u32_le(buf, 0x18C);
    if raw_type != 1 && raw_type != 2 {
        return None;
    }
    let color_rgb = [
        read_f32_le(buf, 0xC8),
        read_f32_le(buf, 0xCC),
        read_f32_le(buf, 0xD0),
    ];
    let intensity = read_f32_le(buf, 0xD4);
    if !intensity.is_finite()
        || intensity < 0.0
        || intensity > 64.0
        || !color_rgb[0].is_finite()
        || !color_rgb[1].is_finite()
        || !color_rgb[2].is_finite()
    {
        return None;
    }
    let safe_mult = if diffuse_mult.is_finite() && diffuse_mult > 0.0 && diffuse_mult <= 64.0 {
        diffuse_mult
    } else {
        1.0
    };
    if raw_type == 1 {
        return Some(ParsedGlobalLight::Ambient {
            color_rgb: [
                color_rgb[0].max(0.0),
                color_rgb[1].max(0.0),
                color_rgb[2].max(0.0),
            ],
            intensity,
            diffuse_mult: safe_mult,
        });
    }
    let raw_fwd = [
        read_f32_le(buf, 0xE4),
        read_f32_le(buf, 0xE8),
        read_f32_le(buf, 0xEC),
    ];
    if !raw_fwd[0].is_finite() || !raw_fwd[1].is_finite() || !raw_fwd[2].is_finite() {
        return None;
    }
    let len_sq = raw_fwd[0] * raw_fwd[0] + raw_fwd[1] * raw_fwd[1] + raw_fwd[2] * raw_fwd[2];
    if !len_sq.is_finite() || len_sq < 1.0e-8 {
        return None;
    }
    let inv_len = 1.0 / len_sq.sqrt();
    Some(ParsedGlobalLight::Directional {
        forward: [raw_fwd[0] * inv_len, raw_fwd[1] * inv_len, raw_fwd[2] * inv_len],
        color_rgb: [
            color_rgb[0].max(0.0),
            color_rgb[1].max(0.0),
            color_rgb[2].max(0.0),
        ],
        intensity,
        diffuse_mult: safe_mult,
        is_shadow_caster: buf[0x160] != 0,
        flag_190: buf[0x190],
    })
}

/// Selects the primary sun `Directional` light (shadow-casting + downward-pointing + brightest)
/// and accumulates active `Ambient` sky color from a frame's global engine lights.
pub fn select_primary_sky_light(
    globals: &[ParsedGlobalLight],
    sequence: u32,
    tick: u32,
    lighting_mode: u32,
) -> EngineGlobalSkyLight {
    let mut out = EngineGlobalSkyLight {
        sequence,
        tick,
        lighting_mode,
        ..EngineGlobalSkyLight::default()
    };
    let mut best_score = -1.0f32;
    let mut amb_acc = [0.0f32; 3];

    for g in globals {
        match *g {
            ParsedGlobalLight::Ambient {
                color_rgb,
                intensity,
                diffuse_mult,
            } => {
                let scale = (intensity * diffuse_mult).clamp(0.0, 16.0);
                let eff = [
                    (color_rgb[0] * scale).clamp(0.0, 8.0),
                    (color_rgb[1] * scale).clamp(0.0, 8.0),
                    (color_rgb[2] * scale).clamp(0.0, 8.0),
                ];
                let luma = 0.2126 * eff[0] + 0.7152 * eff[1] + 0.0722 * eff[2];
                if luma > 1.0e-5 {
                    amb_acc[0] = (amb_acc[0] + eff[0]).min(8.0);
                    amb_acc[1] = (amb_acc[1] + eff[1]).min(8.0);
                    amb_acc[2] = (amb_acc[2] + eff[2]).min(8.0);
                    out.ambient_count += 1;
                    out.has_ambient = true;
                }
            }
            ParsedGlobalLight::Directional {
                forward,
                color_rgb,
                intensity,
                diffuse_mult,
                is_shadow_caster,
                ..
            } => {
                let scale = (intensity * diffuse_mult).clamp(0.0, 16.0);
                let eff = [
                    (color_rgb[0] * scale).clamp(0.0, 16.0),
                    (color_rgb[1] * scale).clamp(0.0, 16.0),
                    (color_rgb[2] * scale).clamp(0.0, 16.0),
                ];
                let luma = 0.2126 * eff[0] + 0.7152 * eff[1] + 0.0722 * eff[2];
                out.directional_count += 1;
                if luma <= 1.0e-5 {
                    continue;
                }
                let mut score = luma;
                if is_shadow_caster {
                    score += 1000.0;
                }
                // Prefer downward-shining sky/sun lights over upward ground-bounce fill lights.
                if forward[1] < 0.05 {
                    score += 100.0;
                }
                if score > best_score {
                    best_score = score;
                    out.has_directional = true;
                    out.dir_forward = forward;
                    out.dir_color_rgb = eff;
                    out.dir_intensity = scale;
                    out.dir_is_shadow_caster = is_shadow_caster;
                }
            }
        }
    }

    if out.has_ambient {
        out.ambient_rgb = amb_acc;
    }
    out
}

enum DecodedLightEntry {
    None,
    Positional(RawEngineLight),
    Global(ParsedGlobalLight),
}

/// Copies a single `pure3d::Light` safely using isolated, Drop-free SEH probes.
/// A fault on an optional field (`name_ptr` or `extra_ptr`) degrades cleanly to safe defaults
/// instead of aborting the light or the rest of the frame's light list.
unsafe fn read_single_light_safe(
    light_addr: usize,
    want_positional: bool,
    want_global: bool,
) -> Result<DecodedLightEntry, u32> {
    if !is_plausible_user_ptr(light_addr) {
        return Ok(DecodedLightEntry::None);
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
        return Ok(DecodedLightEntry::None);
    }
    let raw_type = read_u32_le(&core, 0x18C);
    if (raw_type == 1 || raw_type == 2) && want_global {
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
        return Ok(match parse_global_amb_dir_core_bytes(&core, diffuse_mult) {
            Some(g) => DecodedLightEntry::Global(g),
            None => DecodedLightEntry::None,
        });
    }
    if !want_positional || (raw_type != 3 && raw_type != 4) {
        return Ok(DecodedLightEntry::None);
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

    // Probe tail metadata `[0x20C..0x217]`:
    //   +0x20C u32 light_group (`0` on anonymous fill spheres; `0xFFFFFFFF` on prop lamps)
    //   +0x210 *const LightUserData (`ProtoLightUserData*`; diffuse_mult at `[extra + 0x0C]`)
    //   +0x214 u16 pool_idx
    //   +0x216 u8  flag_216 (`0` on anonymous fill spheres; `1` on prop lamps)
    // On SEH fault, conservative defaults (`light_group=u32::MAX, flag_216=1, has_user_data=true`)
    // ensure a valid light is NEVER accidentally dropped by FilterRoadFillPoints.
    let mut diffuse_mult = 1.0f32;
    let mut light_group = u32::MAX;
    let mut flag_216 = 1u8;
    let mut has_user_data = true;
    let mut extra_ptr = 0usize;
    let mut tail = [0u8; 12];
    if seh_try(|| {
        std::ptr::copy_nonoverlapping((light_addr + 0x20C) as *const u8, tail.as_mut_ptr(), 12);
    })
    .is_ok()
    {
        light_group = read_u32_le(&tail, 0);
        extra_ptr = read_u32_le(&tail, 4) as usize;
        flag_216 = tail[10];
        has_user_data = extra_ptr != 0;
    } else if seh_try(|| {
        extra_ptr = *((light_addr + 0x210) as *const usize);
    })
    .is_ok()
    {
        has_user_data = extra_ptr != 0;
    }

    if is_plausible_user_ptr(extra_ptr) {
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

    Ok(match parse_light_core_bytes_with_tail(
        &core,
        light_addr,
        name_hash_override,
        diffuse_mult,
        light_group,
        flag_216,
        has_user_data,
    ) {
        Some(light) => DecodedLightEntry::Positional(light),
        None => DecodedLightEntry::None,
    })
}

/// Deep SEH-guarded snapshot of one active `pure3d::Light` used ONLY on the single frame
/// requested by `F11` or the overlay button `"Dump Nearest Lights (F11)"`.
/// Returns `Ok(Some(entry))` for enabled positional lights (`raw_type >= 3`),
/// `Ok(None)` for disabled lights, or `Err(0)` when skipped as global Ambient/Directional (`1`/`2`).
unsafe fn read_single_light_dump_safe(
    light_addr: usize,
    vec_mask: u8,
    engine_mod: HMODULE,
) -> Result<Option<RawLightDumpEntry>, u32> {
    if !is_plausible_user_ptr(light_addr) {
        return Ok(None);
    }
    let mut core = [0u8; LIGHT_CORE_BYTES];
    if seh_try(|| {
        std::ptr::copy_nonoverlapping(light_addr as *const u8, core.as_mut_ptr(), LIGHT_CORE_BYTES);
    })
    .is_err()
    {
        return Err(1);
    }

    let enabled = core[0x158];
    if enabled == 0 {
        return Ok(None);
    }
    let raw_type = read_u32_le(&core, 0x18C);
    if raw_type == 1 || raw_type == 2 {
        return Err(0);
    }

    let mut raw_head = [0u8; LIGHT_RAW_DUMP_BYTES];
    raw_head.copy_from_slice(&core[..LIGHT_RAW_DUMP_BYTES]);

    let vtable_ptr = read_u32_le(&core, 0x00) as usize;
    let vtable_rva = if !engine_mod.is_null() && ptr_in_module(engine_mod, vtable_ptr as *const c_void)
    {
        Some(vtable_ptr.wrapping_sub(engine_mod as usize))
    } else {
        None
    };
    let ref_count = read_u32_le(&core, 0x04);
    let tuid_lo = read_u32_le(&core, 0x08) as u64;
    let tuid_hi = read_u32_le(&core, 0x0C) as u64;
    let tuid = tuid_lo | (tuid_hi << 32);

    let name_ptr = tuid_lo as usize;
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

    let mut decay_194 = None;
    let mut d3 = [0.0f32; 3];
    if seh_try(|| {
        std::ptr::copy_nonoverlapping(
            (light_addr + 0x194) as *const u8,
            d3.as_mut_ptr() as *mut u8,
            12,
        );
    })
    .is_ok()
    {
        decay_194 = Some(d3);
    }

    let mut light_group_20c = None;
    let mut grp = 0u32;
    if seh_try(|| {
        grp = *((light_addr + 0x20C) as *const u32);
    })
    .is_ok()
    {
        light_group_20c = Some(grp);
    }

    let mut pool_idx_214 = None;
    let mut pidx = 0u16;
    if seh_try(|| {
        pidx = *((light_addr + 0x214) as *const u16);
    })
    .is_ok()
    {
        pool_idx_214 = Some(pidx);
    }

    let mut flag_216 = None;
    let mut f216 = 0u8;
    if seh_try(|| {
        f216 = *((light_addr + 0x216) as *const u8);
    })
    .is_ok()
    {
        flag_216 = Some(f216);
    }

    let mut diffuse_mult = 1.0f32;
    let mut user_data_ptr = 0usize;
    let mut user_data_vtable = 0usize;
    let mut user_data_vtable_rva = None;
    let mut user_data_floats = None;
    let mut user_data_cat_18 = None;
    let mut user_data_readable = false;
    if seh_try(|| {
        user_data_ptr = *((light_addr + 0x210) as *const usize);
    })
    .is_ok()
    {
        user_data_readable = true;
    }
    if user_data_readable && is_plausible_user_ptr(user_data_ptr) {
        let mut ud = [0u8; 0x1C];
        if seh_try(|| {
            std::ptr::copy_nonoverlapping(user_data_ptr as *const u8, ud.as_mut_ptr(), 0x1C);
        })
        .is_ok()
        {
            user_data_vtable = read_u32_le(&ud, 0x00) as usize;
            if !engine_mod.is_null()
                && ptr_in_module(engine_mod, user_data_vtable as *const c_void)
            {
                user_data_vtable_rva = Some(user_data_vtable.wrapping_sub(engine_mod as usize));
            }
            let f08 = read_f32_le(&ud, 0x08);
            let f0c = read_f32_le(&ud, 0x0C);
            let f10 = read_f32_le(&ud, 0x10);
            let f14 = read_f32_le(&ud, 0x14);
            let cat18 = read_u32_le(&ud, 0x18);
            user_data_floats = Some([f08, f0c, f10, f14]);
            user_data_cat_18 = Some(cat18);
            if f0c.is_finite() && f0c > 0.01 && f0c <= 64.0 {
                diffuse_mult = f0c;
            }
        }
    }

    let parsed = parse_light_core_bytes_with_tail(
        &core,
        light_addr,
        name_hash_override,
        diffuse_mult,
        light_group_20c.unwrap_or(u32::MAX),
        flag_216.unwrap_or(1),
        !user_data_readable || user_data_ptr != 0,
    );
    Ok(Some(RawLightDumpEntry {
        light_ptr: light_addr,
        vtable_ptr,
        vtable_rva,
        ref_count,
        tuid,
        raw_type,
        enabled,
        position: [
            read_f32_le(&core, 0xD8),
            read_f32_le(&core, 0xDC),
            read_f32_le(&core, 0xE0),
        ],
        forward: [
            read_f32_le(&core, 0xE4),
            read_f32_le(&core, 0xE8),
            read_f32_le(&core, 0xEC),
        ],
        right: [
            read_f32_le(&core, 0xFC),
            read_f32_le(&core, 0x100),
            read_f32_le(&core, 0x104),
        ],
        color_rgb: [
            read_f32_le(&core, 0xC8),
            read_f32_le(&core, 0xCC),
            read_f32_le(&core, 0xD0),
        ],
        intensity: read_f32_le(&core, 0xD4),
        diffuse_mult,
        atten_type: read_u32_le(&core, 0x108),
        range_start: read_f32_le(&core, 0x10C),
        range_end: read_f32_le(&core, 0x110),
        atten_falloff_114: read_f32_le(&core, 0x114),
        atten_mode_118: read_u32_le(&core, 0x118),
        inner_cone_full_rad: read_f32_le(&core, 0x120),
        outer_cone_delta_rad: read_f32_le(&core, 0x124),
        softness: read_f32_le(&core, 0x128),
        flag_130: core[0x130],
        cookie_134: read_u32_le(&core, 0x134) as usize,
        tex_138: read_u32_le(&core, 0x138) as usize,
        shadow_map_15c: read_u32_le(&core, 0x15C) as usize,
        is_shadow_caster_160: core[0x160],
        shadow_res_164: read_u32_le(&core, 0x164),
        flag_170: core[0x170],
        dirty_flags_174: read_u32_le(&core, 0x174),
        serial_id_178: read_u32_le(&core, 0x178),
        flag_188: core[0x188],
        flag_190: core[0x190],
        decay_194,
        light_group_20c,
        user_data_ptr,
        user_data_vtable,
        user_data_vtable_rva,
        user_data_floats,
        user_data_cat_18,
        pool_idx_214,
        flag_216,
        vec_mask,
        raw_head,
        parsed,
    }))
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

unsafe fn capture_lighting_manager(
    lighting_mgr: *mut c_void,
    need_regular_snapshot: bool,
    need_sky_snapshot: bool,
) {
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
    let all_count_only = ptr_count;
    if ptr_count == 0 {
        if let Ok(n) = copy_vector_pointers(active_begin, active_end, &mut ptrs, &mut ptr_count) {
            total_entries = total_entries.max(n);
        }
        if let Ok(n) = copy_vector_pointers(sorted_begin, sorted_end, &mut ptrs, &mut ptr_count) {
            total_entries = total_entries.max(n);
        }
    }

    let now = GetTickCount();
    let capture_dump = DUMP_CAPTURE_ARMED.swap(false, Ordering::AcqRel);
    if capture_dump {
        let mut act_ptrs = [0usize; MAX_READ_LIGHTS];
        let mut act_len = 0usize;
        let total_active = copy_vector_pointers(active_begin, active_end, &mut act_ptrs, &mut act_len)
            .unwrap_or(0);
        let mut sort_ptrs = [0usize; MAX_READ_LIGHTS];
        let mut sort_len = 0usize;
        let total_sorted = copy_vector_pointers(sorted_begin, sorted_end, &mut sort_ptrs, &mut sort_len)
            .unwrap_or(0);

        // Merge any pointers present in active/sorted that were not in `ptrs` yet.
        let mut dump_ptrs = ptrs;
        let mut dump_len = ptr_count;
        for &p in act_ptrs[..act_len].iter().chain(sort_ptrs[..sort_len].iter()) {
            if !dump_ptrs[..dump_len].contains(&p) && dump_len < MAX_READ_LIGHTS {
                dump_ptrs[dump_len] = p;
                dump_len += 1;
            }
        }

        let engine_mod = ENGINE_MODULE.load(Ordering::Acquire) as HMODULE;
        let mut dump_entries = Vec::<RawLightDumpEntry>::with_capacity(dump_len.min(128));
        let mut skipped_global = 0u32;
        for &p in &dump_ptrs[..dump_len] {
            let mut mask = 0u8;
            if ptrs[..all_count_only].contains(&p) {
                mask |= 1;
            }
            if act_ptrs[..act_len].contains(&p) {
                mask |= 2;
            }
            if sort_ptrs[..sort_len].contains(&p) {
                mask |= 4;
            }
            match read_single_light_dump_safe(p, mask, engine_mod) {
                Ok(Some(entry)) => dump_entries.push(entry),
                Ok(None) => {}
                Err(0) => skipped_global += 1,
                Err(_) => {
                    LIGHT_FAULTS.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        let seq = COLLECT_CALLS.load(Ordering::Relaxed);
        *PENDING_DUMP.write() = Some(EngineLightDumpCapture {
            sequence: seq,
            tick: now,
            lighting_mode,
            total_all: total_entries as u32,
            total_active: total_active as u32,
            total_sorted_point: total_sorted as u32,
            skipped_global_amb_dir: skipped_global,
            entries: dump_entries,
        });
    }

    if !need_regular_snapshot && !need_sky_snapshot {
        return;
    }

    // Step 3: Decode each light independently (NO Vec mutation inside SEH!).
    let mut extracted = if need_regular_snapshot {
        Vec::<RawEngineLight>::with_capacity(ptr_count.min(128))
    } else {
        Vec::new()
    };
    let mut globals = if need_sky_snapshot {
        Vec::<ParsedGlobalLight>::with_capacity(16)
    } else {
        Vec::new()
    };
    for (idx, &p) in ptrs[..ptr_count].iter().enumerate() {
        match read_single_light_safe(p, need_regular_snapshot, need_sky_snapshot) {
            Ok(DecodedLightEntry::Positional(light)) => extracted.push(light),
            Ok(DecodedLightEntry::Global(global)) => globals.push(global),
            Ok(DecodedLightEntry::None) => {}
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

    if need_sky_snapshot && !globals.is_empty() {
        let mut gsnap = GLOBAL_SKY_LIGHT.write();
        let next_seq = gsnap.sequence.wrapping_add(1);
        let sky = select_primary_sky_light(&globals, next_seq, now, lighting_mode);
        if sky.has_directional && !FIRST_SKY_LIGHT_LOGGED.swap(true, Ordering::Relaxed) {
            log_msg!(
                "[V59-LIGHTS] First live engine sky light capture OK: dirCount={} ambCount={} shadow={} dir=({:.3},{:.3},{:.3}) rgb=({:.2},{:.2},{:.2}) amb=({:.2},{:.2},{:.2})\n",
                sky.directional_count,
                sky.ambient_count,
                sky.dir_is_shadow_caster as i32,
                sky.dir_forward[0],
                sky.dir_forward[1],
                sky.dir_forward[2],
                sky.dir_color_rgb[0],
                sky.dir_color_rgb[1],
                sky.dir_color_rgb[2],
                sky.ambient_rgb[0],
                sky.ambient_rgb[1],
                sky.ambient_rgb[2]
            );
        }
        *gsnap = sky;
    }

    if !need_regular_snapshot {
        return;
    }

    if !extracted.is_empty() && !FIRST_LIVE_LOGGED.swap(true, Ordering::Relaxed) {
        log_msg!(
            "[V59-LIGHTS] First live engine light capture OK: mode={} vectorEntries={} activePointSpot={}\n",
            lighting_mode,
            total_entries,
            extracted.len()
        );
    }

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
    let need_sky = crate::bridge::sun_bridge::needs_engine_sky_capture();
    let dump_armed = is_engine_light_dump_armed();
    if need_lights || need_sky || dump_armed {
        capture_lighting_manager(lighting_mgr, need_lights, need_sky);
    }
}

pub fn install_engine_lights_hook(engine: HMODULE) -> bool {
    if engine.is_null() || INSTALLED.load(Ordering::Acquire) {
        return INSTALLED.load(Ordering::Acquire);
    }
    let identity = resolve_engine_identity(engine);
    let Some(lights) = identity.lights else {
        log_msg!(
            "[V58-LIGHTS] Direct engine light hook unavailable (mode={} reason={})\n",
            identity.mode.as_str(),
            identity.lights_status
        );
        return false;
    };
    let base = engine as *const u8;
    unsafe {
        let target = base.add(lights.collect_frame_lights_rva) as *mut c_void;
        let actual = std::slice::from_raw_parts(target as *const u8, 10);
        let frame_size = u32::from_le_bytes([actual[1], actual[2], actual[3], actual[4]]);
        if actual[0] != 0xB8 || actual[5] != 0xE8 || !(0x2000..=0x2200).contains(&frame_size) {
            log_msg!(
                "[V58-LIGHTS] CollectFrameLights prologue mismatch at rva={:#X}; disabled\n",
                lights.collect_frame_lights_rva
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
        ENGINE_MODULE.store(engine as *mut c_void, Ordering::Release);
        INSTALLED.store(true, Ordering::Release);
        log_msg!(
            "[V58-LIGHTS] Hooked LightingManager::CollectFrameLights at {:p} (rva={:#X}, mode={})\n",
            target,
            lights.collect_frame_lights_rva,
            identity.mode.as_str()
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

/// Returns the latest captured global `Directional` + `Ambient` TimeOfDay sky light snapshot
/// if fresh (`<= max_age_ms`).
pub fn snapshot_engine_sky_light(max_age_ms: u32) -> Option<EngineGlobalSkyLight> {
    let snap = *GLOBAL_SKY_LIGHT.read();
    if snap.sequence == 0 {
        return None;
    }
    let now = unsafe { GetTickCount() };
    if now.wrapping_sub(snap.tick) > max_age_ms {
        return None;
    }
    Some(snap)
}

pub fn clear_engine_sky_light() {
    let mut snap = GLOBAL_SKY_LIGHT.write();
    *snap = EngineGlobalSkyLight::default();
}
