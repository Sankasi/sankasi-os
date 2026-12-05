#!/usr/bin/env python3
"""BL4456: the 5/5 loop's score history, one row per screen per review run.

astra (Codex) scores every screen of a tour; two runs only compare when they score the SAME screens and each screen is set against its
own earlier score (a per-app average over a different set of screens moves by a point on noise alone). This keeps that history:

  review-history.py merge   REVIEW.md --run RUN [--build GHASH] [--set apps|core] [--history FILE]
      adds the run's per-screen scores (lines "**NN. <file>.png - <title> - S/5**") to the history TSV (a run merged again is replaced)
  review-history.py report  --run RUN [--history FILE] [--manifest FILE] [--backlog docs/backlog.md --repo DIR]
      per-screen deltas against each screen's previous score: improved, regressed, unchanged, first scores, manifest screens not scored;
      per app the count of screens up and down (never a set average); with --backlog, the rows marked [~] done-pending after the run's
      build, which the next run re-scores
  review-history.py context [--history FILE] [--manifest FILE]
      the previous score of every screen, for astra's prompt ("score each screen against its own last score and say why it moved")

The screen key is the capture's file name without its tour index and extension (01-sankasi-calendar-next.png -> sankasi-calendar-next),
so a screen keeps its key when apps are added to the tour. History columns: run, build, set, screen, score, title.
"""
import argparse
import os
import re
import subprocess
import sys

DEFAULT_HISTORY = "/srv/sankasi/design-review/score-history.tsv"
HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_MANIFEST = os.path.join(HERE, "tour-manifest.tsv")
COLUMNS = ["run", "build", "set", "screen", "score", "title"]
# "**01. 01-sankasi-calendar-next.png — Calendar, month view — 3/5**" (em or en dash, or a hyphen; scores like 2.5)
LINE = re.compile(r"^\*\*\s*\d+\.\s*(?P<file>[^\s*]+?\.png)\s*[—–-]+\s*(?P<title>.*?)\s*[—–-]+\s*(?P<score>\d+(?:\.\d+)?)\s*/\s*5\s*\*\*")


def screen_key(filename):
    base = os.path.basename(filename)
    base = re.sub(r"\.png$", "", base)
    return re.sub(r"^\d+-", "", base)


def parse_review(text):
    """[(screen, score, title)] in the review's order."""
    out = []
    for line in text.splitlines():
        m = LINE.match(line.strip())
        if m:
            out.append((screen_key(m.group("file")), float(m.group("score")), m.group("title").strip()))
    return out


def read_history(path):
    rows = []
    if not os.path.exists(path):
        return rows
    with open(path, encoding="utf-8") as f:
        for i, line in enumerate(f):
            parts = line.rstrip("\n").split("\t")
            if i == 0 and parts[:2] == COLUMNS[:2]:
                continue
            if len(parts) >= 5:
                parts += [""] * (6 - len(parts))
                rows.append(dict(zip(COLUMNS, parts)))
    return rows


def write_history(path, rows):
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    tmp = path + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        f.write("\t".join(COLUMNS) + "\n")
        for r in rows:
            f.write("\t".join(str(r[c]).replace("\t", " ") for c in COLUMNS) + "\n")
    os.replace(tmp, path)


def read_manifest(path):
    """[(screen, app, state)] in the tour's order."""
    out = []
    if not path or not os.path.exists(path):
        return out
    with open(path, encoding="utf-8") as f:
        for line in f:
            if not line.strip() or line.startswith("#"):
                continue
            parts = line.rstrip("\n").split("\t")
            if len(parts) >= 3:
                out.append((parts[0], parts[1], parts[2]))
    return out


def fmt(score):
    return ("%g" % float(score))


def merge(args):
    with open(args.review, encoding="utf-8") as f:
        scored = parse_review(f.read())
    if not scored:
        sys.exit("review-history: no per-screen scores in %s" % args.review)
    rows = [r for r in read_history(args.history) if not (r["run"] == args.run and r["set"] == args.set)]
    for screen, score, title in scored:
        rows.append({"run": args.run, "build": args.build or "", "set": args.set, "screen": screen, "score": fmt(score), "title": title})
    write_history(args.history, rows)
    print("review-history: %d screens of %s (%s) merged into %s" % (len(scored), args.run, args.set, args.history))


def runs_in_order(rows):
    seen = []
    for r in rows:
        if r["run"] not in seen:
            seen.append(r["run"])
    return seen


def previous_scores(rows, run):
    """screen -> (score, run) of the latest run before `run` that scored it."""
    order = runs_in_order(rows)
    if run not in order:
        sys.exit("review-history: no run %s in the history" % run)
    before = order[: order.index(run)]
    prev = {}
    for r in rows:
        if r["run"] in before:
            prev[r["screen"]] = (float(r["score"]), r["run"])
    return prev


def app_of(screen, manifest):
    for s, app, _ in manifest:
        if s == screen:
            return app
    m = re.match(r"^(sankasi-[a-z]+(?:-(?:viewer|monitor))?)", screen)
    return m.group(1) if m else screen


def pending_since(backlog, repo, build):
    """Rows marked [~] done-pending <hash> whose commit is not in `build` (they landed after the reviewed build)."""
    out = []
    if not backlog or not os.path.exists(backlog) or not build:
        return out
    b = build[1:] if build.startswith("g") else build
    with open(backlog, encoding="utf-8") as f:
        for line in f:
            m = re.match(r"^- \[~\] (BL\d+) \(([^)]*)\).*done-pending ([0-9a-f]{7,40})", line)
            if not m:
                continue
            row, area, h = m.group(1), m.group(2), m.group(3)
            r = subprocess.run(["git", "-C", repo or ".", "merge-base", "--is-ancestor", h, b], capture_output=True)
            if r.returncode == 1:
                out.append((row, area, h))
    return out


def report(args):
    rows = read_history(args.history)
    this = [r for r in rows if r["run"] == args.run]
    if not this:
        sys.exit("review-history: no run %s in %s" % (args.run, args.history))
    prev = previous_scores(rows, args.run)
    manifest = read_manifest(args.manifest)
    improved, regressed, same, first = [], [], [], []
    for r in this:
        s = float(r["score"])
        if r["screen"] not in prev:
            first.append((r["screen"], s, r["title"]))
            continue
        p, prun = prev[r["screen"]]
        item = (r["screen"], p, s, prun, r["title"])
        (improved if s > p else regressed if s < p else same).append(item)
    scored = {r["screen"] for r in this}
    missing = [s for s, _, _ in manifest if s not in scored and any(r["set"] == "apps" for r in this)]
    build = this[0]["build"]
    out = ["# Review deltas: %s%s" % (args.run, " (build %s)" % build if build else ""), ""]
    out.append("Each screen against its own previous score; no set averages (the sets differ run to run).")
    out.append("")

    def section(name, items, line):
        out.append("## %s (%d)" % (name, len(items)))
        for it in items:
            out.append(line(it))
        out.append("")

    section("Improved", sorted(improved, key=lambda t: t[1] - t[2]), lambda t: "- %s: %s -> %s (+%s, since %s) %s" % (t[0], fmt(t[1]), fmt(t[2]), fmt(t[2] - t[1]), t[3], t[4]))
    section("Regressed", sorted(regressed, key=lambda t: t[2] - t[1]), lambda t: "- %s: %s -> %s (%s, since %s) %s" % (t[0], fmt(t[1]), fmt(t[2]), fmt(t[2] - t[1]), t[3], t[4]))
    section("Unchanged", same, lambda t: "- %s: %s" % (t[0], fmt(t[2])))
    section("First score (no history)", first, lambda t: "- %s: %s %s" % (t[0], fmt(t[1]), t[2]))
    if manifest:
        section("In the manifest, not scored this run", missing, lambda s: "- %s" % s)
    per_app = {}
    for t in improved + regressed + same:
        a = per_app.setdefault(app_of(t[0], manifest), [0, 0, 0])
        a[0 if t[2] > t[1] else 1 if t[2] < t[1] else 2] += 1
    out.append("## Per app (screens up / down / same)")
    for app in sorted(per_app):
        u, d, k = per_app[app]
        out.append("- %s: %d up, %d down, %d same" % (app, u, d, k))
    out.append("")
    pend = pending_since(args.backlog, args.repo, build)
    if args.backlog:
        out.append("## Done-pending after this build: re-score these screens next run (%d)" % len(pend))
        for row, area, h in pend:
            out.append("- %s (%s) %s" % (row, area, h))
        out.append("")
    print("\n".join(out))


def context(args):
    rows = read_history(args.history)
    last = {}
    for r in rows:
        last[r["screen"]] = (r["score"], r["run"], r["title"])
    manifest = read_manifest(args.manifest)
    keys = [s for s, _, _ in manifest] or sorted(last)
    if args.dir:
        # the screens of one capture folder (core, installer, Welcome at scale 2 are not in the apps manifest): exactly the PNGs there
        keys = sorted({screen_key(f) for f in os.listdir(args.dir) if f.endswith(".png")})
    print("Previous score of each screen (score each against its own last score; say what changed when it moves):")
    for k in keys:
        if k in last:
            s, run, title = last[k]
            print("- %s: %s/5 in %s (%s)" % (k, s, run, title))
        else:
            print("- %s: no previous score" % k)


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    m = sub.add_parser("merge")
    m.add_argument("review")
    m.add_argument("--run", required=True)
    m.add_argument("--build", default="")
    m.add_argument("--set", default="apps")
    m.add_argument("--history", default=DEFAULT_HISTORY)
    r = sub.add_parser("report")
    r.add_argument("--run", required=True)
    r.add_argument("--history", default=DEFAULT_HISTORY)
    r.add_argument("--manifest", default=DEFAULT_MANIFEST)
    r.add_argument("--backlog", default="")
    r.add_argument("--repo", default="")
    c = sub.add_parser("context")
    c.add_argument("--history", default=DEFAULT_HISTORY)
    c.add_argument("--manifest", default=DEFAULT_MANIFEST)
    c.add_argument("--dir", default="", help="list the screens of this capture folder instead of the manifest's")
    a = p.parse_args(argv)
    {"merge": merge, "report": report, "context": context}[a.cmd](a)


if __name__ == "__main__":
    main()
