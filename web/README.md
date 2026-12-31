# The web version

The terminal, compiled to WebAssembly and drawn with WebGPU (or WebGL2 where that is missing), next to a real Linux in an emulated PC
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
| `web/phone.js` | on-screen keyboards, the row of extra keys, and staying above the keyboard |
| `web/shell-worker.js` | starts Linux, sets it up, and passes bytes along |
| `web/linux/` | a [Buildroot](https://buildroot.org) recipe for that Linux: kernel settings, programs, and files in `overlay/` |
| `web/music-worker.js` | renders the soundtrack, which takes seconds |

## Publishing

Linux, BusyBox, git and others in the image are GPL: whoever hands out the image has to offer its source too. So
**every release of `trtx-web.zip` needs `trtx-web-linux-source.tar`, from the same build, on the same GitHub release.**
The licence file in the zip points there.

What to test once it is on itch.io is in [RELEASING.md](../release/RELEASING.md).

## Files in and out

`~/files` is a folder shared with the page: v86's 9p file system, plugged in as a virtio card. Files dropped on the
page, or picked with `upload`, land there and are made executable. `download` leaves a copy there for the page to save,
packing folders first. The second serial cable carries the requests: see `overlay/etc/fit`, `overlay/usr/lib/ask-page`
and `shell-worker.js`. Everything stays on the visitor's computer.

Programs that people bring must be for 32-bit x86 Linux (i686) and statically linked, or built with musl. Scripts for
`sh` and `lua` work too.
