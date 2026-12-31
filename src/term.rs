//! The boring part that makes it an actual terminal.
use crate::pty::Pty;
use web_time::{Duration, Instant};

#[derive(Default)]
pub struct Bells(pub u32);
impl vt100::Callbacks for Bells {
    fn audible_bell(&mut self, _: &mut vt100::Screen) {
        self.0 += 1;
    }
}

pub struct Term {
    pub parser: vt100::Parser<Bells>,
    pty: Pty,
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
    pub fn spawn(shell: &[String], rows: u16, cols: u16) -> Result<Self, String> {
        Ok(Term {
            pty: Pty::spawn(shell, rows, cols)?,
            parser: vt100::Parser::new_with_callbacks(rows, cols, 5000, Bells::default()),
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

    /// Drain pending output. Returns true if anything arrived.
    pub fn pump(&mut self) -> bool {
        let mut any = false;
        // Bounded so `yes` cannot freeze the dinosaur.
        for _ in 0..64 {
            let Some(chunk) = self.pending.take().or_else(|| self.pty.read()) else { break };
            any = true;
            self.last_output = Instant::now();
            let old = self.tail.len();
            self.tail.extend_from_slice(&chunk);
            self.parser.process(&chunk);
            // ConPTY refuses to start until somebody answers its cursor position query.
            let asked = |q: &[u8], t: &[u8]| t.windows(q.len()).enumerate().any(|(i, w)| w == q && i + q.len() > old);
            if asked(b"\x1b[6n", &self.tail) {
                let (r, c) = self.parser.screen().cursor_position();
                let reply = format!("\x1b[{};{}R", r + 1, c + 1);
                self.write(reply.as_bytes());
            }
            if asked(b"\x1b[c", &self.tail) || asked(b"\x1b[0c", &self.tail) {
                self.write(b"\x1b[?62;22c");
            }
            let keep = self.tail.len().saturating_sub(4);
            self.tail.drain(..keep);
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
            self.pty.resize(rows, cols);
        }
    }

    pub fn exited(&mut self) -> bool {
        self.pty.exited()
    }
}
