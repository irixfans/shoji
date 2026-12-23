#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["rabbitizer"]
# ///
"""Run the tier 1 and 2 restructurer over every routine of the O2 4.18 firmware and the Indy 5.3 Rev B10 PROM: how many it takes whole.

usage: survey_t1.py [--chips DIR] [--bench DIR] [--write DIR]   (--write keeps the O2 Rust, for the compile check)"""
import argparse
import collections
import json
import os
import signal
import sys

import o2fw
import restructure


class Slow(Exception):
    pass


def alarm(*_):
    raise Slow()


def run(label, fetch, funcs, sizes, write=None):
    signal.signal(signal.SIGALRM, alarm)
    ok, why, lines, insns_ok, texts = 0, collections.Counter(), 0, 0, []
    agg = collections.Counter()
    for a, size in funcs:
        signal.alarm(10)
        try:
            text, st = restructure.restructure(fetch, a, size, sizes)
            ok += 1
            lines += st["lines"]
            insns_ok += size // 4
            agg.update({k: v for k, v in st.items() if k in ("stmts_decoded", "stmts_after_fold_dce", "lines_shaped", "blocks", "calls", "fold", "dce_removed",
                                                              "early_exit", "labels_inlined", "const_prop")})
            texts.append(text)
        except restructure.Unsup as e:
            why[str(e).split(":")[0].split("(")[0].strip()] += 1
        except Slow:
            why["timeout (10 s)"] += 1
        except RecursionError:
            why["recursion"] += 1
        except Exception as e:  # a bug in the spike's tool: counted, not hidden
            why["tool error: %s" % type(e).__name__] += 1
        finally:
            signal.alarm(0)
    n = len(funcs)
    print(json.dumps({"image": label, "routines": n, "restructured": ok, "declined": n - ok, "instructions_restructured": insns_ok,
                      "output_lines": lines, "declined_by_reason": dict(why.most_common()), "totals": dict(agg)}, indent=1))
    if write:
        open(write, "w").write("\n\n".join(texts))
    return texts


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--chips", default=os.environ.get("CHIPS_DIR", ""))
    ap.add_argument("--bench", default=os.environ.get("SHOJI_BENCH", ""))
    ap.add_argument("--write", default="")
    a = ap.parse_args()
    seg = o2fw.load(os.path.join(a.bench, "ip32", "prom-unpack", "segments", "firmware.bin"))
    fns = [(x, s) for x, s, n, c, g in o2fw.chips_functions(a.chips) if x < 0x81048E70]
    fetch = lambda addr: int.from_bytes(o2fw.read(seg, addr, 4), "big")
    run("O2 4.18 firmware", fetch, fns, {x: s for x, s in fns}, a.write)
    img = open(os.path.join(a.bench, "ip24", "ip24prom-5.3revB10.bin"), "rb").read()
    fl = []
    for line in open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "ip22", "prom", "functions.txt")):
        if line.startswith("#") or not line.strip():
            continue
        off, size, name = line.split()
        if name.startswith("fn_"):
            fl.append((0xBFC00000 + int(off, 16), int(size, 16)))
    fetch2 = lambda addr: int.from_bytes(img[addr - 0xBFC00000:addr - 0xBFC00000 + 4], "big")
    restructure.ARITY.clear()
    run("Indy IP24 5.3 Rev B10", fetch2, fl, {x: s for x, s in fl})


if __name__ == "__main__":
    main()
