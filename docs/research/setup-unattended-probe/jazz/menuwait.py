"""usage: menuwait.py WORK NAME   Waits for QEMU's QMP socket, then for the ARC menu's highlighted first entry on screen."""
import os, sys, time
here = os.path.dirname(os.path.abspath(__file__))
ns = {}
exec(compile(open(os.path.join(here, "../../magnum-trace/ntctl.py")).read().replace("\nmain()\n", "\n"), "ntctl", "exec"), ns)
work, n = sys.argv[1:3]
sock = f"{work}/{n}.qmp"
for _ in range(120):
    if os.path.exists(sock):
        break
    time.sleep(1)
f = ns["qmp"](sock)
for _ in range(150):
    ns["hmp"](f, f"screendump {work}/{n}-w.ppm -f ppm")
    try:
        b = open(f"{work}/{n}-w.ppm", "rb").read()
        os.unlink(f"{work}/{n}-w.ppm")
    except OSError:
        time.sleep(1)
        continue
    parts = b.split(b"\n", 3)
    w = int(parts[1].split()[0])
    # blue ARC background, and the first menu entry's white text near row 88
    if parts[3][(300 * w + 600) * 3:(300 * w + 600) * 3 + 3] == bytes([0, 0, 176]):
        if parts[3][(88 * w) * 3:(88 * w + 400) * 3].count(bytes([255, 255, 255])) > 30:
            print("menu")
            sys.exit(0)
    time.sleep(1)
sys.exit("menu not seen")
