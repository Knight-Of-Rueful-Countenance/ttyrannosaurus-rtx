//! Double-clicking a console program gives it a console window nobody asked for, and closing that
//! kills the game. trtx has to stay a console program, or shells would not wait for --sixel and
//! --help. So trtx.manifest tells new versions of Windows not to open one, and this lets go of it
//! on the others.

/// Leaves a console that nobody else is using. Returns true if there is now nowhere to print.
#[cfg(windows)]
pub fn leave() -> bool {
    use windows_sys::Win32::System::Console::*;
    let mut pids = [0u32; 2];
    unsafe {
        // Started from a shell, the shell is in the list too.
        if GetConsoleProcessList(pids.as_mut_ptr(), 2) > 1 {
            return false;
        }
        FreeConsole();
        for h in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            SetStdHandle(h, std::ptr::null_mut());
        }
    }
    // Panics would vanish as well.
    std::panic::set_hook(Box::new(|p| complain(&p.to_string())));
    true
}

#[cfg(windows)]
pub fn complain(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_SETFOREGROUND};
    let wide = |s: &str| s.encode_utf16().filter(|c| *c != 0).chain([0]).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide("TTYrannosaurus RTX is extinct"));
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_ICONERROR | MB_SETFOREGROUND) };
}

#[cfg(not(windows))]
pub fn leave() -> bool {
    false
}

#[cfg(not(windows))]
pub fn complain(_: &str) {}
