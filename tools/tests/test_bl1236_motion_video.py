"""Local fixtures for the PC3 recording collector. Never contacts PC3."""
import importlib.util
import json
from pathlib import Path
import stat
import subprocess
import tempfile
import unittest
from unittest.mock import patch

SCRIPT = Path(__file__).resolve().parents[1] / 'pc3/bl1236-motion-video.py'
spec = importlib.util.spec_from_file_location('motion_video', SCRIPT)
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)


class RecordingFixtures(unittest.TestCase):
    def test_desktop_config_preserves_unrelated_values_and_restores_exact_bytes_and_mode(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / 'desktop.json'
            original = b'{ "theme": {"reduce_motion":false,"accent":"blue"}, "allow_user_screencopy":false, "wallpaper":"keep" }\n'
            path.write_bytes(original)
            path.chmod(0o640)
            saved = check.Config(path)
            saved.reduced(True)
            data = json.loads(path.read_text())
            self.assertTrue(data['reduce_motion'] and data['theme']['reduce_motion'])
            self.assertFalse(data['allow_user_screencopy'])
            self.assertEqual(data['wallpaper'], 'keep')
            self.assertEqual(data['theme']['accent'], 'blue')
            saved.restore()
            self.assertEqual(path.read_bytes(), original)
            self.assertEqual(stat.S_IMODE(path.stat().st_mode), 0o640)

    def test_missing_config_is_removed_after_the_check(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / 'desktop.json'
            saved = check.Config(path)
            saved.reduced(False)
            saved.restore()
            self.assertFalse(path.exists())

    def test_symlink_config_is_refused_without_replacing_the_link(self):
        with tempfile.TemporaryDirectory() as root:
            target = Path(root) / 'actual.json'
            target.write_bytes(b'{"theme":{"reduce_motion":false}}')
            link = Path(root) / 'desktop.json'
            link.symlink_to(target)
            with self.assertRaisesRegex(AssertionError, 'symlink'):
                check.Config(link)
            self.assertTrue(link.is_symlink())
            self.assertEqual(target.read_bytes(), b'{"theme":{"reduce_motion":false}}')

    def test_invalid_config_is_never_replaced_by_defaults(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / 'desktop.json'
            path.write_bytes(b'not json')
            saved = check.Config(path)
            with self.assertRaises(ValueError):
                saved.reduced(True)
            self.assertEqual(path.read_bytes(), b'not json')

    def test_deployment_manifest_rejects_a_stale_binary(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / 'scene'
            path.write_bytes(b'actual')
            manifest = dict(commit='abc1234', sha256=dict(compositor='ok', bar='ok', scene='wrong'))
            with patch.object(check, 'digest', lambda p: 'actual' if Path(p) == path else 'ok'):
                with self.assertRaisesRegex(AssertionError, 'scene differs'):
                    check.verify_build(manifest, path, running={'compositor': [Path('/proc/1/exe')], 'bar': [Path('/proc/2/exe')]})
                manifest['sha256']['scene'] = 'actual'
                self.assertEqual(check.verify_build(manifest, path, running={'compositor': [Path('/proc/1/exe')], 'bar': [Path('/proc/2/exe')]})['scene'], path)

    def test_running_executable_is_checked_not_just_the_replaced_file(self):
        manifest = dict(commit='abc1234', sha256=dict(compositor='new', bar='new', scene='new'))
        processes = {'compositor': [Path('/proc/1/exe')], 'bar': [Path('/proc/2/exe')]}
        with patch.object(check, 'digest', lambda p: 'old' if str(p).startswith('/proc/') else 'new'):
            with self.assertRaisesRegex(AssertionError, 'still running an older executable'):
                check.verify_build(manifest, Path('/tmp/scene'), processes)

    def test_video_metadata_rejects_short_slow_or_tiny_captures(self):
        valid = dict(streams=[dict(avg_frame_rate='24/1', width=640, height=360)], format=dict(duration='5'))
        check.judge_probe(valid)
        for changes in [dict(avg_frame_rate='1/1'), dict(avg_frame_rate='0/0'), dict(width=20), dict(height=20)]:
            value = dict(streams=[dict(valid['streams'][0], **changes)], format=valid['format'])
            with self.subTest(changes=changes), self.assertRaises(AssertionError):
                check.judge_probe(value)
        with self.assertRaises(AssertionError):
            check.judge_probe(dict(streams=valid['streams'], format=dict(duration='0.1')))

    def test_real_encoded_movie_passes_and_frozen_movie_is_rejected(self):
        with tempfile.TemporaryDirectory() as root:
            for source, accepted in [('testsrc=size=640x360:rate=24', True), ('color=c=black:s=640x360:r=24', False)]:
                movie = Path(root) / ('moving.mp4' if accepted else 'frozen.mp4')
                subprocess.run(['ffmpeg', '-v', 'error', '-f', 'lavfi', '-i', source,
                                '-t', '5', '-c:v', 'mpeg4', '-y', str(movie)], check=True)
                if accepted:
                    self.assertGreater(check.validate_movie(movie)['distinct_sampled_frames'], 4)
                else:
                    with self.assertRaisesRegex(AssertionError, 'changing screen content'):
                        check.validate_movie(movie)


if __name__ == '__main__':
    unittest.main()
