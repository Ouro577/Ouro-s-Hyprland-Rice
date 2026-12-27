"""python3 -m unittest discover tests"""
import ast
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tempfile
import unittest

REPO = Path(__file__).resolve().parent.parent
LIB = REPO / 'src/lib/rice'
sys.path.insert(0, str(LIB))
sys.dont_write_bytecode = True


class Pairing(unittest.TestCase):
    """bluetoothctl prints its questions without a newline."""

    def pair(self, script):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            for name, text in (('bluetoothctl', script),
                               ('notify-send', '#!/bin/sh\necho "$@" >> "$OUT/shown"\n')):
                (d / name).write_text(text)
                (d / name).chmod(0o755)
            code = 'import bar_panels, time; bar_panels.bt_pair_with_agent("AA:BB", 6); time.sleep(.3)'
            run = subprocess.run([sys.executable, '-B', '-c', code], cwd=LIB, capture_output=True, text=True, timeout=20,
                                 env={**os.environ, 'PATH': f'{d}:/usr/bin', 'OUT': str(d), 'PYTHONPATH': str(LIB)})
            self.assertEqual(run.returncode, 0, run.stderr)
            read = lambda n: (d / n).read_text() if (d / n).exists() else ''
            return read('got'), read('shown')

    def test_confirms_matching_codes(self):
        got, _ = self.pair('#!/bin/sh\nread a; read b; read c\n'
                           'printf "[agent] Confirm passkey 123456 (yes/no): "\n'
                           'read x; echo "$x" > "$OUT/got"; echo "Pairing successful"; read q\n')
        self.assertEqual(got.strip(), 'yes')

    def test_shows_the_code_a_keyboard_needs(self):
        for kind in ('Passkey', 'PIN code'):
            _, shown = self.pair('#!/bin/sh\nread a; read b; read c\n'
                                 f'printf "\\033[0;94m[agent]\\033[0m {kind}: 004211\\r\\n"; sleep .3\n'
                                 'echo "Pairing successful"; read q\n')
            self.assertEqual(shown.count('004211'), 1, kind)


class Sources(unittest.TestCase):
    def test_python_and_shell_parse(self):
        for f in [*(REPO / 'src/bin').iterdir(), *LIB.glob('*.py')]:
            first = f.read_text().split('\n', 1)[0]
            if f.suffix == '.py' or 'python' in first:
                ast.parse(f.read_text(), str(f))
            elif f.suffix == '' and first.startswith('#!'):
                shell = 'bash' if 'bash' in first else 'sh'
                run = subprocess.run([shell, '-n', f], capture_output=True, text=True)
                self.assertEqual(run.returncode, 0, run.stderr)
            if f.parent.name == 'bin':
                self.assertTrue(f.stat().st_mode & stat.S_IXUSR, f'{f} is not executable')

    def test_json_configs_parse(self):
        for f in (REPO / 'src/config').rglob('*.json'):
            json.loads(f.read_text())

    def test_nothing_personal(self):
        listed = subprocess.run(['git', '-C', REPO, 'ls-files', '-co', '--exclude-standard'],
                                capture_output=True, text=True, check=True).stdout.split('\n')
        bad = re.compile(r'/home/(?!\$|you\b)[a-z]\w*|[\w.+-]+@(?:gmail|outlook|proton)\w*\.\w+|\b(?:[0-9A-F]{2}:){5}[0-9A-F]{2}\b')
        for name in filter(None, listed):
            path = REPO / name
            if not path.is_file() or path.suffix == '.lock' or path == Path(__file__).resolve():
                continue
            found = bad.search(path.read_text(errors='ignore').replace('AA:BB:CC:DD:EE:FF', ''))
            self.assertIsNone(found, f'{name}: {found and found[0]}')


class Docs(unittest.TestCase):
    def test_links_lead_somewhere(self):
        for f in [REPO / 'README.md', *(REPO / 'docs').glob('*.md')]:
            for link in re.findall(r'\]\(([^)#]+)(?:#[^)]*)?\)', f.read_text()):
                if '://' not in link:
                    self.assertTrue((f.parent / link).exists(), f'{f.name}: {link}')


if __name__ == '__main__':
    unittest.main()
