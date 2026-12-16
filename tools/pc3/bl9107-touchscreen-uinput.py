#!/usr/bin/env python3
"""BL9107: replay touchscreen gestures through a virtual direct-touch device (uinput), as the PC5 ELAN9008 panel would send them.

Run as root (uinput):  sudo python3 -I tools/pc3/bl9107-touchscreen-uinput.py GESTURE X Y [X2 Y2] [--w W --h H]
  tap X Y              finger down and up in 60 ms (tap = click)
  doubletap X Y        two taps 120 ms apart (double-click: open a folder)
  longpress X Y        finger down, held perfectly still for 1.2 s, up (long-press = context menu)
  drag X Y X2 Y2       finger down, moves to X2 Y2 in 30 steps, up (drag = move/select)
  scroll X Y DY        two fingers 120 px apart around X, both move DY px vertically, up (two-finger scroll)
Coordinates are screen pixels; the device spans --w x --h (default 1920x1080) so they map one to one.
"""
import sys
import time

from evdev import AbsInfo, UInput
from evdev import ecodes as e


def main(argv):
    opts, args, it = {}, [], iter(argv)
    for a in it:
        if a.startswith("--"):
            opts[a[2:]] = int(next(it))
        else:
            args.append(a)
    W, H = opts.get("w", 1920), opts.get("h", 1080)
    gesture, nums = args[0], [int(float(a)) for a in args[1:]]
    caps = {
        e.EV_KEY: [e.BTN_TOUCH],
        e.EV_ABS: [
            (e.ABS_X, AbsInfo(0, 0, W - 1, 0, 0, 10)), (e.ABS_Y, AbsInfo(0, 0, H - 1, 0, 0, 10)),
            (e.ABS_MT_SLOT, AbsInfo(0, 0, 9, 0, 0, 0)), (e.ABS_MT_TRACKING_ID, AbsInfo(0, 0, 65535, 0, 0, 0)),
            (e.ABS_MT_POSITION_X, AbsInfo(0, 0, W - 1, 0, 0, 10)), (e.ABS_MT_POSITION_Y, AbsInfo(0, 0, H - 1, 0, 0, 10)),
        ],
    }
    ui = UInput(caps, name="sk-test-touchscreen", input_props=[e.INPUT_PROP_DIRECT])
    time.sleep(3.0)  # the compositor and libinput learn the device

    def w(t, c, v):
        ui.write(t, c, v)

    def put(slot, x, y, tid=None):
        w(e.EV_ABS, e.ABS_MT_SLOT, slot)
        if tid is not None:
            w(e.EV_ABS, e.ABS_MT_TRACKING_ID, tid)
        w(e.EV_ABS, e.ABS_MT_POSITION_X, x)
        w(e.EV_ABS, e.ABS_MT_POSITION_Y, y)
        if slot == 0:
            w(e.EV_ABS, e.ABS_X, x)
            w(e.EV_ABS, e.ABS_Y, y)

    def lift(slot):
        w(e.EV_ABS, e.ABS_MT_SLOT, slot)
        w(e.EV_ABS, e.ABS_MT_TRACKING_ID, -1)

    if gesture in ("tap", "longpress"):
        x, y = nums[:2]
        put(0, x, y, tid=1); w(e.EV_KEY, e.BTN_TOUCH, 1); ui.syn()
        time.sleep(0.06 if gesture == "tap" else 1.2)
        lift(0); w(e.EV_KEY, e.BTN_TOUCH, 0); ui.syn()
    elif gesture == "doubletap":
        x, y = nums[:2]
        for tid in (1, 2):
            put(0, x, y, tid=tid); w(e.EV_KEY, e.BTN_TOUCH, 1); ui.syn()
            time.sleep(0.05)
            lift(0); w(e.EV_KEY, e.BTN_TOUCH, 0); ui.syn()
            time.sleep(0.12)
    elif gesture == "drag":
        x, y, x2, y2 = nums[:4]
        put(0, x, y, tid=1); w(e.EV_KEY, e.BTN_TOUCH, 1); ui.syn()
        time.sleep(0.1)
        for i in range(1, 31):
            put(0, x + (x2 - x) * i // 30, y + (y2 - y) * i // 30); ui.syn()
            time.sleep(0.016)
        time.sleep(0.1)
        lift(0); w(e.EV_KEY, e.BTN_TOUCH, 0); ui.syn()
    elif gesture == "scroll":
        x, y, dy = nums[:3]
        put(0, x - 60, y, tid=1); put(1, x + 60, y, tid=2); w(e.EV_KEY, e.BTN_TOUCH, 1); ui.syn()
        time.sleep(0.1)
        for i in range(1, 31):
            yy = y + dy * i // 30
            put(0, x - 60, yy); put(1, x + 60, yy); ui.syn()
            time.sleep(0.016)
        lift(1); ui.syn()
        lift(0); w(e.EV_KEY, e.BTN_TOUCH, 0); ui.syn()
    else:
        sys.exit(f"unknown gesture {gesture}")
    time.sleep(1.0)
    ui.close()


if __name__ == "__main__":
    main(sys.argv[1:])
