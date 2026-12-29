#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Check that every traced device access of a translated O2 image was made by a reversing accessor.

    check.py TRACE ELF CRATE

TRACE is devtrace.c's output, ELF the linked firmware.elf and CRATE the generated crate. A translated routine's own
load or store of a device is an access the generator wrongly took for RAM: fix the analysis, never a list of sites.
The image must be linked with `recomp-link --trace-devices`, which keeps the runtime's accessors out of line.
"""
import bisect
import pathlib
import subprocess
import sys

# the highest address recomp-link lets our code reach
IMAGE_END = 0x81140000


def translated(crate):
    """The exported names of the routines the generator took from the units, not from recomp/hand."""
    names = set()
    for line in (crate / "src/routines.rs").read_text().splitlines():
        parts = line.removesuffix(";").split(" as ")[0].split("::")
        if len(parts) == 4 and parts[1] != "hand":
            names.add(parts[3])
    return names


def check(trace, symbols, names):
    """symbols: sorted (address, name). Returns the accesses in the image and those a translated routine made itself."""
    starts = [a for a, _ in symbols]
    inside, missed = [], []
    for line in trace.splitlines():
        pc, pa, size = line.split("\t")
        pc = int(pc, 16)
        at = bisect.bisect_right(starts, pc) - 1
        if at < 0 or pc >= IMAGE_END:
            continue
        row = (pc, int(pa, 16), int(size), symbols[at][1])
        inside.append(row)
        if row[3] in names:
            missed.append(row)
    return inside, missed


def main():
    trace, elf, crate = map(pathlib.Path, sys.argv[1:])
    nm = subprocess.run(["nm", "-n", "--defined-only", elf], capture_output=True, text=True, check=True).stdout
    symbols = [(int(a, 16) & 0xFFFFFFFF, n) for a, kind, n in (l.split() for l in nm.splitlines()) if kind in "tTwW"]
    symbols.sort()
    inside, missed = check(trace.read_text(), symbols, translated(crate))
    for pc, pa, size, name in missed:
        print(f"missed\t{pc:#010x}\t{pa:#010x}\t{size}\t{name}")
    print(f"{len(inside)} device access sites in the image, {len(missed)} missed")
    # a trace that saw nothing proves nothing
    sys.exit(1 if missed or not inside else 0)


if __name__ == "__main__":
    main()
