//! Physics for text. Written with a straight face.
mod guide;
mod guilt;
mod inventory;
mod leaderboard;
mod motion;
mod offers;
mod poster;
pub use guide::{Action, Hint, ACTIONS};

use crate::audio::{Audio, Sfx};
use crate::gpu::{Globals, Instance};
use crate::mesh::{Library, CHIPS, COOKIE, CUBE, METEOR, REX};
use crate::meta::{Habit, Kind, Meta, Sale, Stat, Ware, AD_REWARD, DISCOVERIES, DISCOVERY_REWARD, DONE, ITEMS, PULL_COST, QUESTS, RARITY, SHOP, TIERS, UPGRADES};
use crate::pictures::{climbed, glide, is_mark, Shown};
use crate::term::Term;
use glam::{vec3, vec4, EulerRot, Mat4, Quat, Vec3};
use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};

pub const MATERIALS: [&str; 8] = ["CHROME", "GOLD", "GLASS", "MEAT", "SENSIBLE MATTE", "CHEESE", "LAVA", "HOLOGRAM"];
const MAX_DEBRIS: usize = 7000;
const FALL_TIME: f32 = 0.15;
/// A full-screen program that has redrawn this often, minus a bit for every second, is a game or a cartoon.
const PLAYING: f32 = 2.5;
const IDLE_AFTER: f32 = 45.0;

struct Rng(u32);
impl Rng {
    fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
    fn s(&mut self) -> f32 {
        self.f() * 2.0 - 1.0
    }
    fn v(&mut self) -> Vec3 {
        vec3(self.s(), self.s(), self.s())
    }
}

#[derive(Clone, Copy)]
struct Cell {
    ch: char,
    mesh: Option<u32>,
    fg: [f32; 3],
    bg: Option<[f32; 3]>,
    ul: bool,
    off: Vec3,
    vel: Vec3,
    rot: Vec3,
    rvel: Vec3,
    heat: f32,
    seed: f32,
    delay: f32,
    /// Seconds until a freshly typed letter hits the ground. 0 = landed.
    fall: f32,
    from: Vec3,
}

const EMPTY: Cell = Cell {
    ch: ' ',
    mesh: None,
    fg: [1.0; 3],
    bg: None,
    ul: false,
    off: Vec3::ZERO,
    vel: Vec3::ZERO,
    rot: Vec3::ZERO,
    rvel: Vec3::ZERO,
    heat: 0.0,
    seed: 0.0,
    delay: 0.0,
    fall: 0.0,
    from: Vec3::ZERO,
};

struct Debris {
    mesh: u32,
    pos: Vec3,
    vel: Vec3,
    rot: Quat,
    spin: Vec3,
    scale: f32,
    color: [f32; 3],
    glow: f32,
    life: f32,
    /// Negative gravity makes it fire.
    grav: f32,
}

struct Meteor {
    t: f32,
    target: Vec3,
    from: Vec3,
}

struct Popup {
    text: String,
    t: f32,
    color: [f32; 3],
}

/// An amber egg, about to disappoint someone.
struct Reveal {
    t: f32,
    item: usize,
    refund: Option<u64>,
}
const HATCH: f32 = 1.5;

struct Ad {
    t: f32,
    which: usize,
    /// The close button, and where it is running to.
    x: Vec3,
    x_goal: Vec3,
    dodges: u32,
}
const AD_LEN: f32 = 15.0;
/// After this many dodges the close button is too tired to run.
const AD_STAMINA: u32 = 5;
const PANEL_Z: f32 = 4.0;
const COMBO_SHOWS: u32 = 5;
// (title, tagline). None of these exist. Please do not make them.
const ADS: [(&str, &str); 5] = [
    ("MERGE CONFLICT SAGA", "ONLY 1% CAN REACH THE MAIN BRANCH"),
    ("IDLE DAEMON TYCOON", "HE FORKED. YOU WON'T BELIEVE THE CHILD PROCESS"),
    ("SUDOKU BUT WITH SUDO", "MY IQ IS 200 AND I AM ROOT"),
    ("DINO DENTIST 3D", "WHY ARE THE ARMS SO SMALL? SATISFYING ASMR"),
    ("REGEX CRUSH", "DOCTORS HATE THIS ONE BACKREFERENCE"),
];

/// Panels the user opens on purpose. One at a time.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Panel {
    Menu,
    Pass,
    Shop,
    Inventory,
    Leaderboard,
    Pack,
}

pub struct Sim {
    /// On the screen, with `at` in world units.
    pub pictures: Vec<Shown>,
    pub rows: usize,
    pub cols: usize,
    pub calm: bool,
    /// Running inside another terminal, which changes the keys.
    pub in_tab: bool,
    pub material: usize,
    pub meta: Meta,
    popups: VecDeque<(String, [f32; 3])>,
    toast: Option<(String, f32)>,
    reveal: Option<Reveal>,
    ad: Option<Ad>,
    open: Option<Panel>,
    inv_tab: usize,
    inv_sel: usize,
    /// (week, best place seen), so each overtake is announced once.
    best_place: (i64, usize),
    offers: offers::Offers,
    guilt: guilt::Guilt,
    menu_sel: usize,
    pub muted: bool,
    /// A full-screen app is running.
    alt: bool,
    /// How much a full-screen program has been redrawing lately. See `PLAYING`.
    churn: f32,
    /// How far back in the history we were looking.
    back: usize,
    lesson_keys: u32,
    lesson_t: f32,
    /// Did the current command fail, and how many have in a row.
    erred: bool,
    /// The last command has not been called off yet. See `call_off`.
    hopeful: bool,
    err_run: u32,
    shop_sel: usize,
    /// 0 = stuff, 1 = cookie upgrades
    shop_tab: usize,
    /// Recoil after a click, 1 down to 0.
    cookie_hit: f32,
    /// Seconds until the next golden cookie; negative while one is out.
    golden: f32,
    /// "+0.2" texts drifting off the cookie.
    floaters: Vec<(String, Vec3, f32)>,
    mouse: [f32; 2],
    /// Text to light up: from one gap between letters to another, as (row, column) on the screen.
    pub selected: Option<((i32, u16), (i32, u16))>,
    view: (Mat4, Vec3),
    in_vim: u8,
    day_t: f32,
    pub hud: String,
    cw: f32,
    cells: Vec<Cell>,
    debris: Vec<Debris>,
    meteors: Vec<Meteor>,
    popup: Option<Popup>,
    shocks: [(Vec3, f32, f32); 4],
    hole: f32,
    disco: f32,
    shake: f32,
    time: f32,
    idle: f32,
    combo: u32,
    combo_t: f32,
    rex: Vec3,
    rex_vel: Vec3,
    rex_yaw: f32,
    rex_hop: f32,
    rex_roar: f32,
    rex_dead: f32,
    fail_cd: f32,
    bells: u32,
    cursor: (usize, usize, bool),
    rng: Rng,
}

const BASE16: [u32; 16] = [
    0x3a3f55, 0xff3b4e, 0x3dff7c, 0xffd23d, 0x4d8dff, 0xf04dff, 0x34e8ff, 0xd8def0, 0x7b86a8, 0xff7480, 0x8bffb0, 0xffe58a,
    0x8ab4ff, 0xf79bff, 0x9bf5ff, 0xffffff,
];
fn rgb(r: u8, g: u8, b: u8) -> [f32; 3] {
    [r, g, b].map(|c| (c as f32 / 255.0).powf(2.2))
}
fn hex(h: u32) -> [f32; 3] {
    rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
}
fn color(c: vt100::Color, bold: bool) -> Option<[f32; 3]> {
    Some(match c {
        vt100::Color::Default => return None,
        vt100::Color::Rgb(r, g, b) => rgb(r, g, b),
        vt100::Color::Idx(i) if i < 16 => hex(BASE16[if bold && i < 8 { i + 8 } else { i } as usize]),
        vt100::Color::Idx(i) if i < 232 => {
            let i = i - 16;
            let l = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            rgb(l(i / 36), l(i / 6 % 6), l(i % 6))
        }
        vt100::Color::Idx(i) => {
            let v = 8 + (i - 232) * 10;
            rgb(v, v, v)
        }
    })
}
const FG: [f32; 3] = [0.72, 0.82, 1.0];
const FIRE: [f32; 3] = [1.0, 0.25, 0.03];
const RARITY_COLORS: [[f32; 3]; 4] = [[0.55, 0.6, 0.7], [0.1, 0.45, 1.0], [0.75, 0.12, 1.0], [1.0, 0.6, 0.05]];
const BAD_WORDS: [&str; 7] = [
    "error", "exception", "fatal:", "failed", "panicked", "traceback", "cannot find",
];

/// Is this (lower case) line a shell saying that there is no such command? They all put it differently.
fn unknown_command(line: &str) -> bool {
    // PowerShell and cmd, bash and zsh, fish, and the note our web version leaves for things apt can install.
    ["not recognized", "command not found", "unknown command", "not found, but can be installed"].iter().any(|w| line.contains(w))
        // BusyBox and dash.
        || line.trim_end().ends_with(": not found")
}

impl Sim {
    pub fn new(cw: f32, meta: Meta) -> Self {
        Sim {
            rows: 0,
            cols: 0,
            calm: false,
            in_tab: false,
            pictures: vec![],
            material: meta.material,
            offers: offers::Offers::new(&meta),
            guilt: guilt::Guilt::new(),
            meta,
            popups: VecDeque::new(),
            toast: None,
            reveal: None,
            ad: None,
            open: None,
            inv_tab: 0,
            inv_sel: 0,
            best_place: (0, 0),
            menu_sel: 0,
            muted: false,
            alt: false,
            churn: 0.0,
            back: 0,
            lesson_keys: 0,
            lesson_t: 0.0,
            erred: false,
            hopeful: false,
            err_run: 0,
            shop_sel: 0,
            shop_tab: 0,
            cookie_hit: 0.0,
            golden: 240.0,
            floaters: vec![],
            mouse: [-1.0; 2],
            selected: None,
            view: (Mat4::IDENTITY, Vec3::Z * 40.0),
            in_vim: 0,
            day_t: 0.0,
            hud: String::new(),
            cw,
            cells: vec![],
            debris: vec![],
            meteors: vec![],
            popup: None,
            shocks: [(Vec3::ZERO, 9.0, 0.0); 4],
            hole: 0.0,
            disco: 0.0,
            shake: 0.0,
            time: 0.0,
            idle: 0.0,
            combo: 0,
            combo_t: 0.0,
            rex: vec3(0.0, 30.0, 10.0),
            rex_vel: Vec3::ZERO,
            rex_yaw: 0.0,
            rex_hop: 0.0,
            rex_roar: 0.0,
            rex_dead: 0.0,
            fail_cd: 0.0,
            bells: 0,
            cursor: (0, 0, true),
            rng: Rng(0xD1_4054),
        }
    }

    fn home(&self, r: usize, c: usize) -> Vec3 {
        vec3(
            (c as f32 + 0.5 - self.cols as f32 / 2.0) * self.cw,
            self.rows as f32 / 2.0 - r as f32 - 0.5,
            0.0,
        )
    }

    fn cursor_pos(&self) -> Vec3 {
        self.home(self.cursor.0, self.cursor.1)
    }

    pub fn popup(&mut self, text: &str, color: [f32; 3]) {
        if !self.calm {
            self.popup = Some(Popup { text: text.into(), t: 0.0, color });
        }
    }

    /// Like popup, but waits its turn.
    fn popup_later(&mut self, text: String, color: [f32; 3]) {
        if !self.calm && self.popups.len() < 4 {
            self.popups.push_back((text, color));
        }
    }

    /// Fossil Pull.
    pub fn pull(&mut self, audio: &Audio) {
        if self.calm || self.reveal.is_some() {
            return;
        }
        self.close_panels();
        match self.meta.pull() {
            Some(p) => {
                self.did(Habit::Egg);
                self.popup = None;
                self.reveal = Some(Reveal { t: 0.0, item: p.item, refund: p.refund });
                audio.play(Sfx::Suck, 1.3);
            }
            None => {
                self.popup(&format!("{PULL_COST} AMBER, PLEASE"), FIRE);
                audio.play(Sfx::Trombone, 1.0);
            }
        }
    }

    pub fn show_ad(&mut self) {
        if !self.calm && self.ad.is_none() && self.reveal.is_none() {
            self.close_panels();
            let which = (self.rng.f() * ADS.len() as f32) as usize % ADS.len();
            let (w, h) = self.panel_half();
            let x = vec3(w - 0.8, h - 0.8, PANEL_Z + 0.5);
            self.ad = Some(Ad { t: 0.0, which, x, x_goal: x, dodges: 0 });
        }
    }

    /// Open a panel, or close it if it is the one already open.
    pub fn toggle(&mut self, p: Panel) {
        // Calm mode keeps the useful ones.
        if self.calm && !matches!(p, Panel::Menu | Panel::Inventory) {
            return;
        }
        let open = self.open != Some(p);
        self.close_panels();
        if open {
            self.open = Some(p);
            if p == Panel::Inventory {
                self.show_shelf(self.inv_tab);
            }
        }
    }

    pub fn is_open(&self, p: Panel) -> bool {
        self.open == Some(p)
    }
    pub fn opened(&self) -> Option<Panel> {
        self.open
    }

    fn close_panels(&mut self) {
        (self.ad, self.open) = (None, None);
    }

    pub fn panel_open(&self) -> bool {
        self.ad.is_some() || self.open.is_some()
    }

    /// Panels the user opened on purpose, which may therefore borrow a few keys.
    pub fn close_opened(&mut self) -> bool {
        self.open.take().is_some()
    }

    pub fn shop_move(&mut self, d: isize) {
        self.shop_sel = (self.shop_sel + self.shop_len() * 2).wrapping_add_signed(d) % self.shop_len();
    }

    pub fn shop_flip(&mut self) {
        (self.shop_tab, self.shop_sel) = (1 - self.shop_tab, 0);
    }

    fn shop_len(&self) -> usize {
        if self.shop_tab == 0 { SHOP.len() } else { UPGRADES.len() }
    }

    fn cookie_pos(&self) -> Vec3 {
        vec3(self.cols as f32 * self.cw / 2.0 - 0.9, -(self.rows as f32) / 2.0 - 0.7, 0.5)
    }

    fn is_golden(&self) -> bool {
        self.golden < 0.0
    }

    fn over_cookie(&self) -> bool {
        let p = self.cookie_pos();
        self.mouse_at(p.z).distance(p) < 0.95
    }

    /// Returns false if the mouse was somewhere more productive.
    fn click_cookie(&mut self, audio: &Audio) -> bool {
        let p = self.cookie_pos();
        if self.calm || !self.over_cookie() {
            return false;
        }
        self.lesson_cookie();
        self.did(Habit::Cookie);
        let gold = self.is_golden();
        let x = self.meta.click_cookie(gold);
        self.cookie_hit = 1.0;
        let j = self.rng.s() * 0.6;
        let text = if x < 100.0 { format!("+{x:.1}") } else { format!("+{}", commas(x as u64)) };
        if self.floaters.len() < 24 {
            self.floaters.push((text, p + vec3(j, 0.9, 0.6), 0.0));
        }
        self.sparks(p + Vec3::Z * 0.4, if gold { 200 } else { 6 }, if gold { 14.0 } else { 4.0 }, [0.7, 0.35, 0.1]);
        audio.play(Sfx::Crunch, 0.85 + self.rng.f() * 0.4);
        if gold {
            self.golden = 240.0 + 360.0 * self.rng.f();
            self.shock(p, 1.5);
            self.popup("GOLDEN COOKIE", [1.0, 0.65, 0.08]);
            audio.play(Sfx::Stab, 1.5);
        }
        true
    }

    /// Centre height and size of a shop row.
    fn shop_row(&self, i: usize) -> (f32, f32) {
        let (_, h) = self.panel_half();
        let row = h * 1.32 / SHOP.len() as f32;
        (h * 0.44 - i as f32 * row, row)
    }

    pub fn shop_buy(&mut self, audio: &Audio) {
        if self.shop_tab == 1 {
            match self.meta.buy_upgrade(self.shop_sel) {
                Sale::TooPoor(days) => self.too_poor(days, audio),
                _ => {
                    // No fanfare: these are meant to be bought by the dozen.
                    self.cookie_hit = 1.0;
                    audio.play(Sfx::Pop, 0.8);
                    audio.play(Sfx::Crunch, 0.7);
                }
            }
            return;
        }
        let it = &SHOP[self.shop_sel];
        match self.meta.shop(self.shop_sel) {
            Sale::Bought => {
                self.close_panels();
                self.popup(if it.price >= 1_000_000 { "WAS IT WORTH IT" } else { "SOLD" }, [1.0, 0.6, 0.1]);
                self.sparks(vec3(0.0, 0.0, 5.0), 300, 14.0, [1.0, 0.6, 0.1]);
                self.earthquake(0.8);
                audio.play(Sfx::Boom, 1.2);
                audio.play(Sfx::Stab, 1.0);
            }
            Sale::Equipped => self.meta.toasts.push_back(format!("EQUIPPED {}", it.name)),
            Sale::Removed => self.meta.toasts.push_back(format!("REMOVED {}", it.name)),
            Sale::TooPoor(days) => self.too_poor(days, audio),
        }
        // Let them hear what they paid for.
        if self.meta.using(self.shop_sel) {
            if let Ware::Clack(Some(s)) = it.ware {
                audio.play(s, 1.0);
            }
        }
    }

    fn too_poor(&mut self, days: u64, audio: &Audio) {
                let eta = if days >= 730 { format!("{} YEARS", days / 365) } else { format!("{days} DAY{}", if days == 1 { "" } else { "S" }) };
                self.popup(&format!("COME BACK IN {eta}"), FIRE);
                audio.play(Sfx::Trombone, 1.0);
    }

    /// Close whatever is in the way. Always works, unlike the X.
    pub fn dismiss(&mut self) {
        if self.ad.take().is_some() {
            self.meta.toasts.push_back("AD SKIPPED. OUR SPONSORS ARE CRYING.".into());
        } else if !self.panel_open() {
            self.skip_tutorial();
        }
        self.hush();
        self.close_panels();
        self.popups.clear();
        self.popup = None;
    }

    fn end_ad(&mut self) {
        self.ad = None;
        self.meta.amber += AD_REWARD;
        self.meta.toasts.push_back(format!("THANKS FOR WATCHING: +{AD_REWARD} AMBER"));
    }

    /// Half width and height of an overlay panel.
    fn panel_half(&self) -> (f32, f32) {
        (self.cols as f32 * self.cw * 0.40, self.rows as f32 * 0.38)
    }

    pub fn set_mouse(&mut self, uv: [f32; 2]) {
        self.mouse = uv;
    }

    /// Where the mouse touches the plane that overlays live on.
    fn mouse_at(&self, z: f32) -> Vec3 {
        let (inv, eye) = self.view;
        let far = inv.project_point3(vec3(self.mouse[0] * 2.0 - 1.0, 1.0 - self.mouse[1] * 2.0, 1.0));
        let d = far - eye;
        eye + d * ((z - eye.z) / d.z)
    }

    /// Whether a click here means something, rather than being about the text underneath.
    pub fn wants_click(&self) -> bool {
        self.panel_open() || self.click_bar().is_some() || (!self.calm && self.over_cookie())
    }

    /// The row under the mouse, and how far along it, in letters.
    pub fn pointed(&self) -> (i32, f32) {
        let (m, first) = (self.mouse_at(0.0), self.home(0, 0));
        let row = (first.y + 0.5 - m.y).floor().clamp(0.0, self.rows as f32 - 1.0);
        (row as i32, ((m.x - first.x) / self.cw + 0.5).clamp(0.0, self.cols as f32))
    }

    /// How far along and down the screen the mouse is, if it is on it.
    pub fn pointed_part(&self) -> Option<[f32; 2]> {
        let (m, first) = (self.mouse_at(0.0), self.home(0, 0));
        let at = [((m.x - first.x) / self.cw + 0.5) / self.cols as f32, (first.y + 0.5 - m.y) / self.rows as f32];
        at.iter().all(|x| (0.0..1.0).contains(x)).then_some(at)
    }

    /// Handles a left click, returning anything that needs more than the simulation to carry out.
    pub fn click(&mut self, audio: &Audio) -> Option<Action> {
        if let Some(a) = self.click_bar() {
            return Some(a);
        }
        if self.is_open(Panel::Menu) {
            return self.click_menu();
        }
        self.click_panels(audio);
        None
    }

    fn click_panels(&mut self, audio: &Audio) {
        let (_, h) = self.panel_half();
        let m = self.mouse_at(PANEL_Z + 0.5);
        if self.click_cookie(audio) {
            return;
        }
        let button = m.x.abs() < 6.0 && (m.y + h - 1.4).abs() < 1.0;
        if let Some(ad) = &self.ad {
            if ad.x.distance(m) < 1.1 {
                self.end_ad();
            } else if button {
                self.popup("THERE IS NO GAME", FIRE);
                audio.play(Sfx::Trombone, 1.1);
            }
        } else if self.is_open(Panel::Shop) {
            let m = self.mouse_at(PANEL_Z);
            if (m.y - h * 0.57).abs() < h * 0.05 {
                return self.shop_flip();
            }
            let hit = (0..self.shop_len()).find(|i| {
                let (y, row) = self.shop_row(*i);
                (m.y - y).abs() < row / 2.0 && m.x.abs() < self.panel_half().0
            });
            if let Some(i) = hit {
                self.shop_sel = i;
                self.shop_buy(audio);
            }
        } else if self.is_open(Panel::Inventory) {
            self.click_inventory(audio);
        } else if self.is_open(Panel::Pack) {
            self.click_pack(button, audio);
        } else if self.is_open(Panel::Leaderboard) && button {
            self.report(audio);
        } else if self.is_open(Panel::Pass) && button {
            self.popup("NO. GO OUTSIDE.", FIRE);
            audio.play(Sfx::Trombone, 0.9);
        }
    }

    fn step_meta(&mut self, dt: f32, audio: &Audio) {
        self.meta.bake(dt);
        self.step_guide(dt);
        self.step_offers(dt);
        self.step_guilt(dt);
        self.cookie_hit = (self.cookie_hit - dt * 6.0).max(0.0);
        self.golden -= dt;
        if self.golden < -13.0 {
            self.golden = 240.0 + 360.0 * self.rng.f(); // too slow
        }
        self.floaters.retain_mut(|f| {
            f.1.y += dt * 2.6;
            f.2 += dt;
            f.2 < 0.9
        });
        self.day_t -= dt;
        if self.day_t < 0.0 {
            self.day_t = 1.0;
            self.meta.check_day();
            self.step_board();
            self.meta.autosave();
        }
        for c in std::mem::take(&mut self.meta.cues) {
            if !self.calm {
                audio.play(c, 1.0);
            }
        }
        if let Some(a) = self.meta.announce.take() {
            self.popup_later(a, [1.0, 0.6, 0.1]);
        }
        if self.calm {
            self.meta.toasts.clear();
            self.toast = None;
            return;
        }
        if self.popup.is_none() && self.reveal.is_none() {
            if let Some((t, c)) = self.popups.pop_front() {
                self.popup(&t, c);
            }
        }
        if let Some(t) = &mut self.toast {
            t.1 += dt;
        }
        if self.toast.as_ref().is_none_or(|t| t.1 > toast_time(&t.0)) {
            self.toast = self.meta.toasts.pop_front().map(|t| (guide::keys(self.in_tab, &t), 0.0));
        }

        if let Some(r) = &mut self.reveal {
            r.t += dt;
            self.shake = self.shake.max(0.25 * r.t);
            if r.t >= HATCH {
                let (item, refund) = (r.item, r.refund);
                self.reveal = None;
                self.hatch(item, refund, audio);
            }
        }

        let m = self.mouse_at(PANEL_Z + 0.5);
        let (w, h) = self.panel_half();
        let (rx, ry) = (self.rng.s(), self.rng.s());
        if let Some(ad) = &mut self.ad {
            ad.t += dt;
            if ad.dodges < AD_STAMINA && ad.x.distance(m) < 2.2 && ad.x.distance(ad.x_goal) < 0.5 {
                ad.dodges += 1;
                // Flee to the half of the ad the mouse is not in.
                ad.x_goal.x = -m.x.signum() * (0.25 + 0.65 * rx.abs()) * w;
                ad.x_goal.y = ry * (h - 1.0);
                audio.play(Sfx::Pop, 1.4);
                if ad.dodges == AD_STAMINA {
                    self.meta.toasts.push_back("OK FINE, CLICK IT".into());
                }
            }
            ad.x = ad.x.lerp(ad.x_goal, 1.0 - (-14.0 * dt).exp());
            if ad.t > AD_LEN {
                self.end_ad();
            }
        }
    }

    fn hatch(&mut self, item: usize, refund: Option<u64>, audio: &Audio) {
        let it = &ITEMS[item];
        let col = RARITY_COLORS[it.rarity];
        // Try on new things, but a duplicate is no reason to change outfit.
        if refund.is_none() {
            self.meta.equip(item);
            self.material = self.meta.material;
        }
        let p = vec3(0.0, 0.0, 5.0);
        self.sparks(p, 120 + 160 * it.rarity, 9.0 + 5.0 * it.rarity as f32, col);
        self.shock(p, 0.8 + 0.5 * it.rarity as f32);
        self.kick(p, 6.0 + 4.0 * it.rarity as f32, 6.0 + 7.0 * it.rarity as f32);
        self.shake = 0.4 + 0.4 * it.rarity as f32;
        self.popup(it.name, col);
        if self.meta.owned.len() >= 2 {
            self.hint(Hint::Inventory);
        }
        self.meta.toasts.push_front(match refund {
            Some(r) => format!("{} DUPLICATE: +{r} AMBER", RARITY[it.rarity]),
            None => format!("NEW {}! {} PULLS TO GUARANTEED LEGENDARY", RARITY[it.rarity], self.meta.pity_left()),
        });
        audio.play(if it.rarity == 0 { Sfx::Pop } else { Sfx::Boom }, 1.2);
        if it.rarity >= 2 {
            audio.play(Sfx::Roar, 0.8);
        }
        if it.rarity == 3 {
            self.hole = 2.2;
            self.disco = 2.5;
        }
    }

    fn shock(&mut self, p: Vec3, strength: f32) {
        let i = (0..4).max_by(|a, b| self.shocks[*a].1.total_cmp(&self.shocks[*b].1)).unwrap();
        self.shocks[i] = (p, 0.0, strength);
    }

    /// Shove every letter near `p`.
    fn kick(&mut self, p: Vec3, radius: f32, power: f32) {
        for r in 0..self.rows {
            for c in 0..self.cols {
                let d = self.home(r, c) - p;
                let f = power * (-d.length_squared() / (radius * radius)).exp();
                if f > 0.02 {
                    let spin = self.rng.v();
                    let cell = &mut self.cells[r * self.cols + c];
                    cell.vel += d.normalize_or_zero() * f * 0.7 + Vec3::Z * f * 0.8;
                    cell.rvel += spin * f * 1.4;
                }
            }
        }
    }

    fn sparks(&mut self, p: Vec3, n: usize, speed: f32, color: [f32; 3]) {
        for _ in 0..n {
            if self.debris.len() >= MAX_DEBRIS {
                return;
            }
            let mut v = self.rng.v() * speed;
            v.z = v.z.abs();
            let (rot, spin) = (self.rng.v(), self.rng.v() * 14.0);
            let (s, l) = (0.04 + 0.08 * self.rng.f(), 0.3 + 0.7 * self.rng.f());
            self.debris.push(Debris {
                mesh: CUBE,
                pos: p,
                vel: v,
                rot: Quat::from_scaled_axis(rot * 3.0),
                spin,
                scale: s,
                color,
                glow: 3.0,
                life: l,
                grav: 14.0,
            });
        }
    }

    fn flame(&mut self, p: Vec3) {
        if self.debris.len() >= MAX_DEBRIS {
            return;
        }
        let hot = self.rng.f();
        let (j, v, spin) = (self.rng.v() * 0.2, self.rng.v() * 0.6, self.rng.v() * 6.0);
        self.debris.push(Debris {
            mesh: CUBE,
            pos: p + j,
            vel: v + Vec3::Y,
            rot: Quat::IDENTITY,
            spin,
            scale: 0.05 + 0.1 * hot,
            color: [1.0, 0.12 + 0.5 * hot, 0.02],
            glow: 2.5,
            life: 0.35 + 0.5 * hot,
            grav: -5.0,
        });
    }

    /// A letter has died. Give it a send-off.
    fn shatter(&mut self, r: usize, c: usize, old: Cell, speed: f32) {
        let Some(mesh) = old.mesh else { return };
        if self.debris.len() >= MAX_DEBRIS {
            return;
        }
        let vel = vec3(self.rng.s(), self.rng.f() * 1.2, self.rng.f()) * speed;
        let spin = self.rng.v() * 9.0;
        self.debris.push(Debris {
            mesh,
            pos: self.home(r, c) + old.off,
            vel,
            rot: Quat::from_euler(EulerRot::XYZ, old.rot.x, old.rot.y, old.rot.z),
            spin,
            scale: 1.0,
            color: old.fg,
            glow: 0.3 + old.heat,
            life: 1.6 + self.rng.f(),
            grav: 16.0,
        });
    }

    /// Copy the terminal screen into the physics world, reacting to whatever changed.
    pub fn sync(&mut self, term: &Term, lib: &mut Library, audio: &Audio) {
        let screen = term.parser.screen();
        let (rows, cols) = (term.rows as usize, term.cols as usize);
        let mut next = vec![EMPTY; rows * cols];
        for r in 0..rows {
            for c in 0..cols {
                let Some(s) = screen.cell(r as u16, c as u16) else { continue };
                let n = &mut next[r * cols + c];
                n.ch = s.contents().chars().next().unwrap_or(' ');
                // Part of a picture, which is drawn separately.
                if is_mark(n.ch) {
                    n.ch = ' ';
                    continue;
                }
                let mut fg = color(s.fgcolor(), s.bold()).unwrap_or(FG);
                // Black is what other terminals have behind everything anyway. Here that is the sky.
                let mut bg = color(s.bgcolor(), false).filter(|_| s.bgcolor() != vt100::Color::Idx(0));
                if s.inverse() {
                    let old = fg;
                    fg = bg.unwrap_or([0.01, 0.01, 0.03]);
                    bg = Some(old);
                }
                (n.fg, n.bg, n.ul) = (fg, bg, s.underline());
            }
        }
        let mut pictures = term.shown();
        for p in &mut pictures {
            let (x, y) = (|c: f32| (c - cols as f32 / 2.0) * self.cw, |r: f32| rows as f32 / 2.0 - r);
            p.at = [x(p.at[0]), y(p.at[1]), x(p.at[2]), y(p.at[3])];
        }
        let (cr, cc) = screen.cursor_position();
        self.cursor = (cr as usize, cc as usize, !screen.hide_cursor());
        if lib.comic != self.meta.comic {
            // Reload every letter in the new font.
            lib.comic = self.meta.comic;
            for c in &mut self.cells {
                c.mesh = lib.glyph(c.ch);
            }
            self.earthquake(0.6);
        }
        let alt = screen.alternate_screen();
        self.alt = alt;
        if alt {
            // Somebody is trying to work in a full-screen app. Even we have limits.
            self.close_panels();
        }
        self.in_vim = match (self.in_vim, alt) {
            (1, true) => 2,
            (2, false) => {
                self.meta.bump(Stat::VimEscapes);
                self.popup("YOU ESCAPED VIM", [0.2, 1.0, 0.35]);
                0
            }
            (s, _) => s,
        };
        let bells = term.parser.callbacks().0;
        if bells != self.bells {
            self.bells = bells;
            self.disco = 2.5;
        }

        let resized = (rows, cols) != (self.rows, self.cols);
        if resized {
            // Keep what still fits, then rattle it.
            let mut cells = vec![EMPTY; rows * cols];
            for r in 0..rows.min(self.rows) {
                for c in 0..cols.min(self.cols) {
                    cells[r * cols + c] = self.cells[r * self.cols + c];
                }
            }
            (self.rows, self.cols, self.cells) = (rows, cols, cells);
        }

        let row_text = |cells: &[Cell], r: usize| -> String {
            cells[r * cols..(r + 1) * cols].iter().map(|c| c.ch).collect::<String>().trim_end().to_string()
        };
        let old_rows: Vec<String> = (0..rows).map(|r| row_text(&self.cells, r)).collect();
        let new_rows: Vec<String> = (0..rows).map(|r| row_text(&next, r)).collect();

        let mut before = old_rows;
        // A picture knows exactly how far it went, and may not leave enough text to tell by.
        let climb = climbed(&self.pictures, &pictures).filter(|k| !alt && !resized && k.unsigned_abs() < rows as u32);
        let k = climb.unwrap_or_else(|| scrolled(&before, &new_rows));
        if !self.calm && !resized {
            glide(&self.pictures, &mut pictures, k);
        }
        self.pictures = pictures;
        if k != 0 {
            let n = k.unsigned_abs() as usize;
            if k > 0 {
                self.cells.drain(..n * cols);
                self.cells.resize(rows * cols, EMPTY);
                before.drain(..n);
                before.resize(rows, String::new());
            } else {
                self.cells.truncate((rows - n) * cols);
                self.cells.splice(..0, vec![EMPTY; n * cols]);
                before.truncate(rows - n);
                before.splice(..0, vec![String::new(); n]);
            }
            if !self.calm {
                for r in 0..rows {
                    for c in 0..cols {
                        let cell = &mut self.cells[r * cols + c];
                        cell.off.y -= k.clamp(-4, 4) as f32;
                        // Dominoes: a wave travels along each line.
                        cell.rvel.x -= k.signum() as f32 * (7.0 + 3.0 * (c as f32 * 0.35 + r as f32 * 0.7).sin());
                    }
                }
            }
        }

        let diff = |a: &Cell, b: &Cell| a.ch != b.ch;
        let changed = self.cells.iter().zip(&next).filter(|(a, b)| diff(a, b)).count();
        let small = changed <= 3 && !resized;
        let vanishing = self.cells.iter().zip(&next).filter(|(a, b)| a.ch != ' ' && b.ch == ' ').count();
        // Games and cartoons redraw all the time. What moved should be seen to move, and the rest had better hold still.
        // Typing changes one row, however fast.
        let watch = alt && !self.calm && !resized;
        let busy = (0..rows).filter(|r| (r * cols..(r + 1) * cols).any(|i| diff(&self.cells[i], &next[i]))).count() > 1;
        self.churn = if !alt { 0.0 } else { (self.churn + (watch && busy) as u8 as f32).min(PLAYING * 2.0) };
        let playing = watch && self.churn > PLAYING;
        let was = if watch && changed > 0 { self.cells.clone() } else { vec![] };
        let mut moved = vec![];
        let mut left = vec![false; was.len()];
        if !was.is_empty() {
            let text = |cells: &[Cell]| cells.iter().map(|c| c.ch).collect::<Vec<_>>();
            moved = motion::find(&text(&was), &text(&next), cols, playing);
            for (i, m) in moved.iter().enumerate() {
                if let Some((dr, dc)) = m {
                    left[(i as i32 - dr * cols as i32 - dc) as usize] = true;
                }
            }
        }
        let mut budget = if self.hole > 0.0 || vanishing * 2 > changed { MAX_DEBRIS } else { 250 };
        let mut n_new = 0;
        for i in 0..next.len() {
            let (r, c) = (i / cols, i % cols);
            let (old, new) = (self.cells[i], next[i]);
            let cell = &mut self.cells[i];
            (cell.fg, cell.bg, cell.ul) = (new.fg, new.bg, new.ul);
            if let Some(Some((dr, dc))) = moved.get(i) {
                // The same letter, seen from its new home.
                let it = was[(i as i32 - dr * cols as i32 - dc) as usize];
                let off = it.off + vec3(-dc as f32 * self.cw, *dr as f32, 0.0);
                *cell = Cell { fg: new.fg, bg: new.bg, ul: new.ul, off: off.clamp_length_max(4.0), ..it };
                continue;
            }
            if !diff(&old, &new) {
                continue;
            }
            cell.ch = new.ch;
            cell.mesh = lib.glyph(new.ch);
            if self.calm {
                *cell = Cell { ch: cell.ch, mesh: cell.mesh, fg: cell.fg, bg: cell.bg, ul: cell.ul, seed: self.rng.f(), ..EMPTY };
                continue;
            }
            if playing {
                let seed = if old.mesh.is_some() { old.seed } else { self.rng.f() };
                *cell = Cell { ch: cell.ch, mesh: cell.mesh, fg: cell.fg, bg: cell.bg, ul: cell.ul, seed, ..EMPTY };
                continue;
            }
            if cell.mesh.is_some() {
                n_new += 1;
                cell.seed = self.rng.f();
                cell.heat = 0.0;
                if small {
                    cell.fall = FALL_TIME;
                    cell.from = vec3(self.rng.s() * 9.0, 7.0 + self.rng.f() * 6.0, 17.0);
                    (cell.off, cell.vel) = (cell.from, Vec3::ZERO);
                    cell.rot = self.rng.v() * 3.0;
                } else {
                    // Bulk output flips in as a diagonal wave.
                    cell.delay = (c as f32 * 0.003 + r as f32 * 0.006).min(0.35);
                    cell.off = vec3(0.0, -0.4, -4.0);
                    cell.vel = Vec3::ZERO;
                    cell.rot = vec3(-2.6, self.rng.s() * 0.6, 0.0);
                    cell.rvel = Vec3::ZERO;
                }
            }
            if old.mesh.is_some() && !left.get(i).is_some_and(|l| *l) && budget > 0 && (new.ch == ' ' || small) {
                budget -= 1;
                self.shatter(r, c, old, if small { 7.0 } else { 4.0 });
                if small && new.ch == ' ' {
                    let p = self.home(r, c);
                    self.sparks(p, 22, 7.0, old.fg);
                    self.kick(p, 1.6, 5.0);
                    audio.play(Sfx::Pop, 0.8 + self.rng.f() * 0.5);
                }
            }
        }
        if !small && n_new > 40 {
            audio.play(Sfx::Pop, 0.5);
        }

        // Set fire to bad news. Looking back at old errors does not make them news.
        let back = screen.scrollback();
        let browsing = back > 0 || back != self.back;
        self.back = back;
        if !self.calm && !resized && !browsing && !screen.alternate_screen() {
            let (mut failed, mut unknown) = (false, false);
            for r in 0..rows {
                if r == self.cursor.0 || new_rows[r].is_empty() || new_rows[r] == before[r] {
                    continue;
                }
                let low = new_rows[r].to_lowercase();
                let line = &self.cells[r * cols..(r + 1) * cols];
                let (mut red, mut ink) = (0, 0);
                for c in line.iter().filter(|c| c.mesh.is_some()) {
                    ink += 1;
                    red += (c.fg[0] > 0.6 && c.fg[1] < 0.35 && c.fg[2] < 0.35) as i32;
                }
                let what = unknown_command(&low);
                unknown |= what;
                if what || BAD_WORDS.iter().any(|w| low.contains(w)) || red * 2 > ink {
                    failed = true;
                    for c in &mut self.cells[r * cols..(r + 1) * cols] {
                        c.heat = 1.0;
                    }
                }
            }
            if failed {
                self.meta.bump(Stat::Errors);
                if !self.erred {
                    self.erred = true;
                    self.err_run += 1;
                    if self.err_run == 3 {
                        self.hint(Hint::Calm);
                    }
                }
            }
            if unknown {
                self.call_off(audio);
            }
            if failed && self.fail_cd <= 0.0 && self.meteors.is_empty() {
                self.fail_cd = 3.0;
                self.shake = self.shake.max(0.5);
                let i = if unknown { 4 } else { (self.rng.f() * 5.0) as usize };
                self.popup(["SKILL ISSUE", "OOF", "WOW. OK.", "HAVE YOU TRIED NOT DOING THAT", "EMOTIONAL DAMAGE"][i], FIRE);
                audio.play(Sfx::Trombone, 1.0);
            }
        }
    }

    pub fn on_key(&mut self, backspace: bool) {
        if self.idle > IDLE_AFTER && !self.calm {
            self.shake = 0.6;
            let p = self.cursor_pos();
            self.shock(p, 1.0);
        }
        self.idle = 0.0;
        self.rex_hop = 1.0;
        self.meta.key();
        self.lesson_key();
        if backspace {
            self.meta.bump(Stat::Regrets);
            self.combo = 0;
            self.rex_roar = self.rex_roar.max(0.35);
        } else {
            self.combo += 1;
            self.combo_t = 1.2;
            match self.combo {
                50 => {
                    self.meta.bump(Stat::Combos);
                    self.popup("KEYBOARD WARRIOR", hex(0x34e8ff))
                }
                100 => self.popup("TOUCH GRASS", hex(0x3dff7c)),
                200 => self.popup("CARPAL TUNNEL SPEEDRUN", hex(0xf04dff)),
                _ => {}
            }
        }
    }

    /// Purely decorative reactions to a command. The shell does the real work.
    /// The show starts when Enter is pressed. If it turns out that there is no such command, like cls on Linux,
    /// then nothing was cleared or deleted, and there is nothing to celebrate.
    fn call_off(&mut self, audio: &Audio) {
        if std::mem::take(&mut self.hopeful) {
            self.hole = 0.0;
            self.meteors.clear();
            self.popup = None;
            audio.stop(Sfx::Suck);
        }
    }

    pub fn on_enter(&mut self, cmd: &str, audio: &Audio) {
        self.idle = 0.0;
        self.hopeful = true;
        let cmd = cmd.trim().to_lowercase();
        let first = cmd.split_whitespace().next().unwrap_or("");
        if !first.is_empty() {
            match first {
                "clear" | "cls" | "clear-host" => self.meta.bump(Stat::Holes),
                "rm" | "del" | "rmdir" | "rd" | "erase" | "remove-item" => {
                    self.did(Habit::Delete);
                    self.meta.bump(Stat::Meteors);
                }
                _ => {}
            }
            self.in_vim = ["vim", "vi", "nvim"].contains(&first) as u8;
            if !std::mem::take(&mut self.erred) {
                self.err_run = 0;
            }
            self.event_command(&cmd);
            if first == "sudo" {
                self.did(Habit::Sudo);
            } else if runs(&cmd, "git commit") {
                self.did(Habit::Commit);
            }
            // Nobody gets an ad in the middle of a lesson.
            if self.meta.command() && self.meta.tutorial == DONE {
                self.show_ad();
            }
            if self.meta.amber >= PULL_COST {
                self.hint(Hint::Pull);
            }
        }
        if self.calm {
            return;
        }
        let p = self.cursor_pos();
        self.shock(p, 0.6);
        self.rex_roar = 1.0;
        self.shake = self.shake.max(0.25);
        match first {
            "" => return,
            "clear" | "cls" | "clear-host" => return self.black_hole(audio),
            "rm" | "del" | "rmdir" | "rd" | "erase" | "remove-item" => return self.meteor(1),
            "sudo" => self.popup("NO GODS NO MASTERS", hex(0xffd23d)),
            "vim" | "vi" | "nvim" => self.popup("YOU WILL NEVER LEAVE", hex(0x3dff7c)),
            "emacs" => self.popup("NICE OPERATING SYSTEM", hex(0xf04dff)),
            "exit" | "logout" => self.popup("EXTINCTION EVENT", FIRE),
            "sl" => self.popup("CHOO CHOO", hex(0xffd23d)),
            "claude" => self.popup("IT BEGINS", hex(0xffa060)),
            _ => {}
        }
        if first == "git" && cmd.contains("push") {
            if cmd.contains("--force") || cmd.split_whitespace().any(|w| w == "-f") {
                self.popup("YOU MONSTER", FIRE);
                return self.meteor(6);
            }
            self.rocket(self.cursor.0);
            self.popup("SHIPPED", hex(0x34e8ff));
        }
        if ["npm", "pnpm", "yarn"].contains(&first) && cmd.contains(" i") {
            self.popup("NODE_MODULES APPROACHES", hex(0xff3b4e));
            self.hole = 2.2;
            audio.play(Sfx::Suck, 0.7);
            return;
        }
        if self.rng.f() < 0.3 || first == "sudo" {
            audio.play(Sfx::Roar, 0.9 + self.rng.f() * 0.3);
        }
    }

    pub fn black_hole(&mut self, audio: &Audio) {
        if !self.calm {
            self.hole = 2.2;
            audio.play(Sfx::Suck, 1.0);
        }
    }

    pub fn meteor(&mut self, n: usize) {
        if self.calm {
            return;
        }
        for i in 0..n {
            let mut target = self.cursor_pos();
            if n > 1 {
                target.x = self.rng.s() * self.cols as f32 * self.cw * 0.45;
                target.y = self.rng.s() * self.rows as f32 * 0.4;
            }
            // Always cross the screen: come in from whichever side is further away.
            let side = if target.x > 0.0 { -1.0 } else { 1.0 };
            let from = target + vec3(side * (22.0 + 6.0 * self.rng.s()), 20.0, 14.0);
            self.meteors.push(Meteor { t: -0.22 * i as f32, target, from });
        }
    }

    pub fn earthquake(&mut self, power: f32) {
        if self.calm {
            return;
        }
        self.shake = self.shake.max(power);
        for i in 0..self.cells.len() {
            let (a, b) = (self.rng.v(), self.rng.v());
            self.cells[i].vel += a * 9.0 * power;
            self.cells[i].rvel += b * 12.0 * power;
        }
    }

    fn rocket(&mut self, r: usize) {
        for c in 0..self.cols {
            let v = 26.0 + 14.0 * self.rng.f();
            let cell = &mut self.cells[r * self.cols + c];
            if cell.mesh.is_some() {
                cell.vel += vec3(0.0, v * 1.6, v * 0.4);
                cell.heat = 0.8;
            }
        }
        self.shake = self.shake.max(0.6);
    }

    /// How hard the orchestra should be going right now.
    pub fn mix(&self) -> [f32; 3] {
        if self.calm {
            return [0.55, 0.0, 0.0];
        }
        if self.idle > IDLE_AFTER {
            return [1.0, 0.25, 0.0];
        }
        let busy = (1.0 - self.idle / 12.0).max(0.0) * 0.2;
        let drama = self.combo as f32 / 50.0 + self.shake * 0.5 + self.hole * 0.3 + self.meteors.len() as f32 * 0.4 + self.reveal.is_some() as u8 as f32;
        let hot = (busy + drama).min(1.0);
        [0.85, 0.6 + 0.35 * hot, 0.5 + 0.6 * hot]
    }

    pub fn add_meta_hud(&mut self) {
        if self.calm {
            self.hud = "CALM MODE".into();
        } else {
            let m = &self.meta;
            self.hud += &format!("  {} AMBER  DAY {}  TIER {}", commas(m.amber), m.streak, m.tier());
        }
    }

    pub fn toggle_calm(&mut self) {
        self.calm = !self.calm;
        if self.calm {
            self.debris.clear();
            self.meteors.clear();
            self.popup = None;
            self.popups.clear();
            self.reveal = None;
            self.close_panels();
            (self.hole, self.disco, self.shake, self.rex_roar, self.rex_dead) = (0.0, 0.0, 0.0, 0.0, 0.0);
            self.shocks = [(Vec3::ZERO, 9.0, 0.0); 4];
            for c in &mut self.cells {
                (c.off, c.vel, c.rot, c.rvel) = (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
                (c.heat, c.delay, c.fall) = (0.0, 0.0, 0.0);
            }
        }
    }

    pub fn update(&mut self, dt: f32, audio: &Audio) {
        // Cinematic framerates still need stable springs.
        let dt = dt.min(0.1);
        let n = (dt / 0.017).ceil().max(1.0);
        for _ in 0..n as usize {
            self.step(dt / n, audio);
        }
    }

    fn step(&mut self, dt: f32, audio: &Audio) {
        self.time += dt;
        self.step_meta(dt, audio);
        self.idle += dt;
        self.hole = (self.hole - dt).max(0.0);
        self.disco = (self.disco - dt).max(0.0);
        self.fail_cd -= dt;
        self.shake *= (-4.5 * dt).exp();
        self.combo_t -= dt;
        if self.combo_t < 0.0 {
            self.combo = 0;
        }
        for s in &mut self.shocks {
            s.1 += dt;
        }
        if let Some(p) = &mut self.popup {
            p.t += dt;
            if p.t > 1.7 {
                self.popup = None;
            }
        }

        self.churn = (self.churn - dt * 1.5).max(0.0);

        // The same spring as the letters have.
        for p in &mut self.pictures {
            p.vel -= (p.off * 190.0 + p.vel * 15.0) * dt;
            p.off += p.vel * dt;
        }

        let hole = self.hole_strength();
        let drifting = self.idle > IDLE_AFTER && !self.calm;
        let mut landed = vec![];
        let mut burning = vec![];
        for i in 0..self.cells.len() {
            let (r, c) = (i / self.cols, i % self.cols);
            let home = self.home(r, c);
            let cell = &mut self.cells[i];
            if cell.mesh.is_none() {
                (cell.off, cell.vel, cell.rot, cell.rvel, cell.heat) = (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, 0.0);
                continue;
            }
            if cell.delay > 0.0 {
                cell.delay -= dt;
                continue;
            }
            if cell.fall > 0.0 {
                cell.fall -= dt;
                let k = (cell.fall / FALL_TIME).max(0.0);
                cell.off = cell.from * k;
                cell.rot *= 0.75;
                if cell.fall <= 0.0 {
                    cell.off = Vec3::ZERO;
                    cell.vel = vec3(0.0, 0.0, -7.0);
                    landed.push((home, cell.fg));
                }
                continue;
            }
            let (k, damp) = if drifting { (0.25, 0.15) } else { (190.0, 15.0) };
            let mut acc = -cell.off * k - cell.vel * damp;
            let mut racc = -cell.rot * k * 0.8 - cell.rvel * damp * 0.7;
            if drifting {
                let s = cell.seed * TAU;
                acc += vec3((self.time * 0.5 + s).sin(), (self.time * 0.4 + s * 3.0).cos(), (self.time * 0.3 + s * 5.0).sin() + 0.6) * 1.1;
                racc += vec3(s.sin(), (s * 2.0).cos(), (s * 3.0).sin()) * 0.5;
            }
            if hole > 0.0 {
                let p = home + cell.off;
                acc += (vec3(0.0, 0.0, 3.0) - p).normalize_or_zero() * 260.0 * hole + vec3(-p.y, p.x, 0.0) * 9.0 * hole;
                racc.z += 120.0 * hole;
            }
            cell.vel += acc * dt;
            cell.rvel += racc * dt;
            cell.off += cell.vel * dt;
            cell.rot += cell.rvel * dt;
            if cell.heat > 0.0 {
                cell.heat = (cell.heat - dt * 0.28).max(0.0);
                burning.push((home + cell.off, cell.heat));
            }
        }
        let boost = 1.0 + (self.combo as f32 / 40.0).min(1.5);
        for (p, col) in landed {
            self.shock(p, 0.18 * boost);
            self.kick(p, 1.3 * boost, 5.0 * boost);
            self.sparks(p - Vec3::Y * 0.3, (8.0 * boost) as usize, 6.0, col);
            self.shake = self.shake.max(0.10 * boost);
            let sound = match self.meta.clack.map(|i| SHOP[i].ware) {
                Some(Ware::Clack(s)) => s,
                _ => Some(Sfx::Thud),
            };
            if let Some(s) = sound {
                audio.play(s, 0.9 + self.rng.f() * 0.25 + (self.combo as f32 * 0.004).min(0.5));
            }
        }
        for (p, h) in burning {
            if self.rng.f() < h * dt * 5.0 {
                self.flame(p);
            }
        }

        // Meteors
        let mut hits = vec![];
        let mut trail = vec![];
        self.meteors.retain_mut(|m| {
            m.t += dt / 0.85;
            if m.t > 0.0 {
                trail.push(m.from.lerp(m.target, m.t * m.t));
            }
            if m.t >= 1.0 {
                hits.push(m.target);
            }
            m.t < 1.0
        });
        for p in trail {
            for _ in 0..5 {
                let j = self.rng.v() * 0.8;
                self.flame(p + j);
            }
        }
        for p in hits {
            self.shock(p, 2.6);
            self.kick(p, 11.0, 34.0);
            self.sparks(p, 260, 20.0, FIRE);
            self.shake = 1.7;
            self.rex_dead = 1.4;
            if self.popup.as_ref().is_none_or(|p| p.text != "YOU MONSTER") {
                self.popup("DELETED WITH PREJUDICE", FIRE);
            }
            for i in 0..self.cells.len() {
                let d = self.home(i / self.cols, i % self.cols).distance(p);
                let c = &mut self.cells[i];
                c.heat = c.heat.max(0.9 - d * 0.12);
            }
            audio.play(Sfx::Boom, 1.0);
        }

        // Loose junk
        let floor = -(self.rows as f32) / 2.0 - 1.2;
        self.debris.retain_mut(|d| {
            d.life -= dt;
            if hole > 0.0 && d.grav > 0.0 {
                let to = vec3(0.0, 0.0, 3.0) - d.pos;
                let r = to.length();
                d.vel += (to / r.max(0.1) * 95.0 + vec3(to.y, -to.x, 0.0) * 5.0) * hole * dt;
                d.vel *= (-1.8 * dt).exp();
                d.life = d.life.max(0.3);
                if r < 1.6 {
                    return false; // spaghettified
                }
            } else {
                d.vel.y -= d.grav * dt;
                if d.pos.y < floor && d.vel.y < 0.0 {
                    d.vel.y *= -0.45;
                    d.vel.x *= 0.7;
                    d.spin *= 0.6;
                }
            }
            d.pos += d.vel * dt;
            d.rot = Quat::from_scaled_axis(d.spin * dt) * d.rot;
            d.life > 0.0
        });

        // The cursor
        let (r, c, _) = self.cursor;
        let occupied = self.cells.get(r * self.cols + c).is_some_and(|c| c.mesh.is_some());
        let goal = self.home(r, c) + vec3(self.cw * 0.45, if occupied { 0.75 } else { 0.0 }, 0.25);
        let acc = (goal - self.rex) * 320.0 - self.rex_vel * 26.0;
        self.rex_vel += acc * dt;
        self.rex += self.rex_vel * dt;
        if self.calm {
            (self.rex, self.rex_vel) = (goal, Vec3::ZERO);
        }
        let want = if self.rex_vel.x < -3.0 { PI } else { 0.0 };
        self.rex_yaw += (want - self.rex_yaw) * (14.0 * dt).min(1.0);
        self.rex_hop = (self.rex_hop - dt * 5.0).max(0.0);
        self.rex_roar = (self.rex_roar - dt * 1.6).max(0.0);
        self.rex_dead = (self.rex_dead - dt).max(0.0);
    }

    fn hole_strength(&self) -> f32 {
        let age = 2.2 - self.hole;
        if self.hole <= 0.0 { 0.0 } else { (age / 0.35).min(1.0) * (self.hole / 0.3).min(1.0) }
    }

    fn text(&self, out: &mut Vec<Vec<Instance>>, lib: &mut Library, s: &str, center: Vec3, size: f32, rot: Quat, col: [f32; 3], glow: f32, mat: f32) {
        let n = s.chars().count() as f32;
        for (i, ch) in s.chars().enumerate() {
            if let Some(m) = lib.glyph(ch) {
                let x = (i as f32 - (n - 1.0) / 2.0) * self.cw * size;
                let wob = (self.time * 9.0 + i as f32 * 0.6).sin() * 0.05 * size;
                let inst = Instance {
                    pos: (center + rot * vec3(x, if self.calm { 0.0 } else { wob }, 0.0)).into(),
                    mat,
                    rot: rot.into(),
                    scale: [size; 3],
                    seed: i as f32 / n,
                    color: col,
                    glow,
                };
                put(out, m, inst);
            }
        }
    }

    /// A screen full of letters, to see how the GPU copes. Much more work than an empty one.
    pub fn rehearsal(&mut self, lib: &mut Library) -> Vec<Vec<Instance>> {
        let glyphs: Vec<u32> = "TYRANNOSAURUS".chars().filter_map(|c| lib.glyph(c)).collect();
        let mut out = vec![vec![]; lib.meshes.len()];
        for i in 0..self.rows * self.cols {
            let Some(m) = glyphs.get(i % glyphs.len().max(1)) else { break };
            out[*m as usize].push(Instance {
                pos: self.home(i / self.cols, i % self.cols).into(),
                mat: self.material as f32,
                rot: Quat::IDENTITY.into(),
                scale: [1.0; 3],
                seed: 0.5,
                color: [0.7; 3],
                glow: 0.14,
            });
        }
        out
    }

    pub fn instances(&mut self, lib: &mut Library) -> Vec<Vec<Instance>> {
        let mut out: Vec<Vec<Instance>> = vec![vec![]; lib.meshes.len()];
        let mat = self.material as f32;
        for i in 0..self.cells.len() {
            let c = self.cells[i];
            let home = self.home(i / self.cols, i % self.cols);
            let slab = |p: Vec3, s: [f32; 3], col: [f32; 3], glow: f32| Instance {
                pos: p.into(),
                mat: 4.0,
                rot: Quat::IDENTITY.into(),
                scale: s,
                seed: 0.0,
                color: col,
                glow,
            };
            let at = ((i / self.cols) as i32, (i % self.cols) as u16);
            // One blank after the text stands for the end of the line.
            let row_end = || self.cells[i - 1..(i / self.cols + 1) * self.cols].iter().any(|c| c.mesh.is_some());
            if self.selected.is_some_and(|(a, b)| at >= a && at < b) && (at.1 == 0 || row_end()) {
                out[CUBE as usize].push(slab(home - Vec3::Z * 0.3, [self.cw, 1.0, 0.12], [0.015, 0.07, 0.30], 0.12));
            } else if let Some(bg) = c.bg {
                if bg[0] + bg[1] + bg[2] > 0.004 {
                    out[CUBE as usize].push(slab(home - Vec3::Z * 0.3, [self.cw, 1.0, 0.12], bg, 0.25));
                }
            }
            if c.ul {
                out[CUBE as usize].push(slab(home - Vec3::Y * 0.44, [self.cw, 0.06, 0.1], c.fg, 0.4));
            }
            let Some(m) = c.mesh else { continue };
            if c.delay > 0.0 {
                continue;
            }
            let h = c.heat;
            let jit = if h > 0.0 { self.rng.v() * h * 0.025 } else { Vec3::ZERO };
            put(
                &mut out,
                m,
                Instance {
                    pos: (home + c.off + jit).into(),
                    mat,
                    rot: Quat::from_euler(EulerRot::XYZ, c.rot.x, c.rot.y, c.rot.z).into(),
                    scale: [1.0; 3],
                    seed: c.seed,
                    color: std::array::from_fn(|k| c.fg[k] + (FIRE[k] - c.fg[k]) * h),
                    glow: 0.14 + h * 1.5,
                },
            );
        }
        for d in &self.debris {
            put(
                &mut out,
                d.mesh,
                Instance {
                    pos: d.pos.into(),
                    mat: if d.mesh == CUBE { 4.0 } else { mat },
                    rot: d.rot.into(),
                    scale: [d.scale * (d.life * 3.0).min(1.0); 3],
                    seed: 0.5,
                    color: d.color,
                    glow: d.glow,
                },
            );
        }
        let skin = self.meta.meteor.and_then(|i| match ITEMS[i].kind {
            Kind::Meteor(c) => lib.glyph(c),
            _ => None,
        });
        for m in self.meteors.iter().filter(|m| m.t > 0.0) {
            put(
                &mut out,
                skin.unwrap_or(METEOR),
                Instance {
                    pos: m.from.lerp(m.target, m.t * m.t).into(),
                    mat: 4.0,
                    rot: Quat::from_euler(EulerRot::XYZ, m.t * 5.0, m.t * 7.0, 0.0).into(),
                    scale: if skin.is_some() { [4.5, 4.5, 9.0] } else { [1.7; 3] },
                    seed: 0.0,
                    color: [0.75, 0.2, 0.06],
                    glow: 1.1,
                },
            );
        }
        if self.cursor.2 {
            // A precise little slab marks the actual cell. The dinosaur is management.
            let blink = if self.calm { 1.0 } else { 0.6 + 0.4 * (self.time * 6.0).sin() };
            out[CUBE as usize].push(Instance {
                pos: (self.cursor_pos() - Vec3::Y * 0.5).into(),
                mat: 4.0,
                rot: Quat::IDENTITY.into(),
                scale: [self.cw, 0.07, 0.22],
                seed: 0.0,
                color: [0.1, 1.0, 0.35],
                glow: 1.0 + blink,
            });
            let hop = (self.rex_hop * PI).sin() * 0.35;
            let roar = (self.rex_roar * PI).sin();
            let flat = self.rex_dead.min(1.0);
            let run = (self.time * 30.0).sin() * (self.rex_vel.x.abs() * 0.02).min(0.25);
            let breathe = if self.calm { 0.0 } else { (self.time * 3.0).sin() * 0.03 };
            let s = 1.4 + roar * 0.9;
            let (mut color, mut glow, k) = self.rex_look(self.meta.rex.map(|i| ITEMS[i].kind));
            // Broken streak: he is not sleeping.
            let dead = self.meta.lost.is_some() && !self.calm;
            if dead {
                (color, glow) = ([0.2, 0.22, 0.25], 0.05);
            }
            let (hop, roar, run, breathe) = if dead { (0.0, 0.0, 0.0, 0.0) } else { (hop, roar, run, breathe) };
            let lie = if dead { Quat::from_rotation_z(PI * 0.5) } else { Quat::IDENTITY };
            out[REX as usize].push(Instance {
                pos: (self.rex + vec3(0.12, 0.2 + (k[1] - 1.0) * 0.7 + hop + roar * 0.45 - flat * 0.6, roar * 0.8)).into(),
                mat: 4.0,
                rot: (Quat::from_rotation_y(self.rex_yaw - 0.35) * Quat::from_rotation_z(run + roar * 0.35) * lie).into(),
                scale: [s * k[0] * (1.0 + flat * 0.8), s * k[1] * (1.0 + breathe) * (1.0 - flat * 0.88), s * k[2]],
                seed: 0.0,
                color,
                glow: glow + roar * 0.8,
            });
        }
        // HUD
        let y = -(self.rows as f32) / 2.0 - 0.75;
        let half = self.cols as f32 * self.cw / 2.0;
        let hud = self.hud.clone();
        let w = self.hud_width();
        let size = w / (hud.chars().count().max(1) as f32 * self.cw);
        self.text(&mut out, lib, &hud, vec3(-half + w / 2.0, y, 0.0), size, Quat::IDENTITY, [0.9, 0.15, 0.75], 0.7, 4.0);
        if self.combo >= COMBO_SHOWS && !self.calm {
            let s = format!("COMBO x{}", self.combo);
            let size = (0.8 + self.combo as f32 * 0.012).min(1.6) * (1.0 + self.rex_hop * 0.25);
            let w = s.len() as f32 * self.cw * size;
            let hue = self.time * 5.0;
            let col = [0.0, 2.1, 4.2].map(|p: f32| 0.5 + 0.5 * (hue + p).cos());
            self.text(&mut out, lib, &s, vec3(half - self.bar_width() - w / 2.0, y + size * 0.25 + if half < 17.0 { 1.3 } else { 0.0 }, 0.4), size, Quat::from_rotation_z(0.05 * (self.time * 8.0).sin()), col, 0.9, 1.0);
        }
        if !self.calm {
            self.cookie(&mut out, lib);
        }
        self.draw_event(&mut out, lib);
        self.draw_bar(&mut out, lib);
        self.draw_lesson(&mut out, lib);
        self.draw_guilt(&mut out, lib);
        self.overlays(&mut out, lib);
        if let Some(p) = &self.popup {
            let n = p.text.chars().count() as f32;
            let fit = (half * 2.0 * 0.8 / (n * self.cw)).min(self.rows as f32 * 0.22);
            let k = (p.t / 0.22).min(1.0);
            let over = 1.0 + 0.35 * (-7.0 * p.t).exp() * (p.t * 22.0).cos();
            let gone = ((p.t - 1.4) / 0.3).clamp(0.0, 1.0);
            // A full swing would put one end through an open panel.
            let swing = if self.panel_open() { 0.07 } else { 0.28 };
            let rot = Quat::from_rotation_x((1.0 - k) * 3.0 + gone * 2.0) * Quat::from_rotation_y((self.time * 2.2).sin() * swing);
            self.text(&mut out, lib, &p.text.clone(), vec3(0.0, gone * 6.0, 6.0), fit * 0.8 * k * over * (1.0 - gone), rot, p.color, 0.5, 0.0);
        }
        out.resize(lib.meshes.len(), vec![]);
        out
    }

    /// Text squeezed to fit `width`, centred.
    fn fitted(&self, out: &mut Vec<Vec<Instance>>, lib: &mut Library, s: &str, at: Vec3, size: f32, width: f32, col: [f32; 3], glow: f32) {
        let size = size.min(width / (s.chars().count().max(1) as f32 * self.cw));
        self.text(out, lib, s, at, size, Quat::IDENTITY, col, glow, 4.0);
    }

    fn cookie(&self, out: &mut Vec<Vec<Instance>>, lib: &mut Library) {
        let p = self.cookie_pos();
        let near = self.mouse_at(p.z).distance(p) < 0.95;
        let gold = self.is_golden();
        let s = 0.72 * (1.0 - 0.28 * self.cookie_hit) * if near { 1.15 } else { 1.0 } * if gold { 1.25 + 0.1 * (self.time * 9.0).sin() } else { 1.0 };
        let rot = Quat::from_euler(EulerRot::XYZ, -0.25, 0.45 * (self.time * 1.3).sin(), self.time * if gold { 3.0 } else { 0.4 });
        let at = |pos: Vec3, rot: Quat, scale: f32, color: [f32; 3], glow: f32| Instance {
            pos: pos.into(),
            mat: 4.0,
            rot: rot.into(),
            scale: [scale; 3],
            seed: 0.0,
            color,
            glow,
        };
        let (dough, chip) = if gold { ([1.0, 0.62, 0.05], [1.0, 0.9, 0.4]) } else { ([0.62, 0.33, 0.11], [0.06, 0.025, 0.012]) };
        out[COOKIE as usize].push(at(p, rot, s, dough, if gold { 1.6 } else { 0.3 }));
        out[CHIPS as usize].push(at(p, rot, s, chip, 0.1));
        // The staff, doing laps.
        let raptors = self.meta.ups[1].min(8);
        for i in 0..raptors {
            let a = self.time * 1.8 + i as f32 * TAU / raptors as f32;
            let hop = (self.time * 12.0 + i as f32 * 2.0).sin().abs() * 0.1;
            let pos = p + vec3(a.cos() * 1.05, -0.35 + hop, a.sin() * 1.0);
            out[REX as usize].push(at(pos, Quat::from_rotation_y(if a.sin() > 0.0 { PI } else { 0.0 }), 0.42, [1.0, 0.45, 0.1], 0.4));
        }
        for (t, pos, age) in &self.floaters {
            let k = 1.0 - age / 0.9;
            self.text(out, lib, t, *pos, 0.85 * k.sqrt(), Quat::IDENTITY, [1.0, 0.65, 0.15], 0.9, 4.0);
        }
    }

    /// Width of the status line at the bottom left, which shrinks to stay clear of the buttons.
    fn hud_width(&self) -> f32 {
        let n = self.hud.chars().count().max(1) as f32 * self.cw;
        (n * 0.62).min((self.cols as f32 * self.cw - self.bar_width() - 0.6).max(1.0))
    }

    fn pulse(&self) -> f32 {
        1.0 + 0.06 * (self.time * 7.0).sin()
    }

    /// The big green one at the bottom of a panel.
    fn button(&self, out: &mut Vec<Vec<Instance>>, lib: &mut Library, s: &str) {
        let (w, h) = self.panel_half();
        let (y, pulse) = (-h + 1.4, self.pulse());
        out[CUBE as usize].push(guide::tile(vec3(0.0, y, PANEL_Z), [11.0f32.min(w * 1.8) * pulse, 1.7 * pulse, 0.5], [0.05, 0.75, 0.2], 0.4));
        self.fitted(out, lib, s, vec3(0.0, y, PANEL_Z + 0.5), 1.05 * pulse, 10.0f32.min(w * 1.7), [0.75, 0.85, 1.0], 0.8);
    }

    /// Colour, glow and proportions of a dinosaur skin, or of the original.
    fn rex_look(&self, skin: Option<Kind>) -> ([f32; 3], f32, [f32; 3]) {
        match skin {
            Some(Kind::Rex { glow, scale, rainbow: true, .. }) => {
                ([0.0, 2.1, 4.2].map(|p: f32| 0.5 + 0.5 * (self.time * 5.0 + p).cos()), glow, scale)
            }
            Some(Kind::Rex { color, glow, scale, .. }) => (color, glow, scale),
            _ => ([0.12, 1.0, 0.25], 0.35, [1.0; 3]),
        }
    }

    fn overlays(&self, out: &mut Vec<Vec<Instance>>, lib: &mut Library) {
        let (w, h) = self.panel_half();
        let slab = |p: Vec3, s: [f32; 3], color: [f32; 3], glow: f32| Instance {
            pos: p.into(),
            mat: 4.0,
            rot: Quat::IDENTITY.into(),
            scale: s,
            seed: 0.0,
            color,
            glow,
        };
        let z = PANEL_Z;
        let (white, gold, dim) = ([0.75, 0.85, 1.0], [1.0, 0.6, 0.1], [0.35, 0.4, 0.55]);
        let pulse = self.pulse();
        if let Some((t, age)) = &self.toast {
            let slide = (1.0 - age * 6.0).max(0.0) + ((age - toast_time(t) + 0.3) * 4.0).max(0.0);
            // At the top: the bottom is where people are typing.
            let y = self.rows as f32 / 2.0 - 0.1 + slide * 2.5;
            let n = t.chars().count() as f32;
            let size = (0.85f32).min(w * 1.7 / (n * self.cw));
            out[CUBE as usize].push(slab(vec3(0.0, y, 1.0), [n * self.cw * size + 0.8, size + 0.25, 0.1], [0.05, 0.02, 0.09], 0.4));
            self.fitted(out, lib, t, vec3(0.0, y, 1.3), size, w * 2.0, gold, 0.6);
        }
        if let Some(r) = &self.reveal {
            // Tension.
            let k = r.t / HATCH;
            let j = (self.time * 60.0).sin() * 0.25 * k * k;
            let col = RARITY_COLORS[if k > 0.6 { ITEMS[r.item].rarity } else { 0 }];
            let egg = if k > 0.6 { col } else { [1.0, 0.45, 0.05] };
            let s = 2.0 * (k * 5.0).min(1.0) + 0.8 * k;
            out[METEOR as usize].push(Instance {
                pos: vec3(j, j * 0.6, 5.0).into(),
                mat: 4.0,
                rot: Quat::from_euler(EulerRot::XYZ, 0.3 + j, self.time * (3.0 + 14.0 * k), j).into(),
                scale: [s * 0.8, s * 1.1, s * 0.8],
                seed: 0.0,
                color: egg,
                glow: 0.2 + 1.6 * k * k,
            });
        }
        if !self.panel_open() {
            return;
        }
        out[CUBE as usize].push(slab(vec3(0.0, 0.0, z - 0.6), [w * 2.0 + 0.4, h * 2.0 + 0.4, 0.2], gold, 0.5));
        out[CUBE as usize].push(slab(vec3(0.0, 0.0, z - 0.45), [w * 2.0, h * 2.0, 0.2], [0.02, 0.012, 0.05], 0.4));
        match self.open {
            Some(Panel::Menu) => return self.draw_menu(out, lib),
            Some(Panel::Inventory) => return self.draw_inventory(out, lib),
            Some(Panel::Leaderboard) => return self.draw_board(out, lib),
            Some(Panel::Pack) => return self.draw_pack(out, lib),
            _ => {}
        }
        if let Some(ad) = &self.ad {
            let (title, tag) = ADS[ad.which];
            let hue = [0.0, 2.1, 4.2].map(|p: f32| 0.55 + 0.45 * (self.time * 4.0 + p).cos());
            self.fitted(out, lib, title, vec3(0.0, h * 0.62, z + 0.2), 2.6 * pulse, w * 1.75, hue, 0.7);
            self.fitted(out, lib, tag, vec3(0.0, h * 0.30, z), 1.0, w * 1.8, white, 0.5);
            // The gameplay shown is not representative of anything.
            let grow = (self.time * 2.5).sin().abs();
            for (x, s, col, label) in [(-0.5, h * 0.22, [0.3, 0.32, 0.36], "LEVEL 1 INTERN"), (0.5, h * (0.3 + 0.14 * grow), [1.0, 0.3, 0.03], "LEVEL 99 SYSADMIN")] {
                out[REX as usize].push(Instance {
                    rot: Quat::from_rotation_y(-0.4 + 0.4 * (self.time * 3.0).sin()).into(),
                    ..slab(vec3(x * w, -h * 0.10, z + 0.6), [s; 3], col, 0.5)
                });
                self.fitted(out, lib, label, vec3(x * w, -h * 0.42, z), 0.8, w * 0.8, dim, 0.7);
            }
            self.button(out, lib, "PLAY NOW");
            let left = (AD_LEN - ad.t).ceil().max(0.0);
            self.fitted(out, lib, &format!("REWARD IN {left}s   NOT A REAL GAME"), vec3(-w * 0.45, h - 0.6, z), 0.6, w, dim, 0.7);
            let spin = ad.x.distance(ad.x_goal) * 2.0;
            out[CUBE as usize].push(slab(ad.x - Vec3::Z * 0.2, [1.5, 1.5, 0.2], [0.6, 0.03, 0.05], 0.4));
            self.text(out, lib, "X", ad.x + Vec3::Z * 0.1, 1.4, Quat::from_rotation_z(spin), white, 0.9, 4.0);
        } else if self.is_open(Panel::Shop) {
            let m = &self.meta;
            self.fitted(out, lib, "YE OLDE AMBER SHOPPE", vec3(0.0, h * 0.84, z + 0.2), 1.8, w * 1.6, gold, 0.6);
            self.fitted(out, lib, &format!("{} AMBER   {:.2}/S   {:.1}/CLICK", commas(m.amber), m.per_second(), m.per_click()), vec3(0.0, h * 0.70, z), 0.75, w * 1.6, white, 0.5);
            let tabs = if self.shop_tab == 0 { "[ STUFF ]    COOKIE  " } else { "  STUFF    [ COOKIE ]" };
            self.fitted(out, lib, tabs, vec3(0.0, h * 0.57, z), 0.75, w * 1.6, [0.9, 0.2, 0.8], 0.7);
            for i in 0..self.shop_len() {
                let (y, row) = self.shop_row(i);
                let sel = i == self.shop_sel;
                if self.shop_tab == 1 {
                    let u = &UPGRADES[i];
                    let cost = m.upgrade_cost(i);
                    let gives = if u.rate > 0.0 { format!("+{}/S", u.rate) } else { format!("+{}/CLICK", u.click) };
                    if sel {
                        out[CUBE as usize].push(slab(vec3(0.0, y, z - 0.3), [w * 1.94, row * 0.95, 0.12], [0.12, 0.03, 0.20], 0.4));
                    }
                    let col = if m.amber >= cost { gold } else { dim };
                    let s = format!("{:<28}{gives:>10}  x{:<4}{:>12}", u.name, m.ups[i], commas(cost));
                    self.fitted(out, lib, &s, vec3(0.0, y, z), row * 0.7, w * 1.85, col, if sel { 0.8 } else { 0.4 });
                    continue;
                }
                let it = &SHOP[i];
                let state = if m.using(i) { "EQUIPPED".into() } else if m.has_bought(i) { "OWNED".into() } else { commas(it.price) };
                let col = if m.using(i) { [0.1, 1.0, 0.35] } else if m.has_bought(i) { white } else if m.amber >= it.price { gold } else { dim };
                if sel {
                    out[CUBE as usize].push(slab(vec3(0.0, y, z - 0.3), [w * 1.94, row * 0.95, 0.12], [0.12, 0.03, 0.20], 0.4));
                }
                self.fitted(out, lib, &format!("{:<38}{state:>12}", it.name), vec3(0.0, y, z), row * 0.7, w * 1.85, col, if sel { 0.8 } else { 0.4 });
            }
            self.fitted(out, lib, "ARROWS AND ENTER, OR CLICK. ESC TO LEAVE. NO REFUNDS.", vec3(0.0, -h * 0.94, z), 0.55, w * 1.8, dim, 0.6);
        } else {
            let m = &self.meta;
            self.fitted(out, lib, "THE EXTINCTION PASS", vec3(0.0, h * 0.82, z + 0.2), 1.9, w * 1.7, gold, 0.6);
            let head = format!("TIER {} OF {}   {} AMBER   DAY {} (BEST {})", commas(m.tier()), commas(TIERS), commas(m.amber), m.streak, m.best_streak);
            self.fitted(out, lib, &head, vec3(0.0, h * 0.60, z), 0.85, w * 1.85, white, 0.5);
            // XP bar
            let f = (m.xp % 100) as f32 / 100.0;
            let bw = w * 1.7;
            out[CUBE as usize].push(slab(vec3(0.0, h * 0.47, z - 0.3), [bw, 0.35, 0.1], [0.1, 0.1, 0.16], 0.4));
            out[CUBE as usize].push(slab(vec3(-bw * (1.0 - f) / 2.0, h * 0.47, z - 0.2), [bw * f, 0.35, 0.2], [0.1, 1.0, 0.35], 0.9));
            let row = (h * 1.02 / (QUESTS.len() + DISCOVERIES.len()) as f32).min(1.4);
            for (i, (_, _, label)) in QUESTS.iter().enumerate() {
                let goal = m.target(i);
                let s = format!("{:<30}{:>7}/{}", label.replace("{}", &goal.to_string()), m.counts[i], goal);
                self.fitted(out, lib, &format!("{s:<44}"), vec3(0.0, h * 0.34 - i as f32 * row, z), row * 0.72, w * 1.8, white, 0.45);
            }
            for (i, name) in DISCOVERIES.iter().enumerate() {
                let state = if m.found(i) { "DONE".into() } else { format!("+{DISCOVERY_REWARD} AMBER") };
                let col = if m.found(i) { dim } else { [0.95, 0.25, 0.75] };
                let y = h * 0.34 - (i + QUESTS.len()) as f32 * row;
                self.fitted(out, lib, &format!("{name:<32}{state:>12}"), vec3(0.0, y, z), row * 0.72, w * 1.8, col, 0.5);
            }
            self.button(out, lib, "BUY PREMIUM: $99.99");
        }
    }

    pub fn globals(&mut self, w: u32, h: u32) -> Globals {
        let aspect = w as f32 / h.max(1) as f32;
        let fov = 35f32.to_radians();
        let tan = (fov / 2.0).tan();
        let (gw, gh) = (self.cols as f32 * self.cw, self.rows as f32 + 1.5);
        let dist = (gh / 2.0 / tan).max(gw / 2.0 / (tan * aspect)) * crate::MARGIN;
        let look = vec3(0.0, -0.75, 0.0);
        let mut eye = look + Vec3::Z * dist;
        let mut up = Vec3::Y;
        if !self.calm {
            eye += vec3((self.time * 0.31).sin() * 0.055, (self.time * 0.23).sin() * 0.035, 0.0) * dist;
            let s = self.shake;
            eye += self.rng.v() * s * 0.35;
            up = (Vec3::Y + Vec3::X * self.rng.s() * s * 0.02).normalize();
        }
        let vp = Mat4::perspective_rh(fov, aspect, 0.5, 300.0) * Mat4::look_at_rh(eye, look, up);
        self.view = (vp.inverse(), eye);
        let uv = |p: Vec3| {
            let c = vp * vec4(p.x, p.y, p.z, 1.0);
            [c.x / c.w * 0.5 + 0.5, 0.5 - c.y / c.w * 0.5]
        };
        let hc = uv(Vec3::ZERO);
        Globals {
            vp,
            inv: vp.inverse(),
            cam: [eye.x, eye.y, eye.z, self.time],
            res: [0.0; 4],
            q: [0.0; 4],
            hole: [hc[0], hc[1], self.hole_strength(), aspect],
            shocks: self.shocks.map(|(p, age, s)| {
                let u = uv(p);
                [u[0], u[1], age, if age < 1.0 { s } else { 0.0 }]
            }),
            misc: [self.disco.min(1.0), self.shake.min(1.5), 0.5, 300.0],
            extra: [
                match self.meta.sky.map(|i| SHOP[i].ware) {
                    Some(Ware::Sky(n)) => n as f32,
                    _ => 0.0,
                },
                0.0,
                0.0,
                0.0,
            ],
        }
    }
}

/// Is this command `what`, with or without arguments?
fn runs(cmd: &str, what: &str) -> bool {
    cmd.strip_prefix(what).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
}

/// Longer messages stay up longer.
fn toast_time(s: &str) -> f32 {
    1.6 + 0.05 * s.len() as f32
}

impl Drop for Sim {
    fn drop(&mut self) {
        self.meta.flush();
    }
}

fn commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn put(out: &mut Vec<Vec<Instance>>, mesh: u32, i: Instance) {
    if mesh as usize >= out.len() {
        out.resize(mesh as usize + 1, vec![]);
    }
    out[mesh as usize].push(i);
}

/// How many lines the text has moved up since `old`. Negative when somebody is looking back through the history.
fn scrolled(old: &[String], new: &[String]) -> i32 {
    let rows = new.len();
    let score = |a: &[String], b: &[String]| a.iter().zip(b).filter(|(a, b)| !a.is_empty() && a == b).count();
    let mut best = (0, score(old, new));
    for k in 1..rows {
        for (k, s) in [(k as i32, score(&old[k..], new)), (-(k as i32), score(old, &new[k..]))] {
            if s > best.1 {
                best = (k, s);
            }
        }
    }
    if best.1 >= 2 { best.0 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_is_noticed_in_both_directions() {
        let all: Vec<String> = (0..20).map(|i| if i % 4 == 3 { String::new() } else { format!("line {i}") }).collect();
        assert_eq!(scrolled(&all[5..13], &all[8..16]), 3);
        assert_eq!(scrolled(&all[8..16], &all[5..13]), -3);
        assert_eq!(scrolled(&all[5..13], &all[5..13]), 0);
        assert_eq!(scrolled(&all[0..8], &all[12..20]), 0, "nothing in common");
    }

    #[test]
    fn unknown_commands_are_noticed() {
        for l in [
            "sh: blah: not found",
            "bash: blah: command not found",
            "zsh: command not found: blah",
            "fish: unknown command: blah",
            "command tree not found, but can be installed with: apt install tree",
            "blah : the term 'blah' is not recognized as the name of a cmdlet, function, script file, or operable",
        ] {
            assert!(unknown_command(l), "{l}");
        }
        for l in ["3 files not found in the archive, skipped", "ls: blah: no such file or directory", "found it"] {
            assert!(!unknown_command(l), "{l}");
        }
    }

    #[test]
    fn no_black_hole_for_a_command_that_is_not_there() {
        let (mut s, audio) = (Sim::new(0.54, Meta::load(None)), Audio::silent());
        s.on_enter("cls", &audio);
        assert!(s.hole > 0.0);
        s.call_off(&audio);
        assert!(s.hole == 0.0);
        s.on_enter("del x", &audio);
        assert!(!s.meteors.is_empty());
        s.call_off(&audio);
        assert!(s.meteors.is_empty());
        // Asked for from the menu afterwards, which has nothing to do with the command.
        s.black_hole(&audio);
        s.call_off(&audio);
        assert!(s.hole > 0.0);
    }

    #[test]
    fn the_mouse_points_at_what_is_drawn_there() {
        let mut s = Sim::new(0.54, Meta::load(None));
        (s.rows, s.cols) = (36, 126);
        s.cells = vec![EMPTY; 36 * 126];
        for i in 0..200 {
            // Sway the camera about, and shake it.
            (s.time, s.shake) = (i as f32 * 0.37, (i % 3) as f32 * 0.5);
            let vp = s.globals(1920, 1080).vp;
            for (r, c) in [(0, 0), (0, 125), (35, 0), (35, 125), (17, 60), (i % 36, i % 126)] {
                let p = vp.project_point3(s.home(r, c));
                s.set_mouse([p.x * 0.5 + 0.5, 0.5 - p.y * 0.5]);
                let (row, col) = s.pointed();
                assert!(row == r as i32 && (col - c as f32 - 0.5).abs() < 0.05, "{r},{c} came out as {row},{col}");
            }
        }
    }
}
