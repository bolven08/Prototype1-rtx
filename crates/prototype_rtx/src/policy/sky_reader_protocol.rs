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
}

const _: () = assert!(std::mem::size_of::<SkyReaderState>() == 28);

#[derive(Clone, Copy, Debug, Default)]
pub struct SkyReaderSnapshot {
    pub magic: u32,
    pub tick: u32,
    pub status: u32,
    pub sky_mode: i32,
    pub server_pid: u32,
}

pub const SKY_READER_MAGIC: u32 = 0x1953_5950;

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
