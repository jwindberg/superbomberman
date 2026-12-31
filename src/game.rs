//! Super Bomberman (1993 Hudson Soft SNES) complete game engine.
//!
//! Implements:
//! - Story Mode (1P Solo & 2P Co-op) across all 6 Worlds × 8 Stages (48 authentic stages)
//! - Battle Mode (1–2 Humans + CPU AI Bots, 4 Bombermen) across all 12 authentic Battle Zones
//! - Authentic SNES tile shading, soft-block crumble animations, bomb pulsing, directional
//!   cross-flames, chain reactions, kick, punch, remote control, red pierce bombs, wall/bomb
//!   pass, vest, heart, skull curses, exit portal, sudden-death falling blocks, and 6 World Bosses

#![allow(dead_code)]

use crate::assets::{
    BATTLE_ZONE_NAMES, GRID_H, GRID_W, LevelStructure, SHEET_BOMB, SHEET_BOMBERMAN_MINI,
    SHEET_BOMBERMAN_WHITE, SHEET_BONUSES, SHEET_EXPLOSIONS, SHEET_RED_BOMB, SHEET_TITLE_BG,
    SHEET_TITLE_LOGO, SHEET_TRAMPOLINE, SHEET_TUNNEL_OVERLAY, SHEET_WORLD_MAP, StageDef,
    WORLD_NAMES, battle_stage_count, enemy_sheet, load_battle_stage, load_story_stage,
    load_structure, story_stage_count,
};
use crate::audio::{AudioEngine, MusicTrack, Sfx};
use crate::highscores::HighScores;
use crate::input::{InputState, PlayerControls};
use crate::settings::UserSettings;
use crate::video::{
    FIELD_ORIGIN_X, FIELD_ORIGIN_Y, Framebuffer, HUD_H, RGB_BLACK, RGB_CYAN,
    RGB_GOLD, RGB_GREEN, RGB_GREY, RGB_HUD_DARK, RGB_HUD_ORANGE, RGB_ORANGE,
    RGB_PURPLE, RGB_RED, RGB_WHITE, RGB_YELLOW, SCREEN_H, SCREEN_W,
};

const TILE_SOFTBLOCK_SHADED: u8 = 0x02;
const TILE_HARDBLOCK: u8 = 0x04;
const TILE_SOFTBLOCK: u8 = 0x06;
const TILE_EMPTY: u8 = 0x08;
const TILE_EMPTY_SOFT_SHADED: u8 = 0x0A;
const TILE_EMPTY_HARD_SHADED: u8 = 0x0C;

const PLAY_MIN_C: usize = 2;
const PLAY_MAX_C: usize = 14;
const PLAY_MIN_R: usize = 1;
const PLAY_MAX_R: usize = 11;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenState {
    Title,
    BattleSetup,
    StageSelect,
    Options,
    HighScores,
    WorldMap,
    StageIntro,
    Playing,
    Paused,
    StageClear,
    BattleRoundOver,
    BattleChampion,
    GameOver,
    StoryVictory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameMode {
    Story1P,
    Story2P,
    Battle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Down,
    Up,
    Left,
    Right,
}

impl Dir {
    fn delta(self) -> (i32, i32) {
        match self {
            Dir::Down => (0, 1),
            Dir::Up => (0, -1),
            Dir::Left => (-1, 0),
            Dir::Right => (1, 0),
        }
    }

    fn all() -> [Dir; 4] {
        [Dir::Up, Dir::Down, Dir::Left, Dir::Right]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellKind {
    Empty,
    HardBlock,
    SoftBlock,
    Crumbling(u8), // timer 0..24
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    BombUp,
    FireUp,
    RemoteControl,
    SpeedUp,
    Vest,
    ExtraLife,
    BombPass,
    WallPass,
    ExtraTime,
    FullFire,
    RedBombs,
    Kick,
    Punch,
    Onigiri,
    Poison,
    Exit,
    Heart,
}

impl ItemKind {
    fn from_id(id: u8) -> Option<Self> {
        match id {
            1 => Some(ItemKind::BombUp),
            2 => Some(ItemKind::FireUp),
            3 => Some(ItemKind::RemoteControl),
            4 => Some(ItemKind::SpeedUp),
            5 => Some(ItemKind::Vest),
            6 => Some(ItemKind::ExtraLife),
            7 => Some(ItemKind::BombPass),
            8 => Some(ItemKind::WallPass),
            9 => Some(ItemKind::ExtraTime),
            10 => Some(ItemKind::FullFire),
            11 => Some(ItemKind::RedBombs),
            12 => Some(ItemKind::Kick),
            13 => Some(ItemKind::Punch),
            14 => Some(ItemKind::Onigiri),
            15 => Some(ItemKind::Poison),
            16 => Some(ItemKind::Exit),
            17 => Some(ItemKind::Heart),
            _ => None,
        }
    }

    /// Tile coordinates `(col, row_pair)` in `bonuses.png` (16×16 tiles).
    fn bonus_sheet_pos(self) -> (usize, usize) {
        match self {
            ItemKind::BombUp => (0, 0),
            ItemKind::FireUp => (1, 0),
            ItemKind::RedBombs => (2, 0),
            ItemKind::FullFire => (3, 0),
            ItemKind::BombPass => (4, 0),
            ItemKind::Poison => (5, 0),
            ItemKind::Vest => (6, 0),
            ItemKind::RemoteControl => (7, 0),
            ItemKind::WallPass => (0, 2),
            ItemKind::SpeedUp => (1, 2),
            ItemKind::Kick => (2, 2),
            ItemKind::Onigiri => (3, 2),
            ItemKind::Punch => (4, 2),
            ItemKind::Exit => (5, 2),
            ItemKind::ExtraLife => (6, 2),
            ItemKind::ExtraTime => (7, 2),
            ItemKind::Heart => (0, 4),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SkullCurse {
    None,
    Slow,
    Fast,
    AutoBomb,
    NoBomb,
}

#[derive(Clone, Debug)]
struct Player {
    id: usize, // 0=White, 1=Black, 2=Blue, 3=Red
    is_cpu: bool,
    active: bool,
    alive: bool,
    death_timer: u32,
    x: f32,
    y: f32,
    dir: Dir,
    anim_tick: u32,
    moving: bool,

    lives: u32,
    score: u32,
    wins: u32,

    max_bombs: usize,
    fire_range: usize,
    speed: f32,
    has_kick: bool,
    has_punch: bool,
    has_remote: bool,
    has_red_bombs: bool,
    has_bomb_pass: bool,
    has_wall_pass: bool,
    has_heart: bool,
    invuln_timer: u32,

    curse: SkullCurse,
    curse_timer: u32,

    // Pass-through tile for a bomb just placed under this player
    standing_bomb: Option<(usize, usize)>,
    warp_cooldown: u32,
    cpu_dir: Dir,
    cpu_think_timer: u32,
}

impl Player {
    fn new(id: usize, is_cpu: bool, lives: u32) -> Self {
        let (c, r) = spawn_tile_for_player(id);
        Self {
            id,
            is_cpu,
            active: true,
            alive: true,
            death_timer: 0,
            x: c as f32 * 16.0 + 8.0,
            y: r as f32 * 16.0 + 8.0,
            dir: Dir::Down,
            anim_tick: 0,
            moving: false,
            lives,
            score: 0,
            wins: 0,
            max_bombs: 1,
            fire_range: 1,
            speed: 1.35,
            has_kick: false,
            has_punch: false,
            has_remote: false,
            has_red_bombs: false,
            has_bomb_pass: false,
            has_wall_pass: false,
            has_heart: false,
            invuln_timer: 90,
            curse: SkullCurse::None,
            curse_timer: 0,
            standing_bomb: None,
            warp_cooldown: 0,
            cpu_dir: Dir::Right,
            cpu_think_timer: 0,
        }
    }

    fn reset_for_round(&mut self, keep_powerups: bool) {
        let (c, r) = spawn_tile_for_player(self.id);
        self.alive = true;
        self.death_timer = 0;
        self.x = c as f32 * 16.0 + 8.0;
        self.y = r as f32 * 16.0 + 8.0;
        self.dir = Dir::Down;
        self.moving = false;
        self.invuln_timer = 90;
        self.standing_bomb = None;
        self.warp_cooldown = 0;
        self.curse = SkullCurse::None;
        self.curse_timer = 0;
        if !keep_powerups {
            self.max_bombs = 1;
            self.fire_range = 1;
            self.speed = 1.35;
            self.has_kick = false;
            self.has_punch = false;
            self.has_remote = false;
            self.has_red_bombs = false;
            self.has_bomb_pass = false;
            self.has_wall_pass = false;
            self.has_heart = false;
        }
    }

    fn tile(&self) -> (usize, usize) {
        (
            ((self.x / 16.0).floor() as isize).clamp(0, (GRID_W - 1) as isize) as usize,
            ((self.y / 16.0).floor() as isize).clamp(0, (GRID_H - 1) as isize) as usize,
        )
    }
}

fn spawn_tile_for_player(id: usize) -> (usize, usize) {
    match id {
        0 => (PLAY_MIN_C, PLAY_MIN_R),     // Top-left (2, 1)
        1 => (PLAY_MAX_C, PLAY_MAX_R),     // Bottom-right (14, 11)
        2 => (PLAY_MAX_C, PLAY_MIN_R),     // Top-right (14, 1)
        _ => (PLAY_MIN_C, PLAY_MAX_R),     // Bottom-left (2, 11)
    }
}

#[derive(Clone, Debug)]
struct Bomb {
    owner: usize, // 0..3 player, 99 = boss/zone
    x: f32,
    y: f32,
    fuse: u32,
    range: usize,
    red: bool,
    remote: bool,
    slide_dir: Option<Dir>,
    bounce_timer: u32,
    bounce_dx: f32,
    bounce_dy: f32,
}

impl Bomb {
    fn tile(&self) -> (usize, usize) {
        (
            ((self.x / 16.0).floor() as isize).clamp(0, (GRID_W - 1) as isize) as usize,
            ((self.y / 16.0).floor() as isize).clamp(0, (GRID_H - 1) as isize) as usize,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FlameKind {
    Center,
    Horiz,
    Vert,
    TipLeft,
    TipRight,
    TipUp,
    TipDown,
}

#[derive(Clone, Debug)]
struct Flame {
    col: usize,
    row: usize,
    kind: FlameKind,
    timer: u32, // counts down from 24 to 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EnemyBehavior {
    Wander,
    Chaser,
    WallPass,
    BombEater,
    Exploder,
    Boss,
}

#[derive(Clone, Debug)]
struct Enemy {
    enemy_id: u8,
    behavior: EnemyBehavior,
    x: f32,
    y: f32,
    dir: Dir,
    speed: f32,
    hp: i32,
    max_hp: i32,
    hit_flash: u32,
    anim_tick: u32,
    alive: bool,
    death_timer: u32,
    action_cooldown: u32,
    score_value: u32,
}

impl Enemy {
    fn is_boss(&self) -> bool {
        self.behavior == EnemyBehavior::Boss
    }

    fn tile(&self) -> (usize, usize) {
        (
            ((self.x / 16.0).floor() as isize).clamp(0, (GRID_W - 1) as isize) as usize,
            ((self.y / 16.0).floor() as isize).clamp(0, (GRID_H - 1) as isize) as usize,
        )
    }
}

#[derive(Clone, Debug)]
struct FloatingPopup {
    x: f32,
    y: f32,
    text: String,
    color: u32,
    timer: u32,
}

struct Rng(u32);

impl Rng {
    fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }

    fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    fn range(&mut self, max: usize) -> usize {
        if max == 0 {
            0
        } else {
            (self.next_u32() as usize) % max
        }
    }
}

pub struct Game {
    pub screen: ScreenState,
    pub mode: GameMode,
    pub settings: UserSettings,
    pub highscores: HighScores,

    // Menu cursors
    title_cursor: usize,
    title_normal_sub: bool, // Sub-choice under NORMAL GAME: 1P vs 2P
    title_sub_cursor: usize,
    battle_cursor: usize,
    battle_zone_idx: usize,
    stage_select_world: usize, // 0..6
    stage_select_stage: usize, // 0..8
    options_cursor: usize,
    pause_cursor: usize,

    // Story progression
    story_stage_idx: usize, // 0..47
    continues_left: u32,

    // Current stage state
    stage_def: StageDef,
    structure: LevelStructure,
    cells: [[CellKind; GRID_W]; GRID_H],
    hidden_items: [[Option<ItemKind>; GRID_W]; GRID_H],
    revealed_items: [[Option<ItemKind>; GRID_W]; GRID_H],
    exit_pos: Option<(usize, usize)>,
    exit_open: bool,
    exit_blast_cooldown: u32,

    // Entities
    players: Vec<Player>,
    bombs: Vec<Bomb>,
    flames: Vec<Flame>,
    enemies: Vec<Enemy>,
    popups: Vec<FloatingPopup>,

    // Timers & state
    frame: u32,
    state_timer: u32,
    stage_timer_frames: u32, // 60fps countdown
    hurry_up_triggered: bool,
    sudden_death_index: usize,
    sudden_death_timer: u32,
    sudden_death_path: Vec<(usize, usize)>,
    zone_bomb_timer: u32,
    round_winner: Option<usize>, // Some(player_id) or None = Draw
    rng: Rng,
}

impl Game {
    pub fn new(settings: UserSettings) -> Self {
        let highscores = HighScores::load();
        let stage_def = load_story_stage(0);
        let structure = load_structure(stage_def.struct_id);
        let mut g = Self {
            screen: ScreenState::Title,
            mode: GameMode::Story1P,
            settings,
            highscores,
            title_cursor: 0,
            title_normal_sub: false,
            title_sub_cursor: 0,
            battle_cursor: 0,
            battle_zone_idx: 0,
            stage_select_world: 0,
            stage_select_stage: 0,
            options_cursor: 0,
            pause_cursor: 0,
            story_stage_idx: 0,
            continues_left: 3,
            stage_def,
            structure,
            cells: [[CellKind::Empty; GRID_W]; GRID_H],
            hidden_items: [[None; GRID_W]; GRID_H],
            revealed_items: [[None; GRID_W]; GRID_H],
            exit_pos: None,
            exit_open: false,
            exit_blast_cooldown: 0,
            players: Vec::new(),
            bombs: Vec::new(),
            flames: Vec::new(),
            enemies: Vec::new(),
            popups: Vec::new(),
            frame: 0,
            state_timer: 0,
            stage_timer_frames: 180 * 60,
            hurry_up_triggered: false,
            sudden_death_index: 0,
            sudden_death_timer: 0,
            sudden_death_path: build_sudden_death_spiral(),
            zone_bomb_timer: 240,
            round_winner: None,
            rng: Rng::new(0xB0BB_1993),
        };
        g.load_current_stage(false);
        g
    }

    pub fn start_story(&mut self, two_player: bool, start_stage_idx: usize, audio: &AudioEngine) {
        self.mode = if two_player {
            GameMode::Story2P
        } else {
            GameMode::Story1P
        };
        self.story_stage_idx = start_stage_idx.min(story_stage_count().saturating_sub(1));
        self.continues_left = 3;
        let lives = self.settings.difficulty.starting_lives();
        self.players.clear();
        self.players.push(Player::new(0, false, lives));
        if two_player {
            self.players.push(Player::new(1, false, lives));
        }
        self.load_current_stage(false);
        self.screen = ScreenState::WorldMap;
        self.state_timer = 170;
        self.update_music(audio);
        audio.play(Sfx::MenuConfirm);
    }

    pub fn start_battle(&mut self, zone_idx: usize, audio: &AudioEngine) {
        self.mode = GameMode::Battle;
        self.battle_zone_idx = zone_idx % battle_stage_count();
        self.players.clear();
        let humans = self.settings.battle_humans.clamp(1, 4);
        for id in 0..4 {
            let is_cpu = id >= humans;
            self.players.push(Player::new(id, is_cpu, 1));
        }
        self.load_current_stage(false);
        self.screen = ScreenState::StageIntro;
        self.state_timer = 100;
        audio.set_music(MusicTrack::None);
        audio.play(Sfx::MenuConfirm);
    }

    /// Force direct gameplay entry (used by CLI `--stage` / `--battle` / `--screenshot`).
    pub fn enter_playing_immediately(&mut self, audio: &AudioEngine) {
        self.screen = ScreenState::Playing;
        self.state_timer = 0;
        self.update_music(audio);
    }

    pub fn open_options(&mut self) {
        self.screen = ScreenState::Options;
        self.options_cursor = 0;
    }

    pub fn open_battle_setup(&mut self) {
        self.screen = ScreenState::BattleSetup;
        self.battle_cursor = 0;
    }

    pub fn open_world_map(&mut self, stage_idx: usize) {
        self.story_stage_idx = stage_idx.min(story_stage_count().saturating_sub(1));
        self.screen = ScreenState::WorldMap;
        self.state_timer = 170;
    }

    fn update_music(&self, audio: &AudioEngine) {
        let track = match self.screen {
            ScreenState::Title
            | ScreenState::StageSelect
            | ScreenState::Options
            | ScreenState::HighScores => MusicTrack::Title,
            ScreenState::BattleSetup => MusicTrack::BattleMenu,
            ScreenState::WorldMap => MusicTrack::WorldMap,
            ScreenState::Playing => match self.mode {
                GameMode::Battle => MusicTrack::Battle,
                _ => {
                    let world = self.story_stage_idx / 8;
                    if self.enemies.iter().any(|e| e.alive && e.is_boss()) {
                        MusicTrack::for_boss(world)
                    } else {
                        MusicTrack::for_world(world)
                    }
                }
            },
            ScreenState::StageClear => MusicTrack::StageClear,
            ScreenState::BattleRoundOver => {
                if self.round_winner.is_some() {
                    MusicTrack::StageClear
                } else {
                    MusicTrack::Draw
                }
            }
            ScreenState::BattleChampion | ScreenState::StoryVictory => MusicTrack::Victory,
            ScreenState::GameOver => MusicTrack::GameOver,
            _ => MusicTrack::None,
        };
        audio.set_music(track);
    }

    fn load_current_stage(&mut self, keep_powerups: bool) {
        self.stage_def = match self.mode {
            GameMode::Battle => load_battle_stage(self.battle_zone_idx),
            _ => load_story_stage(self.story_stage_idx),
        };
        self.structure = load_structure(self.stage_def.struct_id);
        self.cells = [[CellKind::Empty; GRID_W]; GRID_H];
        self.hidden_items = [[None; GRID_W]; GRID_H];
        self.revealed_items = [[None; GRID_W]; GRID_H];
        self.bombs.clear();
        self.flames.clear();
        self.enemies.clear();
        self.popups.clear();
        self.exit_pos = None;
        self.exit_open = false;
        self.exit_blast_cooldown = 0;
        self.hurry_up_triggered = false;
        self.sudden_death_index = 0;
        self.sudden_death_timer = 0;
        self.zone_bomb_timer = 240;
        self.stage_timer_frames = if self.mode == GameMode::Battle {
            150 * 60
        } else {
            180 * 60
        };

        // Initialize hard blocks from authentic level structure
        for r in 0..GRID_H {
            for c in 0..GRID_W {
                if self.structure.solid[r][c] {
                    self.cells[r][c] = CellKind::HardBlock;
                }
            }
        }

        // Collect all open interior candidate cells, excluding safe spawn pockets
        let mut candidates = Vec::new();
        for r in PLAY_MIN_R..=PLAY_MAX_R {
            for c in PLAY_MIN_C..=PLAY_MAX_C {
                if self.cells[r][c] != CellKind::Empty {
                    continue;
                }
                if self.is_spawn_safe_zone(c, r) {
                    continue;
                }
                candidates.push((c, r));
            }
        }

        // Deterministic shuffle per stage
        let seed = 0x51A7_0001u32
            .wrapping_add((self.story_stage_idx as u32) * 7919)
            .wrapping_add((self.battle_zone_idx as u32) * 3571)
            .wrapping_add(self.frame);
        self.rng = Rng::new(seed);
        for i in (1..candidates.len()).rev() {
            let j = self.rng.range(i + 1);
            candidates.swap(i, j);
        }

        // Place authentic Story Mode extra hard blocks (from stages/world*.asm) on non-pillar tiles
        let mut cursor = 0usize;
        if self.mode != GameMode::Battle && self.stage_def.extra_hard_blocks > 0 {
            let mut placed_hard = 0usize;
            while cursor < candidates.len() && placed_hard < self.stage_def.extra_hard_blocks {
                let (c, r) = candidates[cursor];
                cursor += 1;
                // Keep outer perimeter lanes open so players can never be walled off
                if c > PLAY_MIN_C && c < PLAY_MAX_C && r > PLAY_MIN_R && r < PLAY_MAX_R {
                    self.cells[r][c] = CellKind::HardBlock;
                    placed_hard += 1;
                }
            }
        }

        // Place soft blocks
        let remaining = &candidates[cursor..];
        let soft_target = self.stage_def.soft_blocks.min(remaining.len().saturating_sub(14));
        let mut soft_coords = Vec::new();
        for &(c, r) in remaining.iter().take(soft_target) {
            self.cells[r][c] = CellKind::SoftBlock;
            soft_coords.push((c, r));
        }

        // Place hidden items under soft blocks
        let mut item_slot = 0usize;
        if self.mode != GameMode::Battle && !soft_coords.is_empty() {
            // Place Exit Portal under first soft block (except boss stages where exit opens automatically)
            let is_boss_stage = self.stage_def.enemies.iter().any(|&id| id >= 30);
            if !is_boss_stage {
                let (ec, er) = soft_coords[0];
                self.hidden_items[er][ec] = Some(ItemKind::Exit);
                self.exit_pos = Some((ec, er));
                item_slot = 1;
            }
        }

        for &item_id in &self.stage_def.items {
            if item_slot >= soft_coords.len() {
                break;
            }
            if let Some(kind) = ItemKind::from_id(item_id) {
                let (ic, ir) = soft_coords[item_slot];
                self.hidden_items[ir][ic] = Some(kind);
                item_slot += 1;
            }
        }

        // Reset players
        for p in &mut self.players {
            p.reset_for_round(keep_powerups && self.mode != GameMode::Battle);
            // Power Zone starts everyone juiced up!
            if self.mode == GameMode::Battle && self.battle_zone_idx == 9 {
                p.max_bombs = 4;
                p.fire_range = 4;
                p.speed = 1.7;
                p.has_kick = true;
            }
            // Speed Zone starts everyone fast!
            if self.mode == GameMode::Battle && self.battle_zone_idx == 11 {
                p.speed = 1.85;
            }
        }

        // Spawn story enemies strictly on guaranteed CellKind::Empty tiles!
        if self.mode != GameMode::Battle {
            let mut open_for_enemies: Vec<(usize, usize)> = Vec::new();
            for r in PLAY_MIN_R..=PLAY_MAX_R {
                for c in PLAY_MIN_C..=PLAY_MAX_C {
                    if self.cells[r][c] != CellKind::Empty {
                        continue;
                    }
                    // Keep enemies at least 4 tiles away from player 1 spawn
                    if (c as i32 - PLAY_MIN_C as i32).abs() + (r as i32 - PLAY_MIN_R as i32).abs() >= 4 {
                        open_for_enemies.push((c, r));
                    }
                }
            }
            // Shuffle open enemy spawn tiles
            for i in (1..open_for_enemies.len()).rev() {
                let j = self.rng.range(i + 1);
                open_for_enemies.swap(i, j);
            }
            if open_for_enemies.is_empty() {
                // Guarantee at least one open tile if stage was packed full
                self.cells[PLAY_MAX_R][PLAY_MAX_C] = CellKind::Empty;
                open_for_enemies.push((PLAY_MAX_C, PLAY_MAX_R));
            }
            let diff_mult = self.settings.difficulty.enemy_speed_mult();
            for (idx, &eid) in self.stage_def.enemies.clone().iter().enumerate() {
                let (ec, er) = if eid >= 30 {
                    // Bosses spawn in the center of the arena (ensure tile is empty)
                    self.cells[6][8] = CellKind::Empty;
                    (8, 6)
                } else {
                    open_for_enemies[idx % open_for_enemies.len()]
                };
                let enemy = self.make_enemy(eid, ec, er, diff_mult);
                self.enemies.push(enemy);
            }
        }
    }

    fn is_spawn_safe_zone(&self, c: usize, r: usize) -> bool {
        let count = if self.mode == GameMode::Battle {
            4
        } else {
            self.players.len().max(1)
        };
        for id in 0..count {
            let (sc, sr) = spawn_tile_for_player(id);
            let dist = (c as i32 - sc as i32).abs() + (r as i32 - sr as i32).abs();
            if dist <= 1 {
                return true;
            }
        }
        // Keep center clear on boss stages
        if self.mode != GameMode::Battle && self.stage_def.enemies.iter().any(|&id| id >= 30) {
            if (c as i32 - 8).abs() <= 2 && (r as i32 - 6).abs() <= 2 {
                return true;
            }
        }
        false
    }

    fn make_enemy(&mut self, enemy_id: u8, col: usize, row: usize, diff_mult: f32) -> Enemy {
        let (behavior, base_speed, hp, score) = match enemy_id {
            1 => (EnemyBehavior::Wander, 0.58, 1, 100),     // Propene
            2 => (EnemyBehavior::Chaser, 0.72, 1, 200),     // Denkyun
            3 => (EnemyBehavior::Wander, 0.78, 1, 150),     // Starnuts
            4 => (EnemyBehavior::Exploder, 0.68, 1, 300),   // Bakuda
            5 => (EnemyBehavior::BombEater, 0.80, 1, 400),  // Pakupa
            6 => (EnemyBehavior::Chaser, 0.85, 2, 400),     // Senshiyan
            7 => (EnemyBehavior::Wander, 0.70, 1, 200),     // Cuppen
            8 => (EnemyBehavior::Chaser, 0.76, 1, 250),     // Douken
            9 => (EnemyBehavior::WallPass, 0.72, 1, 350),   // Banen
            10 => (EnemyBehavior::Chaser, 0.82, 2, 400),    // Metal U
            11 => (EnemyBehavior::WallPass, 0.84, 1, 450),  // Kierun
            17 => (EnemyBehavior::Chaser, 0.90, 2, 500),    // Yoroisu
            30 => (EnemyBehavior::Boss, 0.70, 6, 3000),     // Bigaron (W1 Boss)
            31 => (EnemyBehavior::Boss, 0.85, 7, 4000),     // Clown Mask (W2 Boss)
            32 => (EnemyBehavior::Boss, 0.80, 8, 5000),     // Crane (W3 Boss)
            33 => (EnemyBehavior::Boss, 0.95, 8, 6000),     // Spiderer (W4 Boss)
            34 => (EnemyBehavior::Boss, 1.05, 6, 5000),     // Mecha Bomberman (W5)
            35 => (EnemyBehavior::Boss, 0.95, 10, 10000),   // Carat Diamond (W6 Final Boss)
            _ => (EnemyBehavior::Chaser, 0.78, 1, 300),
        };
        let dirs = Dir::all();
        let dir = dirs[self.rng.range(4)];
        Enemy {
            enemy_id,
            behavior,
            x: col as f32 * 16.0 + 8.0,
            y: row as f32 * 16.0 + 8.0,
            dir,
            speed: base_speed * diff_mult,
            hp,
            max_hp: hp,
            hit_flash: 0,
            anim_tick: 0,
            alive: true,
            death_timer: 0,
            action_cooldown: 90,
            score_value: score,
        }
    }

    pub fn update(
        &mut self,
        input: &InputState,
        controls: [PlayerControls; 4],
        audio: &AudioEngine,
    ) {
        self.frame = self.frame.wrapping_add(1);

        match self.screen {
            ScreenState::Title => self.update_title(input, audio),
            ScreenState::BattleSetup => self.update_battle_setup(input, audio),
            ScreenState::StageSelect => self.update_stage_select(input, audio),
            ScreenState::Options => self.update_options(input, audio),
            ScreenState::HighScores => {
                if input.ui_confirm || input.ui_back {
                    audio.play(Sfx::MenuConfirm);
                    self.screen = ScreenState::Title;
                }
            }
            ScreenState::WorldMap => {
                if self.state_timer > 0 {
                    self.state_timer -= 1;
                }
                if self.state_timer == 0 || input.ui_confirm {
                    self.screen = ScreenState::StageIntro;
                    self.state_timer = 75;
                    audio.set_music(MusicTrack::None);
                    if input.ui_confirm {
                        audio.play(Sfx::MenuConfirm);
                    }
                }
            }
            ScreenState::StageIntro => {
                if self.state_timer > 0 {
                    self.state_timer -= 1;
                }
                if self.state_timer == 0 || input.ui_confirm {
                    self.screen = ScreenState::Playing;
                    self.update_music(audio);
                }
            }
            ScreenState::Playing => self.update_playing(input, controls, audio),
            ScreenState::Paused => self.update_paused(input, audio),
            ScreenState::StageClear => {
                if self.state_timer > 0 {
                    self.state_timer -= 1;
                }
                if self.state_timer == 0 || (self.state_timer < 120 && input.ui_confirm) {
                    if self.story_stage_idx + 1 >= story_stage_count() {
                        self.record_story_highscore();
                        self.screen = ScreenState::StoryVictory;
                        self.update_music(audio);
                    } else {
                        self.story_stage_idx += 1;
                        self.load_current_stage(true);
                        self.screen = ScreenState::WorldMap;
                        self.state_timer = 150;
                        self.update_music(audio);
                    }
                }
            }
            ScreenState::BattleRoundOver => {
                if self.state_timer > 0 {
                    self.state_timer -= 1;
                }
                if self.state_timer == 0 || (self.state_timer < 120 && input.ui_confirm) {
                    let target = self.settings.battle_wins_target;
                    if self.players.iter().any(|p| p.wins >= target) {
                        self.screen = ScreenState::BattleChampion;
                        self.update_music(audio);
                    } else {
                        self.load_current_stage(false);
                        self.screen = ScreenState::StageIntro;
                        self.state_timer = 90;
                    }
                }
            }
            ScreenState::BattleChampion | ScreenState::StoryVictory => {
                if input.ui_confirm || input.ui_back {
                    audio.play(Sfx::MenuConfirm);
                    self.screen = ScreenState::Title;
                    self.update_music(audio);
                }
            }
            ScreenState::GameOver => {
                if input.ui_confirm {
                    if self.continues_left > 0 {
                        self.continues_left -= 1;
                        let lives = self.settings.difficulty.starting_lives();
                        for p in &mut self.players {
                            p.lives = lives;
                            p.score = 0;
                        }
                        self.load_current_stage(false);
                        self.screen = ScreenState::StageIntro;
                        self.state_timer = 100;
                        audio.play(Sfx::MenuConfirm);
                    } else {
                        self.screen = ScreenState::Title;
                        self.update_music(audio);
                    }
                } else if input.ui_back {
                    self.screen = ScreenState::Title;
                    self.update_music(audio);
                }
            }
        }
    }

    fn update_title(&mut self, input: &InputState, audio: &AudioEngine) {
        self.update_music(audio);
        if self.title_normal_sub {
            if input.ui_up || input.ui_down || input.ui_left || input.ui_right {
                self.title_sub_cursor = 1 - self.title_sub_cursor;
                audio.play(Sfx::MenuSelect);
            }
            if input.ui_back {
                self.title_normal_sub = false;
                audio.play(Sfx::MenuSelect);
            } else if input.ui_confirm {
                let two_p = self.title_sub_cursor == 1;
                self.title_normal_sub = false;
                self.start_story(two_p, 0, audio);
            }
            return;
        }

        const ITEMS: usize = 4;
        if input.ui_up {
            self.title_cursor = (self.title_cursor + ITEMS - 1) % ITEMS;
            audio.play(Sfx::MenuSelect);
        }
        if input.ui_down {
            self.title_cursor = (self.title_cursor + 1) % ITEMS;
            audio.play(Sfx::MenuSelect);
        }
        if input.ui_confirm {
            match self.title_cursor {
                0 => {
                    self.title_normal_sub = true;
                    self.title_sub_cursor = 0;
                    audio.play(Sfx::MenuConfirm);
                }
                1 => {
                    audio.play(Sfx::MenuConfirm);
                    self.screen = ScreenState::BattleSetup;
                    self.battle_cursor = 0;
                    self.update_music(audio);
                }
                2 => {
                    audio.play(Sfx::MenuConfirm);
                    self.screen = ScreenState::StageSelect;
                }
                3 => {
                    audio.play(Sfx::MenuConfirm);
                    self.screen = ScreenState::Options;
                    self.options_cursor = 0;
                }
                _ => {}
            }
        }
    }

    fn update_battle_setup(&mut self, input: &InputState, audio: &AudioEngine) {
        const ROWS: usize = 4;
        if input.ui_up {
            self.battle_cursor = (self.battle_cursor + ROWS - 1) % ROWS;
            audio.play(Sfx::MenuSelect);
        }
        if input.ui_down {
            self.battle_cursor = (self.battle_cursor + 1) % ROWS;
            audio.play(Sfx::MenuSelect);
        }
        let dir: i32 = if input.ui_right {
            1
        } else if input.ui_left {
            -1
        } else {
            0
        };
        if dir != 0 {
            audio.play(Sfx::MenuSelect);
            match self.battle_cursor {
                0 => {
                    let n = battle_stage_count() as i32;
                    self.battle_zone_idx = (self.battle_zone_idx as i32 + dir).rem_euclid(n) as usize;
                }
                1 => {
                    let h = ((self.settings.battle_humans as i32 - 1 + dir).rem_euclid(4) + 1) as usize;
                    self.settings.battle_humans = h;
                    self.settings.save();
                }
                2 => {
                    self.settings.battle_wins_target = match (self.settings.battle_wins_target, dir > 0) {
                        (2, true) => 3,
                        (3, true) => 5,
                        (5, true) => 2,
                        (2, false) => 5,
                        (3, false) => 2,
                        _ => 3,
                    };
                    self.settings.save();
                }
                _ => {}
            }
        }
        if input.ui_confirm {
            self.start_battle(self.battle_zone_idx, audio);
        } else if input.ui_back {
            audio.play(Sfx::MenuSelect);
            self.screen = ScreenState::Title;
            self.update_music(audio);
        }
    }

    fn update_stage_select(&mut self, input: &InputState, audio: &AudioEngine) {
        if input.ui_up {
            self.stage_select_world = (self.stage_select_world + 5) % 6;
            audio.play(Sfx::MenuSelect);
        }
        if input.ui_down {
            self.stage_select_world = (self.stage_select_world + 1) % 6;
            audio.play(Sfx::MenuSelect);
        }
        if input.ui_left {
            self.stage_select_stage = (self.stage_select_stage + 7) % 8;
            audio.play(Sfx::MenuSelect);
        }
        if input.ui_right {
            self.stage_select_stage = (self.stage_select_stage + 1) % 8;
            audio.play(Sfx::MenuSelect);
        }
        if input.ui_confirm {
            let idx = self.stage_select_world * 8 + self.stage_select_stage;
            self.start_story(false, idx, audio);
        } else if input.ui_back {
            audio.play(Sfx::MenuSelect);
            self.screen = ScreenState::Title;
        }
    }

    fn update_options(&mut self, input: &InputState, audio: &AudioEngine) {
        const ROWS: usize = 6;
        if input.ui_up {
            self.options_cursor = (self.options_cursor + ROWS - 1) % ROWS;
            audio.play(Sfx::MenuSelect);
        }
        if input.ui_down {
            self.options_cursor = (self.options_cursor + 1) % ROWS;
            audio.play(Sfx::MenuSelect);
        }
        let dir: i32 = if input.ui_right {
            1
        } else if input.ui_left {
            -1
        } else {
            0
        };
        if dir != 0 || (input.ui_confirm && self.options_cursor < 5) {
            let step = if dir == 0 { 1 } else { dir };
            audio.play(Sfx::MenuSelect);
            match self.options_cursor {
                0 => self.settings.difficulty = self.settings.difficulty.cycle(step),
                1 => self.settings.scanlines = !self.settings.scanlines,
                2 => {
                    let v = (self.settings.volume as i32 + step * 10).clamp(0, 100) as u8;
                    self.settings.volume = v;
                    audio.set_volume(self.settings.effective_volume());
                }
                3 => {
                    self.settings.muted = !self.settings.muted;
                    audio.set_volume(self.settings.effective_volume());
                }
                4 => {
                    self.settings.battle_wins_target = match self.settings.battle_wins_target {
                        2 => 3,
                        3 => 5,
                        _ => 2,
                    };
                }
                _ => {}
            }
            self.settings.save();
        }
        if input.ui_back || (input.ui_confirm && self.options_cursor == 5) {
            audio.play(Sfx::MenuConfirm);
            self.screen = ScreenState::Title;
        }
    }

    fn update_paused(&mut self, input: &InputState, audio: &AudioEngine) {
        if input.pause_pressed || input.ui_back {
            self.screen = ScreenState::Playing;
            audio.play(Sfx::Pause);
            return;
        }
        if input.ui_up {
            self.pause_cursor = (self.pause_cursor + 2) % 3;
            audio.play(Sfx::MenuSelect);
        }
        if input.ui_down {
            self.pause_cursor = (self.pause_cursor + 1) % 3;
            audio.play(Sfx::MenuSelect);
        }
        if input.ui_confirm {
            audio.play(Sfx::MenuConfirm);
            match self.pause_cursor {
                0 => self.screen = ScreenState::Playing,
                1 => {
                    self.load_current_stage(false);
                    self.screen = ScreenState::StageIntro;
                    self.state_timer = 80;
                }
                _ => {
                    self.screen = ScreenState::Title;
                    self.update_music(audio);
                }
            }
        }
    }

    fn update_playing(
        &mut self,
        input: &InputState,
        controls: [PlayerControls; 4],
        audio: &AudioEngine,
    ) {
        if input.pause_pressed {
            self.screen = ScreenState::Paused;
            self.pause_cursor = 0;
            audio.play(Sfx::Pause);
            return;
        }

        // Stage timer & Hurry Up / Sudden Death
        if self.stage_timer_frames > 0 {
            self.stage_timer_frames -= 1;
            if self.stage_timer_frames == 60 * 60 && !self.hurry_up_triggered {
                self.hurry_up_triggered = true;
                audio.play(Sfx::HurryUp);
                self.popups.push(FloatingPopup {
                    x: 128.0,
                    y: 96.0,
                    text: "HURRY UP!".into(),
                    color: RGB_RED,
                    timer: 90,
                });
            }
            if self.mode == GameMode::Battle && self.stage_timer_frames < 60 * 60 {
                self.update_sudden_death(audio);
            }
        } else if self.mode != GameMode::Battle {
            // Story mode time-up: spawn fast enemies or hurt players
            if self.frame % 180 == 0 && self.enemies.len() < 10 {
                let e = self.make_enemy(17, PLAY_MAX_C, PLAY_MAX_R, 1.35);
                self.enemies.push(e);
                audio.play(Sfx::HurryUp);
            }
        } else {
            // Battle mode time-up -> Draw
            self.round_winner = None;
            self.screen = ScreenState::BattleRoundOver;
            self.state_timer = 160;
            return;
        }

        // Bomb Zone special: random bombs drop from sky
        if self.mode == GameMode::Battle && self.battle_zone_idx == 2 {
            if self.zone_bomb_timer > 0 {
                self.zone_bomb_timer -= 1;
            } else {
                self.zone_bomb_timer = 180;
                let c = PLAY_MIN_C + self.rng.range(PLAY_MAX_C - PLAY_MIN_C + 1);
                let r = PLAY_MIN_R + self.rng.range(PLAY_MAX_R - PLAY_MIN_R + 1);
                if self.cells[r][c] == CellKind::Empty && !self.has_bomb_at(c, r) {
                    self.bombs.push(Bomb {
                        owner: 99,
                        x: c as f32 * 16.0 + 8.0,
                        y: r as f32 * 16.0 + 8.0,
                        fuse: 140,
                        range: 2,
                        red: false,
                        remote: false,
                        slide_dir: None,
                        bounce_timer: 0,
                        bounce_dx: 0.0,
                        bounce_dy: 0.0,
                    });
                    audio.play(Sfx::BombPlace);
                }
            }
        }

        // Update crumbling soft blocks
        for r in 0..GRID_H {
            for c in 0..GRID_W {
                if let CellKind::Crumbling(t) = self.cells[r][c] {
                    if t + 1 >= 24 {
                        self.cells[r][c] = CellKind::Empty;
                        if let Some(item) = self.hidden_items[r][c].take() {
                            self.revealed_items[r][c] = Some(item);
                        }
                    } else {
                        self.cells[r][c] = CellKind::Crumbling(t + 1);
                    }
                }
            }
        }

        if self.exit_blast_cooldown > 0 {
            self.exit_blast_cooldown -= 1;
        }

        // Compute danger map for CPU bots
        let danger = if self.mode == GameMode::Battle {
            self.compute_danger_map()
        } else {
            [[false; GRID_W]; GRID_H]
        };

        // Update players
        let num_players = self.players.len();
        for idx in 0..num_players {
            let ctrl = if !self.players[idx].is_cpu {
                controls[idx.min(3)]
            } else {
                self.compute_cpu_controls(idx, &danger)
            };
            self.update_player(idx, ctrl, audio);
        }

        // Update bombs & explosions
        self.update_bombs(audio);
        self.update_flames();

        // Update enemies & bosses
        self.update_enemies(audio);

        // Check flame & enemy collisions against players
        self.check_player_hazards(audio);

        // Update floating score/item popups
        for pop in &mut self.popups {
            pop.y -= 0.35;
            pop.timer = pop.timer.saturating_sub(1);
        }
        self.popups.retain(|p| p.timer > 0);

        // Check win / loss conditions
        self.check_round_end(audio);
    }

    fn update_sudden_death(&mut self, audio: &AudioEngine) {
        self.sudden_death_timer += 1;
        if self.sudden_death_timer >= 18 && self.sudden_death_index < self.sudden_death_path.len() {
            self.sudden_death_timer = 0;
            let (c, r) = self.sudden_death_path[self.sudden_death_index];
            self.sudden_death_index += 1;
            self.cells[r][c] = CellKind::HardBlock;
            self.revealed_items[r][c] = None;
            self.bombs.retain(|b| b.tile() != (c, r));
            audio.play(Sfx::SuddenDeathBlock);
            for p in &mut self.players {
                if p.alive && p.tile() == (c, r) {
                    p.alive = false;
                    p.death_timer = 45;
                    audio.play(Sfx::PlayerDie);
                }
            }
        }
    }

    fn update_player(&mut self, idx: usize, ctrl: PlayerControls, audio: &AudioEngine) {
        if !self.players[idx].alive {
            if self.players[idx].death_timer > 0 {
                self.players[idx].death_timer -= 1;
            }
            return;
        }

        if self.players[idx].invuln_timer > 0 {
            self.players[idx].invuln_timer -= 1;
        }
        if self.players[idx].warp_cooldown > 0 {
            self.players[idx].warp_cooldown -= 1;
        }
        if self.players[idx].curse_timer > 0 {
            self.players[idx].curse_timer -= 1;
            if self.players[idx].curse_timer == 0 {
                self.players[idx].curse = SkullCurse::None;
            }
        }

        let curse = self.players[idx].curse;
        let speed_mult = match curse {
            SkullCurse::Slow => 0.5,
            SkullCurse::Fast => 1.55,
            _ => 1.0,
        };
        let spd = self.players[idx].speed * speed_mult;

        let mut dx = 0.0f32;
        let mut dy = 0.0f32;
        if ctrl.left {
            dx -= 1.0;
        }
        if ctrl.right {
            dx += 1.0;
        }
        if ctrl.up {
            dy -= 1.0;
        }
        if ctrl.down {
            dy += 1.0;
        }

        // Belt Zone authentic conveyor push driven directly by structure.tile_id[r][c]
        // (0x48 = Up, 0x4A = Right, 0x4C = Down, 0x4E = Left from belt_zone_level_structure.def)
        if self.mode == GameMode::Battle && self.battle_zone_idx == 4 {
            let (pc, pr) = self.players[idx].tile();
            match self.structure.tile_id[pr][pc] {
                0x48 => dy -= 0.55,
                0x4A => dx += 0.55,
                0x4C => dy += 0.55,
                0x4E => dx -= 0.55,
                _ => {}
            }
        }

        self.players[idx].moving = dx != 0.0 || dy != 0.0;
        if self.players[idx].moving {
            self.players[idx].anim_tick = self.players[idx].anim_tick.wrapping_add(1);
            // Handle simultaneous/diagonal input gracefully: try both axes independently so
            // holding Right+Down smoothly turns into an open corridor instead of jamming!
            if dx != 0.0 && dy != 0.0 {
                let prev_x = self.players[idx].x;
                let prev_y = self.players[idx].y;
                self.players[idx].dir = if dx < 0.0 { Dir::Left } else { Dir::Right };
                self.move_player_with_corner_slide(idx, dx * spd, 0.0, audio);
                let moved_x = (self.players[idx].x - prev_x).abs() > 0.05;
                if !moved_x {
                    self.players[idx].dir = if dy < 0.0 { Dir::Up } else { Dir::Down };
                    self.move_player_with_corner_slide(idx, 0.0, dy * spd, audio);
                } else {
                    // Also allow smooth vertical slide if open
                    let _ = prev_y;
                }
            } else {
                if dx < 0.0 {
                    self.players[idx].dir = Dir::Left;
                } else if dx > 0.0 {
                    self.players[idx].dir = Dir::Right;
                } else if dy < 0.0 {
                    self.players[idx].dir = Dir::Up;
                } else if dy > 0.0 {
                    self.players[idx].dir = Dir::Down;
                }
                self.move_player_with_corner_slide(idx, dx * spd, dy * spd, audio);
            }
        }

        // Clear standing_bomb ONLY once the player's entire bounding box has left the bomb tile
        if let Some((bc, br)) = self.players[idx].standing_bomb {
            let half = 5.5;
            let px = self.players[idx].x;
            let py = self.players[idx].y;
            let bx0 = bc as f32 * 16.0;
            let by0 = br as f32 * 16.0;
            let overlaps = px + half > bx0
                && px - half < bx0 + 16.0
                && py + half > by0
                && py - half < by0 + 16.0;
            if !overlaps {
                self.players[idx].standing_bomb = None;
            }
        }

        // Warp Zone authentic teleporters driven directly by structure.tile_id[r][c] == 0x26
        // (from warp_zone_level_structure.def: (4,3), (12,3), (8,6), (4,9), (12,9))
        if self.mode == GameMode::Battle && self.battle_zone_idx == 10 && self.players[idx].warp_cooldown == 0 {
            let pt = self.players[idx].tile();
            if self.structure.tile_id[pt.1][pt.0] == 0x26 {
                let mut pads = Vec::new();
                for r in PLAY_MIN_R..=PLAY_MAX_R {
                    for c in PLAY_MIN_C..=PLAY_MAX_C {
                        if self.structure.tile_id[r][c] == 0x26 && (c, r) != pt {
                            pads.push((c, r));
                        }
                    }
                }
                if !pads.is_empty() {
                    let dest = pads[self.rng.range(pads.len())];
                    self.players[idx].x = dest.0 as f32 * 16.0 + 8.0;
                    self.players[idx].y = dest.1 as f32 * 16.0 + 8.0;
                    self.players[idx].warp_cooldown = 75;
                    audio.play(Sfx::Warp);
                }
            }
        }

        // Jump Zone trampolines: bounce 2 tiles in facing direction over obstacles!
        if self.mode == GameMode::Battle && self.battle_zone_idx == 3 && self.players[idx].warp_cooldown == 0 {
            let pads = [(5usize, 3usize), (11, 3), (5, 9), (11, 9)];
            let pt = self.players[idx].tile();
            if pads.contains(&pt) {
                let (ddx, ddy) = self.players[idx].dir.delta();
                let tc = (pt.0 as i32 + ddx * 2).clamp(PLAY_MIN_C as i32, PLAY_MAX_C as i32) as usize;
                let tr = (pt.1 as i32 + ddy * 2).clamp(PLAY_MIN_R as i32, PLAY_MAX_R as i32) as usize;
                if self.cells[tr][tc] == CellKind::Empty {
                    self.players[idx].x = tc as f32 * 16.0 + 8.0;
                    self.players[idx].y = tr as f32 * 16.0 + 8.0;
                    self.players[idx].warp_cooldown = 35;
                    audio.play(Sfx::Trampoline);
                }
            }
        }

        // Pick up revealed items
        let (pc, pr) = self.players[idx].tile();
        if let Some(item) = self.revealed_items[pr][pc] {
            if item == ItemKind::Exit {
                if self.exit_open && self.mode != GameMode::Battle {
                    self.complete_story_stage(audio);
                    return;
                }
            } else {
                self.revealed_items[pr][pc] = None;
                self.apply_item(idx, item, audio);
            }
        }

        // Bomb placement (or auto-bomb skull curse)
        let want_bomb = ctrl.bomb_pressed || (curse == SkullCurse::AutoBomb && self.frame % 15 == 0);
        if want_bomb && curse != SkullCurse::NoBomb {
            self.try_place_bomb(idx, audio);
        }

        // Action button: Remote detonate, Punch bomb, or stop kicked bomb
        if ctrl.action_pressed {
            let mut did_action = false;
            // 1. Stop any sliding bomb owned by this player
            for b in &mut self.bombs {
                if b.owner == idx && b.slide_dir.is_some() {
                    b.slide_dir = None;
                    let (bc, br) = b.tile();
                    b.x = bc as f32 * 16.0 + 8.0;
                    b.y = br as f32 * 16.0 + 8.0;
                    did_action = true;
                }
            }
            // 2. Remote control detonate oldest remote bomb
            if !did_action && self.players[idx].has_remote {
                if let Some(bi) = self.bombs.iter().position(|b| b.owner == idx && b.remote) {
                    self.bombs[bi].fuse = 1;
                    self.bombs[bi].remote = false;
                    did_action = true;
                }
            }
            // 3. Punch bomb directly in front of player
            if !did_action && self.players[idx].has_punch {
                let (ddx, ddy) = self.players[idx].dir.delta();
                let tc = (pc as i32 + ddx).clamp(0, (GRID_W - 1) as i32) as usize;
                let tr = (pr as i32 + ddy).clamp(0, (GRID_H - 1) as i32) as usize;
                if let Some(b) = self.bombs.iter_mut().find(|b| b.tile() == (tc, tr) && b.bounce_timer == 0) {
                    b.bounce_timer = 18;
                    b.bounce_dx = ddx as f32 * 2.7;
                    b.bounce_dy = ddy as f32 * 2.7;
                    b.slide_dir = None;
                    audio.play(Sfx::Punch);
                }
            }
        }
    }

    fn move_player_with_corner_slide(&mut self, idx: usize, dx: f32, dy: f32, audio: &AudioEngine) {
        let wall_pass = self.players[idx].has_wall_pass;
        let bomb_pass = self.players[idx].has_bomb_pass;
        let has_kick = self.players[idx].has_kick;
        let standing = self.players[idx].standing_bomb;

        let nx = self.players[idx].x + dx;
        let ny = self.players[idx].y + dy;

        if self.can_player_occupy(nx, ny, wall_pass, bomb_pass, standing) {
            self.players[idx].x = nx;
            self.players[idx].y = ny;
            return;
        }

        // Check if blocked by a bomb we can KICK
        if has_kick {
            let dir = self.players[idx].dir;
            let (ddx, ddy) = dir.delta();
            let (pc, pr) = self.players[idx].tile();
            let bc = (pc as i32 + ddx).clamp(0, (GRID_W - 1) as i32) as usize;
            let br = (pr as i32 + ddy).clamp(0, (GRID_H - 1) as i32) as usize;
            if let Some(b) = self.bombs.iter_mut().find(|b| b.tile() == (bc, br) && b.slide_dir.is_none() && b.bounce_timer == 0) {
                let next_c = (bc as i32 + ddx).clamp(0, (GRID_W - 1) as i32) as usize;
                let next_r = (br as i32 + ddy).clamp(0, (GRID_H - 1) as i32) as usize;
                if self.cells[next_r][next_c] == CellKind::Empty {
                    b.slide_dir = Some(dir);
                    audio.play(Sfx::Kick);
                    return;
                }
            }
        }

        // Authentic Bomberman corner-sliding: nudge perpendicular toward tile center
        let px = self.players[idx].x;
        let py = self.players[idx].y;
        let speed = dx.abs().max(dy.abs());
        if dx != 0.0 {
            let row_center = (py / 16.0).floor() * 16.0 + 8.0;
            let diff = row_center - py;
            if diff.abs() > 0.5 && diff.abs() <= 7.5 {
                let nudge = diff.signum() * speed.min(diff.abs());
                if self.can_player_occupy(px, py + nudge, wall_pass, bomb_pass, standing) {
                    self.players[idx].y += nudge;
                }
            }
        } else if dy != 0.0 {
            let col_center = (px / 16.0).floor() * 16.0 + 8.0;
            let diff = col_center - px;
            if diff.abs() > 0.5 && diff.abs() <= 7.5 {
                let nudge = diff.signum() * speed.min(diff.abs());
                if self.can_player_occupy(px + nudge, py, wall_pass, bomb_pass, standing) {
                    self.players[idx].x += nudge;
                }
            }
        }
    }

    fn can_player_occupy(
        &self,
        x: f32,
        y: f32,
        wall_pass: bool,
        bomb_pass: bool,
        standing_bomb: Option<(usize, usize)>,
    ) -> bool {
        let half = 5.5;
        let corners = [
            (x - half, y - half),
            (x + half, y - half),
            (x - half, y + half),
            (x + half, y + half),
        ];
        for (cx, cy) in corners {
            if cx < 0.0 || cy < 0.0 {
                return false;
            }
            let c = (cx / 16.0).floor() as usize;
            let r = (cy / 16.0).floor() as usize;
            if c >= GRID_W || r >= GRID_H {
                return false;
            }
            match self.cells[r][c] {
                CellKind::HardBlock => return false,
                CellKind::SoftBlock | CellKind::Crumbling(_) if !wall_pass => return false,
                _ => {}
            }
            if !bomb_pass && standing_bomb != Some((c, r)) && self.has_bomb_at(c, r) {
                return false;
            }
        }
        true
    }

    fn has_bomb_at(&self, col: usize, row: usize) -> bool {
        self.bombs
            .iter()
            .any(|b| b.bounce_timer == 0 && b.tile() == (col, row))
    }

    fn try_place_bomb(&mut self, player_idx: usize, audio: &AudioEngine) {
        let active_count = self.bombs.iter().filter(|b| b.owner == player_idx).count();
        if active_count >= self.players[player_idx].max_bombs {
            return;
        }
        let (c, r) = self.players[player_idx].tile();
        if self.cells[r][c] != CellKind::Empty || self.has_bomb_at(c, r) {
            return;
        }
        let range = self.players[player_idx].fire_range;
        let red = self.players[player_idx].has_red_bombs;
        let remote = self.players[player_idx].has_remote;
        self.bombs.push(Bomb {
            owner: player_idx,
            x: c as f32 * 16.0 + 8.0,
            y: r as f32 * 16.0 + 8.0,
            fuse: if remote { 9999 } else { 150 },
            range,
            red,
            remote,
            slide_dir: None,
            bounce_timer: 0,
            bounce_dx: 0.0,
            bounce_dy: 0.0,
        });
        self.players[player_idx].standing_bomb = Some((c, r));
        audio.play(Sfx::BombPlace);
    }

    fn apply_item(&mut self, idx: usize, item: ItemKind, audio: &AudioEngine) {
        let p = &mut self.players[idx];
        let (label, color) = match item {
            ItemKind::BombUp => {
                p.max_bombs = (p.max_bombs + 1).min(8);
                p.score += 200;
                ("BOMB UP", RGB_CYAN)
            }
            ItemKind::FireUp => {
                p.fire_range = (p.fire_range + 1).min(8);
                p.score += 200;
                ("FIRE UP", RGB_ORANGE)
            }
            ItemKind::FullFire => {
                p.fire_range = 8;
                p.score += 500;
                ("MAX FIRE!", RGB_YELLOW)
            }
            ItemKind::SpeedUp => {
                p.speed = (p.speed + 0.22).min(2.35);
                p.score += 200;
                ("SPEED UP", RGB_GREEN)
            }
            ItemKind::Kick => {
                p.has_kick = true;
                p.score += 300;
                ("KICK!", RGB_CYAN)
            }
            ItemKind::Punch => {
                p.has_punch = true;
                p.score += 300;
                ("PUNCH!", RGB_RED)
            }
            ItemKind::RemoteControl => {
                p.has_remote = true;
                p.score += 400;
                ("REMOTE!", RGB_PURPLE)
            }
            ItemKind::RedBombs => {
                p.has_red_bombs = true;
                p.score += 500;
                ("RED BOMB!", RGB_RED)
            }
            ItemKind::BombPass => {
                p.has_bomb_pass = true;
                p.score += 400;
                ("BOMB PASS", RGB_CYAN)
            }
            ItemKind::WallPass => {
                p.has_wall_pass = true;
                p.score += 400;
                ("WALL PASS", RGB_GOLD)
            }
            ItemKind::Vest => {
                p.invuln_timer = 12 * 60;
                p.score += 500;
                ("ARMOR!", RGB_YELLOW)
            }
            ItemKind::Heart => {
                p.has_heart = true;
                p.score += 500;
                ("HEART!", RGB_RED)
            }
            ItemKind::ExtraLife => {
                p.lives += 1;
                p.score += 1000;
                ("1UP!", RGB_GREEN)
            }
            ItemKind::ExtraTime => {
                self.stage_timer_frames += 60 * 60;
                p.score += 300;
                ("+60 SEC", RGB_CYAN)
            }
            ItemKind::Onigiri => {
                p.score += 1000;
                ("1000", RGB_WHITE)
            }
            ItemKind::Poison => {
                let curses = [
                    SkullCurse::Slow,
                    SkullCurse::Fast,
                    SkullCurse::AutoBomb,
                    SkullCurse::NoBomb,
                ];
                p.curse = curses[self.rng.range(curses.len())];
                p.curse_timer = 10 * 60;
                ("CURSED!", RGB_PURPLE)
            }
            ItemKind::Exit => ("", RGB_WHITE),
        };
        let px = self.players[idx].x;
        let py = self.players[idx].y;
        if !label.is_empty() {
            self.popups.push(FloatingPopup {
                x: px,
                y: py - 8.0,
                text: label.into(),
                color,
                timer: 50,
            });
        }
        let sfx = match item {
            ItemKind::ExtraLife => Sfx::ExtraLife,
            ItemKind::Poison => Sfx::Poison,
            _ => Sfx::PowerUp,
        };
        audio.play(sfx);
    }

    fn update_bombs(&mut self, audio: &AudioEngine) {
        let mut to_detonate = Vec::new();
        for i in 0..self.bombs.len() {
            // Punched flying bomb
            if self.bombs[i].bounce_timer > 0 {
                self.bombs[i].bounce_timer -= 1;
                self.bombs[i].x += self.bombs[i].bounce_dx;
                self.bombs[i].y += self.bombs[i].bounce_dy;
                // Wrap inside playable bounds
                let min_x = PLAY_MIN_C as f32 * 16.0 + 8.0;
                let max_x = PLAY_MAX_C as f32 * 16.0 + 8.0;
                let min_y = PLAY_MIN_R as f32 * 16.0 + 8.0;
                let max_y = PLAY_MAX_R as f32 * 16.0 + 8.0;
                if self.bombs[i].x < min_x {
                    self.bombs[i].x = max_x;
                } else if self.bombs[i].x > max_x {
                    self.bombs[i].x = min_x;
                }
                if self.bombs[i].y < min_y {
                    self.bombs[i].y = max_y;
                } else if self.bombs[i].y > max_y {
                    self.bombs[i].y = min_y;
                }
                if self.bombs[i].bounce_timer == 0 {
                    let (bc, br) = self.bombs[i].tile();
                    if self.cells[br][bc] != CellKind::Empty {
                        // Keep bouncing 1 more tile until empty
                        self.bombs[i].bounce_timer = 6;
                    } else {
                        self.bombs[i].x = bc as f32 * 16.0 + 8.0;
                        self.bombs[i].y = br as f32 * 16.0 + 8.0;
                    }
                }
                continue;
            }

            // Kicked sliding bomb
            if let Some(dir) = self.bombs[i].slide_dir {
                let (ddx, ddy) = dir.delta();
                let nx = self.bombs[i].x + ddx as f32 * 2.5;
                let ny = self.bombs[i].y + ddy as f32 * 2.5;
                let nc = ((nx + ddx as f32 * 6.0) / 16.0).floor() as usize;
                let nr = ((ny + ddy as f32 * 6.0) / 16.0).floor() as usize;
                let blocked_cell = nc >= GRID_W || nr >= GRID_H || self.cells[nr][nc] != CellKind::Empty;
                let blocked_bomb = self.bombs.iter().enumerate().any(|(j, ob)| {
                    j != i && ob.bounce_timer == 0 && ob.tile() == (nc, nr)
                });
                let blocked_actor = self.enemies.iter().any(|e| e.alive && e.tile() == (nc, nr))
                    || self.players.iter().any(|p| p.alive && p.tile() == (nc, nr));
                if blocked_cell || blocked_bomb || blocked_actor {
                    let (bc, br) = self.bombs[i].tile();
                    self.bombs[i].x = bc as f32 * 16.0 + 8.0;
                    self.bombs[i].y = br as f32 * 16.0 + 8.0;
                    self.bombs[i].slide_dir = None;
                } else {
                    self.bombs[i].x = nx;
                    self.bombs[i].y = ny;
                }
            }

            // Fuse countdown (remote bombs wait for player trigger)
            if !self.bombs[i].remote {
                if self.bombs[i].fuse > 0 {
                    self.bombs[i].fuse -= 1;
                }
                if self.bombs[i].fuse == 0 {
                    to_detonate.push(i);
                }
            }
        }

        // Detonate in reverse index order so removals stay valid
        to_detonate.sort_unstable();
        to_detonate.dedup();
        for idx in to_detonate.into_iter().rev() {
            if idx < self.bombs.len() {
                let b = self.bombs.remove(idx);
                self.detonate_bomb(b, audio);
            }
        }
    }

    fn detonate_bomb(&mut self, bomb: Bomb, audio: &AudioEngine) {
        let (bc, br) = bomb.tile();
        audio.play(Sfx::Explosion);
        self.spawn_flame(bc, br, FlameKind::Center);

        let dirs = [
            (Dir::Left, FlameKind::Horiz, FlameKind::TipLeft),
            (Dir::Right, FlameKind::Horiz, FlameKind::TipRight),
            (Dir::Up, FlameKind::Vert, FlameKind::TipUp),
            (Dir::Down, FlameKind::Vert, FlameKind::TipDown),
        ];

        for (dir, mid_kind, tip_kind) in dirs {
            let (ddx, ddy) = dir.delta();
            for step in 1..=bomb.range {
                let nc = bc as i32 + ddx * step as i32;
                let nr = br as i32 + ddy * step as i32;
                if nc < 0 || nr < 0 || nc >= GRID_W as i32 || nr >= GRID_H as i32 {
                    break;
                }
                let (c, r) = (nc as usize, nr as usize);
                match self.cells[r][c] {
                    CellKind::HardBlock => break,
                    CellKind::SoftBlock => {
                        self.cells[r][c] = CellKind::Crumbling(0);
                        if !bomb.red {
                            break;
                        }
                    }
                    CellKind::Crumbling(_) => {
                        if !bomb.red {
                            break;
                        }
                    }
                    CellKind::Empty => {
                        // Destroy exposed power-up (except Exit, which spawns enemies!)
                        if let Some(item) = self.revealed_items[r][c] {
                            if item == ItemKind::Exit {
                                if self.exit_blast_cooldown == 0 && self.enemies.len() < 12 {
                                    self.exit_blast_cooldown = 90;
                                    let dm = self.settings.difficulty.enemy_speed_mult();
                                    let e1 = self.make_enemy(3, c, r, dm);
                                    let e2 = self.make_enemy(2, c, r, dm);
                                    self.enemies.push(e1);
                                    self.enemies.push(e2);
                                    self.exit_open = false;
                                    audio.play(Sfx::HurryUp);
                                }
                            } else {
                                self.revealed_items[r][c] = None;
                            }
                        }

                        // Chain-react any bomb in this tile!
                        for ob in &mut self.bombs {
                            if ob.bounce_timer == 0 && ob.tile() == (c, r) {
                                ob.remote = false;
                                ob.fuse = ob.fuse.min(3);
                            }
                        }

                        let kind = if step == bomb.range { tip_kind } else { mid_kind };
                        self.spawn_flame(c, r, kind);
                    }
                }
            }
        }
    }

    fn spawn_flame(&mut self, col: usize, row: usize, kind: FlameKind) {
        if let Some(existing) = self.flames.iter_mut().find(|f| f.col == col && f.row == row) {
            existing.timer = 24;
            if kind == FlameKind::Center {
                existing.kind = FlameKind::Center;
            }
        } else {
            self.flames.push(Flame {
                col,
                row,
                kind,
                timer: 24,
            });
        }
    }

    fn update_flames(&mut self) {
        for f in &mut self.flames {
            f.timer = f.timer.saturating_sub(1);
        }
        self.flames.retain(|f| f.timer > 0);
    }

    fn update_enemies(&mut self, audio: &AudioEngine) {
        let player_positions: Vec<(f32, f32)> = self
            .players
            .iter()
            .filter(|p| p.alive)
            .map(|p| (p.x, p.y))
            .collect();

        for i in 0..self.enemies.len() {
            if !self.enemies[i].alive {
                if self.enemies[i].death_timer > 0 {
                    self.enemies[i].death_timer -= 1;
                }
                continue;
            }

            self.enemies[i].anim_tick = self.enemies[i].anim_tick.wrapping_add(1);
            if self.enemies[i].hit_flash > 0 {
                self.enemies[i].hit_flash -= 1;
            }

            // Check flame hit on enemy
            let (ec, er) = self.enemies[i].tile();
            let hit_by_flame = self.flames.iter().any(|f| {
                if self.enemies[i].is_boss() {
                    (f.col as i32 - ec as i32).abs() <= 1 && (f.row as i32 - er as i32).abs() <= 1
                } else {
                    f.col == ec && f.row == er
                }
            });
            if hit_by_flame && self.enemies[i].hit_flash == 0 {
                self.enemies[i].hp -= 1;
                self.enemies[i].hit_flash = 45;
                if self.enemies[i].hp <= 0 {
                    self.enemies[i].alive = false;
                    self.enemies[i].death_timer = 32;
                    let pts = self.enemies[i].score_value;
                    if let Some(p) = self.players.first_mut() {
                        p.score += pts;
                    }
                    self.popups.push(FloatingPopup {
                        x: self.enemies[i].x,
                        y: self.enemies[i].y - 6.0,
                        text: format!("{}", pts),
                        color: RGB_YELLOW,
                        timer: 45,
                    });
                    audio.play(if self.enemies[i].is_boss() {
                        Sfx::BossDeath
                    } else {
                        Sfx::EnemyDie
                    });
                    // Bakuda explodes on death!
                    if self.enemies[i].behavior == EnemyBehavior::Exploder {
                        let b = Bomb {
                            owner: 99,
                            x: ec as f32 * 16.0 + 8.0,
                            y: er as f32 * 16.0 + 8.0,
                            fuse: 1,
                            range: 2,
                            red: false,
                            remote: false,
                            slide_dir: None,
                            bounce_timer: 0,
                            bounce_dx: 0.0,
                            bounce_dy: 0.0,
                        };
                        self.detonate_bomb(b, audio);
                    }
                    continue;
                } else {
                    audio.play(Sfx::BossHit);
                }
            }

            // Pakupa eats bombs!
            if self.enemies[i].behavior == EnemyBehavior::BombEater {
                let (ec, er) = self.enemies[i].tile();
                if let Some(bi) = self.bombs.iter().position(|b| b.tile() == (ec, er)) {
                    self.bombs.remove(bi);
                    audio.play(Sfx::Kick);
                }
            }

            // Distinct authentic World Boss special attacks
            if self.enemies[i].is_boss() {
                if self.enemies[i].action_cooldown > 0 {
                    self.enemies[i].action_cooldown -= 1;
                } else {
                    let (bc, br) = self.enemies[i].tile();
                    match self.enemies[i].enemy_id {
                        30 => {
                            // Bigaron (W1): Hammer ground-slam shockwave!
                            self.enemies[i].action_cooldown = 160;
                            for d in Dir::all() {
                                let (dx, dy) = d.delta();
                                let fc = (bc as i32 + dx).clamp(PLAY_MIN_C as i32, PLAY_MAX_C as i32) as usize;
                                let fr = (br as i32 + dy).clamp(PLAY_MIN_R as i32, PLAY_MAX_R as i32) as usize;
                                if self.cells[fr][fc] == CellKind::Empty {
                                    self.spawn_flame(fc, fr, FlameKind::Center);
                                }
                            }
                            audio.play(Sfx::Explosion);
                        }
                        31 => {
                            // Clown Mask (W2): Drops a 2-bomb spread!
                            self.enemies[i].action_cooldown = 150;
                            for &(oc, or) in &[(0i32, 0i32), (2, 0)] {
                                let c = (bc as i32 + oc).clamp(PLAY_MIN_C as i32, PLAY_MAX_C as i32) as usize;
                                let r = (br as i32 + or).clamp(PLAY_MIN_R as i32, PLAY_MAX_R as i32) as usize;
                                if self.cells[r][c] == CellKind::Empty && !self.has_bomb_at(c, r) {
                                    self.bombs.push(Bomb {
                                        owner: 99,
                                        x: c as f32 * 16.0 + 8.0,
                                        y: r as f32 * 16.0 + 8.0,
                                        fuse: 110,
                                        range: 3,
                                        red: false,
                                        remote: false,
                                        slide_dir: None,
                                        bounce_timer: 0,
                                        bounce_dx: 0.0,
                                        bounce_dy: 0.0,
                                    });
                                }
                            }
                            audio.play(Sfx::BombPlace);
                        }
                        35 => {
                            // Carat Diamond (W6 Final Boss): Teleports and drops a Red Pierce Bomb!
                            self.enemies[i].action_cooldown = 135;
                            let tc = PLAY_MIN_C + 2 + self.rng.range(PLAY_MAX_C - PLAY_MIN_C - 3);
                            let tr = PLAY_MIN_R + 2 + self.rng.range(PLAY_MAX_R - PLAY_MIN_R - 3);
                            if self.cells[tr][tc] == CellKind::Empty {
                                self.enemies[i].x = tc as f32 * 16.0 + 8.0;
                                self.enemies[i].y = tr as f32 * 16.0 + 8.0;
                                audio.play(Sfx::Warp);
                            }
                            if self.cells[br][bc] == CellKind::Empty && !self.has_bomb_at(bc, br) {
                                self.bombs.push(Bomb {
                                    owner: 99,
                                    x: bc as f32 * 16.0 + 8.0,
                                    y: br as f32 * 16.0 + 8.0,
                                    fuse: 100,
                                    range: 4,
                                    red: true,
                                    remote: false,
                                    slide_dir: None,
                                    bounce_timer: 0,
                                    bounce_dx: 0.0,
                                    bounce_dy: 0.0,
                                });
                            }
                        }
                        _ => {
                            // Crane (W3), Spiderer (W4), Mecha Bomberman (W5): drops bombs
                            self.enemies[i].action_cooldown = 130;
                            if self.cells[br][bc] == CellKind::Empty && !self.has_bomb_at(bc, br) {
                                self.bombs.push(Bomb {
                                    owner: 99,
                                    x: bc as f32 * 16.0 + 8.0,
                                    y: br as f32 * 16.0 + 8.0,
                                    fuse: 105,
                                    range: 3,
                                    red: self.enemies[i].enemy_id >= 34,
                                    remote: false,
                                    slide_dir: None,
                                    bounce_timer: 0,
                                    bounce_dx: 0.0,
                                    bounce_dy: 0.0,
                                });
                                audio.play(Sfx::BombPlace);
                            }
                        }
                    }
                }
            }

            // Movement along grid corridors
            let spd = self.enemies[i].speed;
            let wall_pass = self.enemies[i].behavior == EnemyBehavior::WallPass
                || self.enemies[i].is_boss();
            let (ddx, ddy) = self.enemies[i].dir.delta();
            let nx = self.enemies[i].x + ddx as f32 * spd;
            let ny = self.enemies[i].y + ddy as f32 * spd;

            let near_center = ((self.enemies[i].x - 8.0).rem_euclid(16.0) - 0.0).abs() < spd + 0.5
                && ((self.enemies[i].y - 8.0).rem_euclid(16.0) - 0.0).abs() < spd + 0.5;

            let can_continue = self.can_enemy_occupy(nx, ny, wall_pass, self.enemies[i].behavior == EnemyBehavior::BombEater);

            if !can_continue || (near_center && self.rng.range(100) < 28) {
                let (ec, er) = self.enemies[i].tile();
                // Snap to center when turning
                if !can_continue {
                    self.enemies[i].x = ec as f32 * 16.0 + 8.0;
                    self.enemies[i].y = er as f32 * 16.0 + 8.0;
                }
                let mut valid_dirs = Vec::new();
                for d in Dir::all() {
                    let (vx, vy) = d.delta();
                    let tx = self.enemies[i].x + vx as f32 * 10.0;
                    let ty = self.enemies[i].y + vy as f32 * 10.0;
                    if self.can_enemy_occupy(tx, ty, wall_pass, self.enemies[i].behavior == EnemyBehavior::BombEater) {
                        valid_dirs.push(d);
                    }
                }
                if !valid_dirs.is_empty() {
                    let chaser = matches!(
                        self.enemies[i].behavior,
                        EnemyBehavior::Chaser | EnemyBehavior::Exploder | EnemyBehavior::Boss
                    );
                    if chaser && !player_positions.is_empty() && self.rng.range(100) < 65 {
                        let (px, py) = player_positions[0];
                        let ex = self.enemies[i].x;
                        let ey = self.enemies[i].y;
                        let best = valid_dirs
                            .iter()
                            .copied()
                            .min_by(|a, b| {
                                let (ax, ay) = a.delta();
                                let (bx, by) = b.delta();
                                let da = ((ex + ax as f32 * 16.0) - px).powi(2)
                                    + ((ey + ay as f32 * 16.0) - py).powi(2);
                                let db = ((ex + bx as f32 * 16.0) - px).powi(2)
                                    + ((ey + by as f32 * 16.0) - py).powi(2);
                                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                            })
                            .unwrap();
                        self.enemies[i].dir = best;
                    } else {
                        self.enemies[i].dir = valid_dirs[self.rng.range(valid_dirs.len())];
                    }
                }
            } else {
                self.enemies[i].x = nx;
                self.enemies[i].y = ny;
            }
        }

        // Open exit portal as soon as all enemies are defeated!
        if self.mode != GameMode::Battle && !self.exit_open {
            let any_alive = self.enemies.iter().any(|e| e.alive);
            if !any_alive {
                self.exit_open = true;
                audio.play(Sfx::ExitOpen);
                // On boss stages (no hidden exit), spawn the exit in the center immediately!
                if self.exit_pos.is_none() {
                    self.exit_pos = Some((8, 6));
                    self.revealed_items[6][8] = Some(ItemKind::Exit);
                }
            }
        }
    }

    fn can_enemy_occupy(&self, x: f32, y: f32, wall_pass: bool, bomb_pass: bool) -> bool {
        let half = 6.0;
        let corners = [
            (x - half, y - half),
            (x + half, y - half),
            (x - half, y + half),
            (x + half, y + half),
        ];
        for (cx, cy) in corners {
            let c = (cx / 16.0).floor() as isize;
            let r = (cy / 16.0).floor() as isize;
            if c < PLAY_MIN_C as isize
                || c > PLAY_MAX_C as isize
                || r < PLAY_MIN_R as isize
                || r > PLAY_MAX_R as isize
            {
                return false;
            }
            let (cu, ru) = (c as usize, r as usize);
            match self.cells[ru][cu] {
                CellKind::HardBlock => return false,
                CellKind::SoftBlock | CellKind::Crumbling(_) if !wall_pass => return false,
                _ => {}
            }
            if !bomb_pass && self.has_bomb_at(cu, ru) {
                return false;
            }
        }
        true
    }

    fn check_player_hazards(&mut self, audio: &AudioEngine) {
        for i in 0..self.players.len() {
            if !self.players[i].alive || self.players[i].invuln_timer > 0 {
                continue;
            }
            let (pc, pr) = self.players[i].tile();
            let px = self.players[i].x;
            let py = self.players[i].y;

            let hit_flame = self.flames.iter().any(|f| f.col == pc && f.row == pr);
            let hit_enemy = self.enemies.iter().any(|e| {
                if !e.alive {
                    return false;
                }
                let radius = if e.is_boss() { 15.0 } else { 10.5 };
                (e.x - px).abs() < radius && (e.y - py).abs() < radius
            });

            if hit_flame || hit_enemy {
                if self.players[i].has_heart {
                    self.players[i].has_heart = false;
                    self.players[i].invuln_timer = 120;
                    audio.play(Sfx::BossHit);
                    self.popups.push(FloatingPopup {
                        x: px,
                        y: py - 8.0,
                        text: "SAVED!".into(),
                        color: RGB_RED,
                        timer: 45,
                    });
                } else {
                    self.players[i].alive = false;
                    self.players[i].death_timer = 50;
                    audio.play(Sfx::PlayerDie);
                }
            }
        }
    }

    fn check_round_end(&mut self, audio: &AudioEngine) {
        if self.mode == GameMode::Battle {
            let alive: Vec<usize> = self
                .players
                .iter()
                .filter(|p| p.alive)
                .map(|p| p.id)
                .collect();
            let any_dying = self.players.iter().any(|p| !p.alive && p.death_timer > 0);
            if alive.len() <= 1 && !any_dying {
                if alive.len() == 1 {
                    let winner = alive[0];
                    self.players[winner].wins += 1;
                    self.round_winner = Some(winner);
                } else {
                    self.round_winner = None;
                }
                self.screen = ScreenState::BattleRoundOver;
                self.state_timer = 160;
                self.update_music(audio);
            }
        } else {
            // Story Mode: if all players dead and death animation finished
            let all_dead = self.players.iter().all(|p| !p.alive && p.death_timer == 0);
            if all_dead {
                let mut any_life_left = false;
                for p in &mut self.players {
                    if p.lives > 1 {
                        p.lives -= 1;
                        any_life_left = true;
                    } else {
                        p.lives = 0;
                    }
                }
                if any_life_left {
                    self.load_current_stage(false);
                    self.screen = ScreenState::StageIntro;
                    self.state_timer = 90;
                } else {
                    self.record_story_highscore();
                    self.screen = ScreenState::GameOver;
                    audio.set_music(MusicTrack::None);
                }
            }
        }
    }

    fn complete_story_stage(&mut self, audio: &AudioEngine) {
        let time_bonus = (self.stage_timer_frames / 60) * 10;
        if let Some(p) = self.players.first_mut() {
            p.score += 1000 + time_bonus;
        }
        self.screen = ScreenState::StageClear;
        self.state_timer = 165;
        audio.set_music(MusicTrack::StageClear);
    }

    fn record_story_highscore(&mut self) {
        let total: u32 = self.players.iter().map(|p| p.score).sum();
        let world = self.story_stage_idx / 8 + 1;
        let stage = self.story_stage_idx % 8 + 1;
        self.highscores.record("SHIRO", total, world, stage);
    }

    // -----------------------------------------------------------------------
    // Battle Mode CPU Bot AI
    // -----------------------------------------------------------------------
    fn compute_danger_map(&self) -> [[bool; GRID_W]; GRID_H] {
        let mut danger = [[false; GRID_W]; GRID_H];
        for f in &self.flames {
            danger[f.row][f.col] = true;
        }
        for b in &self.bombs {
            let (bc, br) = b.tile();
            danger[br][bc] = true;
            for dir in Dir::all() {
                let (ddx, ddy) = dir.delta();
                for s in 1..=b.range {
                    let nc = bc as i32 + ddx * s as i32;
                    let nr = br as i32 + ddy * s as i32;
                    if nc < 0 || nr < 0 || nc >= GRID_W as i32 || nr >= GRID_H as i32 {
                        break;
                    }
                    let (c, r) = (nc as usize, nr as usize);
                    if self.cells[r][c] == CellKind::HardBlock {
                        break;
                    }
                    danger[r][c] = true;
                    if self.cells[r][c] == CellKind::SoftBlock && !b.red {
                        break;
                    }
                }
            }
        }
        danger
    }

    fn compute_cpu_controls(&mut self, idx: usize, danger: &[[bool; GRID_W]; GRID_H]) -> PlayerControls {
        let mut ctrl = PlayerControls::default();
        if !self.players[idx].alive {
            return ctrl;
        }
        let (pc, pr) = self.players[idx].tile();
        let in_danger = danger[pr][pc];

        // 1. If in danger, BFS for the nearest safe tile!
        if in_danger {
            if let Some(dir) = self.bfs_direction(pc, pr, |c, r| !danger[r][c]) {
                self.players[idx].cpu_dir = dir;
                apply_dir_to_ctrl(&mut ctrl, dir);
                return ctrl;
            }
        }

        // 2. Look for nearby revealed safe power-up
        if let Some(dir) = self.bfs_direction(pc, pr, |c, r| {
            !danger[r][c]
                && matches!(
                    self.revealed_items[r][c],
                    Some(it) if it != ItemKind::Poison && it != ItemKind::Exit
                )
        }) {
            self.players[idx].cpu_dir = dir;
            apply_dir_to_ctrl(&mut ctrl, dir);
            return ctrl;
        }

        // 3. Check if adjacent to a soft block or another live player -> drop bomb if escape exists
        let adj_target = Dir::all().iter().any(|&d| {
            let (dx, dy) = d.delta();
            let nc = (pc as i32 + dx).clamp(0, (GRID_W - 1) as i32) as usize;
            let nr = (pr as i32 + dy).clamp(0, (GRID_H - 1) as i32) as usize;
            self.cells[nr][nc] == CellKind::SoftBlock
                || self.players.iter().any(|p| p.id != idx && p.alive && p.tile() == (nc, nr))
        });

        let active_bombs = self.bombs.iter().filter(|b| b.owner == idx).count();
        if adj_target && !in_danger && active_bombs < self.players[idx].max_bombs && self.frame % 12 == 0 {
            // Ensure at least one non-line-of-sight escape tile exists nearby
            let has_escape = self.bfs_direction(pc, pr, |c, r| c != pc && r != pr && !danger[r][c]).is_some();
            if has_escape {
                ctrl.bomb = true;
                ctrl.bomb_pressed = true;
                return ctrl;
            }
        }

        // 4. Otherwise walk toward nearest soft block or opponent safely
        if self.players[idx].cpu_think_timer == 0 {
            self.players[idx].cpu_think_timer = 14;
            let dir = self.bfs_direction(pc, pr, |c, r| {
                if danger[r][c] {
                    return false;
                }
                Dir::all().iter().any(|&d| {
                    let (dx, dy) = d.delta();
                    let nc = (c as i32 + dx).clamp(0, (GRID_W - 1) as i32) as usize;
                    let nr = (r as i32 + dy).clamp(0, (GRID_H - 1) as i32) as usize;
                    self.cells[nr][nc] == CellKind::SoftBlock
                        || self.players.iter().any(|p| p.id != idx && p.alive && p.tile() == (nc, nr))
                })
            });
            if let Some(d) = dir {
                self.players[idx].cpu_dir = d;
            }
        } else {
            self.players[idx].cpu_think_timer -= 1;
        }

        let (dx, dy) = self.players[idx].cpu_dir.delta();
        let nc = (pc as i32 + dx).clamp(0, (GRID_W - 1) as i32) as usize;
        let nr = (pr as i32 + dy).clamp(0, (GRID_H - 1) as i32) as usize;
        if !danger[nr][nc] && self.cells[nr][nc] == CellKind::Empty && !self.has_bomb_at(nc, nr) {
            apply_dir_to_ctrl(&mut ctrl, self.players[idx].cpu_dir);
        }
        ctrl
    }

    fn bfs_direction<F>(&self, start_c: usize, start_r: usize, goal: F) -> Option<Dir>
    where
        F: Fn(usize, usize) -> bool,
    {
        use std::collections::VecDeque;
        let mut visited = [[false; GRID_W]; GRID_H];
        let mut q: VecDeque<(usize, usize, Option<Dir>)> = VecDeque::new();
        visited[start_r][start_c] = true;
        q.push_back((start_c, start_r, None));
        let mut steps = 0;

        while let Some((c, r, first_dir)) = q.pop_front() {
            steps += 1;
            if steps > 90 {
                break;
            }
            if first_dir.is_some() && goal(c, r) {
                return first_dir;
            }
            for d in Dir::all() {
                let (dx, dy) = d.delta();
                let nc = c as i32 + dx;
                let nr = r as i32 + dy;
                if nc < PLAY_MIN_C as i32
                    || nc > PLAY_MAX_C as i32
                    || nr < PLAY_MIN_R as i32
                    || nr > PLAY_MAX_R as i32
                {
                    continue;
                }
                let (cu, ru) = (nc as usize, nr as usize);
                if visited[ru][cu] {
                    continue;
                }
                if self.cells[ru][cu] != CellKind::Empty || self.has_bomb_at(cu, ru) {
                    continue;
                }
                visited[ru][cu] = true;
                q.push_back((cu, ru, first_dir.or(Some(d))));
            }
        }
        None
    }

    // =======================================================================
    // Rendering (Authentic SNES 256×224)
    // =======================================================================
    pub fn render(&self, fb: &mut Framebuffer) {
        match self.screen {
            ScreenState::Title => self.render_title(fb),
            ScreenState::BattleSetup => self.render_battle_setup(fb),
            ScreenState::StageSelect => self.render_stage_select(fb),
            ScreenState::Options => self.render_options(fb),
            ScreenState::HighScores => self.render_highscores(fb),
            ScreenState::WorldMap => self.render_world_map(fb),
            ScreenState::StageIntro => {
                self.render_playfield(fb);
                self.render_hud(fb);
                self.render_stage_intro_overlay(fb);
            }
            ScreenState::Playing => {
                self.render_playfield(fb);
                self.render_hud(fb);
            }
            ScreenState::Paused => {
                self.render_playfield(fb);
                self.render_hud(fb);
                self.render_pause_overlay(fb);
            }
            ScreenState::StageClear => {
                self.render_playfield(fb);
                self.render_hud(fb);
                self.render_banner_box(fb, "STAGE CLEAR!", "GREAT JOB!", RGB_YELLOW);
            }
            ScreenState::BattleRoundOver => {
                self.render_playfield(fb);
                self.render_hud(fb);
                self.render_battle_round_overlay(fb);
            }
            ScreenState::BattleChampion => self.render_battle_champion(fb),
            ScreenState::GameOver => {
                self.render_playfield(fb);
                self.render_hud(fb);
                let sub = if self.continues_left > 0 {
                    format!("ENTER: CONTINUE ({})", self.continues_left)
                } else {
                    "ENTER: TITLE SCREEN".into()
                };
                self.render_banner_box(fb, "GAME OVER", &sub, RGB_RED);
            }
            ScreenState::StoryVictory => self.render_story_victory(fb),
        }
    }

    fn render_title(&self, fb: &mut Framebuffer) {
        // Authentic SNES Title Screen cityscape backdrop assembled from title_tilemap_2.def + title_background.png
        fb.blit_sprite(SHEET_TITLE_BG, 0, 0, 256, 224, 0, 0, false, false);

        // Authentic full SNES SUPER BOMBERMAN logo assembled from title_tilemap.def + title.png + title_2.png
        // Exact non-empty bounds are y=20..155 (136px tall); draw completely unclipped above/in front of skyline
        fb.blit_sprite(SHEET_TITLE_LOGO, 0, 20, 256, 136, 0, 2, false, false);

        // Authentic SNES floating golden Start Menu (menu.png letters + yellow/purple triangle cursor, NO black box!)
        if self.title_normal_sub {
            let sub_items = ["1P GAME", "2P GAME"];
            for (i, label) in sub_items.iter().enumerate() {
                let y = 146 + i as i32 * 20;
                if i == self.title_sub_cursor {
                    let bounce = ((self.frame / 10) % 2) as i32 * 2;
                    fb.draw_menu_cursor(60 + bounce, y);
                }
                fb.draw_menu_text(80, y, label);
            }
        } else {
            let items = ["NORMAL GAME", "BATTLE GAME", "PASSWORD", "OPTIONS"];
            for (i, label) in items.iter().enumerate() {
                let y = 140 + i as i32 * 16;
                if i == self.title_cursor {
                    let bounce = ((self.frame / 10) % 2) as i32 * 2;
                    fb.draw_menu_cursor(42 + bounce, y);
                }
                fb.draw_menu_text(62, y, label);
            }
        }

        fb.draw_text_centered(212, "1993 HUDSON SOFT", RGB_WHITE);
    }

    fn render_world_map(&self, fb: &mut Framebuffer) {
        // Authentic SNES 256x224 World Map island assembled from map_tilemap.def + map.png
        fb.blit_sprite(SHEET_WORLD_MAP, 0, 0, 256, 224, 0, 0, false, false);

        // Exact landmark coordinates for Worlds 1..6 on the SNES World Map island
        let world_coords = [
            (68i32, 166i32),  // World 1: Peace Town & Castle (lower-left)
            (114, 164),       // World 2: Amusement Park / Circus (bottom-center)
            (118, 108),       // World 3: Robot Factory (center)
            (62, 84),         // World 4: Light Dome (upper-left)
            (176, 82),        // World 5: Battle Arena (upper-right)
            (168, 144),       // World 6: Diamond Tower (lower-right)
        ];
        let w = (self.story_stage_idx / 8).min(5);
        let s = self.story_stage_idx % 8 + 1;
        let (mx, my) = world_coords[w];

        // Animated Mini White Bomberman standing/walking at the current world landmark
        let step = ((self.frame / 10) % 4) as usize;
        let sx = [0usize, 16, 32, 16][step];
        let bob = if step % 2 == 0 { 1 } else { 0 };
        fb.blit_sprite(SHEET_BOMBERMAN_MINI, sx, 8, 16, 16, mx - 8, my - 12 - bob, false, false);

        // Clean SNES World/Stage banner bar at top & bottom
        fb.fill_rect_alpha(0, 0, SCREEN_W as i32, 24, RGB_BLACK, 195);
        fb.draw_text_centered(4, WORLD_NAMES[w], RGB_YELLOW);
        fb.draw_text_centered(14, &format!("STAGE {}-{}", w + 1, s), RGB_WHITE);

        fb.fill_rect_alpha(0, 204, SCREEN_W as i32, 20, RGB_BLACK, 190);
        fb.draw_text_centered(210, "PRESS START OR ENTER", RGB_CYAN);
    }

    fn render_battle_setup(&self, fb: &mut Framebuffer) {
        fb.clear(0x0010_1830);
        fb.draw_text_centered(14, "BATTLE GAME SETUP", RGB_YELLOW);
        fb.stroke_rect(14, 30, 228, 152, RGB_ORANGE);
        fb.fill_rect(15, 31, 226, 150, 0x0018_2240);

        let zone_name = BATTLE_ZONE_NAMES[self.battle_zone_idx % BATTLE_ZONE_NAMES.len()];
        let humans_str = match self.settings.battle_humans {
            1 => "1P VS 3 CPU",
            2 => "2P VS 2 CPU",
            3 => "3P VS 1 CPU",
            _ => "4P ALL HUMAN",
        };
        let wins_str = format!("{} WINS", self.settings.battle_wins_target);

        let rows = [
            ("ZONE", zone_name.to_string()),
            ("PLAYERS", humans_str.to_string()),
            ("MATCH", wins_str),
            ("START BATTLE!", "".into()),
        ];

        for (i, (k, v)) in rows.iter().enumerate() {
            let y = 46 + i as i32 * 24;
            let sel = i == self.battle_cursor;
            if sel {
                fb.fill_rect(22, y - 4, 212, 16, 0x0030_4070);
                fb.draw_text(26, y, ">", RGB_YELLOW);
            }
            fb.draw_text(38, y, k, if sel { RGB_YELLOW } else { RGB_WHITE });
            if !v.is_empty() {
                fb.draw_text(118, y, v, if sel { RGB_CYAN } else { RGB_GREY });
            }
        }

        // Preview the 4 Battle Bombermen
        for id in 0..4 {
            let x = 44 + id as i32 * 48;
            fb.blit_sprite(SHEET_BOMBERMAN_WHITE + id, 16, 0, 16, 24, x, 144, false, false);
            let tag = if id < self.settings.battle_humans {
                format!("P{}", id + 1)
            } else {
                "CPU".into()
            };
            fb.draw_text(x - 2, 170, &tag, RGB_WHITE);
        }

        fb.draw_text_centered(194, "ARROWS: CHANGE  ENTER: START", RGB_GREY);
        fb.draw_text_centered(208, "ESC: BACK", RGB_GREY);
    }

    fn render_stage_select(&self, fb: &mut Framebuffer) {
        fb.clear(0x0012_1C2E);
        fb.draw_text_centered(14, "STAGE SELECT", RGB_YELLOW);
        fb.stroke_rect(16, 32, 224, 148, RGB_CYAN);
        fb.fill_rect(17, 33, 222, 146, 0x001A_2640);

        let wname = WORLD_NAMES[self.stage_select_world];
        fb.draw_text_centered(48, wname, RGB_GOLD);
        fb.draw_text_centered(
            72,
            &format!(
                "WORLD {} - STAGE {}",
                self.stage_select_world + 1,
                self.stage_select_stage + 1
            ),
            RGB_WHITE,
        );
        let stage_idx = self.stage_select_world * 8 + self.stage_select_stage;
        let pwd = 1047 + stage_idx * 173;
        fb.draw_text_centered(96, &format!("PASSWORD: {:04}", pwd % 10000), RGB_CYAN);

        // Preview tileset sample
        let def = load_story_stage(stage_idx);
        for c in 0..7 {
            let x = 72 + c * 16;
            fb.draw_bg_tile(def.tileset_id, TILE_EMPTY, x, 124, false);
            if c % 2 == 0 {
                fb.draw_bg_tile(def.tileset_id, TILE_HARDBLOCK, x, 124, false);
            } else if c == 3 {
                fb.draw_bg_tile(def.tileset_id, TILE_SOFTBLOCK, x, 124, false);
            }
        }
        fb.blit_sprite(SHEET_BOMBERMAN_WHITE, 16, 0, 16, 24, 120, 118, false, false);

        fb.draw_text_centered(156, "UP/DN: WORLD  L/R: STAGE", RGB_GREY);
        fb.draw_text_centered(192, "ENTER: PLAY   ESC: BACK", RGB_YELLOW);
    }

    fn render_options(&self, fb: &mut Framebuffer) {
        fb.clear(0x0012_1628);
        fb.draw_text_centered(14, "OPTIONS", RGB_YELLOW);
        fb.stroke_rect(14, 30, 228, 128, RGB_GOLD);
        fb.fill_rect(15, 31, 226, 126, 0x001C_2038);

        let rows = [
            ("DIFFICULTY", self.settings.difficulty.label().to_string()),
            ("SCANLINES", if self.settings.scanlines { "ON" } else { "OFF" }.into()),
            ("VOLUME", format!("{}%", self.settings.volume)),
            ("MUTE", if self.settings.muted { "ON" } else { "OFF" }.into()),
            ("BATTLE WINS", format!("{}", self.settings.battle_wins_target)),
            ("BACK TO TITLE", "".into()),
        ];

        for (i, (k, v)) in rows.iter().enumerate() {
            let y = 40 + i as i32 * 19;
            let sel = i == self.options_cursor;
            if sel {
                fb.fill_rect(22, y - 3, 212, 14, 0x0030_3860);
                fb.draw_text(26, y, ">", RGB_YELLOW);
            }
            fb.draw_text(38, y, k, if sel { RGB_YELLOW } else { RGB_WHITE });
            if !v.is_empty() {
                fb.draw_text(154, y, v, if sel { RGB_CYAN } else { RGB_GREY });
            }
        }

        fb.draw_text_centered(168, "P1: ARROWS/WASD  SPC:BOMB X:ACT", RGB_WHITE);
        fb.draw_text_centered(182, "P2: IJKL  U:BOMB  O:ACT", RGB_WHITE);
        fb.draw_text_centered(198, "F2:SCANLINES M:MUTE F11:FULL", RGB_GREY);
    }

    fn render_highscores(&self, fb: &mut Framebuffer) {
        fb.clear(0x0012_1628);
        fb.draw_text_centered(18, "HALL OF FAME", RGB_GOLD);
        fb.stroke_rect(20, 38, 216, 140, RGB_ORANGE);
        fb.fill_rect(21, 39, 214, 138, 0x001A_2034);

        fb.draw_text(32, 48, "RANK  NAME   SCORE   STG", RGB_CYAN);
        for (i, e) in self.highscores.entries.iter().enumerate() {
            let y = 68 + i as i32 * 20;
            let col = if i == 0 { RGB_YELLOW } else { RGB_WHITE };
            let line = format!("{}.   {:5} {:06}  {}", i + 1, e.name, e.score, e.stage_label);
            fb.draw_text(32, y, &line, col);
        }
        fb.draw_text_centered(196, "PRESS ENTER OR ESC", RGB_GREY);
    }

    fn render_hud(&self, fb: &mut Framebuffer) {
        // Classic SNES Super Bomberman orange HUD bar (y = 0..32)
        fb.fill_rect(0, 0, SCREEN_W as i32, HUD_H, RGB_HUD_ORANGE);
        fb.fill_rect(0, 0, SCREEN_W as i32, 2, RGB_GOLD);
        fb.fill_rect(0, HUD_H - 2, SCREEN_W as i32, 2, RGB_HUD_DARK);

        let secs = self.stage_timer_frames / 60;
        let mins = secs / 60;
        let rem = secs % 60;
        let clock_phase = ((self.frame / 10) % 8) as usize;

        if self.mode == GameMode::Battle {
            // Battle Mode HUD: 4 Bomberman heads + win trophies + center clock
            fb.draw_hud_clock(clock_phase, 102, 7);
            fb.fill_rect(120, 9, 36, 12, RGB_BLACK);
            let time_col = if secs <= 60 { RGB_RED } else { RGB_WHITE };
            fb.draw_text(122, 11, &format!("{}:{:02}", mins, rem), time_col);

            let positions = [(6, 7), (52, 7), (164, 7), (210, 7)];
            for (i, &(x, y)) in positions.iter().enumerate() {
                if let Some(p) = self.players.get(i) {
                    fb.draw_hud_head(i, x, y);
                    fb.draw_hud_digit((p.wins.min(9)) as u8, x + 20, y);
                }
            }
        } else {
            // Story Mode HUD: P1 head + tall SNES lives & SC + tall score digits | Clock + timer | Stage / P2
            if let Some(p1) = self.players.first() {
                fb.draw_hud_head(0, 4, 7);
                fb.draw_hud_digit((p1.lives.min(9)) as u8, 22, 7);
                fb.draw_hud_sc(32, 7);
                let sc = p1.score.min(999_999);
                for d in 0..6 {
                    let div = 10u32.pow(5 - d);
                    let digit = ((sc / div) % 10) as u8;
                    fb.draw_hud_digit(digit, 50 + d as i32 * 8, 7);
                }
            }

            fb.draw_hud_clock(clock_phase, 102, 7);
            fb.fill_rect(120, 9, 36, 12, RGB_BLACK);
            let time_col = if secs <= 60 { RGB_RED } else { RGB_WHITE };
            fb.draw_text(122, 11, &format!("{}:{:02}", mins, rem), time_col);

            if let Some(p2) = self.players.get(1) {
                fb.draw_hud_head(1, 160, 7);
                fb.draw_hud_digit((p2.lives.min(9)) as u8, 178, 7);
                let sc = p2.score.min(999_999);
                for d in 0..6 {
                    let div = 10u32.pow(5 - d);
                    let digit = ((sc / div) % 10) as u8;
                    fb.draw_hud_digit(digit, 190 + d as i32 * 8, 7);
                }
            } else {
                let w = self.story_stage_idx / 8 + 1;
                let s = self.story_stage_idx % 8 + 1;
                fb.fill_rect(166, 9, 82, 12, RGB_BLACK);
                fb.draw_text(170, 11, &format!("STG {}-{}", w, s), RGB_WHITE);
            }
        }
    }

    fn render_playfield(&self, fb: &mut Framebuffer) {
        let ts = self.stage_def.tileset_id;

        // 1. Background tiles + borders + dynamic SNES shadows + soft blocks
        for r in 0..GRID_H {
            for c in 0..GRID_W {
                let dx = FIELD_ORIGIN_X + c as i32 * 16;
                let dy = FIELD_ORIGIN_Y + r as i32 * 16;
                let is_interior =
                    c >= PLAY_MIN_C && c <= PLAY_MAX_C && r >= PLAY_MIN_R && r <= PLAY_MAX_R;

                if !is_interior {
                    fb.draw_bg_tile(ts, self.structure.tile_id[r][c], dx, dy, self.structure.hflip[r][c]);
                    continue;
                }

                let above = if r > 0 { self.cells[r - 1][c] } else { CellKind::HardBlock };
                match self.cells[r][c] {
                    CellKind::HardBlock => {
                        fb.draw_bg_tile(ts, TILE_HARDBLOCK, dx, dy, false);
                    }
                    CellKind::SoftBlock => {
                        let tid = if above == CellKind::HardBlock {
                            TILE_SOFTBLOCK_SHADED
                        } else {
                            TILE_SOFTBLOCK
                        };
                        fb.draw_bg_tile(ts, tid, dx, dy, false);
                    }
                    CellKind::Crumbling(t) => {
                        let frame = ((t as usize) / 4).min(5);
                        let tid = 0x60 + (frame as u8) * 2;
                        fb.draw_bg_tile(ts, tid, dx, dy, false);
                    }
                    CellKind::Empty => {
                        // Preserve authentic special floor tiles from level_structures/*.def
                        // (e.g. Belt Zone conveyors 0x48..0x4E, Warp Zone pads 0x26)
                        let base_tid = self.structure.tile_id[r][c];
                        let is_special_floor = base_tid != TILE_EMPTY
                            && base_tid != TILE_EMPTY_SOFT_SHADED
                            && base_tid != TILE_EMPTY_HARD_SHADED
                            && base_tid != TILE_HARDBLOCK;
                        let tid = if is_special_floor {
                            base_tid
                        } else {
                            match above {
                                CellKind::HardBlock => TILE_EMPTY_HARD_SHADED,
                                CellKind::SoftBlock => TILE_EMPTY_SOFT_SHADED,
                                _ => TILE_EMPTY,
                            }
                        };
                        fb.draw_bg_tile(ts, tid, dx, dy, false);
                    }
                }
            }
        }

        // Jump Zone trampolines from authentic trampoline_and_crane.png
        if self.mode == GameMode::Battle && self.battle_zone_idx == 3 {
            for &(tc, tr) in &[(5, 3), (11, 3), (5, 9), (11, 9)] {
                let dx = FIELD_ORIGIN_X + tc * 16;
                let dy = FIELD_ORIGIN_Y + tr * 16;
                fb.blit_sprite_tinted(SHEET_TRAMPOLINE, 0, 0, 16, 16, dx, dy, false, false, None, true);
            }
        }

        // 2. Revealed items & Exit Portal
        let flash_row = ((self.frame / 10) % 2) as usize;
        for r in PLAY_MIN_R..=PLAY_MAX_R {
            for c in PLAY_MIN_C..=PLAY_MAX_C {
                if let Some(item) = self.revealed_items[r][c] {
                    let dx = FIELD_ORIGIN_X + c as i32 * 16;
                    let dy = FIELD_ORIGIN_Y + r as i32 * 16;
                    let (bc, br) = item.bonus_sheet_pos();
                    let row_idx = if item == ItemKind::Exit && !self.exit_open {
                        br
                    } else {
                        br + flash_row
                    };
                    fb.blit_sprite_tinted(
                        SHEET_BONUSES,
                        bc * 16,
                        row_idx * 16,
                        16,
                        16,
                        dx,
                        dy,
                        false,
                        false,
                        if item == ItemKind::Exit && self.exit_open && flash_row == 1 {
                            Some(RGB_CYAN)
                        } else {
                            None
                        },
                        true,
                    );
                }
            }
        }

        // 3. Bombs
        for b in &self.bombs {
            let sheet = if b.red { SHEET_RED_BOMB } else { SHEET_BOMB };
            let pulse = ((self.frame / 8) % 4) as usize;
            let frame_col = [1usize, 2, 3, 2][pulse];
            let lift = if b.bounce_timer > 0 {
                let p = (b.bounce_timer as f32 / 18.0) * std::f32::consts::PI;
                (p.sin() * 12.0) as i32
            } else {
                0
            };
            let dx = FIELD_ORIGIN_X + b.x as i32 - 8;
            let dy = FIELD_ORIGIN_Y + b.y as i32 - 8 - lift;
            fb.blit_sprite_tinted(sheet, frame_col * 16, 16, 16, 16, dx, dy, false, false, None, true);
        }

        // 4. Flames (authentic directional cross-flames from bomb_and_explosions.png)
        for f in &self.flames {
            let dx = FIELD_ORIGIN_X + f.col as i32 * 16;
            let dy = FIELD_ORIGIN_Y + f.row as i32 * 16;
            // Stage 0 (thin) .. 3 (peak) -> back to 0
            let intensity = match f.timer {
                20..=24 => 2,
                12..=19 => 3,
                6..=11 => 1,
                _ => 0,
            };
            let (sx, sy, hflip, vflip) = match f.kind {
                FlameKind::Center => ((3 - intensity) * 16 + 64, 32, false, false),
                FlameKind::Horiz => (0, if intensity >= 2 { 32 } else if intensity == 1 { 48 } else { 64 }, false, false),
                FlameKind::Vert => (if intensity >= 2 { 32 } else { 48 }, 64, false, false),
                FlameKind::TipLeft => (intensity * 16, 0, false, false),
                FlameKind::TipRight => (intensity * 16, 0, true, false),
                FlameKind::TipUp => (64 + intensity * 16, 16, false, false),
                FlameKind::TipDown => (64 + intensity * 16, 16, false, true),
            };
            fb.blit_sprite_tinted(SHEET_EXPLOSIONS, sx, sy, 16, 16, dx, dy, hflip, vflip, None, true);
        }

        // 5. Enemies & Bosses
        for e in &self.enemies {
            if !e.alive {
                if e.death_timer > 0 {
                    let dx = FIELD_ORIGIN_X + e.x as i32 - 8;
                    let dy = FIELD_ORIGIN_Y + e.y as i32 - 8;
                    let pf = ((32 - e.death_timer) / 8).min(3) as usize;
                    fb.blit_sprite_tinted(SHEET_BOMB, pf * 16, 0, 16, 16, dx, dy, false, false, None, true);
                }
                continue;
            }
            let sheet = enemy_sheet(e.enemy_id);
            let tint = if e.hit_flash > 0 && (e.hit_flash / 3) % 2 == 0 {
                Some(RGB_WHITE)
            } else {
                None
            };
            if e.is_boss() {
                let bob = ((e.anim_tick / 12) % 2) as i32 * 2;
                if e.enemy_id == 33 {
                    // Spiderer (W4 Boss): assemble symmetrical mechanical spider face + legs
                    let cx = FIELD_ORIGIN_X + e.x as i32;
                    let cy = FIELD_ORIGIN_Y + e.y as i32 - bob;
                    fb.blit_sprite_tinted(sheet, 32, 48, 32, 16, cx - 24, cy + 4, false, false, tint, true);
                    fb.blit_sprite_tinted(sheet, 32, 48, 32, 16, cx - 8, cy + 4, true, false, tint, true);
                    fb.blit_sprite_tinted(sheet, 0, 0, 16, 16, cx - 16, cy - 12, false, false, tint, true);
                    fb.blit_sprite_tinted(sheet, 0, 0, 16, 16, cx, cy - 12, true, false, tint, true);
                } else {
                    let (sx, sy, sw, sh) = match e.enemy_id {
                        30 => (8usize, 64usize, 48usize, 32usize), // Bigaron full torso & head
                        31 => (8, 64, 48, 32),                     // Clown Mask face
                        34 => (16, 0, 16, 24),                     // Mecha Bomberman
                        35 => {
                            // Carat Diamond (W6 Final Boss): full 16x32 purple-cloaked top-hat body
                            let frame_x = if (e.anim_tick / 14) % 2 == 0 { 0 } else { 16 };
                            (frame_x, 16, 16, 32)
                        }
                        _ => (0, 0, 32, 32),
                    };
                    let dx = FIELD_ORIGIN_X + e.x as i32 - (sw as i32 / 2);
                    let dy = FIELD_ORIGIN_Y + e.y as i32 - (sh as i32 / 2) - 4;
                    fb.blit_sprite_tinted(sheet, sx, sy, sw, sh, dx, dy - bob, e.dir == Dir::Right, false, tint, true);
                }
                // Boss HP bar above boss
                let bar_w = 28;
                let fill_w = (bar_w * e.hp.max(0)) / e.max_hp.max(1);
                let bx = FIELD_ORIGIN_X + e.x as i32 - bar_w / 2;
                let by = FIELD_ORIGIN_Y + e.y as i32 - 24;
                fb.fill_rect(bx, by, bar_w, 4, RGB_BLACK);
                fb.fill_rect(bx, by, fill_w, 4, RGB_RED);
            } else {
                let dx = FIELD_ORIGIN_X + e.x as i32 - 8;
                let dy = FIELD_ORIGIN_Y + e.y as i32 - 10;
                let fcol = ((e.anim_tick / 10) % 2) as usize;
                match e.enemy_id {
                    1 => {
                        // Propene: lower body/shadow + spinning propeller
                        fb.blit_sprite_tinted(sheet, 0, 40, 16, 8, dx, dy + 11, false, false, tint, true);
                        fb.blit_sprite_tinted(sheet, fcol * 16, 0, 16, 16, dx, dy, e.dir == Dir::Right, false, tint, true);
                    }
                    2 => {
                        // Denkyun: shadow + 3-frame glowing bulb
                        let df = ((e.anim_tick / 10) % 3) as usize;
                        fb.blit_sprite_tinted(sheet, 48, 0, 16, 16, dx, dy + 5, false, false, None, true);
                        fb.blit_sprite_tinted(sheet, df * 16, 16, 16, 16, dx, dy, false, false, tint, true);
                    }
                    3 => {
                        // Starnuts: animated flapping ear frames
                        let sf = ((e.anim_tick / 8) % 3) as usize;
                        fb.blit_sprite_tinted(sheet, 16 + sf * 16, 32, 16, 16, dx, dy, e.dir == Dir::Right, false, tint, true);
                    }
                    4 => {
                        // Bakuda: walking bomb with glowing eyes
                        let bf = ((e.anim_tick / 9) % 3) as usize;
                        fb.blit_sprite_tinted(sheet, bf * 16, 32, 16, 16, dx, dy, e.dir == Dir::Right, false, tint, true);
                    }
                    5 => {
                        // Pakupa: 4-frame chomping bomb-eater
                        let pf = ((e.anim_tick / 8) % 4) as usize;
                        fb.blit_sprite_tinted(sheet, pf * 16, 0, 16, 16, dx, dy, e.dir == Dir::Right, false, tint, true);
                    }
                    6 => {
                        // Senshiyan: full 32x32 green tank!
                        let (sx, sy) = match e.dir {
                            Dir::Up => (32, 0),
                            Dir::Down => (0, 32),
                            _ => (0, 0),
                        };
                        fb.blit_sprite_tinted(
                            sheet,
                            sx,
                            sy,
                            32,
                            32,
                            FIELD_ORIGIN_X + e.x as i32 - 16,
                            FIELD_ORIGIN_Y + e.y as i32 - 20,
                            e.dir == Dir::Right,
                            false,
                            tint,
                            true,
                        );
                    }
                    _ => {
                        fb.blit_sprite_tinted(sheet, fcol * 16, 0, 16, 16, dx, dy, e.dir == Dir::Right, false, tint, true);
                    }
                }
            }
        }

        // 6. Players (sorted by Y for proper 2.5D overlap)
        let mut p_order: Vec<usize> = (0..self.players.len()).collect();
        p_order.sort_by(|&a, &b| {
            self.players[a]
                .y
                .partial_cmp(&self.players[b].y)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        for idx in p_order {
            let p = &self.players[idx];
            let sheet = SHEET_BOMBERMAN_WHITE + (p.id % 4);
            let dx = FIELD_ORIGIN_X + p.x as i32 - 8;
            let dy = FIELD_ORIGIN_Y + p.y as i32 - 16;

            if !p.alive {
                if p.death_timer > 0 {
                    let spin = ((50 - p.death_timer) / 6) % 4;
                    if spin < 3 {
                        fb.blit_sprite_tinted(sheet, 0, 96, 16, 24, dx, dy, spin % 2 == 1, false, Some(RGB_RED), true);
                    } else {
                        let pf = ((50 - p.death_timer) / 12).min(3) as usize;
                        fb.blit_sprite_tinted(SHEET_BOMB, pf * 16, 0, 16, 16, dx, dy + 6, false, false, None, true);
                    }
                }
                continue;
            }

            let step = if p.moving { ((p.anim_tick / 7) % 4) as usize } else { 1 };
            // Use only verified complete 16x24 frames from bomberman.png (no half-head rows!)
            let (sx, sy, hflip, bob) = match p.dir {
                Dir::Down => ([0usize, 16, 32, 16][step], 0, false, 0),
                Dir::Up => ([0usize, 48, 16, 48][step], if step % 2 == 1 { 0 } else { 32 }, false, 0),
                Dir::Left => (
                    if step % 2 == 0 { 48 } else { 32 },
                    32,
                    false,
                    if step == 2 { 1 } else { 0 },
                ),
                Dir::Right => (
                    if step % 2 == 0 { 48 } else { 32 },
                    32,
                    true,
                    if step == 2 { 1 } else { 0 },
                ),
            };

            let tint = if p.curse != SkullCurse::None && (self.frame / 6) % 2 == 0 {
                Some(RGB_PURPLE)
            } else if p.invuln_timer > 0 && (self.frame / 4) % 2 == 0 {
                Some(RGB_YELLOW)
            } else {
                None
            };
            fb.blit_sprite_tinted(sheet, sx, sy, 16, 24, dx, dy - bob, hflip, false, tint, true);
        }

        // 7. Zone foreground overlays (authentic Tunnel Zone overlay & Light Zone darkness)
        if self.mode == GameMode::Battle && self.battle_zone_idx == 5 {
            // Authentic SNES Tunnel Zone bridges/roofs assembled from tunnel_zone_overlay_tilemap.def
            fb.blit_sprite(SHEET_TUNNEL_OVERLAY, 0, 0, 256, 192, 0, HUD_H, false, false);
        } else if self.mode == GameMode::Battle && self.battle_zone_idx == 8 {
            // Light Zone darkness with dynamic light pools around players and flames
            for py in HUD_H..(SCREEN_H as i32) {
                for px in 0..(SCREEN_W as i32) {
                    let mut lit = false;
                    for p in &self.players {
                        if !p.alive {
                            continue;
                        }
                        let sx = FIELD_ORIGIN_X + p.x as i32;
                        let sy = FIELD_ORIGIN_Y + p.y as i32;
                        let d2 = (px - sx) * (px - sx) + (py - sy) * (py - sy);
                        if d2 < 34 * 34 {
                            lit = true;
                            break;
                        }
                    }
                    if !lit {
                        for f in &self.flames {
                            let sx = FIELD_ORIGIN_X + f.col as i32 * 16 + 8;
                            let sy = FIELD_ORIGIN_Y + f.row as i32 * 16 + 8;
                            let d2 = (px - sx) * (px - sx) + (py - sy) * (py - sy);
                            if d2 < 40 * 40 {
                                lit = true;
                                break;
                            }
                        }
                    }
                    if !lit {
                        fb.blend_pixel(px, py, RGB_BLACK, 200);
                    }
                }
            }
        }

        // 8. Floating popups
        for pop in &self.popups {
            let x = FIELD_ORIGIN_X + pop.x as i32 - (pop.text.len() as i32 * 4);
            let y = FIELD_ORIGIN_Y + pop.y as i32;
            fb.draw_text(x, y, &pop.text, pop.color);
        }
    }

    fn render_stage_intro_overlay(&self, fb: &mut Framebuffer) {
        if self.mode == GameMode::Battle {
            let z = BATTLE_ZONE_NAMES[self.battle_zone_idx % BATTLE_ZONE_NAMES.len()];
            self.render_banner_box(fb, "BATTLE MODE", z, RGB_YELLOW);
        } else {
            let w = self.story_stage_idx / 8;
            let s = self.story_stage_idx % 8 + 1;
            let title = format!("STAGE {}-{}", w + 1, s);
            let sub = WORLD_NAMES[w.min(5)];
            self.render_banner_box(fb, &title, sub, RGB_YELLOW);
        }
    }

    fn render_pause_overlay(&self, fb: &mut Framebuffer) {
        fb.fill_rect_alpha(56, 72, 144, 88, RGB_BLACK, 215);
        fb.stroke_rect(56, 72, 144, 88, RGB_GOLD);
        // Authentic SNES PAUSE! banner from bg3_tileset.png
        fb.draw_hud_pause_banner(96, 80);
        let opts = ["RESUME", "RESTART STAGE", "QUIT TO TITLE"];
        for (i, o) in opts.iter().enumerate() {
            let y = 106 + i as i32 * 16;
            let sel = i == self.pause_cursor;
            if sel {
                fb.draw_text(66, y, ">", RGB_YELLOW);
            }
            fb.draw_text(78, y, o, if sel { RGB_YELLOW } else { RGB_WHITE });
        }
    }

    fn render_battle_round_overlay(&self, fb: &mut Framebuffer) {
        let names = ["WHITE WINS!", "BLACK WINS!", "BLUE WINS!", "RED WINS!"];
        let title = match self.round_winner {
            Some(id) => names[id % 4],
            None => "DRAW GAME!",
        };
        let sub = format!("FIRST TO {} WINS", self.settings.battle_wins_target);
        self.render_banner_box(fb, title, &sub, RGB_YELLOW);
    }

    fn render_battle_champion(&self, fb: &mut Framebuffer) {
        fb.clear(0x0010_1C38);
        let winner = self
            .players
            .iter()
            .max_by_key(|p| p.wins)
            .map(|p| p.id)
            .unwrap_or(0);
        let names = ["WHITE BOMBERMAN", "BLACK BOMBERMAN", "BLUE BOMBERMAN", "RED BOMBERMAN"];
        fb.draw_text_centered(28, "GRAND CHAMPION!", RGB_GOLD);
        fb.draw_text_centered(52, names[winner % 4], RGB_YELLOW);
        fb.blit_sprite(SHEET_BOMBERMAN_WHITE + (winner % 4), 16, 0, 16, 24, 120, 88, false, false);
        fb.draw_text_centered(140, "CONGRATULATIONS!", RGB_CYAN);
        fb.draw_text_centered(186, "PRESS ENTER FOR TITLE", RGB_WHITE);
    }

    fn render_story_victory(&self, fb: &mut Framebuffer) {
        fb.clear(0x000E_1830);
        fb.draw_text_centered(28, "PEACE RESTORED!", RGB_GOLD);
        fb.draw_text_centered(52, "YOU CLEARED ALL 6 WORLDS!", RGB_YELLOW);
        fb.blit_sprite(SHEET_BOMBERMAN_WHITE, 16, 0, 16, 24, 120, 88, false, false);
        let total: u32 = self.players.iter().map(|p| p.score).sum();
        fb.draw_text_centered(136, &format!("FINAL SCORE: {:06}", total), RGB_CYAN);
        fb.draw_text_centered(184, "PRESS ENTER FOR TITLE", RGB_WHITE);
    }

    fn render_banner_box(&self, fb: &mut Framebuffer, title: &str, sub: &str, title_col: u32) {
        fb.fill_rect_alpha(24, 86, 208, 52, RGB_BLACK, 215);
        fb.stroke_rect(24, 86, 208, 52, RGB_GOLD);
        fb.draw_text_centered(98, title, title_col);
        fb.draw_text_centered(118, sub, RGB_WHITE);
    }
}

fn apply_dir_to_ctrl(ctrl: &mut PlayerControls, dir: Dir) {
    match dir {
        Dir::Up => ctrl.up = true,
        Dir::Down => ctrl.down = true,
        Dir::Left => ctrl.left = true,
        Dir::Right => ctrl.right = true,
    }
}

fn build_sudden_death_spiral() -> Vec<(usize, usize)> {
    let mut path = Vec::new();
    let (mut left, mut right) = (PLAY_MIN_C as i32, PLAY_MAX_C as i32);
    let (mut top, mut bottom) = (PLAY_MIN_R as i32, PLAY_MAX_R as i32);
    while left <= right && top <= bottom {
        for c in left..=right {
            path.push((c as usize, top as usize));
        }
        top += 1;
        for r in top..=bottom {
            path.push((right as usize, r as usize));
        }
        right -= 1;
        if top <= bottom {
            for c in (left..=right).rev() {
                path.push((c as usize, bottom as usize));
            }
            bottom -= 1;
        }
        if left <= right {
            for r in (top..=bottom).rev() {
                path.push((left as usize, r as usize));
            }
            left += 1;
        }
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_can_place_bomb_walk_away_and_detonate() {
        let audio = AudioEngine::new(0.0);
        let mut game = Game::new(UserSettings::default());
        game.start_story(false, 0, &audio);
        game.enter_playing_immediately(&audio);
        let empty = InputState::new();
        let start_x = game.players[0].x;

        // Place bomb on frame 0, then walk right for 20 frames
        for f in 0..20 {
            let mut c0 = PlayerControls::default();
            c0.right = true;
            c0.bomb = f == 0;
            c0.bomb_pressed = f == 0;
            game.update(
                &empty,
                [c0, PlayerControls::default(), PlayerControls::default(), PlayerControls::default()],
                &audio,
            );
        }
        assert_eq!(game.bombs.len(), 1, "Bomb should be placed");
        assert!(
            game.players[0].x - start_x > 20.0,
            "Player got stuck on their own bomb! moved only {} px",
            game.players[0].x - start_x
        );
        assert!(
            game.players[0].standing_bomb.is_none(),
            "standing_bomb should clear once bounding box leaves tile"
        );

        // Advance until bomb detonates
        let mut saw_flames = false;
        for _ in 0..160 {
            game.update(&empty, [PlayerControls::default(); 4], &audio);
            if !game.flames.is_empty() {
                saw_flames = true;
            }
        }
        assert!(saw_flames, "Bomb never detonated!");
    }

    #[test]
    fn all_48_story_and_12_battle_stages_load_and_render() {
        let audio = AudioEngine::new(0.0);
        let mut game = Game::new(UserSettings::default());
        let mut fb = Framebuffer::new();
        for st in 0..story_stage_count() {
            game.start_story(false, st, &audio);
            game.enter_playing_immediately(&audio);
            // Verify EVERY enemy spawns on an empty open tile (never stuck inside blocks!)
            for e in &game.enemies {
                let (ec, er) = e.tile();
                assert_eq!(
                    game.cells[er][ec],
                    CellKind::Empty,
                    "Enemy {} on stage {} spawned inside {:?}",
                    e.enemy_id,
                    st + 1,
                    game.cells[er][ec]
                );
            }
            game.render(&mut fb);
        }
        for z in 0..battle_stage_count() {
            game.start_battle(z, &audio);
            game.enter_playing_immediately(&audio);
            game.render(&mut fb);
        }
    }
}
