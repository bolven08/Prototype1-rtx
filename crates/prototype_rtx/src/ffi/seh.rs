use std::ffi::c_void;

extern "C" {
    fn proto_seh_try(func: extern "C" fn(*mut c_void) -> i32, ctx: *mut c_void) -> i32;
}

extern "fastcall" {
    pub fn proto_hook_lighting_sphere(
        view: *mut c_void,
        edx: *mut c_void,
        center: *const f32,
        radius: f32,
    ) -> u8;

    pub fn proto_hook_create_visibility(
        owner: *mut c_void,
        edx: *mut c_void,
        output: *mut c_void,
        planes: *const f32,
        plane_count: u32,
        eye: *const f32,
        size: f32,
        flags: u32,
    ) -> u32;

    pub fn proto_hook_create_combined_visibility(
        owner: *mut c_void,
        edx: *mut c_void,
        output: *mut c_void,
        persistent: *mut c_void,
        planes: *const f32,
        plane_count: u32,
        eye: *const f32,
        occlusion_owner: *mut c_void,
        size: f32,
        flags: u32,
        arg9: u32,
        arg10: u32,
    ) -> u32;

    pub fn proto_hook_collect_frame_lights(
        lighting_mgr: *mut c_void,
        edx: *mut c_void,
        render_ctx: *mut c_void,
    );
}

/// Runs `f` inside an MSVC `__try` / `__except(EXCEPTION_EXECUTE_HANDLER)` frame.
/// Returns `Ok(ret)` if `f` finished normally, or `Err(())` if a hardware/SEH exception occurred.
///
/// # Safety
/// The closure `f` must not hold non-trivial Rust resources requiring `Drop` if it faults,
/// because SEH unwinds straight back to the C guard without running Rust destructors inside `f`.
#[inline]
pub unsafe fn seh_try<F, R>(f: F) -> Result<R, ()>
where
    F: FnOnce() -> R,
{
    struct State<F, R> {
        func: Option<F>,
        result: Option<R>,
    }

    extern "C" fn trampoline<F: FnOnce() -> R, R>(ctx: *mut c_void) -> i32 {
        unsafe {
            let state = &mut *(ctx as *mut State<F, R>);
            if let Some(func) = state.func.take() {
                state.result = Some(func());
                1
            } else {
                0
            }
        }
    }

    let mut state = State {
        func: Some(f),
        result: None,
    };
    let ok = proto_seh_try(trampoline::<F, R>, (&mut state as *mut State<F, R>).cast());
    if ok != 0 {
        state.result.ok_or(())
    } else {
        Err(())
    }
}
