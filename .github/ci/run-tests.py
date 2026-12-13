#!/usr/bin/env python3
"""Run the workspace tests with cargo-nextest in batches that fit a hosted runner's disk.

The workspace has about 900 test targets; linking all of them at once needs more than the ~50 GB a
GitHub-hosted runner has free. Each batch builds and runs up to BATCH test targets (whole packages,
or slices of a package's --test targets), then deletes the test executables it linked before the next
batch. Dependencies stay built, so a batch costs little more than its own links.

Tests listed in .github/known-test-failures.txt are skipped (a nextest filterset, passed as the ci profile's default-filter):
  <test name>                 skip that test name in every test binary
  <binary id> <test name>     skip it in one binary only (binary id as nextest prints it)

TEST_SHARD=i/N runs every N-th batch (the CI matrix); TEST_BATCHES=7-9 runs only those batches.
Vendored crates under third_party/ are not tested here.

Profile "ci" (.config/nextest.toml): per-test timeout, one retry, JUnit report. Every batch's report is
kept as target/nextest/ci/junit-<n>.xml for .github/ci/junit-summary.py."""
import json
import os
import shutil
import subprocess
import sys
import time

BATCH = int(os.environ.get("TEST_BATCH_TARGETS", "150"))
# TEST_BATCHES: run only these batches, e.g. "7-9" or "2,5" (empty: all)
ONLY = os.environ.get("TEST_BATCHES", "").strip()
# TEST_SHARD "i/N": run every N-th batch starting at i (for a CI matrix of N parallel jobs)
SHARD = os.environ.get("TEST_SHARD", "").strip()
SKIP_FILE = os.environ.get("SKIP_FILE", ".github/known-test-failures.txt")
target_dir = os.environ.get("CARGO_TARGET_DIR", "target")


def skip_expr():
    parts = []
    if os.path.exists(SKIP_FILE):
        for line in open(SKIP_FILE):
            line = line.split("#", 1)[0].strip()
            if not line:
                continue
            if any(c.isspace() for c in line):
                binary, name = line.split(None, 1)
                parts.append(f"(binary_id(={binary}) & test(={name.strip()}))")
            else:
                parts.append(f"test(={line})")
    print(f"Skipping {len(parts)} known-failing test(s) from {SKIP_FILE}", flush=True)
    return f"not ({' | '.join(parts)})" if parts else None


meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"],
                                 check=True, capture_output=True, text=True).stdout)
members = set(meta["workspace_members"])

# work items: (package, [selection args], number of test targets)
items = []
for p in sorted(meta["packages"], key=lambda p: p["name"]):
    if p["id"] not in members:
        continue
    # vendored upstream crates (compositor/third_party) are tested upstream; their own unit tests
    # assume feature combinations this workspace never builds
    if "/third_party/" in p["manifest_path"]:
        continue
    kinds = [k for t in p["targets"] for k in t["kind"]]
    unit = []
    if any(k in ("lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro") for k in kinds):
        unit.append("--lib")
    if "bin" in kinds:
        unit.append("--bins")
    tests = sorted(t["name"] for t in p["targets"] if "test" in t["kind"] and t.get("test", True))
    if unit:
        items.append((p["name"], unit, len(unit)))
    for i in range(0, len(tests), BATCH):
        chunk = tests[i:i + BATCH]
        items.append((p["name"], [a for t in chunk for a in ("--test", t)], len(chunk)))

# greedy batches; a batch only mixes packages through whole-package selections (-p A -p B --lib --bins --test ...)
batches, cur, n = [], [], 0
for it in items:
    if cur and n + it[2] > BATCH:
        batches.append(cur)
        cur, n = [], 0
    cur.append(it)
    n += it[2]
if cur:
    batches.append(cur)

def wanted(i):
    if SHARD:
        k, n = (int(x) for x in SHARD.split("/"))
        if (i - 1) % n != k - 1:
            return False
    if not ONLY:
        return True
    for part in ONLY.split(","):
        a, _, b = part.strip().partition("-")
        if int(a) <= i <= int(b or a):
            return True
    return False


def executables():
    out = {}
    if os.path.isdir(deps_dir):
        for e in os.scandir(deps_dir):
            if "." not in e.name and e.is_file(follow_symlinks=False) and os.access(e.path, os.X_OK):
                st = e.stat(follow_symlinks=False)
                out[e.path] = (st.st_mtime_ns, st.st_size)
    return out


expr = skip_expr()
# BL9060: the skip list (1300+ exact "binary + test" pairs) no longer fits in one -E argument (the kernel's 128 KiB per-argument
# limit: "Argument list too long"), so it goes in as the ci profile's default-filter of a generated copy of .config/nextest.toml
skip_config = os.path.join(target_dir, "nextest-ci-skip.toml")
if expr:
    assert "\'\'\'" not in expr
    base = open(".config/nextest.toml").read()
    assert "[profile.ci]\n" in base
    os.makedirs(target_dir, exist_ok=True)
    with open(skip_config, "w") as f:
        f.write(base.replace("[profile.ci]\n", "[profile.ci]\ndefault-filter = \'\'\'" + expr + "\'\'\'\n", 1))
launcher = ["mold", "-run"] if shutil.which("mold") else []
junit_dir = os.path.join(target_dir, "nextest", "ci")
deps_dir = os.path.join(target_dir, "debug", "deps")
failed_batches = []
print(f"{sum(i[2] for i in items)} test targets in {len(batches)} batches of up to {BATCH}", flush=True)

for bi, batch in enumerate(batches, 1):
    if not wanted(bi):
        continue
    args = []
    for pkg in dict.fromkeys(i[0] for i in batch):
        args += ["-p", pkg]
    for it in batch:
        for a in it[1]:
            # --lib / --bins may be given once per command (they apply to every -p package)
            if a in ("--lib", "--bins") and a in args:
                continue
            args.append(a)
    pkgs = ", ".join(dict.fromkeys(i[0] for i in batch))
    print(f"::group::batch {bi}/{len(batches)}: {pkgs} ({sum(i[2] for i in batch)} targets)", flush=True)
    start = time.time()
    before = executables()
    cmd = launcher + ["cargo", "nextest", "run", "--locked", "--profile", "ci", "--no-fail-fast", *args]
    if expr:
        cmd += ["--config-file", skip_config]
    rc = subprocess.run(cmd).returncode
    print("::endgroup::", flush=True)
    if os.path.exists(os.path.join(junit_dir, "junit.xml")):
        os.replace(os.path.join(junit_dir, "junit.xml"), os.path.join(junit_dir, f"junit-{bi}.xml"))
    # rc 4 = no tests to run after filtering; anything else non-zero is a failure
    if rc not in (0, 4):
        failed_batches.append(bi)
        print(f"::error::batch {bi} ({pkgs}) failed (exit {rc})", flush=True)
    # delete the test executables this batch linked or relinked (deps/<name>-<hash>); libraries stay
    freed = removed = 0
    for path, (mt, size) in executables().items():
        if before.get(path, (None,))[0] != mt:
            freed += size
            removed += 1
            os.remove(path)
    du = shutil.disk_usage(target_dir)
    print(f"batch {bi}: exit {rc}, {time.time() - start:.0f}s, removed {removed} executables ({freed >> 20} MiB), "
          f"disk free {du.free >> 30} GiB", flush=True)
    subprocess.run(["du", "-sh", deps_dir, os.path.join(target_dir, "debug", "build")])

sys.exit(1 if failed_batches else 0)
