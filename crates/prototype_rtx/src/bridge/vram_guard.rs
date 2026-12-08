// V59 Unified Deferred COM Retirement Queue & Plugin D3D9 VRAM Telemetry.
//
// Why deferred retirement is mandatory under Remix Plus v2 (32-bit -> 64-bit async bridge):
// Releasing a D3D9 texture / IB / VB on the exact same frame it was submitted causes flickering
// geometry (roads, vehicle bodies, facades) because the bridge drains command buffers
// Holding evicted handles for `DEFAULT_RETIRE_DELAY_FRAMES` (24 frames) before calling
// `IUnknown::Release()` guarantees GPU/bridge completion even under DLSS Frame Generation
// and transient `buildBLAS` GPU stalls while keeping VRAM strictly bounded.

use crate::bridge::facade_glow::{
    facade_glow_vram_stats, touch_facade_glow_frames, trim_stale_facade_glow,
};
use crate::bridge::particle_atlas::{
    particle_atlas_vram_stats, touch_particle_atlas_frames, trim_stale_particle_atlases,
};
use crate::bridge::texture_bridge::solid_paint_texture_count;
use crate::bridge::vehicle_paint::{
    touch_vehicle_paint_frames, trim_stale_vehicle_paint, vehicle_paint_vram_stats,
};
use crate::bridge::vertex_range_guard::{trim_stale_vertex_range_buffers, vertex_range_vram_stats};
use crate::ffi::d3d9::{
    com_add_ref, com_release, IDirect3DIndexBuffer9, IDirect3DVertexBuffer9, IUnknown,
};
use crate::log_msg;
use crate::policy::buffer_keepalive_policy::{
    PinTouchOutcome, PinnedBufferKind, PinnedBufferStats, PinnedBufferTracker,
    GAME_BUFFER_KEEPALIVE_FRAMES, MAX_PINNED_RELEASES_PER_FRAME,
};
use crate::policy::static_ffp_policy::STATIC_FFP_COOLDOWN_FRAMES;
use crate::sync::SrwLock;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};

pub const DEFAULT_RETIRE_DELAY_FRAMES: u32 = 24;
const MAX_RELEASES_PER_PUMP: usize = 8;

#[derive(Clone, Copy, Debug)]
struct RetiredEntry {
    retire_after_frame: u32,
    ptr: usize,
}

static RETIRE_QUEUE: SrwLock<VecDeque<RetiredEntry>> = SrwLock::new(VecDeque::new());
static PINNED_GAME_BUFFERS: SrwLock<Option<PinnedBufferTracker>> = SrwLock::new(None);
static PIN_CACHE_GEN: AtomicU32 = AtomicU32::new(1);
static CURRENT_FRAME: AtomicU32 = AtomicU32::new(0);
static TOTAL_RETIRED: AtomicU32 = AtomicU32::new(0);
/// Remaining 3D transition cooldown frames (`Device::Reset`, `camera_cut`, menu->3D entry).
/// While > 0, both `StaticFfpBypass` and heavy texture bakes/uploads (`V22-PAINT`, `V28-ATLAS`,
/// `V36-FACADE`) are deferred so they never collide with DLFG swapchain rebuilds.
static TRANSITION_COOLDOWN_REMAINING: AtomicU32 = AtomicU32::new(0);
/// Frame index on which the single global heavy texture bake/upload slot was consumed.
static HEAVY_TEX_WORK_FRAME: AtomicU32 = AtomicU32::new(u32::MAX);

const TLS_PIN_SLOTS: usize = 512;

#[derive(Clone, Copy)]
struct TlsPinSlot {
    key: usize,
    static_ffp: bool,
}

impl TlsPinSlot {
    const EMPTY: Self = Self {
        key: 0,
        static_ffp: false,
    };
}

struct TlsFramePinCache {
    gen: u32,
    frame: u32,
    slots: [TlsPinSlot; TLS_PIN_SLOTS],
}

impl TlsFramePinCache {
    const fn new() -> Self {
        Self {
            gen: 0,
            frame: u32::MAX,
            slots: [TlsPinSlot::EMPTY; TLS_PIN_SLOTS],
        }
    }

    #[inline]
    fn reset_if_stale(&mut self, gen: u32, frame: u32) {
        if self.gen != gen || self.frame != frame {
            self.slots.fill(TlsPinSlot::EMPTY);
            self.gen = gen;
            self.frame = frame;
        }
    }

    #[inline]
    fn slot_index(key: usize) -> usize {
        (key.wrapping_mul(0x9E37_79B1) >> 23) & (TLS_PIN_SLOTS - 1)
    }

    /// Returns `true` ONLY when `key` was ALREADY confirmed pinned on this exact `(gen, frame)`
    /// AND satisfies `is_static_ffp` (so a non-FFP pin earlier in the same frame never skips
    /// upgrading `last_static_ffp_frame` when the buffer later enters `StaticFfpBypass`).
    #[inline]
    fn is_already_pinned_this_frame(
        &mut self,
        gen: u32,
        frame: u32,
        key: usize,
        is_static_ffp: bool,
    ) -> bool {
        self.reset_if_stale(gen, frame);
        let slot = self.slots[Self::slot_index(key)];
        slot.key == key && (!is_static_ffp || slot.static_ffp)
    }

    /// Records `key` ONLY after `PinnedBufferTracker::touch_typed` confirms it is actively pinned
    /// (`AlreadyPinned` or `NewlyPinned`, NEVER `Skipped`).
    #[inline]
    fn mark_confirmed(&mut self, gen: u32, frame: u32, key: usize, is_static_ffp: bool) {
        self.reset_if_stale(gen, frame);
        let idx = Self::slot_index(key);
        let prev_sffp = self.slots[idx].key == key && self.slots[idx].static_ffp;
        self.slots[idx] = TlsPinSlot {
            key,
            static_ffp: prev_sffp || is_static_ffp,
        };
    }
}

thread_local! {
    static TLS_PIN_CACHE: RefCell<TlsFramePinCache> = const { RefCell::new(TlsFramePinCache::new()) };
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PluginVramSnapshot {
    pub facade_count: u32,
    pub facade_bytes: u64,
    pub facade_builds_total: u64,
    pub facade_reused_total: u64,
    pub paint_count: u32,
    pub paint_bytes: u64,
    pub atlas_count: u32,
    pub atlas_bytes: u64,
    pub ib_count: u32,
    pub ib_bytes: u64,
    pub vb_count: u32,
    pub vb_bytes: u64,
    pub solid_1x1_count: u32,
    pub deferred_pending: u32,
    pub deferred_released_total: u32,
    pub pinned_game_buffers: u32,
    pub pinned_game_bytes: u64,
    pub pinned_game_released_total: u64,
    pub pinned_vb_count: u32,
    pub pinned_vb_bytes: u64,
    pub pinned_vb_released_total: u64,
    pub pinned_ib_count: u32,
    pub pinned_ib_bytes: u64,
    pub pinned_ib_released_total: u64,
    pub pinned_static_ffp_vb_count: u32,
    pub pinned_static_ffp_ib_count: u32,
}

impl PluginVramSnapshot {
    #[inline]
    pub fn total_bytes(&self) -> u64 {
        self.facade_bytes
            .saturating_add(self.paint_bytes)
            .saturating_add(self.atlas_bytes)
            .saturating_add(self.ib_bytes)
            .saturating_add(self.vb_bytes)
            .saturating_add((self.solid_1x1_count as u64) * 64)
    }

    #[inline]
    pub fn total_mib(&self) -> f64 {
        self.total_bytes() as f64 / (1024.0 * 1024.0)
    }
}

/// Pure signed-wrapping staleness check: returns `true` only when `current_frame` is strictly
/// ahead of `last_used_frame` (prevents wrap-around or clock-inversion false evictions) by at
/// least `max_idle_frames`.
#[inline]
pub const fn is_frame_age_stale(
    current_frame: u32,
    last_used_frame: u32,
    max_idle_frames: u32,
) -> bool {
    let age = current_frame.wrapping_sub(last_used_frame);
    (age as i32) > 0 && age >= max_idle_frames
}

/// Pure monotonic frame base selector for deferred COM retirement so a lagging subsystem frame
/// counter can never shorten `delay_frames` below the live global frame counter.
#[inline]
pub const fn effective_retire_base_frame(caller_frame: u32, global_frame: u32) -> u32 {
    if (global_frame.wrapping_sub(caller_frame) as i32) > 0 {
        global_frame
    } else {
        caller_frame
    }
}

/// Schedules a COM pointer for release once `current_frame` advances by `delay_frames`.
/// Ownership of one COM reference transfers into this queue.
pub unsafe fn defer_com_release<T>(ptr: *mut T, current_frame: u32, delay_frames: u32) {
    if ptr.is_null() {
        return;
    }
    let global = CURRENT_FRAME.load(Ordering::Relaxed);
    let base_frame = effective_retire_base_frame(current_frame, global);
    let retire_after = base_frame.wrapping_add(delay_frames.max(1));
    RETIRE_QUEUE.write().push_back(RetiredEntry {
        retire_after_frame: retire_after,
        ptr: ptr as usize,
    });
}

/// Releases retired COM handles whose frame delay has elapsed (bounded per frame to avoid spikes).
pub unsafe fn pump_deferred_releases(current_frame: u32) -> u32 {
    CURRENT_FRAME.store(current_frame, Ordering::Relaxed);
    let mut ready = [0usize; MAX_RELEASES_PER_PUMP];
    let mut ready_len = 0usize;
    {
        let mut q = RETIRE_QUEUE.write();
        while ready_len < MAX_RELEASES_PER_PUMP {
            let Some(&front) = q.front() else {
                break;
            };
            // Wrapping signed delta >= 0 means `current_frame >= front.retire_after_frame`.
            if (current_frame.wrapping_sub(front.retire_after_frame) as i32) < 0 {
                break;
            }
            if let Some(item) = q.pop_front() {
                ready[ready_len] = item.ptr;
                ready_len += 1;
            }
        }
    }
    for &addr in &ready[..ready_len] {
        com_release(addr as *mut IUnknown);
    }
    if ready_len > 0 {
        TOTAL_RETIRED.fetch_add(ready_len as u32, Ordering::Relaxed);
    }
    ready_len as u32
}

/// Pins an active game VB/IB with a single `AddRef()` for at least `GAME_BUFFER_KEEPALIVE_FRAMES`
/// (48 frames) after its last draw (and strictly >= `STATIC_FFP_BUFFER_KEEPALIVE_FRAMES` = 48
/// frames after `last_static_ffp_frame`, with zero forced early eviction) so 32-bit Bridge
/// `Destroy` cannot free a 64 KiB VRAM chunk while Remix Plus 2.0.0's `merged BLAS` / `buildBLAS`
/// / DLFG pipeline is still reading it on the GPU.
///
/// Returns `true` if the buffer is actively pinned (`AlreadyPinned` or `NewlyPinned`), or `false`
/// if pinning was skipped (null or budget saturated with `< 48`-frame active entries).
#[inline]
unsafe fn pin_active_game_buffer_typed<T>(
    ptr: *mut T,
    kind: PinnedBufferKind,
    size_bytes: usize,
    current_frame: u32,
    is_static_ffp: bool,
) -> bool {
    if ptr.is_null() {
        return false;
    }
    let key = ptr as usize;
    let gen = PIN_CACHE_GEN.load(Ordering::Relaxed);
    if TLS_PIN_CACHE.with(|c| {
        c.borrow_mut()
            .is_already_pinned_this_frame(gen, current_frame, key, is_static_ffp)
    }) {
        return true;
    }
    let outcome = {
        let mut guard = PINNED_GAME_BUFFERS.write();
        let tracker = guard.get_or_insert_with(PinnedBufferTracker::default);
        tracker.touch_typed(key, kind, size_bytes, current_frame, is_static_ffp)
    };
    match outcome {
        PinTouchOutcome::AlreadyPinned => {
            TLS_PIN_CACHE.with(|c| {
                c.borrow_mut()
                    .mark_confirmed(gen, current_frame, key, is_static_ffp);
            });
            true
        }
        PinTouchOutcome::NewlyPinned { evicted } => {
            com_add_ref(ptr);
            TLS_PIN_CACHE.with(|c| {
                c.borrow_mut()
                    .mark_confirmed(gen, current_frame, key, is_static_ffp);
            });
            for ev in evicted {
                com_release(ev as *mut IUnknown);
            }
            true
        }
        PinTouchOutcome::Skipped => false,
    }
}

#[inline]
pub unsafe fn pin_active_game_vb(
    ptr: *mut IDirect3DVertexBuffer9,
    size_bytes: usize,
    current_frame: u32,
    is_static_ffp: bool,
) -> bool {
    pin_active_game_buffer_typed(
        ptr,
        PinnedBufferKind::VertexBuffer,
        size_bytes,
        current_frame,
        is_static_ffp,
    )
}

#[inline]
pub unsafe fn pin_active_game_ib(
    ptr: *mut IDirect3DIndexBuffer9,
    size_bytes: usize,
    current_frame: u32,
    is_static_ffp: bool,
) -> bool {
    pin_active_game_buffer_typed(
        ptr,
        PinnedBufferKind::IndexBuffer,
        size_bytes,
        current_frame,
        is_static_ffp,
    )
}

#[inline]
pub unsafe fn pin_active_game_buffer<T>(ptr: *mut T, size_bytes: usize, current_frame: u32) -> bool {
    pin_active_game_buffer_typed(
        ptr,
        PinnedBufferKind::VertexBuffer,
        size_bytes,
        current_frame,
        false,
    )
}

pub fn pinned_game_buffer_last_static_ffp_frame(ptr: usize) -> Option<u32> {
    let guard = PINNED_GAME_BUFFERS.read();
    guard
        .as_ref()
        .and_then(|t| t.last_static_ffp_frame(ptr))
}

/// Releases pinned game VB/IB handles that have not been drawn for at least
/// `GAME_BUFFER_KEEPALIVE_FRAMES` frames (bounded per frame to avoid destroy spikes).
pub unsafe fn pump_pinned_game_buffers(current_frame: u32) -> u32 {
    let expired = {
        let mut guard = PINNED_GAME_BUFFERS.write();
        let Some(tracker) = guard.as_mut() else {
            return 0;
        };
        tracker.collect_expired(
            current_frame,
            GAME_BUFFER_KEEPALIVE_FRAMES,
            MAX_PINNED_RELEASES_PER_FRAME,
        )
    };
    let n = expired.len() as u32;
    for addr in expired {
        com_release(addr as *mut IUnknown);
    }
    n
}

/// Immediately releases ALL pinned game VB/IB references.
/// MUST be called before `IDirect3DDevice9::Reset()` and on plugin shutdown so zero
/// `D3DPOOL_DEFAULT` or `D3DPOOL_MANAGED` game buffers stay referenced across device reset.
pub unsafe fn flush_all_pinned_game_buffers() -> u32 {
    let prev = PIN_CACHE_GEN.fetch_add(1, Ordering::AcqRel);
    if prev == u32::MAX - 1 {
        PIN_CACHE_GEN.store(1, Ordering::Release);
    }
    let drained = {
        let mut guard = PINNED_GAME_BUFFERS.write();
        guard
            .as_mut()
            .map(PinnedBufferTracker::drain_all)
            .unwrap_or_default()
    };
    let n = drained.len() as u32;
    for addr in drained {
        com_release(addr as *mut IUnknown);
    }
    n
}

pub fn pinned_game_buffer_stats() -> PinnedBufferStats {
    let guard = PINNED_GAME_BUFFERS.read();
    guard
        .as_ref()
        .map(PinnedBufferTracker::stats)
        .unwrap_or_default()
}

/// Immediately releases ALL pending deferred COM handles AND all pinned game VB/IBs
/// (must be called before `IDirect3DDevice9::Reset` and on plugin shutdown so zero
/// D3D9 objects remain alive across device reset).
pub unsafe fn flush_all_deferred_releases() -> u32 {
    let flushed_pins = flush_all_pinned_game_buffers();
    let drained: Vec<usize> = {
        let mut q = RETIRE_QUEUE.write();
        q.drain(..).map(|e| e.ptr).collect()
    };
    let n = drained.len() as u32;
    for addr in drained {
        com_release(addr as *mut IUnknown);
    }
    if n > 0 {
        TOTAL_RETIRED.fetch_add(n, Ordering::Relaxed);
    }
    n.saturating_add(flushed_pins)
}

pub fn pending_deferred_releases() -> u32 {
    RETIRE_QUEUE.read().len() as u32
}

pub fn current_vram_frame() -> u32 {
    CURRENT_FRAME.load(Ordering::Relaxed)
}

#[inline]
pub fn set_current_vram_frame(frame: u32) {
    CURRENT_FRAME.store(frame, Ordering::Relaxed);
}

/// Refreshes timestamps on all warm plugin texture caches when returning from vanilla D3D9
/// passthrough (`rtx.enableRaytracing = False -> True`) so previously baked facades, vehicle
/// paints, and particle atlases remain valid without triggering re-bake stalls or 300-frame wipes.
pub fn touch_plugin_caches_for_resume(current_frame: u32) {
    CURRENT_FRAME.store(current_frame, Ordering::Relaxed);
    touch_facade_glow_frames(current_frame);
    touch_vehicle_paint_frames(current_frame);
    touch_particle_atlas_frames(current_frame);
    reset_heavy_texture_budget();
}

/// Frame pump used while clean vanilla D3D9 passthrough is active (`rtx.enableRaytracing = False`).
/// Drains pending deferred COM releases and prior RT pinned game buffers without trimming warm
/// plugin texture caches (otherwise high vanilla FPS trips the 1800-frame idle threshold in ~7 s).
pub unsafe fn vram_guard_vanilla_frame(current_frame: u32) {
    pump_deferred_releases(current_frame);
    pump_pinned_game_buffers(current_frame);
}

/// Arms the transition cooldown window (never shortens an existing longer cooldown).
/// Called on `Device::Reset`, `camera_cut`, and menu/loading -> 3D world entry.
#[inline]
pub fn trigger_transition_cooldown(frames: u32) {
    let mut cur = TRANSITION_COOLDOWN_REMAINING.load(Ordering::Relaxed);
    while cur < frames {
        match TRANSITION_COOLDOWN_REMAINING.compare_exchange_weak(
            cur,
            frames,
            Ordering::AcqRel,
            Ordering::Relaxed,
        ) {
            Ok(_) => break,
            Err(actual) => cur = actual,
        }
    }
}

/// Advances the transition cooldown once per frame in `on_frame_begin`:
/// - While outside the 3D world (`!in_world`, e.g. menu/loading), keeps the cooldown armed at
///   `STATIC_FFP_COOLDOWN_FRAMES` so the first 5 3D frames after entering gameplay are protected.
/// - Once inside the 3D world (`in_world`), counts down by 1 per rendered 3D frame.
#[inline]
pub fn tick_transition_cooldown(in_world: bool) {
    if !in_world {
        trigger_transition_cooldown(STATIC_FFP_COOLDOWN_FRAMES);
        return;
    }
    let mut cur = TRANSITION_COOLDOWN_REMAINING.load(Ordering::Relaxed);
    while cur > 0 {
        match TRANSITION_COOLDOWN_REMAINING.compare_exchange_weak(
            cur,
            cur - 1,
            Ordering::AcqRel,
            Ordering::Relaxed,
        ) {
            Ok(_) => break,
            Err(actual) => cur = actual,
        }
    }
}

#[inline]
pub fn is_transition_cooldown_active() -> bool {
    TRANSITION_COOLDOWN_REMAINING.load(Ordering::Relaxed) > 0
}

#[inline]
pub fn transition_cooldown_remaining() -> u32 {
    TRANSITION_COOLDOWN_REMAINING.load(Ordering::Relaxed)
}

/// Global cross-subsystem throttle for heavy CPU->D3D9 texture operations (`[V22-PAINT]` 512x512
/// mipmap bake, `[V28-ATLAS]` 4096x4096 allocation & chunk upload, `[V36-FACADE]` 512x512 mask
/// bake):
/// - Disallows heavy texture creation/upload during any `Device::Reset` / `camera_cut` / 3D-entry
///   cooldown window (so ROP & bridge are never saturated during DLFG swapchain rebuilds).
/// - Permits at most ONE heavy texture operation per frame across ALL subsystems combined.
#[inline]
pub fn try_acquire_heavy_texture_budget(frame: u32) -> bool {
    if is_transition_cooldown_active() {
        return false;
    }
    let mut cur = HEAVY_TEX_WORK_FRAME.load(Ordering::Relaxed);
    loop {
        if cur == frame {
            return false;
        }
        match HEAVY_TEX_WORK_FRAME.compare_exchange_weak(
            cur,
            frame,
            Ordering::AcqRel,
            Ordering::Relaxed,
        ) {
            Ok(_) => return true,
            Err(actual) => cur = actual,
        }
    }
}

pub fn reset_heavy_texture_budget() {
    HEAVY_TEX_WORK_FRAME.store(u32::MAX, Ordering::Release);
}

pub fn clear_transition_cooldown_for_test() {
    TRANSITION_COOLDOWN_REMAINING.store(0, Ordering::Release);
    HEAVY_TEX_WORK_FRAME.store(u32::MAX, Ordering::Release);
}

/// Evicts stale LRU entries across all plugin D3D9 resource caches (e.g., on teleport/camera cut
/// or periodically every 300 frames) via deferred retirement so game textures can be freed.
pub unsafe fn trim_stale_plugin_caches(current_frame: u32, max_idle_frames: u32) {
    trim_stale_facade_glow(current_frame, max_idle_frames);
    trim_stale_vehicle_paint(current_frame, max_idle_frames);
    trim_stale_particle_atlases(current_frame, max_idle_frames);
    trim_stale_vertex_range_buffers(current_frame, max_idle_frames);
}

pub fn plugin_vram_snapshot() -> PluginVramSnapshot {
    let (facade_count, facade_bytes, facade_builds_total, facade_reused_total) =
        facade_glow_vram_stats();
    let (paint_count, paint_bytes) = vehicle_paint_vram_stats();
    let (atlas_count, atlas_bytes) = particle_atlas_vram_stats();
    let (ib_count, ib_bytes, vb_count, vb_bytes) = vertex_range_vram_stats();
    let pinned = pinned_game_buffer_stats();
    PluginVramSnapshot {
        facade_count,
        facade_bytes,
        facade_builds_total,
        facade_reused_total,
        paint_count,
        paint_bytes,
        atlas_count,
        atlas_bytes,
        ib_count,
        ib_bytes,
        vb_count,
        vb_bytes,
        solid_1x1_count: solid_paint_texture_count(),
        deferred_pending: pending_deferred_releases(),
        deferred_released_total: TOTAL_RETIRED.load(Ordering::Relaxed),
        pinned_game_buffers: pinned.count,
        pinned_game_bytes: pinned.bytes,
        pinned_game_released_total: pinned.total_released,
        pinned_vb_count: pinned.vb_count,
        pinned_vb_bytes: pinned.vb_bytes,
        pinned_vb_released_total: pinned.vb_released,
        pinned_ib_count: pinned.ib_count,
        pinned_ib_bytes: pinned.ib_bytes,
        pinned_ib_released_total: pinned.ib_released,
        pinned_static_ffp_vb_count: pinned.static_ffp_vb_count,
        pinned_static_ffp_ib_count: pinned.static_ffp_ib_count,
    }
}

pub unsafe fn vram_guard_frame(current_frame: u32) {
    pump_deferred_releases(current_frame);
    pump_pinned_game_buffers(current_frame);
    if current_frame != 0 && current_frame % 300 == 0 {
        // Reclaim textures/buffers untouched for > 1800 frames (~30-60s) so streamed-out
        // city blocks don't stay pinned in VRAM.
        trim_stale_plugin_caches(current_frame, 1800);
        let snap = plugin_vram_snapshot();
        log_msg!(
            "[V59-VRAM] total={:.1}MiB facade=({},{:.1}MiB,builds={},reused={}) paint=({},{:.1}MiB) atlas=({},{:.1}MiB) ib=({},{:.1}MiB) vb=({},{:.1}MiB) solid1x1={} retirePending={} pinnedGame=({},{:.1}MiB,rel={},vb={}/{:.1}MiB/rel={},ib={}/{:.1}MiB/rel={},sffpVb={},sffpIb={})\n",
            snap.total_mib(),
            snap.facade_count,
            snap.facade_bytes as f64 / (1024.0 * 1024.0),
            snap.facade_builds_total,
            snap.facade_reused_total,
            snap.paint_count,
            snap.paint_bytes as f64 / (1024.0 * 1024.0),
            snap.atlas_count,
            snap.atlas_bytes as f64 / (1024.0 * 1024.0),
            snap.ib_count,
            snap.ib_bytes as f64 / (1024.0 * 1024.0),
            snap.vb_count,
            snap.vb_bytes as f64 / (1024.0 * 1024.0),
            snap.solid_1x1_count,
            snap.deferred_pending,
            snap.pinned_game_buffers,
            snap.pinned_game_bytes as f64 / (1024.0 * 1024.0),
            snap.pinned_game_released_total,
            snap.pinned_vb_count,
            snap.pinned_vb_bytes as f64 / (1024.0 * 1024.0),
            snap.pinned_vb_released_total,
            snap.pinned_ib_count,
            snap.pinned_ib_bytes as f64 / (1024.0 * 1024.0),
            snap.pinned_ib_released_total,
            snap.pinned_static_ffp_vb_count,
            snap.pinned_static_ffp_ib_count
        );
    }
}

/// Pure, testable LRU eviction selector for fixed-capacity caches with a minimum in-flight frame age.
/// Returns `Some(slot_index)` for an empty slot first, or the least-recently-used slot whose age
/// `current_frame.wrapping_sub(last_used) >= min_age_frames`. Returns `None` if all slots are active.
pub fn select_lru_evict_slot(
    occupied: &[bool],
    last_used: &[u32],
    current_frame: u32,
    min_age_frames: u32,
) -> Option<usize> {
    debug_assert_eq!(occupied.len(), last_used.len());
    let mut best: Option<(usize, u32)> = None;
    for i in 0..occupied.len() {
        if !occupied[i] {
            return Some(i);
        }
        let age = current_frame.wrapping_sub(last_used[i]);
        if age >= min_age_frames {
            match best {
                None => best = Some((i, age)),
                Some((_, best_age)) if age > best_age => best = Some((i, age)),
                _ => {}
            }
        }
    }
    best.map(|(idx, _)| idx)
}
