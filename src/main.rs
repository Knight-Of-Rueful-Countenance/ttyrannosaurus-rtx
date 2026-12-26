//! TTYrannosaurus RTX: a terminal emulator where every character is a 3D object.
mod audio;
mod gpu;
mod headless;
mod mesh;
mod meta;
mod music;
mod resync;
mod sim;
mod term;

use audio::Audio;
use gpu::{Gpu, QUALITY};
use mesh::Library;
use meta::Meta;
use sim::{Sim, MATERIALS};
use std::sync::Arc;
use std::time::{Duration, Instant};
use term::Term;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};
use winit::window::{Window, WindowId};

const HELP: &str = "TTYrannosaurus RTX - a terminal emulator where every character is a 3D object

usage: trtx [options] [-- shell args...]

  --quality <0-4>    0 POTATO, 1 GAMER, 2 RTX ON, 3 RTX ONNER, 4 5090 (default: judged by your GPU)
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
  --size <WxH>       frame size for --script (default 1280x720)

keys (all Ctrl+Shift): Q quality  M material  A calm  S sound  O orchestra  C copy screen  V paste
                       G fossil pull  P extinction pass  H shop (arrows, Enter)
                        R revive  W watch ad  X close overlay
                       D dinosaur  F font  T meteor skin
                       K meteor  B black hole  E earthquake   (Ctrl +/- resizes text)";

pub struct Opts {
    quality: Option<usize>,
    material: Option<usize>,
    save: Option<String>,
    calm: bool,
    mute: bool,
    music: bool,
    font: Option<String>,
    cell: f32,
    script: Option<String>,
    size: (u32, u32),
    shell: Vec<String>,
}

fn parse_args() -> Result<Opts, String> {
    let mut o = Opts {
        quality: None,
        material: None,
        save: None,
        calm: false,
        mute: false,
        music: true,
        font: None,
        cell: 26.0,
        script: None,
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
                std::process::exit(0);
            }
            "--quality" => o.quality = Some(idx(val()?)?),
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
    dirty: bool,
}

/// Breathing room around the text so the swaying camera never crops it.
pub const MARGIN: f32 = 1.08;

pub fn grid(w: u32, h: u32, cell: f32, cw: f32) -> (u16, u16) {
    let rows = (h as f32 / MARGIN / cell - 1.5).floor().clamp(3.0, 300.0);
    let cols = (w as f32 / MARGIN / (cell * cw)).floor().clamp(10.0, 600.0);
    (rows as u16, cols as u16)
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
        let audio = if o.script.is_some() { Audio::silent() } else { Audio::new(o.mute, o.music) };
        Ok(Core { term: Term::spawn(&o.shell, rows, cols)?, sim, lib, audio, scroll: 0, dirty: true })
    }

    /// Line under the cursor, i.e. what is about to be executed.
    fn line(&self) -> String {
        let s = self.term.parser.screen();
        let last = s.cursor_position().0;
        // Long commands wrap, so walk back to where the line really starts.
        let full = |r: u16| s.row_wrapped(r) || s.cell(r, self.term.cols - 1).is_some_and(|c| c.has_contents());
        let mut first = last;
        while first > 0 && full(first - 1) {
            first -= 1;
        }
        s.rows(0, self.term.cols).skip(first as usize).take((last - first + 1) as usize).collect()
    }

    /// Send bytes typed by the user to the shell, with appropriate ceremony.
    pub fn send(&mut self, bytes: &[u8]) {
        self.set_scroll(0);
        match bytes {
            b"\r" => {
                if !self.term.parser.screen().alternate_screen() {
                    let l = self.line();
                    self.sim.on_enter(&l, &self.audio);
                }
            }
            b"\x0c" => self.sim.black_hole(&self.audio),
            _ => self.sim.on_key(bytes == b"\x7f"),
        }
        self.term.write(bytes);
    }

    pub fn paste(&mut self, text: &str) {
        let mut t = text.replace("\r\n", "\r").replace('\n', "\r");
        if self.term.parser.screen().bracketed_paste() {
            // Never let pasted text terminate the bracket early.
            t = format!("\x1b[200~{}\x1b[201~", t.replace('\x1b', ""));
        }
        self.set_scroll(0);
        self.term.write(t.as_bytes());
    }

    pub fn set_scroll(&mut self, n: usize) {
        if n != self.scroll {
            self.term.parser.screen_mut().set_scrollback(n);
            self.scroll = self.term.parser.screen().scrollback();
            self.dirty = true;
        }
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        if (rows, cols) != (self.term.rows, self.term.cols) {
            self.term.resize(rows, cols);
            self.dirty = true;
        }
    }

    pub fn tick(&mut self, dt: f32) {
        if self.term.pump() || self.dirty || self.lib.comic != self.sim.meta.comic {
            self.dirty = false;
            self.sim.sync(&self.term, &mut self.lib, &self.audio);
        }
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
        _ => "(NOT STUPID ENOUGH, CTRL+SHIFT+Q)",
    }
}

pub fn default_quality(info: &wgpu::AdapterInfo) -> usize {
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
}

struct App {
    opts: Opts,
    win: Option<Win>,
    error: Option<String>,
    mods: ModifiersState,
    quality: usize,
    cell: f32,
    last: Instant,
    fps: f32,
    occluded: bool,
}

impl App {
    fn open(&mut self, el: &ActiveEventLoop) -> Result<Win, String> {
        let attrs = Window::default_attributes()
            .with_title("TTYrannosaurus RTX")
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 760.0));
        let window = Arc::new(el.create_window(attrs).map_err(|e| e.to_string())?);
        let size = window.inner_size();
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .ok_or("no GPU found. A 5090 would help.")?;
        let caps = surface.get_capabilities(&adapter);
        // The post shader does its own gamma, so avoid sRGB formats.
        let format = caps.formats.iter().copied().find(|f| !f.is_srgb()).ok_or("no usable surface format")?;
        let gpu = Gpu::new(&adapter, format)?;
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
        self.quality = self.opts.quality.unwrap_or_else(|| default_quality(&gpu.info));
        self.cell = self.opts.cell * window.scale_factor() as f32;
        let mut core = Core::new(&Opts { cell: self.cell, ..std::mem::replace(&mut self.opts, blank()) }, cfg.width, cfg.height)?;
        core.sim.popup("TTYRANNOSAURUS RTX", [0.2, 1.0, 0.35]);
        window.set_title(&format!("TTYrannosaurus RTX  |  {}", gpu.info.name));
        Ok(Win { window, surface, cfg, gpu, core })
    }

    fn regrid(&mut self) {
        if let Some(w) = &mut self.win {
            let (r, c) = grid(w.cfg.width, w.cfg.height, self.cell, w.core.lib.cell_w);
            w.core.resize(r, c);
        }
    }

    fn draw(&mut self) {
        let dt = self.last.elapsed().as_secs_f32();
        self.last = Instant::now();
        self.fps += (1.0 / dt.max(1e-3) - self.fps) * 0.08;
        let Some(w) = &mut self.win else { return };
        w.core.sim.hud = format!("{} {:.0} FPS {}", QUALITY[self.quality].name, self.fps, fps_joke(self.fps));
        w.core.sim.add_meta_hud();
        w.core.tick(dt);
        if self.occluded || w.window.is_minimized() == Some(true) {
            std::thread::sleep(Duration::from_millis(50));
            return;
        }
        let frame = match w.surface.get_current_texture() {
            Ok(f) => f,
            Err(_) => return w.surface.configure(&w.gpu.device, &w.cfg),
        };
        let view = frame.texture.create_view(&Default::default());
        let inst = w.core.sim.instances(&mut w.core.lib);
        let g = w.core.sim.globals(w.cfg.width, w.cfg.height);
        w.gpu.render(&view, w.cfg.width, w.cfg.height, self.quality, &w.core.lib, &inst, g);
        frame.present();
    }

    /// Ctrl+Shift shortcuts. Returns true when the key was ours.
    fn shortcut(&mut self, code: KeyCode) -> bool {
        let Some(w) = &mut self.win else { return false };
        let core = &mut w.core;
        let white = [0.8, 0.9, 1.0];
        match code {
            KeyCode::KeyQ => {
                self.quality = (self.quality + 1) % QUALITY.len();
                core.sim.popup(QUALITY[self.quality].name, [1.0, 0.7, 0.1]);
            }
            KeyCode::KeyM => {
                core.sim.material = core.sim.meta.next_material();
                core.sim.popup(MATERIALS[core.sim.material], white);
            }
            KeyCode::KeyA => core.sim.toggle_calm(),
            KeyCode::KeyS => {
                let on = core.audio.toggle_sound();
                core.sim.popup(if on { "LOUD" } else { "SHHH" }, white);
            }
            KeyCode::KeyO => {
                let on = core.audio.toggle_music();
                core.sim.popup(if on { "MAESTRO" } else { "ORCHESTRA FIRED" }, white);
            }
            KeyCode::KeyG => core.sim.pull(&core.audio),
            KeyCode::KeyP => core.sim.toggle_pass(),
            KeyCode::KeyH => core.sim.toggle_shop(),
            KeyCode::ArrowUp if core.sim.shop_open => core.sim.shop_move(-1),
            KeyCode::ArrowDown if core.sim.shop_open => core.sim.shop_move(1),
            KeyCode::ArrowLeft | KeyCode::ArrowRight if core.sim.shop_open => core.sim.shop_flip(),
            KeyCode::Enter if core.sim.shop_open => core.sim.shop_buy(&core.audio),
            KeyCode::KeyR => core.sim.meta.revive(),
            KeyCode::KeyW => core.sim.show_ad(),
            KeyCode::KeyX => core.sim.dismiss(),
            KeyCode::KeyD => {
                let n = core.sim.meta.next_rex();
                core.sim.popup(n, white);
            }
            KeyCode::KeyF => {
                let n = core.sim.meta.toggle_font();
                core.sim.popup(n, white);
            }
            KeyCode::KeyT => {
                let n = core.sim.meta.next_meteor();
                core.sim.popup(n, white);
            }
            KeyCode::KeyK => core.sim.meteor(1),
            KeyCode::KeyB => core.sim.black_hole(&core.audio),
            KeyCode::KeyE => core.sim.earthquake(1.5),
            KeyCode::KeyC => {
                let text = core.term.parser.screen().contents();
                if arboard::Clipboard::new().and_then(|mut c| c.set_text(text)).is_ok() {
                    core.sim.popup("COPIED", white);
                }
            }
            KeyCode::KeyV => {
                if let Ok(t) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                    core.paste(&t);
                }
            }
            _ => return false,
        }
        true
    }

    fn key(&mut self, e: KeyEvent) {
        let (ctrl, shift) = (self.mods.control_key(), self.mods.shift_key());
        if let PhysicalKey::Code(code) = e.physical_key {
            if ctrl && shift && self.shortcut(code) {
                return;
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
        let app = w.core.term.parser.screen().application_cursor();
        if let Some(b) = encode(&e.logical_key, e.text.as_deref(), self.mods, app) {
            w.core.send(&b);
        }
    }
}

fn blank() -> Opts {
    Opts { quality: None, material: None, save: None, calm: false, mute: false, music: true, font: None, cell: 26.0, script: None, size: (1, 1), shell: vec![] }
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
                Ok(w) => self.win = Some(w),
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
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => self.key(event),
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(w) = &mut self.win {
                    let uv = [position.x as f32 / w.cfg.width as f32, position.y as f32 / w.cfg.height as f32];
                    w.core.sim.set_mouse(uv);
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                if let Some(w) = &mut self.win {
                    w.core.sim.click(&w.core.audio);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => (y * 3.0) as i32,
                    MouseScrollDelta::PixelDelta(p) => (p.y / self.cell as f64) as i32,
                };
                if let Some(w) = &mut self.win {
                    if w.core.term.parser.screen().alternate_screen() {
                        let key: &[u8] = if lines > 0 { b"\x1b[A" } else { b"\x1b[B" };
                        w.core.term.write(&key.repeat(lines.unsigned_abs() as usize));
                    } else {
                        w.core.set_scroll((w.core.scroll as i32 + lines).max(0) as usize);
                    }
                }
            }
            WindowEvent::Resized(s) if s.width > 0 && s.height > 0 => {
                if let Some(w) = &mut self.win {
                    (w.cfg.width, w.cfg.height) = (s.width, s.height);
                    w.surface.configure(&w.gpu.device, &w.cfg);
                    w.core.sim.earthquake(0.5);
                }
                self.regrid();
            }
            WindowEvent::RedrawRequested => self.draw(),
            _ => {}
        }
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
    let el = EventLoop::new().map_err(|e| e.to_string())?;
    el.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        cell: opts.cell,
        opts,
        win: None,
        error: None,
        mods: Default::default(),
        quality: 0,
        last: Instant::now(),
        fps: 60.0,
        occluded: false,
    };
    el.run_app(&mut app).map_err(|e| e.to_string())?;
    app.error.map_or(Ok(()), Err)
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
