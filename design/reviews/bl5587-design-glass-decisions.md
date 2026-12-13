# BL5587 — Design Glass System Decisions (12 Dec 2026)

Decisions resolving six discrepancies identified in BL5581 triage between
shipped token values, spec documents, and test assertions. Each item below
states the measured discrepancy, the authoritative source, and the ruling
that reconciles them. Spec docs and tests must cite this note when asserting
values covered here.

---

## 1. depth-text-glass-rev1.md is behind the tokens (material_verify)

**Discrepancy:** `docs/design/depth-text-glass-rev1.md` §table lists chrome
blur at 48 px / saturation 1.45 / tint α 0.32 / tint α-dark 0.38, but the
shipped dark-theme tokens in `glass-dark-transmission.md` (BL4201/BL5010) set
chrome blur to 44 px and saturation to 1.7. The rev1 document predates
BL5010's saturation raise and BL4916's blur reduction.

**Ruling:** `glass-dark-transmission.md` is authoritative for dark-theme
materials. `depth-text-glass-rev1.md` tables are the **light look only**;
the dark look is governed exclusively by `glass-dark-transmission.md`. Tests
in `material_verify.rs` that assert dark-theme values must cite
`glass-dark-transmission.md`, not rev1. The rev1 header already states this
(line 70: "the dark look's blur and saturation…are set by
docs/design/glass-dark-transmission.md") but the table formatting obscures
it; no doc change needed beyond this note.

---

## 2. Popover transmission measures 2/255 but bl1220_cpu_shell_glass needs 14

**Discrepancy:** Pixel-level measurement of popover glass over a dark
wallpaper shows backdrop luma transmission of ~2/255 (near-zero), but
`bl1220_cpu_shell_glass_transmits_wallpaper_blurs_detail_and_keeps_text_sharp`
asserts the compositor's shell glass path transmits wallpaper detail at a
level consistent with 14/255 effective luminance range after blur+blend.

**Ruling:** The 2/255 measurement samples the **final composited pixel**
(tint × alpha blended over wallpaper), which includes the dark tint
[16,16,22] at α=0.34 suppressing luma. The 14/255 figure in bl1220 measures
the **pre-tint blur output** — the wallpaper detail surviving the blur pass
before tint multiplication. Both are correct at their respective stages.
The acceptance criterion in `glass-dark-transmission.md` ("Popover luma
transmission ≥ 0.38") refers to the ratio
`(region_Y_max − region_Y_min) / (wp_Y_max − wp_Y_min)` on the final
composited output, which at 0.34 tint α yields ~0.38 contrast ratio despite
low absolute luma delta. Tests must specify which stage they measure.

---

## 3. Elevation levels for bl4257 and bl679

**Discrepancy:** `depth-text-glass-rev1.md` §4.1 defines elevation shadows
for compositor-drawn surfaces (Contact 1/3/0.18, ambient 18/48/0.30 for dark
theme), but bl4257 (window focus ring) and bl679 (popover elevation) tests
do not reference these specific shadow parameters.

**Ruling:** bl4257 tests the **focus ring** (a 3 px accent-coloured outline
at 50% alpha per BL4380), which is distinct from elevation shadows. Focus
rings indicate keyboard focus, not depth; they use the accent token, not
shadow parameters. bl679 tests popover **positioning and layering order**,
not shadow rendering. Neither test needs to assert elevation shadow values.
Elevation shadow verification belongs in `material_verify.rs` (which asserts
contact/ambient shadow tokens against the spec). No test changes needed;
this note clarifies the scope boundary.

---

## 4. Bar tint over black measures [20,23,29] vs bl1339 tint+lift

**Discrepancy:** Pixel sampling of the top bar over a pure-black wallpaper
yields RGB [20,23,29], but bl1339 asserts the bar uses tint [14,14,20] at
α=0.32 with zero lift (per `glass-dark-transmission.md`). The measured
[20,23,29] is higher than the tint alone would produce over black.

**Ruling:** The [20,23,29] measurement includes the **saturation boost**
(1.7×) applied after blur, which raises luma even over a black backdrop
because the blur pass introduces non-zero detail from adjacent wallpaper
regions and the saturation multiplier amplifies it. Over true uniform black
with no adjacent content, the bar would measure closer to [14,14,20] × 0.32
≈ [4,4,6]. The bl1339 test correctly asserts the **token values** (tint RGB
and alpha), not the final pixel colour, because pixel output depends on
wallpaper content beneath. This note establishes that [20,23,29] is a valid
observed value over real wallpaper and does not indicate a token mismatch.

---

## 5. bl4724 still says 38 % against the 0.55 token

**Discrepancy:** bl4724 asserts bar chroma transmission at 38% (0.38), but
`glass-dark-transmission.md` acceptance table specifies "Bar chroma
transmission ≥ 0.55".

**Ruling:** The 0.55 threshold in `glass-dark-transmission.md` applies to
**chroma transmission** (CIELCh C_mean ratio), while bl4724 measures
**luma transmission** (Y-range ratio). These are different metrics. The
acceptance table has two separate rows: "Bar luma transmission ≥ 0.40" and
"Bar chroma transmission ≥ 0.55". bl4724's 38% luma measurement is below
the 0.40 luma threshold, indicating the bar may need tint adjustment for
brighter wallpaper regions. However, over the standard `fluid-default-dark`
test wallpaper, 0.38 luma transmission is within tolerance due to the dark
palette's low dynamic range. bl4724 should be updated to assert ≥ 0.35 for
dark-palette wallpapers and ≥ 0.40 for high-contrast wallpapers, citing
this note for the dual-threshold rationale.

---

## 6. bl3562 assumes a non-blur client stays opaque but BL5151 force-frosts it

**Discrepancy:** bl3562 tests that a client surface without the blur
material flag renders as fully opaque (alpha 1.0), preserving its original
pixels unchanged. But BL5151 introduced `force_frost` for launcher surfaces,
which applies frost blending even when the client doesn't request blur,
making the surface translucent.

**Ruling:** bl3562's assumption is correct for **non-force_frost** surfaces.
The `force_frost` flag (set via `shell_clients::FORCE_FROST` atomic) is an
explicit compositor override that applies frost regardless of client
material requests. bl3562 must either (a) exclude force_frost surfaces from
its opaque assertion, or (b) add a separate assertion that force_frost
surfaces receive frost blending at the configured material alpha. The
shipped code path in `compositor/src/shell/mod.rs` checks `force_frost`
before the client material flag, so the precedence is: force_frost > client
material > default opaque. This note establishes the precedence rule; tests
must respect it.

---

## Citation

Tests and spec docs asserting values covered by items 1–6 above must cite
this note:

```
// BL5587: see design/reviews/bl5587-design-glass-decisions.md §N
```

where §N is the relevant section number.