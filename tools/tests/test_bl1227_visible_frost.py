import importlib.util
import unittest
from pathlib import Path

from PIL import Image

spec = importlib.util.spec_from_file_location('bright_glass', Path(__file__).parents[1] / 'pc3/bright-glass-check.py')
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)

class RenderedPrecondition(unittest.TestCase):
    def frame(self, phase, faded=False):
        image = Image.new('RGB', (800, 600))
        for x in range(800):
            value = (155 if (x < 400) != bool(phase) else 235) + (16 if x // 4 % 2 else 0)
            if faded:
                value = round(value * .6)
            for y in range(600):
                image.putpixel((x, y), (value,) * 3)
        return image

    def test_both_registered_spatial_patterns_are_observed(self):
        for phase in (0, 1):
            self.assertTrue(check.wallpaper_is_visible(self.frame(phase), phase))

    def test_pending_fade_stale_pattern_and_covering_window_cannot_pass(self):
        for phase in (0, 1):
            self.assertFalse(check.wallpaper_is_visible(self.frame(phase, faded=True), phase))
            self.assertFalse(check.wallpaper_is_visible(self.frame(1-phase), phase))
            self.assertFalse(check.wallpaper_is_visible(Image.new('RGB', (800, 600), (25,29,35)), phase))

    def test_blank_or_dimmed_outputs_cannot_satisfy_capture_readiness(self):
        self.assertFalse(check.power_is_awake({'power': {'outputs_off': 1, 'dim_level': .35}}))
        self.assertFalse(check.power_is_awake({'power': {'outputs_off': 0, 'dim_level': .7}}))
        self.assertFalse(check.power_is_awake({}))
        self.assertTrue(check.power_is_awake({'power': {'outputs_off': 0, 'dim_level': 1.0}}))

    def test_glass_must_settle_independently_of_the_wallpaper(self):
        first = self.frame(0)
        second = first.copy()
        self.assertTrue(check.material_is_stable(first, second, (0, 0, 800, 28)))
        for x in range(800):
            for y in range(28):
                second.putpixel((x,y), (40,40,40))
        self.assertFalse(check.material_is_stable(first, second, (0, 0, 800, 28)))
        self.assertFalse(check.material_is_stable(first, first.resize((400,300)), (0,0,800,28)))

    def test_showcase_has_bright_broad_shapes_and_four_pixel_detail(self):
        spec = importlib.util.spec_from_file_location('showcase', Path(__file__).parents[1] / 'pc3/bl1227-scenes.py')
        scenes = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(scenes)
        image = scenes.showcase_wallpaper((640,400))
        self.assertEqual(image.size,(640,400))
        luminance = lambda p: .2126*p[0]+.7152*p[1]+.0722*p[2]
        samples = [image.getpixel((x,0)) for x in (0,160,320)]
        self.assertGreater(min(map(luminance,samples)),140)
        self.assertGreater(max(map(luminance,samples))-min(map(luminance,samples)),60)
        self.assertEqual(tuple(b-a for a,b in zip(image.getpixel((0,0)),image.getpixel((4,0)))),(8,8,8))
        self.assertEqual(image.getpixel((0,0)),image.getpixel((3,0)))

    def test_bright_precondition_enables_glass_and_restores_other_preferences(self):
        import json
        original = {'theme': {'reduce_motion': False, 'future': 'keep'}, 'reduce_motion': False, 'other': [1, 2]}
        updated = check.wallpaper_config(json.dumps(original), 'test-pattern', [{'name': 'DP-1'}])
        self.assertFalse(updated['reduce_motion'])
        self.assertFalse(updated['theme']['reduce_motion'])
        self.assertEqual(updated['theme']['future'], 'keep')
        self.assertEqual(updated['other'], [1, 2])
        self.assertFalse(original['reduce_motion'])

class DurablePreferences(unittest.TestCase):
    def test_failed_replace_does_not_truncate_original_or_leave_temporary_file(self):
        import tempfile
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as directory:
            path=Path(directory)/'desktop.json'
            original=b'{"future":"keep","wallpaper":"original"}\n'
            path.write_bytes(original)
            with patch.object(check.os,'replace',side_effect=OSError('simulated failure before atomic replace')):
                with self.assertRaises(OSError):
                    check.write_config(path,b'{"wallpaper":"temporary"}')
            self.assertEqual(path.read_bytes(),original)
            self.assertEqual(list(Path(directory).iterdir()),[path])

    def test_atomic_write_syncs_file_and_directory_and_restores_exact_bytes(self):
        import tempfile
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as directory:
            path=Path(directory)/'desktop.json'
            original=b'{ "future": [1,2] }\n'
            with patch.object(check.os,'fsync',wraps=check.os.fsync) as sync:
                check.write_config(path,original)
                self.assertEqual(sync.call_count,2)
            self.assertEqual(path.read_bytes(),original)
            check.write_config(path,None)
            self.assertFalse(path.exists())

class DisconnectCleanup(unittest.TestCase):
    def test_empty_original_is_refused_before_observing_or_changing_the_session(self):
        import io
        import os
        import tempfile
        from contextlib import redirect_stdout
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory)
            config=root/'config/sankasi/desktop.json'
            config.parent.mkdir(parents=True)
            config.write_bytes(b'')
            with patch.object(check.Path,'home',return_value=root), patch.dict(os.environ,{'XDG_CONFIG_HOME':str(root/'config'),'XDG_DATA_HOME':str(root/'data')}), patch.object(check,'inspect_report',side_effect=AssertionError('must not touch live session')) as inspect, redirect_stdout(io.StringIO()) as output:
                self.assertEqual(check.main(row='BL1227',screencopy=True),1)
                inspect.assert_not_called()
                self.assertIn('FAIL BL1227',output.getvalue())
            self.assertEqual(config.read_bytes(),b'')

    def test_ssh_hangup_restores_exact_config_and_signal_handlers(self):
        import io
        import os
        import signal
        import tempfile
        from contextlib import ExitStack, redirect_stdout
        from types import SimpleNamespace
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as directory, ExitStack() as stack:
            root=Path(directory)
            config=root/'config/sankasi/desktop.json'
            config.parent.mkdir(parents=True)
            original=b'{"wallpaper":"obsidian-dark-01","future":[1,2],"allow_user_screencopy":true}\n'
            config.write_bytes(original)
            report={'wallpaper':{'path':'/wallpapers/obsidian-dark-01.png'}, 'output':{'physical_w':160,'physical_h':80},'outputs':[{'name':'DP-1'}]}
            calls=0
            def inspect():
                nonlocal calls
                calls+=1
                if calls==2:
                    signal.raise_signal(signal.SIGHUP)
                return report
            spec=SimpleNamespace(loader=SimpleNamespace(exec_module=lambda module:None))
            stack.enter_context(patch.object(check.Path,'home',return_value=root))
            stack.enter_context(patch.dict(os.environ,{'XDG_CONFIG_HOME':str(root/'config'),'XDG_DATA_HOME':str(root/'data')}))
            stack.enter_context(patch.object(check,'inspect_report',side_effect=inspect))
            stack.enter_context(patch.object(check.importlib.util,'spec_from_file_location',return_value=spec))
            stack.enter_context(patch.object(check.importlib.util,'module_from_spec',return_value=SimpleNamespace()))
            old_handler=signal.getsignal(signal.SIGHUP)
            output=stack.enter_context(redirect_stdout(io.StringIO()))
            self.assertEqual(check.main(row='BL1227'),1)
            self.assertIn('FAIL BL1227 check interrupted',output.getvalue())
            self.assertEqual(config.read_bytes(),original)
            self.assertEqual(signal.getsignal(signal.SIGHUP),old_handler)
            evidence=next((root/'.local/state/sankasi/evidence').iterdir())
            self.assertEqual((evidence/'.config-before.json').read_bytes(),original)
            import json
            self.assertTrue(json.loads((evidence/'cleanup.json').read_text())['config_restored_exactly'])

if __name__ == '__main__':
    unittest.main()
