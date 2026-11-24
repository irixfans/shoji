#!/usr/bin/env python3
"""Run the IP27 PROM differential scenarios: SGI's function against the rebuild's on the same inputs.

    run.py PAYLOAD ELF [--only TEXT] [-v] [--mutate]

PAYLOAD is promkit's segments/ip27prom.bin and ELF the rebuild (origint/prom/build.sh). Prints one line per
scenario: pass, identical (the rebuild's bytes equal SGI's), documented (a declared divergence still happens),
skip (the ELF does not rebuild that function), or DIVERGE with the first differences. Exits 1 on any
divergence, stale documentation or unreached path. Needs unicorn (the toolchain image).
"""
import argparse
import os
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import harness as H  # noqa: E402
import scenarios  # noqa: E402

FUNCTIONS = os.path.join(HERE, "..", "..", "origint", "prom", "functions.txt")


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("payload")
    ap.add_argument("elf")
    ap.add_argument("--only", default="")
    ap.add_argument("-v", "--verbose", action="store_true", help="print each scenario's note and event counts")
    ap.add_argument("--events", action="store_true", help="print the stock run's event log for each scenario")
    ap.add_argument("--mutate", action="store_true", help="also change each immediate of each rebuilt function in turn and count the catches")
    a = ap.parse_args(argv)
    with tempfile.TemporaryDirectory(prefix="ip27prom-diff-") as d:
        s = H.Session(a.payload, a.elf, FUNCTIONS, os.path.join(d, "hybrid.bin"))
        bad = 0
        for scn in scenarios.ALL:
            if a.only not in scn.name:
                continue
            o = s.check(scn)
            print("%-9s %s" % (o.status.upper() if o.status in ("diverge", "stale", "unreached") else o.status, scn.name))
            if a.verbose and scn.note:
                print("          %s" % scn.note)
            if a.verbose and o.stock and o.ours:
                print("          %d events, %d instructions stock / %d rebuilt" % (len(o.stock.events), o.stock.insns, o.ours.insns))
            if a.events and o.stock:
                for i, e in enumerate(o.stock.events):
                    print("          %4d %s" % (i, H.fmt(e)))
            for line in o.detail:
                print("          " + line)
            bad += o.status in ("diverge", "stale", "unreached")
            if a.mutate and o.status in ("pass", "documented"):
                ms = s.mutations(scn)
                print("          mutations caught: %d of %d" % (sum(m.status in ("diverge", "documented") for m in ms), len(ms)))
        return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
