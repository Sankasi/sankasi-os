#!/usr/bin/env python3
"""BL2065: legal gate lint for docs/design/fluid.md section 25.

Scans the fluid crates (crates/motion, compositor/src/*fluid*), the shell crates (shell/) and docs/design/fluid.md for
third-party class, material, transition and curve identifiers from tools/legal/fluid-deny-list.txt, and for copied timing
tables. A hit is reported as file:line with the entry that matched and the run fails (exit 1). The deny-list file is excluded.

    tools/ci/check-fluid-legal.py [repo-root]
"""
import re
import sys
from pathlib import Path

DENY = "tools/legal/fluid-deny-list.txt"
SCAN = ["crates/motion", "shell", "docs/design/fluid.md"]
SKIP_DIRS = {"target", ".git", "node_modules"}
TEXT = {".rs", ".md", ".toml", ".json", ".css", ".txt", ".svg", ".xml", ".py", ".sh"}


def load_deny(path):
    out = []
    for raw in Path(path).read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("re:"):
            out.append((line, re.compile(line[3:])))
        else:
            out.append((line, re.compile(r"\b" + re.escape(line) + r"\b")))
    return out


def files(root, deny_file):
    for rel in SCAN:
        p = root / rel
        paths = [p] if p.is_file() else sorted(p.rglob("*")) if p.exists() else []
        for f in paths:
            if f.is_file() and f.suffix in TEXT and not (SKIP_DIRS & set(f.relative_to(root).parts)) and f.resolve() != deny_file.resolve():
                yield f
    # fluid-named compositor sources
    for f in sorted((root / "compositor/src").glob("*fluid*")) if (root / "compositor/src").exists() else []:
        if f.is_file() and f.suffix in TEXT:
            yield f


def scan(root, deny_file=None):
    root = Path(root)
    deny_file = Path(deny_file) if deny_file else root / DENY
    deny = load_deny(deny_file)
    hits, seen = [], set()
    for f in files(root, deny_file):
        if f in seen:
            continue
        seen.add(f)
        for n, text in enumerate(f.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
            for name, rx in deny:
                if rx.search(text):
                    hits.append(f"{f.relative_to(root).as_posix()}:{n}: {name}: {text.strip()[:120]}")
    return hits


def main(argv):
    root = Path(argv[1]) if len(argv) > 1 else Path(__file__).resolve().parents[2]
    hits = scan(root)
    if hits:
        print("BL2065 legal gate: third-party identifiers or copied timing tables (docs/design/fluid.md section 25):")
        print("\n".join("  " + h for h in hits))
        return 1
    print("BL2065 legal gate: PASS (no deny-listed identifiers or copied timing tables)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
