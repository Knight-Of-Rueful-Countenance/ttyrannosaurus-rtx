It can show pictures now, and run inside itself. Nobody asked for the second one.
[Play it in your browser](https://lost-donkey-games.itch.io/ttyrannosaurus-rtx), or download it below.

## New

- **Pictures among the letters.** Programs that print images by the kitty graphics protocol or as sixels can show them. They scroll
  with the text, and `clear` takes them down. Still pictures only.
- **It runs inside itself.** Run `trtx --sixel` or `trtx --kitty` inside TTYrannosaurus RTX. In the browser, type `trtx`, up to
  six levels deep. You can click the inner cookies.
- **`--kitty`**, for running it inside Ghostty or kitty: every colour instead of 256, and faster than `--sixel`. Linux, experimental.
- **The graphics quality picks itself.** In the downloads, your GPU is timed at the first start and when the window changes size. What you pick from the
  menu is remembered, and `--quality auto` starts over.
- **Programs can use the mouse**, such as `htop`. Hold Shift to select text there.

## Fixed

- The poop meteor and the trophy on the leaderboard button were hollow squares in the Linux and browser versions. Those now
  bring an emoji font along, so emoji in the terminal work there too.
- Closing the terminal around `--sixel` on Linux ends it cleanly.

## Good to know

- The Windows zip has two new files, `conpty.dll` and `OpenConsole.exe`. They are a newer Windows console, by Microsoft, and have
  to stay next to `trtx.exe`. Without them everything works except pictures.
- On Windows, kitty pictures disappear when you resize the window. Sixel ones stay.
- Tried on Windows 11, Bazzite Linux, and in Edge and Firefox. `trtx` inside `trtx` runs at
  60 fps on a phone, six levels deep. Not tried: Windows 10, Safari, Macs and iPhones.

## Downloads

| File | For |
|---|---|
| `.zip` with `windows` in its name | Windows 10 or 11. Not signed: choose **More info**, then **Run anyway** |
| `.tar.gz` | Linux (beta, 64-bit PC) |
| `trtx-web.zip` | The browser version, to host yourself |
| `trtx-web-linux-source.tar` | Source code of the Linux in the browser version, as its licences require. You do not need it to play |

In the downloads the shell is your own. `rm` really deletes files. The meteor is extra.
