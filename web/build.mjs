// Builds the version that runs in a web page into target/web-dist, and zips it for itch.io.
//   node web/build.mjs           build
//   node web/build.mjs --serve   build, then serve it on http://localhost:8065
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..");
const cache = path.join(root, "target/web-cache");
const dist = path.join(root, "target/web-dist");
const run = (cmd, args) => execFileSync(cmd, args, { cwd: root, stdio: "inherit" });

// Pinned, and checked: these end up running in other people's browsers.
const NPM = "https://cdn.jsdelivr.net/npm/v86@0.5.553/build/";
const BIOS = "https://raw.githubusercontent.com/copy/v86/511fc784997b3c6fa48567fa39d630a6e325fe31/bios/";
const FILES = {
  "libv86.mjs": [NPM + "libv86.mjs", "705621c6960a2380cb7f86d3cf18be661bc7f377b961b203acf61a246aeda922"],
  "v86.wasm": [NPM + "v86.wasm", "879a5039fde2798fc8c0709d77579e1fc73344ed42a95586098c99d2fd99a6dd"],
  "seabios.bin": [BIOS + "seabios.bin", "abbce549d75a0cfe9c2b920002c03a08ffa4de3a9cb76b8cd7704d29700b489b"],
  "vgabios.bin": [BIOS + "vgabios.bin", "0294200cc57bea6bcf6e5592394952561598205d726b70173c2d55c503fdaa30"],
  // The demo image from copy.sh. To be replaced by our own before publishing: see README.md.
  "linux.bin": ["https://i.copy.sh/buildroot-bzimage.bin", "7befbaea31e249d9a518c4b95fa42b2a193d0e3de46250d617cbdeb866ee28b0"],
};

async function fetchV86() {
  fs.mkdirSync(cache, { recursive: true });
  await Promise.all(Object.entries(FILES).map(async ([name, [url, want]]) => {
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
  run("cargo", ["build", "--release", "--target", "wasm32-unknown-unknown", "--target-dir", "target/web"]);
  fs.rmSync(dist, { recursive: true, force: true });
  fs.mkdirSync(path.join(dist, "v86"), { recursive: true });
  run("wasm-bindgen", ["--target", "web", "--no-typescript", "--out-dir", dist, "target/web/wasm32-unknown-unknown/release/trtx.wasm"]);
  for (const f of fs.readdirSync(import.meta.dirname)) {
    if (/\.(html|js)$/.test(f)) fs.copyFileSync(path.join(import.meta.dirname, f), path.join(dist, f));
  }
  for (const f of Object.keys(FILES)) fs.copyFileSync(path.join(cache, f), path.join(dist, "v86", f));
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
  await fetchV86();
  build();
  zip();
}
if (process.argv.some(a => a.startsWith("--serve"))) serve(8065);
