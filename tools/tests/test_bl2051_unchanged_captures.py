"""BL2051: the review pack lists the captures whose pixels below the top bar are identical to the previous build's, marked unchanged."""
import importlib.util
import struct
import subprocess
import tempfile
import unittest
import zlib
from pathlib import Path

ROOT = Path(__file__).parents[2]
TOOL = ROOT / 'tools/pc3/tour-unchanged.py'
W, H, BAR = 64, 48, 28


def png(path, pixels):
    """Write an RGB PNG from rows of (r, g, b); filter 0."""
    raw = b''.join(b'\x00' + bytes(c for px in row for c in px) for row in pixels)
    def chunk(kind, body):
        return struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body))
    Path(path).write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', W, H, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(raw)) + chunk(b'IEND', b''))


def picture(seed, clock=0, dot=None):
    rows = [[((seed * 7 + x + y) % 256, (seed * 3 + y) % 256, seed % 256) for x in range(W)] for y in range(H)]
    for y in range(4, 20):           # the clock, inside the bar
        for x in range(40, 60):
            rows[y][x] = (clock, clock, clock)
    if dot:
        x, y = dot
        r, g, b = rows[y][x]
        rows[y][x] = ((r + 1) % 256, g, b)
    return rows


class Unchanged(unittest.TestCase):
    def setUp(self):
        self.t = tempfile.TemporaryDirectory()
        self.new, self.prev = Path(self.t.name) / 'new', Path(self.t.name) / 'prev'
        self.new.mkdir()
        self.prev.mkdir()

    def tearDown(self):
        self.t.cleanup()

    def run_tool(self):
        r = subprocess.run(['python3', '-I', str(TOOL), str(self.new), str(self.prev), '--bar-height', str(BAR)], capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        return r.stdout

    def test_three_captures_that_differ_only_in_the_clock_are_listed_and_a_pixel_below_the_bar_is_not(self):
        for i, name in enumerate(['01-desktop', '02-overview', '03-launcher-grid']):
            png(self.prev / (name + '.png'), picture(i, clock=10))
            png(self.new / (name + '.png'), picture(i, clock=200))          # the clock ticked
        png(self.prev / '04-bar-wifi.png', picture(9))
        png(self.new / '04-bar-wifi.png', picture(9, dot=(5, 40)))         # one pixel below the bar
        png(self.prev / '05-bar-power.png', picture(5))
        png(self.new / '05-bar-power.png', picture(5, dot=(5, 10)))        # one pixel inside the bar: still unchanged
        png(self.new / '06-new-screen.png', picture(11))                   # no previous capture
        out = self.run_tool().splitlines()
        self.assertEqual([l for l in out if l.startswith('unchanged: ')],
                         ['unchanged: 01-desktop.png', 'unchanged: 02-overview.png', 'unchanged: 03-launcher-grid.png', 'unchanged: 05-bar-power.png'])
        self.assertNotIn('unchanged: 04-bar-wifi.png', out)
        self.assertNotIn('unchanged: 06-new-screen.png', out)
        self.assertEqual(out[-1], '4 of 6 captures unchanged (not touched since the previous build)')

    def test_a_capture_of_another_size_is_not_unchanged(self):
        png(self.prev / '01-desktop.png', picture(1))
        png(self.new / '01-desktop.png', picture(1))
        spec = importlib.util.spec_from_file_location('tour_unchanged', TOOL)
        m = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(m)
        self.assertEqual(m.unchanged(self.new, self.prev, BAR), (['01-desktop.png'], 1))
        (self.prev / '01-desktop.png').unlink()
        raw = [[(1, 2, 3)] * 32 for _ in range(48)]
        # a narrower previous picture
        data = b''.join(b'\x00' + bytes(c for px in row for c in px) for row in raw)
        def chunk(kind, body):
            return struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body))
        (self.prev / '01-desktop.png').write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 32, 48, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(data)) + chunk(b'IEND', b''))
        self.assertEqual(m.unchanged(self.new, self.prev, BAR), ([], 1))


if __name__ == '__main__':
    unittest.main()
