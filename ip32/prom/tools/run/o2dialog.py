#!/usr/bin/env python3
"""Boot an O2 PROM image on QEMU and play serial steps on the console, with no run tool in the way.

usage: o2dialog.py --qemu BIN [--cpu NAME] [--clear-input] [--gdb SOCKET] [--timeout S] [--settle S]
                   [--qemu-arg ARG]... IMAGE OUTDIR [-- STEP...]
  STEP: expect:TEXT | send:TEXT | sendcr:TEXT   (ordered; sendcr adds a carriage return)
The first MACE serial port's bytes go to OUTDIR/mace-a.log, the second's to mace-b.log, QEMU's own output to qemu.out.
Exit 0 when every expect was seen, 1 when one timed out, 2 on a QEMU that did not come up.
The launch is the O2's catalogue profile (R10000, 1 GiB, fixed instruction clock, virtual-time clock), as the test bench's QEMU takes it.
--gdb gives QEMU a gdbstub on the UNIX socket SOCKET for a debugger to attach to.
"""
import argparse
import os
import pathlib
import socket
import subprocess
import sys
import tempfile
import time

FLASH_BYTES = 524288
SETTINGS = ["rom-at29c040a-protection=disabled", "rom-at29c040a-lower-lock=unlocked", "rom-at29c040a-upper-lock=unlocked"]


def parse(argv):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--qemu", required=True, type=pathlib.Path, help="qemu-system-mips64 with the O2 machine")
    ap.add_argument("--cpu", default="R10000")
    ap.add_argument("--clear-input", action="store_true", help="leave the password bypass jumper off (default: read as on)")
    ap.add_argument("--gdb", metavar="SOCKET", help="serve QEMU's gdbstub on this UNIX socket")
    ap.add_argument("--timeout", type=float, default=300, help="seconds each expect may wait")
    ap.add_argument("--settle", type=float, default=2, help="seconds to keep reading after the last step")
    ap.add_argument("--qemu-arg", action="append", default=[], help="a further QEMU argument (repeatable)")
    ap.add_argument("image", type=pathlib.Path)
    ap.add_argument("out", type=pathlib.Path)
    ap.add_argument("steps", nargs="*")
    a = ap.parse_args(argv)
    a.steps = [s for s in a.steps if s != "--"]
    return a


def steps(texts):
    out = []
    for t in texts:
        kind, _, body = t.partition(":")
        data = body.encode("utf-8", "surrogateescape")
        if kind == "expect":
            out.append(("expect", data))
        elif kind in ("send", "sendcr"):
            out.append(("send", data + (b"\r" if kind == "sendcr" else b"")))
        else:
            sys.exit("o2dialog: step %r is not expect:, send: or sendcr:" % t)
    return out


def command(a, flash, d):
    machine = (f"o2,rom-image={flash},rom-size={FLASH_BYTES},rom-offset=0,rom-pad-byte=255,"
               f"password-clear-input={1 if a.clear_input else 0},{','.join(SETTINGS)},emu-id=42")
    cmd = [str(a.qemu), "-accel", "tcg,thread=single", "-icount", "shift=3,align=off,sleep=off",
           "-rtc", "base=2026-01-01T00:00:00,clock=vm", "-M", machine, "-cpu", a.cpu, "-m", "1024", "-smp", "1",
           "-nodefaults", "-display", "none", "-qmp", f"unix:{d}/qmp,server=on,wait=off"]
    if a.gdb:
        cmd += ["-gdb", f"unix:{a.gdb},server=on,wait=off"]
    for port, name in (("a", "mace_a"), ("b", "mace_b")):
        cmd += ["-chardev", f"socket,id={name},path={d}/{name},server=on,wait=off,logfile={a.out}/mace-{port}.log,logappend=on",
                "-serial", f"chardev:{name}"]
    return cmd + a.qemu_arg


def play(sock, plan, timeout):
    """Run the steps on the console socket. Returns 0, or 1 when an expect did not come within `timeout`."""
    seen = b""
    for kind, data in plan:
        if kind == "send":
            sock.sendall(data)
            continue
        end = time.time() + timeout
        while data not in seen:
            left = end - time.time()
            if left <= 0:
                return 1
            sock.settimeout(left)
            try:
                chunk = sock.recv(65536)
            except (socket.timeout, OSError):
                return 1
            if not chunk:
                return 1
            seen += chunk
        seen = seen[seen.index(data) + len(data):]
    return 0


def quit_qemu(proc, qmp):
    try:
        with socket.socket(socket.AF_UNIX) as s:
            s.settimeout(5)
            s.connect(qmp)
            s.sendall(b'{"execute":"qmp_capabilities"}\n{"execute":"quit"}\n')
            s.recv(4096)
    except OSError:
        pass
    try:
        proc.wait(timeout=10)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait()


def main(argv):
    a = parse(argv)
    plan = steps(a.steps)
    a.out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="o2d-", dir=os.environ.get("XDG_RUNTIME_DIR")) as d:
        image = a.image.read_bytes()
        if len(image) > FLASH_BYTES:
            sys.exit("o2dialog: %s is larger than the %d-byte flash" % (a.image, FLASH_BYTES))
        (pathlib.Path(d) / "flash.bin").write_bytes(image.ljust(FLASH_BYTES, b"\xff"))
        cmd = command(a, f"{d}/flash.bin", d)
        print("run", " ".join(cmd), flush=True)
        proc = subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=open(a.out / "qemu.out", "w"), stderr=subprocess.STDOUT)
        sock = socket.socket(socket.AF_UNIX)
        for _ in range(300):
            if proc.poll() is not None:
                print("o2dialog: QEMU exited with status %d before its console was up (see %s)" % (proc.returncode, a.out / "qemu.out"), file=sys.stderr)
                return 2
            try:
                sock.connect(f"{d}/mace_a")
                break
            except OSError:
                time.sleep(0.1)
        else:
            proc.kill()
            print("o2dialog: the console socket never appeared", file=sys.stderr)
            return 2
        try:
            rc = play(sock, plan, a.timeout)
            time.sleep(a.settle)
        finally:
            quit_qemu(proc, f"{d}/qmp")
    print("console rc %d" % rc)
    return rc


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
