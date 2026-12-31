// The page's half of src/web.rs: plugs a Linux, a clipboard, a save and an orchestra into the terminal.
import init, { shell_output, pasted, music_ready } from "./trtx.js";

const note = document.getElementById("note");
const canvas = document.getElementById("trtx");
const say = text => shell_output(new TextEncoder().encode(text));
const SAVE = "trtx-save";
let shell = null;
let size = null;
let failed = false;

function startShell() {
  say("Starting a real Linux in your browser...\r\n");
  shell = new Worker("shell-worker.js", { type: "module" });
  shell.onmessage = e => e.data.error ? say(`\r\nLinux went extinct: ${e.data.error}\r\n`) : shell_output(e.data);
  shell.onerror = e => say(`\r\nLinux went extinct: ${e.message}\r\n`);
  shell.postMessage({ size });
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

globalThis.trtx = {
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
  loadSave() {
    try { return localStorage.getItem(SAVE) ?? undefined; } catch { return undefined; }
  },
  storeSave(text) {
    try { localStorage.setItem(SAVE, text); } catch { /* private window: the dinosaur forgets */ }
  },
  startMusic() {
    const band = new Worker("music-worker.js", { type: "module" });
    band.onmessage = e => { music_ready(e.data); band.terminate(); };
  },
  ready() {
    note.hidden = true;
    canvas.focus();
    startShell();
  },
  fail(why) {
    console.error(why);
    if (failed) return;
    failed = true;
    note.hidden = false;
    note.textContent = `The dinosaur did not survive the trip.\n${why}\n\nThe download works on more computers.`;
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
addEventListener("contextmenu", e => e.preventDefault());

if (!navigator.gpu) {
  trtx.fail("This browser has no WebGPU. Try a recent Chrome or Edge.");
} else {
  init().catch(e => trtx.fail(String(e)));
}
