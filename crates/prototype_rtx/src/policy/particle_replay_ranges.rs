use crate::ffi::d3d9::{
    BYTE, D3DDECLTYPE_D3DCOLOR, D3DDECLTYPE_DEC3N, D3DDECLTYPE_FLOAT1, D3DDECLTYPE_FLOAT16_2,
    D3DDECLTYPE_FLOAT16_4, D3DDECLTYPE_FLOAT2, D3DDECLTYPE_FLOAT3, D3DDECLTYPE_FLOAT4,
    D3DDECLTYPE_SHORT2, D3DDECLTYPE_SHORT2N, D3DDECLTYPE_SHORT4, D3DDECLTYPE_SHORT4N,
    D3DDECLTYPE_UBYTE4, D3DDECLTYPE_UBYTE4N, D3DDECLTYPE_UDEC3, D3DDECLTYPE_USHORT2N,
    D3DDECLTYPE_USHORT4N, D3DLOCK_DISCARD, D3DLOCK_READONLY, D3DPRIMITIVETYPE, D3DPT_LINELIST,
    D3DPT_LINESTRIP, D3DPT_POINTLIST, D3DPT_TRIANGLEFAN, D3DPT_TRIANGLELIST, D3DPT_TRIANGLESTRIP,
    DWORD, UINT,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParticleByteRange {
    pub begin: u64,
    pub end: u64,
}

#[inline]
pub fn particle_element_count(prim_type: D3DPRIMITIVETYPE, primitives: UINT) -> u64 {
    if primitives == 0 {
        return 0;
    }
    match prim_type {
        D3DPT_POINTLIST => primitives as u64,
        D3DPT_LINELIST => (primitives as u64) * 2,
        D3DPT_LINESTRIP => (primitives as u64) + 1,
        D3DPT_TRIANGLELIST => (primitives as u64) * 3,
        D3DPT_TRIANGLESTRIP | D3DPT_TRIANGLEFAN => (primitives as u64) + 2,
        _ => 0,
    }
}

#[inline]
pub fn particle_element_range(
    offset: UINT,
    first: i64,
    count: u64,
    stride: UINT,
    buffer_bytes: UINT,
    result: &mut ParticleByteRange,
) -> bool {
    *result = ParticleByteRange::default();
    if first < 0 || count == 0 || stride == 0 || offset > buffer_bytes {
        return false;
    }
    let available = ((buffer_bytes as u64) - (offset as u64)) / (stride as u64);
    let first_u = first as u64;
    if first_u > available || count > available - first_u {
        return false;
    }
    result.begin = (offset as u64) + first_u * (stride as u64);
    result.end = result.begin + count * (stride as u64);
    true
}

#[inline]
pub fn particle_write_touches(
    range: ParticleByteRange,
    offset: UINT,
    size: UINT,
    flags: DWORD,
) -> bool {
    if (flags & D3DLOCK_READONLY) != 0 {
        return false;
    }
    if (flags & D3DLOCK_DISCARD) != 0 {
        return true;
    }
    if range.begin >= range.end {
        return true;
    }
    let end = if size != 0 {
        (offset as u64) + (size as u64)
    } else {
        u64::MAX
    };
    (offset as u64) < range.end && range.begin < end
}

#[inline]
pub fn particle_declaration_type_bytes(decl_type: BYTE) -> u32 {
    match decl_type {
        D3DDECLTYPE_FLOAT1
        | D3DDECLTYPE_D3DCOLOR
        | D3DDECLTYPE_UBYTE4
        | D3DDECLTYPE_SHORT2
        | D3DDECLTYPE_UBYTE4N
        | D3DDECLTYPE_SHORT2N
        | D3DDECLTYPE_USHORT2N
        | D3DDECLTYPE_UDEC3
        | D3DDECLTYPE_DEC3N
        | D3DDECLTYPE_FLOAT16_2 => 4,
        D3DDECLTYPE_FLOAT2
        | D3DDECLTYPE_SHORT4
        | D3DDECLTYPE_SHORT4N
        | D3DDECLTYPE_USHORT4N
        | D3DDECLTYPE_FLOAT16_4 => 8,
        D3DDECLTYPE_FLOAT3 => 12,
        D3DDECLTYPE_FLOAT4 => 16,
        _ => 0,
    }
}
