//! Frames for terminals that speak the kitty graphics protocol, such as Ghostty and kitty itself.
//! https://sw.kovidgoyal.net/kitty/graphics-protocol/
//!
//! Where the terminal can read our shared memory, a frame is one copy and a short note saying where
//! to look. Elsewhere, such as over SSH, all of it goes through the tty as base64.
//! TRTX_KITTY_DIRECT=1 forces the second way, to compare them.

/// Pixels per piece. Three bytes each makes 4096 characters of base64, the most allowed in one go.
const PIECE: usize = 1024;

const PROBE_DIRECT: u32 = 31;
const PROBE_SHARED: u32 = 32;

pub fn base64(data: &[u8], out: &mut Vec<u8>) {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for c in data.chunks(3) {
        let n = (c[0] as usize) << 16 | (*c.get(1).unwrap_or(&0) as usize) << 8 | *c.get(2).unwrap_or(&0) as usize;
        let four = [18, 12, 6, 0].map(|s| ABC[n >> s & 63]);
        out.extend_from_slice(&four[..c.len() + 1]);
        out.extend(std::iter::repeat_n(b'=', 3 - c.len()));
    }
}

/// A named piece of memory. The terminal removes the name once it has read it, and we do too, in
/// case it never did.
struct Shared(String);

impl Shared {
    #[cfg(unix)]
    fn new(data: &[u8]) -> std::io::Result<Self> {
        use std::io::Write;
        use std::os::fd::FromRawFd;
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("/trtx-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::ffi::CString::new(name.as_str())?;
        let fd = unsafe { libc::shm_open(path.as_ptr(), libc::O_CREAT | libc::O_EXCL | libc::O_RDWR, 0o600 as libc::c_uint) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let it = Shared(name);
        // Written rather than mapped: running out of room is then an error, not a SIGBUS.
        unsafe { std::fs::File::from_raw_fd(fd) }.write_all(data)?;
        Ok(it)
    }

    #[cfg(not(unix))]
    fn new(_: &[u8]) -> std::io::Result<Self> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn name(&self) -> String {
        let mut b = vec![];
        base64(self.0.as_bytes(), &mut b);
        String::from_utf8(b).unwrap()
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Ok(path) = std::ffi::CString::new(self.0.as_str()) {
            unsafe { libc::shm_unlink(path.as_ptr()) };
        }
    }
}

/// Asks the terminal what it can do. Keep it until the answers are in.
pub struct Probe(Option<Shared>);

impl Probe {
    pub fn new() -> Self {
        let direct = std::env::var_os("TRTX_KITTY_DIRECT").is_some();
        Probe(if direct { None } else { Shared::new(&[0; 4]).ok() })
    }

    pub fn question(&self) -> String {
        let mut q = format!("\x1b_Gi={PROBE_DIRECT},s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\");
        if let Some(s) = &self.0 {
            q += &format!("\x1b_Gi={PROBE_SHARED},s=1,v=1,a=q,t=s,f=32;{}\x1b\\", s.name());
        }
        q
    }
}

/// What the terminal turned out to support.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Support {
    pub direct: bool,
    pub shared: bool,
}

impl Support {
    pub fn hear(&mut self, reply: &[u8]) {
        let ok = |id: u32| reply == format!("\x1b_Gi={id};OK\x1b\\").as_bytes();
        self.direct |= ok(PROBE_DIRECT);
        self.shared |= ok(PROBE_SHARED);
    }
}

/// Turns RGBA frames into pictures that replace each other.
pub struct Encoder {
    shared: bool,
    /// The image now showing, 1 or 2. 0 before the first.
    id: u32,
    last: Vec<u8>,
    /// The size of `last`, in pixels and characters.
    shape: [u32; 4],
    sent: Option<Shared>,
}

impl Encoder {
    pub fn new(support: Support) -> Self {
        Encoder { shared: support.shared, id: 0, last: vec![], shape: [0; 4], sent: None }
    }

    pub fn route(&self) -> &'static str {
        if self.shared { "KITTY SHARED" } else { "KITTY DIRECT" }
    }

    /// `shape` is the width and height in pixels, then in characters. Returns what to print, or
    /// None if the frame is the same as the last one.
    pub fn encode(&mut self, mut rgba: Vec<u8>, shape: [u32; 4]) -> Option<Vec<u8>> {
        // The terminal would blend with whatever is behind the picture.
        rgba.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        if self.shape == shape && self.last == rgba {
            return None;
        }
        (self.last, self.shape) = (rgba, shape);
        let [w, h, cols, rows] = shape;
        // The new picture goes up before the old one comes down, so there is never a gap.
        let (old, new) = (self.id, if self.id == 1 { 2 } else { 1 });
        self.id = new;
        // C=1: leave the cursor alone, or a full screen scrolls away. q=2: no need to reply.
        let keys = format!("a=T,i={new},p=1,s={w},v={h},c={cols},r={rows},C=1,q=2");
        if self.shared {
            match Shared::new(&self.last) {
                Ok(s) => self.sent = Some(s),
                // No room, most likely. The tty always has room, if not much speed.
                Err(_) => self.shared = false,
            }
        }
        let mut out = match &self.sent {
            Some(s) => format!("\x1b_G{keys},f=32,t=s;{}\x1b\\", s.name()).into_bytes(),
            None => direct(&self.last, &keys),
        };
        if old != 0 {
            out.extend_from_slice(format!("\x1b_Ga=d,d=I,i={old},q=2\x1b\\").as_bytes());
        }
        Some(out)
    }

    /// The terminal has dealt with the last frame, one way or the other.
    pub fn done(&mut self) {
        self.sent = None;
    }

    /// Take the pictures down.
    pub fn clear(&self) -> &'static [u8] {
        b"\x1b_Ga=d,d=I,i=1,q=2\x1b\\\x1b_Ga=d,d=I,i=2,q=2\x1b\\"
    }
}

/// The whole frame as base64, without the alpha channel.
fn direct(rgba: &[u8], keys: &str) -> Vec<u8> {
    let pieces = rgba.len().div_ceil(PIECE * 4);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let share = pieces.div_ceil(threads).max(1);
    let parts: Vec<Vec<u8>> = std::thread::scope(|s| {
        let jobs: Vec<_> = rgba
            .chunks(share * PIECE * 4)
            .enumerate()
            .map(|(t, part)| {
                s.spawn(move || {
                    let (mut out, mut rgb) = (Vec::with_capacity(part.len() + part.len() / 64 + 256), Vec::with_capacity(PIECE * 3));
                    for (i, piece) in part.chunks(PIECE * 4).enumerate() {
                        let at = t * share + i;
                        out.extend_from_slice(b"\x1b_G");
                        if at == 0 {
                            out.extend_from_slice(format!("{keys},f=24,t=d,").as_bytes());
                        }
                        out.extend_from_slice(if at + 1 < pieces { b"m=1;" } else { b"m=0;" });
                        rgb.clear();
                        piece.chunks_exact(4).for_each(|p| rgb.extend_from_slice(&p[..3]));
                        base64(&rgb, &mut out);
                        out.extend_from_slice(b"\x1b\\");
                    }
                    out
                })
            })
            .collect();
        jobs.into_iter().map(|j| j.join().unwrap()).collect()
    });
    parts.concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unbase64(s: &str) -> Vec<u8> {
        let bits = |c: u8| match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            _ => 63,
        } as u32;
        let four = |c: &[u8]| {
            let n = c.iter().fold(0, |n, c| n << 6 | bits(*c)) << (6 * (4 - c.len()));
            n.to_be_bytes()[1..c.len()].to_vec()
        };
        s.trim_end_matches('=').as_bytes().chunks(4).flat_map(four).collect()
    }

    /// The commands in some output, as (keys, payload).
    fn commands(out: &[u8]) -> Vec<(String, String)> {
        let text = std::str::from_utf8(out).unwrap();
        let one = |c: &str| {
            let c = c.strip_suffix("\x1b\\").unwrap();
            let (k, v) = c.split_once(';').unwrap_or((c, ""));
            (k.to_string(), v.to_string())
        };
        text.split("\x1b_G").skip(1).map(one).collect()
    }

    fn picture(w: u32, h: u32) -> Vec<u8> {
        (0..w * h).flat_map(|i| [i as u8, (i >> 8) as u8, 77, 3]).collect()
    }

    #[test]
    fn base64_is_the_usual_one() {
        for (plain, coded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            let mut out = vec![];
            base64(plain.as_bytes(), &mut out);
            assert_eq!(out, coded.as_bytes());
        }
    }

    #[test]
    fn frames_survive_the_tty() {
        // One piece, several, and a last one that is not full.
        for (w, h) in [(5, 3), (64, 16), (101, 97)] {
            let img = picture(w, h);
            let mut e = Encoder::new(Support { direct: true, shared: false });
            let cmds = commands(&e.encode(img.clone(), [w, h, 10, 5]).unwrap());
            assert!(cmds[0].0.starts_with(&format!("a=T,i=1,p=1,s={w},v={h},c=10,r=5,")), "{}", cmds[0].0);
            let (last, rest) = cmds.split_last().unwrap();
            assert!(last.0.ends_with("m=0") && rest.iter().all(|c| c.0.ends_with("m=1") && c.1.len() == 4096));
            let got: Vec<u8> = cmds.iter().flat_map(|c| unbase64(&c.1)).collect();
            let want: Vec<u8> = img.chunks(4).flat_map(|p| p[..3].to_vec()).collect();
            assert!(got == want, "{w}x{h}");
        }
    }

    #[test]
    fn pictures_take_turns() {
        let mut e = Encoder::new(Support::default());
        let shape = [4, 4, 2, 1];
        assert_eq!(commands(&e.encode(picture(4, 4), shape).unwrap()).len(), 1);
        assert!(e.encode(picture(4, 4), shape).is_none(), "an unchanged frame must cost nothing");
        for (new, old) in [(2, 1), (1, 2), (2, 1)] {
            let cmds = commands(&e.encode(vec![new; 64], shape).unwrap());
            assert!(cmds[0].0.starts_with(&format!("a=T,i={new},")));
            assert_eq!(cmds[1].0, format!("a=d,d=I,i={old},q=2"));
        }
        // The same pixels on a resized screen still have to be sent again.
        assert!(e.encode(vec![2; 64], [4, 4, 1, 1]).is_some());
    }

    #[test]
    fn answers_are_understood() {
        let mut s = Support::default();
        s.hear(b"\x1b_Gi=32;ENOTSUPPORTED:\x1b\\");
        s.hear(b"\x1b[?62;4c");
        assert_eq!(s, Support::default());
        s.hear(b"\x1b_Gi=31;OK\x1b\\");
        assert_eq!(s, Support { direct: true, shared: false });
        s.hear(b"\x1b_Gi=32;OK\x1b\\");
        assert!(s.shared);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn frames_survive_shared_memory() {
        let mut e = Encoder::new(Support { direct: true, shared: true });
        let cmds = commands(&e.encode(picture(30, 20), [30, 20, 3, 2]).unwrap());
        assert!(cmds[0].0.ends_with("f=32,t=s"), "{}", cmds[0].0);
        let file = format!("/dev/shm{}", String::from_utf8(unbase64(&cmds[0].1)).unwrap());
        let got = std::fs::read(&file).unwrap();
        assert!(got.chunks(4).zip(picture(30, 20).chunks(4)).all(|(a, b)| a[..3] == b[..3] && a[3] == 255));
        assert_eq!(got.len(), 30 * 20 * 4);
        e.done();
        assert!(!std::path::Path::new(&file).exists(), "nothing may be left behind");
    }
}
