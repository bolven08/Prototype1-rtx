use std::sync::atomic::AtomicI32;

/// Fixed-width IPC shared by the x86 ASI and the read-only x64 helper.
#[repr(C)]
pub struct SkyReaderState {
    pub magic: u32,
    pub sequence: AtomicI32,
    pub client_tick: AtomicI32,
    pub tick: u32,
    pub status: u32, // 0 waiting, 1 verified, 2 unsupported DLL, 3 ambiguous, 4 inaccessible
    pub sky_mode: i32,
    pub server_pid: u32,
    /// Live `rtx.enableRaytracing` state (`-1` = unknown/unsupported runtime, `0` = off/vanilla, `1` = on).
    pub rt_enabled: i32,
}

const _: () = assert!(std::mem::size_of::<SkyReaderState>() == 32);

#[derive(Clone, Copy, Debug)]
pub struct SkyReaderSnapshot {
    pub magic: u32,
    pub tick: u32,
    pub status: u32,
    pub sky_mode: i32,
    pub server_pid: u32,
    pub rt_enabled: i32,
}

impl Default for SkyReaderSnapshot {
    fn default() -> Self {
        Self {
            magic: 0,
            tick: 0,
            status: 0,
            sky_mode: -1,
            server_pid: 0,
            rt_enabled: -1,
        }
    }
}

pub const SKY_READER_MAGIC: u32 = 0x1953_5951;

#[inline]
pub fn is_sky_mode_fresh(status: u32, age: u32) -> bool {
    status == 1 && age <= 1500
}

#[inline]
pub fn is_original_sky(status: u32, mode: i32, age: u32) -> bool {
    is_sky_mode_fresh(status, age) && mode == 0
}

#[inline]
pub fn is_numos_sky(status: u32, mode: i32, age: u32) -> bool {
    is_sky_mode_fresh(status, age) && mode > 0
}

/// Returns `true` only when the helper snapshot is verified & fresh AND explicitly reads
/// `rtx.enableRaytracing == false` (`0`). Unknown (`-1`) or stale snapshots stay in RTX mode.
#[inline]
pub fn is_raytracing_disabled(status: u32, rt_enabled: i32, age: u32) -> bool {
    is_sky_mode_fresh(status, age) && rt_enabled == 0
}
