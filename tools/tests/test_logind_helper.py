"""BL488: exercise the installed helper's real parser and atomic file writer."""
import importlib.machinery
import importlib.util
from pathlib import Path
import stat
import subprocess
import tempfile
import unittest
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[2]
HELPER = ROOT / 'image/libexec/sankasi-logind-helper'
loader = importlib.machinery.SourceFileLoader('sankasi_logind_helper', str(HELPER))
spec = importlib.util.spec_from_loader(loader.name, loader)
helper = importlib.util.module_from_spec(spec)
loader.exec_module(helper)
VALID = '[Login]\nIdleAction=suspend\nIdleActionSec=1800\nHandleLidSwitch=lock\n'


class LogindHelperTests(unittest.TestCase):
    def test_atomic_dropin_preserves_neighbors_and_sets_readable_mode(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            neighbor = root / 'other.conf'
            neighbor.write_text('[Login]\nHandlePowerKey=ignore\n')
            target = root / 'sankasi-power.conf'
            helper.write_dropin(target, VALID)
            self.assertEqual(target.read_text(), '# Written by Sankasi Settings\n' + VALID)
            self.assertEqual(stat.S_IMODE(target.stat().st_mode), 0o644)
            self.assertEqual(neighbor.read_text(), '[Login]\nHandlePowerKey=ignore\n')
            helper.write_dropin(target, VALID.replace('1800', '0').replace('IdleAction=suspend', 'IdleAction=ignore'))
            self.assertIn('IdleAction=ignore\nIdleActionSec=0', target.read_text())
            self.assertEqual(set(p.name for p in root.iterdir()), {'other.conf', 'sankasi-power.conf'})

    def test_invalid_payloads_never_change_existing_file(self):
        invalid = [VALID + 'HandlePowerKey=poweroff\n', VALID.replace('1800', '-1'),
                   VALID.replace('1800', '604801'), VALID.replace('1800', '1min'),
                   VALID.replace('suspend', 'shell'), VALID.replace('lock', 'lock\n[Other]'),
                   VALID.replace('HandleLidSwitch=lock', 'IdleAction=lock'), 'x' * 4097]
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / 'policy.conf'
            target.write_text('original')
            for content in invalid:
                with self.subTest(content=content[:90]):
                    with self.assertRaises(ValueError):
                        helper.write_dropin(target, content)
                    self.assertEqual(target.read_text(), 'original')
                    self.assertEqual(list(Path(tmp).iterdir()), [target])

    def test_atomic_replace_does_not_follow_destination_symlink(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            unrelated = root / 'unrelated'
            unrelated.write_text('untouched')
            target = root / 'policy.conf'
            target.symlink_to(unrelated)
            helper.write_dropin(target, VALID)
            self.assertFalse(target.is_symlink())
            self.assertEqual(unrelated.read_text(), 'untouched')

    def test_cli_rejects_arbitrary_destination_even_when_caller_is_root(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / 'arbitrary.conf'
            result = subprocess.run([str(HELPER), str(target)], input=VALID, text=True, capture_output=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('only the Sankasi logind drop-in', result.stderr)
            self.assertFalse(target.exists())

    def test_policy_requires_admin_and_both_package_paths_install_helper(self):
        policy = ET.parse(ROOT / 'image/polkit/org.sankasi.power.policy').getroot()
        action = policy.find('action')
        self.assertEqual(action.attrib['id'], 'org.sankasi.power.set')
        self.assertEqual(action.find('annotate').text, '/usr/libexec/sankasi-logind-helper')
        for state in ['allow_any', 'allow_inactive', 'allow_active']:
            self.assertTrue(action.find('defaults/' + state).text.startswith('auth_admin'))
        for script in ['build-deb.sh', 'build-unified-deb.sh']:
            text = (ROOT / 'image' / script).read_text()
            self.assertIn('install -m 755 "$IMAGE_DIR/libexec/sankasi-logind-helper" "$STG/usr/libexec/sankasi-logind-helper"', text)
            self.assertIn('"$STG/usr/share/polkit-1/actions/org.sankasi.power.policy"', text)


if __name__ == '__main__':
    unittest.main()
