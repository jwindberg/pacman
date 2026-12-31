//! Persistent user settings & arcade DIP-switch options for Pac-Man.

#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Easy,
    Normal,
    Hard,
}

impl Difficulty {
    pub fn label(self) -> &'static str {
        match self {
            Difficulty::Easy => "EASY",
            Difficulty::Normal => "NORMAL",
            Difficulty::Hard => "HARD",
        }
    }

    pub fn from_label(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "EASY" => Difficulty::Easy,
            "HARD" => Difficulty::Hard,
            _ => Difficulty::Normal,
        }
    }

    pub fn cycle(self, dir: i32) -> Self {
        const ALL: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard];
        let idx = ALL.iter().position(|&d| d == self).unwrap_or(1) as i32;
        ALL[(idx + dir).rem_euclid(ALL.len() as i32) as usize]
    }

    /// Ghost speed multiplier relative to 1980 Namco arcade baseline.
    pub fn ghost_speed_mult(self) -> f32 {
        match self {
            Difficulty::Easy => 0.85,
            Difficulty::Normal => 1.00,
            Difficulty::Hard => 1.12,
        }
    }

    /// Frightened duration multiplier relative to 1980 Namco arcade baseline.
    pub fn fright_mult(self) -> f32 {
        match self {
            Difficulty::Easy => 1.35,
            Difficulty::Normal => 1.00,
            Difficulty::Hard => 0.70,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BonusLifeDip {
    At10000,
    At15000,
    At20000,
    None,
}

impl BonusLifeDip {
    pub fn label(self) -> &'static str {
        match self {
            BonusLifeDip::At10000 => "10000",
            BonusLifeDip::At15000 => "15000",
            BonusLifeDip::At20000 => "20000",
            BonusLifeDip::None => "NONE",
        }
    }

    pub fn threshold(self) -> Option<u32> {
        match self {
            BonusLifeDip::At10000 => Some(10_000),
            BonusLifeDip::At15000 => Some(15_000),
            BonusLifeDip::At20000 => Some(20_000),
            BonusLifeDip::None => None,
        }
    }

    pub fn from_label(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "15000" => BonusLifeDip::At15000,
            "20000" => BonusLifeDip::At20000,
            "NONE" => BonusLifeDip::None,
            _ => BonusLifeDip::At10000,
        }
    }

    pub fn cycle(self, dir: i32) -> Self {
        const ALL: [BonusLifeDip; 4] = [
            BonusLifeDip::At10000,
            BonusLifeDip::At15000,
            BonusLifeDip::At20000,
            BonusLifeDip::None,
        ];
        let idx = ALL.iter().position(|&b| b == self).unwrap_or(0) as i32;
        ALL[(idx + dir).rem_euclid(ALL.len() as i32) as usize]
    }
}

#[derive(Clone, Debug)]
pub struct UserSettings {
    pub difficulty: Difficulty,
    pub starting_lives: u32,
    pub bonus_life: BonusLifeDip,
    pub scanlines: bool,
    pub fullscreen: bool,
    pub audio_volume: f32,
    pub muted: bool,
    pub music_enabled: bool,
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            difficulty: Difficulty::Normal,
            starting_lives: 3,
            bonus_life: BonusLifeDip::At10000,
            scanlines: true,
            fullscreen: false,
            audio_volume: 0.75,
            muted: false,
            music_enabled: true,
        }
    }
}

impl UserSettings {
    fn config_path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME")?;
        let mut p = PathBuf::from(home);
        p.push(".config");
        p.push("pacman");
        p.push("settings.ini");
        Some(p)
    }

    pub fn load() -> Self {
        let mut s = Self::default();
        let Some(path) = Self::config_path() else {
            return s;
        };
        let Ok(text) = fs::read_to_string(path) else {
            return s;
        };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            match k.trim() {
                "difficulty" => s.difficulty = Difficulty::from_label(v),
                "starting_lives" => {
                    if let Ok(n) = v.trim().parse::<u32>() {
                        s.starting_lives = n.clamp(1, 5);
                    }
                }
                "bonus_life" => s.bonus_life = BonusLifeDip::from_label(v),
                "scanlines" => s.scanlines = v.trim() == "true",
                "fullscreen" => s.fullscreen = v.trim() == "true",
                "audio_volume" => {
                    if let Ok(f) = v.trim().parse::<f32>() {
                        s.audio_volume = f.clamp(0.0, 1.0);
                    }
                }
                "muted" => s.muted = v.trim() == "true",
                "music_enabled" => s.music_enabled = v.trim() == "true",
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let body = format!(
            "difficulty={}\nstarting_lives={}\nbonus_life={}\nscanlines={}\nfullscreen={}\naudio_volume={:.2}\nmuted={}\nmusic_enabled={}\n",
            self.difficulty.label(),
            self.starting_lives,
            self.bonus_life.label(),
            self.scanlines,
            self.fullscreen,
            self.audio_volume,
            self.muted,
            self.music_enabled,
        );
        let _ = fs::write(path, body);
    }
}
