//! Persistent high-score table for Super Bomberman Story Mode.

#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct ScoreEntry {
    pub name: String,
    pub score: u32,
    pub stage_label: String,
}

#[derive(Clone, Debug)]
pub struct HighScores {
    pub entries: Vec<ScoreEntry>,
}

impl Default for HighScores {
    fn default() -> Self {
        Self {
            entries: vec![
                ScoreEntry { name: "SHIRO".into(), score: 50000, stage_label: "6-8".into() },
                ScoreEntry { name: "KURO ".into(), score: 35000, stage_label: "5-4".into() },
                ScoreEntry { name: "HUD  ".into(), score: 20000, stage_label: "3-8".into() },
                ScoreEntry { name: "BOMB ".into(), score: 12000, stage_label: "2-5".into() },
                ScoreEntry { name: "SNES ".into(), score: 5000, stage_label: "1-4".into() },
            ],
        }
    }
}

impl HighScores {
    fn path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME")?;
        let mut p = PathBuf::from(home);
        p.push(".config");
        p.push("superbomberman");
        p.push("highscores.txt");
        Some(p)
    }

    pub fn load() -> Self {
        let Some(p) = Self::path() else {
            return Self::default();
        };
        let Ok(text) = fs::read_to_string(p) else {
            return Self::default();
        };
        let mut entries = Vec::new();
        for line in text.lines() {
            let parts: Vec<&str> = line.split('|').collect();
            if parts.len() == 3 {
                if let Ok(score) = parts[1].trim().parse::<u32>() {
                    entries.push(ScoreEntry {
                        name: parts[0].trim().chars().take(5).collect(),
                        score,
                        stage_label: parts[2].trim().to_string(),
                    });
                }
            }
        }
        if entries.is_empty() {
            Self::default()
        } else {
            entries.sort_by(|a, b| b.score.cmp(&a.score));
            entries.truncate(5);
            Self { entries }
        }
    }

    pub fn record(&mut self, name: &str, score: u32, world: usize, stage: usize) {
        if score == 0 {
            return;
        }
        self.entries.push(ScoreEntry {
            name: name.chars().take(5).collect(),
            score,
            stage_label: format!("{}-{}", world, stage),
        });
        self.entries.sort_by(|a, b| b.score.cmp(&a.score));
        self.entries.truncate(5);
        self.save();
    }

    pub fn save(&self) {
        let Some(p) = Self::path() else {
            return;
        };
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut out = String::new();
        for e in &self.entries {
            out.push_str(&format!("{}|{}|{}\n", e.name, e.score, e.stage_label));
        }
        let _ = fs::write(p, out);
    }

    pub fn top_score(&self) -> u32 {
        self.entries.first().map(|e| e.score).unwrap_or(0)
    }
}
