#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Boot the Indy loader on iris and save the serial console.

    run-iris.py IRIS OUTDIR VH.IMG SERIAL.LOG [SECONDS]

OUTDIR is the build output; VH.IMG is unused (the chip's flash holds the layer). DEVARC_LE_FLASH names the one-image flash
(`tools/pack/ip22dual.py`), which every run needs: SGI's stock PROM cannot hand the CPU over little-endian, because its reset
path flips a little-endian start back (docs/status/iris-dependencies.md), so no run feeds it to iris unmodified.
IRIS must be an iris with the little-endian CPU mode. DEVARC_IRIS_MACHINE
names iris's machine profile: indy_ip24 (the default) or indigo2_ip22. DEVARC_MON is a
list of monitor commands (";" separated), their output in SERIAL.LOG.mon; they
run at the end, or as soon as the console shows DEVARC_AT, after which the run goes
on until the console shows DEVARC_UNTIL or the time is up. DEVARC_AFTER=N starts them N seconds
after the start instead, and two of them are the script's own: `wait N` sleeps N seconds and
`shot FILE` saves the screen (with DEVARC_SHOT set), so a guest with no serial output can be
driven by the clock. DEVARC_DISK names a raw disk
attached at SCSI id 2 (copy-on-write), the boot device the layer's tree describes, DEVARC_CDROM an ISO at id 4, and DEVARC_DISK_PORT1 a
raw disk (copy-on-write) at id 2 of the Indigo2's second SCSI port.
DEVARC_GRAPHICS names iris's graphics board (`xz` for the Express board, which needs the user's console files packed into the flash (tools/pack/ip22dual.py --express); `solidimpact`, `highimpact` or `maximpact` for an IMPACT board in the Indigo2's graphics slot, which needs the stage built with `impact-gio,indigo2`)
and DEVARC_SERIAL_A a Unix socket path for SCC channel A (channel B is the console). DEVARC_AUDIO names a file for the frames iris's HAL2 plays (an iris with IRIS_AUDIO_DUMP). DEVARC_SHOT names a PNG: the run then has Newport (headless off, iris --ci) and the screen is
saved there at the end. The layer needs the `newport` feature for the HAL to draw on it.
DEVARC_CPU=r5000 runs iris's R5000 (180 MHz, Count at 90 MHz) in place of the machine's default R4400.
DEVARC_BANKS=LIST sets the RAM banks in MiB (default 128,128: the 256 MiB every check's Setup disk sized its page file for; 128,128,128,64 is the four-bank machine, which the PROM route sees as 382 MB).
DEVARC_POWER_OFF=1 ends the run at iris's note that the guest powered the machine off (its stdout goes to LOG.out), which
needs the guest to ask for it, and fails when the note never comes; iris may have exited by then, so no final screenshot is taken.
DEVARC_EEROM_WORD0=HEX sets the CPU-config EEROM's word 0 of a DEVARC_LE_FLASH run (default 0xfbff, little-endian; 0x7fff starts the one-image flash's big-endian half),
DEVARC_NVRAM_SEED=FILE is the battery RAM's file the run starts with, DEVARC_NVEEPROM_SEED=FILE the Indigo2's 93CS56 file (iris's nveeprom.bin), and DEVARC_IRIX_DISK=FILE a disk (a CHD, copy-on-write) at SCSI id 1, where the PROM boots IRIX from.
DEVARC_STATE_OUT=DIR has iris save the battery RAM and the 93CS56 at the end and copies their files into DIR, for a later run's seeds (a power cycle).
DEVARC_KEEP_DISK=1 merges the disk's overlay into DEVARC_DISK once the script ends (iris's `cow commit`), so a Setup run leaves the installed disk behind.
DEVARC_SCRIPT="STEP|STEP|..." runs after DEVARC_MON: the steps `bootcheck proof` writes (see `run_script` in
tools/bootcheck/bootcheck), which wait for screens, send keys and text, and save the screen. The PS/2 monitor needs the iris
branch spike/indy-ps2-tab for Tab. If a step never finishes the screen is saved in SERIAL.LOG.failed.png.
DEVARC_PRELUDE="STEP;STEP;..." types at the console before the script, as run-qemu.py's does (`expect:TEXT[#N]`, `raw:TEXT` with \\r and \\x1b escapes, `send:TEXT`, `sleep:SECONDS`):
the menus arcinst shows on a blank disk. EXPECT_SECS (default 600) is how long an `expect` waits.
DEVARC_VIDEO=PREFIX records the screen (through the CI socket, so it turns Newport on as DEVARC_SHOT does) and the serial console for the
whole run (`tools/bootcheck/videorec`): DEVARC_VIDEO_FPS screenshots a second, and PREFIX.mp4 is encoded once iris has exited.
"""
import importlib.machinery
import importlib.util
import os
import pathlib
import json
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time

CONFIG = """{boot}headless = {headless}
{ci}{noaudio}banks = [{banks}]
serial_socket_b = "{sock}"
{serial_a}serial_log = "{log}"
{extra}"""

# The little-endian PROM rebuild is the chip's whole image; its CPU-config EEROM is a file the run writes first.
LE_BOOT = """prom = "{flash}"
nvram = "{nvram}"
"""

# A little-endian start: the MC latches it from EEROM word 0, which the stock PROM's flip leaves as 0xfbff (MC and CPU bits
# little-endian); the other words read as an erased part.
LE_EEROM_WORD0 = 0xFBFF

GRAPHICS = """[graphics]
board = "{board}"
"""

AUDIO = """[audio]
host = "null"
"""

CI = """ci = true
ci_socket = "{sock}"
"""

DISK = """[scsi.2]
path = "{disk}"
overlay = true
"""

# The Indigo2's second HPC3 SCSI port is iris's controller 1; `[scsi.N]` with N = 16 + id names controller 1 directly (iris branch indy/nt).
DISK_PORT1 = """[scsi.18]
path = "{disk}"
overlay = true
"""

IRIX_DISK = """[scsi.1]
path = "{disk}"
overlay = true
"""

CDROM = """[scsi.4]
path = "{iso}"
cdrom = true
"""


def ci_call(path, req):
    """One request on iris's CI socket; the socket appears a moment after the serial one."""
    for _ in range(100):
        if os.path.exists(path):
            break
        time.sleep(0.1)
    c = socket.socket(socket.AF_UNIX)
    c.settimeout(CI_TIMEOUT)
    try:
        c.connect(path)
        c.sendall(json.dumps(req).encode() + b"\n")
        return c.makefile().readline().strip()
    except OSError:
        print(f"run-iris: no answer to {req['cmd']} from iris:\n{thread_states(iris_pid)}", file=sys.stderr)
        raise


CI_TIMEOUT = 30
iris_pid = None


def thread_states(pid):
    """Each thread of process PID as `name state wait-channel`, and the host load: what iris was stuck in when it stopped answering."""
    rows = []
    try:
        for t in sorted(os.listdir(f"/proc/{pid}/task")):
            base = f"/proc/{pid}/task/{t}"
            rows.append(f"  {open(base + '/comm').read().strip()} {open(base + '/stat').read().rsplit(')', 1)[1].split()[0]} {open(base + '/wchan').read() or '-'}")
        return "\n".join(rows + ["  load " + open("/proc/loadavg").read().strip()])
    except OSError as e:
        return f"  no thread states: {e}"


def watch_power_off(p, noted, out):
    """Copy iris's stdout to OUT and set `noted` at its note that the guest cut the supply (the front-panel power bit)."""
    with open(out, "w") as f:
        for line in p.stdout:
            f.write(line)
            f.flush()
            if "Machine: soft power-off" in line:
                noted.set()


def wait_power_off(p, noted, watcher, end):
    """Whether iris noted the guest's power-off before `end`; an iris that ends without the note has not noted one."""
    while time.time() < end:
        if noted.wait(0.5):
            return True
        if p.poll() is not None:
            watcher.join(5)
            return noted.is_set()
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
    ext = "png"
    KEYS = {"ctrl-esc": ["ps2 key ctrl down", "ps2 esc", "ps2 key ctrl up"], "esc": ["ps2 esc"], "ret": ["ps2 enter"],
            "ctrl": ["ps2 key ctrl down", "ps2 key ctrl up"], "ctrl-tab": ["ps2 key ctrl down", "ps2 key tab down", "ps2 key tab up", "ps2 key ctrl up"],
            "ctrl-alt-delete": ["ps2 key ctrl down", "ps2 key alt down", "ps2 key delete down", "ps2 key delete up", "ps2 key alt up", "ps2 key ctrl up"]}

    def __init__(self, m, d):
        self.m, self.d = m, d

    def cmd(self, c):
        self.m.sendall(c.encode() + b"\n")
        time.sleep(1)
        try:
            return self.m.recv(1 << 20)
        except OSError:
            return b""

    def screen(self, path):
        ci_call(f"{self.d}/ci", {"cmd": "screenshot", "args": {"path": os.path.abspath(path)}})

    def key(self, name):
        # a character is typed; any other name (pgdn, f8, down, shift-p) is a chord for iris's `key` command
        for c in self.KEYS.get(name) or ([f"ps2 type {name}"] if len(name) == 1 else [f"key {name.replace('-', '+')}"]):
            self.cmd(c)

    def type(self, text):
        self.cmd(f"ps2 type {text}")

    def mouse(self, dx, dy):
        self.cmd(f"ps2 mouse {dx} {dy}")

    def button(self, mask):
        self.cmd(f"ps2 mouse 0 0 {mask}")


def prelude(conn, log, steps, pump, wait=600):
    """The console dialogue run-qemu.py's prelude has, for the steps a menu needs: `pump()` reads the console while a step waits, so the guest never stalls on a full socket."""
    for step in steps.split(";"):
        kind, _, arg = step.partition(":")
        if kind == "sleep":
            end = time.time() + float(arg)
            while time.time() < end:
                pump()
        elif kind == "send":
            conn.sendall(arg.encode() + b"\r")
        elif kind == "raw":
            conn.sendall(arg.encode().decode("unicode_escape").encode("latin-1"))
        elif kind == "expect":
            text, _, nth = arg.partition("#")
            end = time.time() + wait
            while pathlib.Path(log).read_bytes().count(text.encode()) < int(nth or 1):
                if time.time() > end:
                    sys.exit(f"run-iris: the console never showed {text!r}")
                pump()
        else:
            sys.exit(f"run-iris: unknown prelude step {step!r}")


def own_irix_disk(env, run_dir):
    """`env` with the IRIX disk reached through a link in `run_dir`: iris keeps a CHD's writes beside the path and reuses them."""
    if not env.get("DEVARC_IRIX_DISK"):
        return env
    # iris picks the image format by the suffix
    link = os.path.join(run_dir, "irix" + os.path.splitext(env["DEVARC_IRIX_DISK"])[1])
    os.symlink(os.path.abspath(env["DEVARC_IRIX_DISK"]), link)
    return {**env, "DEVARC_IRIX_DISK": link}


def config_text(env, out, vh, log, sock, ci_sock):
    """The iris configuration for a run, from the DEVARC_* settings in `env`."""
    disk = env.get("DEVARC_DISK")
    extra = DISK.format(disk=os.path.abspath(disk)) if disk else ""
    if env.get("DEVARC_DISK_PORT1"):
        extra += DISK_PORT1.format(disk=os.path.abspath(env["DEVARC_DISK_PORT1"]))
    if env.get("DEVARC_CDROM"):
        extra += CDROM.format(iso=os.path.abspath(env["DEVARC_CDROM"]))
    if env.get("DEVARC_IRIX_DISK"):
        extra += IRIX_DISK.format(disk=os.path.abspath(env["DEVARC_IRIX_DISK"]))
    # DEVARC_AUDIO=FILE: HAL2 runs, with no host sound, and iris records the frames its codec reads into FILE
    # (IRIS_AUDIO_DUMP: records of rate, count and s16 pairs, before any conversion)
    audio = env.get("DEVARC_AUDIO")
    if audio:
        extra += AUDIO
    # DEVARC_GRAPHICS=xz puts iris's Express board in the graphics slot; DEVARC_SERIAL_A=PATH serves SCC channel A on a Unix socket
    if env.get("DEVARC_GRAPHICS"):
        extra += GRAPHICS.format(board=env["DEVARC_GRAPHICS"])
    serial_a = f'serial_socket_a = "{env["DEVARC_SERIAL_A"]}"\n' if env.get("DEVARC_SERIAL_A") else ""
    screen = env.get("DEVARC_SHOT") or env.get("DEVARC_VIDEO")
    flash = env.get("DEVARC_LE_FLASH")
    if not flash:
        sys.exit("run-iris: DEVARC_LE_FLASH, the one-image flash, is needed: SGI's stock PROM flips a little-endian start back, so no run boots it to NT")
    boot = LE_BOOT.format(flash=os.path.abspath(flash), nvram=os.path.join(os.path.dirname(sock), "nvram.bin"))
    return CONFIG.format(banks=env.get("DEVARC_BANKS", "128, 128"), sock=sock, log=log, extra=extra, serial_a=serial_a, boot=boot, headless="false" if screen else "true",
                         ci=CI.format(sock=ci_sock) if screen else "", noaudio="" if audio else "no_audio = true\n")


def write_le_eerom(path, word0=LE_EEROM_WORD0):
    """The CPU-config EEROM file (128 big-endian words) of a part whose word 0 is `word0`: little-endian unless asked otherwise."""
    words = [0xFFFF] * 128
    words[0] = word0
    with open(path, "wb") as f:
        f.write(b"".join(w.to_bytes(2, "big") for w in words))


def keep_state(run_dir, out):
    """Copy the machine's settings files (battery RAM, the Indigo2's 93CS56) out of the run's directory, as a later run's seeds."""
    os.makedirs(out, exist_ok=True)
    for name in ("nvram.bin", "nveeprom.bin"):
        if os.path.exists(f"{run_dir}/{name}"):
            shutil.copyfile(f"{run_dir}/{name}", f"{out}/{name}")


def iris_argv(iris, cfg, env, mport):
    """iris's command line. A processor named by DEVARC_CPU (r4400 or r5000) runs at its own clock, so the stage measures that Count rate."""
    cpu = ["--cpu", env["DEVARC_CPU"]] if env.get("DEVARC_CPU") else []
    return [iris, "--config", cfg, "--machine", env.get("DEVARC_IRIS_MACHINE", "indy_ip24"), *cpu, "--monitor-port", str(mport)]


def monitor_port():
    """A port nothing listens on: iris only warns when it cannot bind, and the script would drive whoever holds it."""
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def connect_monitor(p, mport, wait=5):
    """The monitor socket; a refusal from an iris that has already exited (a guest that powered off) is reported as that."""
    try:
        return socket.create_connection(("127.0.0.1", mport), timeout=5)
    except ConnectionRefusedError:
        try:
            rc = p.wait(timeout=wait)
        except subprocess.TimeoutExpired:
            raise ConnectionRefusedError(f"iris is running but its monitor on port {mport} refuses connections") from None
        sys.exit(f"run-iris: iris had already exited (status {rc}) when the monitor was wanted, so the guest powered off or iris stopped before the script ran")


def main():
    iris, out, vh, log = (os.path.abspath(a) for a in sys.argv[1:5])
    secs = float(sys.argv[5]) if len(sys.argv) > 5 else 120
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as d:
        # a Unix socket path holds 107 bytes: iris binds names relative to its cwd, and we connect through a descriptor for it
        near = f"/proc/self/fd/{os.open(d, os.O_PATH)}"
        sock, ci = f"{near}/ser", f"{near}/ci"
        cfg = f"{d}/iris.toml"
        if os.path.exists(log):
            os.unlink(log)
        shot = os.environ.get("DEVARC_SHOT")
        video = os.environ.get("DEVARC_VIDEO")
        audio = os.environ.get("DEVARC_AUDIO")
        settings = own_irix_disk(os.environ, d)
        if settings.get("DEVARC_SERIAL_A"):
            settings = {**settings, "DEVARC_SERIAL_A": os.path.relpath(settings["DEVARC_SERIAL_A"], d)}
        open(cfg, "w").write(config_text(settings, out, vh, log, "ser", "ci"))
        write_le_eerom(f"{d}/nvram.bin.cpu-eerom", int(os.environ.get("DEVARC_EEROM_WORD0", "0xfbff"), 16))
        if os.environ.get("DEVARC_NVRAM_SEED"):
            shutil.copyfile(os.environ["DEVARC_NVRAM_SEED"], f"{d}/nvram.bin")
        if os.environ.get("DEVARC_NVEEPROM_SEED"):
            shutil.copyfile(os.environ["DEVARC_NVEEPROM_SEED"], f"{d}/nveeprom.bin")
        env = dict(os.environ)
        if audio:
            env["IRIS_AUDIO_DUMP"] = os.path.abspath(audio)
        mport = monitor_port()
        power_off = bool(os.environ.get("DEVARC_POWER_OFF"))
        p = subprocess.Popen(iris_argv(iris, cfg, os.environ, mport),
                             cwd=d, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE if power_off else None, stderr=subprocess.PIPE, text=True,
                             errors="replace")
        # A guest spinning on an absent device makes iris report every access;
        # keep the start of its log.
        def keep_head():
            with open(log + ".iris", "w") as f:
                for n, line in enumerate(p.stderr):
                    if n < 3000:
                        f.write(line)
        threading.Thread(target=keep_head, daemon=True).start()
        if power_off:
            noted = threading.Event()
            watcher = threading.Thread(target=watch_power_off, args=(p, noted, log + ".out"), daemon=True)
            watcher.start()
        rec = None
        global iris_pid
        iris_pid = p.pid
        try:
            for _ in range(100):
                if os.path.exists(sock):
                    break
                time.sleep(0.1)
            if shot or video:  # --ci parks the CPU until told to start
                ci_call(ci, {"cmd": "start"})
            rec = videorec().start("ci", ci, log) if video else None
            c = socket.socket(socket.AF_UNIX)
            c.connect(sock)
            c.settimeout(0.5)
            seen = b""
            start = time.time()
            end = start + secs
            after = float(os.environ.get("DEVARC_AFTER", 0))
            if os.environ.get("DEVARC_PRELUDE"):
                def pump():
                    nonlocal seen
                    try:
                        seen += c.recv(65536)
                    except OSError:
                        pass
                prelude(c, log, os.environ["DEVARC_PRELUDE"], pump, float(os.environ.get("EXPECT_SECS", "600")))
            while time.time() < end:
                if after and time.time() > start + after:
                    break
                try:
                    seen += c.recv(65536)
                except OSError:
                    pass
                if os.environ.get("DEVARC_AT") and os.environ["DEVARC_AT"].encode() in seen:
                    break
            if os.environ.get("DEVARC_MON"):
                m = connect_monitor(p, mport)
                text = b""
                for cmd in os.environ["DEVARC_MON"].split(";"):
                    if cmd.startswith("wait "):
                        # keep draining the monitor: a debug flag can flood its socket
                        m.settimeout(0.5)
                        for _ in range(int(float(cmd[5:]) * 2)):
                            try:
                                text += m.recv(1 << 20)
                            except OSError:
                                pass
                        continue
                    if cmd.startswith("shot "):
                        print(ci_call(ci, {"cmd": "screenshot", "args": {"path": os.path.abspath(cmd[5:])}}))
                        continue
                    m.sendall(cmd.encode() + b"\n")
                    time.sleep(1)
                    try:
                        text += m.recv(1 << 20)
                    except OSError:
                        pass
                if os.environ.get("DEVARC_SCRIPT"):
                    bc = bootcheck()
                    bc.run_script(os.environ["DEVARC_SCRIPT"], Console(m, near), end, log + ".failed.png")
                until = os.environ.get("DEVARC_UNTIL", "").encode()
                # the log file is the record: the socket may have been dropped while nobody read it
                def wait_until():
                    while until and until not in open(log, "rb").read() and time.time() < end:
                        time.sleep(0.5)

                if os.environ.get("DEVARC_IRIX_DISK"):
                    wait_until()  # the NT disk is the one the guest wrote before it handed over
                if os.environ.get("DEVARC_KEEP_DISK"):
                    # a bare commit would merge the IRIX disk's overlay into the published image too
                    m.sendall(b"cow commit 2\n" if os.environ.get("DEVARC_IRIX_DISK") else b"cow commit\n")
                    m.settimeout(900)
                    while b"committed" not in text:
                        text += m.recv(1 << 16)
                open(log + ".mon", "wb").write(text)
                wait_until()
            if power_off:
                if not wait_power_off(p, noted, watcher, end):
                    # what the guest was doing when the supply stayed on
                    for req in ({"cmd": "status"}, {"cmd": "screenshot", "args": {"path": os.path.abspath(log + ".failed.png")}}):
                        try:
                            print(ci_call(ci, req))
                        except OSError as e:
                            print(f"run-iris: {req['cmd']}: {e}")
                    sys.exit("run-iris: iris never noted a power-off from the guest")
            elif shot:
                print(ci_call(ci, {"cmd": "screenshot", "args": {"path": os.path.abspath(shot)}}))
        finally:
            if rec:
                rec.stop()  # while iris still answers, so the video ends on the last screen
            if os.environ.get("DEVARC_STATE_OUT"):
                # iris writes the battery RAM and the 93CS56 to their files only on request or when it stops, and we kill it
                for ask in (lambda: ci_call(ci, {"cmd": "rtc-save"}), lambda: connect_monitor(p, mport).sendall(b"nveeprom save\n")):
                    try:
                        ask()
                    except (OSError, SystemExit):
                        pass
                time.sleep(1)
                keep_state(d, os.environ["DEVARC_STATE_OUT"])
            p.kill()
            p.wait()
            if rec:
                rec.encode()


if __name__ == "__main__":
    main()
