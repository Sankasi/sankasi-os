#!/bin/bash
# BL79: the libraries the compositor loads at run time (libloading::Library::new("lib...so.N")) have no linker dependency, so the package must name them:
# without libegl1 the compositor falls back to CPU composition ("CG2: CPU composition (the GPU path could not start) error=libEGL.so.1") and the desktop has no
# smooth cursor and no animations (the owner the test laptop, a machine whose Debian had no libegl1 installed).
# Usage: bash image/tests/test-gpu-runtime-libs.sh     Exit 0 = every such library is covered by RUNTIME_DEPS.
set -u
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
DEPS=$(grep -E '^RUNTIME_DEPS=' "$ROOT/image/build-deb.sh" | head -1)
fail=0
# library file name (as dlopened) -> Debian package
declare -A PKG=( ["libEGL.so.1"]="libegl1" ["libgbm.so.1"]="libgbm1" ["libGLESv2.so.2"]="libgles2" )
for lib in "${!PKG[@]}"; do
    if grep -rqF "Library::new(\"$lib\")" "$ROOT/compositor/src" --include=*.rs; then
        if echo "$DEPS" | grep -q "${PKG[$lib]}"; then echo "PASS: $lib is loaded by the compositor and ${PKG[$lib]} is in RUNTIME_DEPS"
        else echo "FAIL: the compositor loads $lib but ${PKG[$lib]} is not in RUNTIME_DEPS"; fail=1; fi
    else
        echo "SKIP: the compositor does not load $lib"
    fi
done
exit $fail
