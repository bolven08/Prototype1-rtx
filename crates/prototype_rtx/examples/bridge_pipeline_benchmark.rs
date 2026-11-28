// Standalone x86 harness for comparing two configs on the installed Remix Bridge.
// Run from an isolated directory containing its d3d9.dll and .trex runtime.

use prototype_rtx::ffi::d3d9::{
    d3d9_create_device, dev_begin_scene, dev_begin_state_block, dev_clear, dev_create_index_buffer,
    dev_create_state_block, dev_create_texture, dev_create_vertex_buffer,
    dev_draw_indexed_primitive, dev_end_scene, dev_end_state_block, dev_get_render_state,
    dev_get_texture, dev_present, dev_set_fvf, dev_set_indices, dev_set_render_state,
    dev_set_sampler_state, dev_set_stream_source, dev_set_texture, dev_set_texture_stage_state,
    dev_set_transform, failed, ib_lock, ib_unlock, state_block_apply, tex_lock_rect,
    tex_unlock_rect, vb_lock, vb_unlock, ComRef, D3DCLEAR_TARGET, D3DCLEAR_ZBUFFER, D3DCMP_GREATER,
    D3DCREATE_HARDWARE_VERTEXPROCESSING, D3DCREATE_MULTITHREADED, D3DCULL_NONE, D3DDEVTYPE_HAL,
    D3DFMT_A8R8G8B8, D3DFMT_D24S8, D3DFMT_INDEX16, D3DFMT_X8R8G8B8, D3DFVF_DIFFUSE, D3DFVF_NORMAL,
    D3DFVF_TEX1, D3DFVF_XYZ, D3DLOCKED_RECT, D3DMATRIX, D3DPOOL_MANAGED,
    D3DPRESENT_INTERVAL_IMMEDIATE, D3DPRESENT_PARAMETERS, D3DPT_TRIANGLELIST, D3DRS_ALPHAFUNC,
    D3DRS_ALPHAREF, D3DRS_ALPHATESTENABLE, D3DRS_CULLMODE, D3DRS_LIGHTING, D3DSAMP_MINFILTER,
    D3DSBT_ALL, D3DSWAPEFFECT_DISCARD, D3DTA_TEXTURE, D3DTEXF_LINEAR, D3DTOP_SELECTARG1,
    D3DTSS_ALPHAARG1, D3DTSS_ALPHAOP, D3DTSS_COLORARG1, D3DTSS_COLOROP, D3DTS_PROJECTION,
    D3DTS_VIEW, D3DUSAGE_WRITEONLY, D3D_SDK_VERSION, DWORD, HRESULT, IDirect3D9,
    IDirect3DBaseTexture9, IDirect3DDevice9, IDirect3DIndexBuffer9, IDirect3DStateBlock9,
    IDirect3DTexture9, IDirect3DVertexBuffer9, INT, UINT, WORD,
};
use std::ffi::c_void;
use std::process::ExitCode;
use std::time::Instant;
use windows_sys::Win32::Foundation::{FALSE, MAX_PATH, TRUE};
use windows_sys::Win32::Storage::FileSystem::GetFullPathNameW;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, PeekMessageW, TranslateMessage, MSG,
    PM_REMOVE, WS_POPUP,
};

fn require(hr: HRESULT, name: &str) -> Result<(), String> {
    if failed(hr) {
        Err(format!("{name} failed: {:08x}", hr as u32))
    } else {
        Ok(())
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Vertex {
    x: f32,
    y: f32,
    z: f32,
    nx: f32,
    ny: f32,
    nz: f32,
    color: DWORD,
    u: f32,
    v: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct LeafVertex {
    x: f32,
    y: f32,
    z: f32,
    nx: f32,
    ny: f32,
    nz: f32,
    u: f32,
    v: f32,
}

unsafe fn run_foliage(d: *mut IDirect3DDevice9) -> Result<(), String> {
    const MESHES: u32 = 96;
    const CARDS: u32 = 96;
    const FRAMES: u32 = 7200;
    const WARMUP: u32 = 4800;
    let mut seed: u32 = 193_622;
    let mut random = || -> f32 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((seed >> 8) as f32) / 16_777_216.0
    };
    let fvf = D3DFVF_XYZ | D3DFVF_NORMAL | D3DFVF_TEX1;
    let mut verts = Vec::with_capacity((MESHES * CARDS * 4) as usize);
    let mut indices = Vec::with_capacity((MESHES * CARDS * 6) as usize);
    for m in 0..MESHES {
        for k in 0..CARDS {
            let z = 3.0 + random() * 9.0;
            let x = (((m % 8) as f32 + random()) / 8.0 - 0.5) * z * 2.0;
            let y = ((((m / 8) % 6) as f32 + random()) / 6.0 - 0.5) * z * 1.15;
            let w = (0.024 + 0.055 * random()) * z;
            let h = w * (0.7 + random());
            let u0 = 0.15 * random();
            let v0 = 0.15 * random();
            let base = (4 * k) as WORD;
            for j in 0..4u32 {
                let cx = (j % 2) as f32;
                let cy = (j / 2) as f32;
                verts.push(LeafVertex {
                    x: x + cx * w,
                    y: y + cy * h,
                    z: z + 0.16 * w * cx,
                    nx: 0.0,
                    ny: 0.0,
                    nz: -1.0,
                    u: u0 + 0.84 * cx,
                    v: v0 + 0.84 * cy,
                });
            }
            for n in [0u16, 2, 1, 1, 2, 3] {
                indices.push(base + n);
            }
        }
    }

    let mut vb: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
    let mut ib: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
    require(
        dev_create_vertex_buffer(
            d,
            (verts.len() * std::mem::size_of::<LeafVertex>()) as UINT,
            D3DUSAGE_WRITEONLY,
            fvf,
            D3DPOOL_MANAGED,
            vb.out_ptr(),
            std::ptr::null_mut(),
        ),
        "canopy VB",
    )?;
    require(
        dev_create_index_buffer(
            d,
            (indices.len() * 2) as UINT,
            D3DUSAGE_WRITEONLY,
            D3DFMT_INDEX16,
            D3DPOOL_MANAGED,
            ib.out_ptr(),
            std::ptr::null_mut(),
        ),
        "canopy IB",
    )?;
    let mut dst: *mut c_void = std::ptr::null_mut();
    require(vb_lock(vb.as_ptr(), 0, 0, &mut dst, 0), "VB lock")?;
    std::ptr::copy_nonoverlapping(
        verts.as_ptr() as *const u8,
        dst as *mut u8,
        verts.len() * std::mem::size_of::<LeafVertex>(),
    );
    require(vb_unlock(vb.as_ptr()), "VB unlock")?;

    require(ib_lock(ib.as_ptr(), 0, 0, &mut dst, 0), "IB lock")?;
    std::ptr::copy_nonoverlapping(
        indices.as_ptr() as *const u8,
        dst as *mut u8,
        indices.len() * 2,
    );
    require(ib_unlock(ib.as_ptr()), "IB unlock")?;

    let mut tex: ComRef<IDirect3DTexture9> = ComRef::null();
    require(
        dev_create_texture(
            d,
            256,
            256,
            1,
            0,
            D3DFMT_A8R8G8B8,
            D3DPOOL_MANAGED,
            tex.out_ptr(),
            std::ptr::null_mut(),
        ),
        "canopy texture",
    )?;
    let mut rect = D3DLOCKED_RECT::default();
    require(
        tex_lock_rect(tex.as_ptr(), 0, &mut rect, std::ptr::null(), 0),
        "texture lock",
    )?;
    for y in 0..256isize {
        let row = (rect.p_bits as *mut u8).offset(y * rect.pitch as isize) as *mut DWORD;
        for x in 0..256isize {
            let u = (x as f32 + 0.5) / 256.0;
            let v = (y as f32 + 0.5) / 256.0;
            let along = (v * 4.0) % 1.0;
            let across = (u - 0.5).abs() - 0.21 * along;
            let covered = (u - 0.5).abs() < 0.014
                || across.abs() < 0.115 * (along * 3.14159f32).sin();
            *row.offset(x) = if covered { 0xff57_8744 } else { 0x0057_8744 };
        }
    }
    require(tex_unlock_rect(tex.as_ptr(), 0), "texture unlock")?;

    let mut proj = D3DMATRIX::default();
    proj.m[0][0] = 1.0;
    proj.m[1][1] = 16.0 / 9.0;
    proj.m[2][2] = 1.001;
    proj.m[2][3] = 1.0;
    proj.m[3][2] = -0.1001;
    require(dev_set_transform(d, D3DTS_PROJECTION, &proj), "projection")?;
    require(dev_set_fvf(d, fvf), "FVF")?;
    require(
        dev_set_stream_source(
            d,
            0,
            vb.as_ptr(),
            0,
            std::mem::size_of::<LeafVertex>() as UINT,
        ),
        "stream",
    )?;
    require(dev_set_indices(d, ib.as_ptr()), "indices")?;
    require(dev_set_texture(d, 0, tex.as_ptr().cast()), "foliage texture")?;
    require(dev_set_render_state(d, D3DRS_CULLMODE, D3DCULL_NONE), "two-sided")?;
    require(dev_set_render_state(d, D3DRS_LIGHTING, FALSE as DWORD), "lighting")?;
    require(dev_set_render_state(d, D3DRS_ALPHATESTENABLE, TRUE as DWORD), "cutout")?;
    require(dev_set_render_state(d, D3DRS_ALPHAFUNC, D3DCMP_GREATER), "alpha function")?;
    require(dev_set_render_state(d, D3DRS_ALPHAREF, 127), "alpha reference")?;
    for op in [D3DTSS_COLOROP, D3DTSS_ALPHAOP] {
        require(dev_set_texture_stage_state(d, 0, op, D3DTOP_SELECTARG1), "operation")?;
    }
    for arg in [D3DTSS_COLORARG1, D3DTSS_ALPHAARG1] {
        require(dev_set_texture_stage_state(d, 0, arg, D3DTA_TEXTURE), "use texture")?;
    }

    let mut ms = Vec::with_capacity((FRAMES - WARMUP) as usize);
    for f in 0..FRAMES {
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let t = Instant::now();
        let mut view = D3DMATRIX::default();
        view.m[0][0] = 1.0;
        view.m[1][1] = 1.0;
        view.m[2][2] = 1.0;
        view.m[3][3] = 1.0;
        view.m[3][0] = 0.4 * (((f % 120) as f32) * 0.05235988).sin();
        require(dev_set_transform(d, D3DTS_VIEW, &view), "view")?;
        require(
            dev_clear(d, 0, std::ptr::null(), D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER, 0xff8a_907c, 1.0, 0),
            "clear",
        )?;
        require(dev_begin_scene(d), "begin")?;
        for m in 0..MESHES {
            require(
                dev_draw_indexed_primitive(
                    d,
                    D3DPT_TRIANGLELIST,
                    (m * CARDS * 4) as INT,
                    0,
                    CARDS * 4,
                    m * CARDS * 6,
                    CARDS * 2,
                ),
                "draw canopy",
            )?;
        }
        require(dev_end_scene(d), "end")?;
        require(
            dev_present(d, std::ptr::null(), std::ptr::null(), std::ptr::null_mut(), std::ptr::null()),
            "present",
        )?;
        if f >= WARMUP {
            ms.push(t.elapsed().as_secs_f64() * 1000.0);
        }
    }
    ms.sort_by(|a, b| a.total_cmp(b));
    println!(
        "canopy meshes={MESHES} triangles={} warmup={WARMUP} samples={} p50_ms={:.3} p95_ms={:.3}",
        MESHES * CARDS * 2,
        ms.len(),
        ms[ms.len() / 2],
        ms[(95 * ms.len() - 1) / 100]
    );
    Ok(())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let cls = wide("STATIC");
    let title = wide("Bridge pipeline test");
    unsafe {
        let window = CreateWindowExW(
            0,
            cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            640,
            360,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        if window.is_null() {
            return ExitCode::from(1);
        }
        let res = run_main(window, &args);
        DestroyWindow(window);
        match res {
            Ok(()) => ExitCode::SUCCESS,
            Err((code, msg)) => {
                if !msg.is_empty() {
                    eprintln!("{msg}");
                }
                ExitCode::from(code)
            }
        }
    }
}

unsafe fn run_main(window: *mut c_void, args: &[String]) -> Result<(), (u8, String)> {
    const COLS: u32 = 60;
    const ROWS: u32 = 48;
    const TILES: u32 = COLS * ROWS;

    let mut path = [0u16; MAX_PATH as usize];
    let dll_name = wide("d3d9.dll");
    if GetFullPathNameW(dll_name.as_ptr(), MAX_PATH, path.as_mut_ptr(), std::ptr::null_mut()) == 0 {
        return Err((2, String::new()));
    }
    let module = LoadLibraryW(path.as_ptr());
    let create_ptr = if !module.is_null() {
        GetProcAddress(module, b"Direct3DCreate9\0".as_ptr())
    } else {
        None
    };
    let Some(create_fn) = create_ptr else {
        return Err((2, String::new()));
    };
    type Create9Fn = unsafe extern "system" fn(UINT) -> *mut IDirect3D9;
    let create: Create9Fn = std::mem::transmute(create_fn);
    let api = ComRef::from_raw(create(D3D_SDK_VERSION));
    if api.is_null() {
        return Err((2, String::new()));
    }

    let mut p = D3DPRESENT_PARAMETERS::default();
    p.windowed = TRUE;
    p.h_device_window = window;
    p.swap_effect = D3DSWAPEFFECT_DISCARD;
    p.back_buffer_width = 640;
    p.back_buffer_height = 360;
    p.back_buffer_format = D3DFMT_X8R8G8B8;
    p.enable_auto_depth_stencil = TRUE;
    p.auto_depth_stencil_format = D3DFMT_D24S8;
    p.presentation_interval = D3DPRESENT_INTERVAL_IMMEDIATE;

    let mut d: ComRef<IDirect3DDevice9> = ComRef::null();
    require(
        d3d9_create_device(
            api.as_ptr(),
            0,
            D3DDEVTYPE_HAL,
            window,
            D3DCREATE_HARDWARE_VERTEXPROCESSING | D3DCREATE_MULTITHREADED,
            &mut p,
            d.out_ptr(),
        ),
        "create device",
    )
    .map_err(|e| (1, e))?;

    if args.len() == 2 && args[1] == "--foliage" {
        return run_foliage(d.as_ptr()).map_err(|e| (1, e));
    }

    let mut vertices = Vec::with_capacity((TILES * 4) as usize);
    let mut indices = Vec::with_capacity((TILES * 6) as usize);
    for i in 0..TILES {
        let x = ((i % COLS) as f32) * 0.032 - 0.96;
        let y = ((i / COLS) as f32) * 0.04 - 0.96;
        let base = vertices.len() as WORD;
        for j in 0..4u32 {
            let cx = (j % 2) as f32;
            let cy = (j / 2) as f32;
            vertices.push(Vertex {
                x: x + cx * 0.03,
                y: y + cy * 0.038,
                z: 2.0,
                nx: 0.0,
                ny: 0.0,
                nz: -1.0,
                color: 0xffba_daba,
                u: cx,
                v: cy,
            });
        }
        for j in [0u16, 2, 1, 1, 2, 3] {
            indices.push(base + j);
        }
    }

    let fvf = D3DFVF_XYZ | D3DFVF_NORMAL | D3DFVF_DIFFUSE | D3DFVF_TEX1;
    let mut vb: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
    let mut ib: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
    require(
        dev_create_vertex_buffer(
            d.as_ptr(),
            (vertices.len() * std::mem::size_of::<Vertex>()) as UINT,
            D3DUSAGE_WRITEONLY,
            fvf,
            D3DPOOL_MANAGED,
            vb.out_ptr(),
            std::ptr::null_mut(),
        ),
        "VB",
    )
    .map_err(|e| (1, e))?;
    require(
        dev_create_index_buffer(
            d.as_ptr(),
            (indices.len() * std::mem::size_of::<WORD>()) as UINT,
            D3DUSAGE_WRITEONLY,
            D3DFMT_INDEX16,
            D3DPOOL_MANAGED,
            ib.out_ptr(),
            std::ptr::null_mut(),
        ),
        "IB",
    )
    .map_err(|e| (1, e))?;

    let mut data: *mut c_void = std::ptr::null_mut();
    require(vb_lock(vb.as_ptr(), 0, 0, &mut data, 0), "VB lock").map_err(|e| (1, e))?;
    std::ptr::copy_nonoverlapping(
        vertices.as_ptr() as *const u8,
        data as *mut u8,
        vertices.len() * std::mem::size_of::<Vertex>(),
    );
    require(vb_unlock(vb.as_ptr()), "VB unlock").map_err(|e| (1, e))?;

    require(ib_lock(ib.as_ptr(), 0, 0, &mut data, 0), "IB lock").map_err(|e| (1, e))?;
    std::ptr::copy_nonoverlapping(
        indices.as_ptr() as *const u8,
        data as *mut u8,
        indices.len() * std::mem::size_of::<WORD>(),
    );
    require(ib_unlock(ib.as_ptr()), "IB unlock").map_err(|e| (1, e))?;

    let mut tex: [ComRef<IDirect3DTexture9>; 2] = [ComRef::null(), ComRef::null()];
    for j in 0..2usize {
        require(
            dev_create_texture(
                d.as_ptr(),
                2,
                2,
                1,
                0,
                D3DFMT_A8R8G8B8,
                D3DPOOL_MANAGED,
                tex[j].out_ptr(),
                std::ptr::null_mut(),
            ),
            "texture",
        )
        .map_err(|e| (1, e))?;
        let mut rect = D3DLOCKED_RECT::default();
        require(
            tex_lock_rect(tex[j].as_ptr(), 0, &mut rect, std::ptr::null(), 0),
            "texture lock",
        )
        .map_err(|e| (1, e))?;
        for y in 0..2isize {
            let row = (rect.p_bits as *mut u8).offset(y * rect.pitch as isize) as *mut DWORD;
            for x in 0..2isize {
                *row.offset(x) = if j != 0 && x == y { 0x00ff_ffff } else { 0xff70_b060 };
            }
        }
        require(tex_unlock_rect(tex[j].as_ptr(), 0), "texture unlock").map_err(|e| (1, e))?;
    }

    let mut projection = D3DMATRIX::default();
    projection.m[0][0] = 1.6;
    projection.m[1][1] = 2.0;
    projection.m[2][2] = 1.001;
    projection.m[2][3] = 1.0;
    projection.m[3][2] = -0.1001;
    require(dev_set_transform(d.as_ptr(), D3DTS_PROJECTION, &projection), "projection")
        .map_err(|e| (1, e))?;
    require(dev_set_fvf(d.as_ptr(), fvf), "fvf").map_err(|e| (1, e))?;
    require(dev_set_render_state(d.as_ptr(), D3DRS_LIGHTING, FALSE as DWORD), "lighting")
        .map_err(|e| (1, e))?;
    require(dev_set_render_state(d.as_ptr(), D3DRS_CULLMODE, D3DCULL_NONE), "cull")
        .map_err(|e| (1, e))?;
    require(dev_set_render_state(d.as_ptr(), D3DRS_ALPHAFUNC, D3DCMP_GREATER), "alpha function")
        .map_err(|e| (1, e))?;
    require(dev_set_render_state(d.as_ptr(), D3DRS_ALPHAREF, 127), "alpha ref")
        .map_err(|e| (1, e))?;

    if args.len() == 2 && args[1] == "--check-state" {
        require(dev_set_texture(d.as_ptr(), 0, tex[0].as_ptr().cast()), "initial texture")
            .map_err(|e| (1, e))?;
        require(
            dev_set_render_state(d.as_ptr(), D3DRS_ALPHATESTENABLE, TRUE as DWORD),
            "initial alpha",
        )
        .map_err(|e| (1, e))?;
        let mut recorded: ComRef<IDirect3DStateBlock9> = ComRef::null();
        let mut full: ComRef<IDirect3DStateBlock9> = ComRef::null();
        require(dev_begin_state_block(d.as_ptr()), "record").map_err(|e| (1, e))?;
        require(
            dev_set_texture(d.as_ptr(), 0, tex[0].as_ptr().cast()),
            "record same texture",
        )
        .map_err(|e| (1, e))?;
        require(
            dev_set_render_state(d.as_ptr(), D3DRS_ALPHATESTENABLE, TRUE as DWORD),
            "record same alpha",
        )
        .map_err(|e| (1, e))?;
        require(dev_end_state_block(d.as_ptr(), recorded.out_ptr()), "finish recording")
            .map_err(|e| (1, e))?;
        require(
            dev_create_state_block(d.as_ptr(), D3DSBT_ALL, full.out_ptr()),
            "capture all",
        )
        .map_err(|e| (1, e))?;
        for block in [recorded.as_ptr(), full.as_ptr()] {
            require(dev_set_texture(d.as_ptr(), 0, tex[1].as_ptr().cast()), "different texture")
                .map_err(|e| (1, e))?;
            require(
                dev_set_render_state(d.as_ptr(), D3DRS_ALPHATESTENABLE, FALSE as DWORD),
                "different alpha",
            )
            .map_err(|e| (1, e))?;
            require(state_block_apply(block), "apply state block").map_err(|e| (1, e))?;
            let mut actual: ComRef<IDirect3DBaseTexture9> = ComRef::null();
            let mut alpha: DWORD = 0;
            require(dev_get_texture(d.as_ptr(), 0, actual.out_ptr()), "observe restored texture")
                .map_err(|e| (1, e))?;
            require(
                dev_get_render_state(d.as_ptr(), D3DRS_ALPHATESTENABLE, &mut alpha),
                "observe restored alpha",
            )
            .map_err(|e| (1, e))?;
            if actual.as_ptr() != tex[0].as_ptr().cast() || alpha != TRUE as DWORD {
                return Err((1, "state block lost recorded settings".to_string()));
            }
        }
        println!("PASS recorded redundant setters and full material state block restore");
        return Ok(());
    }

    let mut ms = Vec::with_capacity(120);
    for frame in 0..160u32 {
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let start = Instant::now();
        require(
            dev_clear(
                d.as_ptr(),
                0,
                std::ptr::null(),
                D3DCLEAR_TARGET | D3DCLEAR_ZBUFFER,
                0xff20_2020,
                1.0,
                0,
            ),
            "clear",
        )
        .map_err(|e| (1, e))?;
        require(dev_begin_scene(d.as_ptr()), "begin").map_err(|e| (1, e))?;
        for i in 0..TILES {
            let material = ((i / 4) % 2) as usize;
            require(
                dev_set_stream_source(
                    d.as_ptr(),
                    0,
                    vb.as_ptr(),
                    0,
                    std::mem::size_of::<Vertex>() as UINT,
                ),
                "stream",
            )
            .map_err(|e| (1, e))?;
            require(dev_set_indices(d.as_ptr(), ib.as_ptr()), "indices").map_err(|e| (1, e))?;
            require(
                dev_set_texture(d.as_ptr(), 0, tex[material].as_ptr().cast()),
                "texture bind",
            )
            .map_err(|e| (1, e))?;
            require(
                dev_set_render_state(d.as_ptr(), D3DRS_ALPHATESTENABLE, material as DWORD),
                "alpha test",
            )
            .map_err(|e| (1, e))?;
            require(
                dev_set_sampler_state(d.as_ptr(), 0, D3DSAMP_MINFILTER, D3DTEXF_LINEAR),
                "filter",
            )
            .map_err(|e| (1, e))?;
            require(
                dev_draw_indexed_primitive(d.as_ptr(), D3DPT_TRIANGLELIST, 0, 4 * i, 4, 6 * i, 2),
                "draw",
            )
            .map_err(|e| (1, e))?;
        }
        require(dev_end_scene(d.as_ptr()), "end").map_err(|e| (1, e))?;
        require(
            dev_present(
                d.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null(),
            ),
            "present",
        )
        .map_err(|e| (1, e))?;
        if frame >= 40 {
            ms.push(start.elapsed().as_secs_f64() * 1000.0);
        }
    }
    ms.sort_by(|a, b| a.total_cmp(b));
    println!(
        "drawsPerFrame={TILES} samples={} p50_ms={:.3} p95_ms={:.3}",
        ms.len(),
        ms[ms.len() / 2],
        ms[(95 * ms.len() - 1) / 100]
    );
    Ok(())
}
