//! Discoverability: the button bar, the menu, the tutorial and the hints.
//! ACTIONS is the single source of truth for what can be done and which key does it.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Menu,
    Dismiss,
    Copy,
    Paste,
    Calm,
    Sound,
    Orchestra,
    Quality,
    Letters,
    Font,
    Pull,
    Shop,
    Pass,
    Ad,
    Dinosaur,
    MeteorSkin,
    Inventory,
    Leaderboard,
    StarterPack,
    Revive,
    Meteor,
    BlackHole,
    Earthquake,
}

pub struct Entry {
    pub action: Action,
    /// Pressed together with Ctrl+Shift.
    pub key: char,
    pub name: &'static str,
    about: &'static str,
    /// Does something in calm mode.
    calm: bool,
}

const fn entry(action: Action, key: char, name: &'static str, about: &'static str, calm: bool) -> Entry {
    Entry { action, key, name, about, calm }
}

/// Menu order: useful things first, then the rest.
pub const ACTIONS: [Entry; 21] = [
    entry(Action::Copy, 'C', "COPY", "WHATEVER YOU DRAGGED OVER, OR THE LOT IF YOU CAN'T DECIDE", true),
    entry(Action::Paste, 'V', "PASTE", "FROM THE CLIPBOARD, INTO THE SHELL", true),
    entry(Action::Calm, 'A', "CALM MODE", "HIDES ALL OF THIS. FOR MEETINGS", true),
    entry(Action::Sound, 'S', "SOUND ON/OFF", "EVERYTHING AUDIBLE", true),
    entry(Action::Orchestra, 'O', "ORCHESTRA ON/OFF", "JUST THE MUSIC", true),
    entry(Action::Quality, 'Q', "QUALITY", "POTATO TO 5090. TRY THIS IF IT IS SLOW, OR TOO FAST", true),
    entry(Action::Letters, 'M', "LETTER MATERIAL", "CHROME, GOLD, GLASS, MEAT, AND WHATEVER YOU HATCH", true),
    entry(Action::Font, 'F', "FONT", "COMIC SANS, IF YOU ARE WORTHY", true),
    entry(Action::Dinosaur, 'D', "DINOSAUR", "SWITCH BETWEEN THE DINOSAURS YOU OWN", true),
    entry(Action::Inventory, 'I', "INVENTORY", "EVERYTHING YOU OWN, AND EVERYTHING YOU DON'T", true),
    entry(Action::Pull, 'G', "FOSSIL PULL", "HATCH AN EGG FOR 160 AMBER", false),
    entry(Action::Shop, 'H', "SHOP", "SKIES, SOUNDS AND COOKIE UPGRADES", false),
    entry(Action::Pass, 'P', "EXTINCTION PASS", "QUESTS, AND THINGS LEFT TO DISCOVER", false),
    entry(Action::Leaderboard, 'L', "LEADERBOARD", "THIS WEEK'S RIVALS. ONE OF THEM IS ALWAYS AHEAD", false),
    entry(Action::StarterPack, 'Y', "STARTER PACK", "99% OFF. ENDS SOON. HAS ALWAYS BEEN ENDING SOON", false),
    entry(Action::Ad, 'W', "WATCH AN AD", "30 AMBER FOR 15 SECONDS OF YOUR LIFE", false),
    entry(Action::MeteorSkin, 'T', "METEOR SKIN", "SWITCH BETWEEN THE METEORS YOU OWN", false),
    entry(Action::Revive, 'R', "REVIVE DINOSAUR", "50 AMBER. ONLY IF YOU LET HIM DIE", false),
    entry(Action::Meteor, 'K', "METEOR", "DELETES NOTHING. FEELS GREAT", false),
    entry(Action::BlackHole, 'B', "BLACK HOLE", "THE TEXT COMES BACK", false),
    entry(Action::Earthquake, 'E', "EARTHQUAKE", "PERCUSSIVE MAINTENANCE", false),
];
const PER_COLUMN: usize = 11;

/// Right to left, most important first: narrow windows drop them from the end.
const BAR: [Action; 8] = [
    Action::Menu,
    Action::Calm,
    Action::Sound,
    Action::Pull,
    Action::Inventory,
    Action::Shop,
    Action::Pass,
    Action::Leaderboard,
];
const BAR_STEP: f32 = 1.4;

const LESSONS: [&str; 4] = [
    "HI. I'M YOUR CURSOR. TYPE SOMETHING.",
    "NICE. NOW CLICK THE COOKIE, BOTTOM RIGHT.",
    "HAVE A FREE EGG. CTRL+SHIFT+G, OR CLICK THE EGG.",
    "FORGET EVERYTHING? CTRL+SHIFT+SPACE, OR CLICK THE ?",
];
/// Keystrokes that count as "something".
const LESSON_KEYS: u32 = 5;

#[derive(Clone, Copy)]
pub enum Hint {
    Pull,
    Copy,
    Calm,
    Quality,
    Inventory,
}
const HINTS: [&str; 5] = [
    "YOU CAN AFFORD AN EGG. CTRL+SHIFT+G",
    "DRAG TO SELECT, THEN CTRL+SHIFT+C. WE HATE IT TOO.",
    "THREE ERRORS IN A ROW. CTRL+SHIFT+A FOR CALM MODE. NO JUDGEMENT.",
    "RUNNING SLOW? CTRL+SHIFT+Q CHANGES THE QUALITY",
    "YOU OWN SEVERAL THINGS. CTRL+SHIFT+I TO CHOOSE WHAT TO WEAR",
];

/// Opens the menu in --sixel mode, and in browsers. Linux terminals tend to keep F1 for their own help.
const TAB_MENU: &str = if cfg!(any(windows, target_arch = "wasm32")) { "F1" } else { "F12" };

/// Rewrite shortcut hints for tab mode, where the host terminal keeps Ctrl+Shift for itself.
pub(super) fn keys(in_tab: bool, s: &str) -> String {
    if !in_tab {
        return s.into();
    }
    s.replace("CTRL+SHIFT + THE LETTER", "PRESS THE LETTER")
        .replace("CTRL+SHIFT+SPACE", TAB_MENU)
        .replace("CTRL+SHIFT+X", "F2")
        .replace("CTRL+SHIFT+", &format!("{TAB_MENU} THEN "))
}

impl Action {
    pub fn from_key(key: char) -> Option<Action> {
        ACTIONS.iter().find(|e| e.key == key).map(|e| e.action)
    }

    fn label(self) -> String {
        match ACTIONS.iter().find(|e| e.action == self) {
            Some(e) => format!("{}   CTRL+SHIFT+{}", e.name, e.key),
            None => "MENU: EVERYTHING THIS CAN DO   CTRL+SHIFT+SPACE".into(),
        }
    }
}

impl Sim {
    // ---- menu

    fn menu_entries(&self) -> Vec<&'static Entry> {
        ACTIONS.iter().filter(|e| e.calm || !self.calm).collect()
    }

    pub fn toggle_menu(&mut self) {
        self.toggle(Panel::Menu);
        self.menu_sel = 0;
        if self.meta.tutorial == 3 {
            self.meta.set_tutorial(DONE);
        }
    }

    pub fn menu_move(&mut self, dx: isize, dy: isize) {
        let n = self.menu_entries().len() as isize;
        let sel = (self.menu_sel as isize + dy).rem_euclid(n);
        // Sideways keeps to the same row, or the last one if that column is shorter.
        let per = PER_COLUMN as isize;
        let column = (sel / per + dx).rem_euclid((n + per - 1) / per);
        self.menu_sel = (column * per + sel % per).min(n - 1) as usize;
    }

    /// Close the menu and hand back whatever was selected.
    pub fn menu_take(&mut self) -> Action {
        let a = self.menu_entries()[self.menu_sel].action;
        self.close_panels();
        a
    }

    /// Pick a menu entry by its letter.
    pub fn menu_letter(&mut self, key: char) -> Option<Action> {
        let a = self.menu_entries().iter().find(|e| e.key == key)?.action;
        self.close_panels();
        Some(a)
    }

    /// Centre and half-width of a menu entry, and the row height.
    fn menu_cell(&self, i: usize) -> (Vec3, f32, f32) {
        let (w, h) = self.panel_half();
        let columns = self.menu_entries().len().div_ceil(PER_COLUMN);
        let half = w * 0.96 / columns as f32;
        let row = h * 1.28 / PER_COLUMN as f32;
        let x = (i / PER_COLUMN) as f32 * 2.0 * half - (columns - 1) as f32 * half;
        (vec3(x, h * 0.50 - (i % PER_COLUMN) as f32 * row, PANEL_Z), half, row)
    }

    pub(super) fn click_menu(&mut self) -> Option<Action> {
        let m = self.mouse_at(PANEL_Z);
        let hit = (0..self.menu_entries().len()).find(|i| {
            let (p, half, row) = self.menu_cell(*i);
            (m.x - p.x).abs() < half && (m.y - p.y).abs() < row / 2.0
        })?;
        self.menu_sel = hit;
        Some(self.menu_take())
    }

    pub(super) fn draw_menu(&self, out: &mut Vec<Vec<Instance>>, lib: &mut Library) {
        let (w, h) = self.panel_half();
        let (white, gold, dim) = ([0.75, 0.85, 1.0], [1.0, 0.6, 0.1], [0.35, 0.4, 0.55]);
        self.fitted(out, lib, "EVERYTHING THIS CAN DO", vec3(0.0, h * 0.84, PANEL_Z + 0.2), 1.7, w * 1.6, gold, 0.6);
        self.fitted(out, lib, &keys(self.in_tab, "CTRL+SHIFT + THE LETTER"), vec3(0.0, h * 0.66, PANEL_Z), 0.75, w * 1.6, dim, 0.7);
        let entries = self.menu_entries();
        for (i, e) in entries.iter().enumerate() {
            let (p, half, row) = self.menu_cell(i);
            let sel = i == self.menu_sel;
            if sel {
                out[CUBE as usize].push(tile(p - Vec3::Z * 0.3, [half * 1.96, row * 0.94, 0.12], [0.12, 0.03, 0.20], 0.4));
            }
            let s = format!("[{}] {:<17}", e.key, e.name);
            self.fitted(out, lib, &s, p, (row * 0.66).min(1.0), half * 1.85, if sel { gold } else { white }, if sel { 0.8 } else { 0.45 });
        }
        self.fitted(out, lib, entries[self.menu_sel].about, vec3(0.0, -h * 0.78, PANEL_Z), 0.8, w * 1.85, [0.9, 0.2, 0.8], 0.7);
        self.fitted(out, lib, "ARROWS AND ENTER, OR CLICK. ESC TO LEAVE.", vec3(0.0, -h * 0.93, PANEL_Z), 0.55, w * 1.8, dim, 0.6);
    }

    // ---- button bar

    pub(super) fn bar_len(&self) -> usize {
        let room = self.cols as f32 * self.cw - 19.6;
        // The first three are the ones that still work in calm mode.
        let most = if self.calm { 3 } else { BAR.len() };
        ((room / BAR_STEP) as usize).clamp(1, most)
    }

    fn bar_pos(&self, i: usize) -> Vec3 {
        let c = self.cookie_pos();
        vec3(c.x - 1.85 - i as f32 * BAR_STEP, c.y, c.z)
    }

    /// How far the bar and cookie reach in from the right edge.
    pub(super) fn bar_width(&self) -> f32 {
        2.2 + self.bar_len() as f32 * BAR_STEP
    }

    fn bar_hover(&self) -> Option<usize> {
        let m = self.mouse_at(self.cookie_pos().z);
        (0..self.bar_len()).find(|i| {
            let d = (m - self.bar_pos(*i)).abs();
            d.x < 0.65 && d.y < 0.65
        })
    }

    pub(super) fn click_bar(&self) -> Option<Action> {
        self.bar_hover().map(|i| BAR[i])
    }

    pub(super) fn draw_bar(&self, out: &mut Vec<Vec<Instance>>, lib: &mut Library) {
        let hover = self.bar_hover();
        let still = Quat::IDENTITY;
        for i in 0..self.bar_len() {
            let p = self.bar_pos(i);
            let hot = hover == Some(i);
            let on = BAR[i] == Action::Calm && self.calm;
            let bg = if on { [0.03, 0.30, 0.10] } else if hot { [0.30, 0.06, 0.45] } else { [0.06, 0.025, 0.12] };
            out[CUBE as usize].push(tile(p - Vec3::Z * 0.25, [1.2, 1.2, 0.15], bg, 0.5));
            let size = if hot { 1.15 } else { 0.95 };
            let front = p + Vec3::Z * 0.1;
            let (glyph, col) = match BAR[i] {
                Action::Pull => {
                    // Restless when there is a pull to be had.
                    let ready = self.meta.can_pull() && !self.calm;
                    let r = if ready { 0.35 * (self.time * 9.0).sin() * (self.time * 1.7).sin().max(0.0) } else { 0.0 };
                    let mut egg = tile(front, [0.34 * size, 0.46 * size, 0.34 * size], if ready { [1.0, 0.45, 0.05] } else { [0.3, 0.2, 0.12] }, 0.5);
                    egg.rot = Quat::from_rotation_z(r).into();
                    out[METEOR as usize].push(egg);
                    continue;
                }
                Action::Inventory => {
                    let (color, glow, _) = self.rex_look(self.meta.rex.map(|i| ITEMS[i].kind));
                    let mut rex = tile(front, [0.95 * size; 3], color, glow);
                    rex.rot = Quat::from_rotation_y(-0.35).into();
                    out[REX as usize].push(rex);
                    continue;
                }
                Action::Leaderboard => ("\u{1F3C6}", [1.0, 0.65, 0.1]),
                Action::Calm => ("\u{262E}", [0.2, 1.0, 0.45]),
                Action::Sound => ("\u{266A}", [0.3, 0.8, 1.0]),
                Action::Shop => ("$", [1.0, 0.65, 0.1]),
                Action::Pass => ("\u{2605}", [1.0, 0.25, 0.7]),
                _ => ("?", [0.85, 0.92, 1.0]),
            };
            self.text(out, lib, glyph, front, size, still, col, 0.6, 4.0);
            if BAR[i] == Action::Sound && self.muted {
                let mut slash = tile(p + Vec3::Z * 0.35, [1.25, 0.14, 0.1], [1.0, 0.08, 0.05], 1.0);
                slash.rot = Quat::from_rotation_z(0.8).into();
                out[CUBE as usize].push(slash);
            }
        }
        let cookie = !self.calm && self.over_cookie();
        let label = match hover {
            Some(i) => keys(self.in_tab, &BAR[i].label()),
            None if cookie => format!("COOKIE: {:.1} AMBER PER CLICK. UPGRADES IN THE SHOP", self.meta.per_click()),
            None => return,
        };
        let size = 0.75;
        let n = label.chars().count() as f32 * self.cw * size;
        let at = vec3(self.cols as f32 * self.cw / 2.0 - n / 2.0 - 0.3, self.cookie_pos().y + 1.35, 1.8);
        out[CUBE as usize].push(tile(at - Vec3::Z * 0.3, [n + 0.6, size + 0.3, 0.1], [0.05, 0.02, 0.09], 0.4));
        self.text(out, lib, &label, at, size, still, [0.85, 0.92, 1.0], 0.6, 4.0);
    }

    // ---- tutorial and hints

    fn teaching(&self) -> bool {
        self.meta.tutorial < DONE && !self.calm && !self.alt && self.reveal.is_none() && !self.panel_open()
    }

    pub(super) fn lesson_key(&mut self) {
        self.lesson_keys += 1;
        if self.meta.tutorial == 0 && self.lesson_keys >= LESSON_KEYS {
            self.meta.set_tutorial(1);
        }
    }

    pub(super) fn lesson_cookie(&mut self) {
        if self.meta.tutorial <= 1 {
            self.meta.set_tutorial(2);
        }
    }

    pub(super) fn step_guide(&mut self, dt: f32) {
        // The last lesson leaves by itself.
        if self.meta.tutorial == 3 && self.teaching() {
            self.lesson_t += dt;
            if self.lesson_t > 12.0 {
                self.meta.set_tutorial(DONE);
            }
        }
    }

    /// Returns true if there was a tutorial to skip.
    pub(super) fn skip_tutorial(&mut self) -> bool {
        let was = self.teaching();
        if was {
            self.meta.set_tutorial(DONE);
            self.meta.toasts.push_back("FINE. CTRL+SHIFT+SPACE IF YOU NEED ME.".into());
        }
        was
    }

    /// Each hint is shown once, ever, and not on top of the tutorial.
    pub fn hint(&mut self, h: Hint) {
        if !self.calm && self.meta.tutorial == DONE && self.meta.first_hint(h as u32) {
            self.meta.toasts.push_front(HINTS[h as usize].into());
        }
    }

    /// The dinosaur has something to say.
    pub(super) fn bubble(&self, out: &mut Vec<Vec<Instance>>, lib: &mut Library, say: &str, small: &str) {
        let half = self.cols as f32 * self.cw / 2.0;
        let size = 0.95f32.min((half * 2.0 - 2.0) / (say.len() as f32 * self.cw));
        let w = say.len() as f32 * self.cw * size + 1.0;
        // Below the dinosaur while there is room, so the bubble covers empty screen.
        let below = self.rex.y > -(self.rows as f32) * 0.2;
        let dir = if below { -1.0 } else { 1.0 };
        let reach = (half - w / 2.0).max(0.0);
        let at = vec3(self.rex.x.clamp(-reach, reach), self.rex.y + dir * 2.6, 2.0);
        out[CUBE as usize].push(tile(at - Vec3::Z * 0.3, [w, 2.1, 0.2], [0.55, 0.62, 0.75], 0.35));
        for k in 0..3 {
            let f = k as f32 / 3.0;
            let p = vec3(self.rex.x.clamp(-half, half), self.rex.y + dir * (1.15 + 0.4 * f), 1.7);
            out[CUBE as usize].push(tile(p, [0.25 + 0.3 * f, 0.25, 0.2], [0.55, 0.62, 0.75], 0.35));
        }
        let ink = [0.02, 0.015, 0.05];
        self.text(out, lib, say, at + Vec3::Y * 0.35, size, Quat::IDENTITY, ink, 0.0, 4.0);
        self.text(out, lib, small, at - Vec3::Y * 0.6, 0.55, Quat::IDENTITY, [0.16, 0.10, 0.28], 0.0, 4.0);
    }

    pub(super) fn draw_lesson(&self, out: &mut Vec<Vec<Instance>>, lib: &mut Library) {
        if !self.teaching() {
            return;
        }
        let step = self.meta.tutorial as usize;
        // Only point at buttons that fit in this window.
        let button = [Action::Pull, Action::Menu].get(step.wrapping_sub(2)).and_then(|b| (0..self.bar_len()).find(|i| BAR[*i] == *b));
        let say = if step >= 2 && button.is_none() { LESSONS[step].split(", OR").next().unwrap() } else { LESSONS[step] };
        self.bubble(out, lib, &keys(self.in_tab, say), &keys(self.in_tab, "CTRL+SHIFT+X TO SKIP"));
        // Point at the thing.
        let target = if step == 1 { Some(self.cookie_pos()) } else { button.map(|i| self.bar_pos(i)) };
        if let Some(t) = target {
            let y = 1.6 + 0.35 * (self.time * 6.0).sin().abs();
            self.text(out, lib, "\u{25BC}", t + vec3(0.0, y, 0.6), 1.5, Quat::IDENTITY, [1.0, 0.65, 0.1], 1.0, 4.0);
        }
    }
}

pub(super) fn tile(pos: Vec3, scale: [f32; 3], color: [f32; 3], glow: f32) -> Instance {
    Instance { pos: pos.into(), mat: 4.0, rot: Quat::IDENTITY.into(), scale, seed: 0.0, color, glow }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_has_its_own_key() {
        for (i, e) in ACTIONS.iter().enumerate() {
            assert_eq!(Action::from_key(e.key), Some(e.action));
            assert!(ACTIONS[..i].iter().all(|o| o.action != e.action), "{:?} listed twice", e.action);
            assert_ne!(e.key, 'X', "X is taken: it closes things");
        }
        assert!(BAR[1..3].iter().all(|b| ACTIONS.iter().any(|e| e.action == *b && e.calm)));
        assert!(BAR[1..].iter().all(|b| ACTIONS.iter().any(|e| e.action == *b)));
    }

    #[test]
    fn tab_mode_hints_name_keys_that_work() {
        let all = LESSONS.iter().chain(&HINTS).map(|s| s.to_string()).chain(ACTIONS.iter().map(|e| e.action.label()));
        for s in all.chain([Action::Menu.label()]) {
            assert_eq!(keys(false, &s), s);
            assert!(!keys(true, &s).contains("CTRL"), "{s}");
        }
        assert_eq!(keys(true, LESSONS[2]), format!("HAVE A FREE EGG. {TAB_MENU} THEN G, OR CLICK THE EGG."));
        let mut s = Sim::new(0.47, Meta::load(None));
        s.toggle_menu();
        assert_eq!(s.menu_letter('Z'), None);
        assert_eq!(s.menu_letter('H'), Some(Action::Shop));
        assert!(!s.is_open(Panel::Menu));
        s.calm = true;
        s.toggle_menu();
        assert_eq!(s.menu_letter('K'), None, "hidden in calm mode");
    }

    #[test]
    fn menu_wraps_in_both_directions() {
        let mut s = Sim::new(0.47, Meta::load(None));
        s.toggle_menu();
        s.menu_move(0, -1);
        assert_eq!(s.menu_sel, 20);
        s.menu_move(1, 0);
        assert_eq!(s.menu_sel, 9);
        s.menu_move(0, 1);
        s.menu_move(1, 0);
        assert_eq!(s.menu_sel, 20, "the second column is one shorter");
        s.calm = true;
        s.toggle_menu();
        s.toggle_menu();
        (0..50).for_each(|_| s.menu_move(1, 1));
        assert!(s.menu_entries()[s.menu_sel].calm);
    }

    #[test]
    fn tutorial_runs_start_to_finish() {
        let mut s = Sim::new(0.47, Meta::load(None));
        let amber = s.meta.amber;
        s.hint(Hint::Copy);
        assert!(s.meta.toasts.is_empty(), "no hints during the tutorial");
        (0..LESSON_KEYS).for_each(|_| s.lesson_key());
        assert_eq!(s.meta.tutorial, 1);
        s.lesson_cookie();
        assert!(s.meta.pull().is_some());
        assert!(s.meta.amber >= amber, "the first egg is free");
        assert_eq!(s.meta.tutorial, 3);
        s.toggle_menu();
        assert_eq!(s.meta.tutorial, DONE);
        s.hint(Hint::Copy);
        s.hint(Hint::Copy);
        assert_eq!(s.meta.toasts.len(), 1);
    }
}
