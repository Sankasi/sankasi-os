"""Real filesystem tests for the fixed-path completion helper; never touches host /var/lib."""
import importlib.machinery
import importlib.util
from pathlib import Path
import stat
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import json

ROOT = Path(__file__).resolve().parents[2]
HELPER = ROOT / 'image/libexec/sankasi-finish-welcome'
loader = importlib.machinery.SourceFileLoader('finish_welcome', str(HELPER))
spec = importlib.util.spec_from_loader(loader.name, loader)
helper = importlib.util.module_from_spec(spec)
loader.exec_module(helper)


class WelcomeCompletion(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.state = Path(self.tmp.name)
        self.pending = self.state / 'welcome-done'
        self.completed = self.state / 'welcome-completed'
        self.handoff = self.state / 'installer-handoff.json'
        self.pending.touch()
        self.handoff.write_text('{"username":"sankasi"}')

    def test_commits_system_flag_cleans_handoff_and_is_idempotent(self):
        helper.finish(self.state)
        self.assertEqual(self.completed.read_text(), 'done\n')
        self.assertEqual(stat.S_IMODE(self.completed.stat().st_mode), 0o644)
        self.assertFalse(self.pending.exists())
        self.assertFalse(self.handoff.exists())
        helper.finish(self.state)
        self.assertEqual(self.completed.read_text(), 'done\n')
        self.assertEqual(list(self.state.glob('.welcome-*')), [])

    def test_failed_publish_preserves_pending_and_handoff(self):
        with patch.object(helper.os, 'replace', side_effect=PermissionError('read-only')):
            with self.assertRaises(PermissionError):
                helper.finish(self.state)
        self.assertFalse(self.completed.exists())
        self.assertTrue(self.pending.exists())
        self.assertTrue(self.handoff.exists())
        self.assertEqual(list(self.state.glob('.welcome-*')), [])

    def test_interrupted_cleanup_keeps_durable_completion(self):
        original = Path.unlink
        def fail_pending(path, *args, **kwargs):
            if path == self.pending:
                raise PermissionError('interrupted cleanup')
            return original(path, *args, **kwargs)
        with patch.object(Path, 'unlink', fail_pending):
            with self.assertRaises(PermissionError):
                helper.finish(self.state)
        self.assertEqual(self.completed.read_text(), 'done\n')
        self.assertTrue(self.pending.exists())
        helper.finish(self.state)
        self.assertFalse(self.pending.exists())

    def test_live_system_cannot_be_armed_by_finishing(self):
        self.pending.unlink()
        with self.assertRaises(RuntimeError):
            helper.finish(self.state)
        self.assertFalse(self.completed.exists())

    def test_completed_symlink_never_overwrites_its_target(self):
        victim = self.state / 'unrelated'
        victim.write_text('keep')
        self.completed.symlink_to(victim)
        helper.finish(self.state)
        self.assertEqual(victim.read_text(), 'keep')
        self.assertFalse(self.completed.is_symlink())

    def test_cli_rejects_arguments_before_any_mutation(self):
        result = subprocess.run([str(HELPER), str(self.state)], capture_output=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertTrue(self.pending.exists())
        self.assertFalse(self.completed.exists())

    def test_policy_only_allows_fixed_unit_start_for_active_local_session(self):
        rule = ROOT / 'image/polkit/rules.d/49-sankasi-welcome.rules'
        script = r"""
const fs = require('fs'), vm = require('vm');
let authorize;
vm.runInNewContext(fs.readFileSync(process.argv[1], 'utf8'), {
    polkit: {addRule: rule => authorize = rule, Result: {YES: 'yes'}}
});
const cases = JSON.parse(process.argv[2]);
process.stdout.write(JSON.stringify(cases.map(c => authorize({
    id: c.id, lookup: key => c[key]
}, {active: c.active, local: c.local}) === 'yes')));
"""
        normal = dict(id='org.freedesktop.systemd1.manage-units',
                      unit='sankasi-finish-welcome.service', verb='start', active=True, local=True)
        cases = [normal] + [dict(normal, **change) for change in [
            dict(unit='sshd.service'), dict(unit='../sankasi-finish-welcome.service'),
            dict(verb='stop'), dict(verb='restart'), dict(active=False),
            dict(local=False), dict(id='org.freedesktop.systemd1.manage-unit-files')]]
        result = subprocess.run(['node', '-e', script, str(rule), json.dumps(cases)],
                                capture_output=True, text=True, check=True)
        self.assertEqual(json.loads(result.stdout), [True] + [False] * (len(cases) - 1))
        unit = (ROOT / 'image/systemd/sankasi-finish-welcome.service').read_text()
        self.assertIn('ExecStart=/usr/libexec/sankasi-finish-welcome\n', unit)
        self.assertIn('NoNewPrivileges=yes\n', unit)
        self.assertIn('ReadWritePaths=/var/lib/sankasi\n', unit)


if __name__ == '__main__':
    unittest.main()
