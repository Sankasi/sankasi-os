The bundled Inter faces are licensed under [SIL OFL](OFL-Inter.txt).

`Inter-Title3.ttf` is the exact 650-weight static instance required by the §5
`title3` role. It is generated from the bundled `InterVariable.ttf` with all
variation axes pinned (weight 650, optical size 14). Fontdue therefore renders
650 outlines instead of silently falling back to the 600 face.

Regenerate from the repository root with Python and FontTools 4.69.1:

```sh
python3 tools/fonts/generate-inter-title3.py
sha256sum crates/sankasi-toolkit/fonts/Inter-Title3.ttf
```

Expected SHA-256:
`454f69bed2171d7df8440a8cc4863e94589276505f71381604b95c4175c51dbb`.
The generator preserves the source timestamp and copyright/license tables.
The `mono` role uses the existing DejaVu Sans Mono fallback bundled in `src/`.
