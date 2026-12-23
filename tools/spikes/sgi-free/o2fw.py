"""The O2 4.18 firmware segment as the build and promdiff see it, and chips' routine map for it."""
import json
import os
import struct

BASE = 0x81000000
# (first address, end address, file offset shift): the load map of the segment, as ip32/prom/firmware/build.rs has it.
CHUNKS = ((0x81000000, 0x81048E70, 0), (0x81048E70, 0x81054100, 8), (0x81054100, 0x8105FFE0, 0x10))


def default_segment():
    bench = os.environ["SHOJI_BENCH"]  # the directory holding ip32/prom-unpack/segments (the unpacked stock 4.18 image)
    return os.path.join(bench, "ip32", "prom-unpack", "segments", "firmware.bin")


def file_offset(addr):
    for lo, hi, shift in CHUNKS:
        if lo <= addr < hi:
            return addr - BASE + shift
    raise KeyError(hex(addr))


def load(path=None):
    return open(path or default_segment(), "rb").read()


def read(seg, addr, n):
    """n bytes at run-time address addr (the range may not cross a chunk)."""
    o = file_offset(addr)
    return seg[o:o + n]


def words(seg, addr, size):
    return struct.unpack(">%dI" % (size // 4), read(seg, addr, size))


def chips_functions(chips_dir, image="ip32prom-4.18.image"):
    """[(address, size, name or None, confidence, grade)] of the firmware segment, from chips' code.json."""
    p = os.path.join(chips_dir, "software/firmware/ip32/generated", image + ".code.json")
    c = json.load(open(p))
    out = []
    for f in c["functions"]:
        if f["address"]["segment"] != "firmware":
            continue
        out.append((int(f["address"]["address"], 16), int(f["size"], 16), f.get("name"), f.get("confidence"), f["grade"]))
    out.sort()
    return out
