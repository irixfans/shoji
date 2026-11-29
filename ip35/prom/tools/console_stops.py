#!/usr/bin/env python3
"""Find where a stock origin300 capture sends console text, after the PROM has copied itself.

    console_stops.py TRACE TEXT... [--from N]
    console_stops.py TRACE TEXT --cut OUT [--copy K] [--from N]

The text lands in RAM as one-byte stores at rising addresses (the plugin's `dev stop text` only
sees the shared data page, which the PROM stops using at the copy), and each line is stored up to
three times (compose, ring, L1 buffer; a text with its line end is in the last two). Prints record,
instruction count and address of the last byte of every run of stores that holds a TEXT (Python
escapes: \\t \\r \\n). `--cut` copies a capture that ran past the text (`--stop-ic`) up to the end of
the Kth such run (default 1) and ends it there, so twin captures stop at the same logical point.
Needs `--ram`.
"""
import re
import sys

STORE = re.compile(r'"n":(\d+),"ic":(\d+),"k":"ram","pc":"[^"]*","va":"[^"]*","pa":"0x([0-9a-f]+)","w":1,"d":"w","v":"0x([0-9a-f]+)"')


def runs(lines, start=0):
    """Yield (n, ic, pa, text) for each run of one-byte stores at consecutive addresses."""
    cur = None
    for line in lines:
        if '"w":1,"d":"w"' not in line:
            continue
        m = STORE.search(line)
        if not m or int(m[1]) < start:
            continue
        n, ic, pa, v = int(m[1]), int(m[2]), int(m[3], 16), int(m[4], 16)
        if cur and pa == cur[2] + 1:
            cur = (n, ic, pa, cur[3] + chr(v))
        else:
            if cur:
                yield cur
            cur = (n, ic, pa, chr(v))
    if cur:
        yield cur


def main(argv):
    start = 0
    if "--from" in argv:
        i = argv.index("--from")
        start = int(argv[i + 1])
        del argv[i:i + 2]
    out, copy = None, 1
    for flag in ("--cut", "--copy"):
        if flag in argv:
            i = argv.index(flag)
            if flag == "--cut":
                out = argv[i + 1]
            else:
                copy = int(argv[i + 1])
            del argv[i:i + 2]
    path, texts = argv[1], [t.encode().decode("unicode_escape") for t in argv[2:]]
    if out:
        return cut(path, texts[0], out, copy, start)
    with open(path, encoding="utf-8") as f:
        for n, ic, pa, text in runs(f, start):
            for t in texts:
                if t in text:
                    print("record %d  ic %d  pa %#x  %r" % (n, ic, pa, t))
    return 0


def cut(path, text, out, copy, start):
    """Copy the trace up to the end of the COPYth run holding TEXT, then an end record."""
    seen = 0
    with open(path, encoding="utf-8") as src, open(out, "w", encoding="utf-8") as dst:
        dst.write(src.readline())
        cur = None
        for line in src:
            dst.write(line)
            if '"w":1,"d":"w"' not in line:
                continue
            m = STORE.search(line)
            if not m or int(m[1]) < start:
                continue
            n, ic, pa, v = int(m[1]), int(m[2]), int(m[3], 16), int(m[4], 16)
            if cur and pa == cur[2] + 1:
                cur = (n, ic, pa, cur[3] + chr(v))
            else:
                cur = (n, ic, pa, chr(v))
            if cur[3].endswith(text):
                seen += 1
                if seen == copy:
                    dst.write('{"k":"end","n":%d,"ic":%d,"stop":"text"}\n' % (n, ic))
                    print("cut at record %d, instruction %d" % (n, ic))
                    return 0
    print("fewer than %d runs hold %r" % (copy, text))
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
