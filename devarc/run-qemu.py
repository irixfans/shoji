#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Run the loader on QEMU and save the serial console.

    run-qemu.py o2|ip27|ip35 QEMU-SYSTEM-MIPS64 FLASH.BIN RAMDISK.IMG SERIAL.LOG [SECONDS] [CPU]

The O2 runs the product profile (R5000 module, 1 GiB) and devarc programs the CRIME
banks itself. The disk image lands in RAM through the generic loader device. The Origin 300
(ip35) takes no RAM disk: its node RAM answers only once the stage has written the Bedrock's
memory configuration, so a loader device would write into nothing. Pass "-" and a stage that reads its disk.

DEVARC_HMP runs monitor commands at the end; DEVARC_SHOTS="SECONDS:PPM,..." takes screendumps on the way and
DEVARC_INPUT="SECONDS:COMMAND|..." sends monitor commands (keys, mouse) at those times.
"""
import os
import subprocess
import sys
import tempfile
import time

DISK_AT = {"o2": 0xdfc000, "ip27": 0x4000000}  # RAMDISK_PHYS in the board files
# The Origin 300 machine takes a PROM image of exactly this size (QEMU prom-image.rst).
IP35_PROM_BYTES = 1476264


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


def switch_little(mon):
    """Restart every CPU little-endian at the reset vector, then run: the stage in flash is
    little-endian code, so the machine is held (-S) until the order is set."""
    for _ in range(100):
        if os.path.exists(mon):
            break
        time.sleep(0.1)
    monitor(mon, "qom-set /machine x-cpu-byte-order little")
    for _ in range(100):
        if "little" in monitor(mon, "qom-get /machine x-cpu-byte-order"):
            break
        time.sleep(0.1)
    else:
        raise SystemExit("run-qemu: the CPUs did not restart little-endian")
    monitor(mon, "cont")


def main():
    board, qemu, flash, disk, log = sys.argv[1:6]
    secs = float(sys.argv[6]) if len(sys.argv) > 6 else 60
    cpu = sys.argv[7] if len(sys.argv) > 7 else None
    # "-" for a stage that reads its disk from the SCSI bus and has no RAM disk
    loader = [] if disk == "-" else ["-device", f"loader,file={disk},addr={DISK_AT[board]:#x},force-raw=on"]
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as d:
        if board == "o2":
            # The product profile: the R5000 module, 1 GiB and a stated flash state. Its flash
            # part wants the whole 512 KiB image, so pad ours.
            full = f"{d}/flash-full.bin"
            open(full, "wb").write(open(flash, "rb").read().ljust(524288, b"\xee"))
            cmd = [qemu, "-M",
                   f"o2,password-clear-input=0,rom-image={full},rom-size=524288,rom-offset=0,"
                   "rom-pad-byte=238,rom-at29c040a-protection=disabled,"
                   "rom-at29c040a-lower-lock=unlocked,rom-at29c040a-upper-lock=unlocked,"
                   "emu-id=42,processor=r5000-200mhz-1mb",
                   "-cpu", cpu or "R5000,r5000-ec=3,r5000-ep=5,big-endian=off", "-m", "1G",
                   "-accel", "tcg,thread=single"]
        elif board == "ip35":
            full = f"{d}/flash-full.bin"
            open(full, "wb").write(open(flash, "rb").read().ljust(IP35_PROM_BYTES, b"\xff"))
            cmd = [qemu, "-M", os.environ.get("DEVARC_MACHINE", "origin300"), "-cpu", cpu or "R14000",
                   "-m", os.environ.get("DEVARC_MEM", "512M"), "-smp", os.environ.get("DEVARC_SMP", "2"),
                   "-bios", full, "-S"]
        else:
            machine = os.environ.get("DEVARC_MACHINE", "origin200")  # or origin2000
            cmd = [qemu, "-M", machine, "-m", os.environ.get("DEVARC_MEM", "128M"), "-smp", os.environ.get("DEVARC_SMP", "1"),
                   "-bios", flash, "-S"]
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
        if board == "ip35":
            cmd += ["-serial", "null"]  # the L1 is the first serial line; the IOC3's port A follows
        cmd += ["-serial", "chardev:u"]
        # DEVARC_SERIAL_B: a chardev spec for the second serial port (the IOC3's port B, NT's COM1 under ioc3ser)
        if os.environ.get("DEVARC_SERIAL_B"):
            cmd += ["-serial", os.environ["DEVARC_SERIAL_B"]]
        p = subprocess.Popen(cmd, stdin=subprocess.DEVNULL)
        try:
            if board in ("ip27", "ip35"):
                switch_little(mon)
            if send:
                import socket
                delay, text = send.split(":", 1)
                time.sleep(float(delay))
                c = socket.socket(socket.AF_UNIX)
                c.connect(f"{d}/ser")
                c.sendall(text.encode().decode("unicode_escape").encode())
                time.sleep(max(secs - float(delay), 0))
            else:
                # DEVARC_SHOTS="SECONDS:PATH,...": a screendump at each time; DEVARC_INPUT="SECONDS:HMP|...":
                # monitor commands (sendkey, mouse_move) at each time; then the usual wait
                t0 = time.time()
                events = []
                for shot in os.environ.get("DEVARC_SHOTS", "").split(","):
                    if shot:
                        at, path = shot.split(":", 1)
                        events.append((float(at), "screendump " + path))
                for ev in os.environ.get("DEVARC_INPUT", "").split("|"):
                    if ev:
                        at, hmp = ev.split(":", 1)
                        events.append((float(at), hmp))
                for at, hmp in sorted(events, key=lambda e: e[0]):
                    time.sleep(max(at - (time.time() - t0), 0))
                    monitor(mon, hmp)
                time.sleep(max(secs - (time.time() - t0), 0))
            regs = monitor(mon, "info registers")
            for extra in os.environ.get("DEVARC_HMP", "").split(";"):
                if extra:
                    regs += "\n== " + extra + "\n" + monitor(mon, extra)
            open(log + ".regs", "w").write(regs)
        finally:
            p.kill()
            p.wait()


main()
