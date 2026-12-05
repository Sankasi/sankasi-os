"""BL455: Files tabs (Ctrl+T, Ctrl+W, Ctrl+PgUp/PgDn) and split view (F3)
with drag between panes; tests.

Validates that the files app UI declares all required testids, state fields,
keyboard shortcuts, and action wiring for tabs and split view functionality.
These are structural tests against app.json — they verify the product has
the right hooks for the compositor to drive.
"""

import json
from pathlib import Path

import pytest

FILES_DIR = Path(__file__).resolve().parents[1]
APP_JSON = FILES_DIR / "ui" / "app.json"


@pytest.fixture(scope="module")
def app_data():
    with open(APP_JSON, encoding="utf-8") as f:
        return json.load(f)


def find_testid(obj, testid):
    """Recursively find a node with the given testid in a JSON tree."""
    if isinstance(obj, dict):
        if obj.get("testid") == testid:
            return obj
        for v in obj.values():
            result = find_testid(v, testid)
            if result is not None:
                return result
    elif isinstance(obj, list):
        for item in obj:
            result = find_testid(item, testid)
            if result is not None:
                return result
    return None


class TestTabsState:
    """Tab state fields must exist for tab management."""

    def test_tabs_state_exists(self, app_data):
        state = app_data.get("state", {})
        assert "tabs" in state, "state.tabs must exist for tab list"
        assert isinstance(state["tabs"], list), "state.tabs must be a list"

    def test_active_tab_state_exists(self, app_data):
        state = app_data.get("state", {})
        assert "active_tab" in state, "state.active_tab must track current tab"

    def test_next_tab_id_state_exists(self, app_data):
        state = app_data.get("state", {})
        assert "next_tab_id" in state, "state.next_tab_id must exist for new tab IDs"


class TestSplitViewState:
    """Split view state fields must exist for dual-pane layout."""

    def test_split_mode_state_exists(self, app_data):
        state = app_data.get("state", {})
        assert "split_mode" in state, "state.split_mode must toggle split view"

    def test_left_pane_path_state_exists(self, app_data):
        state = app_data.get("state", {})
        assert "left_pane_path" in state, "state.left_pane_path must track left pane"

    def test_right_pane_path_state_exists(self, app_data):
        state = app_data.get("state", {})
        assert "right_pane_path" in state, "state.right_pane_path must track right pane"

    def test_drag_source_pane_state_exists(self, app_data):
        state = app_data.get("state", {})
        assert "drag_source_pane" in state, "state.drag_source_pane must track drag origin"


class TestTabBarUI:
    """Tab bar must render with correct testids and roles."""

    def test_tab_bar_exists(self, app_data):
        node = find_testid(app_data, "files-tab-bar")
        assert node is not None, "files-tab-bar must exist"
        assert node.get("role") == "tablist", "tab bar must have role=tablist"

    def test_tabs_list_exists(self, app_data):
        node = find_testid(app_data, "files-tabs-list")
        assert node is not None, "files-tabs-list must exist for dynamic tab rendering"

    def test_new_tab_button_exists_with_action(self, app_data):
        node = find_testid(app_data, "files-new-tab-btn")
        assert node is not None, "files-new-tab-btn must exist"
        assert node.get("type") == "button", "new tab must be a button"
        assert "on_click" in node, "new tab button must have on_click action"
        actions = node["on_click"]
        assert any(
            a.get("set") == "state.tabs" and "push" in a for a in actions
        ), "new tab must push to state.tabs"


class TestSplitViewUI:
    """Split view toggle and panes must render correctly."""

    def test_split_toggle_exists_with_action(self, app_data):
        node = find_testid(app_data, "files-split-toggle")
        assert node is not None, "files-split-toggle must exist"
        assert node.get("type") == "button", "split toggle must be a button"
        assert "on_click" in node, "split toggle must have on_click action"
        actions = node["on_click"]
        assert any(
            a.get("set") == "state.split_mode" for a in actions
        ), "split toggle must modify state.split_mode"

    def test_left_pane_exists(self, app_data):
        node = find_testid(app_data, "files-left-pane")
        assert node is not None, "files-left-pane must exist"
        assert node.get("role") == "region", "left pane must have role=region"

    def test_right_pane_exists_and_is_conditional(self, app_data):
        node = find_testid(app_data, "files-right-pane")
        assert node is not None, "files-right-pane must exist"
        assert node.get("role") == "region", "right pane must have role=region"
        assert "visible" in node, "right pane must have visible binding for split mode"

    def test_close_tab_button_exists(self, app_data):
        node = find_testid(app_data, "files-close-tab-btn")
        assert node is not None, "files-close-tab-btn must exist"
        assert "on_click" in node, "close tab button must have on_click action"


class TestDragBetweenPanes:
    """Both panes must support drag-and-drop for file transfer."""

    def test_left_pane_has_drop_handler(self, app_data):
        node = find_testid(app_data, "files-left-pane")
        assert node is not None, "files-left-pane must exist"
        assert "on_drop" in node, "left pane must have on_drop handler"
        actions = node["on_drop"]
        assert any(
            a.get("set") == "state.left_pane_path" for a in actions
        ), "left pane drop must update state.left_pane_path"

    def test_right_pane_has_drop_handler(self, app_data):
        node = find_testid(app_data, "files-right-pane")
        assert node is not None, "files-right-pane must exist"
        assert "on_drop" in node, "right pane must have on_drop handler"
        actions = node["on_drop"]
        assert any(
            a.get("set") == "state.right_pane_path" for a in actions
        ), "right pane drop must update state.right_pane_path"

    def test_left_file_items_are_draggable(self, app_data):
        left_list = find_testid(app_data, "files-left-file-list")
        assert left_list is not None, "files-left-file-list must exist"
        item = left_list.get("item", {})
        assert item.get("draggable") is True, "left pane items must be draggable"
        assert "on_drag_start" in item, "left pane items must have on_drag_start"

    def test_right_file_items_are_draggable(self, app_data):
        right_list = find_testid(app_data, "files-right-file-list")
        assert right_list is not None, "files-right-file-list must exist"
        item = right_list.get("item", {})
        assert item.get("draggable") is True, "right pane items must be draggable"
        assert "on_drag_start" in item, "right pane items must have on_drag_start"


class TestKeyboardShortcuts:
    """All BL455 keyboard shortcuts must be declared."""

    REQUIRED_SHORTCUTS = {
        "Ctrl+t": "new tab",
        "Ctrl+w": "close tab",
        "Ctrl+PageUp": "previous tab",
        "Ctrl+PageDown": "next tab",
        "F3": "toggle split view",
    }

    @pytest.mark.parametrize("shortcut,description", list(REQUIRED_SHORTCUTS.items()))
    def test_shortcut_declared(self, app_data, shortcut, description):
        shortcuts = app_data.get("shortcuts", {})
        assert shortcut in shortcuts, (
            f"Keyboard shortcut {shortcut!r} ({description}) must be declared"
        )
        actions = shortcuts[shortcut]
        assert isinstance(actions, list) and len(actions) > 0, (
            f"Shortcut {shortcut!r} must have at least one action"
        )

    def test_ctrl_t_creates_new_tab(self, app_data):
        actions = app_data["shortcuts"]["Ctrl+t"]
        assert any(
            a.get("set") == "state.tabs" and "push" in a for a in actions
        ), "Ctrl+T must push a new tab to state.tabs"

    def test_f3_toggles_split_mode(self, app_data):
        actions = app_data["shortcuts"]["F3"]
        assert any(
            a.get("set") == "state.split_mode" for a in actions
        ), "F3 must toggle state.split_mode"


class TestAccessibility:
    """Accessibility announcer must exist for screen reader feedback."""

    def test_a11y_announcer_exists(self, app_data):
        node = find_testid(app_data, "files-a11y-announcer")
        assert node is not None, "files-a11y-announcer must exist"
        assert node.get("role") == "status", "announcer must have role=status"
        assert "bind" in node or "label" in node, (
            "announcer must bind to state.sr_announce or have a label"
        )