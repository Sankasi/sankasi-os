"""BL201: exercise the Files screenshot harness with real capture processes and PNGs."""
import importlib.util
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

from PIL import Image

spec = importlib.util.spec_from_file_location(
    'files_fx_capture', Path(__file__).resolve().parents[1] / 'pc3/files_fx_lib.py')
fx = importlib.util.module_from_spec(spec)
spec.loader.exec_module(fx)


class FilesCaptureTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.evidence = self.root / 'evidence'
        self.evidence.mkdir()
        self.binary = self.root / 'bin'
        self.binary.mkdir()
        self.fixture = self.root / 'new.png'
        Image.new('RGB', (24, 18), (9, 11, 15)).save(self.fixture)
        executable = self.binary / 'grim'
        executable.write_text('#!' + sys.executable + '\n' + '''
import os
from pathlib import Path
import sys
import time
mode = os.environ.get('CAPTURE_TEST_MODE', 'valid')
target = Path(sys.argv[-1])
if mode == 'failed':
    print('capture denied by compositor', file=sys.stderr)
    raise SystemExit(7)
if mode == 'empty-success':
    raise SystemExit(0)
if mode == 'timeout':
    target.write_bytes(b'partial')
    time.sleep(10)
elif mode == 'partial':
    target.write_bytes(Path(os.environ['CAPTURE_TEST_PNG']).read_bytes()[:40])
elif mode == 'invalid':
    target.write_bytes(b'not a PNG')
else:
    target.write_bytes(Path(os.environ['CAPTURE_TEST_PNG']).read_bytes())
    if mode == 'failed-with-output':
        raise SystemExit(4)
''')
        executable.chmod(0o755)
        evidence_patch = mock.patch.object(fx, 'EVID', str(self.evidence))
        evidence_patch.start()
        self.addCleanup(evidence_patch.stop)
        environment_patch = mock.patch.dict(os.environ, {
            'PATH': str(self.binary), 'CAPTURE_TEST_MODE': 'valid',
            'CAPTURE_TEST_PNG': str(self.fixture),
        })
        environment_patch.start()
        self.addCleanup(environment_patch.stop)
        self.harness = fx.Files('bl201-capture', str(self.root / 'unused-files-directory'))

    def capture_failure(self, mode):
        os.environ['CAPTURE_TEST_MODE'] = mode
        self.assertIsNone(self.harness.shot('frame'))
        verdict = self.harness.verdict()
        self.assertTrue(verdict.startswith('FAIL bl201-capture '), verdict)
        self.assertIn('screenshot', verdict)
        return verdict

    def test_failed_capture_never_returns_preexisting_evidence(self):
        stale = self.evidence / 'frame.png'
        Image.new('RGB', (24, 18), (255, 255, 255)).save(stale)
        verdict = self.capture_failure('failed')
        self.assertIn('7', verdict)
        self.assertIn('capture denied', verdict)
        with Image.open(stale) as old:
            self.assertEqual(old.getpixel((0, 0)), (255, 255, 255))

    def test_dark_valid_png_is_fresh_and_preserves_actual_pixels(self):
        path = Path(self.harness.shot('frame'))
        self.assertNotEqual(path, self.evidence / 'frame.png')
        self.assertTrue(path.is_file())
        with Image.open(path) as image:
            image.load()
            self.assertEqual(image.size, (24, 18))
            self.assertEqual(image.getpixel((12, 9)), (9, 11, 15))
        verdict = self.harness.verdict()
        self.assertTrue(verdict.startswith('PASS bl201-capture '), verdict)
        self.assertIn(str(path.parent), verdict)

    def test_repeated_capture_names_keep_distinct_fresh_files(self):
        first = Path(self.harness.shot('frame'))
        Image.new('RGB', (24, 18), (60, 90, 120)).save(self.fixture)
        second = Path(self.harness.shot('frame'))
        self.assertNotEqual(first, second)
        with Image.open(first) as image:
            self.assertEqual(image.getpixel((0, 0)), (9, 11, 15))
        with Image.open(second) as image:
            self.assertEqual(image.getpixel((0, 0)), (60, 90, 120))

    def test_separate_check_runs_do_not_reuse_another_runs_directory(self):
        first = Path(self.harness.shot('frame'))
        other = fx.Files('bl201-capture', str(self.root / 'another-check'))
        second = Path(other.shot('frame'))
        self.assertNotEqual(first.parent, second.parent)
        self.assertTrue(first.is_file())
        self.assertTrue(second.is_file())
        self.assertIn(str(second.parent), other.verdict())

    def test_another_valid_image_format_cannot_be_published_as_png(self):
        jpeg = self.root / 'actual.jpg'
        Image.new('RGB', (24, 18), (9, 11, 15)).save(jpeg)
        os.environ['CAPTURE_TEST_PNG'] = str(jpeg)
        self.assertIn('not a PNG', self.capture_failure('valid'))
        self.assertFalse(list(self.evidence.rglob('*.png')))

    def test_success_without_output_is_not_evidence(self):
        self.capture_failure('empty-success')

    def test_partial_and_invalid_images_fail_and_are_not_published(self):
        for mode in ['partial', 'invalid']:
            with self.subTest(mode=mode):
                self.capture_failure(mode)
        self.assertFalse(list(self.evidence.rglob('*.png')))

    def test_nonzero_exit_cannot_publish_even_a_valid_image(self):
        self.capture_failure('failed-with-output')
        self.assertFalse(list(self.evidence.rglob('*.png')))

    def test_missing_capture_executable_is_a_reasoned_failure(self):
        (self.binary / 'grim').unlink()
        self.assertIn('grim', self.capture_failure('valid'))

    def test_timeout_removes_partial_capture_and_records_failure(self):
        os.environ['CAPTURE_TEST_MODE'] = 'timeout'
        self.assertIsNone(self.harness.shot('frame', timeout=.05))
        self.assertIn('timed out', self.harness.verdict())
        self.assertFalse(list(self.evidence.rglob('*.png')))

    def test_missing_decoder_is_not_a_pass(self):
        with mock.patch.dict(sys.modules, {'PIL': None}):
            self.assertIsNone(self.harness.shot('frame'))
        self.assertTrue(self.harness.verdict().startswith('FAIL '))
        self.assertFalse(list(self.evidence.rglob('*.png')))


if __name__ == '__main__':
    unittest.main()
