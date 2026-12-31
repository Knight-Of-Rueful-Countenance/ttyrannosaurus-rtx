// A whole Linux PC, emulated by v86. We talk to it over two serial cables: the first is the
// terminal, and the second tells it how big the window is. The Linux itself is in web/linux.
import { V86 } from "./v86/libv86.mjs";

const enc = new TextEncoder();
let size = { rows: 24, cols: 80 };
let ready = false;
let said = "";
let out = [];

const here = p => new URL(p, import.meta.url).href;
const pc = new V86({
  wasm_path: here("v86/v86.wasm"),
  bios: { url: here("v86/seabios.bin") },
  vga_bios: { url: here("v86/vgabios.bin") },
  bzimage: { url: here("v86/linux.bin") },
  cmdline: "tsc=reliable random.trust_cpu=on console=ttyS0 quiet",
  filesystem: {},
  memory_size: 64 << 20,
  vga_memory_size: 2 << 20,
  uart1: true,
  disable_keyboard: true,
  disable_mouse: true,
  disable_speaker: true,
  autostart: true,
});

const fit = () => pc.serial_send_bytes(1, enc.encode(`${size.rows} ${size.cols}\n`));

function flush() {
  postMessage(new Uint8Array(out));
  out = [];
}

pc.add_listener("serial0-output-byte", b => {
  // One message per burst, not per letter.
  if (out.push(b) === 1) setTimeout(flush, 4);
});

// overlay/etc/fit says when it is listening. No shell starts before it knows the size.
pc.add_listener("serial1-output-byte", b => {
  said = (said + String.fromCharCode(b)).slice(-16);
  if (/ready\r?\n$/.test(said)) {
    ready = true;
    fit();
  }
});

onmessage = e => {
  if (e.data.size) {
    size = e.data.size;
    if (ready) fit();
  }
  if (e.data.keys && ready) pc.serial_send_bytes(0, e.data.keys);
};
setTimeout(() => ready || postMessage({ error: "it never woke up. Reloading may help." }), 60000);
