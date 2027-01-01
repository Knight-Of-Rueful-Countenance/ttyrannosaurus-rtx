//! Every sound is synthesized live. No samples were harmed, or used.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::f32::consts::TAU;
use crate::music::{self, Stem};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sfx {
    Thud,
    Boom,
    Roar,
    Suck,
    Trombone,
    Pop,
    Kazoo,
    Blip,
    Clack,
    Stab,
    Braam,
    Crunch,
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
    /// Being recorded rather than played.
    taped: bool,
    /// Somebody else has the speakers and conducts the orchestra.
    guest: bool,
}

impl Audio {
    pub fn silent() -> Self {
        let shared: Arc<Shared> = Default::default();
        shared.music.store(true, Relaxed);
        Audio { shared, stream: None, taped: false, guest: false }
    }

    /// Send the sound effects, without the music, to a mixer instead of the speakers.
    pub fn tape(&mut self, rate: f32) -> Mixer {
        self.taped = true;
        Mixer::new(self.shared.clone(), rate, 2)
    }

    pub fn new(muted: bool, music: bool) -> Self {
        let shared: Arc<Shared> = Default::default();
        shared.muted.store(muted, Relaxed);
        shared.music.store(music, Relaxed);
        // Browsers want a click or a key before they allow any noise. See `wake`.
        #[cfg(target_arch = "wasm32")]
        let stream = None;
        #[cfg(not(target_arch = "wasm32"))]
        let stream = Self::open(shared.clone());
        #[cfg(not(target_arch = "wasm32"))]
        if stream.is_some() {
            // The orchestra tunes up in the background; it comes in when it is ready.
            let s = shared.clone();
            std::thread::spawn(move || s.score.set(music::render()));
        }
        Audio { shared, stream, taped: false, guest: false }
    }

    /// For somebody else, who makes noise through us.
    pub fn share(&self) -> Self {
        Audio { shared: self.shared.clone(), stream: None, taped: self.taped, guest: true }
    }

    /// Called on every click and key: the first one is allowed to make noise.
    #[cfg(target_arch = "wasm32")]
    pub fn wake(&mut self) {
        // Starting too early means silence for good. A finger only counts once it lets go.
        if self.stream.is_none() && crate::web::may_sing() {
            self.stream = Self::open(self.shared.clone());
        }
    }

    /// Flips a switch and returns whether sound is now on.
    pub fn toggle_sound(&self) -> bool {
        self.shared.muted.fetch_xor(true, Relaxed)
    }

    pub fn is_muted(&self) -> bool {
        self.shared.muted.load(Relaxed)
    }

    pub fn toggle_music(&self) -> bool {
        !self.shared.music.fetch_xor(true, Relaxed)
    }

    /// Stem levels: strings and choir, ostinato, brass and drums.
    pub fn set_mix(&self, mix: [f32; 3]) {
        if self.guest {
            return;
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(s) = crate::web::take_score() {
            let _ = self.shared.score.set(s);
        }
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
        let mut mixer = Mixer::new(shared, rate, ch);
        let s = dev.build_output_stream(&cfg.into(), move |out: &mut [f32], _: &cpal::OutputCallbackInfo| mixer.fill(out), |_| {}, None).ok()?;
        s.play().ok()?;
        Some(s)
    }

    /// Cut a sound short.
    pub fn stop(&self, kind: Sfx) {
        self.shared.voices.lock().unwrap().retain(|v| v.kind != kind);
    }

    pub fn play(&self, kind: Sfx, pitch: f32) {
        if self.shared.muted.load(Relaxed) || (self.stream.is_none() && !self.taped && !self.guest) {
            return;
        }
        let mut v = self.shared.voices.lock().unwrap();
        if v.len() < 24 {
            v.push(Voice { kind, t: 0.0, pitch, phase: 0.0, low: 0.0 });
        }
    }
}

/// Turns voices and stems into samples.
pub struct Mixer {
    shared: Arc<Shared>,
    rate: f32,
    ch: usize,
    rng: u32,
    pos: f64,
    gain: [f32; 3],
    master: f32,
}

impl Mixer {
    fn new(shared: Arc<Shared>, rate: f32, ch: usize) -> Self {
        Mixer { shared, rate, ch, rng: 0x1234_5678, pos: 0.0, gain: [0.0; 3], master: 0.0 }
    }

    pub fn fill(&mut self, out: &mut [f32]) {
        let Mixer { shared, rate, ch, rng, pos, gain, master } = self;
        let (rate, ch) = (*rate, *ch);
        let mut vs = shared.voices.lock().unwrap();
        let score = shared.score.get();
        let on = !shared.muted.load(Relaxed);
        let music_on = on && shared.music.load(Relaxed);
        let goal = [0, 1, 2].map(|i| if music_on { f32::from_bits(shared.gains[i].load(Relaxed)) } else { 0.0 });
        for frame in out.chunks_mut(ch) {
            let mut mix = 0.0;
            for v in vs.iter_mut() {
                *rng ^= *rng << 13;
                *rng ^= *rng >> 17;
                *rng ^= *rng << 5;
                mix += v.sample(1.0 / rate, *rng as f32 / u32::MAX as f32 * 2.0 - 1.0);
            }
            *master += (on as u8 as f32 - *master) * 0.002;
            let sfx = mix * 0.35 * *master;
            let mut lr = [sfx, sfx];
            if let Some(stems) = score {
                // Glide between intensities over about a second.
                for (g, t) in gain.iter_mut().zip(goal) {
                    *g += (t - *g) / (0.6 * rate);
                }
                let n = stems[0].len() / 2;
                let (i, f) = (*pos as usize, pos.fract() as f32);
                let j = (i + 1) % n;
                for (s, g) in stems.iter().zip(gain.iter()) {
                    for (c, out) in lr.iter_mut().enumerate() {
                        let (a, b) = (s[i * 2 + c] as f32, s[j * 2 + c] as f32);
                        *out += (a + (b - a) * f) / 32768.0 * g * 0.75;
                    }
                }
                if gain.iter().any(|g| *g > 1e-4) {
                    *pos = (*pos + music::RATE as f64 / rate as f64) % n as f64;
                }
            }
            for (c, out) in frame.iter_mut().enumerate() {
                *out = if ch == 1 { (lr[0] + lr[1]) * 0.5 } else { *lr.get(c).unwrap_or(&0.0) }.tanh() * 0.7;
            }
        }
        vs.retain(|v| v.t < 2.6);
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
        // Cheap chord: saws straight from the clock, no phase bookkeeping needed.
        let chord = |notes: &[f32]| notes.iter().map(|f| (t * f).fract() * 2.0 - 1.0).sum::<f32>() / notes.len() as f32;
        match self.kind {
            Sfx::Crunch => {
                self.low += (noise - self.low) * 0.3;
                let grit = if (t * 95.0 * self.pitch).fract() < 0.45 { 1.0 } else { 0.25 };
                self.low * grit * (-28.0 * t).exp() * 1.5
            }
            Sfx::Kazoo => {
                let p = osc(290.0 + 60.0 * (t * 9.0).min(1.0) + 9.0 * (t * TAU * 7.0).sin());
                self.low += ((if p < 0.3 { 1.0 } else { -0.45 }) + noise * 0.15 - self.low) * 0.35;
                self.low * (t * 60.0).min(1.0) * (1.0 - t / 0.22).max(0.0) * 0.5
            }
            Sfx::Blip => {
                let p = osc(if t < 0.04 { 660.0 } else { 990.0 });
                (if p < 0.5 { 0.4 } else { -0.4 }) * (1.0 - t / 0.11).max(0.0)
            }
            Sfx::Clack => {
                // Down, and back up.
                let hit = |at: f32, g: f32| if t > at { (-220.0 * (t - at)).exp() * g } else { 0.0 };
                self.low += (noise - self.low) * 0.5;
                let p = osc(1900.0);
                (self.low * 1.6 + (p * TAU).sin() * 0.3) * (hit(0.0, 1.0) + hit(0.07, 0.5))
            }
            Sfx::Stab => {
                self.low += (chord(&[73.4, 146.8, 220.0, 293.7, 349.2, 440.0, 587.3]) - self.low) * (0.08 + 0.5 * (-9.0 * t).exp());
                self.low * (-6.0 * t).exp() * 2.2
            }
            Sfx::Braam => {
                self.low += ((chord(&[36.7, 36.9, 73.4, 73.9, 110.0]) * 4.0).tanh() - self.low) * (0.02 + 0.25 * (-2.0 * t).exp());
                self.low * (t * 25.0).min(1.0) * (1.0 - t / 2.2).max(0.0) * 1.6
            }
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
