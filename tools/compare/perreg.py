#!/usr/bin/env python3
"""Compare two captures register by register, for a machine whose two processors interleave differently run to run.

    perreg.py A B [--values]

For each (device, physical address, direction, width) the ordered list of values written (and, with --values, read) is kept with
repeats folded; a `rep` record contributes its last pass. A register's list in A must equal its list in B. This is far weaker than
`promtrace.py diff`: it cannot see an order between registers or between processors. The Origin 300's stock captures need it
because they differ in that order (docs/notebooks/prom.md). Reads of the real-time counter never count.
"""
import collections
import json
import sys

TIMER = {0x20001030100}


def streams(path, values):
    out = collections.defaultdict(list)
    with open(path) as f:
        next(f)
        for line in f:
            d = json.loads(line)
            k = d.get("k")
            if k == "end":
                break
            for r in d["last"] if k == "rep" else [d] if k == "io" else []:
                pa = int(r["pa"], 16)
                key = (r.get("dev", ""), pa, r["d"], r["w"])
                v = r["v"] if (r["d"] == "w" or values) and pa not in TIMER else None
                if not out[key] or out[key][-1] != v:
                    out[key].append(v)
    return out


def compare(a, b, values=False):
    """(registers, same, differing keys with both lists)."""
    sa, sb = streams(a, values), streams(b, values)
    keys = sorted(set(sa) | set(sb))
    bad = [(k, sa.get(k, []), sb.get(k, [])) for k in keys if sa.get(k) != sb.get(k)]
    return len(keys), len(keys) - len(bad), bad


def main(argv):
    n, same, bad = compare(argv[1], argv[2], "--values" in argv)
    for k, x, y in bad[:12]:
        print("differs", k[0][:24], hex(k[1]), k[2], k[3], "lens", len(x), len(y), "first", x[:3], y[:3])
    print("registers", n, "same", same, "differ", len(bad))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
