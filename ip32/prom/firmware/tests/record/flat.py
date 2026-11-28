"""Build fw418.flat, the 4.18 firmware segment at its run-time addresses (offset = address - 0x81000000),
which the Unicorn recorders load. Read the segment as one blob and the read-only and data chunks sit 8 and
0x10 bytes off, so every string and table the recorders read is wrong.

    python3 -I flat.py firmware.bin ip32prom.image.prom.json > fw418.flat

firmware.bin is the segment promkit unpacks; the load map comes from its prom.json.
"""
import hashlib
import json
import sys

LOAD = 0x81000000
SIZE = 0x60000
SHA256 = "9cfc303d756516248f9ffb24894dda06a152feff21efd761655787e131235242"


def flat(segment, prom):
    if hashlib.sha256(segment).hexdigest() != SHA256:
        raise SystemExit("not the 4.18 firmware segment")
    seg = next(s for s in json.load(open(prom))["segments"] if s["name"] == "firmware")
    out = bytearray(SIZE)
    for r in seg["regions"]:
        at, src, n = (int(r[k], 0) for k in ("address", "offset", "length"))
        out[at - LOAD:at - LOAD + n] = segment[src:src + n]
    return bytes(out)


if __name__ == "__main__":
    sys.stdout.buffer.write(flat(open(sys.argv[1], "rb").read(), sys.argv[2]))
