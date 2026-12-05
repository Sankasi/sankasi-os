# Installer: the Time zone screen (BL4457)

Designed by design (via Reviewer), 5 Dec 2026, for the 8-screen flow. Source: /srv/sankasi/design-review/installer-tz-20261205-0820/tz-spec.md; the decisions it builds on: the zone is proposed from the language and region chosen, the list is searchable, no network geo-lookup, no world map.

### 1. Placement

Add **Time zone immediately after Language**. A searchable zone list needs its own question; adding it to Language or Account would crowd those screens.

Update §2.2 and work item 5 to **8 screens**:

| # | Screen | Primary / quiet link |
|---|---|---|
| 1 | Welcome | Begin / hidden |
| 2 | Language | Next / Back |
| 3 | **Time zone** | **Next / Back** |
| 4 | Network | Next / Skip |
| 5 | Account | Next / Back |
| 6 | Disk | Existing conditional label / Back |
| 7 | Installing | No controls |
| 8 | Done | Restart now / hidden |

All existing screen content stays as specified. The old map screen remains retired.

### 2. Screen

**Title:** “Choose your time zone”  
**Subtitle:** “Suggested from your language and region.”

Coordinates below are top-left bounds, in logical px at 1920 × 1080, scale 1.

| Element | Bounds / styling |
|---|---|
| Content column | x **720**, width **480** |
| Title | x 720, y **120**, 480 × 34; centred; **28/34**, weight **650**, `text_primary` |
| Subtitle | x 720, y **162**, 480 × 22; centred; **15/22**, `text_secondary` |
| Search | x 720, y **208**, **480 × 40**; `surface`, 1 px `divider`, radius `md`; 12 px horizontal padding |
| List viewport | x 720, y **264**, **480 × 384**; scrolls internally |
| Primary | x **880**, y **680**, **160 × 40**; “Next”; `accent`, `accent_fg`, radius `md` |
| Back | x 720, y **736**, 480 × 22; centred “Back”; **15/22**, `text_secondary`; no fill or border |

Search placeholder: **“Search cities or time zones”**. Give it the accessible name **“Search time zones”**.

No card, shadow, map, logo, step indicator, or keyboard-hint line.

**Before typing**

- First group: **“United States”** for English (United States), containing all zones mapped to that region. Start with **New York, Chicago, Denver, Phoenix, Los Angeles, Anchorage, Honolulu**, followed by remaining entries alphabetically.
- **New York is first and selected** for that example. Denver is available explicitly; do not infer Mountain Time from anything else.
- For another region, show its proposed zones first; select its first candidate. A region with one zone shows that zone selected.
- Follow with remaining zones, grouped by geographic region, then alphabetically by display city. Do not duplicate proposed entries.
- Include every supported IANA zone, including UTC. Recognize IANA aliases during search without duplicating rows.

**Rows**

- Group headings: **24 px** tall, **13/18**, `text_secondary`, 12 px horizontal padding; sentence case.
- Zone rows: **48 px** tall, full **480 px** width.
- City: x **732**, row top + **4**, **15/22**, `text_primary`.
- Country or region: x **732**, row top + **26**, **13/18**, `text_secondary`.
- Current offset: right-aligned at x **1188**, **96 px** reserved width, vertically centred; **13/18**, tabular numerals. Format: **“UTC−07:00”**, **“UTC+05:30”**, **“UTC+00:00”**.
- Main text width: **348 px**, then **12 px** gap before the offset.
- Selected row: `selected` fill, **2 px `accent` inset left rule**; retain normal text colours. No raised treatment.
- Offset reflects each zone’s rules **at the current instant**, including daylight saving; selection stores the IANA identifier.

**Interaction**

Search matches city, country/region, and IANA identifier, ignoring case and diacritics. Filtering preserves group order and removes empty headings.

Tab order: search → list → Next → Back. The list uses one tab stop; Up/Down moves row focus, Home/End reaches first/last result, Enter/Space selects. Selection does not advance the installer. Down from search focuses the first result; Escape clears the query. Focus must remain visually distinct from selection.

### 3. States

| State | Behaviour |
|---|---|
| Proposed | Empty query; proposed group first; first proposed zone selected; Next enabled |
| Searched | Matching rows only; typing preserves the existing selection; choosing a result updates it |
| No match | Replace rows with **“No time zones found.”** and **“Try another city, country, or time zone.”** Both 15/22, `text_secondary`, centred, starting y **288** and **318**. Preserve selection; Next stays enabled |
| Return with Back | Restore query, selection, and scroll position |
| Language region changed | Recompute the proposal if the user has never explicitly selected a zone; preserve an explicit selection |

Do not add a Summary screen. Add one **15/22 `text_secondary`** line to Done, **16 px below** “Sankasi OS is installed.”:

**“Time zone: Denver · America/Denver”**

Use the actual selected city and identifier. This confirms the installed setting; omit an offset that could become stale.

### 4. Acceptance checks

- Flow has **8 screens**, with Time zone between Language and Network.
- Bounds, typography, row heights, and button/link spacing match the table above.
- Exactly **one filled button** appears on Time zone; its label is **“Next”**.
- English (United States) starts with New York selected; Denver and Phoenix are separate selectable entries.
- All supported zones are reachable through search; proposed entries appear only once.
- Searching **“Denver”** or **“America/Denver”** finds the Denver row; searching **“São”** and **“Sao”** produces equivalent matches.
- An unmatched query shows the exact empty-state text, preserves selection, and leaves Next enabled.
- With test time fixed to **2026-12-05T12:00:00Z**, Denver displays **UTC−07:00**.
- Selecting Denver, proceeding, returning, and completing installation preserves **America/Denver**.
- After reboot, the system time zone is **America/Denver**, and the clock renders that zone’s local time. Done displays the same persisted identifier.
- No network geolocation request occurs; no world map, card shadow, dots, or keyboard-hint line appears.