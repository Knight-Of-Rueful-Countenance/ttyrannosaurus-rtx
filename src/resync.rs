//! ConPTY rewraps lines on resize but never tells the terminal what the result looks like.
//! So a short-lived copy of ourselves attaches to the shell's console, reads the real
//! screen, and prints it back as escape codes. (It has to be another process: a process
//! can only be attached to one console at a time.)

/// Ask for a repaint of the console that `pid` lives in.
#[cfg(windows)]
pub fn snapshot(pid: u32) -> Option<Vec<u8>> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new(std::env::current_exe().ok()?)
        .args(["--dump-console", &pid.to_string()])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    (out.status.success() && !out.stdout.is_empty()).then_some(out.stdout)
}

#[cfg(not(windows))]
pub fn snapshot(_: u32) -> Option<Vec<u8>> {
    None // Unix shells redraw on SIGWINCH like civilised software.
}

#[cfg(windows)]
pub fn dump(pid: u32) -> Result<(), String> {
    use std::io::Write;
    use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows_sys::Win32::System::Console::*;

    // Grab the pipe before swapping consoles.
    let mut stdout = std::io::stdout();
    let name: Vec<u16> = "CONOUT$\0".encode_utf16().collect();
    let (info, cells) = unsafe {
        FreeConsole();
        if AttachConsole(pid) == 0 {
            return Err("cannot attach to console".into());
        }
        let h = CreateFileW(
            name.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
        if h == INVALID_HANDLE_VALUE || GetConsoleScreenBufferInfo(h, &mut info) == 0 {
            return Err("cannot read console".into());
        }
        let size = COORD { X: info.srWindow.Right - info.srWindow.Left + 1, Y: info.srWindow.Bottom - info.srWindow.Top + 1 };
        let mut cells: Vec<CHAR_INFO> = vec![std::mem::zeroed(); size.X as usize * size.Y as usize];
        let mut region = info.srWindow;
        if ReadConsoleOutputW(h, cells.as_mut_ptr(), size, COORD { X: 0, Y: 0 }, &mut region) == 0 {
            return Err("cannot read console contents".into());
        }
        (info, cells)
    };
    let cols = (info.srWindow.Right - info.srWindow.Left + 1) as usize;
    // Console colours are BGR, ANSI is RGB.
    let ansi = |n: u16| (n & 2) | ((n & 1) << 2) | ((n >> 2) & 1);
    let mut out = String::from("\x1b[m\x1b[H\x1b[2J");
    for (r, row) in cells.chunks(cols).enumerate() {
        out += &format!("\x1b[{};1H", r + 1);
        let blank = |c: &CHAR_INFO| unsafe { c.Char.UnicodeChar } == 32 && c.Attributes & 0xf0 == 0;
        let end = row.iter().rposition(|c| !blank(c)).map_or(0, |i| i + 1);
        let mut attr = u16::MAX;
        let mut units: Vec<u16> = vec![];
        for c in &row[..end] {
            if c.Attributes & COMMON_LVB_TRAILING_BYTE != 0 {
                continue;
            }
            let a = c.Attributes & 0xff;
            if a != attr {
                out += &String::from_utf16_lossy(&units);
                units.clear();
                attr = a;
                let (fg, bg) = (a & 15, a >> 4);
                out += "\x1b[m";
                if fg != 7 {
                    out += &format!("\x1b[{}m", ansi(fg) + if fg > 7 { 90 } else { 30 });
                }
                if bg != 0 {
                    out += &format!("\x1b[{}m", ansi(bg) + if bg > 7 { 100 } else { 40 });
                }
            }
            units.push(unsafe { c.Char.UnicodeChar });
        }
        out += &String::from_utf16_lossy(&units);
    }
    let c = info.dwCursorPosition;
    out += &format!("\x1b[m\x1b[{};{}H", c.Y - info.srWindow.Top + 1, c.X - info.srWindow.Left + 1);
    stdout.write_all(out.as_bytes()).and_then(|_| stdout.flush()).map_err(|e| e.to_string())
}

#[cfg(not(windows))]
pub fn dump(_: u32) -> Result<(), String> {
    Err("Windows only".into())
}
