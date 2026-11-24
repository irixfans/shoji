#!/usr/bin/env python3
"""Choose where each overflow function (`.text.ovf.fn_<offset>`) sits in free flash.

    ovf_layout.py ELF FUNCTIONS.txt OUT.txt

ELF is a build that put every overflow function in the flash tail, only to measure them. Free flash is the
tail (0xdde00 to the environment sectors at 0xe0000) and the cleared remains of rebuilt functions: the range
of an overflow function after the 8-byte jump that enters it, and the unused end of a function that fit.
Best fit, largest function first. OUT.txt has one `fn_<offset> 0x<address>` line per function; build.rs
reads it (ovf-layout.txt) and links each function there. The code is position independent inside the
flash window (jumps and calls encode the low 28 bits of the address), so the second link is the same size.
"""
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "tools" / "pack"))
import overlay  # noqa: E402

MAPPED = 0xC00000001FC00000
TAIL = (0xDDE00, 0xE0000)


def main(argv):
    elf = open(argv[1], "rb").read()
    sizes = overlay.function_sizes(argv[2])
    ovf, holes = {}, [TAIL]
    for name, addr, data in overlay.sections(elf):
        if ".fn_" not in name:
            continue
        fn = "fn_" + name.rsplit("fn_", 1)[1]
        off, size = sizes[fn]
        if ".ovf." in name:
            ovf[fn] = len(data)
            holes.append((off + 8, off + size))
        elif len(data) < size:
            holes.append(((off + len(data) + 3) & ~3, off + size))
    holes = sorted((lo, hi) for lo, hi in holes if hi - lo >= 4)
    placed = {}
    for fn, n in sorted(ovf.items(), key=lambda kv: -kv[1]):
        n = (n + 3) & ~3
        fit = [(hi - lo, lo, hi) for lo, hi in holes if hi - lo >= n]
        if not fit:
            raise SystemExit("ovf_layout: no free flash for %s (%d bytes)" % (fn, n))
        _, lo, hi = min(fit)
        holes.remove((lo, hi))
        placed[fn] = lo
        if hi - (lo + n) >= 4:
            holes.append((lo + n, hi))
    with open(argv[3], "w") as f:
        for fn in sorted(placed):
            f.write("%s %#x\n" % (fn, MAPPED + placed[fn]))
    print("ovf_layout: %d functions, %d bytes placed, %d bytes of holes left" %
          (len(placed), sum((ovf[f] + 3) & ~3 for f in placed), sum(hi - lo for lo, hi in holes)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
