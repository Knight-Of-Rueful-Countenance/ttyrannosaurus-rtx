//! TTYrannosaurus RTX: a terminal emulator where every character is a 3D object.
// The web version has no command line, consoles or files, so the parts about those go unused.
#![cfg_attr(target_arch = "wasm32", allow(dead_code, unused_imports))]
mod audio;
mod clip;
mod console;
mod desixel;
mod gpu;
#[cfg(not(target_arch = "wasm32"))]
mod headless;
#[cfg(not(target_arch = "wasm32"))]
mod judge;
#[cfg(not(target_arch = "wasm32"))]
mod kitty;
mod league;
mod mesh;
mod meta;
mod mouse;
mod music;
mod nest;
mod pictures;
mod pty;
mod resync;
mod select;
mod sim;
#[cfg(not(target_arch = "wasm32"))]
mod sixel;
#[cfg(not(target_arch = "wasm32"))]
mod tab;
mod term;
#[cfg(target_arch = "wasm32")]
mod web;

use audio::Audio;
use gpu::{Gpu, QUALITY};
use mesh::Library;
use meta::Meta;
use select::Selection;
use sim::{Action, Hint, Panel, Sim, ACTIONS, MATERIALS};
use std::sync::Arc;
use web_time::{Duration, Instant};
use term::Term;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, Touch, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};
use winit::window::{Window, WindowId};

#[cfg(not(target_arch = "wasm32"))]
const HELP: &str = "TTYrannosaurus RTX - a terminal emulator where every character is a 3D object

usage: trtx [options] [-- shell args...]

  --quality <0-4>    0 POTATO, 1 GAMER, 2 RTX ON, 3 RTX ONNER, 4 5090. By default your GPU is timed, and
                     what you pick from the menu is remembered. auto forgets both and starts over
  --rtx-off          same as --quality 0, for cowards
  --material <0-4>   0 chrome, 1 gold, 2 glass, 3 meat, 4 sensible matte
  --calm             no animations; an almost defensible terminal
  --mute             start silent
  --no-music         start without the orchestra
  --export-music <file.wav>  save the soundtrack and exit
  --font <file.ttf>  font to extrude
  --cell <px>        character cell height in pixels (default 26)
  --save <file>      where to keep Amber and unlocks (default: your app data folder)
  --script <file>    render a scripted session without a window (see headless.rs)
  --sixel            run inside this terminal instead of a window, if it can show sixel images
                     F1 (F12 on Linux) opens the menu, then a letter picks from it, F2 closes
                     whatever is in the way
  --kitty            the same with kitty graphics, for Ghostty and kitty: every colour, and faster
  --install-tab      add TTYrannosaurus RTX to Windows Terminal's new tab menu
  --uninstall-tab    remove it again
  --size <WxH>       frame size for --script (default 1280x720)

keys: Ctrl+Shift+Space opens a menu of everything. Ctrl +/- resizes text. Ctrl+Shift plus:";

pub struct Opts {
    quality: Option<usize>,
    /// Forget what the user picked and how the GPU did.
    rejudge: bool,
    material: Option<usize>,
    save: Option<String>,
    calm: bool,
    mute: bool,
    music: bool,
    font: Option<String>,
    cell: f32,
    script: Option<String>,
    sixel: bool,
    kitty: bool,
    size: (u32, u32),
    shell: Vec<String>,
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_args() -> Result<Opts, String> {
    let mut o = Opts {
        quality: None,
        rejudge: false,
        material: None,
        save: None,
        calm: false,
        mute: false,
        music: true,
        font: None,
        cell: 26.0,
        script: None,
        sixel: false,
        kitty: false,
        size: (1280, 720),
        shell: vec![],
    };
    let mut a = std::env::args().skip(1);
    while let Some(k) = a.next() {
        let mut val = || a.next().ok_or(format!("{k} needs a value"));
        let idx = |s: String| s.parse::<usize>().ok().filter(|n| *n <= 4).ok_or("expected 0-4".to_string());
        match k.as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                for e in &ACTIONS {
                    println!("  {}  {}", e.key, e.name.to_lowercase());
                }
                println!("  X  close whatever is in the way");
                std::process::exit(0);
            }
            "--quality" => {
                let v = val()?;
                o.rejudge = v == "auto";
                o.quality = if o.rejudge { None } else { Some(idx(v).map_err(|_| "--quality expects 0-4 or auto")?) };
            }
            "--rtx-off" => o.quality = Some(0),
            "--material" => o.material = Some(idx(val()?)?),
            "--calm" => o.calm = true,
            "--mute" => o.mute = true,
            "--no-music" => o.music = false,
            "--export-music" => {
                music::export(&val()?)?;
                std::process::exit(0);
            }
            "--font" => o.font = Some(val()?),
            "--cell" => o.cell = val()?.parse().ok().filter(|c| (8.0..=200.0).contains(c)).ok_or("--cell expects 8-200")?,
            "--save" => o.save = Some(val()?),
            "--script" => o.script = Some(val()?),
            "--sixel" => o.sixel = true,
            "--kitty" => o.kitty = true,
            "--install-tab" => {
                println!("added to Windows Terminal: {}\nIf it is not in the new tab menu, restart Windows Terminal.", tab::install()?);
                std::process::exit(0);
            }
            "--uninstall-tab" => {
                println!("removed {}", tab::uninstall()?);
                std::process::exit(0);
            }
            "--size" => {
                let v = val()?;
                let p = v.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                o.size = p.filter(|(w, h)| (64..=7680).contains(w) && (64..=4320).contains(h)).ok_or("--size expects WxH")?;
            }
            "--" => o.shell = a.by_ref().collect(),
            _ => return Err(format!("unknown option {k}\n\n{HELP}")),
        }
    }
    Ok(o)
}

/// Terminal + physics + noises, independent of any window.
pub struct Core {
    pub term: Term,
    pub sim: Sim,
    pub lib: Library,
    pub audio: Audio,
    pub scroll: usize,
    pub quality: usize,
    #[cfg(not(target_arch = "wasm32"))]
    judge: judge::Judge,
    /// The user chose the quality, so leave it.
    picked: bool,
    dirty: bool,
    /// What was on the line when the current command was started.
    prompt: Option<String>,
    clipboard: clip::Clip,
    pub selection: Option<Selection>,
    /// The mouse button is down, and choosing text.
    dragging: bool,
    /// Shift is down, which keeps the mouse for us when a program has asked for it.
    pub shift: bool,
    /// The button a program has been told is down, and the cell it last heard about.
    told: (Option<u32>, (u16, u16)),
    /// A smaller one of us, if somebody has started one in here.
    inner: Option<Box<nest::Nest>>,
    /// When and where the mouse last went down, and how many times in a row.
    clicked: Option<(Instant, (i32, u16), u32)>,
}

/// The command on a line, without the prompt.
fn command<'a>(line: &'a str, prompt: Option<&str>) -> &'a str {
    let after = prompt.filter(|p| !p.trim().is_empty()).and_then(|p| line.strip_prefix(p));
    // Typed before the prompt appeared, or the prompt has changed since: look for a usual one.
    // First prompt terminator wins, so redirects later in the line are left alone.
    let usual = || ["❯ ", "> ", "$ ", "# ", "% ", ">"].iter().find_map(|m| line.split_once(m).map(|x| x.1));
    after.or_else(usual).unwrap_or(line).trim()
}

/// What a key press means to an open menu.
#[derive(Clone, Copy, PartialEq)]
pub enum Ui {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Esc,
    Other,
}

/// Breathing room around the text so the swaying camera never crops it.
pub const MARGIN: f32 = 1.08;

pub fn grid(w: u32, h: u32, cell: f32, cw: f32) -> (u16, u16) {
    let rows = (h as f32 / MARGIN / cell - 1.5).floor().clamp(3.0, 300.0);
    let cols = (w as f32 / MARGIN / (cell * cw)).floor().clamp(10.0, 600.0);
    (rows as u16, cols as u16)
}

/// Width and height of a character, for programs that want to know.
fn cell_px(cell: f32, cw: f32) -> (u32, u32) {
    ((cell * cw).round().max(1.0) as u32, cell.round().max(1.0) as u32)
}

impl Core {
    pub fn new(o: &Opts, w: u32, h: u32) -> Result<Self, String> {
        let lib = Library::new(o.font.as_deref())?;
        let (rows, cols) = grid(w, h, o.cell, lib.cell_w);
        // Scripted runs leave the real save alone unless told otherwise.
        let save = o.save.as_ref().map(Into::into).or_else(|| if o.script.is_none() { meta::default_path() } else { None });
        let mut sim = Sim::new(lib.cell_w, Meta::load(save));
        if let Some(m) = o.material {
            sim.material = m;
        }
        sim.calm = o.calm;
        if o.rejudge {
            sim.meta.forget_quality();
        }
        let quality = o.quality.or(sim.meta.picked);
        let audio = if o.script.is_some() { Audio::silent() } else { Audio::new(o.mute, o.music) };
        let term = Term::spawn(&o.shell, rows, cols, cell_px(o.cell, lib.cell_w))?;
        Ok(Self::with(term, sim, lib, audio, quality.unwrap_or(0), quality.is_some()))
    }

    fn with(term: Term, sim: Sim, lib: Library, audio: Audio, quality: usize, picked: bool) -> Self {
        Core { term, sim, lib, audio, scroll: 0, quality, #[cfg(not(target_arch = "wasm32"))] judge: Default::default(), picked, dirty: true, prompt: None, clipboard: Default::default(), selection: None, dragging: false, shift: false, told: (None, (0, 0)), inner: None, clicked: None }
    }

    /// Line under the cursor, i.e. what is about to be executed, and the part of it before the cursor.
    fn line(&self) -> (String, String) {
        let s = self.term.parser.screen();
        let (last, col) = s.cursor_position();
        // Long commands wrap, so walk back to where the line really starts.
        let full = |r: u16| s.row_wrapped(r) || s.cell(r, self.term.cols - 1).is_some_and(|c| c.has_contents() && !c.contents().contains(pictures::is_mark));
        let mut first = last;
        while first > 0 && full(first - 1) {
            first -= 1;
        }
        let above: String = s.rows(0, self.term.cols).skip(first as usize).take((last - first) as usize).collect();
        let row = |cols| s.rows(0, cols).nth(last as usize).unwrap_or_default();
        (above.clone() + &row(self.term.cols), above + &row(col))
    }

    /// Prompts come in every shape, so whatever is on the line when typing starts must be one.
    fn note_prompt(&mut self) {
        if self.prompt.is_none() && !self.term.parser.screen().alternate_screen() {
            self.prompt = Some(self.line().1);
        }
    }

    /// Do one of the things in the menu.
    pub fn act(&mut self, a: Action) {
        let white = [0.8, 0.9, 1.0];
        let calm = self.sim.calm;
        let sim = &mut self.sim;
        match a {
            Action::Menu => sim.toggle_menu(),
            Action::Dismiss => sim.dismiss(),
            Action::Calm => sim.toggle_calm(),
            Action::Pull => sim.pull(&self.audio),
            Action::Pass => sim.toggle(Panel::Pass),
            Action::Shop => {
                sim.toggle(Panel::Shop);
                if sim.is_open(Panel::Shop) {
                    sim.meta.discover(0);
                }
            }
            Action::Inventory => sim.toggle(Panel::Inventory),
            Action::Leaderboard => {
                sim.toggle(Panel::Leaderboard);
                if sim.is_open(Panel::Leaderboard) {
                    sim.meta.discover(6);
                }
            }
            Action::StarterPack => sim.toggle(Panel::Pack),
            Action::Ad => {
                sim.show_ad();
                if !calm {
                    sim.meta.discover(4);
                }
            }
            Action::Revive if !calm => sim.meta.revive(),
            Action::Revive => {}
            Action::Meteor => {
                sim.meteor(1);
                if !calm {
                    sim.meta.discover(2);
                }
            }
            Action::BlackHole => sim.black_hole(&self.audio),
            Action::Earthquake => sim.earthquake(1.5),
            Action::Quality => {
                self.quality = (self.quality + 1) % QUALITY.len();
                self.picked = true;
                // A web page that is too slow to use has no --quality to get out of it.
                if !cfg!(target_arch = "wasm32") {
                    sim.meta.pick_quality(self.quality);
                }
                sim.popup(QUALITY[self.quality].name, [1.0, 0.7, 0.1]);
            }
            Action::Letters => {
                sim.material = sim.meta.next_material();
                sim.popup(MATERIALS[sim.material], white);
                if MATERIALS[sim.material] == "MEAT" {
                    sim.meta.discover(1);
                }
            }
            Action::Sound => {
                let on = self.audio.toggle_sound();
                sim.popup(if on { "LOUD" } else { "SHHH" }, white);
            }
            Action::Orchestra => {
                let on = self.audio.toggle_music();
                sim.popup(if on { "MAESTRO" } else { "ORCHESTRA FIRED" }, white);
                if !on {
                    sim.meta.discover(3);
                }
            }
            Action::Dinosaur => {
                let n = sim.meta.next_rex();
                sim.popup(n, white);
            }
            Action::Font => {
                let n = sim.meta.toggle_font();
                sim.popup(n, white);
            }
            Action::MeteorSkin => {
                let n = sim.meta.next_meteor();
                sim.popup(n, white);
            }
            Action::Copy => {
                let some = self.selection.as_ref().map(|s| s.text.clone()).filter(|t| !t.is_empty());
                let said = if some.is_some() { "COPIED" } else { "COPIED THE LOT" };
                let text = some.unwrap_or_else(|| pictures::plain(&self.term.parser.screen().contents()));
                if self.clipboard.set(text) {
                    sim.popup(said, white);
                }
            }
            Action::Paste => {
                if let Some(t) = self.clipboard.get() {
                    self.paste(&t);
                }
            }
        }
    }

    /// The mouse belongs to the program right now, rather than to us.
    fn mouse_is_theirs(&self) -> bool {
        mouse::wanted(self.term.parser.screen()) && !self.shift && self.scroll == 0 && !self.sim.wants_click()
    }

    fn tell(&mut self, e: mouse::Event) {
        let (row, col) = self.sim.pointed();
        let at = ((col as u16).min(self.term.cols - 1), row as u16);
        // Moving within a letter is not news.
        if matches!(e, mouse::Event::Move(_)) && at == self.told.1 {
            return;
        }
        self.told.1 = at;
        if let Some(b) = mouse::report(self.term.parser.screen(), e, at) {
            self.term.write(&b);
        }
    }

    /// The left button went down: on something that wants to be clicked, or else on the text.
    /// Two clicks choose a word, three a line.
    pub fn mouse_down(&mut self) {
        if let Some(c) = self.under_mouse() {
            return c.mouse_down();
        }
        self.dragging = false;
        if self.sim.wants_click() {
            if let Some(a) = self.sim.click(&self.audio) {
                self.act(a);
            }
            return;
        }
        if self.mouse_is_theirs() {
            self.selection = None;
            self.told.0 = Some(mouse::LEFT);
            return self.tell(mouse::Event::Press(mouse::LEFT));
        }
        let s = self.term.parser.screen_mut();
        let (row, col) = self.sim.pointed();
        let (row, cell) = (row - s.scrollback() as i32, (col as u16).min(self.term.cols - 1));
        let again = self.clicked.filter(|(t, at, _)| t.elapsed() < Duration::from_millis(400) && *at == (row, cell));
        let n = again.map_or(1, |(_, _, n)| n % 3 + 1);
        self.clicked = Some((Instant::now(), (row, cell), n));
        self.selection = match n {
            1 => {
                self.dragging = true;
                let at = (row, col.round() as u16);
                Some((at, at))
            }
            2 => select::word(s, row, cell),
            _ => Some(((row, 0), (row, self.term.cols))),
        }
        .map(|(a, b)| Selection::new(s, a, b));
    }

    pub fn mouse_moved(&mut self) {
        if let Some(n) = &mut self.inner {
            return n.core.mouse_moved();
        }
        // What was pressed there is let go of there, wherever the mouse has been.
        if self.told.0.is_some() || !self.dragging && self.mouse_is_theirs() {
            return self.tell(mouse::Event::Move(self.told.0));
        }
        if let (true, Some(x)) = (self.dragging, &self.selection) {
            let s = self.term.parser.screen_mut();
            let (row, col) = self.sim.pointed();
            let to = (row - s.scrollback() as i32, col.round() as u16);
            if to != x.to {
                self.selection = Some(Selection::new(s, x.from, to));
            }
        }
    }

    /// Copy what is selected and let go of it, so that the next time means something else. False if nothing is.
    pub fn copy_selected(&mut self) -> bool {
        let some = self.selection.as_ref().is_some_and(|s| !s.text.is_empty());
        if some {
            self.act(Action::Copy);
            self.selection = None;
        }
        some
    }

    /// Copies if there is something to copy, and pastes otherwise. Two fingers on a touchpad.
    pub fn right_click(&mut self) {
        if let Some(c) = self.under_mouse() {
            return c.right_click();
        }
        self.dragging = false;
        if self.mouse_is_theirs() {
            self.tell(mouse::Event::Press(mouse::RIGHT));
            return self.tell(mouse::Event::Release(mouse::RIGHT));
        }
        // Not over a menu or a button, where nobody expects to be typing.
        if !self.sim.wants_click() && !self.copy_selected() {
            self.act(Action::Paste);
        }
    }

    pub fn mouse_up(&mut self) {
        if let Some(n) = &mut self.inner {
            n.core.mouse_up();
        }
        self.dragging = false;
        if let Some(b) = self.told.0.take() {
            self.tell(mouse::Event::Release(b));
        }
    }

    /// A key press: an open menu gets first refusal, everything else goes to the shell.
    pub fn press(&mut self, ui: Ui, bytes: &[u8]) {
        if self.menu_key(ui) {
            return;
        }
        match &mut self.inner {
            Some(n) => n.core.press(ui, bytes),
            None => self.send(bytes),
        }
    }

    /// Only panels the user opened take keys, and only navigation keys. Typing anything else
    /// closes the panel and still reaches the shell. Ads never take keys.
    fn menu_key(&mut self, ui: Ui) -> bool {
        let sim = &mut self.sim;
        if ui == Ui::Esc {
            return sim.close_opened();
        }
        match (sim.opened(), ui) {
            (None, _) => return false,
            (Some(Panel::Menu), Ui::Up) => sim.menu_move(0, -1),
            (Some(Panel::Menu), Ui::Down) => sim.menu_move(0, 1),
            (Some(Panel::Menu), Ui::Left) => sim.menu_move(-1, 0),
            (Some(Panel::Menu), Ui::Right) => sim.menu_move(1, 0),
            (Some(Panel::Menu), Ui::Enter) => {
                let a = sim.menu_take();
                self.act(a);
            }
            (Some(Panel::Shop), Ui::Up) => sim.shop_move(-1),
            (Some(Panel::Shop), Ui::Down) => sim.shop_move(1),
            (Some(Panel::Shop), Ui::Left | Ui::Right) => sim.shop_flip(),
            (Some(Panel::Shop), Ui::Enter) => sim.shop_buy(&self.audio),
            (Some(Panel::Inventory), Ui::Up) => sim.inventory_move(-1),
            (Some(Panel::Inventory), Ui::Down) => sim.inventory_move(1),
            (Some(Panel::Inventory), Ui::Left) => sim.inventory_flip(-1),
            (Some(Panel::Inventory), Ui::Right) => sim.inventory_flip(1),
            (Some(Panel::Inventory), Ui::Enter) => sim.inventory_wear(&self.audio),
            _ => {
                sim.close_opened();
                return false;
            }
        }
        true
    }

    /// Send bytes typed by the user to the shell, with appropriate ceremony.
    pub fn send(&mut self, bytes: &[u8]) {
        self.set_scroll(0);
        self.selection = None;
        match bytes {
            b"\r" => {
                let prompt = self.prompt.take();
                if !self.term.parser.screen().alternate_screen() {
                    let l = self.line().0;
                    self.sim.on_enter(command(&l, prompt.as_deref()), &self.audio);
                }
            }
            // Ctrl+C gets a new prompt.
            b"\x03" => {
                self.prompt = None;
                self.sim.on_key(false);
            }
            b"\x0c" => self.sim.black_hole(&self.audio),
            _ => {
                self.note_prompt();
                self.sim.on_key(bytes == b"\x7f");
            }
        }
        self.term.write(bytes);
    }

    pub fn paste(&mut self, text: &str) {
        if let Some(n) = &mut self.inner {
            return n.core.paste(text);
        }
        let mut t = text.replace("\r\n", "\r").replace('\n', "\r");
        if self.term.parser.screen().bracketed_paste() {
            // Never let pasted text terminate the bracket early.
            t = format!("\x1b[200~{}\x1b[201~", t.replace('\x1b', ""));
        }
        self.set_scroll(0);
        self.selection = None;
        self.note_prompt();
        self.term.write(t.as_bytes());
    }

    pub fn set_scroll(&mut self, n: usize) {
        if n != self.scroll {
            self.term.parser.screen_mut().set_scrollback(n);
            self.scroll = self.term.parser.screen().scrollback();
            if self.scroll >= self.term.rows as usize {
                self.sim.hint(Hint::Copy);
            }
            self.dirty = true;
        }
    }

    /// Scroll back, or press the arrow keys in full-screen apps.
    pub fn wheel(&mut self, lines: i32) {
        if let Some(n) = &mut self.inner {
            return n.core.wheel(lines);
        }
        if self.mouse_is_theirs() {
            // One notch is three lines.
            for _ in 0..lines.unsigned_abs().div_ceil(3) {
                self.tell(mouse::Event::Wheel { up: lines > 0 });
            }
        } else if self.term.parser.screen().alternate_screen() {
            let key: &[u8] = if lines > 0 { b"\x1b[A" } else { b"\x1b[B" };
            self.term.write(&key.repeat(lines.unsigned_abs() as usize));
        } else {
            self.set_scroll((self.scroll as i32 + lines).max(0) as usize);
        }
    }

    /// `cell` is the height of a character in pixels.
    pub fn resize(&mut self, rows: u16, cols: u16, cell: f32) {
        self.term.set_cell(cell_px(cell, self.lib.cell_w));
        if (rows, cols) != (self.term.rows, self.term.cols) {
            self.term.resize(rows, cols);
            self.selection = None;
            self.dirty = true;
        }
    }

    pub fn tick(&mut self, dt: f32) {
        let news = self.term.pump();
        self.tick_inner(dt);
        let s = self.term.parser.screen_mut();
        if news && self.selection.as_mut().is_some_and(|x| !x.follow(s)) {
            self.selection = None;
        }
        let down = s.scrollback() as i32;
        self.sim.selected = self.selection.as_ref().map(|x| {
            let (a, b) = x.ends();
            ((a.0 + down, a.1), (b.0 + down, b.1))
        });
        if news || self.dirty || self.lib.comic != self.sim.meta.comic {
            self.dirty = false;
            self.sim.sync(&self.term, &mut self.lib, &self.audio);
        }
        self.sim.muted = self.audio.is_muted();
        self.sim.update(dt, &self.audio);
        self.audio.set_mix(self.sim.mix());
    }
}

fn fps_joke(fps: f32) -> &'static str {
    match fps as u32 {
        0..=2 => "(SLIDESHOW)",
        3..=14 => "(BUY A 5090)",
        15..=33 => "(CINEMATIC)",
        34..=70 => "(ADEQUATE)",
        _ if cfg!(target_arch = "wasm32") => "(NOT STUPID ENOUGH, F1 THEN Q)",
        _ => "(NOT STUPID ENOUGH, CTRL+SHIFT+Q)",
    }
}

pub fn default_quality(info: &wgpu::AdapterInfo) -> usize {
    if cfg!(target_arch = "wasm32") {
        return 1;
    }
    match info.device_type {
        _ if info.name.contains("5090") => 4,
        wgpu::DeviceType::DiscreteGpu => 2,
        _ => 0,
    }
}

struct Win {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    cfg: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    core: Core,
    cell: f32,
}

/// Where a window that is still starting up will appear. Only browsers make us wait for it.
#[cfg(target_arch = "wasm32")]
type Slot = std::rc::Rc<std::cell::RefCell<Option<Result<Win, String>>>>;

/// A finger on the screen.
struct Finger {
    id: u64,
    start: PhysicalPosition<f64>,
    /// How far down it has scrolled already.
    y: f64,
    swiping: bool,
}

struct App {
    finger: Option<Finger>,
    opts: Opts,
    win: Option<Win>,
    error: Option<String>,
    mods: ModifiersState,
    /// Keys that were already down when the window got focus, like the Enter that started us. Not meant for our shell.
    carried: Vec<PhysicalKey>,
    /// Seconds spent at an embarrassing frame rate.
    slow: f32,
    cell: f32,
    last: Instant,
    fps: f32,
    occluded: bool,
    #[cfg(target_arch = "wasm32")]
    soon: Slot,
}

impl Win {
    async fn new(window: Arc<Window>, opts: Opts) -> Result<Win, String> {
        let size = window.inner_size();
        #[cfg(not(target_arch = "wasm32"))]
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        // WebGPU, or WebGL where a browser does not have that, or will not let this GPU have it.
        #[cfg(target_arch = "wasm32")]
        let instance = wgpu::util::new_instance_with_webgpu_detection(&wgpu::InstanceDescriptor::default()).await;
        let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        })
        .await
        .ok_or("no GPU found. A 5090 would help.")?;
        let caps = surface.get_capabilities(&adapter);
        // The post shader does its own gamma, so avoid sRGB formats.
        let format = caps.formats.iter().copied().find(|f| !f.is_srgb()).ok_or("no usable surface format")?;
        let gpu = Gpu::new(&adapter, format).await?;
        let cfg = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 1,
        };
        surface.configure(&gpu.device, &cfg);
        let cell = opts.cell * window.scale_factor() as f32;
        let mut core = Core::new(&Opts { cell, ..opts }, cfg.width, cfg.height)?;
        if !core.picked {
            core.quality = default_quality(&gpu.info);
        }
        // Browsers keep most of Ctrl+Shift for themselves, just like terminals do.
        core.sim.in_tab = cfg!(target_arch = "wasm32");
        core.sim.popup("TTYRANNOSAURUS RTX", [0.2, 1.0, 0.35]);
        window.set_title(&format!("TTYrannosaurus RTX  |  {}", gpu.info.name));
        Ok(Win { window, surface, cfg, gpu, core, cell })
    }
}

impl App {
    fn open(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let attrs = Window::default_attributes().with_title("TTYrannosaurus RTX");
        #[cfg(not(target_arch = "wasm32"))]
        let attrs = attrs.with_inner_size(winit::dpi::LogicalSize::new(1280.0, 760.0));
        #[cfg(target_arch = "wasm32")]
        let attrs = winit::platform::web::WindowAttributesExtWebSys::with_canvas(attrs, web::canvas());
        let window = Arc::new(el.create_window(attrs).map_err(|e| e.to_string())?);
        let win = Win::new(window, std::mem::replace(&mut self.opts, blank()));
        #[cfg(not(target_arch = "wasm32"))]
        self.start(pollster::block_on(win)?);
        #[cfg(target_arch = "wasm32")]
        {
            let soon = self.soon.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let win = win.await;
                if let Ok(w) = &win {
                    w.window.request_redraw();
                }
                *soon.borrow_mut() = Some(win);
            });
        }
        Ok(())
    }

    fn start(&mut self, w: Win) {
        self.cell = w.cell;
        self.last = Instant::now();
        self.win = Some(w);
    }

    /// Pick up the window once it is ready, and anything the browser has fetched since.
    #[cfg(target_arch = "wasm32")]
    fn collect(&mut self) {
        let arrived = self.soon.borrow_mut().take();
        match arrived {
            Some(Ok(w)) => {
                let size = w.window.inner_size();
                self.start(w);
                self.resized(size);
                web::ready();
            }
            Some(Err(e)) => web::fail(&e),
            None => {}
        }
        if let Some(w) = &mut self.win {
            w.core.sim.meta.toasts.extend(web::take_toasts());
            if let Some(t) = web::take_pasted() {
                w.core.paste(&t);
            }
        }
    }

    fn resized(&mut self, s: winit::dpi::PhysicalSize<u32>) {
        if s.width == 0 || s.height == 0 {
            return;
        }
        if let Some(w) = &mut self.win {
            (w.cfg.width, w.cfg.height) = (s.width, s.height);
            w.surface.configure(&w.gpu.device, &w.cfg);
            w.core.sim.earthquake(0.5);
        }
        self.regrid();
    }

    fn regrid(&mut self) {
        if let Some(w) = &mut self.win {
            let (r, c) = grid(w.cfg.width, w.cfg.height, self.cell, w.core.lib.cell_w);
            w.core.resize(r, c, self.cell);
        }
    }

    /// Tap to click, swipe to scroll.
    fn touch(&mut self, t: Touch) {
        let Some(w) = &mut self.win else { return };
        match t.phase {
            TouchPhase::Started if self.finger.is_none() => {
                self.finger = Some(Finger { id: t.id, start: t.location, y: t.location.y, swiping: false });
            }
            TouchPhase::Moved => {
                let Some(f) = self.finger.as_mut().filter(|f| f.id == t.id) else { return };
                let (dx, dy) = (t.location.x - f.start.x, t.location.y - f.start.y);
                f.swiping |= dx.hypot(dy) > 12.0 * w.window.scale_factor();
                let lines = ((t.location.y - f.y) / self.cell as f64) as i32;
                if f.swiping && lines != 0 {
                    f.y += lines as f64 * self.cell as f64;
                    w.core.wheel(lines);
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                let Some(f) = self.finger.take_if(|f| f.id == t.id) else { return };
                if f.swiping || t.phase == TouchPhase::Cancelled {
                    return;
                }
                #[cfg(target_arch = "wasm32")]
                w.core.audio.wake();
                w.core.point([t.location.x as f32 / w.cfg.width as f32, t.location.y as f32 / w.cfg.height as f32]);
                #[cfg(target_arch = "wasm32")]
                if !w.core.wants_click() {
                    web::tapped();
                }
                w.core.mouse_down();
                w.core.mouse_up();
                // Fingers do not hover.
                w.core.point([-1.0, -1.0]);
            }
            _ => {}
        }
    }

    fn draw(&mut self) {
        #[cfg(target_arch = "wasm32")]
        self.collect();
        let dt = self.last.elapsed().as_secs_f32();
        self.last = Instant::now();
        self.fps += (1.0 / dt.max(1e-3) - self.fps) * 0.08;
        let Some(w) = &mut self.win else { return };
        w.core.sim.hud = format!("{} {:.0} FPS {}", QUALITY[w.core.quality].name, self.fps, fps_joke(self.fps));
        w.core.sim.add_meta_hud();
        w.core.tick(dt);
        #[cfg(not(target_arch = "wasm32"))]
        if self.occluded || w.window.is_minimized() == Some(true) {
            std::thread::sleep(Duration::from_millis(50));
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if judge::review(&mut w.core, &mut w.gpu, (w.cfg.width, w.cfg.height), dt, self.fps) {
            (self.last, self.fps) = (Instant::now(), 60.0);
        }
        self.slow = if self.fps < 20.0 && w.core.greed() > 0 { self.slow + dt } else { 0.0 };
        // Browsers will not say what the GPU is, so start in the middle and find out.
        if cfg!(target_arch = "wasm32") && self.slow > 2.5 && w.core.ease() {
            (self.slow, self.fps) = (0.0, 30.0);
        }
        if self.slow > 5.0 {
            w.core.sim.hint(Hint::Quality);
        }
        let frame = match w.surface.get_current_texture() {
            Ok(f) => f,
            Err(_) => return w.surface.configure(&w.gpu.device, &w.cfg),
        };
        let view = frame.texture.create_view(&Default::default());
        w.core.draw(&mut w.gpu, Some(&view), w.cfg.width, w.cfg.height);
        frame.present();
    }

    fn key(&mut self, e: KeyEvent) {
        let (ctrl, shift) = (self.mods.control_key(), self.mods.shift_key());
        if let PhysicalKey::Code(code) = e.physical_key {
            if let (true, true, Some(a), Some(w)) = (ctrl, shift, shortcut(code), &mut self.win) {
                return w.core.focus().act(a);
            }
            let zoom = match code {
                KeyCode::Equal | KeyCode::NumpadAdd => 2.0,
                KeyCode::Minus | KeyCode::NumpadSubtract => -2.0,
                _ => 0.0,
            };
            if ctrl && zoom != 0.0 {
                self.cell = (self.cell + zoom).clamp(10.0, 160.0);
                return self.regrid();
            }
        }
        let Some(w) = &mut self.win else { return };
        #[cfg(target_arch = "wasm32")]
        {
            w.core.audio.wake();
            let core = w.core.focus();
            if let (Key::Character(s), true, false) = (&e.logical_key, core.sim.is_open(Panel::Menu), ctrl) {
                let c = s.chars().next().unwrap_or(' ').to_ascii_uppercase();
                if let Some(a) = core.sim.menu_letter(c) {
                    return core.act(a);
                }
            }
            match e.logical_key {
                Key::Named(NamedKey::F1) => return core.act(Action::Menu),
                Key::Named(NamedKey::F2) => return core.act(Action::Dismiss),
                Key::Character(ref s) if ctrl && s.eq_ignore_ascii_case("c") && core.copy_selected() => return,
                _ => {}
            }
        }
        let app = w.core.innermost().term.parser.screen().application_cursor();
        if let Some(b) = encode(&e.logical_key, e.text.as_deref(), self.mods, app) {
            let ui = match &e.logical_key {
                Key::Named(NamedKey::ArrowUp) => Ui::Up,
                Key::Named(NamedKey::ArrowDown) => Ui::Down,
                Key::Named(NamedKey::ArrowLeft) => Ui::Left,
                Key::Named(NamedKey::ArrowRight) => Ui::Right,
                Key::Named(NamedKey::Enter) => Ui::Enter,
                Key::Named(NamedKey::Escape) => Ui::Esc,
                _ => Ui::Other,
            };
            w.core.press(ui, &b);
        }
    }
}

/// Ctrl+Shift+this.
fn shortcut(code: KeyCode) -> Option<Action> {
    match code {
        KeyCode::Space => Some(Action::Menu),
        KeyCode::KeyX => Some(Action::Dismiss),
        // Physical keys are named KeyA to KeyZ.
        _ => format!("{code:?}").strip_prefix("Key").and_then(|k| k.chars().next()).and_then(Action::from_key),
    }
}

fn blank() -> Opts {
    Opts { quality: None, rejudge: false, material: None, save: None, calm: false, mute: false, music: true, font: None, cell: 26.0, script: None, sixel: false, kitty: false, size: (1, 1), shell: vec![] }
}

/// Translate a key press into what terminals have agreed to pretend keys look like.
fn encode(key: &Key, text: Option<&str>, m: ModifiersState, app: bool) -> Option<Vec<u8>> {
    let (ctrl, alt, shift) = (m.control_key(), m.alt_key(), m.shift_key());
    let code = 1 + shift as u8 + 2 * alt as u8 + 4 * ctrl as u8;
    let csi = |c: char| {
        Some(if code > 1 {
            format!("\x1b[1;{code}{c}")
        } else if app {
            format!("\x1bO{c}")
        } else {
            format!("\x1b[{c}")
        })
    };
    let ss3 = |c: char| Some(if code > 1 { format!("\x1b[1;{code}{c}") } else { format!("\x1bO{c}") });
    let tilde = |n: u8| Some(if code > 1 { format!("\x1b[{n};{code}~") } else { format!("\x1b[{n}~") });
    if let Key::Named(n) = key {
        let s = match n {
            NamedKey::Enter => Some("\r".into()),
            NamedKey::Backspace => Some(if ctrl { "\x17" } else { "\x7f" }.into()),
            NamedKey::Tab => Some(if shift { "\x1b[Z" } else { "\t" }.into()),
            NamedKey::Escape => Some("\x1b".into()),
            NamedKey::Space => Some(if ctrl { "\0" } else { " " }.into()),
            NamedKey::ArrowUp => csi('A'),
            NamedKey::ArrowDown => csi('B'),
            NamedKey::ArrowRight => csi('C'),
            NamedKey::ArrowLeft => csi('D'),
            NamedKey::Home => csi('H'),
            NamedKey::End => csi('F'),
            NamedKey::Insert => tilde(2),
            NamedKey::Delete => tilde(3),
            NamedKey::PageUp => tilde(5),
            NamedKey::PageDown => tilde(6),
            NamedKey::F1 => ss3('P'),
            NamedKey::F2 => ss3('Q'),
            NamedKey::F3 => ss3('R'),
            NamedKey::F4 => ss3('S'),
            NamedKey::F5 => tilde(15),
            NamedKey::F6 => tilde(17),
            NamedKey::F7 => tilde(18),
            NamedKey::F8 => tilde(19),
            NamedKey::F9 => tilde(20),
            NamedKey::F10 => tilde(21),
            NamedKey::F11 => tilde(23),
            NamedKey::F12 => tilde(24),
            _ => None,
        };
        return s.map(String::into_bytes);
    }
    if let (Key::Character(s), true, false) = (key, ctrl, alt) {
        let c = s.chars().next()?.to_ascii_lowercase();
        return match c {
            'a'..='z' => Some(vec![c as u8 & 0x1f]),
            '[' | '\\' | ']' => Some(vec![c as u8 & 0x1f]),
            '/' | '-' | '_' => Some(vec![0x1f]),
            _ => None,
        };
    }
    // Ctrl+Alt together is AltGr, which already produced the right text.
    let t = text?;
    Some(if alt && !ctrl { format!("\x1b{t}") } else { t.to_string() }.into_bytes())
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.win.is_none() {
            match self.open(el) {
                Ok(()) => {}
                Err(e) => {
                    self.error = Some(e);
                    el.exit();
                }
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Occluded(o) => self.occluded = o,
            WindowEvent::ModifiersChanged(m) => {
                self.mods = m.state();
                if let Some(w) = &mut self.win {
                    w.core.shift = self.mods.shift_key();
                }
            }
            WindowEvent::KeyboardInput { event, is_synthetic, .. } => {
                let key = event.physical_key;
                if event.state == ElementState::Released {
                    self.carried.retain(|k| *k != key);
                } else if is_synthetic {
                    self.carried.push(key);
                } else if !(event.repeat && self.carried.contains(&key)) {
                    // Pressed again, or for the first time just as we got focus: that one is for us.
                    self.carried.retain(|k| *k != key);
                    self.key(event);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(w) = &mut self.win {
                    let uv = [position.x as f32 / w.cfg.width as f32, position.y as f32 / w.cfg.height as f32];
                    w.core.point(uv);
                    w.core.mouse_moved();
                }
            }
            WindowEvent::CursorLeft { .. } => {
                if let Some(w) = &mut self.win {
                    w.core.point([-1.0, -1.0]);
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                if let Some(w) = &mut self.win {
                    #[cfg(target_arch = "wasm32")]
                    w.core.audio.wake();
                    match state {
                        ElementState::Pressed => w.core.mouse_down(),
                        ElementState::Released => w.core.mouse_up(),
                    }
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } => {
                if let Some(w) = &mut self.win {
                    w.core.right_click();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => (y * 3.0) as i32,
                    MouseScrollDelta::PixelDelta(p) => (p.y / self.cell as f64) as i32,
                };
                if let Some(w) = &mut self.win {
                    w.core.wheel(lines);
                }
            }
            WindowEvent::Touch(t) => self.touch(t),
            WindowEvent::Resized(s) => self.resized(s),
            WindowEvent::RedrawRequested => self.draw(),
            _ => {}
        }
    }

    /// Let go of the window while its display connection is still open. Wayland crashes otherwise.
    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.win = None;
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if let Some(w) = &mut self.win {
            if w.core.term.exited() {
                return el.exit();
            }
            w.window.request_redraw();
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if let [_, flag, pid] = &args[..] {
        if flag == "--dump-console" {
            return resync::dump(pid.parse().map_err(|_| "bad pid")?);
        }
    }
    let opts = parse_args()?;
    if opts.script.is_some() {
        return headless::run(opts);
    }
    if opts.sixel || opts.kitty {
        return sixel::run(opts);
    }
    let silent = console::leave();
    let result = window(opts);
    if let (true, Err(e)) = (silent, &result) {
        console::complain(e);
    }
    result
}

/// The page loads us and this is called straight away.
#[cfg(target_arch = "wasm32")]
fn run() -> Result<(), String> {
    if !web::in_page() {
        return Ok(());
    }
    std::panic::set_hook(Box::new(|p| web::fail(&p.to_string())));
    // Letters small enough for some 45 in a row on a phone held upright.
    let cell = if web::phone() { 15.0 } else { blank().cell };
    let r = window(Opts { cell, ..blank() });
    if let Err(e) = &r {
        web::fail(e);
    }
    r
}

fn window(opts: Opts) -> Result<(), String> {
    let el = EventLoop::new().map_err(|e| e.to_string())?;
    // Browsers call us once per frame anyway.
    el.set_control_flow(if cfg!(target_arch = "wasm32") { ControlFlow::Wait } else { ControlFlow::Poll });
    #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
    let mut app = App {
        finger: None,
        cell: opts.cell,
        opts,
        win: None,
        error: None,
        mods: Default::default(),
        carried: vec![],
        slow: 0.0,
        last: Instant::now(),
        fps: 60.0,
        occluded: false,
        #[cfg(target_arch = "wasm32")]
        soon: Default::default(),
    };
    #[cfg(target_arch = "wasm32")]
    {
        winit::platform::web::EventLoopExtWebSys::spawn_app(el, app);
        Ok(())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        el.run_app(&mut app).map_err(|e| e.to_string())?;
        app.error.map_or(Ok(()), Err)
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::command;

    #[test]
    fn commands_are_found_after_any_prompt() {
        for p in ["PS C:\\x> ", "me@pc:~$ ", "❯ ", "➜  ~ ", "➜  trtx git:(main) ✗ ", "~/x (main) λ ", "$5 # > "] {
            assert_eq!(command(&format!("{p}rm a > b"), Some(p)), "rm a > b", "{p}");
        }
        // The screen may or may not keep the space at the end.
        assert_eq!(command("➜  ~ clear", Some("➜  ~")), "clear");
        // Typed ahead of the prompt.
        for early in [None, Some(""), Some("building 45%")] {
            assert_eq!(command("PS C:\\x> cls", early), "cls");
            assert_eq!(command("❯ echo hi > x", early), "echo hi > x");
        }
        assert_eq!(command("no prompt here", None), "no prompt here");
    }
}
