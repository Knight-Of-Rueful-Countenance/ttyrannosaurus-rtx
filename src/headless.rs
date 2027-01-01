//! Scripted, windowless sessions: a real shell and real rendering, output to PNG.
//!
//!   type <text>      type text, one character every 60ms
//!   key <enter|backspace|esc|up|down|left|right|ctrl-l|ctrl-c>
//!   act <MENU ENTRY|MENU|DISMISS>   as if chosen from the menu
//!   wait <seconds>   let the simulation and the shell run
//!   quality <0-4> / material <0-4> / calm / meteor / hole / quake
//!   shop / tab / down / buy   open the shop, switch tab, move the selection, buy it
//!   pull / pass / ad / revive / dismiss / amber <n> / day <offset> / equip <ITEM NAME>
//!   neglect <days>   give the dinosaur something to bring up at the next pause
//!   league <0-5> / weekxp <n>   set the leaderboard up
//!   mouse <u> <v> / click <u> <v>   in 0-1 window coordinates
//!   press <u> <v> / release   the same click in two halves, to drag with mouse in between
//!   selected <text>  fail unless exactly this is selected, with \n between lines
//!   shot <file.png>  save a frame
//!   art <cover|banner|background> <file.png>   store page art, sized by --size
//!   wear <SHOP ITEM NAME>   own and use something from the shop
//!   film <file.mkv>  from here on, record 60 frames a second at near-lossless quality, and the sound effects as
//!                    <file.mkv>.wav. Needs ffmpeg, or TRTX_FFMPEG=<path to it>
//!   cut              stop recording
//!   judge            pick the quality by timing the GPU, as a window does when it opens
//!   bench <frames>   print average frame time at the current quality
//!   expect <text>    fail unless the screen contains text
//!   once <line>      fail unless exactly one screen line equals this
use crate::meta::ITEMS;
use crate::sim::{Action, Panel, ACTIONS};
use crate::{default_quality, gpu::{Gpu, Offscreen, QUALITY}, Core, Opts, Ui};
use std::io::Write;
use std::time::{Duration, Instant};

const SOUND: usize = 48000;

struct Film {
    ffmpeg: std::process::Child,
    mixer: crate::audio::Mixer,
    sound: Vec<u8>,
    path: String,
}

impl Film {
    fn new(path: &str, core: &mut Core, w: u32, h: u32) -> Result<Self, String> {
        let exe = std::env::var("TRTX_FFMPEG").unwrap_or_else(|_| "ffmpeg".into());
        let size = format!("{w}x{h}");
        let args = ["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-r", "60", "-i", "-"];
        let ffmpeg = std::process::Command::new(&exe)
            .args(args)
            .args(["-c:v", "libx264rgb", "-preset", "veryfast", "-crf", "8", path])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("{exe}: {e}"))?;
        Ok(Film { ffmpeg, mixer: core.audio.tape(SOUND as f32), sound: vec![], path: path.into() })
    }

    fn frame(&mut self, px: &[u8]) -> Result<(), String> {
        let mut s = [0.0; SOUND / 60 * 2];
        self.mixer.fill(&mut s);
        self.sound.extend(s.iter().flat_map(|v| ((v * 32767.0) as i16).to_le_bytes()));
        self.ffmpeg.stdin.as_mut().unwrap().write_all(px).map_err(|e| format!("ffmpeg: {e}"))
    }

    fn cut(mut self) -> Result<(), String> {
        drop(self.ffmpeg.stdin.take());
        let end = self.ffmpeg.wait().map_err(|e| e.to_string())?;
        if !end.success() {
            return Err(format!("ffmpeg: {end}"));
        }
        crate::music::wav(&format!("{}.wav", self.path), SOUND as u32, &self.sound)?;
        println!("filmed {}: {} frames", self.path, self.sound.len() / (SOUND / 60 * 4));
        Ok(())
    }
}

pub fn run(o: Opts) -> Result<(), String> {
    let path = o.script.clone().unwrap();
    let script = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
    let (w, h) = o.size;
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .ok_or("no GPU found")?;
    let mut gpu = pollster::block_on(Gpu::new(&adapter, Offscreen::FORMAT))?;
    println!("adapter: {} ({:?}, {:?})", gpu.info.name, gpu.info.device_type, gpu.info.backend);
    let mut core = Core::new(&o, w, h)?;
    if !core.picked {
        core.quality = default_quality(&gpu.info);
    }
    println!("grid: {}x{}", core.term.cols, core.term.rows);
    let screen = Offscreen::new(&gpu, w, h);

    fn draw(core: &mut Core, gpu: &mut Gpu, view: &wgpu::TextureView, w: u32, h: u32) {
        let q = core.quality;
        core.sim.hud = QUALITY[q].name.into();
        core.sim.add_meta_hud();
        let inst = core.sim.instances(&mut core.lib);
        let g = core.sim.globals(w, h);
        gpu.render(view, w, h, q, &core.lib, &inst, &core.sim.pictures, g);
    }

    let mut film: Option<Film> = None;
    let wait = |core: &mut Core, gpu: &mut Gpu, film: &mut Option<Film>, secs: f32| -> Result<(), String> {
        let n = (secs * 60.0).round().max(1.0) as u32;
        for _ in 0..n {
            let t = Instant::now();
            core.tick(1.0 / 60.0);
            if let Some(f) = film {
                draw(core, gpu, &screen.view, w, h);
                f.frame(&screen.read(gpu))?;
            }
            std::thread::sleep(Duration::from_millis(16).saturating_sub(t.elapsed()));
        }
        Ok(())
    };

    for (no, line) in script.lines().enumerate() {
        let line = line.trim();
        let (cmd, arg) = line.split_once(' ').unwrap_or((line, ""));
        let bad = || format!("line {}: bad command: {line}", no + 1);
        let idx = || arg.parse::<usize>().ok().filter(|n| *n <= 4).ok_or_else(bad);
        match cmd {
            "" | "#" => {}
            "type" => {
                for c in arg.chars() {
                    core.press(Ui::Other, c.to_string().as_bytes());
                    wait(&mut core, &mut gpu, &mut film, 0.06)?;
                }
            }
            "key" => {
                let (ui, b): (Ui, &[u8]) = match arg {
                    "enter" => (Ui::Enter, b"\r"),
                    "backspace" => (Ui::Other, b"\x7f"),
                    "ctrl-l" => (Ui::Other, b"\x0c"),
                    "ctrl-c" => (Ui::Other, b"\x03"),
                    "esc" => (Ui::Esc, b"\x1b"),
                    "up" => (Ui::Up, b"\x1b[A"),
                    "down" => (Ui::Down, b"\x1b[B"),
                    "left" => (Ui::Left, b"\x1b[D"),
                    "right" => (Ui::Right, b"\x1b[C"),
                    _ => return Err(bad()),
                };
                core.press(ui, b);
            }
            "wait" => wait(&mut core, &mut gpu, &mut film, arg.parse().map_err(|_| bad())?)?,
            "film" => film = Some(Film::new(arg, &mut core, w, h)?),
            "cut" => film.take().map_or(Ok(()), Film::cut)?,
            "wear" => {
                let i = crate::meta::SHOP.iter().position(|g| g.name == arg).ok_or_else(bad)?;
                core.sim.meta.bought.insert(i);
                core.sim.meta.wear(crate::meta::Piece::Good(i));
            }
            "quality" => core.quality = idx()?,
            "material" => core.sim.material = idx()?,
            "act" => {
                let a = match arg {
                    "MENU" => Action::Menu,
                    "DISMISS" => Action::Dismiss,
                    _ => ACTIONS.iter().find(|e| e.name == arg).ok_or_else(bad)?.action,
                };
                core.act(a);
            }
            "pull" => core.sim.pull(&core.audio),
            "shop" => core.sim.toggle(Panel::Shop),
            "tab" => core.sim.shop_flip(),
            "down" => core.sim.shop_move(1),
            "buy" => core.sim.shop_buy(&core.audio),
            "pass" => core.sim.toggle(Panel::Pass),
            "ad" => core.sim.show_ad(),
            "revive" => core.sim.meta.revive(),
            "dismiss" => core.sim.dismiss(),
            "amber" => core.sim.meta.amber = arg.parse().map_err(|_| bad())?,
            "neglect" => core.sim.neglect(arg.parse().map_err(|_| bad())?),
            "league" => core.sim.meta.league = arg.parse::<usize>().ok().filter(|n| *n < 6).ok_or_else(bad)?,
            "weekxp" => core.sim.meta.week_xp = arg.parse().map_err(|_| bad())?,
            "day" => core.sim.meta.day_offset = arg.parse().map_err(|_| bad())?,
            "equip" => {
                let i = ITEMS.iter().position(|i| i.name == arg).ok_or_else(bad)?;
                core.sim.meta.owned.insert(i);
                core.sim.meta.equip(i);
                core.sim.material = core.sim.meta.material;
            }
            "release" => core.mouse_up(),
            "selected" => {
                let s = core.selection.as_ref().map_or(String::new(), |s| s.text.replace('\n', "\\n"));
                if s != arg {
                    return Err(format!("line {}: expected {arg:?} to be selected, not {s:?}", no + 1));
                }
            }
            "mouse" | "click" | "press" => {
                let (x, y) = arg.split_once(' ').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?))).ok_or_else(bad)?;
                // Refresh the camera so the click lands where the last frame showed it.
                core.sim.globals(w, h);
                core.sim.set_mouse([x, y]);
                core.mouse_moved();
                if cmd != "mouse" {
                    core.mouse_down();
                }
                if cmd == "click" {
                    core.mouse_up();
                }
            }
            "calm" => core.sim.toggle_calm(),
            "meteor" => core.sim.meteor(1),
            "hole" => core.sim.black_hole(&core.audio),
            "quake" => core.sim.earthquake(1.5),
            "scroll" => core.set_scroll(arg.parse().map_err(|_| bad())?),
            "resize" => {
                let (c, r) = arg.split_once('x').ok_or_else(bad)?;
                core.resize(r.parse().map_err(|_| bad())?, c.parse().map_err(|_| bad())?, o.cell);
            }
            "shot" => {
                draw(&mut core, &mut gpu, &screen.view, w, h);
                image::save_buffer(arg, &screen.read(&gpu), w, h, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
                println!("saved {arg}");
            }
            "art" => {
                let (what, file) = arg.split_once(' ').ok_or_else(bad)?;
                let inst = core.sim.poster(what, &mut core.lib).ok_or_else(bad)?;
                let g = core.sim.globals(w, h);
                gpu.render(&screen.view, w, h, core.quality, &core.lib, &inst, &[], g);
                let mut px = screen.read(&gpu);
                if what == "background" {
                    // The page has to stay readable on top of it.
                    px.chunks_exact_mut(4).for_each(|p| p[..3].iter_mut().for_each(|c| *c = (*c as f32 * 0.55) as u8));
                }
                image::save_buffer(file, &px, w, h, image::ColorType::Rgba8).map_err(|e| e.to_string())?;
                println!("saved {file}");
            }
            "judge" => {
                let t = Instant::now();
                core.quality = crate::judge::measure(&mut core, &mut gpu, w, h, QUALITY.len() - 1);
                println!("judged {} in {} ms", QUALITY[core.quality].name, t.elapsed().as_millis());
            }
            "bench" => {
                let n: u32 = arg.parse().map_err(|_| bad())?;
                draw(&mut core, &mut gpu, &screen.view, w, h);
                gpu.device.poll(wgpu::Maintain::Wait);
                let t = Instant::now();
                for _ in 0..n {
                    core.tick(1.0 / 60.0);
                    draw(&mut core, &mut gpu, &screen.view, w, h);
                    gpu.device.poll(wgpu::Maintain::Wait);
                }
                let ms = t.elapsed().as_secs_f32() * 1000.0 / n as f32;
                println!("{:<10} {ms:8.1} ms/frame  {:6.1} fps", QUALITY[core.quality].name, 1000.0 / ms);
            }
            "once" => {
                let s = core.term.parser.screen().contents();
                let n = s.lines().filter(|l| l.trim_end() == arg).count();
                if n != 1 {
                    return Err(format!("line {}: expected exactly one line {arg:?}, found {n}:\n{s}", no + 1));
                }
            }
            "expect" => {
                let s = core.term.parser.screen().contents();
                if !s.contains(arg) {
                    return Err(format!("line {}: expected {arg:?} on screen, got:\n{s}", no + 1));
                }
                println!("ok: {arg}");
            }
            _ => return Err(bad()),
        }
    }
    film.map_or(Ok(()), Film::cut)
}
