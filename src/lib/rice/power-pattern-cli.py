#!/usr/bin/env python3
"""Power-pattern entry point; authentication stays with polkit."""
import subprocess
import sys
from pathlib import Path
import power_patterns as patterns


def editor():
    # Drop the panel keyboard grab before starting this standalone window.
    helper = Path('/usr/local/libexec/rice-power-patterns')
    if not helper.exists():
        raise ValueError('Power pattern authentication needs setup: pkexec /usr/bin/sh ~/.local/share/rice/source/src/power-patterns/install.sh')
    subprocess.run(['pkexec', '--user', 'root', str(helper), 'authenticate'], check=True)
    from power_pattern_editor import Editor, Gtk
    window = Editor(helper)
    Gtk.main()


if __name__ == '__main__':
    try:
        if sys.argv[1:] == ['edit']:
            editor()
        elif len(sys.argv) == 3 and sys.argv[1] == 'click':
            patterns.click(sys.argv[2])
        else:
            raise ValueError('Use edit or click L|M|R.')
    except (OSError, ValueError, TypeError, subprocess.SubprocessError) as exc:
        print('Power patterns: ' + str(exc), file=sys.stderr)
        sys.exit(1)
