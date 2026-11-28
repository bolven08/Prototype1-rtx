use crate::ffi::d3d9::{
    com_release, d3dvs_version, dev_create_vertex_shader, dev_get_device_caps,
    dev_get_pixel_shader, dev_get_pixel_shader_constant_f, dev_get_render_state,
    dev_get_sampler_state, dev_get_texture, dev_get_texture_stage_state,
    dev_get_vertex_declaration, dev_get_vertex_shader, dev_get_vertex_shader_constant_f,
    dev_set_pixel_shader, dev_set_render_state, dev_set_sampler_state, dev_set_texture,
    dev_set_texture_stage_state, dev_set_vertex_shader, dev_set_vertex_shader_constant_f, failed,
    res_get_type, succeeded, tex_get_level_desc, vdecl_get_declaration, D3DBLENDOP_ADD,
    D3DBLEND_ONE, D3DBLEND_SRCALPHA, D3DCAPS9, D3DDECLMETHOD_DEFAULT, D3DDECLTYPE_FLOAT2,
    D3DDECLTYPE_FLOAT4, D3DDECLTYPE_UBYTE4N, D3DDECLUSAGE_COLOR, D3DDECLUSAGE_POSITION,
    D3DDECLUSAGE_TEXCOORD, D3DDECL_END, D3DMCS_COLOR1, D3DRENDERSTATETYPE,
    D3DRS_ALPHABLENDENABLE, D3DRS_ALPHATESTENABLE, D3DRS_BLENDOP, D3DRS_COLORVERTEX,
    D3DRS_DESTBLEND, D3DRS_DIFFUSEMATERIALSOURCE, D3DRS_LIGHTING, D3DRS_SRCBLEND,
    D3DRS_ZWRITEENABLE, D3DRTYPE_TEXTURE, D3DSAMPLERSTATETYPE, D3DSAMP_ADDRESSU, D3DSAMP_ADDRESSV,
    D3DSAMP_ADDRESSW, D3DSAMP_BORDERCOLOR, D3DSAMP_MAGFILTER, D3DSAMP_MAXANISOTROPY,
    D3DSAMP_MAXMIPLEVEL, D3DSAMP_MINFILTER, D3DSAMP_MIPFILTER, D3DSAMP_MIPMAPLODBIAS,
    D3DSAMP_SRGBTEXTURE, D3DSURFACE_DESC, D3DTA_DIFFUSE, D3DTA_TEXTURE, D3DTEXTURESTAGESTATETYPE,
    D3DTOP_DISABLE, D3DTOP_SELECTARG1, D3DTOP_SELECTARG2, D3DTSS_ALPHAARG1, D3DTSS_ALPHAARG2,
    D3DTSS_ALPHAOP, D3DTSS_COLORARG1, D3DTSS_COLORARG2, D3DTSS_COLOROP, D3DTSS_TEXCOORDINDEX,
    D3DTSS_TEXTURETRANSFORMFLAGS, D3DTTFF_DISABLE, D3DUSAGE_DEPTHSTENCIL, D3DUSAGE_RENDERTARGET,
    D3DVERTEXELEMENT9, DWORD, IDirect3DBaseTexture9, IDirect3DDevice9, IDirect3DPixelShader9,
    IDirect3DTexture9, IDirect3DVertexDeclaration9, IDirect3DVertexShader9, MAXD3DDECLLENGTH,
};
use crate::ffi::d3dx9::{d3dx_buffer_ptr, D3DXAssembleShader, ID3DXBuffer};
use crate::log_msg;
use crate::scopes::ffp_texture_scope::SingleTextureScope;
use crate::sync::SrwLock;
use std::ffi::CStr;

const RENDER_STATES: [D3DRENDERSTATETYPE; 8] = [
    D3DRS_LIGHTING,
    D3DRS_ALPHATESTENABLE,
    D3DRS_ALPHABLENDENABLE,
    D3DRS_SRCBLEND,
    D3DRS_DESTBLEND,
    D3DRS_BLENDOP,
    D3DRS_COLORVERTEX,
    D3DRS_DIFFUSEMATERIALSOURCE,
];

const STAGE_STATES: [D3DTEXTURESTAGESTATETYPE; 8] = [
    D3DTSS_COLOROP,
    D3DTSS_COLORARG1,
    D3DTSS_COLORARG2,
    D3DTSS_ALPHAOP,
    D3DTSS_ALPHAARG1,
    D3DTSS_ALPHAARG2,
    D3DTSS_TEXCOORDINDEX,
    D3DTSS_TEXTURETRANSFORMFLAGS,
];

const SAMPLER_STATES: [D3DSAMPLERSTATETYPE; 11] = [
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

const WINDOW_SHADER: &str = "vs_3_0
dcl_position v0
dcl_texcoord v1
dcl_color v2
dcl_position o0
dcl_texcoord o1.xy
dcl_color o2
mul r0, c1, v0.y
mad r0, c0, v0.x, r0
mad r0, c2, v0.z, r0
add o0, r0, c3
mov o1.xy, v1
mul o2.xyz, v2, c250.x
mov o2.w, c250.y
";

struct WindowGlowState {
    vertex_shader: *mut IDirect3DVertexShader9,
    attempted: bool,
    seen: u32,
    applied: u32,
    failed: u32,
}

unsafe impl Send for WindowGlowState {}

impl WindowGlowState {
    const fn new() -> Self {
        Self {
            vertex_shader: std::ptr::null_mut(),
            attempted: false,
            seen: 0,
            applied: 0,
            failed: 0,
        }
    }
}

static STATE: SrwLock<WindowGlowState> = SrwLock::new(WindowGlowState::new());

unsafe fn ensure_resources(state: &mut WindowGlowState, device: *mut IDirect3DDevice9) -> bool {
    if state.attempted {
        return !state.vertex_shader.is_null();
    }
    state.attempted = true;
    let mut caps = D3DCAPS9::default();
    if failed(dev_get_device_caps(device, &mut caps))
        || caps.vertex_shader_version < d3dvs_version(3, 0)
        || caps.max_vertex_shader_const < 251
    {
        return false;
    }
    let mut code: *mut ID3DXBuffer = std::ptr::null_mut();
    let mut errors: *mut ID3DXBuffer = std::ptr::null_mut();
    let mut hr = D3DXAssembleShader(
        WINDOW_SHADER.as_ptr() as *const i8,
        WINDOW_SHADER.len() as u32,
        std::ptr::null(),
        std::ptr::null_mut(),
        0,
        &mut code,
        &mut errors,
    );
    if succeeded(hr) && !code.is_null() {
        hr = dev_create_vertex_shader(
            device,
            d3dx_buffer_ptr(code) as *const DWORD,
            &mut state.vertex_shader,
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
        log_msg!(
            "[V34-WINDOW] shader failure hr={:08X} {}\n",
            hr as u32,
            err_msg
        );
    }
    com_release(code);
    com_release(errors);
    !state.vertex_shader.is_null()
}

pub fn reset_window_glow() {
    let mut state = STATE.write();
    unsafe { com_release(state.vertex_shader) };
    state.vertex_shader = std::ptr::null_mut();
    state.attempted = false;
    state.seen = 0;
    state.applied = 0;
    state.failed = 0;
}

pub fn report_window_glow() {
    let mut state = STATE.write();
    if state.seen != 0 {
        log_msg!(
            "[V34-WINDOW] seen={} converted={} failed={}\n",
            state.seen,
            state.applied,
            state.failed
        );
    }
    state.seen = 0;
    state.applied = 0;
    state.failed = 0;
}

pub struct WindowGlowDraw {
    device: *mut IDirect3DDevice9,
    textures: SingleTextureScope<*mut IDirect3DDevice9>,
    vertex: *mut IDirect3DVertexShader9,
    pixel: *mut IDirect3DPixelShader9,
    texture: *mut IDirect3DBaseTexture9,
    render: [DWORD; 8],
    stages: [[DWORD; 8]; 2],
    sampler: [DWORD; 11],
    control: [f32; 4],
    changed: bool,
}

impl WindowGlowDraw {
    pub fn new(device: *mut IDirect3DDevice9) -> Self {
        Self {
            device,
            textures: SingleTextureScope::new(device),
            vertex: std::ptr::null_mut(),
            pixel: std::ptr::null_mut(),
            texture: std::ptr::null_mut(),
            render: [0; 8],
            stages: [[0; 8]; 2],
            sampler: [0; 11],
            control: [0.0; 4],
            changed: false,
        }
    }

    pub unsafe fn apply(&mut self) -> bool {
        let mut state = STATE.write();
        state.seen += 1;
        state.failed += 1;

        let mut decl: *mut IDirect3DVertexDeclaration9 = std::ptr::null_mut();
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
                type_: D3DDECLTYPE_UBYTE4N,
                method: D3DDECLMETHOD_DEFAULT,
                usage: D3DDECLUSAGE_COLOR,
                usage_index: 0,
            },
            D3DVERTEXELEMENT9 {
                stream: 0,
                offset: 20,
                type_: D3DDECLTYPE_FLOAT2,
                method: D3DDECLMETHOD_DEFAULT,
                usage: D3DDECLUSAGE_TEXCOORD,
                usage_index: 0,
            },
            D3DDECL_END,
        ];
        let mut valid = succeeded(dev_get_vertex_declaration(self.device, &mut decl))
            && !decl.is_null()
            && succeeded(vdecl_get_declaration(decl, elements.as_mut_ptr(), &mut count))
            && count == 4
            && elements[..4] == expected;
        com_release(decl);
        if !valid {
            return false;
        }

        let mut zwrite: DWORD = 1;
        for i in 0..8 {
            if failed(dev_get_render_state(
                self.device,
                RENDER_STATES[i],
                &mut self.render[i],
            )) {
                return false;
            }
        }
        if self.render[2] == 0
            || self.render[3] != D3DBLEND_ONE
            || self.render[4] != D3DBLEND_ONE
            || self.render[5] != D3DBLENDOP_ADD
            || failed(dev_get_render_state(
                self.device,
                D3DRS_ZWRITEENABLE,
                &mut zwrite,
            ))
            || zwrite != 0
        {
            return false;
        }

        let mut enable = [0.0f32; 4];
        let mut global = [0.0f32; 4];
        let mut material = [0.0f32; 4];
        if failed(dev_get_pixel_shader_constant_f(
            self.device,
            8,
            enable.as_mut_ptr(),
            1,
        )) || failed(dev_get_pixel_shader_constant_f(
            self.device,
            9,
            global.as_mut_ptr(),
            1,
        )) || failed(dev_get_pixel_shader_constant_f(
            self.device,
            11,
            material.as_mut_ptr(),
            1,
        )) {
            return false;
        }
        for v in [enable[0], global[0], material[0]] {
            if !v.is_finite() || v < -0.05 || v > 64.0 {
                return false;
            }
        }
        let intensity = enable[0].max(0.0) * global[0].max(0.0) * material[0].max(0.0);
        if !intensity.is_finite() {
            return false;
        }
        // Vertex capture stores COLOR0 as UNORM; preserve the explicit saturation
        // already used by the previous window route, rather than altering global light.
        let control = [intensity.min(1.0), 1.0, 0.0, 0.0];

        let mut source: *mut IDirect3DBaseTexture9 = std::ptr::null_mut();
        if failed(dev_get_texture(self.device, 1, &mut source)) || source.is_null() {
            return false;
        }
        let mut desc = D3DSURFACE_DESC::default();
        valid = res_get_type(source) == D3DRTYPE_TEXTURE
            && succeeded(tex_get_level_desc(
                source as *mut IDirect3DTexture9,
                0,
                &mut desc,
            ))
            && (desc.usage & (D3DUSAGE_RENDERTARGET | D3DUSAGE_DEPTHSTENCIL)) == 0
            && ensure_resources(&mut state, self.device);
        if !valid {
            com_release(source);
            return false;
        }

        let mut source_sampler = [0u32; 11];
        valid = succeeded(dev_get_vertex_shader(self.device, &mut self.vertex))
            && succeeded(dev_get_pixel_shader(self.device, &mut self.pixel))
            && succeeded(dev_get_texture(self.device, 0, &mut self.texture))
            && succeeded(dev_get_vertex_shader_constant_f(
                self.device,
                250,
                self.control.as_mut_ptr(),
                1,
            ));
        for i in 0..11 {
            if !valid {
                break;
            }
            valid = succeeded(dev_get_sampler_state(
                self.device,
                0,
                SAMPLER_STATES[i],
                &mut self.sampler[i],
            )) && succeeded(dev_get_sampler_state(
                self.device,
                1,
                SAMPLER_STATES[i],
                &mut source_sampler[i],
            ));
        }
        for s in 0..2 {
            for i in 0..8 {
                if !valid {
                    break;
                }
                valid = succeeded(dev_get_texture_stage_state(
                    self.device,
                    s as u32,
                    STAGE_STATES[i],
                    &mut self.stages[s][i],
                ));
            }
        }
        if !valid {
            com_release(source);
            return false;
        }

        let vertex_shader = state.vertex_shader;
        self.changed = true;
        valid = succeeded(dev_set_texture(self.device, 0, source));
        com_release(source);
        for i in 0..11 {
            if !valid {
                break;
            }
            valid = succeeded(dev_set_sampler_state(
                self.device,
                0,
                SAMPLER_STATES[i],
                source_sampler[i],
            ));
        }
        // RGB is ONLY the game's per-window colour. The texture contributes ONLY
        // alpha via SRCALPHA/ONE: alphaMask * vertexColour * lightIntensity.
        let stage0: [DWORD; 8] = [
            D3DTOP_SELECTARG2,
            D3DTA_TEXTURE,
            D3DTA_DIFFUSE,
            D3DTOP_SELECTARG1,
            D3DTA_TEXTURE,
            D3DTA_DIFFUSE,
            0,
            D3DTTFF_DISABLE,
        ];
        let render: [DWORD; 8] = [
            0,
            0,
            1,
            D3DBLEND_SRCALPHA,
            D3DBLEND_ONE,
            D3DBLENDOP_ADD,
            1,
            D3DMCS_COLOR1,
        ];
        for i in 0..8 {
            if !valid {
                break;
            }
            valid = succeeded(dev_set_texture_stage_state(
                self.device,
                0,
                STAGE_STATES[i],
                stage0[i],
            )) && succeeded(dev_set_render_state(
                self.device,
                RENDER_STATES[i],
                render[i],
            ));
        }
        valid = valid
            && succeeded(dev_set_texture_stage_state(
                self.device,
                1,
                D3DTSS_COLOROP,
                D3DTOP_DISABLE,
            ))
            && succeeded(dev_set_texture_stage_state(
                self.device,
                1,
                D3DTSS_ALPHAOP,
                D3DTOP_DISABLE,
            ))
            && succeeded(dev_set_vertex_shader_constant_f(
                self.device,
                250,
                control.as_ptr(),
                1,
            ))
            && succeeded(dev_set_vertex_shader(self.device, vertex_shader))
            && succeeded(dev_set_pixel_shader(self.device, std::ptr::null_mut()))
            && self.textures.apply();
        if !valid {
            self.restore();
            return false;
        }
        state.applied += 1;
        state.failed -= 1;
        true
    }

    pub unsafe fn restore(&mut self) {
        if !self.changed {
            return;
        }
        self.textures.restore();
        dev_set_texture(self.device, 0, self.texture);
        dev_set_vertex_shader(self.device, self.vertex);
        dev_set_pixel_shader(self.device, self.pixel);
        dev_set_vertex_shader_constant_f(self.device, 250, self.control.as_ptr(), 1);
        for i in 0..8 {
            dev_set_render_state(self.device, RENDER_STATES[i], self.render[i]);
        }
        for s in 0..2 {
            for i in 0..8 {
                dev_set_texture_stage_state(self.device, s as u32, STAGE_STATES[i], self.stages[s][i]);
            }
        }
        for i in 0..11 {
            dev_set_sampler_state(self.device, 0, SAMPLER_STATES[i], self.sampler[i]);
        }
        self.changed = false;
    }
}

impl Drop for WindowGlowDraw {
    fn drop(&mut self) {
        unsafe {
            self.restore();
            com_release(self.vertex);
            com_release(self.pixel);
            com_release(self.texture);
        }
    }
}
