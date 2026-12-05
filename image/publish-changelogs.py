#!/usr/bin/env python3
"""Publish the changelog already shipped in each candidate .deb for apt's @CHANGEPATH@."""
import argparse
from email.parser import Parser
import gzip
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import tempfile


def source_path(fields, component):
    binary, version = fields["Package"], fields["Version"]
    source = re.fullmatch(r"([^\s]+)(?:\s+\(([^)]+)\))?", fields.get("Source", binary).strip())
    if source is None:
        raise ValueError("invalid Source field")
    name = source[1]
    version = (source[2] or version).split(":", 1)[-1]
    if not re.fullmatch(r"[a-z0-9][a-z0-9+.-]*", name) or "/" in version:
        raise ValueError("invalid source changelog path")
    prefix = name[:4] if name.startswith("lib") else name[:1]
    return Path(component) / prefix / name / f"{name}_{version}_changelog"


def candidate_debs(repo, component):
    # Backfill the current candidates as well as this invocation's explicit debs.
    # Use the already-generated index, not another scan/decompression of the pool.
    index = repo / "dists/unstable" / component / "binary-amd64/Packages"
    latest = {}
    for stanza in index.read_text().split("\n\n"):
        fields = Parser().parsestr(stanza)
        if not fields.get("Package"):
            continue
        previous = latest.get(fields["Package"])
        if previous is None or subprocess.run(
            ["dpkg", "--compare-versions", fields["Version"], "gt", previous["Version"]]
        ).returncode == 0:
            latest[fields["Package"]] = fields
    return [repo / fields["Filename"] for fields in latest.values()]


def publish(repo, component, deb):
    fields = Parser().parsestr(subprocess.check_output(["dpkg-deb", "-f", str(deb)], text=True))
    # Debug-symbol payloads have no independent release notes; avoid repeatedly
    # decompressing their large symbol trees while backfilling the repository.
    if fields.get("Section", "").split("/")[-1] == "debug" or fields["Package"].endswith(("-dbgsym", "-dbg")):
        return
    destination = repo / "changelogs" / source_path(fields, component)
    if destination.is_file():
        return
    package = fields["Package"]
    choices = {f"usr/share/doc/{package}/{name}": rank for rank, name in
               enumerate(["changelog", "changelog.gz", "changelog.Debian.gz"])}
    selected = None
    process = subprocess.Popen(["dpkg-deb", "--fsys-tarfile", str(deb)], stdout=subprocess.PIPE)
    try:
        with tarfile.open(fileobj=process.stdout, mode="r|") as archive:
            for member in archive:
                name = member.name.removeprefix("./")
                if member.isfile() and name in choices and (selected is None or choices[name] > selected[0]):
                    content = archive.extractfile(member).read()
                    selected = (choices[name], gzip.decompress(content) if name.endswith(".gz") else content)
        while process.stdout.read(65536):
            pass
        if process.wait() != 0:
            raise RuntimeError(f"could not read {deb}")
    finally:
        process.stdout.close()
        if process.poll() is None:
            process.terminate()
            process.wait()
    if selected is None:
        print(f"No changelog published for {fields['Package']}={fields['Version']}: none shipped in the package", file=sys.stderr)
        return
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=destination.parent, delete=False) as output:
        output.write(selected[1])
        temporary = output.name
    os.chmod(temporary, 0o644)
    os.replace(temporary, destination)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apt-dir", type=Path, required=True)
    parser.add_argument("--component", default="main")
    parser.add_argument("debs", nargs="+", type=Path)
    args = parser.parse_args()
    debs = dict.fromkeys(args.debs + candidate_debs(args.apt_dir, args.component))
    for deb in debs:
        publish(args.apt_dir, args.component, deb)


if __name__ == "__main__":
    main()
