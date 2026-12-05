#!/usr/bin/env python3
"""BL927 / BL926: the real Alt+Tab switcher on PC3 for comparison with the test render. Files and Terminal are started, Alt is held, Tab
tapped twice and the screen grabbed while the switcher is up, then Alt released. Outputs PASS MO-SWITCHER <screenshot> or FAIL/NOT-RUN."""
import os, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import wn_frame_lib as W  # noqa: E402


def main():
    try:
        W.start("/usr/bin/sankasi-files")
        W.start("/usr/bin/sankasi-terminal")
        if not W.wait_window("files", 25) or not W.wait_window("terminal", 25):
            print("NOT-RUN MO-SWITCHER the apps did not open")
            return 0
        time.sleep(2.0)
        # sk-press holds Alt_L only for about a second (the switcher closes when it lets go), so the grab comes right after the Tab
        import subprocess
        press = "/usr/local/bin/sk-press"
        subprocess.run([press, "Alt_L"], timeout=20)
        time.sleep(0.15)
        subprocess.run([press, "Tab"], timeout=20)
        time.sleep(0.2)
        img, path = W.shot("mo-switcher-%s" % time.strftime("%Y%m%d-%H%M%S"))
        subprocess.run([press, "--release", "Alt_L"], timeout=20)
        w, h = img.size
        # the panel is centred: a glass row about 1070 px wide at 1080p; the middle band must differ from a plain desktop strip
        band = img.crop((w // 4, h // 2 - 150, 3 * w // 4, h // 2 + 150)).resize((64, 24))
        px = list(band.getdata())
        spread = max(max(p) for p in px) - min(min(p) for p in px)
        if spread < 20:
            print("FAIL MO-SWITCHER no switcher panel found in the centre of %s" % path)
            return 0
        print("PASS MO-SWITCHER %s (%dx%d)" % (path, w, h))
        return 0
    except W.Fail as e:
        print("FAIL MO-SWITCHER %s" % e)
        return 0
    finally:
        W.cleanup()


if __name__ == "__main__":
    sys.exit(main())
