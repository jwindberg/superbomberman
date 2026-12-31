//! Super Bomberman (1993 Hudson Soft SNES) — faithful native cross-platform Rust recreation.
//!
//! Built on the lightweight native stack (`winit` + `softbuffer` + `cpal`):
//! - Authentic 256×224 SNES software raster renderer with optional CRT scanlines
//! - All 15 authentic SNES background tilesets, 17 level structures, 48 Story Mode stages
//!   (Worlds 1–6 with 6 World Bosses), 12 Battle Mode zones, 4 Bomberman color variants,
//!   bombs, cross-flames, 23 enemies, and 24 power-ups embedded directly into the binary
//! - Procedural SNES-inspired chiptune music & SFX synthesizer over `cpal`
//! - 1P / 2P Story Mode, 4-Player Battle Mode (Human + AI CPU Bots), Gamepad support,
//!   persistent Options & Hall of Fame

mod assets;
mod audio;
mod game;
mod gamepad;
mod highscores;
mod input;
mod settings;
mod video;

use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{Fullscreen, Window, WindowId};

use crate::audio::AudioEngine;
use crate::game::Game;
use crate::input::{InputState, PlayerControls};
use crate::settings::UserSettings;
use crate::video::{Framebuffer, SCREEN_H, SCREEN_W};

/// Default window dimensions (crisp 4× SNES 256×224 = 1024×896).
const DEFAULT_WIN_W: u32 = (SCREEN_W as u32) * 4;
const DEFAULT_WIN_H: u32 = (SCREEN_H as u32) * 4;

/// Authentic 60 Hz SNES cadence (16.6667 ms/frame).
const FRAME_DURATION: Duration = Duration::from_nanos(16_666_667);

struct CliOpts {
    start_stage: Option<usize>, // 0..47
    two_player: bool,
    battle_zone: Option<usize>, // 0..11
    no_scanlines: bool,
    screenshot: Option<String>,
    screenshot_title: Option<String>,
    screenshot_map: Option<String>,
    screenshot_battle: Option<String>,
    screenshot_options: Option<String>,
}

impl CliOpts {
    fn parse() -> Self {
        let mut opts = Self {
            start_stage: None,
            two_player: false,
            battle_zone: None,
            no_scanlines: false,
            screenshot: None,
            screenshot_title: None,
            screenshot_map: None,
            screenshot_battle: None,
            screenshot_options: None,
        };
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--stage" => {
                    if let Some(s) = args.next() {
                        opts.start_stage = parse_stage_arg(&s);
                    }
                }
                "--2p" => opts.two_player = true,
                "--battle" => {
                    let z = args
                        .next()
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(1)
                        .saturating_sub(1);
                    opts.battle_zone = Some(z.min(11));
                }
                "--no-scanlines" => opts.no_scanlines = true,
                "--screenshot" => opts.screenshot = args.next(),
                "--screenshot-title" => opts.screenshot_title = args.next(),
                "--screenshot-map" => opts.screenshot_map = args.next(),
                "--screenshot-battle" => opts.screenshot_battle = args.next(),
                "--screenshot-options" => opts.screenshot_options = args.next(),
                "--help" | "-h" => {
                    println!("Super Bomberman (1993 Hudson Soft SNES — Native Rust Recreation)");
                    println!("  --stage W-S             Start Story Mode at World 1..6, Stage 1..8 (e.g. 1-1, 3-8)");
                    println!("  --2p                    Start Story Mode in 2-player co-op");
                    println!("  --battle N              Start Battle Mode in Zone 1..12");
                    println!("  --no-scanlines          Disable CRT scanlines");
                    println!("  --screenshot PATH       Render gameplay screenshot to PPM and exit");
                    println!("  --screenshot-title P    Render title screen screenshot to PPM and exit");
                    println!("  --screenshot-battle P   Render battle mode screenshot to PPM and exit");
                    println!("  --screenshot-options P  Render options screen screenshot to PPM and exit");
                    std::process::exit(0);
                }
                _ => {}
            }
        }
        opts
    }
}

fn parse_stage_arg(s: &str) -> Option<usize> {
    if let Some((w, st)) = s.split_once('-') {
        let wi = w.parse::<usize>().ok()?.clamp(1, 6) - 1;
        let si = st.parse::<usize>().ok()?.clamp(1, 8) - 1;
        Some(wi * 8 + si)
    } else {
        let n = s.parse::<usize>().ok()?.clamp(1, 48) - 1;
        Some(n)
    }
}

struct App {
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    fb: Framebuffer,
    game: Game,
    input: InputState,
    audio: AudioEngine,
    next_frame: Instant,
}

impl App {
    fn new(opts: &CliOpts) -> Self {
        let mut settings = UserSettings::load();
        if opts.no_scanlines {
            settings.scanlines = false;
        }
        let audio = AudioEngine::new(settings.effective_volume());
        let mut fb = Framebuffer::new();
        fb.scanlines = settings.scanlines;

        let mut game = Game::new(settings);
        if let Some(zone) = opts.battle_zone {
            game.start_battle(zone, &audio);
            game.enter_playing_immediately(&audio);
        } else if let Some(st) = opts.start_stage {
            game.start_story(opts.two_player, st, &audio);
            game.enter_playing_immediately(&audio);
        } else if opts.two_player {
            game.start_story(true, 0, &audio);
            game.enter_playing_immediately(&audio);
        }

        Self {
            window: None,
            surface: None,
            fb,
            game,
            input: InputState::new(),
            audio,
            next_frame: Instant::now(),
        }
    }

    fn step_and_render(&mut self) {
        let controls = self.input.begin_frame();

        if self.input.toggle_scanlines {
            self.game.settings.scanlines = !self.game.settings.scanlines;
            self.fb.scanlines = self.game.settings.scanlines;
            self.game.settings.save();
        }
        if self.input.toggle_mute {
            self.game.settings.muted = !self.game.settings.muted;
            self.audio.set_volume(self.game.settings.effective_volume());
            self.game.settings.save();
        }
        if self.input.toggle_fullscreen {
            if let Some(ref win) = self.window {
                let fs = if win.fullscreen().is_some() {
                    None
                } else {
                    Some(Fullscreen::Borderless(None))
                };
                win.set_fullscreen(fs);
            }
        }

        self.game.update(&self.input, controls, &self.audio);
        self.fb.scanlines = self.game.settings.scanlines;
        self.input.end_frame();

        self.game.render(&mut self.fb);

        if let (Some(win), Some(surface)) = (&self.window, &mut self.surface) {
            let size = win.inner_size();
            if let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) {
                if surface.resize(w, h).is_ok() {
                    if let Ok(mut buf) = surface.buffer_mut() {
                        self.fb.present(&mut buf, w.get() as usize, h.get() as usize);
                        let _ = buf.present();
                    }
                }
            }
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Super Bomberman")
            .with_inner_size(LogicalSize::new(DEFAULT_WIN_W, DEFAULT_WIN_H))
            .with_min_inner_size(LogicalSize::new(SCREEN_W as u32 * 2, SCREEN_H as u32 * 2));
        let win = Rc::new(
            event_loop
                .create_window(attrs)
                .expect("failed to create window"),
        );
        let ctx = softbuffer::Context::new(win.clone()).expect("failed to create softbuffer context");
        let surface = softbuffer::Surface::new(&ctx, win.clone()).expect("failed to create surface");
        self.window = Some(win);
        self.surface = Some(surface);
        self.next_frame = Instant::now();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state,
                        repeat,
                        ..
                    },
                ..
            } => {
                self.input.handle_key(code, state == ElementState::Pressed, repeat);
            }
            WindowEvent::RedrawRequested => {
                self.step_and_render();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        if now >= self.next_frame {
            self.next_frame = (self.next_frame + FRAME_DURATION).max(now);
            if let Some(ref win) = self.window {
                win.request_redraw();
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame));
    }
}

fn render_headless_screenshots(opts: &CliOpts) -> bool {
    let any = opts.screenshot.is_some()
        || opts.screenshot_title.is_some()
        || opts.screenshot_map.is_some()
        || opts.screenshot_battle.is_some()
        || opts.screenshot_options.is_some();
    if !any {
        return false;
    }

    let settings = UserSettings::default();
    let audio = AudioEngine::new(0.0);
    let mut fb = Framebuffer::new();
    fb.scanlines = false;
    let empty_input = InputState::new();

    if let Some(ref path) = opts.screenshot_title {
        let mut game = Game::new(settings.clone());
        for _ in 0..20 {
            game.update(&empty_input, [PlayerControls::default(); 4], &audio);
        }
        game.render(&mut fb);
        fb.save_ppm(path).expect("failed to save title screenshot");
        println!("Saved title screenshot: {}", path);
    }

    if let Some(ref path) = opts.screenshot_map {
        let mut game = Game::new(settings.clone());
        game.open_world_map(opts.start_stage.unwrap_or(0));
        game.render(&mut fb);
        fb.save_ppm(path).expect("failed to save world map screenshot");
        println!("Saved world map screenshot: {}", path);
    }

    if let Some(ref path) = opts.screenshot {
        let mut game = Game::new(settings.clone());
        let st = opts.start_stage.unwrap_or(0);
        game.start_story(opts.two_player, st, &audio);
        game.enter_playing_immediately(&audio);
        // Simulate a few frames + drop a bomb so gameplay looks lively
        let mut c0 = PlayerControls::default();
        c0.right = true;
        for f in 0..45 {
            c0.bomb_pressed = f == 10;
            c0.bomb = f == 10;
            game.update(
                &empty_input,
                [c0, PlayerControls::default(), PlayerControls::default(), PlayerControls::default()],
                &audio,
            );
        }
        game.render(&mut fb);
        fb.save_ppm(path).expect("failed to save gameplay screenshot");
        println!("Saved gameplay screenshot: {}", path);
    }

    if let Some(ref path) = opts.screenshot_battle {
        let mut game = Game::new(settings.clone());
        let z = opts.battle_zone.unwrap_or(0);
        game.start_battle(z, &audio);
        game.enter_playing_immediately(&audio);
        for _ in 0..60 {
            game.update(&empty_input, [PlayerControls::default(); 4], &audio);
        }
        game.render(&mut fb);
        fb.save_ppm(path).expect("failed to save battle screenshot");
        println!("Saved battle screenshot: {}", path);
    }

    if let Some(ref path) = opts.screenshot_options {
        let mut game = Game::new(settings.clone());
        game.open_options();
        game.render(&mut fb);
        fb.save_ppm(path).expect("failed to save options screenshot");
        println!("Saved options screenshot: {}", path);
    }

    true
}

fn main() {
    let opts = CliOpts::parse();
    if render_headless_screenshots(&opts) {
        return;
    }

    let event_loop = EventLoop::new().expect("failed to create event loop");
    let mut app = App::new(&opts);
    event_loop.run_app(&mut app).expect("event loop failed");
}
