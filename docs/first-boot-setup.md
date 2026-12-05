# First login after installation (BL579)

The installer writes an empty `/var/lib/sankasi/welcome-done` **pending** marker
(the legacy filename) and `installer-handoff.json`, removing any inherited
`welcome-completed` marker. This directory stays root-owned and is not writable
by desktop applications.

The compositor and Welcome share `sankasi_ui::first_boot::should_launch`.
Welcome starts only while installer setup is pending, with neither a system
completion nor a legacy `~/.config/sankasi/welcome-done` completion. A live
session without installer state skips it. Closing Welcome before Finish leaves
setup pending for the next login.

Finish saves the desktop choices, then invokes the argument-free
`sankasi-finish-welcome.service` over systemd's D-Bus API. The installed polkit
rule permits only this unit's start action for an active local session, without
an extra password prompt. Remote/inactive sessions, other units, and other
operations receive no authorization from this rule. This works with the
compositor's inherited `no_new_privs` sandbox, which blocks setuid helpers.
The fixed root service runs `/usr/libexec/sankasi-finish-welcome`. The helper durably
publishes `/var/lib/sankasi/welcome-completed` containing `done`, then removes
the pending marker and installer hand-off. Completion wins even if cleanup was
interrupted. Finally Welcome writes the compatible per-user marker and closes.
A failed save keeps the window open so Finish can retry; it does not write a
user marker that could hide incomplete setup.

The system completion survives reboot and applies even to accounts without a
per-user marker. It is deliberately separate from preferences in desktop.json.

## Verification

Rust checks must use the coordinator's runner:

```sh
cargo test -p sankasi-ui bl579
cargo test -p sankasi-welcome --lib bl579
cargo test -p sankasi-installer welcome_handoff_marker_and_json_are_written_into_the_target
PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s image/tests -p test_bl579_welcome.py
```

`tools/vm/check_bl579_first_boot.py` uses a built live root, the existing
`tools/vm/greetd-vm.Dockerfile` builder image, and a directory containing the
current the build host-built `sankasi-compositor` and `sankasi-welcome` binaries. It never
runs Cargo. For example:

```sh
python3 tools/vm/check_bl579_first_boot.py \
  --rootfs /srv/sankasi/vm/build/rootfs \
  --binaries /tmp/bl579-binaries \
  --out /srv/sankasi/vm/bl579-new-run
```

The output directory must not exist. The source root is mounted read-only;
only a new disposable 6 GiB image is changed. KVM is the default (`--tcg` is
available). Real greetd logs in a regular user, the production compositor
launches Welcome, QMP focuses the window and advances through Finish with the real keyboard device,
and the observer checks the actual Wayland window and system/user flags. An
ACPI shutdown flushes the disk; the same disk boots again and at least 25
session observations must show completion and no Welcome window. Screenshots,
serial logs, binary hashes, QEMU commands and result.json are retained. No the test machine
host is accessed.
