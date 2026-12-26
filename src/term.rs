//! The boring part that makes it an actual terminal.
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::io::{Read, Write};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Bells(pub u32);
impl vt100::Callbacks for Bells {
    fn audible_bell(&mut self, _: &mut vt100::Screen) {
        self.0 += 1;
    }
}

pub struct Term {
    pub parser: vt100::Parser<Bells>,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
    rx: Receiver<Vec<u8>>,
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

fn size(rows: u16, cols: u16) -> PtySize {
    PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }
}

impl Term {
    pub fn spawn(shell: &[String], rows: u16, cols: u16) -> Result<Self, String> {
        let pair = native_pty_system().openpty(size(rows, cols)).map_err(|e| e.to_string())?;
        let mut cmd = if shell.is_empty() {
            if cfg!(windows) {
                let mut c = CommandBuilder::new("powershell.exe");
                c.arg("-NoLogo");
                c
            } else {
                CommandBuilder::new_default_prog()
            }
        } else {
            let mut c = CommandBuilder::new(&shell[0]);
            c.args(&shell[1..]);
            c
        };
        if let Ok(d) = std::env::current_dir() {
            cmd.cwd(d);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "TTYrannosaurusRTX");
        let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let mut buf = [0u8; 65536];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        Ok(Term {
            parser: vt100::Parser::new_with_callbacks(rows, cols, 5000, Bells::default()),
            master: pair.master,
            writer,
            child,
            rx,
            tail: vec![],
            rows,
            cols,
            last_output: Instant::now(),
            resized: None,
            pending: None,
        })
    }

    pub fn write(&mut self, b: &[u8]) {
        let _ = self.writer.write_all(b);
        let _ = self.writer.flush();
    }

    /// Drain pending output. Returns true if anything arrived.
    pub fn pump(&mut self) -> bool {
        let mut any = false;
        // Bounded so `yes` cannot freeze the dinosaur.
        for _ in 0..64 {
            let Some(chunk) = self.pending.take().or_else(|| self.rx.try_recv().ok()) else { break };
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
            if self.parser.screen().alternate_screen() {
                self.resized = None;
            } else {
                let paint = self.child.process_id().and_then(crate::resync::snapshot);
                // Anything printed meanwhile may be in the snapshot and in the pipe. Applying both
                // would duplicate it, so give the pipe a moment to catch up and retry if it moved.
                std::thread::sleep(Duration::from_millis(30));
                self.pending = self.rx.try_recv().ok();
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
            let _ = self.master.resize(size(rows, cols));
        }
    }

    pub fn exited(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(Some(_)))
    }
}

impl Drop for Term {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}
