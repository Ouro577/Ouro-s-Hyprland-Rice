# Fix something

Start with these two. They change nothing.

```sh
./install check    # packages and services
rice-doctor        # the running desktop, with recent warnings
```

| Problem | Try |
| --- | --- |
| No bar | `systemctl --user restart rice-bar`, then `journalctl --user -u rice-bar -b` |
| Red Hyprland error at the top | `hyprctl configerrors`; often a typo in `~/.config/hypr/local.lua` |
| Install says a package gives 404 | `sudo pacman -Syu`, then run it again |
| Colours look half changed | `rice-theme set glass`, then restart the app |
| No wallpaper | put a picture in the `wallpaper` folder and press Super + T |
| Everything is too big or small | `./install`, **Settings**, **Screen scale** |
| No sound | volume icon, pick another **Output** |
| Power mode buttons do nothing | `sudo systemctl enable --now power-profiles-daemon` (not with TLP) |
| Screen sharing is black | log out and in; check `systemctl --user status xdg-desktop-portal-hyprland` |
| Super + R opens Rofi | that is the fallback; install `vicinae` from the AUR for the full launcher |

## The desktop does not start at all

Press Ctrl + Alt + F3, log in, and go back to the last good backup:

```sh
cd ~/rice
./install list
./install restore NAME
```
