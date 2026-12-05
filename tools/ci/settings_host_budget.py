#!/usr/bin/env python3
"""BL1681: the Settings host stays under 5 MB of code (docs/design/settings-host.md section 4.1).

The host is the list, the search field, the header and the loader: `apps/settings/src/host`. Its contribution to the
release binary is the summed size of the symbols that live in the `host` module of the Settings crate (nm -S on the
release build; the stripped file has no symbols to attribute, but the code sizes are the same). Above the budget the check
fails: a host that grows past it has begun to implement panes.

  settings_host_budget.py --binary target/release/sankasi-settings   # symbol sizes of the host module (nm)
  settings_host_budget.py --stripped-file PATH    # the real artefact: file size of an already stripped binary
  settings_host_budget.py --strip-binary PATH     # strip a copy of PATH, then measure the file size (BL1730)
  settings_host_budget.py --build-host BIN        # cargo build --release the host-only binary BIN, strip it, measure it
  settings_host_budget.py ... --budget-bytes N    # a lower (or higher) budget than the 5 MiB of the spec, for the check's own test
  settings_host_budget.py --size-bytes N          # check a measurement already taken (fixtures)
"""
import argparse
import os
import re
import shutil
import tempfile
import subprocess
import sys

BUDGET_BYTES = 5 * 1024 * 1024
# symbols of the host module: `sankasi_settings::host::...` in demangled form, legacy-mangled `_ZN15sankasi_settings4host`
HOST_SYMBOL = re.compile(r"sankasi_settings::host::|\bsankasi_settings\[[0-9a-f]+\]::host::")


def verdict(size_bytes: int, budget: int = BUDGET_BYTES) -> bool:
    """True when the host is within the budget."""
    return size_bytes <= budget


def host_size_from_nm(nm_output: str) -> int:
    """Sum the sizes of the host module's symbols from `nm -S -C` output (address size type name)."""
    total = 0
    for line in nm_output.splitlines():
        parts = line.split(None, 3)
        if len(parts) < 4 or not HOST_SYMBOL.search(parts[3]):
            continue
        try:
            total += int(parts[1], 16)
        except ValueError:
            pass
    return total


def measure(binary: str) -> int:
    out = subprocess.run(["nm", "-S", "-C", binary], capture_output=True, text=True, check=True).stdout
    return host_size_from_nm(out)


def stripped_size(path: str) -> int:
    """File size of an already stripped binary: the shipped artefact, not a sum of symbol sizes."""
    return os.path.getsize(path)


def strip_and_measure(path: str) -> int:
    """Strip a copy of `path` (the original stays debuggable) and return the copy's file size."""
    with tempfile.TemporaryDirectory() as d:
        copy = os.path.join(d, os.path.basename(path))
        shutil.copy2(path, copy)
        subprocess.run(["strip", copy], check=True)
        return stripped_size(copy)


def build_host(binary: str) -> int:
    """Build the host-only release binary (host, search field, header and loader; no panes), strip it, measure it."""
    subprocess.run(["cargo", "build", "--release", "-p", "sankasi-settings", "--bin", binary, "--no-default-features", "--features", "host-only"], check=True)
    return strip_and_measure(os.path.join(os.environ.get("CARGO_TARGET_DIR", "target"), "release", binary))


def main(argv=None) -> int:
    ap = argparse.ArgumentParser()
    g = ap.add_mutually_exclusive_group(required=True)
    g.add_argument("--binary")
    g.add_argument("--stripped-file")
    g.add_argument("--strip-binary")
    g.add_argument("--build-host")
    ap.add_argument("--budget-bytes", type=int, default=BUDGET_BYTES)
    g.add_argument("--size-bytes", type=int)
    args = ap.parse_args(argv)
    if args.size_bytes is not None:
        size = args.size_bytes
    elif args.stripped_file:
        size = stripped_size(args.stripped_file)
    elif args.strip_binary:
        size = strip_and_measure(args.strip_binary)
    elif args.build_host:
        size = build_host(args.build_host)
    else:
        size = measure(args.binary)
    mb = size / (1024 * 1024)
    print(f"measured {size} bytes ({mb:.2f} MiB)")
    budget = args.budget_bytes
    if verdict(size, budget):
        print(f"PASS: the Settings host is {mb:.2f} MB of code (budget {budget / (1024 * 1024):.2f} MB)")
        return 0
    print(f"FAIL: the Settings host is {mb:.2f} MB of code, over the {budget / (1024 * 1024):.2f} MB budget: it has begun to implement panes")
    return 1


if __name__ == "__main__":
    sys.exit(main())
