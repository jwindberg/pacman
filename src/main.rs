//! Pac-Man (1980 Namco / Midway Arcade) — faithful native cross-platform Rust recreation.
//!
//! Uses the lightweight native stack (`winit` + `softbuffer` + `cpal`):
//! - Authentic `224 × 288` vertical arcade CRT renderer with rounded double-line blue maze
//! - Canonical 1980 Namco Pac-Man maze (240 dots + 4 power pellets = 244), 4-ghost AI,
//!   Cruise Elroy, bonus fruits, and all 3 authentic intermission cutscenes
//! - Real-time Namco 3-channel WSG synthesized arcade audio over `cpal`
//! - 1-Player & 2-Player alternating play, Gamepad support, persistent Options & Hall of Fame

mod audio;
mod game;
mod gamepad;
mod highscores;
mod input;
mod maze;
mod settings;
mod sprites;
mod video;

use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{Fullscreen, Window, WindowId};

use crate::audio::AudioEngine;
use crate::game::{Game, ScreenState};
use crate::input::{FrameInput, InputState};
use crate::settings::{Difficulty, UserSettings};
use crate::video::{Framebuffer, SCREEN_H, SCREEN_W};

/// Crisp 3× vertical arcade CRT window (`672 × 864`).
const DEFAULT_WIN_W: u32 = (SCREEN_W as u32) * 3;
const DEFAULT_WIN_H: u32 = (SCREEN_H as u32) * 3;

/// Authentic 60 Hz arcade cadence (16.6667 ms/frame).
const FRAME_DURATION: Duration = Duration::from_nanos(16_666_667);

struct CliOpts {
    start_level: Option<u32>,
    difficulty: Option<Difficulty>,
    num_players: Option<usize>,
    no_scanlines: bool,
    screenshot: Option<String>,
    screenshot_title: Option<String>,
    screenshot_options: Option<String>,
    screenshot_intermission: Option<String>,
}

impl CliOpts {
    fn parse() -> Self {
        let mut opts = Self {
            start_level: None,
            difficulty: None,
            num_players: None,
            no_scanlines: false,
            screenshot: None,
            screenshot_title: None,
            screenshot_options: None,
            screenshot_intermission: None,
        };
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--level" | "--stage" => {
                    if let Some(v) = args.next() {
                        if let Ok(n) = v.parse::<u32>() {
                            opts.start_level = Some(n.max(1));
                        }
                    }
                }
                "--difficulty" => {
                    if let Some(v) = args.next() {
                        opts.difficulty = Some(Difficulty::from_label(&v));
                    }
                }
                "--players" => {
                    if let Some(v) = args.next() {
                        if let Ok(n) = v.parse::<usize>() {
                            opts.num_players = Some(n.clamp(1, 2));
                        }
                    }
                }
                "--no-scanlines" => opts.no_scanlines = true,
                "--screenshot" => opts.screenshot = args.next(),
                "--screenshot-title" => opts.screenshot_title = args.next(),
                "--screenshot-options" => opts.screenshot_options = args.next(),
                "--screenshot-intermission" => opts.screenshot_intermission = args.next(),
                "--help" | "-h" => {
                    println!(
                        "Pac-Man (1980 Namco/Midway Arcade) — Rust native recreation\n\
                         Options:\n\
                         \x20 --level N                     Start at maze level N (default 1)\n\
                         \x20 --difficulty easy|normal|hard Override difficulty\n\
                         \x20 --players 1|2                 Start directly with 1 or 2 players\n\
                         \x20 --no-scanlines                Disable CRT scanlines\n\
                         \x20 --screenshot FILE.ppm         Save headless gameplay screenshot\n\
                         \x20 --screenshot-title FILE.ppm   Save headless title screenshot\n\
                         \x20 --screenshot-options FILE.ppm Save headless options screenshot\n\
                         \x20 --screenshot-intermission F   Save headless intermission screenshot"
                    );
                    std::process::exit(0);
                }
                _ => {}
            }
        }
        opts
    }
}

struct App {
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    fb: Framebuffer,
    game: Game,
    input: InputState,
    audio: AudioEngine,
    last_time: Instant,
    accumulator: Duration,
    applied_fullscreen: bool,
    sx_lut: Vec<usize>,
    sy_lut: Vec<usize>,
}

impl App {
    fn new(opts: &CliOpts) -> Self {
        let mut settings = UserSettings::load();
        if let Some(d) = opts.difficulty {
            settings.difficulty = d;
        }
        if opts.no_scanlines {
            settings.scanlines = false;
        }

        let audio = AudioEngine::new();
        audio.set_volume(settings.audio_volume);
        audio.set_muted(settings.muted);
        audio.set_music_enabled(settings.music_enabled);

        let mut fb = Framebuffer::new();
        fb.scanlines = settings.scanlines;

        let mut game = Game::new(settings);
        if opts.start_level.is_some() || opts.num_players.is_some() {
            game.start_game(
                opts.num_players.unwrap_or(1),
                opts.start_level.unwrap_or(1),
                &audio,
            );
        }

        Self {
            window: None,
            surface: None,
            fb,
            game,
            input: InputState::new(),
            audio,
            last_time: Instant::now(),
            accumulator: Duration::ZERO,
            applied_fullscreen: false,
            sx_lut: Vec::new(),
            sy_lut: Vec::new(),
        }
    }

    fn sync_fullscreen(&mut self) {
        if self.applied_fullscreen == self.game.settings.fullscreen {
            return;
        }
        self.applied_fullscreen = self.game.settings.fullscreen;
        if let Some(ref win) = self.window {
            let mode = if self.applied_fullscreen {
                Some(Fullscreen::Borderless(None))
            } else {
                None
            };
            win.set_fullscreen(mode);
        }
    }

    fn present(&mut self) {
        let (Some(win), Some(surface)) = (self.window.as_ref(), self.surface.as_mut()) else {
            return;
        };
        let size = win.inner_size();
        let (win_w, win_h) = (size.width as usize, size.height as usize);
        if win_w == 0 || win_h == 0 {
            return;
        }
        let Some(nz_w) = NonZeroU32::new(size.width) else {
            return;
        };
        let Some(nz_h) = NonZeroU32::new(size.height) else {
            return;
        };
        if surface.resize(nz_w, nz_h).is_err() {
            return;
        }
        let Ok(mut buf) = surface.buffer_mut() else {
            return;
        };

        // Preserve authentic 224:288 (7:9) vertical arcade CRT aspect ratio
        let scale = (win_w as f32 / SCREEN_W as f32).min(win_h as f32 / SCREEN_H as f32);
        let dst_w = ((SCREEN_W as f32 * scale).round() as usize).clamp(1, win_w);
        let dst_h = ((SCREEN_H as f32 * scale).round() as usize).clamp(1, win_h);
        let off_x = (win_w - dst_w) / 2;
        let off_y = (win_h - dst_h) / 2;

        if self.sx_lut.len() != dst_w {
            self.sx_lut.clear();
            for dx in 0..dst_w {
                self.sx_lut.push(((dx * SCREEN_W) / dst_w).min(SCREEN_W - 1));
            }
        }
        if self.sy_lut.len() != dst_h {
            self.sy_lut.clear();
            for dy in 0..dst_h {
                self.sy_lut.push(((dy * SCREEN_H) / dst_h).min(SCREEN_H - 1));
            }
        }

        buf.fill(0);
        let scanlines = self.fb.scanlines && dst_h >= SCREEN_H * 2;
        for dy in 0..dst_h {
            let src_row = self.sy_lut[dy] * SCREEN_W;
            let dst_row = (off_y + dy) * win_w;
            let dim_line = scanlines && (dy % 2 == 1);
            if dim_line {
                for (dx, &sx) in self.sx_lut.iter().enumerate() {
                    let c = self.fb.pixels[src_row + sx];
                    let r = (((c >> 16) & 0xFF) * 3) >> 2;
                    let g = (((c >> 8) & 0xFF) * 3) >> 2;
                    let b = ((c & 0xFF) * 3) >> 2;
                    buf[dst_row + off_x + dx] = (r << 16) | (g << 8) | b;
                }
            } else {
                for (dx, &sx) in self.sx_lut.iter().enumerate() {
                    buf[dst_row + off_x + dx] = self.fb.pixels[src_row + sx];
                }
            }
        }
        let _ = buf.present();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("PAC-MAN (1980 Namco / Midway Arcade)")
            .with_inner_size(LogicalSize::new(DEFAULT_WIN_W, DEFAULT_WIN_H));
        let win = Rc::new(event_loop.create_window(attrs).expect("create window"));
        let ctx = softbuffer::Context::new(Rc::clone(&win)).expect("softbuffer context");
        let surface = softbuffer::Surface::new(&ctx, Rc::clone(&win)).expect("softbuffer surface");
        self.window = Some(win);
        self.surface = Some(surface);
        self.sync_fullscreen();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state,
                        repeat,
                        ..
                    },
                ..
            } => {
                self.input.handle_key(code, state, repeat);
                if state == ElementState::Pressed
                    && code == winit::keyboard::KeyCode::Escape
                    && self.game.state == ScreenState::Title
                {
                    event_loop.exit();
                }
            }
            WindowEvent::RedrawRequested => {
                self.present();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let elapsed = now.saturating_duration_since(self.last_time);
        self.last_time = now;
        self.accumulator += elapsed.min(Duration::from_millis(100));

        let mut stepped = false;
        while self.accumulator >= FRAME_DURATION {
            self.accumulator -= FRAME_DURATION;
            let frame_inp = self.input.poll_frame();
            self.game.update(&frame_inp, &self.audio, &mut self.fb);
            stepped = true;
        }

        if stepped {
            self.sync_fullscreen();
            self.game.render(&mut self.fb);
            if let Some(ref win) = self.window {
                win.request_redraw();
            }
        }

        event_loop.set_control_flow(ControlFlow::WaitUntil(now + Duration::from_millis(2)));
    }
}

fn run_headless_screenshots(opts: &CliOpts) -> bool {
    let any = opts.screenshot.is_some()
        || opts.screenshot_title.is_some()
        || opts.screenshot_options.is_some()
        || opts.screenshot_intermission.is_some();
    if !any {
        return false;
    }

    let mut settings = UserSettings::default();
    if let Some(d) = opts.difficulty {
        settings.difficulty = d;
    }
    let audio = AudioEngine::new_silent();
    let mut fb = Framebuffer::new();
    let mut game = Game::new(settings);
    let empty_inp = FrameInput::default();

    if let Some(ref path) = opts.screenshot_title {
        // Advance ~8.0s so all 4 ghost names, animated chase, pellet, and start prompt are visible!
        for _ in 0..484 {
            game.update(&empty_inp, &audio, &mut fb);
        }
        game.render(&mut fb);
        fb.save_ppm(path).expect("save title screenshot");
        println!("Saved title screenshot to {path}");
    }

    if let Some(ref path) = opts.screenshot_options {
        game.state = ScreenState::Options;
        game.render(&mut fb);
        fb.save_ppm(path).expect("save options screenshot");
        println!("Saved options screenshot to {path}");
    }

    if let Some(ref path) = opts.screenshot_intermission {
        game.intermission_id = 1;
        game.intermission_timer = 4.5;
        game.state = ScreenState::Intermission;
        game.render(&mut fb);
        fb.save_ppm(path).expect("save intermission screenshot");
        println!("Saved intermission screenshot to {path}");
    }

    if let Some(ref path) = opts.screenshot {
        let lvl = opts.start_level.unwrap_or(1);
        game.start_game(opts.num_players.unwrap_or(1), lvl, &audio);
        // Advance past IntroReady and into live gameplay with bonus fruit visible
        for _ in 0..310 {
            game.update(&empty_inp, &audio, &mut fb);
        }
        game.fruit_active = Some(crate::sprites::FruitKind::for_level(lvl));
        game.render(&mut fb);
        fb.save_ppm(path).expect("save gameplay screenshot");
        println!("Saved gameplay screenshot to {path}");
    }

    true
}

fn main() {
    let opts = CliOpts::parse();
    if run_headless_screenshots(&opts) {
        return;
    }

    let event_loop = EventLoop::new().expect("event loop");
    let mut app = App::new(&opts);
    event_loop.run_app(&mut app).expect("run app");
}
