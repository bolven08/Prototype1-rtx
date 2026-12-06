//! Bounded deferred-release (keep-alive) tracker for active game D3D9 vertex & index buffers.
//!
//! Why this exists on Remix Plus 2.0.0 (`32-bit bridge -> 64-bit DXVK-Remix + DLFG`):
//! When Prototype streams out a Manhattan city sector, the engine calls `IUnknown::Release()`
//! on `IDirect3DVertexBuffer9` / `IDirect3DIndexBuffer9` immediately after the final draw call
//! of that frame. Meanwhile, the 32-bit bridge, 64-bit DXVK-Remix `buildBLAS` / `merged BLAS`
//! (`rtx.numFramesToKeepMergedBlas = 8`, `rtx.numFramesToKeepBLAS = 8`), and DLFG keep multiple
//! frames in flight asynchronously on the GPU. If a 64 KiB VRAM chunk is freed while
//! `ray_tracing_01` (`AS Build or Refit`) is still reading it, the GPU faults with
//! `Error_DMA_PageFault` on a 64 KiB-aligned VA (`0x...0000`).
//!
//! Holding a single `AddRef()` per drawn game VB/IB for at least `GAME_BUFFER_KEEPALIVE_FRAMES`
//! (48 frames) — and strictly >= `STATIC_FFP_BUFFER_KEEPALIVE_FRAMES` (48 frames) after
//! `last_static_ffp_frame` with ZERO forced eviction of any entry younger than 48 frames —
//! guarantees the bridge cannot transmit `Destroy` until every merged BLAS / BLAS / DLFG frame
//! has retired on the GPU, while flushing 100% of references before `IDirect3DDevice9::Reset()`.

use std::collections::HashMap;

/// Hold recently-drawn game VB/IB alive for 48 frames after last use, safely outliving
/// `rtx.numFramesToKeepMergedBlas = 8` + `rtx.numFramesToKeepBLAS = 8` + DLFG x2/x3 swapchain
/// queue depth + 32-bit->64-bit bridge batching latency.
pub const GAME_BUFFER_KEEPALIVE_FRAMES: u32 = 48;

/// Mandatory minimum deferred-release window (48 frames) after `last_static_ffp_frame` for ANY
/// VB or IB that has entered `StaticFfpBypass` / Remix `merged BLAS`.
pub const STATIC_FFP_BUFFER_KEEPALIVE_FRAMES: u32 = 48;

/// Minimum frame age before ANY pinned buffer may ever be budget-evicted early: strictly >= 48
/// frames so no entry younger than 48 frames is ever force-evicted regardless of budget pressure.
pub const GAME_BUFFER_MIN_EVICT_AGE_FRAMES: u32 = 48;

/// Hard cap on total byte sizes of concurrently pinned game buffers (384 MiB).
pub const MAX_PINNED_GAME_BUFFER_BYTES: usize = 384 * 1024 * 1024;

/// Hard cap on concurrently pinned game buffer handles (24,576 handles).
pub const MAX_PINNED_GAME_BUFFERS: usize = 24_576;

/// Single-buffer cap (32 MiB) above which we do not pin to avoid skewing the budget.
pub const MAX_SINGLE_PINNED_BUFFER_BYTES: usize = 32 * 1024 * 1024;

/// Maximum game buffer releases per frame pump to smooth streaming `destroys` bursts.
pub const MAX_PINNED_RELEASES_PER_FRAME: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinnedBufferKind {
    VertexBuffer,
    IndexBuffer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PinnedEntry {
    kind: PinnedBufferKind,
    bytes: usize,
    last_used_frame: u32,
    /// Updated on EVERY `StaticFfpBypass` draw call referencing this buffer.
    /// Once `Some(_)`, the buffer can NEVER be evicted or expired earlier than
    /// `STATIC_FFP_BUFFER_KEEPALIVE_FRAMES` (48 frames) after `last_static_ffp_frame`.
    last_static_ffp_frame: Option<u32>,
}

impl PinnedEntry {
    #[inline]
    fn min_eligible_age(&self, current_frame: u32, min_general_age: u32) -> Option<u32> {
        let used_age = current_frame.wrapping_sub(self.last_used_frame);
        if used_age < min_general_age || (used_age as i32) <= 0 {
            return None;
        }
        if let Some(sffp_frame) = self.last_static_ffp_frame {
            let sffp_age = current_frame.wrapping_sub(sffp_frame);
            let sffp_floor = min_general_age.max(STATIC_FFP_BUFFER_KEEPALIVE_FRAMES);
            if sffp_age < sffp_floor || (sffp_age as i32) <= 0 {
                return None;
            }
            Some(used_age.min(sffp_age))
        } else {
            Some(used_age)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PinTouchOutcome {
    /// Already pinned: updated `last_used_frame` (and `last_static_ffp_frame` when applicable)
    /// with zero `AddRef` / `Release`.
    AlreadyPinned,
    /// Newly pinned: caller MUST call `AddRef` on `key` and `Release` on every evicted pointer.
    NewlyPinned { evicted: Vec<usize> },
    /// Skipped (null, oversized, or budget full with only `< 48`-frame active buffers).
    Skipped,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PinnedBufferStats {
    pub count: u32,
    pub bytes: u64,
    pub vb_count: u32,
    pub vb_bytes: u64,
    pub ib_count: u32,
    pub ib_bytes: u64,
    pub static_ffp_vb_count: u32,
    pub static_ffp_ib_count: u32,
    pub total_pinned: u64,
    pub total_released: u64,
    pub vb_released: u64,
    pub ib_released: u64,
    pub total_evicted: u64,
    pub total_skipped_budget: u64,
}

pub struct PinnedBufferTracker {
    entries: HashMap<usize, PinnedEntry>,
    total_bytes: usize,
    vb_count: u32,
    vb_bytes: usize,
    ib_count: u32,
    ib_bytes: usize,
    static_ffp_vb_count: u32,
    static_ffp_ib_count: u32,
    max_entries: usize,
    max_bytes: usize,
    max_single_bytes: usize,
    total_pinned: u64,
    total_released: u64,
    vb_released: u64,
    ib_released: u64,
    total_evicted: u64,
    total_skipped_budget: u64,
}

impl Default for PinnedBufferTracker {
    fn default() -> Self {
        Self::new(
            MAX_PINNED_GAME_BUFFERS,
            MAX_PINNED_GAME_BUFFER_BYTES,
            MAX_SINGLE_PINNED_BUFFER_BYTES,
        )
    }
}

impl PinnedBufferTracker {
    pub fn new(max_entries: usize, max_bytes: usize, max_single_bytes: usize) -> Self {
        Self {
            entries: HashMap::new(),
            total_bytes: 0,
            vb_count: 0,
            vb_bytes: 0,
            ib_count: 0,
            ib_bytes: 0,
            static_ffp_vb_count: 0,
            static_ffp_ib_count: 0,
            max_entries: max_entries.max(1),
            max_bytes: max_bytes.max(1),
            max_single_bytes: max_single_bytes.max(1),
            total_pinned: 0,
            total_released: 0,
            vb_released: 0,
            ib_released: 0,
            total_evicted: 0,
            total_skipped_budget: 0,
        }
    }

    #[inline]
    fn account_insert(&mut self, entry: PinnedEntry) {
        self.total_bytes = self.total_bytes.saturating_add(entry.bytes);
        match entry.kind {
            PinnedBufferKind::VertexBuffer => {
                self.vb_count = self.vb_count.saturating_add(1);
                self.vb_bytes = self.vb_bytes.saturating_add(entry.bytes);
                if entry.last_static_ffp_frame.is_some() {
                    self.static_ffp_vb_count = self.static_ffp_vb_count.saturating_add(1);
                }
            }
            PinnedBufferKind::IndexBuffer => {
                self.ib_count = self.ib_count.saturating_add(1);
                self.ib_bytes = self.ib_bytes.saturating_add(entry.bytes);
                if entry.last_static_ffp_frame.is_some() {
                    self.static_ffp_ib_count = self.static_ffp_ib_count.saturating_add(1);
                }
            }
        }
    }

    #[inline]
    fn account_remove(&mut self, entry: PinnedEntry) {
        self.total_bytes = self.total_bytes.saturating_sub(entry.bytes);
        self.total_released = self.total_released.saturating_add(1);
        match entry.kind {
            PinnedBufferKind::VertexBuffer => {
                self.vb_count = self.vb_count.saturating_sub(1);
                self.vb_bytes = self.vb_bytes.saturating_sub(entry.bytes);
                self.vb_released = self.vb_released.saturating_add(1);
                if entry.last_static_ffp_frame.is_some() {
                    self.static_ffp_vb_count = self.static_ffp_vb_count.saturating_sub(1);
                }
            }
            PinnedBufferKind::IndexBuffer => {
                self.ib_count = self.ib_count.saturating_sub(1);
                self.ib_bytes = self.ib_bytes.saturating_sub(entry.bytes);
                self.ib_released = self.ib_released.saturating_add(1);
                if entry.last_static_ffp_frame.is_some() {
                    self.static_ffp_ib_count = self.static_ffp_ib_count.saturating_sub(1);
                }
            }
        }
    }

    /// Backwards-compatible untyped touch (defaults to `VertexBuffer`, non-`StaticFfpBypass`).
    #[inline]
    pub fn touch(&mut self, key: usize, size_bytes: usize, current_frame: u32) -> PinTouchOutcome {
        self.touch_typed(
            key,
            PinnedBufferKind::VertexBuffer,
            size_bytes,
            current_frame,
            false,
        )
    }

    /// Marks `key` (a non-null COM VB/IB pointer cast to `usize`) as active on `current_frame`.
    /// When `is_static_ffp == true`, unconditionally refreshes `last_static_ffp_frame = Some(current_frame)`
    /// (never shortens it if an earlier frame value arrives), enforcing the 48-frame retention floor.
    pub fn touch_typed(
        &mut self,
        key: usize,
        kind: PinnedBufferKind,
        size_bytes: usize,
        current_frame: u32,
        is_static_ffp: bool,
    ) -> PinTouchOutcome {
        if key == 0 {
            return PinTouchOutcome::Skipped;
        }
        if let Some(entry) = self.entries.get_mut(&key) {
            if (current_frame.wrapping_sub(entry.last_used_frame) as i32) > 0 {
                entry.last_used_frame = current_frame;
            }
            if is_static_ffp {
                let was_sffp = entry.last_static_ffp_frame.is_some();
                match entry.last_static_ffp_frame {
                    Some(prev) if (current_frame.wrapping_sub(prev) as i32) <= 0 => {}
                    _ => entry.last_static_ffp_frame = Some(current_frame),
                }
                if !was_sffp {
                    match entry.kind {
                        PinnedBufferKind::VertexBuffer => {
                            self.static_ffp_vb_count = self.static_ffp_vb_count.saturating_add(1);
                        }
                        PinnedBufferKind::IndexBuffer => {
                            self.static_ffp_ib_count = self.static_ffp_ib_count.saturating_add(1);
                        }
                    }
                }
            }
            return PinTouchOutcome::AlreadyPinned;
        }

        let accounted = size_bytes.max(64);
        if accounted > self.max_single_bytes || accounted > self.max_bytes {
            self.total_skipped_budget = self.total_skipped_budget.saturating_add(1);
            return PinTouchOutcome::Skipped;
        }

        let mut evicted = Vec::new();
        if self.entries.len() >= self.max_entries
            || self.total_bytes.saturating_add(accounted) > self.max_bytes
        {
            // Strictly forbid forced eviction of ANY entry younger than 48 frames
            // (`GAME_BUFFER_MIN_EVICT_AGE_FRAMES` and `STATIC_FFP_BUFFER_KEEPALIVE_FRAMES`).
            let mut candidates: Vec<(usize, u32, usize)> = self
                .entries
                .iter()
                .filter_map(|(&k, e)| {
                    e.min_eligible_age(current_frame, GAME_BUFFER_MIN_EVICT_AGE_FRAMES)
                        .map(|age| (k, age, e.bytes))
                })
                .collect();
            // Evict oldest (largest age) first; deterministic tie-break on pointer address.
            candidates.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

            let mut projected_len = self.entries.len();
            let mut projected_bytes = self.total_bytes;
            let mut chosen = 0usize;
            for &(_, _, b) in &candidates {
                if projected_len < self.max_entries
                    && projected_bytes.saturating_add(accounted) <= self.max_bytes
                {
                    break;
                }
                projected_len -= 1;
                projected_bytes = projected_bytes.saturating_sub(b);
                chosen += 1;
            }
            if projected_len >= self.max_entries
                || projected_bytes.saturating_add(accounted) > self.max_bytes
            {
                self.total_skipped_budget = self.total_skipped_budget.saturating_add(1);
                return PinTouchOutcome::Skipped;
            }
            evicted.reserve(chosen);
            for &(vk, _, _) in &candidates[..chosen] {
                if let Some(removed) = self.entries.remove(&vk) {
                    self.account_remove(removed);
                    self.total_evicted = self.total_evicted.saturating_add(1);
                    evicted.push(vk);
                }
            }
        }

        let entry = PinnedEntry {
            kind,
            bytes: accounted,
            last_used_frame: current_frame,
            last_static_ffp_frame: is_static_ffp.then_some(current_frame),
        };
        self.entries.insert(key, entry);
        self.account_insert(entry);
        self.total_pinned = self.total_pinned.saturating_add(1);
        PinTouchOutcome::NewlyPinned { evicted }
    }

    /// Removes and returns up to `max_count` expired buffers (oldest first) whose age since
    /// `last_used_frame` is `>= delay_frames` AND (for any buffer that entered `StaticFfpBypass`)
    /// whose age since `last_static_ffp_frame` is `>= STATIC_FFP_BUFFER_KEEPALIVE_FRAMES` (48).
    pub fn collect_expired(
        &mut self,
        current_frame: u32,
        delay_frames: u32,
        max_count: usize,
    ) -> Vec<usize> {
        if self.entries.is_empty() || max_count == 0 {
            return Vec::new();
        }
        let min_age = delay_frames.max(1);
        let mut expired: Vec<(usize, u32)> = self
            .entries
            .iter()
            .filter_map(|(&k, e)| e.min_eligible_age(current_frame, min_age).map(|age| (k, age)))
            .collect();
        if expired.is_empty() {
            return Vec::new();
        }
        expired.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let take_n = expired.len().min(max_count);
        let mut out = Vec::with_capacity(take_n);
        for &(k, _) in &expired[..take_n] {
            if let Some(removed) = self.entries.remove(&k) {
                self.account_remove(removed);
                out.push(k);
            }
        }
        out
    }

    /// Returns the recorded `last_static_ffp_frame` for a pinned buffer, if present.
    #[inline]
    pub fn last_static_ffp_frame(&self, key: usize) -> Option<u32> {
        self.entries.get(&key).and_then(|e| e.last_static_ffp_frame)
    }

    /// Immediately drains all pinned buffers (MUST be called before `IDirect3DDevice9::Reset`
    /// and on plugin shutdown so every `D3DPOOL_DEFAULT` / `MANAGED` COM reference is released).
    pub fn drain_all(&mut self) -> Vec<usize> {
        let mut out = Vec::with_capacity(self.entries.len());
        for (k, entry) in self.entries.drain() {
            self.total_released = self.total_released.saturating_add(1);
            match entry.kind {
                PinnedBufferKind::VertexBuffer => {
                    self.vb_released = self.vb_released.saturating_add(1);
                }
                PinnedBufferKind::IndexBuffer => {
                    self.ib_released = self.ib_released.saturating_add(1);
                }
            }
            out.push(k);
        }
        self.total_bytes = 0;
        self.vb_count = 0;
        self.vb_bytes = 0;
        self.ib_count = 0;
        self.ib_bytes = 0;
        self.static_ffp_vb_count = 0;
        self.static_ffp_ib_count = 0;
        out
    }

    #[inline]
    pub fn stats(&self) -> PinnedBufferStats {
        PinnedBufferStats {
            count: self.entries.len() as u32,
            bytes: self.total_bytes as u64,
            vb_count: self.vb_count,
            vb_bytes: self.vb_bytes as u64,
            ib_count: self.ib_count,
            ib_bytes: self.ib_bytes as u64,
            static_ffp_vb_count: self.static_ffp_vb_count,
            static_ffp_ib_count: self.static_ffp_ib_count,
            total_pinned: self.total_pinned,
            total_released: self.total_released,
            vb_released: self.vb_released,
            ib_released: self.ib_released,
            total_evicted: self.total_evicted,
            total_skipped_budget: self.total_skipped_budget,
        }
    }
}
