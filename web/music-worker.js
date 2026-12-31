// Rendering the soundtrack takes seconds, so it happens over here.
import init, { render_music } from "./trtx.js";
await init();
const all = render_music();
postMessage(all, [all.buffer]);
