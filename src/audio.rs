//! Authentic SNES SPC700 / DBoot sample-based audio engine for Super Bomberman over `cpal`.
//!
//! Plays the REAL SNES Super Bomberman soundtrack and sound effects extracted directly from
//! `reference/superbomberman/dboot/`:
//! - `assets/audio_samples.bin`: All 26 authentic 32 kHz 16-bit PCM samples with loop points
//! - `assets/audio_instruments.bin`: All 24 instrument definitions (sample ID, 16-bit tuning,
//!   and multi-zone drum kit mapping)
//! - `assets/audio_sfx.bin`: All 32 authentic DBoot sound effect bytecode scripts
//! - `assets/audio_songs.bin`: All 15 authentic DBoot multi-channel songs (Title, Worlds 1–6,
//!   Boss 1–2, Boss 3–6, Battle Mode, Battle Menu, Stage Clear, Victory, Game Over, Draw)

#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

const SAMPLES_RAW: &[u8] = include_bytes!("../assets/audio_samples.bin");
const INSTRUMENTS_RAW: &[u8] = include_bytes!("../assets/audio_instruments.bin");
const SFX_RAW: &[u8] = include_bytes!("../assets/audio_sfx.bin");
const SONGS_RAW: &[u8] = include_bytes!("../assets/audio_songs.bin");

const SNES_SAMPLE_RATE: f32 = 32_000.0;

/// Authentic Super Bomberman sound effect IDs matching `enums.asm` (`SOUND_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Sfx {
    MenuSelect = 0,
    MenuConfirm = 1,
    PowerUp = 2,
    ExtraLife = 3,
    ExitOpen = 4,
    HurryUp = 5,
    SuddenDeathBlock = 7,
    Punch = 8,
    Warp = 9,
    Poison = 10,
    Trampoline = 11,
    Pause = 14,
    Kick = 15,
    Explosion = 21,
    EnemyDie = 22,
    BossDeath = 24,
    BossHit = 27,
    BombPlace = 30,
    PlayerDie = 31,
}

/// Authentic Super Bomberman music tracks matching `SONG_IDS` in `tools/extract_assets.py`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MusicTrack {
    None,
    Title,       // song_0
    World1,      // song_2
    World2,      // song_4
    World3,      // song_6
    World4,      // song_11
    World5,      // song_20
    World6,      // song_8
    Boss1,       // song_10
    Boss3,       // song_23
    Battle,      // song_22
    BattleMenu,  // song_18
    StageClear,  // song_14
    Victory,     // song_17
    GameOver,    // song_15
    Draw,        // song_16
    WorldMap,    // song_7
}

impl MusicTrack {
    fn song_slot(self) -> Option<usize> {
        match self {
            MusicTrack::None => None,
            MusicTrack::Title => Some(0),
            MusicTrack::World1 => Some(1),
            MusicTrack::World2 => Some(2),
            MusicTrack::World3 => Some(3),
            MusicTrack::World4 => Some(4),
            MusicTrack::World5 => Some(5),
            MusicTrack::World6 => Some(6),
            MusicTrack::Boss1 => Some(7),
            MusicTrack::Boss3 => Some(8),
            MusicTrack::Battle => Some(9),
            MusicTrack::BattleMenu => Some(10),
            MusicTrack::StageClear => Some(11),
            MusicTrack::Victory => Some(12),
            MusicTrack::GameOver => Some(13),
            MusicTrack::Draw => Some(14),
            MusicTrack::WorldMap => Some(15),
        }
    }

    fn loops(self) -> bool {
        !matches!(
            self,
            MusicTrack::StageClear | MusicTrack::GameOver | MusicTrack::Draw
        )
    }

    pub fn for_world(world_idx: usize) -> Self {
        match world_idx {
            0 => MusicTrack::World1,
            1 => MusicTrack::World2,
            2 => MusicTrack::World3,
            3 => MusicTrack::World4,
            4 => MusicTrack::World5,
            _ => MusicTrack::World6,
        }
    }

    pub fn for_boss(world_idx: usize) -> Self {
        if world_idx < 2 {
            MusicTrack::Boss1
        } else {
            MusicTrack::Boss3
        }
    }
}

struct SampleData {
    pcm: Vec<f32>,
    loop_start: usize,
    looped: bool,
}

#[derive(Clone, Copy)]
struct InstZone {
    sample_id: usize,
    tuning_semitones: f32,
    max_note: u8,
    adsr1: u8,
    adsr2: u8,
}

impl InstZone {
    /// Approximate SNES S-DSP ADSR decay rate (per second) from hardware ADSR1/ADSR2 registers.
    fn snes_decay_rate(&self) -> f32 {
        let sr = (self.adsr2 & 0x1F) as f32;
        let sl = ((self.adsr2 >> 5) & 0x07) as f32;
        // Higher SR = faster sustain decay; lower SL = deeper initial drop
        let base = 0.4 + (sr / 31.0) * 3.0 + ((7.0 - sl) / 7.0) * 0.8;
        base.clamp(0.45, 5.0)
    }
}

struct Instrument {
    zones: Vec<InstZone>,
}

impl Instrument {
    fn resolve(&self, midi_note: u8) -> InstZone {
        for &z in &self.zones {
            if midi_note <= z.max_note {
                return z;
            }
        }
        *self.zones.last().unwrap_or(&InstZone {
            sample_id: 0,
            tuning_semitones: 0.0,
            max_note: 127,
            adsr1: 0xAD,
            adsr2: 0xCF,
        })
    }
}

#[derive(Clone, Copy)]
struct SongEvent {
    tick: u16,
    voice: u8,
    kind: u8, // 1=NoteOn, 2=NoteOff, 3=SetInst, 4=SetVol
    a: u8,
    b: u8,
}

struct SongData {
    tempo: u16,
    length_ticks: u16,
    events: Vec<SongEvent>,
}

#[derive(Clone)]
struct SamplerVoice {
    active: bool,
    releasing: bool,
    sample_id: usize,
    pos: f32,
    step: f32,
    env: f32,
    attack_env: f32,
    decay_rate: f32,
    gain: f32,
    pan_l: f32,
    pan_r: f32,
    inst_id: usize,
    chan_vol: f32,
}

impl Default for SamplerVoice {
    fn default() -> Self {
        Self {
            active: false,
            releasing: false,
            sample_id: 0,
            pos: 0.0,
            step: 1.0,
            env: 0.0,
            attack_env: 0.0,
            decay_rate: 0.0,
            gain: 0.5,
            pan_l: 0.707,
            pan_r: 0.707,
            inst_id: 0,
            chan_vol: 0.65,
        }
    }
}

#[derive(Clone)]
struct SfxRunner {
    script_id: usize,
    pc: usize,
    wait_samples: f32,
    inst_id: usize,
    pitch: u16,
    vol: f32,
    voice: SamplerVoice,
}

struct AudioBank {
    samples: Vec<SampleData>,
    instruments: Vec<Instrument>,
    sfx_scripts: Vec<Vec<u8>>,
    songs: Vec<SongData>,
}

impl AudioBank {
    fn load() -> Self {
        // 1. Samples
        let sample_count = u16::from_le_bytes([SAMPLES_RAW[0], SAMPLES_RAW[1]]) as usize;
        let hdr_end = 2 + sample_count * 14;
        let mut samples = Vec::with_capacity(sample_count);
        for i in 0..sample_count {
            let o = 2 + i * 14;
            let nframes = u32::from_le_bytes([
                SAMPLES_RAW[o],
                SAMPLES_RAW[o + 1],
                SAMPLES_RAW[o + 2],
                SAMPLES_RAW[o + 3],
            ]) as usize;
            let loop_start = u32::from_le_bytes([
                SAMPLES_RAW[o + 4],
                SAMPLES_RAW[o + 5],
                SAMPLES_RAW[o + 6],
                SAMPLES_RAW[o + 7],
            ]) as usize;
            let looped = SAMPLES_RAW[o + 8] != 0;
            let byte_off = u32::from_le_bytes([
                SAMPLES_RAW[o + 10],
                SAMPLES_RAW[o + 11],
                SAMPLES_RAW[o + 12],
                SAMPLES_RAW[o + 13],
            ]) as usize;
            let start = hdr_end + byte_off;
            let mut pcm = Vec::with_capacity(nframes);
            for f in 0..nframes {
                let p = start + f * 2;
                let s = i16::from_le_bytes([SAMPLES_RAW[p], SAMPLES_RAW[p + 1]]);
                pcm.push(s as f32 / 32768.0);
            }
            samples.push(SampleData {
                pcm,
                loop_start: loop_start.min(nframes.saturating_sub(1)),
                looped,
            });
        }

        // 2. Instruments (6 bytes per zone: sample_id, tuning_i16, max_note, adsr1, adsr2)
        let inst_count = INSTRUMENTS_RAW[0] as usize;
        let mut pos = 1;
        let mut instruments = Vec::with_capacity(inst_count);
        for _ in 0..inst_count {
            let nzones = INSTRUMENTS_RAW[pos] as usize;
            pos += 1;
            let mut zones = Vec::with_capacity(nzones);
            for _ in 0..nzones {
                let sample_id = INSTRUMENTS_RAW[pos] as usize;
                let tuning = i16::from_le_bytes([INSTRUMENTS_RAW[pos + 1], INSTRUMENTS_RAW[pos + 2]]);
                let max_note = INSTRUMENTS_RAW[pos + 3];
                let adsr1 = INSTRUMENTS_RAW[pos + 4];
                let adsr2 = INSTRUMENTS_RAW[pos + 5];
                pos += 6;
                zones.push(InstZone {
                    sample_id: sample_id.min(samples.len().saturating_sub(1)),
                    tuning_semitones: tuning as f32 / 256.0,
                    max_note,
                    adsr1,
                    adsr2,
                });
            }
            instruments.push(Instrument { zones });
        }

        // 3. SFX scripts
        let sfx_count = SFX_RAW[0] as usize;
        let sfx_blob_start = 1 + sfx_count * 6;
        let mut sfx_scripts = Vec::with_capacity(sfx_count);
        for i in 0..sfx_count {
            let o = 1 + i * 6;
            let len = u16::from_le_bytes([SFX_RAW[o], SFX_RAW[o + 1]]) as usize;
            let off = u32::from_le_bytes([
                SFX_RAW[o + 2],
                SFX_RAW[o + 3],
                SFX_RAW[o + 4],
                SFX_RAW[o + 5],
            ]) as usize;
            let s = sfx_blob_start + off;
            sfx_scripts.push(SFX_RAW[s..s + len].to_vec());
        }

        // 4. Songs
        let song_count = SONGS_RAW[0] as usize;
        let song_blob_start = 1 + song_count * 8;
        let mut songs = Vec::with_capacity(song_count);
        for i in 0..song_count {
            let o = 1 + i * 8;
            let len = u32::from_le_bytes([
                SONGS_RAW[o],
                SONGS_RAW[o + 1],
                SONGS_RAW[o + 2],
                SONGS_RAW[o + 3],
            ]) as usize;
            let off = u32::from_le_bytes([
                SONGS_RAW[o + 4],
                SONGS_RAW[o + 5],
                SONGS_RAW[o + 6],
                SONGS_RAW[o + 7],
            ]) as usize;
            let s = song_blob_start + off;
            let data = &SONGS_RAW[s..s + len];
            let tempo = u16::from_le_bytes([data[0], data[1]]);
            let length_ticks = u16::from_le_bytes([data[2], data[3]]);
            let num_events = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
            let mut events = Vec::with_capacity(num_events);
            for e in 0..num_events {
                let eo = 8 + e * 6;
                events.push(SongEvent {
                    tick: u16::from_le_bytes([data[eo], data[eo + 1]]),
                    voice: data[eo + 2],
                    kind: data[eo + 3],
                    a: data[eo + 4],
                    b: data[eo + 5],
                });
            }
            songs.push(SongData {
                tempo,
                length_ticks,
                events,
            });
        }

        Self {
            samples,
            instruments,
            sfx_scripts,
            songs,
        }
    }
}

struct SpcMixer {
    bank: AudioBank,
    out_rate: f32,
    volume: f32,

    // Music sequencer state
    track: MusicTrack,
    song_tick: u32,
    song_event_idx: usize,
    tick_accum: f32,
    music_voices: [SamplerVoice; 24],

    // Active SFX script runners (up to 8 simultaneous SNES SFX voices)
    sfx_runners: Vec<SfxRunner>,

    // Authentic SNES S-DSP stereo echo delay buffer (~110 ms)
    echo_l: Vec<f32>,
    echo_r: Vec<f32>,
    echo_pos: usize,
}

impl SpcMixer {
    fn new(out_rate: f32) -> Self {
        let echo_len = ((out_rate * 0.11) as usize).max(256);
        Self {
            bank: AudioBank::load(),
            out_rate,
            volume: 0.8,
            track: MusicTrack::None,
            song_tick: 0,
            song_event_idx: 0,
            tick_accum: 0.0,
            music_voices: std::array::from_fn(|_| SamplerVoice::default()),
            sfx_runners: Vec::with_capacity(8),
            echo_l: vec![0.0; echo_len],
            echo_r: vec![0.0; echo_len],
            echo_pos: 0,
        }
    }

    fn set_track(&mut self, track: MusicTrack) {
        if self.track == track {
            return;
        }
        self.track = track;
        self.song_tick = 0;
        self.song_event_idx = 0;
        self.tick_accum = 0.0;
        for v in &mut self.music_voices {
            *v = SamplerVoice::default();
        }
    }

    fn trigger_sfx(&mut self, sfx: Sfx) {
        let sid = sfx as usize;
        if sid >= self.bank.sfx_scripts.len() {
            return;
        }
        if self.sfx_runners.len() >= 8 {
            self.sfx_runners.remove(0);
        }
        self.sfx_runners.push(SfxRunner {
            script_id: sid,
            pc: 0,
            wait_samples: 0.0,
            inst_id: 0,
            pitch: 0x1000,
            vol: 0.8,
            voice: SamplerVoice::default(),
        });
    }

    #[inline]
    fn sample_voice(bank: &AudioBank, v: &mut SamplerVoice, out_rate: f32) -> f32 {
        if !v.active {
            return 0.0;
        }
        let samp = &bank.samples[v.sample_id];
        if samp.pcm.is_empty() {
            v.active = false;
            return 0.0;
        }

        let idx = v.pos as usize;
        let frac = v.pos - idx as f32;
        let s0 = samp.pcm[idx];
        let next_idx = if idx + 1 < samp.pcm.len() {
            idx + 1
        } else if samp.looped {
            samp.loop_start
        } else {
            idx
        };
        let s1 = samp.pcm[next_idx];
        let val = s0 + (s1 - s0) * frac;

        v.pos += v.step;
        if v.pos >= samp.pcm.len() as f32 {
            if samp.looped && samp.loop_start < samp.pcm.len() {
                let loop_len = (samp.pcm.len() - samp.loop_start) as f32;
                v.pos = samp.loop_start as f32 + (v.pos - samp.pcm.len() as f32) % loop_len;
            } else {
                v.active = false;
            }
        }

        // Smooth ~2.5ms anti-click attack ramp + per-instrument natural decay + release
        if v.attack_env < 1.0 {
            v.attack_env = (v.attack_env + 400.0 / out_rate).min(1.0);
        }
        if v.decay_rate > 0.0 {
            v.env *= 1.0 - v.decay_rate / out_rate;
            if v.env < 0.002 {
                v.env = 0.0;
                v.active = false;
            }
        }
        if v.releasing {
            v.env -= 16.0 / out_rate;
            if v.env <= 0.0 {
                v.env = 0.0;
                v.active = false;
            }
        }

        val * v.attack_env * v.env * v.gain
    }

    fn advance_music(&mut self) {
        let Some(slot) = self.track.song_slot() else {
            return;
        };
        if slot >= self.bank.songs.len() {
            return;
        }
        let tempo = self.bank.songs[slot].tempo.max(40) as f32;
        // Authentic SNES DBoot tracker tick rate (~tempo / 4.3 ticks/sec)
        let ticks_per_sec = tempo / 4.3;
        self.tick_accum += ticks_per_sec / self.out_rate;

        while self.tick_accum >= 1.0 {
            self.tick_accum -= 1.0;
            let song = &self.bank.songs[slot];

            while self.song_event_idx < song.events.len()
                && (song.events[self.song_event_idx].tick as u32) <= self.song_tick
            {
                let ev = song.events[self.song_event_idx];
                self.song_event_idx += 1;
                let vid = (ev.voice as usize).min(23);
                match ev.kind {
                    3 => {
                        // SetInst
                        self.music_voices[vid].inst_id =
                            (ev.a as usize).min(self.bank.instruments.len().saturating_sub(1));
                    }
                    4 => {
                        // SetVol
                        self.music_voices[vid].chan_vol = (ev.a as f32 / 127.0).clamp(0.05, 1.0);
                    }
                    5 => {
                        // SetPan (SNES DBoot pan ~0..255, 128 = center)
                        let p = (ev.a as f32 / 255.0).clamp(0.0, 1.0);
                        self.music_voices[vid].pan_l = (1.0 - p).sqrt();
                        self.music_voices[vid].pan_r = p.sqrt();
                    }
                    2 => {
                        // NoteOff
                        self.music_voices[vid].releasing = true;
                    }
                    1 => {
                        // NoteOn
                        let inst_id = self.music_voices[vid].inst_id;
                        let zone = self.bank.instruments[inst_id].resolve(ev.a);
                        // Drum kit (inst 3) plays native 32 kHz drum samples without melodic transpose
                        let step = if inst_id == 3 {
                            (SNES_SAMPLE_RATE / self.out_rate).clamp(0.1, 4.0)
                        } else {
                            let semitones = (ev.a as f32 - 60.0) + zone.tuning_semitones;
                            let pitch_ratio = 2.0f32.powf(semitones / 12.0);
                            (pitch_ratio * SNES_SAMPLE_RATE / self.out_rate).clamp(0.05, 6.0)
                        };
                        let vel = ((ev.b as f32 + 4.0) / 16.0).clamp(0.25, 1.0);
                        // Use real SNES hardware ADSR decay rate from instrument_N.bin
                        let decay_rate = if inst_id == 3 {
                            4.5
                        } else {
                            zone.snes_decay_rate()
                        };
                        let v = &mut self.music_voices[vid];
                        v.active = true;
                        v.releasing = false;
                        v.sample_id = zone.sample_id;
                        v.pos = 0.0;
                        v.step = step;
                        v.env = 1.0;
                        v.attack_env = 0.0;
                        v.decay_rate = decay_rate;
                        v.gain = v.chan_vol * vel * 0.24;
                    }
                    _ => {}
                }
            }

            self.song_tick += 1;
            if self.song_tick >= song.length_ticks.max(1) as u32 {
                if self.track.loops() {
                    self.song_tick = 0;
                    self.song_event_idx = 0;
                } else {
                    self.track = MusicTrack::None;
                    break;
                }
            }
        }
    }

    fn advance_sfx(&mut self) -> f32 {
        // DBoot SFX tick ~ 60 Hz (SNES VBlank timer)
        let samples_per_tick = self.out_rate / 60.0;
        let mut sfx_sum = 0.0f32;
        let mut i = 0;
        while i < self.sfx_runners.len() {
            let mut finished = false;
            {
                let runner = &mut self.sfx_runners[i];
                if runner.wait_samples > 0.0 {
                    runner.wait_samples -= 1.0;
                }
                while runner.wait_samples <= 0.0 {
                    let script = &self.bank.sfx_scripts[runner.script_id];
                    if runner.pc >= script.len() {
                        finished = true;
                        break;
                    }
                    let op = script[runner.pc];
                    runner.pc += 1;
                    match op {
                        0 => {
                            // END
                            runner.voice.releasing = true;
                            finished = true;
                            break;
                        }
                        1 => {
                            // INST
                            if runner.pc < script.len() {
                                runner.inst_id = (script[runner.pc] as usize)
                                    .min(self.bank.instruments.len().saturating_sub(1));
                                runner.pc += 1;
                            }
                        }
                        2 => {
                            // VOLUME(l, r)
                            if runner.pc + 1 < script.len() {
                                let vl = script[runner.pc] as f32;
                                let vr = script[runner.pc + 1] as f32;
                                runner.vol = ((vl + vr) * 0.5 / 127.0).clamp(0.1, 1.3);
                                runner.pc += 2;
                            }
                        }
                        3 => {
                            // PITCH(u16)
                            if runner.pc + 1 < script.len() {
                                runner.pitch =
                                    u16::from_le_bytes([script[runner.pc], script[runner.pc + 1]]);
                                runner.pc += 2;
                                // Update live voice pitch immediately (supports SNES pitch bends!)
                                runner.voice.step = ((runner.pitch as f32 / 4096.0)
                                    * (SNES_SAMPLE_RATE / self.out_rate))
                                    .clamp(0.04, 8.0);
                            }
                        }
                        4 => {
                            // PLAY
                            let zone = self.bank.instruments[runner.inst_id].resolve(60);
                            runner.voice.active = true;
                            runner.voice.releasing = false;
                            runner.voice.sample_id = zone.sample_id;
                            runner.voice.pos = 0.0;
                            runner.voice.step = ((runner.pitch as f32 / 4096.0)
                                * (SNES_SAMPLE_RATE / self.out_rate))
                                .clamp(0.04, 6.0);
                            runner.voice.env = 1.0;
                            runner.voice.attack_env = 0.0;
                            runner.voice.decay_rate = 1.5;
                            runner.voice.gain = runner.vol * 0.55;
                        }
                        5 => {
                            // STOP
                            runner.voice.releasing = true;
                        }
                        6 => {
                            // WAIT(ticks)
                            if runner.pc < script.len() {
                                let ticks = script[runner.pc].max(1) as f32;
                                runner.pc += 1;
                                runner.wait_samples = ticks * samples_per_tick;
                            }
                        }
                        _ => {
                            finished = true;
                            break;
                        }
                    }
                }
                sfx_sum += Self::sample_voice(&self.bank, &mut runner.voice, self.out_rate);
            }

            if finished && !self.sfx_runners[i].voice.active {
                self.sfx_runners.remove(i);
            } else {
                i += 1;
            }
        }
        sfx_sum
    }

    fn next_stereo_sample(&mut self) -> (f32, f32) {
        self.advance_music();

        let mut ml = 0.0f32;
        let mut mr = 0.0f32;
        for v in &mut self.music_voices {
            let s = Self::sample_voice(&self.bank, v, self.out_rate);
            ml += s * v.pan_l;
            mr += s * v.pan_r;
        }

        // Authentic SNES SPC700 warm stereo echo on music bus
        let el = self.echo_l[self.echo_pos];
        let er = self.echo_r[self.echo_pos];
        self.echo_l[self.echo_pos] = (ml + er * 0.22).clamp(-1.5, 1.5);
        self.echo_r[self.echo_pos] = (mr + el * 0.22).clamp(-1.5, 1.5);
        self.echo_pos = (self.echo_pos + 1) % self.echo_l.len();

        let sfx_sum = self.advance_sfx();
        let out_l = (((ml + el * 0.14) * 0.75 + sfx_sum) * self.volume).clamp(-0.95, 0.95);
        let out_r = (((mr + er * 0.14) * 0.75 + sfx_sum) * self.volume).clamp(-0.95, 0.95);
        (out_l, out_r)
    }

    fn next_sample(&mut self) -> f32 {
        let (l, r) = self.next_stereo_sample();
        (l + r) * 0.5
    }
}

pub struct AudioEngine {
    mixer: Arc<Mutex<SpcMixer>>,
    _stream: Option<cpal::Stream>,
}

impl AudioEngine {
    pub fn new(initial_volume: f32) -> Self {
        let host = cpal::default_host();
        if let Some(device) = host.default_output_device() {
            if let Ok(config) = device.default_output_config() {
                let out_rate = config.sample_rate().0 as f32;
                let channels = config.channels() as usize;
                let mixer = Arc::new(Mutex::new(SpcMixer::new(out_rate)));
                if let Ok(mut m) = mixer.lock() {
                    m.volume = initial_volume;
                }
                let mixer_cb = Arc::clone(&mixer);
                let stream = device
                    .build_output_stream(
                        &config.into(),
                        move |data: &mut [f32], _| {
                            if let Ok(mut m) = mixer_cb.lock() {
                                for frame in data.chunks_mut(channels) {
                                    let (l, r) = m.next_stereo_sample();
                                    if frame.len() >= 2 {
                                        frame[0] = l;
                                        frame[1] = r;
                                        for ch in frame.iter_mut().skip(2) {
                                            *ch = (l + r) * 0.5;
                                        }
                                    } else if let Some(ch) = frame.first_mut() {
                                        *ch = (l + r) * 0.5;
                                    }
                                }
                            } else {
                                data.fill(0.0);
                            }
                        },
                        |_err| {},
                        None,
                    )
                    .ok();
                if let Some(ref st) = stream {
                    let _ = st.play();
                }
                return Self {
                    mixer,
                    _stream: stream,
                };
            }
        }

        let mixer = Arc::new(Mutex::new(SpcMixer::new(44_100.0)));
        if let Ok(mut m) = mixer.lock() {
            m.volume = initial_volume;
        }
        Self {
            mixer,
            _stream: None,
        }
    }

    pub fn play(&self, sfx: Sfx) {
        if let Ok(mut m) = self.mixer.lock() {
            m.trigger_sfx(sfx);
        }
    }

    pub fn set_music(&self, track: MusicTrack) {
        if let Ok(mut m) = self.mixer.lock() {
            m.set_track(track);
        }
    }

    pub fn set_volume(&self, volume: f32) {
        if let Ok(mut m) = self.mixer.lock() {
            m.volume = volume.clamp(0.0, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snes_songs_and_sfx_produce_clean_audio() {
        let mut mixer = SpcMixer::new(44_100.0);
        for track in [
            MusicTrack::Title,
            MusicTrack::World1,
            MusicTrack::Boss1,
            MusicTrack::Battle,
            MusicTrack::StageClear,
        ] {
            mixer.set_track(track);
            let mut max_amp = 0.0f32;
            for _ in 0..44_100 {
                let s = mixer.next_sample();
                assert!(s.is_finite(), "NaN/Inf in {:?}", track);
                max_amp = max_amp.max(s.abs());
            }
            assert!(max_amp > 0.02, "Silent track {:?}", track);
        }

        mixer.set_track(MusicTrack::None);
        for sfx in [
            Sfx::MenuSelect,
            Sfx::BombPlace,
            Sfx::Explosion,
            Sfx::PowerUp,
            Sfx::PlayerDie,
            Sfx::EnemyDie,
        ] {
            mixer.trigger_sfx(sfx);
            let mut max_amp = 0.0f32;
            for _ in 0..22_050 {
                let s = mixer.next_sample();
                assert!(s.is_finite(), "NaN/Inf in {:?}", sfx);
                max_amp = max_amp.max(s.abs());
            }
            assert!(max_amp > 0.02, "Silent SFX {:?}", sfx);
        }
    }
}
