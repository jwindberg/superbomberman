//! Keyboard + 4-player gamepad input handling for Super Bomberman.

#![allow(dead_code)]

use winit::keyboard::KeyCode;

use crate::gamepad::MultiGamepadReader;

#[derive(Clone, Copy, Debug, Default)]
pub struct PlayerControls {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub bomb: bool,
    pub bomb_pressed: bool,
    pub action: bool,
    pub action_pressed: bool, // Remote detonate / Punch / Stop kicked bomb
}

pub struct InputState {
    // Raw keyboard state (P1 + P2)
    p1_up: bool,
    p1_down: bool,
    p1_left: bool,
    p1_right: bool,
    p1_bomb: bool,
    p1_action: bool,

    p2_up: bool,
    p2_down: bool,
    p2_left: bool,
    p2_right: bool,
    p2_bomb: bool,
    p2_action: bool,

    // Previous keyboard states for edge detection
    prev_p1_bomb: bool,
    prev_p1_action: bool,
    prev_p2_bomb: bool,
    prev_p2_action: bool,

    prev_kb_up: bool,
    prev_kb_down: bool,
    prev_kb_left: bool,
    prev_kb_right: bool,

    // One-shot menu / system events
    pub ui_up: bool,
    pub ui_down: bool,
    pub ui_left: bool,
    pub ui_right: bool,
    pub ui_confirm: bool,
    pub ui_back: bool,
    pub pause_pressed: bool,
    pub toggle_scanlines: bool,
    pub toggle_mute: bool,
    pub toggle_fullscreen: bool,

    pub gamepad: MultiGamepadReader,
    pub connected_gamepads: usize,
}

impl InputState {
    pub fn new() -> Self {
        Self {
            p1_up: false,
            p1_down: false,
            p1_left: false,
            p1_right: false,
            p1_bomb: false,
            p1_action: false,
            p2_up: false,
            p2_down: false,
            p2_left: false,
            p2_right: false,
            p2_bomb: false,
            p2_action: false,
            prev_p1_bomb: false,
            prev_p1_action: false,
            prev_p2_bomb: false,
            prev_p2_action: false,
            prev_kb_up: false,
            prev_kb_down: false,
            prev_kb_left: false,
            prev_kb_right: false,
            ui_up: false,
            ui_down: false,
            ui_left: false,
            ui_right: false,
            ui_confirm: false,
            ui_back: false,
            pause_pressed: false,
            toggle_scanlines: false,
            toggle_mute: false,
            toggle_fullscreen: false,
            gamepad: MultiGamepadReader::new(),
            connected_gamepads: 0,
        }
    }

    pub fn handle_key(&mut self, code: KeyCode, pressed: bool, repeat: bool) {
        match code {
            // Player 1: Arrows + WASD + Space/Z (bomb) + X/Shift (detonate/punch)
            KeyCode::ArrowUp | KeyCode::KeyW => self.p1_up = pressed,
            KeyCode::ArrowDown | KeyCode::KeyS => self.p1_down = pressed,
            KeyCode::ArrowLeft | KeyCode::KeyA => self.p1_left = pressed,
            KeyCode::ArrowRight | KeyCode::KeyD => self.p1_right = pressed,
            KeyCode::Space | KeyCode::KeyZ => self.p1_bomb = pressed,
            KeyCode::KeyX | KeyCode::ShiftLeft | KeyCode::ShiftRight | KeyCode::KeyC => {
                self.p1_action = pressed
            }

            // Player 2: IJKL + U/Numpad0 (bomb) + O/NumpadDecimal (detonate/punch)
            KeyCode::KeyI => self.p2_up = pressed,
            KeyCode::KeyK => self.p2_down = pressed,
            KeyCode::KeyJ => self.p2_left = pressed,
            KeyCode::KeyL => self.p2_right = pressed,
            KeyCode::KeyU | KeyCode::Numpad0 => self.p2_bomb = pressed,
            KeyCode::KeyO | KeyCode::NumpadDecimal => self.p2_action = pressed,

            _ => {}
        }

        if pressed && !repeat {
            match code {
                KeyCode::Enter | KeyCode::Space | KeyCode::KeyZ => self.ui_confirm = true,
                KeyCode::Escape | KeyCode::Backspace | KeyCode::KeyX => self.ui_back = true,
                KeyCode::KeyP => self.pause_pressed = true,
                KeyCode::F2 => self.toggle_scanlines = true,
                KeyCode::KeyM | KeyCode::F3 => self.toggle_mute = true,
                KeyCode::F11 => self.toggle_fullscreen = true,
                _ => {}
            }
            if code == KeyCode::Escape {
                self.pause_pressed = true;
            }
        }
    }

    /// Poll all 4 gamepads and compute per-frame controls for up to 4 players.
    pub fn begin_frame(&mut self) -> [PlayerControls; 4] {
        let gp = self.gamepad.poll();
        self.connected_gamepads = gp.iter().filter(|s| s.connected).count();

        // Keyboard UI directional edge triggers
        if self.p1_up && !self.prev_kb_up {
            self.ui_up = true;
        }
        if self.p1_down && !self.prev_kb_down {
            self.ui_down = true;
        }
        if self.p1_left && !self.prev_kb_left {
            self.ui_left = true;
        }
        if self.p1_right && !self.prev_kb_right {
            self.ui_right = true;
        }

        // Any connected gamepad can navigate menus (P1 primary, or any pad start/confirm)
        for pad in &gp {
            if pad.menu_up {
                self.ui_up = true;
            }
            if pad.menu_down {
                self.ui_down = true;
            }
            if pad.menu_left {
                self.ui_left = true;
            }
            if pad.menu_right {
                self.ui_right = true;
            }
            if pad.menu_confirm {
                self.ui_confirm = true;
            }
            if pad.menu_back {
                self.ui_back = true;
            }
            if pad.start_pressed {
                self.pause_pressed = true;
            }
        }

        let p1_kb_bomb_pressed = self.p1_bomb && !self.prev_p1_bomb;
        let p1_kb_action_pressed = self.p1_action && !self.prev_p1_action;
        let p2_kb_bomb_pressed = self.p2_bomb && !self.prev_p2_bomb;
        let p2_kb_action_pressed = self.p2_action && !self.prev_p2_action;

        let out = [
            PlayerControls {
                up: self.p1_up || gp[0].up,
                down: self.p1_down || gp[0].down,
                left: self.p1_left || gp[0].left,
                right: self.p1_right || gp[0].right,
                bomb: self.p1_bomb || gp[0].bomb_held,
                bomb_pressed: p1_kb_bomb_pressed || gp[0].bomb_pressed,
                action: self.p1_action || gp[0].action_held,
                action_pressed: p1_kb_action_pressed || gp[0].action_pressed,
            },
            PlayerControls {
                up: self.p2_up || gp[1].up,
                down: self.p2_down || gp[1].down,
                left: self.p2_left || gp[1].left,
                right: self.p2_right || gp[1].right,
                bomb: self.p2_bomb || gp[1].bomb_held,
                bomb_pressed: p2_kb_bomb_pressed || gp[1].bomb_pressed,
                action: self.p2_action || gp[1].action_held,
                action_pressed: p2_kb_action_pressed || gp[1].action_pressed,
            },
            PlayerControls {
                up: gp[2].up,
                down: gp[2].down,
                left: gp[2].left,
                right: gp[2].right,
                bomb: gp[2].bomb_held,
                bomb_pressed: gp[2].bomb_pressed,
                action: gp[2].action_held,
                action_pressed: gp[2].action_pressed,
            },
            PlayerControls {
                up: gp[3].up,
                down: gp[3].down,
                left: gp[3].left,
                right: gp[3].right,
                bomb: gp[3].bomb_held,
                bomb_pressed: gp[3].bomb_pressed,
                action: gp[3].action_held,
                action_pressed: gp[3].action_pressed,
            },
        ];

        self.prev_p1_bomb = self.p1_bomb;
        self.prev_p1_action = self.p1_action;
        self.prev_p2_bomb = self.p2_bomb;
        self.prev_p2_action = self.p2_action;
        self.prev_kb_up = self.p1_up;
        self.prev_kb_down = self.p1_down;
        self.prev_kb_left = self.p1_left;
        self.prev_kb_right = self.p1_right;

        out
    }

    pub fn end_frame(&mut self) {
        self.ui_up = false;
        self.ui_down = false;
        self.ui_left = false;
        self.ui_right = false;
        self.ui_confirm = false;
        self.ui_back = false;
        self.pause_pressed = false;
        self.toggle_scanlines = false;
        self.toggle_mute = false;
        self.toggle_fullscreen = false;
    }
}
