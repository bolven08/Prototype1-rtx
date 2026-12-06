use crate::ffi::d3d9::{
    d3dcolor_argb, d3dps_version, d3dvs_version, make_fourcc, D3DBLENDOP_ADD, D3DBLEND_INVSRCALPHA,
    D3DBLEND_ONE, D3DBLEND_SRCALPHA, D3DDECLUSAGE_TEXCOORD, D3DFMT_A8B8G8R8, D3DFMT_DXT1,
    D3DFMT_DXT3, D3DFMT_DXT5, D3DPOOL_MANAGED, D3DSHADER_ADDRESSMODE_MASK, D3DSIO_COMMENT,
    D3DSIO_DCL, D3DSIO_END, D3DSIO_TEX, D3DSIO_TEXLDD, D3DSIO_TEXLDL, D3DSI_COMMENTSIZE_MASK,
    D3DSI_COMMENTSIZE_SHIFT, D3DSI_INSTLENGTH_MASK, D3DSI_INSTLENGTH_SHIFT, D3DSI_OPCODE_MASK,
    D3DSPR_INPUT, D3DSPR_OUTPUT, D3DSPR_SAMPLER, D3DSP_DCL_USAGEINDEX_MASK,
    D3DSP_DCL_USAGEINDEX_SHIFT, D3DSP_DCL_USAGE_MASK, D3DSP_REGNUM_MASK, D3DSP_REGTYPE_MASK,
    D3DSP_REGTYPE_MASK2, D3DSP_REGTYPE_SHIFT, D3DSP_REGTYPE_SHIFT2, D3DSURFACE_DESC,
    D3DUSAGE_RENDERTARGET, D3DVIEWPORT9, DWORD,
};

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RasterPass {
    None = 0,
    Depth = 1,
    AdditiveLight = 2,
    SoftEffect = 3,
    Backdrop = 4,
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapturedSprite {
    None = 0,
    StraightAlpha = 1,
    RgbAdditive = 2,
    AtlasFirstFrame = 3,
    TextureAlphaAdditive = 4,
}

#[inline]
pub fn is_captured_zfill_pair(ps: u64, vs: u64) -> bool {
    (ps == 0xEF278C5B532B80E4 && vs == 0x8B5F0F54DF022C14)
        || (ps == 0xCBCEF46BB22A3D94 && (vs == 0x67035272E57C73C5 || vs == 0x838300521A88A4D9))
}

/// Verified D331BE20 built-in PDDI `zfill_fp.cg` / `zfill_vp.cg` shader pair
/// (identical instructions to Steam 18E42195 `EF278C5B532B80E4 / 8B5F0F54DF022C14`,
/// hash differs solely due to embedded DBUG comments in the D331 binary).
#[inline]
pub fn is_d331_zfill_pair(ps: u64, vs: u64) -> bool {
    ps == 0xC3F63CFF91FCFBAF && vs == 0x7CB905B2EEEF8C88
}

#[inline]
pub fn is_captured_zfill_pair_ex(ps: u64, vs: u64, include_d331_zfill: bool) -> bool {
    is_captured_zfill_pair(ps, vs) || (include_d331_zfill && is_d331_zfill_pair(ps, vs))
}

#[inline]
pub fn is_captured_shadow_viewport(v: &D3DVIEWPORT9) -> bool {
    v.width == 1024
        && v.height == 1024
        && (v.x == 0 || v.x == 1024)
        && (v.y == 0 || v.y == 1024)
}

#[inline]
pub fn is_captured_shadow_target(d: &D3DSURFACE_DESC, color: DWORD, zwrite: DWORD) -> bool {
    let shadow_format =
        d.format == D3DFMT_A8B8G8R8 || d.format == make_fourcc(b'N', b'U', b'L', b'L');
    d.width == 2048
        && d.height == 2048
        && shadow_format
        && (d.usage & D3DUSAGE_RENDERTARGET) != 0
        && color == 0
        && zwrite != 0
}

#[inline]
pub fn verified_additive_pass(
    ps: u64,
    vs: u64,
    blend: DWORD,
    src: DWORD,
    dst: DWORD,
    op: DWORD,
    zwrite: DWORD,
) -> RasterPass {
    if blend == 0 || src != D3DBLEND_ONE || dst != D3DBLEND_ONE || op != D3DBLENDOP_ADD || zwrite != 0
    {
        return RasterPass::None;
    }
    if ps == 0x72F5EA366B1A4A7D && vs == 0xFDC52BE6B3BE23B5 {
        return RasterPass::AdditiveLight;
    }
    if (ps == 0x2075EF9EC6AB975A && vs == 0x4BC8BC9BF3F4BF99)
        || (ps == 0x949E8C98528D9AD4 && vs == 0x634C73BF0907833E)
    {
        return RasterPass::SoftEffect;
    }
    RasterPass::None
}

#[inline]
pub fn is_additive_pass_candidate(ps: u64) -> bool {
    ps == 0x72F5EA366B1A4A7D || ps == 0x2075EF9EC6AB975A || ps == 0x949E8C98528D9AD4
}

#[inline]
pub fn vehicle_paint_register(ps: u64) -> i32 {
    if ps == 0x2DA45388621A67BD || ps == 0xD4D7A6DAD9C5BAE3 {
        return 35;
    }
    if ps == 0x0A3F5D80DDEE8315 {
        return 47;
    }
    -1
}

#[inline]
pub fn solid_vehicle_register(ps: u64, vs: u64) -> i32 {
    if ps == 0x722295CE8D3AA377 && vs == 0xD7BE4CA0C33862D8 {
        return 46;
    }
    if ps == 0x667A659DE9E01E7D && vs == 0x265246B58C1C1FEF {
        return 49;
    }
    if ps == 0x786C0BC682120164 && vs == 0x80C869D45FC85C03 {
        return 44;
    }
    if ps == 0x0933AD1BAAF1A16E && vs == 0x4524E7D0225F7C48 {
        return 47;
    }
    -1
}

#[inline]
pub fn is_backdrop_material(ps: u64, vs: u64) -> bool {
    ps == 0x8F297D9055937476 && vs == 0x780059C2ECAF5BBE
}

/// Prototype skydome shader pair (daytime clouds + nighttime skydome, Sampler 1 albedo).
/// Matches `sun_bridge::observe_sky_sun` and `hooks::CameraDrawScope` non-scene sky pass.
#[inline]
pub fn is_sky_material(ps: u64, vs: u64) -> bool {
    ps == 0x1559_FD7C_EBA2_424E || vs == 0x7213_F080_B725_08C8
}

/// Returns `true` for any verified sky dome or distant horizon backdrop shader (by PS or VS)
/// that must ALWAYS keep its original programmable shaders for Remix sky tracking & UVs.
#[inline]
pub fn is_sky_or_backdrop_material(ps: u64, vs: u64) -> bool {
    is_sky_material(ps, vs)
        || is_backdrop_material(ps, vs)
        || ps == 0x8F29_7D90_5593_7476
        || vs == 0x7800_59C2_ECAF_5BBE
}

#[inline]
pub fn is_soft_sprite_pair(ps: u64, vs: u64) -> bool {
    (ps == 0xDC2F77B92AA081C8 && vs == 0x69EC92ACE408E2FA)
        || (ps == 0x2075EF9EC6AB975A && vs == 0x4BC8BC9BF3F4BF99)
        || (ps == 0x949E8C98528D9AD4 && vs == 0x634C73BF0907833E)
}

#[inline]
pub fn is_window_glow_pair(ps: u64, vs: u64) -> bool {
    ps == 0x1B6A87832A526035 && vs == 0x67035272E57C73C5
}

#[inline]
pub fn is_vertex_captured_fire(
    ps: u64,
    vs: u64,
    blend: DWORD,
    src: DWORD,
    dst: DWORD,
    op: DWORD,
    zwrite: DWORD,
) -> bool {
    ps == 0x2075EF9EC6AB975A
        && vs == 0x4BC8BC9BF3F4BF99
        && blend != 0
        && src == D3DBLEND_ONE
        && dst == D3DBLEND_ONE
        && op == D3DBLENDOP_ADD
        && zwrite == 0
}

#[inline]
pub fn is_depth_disabled_soft_sprite(
    ps: u64,
    vs: u64,
    blend: DWORD,
    src: DWORD,
    dst: DWORD,
    op: DWORD,
    zwrite: DWORD,
) -> bool {
    ps == 0x949E8C98528D9AD4
        && vs == 0x634C73BF0907833E
        && blend != 0
        && src == D3DBLEND_ONE
        && dst == D3DBLEND_ONE
        && op == D3DBLENDOP_ADD
        && zwrite == 0
}

#[inline]
pub fn vertex_captured_sprite(
    ps: u64,
    vs: u64,
    blend: DWORD,
    src: DWORD,
    dst: DWORD,
    op: DWORD,
    zwrite: DWORD,
) -> CapturedSprite {
    if blend == 0 || zwrite != 0 || op != D3DBLENDOP_ADD {
        return CapturedSprite::None;
    }
    if is_depth_disabled_soft_sprite(ps, vs, blend, src, dst, op, zwrite) {
        return CapturedSprite::TextureAlphaAdditive;
    }
    if ps == 0x2F8F7DD0F37D6005
        && vs == 0x835B1A03F39E086A
        && src == D3DBLEND_SRCALPHA
        && dst == D3DBLEND_INVSRCALPHA
    {
        return CapturedSprite::StraightAlpha;
    }
    if ps == 0x8EFEA3C6DEF7F748
        && vs == 0x29D7237D7CB07992
        && src == D3DBLEND_ONE
        && dst == D3DBLEND_ONE
    {
        return CapturedSprite::RgbAdditive;
    }
    if ((ps == 0xDC2F77B92AA081C8 && vs == 0x69EC92ACE408E2FA)
        || (ps == 0x5778B3E951E5F1E4 && vs == 0xA62E7C4848FB7150))
        && src == D3DBLEND_ONE
        && (dst == D3DBLEND_ONE || dst == D3DBLEND_INVSRCALPHA)
    {
        return CapturedSprite::AtlasFirstFrame;
    }
    CapturedSprite::None
}

#[inline]
pub fn is_rgb_only_additive_pair(ps: u64, vs: u64) -> bool {
    (ps == 0x2075EF9EC6AB975A && vs == 0x4BC8BC9BF3F4BF99)
        || (ps == 0x8EFEA3C6DEF7F748 && vs == 0x29D7237D7CB07992)
}

#[inline]
pub fn window_glow_intensity(enable: f32, global: f32, material: f32, factor: &mut DWORD) -> bool {
    if !enable.is_finite()
        || !global.is_finite()
        || !material.is_finite()
        || enable < 0.0
        || global < 0.0
        || material < 0.0
    {
        return false;
    }
    let intensity = enable * global * material;
    if !intensity.is_finite() {
        return false;
    }
    let value = (intensity.min(1.0) * 255.0 + 0.5) as u32;
    *factor = d3dcolor_argb(255, value, value, value);
    true
}

#[inline]
pub fn is_direct_sprite_pair(ps: u64, vs: u64) -> bool {
    (ps == 0x2F8F7DD0F37D6005 && vs == 0x835B1A03F39E086A)
        || (ps == 0x5778B3E951E5F1E4 && vs == 0xA62E7C4848FB7150)
        || (ps == 0x8EFEA3C6DEF7F748 && vs == 0x29D7237D7CB07992)
}

#[inline]
pub fn is_volume_smoke_pair(ps: u64, vs: u64) -> bool {
    ps == 0xFC631B227FDDF45E && vs == 0x5BD61BB06A9AF760
}

#[inline]
pub fn is_soft_sprite_blend(
    blend: DWORD,
    src: DWORD,
    dst: DWORD,
    op: DWORD,
    zwrite: DWORD,
) -> bool {
    blend != 0
        && src == D3DBLEND_ONE
        && (dst == D3DBLEND_ONE || dst == D3DBLEND_INVSRCALPHA)
        && op == D3DBLENDOP_ADD
        && zwrite == 0
}

#[inline]
pub fn pack_vehicle_paint(rgba: &[f32], packed: &mut DWORD) -> bool {
    if rgba.len() < 3 {
        return false;
    }
    let mut rgb = [0u32; 3];
    for i in 0..3 {
        if !rgba[i].is_finite() || rgba[i] < 0.0 || rgba[i] > 1.0 {
            return false;
        }
        rgb[i] = (rgba[i] * 255.0 + 0.5) as u32;
    }
    *packed = d3dcolor_argb(255, rgb[0], rgb[1], rgb[2]);
    true
}

#[inline]
pub fn is_vehicle_glass_pair(ps: u64, vs: u64) -> bool {
    vehicle_glass_registers(ps, vs).is_some()
}

/// Returns `(color_reg, opacity_reg, lod_reg)` for verified vehicle/helicopter cockpit glass pairs.
#[inline]
pub fn vehicle_glass_registers(ps: u64, vs: u64) -> Option<(u32, u32, u32)> {
    if ps == 0x9ACDD5C82A8C03CE && vs == 0x569AA5D7D2C6048B {
        return Some((50, 78, 68));
    }
    if ps == 0x75179F770E169287 && vs == 0xF644E22BCABB85DA {
        return Some((48, 68, 66));
    }
    None
}

/// Returns `p3dShader_LODGeo` PS constant register for military camo vehicle/helicopter shaders
/// whose `camo` DXT5 alpha stores a specular/reflection mask rather than opacity.
#[inline]
pub fn camo_vehicle_lod_register(ps: u64, vs: u64) -> i32 {
    if ps == 0x8AA2D72E70D57A70 && vs == 0xC5916DDFA80000CD {
        return 64;
    }
    if ps == 0x746DAB866A7430BD && vs == 0x55E5128A4650EC9C {
        return 65;
    }
    -1
}

/// Converts Prototype's channel-packed horizon backdrop mask texture (`8F297D9055937476`,
/// `s2` / `F92D4727F26FC333`) into a neutral slate-concrete urban skyline albedo while
/// preserving its exact alpha silhouette cutout (`oC0.w = r2.w`).
pub fn bake_backdrop_albedo(src_pixels: &[u32], dst_pixels: &mut Vec<u32>) {
    dst_pixels.clear();
    dst_pixels.reserve(src_pixels.len());
    for &px in src_pixels {
        let a = px & 0xFF00_0000;
        let r = ((px >> 16) & 0xFF) as f32;
        let g = ((px >> 8) & 0xFF) as f32;
        let b = (px & 0xFF) as f32;
        let mask_luma = (0.35 * r + 0.50 * g + 0.15 * b) / 255.0;
        let v = 66.0 + 48.0 * mask_luma.clamp(0.0, 1.0);
        let out_r = (v * 0.94).round().clamp(0.0, 255.0) as u32;
        let out_g = (v * 0.97).round().clamp(0.0, 255.0) as u32;
        let out_b = (v * 1.04).round().clamp(0.0, 255.0) as u32;
        dst_pixels.push(a | (out_r << 16) | (out_g << 8) | out_b);
    }
}

#[inline]
pub fn pack_glass_material(
    rgb: &[f32],
    opacity: f32,
    lod: f32,
    texture: &mut DWORD,
    factor: &mut DWORD,
) -> bool {
    if !opacity.is_finite()
        || !lod.is_finite()
        || !(0.0..=1.0).contains(&opacity)
        || !(0.0..=1.0).contains(&lod)
        || !pack_vehicle_paint(rgb, texture)
    {
        return false;
    }
    *texture = (*texture & 0x00ff_ffff) | (((opacity * 255.0 + 0.5) as DWORD) << 24);
    *factor = 0x00ff_ffff | (((lod * 255.0 + 0.5) as DWORD) << 24);
    true
}

#[inline]
pub fn is_managed_diagnostic_texture(d: &D3DSURFACE_DESC) -> bool {
    d.pool == D3DPOOL_MANAGED
        && d.usage == 0
        && d.width > 0
        && d.height > 0
        && d.width <= 2048
        && d.height <= 2048
        && (d.width as u64) * (d.height as u64) <= 1024 * 1024
        && (d.format == D3DFMT_DXT1 || d.format == D3DFMT_DXT3 || d.format == D3DFMT_DXT5)
}

#[inline]
pub fn is_planar_lod_pair(ps: u64, vs: u64) -> bool {
    vs == 0x5DF432AB7A629A90 && (ps == 0xEE360A1DF73901AD || ps == 0xC6861132781A82DD)
}

#[inline]
pub fn verified_albedo_sampler(ps: u64) -> i32 {
    if ps == 0x693A12B59715A972 {
        return 3;
    }
    if ps == 0x77021B5630174397 || ps == 0x0B584BAD6A40B197 {
        return 4;
    }
    if ps == 0xC47E4AD372BF2461 || ps == 0x8A85DCACD635C803 {
        return 5;
    }
    if ps == 0x1559FD7CEBA2424E {
        return 1;
    }
    if ps == 0x0897CAB6309AB058 {
        return 2;
    }
    if ps == 0x2AB0904D6806E008 || ps == 0x26632311C1D3EB18 || ps == 0x746DAB866A7430BD {
        return 5;
    }
    if ps == 0xB8CEA50E7314F106 || ps == 0x8AA2D72E70D57A70 {
        4
    } else {
        -1
    }
}

#[inline]
pub fn is_water_material_pair(ps: u64, vs: u64) -> bool {
    (ps == 0xA144955438BF455D && vs == 0x5EFC09D442557467)
        || (ps == 0x32D4BFB769F6C4BC && vs == 0x472411AEA125B1C0)
}

#[inline]
pub fn is_midground_pair(ps: u64, vs: u64) -> bool {
    vs == 0x04BF8D05C322A0D6 && (ps == 0x60F8D2801374E3BB || ps == 0xB1929B816C9FCB94)
}

#[inline]
pub fn is_opaque_midground(ps: u64, vs: u64, lod_alpha: f32) -> bool {
    is_midground_pair(ps, vs) && lod_alpha == 1.0
}

#[inline]
pub fn is_depth_color_prepass(ps: u64) -> bool {
    if ps == 0x4691885BD714772E {
        return true;
    }
    ps == 0x7290FA760AE1AC70
        || ps == 0x677981F2A264D94E
        || ps == 0xA3639441C2B1EC92
        || ps == 0xB2C01D3C827EDDFB
}

pub fn relocate_pixel_sampler0(input: &[DWORD], output: &mut Vec<DWORD>) -> bool {
    if input.is_empty() || input[0] != d3dps_version(3, 0) {
        return false;
    }
    let mut patched = input.to_vec();
    let mut declarations = 0u32;
    let mut fetches = 0u32;
    let mut ended = false;
    let mut original_declaration = 0usize;

    let mut handle_sampler = |at: usize, declaration: bool| -> bool {
        let token = input[at];
        let reg_type = ((token & D3DSP_REGTYPE_MASK) >> D3DSP_REGTYPE_SHIFT)
            | ((token & D3DSP_REGTYPE_MASK2) >> D3DSP_REGTYPE_SHIFT2);
        if reg_type != D3DSPR_SAMPLER {
            return declaration;
        }
        let number = token & D3DSP_REGNUM_MASK;
        if number == 15 || (token & D3DSHADER_ADDRESSMODE_MASK) != 0 {
            return false;
        }
        if number == 0 {
            patched[at] = (token & !D3DSP_REGNUM_MASK) | 15;
            if declaration {
                declarations += 1;
                original_declaration = at - 2;
            } else {
                fetches += 1;
            }
        }
        true
    };

    let mut i = 1usize;
    while i < input.len() {
        let instruction = input[i];
        let op = instruction & D3DSI_OPCODE_MASK;
        if op == D3DSIO_END {
            ended = i + 1 == input.len();
            break;
        }
        let n = if op == D3DSIO_COMMENT {
            ((instruction & D3DSI_COMMENTSIZE_MASK) >> D3DSI_COMMENTSIZE_SHIFT) as usize
        } else {
            ((instruction & D3DSI_INSTLENGTH_MASK) >> D3DSI_INSTLENGTH_SHIFT) as usize
        };
        if n > input.len() - i - 1 {
            return false;
        }
        if op == D3DSIO_DCL {
            if n != 2 || !handle_sampler(i + 2, true) {
                return false;
            }
        } else if op == D3DSIO_TEX || op == D3DSIO_TEXLDL || op == D3DSIO_TEXLDD {
            let expected_n = if op == D3DSIO_TEXLDD { 5 } else { 3 };
            if n != expected_n || !handle_sampler(i + 3, false) {
                return false;
            }
        }
        i += n + 1;
    }

    if !ended || declarations != 1 || fetches == 0 {
        return false;
    }
    patched.splice(
        original_declaration..original_declaration,
        input[original_declaration..original_declaration + 3]
            .iter()
            .copied(),
    );
    *output = patched;
    true
}

pub fn swap_planar_texcoord_semantics(
    input: &[DWORD],
    pixel: bool,
    output: &mut Vec<DWORD>,
) -> bool {
    let expected_ver = if pixel {
        d3dps_version(3, 0)
    } else {
        d3dvs_version(3, 0)
    };
    if input.is_empty() || input[0] != expected_ver {
        return false;
    }
    let mut changes = [0usize; 2];
    let mut counts = [0u32; 2];
    let mut ended = false;
    let mut i = 1usize;
    while i < input.len() {
        let instruction = input[i];
        let opcode = instruction & D3DSI_OPCODE_MASK;
        if opcode == D3DSIO_END {
            ended = i + 1 == input.len();
            break;
        }
        let length = if opcode == D3DSIO_COMMENT {
            ((instruction & D3DSI_COMMENTSIZE_MASK) >> D3DSI_COMMENTSIZE_SHIFT) as usize
        } else {
            ((instruction & D3DSI_INSTLENGTH_MASK) >> D3DSI_INSTLENGTH_SHIFT) as usize
        };
        if length > input.len() - i - 1 {
            return false;
        }
        if opcode == D3DSIO_DCL && length == 2 {
            let declaration = input[i + 1];
            let reg = input[i + 2];
            let reg_type = ((reg & D3DSP_REGTYPE_MASK) >> D3DSP_REGTYPE_SHIFT)
                | ((reg & D3DSP_REGTYPE_MASK2) >> D3DSP_REGTYPE_SHIFT2);
            let expected = if pixel { D3DSPR_INPUT } else { D3DSPR_OUTPUT };
            if reg_type == expected
                && (declaration & D3DSP_DCL_USAGE_MASK) == D3DDECLUSAGE_TEXCOORD as DWORD
            {
                let semantic =
                    ((declaration & D3DSP_DCL_USAGEINDEX_MASK) >> D3DSP_DCL_USAGEINDEX_SHIFT) as usize;
                if semantic < 2 {
                    changes[semantic] = i + 1;
                    counts[semantic] += 1;
                }
            }
        }
        i += length + 1;
    }
    if !ended || counts[0] != 1 || counts[1] != 1 {
        return false;
    }
    let mut patched = input.to_vec();
    for old in 0..2 {
        let at = changes[old];
        patched[at] = (patched[at] & !D3DSP_DCL_USAGEINDEX_MASK)
            | (((1 - old) as DWORD) << D3DSP_DCL_USAGEINDEX_SHIFT);
    }
    *output = patched;
    true
}
