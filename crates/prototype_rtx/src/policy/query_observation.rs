#[derive(Clone, Copy, Debug)]
pub struct QueryObservation {
    pub active: [usize; 128],
    pub plugin: usize,
    pub overflow: u32,
    pub unmatched_ends: u32,
    pub size: usize,
}

impl Default for QueryObservation {
    fn default() -> Self {
        Self::new()
    }
}

impl QueryObservation {
    pub const fn new() -> Self {
        Self {
            active: [0; 128],
            plugin: 0,
            overflow: 0,
            unmatched_ends: 0,
            size: 0,
        }
    }

    pub fn begin(&mut self, id: usize) {
        if id == 0 {
            return;
        }
        for i in 0..self.size {
            if self.active[i] == id {
                return;
            }
        }
        if self.size < self.active.len() {
            self.active[self.size] = id;
            self.size += 1;
        } else {
            self.overflow += 1;
        }
    }

    pub fn end(&mut self, id: usize) {
        if id == 0 {
            return;
        }
        for i in 0..self.size {
            if self.active[i] == id {
                self.size -= 1;
                self.active[i] = self.active[self.size];
                return;
            }
        }
        self.unmatched_ends += 1;
    }

    pub fn count(&self, own: bool) -> u32 {
        for i in 0..self.size {
            if self.active[i] == self.plugin {
                return if own { 1 } else { (self.size - 1) as u32 };
            }
        }
        if own {
            0
        } else {
            self.size as u32
        }
    }
}
