//! Physics for text. Written with a straight face.
use crate::audio::{Audio, Sfx};
use crate::gpu::{Globals, Instance};
use crate::mesh::{Library, CUBE, METEOR, REX};
use crate::term::Term;
use glam::{vec3, vec4, EulerRot, Mat4, Quat, Vec3};
use std::f32::consts::{PI, TAU};

pub const MATERIALS: [&str; 5] = ["CHROME", "GOLD", "GLASS", "MEAT", "SENSIBLE MATTE"];
const MAX_DEBRIS: usize = 7000;
const FALL_TIME: f32 = 0.15;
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

pub struct Sim {
    pub rows: usize,
    pub cols: usize,
    pub calm: bool,
    pub material: usize,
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
const BAD_WORDS: [&str; 9] = [
    "error", "exception", "not recognized", "command not found", "fatal:", "failed", "panicked", "traceback", "cannot find",
];

impl Sim {
    pub fn new(cw: f32) -> Self {
        Sim {
            rows: 0,
            cols: 0,
            calm: false,
            material: 0,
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
                let mut fg = color(s.fgcolor(), s.bold()).unwrap_or(FG);
                let mut bg = color(s.bgcolor(), false);
                if s.inverse() {
                    let old = fg;
                    fg = bg.unwrap_or([0.01, 0.01, 0.03]);
                    bg = Some(old);
                }
                (n.fg, n.bg, n.ul) = (fg, bg, s.underline());
            }
        }
        let (cr, cc) = screen.cursor_position();
        self.cursor = (cr as usize, cc as usize, !screen.hide_cursor());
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

        // Did the screen scroll up by k lines?
        let score = |k: usize| (0..rows - k).filter(|r| !new_rows[*r].is_empty() && new_rows[*r] == old_rows[r + k]).count();
        let stay = score(0);
        let mut best = (0, stay);
        for k in 1..rows {
            let s = score(k);
            if s > best.1 {
                best = (k, s);
            }
        }
        let mut before = old_rows;
        if best.0 > 0 && best.1 >= 2 {
            let k = best.0;
            self.cells.drain(..k * cols);
            self.cells.resize(rows * cols, EMPTY);
            before.drain(..k);
            before.resize(rows, String::new());
            if !self.calm {
                for r in 0..rows {
                    for c in 0..cols {
                        let cell = &mut self.cells[r * cols + c];
                        cell.off.y -= k.min(4) as f32;
                        // Dominoes: a wave travels along each line.
                        cell.rvel.x -= 7.0 + 3.0 * (c as f32 * 0.35 + r as f32 * 0.7).sin();
                    }
                }
            }
        }

        let diff = |a: &Cell, b: &Cell| a.ch != b.ch;
        let changed = self.cells.iter().zip(&next).filter(|(a, b)| diff(a, b)).count();
        let small = changed <= 3 && !resized;
        let vanishing = self.cells.iter().zip(&next).filter(|(a, b)| a.ch != ' ' && b.ch == ' ').count();
        let mut budget = if self.hole > 0.0 || vanishing * 2 > changed { MAX_DEBRIS } else { 250 };
        let mut n_new = 0;
        for i in 0..next.len() {
            let (r, c) = (i / cols, i % cols);
            let (old, new) = (self.cells[i], next[i]);
            let cell = &mut self.cells[i];
            (cell.fg, cell.bg, cell.ul) = (new.fg, new.bg, new.ul);
            if !diff(&old, &new) {
                continue;
            }
            cell.ch = new.ch;
            cell.mesh = lib.glyph(new.ch);
            if self.calm {
                *cell = Cell { ch: cell.ch, mesh: cell.mesh, fg: cell.fg, bg: cell.bg, ul: cell.ul, seed: self.rng.f(), ..EMPTY };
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
            if old.mesh.is_some() && budget > 0 && (new.ch == ' ' || small) {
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

        // Set fire to bad news.
        if !self.calm && !resized && !screen.alternate_screen() {
            let mut failed = false;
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
                if BAD_WORDS.iter().any(|w| low.contains(w)) || red * 2 > ink {
                    failed = true;
                    for c in &mut self.cells[r * cols..(r + 1) * cols] {
                        c.heat = 1.0;
                    }
                }
            }
            if failed && self.fail_cd <= 0.0 && self.meteors.is_empty() {
                self.fail_cd = 3.0;
                self.shake = self.shake.max(0.5);
                let i = (self.rng.f() * 5.0) as usize;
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
        if backspace {
            self.combo = 0;
            self.rex_roar = self.rex_roar.max(0.35);
        } else {
            self.combo += 1;
            self.combo_t = 1.2;
            match self.combo {
                50 => self.popup("KEYBOARD WARRIOR", hex(0x34e8ff)),
                100 => self.popup("TOUCH GRASS", hex(0x3dff7c)),
                200 => self.popup("CARPAL TUNNEL SPEEDRUN", hex(0xf04dff)),
                _ => {}
            }
        }
    }

    /// Purely decorative reactions to a command. The shell does the real work.
    pub fn on_enter(&mut self, line: &str, audio: &Audio) {
        self.idle = 0.0;
        if self.calm {
            return;
        }
        let p = self.cursor_pos();
        self.shock(p, 0.6);
        self.rex_roar = 1.0;
        self.shake = self.shake.max(0.25);
        // First prompt terminator wins, so redirects later in the line are left alone.
        let cmd = ["> ", "$ ", "# ", "% ", ">"].iter().find_map(|m| line.split_once(m).map(|x| x.1)).unwrap_or(line);
        let cmd = cmd.trim().to_lowercase();
        let first = cmd.split_whitespace().next().unwrap_or("");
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
        let drama = self.combo as f32 / 50.0 + self.shake * 0.5 + self.hole * 0.3 + self.meteors.len() as f32 * 0.4;
        let hot = (busy + drama).min(1.0);
        [0.85, 0.6 + 0.35 * hot, 0.5 + 0.6 * hot]
    }

    pub fn toggle_calm(&mut self) {
        self.calm = !self.calm;
        if self.calm {
            self.debris.clear();
            self.meteors.clear();
            self.popup = None;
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
            audio.play(Sfx::Thud, 0.9 + self.rng.f() * 0.25 + (self.combo as f32 * 0.004).min(0.5));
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
            if let Some(bg) = c.bg {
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
        for m in self.meteors.iter().filter(|m| m.t > 0.0) {
            put(
                &mut out,
                METEOR,
                Instance {
                    pos: m.from.lerp(m.target, m.t * m.t).into(),
                    mat: 4.0,
                    rot: Quat::from_euler(EulerRot::XYZ, m.t * 5.0, m.t * 7.0, 0.0).into(),
                    scale: [1.7; 3],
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
            out[REX as usize].push(Instance {
                pos: (self.rex + vec3(0.12, 0.2 + hop + roar * 0.45 - flat * 0.6, roar * 0.8)).into(),
                mat: 4.0,
                rot: (Quat::from_rotation_y(self.rex_yaw - 0.35) * Quat::from_rotation_z(run + roar * 0.35)).into(),
                scale: [s * (1.0 + flat * 0.8), s * (1.0 + breathe) * (1.0 - flat * 0.88), s],
                seed: 0.0,
                color: [0.12, 1.0, 0.25],
                glow: 0.35 + roar * 0.8,
            });
        }
        // HUD
        let y = -(self.rows as f32) / 2.0 - 0.75;
        let half = self.cols as f32 * self.cw / 2.0;
        let hud = self.hud.clone();
        let w = hud.chars().count() as f32 * self.cw * 0.62;
        self.text(&mut out, lib, &hud, vec3(-half + w / 2.0, y, 0.0), 0.62, Quat::IDENTITY, [0.9, 0.15, 0.75], 0.7, 4.0);
        if self.combo >= 5 && !self.calm {
            let s = format!("COMBO x{}", self.combo);
            let size = (0.8 + self.combo as f32 * 0.012).min(1.6) * (1.0 + self.rex_hop * 0.25);
            let w = s.len() as f32 * self.cw * size;
            let hue = self.time * 5.0;
            let col = [0.0, 2.1, 4.2].map(|p: f32| 0.5 + 0.5 * (hue + p).cos());
            self.text(&mut out, lib, &s, vec3(half - w / 2.0, y + size * 0.25, 0.4), size, Quat::from_rotation_z(0.05 * (self.time * 8.0).sin()), col, 0.9, 1.0);
        }
        if let Some(p) = &self.popup {
            let n = p.text.chars().count() as f32;
            let fit = (half * 2.0 * 0.8 / (n * self.cw)).min(self.rows as f32 * 0.22);
            let k = (p.t / 0.22).min(1.0);
            let over = 1.0 + 0.35 * (-7.0 * p.t).exp() * (p.t * 22.0).cos();
            let gone = ((p.t - 1.4) / 0.3).clamp(0.0, 1.0);
            let rot = Quat::from_rotation_x((1.0 - k) * 3.0 + gone * 2.0) * Quat::from_rotation_y((self.time * 2.2).sin() * 0.28);
            self.text(&mut out, lib, &p.text.clone(), vec3(0.0, gone * 6.0, 4.0), fit * 0.8 * k * over * (1.0 - gone), rot, p.color, 0.5, 0.0);
        }
        out.resize(lib.meshes.len(), vec![]);
        out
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
        }
    }
}

fn put(out: &mut Vec<Vec<Instance>>, mesh: u32, i: Instance) {
    if mesh as usize >= out.len() {
        out.resize(mesh as usize + 1, vec![]);
    }
    out[mesh as usize].push(i);
}
