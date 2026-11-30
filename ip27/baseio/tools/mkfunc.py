#!/usr/bin/env python3
"""List the function starts of a base I/O PROM image (the nested copy or the card's), in overlay.py's format.

    mkfunc.py IMAGE.elf --code LO:HI [--base 0xADDR] [--table-starts] [--name TEXT] > functions.txt

IMAGE is the monitor's ELF: its one segment is loaded at 0xc000000011c00000 with file offset equal to the
offset from that address, so an offset here is a load address minus the base. A start is what tools/pack/funcmap.py
finds (a `jal` target, or the word after a `jr ra` and its delay slot when no branch reaches past it), plus a
code address held as a 64-bit pointer in the data after the code (command tables) whose previous word is a jump's
delay slot, which is how a function that nothing calls directly starts. Code address ranges are LO:HI offsets. --base
is the load address's low half when it is not the IP27 monitor's (the IP35 PROM's monitor loads at 0xc000000013000000). --table-starts adds the
entries funcmap.table_starts proves (a callback that follows a function ended by a branch, which the delay-slot rule misses).
"""
import argparse
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools" / "pack"))
import funcmap  # noqa: E402

BASE = 0x11C00000       # low half of the load address; its top nibble is what `jal` takes from the caller
PTR_TOP = 0xC0000000


def pointer_starts(data, lo, hi, starts, base=BASE):
    """Offsets in [lo, hi) held as 64-bit load addresses in the data after the code that follow a jump."""
    w = funcmap.words(data)
    found = set()
    for off in range(hi, len(data) - 7, 8):
        v = struct.unpack_from(">Q", data, off)[0]
        t = (v & 0xFFFFFFFF) - base
        if v >> 32 == PTR_TOP and lo <= t < hi and t % 4 == 0 and t not in starts:
            prev = w[(t - 8) // 4]
            if prev == funcmap.JR_RA or prev >> 26 == funcmap.OP_J or (prev >> 26 == 0 and prev & 0x3F == 8):
                found.add(t)
    return found


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("image")
    ap.add_argument("--code", required=True, metavar="LO:HI")
    ap.add_argument("--base", type=lambda x: int(x, 0), default=BASE)
    ap.add_argument("--table-starts", action="store_true")
    ap.add_argument("--name", default="the image")
    a = ap.parse_args(argv)
    data = Path(a.image).read_bytes()
    lo, hi = (int(x, 0) for x in a.code.split(":"))
    starts, calls = funcmap.scan(data, hi, slots=[(0, 0)], base=a.base, ranges=[(lo, hi)])
    starts = sorted(set(starts) | pointer_starts(data, lo, hi, set(starts), a.base))
    if a.table_starts:
        starts = sorted(set(starts) | {t for t in funcmap.table_starts(data, hi, starts, base=a.base) if t >= lo})
    sys.stdout.write(funcmap.format_list(
        starts, hi, "offset size name: every function start found in %s, offsets from the load address 0xc0000000%08x "
        "(%d calls read)" % (a.name, a.base, len(calls)), (), [(lo, hi)]))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
