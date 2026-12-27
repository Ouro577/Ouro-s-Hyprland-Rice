# Backups

Before every install, update, restore and uninstall, the installer saves:

- every file it is about to change, and a note of the ones that did not exist
- full copies of the usual desktop folders in `~/.config` (Hyprland, Waybar, Eww, AGS, Dunst, Rofi, Kitty and more), each up to 300 MB
- which services were on, and the cursor, font and theme settings

They are in `~/.local/state/rice/snapshots`, one folder per date. `original` is the backup made by the first version of this rice, if you had it.

## Save, list, go back

Use **Backups** in `./install`, or:

```sh
./install snapshot
./install list
./install restore 2026-01-31_18-20-00
```

Going back saves the present state first, so it can be undone the same way. Log out and in afterwards.

## Remove the rice

`./install uninstall` brings back the desktop from before the rice was installed. It leaves packages, wallpapers and this folder alone.

## Take out one file by hand

Backups are plain folders:

```sh
cd ~/.local/state/rice/snapshots
ls
cp -r 2026-01-31_18-20-00/folders/.config/waybar ~/.config/
```

`files` has what the installer changed, `folders` the full copies.

## Free some space

Old backups are never deleted for you. You can delete any dated folder, but keep the first one: Uninstall needs it.

## Good to know

- If a folder such as `~/.config/hypr` is a link into your dotfiles, the link is saved and replaced. Your dotfiles are never written to.
- Backups contain your configs, so do not publish them.
