//! Keyboard and gamepad input handling for Pac-Man.
//!
//! Supports both continuous held directional input and crisp arcade turn-buffering
//! (most recently pressed held direction takes priority for effortless 4-way cornering).

#![allow(dead_code)]

use winit::event::ElementState;
use winit::keyboard::KeyCode;

use crate::gamepad::GamepadReader;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dir {
    Up,
    Left,
    Down,
    Right,
}

impl Dir {
    /// Unit vector `(dx, dy)` in grid/screen space.
    #[inline]
    pub const fn delta(self) -> (i32, i32) {
        match self {
            Dir::Up => (0, -1),
            Dir::Left => (-1, 0),
            Dir::Down => (0, 1),
            Dir::Right => (1, 0),
        }
    }

    #[inline]
    pub const fn opposite(self) -> Self {
        match self {
            Dir::Up => Dir::Down,
            Dir::Down => Dir::Up,
            Dir::Left => Dir::Right,
            Dir::Right => Dir::Left,
        }
    }

    /// Authentic 1980 Namco Pac-Man ghost tie-breaking priority order: Up > Left > Down > Right.
    pub const PRIORITY: [Dir; 4] = [Dir::Up, Dir::Left, Dir::Down, Dir::Right];
}

#[derive(Clone, Copy, Default)]
pub struct FrameInput {
    /// Desired direction for Pac-Man (either freshly pressed or currently held).
    pub steer: Option<Dir>,
    pub start_1p: bool,
    pub start_2p: bool,
    pub menu_up: bool,
    pub menu_down: bool,
    pub menu_left: bool,
    pub menu_right: bool,
    pub menu_confirm: bool,
    pub menu_back: bool,
    pub open_options: bool,
    pub pause: bool,
    pub toggle_mute: bool,
    pub toggle_scanlines: bool,
    pub toggle_fullscreen: bool,
    pub gamepad_connected: bool,
}

pub struct InputState {
    alt_held: bool,
    /// Stack of currently held directions (most recently pressed at the back).
    held_dirs: Vec<Dir>,
    /// Fresh directional press this frame (ensures quick taps are never missed).
    fresh_dir: Option<Dir>,
    start_1p: bool,
    start_2p: bool,
    menu_up: bool,
    menu_down: bool,
    menu_left: bool,
    menu_right: bool,
    menu_confirm: bool,
    menu_back: bool,
    open_options: bool,
    pause: bool,
    toggle_mute: bool,
    toggle_scanlines: bool,
    toggle_fullscreen: bool,
    gamepad: GamepadReader,
}

impl InputState {
    pub fn new() -> Self {
        Self {
            alt_held: false,
            held_dirs: Vec::with_capacity(4),
            fresh_dir: None,
            start_1p: false,
            start_2p: false,
            menu_up: false,
            menu_down: false,
            menu_left: false,
            menu_right: false,
            menu_confirm: false,
            menu_back: false,
            open_options: false,
            pause: false,
            toggle_mute: false,
            toggle_scanlines: false,
            toggle_fullscreen: false,
            gamepad: GamepadReader::new(),
        }
    }

    fn set_held_dir(&mut self, dir: Dir, down: bool) {
        self.held_dirs.retain(|&d| d != dir);
        if down {
            self.held_dirs.push(dir);
        }
    }

    pub fn handle_key(&mut self, code: KeyCode, state: ElementState, repeat: bool) {
        let down = state == ElementState::Pressed;
        let fresh = down && !repeat;

        match code {
            KeyCode::AltLeft | KeyCode::AltRight => self.alt_held = down,
            KeyCode::F11 => {
                if fresh {
                    self.toggle_fullscreen = true;
                }
            }
            KeyCode::Enter if self.alt_held => {
                if fresh {
                    self.toggle_fullscreen = true;
                }
            }

            // 4-way arcade joystick (Arrow keys or WASD)
            KeyCode::ArrowUp | KeyCode::KeyW => {
                self.set_held_dir(Dir::Up, down);
                if fresh {
                    self.fresh_dir = Some(Dir::Up);
                    self.menu_up = true;
                }
            }
            KeyCode::ArrowDown | KeyCode::KeyS => {
                self.set_held_dir(Dir::Down, down);
                if fresh {
                    self.fresh_dir = Some(Dir::Down);
                    self.menu_down = true;
                }
            }
            KeyCode::ArrowLeft | KeyCode::KeyA => {
                self.set_held_dir(Dir::Left, down);
                if fresh {
                    self.fresh_dir = Some(Dir::Left);
                    self.menu_left = true;
                }
            }
            KeyCode::ArrowRight | KeyCode::KeyD => {
                self.set_held_dir(Dir::Right, down);
                if fresh {
                    self.fresh_dir = Some(Dir::Right);
                    self.menu_right = true;
                }
            }

            // Start / Menu / System
            KeyCode::Digit1 => {
                if fresh {
                    self.start_1p = true;
                }
            }
            KeyCode::Digit2 => {
                if fresh {
                    self.start_2p = true;
                }
            }
            KeyCode::Enter | KeyCode::Space => {
                if fresh {
                    self.menu_confirm = true;
                }
            }
            KeyCode::Escape => {
                if fresh {
                    self.menu_back = true;
                }
            }
            KeyCode::KeyO | KeyCode::Tab => {
                if fresh {
                    self.open_options = true;
                }
            }
            KeyCode::KeyP => {
                if fresh {
                    self.pause = true;
                }
            }
            KeyCode::KeyM => {
                if fresh {
                    self.toggle_mute = true;
                }
            }
            KeyCode::KeyG | KeyCode::F2 => {
                if fresh {
                    self.toggle_scanlines = true;
                }
            }
            _ => {}
        }
    }

    pub fn poll_frame(&mut self) -> FrameInput {
        let gp = self.gamepad.poll();
        let gp_dir = if gp.held_up {
            Some(Dir::Up)
        } else if gp.held_down {
            Some(Dir::Down)
        } else if gp.held_left {
            Some(Dir::Left)
        } else if gp.held_right {
            Some(Dir::Right)
        } else {
            None
        };

        let kb_dir = self.fresh_dir.or_else(|| self.held_dirs.last().copied());

        let out = FrameInput {
            steer: kb_dir.or(gp_dir),
            start_1p: self.start_1p || gp.start_pressed,
            start_2p: self.start_2p,
            menu_up: self.menu_up || gp.menu_up,
            menu_down: self.menu_down || gp.menu_down,
            menu_left: self.menu_left || gp.menu_left,
            menu_right: self.menu_right || gp.menu_right,
            menu_confirm: self.menu_confirm || gp.menu_confirm,
            menu_back: self.menu_back || gp.menu_back,
            open_options: self.open_options || gp.select_pressed,
            pause: self.pause || gp.start_pressed,
            toggle_mute: self.toggle_mute,
            toggle_scanlines: self.toggle_scanlines,
            toggle_fullscreen: self.toggle_fullscreen,
            gamepad_connected: gp.connected,
        };

        self.fresh_dir = None;
        self.start_1p = false;
        self.start_2p = false;
        self.menu_up = false;
        self.menu_down = false;
        self.menu_left = false;
        self.menu_right = false;
        self.menu_confirm = false;
        self.menu_back = false;
        self.open_options = false;
        self.pause = false;
        self.toggle_mute = false;
        self.toggle_scanlines = false;
        self.toggle_fullscreen = false;

        out
    }
}
