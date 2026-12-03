#!/usr/bin/env python3
"""Choose where each overflow function (`.text.ovf.fn_<offset>`) sits in free flash.

    ovf_layout.py [--port ip27|ip35] ELF FUNCTIONS.txt OUT.txt

ELF is a build that put every overflow function in the flash tail, only to measure them. Free flash is the
tail (0xdde00 to the environment sectors at 0xe0000) and the cleared remains of rebuilt functions: the range
of an overflow function after the 8-byte jump that enters it, and the unused end of a function that fit.
A function may continue in a second piece, `.text.ovf.fn_<offset>.<word>`: it is placed on its own, has no SGI range
to clear and no entry jump (the first piece jumps to it). Best fit, largest function first, ties in function offset order. OUT.txt has one
`fn_<offset>[.<word>] 0x<address>` line per piece; build.rs reads it (ovf-layout.txt) and links each piece there.
The code is position independent inside the flash window (jumps and calls encode the low 28 bits of the address), so the second link is the same size.

IP35 (--port ip35) has no tail the copy keeps: its PROM copies exactly the payload (0x1686a8 bytes), so every overflow
function goes into a hole inside it.

The PROM copies flash 0 up to COPY_END to RAM and then runs the same addresses from the copy, so flash
past COPY_END is not there for code that runs after the copy. Only the functions listed in pre_copy.txt
(next to FUNCTIONS.txt; tools/precopy.py writes it) are known to run before the copy alone and may go
there; any other overflow function goes below COPY_END, and the build fails when none has room.

extra_holes.txt (next to FUNCTIONS.txt) lists more free flash as `0x<start> 0x<end>` lines. Holes that touch
or overlap are one hole, so a function may use the cleared end of one function and the start of the next.
"""
import glob
import os
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3] / "tools" / "pack"))
import overlay  # noqa: E402

MAPPED = 0xC00000001FC00000
# Per port: the flash tail (None when the copy takes all there is) and the end of the PROM's copy of itself;
# flash from there on is not in the RAM copy.
PORTS = {"ip27": dict(tail=(0xDDE00, 0xE0000), copy_end=0xDDE00), "ip35": dict(tail=None, copy_end=0x1686A8)}
TAIL = COPY_END = LIMIT = None


def use_port(name):
    global TAIL, COPY_END, LIMIT
    TAIL, COPY_END = PORTS[name]["tail"], PORTS[name]["copy_end"]
    LIMIT = TAIL[1] if TAIL else COPY_END


use_port("ip27")


def pre_copy_only(path):
    """The functions pre_copy.txt lists (`0x<offset> fn_<offset>` lines): none when the file is missing."""
    if not os.path.exists(path):
        return set()
    return {line.split()[1] for line in open(path) if line.strip() and not line.startswith("#")}


def executed_ranges(folder):
    """(start, end) of each block a captured run executed: executed.txt and executed.d/*.txt beside FUNCTIONS.txt."""
    out = []
    for path in [os.path.join(folder, "executed.txt")] + glob.glob(os.path.join(folder, "executed.d", "*.txt")):
        if os.path.exists(path):
            for line in open(path):
                if line.strip() and not line.startswith("#"):
                    off, n = (int(x, 16) for x in line.split()[:2])
                    out.append((off, off + n))
    return out


def extra_ranges(path, executed):
    """The ranges of extra_holes.txt. None may hold a block a captured run executes; the rest is the file's word."""
    if not os.path.exists(path):
        return []
    out = []
    for line in open(path):
        if not line.strip() or line.startswith("#"):
            continue
        lo, hi = (int(x, 16) for x in line.split()[:2])
        if not 0 <= lo < hi <= LIMIT:
            raise SystemExit("ovf_layout: %s: bad range %s" % (path, line.strip()))
        for a, b in executed:
            if a < hi and lo < b:
                raise SystemExit("ovf_layout: %s: %#x-%#x holds the executed block at %#x" % (path, lo, hi, a))
        out.append((lo, hi))
    return out


def merge_holes(holes):
    """Holes that touch or overlap become one."""
    out = []
    for lo, hi in sorted(holes):
        if out and lo <= out[-1][1]:
            out[-1] = (out[-1][0], max(hi, out[-1][1]))
        else:
            out.append((lo, hi))
    return out


def split_at_copy_end(holes):
    """Holes cut at COPY_END, so each lies wholly in flash the copy takes or wholly in flash it leaves out."""
    out = []
    for lo, hi in holes:
        if lo < COPY_END < hi:
            out += [(lo, COPY_END), (COPY_END, hi)]
        else:
            out.append((lo, hi))
    return out


def main(argv):
    argv = list(argv)
    use_port("ip27")
    if len(argv) > 2 and argv[1] == "--port":
        use_port(argv[2])
        del argv[1:3]
    elf = open(argv[1], "rb").read()
    sizes = overlay.function_sizes(argv[2])
    folder = os.path.dirname(argv[2])
    ovf, holes = {}, [TAIL] if TAIL else []
    for name, addr, data in overlay.sections(elf, any_order=True):
        if ".fn_" not in name:
            continue
        fn = "fn_" + name.rsplit("fn_", 1)[1]
        off, size = sizes[fn.split(".")[0]]
        if ".ovf." in name:
            ovf[fn] = len(data)
            if "." not in fn:      # a second piece has no SGI range of its own
                holes.append((off + 8, off + size))
        elif len(data) < size:
            holes.append(((off + len(data) + 3) & ~3, off + size))
    holes += extra_ranges(os.path.join(folder, "extra_holes.txt"), executed_ranges(folder))
    # Merge first, or the pieces either side of COPY_END would join again.
    holes = sorted((lo, hi) for lo, hi in split_at_copy_end(merge_holes(holes)) if hi - lo >= 4)
    free_before = sum(hi - lo for lo, hi in holes if hi <= COPY_END)
    early = pre_copy_only(os.path.join(folder, "pre_copy.txt"))
    placed = {}
    # Functions that may run after the copy choose first, among the flash the copy takes; the ones that
    # run only before it then prefer the flash it leaves out. Equal sizes go in offset order, not ELF order.
    for fn, n in sorted(ovf.items(), key=lambda kv: (kv[0] in early, -kv[1], sizes[kv[0].split(".")[0]][0], kv[0])):
        n = (n + 3) & ~3
        fit = [(hi - lo, lo, hi) for lo, hi in holes if hi - lo >= n and (fn in early or hi <= COPY_END)]
        if not fit:
            largest = max([hi - lo for lo, hi in holes if hi <= COPY_END], default=0)
            raise SystemExit("ovf_layout: no free flash below %#x for %s (%d bytes), which can run after the copy; "
                             "the largest hole below it is %d bytes" % (COPY_END, fn, n, largest))
        left_out = [f for f in fit if f[1] >= COPY_END]
        _, lo, hi = min(left_out if fn in early and left_out else fit)
        holes.remove((lo, hi))
        placed[fn] = lo
        if hi - (lo + n) >= 4:
            holes.append((lo + n, hi))
    with open(argv[3], "w") as f:
        for fn in sorted(placed):
            f.write("%s %#x\n" % (fn, MAPPED + placed[fn]))
    late = [fn for fn in placed if fn not in early]
    left = [hi - lo for lo, hi in holes if hi <= COPY_END]
    print("ovf_layout: %d functions, %d bytes placed, %d bytes of holes left; the %d that can run after the copy "
          "are all below %#x" % (len(placed), sum((ovf[f] + 3) & ~3 for f in placed), sum(hi - lo for lo, hi in holes),
                             len(late), COPY_END))
    print("ovf_layout: capacity below %#x: %d bytes free, %d bytes of overflow after the copy placed, %d bytes "
          "left, largest hole %d bytes" % (COPY_END, free_before, sum((ovf[f] + 3) & ~3 for f in late), sum(left),
                                           max(left, default=0)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
