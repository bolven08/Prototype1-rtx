use crate::bridge::particle_probe::{
    can_observe_particle_buffer_writes, set_particle_buffer_write_observer,
};
use crate::bridge::submission_diagnostics::{
    has_game_query_for_particle_replay, set_submission_query_end_callback,
};
use crate::ffi::d3d9::{
    com_release, com_vtable, dev_create_index_buffer, dev_create_state_block,
    dev_draw_indexed_primitive, dev_draw_primitive, dev_get_depth_stencil_surface,
    dev_get_indices, dev_get_render_state, dev_get_render_target, dev_get_scissor_rect,
    dev_get_stream_source, dev_get_stream_source_freq, dev_get_vertex_declaration,
    dev_get_viewport, dev_set_render_state, dev_set_scissor_rect, dev_set_viewport, failed,
    ib_get_desc, state_block_apply, succeeded, vb_get_desc, vdecl_get_declaration,
    D3DFMT_INDEX16, D3DFMT_INDEX32, D3DINDEXBUFFER_DESC, D3DLOCK_DISCARD, D3DLOCK_READONLY,
    D3DPOOL_MANAGED, D3DPRIMITIVETYPE, D3DRS_SCISSORTESTENABLE, D3DSBT_ALL, D3DUSAGE_WRITEONLY,
    D3DVERTEXBUFFER_DESC, D3DVERTEXELEMENT9, D3DVIEWPORT9, DWORD, HRESULT, IDirect3DDevice9,
    IDirect3DIndexBuffer9, IDirect3DStateBlock9, IDirect3DSurface9, IDirect3DVertexBuffer9,
    IDirect3DVertexDeclaration9, INT, MAXD3DDECLLENGTH, UINT,
};
use crate::ffi::minhook::{MH_CreateHook, MH_DisableHook, MH_EnableHook, MH_RemoveHook, MH_OK};
use crate::log_msg;
use crate::policy::particle_replay_ranges::{
    particle_declaration_type_bytes, particle_element_count, particle_element_range,
    particle_write_touches, ParticleByteRange,
};
use std::cell::Cell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, AtomicUsize, Ordering};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;

#[derive(Clone, Copy, Debug, Default)]
pub struct ParticleQueryReplayStats {
    pub queued: u64,
    pub replayed: u64,
    pub invalidated: u64,
    pub discarded: u64,
    pub failed: u64,
    pub unrelated_writes: u64,
    pub discard_writes: u64,
}

struct TrackedRange {
    begin: AtomicU64,
    end: AtomicU64,
}

impl TrackedRange {
    const fn new() -> Self {
        Self {
            begin: AtomicU64::new(0),
            end: AtomicU64::new(0),
        }
    }
    fn set(&self, r: ParticleByteRange) {
        self.begin.store(r.begin, Ordering::Relaxed);
        self.end.store(r.end, Ordering::Relaxed);
    }
    fn get(&self) -> ParticleByteRange {
        ParticleByteRange {
            begin: self.begin.load(Ordering::Relaxed),
            end: self.end.load(Ordering::Relaxed),
        }
    }
}

struct Entry {
    state: *mut IDirect3DStateBlock9,
    target: *mut IDirect3DSurface9,
    depth: *mut IDirect3DSurface9,
    vb: *mut IDirect3DVertexBuffer9,
    ib: *mut IDirect3DIndexBuffer9,
    vb_id: AtomicUsize,
    ib_id: AtomicUsize,
    valid: AtomicBool,
    vertex_range: TrackedRange,
    index_range: TrackedRange,
    viewport: D3DVIEWPORT9,
    prim_type: D3DPRIMITIVETYPE,
    indexed: bool,
    base: INT,
    minimum: UINT,
    vertices: UINT,
    start: UINT,
    primitives: UINT,
}

impl Entry {
    const fn new() -> Self {
        Self {
            state: std::ptr::null_mut(),
            target: std::ptr::null_mut(),
            depth: std::ptr::null_mut(),
            vb: std::ptr::null_mut(),
            ib: std::ptr::null_mut(),
            vb_id: AtomicUsize::new(0),
            ib_id: AtomicUsize::new(0),
            valid: AtomicBool::new(false),
            vertex_range: TrackedRange::new(),
            index_range: TrackedRange::new(),
            viewport: D3DVIEWPORT9 {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
                min_z: 0.0,
                max_z: 0.0,
            },
            prim_type: 0,
            indexed: false,
            base: 0,
            minimum: 0,
            vertices: 0,
            start: 0,
            primitives: 0,
        }
    }

    unsafe fn clear(&mut self) {
        self.vb_id.store(0, Ordering::Release);
        self.ib_id.store(0, Ordering::Release);
        self.valid.store(false, Ordering::Release);
        if !self.state.is_null() {
            com_release(self.state);
            self.state = std::ptr::null_mut();
        }
        if !self.target.is_null() {
            com_release(self.target);
            self.target = std::ptr::null_mut();
        }
        if !self.depth.is_null() {
            com_release(self.depth);
            self.depth = std::ptr::null_mut();
        }
        if !self.vb.is_null() {
            com_release(self.vb);
            self.vb = std::ptr::null_mut();
        }
        if !self.ib.is_null() {
            com_release(self.ib);
            self.ib = std::ptr::null_mut();
        }
    }
}

const MAX_ENTRIES: usize = 32;
static mut ENTRIES: [Entry; MAX_ENTRIES] = [const { Entry::new() }; MAX_ENTRIES];
static mut COUNT: usize = 0;
static mut FRAME_QUEUED: u32 = 0;
static mut FRAMES: u32 = 0;
static mut OWNER_THREAD: u32 = 0;
static mut WATCHED: *mut IDirect3DDevice9 = std::ptr::null_mut();
static mut ENABLED: bool = true;
static mut READY: bool = false;
static mut STATS: ParticleQueryReplayStats = ParticleQueryReplayStats {
    queued: 0,
    replayed: 0,
    invalidated: 0,
    discarded: 0,
    failed: 0,
    unrelated_writes: 0,
    discard_writes: 0,
};
static UNRELATED_WRITES: AtomicU64 = AtomicU64::new(0);
static DISCARD_WRITES: AtomicU64 = AtomicU64::new(0);

pub type IndexBufferLockObserver = fn(*mut IDirect3DIndexBuffer9, UINT, UINT, *mut c_void, DWORD);

type IndexLockFn = unsafe extern "system" fn(
    *mut IDirect3DIndexBuffer9,
    UINT,
    UINT,
    *mut *mut c_void,
    DWORD,
) -> HRESULT;
static ORIGINAL_INDEX_LOCK: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static INDEX_LOCK_ADDRESS: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static OWNS_INDEX_HOOK: AtomicBool = AtomicBool::new(false);
static INDEX_LOCK_OBSERVER: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

pub fn set_index_buffer_lock_observer(observer: Option<IndexBufferLockObserver>) {
    let ptr = observer.map_or(std::ptr::null_mut(), |f| f as *mut c_void);
    INDEX_LOCK_OBSERVER.store(ptr, Ordering::Release);
}

pub fn index_lock_hook_address() -> *mut c_void {
    INDEX_LOCK_ADDRESS.load(Ordering::Acquire)
}

thread_local! {
    static REPLAYING: Cell<bool> = const { Cell::new(false) };
}

fn invalidate(buffer: usize, offset: UINT, size: UINT, flags: DWORD) {
    unsafe {
        let entries_ptr = (&raw const ENTRIES) as *const Entry;
        for i in 0..MAX_ENTRIES {
            let e = entries_ptr.add(i);
            if !(*e).valid.load(Ordering::Acquire) {
                continue;
            }
            let vertex = (*e).vb_id.load(Ordering::Acquire) == buffer;
            let index = (*e).ib_id.load(Ordering::Acquire) == buffer;
            if !vertex && !index {
                continue;
            }
            if (vertex && particle_write_touches((*e).vertex_range.get(), offset, size, flags))
                || (index && particle_write_touches((*e).index_range.get(), offset, size, flags))
            {
                if (*e).valid.swap(false, Ordering::AcqRel) && (flags & D3DLOCK_DISCARD) != 0 {
                    DISCARD_WRITES.fetch_add(1, Ordering::Relaxed);
                }
            } else {
                UNRELATED_WRITES.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

fn vertex_write(buffer: *mut IDirect3DVertexBuffer9, offset: UINT, size: UINT, flags: DWORD) {
    invalidate(buffer as usize, offset, size, flags);
}

unsafe extern "system" fn on_index_lock(
    buffer: *mut IDirect3DIndexBuffer9,
    offset: UINT,
    size: UINT,
    data: *mut *mut c_void,
    flags: DWORD,
) -> HRESULT {
    let orig: IndexLockFn = std::mem::transmute(ORIGINAL_INDEX_LOCK.load(Ordering::Acquire));
    let hr = orig(buffer, offset, size, data, flags);
    if succeeded(hr) && (flags & D3DLOCK_READONLY) == 0 {
        invalidate(buffer as usize, offset, size, flags);
        let obs = INDEX_LOCK_OBSERVER.load(Ordering::Acquire);
        if !obs.is_null() && !data.is_null() && !(*data).is_null() {
            let f: IndexBufferLockObserver = std::mem::transmute(obs);
            f(buffer, offset, size, *data, flags);
        }
    }
    hr
}

unsafe fn clear_entries() {
    let entries_ptr = (&raw mut ENTRIES) as *mut Entry;
    for i in 0..MAX_ENTRIES {
        (*entries_ptr.add(i)).clear();
    }
    COUNT = 0;
}

fn flush(device: *mut IDirect3DDevice9) {
    unsafe {
        if COUNT == 0
            || REPLAYING.with(|c| c.get())
            || device != WATCHED
            || GetCurrentThreadId() != OWNER_THREAD
        {
            return;
        }
        let mut restore: *mut IDirect3DStateBlock9 = std::ptr::null_mut();
        let mut target: *mut IDirect3DSurface9 = std::ptr::null_mut();
        let mut depth: *mut IDirect3DSurface9 = std::ptr::null_mut();
        let mut viewport = D3DVIEWPORT9::default();
        let mut scissor = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let mut scissor_enabled = 0u32;
        let saved = succeeded(dev_create_state_block(device, D3DSBT_ALL, &mut restore))
            && !restore.is_null()
            && succeeded(dev_get_render_target(device, 0, &mut target))
            && succeeded(dev_get_viewport(device, &mut viewport))
            && succeeded(dev_get_scissor_rect(device, &mut scissor))
            && succeeded(dev_get_render_state(
                device,
                D3DRS_SCISSORTESTENABLE,
                &mut scissor_enabled,
            ));
        dev_get_depth_stencil_surface(device, &mut depth);
        if !saved {
            STATS.failed += 1;
            clear_entries();
            com_release(restore);
            com_release(target);
            com_release(depth);
            return;
        }

        REPLAYING.with(|c| c.set(true));
        let empty = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let entries_ptr = (&raw const ENTRIES) as *const Entry;
        for i in 0..COUNT {
            let e = &*entries_ptr.add(i);
            if !e.valid.load(Ordering::Acquire) {
                STATS.invalidated += 1;
                continue;
            }
            if e.target != target || e.depth != depth {
                STATS.discarded += 1;
                continue;
            }
            if failed(state_block_apply(e.state))
                || failed(dev_set_viewport(device, &e.viewport))
                || failed(dev_set_scissor_rect(device, &empty))
                || failed(dev_set_render_state(device, D3DRS_SCISSORTESTENABLE, 1))
            {
                STATS.failed += 1;
                break;
            }
            let use_vr_guard =
                crate::bridge::vertex_range_guard::is_vertex_range_guard_initialized();
            if use_vr_guard {
                // StateBlock::Apply restores VB/IB/Decl directly on the D3D9 device bypassing
                // Set* shadow hooks, so invalidate VertexRangeGuard's shadow state first.
                crate::bridge::vertex_range_guard::invalidate_vertex_range_shadow_state();
            }
            let hr = if e.indexed {
                if use_vr_guard {
                    let (vr_guard, plan) =
                        crate::bridge::vertex_range_guard::VertexRangeGuard::prepare_indexed(
                            device,
                            true,
                            0,
                            0,
                            e.prim_type,
                            e.base,
                            e.minimum,
                            e.vertices,
                            e.start,
                            e.primitives,
                        );
                    if plan.skip {
                        drop(vr_guard);
                        STATS.invalidated += 1;
                        continue;
                    }
                    let draw_hr = dev_draw_indexed_primitive(
                        device,
                        plan.prim_type,
                        plan.base_vertex,
                        plan.min_vertex,
                        plan.num_vertices,
                        plan.start_index,
                        plan.prim_count,
                    );
                    drop(vr_guard);
                    draw_hr
                } else {
                    dev_draw_indexed_primitive(
                        device,
                        e.prim_type,
                        e.base,
                        e.minimum,
                        e.vertices,
                        e.start,
                        e.primitives,
                    )
                }
            } else if use_vr_guard {
                let (vr_guard, safe_prims) =
                    crate::bridge::vertex_range_guard::VertexRangeGuard::prepare_non_indexed(
                        device,
                        true,
                        0,
                        0,
                        e.prim_type,
                        e.start,
                        e.primitives,
                    );
                if safe_prims == 0 {
                    drop(vr_guard);
                    STATS.invalidated += 1;
                    continue;
                }
                let draw_hr = dev_draw_primitive(device, e.prim_type, e.start, safe_prims);
                drop(vr_guard);
                draw_hr
            } else {
                dev_draw_primitive(device, e.prim_type, e.start, e.primitives)
            };
            if succeeded(hr) {
                STATS.replayed += 1;
            } else {
                STATS.failed += 1;
            }
        }
        let mut restored = succeeded(state_block_apply(restore));
        restored = succeeded(dev_set_viewport(device, &viewport)) && restored;
        restored = succeeded(dev_set_scissor_rect(device, &scissor)) && restored;
        restored =
            succeeded(dev_set_render_state(device, D3DRS_SCISSORTESTENABLE, scissor_enabled))
                && restored;
        if !restored {
            STATS.failed += 1;
        }
        REPLAYING.with(|c| c.set(false));
        crate::bridge::hooks::invalidate_shadow_render_targets();
        crate::bridge::vertex_range_guard::invalidate_vertex_range_shadow_state();
        clear_entries();
        com_release(restore);
        com_release(target);
        com_release(depth);
    }
}

pub unsafe fn initialize_particle_query_replay(device: *mut IDirect3DDevice9) -> bool {
    if READY {
        return device == WATCHED;
    }
    if device.is_null() {
        return false;
    }
    let mut ib: *mut IDirect3DIndexBuffer9 = std::ptr::null_mut();
    if failed(dev_create_index_buffer(
        device,
        64,
        D3DUSAGE_WRITEONLY,
        D3DFMT_INDEX16,
        D3DPOOL_MANAGED,
        &mut ib,
        std::ptr::null_mut(),
    )) || ib.is_null()
    {
        return false;
    }
    let address = *com_vtable(ib.cast()).add(11);
    let shared_lock = can_observe_particle_buffer_writes(ib as *mut IDirect3DVertexBuffer9);
    com_release(ib);
    if !shared_lock {
        let mut orig: *mut c_void = std::ptr::null_mut();
        let created = MH_CreateHook(address, on_index_lock as *mut c_void, &mut orig);
        if created != MH_OK {
            log_msg!(
                "[V32-QUERY] index write observer unavailable, hook status={created}\n"
            );
            return false;
        }
        ORIGINAL_INDEX_LOCK.store(orig, Ordering::Release);
        if MH_EnableHook(address) != MH_OK {
            MH_RemoveHook(address);
            return false;
        }
        OWNS_INDEX_HOOK.store(true, Ordering::Release);
    }
    INDEX_LOCK_ADDRESS.store(address, Ordering::Release);
    WATCHED = device;
    READY = true;
    set_particle_buffer_write_observer(Some(vertex_write));
    set_submission_query_end_callback(Some(flush));
    log_msg!(
        "[V32-QUERY] deferred particle replay ready; query results unchanged; empty raster scissor\n"
    );
    true
}

pub unsafe fn shutdown_particle_query_replay() {
    set_submission_query_end_callback(None);
    set_particle_buffer_write_observer(None);
    set_index_buffer_lock_observer(None);
    reset_particle_query_replay();
    let addr = INDEX_LOCK_ADDRESS.swap(std::ptr::null_mut(), Ordering::AcqRel);
    if !addr.is_null() && OWNS_INDEX_HOOK.swap(false, Ordering::AcqRel) {
        MH_DisableHook(addr);
        MH_RemoveHook(addr);
    }
    ORIGINAL_INDEX_LOCK.store(std::ptr::null_mut(), Ordering::Release);
    WATCHED = std::ptr::null_mut();
    READY = false;
    OWNER_THREAD = 0;
}

pub unsafe fn reset_particle_query_replay() {
    clear_entries();
    FRAME_QUEUED = 0;
}

pub unsafe fn particle_query_replay_frame() {
    STATS.discarded += COUNT as u64;
    reset_particle_query_replay();
    FRAMES += 1;
    if FRAMES % 300 == 0 {
        let stats = STATS;
        log_msg!(
            "[V33-QUERY] queued={} replayed={} invalidated={} discarded={} failed={} unrelatedWrites={} discardWrites={}\n",
            stats.queued,
            stats.replayed,
            stats.invalidated,
            stats.discarded,
            stats.failed,
            UNRELATED_WRITES.load(Ordering::Relaxed),
            DISCARD_WRITES.load(Ordering::Relaxed)
        );
    }
}

pub unsafe fn set_particle_query_replay_enabled(value: bool) {
    ENABLED = value;
    if !value {
        reset_particle_query_replay();
    }
}

#[inline]
pub fn is_particle_query_replay() -> bool {
    REPLAYING.with(|c| c.get())
}

pub fn get_particle_query_replay_stats() -> ParticleQueryReplayStats {
    unsafe {
        let mut r = STATS;
        r.unrelated_writes = UNRELATED_WRITES.load(Ordering::Relaxed);
        r.discard_writes = DISCARD_WRITES.load(Ordering::Relaxed);
        r
    }
}

pub fn reset_particle_query_replay_stats_for_test() {
    unsafe {
        STATS = ParticleQueryReplayStats::default();
        UNRELATED_WRITES.store(0, Ordering::Relaxed);
        DISCARD_WRITES.store(0, Ordering::Relaxed);
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn queue_particle_query_replay(
    device: *mut IDirect3DDevice9,
    prim_type: D3DPRIMITIVETYPE,
    indexed: bool,
    base: INT,
    minimum: UINT,
    vertices: UINT,
    start: UINT,
    primitives: UINT,
) -> bool {
    if !ENABLED
        || !READY
        || REPLAYING.with(|c| c.get())
        || device != WATCHED
        || primitives == 0
        || !has_game_query_for_particle_replay()
    {
        return false;
    }
    let tid = GetCurrentThreadId();
    if OWNER_THREAD == 0 {
        OWNER_THREAD = tid;
    }
    if OWNER_THREAD != tid || COUNT == MAX_ENTRIES || FRAME_QUEUED >= 128 {
        STATS.discarded += 1;
        return false;
    }
    let e = &mut *((&raw mut ENTRIES) as *mut Entry).add(COUNT);
    e.clear();

    let (mut offset, mut stride, mut frequency) = (0u32, 0u32, 0u32);
    let mut decl: *mut IDirect3DVertexDeclaration9 = std::ptr::null_mut();
    let mut elements = [D3DVERTEXELEMENT9::default(); MAXD3DDECLLENGTH + 1];
    let mut n = elements.len() as UINT;
    let mut valid = succeeded(dev_get_vertex_declaration(device, &mut decl))
        && !decl.is_null()
        && succeeded(vdecl_get_declaration(decl, elements.as_mut_ptr(), &mut n));
    com_release(decl);

    for el in elements.iter().take(n as usize) {
        if !valid {
            break;
        }
        if el.stream != 0 && el.stream != 0xff {
            valid = false;
        }
    }
    valid = valid
        && succeeded(dev_get_stream_source_freq(device, 0, &mut frequency))
        && frequency == 1
        && succeeded(dev_get_stream_source(device, 0, &mut e.vb, &mut offset, &mut stride))
        && can_observe_particle_buffer_writes(e.vb);

    let index_lock_addr = INDEX_LOCK_ADDRESS.load(Ordering::Acquire);
    if indexed {
        valid = valid
            && succeeded(dev_get_indices(device, &mut e.ib))
            && !e.ib.is_null()
            && *com_vtable(e.ib.cast()).add(11) == index_lock_addr;
    }
    for el in elements.iter().take(n as usize) {
        if !valid || el.stream == 0xff {
            break;
        }
        let bytes = particle_declaration_type_bytes(el.type_);
        valid = bytes != 0 && (el.offset as u64) + (bytes as u64) <= (stride as u64);
    }

    let mut vb_desc = D3DVERTEXBUFFER_DESC::default();
    let mut ib_desc = D3DINDEXBUFFER_DESC::default();
    let mut vertex_range = ParticleByteRange::default();
    let mut index_range = ParticleByteRange::default();
    let element_count = particle_element_count(prim_type, primitives);
    valid = valid
        && element_count != 0
        && succeeded(vb_get_desc(e.vb, &mut vb_desc))
        && particle_element_range(
            offset,
            if indexed {
                (base as i64) + (minimum as i64)
            } else {
                start as i64
            },
            if indexed { vertices as u64 } else { element_count },
            stride,
            vb_desc.size,
            &mut vertex_range,
        );
    if indexed {
        valid = valid && succeeded(ib_get_desc(e.ib, &mut ib_desc));
        let index_bytes = match ib_desc.format {
            D3DFMT_INDEX16 => 2,
            D3DFMT_INDEX32 => 4,
            _ => 0,
        };
        valid = valid
            && particle_element_range(0, start as i64, element_count, index_bytes, ib_desc.size, &mut index_range);
        if valid && crate::bridge::vertex_range_guard::is_vertex_range_guard_initialized() {
            valid = crate::bridge::vertex_range_guard::verify_indexed_ib_slice_for_stream0(
                e.ib,
                prim_type,
                base,
                start,
                primitives,
                offset,
                stride,
                vb_desc.size,
            );
        }
    }
    if !valid {
        if STATS.discarded < 5 {
            log_msg!(
                "[V32-QUERY] unsupported input stride={stride} frequency={frequency} vbObserved={} ibObserved={} elements={n}\n",
                can_observe_particle_buffer_writes(e.vb) as i32,
                (!e.ib.is_null() && *com_vtable(e.ib.cast()).add(11) == index_lock_addr) as i32
            );
        }
        e.clear();
        STATS.discarded += 1;
        return false;
    }

    e.vertex_range.set(vertex_range);
    e.index_range.set(index_range);
    e.valid.store(true, Ordering::Release);
    e.vb_id.store(e.vb as usize, Ordering::Release);
    e.ib_id.store(e.ib as usize, Ordering::Release);
    valid = succeeded(dev_get_render_target(device, 0, &mut e.target))
        && !e.target.is_null()
        && succeeded(dev_get_viewport(device, &mut e.viewport))
        && succeeded(dev_create_state_block(device, D3DSBT_ALL, &mut e.state))
        && !e.state.is_null();
    dev_get_depth_stencil_surface(device, &mut e.depth);
    if !valid {
        e.clear();
        STATS.failed += 1;
        return false;
    }
    e.prim_type = prim_type;
    e.indexed = indexed;
    e.base = base;
    e.minimum = minimum;
    e.vertices = vertices;
    e.start = start;
    e.primitives = primitives;
    COUNT += 1;
    FRAME_QUEUED += 1;
    STATS.queued += 1;
    true
}
