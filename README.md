# Super Bomberman (Rust)

A faithful native cross-platform Rust recreation of **Super Bomberman** (1993 Hudson Soft SNES), built with `winit`, `softbuffer`, and `cpal`, with all authentic SNES artwork, tilesets, level structures, and stage configurations extracted from `reference/superbomberman/` and embedded directly into the binary.

## Features

- **Authentic SNES 256×224 Software Renderer** with crisp integer scaling, toggleable CRT scanlines (`F2`), and fullscreen (`F11`)
- **Story Mode (1P Solo & 2P Co-op)**: All **6 Worlds × 8 Stages (48 stages)** with authentic SNES tilesets, dynamic tile shading, soft-block crumble animations, 23 enemy types, 6 World Bosses, hidden power-ups, Exit Portals, and Stage Select with Passwords
- **Battle Mode (Up to 4 Players — 1–2 Humans + CPU AI Bots)**: All **12 authentic Battle Zones** (Normal, Western, Bomb, Jump, Belt, Tunnel, Duel, Flower, Light, Power, Warp, Speed), danger-aware CPU AI, Best-of-N trophies, and Sudden Death falling hard blocks
- **Full Super Bomberman Power-Up Suite**: Bomb Up, Fire Up, Full Fire, Speed Up, Kick, Punch, Remote Control, Red Pierce Bombs, Bomb Pass, Wall Pass, Vest (Armor), Heart, Extra Life, Extra Time, and Skull curses
- **Procedural SNES-Style Chiptune Audio** over `cpal` (BGM + SFX) with graceful headless fallback
- **Gamepad Support** (Linux `/dev/input/js0` & `/dev/input/js1`), persistent Options, and Hall of Fame

## Build & Run

```bash
# Re-extract assets from reference/superbomberman/ (already committed in assets/)
python3 tools/extract_assets.py

# Build and run
cargo run --release
```

### CLI Options

```bash
superbomberman --stage 1-1             # Jump directly to Story Mode World 1-1 .. 6-8
superbomberman --2p                    # Start Story Mode in 2-player co-op
superbomberman --battle 1              # Start Battle Mode in Zone 1..12
superbomberman --no-scanlines          # Disable CRT scanlines
superbomberman --screenshot out.ppm    # Render gameplay screenshot and exit
```

## Controls

| Action | Player 1 | Player 2 |
|---|---|---|
| Move | Arrow Keys or `W A S D` | `I J K L` |
| Place Bomb | `Space` or `Z` | `U` or `Numpad 0` |
| Detonate / Punch / Stop Bomb | `X` or `Shift` | `O` or `Numpad .` |
| Pause | `P` or `Esc` | — |
| Toggle Scanlines / Mute / Fullscreen | `F2` / `M` / `F11` | — |
