pub struct BufferMirror {
    pub bytes: Vec<u8>,
    pub valid: Vec<u8>,
}

impl BufferMirror {
    pub const LIMIT: usize = 64 * 1024;

    pub fn new(n: usize) -> Self {
        Self {
            bytes: vec![0u8; n],
            valid: vec![0u8; n],
        }
    }

    #[inline]
    pub fn range(&self, offset: usize, size: usize) -> bool {
        offset <= self.bytes.len() && size <= self.bytes.len() - offset
    }

    #[inline]
    pub fn invalidate(&mut self) {
        self.valid.fill(0);
    }

    pub fn write(&mut self, offset: usize, source: Option<&[u8]>, size: usize, discard: bool) {
        if discard {
            self.invalidate();
        }
        let Some(src) = source else {
            self.invalidate();
            return;
        };
        if !self.range(offset, size) || src.len() < size {
            self.invalidate();
            return;
        }
        self.bytes[offset..offset + size].copy_from_slice(&src[..size]);
        self.valid[offset..offset + size].fill(1);
    }

    pub fn read(&self, offset: usize, size: usize, target: &mut [u8]) -> bool {
        if target.len() < size { return false; }
        let Some(bytes) = self.observed_slice(offset, size) else { return false; };
        target[..size].copy_from_slice(bytes);
        true
    }

    pub fn observed_slice(&self, offset: usize, size: usize) -> Option<&[u8]> {
        if size == 0 || !self.range(offset, size) || self.valid[offset..offset + size].contains(&0) {
            return None;
        }
        Some(&self.bytes[offset..offset + size])
    }
}
