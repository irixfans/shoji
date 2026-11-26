#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Run the loader on QEMU and save the serial console.

    run-qemu.py o2|ip27|ip35|ip30 QEMU-SYSTEM-MIPS64 FLASH.BIN RAMDISK.IMG SERIAL.LOG [SECONDS] [CPU]

The O2 runs the product profile (R5000 module, 1 GiB) and devarc programs the CRIME
banks itself. The disk image lands in RAM through the generic loader device. The Origin 300
(ip35) takes no RAM disk: its node RAM answers only once the stage has written the Bedrock's
memory configuration, so a loader device would write into nothing. Pass "-" and a stage that reads its disk.

DEVARC_HMP runs monitor commands at the end; DEVARC_SHOTS="SECONDS:PPM,..." takes screendumps on the way and
DEVARC_INPUT="SECONDS:COMMAND|..." sends monitor commands (keys, mouse) at those times. A time may carry a gate,
"SECONDS@X+Y+W+H+SHA256:...": the event waits until that crop of the screen hashes to SHA256 (the digest
`bootcheck hash` prints), at most until SECONDS-20 of the run, so a slow host does not miss its keys. With
DEVARC_STOP_AFTER=N the run ends N seconds after its last event instead of at SECONDS.
DEVARC_SEQ="DELAY:COMMAND|..." runs monitor commands one after another, each DELAY seconds after the one before finished
(the first after the start), and a gate ("DELAY@X+Y+W+H+SHA256") holds a command until the screen matches as above; a
`host FILE CMD ARGS...` command starts a host program with its output in FILE, so a script can follow the guest
without guessing how slow the host is.
DEVARC_SCRIPT="STEP|STEP|..." runs after the timed events: the steps `bootcheck proof` writes (see `run_script` in
tools/bootcheck/bootcheck), which wait for screens, send keys, type text and save screendumps. If one never finishes the
screen is saved in SERIAL.LOG.failed.ppm.
"""
import hashlib
import importlib.machinery
import importlib.util
import os
import shlex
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
    s.settimeout(600)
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


def crop_sha(path, x, y, w, h):
    """SHA-256 of a crop of a P6 screendump, as `bootcheck hash` computes it."""
    _, dims, _, rgb = open(path, "rb").read().split(b"\n", 3)
    iw = int(dims.split()[0])
    m = hashlib.sha256()
    for row in range(y, y + h):
        m.update(rgb[(row * iw + x) * 3:(row * iw + x + w) * 3])
    return m.hexdigest()


def wait_screen(mon, board, gate, deadline, tmp):
    """Polls the screen until the gate's crop matches or the deadline passes."""
    x, y, w, h, sha = gate.split("+")
    while time.time() < deadline:
        monitor(mon, "screendump " + tmp)
        try:
            if crop_sha(tmp, int(x), int(y), int(w), int(h)) == sha:
                time.sleep(2)  # let the window finish drawing
                return
        except (OSError, ValueError, IndexError):
            pass
        idle(mon, board, 3)


def bootcheck():
    """tools/bootcheck/bootcheck as a module, for its script runner."""
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "tools", "bootcheck", "bootcheck")
    loader = importlib.machinery.SourceFileLoader("bootcheck", path)
    mod = importlib.util.module_from_spec(importlib.util.spec_from_loader("bootcheck", loader))
    loader.exec_module(mod)
    return mod


class Console:
    """The monitor as the script runner's keyboard and screen."""
    ext = "ppm"
    # QEMU key names for the characters a typed step may hold; letters and digits are their own names
    NAMES = {" ": "spc", "\\": "backslash", ".": "dot", ",": "comma", "/": "slash", "-": "minus", ":": "shift-semicolon", "_": "shift-minus"}

    def __init__(self, mon, gap):
        self.mon, self.gap = mon, gap

    def screen(self, path):
        monitor(self.mon, "screendump " + path)

    def key(self, name):
        monitor(self.mon, "sendkey " + name)

    def type(self, text):
        for c in text:
            self.key(self.NAMES.get(c, c))
            time.sleep(self.gap)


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


RESTART_LINE = b"windo2 HAL: cold reset"
LOG = None
restarts = 0


def idle(mon, board, seconds):
    """Sleeps. On the Origin boards it also puts the processors back little-endian after a restart the guest asked for:
    a Hub port reset brings them back big-endian (QEMU's ip27 manual page), and the stage in flash is little-endian code.
    On the O2 it resets the machine when the HAL says it set CRIME's cold-reset bit, which the model refuses to act on."""
    global restarts
    end = time.time() + seconds
    while end > time.time():
        time.sleep(min(end - time.time(), 0.3))
        if board == "o2" and LOG and os.path.exists(LOG):
            seen = open(LOG, "rb").read().count(RESTART_LINE)
            if seen > restarts:
                restarts = seen
                print("run-qemu: the guest asked for a cold reset; the machine is reset", file=sys.stderr)
                monitor(mon, "system_reset")
                monitor(mon, "cont")  # the machine was started with -S, and a reset stops it again
        if board in ("ip27", "ip35") and '"big"' in monitor(mon, "qom-get /machine x-cpu-byte-order"):
            print("run-qemu: the guest restarted; the processors are little-endian again", file=sys.stderr)
            switch_little(mon)


def main():
    global LOG
    board, qemu, flash, disk, log = sys.argv[1:6]
    LOG = log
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
        elif board == "ip30":
            # the Octane's flash holds the stage at its reset vector; its RAM answers at physical 0 only with
            # the emulator-only bank wrap, and the CPU restarts little-endian into the stage
            cmd = [qemu, "-M", os.environ.get("DEVARC_MACHINE", "octane") + ",x-heart-bank-wrap=on",
                   "-m", os.environ.get("DEVARC_MEM", "128M"), "-bios", flash, "-S"]
            if cpu:
                cmd += ["-cpu", cpu]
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
        hosts = []
        try:
            if board in ("ip27", "ip35", "ip30"):
                switch_little(mon)
            if send:
                import socket
                delay, text = send.split(":", 1)
                idle(mon, board, float(delay))
                c = socket.socket(socket.AF_UNIX)
                c.connect(f"{d}/ser")
                c.sendall(text.encode().decode("unicode_escape").encode())
                idle(mon, board, max(secs - float(delay), 0))
            else:
                # DEVARC_SHOTS="SECONDS:PATH,...": a screendump at each time; DEVARC_INPUT="SECONDS:HMP|...":
                # monitor commands (sendkey, mouse_move) at each time; then the usual wait
                t0 = time.time()
                events = []
                for shot in os.environ.get("DEVARC_SHOTS", "").split(","):
                    if shot:
                        at, path = shot.split(":", 1)
                        events.append((at, "screendump " + path))
                for ev in os.environ.get("DEVARC_INPUT", "").split("|"):
                    if ev:
                        at, hmp = ev.split(":", 1)
                        events.append((at, hmp))
                for at, hmp in sorted(events, key=lambda e: float(e[0].split("@")[0])):
                    at, _, gate = at.partition("@")
                    idle(mon, board, max(float(at) - (time.time() - t0), 0))
                    if gate:
                        wait_screen(mon, board, gate, t0 + secs - 20, f"{d}/gate.ppm")
                    monitor(mon, hmp)
                for step in os.environ.get("DEVARC_SEQ", "").split("|"):
                    if not step:
                        continue
                    at, hmp = step.split(":", 1)
                    at, _, gate = at.partition("@")
                    time.sleep(float(at))
                    if gate:
                        wait_screen(mon, board, gate, t0 + secs - 20, f"{d}/gate.ppm")
                    if hmp.startswith("host "):
                        out, cmd = hmp[5:].split(" ", 1)
                        hosts.append(subprocess.Popen(shlex.split(cmd), stdin=subprocess.DEVNULL, stdout=open(out, "wb"),
                                                      stderr=subprocess.STDOUT))
                    else:
                        monitor(mon, hmp)
                if os.environ.get("DEVARC_SCRIPT"):
                    bc = bootcheck()
                    bc.run_script(os.environ["DEVARC_SCRIPT"], Console(mon, bc.KEY_GAP), t0 + secs - 20, log + ".failed.ppm")
                stop = os.environ.get("DEVARC_STOP_AFTER")
                idle(mon, board, float(stop) if stop else max(secs - (time.time() - t0), 0))
            regs = monitor(mon, "info registers")
            for extra in os.environ.get("DEVARC_HMP", "").split(";"):
                if extra:
                    regs += "\n== " + extra + "\n" + monitor(mon, extra)
            open(log + ".regs", "w").write(regs)
        finally:
            for h in hosts:
                if h.poll() is None:
                    h.kill()
            p.kill()
            p.wait()


main()
