# TTYrannosaurus RTX

A terminal emulator where every character is a 3D object. It runs a real shell. It should not.

![Typed letters land with a thud, cls opens a black hole, and git push --force calls six meteors](release/demo.gif)

## Getting it

It is free, here or on [itch.io](https://lost-donkey-games.itch.io/ttyrannosaurus-rtx), which has the trailer and comments.

**Windows 10 or 11:** download the zip from
[Releases](https://github.com/Knight-Of-Rueful-Countenance/ttyrannosaurus-rtx/releases), unzip it somewhere it
can stay, and run `trtx.exe`. It is not signed, so Windows may object: choose **More info**, then **Run anyway**.

**Linux (beta, 64-bit PC):** download the `.tar.gz` from the same page, unpack it and run `./trtx`. It works on X11 and
Wayland and needs a Vulkan or OpenGL driver.

The shell is real. `rm` really deletes files. The meteor is extra.

    trtx                      # PowerShell (your own shell on Linux), your GPU is timed to pick a quality
    trtx --quality 4          # 5090 mode
    trtx --quality auto       # forget the quality you picked from the menu, and time the GPU again
    trtx -- cmd.exe           # some other shell

Or build it with [Rust](https://rustup.rs): `cargo run --release`, with any options after `--`.
On Linux that also needs a C compiler, `pkg-config` and the ALSA headers (`libasound2-dev` or `alsa-lib-devel`).

`--help` lists every option.

## Finding things

**Ctrl+Shift+Space** opens a menu of everything, with shortcuts. The same menu is behind the **?** button
in the bottom right, next to calm mode, sound, eggs, your inventory, the shop, the pass and the leaderboard. Hover for names.

New players get a short tutorial from the dinosaur (Ctrl+Shift+X skips it), and a few hints that each
appear once. An open menu borrows the arrow keys, Enter and Esc; typing anything else closes it and goes
to the shell.

Drag to select text, double-click for a word, or triple-click for a line. **Ctrl+Shift+C** copies it, or the whole
screen if nothing is selected, and **Ctrl+Shift+V** pastes. Right-click (two fingers on a touchpad) copies if something
is selected and pastes if not. Ctrl +/- changes text size. The mouse wheel scrolls back.
Programs that use the mouse themselves, such as `htop`, get it. Hold Shift to select text there anyway.

## Inside Windows Terminal

    trtx --install-tab     # adds it to the new tab menu; --uninstall-tab removes it
    trtx --sixel           # or just run it in the current tab

Works by printing every frame as a sixel image. Needs Windows Terminal 1.22 or newer.
Windows Terminal keeps the Ctrl+Shift shortcuts for itself, so **F1** opens the menu, **F1 then a letter** picks
from it, and **F2** closes ads and skips the tutorial. The mouse works: drag to select, then **Ctrl+C** to copy
(with nothing selected it interrupts, as usual). Holding Shift selects the terminal's own way, which gets you
nothing, as there is no text, only a picture of some. Smaller windows are faster. Moving `trtx.exe` means running
`--install-tab` again.

### Inside a Linux terminal (experimental)

`./trtx --sixel` works in terminals that can show sixel images. Tested in Konsole, foot and xterm (`xterm -ti vt340`).
**F12** opens the menu here, because many terminals keep F1 for their own help. The rest is as above, without
`--install-tab`. If you see only the edges of things, set `TRTX_SIXEL_WHOLE=1`, which Konsole gets automatically.

#### Ghostty and kitty

`./trtx --kitty` does the same with the kitty graphics protocol, for terminals without sixel. It shows every
colour instead of 256 at a time. Tested in Ghostty 1.4. If the line at the top says `KITTY SHARED`, frames are handed over in memory, which is the
fast way. `KITTY DIRECT` means the terminal cannot reach that memory (over SSH, or from a sandbox such as Flatpak), so every
frame is sent as text.

The orchestra does not care which tab you are looking at. It keeps playing from the background, and every
extra tab brings its own orchestra, none of them in time with the others. This is a feature. `--mute` starts
a tab silent.

## Pictures

Programs that use the kitty graphics protocol can show still images, so `kitten icat dinosaur.png` hangs a picture among
the letters. It scrolls along, and `clear` takes it down. Programs that print sixels work too, such as `img2sixel` and
ImageMagick's `convert dinosaur.png sixel:-`. On Windows that takes the `conpty.dll` and `OpenConsole.exe` that come with the download,
as the console in Windows throws pictures away before we see them. No animations yet either.

This also means that `trtx --kitty` (or `--sixel`) runs inside TTYrannosaurus RTX, and inside that one, and so on. **F12** and **F2** go to
the one you are typing in, and clicks go to whichever cookie is under the mouse. Each has its own dinosaur, cookie and orchestra. Nobody
has found the bottom yet.

In the web version, type `trtx`. The Linux in there has no GPU, so the page draws the inner ones on yours, and the bottom is
six levels down. They share one orchestra, and each keeps its own Amber. `exit` goes back up.

## Things that happen

- Typed letters fall from orbit. Backspaced letters explode. Fast typing builds a combo.
- `cls` opens a black hole. `rm` calls a meteor. `git push` launches the line; `--force` calls six meteors.
- Errors catch fire. There is a trombone.
- The bell is a disco. After 45 idle seconds, gravity is switched off.
- The cursor is a dinosaur.

All of it is decoration: effects react to what is on screen and never change what the shell runs.

## Player retention

- **No real money, ever.** Amber comes from typing, quests, daily streaks, ads and the cookie. The
  BUY PREMIUM button plays a trombone.
- **Discovery quests** in the Extinction Pass pay 60 Amber each for trying features.
- **Fossil Pulls:** 70% common, 22% rare, 7% epic, 1% legendary. The 90th pull without a legendary
  is always Comic Sans. Duplicates pay a partial refund and leave your outfit alone.
- **The inventory** (Ctrl+Shift+I) has every dinosaur, letter material, meteor, font, sky and sound on one set
  of shelves. Pick what to wear, or look at the silhouettes of what you cannot have yet. Works in calm mode.
- **Weekly leagues** (Ctrl+Shift+L) rank the week's XP against nine rivals, one of whom is a rock. The top three
  go up a league and last place goes down. `xX_grep_Xx` is always just ahead of you. Reporting him gives him 50 XP.
  The rivals are made up on your own machine; nothing is sent anywhere.
- **The Shoppe** sells skies and typing sounds from 500 to 65,000,000 Amber.
- **The cookie** (bottom right) pays 0.2 Amber a click, more with upgrades. Bakers only work while
  the terminal is open. Golden cookies appear for 13 seconds every few minutes.
- **Streaks:** miss a day and the dinosaur dies. Revive him, or grieve for 25 commands.
- **The starter pack** is 99% off, at every launch. It was never 80,000 Amber. It costs 800 and contains 500 Amber,
  an egg and some gravel. Typing closes it.
- **Limited-time events** give bonus XP for one command, which changes daily. They always end in under five
  minutes and never end.
- **Guilt:** the dinosaur counts the days since you last ran `sudo`, committed, deleted something, clicked the cookie
  or hatched an egg. He brings it up when you pause. Typing sends him away.
- **Ads** are for games that do not exist, appear every 40 commands, and never appear over
  full-screen apps. Typing still reaches the shell while one is open.
- Calm mode hides all of it.

Progress lives in `%APPDATA%\TTYrannosaurusRTX\save.txt`, or `~/.local/share/TTYrannosaurusRTX/save.txt` on Linux:
counters, unlocks and how your GPU did, never commands.
The dinosaur's day counts are in there too.
With two windows open, the last one to save wins.

## Honest technical notes

- "RTX" is screen-space path tracing in a fragment shader. It bounces real rays, but only off what is
  visible, and it does not use RT cores. 5090 mode is 128 samples x 6 bounces at 4x supersampling.
- The soundtrack is an original 24-bar piece synthesized at startup (`src/music.rs`).
  `--export-music out.wav` saves it.
- `cargo test` checks the odds, pity, streaks, saves and economy, including that the top shelf takes
  a perfect player months.
- No mouse reporting or IME input.
- `--script file.txt` runs a windowless session and saves PNGs; commands are listed in `src/headless.rs`.

## Licence

[MIT](LICENSE). The downloads also carry the licences of everything they are built from. The Linux and
web versions include the fonts DejaVu Sans Mono, Comic Neue and Noto Emoji; their licences are in `assets/fonts`.
