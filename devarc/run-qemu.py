#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Run the loader on QEMU and save the serial console.

    run-qemu.py o2|ip27|ip35|ip30|ip27prom|ip27le|ip35prom QEMU-SYSTEM-MIPS64 FLASH.BIN RAMDISK.IMG SERIAL.LOG [SECONDS] [CPU]

The O2 runs the product profile (R5000 module, 1 GiB) and devarc programs the CRIME
banks itself. The disk image lands in RAM through the generic loader device. The Origin 300
(ip35) takes no RAM disk: its node RAM answers only once the stage has written the Bedrock's
memory configuration, so a loader device would write into nothing. Pass "-" and a stage that reads its disk.

ip27prom is the Origin 200 as the chain loader boots it: FLASH.BIN is SGI's stock PROM payload, the machine runs from the
reset vector with no byte-order property, and DEVARC_PRELUDE="STEP;STEP;..." drives the PROM's menu first. A STEP is
`expect:TEXT` or `expect:TEXT#N` (wait for the console to show TEXT, N times; `\\x1b` in TEXT is the escape byte), `send:TEXT` (type it and Enter), `raw:TEXT` (type it as written, with \\r and \\x1b escapes, no Enter added), `sleep:SECONDS`,
`gate:X+Y+W+H+SHA` (wait for that crop of the screen, as DEVARC_INPUT's gates do) or `key:NAME` (a monitor `sendkey`, to log on to NT between menus).
An `expect` gives up after EXPECT_SECS (600); on ip35prom the count restarts at every write to the flash, so a slow rewrite is waited out.
The disks (the boot disk with the shim, the NT disk) are DEVARC_QEMU_ARGS. A little-endian restart comes from the node's
flash, as the chain loader makes it, so the restart hack of the other Origin boards is off.

ip27le is the Origin 200 with a little-endian PROM in its own boot flash (`tools/pack/ip27le.py`): FLASH.BIN is bound as the node's
flash, so the machine reads the image's mode word at power-on (a `-bios` image's is the machine's, big-endian), and the run works on a copy.

ip35prom is the Origin 300 the same way: FLASH.BIN is the 16 MiB boot flash `tools/bootcheck/ip35flash` seeds from SGI's 6.210 payload,
bound as the node's writable pflash (programs persist across the guest's resets, in a snapshot overlay), and the first serial line, the
L1's, carries the PROM's menu. The IOC3's port A, the second line, is where the little-endian stage talks; both go to SERIAL.LOG.
With DEVARC_STAGE_INPUT=1 that second line is a socket too, so a prelude step `stage:TEXT` types TEXT and Enter to the stage.
DEVARC_MACHINE names another IP35 machine (`fuel,nodes=1`); DEVARC_NVRAM=DIR adds the nvram0 and nvram0-clock stores
that `qemu-sgi-machine-init` made in DIR, which the IO9 machines need, and the flash is then bound as a block node; with DEVARC_NVRAM_KEEP=1 the run's copies go back to DIR when QEMU has stopped.

On the o2 board, DEVARC_O2_BYTE_ORDER=big starts the CPU big-endian instead (the module's mode PROM would; see o2_byte_order), and
DEVARC_PRELUDE drives the PROM's menu as above.

DEVARC_HMP runs monitor commands at the end; DEVARC_SHOTS="SECONDS:PPM,..." takes screendumps on the way and
DEVARC_INPUT="SECONDS:COMMAND|..." sends monitor commands (keys, mouse) at those times. A time may carry a gate,
"SECONDS@X+Y+W+H+SHA256:...": the event waits until that crop of the screen hashes to SHA256 (the digest
`bootcheck hash` prints), at most until SECONDS-20 of the run, so a slow host does not miss its keys. With
DEVARC_STOP_AFTER=N the run ends N seconds after its last event instead of at SECONDS.
DEVARC_UNTIL_LOG=TEXT ends the run once the console log shows TEXT (SECS still caps it), DEVARC_STOP_AFTER seconds later.
DEVARC_QUIT=1 asks QEMU to quit through the monitor at the end, so its files are closed cleanly, before the kill.
DEVARC_NO_THP=1 turns transparent huge pages off for QEMU. QEMU asks for them, and a host short of free 2 MiB pages can then stall
a guest processor each time it touches new memory.
DEVARC_EXPECT_EXIT=FILE: after the script, waits for QEMU to quit by itself (a guest power-off asks it to) until the run's time is up, and writes
what happened to FILE (see wait_exit) for a check's blob. Nothing is sent to the monitor once QEMU has gone.
DEVARC_STOP_DUMP=FILE ends the run at the first "*** STOP:" the console shows and saves the guest's RAM (physical 0 up to DEVARC_MEM, at
most 512 MiB) to FILE, and each further node's share to FILE.nodeN, with the monitor's pmemsave, so a rare bug check can be read after the
fact: the faulting thread's stack and the callers' registers are in it. Left unset, a run sits at a STOP until its time is up.
A screen a gate or script step never shows saves the same files, once, so a stalled guest can be read too.
On the Origin 200 and 2000, "processor N not started" on the console saves every processor's registers, the SPB and the
restart blocks to the log's name plus .launch.
DEVARC_SEQ="DELAY:COMMAND|..." runs monitor commands one after another, each DELAY seconds after the one before finished
(the first after the start), and a gate ("DELAY@X+Y+W+H+SHA256") holds a command until the screen matches as above; a
`host FILE CMD ARGS...` command starts a host program with its output in FILE, so a script can follow the guest
without guessing how slow the host is.
DEVARC_VIDEO=PREFIX records the screen and the serial console for the whole run (`tools/bootcheck/videorec`): QEMU gets a QMP socket,
a capture process takes a screendump DEVARC_VIDEO_FPS times a second, and PREFIX.mp4 is encoded once QEMU has exited (DEVARC_VIDEO_ARGS
are `videorec encode`'s options).
DEVARC_SCRIPT="STEP|STEP|..." runs after the timed events: the steps `bootcheck proof` writes (see `run_script` in
tools/bootcheck/bootcheck), which wait for screens, send keys, type text and save screendumps. If one never finishes the
screen is saved in SERIAL.LOG.failed.ppm.
"""
import ctypes
import glob
import hashlib
import importlib.machinery
import importlib.util
import os
import pathlib
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import threading
import time

O2_MODULES = {"r5000": ("r5000-200mhz-1mb", "R5000,x-r5000-ec=3,x-r5000-ep=5,big-endian=off"),
              "r10000": ("r10000-195mhz-1mb", "R10000,big-endian=off")}
DISK_AT = {"o2": 0xdfc000, "ip27": 0x4000000}  # RAMDISK_PHYS in the board files
# The Origin 300 machine takes a PROM image of exactly this size (QEMU prom-image.rst).
IP35_PROM_BYTES = 1476264


PHASE = ["install"]  # "proof" once the proof stage's script runs


def o2_byte_order(cpu):
    """The module's CPU string with the byte order DEVARC_O2_BYTE_ORDER names (little by default).
    APPROXIMATION: a real module's mode PROM sets the order, not firmware; the line goes to stderr and the verdict repeats it."""
    order = os.environ.get("DEVARC_O2_BYTE_ORDER", "little")
    if order not in ("big", "little"):
        raise SystemExit("run-qemu: DEVARC_O2_BYTE_ORDER is big or little")
    if "big-endian=" not in cpu:
        raise SystemExit(f"run-qemu: the O2 CPU string {cpu!r} has no big-endian= setting to set")
    if os.environ.get("DEVARC_O2_BYTE_ORDER"):
        print(f"run-qemu: APPROXIMATION: the harness starts the O2 CPU {order}-endian; a real module's mode PROM does that", file=sys.stderr)
    return re.sub(r"big-endian=(on|off)", "big-endian=" + ("on" if order == "big" else "off"), cpu)


# The Octane's boot flash is 1 MiB; its flash PDS is the last 64 KiB block, so a stage bound there must end below it.
IP30_FLASH_BYTES = 1 << 20
IP30_PDS_START = IP30_FLASH_BYTES - (64 << 10)


def ip30_pds_block(entries):
    """The flash PDS block holding NAME=VALUE entries, laid out as the HAL's pds.rs writes it: a header (magic, erase count 1, ones' complement
    checksum), then one valid environment entry each. This stands in for variables an `arcinst` or `setenv` run left in a real machine."""
    def sum16(b):
        s = sum(int.from_bytes(b[i:i + 2].ljust(2, b"\0"), "big") for i in range(0, len(b), 2))
        while s > 0xFFFF:
            s = (s & 0xFFFF) + (s >> 16)
        return s
    h = bytearray(24)
    h[:4], h[4:8] = b"FPDS", (1).to_bytes(4, "big")
    h[22:] = (~sum16(h[:22]) & 0xFFFF).to_bytes(2, "big")
    for e in entries:
        data = e.encode() + b"\0"
        data += b"\0" * (len(data) & 1)
        if len(data) > 128:
            raise SystemExit(f"run-qemu: PDS entry {e!r} does not fit 128 bytes")
        h += bytes([1, len(data) // 2, 0xFF, 0xFF]) + data
    return bytes(h)


def ip30_command(qemu, flash, d, cpu=None):
    """The QEMU command for the Octane or Octane2 stage. The processor count is DEVARC_SMP (one by default; a -smp in DEVARC_QEMU_ARGS wins).
    The stage is `-bios` (a ROM, which a flash write cannot program) unless DEVARC_IP30_PFLASH is set: then a 1 MiB copy of it, erased
    above the stage, is the machine's own boot flash (`node0-flash`), so the HAL's flash PDS writes reach a part and the next run starts fresh.
    DEVARC_IP30_PDS (`NAME=VALUE;...`) seeds that block, as the variables an earlier arcinst left."""
    machine = os.environ.get("DEVARC_MACHINE", "octane") + ",x-heart-bank-wrap=on"
    cmd = [qemu, "-M", machine, "-m", os.environ.get("DEVARC_MEM", "128M")]
    if "-smp" not in os.environ.get("DEVARC_QEMU_ARGS", "").split():
        cmd += ["-smp", os.environ.get("DEVARC_SMP", "1")]
    if os.environ.get("DEVARC_IP30_PFLASH"):
        image = pathlib.Path(flash).read_bytes()
        # a stage ends below the PDS block; the PROM route's image is the whole part, its block erased
        if len(image) > IP30_FLASH_BYTES or image[IP30_PDS_START:].strip(b"\xff"):
            raise SystemExit(f"run-qemu: the image is {len(image)} bytes and holds data in the flash PDS block, which starts at {IP30_PDS_START}")
        image = image.ljust(IP30_FLASH_BYTES, b"\xff")
        if os.environ.get("DEVARC_IP30_PDS"):
            block = ip30_pds_block(os.environ["DEVARC_IP30_PDS"].split(";"))
            image = image[:IP30_PDS_START] + block.ljust(IP30_FLASH_BYTES - IP30_PDS_START, b"\xff")
        with open(f"{d}/flash.raw", "wb") as f:
            f.write(image)
        cmd[2] += ",node0-flash=flash"
        cmd += ["-blockdev", f"driver=file,filename={d}/flash.raw,node-name=flash"]
    else:
        cmd += ["-bios", flash]
    cmd.append("-S")
    if cpu:
        cmd += ["-cpu", cpu]
    return cmd


def monitor(path, cmd):
    """One HMP command over the monitor socket; the guest's registers at exit."""
    import socket
    s = socket.socket(socket.AF_UNIX)
    s.settimeout(600)
    s.connect(path)
    s.recv(4096)
    s.sendall(cmd.encode() + b"\n")
    if cmd.startswith("sendkey") and os.environ.get("DEVARC_KEYLOG"):
        # the keys a check sends, by phase, so a zero-key install can be asserted from the log
        with open(os.environ["DEVARC_KEYLOG"], "a") as f:
            f.write(f"{time.time():.1f} {PHASE[0]} {cmd}\n")
    out = b""
    try:
        while b"(qemu)" not in out[len(cmd):]:
            more = s.recv(65536)
            if not more:  # QEMU closed the monitor, as `quit` does
                break
            out += more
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
    """Polls the screen until the gate's crop matches (True) or the deadline passes (False)."""
    x, y, w, h, sha = gate.split("+")
    while time.time() < deadline:
        monitor(mon, "screendump " + tmp)
        try:
            if crop_sha(tmp, int(x), int(y), int(w), int(h)) == sha:
                time.sleep(2)  # let the window finish drawing
                return True
        except (OSError, ValueError, IndexError):
            pass
        idle(mon, board, 3)
    return False


def bootcheck():
    """tools/bootcheck/bootcheck as a module, for its script runner."""
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "tools", "bootcheck", "bootcheck")
    loader = importlib.machinery.SourceFileLoader("bootcheck", path)
    mod = importlib.util.module_from_spec(importlib.util.spec_from_loader("bootcheck", loader))
    loader.exec_module(mod)
    return mod


def videorec():
    """tools/bootcheck/videorec as a module, for the recording of a run."""
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "tools", "bootcheck", "videorec")
    loader = importlib.machinery.SourceFileLoader("videorec", path)
    mod = importlib.util.module_from_spec(importlib.util.spec_from_loader("videorec", loader))
    loader.exec_module(mod)
    return mod


class Console:
    """The monitor as the script runner's keyboard and screen."""
    ext = "ppm"
    # QEMU key names for the characters a typed step may hold; letters and digits are their own names
    NAMES = {" ": "spc", "\\": "backslash", ".": "dot", ",": "comma", "/": "slash", "-": "minus", ":": "shift-semicolon", "_": "shift-minus", ">": "shift-dot", "&": "shift-7", "*": "shift-8"}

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

    def mouse(self, dx, dy):
        monitor(self.mon, f"mouse_move {dx} {dy}")

    def button(self, mask):
        monitor(self.mon, f"mouse_button {mask}")

    def wheel(self, notches):
        monitor(self.mon, f"mouse_move 0 0 {notches}")


def wait_for_monitor(mon, proc, tries=100):
    """Wait for QEMU's monitor socket; a QEMU that quit instead (a stale socket file answers with a refusal) ends the run with its status."""
    for _ in range(tries):
        if proc is not None and proc.poll() is not None:
            sys.exit(f"run-qemu: QEMU exited with status {proc.returncode} before its monitor was up")
        if os.path.exists(mon):
            return
        time.sleep(0.1)


def switch_little(mon, proc=None):
    """Restart every CPU little-endian at the reset vector, then run: the stage in flash is
    little-endian code, so the machine is held (-S) until the order is set."""
    wait_for_monitor(mon, proc)
    monitor(mon, "qom-set /machine x-cpu-byte-order little")
    for _ in range(100):
        if "little" in monitor(mon, "qom-get /machine x-cpu-byte-order"):
            break
        time.sleep(0.1)
    else:
        raise SystemExit("run-qemu: the CPUs did not restart little-endian")
    monitor(mon, "cont")


class GuestStopped(Exception):
    """The console showed a bug check and DEVARC_STOP_DUMP's RAM image is saved."""


STOP_TEXT = b"*** STOP:"
MAX_DUMP = 512 << 20
# set by main(): the serial log, how much of it has been read, and where the RAM goes
STOP_WATCH = {}


def ram_bytes(spec):
    """Bytes in a QEMU -m size such as 128M or 1G, capped at what a stop dump keeps."""
    m = re.fullmatch(r"(\d+)([MG]?)", spec.strip().upper())
    if not m:
        raise SystemExit(f"run-qemu: DEVARC_MEM {spec!r} is not a size like 128M")
    return min(int(m.group(1)) << {"": 0, "M": 20, "G": 30}[m.group(2)], MAX_DUMP)


def check_stop(mon):
    """If DEVARC_STOP_DUMP is set and the console has printed a bug check since the last look, save the RAM and stop the run."""
    w = STOP_WATCH
    # a loaded host can get here before QEMU has created the log
    if not w or not os.path.exists(w["log"]):
        return
    with open(w["log"], "rb") as f:
        f.seek(max(w["pos"] - len(STOP_TEXT), 0))
        new = f.read()
        w["pos"] = f.tell()
    if STOP_TEXT in new:
        save_ram(mon, "the guest bug-checked")
        raise GuestStopped(w["dump"])


def save_ram(mon, why):
    """Saves every node's RAM to DEVARC_STOP_DUMP."""
    w = STOP_WATCH
    print(f"run-qemu: {why}; saving {w['size']:#x} bytes of RAM to {w['dump']}", file=sys.stderr)
    # quoted: unquoted, the monitor reads the path's leading "/" as a division of the size
    monitor(mon, f"pmemsave 0 {w['size']} \"{w['dump']}\"")
    # a second node's RAM is at its node number above bit 32, and NT keeps pool and drivers there
    nodes = re.search(r"\bnodes=(\d+)", w.get("machine", ""))
    nodes = int(nodes[1]) if nodes else 1
    for n in range(1, nodes):
        monitor(mon, f"pmemsave {n << 32} {w['size'] // nodes} \"{w['dump']}.node{n}\"")


def save_stalled(mon):
    """Once per run, when a screen never showed: a stalled guest's state is gone once QEMU is killed."""
    if STOP_WATCH and not STOP_WATCH.get("stalled"):
        STOP_WATCH["stalled"] = True
        save_ram(mon, "a screen never showed")


def wait_gate(mon, board, gate, deadline, tmp):
    if not wait_screen(mon, board, gate, deadline, tmp):
        save_stalled(mon)


LAUNCH_TEXT = b"not started: its restart block is not ready"
# set by main() on the Origin 200 and 2000: the serial log and how much of it has been read
LAUNCH_WATCH = {}


def check_launch(mon):
    """When the HAL gives up on a parked processor, appends every processor's registers, the SPB and the restart blocks to the
    log's .launch file: the failure is rare and the next boot overwrites all of it. xp prints little-endian words byte-swapped."""
    w = LAUNCH_WATCH
    # a loaded host can get here before QEMU has created the log
    if not w or not os.path.exists(w["log"]):
        return
    with open(w["log"], "rb") as f:
        f.seek(max(w["pos"] - len(LAUNCH_TEXT) + 1, 0))
        new = f.read()
        w["pos"] = f.tell()
    if LAUNCH_TEXT not in new:
        return
    out = []

    def ask(cmd):
        answer = monitor(mon, cmd)
        out.append(f"== {cmd}\n{answer}")
        return answer

    ask("info registers -a")
    spb = ask("xp /4wx 0x1000")
    blocks = re.search(r"1000:(?:\s+0x[0-9a-f]{8}){3}\s+0x([0-9a-f]{8})", spb)
    if blocks:
        first = int.from_bytes(bytes.fromhex(blocks.group(1)), "little")
        ask(f"xp /128wx {first & 0x1fffffff:#x}")
    with open(w["log"] + ".launch", "a") as f:
        f.write("\n".join(out) + "\n")
    print(f"run-qemu: a processor was not started; its state is in {w['log']}.launch", file=sys.stderr)


def idle(mon, board, seconds):
    """Sleeps. On the Origin boards and the Octane it also puts the processors back little-endian after a restart the guest asked for:
    a Hub port reset (Octane: HEART's reset bit) brings them back big-endian (QEMU's ip27 manual page), and the stage in flash is little-endian code.
    The O2 restarts itself: the HAL's CRIME cold-reset store resets the model."""
    end = time.time() + seconds
    while end > time.time():
        time.sleep(min(end - time.time(), 0.3))
        check_launch(mon)
        check_stop(mon)
        if board in ("ip27", "ip35", "ip30") and '"big"' in monitor(mon, "qom-get /machine x-cpu-byte-order"):
            print("run-qemu: the guest restarted; the processors are little-endian again", file=sys.stderr)
            switch_little(mon)


def wait_exit(p, deadline, report, reached=True):
    """Waits until `deadline` for QEMU to quit by itself and writes one line to `report`: its status and the seconds waited, or why it did not."""
    start = time.time()
    while reached and p.poll() is None and time.time() < deadline:
        time.sleep(1)
    waited = int(time.time() - start)
    if not reached:
        line = "qemu not asked to quit: the script ended before the shutdown request"
    elif p.poll() is None:
        line = f"qemu still running {waited} s after the shutdown request"
    else:
        line = f"qemu exited by itself with status {p.returncode} {waited} s after the shutdown request"
    with open(report, "w") as f:
        f.write(line + "\n")


def script_sleep(mon, board):
    """The sleep for bootcheck's script runner: a restart during the script (a Shut Down > Restart step) needs the processors put back little-endian too."""
    return lambda seconds: idle(mon, board, seconds)


def drain(conn):
    """Reads and drops what the console sends."""
    try:
        while conn.recv(65536):
            pass
    except OSError:
        pass


def prelude(conn, log, steps, mon, stage_path=None, board="ip35prom", flash=None):
    """The chain loader's PROM dialogue: wait for console text, type lines, and (`gate:X+Y+W+H+SHA`, `key:NAME`) log on to NT between menus; `reset` resets the machine."""
    stage = None
    for step in steps.split(";"):
        kind, _, arg = step.partition(":")
        if kind == "sleep":
            time.sleep(float(arg))
        elif kind == "send":
            conn.sendall(arg.encode() + b"\r")
        elif kind == "raw":
            # bytes as typed, with \\r and \\x1b escapes and no Enter added: arrow keys for a menu
            conn.sendall(arg.encode().decode("unicode_escape").encode("latin-1"))
        elif kind == "stage":
            if stage is None:
                import socket
                stage = socket.socket(socket.AF_UNIX)
                stage.connect(stage_path)
                threading.Thread(target=drain, args=(stage,), daemon=True).start()
            stage.sendall(arg.encode() + b"\r")
        elif kind == "gate":
            if not wait_screen(mon, board, arg, time.time() + float(os.environ.get("EXPECT_SECS", "600")), log + ".gate.ppm"):
                raise SystemExit(f"run-qemu: the screen never showed {arg!r}")
        elif kind == "key":
            monitor(mon, "sendkey " + arg)
        elif kind == "reset":
            # leaves an IRIX guest for the PROM's menu without waiting for its shutdown
            monitor(mon, "system_reset")
        elif kind == "expect":
            text, _, nth = arg.partition("#")  # TEXT#N waits for the Nth occurrence
            if "\\x1b" in text:  # a console menu's highlight is an escape sequence
                text = text.encode().decode("unicode_escape")
            wait = float(os.environ.get("EXPECT_SECS", "600"))
            end, written = time.time() + wait, None
            while open(log, "rb").read().count(text.encode()) < int(nth or 1):
                # a flash rewrite prints nothing for minutes on a loaded host: the wait runs from the flash's last write
                if flash and (now := os.stat(flash).st_mtime_ns) != written:
                    written, end = now, time.time() + wait
                if time.time() > end:
                    open(log + ".regs", "w").write(failure_state(mon))
                    raise SystemExit(f"run-qemu: the console never showed {text!r}")
                time.sleep(0.5)
        else:
            raise SystemExit(f"run-qemu: unknown prelude step {step!r}")


def failure_state(mon):
    """What a stuck guest leaves: the run state, every CPU's registers, the node lock word, the boot stack page and the words above each CPU's own sp (its call chain), each under its command.
    Memory is read through the CPU's own view: `xp` fails on this machine, and an uncached 0x9000... address is the Hub's special space, which reads zero."""
    out = []

    def ask(cmd):
        out.append(f"== {cmd}\n{monitor(mon, cmd)}")
        return out[-1]

    ask("info status")
    cpus = ask("info cpus")
    regs = ask("info registers -a")
    sp = dict(re.findall(r"CPU#(\d+)\n(?:(?!CPU#).)*?\bsp ([0-9a-f]{16})", regs, re.S))
    for n in sorted({int(n) for n in re.findall(r"CPU #(\d+)", cpus)}):
        ask(f"cpu {n}")
        ask("x /gx 0x9200000001790010")
        ask("x /1024gx 0xa800000000103000")
        if str(n) in sp:
            ask(f"x /256gx 0x{sp[str(n)]}")
    return "\n".join(out)


def keep_failed_run(log, d):
    """Copies a failed run's console log, register dump, stores and host load to a name of its own: the next run reuses the log's name and `d` is deleted."""
    keep = f"{log}.failed-{time.strftime('%Y%m%dT%H%M%SZ', time.gmtime())}"
    os.makedirs(keep, exist_ok=True)
    for src in (log, log + ".regs", *glob.glob(f"{d}/*.raw")):
        if os.path.exists(src):
            shutil.copy(src, keep)
    lines = [f"host {os.uname().nodename}", f"loadavg {open('/proc/loadavg').read().strip()}"]
    lines += [f"{k} {os.environ[k]}" for k in ("SLURM_JOB_ID", "SLURM_JOB_NODELIST") if k in os.environ]
    if "SLURM_JOB_ID" in os.environ:
        try:  # every job on this node, to see what else the host was running
            lines.append(subprocess.run(["squeue", "-h", "-w", os.uname().nodename], capture_output=True, text=True, timeout=20).stdout)
        except (OSError, subprocess.TimeoutExpired):
            pass
    pathlib.Path(keep, "host.txt").write_text("\n".join(lines) + "\n")
    print(f"run-qemu: the failed run is kept in {keep}", file=sys.stderr)


def ip35_cpu(machine):
    """The processor a QEMU IP35 machine takes: the IP53 products accept only the R16000, the Origin 300 and the Fuel the R14000."""
    return "R16000" if machine.split(",")[0] in ("origin350", "onyx350", "tezro") else "R14000"


def ip35prom_accel(extra):
    """QEMU refuses MTTCG with -icount, so a run that asks for -icount (the audio checks, which need the codec to follow the guest's clock) gets single-threaded TCG."""
    return "tcg,thread=single" if "-icount" in extra.split() else "tcg,thread=multi"


# the stage firmware boards whose console takes a prelude (arcinst's menus on a blank disk)
STAGE_PRELUDE_BOARDS = ("o2", "ip27", "ip35", "ip30prom")


def console_args(board, d, log, send=None):
    """The -chardev and -serial options that put the guest's console in LOG, and on a socket D/ser where a script types to the guest.
    The Origin boards on SGI's PROM log from the IOC3's transmit record (the machine's -serial line 4) in a file chardev: QEMU's
    `logfile=` on a socket writes a byte again when the peer is too far behind to take it and the UART retries."""
    args = []
    if board == "ip27prom":
        args += ["-chardev", f"socket,id=u,path={d}/ser,server=on,wait=off", "-chardev", f"file,id=rec,path={log}"]
    elif board == "ip35prom":
        args += ["-chardev", f"socket,id=l1,path={d}/ser,server=on,wait=off,logfile={log},logappend=on", "-serial", "chardev:l1"]
        if os.environ.get("DEVARC_STAGE_INPUT"):
            args += ["-chardev", f"socket,id=u,path={d}/ser2,server=on,wait=off,logfile={log},logappend=on"]
        else:
            args += ["-chardev", f"file,id=u,path={log},append=on"]
    elif send or (board in STAGE_PRELUDE_BOARDS and os.environ.get("DEVARC_PRELUDE")):
        args += ["-chardev", f"socket,id=u,path={d}/ser,server=on,wait=off,logfile={log}"]
    else:
        args += ["-chardev", f"file,id=u,path={log}"]
    if board == "ip35":
        args += ["-serial", "null"]  # the L1 is the first serial line; the IOC3's port A follows
    args += ["-serial", "chardev:u"]
    # DEVARC_SERIAL_B: a chardev spec for the second serial port (the IOC3's port B, NT's COM1 under ioc3ser)
    serial_b = os.environ.get("DEVARC_SERIAL_B")
    if board == "ip27prom":
        # lines 1 to 3 are port B, the L1 and the junk UART, then the port A record
        args += ["-serial", serial_b or "null", "-serial", "null", "-serial", "null", "-serial", "chardev:rec"]
    elif serial_b:
        args += ["-serial", serial_b]
    return args


def o2_timer(qemu, extra):
    """Without -icount, a QEMU that has timer-cpu-time needs it for the DS2502 line; a later one dropped the property and refuses it."""
    if "-icount" in extra.split():
        return ""
    props = subprocess.run([qemu, "-M", "o2,help"], capture_output=True, text=True, check=True).stdout
    return ",timer-cpu-time=on" if "timer-cpu-time=" in props else ""


PR_SET_THP_DISABLE = 41


def start_qemu(cmd, **kw):
    """Starts QEMU, with transparent huge pages off for it when DEVARC_NO_THP is set (exec keeps the setting)."""
    if os.environ.get("DEVARC_NO_THP"):
        libc = ctypes.CDLL(None, use_errno=True)

        def thp_off():
            if libc.prctl(PR_SET_THP_DISABLE, 1, 0, 0, 0):
                raise OSError(ctypes.get_errno(), "prctl(PR_SET_THP_DISABLE)")
        kw["preexec_fn"] = thp_off
    return subprocess.Popen(cmd, stdin=subprocess.DEVNULL, **kw)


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
            # the module: its catalogue id and a CPU that is little-endian from power-on (the mode PROM's setting)
            module = O2_MODULES[os.environ.get("DEVARC_O2_MODULE", "r5000")]
            open(full, "wb").write(open(flash, "rb").read().ljust(524288, b"\xee"))
            cmd = [qemu, "-M",
                   f"o2,password-clear-input=0,rom-image={full},rom-size=524288,rom-offset=0,"
                   "rom-pad-byte=238,rom-at29c040a-protection=disabled,"
                   "rom-at29c040a-lower-lock=unlocked,rom-at29c040a-upper-lock=unlocked,"
                   f"emu-id=42,processor={module[0]}"
                   + o2_timer(qemu, os.environ.get("DEVARC_QEMU_ARGS", "")),
                   "-cpu", cpu or o2_byte_order(module[1]), "-m", "1G",
                   "-accel", "tcg,thread=single"]
        elif board == "ip30":
            # the Octane's flash holds the stage at its reset vector; its RAM answers at physical 0 only with
            # the emulator-only bank wrap, and the CPU restarts little-endian into the stage
            cmd = ip30_command(qemu, flash, d, cpu)
        elif board == "ip35prom":
            # the board's own flash, no -bios: the machine builds its node and IO8 identity records itself.
            # The run works on a copy, which the guest's programs and erases change and the next run does not see.
            shutil.copyfile(flash, f"{d}/flash.raw")
            machine = os.environ.get("DEVARC_MACHINE", "origin300") + ",mac=08:00:69:12:34:56"
            stores = ["-drive", f"if=pflash,index=0,file={d}/flash.raw,format=raw"]
            if os.environ.get("DEVARC_NVRAM"):
                # the IO9 machines (Origin 350, Tezro) refuse to start without the Timekeeper stores of qemu-sgi-machine-init
                for name in ("nvram0", "nvram0-clock"):
                    shutil.copyfile(f"{os.environ['DEVARC_NVRAM']}/{name}.raw", f"{d}/{name}.raw")
                machine += ",node0-flash=flash,nvram0=nvram0,nvram0-clock=nvram0-clock"
                stores = [a for name in ("flash", "nvram0", "nvram0-clock") for a in ("-blockdev", f"driver=file,filename={d}/{name}.raw,node-name={name}")]
            cmd = [qemu, "-M", machine, "-cpu", cpu or "R14000", "-m", os.environ.get("DEVARC_MEM", "512M"),
                   "-smp", os.environ.get("DEVARC_SMP", "2"), *stores,
                   "-accel", ip35prom_accel(os.environ.get("DEVARC_QEMU_ARGS", ""))]
        elif board == "ip35":
            full = f"{d}/flash-full.bin"
            open(full, "wb").write(open(flash, "rb").read().ljust(IP35_PROM_BYTES, b"\xff"))
            machine = os.environ.get("DEVARC_MACHINE", "origin300")
            stores = []
            if os.environ.get("DEVARC_NVRAM"):
                # the IO9 machines refuse to start without their Timekeeper stores, flash or no flash
                for name in ("nvram0", "nvram0-clock"):
                    shutil.copyfile(f"{os.environ['DEVARC_NVRAM']}/{name}.raw", f"{d}/{name}.raw")
                    stores += ["-blockdev", f"driver=file,filename={d}/{name}.raw,node-name={name}"]
                machine += ",nvram0=nvram0,nvram0-clock=nvram0-clock"
            cmd = [qemu, "-M", machine, "-cpu", cpu or ip35_cpu(machine),
                   "-m", os.environ.get("DEVARC_MEM", "512M"), "-smp", os.environ.get("DEVARC_SMP", "2"),
                   *stores, "-bios", full, "-S"]
        elif board == "ip27le":
            open(f"{d}/flash.raw", "wb").write(open(flash, "rb").read().ljust(1 << 20, b"\xff"))
            machine = os.environ.get("DEVARC_MACHINE", "origin200") + ",node0-flash=flash"
            cmd = [qemu, "-M", machine, "-m", os.environ.get("DEVARC_MEM", "128M"), "-smp", os.environ.get("DEVARC_SMP", "1"),
                   "-blockdev", f"driver=file,filename={d}/flash.raw,node-name=flash"]
        else:
            machine = os.environ.get("DEVARC_MACHINE", "origin200")  # or origin2000
            cmd = [qemu, "-M", machine, "-m", os.environ.get("DEVARC_MEM", "128M"), "-smp", os.environ.get("DEVARC_SMP", "1"),
                   "-bios", flash]
            if board == "ip27":
                cmd += ["-S"]  # held until the byte order is set
            if cpu:
                cmd += ["-cpu", cpu]
        cmd += os.environ.get("DEVARC_QEMU_ARGS", "").split()
        mon = f"{d}/mon"
        cmd += ["-monitor", f"unix:{mon},server=on,wait=off"]
        if os.environ.get("DEVARC_VIDEO"):
            cmd += ["-qmp", f"unix:{d}/qmp,server=on,wait=off"]
        cmd += loader + ["-nodefaults", "-display", "none"]
        send = os.environ.get("DEVARC_SEND")  # "SECONDS:TEXT" typed on the console
        cmd += console_args(board, d, log, send)
        STOP_WATCH.clear()
        if os.environ.get("DEVARC_STOP_DUMP"):
            STOP_WATCH.update(log=log, pos=0, dump=os.environ["DEVARC_STOP_DUMP"], size=ram_bytes(os.environ.get("DEVARC_MEM", "128M")),
                              machine=os.environ.get("DEVARC_MACHINE", ""))
        LAUNCH_WATCH.clear()
        if board.startswith("ip27"):
            LAUNCH_WATCH.update(log=log, pos=0)
        p = start_qemu(cmd)
        hosts = []
        failed = False
        rec = videorec().start("qmp", f"{d}/qmp", log) if os.environ.get("DEVARC_VIDEO") else None
        try:
            if board in ("ip27", "ip35", "ip30"):
                switch_little(mon, p)
            if board in ("ip27prom", "ip35prom") or (board in STAGE_PRELUDE_BOARDS and os.environ.get("DEVARC_PRELUDE")):
                import socket
                for _ in range(100):
                    if os.path.exists(f"{d}/ser"):
                        break
                    time.sleep(0.1)
                c = socket.socket(socket.AF_UNIX)
                c.connect(f"{d}/ser")
                # the PROM's L1 console stalls while a connected client does not read (the log has the text)
                threading.Thread(target=drain, args=(c,), daemon=True).start()
                prelude(c, log, os.environ.get("DEVARC_PRELUDE", ""), mon, f"{d}/ser2", board,
                        f"{d}/flash.raw" if board == "ip35prom" else None)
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
                        wait_gate(mon, board, gate, t0 + secs - 20, f"{d}/gate.ppm")
                    monitor(mon, hmp)
                for step in os.environ.get("DEVARC_SEQ", "").split("|"):
                    if not step:
                        continue
                    at, hmp = step.split(":", 1)
                    at, _, gate = at.partition("@")
                    time.sleep(float(at))
                    if gate:
                        wait_gate(mon, board, gate, t0 + secs - 20, f"{d}/gate.ppm")
                    if hmp.startswith("host "):
                        out, cmd = hmp[5:].split(" ", 1)
                        hosts.append(subprocess.Popen(shlex.split(cmd), stdin=subprocess.DEVNULL, stdout=open(out, "wb"),
                                                      stderr=subprocess.STDOUT))
                    else:
                        monitor(mon, hmp)
                reached = True
                if os.environ.get("DEVARC_SCRIPT"):
                    bc = bootcheck()
                    PHASE[0] = "proof"
                    reached = bc.run_script(os.environ["DEVARC_SCRIPT"], Console(mon, bc.KEY_GAP), t0 + secs - 20, log + ".failed.ppm", sleep=script_sleep(mon, board))
                    if not reached:
                        save_stalled(mon)
                stop = os.environ.get("DEVARC_STOP_AFTER")
                if os.environ.get("DEVARC_EXPECT_EXIT"):
                    wait_exit(p, t0 + secs, os.environ["DEVARC_EXPECT_EXIT"], reached)
                elif os.environ.get("DEVARC_UNTIL_LOG"):
                    # end when the console shows the text (at most SECS), then DEVARC_STOP_AFTER seconds later
                    want = os.environ["DEVARC_UNTIL_LOG"].encode()
                    while time.time() < t0 + secs and want not in open(log, "rb").read():
                        idle(mon, board, 3)
                    idle(mon, board, float(stop or 0))
                else:
                    idle(mon, board, float(stop) if stop else max(secs - (time.time() - t0), 0))
            if not os.environ.get("DEVARC_EXPECT_EXIT") or p.poll() is None:
                check_launch(mon)
                regs = monitor(mon, "info registers")
                for extra in os.environ.get("DEVARC_HMP", "").split(";"):
                    if extra:
                        regs += "\n== " + extra + "\n" + monitor(mon, extra)
                open(log + ".regs", "w").write(regs)
        except GuestStopped as stop:
            print(f"run-qemu: ended at the bug check; RAM is in {stop}", file=sys.stderr)
        except SystemExit:
            failed = True
            raise
        finally:
            if rec:
                rec.stop()  # while QEMU still answers, so the video ends on the last screen
            for h in hosts:
                if h.poll() is None:
                    h.kill()
            if os.environ.get("DEVARC_QUIT"):
                # a clean exit closes the audio and capture files with their headers
                try:
                    monitor(mon, "quit")
                    p.wait(30)
                except (OSError, subprocess.TimeoutExpired):
                    pass
            p.kill()
            p.wait()
            if failed:
                keep_failed_run(log, d)
            if os.environ.get("DEVARC_NVRAM_KEEP") and os.environ.get("DEVARC_NVRAM"):
                # the run's own copies of the Timekeeper stores go back, so the next run starts from what the PROM wrote
                for name in ("nvram0", "nvram0-clock"):
                    shutil.copyfile(f"{d}/{name}.raw", f"{os.environ['DEVARC_NVRAM']}/{name}.raw")
            if rec:
                rec.encode()


if __name__ == "__main__":
    main()
