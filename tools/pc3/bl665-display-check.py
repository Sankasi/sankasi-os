#!/usr/bin/env python3
"""Observe actual Display text, not screenshot size or non-dark pixel share."""
import json
import csv
import io
import os
from pathlib import Path
import re
import shutil
import signal
import socket
import subprocess
from statistics import median
from collections import Counter
import time


ROW = os.environ.get("SANKASI_DISPLAY_CHECK_ROW", "BL665")

def verify_text(report, text, selected_scale_pct=None):
    """The selected monitor must match a current, active compositor output."""
    compact = re.sub(r"\s+", "", text).lower()
    for label in ("Monitor Arrangement", "Resolution", "Refresh Rate", "Scale", "Night Light"):
        if re.sub(r"\s+", "", label).lower() not in compact:
            raise ValueError(f"Display label missing from actual pixels: {label}")
    output = matching_output(report, text, selected_scale_pct)
    if output is not None:
        return output["name"]
    raise ValueError("painted resolution/refresh/scale do not match a current output")


def matching_output(report, text, selected_scale_pct=None):
    compact = re.sub(r"\s+", "", text).lower()
    active = [o for o in report.get("outputs", []) if o.get("active", True)
              and o.get("physical_w", 0) > 0 and o.get("physical_h", 0) > 0]
    if not active:
        raise ValueError("inspect report has no active output with a real mode")
    for output in active:
        w, h = output["physical_w"], output["physical_h"]
        # OCR sometimes reads the multiplication sign as x; accept either.
        mode = rf"(?<!\d){w}\s*[x×*]\s*{h}(?!\d)"
        hz = round(output.get("refresh_hz", 0))
        pct = round(output.get("scale", 1) * 100)
        if re.search(mode, text.lower()) and hz > 0 and re.search(rf"(?<!\d){hz}\s*hz", text.lower()) and f"{pct}%" in compact and (selected_scale_pct is None or pct == selected_scale_pct):
            return output
    return None


def scale_indicator(image, words, factor=3):
    """Identify the actual thumb from colour differences, independent of theme hue.

    OCR supplies label bounds, not selected state. Sample beside each label so
    text/antialiasing cannot manufacture a selected segment.
    """
    boxes = [(w["text"].strip(), *(float(w[k]) / factor for k in ("left", "top", "width", "height")))
             for w in words if w.get("text", "").strip()]
    for label, x, y, width, height in boxes:
        if label.lower() != "scale":
            continue
        cy = y + height / 2
        row = [(t, bx, by, bw, bh) for t, bx, by, bw, bh in boxes
               if bx > x + width and abs(by + bh/2-cy) <= max(height, bh)]
        choices = [(int(t.rstrip("%")), bx, by, bw, bh) for t, bx, by, bw, bh in row
                   if re.fullmatch(r"\d{2,3}%?", t)]
        choices.sort(key=lambda c: c[1])
        if not {100, 125, 150, 200}.issubset({c[0] for c in choices}):
            continue
        # "Scale — HDMI-2" is another output's row, not the selected monitor.
        if any(bx < choices[0][1] and t != "%" for t, bx, *_ in row):
            continue
        centers = [bx + bw/2 for _, bx, _, bw, _ in choices]
        step = median(b-a for a, b in zip(centers, centers[1:]))
        samples = []
        for (percent, bx, by, bw, bh), center in zip(choices, centers):
            px = round((bx+bw + center+step/2-4)/2)
            py = round(by+bh/2)
            if px <= bx+bw or not (1 <= px < image.width-1 and 1 <= py < image.height-1):
                raise ValueError("no clear scale-thumb pixels beside the painted labels")
            colors = [image.getpixel((px+dx, py+dy))[:3] for dx in (-1, 0, 1) for dy in (-1, 0, 1)]
            color = tuple(median(p[c] for p in colors) for c in range(3))
            samples.append({"percent": percent, "point": [px, py], "rgb": color})
        track = [median(s["rgb"][c] for s in samples) for c in range(3)]
        distances = [sum(abs(s["rgb"][c]-track[c]) for c in range(3)) for s in samples]
        order = sorted(range(len(distances)), key=lambda i: distances[i], reverse=True)
        if distances[order[0]] < 8 or distances[order[0]]-distances[order[1]] < 6:
            raise ValueError("selected scale thumb is not uniquely visible")
        return {"percent": samples[order[0]]["percent"], "samples": samples}
    return None


def verify_scale_choice(report, output, observed):
    if not observed:
        raise ValueError("selected monitor's scale thumb was not observed")
    current = next(o for o in report["outputs"] if o["name"] == output)
    expected = round(current.get("scale", 1) * 100)
    if observed[-1]["percent"] != expected:
        raise ValueError(f"painted scale thumb is {observed[-1]['percent']}%, live output is {expected}%")


def ocr_words(tsv):
    """Retain word geometry from the same OCR pass used for the text verdict."""
    reader = csv.DictReader(io.StringIO(tsv), delimiter="\t", quoting=csv.QUOTE_NONE)
    if not {"level", "left", "top", "width", "height", "text"}.issubset(reader.fieldnames or []):
        raise ValueError("OCR did not return word geometry")
    words = []
    for row in reader:
        if row.get("level") != "5" or not (row.get("text") or "").strip():
            continue
        word = {key: float(row[key]) for key in ("left", "top", "width", "height")}
        if word["width"] <= 0 or word["height"] <= 0:
            raise ValueError("OCR returned an empty word box")
        word["text"] = row["text"].strip()
        words.append(word)
    return words


def selected_scale_from_pixels(image, words, ocr_scale=3):
    """Observe the highlighted choice in the FIRST Scale row, without fixed colours or coordinates."""
    words = [dict(word, text=word["text"] + "%" if re.fullmatch(r"[0-9]{2,3}", word["text"]) else word["text"])
             for word in words if word["text"] != "%"]
    rows = []
    choices = [word for word in words if re.fullmatch(r"[0-9]+%", word["text"])]
    for word in sorted(choices, key=lambda word: word["top"] + word["height"] / 2):
        center = word["top"] + word["height"] / 2
        row = next((row for row in rows if abs(center - median(w["top"] + w["height"] / 2 for w in row))
                    <= max(word["height"], max(w["height"] for w in row)) * .7), None)
        if row is None:
            rows.append([word])
        else:
            row.append(word)
    # The selected monitor's row has the bare label "Scale". Other rows
    # include a connector name: never borrow their choices when this row is blank.
    def same_line(a, b):
        return abs(a["top"] + a["height"] / 2 - b["top"] - b["height"] / 2) <= max(a["height"], b["height"]) * .7
    labels = sorted((word for word in words if word["text"].casefold() == "scale"), key=lambda word: word["top"])
    label = next((label for label in labels if not any(
        word["left"] >= label["left"] + label["width"] and same_line(label, word)
        and not re.fullmatch(r"[0-9]+%", word["text"]) for word in words)), None)
    row = next((row for row in rows if label is not None and same_line(label, row[0])
                and len({word["text"] for word in row}) >= 3), None)
    if row is None:
        raise ValueError("No readable choices beside the selected monitor's Scale label")
    image = image.convert("RGB")
    for word in [label, *row]:
        if (word["left"] < 0 or word["top"] < 0
                or word["left"] + word["width"] > image.width * ocr_scale
                or word["top"] + word["height"] > image.height * ocr_scale):
            raise ValueError("Scale word box is outside the Display crop")
    votes = []
    # Sample around, rather than on, each glyph. Multiple independent sides
    # must agree, so antialiasing or one stray text pixel cannot select a value.
    for side in range(4):
        colours = []
        for word in row:
            x, y, w, h = (word[key] / ocr_scale for key in ("left", "top", "width", "height"))
            positions = [(x + w / 2, y - h * .4), (x + w / 2, y + h * 1.4),
                         (x - h * .4, y + h / 2), (x + w + h * .4, y + h / 2)]
            px, py = (round(value) for value in positions[side])
            if px < 1 or py < 1 or px >= image.width - 1 or py >= image.height - 1:
                break
            patch = [image.getpixel((px + dx, py + dy)) for dx in (-1, 0, 1) for dy in (-1, 0, 1)]
            colours.append(tuple(median(pixel[channel] for pixel in patch) for channel in range(3)))
        if len(colours) != len(row):
            continue
        def distance(a, b):
            return max(abs(x - y) for x, y in zip(a, b))
        common = max(([i for i, colour in enumerate(colours) if distance(colour, base) <= 3]
                      for base in colours), key=len)
        if len(common) != len(row) - 1:
            continue
        selected = next(i for i in range(len(row)) if i not in common)
        if distance(colours[selected], colours[common[0]]) >= 6:
            votes.append(int(row[selected]["text"][:-1]))
    counts = Counter(votes)
    if len(counts) != 1 or max(counts.values(), default=0) < 2:
        raise ValueError("Scale selection is blank, ambiguous or not visibly highlighted")
    return next(iter(counts))


def inspect_report():
    path = Path(os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")) / "sankasi/compositor.sock"
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as stream:
        stream.settimeout(2)
        stream.connect(str(path))
        data = bytearray()
        while True:
            chunk = stream.recv(65536)
            if not chunk:
                break
            data.extend(chunk)
    return json.loads(data)


def screenshot():
    directory = Path.home() / "Pictures/Screenshots"
    before = {p: (p.stat().st_mtime_ns, p.stat().st_size) for p in directory.glob("Screenshot*.png")}
    subprocess.run(["/usr/local/bin/sk-press", "Print"], check=True, timeout=15, stdout=subprocess.DEVNULL)
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        for path in sorted(directory.glob("Screenshot*.png"), key=lambda p: p.stat().st_mtime_ns, reverse=True):
            if (path.stat().st_mtime_ns, path.stat().st_size) != before.get(path) and path.stat().st_size:
                try:
                    from PIL import Image
                    with Image.open(path) as image:
                        image.load()
                        return path, image.copy()
                except OSError:
                    pass
        time.sleep(.1)
    raise RuntimeError("Print did not produce a new complete screenshot within 5 seconds")


def collect_display_text(capture, advance, max_pages=6):
    """Observe a long pane across actual screenshots, never infer rendering from input."""
    texts = []
    topology = None
    for page in range(max_pages):
        report, text = capture(page)
        current = sorted((o.get("name", ""), o.get("physical_w"), o.get("physical_h"),
                          o.get("refresh_hz"), o.get("scale"), o.get("active", True))
                         for o in report.get("outputs", []))
        if topology is not None and current != topology:
            raise RuntimeError("output topology changed during Display observation; rerun the check")
        topology = current
        texts.append(text)
        combined = "\n".join(texts)
        try:
            output = verify_text(report, combined)
        except ValueError:
            if page + 1 == max_pages:
                raise
            advance()
        else:
            return report, combined, output
    raise RuntimeError("no Display screenshot was captured")


def main():
    process = None
    row = ROW
    state_path = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "sankasi/desktop.json"
    saved_state = state_path.read_bytes() if state_path.exists() else None
    window_state_path = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "sankasi/settings-state.json"
    saved_window_state = window_state_path.read_bytes() if window_state_path.exists() else None
    evidence = Path.home() / ".local/state/sankasi/evidence" / f"{row}-{time.time_ns()}"
    evidence.mkdir(parents=True)
    try:
        from PIL import ImageOps, ImageStat
        if not shutil.which("tesseract"):
            raise RuntimeError("tesseract-ocr-eng is required to verify actual Display text")
        binary = shutil.which("sankasi-settings")
        if not binary:
            raise RuntimeError("sankasi-settings is not installed")
        before = inspect_report()
        old_ids = {w["id"] for w in before.get("windows", [])}
        env = dict(os.environ, SANKASI_SETTINGS_PANEL="Display")
        process = subprocess.Popen([binary], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        deadline = time.monotonic() + 10
        window = None
        while time.monotonic() < deadline:
            report = inspect_report()
            window = next((w for w in report.get("windows", []) if w.get("app_id") == "sankasi-settings"
                           and w.get("id") not in old_ids and w.get("focused") and not w.get("minimized")), None)
            if window:
                break
            if process.poll() is not None:
                raise RuntimeError("new Settings process exited before mapping")
            time.sleep(.1)
        if window is None:
            raise RuntimeError("new focused Settings window was not observed within 10 seconds")
        # Display can be taller than the window. Do not blindly toggle maximisation:
        # an already maximised Settings window would instead become smaller.
        window_id = window["id"]
        observed_scales = []
        def capture(page):
            shot, image = screenshot()
            report = inspect_report()
            current = next(w for w in report["windows"] if w["id"] == window_id and w.get("focused"))
            bounds = current["bounds"]
            logical_w = report.get("output", {}).get("logical_w", int(os.environ["OUT_W"]))
            scale = image.width / logical_w
            x, y, w, h = (bounds[k] for k in ("x", "y", "w", "h"))
            crop = image.crop(tuple(round(v * scale) for v in (x, y, x+w, y+h)))
            gray = ImageOps.autocontrast(crop.convert("L"))
            if ImageStat.Stat(gray).mean[0] < 128:
                gray = ImageOps.invert(gray)
            gray = gray.resize((gray.width * 3, gray.height * 3))
            crop_path = evidence / f"display-{page}.png"
            gray.save(crop_path)
            tsv = subprocess.check_output(["tesseract", str(crop_path), "stdout", "--psm", "11", "-l", "eng", "tsv"],
                                          text=True, timeout=30, stderr=subprocess.PIPE)
            words = ocr_words(tsv)
            text = " ".join(word["text"] for word in words if word.get("text", "").strip())
            indicator = scale_indicator(crop.convert("RGB"), words)
            if indicator is not None:
                selected = selected_scale_from_pixels(crop, words)
                if selected != indicator["percent"]:
                    raise ValueError("independent Scale pixel observations disagree")
                indicator["cross_checked_percent"] = selected
                observed_scales.append(indicator)
            (evidence / f"ocr-{page}.tsv").write_text(tsv)
            (evidence / f"scale-{page}.json").write_text(json.dumps(indicator, indent=2))
            (evidence / f"inspect-{page}.json").write_text(json.dumps(report, indent=2))
            (evidence / f"ocr-{page}.txt").write_text(text)
            shutil.copyfile(shot, evidence / f"screen-{page}.png")
            return report, text
        def advance():
            subprocess.run(["/usr/local/bin/sk-press", "--hold", "0.05", "KEY_PAGEDOWN"], check=True, timeout=15, stdout=subprocess.DEVNULL)
        report, text, output = collect_display_text(capture, advance)
        verify_scale_choice(report, output, observed_scales)
        (evidence / "inspect.json").write_text(json.dumps(report, indent=2))
        (evidence / "ocr.txt").write_text(text)
        (evidence / "result.json").write_text(json.dumps({"output": output, "window": window_id}))
        print(f"PASS {row} {evidence}")
        return 0
    except Exception as error:
        (evidence / "failure.txt").write_text(str(error))
        print(f"FAIL {row} {error}; evidence={evidence}")
        return 1
    finally:
        if process is not None and process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=3)
        if saved_state is None:
            state_path.unlink(missing_ok=True)
        else:
            state_path.parent.mkdir(parents=True, exist_ok=True)
            state_path.write_bytes(saved_state)
        if saved_window_state is None:
            window_state_path.unlink(missing_ok=True)
        else:
            window_state_path.parent.mkdir(parents=True, exist_ok=True)
            window_state_path.write_bytes(saved_window_state)


if __name__ == "__main__":
    def interrupted(number, frame):
        raise InterruptedError(f"Display check interrupted by signal {number}")
    for number in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(number, interrupted)
    raise SystemExit(main())
