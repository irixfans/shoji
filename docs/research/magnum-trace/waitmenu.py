"""Poll the guest screen; when the ARC blue menu is up, press down+up to cancel
the auto-boot countdown. usage: WORK=SCRATCH python3 -I waitmenu.py NAME"""
import os
import sys
import time

here = os.path.dirname(os.path.abspath(__file__))
ns = {}
exec(compile(open(os.path.join(here, "ntctl.py")).read().replace("\nmain()\n", "\n"), "ntctl", "exec"), ns)
D = os.environ["WORK"]
f = ns["qmp"](os.path.join(D, sys.argv[1] + ".qmp"))
end = time.time() + 200
while time.time() < end:
    ns["hmp"](f, "screendump /work/wm.ppm -f ppm")
    try:
        b = open(os.path.join(D, "wm.ppm"), "rb").read()
    except OSError:
        time.sleep(1)
        continue
    os.unlink(os.path.join(D, "wm.ppm"))
    parts = b.split(b"\n", 3)
    w = int(parts[1].split()[0])
    off = (300 * w + 600) * 3
    if parts[3][off:off + 3] == bytes([0, 0, 176]):   # ARC menu background (also the OS Loader screen)
        for k in ("down", "up"):
            ns["hmp"](f, "sendkey " + k)
            time.sleep(0.4)
        print("menu seen, countdown cancelled")
        sys.exit(0)
    time.sleep(1)
sys.exit("menu not seen")
