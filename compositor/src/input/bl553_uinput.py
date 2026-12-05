"""Isolated uinput tablet producer for the BL553 headless Rust test."""
import fcntl
import glob
import os
import struct
import subprocess
import sys
import time

device_name = 'Sankasi BL553 tablet ' + str(os.getpid())
seat_name = 'sankasi-bl553-' + str(os.getpid())
rule = '/run/udev/rules.d/99-sankasi-bl553-' + str(os.getpid()) + '.rules'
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
    for key in [0x140, 0x141, 0x14a, 0x14b]:
        fcntl.ioctl(fd, ioctl(101), key)
    fcntl.ioctl(fd, ioctl(110), 0)  # INPUT_PROP_POINTER
    for code, minimum, maximum, resolution in [(0, 0, 10000, 100), (1, 0, 10000, 100),
                                               (0x18, 0, 1023, 0), (0x19, 0, 63, 0),
                                               (0x1a, -64, 63, 0), (0x1b, -64, 63, 0)]:
        fcntl.ioctl(fd, ioctl(103), code)
        fcntl.ioctl(fd, ioctl(4, 28), struct.pack('H2xiiiiii', code, 0, minimum, maximum, 0, 0, resolution))
    fcntl.ioctl(fd, ioctl(3, 92), struct.pack('HHHH80sI', 3, 0x1234, 0x5678, 1,
                                           device_name.encode(), 0))
    fcntl.ioctl(fd, ioctl(1, 0, 0))
    created = True

    def event(kind, code, value):
        os.write(fd, struct.pack('llHHi', 0, 0, kind, code, value))

    def sync():
        event(0, 0, 0)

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
    def axes(x=1000, y=2000, pressure=0, tx=-20, ty=15):
        for code, value in [(0,x), (1,y), (0x18,pressure), (0x19,10 if pressure == 0 else 0), (0x1a,tx), (0x1b,ty)]:
            event(3, code, value)

    for line in sys.stdin:
        mode = line.strip()
        if mode == 'prime':
            # the build host libinput 1.28.1 enables its forced-proxout timer until it sees a
            # genuine BTN_TOOL_PEN release. Teach it this device's complete cycle.
            axes()
            event(1, 0x140, 1)
            sync()
            time.sleep(0.01)
            event(1, 0x140, 0)
            sync()
        elif mode == 'hover':
            axes()
            event(1, 0x140, 1)
            sync()
        elif mode == 'motion':
            axes(1100, 2000)
            sync()
        elif mode == 'down':
            axes(1200, 2100, 256)
            event(1, 0x14a, 1)
            sync()
        elif mode == 'stroke':
            for i in range(1, 11):
                axes(1200 + i * 25, 2100 + i * 10, 256 + i * 60, -20 + i * 4, 15 - i * 2)
                sync()
                time.sleep(0.012)
            event(1, 0x14b, 1)
            sync()
            time.sleep(0.02)
            event(1, 0x14b, 0)
            sync()
            time.sleep(0.02)
            # Real libinput smooths coordinates; maintain the out-of-window
            # position long enough to verify the implicit grab beyond the edge.
            for step in range(12):
                axes(5000 + step * 10, 4000, 900)
                sync()
                time.sleep(0.012)
        elif mode == 'up':
            axes(5000, 4000)
            event(1, 0x14a, 0)
            sync()
        elif mode == 'out':
            event(1, 0x140, 0)
            event(1, 0x141, 0)
            sync()
        elif mode == 'eraser':
            axes(1000, 2000)
            event(1, 0x141, 1)
            sync()
        elif mode == 'unplug':
            fcntl.ioctl(fd, ioctl(2, 0, 0))
            created = False
        else:
            raise RuntimeError('unknown tablet replay ' + mode)
        time.sleep(0.08)
        print('done ' + mode, flush=True)

finally:
    if fd is not None:
        if created:
            fcntl.ioctl(fd, ioctl(2, 0, 0))
        os.close(fd)
    if os.path.exists(rule):
        os.unlink(rule)
    subprocess.run(['udevadm', 'control', '--reload-rules'], check=False, timeout=5)
