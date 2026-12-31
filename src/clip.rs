//! Copy and paste.
#[cfg(target_arch = "wasm32")]
pub use crate::web::Clip;

/// Kept open once used: on Linux, copied text disappears with the program's clipboard handle.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub struct Clip(Option<arboard::Clipboard>);

#[cfg(not(target_arch = "wasm32"))]
impl Clip {
    fn open(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.0.is_none() {
            self.0 = arboard::Clipboard::new().ok();
        }
        self.0.as_mut()
    }

    pub fn set(&mut self, text: String) -> bool {
        self.open().is_some_and(|c| c.set_text(text).is_ok())
    }

    pub fn get(&mut self) -> Option<String> {
        self.open().and_then(|c| c.get_text().ok())
    }
}
