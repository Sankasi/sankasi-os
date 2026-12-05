#!/usr/bin/env python3
"""BL1749 to BL1752 (docs/design/splash-v2.md; the rows quote v1 values, v2 wins): the splash's spinner and text geometry, its
accessibility variants and the HDR EDID reader, failure handling and flash safety, and the pre-baked GRUB and Plymouth assets.

The real Plymouth renders (a headless QEMU boot of the theme at 1080p and 4K, with the theme's test hook standing the splash still at
fixed moments) are judged by tools/vm/prism_frames.py and run by test_bl1524_frosted_prism.RealPlymouth; this file holds the tests
that need no VM: the EDID reader on fixtures, the judges on synthetic frames, the asset identity, the GRUB wiring. The hand-off
watchdog (a hung Plymouth, the 8 s cap, 100 ms of black) is the Rust test boot_handoff::tests in the compositor.
Run: python3 -m unittest tools/tests/test_bl1749_splash.py
"""
import importlib.util
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
FLAGS = ROOT / "image" / "initramfs-tools" / "scripts" / "init-top" / "00-sankasi-plymouth-flags"
PLY = ROOT / "image" / "boot-theme" / "plymouth" / "sankasi"
GRUB = ROOT / "image" / "boot-theme" / "grub" / "sankasi"


def load(name, rel):
    spec = importlib.util.spec_from_file_location(name, ROOT / rel)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


frames = load("prism_frames", "tools/vm/prism_frames.py")


def edid(hdr: bool) -> bytes:
    """A 256 byte EDID: a base block and one CTA-861 extension. With `hdr` its data block collection holds the HDR static metadata
    block (tag 7, extended tag 6), after a video block."""
    base = bytearray(128)
    base[0:8] = bytes([0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00])
    base[18], base[19] = 1, 4                                   # EDID 1.4
    base[126] = 1                                               # one extension
    base[127] = (-sum(base[:127])) & 0xFF
    blocks = [bytes([(2 << 5) | 2, 0x10, 0x04])]                # a video data block (tag 2, 2 bytes)
    if hdr:
        blocks.append(bytes([(7 << 5) | 3, 0x06, 0x01, 0x01]))   # HDR static metadata: ext tag 6, EOTF, metadata type
    blocks.append(bytes([(7 << 5) | 2, 0x05, 0x00]))             # a colorimetry block (ext tag 5): not HDR
    data = b"".join(blocks)
    ext = bytearray(128)
    ext[0], ext[1] = 0x02, 0x03
    ext[2] = 4 + len(data)                                      # where the detailed timings would start
    ext[4:4 + len(data)] = data
    ext[127] = (-sum(ext[:127])) & 0xFF
    return bytes(base) + bytes(ext)


class FlagsScript(unittest.TestCase):
    """The init-top reader of the kernel parameters and the EDID, run on fixtures (no sysfs, no /proc)."""

    def run_script(self, cmdline="quiet splash", edids=()):
        tmp = Path(tempfile.mkdtemp(prefix="bl1750-"))
        self.addCleanup(shutil.rmtree, tmp, True)
        theme = tmp / "theme"
        theme.mkdir()
        shutil.copy(PLY / "dot-100.png", theme / "dot-100.png")
        (tmp / "cmdline").write_text(cmdline + "\n")
        drm = tmp / "drm"
        for i, data in enumerate(edids):
            (drm / f"card0-HDMI-A-{i}").mkdir(parents=True)
            (drm / f"card0-HDMI-A-{i}" / "edid").write_bytes(data)
        env = dict(os.environ, SANKASI_THEME_DIR=str(theme), SANKASI_CMDLINE=str(tmp / "cmdline"), SANKASI_DRM_DIR=str(drm))
        r = subprocess.run(["sh", str(FLAGS)], env=env, capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        return sorted(p.name for p in theme.glob("flag-*.png"))

    def test_kernel_parameters_make_the_markers_the_theme_looks_for(self):
        self.assertEqual(self.run_script("quiet splash"), [])
        self.assertEqual(self.run_script("quiet sankasi.reduced_motion=1"), ["flag-reduced.png"])
        self.assertEqual(self.run_script("sankasi.high_contrast=1 splash"), ["flag-contrast.png"])
        self.assertEqual(self.run_script("sankasi.reduced_motion=1 sankasi.high_contrast=1"), ["flag-contrast.png", "flag-reduced.png"])
        self.assertEqual(self.run_script("sankasi.splash_freeze=b"), ["flag-freeze-b.png"])
        self.assertEqual(self.run_script("sankasi.reduced_motion=0 sankasi.high_contrast=0"), [], "only =1 turns a variant on")

    def test_an_edid_that_reports_hdr_turns_high_contrast_on(self):
        self.assertEqual(self.run_script("quiet splash", [edid(hdr=True)]), ["flag-contrast.png"], "HDR static metadata block: high contrast")
        self.assertEqual(self.run_script("quiet splash", [edid(hdr=False)]), [], "an SDR display: the normal splash")
        self.assertEqual(self.run_script("quiet splash", [edid(hdr=False), edid(hdr=True)]), ["flag-contrast.png"], "any HDR output")
        self.assertEqual(self.run_script("quiet splash", []), [], "no display information: the normal splash")
        self.assertEqual(self.run_script("quiet splash", [b"\x00" * 128]), [], "a base-block-only EDID is not HDR")
        self.assertEqual(self.run_script("sankasi.reduced_motion=1", [edid(hdr=True)]), ["flag-contrast.png", "flag-reduced.png"], "both variants at once")


class Baked(unittest.TestCase):
    def test_grub_shows_only_the_static_first_frame_at_1080p_and_4k_identical_to_the_plymouth_frame(self):
        """GRUB's backdrop is the splash's first frame: Obsidian with the baked glass panel (no text, no animation) at both sizes, equal
        to the Plymouth atlas (1x at 1080p, 2x at 4K) laid over the Obsidian field."""
        for name, (w, h), atlas in (("background.png", (1920, 1080), "prism-100.png"), ("background-4k.png", (3840, 2160), "prism-200.png")):
            with Image.open(GRUB / name) as im:
                self.assertEqual(im.size, (w, h), f"{name} is exactly {w}x{h}")
                self.assertEqual(im.mode, "RGB")
                grub = np.asarray(im).astype(int)
            with Image.open(PLY / atlas) as p:
                bg = Image.new("RGBA", (w, h), (10, 10, 10, 255))
                bg.alpha_composite(p.convert("RGBA"), ((w - p.width) // 2, (h - p.height) // 2))
            frame0 = np.asarray(bg.convert("RGB")).astype(int)
            self.assertLessEqual(np.abs(grub - frame0).max(), 1, f"{name} equals the Plymouth atlas frame (Obsidian + {atlas})")

    def test_plymouth_carries_1x_and_2x_atlases_and_grub_has_a_4k_theme(self):
        for tier in (100, 200):
            for stem in ("prism", "prismhc", "spinner", "spinnerhc", "restdot"):
                self.assertTrue((PLY / f"{stem}-{tier}.png").is_file(), f"{stem}-{tier}.png")
        with Image.open(PLY / "prism-100.png") as a, Image.open(PLY / "prism-200.png") as b:
            self.assertEqual(b.size, (a.size[0] * 2, a.size[1] * 2), "the 2x atlas is exactly twice the 1x")
        t = (GRUB / "theme.txt").read_text()
        t4 = (GRUB / "theme-4k.txt").read_text()
        self.assertIn('desktop-image: "background.png"', t)
        self.assertIn('desktop-image: "background-4k.png"', t4)
        self.assertEqual(t.replace('"background.png"', '"background-4k.png"', 1), t4, "the 4K theme differs only in its backdrop")
        snippet = (ROOT / "image" / "grub" / "grub.d" / "01_sankasi_menu").read_text()
        self.assertIn("theme-4k.txt", snippet)
        self.assertIn("3840", snippet)
        build = (ROOT / "image" / "build-deb.sh").read_text()
        self.assertIn('"$GRUB_SRC/theme-4k.txt"', build, "the image script ships the 4K theme")
        self.assertIn('"$GRUB_SRC"/*.png', build, "and both backdrops")

    def test_the_plymouth_script_picks_its_atlas_from_the_mode_the_display_reports(self):
        s = (PLY / "sankasi.script").read_text()
        self.assertIn("H = Window.GetHeight();", s, "the mode of the output (its EDID preferred mode, set by KMS) decides")
        for tier in ("100", "150", "200", "300"):
            self.assertIn(f"tier = {tier};", s)


def synth(means, dt=0.25, w=64, h=36):
    """Frames of a flat luminance each."""
    return [np.full((h, w, 3), int(m), dtype=int) for m in means]


class FlashSafetyJudge(unittest.TestCase):
    def test_a_calm_fade_passes(self):
        # the splash: fade in over 0.4 s, hold, fade out: one rise and one fall
        means = [10, 10, 12, 14, 14, 14, 14, 14, 14, 14, 14, 14, 12, 10, 10]
        self.assertEqual(frames.flash_safety(synth(means), 0.25), [])

    def test_a_strobe_fails(self):
        means = [10, 80, 10, 80, 10, 80, 10, 80, 10, 80, 10, 80]          # reverses every frame: 4 Hz
        errs = frames.flash_safety(synth(means), 0.25)
        self.assertTrue(any("reversals" in e for e in errs), errs)

    def test_a_white_dominant_frame_fails(self):
        errs = frames.flash_safety(synth([10, 12, 200, 12, 10]), 0.5)
        self.assertTrue(any("above 50" in e for e in errs), errs)

    def test_the_real_frame_sequence_passes(self):
        evid = os.environ.get("BL1751_FRAMES")
        if not evid or not os.path.isdir(os.path.join(evid, "flash1080")):
            self.skipTest("set BL1751_FRAMES to a check-frosted-prism evidence directory (the VM test below records one)")
        self.assertEqual(frames.flash_safety(frames.frames(os.path.join(evid, "flash1080")), 0.25), [])


class SyntheticVariantsAndGeometry(unittest.TestCase):
    """The v2 judges must fail what they claim to fail."""

    def test_spinner_state_reads_a_rendered_spinner(self):
        prism = load("prism", "tools/boot/prism.py")
        for angle in (0, 90, 180):
            t = 1.0
            f = np.zeros((1080, 1920, 3), dtype=int) + 40
            sp = prism.spinner(t).rotate(-angle, resample=Image.BICUBIC)
            base = Image.fromarray(f.astype(np.uint8)).convert("RGBA")
            base.alpha_composite(sp, (960 - sp.width // 2, 540 + 60 - sp.height // 2))
            head, vals = frames.spinner_state(np.asarray(base.convert("RGB")).astype(int))
            self.assertIsNotNone(head, f"12 spokes at {angle} degrees")
            self.assertEqual(len(vals), 12)
            self.assertLessEqual(abs(frames.circ_diff(head, angle)), 14, f"head at {head} for a spinner turned {angle}")
            self.assertGreater(vals[0], vals[10], "the trail fades behind the head")


@unittest.skipUnless(shutil.which("docker") and shutil.which("qemu-system-x86_64") and os.access("/dev/kvm", os.W_OK),
                     "needs docker, qemu and a writable /dev/kvm (run on the build PC)")
class RealPlymouthV2(unittest.TestCase):
    def test_real_plymouth_fixed_frames_variants_hand_off_and_flash_safety(self):
        evid = tempfile.mkdtemp(prefix="bl1749-vm-")
        try:
            r = subprocess.run(["bash", str(ROOT / "tools" / "vm" / "check-frosted-prism.sh")], capture_output=True, text=True,
                               env=dict(os.environ, EVID=evid), timeout=2400)
            self.assertEqual(r.returncode, 0, r.stdout[-3000:] + r.stderr[-1500:])
            self.assertEqual(frames.judge_geometry(evid), [], "BL1749: spinner geometry at t and t + 0.6 s, status box and truncation, 1080p and 4K")
            self.assertEqual(frames.judge_variants(evid), [], "BL1750: reduced motion and the 150 ms hand-off")
            self.assertEqual(frames.flash_safety(frames.frames(os.path.join(evid, "flash1080")), 0.25), [], "BL1751: under 3 Hz, nothing white")
        finally:
            shutil.rmtree(evid, ignore_errors=True)


if __name__ == "__main__":
    unittest.main()
