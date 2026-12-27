"""Persistent desktop palettes; only managed blocks are changed in app configs."""
import argparse
import fcntl
import json
import os
from pathlib import Path
import re
import signal
import subprocess

HOME = Path.home()
CONFIG = HOME / '.config/rice'
STATE = HOME / '.local/state/rice'
from colorlab import derive, mix, to_oklch, oklch, contrast

# id: (name, description, background, foreground, accent, scheme, extras)
THEMES = {
    'wallpaper':  ('Wallpaper',  'Follows your wallpaper',          None, None, None, None, {}),
    'graphite':   ('Graphite',   'Neutral dark · system blue',      '#161618', '#ececee', '#3d8bfd', 'dark', {}),
    'paper':      ('Paper',      'Bright & calm · system blue',     '#f6f6f8', '#1c1c1e', '#0a6cdf', 'light', {}),
    'midnight':   ('Midnight',   'Ink blue · periwinkle',           '#0e1118', '#e2e6f0', '#8aa4ff', 'dark', {}),
    'ocean':      ('Ocean',      'Deep teal · cool cyan',           '#0d1a22', '#dbe9f1', '#5cc6e0', 'dark', {}),
    'forest':     ('Forest',     'Pine · soft sage',                '#121c17', '#e1ebe3', '#8fcf8a', 'dark', {}),
    'ember':      ('Ember',      'Warm charcoal · amber',           '#1a1614', '#f0e6de', '#f2a15c', 'dark', {}),
    'rose':       ('Rose',       'Plum charcoal · dusty pink',      '#1f171d', '#f2e3eb', '#ec9fc4', 'dark', {}),
    'latte':      ('Latte',      'Warm paper · terracotta',         '#f8f4ee', '#2b2420', '#c0532d', 'light', {}),
    'sakura':     ('Sakura',     'Soft white · cherry pink',        '#fbf6f8', '#2a1f25', '#c8457f', 'light', {}),
    'monochrome': ('Monochrome', 'Pure black & white',              '#101010', '#eeeeee', '#ffffff', 'dark', {'mono': True}),
    'glass':      ('Glass',      'See-through · crisp text',        '#121620', '#eef2f9', '#9cc4f5', 'dark', {'opacity': 0.55}),
}

def current():
    try:
        value = (CONFIG / 'theme').read_text().strip()
        return value if value in THEMES else 'graphite'
    except OSError:
        return 'graphite'

def wallpaper_colors(values):
    return values  # wallpaper_palette already derives a full, tinted palette

def palette(name):
    if name == 'wallpaper':
        from wallpaper_palette import palette as sample_palette, DEFAULT
        path = Path(os.environ.get('XDG_CACHE_HOME', HOME / '.cache')) / 'current-wallpaper'
        try:
            return sample_palette(path.read_text().strip())
        except (OSError, ValueError, subprocess.SubprocessError):
            return dict(DEFAULT)
    _, _, bg, fg, accent, scheme, extra = THEMES[name]
    p = derive(bg, fg, accent, scheme, **extra)
    p.setdefault('opacity', 1.0)
    return p

def catalog(wallpaper=None):
    out = []
    for k, v in THEMES.items():
        p = wallpaper if k == 'wallpaper' and wallpaper is not None else palette(k)
        out.append(dict(id=k, name=v[0], description=v[1], **{x: y for x, y in p.items() if x != 'ansi'}))
    return dict(selected=current(), themes=out)

def atomic(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(path.name + f'.{os.getpid()}.tmp')
    tmp.write_text(text)
    os.replace(tmp, path)

def block(path, body, css=False):
    start = '/* rice-theme begin */' if css else '# rice-theme begin'
    end = '/* rice-theme end */' if css else '# rice-theme end'
    old = path.read_text() if path.exists() else ''
    clean = re.sub(re.escape(start) + r'.*?' + re.escape(end) + r'\n?', '', old, flags=re.S)
    managed = start + '\n' + body + '\n' + end + '\n'
    # Mako global options must precede any criteria sections.
    return managed + clean if path.name == 'config' else clean.rstrip() + '\n\n' + managed

def terminal_colors(p):
    colors = list(p['ansi'])
    colors += ['#%02x%02x%02x' % (r,g,b) for r in (0,95,135,175,215,255) for g in (0,95,135,175,215,255) for b in (0,95,135,175,215,255)]
    ramp = [mix(p['background'], p['foreground'], i / 23) for i in range(24)]
    colors += ramp  # 232-255: bg -> fg, so greys read correctly on light AND dark
    return colors

def apply(name, live=True, values=None):
    p = values if values is not None else palette(name)
    contrast = p['accent_foreground']
    bg,fg,ac,hover = (p[k] for k in ('background','foreground','accent','hover'))
    alpha_bg = bg + ('8c' if name == 'glass' else 'ff')
    kitty = dict(background_opacity=str(p.get('opacity', 1.0) if name == 'glass' else 0.98), dynamic_background_opacity='yes', background=bg, foreground=fg, cursor=ac, cursor_text_color=contrast,
        selection_background=ac, selection_foreground=contrast, active_border_color=ac,
        inactive_border_color=p['border'], url_color=ac, active_tab_background=ac,
        active_tab_foreground=contrast, inactive_tab_background=bg, inactive_tab_foreground=p['muted'])
    kitty.update({f'color{i}': c for i,c in enumerate(terminal_colors(p))})
    kitty['selection_background'] = p['accent_soft']; kitty['selection_foreground'] = fg
    files = {}
    path = HOME / '.config/kitty/kitty.conf'
    files[path] = block(path, '\n'.join(f'{k} {v}' for k,v in kitty.items()))
    path = HOME / '.config/rofi/config.rasi'
    files[path] = block(path, f'* {{ text-color: {fg}; border-color: {hover}; }}\nwindow {{ background-color: {alpha_bg}; border-color: {hover}; }}\ninputbar {{ background-color: {hover}; }}\nelement normal.normal, element alternate.normal, element normal.active, element alternate.active {{ text-color: {fg}; }}\nelement selected.normal, element selected.active, element selected.urgent {{ background-color: {ac}; text-color: {contrast}; }}', True)
    path = HOME / '.config/mako/config'
    # Remove only our previous block, then put globals after existing globals,
    # before the first section, so our settings take precedence.
    old = block(path, '')
    old = re.sub(r'# rice-theme begin.*?# rice-theme end\n?', '', old, flags=re.S)
    pos = re.search(r'^\[', old, re.M)
    offset = pos.start() if pos else len(old)
    files[path] = old[:offset].rstrip() + f'\n# rice-theme begin\nbackground-color={bg}e0\ntext-color={fg}\nborder-color={hover}\n# rice-theme end\n' + old[offset:]
    import targets
    p = dict(p, syntax=targets.syntax(p))
    files.update(targets.render(p, HOME))
    files[STATE / 'palette.json'] = json.dumps(p, sort_keys=True) + '\n'
    files[STATE / 'theme.json'] = json.dumps(dict(selected=name, themes=catalog(p if name == 'wallpaper' else None)['themes'])) + '\n'
    files[CONFIG / 'theme'] = name + '\n'
    before = {path: path.read_bytes() if path.exists() else None for path in files}
    try:
        for path,data in files.items(): atomic(path,data)
    except OSError:
        for path,data in before.items():
            if data is None: path.unlink(missing_ok=True)
            else: atomic(path,data.decode())
        raise
    if live:
        # Kitty explicitly supports SIGUSR1 to reload its config.
        result = subprocess.run(['pgrep','-u',str(os.getuid()),'-x','kitty'], capture_output=True, text=True)
        for pid in result.stdout.split():
            try: os.kill(int(pid), signal.SIGUSR1)
            except ProcessLookupError: pass
        targets.reload(p, HOME)
        try:
            subprocess.run(['makoctl','reload'], capture_output=True, timeout=3)
        except (OSError, subprocess.TimeoutExpired): pass
    return catalog(p if name == 'wallpaper' else None)

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('command', choices=['status','set','restore'])
    parser.add_argument('theme', nargs='?', choices=list(THEMES))
    parser.add_argument('--no-reload', action='store_true')
    args = parser.parse_args()
    if args.command == 'status':
        print(json.dumps(catalog())); return
    if args.command == 'set' and args.theme is None: parser.error('set requires a theme')
    if args.command == 'restore' and not (CONFIG / 'theme').exists(): return
    STATE.mkdir(parents=True, exist_ok=True)
    with (STATE / 'theme.lock').open('w') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        print(json.dumps(apply(args.theme if args.command == 'set' else current(), not args.no_reload)))

if __name__ == '__main__':
    main()
