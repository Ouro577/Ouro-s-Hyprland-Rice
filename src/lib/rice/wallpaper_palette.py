#!/usr/bin/env python3
"""Sample a wallpaper and publish a high-contrast palette for the bar."""
import json
import fcntl
import hashlib
import os
from pathlib import Path
import subprocess
import sys

HOME = Path.home()
STATE = HOME / '.local/state/rice'
CACHE = HOME / '.cache/rice/wallpaper-palettes'
VERSION = 2
from colorlab import derive as _derive
DEFAULT = _derive('#161618', '#ececee', '#3d8bfd', 'dark')


def luminance(rgb):
    values = [v / 255 for v in rgb]
    linear = [v / 12.92 if v <= .04045 else ((v + .055) / 1.055) ** 2.4 for v in values]
    return sum(a * b for a, b in zip(linear, (.2126, .7152, .0722)))


def color(rgb):
    return '#%02x%02x%02x' % tuple(max(0, min(255, round(v))) for v in rgb)


def sample(path):
    # RGB bytes avoid dependencies on Pillow and work for PNG, JPEG and WebP.
    data = subprocess.run(['magick', str(path), '-auto-orient', '-resize', '48x48!',
                           '-alpha', 'remove', '-depth', '8', 'rgb:-'],
                          capture_output=True, check=True, timeout=15).stdout
    pixels = [tuple(data[i:i + 3]) for i in range(0, len(data) - 2, 3)]
    if not pixels:
        return dict(DEFAULT)
    avg = sum(luminance(p) for p in pixels) / len(pixels)
    # Count broad hue buckets. Weight saturation so a small vibrant object
    # does not beat the dominant colors, but flat gray walls remain neutral.
    bins = {}
    for p in pixels:
        lo, hi = min(p), max(p)
        if hi - lo < 20:
            continue
        key = tuple(v // 32 for v in p)
        count, sums = bins.get(key, (0, [0, 0, 0]))
        bins[key] = (count + 1, [sums[i] + p[i] for i in range(3)])
    if bins:
        _, (count, sums) = max(bins.items(), key=lambda item: item[1][0] *
                              (1 + (max(item[1][1]) - min(item[1][1])) /
                               (item[1][0] * 255)))
        base = [v / count for v in sums]
    else:
        base = [190, 190, 190]
    # Scheme follows wallpaper brightness. Surfaces carry a whisper of the wallpaper hue;
    # the accent takes the hue at a fixed, readable lightness (neutral walls -> neutral accent).
    from colorlab import derive, oklch, to_oklch, rgb_hex, contrast
    light = avg > .55
    _, c, h = to_oklch(rgb_hex([v / 255 for v in base]))
    tint = min(c, 0.06) * 0.25
    bg = oklch(0.975 if light else 0.185, tint, h)
    fg = oklch(0.22 if light else 0.93, tint * 0.6, h)
    if c < 0.035:
        accent = oklch(0.40 if light else 0.82, 0.0, h)
    else:
        accent = oklch(0.55 if light else 0.78, max(0.09, min(c * 1.4, 0.16)), h)
        # keep accent usable as text on bg
        for _ in range(20):
            if contrast(accent, bg) >= 3.2:
                break
            L, cc, hh = to_oklch(accent)
            accent = oklch(L + (-0.03 if light else 0.03), cc, hh)
    return derive(bg, fg, accent, 'light' if light else 'dark')


def palette(path):
    if not path or not Path(path).is_file():
        return dict(DEFAULT)
    image = Path(path).resolve()
    stat = image.stat()
    key = hashlib.sha256(f'{VERSION}:{image}:{stat.st_size}:{stat.st_mtime_ns}'.encode()).hexdigest()
    saved = CACHE / (key + '.json')
    try:
        values = json.loads(saved.read_text())
        if all(name in values for name in DEFAULT):
            return values
    except (OSError, ValueError, TypeError, AttributeError):
        pass
    values = sample(image)
    try:
        CACHE.mkdir(parents=True, exist_ok=True)
        temp = CACHE / (key + f'.{os.getpid()}.tmp')
        temp.write_text(json.dumps(values, sort_keys=True) + '\n')
        os.replace(temp, saved)
    except OSError:
        pass  # A full or read-only cache must not prevent wallpaper changes.
    return values


def replace_changed(dest, data):
    try:
        if dest.read_text() == data:
            return
    except OSError:
        pass
    temp = dest.with_name(dest.name + f'.{os.getpid()}.tmp')
    temp.write_text(data)
    os.replace(temp, dest)


def publish(values):
    from themes import CONFIG, current, palette as theme_palette, apply, wallpaper_colors
    STATE.mkdir(parents=True, exist_ok=True)
    # Serialize wallpaper updates with clicks in Settings. Recheck selection
    # inside the lock so a completed fixed-theme choice cannot be overwritten.
    with (STATE / 'theme.lock').open('w') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if (CONFIG / 'theme').exists():
            name = current()
            if name == 'wallpaper':
                apply(name, values=values)
                return values
            values = theme_palette(name)
        replace_changed(STATE / 'palette.json', json.dumps(values, sort_keys=True) + '\n')
    return values


def write(path):
    return publish(palette(path))


if __name__ == '__main__':
    try:
        print(json.dumps(write(sys.argv[1] if len(sys.argv) > 1 else None)))
    except (OSError, subprocess.SubprocessError, ValueError) as exc:
        print(f'Wallpaper palette: {exc}', file=sys.stderr)
        sys.exit(1)
