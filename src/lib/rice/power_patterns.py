"""Exact mouse-button sequences for the rice power icon; no default action."""
import fcntl
import json
import os
from pathlib import Path
import subprocess
import time

CONFIG = Path('/etc/rice-power-patterns.json')
ACTIONS = {'shutdown': 'poweroff', 'restart': 'reboot'}
TIMEOUT = 2.0


def validate(data):
    if not isinstance(data, dict) or set(data) != set(ACTIONS):
        raise ValueError('Provide shutdown and restart patterns.')
    for pattern in data.values():
        if pattern and (not isinstance(pattern, str) or not 4 <= len(pattern) <= 20
                        or any(c not in 'LMR' for c in pattern)):
            raise ValueError('Use 4–20 clicks: L (left), M (middle), R (right), or leave disabled.')
        if not isinstance(pattern, str):
            raise ValueError('Patterns must be text.')
    a, b = data.values()
    if a and b and (a.startswith(b) or b.startswith(a)):
        raise ValueError('Patterns must differ; neither may start with the other.')
    return data


def load():
    try:
        return validate(json.loads(CONFIG.read_text()))
    except FileNotFoundError:
        return dict.fromkeys(ACTIONS, '')


def advance(sequence, last, button, now, patterns):
    if now - last > TIMEOUT or now < last:
        sequence = ''
    sequence += button
    for action, pattern in patterns.items():
        if pattern and sequence == pattern:
            return '', action
    if not any(p.startswith(sequence) for p in patterns.values() if p):
        sequence = ''
    return sequence, None


def click(button):
    if button not in 'LMR' or len(button) != 1:
        raise ValueError('Unknown mouse button.')
    patterns = load()  # Missing/invalid settings never invoke a power action.
    state_dir = Path(os.environ.get('XDG_RUNTIME_DIR', str(Path.home()/'.local/state')))/'rice'
    state_dir.mkdir(mode=0o700, parents=True, exist_ok=True)
    with (state_dir/'power-pattern.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        state = state_dir/'power-pattern.json'
        try:
            previous = json.loads(state.read_text())
            sequence, last = previous['sequence'], previous['last']
            if previous.get('patterns') != patterns:
                sequence, last = '', 0
            if not isinstance(sequence, str) or not isinstance(last, (int, float)):
                sequence, last = '', 0
        except (OSError, ValueError, KeyError, TypeError):
            sequence, last = '', 0
        now = time.monotonic()
        sequence, action = advance(sequence, last, button, now, patterns)
        state.write_text(json.dumps(dict(sequence=sequence, last=now, patterns=patterns)))
        if action:
            subprocess.run(['systemctl', ACTIONS[action]], check=True)


class Recording:
    """Two-pass recording, with a separate draft until confirmation succeeds."""
    def __init__(self):
        self.first = ''
        self.sequence = ''
        self.confirming = False

    def add(self, button):
        if button in ('L', 'M', 'R') and len(self.sequence) < 20:
            self.sequence += button

    def next(self):
        if not 4 <= len(self.sequence) <= 20:
            raise ValueError('Record at least 4 clicks before continuing.')
        if not self.confirming:
            self.first, self.sequence, self.confirming = self.sequence, '', True
            return None
        if self.sequence != self.first:
            self.sequence = ''
            raise ValueError('That did not match. Repeat your original pattern.')
        return self.sequence
