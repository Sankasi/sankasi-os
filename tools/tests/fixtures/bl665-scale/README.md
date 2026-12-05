These are actual native Settings Scale controls, not synthetic colour swatches.

The PNGs come from `bl665_selecting_a_live_secondary_monitor_updates_actual_display_pixels`
in `apps/settings/src/panels/bl665_live.rs`, rendered at 1.25× with the dark and light
native themes. The first row selects 150%; the other monitor's row selects 125%.
Both rows are retained so the verifier cannot borrow the other monitor's highlight.

Regenerate the full frames through the required Cargo wrapper:

```sh
cargo test -p sankasi-settings --bin sankasi-settings bl665_selecting -- --nocapture
```

The test writes `/tmp/pc1-cx9-bl665-secondary-{dark,light}-1.25.png` on the build host.
These fixtures crop physical rectangle `(340, 595, 1280, 712)` from those 1600×1750
frames. The TSVs are real Tesseract output for the crops after the observer's
grayscale/autocontrast, dark-image inversion and 3× enlargement, using
`--psm 11 -l eng tsv` (empty-text trailing tabs removed). Only fixture generation uses fixed crop coordinates;
the live observer locates Scale choices from OCR word geometry.
