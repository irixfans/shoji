#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Run hello.bin on QEMU's O2 and print what it did.

    run-qemu.py QEMU-SYSTEM-MIPS64 hello.bin [R5000|R10000] [big]

The image is little-endian unless the last argument is "big".

The register-test profile needs the qtest protocol, so this speaks it over a
socket (readl/readq) instead of reading the guest through a monitor.
"""
import json
import os
import socket
import subprocess
import sys
import tempfile
import time

RESULT = 0x3000  # physical; the firmware's RESULT in main.rs minus 0xa0000000


def conn(path):
    for _ in range(100):
        try:
            s = socket.socket(socket.AF_UNIX)
            s.connect(path)
            return s
        except OSError:
            time.sleep(0.1)
    raise SystemExit(f"no socket {path}")


def main():
    qemu, flash = sys.argv[1:3]
    big = sys.argv[-1] == "big"
    cpu = sys.argv[3] if len(sys.argv) > 3 and sys.argv[3] != "big" else "R5000"
    cpuarg = "R5000,x-r5000-ec=3,x-r5000-ep=5" if cpu == "R5000" else cpu
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as d:
        qt, qmp, ser = f"{d}/qt", f"{d}/qmp", f"{d}/serial"
        p = subprocess.Popen([
            qemu, "-M",
            "o2,register-test-profile=on,password-clear-input=0,"
            f"rom-image={flash},rom-size=524288,rom-offset=0,rom-pad-byte=238"
            + ("" if big else ",x-little-endian=on"),
            "-cpu", cpuarg, "-m", "64M", "-nodefaults", "-display", "none",
            "-serial", f"file:{ser}", "-accel", "tcg,thread=single", "-S",
            "-qtest", f"unix:{qt},server=on,wait=off", "-qtest-log", "/dev/null",
            "-qmp", f"unix:{qmp},server=on,wait=off"])
        try:
            q = conn(qt).makefile("rw", buffering=1)
            m = conn(qmp).makefile("rw", buffering=1)
            m.readline()
            for cmd in ("qmp_capabilities", "cont"):
                m.write(json.dumps({"execute": cmd}) + "\n")
                while "return" not in m.readline():
                    pass

            def rd(n, addr):
                # "read" returns raw bytes; readl/readq follow the qemu binary's
                # byte order, which is big-endian here.
                q.write(f"read {addr:#x} {n}\n")
                raw = bytes.fromhex(q.readline().split()[1][2:])
                return int.from_bytes(raw, "big" if big else "little")

            end = time.time() + 30
            while rd(8, RESULT + 8) == 0 and time.time() < end:
                time.sleep(0.2)
            if time.time() >= end:
                m.write(json.dumps({"execute": "human-monitor-command",
                                    "arguments": {"command-line": "info registers"}}) + "\n")
                print(json.loads(m.readline()).get("return", ""))
            cfg = rd(4, RESULT)
            sd = rd(8, RESULT + 8)
            print(f"cpu={cpu} Config0={cfg:#010x} ram[0x3008]={sd:#018x}")
            print("serial:", open(ser, "rb").read())
        finally:
            p.kill()
            p.wait()


main()
