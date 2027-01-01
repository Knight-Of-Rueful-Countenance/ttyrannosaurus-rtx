//! Player retention. There is no real money here and there never will be: Amber is earned by
//! typing, and the only things ever saved are counters and unlocks, never commands.
use crate::audio::Sfx;
use crate::gpu::QUALITY;
use crate::league;
use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use web_time::{Instant, SystemTime, UNIX_EPOCH};

pub const PULL_COST: u64 = 160;
pub const REVIVE_COST: u64 = 50;
pub const AD_REWARD: u64 = 30;
/// The starter pack: 800 Amber for 500 Amber and an egg.
pub const PACK_COST: u64 = 800;
pub const PACK_AMBER: u64 = 500;
pub const COMMAND_XP: u64 = 10;
pub const PITY: u32 = 90;
pub const TIERS: u64 = 65_000_000;
const XP_PER_TIER: u64 = 100;
const AD_EVERY: u32 = 40;
/// Commands after which a dead dinosaur is replaced for free.
const GRIEF: u32 = 25;

pub const RARITY: [&str; 4] = ["COMMON", "RARE", "EPIC", "LEGENDARY"];
/// Chance of each rarity, in percent. Published, unlike some people's.
pub const ODDS: [u32; 4] = [70, 22, 7, 1];
const DUPE_REFUND: [u64; 4] = [20, 40, 80, 200];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Rex { color: [f32; 3], glow: f32, scale: [f32; 3], rainbow: bool },
    /// Letter material id, see fs_mesh in shader.wgsl.
    Finish(usize),
    Meteor(char),
    ComicSans,
}

pub struct Item {
    pub name: &'static str,
    pub rarity: usize,
    pub kind: Kind,
}

const fn rex(name: &'static str, rarity: usize, color: [f32; 3], glow: f32, scale: [f32; 3], rainbow: bool) -> Item {
    Item { name, rarity, kind: Kind::Rex { color, glow, scale, rainbow } }
}

pub const ITEMS: [Item; 14] = [
    rex("BEIGE REX", 0, [0.62, 0.5, 0.33], 0.15, [1.0; 3], false),
    rex("SLIGHTLY DARKER REX", 0, [0.05, 0.5, 0.12], 0.25, [1.0; 3], false),
    Item { name: "BUDGET METEOR", rarity: 0, kind: Kind::Meteor('o') },
    rex("PINK REX", 1, [1.0, 0.2, 0.6], 0.5, [1.0; 3], false),
    rex("LONG REX", 1, [0.2, 0.55, 1.0], 0.4, [2.4, 0.8, 1.0], false),
    Item { name: "SEMICOLON METEOR", rarity: 1, kind: Kind::Meteor(';') },
    Item { name: "CHEESE LETTERS", rarity: 1, kind: Kind::Finish(5) },
    rex("DISCO REX", 2, [1.0; 3], 1.2, [1.1; 3], true),
    Item { name: "LAVA LETTERS", rarity: 2, kind: Kind::Finish(6) },
    Item { name: "HOLOGRAM LETTERS", rarity: 2, kind: Kind::Finish(7) },
    Item { name: "POOP METEOR", rarity: 2, kind: Kind::Meteor('\u{1F4A9}') },
    rex("T. REXTRA LARGE", 3, [1.0, 0.45, 0.05], 0.7, [3.0; 3], false),
    rex("SOLID GOLD REX", 3, [1.0, 0.65, 0.08], 1.3, [1.3; 3], false),
    Item { name: "COMIC SANS", rarity: 3, kind: Kind::ComicSans },
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ware {
    /// Background id, see env() in shader.wgsl.
    Sky(usize),
    /// What a landing letter sounds like. None is silence, which costs extra.
    Clack(Option<Sfx>),
}

pub struct Good {
    pub name: &'static str,
    pub price: u64,
    pub ware: Ware,
}

const fn good(name: &'static str, price: u64, ware: Ware) -> Good {
    Good { name, price, ware }
}

/// Sorted from "a long afternoon" to "geological".
pub const SHOP: [Good; 12] = [
    good("SKY: THE VOID", 500, Ware::Sky(1)),
    good("SOUND: KAZOO", 1_000, Ware::Clack(Some(Sfx::Kazoo))),
    good("SKY: LEGALLY DISTINCT HILL", 2_500, Ware::Sky(2)),
    good("SOUND: 8-BIT", 3_000, Ware::Clack(Some(Sfx::Blip))),
    good("SOUND: THE KEYBOARD YOU ALREADY HAVE", 6_000, Ware::Clack(Some(Sfx::Clack))),
    good("SKY: UNDERWATER", 12_000, Ware::Sky(3)),
    good("SKY: SERVER ROOM", 40_000, Ware::Sky(4)),
    good("SOUND: ORCHESTRA HIT PER KEY", 75_000, Ware::Clack(Some(Sfx::Stab))),
    good("SKY: THE ASTEROID", 1_000_000, Ware::Sky(5)),
    good("SOUND: SILENCE", 5_000_000, Ware::Clack(None)),
    good("SOUND: BRAAAM PER KEY", 10_000_000, Ware::Clack(Some(Sfx::Braam))),
    good("SKY: THE ACTUAL SUN", 65_000_000, Ware::Sky(6)),
];

/// The inventory's shelves.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Slot {
    Rex,
    Letters,
    Meteor,
    Font,
    Sky,
    Sound,
}
pub const SLOTS: [Slot; 6] = [Slot::Rex, Slot::Letters, Slot::Meteor, Slot::Font, Slot::Sky, Slot::Sound];

/// Something that can be worn.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Piece {
    /// What the slot looks like when nothing is equipped.
    Classic(Slot),
    /// One of the letter materials everybody has.
    Letters(usize),
    /// Index into ITEMS.
    Item(usize),
    /// Index into SHOP.
    Good(usize),
}
/// Letter materials that come with the terminal.
const FREE_LETTERS: usize = 5;

impl Slot {
    /// Everything that fits here, owned or not: free ones first, then by rarity or price.
    pub fn pieces(self) -> Vec<Piece> {
        let mut v = match self {
            Slot::Letters => (0..FREE_LETTERS).map(Piece::Letters).collect(),
            _ => vec![Piece::Classic(self)],
        };
        v.extend((0..ITEMS.len()).map(Piece::Item).filter(|p| p.slot() == self));
        v.extend((0..SHOP.len()).map(Piece::Good).filter(|p| p.slot() == self));
        v
    }
}

impl Piece {
    pub fn slot(self) -> Slot {
        match self {
            Piece::Classic(s) => s,
            Piece::Letters(_) => Slot::Letters,
            Piece::Item(i) => match ITEMS[i].kind {
                Kind::Rex { .. } => Slot::Rex,
                Kind::Finish(_) => Slot::Letters,
                Kind::Meteor(_) => Slot::Meteor,
                Kind::ComicSans => Slot::Font,
            },
            Piece::Good(i) => match SHOP[i].ware {
                Ware::Sky(_) => Slot::Sky,
                Ware::Clack(_) => Slot::Sound,
            },
        }
    }
}

/// Cookie upgrades. Each one bought makes the next cost `grow` times more.
pub struct Upgrade {
    pub name: &'static str,
    pub base: f64,
    pub grow: f64,
    /// Amber per click and per second.
    pub click: f64,
    pub rate: f64,
}
const fn up(name: &'static str, base: f64, grow: f64, click: f64, rate: f64) -> Upgrade {
    Upgrade { name, base, grow, click, rate }
}
pub const UPGRADES: [Upgrade; 7] = [
    up("STRONGER FINGER", 60.0, 1.6, 0.2, 0.0),
    up("BABY RAPTOR", 120.0, 1.2, 0.0, 0.01),
    up("CRETACEOUS GRANDMA", 1_300.0, 1.2, 0.0, 0.06),
    up("TAR PIT BAKERY", 14_000.0, 1.2, 0.0, 0.35),
    up("COOKIE DAEMON", 150_000.0, 1.2, 0.0, 1.2),
    up("VOLCANIC OVEN", 2_000_000.0, 1.2, 0.0, 7.0),
    up("SECOND COOKIE (THEORETICAL)", 40_000_000.0, 1.2, 1.0, 60.0),
];
const CLICK_BASE: f64 = 0.2;

/// Roughly 200 commands of 20 characters: 0.2/key + 5/command + pass tiers.
pub const AMBER_PER_DAY: u64 = 2_700;

pub enum Sale {
    Bought,
    Equipped,
    Removed,
    /// Days of honest work remaining.
    TooPoor(u64),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Stat {
    Commands,
    Errors,
    Regrets,
    Meteors,
    Holes,
    Combos,
    VimEscapes,
}

/// (stat, first target, label). Targets double each time a quest is completed.
pub const QUESTS: [(Stat, u64, &str); 7] = [
    (Stat::Commands, 25, "RUN {} COMMANDS"),
    (Stat::Errors, 10, "CAUSE {} ERRORS"),
    (Stat::Regrets, 50, "BACKSPACE {} TIMES"),
    (Stat::Meteors, 3, "RM {} THINGS"),
    (Stat::Holes, 5, "CLEAR {} SCREENS"),
    (Stat::Combos, 1, "HIT A 50 COMBO x{}"),
    (Stat::VimEscapes, 1, "EXIT VIM UNASSISTED x{}"),
];

/// Things the dinosaur likes to see regularly.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Habit {
    Sudo,
    Commit,
    Delete,
    Cookie,
    Egg,
}
pub const HABITS: [Habit; 5] = [Habit::Sudo, Habit::Commit, Habit::Delete, Habit::Cookie, Habit::Egg];

/// One-off quests that exist to make people press things.
pub const DISCOVERIES: [&str; 7] = [
    "OPEN THE SHOP",
    "CHANGE YOUR LETTERS TO MEAT",
    "SUMMON A METEOR",
    "FIRE THE ORCHESTRA",
    "WATCH AN AD VOLUNTARILY",
    "TRY ON SOMETHING YOU OWN",
    "LOOK AT THE LEADERBOARD",
];
pub const DISCOVERY_REWARD: u64 = 60;
/// Value of `tutorial` once it is over.
pub const DONE: u32 = 4;

pub struct Pull {
    pub item: usize,
    pub refund: Option<u64>,
}

#[derive(Default)]
pub struct Meta {
    pub amber: u64,
    pub xp: u64,
    pub streak: u32,
    pub best_streak: u32,
    last_day: i64,
    pity: u32,
    pub pulls: u32,
    /// Streak that was lost, while the dinosaur lies in state.
    pub lost: Option<u32>,
    grief: u32,
    since_ad: u32,
    pub owned: BTreeSet<usize>,
    pub rex: Option<usize>,
    pub meteor: Option<usize>,
    pub comic: bool,
    pub bought: BTreeSet<usize>,
    pub sky: Option<usize>,
    pub clack: Option<usize>,
    pub material: usize,
    pub ups: [u32; 7],
    pub clicks: u64,
    /// Current lesson, or DONE.
    pub tutorial: u32,
    /// Bit sets: hints already shown, discoveries already made.
    hints: u32,
    found: u32,
    /// Fraction of an Amber not paid out yet.
    crumbs: f64,
    pub counts: [u64; 7],
    pub levels: [u32; 7],
    /// This week's leaderboard: which week, XP earned in it, and complaints about grep.
    week: i64,
    pub week_xp: u64,
    pub league: usize,
    pub reports: u32,
    /// Starter packs bought. Most people would need one.
    pub packs: u32,
    /// The quality the user chose, if they did.
    pub picked: Option<usize>,
    /// Otherwise, the quality that each GPU could manage at each window size. Newest last.
    judged: Vec<(usize, (u32, u32), String)>,
    /// Days since each of the HABITS, for guilt.
    pub since: [u32; HABITS.len()],
    /// Days between the last visit and this one, if it was more than a night. Not saved.
    pub away: u32,
    keys: u32,
    pub toasts: VecDeque<String>,
    pub cues: Vec<Sfx>,
    pub announce: Option<String>,
    rng: u64,
    path: Option<PathBuf>,
    dirty: bool,
    saved: Option<Instant>,
    /// Test hook: pretend this many days have passed.
    pub day_offset: i64,
}

/// Days since the epoch, by the wall clock on the user's wall, and how much of today is gone.
#[cfg(windows)]
fn now() -> (i64, f64) {
    use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    let secs = t.wHour as f64 * 3600.0 + t.wMinute as f64 * 60.0 + t.wSecond as f64;
    (civil(t.wYear as i64, t.wMonth as i64, t.wDay as i64), secs / 86400.0)
}
#[cfg(target_arch = "wasm32")]
fn now() -> (i64, f64) {
    let d = js_sys::Date::new_0();
    let secs = d.get_hours() as f64 * 3600.0 + d.get_minutes() as f64 * 60.0 + d.get_seconds() as f64;
    (civil(d.get_full_year() as i64, d.get_month() as i64 + 1, d.get_date() as i64), secs / 86400.0)
}
#[cfg(unix)]
fn now() -> (i64, f64) {
    let s = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut t: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&(s as libc::time_t), &mut t) };
    let secs = t.tm_hour as f64 * 3600.0 + t.tm_min as f64 * 60.0 + t.tm_sec as f64;
    (civil(t.tm_year as i64 + 1900, t.tm_mon as i64 + 1, t.tm_mday as i64), secs / 86400.0)
}
fn civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let (era, doy) = (y.div_euclid(400), (153 * ((m + 9) % 12) + 2) / 5 + d - 1);
    let yoe = y.rem_euclid(400);
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

/// On the web, the path is the name of something the page remembers.
#[cfg(target_arch = "wasm32")]
pub fn default_path() -> Option<PathBuf> {
    Some("save".into())
}
#[cfg(target_arch = "wasm32")]
fn read(p: &std::path::Path) -> Option<String> {
    crate::web::load_save(&p.to_string_lossy())
}
#[cfg(target_arch = "wasm32")]
fn write(p: &std::path::Path, text: &str) {
    crate::web::store_save(&p.to_string_lossy(), text);
}

#[cfg(not(target_arch = "wasm32"))]
fn read(p: &std::path::Path) -> Option<String> {
    std::fs::read_to_string(p).ok()
}
/// Writes beside it and renames, so a crash cannot eat anyone's Comic Sans.
#[cfg(not(target_arch = "wasm32"))]
fn write(p: &std::path::Path, text: &str) {
    let tmp = p.with_extension("tmp");
    let _ = p.parent().map(std::fs::create_dir_all);
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, p);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn default_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).or_else(|| {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))
    })?;
    Some(base.join("TTYrannosaurusRTX").join("save.txt"))
}

fn judgment(v: &str) -> Option<(usize, (u32, u32), String)> {
    let mut p = v.splitn(4, ',');
    let mut n = || p.next()?.parse::<u32>().ok();
    let (q, w, h) = (n()? as usize, n()?, n()?);
    (q < QUALITY.len()).then_some((q, (w, h), p.next()?.into()))
}

/// Close enough to be the same amount of work.
pub fn alike(a: (u32, u32), b: (u32, u32)) -> bool {
    let r = (a.0 as f32 * a.1 as f32) / (b.0 as f32 * b.1 as f32).max(1.0);
    (0.8..=1.25).contains(&r)
}

impl Meta {
    pub fn load(path: Option<PathBuf>) -> Self {
        let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
        let mut m = Meta { amber: 2 * PULL_COST, rng: seed, ..Default::default() };
        if let Some(text) = path.as_ref().and_then(|p| read(p)) {
            m.parse(&text);
            // Saves from before the tutorial belong to people who already found their way around.
            if m.pulls > 0 && !text.contains("tutorial=") {
                m.tutorial = DONE;
            }
        }
        m.path = path;
        m
    }

    pub fn path(&self) -> Option<&PathBuf> {
        self.path.as_ref()
    }

    /// Unknown or mangled lines are ignored, so old and hand-edited saves still load.
    fn parse(&mut self, text: &str) {
        let item = |v: &str| ITEMS.iter().position(|i| i.name == v);
        let ware = |v: &str| SHOP.iter().position(|i| i.name == v);
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let n = v.parse::<u64>().ok();
            let small = v.parse::<u32>().ok();
            match k {
                "amber" => self.amber = n.unwrap_or(self.amber),
                "xp" => self.xp = n.unwrap_or(0),
                "streak" => self.streak = small.unwrap_or(0),
                "best_streak" => self.best_streak = small.unwrap_or(0),
                "last_day" => self.last_day = v.parse().unwrap_or(0),
                "pity" => self.pity = small.unwrap_or(0).min(PITY - 1),
                "pulls" => self.pulls = small.unwrap_or(0),
                "lost" => self.lost = small,
                "clicks" => self.clicks = n.unwrap_or(0),
                "tutorial" => self.tutorial = small.unwrap_or(0).min(DONE),
                "hints" => self.hints = small.unwrap_or(0),
                "found" => self.found = small.unwrap_or(0),
                "grief" => self.grief = small.unwrap_or(0),
                "since_ad" => self.since_ad = small.unwrap_or(0),
                "owned" => self.owned.extend(item(v)),
                "rex" => self.rex = item(v),
                "meteor" => self.meteor = item(v),
                "bought" => self.bought.extend(ware(v)),
                "sky" => self.sky = ware(v),
                "clack" => self.clack = ware(v),
                "comic" => self.comic = v == "1",
                "week" => self.week = v.parse().unwrap_or(0),
                "week_xp" => self.week_xp = n.unwrap_or(0),
                "league" => self.league = (small.unwrap_or(0) as usize).min(league::LEAGUES.len() - 1),
                "reports" => self.reports = small.unwrap_or(0).min(league::MAX_REPORTS),
                "packs" => self.packs = small.unwrap_or(0),
                "picked" => self.picked = small.map(|q| q as usize).filter(|q| *q < QUALITY.len()),
                "judged" => self.judged.extend(judgment(v)),
                "material" => self.material = small.unwrap_or(0) as usize,
                _ => {
                    let q = k.split_once('.').and_then(|(a, i)| Some((a, i.parse::<usize>().ok().filter(|i| *i < 7)?)));
                    match q {
                        Some(("count", i)) => self.counts[i] = n.unwrap_or(0),
                        Some(("up", i)) => self.ups[i] = small.unwrap_or(0).min(500),
                        Some(("since", i)) if i < HABITS.len() => self.since[i] = small.unwrap_or(0),
                        Some(("level", i)) => self.levels[i] = small.unwrap_or(0).min(40),
                        _ => {}
                    }
                }
            }
        }
        // Equipping something requires having it.
        self.rex = self.rex.filter(|i| self.owned.contains(i) && matches!(ITEMS[*i].kind, Kind::Rex { .. }));
        self.meteor = self.meteor.filter(|i| self.owned.contains(i) && matches!(ITEMS[*i].kind, Kind::Meteor(_)));
        self.sky = self.sky.filter(|i| self.bought.contains(i) && matches!(SHOP[*i].ware, Ware::Sky(_)));
        self.clack = self.clack.filter(|i| self.bought.contains(i) && matches!(SHOP[*i].ware, Ware::Clack(_)));
        self.comic &= self.has(Kind::ComicSans);
        if !self.has_material(self.material) {
            self.material = 0;
        }
    }

    fn serialize(&self) -> String {
        let mut s = format!(
            "amber={}\nxp={}\nstreak={}\nbest_streak={}\nlast_day={}\npity={}\npulls={}\ngrief={}\nsince_ad={}\ncomic={}\nmaterial={}\n",
            self.amber, self.xp, self.streak, self.best_streak, self.last_day, self.pity, self.pulls, self.grief,
            self.since_ad, self.comic as u8, self.material
        );
        for i in &self.owned {
            s += &format!("owned={}\n", ITEMS[*i].name);
        }
        for (k, v) in [("rex", self.rex), ("meteor", self.meteor)] {
            if let Some(i) = v {
                s += &format!("{k}={}\n", ITEMS[i].name);
            }
        }
        for i in &self.bought {
            s += &format!("bought={}\n", SHOP[*i].name);
        }
        for (k, v) in [("sky", self.sky), ("clack", self.clack)] {
            if let Some(i) = v {
                s += &format!("{k}={}\n", SHOP[i].name);
            }
        }
        if let Some(l) = self.lost {
            s += &format!("lost={l}\n");
        }
        for i in 0..7 {
            s += &format!("count.{i}={}\nlevel.{i}={}\nup.{i}={}\n", self.counts[i], self.levels[i], self.ups[i]);
        }
        s += &format!("week={}\nweek_xp={}\nleague={}\nreports={}\n", self.week, self.week_xp, self.league, self.reports);
        if let Some(q) = self.picked {
            s += &format!("picked={q}\n");
        }
        for (q, (w, h), gpu) in &self.judged {
            s += &format!("judged={q},{w},{h},{gpu}\n");
        }
        for (i, n) in self.since.iter().enumerate() {
            s += &format!("since.{i}={n}\n");
        }
        s += &format!("packs={}\nclicks={}\ntutorial={}\nhints={}\nfound={}\n", self.packs, self.clicks, self.tutorial, self.hints, self.found);
        s
    }

    pub fn pick_quality(&mut self, q: usize) {
        self.picked = Some(q);
        self.dirty = true;
    }

    pub fn forget_quality(&mut self) {
        self.picked = None;
        self.judged.clear();
        self.dirty = true;
    }

    /// How this GPU did before, in a window of about this size.
    pub fn judged(&self, gpu: &str, size: (u32, u32)) -> Option<usize> {
        self.judged.iter().rev().find(|j| j.2 == gpu && alike(j.1, size)).map(|j| j.0)
    }

    pub fn judge(&mut self, gpu: &str, size: (u32, u32), q: usize) {
        self.judged.push((q, size, gpu.into()));
        let extra = self.judged.len().saturating_sub(8);
        self.judged.drain(..extra);
        self.dirty = true;
    }

    pub fn save(&mut self) {
        self.dirty = false;
        self.saved = Some(Instant::now());
        let Some(p) = &self.path else { return };
        write(p, &self.serialize());
    }

    /// Save on the way out, if there is anything to save.
    pub fn flush(&mut self) {
        if self.dirty {
            self.save();
        }
    }

    pub fn autosave(&mut self) {
        if self.dirty && self.saved.is_none_or(|t| t.elapsed().as_secs() >= 10) {
            self.save();
        }
    }

    fn earn(&mut self, x: f64) {
        self.crumbs += x;
        self.amber = self.amber.saturating_add(self.crumbs as u64);
        self.crumbs = self.crumbs.fract();
        self.dirty = true;
    }

    pub fn per_click(&self) -> f64 {
        CLICK_BASE + UPGRADES.iter().zip(self.ups).map(|(u, n)| u.click * n as f64).sum::<f64>()
    }
    pub fn per_second(&self) -> f64 {
        UPGRADES.iter().zip(self.ups).map(|(u, n)| u.rate * n as f64).sum()
    }

    /// Click the cookie. A golden one pays two minutes of baking on top. Returns the Amber earned.
    pub fn click_cookie(&mut self, golden: bool) -> f64 {
        self.clicks += 1;
        let x = self.per_click() + if golden { 50.0 + 120.0 * self.per_second() } else { 0.0 };
        self.earn(x);
        x
    }

    pub fn bake(&mut self, dt: f32) {
        let r = self.per_second();
        if r > 0.0 {
            self.earn(r * dt as f64);
        }
    }

    pub fn upgrade_cost(&self, i: usize) -> u64 {
        (UPGRADES[i].base * UPGRADES[i].grow.powi(self.ups[i] as i32)).ceil() as u64
    }

    pub fn buy_upgrade(&mut self, i: usize) -> Sale {
        let cost = self.upgrade_cost(i);
        if self.amber < cost {
            return self.too_poor(cost);
        }
        self.amber -= cost;
        self.ups[i] += 1;
        self.save();
        Sale::Bought
    }

    /// Assumes an eight hour working day of baking on top of the typing.
    fn too_poor(&self, cost: u64) -> Sale {
        let daily = AMBER_PER_DAY as f64 + self.per_second() * 8.0 * 3600.0;
        Sale::TooPoor(((cost - self.amber) as f64 / daily).ceil() as u64)
    }

    /// Pays out the Amber plus the price of the egg, which the caller should then pull.
    pub fn buy_pack(&mut self) -> Sale {
        if self.amber < PACK_COST {
            return self.too_poor(PACK_COST);
        }
        self.amber = self.amber - PACK_COST + PACK_AMBER + PULL_COST;
        self.packs += 1;
        self.save();
        Sale::Bought
    }

    pub fn has_bought(&self, i: usize) -> bool {
        self.bought.contains(&i)
    }
    pub fn using(&self, i: usize) -> bool {
        self.sky == Some(i) || self.clack == Some(i)
    }

    /// Buy it, or if it is already yours, switch it on or off.
    pub fn shop(&mut self, i: usize) -> Sale {
        let slot = |m: &mut Meta, v| match SHOP[i].ware {
            Ware::Sky(_) => m.sky = v,
            Ware::Clack(_) => m.clack = v,
        };
        let sale = if self.using(i) {
            slot(self, None);
            Sale::Removed
        } else if self.bought.contains(&i) {
            slot(self, Some(i));
            Sale::Equipped
        } else if self.amber >= SHOP[i].price {
            self.amber -= SHOP[i].price;
            self.bought.insert(i);
            slot(self, Some(i));
            Sale::Bought
        } else {
            return self.too_poor(SHOP[i].price);
        };
        self.save();
        sale
    }

    fn has(&self, k: Kind) -> bool {
        self.owned.iter().any(|i| ITEMS[*i].kind == k)
    }
    pub fn has_material(&self, m: usize) -> bool {
        m < FREE_LETTERS || self.has(Kind::Finish(m))
    }

    pub fn roll(&mut self, n: u32) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        ((self.rng >> 32) % n as u64) as u32
    }

    pub fn did(&mut self, h: Habit) {
        self.since[h as usize] = 0;
        self.dirty = true;
    }

    pub fn day(&self) -> i64 {
        now().0 + self.day_offset
    }

    /// Call often; only does anything when the date changes.
    pub fn check_day(&mut self) {
        let day = self.day();
        self.check_week(league::week_of(day));
        if day <= self.last_day {
            return;
        }
        let gap = day - self.last_day;
        let first = self.last_day == 0;
        self.last_day = day;
        self.dirty = true;
        if !first {
            let gap = gap.min(1_000_000) as u32;
            self.since = self.since.map(|n| n.saturating_add(gap));
            self.away = if gap > 1 { gap } else { 0 };
        }
        if self.lost.is_none() && !first && gap > 1 && self.streak > 1 {
            self.lost = Some(self.streak);
            self.grief = 0;
            self.announce = Some("YOU LET HIM DIE".into());
            self.toasts.push_back(format!("CTRL+SHIFT+R: REVIVE FOR {REVIVE_COST} AMBER"));
            self.cues.push(Sfx::Trombone);
        }
        self.streak = if gap == 1 && !first { self.streak + 1 } else { 1 };
        self.best_streak = self.best_streak.max(self.streak);
        let gift = 40 * self.streak.min(7) as u64;
        self.amber += gift;
        self.toasts.push_back(format!("DAILY REWARD: +{gift} AMBER"));
        if self.lost.is_none() {
            self.announce = Some(format!("DAY {} OF OPENING A TERMINAL", self.streak));
        }
    }

    /// Close the books on a finished week.
    fn check_week(&mut self, week: i64) {
        if week <= self.week {
            return;
        }
        if self.week != 0 {
            let place = league::place(&league::board(self.week, self.league, 1.0, self.week_xp, self.reports));
            let (prize, next) = league::settle(self.league, place);
            self.amber += prize;
            self.toasts.push_back(match place {
                league::PLACES => "WEEK OVER. YOU WERE BEATEN BY A ROCK.".into(),
                _ => format!("WEEK OVER. {} PLACE: +{prize} AMBER", league::ordinal(place)),
            });
            if next > self.league {
                self.toasts.push_back(format!("PROMOTED TO THE {} LEAGUE. SO WAS {}.", league::LEAGUES[next], league::NEMESIS));
            } else if next < self.league {
                self.toasts.push_back(format!("DOWN TO THE {} LEAGUE", league::LEAGUES[next]));
            }
            self.league = next;
        }
        (self.week, self.week_xp, self.reports) = (week, 0, 0);
        self.dirty = true;
    }

    /// Which week is being played, and how much of it is gone.
    pub fn week(&self) -> (i64, f64) {
        let (day, part) = now();
        let since = (day + self.day_offset + 3 - self.week * 7) as f64 + part;
        (self.week, (since / 7.0).clamp(0.0, 1.0))
    }
    pub fn board(&self) -> Vec<league::Row> {
        let (week, t) = self.week();
        league::board(week, self.league, t, self.week_xp, self.reports)
    }

    /// Thank you for keeping our community safe.
    pub fn report(&mut self) {
        self.reports = (self.reports + 1).min(league::MAX_REPORTS);
        self.dirty = true;
    }

    pub fn revive(&mut self) {
        let Some(old) = self.lost else { return self.toasts.push_back("HE IS FINE. FOR NOW.".into()) };
        if self.amber < REVIVE_COST {
            self.cues.push(Sfx::Trombone);
            return self.toasts.push_back(format!("{REVIVE_COST} AMBER. HE IS WORTH IT."));
        }
        self.amber -= REVIVE_COST;
        self.streak += old;
        self.best_streak = self.best_streak.max(self.streak);
        self.lost = None;
        self.dirty = true;
        self.announce = Some("HE LIVES".into());
        self.cues.push(Sfx::Roar);
    }

    pub fn tier(&self) -> u64 {
        (self.xp / XP_PER_TIER).min(TIERS)
    }

    pub fn gain(&mut self, xp: u64) {
        let before = self.tier();
        self.xp += xp;
        self.week_xp += xp;
        self.dirty = true;
        let up = self.tier() - before;
        if up > 0 {
            self.amber += 15 * up;
            self.toasts.push_back(format!("EXTINCTION PASS TIER {}: +{} AMBER", self.tier(), 15 * up));
        }
    }

    pub fn key(&mut self) {
        self.keys += 1;
        self.gain(1);
        if self.keys % 5 == 0 {
            self.amber += 1;
        }
    }

    pub fn bump(&mut self, s: Stat) {
        let i = QUESTS.iter().position(|q| q.0 == s).unwrap();
        self.counts[i] += 1;
        self.dirty = true;
        if self.counts[i] >= self.target(i) {
            self.levels[i] = (self.levels[i] + 1).min(40);
            self.toasts.push_back(format!("QUEST DONE: {}", QUESTS[i].2.replace("{}", &self.counts[i].to_string())));
            self.amber += 60;
            self.gain(300);
            self.cues.push(Sfx::Roar);
        }
    }

    pub fn target(&self, i: usize) -> u64 {
        QUESTS[i].1 << self.levels[i]
    }

    /// Returns true when it is time for a word from our sponsors.
    pub fn command(&mut self) -> bool {
        self.amber += 5;
        self.gain(COMMAND_XP);
        self.bump(Stat::Commands);
        if self.lost.is_some() {
            self.grief += 1;
            if self.grief >= GRIEF {
                self.lost = None;
                self.toasts.push_back("YOU GOT A NEW DINOSAUR. HE KNOWS.".into());
            }
        }
        self.since_ad += 1;
        let ad = self.since_ad >= AD_EVERY;
        if ad {
            self.since_ad = 0;
        }
        ad
    }

    /// The tutorial's egg is on the house.
    fn free_pull(&self) -> bool {
        self.tutorial == 2
    }
    pub fn can_pull(&self) -> bool {
        self.free_pull() || self.amber >= PULL_COST
    }

    pub fn set_tutorial(&mut self, step: u32) {
        self.tutorial = step;
        self.dirty = true;
    }

    /// True the first time each hint is asked about, never again.
    pub fn first_hint(&mut self, i: u32) -> bool {
        let new = self.hints & (1 << i) == 0;
        self.hints |= 1 << i;
        self.dirty |= new;
        new
    }

    pub fn found(&self, i: usize) -> bool {
        self.found & (1 << i) != 0
    }

    pub fn discover(&mut self, i: usize) {
        if !self.found(i) {
            self.found |= 1 << i;
            self.amber += DISCOVERY_REWARD;
            self.toasts.push_back(format!("DISCOVERED: {}. +{DISCOVERY_REWARD} AMBER", DISCOVERIES[i]));
            self.gain(100);
        }
    }

    pub fn pull(&mut self) -> Option<Pull> {
        if !self.can_pull() {
            return None;
        }
        if self.free_pull() {
            self.tutorial = 3;
        } else {
            self.amber -= PULL_COST;
        }
        self.pulls += 1;
        self.pity += 1;
        let item = if self.pity >= PITY {
            ITEMS.iter().position(|i| i.kind == Kind::ComicSans).unwrap()
        } else {
            let mut r = self.roll(100);
            let mut rarity = 0;
            while r >= ODDS[rarity] {
                r -= ODDS[rarity];
                rarity += 1;
            }
            let pool: Vec<usize> = (0..ITEMS.len()).filter(|i| ITEMS[*i].rarity == rarity).collect();
            pool[self.roll(pool.len() as u32) as usize]
        };
        if ITEMS[item].rarity == 3 {
            self.pity = 0;
        }
        let refund = (!self.owned.insert(item)).then_some(DUPE_REFUND[ITEMS[item].rarity]);
        self.amber += refund.unwrap_or(0);
        self.save();
        Some(Pull { item, refund })
    }

    pub fn pity_left(&self) -> u32 {
        PITY - self.pity
    }

    pub fn equip(&mut self, i: usize) {
        match ITEMS[i].kind {
            Kind::Rex { .. } => self.rex = Some(i),
            Kind::Meteor(_) => self.meteor = Some(i),
            Kind::Finish(m) => self.material = m,
            Kind::ComicSans => self.comic = true,
        }
        self.dirty = true;
    }

    pub fn has_piece(&self, p: Piece) -> bool {
        match p {
            Piece::Classic(_) | Piece::Letters(_) => true,
            Piece::Item(i) => self.owned.contains(&i),
            Piece::Good(i) => self.bought.contains(&i),
        }
    }

    pub fn wearing(&self, p: Piece) -> bool {
        match p {
            Piece::Classic(Slot::Rex) => self.rex.is_none(),
            Piece::Classic(Slot::Meteor) => self.meteor.is_none(),
            Piece::Classic(Slot::Font) => !self.comic,
            Piece::Classic(Slot::Sky) => self.sky.is_none(),
            Piece::Classic(Slot::Sound) => self.clack.is_none(),
            Piece::Classic(Slot::Letters) => false, // always one or another
            Piece::Letters(m) => self.material == m,
            Piece::Item(i) => match ITEMS[i].kind {
                Kind::Rex { .. } => self.rex == Some(i),
                Kind::Meteor(_) => self.meteor == Some(i),
                Kind::Finish(m) => self.material == m,
                Kind::ComicSans => self.comic,
            },
            Piece::Good(i) => self.using(i),
        }
    }

    /// Put it on, if it is yours to put on.
    pub fn wear(&mut self, p: Piece) -> bool {
        if !self.has_piece(p) {
            return false;
        }
        match p {
            Piece::Classic(Slot::Rex) => self.rex = None,
            Piece::Classic(Slot::Meteor) => self.meteor = None,
            Piece::Classic(Slot::Font) => self.comic = false,
            Piece::Classic(Slot::Sky) => self.sky = None,
            Piece::Classic(Slot::Sound) => self.clack = None,
            Piece::Classic(Slot::Letters) => self.material = 0,
            Piece::Letters(m) => self.material = m,
            Piece::Item(i) => self.equip(i),
            Piece::Good(i) => match SHOP[i].ware {
                Ware::Sky(_) => self.sky = Some(i),
                Ware::Clack(_) => self.clack = Some(i),
            },
        }
        self.dirty = true;
        true
    }

    fn cycle(&self, now: Option<usize>, want: fn(&Kind) -> bool) -> Option<usize> {
        self.owned.iter().copied().filter(|i| want(&ITEMS[*i].kind)).find(|i| now.is_none_or(|n| *i > n))
    }
    pub fn next_rex(&mut self) -> &'static str {
        self.rex = self.cycle(self.rex, |k| matches!(k, Kind::Rex { .. }));
        self.dirty = true;
        self.rex.map_or("CLASSIC REX", |i| ITEMS[i].name)
    }
    pub fn next_meteor(&mut self) -> &'static str {
        self.meteor = self.cycle(self.meteor, |k| matches!(k, Kind::Meteor(_)));
        self.dirty = true;
        self.meteor.map_or("CLASSIC METEOR", |i| ITEMS[i].name)
    }
    pub fn next_material(&mut self) -> usize {
        self.material = (1..=8).map(|d| (self.material + d) % 8).find(|m| self.has_material(*m)).unwrap_or(0);
        self.dirty = true;
        self.material
    }
    pub fn toggle_font(&mut self) -> &'static str {
        if !self.has(Kind::ComicSans) {
            return "COMIC SANS IS LEGENDARY. KEEP PULLING.";
        }
        self.comic = !self.comic;
        self.dirty = true;
        if self.comic { "COMIC SANS" } else { "COWARD" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rich() -> Meta {
        Meta { amber: u64::MAX / 2, rng: 0x9E37_79B9_7F4A_7C15, ..Default::default() }
    }

    #[test]
    fn odds_add_up_and_match_reality() {
        assert_eq!(ODDS.iter().sum::<u32>(), 100);
        let mut m = rich();
        let mut seen = [0u32; 4];
        for _ in 0..200_000 {
            m.pity = 0; // measure the raw odds
            seen[ITEMS[m.pull().unwrap().item].rarity] += 1;
        }
        for (s, o) in seen.iter().zip(ODDS) {
            let pct = *s as f32 / 2000.0;
            assert!((pct - o as f32).abs() < 0.5, "{seen:?}");
        }
    }

    #[test]
    fn pity_is_always_comic_sans() {
        let mut m = rich();
        for _ in 0..200 {
            m.pity = PITY - 1;
            assert_eq!(ITEMS[m.pull().unwrap().item].name, "COMIC SANS");
            assert_eq!(m.pity, 0);
        }
        // and nobody ever waits longer than advertised
        let mut dry = 0;
        for _ in 0..20_000 {
            dry = if ITEMS[m.pull().unwrap().item].rarity == 3 { 0 } else { dry + 1 };
            assert!(dry < PITY);
        }
    }

    #[test]
    fn broke_players_cannot_pull() {
        let mut m = Meta { amber: PULL_COST - 1, rng: 1, ..Default::default() };
        assert!(m.pull().is_none());
        assert_eq!((m.amber, m.pulls), (PULL_COST - 1, 0));
    }

    #[test]
    fn duplicates_refund() {
        let mut m = rich();
        m.owned.extend(0..ITEMS.len());
        let before = m.amber;
        let p = m.pull().unwrap();
        assert_eq!(m.amber, before - PULL_COST + p.refund.unwrap());
    }

    #[test]
    fn streak_grows_breaks_and_revives() {
        let mut m = rich();
        for d in 0..5 {
            m.day_offset = d;
            m.check_day();
            m.check_day(); // same day twice counts once
            assert_eq!(m.streak, d as u32 + 1);
        }
        m.day_offset = 2; // clock moved backwards
        m.check_day();
        assert_eq!((m.streak, m.lost), (5, None));
        m.day_offset = 7;
        m.check_day();
        assert_eq!((m.streak, m.lost), (1, Some(5)));
        m.revive();
        assert_eq!((m.streak, m.lost), (6, None));
    }

    #[test]
    fn shop_sells_once_then_toggles() {
        let mut m = Meta { amber: 600, ..Default::default() };
        assert!(matches!(m.shop(11), Sale::TooPoor(d) if d > 365 * 60));
        assert!(matches!(m.shop(0), Sale::Bought));
        assert_eq!((m.amber, m.sky), (100, Some(0)));
        assert!(matches!(m.shop(0), Sale::Removed));
        assert!(matches!(m.shop(0), Sale::Equipped));
        assert_eq!(m.amber, 100);
        assert!(SHOP.windows(2).all(|w| w[0].price <= w[1].price));
        let mut n = Meta::default();
        n.parse(&m.serialize());
        assert_eq!((n.sky, n.has_bought(0)), (Some(0), true));
        n.parse("sky=SKY: THE ACTUAL SUN\n"); // nice try
        assert_eq!(n.sky, None);
    }

    #[test]
    fn cookie_pays_exactly() {
        let mut m = Meta::default();
        (0..50).for_each(|_| { m.click_cookie(false); });
        assert!((m.amber as f64 + m.crumbs - 10.0).abs() < 1e-6);
        m.amber = 1000;
        assert!(matches!(m.buy_upgrade(1), Sale::Bought));
        assert_eq!((m.amber, m.ups[1]), (880, 1));
        assert!(m.upgrade_cost(1) == 144);
        let before = m.amber as f64 + m.crumbs;
        (0..6000).for_each(|_| m.bake(1.0 / 60.0));
        assert!((m.amber as f64 + m.crumbs - before - 1.0).abs() < 1e-3);
        m.ups = [500; 7];
        m.upgrade_cost(6); // absurd, but must not panic
    }

    /// Plays perfectly for eight hours a day: the top shelf must stay ridiculous but not impossible.
    #[test]
    fn the_sun_is_almost_unachievable() {
        let mut m = Meta::default();
        let mut mins = 0u64;
        while m.amber < SHOP[11].price {
            mins += 1;
            m.earn(AMBER_PER_DAY as f64 / 480.0 + 60.0 * m.per_second() + 20.0 * m.per_click());
            // Buy whatever pays for itself soonest, if it would pay off before the goal does.
            let rate = |i: usize| UPGRADES[i].rate * 60.0 + UPGRADES[i].click * 20.0;
            let i = (0..7).min_by(|a, b| {
                let f = |i: usize| m.upgrade_cost(i) as f64 / rate(i);
                f(*a).total_cmp(&f(*b))
            }).unwrap();
            let left = (SHOP[11].price - m.amber.min(SHOP[11].price)) as f64 / (60.0 * m.per_second() + 10.0);
            if m.amber >= m.upgrade_cost(i) && (m.upgrade_cost(i) as f64 / rate(i)) < left {
                m.amber -= m.upgrade_cost(i);
                m.ups[i] += 1;
            }
            assert!(mins < 480 * 3650, "truly impossible");
        }
        let days = mins / 480;
        println!("the sun: {days} working days, upgrades {:?}", m.ups);
        assert!(days > 60, "too easy: {days} days");
    }

    #[test]
    fn discoveries_pay_once_and_persist() {
        let mut m = Meta::default();
        m.discover(1);
        let amber = m.amber;
        m.discover(1);
        assert_eq!(m.amber, amber);
        assert!(m.first_hint(3) && !m.first_hint(3));
        m.set_tutorial(2);
        let mut n = Meta::default();
        n.parse(&m.serialize());
        assert!(n.found(1) && !n.found(0) && !n.first_hint(3) && n.first_hint(0));
        assert_eq!(n.tutorial, 2);
    }

    #[test]
    fn grief_is_finite() {
        let mut m = rich();
        m.lost = Some(9);
        (0..GRIEF).for_each(|_| { m.command(); });
        assert_eq!(m.lost, None);
    }

    #[test]
    fn save_round_trips_and_tolerates_garbage() {
        let mut m = rich();
        for _ in 0..30 { m.pull(); }
        m.owned.insert(8);
        m.equip(8);
        m.bump(Stat::VimEscapes);
        m.lost = Some(3);
        m.pick_quality(3);
        m.judge("Iris, \"Xe\" = Graphics", (1280, 760), 1);
        let text = m.serialize();
        let mut n = Meta::default();
        n.parse(&text);
        assert_eq!(n.serialize(), text);
        let mut g = Meta { amber: 7, ..Default::default() };
        g.parse("amber=lots\nlevel.99=4\nlevel.0=4000000\nrex=COMIC SANS\ncomic=1\nmaterial=7\n???\n=\n");
        assert_eq!((g.amber, g.rex, g.comic, g.material), (7, None, false, 0));
        g.target(0); // must not overflow the shift
    }

    #[test]
    fn judgments_are_per_gpu_and_size() {
        let mut m = Meta::default();
        m.judge("A", (1000, 1000), 1);
        m.judge("A", (2000, 1000), 0);
        m.judge("A", (1000, 1000), 2);
        let mut n = Meta::default();
        n.parse(&(m.serialize() + "judged=9,1,1,A\njudged=1,1\njudged=\npicked=5\n"));
        assert_eq!((n.judged.len(), n.picked), (3, None));
        assert_eq!(n.judged("A", (1000, 1100)), Some(2), "the latest wins");
        assert_eq!(n.judged("A", (2000, 1000)), Some(0));
        assert_eq!((n.judged("A", (4000, 2000)), n.judged("B", (1000, 1000))), (None, None));
        (1..30).for_each(|i| n.judge("C", (100 * i, 100 * i), 1));
        assert_eq!(n.judged.len(), 8);
        n.forget_quality();
        assert_eq!(n.judged("C", (2900, 2900)), None);
    }

    #[test]
    fn inventory_holds_everything_once() {
        let all: Vec<Piece> = SLOTS.iter().flat_map(|s| s.pieces()).collect();
        assert_eq!(all.len(), 5 + 5 + ITEMS.len() + SHOP.len());
        for i in 0..ITEMS.len() {
            assert_eq!(all.iter().filter(|p| **p == Piece::Item(i)).count(), 1);
        }
        for i in 0..SHOP.len() {
            assert_eq!(all.iter().filter(|p| **p == Piece::Good(i)).count(), 1);
        }
    }

    #[test]
    fn only_owned_things_can_be_worn() {
        let mut m = Meta::default();
        let locked = |p: &Piece| matches!(p, Piece::Item(_) | Piece::Good(_));
        for p in SLOTS.iter().flat_map(|s| s.pieces()) {
            assert_eq!(m.wear(p), !locked(&p), "{p:?}");
        }
        m.owned.extend(0..ITEMS.len());
        m.bought.extend(0..SHOP.len());
        for s in SLOTS {
            for p in s.pieces() {
                assert!(m.wear(p));
                // Exactly one thing per slot, and it survives a restart.
                let mut n = Meta::default();
                n.parse(&m.serialize());
                for m in [&m, &n] {
                    assert_eq!(s.pieces().into_iter().filter(|q| m.wearing(*q)).collect::<Vec<_>>(), [p]);
                }
            }
        }
    }

    #[test]
    fn neglect_is_counted_in_days() {
        let mut m = Meta::default();
        m.check_day();
        assert_eq!((m.since, m.away), ([0; 5], 0), "no guilt on the first day");
        m.day_offset = 1;
        m.check_day();
        m.did(Habit::Commit);
        m.day_offset = 4;
        m.check_day();
        m.check_day();
        assert_eq!((m.since, m.away), ([4, 3, 4, 4, 4], 3));
        let mut n = Meta::default();
        n.parse(&m.serialize());
        assert_eq!(n.since, m.since);
        n.parse("since.6=9\nsince.0=lots\n");
        assert_eq!(n.since[0], 0);
        assert!(HABITS.iter().enumerate().all(|(i, h)| *h as usize == i));
    }

    #[test]
    fn weeks_settle_once() {
        let mut m = Meta { league: 2, ..Default::default() };
        m.check_week(100);
        assert_eq!((m.amber, m.league), (0, 2), "no prize for turning up");
        m.gain(1_000_000);
        m.report();
        let amber = m.amber;
        m.check_week(101);
        m.check_week(101);
        assert_eq!((m.amber, m.league, m.week_xp, m.reports), (amber + 150, 3, 0, 0));
        m.check_week(100); // clock moved backwards
        assert_eq!((m.week, m.league), (101, 3));
        m.check_week(109); // a long holiday costs one league, not eight
        assert_eq!((m.amber, m.league), (amber + 150, 2));
        let mut n = Meta::default();
        m.week_xp = 77;
        n.parse(&m.serialize());
        assert_eq!((n.week, n.week_xp, n.league), (109, 77, 2));
        n.parse("league=900\nreports=4000000000\n");
        n.board();
    }

    #[test]
    fn calendar() {
        assert_eq!(civil(1970, 1, 1), 0);
        assert_eq!(civil(2000, 3, 1), 11017);
        assert_eq!(civil(2027, 1, 1) - civil(2026, 12, 31), 1);
    }
}
