//! Turns perfectly good 2D letters into beveled 3D geometry, plus a dinosaur.
use bytemuck::{Pod, Zeroable};
use glam::{vec2, vec3, Vec2, Vec3};
use lyon_tessellation as lt;
use std::borrow::Cow;
use std::collections::HashMap;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub nrm: [f32; 3],
}

#[derive(Clone, Copy, Default)]
pub struct Mesh {
    pub first: u32,
    pub count: u32,
}

/// Mesh ids that always exist.
pub const CUBE: u32 = 0;
pub const METEOR: u32 = 1;
pub const REX: u32 = 2;
pub const COOKIE: u32 = 3;
pub const CHIPS: u32 = 4;

pub struct Library {
    fonts: Vec<Cow<'static, [u8]>>,
    by_char: HashMap<(char, bool), Option<u32>>,
    /// The legendary reward. Falls back to the normal font where it is not installed.
    comic_font: Option<Cow<'static, [u8]>>,
    pub comic: bool,
    pub meshes: Vec<Mesh>,
    pub verts: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// Cell width as a fraction of cell height (cell height is 1 world unit).
    pub cell_w: f32,
    scale_ref: f32,
    mid: f32,
}

const HALF_DEPTH: f32 = 0.11;
const BEVEL: f32 = 0.017;

// Actual size.
const REX_ART: [&str; 17] = [
    "........#######.",
    ".......##.######",
    ".......#########",
    ".......#########",
    ".......#####....",
    ".......########.",
    "#.....#####.....",
    "#....######.....",
    "##..#########...",
    "###########.#...",
    "##########......",
    ".#########......",
    "..#######.......",
    "...###.##.......",
    "...##...#.......",
    "...#....#.......",
    "...##...##......",
];

/// Fonts to fall back on where Windows' own are missing. Linux distros all keep theirs somewhere else.
#[cfg(any(not(windows), test))]
const MONO: &[u8] = include_bytes!("../assets/fonts/DejaVuSansMono-Bold.ttf");
/// Google's Noto Emoji at its boldest, without hints. Mostly for the poop.
#[cfg(any(not(windows), test))]
const EMOJI: &[u8] = include_bytes!("../assets/fonts/NotoEmoji-Bold.ttf");
#[cfg(not(windows))]
const COMIC: &[u8] = include_bytes!("../assets/fonts/ComicNeue-Bold.ttf");

impl Library {
    pub fn new(font: Option<&str>) -> Result<Self, String> {
        let win = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        let mut names: Vec<String> = font.map(|f| f.to_string()).into_iter().collect();
        for f in ["consolab.ttf", "consola.ttf", "lucon.ttf", "seguisym.ttf", "seguiemj.ttf"] {
            names.push(format!("{win}\\Fonts\\{f}"));
        }
        let found = names.iter().filter_map(|n| std::fs::read(n).ok()).map(Cow::Owned);
        #[cfg(not(windows))]
        let found = found.chain([MONO, EMOJI].map(Cow::Borrowed));
        let fonts: Vec<Cow<[u8]>> = found
            .filter(|d| ttf_parser::Face::parse(d, 0).is_ok())
            .collect();
        let first = fonts.first().ok_or("no usable font found; pass --font path.ttf")?;
        let face = ttf_parser::Face::parse(first, 0).unwrap();
        let line = (face.ascender() as f32 - face.descender() as f32) * 1.02;
        let adv = face
            .glyph_index('M')
            .and_then(|g| face.glyph_hor_advance(g))
            .unwrap_or(face.units_per_em() / 2) as f32;
        let comic_font = ["comicbd.ttf", "comic.ttf"].iter().find_map(|f| std::fs::read(format!("{win}\\Fonts\\{f}")).ok()).map(Cow::Owned);
        #[cfg(not(windows))]
        let comic_font = comic_font.or_else(|| Some(Cow::Borrowed(COMIC)));
        let mut lib = Library {
            cell_w: adv / line,
            scale_ref: face.units_per_em() as f32 / line,
            mid: (face.ascender() as f32 + face.descender() as f32) / 2.0 / line,
            fonts,
            by_char: HashMap::new(),
            comic_font,
            comic: false,
            meshes: vec![],
            verts: vec![],
            indices: vec![],
        };
        lib.cube();
        lib.meteor();
        lib.rex();
        lib.cookie();
        for c in ' '..='~' {
            lib.glyph(c);
        }
        Ok(lib)
    }

    fn finish(&mut self, first: usize) -> u32 {
        self.meshes.push(Mesh { first: first as u32, count: (self.indices.len() - first) as u32 });
        self.meshes.len() as u32 - 1
    }

    fn quad(&mut self, p: [Vec3; 4], n: [Vec3; 4]) {
        let b = self.verts.len() as u32;
        for i in 0..4 {
            self.verts.push(Vertex { pos: p[i].into(), nrm: n[i].into() });
        }
        self.indices.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }

    fn boxy(&mut self, c: Vec3, h: Vec3, skip: [bool; 4]) {
        let faces = [
            (Vec3::X, Vec3::Y, Vec3::Z, skip[0]),
            (-Vec3::X, Vec3::Z, Vec3::Y, skip[1]),
            (Vec3::Y, Vec3::Z, Vec3::X, skip[2]),
            (-Vec3::Y, Vec3::X, Vec3::Z, skip[3]),
            (Vec3::Z, Vec3::X, Vec3::Y, false),
            (-Vec3::Z, Vec3::Y, Vec3::X, false),
        ];
        for (n, u, v, s) in faces {
            if !s {
                self.quad([c + (n - u - v) * h, c + (n + u - v) * h, c + (n + u + v) * h, c + (n - u + v) * h], [n; 4]);
            }
        }
    }

    fn cube(&mut self) {
        let f = self.indices.len();
        self.boxy(Vec3::ZERO, Vec3::splat(0.5), [false; 4]);
        self.finish(f);
    }

    fn rex(&mut self) {
        let f = self.indices.len();
        let px = 1.0 / REX_ART.len() as f32;
        let at = |x: i32, y: i32| {
            y >= 0 && x >= 0 && REX_ART.get(y as usize).and_then(|r| r.as_bytes().get(x as usize)) == Some(&b'#')
        };
        for y in 0..REX_ART.len() as i32 {
            for x in 0..16 {
                if at(x, y) {
                    // Chunky torso, slim tail.
                    let depth = if x < 4 && y < 13 { 1.2 } else if y > 12 { 2.4 } else { 2.0 };
                    let c = vec3((x as f32 - 7.5) * px, 0.5 - (y as f32 + 0.5) * px, 0.0);
                    // Only skip faces against equal-depth neighbours in the same row.
                    self.boxy(c, vec3(0.5, 0.5, depth) * px * 0.97, [false; 4]);
                }
            }
        }
        self.finish(f);
    }

    /// Unit radius, facing +Z. Dough and chips are separate meshes so they can be coloured apart.
    fn cookie(&mut self) {
        let f = self.indices.len();
        let n = 36;
        let edge = |i: i32, r: f32, z: f32| {
            let a = (i % n) as f32 / n as f32 * std::f32::consts::TAU;
            let wob = 1.0 + 0.035 * (a * 5.0).sin() + 0.025 * (a * 11.0 + 1.0).cos();
            vec3(a.cos() * r * wob, a.sin() * r * wob, z)
        };
        let rings = [(1.0, 0.0), (0.93, 0.16), (0.70, 0.25), (0.35, 0.29), (0.0, 0.27)];
        for w in rings.windows(2) {
            for i in 0..n {
                for s in [1.0f32, -1.0] {
                    let q = [edge(i, w[0].0, w[0].1 * s), edge(i + 1, w[0].0, w[0].1 * s), edge(i + 1, w[1].0, w[1].1 * s), edge(i, w[1].0, w[1].1 * s)];
                    let mut nn = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or_zero();
                    if nn.z * s < 0.0 {
                        nn = -nn;
                    }
                    self.quad(q, [nn; 4]);
                }
            }
        }
        self.finish(f);
        let f = self.indices.len();
        for (x, y, s) in [(0.1, 0.05, 0.13), (-0.42, 0.3, 0.12), (0.45, 0.42, 0.11), (0.5, -0.25, 0.14), (-0.2, -0.48, 0.13), (-0.6, -0.18, 0.1), (0.05, 0.62, 0.1), (0.2, -0.72, 0.09)] {
            for side in [1.0f32, -1.0] {
                self.boxy(vec3(x, y, 0.24 * side), vec3(s, s * 0.85, 0.11), [false; 4]);
            }
        }
        self.finish(f);
    }

    fn meteor(&mut self) {
        let f = self.indices.len();
        let (nu, nv) = (22, 14);
        let p = |u: i32, v: i32| {
            let a = (u % nu) as f32 / nu as f32 * std::f32::consts::TAU;
            let b = v as f32 / nv as f32 * std::f32::consts::PI;
            let d = vec3(b.sin() * a.cos(), b.cos(), b.sin() * a.sin());
            let lump = (d.x * 5.0 + 1.0).sin() * (d.y * 6.0).cos() * (d.z * 4.0 + 2.0).sin();
            let pit = (d.x * 13.0).sin() * (d.y * 11.0 + 2.0).sin() * (d.z * 12.0).cos();
            d * (1.0 + 0.22 * lump + 0.08 * pit)
        };
        for v in 0..nv {
            for u in 0..nu {
                let q = [p(u, v), p(u + 1, v), p(u + 1, v + 1), p(u, v + 1)];
                let mut n = (q[2] - q[0]).cross(q[3] - q[1]).normalize_or_zero();
                if n.dot(q[0] + q[2]) < 0.0 {
                    n = -n;
                }
                self.quad(q, [n; 4]);
            }
        }
        self.finish(f);
    }

    /// Mesh for a character, or None when there is nothing to draw.
    pub fn glyph(&mut self, ch: char) -> Option<u32> {
        if let Some(m) = self.by_char.get(&(ch, self.comic)) {
            return *m;
        }
        let id = self.build(ch);
        self.by_char.insert((ch, self.comic), id);
        id
    }

    fn build(&mut self, ch: char) -> Option<u32> {
        if ch.is_whitespace() || ch.is_control() {
            return None;
        }
        let fonts = std::mem::take(&mut self.fonts);
        let mut contours = None;
        let comic = self.comic_font.as_ref().filter(|_| self.comic);
        for (i, data) in comic.into_iter().map(|f| (usize::MAX, f)).chain(fonts.iter().enumerate()) {
            let face = ttf_parser::Face::parse(data, 0).ok()?;
            let Some(g) = face.glyph_index(ch) else { continue };
            let s = self.scale_ref / face.units_per_em() as f32;
            let adv = face.glyph_hor_advance(g).unwrap_or(0) as f32 * s;
            // Fallback fonts are proportional: squeeze anything too wide for its cell.
            let room = self.cell_w * if i == usize::MAX { 1.05 } else { 1.9 };
            let squeeze = if i > 0 && adv > room { room / adv } else { 1.0 };
            let mut o = Outline { cs: vec![], s: s * squeeze, off: vec2(-adv * squeeze / 2.0, -self.mid * squeeze) };
            face.outline_glyph(g, &mut o);
            contours = Some(o.cs);
            break;
        }
        self.fonts = fonts;
        let mut cs = contours.unwrap_or_else(|| {
            // Tofu, but 3D.
            let (w, h) = (self.cell_w * 0.4, 0.35);
            let r = |w: f32, h: f32| vec![vec2(-w, -h), vec2(w, -h), vec2(w, h), vec2(-w, h)];
            let mut hole = r(w - 0.06, h - 0.06);
            hole.reverse();
            vec![r(w, h), hole]
        });
        for c in cs.iter_mut() {
            c.dedup_by(|a, b| a.distance_squared(*b) < 1e-7);
            while c.len() > 1 && c[0].distance_squared(*c.last().unwrap()) < 1e-7 {
                c.pop();
            }
        }
        cs.retain(|c| c.len() >= 3);
        if cs.is_empty() {
            return None;
        }
        let area: f32 = cs.iter().map(|c| (0..c.len()).map(|i| c[i].perp_dot(c[(i + 1) % c.len()])).sum::<f32>()).sum();
        if area < 0.0 {
            cs.iter_mut().for_each(|c| c.reverse());
        }

        let first = self.indices.len();
        let mut path = lt::path::Path::builder();
        for c in &cs {
            let n = c.len();
            // Outward edge normals. Outer contours are CCW, holes CW, so right-hand side is always outside.
            let en: Vec<Vec2> = (0..n)
                .map(|i| {
                    let d = (c[(i + 1) % n] - c[i]).normalize_or_zero();
                    vec2(d.y, -d.x)
                })
                .collect();
            let inset: Vec<Vec2> = (0..n)
                .map(|i| {
                    let (a, b) = (en[(i + n - 1) % n], en[i]);
                    let m = (a + b) / (1.0 + a.dot(b)).max(0.35);
                    c[i] - m * BEVEL
                })
                .collect();
            for (i, p) in inset.iter().enumerate() {
                let p = lt::math::point(p.x, p.y);
                if i == 0 {
                    path.begin(p);
                } else {
                    path.line_to(p);
                }
            }
            path.end(true);
            for i in 0..n {
                let j = (i + 1) % n;
                let smooth = |k: usize| {
                    let (a, b) = (en[(k + n - 1) % n], en[k]);
                    if a.dot(b) > 0.75 { (a + b).normalize() } else { en[i] }
                };
                let (ni, nj) = (smooth(i).extend(0.0), smooth(j).extend(0.0));
                let (zo, zi) = (HALF_DEPTH - BEVEL, HALF_DEPTH);
                let (oi, oj, ii, ij) = (c[i], c[j], inset[i], inset[j]);
                self.quad([oi.extend(-zo), oj.extend(-zo), oj.extend(zo), oi.extend(zo)], [ni, nj, nj, ni]);
                for s in [1.0f32, -1.0] {
                    let (a, b) = ((ni + Vec3::Z * s).normalize(), (nj + Vec3::Z * s).normalize());
                    self.quad([oi.extend(zo * s), oj.extend(zo * s), ij.extend(zi * s), ii.extend(zi * s)], [a, b, b, a]);
                }
            }
        }
        let mut geo: lt::VertexBuffers<Vec2, u32> = lt::VertexBuffers::new();
        let opts = lt::FillOptions::default().with_fill_rule(lt::FillRule::NonZero).with_tolerance(0.002);
        let _ = lt::FillTessellator::new().tessellate_path(
            &path.build(),
            &opts,
            &mut lt::BuffersBuilder::new(&mut geo, |v: lt::FillVertex| vec2(v.position().x, v.position().y)),
        );
        for s in [1.0f32, -1.0] {
            let b = self.verts.len() as u32;
            self.verts.extend(geo.vertices.iter().map(|p| Vertex {
                pos: p.extend(HALF_DEPTH * s).into(),
                nrm: [0.0, 0.0, s],
            }));
            self.indices.extend(geo.indices.iter().map(|i| i + b));
        }
        Some(self.finish(first))
    }
}

struct Outline {
    cs: Vec<Vec<Vec2>>,
    s: f32,
    off: Vec2,
}
impl Outline {
    fn p(&self, x: f32, y: f32) -> Vec2 {
        vec2(x, y) * self.s + self.off
    }
    fn last(&self) -> Vec2 {
        self.cs.last().and_then(|c| c.last()).copied().unwrap_or_default()
    }
    fn add(&mut self, p: Vec2) {
        if let Some(c) = self.cs.last_mut() {
            c.push(p)
        }
    }
}
impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.p(x, y);
        self.cs.push(vec![p]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.p(x, y);
        self.add(p);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (self.last(), self.p(x1, y1), self.p(x, y));
        for i in 1..=4 {
            let t = i as f32 / 4.0;
            self.add(a.lerp(b, t).lerp(b.lerp(c, t), t));
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c, d) = (self.last(), self.p(x1, y1), self.p(x2, y2), self.p(x, y));
        for i in 1..=6 {
            let t = i as f32 / 6.0;
            let (ab, bc, cd) = (a.lerp(b, t), b.lerp(c, t), c.lerp(d, t));
            self.add(ab.lerp(bc, t).lerp(bc.lerp(cd, t), t));
        }
    }
    fn close(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On Windows its own fonts have these, so a hole would only show elsewhere.
    #[test]
    fn bundled_fonts_have_every_symbol_in_the_game() {
        let faces = [MONO, EMOJI].map(|f| ttf_parser::Face::parse(f, 0).unwrap());
        let (mut dirs, mut code) = (vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")], vec![]);
        while let Some(d) = dirs.pop() {
            for f in std::fs::read_dir(d).unwrap().map(|f| f.unwrap().path()) {
                match f.extension() {
                    None => dirs.push(f),
                    Some(x) if x == "rs" => code.push(std::fs::read_to_string(f).unwrap()),
                    _ => {}
                }
            }
        }
        let mut seen = vec![];
        for src in &code {
            let src = src.split("mod tests").next().unwrap();
            for line in src.lines().filter(|l| !l.trim_start().starts_with("//")) {
                let escaped = line.split("\\u{").skip(1).filter_map(|x| char::from_u32(u32::from_str_radix(x.split_once('}')?.0, 16).ok()?));
                for c in line.chars().filter(|c| !c.is_ascii()).chain(escaped) {
                    assert!(faces.iter().any(|f| f.glyph_index(c).is_some()), "no {c:?} in the bundled fonts, for: {line}");
                    seen.push(c);
                }
            }
        }
        // The poop meteor and the leaderboard button.
        assert!(['\u{1F4A9}', '\u{1F3C6}'].iter().all(|c| seen.contains(c)), "looked in the wrong place");
    }
}
