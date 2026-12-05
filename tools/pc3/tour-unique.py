#!/usr/bin/env python3
"""BL1818: no two captures of a screen tour may be byte-identical (a step that opened nothing captures the previous screen again, which is
how 02-hub became a second desktop). Usage: tour-unique.py DIR   (exit 1 and name the duplicates, else 0)."""
import hashlib
import sys
from pathlib import Path


def duplicates(directory):
    seen = {}
    for p in sorted(Path(directory).glob("*.png")):
        seen.setdefault(hashlib.sha256(p.read_bytes()).hexdigest(), []).append(p.name)
    return [names for names in seen.values() if len(names) > 1]


if __name__ == "__main__":
    dups = duplicates(sys.argv[1])
    for names in dups:
        print("identical captures: " + ", ".join(names))
    sys.exit(1 if dups else 0)
