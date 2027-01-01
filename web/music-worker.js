// Rendering the soundtrack takes seconds, so it happens over here, with two helpers: one worker per stem.
import init, { compose, level } from "./trtx.js";
const part = +self.name;
const helpers = part ? [] : [1, 2].map(i => new Worker("music-worker.js", { type: "module", name: String(i) }));
const theirs = helpers.map(h => new Promise((done, fail) => { h.onmessage = e => done(e.data); h.onerror = fail; }));
await init();
const mine = compose(part);
if (part) postMessage(mine, [mine.buffer]);
else {
  // No helpers? Then we play their parts too.
  const stems = [mine, ...await Promise.all(theirs.map((t, i) => t.catch(() => compose(i + 1))))];
  helpers.forEach(h => h.terminate());
  const all = new Float32Array(mine.length * 3);
  stems.forEach((s, i) => all.set(s, i * mine.length));
  const score = level(all);
  postMessage(score, [score.buffer]);
}
