Smithay 0.4.4 as published on crates.io, licence unchanged (LICENSE.txt).

BL553: remove_tablet/remove_tool and their clear variants explicitly emit the
removed event to live protocol resources. The upstream tool waits for inner
Drop, but TabletToolUserData itself owns an Arc handle, so a client waiting for
removed before destroying its resource never receives it. Tablet removal had
no equivalent notification at all. Helpers drain the weak instance lists so
later Drop cannot send duplicate removal. No upstream tests or assertions changed.

Regression: compositor/src/input/bl553_tests.rs physically removes an isolated
uinput tablet after pen and eraser use, then requires both tool removals and the
tablet removal at the live Wayland client. It failed before this patch after
all preceding pressure/tilt, implicit-grab and gate checks passed.

The tool also remembers its focused tool resource as a weak reference. On the
libwayland backend, same_client_as deliberately returns false for destroyed
surfaces. Looking the recipient up via a dead canvas dropped its final up/out
and could leave is_down set. Proximity-out now uses the original live recipient
and resets down state unconditionally. The same live uinput test destroys its
canvas during an eraser stroke and requires up/out before unplug; this assertion
failed before the focused-resource patch. All existing assertions remain.

A resource bound while the pen is already hovering also needs proximity-in
before motion. The motion path detects an absent focused recipient and enters
it first. A second real-uinput regression delays binding the tablet seat until
after hover, requires an entry before axes, then completes a stroke and unplug.

The two tool-identity events now split their 64-bit values at bit 32 (upstream
shifted by 16). A live Wayland client round-trip test uses nonzero values in
every word of both IDs; the original serial was observed corrupted on the wire
before the fix. The two real-uinput tests remain unchanged and passing.

Tablet cursor requests now validate the latest proximity-in serial for both
`zwp_tablet_tool_v2.set_cursor` and `wp_cursor_shape_device_v1.set_shape`.
The compositor's independent live-client regression sends a future serial,
requires it to leave the cursor unchanged, then verifies a valid named shape.
Its pre-fix run changed the cursor to crosshair despite the invalid serial.
The pointer cursor request path and previous tablet lifecycle tests are retained.


BL900 adds `XdgForeignState::imported_parent`, a read-only query of the
capability-linked child relationship. The compositor uses it to style imported
portal sheets while preserving ordinary xdg_toplevel.set_parent transients.

An export now tracks each child and its owning import separately. Destroying
one import detaches only its children; revoking an export notifies all live
importers and detaches every child. The compositor calls `surface_destroyed`
when a parent wl_surface dies, so keeping the export resource alive cannot
retain a dead parent. Reparenting retires the previous import's ownership.
The original single requested_child slot could lose independent dialogs and
export revocation did not send the destroyed event.

`export_alias` registers compositor-owned Xwayland XIDs in the same lifetime
machinery. Only these x11: aliases may use an xwayland-shell parent; the child
still requires an xdg_toplevel role. Normal foreign handles retain upstream
parent validation, including cycle rejection. X11 window removal revokes the
alias and its imports.

Regression: compositor/tests/bl900_portal_parent.rs uses separate untrusted
Wayland clients for attachment, modal input, two independent importers, export
revocation and parent destruction. It also maps a real Xwayland client, imports
its XID and observes revocation on X11 destruction. Lifetime assertions failed
before these fixes. No upstream tests or assertions were removed or relaxed.

BL900 also fixes TouchInternal::cancel after a completed frame. Upstream skips
contacts whose latest update was already framed, so cancelling a stationary
parent contact neither sent wl_touch.cancel nor cleared its focus. Cancellation
now takes every active focus, clears pending frame delivery and uses the new
cancellation sequence. The live keyboard/pointer/touch test requires exactly one
cancel for a framed parent contact, and positive input delivery after unsetting
modal. Its pre-fix run received zero cancels. Existing touch tests are unchanged.

BL9940 adds `X11Surface::client_pid`, the process the X server's X-Resource
extension names for a window's connection (the `x11rb/res` feature), and
`X11Surface::kill_client`. Force Quit uses them: `X11Surface::pid` repeats the
_NET_WM_PID the app wrote, which for a sandboxed app is a number in its own PID
namespace and may be another process here.

Regression: compositor/tests/bl9940_force_quit.rs.

## X11 input focus (BL9954)

`X11Surface::take_input_focus` gives a window the X server's input focus the way its ICCCM input model asks for. Smithay does this only in
`KeyboardTarget for X11Surface`; the compositor's seat focuses `wl_surface`s, so nothing did, and a window that came forward without a click
looked focused while the keys went to the X11 window clicked last.
