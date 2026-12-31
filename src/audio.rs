//! Authentic 1980 Namco 3-channel WSG (Waveform Sound Generator) synthesizer for Pac-Man over `cpal`.
//!
//! Synthesizes all iconic Pac-Man arcade audio in real time:
//! - Opening 2-voice Pac-Man Start Jingle (B major)
//! - Alternating Waka-Waka dot munching
//! - 5-stage escalating background Siren, Power-Pellet Frightened Warble, and Ghost-Eyes Retreat Warble
//! - Eat Ghost rising sweep, Bonus Fruit chime, Extra Life 1-UP fanfare
//! - Iconic descending Pac-Man Death spiral + double-pop finale
//! - Intermission Cutscene melody
//!
//! Gracefully degrades to silent mode if no audio output device is available.

#![allow(dead_code)]

use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundEffect {
    Waka1,
    Waka2,
    EatGhost,
    EatFruit,
    Death,
    ExtraLife,
    Credit,
    MenuMove,
    MenuSelect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BgLoopMode {
    Off,
    /// Siren pitch stage `0..=4` (higher as dots remaining decrease).
    Siren(u8),
    Frightened,
    EyesRetreat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MusicTrack {
    None,
    IntroJingle,
    Intermission,
}

/// Convert MIDI note number to frequency in Hz (0 = rest).
#[inline]
fn midi_hz(note: u8) -> f32 {
    if note == 0 {
        0.0
    } else {
        440.0 * 2.0_f32.powf((note as f32 - 69.0) / 12.0)
    }
}

/// Namco WSG-style warm 4-bit quantized triangle/sine hybrid waveform.
#[inline]
fn namco_wave(phase: f32) -> f32 {
    let p = phase.fract();
    let s = (p * TAU).sin() * 0.65 + (p * 2.0 * TAU).sin() * 0.25 + (p * 3.0 * TAU).sin() * 0.10;
    // 4-bit Namco WSG quantization feel
    (s * 7.5).round() / 7.5
}

/// Namco WSG stepped triangle waveform (great for bass & siren).
#[inline]
fn namco_tri(phase: f32) -> f32 {
    let p = phase.fract();
    let tri = if p < 0.25 {
        p * 4.0
    } else if p < 0.75 {
        2.0 - p * 4.0
    } else {
        p * 4.0 - 4.0
    };
    (tri * 7.5).round() / 7.5
}

/// Iconic 1980 Pac-Man opening jingle (step = 1/16th note at ~112 BPM -> 0.132s per step, 32 steps = 4.22s).
/// (lead_midi, bass_midi) — MIDI 71 = B4, 83 = B5, 78 = F#5, 75 = D#5, 72 = C5, 84 = C6, 79 = G5, 76 = E5.
const INTRO_NOTES: [(u8, u8); 32] = [
    // Bar 1 (B major)
    (71, 47), (83, 47), (78, 47), (75, 54), (83, 59), (78, 54), (75, 47), (0,  54),
    // Bar 2 (C major)
    (72, 48), (84, 48), (79, 48), (76, 55), (84, 60), (79, 55), (76, 48), (0,  55),
    // Bar 3 (B major)
    (71, 47), (83, 47), (78, 47), (75, 54), (83, 59), (78, 54), (75, 47), (0,  54),
    // Bar 4 (chromatic climb to B5)
    (75, 54), (76, 54), (77, 54), (77, 55), (78, 55), (79, 55), (80, 57), (83, 59),
];

/// Classic upbeat Pac-Man Intermission melody (32 steps, loops during cutscene).
const INTERMISSION_NOTES: [(u8, u8); 32] = [
    (79, 55), (0,  55), (79, 59), (79, 62), (76, 55), (74, 59), (79, 62), (0,  55),
    (79, 55), (76, 59), (74, 62), (72, 55), (74, 59), (76, 62), (79, 55), (0,  59),
    (81, 57), (0,  57), (81, 61), (81, 64), (78, 57), (76, 61), (81, 64), (0,  57),
    (81, 57), (78, 61), (76, 64), (74, 54), (76, 57), (78, 62), (79, 55), (0,  55),
];

#[derive(Clone)]
struct SfxVoice {
    effect: SoundEffect,
    t: f32,
    duration: f32,
    phase: f32,
    gain: f32,
}

impl SfxVoice {
    fn new(effect: SoundEffect) -> Self {
        let (duration, gain) = match effect {
            SoundEffect::Waka1 | SoundEffect::Waka2 => (0.082, 0.30),
            SoundEffect::EatGhost => (0.42, 0.36),
            SoundEffect::EatFruit => (0.28, 0.32),
            SoundEffect::Death => (1.55, 0.38),
            SoundEffect::ExtraLife => (0.95, 0.34),
            SoundEffect::Credit => (0.22, 0.28),
            SoundEffect::MenuMove => (0.045, 0.16),
            SoundEffect::MenuSelect => (0.11, 0.24),
        };
        Self {
            effect,
            t: 0.0,
            duration,
            phase: 0.0,
            gain,
        }
    }

    fn sample(&mut self, dt: f32) -> f32 {
        let p = (self.t / self.duration).clamp(0.0, 1.0);
        let out = match self.effect {
            SoundEffect::Waka1 => {
                // Iconic rising "wa" gulp: ~150 Hz -> ~370 Hz
                let freq = 150.0 + 220.0 * p;
                self.phase += freq * dt;
                let env = (1.0 - (p - 0.35).abs() * 1.4).clamp(0.0, 1.0);
                namco_wave(self.phase) * env
            }
            SoundEffect::Waka2 => {
                // Iconic falling "ka" gulp: ~350 Hz -> ~140 Hz
                let freq = 350.0 - 210.0 * p;
                self.phase += freq * dt;
                let env = (1.0 - (p - 0.35).abs() * 1.4).clamp(0.0, 1.0);
                namco_wave(self.phase) * env
            }
            SoundEffect::EatGhost => {
                // Iconic ascending Pac-Man ghost-chomping sweep
                let freq = 220.0 * 2.0_f32.powf(p * 2.45) + 45.0 * (self.t * 55.0).sin();
                self.phase += freq * dt;
                let env = if p < 0.85 { 1.0 } else { (1.0 - p) / 0.15 };
                namco_wave(self.phase) * env
            }
            SoundEffect::EatFruit => {
                // Crisp rising Namco fruit pickup chirp
                let freq = if p < 0.45 {
                    310.0 + 520.0 * (p / 0.45)
                } else {
                    440.0 + 720.0 * ((p - 0.45) / 0.55)
                };
                self.phase += freq * dt;
                namco_wave(self.phase) * (1.0 - p * 0.45)
            }
            SoundEffect::Death => {
                // Authentic 1980 Pac-Man death: 6 descending pitch warbles + final double-pop!
                if p < 0.78 {
                    let u = p / 0.78;
                    let cycle = (u * 6.0).fract();
                    let step = (u * 6.0).floor();
                    // Base frequency descends across 6 waves
                    let base = 620.0 - step * 68.0;
                    // Each wave dips and arches smoothly
                    let arch = (cycle * TAU).sin() * 95.0;
                    let freq = (base + arch).max(90.0);
                    self.phase += freq * dt;
                    namco_wave(self.phase) * 0.92
                } else if p < 0.86 {
                    // Brief silence before iconic double pop
                    0.0
                } else {
                    let pop_u = (p - 0.86) / 0.14;
                    let freq = if pop_u < 0.48 {
                        220.0 + 560.0 * (pop_u / 0.48)
                    } else {
                        260.0 + 680.0 * ((pop_u - 0.48) / 0.52)
                    };
                    self.phase += freq * dt;
                    let env = 1.0 - (pop_u * 2.0).fract() * 0.65;
                    namco_wave(self.phase) * env
                }
            }
            SoundEffect::ExtraLife => {
                // Authentic rapid 6-pulse high-pitched Pac-Man 1-UP chime!
                let pulse = (p * 6.0).fract();
                let env = if pulse < 0.55 { 1.0 - pulse * 0.7 } else { 0.0 };
                let freq = if pulse < 0.25 { 659.25 } else { 1318.5 };
                self.phase += freq * dt;
                namco_wave(self.phase) * env
            }
            SoundEffect::Credit => {
                let freq = if p < 0.45 { 987.77 } else { 1318.51 };
                self.phase += freq * dt;
                namco_wave(self.phase) * (1.0 - p * 0.6)
            }
            SoundEffect::MenuMove => {
                self.phase += 660.0 * dt;
                namco_tri(self.phase) * (1.0 - p)
            }
            SoundEffect::MenuSelect => {
                let freq = if p < 0.5 { 523.25 } else { 783.99 };
                self.phase += freq * dt;
                namco_wave(self.phase) * (1.0 - p * 0.5)
            }
        };
        self.t += dt;
        out * self.gain
    }

    fn finished(&self) -> bool {
        self.t >= self.duration
    }
}

struct PacAudioMixer {
    sample_rate: f32,
    volume: f32,
    music_enabled: bool,
    voices: Vec<SfxVoice>,
    bg_mode: BgLoopMode,
    bg_phase: f32,
    bg_lfo: f32,
    music_track: MusicTrack,
    music_time: f32,
    lead_phase: f32,
    bass_phase: f32,
}

impl PacAudioMixer {
    fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            volume: 0.75,
            music_enabled: true,
            voices: Vec::with_capacity(12),
            bg_mode: BgLoopMode::Off,
            bg_phase: 0.0,
            bg_lfo: 0.0,
            music_track: MusicTrack::None,
            music_time: 0.0,
            lead_phase: 0.0,
            bass_phase: 0.0,
        }
    }

    fn play_sfx(&mut self, effect: SoundEffect) {
        // Keep waka crisp by replacing any prior waka voice
        if matches!(effect, SoundEffect::Waka1 | SoundEffect::Waka2) {
            self.voices.retain(|v| !matches!(v.effect, SoundEffect::Waka1 | SoundEffect::Waka2));
        }
        if self.voices.len() >= 10 {
            self.voices.remove(0);
        }
        self.voices.push(SfxVoice::new(effect));
    }

    fn next_sample(&mut self) -> f32 {
        let dt = 1.0 / self.sample_rate;
        let mut mix = 0.0f32;

        // 1. Music track (Intro jingle or Intermission ragtime)
        if self.music_enabled && self.music_track != MusicTrack::None {
            let (notes, step_dur, loops): (&[(u8, u8)], f32, bool) = match self.music_track {
                MusicTrack::IntroJingle => (&INTRO_NOTES, 0.132, false),
                MusicTrack::Intermission => (&INTERMISSION_NOTES, 0.128, true),
                MusicTrack::None => (&[], 1.0, false),
            };
            let idx_raw = (self.music_time / step_dur) as usize;
            if idx_raw >= notes.len() {
                if loops {
                    self.music_time -= notes.len() as f32 * step_dur;
                } else {
                    self.music_track = MusicTrack::None;
                }
            }
            if self.music_track != MusicTrack::None {
                let idx = ((self.music_time / step_dur) as usize) % notes.len();
                let local_p = (self.music_time / step_dur).fract();
                let (lead, bass) = notes[idx];
                if lead != 0 {
                    let env = if local_p < 0.84 { 1.0 - local_p * 0.25 } else { 0.0 };
                    self.lead_phase += midi_hz(lead) * dt;
                    mix += namco_wave(self.lead_phase) * 0.26 * env;
                }
                if bass != 0 {
                    let env = if local_p < 0.78 { 1.0 - local_p * 0.35 } else { 0.0 };
                    self.bass_phase += midi_hz(bass) * dt;
                    mix += namco_tri(self.bass_phase) * 0.20 * env;
                }
                self.music_time += dt;
            }
        }

        // 2. Continuous arcade background sound (Siren / Frightened / Eyes Retreat)
        // Suppressed during intro jingle or death sound so they stand out cleanly.
        let death_active = self.voices.iter().any(|v| v.effect == SoundEffect::Death);
        if self.music_track == MusicTrack::None && !death_active {
            match self.bg_mode {
                BgLoopMode::Off => {}
                BgLoopMode::Siren(stage) => {
                    let s = stage.min(4) as f32;
                    let lfo_hz = 1.95 + s * 0.42;
                    let lo_hz = 310.0 + s * 48.0;
                    let hi_hz = 470.0 + s * 78.0;
                    self.bg_lfo = (self.bg_lfo + lfo_hz * dt).fract();
                    // Smooth triangle LFO sweep up and down
                    let sweep = if self.bg_lfo < 0.5 {
                        self.bg_lfo * 2.0
                    } else {
                        2.0 - self.bg_lfo * 2.0
                    };
                    let freq = lo_hz + (hi_hz - lo_hz) * sweep;
                    self.bg_phase += freq * dt;
                    mix += namco_tri(self.bg_phase) * 0.14;
                }
                BgLoopMode::Frightened => {
                    // Authentic power-pellet pulsing warble
                    self.bg_lfo = (self.bg_lfo + 6.2 * dt).fract();
                    let freq = 125.0 + 160.0 * self.bg_lfo;
                    self.bg_phase += freq * dt;
                    mix += namco_wave(self.bg_phase) * 0.17;
                }
                BgLoopMode::EyesRetreat => {
                    // High-pitched rapid returning-eyes warble
                    self.bg_lfo = (self.bg_lfo + 9.5 * dt).fract();
                    let sweep = 1.0 - self.bg_lfo;
                    let freq = 420.0 + 460.0 * sweep;
                    self.bg_phase += freq * dt;
                    mix += namco_wave(self.bg_phase) * 0.16;
                }
            }
        }

        // 3. One-shot SFX voices
        let mut i = 0;
        while i < self.voices.len() {
            mix += self.voices[i].sample(dt);
            if self.voices[i].finished() {
                self.voices.swap_remove(i);
            } else {
                i += 1;
            }
        }

        (mix * self.volume).clamp(-0.95, 0.95)
    }
}

pub struct AudioEngine {
    mixer: Arc<Mutex<PacAudioMixer>>,
    muted: Arc<AtomicBool>,
    _stream: Option<cpal::Stream>,
}

impl AudioEngine {
    pub fn new() -> Self {
        let muted = Arc::new(AtomicBool::new(false));
        let host = cpal::default_host();
        let Some(device) = host.default_output_device() else {
            return Self::new_silent();
        };
        let Ok(config) = device.default_output_config() else {
            return Self::new_silent();
        };
        let sample_rate = config.sample_rate().0 as f32;
        let channels = config.channels() as usize;
        let mixer = Arc::new(Mutex::new(PacAudioMixer::new(sample_rate)));

        let m_cb = Arc::clone(&mixer);
        let mute_cb = Arc::clone(&muted);

        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device
                .build_output_stream(
                    &config.into(),
                    move |data: &mut [f32], _| {
                        let is_muted = mute_cb.load(Ordering::Relaxed);
                        if let Ok(mut mx) = m_cb.lock() {
                            for frame in data.chunks_mut(channels) {
                                let v = if is_muted { 0.0 } else { mx.next_sample() };
                                for ch in frame.iter_mut() {
                                    *ch = v;
                                }
                            }
                        } else {
                            data.fill(0.0);
                        }
                    },
                    |_| {},
                    None,
                )
                .ok(),
            cpal::SampleFormat::I16 => device
                .build_output_stream(
                    &config.into(),
                    move |data: &mut [i16], _| {
                        let is_muted = mute_cb.load(Ordering::Relaxed);
                        if let Ok(mut mx) = m_cb.lock() {
                            for frame in data.chunks_mut(channels) {
                                let v = if is_muted { 0.0 } else { mx.next_sample() };
                                let iv = (v * i16::MAX as f32) as i16;
                                for ch in frame.iter_mut() {
                                    *ch = iv;
                                }
                            }
                        } else {
                            data.fill(0);
                        }
                    },
                    |_| {},
                    None,
                )
                .ok(),
            _ => None,
        };

        if let Some(ref s) = stream {
            let _ = s.play();
        }

        Self {
            mixer,
            muted,
            _stream: stream,
        }
    }

    pub fn new_silent() -> Self {
        Self {
            mixer: Arc::new(Mutex::new(PacAudioMixer::new(44_100.0))),
            muted: Arc::new(AtomicBool::new(true)),
            _stream: None,
        }
    }

    pub fn play(&self, effect: SoundEffect) {
        if let Ok(mut mx) = self.mixer.lock() {
            mx.play_sfx(effect);
        }
    }

    pub fn set_bg_loop(&self, mode: BgLoopMode) {
        if let Ok(mut mx) = self.mixer.lock() {
            mx.bg_mode = mode;
        }
    }

    pub fn play_music(&self, track: MusicTrack) {
        if let Ok(mut mx) = self.mixer.lock() {
            mx.music_track = track;
            mx.music_time = 0.0;
            mx.lead_phase = 0.0;
            mx.bass_phase = 0.0;
        }
    }

    pub fn stop_music(&self) {
        if let Ok(mut mx) = self.mixer.lock() {
            mx.music_track = MusicTrack::None;
        }
    }

    pub fn set_volume(&self, vol: f32) {
        if let Ok(mut mx) = self.mixer.lock() {
            mx.volume = vol.clamp(0.0, 1.0);
        }
    }

    pub fn set_muted(&self, m: bool) {
        self.muted.store(m, Ordering::Relaxed);
    }

    pub fn set_music_enabled(&self, enabled: bool) {
        if let Ok(mut mx) = self.mixer.lock() {
            mx.music_enabled = enabled;
        }
    }
}
