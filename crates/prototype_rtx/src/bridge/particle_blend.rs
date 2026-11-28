use crate::ffi::d3d9::{
    com_release, d3dvs_version, dev_get_render_state, dev_get_texture, dev_get_texture_stage_state,
    dev_get_vertex_shader, dev_set_render_state, dev_set_texture, dev_set_texture_stage_state,
    dev_set_vertex_shader, failed, D3DBLEND_INVSRCALPHA, D3DBLEND_ONE, D3DBLEND_SRCALPHA,
    D3DRS_DESTBLEND, D3DRS_SRCBLEND, D3DRS_TEXTUREFACTOR, D3DTA_TFACTOR, D3DTOP_SELECTARG1,
    D3DTSS_ALPHAARG1, D3DTSS_ALPHAARG2, D3DTSS_ALPHAOP, D3DTEXTURESTAGESTATETYPE, DWORD,
    IDirect3DBaseTexture9, IDirect3DDevice9, IDirect3DTexture9, IDirect3DVertexShader9,
};
use crate::ffi::d3dx9::{
    d3dx_buffer_ptr, d3dx_buffer_size, D3DXAssembleShader, D3DXDisassembleShader, ID3DXBuffer,
};
use crate::log_msg;
use std::ffi::CStr;

#[inline]
fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn contains_scratch_register(line: &str) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if is_word_byte(bytes[i]) {
            let start = i;
            while i < bytes.len() && is_word_byte(bytes[i]) {
                i += 1;
            }
            match &line[start..i] {
                "r30" | "r31" | "c255" => return true,
                _ => {}
            }
        } else {
            i += 1;
        }
    }
    false
}

fn contains_flow_or_relative(line: &str) -> bool {
    // Matches: ^\s*(call|callnz|ret|label|loop|endloop|rep|endrep|if|ifc|else|endif|break|breakc|breakp)\b|\bc\[
    let trimmed = line.trim_start();
    if !trimmed.is_empty() {
        let tb = trimmed.as_bytes();
        let mut end = 0;
        while end < tb.len() && is_word_byte(tb[end]) {
            end += 1;
        }
        if end > 0 {
            match &trimmed[..end] {
                "call" | "callnz" | "ret" | "label" | "loop" | "endloop" | "rep" | "endrep"
                | "if" | "ifc" | "else" | "endif" | "break" | "breakc" | "breakp" => return true,
                _ => {}
            }
        }
    }
    let bytes = line.as_bytes();
    for i in 0..bytes.len().saturating_sub(1) {
        if bytes[i] == b'c' && bytes[i + 1] == b'[' && (i == 0 || !is_word_byte(bytes[i - 1])) {
            return true;
        }
    }
    false
}

fn parse_dcl_color(line: &str) -> Option<&str> {
    // Matches: ^\s*dcl_color\s+(o[0-9]+)\s*$
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix("dcl_color")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let reg = rest.trim_start();
    let digits = reg.strip_prefix('o')?;
    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        Some(reg)
    } else {
        None
    }
}

fn replace_whole_word(line: &str, target: &str, replacement: &str) -> (String, bool) {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut replaced = false;
    let mut i = 0;
    while i < bytes.len() {
        if is_word_byte(bytes[i]) {
            let start = i;
            while i < bytes.len() && is_word_byte(bytes[i]) {
                i += 1;
            }
            let tok = &line[start..i];
            if tok == target {
                out.push_str(replacement);
                replaced = true;
            } else {
                out.push_str(tok);
            }
        } else {
            let ch = line[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    (out, replaced)
}

pub fn build_particle_residual_shader(input: &[DWORD], output: &mut Vec<DWORD>) -> bool {
    output.clear();
    if input.is_empty() || input[0] != d3dvs_version(3, 0) {
        return false;
    }
    let mut assembly: *mut ID3DXBuffer = std::ptr::null_mut();
    let hr = unsafe { D3DXDisassembleShader(input.as_ptr(), 0, std::ptr::null(), &mut assembly) };
    if failed(hr) || assembly.is_null() {
        return false;
    }
    let text = unsafe {
        let ptr = d3dx_buffer_ptr(assembly) as *const i8;
        let s = if ptr.is_null() {
            String::new()
        } else {
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        };
        com_release(assembly);
        s
    };

    // Strip annotations before recognizing registers. Scratch registers cannot
    // overlap any operand in the actual shader, including source reads.
    let mut body = String::with_capacity(text.len());
    let mut declarations: u32 = 0;
    let mut color = String::new();
    for raw_line in text.lines() {
        let line = match raw_line.find("//") {
            Some(pos) => &raw_line[..pos],
            None => raw_line,
        };
        if line.contains('#') {
            continue;
        }
        if contains_scratch_register(line) || contains_flow_or_relative(line) {
            return false;
        }
        if let Some(reg) = parse_dcl_color(line) {
            color.clear();
            color.push_str(reg);
            declarations += 1;
        }
        body.push_str(line);
        body.push('\n');
    }
    if declarations != 1 {
        return false;
    }

    let mut patched = String::with_capacity(body.len() + 128);
    let mut writes: u32 = 0;
    for line in body.lines() {
        if !line.contains("dcl_") {
            let (replaced_line, did_replace) = replace_whole_word(line, &color, "r31");
            if did_replace {
                writes += 1;
            }
            patched.push_str(&replaced_line);
        } else {
            patched.push_str(line);
        }
        patched.push('\n');
        if line.contains("vs_3_0") {
            patched.push_str("def c255, 1, 1, 1, 1\n");
        }
    }
    if writes == 0 {
        return false;
    }

    // COLOR0 is UNORM in Remix's vertex capture. Bound residual alpha before
    // multiplication; retain zero-alpha RGB as an additive contribution.
    patched.push_str("mov_sat r30.x, r31.w\nadd r30.x, c255.x, -r30.x\nmul ");
    patched.push_str(&color);
    patched.push_str(".xyz, r31, r30.x\nmov ");
    patched.push_str(&color);
    patched.push_str(".w, c255.x\n");

    let mut code: *mut ID3DXBuffer = std::ptr::null_mut();
    let mut errors: *mut ID3DXBuffer = std::ptr::null_mut();
    let hr = unsafe {
        D3DXAssembleShader(
            patched.as_ptr() as *const i8,
            patched.len() as u32,
            std::ptr::null(),
            std::ptr::null_mut(),
            0,
            &mut code,
            &mut errors,
        )
    };
    unsafe {
        if !errors.is_null() {
            if failed(hr) {
                let ptr = d3dx_buffer_ptr(errors) as *const i8;
                if !ptr.is_null() {
                    let msg = CStr::from_ptr(ptr).to_string_lossy();
                    log_msg!("[V30-BLEND] residual assembly: {}\n", msg);
                }
            }
            com_release(errors);
        }
        if failed(hr) || code.is_null() {
            com_release(code);
            return false;
        }
        let first = d3dx_buffer_ptr(code) as *const DWORD;
        let count = (d3dx_buffer_size(code) / 4) as usize;
        output.extend_from_slice(std::slice::from_raw_parts(first, count));
        com_release(code);
    }
    true
}

const ALPHA_STATES: [D3DTEXTURESTAGESTATETYPE; 3] = [
    D3DTSS_ALPHAOP,
    D3DTSS_ALPHAARG1,
    D3DTSS_ALPHAARG2,
];

pub struct ParticleBlendDraw {
    device: *mut IDirect3DDevice9,
    texture: *mut IDirect3DBaseTexture9,
    vertex: *mut IDirect3DVertexShader9,
    premultiplied: *mut IDirect3DTexture9,
    residual: *mut IDirect3DVertexShader9,
    src: DWORD,
    dst: DWORD,
    factor: DWORD,
    alpha: [DWORD; 3],
    changed: bool,
    ready: bool,
    extra: bool,
}

impl ParticleBlendDraw {
    pub fn new(device: *mut IDirect3DDevice9) -> Self {
        Self {
            device,
            texture: std::ptr::null_mut(),
            vertex: std::ptr::null_mut(),
            premultiplied: std::ptr::null_mut(),
            residual: std::ptr::null_mut(),
            src: 0,
            dst: 0,
            factor: 0,
            alpha: [0; 3],
            changed: false,
            ready: false,
            extra: false,
        }
    }

    pub unsafe fn apply(
        &mut self,
        straight: *mut IDirect3DTexture9,
        premultiplied: *mut IDirect3DTexture9,
        residual: *mut IDirect3DVertexShader9,
    ) -> bool {
        if self.changed || straight.is_null() || premultiplied.is_null() || residual.is_null() {
            return false;
        }
        if failed(dev_get_texture(self.device, 0, &mut self.texture))
            || failed(dev_get_vertex_shader(self.device, &mut self.vertex))
            || failed(dev_get_render_state(self.device, D3DRS_SRCBLEND, &mut self.src))
            || failed(dev_get_render_state(self.device, D3DRS_DESTBLEND, &mut self.dst))
            || failed(dev_get_render_state(
                self.device,
                D3DRS_TEXTUREFACTOR,
                &mut self.factor,
            ))
        {
            return false;
        }
        for i in 0..3 {
            if failed(dev_get_texture_stage_state(
                self.device,
                0,
                ALPHA_STATES[i],
                &mut self.alpha[i],
            )) {
                return false;
            }
        }
        self.changed = true;
        // Main pass: C * A * vertexAlpha + destination * (1-A*vertexAlpha).
        // Residual pass adds C*A*(1-vertexAlpha), recovering the original energy.
        if failed(dev_set_texture(
            self.device,
            0,
            straight as *mut IDirect3DBaseTexture9,
        )) || failed(dev_set_render_state(
            self.device,
            D3DRS_SRCBLEND,
            D3DBLEND_SRCALPHA,
        )) || failed(dev_set_render_state(
            self.device,
            D3DRS_DESTBLEND,
            D3DBLEND_INVSRCALPHA,
        )) {
            self.restore();
            return false;
        }
        self.premultiplied = premultiplied;
        self.residual = residual;
        self.ready = true;
        true
    }

    pub unsafe fn begin_residual(&mut self) -> bool {
        if !self.ready || self.extra {
            return false;
        }
        self.extra = true;
        if failed(dev_set_texture(
            self.device,
            0,
            self.premultiplied as *mut IDirect3DBaseTexture9,
        )) || failed(dev_set_vertex_shader(self.device, self.residual))
            || failed(dev_set_render_state(self.device, D3DRS_SRCBLEND, D3DBLEND_ONE))
            || failed(dev_set_render_state(self.device, D3DRS_DESTBLEND, D3DBLEND_ONE))
            || failed(dev_set_render_state(
                self.device,
                D3DRS_TEXTUREFACTOR,
                0xffff_ffff,
            ))
            || failed(dev_set_texture_stage_state(
                self.device,
                0,
                D3DTSS_ALPHAOP,
                D3DTOP_SELECTARG1,
            ))
            || failed(dev_set_texture_stage_state(
                self.device,
                0,
                D3DTSS_ALPHAARG1,
                D3DTA_TFACTOR,
            ))
        {
            self.restore();
            return false;
        }
        true
    }

    pub unsafe fn restore(&mut self) {
        if self.changed {
            dev_set_texture(self.device, 0, self.texture);
            dev_set_vertex_shader(self.device, self.vertex);
            dev_set_render_state(self.device, D3DRS_SRCBLEND, self.src);
            dev_set_render_state(self.device, D3DRS_DESTBLEND, self.dst);
            dev_set_render_state(self.device, D3DRS_TEXTUREFACTOR, self.factor);
            for i in 0..3 {
                dev_set_texture_stage_state(self.device, 0, ALPHA_STATES[i], self.alpha[i]);
            }
        }
        self.changed = false;
        self.ready = false;
    }
}

impl Drop for ParticleBlendDraw {
    fn drop(&mut self) {
        unsafe {
            self.restore();
            com_release(self.texture);
            com_release(self.vertex);
        }
    }
}
