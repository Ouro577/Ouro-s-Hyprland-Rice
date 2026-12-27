# Change the bar

## Add your timetable

The bar can count down to the end of a lesson and the start of the next one. Make `~/.config/rice/timetable.json`:

```json
{
  "times": [["08:00", "08:45"], ["08:55", "09:40"], ["09:50", "10:35"]],
  "monday": ["Maths", "English", "Art"],
  "tuesday": ["", "Physics", "Sport"]
}
```

`times` holds the start and end of every slot. Each day lists its lessons in the same order; `""` is a free slot, and days off can be left out. Then:

```sh
systemctl --user restart rice-bar
```

## Add an entry to the search (Super + Space)

Add a line to `rows` in `src/bin/rice-command-palette`, then run `./install update --no-pull`:

```python
('Notes · open my notes', ['kitty', 'nano', str(Path.home() / 'notes.txt')]),
```

## Add a button

The buttons are in `src/rice-bar/src/bar.rs`. In `Bar::new`, right after the block that adds `term`, `files` and `code` to `left`:

```rust
let web = btn(BarOpts { icon: "\u{F059F}", align: "left", ..Default::default() });
web.set_hint("Browser");
web.on_click(|_| util::spawn(&["xdg-open", "https://duckduckgo.com"]));
left.append(&web.root);
```

Icons are Nerd Font codes from [nerdfonts.com/cheat-sheet](https://www.nerdfonts.com/cheat-sheet). Then:

```sh
./install update --no-pull
```

## Open a panel from a key or a script

```sh
rice-bar toggle audio     # audio network bluetooth settings power media code
rice-bar open settings cursor
desktop-panel display
```

As a key, in `~/.config/hypr/local.lua`:

```lua
hl.bind("SUPER + B", hl.dsp.exec_cmd("~/.local/bin/rice-bar toggle bluetooth"))
```

## Choose which music shows up

Gear → **Clock and media**. **Spotify app** and **Browser players** switch on their own.
