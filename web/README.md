# The web version

The terminal, compiled to WebAssembly and drawn with WebGPU, next to a real Linux in an emulated PC
([v86](https://github.com/copy/v86)). They talk over a virtual serial cable. Linux is not where the graphics happen: it
has no GPU in there.

    node web/build.mjs           # target/web-dist, and target/trtx-web.zip for itch.io
    node web/build.mjs --serve   # the same, then http://localhost:8065

Needs `rustup target add wasm32-unknown-unknown` and the `wasm-bindgen` program, in the version `Cargo.lock` has.

| File | Job |
|---|---|
| `src/web.rs` | what the page has to provide: shell, clipboard, save, music |
| `web/trtx-web.js` | the page's half of that |
| `web/shell-worker.js` | starts Linux, sets it up, and passes bytes along |
| `web/music-worker.js` | renders the soundtrack, which takes seconds |

## Before publishing

- `linux.bin` is the demo image from copy.sh. Linux and BusyBox are GPL, so whoever hands out the image must
  also offer its source. Build our own with [Buildroot](https://buildroot.org), whose `make legal-info` collects it.
- Ship the licences of v86 (BSD), SeaBIOS (LGPL) and the Rust crates with it.
