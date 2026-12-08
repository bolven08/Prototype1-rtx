use crate::bridge::vram_guard::{
    defer_com_release, is_transition_cooldown_active, select_lru_evict_slot,
    try_acquire_heavy_texture_budget, DEFAULT_RETIRE_DELAY_FRAMES,
};
use crate::ffi::d3d9::{
    com_add_ref, com_release, dev_create_texture, dev_create_vertex_declaration,
    dev_create_vertex_shader, dev_get_pixel_shader, dev_get_pixel_shader_constant_f,
    dev_get_render_state, dev_get_sampler_state, dev_get_scissor_rect, dev_get_texture,
    dev_get_texture_stage_state, dev_get_transform, dev_get_vertex_declaration,
    dev_get_vertex_shader, dev_get_vertex_shader_constant_f, dev_set_pixel_shader,
    dev_set_render_state, dev_set_sampler_state, dev_set_scissor_rect, dev_set_texture,
    dev_set_texture_stage_state, dev_set_transform, dev_set_vertex_declaration,
    dev_set_vertex_shader, dev_set_vertex_shader_constant_f, failed, res_get_type, succeeded,
    tex_get_level_count, tex_get_level_desc, tex_lock_rect, tex_unlock_rect, vdecl_get_declaration,
    D3DBLENDOP_ADD, D3DBLEND_ONE, D3DBLEND_SRCALPHA, D3DDECLTYPE_FLOAT1, D3DDECLTYPE_FLOAT2,
    D3DDECLTYPE_FLOAT3, D3DDECLTYPE_FLOAT4, D3DDECLTYPE_UBYTE4N, D3DDECLUSAGE_COLOR,
    D3DDECLUSAGE_NORMAL, D3DDECLUSAGE_POSITION, D3DDECLUSAGE_TEXCOORD, D3DDECL_END, D3DFMT_A8,
    D3DFMT_A8B8G8R8, D3DFMT_A8R8G8B8, D3DFMT_DXT1, D3DFMT_DXT3, D3DFMT_DXT5, D3DFMT_X8R8G8B8,
    D3DLOCKED_RECT, D3DLOCK_READONLY, D3DMATRIX, D3DMCS_COLOR1, D3DPOOL_MANAGED,
    D3DRENDERSTATETYPE, D3DRS_ALPHABLENDENABLE, D3DRS_ALPHATESTENABLE, D3DRS_BLENDOP,
    D3DRS_COLORVERTEX, D3DRS_DEPTHBIAS, D3DRS_DESTBLEND, D3DRS_DIFFUSEMATERIALSOURCE,
    D3DRS_LIGHTING, D3DRS_SCISSORTESTENABLE, D3DRS_SRCBLEND, D3DRS_ZWRITEENABLE, D3DRTYPE_TEXTURE,
    D3DSAMPLERSTATETYPE, D3DSAMP_ADDRESSU, D3DSAMP_ADDRESSV, D3DSAMP_ADDRESSW, D3DSAMP_BORDERCOLOR,
    D3DSAMP_MAGFILTER, D3DSAMP_MAXANISOTROPY, D3DSAMP_MAXMIPLEVEL, D3DSAMP_MINFILTER,
    D3DSAMP_MIPFILTER, D3DSAMP_MIPMAPLODBIAS, D3DSAMP_SRGBTEXTURE, D3DSURFACE_DESC,
    D3DTADDRESS_CLAMP, D3DTADDRESS_WRAP, D3DTA_DIFFUSE, D3DTA_TEXTURE, D3DTEXF_LINEAR,
    D3DTEXTURESTAGESTATETYPE, D3DTOP_DISABLE, D3DTOP_MODULATE, D3DTOP_SELECTARG2, D3DTS_TEXTURE0,
    D3DTSS_ALPHAARG1, D3DTSS_ALPHAARG2, D3DTSS_ALPHAOP, D3DTSS_COLORARG1, D3DTSS_COLORARG2,
    D3DTSS_COLOROP, D3DTSS_TEXCOORDINDEX, D3DTSS_TEXTURETRANSFORMFLAGS, D3DTTFF_COUNT2,
    D3DTTFF_DISABLE, D3DVERTEXELEMENT9, DWORD,
    IDirect3DBaseTexture9, IDirect3DDevice9, IDirect3DPixelShader9, IDirect3DTexture9,
    IDirect3DVertexDeclaration9, IDirect3DVertexShader9, MAXD3DDECLLENGTH,
};
use crate::ffi::d3dx9::{
    d3dx_buffer_ptr, D3DXCompileShader, D3DXMACRO, D3DXSHADER_OPTIMIZATION_LEVEL3, ID3DXBuffer,
};
use crate::log_msg;
use crate::math::bc_image::decode_bc_image;
use crate::scopes::ffp_texture_scope::SingleTextureScope;
use crate::sync::SrwLock;
use std::ffi::CStr;
use std::io::Write;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::System::SystemInformation::GetTickCount;

// Bounded approximation: the game's room pattern spans 1024x128 UV cells.
// Repeat an 8x8 sample here, with 64 texels per mask tile. Empty (zero-alpha)
// walls live in a separate zero-VRAM table so only actually lit facades allocate
// D3D9 textures (~130-160 MiB in dense night Manhattan; strictly capped at 256
// slots with 48 reserved for LOD skyscrapers). No mesh readback or per-frame bake.
const SIDE: u32 = 512;
const TILES: u32 = 8;
const LOCAL_SIDE: u32 = SIDE / TILES;
pub const HORIZON_SIDE: u32 = 1024;
const HORIZON_STRIPS: u32 = 8;
const HORIZON_ENTRY_EST_BYTES: u64 = ((HORIZON_SIDE as u64) * (HORIZON_SIDE as u64) * 4 * 4) / 3;

const RS: [D3DRENDERSTATETYPE; 11] = [
    D3DRS_LIGHTING,
    D3DRS_ALPHATESTENABLE,
    D3DRS_ALPHABLENDENABLE,
    D3DRS_SRCBLEND,
    D3DRS_DESTBLEND,
    D3DRS_BLENDOP,
    D3DRS_COLORVERTEX,
    D3DRS_DIFFUSEMATERIALSOURCE,
    D3DRS_ZWRITEENABLE,
    D3DRS_SCISSORTESTENABLE,
    D3DRS_DEPTHBIAS,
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

const FACADE_SHADER_SOURCE: &str = r#"
#ifdef HORIZON
float4 wvp[4]:register(c0);
float4 eye_obj:register(c38);
#elif defined(LOD)
float4 wm[4]:register(c4); float4 wvp[4]:register(c0);
#else
float4 wm[4]:register(c0); float4 wvp[4]:register(c4);
float4 decay[6]:register(c13);
#endif
float4 tint:register(c250);
struct Input {float4 p:POSITION0;float2 uv:TEXCOORD0;float3 n:NORMAL0;float4 color:COLOR0;};
struct Output {float4 p:POSITION0;float2 uv:TEXCOORD0;float4 color:COLOR0;};
Output main(Input v){
#ifdef HORIZON
    float3 to_eye=eye_obj.xyz-v.p.xyz;
    float d=max(length(to_eye),.001);
    float3 p=v.p.xyz+(to_eye/d)*min(1.5,d*.05);
#elif defined(LOD)
    float3 wn=v.n.x*wm[0].xyz+v.n.y*wm[1].xyz+v.n.z*wm[2].xyz;
    float3 p=v.p.xyz+v.n*(.04/max(length(wn),.0001));
#else
    float3 wn=v.n.x*wm[0].xyz+v.n.y*wm[1].xyz+v.n.z*wm[2].xyz;
    float3 p=v.p.xyz+v.n*(.015/max(length(wn),.0001));
#endif
    Output o;o.p=p.x*wvp[0]+p.y*wvp[1]+p.z*wvp[2]+wvp[3];
    float damage=0;
#if !defined(LOD) && !defined(HORIZON)
    float3 world=(v.p.x*wm[0]+v.p.y*wm[1]+v.p.z*wm[2]+wm[3]).xyz;
    for(int i=0;i<6;++i)damage+=saturate(1-length(world.xz-decay[i].xy)*decay[i].z);
#endif
    o.uv=v.uv;
    o.color=float4(tint.rgb,tint.a*(1-saturate(damage)));return o;
}"#;

#[derive(Default)]
struct Image {
    w: u32,
    h: u32,
    hash: u64,
    pixels: Vec<u32>,
}

impl Image {
    #[inline]
    fn at(&self, x: u32, y: u32) -> u32 {
        self.pixels[((y % self.h) * self.w + (x % self.w)) as usize]
    }

    fn channel(&self, u: f32, v: f32, shift: u32) -> f32 {
        let x = (u - u.floor()) * (self.w as f32) - 0.5;
        let y = (v - v.floor()) * (self.h as f32) - 0.5;
        let ix = x.floor() as i32;
        let iy = y.floor() as i32;
        let wi = self.w as i32;
        let hi = self.h as i32;
        let sample = |dx: i32, dy: i32| -> f32 {
            let sx = ((ix + dx + wi) % wi) as u32;
            let sy = ((iy + dy + hi) % hi) as u32;
            ((self.at(sx, sy) >> shift) & 255) as f32 / 255.0
        };
        let fx = x - (ix as f32);
        let fy = y - (iy as f32);
        (sample(0, 0) * (1.0 - fx) + sample(1, 0) * fx) * (1.0 - fy)
            + (sample(0, 1) * (1.0 - fx) + sample(1, 1) * fx) * fy
    }

    #[inline]
    fn alpha(&self, u: f32, v: f32) -> f32 {
        self.channel(u, v, 24)
    }
}

unsafe fn read_managed(t: *mut IDirect3DTexture9, im: &mut Image, decode: bool) -> bool {
    let mut d = D3DSURFACE_DESC::default();
    if failed(tex_get_level_desc(t, 0, &mut d))
        || d.pool != D3DPOOL_MANAGED
        || d.usage != 0
        || d.width == 0
        || d.height == 0
        || d.width > 1024
        || d.height > 1024
    {
        return false;
    }
    let bc: u32 = if d.format == D3DFMT_DXT1 {
        1
    } else if d.format == D3DFMT_DXT3 {
        2
    } else if d.format == D3DFMT_DXT5 {
        3
    } else {
        0
    };
    if bc == 0
        && d.format != D3DFMT_A8
        && d.format != D3DFMT_A8R8G8B8
        && d.format != D3DFMT_A8B8G8R8
        && d.format != D3DFMT_X8R8G8B8
    {
        return false;
    }
    im.w = d.width;
    im.h = d.height;
    im.hash = 14695981039346656037u64;
    if decode {
        im.pixels.resize((im.w as usize) * (im.h as usize), 0);
    }
    let mut lock = D3DLOCKED_RECT::default();
    if failed(tex_lock_rect(t, 0, &mut lock, std::ptr::null(), D3DLOCK_READONLY)) {
        return false;
    }
    let row_bytes = if bc != 0 {
        ((d.width + 3) / 4) * (if bc == 1 { 8 } else { 16 })
    } else {
        d.width * (if d.format == D3DFMT_A8 { 1 } else { 4 })
    };
    if lock.p_bits.is_null() || lock.pitch < row_bytes as i32 {
        tex_unlock_rect(t, 0);
        return false;
    }
    let rows = if bc != 0 { (im.h + 3) / 4 } else { im.h };
    let base = lock.p_bits as *const u8;
    let pitch = lock.pitch as usize;
    for y in 0..rows {
        let row = std::slice::from_raw_parts(base.add((y as usize) * pitch), row_bytes as usize);
        for &b in row {
            im.hash ^= b as u64;
            im.hash = im.hash.wrapping_mul(1099511628211u64);
        }
    }
    if !decode {
        return succeeded(tex_unlock_rect(t, 0));
    }
    if bc != 0 {
        let total_bytes = (rows as usize - 1) * pitch + row_bytes as usize;
        let data = std::slice::from_raw_parts(base, total_bytes);
        decode_bc_image(data, pitch, bc, im.w, im.h, &mut im.pixels);
        return succeeded(tex_unlock_rect(t, 0));
    }
    for y in 0..im.h {
        let row_ptr = base.add((y as usize) * pitch);
        for x in 0..im.w {
            let value = if d.format == D3DFMT_A8 {
                ((*row_ptr.add(x as usize) as u32) << 24) | 0x00ff_ffff
            } else {
                let mut v = 0u32;
                std::ptr::copy_nonoverlapping(
                    row_ptr.add((x as usize) * 4),
                    (&mut v as *mut u32) as *mut u8,
                    4,
                );
                if d.format == D3DFMT_A8B8G8R8 {
                    v = (v & 0xff00_ff00) | ((v & 255) << 16) | ((v >> 16) & 255);
                }
                if d.format == D3DFMT_X8R8G8B8 {
                    v |= 0xff00_0000;
                }
                v
            };
            im.pixels[(y as usize) * (im.w as usize) + (x as usize)] = value;
        }
    }
    succeeded(tex_unlock_rect(t, 0))
}

#[derive(Clone, Copy)]
struct Entry {
    normal: *mut IDirect3DTexture9,
    noise: *mut IDirect3DTexture9,
    light_map: *mut IDirect3DTexture9,
    result: *mut IDirect3DTexture9,
    next: Option<usize>,
    bucket: usize,
    empty: bool,
    controls: [f32; 3],
    used: u32,
    drawn: u32,
    checked: DWORD,
    normal_hash: u64,
    noise_hash: u64,
    light_hash: u64,
}

unsafe impl Send for Entry {}

impl Entry {
    const fn new() -> Self {
        Self {
            normal: std::ptr::null_mut(),
            noise: std::ptr::null_mut(),
            light_map: std::ptr::null_mut(),
            result: std::ptr::null_mut(),
            next: None,
            bucket: 0,
            empty: false,
            controls: [0.0; 3],
            used: 0,
            drawn: 0,
            checked: 0,
            normal_hash: 0,
            noise_hash: 0,
            light_hash: 0,
        }
    }

    unsafe fn clear_immediate(&mut self) {
        com_release(self.normal);
        com_release(self.noise);
        com_release(self.light_map);
        com_release(self.result);
        self.normal = std::ptr::null_mut();
        self.noise = std::ptr::null_mut();
        self.light_map = std::ptr::null_mut();
        self.result = std::ptr::null_mut();
        self.next = None;
    }

    unsafe fn release_sources_deferred(&mut self, frame: u32) {
        if !self.normal.is_null() {
            defer_com_release(self.normal, frame, DEFAULT_RETIRE_DELAY_FRAMES);
            self.normal = std::ptr::null_mut();
        }
        if !self.noise.is_null() {
            defer_com_release(self.noise, frame, DEFAULT_RETIRE_DELAY_FRAMES);
            self.noise = std::ptr::null_mut();
        }
        if !self.light_map.is_null() {
            defer_com_release(self.light_map, frame, DEFAULT_RETIRE_DELAY_FRAMES);
            self.light_map = std::ptr::null_mut();
        }
    }

    unsafe fn clear_deferred(&mut self, frame: u32) {
        self.release_sources_deferred(frame);
        if !self.result.is_null() {
            defer_com_release(self.result, frame, DEFAULT_RETIRE_DELAY_FRAMES);
            self.result = std::ptr::null_mut();
        }
        self.next = None;
    }
}

/// Zero-VRAM record for windowless / zero-alpha facade masks so they never allocate 512x512
/// D3D9 textures or displace lit skyscrapers from the main `FACADE_CACHE_SIZE` pool.
#[derive(Clone, Copy)]
struct EmptyEntry {
    normal: *mut IDirect3DTexture9,
    noise: *mut IDirect3DTexture9,
    light_map: *mut IDirect3DTexture9,
    next: Option<usize>,
    bucket: usize,
    controls: [f32; 3],
    used: u32,
    checked: DWORD,
    normal_hash: u64,
    noise_hash: u64,
    light_hash: u64,
}

unsafe impl Send for EmptyEntry {}

impl EmptyEntry {
    const fn new() -> Self {
        Self {
            normal: std::ptr::null_mut(),
            noise: std::ptr::null_mut(),
            light_map: std::ptr::null_mut(),
            next: None,
            bucket: 0,
            controls: [0.0; 3],
            used: 0,
            checked: 0,
            normal_hash: 0,
            noise_hash: 0,
            light_hash: 0,
        }
    }

    #[inline]
    fn occupied(&self) -> bool {
        !self.normal.is_null()
    }

    unsafe fn clear_immediate(&mut self) {
        com_release(self.normal);
        com_release(self.noise);
        com_release(self.light_map);
        self.normal = std::ptr::null_mut();
        self.noise = std::ptr::null_mut();
        self.light_map = std::ptr::null_mut();
        self.next = None;
    }

    unsafe fn clear_deferred(&mut self, frame: u32) {
        if !self.normal.is_null() {
            defer_com_release(self.normal, frame, DEFAULT_RETIRE_DELAY_FRAMES);
            self.normal = std::ptr::null_mut();
        }
        if !self.noise.is_null() {
            defer_com_release(self.noise, frame, DEFAULT_RETIRE_DELAY_FRAMES);
            self.noise = std::ptr::null_mut();
        }
        if !self.light_map.is_null() {
            defer_com_release(self.light_map, frame, DEFAULT_RETIRE_DELAY_FRAMES);
            self.light_map = std::ptr::null_mut();
        }
        self.next = None;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MaskLookup {
    Slot(usize),
    Empty,
    Miss,
}

#[derive(Clone, Copy)]
struct DeclCacheEntry {
    decl: *mut IDirect3DVertexDeclaration9,
    kind: u8, // 0 = invalid, 1 = near valid, 2 = lod valid
}

unsafe impl Send for DeclCacheEntry {}

impl DeclCacheEntry {
    const fn empty() -> Self {
        Self {
            decl: std::ptr::null_mut(),
            kind: 0,
        }
    }
}

// V60.3: Strict bounded partitioned LRU facade texture pool (208 near + 48 dedicated LOD = 256
// slots; ~130-160 MiB typical at night since empty walls live in a separate zero-VRAM table)
// + in-place texture reuse + camera-invariant control quantization + same-source ToD fallback.
// Fixes night Manhattan window pop-in (`capture_20261206_201057_289`: 149 unique keys/frame had
// overflowed the old 64-slot pool where 22 slots were wasted on empty walls and LOD got 0/153).
pub const FACADE_CACHE_SIZE: usize = 256;
pub const FACADE_LOD_RESERVED_SLOTS: usize = 48;
pub const FACADE_NEAR_SLOTS: usize = FACADE_CACHE_SIZE - FACADE_LOD_RESERVED_SLOTS;
pub const FACADE_EMPTY_CACHE_SIZE: usize = 512;
const FACADE_BUCKETS: usize = 512;
const MAX_BUILDS_PER_FRAME: u32 = 1;
const MAX_EMPTY_PROBES_PER_FRAME: u32 = 6;
const MIN_EVICT_AGE_FRAMES: u32 = DEFAULT_RETIRE_DELAY_FRAMES;
const RECHECK_INTERVAL_MS: DWORD = 60_000;
const FACADE_ENTRY_EST_BYTES: u64 = ((SIDE as u64) * (SIDE as u64) * 4 * 4) / 3;

/// Disjoint slot range inside `FacadeState::cache` so near facades (`6E33/3E71/A318`) drawn early
/// in a frame can never starve distant LOD skyscrapers (`60F8`) drawn last.
#[inline]
pub const fn facade_partition_range(lod: bool) -> (usize, usize) {
    if lod {
        (FACADE_NEAR_SLOTS, FACADE_CACHE_SIZE)
    } else {
        (0, FACADE_NEAR_SLOTS)
    }
}

/// Pure camera-invariant quantization of facade window shader controls (`lights`, `intensity`, `offset`).
/// - Eliminates per-view / per-building raw float churn (`offset` in `0..10000`) that previously
///   caused 6,689 redundant 512x512 texture allocations.
/// - Quantizes near global ToD `lights` and `intensity` at 1/8 (0.125) steps to halve full-skyline
///   rebuild waves while keeping exact 1/16 `offset` variety.
/// - For LOD skyscrapers (`60F8`, only ~19 unique textures in 48 reserved slots), keeps 1/16
///   `lights` precision above the `0.1875` dusk transition so night `0.312` stays `0.3125` (full
///   lit-room density instead of dropping in half to `0.25`), dusk `0.196` aligns cleanly with lit
///   near facades (`0.25`), and daytime / `<= 0.18` stays strictly dark (`0.0` / `0.125`).
pub fn quantize_facade_controls(lights: f32, intensity: f32, offset: f32, lod: bool) -> [f32; 3] {
    let clamped_lights = lights.clamp(0.0, 8.0);
    let q_lights = if lod {
        if clamped_lights < 0.1875 {
            (clamped_lights * 8.0).round() / 8.0
        } else {
            ((clamped_lights * 16.0).round() / 16.0).max(0.25)
        }
    } else {
        (clamped_lights * 8.0).round() / 8.0
    };
    let q_intensity = (intensity.clamp(0.0, 8.0) * 8.0).round() / 8.0;
    let q_offset = if lod {
        if offset <= 0.001 {
            0.0
        } else {
            // LOD `60F8...` uses `frac(3.0 * offset * noise)` solely as a room pattern seed.
            // Wrap into 8 stable non-zero seed buckets [0.5 .. 4.0] so distant city blocks share
            // cached masks instead of allocating thousands of unique textures.
            let wrapped = offset.rem_euclid(4.0);
            let bucket = (wrapped * 2.0).round() / 2.0;
            if bucket <= 0.0 {
                0.5
            } else {
                bucket
            }
        }
    } else {
        (offset.clamp(0.0, 8.0) * 16.0).round() / 16.0
    };
    [q_lights, q_intensity, q_offset]
}

/// Computes the 8x8 LOD (`60F8D2801374E3BB`) glowing room grid from 64 uncorrelated noise
/// texels across the full `noise` texture.
///
/// Previously `noise(x / 64000.0, y / 128.0)` collapsed all 8 columns (`x = 0..7`) into the exact
/// same column `ix = 0`, leaving only 8 identical `select` values shared across all 19 LOD
/// skyscraper archetypes — causing `0/153` lit LOD buildings at dusk/night (`lights = 0.25`).
/// Sampling texel centers with deterministic prime strides seeded by `archetype_seed` keeps
/// uniform-noise test textures identical while yielding varied, non-empty skyline windows.
pub fn compute_lod_room_grid(
    controls: &[f32; 3],
    archetype_seed: u64,
    sample_noise: impl Fn(f32, f32, u32) -> f32,
) -> ([f32; 64], f32) {
    let mut rooms = [0.0f32; 64];
    let mut max_room = 0.0f32;
    if controls[0] <= 0.2 || controls[1] <= 0.0 || controls[2] <= 0.0 {
        return (rooms, 0.0);
    }
    let frac = |v: f32| v - v.floor();
    let seed_x = (archetype_seed & 0x7f) as u32;
    let seed_y = ((archetype_seed >> 7) & 0x7f) as u32;
    let mut selects = [0.0f32; 64];
    let mut glasses = [0.0f32; 64];
    let mut min_sel = 1.0f32;
    let mut max_sel = 0.0f32;

    for y in 0..TILES {
        for x in 0..TILES {
            let idx = (y * TILES + x) as usize;
            let gx = (x.wrapping_mul(11) + y.wrapping_mul(3) + seed_x) & 0x7f;
            let gy = (y.wrapping_mul(13) + x.wrapping_mul(5) + seed_y) & 0x7f;
            let sx = (x.wrapping_mul(17) + y.wrapping_mul(7) + seed_x.wrapping_mul(3)) & 0x7f;
            let sy = (y.wrapping_mul(19) + x.wrapping_mul(11) + seed_y.wrapping_mul(5)) & 0x7f;
            let gu = (gx as f32 + 0.5) / 128.0;
            let gv = (gy as f32 + 0.5) / 128.0;
            let su = (sx as f32 + 0.5) / 128.0;
            let sv = (sy as f32 + 0.5) / 128.0;

            let glass = frac(3.0 * controls[2] * sample_noise(gu, gv, 8));
            let select = frac(3.0 * controls[2] * sample_noise(su, sv, 16));
            glasses[idx] = glass;
            selects[idx] = select;
            min_sel = min_sel.min(select);
            max_sel = max_sel.max(select);

            let rv = if controls[0] >= select {
                let native_ramp = ((select - 0.2) * 4.0).clamp(0.0, 1.0);
                if native_ramp > 0.0 {
                    // Lift narrow dusk/early-night window ramps (`0.20..0.32`) so lit distant
                    // rooms remain readable in Remix's additive path-traced pass.
                    let lifted_ramp = 0.45 + 0.55 * native_ramp;
                    let lifted_glass = 0.42 + 0.58 * glass;
                    (lifted_glass * controls[1] * lifted_ramp).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            } else {
                0.0
            };
            if rv > max_room {
                max_room = rv;
            }
            rooms[idx] = rv;
        }
    }

    // For real non-uniform Perlin noise at very narrow dusk bands (e.g. `lights = 0.25`, only 5%
    // width `(0.20, 0.25]`), ~3.7% of 64-cell grids can randomly miss all 64 draws. Deterministically
    // light the closest cells to the active band center so no skyscraper archetype goes pitch-black.
    // Uniform test textures (`max_sel - min_sel <= 1e-4`) stay strictly governed by the exact test.
    if max_room == 0.0 && (max_sel - min_sel) > 1.0e-4 {
        let band_mid = 0.5 * (0.20 + controls[0].min(1.0));
        let target_count = ((controls[0] - 0.20).clamp(0.02, 0.25) * 64.0)
            .round()
            .clamp(3.0, 10.0) as usize;
        let mut order = [0usize; 64];
        for (i, slot) in order.iter_mut().enumerate() {
            *slot = i;
        }
        order.sort_by(|&a, &b| {
            let da = (selects[a] - band_mid).abs();
            let db = (selects[b] - band_mid).abs();
            da.total_cmp(&db).then_with(|| a.cmp(&b))
        });
        for &idx in order.iter().take(target_count) {
            let rv = ((0.35 + 0.50 * glasses[idx]) * controls[1].clamp(0.25, 1.5)).clamp(0.0, 1.0);
            rooms[idx] = rv;
            if rv > max_room {
                max_room = rv;
            }
        }
    }

    (rooms, max_room)
}

/// Computes warm-preserving representative RGB for LOD `LightMap` (`s4`).
/// Dark water/park texels in Prototype's city-wide lightmap pull its raw spatial mean far below
/// actual lit street blocks, dimming distant additive windows; normalize up while preserving exact
/// chromaticity and leaving already-bright maps (`peak >= 210`) untouched.
pub fn compute_lod_lightmap_rgb(pixels: &[u32]) -> u32 {
    if pixels.is_empty() {
        return 0x00ff_ffff;
    }
    let mut r = 0u64;
    let mut g = 0u64;
    let mut b = 0u64;
    for &p in pixels {
        r += ((p >> 16) & 255) as u64;
        g += ((p >> 8) & 255) as u64;
        b += (p & 255) as u64;
    }
    let n = pixels.len() as f32;
    let mr = r as f32 / n;
    let mg = g as f32 / n;
    let mb = b as f32 / n;
    let peak = mr.max(mg).max(mb);
    let scale = if (4.0..210.0).contains(&peak) {
        (210.0 / peak).min(3.5)
    } else {
        1.0
    };
    let out_r = (mr * scale).round().clamp(0.0, 255.0) as u32;
    let out_g = (mg * scale).round().clamp(0.0, 255.0) as u32;
    let out_b = (mb * scale).round().clamp(0.0, 255.0) as u32;
    (out_r << 16) | (out_g << 8) | out_b
}

#[inline]
fn horizon_hash(x: u32, y: u32, seed: u32) -> u32 {
    let mut h = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

/// Time-of-day fade factor `[0.0 .. 1.0]` for distant horizon skyline city lights (`8F297D9055937476`):
/// strictly `0.0` during daytime (`lights <= 0.13`, e.g. `0.0008`), soft warm twinkle at sunset/dusk
/// (`0.196 -> ~0.41`), and full sparkling shoreline + skyscraper lights at night (`0.312+ -> 1.0`).
#[inline]
pub fn horizon_night_fade(lights: f32, intensity: f32) -> f32 {
    if !lights.is_finite() || !intensity.is_finite() || lights <= 0.13 || intensity <= 0.01 {
        return 0.0;
    }
    let t = ((lights - 0.13) / 0.15).clamp(0.0, 1.0);
    let smooth = t * t * (3.0 - 2.0 * t);
    let int_scale = intensity.clamp(0.35, 1.35);
    (smooth * int_scale).clamp(0.0, 1.0)
}

/// Generates a crisp `1024x1024` ARGB (`A8R8G8B8`) night city-lights overlay matching Prototype's
/// 8-strip horizon backdrop atlas (`8F297D9055937476`, `s2` / `F92D4727F26FC333`).
///
/// Strictly masked inside the source texture's opaque alpha silhouette (`alpha >= 150`) and
/// auto-detects per-strip baseline orientation (Prototype stores the flat waterfront baseline at
/// `row % 16 == 0` with building spires pointing toward `row % 16 == 14`). Produces:
/// - Warm white, sodium amber, red waterfront/traffic, and sparse cool cyan shoreline lights.
/// - Scattered distant skyscraper office/apartment window pinpoints grouped per tower.
/// - Rare red rooftop aviation beacons on the tallest skyline peaks.
pub fn bake_horizon_skyline_lights(src_w: u32, src_h: u32, src_pixels: &[u32]) -> Vec<u32> {
    let dw = HORIZON_SIDE;
    let dh = HORIZON_SIDE;
    let mut out = vec![0u32; (dw * dh) as usize];
    if src_w == 0 || src_h < HORIZON_STRIPS || src_pixels.len() < (src_w * src_h) as usize {
        return out;
    }
    let src_alpha = |sx: u32, sy: u32| -> u32 {
        let wx = sx % src_w;
        let cy = sy.min(src_h - 1);
        (src_pixels[(cy * src_w + wx) as usize] >> 24) & 255
    };
    let is_opaque = |dx: i32, dy: i32| -> bool {
        if dx < 0 || dy < 0 || dx >= dw as i32 || dy >= dh as i32 {
            return false;
        }
        let sx = ((dx as u32) * src_w) / dw;
        let sy = ((dy as u32) * src_h) / dh;
        src_alpha(sx, sy) >= 150
    };
    let blend_add = |buf: &mut [u32], x: i32, y: i32, r: u32, g: u32, b: u32, a: u32| {
        if x < 0 || y < 0 || x >= dw as i32 || y >= dh as i32 || a == 0 {
            return;
        }
        let idx = (y as u32 * dw + x as u32) as usize;
        let cur = buf[idx];
        let ca = (cur >> 24) & 255;
        let cr = (cur >> 16) & 255;
        let cg = (cur >> 8) & 255;
        let cb = cur & 255;
        let na = (ca + a).min(255);
        let (nr, ng, nb) = if a >= ca {
            (
                ((r * 3 + cr) / 4).min(255),
                ((g * 3 + cg) / 4).min(255),
                ((b * 3 + cb) / 4).min(255),
            )
        } else {
            (
                ((cr * 4 + r) / 5).min(255),
                ((cg * 4 + g) / 5).min(255),
                ((cb * 4 + b) / 5).min(255),
            )
        };
        buf[idx] = (na << 24) | (nr << 16) | (ng << 8) | nb;
    };

    let strip_sh = src_h / HORIZON_STRIPS;
    let strip_dh = dh / HORIZON_STRIPS; // 128 px per strip
    let mut col_h = vec![0u32; src_w as usize];

    for s in 0..HORIZON_STRIPS {
        let sy0 = s * strip_sh;
        let dy0 = s * strip_dh;
        let mut cnt_top = 0u32;
        let mut cnt_bot = 0u32;
        for sx in 0..src_w {
            if src_alpha(sx, sy0) >= 150 {
                cnt_top += 1;
            }
            if src_alpha(sx, sy0 + strip_sh - 1) >= 150 {
                cnt_bot += 1;
            }
        }
        let down_up = cnt_top >= cnt_bot;
        let strip_y = |hp: u32| -> i32 {
            if down_up {
                (dy0 + hp) as i32
            } else {
                (dy0 + strip_dh - 1 - hp) as i32
            }
        };

        for sx in 0..src_w {
            let mut hs = 0u32;
            for step in 0..strip_sh {
                let sy = if down_up {
                    sy0 + step
                } else {
                    sy0 + strip_sh - 1 - step
                };
                if src_alpha(sx, sy) >= 150 {
                    hs = step + 1;
                } else if step >= 2 {
                    break;
                }
            }
            col_h[sx as usize] = (hs * strip_dh) / strip_sh;
        }

        // V60.6: Keep `hp = 0..3` and every gap between lights strictly `0x0000_0000` (no continuous
        // shoreline glow band, no 4-neighbor halos). In Remix's stochastic additive path tracer any
        // non-zero-alpha ribbon turns into a bright continuous area light that blows out water
        // reflections and GI-floods `HorizonFix` silhouettes. Also attenuate RGB per-dot so dim
        // pinpoints stay subtle and colored instead of clipping to solid cream white.
        let mut gx = 2u32;
        while gx + 2 < dw {
            let sx = (gx * src_w) / dw;
            let ch = col_h[sx as usize];
            if ch >= 12 {
                let cluster = (horizon_hash(gx / 32, s, 11) & 255) as f32 / 255.0;
                let prob = 0.20 + 0.42 * cluster;
                let h1 = horizon_hash(gx, s, 23);
                if (h1 & 255) as f32 / 255.0 <= prob {
                    let span = 10u32.min(ch.saturating_sub(7).max(2));
                    let hp = 5 + ((h1 >> 8) % span);
                    let lx = (gx + ((h1 >> 16) & 3)) as i32;
                    let ly = strip_y(hp);
                    if lx >= 1
                        && lx + 2 < dw as i32
                        && is_opaque(lx, ly)
                        && is_opaque(lx, strip_y(hp.saturating_sub(1)))
                        && is_opaque(lx, strip_y(hp + 1))
                    {
                        let ct = (h1 >> 20) & 255;
                        let br = 96 + ((h1 >> 24) % 70); // 96..165
                        let (r0, g0, b0) = if ct < 132 {
                            (238, 222, 188) // soft warm streetlamp white
                        } else if ct < 198 {
                            (236, 172, 88) // muted sodium amber
                        } else if ct < 234 {
                            (232, 60, 44) // red harbor / traffic marker
                        } else {
                            (186, 216, 244) // subtle cool dock white
                        };
                        let rgb_scale = 122 + (br * 82) / 255; // ~0.60..0.69 premul-safe attenuation
                        let r = (r0 * rgb_scale) / 255;
                        let g = (g0 * rgb_scale) / 255;
                        let b = (b0 * rgb_scale) / 255;
                        blend_add(&mut out, lx, ly, r, g, b, br);
                        // ~35% of shoreline lights span 2x1 px for subtle clustering variety.
                        if (h1 & 0x300) == 0 && is_opaque(lx + 1, ly) {
                            let br2 = (br * 78) / 100;
                            blend_add(
                                &mut out,
                                lx + 1,
                                ly,
                                (r * 85) / 100,
                                (g * 85) / 100,
                                (b * 85) / 100,
                                br2,
                            );
                        }
                    }
                }
            }
            gx += 8;
        }

        // Layer 2: Sparse, delicate skyscraper office & apartment window pinpoints grouped per tower.
        let mut bldg_x = 0u32;
        while bldg_x < dw {
            let sx_mid = (((bldg_x + 6) % dw) * src_w) / dw;
            if col_h[sx_mid as usize] >= 22 {
                let bh = horizon_hash(bldg_x, s, 41);
                let occ_raw = (bh & 255) as f32 / 255.0;
                let occ = 0.04 + 0.18 * occ_raw.powf(1.40);
                let cool_tower = ((bh >> 8) & 7) == 0;
                let row_step = 5 + ((bh >> 11) % 3);
                let mut hp = 18u32;
                while hp + 8 < strip_dh {
                    let hf = hp as f32 / 96.0;
                    let row_prob = occ * (1.0 - 0.65 * hf).max(0.22);
                    let mut wx = bldg_x + 1;
                    let wx_end = (bldg_x + 11).min(dw.saturating_sub(2));
                    while wx < wx_end {
                        let sx = (wx * src_w) / dw;
                        let ch = col_h[sx as usize];
                        if hp + 6 < ch {
                            let wy = strip_y(hp);
                            let wy3 = strip_y(hp + 3);
                            if is_opaque(wx as i32, wy)
                                && is_opaque(wx as i32 + 1, wy)
                                && is_opaque(wx as i32, wy3)
                            {
                                let wh = horizon_hash(wx, hp, s * 97 + 53);
                                if (wh & 1023) as f32 / 1023.0 <= row_prob {
                                    let br = 80 + ((wh >> 10) % 68); // 80..147
                                    let ct = (wh >> 18) & 15;
                                    let (r0, g0, b0) = if cool_tower && ct < 10 {
                                        (192, 218, 245)
                                    } else if ct < 9 {
                                        (240, 224, 184)
                                    } else if ct < 14 {
                                        (236, 184, 110)
                                    } else {
                                        (242, 234, 218)
                                    };
                                    let rgb_scale = 108 + (br * 76) / 255; // ~0.52..0.60
                                    let r = (r0 * rgb_scale) / 255;
                                    let g = (g0 * rgb_scale) / 255;
                                    let b = (b0 * rgb_scale) / 255;
                                    blend_add(&mut out, wx as i32, wy, r, g, b, br);
                                    if ((wh >> 22) & 1) == 0 {
                                        blend_add(
                                            &mut out,
                                            wx as i32 + 1,
                                            wy,
                                            (r * 85) / 100,
                                            (g * 85) / 100,
                                            (b * 85) / 100,
                                            (br * 80) / 100,
                                        );
                                    }
                                }
                            }
                        }
                        wx += 4;
                    }
                    hp += row_step;
                }
            }
            bldg_x += 12;
        }

        // Layer 3: Rare crisp red aviation obstacle beacons on the tallest skyscraper peaks (no halo).
        let mut last_beacon: i32 = -100;
        for sx in 1..src_w.saturating_sub(1) {
            let ch = col_h[sx as usize];
            if ch >= 64 && ch >= col_h[(sx - 1) as usize] && ch >= col_h[(sx + 1) as usize] {
                let bx = ((sx * dw) / src_w + (dw / src_w) / 2) as i32;
                if bx - last_beacon >= 96 && (horizon_hash(sx, s, 77) & 1) == 0 {
                    let by = strip_y(ch.saturating_sub(5));
                    if is_opaque(bx, by) {
                        last_beacon = bx;
                        for dx in 0..=1 {
                            for dy in 0..=1 {
                                if is_opaque(bx + dx, by + dy) {
                                    blend_add(&mut out, bx + dx, by + dy, 216, 40, 30, 192);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    out
}

/// Energy-conserving 2x2 mipmap downsample for distant horizon lights.
///
/// Primary camera rays already sample mip 0 (`1024x1024`), whereas rough water reflection rays and
/// indirect GI rays sample coarser mips (`2..6`). Strict box-averaging with a tiny noise cutoff
/// (`out_a <= 3 -> 0`) prevents sparse pinpoint lights from inflating into a continuous bright band
/// across the river or injecting excessive GI onto distant horizon silhouettes.
pub fn downsample_horizon_mip(w: u32, h: u32, pixels: &[u32]) -> Vec<u32> {
    let nw = (w / 2).max(1);
    let nh = (h / 2).max(1);
    let mut next = vec![0u32; (nw * nh) as usize];
    for y in 0..nh {
        for x in 0..nw {
            let mut sum_a = 0u32;
            let mut sum_r = 0u32;
            let mut sum_g = 0u32;
            let mut sum_b = 0u32;
            for dy in 0..2u32 {
                for dx in 0..2u32 {
                    let sy = (2 * y + dy).min(h - 1);
                    let sx = (2 * x + dx).min(w - 1);
                    let p = pixels[(sy * w + sx) as usize];
                    let a = (p >> 24) & 255;
                    sum_a += a;
                    sum_r += ((p >> 16) & 255) * a;
                    sum_g += ((p >> 8) & 255) * a;
                    sum_b += (p & 255) * a;
                }
            }
            if sum_a == 0 {
                continue;
            }
            let out_a = ((sum_a + 2) / 4).min(255);
            if out_a <= 3 {
                continue;
            }
            let out_r = (sum_r / sum_a).min(255);
            let out_g = (sum_g / sum_a).min(255);
            let out_b = (sum_b / sum_a).min(255);
            next[(y * nw + x) as usize] = (out_a << 24) | (out_r << 16) | (out_g << 8) | out_b;
        }
    }
    next
}

/// Pure eligibility test for reusing an already-cached same-source mask from a prior ToD step
/// while the new quantized `(lights, intensity)` mask waits for its 1/frame bake slot.
/// Requires exact quantized `offset` equality so a dark `offset=0.0` wall never borrows a bright
/// `offset=0.375` or `1.0` mask, and returns an L1 `(lights, intensity)` distance when eligible.
#[inline]
pub fn facade_fallback_distance(
    requested: &[f32; 3],
    candidate: &[f32; 3],
    lod: bool,
) -> Option<f32> {
    if requested[2].to_bits() != candidate[2].to_bits() {
        return None;
    }
    if requested[1] <= 0.0 || candidate[1] <= 0.0 {
        return None;
    }
    if lod {
        if requested[0] <= 0.2 || candidate[0] <= 0.2 {
            return None;
        }
    } else if requested[0] <= 0.0 && requested[2] <= 0.4 {
        return None;
    }
    Some((requested[0] - candidate[0]).abs() + (requested[1] - candidate[1]).abs())
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FacadeTelemetrySnapshot {
    pub seen: u32,
    pub ready: u32,
    pub drawn: u32,
    pub built: u32,
    pub budget_miss: u32,
    pub failed: u32,
    pub lod_seen: u32,
    pub lod_drawn: u32,
    pub empty_skipped: u32,
    pub active_slots: u32,
    pub total_builds: u64,
    pub total_reused: u64,
}

struct FacadeState {
    cache: [Entry; FACADE_CACHE_SIZE],
    mask_buckets: [Option<usize>; FACADE_BUCKETS],
    empty_cache: [EmptyEntry; FACADE_EMPTY_CACHE_SIZE],
    empty_buckets: [Option<usize>; FACADE_BUCKETS],
    empty_cursor: usize,
    decl_cache: [DeclCacheEntry; 16],
    decl_cache_count: usize,
    cache_full: [bool; 2],
    full_frame: [u32; 2],
    shaders: [*mut IDirect3DVertexShader9; 3],
    lod_color_declaration: *mut IDirect3DVertexDeclaration9,
    attempted: [bool; 3],
    horizon_src: *mut IDirect3DTexture9,
    horizon_tex: *mut IDirect3DTexture9,
    horizon_hash: u64,
    horizon_used: u32,
    horizon_checked: DWORD,
    worked_frame: u32,
    builds_this_frame: u32,
    empty_probes_this_frame: u32,
    lod_missed_prev_frame: bool,
    lod_missed_this_frame: bool,
    seen: u32,
    ready: u32,
    drawn: u32,
    miss: u32,
    fallback_hits: u32,
    failed: u32,
    built: u32,
    lod_seen: u32,
    lod_drawn: u32,
    horizon_seen: u32,
    horizon_drawn: u32,
    empty_passes: u32,
    faded_passes: u32,
    rear_lod_culled: u32,
    total_builds: u64,
    total_reused: u64,
    fail_logs: u32,
    last_snapshot: FacadeTelemetrySnapshot,
}

unsafe impl Send for FacadeState {}

impl FacadeState {
    const fn new() -> Self {
        Self {
            cache: [Entry::new(); FACADE_CACHE_SIZE],
            mask_buckets: [None; FACADE_BUCKETS],
            empty_cache: [EmptyEntry::new(); FACADE_EMPTY_CACHE_SIZE],
            empty_buckets: [None; FACADE_BUCKETS],
            empty_cursor: 0,
            decl_cache: [DeclCacheEntry::empty(); 16],
            decl_cache_count: 0,
            cache_full: [false; 2],
            full_frame: [0; 2],
            shaders: [std::ptr::null_mut(); 3],
            lod_color_declaration: std::ptr::null_mut(),
            attempted: [false; 3],
            horizon_src: std::ptr::null_mut(),
            horizon_tex: std::ptr::null_mut(),
            horizon_hash: 0,
            horizon_used: 0,
            horizon_checked: 0,
            worked_frame: u32::MAX,
            builds_this_frame: 0,
            empty_probes_this_frame: 0,
            lod_missed_prev_frame: false,
            lod_missed_this_frame: false,
            seen: 0,
            ready: 0,
            drawn: 0,
            miss: 0,
            fallback_hits: 0,
            failed: 0,
            built: 0,
            lod_seen: 0,
            lod_drawn: 0,
            horizon_seen: 0,
            horizon_drawn: 0,
            empty_passes: 0,
            faded_passes: 0,
            rear_lod_culled: 0,
            total_builds: 0,
            total_reused: 0,
            fail_logs: 0,
            last_snapshot: FacadeTelemetrySnapshot {
                seen: 0,
                ready: 0,
                drawn: 0,
                built: 0,
                budget_miss: 0,
                failed: 0,
                lod_seen: 0,
                lod_drawn: 0,
                empty_skipped: 0,
                active_slots: 0,
                total_builds: 0,
                total_reused: 0,
            },
        }
    }

    fn unlink(&mut self, idx: usize) {
        let bucket = self.cache[idx].bucket;
        if self.mask_buckets[bucket] == Some(idx) {
            self.mask_buckets[bucket] = self.cache[idx].next;
            return;
        }
        let mut cur = self.mask_buckets[bucket];
        while let Some(c) = cur {
            if self.cache[c].next == Some(idx) {
                self.cache[c].next = self.cache[idx].next;
                return;
            }
            cur = self.cache[c].next;
        }
    }

    fn unlink_empty(&mut self, idx: usize) {
        let bucket = self.empty_cache[idx].bucket;
        if self.empty_buckets[bucket] == Some(idx) {
            self.empty_buckets[bucket] = self.empty_cache[idx].next;
            return;
        }
        let mut cur = self.empty_buckets[bucket];
        while let Some(c) = cur {
            if self.empty_cache[c].next == Some(idx) {
                self.empty_cache[c].next = self.empty_cache[idx].next;
                return;
            }
            cur = self.empty_cache[c].next;
        }
    }

    unsafe fn insert_empty(
        &mut self,
        normal: *mut IDirect3DTexture9,
        noise: *mut IDirect3DTexture9,
        light_map: *mut IDirect3DTexture9,
        controls: &[f32; 3],
        normal_hash: u64,
        noise_hash: u64,
        light_hash: u64,
        frame: u32,
        now: DWORD,
        bucket: usize,
    ) {
        // Prefer an unoccupied slot first, otherwise pick the oldest / round-robin slot.
        let mut chosen: Option<usize> = None;
        let mut oldest: (usize, u32) = (self.empty_cursor % FACADE_EMPTY_CACHE_SIZE, 0);
        for step in 0..FACADE_EMPTY_CACHE_SIZE {
            let i = (self.empty_cursor + step) % FACADE_EMPTY_CACHE_SIZE;
            if !self.empty_cache[i].occupied() {
                chosen = Some(i);
                break;
            }
            let age = frame.wrapping_sub(self.empty_cache[i].used);
            if (age as i32) >= 0 && age >= oldest.1 {
                oldest = (i, age);
            }
        }
        let idx = chosen.unwrap_or(oldest.0);
        self.empty_cursor = (idx + 1) % FACADE_EMPTY_CACHE_SIZE;
        if self.empty_cache[idx].occupied() {
            self.unlink_empty(idx);
            self.empty_cache[idx].clear_deferred(frame);
        }
        let e = &mut self.empty_cache[idx];
        e.normal = normal;
        e.noise = noise;
        com_add_ref(normal);
        com_add_ref(noise);
        e.light_map = light_map;
        if !light_map.is_null() {
            com_add_ref(light_map);
        }
        e.controls = *controls;
        e.used = frame;
        e.checked = now;
        e.normal_hash = normal_hash;
        e.noise_hash = noise_hash;
        e.light_hash = light_hash;
        e.bucket = bucket;
        e.next = self.empty_buckets[bucket];
        self.empty_buckets[bucket] = Some(idx);
    }

    fn find_fallback_slot(
        &self,
        normal: *mut IDirect3DTexture9,
        noise: *mut IDirect3DTexture9,
        light_map: *mut IDirect3DTexture9,
        controls: &[f32; 3],
        lod: bool,
    ) -> Option<usize> {
        let (start, end) = facade_partition_range(lod);
        let mut best: Option<(usize, f32)> = None;
        for i in start..end {
            let e = &self.cache[i];
            if e.result.is_null() || e.empty {
                continue;
            }
            if e.normal != normal || e.noise != noise || e.light_map != light_map {
                continue;
            }
            if let Some(dist) = facade_fallback_distance(controls, &e.controls, lod) {
                match best {
                    None => best = Some((i, dist)),
                    Some((_, bd)) if dist < bd => best = Some((i, dist)),
                    _ => {}
                }
            }
        }
        best.map(|(idx, _)| idx)
    }
}

static STATE: SrwLock<FacadeState> = SrwLock::new(FacadeState::new());

fn mask_bucket(normal: *mut IDirect3DTexture9, controls: &[f32; 3]) -> usize {
    let mut h = ((normal as usize) >> 4) as u32;
    for &c in controls {
        h = (h ^ c.to_bits()).wrapping_mul(16777619u32);
    }
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352du32);
    h ^= h >> 15;
    (h as usize) % FACADE_BUCKETS
}

#[inline]
fn controls_bits_eq(a: &[f32; 3], b: &[f32; 3]) -> bool {
    a[0].to_bits() == b[0].to_bits()
        && a[1].to_bits() == b[1].to_bits()
        && a[2].to_bits() == b[2].to_bits()
}

/// `mode`: `0` = near facade, `1` = LOD skyscraper (`60F8`), `2` = distant horizon backdrop (`8F29`).
unsafe fn ensure_shader(state: &mut FacadeState, d: *mut IDirect3DDevice9, mode: u8) -> bool {
    let slot = mode as usize;
    if state.attempted[slot] {
        return !state.shaders[slot].is_null()
            && (mode == 0 || !state.lod_color_declaration.is_null());
    }
    state.attempted[slot] = true;
    let mut code: *mut ID3DXBuffer = std::ptr::null_mut();
    let mut errors: *mut ID3DXBuffer = std::ptr::null_mut();
    let lod_macros = [
        D3DXMACRO {
            name: b"LOD\0".as_ptr() as *const i8,
            definition: b"1\0".as_ptr() as *const i8,
        },
        D3DXMACRO {
            name: std::ptr::null(),
            definition: std::ptr::null(),
        },
    ];
    let horizon_macros = [
        D3DXMACRO {
            name: b"HORIZON\0".as_ptr() as *const i8,
            definition: b"1\0".as_ptr() as *const i8,
        },
        D3DXMACRO {
            name: std::ptr::null(),
            definition: std::ptr::null(),
        },
    ];
    let macro_ptr = match mode {
        1 => lod_macros.as_ptr(),
        2 => horizon_macros.as_ptr(),
        _ => std::ptr::null(),
    };
    let mut hr = D3DXCompileShader(
        FACADE_SHADER_SOURCE.as_ptr() as *const i8,
        FACADE_SHADER_SOURCE.len() as u32,
        macro_ptr,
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
            d,
            d3dx_buffer_ptr(code) as *const DWORD,
            &mut state.shaders[slot],
        );
    }
    if succeeded(hr) && mode != 0 && state.lod_color_declaration.is_null() {
        // The source LOD & Horizon declarations have no COLOR0, so Remix would ignore even
        // the captured VS color when choosing a material source. Alias position.w
        // as an unused input color. Capture then supplies the actual output color;
        // no buffer rewrite, extra stride, or geometry/UV changes are needed.
        let elements = [
            D3DVERTEXELEMENT9 {
                stream: 0,
                offset: 0,
                type_: D3DDECLTYPE_FLOAT4,
                method: 0,
                usage: D3DDECLUSAGE_POSITION,
                usage_index: 0,
            },
            D3DVERTEXELEMENT9 {
                stream: 0,
                offset: 12,
                type_: D3DDECLTYPE_FLOAT1,
                method: 0,
                usage: D3DDECLUSAGE_COLOR,
                usage_index: 0,
            },
            D3DVERTEXELEMENT9 {
                stream: 0,
                offset: 16,
                type_: D3DDECLTYPE_FLOAT2,
                method: 0,
                usage: D3DDECLUSAGE_TEXCOORD,
                usage_index: 0,
            },
            D3DVERTEXELEMENT9 {
                stream: 0,
                offset: 24,
                type_: D3DDECLTYPE_FLOAT3,
                method: 0,
                usage: D3DDECLUSAGE_NORMAL,
                usage_index: 0,
            },
            D3DDECL_END,
        ];
        hr = dev_create_vertex_declaration(d, elements.as_ptr(), &mut state.lod_color_declaration);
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
        log_msg!("[V36-FACADE] shader mode={mode} failed hr={:08X} {}\n", hr as u32, err_msg);
        com_release(state.shaders[slot]);
        state.shaders[slot] = std::ptr::null_mut();
    }
    com_release(code);
    com_release(errors);
    !state.shaders[slot].is_null() && (mode == 0 || !state.lod_color_declaration.is_null())
}

unsafe fn find_or_build_horizon_mask(
    state: &mut FacadeState,
    d: *mut IDirect3DDevice9,
    src: *mut IDirect3DTexture9,
    frame: u32,
) -> *mut IDirect3DTexture9 {
    let now = GetTickCount();
    let same = !state.horizon_tex.is_null() && state.horizon_src == src;
    if same {
        state.horizon_used = frame;
        if now.wrapping_sub(state.horizon_checked) < RECHECK_INTERVAL_MS
            || is_transition_cooldown_active()
        {
            return state.horizon_tex;
        }
    }
    if state.worked_frame != frame {
        state.worked_frame = frame;
        state.builds_this_frame = 0;
        state.empty_probes_this_frame = 0;
        state.lod_missed_prev_frame = state.lod_missed_this_frame;
        state.lod_missed_this_frame = false;
    }
    if !same && (state.builds_this_frame >= MAX_BUILDS_PER_FRAME || is_transition_cooldown_active()) {
        state.miss += 1;
        return std::ptr::null_mut();
    }
    let mut src_img = Image::default();
    if !read_managed(src, &mut src_img, !same) {
        state.failed += 1;
        if same {
            state.horizon_checked = now;
            return state.horizon_tex;
        }
        return std::ptr::null_mut();
    }
    if same {
        if src_img.hash == state.horizon_hash {
            state.horizon_checked = now;
            return state.horizon_tex;
        }
        if state.builds_this_frame >= MAX_BUILDS_PER_FRAME
            || !try_acquire_heavy_texture_budget(frame)
            || !read_managed(src, &mut src_img, true)
        {
            return state.horizon_tex;
        }
    } else if !try_acquire_heavy_texture_budget(frame) {
        state.miss += 1;
        return std::ptr::null_mut();
    }
    state.builds_this_frame += 1;

    let mut pixels = bake_horizon_skyline_lights(src_img.w, src_img.h, &src_img.pixels);
    let mut result: *mut IDirect3DTexture9 = std::ptr::null_mut();
    if failed(dev_create_texture(
        d,
        HORIZON_SIDE,
        HORIZON_SIDE,
        0,
        0,
        D3DFMT_A8R8G8B8,
        D3DPOOL_MANAGED,
        &mut result,
        std::ptr::null_mut(),
    )) || result.is_null()
    {
        state.failed += 1;
        return if same { state.horizon_tex } else { std::ptr::null_mut() };
    }
    let mut valid = true;
    let mut w = HORIZON_SIDE;
    let mut h = HORIZON_SIDE;
    let levels = tex_get_level_count(result);
    for level in 0..levels {
        if !valid {
            break;
        }
        let mut lock = D3DLOCKED_RECT::default();
        if failed(tex_lock_rect(result, level, &mut lock, std::ptr::null(), 0)) {
            valid = false;
            break;
        }
        if lock.p_bits.is_null() || lock.pitch < (w * 4) as i32 {
            valid = false;
        } else {
            let dst_base = lock.p_bits as *mut u8;
            let pitch = lock.pitch as usize;
            for y in 0..h {
                std::ptr::copy_nonoverlapping(
                    pixels.as_ptr().add((y as usize) * (w as usize)) as *const u8,
                    dst_base.add((y as usize) * pitch),
                    (w as usize) * 4,
                );
            }
        }
        if failed(tex_unlock_rect(result, level)) {
            valid = false;
        }
        if w == 1 && h == 1 {
            break;
        }
        pixels = downsample_horizon_mip(w, h, &pixels);
        w = (w / 2).max(1);
        h = (h / 2).max(1);
    }
    if !valid {
        com_release(result);
        state.failed += 1;
        return if same { state.horizon_tex } else { std::ptr::null_mut() };
    }
    if !state.horizon_src.is_null() {
        defer_com_release(state.horizon_src, frame, DEFAULT_RETIRE_DELAY_FRAMES);
    }
    if !state.horizon_tex.is_null() {
        defer_com_release(state.horizon_tex, frame, DEFAULT_RETIRE_DELAY_FRAMES);
    }
    state.horizon_src = src;
    com_add_ref(src);
    state.horizon_tex = result;
    state.horizon_hash = src_img.hash;
    state.horizon_used = frame;
    state.horizon_checked = now;
    state.built += 1;
    state.total_builds += 1;
    log_msg!(
        "[V36-FACADE] Baked {}x{} dynamic horizon skyline lights overlay (src={}x{})\n",
        HORIZON_SIDE,
        HORIZON_SIDE,
        src_img.w,
        src_img.h
    );
    result
}

unsafe fn find_or_build_mask(
    state: &mut FacadeState,
    d: *mut IDirect3DDevice9,
    normal: *mut IDirect3DTexture9,
    noise: *mut IDirect3DTexture9,
    light_map: *mut IDirect3DTexture9,
    controls: &[f32; 3],
    frame: u32,
    lod: bool,
    skip_empty: bool,
) -> MaskLookup {
    let bucket = mask_bucket(normal, controls);
    let mut same = state.mask_buckets[bucket];
    while let Some(idx) = same {
        let e = &state.cache[idx];
        if e.normal == normal
            && e.noise == noise
            && e.light_map == light_map
            && controls_bits_eq(controls, &e.controls)
        {
            break;
        }
        same = e.next;
    }
    let now = GetTickCount();
    if let Some(idx) = same {
        state.cache[idx].used = frame;
        state.cache[idx].drawn = frame;
        if now.wrapping_sub(state.cache[idx].checked) < RECHECK_INTERVAL_MS {
            return MaskLookup::Slot(idx);
        }
    }
    if state.worked_frame != frame {
        state.worked_frame = frame;
        state.builds_this_frame = 0;
        state.empty_probes_this_frame = 0;
        state.lod_missed_prev_frame = state.lod_missed_this_frame;
        state.lod_missed_this_frame = false;
    }

    // Fast O(1) lookup in the zero-VRAM empty-mask cache (only active when `skip_empty == true`).
    let mut same_empty: Option<usize> = None;
    if same.is_none() && skip_empty {
        let mut cur = state.empty_buckets[bucket];
        while let Some(idx) = cur {
            let e = &state.empty_cache[idx];
            if e.normal == normal
                && e.noise == noise
                && e.light_map == light_map
                && controls_bits_eq(controls, &e.controls)
            {
                same_empty = Some(idx);
                break;
            }
            cur = e.next;
        }
        if let Some(eidx) = same_empty {
            state.empty_cache[eidx].used = frame;
            if now.wrapping_sub(state.empty_cache[eidx].checked) < RECHECK_INTERVAL_MS
                || is_transition_cooldown_active()
            {
                return MaskLookup::Empty;
            }
            if state.empty_probes_this_frame >= MAX_EMPTY_PROBES_PER_FRAME {
                return MaskLookup::Empty;
            }
            state.empty_probes_this_frame += 1;
            let mut ni = Image::default();
            let mut noi = Image::default();
            let mut li = Image::default();
            if read_managed(normal, &mut ni, false)
                && read_managed(noise, &mut noi, false)
                && (light_map.is_null() || read_managed(light_map, &mut li, false))
            {
                let e = &mut state.empty_cache[eidx];
                if e.normal_hash == ni.hash && e.noise_hash == noi.hash && e.light_hash == li.hash {
                    e.checked = now;
                    e.used = frame;
                    return MaskLookup::Empty;
                }
                // Source pixels changed: drop stale empty record and rebuild below.
                state.unlink_empty(eidx);
                state.empty_cache[eidx].clear_deferred(frame);
            } else {
                state.empty_cache[eidx].checked = now;
                return MaskLookup::Empty;
            }
        }
    }

    let defer_or_fallback = |st: &mut FacadeState| -> MaskLookup {
        if lod {
            st.lod_missed_this_frame = true;
        }
        if skip_empty {
            if let Some(fb) = st.find_fallback_slot(normal, noise, light_map, controls, lod) {
                st.cache[fb].drawn = frame;
                st.fallback_hits += 1;
                return MaskLookup::Slot(fb);
            }
        }
        st.miss += 1;
        MaskLookup::Miss
    };

    if same.is_none()
        && (state.builds_this_frame >= MAX_BUILDS_PER_FRAME
            || (skip_empty && state.empty_probes_this_frame >= MAX_EMPTY_PROBES_PER_FRAME)
            || is_transition_cooldown_active())
    {
        return defer_or_fallback(state);
    }
    // Fair warmup between near and LOD partitions: every 3rd frame while LOD has pending misses,
    // let near defer its cold build so the ~19 distant skyscraper masks fill in parallel.
    if same.is_none()
        && skip_empty
        && !lod
        && state.lod_missed_prev_frame
        && (frame % 3 == 0)
    {
        return defer_or_fallback(state);
    }
    if same.is_some() && is_transition_cooldown_active() {
        return same.map_or(MaskLookup::Miss, MaskLookup::Slot);
    }

    let part_idx = lod as usize;
    let (p_start, p_end) = facade_partition_range(lod);
    let p_len = p_end - p_start;
    let slot_idx = if let Some(idx) = same {
        idx
    } else {
        if state.cache_full[part_idx] && state.full_frame[part_idx] == frame {
            return defer_or_fallback(state);
        }
        let mut occupied = [false; FACADE_CACHE_SIZE];
        let mut last_drawn = [0u32; FACADE_CACHE_SIZE];
        let mut last_exact = [0u32; FACADE_CACHE_SIZE];
        for i in 0..p_len {
            let e = &state.cache[p_start + i];
            occupied[i] = !e.result.is_null();
            last_drawn[i] =
                crate::bridge::vram_guard::effective_retire_base_frame(e.used, e.drawn);
            last_exact[i] = e.used;
        }
        // First prefer an empty slot or an entry completely idle (neither exact nor fallback drawn)
        // for >= MIN_EVICT_AGE_FRAMES (safe for in-place texture reuse). If all entries are busy
        // solely as stale ToD fallbacks, allow evicting the oldest stale exact entry with deferred
        // COM release (never overwriting its texture in-place while in flight!).
        match select_lru_evict_slot(
            &occupied[..p_len],
            &last_drawn[..p_len],
            frame,
            MIN_EVICT_AGE_FRAMES,
        )
        .or_else(|| {
            select_lru_evict_slot(
                &occupied[..p_len],
                &last_exact[..p_len],
                frame,
                MIN_EVICT_AGE_FRAMES,
            )
        }) {
            Some(rel) => p_start + rel,
            None => {
                state.cache_full[part_idx] = true;
                state.full_frame[part_idx] = frame;
                return defer_or_fallback(state);
            }
        }
    };

    let mut normal_image = Image::default();
    let mut noise_image = Image::default();
    let mut light_image = Image::default();
    let read_sources = |ni: &mut Image, noi: &mut Image, li: &mut Image, decode: bool| -> bool {
        read_managed(normal, ni, decode)
            && read_managed(noise, noi, decode)
            && (light_map.is_null() || read_managed(light_map, li, decode))
    };
    if !read_sources(&mut normal_image, &mut noise_image, &mut light_image, same.is_none()) {
        state.failed += 1;
        if let Some(idx) = same {
            state.cache[idx].checked = now;
            state.cache[idx].used = frame;
            state.cache[idx].drawn = frame;
        }
        return same.map_or(MaskLookup::Miss, MaskLookup::Slot);
    }
    if let Some(idx) = same {
        let e = &mut state.cache[idx];
        if e.normal_hash == normal_image.hash
            && e.noise_hash == noise_image.hash
            && e.light_hash == light_image.hash
        {
            e.checked = now;
            e.used = frame;
            e.drawn = frame;
            return MaskLookup::Slot(idx);
        }
        if state.builds_this_frame >= MAX_BUILDS_PER_FRAME
            || !try_acquire_heavy_texture_budget(frame)
        {
            state.miss += 1;
            return MaskLookup::Slot(idx);
        }
        if !read_sources(&mut normal_image, &mut noise_image, &mut light_image, true) {
            state.failed += 1;
            state.cache[idx].checked = now;
            state.cache[idx].used = frame;
            state.cache[idx].drawn = frame;
            return MaskLookup::Slot(idx);
        }
    } else if !skip_empty && !try_acquire_heavy_texture_budget(frame) {
        state.miss += 1;
        return MaskLookup::Miss;
    }

    let mut local = [0.0f32; (LOCAL_SIDE * LOCAL_SIDE) as usize];
    let mut max_local = 0.0f32;
    // Preserve the two independent mask channels: B selects windows; A holds
    // their interior brightness. Average in mask space when reducing resolution.
    for y in 0..LOCAL_SIDE {
        for x in 0..LOCAL_SIDE {
            let x0 = x * normal_image.w / LOCAL_SIDE;
            let x1 = (x0 + 1).max((x + 1) * normal_image.w / LOCAL_SIDE);
            let y0 = y * normal_image.h / LOCAL_SIDE;
            let y1 = (y0 + 1).max((y + 1) * normal_image.h / LOCAL_SIDE);
            let mut sum = 0.0f32;
            let mut count = 0u32;
            for iy in y0..y1 {
                for ix in x0..x1 {
                    let pixel = normal_image.at(ix, iy);
                    sum += if !light_map.is_null() {
                        1.0 - ((pixel >> 24) as f32 / 255.0)
                    } else {
                        (1.0 - 4.0 * ((pixel & 255) as f32 / 255.0)).clamp(0.0, 1.0)
                            * ((pixel >> 24) as f32 / 255.0)
                    };
                    count += 1;
                }
            }
            let avg = sum / (count as f32);
            if avg > max_local {
                max_local = avg;
            }
            local[(y * LOCAL_SIDE + x) as usize] = avg;
        }
    }

    let mut rooms = [0.0f32; (TILES * TILES) as usize];
    let mut max_room = 0.0f32;
    if max_local > 0.0 {
        if !light_map.is_null() {
            let (lod_rooms, lod_max) =
                compute_lod_room_grid(controls, normal_image.hash, |u, v, shift| {
                    noise_image.channel(u, v, shift)
                });
            rooms = lod_rooms;
            max_room = lod_max;
        } else {
            for y in 0..TILES {
                for x in 0..TILES {
                    let glass =
                        (noise_image.alpha(x as f32 / 128.0, y as f32 / 128.0) + controls[2])
                            .clamp(0.0, 1.0);
                    let lit =
                        if controls[0] >= noise_image.alpha(x as f32 / 1024.0, y as f32 / 128.0) {
                            1.0f32
                        } else {
                            0.0f32
                        };
                    let rv = ((controls[2] - 0.4) * 2.5 + lit * controls[1] * glass).clamp(0.0, 1.0);
                    if rv > max_room {
                        max_room = rv;
                    }
                    rooms[(y * TILES + x) as usize] = rv;
                }
            }
        }
    }

    // Zero-VRAM fast exit for windowless / zero-alpha walls during live gameplay (`skip_empty`).
    // Does NOT allocate a 512x512 D3D9 texture and does NOT consume the global 1/frame GPU upload slot!
    if same.is_none() && skip_empty && (max_local * max_room * 255.0 + 0.5) < 1.0 {
        state.empty_probes_this_frame += 1;
        state.insert_empty(
            normal,
            noise,
            light_map,
            controls,
            normal_image.hash,
            noise_image.hash,
            light_image.hash,
            frame,
            now,
            bucket,
        );
        return MaskLookup::Empty;
    }

    if same.is_none() && skip_empty && !try_acquire_heavy_texture_budget(frame) {
        return defer_or_fallback(state);
    }
    state.builds_this_frame += 1;

    let mut rgb = 0x00ff_ffffu32;
    if !light_map.is_null() {
        // The native LOD samples this RGB by world XZ. Use its warm-preserving spatial mean for
        // the added layer; no world-sized lightmap bake, readback or mesh copy.
        rgb = compute_lod_lightmap_rgb(&light_image.pixels);
    }

    let mut any_alpha = 0u32;
    let mut pixels = vec![0u32; (SIDE * SIDE) as usize];
    for y in 0..SIDE {
        for x in 0..SIDE {
            let value = local[((y % LOCAL_SIDE) * LOCAL_SIDE + (x % LOCAL_SIDE)) as usize]
                * rooms[((y / LOCAL_SIDE) * TILES + (x / LOCAL_SIDE)) as usize];
            let alpha = (value * 255.0 + 0.5) as u32;
            any_alpha |= alpha;
            pixels[(y * SIDE + x) as usize] = (alpha << 24) | rgb;
        }
    }

    if same.is_none() && skip_empty && any_alpha == 0 {
        state.insert_empty(
            normal,
            noise,
            light_map,
            controls,
            normal_image.hash,
            noise_image.hash,
            light_image.hash,
            frame,
            now,
            bucket,
        );
        return MaskLookup::Empty;
    }

    // V59/V60.3: Reuse the slot's existing 512x512 managed texture in-place ONLY when neither
    // exact nor fallback draws touched it for `>= MIN_EVICT_AGE_FRAMES`. Otherwise allocate a
    // fresh texture and retire the old one safely via `defer_com_release`.
    let existing_tex = state.cache[slot_idx].result;
    let last_touch = crate::bridge::vram_guard::effective_retire_base_frame(
        state.cache[slot_idx].used,
        state.cache[slot_idx].drawn,
    );
    let reusing_tex = !existing_tex.is_null()
        && crate::bridge::vram_guard::is_frame_age_stale(frame, last_touch, MIN_EVICT_AGE_FRAMES);
    let mut result: *mut IDirect3DTexture9 = if reusing_tex {
        existing_tex
    } else {
        std::ptr::null_mut()
    };
    if !reusing_tex {
        if failed(dev_create_texture(
            d,
            SIDE,
            SIDE,
            0,
            0,
            D3DFMT_A8R8G8B8,
            D3DPOOL_MANAGED,
            &mut result,
            std::ptr::null_mut(),
        )) || result.is_null()
        {
            state.failed += 1;
            return same.map_or(MaskLookup::Miss, MaskLookup::Slot);
        }
    }

    let mut valid = true;
    let mut w = SIDE;
    let mut h = SIDE;
    let levels = tex_get_level_count(result);
    for level in 0..levels {
        if !valid {
            break;
        }
        let mut lock = D3DLOCKED_RECT::default();
        if failed(tex_lock_rect(result, level, &mut lock, std::ptr::null(), 0)) {
            valid = false;
            break;
        }
        if lock.p_bits.is_null() || lock.pitch < (w * 4) as i32 {
            valid = false;
        } else {
            let dst_base = lock.p_bits as *mut u8;
            let pitch = lock.pitch as usize;
            for y in 0..h {
                std::ptr::copy_nonoverlapping(
                    pixels.as_ptr().add((y as usize) * (w as usize)) as *const u8,
                    dst_base.add((y as usize) * pitch),
                    (w as usize) * 4,
                );
            }
        }
        if failed(tex_unlock_rect(result, level)) {
            valid = false;
        }
        if w == 1 && h == 1 {
            break;
        }
        let nw = (w / 2).max(1);
        let nh = (h / 2).max(1);
        let mut next = vec![0u32; (nw as usize) * (nh as usize)];
        for y in 0..nh {
            for x in 0..nw {
                let mut a = 0u32;
                for dy in 0..2u32 {
                    for dx in 0..2u32 {
                        let sy = (2 * y + dy).min(h - 1);
                        let sx = (2 * x + dx).min(w - 1);
                        a += pixels[(sy * w + sx) as usize] >> 24;
                    }
                }
                next[(y * nw + x) as usize] = (((a + 2) / 4) << 24) | rgb;
            }
        }
        pixels = next;
        w = nw;
        h = nh;
    }

    if !valid {
        if !reusing_tex {
            com_release(result);
        }
        state.failed += 1;
        return same.map_or(MaskLookup::Miss, MaskLookup::Slot);
    }

    if !state.cache[slot_idx].result.is_null() {
        state.unlink(slot_idx);
    }
    let e = &mut state.cache[slot_idx];
    if reusing_tex {
        e.release_sources_deferred(frame);
        e.next = None;
        state.total_reused += 1;
    } else {
        e.clear_deferred(frame);
    }
    e.normal = normal;
    e.noise = noise;
    com_add_ref(normal);
    com_add_ref(noise);
    e.light_map = light_map;
    if !light_map.is_null() {
        com_add_ref(light_map);
    }
    e.empty = any_alpha == 0;
    e.result = result;
    e.used = frame;
    e.drawn = frame;
    e.checked = now;
    e.normal_hash = normal_image.hash;
    e.noise_hash = noise_image.hash;
    e.light_hash = light_image.hash;
    e.controls = *controls;
    e.bucket = bucket;
    e.next = state.mask_buckets[bucket];
    state.mask_buckets[bucket] = Some(slot_idx);
    state.built += 1;
    state.total_builds += 1;
    MaskLookup::Slot(slot_idx)
}

#[inline]
pub fn is_facade_glow_pair(ps: u64, vs: u64) -> bool {
    (ps == 0x6E33_9077_94B4_44CB && vs == 0x1CE4_9004_AAD8_1EB8)
        || (ps == 0x3E71_63F3_9B71_9930 && vs == 0xEC2F_8D24_F7CC_9D53)
        || (ps == 0xA318_96FC_69E6_5E46 && vs == 0x6071_7531_41EA_4784)
        || (ps == 0x60F8_D280_1374_E3BB && vs == 0x04BF_8D05_C322_A0D6)
        || (ps == 0x8F29_7D90_5593_7476 && vs == 0x7800_59C2_ECAF5BBE)
}

pub unsafe fn warmup_facade_glow(dev: *mut IDirect3DDevice9) {
    if dev.is_null() {
        return;
    }
    let mut state = STATE.write();
    let near_ok = ensure_shader(&mut state, dev, 0);
    let lod_ok = ensure_shader(&mut state, dev, 1);
    let horizon_ok = ensure_shader(&mut state, dev, 2);
    log_msg!(
        "[V57-WARMUP] facade_glow shaders precompiled near={} lod={} horizon={}\n",
        near_ok as i32,
        lod_ok as i32,
        horizon_ok as i32
    );
}

pub fn record_rear_lod_culled(lod: bool) {
    let mut state = STATE.write();
    state.seen += 1;
    if lod {
        state.lod_seen += 1;
    }
    state.rear_lod_culled += 1;
}

pub unsafe fn trim_stale_facade_glow(current_frame: u32, max_idle_frames: u32) -> u32 {
    let mut state = STATE.write();
    let mut freed = 0u32;
    for idx in 0..FACADE_CACHE_SIZE {
        let last_touch = crate::bridge::vram_guard::effective_retire_base_frame(
            state.cache[idx].used,
            state.cache[idx].drawn,
        );
        if !state.cache[idx].result.is_null()
            && crate::bridge::vram_guard::is_frame_age_stale(
                current_frame,
                last_touch,
                max_idle_frames,
            )
        {
            state.unlink(idx);
            state.cache[idx].clear_deferred(current_frame);
            freed += 1;
        }
    }
    for idx in 0..FACADE_EMPTY_CACHE_SIZE {
        if state.empty_cache[idx].occupied()
            && crate::bridge::vram_guard::is_frame_age_stale(
                current_frame,
                state.empty_cache[idx].used,
                max_idle_frames,
            )
        {
            state.unlink_empty(idx);
            state.empty_cache[idx].clear_deferred(current_frame);
        }
    }
    if !state.horizon_tex.is_null()
        && crate::bridge::vram_guard::is_frame_age_stale(
            current_frame,
            state.horizon_used,
            max_idle_frames,
        )
    {
        if !state.horizon_src.is_null() {
            defer_com_release(state.horizon_src, current_frame, DEFAULT_RETIRE_DELAY_FRAMES);
            state.horizon_src = std::ptr::null_mut();
        }
        defer_com_release(state.horizon_tex, current_frame, DEFAULT_RETIRE_DELAY_FRAMES);
        state.horizon_tex = std::ptr::null_mut();
        state.horizon_hash = 0;
        freed += 1;
    }
    if freed > 0 {
        state.cache_full = [false; 2];
    }
    freed
}

/// Refreshes `used` timestamps of all live facade cache slots after returning from vanilla
/// passthrough (`rtx.enableRaytracing = False -> True`) so warm baked facades stay cached.
pub fn touch_facade_glow_frames(current_frame: u32) {
    let mut state = STATE.write();
    for entry in &mut state.cache {
        if !entry.result.is_null() {
            entry.used = current_frame;
            entry.drawn = current_frame;
        }
    }
    for entry in &mut state.empty_cache {
        if entry.occupied() {
            entry.used = current_frame;
        }
    }
    if !state.horizon_tex.is_null() {
        state.horizon_used = current_frame;
    }
    state.worked_frame = u32::MAX;
    state.builds_this_frame = 0;
    state.empty_probes_this_frame = 0;
    state.cache_full = [false; 2];
    state.full_frame = [0; 2];
}

pub fn facade_glow_vram_stats() -> (u32, u64, u64, u64) {
    let state = STATE.read();
    let mut active = 0u32;
    for e in &state.cache {
        if !e.result.is_null() {
            active += 1;
        }
    }
    let mut est_bytes = (active as u64) * FACADE_ENTRY_EST_BYTES;
    if !state.horizon_tex.is_null() {
        est_bytes += HORIZON_ENTRY_EST_BYTES;
    }
    (
        active,
        est_bytes,
        state.total_builds,
        state.total_reused,
    )
}

pub fn facade_glow_telemetry_snapshot() -> FacadeTelemetrySnapshot {
    let state = STATE.read();
    let mut snap = state.last_snapshot;
    let mut active = 0u32;
    for e in &state.cache {
        if !e.result.is_null() {
            active += 1;
        }
    }
    snap.active_slots = active;
    snap.total_builds = state.total_builds;
    snap.total_reused = state.total_reused;
    snap
}

pub fn reset_facade_glow() {
    let mut state = STATE.write();
    state.mask_buckets = [None; FACADE_BUCKETS];
    state.empty_buckets = [None; FACADE_BUCKETS];
    state.empty_cursor = 0;
    state.cache_full = [false; 2];
    state.full_frame = [0; 2];
    unsafe {
        for e in &mut state.cache {
            e.clear_immediate();
        }
        for e in &mut state.empty_cache {
            e.clear_immediate();
        }
        for i in 0..state.decl_cache_count {
            com_release(state.decl_cache[i].decl);
            state.decl_cache[i] = DeclCacheEntry::empty();
        }
        state.decl_cache_count = 0;
        for s in &mut state.shaders {
            com_release(*s);
            *s = std::ptr::null_mut();
        }
        com_release(state.lod_color_declaration);
        state.lod_color_declaration = std::ptr::null_mut();
        com_release(state.horizon_src);
        state.horizon_src = std::ptr::null_mut();
        com_release(state.horizon_tex);
        state.horizon_tex = std::ptr::null_mut();
    }
    state.horizon_hash = 0;
    state.horizon_used = 0;
    state.horizon_checked = 0;
    state.attempted = [false; 3];
    state.worked_frame = u32::MAX;
    state.builds_this_frame = 0;
    state.empty_probes_this_frame = 0;
    state.lod_missed_prev_frame = false;
    state.lod_missed_this_frame = false;
    state.seen = 0;
    state.ready = 0;
    state.drawn = 0;
    state.miss = 0;
    state.fallback_hits = 0;
    state.failed = 0;
    state.built = 0;
    state.lod_seen = 0;
    state.lod_drawn = 0;
    state.horizon_seen = 0;
    state.horizon_drawn = 0;
    state.empty_passes = 0;
    state.faded_passes = 0;
    state.rear_lod_culled = 0;
}

pub fn report_facade_glow() {
    let mut state = STATE.write();
    let mut active = 0u32;
    let mut active_lod = 0u32;
    for (i, e) in state.cache.iter().enumerate() {
        if !e.result.is_null() {
            active += 1;
            if i >= FACADE_NEAR_SLOTS {
                active_lod += 1;
            }
        }
    }
    let empty_cached = state.empty_cache.iter().filter(|e| e.occupied()).count() as u32;
    state.last_snapshot = FacadeTelemetrySnapshot {
        seen: state.seen,
        ready: state.ready,
        drawn: state.drawn,
        built: state.built,
        budget_miss: state.miss,
        failed: state.failed,
        lod_seen: state.lod_seen,
        lod_drawn: state.lod_drawn,
        empty_skipped: state.empty_passes,
        active_slots: active,
        total_builds: state.total_builds,
        total_reused: state.total_reused,
    };
    if state.seen != 0 || state.drawn != 0 {
        log_msg!(
            "[V36-FACADE] seen={} ready={} drawn={} built={} budgetMiss={} fallback={} failed={} lodSeen={} lodDrawn={} horizon={}/{} emptySkipped={} emptyCached={} zeroFadeSkipped={} rearLodCulled={} activeSlots={}/{} (lod={}/{}) reused={}\n",
            state.seen,
            state.ready,
            state.drawn,
            state.built,
            state.miss,
            state.fallback_hits,
            state.failed,
            state.lod_seen,
            state.lod_drawn,
            state.horizon_drawn,
            state.horizon_seen,
            state.empty_passes,
            empty_cached,
            state.faded_passes,
            state.rear_lod_culled,
            active,
            FACADE_CACHE_SIZE,
            active_lod,
            FACADE_LOD_RESERVED_SLOTS,
            state.total_reused
        );
    }
    state.seen = 0;
    state.ready = 0;
    state.drawn = 0;
    state.miss = 0;
    state.fallback_hits = 0;
    state.failed = 0;
    state.built = 0;
    state.lod_seen = 0;
    state.lod_drawn = 0;
    state.horizon_seen = 0;
    state.horizon_drawn = 0;
    state.empty_passes = 0;
    state.faded_passes = 0;
    state.rear_lod_culled = 0;
}

pub struct FacadeGlowDraw {
    device: *mut IDirect3DDevice9,
    textures: SingleTextureScope<*mut IDirect3DDevice9>,
    mask: *mut IDirect3DTexture9,
    texture: *mut IDirect3DBaseTexture9,
    vertex: *mut IDirect3DVertexShader9,
    pixel: *mut IDirect3DPixelShader9,
    declaration: *mut IDirect3DVertexDeclaration9,
    render: [DWORD; 11],
    stages: [[DWORD; 8]; 2],
    sampler: [DWORD; 11],
    changed_render: u32,
    changed_sampler: u32,
    changed_stages: [u32; 2],
    scissor: RECT,
    texture_matrix: D3DMATRIX,
    constants: [f32; 4],
    tint: [f32; 4],
    lod: bool,
    horizon: bool,
    changed: bool,
}

impl FacadeGlowDraw {
    pub fn new(device: *mut IDirect3DDevice9) -> Self {
        Self {
            device,
            textures: SingleTextureScope::new(device),
            mask: std::ptr::null_mut(),
            texture: std::ptr::null_mut(),
            vertex: std::ptr::null_mut(),
            pixel: std::ptr::null_mut(),
            declaration: std::ptr::null_mut(),
            render: [0; 11],
            stages: [[0; 8]; 2],
            sampler: [0; 11],
            changed_render: 0,
            changed_sampler: 0,
            changed_stages: [0; 2],
            scissor: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            texture_matrix: D3DMATRIX::default(),
            constants: [0.0; 4],
            tint: [0.0; 4],
            lod: false,
            horizon: false,
            changed: false,
        }
    }

    pub unsafe fn prepare(
        &mut self,
        ps: u64,
        vs: u64,
        frame: u32,
        diagnostic: Option<&mut dyn Write>,
        skip_empty: bool,
    ) -> bool {
        if !is_facade_glow_pair(ps, vs) {
            return false;
        }
        let mut state = STATE.write();
        state.seen += 1;
        self.lod = ps == 0x60F8_D280_1374_E3BB;
        self.horizon = ps == 0x8F29_7D90_5593_7476;
        if self.lod {
            state.lod_seen += 1;
        } else if self.horizon {
            state.horizon_seen += 1;
        }

        let mut blend: DWORD = 0;
        let mut decl: *mut IDirect3DVertexDeclaration9 = std::ptr::null_mut();
        let decl_ok = if succeeded(dev_get_vertex_declaration(self.device, &mut decl)) && !decl.is_null() {
            let mut cached_kind: Option<u8> = None;
            for i in 0..state.decl_cache_count {
                if state.decl_cache[i].decl == decl {
                    cached_kind = Some(state.decl_cache[i].kind);
                    break;
                }
            }
            let kind = match cached_kind {
                Some(k) => k,
                None => {
                    let mut elements = [D3DVERTEXELEMENT9::default(); MAXD3DDECLLENGTH + 1];
                    let mut count = (MAXD3DDECLLENGTH + 1) as u32;
                    let expected = [
                        D3DVERTEXELEMENT9 {
                            stream: 0,
                            offset: 0,
                            type_: D3DDECLTYPE_FLOAT4,
                            method: 0,
                            usage: D3DDECLUSAGE_POSITION,
                            usage_index: 0,
                        },
                        D3DVERTEXELEMENT9 {
                            stream: 0,
                            offset: 16,
                            type_: D3DDECLTYPE_UBYTE4N,
                            method: 0,
                            usage: D3DDECLUSAGE_COLOR,
                            usage_index: 0,
                        },
                        D3DVERTEXELEMENT9 {
                            stream: 0,
                            offset: 20,
                            type_: D3DDECLTYPE_UBYTE4N,
                            method: 0,
                            usage: D3DDECLUSAGE_COLOR,
                            usage_index: 1,
                        },
                        D3DVERTEXELEMENT9 {
                            stream: 0,
                            offset: 24,
                            type_: D3DDECLTYPE_FLOAT2,
                            method: 0,
                            usage: D3DDECLUSAGE_TEXCOORD,
                            usage_index: 0,
                        },
                        D3DVERTEXELEMENT9 {
                            stream: 0,
                            offset: 32,
                            type_: D3DDECLTYPE_FLOAT2,
                            method: 0,
                            usage: D3DDECLUSAGE_TEXCOORD,
                            usage_index: 1,
                        },
                        D3DVERTEXELEMENT9 {
                            stream: 0,
                            offset: 40,
                            type_: D3DDECLTYPE_FLOAT3,
                            method: 0,
                            usage: D3DDECLUSAGE_NORMAL,
                            usage_index: 0,
                        },
                        D3DVERTEXELEMENT9 {
                            stream: 0,
                            offset: 52,
                            type_: D3DDECLTYPE_FLOAT4,
                            method: 0,
                            usage: D3DDECLUSAGE_TEXCOORD,
                            usage_index: 7,
                        },
                        D3DDECL_END,
                    ];
                    let lod_expected = [
                        D3DVERTEXELEMENT9 {
                            stream: 0,
                            offset: 0,
                            type_: D3DDECLTYPE_FLOAT4,
                            method: 0,
                            usage: D3DDECLUSAGE_POSITION,
                            usage_index: 0,
                        },
                        D3DVERTEXELEMENT9 {
                            stream: 0,
                            offset: 16,
                            type_: D3DDECLTYPE_FLOAT2,
                            method: 0,
                            usage: D3DDECLUSAGE_TEXCOORD,
                            usage_index: 0,
                        },
                        D3DVERTEXELEMENT9 {
                            stream: 0,
                            offset: 24,
                            type_: D3DDECLTYPE_FLOAT3,
                            method: 0,
                            usage: D3DDECLUSAGE_NORMAL,
                            usage_index: 0,
                        },
                        D3DDECL_END,
                    ];
                    let k = if succeeded(vdecl_get_declaration(decl, elements.as_mut_ptr(), &mut count)) {
                        if count == 4 && elements[..4] == lod_expected {
                            2u8
                        } else if count == 8 && elements[..8] == expected {
                            1u8
                        } else {
                            0u8
                        }
                    } else {
                        0u8
                    };
                    if state.decl_cache_count < state.decl_cache.len() {
                        com_add_ref(decl);
                        let idx = state.decl_cache_count;
                        state.decl_cache[idx] = DeclCacheEntry { decl, kind: k };
                        state.decl_cache_count += 1;
                    }
                    k
                }
            };
            if self.lod || self.horizon { kind == 2 } else { kind == 1 }
        } else {
            false
        };
        let mut valid = decl_ok
            && succeeded(dev_get_render_state(
                self.device,
                D3DRS_ALPHABLENDENABLE,
                &mut blend,
            ))
            && (blend == 0 || self.lod || self.horizon);
        com_release(decl);
        if !valid {
            state.failed += 1;
            return false;
        }

        if self.horizon {
            let mut h_lights = [0.0f32; 4];
            let mut h_intensity = [0.0f32; 4];
            if failed(dev_get_pixel_shader_constant_f(
                self.device,
                15,
                h_lights.as_mut_ptr(),
                1,
            )) || failed(dev_get_pixel_shader_constant_f(
                self.device,
                16,
                h_intensity.as_mut_ptr(),
                1,
            )) {
                state.failed += 1;
                return false;
            }
            let fade = horizon_night_fade(h_lights[0].max(0.0), h_intensity[0].max(0.0));
            if skip_empty && fade <= 0.0 {
                state.faded_passes += 1;
                return false;
            }
            // Atmospheric attenuation for 2-4 km distant skyline lights so they sparkle gently
            // across the dark river without overpowering water reflections or flooding silhouettes.
            let eff_alpha = if fade > 0.0 { fade * 0.75 } else { 0.75 };
            self.tint = [0.56, 0.54, 0.52, eff_alpha];
            let mut src_tex: *mut IDirect3DBaseTexture9 = std::ptr::null_mut();
            let tex_ok = succeeded(dev_get_texture(self.device, 2, &mut src_tex))
                && !src_tex.is_null()
                && res_get_type(src_tex) == D3DRTYPE_TEXTURE
                && ensure_shader(&mut state, self.device, 2);
            if tex_ok {
                self.mask = find_or_build_horizon_mask(
                    &mut state,
                    self.device,
                    src_tex as *mut IDirect3DTexture9,
                    frame,
                );
            }
            if let Some(diag) = diagnostic {
                let _ = writeln!(
                    diag,
                    "FACADE_MASK frame={} ps={:016X} source={:p} noise=0x0 lightMap=0x0 controls={:.7},{:.7},0.0000000 ready={} lod=2 tint=1.0000000,1.0000000,1.0000000 fade={:.7}",
                    frame,
                    ps,
                    src_tex,
                    h_lights[0],
                    h_intensity[0],
                    (!self.mask.is_null()) as i32,
                    self.tint[3]
                );
            }
            if !self.mask.is_null() {
                com_add_ref(self.mask);
            }
            com_release(src_tex);
            if !self.mask.is_null() {
                state.ready += 1;
                return true;
            }
            return false;
        }

        let mut lights = [0.0f32; 4];
        let mut intensity = [0.0f32; 4];
        let mut offset = [0.0f32; 4];
        if failed(dev_get_pixel_shader_constant_f(
            self.device,
            if self.lod { 14 } else { 16 },
            lights.as_mut_ptr(),
            1,
        )) || failed(dev_get_pixel_shader_constant_f(
            self.device,
            if self.lod { 15 } else { 17 },
            intensity.as_mut_ptr(),
            1,
        )) || failed(dev_get_pixel_shader_constant_f(
            self.device,
            if self.lod { 17 } else { 32 },
            offset.as_mut_ptr(),
            1,
        )) {
            state.failed += 1;
            return false;
        }

        if self.lod {
            let mut fade = [0.0f32; 4];
            if failed(dev_get_pixel_shader_constant_f(
                self.device,
                13,
                fade.as_mut_ptr(),
                1,
            )) || !fade[0].is_finite()
            {
                state.failed += 1;
                return false;
            }
            self.tint = [1.0, 1.0, 1.0, fade[0].clamp(0.0, 1.0)];
            if skip_empty && self.tint[3] == 0.0 {
                state.faded_passes += 1;
                return false;
            }
        } else {
            let tint_reg = if ps == 0xA318_96FC_69E6_5E46 { 35 } else { 34 };
            if failed(dev_get_pixel_shader_constant_f(
                self.device,
                tint_reg,
                self.tint.as_mut_ptr(),
                1,
            )) {
                state.failed += 1;
                return false;
            }
            self.tint[3] = 1.0; // windowTint alpha was not used by the original PS.
        }

        for v in [
            lights[0],
            intensity[0],
            self.tint[0],
            self.tint[1],
            self.tint[2],
        ] {
            if !v.is_finite() || v < -0.05 || v > 64.0 {
                if state.fail_logs < 4 {
                    state.fail_logs += 1;
                    log_msg!(
                        "[V36-FACADE] constant out of range ps={:016X} lod={} lights={:.4} intensity={:.4} offset={:.4} tint=({:.3},{:.3},{:.3})\n",
                        ps,
                        self.lod as i32,
                        lights[0],
                        intensity[0],
                        offset[0],
                        self.tint[0],
                        self.tint[1],
                        self.tint[2]
                    );
                }
                state.failed += 1;
                return false;
            }
        }
        if !offset[0].is_finite() || offset[0] < -0.05 || offset[0] > 1_000_000.0 {
            if state.fail_logs < 4 {
                state.fail_logs += 1;
                log_msg!(
                    "[V36-FACADE] offset out of range ps={:016X} lod={} offset={:.4}\n",
                    ps,
                    self.lod as i32,
                    offset[0]
                );
            }
            state.failed += 1;
            return false;
        }
        self.tint[0] = self.tint[0].clamp(0.0, 8.0);
        self.tint[1] = self.tint[1].clamp(0.0, 8.0);
        self.tint[2] = self.tint[2].clamp(0.0, 8.0);
        let controls = quantize_facade_controls(
            lights[0].max(0.0),
            intensity[0].max(0.0),
            offset[0].max(0.0),
            self.lod,
        );

        if skip_empty && diagnostic.is_none() {
            // Bounds from the two native room formulas in Mask. The near path
            // still includes the independent positive offset term above 0.4.
            let dark = if self.lod {
                controls[0] <= 0.2 || controls[1] == 0.0 || controls[2] == 0.0
            } else {
                controls[1] == 0.0 && controls[2] <= 0.4
            };
            if dark {
                state.empty_passes += 1;
                return false;
            }
        }

        let mut normal: *mut IDirect3DBaseTexture9 = std::ptr::null_mut();
        let mut noise: *mut IDirect3DBaseTexture9 = std::ptr::null_mut();
        let mut light_map: *mut IDirect3DBaseTexture9 = std::ptr::null_mut();
        valid = succeeded(dev_get_texture(
            self.device,
            if self.lod { 3 } else { 7 },
            &mut normal,
        )) && !normal.is_null()
            && res_get_type(normal) == D3DRTYPE_TEXTURE
            && succeeded(dev_get_texture(self.device, 1, &mut noise))
            && !noise.is_null()
            && res_get_type(noise) == D3DRTYPE_TEXTURE
            && ensure_shader(&mut state, self.device, self.lod as u8);
        if self.lod {
            valid = valid
                && succeeded(dev_get_texture(self.device, 4, &mut light_map))
                && !light_map.is_null()
                && res_get_type(light_map) == D3DRTYPE_TEXTURE;
        }

        let lookup = if valid {
            find_or_build_mask(
                &mut state,
                self.device,
                normal as *mut IDirect3DTexture9,
                noise as *mut IDirect3DTexture9,
                light_map as *mut IDirect3DTexture9,
                &controls,
                frame,
                self.lod,
                skip_empty,
            )
        } else {
            MaskLookup::Miss
        };
        match lookup {
            MaskLookup::Slot(idx) => {
                if skip_empty && state.cache[idx].empty {
                    state.empty_passes += 1;
                } else {
                    self.mask = state.cache[idx].result;
                }
            }
            MaskLookup::Empty => {
                state.empty_passes += 1;
            }
            MaskLookup::Miss => {}
        }
        if let Some(diag) = diagnostic {
            let _ = writeln!(
                diag,
                "FACADE_MASK frame={} ps={:016X} source={:p} noise={:p} lightMap={:p} controls={:.7},{:.7},{:.7} ready={} lod={} tint={:.7},{:.7},{:.7} fade={:.7}",
                frame,
                ps,
                normal,
                noise,
                light_map,
                controls[0],
                controls[1],
                controls[2],
                (!self.mask.is_null()) as i32,
                self.lod as i32,
                self.tint[0],
                self.tint[1],
                self.tint[2],
                self.tint[3]
            );
        }
        if !self.mask.is_null() {
            com_add_ref(self.mask);
        }
        com_release(normal);
        com_release(noise);
        com_release(light_map);
        if !self.mask.is_null() {
            state.ready += 1;
            return true;
        }
        false
    }

    pub unsafe fn begin(&mut self) -> bool {
        if self.mask.is_null() || self.changed {
            return false;
        }
        let mut valid = succeeded(dev_get_vertex_shader(self.device, &mut self.vertex))
            && succeeded(dev_get_pixel_shader(self.device, &mut self.pixel))
            && succeeded(dev_get_texture(self.device, 0, &mut self.texture))
            && succeeded(dev_get_vertex_shader_constant_f(
                self.device,
                250,
                self.constants.as_mut_ptr(),
                1,
            ))
            && succeeded(dev_get_scissor_rect(self.device, &mut self.scissor))
            && succeeded(dev_get_transform(
                self.device,
                D3DTS_TEXTURE0,
                &mut self.texture_matrix,
            ));
        if self.lod || self.horizon {
            valid = valid
                && succeeded(dev_get_vertex_declaration(
                    self.device,
                    &mut self.declaration,
                ));
        }
        for i in 0..11 {
            if !valid {
                break;
            }
            valid = succeeded(dev_get_render_state(self.device, RS[i], &mut self.render[i]))
                && succeeded(dev_get_sampler_state(
                    self.device,
                    0,
                    SS[i],
                    &mut self.sampler[i],
                ));
        }
        for i in 0..8 {
            if !valid {
                break;
            }
            valid = succeeded(dev_get_texture_stage_state(
                self.device,
                0,
                TS[i],
                &mut self.stages[0][i],
            ));
        }
        for i in [0usize, 3usize] {
            if valid {
                valid = succeeded(dev_get_texture_stage_state(
                    self.device,
                    1,
                    TS[i],
                    &mut self.stages[1][i],
                ));
            }
        }
        if !valid {
            STATE.write().failed += 1;
            return false;
        }

        let shader_slot = if self.horizon {
            2usize
        } else if self.lod {
            1usize
        } else {
            0usize
        };
        let (shader, lod_decl) = {
            let state = STATE.read();
            (state.shaders[shader_slot], state.lod_color_declaration)
        };

        self.changed = true;
        if self.lod || self.horizon {
            valid = succeeded(dev_set_vertex_declaration(self.device, lod_decl));
        }
        let uv_scale = if self.horizon { 1.0 } else { 1.0 / TILES as f32 };
        let uv_matrix = D3DMATRIX {
            m: [
                [uv_scale, 0.0, 0.0, 0.0],
                [0.0, uv_scale, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
        };
        let empty = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let bias_bits: DWORD = (-0.00001f32).to_bits();
        let render: [DWORD; 11] = [
            0,
            0,
            1,
            D3DBLEND_SRCALPHA,
            D3DBLEND_ONE,
            D3DBLENDOP_ADD,
            1,
            D3DMCS_COLOR1,
            0,
            1,
            bias_bits,
        ];
        let stages: [DWORD; 8] = [
            if self.lod || self.horizon {
                D3DTOP_MODULATE
            } else {
                D3DTOP_SELECTARG2
            },
            D3DTA_TEXTURE,
            D3DTA_DIFFUSE,
            D3DTOP_MODULATE,
            D3DTA_TEXTURE,
            D3DTA_DIFFUSE,
            0,
            if self.horizon {
                D3DTTFF_DISABLE
            } else {
                D3DTTFF_COUNT2
            },
        ];
        let sampler: [DWORD; 11] = [
            D3DTADDRESS_WRAP,
            if self.horizon {
                D3DTADDRESS_CLAMP
            } else {
                D3DTADDRESS_WRAP
            },
            D3DTADDRESS_WRAP,
            0,
            D3DTEXF_LINEAR,
            D3DTEXF_LINEAR,
            D3DTEXF_LINEAR,
            0,
            0,
            1,
            0,
        ];
        for i in 0..11 {
            if !valid {
                break;
            }
            if self.render[i] != render[i] {
                self.changed_render |= 1u32 << i;
                valid = succeeded(dev_set_render_state(self.device, RS[i], render[i]));
            }
            if valid && self.sampler[i] != sampler[i] {
                self.changed_sampler |= 1u32 << i;
                valid = succeeded(dev_set_sampler_state(self.device, 0, SS[i], sampler[i]));
            }
        }
        for i in 0..8 {
            if valid && self.stages[0][i] != stages[i] {
                self.changed_stages[0] |= 1u32 << i;
                valid = succeeded(dev_set_texture_stage_state(self.device, 0, TS[i], stages[i]));
            }
        }
        for i in [0usize, 3usize] {
            if valid && self.stages[1][i] != D3DTOP_DISABLE {
                self.changed_stages[1] |= 1u32 << i;
                valid = succeeded(dev_set_texture_stage_state(
                    self.device,
                    1,
                    TS[i],
                    D3DTOP_DISABLE,
                ));
            }
        }
        valid = valid
            && succeeded(dev_set_scissor_rect(self.device, &empty))
            && succeeded(dev_set_texture(
                self.device,
                0,
                self.mask as *mut IDirect3DBaseTexture9,
            ))
            && succeeded(dev_set_transform(self.device, D3DTS_TEXTURE0, &uv_matrix))
            && succeeded(dev_set_vertex_shader(self.device, shader))
            && succeeded(dev_set_pixel_shader(self.device, std::ptr::null_mut()))
            && succeeded(dev_set_vertex_shader_constant_f(
                self.device,
                250,
                self.tint.as_ptr(),
                1,
            ))
            && self.textures.apply();
        if !valid {
            STATE.write().failed += 1;
            self.restore();
            return false;
        }
        let mut state = STATE.write();
        state.drawn += 1;
        if self.lod {
            state.lod_drawn += 1;
        } else if self.horizon {
            state.horizon_drawn += 1;
        }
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
        dev_set_vertex_shader_constant_f(self.device, 250, self.constants.as_ptr(), 1);
        dev_set_scissor_rect(self.device, &self.scissor);
        dev_set_transform(self.device, D3DTS_TEXTURE0, &self.texture_matrix);
        if self.lod || self.horizon {
            dev_set_vertex_declaration(self.device, self.declaration);
        }
        for i in 0..11 {
            if (self.changed_render & (1u32 << i)) != 0 {
                dev_set_render_state(self.device, RS[i], self.render[i]);
            }
            if (self.changed_sampler & (1u32 << i)) != 0 {
                dev_set_sampler_state(self.device, 0, SS[i], self.sampler[i]);
            }
        }
        for s in 0..2 {
            for i in 0..8 {
                if (self.changed_stages[s] & (1u32 << i)) != 0 {
                    dev_set_texture_stage_state(self.device, s as u32, TS[i], self.stages[s][i]);
                }
            }
        }
        self.changed_render = 0;
        self.changed_sampler = 0;
        self.changed_stages = [0; 2];
        self.changed = false;
    }
}

impl Drop for FacadeGlowDraw {
    fn drop(&mut self) {
        unsafe {
            self.restore();
            com_release(self.mask);
            com_release(self.texture);
            com_release(self.vertex);
            com_release(self.pixel);
            com_release(self.declaration);
        }
    }
}
