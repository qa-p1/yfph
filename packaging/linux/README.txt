yfph: your phone is the hardware your computer is missing

Start it:             ./yfph
The command line:     bin/yfph, for example: bin/yfph start webcam

It can stay in any folder. The first time yfph asks for your password when it adds its camera, or
the pointer and keys, and "Undo" under Settings takes each of them away again. Do that before you
remove this folder.

It uses libraries that most desktops have. If it does not start, a terminal says which one is missing:
  Debian, Ubuntu, Mint   take the .deb instead, it brings them along
  Fedora                 sudo dnf install gtk3 libsecret alsa-lib
  Arch                   sudo pacman -S gtk3 libsecret alsa-lib

Your settings are in ~/.local/share/io.github.qap1.yfph. Removing this folder leaves them alone.

https://github.com/qa-p1/yfph
