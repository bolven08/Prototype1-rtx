//! Exact CPU-side model of Remix Plus v2.0.0's D3D9 `vertexRange` validator
//! (`.trex/d3d9.dll` RVA `0x141780..0x142567`) plus safe triangle/stream sanitization.
//!
//! Remix Plus v2 removed `rtx.validateCPUIndexData` and always runs the stream-bounds
//! check on every ray-traced draw call, unconditionally including `COLOR0` (usage 10)
//! even when `rtx.ignoreAllVertexColorBakedLighting = True`. Any failing draw falls back
//! to plain D3D9 rasterization (`rasterFallback`), making the mesh invisible under RTX.

use crate::ffi::d3d9::{
    D3DDECLTYPE_UNUSED, D3DDECLUSAGE_COLOR, D3DDECLUSAGE_NORMAL, D3DDECLUSAGE_POSITION,
    D3DDECLUSAGE_POSITIONT, D3DDECLUSAGE_TEXCOORD, D3DPT_LINELIST, D3DPT_LINESTRIP,
    D3DPT_POINTLIST, D3DPT_TRIANGLEFAN, D3DPT_TRIANGLELIST, D3DPT_TRIANGLESTRIP,
    D3DVERTEXELEMENT9,
};

pub const D3DDECLUSAGE_BLENDWEIGHT: u8 = 1;
pub const D3DDECLUSAGE_BLENDINDICES: u8 = 2;

/// Maximum byte size allowed for a padded shadow vertex buffer (16 MiB).
pub const MAX_PADDED_STREAM_BYTES: u32 = 16 * 1024 * 1024;

/// Exact D3DVERTEXELEMENT9::Type byte size table (matches Remix Plus v2 `0x180134EA0`).
#[inline]
pub const fn decl_type_byte_size(decl_type: u8) -> Option<u32> {
    match decl_type {
        0 => Some(4),  // FLOAT1
        1 => Some(8),  // FLOAT2
        2 => Some(12), // FLOAT3
        3 => Some(16), // FLOAT4
        4 => Some(4),  // D3DCOLOR
        5 => Some(4),  // UBYTE4
        6 => Some(4),  // SHORT2
        7 => Some(8),  // SHORT4
        8 => Some(4),  // UBYTE4N
        9 => Some(4),  // SHORT2N
        10 => Some(8), // SHORT4N
        11 => Some(4), // USHORT2N
        12 => Some(8), // USHORT4N
        13 => Some(4), // UDEC3
        14 => Some(4), // DEC3N
        15 => Some(4), // FLOAT16_2
        16 => Some(8), // FLOAT16_4
        _ => None,     // UNUSED (17) or invalid
    }
}

/// Returns `true` if Remix Plus v2 checks this vertex declaration element's stream bounds
/// (matches jump table at `.trex/d3d9.dll` `0x180142CE0`).
#[inline]
pub const fn is_checked_rtx_usage(usage: u8, usage_index: u8, texcoord_index: u8) -> bool {
    match usage {
        D3DDECLUSAGE_POSITION
        | D3DDECLUSAGE_BLENDWEIGHT
        | D3DDECLUSAGE_BLENDINDICES
        | D3DDECLUSAGE_NORMAL
        | D3DDECLUSAGE_POSITIONT
        | D3DDECLUSAGE_COLOR => usage_index == 0,
        D3DDECLUSAGE_TEXCOORD => usage_index == texcoord_index,
        _ => false,
    }
}

/// Number of vertices/indices consumed by a D3D9 primitive draw.
#[inline]
pub const fn primitive_index_count(prim_type: u32, prim_count: u32) -> Option<u32> {
    if prim_count == 0 {
        return Some(0);
    }
    match prim_type {
        D3DPT_POINTLIST => Some(prim_count),
        D3DPT_LINELIST => prim_count.checked_mul(2),
        D3DPT_LINESTRIP => prim_count.checked_add(1),
        D3DPT_TRIANGLELIST => prim_count.checked_mul(3),
        D3DPT_TRIANGLESTRIP | D3DPT_TRIANGLEFAN => prim_count.checked_add(2),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheckedDeclElement {
    pub stream: u8,
    pub offset: u16,
    pub elem_size: u8,
    pub usage: u8,
    pub usage_index: u8,
}

/// Extracts all potentially RTX-checked elements (`stream < 16`, valid type) from a raw
/// `D3DVERTEXELEMENT9` array (stops at `stream == 0xFF` / `D3DDECLTYPE_UNUSED`).
pub fn extract_decl_elements(raw: &[D3DVERTEXELEMENT9]) -> Vec<CheckedDeclElement> {
    let mut out = Vec::with_capacity(raw.len());
    for el in raw {
        if el.stream == 0xFF || el.type_ == D3DDECLTYPE_UNUSED {
            break;
        }
        if el.stream >= 16 {
            continue;
        }
        let Some(sz) = decl_type_byte_size(el.type_) else {
            continue;
        };
        let keep = matches!(
            el.usage,
            D3DDECLUSAGE_POSITION
                | D3DDECLUSAGE_BLENDWEIGHT
                | D3DDECLUSAGE_BLENDINDICES
                | D3DDECLUSAGE_NORMAL
                | D3DDECLUSAGE_TEXCOORD
                | D3DDECLUSAGE_POSITIONT
                | D3DDECLUSAGE_COLOR
        );
        if keep {
            out.push(CheckedDeclElement {
                stream: el.stream as u8,
                offset: el.offset,
                elem_size: sz as u8,
                usage: el.usage,
                usage_index: el.usage_index,
            });
        }
    }
    out
}

/// Bitmask of all stream indices (`0..16`) referenced by checked elements for `texcoord_index`.
#[inline]
pub fn active_checked_stream_mask(elements: &[CheckedDeclElement], texcoord_index: u8) -> u16 {
    let mut mask = 0u16;
    for el in elements {
        if el.stream < 16 && is_checked_rtx_usage(el.usage, el.usage_index, texcoord_index) {
            mask |= 1u16 << el.stream;
        }
    }
    mask
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BoundStreamInfo {
    pub bound: bool,
    pub vb_size: u32,
    pub offset: u32,
    pub stride: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VertexRangeCheck {
    Pass,
    Fail {
        failing_streams_mask: u16,
        color0_only: bool,
        secondary_only: bool,
        negative_first: bool,
        first_failing_stream: u8,
    },
}

/// Exact replica of Remix Plus v2's `vertexRange` check (`0x180142470..0x18014251F`):
///
/// For every checked element `e` whose bound stream `s` is non-null:
///   `first = s.stride * first_vertex + s.offset`
///   `span  = (vertex_count - 1) * s.stride + e.offset + e.elem_size`
///   fails iff `first < 0 || first + span > s.vb_size || span > u32::MAX`
pub fn check_remix_v2_vertex_range(
    elements: &[CheckedDeclElement],
    texcoord_index: u8,
    streams: &[BoundStreamInfo; 16],
    first_vertex: i64,
    vertex_count: u32,
) -> VertexRangeCheck {
    if vertex_count == 0 {
        return VertexRangeCheck::Pass;
    }
    let vc_minus_1 = (vertex_count - 1) as i64;
    let mut failing_streams_mask = 0u16;
    let mut any_non_color_fail = false;
    let mut any_stream0_fail = false;
    let mut negative_first = false;
    let mut first_failing_stream = 0xFFu8;

    for el in elements {
        if el.stream >= 16 || !is_checked_rtx_usage(el.usage, el.usage_index, texcoord_index) {
            continue;
        }
        let s = streams[el.stream as usize];
        if !s.bound {
            continue;
        }
        let stride = s.stride as i64;
        let first = stride.saturating_mul(first_vertex).saturating_add(s.offset as i64);
        let span = vc_minus_1
            .saturating_mul(stride)
            .saturating_add(el.offset as i64)
            .saturating_add(el.elem_size as i64);
        let end = first.saturating_add(span);
        let failed = first < 0 || end > (s.vb_size as i64) || span > (u32::MAX as i64);
        if failed {
            failing_streams_mask |= 1u16 << el.stream;
            if first_failing_stream == 0xFF {
                first_failing_stream = el.stream;
            }
            if el.usage != D3DDECLUSAGE_COLOR {
                any_non_color_fail = true;
            }
            if el.stream == 0 {
                any_stream0_fail = true;
            }
            if first < 0 {
                negative_first = true;
            }
        }
    }

    if failing_streams_mask == 0 {
        VertexRangeCheck::Pass
    } else {
        VertexRangeCheck::Fail {
            failing_streams_mask,
            color0_only: !any_non_color_fail,
            secondary_only: !any_stream0_fail && !negative_first,
            negative_first,
            first_failing_stream,
        }
    }
}

/// Stricter bounds check for direct GPU FFP `merged BLAS` / `buildBLAS` (`StaticFfpBypass`).
/// In addition to Remix Plus v2's element-span check, requires every active stream & element to:
/// - have nonzero 4-byte-aligned `stride` and 4-byte-aligned `offset`
/// - satisfy `el.offset + el.elem_size <= stream.stride` for every consumed FFP element
/// - keep the ENTIRE last vertex stride `[offset + last_vertex * stride .. offset + (last_vertex + 1) * stride]`
///   strictly inside `vb_size`, preventing vectorized 16-byte loads in NVIDIA's `ray_tracing_01`
///   driver shader from stepping across a 64 KiB VRAM chunk boundary.
pub fn check_strict_ffp_blas_bounds(
    elements: &[CheckedDeclElement],
    texcoord_index: u8,
    active_stream_mask: u16,
    streams: &[BoundStreamInfo; 16],
    base_vertex: i32,
    min_index: u32,
    max_index: u32,
) -> bool {
    if active_stream_mask == 0 || max_index < min_index || base_vertex < 0 {
        return false;
    }
    let first_v = (base_vertex as i64) + (min_index as i64);
    let last_v = (base_vertex as i64) + (max_index as i64);
    if first_v < 0 || last_v < first_v {
        return false;
    }
    for el in elements {
        if !is_checked_rtx_usage(el.usage, el.usage_index, texcoord_index) {
            continue;
        }
        if el.stream >= 16 {
            return false;
        }
        let st = streams[el.stream as usize];
        if !st.bound || st.stride == 0 {
            return false;
        }
        let elem_end = (el.offset as u32).saturating_add(el.elem_size as u32);
        if elem_end > st.stride {
            return false;
        }
    }
    let vc = max_index.saturating_sub(min_index).saturating_add(1);
    if !matches!(
        check_remix_v2_vertex_range(elements, texcoord_index, streams, first_v, vc),
        VertexRangeCheck::Pass
    ) {
        return false;
    }

    let mut mask = active_stream_mask;
    while mask != 0 {
        let s = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        let st = streams[s];
        if !st.bound || st.vb_size == 0 || st.stride == 0 || (st.stride & 3) != 0 || (st.offset & 3) != 0 {
            return false;
        }
        let Some(full_last_vertex_end) = (last_v + 1)
            .checked_mul(st.stride as i64)
            .and_then(|n| n.checked_add(st.offset as i64))
        else {
            return false;
        };
        if full_last_vertex_end > st.vb_size as i64 {
            return false;
        }
    }
    true
}

/// Hard `DrawIndexedPrimitive` declared-range bounds validator before enabling `StaticFfpBypass`:
/// - rejects negative `base_vertex`, zero `num_vertices`, zero `prim_count`, or invalid `index_size`
/// - verifies `(StartIndex + PrimitiveCount * 3) * index_size <= ib_size`
/// - verifies `stream.offset + (BaseVertexIndex + MinVertexIndex + NumVertices) * stream.stride <= stream.vb_size`
///   for EVERY active FFP stream, ensuring DXVK/Remix cannot compute an OOB vertex upload/BLAS slice
///   from Prototype's declared `MinVertexIndex`/`NumVertices` arguments.
#[allow(clippy::too_many_arguments)]
pub fn check_declared_indexed_ffp_bounds(
    active_stream_mask: u16,
    streams: &[BoundStreamInfo; 16],
    base_vertex: i32,
    min_vertex: u32,
    num_vertices: u32,
    start_index: u32,
    prim_count: u32,
    ib_size: u32,
    index_size: u32,
) -> bool {
    if active_stream_mask == 0
        || base_vertex < 0
        || num_vertices == 0
        || prim_count == 0
        || (index_size != 2 && index_size != 4)
    {
        return false;
    }
    let Some(req_ib_bytes) = (prim_count as u64)
        .checked_mul(3)
        .and_then(|idx| idx.checked_add(start_index as u64))
        .and_then(|tot| tot.checked_mul(index_size as u64))
    else {
        return false;
    };
    if req_ib_bytes > ib_size as u64 {
        return false;
    }
    let Some(declared_vertex_end) = (base_vertex as i64)
        .checked_add(min_vertex as i64)
        .and_then(|v| v.checked_add(num_vertices as i64))
    else {
        return false;
    };
    if declared_vertex_end <= 0 {
        return false;
    }
    let mut mask = active_stream_mask;
    while mask != 0 {
        let s = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        let st = streams[s];
        if !st.bound || st.vb_size == 0 || st.stride == 0 || (st.stride & 3) != 0 || (st.offset & 3) != 0 {
            return false;
        }
        let Some(req_vb_bytes) = declared_vertex_end
            .checked_mul(st.stride as i64)
            .and_then(|n| n.checked_add(st.offset as i64))
        else {
            return false;
        };
        if req_vb_bytes > st.vb_size as i64 {
            return false;
        }
    }
    true
}

/// Computes the minimum `vb_size` (rounded up to a 16-byte boundary, capped at
/// `MAX_PADDED_STREAM_BYTES`) required for `stream_idx` to pass Remix Plus v2's
/// `vertexRange` check for `(first_vertex, vertex_count)`.
pub fn required_stream_bytes_for_range(
    elements: &[CheckedDeclElement],
    texcoord_index: u8,
    stream_idx: u8,
    stream: BoundStreamInfo,
    first_vertex: i64,
    vertex_count: u32,
    ignore_color0: bool,
) -> Option<u32> {
    if !stream.bound || vertex_count == 0 {
        return Some(stream.vb_size);
    }
    let stride = stream.stride as i64;
    let first = stride.checked_mul(first_vertex)?.checked_add(stream.offset as i64)?;
    if first < 0 {
        return None;
    }
    let vc_minus_1 = (vertex_count - 1) as i64;
    let mut required = stream.vb_size as i64;
    for el in elements {
        if el.stream != stream_idx || !is_checked_rtx_usage(el.usage, el.usage_index, texcoord_index)
        {
            continue;
        }
        if ignore_color0 && el.usage == D3DDECLUSAGE_COLOR && el.usage_index == 0 {
            continue;
        }
        let span = vc_minus_1
            .checked_mul(stride)?
            .checked_add(el.offset as i64)?
            .checked_add(el.elem_size as i64)?;
        if span > u32::MAX as i64 {
            return None;
        }
        let end = first.checked_add(span)?;
        if end > required {
            required = end;
        }
    }
    let aligned = required.checked_add(15)? & !15;
    if aligned < 0 || aligned > MAX_PADDED_STREAM_BYTES as i64 {
        return None;
    }
    Some(aligned as u32)
}

/// Computes the largest non-negative vertex index `v` such that every checked bound stream
/// satisfies `offset + v * stride + elem.offset + elem.size <= vb_size`.
/// Returns `None` if any checked bound stream cannot hold even vertex `0`.
pub fn max_valid_vertex_index(
    elements: &[CheckedDeclElement],
    texcoord_index: u8,
    streams: &[BoundStreamInfo; 16],
    ignore_color0: bool,
) -> Option<i64> {
    let mut limit = i64::MAX;
    for el in elements {
        if el.stream >= 16 || !is_checked_rtx_usage(el.usage, el.usage_index, texcoord_index) {
            continue;
        }
        if ignore_color0 && el.usage == D3DDECLUSAGE_COLOR && el.usage_index == 0 {
            continue;
        }
        let s = streams[el.stream as usize];
        if !s.bound {
            continue;
        }
        let elem_end = (s.offset as i64) + (el.offset as i64) + (el.elem_size as i64);
        if elem_end > s.vb_size as i64 {
            return None;
        }
        if s.stride > 0 {
            let cap_by_size = ((s.vb_size as i64) - elem_end) / (s.stride as i64);
            let cap_by_span = ((u32::MAX as i64) - (el.offset as i64) - (el.elem_size as i64))
                / (s.stride as i64);
            limit = limit.min(cap_by_size).min(cap_by_span);
        }
    }
    Some(limit)
}

/// Clamps `prim_count` for an indexed draw so `[start_index .. start_index + index_count)` fits
/// strictly inside an index buffer of `ib_size` bytes (`elem_bytes` = 2 for INDEX16, 4 for INDEX32).
#[inline]
pub fn clamp_indexed_primitives_to_ib(
    prim_type: u32,
    start_index: u32,
    prim_count: u32,
    ib_size: u32,
    elem_bytes: u32,
) -> u32 {
    if prim_count == 0 || elem_bytes == 0 {
        return 0;
    }
    let total_indices = ib_size / elem_bytes;
    if start_index >= total_indices {
        return 0;
    }
    let avail = total_indices - start_index;
    let max_prims = match prim_type {
        D3DPT_POINTLIST => avail,
        D3DPT_LINELIST => avail / 2,
        D3DPT_LINESTRIP => avail.saturating_sub(1),
        D3DPT_TRIANGLELIST => avail / 3,
        D3DPT_TRIANGLESTRIP | D3DPT_TRIANGLEFAN => avail.saturating_sub(2),
        _ => return 0,
    };
    prim_count.min(max_prims)
}

/// Validates and, if out-of-bounds against `max_valid_vertex_idx`, tightens the caller's declared
/// `(min_vertex, num_vertices)` to stay strictly within bound vertex buffer capacity while
/// covering the verified index slice `[slice_min ..= slice_max]` (when available).
/// Returns `(safe_min_vertex, safe_num_vertices, modified)`.
#[inline]
pub fn sanitize_declared_vertex_range(
    base_vertex: i32,
    min_vertex: u32,
    num_vertices: u32,
    max_valid_vertex: i64,
    verified_slice: Option<(u32, u32)>,
) -> (u32, u32, bool) {
    if num_vertices == 0 {
        return (min_vertex, num_vertices, false);
    }
    let first = (base_vertex as i64).saturating_add(min_vertex as i64);
    let last = first.saturating_add((num_vertices - 1) as i64);
    let declared_in_bounds = first >= 0 && last <= max_valid_vertex;
    if declared_in_bounds {
        return (min_vertex, num_vertices, false);
    }
    if let Some((s_min, s_max)) = verified_slice {
        let s_first = (base_vertex as i64).saturating_add(s_min as i64);
        let s_last = (base_vertex as i64).saturating_add(s_max as i64);
        if s_first >= 0 && s_last <= max_valid_vertex {
            let count = s_max.saturating_sub(s_min).saturating_add(1);
            return (s_min, count, s_min != min_vertex || count != num_vertices);
        }
    }
    let clamped_min = if first < 0 {
        (-(base_vertex as i64)).max(0).min(u32::MAX as i64) as u32
    } else {
        min_vertex
    };
    let clamped_first = (base_vertex as i64).saturating_add(clamped_min as i64);
    if clamped_first > max_valid_vertex {
        return (min_vertex, num_vertices, false);
    }
    let max_count = (max_valid_vertex - clamped_first)
        .saturating_add(1)
        .min(u32::MAX as i64) as u32;
    let clamped_count = num_vertices.min(max_count).max(1);
    (
        clamped_min,
        clamped_count,
        clamped_min != min_vertex || clamped_count != num_vertices,
    )
}

/// Clamps `prim_count` for a non-indexed `DrawPrimitive` so the final vertex index
/// (`start_vertex + vertex_count - 1`) is `<= max_vertex_idx`.
pub fn max_valid_non_indexed_primitives(
    prim_type: u32,
    start_vertex: u32,
    prim_count: u32,
    max_vertex_idx: i64,
) -> u32 {
    if prim_count == 0 || max_vertex_idx < start_vertex as i64 {
        return 0;
    }
    let avail_verts = (max_vertex_idx - start_vertex as i64).saturating_add(1);
    let max_prims: i64 = match prim_type {
        D3DPT_POINTLIST => avail_verts,
        D3DPT_LINELIST => avail_verts / 2,
        D3DPT_LINESTRIP => (avail_verts - 1).max(0),
        D3DPT_TRIANGLELIST => avail_verts / 3,
        D3DPT_TRIANGLESTRIP | D3DPT_TRIANGLEFAN => (avail_verts - 2).max(0),
        _ => return 0,
    };
    (max_prims.min(prim_count as i64).max(0)) as u32
}

/// Scans a 16-bit index slice for `(min_index, max_index)`.
#[inline]
pub fn scan_indices_u16(indices: &[u16]) -> Option<(u32, u32)> {
    if indices.is_empty() {
        return None;
    }
    let mut mn = u16::MAX;
    let mut mx = 0u16;
    for &idx in indices {
        if idx < mn {
            mn = idx;
        }
        if idx > mx {
            mx = idx;
        }
    }
    Some((mn as u32, mx as u32))
}

/// Scans a 32-bit index slice for `(min_index, max_index)`.
#[inline]
pub fn scan_indices_u32(indices: &[u32]) -> Option<(u32, u32)> {
    if indices.is_empty() {
        return None;
    }
    let mut mn = u32::MAX;
    let mut mx = 0u32;
    for &idx in indices {
        if idx < mn {
            mn = idx;
        }
        if idx > mx {
            mx = idx;
        }
    }
    Some((mn, mx))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SanitizedIndicesU16 {
    pub prim_type: u32,
    pub prim_count: u32,
    pub min_index: u32,
    pub max_index: u32,
    pub dropped_triangles: u32,
    pub indices: Vec<u16>,
}

/// Filters a 16-bit triangle index slice (`TRIANGLELIST`, `TRIANGLESTRIP`, or `TRIANGLEFAN`)
/// into a compact `D3DPT_TRIANGLELIST` keeping 100% of triangles whose 3 indices all lie
/// within `[min_allowed, max_allowed]`, preserving winding order and dropping out-of-range
/// or degenerate strip triangles.
pub fn sanitize_indices_u16(
    prim_type: u32,
    src: &[u16],
    min_allowed: i64,
    max_allowed: i64,
) -> Option<SanitizedIndicesU16> {
    if max_allowed < min_allowed || max_allowed < 0 || min_allowed > u16::MAX as i64 {
        return Some(SanitizedIndicesU16 {
            prim_type: D3DPT_TRIANGLELIST,
            prim_count: 0,
            min_index: 0,
            max_index: 0,
            dropped_triangles: 0,
            indices: Vec::new(),
        });
    }
    let lo = min_allowed.max(0) as u16;
    let hi = max_allowed.min(u16::MAX as i64) as u16;
    let in_range = |v: u16| v >= lo && v <= hi;

    let cap = match prim_type {
        D3DPT_TRIANGLELIST => (src.len() / 3) * 3,
        D3DPT_TRIANGLESTRIP | D3DPT_TRIANGLEFAN => src.len().saturating_sub(2) * 3,
        _ => return None,
    };
    let mut out = Vec::<u16>::with_capacity(cap);
    let mut mn = u16::MAX;
    let mut mx = 0u16;
    let mut dropped = 0u32;

    let mut push_tri = |a: u16, b: u16, c: u16| {
        if in_range(a) && in_range(b) && in_range(c) {
            out.push(a);
            out.push(b);
            out.push(c);
            mn = mn.min(a).min(b).min(c);
            mx = mx.max(a).max(b).max(c);
        } else {
            dropped += 1;
        }
    };

    match prim_type {
        D3DPT_TRIANGLELIST => {
            let tri_count = src.len() / 3;
            for t in 0..tri_count {
                let base = t * 3;
                push_tri(src[base], src[base + 1], src[base + 2]);
            }
        }
        D3DPT_TRIANGLESTRIP => {
            if src.len() >= 3 {
                let tri_count = src.len() - 2;
                for i in 0..tri_count {
                    let (a, b, c) = if (i & 1) == 0 {
                        (src[i], src[i + 1], src[i + 2])
                    } else {
                        (src[i], src[i + 2], src[i + 1])
                    };
                    if a == b || b == c || a == c {
                        continue;
                    }
                    push_tri(a, b, c);
                }
            }
        }
        D3DPT_TRIANGLEFAN => {
            if src.len() >= 3 {
                let hub = src[0];
                for i in 1..src.len() - 1 {
                    push_tri(hub, src[i], src[i + 1]);
                }
            }
        }
        _ => return None,
    }

    let prim_count = (out.len() / 3) as u32;
    Some(SanitizedIndicesU16 {
        prim_type: D3DPT_TRIANGLELIST,
        prim_count,
        min_index: if prim_count > 0 { mn as u32 } else { 0 },
        max_index: if prim_count > 0 { mx as u32 } else { 0 },
        dropped_triangles: dropped,
        indices: out,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SanitizedIndicesU32 {
    pub prim_type: u32,
    pub prim_count: u32,
    pub min_index: u32,
    pub max_index: u32,
    pub dropped_triangles: u32,
    pub indices: Vec<u32>,
}

/// Filters a 32-bit triangle index slice into a compact `D3DPT_TRIANGLELIST` keeping 100% of
/// in-range triangles (`[min_allowed, max_allowed]`).
pub fn sanitize_indices_u32(
    prim_type: u32,
    src: &[u32],
    min_allowed: i64,
    max_allowed: i64,
) -> Option<SanitizedIndicesU32> {
    if max_allowed < min_allowed || max_allowed < 0 || min_allowed > u32::MAX as i64 {
        return Some(SanitizedIndicesU32 {
            prim_type: D3DPT_TRIANGLELIST,
            prim_count: 0,
            min_index: 0,
            max_index: 0,
            dropped_triangles: 0,
            indices: Vec::new(),
        });
    }
    let lo = min_allowed.max(0) as u32;
    let hi = max_allowed.min(u32::MAX as i64) as u32;
    let in_range = |v: u32| v >= lo && v <= hi;

    let cap = match prim_type {
        D3DPT_TRIANGLELIST => (src.len() / 3) * 3,
        D3DPT_TRIANGLESTRIP | D3DPT_TRIANGLEFAN => src.len().saturating_sub(2) * 3,
        _ => return None,
    };
    let mut out = Vec::<u32>::with_capacity(cap);
    let mut mn = u32::MAX;
    let mut mx = 0u32;
    let mut dropped = 0u32;

    let mut push_tri = |a: u32, b: u32, c: u32| {
        if in_range(a) && in_range(b) && in_range(c) {
            out.push(a);
            out.push(b);
            out.push(c);
            mn = mn.min(a).min(b).min(c);
            mx = mx.max(a).max(b).max(c);
        } else {
            dropped += 1;
        }
    };

    match prim_type {
        D3DPT_TRIANGLELIST => {
            let tri_count = src.len() / 3;
            for t in 0..tri_count {
                let base = t * 3;
                push_tri(src[base], src[base + 1], src[base + 2]);
            }
        }
        D3DPT_TRIANGLESTRIP => {
            if src.len() >= 3 {
                let tri_count = src.len() - 2;
                for i in 0..tri_count {
                    let (a, b, c) = if (i & 1) == 0 {
                        (src[i], src[i + 1], src[i + 2])
                    } else {
                        (src[i], src[i + 2], src[i + 1])
                    };
                    if a == b || b == c || a == c {
                        continue;
                    }
                    push_tri(a, b, c);
                }
            }
        }
        D3DPT_TRIANGLEFAN => {
            if src.len() >= 3 {
                let hub = src[0];
                for i in 1..src.len() - 1 {
                    push_tri(hub, src[i], src[i + 1]);
                }
            }
        }
        _ => return None,
    }

    let prim_count = (out.len() / 3) as u32;
    Some(SanitizedIndicesU32 {
        prim_type: D3DPT_TRIANGLELIST,
        prim_count,
        min_index: if prim_count > 0 { mn } else { 0 },
        max_index: if prim_count > 0 { mx } else { 0 },
        dropped_triangles: dropped,
        indices: out,
    })
}

/// Builds a copy of `raw` vertex declaration elements with `COLOR0` (`usage == 10, usage_index == 0`)
/// removed, preserving the terminating `D3DDECL_END` entry. Returns `None` if no `COLOR0` element
/// was present.
pub fn strip_color0_from_declaration(raw: &[D3DVERTEXELEMENT9]) -> Option<Vec<D3DVERTEXELEMENT9>> {
    let mut removed = false;
    let mut out = Vec::with_capacity(raw.len());
    for &el in raw {
        if el.stream == 0xFF || el.type_ == D3DDECLTYPE_UNUSED {
            out.push(el);
            break;
        }
        if el.usage == D3DDECLUSAGE_COLOR && el.usage_index == 0 {
            removed = true;
            continue;
        }
        out.push(el);
    }
    if removed {
        Some(out)
    } else {
        None
    }
}

/// V59 Option A: 2048-slot direct-mapped TLS cache for known-valid indexed draw signatures.
/// Eliminates repeated `Get*` bridge calls & `check_remix_v2_vertex_range` work on static meshes
/// while invalidating immediately on any IB/VB write version bump, stream offset/stride change,
/// `TCI0` change, or declaration change.
pub const FAST_PASS_CACHE_SLOTS: usize = 2048;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FastPassKey {
    pub decl: usize,
    pub tci0: u8,
    pub ib: usize,
    pub ib_ver: u32,
    pub vb0: usize,
    pub vb0_off: u32,
    pub vb0_stride: u32,
    pub vb0_ver: u32,
    pub vb1: usize,
    pub vb1_off: u32,
    pub vb1_stride: u32,
    pub vb1_ver: u32,
    pub prim_type: u32,
    pub base_vertex: i32,
    pub min_vertex: u32,
    pub num_vertices: u32,
    pub start_index: u32,
    pub prim_count: u32,
}

impl FastPassKey {
    #[inline]
    pub fn slot_index(&self) -> usize {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mix = |h: &mut u64, v: u64| {
            *h ^= v;
            *h = h.wrapping_mul(0x100_0000_01b3);
        };
        mix(&mut h, self.decl as u64);
        mix(&mut h, (self.tci0 as u64) | ((self.prim_type as u64) << 8));
        mix(&mut h, (self.ib as u64) ^ ((self.ib_ver as u64) << 32));
        mix(&mut h, (self.vb0 as u64) ^ ((self.vb0_ver as u64) << 32));
        mix(&mut h, (self.vb0_off as u64) | ((self.vb0_stride as u64) << 32));
        mix(&mut h, (self.vb1 as u64) ^ ((self.vb1_ver as u64) << 32));
        mix(&mut h, (self.vb1_off as u64) | ((self.vb1_stride as u64) << 32));
        mix(&mut h, (self.base_vertex as u32 as u64) | ((self.min_vertex as u64) << 32));
        mix(&mut h, (self.num_vertices as u64) | ((self.start_index as u64) << 32));
        mix(&mut h, self.prim_count as u64);
        h ^= h >> 33;
        (h as usize) & (FAST_PASS_CACHE_SLOTS - 1)
    }
}

#[derive(Clone, Copy)]
struct FastPassSlot {
    occupied: bool,
    generation: u32,
    key: FastPassKey,
}

impl FastPassSlot {
    const EMPTY: Self = Self {
        occupied: false,
        generation: 0,
        key: FastPassKey {
            decl: 0,
            tci0: 0,
            ib: 0,
            ib_ver: 0,
            vb0: 0,
            vb0_off: 0,
            vb0_stride: 0,
            vb0_ver: 0,
            vb1: 0,
            vb1_off: 0,
            vb1_stride: 0,
            vb1_ver: 0,
            prim_type: 0,
            base_vertex: 0,
            min_vertex: 0,
            num_vertices: 0,
            start_index: 0,
            prim_count: 0,
        },
    };
}

pub struct FastPassCache {
    slots: Box<[FastPassSlot; FAST_PASS_CACHE_SLOTS]>,
    generation: u32,
}

impl Default for FastPassCache {
    fn default() -> Self {
        Self::new()
    }
}

impl FastPassCache {
    pub fn new() -> Self {
        Self {
            slots: Box::new([FastPassSlot::EMPTY; FAST_PASS_CACHE_SLOTS]),
            generation: 1,
        }
    }

    #[inline]
    pub fn lookup(&self, key: &FastPassKey, global_gen: u32) -> bool {
        if self.generation != global_gen {
            return false;
        }
        let slot = &self.slots[key.slot_index()];
        slot.occupied && slot.generation == global_gen && slot.key == *key
    }

    #[inline]
    pub fn insert(&mut self, key: FastPassKey, global_gen: u32) {
        if self.generation != global_gen {
            self.generation = global_gen;
        }
        let idx = key.slot_index();
        self.slots[idx] = FastPassSlot {
            occupied: true,
            generation: global_gen,
            key,
        };
    }

    pub fn clear(&mut self) {
        for s in self.slots.iter_mut() {
            s.occupied = false;
        }
    }
}

/// Selects the least-recently-used mirror keys to evict from a bounded dynamic IB CPU mirror cache
/// so a new `needed_bytes` mirror fits within `budget_bytes`.
///
/// Each item in `entries` is `(ib_key, mirrored_bytes, last_touch_seq)`. `exclude_key` is never
/// selected. Returns `None` if `needed_bytes > budget_bytes` (cannot ever fit).
pub fn select_dynamic_ib_lru_victims(
    entries: &[(usize, usize, u64)],
    exclude_key: usize,
    current_total: usize,
    needed_bytes: usize,
    budget_bytes: usize,
) -> Option<Vec<usize>> {
    if needed_bytes > budget_bytes {
        return None;
    }
    if current_total.saturating_add(needed_bytes) <= budget_bytes {
        return Some(Vec::new());
    }
    let mut candidates: Vec<(usize, usize, u64)> = entries
        .iter()
        .copied()
        .filter(|&(k, bytes, _)| k != exclude_key && bytes > 0)
        .collect();
    candidates.sort_by_key(|&(_, _, touch)| touch);
    let mut total = current_total;
    let mut victims = Vec::new();
    for (k, bytes, _) in candidates {
        if total.saturating_add(needed_bytes) <= budget_bytes {
            break;
        }
        victims.push(k);
        total = total.saturating_sub(bytes);
    }
    Some(victims)
}
