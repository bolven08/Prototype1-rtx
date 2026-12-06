/// Virtual-key code for one-shot nearest-lights diagnostic dump (`F11`).
/// Does not conflict with F6/F7/F8/F9/F10/Insert.
pub const VK_LIGHT_DUMP_F11: u32 = 0x7A;

#[inline]
pub fn plugin_hotkey(action: u32, capture_key: u32) -> u32 {
    if action == 2 {
        if capture_key <= 255 {
            capture_key
        } else {
            0
        }
    } else if action < 4 {
        0x75 + action
    } else {
        0
    }
}

#[inline]
pub fn valid_capture_label(label: &str) -> bool {
    matches!(
        label,
        "normal-fire" | "thermal-fire" | "normal-transform" | "bus"
    )
}

#[inline]
pub fn accept_plugin_hotkeys(
    foreground: u32,
    game: u32,
    fresh_bridge: bool,
    bridge_status: u32,
    bridge: u32,
) -> bool {
    foreground != 0
        && ((game != 0 && foreground == game)
            || (fresh_bridge && bridge_status == 1 && bridge != 0 && foreground == bridge))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct HotkeyEdge {
    pub previous: bool,
}

impl HotkeyEdge {
    #[inline]
    pub fn pressed(&mut self, down: bool, allowed: bool) -> bool {
        let pressed = down && !self.previous && allowed;
        self.previous = down;
        pressed
    }
}
