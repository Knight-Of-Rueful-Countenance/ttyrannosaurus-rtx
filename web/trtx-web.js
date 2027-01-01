// The page's half of src/web.rs: plugs a Linux, a clipboard, a save and an orchestra into the terminal.
import init, { shell_output, pasted, toast, music_ready } from "./trtx.js";
import { phone, tapped } from "./phone.js";

const note = document.getElementById("note");
const canvas = document.getElementById("trtx");
const say = text => shell_output(new TextEncoder().encode(text));
let shell = null;
let size = null;
let failed = false;

function startShell() {
  say("Starting a real Linux in your browser...\r\n");
  shell = new Worker("shell-worker.js", { type: "module" });
  shell.onmessage = ({ data: d }) => {
    if (d instanceof Uint8Array) shell_output(d);
    else if (d.error) say(`\r\nLinux went extinct: ${d.error}\r\n`);
    else if (d.toast) toast(d.toast);
    else if (d.reset) {
      shell.terminate();
      // Out of any smaller dinosaurs first.
      say("\x1b_trtx home\x1b\\\x1bc");
      startShell();
    } else if (d.pick) pick(d.pick);
    else if (d.arrived) toast(d.arrived.length === 1 ? `${d.arrived[0]} IS IN ~/files` : `${d.arrived.length} FILES ARE IN ~/files`);
    else if (d.save) save(d.save, d.data);
  };
  shell.onerror = e => say(`\r\nLinux went extinct: ${e.message}\r\n`);
  shell.postMessage({ size });
}

const HEAVY = 200e6;

/** Files from the visitor's computer, on their way to ~/files. `who` is waiting for them in Linux, if anybody is. */
async function carry(list, who) {
  const files = [];
  for (const f of list) {
    if (f.size > HEAVY) {
      toast(`${f.name} IS TOO HEAVY FOR A PTERODACTYL`);
      continue;
    }
    // Folders look like files until somebody opens them.
    const data = await f.arrayBuffer().catch(() => null);
    if (data) files.push({ name: f.name, data: new Uint8Array(data) });
    else toast("NO FOLDERS. ZIP IT FIRST.");
  }
  shell?.postMessage({ files, who }, files.map(f => f.data.buffer));
}

function pick(who) {
  const input = document.createElement("input");
  input.type = "file";
  input.multiple = true;
  input.onchange = () => { carry(input.files, who); canvas.focus(); };
  input.oncancel = () => { carry([], who); canvas.focus(); };
  // Only allowed shortly after a key or a click, such as the Enter after `upload`.
  try {
    input.showPicker();
  } catch {
    if (!phone) return shell.postMessage({ refused: who });
    // Nobody can drop files on a phone. Well.
    toast("TAP THE SCREEN TO PICK FILES");
    addEventListener("pointerup", () => pick(who), { once: true, capture: true });
  }
}

function save(name, data) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([data]));
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 60000);
}

function copyTheOldWay(text) {
  const t = document.createElement("textarea");
  t.value = text;
  document.body.append(t);
  t.select();
  document.execCommand("copy");
  t.remove();
  canvas.focus();
}

/** Composing takes seconds, so start before anybody is allowed to hear it. */
function startMusic() {
  const band = new Worker("music-worker.js", { type: "module" });
  band.onmessage = e => { music_ready(e.data); band.terminate(); };
}

globalThis.trtx = {
  phone: () => phone,
  maySing: () => navigator.userActivation?.isActive ?? true,
  tapped,
  shellWrite: b => shell?.postMessage({ keys: b.slice() }),
  shellResize(rows, cols) {
    size = { rows, cols };
    shell?.postMessage({ size });
  },
  copy(text) {
    // Pages inside other pages, like on itch.io, may not be allowed the new way.
    if (navigator.clipboard) navigator.clipboard.writeText(text).catch(() => copyTheOldWay(text));
    else copyTheOldWay(text);
    return true;
  },
  askPaste: () => navigator.clipboard?.readText().then(pasted, () => console.warn("no clipboard for us; Ctrl+V still works")),
  // One for each dinosaur within a dinosaur: save, save-1 and so on.
  loadSave(name) {
    try { return localStorage.getItem(`trtx-${name}`) ?? undefined; } catch { return undefined; }
  },
  storeSave(name, text) {
    try { localStorage.setItem(`trtx-${name}`, text); } catch { /* private window: the dinosaur forgets */ }
  },
  ready() {
    note.hidden = true;
    canvas.focus();
    startShell();
    startMusic();
  },
  fail(why) {
    console.error(why);
    if (failed) return;
    failed = true;
    note.hidden = false;
    note.textContent = `The dinosaur did not survive the trip.\n${why}\n\n${phone ? "Many phones cannot do this yet. Computers can." : "The download works on more computers."}`;
  },
};

// Let the browser do its own Ctrl+V: that needs no permission. winit would swallow it.
addEventListener("keydown", e => {
  if ((e.ctrlKey || e.metaKey) && e.code === "KeyV") e.stopImmediatePropagation();
}, true);
addEventListener("paste", e => {
  const t = e.clipboardData?.getData("text");
  if (t) pasted(t);
  e.preventDefault();
});
// The fullscreen button on itch.io belongs to the page around us, and keeps the keyboard. Take it back, both ways.
// That page does not tell us about it either, but we do get as big as the screen.
// The width matters: F11 with the cursor in a comment box is none of our business.
const fills = () => innerWidth >= screen.width - 1 && (innerHeight >= screen.height - 1 || matchMedia("(display-mode: fullscreen)").matches);
let full = fills();
addEventListener("resize", () => {
  if (full === fills()) return;
  full = !full;
  window.focus();
  canvas.focus();
});
// Last chance to save files.
addEventListener("visibilitychange", () => document.hidden && shell?.postMessage({ keep: true }));
addEventListener("pagehide", () => shell?.postMessage({ keep: true }));
const carrying = e => e.dataTransfer?.types.includes("Files");
addEventListener("dragover", e => {
  e.preventDefault();
  document.body.classList.toggle("drop", carrying(e));
});
addEventListener("dragleave", e => e.relatedTarget || document.body.classList.remove("drop"));
addEventListener("drop", e => {
  e.preventDefault();
  document.body.classList.remove("drop");
  if (carrying(e)) carry([...e.dataTransfer.files]);
  canvas.focus();
});
addEventListener("contextmenu", e => e.preventDefault());

// Without WebGPU there is WebGL, which has to translate the shaders first. Windows takes its time over that.
if (!await navigator.gpu?.requestAdapter().catch(() => null)) note.textContent += "\nThis browser needs a moment. Up to 20 seconds on Windows.";
init().catch(e => trtx.fail(String(e)));
