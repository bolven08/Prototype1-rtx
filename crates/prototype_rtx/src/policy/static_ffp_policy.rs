//! V60 Stage 0: Pure policy & classifier for D3D9 FFP Static Bypass (`[RemixApi] StaticFfpBypass`).
//!
//! Disables programmable VertexShader + PixelShader (`SetVertexShader(NULL)` + `SetPixelShader(NULL)`)
//! ONLY on verified opaque static geometry draws so DXVK-Remix exits the `useVertexCapture` dynamic
//! compute path, marks instances `static`, enables `merged BLAS`, and stops ~2,000/frame `BLAS refit`s
//! while keeping 100% native D3D9 texture hashes (`mat_<HASH>`) for all user USD PBR mods.

use crate::ffi::d3d9::{
    D3DCMP_EQUAL, D3DCMP_LESS, D3DCMP_LESSEQUAL, D3DDECLMETHOD_DEFAULT, D3DDECLTYPE_D3DCOLOR,
    D3DDECLTYPE_FLOAT2, D3DDECLTYPE_FLOAT3, D3DDECLTYPE_FLOAT4, D3DDECLTYPE_UBYTE4N,
    D3DDECLTYPE_UNUSED, D3DDECLUSAGE_COLOR, D3DDECLUSAGE_NORMAL, D3DDECLUSAGE_POSITION,
    D3DDECLUSAGE_POSITIONT, D3DDECLUSAGE_TEXCOORD, D3DDECL_END, D3DPT_TRIANGLELIST,
    D3DUSAGE_DYNAMIC, D3DVERTEXELEMENT9, D3DZB_FALSE,
};
use crate::policy::vertex_range_policy::{D3DDECLUSAGE_BLENDINDICES, D3DDECLUSAGE_BLENDWEIGHT};

/// Minimum number of 3D frames after `Device::Reset`, `camera_cut`, or menu->3D entry during
/// which `StaticFfpBypass` stays disabled so shader bypass never overlaps DLFG swapchain rebuilds.
pub const STATIC_FFP_COOLDOWN_FRAMES: u32 = 5;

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

/// Minimum number of frames since a VB/IB's initial non-readonly `Lock` before it is considered
/// static (~2 s at 30 FPS / ~1 s at 60 FPS so periodically updated buffers are caught before
/// ever entering Remix `merged BLAS`).
pub const STATIC_BUFFER_MIN_STABLE_FRAMES: u32 = 60;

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
    /// True if any FFP-consumed declaration element uses an unsupported `D3DDECLTYPE`,
    /// non-default `D3DDECLMETHOD`, or invalid stream index.
    pub has_unsupported_element: bool,
    /// Bitmask of `TEXCOORD[0..8]` stages present with float type (`FLOAT2`/`FLOAT3`/`FLOAT4`).
    pub float_texcoord_mask: u8,
    /// Bitmask of streams (`0..16`) referenced by `POSITION0`/`NORMAL0`/`COLOR0`/`TEXCOORD[0..8]`.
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
            info.has_unsupported_element = true;
            continue;
        }
        let sbit = 1u16 << el.stream;
        let non_default_method = el.method != D3DDECLMETHOD_DEFAULT;
        match el.usage {
            D3DDECLUSAGE_POSITION if el.usage_index == 0 => {
                if !non_default_method
                    && (el.type_ == D3DDECLTYPE_FLOAT3 || el.type_ == D3DDECLTYPE_FLOAT4)
                {
                    info.has_ffp_position = true;
                    info.active_stream_mask |= sbit;
                } else {
                    info.has_unsupported_element = true;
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
                info.active_stream_mask |= sbit;
                if non_default_method
                    || (el.type_ != D3DDECLTYPE_D3DCOLOR
                        && el.type_ != D3DDECLTYPE_UBYTE4N
                        && el.type_ != D3DDECLTYPE_FLOAT4)
                {
                    info.has_unsupported_element = true;
                }
            }
            D3DDECLUSAGE_NORMAL if el.usage_index == 0 => {
                if !non_default_method
                    && (el.type_ == D3DDECLTYPE_FLOAT3 || el.type_ == D3DDECLTYPE_FLOAT4)
                {
                    info.active_stream_mask |= sbit;
                } else {
                    info.has_quantized_normal = true;
                    info.active_stream_mask |= sbit;
                }
            }
            D3DDECLUSAGE_TEXCOORD if el.usage_index < 8 => {
                info.active_stream_mask |= sbit;
                if !non_default_method
                    && (el.type_ == D3DDECLTYPE_FLOAT2
                        || el.type_ == D3DDECLTYPE_FLOAT3
                        || el.type_ == D3DDECLTYPE_FLOAT4)
                {
                    info.float_texcoord_mask |= 1u8 << el.usage_index;
                } else if el.usage_index == 0 {
                    info.has_unsupported_element = true;
                }
            }
            _ => {}
        }
    }
    info
}

/// Builds a sanitized FFP-only `D3DVERTEXELEMENT9` list (terminated with `D3DDECL_END`) for
/// `StaticFfpBypass`, keeping ONLY verified FFP attributes (`POSITION0`, optional float `NORMAL0`,
/// optional `COLOR0`, and the single selected `TEXCOORD[texcoord_index]`).
///
/// Explicitly strips ALL shader-only attributes (`TANGENT`, `BINORMAL`, `BLENDWEIGHT`,
/// `BLENDINDICES`, `COLOR1+`, `PSIZE`, `TESSFACTOR`, `FOG`, `DEPTH`, `SAMPLE`, and extra
/// `TEXCOORD` stages) so DXVK / Vulkan Input Assembly under `SetVertexShader(NULL)` can never
/// touch unbound streams or out-of-stride shader-only vertex channels.
pub fn build_clean_ffp_declaration(
    raw: &[D3DVERTEXELEMENT9],
    texcoord_index: u8,
) -> Option<Vec<D3DVERTEXELEMENT9>> {
    if texcoord_index >= 8 {
        return None;
    }
    let mut out = Vec::with_capacity(5);
    let mut has_pos = false;
    let mut has_normal = false;
    let mut has_color0 = false;
    let mut has_tc = false;
    for &el in raw {
        if el.stream == 0xFF || el.type_ == D3DDECLTYPE_UNUSED {
            break;
        }
        if el.stream >= 16 || el.method != D3DDECLMETHOD_DEFAULT {
            return None;
        }
        match el.usage {
            D3DDECLUSAGE_POSITIONT
            | D3DDECLUSAGE_BLENDWEIGHT
            | D3DDECLUSAGE_BLENDINDICES => {
                return None;
            }
            D3DDECLUSAGE_POSITION if el.usage_index == 0 => {
                if has_pos
                    || (el.type_ != D3DDECLTYPE_FLOAT3 && el.type_ != D3DDECLTYPE_FLOAT4)
                {
                    return None;
                }
                has_pos = true;
                out.push(el);
            }
            D3DDECLUSAGE_NORMAL if el.usage_index == 0 => {
                if has_normal
                    || (el.type_ != D3DDECLTYPE_FLOAT3 && el.type_ != D3DDECLTYPE_FLOAT4)
                {
                    return None;
                }
                has_normal = true;
                out.push(el);
            }
            D3DDECLUSAGE_COLOR if el.usage_index == 0 => {
                if has_color0
                    || (el.type_ != D3DDECLTYPE_D3DCOLOR
                        && el.type_ != D3DDECLTYPE_UBYTE4N
                        && el.type_ != D3DDECLTYPE_FLOAT4)
                {
                    return None;
                }
                has_color0 = true;
                out.push(el);
            }
            D3DDECLUSAGE_TEXCOORD if el.usage_index == texcoord_index => {
                if has_tc
                    || (el.type_ != D3DDECLTYPE_FLOAT2
                        && el.type_ != D3DDECLTYPE_FLOAT3
                        && el.type_ != D3DDECLTYPE_FLOAT4)
                {
                    return None;
                }
                has_tc = true;
                out.push(el);
            }
            // Strip TANGENT, BINORMAL, COLOR1+, extra TEXCOORDs, PSIZE, FOG, etc.
            _ => {}
        }
    }
    if !has_pos || !has_tc {
        return None;
    }
    out.push(D3DDECL_END);
    Some(out)
}

/// Computes the bitmask of vertex streams (`0..16`) referenced by a clean FFP element slice.
#[inline]
pub fn ffp_decl_active_stream_mask(clean_elems: &[D3DVERTEXELEMENT9]) -> u16 {
    let mut mask = 0u16;
    for el in clean_elems {
        if el.stream == 0xFF || el.type_ == D3DDECLTYPE_UNUSED {
            break;
        }
        if el.stream < 16 {
            mask |= 1u16 << el.stream;
        }
    }
    mask
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StaticFfpReject {
    None,
    Disabled,
    NonIndexed,
    Cooldown,
    SpecialPass,
    SkyOrDepthState,
    ExcludedVs,
    NoWorldMatrix,
    AlphaBlend,
    MissingDecl,
    SkinnedOrUi,
    UnsupportedDecl,
    UnsupportedGeometryOffset,
    MutatedBuffer,
    DynamicBuffer,
    UnverifiedRange,
}

#[derive(Clone, Copy, Debug)]
pub struct StaticFfpCandidate {
    pub bypass_enabled: bool,
    /// True during the post-`Device::Reset` / `camera_cut` / 3D-entry warmup window
    /// (`STATIC_FFP_COOLDOWN_FRAMES = 5`) so FFP bypass never overlaps DLFG swapchain rebuilds.
    pub in_cooldown: bool,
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
    /// True when the clean FFP declaration cannot be built or an active FFP stream is unbound /
    /// has zero or non-4-byte-aligned stride (mapped to `UnsupportedDecl`, never `DynamicBuffer`).
    pub invalid_stream_layout: bool,
    /// D3D9 primitive type (`D3DPT_TRIANGLELIST = 4`); non-triangle-list primitives stay on VS.
    pub prim_type: u32,
    /// `BaseVertexIndex` of `DrawIndexedPrimitive`; nonzero/negative offsets stay on VS vertex capture.
    pub base_vertex: i32,
    /// True if any active vertex stream has nonzero `offsetInBytes` in `SetStreamSource`.
    pub any_stream_offset_nonzero: bool,
    /// True ONLY when both declared `DrawIndexedPrimitive` bounds AND real CPU-verified IB indices
    /// fit strictly inside every active stream VB (with `offset + elem_size <= stride` and full
    /// last-vertex stride inside `vb_size`, and with global IB bounds valid for the bound VBs).
    pub ib_range_verified: bool,
    /// True if any bound active VB or the bound IB was permanently excluded after an in-place
    /// non-readonly `Lock/Unlock` mutation (post-draw or across multiple distinct frames).
    pub any_buffer_mutated: bool,
    /// True if any bound active VB or the bound IB has `D3DUSAGE_DYNAMIC`, non-`MANAGED` pool,
    /// or was written within the initial `STATIC_BUFFER_MIN_STABLE_FRAMES` warmup window.
    pub any_buffer_dynamic: bool,
}

impl Default for StaticFfpCandidate {
    fn default() -> Self {
        Self {
            bypass_enabled: false,
            in_cooldown: false,
            world: false,
            capturing: false,
            indexed: false,
            user_memory: false,
            special_pass: false,
            sky_or_backdrop: false,
            non_scene_camera: false,
            sky_depth_state: false,
            non_2d_texture: false,
            vs_hash: 0,
            has_world_and_wvp: false,
            alpha_blend_enabled: false,
            texcoord_index: 0,
            decl: None,
            invalid_stream_layout: false,
            prim_type: D3DPT_TRIANGLELIST,
            base_vertex: 0,
            any_stream_offset_nonzero: false,
            ib_range_verified: true,
            any_buffer_mutated: false,
            any_buffer_dynamic: false,
        }
    }
}

/// Evaluates whether a single draw call is safe to route through FFP Static Bypass
/// (`SetVertexShader(NULL)` + `SetPixelShader(NULL)` + clean FFP decl + Stage 0 `SELECTARG1(TEXTURE)`).
#[inline]
pub fn evaluate_static_ffp_candidate(
    cand: &StaticFfpCandidate,
    excluded_vs: &[u64],
) -> StaticFfpReject {
    if !cand.bypass_enabled || !cand.world || cand.capturing {
        return StaticFfpReject::Disabled;
    }
    if !cand.indexed || cand.user_memory {
        return StaticFfpReject::NonIndexed;
    }
    if cand.in_cooldown {
        return StaticFfpReject::Cooldown;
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
    if !decl.has_ffp_position
        || decl.has_quantized_normal
        || decl.has_unsupported_element
        || (decl.float_texcoord_mask & tc_bit) == 0
        || cand.invalid_stream_layout
    {
        return StaticFfpReject::UnsupportedDecl;
    }
    if cand.prim_type != D3DPT_TRIANGLELIST
        || cand.base_vertex != 0
        || cand.any_stream_offset_nonzero
    {
        return StaticFfpReject::UnsupportedGeometryOffset;
    }
    if cand.any_buffer_mutated {
        return StaticFfpReject::MutatedBuffer;
    }
    if cand.any_buffer_dynamic {
        return StaticFfpReject::DynamicBuffer;
    }
    if !cand.ib_range_verified {
        return StaticFfpReject::UnverifiedRange;
    }
    StaticFfpReject::None
}

/// Returns `true` when a non-readonly `Lock` indicates an in-place mutable/recycled buffer that
/// MUST be permanently excluded from `StaticFfpBypass` / Remix `merged BLAS` for the remainder of
/// its COM lifetime (until destroyed/recreated):
/// - the buffer has already been drawn at least once (`ever_drawn == true`), OR
/// - the buffer was previously written on an earlier frame (`write_count >= 1 && last_write_frame != now_frame`).
///
/// Multi-chunk initial uploads on the creation frame prior to first draw stay eligible.
#[inline]
pub const fn should_mark_buffer_permanently_mutated(
    ever_drawn: bool,
    write_count: u32,
    last_write_frame: u32,
    now_frame: u32,
) -> bool {
    ever_drawn || (write_count >= 1 && last_write_frame != now_frame)
}

/// Returns true if a buffer with given `D3DUSAGE`, sticky mutation flag, and last write frame is
/// considered dynamic / ineligible for direct FFP `merged BLAS` submission.
#[inline]
pub fn is_buffer_dynamic(
    usage: u32,
    last_write_frame: u32,
    has_written: bool,
    permanently_dynamic: bool,
    now_frame: u32,
) -> bool {
    if permanently_dynamic || (usage & D3DUSAGE_DYNAMIC) != 0 {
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
