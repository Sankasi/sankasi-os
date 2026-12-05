"""Headless unit tests for docs/own-shell/milestone-m1-bootable-session.md rows 194-197.

Validates design token source file against M1 visual QA requirements.
These tests parse design/tokens.src.json and assert structural correctness
without requiring a running compositor or display.

Rows 198-199 (focus indicator, visual artefacts) and 203-205 (frame times)
require runtime compositor state and cannot be tested headlessly.
"""

import json
from pathlib import Path

import pytest

REPO_ROOT = Path(__file__).resolve().parents[2]
TOKENS_SRC = REPO_ROOT / "design" / "tokens.src.json"


@pytest.fixture(scope="module")
def tokens():
    with open(TOKENS_SRC, encoding="utf-8") as f:
        return json.load(f)


class TestM1VisualTokenValidation:
    """Headless token validation for M1 milestone rows 194-197."""

    def test_token_colours_have_required_keys(self, tokens):
        """QA row 194: Token colours include background, surface, accent, foreground."""
        color = tokens.get("color", {})
        dark = color.get("dark", {})
        required = {"bg", "panel", "accent", "fg"}
        present = set(dark.keys())
        missing = required - present
        assert not missing, (
            f"Dark theme missing required colour tokens: {missing}"
        )

    def test_spacing_grid_has_8px_base_unit(self, tokens):
        """QA row 196: Spacing follows token grid with 8px base unit."""
        space = tokens.get("space", {})
        assert space.get("2") == 8, (
            f"space.2 must be 8px (base unit), got {space.get('2')}"
        )
        # Verify other spacings are multiples of 4 (half-grid)
        for key, val in space.items():
            if isinstance(val, (int, float)) and key.isdigit():
                assert val % 4 == 0, (
                    f"space.{key}={val} is not a multiple of 4px grid"
                )

    def test_radius_tokens_exist_with_lg_key(self, tokens):
        """QA row 197: Window chrome border radius token 'lg' exists."""
        radius = tokens.get("radius", {})
        assert "lg" in radius, "radius.lg token must exist"
        assert isinstance(radius["lg"], (int, float)), (
            f"radius.lg must be numeric, got {type(radius['lg'])}"
        )
        assert radius["lg"] > 0, "radius.lg must be positive"

    def test_radius_scale_is_ordered(self, tokens):
        """QA row 197: Radius scale steps are monotonically increasing."""
        radius = tokens.get("radius", {})
        ordered_keys = ["none", "xs", "sm", "md", "lg", "xl", "pill"]
        values = []
        for k in ordered_keys:
            if k in radius and isinstance(radius[k], (int, float)):
                values.append(radius[k])
        for i in range(1, len(values)):
            assert values[i] >= values[i - 1], (
                f"Radius scale not monotonic: {list(zip(ordered_keys, values, strict=False))}"
            )

    def test_typography_scale_has_body_and_caption(self, tokens):
        """QA row 195: Typography scale includes body and caption sizes."""
        scale = tokens.get("type", {}).get("scale", {})
        assert "body" in scale, "type.scale must include 'body'"
        assert "caption" in scale, "type.scale must include 'caption'"
        assert scale["body"]["size"] > 0, "body size must be positive"
        assert scale["caption"]["size"] > 0, "caption size must be positive"
        assert scale["body"]["size"] >= scale["caption"]["size"], (
            "body size must be >= caption size"
        )

    def test_font_family_includes_sans(self, tokens):
        """QA row 195: Font family stack includes sans-serif fallback."""
        families = tokens.get("type", {}).get("family", {})
        sans = families.get("sans", [])
        assert len(sans) > 0, "type.family.sans must not be empty"
        assert sans[-1] == "sans-serif", (
            f"sans font stack must end with 'sans-serif', got {sans[-1]}"
        )
