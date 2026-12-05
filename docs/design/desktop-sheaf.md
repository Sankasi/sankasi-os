# Sankasi Desktop Sheaf — Design Reference

**How a folder presented as one desktop item opens, and why it opens the way it does**

| | |
|---|---|
| Product | Sankasi OS 1.0 |
| Surface | Desktop plane, gathered folders, radial expansion |
| Status | Design reference |
| Component | Facet (rendering), Aurora Glass (material and motion), Orbit (frame pacing) |
| Companion | `sankasi-desktop-design-guide.md`, `sankasi-file-browser-design.md` |

---

## 1. Role

A **sheaf** is a folder presented on the desktop as one item instead of as its contents.

The word is chosen for what the thing is: several sheets held together, readable as one
until you separate them. "Tile" names the alternative — one item, one place — and reusing it
here would name nothing.

Four commitments define it:

1. **A sheaf occupies exactly one desktop tile.** It is not a new layer, not a popover, not
   a window. Grid layout, drag placement and snap-to-grid are unchanged.
2. **A sheaf is a presentation of a folder, not a merge of unrelated items.** Only a
   container can be gathered. A file cannot.
3. **Opening a sheaf is a *separation*, not a *navigation*.** The contents originate at the
   tile and settle around it. Nothing is fetched to draw them that was not already known.
4. **A sheaf is a small surface.** It presents a handful of items. A folder of two hundred
   is not a fan; it is a count and a way into a window.

Point 4 is the one that shapes the rest of this document.

---

## 2. Why gather a folder at all

The desktop is a drop target that happens to be visible all the time. Its users are not
organising; they are *putting things down*.

The failure of the tiled desktop is arithmetic. Six folders with twelve items each is
seventy-eight tiles, and the user's ability to find anything has already gone. The failure
of the alternative — put every folder's contents in a window and keep the desktop empty — is
that the user's two most-used folders stop being one click away.

A sheaf is the resolution: **the folder keeps its place, and its contents stop costing
desk space.**

The design rule that follows:

> **A sheaf is a *reading* surface, not a *working* surface.** If the user is going to do
> something to more than a couple of items, the correct surface is a browser window, and the
> sheaf's job is to get them there in one gesture.

Everything below — the twelve-item cap, the absence of a scrollbar, the absence of in-place
renaming — comes from that rule.

---

## 3. The gathered state

Gathered, a sheaf is a **tablet** inset two points inside its tile.

```
        +---------------------+
        |   .-------------.   |
        |  /  .---------.  \\ |   <- up to three backing edges,
        | /  /  ______  \\  \\|      each offset 3pt, at 0.90 / 0.80 / 0.70
        ||  | |      |  |  ||      of the item's dominant tone
        ||  | | face |  |  ||
        | \\  \\  ------  /  /|
        |   \\  '-------'  /  |
        |    '-----------'    |
        |              [ 12 ] |   <- count chip, bottom-right
        +---------------------+
              Downloads            <- the tile's normal label
```

| Element | Specification |
|---|---|
| Tablet | squircle, 12pt corner, inset 2pt from the tile |
| Backing edges | 3 maximum, 3pt offset each, 0.90 / 0.80 / 0.70 alpha |
| Face | the thumbnail of the sheaf's *representative item* |
| Face mask | one monochrome coverage mask, tinted at draw time |
| Count chip | 18 × 18, 6pt corner, monochrome template, bottom-right, 2pt inset |
| Label | the desktop's ordinary tile label, unchanged |
| Badge | none — the count chip carries the same information without a second mark |

### 3.1 The face is a mask, not a picture

The tablet's face is clipped by **a single-channel coverage mask**, and the fill is applied
under it. One mask therefore serves the light, dark and tinted appearances, and no
appearance ships its own artwork.

The reason is not economy for its own sake. A sheaf's face is a *shape* — a rounded plate
with a stacked edge — and shapes are the one thing a tinted template reproduces exactly at
every scale. A bitmap would need a variant per appearance, and the three variants would
drift.

### 3.2 The representative item

The face shows **the first item of the arc** — whatever the desktop's sort key places first.
The tablet therefore never disagrees with the fan, and changing the sort changes what the
folder looks like while it is still gathered.

**Rejected alternative:** show a four-cell mosaic of the first four items. It reads better at
a glance and it lies — a mosaic of a folder sorted by date looks identical to a mosaic of a
folder sorted by name, and a user who has just changed the sort sees no change.

### 3.3 States the tablet can carry

| State | Face | Chip |
|---|---|---|
| Normal | representative thumbnail | item count |
| Empty | empty-state glyph | `0` |
| Stale — the folder is on an unreachable provider | last known thumbnail, desaturated 40% | item count, with a stale mark |
| Unreadable — permission refused | blocked glyph | `!` |

---

## 4. The unfurled state

An unfurled sheaf is a **radial arc of cards**, centred on the tile.

```
                          [ card ]
                        /
                   [ card ]
                 /
            [ card ]
          /
    [ card ]
      \
       +---------+
       | tablet  |          <- contracted, still present, still the collapse target
       +---------+

    the arc opens away from the nearest desktop edge
```

### 4.1 A card

| Element | Specification |
|---|---|
| Size | 78 × 98 at scale 1.0 |
| Corner | 12pt |
| Thumbnail | 64 × 64, centred horizontally, 8pt from the card's top |
| Filename | one line, 11pt, middle-truncated, 6pt from the thumbnail |
| Border | 1pt hairline; 0.08 white in dark appearance, 0.06 black in light |
| Shadow | 0 → 18pt blur, 0.22 alpha, 6pt downward offset |
| Hover | +6pt along the card's outward normal; shadow to 26pt / 0.28 over 120ms |

**The filename lives on the card, not beside it.** This is the single largest difference
between a Sankasi sheaf and the obvious construction, and it is deliberate: a card is a thing
a user can grab, and a thing a user can grab carries its own name. A label floating at a
distance from its item is two objects to aim at and one of them is not a target.

The consequence is accepted: a card is 78pt wide, so a long filename truncates. The full
name is in the tooltip, in the accessibility label, and in the browser window one click
away.

### 4.2 The arc

The arc is defined by four values.

| Value | Specification |
|---|---|
| Anchor | the tile's centre |
| Radius | `2.6 ×` the desktop tile pitch |
| Sweep | 96° |
| Bisector | the direction from the tile to the desktop's free space |

**The bisector is computed, not fixed.** Take the vector from the tile to the nearest open
region of the desktop, snap it to one of eight compass directions, and centre the sweep on
it.

Three cases:

- **A tile near an edge** gets an arc that opens inward. A tile in the bottom-right corner
  fans up and to the left.
- **A tile in open space** fans in the default direction, which is up and outward.
- **A tile where every direction is constrained** — a small display, a crowded desktop
  — keeps the bisector and shrinks the radius until the outermost card clears the desktop
  bounds by 24pt.

**Radius yields; sweep does not.** A narrowed fan is still a readable fan; a fan cut off at
the screen edge is a fan with missing items.

**Rejected alternative:** a fixed direction for every tile. It is one line of code and it
fails in the corner of the screen, which is where a desktop's most-used folder lives.

### 4.3 Angular distribution

Index *i* of *n* places the card at

```
angle(i) = bisector − sweep/2 + sweep × (i / (n−1))^0.88
```

| Property | Value |
|---|---|
| Exponent | 0.88 |
| Effect | the inner end spreads, the outer end compresses |
| Scale ramp | 1.00 at *i* = 0 → 0.86 at *i* = *n* − 1 |
| Rotation | each card turns so its local up-axis points along the radius |

The exponent is below one on purpose. Even spacing produces a fan that reads as a dial; a
compressed outer end reads as a **taper**, and a taper is what tells the eye where the
sequence finishes.

The rotation is what makes the arc legible as one object: cards are perpendicular to the
radius, so the fan looks like pages of a book held by one corner.

### 4.4 The twelve-item cap

| Item count | Expanded |
|---|---|
| `2 – 12` | all items, one card each |
| `13 +` | 11 cards, plus a twelfth **overflow card** |

The overflow card carries the remainder:

```
+----------+
|          |
|   +161   |
|          |
|  more    |
+----------+
```

Clicking it opens the folder in a browser window.

**Rejected alternative:** expand every item. A folder with a hundred and seventy-two items
produces an arc two and a half thousand points long. The cap is not a limitation of the
animation; it is the point at which the surface stops being a reading surface.

---

## 5. The motion

### 5.1 Timings

| Transition | Duration | Easing | Stagger | Stagger cap |
|---|---:|---|---:|---:|
| Unfurl | 260ms | `cubic-bezier(0.22, 1.00, 0.30, 1.00)` | 7ms | 70ms |
| Gather | 190ms | `cubic-bezier(0.22, 1.00, 0.30, 1.00)` | 5ms | 50ms |

The curve decelerates and never overshoots. A sheaf is paper: pages settle, they do not
bounce. Overshoot would also make the outermost card briefly leave the arc, which the
crowded-desktop case cannot afford.

**Gathering is faster than unfurling.** Putting something away should cost the user less
time than taking it out; the asymmetry is the same one a door has between opening and
closing.

### 5.2 Cards are dealt from the stack

Card *i* does not animate from the tile's centre. It animates **from the *i*-th backing edge
of the gathered tablet.**

The effect is that the tablet deals itself out: the top sheet slides away, then the next,
and the tablet's own stack thins as the arc fills. Gathering reverses it, and the stack
re-forms.

This costs nothing — the backing edges are positioned anyway — and it removes the one
awkward frame in every radial animation, in which *n* cards are momentarily coincident at
one point and read as a single flash.

### 5.3 The tablet stays

The gathered tablet does **not** disappear when the sheaf unfurls. It contracts:

| Property | Gathered | Unfurled |
|---|---:|---:|
| Scale | 1.00 | 0.55 |
| Opacity | 1.00 | 0.30 |
| Hit target | the tile | the collapse target |

The contracted tablet is the affordance for putting the sheaf away, and it is where the
folder's identity remains visible while the arc is open. A user who has forgotten what they
opened reads it there.

**Rejected alternative:** hide the tablet, as the obvious construction does. It removes the
sheaf's name from the screen at exactly the moment the user is most likely to have lost
track of which folder they opened, and it leaves no visible target for collapsing.

### 5.4 Opacity

Each card fades from 0 to 1 across the **first 45% of its own duration**, and then holds.
Fading over the whole duration makes the arc arrive washed out; fading early makes the arc
arrive solid and lets the position carry the motion.

### 5.5 Reduced motion

| Property | Value |
|---|---|
| Interpolation | none |
| Cards | cross-fade in at final positions over 140ms |
| Stagger | 0 |
| Tablet | does not contract; the count chip and label remain the only change |
| Rotation | applied, because rotation is the arc's geometry and not its motion |

The rotation exception is deliberate. A reduced-motion user has asked not to see things
travel; they have not asked to see the geometry explained away.

---

## 6. Content presentations

The arc is the default presentation. Three others exist, and the choice is per desktop.

| Presentation | Form | Fails at |
|---|---|---|
| **Arc** | radial cards around the tile | more than twelve items |
| **Grid** | a floating grid panel beside the tile | small displays |
| **List** | a compact list panel with thumbnails | visual recognition of content |
| **Adaptive** | chooses by item count | predictability |

### 6.1 Adaptive thresholds

| Item count | Chosen |
|---|---|
| `2 – 12` | Arc |
| `13 – 64` | Grid |
| `65 +` | List |

**Arc is the default.** Adaptive is offered for the user who keeps a large folder on the
desktop and does not want to think about it: someone who selects Adaptive gets a list rather
than a truncated fan. Someone who selects nothing gets the arc.

### 6.2 Grid and List are panels, not arcs

Both are anchored beside the tile, on the side the arc's bisector points to, and both are
**dismissed the same way** the arc is: click elsewhere, press Escape, or click the
contracted tablet.

They share the arc's card vocabulary — same thumbnail, same filename treatment, same border
and shadow — so switching presentation changes the arrangement, not the object.

A panel has a maximum of 64 visible rows and scrolls beyond that. The arc's cap exists
because an arc cannot scroll; the panels' cap exists only to bound the surface's cost.

---

## 7. Interaction

### 7.1 Hit testing

| Property | Specification |
|---|---|
| Structure | a uniform 8pt bucket grid over the desktop plane |
| Rebuild | once at the start of each transition, against **final** positions |
| Mid-transition override | the interpolated frame of each card, while its transition is running |

The override exists because a user can click during the 260ms. A hit test against final
positions alone makes a moving card unclickable and makes a vacated one still clickable —
both read as input lag.

**The bucket grid, not a tree.** A desktop holds tens of items, not thousands; a uniform
grid keyed at 8pt resolves a point in one step and needs no balancing. A tree would be the
right structure for a namespace view and is the wrong one for a surface this size.

### 7.2 Gestures

| Gesture | Result |
|---|---|
| Click a card | opens the item |
| Click the contracted tablet | gathers the sheaf |
| Click any other desktop point | gathers the sheaf |
| Click another sheaf's tile | gathers this sheaf; unfurls that one |
| Drag a card out | drags *that item*, exactly as from a window; the sheaf's count updates on drop |
| Drag the contracted tablet | moves the sheaf, as any tile |
| Double-click the tablet | opens the folder in a browser window |

**Dragging a card does not tear it out of the sheaf.** It is a normal item drag with the
sheaf as its origin, and the drop decides what happens. Inventing a sheaf-specific removal
gesture would give the user a second meaning for a drag that already has one everywhere else.

### 7.3 Hover

Hovering a card raises it 6pt along its outward normal and lifts the shadow, over 120ms.

**No preview panel on hover.** The card already shows the item's thumbnail; a preview would
show the same content twice, at two distances, and would compete with the card for the
pointer. Inline preview belongs to the desktop's preview facility, which any tile can raise,
and a sheaf does not get a private one.

### 7.4 Keyboard

| Key | Result |
|---|---|
| `Return` on the tablet | opens the folder |
| `Space` on the tablet | unfurls |
| `Right` / `Down` | moves focus outward along the arc |
| `Left` / `Up` | moves focus inward |
| `Return` on a card | opens the item |
| `Escape` | gathers; focus returns to the tablet |

Focus enters the sheaf at its innermost card, because that is the one nearest the tablet the
user was already on.

---

## 8. State, exclusivity and interruption

### 8.1 Four states

| State | Meaning |
|---|---|
| `Gathered` | the tablet, no cards |
| `Unfurling` | a transition to unfurled is running |
| `Unfurled` | the arc, stable |
| `Gathering` | a transition to gathered is running |

### 8.2 One intent queue of depth one

A toggle issued during a transition is **queued**, not dropped.

| Arrival | Result |
|---|---|
| First toggle | the transition starts |
| Toggle during the transition | queued; runs on completion |
| A second toggle during the transition | replaces the queued one |

A single boolean makes a mid-transition click disappear, and the user reads that as the
surface being slow. A depth-one queue costs one field and makes the newest intent win, which
is what the user meant.

### 8.3 One sheaf at a time

**Only one sheaf is unfurled on a desktop.** Unfurling a second gathers the first, both
starting at the same instant, so the two arcs are never on screen together.

The reasoning is arithmetic again: two arcs of twelve cards each is twenty-four cards on a
surface whose purpose is to hold a handful. There is no arrangement of two fans that is
legible.

The gathered transition, being 190ms, is shorter than the unfurl's 260ms, so the outgoing
sheaf is always gone before the incoming one finishes arriving.

---

## 9. What a sheaf persists

| Value | Scope | Roams |
|---|---|---|
| Which folders on this desktop are gathered | per desktop | no |
| Content presentation (Arc / Grid / List / Adaptive) | per desktop | no |
| The desktop's sort key | per desktop | no |
| The tile position | per desktop | no |

**Which folders are gathered is per desktop and persistent.** A user who gathered a folder
expects it gathered tomorrow; a presentation that resets at login is a presentation the user
repeats.

**The unfurled state is not persistent.** Every sheaf is gathered at login. An arc left open
across a logout is a state the user did not ask to restore, and it is one more thing the
desktop has to reconcile against a display arrangement that has probably changed.

The first three join the desktop's entry in the file browser's per-context view
configuration; the tile position is already the desktop's navigation state. All four are
machine facts, and the rule that decides their placement is the file browser's: *would this
value be wrong on another machine?* A tile position is.

---

## 10. Accessibility

### 10.1 Gathered

| Attribute | Value |
|---|---|
| Role | group |
| Label | the folder's name |
| Value | item count, and whether the folder is stale |
| Actions | Open, Expand |
| Child elements | none — the tablet is one element |

A gathered sheaf is announced as one object, not as a container the user must enter to
discover it is empty inside.

### 10.2 Unfurled

| Attribute | Value |
|---|---|
| Container label | "expanded, *k* of *n* items" |
| Card label | "*name*, item *i* of *k*" |
| Overflow card label | "*n − k* more items" |
| DOM order | arc order, innermost first |
| Traversal | focus moves along the arc, never spatially |

Announcing "item *i* of *k*" on every card is what lets a screen-reader user and a voice-input
user address a card unambiguously. "Open platform-builder" is ambiguous when a folder holds
two files whose names begin the same way; "Open item three of twelve" is not.

### 10.3 Contrast and reduced motion

| Requirement | Specification |
|---|---|
| Card separation | the shadow's floor is 0.16 alpha, so cards remain separable where the hairline fails |
| Tint | the tablet's face mask is tinted from the appearance's foreground, not from the item's colours |
| Count chip | monochrome template, so it inverts with the appearance |
| Reduced motion | §5.5 |
| Focus ring | drawn outside the card, never inside its 12pt corner |

---

## 11. Cost

| Budget | Value |
|---|---:|
| Main-thread cost of an unfurl, after the layout pass | under 3ms |
| Interpolation | compositor |
| Re-enumeration on unfurl | none |
| Thumbnails at interactive priority | first 4 |
| Thumbnails at background priority | the rest, cancelled on gather |
| Spatial index rebuild | once per transition |
| Desktop relayout | twice per transition — start and end — never per frame |

### 11.1 No re-enumeration

A sheaf keeps the metadata of its visible items from the folder's last enumeration. Unfurling
uses it; it does not read the folder.

A folder that changed while gathered is **refreshed in place**: the count updates, the arc
re-lays out at the new count, and the sheaf does not close. Closing and reopening a surface
because one file was added is a visible failure to a user who did not do anything.

### 11.2 Thumbnail debt

A card whose thumbnail has not arrived shows its kind glyph, and keeps showing it. There is
no shimmer that resolves to a blank tile, and no placeholder that animates while the user
waits. A glyph is honest at every moment; a placeholder is honest only if it ends.

---

## 12. Failure states

| Failure | Behaviour |
|---|---|
| The folder became empty while gathered | the sheaf reverts to an ordinary tile, keeping its position |
| The folder holds one item | the sheaf disbands to an ordinary tile — there is no single-item sheaf |
| The folder is on an unreachable provider | the tablet and the cards carry a stale mark; opening fails with a named reason |
| A card's thumbnail never arrives | the kind glyph, permanently (§11.2) |
| The arc would leave the desktop | the radius shrinks to fit; the sweep does not (§4.2) |
| A second sheaf is unfurled | the first gathers first (§8.3) |
| A card's item is deleted while the arc is open | the card fades out over 120ms and the arc re-lays out; the count updates |
| The desktop's display arrangement changes while an arc is open | the sheaf gathers, then restores to the arrangement's nearest free tile |

The pattern, consistent with the rest of the desktop: **failure is scoped to the item or the
folder, never to the desktop plane.**

---

## 13. Decisions and the alternatives rejected

Five choices in this document are the ones that make a Sankasi sheaf a distinct surface
rather than a generic radial menu. Each is recorded with what it rejects.

| Decision | Alternative rejected | Why |
|---|---|---|
| The filename is on the card | a label floating outside the item | one object to aim at; the card is what a user grabs |
| The arc opens away from the nearest edge | one fixed direction | the corner of the screen is where the most-used folder lives |
| The tablet stays, contracted | the tablet disappears | identity stays visible; there is a visible collapse target |
| Cards are dealt from the tablet's stack | a single origin point | removes the flash of *n* coincident cards |
| A depth-one intent queue | a re-entrancy boolean | a mid-transition click is the user's newest intent, not noise |

---

## 14. The desktop's menu matrix

The sheaf's verbs belong to the desktop's context menu, applied to the selection.

```
Sort By        Name · Date Added · Date Modified · Date Created · Kind
Present As     Folder · Sheaf
Content        Arc · Grid · List · Adaptive
Options        …
Open "<name>"
```

Three rules, all inherited from the file browser's menu model:

**Verbs are predicates over the selection.** `Present As` and `Content` apply only where the
selection is a container. A file has neither submenu — not a disabled one, an absent one,
because a file has no presentation to choose.

**Disabled is not hidden.** On a mixed selection, `Present As` is present and disabled, so a
user who has selected a folder and a file learns that the verb applies to the folder rather
than concluding it does not exist.

**`Content` is disabled when `Present As` is `Folder`.** There is nothing to expand, and
offering the choice implies otherwise.

---

## 15. Specification summary

### 15.1 Geometry

| Item | Value |
|---|---|
| Tablet inset | 2pt inside the tile |
| Backing edges | 3, 3pt offset, 0.90 / 0.80 / 0.70 alpha |
| Count chip | 18 × 18, 6pt corner |
| Card | 78 × 98 at scale 1.0, 12pt corner |
| Card thumbnail | 64 × 64 |
| Arc radius | `2.6 ×` tile pitch |
| Arc sweep | 96° |
| Angular exponent | 0.88 |
| Scale ramp | 1.00 → 0.86 |
| Screen clearance | 24pt |
| Visible-card cap | 12 (11 + overflow) |

### 15.2 Motion

| Item | Unfurl | Gather |
|---|---:|---:|
| Duration | 260ms | 190ms |
| Stagger | 7ms | 5ms |
| Stagger cap | 70ms | 50ms |
| Opacity ramp | first 45% of the card's duration | last 45% |

| Property | Value |
|---|---|
| Easing | `cubic-bezier(0.22, 1.00, 0.30, 1.00)` |
| Overshoot | none |
| Tablet at unfurled | 0.55 scale, 0.30 opacity |
| Reduced motion | 140ms cross-fade, no stagger, no contraction |

### 15.3 State

| Item | Value |
|---|---|
| States | 4 |
| Intent queue depth | 1 |
| Unfurled sheaves per desktop | 1 |
| Persisted values | 4 (gathered set, presentation, sort, position) |
| Roaming values | 0 |

### 15.4 Cost

| Item | Value |
|---|---:|
| Main-thread cost per transition | < 3ms |
| Desktop relayouts per transition | 2 |
| Interactive thumbnails | 4 |
| Re-enumerations per unfurl | 0 |

---

## 16. Open items

1. **Whether the arc may be re-sorted without gathering.** The arc is a projection of the
   folder's sort; a user who changes the sort while it is open currently sees it gather and
   reform. Whether it should re-lay out in place is undecided — the moving-target problem is
   real for a pointer that is already inside the arc.
2. **Whether a card can be renamed in place.** §2 says a sheaf is a reading surface, so it
   cannot. That decision costs a user who wants to fix a filename two clicks, and it is worth
   re-testing once the surface exists.
3. **The representative item's rule for a folder sorted by a non-visual key.** §3.2 takes the
   first item. For a folder sorted by kind, the first item is arbitrary among its kind, and
   the face may not be the folder's most recognisable content. Unspecified.
4. **Whether the twelve-item cap should adapt to tile pitch.** A large-pitch desktop can fit
   fourteen cards at the same angular budget. Whether the cap is a constant or a function of
   the arc's length is undecided.
5. **Cross-display arcs.** A tile at the boundary between two displays has free space in two
   directions and a bisector that points into neither. Whether the arc may span the boundary
   is undecided; the current behaviour gathers and re-opens on the target display.
6. **Whether the intent queue should be deeper than one.** Depth one is sufficient for a
   double-click; whether it survives a rapid open-close-open sequence at 260ms is a question
   for testing, not for design.

---

Copyright 2026 the Sankasi OS authors
