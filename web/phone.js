// Fingers and on-screen keyboards. Only does anything on phones and tablets.
export const phone = matchMedia("(hover: none) and (pointer: coarse)").matches;

const canvas = document.getElementById("trtx");
const box = document.createElement("textarea");
let ctrl = null;

/** Pretend that a real key was pressed. winit listens to the canvas, and cannot tell. */
function press(key) {
  const held = ctrl?.classList.contains("on") ?? false;
  const fire = (type, key, ctrlKey) => canvas.dispatchEvent(new KeyboardEvent(type, { key, ctrlKey, cancelable: true }));
  // winit hears about Ctrl one event late, so it has to go first, like on a real keyboard.
  if (held) fire("keydown", "Control", true);
  fire("keydown", key, held);
  fire("keyup", key, held);
  if (held) fire("keyup", "Control", false);
  ctrl?.classList.remove("on");
  return held;
}

// Phone keyboards do not say which keys were pressed. They change the text in a box, sometimes several letters at once,
// and take some back when they think better of it. So compare the box with what it said before. The spaces are there to
// be deleted: a keyboard does not bother to say Backspace when the box is empty.
const PAD = " ".repeat(40);
let before = PAD;

function clear() {
  box.value = before = PAD;
  box.setSelectionRange(PAD.length, PAD.length);
}

function typed(e) {
  const now = box.value;
  const [a, b] = [[...before], [...now]];
  let same = 0;
  while (same < a.length && a[same] === b[same]) same++;
  before = now;
  let done = false;
  for (let i = same; i < a.length; i++) press("Backspace");
  for (const c of b.slice(same)) {
    done = press(c === "\n" ? "Enter" : c) || c === "\n" || done;
  }
  // Not in the middle of a word: that would confuse the keyboard.
  if (done || (!e.isComposing && (now.length < 20 || now.length > 400))) clear();
}

/** A real keyboard, or a phone that does say. Letters and Backspace come through the box either way. */
function key(e) {
  if (e.isComposing || ["Unidentified", "Process", "Dead", "Backspace", "Shift", "Control", "Alt", "Meta", "CapsLock"].includes(e.key)) return;
  if (e.key.length === 1 && !e.ctrlKey) return;
  if (e.ctrlKey && e.key.toLowerCase() === "v") return;
  e.preventDefault();
  if (e.ctrlKey) ctrl.classList.add("on");
  press(e.key);
  clear();
}

/** The app says that a finger touched the text, rather than a button. */
export function tapped() {
  if (phone) box.focus({ preventScroll: true });
}

const KEYS = { Esc: "Escape", Tab: "Tab", Ctrl: null, "\u2190": "ArrowLeft", "\u2191": "ArrowUp", "\u2193": "ArrowDown", "\u2192": "ArrowRight", F1: "F1", F2: "F2" };

function addKeys() {
  const bar = document.getElementById("keys");
  let again;
  const stop = () => clearInterval(again);
  for (const [name, key] of Object.entries(KEYS)) {
    const b = document.createElement("button");
    b.textContent = name;
    if (!key) ctrl = b;
    b.onpointerdown = e => {
      // Keep the keyboard open.
      e.preventDefault();
      stop();
      if (!key) return b.classList.toggle("on");
      const go = () => { press(key); clear(); };
      go();
      if (key.startsWith("Arrow")) again = setTimeout(() => { again = setInterval(go, 80); }, 350);
    };
    b.onpointerup = b.onpointercancel = b.onpointerleave = stop;
    bar.append(b);
  }
  const b = document.createElement("button");
  b.textContent = "\u2328";
  b.setAttribute("aria-label", "Keyboard");
  b.onpointerdown = e => e.preventDefault();
  b.onclick = () => document.activeElement === box ? box.blur() : tapped();
  bar.append(b);
}

/** Stay above the keyboard. Most browsers make the page smaller. Some only say what is still visible. */
function makeRoom() {
  let guess = false;
  const fit = () => {
    const v = visualViewport;
    const part = innerWidth > innerHeight ? 0.4 : 0.55;
    document.body.style.height = guess ? `${Math.round(innerHeight * part)}px` : v.height < innerHeight - 1 && v.scale === 1 ? `${v.height}px` : "";
    scrollTo(0, 0);
  };
  const news = () => { guess = false; fit(); };
  visualViewport.addEventListener("resize", news);
  addEventListener("resize", news);
  box.addEventListener("focus", () => {
    const h = visualViewport.height;
    // Inside another page, like on itch.io, nobody may tell us. Guess where the keyboard ends.
    if (parent !== self) setTimeout(() => {
      if (document.activeElement !== box || visualViewport.height !== h) return;
      guess = true;
      fit();
    }, 700);
  });
  box.addEventListener("blur", news);
}

if (phone) {
  document.body.classList.add("phone");
  box.id = "box";
  for (const [k, v] of Object.entries({ autocapitalize: "none", autocomplete: "off", autocorrect: "off", spellcheck: "false", "aria-label": "Terminal" })) box.setAttribute(k, v);
  document.body.append(box);
  clear();
  box.addEventListener("input", typed);
  box.addEventListener("keydown", key);
  // The app wants this at every touch, which would close the keyboard.
  canvas.focus = () => {};
  addKeys();
  makeRoom();
}
