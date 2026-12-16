#!/usr/bin/env python3
"""BL4422: flatten the Sankasi app icon tiles (owner rule: flat, no gloss; astra review 4 Dec 17:39: "glossy folders, metallic gears").

A tile keeps its squircle and its two-stop `base` colour gradient (astra: flat colour gradients on icon tiles are allowed). Removed: the
gloss highlight ellipse, the white rim light, the dark depth shade, the blurred drop shadow under the tile and the blurred shadow under
the glyph. A metallic or glossy fill in the glyph (a radial gradient, a grey gradient, a translucent highlight) becomes one flat colour,
the mean of its stops; a gradient between real colours stays.
The brand logo keeps its depth (BL4422: "brand logo may keep depth").

flatten(svg) -> svg is pure; the generator (gen_icon_theme.py) applies it to every tile it writes. Run as a script it flattens the shipped
theme in place (design/icon-theme/*/{scalable,16x16,24x24}/apps) and re-renders the PNG sizes of every scalable icon it changed.
"""
import os
import re
import subprocess
import sys

ROOT = os.path.normpath(os.path.join(os.path.dirname(__file__), "..", ".."))
THEMES = ("Sankasi", "Sankasi-Dark")
VECTOR_DIRS = ("scalable/apps", "16x16/apps", "24x24/apps")
RASTER_SIZES = (16, 22, 24, 32, 48, 64, 128, 256, 512)
# the brand marks keep their depth
KEEP = {"sankasi-logo", "distributor-logo", "sankasi-os-logo"}

GRADIENT = re.compile(r'<(linearGradient|radialGradient)\b[^>]*\bid="([^"]+)"[^>]*>(.*?)</\1>', re.DOTALL)
STOP = re.compile(r'<stop\b([^>]*)/>')


def _hex(c):
    c = c.strip()
    if re.fullmatch(r"#[0-9a-fA-F]{3}", c):
        c = "#" + "".join(ch * 2 for ch in c[1:])
    if c.lower() in ("#fff", "white"):
        c = "#FFFFFF"
    if c.lower() in ("#000", "black"):
        c = "#000000"
    if not re.fullmatch(r"#[0-9a-fA-F]{6}", c):
        return None
    return [int(c[i:i + 2], 16) for i in (1, 3, 5)]


def _mean(body):
    """The mean colour and opacity of a gradient's stops."""
    cols, ops = [], []
    for attrs in STOP.findall(body):
        m = re.search(r'stop-color="([^"]+)"', attrs)
        o = re.search(r'stop-opacity="([^"]+)"', attrs)
        rgb = _hex(m.group(1)) if m else None
        if rgb is None:
            continue
        cols.append(rgb)
        ops.append(float(o.group(1)) if o else 1.0)
    if not cols:
        return None
    c = [round(sum(v[i] for v in cols) / len(cols)) for i in range(3)]
    return "#" + "".join(f"{v:02X}" for v in c), sum(ops) / len(ops)


def _drop_group(svg, opening):
    """Remove each <g> element that starts with `opening`, with everything nested in it (its </g> found by depth)."""
    while True:
        start = svg.find(opening)
        if start < 0:
            return svg
        depth, i = 0, start
        for m in re.finditer(r"<g\b[^>]*?(/?)>|</g>", svg[start:]):
            tag = m.group(0)
            if tag.startswith("</g"):
                depth -= 1
            elif not tag.endswith("/>"):
                depth += 1
            if depth == 0:
                i = start + m.end()
                break
        else:
            return svg
        svg = svg[:start] + svg[i:]


def metallic(body):
    """Whether a gradient's stops are grey (no stop more than 32 levels from grey) or translucent: shading, not colour."""
    stops = STOP.findall(body)
    if any(re.search(r'stop-opacity="(0(\.\d*)?|\.\d+)"', a) and float(re.search(r'stop-opacity="([^"]+)"', a).group(1)) < 0.995 for a in stops):
        return True
    cols = [_hex(re.search(r'stop-color="([^"]+)"', a).group(1)) for a in stops if re.search(r'stop-color="([^"]+)"', a)]
    cols = [c for c in cols if c]
    return bool(cols) and all(max(c) - min(c) <= 32 for c in cols)


def flatten(svg):
    # the tile's lighting: drop shadow, depth shade, gloss ellipse (and its clip), rim light, glyph shadow
    svg = re.sub(r'<use href="#sq" transform="translate\(0 3\.5\)"[^>]*filter="url\(#tsh\)"/>', "", svg)
    svg = svg.replace('<use href="#sq" fill="url(#shade)"/>', "")
    svg = re.sub(r'<clipPath id="clip"><use href="#sq"/></clipPath>', "", svg)
    svg = re.sub(r'<g clip-path="url\(#clip\)"><ellipse[^>]*fill="url\(#gloss\)"/></g>', "", svg)
    svg = re.sub(r'<use href="#sq" fill="none" stroke="url\(#rim\)"[^>]*/>', "", svg)
    svg = _drop_group(svg, '<g transform="translate(0 2.2)" opacity="0.40" filter="url(#gsh)"')
    svg = re.sub(r'<filter id="(tsh|gsh)"[^>]*>.*?</filter>', "", svg, flags=re.DOTALL)
    # the metallic and glossy fills: a radial gradient, a grey (unsaturated) one, or a translucent highlight one becomes one flat colour (the
    # mean of its stops, at the mean opacity). A linear gradient between real colours stays: design allows flat colour gradients.
    for kind, gid, body in GRADIENT.findall(svg):
        if gid == "base" or (kind == "linearGradient" and not metallic(body)):
            continue
        whole = re.search(r'<%s\b[^>]*\bid="%s"[^>]*>.*?</%s>' % (kind, re.escape(gid), kind), svg, re.DOTALL).group(0)
        svg = svg.replace(whole, "")
        if gid in ("gloss", "rim", "shade"):
            continue
        flat = _mean(body)
        if flat is None:
            continue
        colour, opacity = flat
        for attr in ("fill", "stroke"):
            extra = f' {attr}-opacity="{opacity:.2f}"' if opacity < 0.995 else ""
            svg = svg.replace(f'{attr}="url(#{gid})"', f'{attr}="{colour}"{extra}')
    return svg


def flatten_theme(root=ROOT):
    changed = []
    for theme in THEMES:
        for sub in VECTOR_DIRS:
            d = os.path.join(root, "design", "icon-theme", theme, sub)
            if not os.path.isdir(d):
                continue
            for name in sorted(os.listdir(d)):
                p = os.path.join(d, name)
                if not name.endswith(".svg") or name.endswith("-symbolic.svg") or os.path.islink(p) or name[:-4] in KEEP:
                    continue
                with open(p) as f:
                    old = f.read()
                new = flatten(old)
                if new != old:
                    with open(p, "w") as f:
                        f.write(new)
                    changed.append((theme, sub, name))
    # the PNG sizes of each changed scalable icon, from the flattened SVG (aliases are symlinks to these files)
    for theme, sub, name in changed:
        if sub != "scalable/apps":
            continue
        src = os.path.join(root, "design", "icon-theme", theme, sub, name)
        for sz in RASTER_SIZES:
            dst = os.path.join(root, "design", "icon-theme", theme, f"{sz}x{sz}", "apps", name[:-4] + ".png")
            if os.path.isdir(os.path.dirname(dst)) and not os.path.islink(dst):
                subprocess.run(["rsvg-convert", "-w", str(sz), "-h", str(sz), "-o", dst, src], check=True, capture_output=True)
    # BL4422: the design set build-deb.sh installs first for an app id (design/icons/apps: <id>.svg and its <id>-light-16/24/48.png)
    d = os.path.join(root, "design", "icons", "apps")
    for name in sorted(os.listdir(d)) if os.path.isdir(d) else []:
        p = os.path.join(d, name)
        if not name.endswith(".svg") or name.endswith("-symbolic.svg") or os.path.islink(p) or name[:-4] in KEEP:
            continue
        with open(p) as f:
            old = f.read()
        # only the generated, lit tiles: a drawn icon with one flat tile gradient (folderBg, gearBg...) is already flat
        if not any(m in old for m in ('id="gloss"', 'url(#rim)', 'feGaussianBlur', '<radialGradient')):
            continue
        new = flatten(old)
        if new == old:
            continue
        with open(p, "w") as f:
            f.write(new)
        changed.append(("design/icons", "apps", name))
        for sz in (16, 24, 48):
            dst = os.path.join(d, f"{name[:-4]}-light-{sz}.png")
            if os.path.exists(dst) and not os.path.islink(dst):
                subprocess.run(["rsvg-convert", "-w", str(sz), "-h", str(sz), "-o", dst, p], check=True, capture_output=True)
    return changed


if __name__ == "__main__":
    done = flatten_theme(sys.argv[1] if len(sys.argv) > 1 else ROOT)
    print(f"flattened {len(done)} icon files")
