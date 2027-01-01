//! "Extinction Event in D minor", for strings, choir, brass, war drums and stdout.
//! Rendered from scratch at startup into three looping stems so the mix can swell with the action.
use std::f32::consts::TAU;

pub const RATE: usize = 32000;
const BAR: f32 = 2.4; // 100 BPM
const BEAT: f32 = BAR / 4.0;
const BARS: usize = 24;

/// Interleaved stereo.
pub type Stem = Vec<i16>;

// One chord per bar: bass note, then voicing (MIDI numbers).
const DM: [i32; 4] = [38, 62, 65, 69];
const BB: [i32; 4] = [34, 62, 65, 70];
const F: [i32; 4] = [41, 60, 65, 69];
const C: [i32; 4] = [36, 60, 64, 67];
const GM: [i32; 4] = [43, 62, 67, 70];
const A: [i32; 4] = [33, 61, 64, 69];
const CHORDS: [[i32; 4]; BARS] = [
    DM, BB, F, C, DM, BB, GM, A, // the threat
    DM, F, C, GM, BB, F, GM, A, // the journey
    BB, C, DM, F, GM, BB, A, A, // the asteroid
];
// (length in beats, note)
const TUNE: [&[(f32, i32)]; BARS] = [
    &[(3.0, 62), (1.0, 69)],
    &[(2.5, 70), (0.5, 69), (1.0, 65)],
    &[(3.0, 69), (0.5, 67), (0.5, 65)],
    &[(4.0, 67)],
    &[(2.0, 62), (1.0, 65), (1.0, 69)],
    &[(3.0, 74), (1.0, 72)],
    &[(2.0, 70), (1.0, 69), (1.0, 67)],
    &[(4.0, 69)],
    &[(3.0, 74), (0.5, 76), (0.5, 77)],
    &[(3.0, 72), (1.0, 69)],
    &[(2.0, 67), (1.0, 72), (1.0, 76)],
    &[(4.0, 74)],
    &[(3.0, 77), (0.5, 76), (0.5, 74)],
    &[(2.0, 72), (2.0, 69)],
    &[(1.5, 70), (0.5, 69), (1.0, 67), (1.0, 70)],
    &[(2.0, 69), (2.0, 73)],
    &[(2.0, 77), (1.0, 74), (1.0, 77)],
    &[(2.0, 76), (2.0, 79)],
    &[(3.0, 81), (0.5, 79), (0.5, 77)],
    &[(2.0, 77), (2.0, 72)],
    &[(1.0, 74), (1.0, 70), (1.0, 74), (1.0, 79)],
    &[(3.0, 77), (1.0, 74)],
    &[(2.0, 76), (2.0, 73)],
    &[(4.0, 69)],
];

fn hz(m: i32) -> f32 {
    440.0 * 2f32.powf((m - 69) as f32 / 12.0)
}

/// Band-limited sawtooth.
fn saw(p: f32, d: f32) -> f32 {
    let blep = if p < d {
        let t = p / d;
        t + t - t * t - 1.0
    } else if p > 1.0 - d {
        let t = (p - 1.0) / d;
        t * t + t + t + 1.0
    } else {
        0.0
    };
    2.0 * p - 1.0 - blep
}

#[derive(Clone, Copy, PartialEq)]
enum Inst {
    Strings,
    Spiccato,
    Brass,
    Choir,
    Braam,
}

struct Canvas {
    l: Vec<f32>,
    r: Vec<f32>,
    rng: u32,
}

impl Canvas {
    fn new() -> Self {
        let n = (BARS as f32 * BAR * RATE as f32) as usize;
        Canvas { l: vec![0.0; n], r: vec![0.0; n], rng: 0xBADC0DE }
    }

    fn noise(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// Everything wraps around the end, so tails ring over the loop point.
    fn add(&mut self, i: usize, l: f32, r: f32) {
        let n = self.l.len();
        self.l[i % n] += l;
        self.r[i % n] += r;
    }

    fn play(&mut self, inst: Inst, at: f32, len: f32, note: i32, gain: f32, pan: f32) {
        let (players, detune, attack, release) = match inst {
            Inst::Strings => (6, 0.006, 0.22, 0.55),
            Inst::Spiccato => (3, 0.004, 0.006, 0.08),
            Inst::Brass => (4, 0.003, 0.055, 0.22),
            Inst::Choir => (5, 0.007, 0.4, 0.7),
            Inst::Braam => (6, 0.009, 0.05, 1.2),
        };
        let sr = RATE as f32;
        let f0 = hz(note);
        let start = (at * sr) as usize;
        let total = ((len + release) * sr) as usize;
        for k in 0..players {
            let spread = if players > 1 { k as f32 / (players - 1) as f32 * 2.0 - 1.0 } else { 0.0 };
            let f = f0 * (1.0 + detune * spread);
            let mut p = self.noise().abs();
            let vib_ph = self.noise();
            let (mut a, mut b) = (0.0f32, 0.0f32);
            let mut formant = [(0.0f32, 0.0f32); 3];
            let place = (pan + spread * 0.45).clamp(-1.0, 1.0);
            let (gl, gr) = (((1.0 - place) * 0.5).sqrt(), ((1.0 + place) * 0.5).sqrt());
            let g = gain / players as f32;
            for i in 0..total {
                let t = i as f32 / sr;
                let env = (t / attack).min(1.0) * if t > len { 1.0 - (t - len) / release } else { 1.0 };
                let depth = if inst == Inst::Choir { 0.007 } else { 0.004 } * ((t - 0.25) * 2.5).clamp(0.0, 1.0);
                let ff = f * (1.0 + depth * (TAU * (5.3 * t + vib_ph)).sin());
                p = (p + ff / sr).fract();
                let mut s = saw(p, ff / sr);
                let cut = match inst {
                    Inst::Strings => 2100.0,
                    Inst::Spiccato => 700.0 + 4200.0 * (-14.0 * t).exp(),
                    // Brass gets brighter as it gets louder; that is most of what makes it brass.
                    Inst::Brass => 500.0 + 3000.0 * env * (0.65 + 0.35 * (-3.0 * t).exp()),
                    Inst::Choir => 5000.0,
                    Inst::Braam => 160.0 + 2400.0 * env * (-1.1 * t).exp(),
                };
                let c = 1.0 - (-TAU * cut / sr).exp();
                a += (s - a) * c;
                b += (a - b) * c;
                s = b;
                if inst == Inst::Choir {
                    // "Aaaah"
                    let mut out = 0.0;
                    for (j, (fc, amp)) in [(730.0, 1.0), (1150.0, 0.6), (2800.0, 0.22)].into_iter().enumerate() {
                        let w = 2.0 * (std::f32::consts::PI * fc / sr).sin();
                        let (lo, bp) = &mut formant[j];
                        *lo += w * *bp;
                        let hi = s - *lo - 0.16 * *bp;
                        *bp += w * hi;
                        out += *bp * amp * 0.4;
                    }
                    s = out;
                }
                let mut e = env * g;
                if inst == Inst::Spiccato {
                    e *= (-7.0 * t).exp();
                }
                if inst == Inst::Braam {
                    s = (s * 3.5).tanh();
                }
                self.add(start + i, s * e * gl, s * e * gr);
            }
        }
    }

    fn drum(&mut self, at: f32, pitch: f32, decay: f32, gain: f32, pan: f32) {
        let sr = RATE as f32;
        let mut p = 0.0f32;
        let mut low = 0.0;
        for i in 0..(sr * 5.0 / decay) as usize {
            let t = i as f32 / sr;
            p = (p + pitch * (1.0 + 1.1 * (-28.0 * t).exp()) / sr).fract();
            low += (self.noise() - low) * 0.18;
            let s = ((p * TAU).sin() * 1.3).tanh() * (-decay * t).exp() + low * (-45.0 * t).exp() * 0.9;
            self.add((at * sr) as usize + i, s * gain * (1.0 - pan * 0.5), s * gain * (1.0 + pan * 0.5));
        }
    }

    fn cymbal(&mut self, at: f32, swell: f32, gain: f32) {
        let sr = RATE as f32;
        let (mut hl, mut hr) = (0.0, 0.0);
        for i in 0..((swell + 2.5) * sr) as usize {
            let t = i as f32 / sr;
            let e = if t < swell { (t / swell).powi(3) } else { (-1.9 * (t - swell)).exp() };
            let (a, b) = (self.noise(), self.noise());
            hl += (a - hl) * 0.55;
            hr += (b - hr) * 0.55;
            self.add((at * sr) as usize + i, (a - hl) * e * gain, (b - hr) * e * gain);
        }
    }

    /// A Freeverb-shaped concert hall. Two laps, so the tail of the loop is in its beginning.
    fn hall(&mut self, wet: f32) {
        let scale = RATE as f32 / 44100.0;
        for (ch, off) in [(&mut self.l, 0), (&mut self.r, 23)] {
            let size = |n: usize| ((n + off) as f32 * scale) as usize;
            let mut combs: Vec<(Vec<f32>, usize, f32)> =
                [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617].map(|n| (vec![0.0; size(n)], 0, 0.0)).into();
            let mut alls: Vec<(Vec<f32>, usize)> = [556, 441, 341, 225].map(|n| (vec![0.0; size(n)], 0)).into();
            let n = ch.len();
            let mut out = vec![0.0; n];
            for i in 0..n * 2 {
                let x = ch[i % n] * 0.03;
                let mut y = 0.0;
                for (buf, pos, lp) in &mut combs {
                    let v = buf[*pos];
                    *lp += (v - *lp) * 0.7;
                    buf[*pos] = x + *lp * 0.88;
                    *pos = (*pos + 1) % buf.len();
                    y += v;
                }
                for (buf, pos) in &mut alls {
                    let v = buf[*pos];
                    buf[*pos] = y + v * 0.5;
                    *pos = (*pos + 1) % buf.len();
                    y = v - y;
                }
                if i >= n {
                    out[i - n] = y;
                }
            }
            for (d, w) in ch.iter_mut().zip(out) {
                *d += w * wet * 5.0;
            }
        }
    }
}

/// Strings and choir. Always playing.
fn bed() -> Canvas {
    let mut c = Canvas::new();
    for (i, ch) in CHORDS.iter().enumerate() {
        let t = i as f32 * BAR;
        c.play(Inst::Strings, t, BAR, ch[0], 0.55, 0.35);
        c.play(Inst::Strings, t, BAR, ch[0] + 12, 0.4, 0.2);
        for (k, n) in ch[1..].iter().enumerate() {
            c.play(Inst::Strings, t, BAR, *n, 0.26, k as f32 * 0.4 - 0.5);
            if i >= 8 {
                c.play(Inst::Choir, t, BAR, *n, 0.5, 0.4 - k as f32 * 0.4);
            }
        }
        if i >= 16 {
            c.play(Inst::Choir, t, BAR, ch[3] + 12, 0.4, 0.0);
        }
    }
    c.hall(0.55);
    c
}

/// Urgent little strings and timpani: the sound of a progress bar that matters.
fn drive() -> Canvas {
    let mut c = Canvas::new();
    for (i, ch) in CHORDS.iter().enumerate() {
        let t = i as f32 * BAR;
        let pat = [0, 0, 12, 0, 7, 0, 12, 7, 0, 0, 12, 0, 15, 12, 7, 12];
        for (s, p) in pat.iter().enumerate() {
            let minor = [38, 43].contains(&ch[0]);
            let iv = if *p == 15 && !minor { 16 } else { *p };
            let acc = if s % 4 == 0 { 0.85 } else { 0.5 };
            c.play(Inst::Spiccato, t + s as f32 * BEAT / 4.0, 0.16, ch[0] + 12 + iv, acc, -0.4);
            if i >= 8 && s % 2 == 0 {
                c.play(Inst::Spiccato, t + s as f32 * BEAT / 4.0, 0.14, ch[1 + (s / 2) % 3] + 12, 0.38, 0.5);
            }
        }
        for (b, g) in [(0.0, 0.5), (2.5, 0.28), (3.0, 0.4)] {
            c.drum(t + b * BEAT, hz(ch[0] + if ch[0] < 36 { 12 } else { 0 }), 3.5, g, 0.3);
        }
    }
    c.hall(0.35);
    c
}

/// Brass, taiko, cymbals, and one (1) legally distinct BRAAAM per section.
fn epic() -> Canvas {
    let mut c = Canvas::new();
    for (i, notes) in TUNE.iter().enumerate() {
        let mut t = i as f32 * BAR;
        for (len, n) in notes.iter() {
            let d = len * BEAT * 0.94;
            c.play(Inst::Brass, t, d, *n, 0.62, 0.15);
            c.play(Inst::Brass, t, d, *n - 12, 0.5, -0.2);
            if i >= 16 {
                c.play(Inst::Brass, t, d, CHORDS[i][2], 0.3, 0.5);
            }
            t += len * BEAT;
        }
        let t = i as f32 * BAR;
        c.play(Inst::Brass, t, BAR * 0.95, CHORDS[i][0] + 12, 0.4, -0.5);
        let hits: &[(f32, f32)] = if i % 8 == 7 {
            &[(0.0, 1.0), (1.0, 0.6), (2.0, 0.7), (2.5, 0.7), (3.0, 0.8), (3.25, 0.8), (3.5, 0.9), (3.75, 1.0)]
        } else if i >= 8 {
            &[(0.0, 1.0), (0.75, 0.5), (1.5, 0.7), (2.0, 0.85), (3.0, 0.6), (3.5, 0.7)]
        } else {
            &[(0.0, 1.0), (1.5, 0.55), (2.0, 0.7), (3.5, 0.5)]
        };
        for (k, (b, g)) in hits.iter().enumerate() {
            c.drum(t + b * BEAT, 56.0, 5.0, g * 0.62, if k % 2 == 0 { -0.4 } else { 0.4 });
        }
        if i % 8 == 0 {
            for n in [26, 38, 45] {
                c.play(Inst::Braam, t, BAR * 1.2, n, 0.42, 0.0);
            }
        }
        if i % 8 == 7 {
            c.cymbal(t, BAR, 0.2);
        }
    }
    c.hall(0.45);
    c
}

/// One of the three stems, in interleaved stereo, as loud as it comes.
pub fn compose(part: usize) -> Vec<f32> {
    let c = [bed, drive, epic][part]();
    c.l.iter().zip(&c.r).flat_map(|(l, r)| [*l, *r]).collect()
}

/// Normalises the stems together so the full mix peaks just below full scale.
pub fn level(stems: [&[f32]; 3]) -> [Stem; 3] {
    let peak = (0..stems[0].len()).fold(0.01f32, |p, i| p.max(stems.iter().fold(0.0, |a, s| a + s[i]).abs()));
    let k = 0.92 * 32767.0 / peak;
    stems.map(|s| s.iter().map(|v| (v * k) as i16).collect())
}

/// All three stems. Browsers do this in web/music-worker.js instead, which has other ways to hire musicians.
#[cfg(not(target_arch = "wasm32"))]
pub fn render() -> [Stem; 3] {
    let stems = [0, 1, 2].map(|i| std::thread::spawn(move || compose(i))).map(|j| j.join().expect("the orchestra walked out"));
    level([&stems[0], &stems[1], &stems[2]])
}

#[cfg(not(target_arch = "wasm32"))]
pub fn export(path: &str) -> Result<(), String> {
    let [a, b, c] = render();
    let data: Vec<u8> = (0..a.len()).flat_map(|i| a[i].saturating_add(b[i]).saturating_add(c[i]).to_le_bytes()).collect();
    wav(path, RATE as u32, &data)
}

/// 16 bit stereo.
pub fn wav(path: &str, rate: u32, data: &[u8]) -> Result<(), String> {
    let mut w: Vec<u8> = b"RIFF".to_vec();
    w.extend((36 + data.len() as u32).to_le_bytes());
    w.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    w.extend(rate.to_le_bytes());
    w.extend((rate * 4).to_le_bytes());
    w.extend(b"\x04\0\x10\0data");
    w.extend((data.len() as u32).to_le_bytes());
    w.extend_from_slice(data);
    std::fs::write(path, w).map_err(|e| format!("{path}: {e}"))
}
