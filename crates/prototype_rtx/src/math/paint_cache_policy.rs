#[derive(Clone, Copy, Debug, Default)]
pub struct PaintResidency {
    pub occupied: bool,
    pub last_use: u32,
}

pub fn choose_paint_slot<const N: usize>(entries: &[PaintResidency; N], frame: u32) -> i32 {
    let mut oldest: i32 = -1;
    let mut age: u32 = 0;
    for (i, e) in entries.iter().enumerate() {
        if !e.occupied {
            return i as i32;
        }
        let elapsed = frame.wrapping_sub(e.last_use);
        if elapsed >= 180 && (oldest < 0 || elapsed > age) {
            oldest = i as i32;
            age = elapsed;
        }
    }
    oldest
}
