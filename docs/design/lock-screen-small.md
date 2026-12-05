# Sankasi OS — Lock Screen Small-Screen Addendum (BL3535)

Owner: design. This document is the authoritative small-screen layout contract for the
lock screen. It supplements `lock-screen.md` (which specifies the 1920 × 1080 / scale 2
baseline) and supersedes any ad-hoc rules in `rows.txt` BL3535 where they conflict.
All values are exact logical px at 1×; compositor scales uniformly.

---

## 1. Scope and trigger

This addendum applies when the **logical viewport height** is below 768 px, OR when the
computed vertical extent of the baseline lock-screen layout (brand mark + clock/date +
notification stack + media card + bottom margin) exceeds the available height between
the top bar's lower edge and the screen bottom minus the 24 px safe margin.

Reference viewports:

| Viewport | Physical | Scale | Logical | Status |
|---|---|---|---|---|
| the test machine | 1920 × 1080 | 2 | 960 × 540 | Small-screen layout active |
| Laptop | 1366 × 768 | 1 | 1366 × 768 | Small-screen layout active |
| Desktop | 1920 × 1080 | 1 | 1920 × 1080 | Baseline layout (`lock-screen.md`) |
| 4K | 3840 × 2160 | 2 | 1920 × 1080 | Baseline layout (`lock-screen.md`) |

The lock card, password field and Unlock button are **invariants**: they must always be
fully visible and never clipped, regardless of viewport. Everything else yields.

---

## 2. Breakpoints and priority order

When space is insufficient, elements yield in this strict priority order. Each step is
applied only if the previous step did not recover enough space.

### Priority 1 — Notification stack truncation (first to yield)

The notification stack (`lock-screen.md` §3.2) gives way before any other element.

- At ≤ 5 cards fitting below the lock card within the safe area: show all cards that fit,
  replace the remainder with a single "+N more" row.
- At 0 cards fitting below the lock card: the entire stack collapses to the "+N more" row
  alone, repositioned per §4.
- The "+N more" row counts **all** notifications beyond those shown as full cards,
  including hidden/privacy-mode notifications.

### Priority 2 — Media card lateral repositioning

If the media card (`lock-screen.md` §4) cannot fit below the lock card (or below the
truncated notification stack) while keeping its full 222 px height above the 24 px
bottom margin:

- Move the media card to the **right** of the lock card, top-aligned with the lock
  card's top edge.
- Horizontal gap: 24 px (`spacing.space.6`, `look-and-feel.md` §6).
- If the combined width (lock card + 24 px gap + media card) exceeds the viewport width
  minus 32 px side margins (`spacing.space.8`, `look-and-feel.md` §6): hide the media
  card entirely. Media controls remain accessible via keyboard shortcut.

### Priority 3 — Clock vertical position adjustment

Only after priorities 1 and 2 are exhausted and the layout still overflows:

- Shift the clock baseline upward from the baseline 120 px-above-centre position
  (`lock-screen.md` §1.2) toward the top bar, maintaining a minimum 48 px gap below
  the top bar's lower edge (top bar height 28 px + `spacing.space.5` = 48 px;
  `look-and-feel.md` §1, §6).
- Maximum upward shift: clock baseline no higher than 76 px from the top bar's lower
  edge. This preserves visual breathing room and prevents the clock from reading as
  part of the top bar cluster.
- The date stays 8 px below the clock baseline (`lock-screen.md` §1.2); it moves with
  the clock.

### Priority 4 — Brand mark removal (last resort)

If the layout still overflows after priorities 1–3:

- Hide the brand mark entirely. The clock/date group becomes the topmost identity
  element.
- This state occurs only at logical heights below approximately 480 px, which is outside
  the supported desktop range but is specified for completeness.

**Nothing in this priority list permits clipping, shrinking or hiding the lock card,
password field or Unlock button.** These are non-negotiable invariants.

---

## 3. Minimum sizes

| Element | Minimum size | Notes |
|---|---|---|
| Lock card | Full baseline size (no reduction) | Invariant; never scaled or cropped |
| Password field | Full baseline size | Invariant |
| Unlock button | Full baseline size | Invariant |
| Notification card | 320 × 48 px (`lock-screen.md` §3.2) | Never reduced; truncated instead |
| "+N more" row | 320 × 28 px | Width matches card; height = `row_compact` (`look-and-feel.md` §6) |
| Media card | 240 × 222 px (`lock-screen.md` §4) | Never reduced; repositioned or hidden |
| Clock | 40 px / 44 px line-height, weight 500 | Display role invariant (`look-and-feel.md` §5) |
| Date | 13 px / 18 px, weight 400 | Body role invariant (`look-and-feel.md` §5) |
| Bottom safe margin | 24 px | `spacing.space.6` (`look-and-feel.md` §6) |
| Side margin | 32 px | `spacing.space.8` (`look-and-feel.md` §6) |
| Top bar clearance | 48 px min below top bar lower edge | 28 px bar + `space.5` (20 px) |

---

## 4. "+N more" row specification

### 4.1 Typography and tokens

| Property | Value | Source |
|---|---|---|
| Text content | `+{N} more` where N = total notifications − visible cards | Computed at layout time |
| Role | `body` | `look-and-feel.md` §5 |
| Size | 13 px / 18 px line-height | `look-and-feel.md` §5 body row |
| Weight | 400 | `look-and-feel.md` §5 body row |
| Colour token | `text_secondary_on_glass` | `lock-screen.md` §2; resolves to `text_secondary` on solid surface |
| Alignment | Centred horizontally within the 320 px column | Matches card column |
| Numerals | tabular-nums | `look-and-feel.md` §0, §5 figure note |

### 4.2 Container

| Property | Value | Source |
|---|---|---|
| Width | 320 px | Matches notification card width (`lock-screen.md` §3.2) |
| Height | 28 px | `row_compact` (`look-and-feel.md` §6) |
| Background | Transparent (no card surface) | Not a notification; summary indicator only |
| Corner radius | None | No container surface |
| Vertical gap above | 8 px from last visible card (or from lock card if 0 cards) | `spacing.space.2` (`look-and-feel.md` §6) |
| Vertical gap below | 8 px to next element (media card or bottom margin) | `spacing.space.2` |

### 4.3 Positioning

- **Default (cards fit below lock card):** The "+N more" row sits directly below the
  last visible notification card, centred in the same 320 px column.
- **Zero cards fit below lock card:** The "+N more" row moves to the **left** of the
  lock card, vertically centred against the lock card's vertical extent. Horizontal
  gap: 24 px (`spacing.space.6`). Right edge of the "+N more" row's 320 px bounding
  box aligns to the lock card's left edge minus 24 px.
- **Media card beside lock card AND zero cards fit:** The "+N more" row stays left of
  the lock card (not left of the media card). The media card occupies the right side;
  the "+N more" row occupies the left side. Both flank the lock card symmetrically
  with 24 px gaps.

---

## 5. Media card lateral placement

When the media card moves beside the lock card per priority 2:

| Property | Value | Source |
|---|---|---|
| Horizontal position | Right of lock card | A3 rule confirmed |
| Horizontal gap | 24 px from lock card right edge | `spacing.space.6` (`look-and-feel.md` §6) |
| Vertical alignment | Top-aligned with lock card top edge | A3 rule confirmed |
| Width | 240 px | `lock-screen.md` §4.1 |
| Height | 222 px (full media card) | `lock-screen.md` §4 |
| Visibility condition | Combined width ≤ viewport − 2 × 32 px side margins | Otherwise hidden |
| Material | Solid `surface.elevated` | `lock-screen.md` §3.2 ruling (solid backgrounds only on lock screen) |

A3's choice of "beside" placement is **confirmed**. The alternative (shrinking the
media card) would violate the fixed-height component contract in `shell-micro-visuals.md`
§4.2 and is rejected.

---

## 6. Margin and spacing summary

All spacings reference `look-and-feel.md` §6 named tokens.

| Spacing | Token | Value | Application |
|---|---|---|---|
| Screen side margin | `space.8` | 32 px | Left and right edges of entire lock layout |
| Bottom safe margin | `space.6` | 24 px | Below lowest element to screen bottom |
| Top bar clearance | `space.5` + bar | 48 px | Min gap from top bar lower edge to clock |
| Clock-to-date gap | `space.2` | 8 px | Between clock baseline and date baseline |
| Card stack gap | `space.2` | 8 px | Between notification cards |
| Stack-to-media gap | `space.4` | 16 px | Below last card (or "+N more") to media card |
| Lock-card-to-side-element gap | `space.6` | 24 px | Lock card ↔ "+N more" (left) or media (right) |
| "+N more" vertical gap | `space.2` | 8 px | Above and below the row |

---

## 7. Confirmation and replacement of A3 choices (BL3535)

| A3 choice | Verdict | Ruling |
|---|---|---|
| Notification stack gives way first | **Confirmed** | Priority 1 in §2. Notifications are ephemeral; the lock card and unlock flow are primary tasks. |
| "+N more" row uses secondary text, 13 px | **Confirmed, refined** | Body role 13 px / 18 px, weight 400, `text_secondary_on_glass`. Exact container: 320 × 28 px, transparent background, `row_compact` height. See §4. |
| "+N more" goes left of card when nothing fits under | **Confirmed** | §4.3 specifies exact positioning: left of lock card, vertically centred, 24 px gap. |
| Media card moves beside lock card when it can't go below | **Confirmed** | §5 specifies right-of-card placement, top-aligned, 24 px gap. Left placement rejected: media controls are secondary to the "+N more" summary which claims the left flank. |
| Lock card never moves | **Replaced** | The lock card itself does not move, but the clock/date group above it shifts upward (priority 3, §2) when truncation and lateral repositioning are insufficient. The lock card's position is derived from the clock offset, so the effective layout origin moves. The card's own dimensions and internal layout are invariant. |
| 24 px bottom margin | **Confirmed** | Matches `spacing.space.6` (`look-and-feel.md` §6). |

---

## 8. Builder checklist additions

| Area | Item | Spec section | Acceptance |
|---|---|---|---|
| shell/lock | Notification stack truncates before any other element yields | §2 priority 1 | At 960 × 540 with 5 notifications, fewer than 5 cards render and "+N more" appears |
| shell/lock | "+N more" row: body 13/18/400, `text_secondary_on_glass`, 320 × 28 px | §4.1, §4.2 | Token sampled; dimensions measured |
| shell/lock | "+N more" left-of-card position when 0 cards fit below | §4.3 | 24 px gap, vertically centred against lock card |
| shell/lock | Media card right-of-card, top-aligned, 24 px gap | §5 | Measured at 1366 × 768 with active player |
| shell/lock | Media card hidden when combined width exceeds viewport − 64 px | §5 | Test at narrow viewport |
| shell/lock | Clock shifts up only after stack truncation and media repositioning | §2 priority 3 | Verified ordering in layout code |
| shell/lock | Clock minimum 48 px below top bar lower edge | §2 priority 3 | Measured at smallest supported viewport |
| shell/lock | Lock card, password field, Unlock button never clipped or scaled | §1, §3 | Visual inspection at 960 × 540 and 1366 × 768 |
| shell/lock | All spacings use named tokens from `look-and-feel.md` §6 | §6 | No magic numbers in layout code |
> Coordinator note (30 Nov 18:50): in §5 "Material: Solid `surface.elevated`" means the solid `surface` token at elevation e1 (`look-and-feel.md` §8), as in `maps-greeter-lockcard.md` §3.2; `surface.elevated` is not a token.
