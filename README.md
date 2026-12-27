# Nestea's Rice

A Hyprland desktop for Arch Linux: a small bar written in Rust, twelve themes that recolour everything at once, and an installer that saves your old setup before it touches anything.

![The bar with Quick settings open](docs/preview.png)

## Install

```sh
git clone https://github.com/Ouro577/Nestea-s-Hyprland-Rice.git ~/rice
cd ~/rice
./install
```

Arrow keys move, Enter picks, Esc goes back. The installer:

1. shows what it will do and asks
2. installs missing packages with `sudo pacman`
3. builds the bar, before touching any of your files
4. saves your current desktop
5. writes the rice and checks that Hyprland accepts it
6. puts your old desktop back by itself if any of that fails

Keep the folder afterwards; updates and the wallpaper folder use it. To look first and change nothing, run `./install --dry-run`.

You need Arch or something based on it, with Hyprland 0.55 or newer (the config is Lua). On other systems, install the packages yourself and use `--no-packages`.

## Your old rice is safe

Every install, update, restore and uninstall first saves the desktop to `~/.local/state/rice/snapshots`. That includes other bars and launchers such as Waybar, Eww, AGS, Dunst and Wofi. Go back any time from **Backups** in the menu, or remove everything with **Uninstall**. More in [backups](docs/backups.md).

## Keys

| Keys | What it does |
| --- | --- |
| Super + Space | search every action |
| Super + R | open an app |
| Super + Q / E / X | terminal / files / VS Code |
| Super + C | close the window |
| Super + F / V / P | fullscreen / float / pin |
| Super + 1 to 9 | go to a workspace (add Shift to bring the window) |
| Super + arrows | move focus (Shift moves the window, Alt resizes it) |
| Super + T | next wallpaper |
| Super + L | lock |
| Super + Shift + S, Print | screenshot of an area, of the screen |
| Super + Shift + V | clipboard history |
| Super + Shift + Esc | power menu |
| F4 | let the volume go past 100% |
| F5 / F6 | previous / next song |

## Tutorials

| I want to... | Read |
| --- | --- |
| connect headphones, a mouse, a keyboard or a controller | [Bluetooth](docs/bluetooth.md) |
| join Wi-Fi, use my phone's hotspot | [Wi-Fi](docs/wifi.md) |
| change or add a theme, cursor, wallpaper or font | [Looks](docs/looks.md) |
| add keys, monitors, autostart apps, window rules | [Hyprland](docs/hyprland.md) |
| add a bar button, a search entry or my school timetable | [Bar](docs/bar.md) |
| go back to an older setup | [Backups](docs/backups.md) |
| fix something | [Troubleshooting](docs/troubleshooting.md) |

There is also a short tour: Quick settings (the gear) → **Tutorial**.

## Without the menu

```sh
./install install --yes --theme ember --clock 24h
./install update
./install check
./install snapshot
./install list
./install restore NAME
./install uninstall
./install --help
```

## What is where

| Folder | Inside |
| --- | --- |
| `src/config` | config files, laid out like `~/.config` |
| `src/bin` | commands, installed to `~/.local/bin` |
| `src/lib/rice` | themes, panel data, hotspot and Wi-Fi login helpers |
| `src/rice-bar` | the bar (Rust, GTK 4) |
| `src/native` | small C++ helpers for status and key presses |
| `src/installer` | the installer (Rust) |
| `src/systemd` | user services |
| `src/power`, `src/power-patterns` | optional extras that need root, never run by the installer |
| `wallpaper` | your pictures; git ignores them |

Tests: `python3 -m unittest discover tests`, and `cargo test` in `src/installer` and `src/rice-bar`.

## Your data stays yours

Wi-Fi passwords stay in NetworkManager and Bluetooth keys in BlueZ. Personal settings live in `~/.config/rice`, `~/.config/hypr/local.lua` and `~/.config/kitty/local.conf`, outside this folder, so a commit cannot pick them up. A test also looks for home paths, e-mail addresses and device addresses in everything git would publish.
