#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["rabbitizer", "pyelftools"]
# ///
"""Restructure every routine of the O2 firmware that tier 1 takes and compile the lot for both byte orders (compile only, nothing runs).

usage: build_all_t1.py WORKDIR [o2|indy]    (needs SHOJI_BENCH; CHIPS_DIR for o2)"""
import collections
import os
import signal
import sys
import time

import build_lifted
import o2fw
import restructure


def main():
    work = os.path.abspath(sys.argv[1])
    which = sys.argv[2] if len(sys.argv) > 2 else "o2"
    if which == "o2":
        seg = o2fw.load()
        fns = [(x, s) for x, s, n, c, g in o2fw.chips_functions(os.environ["CHIPS_DIR"]) if x < 0x81048E70]
        fetch = lambda a: int.from_bytes(o2fw.read(seg, a, 4), "big")
    else:
        img = open(os.path.join(os.environ["SHOJI_BENCH"], "ip24", "ip24prom-5.3revB10.bin"), "rb").read()
        fns = []
        for line in open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "ip22", "prom", "functions.txt")):
            if line.startswith("#") or not line.strip():
                continue
            off, size, name = line.split()
            if name.startswith("fn_"):
                fns.append((0xBFC00000 + int(off, 16), int(size, 16)))
        fetch = lambda a: int.from_bytes(img[a - 0xBFC00000:a - 0xBFC00000 + 4], "big")
    sizes = dict(fns)
    signal.signal(signal.SIGALRM, lambda *a: (_ for _ in ()).throw(TimeoutError()))
    hand, ok = {}, []
    for a, s in fns:
        signal.alarm(10)
        try:
            hand[a], _ = restructure.restructure(fetch, a, s, sizes)
            ok.append((a, s))
        except Exception:
            pass
        finally:
            signal.alarm(0)
    stats, per = build_lifted.generate(os.path.join(work, "t1all-" + which), ok, fetch, hand=hand, opt="s")
    text = open(os.path.join(work, "t1all-" + which, "src", "gen.rs")).read()
    print("restructured %d routines, %d Rust lines" % (len(ok), text.count("\n")))
    for order in ("be", "le"):
        t = time.time()
        try:
            elf = build_lifted.build(work, "t1all-" + which, order)
            from elftools.elf.elffile import ELFFile
            sec = ELFFile(open(elf, "rb")).get_section_by_name(".text")
            print("%s: built in %.0fs, .text %d bytes (SGI's %d routines: %d bytes)" % (order, time.time() - t, sec["sh_size"], len(ok), sum(s for _, s in ok)))
        except SystemExit as e:
            print(order, "FAILED", str(e)[:3000])


if __name__ == "__main__":
    main()
