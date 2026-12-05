"""Private-seat uinput tablet. Its node is consumed only by the headless fixture."""
import fcntl
import glob
import os
import struct
import subprocess
import sys
import time

name = 'Sankasi BL553 tablet ' + str(os.getpid())
seat = 'sankasi-bl553-' + str(os.getpid())
rule = '/run/udev/rules.d/99-sankasi-bl553-' + str(os.getpid()) + '.rules'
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
    for event_type in [1, 3]:
        fcntl.ioctl(fd, ioctl(100), event_type)
    for key in [0x140, 0x141, 0x14a, 0x14b, 0x14c]:
        fcntl.ioctl(fd, ioctl(101), key)
    fcntl.ioctl(fd, ioctl(110), 0)  # INPUT_PROP_POINTER, not a touchscreen
    for code, minimum, maximum, resolution in [
        (0, 0, 4000, 40), (1, 0, 3000, 40), (0x18, 0, 1023, 0),
        (0x19, 0, 255, 0), (0x1a, -64, 64, 0), (0x1b, -64, 64, 0),
    ]:
        fcntl.ioctl(fd, ioctl(103), code)
        fcntl.ioctl(fd, ioctl(4, 28), struct.pack('H2xiiiiii', code, 0, minimum, maximum, 0, 0, resolution))
    fcntl.ioctl(fd, ioctl(3, 92), struct.pack('HHHH80sI', 3, 1, 2, 1, name.encode(), 0))
    fcntl.ioctl(fd, ioctl(1, 0, 0))
    created = True
    sysname = bytearray(80)
    fcntl.ioctl(fd, ioctl(44, 80, 2), sysname, True)
    sysname = sysname.split(b'\0')[0].decode()
    until = time.monotonic() + 5
    while True:
        nodes = glob.glob('/sys/class/input/' + sysname + '/event*')
        if nodes and os.path.exists('/dev/input/' + os.path.basename(nodes[0])):
            break
        if time.monotonic() > until:
            raise RuntimeError('virtual tablet event node did not appear')
        time.sleep(0.01)
    path = '/dev/input/' + os.path.basename(nodes[0])
    while True:
        properties = subprocess.check_output(['udevadm', 'info', '--query=property', '--name', path], text=True, timeout=5).splitlines()
        if 'ID_SEAT=' + seat in properties and 'ID_INPUT_TABLET=1' in properties:
            break
        if time.monotonic() > until:
            raise RuntimeError('virtual tablet was not isolated/classified: ' + repr(properties))
        time.sleep(0.02)
    print(path, flush=True)

    def event(kind, code, value):
        os.write(fd, struct.pack('llHHi', 0, 0, kind, code, value))

    def sync():
        event(0, 0, 0)

    for line in sys.stdin:
        command = line.strip()
        if command == 'close':
            break
        if command == 'hover':
            event(1, 0x140, 1)
            for code, value in [(0, 1000), (1, 750), (0x18, 0), (0x19, 20), (0x1a, 0), (0x1b, 0)]:
                event(3, code, value)
            sync()
        elif command in ['low', 'high']:
            for code, value in [(0, 1100 if command == 'low' else 1200), (1, 800),
                                (0x18, 256 if command == 'low' else 768), (0x19, 0), (0x1a, 30), (0x1b, -20)]:
                event(3, code, value)
            event(1, 0x14a, 1)
            sync()
        elif command == 'release':
            event(3, 0x18, 0)
            event(1, 0x14a, 0)
            sync()
            time.sleep(0.04)
            event(1, 0x140, 0)
            sync()
        else:
            raise RuntimeError('unknown tablet fixture command: ' + command)
        time.sleep(0.06)
        print('done ' + command, flush=True)
finally:
    if created:
        fcntl.ioctl(fd, ioctl(2, 0, 0))
    if fd is not None:
        os.close(fd)
    if os.path.exists(rule):
        os.unlink(rule)
        subprocess.run(['udevadm', 'control', '--reload-rules'], check=True, timeout=5)
