TTYrannosaurus RTX (Linux beta)
A terminal emulator where every character is a 3D object.

START     Unpack the folder somewhere it can stay, then run ./trtx in it.
          It needs a 64-bit PC, a working Vulkan or OpenGL driver, and ALSA
          (or PipeWire's stand-in for it), which desktop distros have.

WARNING   The shell is real. rm really deletes files. The meteor is extra.

HELP      Ctrl+Shift+Space opens a menu of everything.
          Drag to select text. Ctrl+Shift+C copies, Ctrl+Shift+V pastes.
          Right-click copies what is selected, or pastes.
          Ctrl+Shift+Q changes graphics quality, and is remembered.
          ./trtx --quality auto goes back to timing your graphics card.
          Ctrl+Shift+S mutes the orchestra.
          Ctrl+Shift+A is calm mode, for when you have work to do.
          ./trtx --help lists every option.

IN A TAB  ./trtx --sixel runs it inside your terminal, if that can show sixel
          images, as Konsole and foot can. In Ghostty and kitty, use ./trtx --kitty.
          Both are experimental. F12 opens the menu.

SAVES     ~/.local/share/TTYrannosaurusRTX/save.txt holds counters and
          unlocks, never your commands. To uninstall, delete that folder
          and this one.

BUGS      This is the first Linux version. If something breaks, please say
          which distro, desktop and graphics card you have.

https://github.com/Knight-Of-Rueful-Countenance/ttyrannosaurus-rtx
