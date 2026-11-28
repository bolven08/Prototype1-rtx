#[derive(Clone, Copy, Debug)]
pub struct ParticleSampleWindow {
    pub bucket: u32,
    pub count: u32,
}

impl Default for ParticleSampleWindow {
    fn default() -> Self {
        Self {
            bucket: u32::MAX,
            count: 0,
        }
    }
}

impl ParticleSampleWindow {
    pub fn available(&self, frame: u32, pair_count: u32, frame_count: u32, total: u32) -> bool {
        pair_count < 128
            && frame_count < 12
            && total < 1024
            && (self.bucket != frame / 15 || self.count < 4)
    }

    pub fn record(&mut self, frame: u32) {
        if self.bucket != frame / 15 {
            self.bucket = frame / 15;
            self.count = 0;
        }
        self.count += 1;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn particle_byte_range(
    indexed: bool,
    prim_type: u32,
    base_vertex: i32,
    min_vertex: u32,
    vertices: u32,
    start: u32,
    primitives: u32,
    stream_offset: u32,
    stride: u32,
) -> Option<(usize, usize)> {
    if stride == 0 || primitives == 0 {
        return None;
    }
    let first: i64 = if indexed {
        (base_vertex as i64) + (min_vertex as i64)
    } else {
        start as i64
    };
    let count: u64 = if indexed {
        vertices as u64
    } else {
        match prim_type {
            1 => primitives as u64,
            2 => (primitives as u64) * 2,
            3 => (primitives as u64) + 1,
            4 => (primitives as u64) * 3,
            5 | 6 => (primitives as u64) + 2,
            _ => return None,
        }
    };
    if first < 0 || count == 0 || count > (65536 / stride) as u64 {
        return None;
    }
    let begin = (stream_offset as u64) + (first as u64) * (stride as u64);
    let length = count * (stride as u64);
    if begin > (usize::MAX as u64) - length {
        return None;
    }
    Some((begin as usize, length as usize))
}
