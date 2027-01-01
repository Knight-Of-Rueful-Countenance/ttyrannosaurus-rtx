//! Pictures in the terminal, by the kitty graphics protocol, so that `kitten icat` and friends work.
//! https://sw.kovidgoyal.net/kitty/graphics-protocol/
//! And by sixel, for those that are set in their ways.
//!
//! The cells under a picture are filled with marks: letters nobody uses, which say what part of which
//! picture belongs there. So scrolling, clearing and writing over a picture need no code at all.
//! Not done: animation, placeholders and relative placement.
use crate::desixel::{self, Sixels};
use crate::nest;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use vt100::{Color, Screen};

/// The column within the picture is added to this. The row and the placement are in the colour.
const MARK: u32 = 0x10_0000;
const ROWS: u32 = 1 << 10;
const SLOTS: u32 = 1 << 14;
/// The longest command, and the biggest picture in bytes.
const MAX: usize = 128 << 20;
/// All pictures together. The oldest go first.
const BUDGET: usize = 320 << 20;
/// More pixels than this in any direction are wasted on a terminal.
const SIDE: u32 = 4096;
/// Given to pictures that came without a number.
const OURS: u32 = 0x8000_0000;

pub fn is_mark(c: char) -> bool {
    c as u32 >= MARK
}

/// Text without the marks.
pub fn plain(s: &str) -> String {
    s.replace(is_mark, " ")
}

pub struct Picture {
    /// Never used twice, unlike the numbers programs give them.
    pub uid: u64,
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

struct Stored {
    id: u32,
    number: u32,
    picture: Arc<Picture>,
}

struct Placement {
    picture: Arc<Picture>,
    id: u32,
    p: u32,
    z: i32,
    /// Left, top, right and bottom, as fractions of the picture.
    part: [f32; 4],
    /// In cells: how far it is from the corner of the first one, and how big.
    off: [f32; 2],
    size: [f32; 2],
    shrunk: bool,
}

/// A picture, or what is left of it, on the screen.
#[derive(Clone)]
pub struct Shown {
    pub picture: Arc<Picture>,
    /// Left, top, right and bottom, in cells from the top left of the screen.
    pub at: [f32; 4],
    /// The same edges, as fractions of the picture.
    pub part: [f32; 4],
    pub z: i32,
    /// Noticeably smaller than it really is, which takes some care to draw.
    pub shrunk: bool,
    /// Which placement this is, and the row its top belongs on, which can be above the screen.
    slot: u32,
    top: i32,
    /// How far it still has to glide to get there, in rows, and how fast it is going.
    pub off: f32,
    pub vel: f32,
}

impl Shown {
    /// The uid of the picture that the GPU has of a smaller one of us. Real ones start at 1.
    pub const INNER: u64 = 0;

    /// One of us, over the whole screen.
    pub fn inner(rows: u16, cols: u16) -> Shown {
        let picture = Arc::new(Picture { uid: Self::INNER, w: 1, h: 1, rgba: vec![] });
        Shown { picture, at: [0.0, 0.0, cols as f32, rows as f32], part: [0.0, 0.0, 1.0, 1.0], z: 0, shrunk: false, slot: u32::MAX, top: 0, off: 0.0, vel: 0.0 }
    }
}

/// How many rows the pictures have moved up since `old`, if there are any to tell by.
pub fn climbed(old: &[Shown], new: &[Shown]) -> Option<i32> {
    new.iter().find_map(|n| old.iter().find(|o| o.slot == n.slot).map(|o| o.top - n.top))
}

/// Let pictures carry on from where they were seen last. New ones come along with the text, which
/// went up by `k`.
pub fn glide(old: &[Shown], new: &mut [Shown], k: i32) {
    for n in new {
        let was = old.iter().find(|o| o.slot == n.slot);
        let k = was.map_or(k, |o| o.top - n.top);
        (n.off, n.vel) = was.map_or((0.0, 0.0), |o| (o.off, o.vel));
        n.off -= k.clamp(-4, 4) as f32;
    }
}

/// Output, with the graphics commands taken out.
#[derive(Debug, PartialEq)]
pub enum Piece {
    Text(Vec<u8>),
    Command(Vec<u8>),
    /// Everything between ESC P and ESC \\.
    Sixel(Vec<u8>),
    /// From here on, it is for a smaller one of us. See nest.rs.
    Open,
    Close,
    Home,
}

/// Finds graphics commands in the output: ESC _ G, then anything up to ESC \. And our own, with a t.
/// And sixels: ESC P, numbers, and a q.
#[derive(Default)]
pub struct Splitter {
    state: State,
    command: Vec<u8>,
    kind: u8,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum State {
    #[default]
    Text,
    Escape,
    Apc,
    Dcs,
    Command,
    CommandEscape,
}

impl Splitter {
    pub fn split(&mut self, bytes: &[u8]) -> Vec<Piece> {
        let (mut out, mut text) = (vec![], Vec::with_capacity(bytes.len()));
        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i];
            match self.state {
                State::Text | State::Command => {
                    let n = bytes[i..].iter().position(|b| *b == 0x1b).unwrap_or(bytes.len() - i);
                    let into = if self.state == State::Text { &mut text } else { &mut self.command };
                    // Too long to be true. Swallow the rest, as it is certainly not text.
                    if into.len() + n <= MAX {
                        into.extend_from_slice(&bytes[i..i + n]);
                    }
                    i += n;
                    if i == bytes.len() {
                        break;
                    }
                    self.state = if self.state == State::Text { State::Escape } else { State::CommandEscape };
                }
                State::Escape if b == b'_' => self.state = State::Apc,
                State::Apc if b == b'G' || b == b't' => (self.state, self.kind) = (State::Command, b),
                State::Escape if b == b'P' => self.state = State::Dcs,
                State::Dcs if (b.is_ascii_digit() || b == b';') && self.command.len() < 32 => self.command.push(b),
                State::Dcs if b == b'q' => {
                    self.command.push(b);
                    (self.state, self.kind) = (State::Command, b);
                }
                State::CommandEscape if b == b'\\' => {
                    if !text.is_empty() {
                        out.push(Piece::Text(std::mem::take(&mut text)));
                    }
                    let c = std::mem::take(&mut self.command);
                    match &c[..] {
                        _ if self.kind == b'q' => out.push(Piece::Sixel(c)),
                        _ if self.kind == b'G' => out.push(Piece::Command(c)),
                        nest::OPEN => out.push(Piece::Open),
                        nest::CLOSE => out.push(Piece::Close),
                        nest::HOME => out.push(Piece::Home),
                        // Somebody else's. Terminals ignore those.
                        _ => {}
                    }
                    self.state = State::Text;
                }
                // Not for us after all. Look at this byte again, as it may start something new.
                s => {
                    text.extend_from_slice(match s {
                        State::Apc => b"\x1b_",
                        State::Dcs => b"\x1bP",
                        _ => b"\x1b",
                    });
                    if s == State::Dcs {
                        text.append(&mut self.command);
                    }
                    self.command.clear();
                    self.state = State::Text;
                    if b == 0x1b {
                        continue;
                    }
                    text.push(b);
                }
            }
            i += 1;
        }
        if !text.is_empty() {
            out.push(Piece::Text(text));
        }
        out
    }
}

/// The part of a command before the semicolon.
#[derive(Clone, Default)]
struct Keys(BTreeMap<u8, String>);

impl Keys {
    fn new(s: &[u8]) -> Self {
        let s = String::from_utf8_lossy(s);
        Keys(s.split(',').filter_map(|p| p.split_once('=')).filter(|(k, _)| k.len() == 1).map(|(k, v)| (k.as_bytes()[0], v.into())).collect())
    }
    fn num(&self, k: u8) -> u32 {
        self.0.get(&k).and_then(|v| v.parse().ok()).unwrap_or(0)
    }
    fn letter(&self, k: u8, default: u8) -> u8 {
        self.0.get(&k).and_then(|v| v.bytes().next()).unwrap_or(default)
    }
}

#[derive(Default)]
pub struct Pictures {
    stored: Vec<Stored>,
    placed: BTreeMap<u32, Placement>,
    next_slot: u32,
    next_id: u32,
    /// A picture still arriving in pieces.
    loading: Option<(Keys, Vec<u8>)>,
}

type Failure = &'static str;

fn unbase64(s: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3 + 3);
    let (mut bits, mut n) = (0u32, 0);
    for b in s {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\n' | b'\r' => continue,
            _ => return None,
        };
        bits = bits << 6 | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
        }
    }
    Some(out)
}

/// Reads from `skip`, and `size` bytes or as far as it goes. None if that is too much.
fn read(mut f: std::fs::File, skip: u32, size: u32) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    f.seek(SeekFrom::Start(skip as u64)).ok()?;
    let most = if size > 0 { size as u64 } else { MAX as u64 + 1 };
    let mut out = vec![];
    f.take(most.min(MAX as u64 + 1)).read_to_end(&mut out).ok()?;
    (out.len() <= MAX).then_some(out)
}

fn from_file(name: &str, k: &Keys, temporary: bool) -> Option<Vec<u8>> {
    // Follow links before judging where it leads. Opening a pipe would wait forever.
    let path = std::fs::canonicalize(name).ok()?;
    let inside = |d: &str| path.starts_with(d);
    if inside("/proc") || inside("/sys") || (inside("/dev") && !inside("/dev/shm")) || !path.metadata().ok()?.is_file() {
        return None;
    }
    let data = read(std::fs::File::open(&path).ok()?, k.num(b'O'), k.num(b'S'));
    // Only delete what was clearly meant for us.
    let temp = std::fs::canonicalize(std::env::temp_dir()).is_ok_and(|t| path.starts_with(t));
    if temporary && (temp || inside("/tmp") || inside("/dev/shm")) && path.to_string_lossy().contains("tty-graphics-protocol") {
        let _ = std::fs::remove_file(&path);
    }
    data
}

#[cfg(unix)]
fn from_shared(name: &str, k: &Keys) -> Option<Vec<u8>> {
    use std::os::fd::FromRawFd;
    let c = std::ffi::CString::new(name).ok()?;
    let f = unsafe {
        let fd = libc::shm_open(c.as_ptr(), libc::O_RDONLY, 0);
        if fd < 0 {
            return None;
        }
        libc::shm_unlink(c.as_ptr());
        std::fs::File::from_raw_fd(fd)
    };
    read(f, k.num(b'O'), k.num(b'S'))
}

#[cfg(not(unix))]
fn from_shared(_: &str, _: &Keys) -> Option<Vec<u8>> {
    None
}

fn decode(k: &Keys, payload: Vec<u8>) -> Result<Picture, Failure> {
    let bad = "EBADF:Failed to read image file";
    let name = || std::str::from_utf8(&payload).map_err(|_| bad);
    let mut data = match k.letter(b't', b'd') {
        b'd' => payload,
        b'f' => from_file(name()?, k, false).ok_or(bad)?,
        b't' => from_file(name()?, k, true).ok_or(bad)?,
        b's' => from_shared(name()?, k).ok_or(bad)?,
        _ => return Err("EINVAL:Unknown transmission medium"),
    };
    if k.letter(b'o', 0) == b'z' {
        use std::io::Read;
        let mut out = vec![];
        let done = flate2::read::ZlibDecoder::new(&data[..]).take(MAX as u64 + 1).read_to_end(&mut out);
        if done.is_err() || out.len() > MAX {
            return Err("EINVAL:Failed to inflate the image");
        }
        data = out;
    }
    let (w, h, rgba) = match (k.0.get(&b'f').map_or(32, |_| k.num(b'f')), k.num(b's'), k.num(b'v')) {
        (100, ..) => {
            let mut r = image::ImageReader::with_format(std::io::Cursor::new(data), image::ImageFormat::Png);
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(MAX as u64);
            r.limits(limits);
            let img = r.decode().map_err(|_| "EINVAL:Not a PNG, or too big")?.into_rgba8();
            (img.width(), img.height(), img.into_raw())
        }
        (f @ (24 | 32), w, h) => {
            let each = f as usize / 8;
            let size = (w as usize).checked_mul(h as usize).and_then(|n| n.checked_mul(4)).filter(|n| (1..=MAX).contains(n));
            let size = size.ok_or("EINVAL:Bad image size")? / 4 * each;
            // Shared memory comes in whole pages, so there may be more than we need.
            if data.len() < size {
                return Err("ENODATA:Not enough image data");
            }
            data.truncate(size);
            let rgba = if f == 32 { data } else { data.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect() };
            (w, h, rgba)
        }
        _ => return Err("EINVAL:Unknown image format"),
    };
    fit(w, h, rgba)
}

fn fit(w: u32, h: u32, rgba: Vec<u8>) -> Result<Picture, Failure> {
    let (w, h, rgba) = if w.max(h) > SIDE {
        let img = image::RgbaImage::from_raw(w, h, rgba).ok_or("EINVAL:Bad image size")?;
        let to = |n: u32| (n as u64 * SIDE as u64 / w.max(h) as u64).max(1) as u32;
        (to(w), to(h), image::imageops::thumbnail(&img, to(w), to(h)).into_raw())
    } else {
        (w, h, rgba)
    };
    static NEXT: AtomicU64 = AtomicU64::new(1);
    Ok(Picture { uid: NEXT.fetch_add(1, Ordering::Relaxed), w, h, rgba })
}

/// The mark in a cell: placement, row and column.
fn mark(s: &Screen, row: u16, col: u16) -> Option<(u32, u32, u32)> {
    let cell = s.cell(row, col)?;
    let c = cell.contents().chars().next().filter(|c| is_mark(*c))?;
    let Color::Rgb(r, g, b) = cell.fgcolor() else { return None };
    let n = u32::from_be_bytes([0, r, g, b]);
    Some((n / ROWS, n % ROWS, c as u32 - MARK))
}

/// The text and the pictures on a screen: for each, the row and column of its corner, and which of its rows are there.
pub struct Hung {
    text: Vec<String>,
    slots: BTreeMap<u32, (i32, i32, u32, u32)>,
}

fn lines(s: &Screen) -> Vec<String> {
    s.rows(0, s.size().1).map(|r| plain(&r).trim_end().to_string()).collect()
}

impl Pictures {
    /// Carry out a command. `cell` is the size of one in pixels. Returns what to tell the program.
    pub fn command<C: vt100::Callbacks>(&mut self, c: &[u8], term: &mut vt100::Parser<C>, cell: (u32, u32)) -> Option<Vec<u8>> {
        let (head, body) = c.split_at(c.iter().position(|b| *b == b';').unwrap_or(c.len()));
        let keys = Keys::new(head);
        let body = unbase64(body.get(1..).unwrap_or(&[]));
        let (mut k, mut data) = match self.loading.take() {
            // The rest of a picture says little more than whether there is more. Some programs repeat the
            // action, so anything that does not describe a new picture belongs to the old one.
            Some(before) if keys.0.keys().all(|k| b"mqiI".contains(k) || *k == b'a' && b"tTq".contains(&keys.letter(b'a', 0))) => before,
            _ => (keys.clone(), vec![]),
        };
        let valid = body.is_some();
        data.extend(body.unwrap_or_default());
        let action = k.letter(b'a', b't');
        if matches!(action, b't' | b'T' | b'q') && keys.num(b'm') == 1 && data.len() <= MAX {
            self.loading = Some((k, data));
            return None;
        }
        let result = match action {
            _ if !valid => Err("EINVAL:Bad base64"),
            b'q' => decode(&k, data).map(|_| ()),
            b't' | b'T' => decode(&k, data).and_then(|picture| {
                let id = self.store(&k, picture);
                if k.num(b'I') > 0 {
                    k.0.insert(b'i', id.to_string());
                }
                if action == b'T' { self.place(id, &k, term, cell) } else { Ok(()) }
            }),
            b'p' => match self.find(&k) {
                Some(id) => self.place(id, &k, term, cell),
                None => Err("ENOENT:No such image"),
            },
            b'd' => {
                self.delete(&k, term.screen());
                return None;
            }
            _ => Err("EINVAL:Unsupported action"),
        };
        // Only programs that gave it a number want to hear about it.
        let quiet = k.num(b'q').max(keys.num(b'q'));
        if k.num(b'i') == 0 && k.num(b'I') == 0 || quiet > 1 || quiet == 1 && result.is_ok() {
            return None;
        }
        let about: Vec<String> = [b'i', b'I', b'p'].iter().filter(|n| k.num(**n) > 0).map(|n| format!("{}={}", *n as char, k.num(*n))).collect();
        Some(format!("\x1b_G{};{}\x1b\\", about.join(","), result.err().unwrap_or("OK")).into_bytes())
    }

    /// Show a sixel image. `fixed` means in the corner, rather than where the cursor is.
    pub fn sixel<C: vt100::Callbacks>(&mut self, s: &[u8], term: &mut vt100::Parser<C>, cell: (u32, u32), fixed: bool) {
        let Some(Sixels { w, h, rgba, over }) = desixel::decode(s, MAX) else { return };
        let Ok(mut picture) = fit(w, h, rgba) else { return };
        let (row, col) = term.screen().cursor_position();
        let to = if fixed { (0, 0) } else { (row, col) };
        if fixed {
            term.process(b"\x1b[H");
        }
        // Exactly on top of another one: the next frame of something that moves.
        let down = term.screen().scrollback();
        term.screen_mut().set_scrollback(0);
        let under = mark(term.screen(), to.0, to.1).filter(|m| (m.1, m.2) == (0, 0)).and_then(|m| self.placed.get(&m.0));
        term.screen_mut().set_scrollback(down);
        if let Some(old) = under.filter(|p| p.id >= OURS && (p.picture.w, p.picture.h) == (picture.w, picture.h)) {
            if over {
                let was = old.picture.rgba.chunks_exact(4);
                picture.rgba.chunks_exact_mut(4).zip(was).filter(|(p, _)| p[3] == 0).for_each(|(p, o)| p.copy_from_slice(o));
            }
            let id = old.id;
            self.forget(id);
        }
        let mut k = Keys::default();
        if fixed {
            k.0.insert(b'C', "1".into());
        }
        let id = self.store(&k, picture);
        let _ = self.place(id, &k, term, cell);
        // Below where it started, on its last row. Programs print a new line after it.
        let back = if fixed { format!("\x1b[{};{}H", row + 1, col + 1) } else { format!("\x1b[{}G", col.min(term.screen().size().1 - 1) + 1) };
        term.process(back.as_bytes());
    }

    fn find(&self, k: &Keys) -> Option<u32> {
        let (i, n) = (k.num(b'i'), k.num(b'I'));
        self.stored.iter().rev().find(|s| if i > 0 { s.id == i } else { n > 0 && s.number == n }).map(|s| s.id)
    }

    fn store(&mut self, k: &Keys, picture: Picture) -> u32 {
        let id = match k.num(b'i') {
            0 => {
                while self.stored.iter().any(|s| s.id == OURS + self.next_id) {
                    self.next_id = (self.next_id + 1) % OURS;
                }
                let id = OURS + self.next_id;
                self.next_id = (self.next_id + 1) % OURS;
                id
            }
            id => id,
        };
        self.forget(id);
        self.stored.push(Stored { id, number: k.num(b'I'), picture: Arc::new(picture) });
        let mut total: usize = self.stored.iter().map(|s| s.picture.rgba.len()).sum();
        while total > BUDGET && self.stored.len() > 1 {
            total -= self.stored[0].picture.rgba.len();
            self.forget(self.stored[0].id);
        }
        id
    }

    fn forget(&mut self, id: u32) {
        self.stored.retain(|s| s.id != id);
        self.placed.retain(|_, p| p.id != id);
    }

    fn place<C: vt100::Callbacks>(&mut self, id: u32, k: &Keys, term: &mut vt100::Parser<C>, cell: (u32, u32)) -> Result<(), Failure> {
        let picture = self.stored.iter().find(|s| s.id == id).ok_or("ENOENT:No such image")?.picture.clone();
        let (w, h) = (picture.w as f32, picture.h as f32);
        let (x, y) = ((k.num(b'x') as f32).min(w), (k.num(b'y') as f32).min(h));
        let span = |n: u32, rest: f32| if n > 0 { rest.min(n as f32) } else { rest };
        let (sw, sh) = (span(k.num(b'w'), w - x), span(k.num(b'h'), h - y));
        if sw < 1.0 || sh < 1.0 {
            return Err("EINVAL:Nothing of the image is left");
        }
        let (cw, ch) = (cell.0.max(1) as f32, cell.1.max(1) as f32);
        let (c, r) = (k.num(b'c').min(ROWS) as f32, k.num(b'r').min(ROWS) as f32);
        let size = match (c > 0.0, r > 0.0) {
            (true, true) => [c, r],
            (true, false) => [c, c * cw * sh / sw / ch],
            (false, true) => [r * ch * sw / sh / cw, r],
            _ => [sw / cw, sh / ch],
        };
        let shrunk = (sw / size[0] / cw).max(sh / size[1] / ch) > 1.25;
        let off = [(k.num(b'X') as f32 / cw).min(1.0), (k.num(b'Y') as f32 / ch).min(1.0)];
        let cells = |i: usize| (off[i] + size[i] - 0.01).ceil().clamp(1.0, ROWS as f32) as u16;
        let (row, col) = term.screen().cursor_position();
        let (rows, cols) = term.screen().size();
        let col = col.min(cols - 1);
        let wide = cells(0).min(cols - col);
        let still = k.num(b'C') == 1;
        // A picture that may not move the cursor may not scroll either.
        let high = if still { cells(1).min(rows - row) } else { cells(1) };

        let p = k.num(b'p');
        if p > 0 {
            self.placed.retain(|_, old| (old.id, old.p) != (id, p));
        }
        if self.placed.len() as u32 >= SLOTS - 1 {
            self.placed.clear();
        }
        while self.placed.contains_key(&self.next_slot) {
            self.next_slot = (self.next_slot + 1) % SLOTS;
        }
        let slot = self.next_slot;
        self.next_slot = (slot + 1) % SLOTS;
        let z = k.0.get(&b'z').and_then(|z| z.parse().ok()).unwrap_or(0);
        self.placed.insert(slot, Placement { picture, id, p, z, part: [x / w, y / h, (x + sw) / w, (y + sh) / h], off, size, shrunk });

        let pen = term.screen().attributes_formatted();
        let mut out = String::from("\x1b[m");
        for r in 0..high as u32 {
            let [_, a, b, c] = (slot * ROWS + r).to_be_bytes();
            out += &format!("\x1b[{}G\x1b[38;2;{a};{b};{c}m", col + 1);
            out.extend((0..wide as u32).filter_map(|c| char::from_u32(MARK + c)));
            if r + 1 < high as u32 {
                out.push('\n');
            }
        }
        if still {
            if high > 1 {
                out += &format!("\x1b[{}A", high - 1);
            }
            out += &format!("\x1b[{}G", col + 1);
        }
        term.process(out.as_bytes());
        term.process(&pen);
        Ok(())
    }

    fn delete(&mut self, k: &Keys, s: &Screen) {
        let what = k.letter(b'd', b'a');
        let (rows, cols) = s.size();
        // The ones with a cell that fits.
        let under = |f: &dyn Fn(u32, u32) -> bool| -> Vec<u32> {
            let all = (0..rows).flat_map(|r| (0..cols).map(move |c| (r, c)));
            let mut v: Vec<u32> = all.filter(|(r, c)| f(*r as u32 + 1, *c as u32 + 1)).filter_map(|(r, c)| Some(mark(s, r, c)?.0)).collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        let (x, y, z) = (k.num(b'x'), k.num(b'y'), k.0.get(&b'z').and_then(|z| z.parse().ok()).unwrap_or(0));
        let at = s.cursor_position();
        let doomed: Vec<u32> = match what.to_ascii_lowercase() {
            b'a' => under(&|_, _| true),
            b'c' => under(&|r, c| (r, c) == (at.0 as u32 + 1, at.1 as u32 + 1)),
            b'p' => under(&|r, c| (r, c) == (y, x)),
            b'x' => under(&|_, c| c == x),
            b'y' => under(&|r, _| r == y),
            b'z' => self.placed.iter().filter(|(_, p)| p.z == z).map(|(s, _)| *s).collect(),
            b'i' | b'n' => {
                let (id, p) = (self.find(k), k.num(b'p'));
                self.placed.iter().filter(|(_, x)| Some(x.id) == id && (p == 0 || x.p == p)).map(|(s, _)| *s).collect()
            }
            _ => vec![],
        };
        let mut ids: Vec<u32> = doomed.iter().filter_map(|s| Some(self.placed.remove(s)?.id)).collect();
        // A capital letter frees the picture too, unless it is still in use elsewhere.
        if what.is_ascii_uppercase() {
            if matches!(what, b'I' | b'N') {
                ids.extend(self.find(k));
            }
            self.stored.retain(|s| !ids.contains(&s.id) || self.placed.values().any(|p| p.id == s.id));
        }
    }

    /// Where everything is, for `rehang`.
    pub fn hung(&self, s: &Screen) -> Hung {
        let mut h = Hung { text: lines(s), slots: BTreeMap::new() };
        if self.placed.is_empty() {
            return h;
        }
        let (rows, cols) = s.size();
        for (r, c) in (0..rows).flat_map(|r| (0..cols).map(move |c| (r, c))) {
            let Some((slot, pr, pc)) = mark(s, r, c) else { continue };
            let e = h.slots.entry(slot).or_insert((r as i32 - pr as i32, c as i32 - pc as i32, pr, pr));
            (e.2, e.3) = (e.2.min(pr), e.3.max(pr));
        }
        h
    }

    /// Put the pictures back after the text has been written again, which may have moved it. Each goes where the
    /// text around it went, as long as there is room.
    pub fn rehang<C: vt100::Callbacks>(&self, hung: &Hung, term: &mut vt100::Parser<C>) {
        let (rows, cols) = term.screen().size();
        let (rows, text) = (rows as i32, lines(term.screen()));
        let filled = |t: &[String], r: i32| usize::try_from(r).ok().and_then(|r| t.get(r)).is_some_and(|t| !t.is_empty());
        let mut out = String::new();
        for (slot, (top, left, p0, p1)) in &hung.slots {
            let Some(p) = self.placed.get(slot) else { continue };
            let left = *left.max(&0) as u16;
            let wide = (p.off[0] + p.size[0] - 0.01).ceil().clamp(1.0, ROWS as f32).min(cols.saturating_sub(left) as f32) as u16;
            let (first, last) = (top + *p0 as i32, top + *p1 as i32);
            let room = |d: i32| {
                first + d >= 0 && last + d < rows && (first + d..=last + d).all(|r| {
                    (left..left + wide).all(|c| term.screen().cell(r as u16, c).is_none_or(|c| c.contents().trim().is_empty()))
                })
            };
            // The first text below it says where it went. Lines may have been wrapped differently, but start the same.
            let below = (last + 1..hung.text.len() as i32).find(|r| filled(&hung.text, *r));
            let above = (0..first).rev().find(|r| filled(&hung.text, *r));
            let fits = |d: i32| match (below, above) {
                (Some(r), _) => filled(&text, r + d) && {
                    let (a, b) = (&hung.text[r as usize], &text[(r + d) as usize]);
                    a.chars().zip(b.chars()).all(|(a, b)| a == b)
                },
                (None, Some(r)) => filled(&text, r + d),
                _ => true,
            };
            let nearest = || (0..rows).flat_map(|d| [d, -d]);
            let Some(d) = nearest().find(|d| room(*d) && fits(*d)).or_else(|| Some(0).filter(|d| room(*d))) else { continue };
            for pr in *p0..=*p1 {
                let [_, a, b, c] = (slot * ROWS + pr).to_be_bytes();
                out += &format!("\x1b[{};{}H\x1b[38;2;{a};{b};{c}m", top + pr as i32 + d + 1, left + 1);
                out.extend((0..wide as u32).filter_map(|c| char::from_u32(MARK + c)));
            }
        }
        if !out.is_empty() {
            let (r, c) = term.screen().cursor_position();
            let pen = term.screen().attributes_formatted();
            term.process(format!("\x1b[m{out}\x1b[{};{}H", r + 1, c + 1).as_bytes());
            term.process(&pen);
        }
    }

    /// What to draw, furthest back first.
    pub fn shown(&self, s: &Screen) -> Vec<Shown> {
        if self.placed.is_empty() {
            return vec![];
        }
        let (rows, cols) = s.size();
        // The cells of each that are left. One can be in pieces that have moved apart.
        let mut left: BTreeMap<(u32, i32, i32), [u32; 4]> = BTreeMap::new();
        for r in 0..rows {
            for c in 0..cols {
                let Some((slot, pr, pc)) = mark(s, r, c) else { continue };
                let e = left.entry((slot, r as i32 - pr as i32, c as i32 - pc as i32)).or_insert([pc, pr, pc + 1, pr + 1]);
                *e = [e[0].min(pc), e[1].min(pr), e[2].max(pc + 1), e[3].max(pr + 1)];
            }
        }
        let mut out: Vec<Shown> = left
            .into_iter()
            .filter_map(|((slot, row, col), [x0, y0, x1, y1])| {
                let p = self.placed.get(&slot)?;
                let edge = |cell: u32, i: usize| (cell as f32).clamp(p.off[i], p.off[i] + p.size[i]);
                let e = [edge(x0, 0), edge(y0, 1), edge(x1, 0), edge(y1, 1)];
                let part = |v: f32, i: usize| p.part[i] + (p.part[i + 2] - p.part[i]) * (v - p.off[i]) / p.size[i];
                Some(Shown {
                    picture: p.picture.clone(),
                    at: [e[0] + col as f32, e[1] + row as f32, e[2] + col as f32, e[3] + row as f32],
                    part: [part(e[0], 0), part(e[1], 1), part(e[2], 0), part(e[3], 1)],
                    z: p.z,
                    shrunk: p.shrunk,
                    slot,
                    top: row,
                    off: 0.0,
                    vel: 0.0,
                })
            })
            .filter(|s| s.at[2] > s.at[0] && s.at[3] > s.at[1])
            .collect();
        out.sort_by_key(|s| s.z);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: (u32, u32) = (10, 20);

    fn split(parts: &[&str]) -> (String, Vec<String>) {
        let mut s = Splitter::default();
        let (mut text, mut cmds) = (String::new(), vec![]);
        for p in parts.iter().flat_map(|p| s.split(p.as_bytes())) {
            match p {
                Piece::Text(t) => text += std::str::from_utf8(&t).unwrap(),
                Piece::Command(c) => cmds.push(String::from_utf8(c).unwrap()),
                p => panic!("{p:?}"),
            }
        }
        (text, cmds)
    }

    #[test]
    fn commands_are_taken_out_of_the_text() {
        let whole = "a\x1b[1mb\x1b_Ga=q;AAAA\x1b\\c\x1b_other\x1b\\\x1b\x1b[m\x1b_Gm=0\x1b\\d";
        let want = ("a\x1b[1mbc\x1b_other\x1b\\\x1b\x1b[md".to_string(), vec!["a=q;AAAA".to_string(), "m=0".into()]);
        assert_eq!(split(&[whole]), want);
        for i in 1..whole.len() {
            let (a, b) = whole.split_at(i);
            assert_eq!(split(&[a, b]), want, "split at {i}");
        }
        // Cut short by something else, which still counts.
        assert_eq!(split(&["\x1b_Ga=t;AA\x1b[31mred"]).0, "\x1b[31mred");
    }

    #[test]
    fn sixels_are_taken_out_of_the_text() {
        let whole = "a\x1bP0;1;0q#1~\x1b\\b\x1bP+q544e\x1b\\c\x1bP1$r0m\x1b\\d";
        for i in 0..whole.len() {
            let (mut s, mut text, mut found) = (Splitter::default(), vec![], vec![]);
            for p in [&whole[..i], &whole[i..]].iter().flat_map(|p| s.split(p.as_bytes())) {
                match p {
                    Piece::Text(t) => text.extend(t),
                    Piece::Sixel(s) => found.push(String::from_utf8(s).unwrap()),
                    p => panic!("{p:?}"),
                }
            }
            assert_eq!(String::from_utf8(text).unwrap(), "ab\x1bP+q544e\x1b\\c\x1bP1$r0m\x1b\\d", "split at {i}");
            assert_eq!(found, ["0;1;0q#1~"]);
        }
    }

    #[test]
    fn sixels_are_placed_and_painted_over() {
        let mut r = Rig::new();
        let show = |r: &mut Rig, s: &str, fixed| r.pics.sixel(s.as_bytes(), &mut r.term, CELL, fixed);
        r.text("\x1b[2;3H");
        show(&mut r, "q\"1;1;30;60#1;2;100;0;0!30~", false);
        assert_eq!(r.shown(), [([2.0, 1.0, 5.0, 4.0], ALL)]);
        assert_eq!(r.term.screen().cursor_position(), (3, 2), "on the last row, below the start");
        // In the corner, over and over, while the cursor stays.
        let mut r = Rig::new();
        r.text("\x1b[5;5H");
        show(&mut r, "0;1q\"1;1;20;20#1;2;100;0;0!20~", true);
        show(&mut r, "0;1q\"1;1;20;20#1;2;0;100;0~", true);
        assert_eq!(r.shown(), [([0.0, 0.0, 2.0, 1.0], ALL)]);
        assert_eq!(r.term.screen().cursor_position(), (4, 4));
        assert_eq!(r.pics.stored.len(), 1, "they do not pile up");
        assert_eq!(r.pics.stored[0].picture.rgba[..8], [0, 255, 0, 255, 255, 0, 0, 255], "the rest of the old one is still there");
        show(&mut r, "0;0q\"1;1;20;20#1;2;0;100;0~", true);
        assert_eq!(r.pics.stored[0].picture.rgba[4..8], [0; 4], "unless it starts afresh");
    }

    struct Rig {
        term: vt100::Parser,
        pics: Pictures,
    }

    impl Rig {
        fn new() -> Self {
            Rig { term: vt100::Parser::new(10, 20, 100), pics: Pictures::default() }
        }
        fn text(&mut self, s: &str) {
            self.term.process(s.as_bytes());
        }
        fn run(&mut self, c: &str) -> String {
            String::from_utf8(self.pics.command(c.as_bytes(), &mut self.term, CELL).unwrap_or_default()).unwrap()
        }
        /// Edges in cells, and in hundredths of the picture.
        fn shown(&self) -> Vec<([f32; 4], [i32; 4])> {
            self.pics.shown(self.term.screen()).iter().map(|s| (s.at, s.part.map(|p| (p * 100.0).round() as i32))).collect()
        }
    }

    /// A black RGB picture, as the end of a command.
    fn black(w: usize, h: usize) -> String {
        format!("f=24,s={w},v={h};{}", "A".repeat(w * h * 4))
    }

    const ALL: [i32; 4] = [0, 0, 100, 100];

    #[test]
    fn a_picture_scrolls_with_the_text() {
        let mut r = Rig::new();
        r.text("\x1b[1;31mhi\r\n");
        assert_eq!(r.run(&format!("a=T,i=7,{}", black(30, 60))), "\x1b_Gi=7;OK\x1b\\");
        assert_eq!(r.shown(), [([0.0, 1.0, 3.0, 4.0], ALL)]);
        assert_eq!(r.term.screen().cursor_position(), (3, 3), "after the picture, on its last row");
        r.text("x");
        let x = r.term.screen().cell(3, 3).unwrap();
        assert!(x.bold() && x.fgcolor() == Color::Idx(1), "the pen is as it was");
        r.text(&"\r\n".repeat(8));
        assert_eq!(r.shown(), [([0.0, 0.0, 3.0, 2.0], [0, 33, 100, 100])], "the first row is off the top");
        r.term.screen_mut().set_scrollback(1);
        assert_eq!(r.shown(), [([0.0, 0.0, 3.0, 3.0], ALL)]);
        r.term.screen_mut().set_scrollback(0);
        r.text("\x1b[H\x1b[2J");
        assert!(r.shown().is_empty());
        assert!(!plain(&r.term.screen().contents()).contains(is_mark));
    }

    #[test]
    fn pictures_survive_when_the_text_is_written_again() {
        let set = |r: &mut Rig| {
            r.text("a long line\r\n");
            r.run(&format!("a=T,{}", black(30, 40)));
            r.text("\r\nbelow it");
            assert_eq!(r.shown(), [([0.0, 1.0, 3.0, 3.0], ALL)]);
        };
        for (after, want) in [
            ("a long line\r\n\r\n\r\nbelow it", Some(1.0)),
            ("a long\r\n line\r\n\r\n\r\nbelow\r\n it", Some(2.0)),
            ("\r\n\r\nbelow it", Some(0.0)),
            ("something\r\n\r\n\r\nelse", Some(1.0)),
            ("no\r\nroom\r\nhere", None),
        ] {
            let mut r = Rig::new();
            set(&mut r);
            let hung = r.pics.hung(r.term.screen());
            r.text("\x1b[H\x1b[2J");
            r.text(after);
            let at = r.term.screen().cursor_position();
            r.pics.rehang(&hung, &mut r.term);
            assert_eq!(r.shown().first().map(|s| s.0), want.map(|y| [0.0, y, 3.0, y + 2.0]), "{after:?}");
            assert_eq!(r.term.screen().cursor_position(), at);
        }
    }

    #[test]
    fn a_picture_glides_when_it_scrolls() {
        let mut r = Rig::new();
        r.text("\x1b[8;1H");
        r.run(&format!("a=T,C=1,{}", black(20, 60)));
        let see = |r: &Rig| r.pics.shown(r.term.screen());
        let old = see(&r);
        assert_eq!(climbed(&[], &old), None);
        r.text("\x1b[10;1H\n\n");
        let mut new = see(&r);
        assert_eq!(climbed(&old, &new), Some(2));
        glide(&old, &mut new, 0);
        assert_eq!(new[0].off, -2.0, "starts where it was");
        // Once more before it has arrived.
        (new[0].off, new[0].vel) = (-1.0, 9.0);
        let old = new;
        r.text("\n");
        let mut new = see(&r);
        glide(&old, &mut new, 0);
        assert_eq!((new[0].off, new[0].vel), (-2.0, 9.0));
        // Looking back goes the other way, also when the top is off the screen.
        r.text("\n\n\n\n\n");
        let old = see(&r);
        assert!(old[0].part[1] > 0.0);
        r.term.screen_mut().set_scrollback(3);
        assert_eq!(climbed(&old, &see(&r)), Some(-3));
        // A new one arrives together with the text.
        let mut new = see(&r);
        glide(&[], &mut new, 1);
        assert_eq!(new[0].off, -1.0);
    }

    #[test]
    fn a_picture_at_the_bottom_makes_room() {
        let mut r = Rig::new();
        r.text("\x1b[10;1H");
        r.run(&format!("a=T,{}", black(10, 60)));
        assert_eq!(r.shown(), [([0.0, 7.0, 1.0, 10.0], ALL)]);
        // Unless it has to keep the cursor still. Then it is cut off, on the right too.
        let mut r = Rig::new();
        r.text("\x1b[9;19H");
        r.run(&format!("a=T,C=1,{}", black(40, 80)));
        assert_eq!(r.shown(), [([18.0, 8.0, 20.0, 10.0], [0, 0, 50, 50])]);
        assert_eq!(r.term.screen().cursor_position(), (8, 18));
    }

    #[test]
    fn sizes_and_parts() {
        let mut r = Rig::new();
        r.run(&format!("a=t,i=1,{}", black(40, 40)));
        assert!(r.shown().is_empty(), "only sent, not placed");
        for (keys, at, part) in [
            ("", [0.0, 0.0, 4.0, 2.0], ALL),
            ("c=8", [0.0, 0.0, 8.0, 4.0], ALL),
            ("r=1", [0.0, 0.0, 2.0, 1.0], ALL),
            ("c=3,r=5", [0.0, 0.0, 3.0, 5.0], ALL),
            ("x=20,y=10,w=10", [0.0, 0.0, 1.0, 1.5], [50, 25, 75, 100]),
            ("X=5,w=20,h=20", [0.5, 0.0, 2.5, 1.0], [0, 0, 50, 50]),
        ] {
            r.text("\x1b[2J\x1b[H");
            assert_eq!(r.run(&format!("a=p,i=1,p=3,{keys}")), "\x1b_Gi=1,p=3;OK\x1b\\");
            assert_eq!(r.shown(), [(at, part)], "{keys}");
        }
        assert_eq!(r.pics.placed.len(), 1, "the same placement every time");
    }

    #[test]
    fn pieces_queries_and_complaints() {
        let mut r = Rig::new();
        assert_eq!(r.run("i=31,s=1,v=1,a=q,t=d,f=24;AAAA"), "\x1b_Gi=31;OK\x1b\\");
        assert!(r.pics.stored.is_empty());
        assert_eq!(r.run("a=T,i=2,f=24,s=2,v=1,m=1;AAAA"), "");
        assert_eq!(r.run("m=0;AAAA"), "\x1b_Gi=2;OK\x1b\\");
        assert_eq!(r.shown().len(), 1);
        // The way kitten does it.
        r.run("a=T,i=4,f=24,s=2,v=1,m=1;AAAA");
        assert_eq!(r.run("a=T;AAAA"), "\x1b_Gi=4;OK\x1b\\");
        // Given up halfway, and something else instead.
        r.run("a=T,i=4,f=24,s=2,v=1,m=1;AAAA");
        assert_eq!(r.run("a=t,i=5,f=24,s=1,v=1;AAAA"), "\x1b_Gi=5;OK\x1b\\");
        r.run("a=T,i=4,f=24,s=2,v=1,m=1;AAAA");
        r.run("a=d,d=A");
        assert!(r.pics.loading.is_none());
        assert_eq!(r.run("a=p,i=9"), "\x1b_Gi=9;ENOENT:No such image\x1b\\");
        assert!(r.run("a=t,i=3,f=24,s=2,v=2;AAAA").contains("ENODATA"));
        assert!(r.run("a=t,i=3,f=24,s=4294967295,v=4294967295;AAAA").contains("EINVAL"));
        assert!(r.run("a=t,i=3,f=100;AAAA").contains("EINVAL"));
        assert!(r.run("a=t,i=3,f=24,s=1,v=1;!!!!").contains("EINVAL"));
        assert!(r.run("a=f,i=2,s=1,v=1;AAAA").contains("EINVAL"));
        assert_eq!(r.run("a=t,i=3,q=2,f=100;AAAA"), "");
        assert_eq!(r.run("a=t,i=3,q=1,f=24,s=1,v=1;AAAA"), "");
        assert_eq!(r.run("a=t,f=24,s=1,v=1;AAAA"), "", "no number, no answer");
        let named = r.run("a=t,I=5,f=24,s=1,v=1;AAAA");
        assert!(named.starts_with("\x1b_Gi=") && named.ends_with(",I=5;OK\x1b\\"), "{named:?}");
    }

    #[test]
    fn deleting() {
        let mut r = Rig::new();
        let go = |r: &mut Rig| {
            r.text("\x1b[2J\x1b[H");
            r.run(&format!("a=T,i=1,{}", black(20, 20)));
            r.run(&format!("a=T,i=2,{}", black(20, 20)));
            assert_eq!(r.shown().len(), 2);
        };
        for (cmd, shown, kept) in [
            ("a=d", 0, 2),
            ("a=d,d=A", 0, 0),
            ("a=d,d=i,i=1", 1, 2),
            ("a=d,d=I,i=1", 1, 1),
            ("a=d,d=p,x=3,y=1", 1, 2),
            ("a=d,d=x,x=9", 2, 2),
            ("a=d,d=Y,y=1", 0, 0),
        ] {
            go(&mut r);
            r.run(cmd);
            assert_eq!((r.shown().len(), r.pics.stored.len()), (shown, kept), "{cmd}");
        }
        // Sending the same number again replaces it.
        go(&mut r);
        r.run(&format!("a=t,i=1,{}", black(20, 20)));
        assert_eq!(r.shown().len(), 1);
    }

    #[test]
    fn files_are_read_with_care() {
        let dir = std::env::temp_dir().join(format!("trtx-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let send = |r: &mut Rig, name: &str, t: char| {
            let path = dir.join(name);
            let mut png = std::io::Cursor::new(vec![]);
            image::RgbaImage::new(20, 20).write_to(&mut png, image::ImageFormat::Png).unwrap();
            std::fs::write(&path, png.into_inner()).unwrap();
            let mut b = vec![];
            crate::kitty::base64(path.to_str().unwrap().as_bytes(), &mut b);
            let ok = r.run(&format!("a=T,i=1,f=100,t={t};{}", String::from_utf8(b).unwrap())).contains("OK");
            (ok, path.exists())
        };
        let mut r = Rig::new();
        assert_eq!(send(&mut r, "a.png", 'f'), (true, true));
        assert_eq!(r.shown(), [([0.0, 0.0, 2.0, 1.0], ALL)]);
        assert_eq!(send(&mut r, "tty-graphics-protocol-a.png", 'f'), (true, true));
        assert_eq!(send(&mut r, "tty-graphics-protocol-a.png", 't'), (true, false), "temporary files are ours to delete");
        assert_eq!(send(&mut r, "a.png", 't'), (true, true), "but only if they say so");
        let mut b = vec![];
        crate::kitty::base64(dir.to_str().unwrap().as_bytes(), &mut b);
        assert!(r.run(&format!("a=T,i=1,f=100,t=f;{}", String::from_utf8(b).unwrap())).contains("EBADF"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
