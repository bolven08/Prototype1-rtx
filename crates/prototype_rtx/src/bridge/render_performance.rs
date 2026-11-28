use crate::ffi::d3d9::{
    dev_get_render_state, D3DRS_ALPHABLENDENABLE, D3DRS_ALPHATESTENABLE, IDirect3DDevice9,
};
use crate::log_msg;
use crate::sync::SrwLock;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

#[derive(Clone, Copy, Debug, Default)]
pub struct LivePerfSnapshot {
    pub fps: f32,
    pub frame_ms: f32,
    pub max_frame_ms: f32,
    pub draws_per_frame: f32,
    pub prims_per_frame: f32,
    pub classify_ms: f32,
    pub camera_ms: f32,
    pub material_ms: f32,
    pub submit_ms: f32,
    pub extras_ms: f32,
    pub restore_ms: f32,
    pub present_ms: f32,
}

static LIVE_PERF: SrwLock<LivePerfSnapshot> = SrwLock::new(LivePerfSnapshot {
    fps: 0.0,
    frame_ms: 0.0,
    max_frame_ms: 0.0,
    draws_per_frame: 0.0,
    prims_per_frame: 0.0,
    classify_ms: 0.0,
    camera_ms: 0.0,
    material_ms: 0.0,
    submit_ms: 0.0,
    extras_ms: 0.0,
    restore_ms: 0.0,
    present_ms: 0.0,
});

pub fn live_perf_snapshot() -> LivePerfSnapshot {
    *LIVE_PERF.read()
}

static OPTIMIZE: AtomicBool = AtomicBool::new(true);
static PROFILE: AtomicBool = AtomicBool::new(true);

#[repr(usize)]
#[derive(Clone, Copy, Debug)]
pub enum FrameRegion {
    EngineWorld = 0,
    Present = 1,
}

#[repr(usize)]
#[derive(Clone, Copy, Debug)]
pub enum DrawPhase {
    Classify = 0,
    Camera = 1,
    Material = 2,
    Submit = 3,
    Extras = 4,
    Restore = 5,
}

#[derive(Clone, Copy, Default)]
struct Pair {
    ps: u64,
    vs: u64,
    ticks: u64,
    draws: u64,
}

struct Totals {
    frames: u64,
    sample_frames: u64,
    draws: u64,
    primitives: u64,
    world: u64,
    alpha: u64,
    blend: u64,
    frame_ticks: u64,
    max_ticks: u64,
    phases: [u64; 6],
    dropped_pairs: u64,
    camera_writes_avoided: u64,
    frame_time_bins: [u32; 501],
    over60: u32,
    over30: u32,
    region_ticks: [u64; 2],
    pairs: [Pair; 256],
}

impl Default for Totals {
    fn default() -> Self {
        Self {
            frames: 0,
            sample_frames: 0,
            draws: 0,
            primitives: 0,
            world: 0,
            alpha: 0,
            blend: 0,
            frame_ticks: 0,
            max_ticks: 0,
            phases: [0; 6],
            dropped_pairs: 0,
            camera_writes_avoided: 0,
            frame_time_bins: [0; 501],
            over60: 0,
            over30: 0,
            region_ticks: [0; 2],
            pairs: [Pair::default(); 256],
        }
    }
}

struct PerfTls {
    frame_enabled: bool,
    sampled: bool,
    region_depth: [u32; 2],
    previous: u64,
    interval_start: u64,
    frequency: u64,
    frame_index: u64,
    totals: Totals,
}

impl Default for PerfTls {
    fn default() -> Self {
        Self {
            frame_enabled: false,
            sampled: false,
            region_depth: [0; 2],
            previous: 0,
            interval_start: 0,
            frequency: 0,
            frame_index: 0,
            totals: Totals::default(),
        }
    }
}

thread_local! {
    static PERF: RefCell<PerfTls> = RefCell::new(PerfTls::default());
}

#[inline]
fn now_ticks() -> u64 {
    let mut t: i64 = 0;
    unsafe { QueryPerformanceCounter(&mut t) };
    t as u64
}

fn report(tls: &mut PerfTls) {
    let totals = &mut tls.totals;
    if totals.frames == 0 {
        return;
    }
    let unit = 1000.0 / (tls.frequency as f64);
    let frames = totals.frames as f64;
    let samples = totals.sample_frames.max(1) as f64;
    let avg_ms = totals.frame_ticks as f64 * unit / frames;
    *LIVE_PERF.write() = LivePerfSnapshot {
        fps: if avg_ms > 0.001 {
            (1000.0 / avg_ms) as f32
        } else {
            0.0
        },
        frame_ms: avg_ms as f32,
        max_frame_ms: (totals.max_ticks as f64 * unit) as f32,
        draws_per_frame: (totals.draws as f64 / frames) as f32,
        prims_per_frame: (totals.primitives as f64 / frames) as f32,
        classify_ms: (totals.phases[0] as f64 * unit / samples) as f32,
        camera_ms: (totals.phases[1] as f64 * unit / samples) as f32,
        material_ms: (totals.phases[2] as f64 * unit / samples) as f32,
        submit_ms: (totals.phases[3] as f64 * unit / samples) as f32,
        extras_ms: (totals.phases[4] as f64 * unit / samples) as f32,
        restore_ms: (totals.phases[5] as f64 * unit / samples) as f32,
        present_ms: (totals.region_ticks[1] as f64 * unit / frames) as f32,
    };
    let mut local_time: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut local_time) };
    log_msg!(
        "[V42-PERF] time={:02}:{:02}:{:02} optimize={} frames={} sampled={} presentIntervalMs={:.3} maxIntervalMs={:.3} drawsPerFrame={:.1} primitivesPerFrame={:.0} sampledWorld={:.0} alphaTest={:.0} alphaBlend={:.0}\n",
        local_time.wHour,
        local_time.wMinute,
        local_time.wSecond,
        render_optimizations_enabled() as i32,
        totals.frames,
        totals.sample_frames,
        totals.frame_ticks as f64 * unit / frames,
        totals.max_ticks as f64 * unit,
        totals.draws as f64 / frames,
        totals.primitives as f64 / frames,
        totals.world as f64 / samples,
        totals.alpha as f64 / samples,
        totals.blend as f64 / samples
    );
    log_msg!(
        "[V42-PERF-CPU] msPerSampleFrame classify={:.3} camera={:.3} material={:.3} submitAndWait={:.3} extras={:.3} restore={:.3} droppedPairs={}\n",
        totals.phases[0] as f64 * unit / samples,
        totals.phases[1] as f64 * unit / samples,
        totals.phases[2] as f64 * unit / samples,
        totals.phases[3] as f64 * unit / samples,
        totals.phases[4] as f64 * unit / samples,
        totals.phases[5] as f64 * unit / samples,
        totals.dropped_pairs
    );
    let percentile = |percent: u64| -> f64 {
        let mut seen = 0u64;
        for (i, &bin) in totals.frame_time_bins.iter().enumerate() {
            seen += bin as u64;
            if seen * 100 >= totals.frames * percent {
                return if i == totals.frame_time_bins.len() - 1 {
                    totals.max_ticks as f64 * unit
                } else {
                    0.5 * (i + 1) as f64
                };
            }
        }
        0.0
    };
    log_msg!(
        "[V52-PACING] engineFrames={} p95UpperMs={:.1} p99UpperMs={:.1} overflowAbove250ms={} over16.67ms={} over33.33ms={}\n",
        totals.frames,
        percentile(95),
        percentile(99),
        totals.frame_time_bins[500],
        totals.over60,
        totals.over30
    );
    log_msg!(
        "[V49-FRAME] cpuWallMsPerFrame engineWorldInclusive={:.3} presentCall={:.3}\n",
        totals.region_ticks[0] as f64 * unit / frames,
        totals.region_ticks[1] as f64 * unit / frames
    );
    log_msg!(
        "[V44-CAMERA] avoidedSetTransformPerSampleFrame={:.1}\n",
        totals.camera_writes_avoided as f64 / samples
    );
    totals.pairs.sort_by(|a, b| b.ticks.cmp(&a.ticks));
    for p in totals.pairs.iter().take(5) {
        if p.draws == 0 {
            break;
        }
        log_msg!(
            "[V42-PERF-PAIR] ps={:016X} vs={:016X} drawsPerSampleFrame={:.1} cpuMsPerSampleFrame={:.3}\n",
            p.ps,
            p.vs,
            p.draws as f64 / samples,
            p.ticks as f64 * unit / samples
        );
    }
}

#[inline]
pub fn render_optimizations_enabled() -> bool {
    OPTIMIZE.load(Ordering::Relaxed)
}

pub struct RenderFrameRegion {
    region: FrameRegion,
    start: u64,
}

impl RenderFrameRegion {
    pub fn new(region: FrameRegion) -> Self {
        let start = PERF.with(|cell| {
            let mut tls = cell.borrow_mut();
            let idx = region as usize;
            let prev = tls.region_depth[idx];
            tls.region_depth[idx] = prev + 1;
            if prev == 0 && tls.frame_enabled {
                now_ticks()
            } else {
                0
            }
        });
        Self { region, start }
    }
}

impl Drop for RenderFrameRegion {
    fn drop(&mut self) {
        PERF.with(|cell| {
            let mut tls = cell.borrow_mut();
            let idx = self.region as usize;
            tls.region_depth[idx] -= 1;
            if self.start != 0 && tls.frame_enabled {
                tls.totals.region_ticks[idx] += now_ticks() - self.start;
            }
        });
    }
}

pub fn reset_render_performance() {
    PERF.with(|cell| {
        let mut tls = cell.borrow_mut();
        tls.totals = Totals::default();
        tls.previous = 0;
        tls.interval_start = 0;
        tls.frame_enabled = false;
        tls.sampled = false;
    });
}

pub fn configure_render_performance(opt: bool, prof: bool) {
    OPTIMIZE.store(opt, Ordering::Relaxed);
    PROFILE.store(prof, Ordering::Relaxed);
    reset_render_performance();
}

pub fn render_performance_frame(capturing: bool) {
    if !PROFILE.load(Ordering::Relaxed) {
        PERF.with(|cell| {
            let mut tls = cell.borrow_mut();
            tls.frame_enabled = false;
            tls.sampled = false;
        });
        return;
    }
    PERF.with(|cell| {
        let mut tls = cell.borrow_mut();
        if tls.frequency == 0 {
            let mut f: i64 = 0;
            if unsafe { QueryPerformanceFrequency(&mut f) } == 0 || f <= 0 {
                return;
            }
            tls.frequency = f as u64;
        }
        let now = now_ticks();
        if tls.previous != 0 && tls.frame_enabled {
            let dt = now.saturating_sub(tls.previous);
            tls.totals.frames += 1;
            tls.totals.sample_frames += tls.sampled as u64;
            tls.totals.frame_ticks += dt;
            tls.totals.max_ticks = tls.totals.max_ticks.max(dt);
            let bin = if dt != 0 {
                500u64.min((dt.saturating_mul(2000) - 1) / tls.frequency) as usize
            } else {
                0
            };
            tls.totals.frame_time_bins[bin] += 1;
            if dt > tls.frequency / 60 {
                tls.totals.over60 += 1;
            }
            if dt > tls.frequency / 30 {
                tls.totals.over30 += 1;
            }
        }
        if tls.interval_start == 0 {
            tls.interval_start = now;
        }
        if now.saturating_sub(tls.interval_start) >= tls.frequency * 5 {
            report(&mut tls);
            tls.totals = Totals::default();
            tls.interval_start = now;
        }
        tls.previous = now;
        tls.frame_enabled = !capturing;
        tls.frame_index += 1;
        tls.sampled = tls.frame_enabled && (tls.frame_index % 16 == 1);
    });
}

pub struct RenderDrawSample {
    active: bool,
    start: u64,
    last: u64,
    ps: u64,
    vs: u64,
}

impl RenderDrawSample {
    pub fn new(primitives: u32) -> Self {
        let active = PERF.with(|cell| {
            let mut tls = cell.borrow_mut();
            if !tls.frame_enabled {
                return false;
            }
            tls.totals.draws += 1;
            tls.totals.primitives += primitives as u64;
            tls.sampled
        });
        let now = if active { now_ticks() } else { 0 };
        Self {
            active,
            start: now,
            last: now,
            ps: 0,
            vs: 0,
        }
    }

    pub fn mark(&mut self, phase: DrawPhase) {
        if self.active {
            let now = now_ticks();
            let delta = now.saturating_sub(self.last);
            self.last = now;
            PERF.with(|cell| {
                cell.borrow_mut().totals.phases[phase as usize] += delta;
            });
        }
    }

    pub fn camera_prepared(&mut self, avoided_writes: u32) {
        if self.active {
            PERF.with(|cell| {
                cell.borrow_mut().totals.camera_writes_avoided += avoided_writes as u64;
            });
            self.mark(DrawPhase::Camera);
        }
    }

    pub unsafe fn classified(&mut self, device: *mut IDirect3DDevice9, world: bool) {
        if self.active {
            let mut a = 0u32;
            let mut b = 0u32;
            if world {
                dev_get_render_state(device, D3DRS_ALPHATESTENABLE, &mut a);
                dev_get_render_state(device, D3DRS_ALPHABLENDENABLE, &mut b);
            }
            PERF.with(|cell| {
                let mut tls = cell.borrow_mut();
                tls.totals.world += world as u64;
                if world {
                    tls.totals.alpha += (a != 0) as u64;
                    tls.totals.blend += (b != 0) as u64;
                }
            });
            self.mark(DrawPhase::Classify);
        }
    }

    #[inline]
    pub fn tag(&mut self, ps: u64, vs: u64) {
        self.ps = ps;
        self.vs = vs;
    }
}

impl Drop for RenderDrawSample {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        self.mark(DrawPhase::Restore);
        let total = self.last.saturating_sub(self.start);
        let ps = self.ps;
        let vs = self.vs;
        PERF.with(|cell| {
            let mut tls = cell.borrow_mut();
            let len = tls.totals.pairs.len();
            let index = ((ps ^ (ps >> 32) ^ vs ^ (vs >> 32)) as usize) % len;
            for i in 0..8 {
                let p = &mut tls.totals.pairs[(index + i) % len];
                if p.draws == 0 || (p.ps == ps && p.vs == vs) {
                    p.ps = ps;
                    p.vs = vs;
                    p.ticks += total;
                    p.draws += 1;
                    return;
                }
            }
            tls.totals.dropped_pairs += 1;
        });
    }
}
