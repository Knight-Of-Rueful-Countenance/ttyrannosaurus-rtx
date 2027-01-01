//! A terminal, drawing a picture of a terminal, inside a terminal.
//!
//! `trtx --sixel` renders without a window and prints every frame to the host terminal as a sixel
//! image. Needs Windows Terminal 1.22 or newer, or on Linux any terminal that shows sixels.
//! `trtx --kitty` does the same with the pictures of kitty.rs.
//! Set TRTX_SIXEL_LOG=<file> to get per-frame timings as CSV, and TRTX_SIXEL_WHOLE=1 to resend the
//! whole picture every frame, for terminals that show nothing but the latest changes.

/// Pixels that moved less than this (summed over RGB) since they were last sent are not resent.
const TOLERANCE: i32 = 12;
const COLORS: usize = 256;

/// Turns RGBA frames into sixels, sending only what changed since the previous one.
pub struct Encoder {
    w: usize,
    h: usize,
    /// What the host is showing, or None where it has never been told.
    shown: Vec<Option<[u8; 3]>>,
    /// Send everything whenever anything changes.
    whole: bool,
}

fn bin(p: [u8; 3]) -> usize {
    (p[0] as usize >> 3) << 10 | (p[1] as usize >> 3) << 5 | p[2] as usize >> 3
}

fn channel(bin: u16, axis: usize) -> u32 {
    (bin as u32 >> (10 - 5 * axis)) & 31
}

/// Split the used colours into at most COLORS boxes. Returns bin -> palette index, and the palette.
fn palette(hist: &[u32]) -> (Vec<u8>, Vec<[u32; 3]>) {
    struct Box {
        range: std::ops::Range<usize>,
        axis: usize,
        mean: [f32; 3],
        score: f32,
    }
    let mut bins: Vec<u16> = (0..hist.len()).filter(|i| hist[*i] > 0).map(|i| i as u16).collect();
    let measure = |bins: &[u16], range: std::ops::Range<usize>| {
        let (mut n, mut sum, mut sq) = (0.0f32, [0.0f32; 3], [0.0f32; 3]);
        for b in &bins[range.clone()] {
            let c = hist[*b as usize] as f32;
            n += c;
            for a in 0..3 {
                let v = channel(*b, a) as f32;
                sum[a] += v * c;
                sq[a] += v * v * c;
            }
        }
        let mean = sum.map(|s| s / n);
        let var: [f32; 3] = std::array::from_fn(|a| sq[a] / n - mean[a] * mean[a]);
        let axis = (0..3).max_by(|a, b| var[*a].total_cmp(&var[*b])).unwrap();
        // Square root of the population, or the sky takes every colour and the letters get none.
        let score = if range.len() > 1 { var[axis].max(1e-6) * n.sqrt() } else { 0.0 };
        Box { range, axis, mean, score }
    };
    if bins.is_empty() {
        return (vec![0; hist.len()], vec![]);
    }
    let mut boxes = vec![measure(&bins, 0..bins.len())];
    while boxes.len() < COLORS {
        let i = (0..boxes.len()).max_by(|a, b| boxes[*a].score.total_cmp(&boxes[*b].score)).unwrap();
        if boxes[i].score <= 0.0 {
            break;
        }
        let Box { range, axis, mean, .. } = &boxes[i];
        let (range, axis, cut) = (range.clone(), *axis, mean[*axis]);
        let part = &mut bins[range.clone()];
        let mut mid = 0;
        for j in 0..part.len() {
            if channel(part[j], axis) as f32 <= cut {
                part.swap(mid, j);
                mid += 1;
            }
        }
        if mid == 0 || mid == part.len() {
            boxes[i].score = 0.0; // rounding: nothing left worth splitting
            continue;
        }
        boxes[i] = measure(&bins, range.start..range.start + mid);
        boxes.push(measure(&bins, range.start + mid..range.end));
    }
    let mut lut = vec![0u8; hist.len()];
    let mut colors = vec![];
    for (i, b) in boxes.iter().enumerate() {
        for c in &bins[b.range.clone()] {
            lut[*c as usize] = i as u8;
        }
        // Sixel colours are percentages, for reasons known only to DEC.
        colors.push(b.mean.map(|m| (m * 100.0 / 31.0).round() as u32));
    }
    (lut, colors)
}

fn number(out: &mut Vec<u8>, n: usize) {
    out.extend_from_slice(n.to_string().as_bytes());
}

/// One six pixel high band. `cells` holds a palette index per pixel, or None to leave it alone.
fn band(cells: &[Option<u8>], w: usize, bits: &mut [u8], out: &mut Vec<u8>) {
    let mut span = [(usize::MAX, 0usize); COLORS];
    for (y, row) in cells.chunks(w).enumerate() {
        for (x, c) in row.iter().enumerate() {
            if let Some(c) = *c {
                let c = c as usize;
                bits[c * w + x] |= 1 << y;
                span[c] = (span[c].0.min(x), span[c].1.max(x + 1));
            }
        }
    }
    let mut first = true;
    for (c, (from, to)) in span.into_iter().enumerate().filter(|(_, s)| s.0 < s.1) {
        if !first {
            out.push(b'$');
        }
        first = false;
        out.push(b'#');
        number(out, c);
        let mut run = |n: usize, v: u8| {
            let ch = v + 63;
            if n > 3 {
                out.push(b'!');
                number(out, n);
                out.push(ch);
            } else {
                out.extend(std::iter::repeat_n(ch, n));
            }
        };
        run(from, 0);
        let row = &mut bits[c * w + from..c * w + to];
        for same in row.chunk_by(|a, b| a == b) {
            run(same.len(), same[0]);
        }
        row.fill(0);
    }
    out.push(b'-');
}

fn same(new: &[u8], old: &Option<[u8; 3]>) -> bool {
    old.is_some_and(|o| (0..3).map(|i| (o[i] as i32 - new[i] as i32).abs()).sum::<i32>() < TOLERANCE)
}

impl Encoder {
    pub fn new(w: usize, h: usize, whole: bool) -> Self {
        Encoder { w, h, shown: vec![None; w * h], whole }
    }

    /// Returns None if the frame looks the same as the last one.
    pub fn encode(&mut self, rgba: &[u8]) -> Option<Vec<u8>> {
        let w = self.w;
        if self.whole && rgba.chunks_exact(4).zip(&self.shown).any(|(p, old)| !same(p, old)) {
            self.shown.fill(None);
        }
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        let rows = self.h.div_ceil(6).div_ceil(threads) * 6;
        let mut changed = vec![false; w * self.h];
        let hists: Vec<Vec<u32>> = std::thread::scope(|s| {
            let jobs: Vec<_> = rgba
                .chunks(rows * w * 4)
                .zip(self.shown.chunks_mut(rows * w))
                .zip(changed.chunks_mut(rows * w))
                .map(|((px, shown), changed)| {
                    s.spawn(move || {
                        let mut hist = vec![0u32; 1 << 15];
                        for ((p, old), ch) in px.chunks_exact(4).zip(shown).zip(changed) {
                            let new = [p[0], p[1], p[2]];
                            if !same(p, old) {
                                *old = Some(new);
                                *ch = true;
                                hist[bin(new)] += 1;
                            }
                        }
                        hist
                    })
                })
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });
        let mut hist = vec![0u32; 1 << 15];
        for h in &hists {
            hist.iter_mut().zip(h).for_each(|(a, b)| *a += b);
        }
        let (lut, colors) = palette(&hist);
        if colors.is_empty() {
            return None;
        }
        // 7;1: square pixels, and leave anything unmentioned as it was.
        let mut out = format!("\x1bP7;1q\"1;1;{w};{}", self.h).into_bytes();
        for (i, [r, g, b]) in colors.iter().enumerate() {
            out.extend_from_slice(format!("#{i};2;{r};{g};{b}").as_bytes());
        }
        let parts: Vec<Vec<u8>> = std::thread::scope(|s| {
            let jobs: Vec<_> = self
                .shown
                .chunks(rows * w)
                .zip(changed.chunks(rows * w))
                .map(|(shown, changed)| {
                    let lut = &lut;
                    s.spawn(move || {
                        let (mut out, mut bits) = (vec![], vec![0u8; COLORS * w]);
                        let mut cells = vec![None; w * 6];
                        for (px, ch) in shown.chunks(w * 6).zip(changed.chunks(w * 6)) {
                            for ((cell, p), ch) in cells.iter_mut().zip(px).zip(ch) {
                                *cell = if *ch { p.map(|p| lut[bin(p)]) } else { None };
                            }
                            band(&cells[..px.len()], w, &mut bits, &mut out);
                        }
                        out
                    })
                })
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });
        parts.iter().for_each(|p| out.extend_from_slice(p));
        out.extend_from_slice(b"\x1b\\");
        Some(out)
    }
}

/// Something the host terminal told us.
#[derive(Debug, PartialEq)]
enum Input {
    Key(Vec<u8>),
    /// An answer to one of our questions, not something the user typed.
    Reply(Vec<u8>),
}

/// Split host input into single keys. An unfinished escape sequence stays in `buf`.
fn split(buf: &mut Vec<u8>) -> Vec<Input> {
    let mut out = vec![];
    let mut i = 0;
    while i < buf.len() {
        let rest = &buf[i..];
        let n = match rest {
            [0x1b, b'[', tail @ ..] => match tail.iter().position(|b| (0x40..=0x7e).contains(b)) {
                Some(p) => p + 3,
                None => break,
            },
            [0x1b, b'O', _, ..] => 3,
            // Kitty's answers start with i=. Anybody typing Alt+_ and then G most likely goes on differently.
            [0x1b, b'_', b'G', tail @ ..] if tail.is_empty() || tail[0] == b'i' => match tail.windows(2).position(|w| w == b"\x1b\\") {
                Some(p) => p + 5,
                None => break,
            },
            [0x1b, b, ..] if *b != 0x1b => 1 + utf8_len(*b),
            [b, ..] => utf8_len(*b),
            [] => break,
        };
        // The rest of a character can arrive in the next read.
        if n > rest.len() {
            break;
        }
        let one = rest[..n].to_vec();
        let reply = one.starts_with(b"\x1b_G") || one.starts_with(b"\x1b[") && matches!(one[n - 1], b'n' | b'c' | b't');
        out.push(if reply { Input::Reply(one) } else { Input::Key(one) });
        i += n;
    }
    buf.drain(..i);
    out
}

#[derive(Debug, PartialEq)]
enum Left {
    Pressed,
    /// Still down, on the move.
    Held,
    Up,
}

#[derive(Debug, PartialEq)]
struct Mouse {
    /// Where the pointer is, as a fraction of the screen.
    at: [f32; 2],
    left: Left,
    /// The right button just went down.
    right: bool,
    wheel: i32,
}

/// Decode an SGR mouse report: ESC [ < button ; column ; row, then M for down or m for up.
fn mouse(k: &[u8], (cols, rows): (u32, u32)) -> Option<Mouse> {
    let (last, body) = k.strip_prefix(b"\x1b[<")?.split_last()?;
    let mut n = std::str::from_utf8(body).ok()?.split(';').map(|n| n.parse::<u32>().ok());
    let (b, x, y) = (n.next()??, n.next()??, n.next()??);
    // Reports name a cell, so aim for the middle of it.
    let at = [(x as f32 - 0.5) / cols as f32, (y as f32 - 0.5) / rows as f32];
    // Bits 2 to 4 are shift, alt and ctrl. Bit 5 means the mouse merely moved.
    let wheel = match b & !0b11100 {
        64 => 3,
        65 => -3,
        _ => 0,
    };
    let left = match (b & !0b11100, last) {
        (0, b'M') => Left::Pressed,
        (32, b'M') => Left::Held,
        _ => Left::Up,
    };
    Some(Mouse { at, left, right: b & !0b11100 == 2 && *last == b'M', wheel })
}

/// Row and column from a cursor position report. They look like F3 with a modifier, so they are not
/// replies unless somebody is waiting for one.
fn position(k: &[u8]) -> Option<(u32, u32)> {
    let (row, col) = std::str::from_utf8(k.strip_prefix(b"\x1b[")?.strip_suffix(b"R")?).ok()?.split_once(';')?;
    Some((row.parse().ok()?, col.parse().ok()?))
}

fn utf8_len(b: u8) -> usize {
    match b {
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf7 => 4,
        _ => 1,
    }
}

const ENTER: &[u8] = b"\x1b[?1049h\x1b[?25l\x1b[?80h\x1b[?1003h\x1b[?1006h\x1b[2J";
const LEAVE: &[u8] = b"\x1b[m\x1b[?1006l\x1b[?1003l\x1b[?80l\x1b[?25h\x1b[?1049l";

pub use host::run;

#[cfg(windows)]
mod tty {
    use super::{split, Input, LEAVE};
    use std::fs::File;
    use std::io::Write;
    use std::os::windows::io::AsRawHandle;
    use std::sync::mpsc::{channel, Receiver};
    use windows_sys::Win32::System::Console::*;

    /// The tab we live in. Puts everything back when dropped.
    pub struct Host {
        input: File,
        output: File,
        modes: (u32, u32),
    }

    impl Host {
        pub fn open() -> Result<Self, String> {
            let open = |n: &str| File::options().read(true).write(true).open(n).map_err(|e| format!("--sixel needs a terminal to live in ({n}: {e})"));
            let (input, output) = (open("CONIN$")?, open("CONOUT$")?);
            let mut modes = (0, 0);
            unsafe {
                if GetConsoleMode(input.as_raw_handle(), &mut modes.0) == 0 || GetConsoleMode(output.as_raw_handle(), &mut modes.1) == 0 {
                    return Err("--sixel needs a terminal to live in".into());
                }
                SetConsoleMode(input.as_raw_handle(), ENABLE_VIRTUAL_TERMINAL_INPUT);
                SetConsoleMode(output.as_raw_handle(), modes.1 | ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING | DISABLE_NEWLINE_AUTO_RETURN);
            }
            Ok(Host { input, output, modes })
        }

        pub fn listen(&self) -> Result<Receiver<Input>, String> {
            let (tx, rx) = channel();
            let handle = self.input.try_clone().map_err(|e| e.to_string())?;
            std::thread::spawn(move || {
                let (mut units, mut buf) = ([0u16; 1024], vec![]);
                let mut high = None;
                loop {
                    let mut n = 0;
                    // ReadConsoleW rather than ReadFile, which mangles anything beyond ASCII.
                    let ok = unsafe { ReadConsoleW(handle.as_raw_handle(), units.as_mut_ptr().cast(), units.len() as u32, &mut n, std::ptr::null()) };
                    if ok == 0 || n == 0 {
                        return;
                    }
                    // A surrogate pair can arrive in two reads.
                    let mut text: Vec<u16> = high.take().into_iter().chain(units[..n as usize].iter().copied()).collect();
                    if text.last().is_some_and(|u| (0xd800..0xdc00).contains(u)) {
                        high = text.pop();
                    }
                    buf.extend_from_slice(String::from_utf16_lossy(&text).as_bytes());
                    if split(&mut buf).into_iter().any(|i| tx.send(i).is_err()) {
                        return;
                    }
                }
            });
            Ok(rx)
        }

        pub fn write(&mut self, b: &[u8]) -> Result<(), String> {
            self.output.write_all(b).map_err(|e| e.to_string())
        }

        /// Windows ends us by itself when the tab is closed.
        pub fn closed(&self) -> bool {
            false
        }

        /// Only the first answer counts: Windows Terminal pretends its cells never change size.
        pub fn cell(&self) -> Option<(u32, u32)> {
            None
        }

        /// Columns and rows.
        pub fn size(&self) -> (u32, u32) {
            unsafe {
                let mut i: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
                GetConsoleScreenBufferInfo(self.output.as_raw_handle(), &mut i);
                let r = i.srWindow;
                ((r.Right - r.Left + 1).max(1) as u32, (r.Bottom - r.Top + 1).max(1) as u32)
            }
        }
    }

    impl Drop for Host {
        fn drop(&mut self) {
            let _ = self.write(LEAVE);
            unsafe {
                SetConsoleMode(self.input.as_raw_handle(), self.modes.0);
                SetConsoleMode(self.output.as_raw_handle(), self.modes.1);
            }
        }
    }
}

#[cfg(unix)]
mod tty {
    use super::{split, Input, LEAVE};
    use std::fs::File;
    use std::io::{Read, Write};
    use std::os::fd::AsRawFd;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{channel, Receiver};

    static CLOSED: AtomicBool = AtomicBool::new(false);

    extern "C" fn close(_: libc::c_int) {
        CLOSED.store(true, Ordering::Relaxed);
    }

    /// The tab we live in. Puts everything back when dropped.
    pub struct Host {
        tty: File,
        modes: libc::termios,
        /// Where stderr really goes. Graphics drivers and ALSA like to print warnings over the picture.
        stderr: i32,
    }

    impl Host {
        pub fn open() -> Result<Self, String> {
            let gone = |e: std::io::Error| format!("--sixel needs a terminal to live in (/dev/tty: {e})");
            let tty = File::options().read(true).write(true).open("/dev/tty").map_err(gone)?;
            let null = File::options().write(true).open("/dev/null").map_err(|e| e.to_string())?;
            unsafe {
                let mut modes: libc::termios = std::mem::zeroed();
                if libc::tcgetattr(tty.as_raw_fd(), &mut modes) != 0 {
                    return Err(gone(std::io::Error::last_os_error()));
                }
                let mut raw = modes;
                libc::cfmakeraw(&mut raw);
                if libc::tcsetattr(tty.as_raw_fd(), libc::TCSANOW, &raw) != 0 {
                    return Err(gone(std::io::Error::last_os_error()));
                }
                // Closing the tab would end us on the spot, with a frame still in shared memory and the
                // save not written. The shell gets the usual behaviour back when it starts.
                for s in [libc::SIGHUP, libc::SIGTERM] {
                    libc::signal(s, close as extern "C" fn(libc::c_int) as libc::sighandler_t);
                }
                let stderr = libc::fcntl(2, libc::F_DUPFD_CLOEXEC, 3);
                libc::dup2(null.as_raw_fd(), 2);
                // Panics would vanish with the rest of stderr, or be wiped with the picture.
                std::panic::set_hook(Box::new(|p| {
                    if let Ok(mut t) = File::options().write(true).open("/dev/tty") {
                        let _ = t.write_all(LEAVE);
                        let _ = write!(t, "{p}\r\n");
                    }
                }));
                Ok(Host { tty, modes, stderr })
            }
        }

        pub fn listen(&self) -> Result<Receiver<Input>, String> {
            let (tx, rx) = channel();
            let mut tty = self.tty.try_clone().map_err(|e| e.to_string())?;
            std::thread::spawn(move || {
                let (mut bytes, mut buf) = ([0u8; 4096], vec![]);
                while let Ok(n @ 1..) = tty.read(&mut bytes) {
                    buf.extend_from_slice(&bytes[..n]);
                    if split(&mut buf).into_iter().any(|i| tx.send(i).is_err()) {
                        return;
                    }
                }
            });
            Ok(rx)
        }

        pub fn write(&mut self, b: &[u8]) -> Result<(), String> {
            self.tty.write_all(b).map_err(|e| e.to_string())
        }

        /// The tab is gone, or somebody asked us to go.
        pub fn closed(&self) -> bool {
            CLOSED.load(Ordering::Relaxed)
        }

        fn window(&self) -> libc::winsize {
            unsafe {
                let mut w: libc::winsize = std::mem::zeroed();
                libc::ioctl(self.tty.as_raw_fd(), libc::TIOCGWINSZ, &mut w);
                w
            }
        }

        /// Pixels per character, from terminals that tell the kernel. Zooming changes it.
        pub fn cell(&self) -> Option<(u32, u32)> {
            let w = self.window();
            let per = |px: u16, n: u16| (px as u32).checked_div(n as u32).filter(|c| *c > 0);
            Some((per(w.ws_xpixel, w.ws_col)?, per(w.ws_ypixel, w.ws_row)?))
        }

        /// Columns and rows.
        pub fn size(&self) -> (u32, u32) {
            let w = self.window();
            (w.ws_col.max(1) as u32, w.ws_row.max(1) as u32)
        }
    }

    impl Drop for Host {
        fn drop(&mut self) {
            let _ = self.write(LEAVE);
            unsafe {
                libc::tcsetattr(self.tty.as_raw_fd(), libc::TCSANOW, &self.modes);
                if self.stderr >= 0 {
                    libc::dup2(self.stderr, 2);
                    libc::close(self.stderr);
                }
            }
        }
    }
}

mod host {
    use super::{mouse, position, tty::Host, Encoder, Input, Left, ENTER};
    use crate::gpu::{Gpu, Offscreen, QUALITY};
    use crate::kitty;
    use crate::sim::Action;
    use crate::{default_quality, fps_joke, grid, judge, Core, Opts, Ui};
    use std::fs::File;
    use std::io::Write;
    use std::sync::mpsc::Receiver;
    use std::time::{Duration, Instant};

    /// How the frames get to the terminal.
    enum Picture {
        Sixel(Encoder),
        Kitty(kitty::Encoder),
    }

    /// Wait for a reply ending in `end`, keeping anything typed meanwhile for later.
    fn reply(rx: &Receiver<Input>, end: u8, keys: &mut Vec<Vec<u8>>, patience: Duration) -> Option<Vec<u8>> {
        let until = Instant::now() + patience;
        loop {
            match rx.recv_timeout(until.saturating_duration_since(Instant::now())).ok()? {
                Input::Reply(r) if r.last() == Some(&end) => return Some(r),
                Input::Reply(_) => {}
                Input::Key(k) => keys.push(k),
            }
        }
    }

    /// Terminals disagree on which way round mode 80 goes. In the wrong one the cursor follows the
    /// picture, and a full screen of it scrolls away. So send a small picture and see what happens.
    /// Returns the rows to leave empty at the bottom.
    fn hold_still(host: &mut Host, rx: &Receiver<Input>, keys: &mut Vec<Vec<u8>>) -> Result<u32, String> {
        // Any row left empty should at least be black.
        host.write(b"\x1b[40m\x1b[2J")?;
        for mode in ["\x1b[?80h", "\x1b[?80l"] {
            // One transparent column, 60 pixels tall.
            host.write(format!("{mode}\x1b[H\x1bP7;1q\"1;1;1;60{}\x1b\\\x1b[6n", "?-".repeat(10)).as_bytes())?;
            let until = Instant::now() + Duration::from_secs(1);
            while let Ok(i) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                match i {
                    Input::Key(k) => match position(&k) {
                        Some((1, 1)) => return Ok(0),
                        Some(_) => break,
                        None => keys.push(k),
                    },
                    Input::Reply(_) => {}
                }
            }
        }
        Ok(1)
    }

    fn numbers(reply: &[u8]) -> Vec<u32> {
        reply.split(|b| !b.is_ascii_digit()).filter_map(|n| std::str::from_utf8(n).ok()?.parse().ok()).collect()
    }

    fn press(core: &mut Core, mut k: Vec<u8>, size: (u32, u32)) {
        if k.starts_with(b"\x1b[<") {
            if let Some(m) = mouse(&k, size) {
                core.point(m.at);
                if m.wheel != 0 {
                    core.wheel(m.wheel);
                    return core.mouse_moved();
                }
                if m.right {
                    return core.right_click();
                }
                match m.left {
                    Left::Pressed => core.mouse_down(),
                    Left::Held => core.mouse_moved(),
                    // The button can come up outside the window, where nobody tells us.
                    Left::Up => {
                        core.mouse_moved();
                        core.mouse_up();
                    }
                }
            }
            return;
        }
        if let ([c], true) = (&k[..], core.sim.is_open(crate::sim::Panel::Menu)) {
            if let Some(a) = core.sim.menu_letter(c.to_ascii_uppercase() as char) {
                return core.act(a);
            }
        }
        // Ctrl+Shift+C arrives as a plain Ctrl+C. With text selected, take either to mean copy, and
        // let go of the text so that the next one interrupts as usual.
        if k == b"\x03" && core.copy_selected() {
            return;
        }
        let ui = match &k[..] {
            // Ctrl+Shift+Space belongs to Windows Terminal, and the rest of Ctrl+Shift does not
            // survive the trip as plain escape codes. So: F1 for the menu, F2 instead of X.
            b"\x1bOP" => return core.act(Action::Menu),
            // Konsole and friends keep F1 for their manuals.
            b"\x1b[24~" if cfg!(unix) => return core.act(Action::Menu),
            b"\x1bOQ" => return core.act(Action::Dismiss),
            b"\x1b[A" => Ui::Up,
            b"\x1b[B" => Ui::Down,
            b"\x1b[C" => Ui::Right,
            b"\x1b[D" => Ui::Left,
            b"\r" => Ui::Enter,
            b"\x1b" => Ui::Esc,
            _ => Ui::Other,
        };
        if core.term.parser.screen().application_cursor() && matches!(k[..], [0x1b, b'[', b'A'..=b'D' | b'F' | b'H']) {
            k[1] = b'O';
        }
        core.press(ui, &k);
    }

    pub fn run(o: Opts) -> Result<(), String> {
        let mut host = Host::open()?;
        let rx = host.listen()?;
        let mut keys = vec![];
        let probe = o.kitty.then(kitty::Probe::new);
        let question = probe.as_ref().map_or(String::new(), |p| p.question());
        host.write(format!("{question}\x1b[16t\x1b[c").as_bytes())?;
        // The other answers, if there are any, come before the attributes.
        let (mut cell, mut sixel, mut support) = ((10, 20), false, kitty::Support::default());
        let until = Instant::now() + Duration::from_secs(2);
        while let Ok(i) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
            match i {
                Input::Key(k) => keys.push(k),
                Input::Reply(r) if r.starts_with(b"\x1b_G") => support.hear(&r),
                Input::Reply(r) if r.ends_with(b"t") => {
                    if let [6, h, w] = numbers(&r)[..] {
                        cell = (w.max(1), h.max(1));
                    }
                }
                Input::Reply(r) => {
                    sixel = numbers(&r).iter().skip(1).any(|n| *n == 4);
                    break;
                }
            }
        }
        drop(probe);
        if o.kitty && !support.direct && !support.shared {
            return Err("this terminal cannot show kitty images. Ghostty and kitty can. Others may prefer --sixel.".into());
        }
        if !o.kitty && !sixel {
            let who = if cfg!(windows) { "Windows Terminal 1.22 or newer" } else { "Konsole, foot and WezTerm" };
            let who = format!("{who} can. Ghostty and kitty need --kitty instead");
            return Err(format!("this terminal cannot show sixel images. {who}."));
        }

        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .ok_or("no GPU found. A 5090 would help.")?;
        let mut gpu = pollster::block_on(Gpu::new(&adapter, Offscreen::FORMAT))?;
        let mut log = match std::env::var("TRTX_SIXEL_LOG") {
            Ok(p) => Some(File::create(&p).map_err(|e| format!("{p}: {e}"))?),
            Err(_) => None,
        };
        if let Some(l) = &mut log {
            let _ = writeln!(l, "at_ms,render_ms,encode_ms,write_ms,ack_ms,bytes");
        }

        host.write(ENTER)?;
        let spare = if cfg!(unix) && !o.kitty { hold_still(&mut host, &rx, &mut keys)? } else { 0 };
        // What the picture covers, in characters.
        let area = |host: &Host| {
            let (cols, rows) = host.size();
            (cols, rows.saturating_sub(spare).max(1))
        };
        let mut size = area(&host);
        cell = host.cell().unwrap_or(cell);
        let (mut w, mut h) = (size.0 * cell.0, size.1 * cell.1);
        // Konsole drops the old picture when a new one covers it, instead of drawing on top.
        let whole = ["KONSOLE_VERSION", "TRTX_SIXEL_WHOLE"].iter().any(|v| std::env::var_os(v).is_some());
        let mut core = Core::new(&o, w, h)?;
        if !core.picked {
            core.quality = default_quality(&gpu.info);
        }
        core.sim.in_tab = true;
        core.sim.popup("TTYRANNOSAURUS RTX", [0.2, 1.0, 0.35]);
        let mut screen = Offscreen::new(&gpu, w, h);
        let mut pic = match o.kitty {
            true => Picture::Kitty(kitty::Encoder::new(support)),
            false => Picture::Sixel(Encoder::new(w as usize, h as usize, whole)),
        };

        let start = Instant::now();
        let (mut last, mut fps, mut sent) = (Instant::now(), 30.0f32, 0);
        while !core.term.exited() && !host.closed() {
            let dt = last.elapsed().as_secs_f32();
            last = Instant::now();
            fps += (1.0 / dt.max(1e-3) - fps) * 0.08;
            for i in rx.try_iter() {
                if let Input::Key(k) = i {
                    keys.push(k);
                }
            }
            keys.drain(..).for_each(|k| press(&mut core, k, size));
            let now = (area(&host), host.cell().unwrap_or(cell));
            if now != (size, cell) {
                (size, cell) = now;
                (w, h) = (size.0 * cell.0, size.1 * cell.1);
                let (r, c) = grid(w, h, o.cell, core.lib.cell_w);
                core.resize(r, c, o.cell);
                core.sim.earthquake(0.5);
                screen = Offscreen::new(&gpu, w, h);
                if let Picture::Sixel(enc) = &mut pic {
                    *enc = Encoder::new(w as usize, h as usize, whole);
                }
                host.write(b"\x1b[2J")?;
            }
            let route = match &pic {
                Picture::Sixel(_) => "SIXEL",
                Picture::Kitty(k) => k.route(),
            };
            core.sim.hud = format!("{} {fps:.0} FPS {route} {} KB {}", QUALITY[core.quality].name, sent / 1024, fps_joke(fps));
            core.sim.add_meta_hud();
            core.tick(dt);
            if judge::review(&mut core, &mut gpu, (w, h), dt, fps) {
                (last, fps) = (Instant::now(), 60.0);
            }

            let t0 = Instant::now();
            let inst = core.sim.instances(&mut core.lib);
            let g = core.sim.globals(w, h);
            gpu.render(0, Some(&screen.view), w, h, core.quality, &core.lib, &inst, &core.sim.pictures, g);
            let px = screen.read(&gpu);
            let t1 = Instant::now();
            let frame = match &mut pic {
                Picture::Sixel(enc) => enc.encode(&px),
                Picture::Kitty(k) => k.encode(px, [w, h, size.0, size.1]),
            };
            let t2 = Instant::now();
            if let Some(f) = frame {
                sent = f.len();
                // Synchronized output, so half a frame is never shown. The status request at the end
                // is answered once the frame has been read, which keeps us from queueing up a backlog.
                host.write(&[b"\x1b[?2026h\x1b[H", &f[..], b"\x1b[?2026l\x1b[5n"].concat())?;
                let t3 = Instant::now();
                reply(&rx, b'n', &mut keys, Duration::from_secs(2));
                if let Picture::Kitty(k) = &mut pic {
                    k.done();
                }
                if let Some(l) = &mut log {
                    let ms = |a: Instant, b: Instant| (b - a).as_secs_f32() * 1000.0;
                    let _ = writeln!(l, "{:.0},{:.1},{:.1},{:.1},{:.1},{sent}", ms(start, t0), ms(t0, t1), ms(t1, t2), ms(t2, t3), ms(t3, Instant::now()));
                }
            }
            std::thread::sleep(Duration::from_millis(16).saturating_sub(last.elapsed()));
        }
        if let Picture::Kitty(k) = &pic {
            host.write(k.clear())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Just enough of a sixel decoder to check our own homework.
    fn draw(s: &[u8], w: usize, canvas: &mut [[u32; 3]]) {
        let start = s.iter().position(|b| *b == b'q').unwrap() + 1;
        let body = &s[start..s.len() - 2];
        let (mut pal, mut cur, mut x, mut y, mut rep, mut i) = (vec![[0; 3]; 256], 0, 0, 0, 1, 0);
        while i < body.len() {
            let cmd = body[i];
            i += 1;
            let from = i;
            if matches!(cmd, b'"' | b'#' | b'!') {
                while i < body.len() && (body[i].is_ascii_digit() || body[i] == b';') {
                    i += 1;
                }
            }
            let args: Vec<usize> = std::str::from_utf8(&body[from..i]).unwrap().split(';').filter_map(|n| n.parse().ok()).collect();
            match cmd {
                b'"' => assert_eq!(args[2], w),
                b'#' => {
                    cur = args[0];
                    if let [_, 2, r, g, b] = args[..] {
                        pal[cur] = [r as u32, g as u32, b as u32];
                    }
                }
                b'!' => rep = args[0],
                b'$' => x = 0,
                b'-' => (x, y) = (0, y + 6),
                63..=126 => {
                    for _ in 0..std::mem::replace(&mut rep, 1) {
                        for bit in (0..6).filter(|b| (cmd - 63) >> b & 1 == 1) {
                            canvas[(y + bit) * w + x] = pal[cur];
                        }
                        x += 1;
                    }
                }
                _ => panic!("unexpected byte {cmd}"),
            }
        }
    }

    fn close(canvas: &[[u32; 3]], rgba: &[u8], limit: i32) {
        for (i, (c, p)) in canvas.iter().zip(rgba.chunks(4)).enumerate() {
            for a in 0..3 {
                let (got, want) = (c[a] as i32 * 255 / 100, p[a] as i32);
                assert!((got - want).abs() <= limit, "pixel {i}: got {got}, want {want}");
            }
        }
    }

    #[test]
    fn frames_survive_the_trip() {
        // Height is deliberately not a multiple of six.
        let (w, h) = (64, 40);
        let mut img: Vec<u8> = (0..w * h).flat_map(|i| [(i % w * 4) as u8, (i / w * 6) as u8, 40, 255]).collect();
        let mut canvas = vec![[999; 3]; w * h];
        let mut e = Encoder::new(w, h, false);
        draw(&e.encode(&img).unwrap(), w, &mut canvas);
        close(&canvas, &img, 24);
        assert!(e.encode(&img).is_none(), "an unchanged frame must cost nothing");
        // A small change is drawn over the old frame and leaves the rest alone.
        img[(20 * w + 10) * 4..][..3].copy_from_slice(&[255, 255, 255]);
        let patch = e.encode(&img).unwrap();
        assert!(patch.len() < 100, "{} bytes for one pixel", patch.len());
        draw(&patch, w, &mut canvas);
        close(&canvas, &img, 24);
        // Unless the host forgets the old frame, and needs all of it every time.
        let mut e = Encoder::new(w, h, true);
        e.encode(&img).unwrap();
        assert!(e.encode(&img).is_none());
        img[0] = 255;
        let mut canvas = vec![[999; 3]; w * h];
        draw(&e.encode(&img).unwrap(), w, &mut canvas);
        close(&canvas, &img, 24);
    }

    #[test]
    fn mouse_reports_are_decoded() {
        let at = [0.95, 0.5];
        let read = |s: &str| mouse(s.as_bytes(), (10, 5));
        assert_eq!(read("\x1b[<0;10;3M"), Some(Mouse { at, left: Left::Pressed, right: false, wheel: 0 }));
        assert_eq!(read("\x1b[<32;10;3M"), Some(Mouse { at, left: Left::Held, right: false, wheel: 0 }));
        assert_eq!(read("\x1b[<2;10;3M"), Some(Mouse { at, left: Left::Up, right: true, wheel: 0 }));
        assert_eq!(read("\x1b[<16;10;3M"), Some(Mouse { at, left: Left::Pressed, right: false, wheel: 0 }), "ctrl held");
        for quiet in ["\x1b[<0;10;3m", "\x1b[<35;10;3M", "\x1b[<2;10;3m", "\x1b[<34;10;3M"] {
            assert_eq!(read(quiet), Some(Mouse { at, left: Left::Up, right: false, wheel: 0 }), "{quiet:?}");
        }
        assert_eq!(read("\x1b[<64;10;3M").unwrap().wheel, 3);
        assert_eq!(read("\x1b[<65;10;3M").unwrap().wheel, -3);
        assert_eq!(read("\x1b[<0;10M"), None);
    }

    #[test]
    fn input_is_split_into_keys() {
        let key = |b: &[u8]| Input::Key(b.to_vec());
        let mut b = "a\r\x1b[A\x1b[0né\x1b[1;5".as_bytes().to_vec();
        let got = split(&mut b);
        assert_eq!(got, [key(b"a"), key(b"\r"), key(b"\x1b[A"), Input::Reply(b"\x1b[0n".to_vec()), key("é".as_bytes())]);
        b.push(b'C');
        assert_eq!(split(&mut b), [key(b"\x1b[1;5C")]);
        assert_eq!(split(&mut b"\x1b".to_vec()), [key(b"\x1b")]);
        // Half a character waits for the other half.
        let mut b = vec![b'a', 0xc3];
        assert_eq!(split(&mut b), [key(b"a")]);
        b.push(0xa9);
        assert_eq!(split(&mut b), [key("é".as_bytes())]);
        // Kitty's answers are not typing, but Alt+_ is.
        let mut b = b"\x1b_Gi=31;OK\x1b\\a\x1b_\x1b_Gi=3".to_vec();
        assert_eq!(split(&mut b), [Input::Reply(b"\x1b_Gi=31;OK\x1b\\".to_vec()), key(b"a"), key(b"\x1b_")]);
        assert_eq!(b, b"\x1b_Gi=3");
        assert_eq!(split(&mut b"\x1b_Go".to_vec()), [key(b"\x1b_"), key(b"G"), key(b"o")]);
        assert_eq!(position(b"\x1b[12;5R"), Some((12, 5)));
        assert_eq!(position(b"\x1b[A"), None);
    }
}
