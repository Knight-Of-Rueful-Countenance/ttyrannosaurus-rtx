# TTYrannosaurus RTX

A terminal emulator where every character is a 3D object. It runs a real shell. It should not.

    cargo run --release                      # PowerShell, quality judged by your GPU
    cargo run --release -- --quality 4       # 5090 mode
    cargo run --release -- -- cmd.exe        # some other shell

`--help` lists every option.

## Keys (Ctrl+Shift+...)

| Key | Does |
|---|---|
| Q | Cycle quality: POTATO, GAMER, RTX ON, RTX ONNER, 5090 |
| M | Cycle material: chrome, gold, glass, meat, sensible matte |
| A | Calm mode: no animation, strings and choir only |
| S / O | Toggle all sound / just the orchestra |
| C / V | Copy the whole screen / paste |
| K / B / E | Meteor / black hole / earthquake, on demand |

Ctrl +/- changes text size. The mouse wheel scrolls back.

## Things that happen

- Typed letters fall from orbit. Backspaced letters explode. Fast typing builds a combo.
- `cls` opens a black hole. `rm` calls a meteor. `git push` launches the line; `--force` calls six meteors.
- Errors catch fire. There is a trombone.
- The bell is a disco. After 45 idle seconds, gravity is switched off.
- The cursor is a dinosaur.

All of it is decoration: effects react to what is on screen and never change what the shell runs.

## Honest technical notes

- "RTX" is screen-space path tracing in a fragment shader. It bounces real rays, but only off what is
  visible, and it does not use RT cores. 5090 mode is 128 samples x 6 bounces at 4x supersampling.
- The soundtrack is an original 24-bar piece synthesized at startup (`src/music.rs`).
  `--export-music out.wav` saves it.
- No mouse reporting, text selection or IME input.
- `--script file.txt` runs a windowless session and saves PNGs; commands are listed in `src/headless.rs`.
