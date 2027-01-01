//! The parts of a computer that a web page has to provide. The other half is web/trtx-web.js.
use crate::music::Stem;
use std::cell::RefCell;
use std::collections::VecDeque;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = trtx, js_name = shellWrite)]
    fn shell_write(b: &[u8]);
    #[wasm_bindgen(js_namespace = trtx, js_name = shellResize)]
    fn shell_resize(rows: u16, cols: u16);
    #[wasm_bindgen(js_namespace = trtx)]
    fn copy(text: &str) -> bool;
    #[wasm_bindgen(js_namespace = trtx, js_name = askPaste)]
    fn ask_paste();
    #[wasm_bindgen(js_namespace = trtx, js_name = loadSave)]
    pub fn load_save(name: &str) -> Option<String>;
    #[wasm_bindgen(js_namespace = trtx, js_name = storeSave)]
    pub fn store_save(name: &str, text: &str);
    /// Whether there are only fingers, and no keyboard until somebody asks for one.
    #[wasm_bindgen(js_namespace = trtx)]
    pub fn phone() -> bool;
    /// Whether the browser would let us make noise now.
    #[wasm_bindgen(js_namespace = trtx, js_name = maySing)]
    pub fn may_sing() -> bool;
    /// A finger touched the text, which means that somebody wants to type.
    #[wasm_bindgen(js_namespace = trtx)]
    pub fn tapped();
    /// Tell the page that there is a picture.
    #[wasm_bindgen(js_namespace = trtx)]
    pub fn ready();
    #[wasm_bindgen(js_namespace = trtx)]
    pub fn fail(why: &str);
}

thread_local! {
    static OUTPUT: RefCell<VecDeque<Vec<u8>>> = const { RefCell::new(VecDeque::new()) };
    static PASTED: RefCell<Option<String>> = const { RefCell::new(None) };
    static TOASTS: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
    static SCORE: RefCell<Option<[Stem; 3]>> = const { RefCell::new(None) };
}

/// The page calls this with whatever the shell printed.
#[wasm_bindgen]
pub fn shell_output(b: Vec<u8>) {
    OUTPUT.with_borrow_mut(|q| q.push_back(b));
}

/// The browser hands over the clipboard when it feels like it.
#[wasm_bindgen]
pub fn pasted(text: String) {
    PASTED.set(Some(text));
}

pub fn take_pasted() -> Option<String> {
    PASTED.take()
}

/// Something the page would like to mention.
#[wasm_bindgen]
pub fn toast(text: String) {
    TOASTS.with_borrow_mut(|t| t.push(text));
}

pub fn take_toasts() -> Vec<String> {
    TOASTS.take()
}

/// One of the three stems. Takes seconds, so each gets a worker of its own.
#[wasm_bindgen]
pub fn compose(part: usize) -> Vec<f32> {
    crate::music::compose(part)
}

/// From three stems, end to end, to the finished score, end to end.
#[wasm_bindgen]
pub fn level(all: Vec<f32>) -> Vec<i16> {
    let n = all.len() / 3;
    crate::music::level([0, 1, 2].map(|i| &all[i * n..(i + 1) * n])).concat()
}

/// What the worker made, back on the page.
#[wasm_bindgen]
pub fn music_ready(all: Vec<i16>) {
    let n = all.len() / 3;
    SCORE.set(Some([0, 1, 2].map(|i| all[i * n..(i + 1) * n].to_vec())));
}

pub fn take_score() -> Option<[Stem; 3]> {
    SCORE.take()
}

/// Workers load the same program, but only to borrow the orchestra.
pub fn in_page() -> bool {
    web_sys::window().is_some()
}

pub fn canvas() -> Option<web_sys::HtmlCanvasElement> {
    web_sys::window()?.document()?.get_element_by_id("trtx")?.dyn_into().ok()
}

pub struct Pty;

impl Pty {
    pub fn spawn(_: &[String], rows: u16, cols: u16, _: (u32, u32)) -> Result<Self, String> {
        shell_resize(rows, cols);
        Ok(Pty)
    }
    pub fn write(&mut self, b: &[u8]) {
        shell_write(b);
    }
    pub fn read(&mut self) -> Option<Vec<u8>> {
        OUTPUT.with_borrow_mut(|q| q.pop_front())
    }
    pub fn resize(&mut self, rows: u16, cols: u16, _: (u32, u32)) {
        shell_resize(rows, cols);
    }
    pub fn snapshot(&self) -> Option<Vec<u8>> {
        None
    }
    pub fn exited(&mut self) -> bool {
        false
    }
}

#[derive(Default)]
pub struct Clip;

impl Clip {
    pub fn set(&mut self, text: String) -> bool {
        copy(&text)
    }
    /// Never has the answer yet; it turns up in `take_pasted`.
    pub fn get(&mut self) -> Option<String> {
        ask_paste();
        None
    }
}
