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
IRIS must be the iris branch with the little-endian CPU mode. DEVARC_MON is a
list of monitor commands (";" separated), their output in SERIAL.LOG.mon; they
run at the end, or as soon as the console shows DEVARC_AT.
"""
import os
import socket
import subprocess
import sys
import tempfile
import threading
import time

CONFIG = """headless = true
no_audio = true
banks = [128, 128, 128, 64]
serial_socket_b = "{sock}"
serial_log = "{log}"
[scsi.1]
path = "{vh}"
cdrom = false
"""


def main():
    iris, out, vh, log = (os.path.abspath(a) for a in sys.argv[1:5])
    secs = float(sys.argv[5]) if len(sys.argv) > 5 else 120
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as d:
        sock = f"{d}/ser"
        cfg = f"{d}/iris.toml"
        if os.path.exists(log):
            os.unlink(log)
        open(cfg, "w").write(CONFIG.format(sock=sock, log=log, vh=vh))
        env = dict(os.environ, IRIS_SPIKE_LE_LANES="1", IRIS_SPIKE_PROM_PATCH=f"{out}/prom-patch.txt")
        mport = 18000 + os.getpid() % 1000
        p = subprocess.Popen([iris, "--config", cfg, "--machine", "indy_ip24", "--clock-fixed-mhz", "75",
                              "--monitor-port", str(mport)],
                             cwd=d, env=env, stdin=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True,
                             errors="replace")
        # A guest spinning on an absent device makes iris report every access;
        # keep the start of its log.
        def keep_head():
            with open(log + ".iris", "w") as f:
                for n, line in enumerate(p.stderr):
                    if n < 3000:
                        f.write(line)
        threading.Thread(target=keep_head, daemon=True).start()
        try:
            for _ in range(100):
                if os.path.exists(sock):
                    break
                time.sleep(0.1)
            c = socket.socket(socket.AF_UNIX)
            c.connect(sock)
            c.settimeout(0.5)
            seen = b""
            typed = 0
            end = time.time() + secs
            while time.time() < end:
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
                m = socket.create_connection(("127.0.0.1", mport), timeout=5)
                text = b""
                for cmd in os.environ["DEVARC_MON"].split(";"):
                    m.sendall(cmd.encode() + b"\n")
                    time.sleep(1)
                    try:
                        text += m.recv(1 << 20)
                    except OSError:
                        pass
                open(log + ".mon", "wb").write(text)
        finally:
            p.kill()
            p.wait()


main()
