// A whole Linux PC, emulated by v86. We talk to it over two serial cables: the first is the
// terminal, and the second is a back door for telling the first how big the window is.
import { V86 } from "./v86/libv86.mjs";

const SETUP = `
cat > /bin/git <<'EOF'
#!/bin/sh
case "$1" in
  push) echo "Everything up-to-date, including the crater." ;;
  commit) echo "[main 65e6bc] $((RANDOM % 90 + 10)) fossils changed" ;;
  status) echo "On branch main"; echo "nothing to commit, working tree extinct" ;;
  log) echo "65e6bc Fix asteroid (did not work)" ;;
  blame) echo "It was the asteroid." ;;
  ""|--version|version) echo "git version 0.0.65000000 (this one is only here for the meteors)" ;;
  *) echo "git: '$1' is not a git command. See 'git push --force'." >&2; exit 1 ;;
esac
EOF
chmod +x /bin/git
cat > /etc/profile <<'EOF'
export PATH=/bin:/sbin:/usr/bin:/usr/sbin HOME=/root
export TERM=xterm COLORTERM=truecolor TERM_PROGRAM=TTYrannosaurusRTX PS1='rex:\\w# '
alias ls='ls --color=auto'
EOF
cd /root
rm -rf test.lua tests
echo "Nothing here is worth keeping. rm -rf is encouraged." > README.txt
echo "Dear diary, saw a bright light in the sky today." > diary.txt
mkdir -p eggs && touch eggs/rare eggs/epic eggs/comic_sans
dmesg -n 1
(setsid sh < /dev/ttyS1 > /dev/null 2>&1 &)
clear; echo REA''DY; exec sh -l
`;
const HELLO = "\x1b[2J\x1b[HThis is a real Linux, in your browser. Reloading brings back anything you delete.\r\n"
  + "Try: ls, vi diary.txt, clear, rm README.txt, git push --force. F1 is the menu.\r\n\r\n";

const enc = new TextEncoder();
let size = { rows: 24, cols: 80 };
let ready = false;
let seen = "";
let out = [];

const here = p => new URL(p, import.meta.url).href;
const pc = new V86({
  wasm_path: here("v86/v86.wasm"),
  bios: { url: here("v86/seabios.bin") },
  vga_bios: { url: here("v86/vgabios.bin") },
  bzimage: { url: here("v86/linux.bin") },
  cmdline: "tsc=reliable mitigations=off random.trust_cpu=on console=ttyS0 quiet",
  filesystem: {},
  memory_size: 64 << 20,
  vga_memory_size: 2 << 20,
  uart1: true,
  disable_keyboard: true,
  disable_mouse: true,
  disable_speaker: true,
  autostart: true,
});

const type = (port, text) => pc.serial_send_bytes(port, enc.encode(text));
const fit = () => type(1, `stty -F /dev/ttyS0 rows ${size.rows} cols ${size.cols}\n`);

function flush() {
  if (out.length) postMessage(new Uint8Array(out));
  out = [];
}

let step = 0;
pc.add_listener("serial0-output-byte", b => {
  if (ready) {
    // One message per burst, not per letter.
    if (out.push(b) === 1) setTimeout(flush, 4);
    return;
  }
  seen += String.fromCharCode(b);
  if (step === 0 && /[%#$] $/.test(seen)) {
    step = 1;
    seen = "";
    // Without echo, or the shell would repeat all of that back to us.
    type(0, "stty -echo; echo O''K\n");
  } else if (step === 1 && seen.includes("OK\r\n")) {
    step = 2;
    seen = "";
    type(0, SETUP.trim().replace("exec sh -l", "stty echo; exec sh -l") + "\n");
  } else if (step === 2 && seen.includes("READY\r\n")) {
    ready = true;
    seen = "";
    postMessage(enc.encode(HELLO));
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
setTimeout(() => ready || postMessage({ error: `it never got to a prompt. Its last words: ${seen.slice(-200)}` }), 60000);
