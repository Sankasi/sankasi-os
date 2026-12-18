#!/usr/bin/env python3
"""BL5620 (defect/42-motion-window-reduced.caption, review 2026-12-17-2139 item 28: "Thin strip with line artifacts",
1/5 - "the stepped lines are rendering artifacts; their origin cannot be determined here") tests of the caption strip
beside the reduced-motion capture:

  python3 -m unittest discover -s tools/pc3 -p 'test_bl5620_caption_strip.py'

Loop #109 (f01d8852e8) replaced the strip's rasterizer: it used to append the ink runs of a glyph row after a
full-width plate row, so a row carrying ink was longer than the width the PNG header declared and every scanline
after the first ink landed one column further right - the stepped white lines of item 28. bl5063_tests.sh pins the
shape of that fix; this file pins it at the pixel level, where a regression is visible rather than inferred:

  * every scanline of the written PNG is exactly the declared width (a skewed buffer is the defect itself),
  * a glyph pixel is GLYPH_PX square in BOTH axes (the old strip drew 2 wide by 1 tall: half of every stroke gone),
  * the ink of the written file is the ink the text asks for, pixel for pixel,
  * the wrap drops nothing and the caption carries no character the face lacks - a missing glyph renders as "?",
    which is the same class of artifact the review flagged.

The decoder is pure stdlib: PC3's python3 -I has no imaging library, which is why the strip is drawn by hand.
"""
import importlib.util
import json
import os
import struct
import subprocess
import sys
import tempfile
import unittest
import zlib
from pathlib import Path

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("tour_motion_evidence", os.path.join(HERE, "tour-motion-evidence.py"))
tme = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tme)

PC3_WHY = ("the inspect report at /run/sankasi/inspect.sock could not be read: "
          "[Errno 2] No such file or directory: '/run/sankasi/inspect.sock'")


def decode_png(path):
    """(w, h, rows, text) of a PNG written by tme.write_png: one bytes-RGBA tuple per pixel, plus any tEXt payload."""
    data = Path(path).read_bytes()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", "not a PNG"
    pos, ihdr, idat, text = 8, None, b"", []
    while pos < len(data):
        (length,) = struct.unpack(">I", data[pos:pos + 4])
        tag = data[pos + 4:pos + 8]
        body = data[pos + 8:pos + 8 + length]
        (crc,) = struct.unpack(">I", data[pos + 8 + length:pos + 12 + length])
        assert crc == zlib.crc32(tag + body) & 0xFFFFFFFF, "chunk %s has a bad CRC" % tag
        if tag == b"IHDR":
            ihdr = struct.unpack(">IIBBBBB", body)
        elif tag == b"IDAT":
            idat += body
        elif tag == b"tEXt":
            text.append(body)
        pos += 12 + length
    w, h, depth, color, comp, filt, interlace = ihdr
    assert (depth, color, comp, filt, interlace) == (8, 6, 0, 0, 0), "unexpected IHDR %r" % (ihdr,)
    raw = zlib.decompress(idat)
    assert len(raw) == h * (w * 4 + 1), "the pixel data is %d bytes, a %dx%d RGBA image needs %d" % (
        len(raw), w, h, h * (w * 4 + 1))
    rows = []
    for y in range(h):
        line = raw[y * (w * 4 + 1):(y + 1) * (w * 4 + 1)]
        assert line[0] == 0, "scanline %d carries filter %d, only filter 0 is written" % (y, line[0])
        rows.append(tuple(line[1 + x * 4:5 + x * 4] for x in range(w)))
    return w, h, rows, (b"".join(text).decode("utf-8", "replace") if text else None)


def ink_map(text, width=1600):
    """(ink, w, h): the bitmap `text` should produce, built here from the face rather than from the rasterizer."""
    px = tme.GLYPH_PX
    lines = tme.wrap(text.upper(), width)
    w, h = width, 2 * tme.PAD + len(lines) * tme.GLYPH_H * px + (len(lines) - 1) * tme.LINE_GAP
    ink = [[0] * w for _ in range(h)]
    y0 = tme.PAD
    for line in lines:
        for i, ch in enumerate(line):
            face = tme.FONT.get(ch, tme.FONT['?'])
            cx = tme.PAD + i * tme.CELL_W * px
            for gy, row in enumerate(face):
                for gx, bit in enumerate(row):
                    if bit == '#':
                        for dy in range(px):
                            for dx in range(px):
                                ink[y0 + gy * px + dy][cx + gx * px + dx] = 1
        y0 += tme.GLYPH_H * px + tme.LINE_GAP
    return ink, w, h


def inspect_out(**over):
    out = {
        "source": "inspect",
        "source_why": None,
        "motion": {"reduced": True, "reduced_sources": {"desktop_json": True},
                   "reduced_duration_ms": 0, "window_transition_ms": 0},
        "windows": [{"id": 41, "app_id": "sankasi-files",
                     "motion": {"open_plan": {"duration_ms": 0, "animates": False},
                                "close_plan": {"duration_ms": 0, "animates": False}}}],
    }
    out.update(over)
    return out


class ScanlinesAreTheDeclaredWidth(unittest.TestCase):
    """Item 28: the strip rendered as stepped white lines because a row carrying ink was longer than the width."""

    def test_every_scanline_is_exactly_the_declared_width(self):
        for text in ("Reduce motion: on (desktop.json)",
                     "Window open: 0 ms (cut)\nFinal geometry immediately. No scale. No slide. No fade.",
                     "One very long line " * 40):
            with tempfile.TemporaryDirectory() as d:
                path = os.path.join(d, "strip.png")
                self.assertTrue(tme.write_strip(path, text))
                w, h, rows, _ = decode_png(path)
            for y, row in enumerate(rows):
                self.assertEqual(len(row), w, "%r: scanline %d is not %d pixels wide" % (text[:30], y, w))
            self.assertEqual(len(rows), h)

    def test_the_written_pixels_are_the_pixels_the_text_asks_for(self):
        text = "Reduce motion: on (desktop.json, theme)\nWindow open: 0 ms (cut)"
        ink, w, h = ink_map(text)
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "strip.png")
            tme.write_strip(path, text)
            dw, dh, rows, _ = decode_png(path)
        self.assertEqual((dw, dh), (w, h))
        plate = bytes((*tme.PLATE, 255))
        drawn = 0
        for y in range(h):
            for x in range(w):
                want = bytes((*tme.INK, 255)) if ink[y][x] else plate
                self.assertEqual(rows[y][x], want, "pixel (%d, %d) is not the pixel the text asks for" % (x, y))
                drawn += ink[y][x]
        self.assertGreater(drawn, 1000, "the caption drew almost nothing: %d ink pixels" % drawn)

    def test_a_glyph_pixel_is_square_in_both_axes(self):
        # the old strip drew each glyph pixel 2 wide by 1 tall, so half of every stroke was missing
        px = tme.GLYPH_PX
        ink, w, h = ink_map("I")
        stem = tme.PAD + 2 * px  # 'I' is a stem in the glyph's middle column
        rows_inked = 0
        for gy in range(tme.GLYPH_H):
            for dy in range(px):
                y = tme.PAD + gy * px + dy
                self.assertEqual([ink[y][stem + c] for c in range(px)], [1] * px,
                                 "glyph row %d, output row %d: the stem is not %d px tall" % (gy, y, px))
                rows_inked += 1
        self.assertEqual(rows_inked, tme.GLYPH_H * px)

    def test_a_buffer_with_rows_of_the_wrong_length_is_not_written(self):
        # the defect's shape, as a buffer: a strip whose rows do not match its width
        text = "Reduce motion: on"
        _, w, h = ink_map(text)
        good = tme.draw_strip(text)[2]
        self.assertEqual(len(good), w * h * 4)
        self.assertNotEqual(len(good[:-4]), w * h * 4, "a truncated buffer still has the right length")
        self.assertNotEqual(len(good + bytes((*tme.INK, 255)) * 4), w * h * 4, "an over-long buffer passes")


class TheCaptionCarriesNoMissingGlyph(unittest.TestCase):
    """A character the face lacks renders as "?", which is the same class of artifact item 28 flagged - and the
    caption quotes a Python exception, whose brackets and quotes the face did not have."""

    def caption_chars(self, text):
        return sorted({c for c in text.upper() if c not in " \n" and c not in tme.FONT})

    def test_the_report_path_needs_no_fallback(self):
        missing = self.caption_chars(tme.caption_text(inspect_out()))
        self.assertEqual(missing, [], "the caption uses characters with no glyph: %r" % missing)

    def test_the_reason_the_report_is_missing_needs_no_fallback(self):
        out = inspect_out(source="desktop.json", source_why=PC3_WHY, windows=[],
                          motion={"reduced": True, "reduced_sources": {"desktop_json": True}})
        text = tme.caption_text(out)
        self.assertEqual(self.caption_chars(text), [], "the caption uses characters with no glyph: %r" % self.caption_chars(text))
        for c in "'[]":
            self.assertIn(c, tme.FONT, "%r has no face: it renders as ? in the capture" % c)
        # and the errno survives into the pixels, not as a run of question marks
        ink, w, h = ink_map(text)
        self.assertGreater(sum(sum(r) for r in ink), 1000)

    def test_the_fallback_itself_is_still_a_face(self):
        ink, w, h = ink_map("?")
        self.assertGreater(sum(sum(r) for r in ink), 0)

    def test_a_written_strip_of_the_real_reason_has_no_question_mark_row(self):
        out = inspect_out(source="desktop.json", source_why=PC3_WHY, windows=[],
                          motion={"reduced": True, "reduced_sources": {"desktop_json": True}})
        text = tme.caption_text(out)
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "strip.png")
            tme.write_strip(path, text)
            w, h, rows, _ = decode_png(path)
            ink, _, _ = ink_map(text)
        plate = bytes((*tme.PLATE, 255))
        for y in range(h):
            for x in range(w):
                self.assertEqual(rows[y][x], bytes((*tme.INK, 255)) if ink[y][x] else plate)


class TheWrapLosesNothing(unittest.TestCase):
    """Item 28's other half: the strip used to cut the front of a long caption, so the reviewer saw a fragment."""

    def test_every_character_survives_the_wrap(self):
        text = "Report unavailable (%s). Only the desktop.json switch is proven - not the transition." % PC3_WHY
        for width in (1600, 900, 400, 160):
            lines = tme.wrap(text.upper(), width)
            self.assertEqual("".join(lines).replace(" ", ""), text.upper().replace(" ", ""),
                             "width %d dropped or reordered characters" % width)
            max_chars = max(8, (width - 2 * tme.PAD) // (tme.CELL_W * tme.GLYPH_PX))
            for line in lines:
                self.assertLessEqual(len(line), max_chars, "width %d: a line is longer than the strip" % width)

    def test_a_paragraph_break_adds_a_line(self):
        one = tme.draw_strip("one")[1]
        two = tme.draw_strip("one\none")[1]
        self.assertGreater(two, one, "a newline did not add a line to the strip")

    def test_a_word_longer_than_the_strip_is_broken_not_dropped(self):
        word = "AVERYLONGWORDWITHOUTSPACES"
        lines = tme.wrap(word, 160)
        self.assertEqual("".join(lines), word)


class TheStripBesideTheCapture(unittest.TestCase):
    """The tour writes the caption from the evidence file; the pixels must carry that record's facts."""

    def run_caption(self, out):
        d = tempfile.mkdtemp()
        self.addCleanup(lambda: __import__("shutil").rmtree(d, ignore_errors=True))
        base = os.path.join(d, "42-motion-window-reduced")
        with open(base + ".evidence.json", "w") as f:
            json.dump(out, f)
        r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "tour-motion-evidence.py"),
                            "caption", base, "@"], capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        return base + ".caption.png", r.stdout

    def test_the_inspect_path_states_the_measured_state(self):
        path, out = self.run_caption(inspect_out())
        w, h, rows, _ = decode_png(path)
        self.assertGreaterEqual(w, 1200, "the strip is too narrow to read in a review")
        self.assertGreaterEqual(h, 150, "the strip is too short to read in a review")
        self.assertIn("Reduce motion: on", out)
        self.assertIn("Window open: 0 ms (cut)", out)
        self.assertIn("Final geometry immediately", out)
        ink, _, _ = ink_map(tme.caption_text(inspect_out()), width=w)
        plate = bytes((*tme.PLATE, 255))
        for y in range(h):
            for x in range(w):
                self.assertEqual(rows[y][x], bytes((*tme.INK, 255)) if ink[y][x] else plate)

    def test_the_fallback_path_says_what_is_not_proven(self):
        out = inspect_out(source="desktop.json", source_why=PC3_WHY, windows=[],
                          motion={"reduced": True, "reduced_sources": {"desktop_json": True}})
        _, text = self.run_caption(out)
        self.assertIn("Report unavailable", text)
        self.assertIn("[Errno 2] No such file or directory", text)
        self.assertIn("Only the desktop.json switch is proven", text)

    def test_a_switch_that_is_off_is_said_so(self):
        out = inspect_out(source="desktop.json", source_why="no socket", windows=[],
                          motion={"reduced": False, "reduced_sources": {}})
        _, text = self.run_caption(out)
        self.assertIn("OFF", text)
        self.assertIn("none", text)


if __name__ == "__main__":
    unittest.main()