#!/usr/bin/env python3
"""BL9605: inject wheel/touchpad/PageDown scroll events via uinput on seat0 for PC5 testing.

Creates a virtual mouse (REL_WHEEL) or touchpad (ABS_MT) on the REAL desktop
seat so the Sankasi compositor's libinput picks it up and forwards events
to the focused Wayland client. Requires a udev rule to tag the device as seat0.

Usage (as root):
 sudo python3 bl9605_scroll_inject.py wheel <delta> # REL_WHEEL (neg = scroll down)
 sudo python3 bl9605_scroll_inject.py touchpad <delta> # two-finger Y delta (pos = down)
 sudo python3 bl9605_scroll_inject.py pagedown # KEY_PAGEDOWN via sk-press
"""
import fcntl
import glob
import os
import struct
import subprocess
import sys
import time


def ioctl(number, size=4, direction=1):
    return (direction << 30) | (size << 16) | (85 << 8) | number

UDEV_RULE_DIR = "/run/udev/rules.d"

def install_seat_rule(device_name, pid):
    """Write a udev rule assigning this device to seat0 and reload."""
    os.makedirs(UDEV_RULE_DIR, exist_ok=True)
    rule_path = f"{UDEV_RULE_DIR}/99-bl9605-{pid}.rules"
    with open(rule_path, "w") as f:
        f.write(f'SUBSYSTEM=="input", ATTR{{name}}=="{device_name}", ENV{{ID_SEAT}}="seat0"\n')
    subprocess.run(["udevadm", "control", "--reload-rules"], check=True, timeout=5)
    return rule_path

def cleanup_seat_rule(rule_path):
    try:
        os.unlink(rule_path)
        subprocess.run(["udevadm", "control", "--reload-rules"], check=True, timeout=5)
    except Exception:
        pass

def create_mouse(pid):
    """Virtual mouse with REL_WHEEL + REL_X/Y on seat0."""
    name = f"Sankasi BL9605 mouse {pid}"
    rule_path = install_seat_rule(name, pid)
    fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
    try:
        # Enable EV_REL
        fcntl.ioctl(fd, ioctl(100), 2)
        # Enable REL_X, REL_Y, REL_WHEEL
        for code in [0, 1, 8]:
            fcntl.ioctl(fd, ioctl(101), code)
        # Set device name
        fcntl.ioctl(fd, ioctl(3, 92), struct.pack("HHHH80sI", 2, 1, 1, 1, name.encode(), 0))
        fcntl.ioctl(fd, ioctl(1, 0, 0))
    except Exception:
        os.close(fd)
        cleanup_seat_rule(rule_path)
        raise
    return fd, name, rule_path

def create_touchpad(pid):
    """Virtual touchpad with ABS_MT_POSITION_X/Y + BTN_TOUCH on seat0."""
    name = f"Sankasi BL9605 pad {pid}"
    rule_path = install_seat_rule(name, pid)
    fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
    try:
        # Enable EV_ABS and EV_KEY
        fcntl.ioctl(fd, ioctl(100), 3)
        fcntl.ioctl(fd, ioctl(100), 1)
        # Enable ABS_MT keys
        for key in [0x2F, 0x35, 0x36, 0x39]:
            fcntl.ioctl(fd, ioctl(101), key)
        # Enable BTN_TOUCH, BTN_TOOL_FINGER
        for key in [0x14A, 0x145]:
            fcntl.ioctl(fd, ioctl(101), key)
        # INPUT_PROP_POINTER
        fcntl.ioctl(fd, ioctl(110), 0)
        # Set ABS ranges
        for code, maximum, resolution in [(0x35, 2560, 40), (0x36, 1600, 40),
                                           (0x2F, 2, 0), (0x39, 65535, 0)]:
            fcntl.ioctl(fd, ioctl(103), code)
            fcntl.ioctl(fd, ioctl(4, 28), struct.pack("H2xiiiiii", code, 0, 0, maximum, 0, 0, resolution))
        # Set device name
        fcntl.ioctl(fd, ioctl(3, 92), struct.pack("HHHH80sI", 3, 1, 1, 1, name.encode(), 0))
        fcntl.ioctl(fd, ioctl(1, 0, 0))
    except Exception:
        os.close(fd)
        cleanup_seat_rule(rule_path)
        raise
    return fd, name, rule_path

def wait_for_node(name):
    """Wait for /dev/input/eventN to appear for the named device."""
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        # Search all /sys/class/input/input*/name files because the sysfs
        # directory is named inputN, not the device name.
        for d in glob.glob("/sys/class/input/input*"):
            try:
                n = open(f"{d}/name").read().strip()
                if n == name:
                    events = glob.glob(f"{d}/event*")
                    if events:
                        path = f"/dev/input/{os.path.basename(events[0])}"
                        if os.path.exists(path):
                            return path
            except Exception:
                pass
        time.sleep(0.05)
    raise RuntimeError(f"uinput event node did not appear for {name}")

def event(fd, kind, code, value):
    os.write(fd, struct.pack("llHHi", 0, 0, kind, code, value))

def sync(fd):
    event(fd, 0, 0, 0)

def inject_wheel(delta):
    pid = os.getpid()
    fd, name, rule_path = create_mouse(pid)
    try:
        path = wait_for_node(name)
        time.sleep(0.5)  # let libinput discover the new device on seat0
        event(fd, 2, 8, delta)  # EV_REL, REL_WHEEL
        sync(fd)
        print(f"Injected REL_WHEEL delta={delta} via {path}")
    finally:
        os.close(fd)
        cleanup_seat_rule(rule_path)

def inject_touchpad(delta_y):
    pid = os.getpid()
    fd, name, rule_path = create_touchpad(pid)
    try:
        path = wait_for_node(name)
        time.sleep(0.5)
        cx, cy = 1280, 800
        # Touch down at centre of screen
        event(fd, 3, 0x2F, 0)   # ABS_MT_SLOT 0
        event(fd, 3, 0x39, 100) # ABS_MT_TRACKING_ID
        event(fd, 3, 0x35, cx)  # ABS_MT_POSITION_X
        event(fd, 3, 0x36, cy)  # ABS_MT_POSITION_Y
        event(fd, 1, 0x14A, 1)  # BTN_TOUCH pressed
        event(fd, 1, 0x145, 1)  # BTN_TOOL_FINGER
        sync(fd)
        time.sleep(0.05)
        # Move Y by delta (positive = finger dragged down = scroll down)
        event(fd, 3, 0x2F, 0)
        event(fd, 3, 0x36, cy + delta_y)
        sync(fd)
        time.sleep(0.05)
        # Touch up
        event(fd, 3, 0x2F, 0)
        event(fd, 3, 0x39, -1)
        event(fd, 1, 0x14A, 0)
        event(fd, 1, 0x145, 0)
        sync(fd)
        print(f"Injected touchpad delta_y={delta_y} via {path}")
    finally:
        os.close(fd)
        cleanup_seat_rule(rule_path)

def inject_pagedown():
    os.system("sk-press PageDown")
    print("Injected PageDown via sk-press")

if __name__ == "__main__":
    if len(sys.argv) < 2:
        print(__doc__)
        sys.exit(1)
    cmd = sys.argv[1]
    if cmd == "wheel":
        delta = int(sys.argv[2]) if len(sys.argv) > 2 else -3
        inject_wheel(delta)
    elif cmd == "touchpad":
        delta = int(sys.argv[2]) if len(sys.argv) > 2 else 200
        inject_touchpad(delta)
    elif cmd == "pagedown":
        inject_pagedown()
    else:
        print(f"Unknown: {cmd}")
        sys.exit(1)