use crate::ffi::d3d9::D3DMATRIX;
use crate::math::camera_math::{recover_camera, RecoveredCamera};
use crate::math::matrix;

#[derive(Clone, Copy, Default)]
struct Entry {
    world: D3DMATRIX,
    wvp: D3DMATRIX,
    camera: RecoveredCamera,
    occupied: bool,
    success: bool,
}

pub struct CameraRecoveryCache {
    entries: Box<[Entry; 256]>,
    pub hits: u64,
    pub misses: u64,
}

impl Default for CameraRecoveryCache {
    fn default() -> Self {
        Self::new()
    }
}

impl CameraRecoveryCache {
    pub fn new() -> Self {
        Self {
            entries: Box::new([Entry::default(); 256]),
            hits: 0,
            misses: 0,
        }
    }

    pub fn clear(&mut self) {
        for e in self.entries.iter_mut() {
            e.occupied = false;
        }
        self.hits = 0;
        self.misses = 0;
    }

    pub fn recover(
        &mut self,
        world: &D3DMATRIX,
        wvp: &D3DMATRIX,
        result: &mut RecoveredCamera,
    ) -> bool {
        let mut hash: u32 = 2166136261;
        for m in [world, wvp] {
            for r in 0..4 {
                for c in 0..4 {
                    let word = m.m[r][c].to_bits();
                    hash = (hash ^ word).wrapping_mul(16777619);
                }
            }
        }
        hash ^= hash >> 16;
        hash = hash.wrapping_mul(0x7feb_352d);
        hash ^= hash >> 15;
        let idx = (hash as usize) % self.entries.len();
        let e = &mut self.entries[idx];
        if e.occupied && matrix::bytes_eq(&e.world, world) && matrix::bytes_eq(&e.wvp, wvp) {
            self.hits += 1;
            if e.success {
                *result = e.camera;
            }
            return e.success;
        }
        self.misses += 1;
        e.world = *world;
        e.wvp = *wvp;
        e.occupied = true;
        e.success = recover_camera(world, wvp, &mut e.camera);
        if e.success {
            *result = e.camera;
        }
        e.success
    }
}
