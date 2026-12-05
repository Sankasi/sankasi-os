# Sheaf transition protocol (`sankasi_transition_v1`)

Status: design for BL1778. Engineering, not visuals: it moves no pixel of the sheaf (docs/design/desktop-sheaf.md sections 3 to 5 stay
the specification of what is drawn). It decides who computes the frames of an unfurl or a gather.

## 1. The problem

desktop-sheaf.md section 11 budgets an unfurl at under 3 ms of main-thread work "after the layout pass", with "Interpolation:
compositor" and "Desktop relayout: twice per transition, start and end, never per frame". Today `apps/desktop` repaints the whole
layer surface and commits it on every animation frame (about 20 frames for a 12-card unfurl). Its work is bounded, but it is
per-frame client work, and it stops when the client is busy: a stalled desktop client stutters the arc.

The cure is the one `sankasi_motion_v1` (CG10) already applies to surface enter and exit: the client declares the motion once and the
compositor plays it on its own clock.

## 2. Model

* The desktop client keeps the layer surface it has today (icons, tablet). Each **card** of an arc becomes a `wl_subsurface` of it,
  with its own buffer: the 78 x 98 card at the output scale, painted once by the client (the BL1558 painter) and never repainted for
  the motion.
* The client creates one `sankasi_transition_v1` object per sheaf transition and hands the compositor, once: which direction
  (unfurl or gather), the **start** and **end** pose of every card, and the token that names the curve, the duration and the stagger.
* The compositor samples the sheaf motion tokens (`sankasi_motion::sheaf`: `card_progress`, `card_opacity`, the stagger and cap)
  at the frame's presentation time, positions every card subsurface, and sends `done` when the last card has landed.
* The client commits exactly twice per transition: **start** (the declaration, with the card buffers attached) and **end** (the
  resting arc, or the gathered tablet, after `done`). Nothing is committed in between.

A pose is the same triple `apps/desktop` draws today: card centre in layer-surface points, rotation in degrees clockwise from up (the
arc angle), scale. Opacity is not sent: it follows from the token (the first 45 percent of a card's own duration, section 5.4).

## 3. The protocol

`compositor/protocols/sankasi-transition-v1.xml` (the same file in `crates/sankasi-toolkit/protocols`, a test keeps them equal, as for
`sankasi-motion-v1.xml`).

```xml
<?xml version="1.0" encoding="UTF-8"?>
<protocol name="sankasi_transition_v1">
  <copyright>
    Copyright Sankasi. The desktop sheaf's cards move on the compositor's clock: the client declares a transition once, with
    the start and end pose of every card, and commits again only when it has finished. A client that is busy, stalled or gone
    never stutters the motion.
  </copyright>

  <interface name="sankasi_transition_manager_v1" version="1">
    <description summary="create sheaf transitions">
      A global of the Sankasi compositor. A client creates one sankasi_transition_v1 per unfurl or gather of a sheaf.
    </description>
    <request name="destroy" type="destructor"/>
    <request name="create_transition">
      <arg name="id" type="new_id" interface="sankasi_transition_v1"/>
      <arg name="parent" type="object" interface="wl_surface" summary="the desktop layer surface the cards are subsurfaces of"/>
      <arg name="direction" type="uint" enum="sankasi_transition_v1.direction"/>
      <arg name="token" type="string" summary="the motion token of the sheaf phase: sheaf.unfurl or sheaf.gather"/>
      <arg name="card_count" type="uint" summary="1..=12 (the visible-card cap of desktop-sheaf.md 4.4)"/>
    </request>
    <enum name="error">
      <entry name="bad_token" value="0" summary="the token is not a sheaf phase"/>
      <entry name="bad_count" value="1" summary="card_count is 0 or above 12"/>
    </enum>
  </interface>

  <interface name="sankasi_transition_v1" version="1">
    <description summary="one running sheaf transition">
      Declare the cards, then commit the parent surface once. The compositor plays the transition from that commit's
      presentation time, positions each card's subsurface itself, and sends done after the last card has landed. Input goes
      to the cards where they are drawn at that instant.
    </description>
    <enum name="direction">
      <entry name="unfurl" value="0"/>
      <entry name="gather" value="1"/>
    </enum>
    <enum name="error">
      <entry name="not_all_cards" value="0" summary="committed before every card was declared"/>
      <entry name="bad_card" value="1" summary="index out of range or declared twice"/>
      <entry name="bad_subsurface" value="2" summary="the surface is not a subsurface of the parent"/>
    </enum>
    <request name="destroy" type="destructor">
      <description summary="end the transition">
        Before done this cancels it: the cards stay where they are and the client takes over (it commits the state it wants).
      </description>
    </request>
    <request name="set_card">
      <description summary="declare one card">
        The subsurface carries the card's buffer (attached by the client with the commit that starts the transition). The
        poses are in the parent surface's coordinates, in points; the angle is the arc angle, degrees clockwise from up.
      </description>
      <arg name="index" type="uint" summary="0 is the top sheet"/>
      <arg name="surface" type="object" interface="wl_surface"/>
      <arg name="from_x" type="fixed"/>
      <arg name="from_y" type="fixed"/>
      <arg name="from_scale" type="fixed"/>
      <arg name="to_x" type="fixed"/>
      <arg name="to_y" type="fixed"/>
      <arg name="to_scale" type="fixed"/>
      <arg name="angle" type="fixed"/>
    </request>
    <request name="retarget">
      <description summary="change where the cards are going">
        The user changed their mind mid-transition (a gather during an unfurl). The cards continue from the poses they have now,
        with their velocity, towards the new end poses and the new direction; there is no jump. The client commits once with
        it; done follows the new run.
      </description>
      <arg name="direction" type="uint" enum="direction"/>
      <arg name="token" type="string"/>
    </request>
    <event name="started">
      <description summary="the compositor is playing">
        Sent after the commit that starts the run. time is the presentation time (milliseconds, the compositor's clock) the
        motion's t = 0 was fixed at.
      </description>
      <arg name="time" type="uint"/>
    </event>
    <event name="done">
      <description summary="every card has landed">
        The cards sit at their end poses. The client now commits the resting state and destroys the object.
      </description>
    </event>
    <event name="cancelled">
      <description summary="the transition was replaced or dropped">
        Another transition of the same sheaf took over (one sheaf at a time, desktop-sheaf.md 8.3), or the output went away.
      </description>
    </event>
  </interface>
</protocol>
```

## 4. Lifecycle

```
client                                         compositor
------                                         ----------
create_transition(parent, dir, token, n)  -->  validates token (sheaf.unfurl | sheaf.gather) and n
set_card(i, surface, from, to, angle) x n -->  checks each surface is a subsurface of parent
wl_surface.commit(parent)                 -->  START: fixes t = 0 at the commit's presentation time
                                          <--  started(time)
   (no client commits, no frame callbacks needed)
                                               every output frame: for each card i
                                                 p = sankasi_motion::sheaf::card_progress(dir, i, n, t)
                                                 pose = lerp(from, to, p); opacity = card_opacity(dir, i, n, t)
                                                 wl_subsurface.set_position / scale; damage only the card
                                          <--  done      (t >= total_ms(dir, n))
wl_surface.commit(parent)                 -->  END: the resting arc / tablet, cards unmapped or kept as the arc
destroy
```

States: `declaring` (between create and the start commit), `running`, `done`, `cancelled`. Rules:

1. A commit that arrives before every card of `card_count` is declared is a protocol error `not_all_cards`.
2. While `running`, a client commit of the parent is allowed and does not move the cards (the motion owns their position) but it is
   counted: the commit-count test below fails on it.
3. `retarget` while `running` re-fixes t = 0 at its commit and starts each card from its current pose with its current velocity
   (the same continuity rule as the motion crate's retarget, fluid.md 9.5); the cards that have not started their stagger delay
   start from their stack position.
4. **One sheaf at a time.** Creating a transition for a second sheaf while the first runs cancels it (`cancelled`) after the
   second starts: gather of the first and unfurl of the second run together, as in section 8.3.
5. If the client disconnects while `running` the compositor finishes the motion (it owns the buffers) and then unmaps the cards.
6. If the output goes away the transition is cancelled.

## 5. Input

Each card is a subsurface with an input region equal to its rectangle, so while it moves the pointer already lands on the card
under it at that instant, which is what `SheafHit::hit` computes from the interpolated frames. The tablet is part of the parent and
contracts on the same transition. It is not a numbered card (the cap of 12 would make it a 13th), so the client declares it with
`set_tablet(surface, x, y)` (BL2045): a subsurface holding the tablet at rest, centred at (x, y), left out of the base picture.
The compositor scales it 1.00 to 0.55 and fades it 1.00 to 0.30 on the transition curve (`sheaf::tablet_unfurled_fraction`,
`sheaf::tablet_pose`), under the cards, and a retarget carries it on from where it is. At rest the cards are ordinary subsurfaces at their final poses and the client's hit grid is
authoritative.

## 6. Reduced motion and the clock

The compositor owns Reduce motion: the cards are placed at their end poses at once and cross-fade in over the token's
`reduced_fade_ms` (140 ms), the tablet does not contract (desktop-sheaf.md 5.5). The client does nothing different. All
curves, durations, stagger and caps come from `crates/motion/data/motion.json` (`sheaf.*`); the protocol carries only the token's
name, so a motion-data change needs no protocol change.

## 7. When the compositor does not support it

The client binds `sankasi_transition_manager_v1` optionally. Without the global (an older compositor, another compositor) the
desktop falls back to what it does today: it repaints and commits every animation frame, from the same pose functions
(`SheafHit::card_frame`). The sheaf is correct in both paths; only the commit count differs. The client logs the fallback once.
A `protocol` error from a running transition is handled the same way: the client takes the cards back (`destroy`), commits the
state it wants and continues on the fallback path for that sheaf.

## 8. Test plan

1. **Protocol file**: parses; the two copies are byte-equal; interface and enum names are the ones the client and the compositor use.
2. **Compositor, headless, positions**: a 12-card unfurl declared through the protocol; sample the output at frames 0, 4, 8, 12,
   16 and the end: every card's subsurface position, scale and opacity equal `sankasi_motion::sheaf` frames at the same t
   within 0.5 px (the same sequence `SheafHit::card_frame` gives).
3. **Compositor, commit count** (the BL1778 row): a counting client; during an unfurl of 12 cards the client's commits of the
   desktop surface == 2 (start, end); with the fallback path forced it equals the frame count, which shows the test measures
   something.
4. **Gather and interruption**: gather during an unfurl retargets without a position jump (|delta| per frame under one card height)
   and ends at the tablet; two sheaves: the first is `cancelled`.
5. **Reduced motion**: end poses at the first frame, opacity cross-fades over 140 ms, no travel.
6. **Stalled client**: the client stops responding after the start commit; the cards still arrive and `done` is sent.
7. **Client death**: killing the client mid-transition leaves no mapped card subsurface after the motion ends.
8. **Errors**: bad token, count 0 and 13, a commit before all cards, a card declared twice, a non-subsurface: each is the declared
   protocol error and the compositor survives.
9. **Fallback**: the desktop client against a compositor without the global: the arc still unfurls and its end state matches.
10. **Budget**: with the protocol the main-thread time of the start commit is under 3 ms (thread CPU time, as BL1654), index
    rebuild count 1, relayout count 2.

## 9. Order of work

1. This document.
2. The compositor side: the XML, the generated bindings, the manager and transition objects, the sampler on the motion crate,
   subsurface positioning, counters for client commits; tests 1, 2, 4 to 8.
3. The desktop client: card subsurfaces, one commit at start and end, `retarget`, the fallback; tests 9 and 10.
4. The commit-count test (3) in `apps/desktop/tests`, against the real compositor and the real client.
