// Opt-in x86 check against the exact installed engine's pure visibility code.
// DONT_RESOLVE_DLL_REFERENCES avoids starting the engine or loading a save.
// Run with: cargo run --target i686-pc-windows-msvc --example engine_visibility_device_tests -- <path-to-prototypeenginef.dll>

use prototype_rtx::engine::identity::{module_matches_sha256, resolve_engine_layout, ENGINE_SHA256_18E4, ENGINE_SHA256_D331};
use prototype_rtx::engine::main_camera::{
    current_main_renderer_camera, install_main_renderer_camera, invalidate_main_renderer_camera,
};
use prototype_rtx::engine::visibility::{
    configure_engine_visibility, configure_smart360, engine_visibility_mode,
    install_engine_visibility_hooks, publish_engine_visibility_eye, report_engine_visibility,
    set_world_camera_active, toggle_engine_visibility,
};
use prototype_rtx::ffi::minhook::{
    MH_CreateHook, MH_DisableHook, MH_EnableHook, MH_Initialize, MH_RemoveHook, MH_Uninitialize,
    MH_OK,
};
use prototype_rtx::log::set_log_to_stdout;
use prototype_rtx::policy::visibility_policy::{copy_visibility_candidates, Smart360Config};
use std::cell::Cell;
use std::ffi::{c_void, CString};
use std::process::ExitCode;
use std::sync::atomic::{AtomicPtr, AtomicU32, AtomicUsize, Ordering};
use std::thread;
use windows_sys::Win32::Foundation::FreeLibrary;
use windows_sys::Win32::System::LibraryLoader::{LoadLibraryExA, DONT_RESOLVE_DLL_REFERENCES};
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows_sys::Win32::System::Threading::Sleep;

type VisibilityFn = unsafe extern "C" fn(*mut c_void, *mut c_void);
type OcclusionFn = unsafe extern "thiscall" fn(*mut c_void, *mut c_void, *mut u32, *mut u32);

#[derive(Clone, Copy)]
struct FixtureRvas {
    scene_owner: usize,
    view_description: usize,
    job_initialize: usize,
    job_signal: usize,
    job_dependency: usize,
    job_schedule: usize,
    lock_mutex: Option<usize>,
    unlock_mutex: Option<usize>,
    empty_light_catalog: usize,
    empty_light_query: usize,
    prep_mesh: usize,
    prep_object: usize,
    sphere: usize,
    submit_0: usize,
    submit_1: usize,
    create: usize,
    combined: usize,
    main_submit: usize,
    worker: usize,
    occlusion: usize,
}

const FIXTURE_18E4: FixtureRvas = FixtureRvas {
    scene_owner: 0x6ee6e0,
    view_description: 0x75a7c0,
    job_initialize: 0xb7eca0,
    job_signal: 0x61d920,
    job_dependency: 0x61ac80,
    job_schedule: 0xb7ed50,
    lock_mutex: None,
    unlock_mutex: None,
    empty_light_catalog: 0x72c720,
    empty_light_query: 0x742090,
    prep_mesh: 0x744d50,
    prep_object: 0x745250,
    sphere: 0x6bc790,
    submit_0: 0x73ec80,
    submit_1: 0x789b40,
    create: 0x706250,
    combined: 0x706890,
    main_submit: 0x73ba80,
    worker: 0x705e50,
    occlusion: 0x706450,
};

const FIXTURE_D331: FixtureRvas = FixtureRvas {
    scene_owner: 0x710b40,
    view_description: 0x74f3c0,
    job_initialize: 0xb7f9d0,
    job_signal: 0x63d390,
    job_dependency: 0x63a6f0,
    job_schedule: 0xb7fa80,
    lock_mutex: Some(0x63d290),
    unlock_mutex: Some(0x63d280),
    empty_light_catalog: 0x757ac0,
    empty_light_query: 0x76aea0,
    prep_mesh: 0x76db60,
    prep_object: 0x76e060,
    sphere: 0x6dcd70,
    submit_0: 0x767a90,
    submit_1: 0x7b0eb0,
    create: 0x7287d0,
    combined: 0x728e30,
    main_submit: 0x754d50,
    worker: 0x7283a0,
    occlusion: 0x7289f0,
};

#[repr(C)]
#[derive(Clone, Copy)]
struct Task {
    id: u32,
    pad: u32,
    input: *mut u32,
    output: *mut u32,
    bounds: *const f32,
    count: u32,
    planes: [f32; 36],
    plane_count: u32,
    min_size: f32,
}

impl Default for Task {
    fn default() -> Self {
        Self {
            id: 0,
            pad: 0,
            input: std::ptr::null_mut(),
            output: std::ptr::null_mut(),
            bounds: std::ptr::null(),
            count: 0,
            planes: [0.0; 36],
            plane_count: 6,
            min_size: 0.0,
        }
    }
}

const _: () = assert!(std::mem::size_of::<Task>() == 0xb0);
const _: () = assert!(std::mem::offset_of!(Task, plane_count) == 0xa8);

#[repr(C)]
struct Owner {
    pad: [u8; 0x18],
    bounds: *const f32,
    pad2: [u8; 0x14],
    first: usize,
    last: usize,
}

impl Default for Owner {
    fn default() -> Self {
        Self {
            pad: [0; 0x18],
            bounds: std::ptr::null(),
            pad2: [0; 0x14],
            first: 0,
            last: 0,
        }
    }
}

const _: () = assert!(std::mem::offset_of!(Owner, first) == 0x30);

#[repr(C)]
struct Volume {
    planes: [f32; 36],
    end: *mut f32,
}

#[repr(C)]
struct Volumes {
    first: *mut Volume,
    last: *mut Volume,
    capacity: *mut Volume,
}

const VIEW_PLANES: [f32; 24] = [
    1.0, 0.0, -1.0, 0.0, -1.0, 0.0, -1.0, 0.0, 0.0, 1.0, -1.0, 0.0, 0.0, -1.0, -1.0, 0.0, 0.0,
    0.0, -1.0, 0.3, 0.0, 0.0, 1.0, -7500.0,
];

const BOXES: [f32; 24] = [
    -1.0, -1.0, 10.0, 1.0, 1.0, 12.0, -1.0, -1.0, -12.0, 1.0, 1.0, -10.0, -0.001, -0.001, -5.0,
    0.001, 0.001, -4.999, 20.0, 20.0, 20.0, 22.0, 22.0, 22.0,
];

const OCCLUDER: [f32; 24] = [
    1.0, 0.0, 0.0, -100.0, -1.0, 0.0, 0.0, -100.0, 0.0, 1.0, 0.0, -100.0, 0.0, -1.0, 0.0, -100.0,
    0.0, 0.0, 1.0, -100.0, 0.0, 0.0, -1.0, -100.0,
];

#[repr(align(16))]
struct AlignedBuf<const N: usize>([u8; N]);

impl<const N: usize> AlignedBuf<N> {
    fn zeroed() -> Self {
        Self([0u8; N])
    }
    fn as_mut_ptr(&mut self) -> *mut u8 {
        self.0.as_mut_ptr()
    }
}

unsafe fn field_mut<'a, T>(p: *mut u8, offset: usize) -> &'a mut T {
    &mut *(p.add(offset) as *mut T)
}

unsafe extern "fastcall" fn empty_light_catalog(
    _: *mut c_void,
    _: *mut c_void,
    _: *const c_void,
) -> *mut c_void {
    std::ptr::null_mut()
}

unsafe extern "fastcall" fn empty_light_query(
    _: *mut c_void,
    _: *mut c_void,
    _: *const f32,
    first: *mut *mut *mut c_void,
    count: *mut u32,
) {
    *first = std::ptr::null_mut();
    *count = 0;
}

unsafe extern "fastcall" fn mesh_bounds(_: *mut c_void, _: *mut c_void, out: *mut f32) {
    let b = [-1.0f32, -1.0, -1.0, 1.0, 1.0, 1.0];
    std::ptr::copy_nonoverlapping(b.as_ptr(), out, 6);
}

static FIXTURE_ENGINE: AtomicPtr<u8> = AtomicPtr::new(std::ptr::null_mut());
static FIXTURE_WORKER_RVA: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static FIXTURE_TASK: Cell<*mut c_void> = const { Cell::new(std::ptr::null_mut()) };
    static FIXTURE_RUN_DURING_CREATE: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "fastcall" fn scene_owner(scene: *mut c_void, _: *mut c_void) -> *mut c_void {
    scene
}

unsafe extern "fastcall" fn view_description(
    view: *mut c_void,
    _: *mut c_void,
    _: u32,
) -> *mut c_void {
    view
}

unsafe extern "fastcall" fn job_initialize(
    _: *mut c_void,
    _: *mut c_void,
    _: *mut c_void,
    task: *mut c_void,
    _: *mut c_void,
) {
    FIXTURE_TASK.with(|c| c.set(task));
}

unsafe extern "C" fn job_signal(_: *mut c_void, _: u32) {}

unsafe extern "C" fn mutex_noop(_: *mut c_void) {}

unsafe extern "C" fn job_dependency() -> *mut c_void {
    std::ptr::null_mut()
}

unsafe extern "fastcall" fn job_schedule(_: *mut c_void, _: *mut c_void, _: u32) -> u8 {
    if FIXTURE_RUN_DURING_CREATE.with(|c| c.get()) {
        let base = FIXTURE_ENGINE.load(Ordering::Acquire);
        let worker: VisibilityFn =
            std::mem::transmute(base.add(FIXTURE_WORKER_RVA.load(Ordering::Acquire)));
        worker(FIXTURE_TASK.with(|c| c.get()), std::ptr::null_mut());
    }
    1
}

unsafe fn queue_fixture(rvas: &FixtureRvas, task: &Task, path: u32, no_slots: bool) -> bool {
    let mut owner = AlignedBuf::<0xc80>::zeroed();
    let mut parent = AlignedBuf::<0x60>::zeroed();
    let mut view = AlignedBuf::<0xc0>::zeroed();
    let mut renderer = AlignedBuf::<0x200>::zeroed();
    let mut masks = [0u8; 0x60];

    let op = owner.as_mut_ptr();
    let pp = parent.as_mut_ptr();
    let vp = view.as_mut_ptr();
    let rp = renderer.as_mut_ptr();
    let mp = masks.as_mut_ptr();

    *field_mut::<*const f32>(op, 0x18) = task.bounds;
    *field_mut::<usize>(op, 0x30) = 0x1000;
    *field_mut::<usize>(op, 0x34) = 0x1000 + 4 * (task.count as usize);
    *field_mut::<*mut u8>(op, 0x48) = pp;
    *field_mut::<*mut u8>(op, 0xbc) = mp;
    *field_mut::<*mut u32>(pp, 0x48) = task.input;
    *field_mut::<*mut u32>(mp, if path == 1 { 24 } else { 8 }) = task.output;
    *field_mut::<f32>(vp, 0x28) = task.min_size;
    std::ptr::copy_nonoverlapping(task.planes.as_ptr() as *const u8, vp.add(0x2c), 96);
    *field_mut::<*mut u8>(vp, 0xbc) = vp.add(0x2c + 16 * (task.plane_count as usize));
    if no_slots {
        std::ptr::write_bytes(op.add(0x1f4), 1, 8);
    }
    FIXTURE_TASK.with(|c| c.set(std::ptr::null_mut()));
    let base = FIXTURE_ENGINE.load(Ordering::Acquire);
    if path < 2 {
        type Submit = unsafe extern "thiscall" fn(*mut c_void, u32, *mut c_void, *mut c_void);
        let submit: Submit =
            std::mem::transmute(base.add(if path != 0 { rvas.submit_1 } else { rvas.submit_0 }));
        submit(rp.cast(), if path != 0 { 1 } else { 0 }, vp.cast(), op.cast());
    } else {
        type CreateFn = unsafe extern "thiscall" fn(
            *mut c_void,
            *mut c_void,
            *const f32,
            u32,
            *const f32,
            f32,
            u32,
        ) -> u32;
        let create: CreateFn = std::mem::transmute(base.add(rvas.create));
        let eye = [0.0f32; 3];
        create(
            op.cast(),
            mp.cast(),
            task.planes.as_ptr(),
            task.plane_count,
            eye.as_ptr(),
            task.min_size,
            0,
        );
    }
    let ft = FIXTURE_TASK.with(|c| c.get());
    if no_slots {
        return ft.is_null();
    }
    if ft.is_null() {
        return false;
    }
    let native = &*(ft as *const Task);
    let plane_bytes = (task.plane_count as usize) * 16;
    let p_a = std::slice::from_raw_parts(native.planes.as_ptr() as *const u8, plane_bytes);
    let p_b = std::slice::from_raw_parts(task.planes.as_ptr() as *const u8, plane_bytes);
    native.input == task.input
        && native.output == task.output
        && native.bounds == task.bounds
        && native.count == task.count
        && native.plane_count == task.plane_count
        && native.min_size == task.min_size
        && p_a == p_b
}

#[allow(clippy::too_many_arguments)]
unsafe fn main_queue_fixture(
    rvas: &FixtureRvas,
    task: &mut Task,
    far_z: f32,
    no_slots: bool,
    ortho: bool,
    eye: Option<&[f32; 3]>,
    unrecognized_caller: bool,
    alternate_camera: bool,
) -> bool {
    let mut owner = AlignedBuf::<0xc80>::zeroed();
    let mut parent = AlignedBuf::<0xd0>::zeroed();
    let mut camera = AlignedBuf::<0xd0>::zeroed();
    let mut context = AlignedBuf::<16>::zeroed();
    let mut range = AlignedBuf::<0x40>::zeroed();

    let op = owner.as_mut_ptr();
    let pp = parent.as_mut_ptr();
    let cp = camera.as_mut_ptr();
    let xp = context.as_mut_ptr();
    let rp = range.as_mut_ptr();

    *field_mut::<*const f32>(op, 0x18) = task.bounds;
    *field_mut::<usize>(op, 0x30) = 0x1000;
    *field_mut::<usize>(op, 0x34) = 0x1000 + 4 * (task.count as usize);
    *field_mut::<*mut u8>(op, 0x48) = pp;
    *field_mut::<*mut u8>(op, 0x94) = rp;
    *field_mut::<*mut u8>(op, 0xa0) = rp;
    *field_mut::<*mut u32>(pp, 0x48) = task.input;
    *field_mut::<*mut u32>(pp, 0xb8) = task.output;
    *field_mut::<*mut u32>(pp, 0xc8) = task.input;
    *field_mut::<*mut u8>(xp, if alternate_camera { 8 } else { 4 }) = cp;
    *field_mut::<*mut u8>(xp, 12) = op;

    *cp.add(0x10) = u8::from(ortho);
    *field_mut::<f32>(cp, 0x20) = 0.3;
    *field_mut::<f32>(cp, 0x24) = far_z;
    *field_mut::<f32>(cp, 0x28) = 100.0;
    *field_mut::<f32>(cp, 0x2c) = 100.0;
    let normal = 0.70710677f32;
    *field_mut::<f32>(cp, 0x30) = -normal;
    *field_mut::<f32>(cp, 0x34) = -normal;
    *field_mut::<f32>(cp, 0x38) = normal;
    *field_mut::<f32>(cp, 0x3c) = -normal;
    *field_mut::<f32>(cp, 0x40) = normal;
    *field_mut::<f32>(cp, 0x44) = -normal;
    *field_mut::<f32>(cp, 0x48) = -normal;
    *field_mut::<f32>(cp, 0x4c) = -normal;
    for i in 0..4usize {
        *field_mut::<f32>(cp, 0x90 + 20 * i) = 1.0;
        *field_mut::<f32>(cp, 0x50 + 20 * i) = 1.0;
    }
    if let Some(e) = eye {
        std::ptr::copy_nonoverlapping(e.as_ptr() as *const u8, cp.add(0xc0), 12);
        for i in 0..3usize {
            *field_mut::<f32>(cp, 0x80 + 4 * i) = -e[i];
        }
    }
    if no_slots {
        std::ptr::write_bytes(op.add(0x1f4), 1, 8);
    }
    FIXTURE_TASK.with(|c| c.set(std::ptr::null_mut()));
    let base = FIXTURE_ENGINE.load(Ordering::Acquire);
    if unrecognized_caller {
        type CreateFn = unsafe extern "thiscall" fn(
            *mut c_void,
            *mut c_void,
            *mut c_void,
            *const f32,
            u32,
            *const f32,
            *mut c_void,
            f32,
            u32,
            u32,
            u32,
        ) -> u32;
        let create: CreateFn = std::mem::transmute(base.add(rvas.combined));
        create(
            op.cast(),
            pp.add(0xb0).cast(),
            pp.add(0xc0).cast(),
            task.planes.as_ptr(),
            6,
            cp.add(0xc0) as *const f32,
            op.cast(),
            0.0,
            0,
            0,
            0,
        );
    } else {
        type Submit = unsafe extern "system" fn(*mut c_void, u8);
        let submit: Submit = std::mem::transmute(base.add(rvas.main_submit));
        submit(xp.cast(), 0);
    }
    let ft = FIXTURE_TASK.with(|c| c.get());
    if no_slots {
        return ft.is_null();
    }
    if ft.is_null() {
        return false;
    }
    let native = *(ft as *const Task);
    let valid = native.input == task.input
        && native.output == task.output
        && native.bounds == task.bounds
        && native.count == task.count
        && native.plane_count == 6
        && native.min_size == 0.0
        && *field_mut::<*mut u32>(ft as *mut u8, 0xb0) == task.input
        && *field_mut::<*mut u8>(ft as *mut u8, 0xc0) == op;
    *task = native;
    valid
}

unsafe fn install_queue_fixture(base: *mut u8, rvas: &FixtureRvas) -> bool {
    FIXTURE_ENGINE.store(base, Ordering::Release);
    FIXTURE_WORKER_RVA.store(rvas.worker, Ordering::Release);
    let stubs: [(usize, *mut c_void); 6] = [
        (rvas.scene_owner, scene_owner as *mut c_void),
        (rvas.view_description, view_description as *mut c_void),
        (rvas.job_initialize, job_initialize as *mut c_void),
        (rvas.job_signal, job_signal as *mut c_void),
        (rvas.job_dependency, job_dependency as *mut c_void),
        (rvas.job_schedule, job_schedule as *mut c_void),
    ];
    for (rva, stub) in stubs {
        let mut unused = std::ptr::null_mut();
        let target = base.add(rva).cast();
        if MH_CreateHook(target, stub, &mut unused) != MH_OK || MH_EnableHook(target) != MH_OK {
            return false;
        }
    }
    for opt_rva in [rvas.lock_mutex, rvas.unlock_mutex] {
        if let Some(rva) = opt_rva {
            let mut unused = std::ptr::null_mut();
            let target = base.add(rva).cast();
            if MH_CreateHook(target, mutex_noop as *mut c_void, &mut unused) != MH_OK
                || MH_EnableHook(target) != MH_OK
            {
                return false;
            }
        }
    }
    true
}

unsafe fn run_main_renderer(base: *mut u8, rvas: &FixtureRvas) -> bool {
    let mut errors = 0u32;
    let mut check = |ok: bool, s: &str| {
        if !ok {
            println!("FAIL {s}");
            errors += 1;
        }
    };
    println!("Testing actual main-world combined renderer (v40 regression)");
    let worker: VisibilityFn = std::mem::transmute(base.add(rvas.worker));
    let occluded: OcclusionFn = std::mem::transmute(base.add(rvas.occlusion));
    let mut input: u32 = 3;
    let mut output: [u32; 2] = [0, 0xDEAD_BEEF];
    let mut persistent: u32;
    let mut task = Task {
        input: &mut input,
        output: output.as_mut_ptr(),
        bounds: BOXES.as_ptr(),
        count: 4,
        min_size: 0.0,
        ..Default::default()
    };
    let mut owner = Owner {
        bounds: BOXES.as_ptr(),
        first: 0x1000,
        last: 0x1010,
        ..Default::default()
    };
    let mut volume = Volume {
        planes: [0.0; 36],
        end: std::ptr::null_mut(),
    };
    volume.planes[..24].copy_from_slice(&OCCLUDER);
    volume.end = volume.planes.as_mut_ptr().add(24);
    let mut volumes = Volumes {
        first: &mut volume,
        last: (&mut volume as *mut Volume).add(1),
        capacity: (&mut volume as *mut Volume).add(1),
    };

    configure_engine_visibility(3, 8, 16, 32);
    MH_DisableHook(base.add(rvas.combined).cast());
    check(
        main_queue_fixture(rvas, &mut task, 7500.0, false, false, None, false, false),
        "main constructor payload with missing hook",
    );
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    check(output[0] == 1, "v40 mode=3 still rejects rear world objects");
    MH_EnableHook(base.add(rvas.combined).cast());

    for far_z in [7500.0f32, 100.0, 50.0] {
        check(
            main_queue_fixture(rvas, &mut task, far_z, false, false, None, false, false),
            "main combined constructor payload",
        );
        worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
        check(
            output[0] == 3 && output[1] == 0xDEAD_BEEF && input == 3,
            "main world retains active rear objects and buffer guard",
        );
        persistent = 3;
        occluded(
            (&mut owner as *mut Owner).cast(),
            (&mut volumes as *mut Volumes).cast(),
            output.as_mut_ptr(),
            &mut persistent,
        );
        check(
            output[0] == 3 && persistent == 3,
            "main world also bypasses matching occlusion",
        );
        occluded(
            (&mut owner as *mut Owner).cast(),
            (&mut volumes as *mut Volumes).cast(),
            output.as_mut_ptr(),
            &mut persistent,
        );
        check(output[0] == 0, "combined occlusion ticket consumed once");
    }

    check(
        main_queue_fixture(rvas, &mut task, 50.0, false, false, None, false, true),
        "alternate main camera pointer in cutscene",
    );
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    check(output[0] == 3, "alternate main camera keeps rear objects");

    FIXTURE_RUN_DURING_CREATE.with(|c| c.set(true));
    check(
        main_queue_fixture(rvas, &mut task, 7500.0, false, false, None, false, false),
        "main dispatch before creation returns",
    );
    FIXTURE_RUN_DURING_CREATE.with(|c| c.set(false));
    check(output[0] == 3, "main ticket published before native dispatch");

    check(
        main_queue_fixture(rvas, &mut task, 7500.0, false, false, None, true, false),
        "unrecognized combined caller",
    );
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    check(output[0] == 1, "unrecognized combined caller stays native");

    check(
        main_queue_fixture(rvas, &mut task, 7500.0, true, false, None, false, false),
        "all combined native slots busy",
    );
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    check(output[0] == 1, "failed combined creation leaves no authorization");

    check(
        main_queue_fixture(rvas, &mut task, 7500.0, false, true, None, false, false),
        "native orthographic camera extraction",
    );
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    check(
        current_main_renderer_camera().is_none(),
        "orthographic main view invalidates previous engine camera",
    );
    check(output[0] == 1, "main orthographic camera does not grant rear visibility");

    let eye = [3000.0f32, 80.0, -2000.0];
    let mut moved = [0.0f32; 24];
    for i in 0..24 {
        moved[i] = BOXES[i] + eye[i % 3];
    }
    task.bounds = moved.as_ptr();
    check(
        main_queue_fixture(rvas, &mut task, 50.0, false, false, Some(&eye), false, false),
        "real transformed camera planes at distant origin",
    );
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    let captured = current_main_renderer_camera();
    check(
        captured.as_ref().is_some_and(|c| {
            c.view.m[3][0] == -eye[0]
                && c.view.m[3][2] == -eye[2]
                && c.near_z == 0.3
                && c.far_z == 50.0
                && (c.projection.m[0][0] - 1.0).abs() < 1e-6
        }),
        "native main view and lens copied before the first geometry draw",
    );
    check(output[0] == 3, "main camera cut independent of shader eye");

    configure_engine_visibility(0, 8, 16, 32);
    check(
        main_queue_fixture(rvas, &mut task, 50.0, false, false, Some(&eye), false, false),
        "native main mode",
    );
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    check(output[0] == 1, "mode zero restores native combined frustum");
    check(
        current_main_renderer_camera().is_some(),
        "main camera also available with native visibility",
    );
    invalidate_main_renderer_camera();
    check(
        current_main_renderer_camera().is_none(),
        "no engine camera carried over across Present or reset",
    );
    toggle_engine_visibility();
    check(
        main_queue_fixture(rvas, &mut task, 50.0, false, false, Some(&eye), false, false),
        "main mode after F6",
    );
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    check(output[0] == 3, "F6 re-enables main renderer");

    report_engine_visibility();
    println!("engine main renderer errors={errors}");
    errors == 0
}

unsafe fn match_full_mask(worker: VisibilityFn) -> bool {
    configure_engine_visibility(0, 8, 16, 32);
    const COUNT: u32 = 11136;
    let mut bounds = vec![0.0f32; (COUNT as usize) * 6];
    let words = ((COUNT + 31) / 32) as usize;
    let mut input = vec![0u32; words];
    let mut native = vec![0u32; words + 1];
    let mut copied = vec![0u32; words + 1];
    for (i, w) in input.iter_mut().enumerate() {
        *w = if i % 3 == 0 { !0u32 } else { 0x9249_2492 };
    }
    for i in (0..COUNT as usize).step_by(2) {
        bounds[6 * i + 3] = 2.0;
    }
    let mut task = Task {
        bounds: bounds.as_ptr(),
        input: input.as_mut_ptr(),
        output: native.as_mut_ptr(),
        plane_count: 0,
        ..Default::default()
    };
    for n in [1u32, 31, 32, 33, 11133, COUNT] {
        native.fill(0xDEAD_BEEF);
        copied.copy_from_slice(&native);
        task.count = n;
        worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
        if !copy_visibility_candidates(input.as_ptr(), copied.as_mut_ptr(), n) || copied != native {
            return false;
        }
    }
    let (mut frequency, mut start, mut mid, mut end) = (0i64, 0i64, 0i64, 0i64);
    QueryPerformanceFrequency(&mut frequency);
    const REPEATS: u32 = 2000;
    QueryPerformanceCounter(&mut start);
    for _ in 0..REPEATS {
        worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    }
    QueryPerformanceCounter(&mut mid);
    for _ in 0..REPEATS {
        copy_visibility_candidates(input.as_ptr(), copied.as_mut_ptr(), COUNT);
        std::sync::atomic::compiler_fence(Ordering::SeqCst);
    }
    QueryPerformanceCounter(&mut end);
    let us = 1e6 / ((frequency as f64) * (REPEATS as f64));
    println!(
        "Full-view visibility worker ({COUNT} candidates): native {:.2} us, candidate mask {:.2} us",
        ((mid - start) as f64) * us,
        ((end - mid) as f64) * us
    );
    copied == native
}

unsafe fn run_lighting_preparation(base: *mut u8, rvas: &FixtureRvas) -> bool {
    let mut errors = 0u32;
    let mut check = |ok: bool, s: &str| {
        if !ok {
            println!("FAIL {s}");
            errors += 1;
        }
    };
    let mut unused = std::ptr::null_mut();
    if MH_CreateHook(
        base.add(rvas.empty_light_catalog).cast(),
        empty_light_catalog as *mut c_void,
        &mut unused,
    ) != MH_OK
        || MH_CreateHook(
            base.add(rvas.empty_light_query).cast(),
            empty_light_query as *mut c_void,
            &mut unused,
        ) != MH_OK
        || MH_EnableHook(base.add(rvas.empty_light_catalog).cast()) != MH_OK
        || MH_EnableHook(base.add(rvas.empty_light_query).cast()) != MH_OK
    {
        return false;
    }
    type PrepMesh = unsafe extern "thiscall" fn(*mut c_void, *mut c_void, *mut c_void);
    type PrepObject = unsafe extern "thiscall" fn(*mut c_void, *mut c_void, *mut c_void, u32, u32);
    type SphereFn = unsafe extern "thiscall" fn(*mut c_void, *const f32, f32) -> u8;
    let mesh: PrepMesh = std::mem::transmute(base.add(rvas.prep_mesh));
    let object: PrepObject = std::mem::transmute(base.add(rvas.prep_object));
    let sphere: SphereFn = std::mem::transmute(base.add(rvas.sphere));

    let mut renderer = AlignedBuf::<0x200>::zeroed();
    let mut scene = AlignedBuf::<0x100>::zeroed();
    let mut view = AlignedBuf::<0xd0>::zeroed();
    let mut packets = AlignedBuf::<{ 2 * 0x12c + 4 }>::zeroed();

    let mut scene_list: [*mut c_void; 1] = [scene.as_mut_ptr().cast()];
    *field_mut::<*mut *mut c_void>(renderer.as_mut_ptr(), 0xc0) = scene_list.as_mut_ptr();
    *field_mut::<*mut *mut c_void>(renderer.as_mut_ptr(), 0xc4) = scene_list.as_mut_ptr().add(1);
    *field_mut::<*mut u8>(scene.as_mut_ptr(), 0x54) = packets.as_mut_ptr();
    *field_mut::<*mut u8>(scene.as_mut_ptr(), 0x58) = packets.as_mut_ptr().add(2 * 0x12c);
    *field_mut::<f32>(scene.as_mut_ptr(), 0xf0) = -10.0;
    *field_mut::<f32>(scene.as_mut_ptr(), 0xf4) = 1.0;
    *field_mut::<f32>(view.as_mut_ptr(), 0x20) = 0.3;
    *field_mut::<f32>(view.as_mut_ptr(), 0x24) = 7500.0;
    for i in 0..4usize {
        *field_mut::<f32>(view.as_mut_ptr(), 0x50 + 20 * i) = 1.0;
    }
    let mut mesh_vtable: [*mut c_void; 8] = [std::ptr::null_mut(); 8];
    mesh_vtable[7] = mesh_bounds as *mut c_void;
    let mut shape: *mut *mut c_void = mesh_vtable.as_mut_ptr();
    for j in 0..2usize {
        let p = packets.as_mut_ptr().add(j * 0x12c);
        *field_mut::<*mut *mut *mut c_void>(p, 0x94) = &mut shape;
        for i in 0..4usize {
            *field_mut::<f32>(p, 0xcc + 20 * i) = 1.0;
        }
        *p.add(0x128) = if j != 0 { 0 } else { 2 };
    }
    *field_mut::<u32>(packets.as_mut_ptr(), 2 * 0x12c) = 0xDEAD_BEEF;

    let seed = |packets: &mut AlignedBuf<{ 2 * 0x12c + 4 }>| {
        for j in 0..2usize {
            let p = packets.as_mut_ptr().add(j * 0x12c);
            *p.add(0x12a) = 0x4b;
            *field_mut::<*mut u8>(p, 0x4c) = p.add(0x4c);
            for k in 0..4usize {
                *field_mut::<u32>(p, 8 + 4 * k) = 0xC303_AC21;
            }
            for k in 0..5usize {
                *field_mut::<u32>(p, 0x38 + 4 * k) = 0xDC25_CEED;
            }
        }
    };
    let fresh = |packets: &mut AlignedBuf<{ 2 * 0x12c + 4 }>| -> bool {
        for j in 0..2usize {
            let p = packets.as_mut_ptr().add(j * 0x12c);
            if *p.add(0x12a) != 0x0b || *field_mut::<*mut u8>(p, 0x4c) != p.add(0x38) {
                return false;
            }
        }
        *field_mut::<u32>(packets.as_mut_ptr(), 2 * 0x12c) == 0xDEAD_BEEF
    };

    let renderer_ptr = renderer.as_mut_ptr();
    let view_ptr = view.as_mut_ptr();
    for path in 0..2u32 {
        println!("Testing native light preparation path {path}");
        let prepare = || {
            if path != 0 {
                object(renderer_ptr.cast(), std::ptr::null_mut(), view_ptr.cast(), 0, 1);
            } else {
                mesh(renderer_ptr.cast(), std::ptr::null_mut(), view_ptr.cast());
            }
        };
        configure_engine_visibility(0, 8, 16, 32);
        seed(&mut packets);
        prepare();
        check(
            !fresh(&mut packets) && packets.0[0x12a] == 0x4b,
            "native rear rejection leaves stale light lists (regression baseline)",
        );
        configure_engine_visibility(3, 8, 16, 32);
        seed(&mut packets);
        prepare();
        check(
            fresh(&mut packets),
            "360-degree mode rebuilds both rear light lists and preserves packet flags/guard",
        );
        check(
            sphere(view_ptr.cast(), scene.as_mut_ptr().add(0xe8) as *const f32, 1.0) == 0,
            "unrelated sphere caller still rejects rear object",
        );
        MH_DisableHook(base.add(rvas.sphere).cast());
        seed(&mut packets);
        prepare();
        check(
            !fresh(&mut packets),
            "v38 visibility without preparation fix reproduces stale rear lists",
        );
        MH_EnableHook(base.add(rvas.sphere).cast());
        prepare();
        check(fresh(&mut packets), "new hook repairs v38 stale lists");

        *field_mut::<f32>(scene.as_mut_ptr(), 0xf0) = 10.0;
        configure_engine_visibility(0, 8, 16, 32);
        seed(&mut packets);
        prepare();
        check(fresh(&mut packets), "native front light preparation unchanged");
        check(
            sphere(view_ptr.cast(), scene.as_mut_ptr().add(0xe8) as *const f32, 1.0) != 0,
            "front sphere remains visible",
        );

        *field_mut::<f32>(scene.as_mut_ptr(), 0xf0) = -10.0;
        configure_engine_visibility(3, 8, 16, 32);
        *field_mut::<f32>(scene.as_mut_ptr(), 0xf4) = -1.0;
        seed(&mut packets);
        prepare();
        check(
            !fresh(&mut packets),
            "invalid rear sphere is not added to preparation",
        );

        *field_mut::<f32>(scene.as_mut_ptr(), 0xf4) = f32::NAN;
        let native_nan = sphere(
            view_ptr.cast(),
            scene.as_mut_ptr().add(0xe8) as *const f32,
            *field_mut::<f32>(scene.as_mut_ptr(), 0xf4),
        ) != 0;
        seed(&mut packets);
        prepare();
        check(
            fresh(&mut packets) == native_nan,
            "native NaN result is preserved",
        );

        *field_mut::<f32>(scene.as_mut_ptr(), 0xf4) = 1.0;
        configure_engine_visibility(4, 8, 16, 32);
        toggle_engine_visibility();
        seed(&mut packets);
        prepare();
        check(!fresh(&mut packets), "F6 restores native preparation behavior");
    }

    MH_DisableHook(base.add(rvas.empty_light_catalog).cast());
    MH_RemoveHook(base.add(rvas.empty_light_catalog).cast());
    MH_DisableHook(base.add(rvas.empty_light_query).cast());
    MH_RemoveHook(base.add(rvas.empty_light_query).cast());
    report_engine_visibility();
    println!("engine light preparation errors={errors}");
    errors == 0
}

unsafe fn run(rvas: &FixtureRvas, worker: VisibilityFn, occluded: OcclusionFn) -> bool {
    let mut errors = 0u32;
    let mut check = |ok: bool, s: &str| {
        if !ok {
            println!("FAIL {s}");
            errors += 1;
        }
    };
    let mut input: u32 = 7;
    let mut output: [u32; 2] = [0, 0xDEAD_BEEF];
    let mut persistent: u32 = 7;
    let mut task = Task {
        input: &mut input,
        output: output.as_mut_ptr(),
        bounds: BOXES.as_ptr(),
        count: 4,
        min_size: 1.0,
        ..Default::default()
    };
    task.planes[..24].copy_from_slice(&VIEW_PLANES);
    let mut owner = Owner {
        bounds: BOXES.as_ptr(),
        first: 0x1000,
        last: 0x1010,
        ..Default::default()
    };
    let mut volume = Volume {
        planes: [0.0; 36],
        end: std::ptr::null_mut(),
    };
    volume.planes[..24].copy_from_slice(&OCCLUDER);
    volume.end = volume.planes.as_mut_ptr().add(24);
    let mut volumes = Volumes {
        first: &mut volume,
        last: (&mut volume as *mut Volume).add(1),
        capacity: (&mut volume as *mut Volume).add(1),
    };
    let eye = [0.0f32, 0.0, 0.0];
    publish_engine_visibility_eye(&eye);
    configure_engine_visibility(0, 8, 16, 32);
    check(
        queue_fixture(rvas, &task, 0, false),
        "native renderer constructs expected worker payload",
    );
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    check(
        output[0] == 1 && output[1] == 0xDEAD_BEEF,
        "native front visible / rear rejected / output guard intact",
    );
    occluded(
        (&mut owner as *mut Owner).cast(),
        (&mut volumes as *mut Volumes).cast(),
        output.as_mut_ptr(),
        &mut persistent,
    );
    check(
        output[0] == 0 && persistent == 6,
        "native occlusion clears both masks",
    );

    configure_engine_visibility(3, 8, 16, 32);
    publish_engine_visibility_eye(&eye);
    persistent = 7;
    check(
        queue_fixture(rvas, &task, 0, false),
        "native renderer constructs expected worker payload",
    );
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    check(
        output[0] == 3,
        "full view adds rear but retains native size and inactive candidate tests",
    );
    check(
        task.plane_count == 6 && task.planes[..24] == VIEW_PLANES && input == 7,
        "original task and input unchanged",
    );
    occluded(
        (&mut owner as *mut Owner).cast(),
        (&mut volumes as *mut Volumes).cast(),
        output.as_mut_ptr(),
        &mut persistent,
    );
    check(
        output[0] == 3 && persistent == 7,
        "only matching full-view output bypasses occlusion",
    );
    occluded(
        (&mut owner as *mut Owner).cast(),
        (&mut volumes as *mut Volumes).cast(),
        output.as_mut_ptr(),
        &mut persistent,
    );
    check(output[0] == 0, "authorization consumed once");

    check(queue_fixture(rvas, &task, 0, false), "queued delayed job");
    Sleep(220);
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    check(
        output[0] == 3,
        "queued view survives a slow frame before visibility",
    );
    Sleep(220);
    persistent = 7;
    occluded(
        (&mut owner as *mut Owner).cast(),
        (&mut volumes as *mut Volumes).cast(),
        output.as_mut_ptr(),
        &mut persistent,
    );
    check(
        output[0] == 3 && persistent == 7,
        "occlusion authorization survives a slow frame",
    );

    let mut cinema = task;
    cinema.planes[23] = -50.0;
    check(
        queue_fixture(rvas, &cinema, 1, false),
        "alternate renderer task creation",
    );
    worker((&mut cinema as *mut Task).cast(), std::ptr::null_mut());
    check(output[0] == 3, "cinematic far=50 retains rear candidates");
    cinema.planes[23] = -100.0;
    check(
        queue_fixture(rvas, &cinema, 0, false),
        "native renderer constructs expected worker payload",
    );
    worker((&mut cinema as *mut Task).cast(), std::ptr::null_mut());
    check(output[0] == 3, "cinematic far=100 retains rear candidates");

    let mut cut = cinema;
    let mut cut_bounds = [0.0f32; 24];
    let cut_eye = [3000.0f32, 80.0, -2000.0];
    for i in 0..6usize {
        let p = &cinema.planes[4 * i..4 * i + 4];
        let q = &mut cut.planes[4 * i..4 * i + 4];
        q[0] = p[2];
        q[1] = p[1];
        q[2] = -p[0];
        q[3] = p[3] - q[0] * cut_eye[0] - q[1] * cut_eye[1] - q[2] * cut_eye[2];
    }
    for i in 0..4usize {
        let b = &BOXES[6 * i..6 * i + 6];
        let c = &mut cut_bounds[6 * i..6 * i + 6];
        c[0] = b[2] + cut_eye[0];
        c[1] = b[1] + cut_eye[1];
        c[2] = -b[3] + cut_eye[2];
        c[3] = b[5] + cut_eye[0];
        c[4] = b[4] + cut_eye[1];
        c[5] = -b[0] + cut_eye[2];
    }
    cut.bounds = cut_bounds.as_ptr();
    check(
        queue_fixture(rvas, &cut, 0, false),
        "native renderer constructs expected worker payload",
    );
    worker((&mut cut as *mut Task).cast(), std::ptr::null_mut());
    check(
        output[0] == 3,
        "translated and rotated cinematic camera stays expanded",
    );

    FIXTURE_RUN_DURING_CREATE.with(|c| c.set(true));
    check(
        queue_fixture(rvas, &cinema, 0, false),
        "worker dispatch before Create returns",
    );
    FIXTURE_RUN_DURING_CREATE.with(|c| c.set(false));
    check(
        output[0] == 3,
        "authorization exists before native job dispatch",
    );

    check(
        queue_fixture(rvas, &task, 2, false),
        "unrecognized creation caller remains native",
    );
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    check(output[0] == 1, "unrecognized caller cannot authorize 360 view");

    check(queue_fixture(rvas, &task, 0, false), "prepare one-shot ticket");
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    check(output[0] == 1, "worker authorization is consumed once");

    check(queue_fixture(rvas, &task, 0, false), "prepare exact payload ticket");
    let mut altered = task;
    altered.count = 3;
    worker((&mut altered as *mut Task).cast(), std::ptr::null_mut());
    check(
        output[0] == 1,
        "different candidate count cannot borrow authorization",
    );

    check(queue_fixture(rvas, &task, 0, false), "prepare exact plane ticket");
    let mut altered = task;
    altered.planes[23] = -100.0;
    worker((&mut altered as *mut Task).cast(), std::ptr::null_mut());
    check(
        output[0] == 1,
        "different view planes cannot borrow authorization",
    );

    check(queue_fixture(rvas, &task, 0, false), "prepare reuse ticket");
    check(
        queue_fixture(rvas, &task, 2, false),
        "reuse output in unrelated pass",
    );
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    check(
        output[0] == 1,
        "new unrelated task invalidates previous authorization",
    );

    check(
        queue_fixture(rvas, &task, 0, true),
        "full native job slots preserve failure",
    );
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    check(output[0] == 1, "failed scheduling does not leave a ticket");

    check(
        queue_fixture(rvas, &task, 0, false),
        "native renderer constructs expected worker payload",
    );
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    let mut other = Owner {
        bounds: owner.bounds,
        first: owner.first,
        last: 0x100c,
        ..Default::default()
    };
    occluded(
        (&mut other as *mut Owner).cast(),
        (&mut volumes as *mut Volumes).cast(),
        output.as_mut_ptr(),
        &mut persistent,
    );
    check(output[0] == 0, "other owner count keeps occlusion");

    const MANY_COUNT: u32 = 8193;
    let words = ((MANY_COUNT + 31) / 32) as usize;
    let mut many_bounds = vec![0.0f32; (MANY_COUNT as usize) * 6];
    let mut many_input = vec![0xffff_ffffu32; words];
    let mut many_output = vec![0xDEAD_BEEFu32; words + 1];
    for i in 0..MANY_COUNT as usize {
        many_bounds[i * 6..i * 6 + 6].copy_from_slice(&BOXES[6..12]);
    }
    let mut many = task;
    many.bounds = many_bounds.as_ptr();
    many.count = MANY_COUNT;
    many.input = many_input.as_mut_ptr();
    many.output = many_output.as_mut_ptr();
    for _ in 0..12 {
        publish_engine_visibility_eye(&eye);
        check(
            queue_fixture(rvas, &many, 0, false),
            "native renderer constructs expected worker payload",
        );
        worker((&mut many as *mut Task).cast(), std::ptr::null_mut());
    }
    check(
        many_output[0] == 0xffff_ffff && many_output[words - 1] == 1 && many_output[words] == 0xDEAD_BEEF,
        "8193 rear objects, tail padding, many jobs same frame",
    );

    let mut shadow = task;
    shadow.planes[..24].copy_from_slice(&OCCLUDER);
    check(
        queue_fixture(rvas, &shadow, 0, false),
        "native renderer constructs expected worker payload",
    );
    worker((&mut shadow as *mut Task).cast(), std::ptr::null_mut());
    persistent = 7;
    occluded(
        (&mut owner as *mut Owner).cast(),
        (&mut volumes as *mut Volumes).cast(),
        output.as_mut_ptr(),
        &mut persistent,
    );
    check(output[0] == 0, "orthographic/shadow task keeps occlusion");
    for i in 0..6usize {
        shadow.planes[4 * i + 3] = -1.0;
    }
    check(
        queue_fixture(rvas, &shadow, 0, false),
        "native renderer constructs expected worker payload",
    );
    worker((&mut shadow as *mut Task).cast(), std::ptr::null_mut());
    check(output[0] == 0, "small orthographic volume near camera stays native");

    let different_eye = [100.0f32, 0.0, 0.0];
    publish_engine_visibility_eye(&different_eye);
    check(
        queue_fixture(rvas, &task, 0, false),
        "native renderer constructs expected worker payload",
    );
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    check(output[0] == 3, "camera cut is independent of previous shader eye");

    publish_engine_visibility_eye(&eye);
    Sleep(110);
    check(
        queue_fixture(rvas, &task, 0, false),
        "native renderer constructs expected worker payload",
    );
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    check(
        output[0] == 3,
        "stale shader camera does not disable a verified renderer job",
    );

    let mut auxiliary = task;
    auxiliary.min_size = -1.0;
    check(
        queue_fixture(rvas, &auxiliary, 0, false),
        "native renderer constructs expected worker payload",
    );
    worker((&mut auxiliary as *mut Task).cast(), std::ptr::null_mut());
    check(output[0] == 1, "negative-size auxiliary pass keeps native frustum");

    publish_engine_visibility_eye(&eye);
    static WORKER_ERRORS: AtomicU32 = AtomicU32::new(0);
    WORKER_ERRORS.store(0, Ordering::Relaxed);
    let task_input_addr = task.input as usize;
    let task_bounds_addr = task.bounds as usize;
    let task_planes = task.planes;
    let task_plane_count = task.plane_count;
    let task_count = task.count;
    let task_min_size = task.min_size;
    let worker_addr = worker as usize;
    let rvas_copy = *rvas;
    let mut workers = Vec::with_capacity(8);
    for _ in 0..8 {
        workers.push(thread::spawn(move || unsafe {
            let worker_fn: VisibilityFn = std::mem::transmute(worker_addr);
            let mut out = [0u32; 2];
            let mut local = Task {
                input: task_input_addr as *mut u32,
                output: out.as_mut_ptr(),
                bounds: task_bounds_addr as *const f32,
                count: task_count,
                planes: task_planes,
                plane_count: task_plane_count,
                min_size: task_min_size,
                ..Default::default()
            };
            for _ in 0..100 {
                if !queue_fixture(&rvas_copy, &local, 0, false) {
                    WORKER_ERRORS.fetch_add(1, Ordering::Relaxed);
                }
                worker_fn((&mut local as *mut Task).cast(), std::ptr::null_mut());
                if out[0] != 3 {
                    WORKER_ERRORS.fetch_add(1, Ordering::Relaxed);
                }
            }
        }));
    }
    for w in workers {
        let _ = w.join();
    }
    check(
        WORKER_ERRORS.load(Ordering::Relaxed) == 0,
        "eight concurrent workers keep 360-degree output",
    );

    configure_engine_visibility(4, 8, 16, 32);
    toggle_engine_visibility();
    check(
        queue_fixture(rvas, &task, 0, false),
        "native renderer constructs expected worker payload",
    );
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    check(output[0] == 1, "F6 restores native output");

    toggle_engine_visibility();
    publish_engine_visibility_eye(&eye);
    check(
        queue_fixture(rvas, &task, 0, false),
        "native renderer constructs expected worker payload",
    );
    worker((&mut task as *mut Task).cast(), std::ptr::null_mut());
    check(output[0] == 3, "F6 enables Smart 360 mode (near rear kept)");
    check(engine_visibility_mode() == 4, "F6 cycles 0 -> 4 when Smart360 enabled");

    // V57 Smart 360 live engine verification (distance/size culling, selective occlusion, F6 0<->4, manual mode=3).
    configure_smart360(Smart360Config::default());
    let smart_boxes: [f32; 36] = [
        -1.0, -1.0, 60.0, 1.0, 1.0, 62.0,         // 0: front frustum at 60m (outside 40m bubble)
        -1.0, -1.0, -12.0, 1.0, 1.0, -10.0,       // 1: rear 10m (<40m), r=1.73 (>=0.45m) -> KEEP
        -1.0, -1.0, -160.0, 1.0, 1.0, -158.0,     // 2: rear 158m (150-350m), r=1.73 (<7.5m) -> REJECT in mode=4
        -10.0, -10.0, -180.0, 10.0, 10.0, -160.0, // 3: rear 160m (150-350m), r=17.3 (>=7.5m) -> KEEP in mode=4
        -5.0, -5.0, -850.0, 5.0, 5.0, -840.0,     // 4: rear 840m (>350m), r=8.66 (<20m) -> REJECT in mode=4
        f32::NAN, 0.0, -200.0, 1.0, 1.0, -199.0,  // 5: NaN bounds -> safe fallback KEEP in mode=4
    ];
    let mut smart_input: u32 = 0b11_1111;
    let mut smart_output: [u32; 2] = [0, 0xDEAD_BEEF];
    let mut smart_persistent: u32 = 0b11_1111;
    let mut smart_task = Task {
        input: &mut smart_input,
        output: smart_output.as_mut_ptr(),
        bounds: smart_boxes.as_ptr(),
        count: 6,
        min_size: 0.0,
        ..Default::default()
    };
    smart_task.planes[..24].copy_from_slice(&VIEW_PLANES);
    let mut smart_owner = Owner {
        bounds: smart_boxes.as_ptr(),
        first: 0x1000,
        last: 0x1018,
        ..Default::default()
    };

    configure_engine_visibility(4, 8, 16, 32);
    check(
        queue_fixture(rvas, &smart_task, 0, false),
        "Smart 360 worker payload",
    );
    worker((&mut smart_task as *mut Task).cast(), std::ptr::null_mut());
    check(
        smart_output[0] == 0b10_1011 && smart_output[1] == 0xDEAD_BEEF,
        "Smart 360 keeps front, near rear, large rear, NaN fallback and culls small far rear",
    );
    // Occluder covers [-100..100]^3 -> occludes front box 0 (60m) while Smart 360 preserves rear 1,3,5.
    occluded(
        (&mut smart_owner as *mut Owner).cast(),
        (&mut volumes as *mut Volumes).cast(),
        smart_output.as_mut_ptr(),
        &mut smart_persistent,
    );
    check(
        smart_output[0] == 0b10_1010,
        "Smart 360 preserves native occlusion on non-near front while protecting Smart 360 extras",
    );

    // V57 F6 cycle: 4 -> 0 -> 4 (mode=3 kept for manual INI selection):
    toggle_engine_visibility();
    check(engine_visibility_mode() == 0, "F6 cycles 4 -> 0");
    check(
        queue_fixture(rvas, &smart_task, 0, false),
        "Mode 0 worker payload after F6",
    );
    worker((&mut smart_task as *mut Task).cast(), std::ptr::null_mut());
    check(
        smart_output[0] == 0b00_0001,
        "Mode 0 restores native frustum culling unchanged",
    );

    toggle_engine_visibility();
    check(engine_visibility_mode() == 4, "F6 cycles 0 -> 4");

    // Manual Mode=3 remains unchanged when explicitly configured via INI:
    configure_engine_visibility(3, 8, 16, 32);
    check(
        queue_fixture(rvas, &smart_task, 0, false),
        "Manual Mode 3 worker payload",
    );
    worker((&mut smart_task as *mut Task).cast(), std::ptr::null_mut());
    check(
        smart_output[0] == 0b11_1111,
        "Manual Mode 3 retains all active candidates unchanged",
    );
    configure_engine_visibility(0, 8, 16, 32);

    report_engine_visibility();
    println!("engine visibility errors={errors}");
    errors == 0
}

fn main() -> ExitCode {
    set_log_to_stdout(true);
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        println!("Pass the verified prototypeenginef.dll path");
        return ExitCode::from(2);
    }
    let Ok(cpath) = CString::new(args[1].as_str()) else {
        return ExitCode::from(2);
    };
    unsafe {
        let engine = LoadLibraryExA(
            cpath.as_ptr() as *const u8,
            std::ptr::null_mut(),
            DONT_RESOLVE_DLL_REFERENCES,
        );
        if engine.is_null() {
            return ExitCode::from(3);
        }
        let layout = resolve_engine_layout(engine);
        let (Some(camera_rva), Some(visibility)) = (layout.camera_rva, layout.visibility) else {
            FreeLibrary(engine);
            return ExitCode::from(3);
        };
        let rvas = if module_matches_sha256(engine, ENGINE_SHA256_D331) {
            &FIXTURE_D331
        } else if module_matches_sha256(engine, ENGINE_SHA256_18E4) {
            &FIXTURE_18E4
        } else {
            FreeLibrary(engine);
            return ExitCode::from(3);
        };
        MH_Initialize();
        install_engine_visibility_hooks(engine, &visibility);
        if !install_main_renderer_camera(engine, camera_rva) {
            return ExitCode::from(4);
        }
        let base = engine as *mut u8;
        if !install_queue_fixture(base, rvas) {
            println!("Queue fixture hooks failed");
            return ExitCode::from(4);
        }
        // This fixture bypasses the D3D9 bridge that activates the world camera in game.
        set_world_camera_active(true);
        let lighting_ok = run_lighting_preparation(base, rvas);
        let main_ok = run_main_renderer(base, rvas);
        let worker: VisibilityFn = std::mem::transmute(base.add(rvas.worker));
        let mask_ok = match_full_mask(worker);
        let ok = run(rvas, worker, std::mem::transmute(base.add(rvas.occlusion)))
            && lighting_ok
            && main_ok
            && mask_ok;
        set_world_camera_active(false);
        MH_Uninitialize();
        FreeLibrary(engine);
        if ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        }
    }
}
