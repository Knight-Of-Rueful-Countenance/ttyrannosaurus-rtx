//! The other end of the terminal: a real shell on a PC, or whatever the web page plugged in.
#[cfg(not(target_arch = "wasm32"))]
pub use native::Pty;
#[cfg(target_arch = "wasm32")]
pub use crate::web::Pty;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
    use std::io::{Read, Write};
    use std::sync::mpsc::{channel, Receiver};

    pub struct Pty {
        master: Box<dyn MasterPty + Send>,
        writer: Box<dyn Write + Send>,
        child: Box<dyn Child + Send + Sync>,
        rx: Receiver<Vec<u8>>,
    }

    /// `cell` is the width and height of a character in pixels.
    fn size(rows: u16, cols: u16, cell: (u32, u32)) -> PtySize {
        let px = |n: u16, each: u32| (n as u32 * each).min(u16::MAX as u32) as u16;
        PtySize { rows, cols, pixel_width: px(cols, cell.0), pixel_height: px(rows, cell.1) }
    }

    impl Pty {
        pub fn spawn(shell: &[String], rows: u16, cols: u16, cell: (u32, u32)) -> Result<Self, String> {
            let pair = native_pty_system().openpty(size(rows, cols, cell)).map_err(|e| e.to_string())?;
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
            Ok(Pty { master: pair.master, writer, child, rx })
        }

        pub fn write(&mut self, b: &[u8]) {
            let _ = self.writer.write_all(b);
            let _ = self.writer.flush();
        }

        pub fn read(&mut self) -> Option<Vec<u8>> {
            self.rx.try_recv().ok()
        }

        pub fn resize(&mut self, rows: u16, cols: u16, cell: (u32, u32)) {
            let _ = self.master.resize(size(rows, cols, cell));
        }

        /// The console's own idea of what is on the screen, where it has one.
        pub fn snapshot(&self) -> Option<Vec<u8>> {
            self.child.process_id().and_then(crate::resync::snapshot)
        }

        pub fn exited(&mut self) -> bool {
            matches!(self.child.try_wait(), Ok(Some(_)))
        }
    }

    impl Drop for Pty {
        fn drop(&mut self) {
            let _ = self.child.kill();
        }
    }
}
