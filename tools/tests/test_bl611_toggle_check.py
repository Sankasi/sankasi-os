import importlib.util
import unittest
from pathlib import Path

from PIL import Image, ImageDraw

ROOT=Path(__file__).resolve().parents[2]
spec=importlib.util.spec_from_file_location("bl611",ROOT/"tools/pc3/bl611-toggle-check.py")
check=importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)


def paint(scale,on,light=False,rectangle=False,square=False,disabled=False):
    supersample=8
    k=scale*supersample
    bg=(242,242,242) if light else (27,31,37)
    track=(53,105,189) if on else (146,156,168)
    knob=(255,255,255)
    if disabled:
        track=tuple(round(a+(b-a)*.4) for a,b in zip(bg,track))
        knob=tuple(round(a+(b-a)*.4) for a,b in zip(bg,knob))
    image=Image.new("RGB",(round(100*k),round(70*k)),bg)
    draw=ImageDraw.Draw(image)
    # BL9882: the macOS switch is 38 x 22, knob centre 27 on / 11 off (16 px of travel)
    rect=(20*k,16*k,(20+38)*k-1,38*k-1)
    if rectangle:draw.rectangle(rect,fill=track)
    else:draw.rounded_rectangle(rect,radius=11*k,fill=track)
    cx=20+(27 if on else 11)
    knob_box=((cx-9)*k,18*k,(cx+9)*k-1,36*k-1)
    if square:draw.rectangle(knob_box,fill=knob)
    else:draw.ellipse(knob_box,fill=knob)
    return image.resize((round(100*scale),round(70*scale)),Image.Resampling.BOX)


class TogglePixels(unittest.TestCase):
    def test_true_capsules_and_circles_at_all_scales_and_themes(self):
        for scale in (1,1.25,1.5,2):
            for on in (False,True):
                for light in (False,True):
                    for disabled in (False,True):
                        with self.subTest(scale=scale,on=on,light=light,disabled=disabled):
                            result=check.verify_switch(paint(scale,on,light,disabled=disabled),(20,16,38,22),scale)
                            self.assertEqual(result["on"],on)

    def test_old_rectangular_track_cannot_pass(self):
        for scale in (1,1.25,1.5,2):
            with self.assertRaises(ValueError):
                check.verify_switch(paint(scale,True,rectangle=True),(20,16,38,22),scale)

    def test_square_thumb_cannot_pass(self):
        for scale in (1,1.25,1.5,2):
            with self.assertRaises(ValueError):
                check.verify_switch(paint(scale,False,square=True),(20,16,38,22),scale)

    def test_blank_dark_or_bright_images_cannot_pass(self):
        for colour in ((0,0,0),(27,31,37),(255,255,255)):
            with self.assertRaises(ValueError):
                check.verify_switch(Image.new("RGB",(100,70),colour),(20,16,38,22),1)

    def test_wrong_state_and_clipped_or_wrong_sized_control_fail(self):
        image=paint(1,False)
        # BL9882: the old 40 px wide switch no longer passes
        for box,scale in [((-2,16,38,22),1),((20,16,36,20),1),((20,16,40,22),1),((20,16,38,22),0)]:
            with self.assertRaises(ValueError):check.verify_switch(image,box,scale)
        with self.assertRaises(ValueError):check.verify_switch(image,(20,16,38,22),1,True)

    def test_row_location_comes_from_reported_bounds_and_pixels(self):
        for scale in (1,1.25,1.5,2):
            result=check.locate_in_row(paint(scale,True),dict(x=10,y=10,w=62,h=40),scale,True)
            self.assertEqual(result["bounds"],[20,16,38,22])



class LiveWorkflow(unittest.TestCase):
    def run_check(self, broken=False, vrr=True, lost_focus=False, origin=(0,0), paged=False):
        import contextlib
        import io
        import json
        import tempfile
        import types
        from unittest import mock
        with tempfile.TemporaryDirectory() as directory:
            home=Path(directory)
            process=types.SimpleNamespace(returncode=None,env=None)
            def launch(args,**kwargs):
                process.env=kwargs["env"]
                return process
            process.poll=lambda:process.returncode
            def terminate():
                self.assertTrue(Path(process.env["XDG_CONFIG_HOME"]).exists(),"stop own child before deleting its config")
                process.returncode=0
            process.terminate=terminate
            process.wait=lambda **kwargs:0
            process.kill=lambda:self.fail("graceful fixture should not need kill")
            output=dict(physical_w=100,physical_h=200,scale=1,active=True,position_x=origin[0],position_y=origin[1])
            nodes=[dict(key="NightLight",x=10,y=260 if paged else 40,w=62,h=40)]
            if vrr:nodes.append(dict(key='VrrOutput("HDMI-A-1")',x=10,y=320 if paged else 100,w=62,h=56))
            window=dict(id=11,app_id="sankasi-settings",focused=True,bounds=dict(x=origin[0],y=origin[1],w=100,h=200),a11y={"tree":{"children":nodes}})
            reports=0
            def report():
                nonlocal reports
                reports+=1
                return dict(outputs=[output],windows=[] if reports==1 else [dict(window,focused=not(lost_focus and reports>2))])
            shots=0
            def screenshot():
                nonlocal shots
                config=Path(process.env["XDG_CONFIG_HOME"])/"sankasi/desktop.json"
                on=json.loads(config.read_text())["night_light"]
                image=Image.new("RGB",(100,200),(27,31,37))
                image.paste(paint(1,on,rectangle=broken),(0,nodes[0]["y"]-10))
                if vrr:image.paste(paint(1,True),(0,nodes[1]["y"]+1))
                path=home/f"shot-{shots}.png";shots+=1;image.save(path)
                return path,image
            def run(command,**kwargs):
                if command[0].endswith("sk-click"):
                    self.assertEqual(command[1:],["click",str(39+origin[0]),str(nodes[0]["y"]+17+origin[1])])
                    path=Path(process.env["XDG_CONFIG_HOME"])/"sankasi/desktop.json"
                    data=json.loads(path.read_text());data["night_light"]=True;path.write_text(json.dumps(data))
                else:
                    self.assertEqual(command,["/usr/local/bin/sk-press","KEY_PAGEDOWN"])
                    if paged and nodes[0]["y"]>200:
                        for node in nodes:node["y"]-=200
                return types.SimpleNamespace(returncode=0)
            helpers=types.SimpleNamespace(inspect_report=report,screenshot=screenshot)
            stdout=io.StringIO()
            with mock.patch.object(check,"load_display_helpers",return_value=helpers), \
                 mock.patch.object(check.Path,"home",return_value=home), \
                 mock.patch.object(check.shutil,"which",return_value="/fixture/sankasi-settings"), \
                 mock.patch.object(check.subprocess,"Popen",side_effect=launch), \
                 mock.patch.object(check.subprocess,"run",side_effect=run), \
                 mock.patch.dict(check.os.environ,{"XDG_CONFIG_HOME":str(home/"user-config")}), \
                 contextlib.redirect_stdout(stdout):
                result=check.main()
            self.assertEqual(process.returncode,0)
            self.assertFalse(Path(process.env["XDG_CONFIG_HOME"]).exists())
            self.assertFalse((home/"user-config").exists(),"never overwrite the user's config")
            return result,stdout.getvalue()

    def test_observe_real_schema_screenshot_tuple_both_states_and_cleanup(self):
        result,text=self.run_check()
        self.assertEqual(result,0,text)
        self.assertIn("PASS BL611",text)

    def test_rectangles_fail_the_live_verdict_and_cleanup(self):
        result,text=self.run_check(broken=True)
        self.assertEqual(result,1)
        self.assertIn("FAIL BL611",text)

    def test_missing_vrr_is_explicitly_unverified(self):
        result,text=self.run_check(vrr=False)
        self.assertEqual(result,1)
        self.assertIn("no actionable VRR",text)

    def test_lost_focus_fails_without_reading_another_window(self):
        result,text=self.run_check(lost_focus=True)
        self.assertEqual(result,1)
        self.assertIn("lost focus",text)

    def test_output_origin_is_applied_to_screenshots_and_input(self):
        result,text=self.run_check(origin=(500,300))
        self.assertEqual(result,0,text)


    def test_offscreen_rows_are_paged_into_view_before_geometry_or_click(self):
        result,text=self.run_check(paged=True)
        self.assertEqual(result,0,text)


if __name__=="__main__":unittest.main()
