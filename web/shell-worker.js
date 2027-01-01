// A whole Linux PC, emulated by v86. We talk to it over two serial cables: the first is the
// terminal, and the second tells it how big the window is. The Linux itself is in web/linux.
import { V86 } from "./v86/libv86.mjs";
import { openHome } from "./home.js";

const enc = new TextEncoder();
let size = { rows: 24, cols: 80 };
let ready = false;
let said = "";
let out = [];

const here = p => new URL(p, import.meta.url).href;

async function image() {
  const r = await fetch(here("v86/linux.bin.gz"));
  if (!r.ok) throw new Error(`no Linux here (${r.status})`);
  const b = await r.arrayBuffer();
  // Some servers, itch.io among them, tell the browser to unpack .gz files on the way in.
  const magic = new Uint8Array(b, 0, 2);
  if (magic[0] !== 0x1f || magic[1] !== 0x8b) return b;
  return new Response(new Blob([b]).stream().pipeThrough(new DecompressionStream("gzip"))).arrayBuffer();
}

let pc = null;
let home = null;
const start = ([linux, h, fresh]) => {
  home = h;
  home.fresh = fresh;
  home.onfail = () => postMessage({ toast: "STORAGE IS FULL. NEW FILES WILL BE FORGOTTEN." });
  home.onsync = () => tell("sync");
  if (home.why) postMessage({ toast: home.why === "other tab" ? "ANOTHER TAB KEEPS YOUR FILES. THIS ONE FORGETS." : "THIS BROWSER WILL FORGET YOUR FILES" });
  pc = new V86({
    wasm_path: here("v86/v86.wasm"),
    bios: { url: here("v86/seabios.bin") },
    vga_bios: { url: here("v86/vgabios.bin") },
    bzimage: { buffer: linux },
    cmdline: "tsc=reliable random.trust_cpu=on console=ttyS0 quiet",
    filesystem: {},
    memory_size: 64 << 20,
    vga_memory_size: 2 << 20,
    uart1: true,
    disable_keyboard: true,
    disable_mouse: true,
    disable_speaker: true,
    autostart: false,
  });
  pc.add_listener("emulator-loaded", () => {
    home.attach(pc.fs9p);
    // Linux sleeps while it waits for a file, and v86 would let it oversleep until the next clock tick, every time.
    const files = pc.v86.cpu.devices.virtio_9p;
    const reply = files.SendReply;
    files.SendReply = r => {
      reply.call(files, r);
      if (pc.v86.idle) pc.v86.next_tick(0);
    };
    pc.run();
  });

  pc.add_listener("serial0-output-byte", b => {
    // One message per burst, not per letter.
    if (out.push(b) === 1) setTimeout(flush, 4);
  });

  // The second cable. overlay/etc/fit says when it is listening: no shell starts before it knows the size.
  // After that, it carries questions from the scripts that use overlay/usr/lib/ask-page.
  pc.add_listener("serial1-output-byte", b => {
    if (b !== 10) {
      said = (said + String.fromCharCode(b)).slice(-2000);
      return;
    }
    const line = new TextDecoder().decode(Uint8Array.from(said, c => c.charCodeAt(0))).trim();
    said = "";
    if (line.endsWith("ready")) {
      ready = true;
      fit();
      // Not before: the home folder is not finished until then.
      home.start();
    }
    if (line === "synced") home.save(true);
    const [, what, who, about] = /^(ping|upload|download|reset) (\d+) (.+)$/.exec(line) ?? [];
    if (what === "ping") {
      const [n, host] = about.split(" ");
      ping(host, n === "1").then(a => answer(who, a));
    }
    if (what === "upload") postMessage({ pick: who });
    if (what === "reset") home.forget().then(() => postMessage({ reset: true }), e => answer(who, e.message));
    if (what === "download") send(who, about).then(() => answer(who, "ok"), () => answer(who, "failed"));
  });
};

const tell = line => pc.serial_send_bytes(1, enc.encode(line + "\n"));
const fit = () => tell(`${size.rows} ${size.cols}`);
const answer = (who, what) => tell(`pong ${who} ${what}`);

/** Puts files from the visitor's computer in ~/files. */
async function receive({ files, who }) {
  const names = [];
  const { id } = pc.fs9p.SearchPath("files");
  if (id === -1) pc.fs9p.CreateDirectory("files", 0);
  for (const { name, data } of files) {
    // No folders, no hidden files, and nothing that would upset a serial cable.
    const clean = name.replace(/[/\\\x00-\x1f\x7f]/g, "_").replace(/^[.\s]+|\s+$/g, "").slice(-120) || "nameless";
    const [, stem, ext] = /^(.+?)((?:\.tar)?\.[^.]*)?$/.exec(clean);
    let free = clean;
    for (let n = 2; await pc.read_file(`files/${free}`).then(() => true, () => false); n++) free = `${stem}-${n}${ext ?? ""}`;
    await pc.create_file(`files/${free}`, data);
    tell(`new ${free}`);
    names.push(free);
  }
  if (who) answer(who, names.length || "none");
  if (names.length) postMessage({ arrived: names });
}

/** Hands a file to the page, which saves it. usr/bin/download has left a copy for us. */
async function send(who, name) {
  const data = (await pc.read_file(`files/.out-${who}`)).slice();
  postMessage({ save: name, data }, [data.buffer]);
}

function flush() {
  postMessage(new Uint8Array(out));
  out = [];
}

/** How many milliseconds a web server takes to answer. We only see that it did, not what it said. */
async function ping(host, first) {
  if (!/^[a-z0-9.-]{1,253}$/i.test(host)) return "bad";
  let url;
  try { url = new URL(`https://${host}/`); } catch { return "bad"; }
  // Not our business what else is on somebody's network. URL has already tidied up odd ways to write an address.
  if (!url.hostname.includes(".") || /^(0|10|127|169\.254|192\.168|172\.(1[6-9]|2\d|3[01]))\.|\.(local|localhost|internal|lan|home\.arpa)\.?$/i.test(url.hostname)) return "local";
  const go = () => fetch(url, { method: "HEAD", mode: "no-cors", cache: "no-store", credentials: "omit", referrerPolicy: "no-referrer", signal: AbortSignal.timeout(2500) });
  try {
    // The first one also has to find the server and shake hands with it, which is not what ping measures.
    if (first) await go();
    const t = performance.now();
    await go();
    return Math.max(1, Math.round(performance.now() - t));
  } catch {
    return "none";
  }
}

onmessage = e => {
  if (e.data.size) {
    size = e.data.size;
    if (ready) fit();
  }
  if (e.data.files && ready) receive(e.data).catch(err => console.error(err));
  if (e.data.keep && ready) home.save();
  if (e.data.refused) answer(e.data.refused, "blocked");
  if (e.data.keys && ready) pc.serial_send_bytes(0, e.data.keys);
};
const fresh = fetch(here("v86/home.tar")).then(async r => r.ok ? new Uint8Array(await r.arrayBuffer()) : null).catch(() => null);
Promise.all([image(), openHome(), fresh]).then(start).catch(e => postMessage({ error: e.message }));
setTimeout(() => ready || postMessage({ error: "it never woke up. Reloading may help." }), 60000);
