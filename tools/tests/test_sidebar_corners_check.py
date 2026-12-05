"""BL636 evidence rejects binary edges, stray fragments and missing cards."""
import importlib.util
import json
import math
import os
from pathlib import Path
import tempfile
import unittest
from unittest import mock

from PIL import Image

HELPER = Path(__file__).resolve().parents[1]/'pc3/sidebar-corners.py'
spec = importlib.util.spec_from_file_location('sidebar_corners',HELPER)
sidebar = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sidebar)


def fixture(scale=1, stepped=False, storage_rows=2):
    bg, face = (16,18,22), (40,44,50)
    image = Image.new('RGB',(round(400*scale),round(700*scale)),bg)
    # Integrate area coverage over subpixels independently of the helper's SDF.
    for x,y,w,h in [(12,56,208,124),(12,218,208,16+storage_rows*36)]:
        for py in range(math.floor(y*scale),math.ceil((y+h)*scale)):
            for px in range(math.floor(x*scale),math.ceil((x+w)*scale)):
                samples = 1 if stepped else 8
                covered = 0
                for sy in range(samples):
                    for sx in range(samples):
                        point=((px+(sx+.5)/samples)/scale,(py+(sy+.5)/samples)/scale)
                        cx=min(max(point[0],x+6),x+w-6)
                        cy=min(max(point[1],y+6),y+h-6)
                        if (point[0]-cx)**2+(point[1]-cy)**2 <= 36:
                            covered += 1
                alpha=covered/(samples*samples)
                image.putpixel((px,py),tuple(round(a+(b-a)*alpha) for a,b in zip(bg,face)))
    window = dict(bounds=dict(x=0,y=0,w=400,h=700),a11y=dict(tree=dict(children=[
        dict(key='Place("/home", "Home")',name='Home',x=8,y=64,w=216,h=36),
        dict(key='Place("/", "System")',name='System',x=8,y=226,w=216,h=36)])))
    output = dict(physical_w=image.width,physical_h=image.height,scale=scale,position_x=0,position_y=0)
    return image,window,output


class SidebarCheckTests(unittest.TestCase):
    def test_continuous_places_and_storage_arcs_pass_at_native_scales(self):
        for scale in (1,1.25,2):
            image,window,output=fixture(scale)
            metrics=sidebar.assess(image,image.copy(),window,output)
            self.assertEqual([m['container'] for m in metrics],['Places','Storage'])
            self.assertTrue(all(m['intermediate']>=4 and m['max_error']<=2 for m in metrics))

    def test_binary_stepped_edges_fail(self):
        image,window,output=fixture(stepped=True)
        with self.assertRaisesRegex(RuntimeError,'stepped or misplaced'):
            sidebar.assess(image,image.copy(),window,output)

    def test_stray_fragment_outside_arc_fails(self):
        image,window,output=fixture()
        image.putpixel((12,56),(40,44,50))
        with self.assertRaisesRegex(RuntimeError,'stepped or misplaced'):
            sidebar.assess(image,image.copy(),window,output)

    def test_corner_change_between_real_actions_fails(self):
        image,window,output=fixture()
        second=image.copy()
        second.putpixel((12,56),(40,44,50))
        with self.assertRaisesRegex(RuntimeError,'changed during list selection'):
            sidebar.assess(image,second,window,output)

    def test_missing_accessibility_is_not_a_pass(self):
        image,window,output=fixture()
        window['a11y']={}
        with self.assertRaisesRegex(RuntimeError,'geometry is unavailable'):
            sidebar.assess(image,image.copy(),window,output)

    def test_clipped_storage_is_not_a_pass(self):
        image,window,output=fixture()
        image=image.crop((0,0,400,280))
        output['physical_h']=280
        window['bounds']['h']=280
        with self.assertRaisesRegex(RuntimeError,'bottom is not visible'):
            sidebar.assess(image,image.copy(),window,output)

    def test_unmounted_rows_do_not_need_activation_nodes_to_locate_bottom(self):
        image,window,output=fixture(storage_rows=3)
        metrics=sidebar.assess(image,image.copy(),window,output)
        self.assertEqual(metrics[1]['rect'][3],124)

    def test_dark_solid_preconditions_keep_other_keys_and_restore_on_failure(self):
        with tempfile.TemporaryDirectory() as tmp:
            home=Path(tmp)
            config=home/'.config/sankasi/desktop.json'
            config.parent.mkdir(parents=True)
            original=b'{ "theme_mode": "light", "allow_user_screencopy": true, "window_opacity_per_app": {"other": 0.6} }\n'
            config.write_bytes(original)
            def run(**kwargs):
                current=json.loads(config.read_bytes())
                self.assertTrue(current['allow_user_screencopy'])
                self.assertEqual(current['window_opacity_per_app'],{'other':.6,'sankasi-files':1.0})
                self.assertEqual(current['theme_mode'],'dark')
                self.assertFalse(current['reduce_transparency'])
                self.assertTrue(current['wallpaper'].startswith('bl636-'))
                self.assertEqual(current['wallpaper_per_output']['DP-1'],current['wallpaper'])
                self.assertTrue(kwargs['maximize'])
                self.assertIs(kwargs['analyze'],sidebar.assess)
                raise RuntimeError('injected capture failure')
            def report(_path):
                return dict(outputs=[dict(primary=True,name='DP-1',physical_w=640,physical_h=480)],wallpaper=dict(resolved=json.loads(config.read_bytes()).get('wallpaper')))
            with mock.patch.object(sidebar.Path,'home',return_value=home), mock.patch.dict(os.environ,XDG_DATA_HOME=str(home/'data')), mock.patch.object(sidebar.files.common,'inspect',side_effect=report), mock.patch.object(sidebar.files,'main',side_effect=run):
                with self.assertRaisesRegex(RuntimeError,'injected capture failure'):
                    sidebar.main()
            self.assertEqual(config.read_bytes(),original)
            self.assertEqual(list((home/'data/backgrounds').glob('bl636-*.png')),[])


if __name__ == '__main__':
    unittest.main()
