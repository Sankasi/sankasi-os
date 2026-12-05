# BL449 cold-start first-content budget

Files, Settings and Terminal must produce their first content frame in **under
300 ms**. These are measured release-process launches, not build times or a
synthetic paint-only benchmark.

## Results — 27 November 2026

Five fresh processes per app per column; each timing cell is **median / maximum
in milliseconds**. All samples are retained, including the first; no warmup is
discarded. The baseline uses source `455d24220` before the font change. Both
versions use the same benchmark executable and live output fixture.

| App | Budget (ms) | Before median / max | Headless after median / max | Standalone after median / max | Result |
|---|---:|---:|---:|---:|---|
| Files | 300 | 169.81 / 189.02 | 138.80 / 148.09 | 146.58 / 163.56 | PASS |
| Settings | 300 | 282.35 / 292.23 | 226.52 / 227.03 | 255.02 / 259.41 | PASS |
| Terminal | 300 | 110.65 / 119.41 | 72.71 / 82.96 | 84.05 / 108.65 | PASS |

Settings was slowest. Sharing immutable font outlines and parsing weights only
when requested reduces its headless median from 282.35 to 226.52 ms (about 20%).
All 30 fixed-version starts across the two entry points are below 300 ms; the
largest is Settings at 259.41 ms in the standalone run. The baseline already
met the budget in this comparable five-sample run, with less margin.

Raw samples, dimensions, colour counts, conditions and benchmark SHA-256:
[bl449-cold-start-2026-11-27.json](perf/bl449-cold-start-2026-11-27.json).

## What was fixed

The toolkit previously parsed all three Inter faces on the first font request
and deep-copied a parsed face for every `FontCache`, including Settings' heading
and control sizes. It now initializes each embedded face independently and
borrows its immutable outlines; glyph bitmaps and metrics remain local to each
cache. Custom family fonts remain owned. All three real weights remain
available and glyph alpha/metrics are unchanged.

The old BL449 script looked for an absent inspect field and could count a fast
failed process or missing binary as success. Its replacement launches actual
app binaries against a disposable private Wayland server. It measures from
process spawn to the server receiving nonblank SHM content for the expected
app ID. Flat auto-presented backgrounds, early exits, missing executables and
timeouts fail; no timing is inferred from process exit. Every sample saves an
`app.log` and `first-content.png`, with all measurements in `samples.json`.
The benchmark can record an explicitly labelled baseline without applying the
budget; the standalone gate always applies the strict 300 ms budget.

## Conditions and reproduction

Measurements ran on the build host: AMD EPYC 7371, 32 logical CPUs, Linux
6.12.111+deb13-amd64, release optimization, 1920×1080 at scale 1. Each app gets
a new home/config/cache/data/state fixture, a private session-bus address and
`/bin/sh` for Terminal. This is cold process/application state; kernel page
caches were not flushed on the shared machine. Server setup and PNG encoding
are outside the timer. The measurement includes executable launch, app
initialization, real Wayland setup, rendering, buffer transfer and observation.
It measures headless client content, not physical scanout. the test machine was not accessed.

The fixture publishes a live `BL449-1` 1920×1080@60 Hz output. Build-tree Settings
binaries are not installed root-owned clients, so only this disposable 0700 test
server grants their normal output-query capability. The desktop trust policy
is unchanged. Image review confirmed the actual resolution/refresh controls;
preliminary runs that rendered the no-display fallback were discarded from
the reported comparison.

Build using the authorized wrapper:

```bash
cargo build --release -p sankasi-files -p sankasi-settings -p sankasi-terminal
cargo build --release -p sankasi-compositor --bin app-startup-bench
```

Then, on the build host, select the compiled app directory and benchmark path:

```bash
SANKASI_BIN_DIR=/path/to/target/release \
SANKASI_STARTUP_BENCH=/path/to/target/release/app-startup-bench \
BL449_EVIDENCE=/tmp/bl449-new-run \
bash tools/ci/check-bl449-cold-start.sh
```

This standalone check needs neither a desktop session nor CI, and invokes no
Cargo. Direct headless entry: `app-startup-bench BIN_DIR NEW_EVIDENCE_DIR 5`.
The reported fixed artifacts were preserved in `/tmp/cx7-bl449-fixed-bins` on
the build host while the original-font binaries were rebuilt for comparison. Evidence
roots: `/tmp/cx7-bl449-live-before`, `/tmp/cx7-bl449-live-after` and
`/tmp/cx7-bl449-live-standalone`.

## Regression validation

- 16 toolkit text tests pass. The new isolated-process test proves cold weights
  stay lazy, cache sizes share outlines, weights remain distinct, and actual
  glyph pixels/metrics match a separately parsed original face. Restoring the
  old deep-copy path makes the sharing assertion fail; restoring the fix passes.
- Five benchmark/protocol tests pass. The real toolkit probe must see the same
  live output through Settings' actual protocol client; blank, crashed and
  delayed clients cannot pass the first-content gate.
- Thirty real fixed-version process launches pass the strict budget, plus 15
  comparable original-font baseline launches recorded in the raw evidence.
