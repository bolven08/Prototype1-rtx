use crate::ffi::d3d9::{
    com_release, com_vtable, dev_create_query, dev_get_pixel_shader, dev_get_render_state,
    dev_get_render_target, dev_get_texture, query_get_device, query_get_type, succeeded,
    surf_get_desc, D3DGETDATA_FLUSH, D3DISSUE_BEGIN, D3DISSUE_END, D3DQUERYTYPE,
    D3DQUERYTYPE_EVENT, D3DQUERYTYPE_OCCLUSION, D3DRS_CLIPPLANEENABLE, D3DRS_COLORVERTEX,
    D3DRS_CULLMODE, D3DRS_DIFFUSEMATERIALSOURCE, D3DRS_FOGENABLE, D3DRS_LIGHTING,
    D3DRS_SEPARATEALPHABLENDENABLE, D3DRS_STENCILENABLE, D3DRS_STENCILFAIL, D3DRS_STENCILFUNC,
    D3DRS_STENCILPASS, D3DRS_STENCILZFAIL, D3DRS_ZENABLE, D3DSURFACE_DESC, DWORD, HRESULT,
    IDirect3DBaseTexture9, IDirect3DDevice9, IDirect3DPixelShader9, IDirect3DQuery9,
    IDirect3DSurface9, S_FALSE, S_OK,
};
use crate::ffi::minhook::{MH_CreateHook, MH_DisableHook, MH_EnableHook, MH_RemoveHook, MH_OK};
use crate::log_msg;
use crate::policy::query_observation::QueryObservation;
use crate::sync::{RecursiveMutex, SrwLock};
use std::ffi::c_void;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, Ordering};

pub type SubmissionQueryEndCallback = fn(*mut IDirect3DDevice9);
pub type QueryBarrier = fn();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepthQueryState {
    Unknown,
    Idle,
    Game,
}

static SUBMISSION_ORDER: RecursiveMutex = RecursiveMutex::new();

#[inline]
pub fn submission_order() -> &'static RecursiveMutex {
    &SUBMISSION_ORDER
}

type IssueFn = unsafe extern "system" fn(*mut IDirect3DQuery9, DWORD) -> HRESULT;
type GetDataFn =
    unsafe extern "system" fn(*mut IDirect3DQuery9, *mut c_void, DWORD, DWORD) -> HRESULT;

static ORIGINAL_ISSUE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ISSUE_ADDRESS: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIGINAL_GET_DATA: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static GET_DATA_ADDRESS: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static WATCHED_DEVICE: AtomicPtr<IDirect3DDevice9> = AtomicPtr::new(std::ptr::null_mut());
static AVAILABLE: AtomicBool = AtomicBool::new(false);
static THROTTLE_ENABLED: AtomicBool = AtomicBool::new(true);
static QUERY_END_CALLBACK: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static QUERY_BARRIER: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static QUERIES: SrwLock<QueryObservation> = SrwLock::new(QueryObservation::new());

static CURRENT_FRAME: AtomicU32 = AtomicU32::new(1);
static GETDATA_FORWARDED: AtomicU64 = AtomicU64::new(0);
static GETDATA_THROTTLED: AtomicU64 = AtomicU64::new(0);
static GETDATA_SPIN_BROKEN: AtomicU64 = AtomicU64::new(0);

// V59: Fixed-capacity per-query GetData throttle table (zero heap churn, never AddRefs queries).
// Eliminates Prototype's 70,000-90,000/frame `Query9_GetData` spin-wait storm over the 32-bit
// Remix bridge while forwarding <= 1 genuine bridge query per query per frame.
const MAX_TRACKED_QUERIES: usize = 256;

#[derive(Clone, Copy)]
struct QuerySlot {
    id: usize,
    qtype: D3DQUERYTYPE,
    ours: bool,
    ready: bool,
    last_value: u32,
    last_issue_frame: u32,
    last_poll_frame: u32,
    polls_this_frame: u32,
    polls_since_issue: u32,
    last_touch_seq: u32,
}

impl QuerySlot {
    const EMPTY: Self = Self {
        id: 0,
        qtype: 0,
        ours: false,
        ready: false,
        last_value: 1,
        last_issue_frame: 0,
        last_poll_frame: 0,
        polls_this_frame: 0,
        polls_since_issue: 0,
        last_touch_seq: 0,
    };
}

struct QueryThrottleTable {
    slots: [QuerySlot; MAX_TRACKED_QUERIES],
    touch_seq: u32,
}

impl QueryThrottleTable {
    const fn new() -> Self {
        Self {
            slots: [QuerySlot::EMPTY; MAX_TRACKED_QUERIES],
            touch_seq: 1,
        }
    }

    fn clear(&mut self) {
        self.slots = [QuerySlot::EMPTY; MAX_TRACKED_QUERIES];
        self.touch_seq = 1;
    }

    fn find(&self, id: usize) -> Option<usize> {
        for (i, s) in self.slots.iter().enumerate() {
            if s.id == id {
                return Some(i);
            }
        }
        None
    }

    fn alloc_slot(&mut self, id: usize, qtype: D3DQUERYTYPE, ours: bool) -> usize {
        if let Some(idx) = self.find(id) {
            self.touch_seq = self.touch_seq.wrapping_add(1);
            self.slots[idx].last_touch_seq = self.touch_seq;
            return idx;
        }
        let mut victim = 0usize;
        let mut oldest = u32::MAX;
        for (i, s) in self.slots.iter().enumerate() {
            if s.id == 0 {
                victim = i;
                break;
            }
            if s.last_touch_seq < oldest {
                oldest = s.last_touch_seq;
                victim = i;
            }
        }
        self.touch_seq = self.touch_seq.wrapping_add(1);
        self.slots[victim] = QuerySlot {
            id,
            qtype,
            ours,
            ready: false,
            last_value: 1,
            last_issue_frame: 0,
            last_poll_frame: 0,
            polls_this_frame: 0,
            polls_since_issue: 0,
            last_touch_seq: self.touch_seq,
        };
        victim
    }
}

static QUERY_TABLE: SrwLock<QueryThrottleTable> = SrwLock::new(QueryThrottleTable::new());

#[inline]
unsafe fn write_query_result(data: *mut c_void, size: DWORD, value: u32) {
    if data.is_null() || size == 0 {
        return;
    }
    if size >= 4 {
        *(data as *mut u32) = value;
    } else if size == 1 {
        *(data as *mut u8) = if value != 0 { 1 } else { 0 };
    }
}

#[inline]
unsafe fn read_query_result(data: *const c_void, size: DWORD) -> u32 {
    if data.is_null() || size == 0 {
        return 1;
    }
    if size >= 4 {
        *(data as *const u32)
    } else {
        *(data as *const u8) as u32
    }
}

unsafe fn lookup_or_probe_query(query: *mut IDirect3DQuery9) -> (D3DQUERYTYPE, bool) {
    let id = query as usize;
    {
        let table = QUERY_TABLE.read();
        if let Some(idx) = table.find(id) {
            let s = table.slots[idx];
            return (s.qtype, s.ours);
        }
    }
    let qtype = query_get_type(query);
    let mut device: *mut IDirect3DDevice9 = std::ptr::null_mut();
    let ours = succeeded(query_get_device(query, &mut device))
        && device == WATCHED_DEVICE.load(Ordering::Relaxed);
    if !device.is_null() {
        com_release(device);
    }
    let mut table = QUERY_TABLE.write();
    table.alloc_slot(id, qtype, ours);
    (qtype, ours)
}

unsafe extern "system" fn on_issue(query: *mut IDirect3DQuery9, flags: DWORD) -> HRESULT {
    let _order = submission_order().lock();
    let barrier = QUERY_BARRIER.load(Ordering::Relaxed);
    if !barrier.is_null() {
        let f: QueryBarrier = std::mem::transmute(barrier);
        f();
    }
    let orig: IssueFn = std::mem::transmute(ORIGINAL_ISSUE.load(Ordering::Acquire));
    let hr = orig(query, flags);
    if succeeded(hr) {
        let (qtype, ours) = lookup_or_probe_query(query);
        if ours {
            if flags == D3DISSUE_END {
                let frame = CURRENT_FRAME.load(Ordering::Relaxed);
                let mut table = QUERY_TABLE.write();
                let idx = table.alloc_slot(query as usize, qtype, true);
                let s = &mut table.slots[idx];
                s.last_issue_frame = frame;
                s.polls_this_frame = 0;
                s.polls_since_issue = 0;
                s.ready = false;
            }
            if qtype == D3DQUERYTYPE_OCCLUSION {
                let finished = {
                    let mut q = QUERIES.write();
                    let id = query as usize;
                    if flags == D3DISSUE_BEGIN {
                        q.begin(id);
                    } else if flags == D3DISSUE_END {
                        q.end(id);
                    }
                    flags == D3DISSUE_END
                        && q.size == 0
                        && q.overflow == 0
                        && q.unmatched_ends == 0
                };
                if finished {
                    let cb = QUERY_END_CALLBACK.load(Ordering::Acquire);
                    if !cb.is_null() {
                        let f: SubmissionQueryEndCallback = std::mem::transmute(cb);
                        f(WATCHED_DEVICE.load(Ordering::Relaxed));
                    }
                }
            }
        }
    }
    hr
}

unsafe extern "system" fn on_get_data(
    query: *mut IDirect3DQuery9,
    data: *mut c_void,
    size: DWORD,
    flags: DWORD,
) -> HRESULT {
    let orig: GetDataFn = std::mem::transmute(ORIGINAL_GET_DATA.load(Ordering::Acquire));
    if !THROTTLE_ENABLED.load(Ordering::Relaxed)
        || crate::bridge::sun_bridge::is_vanilla_passthrough_active()
        || query.is_null()
    {
        return orig(query, data, size, flags);
    }

    let id = query as usize;
    // Never interfere with our own internal plugin rasterization query if anything polls it.
    if QUERIES.read().plugin == id {
        return orig(query, data, size, flags);
    }

    let (qtype, ours) = lookup_or_probe_query(query);
    if !ours {
        return orig(query, data, size, flags);
    }

    let frame = CURRENT_FRAME.load(Ordering::Relaxed);
    let flush_wait = (flags & D3DGETDATA_FLUSH) != 0;

    // Fast decision under short write lock; NEVER hold lock across `orig()` bridge call.
    enum Action {
        Forward,
        ReturnOk(u32),
        ReturnFalse,
    }

    let action = {
        let mut table = QUERY_TABLE.write();
        let idx = table.alloc_slot(id, qtype, true);
        let s = &mut table.slots[idx];
        if s.last_poll_frame != frame {
            s.last_poll_frame = frame;
            s.polls_this_frame = 0;
        }
        s.polls_this_frame = s.polls_this_frame.saturating_add(1);
        s.polls_since_issue = s.polls_since_issue.saturating_add(1);

        if qtype == D3DQUERYTYPE_EVENT {
            if s.ready {
                Action::ReturnOk(1)
            } else if s.polls_this_frame == 1 && !flush_wait {
                Action::Forward
            } else {
                // Event queries with D3DGETDATA_FLUSH or repeated same-frame polls:
                // return signaled immediately to prevent cross-process IPC spin stalls.
                s.ready = true;
                s.last_value = 1;
                Action::ReturnOk(1)
            }
        } else if qtype == D3DQUERYTYPE_OCCLUSION {
            if s.ready {
                Action::ReturnOk(s.last_value)
            } else if s.polls_this_frame == 1 {
                // Allow at most 1 genuine bridge poll per query per frame.
                Action::Forward
            } else if flush_wait || s.polls_this_frame >= 2 {
                // Game is spinning inside the same frame waiting for async bridge reply.
                // Return cached visible pixel count (>= 1) so the game never stalls or
                // falsely occludes buildings/roads/lights while waiting on the 32-bit bridge.
                let val = s.last_value.max(1);
                s.ready = true;
                s.last_value = val;
                GETDATA_SPIN_BROKEN.fetch_add(1, Ordering::Relaxed);
                Action::ReturnOk(val)
            } else {
                Action::ReturnFalse
            }
        } else {
            Action::Forward
        }
    };

    match action {
        Action::ReturnOk(val) => {
            GETDATA_THROTTLED.fetch_add(1, Ordering::Relaxed);
            write_query_result(data, size, val);
            S_OK
        }
        Action::ReturnFalse => {
            GETDATA_THROTTLED.fetch_add(1, Ordering::Relaxed);
            S_FALSE
        }
        Action::Forward => {
            GETDATA_FORWARDED.fetch_add(1, Ordering::Relaxed);
            let hr = orig(query, data, size, flags);
            if hr == S_OK {
                let val = read_query_result(data, size);
                let mut table = QUERY_TABLE.write();
                if let Some(idx) = table.find(id) {
                    let s = &mut table.slots[idx];
                    s.ready = true;
                    s.last_value = val;
                }
            }
            hr
        }
    }
}

pub fn set_query_throttle_enabled(enabled: bool) {
    THROTTLE_ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn query_throttle_enabled() -> bool {
    THROTTLE_ENABLED.load(Ordering::Relaxed)
}

pub fn submission_diagnostics_frame(frame: u32) {
    CURRENT_FRAME.store(frame.max(1), Ordering::Relaxed);
    if frame != 0 && frame % 300 == 0 {
        let fwd = GETDATA_FORWARDED.swap(0, Ordering::Relaxed);
        let thr = GETDATA_THROTTLED.swap(0, Ordering::Relaxed);
        let brk = GETDATA_SPIN_BROKEN.swap(0, Ordering::Relaxed);
        if fwd != 0 || thr != 0 {
            log_msg!(
                "[V59-QUERY-THROTTLE] enabled={} forwarded={} throttled={} spinBroken={} (avgFwdPerFrame={:.1})\n",
                THROTTLE_ENABLED.load(Ordering::Relaxed) as i32,
                fwd,
                thr,
                brk,
                fwd as f64 / 300.0
            );
        }
    }
}

pub fn query_throttle_counters() -> (u64, u64, u64) {
    (
        GETDATA_FORWARDED.load(Ordering::Relaxed),
        GETDATA_THROTTLED.load(Ordering::Relaxed),
        GETDATA_SPIN_BROKEN.load(Ordering::Relaxed),
    )
}

fn counts() -> (u32, u32, u32, u32) {
    let q = QUERIES.read();
    (q.count(false), q.count(true), q.overflow, q.unmatched_ends)
}

pub fn set_submission_query_end_callback(callback: Option<SubmissionQueryEndCallback>) {
    let ptr = callback.map_or(std::ptr::null_mut(), |f| f as *mut c_void);
    QUERY_END_CALLBACK.store(ptr, Ordering::Release);
}

pub fn set_submission_query_barrier(callback: Option<QueryBarrier>) {
    let ptr = callback.map_or(std::ptr::null_mut(), |f| f as *mut c_void);
    QUERY_BARRIER.store(ptr, Ordering::Release);
}

pub fn current_depth_query_state() -> DepthQueryState {
    let (game, plugin, overflow, unmatched) = counts();
    if !AVAILABLE.load(Ordering::Relaxed) || plugin != 0 || overflow != 0 || unmatched != 0 {
        return DepthQueryState::Unknown;
    }
    if game != 0 {
        DepthQueryState::Game
    } else {
        DepthQueryState::Idle
    }
}

pub fn has_game_query_for_particle_replay() -> bool {
    current_depth_query_state() == DepthQueryState::Game
}

pub fn can_start_depth_only_query() -> bool {
    current_depth_query_state() == DepthQueryState::Idle
}

pub unsafe fn initialize_submission_diagnostics(device: *mut IDirect3DDevice9) -> bool {
    AVAILABLE.store(false, Ordering::Relaxed);
    WATCHED_DEVICE.store(device, Ordering::Relaxed);
    reset_submission_diagnostics();
    if device.is_null() {
        return false;
    }
    let mut query: *mut IDirect3DQuery9 = std::ptr::null_mut();
    if !succeeded(dev_create_query(device, D3DQUERYTYPE_OCCLUSION, &mut query)) || query.is_null() {
        return false;
    }
    let vtable = com_vtable(query.cast());
    let issue_addr = *vtable.add(6);
    let get_data_addr = *vtable.add(7);
    com_release(query);

    let existing = ISSUE_ADDRESS.load(Ordering::Acquire);
    if !existing.is_null() {
        let ok = existing == issue_addr;
        AVAILABLE.store(ok, Ordering::Relaxed);
        return ok;
    }
    let mut orig_issue: *mut c_void = std::ptr::null_mut();
    if MH_CreateHook(issue_addr, on_issue as *mut c_void, &mut orig_issue) != MH_OK {
        return false;
    }
    ORIGINAL_ISSUE.store(orig_issue, Ordering::Release);
    if MH_EnableHook(issue_addr) != MH_OK {
        MH_RemoveHook(issue_addr);
        return false;
    }
    ISSUE_ADDRESS.store(issue_addr, Ordering::Release);

    // V59: Also hook IDirect3DQuery9::GetData (slot 7) to throttle spin-wait storms.
    let mut get_data_hooked = false;
    if !get_data_addr.is_null() && GET_DATA_ADDRESS.load(Ordering::Acquire).is_null() {
        let mut orig_gd: *mut c_void = std::ptr::null_mut();
        if MH_CreateHook(get_data_addr, on_get_data as *mut c_void, &mut orig_gd) == MH_OK {
            ORIGINAL_GET_DATA.store(orig_gd, Ordering::Release);
            if MH_EnableHook(get_data_addr) == MH_OK {
                GET_DATA_ADDRESS.store(get_data_addr, Ordering::Release);
                get_data_hooked = true;
            } else {
                MH_RemoveHook(get_data_addr);
                ORIGINAL_GET_DATA.store(std::ptr::null_mut(), Ordering::Release);
            }
        }
    } else if !GET_DATA_ADDRESS.load(Ordering::Acquire).is_null() {
        get_data_hooked = true;
    }

    AVAILABLE.store(true, Ordering::Release);
    log_msg!(
        "[V31-SUBMIT] query Issue observation ready; V59 GetData spin-throttle hooked={}\n",
        get_data_hooked as i32
    );
    true
}

pub fn reset_submission_diagnostics() {
    *QUERIES.write() = QueryObservation::new();
    QUERY_TABLE.write().clear();
}

pub unsafe fn shutdown_submission_diagnostics() {
    QUERY_END_CALLBACK.store(std::ptr::null_mut(), Ordering::Release);
    QUERY_BARRIER.store(std::ptr::null_mut(), Ordering::Release);
    let addr = ISSUE_ADDRESS.swap(std::ptr::null_mut(), Ordering::AcqRel);
    if !addr.is_null() {
        MH_DisableHook(addr);
        MH_RemoveHook(addr);
    }
    let gd_addr = GET_DATA_ADDRESS.swap(std::ptr::null_mut(), Ordering::AcqRel);
    if !gd_addr.is_null() {
        MH_DisableHook(gd_addr);
        MH_RemoveHook(gd_addr);
    }
    ORIGINAL_ISSUE.store(std::ptr::null_mut(), Ordering::Release);
    ORIGINAL_GET_DATA.store(std::ptr::null_mut(), Ordering::Release);
    WATCHED_DEVICE.store(std::ptr::null_mut(), Ordering::Release);
    AVAILABLE.store(false, Ordering::Relaxed);
    reset_submission_diagnostics();
}

pub fn mark_plugin_raster_query(query: *mut IDirect3DQuery9) {
    QUERIES.write().plugin = query as usize;
}

pub unsafe fn dump_submission_state<W: Write>(out: &mut W, device: *mut IDirect3DDevice9) {
    let (game, plugin, overflow, unmatched) = counts();
    let _ = writeln!(
        out,
        " SUBMISSION queriesKnown={} gameQueries={} pluginQueries={} overflow={} unmatchedEnds={}",
        AVAILABLE.load(Ordering::Relaxed) as i32,
        game,
        plugin,
        overflow,
        unmatched
    );
    const STATES: [u32; 12] = [
        D3DRS_STENCILENABLE,
        D3DRS_STENCILFUNC,
        D3DRS_STENCILZFAIL,
        D3DRS_STENCILPASS,
        D3DRS_STENCILFAIL,
        D3DRS_CLIPPLANEENABLE,
        D3DRS_CULLMODE,
        D3DRS_FOGENABLE,
        D3DRS_LIGHTING,
        D3DRS_COLORVERTEX,
        D3DRS_DIFFUSEMATERIALSOURCE,
        D3DRS_SEPARATEALPHABLENDENABLE,
    ];
    for rs in STATES {
        let mut value = 0u32;
        let hr = dev_get_render_state(device, rs, &mut value);
        let _ = writeln!(out, " SUBMISSION_RS id={rs} hr={:08X} value={:08X}", hr as u32, value);
    }
}

pub unsafe fn trace_submission<W: Write>(
    out: &mut W,
    device: *mut IDirect3DDevice9,
    frame: u32,
    sequence: u32,
    original_ps: u64,
    original_vs: u64,
    world: bool,
) {
    let (game, plugin, overflow, _unmatched) = counts();
    let mut target: *mut IDirect3DSurface9 = std::ptr::null_mut();
    let mut desc = D3DSURFACE_DESC::default();
    let mut rt = 0usize;
    if succeeded(dev_get_render_target(device, 0, &mut target)) && !target.is_null() {
        rt = target as usize;
        surf_get_desc(target, &mut desc);
        com_release(target);
    }
    let mut ps: *mut IDirect3DPixelShader9 = std::ptr::null_mut();
    dev_get_pixel_shader(device, &mut ps);
    let ffp = ps.is_null();
    if !ps.is_null() {
        com_release(ps);
    }
    let (mut z, mut stencil, mut func, mut zfail, mut clip) = (0u32, 0u32, 0u32, 0u32, 0u32);
    dev_get_render_state(device, D3DRS_ZENABLE, &mut z);
    dev_get_render_state(device, D3DRS_STENCILENABLE, &mut stencil);
    dev_get_render_state(device, D3DRS_STENCILFUNC, &mut func);
    dev_get_render_state(device, D3DRS_STENCILZFAIL, &mut zfail);
    dev_get_render_state(device, D3DRS_CLIPPLANEENABLE, &mut clip);
    let _ = write!(
        out,
        "{frame},{sequence},{original_ps:016X},{original_vs:016X},{},{},{rt:08X},{},{},{},{game},{plugin},{overflow},{z},{stencil},{func},{zfail},{clip}",
        world as i32,
        ffp as i32,
        desc.width,
        desc.height,
        desc.format
    );
    for i in 0..8 {
        let mut t: *mut IDirect3DBaseTexture9 = std::ptr::null_mut();
        dev_get_texture(device, i, &mut t);
        let _ = write!(out, ",{:08X}", t as usize);
        if !t.is_null() {
            com_release(t);
        }
    }
    let _ = writeln!(out);
}
