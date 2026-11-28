#!/usr/bin/env python3
"""List the command monitor's commands: the table of (name, handler, help) pointers in the monitor's data.

    cmdtab.py IMAGE.elf functions.txt [EXECUTED.txt ...] > commands.txt   (slices 5 and 6 are separate runs: give both)

Each row is the table entry's offset, the name, the handler's offset and the function that holds it (the function map
joins handlers that nothing calls with the code before them), and `run` when one of the executed lists reaches that
function. A name that starts with a dot is a command the help text does not list.
"""
import bisect
import struct
import sys

BASE = 0xC000000011C00000


def main(argv):
    d = open(argv[1], "rb").read()
    starts, size = [], {}
    for line in open(argv[2]):
        if line.strip() and not line.startswith("#"):
            off, n = line.split()[:2]
            starts.append(int(off, 16))
            size[int(off, 16)] = int(n, 0)
    starts.sort()
    owner = lambda off: starts[bisect.bisect_right(starts, off) - 1]

    def text(addr):
        o = addr - BASE
        return d[o:d.index(b"\0", o)].decode("latin1") if 0 <= o < len(d) else None

    run = set()
    if len(argv) > 3:
        run = {owner(int(line.split()[0], 16)) for path in argv[3:] for line in open(path) if line.strip() and not line.startswith("#")}
    print("# table offset, name, handler offset, the function holding it, run: the commands of the 24-byte table (cmdtab.py)")
    seen = set()
    for o in range(0x9C000, 0x9D400, 8):
        name_p, handler_p, help_p = struct.unpack(">3Q", d[o:o + 24])
        if not (BASE < name_p < BASE + len(d) and BASE < handler_p < BASE + 0x80000):
            continue
        name = text(name_p)
        if not name or not name.isascii() or not 1 <= len(name) <= 12 or not name.lstrip(".?").replace("_", "").isalnum() or (name, handler_p) in seen:
            continue
        seen.add((name, handler_p))
        h = handler_p - BASE
        print("0x%05x %-12s 0x%05x 0x%05x%s" % (o, name, h, owner(h), " run" if owner(h) in run else ""))


if __name__ == "__main__":
    main(sys.argv)
