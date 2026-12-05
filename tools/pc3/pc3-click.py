#!/usr/bin/env python3
"""pc3-click.py: sk-click.py with LOGICAL coordinates (BL4275, second pass).

Same verbs as sk-click.py (click, double-click, right-click, move, drag, modclick; seq, key and combo pass through), but the positions are LOGICAL px: what the
compositor's inspect socket, desk-state.json and the top-bar layout report. They are converted to the device units sk-click.py injects with pc3_px.Px, whose
factors come from the inspect report (logical_w, physical_w), never a constant, so the checks give the same clicks at scale 1, 1.5 and 2.

    pc3-click.py click X Y                 pc3-click.py right-click X Y        pc3-click.py double-click X Y
    pc3-click.py move X Y                  pc3-click.py drag X1 Y1 X2 Y2 [MS]  pc3-click.py modclick X Y MOD[,MOD] [HOLD_S]
    pc3-click.py X Y                       (a missing verb is a click: the old scripts that passed only two numbers)

PC3_CLICK_DEVICE=1 passes the numbers through unchanged (a caller that already has device units). The output size is read from the inspect socket
(or INSPECT_JSON for tests); when it cannot be read the call FAILS, because a click at an unconverted place is worse than no click.
SK_CLICK_PY overrides the injector (tests).
"""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import pc3_px  # noqa: E402

POINTS = {"click": 1, "double-click": 1, "right-click": 1, "move": 1, "modclick": 1, "drag": 2}  # number of x,y pairs to convert


def is_num(a):
    try:
        float(a)
        return True
    except ValueError:
        return False


def convert(args, px):
    """args = [verb, ...] -> the same with its positions in device units."""
    if args and is_num(args[0]):  # no verb: a click
        args = ["click"] + args
    if not args or args[0] not in POINTS:
        return args
    out = list(args)
    for k in range(POINTS[out[0]]):
        i = 1 + 2 * k
        if i + 1 < len(out) and is_num(out[i]) and is_num(out[i + 1]):
            out[i], out[i + 1] = [str(v) for v in px.device(float(out[i]), float(out[i + 1]))]
    return out


def main(argv):
    args = argv[1:]
    if os.environ.get("PC3_CLICK_DEVICE") != "1":
        verb_positions = args and (args[0] in POINTS or is_num(args[0]))
        if verb_positions:
            try:
                px = pc3_px.Px.from_report(pc3_px.read_report())
            except Exception as e:
                print("pc3-click: cannot read the output size (%s): not clicking at an unconverted place" % e, file=sys.stderr)
                return 1
            args = convert(args, px)
    sk = os.environ.get("SK_CLICK_PY") or os.path.join(HERE, "sk-click.py")
    flags = ["-I"] if sys.flags.isolated else []
    os.execv(sys.executable, [sys.executable, *flags, sk, *args])


if __name__ == "__main__":
    sys.exit(main(sys.argv))
