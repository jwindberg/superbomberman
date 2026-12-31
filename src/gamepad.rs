//! Cross-platform zero-dependency 4-gamepad support for Super Bomberman (1P–4P).
//!
//! - On Linux: reads `/dev/input/js0..js7` directly via non-blocking `js_event` packets
//!   with full axis/button state arrays (so D-pad hat, D-pad buttons, and analog sticks
//!   never clobber each other), automatic hotplug/reconnect, and distinct device claiming
//!   for up to 4 players.

#![allow(dead_code)]

#[derive(Clone, Copy, Default)]
pub struct GamepadSnapshot {
    pub connected: bool,
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
    pub bomb_held: bool,
    pub bomb_pressed: bool,
    pub action_held: bool,
    pub action_pressed: bool,
    pub start_pressed: bool,
    pub select_pressed: bool,
    pub menu_up: bool,
    pub menu_down: bool,
    pub menu_left: bool,
    pub menu_right: bool,
    pub menu_confirm: bool,
    pub menu_back: bool,
}

#[cfg(target_os = "linux")]
mod platform {
    use super::GamepadSnapshot;
    use std::fs::{File, OpenOptions};
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;

    const O_NONBLOCK: i32 = 0o4000;
    const JS_EVENT_BUTTON: u8 = 0x01;
    const JS_EVENT_AXIS: u8 = 0x02;
    const DIR_THRESH: f32 = 0.35;
    const MENU_THRESH: f32 = 0.55;

    struct GamepadSlot {
        file: Option<File>,
        dev_idx: Option<usize>,
        rescan_cooldown: u32,
        axes: [f32; 16],
        max_axis_seen: usize,
        buttons: [bool; 24],
        prev_buttons: [bool; 24],
        max_btn_seen: usize,
        prev_dir: (i8, i8),
        repeat_timer: u32,
    }

    impl GamepadSlot {
        fn new() -> Self {
            Self {
                file: None,
                dev_idx: None,
                rescan_cooldown: 0,
                axes: [0.0; 16],
                max_axis_seen: 0,
                buttons: [false; 24],
                prev_buttons: [false; 24],
                max_btn_seen: 0,
                prev_dir: (0, 0),
                repeat_timer: 0,
            }
        }

        fn try_open(&mut self, claimed: &[Option<usize>; 4]) {
            for idx in 0..8 {
                if claimed.contains(&Some(idx)) {
                    continue;
                }
                let path = format!("/dev/input/js{}", idx);
                if let Ok(f) = OpenOptions::new()
                    .read(true)
                    .custom_flags(O_NONBLOCK)
                    .open(&path)
                {
                    self.file = Some(f);
                    self.dev_idx = Some(idx);
                    self.axes = [0.0; 16];
                    self.buttons = [false; 24];
                    self.prev_buttons = [false; 24];
                    self.max_axis_seen = 0;
                    self.max_btn_seen = 0;
                    return;
                }
            }
        }

        fn poll(&mut self, claimed: &[Option<usize>; 4]) -> GamepadSnapshot {
            if self.file.is_none() {
                if self.rescan_cooldown == 0 {
                    self.try_open(claimed);
                    self.rescan_cooldown = 90;
                } else {
                    self.rescan_cooldown -= 1;
                }
            }

            let mut disconnected = false;
            if let Some(ref mut f) = self.file {
                let mut pkt = [0u8; 8];
                loop {
                    match f.read(&mut pkt) {
                        Ok(8) => {
                            let val = i16::from_le_bytes([pkt[4], pkt[5]]);
                            let etype = pkt[6] & 0x7F;
                            let num = pkt[7] as usize;
                            if etype == JS_EVENT_BUTTON && num < self.buttons.len() {
                                self.buttons[num] = val != 0;
                                if num + 1 > self.max_btn_seen {
                                    self.max_btn_seen = num + 1;
                                }
                            } else if etype == JS_EVENT_AXIS && num < self.axes.len() {
                                self.axes[num] = (val as f32) / 32767.0;
                                if num + 1 > self.max_axis_seen {
                                    self.max_axis_seen = num + 1;
                                }
                            }
                        }
                        Ok(_) => break,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        Err(_) => {
                            disconnected = true;
                            break;
                        }
                    }
                }
            }

            if disconnected {
                self.file = None;
                self.dev_idx = None;
                self.rescan_cooldown = 90;
                return GamepadSnapshot::default();
            }

            if self.file.is_none() {
                return GamepadSnapshot::default();
            }

            // Support D-pad hat axes (6/7), alternate hat axes (4/5 on some pads),
            // left analog stick (0/1), AND digital D-pad buttons (13..16 on DualSense/Pro)
            let ax_x = if self.axes[6].abs() > DIR_THRESH {
                self.axes[6]
            } else {
                self.axes[0]
            };
            let ax_y = if self.axes[7].abs() > DIR_THRESH {
                self.axes[7]
            } else {
                self.axes[1]
            };

            let left = ax_x < -DIR_THRESH || self.buttons[15];
            let right = ax_x > DIR_THRESH || self.buttons[16];
            let up = ax_y < -DIR_THRESH || self.buttons[13];
            let down = ax_y > DIR_THRESH || self.buttons[14];

            let is_retro = self.max_axis_seen <= 2;
            let bomb_held = self.buttons[0] || self.buttons[2];
            let action_held = self.buttons[1] || self.buttons[3];
            let start_idx = if is_retro { 9 } else { 7 };
            let select_idx = if is_retro { 8 } else { 6 };

            let edge = |i: usize, b: &[bool; 24], p: &[bool; 24]| b[i] && !p[i];
            let bomb_pressed = edge(0, &self.buttons, &self.prev_buttons)
                || edge(2, &self.buttons, &self.prev_buttons);
            let action_pressed = edge(1, &self.buttons, &self.prev_buttons)
                || edge(3, &self.buttons, &self.prev_buttons);
            let start_pressed = edge(start_idx, &self.buttons, &self.prev_buttons)
                || edge(9, &self.buttons, &self.prev_buttons);
            let select_pressed = edge(select_idx, &self.buttons, &self.prev_buttons);

            let dir = (
                if ax_x < -MENU_THRESH || self.buttons[15] {
                    -1
                } else if ax_x > MENU_THRESH || self.buttons[16] {
                    1
                } else {
                    0
                },
                if ax_y < -MENU_THRESH || self.buttons[13] {
                    -1
                } else if ax_y > MENU_THRESH || self.buttons[14] {
                    1
                } else {
                    0
                },
            );
            let trigger_dir = if dir != self.prev_dir {
                self.repeat_timer = 18;
                true
            } else if dir != (0, 0) {
                if self.repeat_timer == 0 {
                    self.repeat_timer = 8;
                    true
                } else {
                    self.repeat_timer -= 1;
                    false
                }
            } else {
                false
            };
            self.prev_dir = dir;
            self.prev_buttons = self.buttons;

            GamepadSnapshot {
                connected: true,
                left,
                right,
                up,
                down,
                bomb_held,
                bomb_pressed,
                action_held,
                action_pressed,
                start_pressed,
                select_pressed,
                menu_up: trigger_dir && dir.1 < 0,
                menu_down: trigger_dir && dir.1 > 0,
                menu_left: trigger_dir && dir.0 < 0,
                menu_right: trigger_dir && dir.0 > 0,
                menu_confirm: bomb_pressed || start_pressed,
                menu_back: action_pressed,
            }
        }
    }

    pub struct MultiGamepadReader {
        slots: [GamepadSlot; 4],
    }

    impl MultiGamepadReader {
        pub fn new() -> Self {
            let mut slots = [
                GamepadSlot::new(),
                GamepadSlot::new(),
                GamepadSlot::new(),
                GamepadSlot::new(),
            ];
            for i in 0..4 {
                let claimed = [
                    slots[0].dev_idx,
                    slots[1].dev_idx,
                    slots[2].dev_idx,
                    slots[3].dev_idx,
                ];
                slots[i].try_open(&claimed);
            }
            Self { slots }
        }

        pub fn poll(&mut self) -> [GamepadSnapshot; 4] {
            let mut out = [GamepadSnapshot::default(); 4];
            for i in 0..4 {
                let claimed = [
                    self.slots[0].dev_idx,
                    self.slots[1].dev_idx,
                    self.slots[2].dev_idx,
                    self.slots[3].dev_idx,
                ];
                out[i] = self.slots[i].poll(&claimed);
            }
            out
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod platform {
    use super::GamepadSnapshot;

    pub struct MultiGamepadReader;

    impl MultiGamepadReader {
        pub fn new() -> Self {
            Self
        }

        pub fn poll(&mut self) -> [GamepadSnapshot; 4] {
            [GamepadSnapshot::default(); 4]
        }
    }
}

pub use platform::MultiGamepadReader;
