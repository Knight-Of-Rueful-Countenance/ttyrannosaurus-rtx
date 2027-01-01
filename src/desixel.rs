//! Reads sixel images, the pictures of 1983, for programs that print nothing newer. sixel.rs writes them.
//! https://vt100.net/docs/vt3xx-gp/chapter14.html

/// The colours a VT340 wakes up with, in percent.
const WAKE: [[u8; 3]; 16] = [
    [0, 0, 0], [20, 20, 80], [80, 13, 13], [20, 80, 20], [80, 20, 80], [20, 80, 80], [80, 80, 20], [53, 53, 53],
    [26, 26, 26], [33, 33, 60], [60, 26, 26], [33, 60, 33], [60, 33, 60], [33, 60, 60], [60, 60, 33], [80, 80, 80],
];
const REGISTERS: usize = 4096;

pub struct Sixels {
    pub w: u32,
    pub h: u32,
    /// Whatever was not painted is see-through.
    pub rgba: Vec<u8>,
    /// Unpainted pixels keep what was there before.
    pub over: bool,
}

/// Six rows of the same thing, `n` pixels wide.
struct Run {
    x: usize,
    y: usize,
    n: usize,
    bits: u8,
    rgb: [u8; 3],
}

fn percent(v: usize) -> u8 {
    (v.min(100) * 255 / 100) as u8
}

/// Hue, lightness and saturation. Blue is at 0 degrees, for reasons known to DEC.
fn hls(h: usize, l: usize, s: usize) -> [u8; 3] {
    let (h, l, s) = (((h + 240) % 360) as f32 / 30.0, l.min(100) as f32 / 100.0, s.min(100) as f32 / 100.0);
    let a = s * l.min(1.0 - l);
    [0.0, 8.0, 4.0].map(|n| {
        let k = (n + h) % 12.0;
        ((l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8
    })
}

/// Calls `paint` for everything there is to paint. Returns the numbers that the picture says about itself.
fn walk(s: &[u8], mut paint: impl FnMut(Run)) -> [usize; 4] {
    let mut colors = vec![[0; 3]; REGISTERS];
    for (c, w) in colors.iter_mut().zip(WAKE) {
        *c = w.map(|v| percent(v as usize));
    }
    let (mut rgb, mut x, mut y, mut n, mut i) = (colors[0], 0usize, 0usize, 1, 0);
    let mut about = [0; 4];
    while i < s.len() {
        let b = s[i];
        i += 1;
        let (mut args, mut count) = ([0usize; 5], 0);
        if matches!(b, b'"' | b'#' | b'!') {
            count = 1;
            while let Some(c) = s.get(i).filter(|c| c.is_ascii_digit() || **c == b';') {
                if *c == b';' {
                    count += 1;
                } else if let Some(a) = args.get_mut(count - 1) {
                    *a = a.saturating_mul(10).saturating_add((c - b'0') as usize).min(1 << 24);
                }
                i += 1;
            }
        }
        match b {
            b'"' => about = [args[0], args[1], args[2], args[3]],
            b'#' => {
                let c = &mut colors[args[0] % REGISTERS];
                match (count, args[1]) {
                    (5.., 1) => *c = hls(args[2], args[3], args[4]),
                    (5.., 2) => *c = [args[2], args[3], args[4]].map(percent),
                    _ => {}
                }
                rgb = *c;
            }
            b'!' => n = args[0].max(1),
            b'$' => x = 0,
            b'-' => (x, y) = (0, y + 6),
            b'?'..=b'~' => {
                if b > b'?' {
                    paint(Run { x, y, n, bits: b - b'?', rgb });
                }
                x = x.saturating_add(n);
                n = 1;
            }
            _ => {}
        }
    }
    about
}

/// Everything between ESC P and ESC \. None if it is empty, or needs more than `most` bytes.
pub fn decode(s: &[u8], most: usize) -> Option<Sixels> {
    let q = s.iter().position(|b| *b == b'q')?;
    let over = s[..q].split(|b| *b == b';').nth(1) == Some(b"1");
    let s = &s[q + 1..];
    let (mut w, mut h) = (0, 0);
    let [tall, wide, rw, rh] = walk(s, |r| {
        w = w.max(r.x.saturating_add(r.n));
        h = h.max(r.y + 8 - r.bits.leading_zeros() as usize);
    });
    // It may be bigger than it says, but not smaller.
    let (w, h) = (w.max(rw), h.max(rh));
    // Pixels used to be taller than wide, and some pictures still say so. Without a word about it, they are square,
    // which is not what DEC says but what everybody means.
    let times = if wide > 0 { ((tall as f32 / wide as f32).round() as usize).clamp(1, 10) } else { 1 };
    w.checked_mul(h)?.checked_mul(4 * times).filter(|n| (1..=most).contains(n))?;
    let mut rgba = vec![0; w * h * 4];
    walk(s, |r| {
        for k in (0..6).filter(|k| r.bits >> k & 1 == 1) {
            let at = ((r.y + k) * w + r.x) * 4;
            let [a, b, c] = r.rgb;
            rgba[at..at + r.n * 4].chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[a, b, c, 255]));
        }
    });
    if times > 1 {
        rgba = rgba.chunks_exact(w * 4).flat_map(|row| row.repeat(times)).collect();
    }
    Some(Sixels { w: w as u32, h: (h * times) as u32, rgba, over })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOST: usize = 1 << 20;

    /// One letter per pixel: the first of red, green, blue that is there, W for all of them, and a dot for none.
    fn look(s: &str) -> Vec<String> {
        let d = decode(s.as_bytes(), MOST).unwrap();
        let px: Vec<char> = d.rgba.chunks(4).map(|p| match p {
            [.., 0] => '.',
            [200..=255, 200..=255, 200..=255, _] => 'W',
            [200..=255, ..] => 'r',
            [_, 200..=255, ..] => 'g',
            [_, _, 200..=255, _] => 'b',
            _ => 'k',
        }).collect();
        px.chunks(d.w as usize).map(|r| r.iter().collect()).collect()
    }

    #[test]
    fn pictures_come_out_right() {
        // Two columns of red, blue in the gap, and a second band.
        assert_eq!(look("q#1;2;100;0;0#2;2;0;0;100#1B?B$#2?B-#1@"), ["rbr", "rbr", "...", "...", "...", "...", "r.."]);
        assert_eq!(look("0;1q\"1;1;4;2#1;2;100;100;100!3@"), ["WWW.", "...."], "as big as it says");
        assert_eq!(look("q\"1;1;1;1#1;2;0;100;0!2A"), ["..", "gg"], "or bigger");
        assert_eq!(look("q\"2;1;1;1#1;2;0;100;0@"), ["g", "g"], "tall pixels");
        assert_eq!(look("q#1;1;0;50;100@#1;1;120;50;100@#1;1;240;50;100@"), ["brg"], "starting at blue");
        assert_eq!(hls(77, 30, 0), [77; 3], "grey");
    }

    #[test]
    fn nonsense_is_survived() {
        for s in ["", "q", "0;1", "q#", "q\"", "q!", "q!5", "q$-$-", "q????", "q!99999999999999999999~", "q\"1;1;999999999;999999999", "q\"0;0;0;0"] {
            assert!(decode(s.as_bytes(), MOST).is_none(), "{s}");
        }
        assert_eq!(look("q#99999999999;2;1;2;3;4;5;6;7\n\x07@"), ["k"]);
        assert!(decode(b"0;1;0q@", MOST).unwrap().over && !decode(b"0;0q@", MOST).unwrap().over);
    }
}
