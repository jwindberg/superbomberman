#!/usr/bin/env python3
"""
Extract authentic SNES Super Bomberman graphics, level structures, stage
definitions, title tilemap, and DBoot SPC700 audio (WAV samples, instruments,
sound effects, and songs) from reference/superbomberman/ into compact binary
assets in assets/ for embedding directly into the Rust binary via include_bytes!().
"""

import os
import re
import struct
import wave
from PIL import Image

REF = os.path.join(os.path.dirname(__file__), "..", "reference", "superbomberman")
OUT = os.path.join(os.path.dirname(__file__), "..", "assets")

os.makedirs(OUT, exist_ok=True)


def png_to_rgba(path, transparent_index0=True):
    """Convert an indexed SNES PNG into raw RGBA bytes (width, height, bytes)."""
    im = Image.open(path)
    w, h = im.size
    if im.mode == "P":
        pal = im.getpalette()
        px = list(im.getdata())
        out = bytearray(w * h * 4)
        for i, idx in enumerate(px):
            o = i * 4
            if transparent_index0 and idx == 0:
                out[o] = 0
                out[o + 1] = 0
                out[o + 2] = 0
                out[o + 3] = 0
            else:
                out[o] = pal[idx * 3]
                out[o + 1] = pal[idx * 3 + 1]
                out[o + 2] = pal[idx * 3 + 2]
                out[o + 3] = 255
        return w, h, bytes(out)
    else:
        rgba = im.convert("RGBA")
        return w, h, rgba.tobytes()


# ---------------------------------------------------------------------------
# 1. Background Tilesets (15 authentic SNES 128x80 tilesets)
# ---------------------------------------------------------------------------
TILESETS = [
    ("peace_town", "graphics/backgrounds/peace_town.png"),
    ("village", "graphics/backgrounds/village.png"),
    ("castle", "graphics/backgrounds/castle.png"),
    ("park", "graphics/backgrounds/park.png"),
    ("circus", "graphics/backgrounds/circus.png"),
    ("garden", "graphics/backgrounds/garden.png"),
    ("factory", "graphics/backgrounds/factory.png"),
    ("dome", "graphics/backgrounds/dome.png"),
    ("arena", "graphics/backgrounds/arena.png"),
    ("speed_zone", "graphics/backgrounds/speed_zone.png"),
    ("diamond_tower", "graphics/backgrounds/diamond_tower_tileset.png"),
    ("normal_zone", "graphics/backgrounds/normal_zone.png"),
    ("tunnel_zone", "graphics/backgrounds/tunnel_zone.png"),
    ("power_zone", "graphics/backgrounds/power_zone.png"),
    ("warp_zone", "graphics/backgrounds/warp_zone.png"),
]
TILESET_ASM_MAP = {
    "peace_town_graphic": 0,
    "village_graphic": 1,
    "castle_graphic": 2,
    "park_graphic": 3,
    "circus_graphic": 4,
    "garden_graphic": 5,
    "factory_graphic": 6,
    "dome_graphic": 7,
    "arena_graphic": 8,
    "speed_zone_graphic": 9,
    "diamond_tower_tileset_graphic": 10,
    "normal_zone_graphic": 11,
    "tunnel_zone_graphic": 12,
    "power_zone_graphic": 13,
    "warp_zone_graphic": 14,
}


def extract_tilesets():
    buf = bytearray()
    for name, rel in TILESETS:
        w, h, data = png_to_rgba(os.path.join(REF, rel), transparent_index0=False)
        assert (w, h) == (128, 80), f"{name} unexpected size {w}x{h}"
        buf.extend(data)
    with open(os.path.join(OUT, "tilesets.rgba"), "wb") as f:
        f.write(buf)
    print(f"tilesets.rgba: {len(TILESETS)} tilesets ({len(buf)} bytes)")


# ---------------------------------------------------------------------------
# 2. Level Structures (17x13 collision + 17x13 tilemap)
# ---------------------------------------------------------------------------
LEVEL_STRUCTS = [
    "peace_town_level_structure",
    "village_level_structure",
    "castle_level_structure",
    "park_level_structure",
    "circus_level_structure",
    "garden_level_structure",
    "factory_level_structure",
    "crane_boss_level_structure",
    "dome_level_structure",
    "power_zone_level_structure",
    "arena_level_structure",
    "speed_zone_level_structure",
    "diamond_tower_level_structure",
    "normal_zone_level_structure",
    "belt_zone_level_structure",
    "tunnel_zone_level_structure",
    "warp_zone_level_structure",
]
STRUCT_MAP = {name: idx for idx, name in enumerate(LEVEL_STRUCTS)}

UPPER_SYMS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ1245678"
LOWER_SYMS = "abcdefghijklmnopqrstuvwxyz!@$%^&*"
FLIP_MAP = {l: u for u, l in zip(UPPER_SYMS, LOWER_SYMS)}


def parse_level_structure(path):
    lines = [l.rstrip("\r\n") for l in open(path).readlines()]
    col_lines = lines[0:13]
    tile_lines = lines[13:26]
    sym_table = {}
    for l in lines[26:]:
        if "=" in l:
            ch = l[0]
            val = int(l.split("=", 1)[1].strip(), 16)
            tile_id = (val >> 8) & 0xFF
            sym_table[ch] = tile_id

    out = bytearray()
    for r in range(13):
        for c in range(17):
            out.append(1 if col_lines[r][c] == "#" else 0)
    for r in range(13):
        for c in range(17):
            ch = tile_lines[r][c]
            hflip = 0
            if ch in FLIP_MAP and ch not in sym_table:
                ch = FLIP_MAP[ch]
                hflip = 1
            tile_id = sym_table.get(ch, 0x08)
            out.append(tile_id)
            out.append(hflip)
    assert len(out) == 17 * 13 * 3
    return bytes(out)


def extract_level_structures():
    buf = bytearray()
    for name in LEVEL_STRUCTS:
        p = os.path.join(REF, "level_structures", f"{name}.def")
        buf.extend(parse_level_structure(p))
    with open(os.path.join(OUT, "structures.bin"), "wb") as f:
        f.write(buf)
    print(f"structures.bin: {len(LEVEL_STRUCTS)} structures ({len(buf)} bytes)")


# ---------------------------------------------------------------------------
# 3. Authentic Full Title Logo assembled from title_tilemap.def + title.png + title_2.png
# ---------------------------------------------------------------------------
def build_authentic_title_logo():
    """Assemble the real SNES SUPER BOMBERMAN logo from tilemaps/title_tilemap.def."""
    t1_w, t1_h, t1_rgba = png_to_rgba(
        os.path.join(REF, "graphics/overlays/title.png"), transparent_index0=True
    )
    t2_w, t2_h, t2_rgba = png_to_rgba(
        os.path.join(REF, "graphics/backgrounds/title_2.png"), transparent_index0=True
    )

    # Key out green matte background on title.png & title_2.png
    def key_green(data):
        d = bytearray(data)
        for i in range(0, len(d), 4):
            r, g, b, a = d[i], d[i + 1], d[i + 2], d[i + 3]
            if a > 0 and g > r + 40 and g > b + 40:
                d[i + 3] = 0
        return bytes(d)

    t1_rgba = key_green(t1_rgba)
    t2_rgba = key_green(t2_rgba)

    lines = [l.rstrip("\r\n") for l in open(os.path.join(REF, "tilemaps/title_tilemap.def"))]
    blank_idx = lines.index("")
    map_lines = lines[:blank_idx]
    sym_table = {}
    for l in lines[blank_idx + 1 :]:
        if "=" in l:
            ch = l[0]
            sym_table[ch] = int(l.split("=", 1)[1].strip(), 16)

    # Logo rows are lines 26..35 (10 rows of 16x16 tiles = 160px tall, 16 cols = 256px wide)
    logo_rows = map_lines[26:36]
    out_w, out_h = 256, 160
    canvas = bytearray(out_w * out_h * 4)

    for r, row_str in enumerate(logo_rows):
        cur_tile = 0
        for c, ch in enumerate(row_str[:16]):
            if ch == "+":
                cur_tile += 0x0200
            else:
                cur_tile = sym_table.get(ch, 0)
            if cur_tile == 0:
                continue
            tile_id = (cur_tile >> 8) & 0xFF
            attr = cur_tile & 0xFF
            use_t2 = (attr & 0x01) != 0
            hflip = (attr & 0x40) != 0
            src_rgba = t2_rgba if use_t2 else t1_rgba
            src_w, src_h = (t2_w, t2_h) if use_t2 else (t1_w, t1_h)
            sx = (tile_id & 0x0F) * 8
            sy = (tile_id >> 4) * 8
            if sx + 16 > src_w or sy + 16 > src_h:
                continue
            for py in range(16):
                for px in range(16):
                    spx = (15 - px) if hflip else px
                    soff = ((sy + py) * src_w + (sx + spx)) * 4
                    if src_rgba[soff + 3] < 128:
                        continue
                    dx = c * 16 + px
                    dy = r * 16 + py
                    doff = (dy * out_w + dx) * 4
                    canvas[doff : doff + 4] = src_rgba[soff : soff + 4]

    # Crop vertical bounds where pixels exist (top ~0..144)
    return out_w, out_h, bytes(canvas)


def build_authentic_title_bg():
    """Assemble the real SNES Title Screen cityscape backdrop from title_tilemap_2.def + title_background.png.

    title_background.png is 96x64 (12x8 in 8x8 tiles), loaded sequentially into SNES VRAM
    where each 16x16 tile T consists of 8x8 tiles T, T+1 (top) and T+16, T+17 (bottom).
    """
    w, h, rgba = png_to_rgba(
        os.path.join(REF, "graphics/backgrounds/title_background.png"), transparent_index0=False
    )
    tiles_x = w // 8  # 12
    total_8x8 = (w // 8) * (h // 8)  # 96

    def blit_8x8(canvas, out_w, out_h, t8_idx, dx, dy, hflip):
        if t8_idx >= total_8x8:
            return
        sx = (t8_idx % tiles_x) * 8
        sy = (t8_idx // tiles_x) * 8
        for py in range(8):
            ty = dy + py
            if ty < 0 or ty >= out_h:
                continue
            for px in range(8):
                tx = dx + px
                if tx < 0 or tx >= out_w:
                    continue
                spx = (7 - px) if hflip else px
                soff = ((sy + py) * w + (sx + spx)) * 4
                doff = (ty * out_w + tx) * 4
                canvas[doff : doff + 4] = rgba[soff : soff + 4]

    lines = [l.rstrip("\r\n") for l in open(os.path.join(REF, "tilemaps/title_tilemap_2.def"))]
    blank_idx = lines.index("")
    map_lines = lines[:blank_idx]
    sym_table = {}
    for l in lines[blank_idx + 1 :]:
        if "=" in l:
            ch = l[0]
            sym_table[ch] = int(l.split("=", 1)[1].strip(), 16)

    out_w, out_h = 256, 224
    canvas = bytearray(out_w * out_h * 4)
    # Fill sky with authentic deep SNES title blue from 8x8 tile 0x08 (sky tile)
    for r in range(14):
        for c in range(16):
            blit_8x8(canvas, out_w, out_h, 0x08, c * 16, r * 16, False)
            blit_8x8(canvas, out_w, out_h, 0x09, c * 16 + 8, r * 16, False)
            blit_8x8(canvas, out_w, out_h, 0x18, c * 16, r * 16 + 8, False)
            blit_8x8(canvas, out_w, out_h, 0x19, c * 16 + 8, r * 16 + 8, False)

    # Rows 26..32 in title_tilemap_2.def are the cityscape skyline (6 rows = 96px at bottom of screen)
    city_rows = map_lines[26:32]
    for r, row_str in enumerate(city_rows):
        for c, ch in enumerate(row_str[:16]):
            hflip = False
            if ch in FLIP_MAP and ch not in sym_table:
                ch = FLIP_MAP[ch]
                hflip = True
            val = sym_table.get(ch, 0x0806)
            t = (val >> 8) & 0xFF
            dx = c * 16
            dy = 128 + r * 16
            if hflip:
                blit_8x8(canvas, out_w, out_h, t + 1, dx, dy, True)
                blit_8x8(canvas, out_w, out_h, t, dx + 8, dy, True)
                blit_8x8(canvas, out_w, out_h, t + 17, dx, dy + 8, True)
                blit_8x8(canvas, out_w, out_h, t + 16, dx + 8, dy + 8, True)
            else:
                blit_8x8(canvas, out_w, out_h, t, dx, dy, False)
                blit_8x8(canvas, out_w, out_h, t + 1, dx + 8, dy, False)
                blit_8x8(canvas, out_w, out_h, t + 16, dx, dy + 8, False)
                blit_8x8(canvas, out_w, out_h, t + 17, dx + 8, dy + 8, False)
    return out_w, out_h, bytes(canvas)


def build_tunnel_overlay():
    """Assemble the real SNES Tunnel Zone roof overlay from tunnel_zone_overlay_tilemap.def + tunnel_zone.png."""
    w, h, rgba = png_to_rgba(
        os.path.join(REF, "graphics/backgrounds/tunnel_zone.png"), transparent_index0=True
    )
    lines = [l.rstrip("\r\n") for l in open(os.path.join(REF, "tilemaps/tunnel_zone_overlay_tilemap.def"))]
    blank_idx = lines.index("")
    map_lines = lines[:blank_idx]
    sym_table = {}
    for l in lines[blank_idx + 1 :]:
        if "=" in l:
            ch = l[0]
            sym_table[ch] = int(l.split("=", 1)[1].strip(), 16)

    out_w, out_h = 256, 192
    canvas = bytearray(out_w * out_h * 4)
    for r, row_str in enumerate(map_lines[:12]):
        for c, ch in enumerate(row_str[:16]):
            if ch == " ":
                continue
            hflip = False
            if ch in FLIP_MAP and ch not in sym_table:
                ch = FLIP_MAP[ch]
                hflip = True
            val = sym_table.get(ch, 0)
            if val == 0:
                continue
            tile_id = (val >> 8) & 0xFF
            sx = (tile_id & 0x0F) * 8
            sy = (tile_id >> 4) * 8
            if sx + 16 > w or sy + 16 > h:
                continue
            for py in range(16):
                for px in range(16):
                    spx = (15 - px) if hflip else px
                    soff = ((sy + py) * w + (sx + spx)) * 4
                    if rgba[soff + 3] < 128:
                        continue
                    dx = c * 16 + px
                    dy = r * 16 + py
                    if dx < out_w and dy < out_h:
                        doff = (dy * out_w + dx) * 4
                        canvas[doff : doff + 4] = rgba[soff : soff + 4]
    return out_w, out_h, bytes(canvas)


def build_authentic_world_map():
    """Assemble the real SNES 256x224 World Map island from tilemaps/map_tilemap.def + graphics/backgrounds/map.png."""
    w, h, rgba = png_to_rgba(
        os.path.join(REF, "graphics/backgrounds/map.png"), transparent_index0=True
    )
    _, _, rgba_opaque = png_to_rgba(
        os.path.join(REF, "graphics/backgrounds/map.png"), transparent_index0=False
    )
    lines = [l.rstrip("\r\n") for l in open(os.path.join(REF, "tilemaps/map_tilemap.def"))]
    blank_idx = lines.index("")
    map_lines = lines[:blank_idx]
    sym_table = {}
    for l in lines[blank_idx + 1 :]:
        if "=" in l:
            ch = l[0]
            sym_table[ch] = int(l.split("=", 1)[1].strip(), 16)

    # tilemap.c flip table
    tm_upper = "ABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890-[];'\\,./`"
    tm_lower = "abcdefghijklmnopqrstuvwxyz!@#$%^&*()_{}:\"|<>?~"
    tm_flip = {lo: up for up, lo in zip(tm_upper, tm_lower)}

    out_w, out_h = 256, 224
    canvas = bytearray(out_w * out_h * 4)
    # Ocean blue background (tile 0x00 in map.png)
    for r in range(14):
        for c in range(16):
            for py in range(16):
                for px in range(16):
                    soff = (py * w + px) * 4
                    doff = ((r * 16 + py) * out_w + (c * 16 + px)) * 4
                    canvas[doff : doff + 4] = rgba_opaque[soff : soff + 4]

    for r, row_str in enumerate(map_lines[:14]):
        cur_tile = 0
        for c, ch in enumerate(row_str[:16]):
            if ch == "+":
                cur_tile += 0x0200
            elif ch == " ":
                cur_tile = 0
            else:
                hflip_sym = False
                lookup = ch
                if ch in tm_flip and ch not in sym_table:
                    lookup = tm_flip[ch]
                    hflip_sym = True
                cur_tile = sym_table.get(lookup, 0)
                if hflip_sym:
                    cur_tile |= 0x0040
            if cur_tile == 0:
                continue
            tile_id = (cur_tile >> 8) & 0xFF
            attr = cur_tile & 0xFF
            hflip = (attr & 0x40) != 0
            vflip = (attr & 0x80) != 0
            sx = (tile_id & 0x0F) * 8
            sy = (tile_id >> 4) * 8
            if sx + 16 > w or sy + 16 > h:
                continue
            for py in range(16):
                for px in range(16):
                    spx = (15 - px) if hflip else px
                    spy = (15 - py) if vflip else py
                    soff = ((sy + spy) * w + (sx + spx)) * 4
                    if rgba[soff + 3] < 128:
                        continue
                    doff = ((r * 16 + py) * out_w + (c * 16 + px)) * 4
                    canvas[doff : doff + 4] = rgba[soff : soff + 4]
    return out_w, out_h, bytes(canvas)


# ---------------------------------------------------------------------------
# 4. Sprite & UI Sheets (RGBA32 packed with header index)
# ---------------------------------------------------------------------------
SPRITE_SHEETS = [
    # Bomberman players (0..3)
    ("bomberman_white", "graphics/sprites/bomberman.png", True),
    ("bomberman_black", "graphics/sprites/kuro_bomberman.png", True),
    ("bomberman_blue", "graphics/sprites/ao_bomberman.png", True),
    ("bomberman_red", "graphics/sprites/aka_bomberman.png", True),
    # Bombs, explosions, powerups, HUD, title, trampoline (4..10)
    ("bomb", "graphics/sprites/bomb.png", True),
    ("red_bomb", "graphics/sprites/red_bomb.png", True),
    ("explosions", "graphics/overlays/bomb_and_explosions.png", True),
    ("bonuses", "graphics/backgrounds/bonuses.png", False),
    ("bg3_hud", "graphics/bg3_tileset.png", False),
    ("title_logo_full", None, True),  # Special: assembled from title_tilemap.def!
    ("trampoline", "graphics/backgrounds/trampoline_and_crane.png", True),
    # Enemies (11..33)
    ("propene", "graphics/sprites/propen.png", True),
    ("denkyun", "graphics/sprites/denkyun.png", True),
    ("starnuts", "graphics/sprites/starnuts.png", True),
    ("bakuda", "graphics/sprites/bakuda.png", True),
    ("pakupa", "graphics/sprites/pakupa.png", True),
    ("senshiyan", "graphics/sprites/senshiyan.png", True),
    ("cuppen", "graphics/sprites/cuppen.png", True),
    ("douken", "graphics/sprites/douken.png", True),
    ("banen", "graphics/sprites/banen.png", True),
    ("metal_u", "graphics/sprites/metal_u.png", True),
    ("kierun", "graphics/sprites/kierun.png", True),
    ("keibin", "graphics/sprites/keibin.png", True),
    ("kinkaru", "graphics/sprites/kinkaru.png", True),
    ("kouraru", "graphics/sprites/kouraru.png", True),
    ("kuwagen", "graphics/sprites/kuwagen.png", True),
    ("robocom", "graphics/sprites/robocom.png", True),
    ("yoroisu", "graphics/sprites/yoroisu.png", True),
    ("dengurin", "graphics/sprites/dengurin.png", True),
    ("moguchan", "graphics/sprites/moguchan.png", True),
    ("chameleoman", "graphics/sprites/chameloman.png", True),
    ("anzenda", "graphics/sprites/anzenda.png", True),
    ("metal_propene", "graphics/sprites/metal_propene.png", True),
    ("missile", "graphics/sprites/missile.png", True),
    # Bosses (34..39)
    ("bigaron", "graphics/sprites/bigaron.png", True),
    ("clown_mask", "graphics/sprites/clown_mask.png", True),
    ("crane", "graphics/sprites/crane.png", True),
    ("spiderer", "graphics/sprites/spiderer.png", True),
    ("mecha_bomberman", "graphics/sprites/white_mecha_bomberman.png", True),
    ("carat_diamond", "graphics/sprites/carat_diamond.png", True),
    # Authentic assembled screens/overlays & UI (40..44)
    ("title_bg_full", None, False),
    ("tunnel_overlay", None, True),
    ("world_map_full", None, False),
    ("menu_font", "graphics/sprites/menu.png", True),
    ("bomberman_mini", "graphics/sprites/bomberman_mini.png", True),
]


def extract_sprites():
    entries = []
    blob = bytearray()
    for name, rel, trans0 in SPRITE_SHEETS:
        if name == "title_logo_full":
            w, h, data = build_authentic_title_logo()
        elif name == "title_bg_full":
            w, h, data = build_authentic_title_bg()
        elif name == "tunnel_overlay":
            w, h, data = build_tunnel_overlay()
        elif name == "world_map_full":
            w, h, data = build_authentic_world_map()
        else:
            w, h, data = png_to_rgba(os.path.join(REF, rel), transparent_index0=trans0)
            if name == "explosions":
                d = bytearray(data)
                for i in range(0, len(d), 4):
                    r, g, b, a = d[i], d[i + 1], d[i + 2], d[i + 3]
                    if a > 0 and r < 16 and g < 32 and b > 160:
                        d[i + 3] = 0
                data = bytes(d)
        off = len(blob)
        entries.append((w, h, off))
        blob.extend(data)

    header = bytearray()
    header.extend(struct.pack("<H", len(entries)))
    for w, h, off in entries:
        header.extend(struct.pack("<HHI", w, h, off))

    with open(os.path.join(OUT, "sprites.bin"), "wb") as f:
        f.write(header)
        f.write(blob)
    print(f"sprites.bin: {len(entries)} sheets ({len(header) + len(blob)} bytes)")


# ---------------------------------------------------------------------------
# 5. Story Stages (48) + Battle Stages (12) from stages/*.asm
# ---------------------------------------------------------------------------
ENEMY_IDS = {
    "create_propene": 1,
    "create_denkyun": 2,
    "create_starnuts": 3,
    "create_bakuda": 4,
    "create_pakupa": 5,
    "create_senshiyan": 6,
    "create_cuppen": 7,
    "create_douken": 8,
    "create_banen": 9,
    "create_metal_u": 10,
    "create_kierun": 11,
    "create_keibin": 12,
    "create_kinkaru": 13,
    "create_kouraru": 14,
    "create_kuwagen": 15,
    "create_robocom": 16,
    "create_yoroisu": 17,
    "create_dengurin": 18,
    "create_moguchan": 19,
    "create_chameleoman": 20,
    "create_anzenda": 21,
    "create_metal_propene": 22,
    "create_missile": 23,
    "create_bigaron": 30,
    "create_clown_mask": 31,
    "create_crane": 32,
    "create_spiderer": 33,
    "create_white_mecha_bomberman": 34,
    "create_black_mecha_bomberman": 34,
    "create_red_mecha_bomberman": 34,
    "create_blue_mecha_bomberman": 34,
    "create_gold_mecha_bomberman": 34,
    "create_green_mecha_bomberman": 34,
    "create_purple_mecha_bomberman": 34,
    "create_magenta_mecha_bomberman": 34,
    "create_mecha_onita": 34,
    "create_carat_diamond": 35,
    "create_mook": 35,
    "create_diamond_tower": 35,
}

ITEM_IDS = {
    "BOMB_UP": 1,
    "FIRE_UP": 2,
    "REMOTE_CONTROL": 3,
    "SPEED_UP": 4,
    "VEST": 5,
    "EXTRA_LIFE": 6,
    "BOMB_PASS": 7,
    "WALL_PASS": 8,
    "EXTRA_TIME": 9,
    "FULL_FIRE": 10,
    "RED_BOMBS": 11,
    "KICK": 12,
    "PUNCH": 13,
    "ONIGIRI": 14,
    "POISON": 15,
    "HEART": 17,
}


def parse_stages_file(path, is_battle=False):
    text = open(path).read()
    blocks = re.split(r"(?m)^([a-z0-9_]+):\s*$", text)
    stages = []
    for i in range(1, len(blocks), 2):
        name = blocks[i].strip()
        body = blocks[i + 1]
        if "level " not in body:
            continue
        m = re.search(
            r"level\s+([^,\n]+),\s*([^,\n]+),\s*([^,\n]+),\s*([^,\n]+),\s*([^,\n]+),\s*\n"
            r"\s*([^,\n]+),\s*([^,\n]+),\s*([^,\n;]+).*\n"
            r"\s*([^,\n]+),\s*([^,\n;]+).*\n"
            r"\s*(\d+),\s*(\d+)",
            body,
        )
        if not m:
            continue
        tileset_sym = m.group(6).strip()
        struct_sym = m.group(8).strip()
        hard_blocks = int(m.group(11))
        soft_blocks = int(m.group(12))
        tileset_id = TILESET_ASM_MAP.get(tileset_sym, 0)
        struct_id = STRUCT_MAP.get(struct_sym, 0)

        enemies = []
        for em in re.finditer(r"df\s+(create_[a-z0-9_]+)", body):
            esym = em.group(1)
            if esym in ENEMY_IDS:
                enemies.append(ENEMY_IDS[esym])
        if not is_battle and not enemies:
            if name.endswith("_8"):
                world = int(name.split("_")[1])
                boss_map = {1: 30, 2: 31, 3: 32, 4: 33, 5: 34, 6: 35}
                enemies.append(boss_map.get(world, 30))
            elif name.startswith("stage_5_"):
                enemies.extend([34, 34])
            else:
                enemies.extend([1, 1, 2])

        items = []
        for im in re.finditer(r"\b([A-Z_]+)\b", body):
            tok = im.group(1)
            if tok in ITEM_IDS:
                items.append(ITEM_IDS[tok])
        enemies = enemies[:12]
        items = items[:24]
        stages.append((name, tileset_id, struct_id, hard_blocks, soft_blocks, enemies, items))
    return stages


def extract_stages():
    story = []
    for w in range(1, 7):
        p = os.path.join(REF, "stages", f"world{w}.asm")
        story.extend(parse_stages_file(p, is_battle=False))
    battle = parse_stages_file(os.path.join(REF, "stages", "battle.asm"), is_battle=True)

    buf = bytearray([len(story), len(battle)])
    for s in story + battle:
        _, ts, st, hb, sb, en, it = s
        buf.extend([ts, st, min(hb, 255), min(sb, 255)])
        buf.append(len(en))
        buf.extend(en + [0] * (12 - len(en)))
        buf.append(len(it))
        buf.extend(it + [0] * (24 - len(it)))

    with open(os.path.join(OUT, "stages.bin"), "wb") as f:
        f.write(buf)
    print(f"stages.bin: {len(story)} story stages, {len(battle)} battle stages ({len(buf)} bytes)")


# ---------------------------------------------------------------------------
# 6. Authentic SNES DBoot Audio: Samples, Instruments, Sound Effects, Songs
# ---------------------------------------------------------------------------
def extract_audio_samples():
    """Extract all 26 real 32kHz 16-bit PCM WAV samples + loop metadata from dboot/samples/."""
    dboot_dir = os.path.join(REF, "dboot")
    entries = []
    pcm_blob = bytearray()
    for line in open(os.path.join(dboot_dir, "samples.def")):
        line = line.split("#")[0].strip()
        if not line:
            continue
        brr_rel, loop_str = line.split()
        loop_start = int(loop_str)
        brr_path = os.path.join(dboot_dir, brr_rel)
        wav_path = brr_path.replace(".brr", ".wav")
        brr = open(brr_path, "rb").read()
        rem = len(brr) % 9
        last_hdr = brr[-(9 + rem)] if len(brr) >= 9 else 0
        with wave.open(wav_path, "rb") as w:
            nframes = w.getnframes()
            raw = w.readframes(nframes)
        # Only genuinely sustained melodic/pad waveforms loop smoothly; drums and percussive
        # attacks (piano, brass, strings, SFX) play cleanly as one-shots with smooth ADSR decay.
        non_loop_names = (
            "sample_03.brr", "snare.brr", "closed_hat.brr",
            "piano.brr", "brass.brr", "strings.brr",
        )
        is_brr_loop = (last_hdr & 0x02) != 0
        looped = 1 if (is_brr_loop and not any(brr_rel.endswith(n) for n in non_loop_names)) else 0
        off = len(pcm_blob)
        entries.append((nframes, loop_start, looped, off))
        pcm_blob.extend(raw)

    # Format: u16 count, [count * (u32 nframes, u32 loop_start, u8 looped, u8 pad, u32 byte_off)], pcm_blob
    hdr = bytearray(struct.pack("<H", len(entries)))
    for nf, ls, lp, off in entries:
        hdr.extend(struct.pack("<IIBB I", nf, ls, lp, 0, off))
    with open(os.path.join(OUT, "audio_samples.bin"), "wb") as f:
        f.write(hdr)
        f.write(pcm_blob)
    print(f"audio_samples.bin: {len(entries)} SNES WAV samples ({len(hdr) + len(pcm_blob)} bytes)")


def extract_audio_instruments():
    """Extract all 24 authentic instrument definitions (sample_id, 16-bit tuning, max_note, ADSR1, ADSR2)."""
    inst_dir = os.path.join(REF, "dboot", "instruments")
    # Format: u8 count, then for each instrument:
    #   u8 num_zones, then num_zones * (u8 sample_id, i16 tuning_256, u8 max_note, u8 adsr1, u8 adsr2)
    buf = bytearray([24])
    for i in range(24):
        raw = open(os.path.join(inst_dir, f"instrument_{i}.bin"), "rb").read()
        nzones = len(raw) // 16
        buf.append(nzones)
        for z in range(nzones):
            chunk = raw[z * 16 : (z + 1) * 16]
            adsr1 = chunk[4]
            adsr2 = chunk[5]
            sample_id = chunk[12]
            tuning = struct.unpack("<h", chunk[13:15])[0]
            max_note = chunk[15]
            buf.extend(struct.pack("<BhBBB", sample_id, tuning, max_note, adsr1, adsr2))
    with open(os.path.join(OUT, "audio_instruments.bin"), "wb") as f:
        f.write(buf)
    print(f"audio_instruments.bin: 24 instruments with real SNES ADSR ({len(buf)} bytes)")


def extract_audio_sfx():
    """Parse all 32 authentic DBoot sound_effects/sound_*.txt into compact bytecode."""
    sfx_dir = os.path.join(REF, "dboot", "sound_effects")
    # Opcodes:
    #   1: INST(u8 inst_id)
    #   2: VOLUME(u8 vol_l, u8 vol_r)
    #   3: PITCH(u16 pitch_val)
    #   4: PLAY()
    #   5: STOP()
    #   6: WAIT(u8 ticks)
    #   0: END()
    scripts = []
    for sid in range(32):
        path = os.path.join(sfx_dir, f"sound_{sid}.txt")
        if not os.path.exists(path):
            scripts.append(b"\x00")
            continue
        lines = [l.strip() for l in open(path)]

        # Flatten repeat N { ... } blocks
        flat = []
        i = 0
        while i < len(lines):
            ln = lines[i]
            m = re.match(r"repeat\s+(\d+)\s*\{", ln)
            if m:
                cnt = int(m.group(1))
                body = []
                i += 1
                while i < len(lines) and not lines[i].startswith("}"):
                    body.append(lines[i])
                    i += 1
                for _ in range(cnt):
                    flat.extend(body)
            else:
                flat.append(ln)
            i += 1

        code = bytearray()
        for ln in flat:
            if not ln or ln.startswith("header") or ln.startswith("adsr") or ln.startswith("}"):
                continue
            parts = ln.replace(",", " ").split()
            op = parts[0]
            if op == "inst":
                code.extend([1, int(parts[1]) & 0xFF])
            elif op == "volume":
                vl = int(parts[1]) & 0xFF
                vr = int(parts[2]) & 0xFF if len(parts) > 2 else vl
                code.extend([2, vl, vr])
            elif op == "pitch":
                val = int(parts[1], 0) & 0xFFFF
                code.append(3)
                code.extend(struct.pack("<H", val))
            elif op == "play":
                code.append(4)
            elif op == "stop":
                code.append(5)
            elif op == "wait":
                code.extend([6, int(parts[1]) & 0xFF])
            elif op == "end":
                code.append(0)
                break
        if not code or code[-1] != 0:
            code.append(0)
        scripts.append(bytes(code))

    # Format: u8 count, [count * (u16 len, u32 offset)], blob
    blob = bytearray()
    hdr = bytearray([len(scripts)])
    for sc in scripts:
        hdr.extend(struct.pack("<HI", len(sc), len(blob)))
        blob.extend(sc)
    with open(os.path.join(OUT, "audio_sfx.bin"), "wb") as f:
        f.write(hdr)
        f.write(blob)
    print(f"audio_sfx.bin: {len(scripts)} SNES SFX scripts ({len(hdr) + len(blob)} bytes)")


NOTE_SEMITONES = {
    "C-": 0, "C#": 1, "D-": 2, "D#": 3, "E-": 4, "F-": 5,
    "F#": 6, "G-": 7, "G#": 8, "A-": 9, "A#": 10, "B-": 11,
}

# Song slots exported into audio_songs.bin (matching our game's MusicTrack enum):
# 0: Title (song_0)
# 1: World 1 (song_2)
# 2: World 2 (song_4)
# 3: World 3 (song_6)
# 4: World 4 (song_11)
# 5: World 5 (song_20)
# 6: World 6 (song_8)
# 7: Boss 1/2 (song_10)
# 8: Boss 3-6 (song_23)
# 9: Battle Mode (song_22)
# 10: Battle Menu (song_18)
# 11: Stage Clear (song_14)
# 12: Victory (song_17)
# 13: Game Over (song_15)
# 14: Draw (song_16)
# 15: World Map (song_7)
SONG_IDS = [0, 3, 5, 6, 11, 21, 9, 10, 23, 22, 18, 14, 17, 15, 16, 7]


def parse_dboot_song(song_id):
    """Parse all channels of dboot/songs/song_<id>/ into a flat sorted event stream."""
    sdir = os.path.join(REF, "dboot", "songs", f"song_{song_id}")
    tempo = 138
    ch0 = os.path.join(sdir, "channel_0.txt")
    if os.path.exists(ch0):
        for ln in open(ch0):
            m = re.match(r"#tempo\s+(\d+)", ln.strip())
            if m:
                tempo = int(m.group(1))
                break

    # Events: (tick: u16, voice_id: u8, kind: u8, a: u8, b: u8)
    # kind 1 = NoteOn (a = midi_note, b = vel 0..15)
    # kind 2 = NoteOff
    # kind 3 = SetInst (a = inst_id)
    # kind 4 = SetVol (a = vol 0..127)
    events = []
    max_tick = 0

    for ch_idx in range(1, 8):
        ch_path = os.path.join(sdir, f"channel_{ch_idx}.txt")
        if not os.path.exists(ch_path):
            continue
        # Fixed 3-voice stride per SNES channel (ch1=0..2, ch2=3..5, ..., ch7=18..20)
        voice_base = (ch_idx - 1) * 3
        tick = 0
        join_next = False
        for raw in open(ch_path):
            ln = raw.strip()
            if not ln:
                continue
            if ln.startswith("#"):
                parts = ln.split()
                if parts[0] == "#join":
                    join_next = True
                elif parts[0] == "#inst" and len(parts) > 1:
                    cur_inst = int(parts[1]) & 0xFF
                    for sv in range(3):
                        events.append((tick, voice_base + sv, 3, cur_inst, 0))
                elif parts[0] == "#volume" and len(parts) > 1:
                    cur_vol = int(parts[1], 16) & 0xFF
                    for sv in range(3):
                        events.append((tick, voice_base + sv, 4, cur_vol, 0))
                elif parts[0] == "#pan" and len(parts) > 1:
                    cur_pan = int(parts[1]) & 0xFF
                    for sv in range(3):
                        events.append((tick, voice_base + sv, 5, cur_pan, 0))
                elif parts[0] == "#tempo" and len(parts) > 1:
                    tempo = int(parts[1])
                elif parts[0] == "#halt":
                    break
                continue
            if "|" not in ln:
                continue
            cols = ln.split("|")[1:]
            for sv, cell in enumerate(cols[:3]):
                vid = voice_base + sv
                if cell.startswith("==="):
                    events.append((tick, vid, 2, 0, 0))
                elif len(cell) >= 3 and cell[:2] in NOTE_SEMITONES and cell[2].isdigit():
                    semi = NOTE_SEMITONES[cell[:2]]
                    octv = int(cell[2])
                    midi = (octv + 1) * 12 + semi
                    vel = 7
                    vm = re.search(r"v([0-9a-fA-F])", cell)
                    if vm:
                        vel = int(vm.group(1), 16)
                    events.append((tick, vid, 1, midi & 0x7F, vel & 0x0F))
            if join_next:
                join_next = False
            else:
                tick += 1
            if tick > 4000:
                break
        if tick > max_tick:
            max_tick = tick

    events.sort(key=lambda e: e[0])
    # Pack song: u16 tempo, u16 length_ticks, u32 num_events, [num_events * (u16 tick, u8 vid, u8 kind, u8 a, u8 b)]
    out = bytearray(struct.pack("<HHI", tempo, max_tick, len(events)))
    for t, vid, kind, a, b in events:
        out.extend(struct.pack("<HBBBB", t, vid, kind, a, b))
    return bytes(out)


def extract_audio_songs():
    songs = [parse_dboot_song(sid) for sid in SONG_IDS]
    hdr = bytearray([len(songs)])
    blob = bytearray()
    for s in songs:
        hdr.extend(struct.pack("<II", len(s), len(blob)))
        blob.extend(s)
    with open(os.path.join(OUT, "audio_songs.bin"), "wb") as f:
        f.write(hdr)
        f.write(blob)
    print(f"audio_songs.bin: {len(songs)} authentic SNES songs ({len(hdr) + len(blob)} bytes)")


if __name__ == "__main__":
    extract_tilesets()
    extract_level_structures()
    extract_sprites()
    extract_stages()
    extract_audio_samples()
    extract_audio_instruments()
    extract_audio_sfx()
    extract_audio_songs()
    print("Done!")
