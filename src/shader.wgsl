struct G {
  vp: mat4x4f,
  inv: mat4x4f,
  cam: vec4f,          // xyz, time
  res: vec4f,          // w, h, samples per pass (0 = no path tracing), 1/passes
  q: vec4f,            // march steps, bounces, nebula octaves, seed
  hole: vec4f,         // uv.xy, strength, aspect
  shocks: array<vec4f, 4>, // uv.xy, age, strength
  misc: vec4f,         // disco, chroma, near, far
  extra: vec4f,        // background id
};
@group(0) @binding(0) var<uniform> g: G;

// ---------------------------------------------------------------- geometry

struct VOut {
  @builtin(position) pos: vec4f,
  @location(0) nrm: vec3f,
  @location(1) col: vec4f,
  @location(2) @interpolate(flat) mat_seed: vec2f,
  @location(3) local: vec3f,
};

fn qrot(q: vec4f, v: vec3f) -> vec3f {
  let t = 2.0 * cross(q.xyz, v);
  return v + q.w * t + cross(q.xyz, t);
}

@vertex fn vs_mesh(
  @location(0) p: vec3f, @location(1) n: vec3f,
  @location(2) ipos: vec4f, @location(3) irot: vec4f,
  @location(4) iscl: vec4f, @location(5) icol: vec4f,
) -> VOut {
  var o: VOut;
  let w = qrot(irot, p * iscl.xyz) + ipos.xyz;
  o.pos = g.vp * vec4f(w, 1.0);
  o.nrm = qrot(irot, n / max(iscl.xyz, vec3f(1e-4)));
  o.col = icol;
  o.mat_seed = vec2f(ipos.w, iscl.w);
  o.local = p;
  return o;
}

struct GBuf { @location(0) col: vec4f, @location(1) nrm: vec4f };

@fragment fn fs_mesh(i: VOut) -> GBuf {
  var o: GBuf;
  var c = i.col.rgb;
  var n = normalize(i.nrm);
  let m = i.mat_seed.x;
  let s = i.mat_seed.y;
  let t = g.cam.w;
  if (m < 0.5) { // CHROME, as airbrushed on a van in 1986
    let y = i.local.y;
    let sky = mix(vec3f(1.15), vec3f(0.35, 0.55, 1.0), smoothstep(0.0, 0.34, y));
    let ground = mix(vec3f(0.30, 0.22, 0.42), vec3f(1.1, 0.9, 1.0), smoothstep(-0.02, -0.3, y));
    c *= mix(ground, sky, smoothstep(-0.02, 0.02, y)) * 0.75 + 0.25;
  } else if (m < 1.5) { // GOLD
    c = mix(c, vec3f(1.0, 0.55, 0.10) * (0.35 + 0.65 * max(c.r, max(c.g, c.b))), 0.72);
  } else if (m < 2.5) { // GLASS
    c = c * vec3f(0.45, 0.85, 1.0);
  }
  if (m > 4.5 && m < 5.5) { // CHEESE
    let q = i.local.xy * 11.0 + s * 30.0;
    let hole = length(fract(q) - 0.5 + 0.25 * (vec2f(hash2(floor(q)), hash2(floor(q) + 7.0)) - 0.5));
    c = mix(vec3f(0.75, 0.32, 0.02), vec3f(1.0, 0.66, 0.10), smoothstep(0.20, 0.27, hole)) * (0.6 + 0.4 * max(c.r, max(c.g, c.b)));
  } else if (m > 5.5 && m < 6.5) { // LAVA
    let q = i.local.xy * 7.0 + vec2f(s * 40.0, -t * 0.5);
    let crack = smoothstep(0.16, 0.0, abs(vnoise(q) + 0.5 * vnoise(q * 2.3) - 0.72));
    c = mix(c * 0.45, vec3f(1.6, 0.42, 0.04), crack);
  } else if (m > 6.5 && m < 7.5) { // HOLOGRAM
    let bar = 0.55 + 0.45 * step(0.35, fract(i.local.y * 9.0 - t * 1.5));
    c = mix(c, 0.55 + 0.45 * cos(i.local.y * 6.0 + i.local.x * 4.0 + t * 2.0 + vec3f(0.0, 2.1, 4.2)), 0.55) * bar * 1.3;
  }
  if (m > 2.5 && m < 3.5) { // MEAT
    let marb = sin(i.local.x * 31.0 + s * 40.0 + 3.0 * sin(i.local.y * 17.0 + s * 9.0));
    let throb = 0.5 + 0.5 * sin(t * 5.0 + s * 6.28);
    c = mix(vec3f(0.55, 0.05, 0.06), vec3f(0.95, 0.62, 0.55), smoothstep(0.55, 0.95, marb));
    c = mix(c, i.col.rgb, 0.18) * (0.85 + 0.35 * throb);
  }
  if (g.misc.x > 0.0) {
    let h = t * 6.0 + s * 6.28;
    c = mix(c, 0.5 + 0.5 * cos(h + vec3f(0.0, 2.1, 4.2)), g.misc.x);
  }
  o.col = vec4f(c, i.col.a);
  o.nrm = vec4f(n, m);
  return o;
}

// ---------------------------------------------------------------- pictures

struct PicOut { @builtin(position) pos: vec4f, @location(0) uv: vec2f };

@vertex fn vs_picture(
  @builtin(vertex_index) i: u32,
  @location(0) at: vec4f, @location(1) part: vec4f, @location(2) z: f32,
) -> PicOut {
  var o: PicOut;
  // Two triangles: 0 1 2, 2 1 3.
  let k = select(i, 6u - i, i > 2u);
  let c = vec2f(f32(k & 1u), f32(k >> 1u));
  o.pos = g.vp * vec4f(mix(at.xy, at.zw, c), z, 1.0);
  o.uv = mix(part.xy, part.zw, c);
  return o;
}

@fragment fn fs_picture(i: PicOut) -> GBuf {
  let c = textureSample(t_a, smp, i.uv);
  if (c.a < 0.5) { discard; }
  // Undo the film look that fs_post will add. A little short of white, or it would glow.
  let x = pow(c.rgb, vec3f(2.2)) * 0.8;
  let p = 0.03 - 0.59 * x;
  let q = 2.51 - 2.43 * x;
  var o: GBuf;
  o.col = vec4f((sqrt(p * p + 0.56 * x * q) - p) / (2.0 * q), 0.0);
  o.nrm = vec4f(0.0, 0.0, 1.0, 8.0);
  return o;
}

// ---------------------------------------------------------------- fullscreen helpers

struct FOut { @builtin(position) pos: vec4f, @location(0) uv: vec2f };
@vertex fn vs_full(@builtin(vertex_index) i: u32) -> FOut {
  var o: FOut;
  let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  o.pos = vec4f(p * 2.0 - 1.0, 0.0, 1.0);
  o.uv = vec2f(p.x, 1.0 - p.y);
  return o;
}

fn hash2(p: vec2f) -> f32 {
  var q = fract(p * vec2f(123.34, 456.21));
  q += dot(q, q + 45.32);
  return fract(q.x * q.y);
}
fn vnoise(p: vec2f) -> f32 {
  let i = floor(p); let f = fract(p);
  let u = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash2(i), hash2(i + vec2f(1.0, 0.0)), u.x),
             mix(hash2(i + vec2f(0.0, 1.0)), hash2(i + vec2f(1.0, 1.0)), u.x), u.y);
}
fn fbm(p0: vec2f, oct: i32) -> f32 {
  var p = p0; var a = 0.5; var r = 0.0;
  for (var i = 0; i < oct; i++) { r += a * vnoise(p); p = p * 2.03 + 17.1; a *= 0.5; }
  return r;
}

var<private> rng: u32;
fn rand() -> f32 {
  rng = rng * 747796405u + 2891336453u;
  let w = ((rng >> ((rng >> 28u) + 4u)) ^ rng) * 277803737u;
  return f32((w >> 22u) ^ w) / 4294967296.0;
}

// ---------------------------------------------------------------- the Synthwave Cretaceous

// ---- shop backgrounds: az/el are screen-ish coordinates, roughly +-0.55 by +-0.31

fn stars(p: vec2f, t: f32) -> f32 {
  let sp = p * 90.0;
  let h = hash2(floor(sp));
  return step(0.988, h) * smoothstep(0.4, 0.05, length(fract(sp) - 0.5)) * (0.6 + 0.4 * sin(t * 3.0 + h * 90.0));
}

fn sky_hill(p: vec2f, t: f32, oct: i32) -> vec3f {
  let hill = -0.10 + 0.07 * sin(p.x * 3.1 + 0.6) + 0.02 * sin(p.x * 9.0);
  if (p.y < hill) {
    let lit = 0.55 + 0.45 * smoothstep(0.35, 0.0, hill - p.y);
    return vec3f(0.12, 0.42, 0.04) * lit * (0.8 + 0.4 * vnoise(p * vec2f(60.0, 160.0)));
  }
  let cl = smoothstep(0.42, 0.75, fbm(p * vec2f(3.0, 6.5) + vec2f(t * 0.03, 0.0), oct));
  return mix(mix(vec3f(0.30, 0.55, 1.0), vec3f(0.05, 0.20, 0.85), smoothstep(-0.1, 0.35, p.y)), vec3f(1.1), cl);
}

fn sky_sea(p: vec2f, t: f32) -> vec3f {
  let depth = smoothstep(-0.35, 0.35, p.y);
  var c = mix(vec3f(0.0, 0.015, 0.05), vec3f(0.0, 0.32, 0.50), depth);
  let ray = vnoise(vec2f((p.x + p.y * 0.35) * 9.0 + t * 0.2, t * 0.25)) * vnoise(vec2f((p.x + p.y * 0.3) * 23.0 - t * 0.3, 3.0));
  c += vec3f(0.10, 0.75, 0.80) * ray * depth * depth * 1.6;
  for (var k = 0; k < 3; k++) { // bubbles
    let s = 9.0 + f32(k) * 6.0;
    let q = vec2f(p.x * s + 0.4 * sin(t + p.y * 8.0), p.y * s - t * (0.6 + 0.3 * f32(k)));
    let h = hash2(floor(q) + f32(k) * 17.0);
    let d = length(fract(q) - 0.5);
    let r = 0.10 + 0.22 * fract(h * 7.0);
    c += step(0.86, h) * smoothstep(0.05, 0.0, abs(d - r)) * vec3f(0.35, 0.8, 0.9);
  }
  return c;
}

fn sky_racks(p: vec2f, t: f32) -> vec3f {
  // A corridor: project onto the nearer of walls and floor.
  let wall = 0.32 / max(abs(p.x), 0.001);
  let flr = 0.24 / max(abs(p.y), 0.001);
  let z = min(wall, flr);
  let fog = exp(-z * 0.16);
  if (flr < wall) {
    let tile = step(0.04, fract(p.x * z * 3.0)) * step(0.04, fract(z * 1.5 + t * 0.25));
    return vec3f(0.05, 0.06, 0.08) * (0.5 + 0.5 * tile) * fog;
  }
  let u = vec2f((z + t * 0.17) * 4.0, p.y * z * 26.0);
  let id = floor(u);
  let f = fract(u) - 0.5;
  let led = floor(fract(u.x) * 8.0);
  let h = hash2(id + led * 3.7);
  let on = step(0.45, fract(h * 13.0 + floor(t * (1.0 + 6.0 * h)) * 0.37));
  let dot_ = smoothstep(0.45, 0.2, length(vec2f(fract(u.x * 8.0) - 0.5, f.y * 1.4)));
  let col = select(select(vec3f(0.05, 1.0, 0.25), vec3f(0.1, 0.4, 1.0), h > 0.55), vec3f(1.0, 0.12, 0.05), h > 0.93);
  let frame = step(0.46, abs(f.y)) + step(0.47, abs(fract(u.x * 0.25) - 0.5));
  return (vec3f(0.02, 0.025, 0.035) + 0.05 * frame + col * dot_ * on * step(0.4, h) * 2.2) * fog;
}

fn sky_asteroid(p: vec2f, t: f32, oct: i32) -> vec3f {
  var c = vec3f(0.01, 0.008, 0.02) + stars(p, t);
  let o = p - vec2f(0.12 + 0.01 * sin(t * 0.3), 0.08);
  let r = length(o);
  let ang = atan2(o.y, o.x);
  // It is always getting closer. It never arrives. It is a deadline.
  let size = 0.23 + 0.015 * sin(t * 0.2) + 0.022 * vnoise(vec2f(ang * 2.5 + 9.0, 4.0));
  let trail = max(dot(normalize(o + 1e-4), normalize(vec2f(0.8, 0.6))), 0.0);
  let fire = fbm(vec2f(ang * 5.0, r * 9.0 - t * 1.6), min(oct, 5));
  c += vec3f(1.6, 0.42, 0.06) * exp(-max(r - size, 0.0) * mix(26.0, 4.5, trail * trail)) * (0.35 + 1.1 * fire);
  if (r < size) {
    let n = vec3f(o / size, sqrt(max(1.0 - r * r / (size * size), 0.0)));
    let rock = fbm(n.xy * 5.0 / (0.6 + n.z) + 3.0, min(oct, 6));
    let crack = smoothstep(0.05, 0.0, abs(rock - 0.47));
    c = vec3f(0.30, 0.22, 0.18) * (0.25 + 1.2 * rock) * (0.25 + max(dot(n, normalize(vec3f(-0.6, -0.5, 0.5))), 0.0));
    c += crack * vec3f(1.8, 0.5, 0.06) + pow(1.0 - n.z, 3.0) * vec3f(1.6, 0.5, 0.1);
  }
  return c;
}

fn sky_sun(p: vec2f, t: f32, oct: i32) -> vec3f {
  let o = min(oct, 6);
  let w = vec2f(fbm(p * 4.0 + t * 0.08, o), fbm(p * 4.0 - t * 0.07 + 5.0, o));
  let f = fbm(p * 7.0 + w * 3.5, o);
  return mix(vec3f(0.9, 0.10, 0.0), vec3f(4.5, 2.4, 0.5), smoothstep(0.25, 0.7, f)) * 0.5;
}

fn env(rd: vec3f, oct: i32) -> vec3f {
  let t = g.cam.w;
  let bg = i32(g.extra.x);
  if (bg > 0) {
    let p = rd.xy / max(abs(rd.z), 0.05);
    if (bg == 1) { return vec3f(0.002, 0.002, 0.006) + 0.5 * stars(p, t); }
    if (bg == 2) { return sky_hill(p, t, oct); }
    if (bg == 3) { return sky_sea(p, t); }
    if (bg == 4) { return sky_racks(p, t); }
    if (bg == 5) { return sky_asteroid(p, t, oct); }
    return sky_sun(p, t, oct);
  }
  let az = rd.x / max(abs(rd.z), 0.05);
  let el = rd.y / max(abs(rd.z), 0.05);
  let hz = -0.16; // horizon
  let y = el - hz;
  if (y < 0.0) {
    // neon floor
    let d = 0.35 / max(-y, 0.004);
    let gp = vec2f(az * d * 3.0, d * 3.0 + t * 0.8);
    let w = 0.03 + 0.012 * d;
    let l = max(smoothstep(w, 0.0, abs(fract(gp.x) - 0.5)), smoothstep(w, 0.0, abs(fract(gp.y) - 0.5)));
    let fade = exp(-d * 0.10);
    return vec3f(0.015, 0.004, 0.03) + l * fade * vec3f(0.75, 0.06, 0.85);
  }
  var c = mix(vec3f(0.42, 0.05, 0.28), vec3f(0.02, 0.012, 0.07), smoothstep(0.0, 0.42, y));
  // nebula
  let n = fbm(vec2f(az, el) * 3.2 + vec2f(t * 0.02, 0.0), oct);
  c += pow(n, 3.0) * vec3f(0.25, 0.10, 0.75) * smoothstep(0.05, 0.5, y);
  // stars
  let sp = vec2f(az, el) * 90.0;
  let sh = hash2(floor(sp));
  let tw = 0.6 + 0.4 * sin(t * 3.0 + sh * 90.0);
  c += step(0.988, sh) * smoothstep(0.4, 0.05, length(fract(sp) - 0.5)) * tw;
  // sun, sliced as is tradition
  let sd = length(vec2f(az, el - 0.03));
  let slice = step(0.22, fract((el + t * 0.01) * 26.0)) + step(0.08, el);
  let disc = smoothstep(0.2, 0.195, sd) * clamp(slice, 0.0, 1.0);
  c = mix(c, mix(vec3f(1.0, 0.12, 0.38), vec3f(1.0, 0.72, 0.18), clamp(el * 3.0 + 0.4, 0.0, 1.0)), disc);
  c += vec3f(0.5, 0.08, 0.25) * exp(-sd * 4.0) * 0.6;
  // volcanoes, for the dinosaur
  for (var k = 0; k < 2; k++) {
    let vx = select(0.62, -0.55, k == 0);
    let hgt = select(0.21, 0.30, k == 0);
    let dx = abs(az - vx);
    let prof = hgt - max(dx - 0.035, 0.0) * 0.95 + 0.012 * sin(az * 70.0);
    if (y < prof) {
      let lava = smoothstep(0.022, 0.0, abs(az - vx + 0.025 * sin(y * 40.0 + f32(k)))) * smoothstep(0.0, hgt, y);
      c = vec3f(0.02, 0.006, 0.03) + lava * vec3f(1.6, 0.35, 0.04) * (0.7 + 0.3 * sin(t * 4.0 - y * 50.0));
    } else {
      let gl = exp(-length(vec2f(dx, (y - hgt) * 0.6)) * 14.0);
      c += gl * vec3f(1.3, 0.3, 0.05) * (0.8 + 0.2 * sin(t * 7.0));
    }
  }
  return c;
}

// Studio softboxes that only reflections can see. Letters need their beauty lighting.
fn env_refl(rd: vec3f) -> vec3f {
  var c = env(rd, 2) * 1.1;
  c += vec3f(1.9, 2.0, 2.3) * smoothstep(0.55, 0.8, rd.y) * smoothstep(-0.4, 0.3, rd.z);
  c += vec3f(0.2, 0.9, 1.3) * smoothstep(0.8, 0.95, -rd.x);
  c += vec3f(1.4, 0.3, 0.9) * smoothstep(0.8, 0.95, rd.x);
  return c;
}

// ---------------------------------------------------------------- lighting

@group(1) @binding(0) var t_col: texture_2d<f32>;
@group(1) @binding(1) var t_nrm: texture_2d<f32>;
@group(1) @binding(2) var t_dep: texture_2d<f32>;
@group(1) @binding(6) var near: sampler;

// WebGL can neither load from a texture_depth_2d, nor read depth at all without a sampler that does not blend.
fn depth_at(px: vec2i) -> f32 {
  return textureSampleLevel(t_dep, near, (vec2f(px) + 0.5) / g.res.xy, 0.0).x;
}

fn unproject(uv: vec2f, d: f32) -> vec3f {
  let h = g.inv * vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
  return h.xyz / h.w;
}
fn lin(d: f32) -> f32 {
  let n = g.misc.z; let f = g.misc.w;
  return n * f / (f - d * (f - n));
}

const KEY = vec3f(0.35, 0.70, 0.62);

fn direct(c: vec4f, n: vec3f) -> vec3f {
  let k = max(dot(n, KEY), 0.0);
  return c.rgb * (k * 0.75 + 0.16 + 0.12 * n.y) + c.rgb * c.a;
}

struct Hit { ok: bool, px: vec2i, pos: vec3f };

// Marches a world space ray through the G-buffer.
fn march(ro: vec3f, rd: vec3f) -> Hit {
  var h: Hit;
  h.ok = false;
  let steps = i32(g.q.x);
  let grow = 1.0 + 7.0 / f32(steps);
  var dt = 1.6 / f32(steps);
  var t = dt * (0.5 + rand());
  for (var i = 0; i < steps; i++) {
    let p = ro + rd * t;
    let c = g.vp * vec4f(p, 1.0);
    if (c.w < 0.1) { break; }
    let uv = vec2f(c.x, -c.y) / c.w * 0.5 + 0.5;
    if (any(uv < vec2f(0.0)) || any(uv >= vec2f(1.0))) { break; }
    let px = vec2i(uv * g.res.xy);
    let sd = lin(depth_at(px));
    let diff = c.w - sd;
    if (diff > 0.012 && diff < 0.26 + dt) {
      h.ok = true; h.px = px; h.pos = p - rd * dt * 0.5;
      return h;
    }
    t += dt;
    dt *= grow;
  }
  return h;
}

fn sphere() -> vec3f {
  let z = rand() * 2.0 - 1.0; let a = rand() * 6.2831853;
  let r = sqrt(max(1.0 - z * z, 0.0));
  return vec3f(r * cos(a), r * sin(a), z);
}

fn rough_of(m: f32) -> f32 {
  if (m < 0.5) { return 0.10; }   // chrome
  if (m < 1.5) { return 0.22; }   // gold
  if (m < 2.5) { return 0.02; }   // glass
  if (m < 3.5) { return 0.45; }   // meat
  return 0.8;                     // matte
}
fn metal_of(m: f32) -> f32 {
  if (m < 0.5) { return 0.55; }
  if (m < 1.5) { return 0.9; }
  if (m < 2.5) { return 0.1; }
  if (m < 3.5) { return 0.12; }
  return 0.0;
}

fn path(px0: vec2i, p0: vec3f, v0: vec3f) -> vec3f {
  var px = px0; var p = p0; var v = v0;
  var thr = vec3f(1.0);
  var acc = vec3f(0.0);
  let bounces = i32(g.q.y);
  for (var b = 0; b <= bounces; b++) {
    let c = textureLoad(t_col, px, 0);
    let nm = textureLoad(t_nrm, px, 0);
    var n = nm.xyz;
    if (dot(n, v) > 0.0) { n = -n; }
    let m = nm.w;
    if (m > 7.5) { acc += thr * c.rgb; break; } // a picture shines by itself
    acc += thr * direct(c, n) * select(1.0, 0.45, b == 0 && m < 2.5);
    if (b == bounces) { break; }
    let met = metal_of(m);
    let fr = met + (1.0 - met) * pow(1.0 - max(dot(-v, n), 0.0), 5.0);
    let ps = clamp(fr, 0.15, 0.95);
    var rd: vec3f;
    if (m > 1.5 && m < 2.5 && rand() > fr) {
      // glass: bend straight through
      rd = normalize(refract(v, n, 1.0 / 1.45) + sphere() * 0.03);
      thr *= mix(vec3f(1.0), c.rgb, 0.55);
      p += rd * 0.35;
    } else if (rand() < ps) {
      rd = normalize(reflect(v, n) + sphere() * rough_of(m));
      if (dot(rd, n) < 0.0) { rd = reflect(rd, n); }
      thr *= mix(vec3f(1.0), c.rgb, met) * fr / ps;
      p += n * 0.02;
    } else {
      rd = normalize(n + sphere() * 0.999);
      thr *= c.rgb * (1.0 - fr) / (1.0 - ps);
      p += n * 0.02;
    }
    let h = march(p, rd);
    if (!h.ok) { acc += thr * env_refl(rd); break; }
    px = h.px; p = h.pos; v = rd;
  }
  return min(acc, vec3f(6.0));
}

@fragment fn fs_light(i: FOut) -> @location(0) vec4f {
  let px = vec2i(i.pos.xy);
  let d = depth_at(px);
  let far = unproject(i.uv, 1.0);
  let v = normalize(far - g.cam.xyz);
  if (d >= 1.0) {
    // Dimmed, because some nerd might want to read the text.
    return vec4f(env(v, i32(g.q.z)) * 0.17 * g.res.w, 1.0);
  }
  let p = unproject(i.uv, d);
  if (textureLoad(t_nrm, px, 0).w > 7.5) { return vec4f(textureLoad(t_col, px, 0).rgb * g.res.w, 1.0); }
  var col = vec3f(0.0);
  let spp = i32(g.res.z);
  if (spp > 0) {
    rng = u32(px.x) * 1973u + u32(px.y) * 9277u + u32(g.q.w) * 26699u + 1u;
    for (var k = 0; k < 4; k++) { rng = rng ^ (rng >> 15u); _ = rand(); }
    for (var s = 0; s < spp; s++) { col += path(px, p, v); }
    col /= f32(spp);
  } else {
    let c = textureLoad(t_col, px, 0);
    let nm = textureLoad(t_nrm, px, 0);
    var n = nm.xyz;
    if (dot(n, v) > 0.0) { n = -n; }
    let met = metal_of(nm.w);
    let fr = met + (1.0 - met) * pow(1.0 - max(dot(-v, n), 0.0), 5.0);
    let r = env_refl(reflect(v, n));
    col = direct(c, n) + r * mix(vec3f(1.0), c.rgb, met) * fr * (1.0 - rough_of(nm.w)) * 0.8;
    if (nm.w > 1.5 && nm.w < 2.5) {
      col = col * 0.55 + env_refl(refract(v, n, 0.69)) * mix(vec3f(1.0), c.rgb, 0.5) * 0.8;
    }
  }
  return vec4f(col * g.res.w, 1.0);
}

// ---------------------------------------------------------------- bloom + post

@group(1) @binding(3) var t_a: texture_2d<f32>;
@group(1) @binding(4) var t_b: texture_2d<f32>;
@group(1) @binding(5) var smp: sampler;

@fragment fn fs_bright(i: FOut) -> @location(0) vec4f {
  let px = 1.0 / vec2f(textureDimensions(t_a));
  var c = vec3f(0.0);
  for (var x = -1; x <= 1; x += 2) { for (var y = -1; y <= 1; y += 2) {
    c += min(textureSampleLevel(t_a, smp, i.uv + vec2f(f32(x), f32(y)) * px, 0.0).rgb, vec3f(8.0));
  } }
  c *= 0.25;
  let l = max(c.r, max(c.g, c.b));
  return vec4f(c * smoothstep(0.75, 1.7, l), 1.0);
}
fn blur(uv: vec2f, dir: vec2f) -> vec4f {
  let px = dir / vec2f(textureDimensions(t_a));
  var c = vec3f(0.0); var w = 0.0;
  for (var k = -7; k <= 7; k++) {
    let a = exp(-f32(k * k) / 18.0);
    c += a * textureSampleLevel(t_a, smp, uv + px * f32(k) * 1.4, 0.0).rgb; w += a;
  }
  return vec4f(c / w, 1.0);
}
@fragment fn fs_blurh(i: FOut) -> @location(0) vec4f { return blur(i.uv, vec2f(1.0, 0.0)); }
@fragment fn fs_blurv(i: FOut) -> @location(0) vec4f { return blur(i.uv, vec2f(0.0, 1.0)); }

fn scene(uv: vec2f) -> vec3f {
  let o = vec2f(dpdx_uv.x, dpdy_uv.y) * 0.25;
  return 0.25 * (textureSampleLevel(t_a, smp, uv + vec2f(o.x, o.y), 0.0).rgb
    + textureSampleLevel(t_a, smp, uv + vec2f(-o.x, o.y), 0.0).rgb
    + textureSampleLevel(t_a, smp, uv + vec2f(o.x, -o.y), 0.0).rgb
    + textureSampleLevel(t_a, smp, uv - o, 0.0).rgb);
}
var<private> dpdx_uv: vec2f;
var<private> dpdy_uv: vec2f;

@fragment fn fs_post(i: FOut) -> @location(0) vec4f {
  dpdx_uv = dpdx(i.uv); dpdy_uv = dpdy(i.uv);
  let asp = vec2f(g.hole.w, 1.0);
  var uv = i.uv;
  var glow = vec3f(0.0);
  var dark = 1.0;
  if (g.hole.z > 0.001) {
    let d = (uv - g.hole.xy) * asp;
    let r = length(d);
    let rs = 0.13 * g.hole.z;
    let bend = rs * rs / max(r, 0.001);
    let a = 2.5 * bend / max(r, 0.02) * g.hole.z * 0.25;
    let dir = d / max(r, 1e-4);
    let sw = vec2f(dir.x * cos(a) - dir.y * sin(a), dir.x * sin(a) + dir.y * cos(a));
    uv = g.hole.xy + sw * (r - bend * 1.3) / asp;
    dark = smoothstep(rs * 0.92, rs * 1.02, r);
    let ang = atan2(d.y * 4.5 + d.x * 0.6, d.x);
    let ring = exp(-pow((r - rs * 1.18) / (rs * 0.13 + 1e-4), 2.0));
    let e2 = vec2f(d.x, d.y * 4.5 + d.x * 0.6);
    // The far side of the disk passes behind the hole.
    let hid = 1.0 - (1.0 - dark) * smoothstep(rs * 0.3, -rs * 0.3, e2.y);
    let disk = exp(-pow((length(e2) - rs * 2.1) / (rs * 0.55 + 1e-4), 2.0)) * hid;
    glow = (ring * 2.2 + disk * 1.2 * (0.7 + 0.3 * sin(ang * 9.0 - g.cam.w * 14.0))) * vec3f(1.5, 0.62, 0.18) * g.hole.z;
  }
  for (var k = 0; k < 4; k++) {
    let s = g.shocks[k];
    if (s.w > 0.0) {
      let d = (i.uv - s.xy) * asp;
      let r = length(d);
      let w = exp(-pow((r - s.z * 1.1) * 16.0, 2.0)) * s.w * max(1.0 - s.z * 1.4, 0.0);
      uv -= d / max(r, 1e-3) / asp * w * 0.05;
      glow += w * w * vec3f(0.05, 0.09, 0.18);
    }
  }
  let ca = (i.uv - 0.5) * (0.0006 + g.misc.y * 0.012);
  var c = vec3f(scene(uv + ca).r, scene(uv).g, scene(uv - ca).b);
  c += textureSampleLevel(t_b, smp, uv, 0.0).rgb * 0.75;
  c = c * dark + glow;
  let q = i.uv - 0.5;
  c *= 1.0 - dot(q, q) * 0.55;
  c = (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14); // ACES, so it's cinematic
  c = pow(clamp(c, vec3f(0.0), vec3f(1.0)), vec3f(1.0 / 2.2));
  c += (hash2(i.pos.xy + fract(g.cam.w)) - 0.5) / 255.0;
  return vec4f(c, 1.0);
}
