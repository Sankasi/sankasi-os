#!/usr/bin/env python3
"""Render .github/release-template.md for a tag.

Usage: release-notes.py <tag> <iso name> <iso MiB> <debs tarball name>
Prints KEY=VALUE lines for GITHUB_OUTPUT (title, prerelease, latest) and writes the body to out/release-notes.md.

Tag scheme: vMAJOR.MINOR.PATCH[-alpha.N|-beta.N|-rc.N]. Any -alpha/-beta/-rc tag is a pre-release, and
no v0.x tag is ever marked "latest" (v0.x is not stable)."""
import os
import re
import subprocess
import sys

tag, iso, iso_mib, debs = sys.argv[1:5]
m = re.fullmatch(r"v?(\d+)\.(\d+)\.(\d+)(?:-(alpha|beta|rc)(?:\.(\d+))?)?(.*)", tag)
if m:
    major, minor, patch, stage, num, rest = m.groups()
    title = f"Sankasi OS {major}.{minor}.{patch}"
    if stage:
        title += f" {'RC' if stage == 'rc' else stage.capitalize()}" + (f" {num}" if num else "")
    if rest:
        title += f" ({rest.lstrip('-+.')})"
    prerelease = bool(stage) or bool(rest)
    latest = not prerelease and major != "0"
else:
    major, stage, title, prerelease, latest = None, None, f"Sankasi OS {tag}", True, False


def git(*args):
    r = subprocess.run(["git", *args], capture_output=True, text=True)
    return r.stdout.strip() if r.returncode == 0 else ""


# previous release tag: the newest v* tag before this commit
previous = git("describe", "--tags", "--abbrev=0", "--match", "v*", "HEAD^")
rng = f"{previous}..HEAD" if previous else "HEAD"
log = git("log", "--no-merges", "--pretty=format:- %s (%h)", rng).splitlines()
limit = 60
changes = "\n".join(log[:limit]) if log else "- No changes."
if len(log) > limit:
    changes += f"\n- ...and {len(log) - limit} more commits"
if not previous:
    changes = "First release.\n\n" + changes

server = os.environ.get("GITHUB_SERVER_URL", "https://github.com")
repo = os.environ.get("GITHUB_REPOSITORY", "Sankasi/sankasi-os")
values = {
    "TAG": tag,
    "TITLE": title,
    "STAGE": {"alpha": "alpha", "beta": "beta", "rc": "release candidate"}.get(stage or "", "release"),
    "ISO": iso,
    "ISO_MIB": iso_mib,
    "DEBS": debs,
    "DOWNLOAD_URL": f"{server}/{repo}/releases/download/{tag}",
    "PREVIOUS": previous or "the start of the project",
    "CHANGES": changes,
    "COMMIT": git("rev-parse", "--short=12", "HEAD"),
    "RUN_URL": f"{server}/{repo}/actions/runs/{os.environ.get('GITHUB_RUN_ID', '')}",
}
body = open(".github/release-template.md").read()
for k, v in values.items():
    body = body.replace("{{" + k + "}}", v)
os.makedirs("out", exist_ok=True)
open("out/release-notes.md", "w").write(body)
print(f"title={title}")
print(f"prerelease={'true' if prerelease else 'false'}")
print(f"latest={'true' if latest else 'false'}")
