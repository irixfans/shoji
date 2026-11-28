#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["lz4==4.3.3", "brotli==1.1.0"]
# ///
"""Measure how small PROM pieces store, alone and as one half of a two-build image.

    codecs.py size [--order be|le] FILE[@LO:HI] ...      one row of codec sizes per piece
    codecs.py pair [--order be|le] BASE[@LO:HI] OTHER[@LO:HI]   what OTHER costs once BASE is stored

FILE@LO:HI takes a byte range (hex or decimal). --order is the byte order of the code, for the branch
filter. zstd is the host's CLI; everything else is Python. Nothing is written but stdout.
"""
import argparse
import lzma
import os
import subprocess
import sys
import tempfile
import zlib

import brotli
import lz4.frame

BRANCH_RT = {0, 1, 2, 3, 16, 17, 18, 19}   # REGIMM bltz, bgez, bltzl, bgezl and the -al forms


def load(spec):
    path, _, rng = spec.partition("@")
    data = open(path, "rb").read()
    if rng:
        lo, hi = (int(x, 0) for x in rng.split(":"))
        data = data[lo:hi]
    return data


def branch_filter(data, order):
    """PC-relative branch offsets to absolute word targets, as a BCJ filter does for x86 calls."""
    out = bytearray(data)
    for i in range(0, len(out) - 3, 4):
        w = int.from_bytes(out[i:i + 4], order)
        op = w >> 26
        if op in (4, 5, 6, 7, 20, 21, 22, 23) or (op == 1 and (w >> 16) & 31 in BRANCH_RT):
            w = (w & ~0xFFFF) | ((w + (i >> 2)) & 0xFFFF)
            out[i:i + 4] = w.to_bytes(4, order)
    return bytes(out)


def swap32(data):
    data = data + b"\0" * (-len(data) % 4)
    return b"".join(data[i:i + 4][::-1] for i in range(0, len(data), 4))


def xz(data, lc=3, lp=0, pb=2):
    f = [{"id": lzma.FILTER_LZMA1, "preset": 9 | lzma.PRESET_EXTREME, "lc": lc, "lp": lp, "pb": pb,
          "dict_size": max(1 << 16, 1 << (len(data) - 1).bit_length())}]
    return len(lzma.compress(data, format=lzma.FORMAT_RAW, filters=f))


def xz_best(data):
    return min((xz(data, lc, lp, pb), f"lc{lc}lp{lp}pb{pb}")
               for lc in (0, 1, 2, 3, 4) for lp in (0, 2) for pb in (0, 2) if lc + lp <= 4)


def zstd(data, *extra):
    with tempfile.TemporaryDirectory() as d:
        src = os.path.join(d, "in")
        open(src, "wb").write(data)
        out = subprocess.run(["zstd", "-q", "-c", "--ultra", "-22", "--no-check", *extra, src],
                             check=True, capture_output=True).stdout
    return len(out)


def sizes(data, order):
    best, params = xz_best(data)
    fbest, fparams = xz_best(branch_filter(data, order))
    return {
        "raw": len(data),
        "lz4hc": len(lz4.frame.compress(data, compression_level=16, store_size=False)),
        "deflate9": len(zlib.compress(data, 9)) - 6,
        "zstd22": zstd(data),
        "brotli11": len(brotli.compress(data, quality=11, lgwin=24)),
        "lzma(3,0,2)": xz(data),
        "lzma best": f"{best} {params}",
        "lzma+branch": f"{fbest} {fparams}",
    }


def main():
    p = argparse.ArgumentParser()
    p.add_argument("cmd", choices=("size", "pair"))
    p.add_argument("--order", choices=("be", "le"), default="be")
    p.add_argument("files", nargs="+")
    a = p.parse_args()
    order = "big" if a.order == "be" else "little"
    if a.cmd == "size":
        for spec in a.files:
            print(spec, sizes(load(spec), order))
        return
    base, other = (load(s) for s in a.files)
    alone_b, alone_o = xz(base), xz(other)
    rows = {"base lzma": alone_b, "other lzma": alone_o}
    for name, o in (("as is", other), ("word-swapped", swap32(other))):
        rows[f"other given base, lzma, {name}"] = xz(base + o) - alone_b
        with tempfile.TemporaryDirectory() as d:
            bp = os.path.join(d, "base")
            open(bp, "wb").write(base)
            rows[f"other given base, zstd patch, {name}"] = zstd(o, f"--patch-from={bp}", "--long=27")
    same = sum(base[i] == other[i] for i in range(min(len(base), len(other))))
    sw = swap32(other)
    words = sum(base[i:i + 4] == sw[i:i + 4] and base[i:i + 4] != b"\0\0\0\0"
                for i in range(0, min(len(base), len(sw)) - 3, 4))
    rows["bytes equal at same offset"] = same
    rows["nonzero words equal after swap"] = words
    for k, v in rows.items():
        print(f"{k:42} {v}")


if __name__ == "__main__":
    sys.exit(main())
