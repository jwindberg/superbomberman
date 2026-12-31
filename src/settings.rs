//! Persistent user settings for Super Bomberman.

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

    pub fn enemy_speed_mult(self) -> f32 {
        match self {
            Difficulty::Easy => 0.80,
            Difficulty::Normal => 1.0,
            Difficulty::Hard => 1.25,
        }
    }

    pub fn starting_lives(self) -> u32 {
        match self {
            Difficulty::Easy => 5,
            Difficulty::Normal => 3,
            Difficulty::Hard => 2,
        }
    }
}

#[derive(Clone, Debug)]
pub struct UserSettings {
    pub difficulty: Difficulty,
    pub scanlines: bool,
    pub muted: bool,
    pub volume: u8, // 0..=100 in steps of 10
    pub battle_wins_target: u32, // 2, 3, or 5
    pub battle_humans: usize, // 1 or 2
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            difficulty: Difficulty::Normal,
            scanlines: true,
            muted: false,
            volume: 80,
            battle_wins_target: 3,
            battle_humans: 1,
        }
    }
}

impl UserSettings {
    fn config_path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME")?;
        let mut p = PathBuf::from(home);
        p.push(".config");
        p.push("superbomberman");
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
                "scanlines" => s.scanlines = v.trim() == "true",
                "muted" => s.muted = v.trim() == "true",
                "volume" => {
                    if let Ok(val) = v.trim().parse::<u8>() {
                        s.volume = val.min(100);
                    }
                }
                "battle_wins_target" => {
                    if let Ok(val) = v.trim().parse::<u32>() {
                        s.battle_wins_target = match val {
                            2 | 3 | 5 => val,
                            _ => 3,
                        };
                    }
                }
                "battle_humans" => {
                    if let Ok(val) = v.trim().parse::<usize>() {
                        s.battle_humans = val.clamp(1, 4);
                    }
                }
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
            "difficulty={}\nscanlines={}\nmuted={}\nvolume={}\nbattle_wins_target={}\nbattle_humans={}\n",
            self.difficulty.label(),
            self.scanlines,
            self.muted,
            self.volume,
            self.battle_wins_target,
            self.battle_humans
        );
        let _ = fs::write(path, body);
    }

    pub fn effective_volume(&self) -> f32 {
        if self.muted {
            0.0
        } else {
            (self.volume as f32 / 100.0).clamp(0.0, 1.0)
        }
    }
}
