// Remembers the home folder between visits. It lives in v86's shared file system, and is saved in the browser's IndexedDB:
// one record that describes every file and folder, and one per file with what is in it.
// This reaches into v86's own objects, which is fine for as long as build.mjs pins the version.
const NAME = "trtx-home";
const DIR = 0o040000, FILE = 0o100000, TYPE = 0o170000;
const HEAVY = 4e6;

const done = r => new Promise((yes, no) => { r.onsuccess = () => yes(r.result); r.onerror = () => no(r.error); });
const finished = t => new Promise((yes, no) => { t.oncomplete = yes; t.onabort = t.onerror = () => no(t.error ?? new Error("not saved")); });

/** Two tabs would undo each other's work, so the first one to come gets to save. Resolves to whether that is us. */
function first() {
  if (!navigator.locks) return true;
  return new Promise(tell => {
    // Waits a moment, because after a reload the old page may not be quite gone.
    navigator.locks.request(NAME, { signal: AbortSignal.timeout(1500) }, () => {
      tell(true);
      return new Promise(() => {});
    }).catch(() => tell(false));
  });
}

export async function openHome() {
  const mine = await first();
  let db;
  try {
    const r = indexedDB.open(NAME, 1);
    r.onupgradeneeded = () => { r.result.createObjectStore("meta"); r.result.createObjectStore("data"); };
    db = await done(r);
    const t = db.transaction(["meta", "data"]);
    const [meta, keys, data] = await Promise.all([
      done(t.objectStore("meta").get("home")), done(t.objectStore("data").getAllKeys()), done(t.objectStore("data").getAll())]);
    return new Home(mine ? db : null, meta, new Map(keys.map((k, i) => [k, data[i]])), mine ? "" : "other tab");
  } catch (e) {
    console.warn("cannot keep files:", e);
    return new Home(null, null, new Map(), "no storage");
  }
}

class Home {
  /** `why` says why nothing will be saved, if that is so. */
  constructor(db, meta, data, why) {
    Object.assign(this, { db, meta, data, why });
    this.last = meta?.inodes ?? "";
    this.kept = new Set(data.keys());
    this.touched = new Set();
    this.when = 0;
    this.waited = 0;
    this.busy = null;
  }

  /** Before the PC starts: put everything back, and keep an eye on it from then on. */
  attach(fs) {
    this.fs = fs;
    if (this.meta) {
      const fresh = fs.get_state();
      try {
        const inodes = JSON.parse(this.meta.inodes);
        const files = inodes.flatMap((n, i) => (n[0] & TYPE) === FILE ? [[i, this.data.get(n[12]) ?? new Uint8Array(n[4])]] : []);
        fs.set_state([inodes, this.meta.lastId, files, fs.total_size, fs.used_size]);
      } catch (e) {
        console.error("the saved files make no sense:", e);
        fs.set_state([fresh[0].map(n => n.get_state()), ...fresh.slice(1)]);
      }
    }
    this.data = null;
    if (fs.inodes.length === 1) this.unpack();
    // Everything that changes a file ends up here.
    const set = fs.set_data;
    fs.set_data = (id, bytes) => {
      this.touched.add(id);
      this.when = performance.now();
      // v86 forgets to.
      fs.inodes[id].mtime = fs.inodes[id].ctime = Math.round(Date.now() / 1000);
      return set.call(fs, id, bytes);
    };
  }

  /** A new home folder, from a tar file. If that is missing, Linux copies its own, which takes longer. */
  unpack() {
    const { fs, fresh } = this;
    if (!fresh) return;
    const text = (at, n) => new TextDecoder().decode(fresh.subarray(at, at + n)).replace(/\0.*$/s, "");
    const number = (at, n) => parseInt(text(at, n), 8) || 0;
    for (let at = 0; at + 512 <= fresh.length && fresh[at];) {
      const size = number(at + 124, 12);
      const path = [text(at + 345, 155), text(at, 100)].filter(Boolean).join("/").replace(/^\.\/?|\/$/g, "");
      const kind = String.fromCharCode(fresh[at + 156]);
      const { parentid, name } = path ? fs.SearchPath(path) : {};
      let id = 0;
      if (kind === "5" && path) id = fs.CreateDirectory(name, parentid);
      if (kind === "0") {
        id = fs.CreateFile(name, parentid);
        fs.inodedata[id] = fresh.slice(at + 512, at + 512 + size);
        fs.inodes[id].size = size;
      }
      if (kind === "0" || kind === "5") {
        const n = fs.inodes[id];
        n.mode = (n.mode & TYPE) | number(at + 100, 8);
        n.ctime = n.atime = n.mtime = number(at + 136, 12);
      }
      at += 512 + Math.ceil(size / 512) * 512;
    }
  }

  start() {
    if (!this.db || this.timer) return;
    this.timer = setInterval(() => this.save(), 1000);
  }

  /** The files and folders that can still be reached, renumbered. Deleted ones leave gaps. */
  list() {
    const { inodes } = this.fs;
    const number = new Map([[0, 0]]);
    const ids = [0];
    // What `download` leaves for the page is not worth keeping.
    const entries = id => [...inodes[id].direntries].filter(([name]) => !name.startsWith(".out-"));
    for (const id of ids) {
      if ((inodes[id].mode & TYPE) !== DIR) continue;
      for (const [, to] of entries(id)) if (!number.has(to)) number.set(to, ids.push(to) - 1);
    }
    const all = ids.map((id, i) => {
      const n = inodes[id].get_state();
      if ((n[0] & TYPE) === DIR) {
        n[1] = entries(id).map(([name, to]) => [name, number.get(to)]);
        n[4] = 0;
      }
      n[2] = [];
      n[3] = 0;
      n[7] = i;
      // Reading a file is not news.
      n[9] = n[10];
      return n;
    });
    return { ids, all };
  }

  /**
   * Saves what is new, all of it or nothing. Linux may have created a file and not have told us yet what is in it, so
   * this asks it to hurry (`onsync`), and carries on when `synced` is called.
   */
  save(synced = false) {
    if (!this.db || this.busy) return;
    const { ids, all } = this.list();
    const inodes = JSON.stringify(all);
    const files = ids.filter(id => (this.fs.inodes[id].mode & TYPE) === FILE);
    const key = id => this.fs.inodes[id].qid.path;
    const news = files.filter(id => this.touched.has(id) || !this.kept.has(key(id)));
    if (inodes === this.last && !news.length) return;
    // Something big is still arriving. Do not save it over and over.
    const size = news.reduce((n, id) => n + this.fs.inodes[id].size, 0);
    if (size > HEAVY && performance.now() - this.when < 1000 && ++this.waited < 20) return;
    if (!synced) return this.onsync();
    this.waited = 0;
    this.touched.clear();
    const keys = new Set(files.map(key));
    this.busy = (async () => {
      try {
        const t = this.db.transaction(["meta", "data"], "readwrite");
        const end = finished(t);
        const data = t.objectStore("data");
        for (const id of news) data.put((this.fs.inodedata[id] ?? new Uint8Array(0)).slice(0, this.fs.inodes[id].size), key(id));
        for (const k of this.kept) if (!keys.has(k)) data.delete(k);
        t.objectStore("meta").put({ inodes, lastId: this.fs.qidcounter.last_qidnumber }, "home");
        await end;
        this.last = inodes;
        this.kept = keys;
        this.failed = false;
      } catch (e) {
        for (const id of news) this.touched.add(id);
        if (!this.failed) this.onfail?.(e);
        this.failed = true;
      } finally {
        this.busy = null;
      }
    })();
  }

  /** Forgets everything, and stops saving. */
  async forget() {
    if (this.why === "other tab") throw new Error(this.why);
    clearInterval(this.timer);
    await this.busy;
    const db = this.db;
    this.db = null;
    if (!db) return;
    const t = db.transaction(["meta", "data"], "readwrite");
    const end = finished(t);
    t.objectStore("meta").clear();
    t.objectStore("data").clear();
    await end;
  }
}
