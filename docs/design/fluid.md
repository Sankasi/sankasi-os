# Sankasi Fluid — Design Analysis and Build Plan

> Internal product and engineering document. Sankasi-branded and free of third-party product names, identifiers, and provenance.

| Field | Value |
|---|---|
| Document ID | CIY-FLUID-DESIGN-001 |
| Product | Sankasi Fluid |
| Version | 1.0 |
| Date | 2026-11-19 |
| Owner | Sankasi Product Engineering |
| Status | Approved for planning |
| Classification | Internal — Confidential |
| Scope | Surface compositing, frame pacing, motion runtime, animation semantics, semantic materials, window and workspace behavior, direct manipulation, accessibility substitution, failure modes |
| Primary platforms | Sankasi OS, macOS, Windows, Linux |
| Related documents | [Sankasi OS](sankasi-os-design-analysis.md) · [Desktop Guide](sankasi-desktop-design-guide.md) · [Desktop Sheaf](sankasi-desktop-sheaf-design.md) · [Kiln](sankasi-kiln-design-analysis.md) |

## Originality statement

Sankasi Fluid is an original product. Its compositor architecture, motion runtime, spring parameterization, material vocabulary, terminology, and implementation plan are Sankasi's own. This document studies the public interface shape of a mature desktop graphics stack — the headers it publishes, the animation and material types it exposes, the process and linkage structure of its compositor, and the documented behavior of its window and display model — so that Fluid can meet the expectations set by thirty years of desktop computing without reproducing protected expression. No third-party header text, class name, API identifier, material name, curve constant, or screen is carried into the design.

No compositor implementation was decompiled or disassembled. The implementation ships inside the platform's shared library cache and was not read. Observations are of public headers, public symbol inventories, published API modules, process composition, and linker metadata — all artifacts a developer on that platform can inspect.

## Contents

- 1. Executive summary · 2. Scope and fidelity · 3. Method and evidence · 4. What makes a desktop feel fluid · 5. Principles · 6. Terminology and object model · 7. Compositing architecture · 8. Frame pacing and display timing · 9. The animation model · 10. The motion system · 11. Materials and depth · 12. Windows, workspaces, and management · 13. Direct manipulation · 14. Micro-motion · 15. Accessibility substitution · 16. System architecture · 17. Implementation plan · 18. Aurora Fluid · 19. Performance engineering · 20. Reliability and failure modes · 21. Security and privacy · 22. Platform integration · 23. Roadmap and risk · 24. Fidelity checklist · 25. Legal gates · Appendix A — Measured inventory · Appendix B — Motion tokens · Appendix C — Material specification · Appendix D — Telemetry events

---

## 1. Executive summary

A desktop feels fluid when four things are true at once, and each belongs to a different subsystem:

1. **Every pixel appears on the frame it was promised for.** That is a frame-pacing problem, solved by a display-timed render loop with a predicted presentation deadline.
2. **Motion has physical continuity.** That is an animation-model problem, solved by springs that carry velocity across interruptions rather than curves that restart from zero.
3. **Surfaces compose without the application knowing how.** That is a compositing problem, solved by a privileged surface server that owns assembly while clients own their content.
4. **Depth reads as one material, not as a stack of special cases.** That is a material-system problem, solved by a small semantic vocabulary and grouping, not by per-screen blur recipes.

The studied reference embodies all four, and its public artifacts show the proportions clearly. Its animation API is a value type with a spring that can be parameterized four different ways and integrated as a differential equation; its window type carries well over a hundred attributes; its material vocabulary is semantic and grew from appearance-based names by deprecating them; its compositor is a separate process whose launcher links almost nothing and whose implementation is served from the system's shared cache. The desktop's shell components are separate processes that all draw into the same layer tree.

Sankasi Fluid takes those four mechanisms and makes them one product with a small, generated, testable surface:

- **Fluid Core** — the scene model: surfaces, layers, properties, ownership.
- **Fluid Frame** — the frame scheduler: display links, presentation prediction, missed-frame accounting.
- **Fluid Motion** — the motion runtime: springs, timelines, retargeting, velocity handoff.
- **Fluid Material** — the semantic material system, compiled to one shader family.
- **Fluid Surface Server** — the compositor process that assembles displays.

### 1.1 Success metrics

| Metric | Target |
|---|---|
| Input-to-photon during direct manipulation | p95 ≤ 2 frames |
| Missed frames during a scripted 20-surface animation suite | < 0.1% |
| Animation start latency after input | ≤ 1 frame |
| Retarget continuity (velocity discontinuity) | 0 measurable jumps |
| Material cost at 4K with 8 glass surfaces | ≤ 3 ms GPU |
| Cold compositor start | under 300 ms to first frame |
| Surfaces supported per display at 60 Hz | 64 composited, 256 total |
| Accessibility substitution coverage | 100% of motion and material tokens |

### 1.2 Top risks

| Risk | Mitigation |
|---|---|
| Compositor becomes a single point of failure | Restartable server, window list held by the window manager, state replay |
| Blur stacks dominate GPU time | Depth cap, downsample, static-content caching, token-level budget |
| Motion feels "off" and nobody can say why | Motion conformance suite with recorded reference clips and timing assertions |
| Backend divergence in materials | One shader family, parameterized; pixel-diff against a reference renderer |
| Frame pacing regressions | Frame-time telemetry in CI; a missed-frame budget is a build gate |
| Security exposure through surfaces | Capability-scoped handles, capture exclusion, no cross-client readback |

---

## 2. Scope and fidelity

### 2.1 In scope

Surface and layer model; damage tracking and occlusion; display timing and frame pacing; animation value model; spring solver; retargeting and interruption; transition types; phase and keyframe animation; semantic materials including glass; corner and shadow geometry; window attribute sets and collection behaviors; workspaces and overview; direct-manipulation gestures; accessibility substitution; compositor process architecture; failure handling; telemetry.

### 2.2 Fidelity

| Area | Level |
|---|---|
| Surface server architecture and damage model | F1 |
| Frame pacing with predicted presentation deadlines | F1 |
| Spring model with velocity continuity | F1 |
| Semantic material vocabulary | F1 |
| Glass grouping and tint behavior | F1 |
| Window collection behaviors | F1 |
| Workspace switching and overview | F2 |
| Backend parity for materials | F2 at launch, F1 by phase 5 |

### 2.3 Out of scope for v1

A 3D application framework; a video compositor's full color pipeline (Fluid handles HDR display, not grading); remote/streamed desktops; window-server compatibility with third-party server protocols.

---

## 3. Method and evidence

The reference platform's public desktop stack was examined statically. Four artifact classes were read: public framework headers, public API modules, exported symbol inventories and linker metadata, and process composition. Nothing was executed beyond observing already-running system processes.

| Measurement | Value |
|---|---|
| Public headers in the UI framework | 305 |
| Public headers in the graphics framework | 60 |
| Public API module size (UI, Swift interface) | 1.99 MB |
| Public API module size (UI core, Swift interface) | 1.49 MB |
| Public types in the UI module | 556 |
| Properties declared on the window type | 113 |
| Properties declared on the layer type | 58 |
| Properties declared on the animation base type | 34 |
| Layer classes | 13 |
| Animation classes | 5 |
| Named timing functions | 5 |
| Keyframe calculation modes | 5 |
| Media-timing members | 8 |
| Spring parameters (physical) | 6 |
| Spring parameterizations (public initializers) | 4 |
| Spring solver operations | 6 |
| Named spring presets | 3 |
| Named transitions | 15 types |
| Legacy transition constants | 8 |
| Semantic materials (active) | 14 |
| Deprecated appearance-based materials | 6 |
| Material blending modes | 2 |
| Material states | 3 |
| Glass view members | 5 |
| Glass container members | 2 |
| Window collection behaviors | 16 |
| Window animation behaviors | 5 |
| Window style masks | 13 |
| Toolbar styles | 5 |
| Layer content redraw policies | 6 |
| Gesture recognizer classes | 6 |
| Presentation options | 16 |
| Frame-rate range fields | 3 |
| Compositor launcher dependencies | 2 |
| Shell processes observed | 8 |

Evidence quality:

| Class | Applies to |
|---|---|
| Measured | Counts, type inventory, parameterization shape, process and linkage structure |
| Inferred | Why a mechanism exists (from naming, arity, adjacent types, and deprecation history) |
| Assumed | Runtime behavior and internal algorithms, none of which were observed |

**Not done:** no decompilation, no disassembly, no reading of compositor implementation, no private headers, no recording of the reference UI for pixel copying, and no use of any vendor API name or material name in this document.

---

## 4. What makes a desktop feel fluid

Four mechanisms, and the evidence for each.

### 4.1 Composition is remote and privileged

The compositor is a separate process with its own privileges and its own clock. Its launcher links exactly two libraries — its own framework and the system library — and the implementing framework is not a file on disk; it is served from the shared library cache. That structure says what the compositor is: a small, early-launched, privileged service that loads one large graphics implementation.

Around it are separate processes: window manager, desktop rail, control center, notification center, login, and the status items. Every one of them draws through the same layer model. The desktop is not one program drawing a screen; it is a set of clients submitting surfaces to a server that assembles them.

**Lesson for Fluid:** the shell components are clients, not privileged painters. If the rail, the overview, and an application window are all surfaces, then every visual rule applies uniformly and every one of them can be animated, captured for a thumbnail, or occluded by the same code.

### 4.2 Animation is a value with a physical model

The reference's animation type is a plain value: it can be constructed, compared, combined, and passed to a mutation wrapper. Springs are not a special animation subclass in the newer layer — they are a first-class parameterization of the same value, and there is a public protocol through which a caller can supply its own integrator.

The spring type alone offers four public ways to describe one physical system: perceptual (duration and bounce), classic (response and damping ratio), physical (mass, stiffness, damping), and outcome-first (settling duration and damping ratio). It then exposes the solver itself: value at time, velocity at time, an incremental update step, and a settling-time estimate. That is not a tween. That is a simulation with a published interface.

**Lesson for Fluid:** motion is a numeric subsystem with a stable API, tested in isolation. A designer specifies perceptual parameters; the engine converts them; the solver is the same code path for every property.

### 4.3 Materials are semantic

The material vocabulary evolved in a revealing direction: the oldest names describe appearance ("light", "dark", "medium light", "ultra dark") and all six are deprecated in favour of names that describe **purpose** — titlebar, selection, menu, popover, sidebar, header, sheet, window background, HUD, full-screen, tooltip, content background, and the surfaces beneath windows and pages. Fourteen active semantic materials, two blending modes, three states.

The glass material added later follows the same discipline: a glass object with a tint, an interactive flag, a corner radius, and a *container* whose job is to make adjacent glass surfaces read as one continuous piece.

**Lesson for Fluid:** never expose blur radius. Expose a named material, and let the engine decide radius, saturation, tint, and cost. Grouping is part of the vocabulary because the visual failure mode — five separate frosted rectangles that should look like one pane — is a design-level bug, not a shader bug.

### 4.4 Time comes from the display

The frame loop is anchored to the display, not to a timer. A display link reports a timestamp, a duration, and a **target timestamp**; a frame-rate range carries minimum, maximum, and preferred rates; and the newer GPU-backed link reports a **target presentation timestamp** and a preferred frame latency. The window model exposes the display's maximum frame rate.

**Lesson for Fluid:** smoothness is meeting deadlines. The scheduler predicts when a frame will be shown and works backwards, and it reports misses rather than hiding them behind a timer.

---

## 5. Principles

1. **The server owns composition; the client owns content.** No application draws the screen.
2. **Every animation is a value.** Motion can be stored, combined, interrupted, and tested without side effects.
3. **Springs for geometry, curves for light.** Position, size, and layout move on springs; opacity and color use curves.
4. **Velocity is continuous.** An interrupted animation starts from the current velocity, never from zero.
5. **Deadlines, not durations.** The frame scheduler targets a presentation time and reports misses.
6. **Materials are semantic tokens.** Purpose-named, grouped, and costed; raw effect parameters never reach the caller.
7. **Shell components are clients.** Chrome, rail, overview, and app windows share one surface model.
8. **Reduced motion changes the mapping, not the product.** Every motion token has a substitution.
9. **Degrade in kind, not in silence.** If glass is unavailable, surfaces become opaque — and the change is recorded.

---

## 6. Terminology and object model

| Term | Meaning |
|---|---|
| **Display** | A physical or virtual output with a refresh behavior |
| **Surface** | A compositor-owned rectangle: texture, geometry, opacity, material, shadow |
| **Scene** | The tree of surfaces a client owns |
| **Layer** | A node in a scene with animatable properties |
| **Property** | A typed value with an owner, a presentation value, and a model value |
| **Transaction** | An atomic group of scene changes committed together |
| **Commit** | The act of handing a transaction to the server |
| **Damage** | The region of a surface that changed since the last frame |
| **Presentation time** | The moment a frame is shown on the display |
| **Display link** | The display-attached callback that drives a frame |
| **Frame-rate range** | Minimum, maximum, and preferred rates for a client |
| **Material** | A named effect applied while compositing, with a declared cost |
| **Glass group** | A set of adjacent glass surfaces merged into one material region |
| **Motion token** | A named motion with parameters and an accessibility substitution |
| **Collection behavior** | A declared property of how a window participates in workspaces and cycling |

The object model is deliberately small: displays, surfaces, layers, properties, transactions, materials, tokens. Variety is expressed through property values and declared attribute sets, not through new object kinds.

---

## 7. Compositing architecture

### 7.1 Process split

```
  ┌─────────── clients ────────────┐        ┌──── Fluid Surface Server ────┐
  │ app windows · rail · overview  │        │ frame scheduler · display    │
  │ chrome · notifications         │        │ composition · occlusion      │
  └───────┬────────────────────────┘        └───────────┬──────────────────┘
          │  surfaces + damage (shared memory)           │
          └──────────────────────►───────────────────────┘
                                                          │
                                              ┌───────────▼───────────┐
                                              │  backend (GPU / SW)   │
                                              └───────────────────────┘
```

Rules:

1. A client owns its scene tree and its content buffers. It never sees another client's surfaces.
2. The server owns display timing, assembly order, occlusion decisions, and final output.
3. Surface handles are capability-scoped: a handle grants compositing, not readback.
4. The server is restartable. The window manager holds the window list; on server restart the shell replays scenes and surfaces are recreated, so a compositor crash is a flicker, not a logout.

### 7.2 Damage and occlusion

A commit carries the changed region, not the whole surface. The server unions damage per surface, then per display, and composites only what is dirty; a fully covered surface receives no work at all.

| Rule | Reason |
|---|---|
| Damage is in surface coordinates and transformed server-side | Clients cannot lie about the display |
| Occlusion is computed per display each frame | A full-screen window costs the server one surface, not a stack |
| Off-screen layers are not rasterized | Scrolling content outside a clip does no work |
| Static content is cached as a texture | A translucent panel that has not changed costs nothing |

### 7.3 Atomic commits

A transaction groups changes so that intermediate states are never composited. The reference exposes a transaction object with begin/commit, a duration, a timing function, a completion block, and an actions-disabled flag — the last of which is the important one: it is how a caller says "apply this change without implicit animation".

Sankasi adopts the same semantics: **one commit, one coherent visual state**. Nothing else produces a correct multi-surface animation.

### 7.4 Hybrid composition

Per-window scenes are composited by the server; intra-window layer trees are composited by the client when the client is actively rendering, and by the server for idle surfaces (for example when the client process is suspended). The threshold is declared: a client may opt into full server-side composition for static windows and stop drawing entirely.

### 7.5 Offscreen rendering and previews

The same compositor path can render a scene into a texture without a display — used for window thumbnails in the overview, workspace previews, and export. The reference exposes this as an explicit frame protocol: begin a frame at a time, update bounds, add update rects, render, query the next frame time, end the frame. Sankasi uses the identical interface for thumbnails so that a preview cannot drift from the live surface.

### 7.6 Extended range

Composition happens in a linear extended range; each surface carries color-space tags and optional high-dynamic-range metadata, and tone mapping happens once, at the display boundary. A material applied in the extended range must produce the same perceptual result as the same material applied to standard content.

---

## 8. Frame pacing and display timing

The scheduler is the part of the system users feel and cannot name.

| Concept | Sankasi definition |
|---|---|
| Display link | Callback attached to a display, delivering timestamp, duration, and target presentation time |
| Frame-rate range | Minimum, maximum, and preferred rate, honored by the display where variable refresh exists |
| Latency budget | Frames of pipelining a client will tolerate; lower is more responsive, higher is smoother under load |
| Deadline | Target presentation time minus render time minus latency budget |
| Missed frame | A frame that missed its deadline; counted, attributed, and surfaced |
| Frame phase | The server's assignment of clients to a frame slot so that work spreads across displays |

Rules:

1. **Work backwards from presentation.** The server publishes the target time; a client that cannot finish by the deadline may drop, defer, or degrade — and the choice is recorded.
2. **Refresh rates are negotiated, not assumed.** A 120 Hz display, a variable-refresh display, and a 30 Hz external display are three pacing regimes; the range communicates the client's need and the server arbitrates.
3. **Latency is a declared trade.** Direct manipulation prefers low latency; video and animation prefer smoothness. Both are expressible through the same range and latency fields.
4. **Misses are visible.** Telemetry records attributed misses per client, and a sustained miss rate is a quality regression, not an anecdote.
5. **One clock.** Every timestamp in the system derives from the display clock; there is no second time base to drift.

---

## 9. The animation model

### 9.1 Values, not callbacks

An animation is a value describing how a property moves. Storing it, combining it, and interrupting it are all ordinary operations. The reference's new layer goes further: a transition is a *type*, fifteen of them, and an animation can be supplied by a caller through a protocol with a stated effect duration.

| Concept | Shape |
|---|---|
| Animation | Value: curve or spring, duration or parameters, delay, speed, repetition, autoreverse, fill |
| Transition | Type-level: opacity, move, scale, slide, push, blur-replace, identity, asymmetric, content, symbol, glass |
| Completion criteria | "logically complete" (target reached) versus "removed" (off the render tree) |
| Transaction | Atomic application of many animated changes |
| Implicit animation | Opt-in per context; off by default at the layer level and on at the view level |

### 9.2 Media timing

The reference's timing protocol has eight members: begin time, duration, speed, time offset, repeat count, repeat duration, autoreverses, and fill mode. Sankasi adopts the same eight and nothing else. They are the algebra of composition: a child's time is scaled and offset by its parent's, which is what makes a paused group, a reversed transition, and a staggered entrance all the same mechanism.

### 9.3 Curves and keyframes

Curves: linear, ease-in, ease-out, ease-in-ease-out, and default, plus arbitrary cubic Bézier. Keyframes support five calculation modes — linear, discrete, paced, cubic, and cubic-paced — with per-segment timing functions and a per-vertex tension/continuity/bias triple. That triple is a Catmull–Rom-style control: it is how a keyframe path becomes an arc instead of a polyline.

Sankasi adopts five modes and three shape knobs, and adds one rule the reference leaves implicit: **a paced segment must be paced against arc length, not parameter space**, or a long segment runs faster than a short one in the same animation.

### 9.4 Springs

The spring is the core of the motion system:

| Parameterization | Inputs | Used by |
|---|---|---|
| Perceptual | duration, bounce | Design tokens |
| Classic | response, damping ratio | Engineering defaults |
| Physical | mass, stiffness, damping | Simulation and handoff from physics |
| Outcome-first | settling duration, damping ratio | Motion that must end by a deadline |

Rules:

1. The solver exposes value at time, velocity at time, an incremental step, and settling time. The runtime uses the incremental form so that a frame-rate change does not change the motion.
2. Overdamping is a policy, not an accident: a spring may be allowed to cross the target and settle from the other side, and that choice is declared.
3. **Settling time is computed, not guessed.** An animation that must finish before a scene change reports the time it will take.
4. Bounce is bounded per token; a bouncing window is a bug, a bouncing notification is a decision.

### 9.5 Interruption and velocity handoff

This is where most desktops lose their fluidity. An animation begins, the user reverses direction, and a naive implementation restarts at zero velocity — the result is a visible hitch.

Sankasi's contract:

1. Every animatable property carries a presentation value **and** a presentation velocity.
2. Retargeting a property preserves velocity unless a token explicitly says otherwise.
3. Interactive springs are a separate named curve with a short response and high damping, used for anything that follows a pointer.
4. A commit that disables actions must also zero velocity; otherwise a fling after a snap produces a surprising glide.

### 9.6 Choreography

Two structures cover staged motion: **phases** (a small ordered set of states, each with its own animation and trigger) and **timelines** (nested tracks with keyframes over typed values). Sequences longer than three steps are authored as timelines so that timing is inspectable rather than emergent from delays.

---

## 10. The motion system

Motion in Sankasi is a token system, not a set of per-screen decisions.

| Family | Used for | Curve |
|---|---|---|
| Light | opacity, color, tint, blur radius | Curve or very low-bounce spring |
| Geometry | position, size, corner radius, layout | Spring |
| Emphasis | alerts, destructive confirmations | Slight overshoot, single bounce |
| Direct | anything tracking a pointer, scroll, drag | Interactive spring, no overshoot |
| Continuity | workspace switch, fullscreen, overview | Longer spring, shared velocity |

Rules:

1. **Two families cannot mix.** A property is either a light property or a geometry property; the runtime enforces it so that a fade never travels.
2. **Duration is a consequence.** For geometry, the token names response and damping; for light, it names a duration. Appendix B is the authoritative table.
3. **Choreography is shared.** A sheet and its parent window move on the same timeline so that the seam never separates.
4. **Nothing animates longer than the user is willing to wait.** Above the configured limit, the motion becomes a cross-fade.

---

## 11. Materials and depth

### 11.1 Semantic vocabulary

The reference's own trajectory — six appearance-based materials deprecated in favour of fourteen purpose-named ones — is the strongest available evidence that semantic naming is correct. Sankasi ships one vocabulary:

| Sankasi material | Purpose | Blur class |
|---|---|---|
| `chrome` | Window toolbar and titlebar area | Light |
| `rail` | Desktop rail backdrop | Medium |
| `sidebar` | Source lists and navigation columns | Medium |
| `menu` | Menus and contextual menus | Light |
| `popover` | Popovers and transient panels | Light |
| `sheet` | Sheets attached to a window | Light |
| `hud` | Floating controls over content | Heavy |
| `windowBackground` | Standard window body | None |
| `contentBackground` | Content region inside a window | None |
| `selection` | Selected row tint | None |
| `tooltip` | Tooltips | Light |
| `fullscreenOverlay` | Full-screen chrome and overlays | Medium |
| `glass` | Interactive floating glass objects | Medium |
| `under` | Surfaces beneath windows and pages | Heavy |

Two properties accompany every material: **blending** (behind-window or within-window) and **state** (follows active state, forced active, forced inactive).

### 11.2 Glass

A glass object is a semantic thing with a tint, a corner radius, an interactive flag, and membership in a group:

- **Tint** shifts the material's hue without changing its luminance behavior.
- **Interactive** enables pointer-adjacent response — a subtle scale and highlight that makes the object feel like an object.
- **Grouping** merges adjacent glass into one material region, so two buttons and a panel read as one lens rather than three.

Rules:

1. A group has one material region; nested groups flatten to the outer one.
2. Glass never applies to content the user must read at length; long-form text sits on `windowBackground` or `contentBackground`.
3. Interactive glass has a pressed state and a hover state driven by the same spring token.
4. Glass over moving video is allowed; glass over another glass surface is bounded to two levels, then flattened.

### 11.3 Geometry of depth

- **Corner curvature** is continuous by default for radii above the small-control threshold, and circular below it. The reference exposes exactly this choice as a two-value property on the layer; Sankasi makes it a rule rather than a per-view decision.
- **Shadows** are two-layer: a tight contact shadow and a wide ambient shadow, both from tokens. A shadow path is supplied for non-rectangular surfaces so the shadow does not read the alpha channel.
- **Edges** are a single 1-pixel inner highlight at the top of a raised surface; there are no bevels.

### 11.4 Cost

| Operation | Relative cost | Mitigation |
|---|---|---|
| Opaque composite | 1× | — |
| Blur | 8–20× per pixel | Downsample, cache, static path |
| Glass with tint | 10–25× | Grouping, depth cap |
| Extended-range tone map | 2× | Once, at display boundary |
| Shadow | 3–6× | Pre-rendered shadow texture, cached |

Materials declare their cost class, and the frame scheduler uses that class when deciding what to degrade under load.

---

## 12. Windows, workspaces, and management

### 12.1 A window is a record

The reference declares 113 properties on its window type. That is the honest size of the problem: geometry, appearance, behavior, lifecycle, tabbing, fullscreen, toolbar, and state restoration. Sankasi models a window as a **versioned attribute record** of comparable breadth, grouped into six sections — identity, geometry, appearance, behavior, lifecycle, and restoration — with defaults that produce a correct window from an empty record.

| Section | Examples |
|---|---|
| Identity | title, subtitle, represented object, document state |
| Geometry | frame, minimum and maximum size, anchor, screen, safe areas |
| Appearance | style mask, toolbar style, title visibility, background material, opacity |
| Behavior | collection behaviors, animation behavior, tabbing mode, movable by background |
| Lifecycle | visibility, key/main state, close policy, restoration identifier |
| Restoration | persisted frame, workspace, scroll position |

### 12.2 Collection behaviors

Sixteen options were observed as a bit set. Sankasi keeps the set but names it for the shell:

| Behavior | Effect |
|---|---|
| `allWorkspaces` | Present in every workspace |
| `moveToActiveWorkspace` | Follows the user when activated |
| `fullscreenPrimary` | Can become the full-screen window on its display |
| `fullscreenAuxiliary` | Can accompany a full-screen window |
| `fullscreenDisabled` | Cannot enter full-screen |
| `tilingAllowed` / `tilingDisallowed` | Participates in tiled layouts or opts out |
| `transient` | Not shown in the switcher or the overview |
| `stationary` | Does not move during workspace transitions |
| `ignoredByCycling` | Excluded from window cycling |
| `managedByShell` | Subject to shell placement |
| `primary` / `auxiliary` | Placement priority |
| `canJoinAllApplications` | Shared across application contexts |
| `participatesInCycle` | Included in the cycling order |
| `default` | Shell infers the rest |

### 12.3 Animation behaviors

Five behaviors are enough; inference covers the rest: `inferred`, `none`, `document`, `utility`, `alert`. Each maps to a motion token, and `none` is a legitimate choice for a window that must appear instantly.

### 12.4 Titlebar unification

Five toolbar styles were observed; Sankasi ships three (`expanded`, `unified`, `compact`) plus a transparent-titlebar flag and a title-visibility flag. The transparent flag is what allows content to read through the titlebar, and it is also the flag that makes material choice matter: a transparent titlebar over content requires `chrome`, not `windowBackground`.

### 12.5 Workspaces and overview

- Each display has its own workspace set; windows belong to a workspace unless they declare `allWorkspaces`.
- Switching is a continuous spatial transition, not a fade, and it preserves velocity across an interrupted switch.
- The overview renders live thumbnails through the offscreen path, so a thumbnail is the actual surface, not a screenshot.
- Full-screen windows occupy a dedicated workspace; entering and leaving are the same spring family as workspace switching.

---

## 13. Direct manipulation

Six recognizer classes were observed: click, press, pan, magnification, rotation, and the base class. Sankasi ships those six and one raw event stream.

Rules:

1. **One-to-one tracking.** A dragged object moves with the pointer at ratio 1.0 until a limit is met.
2. **Rubber-banding past limits.** Beyond a limit, movement continues at a decaying ratio so the user feels the edge instead of hitting a wall.
3. **Release carries velocity.** The spring that takes over starts from the release velocity, not from rest.
4. **Spring-loading.** Hovering over a target during a drag opens it after a dwell, and the dwell is a token.
5. **Cancellation restores.** An escaped drag returns to the origin on the same spring family as its start.
6. **Gesture and animation cannot both own a property.** While a pointer owns a property, animations on that property are suspended and their velocity is carried into the gesture.

---

## 14. Micro-motion

Small motion carries most of the perceived quality.

| Element | Behavior |
|---|---|
| Content transition | Numeric and label changes cross-fade with a slight vertical shift |
| Symbol transition | Glyph morphs (play → pause) rather than snapping |
| Focus ring | Fades in on focus, never flashes |
| Selection | Tint fades on the light curve; the selection bar moves on a spring |
| Disclosure | Rotation and height on one timeline |
| Progress | Indeterminate motion is paused under reduced motion and replaced by a static indicator |
| Notification arrival | Slide plus settle, with one bounded bounce |

Rules: micro-motion never exceeds the standard token; a glyph morph must not delay the underlying state change; and every micro-motion has a reduced-motion substitute.

---

## 15. Accessibility substitution

The engine, not the application, performs substitution.

| Setting | Effect |
|---|---|
| Reduce motion | Geometry springs become cross-fades; parallax and overshoot are removed; nothing is dropped |
| Reduce transparency | Every material resolves to its opaque approximation with identical luminance and contrast |
| Increase contrast | Material tint shifts; borders and focus rings thicken; text weight may increase |
| Reduce flash | Flashing transitions become dissolves |
| Prefer cross-fade | All transitions resolve to fades except those conveying spatial direction |

Rules:

1. Substitution happens at token resolution, so a component cannot opt out.
2. Contrast is verified against the *actual* material output, including blur over varied content, in both appearances.
3. A material must remain legible over the strongest content it is allowed to cover; the verification harness composites a worst-case plate.

---

## 16. System architecture

Rust core, thin platform backends, one compositor process.

```
                ┌──────────────── Fluid Core (Rust) ───────────────┐
   clients ────►│ scene · surfaces · properties · transactions     │
                └───┬──────────┬──────────┬──────────┬─────────────┘
                    │          │          │          │
              Fluid     Fluid     Fluid      Fluid
              Frame     Motion    Material   Surface
                    │          │          │          │
                ┌───▼──────────▼──────────▼──────────▼───┐
                │        backend interface (traits)      │
                └───┬────────────┬──────────────┬────────┘
                    │            │              │
                 platform A   platform B    software
```

| Component | Responsibility |
|---|---|
| **Fluid Core** | Scene graph, property ownership, transaction semantics, lifecycle |
| **Fluid Frame** | Display links, prediction, deadlines, frame-rate ranges, miss accounting |
| **Fluid Motion** | Spring solver, timelines, retargeting, velocity handoff, token resolution |
| **Fluid Material** | Material descriptions, grouping, shader parameter generation, cost classes |
| **Fluid Surface** | Handle model, shared-memory pool, damage, cross-process capability rules |
| **Surface Server** | The compositor process: assembly, occlusion, display submission |
| **Backends** | GPU and software implementations of composition and materials |
| **Tooling** | Motion recorder, frame inspector, material verifier, scene debugger |

Threading: one compositor thread per display, one render thread per client scene, and an optional server-side motion thread for surfaces whose client is suspended. IPC is a bounded message channel plus shared-memory surface buffers; no image data crosses the message channel.

---

## 17. Implementation plan

| Crate / module | Contents | Depends on |
|---|---|---|
| `fluid-core` | Scene, layer, property, transaction | — |
| `fluid-frame` | Display link, prediction, ranges, accounting | core |
| `fluid-motion` | Spring solver, curve evaluation, timeline, retarget | core |
| `fluid-material` | Token table, grouping, shader parameter generation | core |
| `fluid-surface` | Handles, pools, damage, capability rules | core |
| `fluid-server` | Compositor daemon, DISPLAY protocol | all above |
| `fluid-backend-gpu` | GPU composition and materials | surface, material |
| `fluid-backend-soft` | Reference software renderer | surface, material |
| `fluid-tools` | Recorder, inspector, verifier | server |
| `fluid-shell-adapter` | Shell integration for Sankasi OS and host platforms | server |

The software backend is not a fallback of last resort; it is the **reference implementation** that every GPU path is pixel-diffed against. That is how material parity is kept honest across backends.

---

## 18. Aurora Fluid

- Motion is the product's voice: calm, physical, never bouncy in chrome and never linear in geometry.
- Materials are consistent by construction; a surface's material is a token, and tokens are visible in the inspector.
- The **frame inspector** renders a frame as a stacked timeline: client work, server composition, presentation, and any misses, attributed.
- The **motion recorder** shows a property's presentation value and velocity over time, with retarget points marked — so "it feels wrong" becomes a curve with an event on it.
- Depth is drawn with the two-layer shadow and a single edge highlight; no decorative gradients on functional surfaces.
- Under reduced motion, the inspector labels every substituted token so the substitution is auditable.

---

## 19. Performance engineering

| Operation | Budget |
|---|---|
| 4K composition, 20 opaque surfaces | 2 ms GPU |
| 4K composition, 8 glass surfaces | 3 ms GPU |
| Single blur, half-resolution downsample | 0.4 ms |
| Damage recompute, 200 surfaces | 0.3 ms |
| Hit test, 500 surfaces | 0.5 ms |
| Frame scheduling decision | 50 µs |
| Surface creation (shared pool hit) | 200 µs |
| Spring step per property per frame | 200 ns |

Rules: the frame budget is derived from the display rate, not hard-coded; a material's cost class participates in degradation; sustained misses are a build failure; and blur depth is capped at two regardless of available GPU time.

---

## 20. Reliability and failure modes

| Failure | Behavior |
|---|---|
| GPU hang | Server detects stall, drops to software composition, records the event, attempts recovery once |
| Compositor crash | Server restarts; window manager replays scenes; surfaces recreated; no session loss |
| Client surface loss | Client is notified with a generation counter; stale handles are rejected, never composited |
| Out of surface memory | Oldest off-screen surfaces are reclaimed; visible surfaces are never reclaimed |
| Missed deadline | Frame degrades in a declared order: drop shadow, then blur, then animation |
| Display change | Frame-rate range renegotiated; motion continues at the same physical speed |
| Thermal pressure | Material class is reduced; the change is recorded and shown in diagnostics |

---

## 21. Security and privacy

1. **No readback by default.** A surface handle grants composition rights only; reading another client's pixels requires an explicit capture permission.
2. **Capture exclusion.** A surface may be marked excluded; it is composited but never captured, never included in thumbnails, and never available to screen recording.
3. **Secure input.** When a secure field is focused, the server disables capture of that surface and the shell indicates it.
4. **Privileged server, unprivileged clients.** The compositor holds display access; clients never do.
5. **No content logging.** The server logs geometry and timing, never pixel content or text.
6. **Thumbnails obey exclusion.** An excluded surface renders as a placeholder in the overview, which is itself a privacy signal.

---

## 22. Platform integration

| Host | Approach |
|---|---|
| Sankasi OS | Fluid is the compositor; the shell and all components are standard clients |
| Host desktop A | Fluid used for the product's own surfaces inside the host's window model; materials approximated with public host APIs only |
| Host desktop B | Same, with composition delegated to the host's compositor where its model allows |
| Software-only | Full function at reduced quality; materials resolve to their opaque approximations |

Rule: on any host, Fluid uses only public, documented interfaces, and never hooks or injects into the host's compositor.

---

## 23. Roadmap and risk

| Phase | Duration | Deliverable |
|---|---|---|
| 1 | 3 months | Scene model, surface server, damage, single display, software backend |
| 2 | 3 months | Display links, deadline scheduling, frame-rate ranges, miss accounting |
| 3 | 3 months | Motion runtime: springs, curves, transactions, retargeting |
| 4 | 3 months | Materials, grouping, glass, GPU backend parity |
| 5 | 3 months | Windows, workspaces, overview, offscreen previews |
| 6 | 3 months | Accessibility substitution, security flags, telemetry, tools |
| 7 | ongoing | Backend parity, motion polish, performance |

Risks: compositor centralization (restart and replay), material cost (tokens, caps, degradation), motion inconsistency (recorded conformance clips), backend divergence (software reference and pixel diff).

---

## 24. Fidelity checklist

- [ ] An interrupted animation shows no velocity discontinuity (recorded, asserted).
- [ ] A transaction never composites an intermediate state.
- [ ] Occluded surfaces perform zero rasterization work.
- [ ] Every motion token has an accessibility substitution and every substitution is exercised in CI.
- [ ] Every material renders legibly over the worst-case plate in both appearances.
- [ ] Adjacent glass surfaces in a group produce one merged region.
- [ ] Blur depth is capped at two and enforced by the engine.
- [ ] Drag release velocity equals the pre-release pointer velocity within tolerance.
- [ ] A missing target timestamp causes a deferred frame, never a torn one.
- [ ] A compositor restart preserves the window list and re-creates surfaces.
- [ ] An excluded surface is absent from capture, thumbnails, and recording.
- [ ] Software and GPU backends agree on every material within a stated delta.
- [ ] Corner curvature follows the radius threshold rule everywhere.
- [ ] A stale surface handle is rejected rather than composited.

---

## 25. Legal gates

- **Interface artifacts only.** Public headers, public API modules, exported symbol inventories, process composition, and linker metadata were examined. The compositor implementation is served from the platform's shared library cache and was not read, disassembled, or decompiled.
- **No vendor expression.** No third-party class name, API identifier, material name, transition name, curve constant, header comment, or visual asset appears in this document or in Fluid's design. Counts and shapes are restated in Sankasi terms.
- **No copied parameters.** Motion values in Appendix B were tuned against Sankasi's own recorded reference clips; no third-party timing table was transcribed.
- **No assets.** Icons, symbols, sounds, fonts, and screen recordings are Sankasi-authored or licensed.
- **Patent caution.** Springs, blur compositing, and layer-based compositing are long-published techniques. Every technique used to meet a *specific* published claim must be reviewed by counsel before implementation; the design prefers the generic formulation where a proprietary variant exists.
- **Platform terms.** On non-Sankasi hosts, Fluid uses only public APIs and respects each platform's distribution and accessibility requirements.

---

## Appendix A — Measured inventory

| Artifact class | Count |
|---|---|
| Public headers, UI framework | 305 |
| Public headers, graphics framework | 60 |
| Public API module, UI | 1.99 MB |
| Public API module, UI core | 1.49 MB |
| Public types, UI module | 556 |
| Window properties | 113 |
| Layer properties | 58 |
| Animation base properties | 34 |
| Layer classes | 13 |
| Animation classes | 5 |
| Named timing functions | 5 |
| Keyframe calculation modes | 5 |
| Media-timing members | 8 |
| Spring physical parameters | 6 |
| Spring public parameterizations | 4 |
| Spring solver operations | 6 |
| Spring presets | 3 |
| Named transition types | 15 |
| Legacy transition constants | 8 |
| Active semantic materials | 14 |
| Deprecated appearance materials | 6 |
| Blending modes | 2 |
| Material states | 3 |
| Glass members / container members | 5 / 2 |
| Window collection behaviors | 16 |
| Window animation behaviors | 5 |
| Style masks | 13 |
| Toolbar styles | 5 |
| Redraw policies | 6 |
| Gesture recognizer classes | 6 |
| Presentation options | 16 |
| Frame-rate range fields | 3 |
| Compositor launcher dependencies | 2 |
| Shell processes observed | 8 |

---

## Appendix B — Motion tokens

| Token | Family | Parameters | Usage | Reduced-motion substitute |
|---|---|---|---|---|
| `instant` | Light | 80 ms, standard | Press feedback, menu close, state snap (look-and-feel section 9; BL3479) | Same |
| `tracking` | Direct | 0 | Pointer tracking, drag, resize: never animated (BL3479) | Same |
| `light.fade` | Light | 120 ms, ease-out | Opacity, tint | Same |
| `light.settle` | Light | 200 ms, ease-in-out | Color and blur | Same |
| `geometry.standard` | Geometry | response 0.35, damping 0.86 | Layout, size, position | Cross-fade |
| `geometry.quick` | Geometry | response 0.25, damping 0.88 | Small movement, reselect | Cross-fade |
| `geometry.emphasis` | Geometry | response 0.42, bounce 0.18 | Sheet, alert, modal | Cross-fade |
| `geometry.overview` | Geometry | response 0.55, damping 0.92 | Workspace switch, overview | Cross-fade |
| `direct.track` | Direct | response 0.15, damping 0.86 | Pointer-following, drag release | Follow at 1:1, no settle |
| `direct.rubber` | Direct | ratio decay past limit | Edge resistance | Clamp at limit |
| `spring.load` | Direct | response 0.2 | Hover-to-open during drag | Timer, no motion |
| `micro.symbol` | Light | 150 ms | Glyph morph | Instant swap |

Rules: geometry tokens are specified by response and damping; light tokens by duration; `direct.*` tokens never overshoot; no token exceeds the user-configured maximum duration without degrading to a fade.

---

## Appendix C — Material specification

| Material | Blur class | Blending | Default state | Cost class |
|---|---|---|---|---|
| `chrome` | Light | Behind window | Follows active | 2 |
| `rail` | Medium | Behind window | Active | 3 |
| `sidebar` | Medium | Within window | Follows active | 3 |
| `menu` | Light | Behind window | Active | 2 |
| `popover` | Light | Behind window | Active | 2 |
| `sheet` | Light | Within window | Follows active | 2 |
| `hud` | Heavy | Behind window | Active | 4 |
| `windowBackground` | None | - | - | 1 |
| `contentBackground` | None | - | - | 1 |
| `selection` | None | Within window | Follows active | 1 |
| `tooltip` | Light | Behind window | Active | 2 |
| `fullscreenOverlay` | Medium | Behind window | Active | 3 |
| `glass` | Medium | Behind window | Active | 4 |
| `under` | Heavy | Behind window | Inactive | 4 |

### C.2 Glass parameters (docs/design/depth-text-glass-rev1.md sections 1.1, 2.1 and 4.2, edges from depth-text-glass.md section 3.1)

The numbers each glass material is drawn with, as `design/tokens.json` `material.<name>` carries them and the compositor reads them. `sk-material-verify` compares this table with the tokens and fails on any drift. Edge is the uniform 1 px `edge_definition` alpha (a dash: none).

| Material | Blur (px) | Saturation | Tint dark | Tint light | Noise dark | Noise light | Edge dark | Edge light |
|---|---|---|---|---|---|---|---|---|
| `chrome` | 48 | 1.6 | 0.208 | 0.32 | 0.012 | 0.010 | 0.10 | 0.14 |
| `popover` | 48 | 1.8 | 0.25 | 0.3 | 0.014 | 0.012 | 0.10 | 0.14 |
| `launcher` | 52 | 1.8 | 0.2 | 0.26 | 0.016 | 0.016 | 0.10 | 0.14 |
| `hud` | 24 | 0.8 | 0.78 | 0.82 | 0.010 | 0.008 | — | — |
| `notification` | 52 | 1.8 | 0.25 | 0.28 | 0.014 | 0.012 | 0.10 | 0.14 |
| `bar` | 48 | 1.8 | 0.16 | 0.28 | 0.010 | 0.008 | — | — |
| `switcher` | 52 | 1.6 | 0.40 | 0.40 | 0.016 | 0.014 | 0.10 | 0.14 |

Blur and Saturation are the light look's; the dark look's, and every other glass material, are in docs/design/depth-text-glass.md section 4.5 (current values, checked against the tokens). The tints follow BL9003 (dark bar and chrome 0.208), BL9024, BL9019 and BL9059 (dark popover 0.30, notification 0.28) and BL9151 (bright glass: dark popover and notification 0.25, launcher 0.20, bar 0.16, saturation 1.8 light / 2.0 dark). (`bar` is the window title bar. `chrome` has the token but draws no inner edge: its bottom hairline already exists.)

Rules: cost class 4 requires the surface to declare itself as a material consumer at creation; a display under thermal pressure degrades class 4 to class 3, then to opaque; the opaque approximation for each token is a single authored color pair, not a computed average.

---

## Appendix D — Telemetry events

| Event | Payload | Consumers |
|---|---|---|
| FramePresented | display, target time, actual time, latency | Frame inspector |
| FrameMissed | display, client, deadline, cause | CI, inspector |
| SurfaceCreated / Lost | handle, generation, size | Shell diagnostics |
| MaterialDegraded | surface, from class, to class, reason | Inspector, diagnostics |
| MotionRetargeted | property, old velocity, new velocity | Motion recorder |
| AccessibilitySubstituted | token, setting, substitute | Audit |
| CompositorRestarted | reason, restored surfaces | Diagnostics, audit |
| CaptureBlocked | surface, requester, reason | Security audit |
