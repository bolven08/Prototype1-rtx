// Hardware D3D9 device tests on hidden offscreen windows (no Present).
// Run sequentially: `cargo test --target i686-pc-windows-msvc --test device_tests -- --test-threads=1`

use prototype_rtx::bridge::facade_glow::{
    report_facade_glow, reset_facade_glow, FacadeGlowDraw,
};
use prototype_rtx::bridge::particle_atlas::{prepare_premultiplied_atlas, reset_particle_atlases};
use prototype_rtx::bridge::particle_blend::{build_particle_residual_shader, ParticleBlendDraw};
use prototype_rtx::bridge::particle_probe::{
    begin_particle_probe, dump_particle_buffer, end_particle_probe, initialize_particle_probe,
    shutdown_particle_probe,
};
use prototype_rtx::bridge::particle_query_replay::{
    get_particle_query_replay_stats, initialize_particle_query_replay, particle_query_replay_frame,
    queue_particle_query_replay, reset_particle_query_replay_stats_for_test,
    shutdown_particle_query_replay,
};
use prototype_rtx::bridge::smoke_bridge::{report_smoke_bridge, reset_smoke_bridge, SmokeDraw};
use prototype_rtx::bridge::submission_diagnostics::{
    can_start_depth_only_query, dump_submission_state, initialize_submission_diagnostics,
    mark_plugin_raster_query, set_submission_query_barrier, shutdown_submission_diagnostics,
};
use prototype_rtx::bridge::vertex_range_guard::{
    get_vertex_range_stats, initialize_vertex_range_guard, reset_vertex_range_guard,
    reset_vertex_range_stats_for_test, set_vertex_range_guard_enabled, shutdown_vertex_range_guard,
    VertexRangeGuard,
};
use prototype_rtx::bridge::window_glow::{report_window_glow, reset_window_glow, WindowGlowDraw};
use prototype_rtx::engine::identity::{
    identify_remix_bridge, resolve_engine_identity, resolve_engine_identity_for_module,
    resolve_engine_layout, EngineResolveMode, RemixBridgeIdentity, ENGINE_SHA256_18E4,
    ENGINE_SHA256_D331,
};
use prototype_rtx::ffi::remix_api::RemixApiExtensions;
use windows_sys::Win32::Foundation::FreeLibrary;
use windows_sys::Win32::System::LibraryLoader::{LoadLibraryExA, DONT_RESOLVE_DLL_REFERENCES};
use prototype_rtx::ffi::d3d9::{
    com_release, d3d9_create_device, dev_begin_scene, dev_clear, dev_create_index_buffer,
    dev_create_offscreen_plain_surface, dev_create_pixel_shader, dev_create_query,
    dev_create_texture, dev_create_vertex_buffer, dev_create_vertex_declaration,
    dev_create_vertex_shader, dev_create_volume_texture, dev_draw_indexed_primitive,
    dev_draw_primitive, dev_draw_primitive_up, dev_end_scene, dev_get_indices, dev_get_material,
    dev_get_pixel_shader, dev_get_render_state, dev_get_render_target, dev_get_render_target_data,
    dev_get_sampler_state, dev_get_scissor_rect, dev_get_stream_source, dev_get_texture,
    dev_get_texture_stage_state, dev_get_transform,
    dev_get_vertex_declaration, dev_get_vertex_shader, dev_get_vertex_shader_constant_f,
    dev_reset, dev_set_fvf, dev_set_indices, dev_set_pixel_shader,
    dev_set_pixel_shader_constant_f, dev_set_render_state, dev_set_sampler_state,
    dev_set_stream_source, dev_set_texture, dev_set_texture_stage_state, dev_set_transform,
    dev_set_vertex_declaration, dev_set_vertex_shader, dev_set_vertex_shader_constant_f, ib_lock,
    ib_unlock, query_issue, succeeded, surf_get_desc, surf_lock_rect, surf_unlock_rect,
    tex_get_level_count, tex_get_level_desc, tex_lock_rect, tex_unlock_rect, vb_lock, vb_unlock,
    vdecl_get_declaration, vol_tex_lock_box, vol_tex_unlock_box, ComRef, Direct3DCreate9,
    D3DBLENDOP_ADD, D3DBLEND_INVSRCALPHA, D3DBLEND_ONE, D3DBLEND_SRCALPHA, D3DCLEAR_TARGET,
    D3DCLEAR_ZBUFFER, D3DCMP_GREATER, D3DCMP_LESSEQUAL, D3DCREATE_FPU_PRESERVE,
    D3DCREATE_HARDWARE_VERTEXPROCESSING, D3DCREATE_MULTITHREADED, D3DCULL_NONE,
    D3DDECLMETHOD_DEFAULT, D3DDECLTYPE_D3DCOLOR, D3DDECLTYPE_FLOAT2, D3DDECLTYPE_FLOAT3,
    D3DDECLTYPE_FLOAT4, D3DDECLTYPE_UBYTE4N, D3DDECLUSAGE_COLOR, D3DDECLUSAGE_NORMAL,
    D3DDECLUSAGE_POSITION, D3DDECLUSAGE_TEXCOORD, D3DDECL_END, D3DDEVTYPE_HAL, D3DFMT_A8,
    D3DFMT_A8R8G8B8, D3DFMT_D16, D3DFMT_D24S8, D3DFMT_DXT3, D3DFMT_DXT5, D3DFMT_INDEX16,
    D3DFMT_R32F, D3DFMT_UNKNOWN, D3DFMT_X8R8G8B8, D3DFVF_DIFFUSE, D3DFVF_TEX1, D3DFVF_XYZRHW,
    D3DISSUE_BEGIN, D3DISSUE_END, D3DLOCKED_BOX, D3DLOCKED_RECT, D3DLOCK_DISCARD,
    D3DLOCK_NOOVERWRITE, D3DLOCK_READONLY, D3DMATERIAL9, D3DMATRIX, D3DPOOL_DEFAULT,
    D3DPOOL_MANAGED, D3DPOOL_SYSTEMMEM, D3DPRESENT_PARAMETERS, D3DPT_TRIANGLELIST,
    D3DPT_TRIANGLESTRIP,
    D3DQUERYTYPE_EVENT, D3DQUERYTYPE_OCCLUSION, D3DRS_ALPHABLENDENABLE, D3DRS_ALPHATESTENABLE,
    D3DRS_BLENDOP, D3DRS_COLORVERTEX, D3DRS_CULLMODE, D3DRS_DEPTHBIAS, D3DRS_DESTBLEND,
    D3DRS_DIFFUSEMATERIALSOURCE, D3DRS_LIGHTING, D3DRS_SCISSORTESTENABLE, D3DRS_SRCBLEND,
    D3DRS_TEXTUREFACTOR, D3DRS_ZENABLE, D3DRS_ZFUNC, D3DRS_ZWRITEENABLE, D3DSAMP_ADDRESSU,
    D3DSAMP_ADDRESSV, D3DSAMP_ADDRESSW, D3DSAMP_BORDERCOLOR, D3DSAMP_MAGFILTER,
    D3DSAMP_MAXANISOTROPY, D3DSAMP_MAXMIPLEVEL, D3DSAMP_MINFILTER, D3DSAMP_MIPFILTER,
    D3DSAMP_MIPMAPLODBIAS, D3DSAMP_SRGBTEXTURE, D3DSURFACE_DESC, D3DSWAPEFFECT_DISCARD,
    D3DTADDRESS_CLAMP, D3DTA_DIFFUSE, D3DTA_TEXTURE, D3DTEXF_NONE, D3DTEXF_POINT, D3DTOP_DISABLE,
    D3DTOP_MODULATE, D3DTOP_SELECTARG1, D3DTSS_ALPHAARG1, D3DTSS_ALPHAARG2, D3DTSS_ALPHAOP,
    D3DTSS_COLORARG1, D3DTSS_COLORARG2, D3DTSS_COLOROP, D3DTSS_TEXCOORDINDEX,
    D3DTSS_TEXTURETRANSFORMFLAGS, D3DTS_PROJECTION, D3DTS_TEXTURE0, D3DTS_VIEW, D3DTS_WORLD,
    D3DTTFF_DISABLE, D3DUSAGE_DYNAMIC, D3DUSAGE_WRITEONLY, D3DVERTEXELEMENT9,
    D3DVERTEXTEXTURESAMPLER0, D3D_SDK_VERSION, DWORD, IDirect3D9, IDirect3DBaseTexture9,
    IDirect3DDevice9, IDirect3DIndexBuffer9, IDirect3DPixelShader9, IDirect3DQuery9,
    IDirect3DSurface9, IDirect3DTexture9, IDirect3DVertexBuffer9, IDirect3DVertexDeclaration9,
    IDirect3DVertexShader9, IDirect3DVolumeTexture9, MAXD3DDECLLENGTH,
};
use prototype_rtx::ffi::d3dx9::{
    d3dx_buffer_ptr, d3dx_buffer_size, D3DXAssembleShader, D3DXCompileShader, ID3DXBuffer,
};
use prototype_rtx::ffi::minhook::{
    MH_Initialize, MH_ERROR_ALREADY_INITIALIZED, MH_OK,
};
use prototype_rtx::log::set_log_to_stdout;
use prototype_rtx::math::matrix;
use prototype_rtx::math::paint_math::decode_paint_texel;
use std::ffi::{c_void, CStr};
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, WNDCLASSW, WS_POPUP,
};

struct HiddenWindow(HWND);

impl HiddenWindow {
    fn create(class_name: &str, w: i32, h: i32) -> Self {
        let wide: Vec<u16> = class_name.encode_utf16().chain(std::iter::once(0)).collect();
        let empty: [u16; 1] = [0];
        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(DefWindowProcW);
            wc.hInstance = hinst;
            wc.lpszClassName = wide.as_ptr();
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                0,
                wide.as_ptr(),
                empty.as_ptr(),
                WS_POPUP,
                0,
                0,
                w,
                h,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinst,
                std::ptr::null(),
            );
            assert!(!hwnd.is_null(), "CreateWindowExW failed");
            Self(hwnd)
        }
    }
}

impl Drop for HiddenWindow {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { DestroyWindow(self.0) };
        }
    }
}

fn ensure_minhook() {
    let st = unsafe { MH_Initialize() };
    assert!(st == MH_OK || st == MH_ERROR_ALREADY_INITIALIZED, "MH_Initialize failed: {st}");
}

fn compile_hlsl(source: &str, profile: &str) -> Vec<DWORD> {
    let prof_c = format!("{profile}\0");
    unsafe {
        let mut code: *mut ID3DXBuffer = std::ptr::null_mut();
        let mut errors: *mut ID3DXBuffer = std::ptr::null_mut();
        let hr = D3DXCompileShader(
            source.as_ptr() as *const i8,
            source.len() as u32,
            std::ptr::null(),
            std::ptr::null_mut(),
            b"main\0".as_ptr() as *const i8,
            prof_c.as_ptr() as *const i8,
            0,
            &mut code,
            &mut errors,
            std::ptr::null_mut(),
        );
        if !errors.is_null() {
            if !succeeded(hr) {
                let msg = CStr::from_ptr(d3dx_buffer_ptr(errors) as *const i8).to_string_lossy();
                panic!("D3DXCompileShader({profile}) failed: {msg}");
            }
            com_release(errors);
        }
        assert!(succeeded(hr) && !code.is_null());
        let ptr = d3dx_buffer_ptr(code) as *const DWORD;
        let count = (d3dx_buffer_size(code) / 4) as usize;
        let out = std::slice::from_raw_parts(ptr, count).to_vec();
        com_release(code);
        out
    }
}

fn assemble_asm(source: &str) -> Vec<DWORD> {
    unsafe {
        let mut code: *mut ID3DXBuffer = std::ptr::null_mut();
        let mut errors: *mut ID3DXBuffer = std::ptr::null_mut();
        let hr = D3DXAssembleShader(
            source.as_ptr() as *const i8,
            source.len() as u32,
            std::ptr::null(),
            std::ptr::null_mut(),
            0,
            &mut code,
            &mut errors,
        );
        if !errors.is_null() {
            if !succeeded(hr) {
                let msg = CStr::from_ptr(d3dx_buffer_ptr(errors) as *const i8).to_string_lossy();
                panic!("D3DXAssembleShader failed: {msg}");
            }
            com_release(errors);
        }
        assert!(succeeded(hr) && !code.is_null());
        let ptr = d3dx_buffer_ptr(code) as *const DWORD;
        let count = (d3dx_buffer_size(code) / 4) as usize;
        let out = std::slice::from_raw_parts(ptr, count).to_vec();
        com_release(code);
        out
    }
}

unsafe fn create_device(
    hwnd: HWND,
    w: u32,
    h: u32,
    fmt: u32,
    depth_fmt: u32,
    multithreaded: bool,
) -> (ComRef<IDirect3D9>, ComRef<IDirect3DDevice9>, D3DPRESENT_PARAMETERS) {
    let api = ComRef::from_raw(Direct3DCreate9(D3D_SDK_VERSION));
    assert!(!api.is_null(), "Direct3DCreate9 failed");
    let mut pp = D3DPRESENT_PARAMETERS {
        windowed: 1,
        swap_effect: D3DSWAPEFFECT_DISCARD,
        h_device_window: hwnd,
        back_buffer_width: w,
        back_buffer_height: h,
        back_buffer_format: fmt,
        enable_auto_depth_stencil: if depth_fmt != 0 { 1 } else { 0 },
        auto_depth_stencil_format: depth_fmt,
        ..Default::default()
    };
    let mut flags = D3DCREATE_HARDWARE_VERTEXPROCESSING | D3DCREATE_FPU_PRESERVE;
    if multithreaded {
        flags |= D3DCREATE_MULTITHREADED;
    }
    let mut dev: ComRef<IDirect3DDevice9> = ComRef::null();
    let hr = d3d9_create_device(api.as_ptr(), 0, D3DDEVTYPE_HAL, hwnd, flags, &mut pp, dev.out_ptr());
    assert!(succeeded(hr) && !dev.is_null(), "CreateDevice failed hr={hr:#010X}");
    (api, dev, pp)
}

unsafe fn snapshot_smoke_state(d: *mut IDirect3DDevice9) -> Vec<DWORD> {
    let mut result = Vec::new();
    let mut v: DWORD = 0;
    for r in [
        D3DRS_LIGHTING,
        D3DRS_ALPHATESTENABLE,
        D3DRS_ZENABLE,
        D3DRS_ZFUNC,
        D3DRS_ALPHABLENDENABLE,
        D3DRS_SRCBLEND,
        D3DRS_DESTBLEND,
        D3DRS_BLENDOP,
        D3DRS_ZWRITEENABLE,
        D3DRS_TEXTUREFACTOR,
    ] {
        assert!(succeeded(dev_get_render_state(d, r, &mut v)));
        result.push(v);
    }
    for s in 0..2u32 {
        for t in [
            D3DTSS_COLOROP,
            D3DTSS_COLORARG1,
            D3DTSS_COLORARG2,
            D3DTSS_ALPHAOP,
            D3DTSS_ALPHAARG1,
            D3DTSS_ALPHAARG2,
            D3DTSS_TEXCOORDINDEX,
            D3DTSS_TEXTURETRANSFORMFLAGS,
        ] {
            assert!(succeeded(dev_get_texture_stage_state(d, s, t, &mut v)));
            result.push(v);
        }
    }
    for s in [0u32, D3DVERTEXTEXTURESAMPLER0] {
        let mut tex: ComRef<IDirect3DBaseTexture9> = ComRef::null();
        assert!(succeeded(dev_get_texture(d, s, tex.out_ptr())));
        result.push(tex.as_ptr() as usize as DWORD);
        for t in [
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
        ] {
            assert!(succeeded(dev_get_sampler_state(d, s, t, &mut v)));
            result.push(v);
        }
    }
    let mut vs: ComRef<IDirect3DVertexShader9> = ComRef::null();
    let mut ps: ComRef<IDirect3DPixelShader9> = ComRef::null();
    dev_get_vertex_shader(d, vs.out_ptr());
    dev_get_pixel_shader(d, ps.out_ptr());
    result.push(vs.as_ptr() as usize as DWORD);
    result.push(ps.as_ptr() as usize as DWORD);
    let mut decl: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
    assert!(succeeded(dev_get_vertex_declaration(d, decl.out_ptr())));
    result.push(decl.as_ptr() as usize as DWORD);
    let mut constants = [0.0f32; 223 * 4];
    assert!(succeeded(dev_get_vertex_shader_constant_f(d, 0, constants.as_mut_ptr(), 223)));
    for f in constants {
        result.push(f.to_bits());
    }
    result
}

#[test]
fn smoke_atlas_and_blend_device() {
    set_log_to_stdout(true);
    let win = HiddenWindow::create("PrototypeSmokeTestRust", 4, 4);
    unsafe {
        let (_api, device, _pp) = create_device(win.0, 4, 4, D3DFMT_UNKNOWN, D3DFMT_D16, false);
        let d = device.as_ptr();

        let mut volume: ComRef<IDirect3DVolumeTexture9> = ComRef::null();
        assert!(succeeded(dev_create_volume_texture(
            d, 2, 2, 2, 1, 0, D3DFMT_R32F, D3DPOOL_MANAGED, volume.out_ptr(), std::ptr::null_mut()
        )));
        let mut bx = D3DLOCKED_BOX::default();
        assert!(succeeded(vol_tex_lock_box(volume.as_ptr(), 0, &mut bx, std::ptr::null(), 0)));
        for z in 0..2usize {
            for y in 0..2usize {
                for x in 0..2usize {
                    let p = (bx.p_bits as *mut u8)
                        .add(z * bx.slice_pitch as usize + y * bx.row_pitch as usize + x * 4)
                        as *mut f32;
                    *p = 0.8f32;
                }
            }
        }
        assert!(succeeded(vol_tex_unlock_box(volume.as_ptr(), 0)));
        assert!(succeeded(dev_set_texture(d, 0, volume.as_ptr() as *mut IDirect3DBaseTexture9)));

        let mut prior_vt: ComRef<IDirect3DTexture9> = ComRef::null();
        assert!(succeeded(dev_create_texture(
            d, 2, 2, 1, 0, D3DFMT_R32F, D3DPOOL_MANAGED, prior_vt.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_set_texture(
            d,
            D3DVERTEXTEXTURESAMPLER0,
            prior_vt.as_ptr() as *mut IDirect3DBaseTexture9
        )));

        let prior_vs_code = compile_hlsl("float4 main(float4 p:POSITION):POSITION{return p;}", "vs_3_0");
        let mut prior_vs: ComRef<IDirect3DVertexShader9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_shader(d, prior_vs_code.as_ptr(), prior_vs.out_ptr())));
        assert!(succeeded(dev_set_vertex_shader(d, prior_vs.as_ptr())));

        let prior_ps_code = compile_hlsl("float4 main():COLOR0{return float4(1,0,1,1);}", "ps_3_0");
        let mut prior_ps: ComRef<IDirect3DPixelShader9> = ComRef::null();
        assert!(succeeded(dev_create_pixel_shader(d, prior_ps_code.as_ptr(), prior_ps.out_ptr())));
        assert!(succeeded(dev_set_pixel_shader(d, prior_ps.as_ptr())));

        let prior_constants: [f32; 12] = [2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0];
        assert!(succeeded(dev_set_vertex_shader_constant_f(d, 220, prior_constants.as_ptr(), 3)));

        let id = matrix::identity();
        dev_set_vertex_shader_constant_f(d, 0, id.m[0].as_ptr(), 4);
        dev_set_vertex_shader_constant_f(d, 4, id.m[0].as_ptr(), 3);
        let values: [[f32; 4]; 5] = [
            [0.0, 0.0, -2.0, 0.0],
            [0.0, 0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0, 1.0],
            [0.0, 0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, 0.0],
        ];
        dev_set_vertex_shader_constant_f(d, 10, values[0].as_ptr(), 5);
        let a = [1.0f32, 0.5, 0.25, 1.0];
        let b = [0.0f32, 0.0, 0.0, 0.0];
        let one = [1.0f32, 0.0, 0.0, 0.0];
        dev_set_pixel_shader_constant_f(d, 2, a.as_ptr(), 1);
        dev_set_pixel_shader_constant_f(d, 3, b.as_ptr(), 1);
        for r in [8u32, 9, 10] {
            dev_set_pixel_shader_constant_f(d, r, one.as_ptr(), 1);
        }
        dev_set_render_state(d, D3DRS_ZWRITEENABLE, 0);
        dev_set_render_state(d, D3DRS_ALPHABLENDENABLE, 1);
        dev_set_render_state(d, D3DRS_SRCBLEND, D3DBLEND_SRCALPHA);
        dev_set_render_state(d, D3DRS_DESTBLEND, D3DBLEND_INVSRCALPHA);
        dev_set_render_state(d, D3DRS_CULLMODE, D3DCULL_NONE);
        dev_set_render_state(d, D3DRS_ALPHATESTENABLE, 1);
        dev_set_render_state(d, D3DRS_ZFUNC, D3DCMP_GREATER);

        let elements = [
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
        let mut decl: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_declaration(d, elements.as_ptr(), decl.out_ptr())));
        dev_set_vertex_declaration(d, decl.as_ptr());

        let mut vertices: [[f32; 7]; 3] = [
            [-1.0, -1.0, 0.5, 1.0, 0.0, 0.0, 0.0],
            [3.0, -1.0, 0.5, 1.0, 0.0, 0.0, 0.0],
            [-1.0, 3.0, 0.5, 1.0, 0.0, 0.0, 0.0],
        ];
        for v in &mut vertices {
            let len = (v[0] * v[0] + v[1] * v[1] + 2.5 * 2.5).sqrt();
            v[4] = -v[0] / len;
            v[5] = -v[1] / len;
            v[6] = -2.5 / len;
        }
        let before = snapshot_smoke_state(d);
        assert!(succeeded(dev_clear(d, 0, std::ptr::null(), D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, 0xff00_0000, 1.0, 0)));
        assert!(succeeded(dev_begin_scene(d)));
        {
            let mut smoke = SmokeDraw::new(d);
            assert!(smoke.apply(), "SmokeDraw::apply failed");
            let mut active: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
            assert!(succeeded(dev_get_vertex_declaration(d, active.out_ptr())));
            let mut input = [D3DVERTEXELEMENT9::default(); MAXD3DDECLLENGTH + 1];
            let mut count = (MAXD3DDECLLENGTH + 1) as u32;
            assert!(succeeded(vdecl_get_declaration(active.as_ptr(), input.as_mut_ptr(), &mut count)));
            let color0 = input[..(count as usize - 1)]
                .iter()
                .any(|el| el.usage == D3DDECLUSAGE_COLOR && el.usage_index == 0);
            assert!(color0, "smoke declaration must expose COLOR0");
            assert!(succeeded(dev_draw_primitive_up(
                d,
                D3DPT_TRIANGLELIST,
                1,
                vertices.as_ptr().cast(),
                std::mem::size_of::<[f32; 7]>() as u32
            )));
        }
        assert!(succeeded(dev_end_scene(d)));
        assert_eq!(before, snapshot_smoke_state(d), "SmokeDraw did not restore state");

        let mut target: ComRef<IDirect3DSurface9> = ComRef::null();
        let mut readback: ComRef<IDirect3DSurface9> = ComRef::null();
        assert!(succeeded(dev_get_render_target(d, 0, target.out_ptr())));
        let mut target_desc = D3DSURFACE_DESC::default();
        surf_get_desc(target.as_ptr(), &mut target_desc);
        assert!(succeeded(dev_create_offscreen_plain_surface(
            d, 4, 4, target_desc.format, D3DPOOL_SYSTEMMEM, readback.out_ptr(), std::ptr::null_mut()
        )));
        let read_pixel = || -> DWORD {
            assert!(succeeded(dev_get_render_target_data(d, target.as_ptr(), readback.as_ptr())));
            let mut lock = D3DLOCKED_RECT::default();
            assert!(succeeded(surf_lock_rect(readback.as_ptr(), &mut lock, std::ptr::null(), D3DLOCK_READONLY)));
            let px = *((lock.p_bits as *const u8).add(2 * lock.pitch as usize + 8) as *const DWORD);
            surf_unlock_rect(readback.as_ptr());
            px
        };
        let pixel = read_pixel();
        let expected = [131i32, 65, 33];
        for (i, shift) in [16u32, 8, 0].into_iter().enumerate() {
            let actual = ((pixel >> shift) & 255) as i32;
            assert!((actual - expected[i]).abs() <= 3, "smoke pixel={pixel:#010X} ch {i}: {actual} vs {}", expected[i]);
        }

        // Invalid variation rejected cleanly without mutating state
        let invalid = [-1.0f32, 0.0, 0.0, 0.0];
        dev_set_pixel_shader_constant_f(d, 9, invalid.as_ptr(), 1);
        let original = snapshot_smoke_state(d);
        {
            let mut smoke = SmokeDraw::new(d);
            assert!(!smoke.apply());
        }
        assert_eq!(original, snapshot_smoke_state(d));

        // Premultiplied atlas preparation + mip chain + zero-alpha particle
        let mut atlas: ComRef<IDirect3DTexture9> = ComRef::null();
        assert!(succeeded(dev_create_texture(
            d, 8, 8, 0, 0, D3DFMT_DXT3, D3DPOOL_MANAGED, atlas.out_ptr(), std::ptr::null_mut()
        )));
        let block: [u8; 16] = [0x50, 0xfa, 0x50, 0xfa, 0x50, 0xfa, 0x50, 0xfa, 255, 255, 0, 0, 0, 0, 0, 0];
        let levels = tex_get_level_count(atlas.as_ptr());
        for level in 0..levels {
            let mut desc = D3DSURFACE_DESC::default();
            tex_get_level_desc(atlas.as_ptr(), level, &mut desc);
            let mut data = D3DLOCKED_RECT::default();
            assert!(succeeded(tex_lock_rect(atlas.as_ptr(), level, &mut data, std::ptr::null(), 0)));
            for y in 0..((desc.height + 3) / 4) {
                for x in 0..((desc.width + 3) / 4) {
                    std::ptr::copy_nonoverlapping(
                        block.as_ptr(),
                        (data.p_bits as *mut u8).add(y as usize * data.pitch as usize + x as usize * 16),
                        16,
                    );
                }
            }
            assert!(succeeded(tex_unlock_rect(atlas.as_ptr(), level)));
        }

        let atlas_state = snapshot_smoke_state(d);
        prototype_rtx::bridge::vram_guard::clear_transition_cooldown_for_test();
        let mut premultiplied: *mut IDirect3DTexture9 = std::ptr::null_mut();
        for frame in 1..32u32 {
            if !premultiplied.is_null() {
                break;
            }
            premultiplied = prepare_premultiplied_atlas(
                d,
                atlas.as_ptr() as *mut IDirect3DBaseTexture9,
                frame,
                false,
            );
        }
        assert!(!premultiplied.is_null(), "atlas preparation never completed");
        assert_eq!(atlas_state, snapshot_smoke_state(d));
        assert_eq!(tex_get_level_count(premultiplied), levels);
        let mut ap = D3DLOCKED_RECT::default();
        assert!(succeeded(tex_lock_rect(premultiplied, 0, &mut ap, std::ptr::null(), D3DLOCK_READONLY)));
        let stored_texel = decode_paint_texel(std::slice::from_raw_parts(ap.p_bits as *const u8, 16), 1, 2);
        tex_unlock_rect(premultiplied, 0);
        assert_eq!(stored_texel & 0x00ff_ffff, 0x0055_5555);

        dev_set_vertex_shader(d, std::ptr::null_mut());
        dev_set_pixel_shader(d, std::ptr::null_mut());
        dev_set_fvf(d, D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_TEX1);
        dev_set_texture(d, 0, premultiplied as *mut IDirect3DBaseTexture9);
        dev_set_render_state(d, D3DRS_LIGHTING, 0);
        dev_set_render_state(d, D3DRS_ZENABLE, 0);
        dev_set_render_state(d, D3DRS_ALPHATESTENABLE, 0);
        dev_set_render_state(d, D3DRS_ALPHABLENDENABLE, 1);
        dev_set_render_state(d, D3DRS_SRCBLEND, D3DBLEND_ONE);
        dev_set_render_state(d, D3DRS_DESTBLEND, D3DBLEND_INVSRCALPHA);
        dev_set_texture_stage_state(d, 0, D3DTSS_COLOROP, D3DTOP_MODULATE);
        dev_set_texture_stage_state(d, 0, D3DTSS_COLORARG1, D3DTA_TEXTURE);
        dev_set_texture_stage_state(d, 0, D3DTSS_COLORARG2, D3DTA_DIFFUSE);
        dev_set_texture_stage_state(d, 0, D3DTSS_ALPHAOP, D3DTOP_MODULATE);
        dev_set_texture_stage_state(d, 0, D3DTSS_ALPHAARG1, D3DTA_TEXTURE);
        dev_set_texture_stage_state(d, 0, D3DTSS_ALPHAARG2, D3DTA_DIFFUSE);
        dev_set_texture_stage_state(d, 1, D3DTSS_COLOROP, D3DTOP_DISABLE);
        dev_set_texture_stage_state(d, 1, D3DTSS_ALPHAOP, D3DTOP_DISABLE);
        dev_set_sampler_state(d, 0, D3DSAMP_MINFILTER, D3DTEXF_POINT);
        dev_set_sampler_state(d, 0, D3DSAMP_MAGFILTER, D3DTEXF_POINT);
        dev_set_sampler_state(d, 0, D3DSAMP_MIPFILTER, D3DTEXF_NONE);

        #[repr(C)]
        #[derive(Clone, Copy)]
        struct Particle {
            x: f32,
            y: f32,
            z: f32,
            w: f32,
            colour: DWORD,
            u: f32,
            v: f32,
        }
        let triangle = [
            Particle { x: -1.0, y: -1.0, z: 0.5, w: 1.0, colour: 0x00ff_ffff, u: 0.1875, v: 0.0625 },
            Particle { x: 10.0, y: -1.0, z: 0.5, w: 1.0, colour: 0x00ff_ffff, u: 0.1875, v: 0.0625 },
            Particle { x: -1.0, y: 10.0, z: 0.5, w: 1.0, colour: 0x00ff_ffff, u: 0.1875, v: 0.0625 },
        ];
        assert!(succeeded(dev_clear(d, 0, std::ptr::null(), D3DCLEAR_TARGET, 0xff00_0000, 1.0, 0)));
        assert!(succeeded(dev_begin_scene(d)));
        assert!(succeeded(dev_draw_primitive_up(
            d, D3DPT_TRIANGLELIST, 1, triangle.as_ptr().cast(), std::mem::size_of::<Particle>() as u32
        )));
        assert!(succeeded(dev_end_scene(d)));
        let baked_pixel = read_pixel();

        let ref_ps_code = compile_hlsl(
            "sampler2D s:register(s0);float4 main(float2 uv:TEXCOORD0,float4 c:COLOR0):COLOR0{float4 t=tex2D(s,uv);return float4(t.rgb*t.a*c.rgb,t.a*c.a);}",
            "ps_3_0",
        );
        let mut ref_ps: ComRef<IDirect3DPixelShader9> = ComRef::null();
        assert!(succeeded(dev_create_pixel_shader(d, ref_ps_code.as_ptr(), ref_ps.out_ptr())));
        dev_set_texture(d, 0, atlas.as_ptr() as *mut IDirect3DBaseTexture9);
        dev_set_pixel_shader(d, ref_ps.as_ptr());
        assert!(succeeded(dev_clear(d, 0, std::ptr::null(), D3DCLEAR_TARGET, 0xff00_0000, 1.0, 0)));
        assert!(succeeded(dev_begin_scene(d)));
        assert!(succeeded(dev_draw_primitive_up(
            d, D3DPT_TRIANGLELIST, 1, triangle.as_ptr().cast(), std::mem::size_of::<Particle>() as u32
        )));
        assert!(succeeded(dev_end_scene(d)));
        let ref_pixel = read_pixel();
        for shift in [16u32, 8, 0] {
            let r = ((ref_pixel >> shift) & 255) as i32;
            let bk = ((baked_pixel >> shift) & 255) as i32;
            assert!((r - 85).abs() <= 3 && (bk - r).abs() <= 8);
        }

        // Split two-pass ParticleBlendDraw check across alpha = 0, 128, 255
        let blend_bytes = assemble_asm(
            "vs_3_0\ndcl_position v0\ndcl_color v1\ndcl_texcoord v2\ndcl_position o0\ndcl_texcoord o1.xy\ndcl_color o4\nmov o0,v0\nmov o1.xy,v2\nmov o4,v1\n",
        );
        let mut residual_bytes = Vec::new();
        assert!(build_particle_residual_shader(&blend_bytes, &mut residual_bytes));
        let mut blend_vs: ComRef<IDirect3DVertexShader9> = ComRef::null();
        let mut residual_vs: ComRef<IDirect3DVertexShader9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_shader(d, blend_bytes.as_ptr(), blend_vs.out_ptr())));
        assert!(succeeded(dev_create_vertex_shader(d, residual_bytes.as_ptr(), residual_vs.out_ptr())));

        let blend_elements = [
            D3DVERTEXELEMENT9 { stream: 0, offset: 0, type_: D3DDECLTYPE_FLOAT4, method: D3DDECLMETHOD_DEFAULT, usage: D3DDECLUSAGE_POSITION, usage_index: 0 },
            D3DVERTEXELEMENT9 { stream: 0, offset: 16, type_: D3DDECLTYPE_D3DCOLOR, method: D3DDECLMETHOD_DEFAULT, usage: D3DDECLUSAGE_COLOR, usage_index: 0 },
            D3DVERTEXELEMENT9 { stream: 0, offset: 20, type_: D3DDECLTYPE_FLOAT2, method: D3DDECLMETHOD_DEFAULT, usage: D3DDECLUSAGE_TEXCOORD, usage_index: 0 },
            D3DDECL_END,
        ];
        let mut blend_decl: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_declaration(d, blend_elements.as_ptr(), blend_decl.out_ptr())));
        assert!(succeeded(dev_set_vertex_declaration(d, blend_decl.as_ptr())));

        for alpha in [0u32, 128, 255] {
            let mesh = [
                Particle { x: -1.0, y: -1.0, z: 0.5, w: 1.0, colour: (alpha << 24) | 0x00c0_8040, u: 0.1875, v: 0.0625 },
                Particle { x: 3.0, y: -1.0, z: 0.5, w: 1.0, colour: (alpha << 24) | 0x00c0_8040, u: 0.1875, v: 0.0625 },
                Particle { x: -1.0, y: 3.0, z: 0.5, w: 1.0, colour: (alpha << 24) | 0x00c0_8040, u: 0.1875, v: 0.0625 },
            ];
            dev_set_vertex_shader(d, blend_vs.as_ptr());
            dev_set_pixel_shader(d, ref_ps.as_ptr());
            dev_set_texture(d, 0, atlas.as_ptr() as *mut IDirect3DBaseTexture9);
            dev_set_render_state(d, D3DRS_SRCBLEND, D3DBLEND_ONE);
            dev_set_render_state(d, D3DRS_DESTBLEND, D3DBLEND_INVSRCALPHA);
            assert!(succeeded(dev_clear(d, 0, std::ptr::null(), D3DCLEAR_TARGET, 0xff20_2020, 1.0, 0)));
            assert!(succeeded(dev_begin_scene(d)));
            assert!(succeeded(dev_draw_primitive_up(
                d, D3DPT_TRIANGLELIST, 1, mesh.as_ptr().cast(), std::mem::size_of::<Particle>() as u32
            )));
            assert!(succeeded(dev_end_scene(d)));
            let reference = read_pixel();

            dev_set_pixel_shader(d, std::ptr::null_mut());
            dev_set_texture(d, 0, premultiplied as *mut IDirect3DBaseTexture9);
            dev_set_render_state(d, D3DRS_TEXTUREFACTOR, 0x1234_5678);
            let saved = snapshot_smoke_state(d);
            assert!(succeeded(dev_clear(d, 0, std::ptr::null(), D3DCLEAR_TARGET, 0xff20_2020, 1.0, 0)));
            assert!(succeeded(dev_begin_scene(d)));
            {
                let mut split = ParticleBlendDraw::new(d);
                assert!(split.apply(atlas.as_ptr(), premultiplied, residual_vs.as_ptr()));
                assert!(succeeded(dev_draw_primitive_up(
                    d, D3DPT_TRIANGLELIST, 1, mesh.as_ptr().cast(), std::mem::size_of::<Particle>() as u32
                )));
                assert!(split.begin_residual());
                assert!(succeeded(dev_draw_primitive_up(
                    d, D3DPT_TRIANGLELIST, 1, mesh.as_ptr().cast(), std::mem::size_of::<Particle>() as u32
                )));
                assert!(!split.begin_residual());
            }
            assert!(succeeded(dev_end_scene(d)));
            assert_eq!(saved, snapshot_smoke_state(d), "ParticleBlendDraw leaked state");
            let combined = read_pixel();
            for shift in [16u32, 8, 0] {
                let r = ((reference >> shift) & 255) as i32;
                let c = ((combined >> shift) & 255) as i32;
                assert!((r - c).abs() <= 3, "split alpha={alpha}: ref={reference:#010X} combined={combined:#010X}");
            }
            {
                let mut invalid = ParticleBlendDraw::new(d);
                assert!(!invalid.apply(std::ptr::null_mut(), premultiplied, residual_vs.as_ptr()));
            }
            assert_eq!(saved, snapshot_smoke_state(d));
        }

        report_smoke_bridge();
        reset_particle_atlases();
        reset_smoke_bridge();
    }
}

#[test]
fn particle_probe_device() {
    set_log_to_stdout(true);
    ensure_minhook();
    let dir = std::env::temp_dir().join(format!("proto_rtx_probe_test_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let dir_str = dir.to_string_lossy().into_owned();

    let win = HiddenWindow::create("ParticleProbeTestRust", 4, 4);
    unsafe {
        let (_api, device, mut pp) = create_device(win.0, 4, 4, D3DFMT_UNKNOWN, 0, false);
        let d = device.as_ptr();
        assert!(initialize_particle_probe(d));
        begin_particle_probe();

        let write_vb = |b: *mut IDirect3DVertexBuffer9, off: u32, n: u32, flags: u32, val: u8| {
            let mut data: *mut c_void = std::ptr::null_mut();
            assert!(succeeded(vb_lock(b, off, n, &mut data, flags)));
            std::ptr::write_bytes(data as *mut u8, val, n as usize);
            assert!(succeeded(vb_unlock(b)));
        };
        let dump_check = |sample: u32, b: *mut IDirect3DVertexBuffer9, off: usize, count: usize, expected: u8| -> bool {
            let mut log = Vec::<u8>::new();
            dump_particle_buffer(&mut log, &dir_str, sample, b, off, count, std::ptr::null());
            let line = String::from_utf8_lossy(&log);
            if !line.contains("status=saved ") {
                return false;
            }
            let path = dir.join(format!("particle_{sample:04}.vb"));
            let bytes = std::fs::read(&path).expect("saved vb file");
            assert_eq!(bytes.len(), count);
            assert!(bytes.iter().all(|&v| v == expected));
            true
        };

        let mut buffer: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_buffer(
            d, 64, D3DUSAGE_DYNAMIC | D3DUSAGE_WRITEONLY, 0, D3DPOOL_DEFAULT, buffer.out_ptr(), std::ptr::null_mut()
        )));
        assert!(!dump_check(1, buffer.as_ptr(), 0, 64, 0));
        write_vb(buffer.as_ptr(), 0, 64, D3DLOCK_DISCARD, 0x31);
        assert!(dump_check(2, buffer.as_ptr(), 0, 64, 0x31));
        write_vb(buffer.as_ptr(), 32, 32, D3DLOCK_NOOVERWRITE, 0x42);
        assert!(dump_check(3, buffer.as_ptr(), 0, 32, 0x31));
        assert!(dump_check(4, buffer.as_ptr(), 32, 32, 0x42));
        write_vb(buffer.as_ptr(), 0, 16, D3DLOCK_DISCARD, 0x53);
        assert!(dump_check(5, buffer.as_ptr(), 0, 16, 0x53));
        assert!(!dump_check(6, buffer.as_ptr(), 32, 32, 0x42));

        end_particle_probe();
        write_vb(buffer.as_ptr(), 0, 64, D3DLOCK_DISCARD, 0x64);
        assert!(!dump_check(7, buffer.as_ptr(), 0, 64, 0x64));

        begin_particle_probe();
        for i in 0..40u32 {
            let mut transient: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
            assert!(succeeded(dev_create_vertex_buffer(
                d, 64, D3DUSAGE_DYNAMIC | D3DUSAGE_WRITEONLY, 0, D3DPOOL_DEFAULT, transient.out_ptr(), std::ptr::null_mut()
            )));
            write_vb(transient.as_ptr(), 0, 64, D3DLOCK_DISCARD, i as u8);
            assert!(dump_check(100 + i, transient.as_ptr(), 0, 64, i as u8));
        }
        end_particle_probe();
        buffer.reset();
        assert!(succeeded(dev_reset(d, &mut pp)), "Reset failed after end_particle_probe");
        shutdown_particle_probe();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

static PENDING_PRIVATE_QUERY: AtomicPtr<IDirect3DQuery9> = AtomicPtr::new(std::ptr::null_mut());
static BARRIER_CLOSES: AtomicU32 = AtomicU32::new(0);

fn close_private_query() {
    let pending = PENDING_PRIVATE_QUERY.swap(std::ptr::null_mut(), Ordering::AcqRel);
    if pending.is_null() {
        return;
    }
    assert!(succeeded(unsafe { query_issue(pending, D3DISSUE_END) }));
    BARRIER_CLOSES.fetch_add(1, Ordering::Relaxed);
}

#[test]
fn submission_diagnostics_device() {
    set_log_to_stdout(true);
    ensure_minhook();
    BARRIER_CLOSES.store(0, Ordering::Relaxed);
    PENDING_PRIVATE_QUERY.store(std::ptr::null_mut(), Ordering::Release);

    let win = HiddenWindow::create("SubmissionProbeRust", 4, 4);
    unsafe {
        let (_api, device, _pp) = create_device(win.0, 4, 4, D3DFMT_UNKNOWN, 0, true);
        let d = device.as_ptr();
        assert!(initialize_submission_diagnostics(d));

        let check_counts = |game: u32, plugin: u32| {
            let mut buf = Vec::<u8>::new();
            dump_submission_state(&mut buf, d);
            let text = String::from_utf8_lossy(&buf);
            let first = text.lines().next().unwrap_or("");
            let expected = format!(
                " SUBMISSION queriesKnown=1 gameQueries={game} pluginQueries={plugin} overflow=0 unmatchedEnds=0"
            );
            assert_eq!(first, expected);
        };

        check_counts(0, 0);
        assert!(can_start_depth_only_query());
        let mut game: ComRef<IDirect3DQuery9> = ComRef::null();
        let mut plugin: ComRef<IDirect3DQuery9> = ComRef::null();
        let mut event: ComRef<IDirect3DQuery9> = ComRef::null();
        assert!(succeeded(dev_create_query(d, D3DQUERYTYPE_OCCLUSION, game.out_ptr())));
        assert!(succeeded(dev_create_query(d, D3DQUERYTYPE_OCCLUSION, plugin.out_ptr())));
        assert!(succeeded(dev_create_query(d, D3DQUERYTYPE_EVENT, event.out_ptr())));

        assert!(succeeded(dev_begin_scene(d)));
        mark_plugin_raster_query(plugin.as_ptr());
        assert!(succeeded(query_issue(game.as_ptr(), D3DISSUE_BEGIN)));
        check_counts(1, 0);
        assert!(!can_start_depth_only_query());
        assert!(succeeded(query_issue(plugin.as_ptr(), D3DISSUE_BEGIN)));
        check_counts(1, 1);
        assert!(succeeded(query_issue(event.as_ptr(), D3DISSUE_END)));
        check_counts(1, 1);
        assert!(succeeded(query_issue(plugin.as_ptr(), D3DISSUE_END)));
        check_counts(1, 0);
        assert!(!can_start_depth_only_query());
        assert!(succeeded(query_issue(game.as_ptr(), D3DISSUE_END)));
        check_counts(0, 0);

        set_submission_query_barrier(Some(close_private_query));
        assert!(succeeded(query_issue(plugin.as_ptr(), D3DISSUE_BEGIN)));
        PENDING_PRIVATE_QUERY.store(plugin.as_ptr(), Ordering::Release);
        check_counts(0, 1);
        let game_addr = game.as_ptr() as usize;
        let hr_worker = std::thread::spawn(move || {
            query_issue(game_addr as *mut IDirect3DQuery9, D3DISSUE_BEGIN)
        })
        .join()
        .unwrap();
        assert!(succeeded(hr_worker));
        check_counts(1, 0);
        assert!(succeeded(query_issue(game.as_ptr(), D3DISSUE_END)));
        check_counts(0, 0);
        assert_eq!(BARRIER_CLOSES.load(Ordering::Relaxed), 1);
        set_submission_query_barrier(None);
        assert!(succeeded(dev_end_scene(d)));

        shutdown_submission_diagnostics();
        assert!(initialize_submission_diagnostics(d));
        check_counts(0, 0);
        assert!(succeeded(query_issue(game.as_ptr(), D3DISSUE_BEGIN)));
        check_counts(1, 0);
        assert!(!can_start_depth_only_query());
        assert!(succeeded(query_issue(game.as_ptr(), D3DISSUE_END)));
        check_counts(0, 0);
        shutdown_submission_diagnostics();
    }
}

unsafe fn read_rt_pixels_256(d: *mut IDirect3DDevice9) -> Vec<u8> {
    let mut rt: ComRef<IDirect3DSurface9> = ComRef::null();
    let mut copy: ComRef<IDirect3DSurface9> = ComRef::null();
    assert!(succeeded(dev_get_render_target(d, 0, rt.out_ptr())));
    assert!(succeeded(dev_create_offscreen_plain_surface(
        d, 256, 256, D3DFMT_X8R8G8B8, D3DPOOL_SYSTEMMEM, copy.out_ptr(), std::ptr::null_mut()
    )));
    assert!(succeeded(dev_get_render_target_data(d, rt.as_ptr(), copy.as_ptr())));
    let mut lock = D3DLOCKED_RECT::default();
    assert!(succeeded(surf_lock_rect(copy.as_ptr(), &mut lock, std::ptr::null(), D3DLOCK_READONLY)));
    let mut pixels = vec![0u8; 256 * 256 * 4];
    for y in 0..256usize {
        std::ptr::copy_nonoverlapping(
            (lock.p_bits as *const u8).add(y * lock.pitch as usize),
            pixels.as_mut_ptr().add(y * 256 * 4),
            256 * 4,
        );
    }
    surf_unlock_rect(copy.as_ptr());
    pixels
}

#[derive(PartialEq, Eq)]
struct GlowDeviceState {
    render: [DWORD; 8],
    stages: [[DWORD; 8]; 2],
    samplers: [[DWORD; 11]; 2],
    control: [u32; 4],
    vs: usize,
    ps: usize,
    textures: [usize; 8],
}

unsafe fn capture_glow_state(d: *mut IDirect3DDevice9) -> GlowDeviceState {
    let rs = [
        D3DRS_LIGHTING, D3DRS_ALPHATESTENABLE, D3DRS_ALPHABLENDENABLE, D3DRS_SRCBLEND,
        D3DRS_DESTBLEND, D3DRS_BLENDOP, D3DRS_COLORVERTEX, D3DRS_DIFFUSEMATERIALSOURCE,
    ];
    let ts = [
        D3DTSS_COLOROP, D3DTSS_COLORARG1, D3DTSS_COLORARG2, D3DTSS_ALPHAOP, D3DTSS_ALPHAARG1,
        D3DTSS_ALPHAARG2, D3DTSS_TEXCOORDINDEX, D3DTSS_TEXTURETRANSFORMFLAGS,
    ];
    let ss = [
        D3DSAMP_ADDRESSU, D3DSAMP_ADDRESSV, D3DSAMP_ADDRESSW, D3DSAMP_BORDERCOLOR,
        D3DSAMP_MAGFILTER, D3DSAMP_MINFILTER, D3DSAMP_MIPFILTER, D3DSAMP_MIPMAPLODBIAS,
        D3DSAMP_MAXMIPLEVEL, D3DSAMP_MAXANISOTROPY, D3DSAMP_SRGBTEXTURE,
    ];
    let mut render = [0u32; 8];
    let mut stages = [[0u32; 8]; 2];
    let mut samplers = [[0u32; 11]; 2];
    let mut textures = [0usize; 8];
    for i in 0..8 {
        assert!(succeeded(dev_get_render_state(d, rs[i], &mut render[i])));
        let mut t: ComRef<IDirect3DBaseTexture9> = ComRef::null();
        assert!(succeeded(dev_get_texture(d, i as u32, t.out_ptr())));
        textures[i] = t.as_ptr() as usize;
    }
    for s in 0..2 {
        for i in 0..8 {
            assert!(succeeded(dev_get_texture_stage_state(d, s as u32, ts[i], &mut stages[s][i])));
        }
        for i in 0..11 {
            assert!(succeeded(dev_get_sampler_state(d, s as u32, ss[i], &mut samplers[s][i])));
        }
    }
    let mut vs: ComRef<IDirect3DVertexShader9> = ComRef::null();
    let mut ps: ComRef<IDirect3DPixelShader9> = ComRef::null();
    assert!(succeeded(dev_get_vertex_shader(d, vs.out_ptr())));
    assert!(succeeded(dev_get_pixel_shader(d, ps.out_ptr())));
    let mut c = [0.0f32; 4];
    assert!(succeeded(dev_get_vertex_shader_constant_f(d, 250, c.as_mut_ptr(), 1)));
    GlowDeviceState {
        render,
        stages,
        samplers,
        control: [c[0].to_bits(), c[1].to_bits(), c[2].to_bits(), c[3].to_bits()],
        vs: vs.as_ptr() as usize,
        ps: ps.as_ptr() as usize,
        textures,
    }
}

#[test]
fn window_glow_device() {
    set_log_to_stdout(true);
    let win = HiddenWindow::create("WindowGlowTestRust", 256, 256);
    unsafe {
        let (_api, device, _pp) = create_device(win.0, 256, 256, D3DFMT_X8R8G8B8, D3DFMT_D24S8, false);
        let d = device.as_ptr();

        // Synthetic reference shaders matching the game's window glow shader pair (c0..c3 WVP, c8*c9*c11 intensity, s1 alpha mask)
        let vs_code = assemble_asm(
            "vs_3_0\ndcl_position v0\ndcl_color v1\ndcl_texcoord v2\ndcl_position o0\ndcl_color o1\ndcl_texcoord o2.xy\nmul r0, c1, v0.y\nmad r0, c0, v0.x, r0\nmad r0, c2, v0.z, r0\nadd o0, r0, c3\nmov o1, v1\nmov o2.xy, v2\n",
        );
        let ps_code = compile_hlsl(
            "sampler2D mask:register(s1);float4 c8:register(c8);float4 c9:register(c9);float4 c11:register(c11);float4 main(float4 col:COLOR0,float2 uv:TEXCOORD0):COLOR0{float m=tex2D(mask,uv).a;float k=saturate(c8.x*c9.x*c11.x);return float4(col.rgb*k*m,m);}",
            "ps_3_0",
        );
        let mut vs: ComRef<IDirect3DVertexShader9> = ComRef::null();
        let mut ps: ComRef<IDirect3DPixelShader9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_shader(d, vs_code.as_ptr(), vs.out_ptr())));
        assert!(succeeded(dev_create_pixel_shader(d, ps_code.as_ptr(), ps.out_ptr())));

        let elements = [
            D3DVERTEXELEMENT9 { stream: 0, offset: 0, type_: D3DDECLTYPE_FLOAT4, method: 0, usage: D3DDECLUSAGE_POSITION, usage_index: 0 },
            D3DVERTEXELEMENT9 { stream: 0, offset: 16, type_: D3DDECLTYPE_UBYTE4N, method: 0, usage: D3DDECLUSAGE_COLOR, usage_index: 0 },
            D3DVERTEXELEMENT9 { stream: 0, offset: 20, type_: D3DDECLTYPE_FLOAT2, method: 0, usage: D3DDECLUSAGE_TEXCOORD, usage_index: 0 },
            D3DDECL_END,
        ];
        let mut decl: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_declaration(d, elements.as_ptr(), decl.out_ptr())));

        #[repr(C)]
        #[derive(Clone, Copy)]
        struct Vertex {
            pos: [f32; 4],
            color: [u8; 4],
            uv: [f32; 2],
        }
        let vertices = [
            Vertex { pos: [-1.0, -1.0, 0.0, 1.0], color: [204, 153, 77, 0], uv: [0.0, 1.0] },
            Vertex { pos: [-1.0, 1.0, 0.0, 1.0], color: [204, 153, 77, 0], uv: [0.0, 0.0] },
            Vertex { pos: [1.0, 1.0, 0.0, 1.0], color: [204, 153, 77, 0], uv: [1.0, 0.0] },
            Vertex { pos: [1.0, -1.0, 0.0, 1.0], color: [204, 153, 77, 0], uv: [1.0, 1.0] },
        ];
        let indices: [u16; 6] = [0, 1, 2, 0, 2, 3];
        let mut vb: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        let mut ib: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
        let mut ptr: *mut c_void = std::ptr::null_mut();
        assert!(succeeded(dev_create_vertex_buffer(
            d, std::mem::size_of_val(&vertices) as u32, D3DUSAGE_WRITEONLY, 0, D3DPOOL_MANAGED, vb.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(vb_lock(vb.as_ptr(), 0, 0, &mut ptr, 0)));
        std::ptr::copy_nonoverlapping(vertices.as_ptr() as *const u8, ptr as *mut u8, std::mem::size_of_val(&vertices));
        vb_unlock(vb.as_ptr());
        assert!(succeeded(dev_create_index_buffer(
            d, std::mem::size_of_val(&indices) as u32, D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_MANAGED, ib.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(ib_lock(ib.as_ptr(), 0, 0, &mut ptr, 0)));
        std::ptr::copy_nonoverlapping(indices.as_ptr() as *const u8, ptr as *mut u8, std::mem::size_of_val(&indices));
        ib_unlock(ib.as_ptr());

        let mut depth: ComRef<IDirect3DTexture9> = ComRef::null();
        let mut mask: ComRef<IDirect3DTexture9> = ComRef::null();
        assert!(succeeded(dev_create_texture(d, 8, 8, 1, 0, D3DFMT_R32F, D3DPOOL_MANAGED, depth.out_ptr(), std::ptr::null_mut())));
        assert!(succeeded(dev_create_texture(d, 8, 8, 1, 0, D3DFMT_A8R8G8B8, D3DPOOL_MANAGED, mask.out_ptr(), std::ptr::null_mut())));
        let mut lock = D3DLOCKED_RECT::default();
        assert!(succeeded(tex_lock_rect(mask.as_ptr(), 0, &mut lock, std::ptr::null(), 0)));
        for y in 0..8usize {
            let row = (lock.p_bits as *mut u8).add(y * lock.pitch as usize) as *mut DWORD;
            for x in 0..8usize {
                let a = if x < 2 { 0 } else if x < 4 { 64 } else if x < 6 { 128 } else { 255 };
                *row.add(x) = (a << 24) | 0x0000_20ff;
            }
        }
        tex_unlock_rect(mask.as_ptr(), 0);

        let world = matrix::identity();
        let view = matrix::look_at_lh([0.0, 0.0, -5.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let proj = matrix::perspective_fov_lh(1.0, 1.0, 0.3, 1000.0);
        let wvp = matrix::mul(&matrix::mul(&world, &view), &proj);
        dev_set_transform(d, D3DTS_WORLD, &world);
        dev_set_transform(d, D3DTS_VIEW, &view);
        dev_set_transform(d, D3DTS_PROJECTION, &proj);
        dev_set_vertex_shader_constant_f(d, 0, wvp.m[0].as_ptr(), 4);
        let sentinel = [3.0f32, 4.0, 5.0, 6.0];
        dev_set_vertex_shader_constant_f(d, 250, sentinel.as_ptr(), 1);
        let mut constants = [[0.0f32; 4]; 12];
        constants[8][0] = 1.0;
        constants[9][0] = 0.5;
        constants[10][0] = 1.0;
        constants[11][0] = 1.0;
        dev_set_pixel_shader_constant_f(d, 0, constants[0].as_ptr(), 12);

        let setup = |intensity: f32| {
            let en = [intensity, 0.0, 0.0, 0.0];
            dev_set_pixel_shader_constant_f(d, 8, en.as_ptr(), 1);
            dev_set_texture(d, 0, depth.as_ptr() as *mut IDirect3DBaseTexture9);
            dev_set_texture(d, 1, mask.as_ptr() as *mut IDirect3DBaseTexture9);
            dev_set_vertex_shader(d, vs.as_ptr());
            dev_set_pixel_shader(d, ps.as_ptr());
            for s in [0u32, 1] {
                dev_set_sampler_state(d, s, D3DSAMP_MINFILTER, D3DTEXF_POINT);
                dev_set_sampler_state(d, s, D3DSAMP_MAGFILTER, D3DTEXF_POINT);
                dev_set_sampler_state(d, s, D3DSAMP_MIPFILTER, D3DTEXF_NONE);
                dev_set_sampler_state(d, s, D3DSAMP_ADDRESSU, D3DTADDRESS_CLAMP);
                dev_set_sampler_state(d, s, D3DSAMP_ADDRESSV, D3DTADDRESS_CLAMP);
            }
            dev_set_render_state(d, D3DRS_LIGHTING, 0);
            dev_set_render_state(d, D3DRS_ZENABLE, 1);
            dev_set_render_state(d, D3DRS_ZFUNC, D3DCMP_LESSEQUAL);
            dev_set_render_state(d, D3DRS_ZWRITEENABLE, 0);
            dev_set_render_state(d, D3DRS_ALPHATESTENABLE, 0);
            dev_set_render_state(d, D3DRS_ALPHABLENDENABLE, 1);
            dev_set_render_state(d, D3DRS_SRCBLEND, D3DBLEND_ONE);
            dev_set_render_state(d, D3DRS_DESTBLEND, D3DBLEND_ONE);
            dev_set_render_state(d, D3DRS_BLENDOP, D3DBLENDOP_ADD);
            dev_set_render_state(d, D3DRS_CULLMODE, D3DCULL_NONE);
            dev_set_stream_source(d, 0, vb.as_ptr(), 0, std::mem::size_of::<Vertex>() as u32);
            dev_set_indices(d, ib.as_ptr());
            dev_set_vertex_declaration(d, decl.as_ptr());
        };

        for state in 0..3u32 {
            let intensity = state as f32 * 0.5;
            setup(intensity);
            assert!(succeeded(dev_clear(d, 0, std::ptr::null(), D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, 0xff10_2030, 1.0, 0)));
            assert!(succeeded(dev_begin_scene(d)));
            assert!(succeeded(dev_draw_indexed_primitive(d, D3DPT_TRIANGLELIST, 0, 0, 4, 0, 2)));
            assert!(succeeded(dev_end_scene(d)));
            let original = read_rt_pixels_256(d);

            setup(intensity);
            assert!(succeeded(dev_clear(d, 0, std::ptr::null(), D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, 0xff10_2030, 1.0, 0)));
            assert!(succeeded(dev_begin_scene(d)));
            let before = capture_glow_state(d);
            {
                let mut glow = WindowGlowDraw::new(d);
                assert!(glow.apply(), "WindowGlowDraw::apply failed");
                assert!(succeeded(dev_draw_indexed_primitive(d, D3DPT_TRIANGLELIST, 0, 0, 4, 0, 2)));
            }
            let after = capture_glow_state(d);
            assert!(before == after, "WindowGlowDraw leaked state");
            assert!(succeeded(dev_end_scene(d)));
            let converted = read_rt_pixels_256(d);

            let mut max_err = 0u32;
            let mut lit = 0u32;
            for i in 0..original.len() {
                if i % 4 != 3 {
                    let diff = (original[i] as i32 - converted[i] as i32).unsigned_abs();
                    max_err = max_err.max(diff);
                    if converted[i] > 60 {
                        lit += 1;
                    }
                }
            }
            assert!(max_err <= 2, "window glow pixel mismatch max_err={max_err}");
            assert_eq!(lit > 0, state != 0);
        }
        report_window_glow();
        reset_window_glow();
    }
}

#[test]
fn facade_glow_device() {
    set_log_to_stdout(true);
    for lod in [false, true] {
        reset_facade_glow();
        prototype_rtx::bridge::vram_guard::clear_transition_cooldown_for_test();
        let win = HiddenWindow::create(if lod { "FacadeLodTestRust" } else { "FacadeTestRust" }, 256, 256);
        unsafe {
            let (_api, device, _pp) = create_device(win.0, 256, 256, D3DFMT_X8R8G8B8, D3DFMT_D24S8, false);
            let d = device.as_ptr();

            let vs_src = if lod {
                "vs_3_0\ndef c249,1,1,1,1\ndcl_position v0\ndcl_texcoord v1\ndcl_position o0\ndcl_texcoord o1.xy\ndcl_color o2\nmul r0,c1,v0.y\nmad r0,c0,v0.x,r0\nmad r0,c2,v0.z,r0\nadd o0,r0,c3\nmov o1.xy,v1\nmov o2,c249\n"
            } else {
                "vs_3_0\ndef c249,1,1,1,1\ndcl_position v0\ndcl_texcoord v1\ndcl_position o0\ndcl_texcoord o1.xy\ndcl_color o2\nmul r0,c5,v0.y\nmad r0,c4,v0.x,r0\nmad r0,c6,v0.z,r0\nadd o0,r0,c7\nmov o1.xy,v1\nmov o2,c249\n"
            };
            let vs_code = assemble_asm(vs_src);
            let mut base_vs: ComRef<IDirect3DVertexShader9> = ComRef::null();
            assert!(succeeded(dev_create_vertex_shader(d, vs_code.as_ptr(), base_vs.out_ptr())));

            let indices: [u16; 6] = [0, 1, 2, 0, 2, 3];
            let mut ib: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
            let mut ptr: *mut c_void = std::ptr::null_mut();
            assert!(succeeded(dev_create_index_buffer(
                d, std::mem::size_of_val(&indices) as u32, D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_MANAGED, ib.out_ptr(), std::ptr::null_mut()
            )));
            assert!(succeeded(ib_lock(ib.as_ptr(), 0, 0, &mut ptr, 0)));
            std::ptr::copy_nonoverlapping(indices.as_ptr() as *const u8, ptr as *mut u8, std::mem::size_of_val(&indices));
            ib_unlock(ib.as_ptr());
            dev_set_indices(d, ib.as_ptr());

            let mut decl: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
            let mut vb: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
            if lod {
                let elements = [
                    D3DVERTEXELEMENT9 { stream: 0, offset: 0, type_: D3DDECLTYPE_FLOAT4, method: 0, usage: D3DDECLUSAGE_POSITION, usage_index: 0 },
                    D3DVERTEXELEMENT9 { stream: 0, offset: 16, type_: D3DDECLTYPE_FLOAT2, method: 0, usage: D3DDECLUSAGE_TEXCOORD, usage_index: 0 },
                    D3DVERTEXELEMENT9 { stream: 0, offset: 24, type_: D3DDECLTYPE_FLOAT3, method: 0, usage: D3DDECLUSAGE_NORMAL, usage_index: 0 },
                    D3DDECL_END,
                ];
                assert!(succeeded(dev_create_vertex_declaration(d, elements.as_ptr(), decl.out_ptr())));
                #[repr(C)]
                #[derive(Clone, Copy)]
                struct LodVertex { p: [f32; 4], uv: [f32; 2], n: [f32; 3] }
                let pts = [
                    LodVertex { p: [-1.0, -1.0, 0.0, 1.0], uv: [0.0, 1.0], n: [0.0, 0.0, -1.0] },
                    LodVertex { p: [-1.0, 1.0, 0.0, 1.0], uv: [0.0, 0.0], n: [0.0, 0.0, -1.0] },
                    LodVertex { p: [1.0, 1.0, 0.0, 1.0], uv: [1.0, 0.0], n: [0.0, 0.0, -1.0] },
                    LodVertex { p: [1.0, -1.0, 0.0, 1.0], uv: [1.0, 1.0], n: [0.0, 0.0, -1.0] },
                ];
                assert!(succeeded(dev_create_vertex_buffer(
                    d, std::mem::size_of_val(&pts) as u32, D3DUSAGE_WRITEONLY, 0, D3DPOOL_MANAGED, vb.out_ptr(), std::ptr::null_mut()
                )));
                assert!(succeeded(vb_lock(vb.as_ptr(), 0, 0, &mut ptr, 0)));
                std::ptr::copy_nonoverlapping(pts.as_ptr() as *const u8, ptr as *mut u8, std::mem::size_of_val(&pts));
                vb_unlock(vb.as_ptr());
                dev_set_stream_source(d, 0, vb.as_ptr(), 0, std::mem::size_of::<LodVertex>() as u32);
            } else {
                let elements = [
                    D3DVERTEXELEMENT9 { stream: 0, offset: 0, type_: D3DDECLTYPE_FLOAT4, method: 0, usage: D3DDECLUSAGE_POSITION, usage_index: 0 },
                    D3DVERTEXELEMENT9 { stream: 0, offset: 16, type_: D3DDECLTYPE_UBYTE4N, method: 0, usage: D3DDECLUSAGE_COLOR, usage_index: 0 },
                    D3DVERTEXELEMENT9 { stream: 0, offset: 20, type_: D3DDECLTYPE_UBYTE4N, method: 0, usage: D3DDECLUSAGE_COLOR, usage_index: 1 },
                    D3DVERTEXELEMENT9 { stream: 0, offset: 24, type_: D3DDECLTYPE_FLOAT2, method: 0, usage: D3DDECLUSAGE_TEXCOORD, usage_index: 0 },
                    D3DVERTEXELEMENT9 { stream: 0, offset: 32, type_: D3DDECLTYPE_FLOAT2, method: 0, usage: D3DDECLUSAGE_TEXCOORD, usage_index: 1 },
                    D3DVERTEXELEMENT9 { stream: 0, offset: 40, type_: D3DDECLTYPE_FLOAT3, method: 0, usage: D3DDECLUSAGE_NORMAL, usage_index: 0 },
                    D3DVERTEXELEMENT9 { stream: 0, offset: 52, type_: D3DDECLTYPE_FLOAT4, method: 0, usage: D3DDECLUSAGE_TEXCOORD, usage_index: 7 },
                    D3DDECL_END,
                ];
                assert!(succeeded(dev_create_vertex_declaration(d, elements.as_ptr(), decl.out_ptr())));
                #[repr(C)]
                #[derive(Clone, Copy)]
                struct Vertex { p: [f32; 4], c0: DWORD, c1: DWORD, uv0: [f32; 2], uv1: [f32; 2], n: [f32; 3], t: [f32; 4] }
                const _: () = assert!(std::mem::size_of::<Vertex>() == 68);
                let pts = [
                    Vertex { p: [-1.0, -1.0, 0.0, 1.0], c0: u32::MAX, c1: 0, uv0: [0.0, 1.0], uv1: [0.0; 2], n: [0.0, 0.0, -1.0], t: [0.0; 4] },
                    Vertex { p: [-1.0, 1.0, 0.0, 1.0], c0: u32::MAX, c1: 0, uv0: [0.0, 0.0], uv1: [0.0; 2], n: [0.0, 0.0, -1.0], t: [0.0; 4] },
                    Vertex { p: [1.0, 1.0, 0.0, 1.0], c0: u32::MAX, c1: 0, uv0: [1.0, 0.0], uv1: [0.0; 2], n: [0.0, 0.0, -1.0], t: [0.0; 4] },
                    Vertex { p: [1.0, -1.0, 0.0, 1.0], c0: u32::MAX, c1: 0, uv0: [1.0, 1.0], uv1: [0.0; 2], n: [0.0, 0.0, -1.0], t: [0.0; 4] },
                ];
                assert!(succeeded(dev_create_vertex_buffer(
                    d, std::mem::size_of_val(&pts) as u32, D3DUSAGE_WRITEONLY, 0, D3DPOOL_MANAGED, vb.out_ptr(), std::ptr::null_mut()
                )));
                assert!(succeeded(vb_lock(vb.as_ptr(), 0, 0, &mut ptr, 0)));
                std::ptr::copy_nonoverlapping(pts.as_ptr() as *const u8, ptr as *mut u8, std::mem::size_of_val(&pts));
                vb_unlock(vb.as_ptr());
                dev_set_stream_source(d, 0, vb.as_ptr(), 0, std::mem::size_of::<Vertex>() as u32);
            }
            dev_set_vertex_declaration(d, decl.as_ptr());

            let is_pane = |x: u32, y: u32| x > 8 && x < 55 && x != 31 && x != 32 && y > 8 && y < 55;
            let mut normal: ComRef<IDirect3DTexture9> = ComRef::null();
            let mut noise: ComRef<IDirect3DTexture9> = ComRef::null();
            let mut base: ComRef<IDirect3DTexture9> = ComRef::null();
            let mut lod_color: ComRef<IDirect3DTexture9> = ComRef::null();
            let mut lod_noise: ComRef<IDirect3DTexture9> = ComRef::null();
            let mut light_map: ComRef<IDirect3DTexture9> = ComRef::null();
            assert!(succeeded(dev_create_texture(d, 64, 64, 1, 0, D3DFMT_DXT5, D3DPOOL_MANAGED, normal.out_ptr(), std::ptr::null_mut())));
            assert!(succeeded(dev_create_texture(d, 128, 128, 1, 0, D3DFMT_A8, D3DPOOL_MANAGED, noise.out_ptr(), std::ptr::null_mut())));
            assert!(succeeded(dev_create_texture(d, 64, 64, 1, 0, D3DFMT_A8R8G8B8, D3DPOOL_MANAGED, base.out_ptr(), std::ptr::null_mut())));
            let mut lock = D3DLOCKED_RECT::default();
            assert!(succeeded(tex_lock_rect(noise.as_ptr(), 0, &mut lock, std::ptr::null(), 0)));
            for y in 0..128usize {
                std::ptr::write_bytes((lock.p_bits as *mut u8).add(y * lock.pitch as usize), 64, 128);
            }
            tex_unlock_rect(noise.as_ptr(), 0);
            assert!(succeeded(tex_lock_rect(base.as_ptr(), 0, &mut lock, std::ptr::null(), 0)));
            for y in 0..64u32 {
                let row = (lock.p_bits as *mut u8).add(y as usize * lock.pitch as usize) as *mut DWORD;
                for x in 0..64u32 {
                    *row.add(x as usize) = if is_pane(x, y) { 0xff18_2028 } else { 0xff30_3c28 };
                }
            }
            tex_unlock_rect(base.as_ptr(), 0);
            assert!(succeeded(tex_lock_rect(normal.as_ptr(), 0, &mut lock, std::ptr::null(), 0)));
            for by in 0..16u32 {
                for bx in 0..16u32 {
                    let blk = (lock.p_bits as *mut u8).add(by as usize * lock.pitch as usize + 16 * bx as usize);
                    std::ptr::write_bytes(blk, 0, 16);
                    *blk.add(0) = 255;
                    *blk.add(1) = 255;
                    *blk.add(8) = 255;
                    *blk.add(9) = 255;
                    *blk.add(10) = 0xe0;
                    *blk.add(11) = 0xff;
                    for y in 0..4u32 {
                        for x in 0..4u32 {
                            if is_pane(4 * bx + x, 4 * by + y) {
                                *blk.add(12 + y as usize) |= 1u8 << (2 * x);
                            }
                        }
                    }
                }
            }
            tex_unlock_rect(normal.as_ptr(), 0);

            if lod {
                assert!(succeeded(dev_create_texture(d, 64, 64, 1, 0, D3DFMT_A8R8G8B8, D3DPOOL_MANAGED, lod_color.out_ptr(), std::ptr::null_mut())));
                assert!(succeeded(tex_lock_rect(lod_color.as_ptr(), 0, &mut lock, std::ptr::null(), 0)));
                for y in 0..64u32 {
                    let row = (lock.p_bits as *mut u8).add(y as usize * lock.pitch as usize) as *mut DWORD;
                    for x in 0..64u32 {
                        *row.add(x as usize) = (if is_pane(x, y) { 0 } else { 0xff00_0000 }) | 0x182028;
                    }
                }
                tex_unlock_rect(lod_color.as_ptr(), 0);
                assert!(succeeded(dev_create_texture(d, 128, 128, 1, 0, D3DFMT_A8R8G8B8, D3DPOOL_MANAGED, lod_noise.out_ptr(), std::ptr::null_mut())));
                assert!(succeeded(tex_lock_rect(lod_noise.as_ptr(), 0, &mut lock, std::ptr::null(), 0)));
                for y in 0..128usize {
                    let row = (lock.p_bits as *mut u8).add(y * lock.pitch as usize) as *mut DWORD;
                    for x in 0..128usize {
                        *row.add(x) = 0xff40_4000;
                    }
                }
                tex_unlock_rect(lod_noise.as_ptr(), 0);
                assert!(succeeded(dev_create_texture(d, 32, 32, 1, 0, D3DFMT_A8R8G8B8, D3DPOOL_MANAGED, light_map.out_ptr(), std::ptr::null_mut())));
                assert!(succeeded(tex_lock_rect(light_map.as_ptr(), 0, &mut lock, std::ptr::null(), 0)));
                for y in 0..32usize {
                    let row = (lock.p_bits as *mut u8).add(y * lock.pitch as usize) as *mut DWORD;
                    for x in 0..32usize {
                        *row.add(x) = 0xffff_cc80;
                    }
                }
                tex_unlock_rect(light_map.as_ptr(), 0);
            }

            let world = matrix::identity();
            let view = matrix::look_at_lh([0.0, 0.0, -5.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
            let proj = matrix::perspective_fov_lh(1.0, 1.0, 0.3, 1000.0);
            let wvp = matrix::mul(&view, &proj);
            dev_set_transform(d, D3DTS_WORLD, &world);
            dev_set_transform(d, D3DTS_VIEW, &view);
            dev_set_transform(d, D3DTS_PROJECTION, &proj);
            for i in 13..19u32 {
                let decay = [-999999.0f32, -999999.0, 1.0, 0.0];
                dev_set_vertex_shader_constant_f(d, i, decay.as_ptr(), 1);
            }
            let tint = [1.0f32, 0.8, 0.5, 1.0];
            let offset = [0.4f32, 0.0, 0.0, 0.0];
            let sentinel = [3.0f32, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
            dev_set_pixel_shader_constant_f(d, 34, tint.as_ptr(), 1);
            dev_set_pixel_shader_constant_f(d, 35, tint.as_ptr(), 1);
            dev_set_pixel_shader_constant_f(d, 32, offset.as_ptr(), 1);
            dev_set_vertex_shader_constant_f(d, 250, sentinel.as_ptr(), 2);

            let mut frame = 0u32;
            let mut draw_frame = |overlay: bool, light: f32| {
                let control = [light, 0.0, 0.0, 0.0];
                let intensity = [1.0f32, 0.0, 0.0, 0.0];
                dev_set_pixel_shader_constant_f(d, 16, control.as_ptr(), 1);
                dev_set_pixel_shader_constant_f(d, 17, intensity.as_ptr(), 1);
                if lod {
                    let rand_val = [75.0f32, 0.0, 0.0, 0.0];
                    let fade = [1.0f32, 0.0, 0.0, 0.0];
                    dev_set_pixel_shader_constant_f(d, 13, fade.as_ptr(), 1);
                    dev_set_pixel_shader_constant_f(d, 14, control.as_ptr(), 1);
                    dev_set_pixel_shader_constant_f(d, 15, intensity.as_ptr(), 1);
                    dev_set_pixel_shader_constant_f(d, 17, rand_val.as_ptr(), 1);
                }
                dev_set_vertex_shader_constant_f(d, if lod { 4 } else { 0 }, world.m[0].as_ptr(), 4);
                dev_set_vertex_shader_constant_f(d, if lod { 0 } else { 4 }, wvp.m[0].as_ptr(), 4);
                dev_set_vertex_shader(d, base_vs.as_ptr());
                dev_set_pixel_shader(d, std::ptr::null_mut());
                dev_set_texture(d, 0, base.as_ptr() as *mut IDirect3DBaseTexture9);
                dev_set_texture(d, 1, if lod { lod_noise.as_ptr() } else { noise.as_ptr() } as *mut IDirect3DBaseTexture9);
                dev_set_texture(d, 7, normal.as_ptr() as *mut IDirect3DBaseTexture9);
                if lod {
                    dev_set_texture(d, 3, lod_color.as_ptr() as *mut IDirect3DBaseTexture9);
                    dev_set_texture(d, 4, light_map.as_ptr() as *mut IDirect3DBaseTexture9);
                }
                dev_set_render_state(d, D3DRS_LIGHTING, 0);
                dev_set_render_state(d, D3DRS_CULLMODE, D3DCULL_NONE);
                dev_set_render_state(d, D3DRS_ZENABLE, 1);
                dev_set_render_state(d, D3DRS_ZWRITEENABLE, 1);
                dev_set_render_state(d, D3DRS_ZFUNC, D3DCMP_LESSEQUAL);
                dev_set_render_state(d, D3DRS_ALPHABLENDENABLE, 0);
                dev_set_render_state(d, D3DRS_ALPHATESTENABLE, 0);
                dev_set_render_state(d, D3DRS_SCISSORTESTENABLE, 0);
                dev_set_render_state(d, D3DRS_DEPTHBIAS, 0);
                dev_set_texture_stage_state(d, 0, D3DTSS_COLOROP, D3DTOP_SELECTARG1);
                dev_set_texture_stage_state(d, 0, D3DTSS_COLORARG1, D3DTA_TEXTURE);
                dev_set_texture_stage_state(d, 0, D3DTSS_ALPHAOP, D3DTOP_SELECTARG1);
                dev_set_texture_stage_state(d, 0, D3DTSS_ALPHAARG1, D3DTA_TEXTURE);
                dev_set_texture_stage_state(d, 0, D3DTSS_TEXCOORDINDEX, 0);
                dev_set_texture_stage_state(d, 0, D3DTSS_TEXTURETRANSFORMFLAGS, D3DTTFF_DISABLE);
                dev_set_texture_stage_state(d, 1, D3DTSS_COLOROP, D3DTOP_DISABLE);
                dev_set_texture_stage_state(d, 1, D3DTSS_ALPHAOP, D3DTOP_DISABLE);

                assert!(succeeded(dev_clear(d, 0, std::ptr::null(), D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, 0xff10_2030, 1.0, 0)));
                assert!(succeeded(dev_begin_scene(d)));
                assert!(succeeded(dev_draw_indexed_primitive(d, D3DPT_TRIANGLELIST, 0, 0, 4, 0, 2)));
                if overlay {
                    let before = capture_glow_state(d);
                    let mut before_rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                    dev_get_scissor_rect(d, &mut before_rect);
                    let mut before_mat = D3DMATRIX::default();
                    dev_get_transform(d, D3DTS_TEXTURE0, &mut before_mat);
                    let mut before_mtl = D3DMATERIAL9::default();
                    dev_get_material(d, &mut before_mtl);
                    let mut before_decl: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
                    dev_get_vertex_declaration(d, before_decl.out_ptr());
                    {
                        let mut glow = FacadeGlowDraw::new(d);
                        let (ps_h, vs_h) = if lod {
                            (0x60F8_D280_1374_E3BB, 0x04BF_8D05_C322_A0D6)
                        } else {
                            (0x6E33_9077_94B4_44CB, 0x1CE4_9004_AAD8_1EB8)
                        };
                        assert!(glow.prepare(ps_h, vs_h, frame, None, true));
                        assert!(glow.begin());
                        assert!(succeeded(dev_draw_indexed_primitive(d, D3DPT_TRIANGLELIST, 0, 0, 4, 0, 2)));
                    }
                    let after = capture_glow_state(d);
                    assert!(before == after, "FacadeGlowDraw leaked base state");
                    let (mut z, mut sc, mut bias) = (0u32, 0u32, 0u32);
                    dev_get_render_state(d, D3DRS_ZWRITEENABLE, &mut z);
                    dev_get_render_state(d, D3DRS_SCISSORTESTENABLE, &mut sc);
                    dev_get_render_state(d, D3DRS_DEPTHBIAS, &mut bias);
                    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                    dev_get_scissor_rect(d, &mut rect);
                    let mut c = [0.0f32; 8];
                    dev_get_vertex_shader_constant_f(d, 250, c.as_mut_ptr(), 2);
                    let mut mat = D3DMATRIX::default();
                    dev_get_transform(d, D3DTS_TEXTURE0, &mut mat);
                    let mut mtl = D3DMATERIAL9::default();
                    dev_get_material(d, &mut mtl);
                    let mut after_decl: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
                    dev_get_vertex_declaration(d, after_decl.out_ptr());
                    assert!(z != 0 && sc == 0 && bias == 0);
                    assert_eq!((rect.left, rect.top, rect.right, rect.bottom), (before_rect.left, before_rect.top, before_rect.right, before_rect.bottom));
                    assert_eq!(c, sentinel);
                    assert!(matrix::bytes_eq(&mat, &before_mat));
                    assert_eq!(mtl, before_mtl);
                    assert_eq!(before_decl.as_ptr(), after_decl.as_ptr());
                }
                assert!(succeeded(dev_end_scene(d)));
                frame += 1;
            };

            draw_frame(false, 1.0);
            let base_image = read_rt_pixels_256(d);
            draw_frame(true, 1.0);
            let overlay_image = read_rt_pixels_256(d);
            assert_eq!(base_image, overlay_image, "capture-only pass must not change native raster");

            if lod {
                let probe_fade = |fade: f32| -> bool {
                    let c = [fade, 0.0, 0.0, 0.0];
                    dev_set_pixel_shader_constant_f(d, 13, c.as_ptr(), 1);
                    let mut glow = FacadeGlowDraw::new(d);
                    glow.prepare(0x60F8_D280_1374_E3BB, 0x04BF_8D05_C322_A0D6, frame, None, true)
                };
                assert!(!probe_fade(0.0) && probe_fade(0.01) && probe_fade(1.0));
                let threshold = [0.18f32, 0.0, 0.0, 0.0];
                dev_set_pixel_shader_constant_f(d, 14, threshold.as_ptr(), 1);
                assert!(!probe_fade(1.0));
            } else {
                let probe = |light: f32, off_val: f32, f: u32, skip_empty: bool| -> ComRef<IDirect3DBaseTexture9> {
                    let lc = [light, 0.0, 0.0, 0.0];
                    let oc = [off_val, 0.0, 0.0, 0.0];
                    dev_set_pixel_shader_constant_f(d, 16, lc.as_ptr(), 1);
                    dev_set_pixel_shader_constant_f(d, 32, oc.as_ptr(), 1);
                    let mut glow = FacadeGlowDraw::new(d);
                    if !glow.prepare(0x6E33_9077_94B4_44CB, 0x1CE4_9004_AAD8_1EB8, f, None, skip_empty) {
                        return ComRef::null();
                    }
                    assert!(glow.begin());
                    let mut mask: ComRef<IDirect3DBaseTexture9> = ComRef::null();
                    dev_get_texture(d, 0, mask.out_ptr());
                    mask
                };
                let lit = probe(1.0, 0.4, 2, false);
                let dark = probe(1.0, 0.0, 3, false);
                assert!(!lit.is_null() && !dark.is_null() && lit.as_ptr() != dark.as_ptr());
                // Unified heavy-texture throttle caps cold facade mask builds at 1/frame globally
                // (1 already built above on frame 3 for `dark`).
                assert!(
                    probe(1.0, 0.05, 3, false).is_null(),
                    "2nd cold variant in same frame must hit global 1/frame heavy texture budget cap"
                );
                let v1 = probe(1.0, 0.05, 4, false);
                assert!(!v1.is_null(), "Next frame must allow 1 new cold facade build");
                let off_mask = probe(0.0, 0.4, 5, false);
                assert!(!off_mask.is_null() && off_mask.as_ptr() != lit.as_ptr());

                let mask_sum = |t: *mut IDirect3DBaseTexture9| -> u64 {
                    let tex = t as *mut IDirect3DTexture9;
                    let mut desc = D3DSURFACE_DESC::default();
                    tex_get_level_desc(tex, 0, &mut desc);
                    let mut l = D3DLOCKED_RECT::default();
                    assert!(succeeded(tex_lock_rect(tex, 0, &mut l, std::ptr::null(), D3DLOCK_READONLY)));
                    let mut sum = 0u64;
                    for y in 0..desc.height {
                        let row = (l.p_bits as *const u8).add(y as usize * l.pitch as usize) as *const DWORD;
                        for x in 0..desc.width {
                            sum += (*row.add(x as usize) >> 24) as u64;
                        }
                    }
                    tex_unlock_rect(tex, 0);
                    sum
                };
                assert!(mask_sum(lit.as_ptr()) > 1000 && mask_sum(dark.as_ptr()) == 0 && mask_sum(off_mask.as_ptr()) == 0);
                for f in 5..305u32 {
                    let a = probe(1.0, 0.4, f, true);
                    let b = probe(1.0, 0.0, f, true);
                    let c = probe(0.0, 0.4, f, true);
                    assert!(a.as_ptr() == lit.as_ptr() && b.is_null() && c.is_null());
                }
                for i in 0..80u32 {
                    let a = probe(1.0, 0.01 * i as f32, 400 + i, false);
                    assert!(!a.is_null(), "retire inactive variant {i}");
                }
            }
            report_facade_glow();
            reset_facade_glow();
        prototype_rtx::bridge::vram_guard::clear_transition_cooldown_for_test();
        }
    }
}

#[test]
fn particle_query_replay_device() {
    set_log_to_stdout(true);
    ensure_minhook();

    let win = HiddenWindow::create("ParticleReplayTestRust", 256, 256);
    unsafe {
        let (_api, device, _pp) = create_device(win.0, 256, 256, D3DFMT_X8R8G8B8, D3DFMT_D24S8, false);
        let d = device.as_ptr();

        let orig_vs_code = assemble_asm(
            "vs_3_0\ndcl_position v0\ndcl_color v1\ndcl_texcoord v2\ndcl_position o0\ndcl_texcoord o1.xy\ndcl_color o4\nmul r0, c1, v0.y\nmad r0, c0, v0.x, r0\nmad r0, c2, v0.z, r0\nadd o0, r0, c3\nmov o1.xy, v2\nmov o4, v1\n",
        );
        let mut residual_vs_code = Vec::new();
        assert!(build_particle_residual_shader(&orig_vs_code, &mut residual_vs_code));
        let mut vs: ComRef<IDirect3DVertexShader9> = ComRef::null();
        let mut residual: ComRef<IDirect3DVertexShader9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_shader(d, orig_vs_code.as_ptr(), vs.out_ptr())));
        assert!(succeeded(dev_create_vertex_shader(d, residual_vs_code.as_ptr(), residual.out_ptr())));

        let elements = [
            D3DVERTEXELEMENT9 { stream: 0, offset: 0, type_: D3DDECLTYPE_FLOAT3, method: 0, usage: D3DDECLUSAGE_POSITION, usage_index: 0 },
            D3DVERTEXELEMENT9 { stream: 0, offset: 12, type_: D3DDECLTYPE_UBYTE4N, method: 0, usage: D3DDECLUSAGE_COLOR, usage_index: 0 },
            D3DVERTEXELEMENT9 { stream: 0, offset: 16, type_: D3DDECLTYPE_FLOAT4, method: 0, usage: D3DDECLUSAGE_TEXCOORD, usage_index: 0 },
            D3DVERTEXELEMENT9 { stream: 0, offset: 32, type_: D3DDECLTYPE_FLOAT4, method: 0, usage: D3DDECLUSAGE_TEXCOORD, usage_index: 1 },
            D3DDECL_END,
        ];
        let mut decl: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_declaration(d, elements.as_ptr(), decl.out_ptr())));
        dev_set_vertex_declaration(d, decl.as_ptr());

        assert!(initialize_particle_probe(d));
        assert!(initialize_submission_diagnostics(d));
        assert!(initialize_particle_query_replay(d));

        let make_tex = |pixel: DWORD| -> ComRef<IDirect3DTexture9> {
            let mut tex: ComRef<IDirect3DTexture9> = ComRef::null();
            assert!(succeeded(dev_create_texture(d, 8, 8, 1, 0, D3DFMT_A8R8G8B8, D3DPOOL_MANAGED, tex.out_ptr(), std::ptr::null_mut())));
            let mut lr = D3DLOCKED_RECT::default();
            assert!(succeeded(tex_lock_rect(tex.as_ptr(), 0, &mut lr, std::ptr::null(), 0)));
            for y in 0..8usize {
                let row = (lr.p_bits as *mut u8).add(y * lr.pitch as usize) as *mut DWORD;
                for x in 0..8usize {
                    *row.add(x) = pixel;
                }
            }
            tex_unlock_rect(tex.as_ptr(), 0);
            tex
        };
        let texture = make_tex(0x80ff_ffff);
        let premul = make_tex(0x8080_8080);

        let mut query: ComRef<IDirect3DQuery9> = ComRef::null();
        assert!(succeeded(dev_create_query(d, D3DQUERYTYPE_OCCLUSION, query.out_ptr())));

        #[repr(C)]
        #[derive(Clone, Copy)]
        struct Vertex {
            x: f32,
            y: f32,
            z: f32,
            color: DWORD,
            uv: [f32; 4],
            uv2: [f32; 4],
        }
        let v = [
            Vertex { x: -1.0, y: -1.0, z: 0.0, color: 0x0080_ffff, uv: [0.0, 1.0, 1.0, 0.0], uv2: [0.0, 1.0, 0.0, 1.0] },
            Vertex { x: -1.0, y: 1.0, z: 0.0, color: 0x0080_ffff, uv: [0.0, 0.0, 1.0, 0.0], uv2: [0.0, 0.0, 0.0, 1.0] },
            Vertex { x: 1.0, y: 1.0, z: 0.0, color: 0x0080_ffff, uv: [1.0, 0.0, 1.0, 0.0], uv2: [1.0, 0.0, 0.0, 1.0] },
            Vertex { x: 1.0, y: -1.0, z: 0.0, color: 0x0080_ffff, uv: [1.0, 1.0, 1.0, 0.0], uv2: [1.0, 1.0, 0.0, 1.0] },
        ];
        let indices: [u16; 6] = [0, 1, 2, 0, 2, 3];
        let vb_half = std::mem::size_of_val(&v);
        let ib_half = std::mem::size_of_val(&indices);
        let mut vb: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        let mut ib: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
        let mut dst: *mut c_void = std::ptr::null_mut();
        assert!(succeeded(dev_create_vertex_buffer(
            d, (vb_half * 2) as u32, D3DUSAGE_DYNAMIC | D3DUSAGE_WRITEONLY, 0, D3DPOOL_DEFAULT, vb.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(vb_lock(vb.as_ptr(), 0, 0, &mut dst, 0)));
        std::ptr::copy_nonoverlapping(v.as_ptr() as *const u8, dst as *mut u8, vb_half);
        std::ptr::copy_nonoverlapping(v.as_ptr() as *const u8, (dst as *mut u8).add(vb_half), vb_half);
        vb_unlock(vb.as_ptr());
        assert!(succeeded(dev_create_index_buffer(
            d, (ib_half * 2) as u32, D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_MANAGED, ib.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(ib_lock(ib.as_ptr(), 0, 0, &mut dst, 0)));
        std::ptr::copy_nonoverlapping(indices.as_ptr() as *const u8, dst as *mut u8, ib_half);
        std::ptr::copy_nonoverlapping(indices.as_ptr() as *const u8, (dst as *mut u8).add(ib_half), ib_half);
        ib_unlock(ib.as_ptr());

        dev_set_stream_source(d, 0, vb.as_ptr(), 0, std::mem::size_of::<Vertex>() as u32);
        dev_set_indices(d, ib.as_ptr());
        let world = matrix::identity();
        let view = matrix::look_at_lh([0.0, 0.0, -5.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let proj = matrix::perspective_fov_lh(1.0, 1.0, 0.3, 1000.0);
        let wvp = matrix::mul(&matrix::mul(&world, &view), &proj);
        dev_set_transform(d, D3DTS_WORLD, &world);
        dev_set_transform(d, D3DTS_VIEW, &view);
        dev_set_transform(d, D3DTS_PROJECTION, &proj);
        dev_set_vertex_shader_constant_f(d, 0, wvp.m[0].as_ptr(), 4);
        dev_set_vertex_shader(d, vs.as_ptr());
        dev_set_pixel_shader(d, std::ptr::null_mut());
        dev_set_render_state(d, D3DRS_LIGHTING, 0);
        dev_set_render_state(d, D3DRS_ALPHATESTENABLE, 0);
        dev_set_render_state(d, D3DRS_ZWRITEENABLE, 0);
        dev_set_render_state(d, D3DRS_CULLMODE, D3DCULL_NONE);
        dev_set_render_state(d, D3DRS_ZENABLE, 1);
        dev_set_render_state(d, D3DRS_ZFUNC, D3DCMP_LESSEQUAL);
        dev_set_render_state(d, D3DRS_ALPHABLENDENABLE, 1);
        dev_set_render_state(d, D3DRS_SRCBLEND, D3DBLEND_ONE);
        dev_set_render_state(d, D3DRS_DESTBLEND, D3DBLEND_INVSRCALPHA);
        dev_set_texture_stage_state(d, 0, D3DTSS_COLOROP, D3DTOP_MODULATE);
        dev_set_texture_stage_state(d, 0, D3DTSS_COLORARG1, D3DTA_TEXTURE);
        dev_set_texture_stage_state(d, 0, D3DTSS_COLORARG2, D3DTA_DIFFUSE);
        dev_set_texture_stage_state(d, 0, D3DTSS_ALPHAOP, D3DTOP_MODULATE);
        dev_set_texture_stage_state(d, 0, D3DTSS_ALPHAARG1, D3DTA_TEXTURE);
        dev_set_texture_stage_state(d, 0, D3DTSS_ALPHAARG2, D3DTA_DIFFUSE);
        dev_set_texture_stage_state(d, 1, D3DTSS_COLOROP, D3DTOP_DISABLE);
        dev_set_texture_stage_state(d, 1, D3DTSS_ALPHAOP, D3DTOP_DISABLE);
        dev_set_texture(d, 0, premul.as_ptr() as *mut IDirect3DBaseTexture9);

        const FRAMES: u64 = 10;
        for mode in ["replay", "dirty-vb", "dirty-ib", "append-vb", "shifted-vb", "append-ib", "discard-vb", "frame-expiry"] {
            reset_particle_query_replay_stats_for_test();
            let base_vertex = if mode == "shifted-vb" { 4 } else { 0 };
            for _ in 0..FRAMES {
                particle_query_replay_frame();
                if mode == "discard-vb" {
                    let mut p: *mut c_void = std::ptr::null_mut();
                    assert!(succeeded(vb_lock(vb.as_ptr(), 0, vb_half as u32, &mut p, D3DLOCK_DISCARD)));
                    std::ptr::copy_nonoverlapping(v.as_ptr() as *const u8, p as *mut u8, vb_half);
                    vb_unlock(vb.as_ptr());
                }
                assert!(succeeded(dev_clear(d, 0, std::ptr::null(), D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, 0xff10_2030, 1.0, 0)));
                assert!(succeeded(dev_begin_scene(d)));
                assert!(succeeded(query_issue(query.as_ptr(), D3DISSUE_BEGIN)));
                {
                    let mut blend = ParticleBlendDraw::new(d);
                    assert!(blend.apply(texture.as_ptr(), premul.as_ptr(), residual.as_ptr()));
                    assert!(succeeded(dev_draw_indexed_primitive(d, D3DPT_TRIANGLELIST, base_vertex, 0, 4, 0, 2)));
                    assert!(queue_particle_query_replay(d, D3DPT_TRIANGLELIST, true, base_vertex, 0, 4, 0, 2));
                    assert!(blend.begin_residual());
                    assert!(succeeded(dev_draw_indexed_primitive(d, D3DPT_TRIANGLELIST, base_vertex, 0, 4, 0, 2)));
                    assert!(queue_particle_query_replay(d, D3DPT_TRIANGLELIST, true, base_vertex, 0, 4, 0, 2));
                }
                if mode == "dirty-vb" {
                    let mut p: *mut c_void = std::ptr::null_mut();
                    assert!(succeeded(vb_lock(vb.as_ptr(), 0, vb_half as u32, &mut p, 0)));
                    std::ptr::copy_nonoverlapping(v.as_ptr() as *const u8, p as *mut u8, vb_half);
                    vb_unlock(vb.as_ptr());
                }
                if mode == "dirty-ib" {
                    let mut p: *mut c_void = std::ptr::null_mut();
                    assert!(succeeded(ib_lock(ib.as_ptr(), 0, ib_half as u32, &mut p, 0)));
                    std::ptr::copy_nonoverlapping(indices.as_ptr() as *const u8, p as *mut u8, ib_half);
                    ib_unlock(ib.as_ptr());
                }
                if mode == "append-vb" || mode == "shifted-vb" || mode == "discard-vb" {
                    let mut p: *mut c_void = std::ptr::null_mut();
                    let off = if mode == "shifted-vb" { 0 } else { vb_half as u32 };
                    let flags = if mode == "discard-vb" { D3DLOCK_DISCARD } else { D3DLOCK_NOOVERWRITE };
                    assert!(succeeded(vb_lock(vb.as_ptr(), off, vb_half as u32, &mut p, flags)));
                    std::ptr::copy_nonoverlapping(v.as_ptr() as *const u8, p as *mut u8, vb_half);
                    vb_unlock(vb.as_ptr());
                }
                if mode == "append-ib" {
                    let mut p: *mut c_void = std::ptr::null_mut();
                    assert!(succeeded(ib_lock(ib.as_ptr(), ib_half as u32, ib_half as u32, &mut p, 0)));
                    std::ptr::copy_nonoverlapping(indices.as_ptr() as *const u8, p as *mut u8, ib_half);
                    ib_unlock(ib.as_ptr());
                }
                if mode == "frame-expiry" {
                    particle_query_replay_frame();
                }
                assert!(succeeded(query_issue(query.as_ptr(), D3DISSUE_END)));
                let (mut sc, mut src) = (1u32, 0u32);
                assert!(succeeded(dev_get_render_state(d, D3DRS_SCISSORTESTENABLE, &mut sc)));
                assert!(succeeded(dev_get_render_state(d, D3DRS_SRCBLEND, &mut src)));
                let mut bound: ComRef<IDirect3DBaseTexture9> = ComRef::null();
                assert!(succeeded(dev_get_texture(d, 0, bound.out_ptr())));
                assert!(sc == 0 && src == D3DBLEND_ONE && bound.as_ptr() == premul.as_ptr() as *mut IDirect3DBaseTexture9,
                    "replay leaked state in mode={mode}");
                assert!(succeeded(dev_end_scene(d)));
            }
            let stats = get_particle_query_replay_stats();
            let expected = FRAMES * 2;
            assert_eq!(stats.failed, 0, "mode={mode}: {stats:?}");
            match mode {
                "replay" => {
                    assert_eq!(stats.queued, expected, "mode={mode}: {stats:?}");
                    assert_eq!(stats.replayed, expected, "mode={mode}: {stats:?}");
                }
                "append-vb" | "append-ib" | "shifted-vb" => {
                    assert_eq!(stats.queued, expected, "mode={mode}: {stats:?}");
                    assert_eq!(stats.replayed, expected, "mode={mode}: {stats:?}");
                    assert_eq!(stats.invalidated, 0, "mode={mode}: {stats:?}");
                    assert_eq!(stats.unrelated_writes, expected, "mode={mode}: {stats:?}");
                }
                "discard-vb" => {
                    // V60.4: Dynamic particle VB was written before the draw inside the mirror,
                    // so mid-query `D3DLOCK_DISCARD` replays the exact pre-discard snapshot instead
                    // of dropping 66-72% of fire & smoke particles.
                    assert_eq!(stats.queued, expected, "mode={mode}: {stats:?}");
                    assert_eq!(stats.replayed, expected, "mode={mode}: {stats:?}");
                    assert_eq!(stats.snapshot_replayed, expected, "mode={mode}: {stats:?}");
                    assert_eq!(stats.invalidated, 0, "mode={mode}: {stats:?}");
                    assert_eq!(stats.discard_writes, expected, "mode={mode}: {stats:?}");
                }
                "dirty-vb" => {
                    // Frame 0 precedes the first observed dynamic VB lock after registration, so it
                    // safely invalidates without drawing unmirrored bytes; frames 1..FRAMES have
                    // valid snapshots and recover every overwritten draw cleanly.
                    assert_eq!(stats.queued, expected, "mode={mode}: {stats:?}");
                    assert_eq!(stats.invalidated, 2, "mode={mode}: {stats:?}");
                    assert_eq!(stats.replayed, expected - 2, "mode={mode}: {stats:?}");
                    assert_eq!(stats.snapshot_replayed, expected - 2, "mode={mode}: {stats:?}");
                }
                "dirty-ib" => {
                    // Index buffer overwrites are not snapshotted and must still strictly invalidate.
                    assert_eq!(stats.replayed, 0, "mode={mode}: {stats:?}");
                    assert_eq!(stats.invalidated, expected, "mode={mode}: {stats:?}");
                }
                "frame-expiry" => {
                    assert_eq!(stats.replayed, 0, "mode={mode}: {stats:?}");
                    assert_eq!(stats.discarded, expected, "mode={mode}: {stats:?}");
                }
                _ => unreachable!(),
            }
        }

        shutdown_particle_query_replay();
        shutdown_submission_diagnostics();
        shutdown_particle_probe();
    }
}

#[test]
fn vertex_range_guard_device() {
    set_log_to_stdout(true);
    ensure_minhook();

    let win = HiddenWindow::create("VertexRangeGuardRust", 16, 16);
    unsafe {
        let (_api, device, mut pp) = create_device(win.0, 16, 16, D3DFMT_X8R8G8B8, D3DFMT_D24S8, false);
        let d = device.as_ptr();

        // Verify zero hook collisions alongside all other buffer/query hooks.
        assert!(initialize_particle_probe(d));
        assert!(initialize_submission_diagnostics(d));
        assert!(initialize_particle_query_replay(d));
        assert!(initialize_vertex_range_guard(d));
        set_vertex_range_guard_enabled(true);
        reset_vertex_range_stats_for_test();

        // Stream 0: 4 vertices * 16 bytes (FLOAT4 POSITION0) = 64 bytes (MANAGED | WRITEONLY).
        let mut vb0: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_buffer(
            d, 64, D3DUSAGE_WRITEONLY, 0, D3DPOOL_MANAGED, vb0.out_ptr(), std::ptr::null_mut()
        )));
        let verts0: [[f32; 4]; 4] = [
            [-0.5, -0.5, 0.5, 1.0],
            [0.5, -0.5, 0.5, 1.0],
            [-0.5, 0.5, 0.5, 1.0],
            [0.5, 0.5, 0.5, 1.0],
        ];
        {
            let mut p: *mut c_void = std::ptr::null_mut();
            assert!(succeeded(vb_lock(vb0.as_ptr(), 0, 64, &mut p, 0)));
            std::ptr::copy_nonoverlapping(verts0.as_ptr() as *const u8, p as *mut u8, 64);
            assert!(succeeded(vb_unlock(vb0.as_ptr())));
        }

        // Stream 1 (short by 1 vertex: 3 vertices * 8 bytes = 24 bytes for FLOAT2 TEXCOORD0).
        let mut vb1_short_uv: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_buffer(
            d, 24, D3DUSAGE_WRITEONLY, 0, D3DPOOL_MANAGED, vb1_short_uv.out_ptr(), std::ptr::null_mut()
        )));
        let uvs_short: [[f32; 2]; 3] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        {
            let mut p: *mut c_void = std::ptr::null_mut();
            assert!(succeeded(vb_lock(vb1_short_uv.as_ptr(), 0, 24, &mut p, 0)));
            std::ptr::copy_nonoverlapping(uvs_short.as_ptr() as *const u8, p as *mut u8, 24);
            assert!(succeeded(vb_unlock(vb1_short_uv.as_ptr())));
        }

        // Stream 2 (short COLOR0 stream: 2 vertices * 4 bytes = 8 bytes).
        let mut vb2_short_col: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_buffer(
            d, 8, D3DUSAGE_WRITEONLY, 0, D3DPOOL_MANAGED, vb2_short_col.out_ptr(), std::ptr::null_mut()
        )));

        // Valid IB: 2 triangles using vertices 0..3.
        let mut ib_valid: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
        assert!(succeeded(dev_create_index_buffer(
            d, 12, D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_MANAGED, ib_valid.out_ptr(), std::ptr::null_mut()
        )));
        let valid_idx: [u16; 6] = [0, 1, 2, 1, 3, 2];
        {
            let mut p: *mut c_void = std::ptr::null_mut();
            assert!(succeeded(ib_lock(ib_valid.as_ptr(), 0, 12, &mut p, 0)));
            std::ptr::copy_nonoverlapping(valid_idx.as_ptr() as *const u8, p as *mut u8, 12);
            assert!(succeeded(ib_unlock(ib_valid.as_ptr())));
        }

        // OOB IB: 2 valid triangles + 1 triangle indexing vertex 999 past Stream 0!
        let mut ib_oob: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
        assert!(succeeded(dev_create_index_buffer(
            d, 18, D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_MANAGED, ib_oob.out_ptr(), std::ptr::null_mut()
        )));
        let oob_idx: [u16; 9] = [0, 1, 2, 1, 3, 2, 0, 1, 999];
        {
            let mut p: *mut c_void = std::ptr::null_mut();
            assert!(succeeded(ib_lock(ib_oob.as_ptr(), 0, 18, &mut p, 0)));
            std::ptr::copy_nonoverlapping(oob_idx.as_ptr() as *const u8, p as *mut u8, 18);
            assert!(succeeded(ib_unlock(ib_oob.as_ptr())));
        }

        // OOB Strip IB with 0xFFFF sentinel.
        let mut ib_strip: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
        assert!(succeeded(dev_create_index_buffer(
            d, 12, D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_MANAGED, ib_strip.out_ptr(), std::ptr::null_mut()
        )));
        let strip_idx: [u16; 6] = [0, 1, 2, 3, 0xFFFF, 0];
        {
            let mut p: *mut c_void = std::ptr::null_mut();
            assert!(succeeded(ib_lock(ib_strip.as_ptr(), 0, 12, &mut p, 0)));
            std::ptr::copy_nonoverlapping(strip_idx.as_ptr() as *const u8, p as *mut u8, 12);
            assert!(succeeded(ib_unlock(ib_strip.as_ptr())));
        }

        // Declarations: (a) POS0 only, (b) POS0 + COLOR0 on stream 2, (c) POS0 + TEXCOORD0 on stream 1.
        let decl_pos_elems = [
            D3DVERTEXELEMENT9 { stream: 0, offset: 0, type_: D3DDECLTYPE_FLOAT4, method: D3DDECLMETHOD_DEFAULT, usage: D3DDECLUSAGE_POSITION, usage_index: 0 },
            D3DDECL_END,
        ];
        let decl_col_elems = [
            D3DVERTEXELEMENT9 { stream: 0, offset: 0, type_: D3DDECLTYPE_FLOAT4, method: D3DDECLMETHOD_DEFAULT, usage: D3DDECLUSAGE_POSITION, usage_index: 0 },
            D3DVERTEXELEMENT9 { stream: 2, offset: 0, type_: D3DDECLTYPE_UBYTE4N, method: D3DDECLMETHOD_DEFAULT, usage: D3DDECLUSAGE_COLOR, usage_index: 0 },
            D3DDECL_END,
        ];
        let decl_uv_elems = [
            D3DVERTEXELEMENT9 { stream: 0, offset: 0, type_: D3DDECLTYPE_FLOAT4, method: D3DDECLMETHOD_DEFAULT, usage: D3DDECLUSAGE_POSITION, usage_index: 0 },
            D3DVERTEXELEMENT9 { stream: 1, offset: 0, type_: D3DDECLTYPE_FLOAT2, method: D3DDECLMETHOD_DEFAULT, usage: D3DDECLUSAGE_TEXCOORD, usage_index: 0 },
            D3DDECL_END,
        ];
        let mut decl_pos: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
        let mut decl_col: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
        let mut decl_uv: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_declaration(d, decl_pos_elems.as_ptr(), decl_pos.out_ptr())));
        assert!(succeeded(dev_create_vertex_declaration(d, decl_col_elems.as_ptr(), decl_col.out_ptr())));
        assert!(succeeded(dev_create_vertex_declaration(d, decl_uv_elems.as_ptr(), decl_uv.out_ptr())));

        assert!(succeeded(dev_set_stream_source(d, 0, vb0.as_ptr(), 0, 16)));
        assert!(succeeded(dev_set_stream_source(d, 1, vb1_short_uv.as_ptr(), 0, 8)));
        assert!(succeeded(dev_set_stream_source(d, 2, vb2_short_col.as_ptr(), 0, 4)));
        assert!(succeeded(dev_set_texture_stage_state(d, 0, D3DTSS_TEXCOORDINDEX, 0)));
        assert!(succeeded(dev_begin_scene(d)));

        // 1. Valid draw -> fast_pass!
        assert!(succeeded(dev_set_vertex_declaration(d, decl_pos.as_ptr())));
        assert!(succeeded(dev_set_indices(d, ib_valid.as_ptr())));
        {
            let (g, plan) = VertexRangeGuard::prepare_indexed(d, true, 1, 1, D3DPT_TRIANGLELIST, 0, 0, 4, 0, 2);
            assert!(!plan.skip && plan.prim_count == 2 && plan.start_index == 0);
            assert!(succeeded(dev_draw_indexed_primitive(d, plan.prim_type, plan.base_vertex, plan.min_vertex, plan.num_vertices, plan.start_index, plan.prim_count)));
            drop(g);
        }

        // 2. COLOR0-only short stream 2 -> swaps stripped decl & restores decl_col on Drop!
        assert!(succeeded(dev_set_vertex_declaration(d, decl_col.as_ptr())));
        assert!(succeeded(dev_set_indices(d, ib_valid.as_ptr())));
        {
            let (g, plan) = VertexRangeGuard::prepare_indexed(d, true, 2, 2, D3DPT_TRIANGLELIST, 0, 0, 4, 0, 2);
            assert!(!plan.skip);
            let mut active_decl: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
            assert!(succeeded(dev_get_vertex_declaration(d, active_decl.out_ptr())));
            assert_ne!(active_decl.as_ptr(), decl_col.as_ptr(), "COLOR0 decl should be swapped");
            assert!(succeeded(dev_draw_indexed_primitive(d, plan.prim_type, plan.base_vertex, plan.min_vertex, plan.num_vertices, plan.start_index, plan.prim_count)));
            drop(g);
        }
        {
            let mut restored: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
            assert!(succeeded(dev_get_vertex_declaration(d, restored.out_ptr())));
            assert_eq!(restored.as_ptr(), decl_col.as_ptr(), "VertexDeclaration must be restored");
        }

        // 3. Short secondary TEXCOORD0 stream 1 (1 vertex short) -> pads shadow VB & restores vb1 on Drop!
        assert!(succeeded(dev_set_vertex_declaration(d, decl_uv.as_ptr())));
        assert!(succeeded(dev_set_indices(d, ib_valid.as_ptr())));
        {
            let (g, plan) = VertexRangeGuard::prepare_indexed(d, true, 3, 3, D3DPT_TRIANGLELIST, 0, 0, 4, 0, 2);
            assert!(!plan.skip && plan.prim_count == 2);
            let (mut active_vb1, mut off, mut stride) = (ComRef::<IDirect3DVertexBuffer9>::null(), 0u32, 0u32);
            assert!(succeeded(dev_get_stream_source(d, 1, active_vb1.out_ptr(), &mut off, &mut stride)));
            assert_ne!(active_vb1.as_ptr(), vb1_short_uv.as_ptr(), "Short stream 1 should be padded");
            assert!(succeeded(dev_draw_indexed_primitive(d, plan.prim_type, plan.base_vertex, plan.min_vertex, plan.num_vertices, plan.start_index, plan.prim_count)));
            drop(g);
        }
        {
            let (mut restored_vb1, mut off, mut stride) = (ComRef::<IDirect3DVertexBuffer9>::null(), 0u32, 0u32);
            assert!(succeeded(dev_get_stream_source(d, 1, restored_vb1.out_ptr(), &mut off, &mut stride)));
            assert_eq!(restored_vb1.as_ptr(), vb1_short_uv.as_ptr(), "Stream 1 must be restored");
        }

        // 4. Out-of-range index in TRIANGLELIST IB -> sanitized IB keeps 2 valid triangles, restores ib_oob on Drop!
        assert!(succeeded(dev_set_vertex_declaration(d, decl_pos.as_ptr())));
        assert!(succeeded(dev_set_indices(d, ib_oob.as_ptr())));
        {
            let (g, plan) = VertexRangeGuard::prepare_indexed(d, true, 4, 4, D3DPT_TRIANGLELIST, 0, 0, 4, 0, 3);
            assert!(!plan.skip && plan.prim_type == D3DPT_TRIANGLELIST && plan.prim_count == 2 && plan.start_index == 0);
            let mut active_ib: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
            assert!(succeeded(dev_get_indices(d, active_ib.out_ptr())));
            assert_ne!(active_ib.as_ptr(), ib_oob.as_ptr(), "OOB IB must be swapped");
            assert!(succeeded(dev_draw_indexed_primitive(d, plan.prim_type, plan.base_vertex, plan.min_vertex, plan.num_vertices, plan.start_index, plan.prim_count)));
            drop(g);
        }
        {
            let mut restored_ib: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
            assert!(succeeded(dev_get_indices(d, restored_ib.out_ptr())));
            assert_eq!(restored_ib.as_ptr(), ib_oob.as_ptr(), "Original IB must be restored");
        }

        // 5. Out-of-range 0xFFFF in TRIANGLESTRIP IB -> converted to clean TRIANGLELIST (2 tris)!
        assert!(succeeded(dev_set_indices(d, ib_strip.as_ptr())));
        {
            let (g, plan) = VertexRangeGuard::prepare_indexed(d, true, 5, 5, D3DPT_TRIANGLESTRIP, 0, 0, 4, 0, 4);
            assert!(!plan.skip && plan.prim_type == D3DPT_TRIANGLELIST && plan.prim_count == 2);
            assert!(succeeded(dev_draw_indexed_primitive(d, plan.prim_type, plan.base_vertex, plan.min_vertex, plan.num_vertices, plan.start_index, plan.prim_count)));
            drop(g);
        }

        // 6. Non-indexed DrawPrimitive overflow -> clamped to 1 triangle fitting in 4 vertices!
        {
            let (g, safe_prims) = VertexRangeGuard::prepare_non_indexed(d, true, 6, 6, D3DPT_TRIANGLELIST, 0, 5);
            assert_eq!(safe_prims, 1);
            assert!(succeeded(dev_draw_primitive(d, D3DPT_TRIANGLELIST, 0, safe_prims)));
            drop(g);
        }

        assert!(succeeded(dev_end_scene(d)));

        let stats = get_vertex_range_stats();
        assert_eq!(stats.fast_pass, 1, "{stats:?}");
        assert_eq!(stats.fixed_color_decl, 1, "{stats:?}");
        assert_eq!(stats.fixed_short_stream, 1, "{stats:?}");
        assert_eq!(stats.fixed_index_buf, 2, "{stats:?}");
        assert_eq!(stats.fixed_non_indexed, 1, "{stats:?}");
        assert_eq!(stats.unfixable, 0, "{stats:?}");

        // Release all owned resources + verify Reset succeeds with zero COM leaks!
        dev_set_indices(d, std::ptr::null_mut());
        dev_set_stream_source(d, 0, std::ptr::null_mut(), 0, 0);
        dev_set_stream_source(d, 1, std::ptr::null_mut(), 0, 0);
        dev_set_stream_source(d, 2, std::ptr::null_mut(), 0, 0);
        dev_set_vertex_declaration(d, std::ptr::null_mut());
        vb0.reset();
        vb1_short_uv.reset();
        vb2_short_col.reset();
        ib_valid.reset();
        ib_oob.reset();
        ib_strip.reset();
        decl_pos.reset();
        decl_col.reset();
        decl_uv.reset();
        reset_vertex_range_guard();
        assert!(succeeded(dev_reset(d, &mut pp)), "Reset failed after reset_vertex_range_guard");

        shutdown_vertex_range_guard();
        shutdown_particle_query_replay();
        shutdown_submission_diagnostics();
        shutdown_particle_probe();
    }
}

#[test]
fn live_engine_and_bridge_abi_verification() {
    set_log_to_stdout(true);
    let engine_path = r"E:\Prototype (2009)\Prototype\prototypeenginef.dll";
    let bridge_path = r"E:\Prototype (2009)\Prototype\d3d9.dll";
    if !std::path::Path::new(engine_path).exists() || !std::path::Path::new(bridge_path).exists() {
        return;
    }

    unsafe {
        let eng_c = std::ffi::CString::new(engine_path).unwrap();
        let h_eng = LoadLibraryExA(
            eng_c.as_ptr() as *const u8,
            std::ptr::null_mut(),
            DONT_RESOLVE_DLL_REFERENCES,
        );
        assert!(!h_eng.is_null(), "Failed to map live prototypeenginef.dll");
        let layout = resolve_engine_layout(h_eng).expect("Live prototypeenginef.dll SHA-256 must match");
        assert!(
            layout.sha256 == ENGINE_SHA256_18E4 || layout.sha256 == ENGINE_SHA256_D331,
            "Unexpected verified engine sha256: {}",
            layout.sha256
        );
        // Verify OnceLock caching (single SHA-256 pass, identical pointer across calls) AND
        // verify forced live SignatureScan on the mapped HMODULE matches every single RVA of the KnownProfile!
        let id1 = resolve_engine_identity(h_eng);
        let id2 = resolve_engine_identity(h_eng);
        assert!(std::ptr::eq(id1, id2), "resolve_engine_identity must cache in OnceLock");
        assert_eq!(id1.mode, EngineResolveMode::KnownProfile);
        assert_eq!(id1.sha256, layout.sha256);

        let scanned = resolve_engine_identity_for_module(h_eng, true);
        assert_eq!(scanned.mode, EngineResolveMode::SignatureScan);
        assert_eq!(scanned.main_view_status, "ok");
        assert_eq!(scanned.visibility_status, "ok");
        assert_eq!(scanned.lights_status, "ok");
        assert_eq!(scanned.main_view, id1.main_view);
        assert_eq!(scanned.visibility, id1.visibility);
        assert_eq!(scanned.lights, id1.lights);

        let base = h_eng as *const u8;
        let check = |rva: usize, expected: &[u8], name: &str| {
            let actual = std::slice::from_raw_parts(base.add(rva), expected.len());
            assert_eq!(actual, expected, "Prologue mismatch for {name} at rva={rva:#X}");
        };
        check(layout.main_view_rva, &layout.main_view_bytes, "main_view");
        check(layout.main_renderer_call_rva, &layout.main_renderer_call_bytes, "main_renderer_call");
        check(layout.visibility_rva, &layout.visibility_bytes, "visibility");
        check(layout.occlusion_rva, &layout.occlusion_bytes, "occlusion");
        check(layout.sphere_rva, &layout.sphere_bytes, "sphere");
        check(layout.prep_call_a_rva, &layout.prep_call_a_bytes, "prep_call_a");
        check(layout.prep_call_b_rva, &layout.prep_call_b_bytes, "prep_call_b");
        check(layout.create_rva, &layout.create_bytes, "create");
        check(layout.renderer_call_a_rva, &layout.renderer_call_a_bytes, "renderer_call_a");
        check(layout.renderer_call_b_rva, &layout.renderer_call_b_bytes, "renderer_call_b");
        check(layout.combined_rva, &layout.combined_bytes, "combined");
        check(
            layout.collect_frame_lights_rva,
            &layout.collect_frame_lights_bytes,
            "collect_frame_lights",
        );
        // Verify PE32 IAT parser locates prototypeenginef.dll's static d3d9.dll!Direct3DCreate9 import slot
        // (and resolve_pe_iat_target safely rejects unbound IAT entries when mapped with DONT_RESOLVE_DLL_REFERENCES).
        let iat_rva = prototype_rtx::policy::d3d9_hook_policy::resolve_pe_iat_slot_rva(
            h_eng,
            "d3d9.dll",
            "Direct3DCreate9",
        );
        assert!(
            iat_rva.is_some(),
            "prototypeenginef.dll must statically import Direct3DCreate9 from d3d9.dll"
        );
        assert!(
            prototype_rtx::policy::d3d9_hook_policy::resolve_pe_iat_target(
                h_eng,
                "d3d9.dll",
                "Direct3DCreate9",
            )
            .is_none(),
            "Unbound DONT_RESOLVE_DLL_REFERENCES IAT entry must not be treated as a live code pointer"
        );
        FreeLibrary(h_eng);

        let br_c = std::ffi::CString::new(bridge_path).unwrap();
        let h_br = LoadLibraryExA(
            br_c.as_ptr() as *const u8,
            std::ptr::null_mut(),
            DONT_RESOLVE_DLL_REFERENCES,
        );
        assert!(!h_br.is_null(), "Failed to map live Remix d3d9.dll");
        let live_id = identify_remix_bridge(h_br);
        let ext = RemixApiExtensions::probe(h_br);
        let (exp_c9, exp_c9_lookup) = prototype_rtx::policy::d3d9_hook_policy::resolve_pe_export_in_module(
            h_br,
            "Direct3DCreate9",
        );
        let (exp_c9ex, exp_c9ex_lookup) = prototype_rtx::policy::d3d9_hook_policy::resolve_pe_export_in_module(
            h_br,
            "Direct3DCreate9Ex",
        );
        assert!(exp_c9.is_some(), "PE export Direct3DCreate9 missing: {exp_c9_lookup:?}");
        assert!(exp_c9ex.is_some(), "PE export Direct3DCreate9Ex missing: {exp_c9ex_lookup:?}");
        match live_id {
            RemixBridgeIdentity::VerifiedV2 => {
                assert_eq!(
                    exp_c9_lookup,
                    prototype_rtx::policy::d3d9_hook_policy::PeExportLookup::Found { rva: 0x50940 }
                );
                assert_eq!(
                    exp_c9ex_lookup,
                    prototype_rtx::policy::d3d9_hook_policy::PeExportLookup::Found { rva: 0x50A20 }
                );
                assert!(
                    ext.has_color_grade(),
                    "32-bit Remix Plus v2 bridge must export remixapi_SetColorGrade"
                );
                assert!(ext.set_color_grade_preset.is_some());
                assert!(ext.register_callbacks.is_some());
                assert!(
                    !ext.has_retained_instances(),
                    "32-bit v2.0.0 bridge does not export retained instances"
                );
                assert!(
                    !ext.has_host_settings(),
                    "32-bit v2.0.0 bridge does not export host settings"
                );
                assert!(
                    ext.get_memory_pressure.is_none(),
                    "32-bit v2.0.0 bridge does not export GetMemoryPressure"
                );
            }
            RemixBridgeIdentity::VerifiedGta4Fork => {
                assert_eq!(
                    exp_c9_lookup,
                    prototype_rtx::policy::d3d9_hook_policy::PeExportLookup::Found { rva: 0x51460 }
                );
                assert_eq!(
                    exp_c9ex_lookup,
                    prototype_rtx::policy::d3d9_hook_policy::PeExportLookup::Found { rva: 0x51540 }
                );
                assert!(
                    !ext.has_color_grade(),
                    "GTA IV 1.8.0 bridge does not export remixapi_SetColorGrade"
                );
                assert!(!ext.has_retained_instances());
                assert!(!ext.has_host_settings());
                assert!(ext.get_memory_pressure.is_none());
            }
            other => panic!(
                "Unexpected live Remix bridge identity at {bridge_path}: {other:?}"
            ),
        }
        FreeLibrary(h_br);

        // Also verify the reference Remix Plus v2.0.0 bridge directly whenever extracted locally.
        let rp2_ref_path = r"E:\prototype-rtx\out\remixplus-v2-extracted\game folder\d3d9.dll";
        if std::path::Path::new(rp2_ref_path).exists() {
            let rp2_c = std::ffi::CString::new(rp2_ref_path).unwrap();
            let h_rp2 = LoadLibraryExA(
                rp2_c.as_ptr() as *const u8,
                std::ptr::null_mut(),
                DONT_RESOLVE_DLL_REFERENCES,
            );
            assert!(!h_rp2.is_null(), "Failed to map reference Remix Plus v2 d3d9.dll");
            assert_eq!(identify_remix_bridge(h_rp2), RemixBridgeIdentity::VerifiedV2);
            let (_, rp2_c9) = prototype_rtx::policy::d3d9_hook_policy::resolve_pe_export_in_module(
                h_rp2,
                "Direct3DCreate9",
            );
            let (_, rp2_c9ex) = prototype_rtx::policy::d3d9_hook_policy::resolve_pe_export_in_module(
                h_rp2,
                "Direct3DCreate9Ex",
            );
            assert_eq!(
                rp2_c9,
                prototype_rtx::policy::d3d9_hook_policy::PeExportLookup::Found { rva: 0x50940 }
            );
            assert_eq!(
                rp2_c9ex,
                prototype_rtx::policy::d3d9_hook_policy::PeExportLookup::Found { rva: 0x50A20 }
            );
            let rp2_ext = RemixApiExtensions::probe(h_rp2);
            assert!(rp2_ext.has_color_grade());
            assert!(rp2_ext.set_color_grade_preset.is_some());
            assert!(rp2_ext.register_callbacks.is_some());
            assert!(!rp2_ext.has_retained_instances());
            assert!(!rp2_ext.has_host_settings());
            assert!(rp2_ext.get_memory_pressure.is_none());
            FreeLibrary(h_rp2);
        }
    }
}

#[test]
fn v60_static_ffp_bypass_two_stream_and_ttf_font_device() {
    use prototype_rtx::bridge::vertex_range_guard::inspect_bound_geometry_for_static_ffp;
    use prototype_rtx::overlay::ttf_font::{TtfFontAtlas, DEFAULT_FONT_PIXEL_HEIGHT};

    set_log_to_stdout(true);
    ensure_minhook();

    let win = HiddenWindow::create("PrototypeV60FfpBypassTest", 16, 16);
    unsafe {
        let (_api, device, mut pp) = create_device(win.0, 16, 16, D3DFMT_A8R8G8B8, 0, true);
        let d = device.as_ptr();
        assert!(initialize_particle_probe(d));
        assert!(initialize_submission_diagnostics(d));
        assert!(initialize_particle_query_replay(d));
        assert!(initialize_vertex_range_guard(d));

        // 1. Create Prototype-like 2-stream static Manhattan mesh:
        //    Stream 0 (32B): POSITION FLOAT4 + NORMAL FLOAT4
        //    Stream 1 (12B): COLOR0 UBYTE4N (dark tint 0x404040FF to prove COLOR0 won't darken FFP!) + TEXCOORD0 FLOAT2
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct S0 {
            px: f32,
            py: f32,
            pz: f32,
            pw: f32,
            nx: f32,
            ny: f32,
            nz: f32,
            nw: f32,
        }
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct S1 {
            color0: DWORD,
            u: f32,
            v: f32,
        }

        let s0_verts = [
            S0 { px: -1.0, py: -1.0, pz: 0.5, pw: 1.0, nx: 0.0, ny: 0.0, nz: -1.0, nw: 0.0 },
            S0 { px: 3.0, py: -1.0, pz: 0.5, pw: 1.0, nx: 0.0, ny: 0.0, nz: -1.0, nw: 0.0 },
            S0 { px: -1.0, py: 3.0, pz: 0.5, pw: 1.0, nx: 0.0, ny: 0.0, nz: -1.0, nw: 0.0 },
        ];
        let s1_verts = [
            S1 { color0: 0xFF30_3030, u: 0.5, v: 0.5 },
            S1 { color0: 0xFF30_3030, u: 0.5, v: 0.5 },
            S1 { color0: 0xFF30_3030, u: 0.5, v: 0.5 },
        ];
        let indices: [u16; 3] = [0, 1, 2];

        let mut vb0: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        let mut vb1: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        let mut vb_dyn: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        let mut ib: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_buffer(
            d, (std::mem::size_of_val(&s0_verts)) as u32, D3DUSAGE_WRITEONLY, 0, D3DPOOL_MANAGED,
            vb0.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_vertex_buffer(
            d, (std::mem::size_of_val(&s1_verts)) as u32, D3DUSAGE_WRITEONLY, 0, D3DPOOL_MANAGED,
            vb1.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_vertex_buffer(
            d, (std::mem::size_of_val(&s0_verts)) as u32, D3DUSAGE_DYNAMIC | D3DUSAGE_WRITEONLY, 0,
            D3DPOOL_DEFAULT, vb_dyn.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_index_buffer(
            d, (std::mem::size_of_val(&indices)) as u32, D3DUSAGE_WRITEONLY, D3DFMT_INDEX16,
            D3DPOOL_MANAGED, ib.out_ptr(), std::ptr::null_mut()
        )));

        let mut p: *mut c_void = std::ptr::null_mut();
        assert!(succeeded(vb_lock(vb0.as_ptr(), 0, 0, &mut p, 0)));
        std::ptr::copy_nonoverlapping(s0_verts.as_ptr() as *const u8, p as *mut u8, std::mem::size_of_val(&s0_verts));
        assert!(succeeded(vb_unlock(vb0.as_ptr())));

        assert!(succeeded(vb_lock(vb1.as_ptr(), 0, 0, &mut p, 0)));
        std::ptr::copy_nonoverlapping(s1_verts.as_ptr() as *const u8, p as *mut u8, std::mem::size_of_val(&s1_verts));
        assert!(succeeded(vb_unlock(vb1.as_ptr())));

        assert!(succeeded(ib_lock(ib.as_ptr(), 0, 0, &mut p, 0)));
        std::ptr::copy_nonoverlapping(indices.as_ptr() as *const u8, p as *mut u8, std::mem::size_of_val(&indices));
        assert!(succeeded(ib_unlock(ib.as_ptr())));

        let decl_elems = [
            D3DVERTEXELEMENT9 { stream: 0, offset: 0, type_: D3DDECLTYPE_FLOAT4, method: D3DDECLMETHOD_DEFAULT, usage: D3DDECLUSAGE_POSITION, usage_index: 0 },
            D3DVERTEXELEMENT9 { stream: 0, offset: 16, type_: D3DDECLTYPE_FLOAT4, method: D3DDECLMETHOD_DEFAULT, usage: D3DDECLUSAGE_NORMAL, usage_index: 0 },
            D3DVERTEXELEMENT9 { stream: 1, offset: 0, type_: D3DDECLTYPE_UBYTE4N, method: D3DDECLMETHOD_DEFAULT, usage: D3DDECLUSAGE_COLOR, usage_index: 0 },
            D3DVERTEXELEMENT9 { stream: 1, offset: 4, type_: D3DDECLTYPE_FLOAT2, method: D3DDECLMETHOD_DEFAULT, usage: D3DDECLUSAGE_TEXCOORD, usage_index: 0 },
            D3DDECL_END,
        ];
        let mut decl: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_declaration(d, decl_elems.as_ptr(), decl.out_ptr())));

        // Verify shadow geometry inspector recognizes pure static 2-stream managed mesh AND rejects dynamic VB.
        assert!(succeeded(dev_set_vertex_declaration(d, decl.as_ptr())));
        assert!(succeeded(dev_set_stream_source(d, 0, vb0.as_ptr(), 0, std::mem::size_of::<S0>() as u32)));
        assert!(succeeded(dev_set_stream_source(d, 1, vb1.as_ptr(), 0, std::mem::size_of::<S1>() as u32)));
        assert!(succeeded(dev_set_indices(d, ib.as_ptr())));

        // Freshly written MANAGED buffers must stay guarded (dynamic) for STATIC_BUFFER_MIN_STABLE_FRAMES
        // before entering FFP Static Bypass / Remix merged BLAS.
        let fresh_insp = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        let dinfo = fresh_insp.decl.expect("2-stream static decl must be inspected");
        assert!(dinfo.has_ffp_position && dinfo.has_color0 && !dinfo.is_skinned);
        assert_eq!(dinfo.active_stream_mask, 0b11);
        assert!(
            fresh_insp.any_buffer_dynamic,
            "Freshly written MANAGED VB/IB must wait STATIC_BUFFER_MIN_STABLE_FRAMES before static FFP"
        );
        for _ in 0..prototype_rtx::policy::static_ffp_policy::STATIC_BUFFER_MIN_STABLE_FRAMES {
            prototype_rtx::bridge::vertex_range_guard::vertex_range_guard_frame();
        }
        let stable_insp = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert!(stable_insp.decl.is_some());
        assert!(
            !stable_insp.any_buffer_dynamic
                && stable_insp.ib_range_verified
                && !stable_insp.clean_ffp_decl.is_null(),
            "MANAGED static VB0/VB1/IB must pass and produce clean FFP decl after stability window"
        );

        assert!(succeeded(dev_set_stream_source(d, 0, vb_dyn.as_ptr(), 0, std::mem::size_of::<S0>() as u32)));
        let dyn_insp = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert!(dyn_insp.decl.is_some());
        assert!(dyn_insp.any_buffer_dynamic, "D3DUSAGE_DYNAMIC VB0 must be detected as dynamic");
        assert!(succeeded(dev_set_stream_source(d, 0, vb0.as_ptr(), 0, std::mem::size_of::<S0>() as u32)));

        // 2. Render the 2-stream mesh under FFP Static Bypass (VS=NULL, PS=NULL, Stage0 SELECTARG1=TEXTURE)
        //    and verify the output pixel matches the exact orange albedo texture (NOT darkened by COLOR0 0x303030!).
        let mut tex: ComRef<IDirect3DTexture9> = ComRef::null();
        assert!(succeeded(dev_create_texture(
            d, 4, 4, 1, 0, D3DFMT_A8R8G8B8, D3DPOOL_MANAGED, tex.out_ptr(), std::ptr::null_mut()
        )));
        let mut lr = D3DLOCKED_RECT::default();
        assert!(succeeded(tex_lock_rect(tex.as_ptr(), 0, &mut lr, std::ptr::null(), 0)));
        for row in 0..4usize {
            let dst = (lr.p_bits as *mut u8).add(row * lr.pitch as usize) as *mut DWORD;
            for col in 0..4usize {
                *dst.add(col) = 0xFFFF_8020; // A=255, R=255, G=128, B=32
            }
        }
        assert!(succeeded(tex_unlock_rect(tex.as_ptr(), 0)));

        let id = matrix::identity();
        assert!(succeeded(dev_set_transform(d, D3DTS_WORLD, &id)));
        assert!(succeeded(dev_set_transform(d, D3DTS_VIEW, &id)));
        assert!(succeeded(dev_set_transform(d, D3DTS_PROJECTION, &id)));
        assert!(succeeded(dev_set_vertex_shader(d, std::ptr::null_mut())));
        assert!(succeeded(dev_set_pixel_shader(d, std::ptr::null_mut())));
        assert!(succeeded(dev_set_texture(d, 0, tex.as_ptr() as *mut IDirect3DBaseTexture9)));
        assert!(succeeded(dev_set_render_state(d, D3DRS_LIGHTING, 0)));
        assert!(succeeded(dev_set_render_state(d, D3DRS_CULLMODE, D3DCULL_NONE)));
        assert!(succeeded(dev_set_render_state(d, D3DRS_ZENABLE, 0)));
        assert!(succeeded(dev_set_render_state(d, D3DRS_ALPHABLENDENABLE, 0)));
        assert!(succeeded(dev_set_texture_stage_state(d, 0, D3DTSS_COLOROP, D3DTOP_SELECTARG1)));
        assert!(succeeded(dev_set_texture_stage_state(d, 0, D3DTSS_COLORARG1, D3DTA_TEXTURE)));
        assert!(succeeded(dev_set_texture_stage_state(d, 0, D3DTSS_ALPHAOP, D3DTOP_SELECTARG1)));
        assert!(succeeded(dev_set_texture_stage_state(d, 0, D3DTSS_ALPHAARG1, D3DTA_TEXTURE)));
        assert!(succeeded(dev_set_texture_stage_state(d, 0, D3DTSS_TEXCOORDINDEX, 0)));
        assert!(succeeded(dev_set_texture_stage_state(d, 0, D3DTSS_TEXTURETRANSFORMFLAGS, D3DTTFF_DISABLE)));
        assert!(succeeded(dev_set_texture_stage_state(d, 1, D3DTSS_COLOROP, D3DTOP_DISABLE)));
        assert!(succeeded(dev_set_texture_stage_state(d, 1, D3DTSS_ALPHAOP, D3DTOP_DISABLE)));

        assert!(succeeded(dev_clear(d, 0, std::ptr::null(), D3DCLEAR_TARGET, 0xFF00_0000, 1.0, 0)));
        assert!(succeeded(dev_begin_scene(d)));
        assert!(succeeded(dev_draw_indexed_primitive(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1)));
        assert!(succeeded(dev_end_scene(d)));

        let mut rt: ComRef<IDirect3DSurface9> = ComRef::null();
        let mut rb: ComRef<IDirect3DSurface9> = ComRef::null();
        assert!(succeeded(dev_get_render_target(d, 0, rt.out_ptr())));
        assert!(succeeded(dev_create_offscreen_plain_surface(
            d, 16, 16, D3DFMT_A8R8G8B8, D3DPOOL_SYSTEMMEM, rb.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_get_render_target_data(d, rt.as_ptr(), rb.as_ptr())));
        let mut rl = D3DLOCKED_RECT::default();
        assert!(succeeded(surf_lock_rect(rb.as_ptr(), &mut rl, std::ptr::null(), D3DLOCK_READONLY)));
        let px = *((rl.p_bits as *const u8).add(8 * rl.pitch as usize + 8 * 4) as *const DWORD);
        assert!(succeeded(surf_unlock_rect(rb.as_ptr())));
        let r = ((px >> 16) & 0xFF) as i32;
        let g = ((px >> 8) & 0xFF) as i32;
        let b = (px & 0xFF) as i32;
        assert!(
            (r - 255).abs() <= 2 && (g - 128).abs() <= 2 && (b - 32).abs() <= 2,
            "2-stream FFP Static Bypass pixel must match albedo without COLOR0 darkening; got {px:#010X}"
        );

        // 3. Verify live TtfFontAtlas creation + clean release before Device::Reset.
        let mut font = TtfFontAtlas::create(d, DEFAULT_FONT_PIXEL_HEIGHT)
            .expect("TtfFontAtlas::create must succeed on hardware D3D9 device");
        assert!(!font.texture().is_null() && font.line_height() >= 14.0);
        assert!(font.measure_width("Привет, Prototype RTX V60!", 1.0) > 80.0);
        font.release();

        // Clean shutdown & Device::Reset verification.
        dev_set_texture(d, 0, std::ptr::null_mut());
        dev_set_indices(d, std::ptr::null_mut());
        dev_set_stream_source(d, 0, std::ptr::null_mut(), 0, 0);
        dev_set_stream_source(d, 1, std::ptr::null_mut(), 0, 0);
        dev_set_vertex_declaration(d, std::ptr::null_mut());
        rt.reset();
        rb.reset();
        tex.reset();
        vb0.reset();
        vb1.reset();
        vb_dyn.reset();
        ib.reset();
        decl.reset();
        reset_vertex_range_guard();
        assert!(succeeded(dev_reset(d, &mut pp)), "Device::Reset must succeed cleanly after V60 test");

        shutdown_vertex_range_guard();
        shutdown_particle_query_replay();
        shutdown_submission_diagnostics();
        shutdown_particle_probe();
    }
}

#[test]
fn v60_stability_guard_hardening_device() {
    use prototype_rtx::bridge::particle_query_replay::{
        reset_particle_query_replay, set_particle_query_replay_enabled,
    };
    use prototype_rtx::bridge::vertex_range_guard::inspect_bound_geometry_for_static_ffp;

    set_log_to_stdout(true);
    ensure_minhook();

    let win = HiddenWindow::create("PrototypeV60StabilityGuardTest", 16, 16);
    unsafe {
        let (_api, device, mut pp) = create_device(win.0, 16, 16, D3DFMT_A8R8G8B8, 0, true);
        let d = device.as_ptr();

        // Pre-hook MANAGED IBs created BEFORE initialize_vertex_range_guard:
        // (a) readable MANAGED IB -> should lazily scan global minmax once and pass StaticFfpBypass
        // (b) WRITEONLY MANAGED IB -> unreadable, so has_minmax stays false and StaticFfpBypass rejects it
        let valid_idx: [u16; 3] = [0, 1, 2];
        let mut ib_pre_readable: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
        let mut ib_pre_writeonly: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
        assert!(succeeded(dev_create_index_buffer(
            d, 6, 0, D3DFMT_INDEX16, D3DPOOL_MANAGED, ib_pre_readable.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_index_buffer(
            d, 6, D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_MANAGED, ib_pre_writeonly.out_ptr(), std::ptr::null_mut()
        )));
        {
            let mut p: *mut c_void = std::ptr::null_mut();
            assert!(succeeded(ib_lock(ib_pre_readable.as_ptr(), 0, 6, &mut p, 0)));
            std::ptr::copy_nonoverlapping(valid_idx.as_ptr() as *const u8, p as *mut u8, 6);
            assert!(succeeded(ib_unlock(ib_pre_readable.as_ptr())));
            assert!(succeeded(ib_lock(ib_pre_writeonly.as_ptr(), 0, 6, &mut p, 0)));
            std::ptr::copy_nonoverlapping(valid_idx.as_ptr() as *const u8, p as *mut u8, 6);
            assert!(succeeded(ib_unlock(ib_pre_writeonly.as_ptr())));
        }

        assert!(initialize_particle_probe(d));
        assert!(initialize_submission_diagnostics(d));
        assert!(initialize_particle_query_replay(d));
        assert!(initialize_vertex_range_guard(d));
        set_particle_query_replay_enabled(true);
        reset_particle_query_replay_stats_for_test();

        let verts: [[f32; 4]; 3] = [
            [-0.5, -0.5, 0.5, 1.0],
            [0.5, -0.5, 0.5, 1.0],
            [0.0, 0.5, 0.5, 1.0],
        ];
        let uvs: [[f32; 2]; 3] = [[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]];
        let colors: [DWORD; 3] = [0xFFFF_FFFF; 3];

        let mut vb0: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        let mut vb1: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        let mut vb2: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        let mut ib_valid: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
        let mut ib_unwritten: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
        let mut ib_oob: ComRef<IDirect3DIndexBuffer9> = ComRef::null();

        assert!(succeeded(dev_create_vertex_buffer(
            d, std::mem::size_of_val(&verts) as u32, D3DUSAGE_WRITEONLY, 0, D3DPOOL_MANAGED,
            vb0.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_vertex_buffer(
            d, std::mem::size_of_val(&uvs) as u32, D3DUSAGE_WRITEONLY, 0, D3DPOOL_MANAGED,
            vb1.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_vertex_buffer(
            d, std::mem::size_of_val(&colors) as u32, D3DUSAGE_WRITEONLY, 0, D3DPOOL_MANAGED,
            vb2.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_index_buffer(
            d, 6, D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_MANAGED,
            ib_valid.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_index_buffer(
            d, 6, D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_MANAGED,
            ib_unwritten.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_index_buffer(
            d, 6, D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_MANAGED,
            ib_oob.out_ptr(), std::ptr::null_mut()
        )));

        {
            let mut p: *mut c_void = std::ptr::null_mut();
            assert!(succeeded(vb_lock(vb0.as_ptr(), 0, 0, &mut p, 0)));
            std::ptr::copy_nonoverlapping(verts.as_ptr() as *const u8, p as *mut u8, std::mem::size_of_val(&verts));
            assert!(succeeded(vb_unlock(vb0.as_ptr())));

            assert!(succeeded(vb_lock(vb1.as_ptr(), 0, 0, &mut p, 0)));
            std::ptr::copy_nonoverlapping(uvs.as_ptr() as *const u8, p as *mut u8, std::mem::size_of_val(&uvs));
            assert!(succeeded(vb_unlock(vb1.as_ptr())));

            assert!(succeeded(vb_lock(vb2.as_ptr(), 0, 0, &mut p, 0)));
            std::ptr::copy_nonoverlapping(colors.as_ptr() as *const u8, p as *mut u8, std::mem::size_of_val(&colors));
            assert!(succeeded(vb_unlock(vb2.as_ptr())));

            assert!(succeeded(ib_lock(ib_valid.as_ptr(), 0, 6, &mut p, 0)));
            std::ptr::copy_nonoverlapping(valid_idx.as_ptr() as *const u8, p as *mut u8, 6);
            assert!(succeeded(ib_unlock(ib_valid.as_ptr())));

            let oob_idx: [u16; 3] = [0, 1, 999];
            assert!(succeeded(ib_lock(ib_oob.as_ptr(), 0, 6, &mut p, 0)));
            std::ptr::copy_nonoverlapping(oob_idx.as_ptr() as *const u8, p as *mut u8, 6);
            assert!(succeeded(ib_unlock(ib_oob.as_ptr())));
        }

        let decl_3stream_elems = [
            D3DVERTEXELEMENT9 { stream: 0, offset: 0, type_: D3DDECLTYPE_FLOAT4, method: D3DDECLMETHOD_DEFAULT, usage: D3DDECLUSAGE_POSITION, usage_index: 0 },
            D3DVERTEXELEMENT9 { stream: 1, offset: 0, type_: D3DDECLTYPE_FLOAT2, method: D3DDECLMETHOD_DEFAULT, usage: D3DDECLUSAGE_TEXCOORD, usage_index: 0 },
            D3DVERTEXELEMENT9 { stream: 2, offset: 0, type_: D3DDECLTYPE_UBYTE4N, method: D3DDECLMETHOD_DEFAULT, usage: D3DDECLUSAGE_COLOR, usage_index: 0 },
            D3DDECL_END,
        ];
        let decl_pos_only_elems = [
            D3DVERTEXELEMENT9 { stream: 0, offset: 0, type_: D3DDECLTYPE_FLOAT4, method: D3DDECLMETHOD_DEFAULT, usage: D3DDECLUSAGE_POSITION, usage_index: 0 },
            D3DDECL_END,
        ];
        let mut decl_3stream: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
        let mut decl_pos_only: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_declaration(d, decl_3stream_elems.as_ptr(), decl_3stream.out_ptr())));
        assert!(succeeded(dev_create_vertex_declaration(d, decl_pos_only_elems.as_ptr(), decl_pos_only.out_ptr())));

        assert!(succeeded(dev_set_vertex_declaration(d, decl_3stream.as_ptr())));
        assert!(succeeded(dev_set_stream_source(d, 0, vb0.as_ptr(), 0, 16)));
        assert!(succeeded(dev_set_stream_source(d, 1, vb1.as_ptr(), 0, 8)));
        assert!(succeeded(dev_set_stream_source(d, 2, vb2.as_ptr(), 0, 4)));
        assert!(succeeded(dev_set_indices(d, ib_valid.as_ptr())));

        for _ in 0..prototype_rtx::policy::static_ffp_policy::STATIC_BUFFER_MIN_STABLE_FRAMES {
            prototype_rtx::bridge::vertex_range_guard::vertex_range_guard_frame();
        }
        let insp_stable = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert!(
            !insp_stable.any_buffer_dynamic && insp_stable.ib_range_verified,
            "3-stream static mesh must pass after stability window"
        );

        // 1. Re-locking a previously stable/drawn MANAGED VB must immediately AND PERMANENTLY
        //    exclude it from StaticFfpBypass so in-place mutated buffers never re-enter Remix merged BLAS!
        {
            let mut p: *mut c_void = std::ptr::null_mut();
            assert!(succeeded(vb_lock(vb0.as_ptr(), 0, 16, &mut p, 0)));
            assert!(succeeded(vb_unlock(vb0.as_ptr())));
        }
        let insp_rewrite = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert!(
            insp_rewrite.any_buffer_mutated
                && insp_rewrite.any_buffer_dynamic
                && !insp_rewrite.ib_range_verified,
            "Rewritten MANAGED VB must immediately flag any_buffer_mutated and reject StaticFfpBypass"
        );
        for _ in 0..(prototype_rtx::policy::static_ffp_policy::STATIC_BUFFER_MIN_STABLE_FRAMES * 2) {
            prototype_rtx::bridge::vertex_range_guard::vertex_range_guard_frame();
        }
        let insp_still_mutated =
            inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert!(
            insp_still_mutated.any_buffer_mutated
                && insp_still_mutated.any_buffer_dynamic
                && !insp_still_mutated.ib_range_verified,
            "Rewritten MANAGED VB must stay PERMANENTLY excluded from StaticFfpBypass even after 2x stability window"
        );

        // Bind a fresh never-rewritten static MANAGED VB0 for the remaining checks in this test.
        let mut vb0_fresh: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_buffer(
            d, std::mem::size_of_val(&verts) as u32, D3DUSAGE_WRITEONLY, 0, D3DPOOL_MANAGED,
            vb0_fresh.out_ptr(), std::ptr::null_mut()
        )));
        {
            let mut p: *mut c_void = std::ptr::null_mut();
            assert!(succeeded(vb_lock(vb0_fresh.as_ptr(), 0, 0, &mut p, 0)));
            std::ptr::copy_nonoverlapping(verts.as_ptr() as *const u8, p as *mut u8, std::mem::size_of_val(&verts));
            assert!(succeeded(vb_unlock(vb0_fresh.as_ptr())));
        }
        for _ in 0..prototype_rtx::policy::static_ffp_policy::STATIC_BUFFER_MIN_STABLE_FRAMES {
            prototype_rtx::bridge::vertex_range_guard::vertex_range_guard_frame();
        }
        assert!(succeeded(dev_set_stream_source(d, 0, vb0_fresh.as_ptr(), 0, 16)));
        let insp_fresh_ok =
            inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert!(
            !insp_fresh_ok.any_buffer_mutated
                && !insp_fresh_ok.any_buffer_dynamic
                && insp_fresh_ok.ib_range_verified
        );

        // 2. Unbinding COLOR0 stream 2 must reject StaticFfpBypass as UnsupportedDecl (invalid_stream_layout, NOT dyn)!
        assert!(succeeded(dev_set_stream_source(d, 2, std::ptr::null_mut(), 0, 0)));
        let insp_unbound_s2 =
            inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert!(
            insp_unbound_s2.invalid_stream_layout && !insp_unbound_s2.any_buffer_dynamic,
            "Unbound COLOR0 stream 2 must flag invalid_stream_layout (decl), not dyn"
        );
        assert!(succeeded(dev_set_stream_source(d, 2, vb2.as_ptr(), 0, 4)));
        let insp_rebound = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert!(!insp_rebound.any_buffer_dynamic && insp_rebound.ib_range_verified);

        // 3. Unwritten post-hook IB (has_minmax == false) must reject StaticFfpBypass!
        assert!(succeeded(dev_set_indices(d, ib_unwritten.as_ptr())));
        let insp_unwritten = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert!(
            !insp_unwritten.ib_range_verified,
            "Unverified IB without has_minmax must reject StaticFfpBypass"
        );

        // 4. Pre-hook unregistered IBs (both readable and WRITEONLY) MUST be strictly rejected
        //    from StaticFfpBypass as UnverifiedRange (`unv`) and stay on the VS path!
        assert!(succeeded(dev_set_indices(d, ib_pre_readable.as_ptr())));
        let insp_pre_read = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert!(
            insp_pre_read.unregistered_buffer && !insp_pre_read.ib_range_verified,
            "Unregistered pre-hook readable MANAGED IB must reject StaticFfpBypass as unregistered (unv)"
        );
        assert!(succeeded(dev_set_indices(d, ib_pre_writeonly.as_ptr())));
        let insp_pre_wo = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert!(
            insp_pre_wo.unregistered_buffer && !insp_pre_wo.ib_range_verified,
            "Unregistered pre-hook WRITEONLY MANAGED IB must reject StaticFfpBypass as unregistered (unv)"
        );

        // 5. Dynamic IB LRU mirror eviction (> 4 MiB total across 3 x 2 MiB dynamic IBs):
        //    Without LRU eviction, the 3rd dynamic IB would never get a CPU mirror and could not be sanitized!
        const TWO_MIB: u32 = 2 * 1024 * 1024;
        let mut dyn_ib1: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
        let mut dyn_ib2: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
        let mut dyn_ib3: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
        assert!(succeeded(dev_create_index_buffer(
            d, TWO_MIB, D3DUSAGE_DYNAMIC | D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_DEFAULT,
            dyn_ib1.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_index_buffer(
            d, TWO_MIB, D3DUSAGE_DYNAMIC | D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_DEFAULT,
            dyn_ib2.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_index_buffer(
            d, TWO_MIB, D3DUSAGE_DYNAMIC | D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_DEFAULT,
            dyn_ib3.out_ptr(), std::ptr::null_mut()
        )));
        let dyn_pair: [u16; 6] = [0, 1, 2, 0, 1, 999];
        for (ib_ref, data) in [
            (dyn_ib1.as_ptr(), &valid_idx[..]),
            (dyn_ib2.as_ptr(), &valid_idx[..]),
            (dyn_ib3.as_ptr(), &dyn_pair[..]),
        ] {
            let mut p: *mut c_void = std::ptr::null_mut();
            let bytes = (data.len() * 2) as u32;
            assert!(succeeded(ib_lock(ib_ref, 0, bytes, &mut p, D3DLOCK_DISCARD)));
            std::ptr::copy_nonoverlapping(data.as_ptr() as *const u8, p as *mut u8, bytes as usize);
            assert!(succeeded(ib_unlock(ib_ref)));
        }
        assert!(succeeded(dev_set_vertex_declaration(d, decl_pos_only.as_ptr())));
        assert!(succeeded(dev_set_indices(d, dyn_ib3.as_ptr())));
        {
            let (g, plan) = VertexRangeGuard::prepare_indexed(d, true, 10, 10, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 2);
            assert!(
                !plan.skip && plan.prim_count == 1 && g.has_temporary_override(),
                "3rd 2 MiB dynamic IB must evict LRU mirror and sanitize 1 OOB triangle; got skip={} prims={} override={}",
                plan.skip,
                plan.prim_count,
                g.has_temporary_override()
            );
            drop(g);
        }

        // 6. particle_query_replay must reject indexed draws with OOB IB indices when VertexRangeGuard is active,
        //    and replay valid draws cleanly through VertexRangeGuard!
        let mut vb_part: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_buffer(
            d, std::mem::size_of_val(&verts) as u32, D3DUSAGE_DYNAMIC | D3DUSAGE_WRITEONLY, 0,
            D3DPOOL_DEFAULT, vb_part.out_ptr(), std::ptr::null_mut()
        )));
        {
            let mut p: *mut c_void = std::ptr::null_mut();
            assert!(succeeded(vb_lock(vb_part.as_ptr(), 0, 0, &mut p, D3DLOCK_DISCARD)));
            std::ptr::copy_nonoverlapping(verts.as_ptr() as *const u8, p as *mut u8, std::mem::size_of_val(&verts));
            assert!(succeeded(vb_unlock(vb_part.as_ptr())));
        }
        assert!(succeeded(dev_set_stream_source(d, 0, vb_part.as_ptr(), 0, 16)));
        let mut query: ComRef<IDirect3DQuery9> = ComRef::null();
        assert!(succeeded(dev_create_query(d, D3DQUERYTYPE_OCCLUSION, query.out_ptr())));
        assert!(succeeded(dev_begin_scene(d)));
        assert!(succeeded(query_issue(query.as_ptr(), D3DISSUE_BEGIN)));
        assert!(succeeded(dev_set_indices(d, ib_oob.as_ptr())));
        assert!(
            !queue_particle_query_replay(d, D3DPT_TRIANGLELIST, true, 0, 0, 3, 0, 1),
            "OOB IB indices must be rejected before queueing into particle_query_replay"
        );
        assert!(succeeded(dev_set_indices(d, ib_valid.as_ptr())));
        assert!(
            queue_particle_query_replay(d, D3DPT_TRIANGLELIST, true, 0, 0, 3, 0, 1),
            "Valid IB indices must queue cleanly into particle_query_replay"
        );
        assert!(succeeded(query_issue(query.as_ptr(), D3DISSUE_END)));
        assert!(succeeded(dev_end_scene(d)));
        let rstats = get_particle_query_replay_stats();
        assert_eq!(rstats.queued, 1);
        assert_eq!(rstats.replayed, 1);
        assert_eq!(rstats.failed, 0);

        // Clean release + Device::Reset verification.
        dev_set_indices(d, std::ptr::null_mut());
        dev_set_stream_source(d, 0, std::ptr::null_mut(), 0, 0);
        dev_set_stream_source(d, 1, std::ptr::null_mut(), 0, 0);
        dev_set_stream_source(d, 2, std::ptr::null_mut(), 0, 0);
        dev_set_vertex_declaration(d, std::ptr::null_mut());
        query.reset();
        vb_part.reset();
        dyn_ib1.reset();
        dyn_ib2.reset();
        dyn_ib3.reset();
        ib_pre_readable.reset();
        ib_pre_writeonly.reset();
        ib_valid.reset();
        ib_unwritten.reset();
        ib_oob.reset();
        vb0_fresh.reset();
        vb0.reset();
        vb1.reset();
        vb2.reset();
        decl_3stream.reset();
        decl_pos_only.reset();
        reset_particle_query_replay();
        reset_vertex_range_guard();
        assert!(succeeded(dev_reset(d, &mut pp)), "Device::Reset must succeed cleanly after stability test");

        shutdown_vertex_range_guard();
        shutdown_particle_query_replay();
        shutdown_submission_diagnostics();
        shutdown_particle_probe();
    }
}

#[test]
fn v60_blas_pagefault_offset_partial_lock_and_pinning_reset_device() {
    use prototype_rtx::bridge::vertex_range_guard::{
        inspect_bound_geometry_for_static_ffp, vertex_range_guard_frame,
    };
    use prototype_rtx::bridge::vram_guard::{
        flush_all_pinned_game_buffers, pinned_game_buffer_stats, pump_deferred_releases,
        pump_pinned_game_buffers,
    };
    use prototype_rtx::policy::buffer_keepalive_policy::GAME_BUFFER_KEEPALIVE_FRAMES;
    use prototype_rtx::policy::static_ffp_policy::STATIC_BUFFER_MIN_STABLE_FRAMES;

    set_log_to_stdout(true);
    ensure_minhook();

    let win = HiddenWindow::create("PrototypeV60BlasPageFaultTest", 64, 64);
    unsafe {
        let (_api, device, mut pp) = create_device(win.0, 64, 64, D3DFMT_A8R8G8B8, 0, true);
        let d = device.as_ptr();
        assert!(initialize_vertex_range_guard(d));
        set_vertex_range_guard_enabled(true);
        flush_all_pinned_game_buffers();

        // 1. Create test VBs and IBs:
        //    - vb_pos: 4 vertices * 16 bytes = 64 bytes (for offset testing & valid triangle).
        //    - vb_trunc: 80 bytes with stride=32 and FLOAT3 at offset 0 (2*32+12=76 <= 80, but 3*32=96 > 80).
        //    - vb_default: D3DPOOL_DEFAULT dynamic VB to verify active keep-alive pinning across Device::Reset.
        //    - ib_partial: 12-byte readable MANAGED IB populated via two partial Lock(6,6) and Lock(0,6) calls.
        //      Previously, partial Lock(0,6) falsely set has_minmax=true with (0,2), poisoning FAST_PASS
        //      so triangle 1's OOB index 999 slipped straight into DXVK-Remix buildBLAS!
        //    - ib_valid: 6-byte MANAGED IB ([0, 1, 2]).
        let mut vb_pos: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        let mut vb_trunc: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        let mut vb_default: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        let mut ib_partial: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
        let mut ib_valid: ComRef<IDirect3DIndexBuffer9> = ComRef::null();

        let verts4: [[f32; 4]; 4] = [
            [-0.5, -0.5, 0.5, 1.0],
            [0.5, -0.5, 0.5, 1.0],
            [0.0, 0.5, 0.5, 1.0],
            [0.2, 0.2, 0.5, 1.0],
        ];
        assert!(succeeded(dev_create_vertex_buffer(
            d, std::mem::size_of_val(&verts4) as u32, D3DUSAGE_WRITEONLY, 0, D3DPOOL_MANAGED,
            vb_pos.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_vertex_buffer(
            d, 80, D3DUSAGE_WRITEONLY, 0, D3DPOOL_MANAGED,
            vb_trunc.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_vertex_buffer(
            d, std::mem::size_of_val(&verts4) as u32, D3DUSAGE_DYNAMIC | D3DUSAGE_WRITEONLY, 0,
            D3DPOOL_DEFAULT, vb_default.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_index_buffer(
            d, 12, 0, D3DFMT_INDEX16, D3DPOOL_MANAGED, ib_partial.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_index_buffer(
            d, 6, D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_MANAGED,
            ib_valid.out_ptr(), std::ptr::null_mut()
        )));

        {
            let mut p: *mut c_void = std::ptr::null_mut();
            assert!(succeeded(vb_lock(vb_pos.as_ptr(), 0, 0, &mut p, 0)));
            std::ptr::copy_nonoverlapping(verts4.as_ptr() as *const u8, p as *mut u8, std::mem::size_of_val(&verts4));
            assert!(succeeded(vb_unlock(vb_pos.as_ptr())));

            assert!(succeeded(vb_lock(vb_trunc.as_ptr(), 0, 0, &mut p, 0)));
            std::ptr::write_bytes(p as *mut u8, 0, 80);
            assert!(succeeded(vb_unlock(vb_trunc.as_ptr())));

            assert!(succeeded(vb_lock(vb_default.as_ptr(), 0, 0, &mut p, D3DLOCK_DISCARD)));
            std::ptr::copy_nonoverlapping(verts4.as_ptr() as *const u8, p as *mut u8, std::mem::size_of_val(&verts4));
            assert!(succeeded(vb_unlock(vb_default.as_ptr())));

            let tri_ok: [u16; 3] = [0, 1, 2];
            let tri_oob: [u16; 3] = [0, 1, 999];
            assert!(succeeded(ib_lock(ib_valid.as_ptr(), 0, 6, &mut p, 0)));
            std::ptr::copy_nonoverlapping(tri_ok.as_ptr() as *const u8, p as *mut u8, 6);
            assert!(succeeded(ib_unlock(ib_valid.as_ptr())));

            // Partial write triangle 1 (OOB), then partial write triangle 0 (valid).
            assert!(succeeded(ib_lock(ib_partial.as_ptr(), 6, 6, &mut p, 0)));
            std::ptr::copy_nonoverlapping(tri_oob.as_ptr() as *const u8, p as *mut u8, 6);
            assert!(succeeded(ib_unlock(ib_partial.as_ptr())));

            assert!(succeeded(ib_lock(ib_partial.as_ptr(), 0, 6, &mut p, 0)));
            std::ptr::copy_nonoverlapping(tri_ok.as_ptr() as *const u8, p as *mut u8, 6);
            assert!(succeeded(ib_unlock(ib_partial.as_ptr())));
        }

        let decl_compact = [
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
                offset: 0,
                type_: D3DDECLTYPE_FLOAT2,
                method: D3DDECLMETHOD_DEFAULT,
                usage: D3DDECLUSAGE_TEXCOORD,
                usage_index: 0,
            },
            D3DDECL_END,
        ];
        let mut decl: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_declaration(d, decl_compact.as_ptr(), decl.out_ptr())));

        assert!(succeeded(dev_set_vertex_declaration(d, decl.as_ptr())));
        assert!(succeeded(dev_set_stream_source(d, 0, vb_pos.as_ptr(), 0, 16)));
        assert!(succeeded(dev_set_indices(d, ib_valid.as_ptr())));

        for _ in 0..STATIC_BUFFER_MIN_STABLE_FRAMES {
            vertex_range_guard_frame();
        }

        // Baseline valid draw passes AND produces a sanitized clean FFP declaration.
        let insp_ok = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 4, 0, 1, 0);
        assert!(
            !insp_ok.any_buffer_dynamic
                && !insp_ok.any_stream_offset_nonzero
                && insp_ok.ib_range_verified
                && !insp_ok.clean_ffp_decl.is_null()
        );

        // Declared NumVertices exceeding vb_size (5 * 16 = 80 > 64) must fail StaticFfpBypass!
        let insp_decl_oob = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 5, 0, 1, 0);
        assert!(
            !insp_decl_oob.ib_range_verified && insp_decl_oob.clean_ffp_decl.is_null(),
            "Declared NumVertices overflowing vb_size must fail StaticFfpBypass"
        );

        // Shader declaration containing TANGENT (usage=6) on stream 0 + BINORMAL (usage=7) on
        // UNBOUND stream 2 must synthesize a clean FFP decl stripped of TANGENT/BINORMAL so
        // Vulkan Input Assembly never reads unbound stream 2!
        let decl_with_tangent_elems = [
            D3DVERTEXELEMENT9 { stream: 0, offset: 0, type_: D3DDECLTYPE_FLOAT3, method: D3DDECLMETHOD_DEFAULT, usage: D3DDECLUSAGE_POSITION, usage_index: 0 },
            D3DVERTEXELEMENT9 { stream: 0, offset: 0, type_: D3DDECLTYPE_FLOAT2, method: D3DDECLMETHOD_DEFAULT, usage: D3DDECLUSAGE_TEXCOORD, usage_index: 0 },
            D3DVERTEXELEMENT9 { stream: 0, offset: 0, type_: D3DDECLTYPE_FLOAT4, method: D3DDECLMETHOD_DEFAULT, usage: 6, usage_index: 0 }, // TANGENT
            D3DVERTEXELEMENT9 { stream: 2, offset: 0, type_: D3DDECLTYPE_FLOAT3, method: D3DDECLMETHOD_DEFAULT, usage: 7, usage_index: 0 }, // BINORMAL on unbound stream 2
            D3DDECL_END,
        ];
        let mut decl_tangent: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_declaration(d, decl_with_tangent_elems.as_ptr(), decl_tangent.out_ptr())));
        assert!(succeeded(dev_set_vertex_declaration(d, decl_tangent.as_ptr())));
        let insp_clean = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 4, 0, 1, 0);
        assert!(
            !insp_clean.any_buffer_dynamic
                && insp_clean.ib_range_verified
                && !insp_clean.clean_ffp_decl.is_null(),
            "Stripped TANGENT/BINORMAL on unbound stream 2 must synthesize clean FFP decl"
        );
        let mut clean_readback = [D3DVERTEXELEMENT9::default(); MAXD3DDECLLENGTH + 1];
        let mut clean_count = clean_readback.len() as u32;
        assert!(succeeded(vdecl_get_declaration(insp_clean.clean_ffp_decl, clean_readback.as_mut_ptr(), &mut clean_count)));
        // Clean decl has ONLY POSITION0, TEXCOORD0, D3DDECL_END (3 elements; TANGENT/BINORMAL stripped!).
        assert_eq!(clean_count, 3);
        assert_eq!(clean_readback[0].usage, D3DDECLUSAGE_POSITION);
        assert_eq!(clean_readback[1].usage, D3DDECLUSAGE_TEXCOORD);
        assert!(succeeded(dev_set_vertex_declaration(d, decl.as_ptr())));

        // Nonzero BaseVertexIndex (positive or negative) must NOT verify for direct FFP BLAS submission.
        let insp_bv = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 1, 0, 3, 0, 1, 0);
        assert!(!insp_bv.ib_range_verified, "BaseVertexIndex != 0 must not verify for FFP BLAS");
        let insp_bv_neg = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, -1, 0, 3, 0, 1, 0);
        assert!(!insp_bv_neg.ib_range_verified, "BaseVertexIndex < 0 must not verify for FFP BLAS");

        // Nonzero SetStreamSource offsetInBytes must set any_stream_offset_nonzero and reject FFP.
        assert!(succeeded(dev_set_stream_source(d, 0, vb_pos.as_ptr(), 16, 16)));
        let insp_off = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert!(
            insp_off.any_stream_offset_nonzero && !insp_off.ib_range_verified,
            "Nonzero stream offsetInBytes must be flagged and rejected for FFP BLAS"
        );

        // Truncated last-vertex stride (vb_trunc = 80 B, stride = 32 B, max_idx = 2 -> 96 B > 80 B)
        // must fail strict FFP BLAS verification even though FLOAT3 ends at 76 B <= 80 B.
        assert!(succeeded(dev_set_stream_source(d, 0, vb_trunc.as_ptr(), 0, 32)));
        let insp_trunc = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert!(
            !insp_trunc.ib_range_verified,
            "Truncated last-vertex stride must fail strict FFP BLAS bounds check"
        );

        // 2. Partial IB Lock regression test:
        //    Bind vb_pos (4 verts) + ib_partial (tri 0 = [0,1,2], tri 1 = [0,1,999]).
        assert!(succeeded(dev_set_stream_source(d, 0, vb_pos.as_ptr(), 0, 16)));
        assert!(succeeded(dev_set_indices(d, ib_partial.as_ptr())));
        let insp_part_oob = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 4, 3, 1, 0);
        assert!(
            !insp_part_oob.ib_range_verified,
            "Partial IB Lock must NOT poison has_minmax; triangle 1 (idx 999) must fail FFP check"
        );
        {
            let (g, plan) = VertexRangeGuard::prepare_indexed(
                d, true, 1, 1, D3DPT_TRIANGLELIST, 0, 0, 4, 3, 1,
            );
            assert!(
                plan.skip || g.has_temporary_override(),
                "Partial IB Lock must NOT poison FAST_PASS; OOB triangle 1 must be skipped/sanitized"
            );
            drop(g);
        }

        // 2b. Transition cooldown + global 1/frame heavy-texture budget verification:
        {
            use prototype_rtx::bridge::vram_guard::{
                clear_transition_cooldown_for_test, is_transition_cooldown_active,
                tick_transition_cooldown, trigger_transition_cooldown,
                try_acquire_heavy_texture_budget,
            };
            use prototype_rtx::policy::static_ffp_policy::STATIC_FFP_COOLDOWN_FRAMES;
            clear_transition_cooldown_for_test();
            trigger_transition_cooldown(STATIC_FFP_COOLDOWN_FRAMES);
            assert!(is_transition_cooldown_active());
            assert!(!try_acquire_heavy_texture_budget(100));
            // Non-world frames keep cooldown armed; 5 world frames clear it.
            tick_transition_cooldown(false);
            assert!(is_transition_cooldown_active());
            for _ in 0..(STATIC_FFP_COOLDOWN_FRAMES - 1) {
                tick_transition_cooldown(true);
                assert!(is_transition_cooldown_active());
                assert!(!try_acquire_heavy_texture_budget(101));
            }
            tick_transition_cooldown(true);
            assert!(!is_transition_cooldown_active());
            // Once cooled down, strictly 1 heavy texture op per frame globally!
            assert!(try_acquire_heavy_texture_budget(102));
            assert!(!try_acquire_heavy_texture_budget(102));
            assert!(try_acquire_heavy_texture_budget(103));
            clear_transition_cooldown_for_test();
        }
        decl_tangent.reset();

        // 3. Active game VB/IB keep-alive pinning + clean Device::Reset with D3DPOOL_DEFAULT VB:
        flush_all_pinned_game_buffers();
        assert_eq!(pinned_game_buffer_stats().count, 0);
        assert!(succeeded(dev_set_stream_source(d, 0, vb_default.as_ptr(), 0, 16)));
        assert!(succeeded(dev_set_indices(d, ib_valid.as_ptr())));
        let pin_frame = 500u32;
        pump_deferred_releases(pin_frame);
        {
            let (g, plan) = VertexRangeGuard::prepare_indexed(
                d, true, 1, 1, D3DPT_TRIANGLELIST, 0, 0, 4, 0, 1,
            );
            assert!(!plan.skip && g.is_exact_verified());
            drop(g);
        }
        assert!(
            pinned_game_buffer_stats().count >= 2,
            "Active draw must pin both D3DPOOL_DEFAULT VB and MANAGED IB, got {}",
            pinned_game_buffer_stats().count
        );
        // After 5 frames (< GAME_BUFFER_KEEPALIVE_FRAMES = 6), both must still be pinned.
        assert_eq!(pump_pinned_game_buffers(pin_frame + GAME_BUFFER_KEEPALIVE_FRAMES - 1), 0);
        assert!(pinned_game_buffer_stats().count >= 2);
        // At +6 frames, both expire cleanly.
        assert!(pump_pinned_game_buffers(pin_frame + GAME_BUFFER_KEEPALIVE_FRAMES) >= 2);
        assert_eq!(pinned_game_buffer_stats().count, 0);

        // Re-pin on a new frame, then DROP our own ComRef to `vb_default` (D3DPOOL_DEFAULT!) and
        // `ib_valid` while pinned — proving `reset_vertex_range_guard()` flushes 100% of pins so
        // `IDirect3DDevice9::Reset()` succeeds with zero leaked DEFAULT-pool references!
        let pin_frame_2 = pin_frame + 10;
        pump_deferred_releases(pin_frame_2);
        {
            let (g, plan) = VertexRangeGuard::prepare_indexed(
                d, true, 1, 2, D3DPT_TRIANGLELIST, 0, 0, 4, 0, 1,
            );
            assert!(!plan.skip);
            drop(g);
        }
        assert!(pinned_game_buffer_stats().count >= 2);

        dev_set_indices(d, std::ptr::null_mut());
        dev_set_stream_source(d, 0, std::ptr::null_mut(), 0, 0);
        dev_set_vertex_declaration(d, std::ptr::null_mut());
        vb_default.reset();
        ib_valid.reset();
        ib_partial.reset();
        vb_pos.reset();
        vb_trunc.reset();
        decl.reset();
        // `vb_default` is STILL held alive exclusively by our pin until `reset_vertex_range_guard()`.
        assert!(pinned_game_buffer_stats().count >= 2);
        reset_vertex_range_guard();
        assert_eq!(pinned_game_buffer_stats().count, 0);
        assert!(
            succeeded(dev_reset(d, &mut pp)),
            "Device::Reset must succeed cleanly after flushing pinned D3DPOOL_DEFAULT game VBs"
        );

        shutdown_vertex_range_guard();
    }
}

#[test]
fn v60_permanent_lock_exclusion_slice_reject_and_counters_device() {
    use prototype_rtx::bridge::vertex_range_guard::{
        inspect_bound_geometry_for_static_ffp, vertex_range_guard_frame,
    };
    use prototype_rtx::policy::static_ffp_policy::{
        evaluate_static_ffp_candidate, StaticFfpCandidate, StaticFfpReject,
        STATIC_BUFFER_MIN_STABLE_FRAMES,
    };

    set_log_to_stdout(true);
    ensure_minhook();

    let win = HiddenWindow::create("PrototypeV60PermanentLockTest", 64, 64);
    unsafe {
        let (_api, device, mut pp) = create_device(win.0, 64, 64, D3DFMT_A8R8G8B8, 0, true);
        let d = device.as_ptr();
        assert!(initialize_particle_probe(d));
        assert!(initialize_submission_diagnostics(d));
        assert!(initialize_particle_query_replay(d));
        assert!(initialize_vertex_range_guard(d));
        set_vertex_range_guard_enabled(true);

        // 6 vertices (stride 16B = 96B) so we can test:
        // - valid shared-VB multi-submesh IB (tri0=[0,1,2], tri1=[3,4,5]; global_max=5 < 6) -> PASS
        // - shared IB with OOB index beyond vb_size/stride (tri0=[0,1,2], tri1=[0,1,99]) -> slicePass ONLY, REJECT StaticFfpBypass!
        // - in-place VB::Lock/Unlock on readable usage=0 MANAGED VB -> permanent MutatedBuffer exclusion
        // - in-place IB::Lock/Unlock on drawn MANAGED IB -> permanent MutatedBuffer exclusion
        // - unbound stream & non-4-byte-aligned stride -> UnsupportedDecl (decl), NOT DynamicBuffer!
        let verts6: [[f32; 4]; 6] = [
            [-0.5, -0.5, 0.5, 1.0],
            [0.5, -0.5, 0.5, 1.0],
            [0.0, 0.5, 0.5, 1.0],
            [-0.4, -0.4, 0.5, 1.0],
            [0.4, -0.4, 0.5, 1.0],
            [0.0, 0.4, 0.5, 1.0],
        ];
        let mut vb_rw: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        let mut vb_static: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        let mut ib_shared_valid: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
        let mut ib_slice_oob: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
        let mut ib_mutated: ComRef<IDirect3DIndexBuffer9> = ComRef::null();

        assert!(succeeded(dev_create_vertex_buffer(
            d, std::mem::size_of_val(&verts6) as u32, 0, 0, D3DPOOL_MANAGED,
            vb_rw.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_vertex_buffer(
            d, std::mem::size_of_val(&verts6) as u32, D3DUSAGE_WRITEONLY, 0, D3DPOOL_MANAGED,
            vb_static.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_index_buffer(
            d, 12, D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_MANAGED,
            ib_shared_valid.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_index_buffer(
            d, 12, D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_MANAGED,
            ib_slice_oob.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_index_buffer(
            d, 6, 0, D3DFMT_INDEX16, D3DPOOL_MANAGED,
            ib_mutated.out_ptr(), std::ptr::null_mut()
        )));

        {
            let mut p: *mut c_void = std::ptr::null_mut();
            for vb_ptr in [vb_rw.as_ptr(), vb_static.as_ptr()] {
                assert!(succeeded(vb_lock(vb_ptr, 0, 0, &mut p, 0)));
                std::ptr::copy_nonoverlapping(
                    verts6.as_ptr() as *const u8,
                    p as *mut u8,
                    std::mem::size_of_val(&verts6),
                );
                assert!(succeeded(vb_unlock(vb_ptr)));
            }
            let valid_shared: [u16; 6] = [0, 1, 2, 3, 4, 5];
            assert!(succeeded(ib_lock(ib_shared_valid.as_ptr(), 0, 12, &mut p, 0)));
            std::ptr::copy_nonoverlapping(valid_shared.as_ptr() as *const u8, p as *mut u8, 12);
            assert!(succeeded(ib_unlock(ib_shared_valid.as_ptr())));

            let oob_shared: [u16; 6] = [0, 1, 2, 0, 1, 99];
            assert!(succeeded(ib_lock(ib_slice_oob.as_ptr(), 0, 12, &mut p, 0)));
            std::ptr::copy_nonoverlapping(oob_shared.as_ptr() as *const u8, p as *mut u8, 12);
            assert!(succeeded(ib_unlock(ib_slice_oob.as_ptr())));

            let tri0: [u16; 3] = [0, 1, 2];
            assert!(succeeded(ib_lock(ib_mutated.as_ptr(), 0, 6, &mut p, 0)));
            std::ptr::copy_nonoverlapping(tri0.as_ptr() as *const u8, p as *mut u8, 6);
            assert!(succeeded(ib_unlock(ib_mutated.as_ptr())));
        }

        let decl_elems = [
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
                offset: 0,
                type_: D3DDECLTYPE_FLOAT2,
                method: D3DDECLMETHOD_DEFAULT,
                usage: D3DDECLUSAGE_TEXCOORD,
                usage_index: 0,
            },
            D3DDECL_END,
        ];
        let mut decl: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_declaration(
            d,
            decl_elems.as_ptr(),
            decl.out_ptr()
        )));

        assert!(succeeded(dev_set_vertex_declaration(d, decl.as_ptr())));
        assert!(succeeded(dev_set_stream_source(d, 0, vb_rw.as_ptr(), 0, 16)));
        assert!(succeeded(dev_set_indices(d, ib_mutated.as_ptr())));

        for _ in 0..STATIC_BUFFER_MIN_STABLE_FRAMES {
            vertex_range_guard_frame();
        }

        let eval_insp = |insp: prototype_rtx::bridge::vertex_range_guard::StaticFfpGeometryInspection| {
            let cand = StaticFfpCandidate {
                bypass_enabled: true,
                in_cooldown: false,
                world: true,
                capturing: false,
                indexed: true,
                user_memory: false,
                special_pass: false,
                sky_or_backdrop: false,
                non_scene_camera: false,
                sky_depth_state: false,
                non_2d_texture: false,
                vs_hash: 0x1111_2222,
                has_world_and_wvp: true,
                alpha_blend_enabled: false,
                texcoord_index: 0,
                decl: insp.decl,
                invalid_stream_layout: insp.invalid_stream_layout,
                prim_type: D3DPT_TRIANGLELIST,
                base_vertex: 0,
                any_stream_offset_nonzero: insp.any_stream_offset_nonzero,
                ib_range_verified: insp.ib_range_verified && !insp.clean_ffp_decl.is_null(),
                any_buffer_mutated: insp.any_buffer_mutated,
                any_buffer_dynamic: insp.any_buffer_dynamic,
            };
            evaluate_static_ffp_candidate(&cand, &[])
        };

        // 1. Baseline stable readable MANAGED VB (usage=0) + IB passes StaticFfpBypass.
        let insp_ok = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert_eq!(eval_insp(insp_ok), StaticFfpReject::None);

        // 2. In-place Lock/Unlock on usage=0 MANAGED VB permanently taints it (MutatedBuffer forever).
        {
            let mut p: *mut c_void = std::ptr::null_mut();
            assert!(succeeded(vb_lock(vb_rw.as_ptr(), 0, 16, &mut p, 0)));
            assert!(succeeded(vb_unlock(vb_rw.as_ptr())));
        }
        let insp_vb_mut = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert_eq!(eval_insp(insp_vb_mut), StaticFfpReject::MutatedBuffer);
        for _ in 0..(STATIC_BUFFER_MIN_STABLE_FRAMES * 2) {
            vertex_range_guard_frame();
        }
        let insp_vb_mut_later =
            inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert_eq!(
            eval_insp(insp_vb_mut_later),
            StaticFfpReject::MutatedBuffer,
            "Mutated usage=0 MANAGED VB must stay permanently excluded even after 2x stability window"
        );

        // 3. Switch to clean static VB and mutate IB in-place -> permanently MutatedBuffer forever!
        assert!(succeeded(dev_set_stream_source(d, 0, vb_static.as_ptr(), 0, 16)));
        assert_eq!(
            eval_insp(inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0)),
            StaticFfpReject::None
        );
        {
            let mut p: *mut c_void = std::ptr::null_mut();
            let tri0: [u16; 3] = [0, 1, 2];
            assert!(succeeded(ib_lock(ib_mutated.as_ptr(), 0, 6, &mut p, 0)));
            std::ptr::copy_nonoverlapping(tri0.as_ptr() as *const u8, p as *mut u8, 6);
            assert!(succeeded(ib_unlock(ib_mutated.as_ptr())));
        }
        assert_eq!(
            eval_insp(inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0)),
            StaticFfpReject::MutatedBuffer
        );
        for _ in 0..(STATIC_BUFFER_MIN_STABLE_FRAMES * 2) {
            vertex_range_guard_frame();
        }
        assert_eq!(
            eval_insp(inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0)),
            StaticFfpReject::MutatedBuffer,
            "Mutated MANAGED IB must stay permanently excluded even after 2x stability window"
        );

        // 4. Shared IB with ALL indices in-bounds of bound VB (global_max=5 < 6) rendering sub-slice
        //    [0..3) MUST pass StaticFfpBypass; shared IB with an OOB index elsewhere (global_max=99 >= 6)
        //    MUST be rejected as UnverifiedRange (unv) AND flagged `used_slice_fallback()` on every call!
        assert!(succeeded(dev_set_indices(d, ib_shared_valid.as_ptr())));
        let insp_shared_ok =
            inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert_eq!(
            eval_insp(insp_shared_ok),
            StaticFfpReject::None,
            "Shared IB whose global_max fits bound VB must still pass StaticFfpBypass"
        );

        assert!(succeeded(dev_set_indices(d, ib_slice_oob.as_ptr())));
        let insp_slice_rej =
            inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert_eq!(
            eval_insp(insp_slice_rej),
            StaticFfpReject::UnverifiedRange,
            "Shared IB whose global_max overflows bound VB (slicePass) must be rejected from StaticFfpBypass as unv"
        );
        for _ in 0..3 {
            let (g, plan) = VertexRangeGuard::prepare_indexed(
                d, true, 1, 1, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1,
            );
            assert!(
                !plan.skip && g.used_slice_fallback(),
                "slicePass draw must report used_slice_fallback() deterministically on every call"
            );
            drop(g);
        }

        // 5. Misaligned stride (14 B) & unbound stream must classify as UnsupportedDecl (decl), NOT dyn!
        assert!(succeeded(dev_set_indices(d, ib_shared_valid.as_ptr())));
        assert!(succeeded(dev_set_stream_source(d, 0, vb_static.as_ptr(), 0, 14)));
        let insp_bad_stride =
            inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert_eq!(
            eval_insp(insp_bad_stride),
            StaticFfpReject::UnsupportedDecl,
            "Non-4-byte-aligned stride must map to UnsupportedDecl (decl), not DynamicBuffer"
        );
        assert!(succeeded(dev_set_stream_source(d, 0, std::ptr::null_mut(), 0, 0)));
        let insp_null_vb =
            inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert_eq!(
            eval_insp(insp_null_vb),
            StaticFfpReject::UnsupportedDecl,
            "Unbound active FFP stream must map to UnsupportedDecl (decl), not DynamicBuffer"
        );

        // Clean shutdown & Device::Reset verification.
        dev_set_indices(d, std::ptr::null_mut());
        dev_set_stream_source(d, 0, std::ptr::null_mut(), 0, 0);
        dev_set_vertex_declaration(d, std::ptr::null_mut());
        ib_shared_valid.reset();
        ib_slice_oob.reset();
        ib_mutated.reset();
        vb_rw.reset();
        vb_static.reset();
        decl.reset();
        reset_vertex_range_guard();
        assert!(
            succeeded(dev_reset(d, &mut pp)),
            "Device::Reset must succeed cleanly after permanent Lock exclusion test"
        );

        shutdown_vertex_range_guard();
        shutdown_particle_query_replay();
        shutdown_submission_diagnostics();
        shutdown_particle_probe();
    }
}

#[test]
fn v60_static_ffp_48frame_pinning_unregistered_and_default_lock_device() {
    use prototype_rtx::bridge::vertex_range_guard::{
        inspect_bound_geometry_for_static_ffp, vertex_range_guard_frame,
    };
    use prototype_rtx::bridge::vram_guard::{
        flush_all_pinned_game_buffers, pinned_game_buffer_last_static_ffp_frame,
        pinned_game_buffer_stats, pump_deferred_releases, pump_pinned_game_buffers,
    };
    use prototype_rtx::policy::buffer_keepalive_policy::STATIC_FFP_BUFFER_KEEPALIVE_FRAMES;
    use prototype_rtx::policy::static_ffp_policy::{
        evaluate_static_ffp_candidate, StaticFfpCandidate, StaticFfpReject,
        STATIC_BUFFER_MIN_STABLE_FRAMES,
    };

    set_log_to_stdout(true);
    ensure_minhook();

    let win = HiddenWindow::create("PrototypeV60Pin48MutUnvTest", 64, 64);
    unsafe {
        let (_api, device, mut pp) = create_device(win.0, 64, 64, D3DFMT_A8R8G8B8, 0, true);
        let d = device.as_ptr();

        // Create pre-hook unregistered MANAGED VB and IB BEFORE initializing VertexRangeGuard.
        let verts: [[f32; 4]; 3] = [
            [-0.5, -0.5, 0.5, 1.0],
            [0.5, -0.5, 0.5, 1.0],
            [0.0, 0.5, 0.5, 1.0],
        ];
        let uvs: [[f32; 2]; 3] = [[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]];
        let tri: [u16; 3] = [0, 1, 2];

        let mut vb_unreg: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        let mut ib_unreg: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_buffer(
            d, std::mem::size_of_val(&verts) as u32, 0, 0, D3DPOOL_MANAGED,
            vb_unreg.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_index_buffer(
            d, 6, 0, D3DFMT_INDEX16, D3DPOOL_MANAGED,
            ib_unreg.out_ptr(), std::ptr::null_mut()
        )));
        {
            let mut p: *mut c_void = std::ptr::null_mut();
            assert!(succeeded(vb_lock(vb_unreg.as_ptr(), 0, 0, &mut p, 0)));
            std::ptr::copy_nonoverlapping(verts.as_ptr() as *const u8, p as *mut u8, std::mem::size_of_val(&verts));
            assert!(succeeded(vb_unlock(vb_unreg.as_ptr())));

            assert!(succeeded(ib_lock(ib_unreg.as_ptr(), 0, 6, &mut p, 0)));
            std::ptr::copy_nonoverlapping(tri.as_ptr() as *const u8, p as *mut u8, 6);
            assert!(succeeded(ib_unlock(ib_unreg.as_ptr())));
        }

        assert!(initialize_particle_probe(d));
        assert!(initialize_submission_diagnostics(d));
        assert!(initialize_particle_query_replay(d));
        assert!(initialize_vertex_range_guard(d));
        set_vertex_range_guard_enabled(true);
        flush_all_pinned_game_buffers();

        // Create registered MANAGED 2-stream static mesh + D3DPOOL_DEFAULT usage=0 VB.
        let mut vb0_reg: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        let mut vb1_reg: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        let mut ib_reg: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
        let mut vb_default_u0: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_buffer(
            d, std::mem::size_of_val(&verts) as u32, D3DUSAGE_WRITEONLY, 0, D3DPOOL_MANAGED,
            vb0_reg.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_vertex_buffer(
            d, std::mem::size_of_val(&uvs) as u32, D3DUSAGE_WRITEONLY, 0, D3DPOOL_MANAGED,
            vb1_reg.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_index_buffer(
            d, 6, D3DUSAGE_WRITEONLY, D3DFMT_INDEX16, D3DPOOL_MANAGED,
            ib_reg.out_ptr(), std::ptr::null_mut()
        )));
        assert!(succeeded(dev_create_vertex_buffer(
            d, std::mem::size_of_val(&verts) as u32, 0, 0, D3DPOOL_DEFAULT,
            vb_default_u0.out_ptr(), std::ptr::null_mut()
        )));
        {
            let mut p: *mut c_void = std::ptr::null_mut();
            assert!(succeeded(vb_lock(vb0_reg.as_ptr(), 0, 0, &mut p, 0)));
            std::ptr::copy_nonoverlapping(verts.as_ptr() as *const u8, p as *mut u8, std::mem::size_of_val(&verts));
            assert!(succeeded(vb_unlock(vb0_reg.as_ptr())));

            assert!(succeeded(vb_lock(vb1_reg.as_ptr(), 0, 0, &mut p, 0)));
            std::ptr::copy_nonoverlapping(uvs.as_ptr() as *const u8, p as *mut u8, std::mem::size_of_val(&uvs));
            assert!(succeeded(vb_unlock(vb1_reg.as_ptr())));

            assert!(succeeded(ib_lock(ib_reg.as_ptr(), 0, 6, &mut p, 0)));
            std::ptr::copy_nonoverlapping(tri.as_ptr() as *const u8, p as *mut u8, 6);
            assert!(succeeded(ib_unlock(ib_reg.as_ptr())));

            assert!(succeeded(vb_lock(vb_default_u0.as_ptr(), 0, 0, &mut p, 0)));
            std::ptr::copy_nonoverlapping(verts.as_ptr() as *const u8, p as *mut u8, std::mem::size_of_val(&verts));
            assert!(succeeded(vb_unlock(vb_default_u0.as_ptr())));
        }

        let decl_elems = [
            D3DVERTEXELEMENT9 {
                stream: 0,
                offset: 0,
                type_: D3DDECLTYPE_FLOAT4,
                method: D3DDECLMETHOD_DEFAULT,
                usage: D3DDECLUSAGE_POSITION,
                usage_index: 0,
            },
            D3DVERTEXELEMENT9 {
                stream: 1,
                offset: 0,
                type_: D3DDECLTYPE_FLOAT2,
                method: D3DDECLMETHOD_DEFAULT,
                usage: D3DDECLUSAGE_TEXCOORD,
                usage_index: 0,
            },
            D3DDECL_END,
        ];
        let mut decl: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
        assert!(succeeded(dev_create_vertex_declaration(
            d,
            decl_elems.as_ptr(),
            decl.out_ptr()
        )));

        let eval_insp = |insp: prototype_rtx::bridge::vertex_range_guard::StaticFfpGeometryInspection| {
            let cand = StaticFfpCandidate {
                bypass_enabled: true,
                in_cooldown: false,
                world: true,
                capturing: false,
                indexed: true,
                user_memory: false,
                special_pass: false,
                sky_or_backdrop: false,
                non_scene_camera: false,
                sky_depth_state: false,
                non_2d_texture: false,
                vs_hash: 0xABCD_1234,
                has_world_and_wvp: true,
                alpha_blend_enabled: false,
                texcoord_index: 0,
                decl: insp.decl,
                invalid_stream_layout: insp.invalid_stream_layout,
                prim_type: D3DPT_TRIANGLELIST,
                base_vertex: 0,
                any_stream_offset_nonzero: insp.any_stream_offset_nonzero,
                ib_range_verified: !insp.unregistered_buffer
                    && insp.pinned_for_static_ffp
                    && insp.ib_range_verified
                    && !insp.clean_ffp_decl.is_null(),
                any_buffer_mutated: insp.any_buffer_mutated,
                any_buffer_dynamic: insp.any_buffer_dynamic,
            };
            evaluate_static_ffp_candidate(&cand, &[])
        };

        for _ in 0..STATIC_BUFFER_MIN_STABLE_FRAMES {
            vertex_range_guard_frame();
        }

        // === TEST A: Unregistered VB and unregistered IB MUST reject as `unv` (UnverifiedRange) ===
        // Even AFTER `prepare_indexed` lazily inspects them via GetDesc!
        assert!(succeeded(dev_set_vertex_declaration(d, decl.as_ptr())));
        assert!(succeeded(dev_set_stream_source(d, 0, vb_unreg.as_ptr(), 0, 16)));
        assert!(succeeded(dev_set_stream_source(d, 1, vb1_reg.as_ptr(), 0, 8)));
        assert!(succeeded(dev_set_indices(d, ib_reg.as_ptr())));
        {
            let (g, plan) = VertexRangeGuard::prepare_indexed(d, true, 1, 1, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1);
            assert!(!plan.skip);
            drop(g);
        }
        let insp_unreg_vb = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert!(insp_unreg_vb.unregistered_buffer);
        assert_eq!(
            eval_insp(insp_unreg_vb),
            StaticFfpReject::UnverifiedRange,
            "Unregistered VB must reject StaticFfpBypass as UnverifiedRange (unv)"
        );

        assert!(succeeded(dev_set_stream_source(d, 0, vb0_reg.as_ptr(), 0, 16)));
        assert!(succeeded(dev_set_indices(d, ib_unreg.as_ptr())));
        {
            let (g, plan) = VertexRangeGuard::prepare_indexed(d, true, 1, 2, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1);
            assert!(!plan.skip);
            drop(g);
        }
        let insp_unreg_ib = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert!(insp_unreg_ib.unregistered_buffer);
        assert_eq!(
            eval_insp(insp_unreg_ib),
            StaticFfpReject::UnverifiedRange,
            "Unregistered IB must reject StaticFfpBypass as UnverifiedRange (unv)"
        );

        // === TEST B: D3DPOOL_DEFAULT usage=0 VB Lock after first draw MUST permanently mark `mut` ===
        assert!(succeeded(dev_set_stream_source(d, 0, vb_default_u0.as_ptr(), 0, 16)));
        assert!(succeeded(dev_set_indices(d, ib_reg.as_ptr())));
        // First inspection marks `ever_drawn = true`; before any post-draw lock it classifies as DynamicBuffer.
        let insp_def_first = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert_eq!(eval_insp(insp_def_first), StaticFfpReject::DynamicBuffer);
        assert!(!insp_def_first.any_buffer_mutated);
        // Lock without D3DLOCK_READONLY after first draw -> MUST trigger hook and permanently mark `mut`!
        {
            let mut p: *mut c_void = std::ptr::null_mut();
            assert!(succeeded(vb_lock(vb_default_u0.as_ptr(), 0, 16, &mut p, 0)));
            assert!(succeeded(vb_unlock(vb_default_u0.as_ptr())));
        }
        let insp_def_mut = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert!(insp_def_mut.any_buffer_mutated);
        assert_eq!(
            eval_insp(insp_def_mut),
            StaticFfpReject::MutatedBuffer,
            "D3DPOOL_DEFAULT usage=0 VB locked after first draw must permanently classify as MutatedBuffer (mut)"
        );

        // === TEST C: READONLY lock on stable MANAGED VB must NOT taint as `mut` ===
        assert!(succeeded(dev_set_stream_source(d, 0, vb0_reg.as_ptr(), 0, 16)));
        assert!(succeeded(dev_set_stream_source(d, 1, vb1_reg.as_ptr(), 0, 8)));
        assert!(succeeded(dev_set_indices(d, ib_reg.as_ptr())));
        assert_eq!(
            eval_insp(inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0)),
            StaticFfpReject::None
        );
        {
            let mut p: *mut c_void = std::ptr::null_mut();
            assert!(succeeded(vb_lock(vb0_reg.as_ptr(), 0, 16, &mut p, D3DLOCK_READONLY)));
            assert!(succeeded(vb_unlock(vb0_reg.as_ptr())));
        }
        assert_eq!(
            eval_insp(inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0)),
            StaticFfpReject::None,
            "D3DLOCK_READONLY must NOT taint a static MANAGED VB as mutated"
        );

        // === TEST D: 48-frame deferred release for BOTH VB0, VB1, and IB + per-frame `last_static_ffp_frame` refresh ===
        flush_all_pinned_game_buffers();
        let f0 = 10_000u32;
        pump_deferred_releases(f0);
        // Simulate prepare_indexed (non-FFP pin) followed on the SAME frame by StaticFfpBypass!
        {
            let (g, plan) = VertexRangeGuard::prepare_indexed(d, true, 1, 3, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1);
            assert!(!plan.skip);
            drop(g);
        }
        let insp_f0 = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert_eq!(eval_insp(insp_f0), StaticFfpReject::None);
        assert!(insp_f0.pinned_for_static_ffp);
        let ib_addr = ib_reg.as_ptr() as usize;
        let vb0_addr = vb0_reg.as_ptr() as usize;
        let vb1_addr = vb1_reg.as_ptr() as usize;
        assert_eq!(pinned_game_buffer_last_static_ffp_frame(ib_addr), Some(f0));
        assert_eq!(pinned_game_buffer_last_static_ffp_frame(vb0_addr), Some(f0));
        assert_eq!(pinned_game_buffer_last_static_ffp_frame(vb1_addr), Some(f0));
        let st_f0 = pinned_game_buffer_stats();
        assert_eq!(st_f0.vb_count, 2);
        assert_eq!(st_f0.ib_count, 1);
        assert_eq!(st_f0.static_ffp_vb_count, 2);
        assert_eq!(st_f0.static_ffp_ib_count, 1);

        // Advance 20 frames and submit another StaticFfpBypass inspection -> MUST refresh `last_static_ffp_frame` to f1!
        let f1 = f0 + 20;
        pump_deferred_releases(f1);
        let insp_f1 = inspect_bound_geometry_for_static_ffp(d, D3DPT_TRIANGLELIST, 0, 0, 3, 0, 1, 0);
        assert_eq!(eval_insp(insp_f1), StaticFfpReject::None);
        assert_eq!(pinned_game_buffer_last_static_ffp_frame(ib_addr), Some(f1));
        assert_eq!(pinned_game_buffer_last_static_ffp_frame(vb0_addr), Some(f1));
        assert_eq!(pinned_game_buffer_last_static_ffp_frame(vb1_addr), Some(f1));

        // Unbind and drop our own COM references (simulating sector unload immediately after Present).
        dev_set_indices(d, std::ptr::null_mut());
        dev_set_stream_source(d, 0, std::ptr::null_mut(), 0, 0);
        dev_set_stream_source(d, 1, std::ptr::null_mut(), 0, 0);
        dev_set_vertex_declaration(d, std::ptr::null_mut());
        vb0_reg.reset();
        vb1_reg.reset();
        ib_reg.reset();

        // Before `f1 + 48`, ZERO buffers may be released!
        let rel_before = pinned_game_buffer_stats();
        for f in (f1 + 1)..(f1 + STATIC_FFP_BUFFER_KEEPALIVE_FRAMES) {
            assert_eq!(
                pump_pinned_game_buffers(f),
                0,
                "StaticFfpBypass VB/IB must NOT release early at frame {f} (last_static_ffp_frame={f1})"
            );
        }
        assert_eq!(pinned_game_buffer_stats().vb_count, 2);
        assert_eq!(pinned_game_buffer_stats().ib_count, 1);

        // At `f1 + 48`, all 3 buffers (2 VBs + 1 IB) expire and release cleanly!
        let released = pump_pinned_game_buffers(f1 + STATIC_FFP_BUFFER_KEEPALIVE_FRAMES);
        assert_eq!(released, 3);
        let st_after = pinned_game_buffer_stats();
        assert_eq!(st_after.vb_count, 0);
        assert_eq!(st_after.ib_count, 0);
        assert_eq!(st_after.vb_released, rel_before.vb_released + 2);
        assert_eq!(st_after.ib_released, rel_before.ib_released + 1);

        // Clean shutdown & Device::Reset verification.
        vb_default_u0.reset();
        vb_unreg.reset();
        ib_unreg.reset();
        decl.reset();
        reset_vertex_range_guard();
        assert!(
            succeeded(dev_reset(d, &mut pp)),
            "Device::Reset must succeed cleanly after 48-frame retention + mut/unv test"
        );

        shutdown_vertex_range_guard();
        shutdown_particle_query_replay();
        shutdown_submission_diagnostics();
        shutdown_particle_probe();
    }
}
