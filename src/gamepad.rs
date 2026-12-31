//! Cross-platform zero-dependency gamepad support for Pac-Man (Linux `/dev/input/js0..js7`).

#![allow(dead_code)]

#[derive(Clone, Copy, Default)]
pub struct GamepadSnapshot {
    pub connected: bool,
    pub held_up: bool,
    pub held_down: bool,
    pub held_left: bool,
    pub held_right: bool,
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
    const DIR_THRESH: f32 = 0.45;

    pub struct GamepadReader {
        file: Option<File>,
        rescan_cooldown: u32,
        axes: [f32; 16],
        max_axis_seen: usize,
        buttons: [bool; 24],
        prev_buttons: [bool; 24],
        max_btn_seen: usize,
        prev_dir: (i8, i8),
        repeat_timer: u32,
    }

    impl GamepadReader {
        pub fn new() -> Self {
            let mut r = Self {
                file: None,
                rescan_cooldown: 0,
                axes: [0.0; 16],
                max_axis_seen: 0,
                buttons: [false; 24],
                prev_buttons: [false; 24],
                max_btn_seen: 0,
                prev_dir: (0, 0),
                repeat_timer: 0,
            };
            r.try_connect();
            r
        }

        fn try_connect(&mut self) {
            for i in 0..8 {
                let path = format!("/dev/input/js{i}");
                if let Ok(f) = OpenOptions::new().read(true).custom_flags(O_NONBLOCK).open(&path) {
                    self.file = Some(f);
                    self.axes = [0.0; 16];
                    self.max_axis_seen = 0;
                    self.buttons = [false; 24];
                    self.prev_buttons = [false; 24];
                    self.max_btn_seen = 0;
                    self.prev_dir = (0, 0);
                    self.repeat_timer = 0;
                    return;
                }
            }
        }

        pub fn poll(&mut self) -> GamepadSnapshot {
            if self.file.is_none() {
                if self.rescan_cooldown == 0 {
                    self.try_connect();
                    self.rescan_cooldown = 60;
                } else {
                    self.rescan_cooldown -= 1;
                }
            }
            let Some(ref mut file) = self.file else {
                return GamepadSnapshot::default();
            };

            let mut disconnected = false;
            let mut buf = [0u8; 8];
            loop {
                match file.read(&mut buf) {
                    Ok(8) => {
                        let value = i16::from_le_bytes([buf[4], buf[5]]);
                        let ev_type = buf[6] & !0x80;
                        let number = buf[7] as usize;
                        match ev_type {
                            JS_EVENT_BUTTON if number < self.buttons.len() => {
                                self.buttons[number] = value != 0;
                                self.max_btn_seen = self.max_btn_seen.max(number);
                            }
                            JS_EVENT_AXIS if number < self.axes.len() => {
                                self.axes[number] = (value as f32) / 32767.0;
                                self.max_axis_seen = self.max_axis_seen.max(number);
                            }
                            _ => {}
                        }
                    }
                    Ok(0) => {
                        disconnected = true;
                        break;
                    }
                    Ok(_) => break,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => {
                        disconnected = true;
                        break;
                    }
                }
            }

            if disconnected {
                self.file = None;
                self.rescan_cooldown = 60;
                return GamepadSnapshot::default();
            }

            let pressed = |idx: usize| self.buttons[idx] && !self.prev_buttons[idx];
            let ax = if self.axes[6].abs() > self.axes[0].abs() { self.axes[6] } else { self.axes[0] };
            let ay = if self.axes[7].abs() > self.axes[1].abs() { self.axes[7] } else { self.axes[1] };

            let dx: i8 = if ax < -DIR_THRESH { -1 } else if ax > DIR_THRESH { 1 } else { 0 };
            let dy: i8 = if ay < -DIR_THRESH { -1 } else if ay > DIR_THRESH { 1 } else { 0 };

            let is_retro = self.max_axis_seen <= 1 && self.max_btn_seen >= 8;
            let (select_idx, start_idx) = if is_retro { (8, 9) } else { (6, 7) };
            let start_pressed = pressed(start_idx);
            let select_pressed = pressed(select_idx);

            let (mut menu_up, mut menu_down, mut menu_left, mut menu_right) = (false, false, false, false);
            if (dx, dy) != self.prev_dir {
                menu_left = dx < 0;
                menu_right = dx > 0;
                menu_up = dy < 0;
                menu_down = dy > 0;
                self.repeat_timer = 18;
            } else if dx != 0 || dy != 0 {
                if self.repeat_timer == 0 {
                    menu_left = dx < 0;
                    menu_right = dx > 0;
                    menu_up = dy < 0;
                    menu_down = dy > 0;
                    self.repeat_timer = 7;
                } else {
                    self.repeat_timer -= 1;
                }
            }
            self.prev_dir = (dx, dy);

            let menu_confirm = pressed(0) || pressed(2) || start_pressed;
            let menu_back = pressed(1) || select_pressed;
            self.prev_buttons = self.buttons;

            GamepadSnapshot {
                connected: true,
                held_up: dy < 0,
                held_down: dy > 0,
                held_left: dx < 0,
                held_right: dx > 0,
                start_pressed,
                select_pressed,
                menu_up,
                menu_down,
                menu_left,
                menu_right,
                menu_confirm,
                menu_back,
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod platform {
    use super::GamepadSnapshot;
    pub struct GamepadReader;
    impl GamepadReader {
        pub fn new() -> Self { Self }
        pub fn poll(&mut self) -> GamepadSnapshot { GamepadSnapshot::default() }
    }
}

pub use platform::GamepadReader;
