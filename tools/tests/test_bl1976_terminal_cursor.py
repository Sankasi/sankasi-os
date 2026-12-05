"""BL1976: the screen tour's terminal capture always contains the cursor cell.

A blinking fake terminal shows its cursor only in the on phase of an injected clock (every grab advances the clock by half a blink
period, so consecutive captures land in alternating phases). The tour starts the terminal with SANKASI_TERM_CURSOR_BLINK=0, which the
fake honours as the real terminal does (apps/terminal config.rs apply_cursor_env); 20 consecutive captures all show the cursor. The
negative test shows the fake does blink when it is started without the override, so the check can fail.
"""
import json
import os
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).parents[2]
SCRIPT = ROOT / 'tools/pc3/screen-tour.sh'


def script(path, text):
    path.write_text(text)
    path.chmod(path.stat().st_mode | stat.S_IEXEC)


class TerminalCursor(unittest.TestCase):
    def setUp(self):
        self.t = tempfile.TemporaryDirectory()
        t = Path(self.t.name)
        self.home = t / 'home'
        (self.home / 'sk-checks').mkdir(parents=True)
        self.bin = t / 'bin'
        self.bin.mkdir()
        self.clock = t / 'clock'          # the injected clock: grabs taken so far
        self.clock.write_text('0')
        self.mode = t / 'terminal-mode'   # what the running fake terminal was started with
        # the fake terminal: remembers whether it was started steady
        script(self.bin / 'sankasi-terminal', '#!/bin/bash\necho "${SANKASI_TERM_CURSOR_BLINK:-blink}" > "$TERMMODE"\n')
        # grim: the capture holds the cursor cell when the terminal is steady, or when the clock is in the on phase (even ticks)
        script(self.bin / 'grim', '#!/bin/bash\nn=$(cat "$CLOCK"); mode=$(cat "$TERMMODE" 2>/dev/null || echo blink)\n'
               'if [ "$mode" = 0 ] || [ $((n % 2)) = 0 ]; then c=cursor; else c=nocursor; fi\n'
               'echo $((n + 1)) > "$CLOCK"; { printf "\\x89PNG\\r\\n\\x1a\\n"; echo "$c $n"; } > "$1"\n')
        script(self.bin / 'sleep', '#!/bin/bash\nexec /bin/sleep 0.01\n')
        script(self.bin / 'pkill', '#!/bin/bash\nexit 0\n')

    def tearDown(self):
        self.t.cleanup()

    def tour(self, n):
        manifest = {'steps': [{'id': f'11-terminal-{i:02d}', 'action': 'app', 'arg': 'sankasi-terminal', 'settle': 1} for i in range(n)]}
        mf = Path(self.t.name) / 'manifest.json'
        mf.write_text(json.dumps(manifest))
        env = dict(os.environ, HOME=str(self.home), PATH=f'{self.bin}:' + os.environ['PATH'], CLOCK=str(self.clock),
                   TERMMODE=str(self.mode), TOUR_MANIFEST=str(mf), TOUR_STATE='/bin/true', TOUR_BUILD='b1')
        r = subprocess.run(['bash', str(SCRIPT)], capture_output=True, text=True, env=env, timeout=120)
        return r, self.home / 'tour'

    def has_cursor(self, png):
        return png.read_bytes().rstrip(b'\n').split(b'\n')[-1].startswith(b'cursor')

    def test_twenty_consecutive_terminal_captures_all_contain_the_cursor(self):
        r, tour = self.tour(20)
        pngs = sorted(tour.glob('11-terminal-*.png'))
        self.assertEqual(len(pngs), 20, r.stdout + r.stderr)
        lost = [p.name for p in pngs if not self.has_cursor(p)]
        self.assertEqual(lost, [], 'captures without the cursor cell')

    def test_without_the_steady_cursor_the_fake_terminal_does_lose_it_in_the_off_phase(self):
        # the fake started the way the tour used to start the terminal: its captures alternate
        self.mode.write_text('blink')
        script(self.bin / 'g', '#!/bin/bash\n')
        got = []
        for i in range(6):
            subprocess.run([str(self.bin / 'grim'), str(Path(self.t.name) / f'x{i}.png')], env=dict(os.environ, CLOCK=str(self.clock), TERMMODE=str(self.mode)), check=True)
            got.append(self.has_cursor(Path(self.t.name) / f'x{i}.png'))
        self.assertEqual(got, [True, False, True, False, True, False])


if __name__ == '__main__':
    unittest.main()
