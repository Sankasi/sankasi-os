# BL10073 verification

the test machine verification after waking the session:

- `sankasi-permissions.service` and `.socket` are active and `/run/sankasi/permissions.sock` exists.
- The broker now recognizes the packaged first-party `sankasi-camera` identity and returns an allowed camera request; the Camera app reaches device detection instead of the previous permission-denied screen.
- The WebRTC display sample opens the browser's screen-share consent chooser through the Sankasi portal. The compositor/portal path remains session-scoped and consent-gated.

The the test machine image has no camera device exposed (`No camera detected` after permission was granted), so physical preview cannot be demonstrated on that host. The broker failure was fixed; hardware availability is a separate device condition.
