It runs in a browser now, phones included: [play it on itch.io](https://lost-donkey-games.itch.io/ttyrannosaurus-rtx).

## New: the browser version

- A real, small Linux in the page, on an emulated PC. It cannot touch the files on your computer.
- Draws with WebGPU, or WebGL2 where that is missing.
- On phones: on-screen keyboard, a row of extra keys, swipe to scroll.
- `upload`, or dropping files on the page, brings files in. `download` takes them out.
- The home folder and your save stay in that browser between visits. `factory-reset` brings back the original files.
- Tried in Edge and Firefox on Windows, and on a Samsung phone. Not yet tried in Safari, or on an iPhone or Mac.

## Changed everywhere

- Text that a full-screen program moves now glides to its new place instead of being rebuilt on every redraw.
- Scrolling back through the history slides the text, as scrolling down already did.
- Old errors no longer catch fire or count again when you scroll past them.
- Commands that do not exist are recognised in all common shells, and call off the black hole or meteor they had started.
- Programs that use the "repeat the last letter" code are drawn correctly.
- Black backgrounds let the sky through.

## Downloads

| File | For |
|---|---|
| `.zip` with `windows` in its name | Windows 10 or 11. Not signed: choose **More info**, then **Run anyway** |
| `.tar.gz` | Linux (beta, 64-bit PC) |
| `trtx-web.zip` | The browser version, to host yourself |
| `trtx-web-linux-source.tar` | Source code of the Linux in the browser version, as its licences require. You do not need it to play |

In the downloads the shell is your own. `rm` really deletes files. The meteor is extra.
