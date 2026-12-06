// Dynamic Street Lamp Lighting System via Remix API 1.0.0 (`SphereLight` with shaping + `BulbGlow`).
//
// Architecture:
// - Pure, unit-testable core: profiles, INI codec, Kelvin->RGB, row-major D3D9 World-matrix
//   orthonormal basis extraction, global skydome Day/Dusk/Night cycle (immune to local building
//   shadows), cross-frame nearest-neighbor pole tracker (ReSTIR anti-flicker), Forward Bias
//   budgeting with rear-reflection retention & 25% smoothstep distance fade, and dedicated
//   generation-bumped handle cache with disjoint Remix API hash namespace (`0xA1`/`0xA2`/`0xA3`).
// - Lock-free zero-allocation draw-call hot path (`observe_world_draw`) using full `D3DMATRIX`
//   already recovered by `CameraDrawScope` (zero extra D3D9 calls) and lazy O(1)-cached mip0
//   texture hashing.
// - Interactive Visual Pole Picker (`PickerCandidate`) that projects vivid magenta marker lights
//   onto every world instance of any clicked prop mesh so all Manhattan pole types can be
//   calibrated live in-game without recompilation.

use crate::bridge::remix_api_client::{
    capabilities, create_light, destroy_light, draw_light_instance, ensure_connected,
};
use crate::bridge::sun_bridge::current_sky_signal;
use crate::engine::main_camera::current_main_camera_eye_forward;
use crate::ffi::d3d9::{
    dev_get_texture, failed, res_get_type, succeeded, tex_get_level_desc, tex_lock_rect,
    tex_unlock_rect, ComRef, D3DFMT_DXT1, D3DFMT_DXT2, D3DFMT_DXT3, D3DFMT_DXT4, D3DFMT_DXT5,
    D3DLOCKED_RECT, D3DLOCK_READONLY, D3DMATRIX, D3DPOOL_DEFAULT, D3DRTYPE_TEXTURE,
    D3DSURFACE_DESC, D3DUSAGE_DEPTHSTENCIL, D3DUSAGE_RENDERTARGET, IDirect3DBaseTexture9,
    IDirect3DDevice9, IDirect3DTexture9,
};
use crate::ffi::remix_api::{
    RemixApiFloat3D, RemixApiLightHandle, RemixApiLightInfo, RemixApiLightInfoSphereEXT,
    REMIXAPI_STRUCT_TYPE_LIGHT_INFO, REMIXAPI_STRUCT_TYPE_LIGHT_INFO_SPHERE_EXT,
};
use crate::log_msg;
use crate::policy::visibility_policy::world_pos_if_placed;
use crate::sync::SrwLock;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

pub const MAX_STREET_LAMP_PROFILES: usize = 32;
pub const DEDUP_RADIUS_METERS: f32 = 0.25;
pub const POLE_MATCH_RADIUS_METERS: f32 = 1.50;
pub const POLE_GRID_QUANTIZE_METERS: f32 = 0.50;
pub const POLE_TRACKER_GRACE_FRAMES: u64 = 8;
pub const HANDLE_EXPIRE_GRACE_FRAMES: u64 = 8;
pub const MAX_PICKER_CANDIDATES: usize = 24;
pub const MAX_PICKER_MARKER_INSTANCES: usize = 24;

// Disjoint high-byte Remix API hash namespaces (never collide with `api_lights` `0x50` prefix).
pub const STREET_LAMP_NS_MAIN: u8 = 0xA1;
pub const STREET_LAMP_NS_BULB: u8 = 0xA2;
pub const STREET_LAMP_NS_PICKER: u8 = 0xA3;

// ============================================================================
// Configuration & Profile Schema (INI-Serializable)
// ============================================================================

#[derive(Clone, Debug, PartialEq)]
pub struct StreetLampProfile {
    pub name: String,
    pub num_vertices: u32,
    pub prim_count: u32,
    /// `0` = match by `(num_vertices, prim_count)` only; nonzero = also require diffuse `TexHash`.
    pub tex_hash: u64,
    pub dual_lamp: bool,
    pub offset1: [f32; 3],
    pub offset2: [f32; 3],
    pub local_dir: [f32; 3],
    pub color_temp_k: f32,
    pub intensity: f32,
    pub radius: f32,
    /// Full cone angle in degrees (`30..176`, converted to half-angle for Remix API `shaping`).
    pub cone_angle_deg: f32,
    pub cone_softness: f32,
    pub bulb_glow_enabled: bool,
    pub bulb_glow_intensity: f32,
    pub bulb_glow_radius: f32,
    /// Distance shifted along `-Dir_world` toward the lamp glass/hood.
    pub bulb_glow_offset: f32,
}

impl Default for StreetLampProfile {
    fn default() -> Self {
        Self {
            name: String::from("SinglePole"),
            num_vertices: 0,
            prim_count: 0,
            tex_hash: 0,
            dual_lamp: false,
            offset1: [0.0, 6.2, 1.0],
            offset2: [0.0, 6.2, -1.0],
            local_dir: [0.0, -1.0, 0.0],
            color_temp_k: 2700.0,
            intensity: 480.0,
            radius: 0.18,
            cone_angle_deg: 120.0,
            cone_softness: 0.55,
            bulb_glow_enabled: true,
            bulb_glow_intensity: 90.0,
            bulb_glow_radius: 0.11,
            bulb_glow_offset: 0.08,
        }
    }
}

impl StreetLampProfile {
    pub fn sanitized(mut self) -> Self {
        self.name = self
            .name
            .chars()
            .filter(|c| !c.is_control() && *c != '[' && *c != ']')
            .take(40)
            .collect::<String>()
            .trim()
            .to_owned();
        if self.name.is_empty() {
            self.name = String::from("LampProfile");
        }
        for v in &mut self.offset1 {
            *v = sanitize_f32(*v, 0.0, -30.0, 30.0);
        }
        for v in &mut self.offset2 {
            *v = sanitize_f32(*v, 0.0, -30.0, 30.0);
        }
        for v in &mut self.local_dir {
            *v = sanitize_f32(*v, 0.0, -1.0, 1.0);
        }
        let dlen = vec3_len(&self.local_dir);
        if dlen < 1e-4 {
            self.local_dir = [0.0, -1.0, 0.0];
        } else {
            self.local_dir = [
                self.local_dir[0] / dlen,
                self.local_dir[1] / dlen,
                self.local_dir[2] / dlen,
            ];
        }
        self.color_temp_k = sanitize_f32(self.color_temp_k, 2700.0, 1500.0, 12000.0);
        self.intensity = sanitize_f32(self.intensity, 480.0, 0.0, 20_000.0);
        self.radius = sanitize_f32(self.radius, 0.18, 0.04, 0.80);
        self.cone_angle_deg = sanitize_f32(self.cone_angle_deg, 120.0, 20.0, 176.0);
        self.cone_softness = sanitize_f32(self.cone_softness, 0.55, 0.0, 1.0);
        self.bulb_glow_intensity = sanitize_f32(self.bulb_glow_intensity, 90.0, 0.0, 4_000.0);
        self.bulb_glow_radius = sanitize_f32(self.bulb_glow_radius, 0.11, 0.03, 0.35);
        self.bulb_glow_offset = sanitize_f32(self.bulb_glow_offset, 0.08, -0.50, 0.50);
        self
    }

    pub fn is_valid_signature(&self) -> bool {
        self.num_vertices > 0 && self.prim_count > 0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StreetLampsConfig {
    pub enabled: bool,
    pub force_on: bool,
    /// `< 0.0` = automatic global sky/sun cycle; `0.0..=1.0` = manual override.
    pub override_night_factor: f32,
    pub max_count: u32,
    pub max_distance: f32,
    pub intensity_scale: f32,
    /// Global solar signal above this threshold = full day (`night_factor = 0`).
    pub dusk_start: f32,
    /// Global solar signal below this threshold = full night (`night_factor = 1`).
    pub night_full: f32,
    pub volumetric_scale: f32,
    pub rear_keep_distance: f32,
    pub fade_fraction: f32,
    pub profiles: Vec<StreetLampProfile>,
}

impl Default for StreetLampsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            force_on: false,
            override_night_factor: -1.0,
            max_count: 40,
            max_distance: 120.0,
            intensity_scale: 1.0,
            dusk_start: 0.38,
            night_full: 0.12,
            volumetric_scale: 1.20,
            rear_keep_distance: 25.0,
            fade_fraction: 0.25,
            profiles: Vec::new(),
        }
    }
}

impl StreetLampsConfig {
    pub fn sanitized(mut self) -> Self {
        if !self.override_night_factor.is_finite() || self.override_night_factor < 0.0 {
            self.override_night_factor = -1.0;
        } else {
            self.override_night_factor = self.override_night_factor.clamp(0.0, 1.0);
        }
        self.max_count = self.max_count.clamp(0, 96);
        self.max_distance = sanitize_f32(self.max_distance, 120.0, 20.0, 250.0);
        self.intensity_scale = sanitize_f32(self.intensity_scale, 1.0, 0.0, 5.0);
        self.dusk_start = sanitize_f32(self.dusk_start, 0.38, 0.02, 2.00);
        self.night_full = sanitize_f32(self.night_full, 0.12, 0.0, 1.95);
        if self.night_full >= self.dusk_start - 0.01 {
            self.night_full = (self.dusk_start - 0.01).max(0.0);
        }
        self.volumetric_scale = sanitize_f32(self.volumetric_scale, 1.20, 0.0, 15.0);
        self.rear_keep_distance = sanitize_f32(self.rear_keep_distance, 25.0, 0.0, 80.0);
        self.fade_fraction = sanitize_f32(self.fade_fraction, 0.25, 0.05, 0.50);
        self.profiles.truncate(MAX_STREET_LAMP_PROFILES);
        self.profiles = self.profiles.into_iter().map(|p| p.sanitized()).collect();
        self
    }
}

// ============================================================================
// Pure INI Parser & Section Builder (`[StreetLamps]` + `[StreetLamp.N]`)
// ============================================================================

#[inline]
fn sanitize_f32(val: f32, default: f32, min: f32, max: f32) -> f32 {
    if val.is_finite() {
        val.clamp(min, max)
    } else {
        default
    }
}

fn parse_bool(val: &str, default: bool) -> bool {
    let t = val.trim();
    if t.eq_ignore_ascii_case("true")
        || t.eq_ignore_ascii_case("yes")
        || t.eq_ignore_ascii_case("on")
    {
        return true;
    }
    if t.eq_ignore_ascii_case("false")
        || t.eq_ignore_ascii_case("no")
        || t.eq_ignore_ascii_case("off")
    {
        return false;
    }
    t.parse::<i32>().map_or(default, |v| v != 0)
}

fn parse_vec3(val: &str, default: [f32; 3]) -> [f32; 3] {
    let parts: Vec<&str> = val
        .split(|c: char| c == ',' || c == ';' || c.is_ascii_whitespace())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() < 3 {
        return default;
    }
    let x = parts[0].parse::<f32>().ok().filter(|v| v.is_finite());
    let y = parts[1].parse::<f32>().ok().filter(|v| v.is_finite());
    let z = parts[2].parse::<f32>().ok().filter(|v| v.is_finite());
    match (x, y, z) {
        (Some(x), Some(y), Some(z)) => [x, y, z],
        _ => default,
    }
}

fn parse_hex_u64(val: &str) -> u64 {
    let trimmed = val.trim();
    let hex = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if hex.is_empty() || hex == "0" {
        return 0;
    }
    u64::from_str_radix(hex, 16).unwrap_or(0)
}

/// Pure INI parser for `[StreetLamps]` and indexed `[StreetLamp.0]`, `[StreetLamp.1]`, ...
pub fn parse_street_lamps_ini(ini_text: &str) -> StreetLampsConfig {
    let mut cfg = StreetLampsConfig::default();
    let mut profiles_by_idx: Vec<(usize, StreetLampProfile)> = Vec::new();

    #[derive(Clone, Copy)]
    enum SectionKind {
        Other,
        Global,
        Profile(usize),
    }
    let mut cur = SectionKind::Other;

    for raw_line in ini_text.lines() {
        let line = raw_line
            .split(';')
            .next()
            .unwrap_or("")
            .split('#')
            .next()
            .unwrap_or("")
            .trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let sec = line[1..line.len() - 1].trim();
            if sec.eq_ignore_ascii_case("StreetLamps") {
                cur = SectionKind::Global;
            } else if sec.len() > 11 && sec[..11].eq_ignore_ascii_case("StreetLamp.") {
                if let Ok(idx) = sec[11..].trim().parse::<usize>() {
                    if idx < MAX_STREET_LAMP_PROFILES {
                        if !profiles_by_idx.iter().any(|(i, _)| *i == idx) {
                            let mut p = StreetLampProfile::default();
                            p.name = format!("StreetLamp_{idx}");
                            profiles_by_idx.push((idx, p));
                        }
                        cur = SectionKind::Profile(idx);
                    } else {
                        cur = SectionKind::Other;
                    }
                } else {
                    cur = SectionKind::Other;
                }
            } else {
                cur = SectionKind::Other;
            }
            continue;
        }

        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();

        match cur {
            SectionKind::Other => {}
            SectionKind::Global => {
                if key.eq_ignore_ascii_case("Enabled") {
                    cfg.enabled = parse_bool(val, cfg.enabled);
                } else if key.eq_ignore_ascii_case("ForceOn") {
                    cfg.force_on = parse_bool(val, cfg.force_on);
                } else if key.eq_ignore_ascii_case("OverrideNightFactor") {
                    if let Ok(x) = val.parse::<f32>() {
                        cfg.override_night_factor = x;
                    }
                } else if key.eq_ignore_ascii_case("StreetLampsMaxCount")
                    || key.eq_ignore_ascii_case("MaxCount")
                {
                    if let Ok(x) = val.parse::<u32>() {
                        cfg.max_count = x;
                    }
                } else if key.eq_ignore_ascii_case("StreetLampsMaxDistance")
                    || key.eq_ignore_ascii_case("MaxDistance")
                {
                    if let Ok(x) = val.parse::<f32>() {
                        cfg.max_distance = x;
                    }
                } else if key.eq_ignore_ascii_case("IntensityScale") {
                    if let Ok(x) = val.parse::<f32>() {
                        cfg.intensity_scale = x;
                    }
                } else if key.eq_ignore_ascii_case("DuskStart") {
                    if let Ok(x) = val.parse::<f32>() {
                        cfg.dusk_start = x;
                    }
                } else if key.eq_ignore_ascii_case("NightFull") {
                    if let Ok(x) = val.parse::<f32>() {
                        cfg.night_full = x;
                    }
                } else if key.eq_ignore_ascii_case("VolumetricScale") {
                    if let Ok(x) = val.parse::<f32>() {
                        cfg.volumetric_scale = x;
                    }
                } else if key.eq_ignore_ascii_case("RearKeepDistance") {
                    if let Ok(x) = val.parse::<f32>() {
                        cfg.rear_keep_distance = x;
                    }
                } else if key.eq_ignore_ascii_case("FadeFraction") {
                    if let Ok(x) = val.parse::<f32>() {
                        cfg.fade_fraction = x;
                    }
                }
            }
            SectionKind::Profile(idx) => {
                if let Some((_, prof)) = profiles_by_idx.iter_mut().find(|(i, _)| *i == idx) {
                    if key.eq_ignore_ascii_case("Name") {
                        prof.name = val.to_owned();
                    } else if key.eq_ignore_ascii_case("NumVertices") {
                        if let Ok(x) = val.parse::<u32>() {
                            prof.num_vertices = x;
                        }
                    } else if key.eq_ignore_ascii_case("PrimitiveCount") {
                        if let Ok(x) = val.parse::<u32>() {
                            prof.prim_count = x;
                        }
                    } else if key.eq_ignore_ascii_case("TexHash") {
                        prof.tex_hash = parse_hex_u64(val);
                    } else if key.eq_ignore_ascii_case("DualLamp") {
                        prof.dual_lamp = parse_bool(val, prof.dual_lamp);
                    } else if key.eq_ignore_ascii_case("Offset1") {
                        prof.offset1 = parse_vec3(val, prof.offset1);
                    } else if key.eq_ignore_ascii_case("Offset2") {
                        prof.offset2 = parse_vec3(val, prof.offset2);
                    } else if key.eq_ignore_ascii_case("LocalDir") {
                        prof.local_dir = parse_vec3(val, prof.local_dir);
                    } else if key.eq_ignore_ascii_case("ColorTempK") {
                        if let Ok(x) = val.parse::<f32>() {
                            prof.color_temp_k = x;
                        }
                    } else if key.eq_ignore_ascii_case("Intensity") {
                        if let Ok(x) = val.parse::<f32>() {
                            prof.intensity = x;
                        }
                    } else if key.eq_ignore_ascii_case("Radius") {
                        if let Ok(x) = val.parse::<f32>() {
                            prof.radius = x;
                        }
                    } else if key.eq_ignore_ascii_case("ConeAngle") {
                        if let Ok(x) = val.parse::<f32>() {
                            prof.cone_angle_deg = x;
                        }
                    } else if key.eq_ignore_ascii_case("ConeSoftness") {
                        if let Ok(x) = val.parse::<f32>() {
                            prof.cone_softness = x;
                        }
                    } else if key.eq_ignore_ascii_case("BulbGlowEnabled") {
                        prof.bulb_glow_enabled = parse_bool(val, prof.bulb_glow_enabled);
                    } else if key.eq_ignore_ascii_case("BulbGlowIntensity") {
                        if let Ok(x) = val.parse::<f32>() {
                            prof.bulb_glow_intensity = x;
                        }
                    } else if key.eq_ignore_ascii_case("BulbGlowRadius") {
                        if let Ok(x) = val.parse::<f32>() {
                            prof.bulb_glow_radius = x;
                        }
                    } else if key.eq_ignore_ascii_case("BulbGlowOffset") {
                        if let Ok(x) = val.parse::<f32>() {
                            prof.bulb_glow_offset = x;
                        }
                    }
                }
            }
        }
    }

    profiles_by_idx.sort_by_key(|(idx, _)| *idx);
    cfg.profiles = profiles_by_idx
        .into_iter()
        .map(|(_, p)| p)
        .filter(|p| p.is_valid_signature())
        .collect();
    cfg.sanitized()
}

/// Formats `[StreetLamps]` and `[StreetLamp.0..N]` key-value sections for `ini_codec::update_ini_text`.
pub fn format_street_lamps_ini_sections(
    cfg: &StreetLampsConfig,
) -> (Vec<(&'static str, String)>, Vec<(String, Vec<(&'static str, String)>)>) {
    let clean = cfg.clone().sanitized();
    let b01 = |v: bool| if v { "1" } else { "0" }.to_owned();
    let f2 = |v: f32| format!("{v:.2}");
    let v3 = |v: [f32; 3]| format!("{:.2}, {:.2}, {:.2}", v[0], v[1], v[2]);

    let global = vec![
        ("Enabled", b01(clean.enabled)),
        ("ForceOn", b01(clean.force_on)),
        ("OverrideNightFactor", f2(clean.override_night_factor)),
        ("StreetLampsMaxCount", clean.max_count.to_string()),
        ("StreetLampsMaxDistance", f2(clean.max_distance)),
        ("IntensityScale", f2(clean.intensity_scale)),
        ("DuskStart", f2(clean.dusk_start)),
        ("NightFull", f2(clean.night_full)),
        ("VolumetricScale", f2(clean.volumetric_scale)),
        ("RearKeepDistance", f2(clean.rear_keep_distance)),
        ("FadeFraction", f2(clean.fade_fraction)),
    ];

    let mut profile_secs = Vec::with_capacity(clean.profiles.len());
    for (idx, p) in clean.profiles.iter().enumerate() {
        let tex_str = if p.tex_hash == 0 {
            String::from("0")
        } else {
            format!("{:016X}", p.tex_hash)
        };
        let kvs = vec![
            ("Name", p.name.clone()),
            ("NumVertices", p.num_vertices.to_string()),
            ("PrimitiveCount", p.prim_count.to_string()),
            ("TexHash", tex_str),
            ("DualLamp", b01(p.dual_lamp)),
            ("Offset1", v3(p.offset1)),
            ("Offset2", v3(p.offset2)),
            ("LocalDir", v3(p.local_dir)),
            ("ColorTempK", format!("{:.0}", p.color_temp_k)),
            ("Intensity", f2(p.intensity)),
            ("Radius", f2(p.radius)),
            ("ConeAngle", format!("{:.1}", p.cone_angle_deg)),
            ("ConeSoftness", f2(p.cone_softness)),
            ("BulbGlowEnabled", b01(p.bulb_glow_enabled)),
            ("BulbGlowIntensity", f2(p.bulb_glow_intensity)),
            ("BulbGlowRadius", f2(p.bulb_glow_radius)),
            ("BulbGlowOffset", f2(p.bulb_glow_offset)),
        ];
        profile_secs.push((format!("StreetLamp.{idx}"), kvs));
    }

    (global, profile_secs)
}

// ============================================================================
// Pure Math: Row-Major D3D9 Transforms, Orthonormal Basis, Kelvin RGB, Day/Night
// ============================================================================

#[inline]
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = edge1 - edge0;
    if !span.is_finite() || span.abs() < 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn dot3(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn cross3(a: &[f32; 3], b: &[f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn vec3_len(v: &[f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

#[inline]
fn vec3_normalize(v: &[f32; 3]) -> Option<[f32; 3]> {
    let len = vec3_len(v);
    if !len.is_finite() || len < 1e-6 {
        return None;
    }
    Some([v[0] / len, v[1] / len, v[2] / len])
}

#[inline]
fn dist_sq3(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

/// Transforms a local-space 3D point by Prototype's row-major left-handed D3D9 `World` matrix:
/// `P_world = [x, y, z, 1] * M_world` (translation in row 3: `m[3][0..3]`).
#[inline]
pub fn transform_world_point(m: &[[f32; 4]; 4], local: [f32; 3]) -> [f32; 3] {
    [
        local[0] * m[0][0] + local[1] * m[1][0] + local[2] * m[2][0] + m[3][0],
        local[0] * m[0][1] + local[1] * m[1][1] + local[2] * m[2][1] + m[3][1],
        local[0] * m[0][2] + local[1] * m[1][2] + local[2] * m[2][2] + m[3][2],
    ]
}

/// Extracts a scale-free orthonormal 3×3 row basis from a row-major D3D9 `World` matrix.
/// Preserves reflection handedness if the matrix has negative determinant.
pub fn orthonormalize_basis_rows(m: &[[f32; 4]; 4]) -> [[f32; 3]; 3] {
    let raw_x = [m[0][0], m[0][1], m[0][2]];
    let raw_y = [m[1][0], m[1][1], m[1][2]];
    let raw_z = [m[2][0], m[2][1], m[2][2]];

    let Some(r0) = vec3_normalize(&raw_x) else {
        return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    };
    let proj_y0 = dot3(&raw_y, &r0);
    let ortho_y = [
        raw_y[0] - proj_y0 * r0[0],
        raw_y[1] - proj_y0 * r0[1],
        raw_y[2] - proj_y0 * r0[2],
    ];
    let Some(r1) = vec3_normalize(&ortho_y) else {
        return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    };
    let cross_xy = cross3(&r0, &r1);
    let sign = if dot3(&cross_xy, &raw_z) < 0.0 { -1.0 } else { 1.0 };
    let r2 = [
        cross_xy[0] * sign,
        cross_xy[1] * sign,
        cross_xy[2] * sign,
    ];
    [r0, r1, r2]
}

/// Transforms a local-space direction vector into a unit world-space direction using the
/// scale-free orthonormalized rotation of `M_world`.
pub fn transform_world_direction(m: &[[f32; 4]; 4], local_dir: [f32; 3]) -> [f32; 3] {
    let basis = orthonormalize_basis_rows(m);
    let v = [
        local_dir[0] * basis[0][0] + local_dir[1] * basis[1][0] + local_dir[2] * basis[2][0],
        local_dir[0] * basis[0][1] + local_dir[1] * basis[1][1] + local_dir[2] * basis[2][1],
        local_dir[0] * basis[0][2] + local_dir[1] * basis[1][2] + local_dir[2] * basis[2][2],
    ];
    vec3_normalize(&v).unwrap_or([0.0, -1.0, 0.0])
}

/// Converts correlated color temperature in Kelvin (`1500..12000K`) into normalized linear-friendly
/// RGB `[0..1]` using Tanner Helland's blackbody curve (max channel normalized to 1.0).
pub fn kelvin_to_rgb(temp_k: f32) -> [f32; 3] {
    let t = (temp_k.clamp(1500.0, 12000.0)) / 100.0;
    let r = if t <= 66.0 {
        255.0
    } else {
        (329.698_73 * (t - 60.0).powf(-0.133_204_76)).clamp(0.0, 255.0)
    };
    let g = if t <= 66.0 {
        (99.470_8 * t.ln() - 161.119_57).clamp(0.0, 255.0)
    } else {
        (288.122_16 * (t - 60.0).powf(-0.075_514_85)).clamp(0.0, 255.0)
    };
    let b = if t >= 66.0 {
        255.0
    } else if t <= 19.0 {
        0.0
    } else {
        (138.517_73 * (t - 10.0).ln() - 305.044_8).clamp(0.0, 255.0)
    };
    // Convert sRGB-like curve gently toward linear light color while preserving vibrant sodium hue.
    let lr = (r / 255.0).powf(2.0);
    let lg = (g / 255.0).powf(2.0);
    let lb = (b / 255.0).powf(2.0);
    let peak = lr.max(lg).max(lb).max(1e-4);
    [lr / peak, lg / peak, lb / peak]
}

/// Computes the global daylight irradiance proxy from Prototype's skydome shader constants
/// (`ps c12` elevation in degrees and raw unscaled `ps c3` RGB color).
/// Completely global for the whole Manhattan level and 100% immune to local skyscraper shadows.
pub fn compute_solar_signal(elevation_deg: f32, raw_sun_rgb: [f32; 3]) -> f32 {
    if !elevation_deg.is_finite()
        || !raw_sun_rgb[0].is_finite()
        || !raw_sun_rgb[1].is_finite()
        || !raw_sun_rgb[2].is_finite()
    {
        return 0.0;
    }
    let luma = (0.2126 * raw_sun_rgb[0].max(0.0)
        + 0.7152 * raw_sun_rgb[1].max(0.0)
        + 0.0722 * raw_sun_rgb[2].max(0.0))
    .clamp(0.0, 8.0);
    let sin_elev = elevation_deg.clamp(0.0, 90.0).to_radians().sin();
    luma * sin_elev
}

#[derive(Clone, Copy, Debug)]
pub struct DayNightCycle {
    ema_night: f32,
    initialized: bool,
    pub has_sky_signal: bool,
    pub last_elevation_deg: f32,
    pub last_raw_luma: f32,
    pub last_solar_signal: f32,
    pub last_effective_night: f32,
}

impl Default for DayNightCycle {
    fn default() -> Self {
        Self::new()
    }
}

impl DayNightCycle {
    pub const fn new() -> Self {
        Self {
            ema_night: 0.0,
            initialized: false,
            has_sky_signal: false,
            last_elevation_deg: 0.0,
            last_raw_luma: 0.0,
            last_solar_signal: 0.0,
            last_effective_night: 0.0,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Advances the Day/Dusk/Night state machine by one frame.
    /// - `sky`: `Some((elevation_deg, raw_ps_c3_rgb))` from Prototype's skydome shader; `None` holds
    ///   last EMA state cleanly during brief interior/cutscene frames.
    /// - Returns the effective `night_factor` in `[0.0, 1.0]` (applying `force_on` / manual override).
    pub fn step(&mut self, sky: Option<(f32, [f32; 3])>, cfg: &StreetLampsConfig) -> f32 {
        if let Some((elev, raw_rgb)) = sky {
            let luma = (0.2126 * raw_rgb[0].max(0.0)
                + 0.7152 * raw_rgb[1].max(0.0)
                + 0.0722 * raw_rgb[2].max(0.0))
            .clamp(0.0, 8.0);
            let signal = compute_solar_signal(elev, raw_rgb);
            self.has_sky_signal = true;
            self.last_elevation_deg = elev;
            self.last_raw_luma = luma;
            self.last_solar_signal = signal;

            // Smooth cubic Hermite ramp: 0.0 at dusk_start (day), 1.0 at night_full (night).
            let target = 1.0 - smoothstep(cfg.night_full, cfg.dusk_start, signal);
            if !self.initialized {
                self.ema_night = target;
                self.initialized = true;
            } else {
                const EMA_ALPHA: f32 = 0.04;
                self.ema_night += EMA_ALPHA * (target - self.ema_night);
                if target <= 0.0001 && self.ema_night < 0.001 {
                    self.ema_night = 0.0;
                } else if target >= 0.9999 && self.ema_night > 0.999 {
                    self.ema_night = 1.0;
                }
            }
        }

        let effective = if cfg.force_on {
            1.0
        } else if cfg.override_night_factor >= 0.0 {
            cfg.override_night_factor.clamp(0.0, 1.0)
        } else if self.has_sky_signal {
            self.ema_night.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let snapped = if effective <= 0.001 { 0.0 } else { effective };
        self.last_effective_night = snapped;
        snapped
    }
}

// ============================================================================
// Pure Cross-Frame Pole Tracker, Deduplication, Budget & Handle Cache
// ============================================================================

#[derive(Clone, Copy, Debug)]
pub struct ObservedPoleDraw {
    pub profile_idx: usize,
    pub world: [[f32; 4]; 4],
    pub origin: [f32; 3],
}

/// Inserts a draw into `out` if no draw for the same `profile_idx` already exists within
/// `DEDUP_RADIUS_METERS` (0.25 m) — filters multi-pass / Z-pass / shadow duplicates.
pub fn push_dedup_pole_draw(out: &mut Vec<ObservedPoleDraw>, draw: ObservedPoleDraw) -> bool {
    let r2 = DEDUP_RADIUS_METERS * DEDUP_RADIUS_METERS;
    for existing in out.iter() {
        if existing.profile_idx == draw.profile_idx && dist_sq3(&existing.origin, &draw.origin) < r2
        {
            return false;
        }
    }
    out.push(draw);
    true
}

#[derive(Clone, Copy, Debug)]
pub struct TrackedPole {
    pub pole_id: u64,
    pub profile_idx: usize,
    pub origin: [f32; 3],
    pub world: [[f32; 4]; 4],
    pub last_seen_frame: u64,
}

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

pub fn quantized_pole_hash(profile_idx: usize, origin: [f32; 3], salt: u64) -> u64 {
    let inv_q = 1.0 / POLE_GRID_QUANTIZE_METERS;
    let qx = (origin[0] * inv_q).floor() as i64 as u64;
    let qy = (origin[1] * inv_q).floor() as i64 as u64;
    let qz = (origin[2] * inv_q).floor() as i64 as u64;
    let mixed = splitmix64(qx)
        ^ splitmix64(qy.wrapping_mul(0x517C_C1B7_2722_0A95))
        ^ splitmix64(qz.wrapping_mul(0xD6E8_FEB8_6659_FD93))
        ^ splitmix64(((profile_idx as u64) << 16) ^ salt.wrapping_mul(0x2545_F491_4F6C_DD1D));
    let id = mixed & 0x0000_FFFF_FFFF_FFFF;
    if id == 0 { 1 } else { id }
}

/// Maintains deterministic cross-frame pole IDs so neither camera movement nor knocked-down
/// flying poles shuffle Remix API light hashes (eliminating ReSTIR temporal flickering).
#[derive(Clone, Debug, Default)]
pub struct PoleTracker {
    frame: u64,
    poles: Vec<TrackedPole>,
    grace_frames: u64,
}

impl PoleTracker {
    pub fn new(grace_frames: u64) -> Self {
        Self {
            frame: 0,
            poles: Vec::with_capacity(128),
            grace_frames,
        }
    }

    pub fn clear(&mut self) {
        self.poles.clear();
        self.frame = 0;
    }

    /// Updates tracked poles with this frame's deduplicated draws and returns indices into
    /// `self.poles` that were seen on the current frame.
    pub fn update<'a>(&'a mut self, draws: &[ObservedPoleDraw]) -> Vec<TrackedPole> {
        self.frame = self.frame.wrapping_add(1);
        let cur_frame = self.frame;
        let max_match_sq = POLE_MATCH_RADIUS_METERS * POLE_MATCH_RADIUS_METERS;

        let mut matched_prev = vec![false; self.poles.len()];
        let mut active_now = Vec::with_capacity(draws.len());

        // Pass 1: greedy nearest-neighbor match against live poles of the same profile (handles
        // knocked-down, tilting, and flying poles seamlessly).
        for draw in draws {
            let mut best_idx: Option<usize> = None;
            let mut best_d2 = max_match_sq;
            for (idx, prev) in self.poles.iter().enumerate() {
                if matched_prev[idx] || prev.profile_idx != draw.profile_idx {
                    continue;
                }
                let d2 = dist_sq3(&prev.origin, &draw.origin);
                if d2 <= best_d2 {
                    best_d2 = d2;
                    best_idx = Some(idx);
                }
            }

            if let Some(idx) = best_idx {
                matched_prev[idx] = true;
                let entry = &mut self.poles[idx];
                entry.origin = draw.origin;
                entry.world = draw.world;
                entry.last_seen_frame = cur_frame;
                active_now.push(*entry);
            } else {
                // Deterministic spatial hash with collision avoidance against active IDs.
                let mut salt = 0u64;
                let pole_id = loop {
                    let cand = quantized_pole_hash(draw.profile_idx, draw.origin, salt);
                    if !self.poles.iter().any(|p| p.pole_id == cand) {
                        break cand;
                    }
                    salt = salt.wrapping_add(1);
                };
                let entry = TrackedPole {
                    pole_id,
                    profile_idx: draw.profile_idx,
                    origin: draw.origin,
                    world: draw.world,
                    last_seen_frame: cur_frame,
                };
                self.poles.push(entry);
                matched_prev.push(true);
                active_now.push(entry);
            }
        }

        // Expire poles absent longer than grace window.
        let grace = self.grace_frames;
        self.poles
            .retain(|p| cur_frame.saturating_sub(p.last_seen_frame) <= grace);

        active_now
    }

    pub fn tracked_count(&self) -> usize {
        self.poles.len()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EmitterKey {
    pub namespace: u8,
    pub stable_id: u64,
}

impl EmitterKey {
    pub fn for_pole(pole_id: u64, emitter_slot: u8, namespace: u8) -> Self {
        let mixed = splitmix64(pole_id ^ ((emitter_slot as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)))
            & 0x0000_FFFF_FFFF_FFFF;
        Self {
            namespace,
            stable_id: if mixed == 0 { 1 } else { mixed },
        }
    }

    pub fn for_picker(instance_id: u64) -> Self {
        let id = splitmix64(instance_id) & 0x0000_FFFF_FFFF_FFFF;
        Self {
            namespace: STREET_LAMP_NS_PICKER,
            stable_id: if id == 0 { 1 } else { id },
        }
    }

    /// Generates a 64-bit Remix API hash guaranteed disjoint from `api_lights` (`0x50` prefix)
    /// with an 8-bit generation bump so same-frame `Destroy+Create` never drops on 32-bit bridge.
    #[inline]
    pub fn to_api_hash(self, generation: u32) -> u64 {
        let ns = (self.namespace as u64) << 56;
        let gen_bits = ((generation & 0xFF) as u64) << 48;
        let lo = self.stable_id & 0x0000_FFFF_FFFF_FFFF;
        ns | gen_bits | lo
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StreetLightEmitter {
    pub key: EmitterKey,
    pub position: [f32; 3],
    pub radius: f32,
    pub radiance: [f32; 3],
    pub is_shaped: bool,
    pub direction: [f32; 3],
    /// Half-angle in degrees (`5..88`) matching Remix API `shaping_cone_angle_degrees`.
    pub cone_half_angle_deg: f32,
    pub cone_softness: f32,
    pub focus_exponent: f32,
    pub volumetric_scale: f32,
    pub is_dynamic: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StreetBudgetStats {
    pub poles_active: u32,
    pub main_emitters: u32,
    pub bulb_emitters: u32,
}

/// Converts tracked poles into budgeted Remix API emitters using Forward Bias priority,
/// rear-reflection preservation (`rear_keep_distance`), and smooth distance fade over the
/// last `fade_fraction` (20–25%) of `max_distance`.
pub fn build_budgeted_street_emitters(
    poles: &[TrackedPole],
    cfg: &StreetLampsConfig,
    cam_eye: [f32; 3],
    cam_fwd: [f32; 3],
    effective_night: f32,
) -> (Vec<StreetLightEmitter>, StreetBudgetStats) {
    let mut stats = StreetBudgetStats {
        poles_active: poles.len() as u32,
        ..Default::default()
    };
    if !cfg.enabled || effective_night <= 0.001 || cfg.max_count == 0 || poles.is_empty() {
        return (Vec::new(), stats);
    }

    let fwd = vec3_normalize(&cam_fwd).unwrap_or([0.0, 0.0, 1.0]);
    let max_dist = cfg.max_distance.max(5.0);
    let fade_start = max_dist * (1.0 - cfg.fade_fraction.clamp(0.05, 0.50));
    let rear_keep = cfg.rear_keep_distance.max(0.0);
    let rear_hard_cut = rear_keep.max(max_dist * 0.35);

    struct RankedHead<'a> {
        score: f32,
        tie_id: u64,
        pole_id: u64,
        slot: u8,
        profile: &'a StreetLampProfile,
        pos: [f32; 3],
        dir: [f32; 3],
        dist: f32,
        fade: f32,
    }

    let mut ranked: Vec<RankedHead<'_>> = Vec::with_capacity(poles.len() * 2);

    for pole in poles {
        let Some(profile) = cfg.profiles.get(pole.profile_idx) else {
            continue;
        };
        let dir_world = transform_world_direction(&pole.world, profile.local_dir);
        let slots: &[(u8, [f32; 3])] = if profile.dual_lamp {
            &[(0, profile.offset1), (1, profile.offset2)]
        } else {
            &[(0, profile.offset1)]
        };

        for &(slot, offset) in slots {
            let pos = transform_world_point(&pole.world, offset);
            let to_lamp = [
                pos[0] - cam_eye[0],
                pos[1] - cam_eye[1],
                pos[2] - cam_eye[2],
            ];
            let dist_sq = dot3(&to_lamp, &to_lamp);
            if !dist_sq.is_finite() {
                continue;
            }
            let dist = dist_sq.sqrt();
            if dist >= max_dist {
                continue;
            }

            let cos_angle = if dist > 1e-3 {
                dot3(&to_lamp, &fwd) / dist
            } else {
                1.0
            };
            let is_behind = dist > 2.0 && cos_angle < -0.10;
            if is_behind && dist > rear_hard_cut {
                continue;
            }

            // Smooth distance fade over the final 20-25% of max_distance (no pop-in).
            let mut fade = 1.0 - smoothstep(fade_start, max_dist, dist);
            if is_behind && dist > rear_keep && rear_hard_cut > rear_keep + 0.5 {
                let rear_fade = 1.0 - smoothstep(rear_keep, rear_hard_cut, dist);
                fade = fade.min(rear_fade);
            }
            if fade <= 0.002 {
                continue;
            }

            // Forward Bias priority: lamps ahead get highest weight, while lamps within
            // `rear_keep_distance` (~25m) behind the camera keep strong priority for reflections.
            let forward_weight = if dist <= rear_keep {
                1.0 + 0.35 * cos_angle.max(0.0)
            } else if !is_behind {
                0.45 + 0.85 * ((cos_angle + 0.10) / 1.10).clamp(0.0, 1.0)
            } else {
                0.08
            };
            let score = forward_weight / (dist_sq + 16.0);
            let tie_id = (pole.pole_id << 1) | (slot as u64);

            ranked.push(RankedHead {
                score,
                tie_id,
                pole_id: pole.pole_id,
                slot,
                profile,
                pos,
                dir: dir_world,
                dist,
                fade,
            });
        }
    }

    ranked.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.tie_id.cmp(&b.tie_id))
    });
    ranked.truncate(cfg.max_count as usize);

    let mut out = Vec::with_capacity(ranked.len() * 2);
    let bulb_max_dist = (max_dist * 0.72).max(35.0);

    for head in &ranked {
        let rgb = kelvin_to_rgb(head.profile.color_temp_k);
        let main_power =
            (head.profile.intensity * cfg.intensity_scale * effective_night * head.fade)
                .clamp(0.0, 25_000.0);
        if main_power <= 0.05 {
            continue;
        }
        let main_rad = [rgb[0] * main_power, rgb[1] * main_power, rgb[2] * main_power];
        let half_angle = (head.profile.cone_angle_deg * 0.5).clamp(5.0, 88.0);

        out.push(StreetLightEmitter {
            key: EmitterKey::for_pole(head.pole_id, head.slot, STREET_LAMP_NS_MAIN),
            position: head.pos,
            radius: head.profile.radius,
            radiance: main_rad,
            is_shaped: true,
            direction: head.dir,
            cone_half_angle_deg: half_angle,
            cone_softness: head.profile.cone_softness,
            focus_exponent: 1.0,
            volumetric_scale: cfg.volumetric_scale,
            is_dynamic: false,
        });
        stats.main_emitters += 1;

        // Visible glowing bulb micro-emitter inside glass (100% OFF during day!).
        if head.profile.bulb_glow_enabled
            && head.profile.bulb_glow_intensity > 0.01
            && head.dist < bulb_max_dist
        {
            let bulb_fade =
                head.fade * (1.0 - smoothstep(bulb_max_dist * 0.75, bulb_max_dist, head.dist));
            let bulb_power = (head.profile.bulb_glow_intensity
                * cfg.intensity_scale
                * effective_night
                * bulb_fade)
                .clamp(0.0, 6_000.0);
            if bulb_power > 0.05 {
                let off = head.profile.bulb_glow_offset;
                let bulb_pos = [
                    head.pos[0] - head.dir[0] * off,
                    head.pos[1] - head.dir[1] * off,
                    head.pos[2] - head.dir[2] * off,
                ];
                out.push(StreetLightEmitter {
                    key: EmitterKey::for_pole(head.pole_id, head.slot, STREET_LAMP_NS_BULB),
                    position: bulb_pos,
                    radius: head.profile.bulb_glow_radius,
                    radiance: [rgb[0] * bulb_power, rgb[1] * bulb_power, rgb[2] * bulb_power],
                    is_shaped: false,
                    direction: [0.0, -1.0, 0.0],
                    cone_half_angle_deg: 180.0,
                    cone_softness: 0.0,
                    focus_exponent: 1.0,
                    volumetric_scale: cfg.volumetric_scale * 0.25,
                    is_dynamic: false,
                });
                stats.bulb_emitters += 1;
            }
        }
    }

    (out, stats)
}

pub fn street_emitter_dirty(prev: &StreetLightEmitter, next: &StreetLightEmitter) -> bool {
    if prev.is_shaped != next.is_shaped {
        return true;
    }
    if dist_sq3(&prev.position, &next.position) > 0.02 * 0.02 {
        return true;
    }
    if (prev.radius - next.radius).abs() > 0.005 {
        return true;
    }
    if prev.is_shaped {
        if dot3(&prev.direction, &next.direction) < 0.999 {
            return true;
        }
        if (prev.cone_half_angle_deg - next.cone_half_angle_deg).abs() > 0.5
            || (prev.cone_softness - next.cone_softness).abs() > 0.02
        {
            return true;
        }
    }
    if (prev.volumetric_scale - next.volumetric_scale).abs() > 0.05 {
        return true;
    }
    for i in 0..3 {
        let diff = (prev.radiance[i] - next.radiance[i]).abs();
        let base = prev.radiance[i].abs().max(next.radiance[i].abs());
        if diff > 0.5 && diff > base * 0.03 {
            return true;
        }
    }
    false
}

#[derive(Clone, Copy, Debug)]
struct CachedStreetHandle<H> {
    handle: H,
    generation: u32,
    api_hash: u64,
    params: StreetLightEmitter,
    last_seen_frame: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StreetCacheStats {
    pub active_drawn: u32,
    pub cache_hits: u32,
    pub created: u32,
    pub recreated: u32,
    pub destroyed: u32,
    pub total_cached: u32,
}

/// Persistent Remix API handle cache with generation-bumped hashes on parameter mutation
/// (preventing Remix Plus v2 32-bit bridge same-frame Destroy+Create drops while keeping
/// static poles at 0 Create/Destroy IPC calls and zero ReSTIR history resets).
#[derive(Debug)]
pub struct StreetLampHandleCache<H: Copy> {
    frame: u64,
    expire_grace_frames: u64,
    entries: HashMap<EmitterKey, CachedStreetHandle<H>>,
}

impl<H: Copy> StreetLampHandleCache<H> {
    pub fn new(expire_grace_frames: u64) -> Self {
        Self {
            frame: 0,
            expire_grace_frames,
            entries: HashMap::with_capacity(128),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entry_api_hash(&self, key: EmitterKey) -> Option<u64> {
        self.entries.get(&key).map(|e| e.api_hash)
    }

    pub fn sync<FC, FD, FI>(
        &mut self,
        desired: &[StreetLightEmitter],
        mut create_fn: FC,
        mut destroy_fn: FD,
        mut draw_fn: FI,
    ) -> StreetCacheStats
    where
        FC: FnMut(u64, &StreetLightEmitter) -> Option<H>,
        FD: FnMut(H),
        FI: FnMut(H),
    {
        self.frame = self.frame.wrapping_add(1);
        let cur_frame = self.frame;
        let mut stats = StreetCacheStats::default();

        for emitter in desired {
            if let Some(entry) = self.entries.get_mut(&emitter.key) {
                entry.last_seen_frame = cur_frame;
                if !street_emitter_dirty(&entry.params, emitter) {
                    draw_fn(entry.handle);
                    stats.cache_hits += 1;
                    stats.active_drawn += 1;
                } else {
                    let old_handle = entry.handle;
                    let next_gen = entry.generation.wrapping_add(1);
                    let mut updated = *emitter;
                    updated.is_dynamic = true;
                    let next_hash = emitter.key.to_api_hash(next_gen);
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
                        self.entries.remove(&emitter.key);
                    }
                }
            } else {
                let api_hash = emitter.key.to_api_hash(0);
                if let Some(handle) = create_fn(api_hash, emitter) {
                    draw_fn(handle);
                    self.entries.insert(
                        emitter.key,
                        CachedStreetHandle {
                            handle,
                            generation: 0,
                            api_hash,
                            params: *emitter,
                            last_seen_frame: cur_frame,
                        },
                    );
                    stats.created += 1;
                    stats.active_drawn += 1;
                }
            }
        }

        let grace = self.expire_grace_frames;
        let mut stale = Vec::<EmitterKey>::new();
        for (&k, entry) in &self.entries {
            if cur_frame.saturating_sub(entry.last_seen_frame) > grace {
                stale.push(k);
            }
        }
        for k in stale {
            if let Some(entry) = self.entries.remove(&k) {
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
}

// ============================================================================
// Visual Pole Picker Types & Ray-Proximity Ranking
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MeshSignature {
    pub num_vertices: u32,
    pub prim_count: u32,
    pub tex_hash: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct PickerCandidate {
    pub sig: MeshSignature,
    pub min_distance: f32,
    pub min_ray_dist: f32,
    pub instance_count: u32,
}

#[derive(Clone, Debug)]
struct PickerBucket {
    sig: MeshSignature,
    min_distance: f32,
    min_ray_dist: f32,
    score: f32,
    instance_count: u32,
    worlds: Vec<[[f32; 4]; 4]>,
}

/// Computes minimum perpendicular distance from the camera look ray to 3 points along the prop's
/// local `+Y` axis (`0 m`, `2.5 m`, `5.0 m`) so aiming at a pole's base, shaft, OR lamp head
/// reliably ranks the street lamp right at the top of the Picker list.
fn prop_ray_distance(
    world: &[[f32; 4]; 4],
    cam_eye: [f32; 3],
    cam_fwd: [f32; 3],
) -> Option<(f32, f32)> {
    let mut best_ray = f32::MAX;
    let mut best_dist = f32::MAX;
    let mut any_in_front = false;
    for &h in &[0.0f32, 2.5, 5.0] {
        let p = transform_world_point(world, [0.0, h, 0.0]);
        let v = [p[0] - cam_eye[0], p[1] - cam_eye[1], p[2] - cam_eye[2]];
        let along = dot3(&v, &cam_fwd);
        let d = vec3_len(&v);
        if d < best_dist {
            best_dist = d;
        }
        if along > 0.2 {
            any_in_front = true;
            let perp_sq = (dot3(&v, &v) - along * along).max(0.0);
            let perp = perp_sq.sqrt();
            if perp < best_ray {
                best_ray = perp;
            }
        }
    }
    if best_dist > 65.0 {
        return None;
    }
    let ray_dist = if any_in_front { best_ray } else { best_dist + 15.0 };
    Some((best_dist, ray_dist))
}

// ============================================================================
// Live Telemetry Snapshot (Consumed by ImGui Tab)
// ============================================================================

#[derive(Clone, Copy, Debug, Default)]
pub struct StreetLampsTelemetry {
    pub has_sky_signal: bool,
    pub sun_elevation_deg: f32,
    pub raw_sun_luma: f32,
    pub solar_signal: f32,
    pub night_factor: f32,
    pub poles_detected: u32,
    pub main_emitters: u32,
    pub bulb_emitters: u32,
    pub active_api_lights: u32,
    pub cached_api_handles: u32,
    pub picker_marker_count: u32,
}

// ============================================================================
// Runtime State, Zero-Alloc Hot Filter & Cached Texture Hashing
// ============================================================================

#[derive(Clone, Copy, Default)]
struct ProfileMatchKey {
    num_vertices: u32,
    prim_count: u32,
    tex_hash: u64,
}

#[derive(Clone, Copy)]
struct HotProfileFilter {
    count: usize,
    keys: [ProfileMatchKey; MAX_STREET_LAMP_PROFILES],
}

impl HotProfileFilter {
    const fn empty() -> Self {
        Self {
            count: 0,
            keys: [ProfileMatchKey {
                num_vertices: 0,
                prim_count: 0,
                tex_hash: 0,
            }; MAX_STREET_LAMP_PROFILES],
        }
    }
}

static HOT_ENABLED_OR_PICKER: AtomicBool = AtomicBool::new(false);
static PICKER_ACTIVE: AtomicBool = AtomicBool::new(false);
static PICKER_TEST_Y_BITS: AtomicU32 = AtomicU32::new(0x40B0_0000); // 5.5f32
static PICKER_MATCH_TEX: AtomicBool = AtomicBool::new(true);

static HOT_FILTER: SrwLock<HotProfileFilter> = SrwLock::new(HotProfileFilter::empty());
static CONFIG: SrwLock<Option<StreetLampsConfig>> = SrwLock::new(None);
static TELEMETRY: SrwLock<StreetLampsTelemetry> = SrwLock::new(StreetLampsTelemetry {
    has_sky_signal: false,
    sun_elevation_deg: 0.0,
    raw_sun_luma: 0.0,
    solar_signal: 0.0,
    night_factor: 0.0,
    poles_detected: 0,
    main_emitters: 0,
    bulb_emitters: 0,
    active_api_lights: 0,
    cached_api_handles: 0,
    picker_marker_count: 0,
});

struct RuntimeState {
    frame_draws: Vec<ObservedPoleDraw>,
    picker_frame_buckets: Vec<PickerBucket>,
    picker_display: Vec<PickerCandidate>,
    picker_selected: Option<MeshSignature>,
    picker_selected_worlds: Vec<[[f32; 4]; 4]>,
    picker_refresh_countdown: u32,
    picker_force_refresh: bool,
    tex_hash_cache: HashMap<usize, u64>,
    day_night: DayNightCycle,
    tracker: PoleTracker,
    handle_cache: StreetLampHandleCache<RemixApiLightHandle>,
    diag_in_world_frames: u32,
    diag_logged_initial: bool,
    diag_tex_mismatch_logged: u32,
    diag_api_unavailable_logged: bool,
    diag_create_failures: u32,
    diag_draw_failures: u32,
}

unsafe impl Send for RuntimeState {}

impl RuntimeState {
    fn new() -> Self {
        Self {
            frame_draws: Vec::with_capacity(256),
            picker_frame_buckets: Vec::with_capacity(128),
            picker_display: Vec::with_capacity(MAX_PICKER_CANDIDATES),
            picker_selected: None,
            picker_selected_worlds: Vec::with_capacity(MAX_PICKER_MARKER_INSTANCES),
            picker_refresh_countdown: 0,
            picker_force_refresh: true,
            tex_hash_cache: HashMap::with_capacity(512),
            day_night: DayNightCycle::new(),
            tracker: PoleTracker::new(POLE_TRACKER_GRACE_FRAMES),
            handle_cache: StreetLampHandleCache::new(HANDLE_EXPIRE_GRACE_FRAMES),
            diag_in_world_frames: 0,
            diag_logged_initial: false,
            diag_tex_mismatch_logged: 0,
            diag_api_unavailable_logged: false,
            diag_create_failures: 0,
            diag_draw_failures: 0,
        }
    }
}

static RUNTIME: SrwLock<Option<RuntimeState>> = SrwLock::new(None);

fn with_runtime<R>(f: impl FnOnce(&mut RuntimeState) -> R) -> R {
    let mut guard = RUNTIME.write();
    let st = guard.get_or_insert_with(RuntimeState::new);
    f(st)
}

fn sync_hot_filter(cfg: &StreetLampsConfig) {
    let mut filter = HotProfileFilter::empty();
    let n = cfg.profiles.len().min(MAX_STREET_LAMP_PROFILES);
    for (i, p) in cfg.profiles.iter().take(n).enumerate() {
        filter.keys[i] = ProfileMatchKey {
            num_vertices: p.num_vertices,
            prim_count: p.prim_count,
            tex_hash: p.tex_hash,
        };
    }
    filter.count = n;
    *HOT_FILTER.write() = filter;
    let active = (cfg.enabled && n > 0) || PICKER_ACTIVE.load(Ordering::Relaxed);
    HOT_ENABLED_OR_PICKER.store(active, Ordering::Release);
}

// ============================================================================
// Public Configuration & Picker API (Used by texture_bridge & imgui_menu)
// ============================================================================

pub fn street_lamps_config() -> StreetLampsConfig {
    let guard = CONFIG.read();
    guard.clone().unwrap_or_default()
}

pub fn set_street_lamps_config(cfg: StreetLampsConfig) {
    let clean = cfg.sanitized();
    sync_hot_filter(&clean);
    *CONFIG.write() = Some(clean);
}

pub fn configure_street_lamps_from_ini_path(ini_path: &str) {
    let text = std::fs::read_to_string(ini_path).unwrap_or_default();
    let cfg = parse_street_lamps_ini(&text);
    let count = cfg.profiles.len();
    let enabled = cfg.enabled;
    let max_cnt = cfg.max_count;
    let max_dist = cfg.max_distance;
    set_street_lamps_config(cfg);
    log_msg!(
        "[STREET-LAMPS] Config loaded enabled={} profiles={} maxCount={} maxDist={:.0}m\n",
        enabled as i32,
        count,
        max_cnt,
        max_dist
    );
}

pub fn street_lamps_telemetry() -> StreetLampsTelemetry {
    *TELEMETRY.read()
}

pub fn is_picker_active() -> bool {
    PICKER_ACTIVE.load(Ordering::Relaxed)
}

pub fn set_picker_active(active: bool) {
    PICKER_ACTIVE.store(active, Ordering::Release);
    if !active {
        with_runtime(|st| {
            st.picker_selected = None;
            st.picker_selected_worlds.clear();
            st.picker_frame_buckets.clear();
        });
    } else {
        with_runtime(|st| {
            st.picker_force_refresh = true;
            st.picker_refresh_countdown = 0;
        });
    }
    let cfg = street_lamps_config();
    sync_hot_filter(&cfg);
}

pub fn picker_test_y() -> f32 {
    f32::from_bits(PICKER_TEST_Y_BITS.load(Ordering::Relaxed))
}

pub fn set_picker_test_y(y: f32) {
    let clean = sanitize_f32(y, 5.5, -5.0, 25.0);
    PICKER_TEST_Y_BITS.store(clean.to_bits(), Ordering::Relaxed);
}

pub fn picker_match_tex_hash() -> bool {
    PICKER_MATCH_TEX.load(Ordering::Relaxed)
}

pub fn set_picker_match_tex_hash(v: bool) {
    PICKER_MATCH_TEX.store(v, Ordering::Relaxed);
}

pub fn request_picker_refresh() {
    with_runtime(|st| {
        st.picker_force_refresh = true;
        st.picker_refresh_countdown = 0;
    });
}

pub fn picker_snapshot() -> (Vec<PickerCandidate>, Option<MeshSignature>) {
    let guard = RUNTIME.read();
    match guard.as_ref() {
        Some(st) => (st.picker_display.clone(), st.picker_selected),
        None => (Vec::new(), None),
    }
}

pub fn set_picker_selected(sig: Option<MeshSignature>) {
    with_runtime(|st| {
        st.picker_selected = sig;
        if sig.is_none() {
            st.picker_selected_worlds.clear();
        }
    });
}

/// Creates a new `StreetLampProfile` from the currently selected Picker mesh (pre-filled with
/// `Offset1.y = picker_test_y()`), appends it to the live config, exits Picker mode cleanly,
/// and returns the new profile index so the ImGui editor opens it immediately.
pub fn add_selected_picker_as_profile() -> Option<usize> {
    let sig = with_runtime(|st| st.picker_selected)?;
    if sig.num_vertices == 0 || sig.prim_count == 0 {
        return None;
    }
    let use_tex = picker_match_tex_hash();
    let test_y = picker_test_y();
    let mut cfg = street_lamps_config();
    if cfg.profiles.len() >= MAX_STREET_LAMP_PROFILES {
        return None;
    }

    // If an identical signature already exists, select it instead of duplicating.
    let target_tex = if use_tex { sig.tex_hash } else { 0 };
    if let Some(existing_idx) = cfg.profiles.iter().position(|p| {
        p.num_vertices == sig.num_vertices
            && p.prim_count == sig.prim_count
            && p.tex_hash == target_tex
    }) {
        set_picker_active(false);
        return Some(existing_idx);
    }

    let idx = cfg.profiles.len();
    let mut prof = StreetLampProfile::default();
    prof.name = if idx == 0 {
        String::from("SinglePole")
    } else {
        format!("StreetLamp_{idx}")
    };
    prof.num_vertices = sig.num_vertices;
    prof.prim_count = sig.prim_count;
    prof.tex_hash = target_tex;
    prof.offset1 = [0.0, test_y, 0.85];
    prof.offset2 = [0.0, test_y, -0.85];

    cfg.profiles.push(prof);
    set_street_lamps_config(cfg);
    set_picker_active(false);
    log_msg!(
        "[STREET-LAMPS] Added profile #{} (vtx={} prim={} tex={:016X} y={:.2})\n",
        idx,
        sig.num_vertices,
        sig.prim_count,
        target_tex,
        test_y
    );
    Some(idx)
}

// ============================================================================
// Cached Deterministic Mip0 Texture Hash (O(1) After First Sight)
// ============================================================================

#[inline]
fn fnv1a_step(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(1_099_511_628_211);
    }
    h
}

#[inline]
fn mip0_row_info(desc: &D3DSURFACE_DESC) -> (u32, usize) {
    match desc.format {
        D3DFMT_DXT1 => {
            let bw = desc.width.div_ceil(4).max(1);
            let bh = desc.height.div_ceil(4).max(1);
            (bh, (bw as usize) * 8)
        }
        D3DFMT_DXT2 | D3DFMT_DXT3 | D3DFMT_DXT4 | D3DFMT_DXT5 => {
            let bw = desc.width.div_ceil(4).max(1);
            let bh = desc.height.div_ceil(4).max(1);
            (bh, (bw as usize) * 16)
        }
        _ => {
            // Uncompressed fallback: sample 2 bytes/px min safely capped by pitch.
            (desc.height.max(1), (desc.width as usize) * 2)
        }
    }
}

unsafe fn compute_texture_hash_uncached(tex: *mut IDirect3DBaseTexture9) -> u64 {
    if tex.is_null() || res_get_type(tex) != D3DRTYPE_TEXTURE {
        return 0;
    }
    let tex2d = tex as *mut IDirect3DTexture9;
    let mut desc = D3DSURFACE_DESC::default();
    if failed(tex_get_level_desc(tex2d, 0, &mut desc)) {
        return 0;
    }
    let mut h: u64 = 14_695_981_039_346_656_037;
    h = fnv1a_step(h, &desc.width.to_le_bytes());
    h = fnv1a_step(h, &desc.height.to_le_bytes());
    h = fnv1a_step(h, &desc.format.to_le_bytes());

    let lockable = desc.pool != D3DPOOL_DEFAULT
        && (desc.usage & (D3DUSAGE_RENDERTARGET | D3DUSAGE_DEPTHSTENCIL)) == 0;
    if lockable {
        let mut locked = D3DLOCKED_RECT::default();
        if succeeded(tex_lock_rect(
            tex2d,
            0,
            &mut locked,
            std::ptr::null(),
            D3DLOCK_READONLY,
        )) {
            if !locked.p_bits.is_null() && locked.pitch > 0 {
                let (rows, row_bytes) = mip0_row_info(&desc);
                let pitch = locked.pitch as usize;
                let safe_row = row_bytes.min(pitch);
                // Sample up to 64 rows / 8 KiB deterministically so hashing is sub-microsecond.
                let step_rows = (rows / 32).max(1);
                let mut hashed = 0usize;
                let mut r = 0u32;
                while r < rows && hashed < 8192 {
                    let row_ptr = (locked.p_bits as *const u8).add((r as usize) * pitch);
                    let take = safe_row.min(8192 - hashed);
                    let slice = std::slice::from_raw_parts(row_ptr, take);
                    h = fnv1a_step(h, slice);
                    hashed += take;
                    r += step_rows;
                }
            }
            let _ = tex_unlock_rect(tex2d, 0);
        }
    }

    if h == 0 { 1 } else { h }
}

unsafe fn cached_texture_hash(
    cache: &mut HashMap<usize, u64>,
    tex: *mut IDirect3DBaseTexture9,
) -> u64 {
    if tex.is_null() {
        return 0;
    }
    let ptr_key = tex as usize;
    if let Some(&h) = cache.get(&ptr_key) {
        return h;
    }
    let h = compute_texture_hash_uncached(tex);
    if cache.len() < 4096 {
        cache.insert(ptr_key, h);
    }
    h
}

// ============================================================================
// Hot Path: Draw-Call Observer (`hooked_draw_indexed_primitive`)
// ============================================================================

/// Fast per-draw observer invoked inside `hooked_draw_indexed_primitive` ONLY for placed
/// scene world draws (`camera.world_applied && !camera.non_scene_camera`).
/// - Single atomic bailout when disabled or no profiles & Picker off.
/// - Zero D3D9 calls and zero heap allocations for non-matching draw calls.
pub unsafe fn observe_world_draw(
    dev: *mut IDirect3DDevice9,
    world_matrix: &D3DMATRIX,
    num_vertices: u32,
    prim_count: u32,
    albedo_tex: *mut IDirect3DBaseTexture9,
) {
    if !HOT_ENABLED_OR_PICKER.load(Ordering::Relaxed) {
        return;
    }
    let picker_on = PICKER_ACTIVE.load(Ordering::Relaxed);

    // Quick geometry-only match against stack-copied tiny profile array.
    let mut geom_matches = [usize::MAX; 4];
    let mut geom_match_count = 0usize;
    let mut needs_tex_hash = false;
    {
        let filter = HOT_FILTER.read();
        for i in 0..filter.count {
            let k = filter.keys[i];
            if k.num_vertices == num_vertices && k.prim_count == prim_count {
                if geom_match_count < geom_matches.len() {
                    geom_matches[geom_match_count] = i;
                    geom_match_count += 1;
                }
                if k.tex_hash != 0 {
                    needs_tex_hash = true;
                }
            }
        }
    }

    if geom_match_count == 0 && !picker_on {
        return;
    }

    // Reject unplaced world-origin city chunks (translation == 0) — street lamps are placed props.
    let Some(origin) = world_pos_if_placed(&world_matrix.m) else {
        return;
    };

    // Fast Picker pre-filter before taking the runtime write lock.
    let picker_eligible =
        picker_on && (8..=16_000).contains(&num_vertices) && (8..=12_000).contains(&prim_count);
    if geom_match_count == 0 && !picker_eligible {
        return;
    }

    let cam_opt = if picker_eligible {
        current_main_camera_eye_forward()
    } else {
        None
    };

    // If `MaterialDrawScope` did not identify a donor texture (e.g. unmapped shader), fall back
    // lazily to Stage 0 ONLY when a profile needs `TexHash` or Picker is active.
    let mut fallback_tex: ComRef<IDirect3DBaseTexture9> = ComRef::null();
    let effective_tex = if !albedo_tex.is_null() {
        albedo_tex
    } else if (needs_tex_hash || picker_eligible)
        && !dev.is_null()
        && succeeded(dev_get_texture(dev, 0, fallback_tex.out_ptr()))
    {
        fallback_tex.as_ptr()
    } else {
        std::ptr::null_mut()
    };

    with_runtime(|st| {
        let tex_hash = if needs_tex_hash || picker_eligible {
            cached_texture_hash(&mut st.tex_hash_cache, effective_tex)
        } else {
            0
        };

        if geom_match_count > 0 {
            let filter = HOT_FILTER.read();
            for &prof_idx in &geom_matches[..geom_match_count] {
                if prof_idx < filter.count {
                    let expected_tex = filter.keys[prof_idx].tex_hash;
                    if expected_tex == 0 || expected_tex == tex_hash {
                        push_dedup_pole_draw(
                            &mut st.frame_draws,
                            ObservedPoleDraw {
                                profile_idx: prof_idx,
                                world: world_matrix.m,
                                origin,
                            },
                        );
                    } else if st.diag_tex_mismatch_logged < 6 {
                        st.diag_tex_mismatch_logged += 1;
                        log_msg!(
                            "[STREET-LAMPS] TexHash mismatch profile=#{} (vtx={} prim={}) expected={:016X} actual={:016X} texPtr={:p}\n",
                            prof_idx,
                            num_vertices,
                            prim_count,
                            expected_tex,
                            tex_hash,
                            effective_tex
                        );
                    }
                }
            }
        }

        if picker_eligible {
            if let Some((eye, fwd)) = cam_opt {
                if let Some((dist, ray_dist)) = prop_ray_distance(&world_matrix.m, eye, fwd) {
                    let sig = MeshSignature {
                        num_vertices,
                        prim_count,
                        tex_hash,
                    };
                    // Composite score: prioritize meshes closest to crosshair ray & close to player.
                    let score = ray_dist * 3.0 + dist * 0.35;
                    if let Some(bucket) = st
                        .picker_frame_buckets
                        .iter_mut()
                        .find(|b| b.sig == sig)
                    {
                        let r2 = DEDUP_RADIUS_METERS * DEDUP_RADIUS_METERS;
                        let dup = bucket.worlds.iter().any(|w| {
                            dist_sq3(&[w[3][0], w[3][1], w[3][2]], &origin) < r2
                        });
                        if !dup {
                            bucket.instance_count += 1;
                            if bucket.worlds.len() < MAX_PICKER_MARKER_INSTANCES {
                                bucket.worlds.push(world_matrix.m);
                            }
                        }
                        if dist < bucket.min_distance {
                            bucket.min_distance = dist;
                        }
                        if ray_dist < bucket.min_ray_dist {
                            bucket.min_ray_dist = ray_dist;
                        }
                        if score < bucket.score {
                            bucket.score = score;
                        }
                    } else if st.picker_frame_buckets.len() < 256 {
                        let mut worlds = Vec::with_capacity(8);
                        worlds.push(world_matrix.m);
                        st.picker_frame_buckets.push(PickerBucket {
                            sig,
                            min_distance: dist,
                            min_ray_dist: ray_dist,
                            score,
                            instance_count: 1,
                            worlds,
                        });
                    }
                }
            }
        }
    });
}

// ============================================================================
// Per-Frame Remix API 1.0.0 Light Submission (`on_frame_begin`)
// ============================================================================

fn create_remix_street_light(
    api_hash: u64,
    emitter: &StreetLightEmitter,
) -> Option<RemixApiLightHandle> {
    let mut sphere_ext = RemixApiLightInfoSphereEXT {
        s_type: REMIXAPI_STRUCT_TYPE_LIGHT_INFO_SPHERE_EXT,
        p_next: std::ptr::null_mut(),
        position: RemixApiFloat3D {
            x: emitter.position[0],
            y: emitter.position[1],
            z: emitter.position[2],
        },
        radius: emitter.radius,
        shaping_hasvalue: if emitter.is_shaped { 1 } else { 0 },
        shaping_direction: RemixApiFloat3D {
            x: emitter.direction[0],
            y: emitter.direction[1],
            z: emitter.direction[2],
        },
        shaping_cone_angle_degrees: emitter.cone_half_angle_deg,
        shaping_cone_softness: emitter.cone_softness,
        shaping_focus_exponent: emitter.focus_exponent,
        volumetric_radiance_scale: emitter.volumetric_scale,
    };

    let info = RemixApiLightInfo {
        s_type: REMIXAPI_STRUCT_TYPE_LIGHT_INFO,
        p_next: (&mut sphere_ext as *mut RemixApiLightInfoSphereEXT).cast::<c_void>(),
        hash: api_hash,
        radiance: RemixApiFloat3D {
            x: emitter.radiance[0],
            y: emitter.radiance[1],
            z: emitter.radiance[2],
        },
        is_dynamic: if emitter.is_dynamic { 1 } else { 0 },
        ignore_view_model: 0,
    };

    create_light(&info)
}

/// Synchronizes street lamps and optional Picker test marker lights with Remix API 1.0.0 once
/// per frame inside `on_frame_begin`. Emits ZERO Remix lights in daytime when `night_factor == 0`.
pub fn update_street_lamps(in_world: bool) {
    let cfg = street_lamps_config();
    let picker_on = PICKER_ACTIVE.load(Ordering::Relaxed);
    let sky_sample = current_sky_signal().map(|(pose, _scaled, raw_rgb)| (pose.elevation, raw_rgb));

    if !in_world {
        with_runtime(|st| {
            st.frame_draws.clear();
            st.picker_frame_buckets.clear();
            if !st.handle_cache.is_empty() {
                st.handle_cache.clear_all(|h| {
                    let _ = destroy_light(h);
                });
            }
        });
        let mut tel = *TELEMETRY.read();
        tel.poles_detected = 0;
        tel.main_emitters = 0;
        tel.bulb_emitters = 0;
        tel.active_api_lights = 0;
        tel.cached_api_handles = 0;
        tel.picker_marker_count = 0;
        *TELEMETRY.write() = tel;
        return;
    }

    let cam_opt = current_main_camera_eye_forward();

    // Step 1: advance day/dusk/night cycle, update Picker snapshot & tracker, build desired lights.
    let (desired_lights, budget_stats, picker_markers, dn_snap) = with_runtime(|st| {
        let effective_night = st.day_night.step(sky_sample, &cfg);

        // Update Picker table & collect marker worlds if Picker is enabled.
        let mut marker_emitters: Vec<StreetLightEmitter> = Vec::new();
        if picker_on {
            // Refresh selected worlds every frame so marker lights track moving poles smoothly.
            st.picker_selected_worlds.clear();
            if let Some(sel) = st.picker_selected {
                if let Some(b) = st.picker_frame_buckets.iter().find(|b| b.sig == sel) {
                    st.picker_selected_worlds.extend_from_slice(&b.worlds);
                }
            }

            // Throttle displayed table re-sorting (~18 frames) when idle so rows don't jump
            // under the mouse cursor while clicking.
            let should_refresh = st.picker_force_refresh
                || st.picker_display.is_empty()
                || (st.picker_selected.is_none() && st.picker_refresh_countdown == 0);
            if should_refresh {
                st.picker_frame_buckets
                    .sort_by(|a, b| a.score.total_cmp(&b.score));
                st.picker_display.clear();
                for b in st.picker_frame_buckets.iter().take(MAX_PICKER_CANDIDATES) {
                    st.picker_display.push(PickerCandidate {
                        sig: b.sig,
                        min_distance: b.min_distance,
                        min_ray_dist: b.min_ray_dist,
                        instance_count: b.instance_count,
                    });
                }
                // Keep currently selected signature pinned in the display list even if user turned.
                if let Some(sel) = st.picker_selected {
                    if !st.picker_display.iter().any(|c| c.sig == sel) {
                        st.picker_display.insert(
                            0,
                            PickerCandidate {
                                sig: sel,
                                min_distance: 0.0,
                                min_ray_dist: 0.0,
                                instance_count: st.picker_selected_worlds.len() as u32,
                            },
                        );
                        st.picker_display.truncate(MAX_PICKER_CANDIDATES);
                    }
                }
                st.picker_force_refresh = false;
                st.picker_refresh_countdown = 18;
            } else {
                st.picker_refresh_countdown = st.picker_refresh_countdown.saturating_sub(1);
                // Still update live instance counts & distances in-place without reordering rows!
                for disp in &mut st.picker_display {
                    if let Some(b) = st.picker_frame_buckets.iter().find(|b| b.sig == disp.sig) {
                        disp.min_distance = b.min_distance;
                        disp.min_ray_dist = b.min_ray_dist;
                        disp.instance_count = b.instance_count;
                    } else {
                        disp.instance_count = 0;
                    }
                }
            }

            let test_y = picker_test_y();
            for (idx, w) in st
                .picker_selected_worlds
                .iter()
                .take(MAX_PICKER_MARKER_INSTANCES)
                .enumerate()
            {
                let pos = transform_world_point(w, [0.0, test_y, 0.0]);
                let origin = [w[3][0], w[3][1], w[3][2]];
                let qid = quantized_pole_hash(99, origin, idx as u64);
                marker_emitters.push(StreetLightEmitter {
                    key: EmitterKey::for_picker(qid),
                    position: pos,
                    radius: 0.28,
                    // High-contrast vivid magenta test beacon visible even in bright daylight.
                    radiance: [2800.0, 90.0, 2400.0],
                    is_shaped: false,
                    direction: [0.0, -1.0, 0.0],
                    cone_half_angle_deg: 180.0,
                    cone_softness: 0.0,
                    focus_exponent: 1.0,
                    volumetric_scale: 1.5,
                    is_dynamic: true,
                });
            }
            st.picker_frame_buckets.clear();
        } else {
            st.picker_frame_buckets.clear();
        }

        let active_poles = if cfg.enabled && !cfg.profiles.is_empty() {
            st.tracker.update(&st.frame_draws)
        } else {
            st.tracker.clear();
            Vec::new()
        };
        st.frame_draws.clear();

        let (mut desired, bstats) = if let Some((eye, fwd)) = cam_opt {
            build_budgeted_street_emitters(&active_poles, &cfg, eye, fwd, effective_night)
        } else {
            (
                Vec::new(),
                StreetBudgetStats {
                    poles_active: active_poles.len() as u32,
                    ..Default::default()
                },
            )
        };
        let marker_cnt = marker_emitters.len() as u32;
        desired.extend(marker_emitters);

        (desired, bstats, marker_cnt, st.day_night)
    });

    // Zero Remix API calls during daytime (when night_factor <= 0.001 & no Picker markers).
    if desired_lights.is_empty() {
        let (cached, log_now, create_fails, draw_fails) = with_runtime(|st| {
            if !st.handle_cache.is_empty() {
                st.handle_cache.clear_all(|h| {
                    let _ = destroy_light(h);
                });
            }
            st.diag_in_world_frames = st.diag_in_world_frames.wrapping_add(1);
            let should_log = (!st.diag_logged_initial
                && (budget_stats.poles_active > 0 || st.diag_in_world_frames >= 60))
                || (st.diag_in_world_frames % 300 == 0);
            if should_log {
                st.diag_logged_initial = true;
            }
            (0u32, should_log, st.diag_create_failures, st.diag_draw_failures)
        });
        if log_now {
            log_msg!(
                "[STREET-LAMPS] status enabled={} profiles={} poles={} hasSky={} elev={:.1} solar={:.2} night={:.2} forceOn={} desired=0 main=0 bulb=0 drawn=0 cached={} createFail={} drawFail={}\n",
                cfg.enabled as i32,
                cfg.profiles.len(),
                budget_stats.poles_active,
                dn_snap.has_sky_signal as i32,
                dn_snap.last_elevation_deg,
                dn_snap.last_solar_signal,
                dn_snap.last_effective_night,
                cfg.force_on as i32,
                cached,
                create_fails,
                draw_fails
            );
        }
        *TELEMETRY.write() = StreetLampsTelemetry {
            has_sky_signal: dn_snap.has_sky_signal,
            sun_elevation_deg: dn_snap.last_elevation_deg,
            raw_sun_luma: dn_snap.last_raw_luma,
            solar_signal: dn_snap.last_solar_signal,
            night_factor: dn_snap.last_effective_night,
            poles_detected: budget_stats.poles_active,
            main_emitters: 0,
            bulb_emitters: 0,
            active_api_lights: 0,
            cached_api_handles: cached,
            picker_marker_count: 0,
        };
        return;
    }

    if !ensure_connected() {
        with_runtime(|st| {
            if !st.diag_api_unavailable_logged {
                st.diag_api_unavailable_logged = true;
                log_msg!(
                    "[STREET-LAMPS] Remix API not connected; skipping {} desired street lights\n",
                    desired_lights.len()
                );
            }
        });
        return;
    }
    let caps = capabilities();
    if !(caps.create_light && caps.destroy_light && caps.draw_light_instance) {
        with_runtime(|st| {
            if !st.diag_api_unavailable_logged {
                st.diag_api_unavailable_logged = true;
                log_msg!(
                    "[STREET-LAMPS] Remix API light exports missing (create={} destroy={} draw={}); skipping {} desired street lights\n",
                    caps.create_light as i32,
                    caps.destroy_light as i32,
                    caps.draw_light_instance as i32,
                    desired_lights.len()
                );
            }
        });
        return;
    }

    let (step_stats, log_now, create_fails, draw_fails) = with_runtime(|st| {
        st.diag_api_unavailable_logged = false;
        let mut frame_create_fails = 0u32;
        let mut frame_draw_fails = 0u32;
        let stats = st.handle_cache.sync(
            &desired_lights,
            |api_hash, e| {
                let res = create_remix_street_light(api_hash, e);
                if res.is_none() {
                    frame_create_fails += 1;
                }
                res
            },
            |h| {
                let _ = destroy_light(h);
            },
            |h| {
                if !draw_light_instance(h) {
                    frame_draw_fails += 1;
                }
            },
        );
        if frame_create_fails > 0 {
            let prev = st.diag_create_failures;
            st.diag_create_failures = st.diag_create_failures.saturating_add(frame_create_fails);
            if prev < 4 {
                log_msg!(
                    "[STREET-LAMPS] CreateLight failed this frame count={} total={}\n",
                    frame_create_fails,
                    st.diag_create_failures
                );
            }
        }
        if frame_draw_fails > 0 {
            let prev = st.diag_draw_failures;
            st.diag_draw_failures = st.diag_draw_failures.saturating_add(frame_draw_fails);
            if prev < 4 {
                log_msg!(
                    "[STREET-LAMPS] DrawLightInstance failed this frame count={} total={}\n",
                    frame_draw_fails,
                    st.diag_draw_failures
                );
            }
        }
        st.diag_in_world_frames = st.diag_in_world_frames.wrapping_add(1);
        let should_log = !st.diag_logged_initial || (st.diag_in_world_frames % 300 == 0);
        if should_log {
            st.diag_logged_initial = true;
        }
        (stats, should_log, st.diag_create_failures, st.diag_draw_failures)
    });

    if log_now {
        log_msg!(
            "[STREET-LAMPS] status enabled={} profiles={} poles={} hasSky={} elev={:.1} solar={:.2} night={:.2} forceOn={} desired={} main={} bulb={} drawn={} cached={} createFail={} drawFail={}\n",
            cfg.enabled as i32,
            cfg.profiles.len(),
            budget_stats.poles_active,
            dn_snap.has_sky_signal as i32,
            dn_snap.last_elevation_deg,
            dn_snap.last_solar_signal,
            dn_snap.last_effective_night,
            cfg.force_on as i32,
            desired_lights.len(),
            budget_stats.main_emitters,
            budget_stats.bulb_emitters,
            step_stats.active_drawn,
            step_stats.total_cached,
            create_fails,
            draw_fails
        );
    }

    *TELEMETRY.write() = StreetLampsTelemetry {
        has_sky_signal: dn_snap.has_sky_signal,
        sun_elevation_deg: dn_snap.last_elevation_deg,
        raw_sun_luma: dn_snap.last_raw_luma,
        solar_signal: dn_snap.last_solar_signal,
        night_factor: dn_snap.last_effective_night,
        poles_detected: budget_stats.poles_active,
        main_emitters: budget_stats.main_emitters,
        bulb_emitters: budget_stats.bulb_emitters,
        active_api_lights: step_stats.active_drawn,
        cached_api_handles: step_stats.total_cached,
        picker_marker_count: picker_markers,
    };
}

/// Cleans up all cached Remix API street light handles, texture pointer hashes, and tracker
/// state on `IDirect3DDevice9::Reset` or DLL shutdown.
pub fn reset_street_lamps() {
    with_runtime(|st| {
        st.frame_draws.clear();
        st.picker_frame_buckets.clear();
        st.picker_selected_worlds.clear();
        st.tex_hash_cache.clear();
        st.tracker.clear();
        st.handle_cache.clear_all(|h| {
            let _ = destroy_light(h);
        });
    });
    *TELEMETRY.write() = StreetLampsTelemetry::default();
}
