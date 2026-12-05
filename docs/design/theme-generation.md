# Theme generations: one frame for every surface

Design rule (BL2009, BL2010): when the palette, mode, accent or an accessibility look (Reduce transparency, Reduce motion, high
contrast) is changed in Settings, the compositor's chrome, the top bar and Settings itself change in the same presented frame. No frame
shows two looks.

## Why it needed a protocol

Each process read the look file on its own timer, so surfaces changed a few frames apart. Nothing told the compositor which look a
client had drawn, so it could not hold a frame for a client that was late.

## Protocol: `sankasi_theme_v1` (protocols/sankasi-theme-v1.xml)

- `sankasi_theme_manager_v1.get_theme(id)`: a client takes part. The compositor sends `generation(n, hash)` at once (the current number;
  nothing to ack).
- `sankasi_theme_v1.generation(n, hash)` (event): the look changed. `n` increases by one per change; `hash` is the hex digest of the resolved
  theme (`sankasi_ui::theme::generation_hash`: palette, mode, accent, Reduce transparency, Reduce motion, high contrast).
- `sankasi_theme_v1.ack(n)` (request): the client has committed a frame drawn with generation `n`'s look.

## Compositor rule

1. It notices a change (SIGUSR1 from Settings, or its 2 s look check) by comparing `generation_hash()` with the last one.
2. It sends `generation(n+1, hash)` to every bound client. If there is none it applies the look at once (the old behaviour).
3. It **holds the next presentation**: its own look (`active_theme`, window chrome, materials, the wallpaper tint) is not applied, and no
   frame is presented, while it keeps sending frame callbacks so clients can draw.
4. Each client's `ack(n)` is recorded. When every client that was told has acked, or **one frame interval** has passed since the first
   frame callback after the announcement, the compositor applies its own look and presents. That frame holds every acked client's new
   buffer and the compositor's new look together.
5. A later change while one is held restarts the wait with the newest generation (older acks are ignored).

A client that is late, or hung, costs at most one frame of hold; the frame then shows its old look beside the others' new one, and the
real-session test (BL2009) names that frame and that client.

## Client rule

On `generation(n, hash)`: read the look now (the file the compositor read; a mismatch means a newer change is coming and its own event
follows), draw the next frame with it (at the next frame callback, or at once when none is pending), commit, then `ack(n)`. Toolkit apps
get this from `Window` (it forces a redraw on the event, and acks after the app's next `present`); the app only has to draw from the theme
it reads each frame. The top bar does the same for its bar surface.

## Fallback for old clients

A client that never binds the global is not waited for and not announced to: it reads the look on its own timer as before. The
compositor's own surfaces and every bound client still change together; the old client follows within its polling interval. A
compositor without the global (an old compositor) leaves the toolkit and the bar on their own polling, exactly as before.
