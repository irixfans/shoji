#!/usr/bin/env python3
"""Stop a prom run's VM the moment its pc-trace plugin writes the end record.

usage: stop_at_end.py MATCH [--runs DIR] [--timeout SECONDS]
Takes the first run directory that appears after it starts whose run.json mentions MATCH (scenario.py's --out directory). scenario.py polls every 5 s and the VM runs on meanwhile, so its
screendump comes seconds late; a stopped VM keeps the frame the plugin's instruction stop (--stop-ic) ended at, to about a tenth of a virtual second.
"""
import argparse
import json
import os
import pathlib
import socket
import sys
import time

ap = argparse.ArgumentParser()
ap.add_argument("match")
ap.add_argument("--runs", type=pathlib.Path, default=pathlib.Path(os.environ["SHOJI_RUNS_DIR"]) if os.environ.get("SHOJI_RUNS_DIR") else None,
                help="the directory the run tool keeps its runs in (default $SHOJI_RUNS_DIR)")
ap.add_argument("--timeout", type=float, default=1800)
a = ap.parse_args()
if a.runs is None:
    ap.error("give --runs or set SHOJI_RUNS_DIR to the directory the run tool keeps its runs in")
t0 = time.time()


def ours(d):
    try:
        return d.stat().st_mtime >= t0 - 1 and a.match in (d / "run.json").read_text()
    except OSError:
        return False


run = trace = None
while run is None:
    for d in a.runs.glob("prom-*"):
        if ours(d):
            run, trace = d, d / "pc-trace.txt.dev.jsonl"
    time.sleep(0.05)
    if time.time() - t0 > a.timeout:
        sys.exit("stop_at_end: no run appeared")
def tail():
    if not trace.exists():
        return b""
    with trace.open("rb") as f:
        f.seek(0, 2)
        f.seek(max(f.tell() - 400, 0))
        return f.read()


while b'"k":"end"' not in tail():
    time.sleep(0.02)
    if time.time() - t0 > a.timeout:
        sys.exit("stop_at_end: no end record")
sock = socket.socket(socket.AF_UNIX)
sock.connect(str(json.loads((run / "run.json").read_text())["endpoints"]["qmp"]))
f = sock.makefile("rw")
f.readline()
for cmd in ("qmp_capabilities", "stop"):
    f.write(json.dumps({"execute": cmd}) + "\n")
    f.flush()
    while "return" not in (reply := f.readline()):
        if not reply or "error" in reply:
            sys.exit(f"stop_at_end: {cmd}: {reply!r}")
print("stopped", run.name, flush=True)
