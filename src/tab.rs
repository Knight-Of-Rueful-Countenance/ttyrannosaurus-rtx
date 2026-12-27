//! Adds a profile to Windows Terminal's new tab menu, using the official way in: a JSON fragment
//! of our own. The user's settings.json is never touched.
use std::path::{Path, PathBuf};

fn file() -> Result<PathBuf, String> {
    if !cfg!(windows) {
        return Err("Windows Terminal is only on Windows. The clue is in the name.".into());
    }
    let base = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    Ok(Path::new(&base).join(r"Microsoft\Windows Terminal\Fragments\TTYrannosaurusRTX\trtx.json"))
}

fn fragment(exe: &str) -> String {
    // Windows paths cannot contain quotes or control characters, which leaves the backslashes.
    let exe = exe.replace('\\', "\\\\");
    format!(
        r##"{{
    "profiles": [
        {{
            "name": "TTYrannosaurus RTX",
            "commandline": "\"{exe}\" --sixel",
            "icon": "🦖",
            "tabTitle": "TTYrannosaurus RTX",
            "suppressApplicationTitle": true,
            "padding": "0",
            "scrollbarState": "hidden",
            "background": "#000000"
        }}
    ]
}}
"##
    )
}

pub fn install() -> Result<String, String> {
    let path = file()?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_str().ok_or("this program lives somewhere unpronounceable")?;
    std::fs::create_dir_all(path.parent().unwrap())
        .and_then(|_| std::fs::write(&path, fragment(exe)))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path.display().to_string())
}

pub fn uninstall() -> Result<String, String> {
    let path = file()?;
    std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    // Only goes if it is empty.
    let _ = std::fs::remove_dir(path.parent().unwrap());
    Ok(path.display().to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn paths_are_escaped() {
        let f = super::fragment(r"C:\My Games\trtx.exe");
        assert!(f.contains(r#""commandline": "\"C:\\My Games\\trtx.exe\" --sixel""#), "{f}");
    }
}
