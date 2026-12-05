"""BL646 evidence must reject unchanged, square, warm and misplaced rows."""
import importlib.util
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest import mock

from PIL import Image, ImageDraw

HELPER = Path(__file__).resolve().parents[1] / 'pc3/files-selection.py'
spec = importlib.util.spec_from_file_location('files_selection', HELPER)
selection = importlib.util.module_from_spec(spec)
spec.loader.exec_module(selection)


def fixture(square=False, warm=False, only_first=False):
    frames = []
    rectangles = [(20, 80, 360, 36), (20, 120, 360, 36)]
    for index, (x,y,w,h) in enumerate(rectangles):
        frame = Image.new('RGB', (400, 240), (28,28,28))
        if not only_first or index == 0:
            draw = ImageDraw.Draw(frame)
            colour = (160,80,30) if warm else (30,65,110)
            if square:
                draw.rectangle((x,y,x+w-1,y+h-1), fill=colour)
            else:
                draw.rounded_rectangle((x,y,x+w-1,y+h-1), radius=10, fill=colour)
        frames.append(frame)
    output = dict(physical_w=400, physical_h=240, scale=1, position_x=0, position_y=0)
    return frames, rectangles, output


class SelectionCheckTests(unittest.TestCase):
    def test_two_observed_blue_rounded_rows_pass(self):
        frames, rectangles, output = fixture()
        metrics = selection.assess(*frames, rectangles, output)
        self.assertEqual([m['corner_deltas'] for m in metrics], [[0]*4, [0]*4])
        self.assertTrue(all(m['blue_bias'] > 2 for m in metrics))

    def test_unchanged_pixels_fail(self):
        frames, rectangles, output = fixture()
        with self.assertRaisesRegex(RuntimeError, 'no observed blue'):
            selection.assess(frames[0], frames[0], rectangles, output)

    def test_square_selection_fails(self):
        frames, rectangles, output = fixture(square=True)
        with self.assertRaisesRegex(RuntimeError, 'square or misplaced'):
            selection.assess(*frames, rectangles, output)

    def test_legacy_warm_selection_fails(self):
        frames, rectangles, output = fixture(warm=True)
        with self.assertRaisesRegex(RuntimeError, 'no observed blue'):
            selection.assess(*frames, rectangles, output)

    def test_first_row_only_does_not_prove_selection_moved(self):
        frames, rectangles, output = fixture(only_first=True)
        with self.assertRaisesRegex(RuntimeError, 'row 1 has no observed'):
            selection.assess(*frames, rectangles, output)

    def test_wrong_screenshot_output_fails(self):
        frames, rectangles, output = fixture()
        output['physical_w'] += 1
        with self.assertRaisesRegex(RuntimeError, 'primary output'):
            selection.assess(*frames, rectangles, output)

    def test_geometry_is_from_accessible_header_not_desktop_edge(self):
        window = {'bounds': dict(x=-700,y=200), 'a11y': {'tree': {'children': [
            dict(name='Sort by Name',x=256,y=108,w=220,h=24),
            dict(name='Sort by Date',x=700,y=108,w=88,h=24)]}}}
        self.assertEqual(selection.rows(window), [(-480,334,580,36),(-480,374,580,36)])
        with self.assertRaisesRegex(RuntimeError, 'unavailable'):
            selection.rows({'a11y': {'undeclared': True}})

    def test_optional_sidebar_analyzer_reuses_fresh_frames_without_restoring_an_already_maximized_window(self):
        with tempfile.TemporaryDirectory() as tmp:
            home=Path(tmp)
            state=home/'.config/sankasi/files/state.json'
            state.parent.mkdir(parents=True)
            original=b'{"view_mode":"grid"}\n'
            state.write_bytes(original)
            output=dict(primary=True,logical_w=800,logical_h=600,physical_w=800,physical_h=600,position_x=0,position_y=0,scale=1)
            window=dict(id=636,app_id='sankasi-files',focused=True,bounds=dict(x=0,y=0,w=800,h=600),a11y=dict(tree=dict(children=[])))
            opened=False
            process=mock.Mock()
            process.poll.return_value=None
            keys=[]
            def report(_path):
                return dict(outputs=[output],windows=[window] if opened else [])
            def spawn(*_args,**_kwargs):
                nonlocal opened
                opened=True
                return process
            def run(args,**_kwargs):
                if args[0].endswith('sk-type'):
                    window['a11y']['tree']['children']=[dict(name='Go to '+Path(args[1]).name),dict(name='Sort by Name',x=256,y=108,w=220),dict(name='Sort by Date',x=700,y=108,w=60)]
                if args[0].endswith('sk-press'):
                    keys.append(args[1])
                    if args[1]=='Print':
                        shot=home/'Pictures/Screenshots'/f'fixture-{len(keys)}.png'
                        Image.new('RGB',(800,600)).save(shot)
            def wait(fn,_seconds,reason):
                value=fn()
                self.assertIsNotNone(value,reason)
                return value
            analyzer=mock.Mock(return_value={'corners':'observed'})
            with mock.patch.object(selection.Path,'home',return_value=home), mock.patch.object(selection.shutil,'which',return_value='/installed/sankasi-files'), mock.patch.object(selection.common,'inspect',side_effect=report), mock.patch.object(selection.common,'wait_for',side_effect=wait), mock.patch.object(selection.subprocess,'Popen',side_effect=spawn), mock.patch.object(selection.subprocess,'run',side_effect=run), mock.patch.object(selection.time,'sleep'), mock.patch.object(selection.signal,'signal'), mock.patch.object(selection,'assess',return_value=[{'moving_selection':True}]) as transition, mock.patch('builtins.print') as printed:
                selection.main(check_row='bl636-sidebar-concentric-corners',analyze=analyzer,maximize=True)
            self.assertNotIn('Super+Up',keys,'a second maximize action must not restore an already full-sized window')
            self.assertEqual(keys.count('Print'),2)
            transition.assert_called_once()
            analyzer.assert_called_once()
            self.assertEqual(analyzer.call_args.args[2]['id'],636)
            self.assertEqual(state.read_bytes(),original)
            self.assertIn('PASS bl636',printed.call_args.args[0])

    def test_own_child_failure_restores_existing_app_state(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            state = home/'.config/sankasi/files/state.json'
            state.parent.mkdir(parents=True)
            original = b'{ "last_folder": "/original", "view_mode": "grid" }\n'
            state.write_bytes(original)
            process = mock.Mock()
            process.poll.return_value = None
            def spawned(*_args, **_kwargs):
                state.write_text('{"last_folder":"/private"}')
                return process
            output = dict(primary=True, logical_w=800, logical_h=600, position_x=0, position_y=0)
            with mock.patch.object(selection.Path, 'home', return_value=home), mock.patch.object(selection.shutil, 'which', return_value='/installed/sankasi-files'), mock.patch.object(selection.common, 'inspect', return_value=dict(windows=[], outputs=[output])), mock.patch.object(selection.common, 'wait_for', side_effect=RuntimeError('injected map failure')), mock.patch.object(selection.subprocess, 'Popen', side_effect=spawned), mock.patch.object(selection.subprocess, 'run'), mock.patch.object(selection.signal, 'signal'), mock.patch('builtins.print') as printed:
                selection.main()
            process.terminate.assert_called_once()
            self.assertEqual(state.read_bytes(), original)
            self.assertIn('FAIL bl646', printed.call_args.args[0])
            evidence = list((home/'.local/state/sankasi/evidence').glob('*/evidence.json'))
            self.assertEqual(json.loads(evidence[0].read_bytes())['reason'], 'injected map failure')


if __name__ == '__main__':
    unittest.main()
