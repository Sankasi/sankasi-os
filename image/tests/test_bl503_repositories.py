"""Real filesystem and GPG regression tests; no host apt mutation or polkit prompt."""
import importlib.machinery
import importlib.util
import json
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

sys.dont_write_bytecode = True

HELPER = Path(__file__).resolve().parents[1] / 'libexec/sankasi-repo-helper'
loader = importlib.machinery.SourceFileLoader('repo_helper', str(HELPER))
spec = importlib.util.spec_from_loader(loader.name, loader)
helper = importlib.util.module_from_spec(spec)
loader.exec_module(helper)


class Repositories(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.home = tempfile.TemporaryDirectory()
        home = Path(cls.home.name)
        home.chmod(0o700)
        cls.gpg = ['/usr/bin/gpg', '--homedir', str(home), '--batch', '--pinentry-mode', 'loopback', '--passphrase', '']
        subprocess.run(cls.gpg + ['--quick-generate-key', 'BL503 test <bl503@example.invalid>', 'ed25519', 'sign', '0'], check=True, capture_output=True)
        cls.key = subprocess.run(cls.gpg + ['--armor', '--export'], check=True, capture_output=True).stdout.decode()
        cls.fpr = helper.fingerprint(cls.key)

    @classmethod
    def tearDownClass(cls):
        cls.home.cleanup()

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.apt = Path(self.tmp.name) / 'apt'
        self.dest = self.apt / 'sources.list.d'
        self.dest.mkdir(parents=True)
        self.keys = self.apt / 'keyrings'

    def apply(self, **request):
        return helper.apply(request, self.apt, self.keys)

    def add(self, **overrides):
        request = dict(op='add', line='deb https://vendor.example/apt stable main', key=self.key, confirmed=self.fpr)
        request.update(overrides)
        return self.apply(**request)

    def test_real_gpg_inspection_and_helper_stdin_protocol(self):
        self.assertEqual(len(self.fpr), 40)
        result = subprocess.run([str(HELPER)], input=json.dumps(dict(op='inspect', key=self.key)), text=True, capture_output=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout), {'ok': self.fpr})
        with self.assertRaises(ValueError):
            helper.fingerprint('-----BEGIN PGP PUBLIC KEY BLOCK-----\nnot a key')

    def test_public_key_file_cannot_contain_an_appended_private_key(self):
        secret = subprocess.run(self.gpg + ['--armor', '--export-secret-keys'], check=True, capture_output=True).stdout.decode()
        with self.assertRaises(ValueError):
            self.add(key=self.key + secret)
        self.assertEqual(list(self.dest.iterdir()), [])
        self.assertFalse(self.keys.exists())

    def test_add_scopes_to_exact_confirmed_key_with_readable_permissions(self):
        self.add()
        source, = self.dest.glob('*.list')
        key, = self.keys.glob('*.asc')
        self.assertEqual(source.read_text(), f'deb [signed-by={key}] https://vendor.example/apt stable main\n')
        self.assertEqual(key.read_text(), self.key)
        self.assertEqual(key.stat().st_mode & 0o777, 0o644)
        self.assertEqual(source.stat().st_mode & 0o777, 0o644)
        original = source.read_bytes()
        with self.assertRaises(FileExistsError):
            self.add()
        self.assertEqual(source.read_bytes(), original)
        self.assertEqual(key.read_text(), self.key)

    def test_source_creation_failure_rolls_back_new_key_without_clobbering_source(self):
        stem = 'sankasi-third-party-' + helper.hashlib.sha256(b'deb https://vendor.example/apt stable main').hexdigest()[:20]
        source = self.dest / (stem + '.list')
        source.write_text('# Existing local configuration\n')
        with self.assertRaises(FileExistsError):
            self.add()
        self.assertEqual(source.read_text(), '# Existing local configuration\n')
        self.assertEqual(list(self.keys.iterdir()), [])

    def test_unconfirmed_or_mismatched_fingerprint_never_writes(self):
        for confirmed in ['', self.fpr[:-1] + ('0' if self.fpr[-1] != '0' else '1')]:
            with self.assertRaisesRegex(ValueError, 'Confirm'):
                self.add(confirmed=confirmed)
            self.assertEqual(list(self.dest.iterdir()), [])
            self.assertFalse(self.keys.exists())

    def test_cannot_bypass_signatures_or_inject_another_source(self):
        for line in ['deb [trusted=yes] https://vendor.example/apt stable main',
                     'deb [signed-by=/tmp/evil] https://vendor.example/apt stable main',
                     'deb http://vendor.example/apt stable main',
                     'deb https://vendor.example/apt stable main\ndeb https://evil stable main',
                     'deb https://vendor.example/apt stable main;touch /tmp/evil']:
            with self.subTest(line=line), self.assertRaises(ValueError):
                self.add(line=line)
        self.assertEqual(list(self.dest.iterdir()), [])

    def test_legacy_toggle_keeps_comments_other_entries_and_final_newline(self):
        raw = 'deb https://deb.debian.org/debian trixie main'
        path = self.apt / 'sources.list'
        original = '# Important comment\n' + raw + '\n# Another comment\n'
        path.write_text(original)
        self.apply(op='toggle', file='sources.list', line_number=2, raw=raw, enabled=False)
        self.assertEqual(path.read_text(), original.replace(raw, '# ' + raw))
        self.apply(op='toggle', file='sources.list', line_number=2, raw='# ' + raw, enabled=True)
        self.assertEqual(path.read_text(), original)

    def test_deb822_toggle_preserves_signed_by_and_other_stanza(self):
        source = Path(__file__).resolve().parents[1] / 'sankasi-sources/etc/apt/sources.list.d/sankasi.sources'
        raw = source.read_text().rstrip('\n')
        other = 'Types: deb\nURIs: https://deb.debian.org/debian\nSuites: trixie\nComponents: main\n'
        path = self.dest / 'sankasi.sources'
        path.write_text(raw + '\n\n' + other)
        self.apply(op='toggle', file=path.name, line_number=1, raw=raw, enabled=False)
        self.assertEqual(path.read_text(), raw.replace('Enabled: yes', 'Enabled: no') + '\n\n' + other)
        disabled = raw.replace('Enabled: yes', 'Enabled: no')
        self.apply(op='toggle', file=path.name, line_number=1, raw=disabled, enabled=True)
        self.assertEqual(path.read_text(), raw + '\n\n' + other)

    def test_default_enabled_deb822_is_toggled_and_preserves_no_final_newline(self):
        raw = 'Types: deb\nURIs: https://deb.debian.org/debian\nSuites: trixie\nComponents: main'
        path = self.dest / 'debian.sources'
        path.write_text(raw)
        self.apply(op='toggle', file=path.name, line_number=1, raw=raw, enabled=False)
        self.assertEqual(path.read_text(), 'Enabled: no\n' + raw)

    def test_stale_line_partial_stanza_and_path_traversal_refused(self):
        raw = 'deb https://deb.debian.org/debian trixie main'
        path = self.dest / 'debian.list'
        path.write_text(raw + '\n')
        for name, text in [('../sources.list', raw), ('/etc/passwd', raw), ('debian.list', raw[:-4])]:
            with self.subTest(name=name), self.assertRaises(ValueError):
                self.apply(op='toggle', file=name, line_number=1, raw=text, enabled=False)
        path.write_text('# changed by another editor\n')
        with self.assertRaisesRegex(ValueError, 'changed'):
            self.apply(op='toggle', file=path.name, line_number=1, raw=raw, enabled=False)
        self.assertEqual(path.read_text(), '# changed by another editor\n')
        stanza = 'Types: deb\nURIs: https://vendor.example/\nSuites: stable\nComponents: main'
        source = self.dest / 'vendor.sources'
        source.write_text(stanza)
        with self.assertRaisesRegex(ValueError, 'entire'):
            self.apply(op='toggle', file=source.name, line_number=1, raw='Types: deb', enabled=False)
        self.assertEqual(source.read_text(), stanza)

    def test_added_source_is_parsed_by_real_apt_without_network(self):
        self.add()
        source, = self.dest.glob('*.list')
        lists = Path(self.tmp.name) / 'lists'
        lists.mkdir()
        result = subprocess.run(['/usr/bin/apt-get', '--print-uris',
                                 '-o', f'Dir::Etc::sourcelist={source}',
                                 '-o', 'Dir::Etc::sourceparts=-',
                                 '-o', f'Dir::State::lists={lists}',
                                 'update'], capture_output=True, text=True, timeout=15)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('https://vendor.example/apt/dists/stable/InRelease', result.stdout)

    def test_polkit_policy_authenticates_fixed_helper_for_all_sessions(self):
        policy = HELPER.parents[1] / 'polkit/org.sankasi.repositories.policy'
        action = ET.parse(policy).getroot().find('action')
        self.assertEqual(action.attrib['id'], 'org.sankasi.repositories.change')
        self.assertEqual(action.find('annotate').text, '/usr/libexec/sankasi-repo-helper')
        self.assertTrue(all(value.text == 'auth_admin' for value in action.find('defaults')))

    def test_symbolic_link_refused(self):
        target = Path(self.tmp.name) / 'unrelated'
        raw = 'deb https://vendor.example stable main'
        target.write_text(raw)
        (self.dest / 'vendor.list').symlink_to(target)
        with self.assertRaisesRegex(ValueError, 'symbolic'):
            self.apply(op='toggle', file='vendor.list', line_number=1, raw=raw, enabled=False)
        self.assertEqual(target.read_text(), raw)


class UpdateChannel(unittest.TestCase):
    """BL3340: the helper's `suite` operation points the Sankasi repository at a channel's suite."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.apt = Path(self.tmp.name) / 'apt'
        (self.apt / 'sources.list.d').mkdir(parents=True)
        self.file = self.apt / 'sources.list.d' / 'sankasi.sources'
        self.file.write_text('X-Repolib-Name: Sankasi OS\nEnabled: yes\nTypes: deb\nURIs: http://example.invalid/\nSuites: unstable\nComponents: main\n')

    def test_each_channel_rewrites_only_the_suites_line(self):
        for suite in ('stable', 'testing', 'unstable'):
            helper.apply({'op': 'suite', 'suite': suite}, apt=self.apt)
            text = self.file.read_text()
            self.assertIn('Suites: ' + suite + '\n', text)
            self.assertIn('URIs: http://example.invalid/\n', text)
            self.assertIn('Components: main\n', text)

    def test_an_unknown_suite_or_a_symlinked_file_is_refused(self):
        with self.assertRaises(ValueError):
            helper.apply({'op': 'suite', 'suite': 'experimental; rm -rf /'}, apt=self.apt)
        self.assertIn('Suites: unstable', self.file.read_text())
        real = self.apt / 'real'
        real.write_text(self.file.read_text())
        self.file.unlink()
        self.file.symlink_to(real)
        with self.assertRaises(ValueError):
            helper.apply({'op': 'suite', 'suite': 'stable'}, apt=self.apt)


if __name__ == '__main__':
    unittest.main()
