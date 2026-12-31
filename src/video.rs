//! Authentic SNES 256×224 software raster framebuffer for Super Bomberman.
//!
//! Screen layout:
//! - `y = 0..32`: Classic SNES orange/black HUD bar (scores, lives, clock, stage/wins)
//! - `y = 32..224`: 17×13 tile playfield rendered at `(-8, 24)` (24px left/right border,
//!   13×11 playable 16×16 tiles, 8px top/bottom visible border)
//! - Optional authentic CRT scanlines when presenting to the host window

#![allow(dead_code)]

use std::fs::File;
use std::io::Write;

use crate::assets::{
    SHEET_BG3_HUD, SHEET_MENU_FONT, SpriteSheet, TILESET_W, sprite_sheet, tileset_rgba,
};

pub const SCREEN_W: usize = 256;
pub const SCREEN_H: usize = 224;
pub const HUD_H: i32 = 32;
pub const FIELD_ORIGIN_X: i32 = -8;
pub const FIELD_ORIGIN_Y: i32 = 24;

pub const RGB_BLACK: u32 = 0x0000_0000;
pub const RGB_WHITE: u32 = 0x00F8_F8F8;
pub const RGB_YELLOW: u32 = 0x00FF_EE30;
pub const RGB_GOLD: u32 = 0x00FF_B820;
pub const RGB_ORANGE: u32 = 0x00F0_7818;
pub const RGB_HUD_ORANGE: u32 = 0x00E8_7000;
pub const RGB_HUD_DARK: u32 = 0x0088_3800;
pub const RGB_RED: u32 = 0x00F0_2828;
pub const RGB_BLUE: u32 = 0x0030_80FF;
pub const RGB_CYAN: u32 = 0x0040_E8FF;
pub const RGB_GREEN: u32 = 0x0030_E048;
pub const RGB_PURPLE: u32 = 0x00C8_50FF;
pub const RGB_GREY: u32 = 0x00A8_A8B8;
pub const RGB_DARK_GREY: u32 = 0x0040_4458;

pub struct Framebuffer {
    pub pixels: Vec<u32>,
    pub scanlines: bool,
}

impl Framebuffer {
    pub fn new() -> Self {
        Self {
            pixels: vec![0; SCREEN_W * SCREEN_H],
            scanlines: true,
        }
    }

    pub fn clear(&mut self, rgb: u32) {
        self.pixels.fill(rgb);
    }

    #[inline]
    pub fn set_pixel(&mut self, x: i32, y: i32, rgb: u32) {
        if x >= 0 && (x as usize) < SCREEN_W && y >= 0 && (y as usize) < SCREEN_H {
            self.pixels[(y as usize) * SCREEN_W + (x as usize)] = rgb;
        }
    }

    #[inline]
    pub fn blend_pixel(&mut self, x: i32, y: i32, rgb: u32, alpha: u8) {
        if x < 0 || (x as usize) >= SCREEN_W || y < 0 || (y as usize) >= SCREEN_H {
            return;
        }
        let idx = (y as usize) * SCREEN_W + (x as usize);
        let dst = self.pixels[idx];
        let a = alpha as u32;
        let ia = 255 - a;
        let r = (((rgb >> 16) & 0xFF) * a + ((dst >> 16) & 0xFF) * ia) / 255;
        let g = (((rgb >> 8) & 0xFF) * a + ((dst >> 8) & 0xFF) * ia) / 255;
        let b = ((rgb & 0xFF) * a + (dst & 0xFF) * ia) / 255;
        self.pixels[idx] = (r << 16) | (g << 8) | b;
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32) {
        let x0 = x.max(0) as usize;
        let y0 = y.max(0) as usize;
        let x1 = (x + w).min(SCREEN_W as i32).max(0) as usize;
        let y1 = (y + h).min(SCREEN_H as i32).max(0) as usize;
        for py in y0..y1 {
            let row = py * SCREEN_W;
            for px in x0..x1 {
                self.pixels[row + px] = rgb;
            }
        }
    }

    pub fn fill_rect_alpha(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32, alpha: u8) {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(SCREEN_W as i32);
        let y1 = (y + h).min(SCREEN_H as i32);
        for py in y0..y1 {
            for px in x0..x1 {
                self.blend_pixel(px, py, rgb, alpha);
            }
        }
    }

    pub fn stroke_rect(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32) {
        self.fill_rect(x, y, w, 1, rgb);
        self.fill_rect(x, y + h - 1, w, 1, rgb);
        self.fill_rect(x, y, 1, h, rgb);
        self.fill_rect(x + w - 1, y, 1, h, rgb);
    }

    /// Blit a 16×16 tile from one of the 15 authentic SNES background tilesets.
    /// `tile_id` follows the SNES 8×8-unit addressing used in `level_structures/*.def`:
    /// `src_x = (tile_id & 0x0F) * 8`, `src_y = (tile_id >> 4) * 8`.
    pub fn draw_bg_tile(
        &mut self,
        tileset_id: usize,
        tile_id: u8,
        dx: i32,
        dy: i32,
        hflip: bool,
    ) {
        let rgba = tileset_rgba(tileset_id);
        let sx = ((tile_id & 0x0F) as usize) * 8;
        let sy = ((tile_id >> 4) as usize) * 8;
        if sx + 16 > TILESET_W || sy + 16 > 80 {
            return;
        }
        for py in 0..16i32 {
            let ty = dy + py;
            if ty < HUD_H || ty >= SCREEN_H as i32 {
                continue;
            }
            let src_row = (sy + py as usize) * TILESET_W;
            let dst_row = (ty as usize) * SCREEN_W;
            for px in 0..16i32 {
                let tx = dx + px;
                if tx < 0 || tx >= SCREEN_W as i32 {
                    continue;
                }
                let src_px = if hflip { 15 - px as usize } else { px as usize };
                let off = (src_row + sx + src_px) * 4;
                let r = rgba[off] as u32;
                let g = rgba[off + 1] as u32;
                let b = rgba[off + 2] as u32;
                self.pixels[dst_row + tx as usize] = (r << 16) | (g << 8) | b;
            }
        }
    }

    /// Blit a rectangular region from a sprite sheet with alpha transparency and optional flipping.
    pub fn blit_sprite(
        &mut self,
        sheet_id: usize,
        sx: usize,
        sy: usize,
        sw: usize,
        sh: usize,
        dx: i32,
        dy: i32,
        hflip: bool,
        vflip: bool,
    ) {
        self.blit_sprite_tinted(sheet_id, sx, sy, sw, sh, dx, dy, hflip, vflip, None, false);
    }

    /// Blit a sprite region clipped to the playfield (below HUD) with optional flash/tint.
    pub fn blit_sprite_tinted(
        &mut self,
        sheet_id: usize,
        sx: usize,
        sy: usize,
        sw: usize,
        sh: usize,
        dx: i32,
        dy: i32,
        hflip: bool,
        vflip: bool,
        tint: Option<u32>,
        clip_hud: bool,
    ) {
        let sheet: SpriteSheet<'static> = sprite_sheet(sheet_id);
        let min_y = if clip_hud { HUD_H } else { 0 };
        for py in 0..sh {
            let ty = dy + py as i32;
            if ty < min_y || ty >= SCREEN_H as i32 {
                continue;
            }
            let src_y = sy + if vflip { sh - 1 - py } else { py };
            if src_y >= sheet.h {
                continue;
            }
            let src_row = src_y * sheet.w;
            let dst_row = (ty as usize) * SCREEN_W;
            for px in 0..sw {
                let tx = dx + px as i32;
                if tx < 0 || tx >= SCREEN_W as i32 {
                    continue;
                }
                let src_x = sx + if hflip { sw - 1 - px } else { px };
                if src_x >= sheet.w {
                    continue;
                }
                let off = (src_row + src_x) * 4;
                if sheet.rgba[off + 3] < 128 {
                    continue;
                }
                let mut r = sheet.rgba[off] as u32;
                let mut g = sheet.rgba[off + 1] as u32;
                let mut b = sheet.rgba[off + 2] as u32;
                if let Some(t) = tint {
                    let tr = (t >> 16) & 0xFF;
                    let tg = (t >> 8) & 0xFF;
                    let tb = t & 0xFF;
                    r = (r + tr) / 2;
                    g = (g + tg) / 2;
                    b = (b + tb) / 2;
                }
                self.pixels[dst_row + tx as usize] = (r << 16) | (g << 8) | b;
            }
        }
    }

    /// Blit an 8×8 glyph from `bg3_tileset.png` (authentic SNES Super Bomberman font).
    /// Transparent on dark red/black background pixels so text overlays cleanly.
    pub fn draw_hud_tile(&mut self, tile_col: usize, tile_row: usize, dx: i32, dy: i32) {
        let sheet = sprite_sheet(SHEET_BG3_HUD);
        let sx = tile_col * 8;
        let sy = tile_row * 8;
        for py in 0..8 {
            let ty = dy + py as i32;
            if ty < 0 || ty >= SCREEN_H as i32 {
                continue;
            }
            let src_row = (sy + py) * sheet.w;
            let dst_row = (ty as usize) * SCREEN_W;
            for px in 0..8 {
                let tx = dx + px as i32;
                if tx < 0 || tx >= SCREEN_W as i32 {
                    continue;
                }
                let off = (src_row + sx + px) * 4;
                let r = sheet.rgba[off] as u32;
                let g = sheet.rgba[off + 1] as u32;
                let b = sheet.rgba[off + 2] as u32;
                self.pixels[dst_row + tx as usize] = (r << 16) | (g << 8) | b;
            }
        }
    }

    /// Draw a 16×16 Bomberman HUD head icon from `bg3_tileset.png` (player 0..3: white, black, blue, red).
    pub fn draw_hud_head(&mut self, player_idx: usize, dx: i32, dy: i32) {
        let col = (player_idx % 4) * 2;
        self.draw_hud_tile(col, 6, dx, dy);
        self.draw_hud_tile(col + 1, 6, dx + 8, dy);
        self.draw_hud_tile(col, 7, dx, dy + 8);
        self.draw_hud_tile(col + 1, 7, dx + 8, dy + 8);
    }

    /// Draw the animated 16×16 HUD clock icon from `bg3_tileset.png` (phase 0..7).
    pub fn draw_hud_clock(&mut self, phase: usize, dx: i32, dy: i32) {
        let col = (phase % 8) * 2;
        self.draw_hud_tile(col, 12, dx, dy);
        self.draw_hud_tile(col + 1, 12, dx + 8, dy);
        self.draw_hud_tile(col, 13, dx, dy + 8);
        self.draw_hud_tile(col + 1, 13, dx + 8, dy + 8);
    }

    /// Draw an authentic SNES tall 8×16 HUD digit (0..9) from `bg3_tileset.png` rows 8..9.
    pub fn draw_hud_digit(&mut self, digit: u8, dx: i32, dy: i32) {
        // In bg3_tileset.png row 8..9, cols 6..15 are '1','2','3','4','5','6','7','8','9','0'
        let col = match digit % 10 {
            0 => 15,
            d => 5 + d as usize,
        };
        self.draw_hud_tile(col, 8, dx, dy);
        self.draw_hud_tile(col, 9, dx, dy + 8);
    }

    /// Draw the authentic SNES `SC` label (16×16) from `bg3_tileset.png` cols 4..5, rows 8..9.
    pub fn draw_hud_sc(&mut self, dx: i32, dy: i32) {
        self.draw_hud_tile(4, 8, dx, dy);
        self.draw_hud_tile(5, 8, dx + 8, dy);
        self.draw_hud_tile(4, 9, dx, dy + 8);
        self.draw_hud_tile(5, 9, dx + 8, dy + 8);
    }

    /// Draw the authentic SNES `PAUSE!` banner (64×16) from `bg3_tileset.png` cols 8..15, rows 14..15.
    pub fn draw_hud_pause_banner(&mut self, dx: i32, dy: i32) {
        for c in 0..8 {
            self.draw_hud_tile(8 + c, 14, dx + c as i32 * 8, dy);
            self.draw_hud_tile(8 + c, 15, dx + c as i32 * 8, dy + 8);
        }
    }

    /// Draw the authentic SNES golden-orange Title Menu text using `menu.png` (12px letter spacing).
    pub fn draw_menu_text(&mut self, x: i32, y: i32, text: &str) {
        let mut cx = x;
        for ch in text.chars() {
            let up = ch.to_ascii_uppercase();
            if let Some((sx, sy)) = menu_font_pos(up) {
                self.blit_sprite(SHEET_MENU_FONT, sx, sy, 16, 16, cx, y, false, false);
            } else if up.is_ascii_digit() {
                self.draw_hud_digit((up as u8) - b'0', cx + 2, y);
            }
            cx += if up == ' ' { 10 } else { 12 };
        }
    }

    /// Draw the authentic SNES yellow/purple triangle Start Menu cursor from `menu.png`.
    pub fn draw_menu_cursor(&mut self, x: i32, y: i32) {
        self.blit_sprite(SHEET_MENU_FONT, 16, 80, 16, 16, x, y, false, false);
    }

    /// Draw crisp 8×8 text using the authentic SNES `bg3_tileset.png` font with custom color & drop shadow.
    pub fn draw_text(&mut self, x: i32, y: i32, text: &str, color: u32) {
        let sheet = sprite_sheet(SHEET_BG3_HUD);
        let mut cx = x;
        for ch in text.chars() {
            let up = ch.to_ascii_uppercase();
            if let Some((tc, tr)) = font_tile_for_char(up) {
                let sx = tc * 8;
                let sy = tr * 8;
                for py in 0..8 {
                    for px in 0..8 {
                        let off = ((sy + py) * sheet.w + (sx + px)) * 4;
                        // White pixels in bg3_tileset font rows 0..3 are the glyph foreground
                        if sheet.rgba[off] > 200 && sheet.rgba[off + 1] > 200 {
                            self.set_pixel(cx + px as i32 + 1, y + py as i32 + 1, RGB_BLACK);
                            self.set_pixel(cx + px as i32, y + py as i32, color);
                        }
                    }
                }
            } else if let Some(bitmap) = fallback_glyph(up) {
                for (py, row) in bitmap.iter().enumerate() {
                    for px in 0..8 {
                        if (row >> (7 - px)) & 1 != 0 {
                            self.set_pixel(cx + px + 1, y + py as i32 + 1, RGB_BLACK);
                            self.set_pixel(cx + px, y + py as i32, color);
                        }
                    }
                }
            }
            cx += 8;
        }
    }

    pub fn draw_text_centered(&mut self, y: i32, text: &str, color: u32) {
        let w = (text.chars().count() as i32) * 8;
        self.draw_text((SCREEN_W as i32 - w) / 2, y, text, color);
    }

    /// Present the 256×224 framebuffer into a host `softbuffer` surface with aspect-preserving scaling.
    pub fn present(&self, dst: &mut [u32], win_w: usize, win_h: usize) {
        if win_w == 0 || win_h == 0 || dst.len() < win_w * win_h {
            return;
        }
        dst.fill(0x0008_0810);

        let scale_x = win_w as f32 / SCREEN_W as f32;
        let scale_y = win_h as f32 / SCREEN_H as f32;
        let scale = scale_x.min(scale_y);
        let out_w = ((SCREEN_W as f32 * scale).round() as usize).min(win_w);
        let out_h = ((SCREEN_H as f32 * scale).round() as usize).min(win_h);
        let off_x = (win_w - out_w) / 2;
        let off_y = (win_h - out_h) / 2;
        let use_scanlines = self.scanlines && out_h >= SCREEN_H * 2;

        for y in 0..out_h {
            let sy = (y * SCREEN_H) / out_h;
            let src_row = sy * SCREEN_W;
            let dst_row = (off_y + y) * win_w + off_x;
            let darken = use_scanlines && ((y * SCREEN_H) % out_h) * 3 >= out_h * 2;
            for x in 0..out_w {
                let sx = (x * SCREEN_W) / out_w;
                let mut c = self.pixels[src_row + sx];
                if darken {
                    let r = (((c >> 16) & 0xFF) * 3) / 4;
                    let g = (((c >> 8) & 0xFF) * 3) / 4;
                    let b = ((c & 0xFF) * 3) / 4;
                    c = (r << 16) | (g << 8) | b;
                }
                dst[dst_row + x] = c;
            }
        }
    }

    /// Save the framebuffer to a binary PPM (P6) file for automated visual verification.
    pub fn save_ppm(&self, path: &str) -> std::io::Result<()> {
        let mut f = File::create(path)?;
        writeln!(f, "P6\n{} {}\n255", SCREEN_W, SCREEN_H)?;
        let mut buf = Vec::with_capacity(SCREEN_W * SCREEN_H * 3);
        for &c in &self.pixels {
            buf.push(((c >> 16) & 0xFF) as u8);
            buf.push(((c >> 8) & 0xFF) as u8);
            buf.push((c & 0xFF) as u8);
        }
        f.write_all(&buf)
    }
}

/// Map ASCII characters to 8×8 tile coordinates in `bg3_tileset.png`.
fn font_tile_for_char(ch: char) -> Option<(usize, usize)> {
    match ch {
        'A'..='O' => Some(((ch as usize - 'A' as usize) + 1, 0)),
        'P'..='Z' => Some((ch as usize - 'P' as usize, 1)),
        '!' => Some((11, 1)),
        '.' => Some((12, 1)),
        ',' => Some((13, 1)),
        ':' => Some((14, 1)),
        '0'..='9' => Some((ch as usize - '0' as usize, 2)),
        '(' => Some((0, 3)),
        ')' => Some((1, 3)),
        '[' => Some((2, 3)),
        ']' => Some((3, 3)),
        '-' => Some((4, 3)),
        '"' | '\'' => Some((5, 3)),
        _ => None,
    }
}

/// Crisp 8×8 fallback glyphs for symbols not present in `bg3_tileset.png`.
fn fallback_glyph(ch: char) -> Option<[u8; 8]> {
    match ch {
        '>' => Some([0x00, 0x30, 0x18, 0x0C, 0x18, 0x30, 0x00, 0x00]),
        '<' => Some([0x00, 0x0C, 0x18, 0x30, 0x18, 0x0C, 0x00, 0x00]),
        '%' => Some([0x62, 0x64, 0x08, 0x10, 0x26, 0x46, 0x00, 0x00]),
        '/' => Some([0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x00, 0x00]),
        '+' => Some([0x00, 0x18, 0x18, 0x7E, 0x18, 0x18, 0x00, 0x00]),
        '*' => Some([0x00, 0x42, 0x24, 0x7E, 0x24, 0x42, 0x00, 0x00]),
        _ => None,
    }
}

/// Map characters to 16×16 glyph coordinates in authentic `menu.png`.
fn menu_font_pos(ch: char) -> Option<(usize, usize)> {
    match ch {
        'N' => Some((0, 16)),
        'O' => Some((16, 16)),
        'R' => Some((32, 16)),
        'M' => Some((48, 16)),
        'A' => Some((0, 48)),
        'L' => Some((16, 48)),
        'B' => Some((32, 48)),
        'T' => Some((48, 48)),
        'E' => Some((0, 64)),
        'P' => Some((16, 64)),
        'S' => Some((32, 64)),
        'W' => Some((48, 64)),
        'G' => Some((0, 80)),
        'D' => Some((0, 96)),
        'C' => Some((16, 96)),
        'I' => Some((32, 96)),
        'U' => Some((48, 96)),
        'Y' => Some((32, 112)),
        '?' => Some((48, 112)),
        _ => None,
    }
}
