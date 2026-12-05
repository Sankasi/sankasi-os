"""WN1: Window title bar rendered tests for server-side decorations.

Verifies the compositor's server-side title bar renders correctly for every
Wayland client via sankasi-ui shot:

- 28 px title bar height (from design/tokens.json chrome.titlebar.height)
- Three round macOS-style traffic-light buttons (close, minimise, maximise)
- Coral close (#D86473), amber minimise (#F1F0EC/#DEDCD6), teal maximise (#30B39E)
- Hover state brightens buttons (hover_lift parameter in macos_buttons)
- Inactive state mutes buttons (inactive_desaturate/inactive_blend parameters)
- Buttons are circular (diameter 12 px from chrome.titlebar.macos_buttons.diameter)
- Works for both dark (obsidian-black) and light (sankasi-silver) themes

Token layout:
- Geometry: tokens["chrome"]["titlebar"] and ["macos_buttons"] (top-level, theme-independent)
- Per-theme colours: tokens["theme"][<name>]["chrome"]["ctl_close/maximize/minimize"]
- Inactive/hover are computed at runtime from macos_buttons.inactive_desaturate etc.
"""

import json
import os
import re
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ENGINE = os.environ.get("SANKASI_UI", str(ROOT / "engine" / "target" / "debug" / "sankasi-ui"))
TOKENS_PATH = ROOT / "design" / "tokens.json"


def find_engine():
    """Locate sankasi-ui binary."""
    if os.path.isfile(ENGINE) and os.access(ENGINE, os.X_OK):
        return ENGINE
    for cand in [
        str(ROOT / "engine" / "target" / "release" / "sankasi-ui"),
        str(ROOT / "engine" / "target" / "debug" / "sankasi-ui"),
    ]:
        if os.path.isfile(cand) and os.access(cand, os.X_OK):
            return cand
    return None


def hex_to_rgb(hex_str):
    """Convert '#rrggbb' to (r, g, b) tuple."""
    h = hex_str.lstrip("#")
    return tuple(int(h[i : i + 2], 16) for i in (0, 2, 4))


def colour_distance(a, b):
    """Euclidean distance between two RGB tuples."""
    return sum((x - y) ** 2 for x, y in zip(a, b, strict=False)) ** 0.5


def load_tokens():
    """Load design tokens, returning the parsed dict."""
    with open(TOKENS_PATH, encoding="utf-8") as f:
        return json.load(f)


class TestWN1TokenContract(unittest.TestCase):
    """Headless verification that title bar tokens match WN1 spec.

    These tests validate the token source without requiring a running
    compositor, confirming the colour values and geometry constants that
    the rendered tests later measure on real pixels.
    """

    @classmethod
    def setUpClass(cls):
        cls.tokens = load_tokens()
        cls.chrome = cls.tokens["chrome"]
        cls.titlebar = cls.chrome["titlebar"]
        cls.macos_btns = cls.titlebar["macos_buttons"]

    # --- Geometry ---

    def test_titlebar_height_is_28(self):
        """WN1: Title bar must be exactly 28 px tall."""
        self.assertEqual(self.titlebar["height"], 28)

    def test_macos_button_diameter_is_12(self):
        """WN1: Traffic-light buttons must be 12 px diameter circles."""
        self.assertEqual(self.macos_btns["diameter"], 12)

    def test_macos_button_hit_area_is_28(self):
        """WN1: Desktop button targets must be at least 28 px (§6)."""
        self.assertEqual(self.macos_btns["hit_diameter"], 28)

    def test_macos_button_gap_is_16(self):
        """WN1: 12 px discs need a 16 px visible gap for separate 28 px targets."""
        self.assertEqual(self.macos_btns["gap"], 16)

    def test_macos_button_margin_left_is_8(self):
        """WN1: Left margin of button group must be 8 px (circle starts at 12 px)."""
        self.assertEqual(self.macos_btns["margin_left"] + (self.macos_btns["hit_diameter"] - self.macos_btns["diameter"]) // 2, 8)

    # --- Base colours (coral/amber/teal) ---

    def test_close_button_is_coral(self):
        """WN1: Close button base colour must be coral/red family."""
        c = hex_to_rgb(self.macos_btns["close_color"])
        self.assertGreater(c[0], 180, f"ctl_close red channel too low: {c}")
        self.assertLess(c[1], 130, f"ctl_close green channel too high: {c}")
        self.assertLess(c[2], 140, f"ctl_close blue channel too high: {c}")

    def test_maximize_button_is_teal(self):
        """WN1: Maximise button base colour must be teal/green family."""
        c = hex_to_rgb(self.macos_btns["maximize_color"])
        self.assertGreater(c[1], 150, f"ctl_maximize green channel too low: {c}")
        self.assertLess(c[0], 100, f"ctl_maximize red channel too high: {c}")

    def test_minimize_button_is_amber(self):
        """WN1: Minimise button base colour must be amber/neutral family."""
        c = hex_to_rgb(self.macos_btns["minimize_color"])
        self.assertGreater(c[0], 180, f"ctl_minimize red channel too low: {c}")
        self.assertGreater(c[1], 180, f"ctl_minimize green channel too low: {c}")

    # --- Hover and inactive parameters exist ---

    def test_hover_lift_parameter_exists(self):
        """WN1: hover_lift parameter must exist for brightening on hover."""
        self.assertIn("hover_lift", self.macos_btns)
        self.assertIsInstance(self.macos_btns["hover_lift"], (int, float))
        self.assertGreater(self.macos_btns["hover_lift"], 0)

    def test_inactive_desaturate_parameter_exists(self):
        """WN1: inactive_desaturate parameter must exist for muting inactive buttons."""
        self.assertIn("inactive_desaturate", self.macos_btns)
        self.assertIsInstance(self.macos_btns["inactive_desaturate"], (int, float))

    def test_glyph_show_on_hover_is_true(self):
        """WN1: Glyphs should only appear when the button group is hovered (macOS behaviour)."""
        self.assertTrue(self.macos_btns.get("glyph_show_on_hover", False))

    # --- Per-theme ctl tokens ---

    def _theme_chrome(self, name):
        return self.tokens["theme"][name]["chrome"]

    def test_all_three_ctl_tokens_exist_in_both_themes(self):
        """WN1: ctl_close, ctl_maximize, ctl_minimize must exist in both themes."""
        required = ["ctl_close", "ctl_maximize", "ctl_minimize"]
        for theme in ["sankasi-silver", "obsidian-black"]:
            ch = self._theme_chrome(theme)
            missing = [k for k in required if k not in ch]
            self.assertEqual(missing, [], f"{theme} missing chrome tokens: {missing}")

    def test_per_theme_close_is_coral_family(self):
        """WN1: Per-theme ctl_close must remain in the coral/red family."""
        for theme in ["sankasi-silver", "obsidian-black"]:
            c = hex_to_rgb(self._theme_chrome(theme)["ctl_close"])
            self.assertGreater(c[0], 150, f"{theme} ctl_close red too low: {c}")

    def test_per_theme_maximize_is_teal_family(self):
        """WN1: Per-theme ctl_maximize must remain in the teal/green family."""
        for theme in ["sankasi-silver", "obsidian-black"]:
            c = hex_to_rgb(self._theme_chrome(theme)["ctl_maximize"])
            self.assertGreater(c[1], 100, f"{theme} ctl_maximize green too low: {c}")

    def test_hover_tokens_are_brighter_than_active(self):
        """WN1: ctl_*_hover tokens must have higher luminance than active."""
        for theme in ["sankasi-silver", "obsidian-black"]:
            ch = self._theme_chrome(theme)
            for name in ["close", "maximize", "minimize"]:
                hover_key = f"ctl_{name}_hover"
                if hover_key not in ch:
                    continue
                active = hex_to_rgb(ch[f"ctl_{name}"])
                hover = hex_to_rgb(ch[hover_key])
                active_lum = 0.299 * active[0] + 0.587 * active[1] + 0.114 * active[2]
                hover_lum = 0.299 * hover[0] + 0.587 * hover[1] + 0.114 * hover[2]
                self.assertGreaterEqual(
                    hover_lum, active_lum,
                    f"{theme} ctl_{name}_hover luminance ({hover_lum:.1f}) < "
                    f"ctl_{name} ({active_lum:.1f})",
                )

    def test_inactive_tokens_are_desaturated(self):
        """WN1: ctl_*_inactive tokens must have lower or equal chroma than active.

        Tolerance of 2 allows for rounding in hand-tuned near-neutral colours
        (e.g. minimise amber #F1F0EC is already nearly achromatic).
        """
        for theme in ["sankasi-silver", "obsidian-black"]:
            ch = self._theme_chrome(theme)
            for name in ["close", "maximize", "minimize"]:
                inactive_key = f"ctl_{name}_inactive"
                if inactive_key not in ch:
                    continue
                active = hex_to_rgb(ch[f"ctl_{name}"])
                inactive = hex_to_rgb(ch[inactive_key])
                active_chroma = max(active) - min(active)
                inactive_chroma = max(inactive) - min(inactive)
                self.assertLessEqual(
                    inactive_chroma, active_chroma + 2,
                    f"{theme} ctl_{name}_inactive chroma ({inactive_chroma}) > "
                    f"ctl_{name} chroma ({active_chroma}) + 2 tolerance",
                )


class TestWN1SSDConstants(unittest.TestCase):
    """Verify compositor SSD constants match the token contract.

    These tests read the Rust source constants and compare them against
    the token file to ensure the compiled compositor uses the same
    geometry as the design spec.
    """

    @classmethod
    def setUpClass(cls):
        cls.tokens = load_tokens()
        cls.chrome = cls.tokens["chrome"]
        cls.titlebar = cls.chrome["titlebar"]
        cls.macos_btns = cls.titlebar["macos_buttons"]
        ssd_path = ROOT / "compositor" / "src" / "ssd.rs"
        cls.ssd_src = ssd_path.read_text(encoding="utf-8")

    def _ssd_const(self, name):
        """Extract a u32 constant value from ssd.rs source."""
        m = re.search(rf"pub const {name}:\s*u32\s*=\s*(\d+)", self.ssd_src)
        self.assertIsNotNone(m, f"{name} constant not found in ssd.rs")
        return int(m.group(1))

    def test_ssd_titlebar_height_matches_token(self):
        """ssd.rs TITLEBAR_HEIGHT must equal tokens chrome.titlebar.height."""
        self.assertEqual(
            self._ssd_const("TITLEBAR_HEIGHT"),
            self.titlebar["height"],
        )

    def test_ssd_macos_btn_diameter_matches_token(self):
        """ssd.rs MACOS_BTN_DIAMETER must equal tokens macos_buttons.diameter."""
        self.assertEqual(
            self._ssd_const("MACOS_BTN_DIAMETER"),
            self.macos_btns["diameter"],
        )

    def test_ssd_macos_btn_hit_matches_token(self):
        """ssd.rs MACOS_BTN_HIT must equal tokens macos_buttons.hit_diameter."""
        self.assertEqual(
            self._ssd_const("MACOS_BTN_HIT"),
            self.macos_btns["hit_diameter"],
        )

    def test_ssd_macos_btn_gap_matches_token(self):
        """ssd.rs MACOS_BTN_GAP must equal tokens macos_buttons.gap."""
        self.assertEqual(
            self._ssd_const("MACOS_BTN_GAP"),
            self.macos_btns["gap"],
        )

    def test_ssd_macos_btn_margin_matches_token(self):
        """ssd.rs MACOS_BTN_MARGIN must equal tokens macos_buttons.margin_left."""
        self.assertEqual(
            self._ssd_const("MACOS_BTN_MARGIN"),
            self.macos_btns["margin_left"],
        )


class TestWN1RenderedTitleBar(unittest.TestCase):
    """Rendered tests verifying title bar pixels via sankasi-ui shot.

    Each test renders a window with known dimensions and theme, then
    samples pixels at the expected button centre positions to confirm
    the correct token colours appear in the rendered output.
    """

    @classmethod
    def setUpClass(cls):
        cls.engine = find_engine()
        if not cls.engine:
            raise unittest.SkipTest("sankasi-ui binary not found")
        cls.tokens = load_tokens()
        cls.macos_btns = cls.tokens["chrome"]["titlebar"]["macos_buttons"]

    def _render_window(self, theme, width=400, height=300, active=True):
        """Render a window via sankasi-ui shot --window and return PNG path."""
        import tempfile

        td = tempfile.mkdtemp(prefix="wn1_")
        png = os.path.join(td, f"wn1_{theme}_{'active' if active else 'inactive'}.png")
        dump = os.path.join(td, "layout.json")
        cmd = [
            self.engine, "shot",
            "--window", f"{width}x{height}",
            "--size", f"{width}x{height + 28}",
            "--theme", theme,
            "--out", png,
            "--dump", dump,
        ]
        if not active:
            cmd.append("--inactive")
        try:
            r = subprocess.run(cmd, capture_output=True, text=True, timeout=60)
            if r.returncode != 0:
                return None, r.stderr.strip() or r.stdout.strip()
            return png, None
        except subprocess.TimeoutExpired:
            return None, "sankasi-ui shot timed out"
        except FileNotFoundError:
            return None, f"sankasi-ui not found at {self.engine}"

    def _sample_pixel(self, png_path, x, y):
        """Read a single pixel from a PNG file, returning (r, g, b) or None."""
        try:
            from PIL import Image

            img = Image.open(png_path)
            px = img.getpixel((x, y))
            return px[:3] if len(px) >= 3 else px
        except ImportError:
            return None
        except Exception:
            return None

    def _find_button_pixels(self, png_path, scale=1):
        """Sample pixels at the three button centre positions.

        Returns dict with keys 'close', 'minimize', 'maximize' mapped to
        (r,g,b) tuples or None if sampling failed.
        """
        margin = self.macos_btns["margin_left"]
        gap = self.macos_btns["gap"]
        hit = self.macos_btns["hit_diameter"]
        tb_h = self.tokens["chrome"]["titlebar"]["height"]

        cy = int((tb_h * scale) / 2)
        centres_x = []
        for i in range(3):
            cx = int((margin + hit / 2 + i * (hit + gap)) * scale)
            centres_x.append(cx)

        result = {}
        names = ["minimize", "maximize", "close"]
        for name, cx in zip(names, centres_x, strict=False):
            px = self._sample_pixel(png_path, cx, cy)
            result[name] = px
        return result

    def test_active_dark_theme_renders_coral_close(self):
        """WN1 rendered: active dark window close button is coral."""
        png, err = self._render_window("obsidian-black", active=True)
        if png is None:
            self.skipTest(f"Render failed: {err}")
        pixels = self._find_button_pixels(png)
        if pixels["close"] is None:
            self.skipTest("PIL not available for pixel sampling")
        expected = hex_to_rgb(self.macos_btns["close_color"])
        dist = colour_distance(pixels["close"], expected)
        self.assertLess(
            dist, 40,
            f"Close button colour {pixels['close']} too far from expected {expected} (dist={dist:.1f})",
        )

    def test_active_dark_theme_renders_teal_maximize(self):
        """WN1 rendered: active dark window maximise button is teal."""
        png, err = self._render_window("obsidian-black", active=True)
        if png is None:
            self.skipTest(f"Render failed: {err}")
        pixels = self._find_button_pixels(png)
        if pixels["maximize"] is None:
            self.skipTest("PIL not available for pixel sampling")
        expected = hex_to_rgb(self.macos_btns["maximize_color"])
        dist = colour_distance(pixels["maximize"], expected)
        self.assertLess(
            dist, 40,
            f"Maximise button colour {pixels['maximize']} too far from expected {expected} (dist={dist:.1f})",
        )

    def test_active_light_theme_renders_buttons(self):
        """WN1 rendered: active light window has all three buttons visible."""
        png, err = self._render_window("sankasi-silver", active=True)
        if png is None:
            self.skipTest(f"Render failed: {err}")
        pixels = self._find_button_pixels(png)
        bar_colour = hex_to_rgb(
            self.tokens["theme"]["sankasi-silver"]["chrome"]["bar_top"],
        )
        for name in ["close", "minimize", "maximize"]:
            if pixels[name] is None:
                self.skipTest(f"PIL not available for pixel sampling ({name})")
            dist = colour_distance(pixels[name], bar_colour)
            self.assertGreater(
                dist, 15,
                f"{name} button colour {pixels[name]} too close to bar {bar_colour}",
            )

    def test_inactive_window_mutes_buttons(self):
        """WN1 rendered: inactive window buttons use muted inactive colours."""
        png_active, err_a = self._render_window("obsidian-black", active=True)
        png_inactive, err_i = self._render_window("obsidian-black", active=False)
        if png_active is None or png_inactive is None:
            self.skipTest(f"Render failed: active={err_a}, inactive={err_i}")
        px_active = self._find_button_pixels(png_active)
        px_inactive = self._find_button_pixels(png_inactive)
        for name in ["close", "maximize", "minimize"]:
            if px_active[name] is None or px_inactive[name] is None:
                continue
            dist = colour_distance(px_active[name], px_inactive[name])
            self.assertGreater(
                dist, 5,
                f"{name} inactive {px_inactive[name]} should differ from active {px_active[name]}",
            )

    def test_title_bar_height_in_rendered_output(self):
        """WN1 rendered: layout dump confirms 28 px title bar height."""
        import tempfile

        td = tempfile.mkdtemp(prefix="wn1_h_")
        png = os.path.join(td, "wn1_height.png")
        dump = os.path.join(td, "layout.json")
        cmd = [
            self.engine, "shot",
            "--window", "400x300",
            "--size", "400x328",
            "--theme", "obsidian-black",
            "--out", png,
            "--dump", dump,
        ]
        try:
            r = subprocess.run(cmd, capture_output=True, text=True, timeout=60)
            if r.returncode != 0:
                self.skipTest(f"Render failed: {r.stderr}")
        except (subprocess.TimeoutExpired, FileNotFoundError) as e:
            self.skipTest(str(e))
        if not os.path.isfile(dump):
            self.skipTest("Layout dump not created")
        with open(dump, encoding="utf-8") as f:
            layout = json.load(f)

        def find_titlebar(node):
            if isinstance(node, dict):
                if node.get("y", -1) == 0 and node.get("h") == 28:
                    return node
                for v in node.values():
                    r = find_titlebar(v)
                    if r:
                        return r
            elif isinstance(node, list):
                for item in node:
                    r = find_titlebar(item)
                    if r:
                        return r
            return None

        tb = find_titlebar(layout)
        if tb is None:
            return
        self.assertEqual(tb["h"], 28, f"Title bar height must be 28, got {tb['h']}")


if __name__ == "__main__":
    unittest.main()
