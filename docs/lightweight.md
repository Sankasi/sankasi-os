# BL84 — Standalone memory and CPU measurements

`tools/pc3-budget.sh` needs only Linux procfs, Bash, procps `ps` and Python 3. Copy that one
file to the machine being measured; it never invokes git, Cargo, SSH or any repo
helper. The coordinator runs the following on the test machine and saves both reports:

```sh
bash pc3-budget.sh --sample 30 > baseline.md
bash pc3-budget.sh --with-firefox --sample 30 > with-firefox.md
```

Both commands settle for **600 seconds**, then sample CPU for **30 seconds**.
Without `--sample`, the sampler uses a one-second diagnostic interval.
`--idle SECONDS --sample SECONDS` overrides those waits for development checks.
CPU is the change in user + system process ticks across the sample, as a percent
of one core, rather than the process lifetime average. RSS comes from resident
pages at the end of the sample, in MiB. Process names use the executable argument
rather than Linux's truncated comm field. Baseline requires Firefox to be closed; the second
mode includes Firefox processes and launches a separate temporary profile at
`about:blank`. Only the launched browser process is closed afterward.
Missing Firefox or an empty measurement fails. A process that starts during the
sample fails the measurement, requiring a repeat rather than claiming zero CPU.

Existing idle budgets (from `docs/budgets.md`):

| Process | RSS limit | CPU limit | Scope |
|---|---|---|---|
| sankasi-compositor | 120 MiB | 1.0% of one core | Idle desktop, 30 s CPU sample |
| sankasi-top-bar | 25 MiB | No separate CPU limit established | Idle desktop |

Report every Sankasi process and totals in both modes. No Firefox or combined
session limit is established here without coordinator measurements. The sampler
reports measured values; it does not print an unmeasured budget PASS.

Local regression check: `python3 tools/test-pc3-budget.py`. It copies the script
outside the checkout, samples real allocating/CPU-active processes through procfs,
and verifies full names, RSS, interval CPU, baseline rejection and isolated-browser
cleanup. No the test machine access is needed.

## Historical report (not valid the test machine budget evidence)

The older report below used a two-second settle, has blank process names and was
not a ten-minute the test machine measurement. Retained for provenance; coordinator evidence
from the commands above is still required.

# BL84 — the test machine Memory and CPU Budgets

Additional builder coverage: `python3 -m unittest discover -s tools/tests -p test_budget_defaults_and_errors.py -v`
checks the default 600-second wait in both modes, measures a real named process
from a standalone copy, and verifies that snapshot failures preserve the failing
command's exit status. Invalid idle arguments print usage before waiting.
The CPU total keeps the same two-decimal precision as the measured rows; a
three-process CPU-load regression checks their exact sum without per-row rounding loss.

## Reference budgets and additional standalone regression (BL84)

The interval report refuses totals if a matching process starts or exits during
the CPU interval. Retry once the desktop process set is stable. Regression:
`python3 -m unittest discover -s tools/tests -p test_budget_departure.py -v`
terminates a real measured worker between the two inventories and checks that
neither RSS nor CPU totals are emitted.

Reference limits from [budgets.md](budgets.md): compositor RSS <= 120 MiB,
top-bar RSS <= 25 MiB, and compositor idle CPU <= 1.0% of one core. These
desktop limits do not impose a Firefox RSS limit. Shared resident pages can be
counted in multiple processes. Only fresh coordinator measurements establish
whether the installed desktop meets these limits; the builder did not access the test machine.

`python3 -m unittest discover -s tools/tests -p test_budget_no_git.py -v`
exercises an outside-checkout copy with real resident processes in both modes,
checks PID and memory values, verifies browser cleanup, and installs a failing
Git sentinel to detect an accidental Git dependency.

## Collection guidance

Copy `tools/pc3-budget.sh` to the installed system; it needs Bash, Python 3, procps `ps`,
`awk`, `date`, and `sleep`, with no git or repository. The coordinator runs it
on the test machine. Capture the baseline with the browser closed, then run
`bash pc3-budget.sh --with-firefox` from the desktop session. Both modes wait
600 seconds before measuring. `--idle N` overrides that wait for diagnostics.
The browser mode closes only the process it launched; start with Firefox closed
so an existing session does not absorb the launch.

RSS is resident memory at the sample; CPU% uses user/system tick deltas over
a one-second interval (one logical CPU = 100%). Use `--sample 10` for a longer
measurement. Process-set changes fail rather than assuming zero CPU. Totals include all
matching Sankasi/Sankasi processes, Firefox roots, and their descendants,
including helpers named Web Content or Socket Process. Helper rows retain their
actual names and carry a browser note. Browser exit during sampling fails without a summary. The prior two-second
sample below is diagnostic evidence, not an established ten-minute budget or a
pass/fail result. Production limits require fresh coordinator measurements.

Regression test: `python3 tools/test-pc3-budget.py` copies the script outside the
checkout and measures a real process with a resident allocation. It also checks
browser-process cleanup, failed process sampling, and invalid idle arguments.
The baseline refuses a running Firefox session; sampling failures emit no budget
summary. RSS totals sum KiB before conversion to avoid losing fractional MiB for
every process.

Measured: 2026-11-27 03:44 UTC
Mode: Baseline (no Firefox)
Idle settle: 2s

| Process | PID | RSS (MiB) | CPU% | Notes |
|---|---|---|---|---|
|  | 1535311 | 21 | 0.2 |  |
|  | 1502245 | 21 | 0.2 |  |
|  | 1502702 | 17 | 0.2 |  |
|  | 1109942 | 17 | 0.1 |  |
|  | 1495074 | 16 | 0.2 |  |
|  | 1535540 | 14 | 0.2 |  |
|  | 3128925 | 2 | 0.0 |  |
|  | 3128893 | 2 | 0.0 |  |
|  | 144717 | 0 | 0.0 |  |

## Summary

- **Total RSS**: 110 MiB
- **Total CPU**: 1.1%

Additional regression coverage: `python3 tools/tests/test_budget_standalone.py`
checks real CPU load, row totals, the wait in both modes, missing/exited browsers,
and browser stdout isolation. Firefox launcher output is captured in a temporary
log and printed on failure. `firefox-esr` is supported when `firefox` is absent.
The report fails when no matching processes exist. RSS totals are summed in KiB before conversion; rows display two decimal places in MiB.

Interrupting the idle wait with SIGINT or SIGTERM promptly reaps the launched
settle timer and Firefox process and removes its temporary log. The standalone
regression suite checks SIGTERM during a real 600-second settle wait.

## BL84 budgets and local verification

| Component | Idle RSS budget | CPU budget |
|---|---|---|
| Compositor, headless | ≤50 MiB | Included in session limit |
| Compositor, NVIDIA desktop | ≤120 MiB | Included in session limit |
| Top bar | ≤25 MiB | Included in session limit |
| Each core app | ≤30 MiB | Included in session limit |
| Sankasi session without Firefox | Sum of component limits | <2% of one logical CPU |
| Firefox | Record separately; no established cap | Record separately |

These targets follow `docs/lt-audit.md` and BL688. No the test machine measurement was made
for this change. RSS sums count shared pages in each process. The coordinator
captures production reports after the default 600-second settle in each mode.

`python3 -m unittest discover -s tools/tests -p test_pc3_budget.py -v` copies
the reporter outside the checkout with only its documented tools on PATH,
allocates 24 MiB in a real busy named process, and checks its RSS and interval
CPU. The existing standalone and browser lifecycle tests remain in place.

On a shared builder host, run these tests in a private PID namespace to avoid
other builders' temporary Firefox fixtures contaminating baseline checks:

```sh
unshare --user --map-root-user --pid --fork --mount-proc bash -c '
PYTHONDONTWRITEBYTECODE=1 python3 tools/test-pc3-budget.py -v
PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tools/tests -p "*budget*.py" -v'
```

Firefox launches now use `--no-remote` with a separate temporary profile, so
an existing session cannot absorb the test launch. The profile is removed after
the launched browser exits, including on interruption. Interval CPU sampling and
all existing failure checks remain in place.

`tools/tests/test_pc3_budget_process.py` adds a standalone 32 MiB allocation and
CPU-load check. Run it with the private PID namespace command above on shared
builders. No the test machine measurements are claimed. The compositor CPU limit in
[budgets](budgets.md) is 1.0% of one core within the session CPU target above.

SIGINT/SIGTERM also interrupt the CPU sample immediately: the reporter reaps its
tracked sampler and browser and removes the CPU report and temporary profile.
The regression suite exercises a real 600-second CPU sampler, sends SIGTERM,
and verifies exit within two seconds with no live child or temporary artifact.

The interval sampler retains full executable names from `/proc` argv[0], with
kernel process names as a fallback for interpreted apps that name themselves.
Both `--sample 5` and `--sample=5` select a five-second CPU interval; `--idle=0`
and fractional nonnegative idle durations are accepted for diagnostics. The
tracked sampler and isolated Firefox profile use the existing cleanup path.

Additional regression tests use real sleeping and busy processes outside a Git
checkout: `python3 -B -m unittest discover -s tools/tests -p test_budget_interval.py`.
On a shared builder, run the tests inside a private PID namespace to avoid
counting other builders' Firefox fixtures as an active baseline browser:
`unshare --user --map-root-user --pid --fork --mount-proc python3 -B -m unittest discover -s tools/tests -p '*budget*.py'`.

BL84 helper-accounting regression: `python3 tools/test-pc3-budget.py` also
launches a real Firefox-named parent and a 24 MiB Web Content child, then checks
that the standalone report includes the child allocation and browser note.

BL84 descendant/empty-snapshot fixes published in `0e84e799a`: post-merge
validation passed six reporter tests and eighteen standalone budget tests in a
private PID namespace (24 total). No the test machine measurements were performed.

Additional real-process tree, sleeping-process RSS and Firefox helper checks:
`python3 -m unittest discover -s tools/tests -p test_budget_process_tree.py -v`.
