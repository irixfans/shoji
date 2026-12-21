#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Capture one PROM scenario on QEMU's o2, octane, origin200 or origin300 through Launcher's `run prom`, or on iris's Indy.

    scenario.py --origami DIR --qemu DIR --firmware FILE --out DIR
                [--machine o2|octane|origin200|origin300] [--limit N] [--assets DIR]
                [--stop-text TEXT | --stop-ic N] [--ram] [--tb] [--screendump NAME]
    scenario.py --iris BIN --machine indy|indigo2 --firmware PROM.bin --out DIR --stop-text TEXT
                [--limit N] [--ram] [--tb] [--cpu r4400|r5000] [--iris-src DIR] [--disk FILE]

The QEMU machines need Launcher's `run prom` and its pc-trace plugin (tools/plugins/pc-trace.c in the Launcher checkout), which nothing
here replaces, so no landing step runs them. Runs the flash image FILE with the plugin's dev mode, waits for the
plugin's end record, quits QEMU over QMP, and writes into --out: the raw
trace (trace.jsonl), the four state files, and meta.json with the Launcher and
QEMU revisions, the command and the hashes. The raw trace is disposable and
belongs in local scratch, never on shared storage.

--steady (origin300) starts the run paused and attaches steady.gdb, which skips the kicks QEMU's RCU thread gives its
vCPU loop at host-dependent moments: with it two captures of one image are byte-identical, without it they are not.

The Indy and Indigo2 (IP24 and IP22 PROMs) run only on iris, a `ci_clock` build with the bus trace (iris branch det/prom-trace,
`cargo build --release --bin iris --features ci_clock`). The machine starts parked under --ci, the
trace is switched on, and the machine started, so the trace begins at the reset vector. iris has no stop
call in the trace, so the run goes on until the console shows the stop text and the trace is then cut after
the console byte that completes it: stock and rebuilt runs end at the same logical point whatever the host's
timing was. The state files are the DS1386's NVRAM and the CPU board's EEPROM, both fresh for each run.
"""
import argparse
import hashlib
import json
import os
import pathlib
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time

# The Indy under iris: the console is the second serial channel's data register on the peripheral bus, the
# banks the run configures, and the files it leaves.
INDY = dict(uart=0x1FBD9837, flash=0x80000, state=["nvram.bin", "nveeprom.bin"], banks=[128, 128, 128, 64])
DISK_SIZE = 64 << 20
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
    # The Octane: one processor. The console is the onboard IOC3's UART 0, whose transmit byte the PROM writes
    # through the Bridge's window 2 (`uart`); HEART's counter at 0xff20000 is the time register. The PROM sweeps its
    # caches and polls HEART's registers for as long as the memory sets up, so the plugin folds both.
    "octane": dict(flash=None, uart="0x1f620178", settings=[],
                   state=["node0-flash.raw", "nvram0.raw", "nvram0-clock.raw"], extra=[],
                   spec=["dev foldcache", "dev timer 0xff20000"]),
    # One processor: the plugin's dev mode records one vCPU only. The IOC3 UART's data register is
    # at offset 0x178 of the base I/O bridge's window (widget 8).
    "indy": dict(emulator="iris", iris_machine="indy_ip24", flash=INDY["flash"], uart=INDY["uart"], state=INDY["state"]),
    "indigo2": dict(emulator="iris", iris_machine="indigo2_ip22", flash=INDY["flash"], uart=INDY["uart"], state=INDY["state"]),
    "origin200": dict(flash=None, uart="0x20008620178", settings=[],
                      state=["node0-flash.raw", "nvram0.raw", "nvram0-clock.raw", "module0-nvram.raw"],
                      extra=["--cpus", "1"]),
    # One node of an Origin 2000 with a BaseIO card: two processors, of which the plugin records the first (its
    # `dev` mode needs the change that traces vCPU 0 only). The CPU PROM loads the monitor from the card's flash,
    # which the launch writes from io6prom.img beside the PROM (--io-prom).
    "origin2000": dict(flash=None, uart="0x20008620178", settings=[],
                       state=["node0-flash.raw", "io0-flash.raw", "nvram0.raw", "nvram0-clock.raw", "module0-nvram.raw"],
                       extra=["--topology", "origin2000-deskside", "--nodes", "1"], io_prom=True,
                       # as the Origin 300's: with two vCPUs QEMU faults in generated code unless a stop on the count is armed
                       spec=["dev stop ic 90000000000"]),
}
# The Origin 300 launch takes only its catalogue PROM path, whose hash it checks. A run of another image names
# it in LAUNCHER_PROM_HYBRID, which a private Launcher change reads after that check (see the prom notebook).
POLL_SECONDS = 5


def link_map_meta(a) -> dict:
    """meta.json's name for the address map of a free-linked image: promtrace.py diff --link-map takes the same file."""
    return {"link_map_sha256": sha256(a.link_map)} if a.link_map else {}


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


def cut_after_text(raw: pathlib.Path, out: pathlib.Path, pa: int, text: bytes):
    """Copy the trace up to the record whose console byte completes `text`, then an end record. Returns
    (records kept, instruction count at the cut), or None when the text never appears."""
    seen = b""
    with open(raw, encoding="utf-8") as src, open(out, "w", encoding="utf-8") as dst:
        dst.write(src.readline())
        for line in src:
            dst.write(line)
            if '"k":"io"' not in line or '"d":"w"' not in line:
                continue
            r = json.loads(line)
            if r["k"] == "io" and r["d"] == "w" and r["w"] == 1 and int(r["pa"], 16) == pa:
                seen = (seen + bytes([int(r["v"], 16) & 0xFF]))[-len(text):]
                if seen == text:
                    dst.write('{"k":"end","n":%d,"ic":%d,"stop":"text"}\n' % (r["n"], r["ic"]))
                    return r["n"], r["ic"]
    return None


def steady_start(origami: str, run: str, run_dir: pathlib.Path) -> str:
    """Attach steady.gdb to a run started --paused, then let it go. Returns an error text, or "" when it ran."""
    shutil.copyfile(pathlib.Path(__file__).with_name("steady.gdb"), run_dir / "steady.gdb")
    for argv in ([origami, "qemu-gdb", run, "-ex", "source /run-output/steady.gdb"], [origami, "qmp", run, "cont"]):
        r = subprocess.run(argv, capture_output=True, text=True)
        if r.returncode:
            return f"{argv[1]} failed: {r.stdout}{r.stderr}"
    return ""


def env_path(name: str) -> pathlib.Path | None:
    """The directory an environment variable names, or None when it is unset or empty."""
    return pathlib.Path(os.environ[name]) if os.environ.get(name) else None


def runs_root() -> pathlib.Path:
    """Where Launcher keeps its runs; `run prom` prints only the run's name."""
    root = os.environ.get("LAUNCHER_RUNS")
    if not root:
        sys.exit("scenario: ORIGAMI_RUNS is not set: name the directory Launcher keeps its runs in")
    return pathlib.Path(root)


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def write_disk(dest: pathlib.Path, src: pathlib.Path | None) -> None:
    """The Indy's SCSI 1 disk: SRC's bytes (such as a volume header) at the start of 64 MiB of zeros; empty without one."""
    data = src.read_bytes() if src else b""
    if len(data) > DISK_SIZE:
        raise SystemExit(f"--disk {src} is larger than the {DISK_SIZE >> 20} MiB disk")
    dest.write_bytes(data)
    os.truncate(dest, DISK_SIZE)


def run_iris(a, mc) -> int:
    """One scenario on iris's Indy: see the module doc. The run's files live in a short directory under the
    per-user runtime storage (a UNIX socket path is limited to about 100 characters) and are copied out."""
    run = pathlib.Path(tempfile.mkdtemp(prefix="indy-", dir=os.environ.get("XDG_RUNTIME_DIR")))
    try:
        write_disk(run / "disk.raw", a.disk)
        shutil.copyfile(a.firmware, run / "prom.bin")
        cfg = ['headless = true', 'ci = true', f'ci_socket = "{run}/ci"', 'no_audio = true',
               f'banks = {INDY["banks"]}', f'serial_socket_b = "{run}/ser"', f'serial_log = "{run}/console.log"',
               'serial_log_overwrite = true', f'nvram = "{run}/nvram.bin"', f'nveeprom = "{run}/nveeprom.bin"',
               '[scsi.1]', f'path = "{run}/disk.raw"', 'cdrom = false']
        (run / "iris.toml").write_text("\n".join(cfg) + "\n")
        port = free_port()
        cmd = [str(a.iris), "--config", str(run / "iris.toml"), "--machine", mc["iris_machine"], "--prom", str(run / "prom.bin"),
               "--clock-fixed-mhz", "75", "--monitor-port", str(port)]
        if a.cpu:
            cmd += ["--cpu", a.cpu]
        print("run", " ".join(cmd), flush=True)
        proc = subprocess.Popen(cmd, cwd=run, stdin=subprocess.DEVNULL, stdout=open(run / "iris.out", "w"),
                                stderr=subprocess.STDOUT)
        raw = run / "trace.raw"
        try:
            for _ in range(200):
                if (run / "ci").exists():
                    break
                time.sleep(0.1)
            mon = socket.create_connection(("127.0.0.1", port), timeout=10)

            def monitor(line):
                mon.sendall(line.encode() + b"\n")
                time.sleep(0.5)
                try:
                    return mon.recv(1 << 16).decode(errors="replace")
                except OSError:
                    return ""
            monitor("bus trace start %s limit %d%s%s" % (raw, a.limit, " ram" if a.ram else "", " blocks" if a.tb else ""))
            ci = socket.socket(socket.AF_UNIX)
            ci.connect(str(run / "ci"))
            ci.sendall(b'{"cmd":"start"}\n')
            ci.makefile().readline()
            want = a.stop_text.encode()
            deadline = time.time() + a.timeout
            while time.time() < deadline:
                time.sleep(1)
                log = (run / "console.log").read_bytes() if (run / "console.log").exists() else b""
                if want in log or "ended at its limit" in monitor("bus trace status"):
                    break
            monitor("bus trace stop")
            # iris writes the stores only when told: the DS1386's NVRAM (the Indy) and the EEPROM (the Indigo2)
            monitor("rtc save %s/nvram.bin" % run)
            monitor("nveeprom save %s/nveeprom.bin" % run)
        finally:
            proc.kill()
            proc.wait()
        shutil.copyfile(run / "console.log", a.out / "console.txt")
        cut = cut_after_text(raw, a.out / "trace.jsonl", mc["uart"], a.stop_text.encode())
        if cut is None:
            print("the console never showed %r within the trace" % a.stop_text, file=sys.stderr)
            return 1
        hashes = {}
        for f in mc["state"]:
            if (run / f).exists():
                shutil.copyfile(run / f, a.out / f)
                hashes[f] = sha256(a.out / f)
        meta = {
            "schema": "shoji-scenario/1",
            "command": cmd,
            "spec": ["bus trace", "limit %d" % a.limit] + (["ram"] if a.ram else []) + (["blocks"] if a.tb else []),
            "iris_rev": git_rev(a.iris_src) if a.iris_src else "unknown",
            "iris_features": (lambda r: (r.stdout + r.stderr).splitlines()[:1])(
                subprocess.run([str(a.iris), "--machine", "help"], capture_output=True, text=True)),
            "firmware_sha256": sha256(a.firmware),
            "disk_sha256": sha256(a.disk) if a.disk else None,
            "stop_text": a.stop_text,
            "records": cut[0], "instructions": cut[1],
            "state_sha256": hashes,
            "trace_sha256": sha256(a.out / "trace.jsonl"),
        }
        (a.out / "meta.json").write_text(json.dumps(meta, indent=2) + "\n")
        print("done", a.out, "records", cut[0], "instructions", cut[1], flush=True)
        return 0
    finally:
        shutil.rmtree(run, ignore_errors=True)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--origami", type=pathlib.Path, default=env_path("LAUNCHER"),
                    help="an Launcher checkout with tools/launcher and the dev plugin (QEMU machines; default $LAUNCHER)")
    ap.add_argument("--qemu", type=pathlib.Path, default=env_path("QEMU_SRC"),
                    help="a built QEMU tree (QEMU machines; default $QEMU_SRC)")
    ap.add_argument("--iris", type=pathlib.Path, help="the iris binary, a ci_clock build with the bus trace (indy)")
    ap.add_argument("--iris-src", type=pathlib.Path, help="the iris checkout it was built from, for the revision in meta.json")
    ap.add_argument("--machine", default="o2", choices=sorted(MACHINES))
    ap.add_argument("--firmware", type=pathlib.Path, required=True, help="flash image (o2: 512 KiB)")
    ap.add_argument("--out", type=pathlib.Path, required=True)
    ap.add_argument("--limit", type=int, default=6_000_000, help="record cap (required)")
    ap.add_argument("--stop-text", help="end once the console has sent this text")
    ap.add_argument("--stop-ic", type=int, help="end at this instruction count")
    ap.add_argument("--ram", action="store_true", help="also record RAM stores")
    ap.add_argument("--tb", action="store_true", help="record each block's first run")
    ap.add_argument("--steady", action="store_true",
                    help="origin300: skip the RCU thread's kicks of the vCPU loop (steady.gdb) so two runs schedule alike")
    ap.add_argument("--dev", action="append", default=[], metavar="LINE",
                    help="a further plugin `dev` line, such as 'dev allcpus' (repeatable)")
    ap.add_argument("--timeout", type=int, default=1800)
    ap.add_argument("--idle-timeout", type=int, default=120,
                    help="seconds the trace may stop growing before the run counts as stalled")
    ap.add_argument("--screendump", metavar="NAME",
                    help="take a QMP screendump (a .ppm name) at the end record, into --out")
    ap.add_argument("--rtc", default="vm,base=2026-01-01T00:00:00")
    ap.add_argument("--io-prom", type=pathlib.Path, help="origin2000: the base I/O card's flash image (io6prom.img), laid beside the PROM")
    ap.add_argument("--disk", type=pathlib.Path, help="indy, indigo2: the SCSI 1 disk's first bytes, such as a volume header (default empty); padded to 64 MiB")
    ap.add_argument("--link-map", type=pathlib.Path, help="the address map of a free-linked --firmware, recorded in meta.json")
    ap.add_argument("--cpu", help="CPU offering, such as R10000")
    ap.add_argument("--le", action="store_true",
                    help="o2: run the CPU little-endian (big-endian=off) and decode the trace as one")
    ap.add_argument("--assets", type=pathlib.Path,
                    default=env_path("LAUNCHER_ASSETS"),
                    help="origin300: the user's assets directory (default $LAUNCHER_ASSETS)")
    ap.add_argument("--set", action="append", default=[], metavar="NAME=VALUE",
                    help="a further launcher setting, such as password-clear-input=0")
    ap.add_argument("--build-image-id", metavar="sha256:ID",
                    help="run in this existing Launcher build image, so the launch does not wait behind image builds")
    a = ap.parse_args()
    if bool(a.stop_text) == bool(a.stop_ic):
        ap.error("give one of --stop-text and --stop-ic")
    mc = MACHINES[a.machine]
    if mc["flash"] and a.firmware.stat().st_size != mc["flash"]:
        ap.error("the flash image must be exactly %d bytes" % mc["flash"])
    a.out.mkdir(parents=True, exist_ok=True)
    if mc.get("emulator") == "iris":
        if not a.iris or not a.stop_text:
            ap.error("%s runs on iris: give --iris and --stop-text" % a.machine)
        return run_iris(a, mc)
    if not a.origami or not a.qemu:
        ap.error("%s runs on QEMU: give --origami and --qemu (or set ORIGAMI and QEMU_SRC)" % a.machine)
    runs = runs_root()

    spec = ["dev", f"dev limit {a.limit}"]
    if a.ram:
        spec.append("dev ram")
    if a.tb:
        spec.append("dev tb")
    spec += mc.get("spec", []) + a.dev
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
        if mc.get("io_prom"):
            if not a.io_prom:
                ap.error("%s needs --io-prom" % a.machine)
            shutil.copyfile(a.io_prom, root / "assets" / "firmware" / "io6prom.img")

    cmd = [str(a.origami / "tools" / "origami"), "run", "prom", "--machine", a.machine,
           "--src", str(a.qemu), "--no-build", "--assets-root", str(root), *fw_args, "--emu-id", "42",
           "--icount", "3", "--rtc", a.rtc, "--pc-trace", str(spec_path), "--background"]
    if a.steady:
        cmd.append("--paused")
    for s in mc["settings"]:
        cmd += ["--set", s]
    cmd += mc["extra"]
    for s in a.set:
        cmd += ["--set", s]
    if a.cpu:
        cmd += ["--cpu", a.cpu]
    if a.build_image_id:
        cmd += ["--build-image-id", a.build_image_id]
    proc = subprocess.run(cmd, capture_output=True, text=True)
    m = re.search(r"^(prom-\d+T\d+-[0-9a-f]+)$", proc.stdout, re.M)
    if proc.returncode or not m:
        print(proc.stdout, proc.stderr, file=sys.stderr)
        return 1
    run = m.group(1)
    run_dir = runs / run
    trace = run_dir / "pc-trace.txt.dev.jsonl"
    print("run", run, flush=True)
    origami = str(a.origami / "tools" / "origami")
    if a.steady and (err := steady_start(origami, run, run_dir)):
        print("steady:", err, file=sys.stderr)
        return 1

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
    if a.steady:
        subprocess.run([origami, "qemu-gdb", run, "--stop"], capture_output=True)
    subprocess.run([origami, "qmp", run, "quit"], capture_output=True)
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
        **link_map_meta(a),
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
