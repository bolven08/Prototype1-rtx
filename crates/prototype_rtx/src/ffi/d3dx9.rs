#![allow(non_camel_case_types, non_snake_case, dead_code)]

use crate::ffi::d3d9::{
    com_vtable, D3DCOLOR, D3DFORMAT, D3DPOOL, DWORD, HRESULT, IDirect3DBaseTexture9,
    IDirect3DDevice9, IDirect3DSurface9, IDirect3DTexture9, UINT,
};
use std::ffi::{c_char, c_void};
use windows_sys::Win32::Foundation::{BOOL, RECT};

pub const D3DX_DEFAULT: UINT = u32::MAX;
pub const D3DX_FROM_FILE: UINT = (-3i32) as UINT;
pub const D3DFMT_FROM_FILE: D3DFORMAT = (-3i32) as D3DFORMAT;
pub const D3DX_FILTER_NONE: DWORD = 1;

pub const D3DXSHADER_OPTIMIZATION_LEVEL3: DWORD = 1 << 15;

pub type D3DXIMAGE_FILEFORMAT = u32;
pub const D3DXIFF_BMP: D3DXIMAGE_FILEFORMAT = 0;
pub const D3DXIFF_DDS: D3DXIMAGE_FILEFORMAT = 4;

pub type D3DXHANDLE = *const c_char;

pub type D3DXREGISTER_SET = u32;
pub const D3DXRS_BOOL: D3DXREGISTER_SET = 0;
pub const D3DXRS_INT4: D3DXREGISTER_SET = 1;
pub const D3DXRS_FLOAT4: D3DXREGISTER_SET = 2;
pub const D3DXRS_SAMPLER: D3DXREGISTER_SET = 3;

pub type D3DXPARAMETER_CLASS = u32;
pub type D3DXPARAMETER_TYPE = u32;
pub const D3DXPT_SAMPLER2D: D3DXPARAMETER_TYPE = 12;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D3DXMACRO {
    pub name: *const c_char,
    pub definition: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct D3DXSEMANTIC {
    pub usage: UINT,
    pub usage_index: UINT,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D3DXCONSTANT_DESC {
    pub name: *const c_char,
    pub register_set: D3DXREGISTER_SET,
    pub register_index: UINT,
    pub register_count: UINT,
    pub class: D3DXPARAMETER_CLASS,
    pub type_: D3DXPARAMETER_TYPE,
    pub rows: UINT,
    pub columns: UINT,
    pub elements: UINT,
    pub struct_members: UINT,
    pub bytes: UINT,
    pub default_value: *const c_void,
}

impl Default for D3DXCONSTANT_DESC {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
pub struct ID3DXBuffer {
    _private: [u8; 0],
}

#[repr(C)]
pub struct ID3DXConstantTable {
    _private: [u8; 0],
}

pub unsafe fn d3dx_buffer_ptr(buf: *mut ID3DXBuffer) -> *mut c_void {
    let raw = buf.cast::<c_void>();
    let f: extern "system" fn(*mut c_void) -> *mut c_void =
        std::mem::transmute(*com_vtable(raw).add(3));
    f(raw)
}

pub unsafe fn d3dx_buffer_size(buf: *mut ID3DXBuffer) -> DWORD {
    let raw = buf.cast::<c_void>();
    let f: extern "system" fn(*mut c_void) -> DWORD =
        std::mem::transmute(*com_vtable(raw).add(4));
    f(raw)
}

pub unsafe fn d3dx_ctab_get_constant_desc(
    table: *mut ID3DXConstantTable,
    handle: D3DXHANDLE,
    desc: *mut D3DXCONSTANT_DESC,
    count: *mut UINT,
) -> HRESULT {
    let raw = table.cast::<c_void>();
    let f: extern "system" fn(*mut c_void, D3DXHANDLE, *mut D3DXCONSTANT_DESC, *mut UINT) -> HRESULT =
        std::mem::transmute(*com_vtable(raw).add(6));
    f(raw, handle, desc, count)
}

pub unsafe fn d3dx_ctab_get_constant_by_name(
    table: *mut ID3DXConstantTable,
    parent: D3DXHANDLE,
    name: *const c_char,
) -> D3DXHANDLE {
    let raw = table.cast::<c_void>();
    let f: extern "system" fn(*mut c_void, D3DXHANDLE, *const c_char) -> D3DXHANDLE =
        std::mem::transmute(*com_vtable(raw).add(9));
    f(raw, parent, name)
}

extern "system" {
    pub fn D3DXGetShaderConstantTable(
        p_function: *const DWORD,
        pp_constant_table: *mut *mut ID3DXConstantTable,
    ) -> HRESULT;

    pub fn D3DXDisassembleShader(
        p_shader: *const DWORD,
        enable_color_code: BOOL,
        p_comments: *const c_char,
        pp_disassembly: *mut *mut ID3DXBuffer,
    ) -> HRESULT;

    pub fn D3DXAssembleShader(
        p_src_data: *const c_char,
        src_data_len: UINT,
        p_defines: *const D3DXMACRO,
        p_include: *mut c_void,
        flags: DWORD,
        pp_shader: *mut *mut ID3DXBuffer,
        pp_error_msgs: *mut *mut ID3DXBuffer,
    ) -> HRESULT;

    pub fn D3DXCompileShader(
        p_src_data: *const c_char,
        src_data_len: UINT,
        p_defines: *const D3DXMACRO,
        p_include: *mut c_void,
        p_function_name: *const c_char,
        p_profile: *const c_char,
        flags: DWORD,
        pp_shader: *mut *mut ID3DXBuffer,
        pp_error_msgs: *mut *mut ID3DXBuffer,
        pp_constant_table: *mut *mut ID3DXConstantTable,
    ) -> HRESULT;

    pub fn D3DXGetShaderOutputSemantics(
        p_function: *const DWORD,
        p_semantics: *mut D3DXSEMANTIC,
        p_count: *mut UINT,
    ) -> HRESULT;

    pub fn D3DXSaveTextureToFileA(
        p_dest_file: *const c_char,
        dest_format: D3DXIMAGE_FILEFORMAT,
        p_src_texture: *mut IDirect3DBaseTexture9,
        p_src_palette: *const c_void,
    ) -> HRESULT;

    pub fn D3DXSaveSurfaceToFileA(
        p_dest_file: *const c_char,
        dest_format: D3DXIMAGE_FILEFORMAT,
        p_src_surface: *mut IDirect3DSurface9,
        p_src_palette: *const c_void,
        p_src_rect: *const RECT,
    ) -> HRESULT;

    pub fn D3DXCreateTextureFromFileExA(
        p_device: *mut IDirect3DDevice9,
        p_src_file: *const c_char,
        width: UINT,
        height: UINT,
        mip_levels: UINT,
        usage: DWORD,
        format: D3DFORMAT,
        pool: D3DPOOL,
        filter: DWORD,
        mip_filter: DWORD,
        color_key: D3DCOLOR,
        p_src_info: *mut c_void,
        p_palette: *mut c_void,
        pp_texture: *mut *mut IDirect3DTexture9,
    ) -> HRESULT;
}
