//! Store page art, posed with the game's own letters, dinosaur and sky.
use super::guide::tile;
use super::*;

const CHROME: f32 = 0.0;
const ICE: [f32; 3] = [0.85, 0.95, 1.0];
const HOT: [f32; 3] = [1.0, 0.42, 0.06];
const GREEN: [f32; 3] = [0.02, 0.62, 0.09];

impl Sim {
    /// Strike a pose: "cover", "banner" or "background". None if it is none of those.
    pub fn poster(&mut self, what: &str, lib: &mut Library) -> Option<Vec<Vec<Instance>>> {
        // Hold the camera still, at a moment when the sun looks its best.
        self.calm = true;
        self.time = 21.0;
        self.rng = Rng(0xD1_4054);
        let mut out: Vec<Vec<Instance>> = vec![vec![]; lib.meshes.len()];
        // Half the visible width and height at z = 0.
        let (w, h) = (self.cols as f32 * self.cw / 2.0, self.rows as f32 / 2.0 + 0.75);
        let lean = Quat::from_euler(EulerRot::XYZ, -0.10, 0.0, 0.0);
        match what {
            "cover" => {
                let title = 1.86 * w / (14.0 * self.cw);
                self.text(&mut out, lib, "TTYRANNOSAURUS", vec3(0.0, h * 0.76, 1.0), title, lean, ICE, 0.45, CHROME);
                self.text(&mut out, lib, "RTX", vec3(-w * 0.46, h * 0.25, 1.0), title * 2.2, lean, HOT, 0.45, CHROME);
                self.shooting_meteor(&mut out, lib, vec3(w * 0.34, h * 0.26, -1.0), w * 0.12, vec3(0.93, 0.36, -0.1));
                self.text(&mut out, lib, "C:\\>", vec3(-w * 0.47, -h * 0.50, 1.0), h * 0.50, Quat::IDENTITY, ICE, 0.2, CHROME);
                self.star(&mut out, vec3(w * 0.46, -h * 0.47, 1.5), h * 0.86);
            }
            "banner" => {
                let title = 1.25 * w / (18.0 * self.cw);
                self.text(&mut out, lib, "TTYRANNOSAURUS", vec3(-2.0 * self.cw * title, h * 0.42, 1.0), title, lean, ICE, 0.45, CHROME);
                self.text(&mut out, lib, "RTX", vec3(7.5 * self.cw * title, h * 0.42, 1.0), title, lean, HOT, 0.45, CHROME);
                self.text(&mut out, lib, "C:\\>", vec3(-w * 0.15, -h * 0.40, 1.0), h * 0.48, Quat::IDENTITY, ICE, 0.2, CHROME);
                self.star(&mut out, vec3(w * 0.13, -h * 0.36, 1.5), h * 0.92);
                self.shooting_meteor(&mut out, lib, vec3(w * 0.79, -h * 0.14, -1.0), h * 0.24, vec3(0.62, 0.78, -0.1));
            }
            "background" => {}
            _ => return None,
        }
        out.resize(lib.meshes.len(), vec![]);
        Some(out)
    }

    /// The dinosaur, on his cursor.
    fn star(&self, out: &mut [Vec<Instance>], at: Vec3, size: f32) {
        let rot = Quat::from_rotation_y(-0.35).into();
        out[REX as usize].push(Instance { rot, ..tile(at, [size; 3], GREEN, 0.10) });
        out[CUBE as usize].push(tile(at - Vec3::Y * size * 0.55, [size * 0.8, size * 0.06, size * 0.3], [0.03, 0.85, 0.16], 0.7));
    }

    /// Falling from `away`, shedding fire and other people's text.
    fn shooting_meteor(&mut self, out: &mut Vec<Vec<Instance>>, lib: &mut Library, at: Vec3, r: f32, away: Vec3) {
        let rot = Quat::from_euler(EulerRot::XYZ, 0.6, 0.9, 0.0).into();
        out[METEOR as usize].push(Instance { rot, ..tile(at, [r; 3], [0.50, 0.10, 0.025], 0.35) });
        let up = away.normalize();
        for i in 0..260 {
            let f = (i as f32 / 260.0).sqrt();
            let p = at + up * r * (0.5 + 4.2 * f) + self.rng.v() * r * 0.75 * (1.0 - 0.65 * f);
            let s = r * 0.17 * (1.15 - f) * (0.5 + self.rng.f());
            let col = [1.0, 0.42 - 0.34 * f, 0.03];
            out[CUBE as usize].push(Instance { rot: self.tumble(), ..tile(p, [s; 3], col, 1.6 - f) });
        }
        for (i, c) in "rm-rf{}sudo;&&|git$?!".chars().enumerate() {
            let Some(m) = lib.glyph(c) else { continue };
            let a = i as f32 * 2.4;
            let d = r * (1.45 + 0.9 * self.rng.f());
            let p = at + vec3(a.cos() * d, a.sin() * d, self.rng.f() * 2.0);
            let s = r * (0.45 + 0.35 * self.rng.f());
            put(out, m, Instance { mat: CHROME, rot: self.tumble(), ..tile(p, [s; 3], ICE, 0.2) });
        }
    }

    fn tumble(&mut self) -> [f32; 4] {
        let v = self.rng.v() * 2.0;
        Quat::from_euler(EulerRot::XYZ, v.x, v.y, v.z).into()
    }
}
