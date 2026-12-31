# The web version

The terminal, compiled to WebAssembly and drawn with WebGPU, next to a real Linux in an emulated PC
([v86](https://github.com/copy/v86)). They talk over a virtual serial cable. Linux is not where the graphics happen: it
has no GPU in there.

    sh web/linux/build.sh            # first, on Linux or in WSL: the Linux image
    sh web/linux/build.sh --source   # its licences, and target/trtx-web-linux-source.tar
    node web/build.mjs           # target/web-dist, and target/trtx-web.zip for itch.io
    node web/build.mjs --serve   # the same, then http://localhost:8065

Needs `rustup target add wasm32-unknown-unknown` and the `wasm-bindgen` program, in the version `Cargo.lock` has.

| File | Job |
|---|---|
| `src/web.rs` | what the page has to provide: shell, clipboard, save, music |
| `web/trtx-web.js` | the page's half of that |
| `web/shell-worker.js` | starts Linux, sets it up, and passes bytes along |
| `web/linux/` | a [Buildroot](https://buildroot.org) recipe for that Linux: kernel settings, programs, and files in `overlay/` |
| `web/music-worker.js` | renders the soundtrack, which takes seconds |

## Publishing

Linux, BusyBox, git and others in the image are GPL: whoever hands out the image has to offer its source too. So
**every release of `trtx-web.zip` needs `trtx-web-linux-source.tar`, from the same build, on the same GitHub release.**
The licence file in the zip points there.
