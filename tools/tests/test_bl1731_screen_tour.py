"""BL1731: the PC3 screen tour manifest names only live surfaces and every step is a distinct, handled action."""
import json
import re
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).parents[2]
PC3 = ROOT / 'tools/pc3'
MANIFEST = json.loads((PC3 / 'tour-manifest.json').read_text())
SCRIPT = (PC3 / 'screen-tour.sh').read_text()
ACTIONS = {'none', 'key', 'search', 'overview', 'bar', 'app', 'settings', 'two-windows', 'switcher', "appenv", "appkeys", "window-menu", "notifications", "lock", "lock-picker", "switcher-files"}


def bar_kinds():
    src = (ROOT / 'shell/top-bar-native/src/bar.rs').read_text()
    body = src[src.index('pub fn kind_name'):]
    body = body[:body.index('\n    }\n')]
    return set(re.findall(r'=> "([a-z]+)"', body))


class TourManifest(unittest.TestCase):
    def test_every_step_has_id_action_and_settle(self):
        ids = [s['id'] for s in MANIFEST['steps']]
        self.assertEqual(len(ids), len(set(ids)), 'duplicate capture id')
        for s in MANIFEST['steps']:
            self.assertRegex(s['id'], r'^\d\d-[a-z0-9-]+$')
            self.assertIn(s['action'], ACTIONS, s['id'])
            self.assertGreaterEqual(s['settle'], 0, s['id'])

    def test_no_capture_refers_to_the_removed_hub(self):
        for s in MANIFEST['steps']:
            self.assertNotIn('hub', json.dumps(s).lower(), f"{s['id']} names the removed hub")
        self.assertNotIn('02-hub', SCRIPT)
        self.assertNotRegex(SCRIPT.replace('BL1731', ''), r'bxx\s+hub')

    def test_every_capture_maps_to_a_live_surface(self):
        kinds = bar_kinds()
        self.assertIn('wifi', kinds)
        apps = {'sankasi-files', 'sankasi-terminal', 'sankasi-store'}
        for s in MANIFEST['steps']:
            if s['action'] == 'bar':
                self.assertIn(s['arg'], kinds, f"{s['id']}: no bar element of that kind")
            if s['action'] == 'app':
                self.assertIn(s['arg'], apps, s['id'])
                self.assertTrue((ROOT / 'apps' / s['arg'].replace('sankasi-', '')).is_dir(), s['id'])
            if s['action'] == 'settings':
                self.assertTrue((ROOT / 'apps/settings').is_dir())

    def test_no_two_captures_do_the_same_thing(self):
        seen = {}
        for s in MANIFEST['steps']:
            key = (s['action'], s['arg'])
            if s['action'] != 'none':
                self.assertNotIn(key, seen, f"{s['id']} repeats {seen.get(key)}")
                seen[key] = s['id']
        self.assertEqual(sum(1 for s in MANIFEST['steps'] if s['action'] == 'none'), 1, 'only 01-desktop is a bare desktop')

    def test_the_script_handles_every_action_and_is_valid_shell(self):
        for a in ACTIONS:
            self.assertRegex(SCRIPT, rf'(?m)^\s*{re.escape(a)}\)', f'script has no case for {a}')
        subprocess.run(['bash', '-n', str(PC3 / 'screen-tour.sh')], check=True)


if __name__ == '__main__':
    unittest.main()
