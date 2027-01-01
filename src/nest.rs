//! A smaller one of us inside, without starting the program again: for the web version, where the Linux has no GPU.
//! A program prints a marker, and until it prints the other one, everything goes to a second `Core`, which is
//! drawn by the same GPU and shown as a picture. And so on, for as deep as anybody cares to go.
use crate::gpu::{Gpu, QUALITY};
use crate::mesh::Library;
use crate::meta::Meta;
use crate::sim::Sim;
use crate::term::Term;
use crate::{grid, Core};
use std::path::PathBuf;

/// How many fit inside each other. Every one of them costs a whole picture per frame.
pub const DEEPEST: usize = 5;

/// What programs print, between ESC _ and ESC \.
pub const OPEN: &[u8] = b"rtx open";
pub const CLOSE: &[u8] = b"rtx close";
/// Close all of them, whatever they were doing.
pub const HOME: &[u8] = b"rtx home";

pub struct Nest {
    pub core: Core,
    /// Which opening marker this one belongs to.
    visit: u32,
    /// The quality of the one around it, from before it had to share the GPU.
    before: usize,
}

/// Each keeps its own Amber, as they would all write to the same file otherwise.
fn save_of(outer: &PathBuf, level: usize) -> PathBuf {
    let name = outer.to_string_lossy();
    let base = name.strip_suffix(&format!("-{}", level - 1)).filter(|_| level > 1).unwrap_or(&name);
    format!("{base}-{level}").into()
}

impl Core {
    fn nest(&self) -> Option<Nest> {
        let lib = Library::new(None).ok()?;
        let level = self.term.level + 1;
        let (w, h) = self.term.pixels();
        let (rows, cols) = grid(w, h, self.term.cell().1 as f32, lib.cell_w);
        let mut sim = Sim::new(lib.cell_w, Meta::load(self.sim.meta.path().map(|p| save_of(p, level))));
        (sim.calm, sim.in_tab) = (self.sim.calm, self.sim.in_tab);
        sim.popup("TTYRANNOSAURUS RTX", [0.2, 1.0, 0.35]);
        let term = Term::inside(level, rows, cols, self.term.cell());
        let quality = self.quality.min(1);
        let core = Core::with(term, sim, lib, self.audio.share(), quality, self.picked);
        Some(Nest { core, visit: self.term.visit, before: self.quality })
    }

    /// Open, close, and run the one inside. Call after `term.pump`.
    pub fn tick_inner(&mut self, dt: f32) {
        if self.inner.as_ref().is_some_and(|n| !self.term.nested() || n.visit != self.term.visit) {
            self.leave_inner();
        }
        if !self.term.nested() {
            return;
        }
        if self.inner.is_none() {
            self.set_scroll(0);
            self.selection = None;
            self.inner = self.nest().map(Box::new);
        }
        let Some(n) = &mut self.inner else { return };
        let c = &mut n.core;
        let (w, h) = self.term.pixels();
        let cell = self.term.cell().1 as f32;
        let (rows, cols) = grid(w, h, cell, c.lib.cell_w);
        c.resize(rows, cols, cell);
        c.shift = self.shift;
        c.sim.hud = format!("{}  LEVEL {}", QUALITY[c.quality].name, c.term.level + 1);
        c.sim.add_meta_hud();
        c.term.feed(self.term.take_feed());
        c.tick(dt);
        self.term.relay(&mut c.term);
    }

    fn leave_inner(&mut self) {
        if let Some(mut n) = self.inner.take() {
            n.core.leave_inner();
            n.core.sim.meta.flush();
            if !self.picked {
                self.quality = n.before;
            }
        }
    }

    /// Where the mouse is, from 0 to 1, or -1 if it is elsewhere.
    pub fn point(&mut self, uv: [f32; 2]) {
        self.sim.set_mouse(uv);
        if let Some(n) = &mut self.inner {
            let ours = uv[0] < 0.0 || self.sim.wants_click();
            n.core.point(self.sim.pointed_part().filter(|_| !ours).unwrap_or([-1.0, -1.0]));
        }
    }

    /// Whether a click here means something to any of us.
    pub fn wants_click(&self) -> bool {
        self.sim.wants_click() || self.inner.as_ref().is_some_and(|n| n.core.wants_click())
    }

    /// The one that the mouse is over the text of, unless it is us.
    pub fn under_mouse(&mut self) -> Option<&mut Core> {
        if self.sim.wants_click() { None } else { self.inner.as_mut().map(|n| &mut n.core) }
    }

    /// The one that shortcuts are meant for: the innermost, unless something is in the way further out.
    pub fn focus(&mut self) -> &mut Core {
        if self.inner.is_none() || self.sim.panel_open() {
            return self;
        }
        self.inner.as_mut().unwrap().core.focus()
    }

    /// The one that is being typed in.
    pub fn innermost(&mut self) -> &mut Core {
        if self.inner.is_none() {
            return self;
        }
        self.inner.as_mut().unwrap().core.innermost()
    }

    /// The highest quality that any of us is at.
    pub fn greed(&self) -> usize {
        self.quality.max(self.inner.as_ref().map_or(0, |n| n.core.greed()))
    }

    /// Too slow: lower the quality somewhere, starting with those that are hardest to see. False if there is nothing to lower.
    pub fn ease(&mut self) -> bool {
        if self.inner.as_mut().is_some_and(|n| n.core.ease()) {
            return true;
        }
        let can = !self.picked && self.quality > 0;
        if can {
            self.quality -= 1;
            self.sim.popup(QUALITY[self.quality].name, [1.0, 0.7, 0.1]);
        }
        can
    }

    /// Draws everybody, from the inside out.
    pub fn draw(&mut self, gpu: &mut Gpu, out: Option<&wgpu::TextureView>, w: u32, h: u32) {
        let level = self.term.level;
        match &mut self.inner {
            Some(n) => {
                let (w, h) = self.term.pixels();
                n.core.draw(gpu, None, w, h);
            }
            None => gpu.forget(level + 1),
        }
        let inst = self.sim.instances(&mut self.lib);
        let g = self.sim.globals(w, h);
        gpu.render(level, out, w, h, self.quality, &self.lib, &inst, &self.sim.pictures, g);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everybody_has_a_save() {
        let (one, two) = (save_of(&"save".into(), 1), save_of(&"save-1".into(), 2));
        assert_eq!((one, two), ("save-1".into(), "save-2".into()));
        assert_eq!(save_of(&"my-0".into(), 1), PathBuf::from("my-0-1"));
    }

    /// What the terminals at each level have on their screens.
    fn play(parts: &[&str]) -> Vec<String> {
        let mut terms: Vec<Term> = (0..4).map(|l| Term::inside(l, 3, 20, (10, 20))).collect();
        let mut s = crate::pictures::Splitter::default();
        for p in parts {
            terms[0].feed(s.split(p.as_bytes()));
            for l in 0..4 {
                terms[l].pump();
                let feed = terms[l].take_feed();
                if let Some(t) = terms.get_mut(l + 1) {
                    t.feed(feed);
                }
            }
        }
        terms.iter().map(|t| t.parser.screen().contents()).collect()
    }

    #[test]
    fn output_goes_to_the_innermost() {
        let (open, close) = ("\x1b_trtx open\x1b\\", "\x1b_trtx close\x1b\\");
        // The ones around the innermost have cleared their screens for it.
        assert_eq!(play(&["a", open, "b", open, "c"]), ["", "", "c", ""]);
        assert_eq!(play(&["a", open, "b", close, "c"])[0], "ac");
        assert_eq!(play(&["a\x1b_trtx op", "en\x1b\\b", close, "c", close, "d"])[0], "acd", "in pieces, and one too many");
        assert_eq!(play(&["a", open, "b", open, "c", "\x1b_trtx home\x1b\\d"])[0], "ad");
    }
}
