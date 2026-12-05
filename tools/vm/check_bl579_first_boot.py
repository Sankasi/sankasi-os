#!/usr/bin/env python3
"""BL579: real greetd login → compositor → Welcome → Finish → persistent second QEMU boot.

Supply a built live root and WS2-built binaries (no Cargo is run here). Only a
new disposable disk is modified. QMP sends real keyboard input; the observer
reads actual mapped windows and system/user state. No PC3 access.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import socket
import subprocess
import time

REPO = Path(__file__).resolve().parents[2]


def require(ok, message):
    if not ok:
        raise AssertionError(message)


def verify_second_boot(rows, first_log):
    require(len(rows) >= 25, 'fewer than 25 second-login observations')
    require(all(row['welcome'] == 0 for row in rows), 'Welcome launched again on second boot')
    require(all(row['completed'] == 'done\n' and row['user_done'] and not row['pending'] for row in rows),
            'completion did not survive reboot')
    require(all(row['log'] == first_log for row in rows),
            'Welcome process ran again, even if it exited without mapping a window')


class Boot:
    def __init__(self, out, number, tcg):
        self.out, self.number = out, number
        self.serial = out / f'boot-{number}.serial.log'
        self.qmp_path = out / f'qmp-{number}.sock'
        self.command = ['qemu-system-x86_64', '-machine', 'q35,accel=' + ('tcg' if tcg else 'kvm'),
                        '-cpu', 'max' if tcg else 'host', '-m', '3072', '-smp', '2',
                        '-kernel', str(out / 'vmlinuz'), '-initrd', str(out / 'initrd.img'),
                        '-append', 'root=/dev/vda rw quiet console=tty0 console=ttyS0,115200 systemd.mask=serial-getty@ttyS0.service',
                        '-drive', f'file={out / "installed.raw"},format=raw,if=virtio',
                        '-device', 'virtio-vga,xres=1280,yres=800', '-display', 'none',
                        '-device', 'virtio-keyboard-pci', '-device', 'virtio-tablet-pci',
                        '-qmp', f'unix:{self.qmp_path},server=on,wait=off',
                        '-serial', f'file:{self.serial}', '-no-reboot']
        (out / f'boot-{number}.command.json').write_text(json.dumps(self.command, indent=2))
        self.log = (out / f'boot-{number}.qemu.log').open('w')
        self.process = subprocess.Popen(self.command, stdout=self.log, stderr=self.log)
        deadline = time.monotonic() + 30
        while not self.qmp_path.exists():
            require(self.process.poll() is None, 'QEMU exited at startup')
            require(time.monotonic() < deadline, 'QMP startup timed out')
            time.sleep(.1)
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.settimeout(10)
        self.socket.connect(str(self.qmp_path))
        self.stream = self.socket.makefile('rw')
        self.stream.readline()
        self.qmp('qmp_capabilities')

    def qmp(self, name, arguments=None):
        self.stream.write(json.dumps({'execute': name, 'arguments': arguments or {}}) + '\n')
        self.stream.flush()
        while True:
            reply = json.loads(self.stream.readline())
            require('error' not in reply, str(reply))
            if 'return' in reply:
                return reply['return']

    def states(self):
        return [json.loads(line.split('BL579_STATE ', 1)[1]) for line in self.serial.read_text(errors='replace').splitlines(keepends=True)
                if line.endswith('\n') and 'BL579_STATE ' in line]

    def wait(self, predicate, timeout, reason):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            require(self.process.poll() is None, 'guest exited before ' + reason)
            states = self.states()
            if states and predicate(states):
                return states[-1]
            time.sleep(.5)
        self.shot('failure')
        raise AssertionError('timed out: ' + reason + '; see ' + str(self.serial))

    def shot(self, name):
        ppm = self.out / f'boot-{self.number}-{name}.ppm'
        self.qmp('screendump', {'filename': str(ppm)})
        from PIL import Image
        Image.open(ppm).save(ppm.with_suffix('.png'))
        ppm.unlink()

    def shutdown(self):
        # ACPI poweroff flushes the real persistent disk; a forced quit is never a passing reboot.
        self.qmp('system_powerdown')
        self.process.wait(timeout=90)
        require(self.process.returncode == 0, 'unclean guest shutdown')

    def close(self):
        if self.process.poll() is None:
            try:
                self.shutdown()
            except (OSError, RuntimeError, subprocess.TimeoutExpired, AssertionError):
                self.qmp('quit')
                self.process.wait(timeout=15)
        self.stream.close()
        self.socket.close()
        self.log.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--rootfs', type=Path, required=True)
    parser.add_argument('--binaries', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--tcg', action='store_true')
    args = parser.parse_args()
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    dockerfile = REPO / 'tools/vm/greetd-vm.Dockerfile'
    image = 'sankasi-greetd-vm:' + hashlib.sha1(dockerfile.read_bytes()).hexdigest()[:12]
    inputs = {name: hashlib.sha256((args.binaries / name).read_bytes()).hexdigest()
              for name in ['sankasi-compositor', 'sankasi-welcome']}
    (out / 'inputs.json').write_text(json.dumps(inputs, indent=2))
    with (out / 'build.log').open('w') as log:
        subprocess.run(['docker', 'run', '--rm', '-e', f'UID_OUT={os.getuid()}:{os.getgid()}',
                        '-v', f'{args.rootfs.resolve()}:/source:ro', '-v', f'{args.binaries.resolve()}:/binaries:ro',
                        '-v', f'{REPO}:/repo:ro', '-v', f'{out}:/out', image,
                        'sh', '/repo/tools/vm/bl579-make-root.sh'], stdout=log, stderr=log, check=True)
    results = []
    first = Boot(out, 1, args.tcg)
    try:
        first.wait(lambda rows: len(rows) >= 3 and all(row['welcome'] == 1 and row['focused'] and row['pending'] and not row['completed'] for row in rows[-3:]),
                   180, 'first-login Welcome window')
        first.shot('welcome')
        # Establish real pointer/keyboard focus, then advance and Finish. A device's
        # initial activation key may be consumed by focus; the asserted end state
        # is durable completion, not a count of synthesized events.
        first.qmp('input-send-event', {'events': [
            {'type': 'abs', 'data': {'axis': 'x', 'value': 16383}},
            {'type': 'abs', 'data': {'axis': 'y', 'value': 7208}}]})
        for pressed in [True, False]:
            first.qmp('input-send-event', {'events': [{'type': 'btn', 'data': {'down': pressed, 'button': 'left'}}]})
            time.sleep(.2)
        for step in range(10):
            first.qmp('send-key', {'keys': [{'type': 'qcode', 'data': 'ret'}]})
            time.sleep(1.5)
            rows = first.states()
            if rows and rows[-1]['completed'] == 'done\n' and rows[-1]['welcome'] == 0:
                break
        state = first.wait(lambda rows: rows[-1]['welcome'] == 0 and not rows[-1]['pending']
                           and rows[-1]['completed'] == 'done\n' and rows[-1]['user_done'],
                           60, 'Finish commits system state and closes Welcome')
        first.shot('completed')
        results.append({'boot': 1, **state})
        first.shutdown()
    finally:
        first.close()
    second = Boot(out, 2, args.tcg)
    try:
        state = second.wait(lambda rows: len(rows) >= 25, 180, '25 observed second-login session samples')
        rows = second.states()
        verify_second_boot(rows, results[0]['log'])
        second.shot('skipped')
        results.append({'boot': 2, 'observations': len(rows), **state})
        second.shutdown()
    finally:
        second.close()
    (out / 'result.json').write_text(json.dumps(results, indent=2) + '\n')
    print('PASS BL579 ' + str(out / 'result.json'))


if __name__ == '__main__':
    main()
