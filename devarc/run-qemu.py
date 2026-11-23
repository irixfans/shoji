#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Run the loader on QEMU and save the serial console.

    run-qemu.py o2|ip27 QEMU-SYSTEM-MIPS64 FLASH.BIN RAMDISK.IMG SERIAL.LOG [SECONDS] [CPU]

O2 needs the register-test profile, which QEMU only allows under qtest, so the
O2 command line carries a qtest socket nobody talks to. The disk image lands in
RAM through the generic loader device.
"""
import os
import subprocess
import sys
import tempfile
import time

DISK_AT = 0x4000000  # RAMDISK_PHYS in both board files


def monitor(path, cmd):
    """One HMP command over the monitor socket; the guest's registers at exit."""
    import socket
    s = socket.socket(socket.AF_UNIX)
    s.settimeout(5)
    s.connect(path)
    s.recv(4096)
    s.sendall(cmd.encode() + b"\n")
    out = b""
    try:
        while b"(qemu)" not in out[len(cmd):]:
            out += s.recv(65536)
    except OSError:
        pass
    return out.decode(errors="replace")


def main():
    board, qemu, flash, disk, log = sys.argv[1:6]
    secs = float(sys.argv[6]) if len(sys.argv) > 6 else 60
    cpu = sys.argv[7] if len(sys.argv) > 7 else None
    loader = ["-device", f"loader,file={disk},addr={DISK_AT:#x},force-raw=on"]
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as d:
        if board == "o2":
            cmd = [qemu, "-M",
                   f"o2,register-test-profile=on,password-clear-input=0,rom-image={flash},"
                   "rom-size=524288,rom-offset=0,rom-pad-byte=238,x-little-endian=on",
                   "-cpu", cpu or "R5000,r5000-ec=3,r5000-ep=5", "-m", "128M",
                   "-qtest", f"unix:{d}/qt,server=on,wait=off", "-qtest-log", "/dev/null",
                   "-accel", "tcg,thread=single"]
        else:
            cmd = [qemu, "-M", "origin200,x-little-endian=on", "-m", "128M", "-smp", "1",
                   "-bios", flash]
            if cpu:
                cmd += ["-cpu", cpu]
        cmd += os.environ.get("DEVARC_QEMU_ARGS", "").split()
        mon = f"{d}/mon"
        cmd += ["-monitor", f"unix:{mon},server=on,wait=off"]
        cmd += loader + ["-nodefaults", "-display", "none"]
        send = os.environ.get("DEVARC_SEND")  # "SECONDS:TEXT" typed on the console
        if send:
            cmd += ["-chardev", f"socket,id=u,path={d}/ser,server=on,wait=off,logfile={log}"]
        else:
            cmd += ["-chardev", f"file,id=u,path={log}"]
        cmd += ["-serial", "chardev:u"]
        p = subprocess.Popen(cmd, stdin=subprocess.DEVNULL)
        try:
            if send:
                import socket
                delay, text = send.split(":", 1)
                time.sleep(float(delay))
                c = socket.socket(socket.AF_UNIX)
                c.connect(f"{d}/ser")
                c.sendall(text.encode().decode("unicode_escape").encode())
                time.sleep(max(secs - float(delay), 0))
            else:
                time.sleep(secs)
            regs = monitor(mon, "info registers")
            for extra in os.environ.get("DEVARC_HMP", "").split(";"):
                if extra:
                    regs += "\n== " + extra + "\n" + monitor(mon, extra)
            open(log + ".regs", "w").write(regs)
        finally:
            p.kill()
            p.wait()


main()
