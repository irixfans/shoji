#!/usr/bin/env python3
"""Check that the Rev E rebuild laid over the user's image changes only the functions that Rust rebuilds.

usage: checkreve.py IMAGE HYBRID.bin FUNCTIONS.txt SRC_DIR

The functions the generated `naked_asm` module holds give SGI's words back, so every byte outside the ranges of the Rust modules'
(`SRC_DIR/pk_reve_*.rs`) functions must equal the image's. Those ranges are the scenarios' to prove (tools/promdiff/scenarios_ip22.py).
Prints how many functions are Rust.
"""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import genrebuild  # noqa: E402
import revemap  # noqa: E402


def differences(image, hybrid, funcs, rust):
    """The offsets of the first differing byte of each run outside the Rust functions' ranges, and the Rust functions' count."""
    if len(image) != len(hybrid):
        return [min(len(image), len(hybrid))], len(rust)
    inside = bytearray(len(image))
    for off, size in funcs:
        if off in rust:
            inside[off:off + size] = b"\x01" * size
    bad = [i for i in range(len(image)) if image[i] != hybrid[i] and not inside[i]]
    return [i for n, i in enumerate(bad) if n == 0 or i != bad[n - 1] + 1], len(rust)


def main(argv):
    if len(argv) != 5:
        sys.exit(__doc__)
    with open(argv[1], "rb") as f:
        image = f.read()
    with open(argv[2], "rb") as f:
        hybrid = f.read()
    funcs = revemap.functions(argv[3])
    rust = genrebuild.rebuilt(argv[4])
    missing = rust - {off for off, _ in funcs}
    if missing:
        sys.exit("checkreve: Rust functions at offsets that are not functions of the Rev E list: %s" % sorted(hex(m) for m in missing))
    bad, n = differences(image, hybrid, funcs, rust)
    if bad:
        sys.exit("checkreve: the hybrid differs from SGI's image outside the Rust functions, first at %s" % ", ".join(hex(b) for b in bad[:8]))
    print("checkreve: %d Rust functions; everything else is SGI's image byte for byte" % n)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
