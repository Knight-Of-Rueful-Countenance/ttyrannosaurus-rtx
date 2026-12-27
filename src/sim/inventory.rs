//! The inventory: everything there is to wear, on one set of shelves, owned or not.
use super::guide::tile;
use super::*;
use crate::meta::{Piece, Slot, ODDS, SLOTS};

const LOCKED: &str = "NOT YOURS YET.";
const TABS: [&str; 6] = ["DINOSAURS", "LETTERS", "METEORS", "FONTS", "SKIES", "SOUNDS"];
/// A planet's worth of preview for each sky, in Ware::Sky order.
const PLANETS: [[f32; 3]; 7] =
    [[0.9, 0.2, 0.45], [0.02, 0.02, 0.04], [0.15, 0.6, 0.1], [0.02, 0.2, 0.6], [0.05, 0.5, 0.3], [0.35, 0.12, 0.05], [1.0, 0.6, 0.1]];

fn name(p: Piece) -> &'static str {
    match p {
        Piece::Classic(Slot::Rex) => "CLASSIC REX",
        Piece::Classic(Slot::Meteor) => "CLASSIC METEOR",
        Piece::Classic(Slot::Font) => "A PERFECTLY GOOD FONT",
        Piece::Classic(Slot::Sky) => "CLASSIC SUNSET",
        Piece::Classic(Slot::Sound) => "CLASSIC THUD",
        Piece::Classic(Slot::Letters) => "",
        Piece::Letters(m) => MATERIALS[m],
        Piece::Item(i) => ITEMS[i].name,
        // The tab already says which it is.
        Piece::Good(i) => SHOP[i].name.split_once(": ").map_or(SHOP[i].name, |s| s.1),
    }
}

/// Where to get it.
fn source(p: Piece) -> String {
    match p {
        Piece::Item(i) => format!("{}, LIKE {}% OF EGGS", RARITY[ITEMS[i].rarity], ODDS[ITEMS[i].rarity]),
        Piece::Good(i) => format!("{} AMBER IN THE SHOP", commas(SHOP[i].price)),
        _ => "CAME WITH THE TERMINAL".into(),
    }
}

impl Sim {
    fn shelf(&self) -> Vec<Piece> {
        SLOTS[self.inv_tab].pieces()
    }

    pub fn inventory_flip(&mut self, d: isize) {
        self.show_shelf((self.inv_tab as isize + d).rem_euclid(SLOTS.len() as isize) as usize);
    }

    /// Open a tab with the cursor on whatever is being worn.
    pub(super) fn show_shelf(&mut self, tab: usize) {
        self.inv_tab = tab;
        self.inv_sel = self.shelf().iter().position(|p| self.meta.wearing(*p)).unwrap_or(0);
    }

    pub fn inventory_move(&mut self, d: isize) {
        self.inv_sel = (self.inv_sel as isize + d).rem_euclid(self.shelf().len() as isize) as usize;
    }

    pub fn inventory_wear(&mut self, audio: &Audio) {
        let p = self.shelf()[self.inv_sel];
        if !self.meta.wear(p) {
            let how = match p {
                Piece::Good(_) => "CTRL+SHIFT+H FOR THE SHOP",
                _ => "CTRL+SHIFT+G FOR AN EGG",
            };
            // Only the latest one matters if they are trying every row.
            self.meta.toasts.retain(|t| !t.starts_with(LOCKED));
            self.toast = self.toast.take().filter(|t| !t.0.starts_with(LOCKED));
            self.meta.toasts.push_front(format!("{LOCKED} {how}"));
            return audio.play(Sfx::Trombone, 1.2);
        }
        self.material = self.meta.material;
        self.meta.discover(5);
        if name(p) == "MEAT" {
            self.meta.discover(1);
        }
        match p {
            // Let them hear what they picked.
            Piece::Classic(Slot::Sound) => audio.play(Sfx::Thud, 1.0),
            Piece::Good(i) => match SHOP[i].ware {
                Ware::Clack(Some(s)) => audio.play(s, 1.0),
                Ware::Clack(None) => {}
                Ware::Sky(_) => audio.play(Sfx::Pop, 1.0),
            },
            _ => audio.play(Sfx::Pop, 1.0),
        }
    }

    /// Centre and width of a tab.
    fn tab_cell(&self, i: usize) -> (Vec3, f32) {
        let (w, h) = self.panel_half();
        let each = w * 1.94 / TABS.len() as f32;
        (vec3((i as f32 + 0.5) * each - w * 0.97, h * 0.64, PANEL_Z), each)
    }

    /// Centre, width and height of a shelf row. The right-hand side belongs to the preview.
    fn shelf_cell(&self, i: usize) -> (Vec3, f32, f32) {
        let (w, h) = self.panel_half();
        let row = h * 1.2 / 8.0;
        (vec3(-w * 0.36, h * 0.42 - i as f32 * row, PANEL_Z), w * 1.2, row)
    }

    pub(super) fn click_inventory(&mut self, audio: &Audio) {
        let m = self.mouse_at(PANEL_Z);
        let h = self.panel_half().1;
        let tab = (0..TABS.len()).find(|i| {
            let (p, each) = self.tab_cell(*i);
            (m.x - p.x).abs() < each / 2.0 && (m.y - p.y).abs() < h * 0.08
        });
        if let Some(t) = tab {
            return self.show_shelf(t);
        }
        let hit = (0..self.shelf().len()).find(|i| {
            let (p, w, row) = self.shelf_cell(*i);
            (m.x - p.x).abs() < w / 2.0 && (m.y - p.y).abs() < row / 2.0
        });
        if let Some(i) = hit {
            self.inv_sel = i;
            self.inventory_wear(audio);
        }
    }

    pub(super) fn draw_inventory(&self, out: &mut Vec<Vec<Instance>>, lib: &mut Library) {
        let (w, h) = self.panel_half();
        let (white, gold, dim, green) = ([0.75, 0.85, 1.0], [1.0, 0.6, 0.1], [0.35, 0.4, 0.55], [0.1, 1.0, 0.35]);
        self.fitted(out, lib, "INVENTORY", vec3(0.0, h * 0.84, PANEL_Z + 0.2), 1.8, w * 1.6, gold, 0.6);
        // One size for all the tabs, set by the longest.
        let size = (self.tab_cell(0).1 * 0.86 / (9.0 * self.cw)).min(0.85);
        for (i, t) in TABS.iter().enumerate() {
            let (p, each) = self.tab_cell(i);
            let on = i == self.inv_tab;
            if on {
                out[CUBE as usize].push(tile(p - Vec3::Z * 0.3, [each * 0.96, h * 0.13, 0.12], [0.30, 0.06, 0.45], 0.4));
            }
            self.text(out, lib, t, p, size, Quat::IDENTITY, if on { gold } else { dim }, 0.6, 4.0);
        }
        let shelf = self.shelf();
        for (i, p) in shelf.iter().enumerate() {
            let (at, wide, row) = self.shelf_cell(i);
            let sel = i == self.inv_sel;
            if sel {
                out[CUBE as usize].push(tile(at - Vec3::Z * 0.3, [wide, row * 0.94, 0.12], [0.12, 0.03, 0.20], 0.4));
            }
            let (state, col) = match (self.meta.wearing(*p), self.meta.has_piece(*p)) {
                (true, _) => ("EQUIPPED", green),
                (_, true) => ("", white),
                _ => ("LOCKED", dim),
            };
            self.fitted(out, lib, &format!("{:<29} {state:>8}", name(*p)), at, row * 0.66, wide * 0.96, col, if sel { 0.8 } else { 0.45 });
        }
        let p = shelf[self.inv_sel];
        let at = vec3(w * 0.61, -h * 0.02, PANEL_Z);
        out[CUBE as usize].push(tile(at - Vec3::Z * 0.35, [w * 0.66, h * 1.0, 0.1], [0.10, 0.06, 0.20], 0.35));
        self.preview(out, lib, p, at + Vec3::Z * 0.8, w * 0.52, h * 0.7);
        let note = if self.meta.wearing(p) { "WEARING IT NOW".into() } else { source(p) };
        self.fitted(out, lib, &note, vec3(at.x, -h * 0.60, PANEL_Z), 0.7, w * 0.66, [0.9, 0.2, 0.8], 0.7);
        let all = || SLOTS.iter().flat_map(|s| s.pieces());
        let n = all().filter(|p| self.meta.has_piece(*p)).count();
        self.fitted(out, lib, &format!("{n} OF {} COLLECTED", all().count()), vec3(0.0, -h * 0.79, PANEL_Z), 0.75, w * 1.8, white, 0.5);
        self.fitted(out, lib, "ARROWS AND ENTER, OR CLICK. ESC TO LEAVE.", vec3(0.0, -h * 0.93, PANEL_Z), 0.55, w * 1.8, dim, 0.6);
    }

    /// A slowly turning sample, no bigger than `w` by `h`. Locked things are only a silhouette.
    fn preview(&self, out: &mut Vec<Vec<Instance>>, lib: &mut Library, p: Piece, at: Vec3, w: f32, h: f32) {
        let have = self.meta.has_piece(p);
        let shade = |c: [f32; 3], g: f32| if have { (c, g) } else { ([0.004; 3], 0.0) };
        let t = if self.calm { 0.0 } else { self.time };
        let turn = Quat::from_rotation_y((t * 1.4).sin() * 0.7);
        let solid = |scale: [f32; 3], (color, glow): ([f32; 3], f32)| Instance { rot: turn.into(), ..tile(at, scale, color, glow) };
        match p {
            Piece::Classic(Slot::Rex) | Piece::Item(_) if p.slot() == Slot::Rex => {
                let kind = if let Piece::Item(i) = p { Some(ITEMS[i].kind) } else { None };
                let (color, glow, k) = self.rex_look(kind);
                // Sizes are to scale until they stop fitting.
                let s = (h * 0.5).min(w / k[0]).min(h / k[1]);
                out[REX as usize].push(solid(k.map(|k| k * s), shade(color, glow)));
            }
            Piece::Classic(Slot::Meteor) => out[METEOR as usize].push(solid([h.min(w) * 0.36; 3], shade([0.75, 0.2, 0.06], 1.1))),
            Piece::Classic(Slot::Sky) => self.planet(out, 0, solid([h.min(w) * 0.4; 3], ([0.0; 3], 0.5)), have),
            Piece::Good(i) if p.slot() == Slot::Sky => {
                let Ware::Sky(n) = SHOP[i].ware else { return };
                self.planet(out, n, solid([h.min(w) * 0.4; 3], ([0.0; 3], 0.5)), have)
            }
            _ => {
                let (s, mat) = match p {
                    Piece::Letters(m) => ("RTX", m),
                    Piece::Item(i) => match ITEMS[i].kind {
                        Kind::Finish(m) => ("RTX", m),
                        Kind::Meteor('o') => ("o", 4),
                        Kind::Meteor(';') => (";", 4),
                        Kind::Meteor(_) => ("\u{1F4A9}", 4),
                        _ => ("Aa", 4),
                    },
                    Piece::Classic(Slot::Font) => ("Aa", 4),
                    _ => ("\u{266A}", 4),
                };
                let fire = matches!(p, Piece::Item(i) if matches!(ITEMS[i].kind, Kind::Meteor(_)));
                let (color, glow) = shade(if fire { [0.75, 0.2, 0.06] } else { FG }, if fire { 1.1 } else { 0.14 });
                let size = (h * 0.8).min(w / (s.chars().count() as f32 * self.cw));
                // Show each font in itself, whichever one is on screen.
                let font = lib.comic;
                if p.slot() == Slot::Font {
                    lib.comic = p != Piece::Classic(Slot::Font);
                }
                self.text(out, lib, s, at, size, turn, color, glow, if have { mat as f32 } else { 4.0 });
                lib.comic = font;
            }
        }
    }

    fn planet(&self, out: &mut [Vec<Instance>], sky: usize, i: Instance, have: bool) {
        let color = if have { PLANETS[sky] } else { [0.004; 3] };
        out[METEOR as usize].push(Instance { color, glow: if have { i.glow } else { 0.0 }, ..i });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wearing_from_the_shelf() {
        let audio = Audio::silent();
        let mut s = Sim::new(0.47, Meta::load(None));
        s.toggle(Panel::Inventory);
        assert_eq!((s.inv_tab, s.inv_sel), (0, 0));
        s.inventory_move(-1);
        s.inventory_wear(&audio);
        assert_eq!(s.meta.rex, None, "locked");
        let i = match s.shelf()[s.inv_sel] {
            Piece::Item(i) => i,
            p => panic!("{p:?}"),
        };
        s.meta.owned.insert(i);
        s.inventory_wear(&audio);
        assert_eq!(s.meta.rex, Some(i));
        assert!(s.is_open(Panel::Inventory), "stays open to try more on");
        s.inventory_flip(1);
        assert_eq!(s.inv_sel, 0, "cursor starts on chrome");
        s.inventory_move(3);
        s.inventory_wear(&audio);
        assert_eq!((s.material, s.meta.material), (3, 3));
        assert!(s.meta.found(1), "it is meat");
        s.inventory_flip(-1);
        assert!(s.meta.wearing(s.shelf()[s.inv_sel]), "reopens on what is worn");
        s.inventory_flip(-1);
        assert_eq!(s.inv_tab, SLOTS.len() - 1);
    }

    #[test]
    fn duplicates_do_not_change_outfits() {
        let audio = Audio::silent();
        let mut s = Sim::new(0.47, Meta::load(None));
        let find = |n: &str| ITEMS.iter().position(|i| i.name == n).unwrap();
        let (beige, gold) = (find("BEIGE REX"), find("SOLID GOLD REX"));
        let (cheese, lava) = (find("CHEESE LETTERS"), find("LAVA LETTERS"));
        for i in [beige, cheese, gold, lava] {
            s.meta.owned.insert(i);
            s.hatch(i, None, &audio);
        }
        assert_eq!((s.meta.rex, s.material), (Some(gold), 6), "new things go straight on");
        s.hatch(beige, Some(20), &audio);
        s.hatch(cheese, Some(40), &audio);
        assert_eq!((s.meta.rex, s.meta.material, s.material), (Some(gold), 6, 6));
    }

    #[test]
    fn names_fit_the_shelf() {
        for p in SLOTS.iter().flat_map(|s| s.pieces()) {
            assert!((1..=29).contains(&name(p).len()), "{p:?}");
        }
        assert!(SLOTS.iter().all(|s| s.pieces().len() <= 8));
        assert!(SHOP.iter().all(|g| !matches!(g.ware, Ware::Sky(n) if n >= PLANETS.len())));
    }
}
