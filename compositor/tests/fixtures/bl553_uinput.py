"""A real virtual pen on a temporary private seat, never the host's seat0."""
import fcntl
import glob
import math
import os
import struct
import subprocess
import sys
import time

pid = str(os.getpid())
name = 'Sankasi BL553 pen ' + pid
seat = 'sankasi-bl553-' + pid
rule = '/run/udev/rules.d/99-sankasi-bl553-' + pid + '.rules'
fd = None
created = False

def ioctl(number, size=4, direction=1):
    return (direction << 30) | (size << 16) | (85 << 8) | number

try:
    os.makedirs('/run/udev/rules.d', exist_ok=True)
    with open(rule, 'x') as out:
        out.write('SUBSYSTEM=="input", ATTRS{name}=="' + name + '", ENV{ID_SEAT}="' + seat + '"\n')
    subprocess.run(['udevadm', 'control', '--reload-rules'], check=True, timeout=5)
    fd = os.open('/dev/uinput', os.O_WRONLY | os.O_NONBLOCK)
    for kind in [1, 3, 4]:
        fcntl.ioctl(fd, ioctl(100), kind)
    for key in [0x140, 0x14a, 0x14b, 0x14c]:
        fcntl.ioctl(fd, ioctl(101), key)
    fcntl.ioctl(fd, ioctl(104), 0)  # MSC_SERIAL
    fcntl.ioctl(fd, ioctl(110), 0)  # INPUT_PROP_POINTER
    for code, low, high, resolution in [(0, 0, 4000, 40), (1, 0, 4000, 40),
                                        (0x18, 0, 4096, 0), (0x19, 0, 255, 0),
                                        (0x1a, -1571, 1571, 1000), (0x1b, -1571, 1571, 1000)]:
        fcntl.ioctl(fd, ioctl(103), code)
        fcntl.ioctl(fd, ioctl(4, 28), struct.pack('H2xiiiiii', code, 0, low, high, 0, 0, resolution))
    fcntl.ioctl(fd, ioctl(3, 92), struct.pack('HHHH80sI', 3, 0x1234, 0x553, 1, name.encode(), 0))
    fcntl.ioctl(fd, ioctl(1, 0, 0))
    created = True
    sysname = bytearray(80)
    fcntl.ioctl(fd, ioctl(44, 80, 2), sysname, True)
    sysname = sysname.split(b'\0')[0].decode()
    deadline = time.monotonic() + 6
    while True:
        nodes = glob.glob('/sys/class/input/' + sysname + '/event*')
        if nodes:
            path = '/dev/input/' + os.path.basename(nodes[0])
            if os.path.exists(path):
                properties = subprocess.check_output(['udevadm', 'info', '--query=property', '--name', path], text=True, timeout=5)
                if 'ID_SEAT=' + seat in properties.splitlines() and 'ID_INPUT_TABLET=1' in properties.splitlines():
                    break
        if time.monotonic() > deadline:
            raise RuntimeError('private tablet event node was not classified by udev')
        time.sleep(0.02)
    print(path, flush=True)

    # libinput adjust_tilt treats nonzero resolution as units/radian.
    # Encode physical degrees at 1000 units/radian, not raw degree counts.
    def tilt(degrees):
        return round(math.radians(degrees) * 1000)

    def packet(events):
        for kind, code, value in events:
            os.write(fd, struct.pack('llHHi', 0, 0, kind, code, value))
        os.write(fd, struct.pack('llHHi', 0, 0, 4, 0, 0x553000 + os.getpid()))
        os.write(fd, struct.pack('llHHi', 0, 0, 0, 0, 0))
        time.sleep(0.09)

    for command in sys.stdin:
        if command.strip() != 'stroke':
            raise RuntimeError('unknown pen command')
        packet([(3, 0, 1000), (3, 1, 1800), (3, 0x18, 0), (3, 0x19, 64),
                (3, 0x1a, 0), (3, 0x1b, 0), (1, 0x140, 1)])
        packet([(3, 0x18, 1024), (3, 0x19, 0), (3, 0x1a, tilt(5)), (3, 0x1b, tilt(-6)), (1, 0x14a, 1)])
        # libinput smooths physical coordinates/tilt across multiple samples.
        # Hold the thicker brush stamp in place long enough to settle, with a
        # one-unit sensor jitter so evdev emits each sample (0.2 screen pixels).
        for x in [1500, 1501, 1500, 1501, 1500, 1501]:
            packet([(3, 0, x), (3, 0x18, 3072), (3, 0x1a, tilt(15)), (3, 0x1b, tilt(-20))])
        packet([(3, 0, 3000)])
        packet([(1, 0x14b, 1)])
        packet([(1, 0x14b, 0)])
        packet([(3, 0x18, 0), (1, 0x14a, 0)])
        packet([(3, 0, 3100), (3, 0x19, 64), (3, 0x1a, tilt(-10)), (3, 0x1b, tilt(10))])
        packet([(1, 0x140, 0)])
        print('done stroke', flush=True)
finally:
    if fd is not None:
        if created:
            fcntl.ioctl(fd, ioctl(2, 0, 0))
        os.close(fd)
    if os.path.exists(rule):
        os.unlink(rule)
    subprocess.run(['udevadm', 'control', '--reload-rules'], check=False, timeout=5)
