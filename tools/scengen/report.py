"""Replay the committed scenario files on SGI's bytes and report what they cover and what still needs a person."""
import collections
import glob
import json
import os

import gen

BUCKETS = ((100, "100%"), (90, "90-99%"), (75, "75-89%"), (50, "50-74%"), (0, "under 50%"))


def bucket(p):
    for lo, name in BUCKETS:
        if p >= lo:
            return name


def classify(r):
    """Why a routine's development set falls short of full branch coverage, or that it does not."""
    d = r["dev"]
    if d["n"] == 0:
        return "no clean input"
    if d["branches"] >= r["total_branches"] and d["insns"] >= r["total_insns"]:
        return "full"
    if d["branches"] >= r["total_branches"]:
        return "all branches, some dead code"
    if r["indirect"]:
        return "indirect call or jump"
    if r["has_mmio"]:
        return "device protocol"
    if r["has_calls"] or r["calls_static"]:
        return "callee behaviour"
    return "path not found"


def main(a):
    paths = sorted(glob.glob(os.path.join(a.data, "*", "*.json")))
    if not paths:
        print("no scenario files under", a.data)
        return 1
    rows = gen.replay(paths, a.bench, a.chips, a.jobs)
    print("%d routines, %d development and %d held-out scenarios" % (len(rows), sum(r["dev"]["n"] for r in rows), sum(r["held"]["n"] for r in rows)))
    bad = [(r["fn"], s, r[s]["bad"]) for r in rows for s in ("dev", "held") if r[s]["bad"]]
    print("replay on SGI's bytes: %d scenarios differ from their recorded outcome%s" % (sum(len(b) for *_, b in bad), "" if not bad else " (not deterministic)"))
    for fn, s, b in bad[:10]:
        print("  %08x %s %s" % (fn, s, b[:5]))
    for key, label, total in (("insns", "instruction coverage", "total_insns"), ("branches", "branch-outcome coverage", "total_branches")):
        for s in ("dev", "held"):
            c = collections.Counter()
            for r in rows:
                if not r["dev"]["n"]:
                    c["no scenario"] += 1
                else:
                    p = 100.0 * r[s][key] / r[total] if r[total] else 100.0
                    c[bucket(p)] += 1
            print("%s, %s set: %s" % (label, s, ", ".join("%s %d" % (name, c[name]) for _, name in BUCKETS if c[name]) + (", no scenario %d" % c["no scenario"] if c["no scenario"] else "")))
    cls = collections.Counter(classify(r) for r in rows)
    print("development set by outcome:")
    for k, v in cls.most_common():
        print("  %-30s %4d" % (k, v))
    tot_i, tot_b = sum(r["total_insns"] for r in rows), sum(r["total_branches"] for r in rows)
    print("overall: %d of %d instructions, %d of %d branch outcomes (development set)" % (sum(r["dev"]["insns"] for r in rows), tot_i, sum(r["dev"]["branches"] for r in rows), tot_b))
    print("overall: %d of %d instructions, %d of %d branch outcomes (held-out set)" % (sum(r["held"]["insns"] for r in rows), tot_i, sum(r["held"]["branches"] for r in rows), tot_b))
    print("device routines: %d; routines that call: %d; with an indirect call or jump: %d" % (sum(r["has_mmio"] for r in rows), sum(bool(r["has_calls"]) for r in rows), sum(bool(r["indirect"]) for r in rows)))
    if a.json:
        with open(a.json, "w") as f:
            json.dump([{**{k: v for k, v in r.items()}, "class": classify(r)} for r in rows], f, indent=0, sort_keys=True)
    return 1 if bad else 0
