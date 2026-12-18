#!/usr/bin/env python3
"""Which of the Indy's or Indigo2's PROM functions must stay raw in flash, from the code alone.

    ip22early.py list  IMAGE FUNCTIONS BOARD       the raw set, as early.txt lines
    ip22early.py check IMAGE FUNCTIONS EARLY BOARD the file against the image

The raw set is every function the vector table and the reset routine reach by `j` and `jal` (the vectors' targets, the reset routine's
callees and what those call), without the entries that start the monitor proper: the board bring-up that SGI's main jump enters, the
function that jump's neighbours land in, and the default vector handler. On the IP24 5.3 Rev B10 image this is exactly the 39
functions the slice 1 capture measured (docs/designs/dual-boot-image.md 2.7), so for the IP22 5.3 Rev E image, whose capture was not
taken, it is the same rule on its own code (inferred, not measured). No function of either set calls through `jalr`.
"""
import bisect
import struct
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import ip22reloc as R  # noqa: E402

# Per board: the vectors' targets are read from the table; `entries` are flash offsets inside the functions that start the monitor
# proper: the reset routine's jump to the main routine, its jump to the monitor-entry function, and the default vector handler.
BOARDS = {
    "b10": {"entries": (0x2000, 0x6B8, 0x7C4, 0x828, 0x30B4, 0x32A4), "reasons": "IP24 5.3 Rev B10"},
    "reve": {"entries": (0x21A0, 0x6CC, 0x7D8), "reasons": "IP22 5.3 Rev E"},
}
VECTORS = (0x000, 0x200, 0x280, 0x300, 0x380)


class EarlyError(Exception):
    pass


def jump_target(word):
    return (((word & 0x3FFFFFF) << 2) & 0x0FFFFFFF) - 0x0FC00000 if word >> 26 in (2, 3) else None


def closure(image, functions, entries):
    """The sorted function starts reached from the reset routine and the vector targets, leaving out the functions that hold `entries`."""
    size = {off: n for off, n, _ in functions if not _.startswith("data_")}
    starts = sorted(size)

    def function_of(off):
        i = bisect.bisect_right(starts, off) - 1
        return starts[i] if i >= 0 and off < starts[i] + size[starts[i]] else None

    stop = {function_of(o) for o in entries}
    if None in stop:
        raise EarlyError("a monitor entry is not inside a function of the list")
    roots = {0}
    for v in VECTORS:
        target = jump_target(struct.unpack_from(">I", image, v)[0])
        if target is None or function_of(target) is None:
            raise EarlyError("the vector at %#x is not a jump into a function" % v)
        roots.add(function_of(target))
    seen, todo = set(), sorted(roots - stop)
    while todo:
        f = todo.pop()
        if f in seen or f in stop:
            continue
        seen.add(f)
        for at in range(f, f + size[f], 4):
            w = struct.unpack_from(">I", image, at)[0]
            if w >> 26 == 0 and w & 0x3F == 9:
                raise EarlyError("the function at %#x calls through jalr at %#x: the closure cannot follow it" % (f, at))
            t = jump_target(w)
            if t is not None and 0 <= t < starts[-1] + size[starts[-1]] and function_of(t) is not None:
                todo.append(function_of(t))
    return sorted(seen)


def lines(image, functions, board):
    name = BOARDS[board]["reasons"]
    out = ["# The %s functions that stay raw in flash in the one-image layout: the static closure of the vector table and the reset routine," % name,
           "# without the monitor's entries (tools/pack/ip22early.py list, which `check` compares with this file). `0xOFFSET`."]
    out += ["0x%05x" % f for f in closure(image, functions, BOARDS[board]["entries"])]
    return out


def main(argv):
    if len(argv) not in (5, 6) or argv[1] not in ("list", "check") or (argv[1] == "check") != (len(argv) == 6) or argv[-1] not in BOARDS:
        raise SystemExit(__doc__)
    image = Path(argv[2]).read_bytes()
    functions = R.load_functions(argv[3])
    if argv[1] == "list":
        print("\n".join(lines(image, functions, argv[-1])))
        return 0
    have = sorted(R.load_early(argv[4]))
    want = closure(image, functions, BOARDS[argv[-1]]["entries"])
    if have != want:
        print("ip22early: %s is not the closure: missing %s, extra %s" % (
            argv[4], " ".join("%#x" % f for f in sorted(set(want) - set(have))), " ".join("%#x" % f for f in sorted(set(have) - set(want)))), file=sys.stderr)
        return 1
    print("ip22early: %d functions, as the closure" % len(want))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
