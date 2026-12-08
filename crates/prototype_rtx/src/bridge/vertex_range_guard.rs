//! Runtime Remix Plus v2 `vertexRange` sanitizer (`[Compatibility] FixVertexBufferRange=1`).
//!
//! Remix Plus v2.0.0 removed `rtx.validateCPUIndexData` and always validates that every
//! RTX-checked `D3DVERTEXELEMENT9` (including `COLOR0` unconditionally) lies strictly inside
//! its bound vertex buffer for the draw's actual index range `[minIndex, maxIndex]`.
//! Draws that violate this check fall back to plain D3D9 rasterization (`rasterFallback`)
//! and disappear from the ray-traced image (roads, distant city blocks, parked car bodies).
//!
//! This guard mirrors Remix Plus v2's exact check with an O(1) fast path (~30 ns, zero locks
//! on valid draws) and surgically repairs only failing draws using RAII state restoration:
//!   1. `COLOR0`-only failures -> swap cached stripped `VertexDeclaration` (no geometry loss).
//!   2. Short secondary streams (`stream > 0`) -> swap cached zero-padded `MANAGED` shadow VB.
//!   3. Out-of-range IB indices / short Stream 0 -> swap cached sanitized `MANAGED` IB keeping
//!      100% of in-range triangles with preserved winding order.
//!   4. Non-indexed `DrawPrimitive` overflow -> clamp `prim_count` to fit Stream 0.

use crate::bridge::particle_probe::{
    particle_probe_lock_address, particle_probe_unlock_address, set_raw_buffer_lock_observers,
};
use crate::bridge::particle_query_replay::{
    index_lock_hook_address, set_index_buffer_lock_observer,
};
use crate::bridge::vram_guard::{
    current_vram_frame, defer_com_release, flush_all_pinned_game_buffers, pin_active_game_ib,
    pin_active_game_vb, DEFAULT_RETIRE_DELAY_FRAMES,
};
use crate::ffi::d3d9::{
    com_add_ref, com_release, com_vtable, dev_create_index_buffer, dev_create_vertex_buffer,
    dev_create_vertex_declaration, dev_get_indices, dev_get_stream_source,
    dev_get_texture_stage_state, dev_get_vertex_declaration, dev_set_indices,
    dev_set_stream_source, dev_set_vertex_declaration, failed, ib_get_desc, ib_lock, ib_unlock,
    res_get_type, succeeded, vb_get_desc, vb_lock, vb_unlock, vdecl_get_declaration, ComRef,
    D3DFMT_INDEX16, D3DFMT_INDEX32, D3DFORMAT, D3DINDEXBUFFER_DESC, D3DLOCK_DISCARD,
    D3DLOCK_READONLY, D3DPOOL, D3DPOOL_DEFAULT, D3DPOOL_MANAGED, D3DPOOL_SYSTEMMEM,
    D3DPRIMITIVETYPE, D3DPT_TRIANGLELIST, D3DRTYPE_INDEXBUFFER, D3DRTYPE_VERTEXBUFFER,
    D3DTSS_TEXCOORDINDEX, D3DUSAGE_DYNAMIC, D3DUSAGE_WRITEONLY, D3DVERTEXBUFFER_DESC,
    D3DVERTEXELEMENT9, DWORD, HRESULT, IDirect3DBaseTexture9, IDirect3DDevice9,
    IDirect3DIndexBuffer9, IDirect3DVertexBuffer9, IDirect3DVertexDeclaration9, INT,
    MAXD3DDECLLENGTH, UINT,
};
use crate::ffi::minhook::{MH_CreateHook, MH_DisableHook, MH_EnableHook, MH_RemoveHook, MH_OK};
use crate::log_msg;
use crate::policy::buffer_keepalive_policy::GAME_BUFFER_KEEPALIVE_FRAMES;
use crate::policy::static_ffp_policy::{
    build_clean_ffp_declaration, classify_decl_for_static_ffp, ffp_decl_active_stream_mask,
    is_buffer_dynamic, should_mark_buffer_permanently_mutated, StaticFfpDeclInfo,
};
use crate::policy::vertex_range_policy::{
    active_checked_stream_mask, check_declared_indexed_ffp_bounds, check_remix_v2_vertex_range,
    check_strict_ffp_blas_bounds, clamp_indexed_primitives_to_ib, extract_decl_elements,
    max_valid_non_indexed_primitives, max_valid_vertex_index, primitive_index_count,
    required_stream_bytes_for_range, sanitize_declared_vertex_range, sanitize_indices_u16,
    sanitize_indices_u32, scan_indices_u16, scan_indices_u32, select_dynamic_ib_lru_victims,
    strip_color0_from_declaration, BoundStreamInfo, CheckedDeclElement, FastPassCache, FastPassKey,
    VertexRangeCheck,
};
use crate::sync::SrwLock;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use windows_sys::Win32::Foundation::HANDLE;

const MAX_DECL_CACHE: usize = 128;
const MAX_VB_META: usize = 65_536;
const MAX_IB_META: usize = 32_768;
const MAX_SLICE_CACHE: usize = 4_096;
const MAX_DYNAMIC_IB_SINGLE_BYTES: usize = 2 * 1024 * 1024;
const MAX_DYNAMIC_IB_TOTAL_BYTES: usize = 4 * 1024 * 1024;
const MAX_PADDED_VB_ENTRIES: usize = 64;
const MAX_PADDED_VB_TOTAL_BYTES: usize = 12 * 1024 * 1024;
const MAX_SANITIZED_IB_ENTRIES: usize = 256;
const MAX_SANITIZED_IB_TOTAL_BYTES: usize = 16 * 1024 * 1024;
const MAX_LOGGED_SAMPLES: usize = 24;

type CreateVbFn = unsafe extern "system" fn(
    *mut IDirect3DDevice9,
    UINT,
    DWORD,
    DWORD,
    D3DPOOL,
    *mut *mut IDirect3DVertexBuffer9,
    *mut HANDLE,
) -> HRESULT;

type CreateIbFn = unsafe extern "system" fn(
    *mut IDirect3DDevice9,
    UINT,
    DWORD,
    D3DFORMAT,
    D3DPOOL,
    *mut *mut IDirect3DIndexBuffer9,
    *mut HANDLE,
) -> HRESULT;

type IbLockFn = unsafe extern "system" fn(
    *mut IDirect3DIndexBuffer9,
    UINT,
    UINT,
    *mut *mut c_void,
    DWORD,
) -> HRESULT;

type IbUnlockFn = unsafe extern "system" fn(*mut IDirect3DIndexBuffer9) -> HRESULT;
type SetDeclFn =
    unsafe extern "system" fn(*mut IDirect3DDevice9, *mut IDirect3DVertexDeclaration9) -> HRESULT;
type SetIndicesFn =
    unsafe extern "system" fn(*mut IDirect3DDevice9, *mut IDirect3DIndexBuffer9) -> HRESULT;
type SetStreamSourceFn = unsafe extern "system" fn(
    *mut IDirect3DDevice9,
    UINT,
    *mut IDirect3DVertexBuffer9,
    UINT,
    UINT,
) -> HRESULT;
type SetTssFn = unsafe extern "system" fn(
    *mut IDirect3DDevice9,
    DWORD,
    crate::ffi::d3d9::D3DTEXTURESTAGESTATETYPE,
    DWORD,
) -> HRESULT;

static ENABLED: AtomicBool = AtomicBool::new(true);
static INITIALIZED: AtomicBool = AtomicBool::new(false);
static WATCHED_DEVICE: AtomicPtr<IDirect3DDevice9> = AtomicPtr::new(std::ptr::null_mut());

static ORIG_CREATE_VB: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_CREATE_IB: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static CREATE_VB_ADDR: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static CREATE_IB_ADDR: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

static ORIG_SET_DECL: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_SET_INDICES: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_SET_STREAM: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static ORIG_SET_TSS: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static SET_DECL_ADDR: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static SET_INDICES_ADDR: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static SET_STREAM_ADDR: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static SET_TSS_ADDR: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

// V59 Option A: Lock-free shadow tracking for decl, IB, streams 0..16, and TCI0.
static SHADOW_HOOKS_ACTIVE: AtomicBool = AtomicBool::new(false);
static SHADOW_DECL_KNOWN: AtomicBool = AtomicBool::new(false);
static SHADOW_DECL_PTR: AtomicUsize = AtomicUsize::new(0);
static SHADOW_IB_KNOWN: AtomicBool = AtomicBool::new(false);
static SHADOW_IB_PTR: AtomicUsize = AtomicUsize::new(0);
static SHADOW_TCI0_KNOWN: AtomicBool = AtomicBool::new(false);
static SHADOW_TCI0_VAL: AtomicU32 = AtomicU32::new(0);
static SHADOW_STREAM_KNOWN: [AtomicBool; 16] = [const { AtomicBool::new(false) }; 16];
static SHADOW_STREAM_VB: [AtomicUsize; 16] = [const { AtomicUsize::new(0) }; 16];
static SHADOW_STREAM_OFF: [AtomicU32; 16] = [const { AtomicU32::new(0) }; 16];
static SHADOW_STREAM_STRIDE: [AtomicU32; 16] = [const { AtomicU32::new(0) }; 16];
static FAST_PASS_GEN: AtomicU32 = AtomicU32::new(1);

pub fn invalidate_vertex_range_shadow_state() {
    SHADOW_DECL_KNOWN.store(false, Ordering::Release);
    SHADOW_IB_KNOWN.store(false, Ordering::Release);
    SHADOW_TCI0_KNOWN.store(false, Ordering::Release);
    for s in 0..16 {
        SHADOW_STREAM_KNOWN[s].store(false, Ordering::Release);
    }
}

pub fn bump_fast_pass_generation() {
    let prev = FAST_PASS_GEN.fetch_add(1, Ordering::AcqRel);
    if prev == u32::MAX - 1 {
        FAST_PASS_GEN.store(1, Ordering::Release);
    }
}

const MAX_EXTRA_BUFFER_LOCK_HOOKS: usize = 8;
static EXTRA_BUF_LOCK_ORIG: [AtomicPtr<c_void>; MAX_EXTRA_BUFFER_LOCK_HOOKS] =
    [const { AtomicPtr::new(std::ptr::null_mut()) }; MAX_EXTRA_BUFFER_LOCK_HOOKS];
static EXTRA_BUF_LOCK_ADDR: [AtomicPtr<c_void>; MAX_EXTRA_BUFFER_LOCK_HOOKS] =
    [const { AtomicPtr::new(std::ptr::null_mut()) }; MAX_EXTRA_BUFFER_LOCK_HOOKS];
static EXTRA_BUF_LOCK_OWNED: [AtomicBool; MAX_EXTRA_BUFFER_LOCK_HOOKS] =
    [const { AtomicBool::new(false) }; MAX_EXTRA_BUFFER_LOCK_HOOKS];

const MAX_EXTRA_BUFFER_UNLOCK_HOOKS: usize = 8;
static EXTRA_BUF_UNLOCK_ORIG: [AtomicPtr<c_void>; MAX_EXTRA_BUFFER_UNLOCK_HOOKS] =
    [const { AtomicPtr::new(std::ptr::null_mut()) }; MAX_EXTRA_BUFFER_UNLOCK_HOOKS];
static EXTRA_BUF_UNLOCK_ADDR: [AtomicPtr<c_void>; MAX_EXTRA_BUFFER_UNLOCK_HOOKS] =
    [const { AtomicPtr::new(std::ptr::null_mut()) }; MAX_EXTRA_BUFFER_UNLOCK_HOOKS];
static EXTRA_BUF_UNLOCK_OWNED: [AtomicBool; MAX_EXTRA_BUFFER_UNLOCK_HOOKS] =
    [const { AtomicBool::new(false) }; MAX_EXTRA_BUFFER_UNLOCK_HOOKS];

const MAX_COVERED_HOOK_ADDRS: usize = 16;
static COVERED_LOCK_ADDRS: [AtomicPtr<c_void>; MAX_COVERED_HOOK_ADDRS] =
    [const { AtomicPtr::new(std::ptr::null_mut()) }; MAX_COVERED_HOOK_ADDRS];
static COVERED_LOCK_COUNT: AtomicUsize = AtomicUsize::new(0);
static COVERED_UNLOCK_ADDRS: [AtomicPtr<c_void>; MAX_COVERED_HOOK_ADDRS] =
    [const { AtomicPtr::new(std::ptr::null_mut()) }; MAX_COVERED_HOOK_ADDRS];
static COVERED_UNLOCK_COUNT: AtomicUsize = AtomicUsize::new(0);
static EXTRA_HOOK_INSTALL_LOCK: SrwLock<()> = SrwLock::new(());

static NEXT_VERSION: AtomicU32 = AtomicU32::new(1);
static FRAMES: AtomicU32 = AtomicU32::new(0);
static ACTIVE_IB_LOCK_COUNT: AtomicU32 = AtomicU32::new(0);
static DYNAMIC_IB_TOUCH_SEQ: AtomicU64 = AtomicU64::new(1);

// Hot-path lock-free counters (reported every 300 frames).
static STAT_CHECKED: AtomicU64 = AtomicU64::new(0);
static STAT_CACHE_HITS: AtomicU64 = AtomicU64::new(0);
static STAT_FAST_PASS: AtomicU64 = AtomicU64::new(0);
static STAT_SLICE_PASS: AtomicU64 = AtomicU64::new(0);
static STAT_FIXED_COLOR_DECL: AtomicU64 = AtomicU64::new(0);
static STAT_FIXED_SHORT_STREAM: AtomicU64 = AtomicU64::new(0);
static STAT_FIXED_INDEX_BUF: AtomicU64 = AtomicU64::new(0);
static STAT_FIXED_NON_INDEXED: AtomicU64 = AtomicU64::new(0);
static STAT_SKIPPED_EMPTY: AtomicU64 = AtomicU64::new(0);
static STAT_UNFIXABLE: AtomicU64 = AtomicU64::new(0);
static STAT_VB_LOCKS: AtomicU64 = AtomicU64::new(0);
static STAT_IB_LOCKS: AtomicU64 = AtomicU64::new(0);
static STAT_MUTATED_MARKED: AtomicU64 = AtomicU64::new(0);

static LAST_REPORTED_STATS: SrwLock<VertexRangeStats> = SrwLock::new(VertexRangeStats {
    checked: 0,
    cache_hits: 0,
    fast_pass: 0,
    slice_pass: 0,
    fixed_color_decl: 0,
    fixed_short_stream: 0,
    fixed_index_buf: 0,
    fixed_non_indexed: 0,
    skipped_empty: 0,
    unfixable: 0,
});

thread_local! {
    static IN_GUARD: Cell<bool> = const { Cell::new(false) };
    static FAST_PASS_CACHE: RefCell<FastPassCache> = RefCell::new(FastPassCache::new());
}

struct InGuardScope;
impl InGuardScope {
    #[inline]
    fn enter() -> Self {
        IN_GUARD.with(|c| c.set(true));
        Self
    }
}
impl Drop for InGuardScope {
    #[inline]
    fn drop(&mut self) {
        IN_GUARD.with(|c| c.set(false));
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VertexRangeStats {
    pub checked: u64,
    pub cache_hits: u64,
    pub fast_pass: u64,
    pub slice_pass: u64,
    pub fixed_color_decl: u64,
    pub fixed_short_stream: u64,
    pub fixed_index_buf: u64,
    pub fixed_non_indexed: u64,
    pub skipped_empty: u64,
    pub unfixable: u64,
}

pub fn get_vertex_range_stats() -> VertexRangeStats {
    VertexRangeStats {
        checked: STAT_CHECKED.load(Ordering::Relaxed),
        cache_hits: STAT_CACHE_HITS.load(Ordering::Relaxed),
        fast_pass: STAT_FAST_PASS.load(Ordering::Relaxed),
        slice_pass: STAT_SLICE_PASS.load(Ordering::Relaxed),
        fixed_color_decl: STAT_FIXED_COLOR_DECL.load(Ordering::Relaxed),
        fixed_short_stream: STAT_FIXED_SHORT_STREAM.load(Ordering::Relaxed),
        fixed_index_buf: STAT_FIXED_INDEX_BUF.load(Ordering::Relaxed),
        fixed_non_indexed: STAT_FIXED_NON_INDEXED.load(Ordering::Relaxed),
        skipped_empty: STAT_SKIPPED_EMPTY.load(Ordering::Relaxed),
        unfixable: STAT_UNFIXABLE.load(Ordering::Relaxed),
    }
}

pub fn last_reported_vertex_range_stats() -> VertexRangeStats {
    let last = *LAST_REPORTED_STATS.read();
    if last.checked > 0 {
        last
    } else {
        get_vertex_range_stats()
    }
}

pub fn reset_vertex_range_stats_for_test() {
    STAT_CHECKED.store(0, Ordering::Relaxed);
    STAT_CACHE_HITS.store(0, Ordering::Relaxed);
    STAT_FAST_PASS.store(0, Ordering::Relaxed);
    STAT_SLICE_PASS.store(0, Ordering::Relaxed);
    STAT_FIXED_COLOR_DECL.store(0, Ordering::Relaxed);
    STAT_FIXED_SHORT_STREAM.store(0, Ordering::Relaxed);
    STAT_FIXED_INDEX_BUF.store(0, Ordering::Relaxed);
    STAT_FIXED_NON_INDEXED.store(0, Ordering::Relaxed);
    STAT_SKIPPED_EMPTY.store(0, Ordering::Relaxed);
    STAT_UNFIXABLE.store(0, Ordering::Relaxed);
}

#[inline]
pub fn set_vertex_range_guard_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Release);
}

#[inline]
pub fn vertex_range_guard_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

#[inline]
pub fn is_vertex_range_guard_initialized() -> bool {
    INITIALIZED.load(Ordering::Acquire)
}

#[inline]
fn sync_active_lock_count(locks: &[ActiveIbLock; 32]) {
    let count = locks.iter().filter(|s| s.ib != 0).count() as u32;
    ACTIVE_IB_LOCK_COUNT.store(count, Ordering::Release);
}

#[derive(Clone, Copy)]
struct VbMeta {
    size: u32,
    usage: DWORD,
    pool: D3DPOOL,
    version: u32,
    write_count: u32,
    last_write_frame: u32,
    last_seen_frame: u32,
    /// True ONLY when observed via `CreateVertexBuffer` or a `Lock` hook.
    /// Lazily synthesized `GetDesc` entries have `registered = false` and are rejected from
    /// `StaticFfpBypass` (`UnverifiedRange` -> `unv`).
    registered: bool,
    ever_drawn: bool,
    /// Permanently true once a non-readonly `Lock` occurs after first draw (or across distinct
    /// frames), regardless of `Pool`/`Usage` (`MutatedBuffer` -> `mut`).
    mutated_after_draw: bool,
    permanently_dynamic: bool,
}

struct IbMeta {
    size: u32,
    format: D3DFORMAT,
    usage: DWORD,
    pool: D3DPOOL,
    version: u32,
    write_count: u32,
    last_write_frame: u32,
    last_seen_frame: u32,
    /// True ONLY when observed via `CreateIndexBuffer` or a `Lock` hook.
    registered: bool,
    ever_drawn: bool,
    /// Permanently true once a non-readonly `Lock` occurs after first draw (or across distinct
    /// frames), regardless of `Pool`/`Usage` (`MutatedBuffer` -> `mut`).
    mutated_after_draw: bool,
    permanently_dynamic: bool,
    global_min: u32,
    global_max: u32,
    has_minmax: bool,
    minmax_scan_attempted: bool,
    dynamic_bytes: Option<Vec<u8>>,
    dynamic_last_touch: AtomicU64,
}

#[derive(Clone, Copy)]
struct ActiveIbLock {
    ib: usize,
    mapped: usize,
    offset: usize,
    size: usize,
    flags: DWORD,
}

impl ActiveIbLock {
    const EMPTY: Self = Self {
        ib: 0,
        mapped: 0,
        offset: 0,
        size: 0,
        flags: 0,
    };
}

struct DeclEntry {
    decl: *mut IDirect3DVertexDeclaration9,
    elements: Vec<CheckedDeclElement>,
    raw: Vec<D3DVERTEXELEMENT9>,
    static_ffp: StaticFfpDeclInfo,
    /// Per-texcoord_index (0..8) active stream mask for the sanitized FFP-only declaration
    /// (`0` if `build_clean_ffp_declaration` rejects that texcoord index).
    clean_ffp_stream_masks: [u16; 8],
    /// Per-texcoord_index (0..8) cached sanitized FFP `IDirect3DVertexDeclaration9` with
    /// shader-only attributes (`TANGENT`/`BINORMAL`/`COLOR1+`/extra `TEXCOORD`s) stripped.
    clean_ffp_decls: [Option<*mut IDirect3DVertexDeclaration9>; 8],
    clean_ffp_attempted: [bool; 8],
    stripped_no_color0: Option<*mut IDirect3DVertexDeclaration9>,
    strip_attempted: bool,
}

unsafe impl Send for DeclEntry {}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct SanitizedIbKey {
    ib: usize,
    version: u32,
    prim_type: u32,
    start_index: u32,
    prim_count: u32,
    min_allowed: i64,
    max_allowed: i64,
}

struct SanitizedIbEntry {
    ib: *mut IDirect3DIndexBuffer9,
    prim_type: D3DPRIMITIVETYPE,
    prim_count: UINT,
    min_index: UINT,
    max_index: UINT,
    bytes: usize,
    last_used_frame: u32,
}

unsafe impl Send for SanitizedIbEntry {}

struct PaddedVbEntry {
    vb: *mut IDirect3DVertexBuffer9,
    bytes: usize,
    last_used_frame: u32,
}

unsafe impl Send for PaddedVbEntry {}

struct GuardState {
    decls: Vec<DeclEntry>,
    vb_meta: HashMap<usize, VbMeta>,
    ib_meta: HashMap<usize, IbMeta>,
    dynamic_ib_bytes_total: usize,
    active_locks: [ActiveIbLock; 32],
    slice_minmax: HashMap<(usize, u32, u32, u32), (u32, u32)>,
    padded_vbs: HashMap<(usize, u32, u32), PaddedVbEntry>,
    padded_vb_bytes_total: usize,
    sanitized_ibs: HashMap<SanitizedIbKey, SanitizedIbEntry>,
    sanitized_ib_bytes_total: usize,
    logged_samples: HashSet<(u64, u64, u32, u16)>,
}

impl GuardState {
    fn new() -> Self {
        Self {
            decls: Vec::new(),
            vb_meta: HashMap::new(),
            ib_meta: HashMap::new(),
            dynamic_ib_bytes_total: 0,
            active_locks: [ActiveIbLock::EMPTY; 32],
            slice_minmax: HashMap::new(),
            padded_vbs: HashMap::new(),
            padded_vb_bytes_total: 0,
            sanitized_ibs: HashMap::new(),
            sanitized_ib_bytes_total: 0,
            logged_samples: HashSet::new(),
        }
    }

    unsafe fn clear_all(&mut self) {
        for d in self.decls.drain(..) {
            for c in d.clean_ffp_decls.into_iter().flatten() {
                com_release(c);
            }
            if let Some(s) = d.stripped_no_color0 {
                com_release(s);
            }
            com_release(d.decl);
        }
        for (_, v) in self.padded_vbs.drain() {
            com_release(v.vb);
        }
        self.padded_vb_bytes_total = 0;
        for (_, s) in self.sanitized_ibs.drain() {
            com_release(s.ib);
        }
        self.sanitized_ib_bytes_total = 0;
        self.vb_meta.clear();
        self.ib_meta.clear();
        self.dynamic_ib_bytes_total = 0;
        self.active_locks = [ActiveIbLock::EMPTY; 32];
        ACTIVE_IB_LOCK_COUNT.store(0, Ordering::Release);
        self.slice_minmax.clear();
        self.logged_samples.clear();
    }
}

static STATE: SrwLock<Option<GuardState>> = SrwLock::new(None);

fn with_state_mut<R>(f: impl FnOnce(&mut GuardState) -> R) -> R {
    let mut guard = STATE.write();
    let st = guard.get_or_insert_with(GuardState::new);
    f(st)
}

#[inline]
fn next_version() -> u32 {
    NEXT_VERSION.fetch_add(1, Ordering::Relaxed).max(1)
}

/// Evicts only cold non-mutated entries when `vb_meta` reaches capacity so sticky
/// `mutated_after_draw` taints AND currently active buffers (`last_seen_frame` within 600 frames)
/// NEVER lose registration or `ever_drawn` during long city-streaming runs.
fn evict_vb_meta_if_full(st: &mut GuardState, incoming_key: usize) -> bool {
    if st.vb_meta.len() < MAX_VB_META || st.vb_meta.contains_key(&incoming_key) {
        return false;
    }
    let now_frame = FRAMES.load(Ordering::Relaxed);
    st.vb_meta.retain(|_, m| {
        m.mutated_after_draw || now_frame.wrapping_sub(m.last_seen_frame) < 600
    });
    if st.vb_meta.len() >= (MAX_VB_META * 3) / 4 {
        let mut cold: Vec<(usize, u32)> = st
            .vb_meta
            .iter()
            .filter(|(_, m)| !m.mutated_after_draw)
            .map(|(&k, m)| (k, now_frame.wrapping_sub(m.last_seen_frame)))
            .collect();
        cold.sort_by(|a, b| b.1.cmp(&a.1));
        let drop_n = cold.len().min(MAX_VB_META / 4);
        for &(k, _) in &cold[..drop_n] {
            st.vb_meta.remove(&k);
        }
    }
    if st.vb_meta.len() >= (MAX_VB_META * 7) / 8 {
        st.vb_meta.clear();
    }
    true
}

/// Evicts only cold non-mutated entries when `ib_meta` reaches capacity while keeping
/// `dynamic_ib_bytes_total` exact and preserving sticky `mutated_after_draw` taints and active IBs.
fn evict_ib_meta_if_full(st: &mut GuardState, incoming_key: usize) -> bool {
    if st.ib_meta.len() < MAX_IB_META || st.ib_meta.contains_key(&incoming_key) {
        return false;
    }
    let now_frame = FRAMES.load(Ordering::Relaxed);
    st.ib_meta.retain(|_, m| {
        if m.mutated_after_draw || now_frame.wrapping_sub(m.last_seen_frame) < 600 {
            true
        } else {
            if let Some(b) = m.dynamic_bytes.take() {
                st.dynamic_ib_bytes_total = st.dynamic_ib_bytes_total.saturating_sub(b.len());
            }
            false
        }
    });
    if st.ib_meta.len() >= (MAX_IB_META * 3) / 4 {
        let mut cold: Vec<(usize, u32)> = st
            .ib_meta
            .iter()
            .filter(|(_, m)| !m.mutated_after_draw)
            .map(|(&k, m)| (k, now_frame.wrapping_sub(m.last_seen_frame)))
            .collect();
        cold.sort_by(|a, b| b.1.cmp(&a.1));
        let drop_n = cold.len().min(MAX_IB_META / 4);
        for &(k, _) in &cold[..drop_n] {
            if let Some(old) = st.ib_meta.remove(&k) {
                if let Some(b) = old.dynamic_bytes {
                    st.dynamic_ib_bytes_total = st.dynamic_ib_bytes_total.saturating_sub(b.len());
                }
            }
        }
    }
    if st.ib_meta.len() >= (MAX_IB_META * 7) / 8 {
        st.ib_meta.clear();
        st.dynamic_ib_bytes_total = 0;
    }
    true
}

/// Marks `ib_key` and every non-zero `vb_key` as `ever_drawn = true` (and periodically refreshes
/// `last_seen_frame` every 120 frames) using an O(1) read-lock fast path.
fn mark_buffers_ever_drawn(ib_key: usize, vb_keys: &[usize]) {
    let now_frame = FRAMES.load(Ordering::Relaxed);
    let needs_mark = {
        let guard = STATE.read();
        let Some(st) = guard.as_ref() else {
            return;
        };
        let ib_needs = ib_key != 0
            && st
                .ib_meta
                .get(&ib_key)
                .is_some_and(|m| !m.ever_drawn || now_frame.wrapping_sub(m.last_seen_frame) >= 120);
        let vb_needs = vb_keys.iter().any(|&k| {
            k != 0
                && st
                    .vb_meta
                    .get(&k)
                    .is_some_and(|m| !m.ever_drawn || now_frame.wrapping_sub(m.last_seen_frame) >= 120)
        });
        ib_needs || vb_needs
    };
    if !needs_mark {
        return;
    }
    with_state_mut(|st| {
        if ib_key != 0 {
            if let Some(m) = st.ib_meta.get_mut(&ib_key) {
                m.ever_drawn = true;
                m.last_seen_frame = now_frame;
            }
        }
        for &k in vb_keys {
            if k != 0 {
                if let Some(m) = st.vb_meta.get_mut(&k) {
                    m.ever_drawn = true;
                    m.last_seen_frame = now_frame;
                }
            }
        }
    });
}

fn record_ib_lock_internal(
    ib: *mut IDirect3DIndexBuffer9,
    offset: UINT,
    size: UINT,
    mapped: *mut c_void,
    flags: DWORD,
) {
    if ib.is_null() || mapped.is_null() || (flags & D3DLOCK_READONLY) != 0 || IN_GUARD.with(|c| c.get())
    {
        return;
    }
    let key = ib as usize;
    let is_ib = {
        let guard = STATE.read();
        match guard.as_ref() {
            Some(st) if st.ib_meta.contains_key(&key) => Some(true),
            Some(st) if st.vb_meta.contains_key(&key) => Some(false),
            _ => None,
        }
    };
    let res_type = if is_ib.is_none() {
        unsafe { res_get_type(ib as *mut IDirect3DBaseTexture9) }
    } else {
        0
    };
    let confirmed_ib = match is_ib {
        Some(v) => v,
        None => res_type == D3DRTYPE_INDEXBUFFER,
    };
    if !confirmed_ib {
        // V60.2+: Non-readonly VB write lock observed — ALWAYS invalidate `FAST_PASS_CACHE`,
        // bump `vb_meta.version`, and PERMANENTLY exclude any buffer mutated after its first
        // draw or rewritten across distinct frames (regardless of Pool/Usage) so it can never
        // re-enter `StaticFfpBypass` / Remix `merged BLAS`.
        STAT_VB_LOCKS.fetch_add(1, Ordering::Relaxed);
        let now_frame = FRAMES.load(Ordering::Relaxed);
        let mut need_desc = false;
        with_state_mut(|st| {
            if let Some(vb_m) = st.vb_meta.get_mut(&key) {
                if should_mark_buffer_permanently_mutated(
                    vb_m.ever_drawn,
                    vb_m.write_count,
                    vb_m.last_write_frame,
                    now_frame,
                ) {
                    if !vb_m.mutated_after_draw {
                        STAT_MUTATED_MARKED.fetch_add(1, Ordering::Relaxed);
                    }
                    vb_m.mutated_after_draw = true;
                    vb_m.permanently_dynamic = true;
                }
                vb_m.version = next_version();
                vb_m.write_count = vb_m.write_count.saturating_add(1);
                vb_m.last_write_frame = now_frame;
                vb_m.last_seen_frame = now_frame;
            } else if is_ib.is_none() && res_type == D3DRTYPE_VERTEXBUFFER {
                need_desc = true;
            }
        });
        if need_desc {
            let mut desc = D3DVERTEXBUFFER_DESC::default();
            if succeeded(unsafe { vb_get_desc(ib as *mut IDirect3DVertexBuffer9, &mut desc) })
                && desc.size > 0
            {
                with_state_mut(|st| {
                    if let Some(vb_m) = st.vb_meta.get_mut(&key) {
                        if should_mark_buffer_permanently_mutated(
                            vb_m.ever_drawn,
                            vb_m.write_count,
                            vb_m.last_write_frame,
                            now_frame,
                        ) {
                            if !vb_m.mutated_after_draw {
                                STAT_MUTATED_MARKED.fetch_add(1, Ordering::Relaxed);
                            }
                            vb_m.mutated_after_draw = true;
                            vb_m.permanently_dynamic = true;
                        }
                        vb_m.version = next_version();
                        vb_m.write_count = vb_m.write_count.saturating_add(1);
                        vb_m.last_write_frame = now_frame;
                        vb_m.last_seen_frame = now_frame;
                    } else {
                        let _ = evict_vb_meta_if_full(st, key);
                        // Pre-hook VB locked mid-gameplay: conservatively taint as permanently mutated.
                        STAT_MUTATED_MARKED.fetch_add(1, Ordering::Relaxed);
                        st.vb_meta.insert(
                            key,
                            VbMeta {
                                size: desc.size,
                                usage: desc.usage,
                                pool: desc.pool,
                                version: next_version(),
                                write_count: 1,
                                last_write_frame: now_frame,
                                last_seen_frame: now_frame,
                                registered: true,
                                ever_drawn: true,
                                mutated_after_draw: true,
                                permanently_dynamic: true,
                            },
                        );
                    }
                });
            }
        }
        bump_fast_pass_generation();
        return;
    }
    STAT_IB_LOCKS.fetch_add(1, Ordering::Relaxed);
    let now_frame = FRAMES.load(Ordering::Relaxed);
    with_state_mut(|st| {
        if !st.ib_meta.contains_key(&key) {
            let mut desc = D3DINDEXBUFFER_DESC::default();
            if failed(unsafe { ib_get_desc(ib, &mut desc) }) || desc.size == 0 {
                return;
            }
            let _ = evict_ib_meta_if_full(st, key);
            // Pre-hook IB locked mid-gameplay: conservatively taint as permanently mutated.
            STAT_MUTATED_MARKED.fetch_add(1, Ordering::Relaxed);
            st.ib_meta.insert(
                key,
                IbMeta {
                    size: desc.size,
                    format: desc.format,
                    usage: desc.usage,
                    pool: desc.pool,
                    version: next_version(),
                    write_count: 1,
                    last_write_frame: now_frame,
                    last_seen_frame: now_frame,
                    registered: true,
                    ever_drawn: true,
                    mutated_after_draw: true,
                    permanently_dynamic: true,
                    global_min: u32::MAX,
                    global_max: 0,
                    has_minmax: false,
                    minmax_scan_attempted: true,
                    dynamic_bytes: None,
                    dynamic_last_touch: AtomicU64::new(0),
                },
            );
        } else if let Some(meta) = st.ib_meta.get_mut(&key) {
            if should_mark_buffer_permanently_mutated(
                meta.ever_drawn,
                meta.write_count,
                meta.last_write_frame,
                now_frame,
            ) {
                if !meta.mutated_after_draw {
                    STAT_MUTATED_MARKED.fetch_add(1, Ordering::Relaxed);
                }
                meta.mutated_after_draw = true;
                meta.permanently_dynamic = true;
            }
            meta.version = next_version();
            meta.last_seen_frame = now_frame;
        }
        let Some(meta) = st.ib_meta.get(&key) else {
            return;
        };
        let off = offset as usize;
        let total = meta.size as usize;
        if off >= total {
            return;
        }
        let len = if size == 0 {
            total - off
        } else {
            (size as usize).min(total - off)
        };
        if len == 0 {
            return;
        }
        let mut placed = false;
        for slot in &mut st.active_locks {
            if slot.ib == key || slot.ib == 0 {
                *slot = ActiveIbLock {
                    ib: key,
                    mapped: mapped as usize,
                    offset: off,
                    size: len,
                    flags,
                };
                placed = true;
                break;
            }
        }
        if !placed {
            st.active_locks[0] = ActiveIbLock {
                ib: key,
                mapped: mapped as usize,
                offset: off,
                size: len,
                flags,
            };
        }
        sync_active_lock_count(&st.active_locks);
    });
    bump_fast_pass_generation();
}

fn record_ib_unlock_internal(ib: *mut IDirect3DIndexBuffer9) {
    if ib.is_null()
        || ACTIVE_IB_LOCK_COUNT.load(Ordering::Acquire) == 0
        || IN_GUARD.with(|c| c.get())
    {
        return;
    }
    let key = ib as usize;
    let active = {
        let guard = STATE.read();
        let Some(st) = guard.as_ref() else {
            return;
        };
        if !st.active_locks.iter().any(|s| s.ib == key) {
            return;
        }
        true
    };
    if !active {
        return;
    }
    with_state_mut(|st| {
        let mut lock = ActiveIbLock::EMPTY;
        for slot in &mut st.active_locks {
            if slot.ib == key {
                lock = *slot;
                *slot = ActiveIbLock::EMPTY;
                break;
            }
        }
        sync_active_lock_count(&st.active_locks);
        if lock.ib == 0 || lock.mapped == 0 || lock.size == 0 {
            return;
        }
        let Some(meta) = st.ib_meta.get_mut(&key) else {
            return;
        };
        let now_frame = FRAMES.load(Ordering::Relaxed);
        if should_mark_buffer_permanently_mutated(
            meta.ever_drawn,
            meta.write_count,
            meta.last_write_frame,
            now_frame,
        ) {
            if !meta.mutated_after_draw {
                STAT_MUTATED_MARKED.fetch_add(1, Ordering::Relaxed);
            }
            meta.mutated_after_draw = true;
            meta.permanently_dynamic = true;
        }
        meta.version = next_version();
        meta.write_count = meta.write_count.saturating_add(1);
        meta.last_write_frame = now_frame;
        meta.last_seen_frame = now_frame;
        meta.minmax_scan_attempted = true;
        let full_overwrite =
            (lock.flags & D3DLOCK_DISCARD) != 0 || (lock.offset == 0 && lock.size >= meta.size as usize);

        let src_bytes = unsafe { std::slice::from_raw_parts(lock.mapped as *const u8, lock.size) };
        let range = if meta.format == D3DFMT_INDEX16 {
            let count = lock.size / 2;
            if count > 0 && (lock.mapped % 2) == 0 {
                let u16s = unsafe { std::slice::from_raw_parts(lock.mapped as *const u16, count) };
                scan_indices_u16(u16s)
            } else if count > 0 {
                let mut mn = u16::MAX;
                let mut mx = 0u16;
                for chunk in src_bytes.chunks_exact(2) {
                    let v = u16::from_le_bytes([chunk[0], chunk[1]]);
                    mn = mn.min(v);
                    mx = mx.max(v);
                }
                Some((mn as u32, mx as u32))
            } else {
                None
            }
        } else if meta.format == D3DFMT_INDEX32 {
            let count = lock.size / 4;
            if count > 0 && (lock.mapped % 4) == 0 {
                let u32s = unsafe { std::slice::from_raw_parts(lock.mapped as *const u32, count) };
                scan_indices_u32(u32s)
            } else if count > 0 {
                let mut mn = u32::MAX;
                let mut mx = 0u32;
                for chunk in src_bytes.chunks_exact(4) {
                    let v = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                    mn = mn.min(v);
                    mx = mx.max(v);
                }
                Some((mn, mx))
            } else {
                None
            }
        } else {
            None
        };

        if let Some((mn, mx)) = range {
            if full_overwrite {
                meta.global_min = mn;
                meta.global_max = mx;
                meta.has_minmax = true;
                meta.minmax_scan_attempted = true;
            } else if meta.has_minmax {
                // Buffer already had a verified full-buffer range; widen it with the partial write.
                meta.global_min = meta.global_min.min(mn);
                meta.global_max = meta.global_max.max(mx);
            } else {
                // CRITICAL: A partial Lock/Unlock must NEVER populate `global_min`/`global_max`
                // as if it covered the entire IB; force exact slice/full-buffer scanning instead.
                meta.has_minmax = false;
                meta.minmax_scan_attempted = false;
            }
        } else if full_overwrite {
            meta.has_minmax = false;
        }
        bump_fast_pass_generation();

        // Maintain bounded LRU CPU mirror for DYNAMIC IBs so we never lock dynamic buffers for reading.
        let touch_seq = DYNAMIC_IB_TOUCH_SEQ.fetch_add(1, Ordering::Relaxed);
        let is_dynamic_mirror_candidate =
            (meta.usage & D3DUSAGE_DYNAMIC) != 0 && (meta.size as usize) <= MAX_DYNAMIC_IB_SINGLE_BYTES;
        let mirror_size = meta.size as usize;
        let needs_mirror_alloc = is_dynamic_mirror_candidate && meta.dynamic_bytes.is_none();
        if is_dynamic_mirror_candidate && !needs_mirror_alloc {
            meta.dynamic_last_touch.store(touch_seq, Ordering::Relaxed);
            if let Some(buf) = meta.dynamic_bytes.as_mut() {
                if buf.len() >= lock.offset + lock.size {
                    buf[lock.offset..lock.offset + lock.size].copy_from_slice(src_bytes);
                }
            }
        }
        if needs_mirror_alloc && mirror_size <= MAX_DYNAMIC_IB_TOTAL_BYTES {
            if st.dynamic_ib_bytes_total.saturating_add(mirror_size) > MAX_DYNAMIC_IB_TOTAL_BYTES {
                let entries: Vec<(usize, usize, u64)> = st
                    .ib_meta
                    .iter()
                    .filter_map(|(&k, m)| {
                        m.dynamic_bytes.as_ref().map(|b| {
                            (k, b.len(), m.dynamic_last_touch.load(Ordering::Relaxed))
                        })
                    })
                    .collect();
                if let Some(victims) = select_dynamic_ib_lru_victims(
                    &entries,
                    key,
                    st.dynamic_ib_bytes_total,
                    mirror_size,
                    MAX_DYNAMIC_IB_TOTAL_BYTES,
                ) {
                    for vk in victims {
                        if let Some(vm) = st.ib_meta.get_mut(&vk) {
                            if let Some(old_buf) = vm.dynamic_bytes.take() {
                                st.dynamic_ib_bytes_total =
                                    st.dynamic_ib_bytes_total.saturating_sub(old_buf.len());
                            }
                        }
                    }
                }
            }
            if st.dynamic_ib_bytes_total.saturating_add(mirror_size) <= MAX_DYNAMIC_IB_TOTAL_BYTES {
                if let Some(meta) = st.ib_meta.get_mut(&key) {
                    let mut buf = vec![0u8; mirror_size];
                    if buf.len() >= lock.offset + lock.size {
                        buf[lock.offset..lock.offset + lock.size].copy_from_slice(src_bytes);
                    }
                    meta.dynamic_bytes = Some(buf);
                    meta.dynamic_last_touch.store(touch_seq, Ordering::Relaxed);
                    st.dynamic_ib_bytes_total += mirror_size;
                }
            }
        }
    });
}

fn on_shared_raw_lock(
    obj: *mut c_void,
    offset: UINT,
    size: UINT,
    mapped: *mut c_void,
    flags: DWORD,
) {
    record_ib_lock_internal(obj.cast(), offset, size, mapped, flags);
}

fn on_shared_raw_unlock(obj: *mut c_void) {
    record_ib_unlock_internal(obj.cast());
}

fn on_replay_ib_lock(
    ib: *mut IDirect3DIndexBuffer9,
    offset: UINT,
    size: UINT,
    mapped: *mut c_void,
    flags: DWORD,
) {
    record_ib_lock_internal(ib, offset, size, mapped, flags);
}

unsafe extern "system" fn hooked_create_vb(
    dev: *mut IDirect3DDevice9,
    length: UINT,
    usage: DWORD,
    fvf: DWORD,
    pool: D3DPOOL,
    out: *mut *mut IDirect3DVertexBuffer9,
    shared: *mut HANDLE,
) -> HRESULT {
    let orig: CreateVbFn = std::mem::transmute(ORIG_CREATE_VB.load(Ordering::Acquire));
    let watched = WATCHED_DEVICE.load(Ordering::Acquire);
    let internal = IN_GUARD.with(|c| c.get());
    let effective_usage = if !internal
        && dev == watched
        && ENABLED.load(Ordering::Relaxed)
        && pool == D3DPOOL_MANAGED
        && (usage & D3DUSAGE_WRITEONLY) != 0
    {
        usage & !D3DUSAGE_WRITEONLY
    } else {
        usage
    };
    let hr = orig(dev, length, effective_usage, fvf, pool, out, shared);
    if !internal && dev == watched && succeeded(hr) && !out.is_null() && !(*out).is_null() {
        let _ = ensure_buffer_lock_unlock_hooked((*out).cast(), false);
        let key = (*out) as usize;
        let now_frame = FRAMES.load(Ordering::Relaxed);
        let mut need_bump = false;
        with_state_mut(|st| {
            if evict_vb_meta_if_full(st, key) {
                need_bump = true;
            }
            let replaced = st
                .vb_meta
                .insert(
                    key,
                    VbMeta {
                        size: length,
                        usage: effective_usage,
                        pool,
                        version: next_version(),
                        write_count: 0,
                        last_write_frame: 0,
                        last_seen_frame: now_frame,
                        registered: true,
                        ever_drawn: false,
                        mutated_after_draw: false,
                        permanently_dynamic: (effective_usage & D3DUSAGE_DYNAMIC) != 0
                            || pool != D3DPOOL_MANAGED,
                    },
                )
                .is_some();
            if replaced {
                need_bump = true;
            }
        });
        if need_bump {
            bump_fast_pass_generation();
        }
    }
    hr
}

unsafe extern "system" fn hooked_create_ib(
    dev: *mut IDirect3DDevice9,
    length: UINT,
    usage: DWORD,
    format: D3DFORMAT,
    pool: D3DPOOL,
    out: *mut *mut IDirect3DIndexBuffer9,
    shared: *mut HANDLE,
) -> HRESULT {
    let orig: CreateIbFn = std::mem::transmute(ORIG_CREATE_IB.load(Ordering::Acquire));
    let watched = WATCHED_DEVICE.load(Ordering::Acquire);
    let internal = IN_GUARD.with(|c| c.get());
    let effective_usage = if !internal
        && dev == watched
        && ENABLED.load(Ordering::Relaxed)
        && pool == D3DPOOL_MANAGED
        && (usage & D3DUSAGE_WRITEONLY) != 0
    {
        usage & !D3DUSAGE_WRITEONLY
    } else {
        usage
    };
    let hr = orig(dev, length, effective_usage, format, pool, out, shared);
    if !internal && dev == watched && succeeded(hr) && !out.is_null() && !(*out).is_null() {
        let _ = ensure_buffer_lock_unlock_hooked((*out).cast(), true);
        let key = (*out) as usize;
        let now_frame = FRAMES.load(Ordering::Relaxed);
        let mut need_bump = false;
        with_state_mut(|st| {
            for slot in &mut st.active_locks {
                if slot.ib == key {
                    *slot = ActiveIbLock::EMPTY;
                }
            }
            sync_active_lock_count(&st.active_locks);
            if let Some(old) = st.ib_meta.remove(&key) {
                need_bump = true;
                if let Some(b) = old.dynamic_bytes {
                    st.dynamic_ib_bytes_total = st.dynamic_ib_bytes_total.saturating_sub(b.len());
                }
            }
            if evict_ib_meta_if_full(st, key) {
                need_bump = true;
            }
            st.ib_meta.insert(
                key,
                IbMeta {
                    size: length,
                    format,
                    usage: effective_usage,
                    pool,
                    version: next_version(),
                    write_count: 0,
                    last_write_frame: 0,
                    last_seen_frame: now_frame,
                    registered: true,
                    ever_drawn: false,
                    mutated_after_draw: false,
                    permanently_dynamic: (effective_usage & D3DUSAGE_DYNAMIC) != 0
                        || pool != D3DPOOL_MANAGED,
                    global_min: u32::MAX,
                    global_max: 0,
                    has_minmax: false,
                    minmax_scan_attempted: true,
                    dynamic_bytes: None,
                    dynamic_last_touch: AtomicU64::new(0),
                },
            );
        });
        if need_bump {
            bump_fast_pass_generation();
        }
    }
    hr
}

macro_rules! define_extra_buf_lock_hook {
    ($fn_name:ident, $slot:expr) => {
        unsafe extern "system" fn $fn_name(
            buf: *mut IDirect3DIndexBuffer9,
            offset: UINT,
            size: UINT,
            data: *mut *mut c_void,
            flags: DWORD,
        ) -> HRESULT {
            let orig: IbLockFn =
                std::mem::transmute(EXTRA_BUF_LOCK_ORIG[$slot].load(Ordering::Acquire));
            let hr = orig(buf, offset, size, data, flags);
            if succeeded(hr)
                && (flags & D3DLOCK_READONLY) == 0
                && !data.is_null()
                && !(*data).is_null()
            {
                record_ib_lock_internal(buf, offset, size, *data, flags);
            }
            hr
        }
    };
}

macro_rules! define_extra_buf_unlock_hook {
    ($fn_name:ident, $slot:expr) => {
        unsafe extern "system" fn $fn_name(buf: *mut IDirect3DIndexBuffer9) -> HRESULT {
            record_ib_unlock_internal(buf);
            let orig: IbUnlockFn =
                std::mem::transmute(EXTRA_BUF_UNLOCK_ORIG[$slot].load(Ordering::Acquire));
            orig(buf)
        }
    };
}

define_extra_buf_lock_hook!(hooked_extra_buf_lock_0, 0);
define_extra_buf_lock_hook!(hooked_extra_buf_lock_1, 1);
define_extra_buf_lock_hook!(hooked_extra_buf_lock_2, 2);
define_extra_buf_lock_hook!(hooked_extra_buf_lock_3, 3);
define_extra_buf_lock_hook!(hooked_extra_buf_lock_4, 4);
define_extra_buf_lock_hook!(hooked_extra_buf_lock_5, 5);
define_extra_buf_lock_hook!(hooked_extra_buf_lock_6, 6);
define_extra_buf_lock_hook!(hooked_extra_buf_lock_7, 7);

define_extra_buf_unlock_hook!(hooked_extra_buf_unlock_0, 0);
define_extra_buf_unlock_hook!(hooked_extra_buf_unlock_1, 1);
define_extra_buf_unlock_hook!(hooked_extra_buf_unlock_2, 2);
define_extra_buf_unlock_hook!(hooked_extra_buf_unlock_3, 3);
define_extra_buf_unlock_hook!(hooked_extra_buf_unlock_4, 4);
define_extra_buf_unlock_hook!(hooked_extra_buf_unlock_5, 5);
define_extra_buf_unlock_hook!(hooked_extra_buf_unlock_6, 6);
define_extra_buf_unlock_hook!(hooked_extra_buf_unlock_7, 7);

const EXTRA_BUF_LOCK_DETOURS: [IbLockFn; MAX_EXTRA_BUFFER_LOCK_HOOKS] = [
    hooked_extra_buf_lock_0,
    hooked_extra_buf_lock_1,
    hooked_extra_buf_lock_2,
    hooked_extra_buf_lock_3,
    hooked_extra_buf_lock_4,
    hooked_extra_buf_lock_5,
    hooked_extra_buf_lock_6,
    hooked_extra_buf_lock_7,
];

const EXTRA_BUF_UNLOCK_DETOURS: [IbUnlockFn; MAX_EXTRA_BUFFER_UNLOCK_HOOKS] = [
    hooked_extra_buf_unlock_0,
    hooked_extra_buf_unlock_1,
    hooked_extra_buf_unlock_2,
    hooked_extra_buf_unlock_3,
    hooked_extra_buf_unlock_4,
    hooked_extra_buf_unlock_5,
    hooked_extra_buf_unlock_6,
    hooked_extra_buf_unlock_7,
];

#[inline]
fn is_addr_in_covered(
    addrs: &[AtomicPtr<c_void>; MAX_COVERED_HOOK_ADDRS],
    count: &AtomicUsize,
    target: *mut c_void,
) -> bool {
    let n = count.load(Ordering::Acquire).min(MAX_COVERED_HOOK_ADDRS);
    for i in 0..n {
        if addrs[i].load(Ordering::Relaxed) == target {
            return true;
        }
    }
    false
}

fn register_covered_addr(
    addrs: &[AtomicPtr<c_void>; MAX_COVERED_HOOK_ADDRS],
    count: &AtomicUsize,
    target: *mut c_void,
) {
    if target.is_null() {
        return;
    }
    let n = count.load(Ordering::Acquire).min(MAX_COVERED_HOOK_ADDRS);
    for i in 0..n {
        if addrs[i].load(Ordering::Relaxed) == target {
            return;
        }
    }
    if n < MAX_COVERED_HOOK_ADDRS {
        addrs[n].store(target, Ordering::Relaxed);
        count.store(n + 1, Ordering::Release);
    }
}

/// Lock-free hot-path check ensuring `Lock` (slot 11) and optionally `Unlock` (slot 12) on ANY
/// VB/IB COM vtable are intercepted. On a cold miss (an unseen C++ vtable variant), installs a
/// MinHook detour on the fly under `EXTRA_HOOK_INSTALL_LOCK`.
unsafe fn ensure_buffer_lock_unlock_hooked(obj: *mut c_void, hook_unlock: bool) -> (bool, bool) {
    if obj.is_null() {
        return (false, false);
    }
    let table = com_vtable(obj);
    let lock_addr = *table.add(11);
    let unlock_addr = if hook_unlock {
        *table.add(12)
    } else {
        std::ptr::null_mut()
    };
    let lock_ok_fast = !lock_addr.is_null()
        && is_addr_in_covered(&COVERED_LOCK_ADDRS, &COVERED_LOCK_COUNT, lock_addr);
    let unlock_ok_fast = !hook_unlock
        || (!unlock_addr.is_null()
            && is_addr_in_covered(&COVERED_UNLOCK_ADDRS, &COVERED_UNLOCK_COUNT, unlock_addr));
    if lock_ok_fast && unlock_ok_fast {
        return (true, true);
    }

    let _guard = EXTRA_HOOK_INSTALL_LOCK.write();
    let mut lock_ok = lock_addr.is_null()
        || is_addr_in_covered(&COVERED_LOCK_ADDRS, &COVERED_LOCK_COUNT, lock_addr);
    if !lock_ok {
        if let Some(slot) = (0..MAX_EXTRA_BUFFER_LOCK_HOOKS)
            .find(|&i| !EXTRA_BUF_LOCK_OWNED[i].load(Ordering::Relaxed))
        {
            let mut orig_l: *mut c_void = std::ptr::null_mut();
            if MH_CreateHook(
                lock_addr,
                EXTRA_BUF_LOCK_DETOURS[slot] as *mut c_void,
                &mut orig_l,
            ) == MH_OK
                && MH_EnableHook(lock_addr) == MH_OK
            {
                EXTRA_BUF_LOCK_ORIG[slot].store(orig_l, Ordering::Release);
                EXTRA_BUF_LOCK_ADDR[slot].store(lock_addr, Ordering::Release);
                EXTRA_BUF_LOCK_OWNED[slot].store(true, Ordering::Release);
                register_covered_addr(&COVERED_LOCK_ADDRS, &COVERED_LOCK_COUNT, lock_addr);
                lock_ok = true;
            }
        }
    }
    let mut unlock_ok = !hook_unlock
        || unlock_addr.is_null()
        || is_addr_in_covered(&COVERED_UNLOCK_ADDRS, &COVERED_UNLOCK_COUNT, unlock_addr);
    if !unlock_ok {
        if let Some(slot) = (0..MAX_EXTRA_BUFFER_UNLOCK_HOOKS)
            .find(|&i| !EXTRA_BUF_UNLOCK_OWNED[i].load(Ordering::Relaxed))
        {
            let mut orig_u: *mut c_void = std::ptr::null_mut();
            if MH_CreateHook(
                unlock_addr,
                EXTRA_BUF_UNLOCK_DETOURS[slot] as *mut c_void,
                &mut orig_u,
            ) == MH_OK
                && MH_EnableHook(unlock_addr) == MH_OK
            {
                EXTRA_BUF_UNLOCK_ORIG[slot].store(orig_u, Ordering::Release);
                EXTRA_BUF_UNLOCK_ADDR[slot].store(unlock_addr, Ordering::Release);
                EXTRA_BUF_UNLOCK_OWNED[slot].store(true, Ordering::Release);
                register_covered_addr(&COVERED_UNLOCK_ADDRS, &COVERED_UNLOCK_COUNT, unlock_addr);
                unlock_ok = true;
            }
        }
    }
    (lock_ok, unlock_ok)
}

unsafe extern "system" fn hooked_set_vertex_declaration(
    dev: *mut IDirect3DDevice9,
    decl: *mut IDirect3DVertexDeclaration9,
) -> HRESULT {
    let orig: SetDeclFn = std::mem::transmute(ORIG_SET_DECL.load(Ordering::Acquire));
    let hr = orig(dev, decl);
    if dev == WATCHED_DEVICE.load(Ordering::Relaxed) && succeeded(hr) {
        SHADOW_DECL_PTR.store(decl as usize, Ordering::Relaxed);
        SHADOW_DECL_KNOWN.store(true, Ordering::Release);
    }
    hr
}

unsafe extern "system" fn hooked_set_indices(
    dev: *mut IDirect3DDevice9,
    ib: *mut IDirect3DIndexBuffer9,
) -> HRESULT {
    let orig: SetIndicesFn = std::mem::transmute(ORIG_SET_INDICES.load(Ordering::Acquire));
    let hr = orig(dev, ib);
    if dev == WATCHED_DEVICE.load(Ordering::Relaxed) && succeeded(hr) {
        SHADOW_IB_PTR.store(ib as usize, Ordering::Relaxed);
        SHADOW_IB_KNOWN.store(true, Ordering::Release);
    }
    hr
}

unsafe extern "system" fn hooked_set_stream_source(
    dev: *mut IDirect3DDevice9,
    stream: UINT,
    vb: *mut IDirect3DVertexBuffer9,
    offset: UINT,
    stride: UINT,
) -> HRESULT {
    let orig: SetStreamSourceFn = std::mem::transmute(ORIG_SET_STREAM.load(Ordering::Acquire));
    let hr = orig(dev, stream, vb, offset, stride);
    if dev == WATCHED_DEVICE.load(Ordering::Relaxed) && succeeded(hr) && (stream as usize) < 16 {
        let s = stream as usize;
        SHADOW_STREAM_VB[s].store(vb as usize, Ordering::Relaxed);
        SHADOW_STREAM_OFF[s].store(offset, Ordering::Relaxed);
        SHADOW_STREAM_STRIDE[s].store(stride, Ordering::Relaxed);
        SHADOW_STREAM_KNOWN[s].store(true, Ordering::Release);
    }
    hr
}

unsafe extern "system" fn hooked_set_tss(
    dev: *mut IDirect3DDevice9,
    stage: DWORD,
    ts_type: crate::ffi::d3d9::D3DTEXTURESTAGESTATETYPE,
    value: DWORD,
) -> HRESULT {
    let orig: SetTssFn = std::mem::transmute(ORIG_SET_TSS.load(Ordering::Acquire));
    let hr = orig(dev, stage, ts_type, value);
    if dev == WATCHED_DEVICE.load(Ordering::Relaxed)
        && succeeded(hr)
        && stage == 0
        && ts_type == D3DTSS_TEXCOORDINDEX
    {
        SHADOW_TCI0_VAL.store(value & 7, Ordering::Relaxed);
        SHADOW_TCI0_KNOWN.store(true, Ordering::Release);
    }
    hr
}

pub unsafe fn initialize_vertex_range_guard(device: *mut IDirect3DDevice9) -> bool {
    if INITIALIZED.load(Ordering::Acquire) {
        return WATCHED_DEVICE.load(Ordering::Acquire) == device;
    }
    if device.is_null() {
        return false;
    }
    WATCHED_DEVICE.store(device, Ordering::Release);

    let table = com_vtable(device.cast());
    let create_vb_addr = *table.add(26);
    let create_ib_addr = *table.add(27);
    let mut orig_vb: *mut c_void = std::ptr::null_mut();
    let mut orig_ib: *mut c_void = std::ptr::null_mut();
    let ok_vb = MH_CreateHook(create_vb_addr, hooked_create_vb as *mut c_void, &mut orig_vb) == MH_OK
        && MH_EnableHook(create_vb_addr) == MH_OK;
    if ok_vb {
        ORIG_CREATE_VB.store(orig_vb, Ordering::Release);
        CREATE_VB_ADDR.store(create_vb_addr, Ordering::Release);
    }
    let ok_ib = MH_CreateHook(create_ib_addr, hooked_create_ib as *mut c_void, &mut orig_ib) == MH_OK
        && MH_EnableHook(create_ib_addr) == MH_OK;
    if ok_ib {
        ORIG_CREATE_IB.store(orig_ib, Ordering::Release);
        CREATE_IB_ADDR.store(create_ib_addr, Ordering::Release);
    }

    // V59 Option A: Hook SetVertexDeclaration (87), SetIndices (104), SetStreamSource (100),
    // and SetTextureStageState (67) for zero-Get* shadow tracking.
    let hook_slot = |slot: usize,
                     detour: *mut c_void,
                     orig_store: &AtomicPtr<c_void>,
                     addr_store: &AtomicPtr<c_void>|
     -> bool {
        let addr = *table.add(slot);
        let mut orig: *mut c_void = std::ptr::null_mut();
        if MH_CreateHook(addr, detour, &mut orig) == MH_OK && MH_EnableHook(addr) == MH_OK {
            orig_store.store(orig, Ordering::Release);
            addr_store.store(addr, Ordering::Release);
            true
        } else {
            false
        }
    };
    let ok_decl = hook_slot(
        87,
        hooked_set_vertex_declaration as *mut c_void,
        &ORIG_SET_DECL,
        &SET_DECL_ADDR,
    );
    let ok_set_ib = hook_slot(
        104,
        hooked_set_indices as *mut c_void,
        &ORIG_SET_INDICES,
        &SET_INDICES_ADDR,
    );
    let ok_stream = hook_slot(
        100,
        hooked_set_stream_source as *mut c_void,
        &ORIG_SET_STREAM,
        &SET_STREAM_ADDR,
    );
    let ok_tss = hook_slot(
        67,
        hooked_set_tss as *mut c_void,
        &ORIG_SET_TSS,
        &SET_TSS_ADDR,
    );
    SHADOW_HOOKS_ACTIVE.store(ok_decl && ok_set_ib && ok_stream && ok_tss, Ordering::Release);
    invalidate_vertex_range_shadow_state();

    // Hook or subscribe to IDirect3DIndexBuffer9::Lock/Unlock and IDirect3DVertexBuffer9::Lock
    // across BOTH MANAGED and DYNAMIC|DEFAULT pools without colliding with particle_probe or
    // particle_query_replay hooks. Native Windows D3D9 uses separate C++ vtables for MANAGED vs
    // DEFAULT|DYNAMIC buffers, whereas 32-bit RTX Remix Bridge separates VB::Lock from IB::Lock.
    let mut ib_lock_ready = false;
    let mut ib_unlock_ready = false;
    let mut vb_observer_ready = false;
    {
        let _in = InGuardScope::enter();
        let probe_lock = particle_probe_lock_address();
        let probe_unlock = particle_probe_unlock_address();
        let replay_lock = index_lock_hook_address();

        if !probe_lock.is_null() || !probe_unlock.is_null() {
            set_raw_buffer_lock_observers(
                if !probe_lock.is_null() {
                    Some(on_shared_raw_lock)
                } else {
                    None
                },
                if !probe_unlock.is_null() {
                    Some(on_shared_raw_unlock)
                } else {
                    None
                },
            );
            if !probe_lock.is_null() {
                register_covered_addr(&COVERED_LOCK_ADDRS, &COVERED_LOCK_COUNT, probe_lock);
            }
            if !probe_unlock.is_null() {
                register_covered_addr(&COVERED_UNLOCK_ADDRS, &COVERED_UNLOCK_COUNT, probe_unlock);
            }
            vb_observer_ready = !probe_lock.is_null();
        }
        if !replay_lock.is_null() && replay_lock != probe_lock {
            set_index_buffer_lock_observer(Some(on_replay_ib_lock));
            register_covered_addr(&COVERED_LOCK_ADDRS, &COVERED_LOCK_COUNT, replay_lock);
        }

        // Probe ALL distinct VB & IB Lock/Unlock vtables across EVERY D3DPOOL & D3DUSAGE variant
        // (including D3DPOOL_DEFAULT with usage=0, WRITEONLY, DYNAMIC, MANAGED, and SYSTEMMEM)
        // so NO in-place VB::Lock or IB::Lock can ever slip past mutation tracking.
        const BUFFER_PROBES: [(DWORD, D3DPOOL); 7] = [
            (D3DUSAGE_WRITEONLY, D3DPOOL_MANAGED),
            (0, D3DPOOL_MANAGED),
            (D3DUSAGE_WRITEONLY, D3DPOOL_DEFAULT),
            (0, D3DPOOL_DEFAULT),
            (D3DUSAGE_DYNAMIC | D3DUSAGE_WRITEONLY, D3DPOOL_DEFAULT),
            (D3DUSAGE_DYNAMIC, D3DPOOL_DEFAULT),
            (0, D3DPOOL_SYSTEMMEM),
        ];
        for &(usage, pool) in &BUFFER_PROBES {
            let mut temp_ib: *mut IDirect3DIndexBuffer9 = std::ptr::null_mut();
            if succeeded(dev_create_index_buffer(
                device,
                64,
                usage,
                D3DFMT_INDEX16,
                pool,
                &mut temp_ib,
                std::ptr::null_mut(),
            )) && !temp_ib.is_null()
            {
                let (l_ok, u_ok) = ensure_buffer_lock_unlock_hooked(temp_ib.cast(), true);
                ib_lock_ready |= l_ok;
                ib_unlock_ready |= u_ok;
                com_release(temp_ib);
            }
        }
        for &(usage, pool) in &BUFFER_PROBES {
            let mut temp_vb: *mut IDirect3DVertexBuffer9 = std::ptr::null_mut();
            if succeeded(dev_create_vertex_buffer(
                device,
                64,
                usage,
                0,
                pool,
                &mut temp_vb,
                std::ptr::null_mut(),
            )) && !temp_vb.is_null()
            {
                let (l_ok, _) = ensure_buffer_lock_unlock_hooked(temp_vb.cast(), false);
                vb_observer_ready |= l_ok;
                com_release(temp_vb);
            }
        }
    }

    INITIALIZED.store(true, Ordering::Release);
    let extra_lock_hooks = (0..MAX_EXTRA_BUFFER_LOCK_HOOKS)
        .filter(|&i| EXTRA_BUF_LOCK_OWNED[i].load(Ordering::Relaxed))
        .count();
    let extra_unlock_hooks = (0..MAX_EXTRA_BUFFER_UNLOCK_HOOKS)
        .filter(|&i| EXTRA_BUF_UNLOCK_OWNED[i].load(Ordering::Relaxed))
        .count();
    log_msg!(
        "[V57-VERTEX-RANGE] initialized enabled={} createVb={} createIb={} ibLock={} ibUnlock={} vbObserver={} extraLockHooks={} extraUnlockHooks={} coveredLocks={} shadowHooks={}\n",
        ENABLED.load(Ordering::Relaxed) as i32,
        ok_vb as i32,
        ok_ib as i32,
        ib_lock_ready as i32,
        ib_unlock_ready as i32,
        vb_observer_ready as i32,
        extra_lock_hooks,
        extra_unlock_hooks,
        COVERED_LOCK_COUNT.load(Ordering::Relaxed),
        SHADOW_HOOKS_ACTIVE.load(Ordering::Relaxed) as i32
    );
    true
}

pub unsafe fn trim_stale_vertex_range_buffers(current_frame: u32, max_idle_frames: u32) -> u32 {
    let mut guard = STATE.write();
    let Some(st) = guard.as_mut() else {
        return 0;
    };
    let mut freed = 0u32;
    let stale_ibs: Vec<SanitizedIbKey> = st
        .sanitized_ibs
        .iter()
        .filter(|(_, e)| {
            crate::bridge::vram_guard::is_frame_age_stale(
                current_frame,
                e.last_used_frame,
                max_idle_frames,
            )
        })
        .map(|(k, _)| *k)
        .collect();
    for k in stale_ibs {
        if let Some(e) = st.sanitized_ibs.remove(&k) {
            st.sanitized_ib_bytes_total = st.sanitized_ib_bytes_total.saturating_sub(e.bytes);
            defer_com_release(e.ib, current_frame, DEFAULT_RETIRE_DELAY_FRAMES);
            freed += 1;
        }
    }
    let stale_vbs: Vec<(usize, u32, u32)> = st
        .padded_vbs
        .iter()
        .filter(|(_, e)| {
            crate::bridge::vram_guard::is_frame_age_stale(
                current_frame,
                e.last_used_frame,
                max_idle_frames,
            )
        })
        .map(|(k, _)| *k)
        .collect();
    for k in stale_vbs {
        if let Some(e) = st.padded_vbs.remove(&k) {
            st.padded_vb_bytes_total = st.padded_vb_bytes_total.saturating_sub(e.bytes);
            defer_com_release(e.vb, current_frame, DEFAULT_RETIRE_DELAY_FRAMES);
            freed += 1;
        }
    }
    freed
}

pub fn vertex_range_vram_stats() -> (u32, u64, u32, u64) {
    let guard = STATE.read();
    match guard.as_ref() {
        Some(st) => (
            st.sanitized_ibs.len() as u32,
            st.sanitized_ib_bytes_total as u64,
            st.padded_vbs.len() as u32,
            st.padded_vb_bytes_total as u64,
        ),
        None => (0, 0, 0, 0),
    }
}

pub unsafe fn reset_vertex_range_guard() {
    invalidate_vertex_range_shadow_state();
    bump_fast_pass_generation();
    flush_all_pinned_game_buffers();
    let mut guard = STATE.write();
    if let Some(st) = guard.as_mut() {
        st.clear_all();
    }
}

pub unsafe fn shutdown_vertex_range_guard() {
    set_index_buffer_lock_observer(None);
    set_raw_buffer_lock_observers(None, None);
    reset_vertex_range_guard();

    let remove_slot = |addr_store: &AtomicPtr<c_void>, orig_store: &AtomicPtr<c_void>| {
        let addr = addr_store.swap(std::ptr::null_mut(), Ordering::AcqRel);
        if !addr.is_null() {
            MH_DisableHook(addr);
            MH_RemoveHook(addr);
        }
        orig_store.store(std::ptr::null_mut(), Ordering::Release);
    };
    remove_slot(&CREATE_VB_ADDR, &ORIG_CREATE_VB);
    remove_slot(&CREATE_IB_ADDR, &ORIG_CREATE_IB);
    remove_slot(&SET_DECL_ADDR, &ORIG_SET_DECL);
    remove_slot(&SET_INDICES_ADDR, &ORIG_SET_INDICES);
    remove_slot(&SET_STREAM_ADDR, &ORIG_SET_STREAM);
    remove_slot(&SET_TSS_ADDR, &ORIG_SET_TSS);
    SHADOW_HOOKS_ACTIVE.store(false, Ordering::Release);

    for i in 0..MAX_EXTRA_BUFFER_LOCK_HOOKS {
        let addr = EXTRA_BUF_LOCK_ADDR[i].swap(std::ptr::null_mut(), Ordering::AcqRel);
        if !addr.is_null() && EXTRA_BUF_LOCK_OWNED[i].swap(false, Ordering::AcqRel) {
            MH_DisableHook(addr);
            MH_RemoveHook(addr);
        }
        EXTRA_BUF_LOCK_ORIG[i].store(std::ptr::null_mut(), Ordering::Release);
    }
    for i in 0..MAX_EXTRA_BUFFER_UNLOCK_HOOKS {
        let addr = EXTRA_BUF_UNLOCK_ADDR[i].swap(std::ptr::null_mut(), Ordering::AcqRel);
        if !addr.is_null() && EXTRA_BUF_UNLOCK_OWNED[i].swap(false, Ordering::AcqRel) {
            MH_DisableHook(addr);
            MH_RemoveHook(addr);
        }
        EXTRA_BUF_UNLOCK_ORIG[i].store(std::ptr::null_mut(), Ordering::Release);
    }
    for i in 0..MAX_COVERED_HOOK_ADDRS {
        COVERED_LOCK_ADDRS[i].store(std::ptr::null_mut(), Ordering::Relaxed);
        COVERED_UNLOCK_ADDRS[i].store(std::ptr::null_mut(), Ordering::Relaxed);
    }
    COVERED_LOCK_COUNT.store(0, Ordering::Release);
    COVERED_UNLOCK_COUNT.store(0, Ordering::Release);

    WATCHED_DEVICE.store(std::ptr::null_mut(), Ordering::Release);
    INITIALIZED.store(false, Ordering::Release);
}

pub fn vertex_range_guard_frame() {
    let frame = FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
    if frame % 300 != 0 {
        return;
    }
    let checked = STAT_CHECKED.swap(0, Ordering::Relaxed);
    let cache_hits = STAT_CACHE_HITS.swap(0, Ordering::Relaxed);
    let fast_pass = STAT_FAST_PASS.swap(0, Ordering::Relaxed);
    let slice_pass = STAT_SLICE_PASS.swap(0, Ordering::Relaxed);
    let fixed_color = STAT_FIXED_COLOR_DECL.swap(0, Ordering::Relaxed);
    let fixed_stream = STAT_FIXED_SHORT_STREAM.swap(0, Ordering::Relaxed);
    let fixed_ib = STAT_FIXED_INDEX_BUF.swap(0, Ordering::Relaxed);
    let fixed_non_idx = STAT_FIXED_NON_INDEXED.swap(0, Ordering::Relaxed);
    let skipped_empty = STAT_SKIPPED_EMPTY.swap(0, Ordering::Relaxed);
    let unfixable = STAT_UNFIXABLE.swap(0, Ordering::Relaxed);
    let vb_locks = STAT_VB_LOCKS.swap(0, Ordering::Relaxed);
    let ib_locks = STAT_IB_LOCKS.swap(0, Ordering::Relaxed);
    let mut_marked = STAT_MUTATED_MARKED.swap(0, Ordering::Relaxed);
    *LAST_REPORTED_STATS.write() = VertexRangeStats {
        checked,
        cache_hits,
        fast_pass,
        slice_pass,
        fixed_color_decl: fixed_color,
        fixed_short_stream: fixed_stream,
        fixed_index_buf: fixed_ib,
        fixed_non_indexed: fixed_non_idx,
        skipped_empty,
        unfixable,
    };
    log_msg!(
        "[V57-VERTEX-RANGE] enabled={} checked={} cacheHits={} fastPass={} slicePass={} fixedColorDecl={} fixedShortStream={} fixedIndexBuf={} fixedNonIndexed={} skippedEmpty={} unfixable={} vbLocks={} ibLocks={} mutMarked={}\n",
        ENABLED.load(Ordering::Relaxed) as i32,
        checked,
        cache_hits,
        fast_pass,
        slice_pass,
        fixed_color,
        fixed_stream,
        fixed_ib,
        fixed_non_idx,
        skipped_empty,
        unfixable,
        vb_locks,
        ib_locks,
        mut_marked
    );
}

unsafe fn lookup_or_cache_decl(
    decl: *mut IDirect3DVertexDeclaration9,
) -> Option<Vec<CheckedDeclElement>> {
    if decl.is_null() {
        return None;
    }
    {
        let guard = STATE.read();
        if let Some(st) = guard.as_ref() {
            if let Some(entry) = st.decls.iter().find(|e| e.decl == decl) {
                return Some(entry.elements.clone());
            }
        }
    }
    let mut raw = [D3DVERTEXELEMENT9::default(); MAXD3DDECLLENGTH + 1];
    let mut count = raw.len() as UINT;
    if failed(vdecl_get_declaration(decl, raw.as_mut_ptr(), &mut count)) || count == 0 {
        return None;
    }
    let slice = &raw[..(count as usize).min(raw.len())];
    let elements = extract_decl_elements(slice);
    let static_ffp = classify_decl_for_static_ffp(slice);
    let mut clean_ffp_stream_masks = [0u16; 8];
    for tci in 0..8u8 {
        if let Some(clean_raw) = build_clean_ffp_declaration(slice, tci) {
            clean_ffp_stream_masks[tci as usize] = ffp_decl_active_stream_mask(&clean_raw);
        }
    }
    with_state_mut(|st| {
        if !st.decls.iter().any(|e| e.decl == decl) && st.decls.len() < MAX_DECL_CACHE {
            com_add_ref(decl);
            st.decls.push(DeclEntry {
                decl,
                elements: elements.clone(),
                raw: slice.to_vec(),
                static_ffp,
                clean_ffp_stream_masks,
                clean_ffp_decls: [None; 8],
                clean_ffp_attempted: [false; 8],
                stripped_no_color0: None,
                strip_attempted: false,
            });
        }
    });
    Some(elements)
}

unsafe fn lookup_or_cache_static_ffp_decl(
    decl: *mut IDirect3DVertexDeclaration9,
    texcoord_index: u8,
) -> Option<(StaticFfpDeclInfo, u16)> {
    if decl.is_null() || texcoord_index >= 8 {
        return None;
    }
    let tci = texcoord_index as usize;
    {
        let guard = STATE.read();
        if let Some(st) = guard.as_ref() {
            if let Some(entry) = st.decls.iter().find(|e| e.decl == decl) {
                return Some((entry.static_ffp, entry.clean_ffp_stream_masks[tci]));
            }
        }
    }
    let _ = lookup_or_cache_decl(decl)?;
    let guard = STATE.read();
    guard
        .as_ref()
        .and_then(|st| st.decls.iter().find(|e| e.decl == decl))
        .map(|e| (e.static_ffp, e.clean_ffp_stream_masks[tci]))
}

/// Returns a cached sanitized FFP-only `IDirect3DVertexDeclaration9` (with `TANGENT`, `BINORMAL`,
/// `COLOR1+`, and extra `TEXCOORD`s stripped) for `(decl, texcoord_index)`.
/// Caller receives a borrowed pointer owned by `DeclEntry` (call `com_add_ref` if retaining).
pub unsafe fn get_or_create_clean_ffp_decl(
    dev: *mut IDirect3DDevice9,
    decl: *mut IDirect3DVertexDeclaration9,
    texcoord_index: u8,
) -> Option<*mut IDirect3DVertexDeclaration9> {
    if dev.is_null() || decl.is_null() || texcoord_index >= 8 {
        return None;
    }
    let tci = texcoord_index as usize;
    let cached = {
        let guard = STATE.read();
        guard
            .as_ref()
            .and_then(|st| st.decls.iter().find(|e| e.decl == decl))
            .map(|e| (e.clean_ffp_attempted[tci], e.clean_ffp_decls[tci], e.raw.clone()))
    };
    let raw = match cached {
        Some((true, existing, _)) => return existing,
        Some((false, _, raw)) => raw,
        None => {
            let _ = lookup_or_cache_decl(decl)?;
            let guard = STATE.read();
            guard
                .as_ref()
                .and_then(|st| st.decls.iter().find(|e| e.decl == decl))
                .map(|e| e.raw.clone())?
        }
    };
    let clean_raw = build_clean_ffp_declaration(&raw, texcoord_index);
    let created = if let Some(elems) = clean_raw {
        let _in = InGuardScope::enter();
        let mut out: *mut IDirect3DVertexDeclaration9 = std::ptr::null_mut();
        if succeeded(dev_create_vertex_declaration(dev, elems.as_ptr(), &mut out)) && !out.is_null()
        {
            Some(out)
        } else {
            None
        }
    } else {
        None
    };
    with_state_mut(|st| {
        if let Some(entry) = st.decls.iter_mut().find(|e| e.decl == decl) {
            if entry.clean_ffp_attempted[tci] {
                if let Some(c) = created {
                    com_release(c);
                }
                return entry.clean_ffp_decls[tci];
            }
            entry.clean_ffp_attempted[tci] = true;
            entry.clean_ffp_decls[tci] = created;
            return entry.clean_ffp_decls[tci];
        }
        if let Some(c) = created {
            com_release(c);
        }
        None
    })
}

#[derive(Clone, Copy, Debug)]
pub struct StaticFfpGeometryInspection {
    pub decl: Option<StaticFfpDeclInfo>,
    /// True when the clean FFP declaration could not be built or an active FFP stream is unbound /
    /// has zero or misaligned stride (mapped to `UnsupportedDecl`, never `DynamicBuffer`).
    pub invalid_stream_layout: bool,
    /// True when any bound active VB or the bound IB (regardless of `Pool` / `Usage`) was
    /// permanently tainted by a non-readonly `Lock/Unlock` mutation after first draw or across
    /// distinct frames (`MutatedBuffer` -> `mut`).
    pub any_buffer_mutated: bool,
    /// True when the bound IB or any active FFP stream VB is NOT registered in `VertexRangeGuard`
    /// (`CreateVertexBuffer`/`CreateIndexBuffer`/`Lock` never observed it -> `UnverifiedRange` -> `unv`).
    pub unregistered_buffer: bool,
    pub any_buffer_dynamic: bool,
    pub any_stream_offset_nonzero: bool,
    pub ib_range_verified: bool,
    /// True ONLY when BOTH the bound IB and EVERY active FFP stream VB were confirmed pinned via
    /// `AddRef()` with `last_static_ffp_frame` updated for the 48-frame retention floor.
    pub pinned_for_static_ffp: bool,
    /// Borrowed cached clean FFP `IDirect3DVertexDeclaration9` (non-null ONLY when
    /// `ib_range_verified == true`, `pinned_for_static_ffp == true`, and all checks passed).
    pub clean_ffp_decl: *mut IDirect3DVertexDeclaration9,
}

impl Default for StaticFfpGeometryInspection {
    fn default() -> Self {
        Self {
            decl: None,
            invalid_stream_layout: false,
            any_buffer_mutated: false,
            unregistered_buffer: false,
            any_buffer_dynamic: false,
            any_stream_offset_nonzero: false,
            ib_range_verified: false,
            pinned_for_static_ffp: false,
            clean_ffp_decl: std::ptr::null_mut(),
        }
    }
}

/// V60 Stage 0: Fast O(1) inspection of the currently bound `VertexDeclaration`, active FFP VB
/// streams, IB metadata, stream offsets, declared `DrawIndexedPrimitive` vertex/index bounds,
/// and exact CPU-verified draw index bounds using V59 shadow-tracked state.
///
/// Enforces:
/// - sanitized FFP-only decl (`POSITION0`, optional float `NORMAL0`, optional `COLOR0`, single
///   `TEXCOORD[texcoord_index]` — strips `TANGENT`/`BINORMAL`/`COLOR1+`/extra `TEXCOORD`s)
/// - every FFP stream bound (`vb != null`), 4-byte-aligned `stride`/`offset`, `offset == 0`,
///   and `el.offset + el.elem_size <= stream.stride`
/// - permanent exclusion (`mut`) of ANY VB/IB locked for writing after first draw or across frames
/// - guaranteed exclusion (`unv`) of ANY VB/IB not registered in `VertexRangeGuard`
/// - `(BaseVertexIndex + MinVertexIndex + NumVertices) * stride <= vb_size`
/// - `(StartIndex + PrimitiveCount * 3) * index_size <= ib_size`
/// - global IB bounds valid for every active stream VB AND draw indices inside `[min_vertex .. min_vertex + num_vertices)`
/// - mandatory 48-frame `AddRef()` pinning of BOTH the IB and ALL active FFP stream VBs.
#[allow(clippy::too_many_arguments)]
pub unsafe fn inspect_bound_geometry_for_static_ffp(
    dev: *mut IDirect3DDevice9,
    prim_type: D3DPRIMITIVETYPE,
    base_vertex: INT,
    min_vertex: UINT,
    num_vertices: UINT,
    start_index: UINT,
    prim_count: UINT,
    texcoord_index: u8,
) -> StaticFfpGeometryInspection {
    let (decl_ptr, _decl_guard) = resolve_bound_decl(dev);
    let Some((decl_info, ffp_stream_mask)) =
        lookup_or_cache_static_ffp_decl(decl_ptr, texcoord_index)
    else {
        return StaticFfpGeometryInspection::default();
    };
    let mut out = StaticFfpGeometryInspection {
        decl: Some(decl_info),
        invalid_stream_layout: false,
        any_buffer_mutated: false,
        unregistered_buffer: false,
        any_buffer_dynamic: false,
        any_stream_offset_nonzero: false,
        ib_range_verified: false,
        pinned_for_static_ffp: false,
        clean_ffp_decl: std::ptr::null_mut(),
    };
    if decl_info.is_skinned
        || decl_info.has_positiont
        || !decl_info.has_ffp_position
        || decl_info.has_quantized_normal
        || decl_info.has_unsupported_element
    {
        return out;
    }
    if ffp_stream_mask == 0 {
        out.invalid_stream_layout = true;
        return out;
    }

    let now_frame = FRAMES.load(Ordering::Relaxed);
    let (ib_ptr, _ib_guard) = resolve_bound_ib(dev);
    if ib_ptr.is_null() {
        return out;
    }

    // Check ONLY streams referenced by the sanitized clean FFP declaration.
    let mut streams = [BoundStreamInfo::default(); 16];
    let mut active_stream_ids = [0usize; 16];
    let mut active_vbs = [0usize; 16];
    let mut active_vb_ptrs = [std::ptr::null_mut::<IDirect3DVertexBuffer9>(); 16];
    let mut active_vb_offs = [0u32; 16];
    let mut active_vb_strides = [0u32; 16];
    let mut vb_guards: [ComRef<IDirect3DVertexBuffer9>; 16] = Default::default();
    let mut vb_count = 0usize;
    let mut mask = ffp_stream_mask;
    while mask != 0 {
        let s = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        let (vb_ptr, off, stride, guard) = resolve_bound_stream(dev, s);
        if off != 0 {
            out.any_stream_offset_nonzero = true;
        }
        // Reject unbound, zero-stride, or non-4-byte-aligned stride as UnsupportedDecl (not dyn!).
        if vb_ptr.is_null() || stride == 0 || (stride & 3) != 0 {
            out.invalid_stream_layout = true;
            return out;
        }
        active_stream_ids[vb_count] = s;
        active_vbs[vb_count] = vb_ptr as usize;
        active_vb_ptrs[vb_count] = vb_ptr;
        active_vb_offs[vb_count] = off;
        active_vb_strides[vb_count] = stride;
        vb_guards[vb_count] = guard;
        vb_count += 1;
    }
    // Mark registered IB and active VBs as drawn once per lifetime so any later in-place
    // Lock/Unlock permanently excludes them from StaticFfpBypass / Remix merged BLAS.
    mark_buffers_ever_drawn(ib_ptr as usize, &active_vbs[..vb_count]);

    if out.any_stream_offset_nonzero
        || prim_type != D3DPT_TRIANGLELIST
        || base_vertex != 0
        || num_vertices == 0
        || prim_count == 0
    {
        return out;
    }

    let mut any_mutated = false;
    let mut any_unregistered = false;
    let mut any_dynamic = false;
    let mut any_invalid_size = false;
    let mut ib_info: Option<(u32, D3DFORMAT, DWORD, D3DPOOL, u32, Option<(u32, u32)>)> = None;
    let mut need_ib_minmax_scan: Option<(u32, D3DFORMAT, DWORD, D3DPOOL, u32)> = None;
    let mut decl_elements_opt: Option<Vec<CheckedDeclElement>> = None;
    {
        let guard = STATE.read();
        if let Some(st) = guard.as_ref() {
            if let Some(de) = st.decls.iter().find(|e| e.decl == decl_ptr) {
                decl_elements_opt = Some(de.elements.clone());
            }
            if let Some(ibm) = st.ib_meta.get(&(ib_ptr as usize)) {
                if ibm.mutated_after_draw {
                    any_mutated = true;
                } else if !ibm.registered {
                    any_unregistered = true;
                } else if ibm.size == 0 {
                    any_invalid_size = true;
                } else if ibm.pool != D3DPOOL_MANAGED
                    || is_buffer_dynamic(
                        ibm.usage,
                        ibm.last_write_frame,
                        ibm.write_count >= 1,
                        ibm.permanently_dynamic,
                        now_frame,
                    )
                {
                    any_dynamic = true;
                } else {
                    let mm = if ibm.has_minmax {
                        Some((ibm.global_min, ibm.global_max))
                    } else {
                        if !ibm.minmax_scan_attempted {
                            need_ib_minmax_scan =
                                Some((ibm.size, ibm.format, ibm.usage, ibm.pool, ibm.version));
                        }
                        None
                    };
                    ib_info = Some((ibm.size, ibm.format, ibm.usage, ibm.pool, ibm.version, mm));
                }
            } else {
                // IB is not registered in VertexRangeGuard -> MUST reject as UnverifiedRange (unv).
                any_unregistered = true;
            }
            for i in 0..vb_count {
                if let Some(vbm) = st.vb_meta.get(&active_vbs[i]) {
                    if vbm.mutated_after_draw {
                        any_mutated = true;
                    } else if !vbm.registered {
                        any_unregistered = true;
                    } else if vbm.size == 0 || active_vb_offs[i] >= vbm.size {
                        any_invalid_size = true;
                    } else if vbm.pool != D3DPOOL_MANAGED
                        || is_buffer_dynamic(
                            vbm.usage,
                            vbm.last_write_frame,
                            vbm.write_count >= 1,
                            vbm.permanently_dynamic,
                            now_frame,
                        )
                    {
                        any_dynamic = true;
                    } else {
                        let s = active_stream_ids[i];
                        streams[s] = BoundStreamInfo {
                            bound: true,
                            vb_size: vbm.size,
                            offset: active_vb_offs[i],
                            stride: active_vb_strides[i],
                        };
                    }
                } else {
                    // VB is not registered in VertexRangeGuard -> MUST reject as UnverifiedRange (unv).
                    any_unregistered = true;
                }
            }
        } else {
            any_unregistered = true;
        }
    }

    // Strict rejection priority: MutatedBuffer (`mut`) > Unregistered (`unv`) > Dynamic (`dyn`).
    if any_mutated {
        out.any_buffer_mutated = true;
        out.any_buffer_dynamic = true;
        return out;
    }
    if any_unregistered {
        out.unregistered_buffer = true;
        return out;
    }
    if any_invalid_size {
        return out;
    }
    if any_dynamic {
        out.any_buffer_dynamic = true;
        return out;
    }

    if let Some((ib_sz, ib_fmt, ib_usage, ib_pool, ib_ver)) = need_ib_minmax_scan {
        if scan_and_cache_ib_global_minmax(ib_ptr, ib_sz, ib_fmt, ib_usage, ib_pool, ib_ver) {
            ib_info = lookup_ib_meta_copy(ib_ptr);
        }
    }

    // Strict declared DrawIndexedPrimitive bounds + IB byte-range + element-within-stride +
    // full-last-vertex-stride bounds verification for direct GPU FFP BLAS submission.
    let Some(elements) = decl_elements_opt.or_else(|| lookup_or_cache_decl(decl_ptr)) else {
        return out;
    };
    let Some((ib_size, ib_fmt, ib_usage, ib_pool, ib_ver, global_mm)) = ib_info else {
        return out;
    };
    let Some(index_count) = primitive_index_count(prim_type, prim_count) else {
        return out;
    };
    if index_count == 0 {
        return out;
    }
    let elem_bytes: u32 = match ib_fmt {
        D3DFMT_INDEX16 => 2,
        D3DFMT_INDEX32 => 4,
        _ => return out,
    };
    if !check_declared_indexed_ffp_bounds(
        ffp_stream_mask,
        &streams,
        base_vertex,
        min_vertex,
        num_vertices,
        start_index,
        prim_count,
        ib_size,
        elem_bytes,
    ) {
        return out;
    }
    let decl_hi_excl = (min_vertex as u64).saturating_add(num_vertices as u64);

    // Require the ENTIRE IB's verified `(g_min, g_max)` to fit inside every active stream VB
    // (`check_strict_ffp_blas_bounds`). This strictly blocks `slicePass`-only shared IBs whose
    // full buffer contains indices beyond `vb_size / stride` from entering Remix `merged BLAS`,
    // while still admitting valid multi-submesh shared-VB IBs whose draw slice fits declared bounds.
    let verified = if let Some((g_min, g_max)) = global_mm {
        if check_strict_ffp_blas_bounds(
            &elements,
            texcoord_index,
            ffp_stream_mask,
            &streams,
            base_vertex,
            g_min,
            g_max,
        ) {
            let global_in_declared =
                (g_min as u64) >= (min_vertex as u64) && (g_max as u64) < decl_hi_excl;
            if global_in_declared {
                true
            } else if let Some((s_min, s_max)) = scan_ib_slice_minmax(
                ib_ptr,
                ib_size,
                ib_fmt,
                ib_usage,
                ib_pool,
                ib_ver,
                start_index,
                index_count,
            ) {
                (s_min as u64) >= (min_vertex as u64) && (s_max as u64) < decl_hi_excl
            } else {
                false
            }
        } else {
            false
        }
    } else {
        false
    };

    if verified {
        if let Some(clean_decl) = get_or_create_clean_ffp_decl(dev, decl_ptr, texcoord_index) {
            // Pin BOTH the IB AND EVERY active FFP stream VB with `is_static_ffp = true` so
            // `last_static_ffp_frame` updates on every bypassed draw and holds an `AddRef()` for
            // at least 48 frames (no early eviction). If pinning fails for ANY buffer, refuse
            // `StaticFfpBypass` (`UnverifiedRange` -> `unv`) and stay on the safe VS path.
            let pin_frame = current_vram_frame().max(now_frame);
            let mut all_pinned = pin_active_game_ib(ib_ptr, ib_size as usize, pin_frame, true);
            for i in 0..vb_count {
                let s = active_stream_ids[i];
                if !pin_active_game_vb(active_vb_ptrs[i], streams[s].vb_size as usize, pin_frame, true)
                {
                    all_pinned = false;
                }
            }
            if all_pinned {
                out.pinned_for_static_ffp = true;
                out.ib_range_verified = true;
                out.clean_ffp_decl = clean_decl;
            }
        }
    }
    out
}

unsafe fn get_or_create_stripped_color0_decl(
    dev: *mut IDirect3DDevice9,
    decl: *mut IDirect3DVertexDeclaration9,
) -> Option<*mut IDirect3DVertexDeclaration9> {
    if decl.is_null() {
        return None;
    }
    let cached = {
        let guard = STATE.read();
        guard
            .as_ref()
            .and_then(|st| st.decls.iter().find(|e| e.decl == decl))
            .map(|e| (e.strip_attempted, e.stripped_no_color0, e.raw.clone()))
    };
    let raw = match cached {
        Some((true, existing, _)) => return existing,
        Some((false, _, raw)) => raw,
        None => {
            let _ = lookup_or_cache_decl(decl);
            let guard = STATE.read();
            guard
                .as_ref()
                .and_then(|st| st.decls.iter().find(|e| e.decl == decl))
                .map(|e| e.raw.clone())?
        }
    };
    let stripped_raw = strip_color0_from_declaration(&raw);
    let created = if let Some(elems) = stripped_raw {
        let _in = InGuardScope::enter();
        let mut out: *mut IDirect3DVertexDeclaration9 = std::ptr::null_mut();
        if succeeded(dev_create_vertex_declaration(dev, elems.as_ptr(), &mut out)) && !out.is_null()
        {
            Some(out)
        } else {
            None
        }
    } else {
        None
    };
    with_state_mut(|st| {
        if let Some(entry) = st.decls.iter_mut().find(|e| e.decl == decl) {
            if entry.strip_attempted {
                if let Some(c) = created {
                    com_release(c);
                }
                return entry.stripped_no_color0;
            }
            entry.strip_attempted = true;
            entry.stripped_no_color0 = created;
            return entry.stripped_no_color0;
        }
        if let Some(c) = created {
            com_release(c);
        }
        None
    })
}

unsafe fn lookup_vb_meta(vb: *mut IDirect3DVertexBuffer9) -> Option<VbMeta> {
    if vb.is_null() {
        return None;
    }
    let key = vb as usize;
    {
        let guard = STATE.read();
        if let Some(st) = guard.as_ref() {
            if let Some(&m) = st.vb_meta.get(&key) {
                return Some(m);
            }
        }
    }
    let mut desc = D3DVERTEXBUFFER_DESC::default();
    if failed(vb_get_desc(vb, &mut desc)) {
        return None;
    }
    let now_frame = FRAMES.load(Ordering::Relaxed);
    let meta = VbMeta {
        size: desc.size,
        usage: desc.usage,
        pool: desc.pool,
        version: next_version(),
        write_count: 0,
        last_write_frame: 0,
        last_seen_frame: now_frame,
        // Synthesized via GetDesc (CreateVertexBuffer/Lock was never observed) -> NOT registered
        // for StaticFfpBypass (guaranteed UnverifiedRange -> `unv`).
        registered: false,
        ever_drawn: false,
        mutated_after_draw: false,
        permanently_dynamic: (desc.usage & D3DUSAGE_DYNAMIC) != 0 || desc.pool != D3DPOOL_MANAGED,
    };
    let mut need_bump = false;
    with_state_mut(|st| {
        if evict_vb_meta_if_full(st, key) {
            need_bump = true;
        }
        st.vb_meta.insert(key, meta);
    });
    if need_bump {
        bump_fast_pass_generation();
    }
    Some(meta)
}

unsafe fn lookup_ib_meta_copy(
    ib: *mut IDirect3DIndexBuffer9,
) -> Option<(u32, D3DFORMAT, DWORD, D3DPOOL, u32, Option<(u32, u32)>)> {
    if ib.is_null() {
        return None;
    }
    let key = ib as usize;
    {
        let guard = STATE.read();
        if let Some(st) = guard.as_ref() {
            if let Some(m) = st.ib_meta.get(&key) {
                let mm = if m.has_minmax {
                    Some((m.global_min, m.global_max))
                } else {
                    None
                };
                return Some((m.size, m.format, m.usage, m.pool, m.version, mm));
            }
        }
    }
    let mut desc = D3DINDEXBUFFER_DESC::default();
    if failed(ib_get_desc(ib, &mut desc)) {
        return None;
    }
    let ver = next_version();
    let now_frame = FRAMES.load(Ordering::Relaxed);
    let mut need_bump = false;
    with_state_mut(|st| {
        if evict_ib_meta_if_full(st, key) {
            need_bump = true;
        }
        st.ib_meta.insert(
            key,
            IbMeta {
                size: desc.size,
                format: desc.format,
                usage: desc.usage,
                pool: desc.pool,
                version: ver,
                global_min: u32::MAX,
                global_max: 0,
                has_minmax: false,
                minmax_scan_attempted: false,
                write_count: 0,
                last_write_frame: 0,
                last_seen_frame: now_frame,
                // Synthesized via GetDesc (CreateIndexBuffer/Lock was never observed) -> NOT
                // registered for StaticFfpBypass (guaranteed UnverifiedRange -> `unv`).
                registered: false,
                ever_drawn: false,
                mutated_after_draw: false,
                permanently_dynamic: (desc.usage & D3DUSAGE_DYNAMIC) != 0
                    || desc.pool != D3DPOOL_MANAGED,
                dynamic_bytes: None,
                dynamic_last_touch: AtomicU64::new(0),
            },
        );
    });
    if need_bump {
        bump_fast_pass_generation();
    }
    Some((desc.size, desc.format, desc.usage, desc.pool, ver, None))
}

/// One-shot lazy global index scan for a pre-existing CPU-readable `D3DPOOL_MANAGED` IB whose
/// `has_minmax` has not yet been verified. Marks `minmax_scan_attempted = true` unconditionally
/// so unreadable/unverified IBs are rejected in O(1) on subsequent draws without re-locking.
unsafe fn scan_and_cache_ib_global_minmax(
    ib: *mut IDirect3DIndexBuffer9,
    ib_size: u32,
    ib_format: D3DFORMAT,
    ib_usage: DWORD,
    ib_pool: D3DPOOL,
    expected_version: u32,
) -> bool {
    const MAX_LAZY_IB_SCAN_BYTES: usize = 16 * 1024 * 1024;
    let key = ib as usize;
    let scanned = if ib_pool != D3DPOOL_MANAGED
        || (ib_usage & (D3DUSAGE_WRITEONLY | D3DUSAGE_DYNAMIC)) != 0
        || ib_size == 0
        || (ib_size as usize) > MAX_LAZY_IB_SCAN_BYTES
    {
        None
    } else if let Some(bytes) =
        read_ib_slice_bytes(ib, ib_size, ib_usage, ib_pool, 0, ib_size as usize)
    {
        if ib_format == D3DFMT_INDEX16 {
            let mut mn = u16::MAX;
            let mut mx = 0u16;
            let mut any = false;
            for c in bytes.chunks_exact(2) {
                let v = u16::from_le_bytes([c[0], c[1]]);
                mn = mn.min(v);
                mx = mx.max(v);
                any = true;
            }
            any.then_some((mn as u32, mx as u32))
        } else if ib_format == D3DFMT_INDEX32 {
            let mut mn = u32::MAX;
            let mut mx = 0u32;
            let mut any = false;
            for c in bytes.chunks_exact(4) {
                let v = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                mn = mn.min(v);
                mx = mx.max(v);
                any = true;
            }
            any.then_some((mn, mx))
        } else {
            None
        }
    } else {
        None
    };

    with_state_mut(|st| {
        let Some(meta) = st.ib_meta.get_mut(&key) else {
            return false;
        };
        if meta.has_minmax {
            return true;
        }
        meta.minmax_scan_attempted = true;
        if meta.version != expected_version {
            return meta.has_minmax;
        }
        if let Some((mn, mx)) = scanned {
            meta.global_min = mn;
            meta.global_max = mx;
            meta.has_minmax = true;
            true
        } else {
            false
        }
    })
}

/// Verifies that the actual indices in `[start_index .. start_index + index_count]` of `ib`
/// are verifiable (via tracked `global_minmax`, LRU dynamic CPU mirror, or `D3DLOCK_READONLY`
/// scan on `MANAGED` IBs) AND that every referenced vertex (`base_vertex + idx`) lies strictly
/// within Stream 0 (`stream0_offset .. stream0_vb_size` with `stream0_stride`).
#[allow(clippy::too_many_arguments)]
pub unsafe fn verify_indexed_ib_slice_for_stream0(
    ib: *mut IDirect3DIndexBuffer9,
    prim_type: D3DPRIMITIVETYPE,
    base_vertex: INT,
    start_index: UINT,
    prim_count: UINT,
    stream0_offset: UINT,
    stream0_stride: UINT,
    stream0_vb_size: UINT,
) -> bool {
    if ib.is_null() || stream0_stride == 0 || stream0_offset >= stream0_vb_size {
        return false;
    }
    let Some(index_count) = primitive_index_count(prim_type, prim_count) else {
        return false;
    };
    if index_count == 0 {
        return false;
    }
    let Some((ib_size, ib_fmt, ib_usage, ib_pool, ib_ver, global_mm)) = lookup_ib_meta_copy(ib)
    else {
        return false;
    };
    let elem_bytes: u64 = match ib_fmt {
        D3DFMT_INDEX16 => 2,
        D3DFMT_INDEX32 => 4,
        _ => return false,
    };
    let req_ib_bytes = (start_index as u64)
        .saturating_add(index_count as u64)
        .saturating_mul(elem_bytes);
    if req_ib_bytes > ib_size as u64 {
        return false;
    }
    let max_verts = ((stream0_vb_size - stream0_offset) / stream0_stride) as i64;
    if max_verts <= 0 {
        return false;
    }
    let fits = |mn: u32, mx: u32| -> bool {
        let lo = (base_vertex as i64) + (mn as i64);
        let hi = (base_vertex as i64) + (mx as i64);
        lo >= 0 && hi >= lo && hi < max_verts
    };
    if let Some((gmin, gmax)) = global_mm {
        if fits(gmin, gmax) {
            return true;
        }
    }
    let Some((smin, smax)) = scan_ib_slice_minmax(
        ib,
        ib_size,
        ib_fmt,
        ib_usage,
        ib_pool,
        ib_ver,
        start_index,
        index_count,
    ) else {
        return false;
    };
    fits(smin, smax)
}

/// Reads an exact slice of index bytes from either the dynamic CPU mirror or a `D3DLOCK_READONLY`
/// lock on a `D3DPOOL_MANAGED` (or non-dynamic) index buffer.
unsafe fn read_ib_slice_bytes(
    ib: *mut IDirect3DIndexBuffer9,
    ib_size: u32,
    ib_usage: DWORD,
    ib_pool: D3DPOOL,
    byte_offset: usize,
    byte_len: usize,
) -> Option<Vec<u8>> {
    if byte_len == 0 || byte_offset.checked_add(byte_len)? > ib_size as usize {
        return None;
    }
    // 1. Prefer observed CPU mirror for dynamic buffers (zero lock).
    {
        let guard = STATE.read();
        if let Some(st) = guard.as_ref() {
            if let Some(meta) = st.ib_meta.get(&(ib as usize)) {
                if let Some(buf) = meta.dynamic_bytes.as_ref() {
                    if buf.len() >= byte_offset + byte_len {
                        let touch = DYNAMIC_IB_TOUCH_SEQ.fetch_add(1, Ordering::Relaxed);
                        meta.dynamic_last_touch.store(touch, Ordering::Relaxed);
                        return Some(buf[byte_offset..byte_offset + byte_len].to_vec());
                    }
                }
            }
        }
    }
    // 2. For MANAGED / sysmem non-WRITEONLY buffers, read from CPU sysmem copy.
    // Never lock `D3DPOOL_DEFAULT` or `D3DUSAGE_WRITEONLY` buffers for CPU reading.
    if ib_pool == D3DPOOL_DEFAULT || (ib_usage & D3DUSAGE_WRITEONLY) != 0 {
        return None;
    }
    let _in = InGuardScope::enter();
    let mut ptr: *mut c_void = std::ptr::null_mut();
    if failed(ib_lock(
        ib,
        byte_offset as UINT,
        byte_len as UINT,
        &mut ptr,
        D3DLOCK_READONLY,
    )) || ptr.is_null()
    {
        return None;
    }
    let out = std::slice::from_raw_parts(ptr as *const u8, byte_len).to_vec();
    ib_unlock(ib);
    Some(out)
}

unsafe fn scan_ib_slice_minmax(
    ib: *mut IDirect3DIndexBuffer9,
    ib_size: u32,
    ib_format: D3DFORMAT,
    ib_usage: DWORD,
    ib_pool: D3DPOOL,
    ib_version: u32,
    start_index: u32,
    index_count: u32,
) -> Option<(u32, u32)> {
    if index_count == 0 {
        return None;
    }
    let cache_key = (ib as usize, ib_version, start_index, index_count);
    {
        let guard = STATE.read();
        if let Some(st) = guard.as_ref() {
            if let Some(&mm) = st.slice_minmax.get(&cache_key) {
                return Some(mm);
            }
        }
    }
    let elem_bytes: usize = if ib_format == D3DFMT_INDEX16 {
        2
    } else if ib_format == D3DFMT_INDEX32 {
        4
    } else {
        return None;
    };
    let byte_offset = (start_index as usize).checked_mul(elem_bytes)?;
    let byte_len = (index_count as usize).checked_mul(elem_bytes)?;
    let bytes = read_ib_slice_bytes(ib, ib_size, ib_usage, ib_pool, byte_offset, byte_len)?;
    let mm = if ib_format == D3DFMT_INDEX16 {
        let mut mn = u16::MAX;
        let mut mx = 0u16;
        for c in bytes.chunks_exact(2) {
            let v = u16::from_le_bytes([c[0], c[1]]);
            mn = mn.min(v);
            mx = mx.max(v);
        }
        (mn as u32, mx as u32)
    } else {
        let mut mn = u32::MAX;
        let mut mx = 0u32;
        for c in bytes.chunks_exact(4) {
            let v = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
            mn = mn.min(v);
            mx = mx.max(v);
        }
        (mn, mx)
    };
    with_state_mut(|st| {
        if st.slice_minmax.len() >= MAX_SLICE_CACHE {
            st.slice_minmax.clear();
        }
        st.slice_minmax.insert(cache_key, mm);
    });
    Some(mm)
}

unsafe fn get_or_create_padded_vb(
    dev: *mut IDirect3DDevice9,
    orig_vb: *mut IDirect3DVertexBuffer9,
    orig_meta: VbMeta,
    padded_size: u32,
) -> Option<*mut IDirect3DVertexBuffer9> {
    if orig_vb.is_null() || padded_size <= orig_meta.size {
        return None;
    }
    // Only clone CPU-readable static/managed secondary streams (never lock DEFAULT or WRITEONLY).
    if orig_meta.pool == D3DPOOL_DEFAULT || (orig_meta.usage & D3DUSAGE_WRITEONLY) != 0 {
        return None;
    }
    let key = (orig_vb as usize, orig_meta.version, padded_size);
    let now_frame = FRAMES.load(Ordering::Relaxed);
    {
        let mut guard = STATE.write();
        if let Some(st) = guard.as_mut() {
            if let Some(entry) = st.padded_vbs.get_mut(&key) {
                entry.last_used_frame = now_frame;
                return Some(entry.vb);
            }
        }
    }
    let _in = InGuardScope::enter();
    let mut src_ptr: *mut c_void = std::ptr::null_mut();
    let mut src_copy: Option<Vec<u8>> = None;
    if orig_meta.size > 0
        && succeeded(vb_lock(orig_vb, 0, orig_meta.size, &mut src_ptr, D3DLOCK_READONLY))
        && !src_ptr.is_null()
    {
        src_copy = Some(std::slice::from_raw_parts(src_ptr as *const u8, orig_meta.size as usize).to_vec());
        vb_unlock(orig_vb);
    }
    let src_bytes = src_copy?;
    let mut new_vb: *mut IDirect3DVertexBuffer9 = std::ptr::null_mut();
    if failed(dev_create_vertex_buffer(
        dev,
        padded_size,
        0,
        0,
        D3DPOOL_MANAGED,
        &mut new_vb,
        std::ptr::null_mut(),
    )) || new_vb.is_null()
    {
        return None;
    }
    let mut dst_ptr: *mut c_void = std::ptr::null_mut();
    if failed(vb_lock(new_vb, 0, padded_size, &mut dst_ptr, 0)) || dst_ptr.is_null() {
        com_release(new_vb);
        return None;
    }
    std::ptr::copy_nonoverlapping(src_bytes.as_ptr(), dst_ptr as *mut u8, src_bytes.len());
    if (padded_size as usize) > src_bytes.len() {
        std::ptr::write_bytes(
            (dst_ptr as *mut u8).add(src_bytes.len()),
            0,
            (padded_size as usize) - src_bytes.len(),
        );
    }
    if failed(vb_unlock(new_vb)) {
        com_release(new_vb);
        return None;
    }
    let bytes = padded_size as usize;
    with_state_mut(|st| {
        if let Some(existing) = st.padded_vbs.get_mut(&key) {
            existing.last_used_frame = now_frame;
            com_release(new_vb);
            return Some(existing.vb);
        }
        // V59/V60.2: True LRU eviction restricted to entries idle >= GAME_BUFFER_KEEPALIVE_FRAMES
        // (16 frames) + 24-frame deferred COM retirement (NEVER evict or release in-flight VBs!).
        while (st.padded_vbs.len() >= MAX_PADDED_VB_ENTRIES
            || st.padded_vb_bytes_total.saturating_add(bytes) > MAX_PADDED_VB_TOTAL_BYTES)
            && !st.padded_vbs.is_empty()
        {
            let oldest_key = st
                .padded_vbs
                .iter()
                .filter(|(_, e)| now_frame.wrapping_sub(e.last_used_frame) >= GAME_BUFFER_KEEPALIVE_FRAMES)
                .min_by_key(|(_, e)| e.last_used_frame)
                .map(|(k, _)| *k);
            let Some(ok) = oldest_key else {
                break;
            };
            if let Some(evicted) = st.padded_vbs.remove(&ok) {
                st.padded_vb_bytes_total = st.padded_vb_bytes_total.saturating_sub(evicted.bytes);
                defer_com_release(evicted.vb, now_frame, DEFAULT_RETIRE_DELAY_FRAMES);
            }
        }
        if st.padded_vb_bytes_total.saturating_add(bytes) > MAX_PADDED_VB_TOTAL_BYTES * 2 {
            defer_com_release(new_vb, now_frame, DEFAULT_RETIRE_DELAY_FRAMES);
            return None;
        }
        st.padded_vb_bytes_total += bytes;
        st.padded_vbs.insert(
            key,
            PaddedVbEntry {
                vb: new_vb,
                bytes,
                last_used_frame: now_frame,
            },
        );
        Some(new_vb)
    })
}

unsafe fn get_or_create_sanitized_ib(
    dev: *mut IDirect3DDevice9,
    ib: *mut IDirect3DIndexBuffer9,
    ib_size: u32,
    ib_format: D3DFORMAT,
    ib_usage: DWORD,
    ib_pool: D3DPOOL,
    ib_version: u32,
    prim_type: D3DPRIMITIVETYPE,
    start_index: UINT,
    prim_count: UINT,
    min_allowed: i64,
    max_allowed: i64,
) -> Option<(*mut IDirect3DIndexBuffer9, D3DPRIMITIVETYPE, UINT, UINT, UINT)> {
    let key = SanitizedIbKey {
        ib: ib as usize,
        version: ib_version,
        prim_type,
        start_index,
        prim_count,
        min_allowed,
        max_allowed,
    };
    let now_frame = FRAMES.load(Ordering::Relaxed);
    {
        let mut guard = STATE.write();
        if let Some(st) = guard.as_mut() {
            if let Some(entry) = st.sanitized_ibs.get_mut(&key) {
                entry.last_used_frame = now_frame;
                return Some((
                    entry.ib,
                    entry.prim_type,
                    entry.prim_count,
                    entry.min_index,
                    entry.max_index,
                ));
            }
        }
    }

    let index_count = primitive_index_count(prim_type, prim_count)?;
    let elem_bytes: usize = if ib_format == D3DFMT_INDEX16 {
        2
    } else if ib_format == D3DFMT_INDEX32 {
        4
    } else {
        return None;
    };
    let byte_offset = (start_index as usize).checked_mul(elem_bytes)?;
    let byte_len = (index_count as usize).checked_mul(elem_bytes)?;
    let raw = read_ib_slice_bytes(ib, ib_size, ib_usage, ib_pool, byte_offset, byte_len)?;

    let (out_prim_type, out_prim_count, out_min, out_max, out_bytes_vec): (
        D3DPRIMITIVETYPE,
        UINT,
        UINT,
        UINT,
        Vec<u8>,
    ) = if ib_format == D3DFMT_INDEX16 {
        let mut src_u16 = Vec::with_capacity(index_count as usize);
        for c in raw.chunks_exact(2) {
            src_u16.push(u16::from_le_bytes([c[0], c[1]]));
        }
        let san = sanitize_indices_u16(prim_type, &src_u16, min_allowed, max_allowed)?;
        if san.prim_count == 0 {
            return Some((std::ptr::null_mut(), san.prim_type, 0, 0, 0));
        }
        let mut bytes = Vec::with_capacity(san.indices.len() * 2);
        for v in san.indices {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        (san.prim_type, san.prim_count, san.min_index, san.max_index, bytes)
    } else {
        let mut src_u32 = Vec::with_capacity(index_count as usize);
        for c in raw.chunks_exact(4) {
            src_u32.push(u32::from_le_bytes([c[0], c[1], c[2], c[3]]));
        }
        let san = sanitize_indices_u32(prim_type, &src_u32, min_allowed, max_allowed)?;
        if san.prim_count == 0 {
            return Some((std::ptr::null_mut(), san.prim_type, 0, 0, 0));
        }
        let mut bytes = Vec::with_capacity(san.indices.len() * 4);
        for v in san.indices {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        (san.prim_type, san.prim_count, san.min_index, san.max_index, bytes)
    };

    let _in = InGuardScope::enter();
    let mut new_ib: *mut IDirect3DIndexBuffer9 = std::ptr::null_mut();
    if failed(dev_create_index_buffer(
        dev,
        out_bytes_vec.len() as UINT,
        0,
        ib_format,
        D3DPOOL_MANAGED,
        &mut new_ib,
        std::ptr::null_mut(),
    )) || new_ib.is_null()
    {
        return None;
    }
    let mut dst_ptr: *mut c_void = std::ptr::null_mut();
    if failed(ib_lock(new_ib, 0, out_bytes_vec.len() as UINT, &mut dst_ptr, 0)) || dst_ptr.is_null()
    {
        com_release(new_ib);
        return None;
    }
    std::ptr::copy_nonoverlapping(out_bytes_vec.as_ptr(), dst_ptr as *mut u8, out_bytes_vec.len());
    if failed(ib_unlock(new_ib)) {
        com_release(new_ib);
        return None;
    }

    let bytes_len = out_bytes_vec.len();
    with_state_mut(|st| {
        if let Some(existing) = st.sanitized_ibs.get_mut(&key) {
            existing.last_used_frame = now_frame;
            com_release(new_ib);
            return Some((
                existing.ib,
                existing.prim_type,
                existing.prim_count,
                existing.min_index,
                existing.max_index,
            ));
        }
        // V59/V60.2: True LRU eviction restricted to entries idle >= GAME_BUFFER_KEEPALIVE_FRAMES
        // (16 frames) + 24-frame deferred COM retirement (NEVER evict or release in-flight IBs!).
        while (st.sanitized_ibs.len() >= MAX_SANITIZED_IB_ENTRIES
            || st.sanitized_ib_bytes_total.saturating_add(bytes_len) > MAX_SANITIZED_IB_TOTAL_BYTES)
            && !st.sanitized_ibs.is_empty()
        {
            let oldest_key = st
                .sanitized_ibs
                .iter()
                .filter(|(_, e)| now_frame.wrapping_sub(e.last_used_frame) >= GAME_BUFFER_KEEPALIVE_FRAMES)
                .min_by_key(|(_, e)| e.last_used_frame)
                .map(|(k, _)| *k);
            let Some(ok) = oldest_key else {
                break;
            };
            if let Some(evicted) = st.sanitized_ibs.remove(&ok) {
                st.sanitized_ib_bytes_total =
                    st.sanitized_ib_bytes_total.saturating_sub(evicted.bytes);
                defer_com_release(evicted.ib, now_frame, DEFAULT_RETIRE_DELAY_FRAMES);
            }
        }
        if st.sanitized_ib_bytes_total.saturating_add(bytes_len) > MAX_SANITIZED_IB_TOTAL_BYTES * 2 {
            defer_com_release(new_ib, now_frame, DEFAULT_RETIRE_DELAY_FRAMES);
            return None;
        }
        st.sanitized_ib_bytes_total += bytes_len;
        st.sanitized_ibs.insert(
            key,
            SanitizedIbEntry {
                ib: new_ib,
                prim_type: out_prim_type,
                prim_count: out_prim_count,
                min_index: out_min,
                max_index: out_max,
                bytes: bytes_len,
                last_used_frame: now_frame,
            },
        );
        Some((new_ib, out_prim_type, out_prim_count, out_min, out_max))
    })
}

#[derive(Clone, Copy, Debug)]
pub struct IndexedDrawPlan {
    pub skip: bool,
    pub prim_type: D3DPRIMITIVETYPE,
    pub base_vertex: INT,
    pub min_vertex: UINT,
    pub num_vertices: UINT,
    pub start_index: UINT,
    pub prim_count: UINT,
}

struct SavedStream {
    stream: UINT,
    vb: *mut IDirect3DVertexBuffer9,
    offset: UINT,
    stride: UINT,
}

#[inline]
unsafe fn resolve_bound_decl(
    dev: *mut IDirect3DDevice9,
) -> (*mut IDirect3DVertexDeclaration9, ComRef<IDirect3DVertexDeclaration9>) {
    if SHADOW_HOOKS_ACTIVE.load(Ordering::Relaxed) && SHADOW_DECL_KNOWN.load(Ordering::Acquire) {
        return (
            SHADOW_DECL_PTR.load(Ordering::Relaxed) as *mut IDirect3DVertexDeclaration9,
            ComRef::null(),
        );
    }
    let mut r: ComRef<IDirect3DVertexDeclaration9> = ComRef::null();
    if succeeded(dev_get_vertex_declaration(dev, r.out_ptr())) {
        let p = r.as_ptr();
        SHADOW_DECL_PTR.store(p as usize, Ordering::Relaxed);
        SHADOW_DECL_KNOWN.store(true, Ordering::Release);
        (p, r)
    } else {
        (std::ptr::null_mut(), ComRef::null())
    }
}

#[inline]
unsafe fn resolve_bound_ib(
    dev: *mut IDirect3DDevice9,
) -> (*mut IDirect3DIndexBuffer9, ComRef<IDirect3DIndexBuffer9>) {
    if SHADOW_HOOKS_ACTIVE.load(Ordering::Relaxed) && SHADOW_IB_KNOWN.load(Ordering::Acquire) {
        return (
            SHADOW_IB_PTR.load(Ordering::Relaxed) as *mut IDirect3DIndexBuffer9,
            ComRef::null(),
        );
    }
    let mut r: ComRef<IDirect3DIndexBuffer9> = ComRef::null();
    if succeeded(dev_get_indices(dev, r.out_ptr())) {
        let p = r.as_ptr();
        SHADOW_IB_PTR.store(p as usize, Ordering::Relaxed);
        SHADOW_IB_KNOWN.store(true, Ordering::Release);
        (p, r)
    } else {
        (std::ptr::null_mut(), ComRef::null())
    }
}

#[inline]
unsafe fn resolve_bound_tci0(dev: *mut IDirect3DDevice9) -> u8 {
    if SHADOW_HOOKS_ACTIVE.load(Ordering::Relaxed) && SHADOW_TCI0_KNOWN.load(Ordering::Acquire) {
        return (SHADOW_TCI0_VAL.load(Ordering::Relaxed) & 7) as u8;
    }
    let mut tci_raw = 0u32;
    if succeeded(dev_get_texture_stage_state(
        dev,
        0,
        D3DTSS_TEXCOORDINDEX,
        &mut tci_raw,
    )) {
        let v = tci_raw & 7;
        SHADOW_TCI0_VAL.store(v, Ordering::Relaxed);
        SHADOW_TCI0_KNOWN.store(true, Ordering::Release);
        v as u8
    } else {
        0
    }
}

#[inline]
unsafe fn resolve_bound_stream(
    dev: *mut IDirect3DDevice9,
    s: usize,
) -> (*mut IDirect3DVertexBuffer9, u32, u32, ComRef<IDirect3DVertexBuffer9>) {
    if s < 16
        && SHADOW_HOOKS_ACTIVE.load(Ordering::Relaxed)
        && SHADOW_STREAM_KNOWN[s].load(Ordering::Acquire)
    {
        return (
            SHADOW_STREAM_VB[s].load(Ordering::Relaxed) as *mut IDirect3DVertexBuffer9,
            SHADOW_STREAM_OFF[s].load(Ordering::Relaxed),
            SHADOW_STREAM_STRIDE[s].load(Ordering::Relaxed),
            ComRef::null(),
        );
    }
    let mut r: ComRef<IDirect3DVertexBuffer9> = ComRef::null();
    let (mut off, mut stride) = (0u32, 0u32);
    if succeeded(dev_get_stream_source(dev, s as UINT, r.out_ptr(), &mut off, &mut stride)) {
        let p = r.as_ptr();
        if s < 16 {
            SHADOW_STREAM_VB[s].store(p as usize, Ordering::Relaxed);
            SHADOW_STREAM_OFF[s].store(off, Ordering::Relaxed);
            SHADOW_STREAM_STRIDE[s].store(stride, Ordering::Relaxed);
            SHADOW_STREAM_KNOWN[s].store(true, Ordering::Release);
        }
        (p, off, stride, r)
    } else {
        (std::ptr::null_mut(), 0, 0, ComRef::null())
    }
}

/// RAII scope that restores any temporarily swapped `VertexDeclaration`, `StreamSource`,
/// or `Indices` immediately after the draw call returns.
pub struct VertexRangeGuard {
    dev: *mut IDirect3DDevice9,
    saved_decl: *mut IDirect3DVertexDeclaration9,
    saved_ib: *mut IDirect3DIndexBuffer9,
    saved_streams: [Option<SavedStream>; 4],
    saved_stream_count: usize,
    exact_verified: bool,
    slice_fallback: bool,
}

impl VertexRangeGuard {
    #[inline]
    fn noop() -> Self {
        Self::noop_verified(false, false)
    }

    #[inline]
    fn noop_verified(exact_verified: bool, slice_fallback: bool) -> Self {
        Self {
            dev: std::ptr::null_mut(),
            saved_decl: std::ptr::null_mut(),
            saved_ib: std::ptr::null_mut(),
            saved_streams: [None, None, None, None],
            saved_stream_count: 0,
            exact_verified,
            slice_fallback,
        }
    }

    #[inline]
    pub fn has_temporary_override(&self) -> bool {
        !self.saved_ib.is_null() || !self.saved_decl.is_null() || self.saved_stream_count > 0
    }

    /// True only when real IB indices for this draw were CPU-verified (not estimated).
    #[inline]
    pub fn is_exact_verified(&self) -> bool {
        self.exact_verified
    }

    /// True when the draw only passed via sub-slice IB fallback (`slicePass`) because the full
    /// IB's global bounds overflowed at least one bound VB; such shared IBs must stay on VS.
    #[inline]
    pub fn used_slice_fallback(&self) -> bool {
        self.slice_fallback
    }

    unsafe fn push_saved_stream(
        &mut self,
        stream: UINT,
        vb: *mut IDirect3DVertexBuffer9,
        offset: UINT,
        stride: UINT,
    ) {
        if self.saved_stream_count < self.saved_streams.len() {
            com_add_ref(vb);
            self.saved_streams[self.saved_stream_count] = Some(SavedStream {
                stream,
                vb,
                offset,
                stride,
            });
            self.saved_stream_count += 1;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub unsafe fn prepare_indexed(
        dev: *mut IDirect3DDevice9,
        active_world: bool,
        ps: u64,
        vs: u64,
        prim_type: D3DPRIMITIVETYPE,
        base_vertex: INT,
        min_vertex: UINT,
        num_vertices: UINT,
        start_index: UINT,
        prim_count: UINT,
    ) -> (Self, IndexedDrawPlan) {
        let mut plan = IndexedDrawPlan {
            skip: false,
            prim_type,
            base_vertex,
            min_vertex,
            num_vertices,
            start_index,
            prim_count,
        };
        if !active_world || !ENABLED.load(Ordering::Relaxed) || prim_count == 0 {
            return (Self::noop(), plan);
        }
        let Some(index_count) = primitive_index_count(prim_type, prim_count) else {
            return (Self::noop(), plan);
        };
        if index_count == 0 {
            return (Self::noop(), plan);
        }

        let (decl_ptr, _decl_guard) = resolve_bound_decl(dev);
        if decl_ptr.is_null() {
            return (Self::noop(), plan);
        }
        let texcoord_index = resolve_bound_tci0(dev);
        let (ib_ptr, _ib_guard) = resolve_bound_ib(dev);
        if ib_ptr.is_null() {
            return (Self::noop(), plan);
        }

        // V59 Option A: Ultra-fast TLS `FAST_PASS_CACHE` probe (zero `Get*`, zero Vec clone!)
        let mut fast_key_opt: Option<FastPassKey> = None;
        let fast_gen = FAST_PASS_GEN.load(Ordering::Relaxed);
        if SHADOW_HOOKS_ACTIVE.load(Ordering::Relaxed)
            && SHADOW_STREAM_KNOWN[0].load(Ordering::Acquire)
        {
            let vb0_ptr = SHADOW_STREAM_VB[0].load(Ordering::Relaxed);
            let vb0_off = SHADOW_STREAM_OFF[0].load(Ordering::Relaxed);
            let vb0_stride = SHADOW_STREAM_STRIDE[0].load(Ordering::Relaxed);
            let s1_known = SHADOW_STREAM_KNOWN[1].load(Ordering::Acquire);
            let vb1_ptr = if s1_known {
                SHADOW_STREAM_VB[1].load(Ordering::Relaxed)
            } else {
                0
            };
            let vb1_off = if s1_known {
                SHADOW_STREAM_OFF[1].load(Ordering::Relaxed)
            } else {
                0
            };
            let vb1_stride = if s1_known {
                SHADOW_STREAM_STRIDE[1].load(Ordering::Relaxed)
            } else {
                0
            };
            let quick_versions = {
                let guard = STATE.read();
                guard.as_ref().and_then(|st| {
                    let decl_entry = st.decls.iter().find(|e| e.decl == decl_ptr)?;
                    let mask = active_checked_stream_mask(&decl_entry.elements, texcoord_index);
                    if mask == 0 || (mask & !0b11) != 0 {
                        return None;
                    }
                    if (mask & 2) != 0 && !s1_known {
                        return None;
                    }
                    let ibm = st.ib_meta.get(&(ib_ptr as usize))?;
                    let (vb0_ver, vb0_sz) = if (mask & 1) != 0 {
                        let m = st.vb_meta.get(&vb0_ptr)?;
                        (m.version, m.size)
                    } else {
                        (0, 0)
                    };
                    let (vb1_ver, vb1_sz) = if (mask & 2) != 0 {
                        if vb1_ptr != 0 {
                            let m = st.vb_meta.get(&vb1_ptr)?;
                            (m.version, m.size)
                        } else {
                            (0, 0)
                        }
                    } else {
                        (0, 0)
                    };
                    Some((ibm.version, ibm.size, vb0_ver, vb0_sz, vb1_ver, vb1_sz))
                })
            };
            if let Some((ib_ver, ib_sz, vb0_ver, vb0_sz, vb1_ver, vb1_sz)) = quick_versions {
                let fp_key = FastPassKey {
                    decl: decl_ptr as usize,
                    tci0: texcoord_index,
                    ib: ib_ptr as usize,
                    ib_ver,
                    vb0: vb0_ptr,
                    vb0_off,
                    vb0_stride,
                    vb0_ver,
                    vb1: vb1_ptr,
                    vb1_off,
                    vb1_stride,
                    vb1_ver,
                    prim_type,
                    base_vertex,
                    min_vertex,
                    num_vertices,
                    start_index,
                    prim_count,
                };
                if FAST_PASS_CACHE.with(|c| c.borrow().lookup(&fp_key, fast_gen)) {
                    let pin_frame = current_vram_frame().max(FRAMES.load(Ordering::Relaxed));
                    let _ = pin_active_game_ib(ib_ptr, ib_sz as usize, pin_frame, false);
                    if vb0_ptr != 0 {
                        let _ = pin_active_game_vb(
                            vb0_ptr as *mut IDirect3DVertexBuffer9,
                            vb0_sz as usize,
                            pin_frame,
                            false,
                        );
                    }
                    if vb1_ptr != 0 {
                        let _ = pin_active_game_vb(
                            vb1_ptr as *mut IDirect3DVertexBuffer9,
                            vb1_sz as usize,
                            pin_frame,
                            false,
                        );
                    }
                    STAT_CHECKED.fetch_add(1, Ordering::Relaxed);
                    STAT_CACHE_HITS.fetch_add(1, Ordering::Relaxed);
                    STAT_FAST_PASS.fetch_add(1, Ordering::Relaxed);
                    return (Self::noop_verified(true, false), plan);
                }
                fast_key_opt = Some(fp_key);
            }
        }

        let Some(elements) = lookup_or_cache_decl(decl_ptr) else {
            return (Self::noop(), plan);
        };
        let stream_mask = active_checked_stream_mask(&elements, texcoord_index);
        if stream_mask == 0 {
            return (Self::noop(), plan);
        }

        let Some((ib_size, ib_format, ib_usage, ib_pool, ib_version, global_mm)) =
            lookup_ib_meta_copy(ib_ptr)
        else {
            return (Self::noop(), plan);
        };

        // V60.1: Enforce strict IB byte-size bounds so `DrawIndexedPrimitive` can never read
        // past the end of the bound index buffer (protects DXVK-Remix `buildBLAS` reads).
        let ib_elem_bytes: u32 = if ib_format == D3DFMT_INDEX16 {
            2
        } else if ib_format == D3DFMT_INDEX32 {
            4
        } else {
            0
        };
        let mut ib_clamped = false;
        let mut effective_index_count = index_count;
        if ib_elem_bytes != 0 {
            let safe_prims =
                clamp_indexed_primitives_to_ib(prim_type, start_index, prim_count, ib_size, ib_elem_bytes);
            if safe_prims == 0 {
                plan.skip = true;
                STAT_SKIPPED_EMPTY.fetch_add(1, Ordering::Relaxed);
                return (Self::noop(), plan);
            }
            if safe_prims < prim_count {
                plan.prim_count = safe_prims;
                ib_clamped = true;
                effective_index_count = primitive_index_count(prim_type, safe_prims).unwrap_or(0);
            }
        }

        let mut streams = [BoundStreamInfo::default(); 16];
        let mut stream_vb_ptrs: [*mut IDirect3DVertexBuffer9; 16] = [std::ptr::null_mut(); 16];
        let mut _stream_vb_guards: [ComRef<IDirect3DVertexBuffer9>; 16] = Default::default();
        let mut stream_metas: [Option<VbMeta>; 16] = [None; 16];
        for s in 0..16usize {
            if (stream_mask & (1u16 << s)) == 0 {
                continue;
            }
            let (vb_p, off, stride, vb_g) = resolve_bound_stream(dev, s);
            _stream_vb_guards[s] = vb_g;
            stream_vb_ptrs[s] = vb_p;
            if !vb_p.is_null() {
                if let Some(meta) = lookup_vb_meta(vb_p) {
                    streams[s] = BoundStreamInfo {
                        bound: true,
                        vb_size: meta.size,
                        offset: off,
                        stride,
                    };
                    stream_metas[s] = Some(meta);
                }
            }
        }

        if fast_key_opt.is_none() && (stream_mask & !0b11) == 0 {
            let vb0_ver = stream_metas[0].map_or(0, |m| m.version);
            let vb1_ver = stream_metas[1].map_or(0, |m| m.version);
            fast_key_opt = Some(FastPassKey {
                decl: decl_ptr as usize,
                tci0: texcoord_index,
                ib: ib_ptr as usize,
                ib_ver: ib_version,
                vb0: stream_vb_ptrs[0] as usize,
                vb0_off: streams[0].offset,
                vb0_stride: streams[0].stride,
                vb0_ver,
                vb1: stream_vb_ptrs[1] as usize,
                vb1_off: streams[1].offset,
                vb1_stride: streams[1].stride,
                vb1_ver,
                prim_type,
                base_vertex,
                min_vertex,
                num_vertices,
                start_index,
                prim_count,
            });
        }

        STAT_CHECKED.fetch_add(1, Ordering::Relaxed);

        // Pin active game IB + bound stream VBs for `GAME_BUFFER_KEEPALIVE_FRAMES` so async
        // Remix Plus 2.0.0 `buildBLAS` / DLFG frames never hit Use-After-Free on sector unload,
        // and mark them `ever_drawn` once so any subsequent in-place Lock/Unlock permanently
        // excludes them from StaticFfpBypass / Remix `merged BLAS`.
        let pin_frame = current_vram_frame().max(FRAMES.load(Ordering::Relaxed));
        let _ = pin_active_game_ib(ib_ptr, ib_size as usize, pin_frame, false);
        let mut drawn_vbs = [0usize; 16];
        let mut drawn_vb_count = 0usize;
        for s in 0..16usize {
            if !stream_vb_ptrs[s].is_null() {
                let _ = pin_active_game_vb(
                    stream_vb_ptrs[s],
                    streams[s].vb_size as usize,
                    pin_frame,
                    false,
                );
                drawn_vbs[drawn_vb_count] = stream_vb_ptrs[s] as usize;
                drawn_vb_count += 1;
            }
        }
        mark_buffers_ever_drawn(ib_ptr as usize, &drawn_vbs[..drawn_vb_count]);

        let max_v_for_decl_range = max_valid_vertex_index(&elements, texcoord_index, &streams, false);

        // Fast path: if the whole IB's observed (global_min, global_max) passes, every slice passes!
        if let Some((g_min, g_max)) = global_mm {
            let first_v = (base_vertex as i64) + (g_min as i64);
            let vc = g_max.saturating_sub(g_min).saturating_add(1);
            if matches!(
                check_remix_v2_vertex_range(&elements, texcoord_index, &streams, first_v, vc),
                VertexRangeCheck::Pass
            ) {
                let mut decl_range_modified = false;
                if let Some(max_v) = max_v_for_decl_range {
                    let (smin, snum, mod_flag) = sanitize_declared_vertex_range(
                        base_vertex,
                        plan.min_vertex,
                        plan.num_vertices,
                        max_v,
                        Some((g_min, g_max)),
                    );
                    if mod_flag {
                        plan.min_vertex = smin;
                        plan.num_vertices = snum;
                        decl_range_modified = true;
                    }
                }
                if !ib_clamped && !decl_range_modified {
                    if let Some(fp_key) = fast_key_opt {
                        FAST_PASS_CACHE.with(|c| c.borrow_mut().insert(fp_key, fast_gen));
                    }
                }
                STAT_FAST_PASS.fetch_add(1, Ordering::Relaxed);
                return (Self::noop_verified(true, false), plan);
            }
        }

        // Slow path: scan exact draw slice [start_index .. start_index + effective_index_count).
        let exact_mm = scan_ib_slice_minmax(
            ib_ptr,
            ib_size,
            ib_format,
            ib_usage,
            ib_pool,
            ib_version,
            start_index,
            effective_index_count,
        );
        let (slice_min, slice_max, have_exact) = match exact_mm {
            Some((mn, mx)) => (mn, mx, true),
            None => {
                // Fallback estimate when IB is unreadable (e.g. dynamic IB before first observed lock).
                let est_max = min_vertex.saturating_add(num_vertices.saturating_sub(1));
                (min_vertex, est_max, false)
            }
        };
        let first_v = (base_vertex as i64) + (slice_min as i64);
        let vc = slice_max.saturating_sub(slice_min).saturating_add(1);
        let check = check_remix_v2_vertex_range(&elements, texcoord_index, &streams, first_v, vc);
        let VertexRangeCheck::Fail {
            failing_streams_mask,
            color0_only,
            secondary_only,
            negative_first,
            first_failing_stream,
        } = check
        else {
            let mut decl_range_modified = false;
            if let Some(max_v) = max_v_for_decl_range {
                let (smin, snum, mod_flag) = sanitize_declared_vertex_range(
                    base_vertex,
                    plan.min_vertex,
                    plan.num_vertices,
                    max_v,
                    if have_exact {
                        Some((slice_min, slice_max))
                    } else {
                        None
                    },
                );
                if mod_flag {
                    plan.min_vertex = smin;
                    plan.num_vertices = snum;
                    decl_range_modified = true;
                }
            }
            // Do NOT populate FAST_PASS_CACHE from slice-fallback draws so `used_slice_fallback()`
            // remains deterministically true on every frame for shared/sub-sliced IBs.
            let _ = decl_range_modified;
            STAT_SLICE_PASS.fetch_add(1, Ordering::Relaxed);
            return (Self::noop_verified(have_exact, true), plan);
        };

        // Log first N distinct failure signatures for telemetry.
        with_state_mut(|st| {
            let sig = (ps, vs, prim_type, failing_streams_mask);
            if st.logged_samples.len() < MAX_LOGGED_SAMPLES && st.logged_samples.insert(sig) {
                log_msg!(
                    "[V57-VERTEX-RANGE-SAMPLE] ps={:016X} vs={:016X} pt={} base={} min={} verts={} start={} prim={} slice={}..{} exact={} failMask={:#06X} colorOnly={} secOnly={} neg={} s0=({}/{}/{}) s1=({}/{}/{}) s2=({}/{}/{})\n",
                    ps, vs, prim_type, base_vertex, min_vertex, num_vertices, start_index, prim_count,
                    slice_min, slice_max, have_exact as i32, failing_streams_mask,
                    color0_only as i32, secondary_only as i32, negative_first as i32,
                    streams[0].vb_size, streams[0].offset, streams[0].stride,
                    streams[1].vb_size, streams[1].offset, streams[1].stride,
                    streams[2].vb_size, streams[2].offset, streams[2].stride
                );
            }
        });

        let mut guard = Self::noop();
        guard.dev = dev;

        // Fix 1: Failing ONLY on COLOR0 (Remix ignores vertex color via ignoreAllVertexColorBakedLighting).
        if color0_only {
            if let Some(stripped) = get_or_create_stripped_color0_decl(dev, decl_ptr) {
                if succeeded(dev_set_vertex_declaration(dev, stripped)) {
                    com_add_ref(decl_ptr);
                    guard.saved_decl = decl_ptr;
                    STAT_FIXED_COLOR_DECL.fetch_add(1, Ordering::Relaxed);
                    return (guard, plan);
                }
            }
        }

        // Fix 2: Stream 0 passes and ONLY secondary stream(s) > 0 are short -> zero-pad shadow VB(s).
        if secondary_only && have_exact {
            let mut stripped_color = false;
            let mut all_secondary_fixed = true;
            // First strip COLOR0 if present on a failing secondary stream so we never clone a color-only stream.
            if let Some(stripped) = get_or_create_stripped_color0_decl(dev, decl_ptr) {
                let mut tmp_streams = streams;
                // Re-check whether stripping COLOR0 alone reduces failing streams.
                let color_stripped_elems: Vec<CheckedDeclElement> = elements
                    .iter()
                    .copied()
                    .filter(|e| !(e.usage == crate::ffi::d3d9::D3DDECLUSAGE_COLOR && e.usage_index == 0))
                    .collect();
                if matches!(
                    check_remix_v2_vertex_range(
                        &color_stripped_elems,
                        texcoord_index,
                        &tmp_streams,
                        first_v,
                        vc
                    ),
                    VertexRangeCheck::Pass
                ) {
                    if succeeded(dev_set_vertex_declaration(dev, stripped)) {
                        com_add_ref(decl_ptr);
                        guard.saved_decl = decl_ptr;
                        STAT_FIXED_COLOR_DECL.fetch_add(1, Ordering::Relaxed);
                        return (guard, plan);
                    }
                }
                let _ = &mut tmp_streams;
            }

            let mut patched_streams = streams;
            for s in 1..16usize {
                if (failing_streams_mask & (1u16 << s)) == 0 {
                    continue;
                }
                let Some(meta) = stream_metas[s] else {
                    all_secondary_fixed = false;
                    break;
                };
                let Some(req_bytes) = required_stream_bytes_for_range(
                    &elements,
                    texcoord_index,
                    s as u8,
                    streams[s],
                    first_v,
                    vc,
                    stripped_color,
                ) else {
                    all_secondary_fixed = false;
                    break;
                };
                if req_bytes <= streams[s].vb_size {
                    continue;
                }
                let Some(padded_vb) = get_or_create_padded_vb(dev, stream_vb_ptrs[s], meta, req_bytes)
                else {
                    all_secondary_fixed = false;
                    break;
                };
                if succeeded(dev_set_stream_source(
                    dev,
                    s as UINT,
                    padded_vb,
                    streams[s].offset,
                    streams[s].stride,
                )) {
                    guard.push_saved_stream(
                        s as UINT,
                        stream_vb_ptrs[s],
                        streams[s].offset,
                        streams[s].stride,
                    );
                    patched_streams[s].vb_size = req_bytes;
                } else {
                    all_secondary_fixed = false;
                    break;
                }
            }
            if all_secondary_fixed
                && matches!(
                    check_remix_v2_vertex_range(
                        &elements,
                        texcoord_index,
                        &patched_streams,
                        first_v,
                        vc
                    ),
                    VertexRangeCheck::Pass
                )
            {
                STAT_FIXED_SHORT_STREAM.fetch_add(1, Ordering::Relaxed);
                return (guard, plan);
            }
            // Roll back partial secondary swaps before trying Fix 3.
            drop(guard);
            guard = Self::noop();
            guard.dev = dev;
            let _ = &mut stripped_color;
        }

        // Fix 3: Out-of-range IB indices, negative BaseVertexIndex + minIndex, or short Stream 0.
        // Combine with COLOR0 stripping if COLOR0 is bound on an even shorter stream.
        let mut ignore_color0 = false;
        let max_v_with_color = max_valid_vertex_index(&elements, texcoord_index, &streams, false);
        let max_v_no_color = max_valid_vertex_index(&elements, texcoord_index, &streams, true);
        let effective_max_v = match (max_v_with_color, max_v_no_color) {
            (Some(a), Some(b)) if b > a => {
                if let Some(stripped) = get_or_create_stripped_color0_decl(dev, decl_ptr) {
                    if succeeded(dev_set_vertex_declaration(dev, stripped)) {
                        com_add_ref(decl_ptr);
                        guard.saved_decl = decl_ptr;
                        ignore_color0 = true;
                        Some(b)
                    } else {
                        Some(a)
                    }
                } else {
                    Some(a)
                }
            }
            (None, Some(b)) => {
                if let Some(stripped) = get_or_create_stripped_color0_decl(dev, decl_ptr) {
                    if succeeded(dev_set_vertex_declaration(dev, stripped)) {
                        com_add_ref(decl_ptr);
                        guard.saved_decl = decl_ptr;
                        ignore_color0 = true;
                        Some(b)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            (a, _) => a,
        };
        let _ = (ignore_color0, first_failing_stream);

        if let Some(max_v) = effective_max_v {
            let min_allowed_idx = (-(base_vertex as i64)).max(0);
            let max_allowed_idx = max_v.saturating_sub(base_vertex as i64);
            if let Some((san_ib, san_pt, san_prims, san_min, san_max)) = get_or_create_sanitized_ib(
                dev,
                ib_ptr,
                ib_size,
                ib_format,
                ib_usage,
                ib_pool,
                ib_version,
                prim_type,
                start_index,
                plan.prim_count,
                min_allowed_idx,
                max_allowed_idx,
            ) {
                if san_prims == 0 || san_ib.is_null() {
                    plan.skip = true;
                    STAT_SKIPPED_EMPTY.fetch_add(1, Ordering::Relaxed);
                    return (guard, plan);
                }
                if succeeded(dev_set_indices(dev, san_ib)) {
                    com_add_ref(ib_ptr);
                    guard.saved_ib = ib_ptr;
                    plan.prim_type = san_pt;
                    plan.min_vertex = san_min;
                    plan.num_vertices = san_max.saturating_sub(san_min).saturating_add(1);
                    plan.start_index = 0;
                    plan.prim_count = san_prims;
                    STAT_FIXED_INDEX_BUF.fetch_add(1, Ordering::Relaxed);
                    return (guard, plan);
                }
            }
        }

        STAT_UNFIXABLE.fetch_add(1, Ordering::Relaxed);
        (guard, plan)
    }

    pub unsafe fn prepare_non_indexed(
        dev: *mut IDirect3DDevice9,
        active_world: bool,
        ps: u64,
        vs: u64,
        prim_type: D3DPRIMITIVETYPE,
        start_vertex: UINT,
        prim_count: UINT,
    ) -> (Self, UINT) {
        if !active_world || !ENABLED.load(Ordering::Relaxed) || prim_count == 0 {
            return (Self::noop(), prim_count);
        }
        let Some(vertex_count) = primitive_index_count(prim_type, prim_count) else {
            return (Self::noop(), prim_count);
        };
        if vertex_count == 0 {
            return (Self::noop(), prim_count);
        }

        let (decl_ptr, _decl_guard) = resolve_bound_decl(dev);
        if decl_ptr.is_null() {
            return (Self::noop(), prim_count);
        }
        let Some(elements) = lookup_or_cache_decl(decl_ptr) else {
            return (Self::noop(), prim_count);
        };
        let texcoord_index = resolve_bound_tci0(dev);
        let stream_mask = active_checked_stream_mask(&elements, texcoord_index);
        if stream_mask == 0 {
            return (Self::noop(), prim_count);
        }

        let mut streams = [BoundStreamInfo::default(); 16];
        let mut stream_vb_ptrs: [*mut IDirect3DVertexBuffer9; 16] = [std::ptr::null_mut(); 16];
        let mut _stream_vb_guards: [ComRef<IDirect3DVertexBuffer9>; 16] = Default::default();
        let mut stream_metas: [Option<VbMeta>; 16] = [None; 16];
        for s in 0..16usize {
            if (stream_mask & (1u16 << s)) == 0 {
                continue;
            }
            let (vb_p, off, stride, vb_g) = resolve_bound_stream(dev, s);
            _stream_vb_guards[s] = vb_g;
            stream_vb_ptrs[s] = vb_p;
            if !vb_p.is_null() {
                if let Some(meta) = lookup_vb_meta(vb_p) {
                    streams[s] = BoundStreamInfo {
                        bound: true,
                        vb_size: meta.size,
                        offset: off,
                        stride,
                    };
                    stream_metas[s] = Some(meta);
                }
            }
        }

        STAT_CHECKED.fetch_add(1, Ordering::Relaxed);
        let pin_frame = current_vram_frame().max(FRAMES.load(Ordering::Relaxed));
        let mut drawn_vbs = [0usize; 16];
        let mut drawn_vb_count = 0usize;
        for s in 0..16usize {
            if !stream_vb_ptrs[s].is_null() {
                let _ = pin_active_game_vb(
                    stream_vb_ptrs[s],
                    streams[s].vb_size as usize,
                    pin_frame,
                    false,
                );
                drawn_vbs[drawn_vb_count] = stream_vb_ptrs[s] as usize;
                drawn_vb_count += 1;
            }
        }
        mark_buffers_ever_drawn(0, &drawn_vbs[..drawn_vb_count]);
        let check = check_remix_v2_vertex_range(
            &elements,
            texcoord_index,
            &streams,
            start_vertex as i64,
            vertex_count,
        );
        let VertexRangeCheck::Fail {
            failing_streams_mask,
            color0_only,
            secondary_only,
            ..
        } = check
        else {
            STAT_FAST_PASS.fetch_add(1, Ordering::Relaxed);
            return (Self::noop(), prim_count);
        };

        with_state_mut(|st| {
            let sig = (ps, vs, prim_type | 0x8000_0000, failing_streams_mask);
            if st.logged_samples.len() < MAX_LOGGED_SAMPLES && st.logged_samples.insert(sig) {
                log_msg!(
                    "[V57-VERTEX-RANGE-SAMPLE] nonIndexed ps={:016X} vs={:016X} pt={} start={} prim={} failMask={:#06X} colorOnly={} secOnly={} s0=({}/{}/{}) s1=({}/{}/{})\n",
                    ps, vs, prim_type, start_vertex, prim_count, failing_streams_mask,
                    color0_only as i32, secondary_only as i32,
                    streams[0].vb_size, streams[0].offset, streams[0].stride,
                    streams[1].vb_size, streams[1].offset, streams[1].stride
                );
            }
        });

        let mut guard = Self::noop();
        guard.dev = dev;

        if color0_only {
            if let Some(stripped) = get_or_create_stripped_color0_decl(dev, decl_ptr) {
                if succeeded(dev_set_vertex_declaration(dev, stripped)) {
                    com_add_ref(decl_ptr);
                    guard.saved_decl = decl_ptr;
                    STAT_FIXED_COLOR_DECL.fetch_add(1, Ordering::Relaxed);
                    return (guard, prim_count);
                }
            }
        }

        if secondary_only {
            let mut patched_streams = streams;
            let mut ok_all = true;
            for s in 1..16usize {
                if (failing_streams_mask & (1u16 << s)) == 0 {
                    continue;
                }
                let Some(meta) = stream_metas[s] else {
                    ok_all = false;
                    break;
                };
                let Some(req) = required_stream_bytes_for_range(
                    &elements,
                    texcoord_index,
                    s as u8,
                    streams[s],
                    start_vertex as i64,
                    vertex_count,
                    false,
                ) else {
                    ok_all = false;
                    break;
                };
                let Some(padded_vb) = get_or_create_padded_vb(dev, stream_vb_ptrs[s], meta, req)
                else {
                    ok_all = false;
                    break;
                };
                if succeeded(dev_set_stream_source(
                    dev,
                    s as UINT,
                    padded_vb,
                    streams[s].offset,
                    streams[s].stride,
                )) {
                    guard.push_saved_stream(
                        s as UINT,
                        stream_vb_ptrs[s],
                        streams[s].offset,
                        streams[s].stride,
                    );
                    patched_streams[s].vb_size = req;
                } else {
                    ok_all = false;
                    break;
                }
            }
            if ok_all
                && matches!(
                    check_remix_v2_vertex_range(
                        &elements,
                        texcoord_index,
                        &patched_streams,
                        start_vertex as i64,
                        vertex_count
                    ),
                    VertexRangeCheck::Pass
                )
            {
                STAT_FIXED_SHORT_STREAM.fetch_add(1, Ordering::Relaxed);
                return (guard, prim_count);
            }
            drop(guard);
            guard = Self::noop();
            guard.dev = dev;
        }

        let max_v = max_valid_vertex_index(&elements, texcoord_index, &streams, false);
        let safe_prims = max_v.map_or(0, |mv| {
            max_valid_non_indexed_primitives(prim_type, start_vertex, prim_count, mv)
        });
        if safe_prims == 0 {
            STAT_SKIPPED_EMPTY.fetch_add(1, Ordering::Relaxed);
        } else {
            STAT_FIXED_NON_INDEXED.fetch_add(1, Ordering::Relaxed);
        }
        (guard, safe_prims)
    }
}

impl Drop for VertexRangeGuard {
    fn drop(&mut self) {
        if self.dev.is_null() {
            return;
        }
        unsafe {
            if !self.saved_ib.is_null() {
                let _ = dev_set_indices(self.dev, self.saved_ib);
                com_release(self.saved_ib);
                self.saved_ib = std::ptr::null_mut();
            }
            for i in 0..self.saved_stream_count {
                if let Some(s) = self.saved_streams[i].take() {
                    let _ = dev_set_stream_source(self.dev, s.stream, s.vb, s.offset, s.stride);
                    com_release(s.vb);
                }
            }
            self.saved_stream_count = 0;
            if !self.saved_decl.is_null() {
                let _ = dev_set_vertex_declaration(self.dev, self.saved_decl);
                com_release(self.saved_decl);
                self.saved_decl = std::ptr::null_mut();
            }
        }
    }
}
