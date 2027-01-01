//! The boring part that makes it an actual terminal.
use crate::pictures::{Piece, Pictures, Shown, Splitter};
use crate::pty::Pty;
use web_time::{Duration, Instant};

#[derive(Default)]
pub struct Bells(pub u32);
impl vt100::Callbacks for Bells {
    fn audible_bell(&mut self, _: &mut vt100::Screen) {
        self.0 += 1;
    }
}

/// Writes out "the last letter again, n times" (ESC [ n b) in full, because vt100 ignores it. We claim to be an
/// xterm, which knows it, so full-screen programs draw their lines that way.
#[derive(Default)]
struct Repeats {
    /// The last letter printed, which can be several bytes.
    last: Vec<u8>,
    /// An escape code that has not ended yet.
    code: Vec<u8>,
}

impl Repeats {
    fn expand(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(bytes.len());
        for &b in bytes {
            if b == 0x1b {
                out.append(&mut self.code);
                self.code.push(b);
            } else if self.code.is_empty() {
                out.push(b);
                match b {
                    0x80..=0xbf if self.last.len() < 4 => self.last.push(b),
                    0x20..=0x7e | 0xc0.. => self.last = vec![b],
                    _ => {}
                }
            } else {
                self.code.push(b);
                let inside = if self.code.len() == 2 { b == b'[' } else { (0x20..0x40).contains(&b) && self.code.len() < 64 };
                if inside {
                    continue;
                }
                let n = self.code[2..].strip_suffix(b"b").and_then(|n| std::str::from_utf8(n).ok());
                match n.and_then(|n| if n.is_empty() { Some(1) } else { n.parse::<u16>().ok() }) {
                    Some(n) => out.extend(self.last.repeat(n.clamp(1, 2000) as usize)),
                    None => out.extend(&self.code),
                }
                self.code.clear();
            }
        }
        out
    }
}

pub struct Term {
    pub parser: vt100::Parser<Bells>,
    pty: Pty,
    repeats: Repeats,
    splitter: Splitter,
    pictures: Pictures,
    /// Width and height of a character in pixels.
    cell: (u32, u32),
    /// Tail of the previous chunk, so split queries are still recognised.
    tail: Vec<u8>,
    pub rows: u16,
    pub cols: u16,
    last_output: Instant,
    /// Set after a resize until the screen has been re-read from the console.
    resized: Option<Instant>,
    /// Output that showed up while the console was being re-read.
    pending: Option<Vec<u8>>,
}

impl Term {
    pub fn spawn(shell: &[String], rows: u16, cols: u16, cell: (u32, u32)) -> Result<Self, String> {
        Ok(Term {
            pty: Pty::spawn(shell, rows, cols, cell)?,
            parser: vt100::Parser::new_with_callbacks(rows, cols, 5000, Bells::default()),
            repeats: Repeats::default(),
            splitter: Splitter::default(),
            pictures: Pictures::default(),
            cell,
            tail: vec![],
            rows,
            cols,
            last_output: Instant::now(),
            resized: None,
            pending: None,
        })
    }

    pub fn write(&mut self, b: &[u8]) {
        self.pty.write(b);
    }

    /// Put text on the screen, and answer any questions in it.
    fn print(&mut self, text: &[u8]) {
        let old = self.tail.len();
        self.tail.extend_from_slice(text);
        let full = self.repeats.expand(text);
        self.parser.process(&full);
        // ConPTY refuses to start until somebody answers its cursor position query.
        let asked = |q: &[u8], t: &[u8]| t.windows(q.len()).enumerate().any(|(i, w)| w == q && i + q.len() > old);
        if asked(b"\x1b[6n", &self.tail) {
            let (r, c) = self.parser.screen().cursor_position();
            let reply = format!("\x1b[{};{}R", r + 1, c + 1);
            self.write(reply.as_bytes());
        }
        // Sizes in pixels, of everything and of a character, for programs with pictures.
        let (w, h) = self.cell;
        if asked(b"\x1b[14t", &self.tail) {
            let reply = format!("\x1b[4;{};{}t", h * self.rows as u32, w * self.cols as u32);
            self.write(reply.as_bytes());
        }
        if asked(b"\x1b[16t", &self.tail) {
            self.write(format!("\x1b[6;{h};{w}t").as_bytes());
        }
        // "Are you done?" Our own --kitty and --sixel wait for this after every frame.
        if asked(b"\x1b[5n", &self.tail) {
            self.write(b"\x1b[0n");
        }
        if asked(b"\x1b[c", &self.tail) || asked(b"\x1b[0c", &self.tail) {
            self.write(b"\x1b[?62;22c");
        }
        let keep = self.tail.len().saturating_sub(4);
        self.tail.drain(..keep);
    }

    /// Drain pending output. Returns true if anything arrived.
    pub fn pump(&mut self) -> bool {
        let mut any = false;
        // Bounded so `yes` cannot freeze the dinosaur.
        for _ in 0..64 {
            let Some(chunk) = self.pending.take().or_else(|| self.pty.read()) else { break };
            any = true;
            self.last_output = Instant::now();
            // In order, as programs find out what we can do by what gets answered first.
            for piece in self.splitter.split(&chunk) {
                match piece {
                    Piece::Text(t) => self.print(&t),
                    Piece::Command(c) => {
                        if let Some(reply) = self.pictures.command(&c, &mut self.parser, self.cell) {
                            self.write(&reply);
                        }
                    }
                }
            }
        }
        // Once both the window drag and the output have gone quiet, trust the console.
        let quiet = Duration::from_millis(120);
        if self.resized.is_some_and(|t| t.elapsed() > quiet) && self.last_output.elapsed() > quiet {
            if cfg!(target_arch = "wasm32") || self.parser.screen().alternate_screen() {
                self.resized = None;
            } else {
                let paint = self.pty.snapshot();
                // Anything printed meanwhile may be in the snapshot and in the pipe. Applying both
                // would duplicate it, so give the pipe a moment to catch up and retry if it moved.
                std::thread::sleep(Duration::from_millis(30));
                self.pending = self.pty.read();
                if self.pending.is_none() {
                    self.resized = None;
                    if let Some(p) = paint {
                        self.parser.process(&p);
                        any = true;
                    }
                }
            }
        }
        any
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        if (rows, cols) != (self.rows, self.cols) {
            // vt100 drops rows off the bottom when shrinking; push the top into scrollback instead.
            let over = (self.parser.screen().cursor_position().0 + 1).saturating_sub(rows);
            if over > 0 && !self.parser.screen().alternate_screen() {
                let bump = format!("\x1b[{};1H{}", self.rows, "\n".repeat(over as usize));
                self.parser.process(bump.as_bytes());
            }
            self.resized = Some(Instant::now());
            (self.rows, self.cols) = (rows, cols);
            self.parser.screen_mut().set_size(rows, cols);
            self.pty.resize(rows, cols, self.cell);
        }
    }

    /// The pictures on the screen, or in the part that is scrolled to.
    pub fn shown(&self) -> Vec<Shown> {
        self.pictures.shown(self.parser.screen())
    }

    pub fn set_cell(&mut self, cell: (u32, u32)) {
        if cell != self.cell {
            self.cell = cell;
            self.pty.resize(self.rows, self.cols, cell);
        }
    }

    pub fn exited(&mut self) -> bool {
        self.pty.exited()
    }
}

#[cfg(test)]
mod tests {
    use super::Repeats;

    #[test]
    fn repeats_are_written_out() {
        let all = |parts: &[&str]| {
            let mut r = Repeats::default();
            String::from_utf8(parts.iter().flat_map(|p| r.expand(p.as_bytes())).collect()).unwrap()
        };
        assert_eq!(all(&["/M\x1b[4b\\"]), "/MMMMM\\");
        assert_eq!(all(&["─\x1b[2b|\x1b[b"]), "───||");
        // Colours in between do not count as letters, and codes can arrive in pieces.
        assert_eq!(all(&["=\x1b[1;3", "1m\x1b", "[2", "b"]), "=\x1b[1;31m==");
        let plain = "\x1b]0;title\x07a\x1b[?25l\x1b[2;5Hb\x1b(B\x1bM\r\n";
        assert_eq!(all(&[plain]), plain);
    }
}
