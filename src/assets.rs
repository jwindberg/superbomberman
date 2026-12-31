//! Embedded authentic SNES Super Bomberman (1993 Hudson Soft) assets.
//!
//! Extracted from `reference/superbomberman/` by `tools/extract_assets.py`:
//! - `tilesets.rgba`: 15 authentic 128×80 RGBA32 background tilesets
//! - `structures.bin`: 17 authentic 17×13 level collision masks + tilemaps
//! - `sprites.bin`: 40 authentic RGBA32 sprite sheets (4 Bombermen, bombs, explosions,
//!   power-ups, HUD font/icons, title logo, 23 enemies, 6 world bosses)
//! - `stages.bin`: All 48 Story Mode stages (Worlds 1–6) + all 12 Battle Mode zones

#![allow(dead_code)]

pub const TILESETS_RAW: &[u8] = include_bytes!("../assets/tilesets.rgba");
pub const STRUCTURES_RAW: &[u8] = include_bytes!("../assets/structures.bin");
pub const SPRITES_RAW: &[u8] = include_bytes!("../assets/sprites.bin");
pub const STAGES_RAW: &[u8] = include_bytes!("../assets/stages.bin");

pub const TILESET_W: usize = 128;
pub const TILESET_H: usize = 80;
pub const TILESET_BYTES: usize = TILESET_W * TILESET_H * 4;
pub const NUM_TILESETS: usize = 15;

pub const GRID_W: usize = 17;
pub const GRID_H: usize = 13;
pub const STRUCT_BYTES: usize = GRID_W * GRID_H * 3;

// Sprite sheet indices (must match tools/extract_assets.py SPRITE_SHEETS order)
pub const SHEET_BOMBERMAN_WHITE: usize = 0;
pub const SHEET_BOMBERMAN_BLACK: usize = 1;
pub const SHEET_BOMBERMAN_BLUE: usize = 2;
pub const SHEET_BOMBERMAN_RED: usize = 3;
pub const SHEET_BOMB: usize = 4;
pub const SHEET_RED_BOMB: usize = 5;
pub const SHEET_EXPLOSIONS: usize = 6;
pub const SHEET_BONUSES: usize = 7;
pub const SHEET_BG3_HUD: usize = 8;
pub const SHEET_TITLE_LOGO: usize = 9;
pub const SHEET_TRAMPOLINE: usize = 10;

pub const SHEET_ENEMY_BASE: usize = 11; // enemy_id 1..=23 -> 10 + enemy_id
pub const SHEET_BOSS_BASE: usize = 34;  // enemy_id 30..=35 -> 34 + (enemy_id - 30)
pub const SHEET_TITLE_BG: usize = 40;
pub const SHEET_TUNNEL_OVERLAY: usize = 41;
pub const SHEET_WORLD_MAP: usize = 42;
pub const SHEET_MENU_FONT: usize = 43;
pub const SHEET_BOMBERMAN_MINI: usize = 44;

#[derive(Clone, Copy, Debug)]
pub struct SpriteSheet<'a> {
    pub w: usize,
    pub h: usize,
    pub rgba: &'a [u8],
}

pub fn sprite_sheet(index: usize) -> SpriteSheet<'static> {
    let count = u16::from_le_bytes([SPRITES_RAW[0], SPRITES_RAW[1]]) as usize;
    let idx = index.min(count.saturating_sub(1));
    let hdr_off = 2 + idx * 8;
    let w = u16::from_le_bytes([SPRITES_RAW[hdr_off], SPRITES_RAW[hdr_off + 1]]) as usize;
    let h = u16::from_le_bytes([SPRITES_RAW[hdr_off + 2], SPRITES_RAW[hdr_off + 3]]) as usize;
    let data_off = u32::from_le_bytes([
        SPRITES_RAW[hdr_off + 4],
        SPRITES_RAW[hdr_off + 5],
        SPRITES_RAW[hdr_off + 6],
        SPRITES_RAW[hdr_off + 7],
    ]) as usize;
    let blob_start = 2 + count * 8 + data_off;
    let blob_end = blob_start + w * h * 4;
    SpriteSheet {
        w,
        h,
        rgba: &SPRITES_RAW[blob_start..blob_end],
    }
}

pub fn tileset_rgba(tileset_id: usize) -> &'static [u8] {
    let id = tileset_id.min(NUM_TILESETS - 1);
    let start = id * TILESET_BYTES;
    &TILESETS_RAW[start..start + TILESET_BYTES]
}

#[derive(Clone, Copy, Debug)]
pub struct LevelStructure {
    pub solid: [[bool; GRID_W]; GRID_H],
    pub tile_id: [[u8; GRID_W]; GRID_H],
    pub hflip: [[bool; GRID_W]; GRID_H],
}

pub fn load_structure(struct_id: usize) -> LevelStructure {
    let count = STRUCTURES_RAW.len() / STRUCT_BYTES;
    let id = struct_id.min(count.saturating_sub(1));
    let base = id * STRUCT_BYTES;
    let mut solid = [[false; GRID_W]; GRID_H];
    let mut tile_id = [[0x08u8; GRID_W]; GRID_H];
    let mut hflip = [[false; GRID_W]; GRID_H];

    for r in 0..GRID_H {
        for c in 0..GRID_W {
            solid[r][c] = STRUCTURES_RAW[base + r * GRID_W + c] != 0;
        }
    }
    let tile_base = base + GRID_W * GRID_H;
    for r in 0..GRID_H {
        for c in 0..GRID_W {
            let off = tile_base + (r * GRID_W + c) * 2;
            tile_id[r][c] = STRUCTURES_RAW[off];
            hflip[r][c] = STRUCTURES_RAW[off + 1] != 0;
        }
    }
    LevelStructure {
        solid,
        tile_id,
        hflip,
    }
}

#[derive(Clone, Debug)]
pub struct StageDef {
    pub tileset_id: usize,
    pub struct_id: usize,
    pub extra_hard_blocks: usize,
    pub soft_blocks: usize,
    pub enemies: Vec<u8>,
    pub items: Vec<u8>,
}

const STAGE_RECORD_SIZE: usize = 4 + 1 + 12 + 1 + 24;

pub fn story_stage_count() -> usize {
    STAGES_RAW[0] as usize
}

pub fn battle_stage_count() -> usize {
    STAGES_RAW[1] as usize
}

fn read_stage_record(record_idx: usize) -> StageDef {
    let off = 2 + record_idx * STAGE_RECORD_SIZE;
    let tileset_id = STAGES_RAW[off] as usize;
    let struct_id = STAGES_RAW[off + 1] as usize;
    let extra_hard_blocks = STAGES_RAW[off + 2] as usize;
    let soft_blocks = STAGES_RAW[off + 3] as usize;
    let enemy_count = (STAGES_RAW[off + 4] as usize).min(12);
    let enemies = STAGES_RAW[off + 5..off + 5 + enemy_count].to_vec();
    let item_count = (STAGES_RAW[off + 17] as usize).min(24);
    let items = STAGES_RAW[off + 18..off + 18 + item_count].to_vec();
    StageDef {
        tileset_id,
        struct_id,
        extra_hard_blocks,
        soft_blocks,
        enemies,
        items,
    }
}

pub fn load_story_stage(index: usize) -> StageDef {
    let count = story_stage_count();
    read_stage_record(index.min(count.saturating_sub(1)))
}

pub fn load_battle_stage(index: usize) -> StageDef {
    let story_n = story_stage_count();
    let battle_n = battle_stage_count();
    read_stage_record(story_n + index.min(battle_n.saturating_sub(1)))
}

pub const BATTLE_ZONE_NAMES: [&str; 12] = [
    "NORMAL ZONE",
    "WESTERN ZONE",
    "BOMB ZONE",
    "JUMP ZONE",
    "BELT ZONE",
    "TUNNEL ZONE",
    "DUEL ZONE",
    "FLOWER ZONE",
    "LIGHT ZONE",
    "POWER ZONE",
    "WARP ZONE",
    "SPEED ZONE",
];

pub const WORLD_NAMES: [&str; 6] = [
    "WORLD 1: PEACE TOWN",
    "WORLD 2: AMUSEMENT PARK",
    "WORLD 3: ROBOT FACTORY",
    "WORLD 4: LIGHT DOME",
    "WORLD 5: BATTLE ARENA",
    "WORLD 6: DIAMOND TOWER",
];

pub fn enemy_sheet(enemy_id: u8) -> usize {
    if enemy_id >= 30 {
        SHEET_BOSS_BASE + ((enemy_id - 30) as usize).min(5)
    } else if enemy_id >= 1 {
        SHEET_ENEMY_BASE + ((enemy_id - 1) as usize).min(22)
    } else {
        SHEET_ENEMY_BASE
    }
}
