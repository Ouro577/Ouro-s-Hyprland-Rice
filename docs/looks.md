# Themes, cursors, wallpapers, fonts

## Change the theme

Gear → **Theme**, or `rice-theme set ember`. The bar, terminal, menus, notifications, window borders and lock screen change together. If you use VS Code or Claude Code, they follow too.

The **Wallpaper** theme takes its colours from your picture.

## Add a theme

1. Open `src/lib/rice/themes.py` and add a line to `THEMES`:

   ```python
   'mint': ('Mint', 'Dark green, fresh', '#101a17', '#e4f1ec', '#6fe0b5', 'dark', {}),
   ```

   In order: id, name, description, background, text, accent, `'dark'` or `'light'`, extras. `{'opacity': 0.55}` makes it see-through. All other colours are worked out from these three.

2. Add the same id, name and colours to `THEMES` in `src/installer/src/system.rs`, at the same place in the list, so the installer offers it.
3. Run `./install update --no-pull`, then `rice-theme set mint`.

## Cursor

Gear → **Cursor** picks the style and size. To add one, install it and open the page again:

```sh
sudo pacman -S capitaine-cursors    # from the Arch repos
```

Or unpack a downloaded cursor into `~/.local/share/icons/`. The folder needs a `cursors` folder inside.

In a terminal: `rice-cursor set Adwaita`, `rice-cursor size 32`. Apps that are already open may need a restart.

## Wallpaper

Put pictures (PNG, JPEG, WebP) in the `wallpaper` folder of this repository. Name them `1.png`, `2.png`, `3.png`: **Super + T** goes through them in that order and then starts again at 1.

To use another folder:

```sh
echo "$HOME/Pictures/walls" > ~/.config/rice/wallpaper-directory
```

## Terminal font and more

Put your own kitty settings in `~/.config/kitty/local.conf`. Updates never touch that file.

```conf
font_size 12
font_family FiraCode Nerd Font
```
