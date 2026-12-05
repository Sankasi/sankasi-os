#!/usr/bin/env python3
"""BL546: observe the actual bar badge and activate the live centre clear button."""
import json
import math
import os
from pathlib import Path
import re
import socket
import subprocess
import sys
import time
import uuid


class CheckFailure(Exception):
    pass


def exchange(path, request=None, *, deadline=None):
    # An inactivity timeout alone can be extended forever by a slow sender.
    # Connect, request and the complete response share one bounded budget.
    operation_deadline = time.monotonic() + 2
    deadline = operation_deadline if deadline is None else min(deadline, operation_deadline)

    def remaining():
        budget = deadline - time.monotonic()
        if budget <= 0:
            raise CheckFailure('socket response deadline exceeded')
        return budget

    try:
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as client:
            client.settimeout(remaining())
            client.connect(str(path))
            # The inspect socket only sends and closes. Requests belong exclusively
            # to the notification centre's separate socket, never to inspect.
            if request is not None:
                client.settimeout(remaining())
                client.sendall(json.dumps(request).encode())
                client.shutdown(socket.SHUT_WR)
            chunks, size = [], 0
            while True:
                client.settimeout(remaining())
                chunk = client.recv(65536)
                if not chunk:
                    break
                size += len(chunk)
                if size > 4 << 20:
                    raise CheckFailure('socket response exceeds 4 MiB')
                chunks.append(chunk)
    except socket.timeout as error:
        raise CheckFailure('socket response deadline exceeded') from error
    response = json.loads(b''.join(chunks))
    remaining()
    return response


def badge_count(report):
    """The count actually announced by the painted native bar button."""
    if not isinstance(report, dict) or not isinstance(report.get('bands'), list):
        raise CheckFailure('inspect report has no bands list')
    counts = []
    def walk(node):
        if not isinstance(node, dict):
            return
        if node.get('role_name') == 'push button' and isinstance(node.get('name'), str):
            match = re.fullmatch(r'Notifications(?: \(([0-9]+)\))?', node.get('name', ''))
            if match:
                counts.append(int(match[1]) if match[1] else 0)
        children = node.get('children', [])
        if isinstance(children, list):
            for child in children:
                walk(child)
    for band in report.get('bands', []):
        if isinstance(band, dict) and band.get('namespace') == 'sankasi-top-bar':
            before = len(counts)
            a11y = band.get('a11y')
            if isinstance(a11y, dict):
                walk(a11y.get('tree'))
            if len(counts) - before != 1:
                raise CheckFailure('each native bar output must expose exactly one Notifications button/count')
    if not counts:
        raise CheckFailure('inspect report has no native bar Notifications button/count')
    if len(set(counts)) != 1:
        raise CheckFailure(f'bar outputs disagree about badge count: {counts}')
    return counts[0]


def history(response):
    if not isinstance(response, dict) or not isinstance(response.get('Notifications'), list):
        raise CheckFailure('notification centre returned no Notifications list')
    if not all(isinstance(n, dict) for n in response['Notifications']):
        raise CheckFailure('notification centre returned malformed entries')
    return response['Notifications']


def run():
    runtime = Path(os.environ.get('XDG_RUNTIME_DIR') or f'/run/user/{os.getuid()}')
    inspect = runtime / 'sankasi/compositor.sock'
    centre = Path(os.environ.get('SANKASI_NOTIFICATIONS_SOCKET') or runtime / 'sankasi-notifications.sock')
    evidence_dir = Path(os.environ.get('XDG_STATE_HOME') or Path.home() / '.local/state') / 'sankasi/evidence'
    evidence_dir.mkdir(parents=True, exist_ok=True)
    evidence = evidence_dir / f'notification-badge-{time.time_ns()}.json'
    record = {'inspect_socket': str(inspect), 'centre_socket': str(centre)}

    def snapshot(phase, deadline):
        report = exchange(inspect, deadline=deadline)
        record[phase] = {'report': report}
        count = badge_count(report)
        notifications = history(exchange(centre, 'GetNotifications', deadline=deadline))
        record[phase].update(count=count, notifications=notifications)
        return count, notifications

    def wait_for(phase, predicate):
        deadline, error = time.monotonic() + timeout, ''
        while True:
            try:
                count, notifications = snapshot(phase, deadline)
                matches = predicate(count, notifications)
                if time.monotonic() >= deadline:
                    raise CheckFailure('poll phase deadline exceeded')
                if matches:
                    return count
                error = f'count={count}, history entries={len(notifications)}'
            except (OSError, ValueError, CheckFailure) as problem:
                error = str(problem)
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise CheckFailure(f'{phase}: {error}')
            # Never let a large finite interval overrun the phase (or overflow
            # time_t). Inspect and centre reads share the same deadline too.
            time.sleep(min(interval, remaining))

    script_dir = Path(os.environ.get('SCRIPT_DIR') or Path(__file__).parent)

    def command(args):
        result = subprocess.run(args, capture_output=True, text=True, timeout=10)
        if result.returncode:
            raise CheckFailure(f'UI command failed: {result.stderr.strip() or result.stdout.strip()}')
        return result.stdout.strip()

    def bar_layout(function):
        return command(['bash', '-c', '. "$1/bar-layout.sh"; ' + function,
                        'notification-badge', str(script_dir)])

    def click(x, y):
        command([sys.executable, '-I', str(script_dir / 'pc3-click.py'), 'click', str(int(x)), str(int(y))])

    def popup_bounds(report):
        matches = [band for band in report.get('bands', [])
                   if isinstance(band, dict) and band.get('namespace') == 'sankasi-notifications']
        if len(matches) != 1:
            raise CheckFailure('expected exactly one live notification centre popup')
        rect = matches[0].get('bounds', {})
        if not isinstance(rect, dict):
            raise CheckFailure('notification centre has invalid bounds')
        values = [rect.get(key) for key in ('x', 'y', 'w', 'h')]
        if not all(type(v) in (int, float) and math.isfinite(v) for v in values):
            raise CheckFailure('notification centre has invalid bounds')
        if values[2] < 160 or values[3] < 48:
            raise CheckFailure('notification centre is too small for its controls')
        return values

    def wait_for_popup(opened):
        deadline = time.monotonic() + timeout
        while True:
            report = exchange(inspect, deadline=deadline)
            if time.monotonic() >= deadline:
                raise CheckFailure("notification popup phase deadline exceeded")
            if not isinstance(report, dict) or not isinstance(report.get('bands'), list):
                raise CheckFailure('popup inspect report has no bands list')
            present = any(isinstance(b, dict) and b.get('namespace') == 'sankasi-notifications'
                          for b in report.get('bands', []))
            if present == opened:
                return report
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise CheckFailure('notification centre did not ' + ('open' if opened else 'close'))
            time.sleep(min(interval, remaining))

    try:
        timeout = float(os.environ.get('BL546_POLL_TIMEOUT', '10'))
        interval = float(os.environ.get('BL546_POLL_INTERVAL', '0.1'))
        # A NaN deadline never expires; an infinite sleep can lose the verdict.
        # Reject malformed timing before sending or clearing any notifications.
        if not math.isfinite(timeout) or timeout <= 0:
            raise CheckFailure('BL546_POLL_TIMEOUT must be finite and positive')
        if not math.isfinite(interval) or interval <= 0:
            raise CheckFailure('BL546_POLL_INTERVAL must be finite and positive')
        baseline = wait_for('before', lambda count, entries:
                            count == sum(n.get('read') is False for n in entries))
        title = 'BL546 ' + uuid.uuid4().hex
        record['test_summary'] = title
        sender = os.environ.get('BL546_NOTIFY_SEND', 'notify-send')
        sent = subprocess.run([sender, '-a', 'BL546 Check', '-t', '0', title,
                               'Notification badge verification'], capture_output=True, text=True, timeout=10)
        if sent.returncode:
            raise CheckFailure(f'notify-send failed: {sent.stderr.strip()}')
        after_send = wait_for('after_send', lambda count, entries:
                             count > baseline
                             and count == sum(n.get('read') is False for n in entries)
                             and any(n.get('summary') == title and n.get('read') is False for n in entries))
        bell = int(bar_layout('bx notifications'))
        # A previous check may have left this popup open. Close and reopen it
        # deliberately so the click cannot silently toggle it in the wrong direction.
        if any(b.get('namespace') == 'sankasi-notifications' for b in record['after_send']['report']['bands'] if isinstance(b, dict)):
            click(bell, 14)
            wait_for_popup(False)
        click(bell, 14)
        report = wait_for_popup(True)
        if 'sankasi-notifications' not in bar_layout('bar_popup_ns').splitlines():
            raise CheckFailure('bar layout did not identify the notification popup')
        x, y, width, height = popup_bounds(report)
        record['popup_before_clear'] = report
        # Select Notifications even if the centre was last left on Today.
        click(x + width / 4, y + 30)
        # Centre of the painted 72x24 Clear all button (PAD=16, right inset=24).
        # The popup's actual bounds supply its position and width.
        clear = (x + width - 60, y + 30)
        click(*clear)
        record.update(clear_method='notification-centre-click', clear_point=clear)
        wait_for('after_clear', lambda count, entries: count == 0 and not entries)
        record.update(result='PASS', before_count=baseline, after_send_count=after_send, after_clear_count=0)
        verdict, code = f'PASS notification-badge {evidence}', 0
    except (OSError, ValueError, CheckFailure, subprocess.SubprocessError) as error:
        record.update(result='FAIL', error=str(error))
        verdict, code = f'FAIL notification-badge {error} (evidence: {evidence})', 1
    evidence.write_text(json.dumps(record, indent=2) + '\n')
    print(verdict)
    return code


if __name__ == '__main__':
    try:
        sys.exit(run())
    except (OSError, ValueError, CheckFailure) as error:
        print(f'FAIL notification-badge {error}')
        sys.exit(1)
