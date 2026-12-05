#!/usr/bin/env python3
"""BL663's existing #hex exceptions, independent of shifting source line numbers.

Exception budgets are multisets of (path, exact source line). Moving a known
statement preserves its exception; adding a duplicate or changing the statement
requires a new exception. Documentation-only // lines follow the push lint's
policy. The existing baseline is read without rewriting or expanding it.
"""
from collections import Counter
from pathlib import Path
import argparse
import re
import sys

PATTERN = re.compile(r"#(?:121110|1a1918|f05a38|3c231d)", re.IGNORECASE)


def scan(root):
    records = []
    for directory in ("apps", "shell", "compositor/src", "crates"):
        base = root / directory
        if not base.exists():
            continue
        for path in sorted(base.rglob("*.rs")):
            relative = path.relative_to(root)
            if any(part in ("target", "tests", "test") for part in relative.parts):
                continue
            for number, text in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                if not text.lstrip().startswith("//") and PATTERN.search(text):
                    records.append((relative.as_posix(), number, text))
    return records


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("root", type=Path)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("--update-baseline", action="store_true")
    args = parser.parse_args()
    try:
        records = scan(args.root)
        if args.update_baseline:
            args.baseline.write_text("".join(f"{path}:{line}:{text}\n" for path, line, text in records), encoding="utf-8")
            print(f"Updated BL663 context baseline: {len(records)} code lines")
            return 0
        allowed = Counter()
        for entry in args.baseline.read_text(encoding="utf-8").splitlines():
            match = re.match(r"^(.*?\.rs):\d+:(.*)$", entry)
            if match and not match[2].lstrip().startswith("//"):
                allowed[(match[1], match[2])] += 1
        new = []
        for path, line, text in records:
            key = (path, text)
            if allowed[key]:
                allowed[key] -= 1
            else:
                new.append(f"{path}:{line}:{text}")
        if new:
            print("FAIL: new banned warm hex code contexts:", file=sys.stderr)
            print("\n".join(new), file=sys.stderr)
            return 1
        print(f"PASS: BL663 existing code contexts preserved ({len(records)} matched lines)")
        return 0
    except (OSError, UnicodeError) as error:
        print(f"FAIL: BL663 could not read source/baseline: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
