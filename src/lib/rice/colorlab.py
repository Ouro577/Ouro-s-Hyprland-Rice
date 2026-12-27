"""OKLCH colour math + palette derivation for rice themes (no dependencies)."""
import math


def hex_rgb(h):
    h = h.lstrip('#')[:6]
    return tuple(int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))


def rgb_hex(rgb):
    return '#%02x%02x%02x' % tuple(max(0, min(255, round(v * 255))) for v in rgb)


def _lin(c):
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def _gam(c):
    return 12.92 * c if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055


def to_oklch(h):
    r, g, b = (_lin(c) for c in hex_rgb(h))
    l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b) ** (1 / 3)
    m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b) ** (1 / 3)
    s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b) ** (1 / 3)
    L = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s
    a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s
    bb = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s
    return L, math.hypot(a, bb), math.degrees(math.atan2(bb, a)) % 360


def _raw(L, C, H):
    a, b = C * math.cos(math.radians(H)), C * math.sin(math.radians(H))
    l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
    m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
    s = (L - 0.0894841775 * a - 1.2914855480 * b) ** 3
    return (4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
            -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
            -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s)


def oklch(L, C, H):
    """OKLCH -> hex, reducing chroma until it fits sRGB (keeps hue + lightness)."""
    L = max(0.0, min(1.0, L))
    for _ in range(40):
        rgb = _raw(L, C, H)
        if all(-1e-4 <= v <= 1 + 1e-4 for v in rgb):
            break
        C *= 0.92
    return rgb_hex([_gam(max(0.0, min(1.0, v))) for v in _raw(L, C, H)])


def luminance(h):
    r, g, b = (_lin(c) for c in hex_rgb(h))
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contrast(a, b):
    x, y = sorted((luminance(a), luminance(b)), reverse=True)
    return (x + 0.05) / (y + 0.05)


def mix(a, b, t):
    """Mix in OKLab-ish space via OKLCH lightness/chroma (t=0 -> a, t=1 -> b)."""
    ra, rb = hex_rgb(a), hex_rgb(b)
    return rgb_hex([x * (1 - t) + y * t for x, y in zip(ra, rb)])  # perceptual (sRGB) mix


def readable(fg_L, C, H, bg, target, light):
    """Move lightness away from bg until contrast >= target."""
    L = fg_L
    for _ in range(60):
        c = oklch(L, C, H)
        if contrast(c, bg) >= target:
            return c
        L += -0.01 if light else 0.01
    return oklch(L, C, H)


# Hue angles chosen to look like the familiar terminal colours, not neon.
HUES = dict(red=25, green=150, yellow=85, blue=255, magenta=330, cyan=205)


def ansi(bg, fg, scheme, mono=False):
    light = scheme == 'light'
    bgL = to_oklch(bg)[0]
    out = {}
    for i, name in enumerate(('red', 'green', 'yellow', 'blue', 'magenta', 'cyan'), 1):
        h = HUES[name]
        c = 0.0 if mono else (0.15 if light else 0.12)
        if name == 'yellow':
            c = 0.0 if mono else (0.13 if light else 0.11)
        base_L = 0.52 if light else 0.74
        out[i] = readable(base_L, c, h, bg, 4.5, light)
        out[i + 8] = readable(base_L + (-0.07 if light else 0.07), c * (1.05 if light else 0.9), h, bg, 5.5, light)
    if light:
        out[0] = mix(fg, bg, 0.15)          # "black" = near-foreground
        out[7] = mix(fg, bg, 0.80)          # "white" = subtle grey, still visible
        out[8] = readable(bgL - 0.35, 0, 0, bg, 3.2, True)
        out[15] = fg
    else:
        out[0] = mix(bg, fg, 0.12)
        out[7] = mix(fg, bg, 0.10)
        out[8] = readable(bgL + 0.30, 0, 0, bg, 3.2, False)
        out[15] = '#ffffff'
    return [out[i] for i in range(16)]


def derive(bg, fg, accent, scheme, **extra):
    """Full palette from three anchors: surfaces, text tiers, accent ink, ANSI, diff tints."""
    light = scheme == 'light'
    _, _, ah = to_oklch(accent)
    acc_fg = '#ffffff' if contrast('#ffffff', accent) >= contrast('#111111', accent) else '#111111'
    term = ansi(bg, fg, scheme, extra.pop('mono', False))
    hue = ansi(bg, fg, scheme)  # diffs keep real green/red even in monochrome
    p = dict(
        background=bg, foreground=fg, accent=accent, accent_foreground=acc_fg, scheme=scheme,
        hover=mix(bg, fg, 0.07 if light else 0.09),
        border=mix(bg, fg, 0.16 if light else 0.17),
        muted=mix(fg, bg, 0.34 if light else 0.40),
        surface=mix(bg, fg, 0.035 if light else 0.05),
        accent_soft=mix(bg, accent, 0.16 if light else 0.22),
        success=term[2], warning=term[3], danger=term[1], info=term[4],
        diff_add=mix(bg, hue[2], 0.16 if light else 0.20),
        diff_del=mix(bg, hue[1], 0.14 if light else 0.20),
        diff_add_word=mix(bg, hue[2], 0.32 if light else 0.38),
        diff_del_word=mix(bg, hue[1], 0.28 if light else 0.38),
        ansi=term,
    )
    p.update(extra)
    return p
