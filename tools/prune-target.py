#!/usr/bin/python3
"""BL3477: prune the stale unit directories of a cargo target directory.

With cargo's new build-dir layout every compilation unit lives in `<target>/<profile>/build/<package>/<hash>/` (its `fingerprint/`,
`out/` and the artefacts). The hash is the unit's metadata, and it changes whenever anything the unit depends on changes in a way
that matters to cargo: a dependency added to or removed from the package or to any package below it, a feature set, the rust
version, the profile or flags (not the source: an edited source rebuilds in place). In this monorepo a dependency or feature changes
somewhere in the graph several times a day, and each time every unit of the package gets a NEW directory while the old one stays for
ever: after three days the compositor's 460 test targets had 20 generations, 9167 directories, about 300 MB each.

What it removes:
- `<profile>/incremental/<crate>-<hash>/` that nothing has written to for MIN_AGE_HOURS (the default, and where the space is: 43 GB of the
  45 GB of the WS1 prepush target). A removed one is only rebuilt, never a loss.
- with `--units` also the stale `<profile>/build/<package>/<hash>/` unit directories: the newest KEEP of each unit (the same set of
  fingerprint names) stays, older ones go when they are older than MIN_AGE_HOURS. Those are small (3 GB for 14338 of them) and a unit
  whose hash legitimately alternates (two tools building one target with different features) could lose a live one, so it is opt-in.
It never touches a target a cargo is using: it takes the build lock (`.cargo-build-lock` and `.cargo-lock`) exclusively without waiting and
skips the target if it cannot. `--dry-run` only reports and needs no lock. A target can hold several profiles (debug, release): each is done.

usage: prune-target.py TARGET_DIR [--min-age-hours H] [--units [--keep N]] [--dry-run]
"""
import argparse
import fcntl
import os
import shutil
import sys
import time


def size_of(path):
    total = 0
    for root, _dirs, files in os.walk(path, onerror=lambda e: None):
        for f in files:
            try:
                total += os.lstat(os.path.join(root, f)).st_size
            except OSError:
                pass
    return total


def unit_key_and_time(hashdir):
    """The unit's identity (its fingerprint names) and when it was last built (newest fingerprint file), or None for a stray directory."""
    fp = os.path.join(hashdir, "fingerprint")
    try:
        names = sorted(f for f in os.listdir(fp) if f.endswith(".json"))
    except OSError:
        return None
    if not names:
        return None
    newest = 0.0
    for n in names:
        try:
            newest = max(newest, os.stat(os.path.join(fp, n)).st_mtime)
        except OSError:
            pass
    return tuple(names), newest


def prune_profile_build(build, keep, min_age, dry):
    now = time.time()
    removed = []
    for pkg in sorted(os.listdir(build)):
        pdir = os.path.join(build, pkg)
        if not os.path.isdir(pdir):
            continue
        groups = {}
        for h in os.listdir(pdir):
            hdir = os.path.join(pdir, h)
            if not os.path.isdir(hdir):
                continue
            ident = unit_key_and_time(hdir)
            if ident is None:
                continue
            groups.setdefault(ident[0], []).append((ident[1], hdir))
        for key, dirs in groups.items():
            dirs.sort(reverse=True)
            for t, hdir in dirs[keep:]:
                if now - t < min_age * 3600:
                    continue
                removed.append(hdir)
    freed = 0
    for hdir in removed:
        s = size_of(hdir)
        freed += s
        if not dry:
            shutil.rmtree(hdir, ignore_errors=True)
    return len(removed), freed


def prune_incremental(inc, keep, min_age, dry):
    """`incremental/<crate>-<hash>/`: the hash is the unit's, so a unit whose metadata changed leaves its old directory behind (cargo only
    cleans the sessions inside one). A directory nothing has written to for MIN_AGE_HOURS is such a leftover. (No "newest per crate":
    one crate name has several live units, the library, its binaries and its unit tests.)"""
    now = time.time()
    removed, freed = 0, 0
    for d in os.listdir(inc):
        p = os.path.join(inc, d)
        if not os.path.isdir(p):
            continue
        newest = os.stat(p).st_mtime
        try:
            for s in os.listdir(p):
                newest = max(newest, os.stat(os.path.join(p, s)).st_mtime)
        except OSError:
            pass
        if now - newest < min_age * 3600:
            continue
        freed += size_of(p)
        removed += 1
        if not dry:
            shutil.rmtree(p, ignore_errors=True)
    return removed, freed


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("target")
    ap.add_argument("--keep", type=int, default=1)
    ap.add_argument("--min-age-hours", type=float, default=6.0)
    ap.add_argument("--units", action="store_true", help="also prune the stale build/<package>/<hash> unit directories")
    ap.add_argument("--dry-run", action="store_true")
    a = ap.parse_args()
    total_n, total_b = 0, 0
    for profile in sorted(os.listdir(a.target)):
        pdir = os.path.join(a.target, profile)
        build = os.path.join(pdir, "build")
        if not os.path.isdir(build) and not os.path.isdir(os.path.join(pdir, "incremental")):
            continue
        # a cargo running in this target holds its build lock (`.cargo-build-lock` in the new layout, `.cargo-lock` in the old): then nothing
        # here is touched. A dry run changes nothing and needs no lock.
        fds = []
        busy = False
        if not a.dry_run:
            for name in (".cargo-build-lock", ".cargo-lock"):
                lock = os.path.join(pdir, name)
                if not os.path.exists(lock):
                    continue
                fd = os.open(lock, os.O_RDWR)
                try:
                    fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    fds.append(fd)
                except OSError:
                    os.close(fd)
                    busy = True
                    break
        if busy:
            print(f"{pdir}: a cargo is using it, skipped")
            for fd in fds:
                os.close(fd)
            continue
        try:
            n, b = prune_profile_build(build, a.keep, a.min_age_hours, a.dry_run) if (a.units and os.path.isdir(build)) else (0, 0)
            inc = os.path.join(pdir, "incremental")
            if os.path.isdir(inc):
                n2, b2 = prune_incremental(inc, a.keep, a.min_age_hours, a.dry_run)
                n, b = n + n2, b + b2
            print(f"{pdir}: {'would remove' if a.dry_run else 'removed'} {n} stale unit directories, {b / 1e9:.1f} GB")
            total_n, total_b = total_n + n, total_b + b
        finally:
            for fd in fds:
                os.close(fd)
    print(f"total: {total_n} directories, {total_b / 1e9:.1f} GB")


if __name__ == "__main__":
    sys.exit(main())
