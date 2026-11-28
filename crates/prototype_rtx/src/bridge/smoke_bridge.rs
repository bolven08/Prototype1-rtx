use crate::ffi::d3d9::{
    com_release, d3d9_check_device_format, d3d9_get_adapter_display_mode, d3dvs_version,
    dev_create_texture, dev_create_vertex_declaration, dev_create_vertex_shader,
    dev_get_creation_parameters, dev_get_device_caps, dev_get_direct3d, dev_get_pixel_shader,
    dev_get_pixel_shader_constant_f, dev_get_render_state, dev_get_sampler_state, dev_get_texture,
    dev_get_texture_stage_state, dev_get_vertex_declaration, dev_get_vertex_shader,
    dev_get_vertex_shader_constant_f, dev_set_pixel_shader, dev_set_render_state,
    dev_set_sampler_state, dev_set_texture, dev_set_texture_stage_state,
    dev_set_vertex_declaration, dev_set_vertex_shader, dev_set_vertex_shader_constant_f, failed,
    res_get_type, succeeded, tex_lock_rect, tex_unlock_rect, vdecl_get_declaration,
    vol_tex_get_level_desc, D3DBLENDOP_ADD, D3DBLEND_INVSRCALPHA, D3DBLEND_SRCALPHA, D3DCAPS9,
    D3DCMP_LESSEQUAL, D3DDECLMETHOD_DEFAULT, D3DDECLTYPE_D3DCOLOR, D3DDECLTYPE_FLOAT3,
    D3DDECLTYPE_FLOAT4, D3DDECLUSAGE_COLOR, D3DDECLUSAGE_NORMAL, D3DDECLUSAGE_POSITION,
    D3DDECL_END, D3DDEVICE_CREATION_PARAMETERS, D3DDISPLAYMODE, D3DFMT_A8R8G8B8, D3DFMT_UNKNOWN,
    D3DFORMAT, D3DLOCKED_RECT, D3DPOOL_MANAGED, D3DPTFILTERCAPS_MAGFLINEAR,
    D3DPTFILTERCAPS_MINFLINEAR, D3DRENDERSTATETYPE, D3DRS_ALPHABLENDENABLE,
    D3DRS_ALPHATESTENABLE, D3DRS_BLENDOP, D3DRS_DESTBLEND, D3DRS_LIGHTING, D3DRS_SRCBLEND,
    D3DRS_ZENABLE, D3DRS_ZFUNC, D3DRS_ZWRITEENABLE, D3DRTYPE_VOLUMETEXTURE, D3DSAMPLERSTATETYPE,
    D3DSAMP_ADDRESSU, D3DSAMP_ADDRESSV, D3DSAMP_ADDRESSW, D3DSAMP_BORDERCOLOR, D3DSAMP_MAGFILTER,
    D3DSAMP_MAXANISOTROPY, D3DSAMP_MAXMIPLEVEL, D3DSAMP_MINFILTER, D3DSAMP_MIPFILTER,
    D3DSAMP_MIPMAPLODBIAS, D3DSAMP_SRGBTEXTURE, D3DTA_DIFFUSE, D3DTA_TEXTURE, D3DTEXF_LINEAR,
    D3DTEXF_NONE, D3DTEXF_POINT, D3DTEXTURESTAGESTATETYPE, D3DTOP_DISABLE, D3DTOP_MODULATE,
    D3DTOP_SELECTARG2, D3DTSS_ALPHAARG1, D3DTSS_ALPHAARG2, D3DTSS_ALPHAOP, D3DTSS_COLORARG1,
    D3DTSS_COLORARG2, D3DTSS_COLOROP, D3DTSS_TEXCOORDINDEX, D3DTSS_TEXTURETRANSFORMFLAGS,
    D3DTTFF_DISABLE, D3DUSAGE_QUERY_VERTEXTEXTURE, D3DVERTEXELEMENT9, D3DVERTEXTEXTURESAMPLER0,
    D3DVOLUME_DESC, D3DZB_TRUE, DWORD, E_FAIL, IDirect3D9, IDirect3DBaseTexture9,
    IDirect3DDevice9, IDirect3DPixelShader9, IDirect3DTexture9, IDirect3DVertexDeclaration9,
    IDirect3DVertexShader9, IDirect3DVolumeTexture9, MAXD3DDECLLENGTH,
};
use crate::ffi::d3dx9::{
    d3dx_buffer_ptr, D3DXCompileShader, D3DXSHADER_OPTIMIZATION_LEVEL3, ID3DXBuffer,
};
use crate::log_msg;
use crate::shaders::smoke_shader::K_SMOKE_VERTEX_SHADER;
use crate::sync::SrwLock;
use std::ffi::CStr;

const RS: [D3DRENDERSTATETYPE; 8] = [
    D3DRS_LIGHTING,
    D3DRS_ALPHATESTENABLE,
    D3DRS_ZENABLE,
    D3DRS_ZFUNC,
    D3DRS_ALPHABLENDENABLE,
    D3DRS_SRCBLEND,
    D3DRS_DESTBLEND,
    D3DRS_BLENDOP,
];

const TS: [D3DTEXTURESTAGESTATETYPE; 8] = [
    D3DTSS_COLOROP,
    D3DTSS_COLORARG1,
    D3DTSS_COLORARG2,
    D3DTSS_ALPHAOP,
    D3DTSS_ALPHAARG1,
    D3DTSS_ALPHAARG2,
    D3DTSS_TEXCOORDINDEX,
    D3DTSS_TEXTURETRANSFORMFLAGS,
];

const SS: [D3DSAMPLERSTATETYPE; 11] = [
    D3DSAMP_ADDRESSU,
    D3DSAMP_ADDRESSV,
    D3DSAMP_ADDRESSW,
    D3DSAMP_BORDERCOLOR,
    D3DSAMP_MAGFILTER,
    D3DSAMP_MINFILTER,
    D3DSAMP_MIPFILTER,
    D3DSAMP_MIPMAPLODBIAS,
    D3DSAMP_MAXMIPLEVEL,
    D3DSAMP_MAXANISOTROPY,
    D3DSAMP_SRGBTEXTURE,
];

struct SmokeState {
    smoke_vs: *mut IDirect3DVertexShader9,
    smoke_key: *mut IDirect3DTexture9,
    smoke_declaration: *mut IDirect3DVertexDeclaration9,
    attempted: bool,
    format_checked: bool,
    format_supported: bool,
    checked_format: D3DFORMAT,
    caps: D3DCAPS9,
    seen: u32,
    applied: u32,
    failed: u32,
    rear_culled: u32,
}

unsafe impl Send for SmokeState {}

impl SmokeState {
    const fn new() -> Self {
        Self {
            smoke_vs: std::ptr::null_mut(),
            smoke_key: std::ptr::null_mut(),
            smoke_declaration: std::ptr::null_mut(),
            attempted: false,
            format_checked: false,
            format_supported: false,
            checked_format: D3DFMT_UNKNOWN,
            caps: unsafe { std::mem::zeroed() },
            seen: 0,
            applied: 0,
            failed: 0,
            rear_culled: 0,
        }
    }
}

static STATE: SrwLock<SmokeState> = SrwLock::new(SmokeState::new());

unsafe fn ensure_resources(
    state: &mut SmokeState,
    dev: *mut IDirect3DDevice9,
    format: D3DFORMAT,
) -> bool {
    if !state.attempted {
        state.attempted = true;
        if failed(dev_get_device_caps(dev, &mut state.caps))
            || state.caps.vertex_shader_version < d3dvs_version(3, 0)
            || state.caps.max_vertex_shader_const < 223
        {
            return false;
        }
        let mut code: *mut ID3DXBuffer = std::ptr::null_mut();
        let mut errors: *mut ID3DXBuffer = std::ptr::null_mut();
        let mut hr = D3DXCompileShader(
            K_SMOKE_VERTEX_SHADER.as_ptr() as *const i8,
            K_SMOKE_VERTEX_SHADER.len() as u32,
            std::ptr::null(),
            std::ptr::null_mut(),
            b"main\0".as_ptr() as *const i8,
            b"vs_3_0\0".as_ptr() as *const i8,
            D3DXSHADER_OPTIMIZATION_LEVEL3,
            &mut code,
            &mut errors,
            std::ptr::null_mut(),
        );
        if succeeded(hr) && !code.is_null() {
            hr = dev_create_vertex_shader(
                dev,
                d3dx_buffer_ptr(code) as *const DWORD,
                &mut state.smoke_vs,
            );
        }
        if failed(hr) {
            let err_msg = if !errors.is_null() {
                let p = d3dx_buffer_ptr(errors) as *const i8;
                if !p.is_null() {
                    CStr::from_ptr(p).to_string_lossy().into_owned()
                } else {
                    String::new()
                }
            } else {
                String::new()
            };
            log_msg!("[V28-SMOKE] shader creation failed hr={:08X} {}\n", hr as u32, err_msg);
        }
        com_release(code);
        com_release(errors);
        if state.smoke_vs.is_null() {
            return false;
        }
        // Remix selects the material's diffuse source from the INPUT declaration,
        // before it captures VS COLOR0. The original smoke declaration has no
        // colour. Reuse the unused position.w bytes to advertise COLOR0 without
        // changing buffers/stride. Our VS only reads position.xyz and normal;
        // the actual colour is its captured output, never these placeholder bytes.
        let elements = [
            D3DVERTEXELEMENT9 {
                stream: 0,
                offset: 0,
                type_: D3DDECLTYPE_FLOAT3,
                method: D3DDECLMETHOD_DEFAULT,
                usage: D3DDECLUSAGE_POSITION,
                usage_index: 0,
            },
            D3DVERTEXELEMENT9 {
                stream: 0,
                offset: 12,
                type_: D3DDECLTYPE_D3DCOLOR,
                method: D3DDECLMETHOD_DEFAULT,
                usage: D3DDECLUSAGE_COLOR,
                usage_index: 0,
            },
            D3DVERTEXELEMENT9 {
                stream: 0,
                offset: 16,
                type_: D3DDECLTYPE_FLOAT3,
                method: D3DDECLMETHOD_DEFAULT,
                usage: D3DDECLUSAGE_NORMAL,
                usage_index: 0,
            },
            D3DDECL_END,
        ];
        hr = dev_create_vertex_declaration(dev, elements.as_ptr(), &mut state.smoke_declaration);
        if failed(hr) {
            log_msg!("[V28-SMOKE] colour declaration failed hr={:08X}\n", hr as u32);
            return false;
        }
        hr = dev_create_texture(
            dev,
            2,
            2,
            1,
            0,
            D3DFMT_A8R8G8B8,
            D3DPOOL_MANAGED,
            &mut state.smoke_key,
            std::ptr::null_mut(),
        );
        if succeeded(hr) && !state.smoke_key.is_null() {
            let mut lock = D3DLOCKED_RECT::default();
            hr = tex_lock_rect(state.smoke_key, 0, &mut lock, std::ptr::null(), 0);
            if succeeded(hr) {
                // Distinct stable material key, white RGB. Alpha is deliberately
                // unused: the stage selects captured vertex opacity instead.
                let pixels: [DWORD; 4] = [0x11ff_ffff, 0x35ff_ffff, 0x72ff_ffff, 0xe1ff_ffff];
                if lock.p_bits.is_null() || lock.pitch < 8 {
                    hr = E_FAIL;
                } else {
                    let base = lock.p_bits as *mut u8;
                    for row in 0..2usize {
                        std::ptr::copy_nonoverlapping(
                            pixels.as_ptr().add(row * 2) as *const u8,
                            base.add(row * lock.pitch as usize),
                            8,
                        );
                    }
                }
                let unlock = tex_unlock_rect(state.smoke_key, 0);
                if failed(unlock) {
                    hr = unlock;
                }
            }
        }
        if failed(hr) {
            com_release(state.smoke_key);
            state.smoke_key = std::ptr::null_mut();
            log_msg!("[V28-SMOKE] material key failed hr={:08X}\n", hr as u32);
        }
    }
    if state.smoke_vs.is_null() || state.smoke_key.is_null() || state.smoke_declaration.is_null() {
        return false;
    }
    if !state.format_checked || state.checked_format != format {
        state.format_checked = true;
        state.checked_format = format;
        state.format_supported = false;
        let mut d3d: *mut IDirect3D9 = std::ptr::null_mut();
        let mut cp = D3DDEVICE_CREATION_PARAMETERS::default();
        let mut dm = D3DDISPLAYMODE::default();
        let mut hr = dev_get_direct3d(dev, &mut d3d);
        if succeeded(hr) {
            hr = dev_get_creation_parameters(dev, &mut cp);
        }
        if succeeded(hr) && !d3d.is_null() {
            hr = d3d9_get_adapter_display_mode(d3d, cp.adapter_ordinal, &mut dm);
        }
        if succeeded(hr) && !d3d.is_null() {
            hr = d3d9_check_device_format(
                d3d,
                cp.adapter_ordinal,
                cp.device_type,
                dm.format,
                D3DUSAGE_QUERY_VERTEXTEXTURE,
                D3DRTYPE_VOLUMETEXTURE,
                format,
            );
        }
        state.format_supported = succeeded(hr);
        com_release(d3d);
        log_msg!(
            "[V28-SMOKE] volume format={} vertexTextureSupported={} hr={:08X}\n",
            format,
            state.format_supported as i32,
            hr as u32
        );
    }
    state.format_supported
}

pub unsafe fn warmup_smoke_bridge(dev: *mut IDirect3DDevice9) {
    if dev.is_null() {
        return;
    }
    let mut state = STATE.write();
    let _ = ensure_resources(&mut state, dev, D3DFMT_A8R8G8B8);
    let ready = !state.smoke_vs.is_null()
        && !state.smoke_key.is_null()
        && !state.smoke_declaration.is_null();
    log_msg!("[V57-WARMUP] smoke_bridge precompiled ready={}\n", ready as i32);
}

pub fn record_rear_smoke_culled() {
    let mut state = STATE.write();
    state.seen += 1;
    state.rear_culled += 1;
}

pub fn reset_smoke_bridge() {
    let mut state = STATE.write();
    unsafe {
        com_release(state.smoke_vs);
        com_release(state.smoke_key);
        com_release(state.smoke_declaration);
    }
    state.smoke_vs = std::ptr::null_mut();
    state.smoke_key = std::ptr::null_mut();
    state.smoke_declaration = std::ptr::null_mut();
    state.attempted = false;
    state.format_checked = false;
    state.format_supported = false;
    state.seen = 0;
    state.applied = 0;
    state.failed = 0;
    state.rear_culled = 0;
}

pub fn report_smoke_bridge() {
    let mut state = STATE.write();
    if state.seen != 0 {
        log_msg!(
            "[V28-SMOKE] seen={} converted={} failed={} rearCulled={}\n",
            state.seen,
            state.applied,
            state.failed,
            state.rear_culled
        );
    }
    state.seen = 0;
    state.applied = 0;
    state.failed = 0;
    state.rear_culled = 0;
}

pub struct SmokeDraw {
    dev: *mut IDirect3DDevice9,
    vs: *mut IDirect3DVertexShader9,
    ps: *mut IDirect3DPixelShader9,
    pixel_texture: *mut IDirect3DBaseTexture9,
    vertex_texture: *mut IDirect3DBaseTexture9,
    declaration: *mut IDirect3DVertexDeclaration9,
    constants: [f32; 12],
    render: [DWORD; 8],
    stages: [[DWORD; 8]; 2],
    sampler: [DWORD; 11],
    saved: bool,
}

impl SmokeDraw {
    pub fn new(dev: *mut IDirect3DDevice9) -> Self {
        Self {
            dev,
            vs: std::ptr::null_mut(),
            ps: std::ptr::null_mut(),
            pixel_texture: std::ptr::null_mut(),
            vertex_texture: std::ptr::null_mut(),
            declaration: std::ptr::null_mut(),
            constants: [0.0; 12],
            render: [0; 8],
            stages: [[0; 8]; 2],
            sampler: [0; 11],
            saved: false,
        }
    }

    pub unsafe fn apply(&mut self) -> bool {
        let mut state = STATE.write();
        state.seen += 1;
        state.failed += 1;

        if failed(dev_get_vertex_declaration(self.dev, &mut self.declaration))
            || self.declaration.is_null()
        {
            return false;
        }
        let mut elements = [D3DVERTEXELEMENT9::default(); MAXD3DDECLLENGTH + 1];
        let mut count = (MAXD3DDECLLENGTH + 1) as u32;
        let expected = [
            D3DVERTEXELEMENT9 {
                stream: 0,
                offset: 0,
                type_: D3DDECLTYPE_FLOAT4,
                method: D3DDECLMETHOD_DEFAULT,
                usage: D3DDECLUSAGE_POSITION,
                usage_index: 0,
            },
            D3DVERTEXELEMENT9 {
                stream: 0,
                offset: 16,
                type_: D3DDECLTYPE_FLOAT3,
                method: D3DDECLMETHOD_DEFAULT,
                usage: D3DDECLUSAGE_NORMAL,
                usage_index: 0,
            },
            D3DDECL_END,
        ];
        if failed(vdecl_get_declaration(
            self.declaration,
            elements.as_mut_ptr(),
            &mut count,
        )) || count != 3
            || elements[..3] != expected
        {
            return false;
        }

        if failed(dev_get_texture(self.dev, 0, &mut self.pixel_texture))
            || self.pixel_texture.is_null()
            || res_get_type(self.pixel_texture) != D3DRTYPE_VOLUMETEXTURE
        {
            return false;
        }
        let mut desc = D3DVOLUME_DESC::default();
        if failed(vol_tex_get_level_desc(
            self.pixel_texture as *mut IDirect3DVolumeTexture9,
            0,
            &mut desc,
        )) || !ensure_resources(&mut state, self.dev, desc.format)
        {
            return false;
        }

        let mut colour = [0.0f32; 12];
        let mut lod = [0.0f32; 4];
        let mut variation = [0.0f32; 4];
        let mut fade = [0.0f32; 4];
        if failed(dev_get_pixel_shader_constant_f(self.dev, 2, colour.as_mut_ptr(), 2))
            || failed(dev_get_pixel_shader_constant_f(self.dev, 8, lod.as_mut_ptr(), 1))
            || failed(dev_get_pixel_shader_constant_f(
                self.dev,
                9,
                variation.as_mut_ptr(),
                1,
            ))
            || failed(dev_get_pixel_shader_constant_f(self.dev, 10, fade.as_mut_ptr(), 1))
        {
            return false;
        }
        colour[8] = lod[0];
        colour[9] = variation[0];
        colour[10] = fade[0];
        if colour.iter().any(|v| !v.is_finite()) {
            return false;
        }
        if lod[0] < 0.0 || lod[0] > 1.0 || variation[0] <= 0.0 || fade[0] < 0.0 || fade[0] > 1.0 {
            return false;
        }

        let mut source_sampler = [0u32; 11];
        for i in 0..11 {
            if failed(dev_get_sampler_state(
                self.dev,
                0,
                SS[i],
                &mut source_sampler[i],
            )) || failed(dev_get_sampler_state(
                self.dev,
                D3DVERTEXTEXTURESAMPLER0,
                SS[i],
                &mut self.sampler[i],
            )) {
                return false;
            }
        }
        source_sampler[4] = if (state.caps.vertex_texture_filter_caps & D3DPTFILTERCAPS_MAGFLINEAR)
            != 0
        {
            D3DTEXF_LINEAR
        } else {
            D3DTEXF_POINT
        };
        source_sampler[5] = if (state.caps.vertex_texture_filter_caps & D3DPTFILTERCAPS_MINFLINEAR)
            != 0
        {
            D3DTEXF_LINEAR
        } else {
            D3DTEXF_POINT
        };
        source_sampler[6] = D3DTEXF_NONE;
        source_sampler[7] = 0;
        source_sampler[8] = 0;
        source_sampler[9] = 1;
        source_sampler[10] = 0;

        if failed(dev_get_vertex_shader(self.dev, &mut self.vs))
            || failed(dev_get_pixel_shader(self.dev, &mut self.ps))
            || failed(dev_get_texture(
                self.dev,
                D3DVERTEXTEXTURESAMPLER0,
                &mut self.vertex_texture,
            ))
            || failed(dev_get_vertex_shader_constant_f(
                self.dev,
                220,
                self.constants.as_mut_ptr(),
                3,
            ))
        {
            return false;
        }
        for i in 0..8 {
            if failed(dev_get_render_state(self.dev, RS[i], &mut self.render[i])) {
                return false;
            }
        }
        for s in 0..2 {
            for i in 0..8 {
                if failed(dev_get_texture_stage_state(
                    self.dev,
                    s as u32,
                    TS[i],
                    &mut self.stages[s][i],
                )) {
                    return false;
                }
            }
        }

        // Only the captured straight-alpha, non-depth-writing material is supported.
        let mut zwrite: DWORD = 1;
        if failed(dev_get_render_state(
            self.dev,
            D3DRS_ZWRITEENABLE,
            &mut zwrite,
        )) || zwrite != 0
            || self.render[4] == 0
            || self.render[5] != D3DBLEND_SRCALPHA
            || self.render[6] != D3DBLEND_INVSRCALPHA
            || self.render[7] != D3DBLENDOP_ADD
        {
            return false;
        }

        let smoke_vs = state.smoke_vs;
        let smoke_key = state.smoke_key;
        let smoke_decl = state.smoke_declaration;

        self.saved = true;
        if failed(dev_set_vertex_shader_constant_f(
            self.dev,
            220,
            colour.as_ptr(),
            3,
        )) || failed(dev_set_texture(
            self.dev,
            D3DVERTEXTEXTURESAMPLER0,
            self.pixel_texture,
        )) || failed(dev_set_texture(
            self.dev,
            0,
            smoke_key as *mut IDirect3DBaseTexture9,
        )) || failed(dev_set_vertex_declaration(self.dev, smoke_decl))
        {
            return false;
        }
        for i in 0..11 {
            if failed(dev_set_sampler_state(
                self.dev,
                D3DVERTEXTEXTURESAMPLER0,
                SS[i],
                source_sampler[i],
            )) {
                return false;
            }
        }
        let render_values: [DWORD; 8] = [
            0,
            0,
            D3DZB_TRUE,
            D3DCMP_LESSEQUAL,
            1,
            D3DBLEND_SRCALPHA,
            D3DBLEND_INVSRCALPHA,
            D3DBLENDOP_ADD,
        ];
        for i in 0..8 {
            if failed(dev_set_render_state(self.dev, RS[i], render_values[i])) {
                return false;
            }
        }
        let stage_values: [DWORD; 8] = [
            D3DTOP_MODULATE,
            D3DTA_TEXTURE,
            D3DTA_DIFFUSE,
            D3DTOP_SELECTARG2,
            D3DTA_TEXTURE,
            D3DTA_DIFFUSE,
            0,
            D3DTTFF_DISABLE,
        ];
        for i in 0..8 {
            if failed(dev_set_texture_stage_state(
                self.dev,
                0,
                TS[i],
                stage_values[i],
            )) {
                return false;
            }
        }
        if failed(dev_set_texture_stage_state(
            self.dev,
            1,
            D3DTSS_COLOROP,
            D3DTOP_DISABLE,
        )) || failed(dev_set_texture_stage_state(
            self.dev,
            1,
            D3DTSS_ALPHAOP,
            D3DTOP_DISABLE,
        )) || failed(dev_set_vertex_shader(self.dev, smoke_vs))
            || failed(dev_set_pixel_shader(self.dev, std::ptr::null_mut()))
        {
            return false;
        }
        state.applied += 1;
        state.failed -= 1;
        true
    }
}

impl Drop for SmokeDraw {
    fn drop(&mut self) {
        unsafe {
            if self.saved {
                dev_set_pixel_shader(self.dev, self.ps);
                dev_set_vertex_shader(self.dev, self.vs);
                dev_set_vertex_declaration(self.dev, self.declaration);
                dev_set_vertex_shader_constant_f(self.dev, 220, self.constants.as_ptr(), 3);
                dev_set_texture(self.dev, 0, self.pixel_texture);
                dev_set_texture(self.dev, D3DVERTEXTEXTURESAMPLER0, self.vertex_texture);
                for i in 0..11 {
                    dev_set_sampler_state(
                        self.dev,
                        D3DVERTEXTEXTURESAMPLER0,
                        SS[i],
                        self.sampler[i],
                    );
                }
                for i in 0..8 {
                    dev_set_render_state(self.dev, RS[i], self.render[i]);
                }
                for s in 0..2 {
                    for i in 0..8 {
                        dev_set_texture_stage_state(self.dev, s as u32, TS[i], self.stages[s][i]);
                    }
                }
            }
            com_release(self.vs);
            com_release(self.ps);
            com_release(self.pixel_texture);
            com_release(self.vertex_texture);
            com_release(self.declaration);
        }
    }
}
