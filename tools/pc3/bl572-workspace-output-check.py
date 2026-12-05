#!/usr/bin/env python3
"""A private empty workspace and child window must migrate between two outputs."""
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import time
from runtime_dir import compositor_sock, runtime_dir # BL4451


def exchange(path, command=None):
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as stream:
        stream.settimeout(2)
        stream.connect(str(path))
        # Inspect is read-only; launch.sock accepts one newline-terminated command.
        if command is not None:
            stream.sendall((command + "\n").encode())
        data = bytearray()
        while True:
            chunk = stream.recv(65536)
            if not chunk:
                break
            data.extend(chunk)
    return data.decode().strip()


def parse_view(reply):
    if not reply.startswith("ok "):
        raise ValueError(reply)
    view = json.loads(reply[3:])
    ids = view["ids"]
    active = view["active"]
    if active is None or not 0 <= active < len(ids):
        raise ValueError("monitor has no selected local workspace")
    return ids, ids[active]


def window_output(report, window):
    bounds = window["bounds"]
    x, y = bounds["x"] + bounds["w"] / 2, bounds["y"] + bounds["h"] / 2
    candidates = []
    for output in report.get("outputs", []):
        if not output.get("active", True):
            continue
        ox, oy = output.get("position_x", 0), output.get("position_y", 0)
        w, h = output["logical_w"], output["logical_h"]
        if ox <= x < ox + w and oy <= y < oy + h:
            candidates.append(output["name"])
    if len(candidates) != 1:
        raise ValueError("window centre does not belong to exactly one active output")
    return candidates[0]


def assert_migration(before, after, workspace, source_view, target_view):
    if workspace in source_view[0] or workspace not in target_view[0] or target_view[1] != workspace:
        raise ValueError("the bound workspace did not migrate exclusively to the target monitor")
    if before == after:
        raise ValueError("workspace command did not move the actual window to another output")


def wait_until(probe, timeout=10):
    deadline = time.monotonic() + timeout
    last = "condition not observed"
    while time.monotonic() < deadline:
        try:
            value = probe()
            if value:
                return value
        except (OSError, ValueError, KeyError, StopIteration) as error:
            last = str(error)
        time.sleep(.1)
    raise RuntimeError(last)


def main():
    runtime = runtime_dir()
    evidence = Path.home() / ".local/state/sankasi/evidence" / f"BL572-{time.time_ns()}"
    evidence.mkdir(parents=True)
    command = lambda text: exchange(runtime / "launch.sock", text)
    report = lambda: json.loads(exchange(runtime / "compositor.sock"))
    views, process, workspace, original_count, original_active = {}, None, None, None, None
    status, reason = 1, "check did not complete"
    try:
        before = report()
        if len([o for o in before.get("outputs", []) if o.get("active", True)]) < 2:
            raise RuntimeError("two active outputs are required; a one-output session cannot prove BL572")
        for slot in range(32):
            reply = command(f"workspace-view {slot}")
            if reply.startswith("ok "):
                views[slot] = parse_view(reply)
        if len(views) < 2:
            raise RuntimeError("two published native bar output slots are required")
        source, target = list(views)[:2]
        count = command("workspaces").split()
        if len(count) != 3 or count[0] != "ok":
            raise ValueError("invalid workspace count response")
        original_count, original_active = map(int, count[1:])
        if not 1 <= original_count < 9:
            raise RuntimeError("need fewer than nine workspaces for reversible keyboard cleanup")
        binary = shutil.which("sankasi-terminal")
        if not binary:
            raise RuntimeError("sankasi-terminal is required for an isolated real window")
        if command(f"new-workspace-output {source}") != "ok":
            raise RuntimeError("new private workspace request rejected")
        workspace = original_count
        wait_until(lambda: parse_view(command(f"workspace-view {source}"))[1] == workspace)
        old = {w["id"] for w in report().get("windows", [])}
        process = subprocess.Popen([binary], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        def new_window():
            current = report()
            return next((w for w in current.get("windows", []) if w["id"] not in old
                         and w.get("app_id") == "sankasi-terminal" and not w.get("minimized")), None)
        window = wait_until(new_window)
        wid = window["id"]
        initial_report = report()
        origin = window_output(initial_report, window)
        (evidence / "before.json").write_text(json.dumps(initial_report, indent=2))
        previous = origin
        for step, (from_slot, to_slot) in enumerate([(source, target), (target, source)]):
            if command(f"assign-workspace-output {to_slot} {workspace}") != "ok":
                raise RuntimeError("workspace assignment was rejected")
            def moved():
                current = report()
                own = next(w for w in current["windows"] if w["id"] == wid)
                after = window_output(current, own)
                src = parse_view(command(f"workspace-view {from_slot}"))
                dst = parse_view(command(f"workspace-view {to_slot}"))
                assert_migration(previous, after, workspace, src, dst)
                return after, current
            previous, current = wait_until(moved)
            (evidence / f"move-{step}.json").write_text(json.dumps(current, indent=2))
        if previous != origin:
            raise RuntimeError("round trip did not restore the original output")
        status, reason = 0, "round-trip workspace and actual window migration observed"
    except Exception as error:
        reason = str(error)
    finally:
        cleanup = []
        if process is not None and process.poll() is None:
            process.terminate()
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait(timeout=3)
        if workspace is not None:
            try:
                # Restore existing selections before deleting our appended empty workspace.
                for slot, (_, active) in views.items():
                    command(f"switch-workspace-output {slot} {active}")
                    wait_until(lambda slot=slot, active=active: parse_view(command(f"workspace-view {slot}"))[1] == active)
                command(f"switch-workspace {original_active}")
                wait_until(lambda: command("workspaces").split()[2] == str(original_active))
                subprocess.run(["/usr/local/bin/sk-press", f"Super+Ctrl+{workspace+1}"],
                               check=True, timeout=15, stdout=subprocess.DEVNULL)
                wait_until(lambda: command("workspaces").split()[1] == str(original_count))
            except Exception as error:
                cleanup.append(str(error))
        if cleanup:
            status, reason = 1, reason + "; cleanup failed: " + "; ".join(cleanup)
    (evidence / "result.json").write_text(json.dumps({"status": status, "reason": reason}))
    print(f"{'PASS' if status == 0 else 'FAIL'} BL572 {reason}; evidence={evidence}")
    return status


if __name__ == "__main__":
    raise SystemExit(main())
