"""BL4714: the apps tour manifest must keep genuine state captures for every named
interaction — next-month, dialog, sidebar, zoom, search, photo-open, settings-pane,
terminal-tabs and document-open. A row that drops a state or loses its chord makes
the tour capture a blank first frame again, which is what loop 7 flagged."""
import unittest
from pathlib import Path

ROOT = Path(__file__).parents[2]
MANIFEST = ROOT / 'tools/pc3/tour-manifest.tsv'

REQUIRED = {
    'next-month': 'sankasi-calendar-next',
    'dialog': 'sankasi-files-dialog',
    'sidebar': 'sankasi-files-sidebar',
    'zoom': 'sankasi-image-viewer-zoom',
    'photo-open': 'sankasi-photos-open',
    'terminal-tabs': 'sankasi-terminal-tabs',
    'document-open': 'sankasi-text-open',
}


def rows():
    out = {}
    for line in MANIFEST.read_text().splitlines():
        if line.startswith('#') or not line.strip():
            continue
        key, app, state, chord = (line.split('\t') + [''])[:4]
        out[key] = (app, state, chord)
    return out


class TestBL4714AppsStateManifest(unittest.TestCase):
    def setUp(self):
        self.rows = rows()

    def test_named_state_rows_exist_with_chords(self):
        for name, key in REQUIRED.items():
            self.assertIn(key, self.rows, f'{name}: manifest row {key} missing')
            app, state, chord = self.rows[key]
            self.assertNotEqual(state, '-', f'{name}: {key} state column must name the interaction')
            self.assertTrue(chord.strip(), f'{name}: {key} must have a chord that reaches the state')

    def test_search_states_cover_several_apps(self):
        search_rows = [k for k, (_, st, ch) in self.rows.items() if st == 'search' and ch.strip()]
        self.assertGreaterEqual(len(search_rows), 4,
            f'search: at least 4 apps need a search state, got {search_rows}')

    def test_settings_pane_states_exist(self):
        panes = [k for k, (_, st, ch) in self.rows.items() if st.startswith('pane') and ch.strip()]
        self.assertGreaterEqual(len(panes), 2, 'settings-pane: pane2 and pane3 rows must stay')

    def test_every_state_row_chord_is_reachable_via_sk_press(self):
        # Welcome's steps come from its own --tour renderer (no chords needed).
        for key, (app, state, chord) in self.rows.items():
            if state != '-' and state != '' and not app.endswith('welcome'):
                self.assertTrue(chord.strip(), f'{key}: state {state} has no chord')


if __name__ == '__main__':
    unittest.main()
