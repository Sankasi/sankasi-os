"""BL4816: every state chord the apps tour manifests spell out resolves in sk-press.

The tours establish each named state by feeding the manifest's chords to
sk-press (tools/pc3/tour-apps.sh). A chord that sk-press cannot resolve makes
sk-press exit before pressing anything, so the state is never established and
the state capture equals the default screen — exactly the loop 8 finding
(next month, dialog, sidebar, zoom, search, panes and tabs indistinguishable).
The test parses both manifests' chords through the real sk-press keymap.
"""
import importlib.util
import unittest
from pathlib import Path

ROOT = Path(__file__).parents[2]


def sk_press():
    spec = importlib.util.spec_from_file_location('sk_press_bl4816', ROOT / 'tools' / 'sk-press.py')
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


def manifest_chords():
    """Every key sk-press must handle: the apps tour manifest's state chords (one
    chord per sk-press call, space-separated chords are separate calls) and the
    core tour's appkeys sequences (also space-separated single presses)."""
    chords = set()
    tsv = ROOT / 'tools/pc3/tour-manifest.tsv'
    for line in tsv.read_text().splitlines():
        if line.startswith('#'):
            continue
        parts = line.split('\t')
        if len(parts) >= 4 and parts[3].strip():
            chords.update(parts[3].split())
    json_manifest = ROOT / 'tools/pc3/tour-manifest.json'
    data = json_manifest.read_text()
    import re
    for seq in re.findall(r'"arg": "[^"]*@([^"]+)"', data):
        chords.update(seq.split())
    return sorted(chords)


class StateChordsResolve(unittest.TestCase):
    def test_every_manifest_chord_resolves(self):
        m = sk_press()
        chords = manifest_chords()
        self.assertTrue(chords, 'the manifests must name at least one chord')
        bad = []
        for chord in chords:
            for key in chord.split('+'):
                try:
                    m.resolve_keycode(key)
                except ValueError:
                    bad.append(f'{chord} (key {key})')
        self.assertEqual(bad, [], 'chords sk-press cannot resolve: ' + ', '.join(bad))

    def test_the_loop8_state_chords_press_real_keys(self):
        m = sk_press()
        # the states the design loop 8 review found indistinguishable
        self.assertEqual(m.parse_chord('ctrl+shift+n'), [29, 42, 49], 'files dialog')
        self.assertEqual(m.parse_chord('ctrl+f'), [29, 33], 'search')
        self.assertEqual(m.parse_chord('ctrl+shift+t'), [29, 42, 20], 'terminal tabs')
        self.assertEqual(m.parse_chord('ctrl+o'), [29, 24], 'opened content')
        self.assertEqual(m.parse_chord('plus'), [78], 'viewer zoom')


if __name__ == '__main__':
    unittest.main()
