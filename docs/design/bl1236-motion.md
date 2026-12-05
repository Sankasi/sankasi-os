# BL1236 — interruptible shell motion

The implementation follows look-and-feel §9: standard cubic-bezier easing,
no popover spring/overshoot, and immediate endpoints with Reduce motion.

- Native popovers now use the registry's 140 ms entrance and 80 ms exit. Both
  directions start from the currently displayed opacity/offset. The entrance
  clock starts with the first presentable client buffer, so configure and
  synchronous content/backend work cannot consume the entrance unseen.
- A dismissal and its triggering button event in the same Wayland dispatch
  batch stay a close (BL850). A later activation during the fade can reverse
  on the same owned layer from its closing picture, without an unmap/configure
  gap. An externally compositor-closed layer role is replaced, not reused. The per-batch guard is cleared after dispatch/draw.
- Window focus elevation uses the same standard curve. Snap/maximize retargets
  sample the interrupted snapshot against its *previous* destination, before
  applying the new destination; using the new destination caused a roughly
  494 px position jump in the rapid-snap regression.
- Notification tab selection and the DND knob use interruptible highlight
  transitions. Shared toolkit row highlights retain every still-visible fade,
  including fast moves across three rows. A returning row resumes from its
  current value rather than dropping to zero.
- Store progress retains the existing 180 ms `normal` registry duration. The
  retarget origin is converted from the displayed fraction back to percentage
  units. Reduce motion settles even an unchanged target and requests no glide
  frames. Turning it off cannot resurrect a previous glide.
- Native bar settings polling now follows accessibility-only changes without
  requiring a dark/light change. A live Reduce motion switch discards old
  popover/selection/focus phases. A late frame still paints an exact endpoint
  once before idling; removed controls are pruned so this cannot create an
  endless redraw loop.

The old A12 test that required a spring overshoot conflicted with the shell
spec. It now pins 140/80 ms and checks every sampled position/opacity stays
within its endpoints. Its initial/final-state and reduced-motion assertions
remain. Other tests were retained.

## Headless verification

All Cargo runs use the coordinator's the build host wrapper:

```sh
cargo test -p sankasi-compositor --lib windows::motion::tests:: -- --test-threads=1
cargo test -p sankasi-top-bar-native --test bl1236_motion
cargo test -p sankasi-top-bar-native --test bl1236_live_settings
cargo test -p sankasi-top-bar-native --bin sankasi-top-bar bl1236
cargo test -p sankasi-toolkit --test bl1236_selection
cargo test -p sankasi-store --test bl1236_progress
PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tools/tests -p test_bl1236_motion_video.py
```

The compositor tests use actual window snapshots and an explicit presentation
clock. The native-client regression launches the real bar executable against
a Wayland compositor, changes Reduce motion without changing colours, and
reads actual SHM commits. Reduced motion has a fully drawn first frame with
no subsequent fade; disabling it restores distinct animated frames. Both CPU
and real EGL/GPU composition preserve the original backdrop beneath the
transparent first opening frame. Pure frame tests sample 60/120/144 Hz,
repeated reversals, delayed final frames, exact endpoints, and idle cleanup.

The broader window-motion suite passed 66 tests, native-bar library 161,
toolkit animation 7, and Store design 16. The full native-bar binary suite
passed 486 and failed two existing BL1039 label-centering tests. The same two
assertions fail on untouched starting main `b47874b23` (single-line midpoint
21 px; ImageMagick first-line midpoint 3 px). Their typography implementation
and assertions were not changed.

## the test machine video: coordinator hand-off

**No the test machine video has been recorded by this builder.** The standing instruction
forbids touching the test machine; clarification about running the requested recording is
pending. Headless evidence is not described as the test machine evidence. The following
check is ready for the coordinator, after deploying the completed build.

Build the actual compositor, bar and the read-only review scene through the build host:

```sh
cargo build -p sankasi-compositor --bin sankasi-compositor
cargo build -p sankasi-top-bar-native --bin sankasi-top-bar
cargo build -p sankasi-store --example bl1236_motion_scene
```

The scene uses the **production Store progress painter/animator** and shared
toolkit row painter. It cycles targets every 65 ms and then settles. It makes
no PackageKit calls, catalog downloads, installations, or settings writes.
Its window explicitly says it is a review fixture, not a package transaction.

The coordinator deploys/restarts the intended compositor and bar normally and
stages the scene binary in a user-owned evidence directory. Create a manifest
for that exact source commit and those three built artifacts:

```json
{
  "commit": "<published source commit>",
  "sha256": {
    "compositor": "<SHA256 of deployed sankasi-compositor>",
    "bar": "<SHA256 of deployed sankasi-top-bar>",
    "scene": "<SHA256 of bl1236_motion_scene>"
  }
}
```

As the existing `sankasi` session user, through the approved check workflow:

```sh
bash tools/pc3/check-bl1236-motion-video.sh \
  --manifest /path/to/bl1236-manifest.json \
  --scene /path/to/bl1236_motion_scene
```

Start on an empty desktop (the collector refuses to alter existing app layouts
or focus). A symlinked desktop config is refused rather than replaced. The wrapper takes the the test machine input lock once, obtains bar positions through
`bar-layout.sh`, and sources `work-area.sh`. The collector checks hashes of
both deployed files **and running `/proc/PID/exe` images**; replacing a binary
without restarting the session cannot produce mislabeled evidence. It uses
one owned uinput keyboard/pointer, actual inspector bounds, and the product's
screen recorder to capture normal and reduced-motion movies. It observes
popover mapping/reopening beyond the close deadline, focus and changed snap destinations;
the scene supplies repeated real progress/selection component reversals.

The check temporarily changes only Reduce motion by read-modify-write,
preserving unrelated keys including `allow_user_screencopy`, and restores the
exact original bytes/permissions. It closes only its owned scene processes.
It never deploys, installs packages, restarts the session, or reboots the test machine.
`ffprobe` validates dimensions/duration/frame rate; decoded frame hashes reject
a frozen recording. It writes videos, build hashes, inspector checkpoints and
`result.json` under `~/.local/state/sankasi/evidence/bl1236-*`.

A collector PASS means real changing screen videos were saved with the stated
build and settings. Manual video review is still required to judge appearance;
it does not infer timing correctness merely because input commands were sent.
