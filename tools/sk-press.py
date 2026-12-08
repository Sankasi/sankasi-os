#!/usr/bin/env python3
"""sk-press: inject keyboard events via uinput for terminal testing.

Usage: sk-press KEYNAME [KEYNAME ...]
       sk-press Shift_L+e          # chord
       sk-press Print              # screenshot

Holds each key/device for 3s before and 4s after the press sequence.
Keycodes use Linux evdev values (see /usr/include/linux/input-event-codes.h).
"""

import fcntl
import os
import struct
import sys
import time

# Linux evdev keycodes (subset needed for terminal testing)
KEYMAP = {
    # Letters
    'a': 30, 'b': 48, 'c': 46, 'd': 32, 'e': 18, 'f': 33, 'g': 34,
    'h': 35, 'i': 23, 'j': 36, 'k': 37, 'l': 38, 'm': 50, 'n': 49,
    'o': 24, 'p': 25, 'q': 16, 'r': 19, 's': 31, 't': 20, 'u': 22,
    'v': 47, 'w': 17, 'x': 45, 'y': 21, 'z': 44,
    # Numbers
    '1': 2, '2': 3, '3': 4, '4': 5, '5': 6, '6': 7, '7': 8, '8': 9,
    '9': 10, '0': 11,
    # Symbols
    '-': 12, '=': 13, '[': 26, ']': 27, '\\': 43, ';': 39, "'": 40,
    '`': 41, ',': 51, '.': 52, '/': 53,
    # Special
    'space': 57, 'enter': 28, 'tab': 15, 'backspace': 14, 'esc': 1,
    'left': 105, 'right': 106, 'up': 103, 'down': 108,
    'home': 102, 'end': 107, 'pageup': 104, 'pagedown': 109,
    'f1': 59, 'f2': 60, 'f3': 61, 'f4': 62, 'f5': 63, 'f6': 64,
    'f7': 65, 'f8': 66, 'f9': 67, 'f10': 68, 'f11': 87, 'f12': 88,
    # Modifiers
    'shift_l': 42, 'shift_r': 54, 'ctrl_l': 29, 'ctrl_r': 97,
    'alt_l': 56, 'alt_r': 100, 'super_l': 125, 'super_r': 126,
    # BL4816: short aliases the tour manifests spell out (tools/pc3/tour-manifest.tsv
    # states like `ctrl+shift+n`): every chord in a manifest must resolve, or the
    # state is never established and the capture equals the default screen.
    'ctrl': 29, 'shift': 42, 'alt': 56, 'super': 125,
    # BL4816: the keys the image viewer's zoom state uses (`plus`).
    'plus': 78, 'equal': 13, 'minus': 12,
    # Aliases
    'Shift_L': 42, 'Shift_R': 54, 'Control_L': 29, 'Control_R': 97,
    'Alt_L': 56, 'Alt_R': 100, 'Super_L': 125, 'Super_R': 126,
    'Enter': 28, 'Tab': 15, 'BackSpace': 14, 'Escape': 1,
    'Left': 105, 'Right': 106, 'Up': 103, 'Down': 108,
    'Home': 102, 'End': 107, 'Page_Up': 104, 'Page_Down': 109,
    'Print': 99, 'printscreen': 99, 'PrintScreen': 99,
    # SC7: media / volume keys (evdev KEY_MUTE, KEY_VOLUMEDOWN, KEY_VOLUMEUP)
    'mute': 113, 'volumedown': 114, 'volumeup': 115,
    'XF86AudioMute': 113, 'XF86AudioLowerVolume': 114, 'XF86AudioRaiseVolume': 115,
}

# Event types
EV_KEY = 0x01
EV_SYN = 0x00

# ioctl constants
UI_SET_EVBIT = 0x40045564
UI_SET_KEYBIT = 0x40045565
UI_DEV_SETUP = 0x405c5503
UI_DEV_CREATE = 0x5501


def resolve_keycode(name):
    """Resolve a key name to its evdev keycode."""
    if name in KEYMAP:
        return KEYMAP[name]
    if name.lower() in KEYMAP:
        return KEYMAP[name.lower()]
    raise ValueError(f"Unknown key: {name}")


def parse_chord(chord_str):
    """Parse a chord like 'Shift_L+e' into a list of keycodes."""
    parts = chord_str.split('+')
    return [resolve_keycode(p) for p in parts]


def write_event(fd, type_code, code, value):
    """Write an input event to the uinput device."""
    tv_sec = int(time.time())
    tv_usec = int((time.time() - tv_sec) * 1_000_000)
    event = struct.pack('llHHi', tv_sec, tv_usec, type_code, code, value)
    os.write(fd, event)


def sync(fd):
    """Send SYN_REPORT."""
    write_event(fd, EV_SYN, 0, 0)


def press_key(fd, keycode):
    """Press and release a single key."""
    write_event(fd, EV_KEY, keycode, 1)
    sync(fd)
    time.sleep(0.05)
    write_event(fd, EV_KEY, keycode, 0)
    sync(fd)


# BL308: the test machine-wide input lock. Multiple builders run checks concurrently;
# without serialization their key/click sequences interleave and corrupt
# each other's state. Every sk-press invocation holds this lock for its
# entire duration so only one input sequence runs at a time.
LOCK_PATH = "/tmp/pc3-input.lock"


def acquire_input_lock():
    """Block until the PC3-wide input lock is available, then hold it."""
    # a check script that sourced pc3-input-lock.sh already holds the lock (flock on a second open of the file
    # would wait for ourselves forever: TB10 hung 25 Nov); its children run under it
    if os.environ.get("_PC3_INPUT_LOCK_FD"):
        return None
    fd = os.open(LOCK_PATH, os.O_CREAT | os.O_RDWR, 0o644)
    print("waiting for PC3 input lock", file=sys.stderr)
    fcntl.flock(fd, fcntl.LOCK_EX)
    # Lock acquired — suppress the waiting message for subsequent callers
    # by truncating so they see a fresh message when they block.
    return fd


def release_input_lock(fd):
    """Release the PC3-wide input lock."""
    if fd is None:
        return
    try:
        fcntl.flock(fd, fcntl.LOCK_UN)
        os.close(fd)
    except OSError:
        pass


def main():
    if len(sys.argv) < 2:
        print("Usage: sk-press KEY [KEY ...]", file=sys.stderr)
        print("Keys: letter, number, symbol, or modifier+key (e.g., Shift_L+e)", file=sys.stderr)
        sys.exit(1)

    # BL308: hold the the test machine-wide input lock for the entire press sequence.
    lock_fd = acquire_input_lock()

    try:
        fd = os.open('/dev/uinput', os.O_WRONLY | os.O_NONBLOCK)
    except PermissionError:
        print("Error: need root or uinput group access", file=sys.stderr)
        sys.exit(1)
    except FileNotFoundError:
        print("Error: /dev/uinput not found (need uinput kernel module)", file=sys.stderr)
        sys.exit(1)

    # Enable EV_KEY
    fcntl.ioctl(fd, UI_SET_EVBIT, EV_KEY)

    # Enable all keys we might use
    for code in KEYMAP.values():
        fcntl.ioctl(fd, UI_SET_KEYBIT, code)

    # Setup device
    setup = struct.pack('80sHHHH', b'sk-press'.ljust(80, b'\0'), 0, 0, 0, 0)
    fcntl.ioctl(fd, UI_DEV_SETUP, setup)

    # Create device
    fcntl.ioctl(fd, UI_DEV_CREATE)

    # Hold for 3 seconds before pressing
    time.sleep(3)

    # Process each argument
    for arg in sys.argv[1:]:
        if '+' in arg:
            codes = parse_chord(arg)
            modifiers = codes[:-1]
            key = codes[-1]

            for mod in modifiers:
                write_event(fd, EV_KEY, mod, 1)
                sync(fd)

            press_key(fd, key)

            for mod in reversed(modifiers):
                write_event(fd, EV_KEY, mod, 0)
                sync(fd)
        else:
            press_key(fd, resolve_keycode(arg))

    # Hold for 4 seconds after pressing
    time.sleep(4)

    os.close(fd)

    # BL308: release the the test machine-wide input lock so the next check can proceed.
    release_input_lock(lock_fd)


if __name__ == '__main__':
    main()