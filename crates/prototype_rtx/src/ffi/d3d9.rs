#![allow(non_camel_case_types, non_snake_case, dead_code)]

use std::ffi::c_void;
use windows_sys::Win32::Foundation::{BOOL, HANDLE, HWND, RECT};

pub type HRESULT = i32;
pub type DWORD = u32;
pub type UINT = u32;
pub type INT = i32;
pub type ULONG = u32;
pub type BYTE = u8;
pub type WORD = u16;
pub type D3DCOLOR = u32;

pub const S_OK: HRESULT = 0;
pub const S_FALSE: HRESULT = 1;
pub const E_FAIL: HRESULT = 0x80004005u32 as i32;

#[inline]
pub const fn succeeded(hr: HRESULT) -> bool {
    hr >= 0
}

#[inline]
pub const fn failed(hr: HRESULT) -> bool {
    hr < 0
}

#[inline]
pub const fn make_fourcc(a: u8, b: u8, c: u8, d: u8) -> u32 {
    (a as u32) | ((b as u32) << 8) | ((c as u32) << 16) | ((d as u32) << 24)
}

#[inline]
pub const fn d3dcolor_argb(a: u32, r: u32, g: u32, b: u32) -> D3DCOLOR {
    ((a & 0xff) << 24) | ((r & 0xff) << 16) | ((g & 0xff) << 8) | (b & 0xff)
}

pub const D3D_SDK_VERSION: UINT = 32;

// D3DDEVTYPE
pub type D3DDEVTYPE = u32;
pub const D3DDEVTYPE_HAL: D3DDEVTYPE = 1;
pub const D3DDEVTYPE_REF: D3DDEVTYPE = 2;

// D3DCREATE
pub const D3DCREATE_FPU_PRESERVE: DWORD = 0x0000_0002;
pub const D3DCREATE_MULTITHREADED: DWORD = 0x0000_0004;
pub const D3DCREATE_HARDWARE_VERTEXPROCESSING: DWORD = 0x0000_0040;

// D3DFORMAT
pub type D3DFORMAT = u32;
pub const D3DFMT_UNKNOWN: D3DFORMAT = 0;
pub const D3DFMT_A8R8G8B8: D3DFORMAT = 21;
pub const D3DFMT_X8R8G8B8: D3DFORMAT = 22;
pub const D3DFMT_R5G6B5: D3DFORMAT = 23;
pub const D3DFMT_A1R5G5B5: D3DFORMAT = 25;
pub const D3DFMT_A4R4G4B4: D3DFORMAT = 26;
pub const D3DFMT_A8: D3DFORMAT = 28;
pub const D3DFMT_A8B8G8R8: D3DFORMAT = 32;
pub const D3DFMT_X8B8G8R8: D3DFORMAT = 33;
pub const D3DFMT_DXT1: D3DFORMAT = make_fourcc(b'D', b'X', b'T', b'1');
pub const D3DFMT_DXT2: D3DFORMAT = make_fourcc(b'D', b'X', b'T', b'2');
pub const D3DFMT_DXT3: D3DFORMAT = make_fourcc(b'D', b'X', b'T', b'3');
pub const D3DFMT_DXT4: D3DFORMAT = make_fourcc(b'D', b'X', b'T', b'4');
pub const D3DFMT_DXT5: D3DFORMAT = make_fourcc(b'D', b'X', b'T', b'5');
pub const D3DFMT_D24S8: D3DFORMAT = 75;
pub const D3DFMT_D16: D3DFORMAT = 80;
pub const D3DFMT_INDEX16: D3DFORMAT = 101;
pub const D3DFMT_INDEX32: D3DFORMAT = 102;
pub const D3DFMT_A16B16G16R16F: D3DFORMAT = 113;
pub const D3DFMT_R32F: D3DFORMAT = 114;

// D3DPOOL
pub type D3DPOOL = u32;
pub const D3DPOOL_DEFAULT: D3DPOOL = 0;
pub const D3DPOOL_MANAGED: D3DPOOL = 1;
pub const D3DPOOL_SYSTEMMEM: D3DPOOL = 2;

// D3DUSAGE
pub const D3DUSAGE_RENDERTARGET: DWORD = 0x0000_0001;
pub const D3DUSAGE_DEPTHSTENCIL: DWORD = 0x0000_0002;
pub const D3DUSAGE_WRITEONLY: DWORD = 0x0000_0008;
pub const D3DUSAGE_DYNAMIC: DWORD = 0x0000_0200;
pub const D3DUSAGE_QUERY_VERTEXTEXTURE: DWORD = 0x0010_0000;

// D3DLOCK
pub const D3DLOCK_READONLY: DWORD = 0x0000_0010;
pub const D3DLOCK_NOOVERWRITE: DWORD = 0x0000_1000;
pub const D3DLOCK_DISCARD: DWORD = 0x0000_2000;

// D3DRESOURCETYPE
pub type D3DRESOURCETYPE = u32;
pub const D3DRTYPE_SURFACE: D3DRESOURCETYPE = 1;
pub const D3DRTYPE_VOLUME: D3DRESOURCETYPE = 2;
pub const D3DRTYPE_TEXTURE: D3DRESOURCETYPE = 3;
pub const D3DRTYPE_VOLUMETEXTURE: D3DRESOURCETYPE = 4;
pub const D3DRTYPE_CUBETEXTURE: D3DRESOURCETYPE = 5;
pub const D3DRTYPE_VERTEXBUFFER: D3DRESOURCETYPE = 6;
pub const D3DRTYPE_INDEXBUFFER: D3DRESOURCETYPE = 7;

// D3DMULTISAMPLE_TYPE
pub type D3DMULTISAMPLE_TYPE = u32;
pub const D3DMULTISAMPLE_NONE: D3DMULTISAMPLE_TYPE = 0;

// D3DSWAPEFFECT
pub type D3DSWAPEFFECT = u32;
pub const D3DSWAPEFFECT_DISCARD: D3DSWAPEFFECT = 1;
pub const D3DPRESENT_INTERVAL_IMMEDIATE: DWORD = 0x8000_0000;

// D3DBACKBUFFER_TYPE
pub type D3DBACKBUFFER_TYPE = u32;
pub const D3DBACKBUFFER_TYPE_MONO: D3DBACKBUFFER_TYPE = 0;

// D3DPRIMITIVETYPE
pub type D3DPRIMITIVETYPE = u32;
pub const D3DPT_POINTLIST: D3DPRIMITIVETYPE = 1;
pub const D3DPT_LINELIST: D3DPRIMITIVETYPE = 2;
pub const D3DPT_LINESTRIP: D3DPRIMITIVETYPE = 3;
pub const D3DPT_TRIANGLELIST: D3DPRIMITIVETYPE = 4;
pub const D3DPT_TRIANGLESTRIP: D3DPRIMITIVETYPE = 5;
pub const D3DPT_TRIANGLEFAN: D3DPRIMITIVETYPE = 6;
pub const D3DPT_FORCE_DWORD: D3DPRIMITIVETYPE = 0x7fff_ffff;

// D3DTRANSFORMSTATETYPE
pub type D3DTRANSFORMSTATETYPE = u32;
pub const D3DTS_VIEW: D3DTRANSFORMSTATETYPE = 2;
pub const D3DTS_PROJECTION: D3DTRANSFORMSTATETYPE = 3;
pub const D3DTS_TEXTURE0: D3DTRANSFORMSTATETYPE = 16;
pub const D3DTS_WORLD: D3DTRANSFORMSTATETYPE = 256;

// D3DRENDERSTATETYPE
pub type D3DRENDERSTATETYPE = u32;
pub const D3DRS_ZENABLE: D3DRENDERSTATETYPE = 7;
pub const D3DRS_ZWRITEENABLE: D3DRENDERSTATETYPE = 14;
pub const D3DRS_ALPHATESTENABLE: D3DRENDERSTATETYPE = 15;
pub const D3DRS_SRCBLEND: D3DRENDERSTATETYPE = 19;
pub const D3DRS_DESTBLEND: D3DRENDERSTATETYPE = 20;
pub const D3DRS_CULLMODE: D3DRENDERSTATETYPE = 22;
pub const D3DRS_ZFUNC: D3DRENDERSTATETYPE = 23;
pub const D3DRS_ALPHAREF: D3DRENDERSTATETYPE = 24;
pub const D3DRS_ALPHAFUNC: D3DRENDERSTATETYPE = 25;
pub const D3DRS_ALPHABLENDENABLE: D3DRENDERSTATETYPE = 27;
pub const D3DRS_FOGENABLE: D3DRENDERSTATETYPE = 28;
pub const D3DRS_FOGCOLOR: D3DRENDERSTATETYPE = 34;
pub const D3DRS_FOGTABLEMODE: D3DRENDERSTATETYPE = 35;
pub const D3DRS_FOGSTART: D3DRENDERSTATETYPE = 36;
pub const D3DRS_FOGEND: D3DRENDERSTATETYPE = 37;
pub const D3DRS_FOGDENSITY: D3DRENDERSTATETYPE = 38;
pub const D3DRS_STENCILENABLE: D3DRENDERSTATETYPE = 52;
pub const D3DRS_STENCILFAIL: D3DRENDERSTATETYPE = 53;
pub const D3DRS_STENCILZFAIL: D3DRENDERSTATETYPE = 54;
pub const D3DRS_STENCILPASS: D3DRENDERSTATETYPE = 55;
pub const D3DRS_STENCILFUNC: D3DRENDERSTATETYPE = 56;
pub const D3DRS_STENCILREF: D3DRENDERSTATETYPE = 57;
pub const D3DRS_TEXTUREFACTOR: D3DRENDERSTATETYPE = 60;
pub const D3DRS_LIGHTING: D3DRENDERSTATETYPE = 137;
pub const D3DRS_FOGVERTEXMODE: D3DRENDERSTATETYPE = 140;
pub const D3DRS_COLORVERTEX: D3DRENDERSTATETYPE = 141;
pub const D3DRS_DIFFUSEMATERIALSOURCE: D3DRENDERSTATETYPE = 145;
pub const D3DRS_CLIPPLANEENABLE: D3DRENDERSTATETYPE = 152;
pub const D3DRS_COLORWRITEENABLE: D3DRENDERSTATETYPE = 168;
pub const D3DRS_BLENDOP: D3DRENDERSTATETYPE = 171;
pub const D3DRS_SCISSORTESTENABLE: D3DRENDERSTATETYPE = 174;
pub const D3DRS_SLOPESCALEDEPTHBIAS: D3DRENDERSTATETYPE = 175;
pub const D3DRS_DEPTHBIAS: D3DRENDERSTATETYPE = 195;
pub const D3DRS_SEPARATEALPHABLENDENABLE: D3DRENDERSTATETYPE = 206;

// D3DZBUFFERTYPE
pub const D3DZB_FALSE: DWORD = 0;
pub const D3DZB_TRUE: DWORD = 1;

// D3DCULL
pub const D3DCULL_NONE: DWORD = 1;

// D3DCMPFUNC
pub const D3DCMP_LESS: DWORD = 2;
pub const D3DCMP_EQUAL: DWORD = 3;
pub const D3DCMP_LESSEQUAL: DWORD = 4;
pub const D3DCMP_GREATER: DWORD = 5;
pub const D3DCMP_GREATEREQUAL: DWORD = 7;
pub const D3DCMP_ALWAYS: DWORD = 8;

// D3DSTENCILOP
pub const D3DSTENCILOP_KEEP: DWORD = 1;
pub const D3DSTENCILOP_REPLACE: DWORD = 3;

// D3DBLEND
pub const D3DBLEND_ZERO: DWORD = 1;
pub const D3DBLEND_ONE: DWORD = 2;
pub const D3DBLEND_SRCALPHA: DWORD = 5;
pub const D3DBLEND_INVSRCALPHA: DWORD = 6;

// D3DBLENDOP
pub const D3DBLENDOP_ADD: DWORD = 1;
pub const D3DBLENDOP_SUBTRACT: DWORD = 2;

// D3DMATERIALCOLORSOURCE
pub const D3DMCS_COLOR1: DWORD = 1;

// D3DTEXTURESTAGESTATETYPE
pub type D3DTEXTURESTAGESTATETYPE = u32;
pub const D3DTSS_COLOROP: D3DTEXTURESTAGESTATETYPE = 1;
pub const D3DTSS_COLORARG1: D3DTEXTURESTAGESTATETYPE = 2;
pub const D3DTSS_COLORARG2: D3DTEXTURESTAGESTATETYPE = 3;
pub const D3DTSS_ALPHAOP: D3DTEXTURESTAGESTATETYPE = 4;
pub const D3DTSS_ALPHAARG1: D3DTEXTURESTAGESTATETYPE = 5;
pub const D3DTSS_ALPHAARG2: D3DTEXTURESTAGESTATETYPE = 6;
pub const D3DTSS_TEXCOORDINDEX: D3DTEXTURESTAGESTATETYPE = 11;
pub const D3DTSS_TEXTURETRANSFORMFLAGS: D3DTEXTURESTAGESTATETYPE = 24;

// D3DTEXTUREOP
pub const D3DTOP_DISABLE: DWORD = 1;
pub const D3DTOP_SELECTARG1: DWORD = 2;
pub const D3DTOP_SELECTARG2: DWORD = 3;
pub const D3DTOP_MODULATE: DWORD = 4;

// D3DTA
pub const D3DTA_DIFFUSE: DWORD = 0;
pub const D3DTA_CURRENT: DWORD = 1;
pub const D3DTA_TEXTURE: DWORD = 2;
pub const D3DTA_TFACTOR: DWORD = 3;
pub const D3DTA_ALPHAREPLICATE: DWORD = 0x20;

// D3DTEXTURETRANSFORMFLAGS
pub const D3DTTFF_DISABLE: DWORD = 0;
pub const D3DTTFF_COUNT2: DWORD = 2;
pub const D3DTTFF_COUNT3: DWORD = 3;
pub const D3DTTFF_PROJECTED: DWORD = 256;

// D3DSAMPLERSTATETYPE
pub type D3DSAMPLERSTATETYPE = u32;
pub const D3DSAMP_ADDRESSU: D3DSAMPLERSTATETYPE = 1;
pub const D3DSAMP_ADDRESSV: D3DSAMPLERSTATETYPE = 2;
pub const D3DSAMP_ADDRESSW: D3DSAMPLERSTATETYPE = 3;
pub const D3DSAMP_BORDERCOLOR: D3DSAMPLERSTATETYPE = 4;
pub const D3DSAMP_MAGFILTER: D3DSAMPLERSTATETYPE = 5;
pub const D3DSAMP_MINFILTER: D3DSAMPLERSTATETYPE = 6;
pub const D3DSAMP_MIPFILTER: D3DSAMPLERSTATETYPE = 7;
pub const D3DSAMP_MIPMAPLODBIAS: D3DSAMPLERSTATETYPE = 8;
pub const D3DSAMP_MAXMIPLEVEL: D3DSAMPLERSTATETYPE = 9;
pub const D3DSAMP_MAXANISOTROPY: D3DSAMPLERSTATETYPE = 10;
pub const D3DSAMP_SRGBTEXTURE: D3DSAMPLERSTATETYPE = 11;

pub const D3DDMAPSAMPLER: DWORD = 256;
pub const D3DVERTEXTEXTURESAMPLER0: DWORD = D3DDMAPSAMPLER + 1;

// D3DTEXTUREADDRESS
pub const D3DTADDRESS_WRAP: DWORD = 1;
pub const D3DTADDRESS_CLAMP: DWORD = 3;

// D3DTEXTUREFILTERTYPE
pub type D3DTEXTUREFILTERTYPE = u32;
pub const D3DTEXF_NONE: D3DTEXTUREFILTERTYPE = 0;
pub const D3DTEXF_POINT: D3DTEXTUREFILTERTYPE = 1;
pub const D3DTEXF_LINEAR: D3DTEXTUREFILTERTYPE = 2;

// D3DPTFILTERCAPS
pub const D3DPTFILTERCAPS_MINFLINEAR: DWORD = 0x0000_0200;
pub const D3DPTFILTERCAPS_MAGFLINEAR: DWORD = 0x0200_0000;

// D3DCLEAR
pub const D3DCLEAR_TARGET: DWORD = 1;
pub const D3DCLEAR_ZBUFFER: DWORD = 2;
pub const D3DCLEAR_STENCIL: DWORD = 4;

// D3DSTATEBLOCKTYPE
pub type D3DSTATEBLOCKTYPE = u32;
pub const D3DSBT_ALL: D3DSTATEBLOCKTYPE = 1;

// D3DQUERYTYPE & issue flags
pub type D3DQUERYTYPE = u32;
pub const D3DQUERYTYPE_EVENT: D3DQUERYTYPE = 8;
pub const D3DQUERYTYPE_OCCLUSION: D3DQUERYTYPE = 9;
pub const D3DISSUE_END: DWORD = 1;
pub const D3DISSUE_BEGIN: DWORD = 2;
pub const D3DGETDATA_FLUSH: DWORD = 1;

// FVF
pub const D3DFVF_XYZ: DWORD = 0x002;
pub const D3DFVF_XYZRHW: DWORD = 0x004;
pub const D3DFVF_NORMAL: DWORD = 0x010;
pub const D3DFVF_DIFFUSE: DWORD = 0x040;
pub const D3DFVF_TEX1: DWORD = 0x100;

// Vertex declarations
pub const MAXD3DDECLLENGTH: usize = 64;
pub const D3DDECLMETHOD_DEFAULT: BYTE = 0;

pub const D3DDECLUSAGE_POSITION: BYTE = 0;
pub const D3DDECLUSAGE_NORMAL: BYTE = 3;
pub const D3DDECLUSAGE_TEXCOORD: BYTE = 5;
pub const D3DDECLUSAGE_POSITIONT: BYTE = 9;
pub const D3DDECLUSAGE_COLOR: BYTE = 10;

pub const D3DDECLTYPE_FLOAT1: BYTE = 0;
pub const D3DDECLTYPE_FLOAT2: BYTE = 1;
pub const D3DDECLTYPE_FLOAT3: BYTE = 2;
pub const D3DDECLTYPE_FLOAT4: BYTE = 3;
pub const D3DDECLTYPE_D3DCOLOR: BYTE = 4;
pub const D3DDECLTYPE_UBYTE4: BYTE = 5;
pub const D3DDECLTYPE_SHORT2: BYTE = 6;
pub const D3DDECLTYPE_SHORT4: BYTE = 7;
pub const D3DDECLTYPE_UBYTE4N: BYTE = 8;
pub const D3DDECLTYPE_SHORT2N: BYTE = 9;
pub const D3DDECLTYPE_SHORT4N: BYTE = 10;
pub const D3DDECLTYPE_USHORT2N: BYTE = 11;
pub const D3DDECLTYPE_USHORT4N: BYTE = 12;
pub const D3DDECLTYPE_UDEC3: BYTE = 13;
pub const D3DDECLTYPE_DEC3N: BYTE = 14;
pub const D3DDECLTYPE_FLOAT16_2: BYTE = 15;
pub const D3DDECLTYPE_FLOAT16_4: BYTE = 16;
pub const D3DDECLTYPE_UNUSED: BYTE = 17;

// Shader token constants
pub const D3DSI_OPCODE_MASK: DWORD = 0x0000_FFFF;
pub const D3DSI_INSTLENGTH_MASK: DWORD = 0x0F00_0000;
pub const D3DSI_INSTLENGTH_SHIFT: u32 = 24;
pub const D3DSI_COMMENTSIZE_MASK: DWORD = 0x7FFF_0000;
pub const D3DSI_COMMENTSIZE_SHIFT: u32 = 16;

pub const D3DSIO_DCL: DWORD = 31;
pub const D3DSIO_TEX: DWORD = 66;
pub const D3DSIO_TEXLDD: DWORD = 93;
pub const D3DSIO_TEXLDL: DWORD = 95;
pub const D3DSIO_COMMENT: DWORD = 0xFFFE;
pub const D3DSIO_END: DWORD = 0xFFFF;

pub const D3DSP_DCL_USAGE_MASK: DWORD = 0x0000_000F;
pub const D3DSP_DCL_USAGEINDEX_SHIFT: u32 = 16;
pub const D3DSP_DCL_USAGEINDEX_MASK: DWORD = 0x000F_0000;

pub const D3DSP_REGNUM_MASK: DWORD = 0x0000_07FF;
pub const D3DSP_REGTYPE_SHIFT: u32 = 28;
pub const D3DSP_REGTYPE_SHIFT2: u32 = 8;
pub const D3DSP_REGTYPE_MASK: DWORD = 0x7000_0000;
pub const D3DSP_REGTYPE_MASK2: DWORD = 0x0000_1800;

pub const D3DSPR_INPUT: DWORD = 1;
pub const D3DSPR_OUTPUT: DWORD = 6;
pub const D3DSPR_SAMPLER: DWORD = 10;

pub const D3DSHADER_ADDRESSMODE_MASK: DWORD = 1 << 13;

#[inline]
pub const fn d3dps_version(major: u32, minor: u32) -> DWORD {
    0xFFFF_0000 | (major << 8) | minor
}

#[inline]
pub const fn d3dvs_version(major: u32, minor: u32) -> DWORD {
    0xFFFE_0000 | (major << 8) | minor
}

#[inline]
pub const fn d3dshader_version_major(ver: DWORD) -> u32 {
    (ver >> 8) & 0xFF
}

// Structures (all packed(4) on x86 in d3d9types.h/d3d9caps.h; all fields here are <=4 byte aligned)
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3DMATRIX {
    pub m: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3DVIEWPORT9 {
    pub x: DWORD,
    pub y: DWORD,
    pub width: DWORD,
    pub height: DWORD,
    pub min_z: f32,
    pub max_z: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct D3DRECT {
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3DCOLORVALUE {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3DMATERIAL9 {
    pub diffuse: D3DCOLORVALUE,
    pub ambient: D3DCOLORVALUE,
    pub specular: D3DCOLORVALUE,
    pub emissive: D3DCOLORVALUE,
    pub power: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct D3DVERTEXELEMENT9 {
    pub stream: WORD,
    pub offset: WORD,
    pub type_: BYTE,
    pub method: BYTE,
    pub usage: BYTE,
    pub usage_index: BYTE,
}

pub const D3DDECL_END: D3DVERTEXELEMENT9 = D3DVERTEXELEMENT9 {
    stream: 0xFF,
    offset: 0,
    type_: D3DDECLTYPE_UNUSED,
    method: 0,
    usage: 0,
    usage_index: 0,
};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3DSURFACE_DESC {
    pub format: D3DFORMAT,
    pub type_: D3DRESOURCETYPE,
    pub usage: DWORD,
    pub pool: D3DPOOL,
    pub multi_sample_type: D3DMULTISAMPLE_TYPE,
    pub multi_sample_quality: DWORD,
    pub width: UINT,
    pub height: UINT,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3DVOLUME_DESC {
    pub format: D3DFORMAT,
    pub type_: D3DRESOURCETYPE,
    pub usage: DWORD,
    pub pool: D3DPOOL,
    pub width: UINT,
    pub height: UINT,
    pub depth: UINT,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3DVERTEXBUFFER_DESC {
    pub format: D3DFORMAT,
    pub type_: D3DRESOURCETYPE,
    pub usage: DWORD,
    pub pool: D3DPOOL,
    pub size: UINT,
    pub fvf: DWORD,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3DINDEXBUFFER_DESC {
    pub format: D3DFORMAT,
    pub type_: D3DRESOURCETYPE,
    pub usage: DWORD,
    pub pool: D3DPOOL,
    pub size: UINT,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct D3DLOCKED_RECT {
    pub pitch: INT,
    pub p_bits: *mut c_void,
}

impl Default for D3DLOCKED_RECT {
    fn default() -> Self {
        Self {
            pitch: 0,
            p_bits: std::ptr::null_mut(),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct D3DLOCKED_BOX {
    pub row_pitch: INT,
    pub slice_pitch: INT,
    pub p_bits: *mut c_void,
}

impl Default for D3DLOCKED_BOX {
    fn default() -> Self {
        Self {
            row_pitch: 0,
            slice_pitch: 0,
            p_bits: std::ptr::null_mut(),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3DDISPLAYMODE {
    pub width: UINT,
    pub height: UINT,
    pub refresh_rate: UINT,
    pub format: D3DFORMAT,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3DDISPLAYMODEEX {
    pub size: UINT,
    pub width: UINT,
    pub height: UINT,
    pub refresh_rate: UINT,
    pub format: D3DFORMAT,
    pub scan_line_ordering: UINT,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComGuid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

// {02177241-69FC-400C-8FF1-93A44DF6861D}
pub const IID_IDIRECT3D9EX: ComGuid = ComGuid {
    data1: 0x0217_7241,
    data2: 0x69FC,
    data3: 0x400C,
    data4: [0x8F, 0xF1, 0x93, 0xA4, 0x4D, 0xF6, 0x86, 0x1D],
};

// {B18B10CE-2649-405A-870F-95F777D4313A}
pub const IID_IDIRECT3DDEVICE9EX: ComGuid = ComGuid {
    data1: 0xB18B_10CE,
    data2: 0x2649,
    data3: 0x405A,
    data4: [0x87, 0x0F, 0x95, 0xF7, 0x77, 0xD4, 0x31, 0x3A],
};

#[repr(C)]
pub struct IDirect3D9Ex {
    _private: [u8; 0],
}

#[repr(C)]
pub struct IDirect3DDevice9Ex {
    _private: [u8; 0],
}

#[inline]
pub unsafe fn com_query_interface(
    obj: *mut c_void,
    iid: &ComGuid,
) -> Option<*mut c_void> {
    if obj.is_null() {
        return None;
    }
    let qi: unsafe extern "system" fn(*mut c_void, *const ComGuid, *mut *mut c_void) -> HRESULT =
        std::mem::transmute(*com_vtable(obj).add(0));
    let mut out: *mut c_void = std::ptr::null_mut();
    let hr = qi(obj, iid as *const ComGuid, &mut out);
    if succeeded(hr) && !out.is_null() {
        Some(out)
    } else {
        None
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct D3DDEVICE_CREATION_PARAMETERS {
    pub adapter_ordinal: UINT,
    pub device_type: D3DDEVTYPE,
    pub h_focus_window: HWND,
    pub behavior_flags: DWORD,
}

impl Default for D3DDEVICE_CREATION_PARAMETERS {
    fn default() -> Self {
        Self {
            adapter_ordinal: 0,
            device_type: 0,
            h_focus_window: std::ptr::null_mut(),
            behavior_flags: 0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct D3DPRESENT_PARAMETERS {
    pub back_buffer_width: UINT,
    pub back_buffer_height: UINT,
    pub back_buffer_format: D3DFORMAT,
    pub back_buffer_count: UINT,
    pub multi_sample_type: D3DMULTISAMPLE_TYPE,
    pub multi_sample_quality: DWORD,
    pub swap_effect: D3DSWAPEFFECT,
    pub h_device_window: HWND,
    pub windowed: BOOL,
    pub enable_auto_depth_stencil: BOOL,
    pub auto_depth_stencil_format: D3DFORMAT,
    pub flags: DWORD,
    pub full_screen_refresh_rate_in_hz: UINT,
    pub presentation_interval: UINT,
}

impl Default for D3DPRESENT_PARAMETERS {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3DVSHADERCAPS2_0 {
    pub caps: DWORD,
    pub dynamic_flow_control_depth: INT,
    pub num_temps: INT,
    pub static_flow_control_depth: INT,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3DPSHADERCAPS2_0 {
    pub caps: DWORD,
    pub dynamic_flow_control_depth: INT,
    pub num_temps: INT,
    pub static_flow_control_depth: INT,
    pub num_instruction_slots: INT,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3DCAPS9 {
    pub device_type: D3DDEVTYPE,
    pub adapter_ordinal: UINT,
    pub caps: DWORD,
    pub caps2: DWORD,
    pub caps3: DWORD,
    pub presentation_intervals: DWORD,
    pub cursor_caps: DWORD,
    pub dev_caps: DWORD,
    pub primitive_misc_caps: DWORD,
    pub raster_caps: DWORD,
    pub z_cmp_caps: DWORD,
    pub src_blend_caps: DWORD,
    pub dest_blend_caps: DWORD,
    pub alpha_cmp_caps: DWORD,
    pub shade_caps: DWORD,
    pub texture_caps: DWORD,
    pub texture_filter_caps: DWORD,
    pub cube_texture_filter_caps: DWORD,
    pub volume_texture_filter_caps: DWORD,
    pub texture_address_caps: DWORD,
    pub volume_texture_address_caps: DWORD,
    pub line_caps: DWORD,
    pub max_texture_width: DWORD,
    pub max_texture_height: DWORD,
    pub max_volume_extent: DWORD,
    pub max_texture_repeat: DWORD,
    pub max_texture_aspect_ratio: DWORD,
    pub max_anisotropy: DWORD,
    pub max_vertex_w: f32,
    pub guard_band_left: f32,
    pub guard_band_top: f32,
    pub guard_band_right: f32,
    pub guard_band_bottom: f32,
    pub extents_adjust: f32,
    pub stencil_caps: DWORD,
    pub fvf_caps: DWORD,
    pub texture_op_caps: DWORD,
    pub max_texture_blend_stages: DWORD,
    pub max_simultaneous_textures: DWORD,
    pub vertex_processing_caps: DWORD,
    pub max_active_lights: DWORD,
    pub max_user_clip_planes: DWORD,
    pub max_vertex_blend_matrices: DWORD,
    pub max_vertex_blend_matrix_index: DWORD,
    pub max_point_size: f32,
    pub max_primitive_count: DWORD,
    pub max_vertex_index: DWORD,
    pub max_streams: DWORD,
    pub max_stream_stride: DWORD,
    pub vertex_shader_version: DWORD,
    pub max_vertex_shader_const: DWORD,
    pub pixel_shader_version: DWORD,
    pub pixel_shader_1x_max_value: f32,
    pub dev_caps2: DWORD,
    pub max_npatch_tessellation_level: f32,
    pub reserved5: DWORD,
    pub master_adapter_ordinal: UINT,
    pub adapter_ordinal_in_group: UINT,
    pub number_of_adapters_in_group: UINT,
    pub decl_types: DWORD,
    pub num_simultaneous_rts: DWORD,
    pub stretch_rect_filter_caps: DWORD,
    pub vs20_caps: D3DVSHADERCAPS2_0,
    pub ps20_caps: D3DPSHADERCAPS2_0,
    pub vertex_texture_filter_caps: DWORD,
    pub max_vshader_instructions_executed: DWORD,
    pub max_pshader_instructions_executed: DWORD,
    pub max_vertex_shader_30_instruction_slots: DWORD,
    pub max_pixel_shader_30_instruction_slots: DWORD,
}

const _: () = assert!(std::mem::size_of::<D3DCAPS9>() == 304);

// Opaque COM object markers (pointer-compatible with C++ IDirect3D* pointers)
#[repr(C)]
pub struct IUnknown {
    _private: [u8; 0],
}
#[repr(C)]
pub struct IDirect3D9 {
    _private: [u8; 0],
}
#[repr(C)]
pub struct IDirect3DDevice9 {
    _private: [u8; 0],
}
#[repr(C)]
pub struct IDirect3DResource9 {
    _private: [u8; 0],
}
#[repr(C)]
pub struct IDirect3DBaseTexture9 {
    _private: [u8; 0],
}
#[repr(C)]
pub struct IDirect3DTexture9 {
    _private: [u8; 0],
}
#[repr(C)]
pub struct IDirect3DVolumeTexture9 {
    _private: [u8; 0],
}
#[repr(C)]
pub struct IDirect3DSurface9 {
    _private: [u8; 0],
}
#[repr(C)]
pub struct IDirect3DVertexBuffer9 {
    _private: [u8; 0],
}
#[repr(C)]
pub struct IDirect3DIndexBuffer9 {
    _private: [u8; 0],
}
#[repr(C)]
pub struct IDirect3DVertexDeclaration9 {
    _private: [u8; 0],
}
#[repr(C)]
pub struct IDirect3DVertexShader9 {
    _private: [u8; 0],
}
#[repr(C)]
pub struct IDirect3DPixelShader9 {
    _private: [u8; 0],
}
#[repr(C)]
pub struct IDirect3DQuery9 {
    _private: [u8; 0],
}
#[repr(C)]
pub struct IDirect3DStateBlock9 {
    _private: [u8; 0],
}

#[inline]
pub unsafe fn com_vtable(obj: *mut c_void) -> *const *mut c_void {
    *(obj as *const *const *mut c_void)
}

#[inline]
pub unsafe fn com_add_ref<T>(obj: *mut T) -> ULONG {
    if obj.is_null() {
        return 0;
    }
    let f: extern "system" fn(*mut c_void) -> ULONG =
        std::mem::transmute(*com_vtable(obj.cast()).add(1));
    f(obj.cast())
}

#[inline]
pub unsafe fn com_release<T>(obj: *mut T) -> ULONG {
    if obj.is_null() {
        return 0;
    }
    let f: extern "system" fn(*mut c_void) -> ULONG =
        std::mem::transmute(*com_vtable(obj.cast()).add(2));
    f(obj.cast())
}

/// RAII owning pointer for raw COM interfaces (calls Release on Drop).
pub struct ComRef<T>(pub *mut T);

impl<T> ComRef<T> {
    #[inline]
    pub const fn null() -> Self {
        Self(std::ptr::null_mut())
    }

    #[inline]
    pub const fn from_raw(ptr: *mut T) -> Self {
        Self(ptr)
    }

    #[inline]
    pub fn as_ptr(&self) -> *mut T {
        self.0
    }

    #[inline]
    pub fn is_null(&self) -> bool {
        self.0.is_null()
    }

    #[inline]
    pub fn out_ptr(&mut self) -> *mut *mut T {
        self.reset();
        &mut self.0
    }

    #[inline]
    pub fn reset(&mut self) {
        if !self.0.is_null() {
            unsafe { com_release(self.0) };
            self.0 = std::ptr::null_mut();
        }
    }

    #[inline]
    pub fn into_raw(mut self) -> *mut T {
        let p = self.0;
        self.0 = std::ptr::null_mut();
        p
    }
}

impl<T> Default for ComRef<T> {
    fn default() -> Self {
        Self::null()
    }
}

impl<T> Drop for ComRef<T> {
    fn drop(&mut self) {
        self.reset();
    }
}

macro_rules! vcall {
    ($obj:expr, $slot:expr, ($($arg_ty:ty),*) -> $ret:ty $(, $arg:expr)*) => {{
        let raw = ($obj) as *mut c_void;
        let f: extern "system" fn(*mut c_void $(, $arg_ty)*) -> $ret =
            std::mem::transmute(*com_vtable(raw).add($slot));
        f(raw $(, $arg)*)
    }};
}

// Direct3DCreate9
extern "system" {
    pub fn Direct3DCreate9(sdk_version: UINT) -> *mut IDirect3D9;
}

// IDirect3D9 methods
pub unsafe fn d3d9_get_adapter_display_mode(
    d3d: *mut IDirect3D9,
    adapter: UINT,
    mode: *mut D3DDISPLAYMODE,
) -> HRESULT {
    vcall!(d3d, 8, (UINT, *mut D3DDISPLAYMODE) -> HRESULT, adapter, mode)
}

pub unsafe fn d3d9_check_device_format(
    d3d: *mut IDirect3D9,
    adapter: UINT,
    device_type: D3DDEVTYPE,
    adapter_format: D3DFORMAT,
    usage: DWORD,
    rtype: D3DRESOURCETYPE,
    check_format: D3DFORMAT,
) -> HRESULT {
    vcall!(
        d3d, 10,
        (UINT, D3DDEVTYPE, D3DFORMAT, DWORD, D3DRESOURCETYPE, D3DFORMAT) -> HRESULT,
        adapter, device_type, adapter_format, usage, rtype, check_format
    )
}

pub unsafe fn d3d9_create_device(
    d3d: *mut IDirect3D9,
    adapter: UINT,
    device_type: D3DDEVTYPE,
    focus_window: HWND,
    behavior_flags: DWORD,
    pp: *mut D3DPRESENT_PARAMETERS,
    out_dev: *mut *mut IDirect3DDevice9,
) -> HRESULT {
    vcall!(
        d3d, 16,
        (UINT, D3DDEVTYPE, HWND, DWORD, *mut D3DPRESENT_PARAMETERS, *mut *mut IDirect3DDevice9) -> HRESULT,
        adapter, device_type, focus_window, behavior_flags, pp, out_dev
    )
}

// IDirect3DDevice9 methods (exact verified vtable slots from d3d9.h)
pub unsafe fn dev_get_direct3d(dev: *mut IDirect3DDevice9, out: *mut *mut IDirect3D9) -> HRESULT {
    vcall!(dev, 6, (*mut *mut IDirect3D9) -> HRESULT, out)
}

pub unsafe fn dev_get_device_caps(dev: *mut IDirect3DDevice9, caps: *mut D3DCAPS9) -> HRESULT {
    vcall!(dev, 7, (*mut D3DCAPS9) -> HRESULT, caps)
}

pub unsafe fn dev_get_creation_parameters(
    dev: *mut IDirect3DDevice9,
    params: *mut D3DDEVICE_CREATION_PARAMETERS,
) -> HRESULT {
    vcall!(dev, 9, (*mut D3DDEVICE_CREATION_PARAMETERS) -> HRESULT, params)
}

pub unsafe fn dev_reset(dev: *mut IDirect3DDevice9, pp: *mut D3DPRESENT_PARAMETERS) -> HRESULT {
    vcall!(dev, 16, (*mut D3DPRESENT_PARAMETERS) -> HRESULT, pp)
}

pub unsafe fn dev_present(
    dev: *mut IDirect3DDevice9,
    src: *const RECT,
    dst: *const RECT,
    wnd: HWND,
    dirty: *const c_void,
) -> HRESULT {
    vcall!(dev, 17, (*const RECT, *const RECT, HWND, *const c_void) -> HRESULT, src, dst, wnd, dirty)
}

pub unsafe fn dev_get_back_buffer(
    dev: *mut IDirect3DDevice9,
    swap_chain: UINT,
    back_buffer: UINT,
    bb_type: D3DBACKBUFFER_TYPE,
    out: *mut *mut IDirect3DSurface9,
) -> HRESULT {
    vcall!(dev, 18, (UINT, UINT, D3DBACKBUFFER_TYPE, *mut *mut IDirect3DSurface9) -> HRESULT, swap_chain, back_buffer, bb_type, out)
}

pub unsafe fn dev_create_texture(
    dev: *mut IDirect3DDevice9,
    width: UINT,
    height: UINT,
    levels: UINT,
    usage: DWORD,
    format: D3DFORMAT,
    pool: D3DPOOL,
    out: *mut *mut IDirect3DTexture9,
    shared: *mut HANDLE,
) -> HRESULT {
    vcall!(
        dev, 23,
        (UINT, UINT, UINT, DWORD, D3DFORMAT, D3DPOOL, *mut *mut IDirect3DTexture9, *mut HANDLE) -> HRESULT,
        width, height, levels, usage, format, pool, out, shared
    )
}

pub unsafe fn dev_create_volume_texture(
    dev: *mut IDirect3DDevice9,
    width: UINT,
    height: UINT,
    depth: UINT,
    levels: UINT,
    usage: DWORD,
    format: D3DFORMAT,
    pool: D3DPOOL,
    out: *mut *mut IDirect3DVolumeTexture9,
    shared: *mut HANDLE,
) -> HRESULT {
    vcall!(
        dev, 24,
        (UINT, UINT, UINT, UINT, DWORD, D3DFORMAT, D3DPOOL, *mut *mut IDirect3DVolumeTexture9, *mut HANDLE) -> HRESULT,
        width, height, depth, levels, usage, format, pool, out, shared
    )
}

pub unsafe fn dev_create_vertex_buffer(
    dev: *mut IDirect3DDevice9,
    length: UINT,
    usage: DWORD,
    fvf: DWORD,
    pool: D3DPOOL,
    out: *mut *mut IDirect3DVertexBuffer9,
    shared: *mut HANDLE,
) -> HRESULT {
    vcall!(
        dev, 26,
        (UINT, DWORD, DWORD, D3DPOOL, *mut *mut IDirect3DVertexBuffer9, *mut HANDLE) -> HRESULT,
        length, usage, fvf, pool, out, shared
    )
}

pub unsafe fn dev_create_index_buffer(
    dev: *mut IDirect3DDevice9,
    length: UINT,
    usage: DWORD,
    format: D3DFORMAT,
    pool: D3DPOOL,
    out: *mut *mut IDirect3DIndexBuffer9,
    shared: *mut HANDLE,
) -> HRESULT {
    vcall!(
        dev, 27,
        (UINT, DWORD, D3DFORMAT, D3DPOOL, *mut *mut IDirect3DIndexBuffer9, *mut HANDLE) -> HRESULT,
        length, usage, format, pool, out, shared
    )
}

pub unsafe fn dev_create_render_target(
    dev: *mut IDirect3DDevice9,
    width: UINT,
    height: UINT,
    format: D3DFORMAT,
    multi_sample: D3DMULTISAMPLE_TYPE,
    quality: DWORD,
    lockable: BOOL,
    out: *mut *mut IDirect3DSurface9,
    shared: *mut HANDLE,
) -> HRESULT {
    vcall!(
        dev, 28,
        (UINT, UINT, D3DFORMAT, D3DMULTISAMPLE_TYPE, DWORD, BOOL, *mut *mut IDirect3DSurface9, *mut HANDLE) -> HRESULT,
        width, height, format, multi_sample, quality, lockable, out, shared
    )
}

pub unsafe fn dev_create_depth_stencil_surface(
    dev: *mut IDirect3DDevice9,
    width: UINT,
    height: UINT,
    format: D3DFORMAT,
    multi_sample: D3DMULTISAMPLE_TYPE,
    quality: DWORD,
    discard: BOOL,
    out: *mut *mut IDirect3DSurface9,
    shared: *mut HANDLE,
) -> HRESULT {
    vcall!(
        dev, 29,
        (UINT, UINT, D3DFORMAT, D3DMULTISAMPLE_TYPE, DWORD, BOOL, *mut *mut IDirect3DSurface9, *mut HANDLE) -> HRESULT,
        width, height, format, multi_sample, quality, discard, out, shared
    )
}

pub unsafe fn dev_get_render_target_data(
    dev: *mut IDirect3DDevice9,
    rt: *mut IDirect3DSurface9,
    dst: *mut IDirect3DSurface9,
) -> HRESULT {
    vcall!(dev, 32, (*mut IDirect3DSurface9, *mut IDirect3DSurface9) -> HRESULT, rt, dst)
}

pub unsafe fn dev_create_offscreen_plain_surface(
    dev: *mut IDirect3DDevice9,
    width: UINT,
    height: UINT,
    format: D3DFORMAT,
    pool: D3DPOOL,
    out: *mut *mut IDirect3DSurface9,
    shared: *mut HANDLE,
) -> HRESULT {
    vcall!(
        dev, 36,
        (UINT, UINT, D3DFORMAT, D3DPOOL, *mut *mut IDirect3DSurface9, *mut HANDLE) -> HRESULT,
        width, height, format, pool, out, shared
    )
}

pub unsafe fn dev_set_render_target(
    dev: *mut IDirect3DDevice9,
    index: DWORD,
    surface: *mut IDirect3DSurface9,
) -> HRESULT {
    vcall!(dev, 37, (DWORD, *mut IDirect3DSurface9) -> HRESULT, index, surface)
}

pub unsafe fn dev_get_render_target(
    dev: *mut IDirect3DDevice9,
    index: DWORD,
    out: *mut *mut IDirect3DSurface9,
) -> HRESULT {
    vcall!(dev, 38, (DWORD, *mut *mut IDirect3DSurface9) -> HRESULT, index, out)
}

pub unsafe fn dev_set_depth_stencil_surface(
    dev: *mut IDirect3DDevice9,
    surface: *mut IDirect3DSurface9,
) -> HRESULT {
    vcall!(dev, 39, (*mut IDirect3DSurface9) -> HRESULT, surface)
}

pub unsafe fn dev_get_depth_stencil_surface(
    dev: *mut IDirect3DDevice9,
    out: *mut *mut IDirect3DSurface9,
) -> HRESULT {
    vcall!(dev, 40, (*mut *mut IDirect3DSurface9) -> HRESULT, out)
}

pub unsafe fn dev_begin_scene(dev: *mut IDirect3DDevice9) -> HRESULT {
    vcall!(dev, 41, () -> HRESULT)
}

pub unsafe fn dev_end_scene(dev: *mut IDirect3DDevice9) -> HRESULT {
    vcall!(dev, 42, () -> HRESULT)
}

pub unsafe fn dev_clear(
    dev: *mut IDirect3DDevice9,
    count: DWORD,
    rects: *const D3DRECT,
    flags: DWORD,
    color: D3DCOLOR,
    z: f32,
    stencil: DWORD,
) -> HRESULT {
    vcall!(dev, 43, (DWORD, *const D3DRECT, DWORD, D3DCOLOR, f32, DWORD) -> HRESULT, count, rects, flags, color, z, stencil)
}

pub unsafe fn dev_set_transform(
    dev: *mut IDirect3DDevice9,
    state: D3DTRANSFORMSTATETYPE,
    matrix: *const D3DMATRIX,
) -> HRESULT {
    vcall!(dev, 44, (D3DTRANSFORMSTATETYPE, *const D3DMATRIX) -> HRESULT, state, matrix)
}

pub unsafe fn dev_get_transform(
    dev: *mut IDirect3DDevice9,
    state: D3DTRANSFORMSTATETYPE,
    matrix: *mut D3DMATRIX,
) -> HRESULT {
    vcall!(dev, 45, (D3DTRANSFORMSTATETYPE, *mut D3DMATRIX) -> HRESULT, state, matrix)
}

pub unsafe fn dev_set_viewport(dev: *mut IDirect3DDevice9, vp: *const D3DVIEWPORT9) -> HRESULT {
    vcall!(dev, 47, (*const D3DVIEWPORT9) -> HRESULT, vp)
}

pub unsafe fn dev_get_viewport(dev: *mut IDirect3DDevice9, vp: *mut D3DVIEWPORT9) -> HRESULT {
    vcall!(dev, 48, (*mut D3DVIEWPORT9) -> HRESULT, vp)
}

pub unsafe fn dev_get_material(dev: *mut IDirect3DDevice9, mat: *mut D3DMATERIAL9) -> HRESULT {
    vcall!(dev, 50, (*mut D3DMATERIAL9) -> HRESULT, mat)
}

pub unsafe fn dev_set_render_state(
    dev: *mut IDirect3DDevice9,
    state: D3DRENDERSTATETYPE,
    value: DWORD,
) -> HRESULT {
    vcall!(dev, 57, (D3DRENDERSTATETYPE, DWORD) -> HRESULT, state, value)
}

pub unsafe fn dev_get_render_state(
    dev: *mut IDirect3DDevice9,
    state: D3DRENDERSTATETYPE,
    value: *mut DWORD,
) -> HRESULT {
    vcall!(dev, 58, (D3DRENDERSTATETYPE, *mut DWORD) -> HRESULT, state, value)
}

pub unsafe fn dev_create_state_block(
    dev: *mut IDirect3DDevice9,
    sb_type: D3DSTATEBLOCKTYPE,
    out: *mut *mut IDirect3DStateBlock9,
) -> HRESULT {
    vcall!(dev, 59, (D3DSTATEBLOCKTYPE, *mut *mut IDirect3DStateBlock9) -> HRESULT, sb_type, out)
}

pub unsafe fn dev_begin_state_block(dev: *mut IDirect3DDevice9) -> HRESULT {
    vcall!(dev, 60, () -> HRESULT)
}

pub unsafe fn dev_end_state_block(
    dev: *mut IDirect3DDevice9,
    out: *mut *mut IDirect3DStateBlock9,
) -> HRESULT {
    vcall!(dev, 61, (*mut *mut IDirect3DStateBlock9) -> HRESULT, out)
}

pub unsafe fn dev_get_texture(
    dev: *mut IDirect3DDevice9,
    stage: DWORD,
    out: *mut *mut IDirect3DBaseTexture9,
) -> HRESULT {
    vcall!(dev, 64, (DWORD, *mut *mut IDirect3DBaseTexture9) -> HRESULT, stage, out)
}

pub unsafe fn dev_set_texture(
    dev: *mut IDirect3DDevice9,
    stage: DWORD,
    tex: *mut IDirect3DBaseTexture9,
) -> HRESULT {
    vcall!(dev, 65, (DWORD, *mut IDirect3DBaseTexture9) -> HRESULT, stage, tex)
}

pub unsafe fn dev_get_texture_stage_state(
    dev: *mut IDirect3DDevice9,
    stage: DWORD,
    ts_type: D3DTEXTURESTAGESTATETYPE,
    value: *mut DWORD,
) -> HRESULT {
    vcall!(dev, 66, (DWORD, D3DTEXTURESTAGESTATETYPE, *mut DWORD) -> HRESULT, stage, ts_type, value)
}

pub unsafe fn dev_set_texture_stage_state(
    dev: *mut IDirect3DDevice9,
    stage: DWORD,
    ts_type: D3DTEXTURESTAGESTATETYPE,
    value: DWORD,
) -> HRESULT {
    vcall!(dev, 67, (DWORD, D3DTEXTURESTAGESTATETYPE, DWORD) -> HRESULT, stage, ts_type, value)
}

pub unsafe fn dev_get_sampler_state(
    dev: *mut IDirect3DDevice9,
    sampler: DWORD,
    ss_type: D3DSAMPLERSTATETYPE,
    value: *mut DWORD,
) -> HRESULT {
    vcall!(dev, 68, (DWORD, D3DSAMPLERSTATETYPE, *mut DWORD) -> HRESULT, sampler, ss_type, value)
}

pub unsafe fn dev_set_sampler_state(
    dev: *mut IDirect3DDevice9,
    sampler: DWORD,
    ss_type: D3DSAMPLERSTATETYPE,
    value: DWORD,
) -> HRESULT {
    vcall!(dev, 69, (DWORD, D3DSAMPLERSTATETYPE, DWORD) -> HRESULT, sampler, ss_type, value)
}

pub unsafe fn dev_set_scissor_rect(dev: *mut IDirect3DDevice9, rect: *const RECT) -> HRESULT {
    vcall!(dev, 75, (*const RECT) -> HRESULT, rect)
}

pub unsafe fn dev_get_scissor_rect(dev: *mut IDirect3DDevice9, rect: *mut RECT) -> HRESULT {
    vcall!(dev, 76, (*mut RECT) -> HRESULT, rect)
}

pub unsafe fn dev_draw_primitive(
    dev: *mut IDirect3DDevice9,
    prim_type: D3DPRIMITIVETYPE,
    start_vertex: UINT,
    prim_count: UINT,
) -> HRESULT {
    vcall!(dev, 81, (D3DPRIMITIVETYPE, UINT, UINT) -> HRESULT, prim_type, start_vertex, prim_count)
}

pub unsafe fn dev_draw_indexed_primitive(
    dev: *mut IDirect3DDevice9,
    prim_type: D3DPRIMITIVETYPE,
    base_vertex_index: INT,
    min_vertex_index: UINT,
    num_vertices: UINT,
    start_index: UINT,
    prim_count: UINT,
) -> HRESULT {
    vcall!(
        dev, 82,
        (D3DPRIMITIVETYPE, INT, UINT, UINT, UINT, UINT) -> HRESULT,
        prim_type, base_vertex_index, min_vertex_index, num_vertices, start_index, prim_count
    )
}

pub unsafe fn dev_draw_primitive_up(
    dev: *mut IDirect3DDevice9,
    prim_type: D3DPRIMITIVETYPE,
    prim_count: UINT,
    vertex_data: *const c_void,
    stride: UINT,
) -> HRESULT {
    vcall!(
        dev, 83,
        (D3DPRIMITIVETYPE, UINT, *const c_void, UINT) -> HRESULT,
        prim_type, prim_count, vertex_data, stride
    )
}

pub unsafe fn dev_create_vertex_declaration(
    dev: *mut IDirect3DDevice9,
    elements: *const D3DVERTEXELEMENT9,
    out: *mut *mut IDirect3DVertexDeclaration9,
) -> HRESULT {
    vcall!(dev, 86, (*const D3DVERTEXELEMENT9, *mut *mut IDirect3DVertexDeclaration9) -> HRESULT, elements, out)
}

pub unsafe fn dev_set_vertex_declaration(
    dev: *mut IDirect3DDevice9,
    decl: *mut IDirect3DVertexDeclaration9,
) -> HRESULT {
    vcall!(dev, 87, (*mut IDirect3DVertexDeclaration9) -> HRESULT, decl)
}

pub unsafe fn dev_get_vertex_declaration(
    dev: *mut IDirect3DDevice9,
    out: *mut *mut IDirect3DVertexDeclaration9,
) -> HRESULT {
    vcall!(dev, 88, (*mut *mut IDirect3DVertexDeclaration9) -> HRESULT, out)
}

pub unsafe fn dev_set_fvf(dev: *mut IDirect3DDevice9, fvf: DWORD) -> HRESULT {
    vcall!(dev, 89, (DWORD) -> HRESULT, fvf)
}

pub unsafe fn dev_get_fvf(dev: *mut IDirect3DDevice9, out: *mut DWORD) -> HRESULT {
    vcall!(dev, 90, (*mut DWORD) -> HRESULT, out)
}

pub unsafe fn dev_create_vertex_shader(
    dev: *mut IDirect3DDevice9,
    func: *const DWORD,
    out: *mut *mut IDirect3DVertexShader9,
) -> HRESULT {
    vcall!(dev, 91, (*const DWORD, *mut *mut IDirect3DVertexShader9) -> HRESULT, func, out)
}

pub unsafe fn dev_set_vertex_shader(
    dev: *mut IDirect3DDevice9,
    vs: *mut IDirect3DVertexShader9,
) -> HRESULT {
    vcall!(dev, 92, (*mut IDirect3DVertexShader9) -> HRESULT, vs)
}

pub unsafe fn dev_get_vertex_shader(
    dev: *mut IDirect3DDevice9,
    out: *mut *mut IDirect3DVertexShader9,
) -> HRESULT {
    vcall!(dev, 93, (*mut *mut IDirect3DVertexShader9) -> HRESULT, out)
}

pub unsafe fn dev_set_vertex_shader_constant_f(
    dev: *mut IDirect3DDevice9,
    start_reg: UINT,
    data: *const f32,
    vec4_count: UINT,
) -> HRESULT {
    vcall!(dev, 94, (UINT, *const f32, UINT) -> HRESULT, start_reg, data, vec4_count)
}

pub unsafe fn dev_get_vertex_shader_constant_f(
    dev: *mut IDirect3DDevice9,
    start_reg: UINT,
    data: *mut f32,
    vec4_count: UINT,
) -> HRESULT {
    vcall!(dev, 95, (UINT, *mut f32, UINT) -> HRESULT, start_reg, data, vec4_count)
}

pub unsafe fn dev_set_stream_source(
    dev: *mut IDirect3DDevice9,
    stream: UINT,
    vb: *mut IDirect3DVertexBuffer9,
    offset: UINT,
    stride: UINT,
) -> HRESULT {
    vcall!(dev, 100, (UINT, *mut IDirect3DVertexBuffer9, UINT, UINT) -> HRESULT, stream, vb, offset, stride)
}

pub unsafe fn dev_get_stream_source(
    dev: *mut IDirect3DDevice9,
    stream: UINT,
    out_vb: *mut *mut IDirect3DVertexBuffer9,
    offset: *mut UINT,
    stride: *mut UINT,
) -> HRESULT {
    vcall!(
        dev, 101,
        (UINT, *mut *mut IDirect3DVertexBuffer9, *mut UINT, *mut UINT) -> HRESULT,
        stream, out_vb, offset, stride
    )
}

pub unsafe fn dev_get_stream_source_freq(
    dev: *mut IDirect3DDevice9,
    stream: UINT,
    setting: *mut UINT,
) -> HRESULT {
    vcall!(dev, 103, (UINT, *mut UINT) -> HRESULT, stream, setting)
}

pub unsafe fn dev_set_indices(
    dev: *mut IDirect3DDevice9,
    ib: *mut IDirect3DIndexBuffer9,
) -> HRESULT {
    vcall!(dev, 104, (*mut IDirect3DIndexBuffer9) -> HRESULT, ib)
}

pub unsafe fn dev_get_indices(
    dev: *mut IDirect3DDevice9,
    out_ib: *mut *mut IDirect3DIndexBuffer9,
) -> HRESULT {
    vcall!(dev, 105, (*mut *mut IDirect3DIndexBuffer9) -> HRESULT, out_ib)
}

pub unsafe fn dev_create_pixel_shader(
    dev: *mut IDirect3DDevice9,
    func: *const DWORD,
    out: *mut *mut IDirect3DPixelShader9,
) -> HRESULT {
    vcall!(dev, 106, (*const DWORD, *mut *mut IDirect3DPixelShader9) -> HRESULT, func, out)
}

pub unsafe fn dev_set_pixel_shader(
    dev: *mut IDirect3DDevice9,
    ps: *mut IDirect3DPixelShader9,
) -> HRESULT {
    vcall!(dev, 107, (*mut IDirect3DPixelShader9) -> HRESULT, ps)
}

pub unsafe fn dev_get_pixel_shader(
    dev: *mut IDirect3DDevice9,
    out: *mut *mut IDirect3DPixelShader9,
) -> HRESULT {
    vcall!(dev, 108, (*mut *mut IDirect3DPixelShader9) -> HRESULT, out)
}

pub unsafe fn dev_set_pixel_shader_constant_f(
    dev: *mut IDirect3DDevice9,
    start_reg: UINT,
    data: *const f32,
    vec4_count: UINT,
) -> HRESULT {
    vcall!(dev, 109, (UINT, *const f32, UINT) -> HRESULT, start_reg, data, vec4_count)
}

pub unsafe fn dev_get_pixel_shader_constant_f(
    dev: *mut IDirect3DDevice9,
    start_reg: UINT,
    data: *mut f32,
    vec4_count: UINT,
) -> HRESULT {
    vcall!(dev, 110, (UINT, *mut f32, UINT) -> HRESULT, start_reg, data, vec4_count)
}

pub unsafe fn dev_get_pixel_shader_constant_b(
    dev: *mut IDirect3DDevice9,
    start_reg: UINT,
    data: *mut BOOL,
    bool_count: UINT,
) -> HRESULT {
    vcall!(dev, 114, (UINT, *mut BOOL, UINT) -> HRESULT, start_reg, data, bool_count)
}

pub unsafe fn dev_create_query(
    dev: *mut IDirect3DDevice9,
    qtype: D3DQUERYTYPE,
    out: *mut *mut IDirect3DQuery9,
) -> HRESULT {
    vcall!(dev, 118, (D3DQUERYTYPE, *mut *mut IDirect3DQuery9) -> HRESULT, qtype, out)
}

// IDirect3DResource9 / IDirect3DBaseTexture9 / IDirect3DTexture9 / IDirect3DVolumeTexture9
pub unsafe fn res_get_type(res: *mut IDirect3DBaseTexture9) -> D3DRESOURCETYPE {
    vcall!(res, 10, () -> D3DRESOURCETYPE)
}

pub unsafe fn tex_get_level_count(tex: *mut IDirect3DTexture9) -> DWORD {
    vcall!(tex, 13, () -> DWORD)
}

pub unsafe fn tex_get_level_desc(
    tex: *mut IDirect3DTexture9,
    level: UINT,
    desc: *mut D3DSURFACE_DESC,
) -> HRESULT {
    vcall!(tex, 17, (UINT, *mut D3DSURFACE_DESC) -> HRESULT, level, desc)
}

pub unsafe fn tex_lock_rect(
    tex: *mut IDirect3DTexture9,
    level: UINT,
    locked: *mut D3DLOCKED_RECT,
    rect: *const RECT,
    flags: DWORD,
) -> HRESULT {
    vcall!(tex, 19, (UINT, *mut D3DLOCKED_RECT, *const RECT, DWORD) -> HRESULT, level, locked, rect, flags)
}

pub unsafe fn tex_unlock_rect(tex: *mut IDirect3DTexture9, level: UINT) -> HRESULT {
    vcall!(tex, 20, (UINT) -> HRESULT, level)
}

pub unsafe fn vol_tex_get_level_desc(
    tex: *mut IDirect3DVolumeTexture9,
    level: UINT,
    desc: *mut D3DVOLUME_DESC,
) -> HRESULT {
    vcall!(tex, 17, (UINT, *mut D3DVOLUME_DESC) -> HRESULT, level, desc)
}

pub unsafe fn vol_tex_lock_box(
    tex: *mut IDirect3DVolumeTexture9,
    level: UINT,
    locked: *mut D3DLOCKED_BOX,
    box_ptr: *const c_void,
    flags: DWORD,
) -> HRESULT {
    vcall!(tex, 19, (UINT, *mut D3DLOCKED_BOX, *const c_void, DWORD) -> HRESULT, level, locked, box_ptr, flags)
}

pub unsafe fn vol_tex_unlock_box(tex: *mut IDirect3DVolumeTexture9, level: UINT) -> HRESULT {
    vcall!(tex, 20, (UINT) -> HRESULT, level)
}

// IDirect3DSurface9
pub unsafe fn surf_get_desc(surf: *mut IDirect3DSurface9, desc: *mut D3DSURFACE_DESC) -> HRESULT {
    vcall!(surf, 12, (*mut D3DSURFACE_DESC) -> HRESULT, desc)
}

pub unsafe fn surf_lock_rect(
    surf: *mut IDirect3DSurface9,
    locked: *mut D3DLOCKED_RECT,
    rect: *const RECT,
    flags: DWORD,
) -> HRESULT {
    vcall!(surf, 13, (*mut D3DLOCKED_RECT, *const RECT, DWORD) -> HRESULT, locked, rect, flags)
}

pub unsafe fn surf_unlock_rect(surf: *mut IDirect3DSurface9) -> HRESULT {
    vcall!(surf, 14, () -> HRESULT)
}

// IDirect3DVertexBuffer9 & IDirect3DIndexBuffer9
pub unsafe fn vb_lock(
    vb: *mut IDirect3DVertexBuffer9,
    offset: UINT,
    size: UINT,
    data: *mut *mut c_void,
    flags: DWORD,
) -> HRESULT {
    vcall!(vb, 11, (UINT, UINT, *mut *mut c_void, DWORD) -> HRESULT, offset, size, data, flags)
}

pub unsafe fn vb_unlock(vb: *mut IDirect3DVertexBuffer9) -> HRESULT {
    vcall!(vb, 12, () -> HRESULT)
}

pub unsafe fn vb_get_desc(
    vb: *mut IDirect3DVertexBuffer9,
    desc: *mut D3DVERTEXBUFFER_DESC,
) -> HRESULT {
    vcall!(vb, 13, (*mut D3DVERTEXBUFFER_DESC) -> HRESULT, desc)
}

pub unsafe fn ib_lock(
    ib: *mut IDirect3DIndexBuffer9,
    offset: UINT,
    size: UINT,
    data: *mut *mut c_void,
    flags: DWORD,
) -> HRESULT {
    vcall!(ib, 11, (UINT, UINT, *mut *mut c_void, DWORD) -> HRESULT, offset, size, data, flags)
}

pub unsafe fn ib_unlock(ib: *mut IDirect3DIndexBuffer9) -> HRESULT {
    vcall!(ib, 12, () -> HRESULT)
}

pub unsafe fn ib_get_desc(
    ib: *mut IDirect3DIndexBuffer9,
    desc: *mut D3DINDEXBUFFER_DESC,
) -> HRESULT {
    vcall!(ib, 13, (*mut D3DINDEXBUFFER_DESC) -> HRESULT, desc)
}

// IDirect3DVertexDeclaration9
pub unsafe fn vdecl_get_declaration(
    decl: *mut IDirect3DVertexDeclaration9,
    elements: *mut D3DVERTEXELEMENT9,
    num_elements: *mut UINT,
) -> HRESULT {
    vcall!(decl, 4, (*mut D3DVERTEXELEMENT9, *mut UINT) -> HRESULT, elements, num_elements)
}

// IDirect3DVertexShader9 & IDirect3DPixelShader9
pub unsafe fn vs_get_function(
    vs: *mut IDirect3DVertexShader9,
    data: *mut c_void,
    size: *mut UINT,
) -> HRESULT {
    vcall!(vs, 4, (*mut c_void, *mut UINT) -> HRESULT, data, size)
}

pub unsafe fn ps_get_function(
    ps: *mut IDirect3DPixelShader9,
    data: *mut c_void,
    size: *mut UINT,
) -> HRESULT {
    vcall!(ps, 4, (*mut c_void, *mut UINT) -> HRESULT, data, size)
}

// IDirect3DQuery9
pub unsafe fn query_get_device(
    query: *mut IDirect3DQuery9,
    out: *mut *mut IDirect3DDevice9,
) -> HRESULT {
    vcall!(query, 3, (*mut *mut IDirect3DDevice9) -> HRESULT, out)
}

pub unsafe fn query_get_type(query: *mut IDirect3DQuery9) -> D3DQUERYTYPE {
    vcall!(query, 4, () -> D3DQUERYTYPE)
}

pub unsafe fn query_issue(query: *mut IDirect3DQuery9, flags: DWORD) -> HRESULT {
    vcall!(query, 6, (DWORD) -> HRESULT, flags)
}

pub unsafe fn query_get_data(
    query: *mut IDirect3DQuery9,
    data: *mut c_void,
    size: DWORD,
    flags: DWORD,
) -> HRESULT {
    vcall!(query, 7, (*mut c_void, DWORD, DWORD) -> HRESULT, data, size, flags)
}

// IDirect3DStateBlock9
pub unsafe fn state_block_capture(sb: *mut IDirect3DStateBlock9) -> HRESULT {
    vcall!(sb, 4, () -> HRESULT)
}

pub unsafe fn state_block_apply(sb: *mut IDirect3DStateBlock9) -> HRESULT {
    vcall!(sb, 5, () -> HRESULT)
}
