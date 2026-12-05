#!/usr/bin/env bash
# BL543: run the compiled uinput integration test on the build host in an isolated container.
# Build first, from the worktree:
# cargo test -p sankasi-compositor --features uinput-tests --test bl543_uinput_gestures --no-run
# Run this script ON the build host with the executable path printed by that build. Never on the test machine.
# Source, executable, host libraries, device directory and udev metadata are read-only;
# only this test's virtual touchpad is created. The container has no network.
set -euo pipefail
[ "$#" -eq 1 ] || { echo "usage: $0 /absolute/path/to/bl543_uinput_gestures-executable" >&2; exit 2; }
binary=$(realpath "$1")
test -x "$binary"
test -c /dev/uinput
test -d /run/udev
repo=$(cd "$(dirname "$0")/../.." && pwd)
binary_dir=$(dirname "$binary")
exec docker run --rm --network none --cap-drop ALL \
    --device /dev/uinput --device-cgroup-rule 'c 13:* rw' \
    --mount "type=bind,src=$repo,dst=$repo,readonly" \
    --mount "type=bind,src=$binary_dir,dst=$binary_dir,readonly" \
    --mount type=bind,src=/usr,dst=/usr,readonly \
    --mount type=bind,src=/etc/alternatives,dst=/etc/alternatives,readonly \
    --mount type=bind,src=/dev/input,dst=/dev/input,readonly \
    --mount type=bind,src=/run/udev,dst=/run/udev,readonly \
    debian:trixie "$binary" --nocapture --test-threads=1
