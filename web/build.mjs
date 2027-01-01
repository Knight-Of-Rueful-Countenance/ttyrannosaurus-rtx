// Builds the version that runs in a web page into target/web-dist, and zips it for itch.io.
//   node web/build.mjs           build
//   node web/build.mjs --serve   build, then serve it on http://localhost:8065
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { gzipSync } from "node:zlib";

const root = path.resolve(import.meta.dirname, "..");
const cargoHome = process.env.CARGO_HOME ?? path.join(os.homedir(), ".cargo");
const cache = path.join(root, "target/web-cache");
const dist = path.join(root, "target/web-dist");
const run = (cmd, args, env) => execFileSync(cmd, args, { cwd: root, stdio: "inherit", env: { ...process.env, ...env } });

// Pinned, and checked: these end up running in other people's browsers.
const NPM = "https://cdn.jsdelivr.net/npm/v86@0.5.553/build/";
const REPO = "https://raw.githubusercontent.com/copy/v86/511fc784997b3c6fa48567fa39d630a6e325fe31/";
const FILES = {
  "libv86.mjs": [NPM + "libv86.mjs", "705621c6960a2380cb7f86d3cf18be661bc7f377b961b203acf61a246aeda922"],
  "v86.wasm": [NPM + "v86.wasm", "879a5039fde2798fc8c0709d77579e1fc73344ed42a95586098c99d2fd99a6dd"],
  "seabios.bin": [REPO + "bios/seabios.bin", "abbce549d75a0cfe9c2b920002c03a08ffa4de3a9cb76b8cd7704d29700b489b"],
  "vgabios.bin": [REPO + "bios/vgabios.bin", "0294200cc57bea6bcf6e5592394952561598205d726b70173c2d55c503fdaa30"],
};
const LICENSES = {
  "v86-LICENSE": [REPO + "LICENSE", "3f61ba65e3215b09ef264ba8d777d73c19644309fbb705967634eb5147e500a0"],
  "v86-LICENSE.MIT": [REPO + "LICENSE.MIT", "acfebc20df0650c9d528a7e48f1f3d12b54af14c3602c7b15dd7ac86679eaaae"],
  "bios-COPYING.LESSER": [REPO + "bios/COPYING.LESSER", "a853c2ffec17057872340eee242ae4d96cbf2b520ae27d903e1b2fef1a5f9d1c"],
};

async function fetchV86() {
  fs.mkdirSync(cache, { recursive: true });
  await Promise.all(Object.entries({ ...FILES, ...LICENSES }).map(async ([name, [url, want]]) => {
    const file = path.join(cache, name);
    const good = b => createHash("sha256").update(b).digest("hex") === want;
    if (fs.existsSync(file) && good(fs.readFileSync(file))) return;
    const r = await fetch(url);
    if (!r.ok) throw new Error(`${url}: ${r.status}`);
    const b = Buffer.from(await r.arrayBuffer());
    if (!good(b)) throw new Error(`${url} is not the file we expected`);
    fs.writeFileSync(file, b);
  }));
}

function build() {
  // Its own folder, so it can run at the same time as a desktop build.
  run("cargo", ["build", "--release", "--target", "wasm32-unknown-unknown", "--target-dir", "target/web"], {
    // Panic messages mention source files. Not whose computer they were on, please.
    CARGO_ENCODED_RUSTFLAGS: [`--remap-path-prefix=${cargoHome}=cargo`, `--remap-path-prefix=${root}=trtx`].join("\x1f"),
  });
  fs.rmSync(dist, { recursive: true, force: true });
  fs.mkdirSync(path.join(dist, "v86"), { recursive: true });
  run("wasm-bindgen", ["--target", "web", "--no-typescript", "--out-dir", dist, "target/web/wasm32-unknown-unknown/release/trtx.wasm"]);
  for (const f of fs.readdirSync(import.meta.dirname)) {
    if (/\.(html|js)$/.test(f)) fs.copyFileSync(path.join(import.meta.dirname, f), path.join(dist, f));
  }
  for (const f of Object.keys(FILES)) fs.copyFileSync(path.join(cache, f), path.join(dist, "v86", f));
  fs.copyFileSync(path.join(cache, "home.tar"), path.join(dist, "v86/home.tar"));
  // The browser unpacks gzip in no time, and Linux arrives in a format that is quick for the emulated PC.
  fs.writeFileSync(path.join(dist, "v86/linux.bin.gz"), gzipSync(fs.readFileSync(path.join(cache, "linux.bin")), { level: 9 }));
}

/** Everything that asks for its licence to come along, each distinct text once. */
function licenses() {
  const meta = JSON.parse(execFileSync("cargo", ["metadata", "--format-version", "1", "--locked", "--filter-platform", "wasm32-unknown-unknown"],
    { cwd: root, maxBuffer: 1 << 28 }));
  const used = new Set(meta.resolve.nodes.map(n => n.id));
  const list = ["Rust standard library (MIT OR Apache-2.0)"];
  const texts = new Map();
  const add = (who, file) => {
    const t = fs.readFileSync(file, "utf8").replaceAll("\r\n", "\n").trim();
    texts.set(t, [...(texts.get(t) ?? []), who]);
  };
  add("v86", path.join(cache, "v86-LICENSE"));
  add("v86 (parts of it)", path.join(cache, "v86-LICENSE.MIT"));
  add("SeaBIOS and the VGA BIOS", path.join(cache, "bios-COPYING.LESSER"));
  add("DejaVu Sans Mono", path.join(root, "assets/fonts/DejaVu-LICENSE.txt"));
  add("Noto Emoji", path.join(root, "assets/fonts/NotoEmoji-LICENSE.txt"));
  add("Comic Neue", path.join(root, "assets/fonts/ComicNeue-LICENSE.txt"));
  for (const p of meta.packages.filter(p => used.has(p.id) && p.name !== "ttyrannosaurus-rtx")) {
    list.push(`${p.name} ${p.version} (${p.license}) ${p.repository}`);
    const dir = path.dirname(p.manifest_path);
    for (const f of fs.readdirSync(dir)) {
      if (/^(LICEN[SC]E|COPYING|NOTICE|UNLICENSE)/i.test(f) && fs.statSync(path.join(dir, f)).isFile()) add(`${p.name} ${p.version}`, path.join(dir, f));
    }
  }
  const rule = "=".repeat(78);
  const out = [
    "TTYrannosaurus RTX is MIT licensed, and built from the projects below. Where one offers a choice of",
    "licences and ships no licence file, it is used under Apache-2.0.", "",
    "It comes with a small Linux (v86/linux.bin.gz) made of separate programs, many of them under the GPL. Their",
    "complete source code, and the scripts that build the image, are on the same page as this version's downloads:",
    "https://github.com/Knight-Of-Rueful-Countenance/ttyrannosaurus-rtx/releases", "",
    "v86, the PC that Linux runs on: https://github.com/copy/v86", "SeaBIOS: https://www.seabios.org", ...list,
    ...[...texts].flatMap(([t, who]) => ["", rule, who.join(", "), rule, t]),
    "", rule, "The programs inside linux.bin.gz", rule, fs.readFileSync(path.join(cache, "linux-licenses.txt"), "utf8"),
  ];
  fs.copyFileSync(path.join(root, "LICENSE"), path.join(dist, "LICENSE.txt"));
  fs.writeFileSync(path.join(dist, "THIRD-PARTY-LICENSES.txt"), out.join("\n"));
}

/** The same promise tools/package.ps1 makes. */
function noNames() {
  for (const f of fs.readdirSync(dist, { recursive: true })) {
    const file = path.join(dist, f);
    if (!fs.statSync(file).isFile()) continue;
    const text = fs.readFileSync(file, "latin1").toLowerCase();
    if ([os.homedir(), os.homedir().replaceAll("\\", "/")].some(h => text.includes(h.toLowerCase()))) throw new Error(`${f} contains your home folder path`);
  }
}

function zip() {
  const out = path.join(root, "target/trtx-web.zip");
  fs.rmSync(out, { force: true });
  // Windows has a tar that makes zips. Elsewhere there is zip.
  if (process.platform === "win32") {
    execFileSync(path.join(process.env.SystemRoot, "System32/tar.exe"), ["-a", "-cf", out, ...fs.readdirSync(dist)], { cwd: dist });
  } else {
    execFileSync("zip", ["-qr", out, "."], { cwd: dist });
  }
  console.log(`${out}: ${(fs.statSync(out).size / 1e6).toFixed(1)} MB`);
}

function serve(port) {
  const types = { ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript", ".wasm": "application/wasm" };
  http.createServer((q, r) => {
    const file = path.join(dist, decodeURIComponent(new URL(q.url, "http://x").pathname).replace(/\/$/, "/index.html"));
    if (!file.startsWith(dist + path.sep) || !fs.existsSync(file)) return r.writeHead(404).end();
    r.writeHead(200, { "content-type": types[path.extname(file)] ?? "application/octet-stream", "cache-control": "no-store" });
    fs.createReadStream(file).pipe(r);
  }).listen(port, "127.0.0.1", () => console.log(`http://localhost:${port}`));
}

if (!process.argv.includes("--serve-only")) {
  for (const [f, how] of [["linux.bin", ""], ["home.tar", ""], ["linux-licenses.txt", " --source"]]) {
    if (!fs.existsSync(path.join(cache, f))) throw new Error(`No ${f} yet. On Linux or in WSL: sh web/linux/build.sh${how}`);
  }
  await fetchV86();
  build();
  licenses();
  noNames();
  zip();
}
if (process.argv.some(a => a.startsWith("--serve"))) serve(8065);
