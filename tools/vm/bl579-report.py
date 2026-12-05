#!/usr/bin/python3
"""Guest-side read-only observer. It never completes or launches Welcome itself."""
import json
from pathlib import Path
import socket
import subprocess
import time

while True:
    try:
        with socket.socket(socket.AF_UNIX) as stream:
            stream.settimeout(2)
            stream.connect('/run/user/12001/sankasi/compositor.sock')
            data = bytearray()
            while True:
                chunk = stream.recv(65536)
                if not chunk:
                    break
                data.extend(chunk)
        report = json.loads(data)
        windows = [w for w in report['windows'] if w.get('app_id') == 'sankasi-welcome']
        state = Path('/var/lib/sankasi')
        welcome_log = Path('/home/bl579/.local/state/sankasi/welcome.log')
        print('BL579_STATE ' + json.dumps({
            'welcome': len(windows), 'focused': any(w.get('focused') for w in windows), 'titles': [w.get('title') for w in windows],
            'log': welcome_log.read_text(errors='replace')[-1200:] if welcome_log.exists() else '',
            'pending': (state / 'welcome-done').exists(),
            'completed': (state / 'welcome-completed').read_text() if (state / 'welcome-completed').exists() else '',
            'user_done': Path('/home/bl579/.config/sankasi/welcome-done').exists(),
        }), flush=True)
    except Exception as error:
        print('BL579_WAIT ' + str(error), flush=True)
        log = Path('/home/bl579/.local/state/sankasi/session.log')
        if log.exists():
            print('BL579_SESSION ' + repr(log.read_text(errors='replace')[-4000:]), flush=True)
        else:
            result = subprocess.run(['journalctl', '-u', 'greetd', '-n', '5', '--no-pager'], capture_output=True, text=True)
            print('BL579_GREETD ' + repr(result.stdout[-2000:]), flush=True)
    time.sleep(1)
