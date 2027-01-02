# Releasing

## Before the first release

- [ ] Make the GitHub repo public. While it is private, nobody else can see its releases or the README's download link.
- [ ] Try the zip on a PC with a real graphics card, and on one without Rust or Visual Studio.
- [ ] Try the Linux archive on a real Linux PC with a graphics card (copy, paste, sound, resizing, closing).
- [ ] Make the itch.io page (below).

## Every release

1. Raise `version` in `Cargo.toml` and run `cargo test`, which updates `Cargo.lock` too. Commit and push.
2. Check the zip: `powershell -ExecutionPolicy Bypass -File tools\package.ps1`. It lands in `target\dist`.
   For Linux, run `bash tools/package.sh` on Linux or in WSL.
   For the web, `node web/build.mjs`. If anything in `web/linux` changed: `sh web/linux/build.sh` before it, and again with `--source`.
3. Tag it with the same version and push the tag: `git tag v0.0.67`, then `git push origin v0.0.67`.
4. GitHub Actions tests, builds and leaves a **draft** release. Do not make the release by hand first. The "Source code" files are GitHub's own and cannot be removed. Download its zip and `.tar.gz`, play them, then publish.
   Paste in `release/notes-<version>.md`, and add `trtx-web.zip` and `trtx-web-linux-source.tar` before publishing.
5. Upload the same files, `trtx-web-linux-source.tar` included, to itch.io and post `release/devlog-<version>.html`.

## The web version on itch.io

The real page is already public, so test on a second, throwaway project that stays a draft. itch.io runs the game in a frame on
another domain, which can forbid things that work on localhost.

Uploading:

- [ ] Set "Kind of project" to HTML. The real page says Downloadable, and needs the same change when this goes live.
  Check that the Windows and Linux downloads are still offered there.
- [ ] Upload `target/trtx-web.zip` and tick "This file will be played in the browser".
- [ ] Upload `trtx-web-linux-source.tar` from the same build here too, with no platform ticked, and put it on the matching
  GitHub release. GPLv2 asks for the source in the same place as the program, so each page that has the zip needs it.
- [ ] Choose a frame size where the text is readable, and turn on the fullscreen button.

Most likely to be blocked by the frame:

- [ ] `ping example.com` gives times, not "no answer".
- [ ] `upload` opens the file picker, and the file shows up in `~/files`.
- [ ] Dropping a file on the page works too.
- [ ] `download README.txt` saves a file.
- [ ] Copy and paste work, both ways.
- [ ] Amber, skins and a new file in `~` are still there after a reload, and after closing the browser.
- [ ] They are still there after uploading a new version of the zip. `factory-reset` brings back the original files.

Everything else:

- [ ] It starts, and the Linux prompt appears. Note how long the first visit takes: about 9 MB has to download.
- [ ] Typing works straight away or after one click, and the arrow keys and space do not scroll the itch.io page.
- [ ] F1 opens the menu, F2 dismisses, and Ctrl+C stops `sleep 60`.
- [ ] Sound starts at the first key or click, and the music a few seconds later.
- [ ] Fullscreen fills the screen and the text fits it, going in and coming out.
- [ ] `invaders`, `sl`, `clear`, a command that does not exist, and `git push --force` in `extinction` look right.
- [ ] The frame rate is fine with the itch.io page around it.

Never tried anywhere yet:

- [ ] Chrome, Firefox and Safari. Only Edge, and Firefox on Windows, have been tried. Browsers without WebGPU use
  WebGL2 instead, which should look the same but can take some 15 seconds to start on Windows.
- [ ] A phone, with "Mobile friendly" on. Leave it off if it is no use there. Try Firefox as well as Chrome: Firefox for
  Android has no WebGPU, and Chrome refuses it on some chips, such as Samsung's Xclipse. Both should use WebGL2.
  Works on a Samsung phone: starts at once, 60 to 120 fps, keyboard, swipe typing, autocorrect, Backspace, Ctrl+C,
  `ping`, `upload` and `download`. Still to check:
  - Swiping scrolls, the buttons and menu work by touch, and sound starts.
  - How warm it gets after ten minutes.
  - An iPhone.
- [ ] Set the orientation to portrait on itch.io. Sideways, the keyboard leaves about 1.5 cm for the terminal.
- [ ] A computer with a real graphics card.

## The itch.io page

| Setting | Value |
|---|---|
| Kind of project | HTML, from 0.0.68 on. Mobile friendly, portrait, fullscreen button on |
| Upload | The zip from the GitHub release, ticked as Windows, the `.tar.gz`, ticked as Linux, `trtx-web.zip`, ticked as played in the browser, and `trtx-web-linux-source.tar`, with nothing ticked |
| Tagline | A real terminal where every letter is a 3D object and the cursor is a dinosaur |
| Price | To decide: no payments, or free with donations |
| Generative AI | Yes for code. Music and sound come from that code |
| Description | Paste `itch.html` through the `<>` view. It does not read Markdown |
| Tags | To decide, up to 10 |
| Visibility | Draft until it has been checked, then Public |

## Pictures

The cover, banner and background are in `release/art`. The game draws them itself (`src/sim/poster.rs`). To redo one:

    echo wait 0.5 > art.txt
    echo art cover cover.png >> art.txt
    trtx --script art.txt --size 630x500 --quality 4 --mute

Sizes: cover 630x500, banner 2560x720, background 3840x2160 (use `--quality 0` for that one, it is only sky).
The background was then saved as a JPEG, because the PNG is 6 MB. Its settings: repeat none, align centre, fixed.
itch.io never scales it, so the page uses `background-2560.jpg`, the same picture made smaller to fit ordinary screens.

The screenshots are in `release/screenshots`, 1280x720, numbered in the order to upload them. They were taken with `--script` and a made-up save file.

## The trailer and the GIF

`release/trailer` has the scripts. The game films itself: the `film` command in `--script` mode saves every frame at 60 a second,
however long each takes to draw, and the sound effects next to it. In that folder, after `cargo build --release`:

    pip install pillow numpy imageio-ffmpeg
    python run.py 2 2560x1440      # film every take: about 15 minutes and 2 GB
    python cards.py
    python make.py                 # trailer.mp4
    python gif.py                  # demo.gif, which the README shows from release/demo.gif

The trailer itself is too big for git, so keep a copy. `thumbnail.jpg` and `description.txt` are for YouTube.
