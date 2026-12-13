#!/usr/bin/env python3
"""BL9011: the cargo scope of a re-check after a rebase that moved main.

  sk-push-scope.py < files      the changed files of the push (one per line), run from the workspace root
  prints  `-p a -p b ...`       the workspace packages that own those files and every workspace package that depends on one of them (path
                                dependencies, dev and build dependencies included, `workspace = true` ones resolved), or
  prints  `--workspace`         when a file belongs to no package (the root Cargo.toml and Cargo.lock, protocols/, design/, .cargo/ ...) or
                                the manifests cannot be read: a scope that cannot be proven small is the whole workspace.

A re-check needs no more: the push's own packages compile against whatever main brought in below them (cargo builds the dependencies), and the
packages above them are where a change of the push can break what main added. Packages that neither contain nor depend on the push were green on
main and are untouched by it. The FIRST check of a push stays the full scope sk-push chose (the whole workspace, or the leaf crates).
"""
import glob
import os
import sys

try:
    import tomllib
except ImportError:  # Python older than 3.11: the whole workspace is always a correct answer
    print("--workspace")
    sys.exit(0)


def load(path):
    with open(path, "rb") as f:
        return tomllib.load(f)


def main():
    files = [l.strip() for l in sys.stdin if l.strip()]
    try:
        root = load("Cargo.toml")
    except Exception:
        print("--workspace")
        return
    ws = root.get("workspace", {})
    excluded = {os.path.normpath(e) for e in ws.get("exclude", [])}
    dirs = []
    for m in ws.get("members", []):
        found = sorted(glob.glob(m)) if any(c in m for c in "*?[") else [m]
        for d in found:
            d = os.path.normpath(d)
            if d not in excluded and os.path.isfile(os.path.join(d, "Cargo.toml")) and d not in dirs:
                dirs.append(d)
    if root.get("package"):
        dirs.append(".")
    ws_paths = {n: s["path"] for n, s in ws.get("dependencies", {}).items() if isinstance(s, dict) and "path" in s}
    names, deps = {}, {}
    for d in dirs:
        try:
            man = load(os.path.join(d, "Cargo.toml"))
        except Exception:
            print("--workspace")
            return
        names[d] = man.get("package", {}).get("name")
        tables = [man.get(k, {}) for k in ("dependencies", "dev-dependencies", "build-dependencies")]
        for tgt in man.get("target", {}).values():
            tables += [tgt.get(k, {}) for k in ("dependencies", "dev-dependencies", "build-dependencies")]
        found = set()
        for t in tables:
            for n, spec in t.items():
                if not isinstance(spec, dict):
                    continue
                p = spec.get("path") or (ws_paths.get(n) if spec.get("workspace") else None)
                if p:
                    found.add(os.path.normpath(os.path.join(d, p)))
        deps[d] = found
    if not dirs or any(n is None for n in names.values()):
        print("--workspace")
        return
    owners = set()
    for f in files:
        f = os.path.normpath(f)
        hit = [d for d in dirs if d != "." and (f == d or f.startswith(d + os.sep))]
        if not hit:
            print("--workspace")
            return
        owners.add(max(hit, key=len))
    scope = set(owners)
    grew = True
    while grew:  # everything that depends on one of them, transitively
        grew = False
        for d in dirs:
            if d not in scope and deps.get(d, set()) & scope:
                scope.add(d)
                grew = True
    print(" ".join("-p " + names[d] for d in sorted(scope, key=lambda d: names[d])))


if __name__ == "__main__":
    main()
