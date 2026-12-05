## Appendix C — Material specification

| Material | Blur class | Blending | Default state | Cost class |
|---|---|---|---|---|
| `chrome` | Light | Behind window | Follows active | 2 |
| `rail` | Medium | Behind window | Active | 3 |
| `sidebar` | Medium | Within window | Follows active | 3 |
| `menu` | Light | Behind window | Active | 2 |
| `popover` | Heavy | Behind window | Active | 2 |
| `sheet` | Light | Within window | Follows active | 2 |
| `hud` | Heavy | Behind window | Active | 4 |
| `windowBackground` | None | — | — | 1 |
| `contentBackground` | None | — | — | 1 |
| `selection` | None | Within window | Follows active | 1 |
| `tooltip` | Light | Behind window | Active | 2 |
| `fullscreenOverlay` | Medium | Behind window | Active | 3 |
| `glass` | Medium | Behind window | Active | 4 |
| `under` | Heavy | Behind window | Inactive | 4 |

### C.2 Glass parameters (docs/design/depth-text-glass.md section 4.1 and 3.1)

The numbers each glass material is drawn with, as `design/tokens.json` `material.<name>` carries them and the compositor reads them. `sk-material-verify` compares this table with the tokens and fails on any drift. Edge is the uniform 1 px `edge_definition` alpha (a dash: none).

| Material | Blur (px) | Saturation | Tint dark | Tint light | Noise dark | Noise light | Edge dark | Edge light |
|---|---|---|---|---|---|---|---|---|
| `chrome` | 16 | 1.0 | 0.72 | 0.78 | 0.025 | 0.020 | 0.08 | 0.12 |
| `popover` | 20 | 0.9 | 0.68 | 0.74 | 0.030 | 0.025 | 0.10 | 0.14 |
| `launcher` | 24 | 0.9 | 0.66 | 0.72 | 0.030 | 0.025 | 0.10 | 0.14 |
| `hud` | 24 | 0.8 | 0.78 | 0.82 | 0.020 | 0.015 | — | — |
| `notification` | 20 | 0.9 | 0.68 | 0.74 | 0.030 | 0.025 | 0.10 | 0.14 |
| `bar` | 36 | 0.6 | 0.72 | 0.78 | 0.020 | 0.015 | — | — |
| `switcher` | 28 | 0.85 | 0.64 | 0.70 | 0.035 | 0.030 | 0.12 | 0.16 |

(`bar` is the window title bar. `chrome` has the token but draws no inner edge: its bottom hairline already exists.)

Rules: cost class 4 requires the surface to declare itself as a material consumer at creation; a display under thermal pressure degrades class 4 to class 3, then to opaque; the opaque approximation for each token is a single authored color pair, not a computed average.

---

