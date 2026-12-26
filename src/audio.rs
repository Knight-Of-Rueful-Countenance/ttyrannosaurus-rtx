//! Every sound is synthesized live. No samples were harmed, or used.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::f32::consts::TAU;
use crate::music::{self, Stem};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Copy, PartialEq)]
pub enum Sfx {
    Thud,
    Boom,
    Roar,
    Suck,
    Trombone,
    Pop,
}

struct Voice {
    kind: Sfx,
    t: f32,
    pitch: f32,
    phase: f32,
    low: f32,
}

/// State shared with the audio callback.
#[derive(Default)]
struct Shared {
    voices: Mutex<Vec<Voice>>,
    score: OnceLock<[Stem; 3]>,
    muted: AtomicBool,
    music: AtomicBool,
    /// Target gain per stem, as f32 bits.
    gains: [AtomicU32; 3],
}

pub struct Audio {
    shared: Arc<Shared>,
    stream: Option<cpal::Stream>,
}

impl Audio {
    pub fn silent() -> Self {
        Audio { shared: Default::default(), stream: None }
    }

    pub fn new(muted: bool, music: bool) -> Self {
        let shared: Arc<Shared> = Default::default();
        shared.muted.store(muted, Relaxed);
        shared.music.store(music, Relaxed);
        let stream = Self::open(shared.clone());
        if stream.is_some() {
            // The orchestra tunes up in the background; it comes in when it is ready.
            let s = shared.clone();
            std::thread::spawn(move || s.score.set(music::render()));
        }
        Audio { shared, stream }
    }

    /// Flips a switch and returns whether sound is now on.
    pub fn toggle_sound(&self) -> bool {
        self.shared.muted.fetch_xor(true, Relaxed)
    }

    pub fn toggle_music(&self) -> bool {
        !self.shared.music.fetch_xor(true, Relaxed)
    }

    /// Stem levels: strings and choir, ostinato, brass and drums.
    pub fn set_mix(&self, mix: [f32; 3]) {
        for (g, m) in self.shared.gains.iter().zip(mix) {
            g.store(m.to_bits(), Relaxed);
        }
    }

    fn open(shared: Arc<Shared>) -> Option<cpal::Stream> {
        let dev = cpal::default_host().default_output_device()?;
        let cfg = dev.default_output_config().ok()?;
        if cfg.sample_format() != cpal::SampleFormat::F32 {
            return None;
        }
        let (rate, ch) = (cfg.sample_rate().0 as f32, cfg.channels() as usize);
        let mut rng = 0x1234_5678u32;
        let mut pos = 0.0f64;
        let mut gain = [0.0f32; 3];
        let mut master = 0.0f32;
        let s = dev
            .build_output_stream(
                &cfg.into(),
                move |out: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    let mut vs = shared.voices.lock().unwrap();
                    let score = shared.score.get();
                    let on = !shared.muted.load(Relaxed);
                    let music_on = on && shared.music.load(Relaxed);
                    let goal = [0, 1, 2].map(|i| if music_on { f32::from_bits(shared.gains[i].load(Relaxed)) } else { 0.0 });
                    for frame in out.chunks_mut(ch) {
                        let mut mix = 0.0;
                        for v in vs.iter_mut() {
                            rng ^= rng << 13;
                            rng ^= rng >> 17;
                            rng ^= rng << 5;
                            mix += v.sample(1.0 / rate, rng as f32 / u32::MAX as f32 * 2.0 - 1.0);
                        }
                        master += (on as u8 as f32 - master) * 0.002;
                        let sfx = mix * 0.35 * master;
                        let mut lr = [sfx, sfx];
                        if let Some(stems) = score {
                            // Glide between intensities over about a second.
                            for (g, t) in gain.iter_mut().zip(goal) {
                                *g += (t - *g) / (0.6 * rate);
                            }
                            let n = stems[0].len() / 2;
                            let (i, f) = (pos as usize, pos.fract() as f32);
                            let j = (i + 1) % n;
                            for (s, g) in stems.iter().zip(gain) {
                                for (c, out) in lr.iter_mut().enumerate() {
                                    let (a, b) = (s[i * 2 + c] as f32, s[j * 2 + c] as f32);
                                    *out += (a + (b - a) * f) / 32768.0 * g * 0.75;
                                }
                            }
                            if gain.iter().any(|g| *g > 1e-4) {
                                pos = (pos + music::RATE as f64 / rate as f64) % n as f64;
                            }
                        }
                        for (c, out) in frame.iter_mut().enumerate() {
                            *out = if ch == 1 { (lr[0] + lr[1]) * 0.5 } else { *lr.get(c).unwrap_or(&0.0) }.tanh() * 0.7;
                        }
                    }
                    vs.retain(|v| v.t < 2.6);
                },
                |_| {},
                None,
            )
            .ok()?;
        s.play().ok()?;
        Some(s)
    }

    pub fn play(&self, kind: Sfx, pitch: f32) {
        if self.shared.muted.load(Relaxed) || self.stream.is_none() {
            return;
        }
        let mut v = self.shared.voices.lock().unwrap();
        if v.len() < 24 {
            v.push(Voice { kind, t: 0.0, pitch, phase: 0.0, low: 0.0 });
        }
    }
}

impl Voice {
    fn sample(&mut self, dt: f32, noise: f32) -> f32 {
        let t = self.t;
        self.t += dt;
        let mut osc = |f: f32| {
            self.phase = (self.phase + f * self.pitch * dt).fract();
            self.phase
        };
        match self.kind {
            Sfx::Thud => {
                let p = osc(55.0 + 130.0 * (-35.0 * t).exp());
                (p * TAU).sin() * (-20.0 * t).exp() * 0.8 + noise * (-160.0 * t).exp() * 0.25
            }
            Sfx::Boom => {
                let p = osc(38.0 + 60.0 * (-6.0 * t).exp());
                self.low += (noise - self.low) * (0.02 + 0.25 * (-5.0 * t).exp());
                ((p * TAU).sin() * 1.4 + self.low * 3.0) * (-2.2 * t).exp()
            }
            Sfx::Roar => {
                let env = (t * 14.0).min(1.0) * (1.0 - t / 1.1).max(0.0);
                let wob = 1.0 + 0.25 * (t * TAU * 27.0).sin();
                let p = osc((150.0 - 80.0 * t) * wob);
                self.low += ((p * 2.0 - 1.0) + noise * 0.8 - self.low) * 0.12;
                self.low * env * 1.8
            }
            Sfx::Suck => {
                let k = (t / 1.9).min(1.0);
                let p = osc(40.0 + 420.0 * k * k * k);
                self.low += (noise - self.low) * (0.01 + 0.2 * k);
                ((p * TAU).sin() * 0.4 + self.low) * k * if t < 1.9 { 1.0 } else { 0.0 }
            }
            Sfx::Trombone => {
                // Wah. Wah. Wah. Waaaah.
                let i = ((t / 0.32) as usize).min(3);
                let f = [233.1, 220.0, 207.7, 196.0][i];
                let lt = t - i as f32 * 0.32;
                let vib = if i == 3 { 1.0 + 0.03 * (t * TAU * 6.0).sin() } else { 1.0 };
                let p = osc(f * vib);
                let len = if i == 3 { 1.0 } else { 0.3 };
                self.low += ((p * 2.0 - 1.0) - self.low) * (0.05 + 0.12 * (lt * 9.0).min(1.0));
                self.low * (lt * 40.0).min(1.0) * (1.0 - lt / len).max(0.0) * 0.8
            }
            Sfx::Pop => {
                let p = osc(300.0 + 900.0 * t * 8.0);
                (p * TAU).sin() * (-45.0 * t).exp() * 0.4
            }
        }
    }
}
