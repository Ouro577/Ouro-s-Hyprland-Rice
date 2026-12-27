#!/usr/bin/env python3
"""Volume keys and the audio status line. Menus live in the bar.
Subprocess arguments never pass through a shell."""
import fcntl
import json
from pathlib import Path
import re
import subprocess as sp
import sys

HOME = Path.home()
STATE = HOME / '.local/state/rice'
STATE.mkdir(parents=True, exist_ok=True)
BOOST = STATE / 'audio-boost'
SINK = '@DEFAULT_AUDIO_SINK@'

def run(*args, check=False, **kwargs):
    p = sp.run([str(a) for a in args], capture_output=True, text=True, timeout=kwargs.pop('timeout', 35), **kwargs)
    if check and p.returncode:
        raise RuntimeError(p.stderr.strip() or p.stdout.strip() or f'{args[0]} failed')
    return p.stdout.strip()

def notify(message):
    run('notify-send', 'Desktop', message)

# Used by hotspot.py.
def nm(*args, **kwargs):
    return run('nmcli', *args, **kwargs)

def fields(line):
    # nmcli escapes literal colons and backslashes in terse output.
    return [re.sub(r'\\(.)', r'\1', x) for x in re.split(r'(?<!\\):', line)]

def profiles():
    return [fields(l) for l in nm('-t', '-f', 'UUID,TYPE,NAME', 'connection', 'show').splitlines() if '802-11-wireless' in l]

def audio(action):
    if action in ('up', 'down', 'mute', 'boost'):
        with (STATE / 'audio.lock').open('w') as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            if action == 'mute':
                run('wpctl', 'set-mute', SINK, 'toggle', check=True)
            elif action == 'boost':
                if BOOST.exists():
                    value = float(run('wpctl', 'get-volume', SINK).split()[1])
                    if value > 1:
                        run('wpctl', 'set-volume', SINK, '1.0', check=True)
                    BOOST.unlink()
                else:
                    BOOST.touch(mode=0o600)
                notify('Volume ceiling: ' + ('150% (boost)' if BOOST.exists() else '100%'))
            else:
                run('wpctl', 'set-volume', '-l', '1.5' if BOOST.exists() else '1.0', SINK, '3%+' if action == 'up' else '3%-', check=True)
        return
    if action == 'status':
        value = run('wpctl', 'get-volume', SINK)
        if not value:
            print(json.dumps({'text': '󰝟 —', 'tooltip': 'No audio output'})); return
        percent = round(float(value.split()[1]) * 100)
        muted = 'MUTED' in value
        boosted = BOOST.exists()
        print(json.dumps({'text': ('󰝟' if muted else '') + f'\u2002\u2002{percent}%' + (' +' if boosted else ''),
            'tooltip': ('F4: lock to 100%' if boosted else 'F4: allow 150%') + '\nScroll: volume · click: sound panel · middle-click: mute',
            'class': 'boosted' if boosted else ('muted' if muted else 'normal')}))
        return

if __name__ == '__main__':
    try:
        action = sys.argv[1] if len(sys.argv) > 1 else ''
        if action == 'audio': audio(sys.argv[2] if len(sys.argv) > 2 else 'status')
    except (OSError, ValueError, RuntimeError, sp.SubprocessError) as exc:
        notify(str(exc))
        sys.exit(1)
