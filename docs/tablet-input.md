# Tablet input

The compositor advertises `zwp_tablet_manager_v2`. Native libinput tablet
samples retain their device and tool identities, including pen/eraser type,
64-bit serial, supported axes, pressure and tilt. Drawing applications receive
surface-local coordinates and framed tablet events. Tip contact and barrel
buttons keep their original application grab until released.

Locking the session, showing trusted consent, hiding the target or removing
the device releases contact and buttons and ends proximity. Hot-unplug sends
the protocol removal events to existing and late subscribers. Tablet cursor
surface and shape requests require the current client's proximity serial.

Run the headless protocol and native-device tests through the assigned build
worker (currently the build host):

```sh
cargo test -p sankasi-compositor --features uinput-tests --lib bl553 -- --test-threads=1 --nocapture
```

The native test requires noninteractive sudo, udev and `/dev/uinput` on the
worker. It creates one PID-named virtual tablet on a private seat, opens only
that tablet's event node, and removes its own device and rule on completion.
Two actual Wayland clients verify pressure, tilt, contact, focus and hot-unplug
through libinput and the compositor; the other protocol tests exercise grabs,
eraser identity, late subscription, lock cancellation and cursor serials.
These tests do not use the owner's desktop or the test machine.
