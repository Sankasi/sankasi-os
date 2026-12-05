"""Isolated uinput touchpad producer for the BL543 headless Rust test."""
import fcntl
import glob
import os
import struct
import subprocess
import sys
import time

device_name = 'Sankasi BL543 pad ' + str(os.getpid())
seat_name = 'sankasi-bl543-' + str(os.getpid())
rule = '/run/udev/rules.d/99-sankasi-bl543-' + str(os.getpid()) + '.rules'
fd = None
created = False
try:
    # Only this virtual pad belongs to the private test seat. Other builders'
    # udev/seat0 contexts must never consume the generated gestures.
    os.makedirs('/run/udev/rules.d', exist_ok=True)
    with open(rule, 'x') as out:
        out.write('SUBSYSTEM=="input", ATTRS{name}=="' + device_name + '", ENV{ID_SEAT}="' + seat_name + '"\n')
    subprocess.run(['udevadm', 'control', '--reload-rules'], check=True, timeout=5)
    fd = os.open('/dev/uinput', os.O_WRONLY | os.O_NONBLOCK)

    def ioctl(number, size=4, direction=1):
        return (direction << 30) | (size << 16) | (85 << 8) | number

    for kind in [1, 3]:
        fcntl.ioctl(fd, ioctl(100), kind)
    for key in [0x110, 0x145, 0x14a, 0x14d, 0x14e]:
        fcntl.ioctl(fd, ioctl(101), key)
    fcntl.ioctl(fd, ioctl(110), 0)  # INPUT_PROP_POINTER
    for code, maximum, resolution in [(0, 4000, 40), (1, 4000, 40), (0x2f, 2, 0),
                                      (0x35, 4000, 40), (0x36, 4000, 40), (0x39, 65535, 0)]:
        fcntl.ioctl(fd, ioctl(103), code)
        fcntl.ioctl(fd, ioctl(4, 28), struct.pack('H2xiiiiii', code, 0, 0, maximum, 0, 0, resolution))
    fcntl.ioctl(fd, ioctl(3, 92), struct.pack('HHHH80sI', 3, 1, 1, 1,
                                           device_name.encode(), 0))
    fcntl.ioctl(fd, ioctl(1, 0, 0))
    created = True

    def event(kind, code, value):
        os.write(fd, struct.pack('llHHi', 0, 0, kind, code, value))

    def sync():
        event(0, 0, 0)

    def contacts(points):
        for slot, (x, y) in enumerate(points):
            event(3, 0x2f, slot)
            event(3, 0x35, x)
            event(3, 0x36, y)
        event(3, 0, points[0][0])
        event(3, 1, points[0][1])

    name = bytearray(80)
    fcntl.ioctl(fd, ioctl(44, 80, 2), name, True)
    name = name.split(b'\0')[0].decode()
    deadline = time.monotonic() + 5
    while True:
        nodes = glob.glob('/sys/class/input/' + name + '/event*')
        if nodes and os.path.exists('/dev/input/' + os.path.basename(nodes[0])):
            break
        if time.monotonic() > deadline:
            raise RuntimeError('uinput event node did not appear')
        time.sleep(0.01)
    time.sleep(0.5)  # let udev classify this one new device
    path = '/dev/input/' + os.path.basename(nodes[0])
    properties = subprocess.check_output(['udevadm', 'info', '--query=property', '--name', path], text=True, timeout=5)
    assert 'ID_SEAT=' + seat_name in properties.splitlines(), properties
    print(path, flush=True)
    tracking = 10
    for line in sys.stdin:
        mode = line.strip()
        if mode.startswith('swipe-'):
            points = [(1700, 1400), (2100, 1600), (2500, 1800)]
        elif mode == 'pinch-in':
            points = [(1400, 1800), (2600, 1800)]
        else:
            points = [(1700, 1600), (2300, 1600)]
        count = len(points)
        tool = 0x14e if count == 3 else 0x14d
        for slot in range(count):
            event(3, 0x2f, slot)
            event(3, 0x39, tracking)
            tracking += 1
        contacts(points)
        event(1, 0x14a, 1)
        event(1, tool, 1)
        sync()
        time.sleep(0.1)
        for step in range(1, 31):
            if mode.startswith('swipe-'):
                direction = -1 if mode == 'swipe-left' else 1
                moved = [(x + direction * step * 35, y) for x, y in points]
            elif mode == 'pinch-out':
                moved = [(points[0][0] - step * 15, 1800), (points[1][0] + step * 15, 1800)]
            elif mode == 'pinch-in':
                moved = [(points[0][0] + step * 12, 1800), (points[1][0] - step * 12, 1800)]
            elif mode == 'scroll':
                moved = [(x, y + step * 35) for x, y in points]
            else:
                raise RuntimeError('unknown gesture ' + mode)
            contacts(moved)
            sync()
            time.sleep(0.016)
        for slot in range(count):
            event(3, 0x2f, slot)
            event(3, 0x39, -1)
        event(1, 0x14a, 0)
        event(1, tool, 0)
        sync()
        time.sleep(0.15)
        print('done ' + mode, flush=True)
finally:
    if fd is not None:
        if created:
            fcntl.ioctl(fd, ioctl(2, 0, 0))
        os.close(fd)
    if os.path.exists(rule):
        os.unlink(rule)
    subprocess.run(['udevadm', 'control', '--reload-rules'], check=False, timeout=5)
