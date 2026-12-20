#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Boot the Indy loader on iris and save the serial console.

    run-iris.py IRIS OUTDIR VH.IMG SERIAL.LOG [SECONDS]

OUTDIR is the build output (prom-patch.txt); VH.IMG is the volume-header disk
mkvh made from stub.elf, layer-ip22.bin and ramdisk.img. The script types the
PROM's menu choices and `boot -f dksc(0,1,8)stub`, then watches the console.
IRIS must be an iris with the little-endian CPU mode. The stock route (no DEVARC_LE_FLASH) boots a chip image made from the user's stock PROM (IP24PROM_PAYLOAD, or IP22PROM_PAYLOAD for an Indigo2) and OUTDIR's prom-patch.txt. DEVARC_IRIS_MACHINE
names iris's machine profile: indy_ip24 (the default) or indigo2_ip22, whose PROM the patch file must be pinned to. DEVARC_MON is a
list of monitor commands (";" separated), their output in SERIAL.LOG.mon; they
run at the end, or as soon as the console shows DEVARC_AT, after which the run goes
on until the console shows DEVARC_UNTIL or the time is up. DEVARC_AFTER=N starts them N seconds
after the start instead, and two of them are the script's own: `wait N` sleeps N seconds and
`shot FILE` saves the screen (with DEVARC_SHOT set), so a guest with no serial output can be
driven by the clock. DEVARC_DISK names a raw disk
attached at SCSI id 2 (copy-on-write), the boot device the layer's tree describes, DEVARC_CDROM an ISO at id 4, and DEVARC_DISK_PORT1 a
raw disk (copy-on-write) at id 2 of the Indigo2's second SCSI port.
DEVARC_GRAPHICS names iris's graphics board (`xz` for the Express board, which needs the user's console files in the volume header: ip22/run-iris.sh's EXPRESS_FILES; `solidimpact`, `highimpact` or `maximpact` for an IMPACT board in the Indigo2's graphics slot, which needs the stage built with `impact-gio,indigo2`)
and DEVARC_SERIAL_A a Unix socket path for SCC channel A (channel B is the console). DEVARC_AUDIO names a file for the frames iris's HAL2 plays (an iris with IRIS_AUDIO_DUMP). DEVARC_SHOT names a PNG: the run then has Newport (headless off, iris --ci) and the screen is
saved there at the end. The layer needs the `newport` feature for the HAL to draw on it.
DEVARC_CPU=r5000 runs iris's R5000 (180 MHz, Count at 90 MHz) in place of the machine's default R4400.
DEVARC_BANKS=LIST sets the RAM banks in MiB (default 128,128: the 256 MiB every check's Setup disk sized its page file for; 128,128,128,64 is the four-bank machine, which the PROM route sees as 382 MB).
DEVARC_POWER_OFF=1 ends the run at iris's note that the guest powered the machine off (its stdout goes to LOG.out), which
needs the guest to ask for it, and fails when the note never comes; iris may have exited by then, so no final screenshot is taken.
DEVARC_EEROM_WORD0=HEX sets the CPU-config EEROM's word 0 of a DEVARC_LE_FLASH run (default 0xfbff, little-endian; 0x7fff starts the one-image flash's big-endian half),
DEVARC_NVRAM_SEED=FILE is the battery RAM's file the run starts with, DEVARC_NVEEPROM_SEED=FILE the Indigo2's 93CS56 file (iris's nveeprom.bin), and DEVARC_IRIX_DISK=FILE a disk (a CHD, copy-on-write) at SCSI id 1, where the PROM boots IRIX from.
DEVARC_KEEP_DISK=1 merges the disk's overlay into DEVARC_DISK once the script ends (iris's `cow commit`), so a Setup run leaves the installed disk behind.
DEVARC_SCRIPT="STEP|STEP|..." runs after DEVARC_MON: the steps `bootcheck proof` writes (see `run_script` in
tools/bootcheck/bootcheck), which wait for screens, send keys and text, and save the screen. The PS/2 monitor needs the iris
branch spike/indy-ps2-tab for Tab. If a step never finishes the screen is saved in SERIAL.LOG.failed.png.
DEVARC_VIDEO=PREFIX records the screen (through the CI socket, so it turns Newport on as DEVARC_SHOT does) and the serial console for the
whole run (`tools/bootcheck/videorec`): DEVARC_VIDEO_FPS screenshots a second, and PREFIX.mp4 is encoded once iris has exited.
"""
import functools
import importlib.machinery
import importlib.util
import os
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
{vh_disk}{extra}"""

# The stock PROM with our hook written in (the image of a modified chip, `stock_chip`) boots the stub from a volume-header disk at SCSI id 1.
STOCK_BOOT = """prom = "{chip}"
"""
# The user's stock image for each PROM the patch file can be pinned to (chainload/ip22/mkchip.py's names).
STOCK_PAYLOADS = {"IP24 5.3 Rev B10": "IP24PROM_PAYLOAD", "IP22 5.3 Rev E": "IP22PROM_PAYLOAD"}
STOCK_VH = """[scsi.1]
path = "{vh}"
cdrom = false
"""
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
    c.settimeout(30)
    c.connect(path)
    c.sendall(json.dumps(req).encode() + b"\n")
    return c.makefile().readline().strip()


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
        for c in self.KEYS.get(name) or [f"ps2 type {name}"]:
            self.cmd(c)

    def type(self, text):
        self.cmd(f"ps2 type {text}")


@functools.cache
def load_mkchip():
    """chainload/ip22/mkchip.py as a module."""
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "chainload", "ip22", "mkchip.py")
    loader = importlib.machinery.SourceFileLoader("mkchip", path)
    mod = importlib.util.module_from_spec(importlib.util.spec_from_loader("mkchip", loader))
    loader.exec_module(mod)
    return mod


def stock_chip(env, out, dest):
    """Writes the chip image the stock route boots: the user's stock PROM (named by IP24PROM_PAYLOAD or IP22PROM_PAYLOAD, whichever
    the patch file is pinned to) with the patch words in it, so iris needs no patch option of its own."""
    mkchip = load_mkchip()
    patch = open(f"{out}/prom-patch.txt").read()
    var = STOCK_PAYLOADS[mkchip.PROMS[mkchip.parse(patch)[0]][0]]
    if not env.get(var):
        sys.exit(f"run-iris: the stock route needs {var}, the user's stock PROM image")
    try:
        image = mkchip.apply(patch, open(env[var], "rb").read())
    except mkchip.Refused as e:
        sys.exit(f"run-iris: {e}")
    with open(dest, "wb") as f:
        f.write(image)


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
    serial_a = f'serial_socket_a = "{os.path.abspath(env["DEVARC_SERIAL_A"])}"\n' if env.get("DEVARC_SERIAL_A") else ""
    screen = env.get("DEVARC_SHOT") or env.get("DEVARC_VIDEO")
    flash = env.get("DEVARC_LE_FLASH")
    boot = LE_BOOT.format(flash=os.path.abspath(flash), nvram=f"{os.path.dirname(sock)}/nvram.bin") if flash else STOCK_BOOT.format(chip=f"{os.path.dirname(sock)}/prom-chip.bin")
    return CONFIG.format(banks=env.get("DEVARC_BANKS", "128, 128"), sock=sock, log=log, extra=extra, serial_a=serial_a, boot=boot, headless="false" if screen else "true",
                         vh_disk="" if flash else STOCK_VH.format(vh=vh), ci=CI.format(sock=ci_sock) if screen else "", noaudio="" if audio else "no_audio = true\n")


def write_le_eerom(path, word0=LE_EEROM_WORD0):
    """The CPU-config EEROM file (128 big-endian words) of a part whose word 0 is `word0`: little-endian unless asked otherwise."""
    words = [0xFFFF] * 128
    words[0] = word0
    with open(path, "wb") as f:
        f.write(b"".join(w.to_bytes(2, "big") for w in words))


def iris_argv(iris, cfg, env, mport):
    """iris's command line. A processor named by DEVARC_CPU (r4400 or r5000) runs at its own clock, so the stage measures that Count rate."""
    cpu = ["--cpu", env["DEVARC_CPU"]] if env.get("DEVARC_CPU") else []
    return [iris, "--config", cfg, "--machine", env.get("DEVARC_IRIS_MACHINE", "indy_ip24"), *cpu, "--monitor-port", str(mport)]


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
        sock = f"{d}/ser"
        cfg = f"{d}/iris.toml"
        if os.path.exists(log):
            os.unlink(log)
        shot = os.environ.get("DEVARC_SHOT")
        video = os.environ.get("DEVARC_VIDEO")
        audio = os.environ.get("DEVARC_AUDIO")
        open(cfg, "w").write(config_text(os.environ, out, vh, log, sock, f"{d}/ci"))
        if not os.environ.get("DEVARC_LE_FLASH"):
            stock_chip(os.environ, out, f"{d}/prom-chip.bin")
        if os.environ.get("DEVARC_LE_FLASH"):
            write_le_eerom(f"{d}/nvram.bin.cpu-eerom", int(os.environ.get("DEVARC_EEROM_WORD0", "0xfbff"), 16))
            if os.environ.get("DEVARC_NVRAM_SEED"):
                shutil.copyfile(os.environ["DEVARC_NVRAM_SEED"], f"{d}/nvram.bin")
            if os.environ.get("DEVARC_NVEEPROM_SEED"):
                shutil.copyfile(os.environ["DEVARC_NVEEPROM_SEED"], f"{d}/nveeprom.bin")
        env = dict(os.environ)
        if audio:
            env["IRIS_AUDIO_DUMP"] = os.path.abspath(audio)
        mport = 18000 + os.getpid() % 1000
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
        try:
            for _ in range(100):
                if os.path.exists(sock):
                    break
                time.sleep(0.1)
            if shot or video:  # --ci parks the CPU until told to start
                ci_call(f"{d}/ci", {"cmd": "start"})
            rec = videorec().start("ci", f"{d}/ci", log) if video else None
            c = socket.socket(socket.AF_UNIX)
            c.connect(sock)
            c.settimeout(0.5)
            seen = b""
            typed = 0
            start = time.time()
            end = start + secs
            if os.environ.get("DEVARC_LE_FLASH"):
                typed = 2  # no menu: the PROM is the chip's own
            after = float(os.environ.get("DEVARC_AFTER", 0))
            while time.time() < end:
                if after and time.time() > start + after:
                    break
                try:
                    seen += c.recv(65536)
                except OSError:
                    pass
                if typed == 0 and b"Option?" in seen:
                    c.sendall(b"5\r")
                    typed = 1
                elif typed == 1 and b">>" in seen.split(b"Option?")[-1]:
                    time.sleep(0.5)
                    c.sendall(b"boot -f dksc(0,1,8)stub\r")
                    typed = 2
                elif os.environ.get("DEVARC_AT") and os.environ["DEVARC_AT"].encode() in seen:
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
                        print(ci_call(f"{d}/ci", {"cmd": "screenshot", "args": {"path": os.path.abspath(cmd[5:])}}))
                        continue
                    m.sendall(cmd.encode() + b"\n")
                    time.sleep(1)
                    try:
                        text += m.recv(1 << 20)
                    except OSError:
                        pass
                if os.environ.get("DEVARC_SCRIPT"):
                    bc = bootcheck()
                    bc.run_script(os.environ["DEVARC_SCRIPT"], Console(m, d), end, log + ".failed.png")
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
                            print(ci_call(f"{d}/ci", req))
                        except OSError as e:
                            print(f"run-iris: {req['cmd']}: {e}")
                    sys.exit("run-iris: iris never noted a power-off from the guest")
            elif shot:
                print(ci_call(f"{d}/ci", {"cmd": "screenshot", "args": {"path": os.path.abspath(shot)}}))
        finally:
            if rec:
                rec.stop()  # while iris still answers, so the video ends on the last screen
            p.kill()
            p.wait()
            if rec:
                rec.encode()


if __name__ == "__main__":
    main()
