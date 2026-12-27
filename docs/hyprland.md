# Keys, monitors, autostart, window rules

Your own settings go in `~/.config/hypr/local.lua`. Make the file if it is not there. It loads last, so it wins, and updates never touch it. Do not edit `hyprland.lua`: an update replaces it (the backup keeps your version).

Hyprland reloads when you save. If something is wrong, `hyprctl configerrors` says where.

## Add a key

```lua
hl.bind("SUPER + B", hl.dsp.exec_cmd("firefox"))
hl.bind("SUPER + SHIFT + B", hl.dsp.exec_cmd("firefox --private-window"))
```

To replace a key the rice already uses, free it first:

```lua
hl.unbind("SUPER + X")
hl.bind("SUPER + X", hl.dsp.exec_cmd("zeditor"))
```

`wev` (`sudo pacman -S wev`) shows the name of any key you press.

## Add a monitor

Plug it in, click the screen icon in the bar, and choose **Mirror laptop** or **Extend right**. The choice is remembered for that connector.

For anything else, such as an exact place or refresh rate:

```lua
hl.monitor({ output="DP-1", mode="2560x1440@144", position="-2560x0", scale=1 })
```

`hyprctl monitors all` lists names and modes. The scale of the main screen is in the installer under **Settings**.

## Start an app at login

```lua
hl.on("hyprland.start", function()
    hl.exec_cmd("discord --start-minimized")
end)
```

The terminals that open on workspace 1 come from `~/.config/hypr/session.lua`. Spotify opens too, unless **Clock and media → Spotify app** is off.

## Make a window float or stay on a workspace

```lua
hl.window_rule({ name="calc", match={ class="^org.gnome.Calculator$" }, float=true, size={ 400, 600 } })
hl.window_rule({ name="chat", match={ class="^discord$" }, workspace="4 silent" })
```

`hyprctl clients` shows the class of every open window.

## Keyboard layout and touchpad

```lua
hl.config({ input = { kb_layout = "pl", touchpad = { natural_scroll = true } } })
```

## Lock screen and sleep

The screen turns off after 15 minutes. Locking by itself is off. To lock after 5 minutes, add this to `~/.config/hypr/hypridle.conf` and log in again:

```conf
listener {
    timeout = 300
    on-timeout = loginctl lock-session
}
```

This file belongs to the rice, so an update puts the original back. The same goes for `hyprlock.conf`, the look of the lock screen. To keep a change for good, make it in `src/config/hypr` instead and run `./install update --no-pull`.
