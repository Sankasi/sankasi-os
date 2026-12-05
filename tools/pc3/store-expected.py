#!/usr/bin/env python3
"""What the App Store should show, computed from the files alone (not from the Store's code), for the AS1/AS2/AS5 PC3 checks.

  store-expected.py            -> JSON on stdout:
    dep11:   {package: {"name": str, "summary": str, "categories": [raw], "shots": int, "icon": str|None, "origin": str}}  (order = file order)
    dep11_order: [package, ...]            first occurrence per package, Type: desktop-application only
    sankasi: {package: version}            newest version of every non-debug, non-library package of the sankasi.sources index
    sankasi_summary: {package: str}
The DEP-11 reader is a separate, simple line scanner (the Store's own is Rust); the sankasi index name is derived from the
sources file the way apt names its list files.
"""
import gzip
import json
import os
import subprocess
import sys

YAML_DIRS = ["/var/lib/swcatalog/yaml", "/usr/share/swcatalog/yaml", "/var/lib/app-info/yaml", "/usr/share/app-info/yaml"]


def unq(v):
    v = v.strip()
    if len(v) >= 2 and v[0] == v[-1] and v[0] in "'\"":
        return v[1:-1]
    return v


def dep11():
    out, order, seen = {}, [], set()
    for d in YAML_DIRS:
        try:
            names = sorted(os.listdir(d))
        except OSError:
            continue
        for fn in names:
            if not (fn.endswith(".yml.gz") or fn.endswith(".yml")):
                continue
            op = gzip.open if fn.endswith(".gz") else open
            with op(os.path.join(d, fn), "rt", encoding="utf-8", errors="replace") as f:
                phase, origin, doc, top = 0, "debian", None, ""

                def finish():
                    if doc and doc.get("type") == "desktop-application" and doc.get("package") and doc.get("name"):
                        p = doc["package"]
                        if p not in seen:
                            seen.add(p)
                            order.append(p)
                            out[p] = {k: doc.get(k) for k in ("name", "summary", "categories", "shots", "icon", "origin")}
                for line in f:
                    line = line.rstrip("\n")
                    if line == "---":
                        if phase == 2:
                            finish()
                        phase = min(phase + 1, 2)
                        doc, top = {"categories": [], "shots": 0, "icon": None, "origin": origin, "_w": []}, ""
                        continue
                    if phase == 1:
                        if line.startswith("Origin:"):
                            origin = unq(line[7:])
                        continue
                    if phase != 2 or not line.strip():
                        continue
                    ind = len(line) - len(line.lstrip(" "))
                    t = line.strip()
                    if ind == 0 and not t.startswith("-"):
                        k, _, v = t.partition(":")
                        top = k
                        doc["origin"] = origin
                        if k == "Type": doc["type"] = unq(v)
                        elif k == "Package": doc["package"] = unq(v)
                    elif top in ("Name", "Summary") and ind == 2 and t.startswith("C:"):
                        doc[top.lower()] = unq(t[2:])
                    elif top == "Categories" and t.startswith("- "):
                        doc["categories"].append(unq(t[2:]))
                    elif top == "Screenshots" and t.startswith("- ") and ind <= 0:
                        doc["shots"] += 1
                    elif top == "Icon":
                        if t.startswith("- name:"): doc["_w"].append([unq(t[7:]), 0])
                        elif t.startswith("width:") and doc["_w"]: doc["_w"][-1][1] = int(t[6:].strip() or 0)
                        elif t.startswith("stock:") and not doc["icon"]: doc["_stock"] = unq(t[6:])
                        # chosen at the end of the document
                    if doc.get("_w"):
                        w64 = [n for n, w in doc["_w"] if w == 64]
                        doc["icon"] = (w64 or [doc["_w"][0][0]])[0]
                    elif doc.get("_stock"):
                        doc["icon"] = doc["_stock"]
                if phase == 2:
                    finish()
    return out, order


def sankasi():
    vers, summ = {}, {}
    try:
        src = open("/etc/apt/sources.list.d/sankasi.sources").read()
    except OSError:
        return vers, summ
    for st in src.split("\n\n"):
        f = {}
        for l in st.splitlines():
            if ":" in l:
                k, _, v = l.partition(":")
                f[k.strip().lower()] = v.strip()
        if f.get("enabled", "yes").lower() == "no" or "deb" not in f.get("types", "").split() or "uris" not in f:
            continue
        for uri in f["uris"].split():
            host = uri.split("://", 1)[-1].rstrip("/").replace("/", "_")
            for suite in f.get("suites", "").split():
                for comp in f.get("components", "main").split():
                    path = "/var/lib/apt/lists/%s_dists_%s_%s_binary-amd64_Packages" % (host, suite.replace("/", "_"), comp)
                    try:
                        text = open(path, encoding="utf-8", errors="replace").read()
                    except OSError:
                        try:
                            text = gzip.open(path + ".gz", "rt", encoding="utf-8", errors="replace").read()
                        except OSError:
                            continue
                    for stanza in text.split("\n\n"):
                        p = v = sec = d = ""
                        for l in stanza.splitlines():
                            if l.startswith("Package:"): p = l[8:].strip()
                            elif l.startswith("Version:"): v = l[8:].strip()
                            elif l.startswith("Section:"): sec = l[8:].strip()
                            elif l.startswith("Description:"): d = l[12:].strip()
                        if not p or not v or p.endswith("-dbgsym") or sec in ("libs", "debug"):
                            continue
                        if p not in vers or subprocess.run(["dpkg", "--compare-versions", v, "gt", vers[p]]).returncode == 0:
                            vers[p] = v
                            summ[p] = d
    return vers, summ


if __name__ == "__main__":
    d, order = dep11()
    sv, ss = sankasi()
    json.dump({"dep11": d, "dep11_order": order, "sankasi": sv, "sankasi_summary": ss}, sys.stdout)
