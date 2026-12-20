#!/usr/bin/env python3
"""Pair the IP24 5.3 Rev B10 image's functions with the same routine in the IP22 5.3 Rev E image.

usage: revemap.py B10_IMAGE REVE_IMAGE OUT.txt   (reads functions.txt and functions-reve.txt beside this script's directory)

A pair is two functions with the same words once `j` and `jal` targets are masked, whose calls go to paired functions in the same
order. A function whose words several Rev E functions share is paired when its callees settle which, or else when only one of them
lies between the Rev E functions that the nearest paired neighbours before and after it went to (the two images lay their code out in
the same order). A function that stays ambiguous, or whose callees cannot be paired, has no row. The words are SGI's, so only offsets
are written.
Rows are `ip24_offset reve_offset size` in hex; the rebuild's Rev E modules and `tools/promdiff/scenarios_ip22.py` read them.
"""
import collections
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
PROM = os.path.join(HERE, "..")
FLASH_MASK = 0x7FFFF


def functions(path):
    """(offset, size) of each function of a list file; the inline text runs are not functions."""
    rows = []
    with open(path) as f:
        for line in f:
            if line.strip() and not line.startswith("#"):
                off, size, name = line.split()
                if not name.startswith("data_"):
                    rows.append((int(off, 16), int(size, 16)))
    return rows


def words(image, off, size):
    return struct.unpack(">%dI" % (size // 4), image[off:off + size])


def masked(ws):
    return tuple(w & 0xFC000000 if w >> 26 in (2, 3) else w for w in ws)


def targets(ws):
    """The code offset each word jumps to (a `j` or `jal`), None for every other word."""
    return [(w & 0x3FFFFFF) << 2 & FLASH_MASK if w >> 26 in (2, 3) else None for w in ws]


def pair(old_image, old_funcs, new_image, new_funcs):
    """{old offset: new offset} for the functions that pair as described above."""
    old_size, new_size = dict(old_funcs), dict(new_funcs)
    by_words = collections.defaultdict(list)
    for off, size in new_funcs:
        by_words[masked(words(new_image, off, size))].append(off)
    cand = {off: by_words.get(masked(words(old_image, off, size)), []) for off, size in old_funcs}
    cur = {off: c[0] for off, c in cand.items() if len(c) == 1}

    def calls(a, b):
        return zip(targets(words(old_image, a, old_size[a])), targets(words(new_image, b, new_size[b])))

    def agrees(a, b):
        return all(x is None or x not in cur or cur[x] == y for x, y in calls(a, b))

    changed = True
    while changed:
        changed = False
        for a, b in list(cur.items()):
            for x, y in calls(a, b):
                if x is not None and x not in cur and y in cand.get(x, ()):
                    cur[x] = y
                    changed = True
        for a, c in cand.items():
            if a not in cur:
                ok = [b for b in c if agrees(a, b)]
                if len(ok) == 1:
                    cur[a] = ok[0]
                    changed = True
    taken = collections.Counter(cur.values())
    cur = {a: b for a, b in cur.items() if taken[b] == 1 and agrees(a, b)}
    # Same-words functions the callees cannot tell apart: the one that keeps the neighbours' order.
    order = [off for off, _ in old_funcs]
    for i, a in enumerate(order):
        if a in cur or len(cand[a]) < 2:
            continue
        after = min((cur[x] for x in order[i + 1:] if x in cur), default=1 << 30)
        before = max((cur[x] for x in order[:i] if x in cur and cur[x] < after), default=-1)
        inside = [b for b in cand[a] if before < b < after and b not in cur.values()]
        if len(inside) == 1 and agrees(a, inside[0]):
            cur[a] = inside[0]
    return cur


def render(pairs, sizes):
    out = ["# IP24 5.3 Rev B10 offset, IP22 5.3 Rev E offset, size: functions with the same words once call targets are masked (tools/revemap.py)"]
    out += ["0x%05x 0x%05x 0x%x" % (a, b, sizes[a]) for a, b in sorted(pairs.items())]
    return "\n".join(out) + "\n"


def read_rows(path):
    """{IP24 offset: (Rev E offset, size)} from a map file."""
    with open(path) as f:
        return {int(r[0], 16): (int(r[1], 16), int(r[2], 16)) for r in (l.split() for l in f if l.strip() and not l.startswith("#"))}


def read(path):
    """{IP24 offset: Rev E offset} from a map file."""
    return {a: b for a, (b, _) in read_rows(path).items()}


def main(argv):
    if len(argv) != 4:
        sys.exit(__doc__)
    with open(argv[1], "rb") as f:
        old = f.read()
    with open(argv[2], "rb") as f:
        new = f.read()
    old_funcs = functions(os.path.join(PROM, "functions.txt"))
    pairs = pair(old, old_funcs, new, functions(os.path.join(PROM, "functions-reve.txt")))
    with open(argv[3], "w") as f:
        f.write(render(pairs, dict(old_funcs)))
    print("%d of %d functions paired" % (len(pairs), len(old_funcs)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
