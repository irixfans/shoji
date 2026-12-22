#!/usr/bin/env python3
"""Run the PROM differential scenarios: SGI's function against the rebuild's on the same inputs.

    run.py [--machine ip27|ip30|ip35|ip24|ip22|ip32|ip32fw|io6] PAYLOAD ELF [--only TEXT] [-v] [--mutate] [--cover] [--report] [--free]

An ELF of either byte order is accepted: a little-endian one runs on a little-endian CPU against SGI's big-endian code and is
compared by byte address (harness.py).

PAYLOAD is promkit's segments/ip27prom.bin (or ip35prom.bin, the Octane's image.bin, the Indy's or, for ip22, the Indigo2's 512 KiB image or, for io6, the base I/O
monitor's ELF that tools/pack/baseio.py extracts) and ELF the rebuild
(ip27/prom/build.sh, ip30/prom/build.sh, ip35/prom/build.sh, ip22/prom/build.sh or ip27/baseio/build.sh). Prints one line per
scenario: pass, identical (the rebuild's bytes equal SGI's), documented (a declared divergence still happens),
skip (the ELF does not rebuild that function), or DIVERGE with the first differences. Exits 1 on any
divergence, stale documentation or unreached path. Needs unicorn (the toolchain image).
"""
import argparse
import os
import sys
import tempfile
import types

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import harness as H  # noqa: E402

FUNCTIONS = {"ip27": os.path.join(HERE, "..", "..", "ip27", "prom", "functions.txt"),
             "ip30": os.path.join(HERE, "..", "..", "ip30", "prom", "functions.txt"),
             "ip35": os.path.join(HERE, "..", "..", "ip35", "prom", "functions.txt"),
             "ip24": os.path.join(HERE, "..", "..", "ip22", "prom", "functions.txt"),
             "ip22": os.path.join(HERE, "..", "..", "ip22", "prom", "functions-reve.txt"),
             "ip32": os.path.join(HERE, "..", "..", "ip32", "prom", "functions.txt"),
             "ip32fw": os.path.join(HERE, "..", "..", "ip32", "prom", "firmware-functions.txt"),
             "io6": os.path.join(HERE, "..", "..", "ip27", "baseio", "functions.txt")}


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--machine", default="ip27", choices=sorted(FUNCTIONS))
    ap.add_argument("payload")
    ap.add_argument("elf")
    ap.add_argument("--only", default="", help="run the scenarios whose name contains TEXT, or starts with TEXT after a leading ^")
    ap.add_argument("-v", "--verbose", action="store_true", help="print each scenario's note and event counts")
    ap.add_argument("--events", action="store_true", help="print the stock run's event log for each scenario")
    ap.add_argument("--mutate", action="store_true", help="also change each immediate of each rebuilt function in turn and count the catches")
    ap.add_argument("--report", action="store_true", help="also print, per rebuilt function, how many of its changed immediates some scenario noticed")
    ap.add_argument("--free", action="store_true", help="ELF is a free link (build.sh --layout free): run the scenarios on freelink.py's image of it, with our code where the link put it")
    ap.add_argument("--known", help="FILE of scenario names (one per line, # comments) that still diverge: they report as known and do not fail the run, and one that no longer diverges fails it, so the list only shrinks")
    ap.add_argument("--generated", nargs="?", const="", metavar="DIR", help="ip32fw: run tools/scengen's generated scenarios (`scengen expand o2` writes them, or DIR of scenario files) in place of the hand-written ones, "
                    "for every routine of the firmware; SGI's side only is meaningful for a routine the rebuild keeps as SGI's bytes")
    ap.add_argument("--held-out", action="store_true", help="with --generated: the held-out set, which is for the final accept only, instead of the development set")
    ap.add_argument("--cover", action="store_true", help="also list the instructions of each function that no scenario's stock run reaches")
    a = ap.parse_args(argv)
    wanted = (lambda n: n.startswith(a.only[1:])) if a.only.startswith("^") else (lambda n: a.only in n)
    H.use_profile(a.machine)
    # The scenario modules register themselves on import, so the machine's own are imported after the profile is set.
    scenarios = __import__({"ip27": "scenarios", "ip30": "scenarios_ip30", "ip35": "scenarios_ip35", "ip24": "scenarios_ip24", "ip22": "scenarios_ip22", "ip32": "scenarios_ip32", "ip32fw": "scenarios_ip32fw", "io6": "scenarios_io6"}[a.machine])
    with tempfile.TemporaryDirectory(prefix="promdiff-") as d:
        functions = FUNCTIONS[a.machine]
        if a.generated is not None:
            if a.machine != "ip32fw":
                ap.error("--generated is for --machine ip32fw")
            import generated
            functions = os.path.join(d, "functions.txt")
            generated.write_functions(functions)
            scenarios = types.SimpleNamespace(ALL=generated.scenarios(a.generated or generated.DATA, ("held",) if a.held_out else ("dev",)))
        s = H.Session(a.payload, a.elf, functions, os.path.join(d, "hybrid.bin"), a.free)
        if s.little:
            print("little-endian ELF: the rebuild runs on a little-endian CPU, compared with SGI's big-endian run by byte address")
        bad = 0
        known = H.read_known(a.known) if a.known else set()
        folded = [0, 0]
        todo = [scn for scn in scenarios.ALL if wanted(scn.name)]
        # the scenarios are independent: over worker processes (IP27PROM_JOBS) unless the traces themselves are asked for
        outcomes = (s.check(scn) for scn in todo) if a.verbose or a.events or a.mutate else H.check_all(s, todo)
        for scn, o in zip(todo, outcomes):
            label, fails = H.known_outcome(o.status, scn.name, known)
            print("%-9s %s" % (label, scn.name))
            if a.verbose and scn.note:
                print("          %s" % scn.note)
            if a.verbose and o.stock and o.ours:
                print("          %d events, %d instructions stock / %d rebuilt; stack-frame stores folded %d / %d"
                      % (len(o.stock.events), o.stock.insns, o.ours.insns, o.stock.folded, o.ours.folded))
            if a.events and o.stock:
                for i, e in enumerate(o.stock.events):
                    print("          %4d %s" % (i, H.fmt(e)))
            for line in o.detail:
                print("          " + line)
            bad += fails
            if o.stock and o.ours:
                folded[0] += o.stock.folded
                folded[1] += o.ours.folded
            if a.mutate and o.status in ("pass", "documented"):
                ms = s.mutations(scn)
                print("          mutations caught: %d of %d" % (sum(m.status in ("diverge", "documented") for m in ms), len(ms)))
        if known:
            print("known: %d scenarios still diverge as listed" % sum(1 for scn in todo if scn.name in known))
        print("stack-frame class: %d stock and %d rebuilt stores folded, not compared" % tuple(folded))
        if a.report:
            for f, (tried, caught) in sorted(s.mutation_report([x for x in scenarios.ALL if wanted(x.name)]).items()):
                print("mutated   fn_%05x: %d of %d immediates noticed" % (f, caught, tried))
        if a.cover:
            for f, miss in sorted(s.unreached([x for x in scenarios.ALL if wanted(x.name)]).items()):
                print("cover     fn_%05x: %d of %d words not reached%s" % (f, len(miss), s.sizes[f] // 4, ": " + " ".join("%05x" % m for m in miss) if miss else ""))
        return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
