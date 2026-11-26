#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Capture one PROM scenario on QEMU's o2, origin200 or origin300 through Launcher's `run prom`.

    scenario.py --origami DIR --qemu DIR --firmware FILE --out DIR
                [--machine o2|origin200|origin300] [--limit N] [--assets DIR]
                [--stop-text TEXT | --stop-ic N] [--ram] [--tb] [--screendump NAME]

Runs the flash image FILE with the pc-trace plugin's dev mode, waits for the
plugin's end record, quits QEMU over QMP, and writes into --out: the raw
trace (trace.jsonl), the four state files, and meta.json with the Launcher and
QEMU revisions, the command and the hashes. The raw trace is disposable and
belongs in local scratch, never on shared storage.
"""
import argparse
import hashlib
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import time

SETTINGS = ["password-clear-input=0", "rom-at29c040a-protection=disabled",
            "rom-at29c040a-lower-lock=unlocked", "rom-at29c040a-upper-lock=unlocked"]
# Per machine: the flash size the image must have, the physical address of the console's transmit
# register (what `--stop-text` watches), the state files read back at the end, and extra run options.
ORIGIN300_PAYLOAD = "firmware/6.5.30/ip35prom.payload.bin"
MACHINES = {
    "o2": dict(flash=0x80000, uart="0x1f390007", settings=SETTINGS,
               state=["node0-flash.raw", "node0-flash-state.raw", "nvram0.raw", "nvram0-clock.raw"], extra=[]),
    # The Origin 300's console is a buffer the PROM fills in its shared data page (`uart` is a range: any byte
    # of it counts for --stop-text); it has two processors, of which the plugin records the first.
    "origin300": dict(flash=None, uart="0x103000-0x105000", settings=[],
                      state=["node0-flash.raw", "nvram0.raw", "nvram0-clock.raw"], extra=[], payload=ORIGIN300_PAYLOAD,
                      # the PROM sweeps its caches and waits on two counters, millions of records unfolded. A far
                      # instruction stop is there because the plugin's per-vCPU counter faults in QEMU's generated
                      # code on two vCPUs without a stop on the count (segmentation fault; cause not found).
                      spec=["dev foldcache", "dev timer 0x20001030100", "dev stop ic 90000000000"]),
    # One processor: the plugin's dev mode records one vCPU only. The IOC3 UART's data register is
    # at offset 0x178 of the base I/O bridge's window (widget 8).
    "origin200": dict(flash=None, uart="0x20008620178", settings=[],
                      state=["node0-flash.raw", "nvram0.raw", "nvram0-clock.raw", "module0-nvram.raw"],
                      extra=["--cpus", "1"]),
}
# The Origin 300 launch takes only its catalogue PROM path, whose hash it checks. A run of another image names
# it in LAUNCHER_PROM_HYBRID, which a private Launcher change reads after that check (see the prom notebook).
POLL_SECONDS = 5


def sha256(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def git_rev(tree: pathlib.Path) -> str:
    out = subprocess.run(["git", "-C", str(tree), "rev-parse", "HEAD"],
                         capture_output=True, text=True)
    return out.stdout.strip() or "unknown"


def tail_has_end(path: pathlib.Path) -> bool:
    try:
        with open(path, "rb") as f:
            f.seek(0, 2)
            f.seek(max(0, f.tell() - 4096))
            return b'{"k":"end"' in f.read()
    except FileNotFoundError:
        return False


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--origami", type=pathlib.Path, required=True,
                    help="an Launcher checkout with tools/launcher and the dev plugin")
    ap.add_argument("--qemu", type=pathlib.Path, required=True, help="a built QEMU tree")
    ap.add_argument("--machine", default="o2", choices=sorted(MACHINES))
    ap.add_argument("--firmware", type=pathlib.Path, required=True, help="flash image (o2: 512 KiB)")
    ap.add_argument("--out", type=pathlib.Path, required=True)
    ap.add_argument("--limit", type=int, default=6_000_000, help="record cap (required)")
    ap.add_argument("--stop-text", help="end once the console has sent this text")
    ap.add_argument("--stop-ic", type=int, help="end at this instruction count")
    ap.add_argument("--ram", action="store_true", help="also record RAM stores")
    ap.add_argument("--tb", action="store_true", help="record each block's first run")
    ap.add_argument("--timeout", type=int, default=1800)
    ap.add_argument("--idle-timeout", type=int, default=120,
                    help="seconds the trace may stop growing before the run counts as stalled")
    ap.add_argument("--screendump", metavar="NAME",
                    help="take a QMP screendump (a .ppm name) at the end record, into --out")
    ap.add_argument("--rtc", default="vm,base=2026-01-01T00:00:00")
    ap.add_argument("--cpu", help="CPU offering, such as R10000")
    ap.add_argument("--le", action="store_true",
                    help="o2: run the CPU little-endian (big-endian=off) and decode the trace as one")
    ap.add_argument("--assets", type=pathlib.Path,
                    default=pathlib.Path(os.environ["LAUNCHER_ASSETS"]) if os.environ.get("LAUNCHER_ASSETS") else None,
                    help="origin300: the user's assets directory (default $LAUNCHER_ASSETS)")
    ap.add_argument("--set", action="append", default=[], metavar="NAME=VALUE",
                    help="a further launcher setting, such as ec=3 for an R5000 offering")
    a = ap.parse_args()
    if bool(a.stop_text) == bool(a.stop_ic):
        ap.error("give one of --stop-text and --stop-ic")
    mc = MACHINES[a.machine]
    if mc["flash"] and a.firmware.stat().st_size != mc["flash"]:
        ap.error("the flash image must be exactly %d bytes" % mc["flash"])
    a.out.mkdir(parents=True, exist_ok=True)

    spec = ["dev", f"dev limit {a.limit}"]
    if a.ram:
        spec.append("dev ram")
    if a.tb:
        spec.append("dev tb")
    spec += mc.get("spec", [])
    if a.le:
        spec.append("dev le")
        a.set.append("big-endian=off")
    if a.stop_text:
        spec.append("dev stop text %s %s" % (mc["uart"], a.stop_text.replace(" ", "\\040")))
    else:
        spec.append(f"dev stop ic {a.stop_ic}")
    spec_path = a.out / "spec.txt"
    spec_path.write_text("\n".join(spec) + "\n")

    # Launcher wants the firmware under <assets-root>/assets/firmware.
    root = a.out / "assets-root"
    if "payload" in mc:
        if not a.assets:
            ap.error("%s needs --assets (or LAUNCHER_ASSETS)" % a.machine)
        root = a.assets.parent
        os.environ["LAUNCHER_PROM_HYBRID"] = str(a.firmware.resolve())
        fw_args = []
    else:
        (root / "assets" / "firmware").mkdir(parents=True, exist_ok=True)
        shutil.copyfile(a.firmware, root / "assets" / "firmware" / "image.bin")
        fw_args = ["--firmware", "assets/firmware/image.bin"]

    cmd = [str(a.origami / "tools" / "origami"), "run", "prom", "--machine", a.machine,
           "--src", str(a.qemu), "--no-build", "--assets-root", str(root), *fw_args, "--emu-id", "42",
           "--icount", "3", "--rtc", a.rtc, "--pc-trace", str(spec_path), "--background"]
    for s in mc["settings"]:
        cmd += ["--set", s]
    cmd += mc["extra"]
    for s in a.set:
        cmd += ["--set", s]
    if a.cpu:
        cmd += ["--cpu", a.cpu]
    proc = subprocess.run(cmd, capture_output=True, text=True)
    m = re.search(r"^(prom-\d+T\d+-[0-9a-f]+)$", proc.stdout, re.M)
    if proc.returncode or not m:
        print(proc.stdout, proc.stderr, file=sys.stderr)
        return 1
    run = m.group(1)
    run_dir = pathlib.Path(os.environ.get("LAUNCHER_RUNS", "/path/to/origami/runs")) / run
    trace = run_dir / "pc-trace.txt.dev.jsonl"
    print("run", run, flush=True)

    deadline = time.time() + a.timeout
    stalled, last_size, last_move = False, -1, time.time()
    while not tail_has_end(trace):
        size = trace.stat().st_size if trace.exists() else 0
        if size != last_size:
            last_size, last_move = size, time.time()
        if time.time() > deadline or time.time() - last_move > a.idle_timeout:
            # A build that reached code it does not have yet spins with no requests: keep what it wrote.
            print("no end record: the run %s; keeping the partial trace" %
                  ("timed out" if time.time() > deadline else "stalled"), file=sys.stderr)
            stalled = True
            break
        time.sleep(POLL_SECONDS)
    if a.screendump:
        shot = subprocess.run([str(a.origami / "tools" / "origami"), "screendump", run,
                               "--no-wake", a.screendump], capture_output=True, text=True)
        shot_file = run_dir / a.screendump
        if shot.returncode or not shot_file.exists():
            print("screendump failed", shot.stdout, shot.stderr, file=sys.stderr)
        else:
            shutil.copyfile(shot_file, a.out / a.screendump)
    subprocess.run([str(a.origami / "tools" / "origami"), "qmp", run, "quit"],
                   capture_output=True)
    for _ in range(120):
        st = subprocess.run([str(a.origami / "tools" / "origami"), "status", run],
                            capture_output=True, text=True).stdout
        if "\trunning\t" not in st:
            break
        time.sleep(1)
    state = run_dir / "machine-state"
    shutil.move(str(trace), a.out / "trace.jsonl")
    hashes = {}
    for f in mc["state"]:
        if (state / f).exists():
            shutil.copyfile(state / f, a.out / f)
            hashes[f] = sha256(a.out / f)
    console = run_dir / "console"
    if console.is_dir():
        for log in console.glob("*.log"):
            shutil.copyfile(log, a.out / ("console-" + log.name))
    shutil.copyfile(run_dir / "qemu.stderr", a.out / "qemu.stderr")
    run_json = json.loads((run_dir / "run.json").read_text())
    meta = {
        "schema": "shoji-scenario/1",
        "command": cmd,
        "spec": spec,
        "origami_rev": git_rev(a.origami),
        "qemu_rev": git_rev(a.qemu),
        "firmware_sha256": sha256(a.firmware),
        "run": run,
        "state_sha256": hashes,
        "trace_sha256": sha256(a.out / "trace.jsonl"),
        "run_json": {k: run_json.get(k) for k in ("machine", "cpu", "clock", "qemu_args")},
    }
    (a.out / "meta.json").write_text(json.dumps(meta, indent=2) + "\n")
    print("done", a.out, "(partial: no end record)" if stalled else "", flush=True)
    return 2 if stalled else 0


if __name__ == "__main__":
    sys.exit(main())
