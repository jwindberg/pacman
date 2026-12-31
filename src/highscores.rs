//! Persistent Hall of Fame high score table for Pac-Man.

#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct HighScoreEntry {
    pub initials: String,
    pub score: u32,
    pub level: u32,
}

pub struct HighScores {
    pub entries: Vec<HighScoreEntry>,
}

impl HighScores {
    fn default_entries() -> Vec<HighScoreEntry> {
        vec![
            HighScoreEntry { initials: "NAM".into(), score: 25_000, level: 7 },
            HighScoreEntry { initials: "PAC".into(), score: 18_500, level: 5 },
            HighScoreEntry { initials: "BLK".into(), score: 14_000, level: 4 },
            HighScoreEntry { initials: "PNK".into(), score: 10_000, level: 3 },
            HighScoreEntry { initials: "INK".into(), score: 7_500, level: 3 },
            HighScoreEntry { initials: "CLY".into(), score: 5_000, level: 2 },
            HighScoreEntry { initials: "MDW".into(), score: 3_000, level: 1 },
            HighScoreEntry { initials: "TOR".into(), score: 1_500, level: 1 },
        ]
    }

    fn path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME")?;
        let mut p = PathBuf::from(home);
        p.push(".config");
        p.push("pacman");
        p.push("highscores.txt");
        Some(p)
    }

    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self { entries: Self::default_entries() };
        };
        let Ok(text) = fs::read_to_string(path) else {
            return Self { entries: Self::default_entries() };
        };
        let mut entries = Vec::new();
        for line in text.lines() {
            let parts: Vec<&str> = line.split(',').collect();
            if parts.len() >= 3 {
                if let (Ok(score), Ok(level)) = (parts[1].parse::<u32>(), parts[2].parse::<u32>()) {
                    let initials: String = parts[0]
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '.')
                        .take(3)
                        .collect();
                    entries.push(HighScoreEntry {
                        initials: if initials.is_empty() { "AAA".into() } else { initials },
                        score,
                        level,
                    });
                }
            }
        }
        if entries.is_empty() {
            entries = Self::default_entries();
        }
        entries.sort_by(|a, b| b.score.cmp(&a.score));
        entries.truncate(8);
        Self { entries }
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut out = String::new();
        for e in &self.entries {
            out.push_str(&format!("{},{},{}\n", e.initials, e.score, e.level));
        }
        let _ = fs::write(path, out);
    }

    pub fn qualifies(&self, score: u32) -> bool {
        if score == 0 {
            return false;
        }
        self.entries.len() < 8 || self.entries.last().is_some_and(|e| score > e.score)
    }

    pub fn insert(&mut self, initials: String, score: u32, level: u32) {
        self.entries.push(HighScoreEntry { initials, score, level });
        self.entries.sort_by(|a, b| b.score.cmp(&a.score));
        self.entries.truncate(8);
        self.save();
    }

    pub fn top_score(&self) -> u32 {
        self.entries.first().map_or(25_000, |e| e.score)
    }
}
