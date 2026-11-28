//! V60 Stage 0: Pure policy & classifier for D3D9 FFP Static Bypass (`[RemixApi] StaticFfpBypass`).
//!
//! Disables programmable VertexShader + PixelShader (`SetVertexShader(NULL)` + `SetPixelShader(NULL)`)
//! ONLY on verified opaque static geometry draws so DXVK-Remix exits the `useVertexCapture` dynamic
//! compute path, marks instances `static`, enables `merged BLAS`, and stops ~2,000/frame `BLAS refit`s
//! while keeping 100% native D3D9 texture hashes (`mat_<HASH>`) for all user USD PBR mods.

use crate::ffi::d3d9::{
    D3DCMP_EQUAL, D3DCMP_LESS, D3DCMP_LESSEQUAL, D3DDECLTYPE_FLOAT2, D3DDECLTYPE_FLOAT3,
    D3DDECLTYPE_FLOAT4, D3DDECLTYPE_UNUSED, D3DDECLUSAGE_COLOR, D3DDECLUSAGE_NORMAL,
    D3DDECLUSAGE_POSITION, D3DDECLUSAGE_POSITIONT, D3DDECLUSAGE_TEXCOORD, D3DUSAGE_DYNAMIC,
    D3DVERTEXELEMENT9, D3DZB_FALSE,
};
use crate::policy::vertex_range_policy::{D3DDECLUSAGE_BLENDINDICES, D3DDECLUSAGE_BLENDWEIGHT};

/// Returns `true` when D3D9 depth states indicate a sky / non-opaque background pass rather than
/// normal opaque static world geometry.
///
/// NOTE: Prototype uses a `zfill` depth prepass (`EF278C5B532B80E4 / 8B5F0F54DF022C14`), so main
/// opaque city buildings legitimately render with `ZENABLE == TRUE`, `ZWRITEENABLE == 0`, and
/// `ZFUNC == D3DCMP_EQUAL (3)` (or `LESSEQUAL (4)` / `LESS (2)`). Therefore we MUST NOT reject
/// `ZWRITEENABLE == 0` globally — only `ZENABLE == FALSE`, or `ZWRITEENABLE == 0` paired with a
/// non-opaque depth function (`ALWAYS`, `GREATER`, `GREATEREQUAL`, etc.).
#[inline]
pub const fn is_sky_like_depth_state(z_enable: u32, z_write: u32, z_func: u32) -> bool {
    if z_enable == D3DZB_FALSE {
        return true;
    }
    z_write == 0 && z_func != D3DCMP_EQUAL && z_func != D3DCMP_LESSEQUAL && z_func != D3DCMP_LESS
}

/// Minimum number of frames since a VB/IB's last non-readonly `Lock` before it is considered static.
pub const STATIC_BUFFER_MIN_STABLE_FRAMES: u32 = 30;

/// Maximum number of user-excluded VS hashes parsed from `[RemixApi] StaticFfpExcludeVs`.
pub const MAX_STATIC_FFP_EXCLUDES: usize = 16;

/// Summary of a D3D9 `VertexDeclaration` relevant to FFP compatibility (computed once per decl).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StaticFfpDeclInfo {
    /// Has `POSITION0` with FFP-compatible `FLOAT3` or `FLOAT4` type (no quantized `SHORT4N`/`FLOAT16`).
    pub has_ffp_position: bool,
    /// Uses `POSITIONT` (2D pretransformed UI/HUD) — must NEVER be treated as 3D static world.
    pub has_positiont: bool,
    /// Uses `BLENDWEIGHT` or `BLENDINDICES` (skeletal skinning: Alex, NPCs, Infected) — must stay on VS.
    pub is_skinned: bool,
    /// Has `COLOR0` (Stream 1 `UBYTE4N` on Prototype buildings) — requires `COLOROP = SELECTARG1(TEXTURE)`.
    pub has_color0: bool,
    /// Has `NORMAL0` with non-float quantized type (e.g. `UBYTE4N`/`DEC3N` requiring VS unpack).
    pub has_quantized_normal: bool,
    /// Bitmask of `TEXCOORD[0..8]` stages present with float type (`FLOAT2`/`FLOAT3`/`FLOAT4`).
    pub float_texcoord_mask: u8,
    /// Bitmask of streams (`0..16`) referenced by `POSITION0`/`NORMAL0`/`TEXCOORD[0..8]`.
    pub active_stream_mask: u16,
}

/// Pure classifier of a raw `D3DVERTEXELEMENT9` slice for D3D9 FFP Static Bypass safety.
pub fn classify_decl_for_static_ffp(raw: &[D3DVERTEXELEMENT9]) -> StaticFfpDeclInfo {
    let mut info = StaticFfpDeclInfo::default();
    for el in raw {
        if el.stream == 0xFF || el.type_ == D3DDECLTYPE_UNUSED {
            break;
        }
        if el.stream >= 16 {
            continue;
        }
        let sbit = 1u16 << el.stream;
        match el.usage {
            D3DDECLUSAGE_POSITION if el.usage_index == 0 => {
                if el.type_ == D3DDECLTYPE_FLOAT3 || el.type_ == D3DDECLTYPE_FLOAT4 {
                    info.has_ffp_position = true;
                    info.active_stream_mask |= sbit;
                }
            }
            D3DDECLUSAGE_POSITIONT => {
                info.has_positiont = true;
            }
            D3DDECLUSAGE_BLENDWEIGHT | D3DDECLUSAGE_BLENDINDICES => {
                info.is_skinned = true;
            }
            D3DDECLUSAGE_COLOR if el.usage_index == 0 => {
                info.has_color0 = true;
            }
            D3DDECLUSAGE_NORMAL if el.usage_index == 0 => {
                if el.type_ == D3DDECLTYPE_FLOAT3 || el.type_ == D3DDECLTYPE_FLOAT4 {
                    info.active_stream_mask |= sbit;
                } else {
                    info.has_quantized_normal = true;
                }
            }
            D3DDECLUSAGE_TEXCOORD if el.usage_index < 8 => {
                if el.type_ == D3DDECLTYPE_FLOAT2
                    || el.type_ == D3DDECLTYPE_FLOAT3
                    || el.type_ == D3DDECLTYPE_FLOAT4
                {
                    info.float_texcoord_mask |= 1u8 << el.usage_index;
                    info.active_stream_mask |= sbit;
                }
            }
            _ => {}
        }
    }
    info
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StaticFfpReject {
    None,
    Disabled,
    SpecialPass,
    SkyOrDepthState,
    ExcludedVs,
    NoWorldMatrix,
    AlphaBlend,
    MissingDecl,
    SkinnedOrUi,
    UnsupportedDecl,
    DynamicBuffer,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StaticFfpCandidate {
    pub bypass_enabled: bool,
    pub world: bool,
    pub capturing: bool,
    pub indexed: bool,
    pub user_memory: bool,
    pub special_pass: bool,
    /// True for known skydome / horizon backdrop shaders (`1559FD7C/7213F080`, `8F297D90/780059C2`).
    pub sky_or_backdrop: bool,
    /// True when the draw uses a non-main camera/projection (skybox, cloud dome, backdrop, etc.).
    pub non_scene_camera: bool,
    /// True when D3D9 depth state matches a sky/background pass (`ZENABLE==0` or `ZWRITE==0` + non-opaque `ZFUNC`).
    pub sky_depth_state: bool,
    /// True when the bound albedo/Stage 0 texture is not a standard 2D texture (e.g. cubemap/volume).
    pub non_2d_texture: bool,
    pub vs_hash: u64,
    pub has_world_and_wvp: bool,
    pub alpha_blend_enabled: bool,
    pub texcoord_index: u8,
    pub decl: Option<StaticFfpDeclInfo>,
    /// True if any bound active VB or the bound IB has `D3DUSAGE_DYNAMIC` or was written recently.
    pub any_buffer_dynamic: bool,
}

/// Evaluates whether a single draw call is safe to route through FFP Static Bypass
/// (`SetVertexShader(NULL)` + `SetPixelShader(NULL)` + Stage 0 `SELECTARG1(TEXTURE)`).
#[inline]
pub fn evaluate_static_ffp_candidate(
    cand: &StaticFfpCandidate,
    excluded_vs: &[u64],
) -> StaticFfpReject {
    if !cand.bypass_enabled || !cand.world || cand.capturing || !cand.indexed || cand.user_memory {
        return StaticFfpReject::Disabled;
    }
    if cand.sky_or_backdrop || cand.non_scene_camera || cand.sky_depth_state || cand.non_2d_texture
    {
        return StaticFfpReject::SkyOrDepthState;
    }
    if cand.special_pass {
        return StaticFfpReject::SpecialPass;
    }
    if cand.vs_hash != 0 && excluded_vs.contains(&cand.vs_hash) {
        return StaticFfpReject::ExcludedVs;
    }
    if !cand.has_world_and_wvp {
        return StaticFfpReject::NoWorldMatrix;
    }
    if cand.alpha_blend_enabled {
        return StaticFfpReject::AlphaBlend;
    }
    let Some(decl) = cand.decl else {
        return StaticFfpReject::MissingDecl;
    };
    if decl.is_skinned || decl.has_positiont {
        return StaticFfpReject::SkinnedOrUi;
    }
    let tc_bit = if cand.texcoord_index < 8 {
        1u8 << cand.texcoord_index
    } else {
        0
    };
    if !decl.has_ffp_position || (decl.float_texcoord_mask & tc_bit) == 0 {
        return StaticFfpReject::UnsupportedDecl;
    }
    if cand.any_buffer_dynamic {
        return StaticFfpReject::DynamicBuffer;
    }
    StaticFfpReject::None
}

/// Returns true if a buffer with given `D3DUSAGE` and last write frame is considered dynamic.
#[inline]
pub fn is_buffer_dynamic(usage: u32, last_write_frame: u32, has_written: bool, now_frame: u32) -> bool {
    if (usage & D3DUSAGE_DYNAMIC) != 0 {
        return true;
    }
    has_written && now_frame.saturating_sub(last_write_frame) < STATIC_BUFFER_MIN_STABLE_FRAMES
}

/// Parses a comma/whitespace-separated list of 64-bit hex VS hashes (optional `0x` prefix).
pub fn parse_vs_hash_list(val: &str) -> ([u64; MAX_STATIC_FFP_EXCLUDES], u8) {
    let mut out = [0u64; MAX_STATIC_FFP_EXCLUDES];
    let mut count = 0usize;
    for tok in val.split(|c: char| c == ',' || c == ';' || c.is_ascii_whitespace()) {
        let t = tok.trim();
        if t.is_empty() {
            continue;
        }
        let hex = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")).unwrap_or(t);
        if let Ok(h) = u64::from_str_radix(hex, 16) {
            if h != 0 && !out[..count].contains(&h) && count < MAX_STATIC_FFP_EXCLUDES {
                out[count] = h;
                count += 1;
            }
        }
    }
    (out, count as u8)
}

pub fn format_vs_hash_list(hashes: &[u64], count: u8) -> String {
    let n = (count as usize).min(hashes.len());
    let mut s = String::new();
    for (i, &h) in hashes[..n].iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        use std::fmt::Write;
        let _ = write!(&mut s, "{:016X}", h);
    }
    s
}
