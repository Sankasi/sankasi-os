#!/usr/bin/env python3
"""pc3_px.py: the one place the PC3 checks convert between the three pixel spaces of a scaled output (BL4275).

  logical     what the compositor's inspect socket and desk-state.json report (window rects, bar elements, the cursor).
  device      what sk-click.py injects: a uinput absolute pointer that spans DEVICE_W x DEVICE_H (1920 x 1080, the panel) however the output is
              scaled; the compositor maps it over the logical desktop.
  screenshot  what grim captures: the physical output, physical_w x physical_h.

At scale 1 the three are the same; at PC3's 2x (1920 x 1080 physical, 960 x 540 logical) a logical x is 2 device units and 2 screenshot pixels.
Scripts that passed logical px straight to sk-click, or measured a logical rect on a screenshot, were only right at scale 1 (and, for a while, by
accident at 2x, while the compositor's seat kept the physical size). The factors are NEVER hard-coded: they come from the inspect report's primary
output (logical_w, physical_w), so 1.25, 1.5 and 2 all work.

CLI (prints integers, space separated):
    pc3_px.py scale                       -> the scale (physical / logical), e.g. 2.0
    pc3_px.py logical-size                -> W H
    pc3_px.py device X Y                  -> device units for a logical point
    pc3_px.py shot X Y [W H]              -> screenshot px for a logical point (or rect)
    pc3_px.py from-shot X Y               -> logical point of a screenshot pixel
    pc3_px.py device-from-shot X Y        -> device units for a screenshot px (xdotool / X11 geometry)
    pc3_px.py from-device X Y             -> logical point of a device unit
The report is read from INSPECT_JSON (a file, for tests) when set, else from the compositor's inspect socket ($XDG_RUNTIME_DIR/sankasi/compositor.sock).
"""
import json
import os
import socket
import sys
from runtime_dir import compositor_sock, runtime_dir  # BL4451

DEVICE_W, DEVICE_H = 1920, 1080  # sk-click.py WIDTH / HEIGHT: the uinput absolute axes


def socket_path():
    run = os.environ.get("XDG_RUNTIME_DIR") or "/run/user/%d" % os.getuid()
    return os.environ.get("INSPECT_SOCK") or compositor_sock()


def read_report(path=None):
    """The inspect report as a dict: from the file named by INSPECT_JSON, else from the inspect socket."""
    path = path or os.environ.get("INSPECT_JSON")
    if path:
        with open(path) as f:
            return json.load(f)
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(5)
    s.connect(socket_path())
    data = b""
    while True:
        chunk = s.recv(65536)
        if not chunk:
            break
        data += chunk
    s.close()
    return json.loads(data.split(b"\n")[0])


class Px:
    """Conversions for one output; build it from an inspect report (Px.from_report) or the sizes."""

    def __init__(self, logical_w, logical_h, physical_w, physical_h, device_w=DEVICE_W, device_h=DEVICE_H):
        if min(logical_w, logical_h, physical_w, physical_h) <= 0:
            raise ValueError("output sizes must be positive: %r" % ((logical_w, logical_h, physical_w, physical_h),))
        self.lw, self.lh = float(logical_w), float(logical_h)
        self.pw, self.ph = float(physical_w), float(physical_h)
        self.dw, self.dh = float(device_w), float(device_h)

    @classmethod
    def from_report(cls, report, device_w=DEVICE_W, device_h=DEVICE_H):
        outs = report.get("outputs") or []
        o = report.get("output") or {}
        if not o.get("logical_w") and outs:
            o = next((x for x in outs if x.get("primary")), outs[0])
        pw, ph = o.get("physical_w"), o.get("physical_h")
        lw, lh = o.get("logical_w"), o.get("logical_h")
        scale = o.get("scale")
        if not lw and pw and scale:
            lw, lh = pw / scale, ph / scale
        if not pw and lw and scale:
            pw, ph = lw * scale, lh * scale
        if not (lw and pw):
            raise ValueError("the inspect report has no output sizes (output=%r)" % (o,))
        return cls(lw, lh, pw, ph, device_w, device_h)

    @property
    def scale(self):
        return self.pw / self.lw

    # logical -> device units (sk-click.py)
    def device(self, x, y):
        return int(round(x * self.dw / self.lw)), int(round(y * self.dh / self.lh))

    # logical -> screenshot px (grim)
    def shot(self, x, y):
        return int(round(x * self.pw / self.lw)), int(round(y * self.ph / self.lh))

    def shot_rect(self, x, y, w, h):
        x0, y0 = self.shot(x, y)
        x1, y1 = self.shot(x + w, y + h)
        return x0, y0, x1 - x0, y1 - y0

    # screenshot px -> device units (xdotool and X11 geometries are in screenshot px; sk-click wants device units)
    def device_from_shot(self, x, y):
        return int(round(x * self.dw / self.pw)), int(round(y * self.dh / self.ph))

    def from_shot(self, px, py):
        return px * self.lw / self.pw, py * self.lh / self.ph

    def from_device(self, dx, dy):
        return dx * self.lw / self.dw, dy * self.lh / self.dh


def main(argv):
    if len(argv) < 2:
        print(__doc__, file=sys.stderr)
        return 2
    cmd, args = argv[1], argv[2:]
    try:
        px = Px.from_report(read_report())
    except Exception as e:  # a script must see the reason, not a traceback
        print("pc3_px: cannot read the output sizes: %s" % e, file=sys.stderr)
        return 1
    nums = [float(a) for a in args]
    if cmd == "scale":
        print(("%.4f" % px.scale).rstrip("0").rstrip("."))
    elif cmd == "logical-size":
        print(int(px.lw), int(px.lh))
    elif cmd == "device" and len(nums) == 2:
        print(*px.device(*nums))
    elif cmd == "shot" and len(nums) == 2:
        print(*px.shot(*nums))
    elif cmd == "shot" and len(nums) == 4:
        print(*px.shot_rect(*nums))
    elif cmd == "device-from-shot" and len(nums) == 2:
        print(*px.device_from_shot(*nums))
    elif cmd == "from-shot" and len(nums) == 2:
        print(*[int(round(v)) for v in px.from_shot(*nums)])
    elif cmd == "from-device" and len(nums) == 2:
        print(*[int(round(v)) for v in px.from_device(*nums)])
    else:
        print(__doc__, file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
