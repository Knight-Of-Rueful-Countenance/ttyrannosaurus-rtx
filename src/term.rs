//! The boring part that makes it an actual terminal.
use crate::pictures::{Piece, Pictures, Shown, Splitter};
use crate::nest::DEEPEST;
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

/// Where the output comes from and the keys go.
enum Line {
    Shell(Pty, Splitter),
    /// The terminal that we are in, which passes things on: what it has for us, and what we have for it.
    Outer { inbox: Vec<Piece>, keys: Vec<u8>, size: Option<(u16, u16, (u32, u32))> },
}

pub struct Term {
    pub parser: vt100::Parser<Bells>,
    line: Line,
    /// How many of us are around this one, and how many are open further in.
    pub level: usize,
    below: usize,
    /// Goes up whenever another one opens, and the output that is waiting for it.
    pub visit: u32,
    feed: Vec<Piece>,
    /// Programs may open smaller ones of us.
    nests: bool,
    repeats: Repeats,
    pictures: Pictures,
    /// Sixels go in the corner, and the cursor stays where it is.
    fixed: bool,
    /// Width and height of a character in pixels.
    cell: (u32, u32),
    /// Tail of the previous chunk, so split queries are still recognised.
    tail: Vec<u8>,
    pub rows: u16,
    pub cols: u16,
    last_output: Instant,
    /// Set after a resize until the screen has been re-read from the console.
    resized: Option<Instant>,
    /// The console asked where the cursor is, and we do not know until then.
    owed: bool,
    /// Output that showed up while the console was being re-read.
    pending: Option<Vec<u8>>,
}

impl Term {
    pub fn spawn(shell: &[String], rows: u16, cols: u16, cell: (u32, u32)) -> Result<Self, String> {
        Ok(Self::new(Line::Shell(Pty::spawn(shell, rows, cols, cell)?, Splitter::default()), 0, rows, cols, cell))
    }

    /// One inside another.
    pub fn inside(level: usize, rows: u16, cols: u16, cell: (u32, u32)) -> Self {
        let line = Line::Outer { inbox: vec![], keys: vec![], size: Some((rows, cols, cell)) };
        Term { nests: true, ..Self::new(line, level, rows, cols, cell) }
    }

    fn new(line: Line, level: usize, rows: u16, cols: u16, cell: (u32, u32)) -> Self {
        Term {
            line,
            level,
            below: 0,
            visit: 0,
            feed: vec![],
            // On a PC, `trtx --kitty` does this, and does it properly.
            nests: cfg!(target_arch = "wasm32"),
            parser: vt100::Parser::new_with_callbacks(rows, cols, 5000, Bells::default()),
            repeats: Repeats::default(),
            pictures: Pictures::default(),
            fixed: false,
            cell,
            tail: vec![],
            rows,
            cols,
            last_output: Instant::now(),
            resized: None,
            owed: false,
            pending: None,
        }
    }

    pub fn allow_nests(&mut self) {
        self.nests = true;
    }

    pub fn write(&mut self, b: &[u8]) {
        match &mut self.line {
            Line::Shell(pty, _) => pty.write(b),
            Line::Outer { keys, .. } => keys.extend_from_slice(b),
        }
    }

    /// Tell programs how big the screen is, unless they are in a smaller one.
    fn fit(&mut self) {
        if self.nested() {
            return;
        }
        match &mut self.line {
            Line::Shell(pty, _) => pty.resize(self.rows, self.cols, self.cell),
            Line::Outer { size, .. } => *size = Some((self.rows, self.cols, self.cell)),
        }
    }

    /// Whether the screen belongs to a smaller one of us.
    pub fn nested(&self) -> bool {
        self.below > 0 && self.level < DEEPEST
    }

    pub fn take_feed(&mut self) -> Vec<Piece> {
        std::mem::take(&mut self.feed)
    }

    pub fn feed(&mut self, pieces: Vec<Piece>) {
        if let Line::Outer { inbox, .. } = &mut self.line {
            inbox.extend(pieces);
        }
    }

    /// Pass on what the one inside us has to say to the shell.
    pub fn relay(&mut self, inner: &mut Term) {
        let Line::Outer { keys, size, .. } = &mut inner.line else { return };
        let (keys, size) = (std::mem::take(keys), size.take());
        if !keys.is_empty() {
            self.write(&keys);
        }
        if let Some((r, c, cell)) = size {
            match &mut self.line {
                Line::Shell(pty, _) => pty.resize(r, c, cell),
                Line::Outer { size, .. } => *size = Some((r, c, cell)),
            }
        }
    }

    /// Width and height of a character in pixels.
    pub fn cell(&self) -> (u32, u32) {
        self.cell
    }

    pub fn pixels(&self) -> (u32, u32) {
        (self.cell.0 * self.cols as u32, self.cell.1 * self.rows as u32)
    }

    /// Returns what is for us, if anything.
    fn sort(&mut self, p: Piece) -> Option<Piece> {
        let was = self.nested();
        match p {
            Piece::Open | Piece::Close | Piece::Home if !self.nests => return None,
            Piece::Open => self.below += 1,
            Piece::Close => self.below = self.below.saturating_sub(1),
            Piece::Home => self.below = 0,
            _ if !was => return Some(p),
            _ => {}
        }
        match (was, self.nested()) {
            (false, true) => {
                self.visit += 1;
                self.feed.clear();
                // Like any program that wants the whole screen.
                self.parser.process(b"\x1b[?1049h\x1b[?25l\x1b[2J");
            }
            (true, false) => {
                self.feed.clear();
                self.parser.process(b"\x1b[?25h\x1b[?1049l");
                self.fit();
            }
            (true, true) => self.feed.push(p),
            (false, false) => {}
        }
        None
    }

    fn say_where(&mut self) {
        let (r, c) = self.parser.screen().cursor_position();
        self.write(format!("\x1b[{};{}R", r + 1, c + 1).as_bytes());
    }

    /// Width and height of a character, in the pixels that pictures are measured in. The console of Windows moves the
    /// cursor past a picture as if a row were 20 high, like on a VT340, and we have to end up in the same place.
    fn dots(&self) -> (u32, u32) {
        let (w, h) = self.cell;
        if cfg!(windows) { ((w * 20 / h.max(1)).max(1), 20) } else { (w, h) }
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
            // The newer one also asks after a resize, and takes our word for it.
            if cfg!(windows) && self.resized.is_some() {
                self.owed = true;
            } else {
                self.say_where();
            }
        }
        // Sizes in pixels, of everything and of a character, for programs with pictures.
        let (w, h) = self.dots();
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
            // 4 is sixel.
            self.write(b"\x1b[?62;4;22c");
        }
        // How many colours, and how big a picture can be, now and at most.
        if asked(b"\x1b[?1;1;0S", &self.tail) || asked(b"\x1b[?1;4;0S", &self.tail) {
            self.write(b"\x1b[?1;0;1024S");
        }
        if asked(b"\x1b[?2;1;0S", &self.tail) || asked(b"\x1b[?2;4;0S", &self.tail) {
            let (w, h) = (w * self.cols as u32, h * self.rows as u32);
            self.write(format!("\x1b[?2;0;{w};{h}S").as_bytes());
        }
        for w in self.tail.windows(6).skip((old + 1).saturating_sub(6)) {
            self.fixed = match w {
                b"\x1b[?80h" => true,
                b"\x1b[?80l" => false,
                _ => self.fixed,
            };
        }
        let keep = self.tail.len().saturating_sub(9);
        self.tail.drain(..keep);
    }

    /// Drain pending output. Returns true if anything arrived.
    pub fn pump(&mut self) -> bool {
        let mut any = false;
        // Bounded so `yes` cannot freeze the dinosaur.
        for _ in 0..64 {
            let pieces = match &mut self.line {
                Line::Shell(pty, splitter) => {
                    let Some(chunk) = self.pending.take().or_else(|| pty.read()) else { break };
                    splitter.split(&chunk)
                }
                Line::Outer { inbox, .. } if inbox.is_empty() => break,
                Line::Outer { inbox, .. } => std::mem::take(inbox),
            };
            any = true;
            self.last_output = Instant::now();
            let dots = self.dots();
            // In order, as programs find out what we can do by what gets answered first.
            for piece in pieces {
                let Some(piece) = self.sort(piece) else { continue };
                match piece {
                    Piece::Text(t) => self.print(&t),
                    Piece::Command(c) => {
                        if let Some(reply) = self.pictures.command(&c, &mut self.parser, dots) {
                            self.write(&reply);
                        }
                    }
                    Piece::Sixel(s) => self.pictures.sixel(&s, &mut self.parser, dots, self.fixed),
                    Piece::Open | Piece::Close | Piece::Home => {}
                }
            }
        }
        // Once both the window drag and the output have gone quiet, trust the console.
        let quiet = Duration::from_millis(120);
        if self.resized.is_some_and(|t| t.elapsed() > quiet) && self.last_output.elapsed() > quiet {
            let alt = self.parser.screen().alternate_screen();
            let Line::Shell(pty, _) = &mut self.line else {
                self.resized = None;
                return any;
            };
            if cfg!(target_arch = "wasm32") || alt {
                self.resized = None;
            } else {
                let paint = pty.snapshot();
                // Anything printed meanwhile may be in the snapshot and in the pipe. Applying both
                // would duplicate it, so give the pipe a moment to catch up and retry if it moved.
                std::thread::sleep(Duration::from_millis(30));
                self.pending = pty.read();
                if self.pending.is_none() {
                    self.resized = None;
                    if let Some(p) = paint {
                        // The console has never heard of pictures.
                        let hung = self.pictures.hung(self.parser.screen());
                        self.parser.process(&p);
                        self.pictures.rehang(&hung, &mut self.parser);
                        any = true;
                    }
                }
            }
        }
        if self.resized.is_none() && std::mem::take(&mut self.owed) {
            self.say_where();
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
            self.fit();
        }
    }

    /// The pictures on the screen, or in the part that is scrolled to.
    pub fn shown(&self) -> Vec<Shown> {
        if self.nested() {
            return vec![Shown::inner(self.rows, self.cols)];
        }
        self.pictures.shown(self.parser.screen())
    }

    pub fn set_cell(&mut self, cell: (u32, u32)) {
        if cell != self.cell {
            self.cell = cell;
            self.fit();
        }
    }

    pub fn exited(&mut self) -> bool {
        match &mut self.line {
            Line::Shell(pty, _) => pty.exited(),
            Line::Outer { .. } => false,
        }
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
