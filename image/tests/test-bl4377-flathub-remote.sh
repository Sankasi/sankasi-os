#!/usr/bin/env bash
# BL4377: the installed system must ship flatpak with the Flathub remote preconfigured
# (system-wide): the sankasi-store package's postinst adds the remote at configure time,
# and the Store already installs, updates and removes Flathub apps through the flatpak CLI.
set -euo pipefail
test "$#" -eq 1 || { echo "usage: $0 sankasi-store.deb" >&2; exit 2; }
python3 -B - "$1" <<'PY'
import subprocess, sys
archive = sys.argv[1]
control = subprocess.check_output(['dpkg-deb', '--info', archive, 'control'], text=True)
assert 'Depends:' in control and 'flatpak' in control.split('Depends:')[1].splitlines()[0], \
    'FAIL BL4377 sankasi-store does not depend on flatpak'
import tempfile, os
with tempfile.TemporaryDirectory() as d:
    subprocess.check_call(['dpkg-deb', '-e', archive, d])
    pi = os.path.join(d, 'postinst')
    assert os.path.isfile(pi), 'FAIL BL4377 sankasi-store ships no postinst'
    body = open(pi).read()
    assert 'flatpak remote-add --system --if-not-exists flathub' in body, \
        'FAIL BL4377 postinst does not preconfigure the Flathub remote system-wide'
    assert os.access(pi, os.X_OK), 'FAIL BL4377 postinst is not executable'
print('PASS BL4377 sankasi-store ships flatpak dep and a system-wide Flathub postinst')
PY
