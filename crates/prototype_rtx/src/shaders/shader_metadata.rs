use crate::ffi::d3d9::{succeeded, ComRef, DWORD};
use crate::ffi::d3dx9::{
    d3dx_ctab_get_constant_by_name, d3dx_ctab_get_constant_desc, D3DXGetShaderConstantTable,
    ID3DXConstantTable, D3DXCONSTANT_DESC, D3DXPT_SAMPLER2D, D3DXRS_FLOAT4, D3DXRS_SAMPLER,
};
use std::ffi::CStr;

#[derive(Clone, Debug)]
pub struct ShaderMetadata {
    pub albedo_sampler: i32,
    pub world_register: i32,
    pub wvp_register: i32,
    pub samplers: u16,
    pub usage_known: bool,
    pub albedo_name: String,
}

impl Default for ShaderMetadata {
    fn default() -> Self {
        Self {
            albedo_sampler: -1,
            world_register: -1,
            wvp_register: -1,
            samplers: 0,
            usage_known: false,
            albedo_name: String::new(),
        }
    }
}

pub fn read_shader_metadata(bytes: &[DWORD], pixel: bool) -> ShaderMetadata {
    let mut result = ShaderMetadata::default();
    if bytes.is_empty() {
        return result;
    }
    let mut table = ComRef::<ID3DXConstantTable>::null();
    let hr = unsafe { D3DXGetShaderConstantTable(bytes.as_ptr(), table.out_ptr()) };
    if !succeeded(hr) || table.is_null() {
        return result;
    }

    if pixel {
        const NAMES: [&CStr; 5] = [
            c"color",
            c"Color",
            c"diffuseMap",
            c"Diffuse",
            c"bottom",
        ];
        for name in NAMES {
            let handle =
                unsafe { d3dx_ctab_get_constant_by_name(table.as_ptr(), std::ptr::null(), name.as_ptr()) };
            if handle.is_null() {
                continue;
            }
            let mut d = D3DXCONSTANT_DESC::default();
            let mut count = 1u32;
            let hr = unsafe { d3dx_ctab_get_constant_desc(table.as_ptr(), handle, &mut d, &mut count) };
            if !succeeded(hr)
                || d.register_set != D3DXRS_SAMPLER
                || d.type_ != D3DXPT_SAMPLER2D
                || d.register_count != 1
                || d.register_index >= 16
            {
                continue;
            }
            if result.albedo_sampler >= 0 {
                result.albedo_sampler = -1;
                result.albedo_name.clear();
                break;
            }
            result.albedo_sampler = d.register_index as i32;
            result.albedo_name = name.to_string_lossy().into_owned();
        }
    } else {
        let matrix_register = |name: &CStr| -> i32 {
            let handle = unsafe {
                d3dx_ctab_get_constant_by_name(table.as_ptr(), std::ptr::null(), name.as_ptr())
            };
            if handle.is_null() {
                return -1;
            }
            let mut d = D3DXCONSTANT_DESC::default();
            let mut count = 1u32;
            let hr = unsafe { d3dx_ctab_get_constant_desc(table.as_ptr(), handle, &mut d, &mut count) };
            if succeeded(hr)
                && d.register_set == D3DXRS_FLOAT4
                && d.register_count == 4
                && d.rows == 4
                && d.columns == 4
                && d.register_index <= 252
            {
                d.register_index as i32
            } else {
                -1
            }
        };
        result.world_register = matrix_register(c"p3dWorldMatrix");
        result.wvp_register = matrix_register(c"p3dWorldViewProjectionMatrix");
    }

    result
}

pub fn read_sampler_instructions(text: &str, result: &mut ShaderMetadata) {
    result.samplers = 0;
    result.usage_known = true;
    for raw_line in text.lines() {
        let line = match raw_line.find("//") {
            Some(pos) => &raw_line[..pos],
            None => raw_line,
        };
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut split_idx = trimmed.len();
        for (i, ch) in trimmed.char_indices() {
            if ch.is_ascii_whitespace() {
                split_idx = i;
                break;
            }
        }
        let op = &trimmed[..split_idx];
        if op.starts_with('(') {
            result.usage_known = false;
            continue;
        }
        if !op.starts_with("texld") {
            continue;
        }
        if !matches!(op, "texld" | "texldp" | "texldb" | "texldd" | "texldl") {
            result.usage_known = false;
            continue;
        }
        let rest = &trimmed[split_idx..];
        let mut operands = rest.split(',');
        let (_dest, _uv, Some(sampler)) = (operands.next(), operands.next(), operands.next()) else {
            result.usage_known = false;
            continue;
        };
        let s = sampler.trim_start_matches([' ', '\t', '\r']);
        let Some(after_s) = s.strip_prefix('s') else {
            result.usage_known = false;
            continue;
        };
        let num_trimmed = after_s.trim_end_matches([' ', '\t', '\r']);
        if num_trimmed.is_empty() || !num_trimmed.bytes().all(|b| b.is_ascii_digit()) {
            result.usage_known = false;
            continue;
        }
        let Ok(stage) = num_trimmed.parse::<i32>() else {
            result.usage_known = false;
            continue;
        };
        if !(0..16).contains(&stage) {
            result.usage_known = false;
            continue;
        }
        result.samplers |= 1u16 << (stage as u32);
    }
}
