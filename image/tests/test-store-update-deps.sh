#!/usr/bin/env bash
# A real archive check: both the PackageKit daemon and its CLI must be pulled
# into a fresh desktop installation, without relying on other apps' packages.
set -euo pipefail
test "$#" -eq 1 || { echo "usage: $0 sankasi-desktop.deb" >&2; exit 2; }
python3 -B - "$1" <<'PY'
import re
import subprocess
import sys
package = subprocess.check_output(['dpkg-deb', '--field', sys.argv[1], 'Package'], text=True).strip()
if package != 'sankasi-desktop':
    raise SystemExit('FAIL BL408 expected a real sankasi-desktop archive')
depends = subprocess.check_output(['dpkg-deb', '--field', sys.argv[1], 'Depends'], text=True)
names = {match.group() for clause in re.split(r'[,|]', depends)
         if (match := re.match(r'[a-z0-9][a-z0-9+.-]*', clause.strip()))}
missing = {'packagekit', 'packagekit-tools'} - names
if missing:
    raise SystemExit('FAIL BL408 archive lacks update runtime dependencies: ' + ', '.join(sorted(missing)))
print('PASS BL408 archive depends on the real PackageKit daemon and CLI')
PY
