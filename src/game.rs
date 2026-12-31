//! Faithful 1980 Namco / Midway Arcade Pac-Man game engine.
//!
//! Implements the canonical arcade specification (Jamey Pittman's Pac-Man Dossier):
//! - Exact 28×31 maze (240 dots + 4 power pellets = 244 dots)
//! - Authentic 4-ghost AI (Blinky + Cruise Elroy, Pinky w/ UP bug, Inky vector doubling, Clyde 8-tile flee)
//! - Per-level speed, scatter/chase wave, frightened duration/flash, and Elroy tables
//! - Ghost house dot counters, global post-death counter, and inactivity backup timer
//! - Authentic arcade cornering, dot-eating frame pause, no-upward-turn red zones, warp tunnel slowdown
//! - Bonus fruits at 70 & 170 dots (Cherry..Key) with 7-level bottom history bar
//! - 1-Player & 2-Player alternating play, 3 authentic Intermission cutscenes, Attract mode, Hall of Fame

#![allow(dead_code)]

use crate::audio::{AudioEngine, BgLoopMode, MusicTrack, SoundEffect};
use crate::highscores::HighScores;
use crate::input::{Dir, FrameInput};
use crate::maze::{MAZE_COLS, MAZE_TOP_Y, Maze, TILE};
use crate::settings::UserSettings;
use crate::sprites::*;
use crate::video::{Framebuffer, SCREEN_H, SCREEN_W};

/// 100% base arcade movement speed in pixels/frame at 60 Hz (`75.7575 px/s`).
const BASE_SPEED_PX: f32 = 1.2626;
const DT: f32 = 1.0 / 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenState {
    Title,
    Options,
    IntroReady,
    Playing,
    Paused,
    Dying,
    LevelClear,
    Intermission,
    GameOver,
    HighScoreEntry,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GhostKind {
    Blinky = 0,
    Pinky = 1,
    Inky = 2,
    Clyde = 3,
}

impl GhostKind {
    pub const ALL: [GhostKind; 4] = [
        GhostKind::Blinky,
        GhostKind::Pinky,
        GhostKind::Inky,
        GhostKind::Clyde,
    ];

    pub fn color(self) -> u32 {
        match self {
            GhostKind::Blinky => RGB_RED,
            GhostKind::Pinky => RGB_PINK,
            GhostKind::Inky => RGB_CYAN,
            GhostKind::Clyde => RGB_ORANGE,
        }
    }

    pub fn scatter_target(self) -> (i32, i32) {
        match self {
            GhostKind::Blinky => (25, -3),
            GhostKind::Pinky => (2, -3),
            GhostKind::Inky => (27, 31),
            GhostKind::Clyde => (0, 31),
        }
    }

    /// Home pixel position `(x, y)` inside or directly outside the ghost house.
    pub fn start_pos(self) -> (f32, f32) {
        match self {
            GhostKind::Blinky => (112.0, 92.0),  // Row 11 center, outside gate
            GhostKind::Pinky => (112.0, 116.0),  // Row 14 center, inside house
            GhostKind::Inky => (96.0, 116.0),    // Row 14 left bay
            GhostKind::Clyde => (128.0, 116.0),  // Row 14 right bay
        }
    }

    pub fn start_dir(self) -> Dir {
        match self {
            GhostKind::Blinky => Dir::Left,
            GhostKind::Pinky => Dir::Down,
            GhostKind::Inky => Dir::Up,
            GhostKind::Clyde => Dir::Up,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GhostMode {
    InHouse,
    ExitingHouse,
    Active,
    Eaten,
    EnteringHouse,
}

#[derive(Clone, Debug)]
pub struct Ghost {
    pub kind: GhostKind,
    pub x: f32,
    pub y: f32,
    pub dir: Dir,
    pub mode: GhostMode,
    pub frightened: bool,
    pub pending_reverse: bool,
    pub last_decision_tile: Option<(i32, i32)>,
    pub dot_counter: u32,
    pub hidden: bool,
}

impl Ghost {
    pub fn new(kind: GhostKind) -> Self {
        let (x, y) = kind.start_pos();
        Self {
            kind,
            x,
            y,
            dir: kind.start_dir(),
            mode: if kind == GhostKind::Blinky {
                GhostMode::Active
            } else {
                GhostMode::InHouse
            },
            frightened: false,
            pending_reverse: false,
            last_decision_tile: if kind == GhostKind::Blinky {
                Some((13, 11))
            } else {
                None
            },
            dot_counter: 0,
            hidden: false,
        }
    }

    pub fn reset_positions(&mut self) {
        let (x, y) = self.kind.start_pos();
        self.x = x;
        self.y = y;
        self.dir = self.kind.start_dir();
        self.mode = if self.kind == GhostKind::Blinky {
            GhostMode::Active
        } else {
            GhostMode::InHouse
        };
        self.frightened = false;
        self.pending_reverse = false;
        self.last_decision_tile = if self.kind == GhostKind::Blinky {
            Some((13, 11))
        } else {
            None
        };
        self.hidden = false;
    }

    pub fn tile(&self) -> (i32, i32) {
        Maze::px_to_tile(self.x, self.y)
    }
}

#[derive(Clone, Debug)]
pub struct PacMan {
    pub x: f32,
    pub y: f32,
    pub dir: Dir,
    pub desired_dir: Option<Dir>,
    pub anim_accum: f32,
    pub freeze_frames: u32,
    pub hidden: bool,
}

impl PacMan {
    pub fn new() -> Self {
        Self {
            x: 112.0, // Between cols 13 and 14 on row 23
            y: 188.0, // Row 23 center = 23 * 8 + 4
            dir: Dir::Left,
            desired_dir: None,
            anim_accum: 0.0,
            freeze_frames: 0,
            hidden: false,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    pub fn tile(&self) -> (i32, i32) {
        Maze::px_to_tile(self.x, self.y)
    }

    pub fn mouth_frame(&self) -> u8 {
        match (self.anim_accum as u32) % 4 {
            0 => 0,
            1 | 3 => 1,
            _ => 2,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LevelSpec {
    pub pac_norm: f32,
    pub pac_fright: f32,
    pub ghost_norm: f32,
    pub ghost_fright: f32,
    pub ghost_tunnel: f32,
    pub elroy1_dots: u32,
    pub elroy1_speed: f32,
    pub elroy2_dots: u32,
    pub elroy2_speed: f32,
    pub fright_secs: f32,
    pub fright_flashes: u32,
}

/// Exact 1980 Namco Pac-Man level specification table (Pac-Man Dossier).
pub fn level_spec(level: u32) -> LevelSpec {
    let (pac_norm, pac_fright, ghost_norm, ghost_fright, ghost_tunnel, elroy1_speed, elroy2_speed) =
        match level {
            1 => (0.80, 0.90, 0.75, 0.50, 0.40, 0.80, 0.85),
            2..=4 => (0.90, 0.95, 0.85, 0.55, 0.45, 0.90, 0.95),
            5..=20 => (1.00, 1.00, 0.95, 0.60, 0.50, 1.00, 1.05),
            _ => (0.90, 0.90, 0.95, 0.60, 0.50, 1.00, 1.05),
        };

    let (elroy1_dots, elroy2_dots) = match level {
        1 => (20, 10),
        2 => (30, 15),
        3..=5 => (40, 20),
        6..=8 => (50, 25),
        9..=11 => (60, 30),
        12..=14 => (80, 40),
        15..=18 => (100, 50),
        _ => (120, 60),
    };

    let (fright_secs, fright_flashes) = match level {
        1 => (6.0, 5),
        2 => (5.0, 5),
        3 => (4.0, 5),
        4 => (3.0, 5),
        5 => (2.0, 5),
        6 => (5.0, 5),
        7 | 8 => (2.0, 5),
        9 => (1.0, 3),
        10 => (5.0, 5),
        11 => (2.0, 5),
        12 | 13 => (1.0, 3),
        14 => (3.0, 5),
        15 | 16 => (1.0, 3),
        17 => (0.0, 0),
        18 => (1.0, 3),
        _ => (0.0, 0),
    };

    LevelSpec {
        pac_norm,
        pac_fright,
        ghost_norm,
        ghost_fright,
        ghost_tunnel,
        elroy1_dots,
        elroy1_speed,
        elroy2_dots,
        elroy2_speed,
        fright_secs,
        fright_flashes,
    }
}

/// Authentic Scatter/Chase wave schedule `(is_chase, duration_secs)` for a given level.
fn scatter_chase_schedule(level: u32) -> [(bool, f32); 8] {
    match level {
        1 => [
            (false, 7.0), (true, 20.0), (false, 7.0), (true, 20.0),
            (false, 5.0), (true, 20.0), (false, 5.0), (true, f32::INFINITY),
        ],
        2..=4 => [
            (false, 7.0), (true, 20.0), (false, 7.0), (true, 20.0),
            (false, 5.0), (true, 1033.0), (false, 0.02), (true, f32::INFINITY),
        ],
        _ => [
            (false, 5.0), (true, 20.0), (false, 5.0), (true, 20.0),
            (false, 5.0), (true, 1037.0), (false, 0.02), (true, f32::INFINITY),
        ],
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ScorePopup {
    pub x: f32,
    pub y: f32,
    pub points: u32,
    pub rgb: u32,
    pub timer: f32,
}

#[derive(Clone)]
pub struct PlayerData {
    pub score: u32,
    pub lives: u32,
    pub level: u32,
    pub bonus_awarded: bool,
    pub maze: Maze,
    pub fruits_spawned: u8,
    pub use_global_dot_counter: bool,
    pub global_dot_counter: u32,
    pub ghost_dot_counters: [u32; 4],
    pub elroy_suspended: bool,
    pub first_ready_done: bool,
}

impl PlayerData {
    pub fn new(starting_lives: u32, start_level: u32) -> Self {
        Self {
            score: 0,
            lives: starting_lives,
            level: start_level.max(1),
            bonus_awarded: false,
            maze: Maze::new(),
            fruits_spawned: 0,
            use_global_dot_counter: false,
            global_dot_counter: 0,
            ghost_dot_counters: [0; 4],
            elroy_suspended: false,
            first_ready_done: false,
        }
    }
}

pub struct Game {
    pub state: ScreenState,
    pub return_from_options: ScreenState,
    pub settings: UserSettings,
    pub highscores: HighScores,
    pub tick: u64,

    // Players (1P or 2P alternating)
    pub num_players: usize,
    pub active_player: usize,
    pub players: [PlayerData; 2],

    // Live maze entities
    pub pac: PacMan,
    pub ghosts: [Ghost; 4],

    // Mode timers
    pub wave_index: usize,
    pub wave_timer: f32,
    pub is_chase_wave: bool,
    pub fright_timer: f32,
    pub fright_total: f32,
    pub fright_flashes: u32,
    pub ghosts_eaten_this_fright: u32,

    // Ghost house inactivity timer
    pub dot_inactivity_timer: f32,

    // Active bonus fruit
    pub fruit_active: Option<FruitKind>,
    pub fruit_timer: f32,
    pub popups: Vec<ScorePopup>,

    // Sub-state timers
    pub state_timer: f32,
    pub ghost_eat_freeze: f32,
    pub waka_toggle: bool,
    pub intermission_id: u8,
    pub intermission_timer: f32,

    // Attract screen & menus
    pub attract_timer: f32,
    pub options_cursor: usize,
    pub pause_cursor: usize,

    // High score entry
    pub hs_initials: [u8; 3],
    pub hs_pos: usize,
    pub hs_score: u32,
    pub hs_level: u32,
    pub hs_player_label: u8,

    // Deterministic LCG PRNG for authentic frightened turning
    rng_state: u32,
}

impl Game {
    pub fn new(settings: UserSettings) -> Self {
        let highscores = HighScores::load();
        let p0 = PlayerData::new(settings.starting_lives, 1);
        let p1 = PlayerData::new(settings.starting_lives, 1);
        Self {
            state: ScreenState::Title,
            return_from_options: ScreenState::Title,
            settings,
            highscores,
            tick: 0,
            num_players: 1,
            active_player: 0,
            players: [p0, p1],
            pac: PacMan::new(),
            ghosts: [
                Ghost::new(GhostKind::Blinky),
                Ghost::new(GhostKind::Pinky),
                Ghost::new(GhostKind::Inky),
                Ghost::new(GhostKind::Clyde),
            ],
            wave_index: 0,
            wave_timer: 0.0,
            is_chase_wave: false,
            fright_timer: 0.0,
            fright_total: 0.0,
            fright_flashes: 0,
            ghosts_eaten_this_fright: 0,
            dot_inactivity_timer: 0.0,
            fruit_active: None,
            fruit_timer: 0.0,
            popups: Vec::new(),
            state_timer: 0.0,
            ghost_eat_freeze: 0.0,
            waka_toggle: false,
            intermission_id: 1,
            intermission_timer: 0.0,
            attract_timer: 0.0,
            options_cursor: 0,
            pause_cursor: 0,
            hs_initials: [b'A', b'A', b'A'],
            hs_pos: 0,
            hs_score: 0,
            hs_level: 1,
            hs_player_label: 1,
            rng_state: 0x1980_5041,
        }
    }

    #[inline]
    pub fn cur_player(&self) -> &PlayerData {
        &self.players[self.active_player]
    }

    #[inline]
    pub fn cur_player_mut(&mut self) -> &mut PlayerData {
        &mut self.players[self.active_player]
    }

    pub fn display_high_score(&self) -> u32 {
        let mut hi = self.highscores.top_score();
        for i in 0..self.num_players {
            hi = hi.max(self.players[i].score);
        }
        hi
    }

    fn next_rand(&mut self) -> u32 {
        self.rng_state = self.rng_state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.rng_state >> 16
    }

    pub fn start_game(&mut self, num_players: usize, start_level: u32, audio: &AudioEngine) {
        self.num_players = num_players.clamp(1, 2);
        self.active_player = 0;
        let lives = self.settings.starting_lives;
        self.players = [
            PlayerData::new(lives, start_level),
            PlayerData::new(lives, start_level),
        ];
        self.popups.clear();
        self.begin_round(true, audio);
    }

    /// Initialize round positions, ghost timers, and enter `IntroReady`.
    pub fn begin_round(&mut self, play_intro_jingle: bool, audio: &AudioEngine) {
        self.pac.reset();
        let saved_counters = self.cur_player().ghost_dot_counters;
        for (i, g) in self.ghosts.iter_mut().enumerate() {
            g.reset_positions();
            g.dot_counter = saved_counters[i];
        }
        self.wave_index = 0;
        let sched = scatter_chase_schedule(self.cur_player().level);
        self.is_chase_wave = sched[0].0;
        self.wave_timer = sched[0].1;
        self.fright_timer = 0.0;
        self.fright_total = 0.0;
        self.fright_flashes = 0;
        self.ghosts_eaten_this_fright = 0;
        self.dot_inactivity_timer = 0.0;
        self.fruit_active = None;
        self.fruit_timer = 0.0;
        self.ghost_eat_freeze = 0.0;
        self.popups.clear();

        audio.set_bg_loop(BgLoopMode::Off);
        self.state = ScreenState::IntroReady;
        if play_intro_jingle && !self.cur_player().first_ready_done {
            self.cur_player_mut().first_ready_done = true;
            self.state_timer = 4.25;
            audio.play_music(MusicTrack::IntroJingle);
        } else {
            self.state_timer = 2.0;
            audio.stop_music();
        }
    }

    fn add_score(&mut self, pts: u32, audio: &AudioEngine) {
        let bonus_thresh = self.settings.bonus_life.threshold();
        let p = self.cur_player_mut();
        p.score = p.score.saturating_add(pts);
        if let Some(thresh) = bonus_thresh {
            if !p.bonus_awarded && p.score >= thresh {
                p.bonus_awarded = true;
                p.lives = (p.lives + 1).min(9);
                audio.play(SoundEffect::ExtraLife);
            }
        }
    }

    /// Main 60 Hz update tick.
    pub fn update(&mut self, inp: &FrameInput, audio: &AudioEngine, fb: &mut Framebuffer) {
        self.tick = self.tick.wrapping_add(1);

        // Global quick toggles
        if inp.toggle_mute {
            self.settings.muted = !self.settings.muted;
            audio.set_muted(self.settings.muted);
            self.settings.save();
        }
        if inp.toggle_scanlines {
            self.settings.scanlines = !self.settings.scanlines;
            fb.scanlines = self.settings.scanlines;
            self.settings.save();
        }
        if inp.toggle_fullscreen {
            self.settings.fullscreen = !self.settings.fullscreen;
            self.settings.save();
        }

        match self.state {
            ScreenState::Title => self.update_title(inp, audio),
            ScreenState::Options => self.update_options(inp, audio, fb),
            ScreenState::IntroReady => self.update_intro_ready(inp, audio),
            ScreenState::Playing => self.update_playing(inp, audio),
            ScreenState::Paused => self.update_paused(inp, audio),
            ScreenState::Dying => self.update_dying(audio),
            ScreenState::LevelClear => self.update_level_clear(audio),
            ScreenState::Intermission => self.update_intermission(inp, audio),
            ScreenState::GameOver => self.update_game_over(inp, audio),
            ScreenState::HighScoreEntry => self.update_highscore_entry(inp, audio),
        }
    }

    fn update_title(&mut self, inp: &FrameInput, audio: &AudioEngine) {
        audio.set_bg_loop(BgLoopMode::Off);
        self.attract_timer += DT;
        if self.attract_timer >= 24.0 {
            self.attract_timer -= 24.0;
        }

        if inp.open_options {
            audio.play(SoundEffect::MenuSelect);
            self.return_from_options = ScreenState::Title;
            self.options_cursor = 0;
            self.state = ScreenState::Options;
            return;
        }
        if inp.start_1p || inp.menu_confirm {
            audio.play(SoundEffect::Credit);
            self.start_game(1, 1, audio);
        } else if inp.start_2p {
            audio.play(SoundEffect::Credit);
            self.start_game(2, 1, audio);
        }
    }

    fn update_options(&mut self, inp: &FrameInput, audio: &AudioEngine, fb: &mut Framebuffer) {
        audio.set_bg_loop(BgLoopMode::Off);
        const NUM_ITEMS: usize = 9;
        if inp.menu_up {
            self.options_cursor = (self.options_cursor + NUM_ITEMS - 1) % NUM_ITEMS;
            audio.play(SoundEffect::MenuMove);
        }
        if inp.menu_down {
            self.options_cursor = (self.options_cursor + 1) % NUM_ITEMS;
            audio.play(SoundEffect::MenuMove);
        }
        if inp.menu_back || inp.open_options {
            self.settings.save();
            audio.play(SoundEffect::MenuSelect);
            self.state = self.return_from_options;
            return;
        }

        let dir: i32 = if inp.menu_right || inp.menu_confirm {
            1
        } else if inp.menu_left {
            -1
        } else {
            0
        };
        if dir != 0 {
            match self.options_cursor {
                0 => self.settings.difficulty = self.settings.difficulty.cycle(dir),
                1 => {
                    let v = (self.settings.starting_lives as i32 + dir).clamp(1, 5);
                    self.settings.starting_lives = v as u32;
                }
                2 => self.settings.bonus_life = self.settings.bonus_life.cycle(dir),
                3 => {
                    self.settings.scanlines = !self.settings.scanlines;
                    fb.scanlines = self.settings.scanlines;
                }
                4 => self.settings.fullscreen = !self.settings.fullscreen,
                5 => {
                    let pct = ((self.settings.audio_volume * 10.0).round() as i32 + dir).clamp(0, 10);
                    self.settings.audio_volume = pct as f32 / 10.0;
                    audio.set_volume(self.settings.audio_volume);
                }
                6 => {
                    self.settings.muted = !self.settings.muted;
                    audio.set_muted(self.settings.muted);
                }
                7 => {
                    self.settings.music_enabled = !self.settings.music_enabled;
                    audio.set_music_enabled(self.settings.music_enabled);
                }
                8 if inp.menu_confirm => {
                    self.settings.save();
                    audio.play(SoundEffect::MenuSelect);
                    self.state = self.return_from_options;
                    return;
                }
                _ => {}
            }
            self.settings.save();
            audio.play(SoundEffect::MenuMove);
        }
    }

    fn update_intro_ready(&mut self, inp: &FrameInput, audio: &AudioEngine) {
        if let Some(d) = inp.steer {
            self.pac.desired_dir = Some(d);
        }
        self.state_timer -= DT;
        if self.state_timer <= 0.0 {
            // Deduct the life currently entering the maze on first entry of a life?
            // Keep lives = remaining lives including current (bottom HUD draws lives - 1 icons,
            // matching the arcade cabinet's reserve icons!).
            self.state = ScreenState::Playing;
            self.sync_bg_audio(audio);
        }
    }

    fn update_paused(&mut self, inp: &FrameInput, audio: &AudioEngine) {
        audio.set_bg_loop(BgLoopMode::Off);
        if inp.pause || inp.menu_back {
            audio.play(SoundEffect::MenuSelect);
            self.state = ScreenState::Playing;
            self.sync_bg_audio(audio);
            return;
        }
        if inp.menu_up {
            self.pause_cursor = (self.pause_cursor + 2) % 3;
            audio.play(SoundEffect::MenuMove);
        }
        if inp.menu_down {
            self.pause_cursor = (self.pause_cursor + 1) % 3;
            audio.play(SoundEffect::MenuMove);
        }
        if inp.menu_confirm {
            audio.play(SoundEffect::MenuSelect);
            match self.pause_cursor {
                0 => {
                    self.state = ScreenState::Playing;
                    self.sync_bg_audio(audio);
                }
                1 => {
                    self.return_from_options = ScreenState::Paused;
                    self.options_cursor = 0;
                    self.state = ScreenState::Options;
                }
                _ => {
                    audio.stop_music();
                    self.state = ScreenState::Title;
                    self.attract_timer = 0.0;
                }
            }
        }
    }

    fn update_playing(&mut self, inp: &FrameInput, audio: &AudioEngine) {
        if inp.pause || inp.menu_back {
            audio.set_bg_loop(BgLoopMode::Off);
            audio.play(SoundEffect::MenuSelect);
            self.pause_cursor = 0;
            self.state = ScreenState::Paused;
            return;
        }
        if inp.open_options {
            audio.set_bg_loop(BgLoopMode::Off);
            audio.play(SoundEffect::MenuSelect);
            self.return_from_options = ScreenState::Playing;
            self.options_cursor = 0;
            self.state = ScreenState::Options;
            return;
        }

        // Capture buffered directional input even during ghost-eat freeze
        if let Some(d) = inp.steer {
            self.pac.desired_dir = Some(d);
        }

        // Update floating score popups
        self.popups.retain_mut(|p| {
            p.timer -= DT;
            p.timer > 0.0
        });

        // Brief authentic arcade freeze when chomping a frightened ghost
        if self.ghost_eat_freeze > 0.0 {
            self.ghost_eat_freeze -= DT;
            if self.ghost_eat_freeze <= 0.0 {
                self.pac.hidden = false;
                for g in &mut self.ghosts {
                    g.hidden = false;
                }
            }
            self.sync_bg_audio(audio);
            return;
        }

        let level = self.cur_player().level;
        let spec = level_spec(level);

        // 1. Update Frightened or Scatter/Chase wave timer
        if self.fright_timer > 0.0 {
            self.fright_timer -= DT;
            if self.fright_timer <= 0.0 {
                self.fright_timer = 0.0;
                for g in &mut self.ghosts {
                    g.frightened = false;
                }
            }
        } else {
            self.wave_timer -= DT;
            if self.wave_timer <= 0.0 {
                let sched = scatter_chase_schedule(level);
                if self.wave_index + 1 < sched.len() {
                    self.wave_index += 1;
                    self.is_chase_wave = sched[self.wave_index].0;
                    self.wave_timer = sched[self.wave_index].1;
                    // Authentic forced direction reversal on every Scatter <-> Chase transition!
                    for g in &mut self.ghosts {
                        if g.mode == GhostMode::Active {
                            g.pending_reverse = true;
                        }
                    }
                }
            }
        }

        // 2. Update active bonus fruit timer
        if self.fruit_active.is_some() {
            self.fruit_timer -= DT;
            if self.fruit_timer <= 0.0 {
                self.fruit_active = None;
            }
        }

        // 3. Move Pac-Man (with authentic dot-eating freeze frame + cornering)
        if self.pac.freeze_frames > 0 {
            self.pac.freeze_frames -= 1;
        } else {
            let pac_speed = if self.fright_timer > 0.0 {
                spec.pac_fright
            } else {
                spec.pac_norm
            } * BASE_SPEED_PX;
            self.step_pacman(pac_speed);
        }

        // 4. Check dot / power pellet consumption
        let (ptc, ptr) = self.pac.tile();
        if let Some(is_pellet) = self.cur_player_mut().maze.eat_at(ptc, ptr) {
            self.dot_inactivity_timer = 0.0;
            self.pac.freeze_frames = if is_pellet { 3 } else { 1 };
            self.add_score(if is_pellet { 50 } else { 10 }, audio);

            // Alternating waka-waka!
            self.waka_toggle = !self.waka_toggle;
            audio.play(if self.waka_toggle {
                SoundEffect::Waka1
            } else {
                SoundEffect::Waka2
            });

            // Advance ghost house dot counter
            self.on_dot_eaten_house_counter();

            // Check bonus fruit spawn at 70 and 170 dots eaten!
            let eaten = self.cur_player().maze.dots_eaten();
            let spawned = self.cur_player().fruits_spawned;
            if (eaten >= 70 && spawned == 0) || (eaten >= 170 && spawned == 1) {
                self.cur_player_mut().fruits_spawned += 1;
                self.fruit_active = Some(FruitKind::for_level(level));
                self.fruit_timer = 9.5;
            }

            // Trigger Frightened mode on Power Pellet!
            if is_pellet {
                self.trigger_frightened(spec);
            }

            // Check Level Clear (all 244 dots eaten!)
            if self.cur_player().maze.dots_remaining == 0 {
                audio.set_bg_loop(BgLoopMode::Off);
                self.fruit_active = None;
                self.state = ScreenState::LevelClear;
                self.state_timer = 3.2;
                return;
            }
        } else {
            // Inactivity backup timer releases ghosts if Pac-Man avoids dots
            self.dot_inactivity_timer += DT;
            let limit = if level >= 5 { 3.0 } else { 4.0 };
            if self.dot_inactivity_timer >= limit {
                self.dot_inactivity_timer = 0.0;
                self.release_next_house_ghost();
            }
        }

        // 5. Check Bonus Fruit pickup (`x = 112.0, y = 140.0` -> row 17 center)
        if let Some(fruit) = self.fruit_active {
            let dx = (self.pac.x - 112.0).abs();
            let dy = (self.pac.y - 140.0).abs();
            if dx < 7.0 && dy < 7.0 {
                let pts = fruit.points();
                self.add_score(pts, audio);
                audio.play(SoundEffect::EatFruit);
                self.popups.push(ScorePopup {
                    x: 112.0,
                    y: 140.0,
                    points: pts,
                    rgb: RGB_PINK,
                    timer: 1.8,
                });
                self.fruit_active = None;
            }
        }

        // 6. Check ghost house dot-counter release conditions
        self.check_ghost_house_releases();

        // 7. Move all 4 ghosts
        let blinky_tile = self.ghosts[0].tile();
        let dots_rem = self.cur_player().maze.dots_remaining;
        let elroy_suspended = self.cur_player().elroy_suspended;
        let clyde_outside = self.ghosts[3].mode != GhostMode::InHouse;
        let elroy_stage = if !elroy_suspended || clyde_outside {
            if elroy_suspended && clyde_outside {
                self.cur_player_mut().elroy_suspended = false;
            }
            if dots_rem <= spec.elroy2_dots {
                2
            } else if dots_rem <= spec.elroy1_dots {
                1
            } else {
                0
            }
        } else {
            0
        };

        let diff_mult = self.settings.difficulty.ghost_speed_mult();
        for idx in 0..4 {
            let speed = self.compute_ghost_speed(idx, &spec, elroy_stage, diff_mult);
            self.step_ghost(idx, speed, blinky_tile, elroy_stage);
        }

        // 8. Check Pac-Man vs Ghost collisions
        for idx in 0..4 {
            let g_mode = self.ghosts[idx].mode;
            if !matches!(g_mode, GhostMode::Active | GhostMode::ExitingHouse) {
                continue;
            }
            let mut dx = (self.pac.x - self.ghosts[idx].x).abs();
            if dx > 112.0 {
                dx = 224.0 - dx;
            }
            let dy = (self.pac.y - self.ghosts[idx].y).abs();
            if dx < 6.0 && dy < 6.0 {
                if self.ghosts[idx].frightened {
                    // Eat frightened ghost!
                    self.ghosts_eaten_this_fright += 1;
                    let pts = 200u32 << (self.ghosts_eaten_this_fright - 1).min(3);
                    self.add_score(pts, audio);
                    audio.play(SoundEffect::EatGhost);
                    let gx = self.ghosts[idx].x;
                    let gy = self.ghosts[idx].y;
                    self.ghosts[idx].frightened = false;
                    self.ghosts[idx].mode = GhostMode::Eaten;
                    self.ghosts[idx].last_decision_tile = None;
                    self.ghosts[idx].hidden = true;
                    self.pac.hidden = true;
                    self.ghost_eat_freeze = 0.85;
                    self.popups.push(ScorePopup {
                        x: gx,
                        y: gy,
                        points: pts,
                        rgb: RGB_CYAN,
                        timer: 0.90,
                    });
                    break;
                } else {
                    // Pac-Man caught by ghost!
                    audio.set_bg_loop(BgLoopMode::Off);
                    self.state = ScreenState::Dying;
                    self.state_timer = 2.65; // 1.0s freeze + 1.55s death anim + 0.1s beat
                    return;
                }
            }
        }

        self.sync_bg_audio(audio);
    }

    fn trigger_frightened(&mut self, spec: LevelSpec) {
        self.ghosts_eaten_this_fright = 0;
        let dur = spec.fright_secs * self.settings.difficulty.fright_mult();
        if dur > 0.05 {
            self.fright_timer = dur;
            self.fright_total = dur;
            self.fright_flashes = spec.fright_flashes;
            for g in &mut self.ghosts {
                if g.mode != GhostMode::Eaten && g.mode != GhostMode::EnteringHouse {
                    g.frightened = true;
                    if g.mode == GhostMode::Active {
                        g.pending_reverse = true;
                    }
                }
            }
        } else {
            // Level 17 & 19+: zero frightened duration, ghosts still reverse direction!
            for g in &mut self.ghosts {
                if g.mode == GhostMode::Active {
                    g.pending_reverse = true;
                }
            }
        }
    }

    fn on_dot_eaten_house_counter(&mut self) {
        if self.cur_player().use_global_dot_counter {
            self.cur_player_mut().global_dot_counter += 1;
            return;
        }
        // Increment personal dot counter of the highest-priority ghost still in house (Pinky -> Inky -> Clyde)
        for idx in [1usize, 2, 3] {
            if self.ghosts[idx].mode == GhostMode::InHouse {
                self.ghosts[idx].dot_counter += 1;
                self.cur_player_mut().ghost_dot_counters[idx] = self.ghosts[idx].dot_counter;
                break;
            }
        }
    }

    fn check_ghost_house_releases(&mut self) {
        let level = self.cur_player().level;
        if self.cur_player().use_global_dot_counter {
            let gc = self.cur_player().global_dot_counter;
            if self.ghosts[1].mode == GhostMode::InHouse && gc >= 7 {
                self.ghosts[1].mode = GhostMode::ExitingHouse;
            }
            if self.ghosts[2].mode == GhostMode::InHouse && gc >= 17 {
                self.ghosts[2].mode = GhostMode::ExitingHouse;
            }
            if self.ghosts[3].mode == GhostMode::InHouse && gc >= 32 {
                self.ghosts[3].mode = GhostMode::ExitingHouse;
                self.cur_player_mut().use_global_dot_counter = false;
            }
            return;
        }

        // Authentic per-level personal dot limits:
        // Pinky: 0 always; Inky: 30 on L1, 0 on L2+; Clyde: 60 on L1, 50 on L2, 0 on L3+
        let limits: [u32; 4] = [
            0,
            0,
            if level == 1 { 30 } else { 0 },
            match level {
                1 => 60,
                2 => 50,
                _ => 0,
            },
        ];
        for idx in [1usize, 2, 3] {
            if self.ghosts[idx].mode == GhostMode::InHouse {
                if self.ghosts[idx].dot_counter >= limits[idx] {
                    self.ghosts[idx].mode = GhostMode::ExitingHouse;
                }
                break; // Release in priority order
            }
        }
    }

    fn release_next_house_ghost(&mut self) {
        for idx in [1usize, 2, 3] {
            if self.ghosts[idx].mode == GhostMode::InHouse {
                self.ghosts[idx].mode = GhostMode::ExitingHouse;
                break;
            }
        }
    }

    /// Move Pac-Man with smooth authentic 1980 Namco arcade cornering and tunnel wrap.
    fn step_pacman(&mut self, speed: f32) {
        let maze = &self.players[self.active_player].maze;
        let (col, row) = self.pac.tile();
        let (cx, cy) = Maze::tile_center_px(col, row);

        // 1. Check desired turn
        if let Some(want) = self.pac.desired_dir {
            if want == self.pac.dir.opposite() {
                // Instant 180-degree reversal
                self.pac.dir = want;
            } else if want != self.pac.dir {
                let (nc, nr) = Maze::step_tile(col, row, want);
                if maze.is_walkable_pacman(nc, nr) {
                    // Authentic arcade cornering window (±3.5px around corridor center)
                    let close_enough = match want {
                        Dir::Up | Dir::Down => (self.pac.x - cx).abs() <= 3.5,
                        Dir::Left | Dir::Right => (self.pac.y - cy).abs() <= 3.5,
                    };
                    if close_enough {
                        self.pac.dir = want;
                    }
                }
            }
        }

        // 2. Step along current direction while pulling orthogonal axis smoothly to corridor center
        let (dx, dy) = self.pac.dir.delta();
        let (nc, nr) = Maze::step_tile(col, row, self.pac.dir);
        let ahead_open = maze.is_walkable_pacman(nc, nr);

        let old_x = self.pac.x;
        let old_y = self.pac.y;

        if dx != 0 {
            // Pull Y toward corridor center (smooth cornering!)
            let diff_y = cy - self.pac.y;
            if diff_y.abs() <= speed {
                self.pac.y = cy;
            } else {
                self.pac.y += diff_y.signum() * speed;
            }
            let next_x = self.pac.x + dx as f32 * speed;
            if !ahead_open {
                // Stop cleanly at center of current tile
                if (dx > 0 && next_x > cx) || (dx < 0 && next_x < cx) {
                    self.pac.x = cx;
                } else {
                    self.pac.x = next_x;
                }
            } else {
                self.pac.x = next_x;
            }
        } else {
            // Pull X toward corridor center
            let diff_x = cx - self.pac.x;
            if diff_x.abs() <= speed {
                self.pac.x = cx;
            } else {
                self.pac.x += diff_x.signum() * speed;
            }
            let next_y = self.pac.y + dy as f32 * speed;
            if !ahead_open {
                if (dy > 0 && next_y > cy) || (dy < 0 && next_y < cy) {
                    self.pac.y = cy;
                } else {
                    self.pac.y = next_y;
                }
            } else {
                self.pac.y = next_y;
            }
        }

        // Tunnel horizontal wrap
        let w = (MAZE_COLS as i32 * TILE) as f32;
        if self.pac.x < 0.0 {
            self.pac.x += w;
        } else if self.pac.x >= w {
            self.pac.x -= w;
        }

        // Advance chomp animation only when moving
        if (self.pac.x - old_x).abs() > 0.01 || (self.pac.y - old_y).abs() > 0.01 {
            self.pac.anim_accum += 0.34;
        }
    }

    fn compute_ghost_speed(&self, idx: usize, spec: &LevelSpec, elroy_stage: u8, diff_mult: f32) -> f32 {
        let g = &self.ghosts[idx];
        match g.mode {
            GhostMode::InHouse | GhostMode::ExitingHouse => 0.45 * BASE_SPEED_PX,
            GhostMode::Eaten | GhostMode::EnteringHouse => 2.0 * BASE_SPEED_PX,
            GhostMode::Active => {
                let (c, r) = g.tile();
                if Maze::is_tunnel(c, r) {
                    spec.ghost_tunnel * BASE_SPEED_PX * diff_mult
                } else if g.frightened {
                    spec.ghost_fright * BASE_SPEED_PX
                } else if idx == 0 && elroy_stage == 2 {
                    spec.elroy2_speed * BASE_SPEED_PX * diff_mult
                } else if idx == 0 && elroy_stage == 1 {
                    spec.elroy1_speed * BASE_SPEED_PX * diff_mult
                } else {
                    spec.ghost_norm * BASE_SPEED_PX * diff_mult
                }
            }
        }
    }

    /// Compute authentic 1980 Namco target tile `(tx, ty)` for ghost `idx`.
    fn ghost_target_tile(&self, idx: usize, blinky_tile: (i32, i32), elroy_stage: u8) -> (i32, i32) {
        let g = &self.ghosts[idx];
        if g.mode == GhostMode::Eaten {
            return (13, 11); // Ghost house door entrance
        }
        let use_chase = self.is_chase_wave || (idx == 0 && elroy_stage > 0);
        if !use_chase {
            return g.kind.scatter_target();
        }
        let (pc, pr) = self.pac.tile();
        match g.kind {
            GhostKind::Blinky => (pc, pr),
            GhostKind::Pinky => {
                // Authentic 1980 Namco arcade UP overflow bug: 4 up AND 4 left!
                match self.pac.dir {
                    Dir::Up => (pc - 4, pr - 4),
                    Dir::Down => (pc, pr + 4),
                    Dir::Left => (pc - 4, pr),
                    Dir::Right => (pc + 4, pr),
                }
            }
            GhostKind::Inky => {
                // Pivot = 2 tiles ahead of Pac-Man (with same UP bug), doubled from Blinky
                let (piv_c, piv_r) = match self.pac.dir {
                    Dir::Up => (pc - 2, pr - 2),
                    Dir::Down => (pc, pr + 2),
                    Dir::Left => (pc - 2, pr),
                    Dir::Right => (pc + 2, pr),
                };
                (2 * piv_c - blinky_tile.0, 2 * piv_r - blinky_tile.1)
            }
            GhostKind::Clyde => {
                let (gc, gr) = g.tile();
                let dc = gc - pc;
                let dr = gr - pr;
                if dc * dc + dr * dr > 64 {
                    (pc, pr)
                } else {
                    GhostKind::Clyde.scatter_target()
                }
            }
        }
    }

    fn step_ghost(&mut self, idx: usize, speed: f32, blinky_tile: (i32, i32), elroy_stage: u8) {
        let mode = self.ghosts[idx].mode;
        match mode {
            GhostMode::InHouse => {
                // Bob gently up and down inside the ghost house
                let g = &mut self.ghosts[idx];
                if g.dir != Dir::Up && g.dir != Dir::Down {
                    g.dir = Dir::Up;
                }
                let dy = if g.dir == Dir::Up { -speed } else { speed };
                g.y += dy;
                if g.y <= 112.0 {
                    g.y = 112.0;
                    g.dir = Dir::Down;
                } else if g.y >= 120.0 {
                    g.y = 120.0;
                    g.dir = Dir::Up;
                }
            }
            GhostMode::ExitingHouse => {
                // First align horizontally to center X = 112.0, then ascend out to Y = 92.0
                let g = &mut self.ghosts[idx];
                let dx = 112.0 - g.x;
                if dx.abs() > 0.5 {
                    let step = dx.signum() * speed.min(dx.abs());
                    g.x += step;
                    g.dir = if dx > 0.0 { Dir::Right } else { Dir::Left };
                } else {
                    g.x = 112.0;
                    g.dir = Dir::Up;
                    g.y -= speed;
                    if g.y <= 92.0 {
                        g.y = 92.0;
                        g.dir = Dir::Left;
                        g.mode = GhostMode::Active;
                        g.last_decision_tile = Some((13, 11));
                    }
                }
            }
            GhostMode::EnteringHouse => {
                // Descend through pink door to Y = 116.0, then move to home bay X
                let g = &mut self.ghosts[idx];
                let (home_x, _) = g.kind.start_pos();
                let target_x = if g.kind == GhostKind::Blinky { 112.0 } else { home_x };
                if g.y < 116.0 {
                    g.x = 112.0;
                    g.dir = Dir::Down;
                    g.y = (g.y + speed).min(116.0);
                } else {
                    let dx = target_x - g.x;
                    if dx.abs() > 0.5 {
                        g.x += dx.signum() * speed.min(dx.abs());
                        g.dir = if dx > 0.0 { Dir::Right } else { Dir::Left };
                    } else {
                        g.x = target_x;
                        g.frightened = false;
                        g.pending_reverse = false;
                        g.mode = GhostMode::ExitingHouse;
                    }
                }
            }
            GhostMode::Active | GhostMode::Eaten => {
                // Check if Eaten eyes arrived right above the ghost house door `(112.0, 92.0)`
                if mode == GhostMode::Eaten {
                    let g = &mut self.ghosts[idx];
                    if (g.x - 112.0).abs() <= speed + 1.5 && (g.y - 92.0).abs() <= 2.5 {
                        g.x = 112.0;
                        g.y = 92.0;
                        g.mode = GhostMode::EnteringHouse;
                        return;
                    }
                }

                // Sub-step in small increments (<= 1.0px) so fast eyes never skip a tile center!
                let steps = (speed.ceil() as usize).max(1);
                let sub = speed / steps as f32;
                let target = self.ghost_target_tile(idx, blinky_tile, elroy_stage);

                for _ in 0..steps {
                    let (col, row) = self.ghosts[idx].tile();
                    let (cx, cy) = Maze::tile_center_px(col, row);
                    let cur_dir = self.ghosts[idx].dir;
                    let (dx, dy) = cur_dir.delta();

                    // Check if reaching or crossing tile center for a new tile decision
                    let at_center = (self.ghosts[idx].x - cx).abs() <= sub * 0.75
                        && (self.ghosts[idx].y - cy).abs() <= sub * 0.75;

                    if at_center && self.ghosts[idx].last_decision_tile != Some((col, row)) {
                        self.ghosts[idx].x = cx;
                        self.ghosts[idx].y = cy;
                        self.ghosts[idx].last_decision_tile = Some((col, row));

                        let chosen = self.choose_ghost_dir(idx, col, row, target);
                        self.ghosts[idx].dir = chosen;
                        self.ghosts[idx].pending_reverse = false;
                    }

                    // Advance along current direction
                    let (ndx, ndy) = self.ghosts[idx].dir.delta();
                    self.ghosts[idx].x += ndx as f32 * sub;
                    self.ghosts[idx].y += ndy as f32 * sub;

                    // Keep orthogonal axis aligned to corridor center
                    if ndx != 0 {
                        self.ghosts[idx].y = cy;
                    } else if ndy != 0 {
                        self.ghosts[idx].x = cx;
                    }

                    // Tunnel horizontal wrap
                    let w = (MAZE_COLS as i32 * TILE) as f32;
                    if self.ghosts[idx].x < 0.0 {
                        self.ghosts[idx].x += w;
                        self.ghosts[idx].last_decision_tile = None;
                    } else if self.ghosts[idx].x >= w {
                        self.ghosts[idx].x -= w;
                        self.ghosts[idx].last_decision_tile = None;
                    }

                    // Safety: prevent walking into wall if spawned/reversed oddly
                    let _ = (dx, dy);
                }
            }
        }
    }

    /// Choose next tile direction for ghost `idx` at tile `(col, row)`.
    fn choose_ghost_dir(&mut self, idx: usize, col: i32, row: i32, target: (i32, i32)) -> Dir {
        let g_dir = self.ghosts[idx].dir;
        let frightened = self.ghosts[idx].frightened && self.ghosts[idx].mode == GhostMode::Active;
        let reverse_now = self.ghosts[idx].pending_reverse;

        // Forced reversal on Scatter <-> Chase or Frightened start
        if reverse_now {
            let opp = g_dir.opposite();
            let (nc, nr) = Maze::step_tile(col, row, opp);
            if self.players[self.active_player].maze.is_walkable_ghost(nc, nr, false) {
                return opp;
            }
        }

        let forbid_up = !frightened
            && self.ghosts[idx].mode == GhostMode::Active
            && Maze::is_no_up_zone(col, row);

        if frightened {
            // Authentic Namco PRNG turn: pick random starting direction and test clockwise
            const CLOCKWISE: [Dir; 4] = [Dir::Up, Dir::Right, Dir::Down, Dir::Left];
            let start = (self.next_rand() as usize) % 4;
            let maze = &self.players[self.active_player].maze;
            for offset in 0..4 {
                let d = CLOCKWISE[(start + offset) % 4];
                if d == g_dir.opposite() {
                    continue;
                }
                let (nc, nr) = Maze::step_tile(col, row, d);
                if maze.is_walkable_ghost(nc, nr, false) {
                    return d;
                }
            }
            return g_dir.opposite();
        }

        let maze = &self.players[self.active_player].maze;

        // Euclidean distance minimization with authentic Up > Left > Down > Right tie-breaking
        let mut best_dir: Option<Dir> = None;
        let mut best_dist = i64::MAX;

        for d in Dir::PRIORITY {
            if d == g_dir.opposite() {
                continue;
            }
            if forbid_up && d == Dir::Up {
                continue;
            }
            let (nc, nr) = Maze::step_tile(col, row, d);
            if !maze.is_walkable_ghost(nc, nr, false) {
                continue;
            }
            let dc = (nc - target.0) as i64;
            let dr = (nr - target.1) as i64;
            let dist = dc * dc + dr * dr;
            if dist < best_dist {
                best_dist = dist;
                best_dir = Some(d);
            }
        }

        best_dir.unwrap_or_else(|| g_dir.opposite())
    }

    fn sync_bg_audio(&self, audio: &AudioEngine) {
        if self.state != ScreenState::Playing {
            audio.set_bg_loop(BgLoopMode::Off);
            return;
        }
        let any_eaten = self
            .ghosts
            .iter()
            .any(|g| matches!(g.mode, GhostMode::Eaten | GhostMode::EnteringHouse));
        if any_eaten {
            audio.set_bg_loop(BgLoopMode::EyesRetreat);
        } else if self.fright_timer > 0.0 {
            audio.set_bg_loop(BgLoopMode::Frightened);
        } else {
            // 5-stage escalating siren as dots decrease
            let rem = self.cur_player().maze.dots_remaining;
            let stage = match rem {
                0..=15 => 4,
                16..=40 => 3,
                41..=85 => 2,
                86..=155 => 1,
                _ => 0,
            };
            audio.set_bg_loop(BgLoopMode::Siren(stage));
        }
    }

    fn update_dying(&mut self, audio: &AudioEngine) {
        let prev = self.state_timer;
        self.state_timer -= DT;
        // Start authentic Pac-Man death sound right after the 1.0s freeze beat
        if prev > 1.65 && self.state_timer <= 1.65 {
            audio.play(SoundEffect::Death);
        }
        if self.state_timer <= 0.0 {
            // Save ghost dot counters and activate global post-death dot counter
            for i in 0..4 {
                self.cur_player_mut().ghost_dot_counters[i] = self.ghosts[i].dot_counter;
            }
            let p = self.cur_player_mut();
            p.lives = p.lives.saturating_sub(1);
            p.use_global_dot_counter = true;
            p.global_dot_counter = 0;
            p.elroy_suspended = true;

            // In 2-player mode, switch to the other player if they still have lives
            if self.num_players == 2 {
                let other = 1 - self.active_player;
                if self.players[other].lives > 0 {
                    self.active_player = other;
                }
            }

            if self.cur_player().lives == 0 {
                // Both players (or 1P) out of lives -> Game Over!
                self.state = ScreenState::GameOver;
                self.state_timer = 3.2;
            } else {
                let intro = !self.cur_player().first_ready_done;
                self.begin_round(intro, audio);
            }
        }
    }

    fn update_level_clear(&mut self, audio: &AudioEngine) {
        self.state_timer -= DT;
        if self.state_timer <= 0.0 {
            let cleared_level = self.cur_player().level;
            let p = self.cur_player_mut();
            p.level += 1;
            p.maze = Maze::new();
            p.fruits_spawned = 0;
            p.use_global_dot_counter = false;
            p.global_dot_counter = 0;
            p.ghost_dot_counters = [0; 4];
            p.elroy_suspended = false;

            // Trigger authentic Namco arcade Intermissions after Levels 2, 5, 9, 13, 17!
            let intermission = match cleared_level {
                2 => Some(1),
                5 => Some(2),
                9 | 13 | 17 => Some(3),
                _ => None,
            };
            if let Some(id) = intermission {
                self.intermission_id = id;
                self.intermission_timer = 0.0;
                self.state = ScreenState::Intermission;
                audio.play_music(MusicTrack::Intermission);
            } else {
                self.begin_round(false, audio);
            }
        }
    }

    fn update_intermission(&mut self, inp: &FrameInput, audio: &AudioEngine) {
        self.intermission_timer += DT;
        let dur = match self.intermission_id {
            1 => 6.6,
            2 => 6.2,
            _ => 6.4,
        };
        if self.intermission_timer >= dur || inp.menu_confirm || inp.menu_back {
            audio.stop_music();
            self.begin_round(false, audio);
        }
    }

    fn update_game_over(&mut self, inp: &FrameInput, audio: &AudioEngine) {
        audio.set_bg_loop(BgLoopMode::Off);
        self.state_timer -= DT;
        if self.state_timer <= 0.0 || inp.menu_confirm {
            // Check highest qualifying player score for Hall of Fame entry
            let mut best_p = 0usize;
            for i in 1..self.num_players {
                if self.players[i].score > self.players[best_p].score {
                    best_p = i;
                }
            }
            let best_score = self.players[best_p].score;
            let best_level = self.players[best_p].level;
            if self.highscores.qualifies(best_score) {
                self.hs_score = best_score;
                self.hs_level = best_level;
                self.hs_player_label = (best_p + 1) as u8;
                self.hs_initials = [b'A', b'A', b'A'];
                self.hs_pos = 0;
                self.state = ScreenState::HighScoreEntry;
            } else {
                self.state = ScreenState::Title;
                self.attract_timer = 0.0;
            }
        }
    }

    fn update_highscore_entry(&mut self, inp: &FrameInput, audio: &AudioEngine) {
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 .";
        let cur_idx = ALPHABET
            .iter()
            .position(|&c| c == self.hs_initials[self.hs_pos])
            .unwrap_or(0);

        if inp.menu_up {
            self.hs_initials[self.hs_pos] = ALPHABET[(cur_idx + 1) % ALPHABET.len()];
            audio.play(SoundEffect::MenuMove);
        }
        if inp.menu_down {
            self.hs_initials[self.hs_pos] = ALPHABET[(cur_idx + ALPHABET.len() - 1) % ALPHABET.len()];
            audio.play(SoundEffect::MenuMove);
        }
        if inp.menu_right {
            self.hs_pos = (self.hs_pos + 1) % 3;
            audio.play(SoundEffect::MenuMove);
        }
        if inp.menu_left {
            self.hs_pos = (self.hs_pos + 2) % 3;
            audio.play(SoundEffect::MenuMove);
        }
        if inp.menu_confirm {
            audio.play(SoundEffect::MenuSelect);
            if self.hs_pos < 2 {
                self.hs_pos += 1;
            } else {
                let initials = String::from_utf8_lossy(&self.hs_initials).to_string();
                self.highscores.insert(initials, self.hs_score, self.hs_level);
                self.state = ScreenState::Title;
                self.attract_timer = 15.5; // Show Hall of Fame immediately!
            }
        }
    }

    // -------------------------------------------------------------------------
    // RENDERING (Authentic 224 × 288 Namco Pac-Man CRT)
    // -------------------------------------------------------------------------

    pub fn render(&self, fb: &mut Framebuffer) {
        fb.clear(RGB_BLACK);
        match self.state {
            ScreenState::Title => self.render_title(fb),
            ScreenState::Options => self.render_options(fb),
            ScreenState::Intermission => self.render_intermission(fb),
            ScreenState::HighScoreEntry => self.render_highscore_entry(fb),
            _ => self.render_gameplay(fb),
        }
    }

    fn render_top_hud(&self, fb: &mut Framebuffer) {
        let blink_on = (self.tick / 16) % 2 == 0;
        let in_game = !matches!(
            self.state,
            ScreenState::Title | ScreenState::Options | ScreenState::HighScoreEntry
        );

        // 1UP header (flashes during P1's turn in gameplay!)
        if !in_game || self.active_player != 0 || blink_on {
            fb.draw_text(24, 0, "1UP", RGB_WHITE);
        }
        fb.draw_text(72, 0, "HIGH SCORE", RGB_WHITE);
        if self.num_players == 2 || !in_game {
            if !in_game || self.active_player != 1 || blink_on {
                fb.draw_text(176, 0, "2UP", RGB_WHITE);
            }
        }

        // Right-aligned arcade scores (`00` when zero, authentic Namco format!)
        let fmt_score = |s: u32| -> String {
            if s == 0 {
                "00".to_string()
            } else {
                s.to_string()
            }
        };
        let s1 = fmt_score(self.players[0].score);
        fb.draw_text(56 - (s1.len() as i32) * 8, 8, &s1, RGB_WHITE);

        let hi = fmt_score(self.display_high_score());
        fb.draw_text(136 - (hi.len() as i32) * 8, 8, &hi, RGB_WHITE);

        if self.num_players == 2 {
            let s2 = fmt_score(self.players[1].score);
            fb.draw_text(208 - (s2.len() as i32) * 8, 8, &s2, RGB_WHITE);
        }
    }

    fn render_bottom_hud(&self, fb: &mut Framebuffer) {
        // Reserve life icons on the bottom-left (`y = 279`)
        let reserve = self.cur_player().lives.saturating_sub(1).min(5);
        for i in 0..reserve {
            fb.draw_pacman(24 + (i as i32) * 16, 279, Dir::Left, 1);
        }

        // Iconic Namco level fruit history bar on bottom-right (up to 7 fruits!)
        let level = self.cur_player().level;
        let first_lvl = level.saturating_sub(6).max(1);
        let count = (level - first_lvl + 1).min(7);
        for i in 0..count {
            let lvl = first_lvl + i;
            let fx = 200 - ((count - 1 - i) as i32) * 16;
            fb.draw_fruit(fx, 279, FruitKind::for_level(lvl));
        }
    }

    fn render_gameplay(&self, fb: &mut Framebuffer) {
        self.render_top_hud(fb);
        self.render_bottom_hud(fb);

        // Maze walls (flashes white 4× during LevelClear!)
        let wall_rgb = if self.state == ScreenState::LevelClear && self.state_timer < 2.0 {
            let flash = ((self.state_timer * 6.0) as u32) % 2 == 0;
            if flash { RGB_MAZE_WHITE } else { RGB_MAZE_BLUE }
        } else {
            RGB_MAZE_BLUE
        };
        let show_door = self.state != ScreenState::LevelClear || self.state_timer >= 2.0;
        fb.draw_maze_walls(wall_rgb, show_door);

        // Dots & blinking power pellets (10 Hz arcade flash during Playing)
        let pellet_visible = if self.state == ScreenState::Playing {
            (self.tick / 10) % 2 == 0
        } else {
            true
        };
        fb.draw_maze_dots(&self.cur_player().maze, pellet_visible);

        // Bonus fruit at row 17 center `(112, 24 + 140 = 164)`
        if let Some(fruit) = self.fruit_active {
            fb.draw_fruit(112, MAZE_TOP_Y + 140, fruit);
        }

        // Center maze overlays (`PLAYER ONE`, `READY!`, `GAME OVER`)
        match self.state {
            ScreenState::IntroReady => {
                if self.state_timer > 2.1 {
                    let lbl = if self.active_player == 0 {
                        "PLAYER ONE"
                    } else {
                        "PLAYER TWO"
                    };
                    fb.draw_text_centered(112, MAZE_TOP_Y + 11 * TILE, lbl, RGB_CYAN);
                }
                fb.draw_text_centered(112, MAZE_TOP_Y + 17 * TILE, "READY!", RGB_YELLOW);
            }
            ScreenState::GameOver => {
                fb.draw_text_centered(112, MAZE_TOP_Y + 17 * TILE, "GAME  OVER", RGB_RED);
            }
            _ => {}
        }

        // Draw Pac-Man
        let hide_entities_during_intro = self.state == ScreenState::IntroReady && self.state_timer > 2.1;
        if !hide_entities_during_intro && self.state != ScreenState::GameOver {
            if self.state == ScreenState::Dying {
                if self.state_timer > 1.65 {
                    // Brief arcade freeze before spiraling
                    fb.draw_pacman(
                        self.pac.x.round() as i32,
                        MAZE_TOP_Y + self.pac.y.round() as i32,
                        self.pac.dir,
                        self.pac.mouth_frame(),
                    );
                } else {
                    let progress = ((1.65 - self.state_timer) / 1.55).clamp(0.0, 1.0);
                    fb.draw_pacman_death(
                        self.pac.x.round() as i32,
                        MAZE_TOP_Y + self.pac.y.round() as i32,
                        progress,
                    );
                }
            } else if !self.pac.hidden {
                let mouth = if self.state == ScreenState::IntroReady
                    || self.state == ScreenState::LevelClear
                {
                    0
                } else {
                    self.pac.mouth_frame()
                };
                fb.draw_pacman(
                    self.pac.x.round() as i32,
                    MAZE_TOP_Y + self.pac.y.round() as i32,
                    self.pac.dir,
                    mouth,
                );
            }

            // Draw Ghosts (hidden once death spiral begins or during LevelClear flash)
            let show_ghosts = match self.state {
                ScreenState::Dying => self.state_timer > 1.65,
                ScreenState::LevelClear => self.state_timer >= 2.0,
                _ => true,
            };
            if show_ghosts {
                let skirt = ((self.tick / 6) % 2) as u8;
                let fright_white = self.is_fright_flashing_white();
                for g in &self.ghosts {
                    if g.hidden {
                        continue;
                    }
                    let eyes_only = matches!(g.mode, GhostMode::Eaten | GhostMode::EnteringHouse);
                    fb.draw_ghost(
                        g.x.round() as i32,
                        MAZE_TOP_Y + g.y.round() as i32,
                        g.kind.color(),
                        g.dir,
                        skirt,
                        g.frightened,
                        fright_white,
                        eyes_only,
                    );
                }
            }
        }

        // Draw floating score popups (ghost eat 200..1600, fruit 100..5000)
        for p in &self.popups {
            fb.draw_score_popup(
                p.x.round() as i32,
                MAZE_TOP_Y + p.y.round() as i32,
                p.points,
                p.rgb,
            );
        }

        // Pause overlay
        if self.state == ScreenState::Paused {
            fb.dim_rect(0, 0, SCREEN_W as i32, SCREEN_H as i32);
            fb.fill_rect(36, 98, 152, 92, RGB_BLACK);
            fb.draw_rect_outline(36, 98, 152, 92, RGB_MAZE_BLUE);
            fb.draw_rect_outline(39, 101, 146, 86, RGB_CYAN);
            fb.draw_text_centered(112, 110, "PAUSED", RGB_YELLOW);

            let items = ["RESUME", "OPTIONS", "QUIT TO TITLE"];
            for (i, label) in items.iter().enumerate() {
                let y = 132 + (i as i32) * 16;
                let col = if i == self.pause_cursor { RGB_YELLOW } else { RGB_WHITE };
                if i == self.pause_cursor {
                    fb.draw_text(48, y, ">", RGB_RED);
                }
                fb.draw_text(60, y, label, col);
            }
        }
    }

    fn is_fright_flashing_white(&self) -> bool {
        if self.fright_timer <= 0.0 || self.fright_flashes == 0 {
            return false;
        }
        // Each white/blue flash cycle lasts ~0.40s (0.20s white, 0.20s blue) at the end of fright
        let warn_secs = (self.fright_flashes as f32 * 0.40).min(self.fright_total);
        if self.fright_timer > warn_secs {
            return false;
        }
        ((self.fright_timer / 0.20) as u32) % 2 == 1
    }

    fn render_title(&self, fb: &mut Framebuffer) {
        self.render_top_hud(fb);
        fb.draw_pacman_banner(26);

        let show_hof = self.attract_timer >= 15.0;

        if !show_hof {
            // Classic 1980 Namco "CHARACTER / NICKNAME" cast roll-call!
            fb.draw_text(52, 64, "CHARACTER / NICKNAME", RGB_WHITE);

            let cast: [(GhostKind, &str, &str, f32); 4] = [
                (GhostKind::Blinky, "-SHADOW", "\"BLINKY\"", 0.6),
                (GhostKind::Pinky, "-SPEEDY", "\"PINKY\"", 2.0),
                (GhostKind::Inky, "-BASHFUL", "\"INKY\"", 3.4),
                (GhostKind::Clyde, "-POKEY", "\"CLYDE\"", 4.8),
            ];
            let skirt = ((self.tick / 8) % 2) as u8;
            for (i, &(kind, char_name, nick, reveal_t)) in cast.iter().enumerate() {
                let y = 84 + (i as i32) * 20;
                if self.attract_timer >= reveal_t {
                    fb.draw_ghost(34, y + 3, kind.color(), Dir::Right, skirt, false, false, false);
                    fb.draw_text(52, y, char_name, kind.color());
                }
                if self.attract_timer >= reveal_t + 0.55 {
                    fb.draw_text(132, y, nick, kind.color());
                }
            }

            // Iconic animated Pac-Man & ghost chase sequence across y = 176!
            if self.attract_timer >= 6.2 {
                let ct = self.attract_timer - 6.2;
                let pellet_x = 34;
                let chase_y = 176;
                if ct < 3.6 {
                    // Pac-Man runs left toward energizer chased by all 4 ghosts
                    if (self.tick / 10) % 2 == 0 {
                        fb.draw_pellet(pellet_x, chase_y);
                    }
                    let px = (232.0 - ct * 55.0) as i32;
                    let mouth = ((self.tick / 4) % 3) as u8;
                    fb.draw_pacman(px, chase_y, Dir::Left, mouth);
                    for (i, &k) in GhostKind::ALL.iter().enumerate() {
                        fb.draw_ghost(
                            px + 22 + (i as i32) * 16,
                            chase_y,
                            k.color(),
                            Dir::Left,
                            skirt,
                            false,
                            false,
                            false,
                        );
                    }
                } else {
                    // Energized Pac-Man chases frightened blue ghosts back right!
                    let rt = ct - 3.6;
                    let px = (34.0 + rt * 48.0) as i32;
                    let mouth = ((self.tick / 4) % 3) as u8;
                    fb.draw_pacman(px, chase_y, Dir::Right, mouth);
                    for i in 0..4 {
                        let gx = (58.0 + (i as f32) * 18.0 + rt * 32.0) as i32;
                        if gx > px + 4 {
                            fb.draw_ghost(gx, chase_y, RGB_FRIGHT_BLUE, Dir::Right, skirt, true, false, false);
                        } else if gx > px - 14 {
                            fb.draw_score_popup(gx, chase_y, 200u32 << i, RGB_CYAN);
                        }
                    }
                }
            }

            // Point legend (10 PTS / 50 PTS)
            fb.fill_rect(76, 202, 2, 2, RGB_DOT_PEACH);
            fb.draw_text(88, 199, "10 PTS", RGB_WHITE);
            if (self.tick / 12) % 2 == 0 {
                fb.draw_pellet(77, 217);
            }
            fb.draw_text(88, 214, "50 PTS", RGB_WHITE);
        } else {
            // Hall of Fame High Score Table
            fb.draw_text_centered(112, 66, "HALL OF FAME", RGB_YELLOW);
            fb.draw_text(24, 84, "RNK  NAME   SCORE  LVL", RGB_CYAN);
            for (i, e) in self.highscores.entries.iter().take(8).enumerate() {
                let y = 100 + (i as i32) * 14;
                let col = match i {
                    0 => RGB_YELLOW,
                    1 => RGB_PINK,
                    2 => RGB_CYAN,
                    _ => RGB_WHITE,
                };
                let line = format!("{:>2}.  {:3}  {:>7}  {:>2}", i + 1, e.initials, e.score, e.level);
                fb.draw_text(24, y, &line, col);
            }
        }

        // Bottom arcade start prompts & controls
        if (self.tick / 20) % 2 == 0 {
            fb.draw_text_centered(112, 236, "PRESS 1 FOR 1P / 2 FOR 2P", RGB_ORANGE);
        }
        fb.draw_text_centered(112, 252, "ENTER: START  O: OPTIONS", RGB_CYAN);
        fb.draw_text_centered(112, 268, "@ 1980 NAMCO / MIDWAY", RGB_PINK);
    }

    fn render_options(&self, fb: &mut Framebuffer) {
        self.render_top_hud(fb);
        fb.draw_text_centered(112, 34, "PAC-MAN OPTIONS", RGB_YELLOW);
        fb.draw_rect_outline(14, 50, SCREEN_W as i32 - 28, 198, RGB_MAZE_BLUE);

        let rows: [(&str, String); 9] = [
            ("DIFFICULTY", self.settings.difficulty.label().to_string()),
            ("START LIVES", format!("{}", self.settings.starting_lives)),
            ("BONUS LIFE", self.settings.bonus_life.label().to_string()),
            ("CRT SCANLINES", if self.settings.scanlines { "ON" } else { "OFF" }.into()),
            ("FULLSCREEN", if self.settings.fullscreen { "ON" } else { "OFF" }.into()),
            ("VOLUME", format!("{}%", (self.settings.audio_volume * 100.0).round() as u32)),
            ("MUTE AUDIO", if self.settings.muted { "ON" } else { "OFF" }.into()),
            ("MUSIC/JINGLES", if self.settings.music_enabled { "ON" } else { "OFF" }.into()),
            ("BACK", String::new()),
        ];

        for (i, (label, val)) in rows.iter().enumerate() {
            let y = 62 + (i as i32) * 20;
            let sel = i == self.options_cursor;
            if sel {
                fb.draw_text(22, y, ">", RGB_RED);
            }
            fb.draw_text(34, y, label, if sel { RGB_YELLOW } else { RGB_WHITE });
            if !val.is_empty() {
                let vx = SCREEN_W as i32 - 24 - (val.len() as i32) * 8;
                fb.draw_text(vx, y, val, if sel { RGB_CYAN } else { RGB_ORANGE });
            }
        }

        fb.draw_text_centered(112, 260, "ARROWS: CHANGE  ESC: SAVE", RGB_PINK);
    }

    fn render_intermission(&self, fb: &mut Framebuffer) {
        self.render_top_hud(fb);
        self.render_bottom_hud(fb);

        let t = self.intermission_timer;
        let skirt = ((self.tick / 5) % 2) as u8;
        let mouth = ((self.tick / 4) % 3) as u8;
        let cy = 148;

        match self.intermission_id {
            1 => {
                // Act 1 (after Level 2): Blinky chases Pac-Man left, then Giant Pac-Man chases blue Blinky right!
                if t < 3.1 {
                    let px = (232.0 - t * 88.0) as i32;
                    let gx = (254.0 - t * 92.0) as i32;
                    fb.draw_pacman(px, cy, Dir::Left, mouth);
                    fb.draw_ghost(gx, cy, RGB_RED, Dir::Left, skirt, false, false, false);
                } else {
                    let rt = t - 3.1;
                    let gx = (-14.0 + rt * 78.0) as i32;
                    let px = (-46.0 + rt * 86.0) as i32;
                    fb.draw_ghost(gx, cy, RGB_FRIGHT_BLUE, Dir::Right, skirt, true, false, false);
                    let open = 0.25 + 0.55 * ((self.tick as f32 * 0.28).sin().abs());
                    fb.draw_giant_pacman(px, cy, open);
                }
            }
            2 => {
                // Act 2 (after Level 5): Blinky snags and rips his red sheet on a nail in the middle!
                let nail_x = 112;
                // Draw small floor nail
                fb.fill_rect(nail_x - 2, cy + 5, 5, 2, RGB_WHITE);
                fb.fill_rect(nail_x, cy + 1, 1, 5, RGB_WHITE);

                let px = (236.0 - t * 95.0) as i32;
                if px > -16 {
                    fb.draw_pacman(px, cy, Dir::Left, mouth);
                }
                if t < 2.2 {
                    let gx = (264.0 - t * 72.0) as i32;
                    fb.draw_ghost(gx, cy, RGB_RED, Dir::Left, skirt, false, false, false);
                } else if t < 3.8 {
                    // Snagged! Red sheet stretches from nail_x to Blinky pulling left!
                    let pull = ((t - 2.2) * 14.0).min(18.0) as i32;
                    let gx = nail_x - pull;
                    fb.fill_rect(gx + 4, cy + 2, nail_x - gx - 3, 4, RGB_RED);
                    fb.draw_ghost(gx, cy, RGB_RED, Dir::Left, skirt, false, false, false);
                } else {
                    // Sheet rips! Torn red rag stays on nail, Blinky looks back in shock!
                    fb.fill_rect(nail_x - 3, cy + 1, 6, 5, RGB_RED);
                    let gx = nail_x - 24;
                    fb.draw_ghost(gx, cy, RGB_RED, Dir::Right, 0, false, false, false);
                    // Exposed yellow-pink foot patch on torn corner
                    fb.fill_rect(gx + 3, cy + 3, 4, 4, RGB_DOT_PEACH);
                }
            }
            _ => {
                // Act 3 (after Level 9, 13, 17): Stitched Blinky chases Pac-Man left, then walks back naked!
                if t < 3.2 {
                    let px = (236.0 - t * 86.0) as i32;
                    let gx = (262.0 - t * 86.0) as i32;
                    fb.draw_pacman(px, cy, Dir::Left, mouth);
                    fb.draw_ghost(gx, cy, RGB_RED, Dir::Left, skirt, false, false, false);
                    // White stitches across patched corner
                    fb.fill_rect(gx + 2, cy + 2, 4, 1, RGB_WHITE);
                    fb.fill_rect(gx + 3, cy + 1, 1, 3, RGB_WHITE);
                } else {
                    // Naked Blinky (pink body with eyes) trudges right dragging torn red sheet behind him!
                    let rt = t - 3.2;
                    let gx = (-14.0 + rt * 78.0) as i32;
                    fb.draw_ghost(gx, cy, RGB_DOT_PEACH, Dir::Right, skirt, false, false, false);
                    // Trailing red sheet dragged behind
                    fb.fill_rect(gx - 15, cy + 2, 10, 4, RGB_RED);
                    fb.fill_rect(gx - 18, cy + 4, 6, 3, RGB_RED);
                }
            }
        }
    }

    fn render_highscore_entry(&self, fb: &mut Framebuffer) {
        self.render_top_hud(fb);
        fb.draw_text_centered(112, 52, "NEW HIGH SCORE!", RGB_YELLOW);
        let p_lbl = format!("PLAYER {}  SCORE {}", self.hs_player_label, self.hs_score);
        fb.draw_text_centered(112, 76, &p_lbl, RGB_CYAN);
        fb.draw_text_centered(112, 104, "ENTER YOUR INITIALS", RGB_WHITE);

        for i in 0..3 {
            let x = 84 + (i as i32) * 24;
            let y = 136;
            let sel = i == self.hs_pos;
            let ch = [self.hs_initials[i]];
            let s = std::str::from_utf8(&ch).unwrap_or("A");
            fb.draw_text(x, y, s, if sel { RGB_YELLOW } else { RGB_WHITE });
            if sel {
                fb.fill_rect(x - 1, y + 10, 9, 2, RGB_RED);
                fb.draw_text(x, y - 12, "^", RGB_ORANGE);
            }
        }

        fb.draw_text_centered(112, 186, "UP/DOWN: LETTER", RGB_PINK);
        fb.draw_text_centered(112, 202, "ENTER: CONFIRM", RGB_CYAN);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maze::{Cell, TUNNEL_ROW};

    #[test]
    fn canonical_maze_has_exact_240_dots_and_4_pellets() {
        let maze = Maze::new();
        let mut dots = 0u32;
        let mut pellets = 0u32;
        for r in 0..crate::maze::MAZE_ROWS {
            for c in 0..MAZE_COLS {
                match maze.cells[r][c] {
                    Cell::Dot => dots += 1,
                    Cell::Pellet => pellets += 1,
                    _ => {}
                }
            }
        }
        assert_eq!(dots, 240, "1980 arcade Pac-Man must have exactly 240 small dots");
        assert_eq!(pellets, 4, "1980 arcade Pac-Man must have exactly 4 power pellets");
        assert_eq!(maze.total_dots, 244);
    }

    #[test]
    fn pinky_chase_target_reproduces_authentic_up_overflow_bug() {
        let mut g = Game::new(UserSettings::default());
        g.is_chase_wave = true;
        g.pac.x = 13.0 * 8.0 + 4.0;
        g.pac.y = 11.0 * 8.0 + 4.0;
        g.pac.dir = Dir::Up;
        let target = g.ghost_target_tile(1, (13, 11), 0);
        assert_eq!(target, (9, 7), "Pinky UP target must be 4 up AND 4 left");
    }

    #[test]
    fn inky_chase_target_doubles_blinky_to_pivot_vector() {
        let mut g = Game::new(UserSettings::default());
        g.is_chase_wave = true;
        g.pac.x = 14.0 * 8.0 + 4.0;
        g.pac.y = 20.0 * 8.0 + 4.0;
        g.pac.dir = Dir::Right;
        // Pivot = (16, 20), Blinky at (12, 16) -> 2*(16,20) - (12,16) = (20, 24)
        let target = g.ghost_target_tile(2, (12, 16), 0);
        assert_eq!(target, (20, 24));
    }

    #[test]
    fn clyde_flees_to_scatter_corner_within_8_tiles() {
        let mut g = Game::new(UserSettings::default());
        g.is_chase_wave = true;
        g.pac.x = 10.0 * 8.0 + 4.0;
        g.pac.y = 20.0 * 8.0 + 4.0;
        // Within 8 tiles -> scatter corner (0, 31)
        g.ghosts[3].x = 12.0 * 8.0 + 4.0;
        g.ghosts[3].y = 20.0 * 8.0 + 4.0;
        assert_eq!(g.ghost_target_tile(3, (13, 11), 0), (0, 31));
        // Farther than 8 tiles -> Pac-Man's tile (10, 20)
        g.ghosts[3].x = 22.0 * 8.0 + 4.0;
        g.ghosts[3].y = 20.0 * 8.0 + 4.0;
        assert_eq!(g.ghost_target_tile(3, (13, 11), 0), (10, 20));
    }

    #[test]
    fn pacman_moves_eats_dots_and_wraps_through_tunnel() {
        let audio = AudioEngine::new_silent();
        let mut fb = Framebuffer::new();
        let mut g = Game::new(UserSettings::default());
        g.start_game(1, 1, &audio);
        // Fast-forward past IntroReady
        let empty = FrameInput::default();
        for _ in 0..270 {
            g.update(&empty, &audio, &mut fb);
        }
        assert_eq!(g.state, ScreenState::Playing);
        let start_dots = g.cur_player().maze.dots_remaining;
        let steer_left = FrameInput {
            steer: Some(Dir::Left),
            ..Default::default()
        };
        for _ in 0..40 {
            g.update(&steer_left, &audio, &mut fb);
        }
        assert!(g.cur_player().maze.dots_remaining < start_dots, "Pac-Man should eat dots");
        assert!(g.cur_player().score > 0, "Eating dots should increase score");

        // Verify horizontal warp tunnel wrap from left edge to right edge on row 14
        g.pac.x = 1.0;
        g.pac.y = TUNNEL_ROW as f32 * 8.0 + 4.0;
        g.pac.dir = Dir::Left;
        g.pac.desired_dir = Some(Dir::Left);
        for _ in 0..5 {
            g.step_pacman(1.0);
        }
        assert!(g.pac.x > 200.0, "Pac-Man should wrap through left tunnel to right side");
    }

    #[test]
    fn ghosts_exit_house_and_render_cleanly() {
        let audio = AudioEngine::new_silent();
        let mut fb = Framebuffer::new();
        let mut g = Game::new(UserSettings::default());
        g.start_game(1, 1, &audio);
        let empty = FrameInput::default();
        for _ in 0..420 {
            g.update(&empty, &audio, &mut fb);
        }
        // Pinky has dot limit 0 so must exit the ghost house shortly after game start
        assert_eq!(g.ghosts[1].mode, GhostMode::Active, "Pinky should exit ghost house immediately");
        g.render(&mut fb);
        assert!(fb.pixels.iter().any(|&p| p == RGB_MAZE_BLUE));
        assert!(fb.pixels.iter().any(|&p| p == RGB_YELLOW));
        assert!(fb.pixels.iter().any(|&p| p == RGB_RED));
    }
}
