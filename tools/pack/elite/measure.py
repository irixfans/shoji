#!/usr/bin/env python3
"""Measure the MIPS field-split transform (mipsplit.py) against plain LZMA on PROM code.

    measure.py table SPEC...         per input: plain LZMA, every full split, every partial cut, detected code runs
    measure.py pair  BE_SPEC LE_SPEC the O2 pair: what the little-endian code costs after the big-endian code, one stream

SPEC is NAME=PATH[@LO:HI[+LO:HI]][,fw][,le]: byte ranges of the file (hex or decimal), joined; `fw` takes the text
chunk of a built firmware segment (dualpack's load map); `le` marks little-endian code, which the transform sees
word-swapped. Sizes are bytes of raw LZMA1 with lc, lp and pb tried per stream, plus 3 bytes of length for each stream
and the code-run table. Nothing is written but stdout.
"""
import argparse
import concurrent.futures as cf
import lzma
import os
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import mipsplit as mp  # noqa: E402

GRID = [(lc, lp, pb) for lp in (0, 1, 2) for lc in range(5) for pb in (0, 1, 2) if lc + lp <= 4]
STREAM_HEADER = 3
POOL = None

FULL = {
    "slots": mp.Plan(),
    "one": mp.Plan(regs="one"),
    "head": mp.Plan(regs="head"),
    "head+merge-alu-lui": mp.Plan(regs="head", merge16=("lui", "alu")),
    "head+merge-all": mp.Plan(regs="head", merge16=mp.KINDS),
    "head+jump-rel": mp.Plan(regs="head", jump="rel"),
    "head+branch-abs": mp.Plan(regs="head", branch="abs"),
    "slots+split16": mp.Plan(split16=True),
}
PARTIAL = {
    "jt": (("jt",), mp.Plan()),
    "jt-rel": (("jt",), mp.Plan(jump="rel")),
    "br": (("br",), mp.Plan()),
    "br-abs": (("br",), mp.Plan(branch="abs")),
    "mem": (("mem",), mp.Plan()),
    "lui": (("lui",), mp.Plan()),
    "alu": (("alu",), mp.Plan()),
    "jt+br": (("jt", "br"), mp.Plan()),
    "jt+br+lui": (("jt", "br", "lui"), mp.Plan()),
}


def lz(args):
    data, lc, lp, pb = args
    f = [{"id": lzma.FILTER_LZMA1, "preset": 9 | lzma.PRESET_EXTREME, "lc": lc, "lp": lp, "pb": pb,
          "nice_len": 273, "dict_size": max(1 << 16, 1 << (max(len(data), 2) - 1).bit_length())}]
    return len(lzma.compress(data, format=lzma.FORMAT_RAW, filters=f))


def sizes(items):
    """{name: {(lc, lp, pb): bytes}} for each {name: bytes}, every stream at every setting, in the pool."""
    jobs = [(n, g, (bytes(d), *g)) for n, d in items.items() if d for g in GRID]
    res = list(POOL.map(lz, [a for *_, a in jobs], chunksize=1))
    out = {}
    for (n, g, _), r in zip(jobs, res):
        out.setdefault(n, {})[g] = r
    return out


class Cut:
    """One way of cutting an input: its streams, each at its best setting, and at the one setting that is best for all."""

    def __init__(self, items, extra=0):
        self.table = sizes(items)
        self.best = {n: min((s, g) for g, s in t.items()) for n, t in self.table.items()}
        self.overhead = STREAM_HEADER * len(self.table) + extra
        self.total = sum(s for s, _ in self.best.values()) + self.overhead
        g1 = min(GRID, key=lambda g: sum(t[g] for t in self.table.values()))
        self.one_setting = (g1, sum(t[g1] for t in self.table.values()) + self.overhead)

    def describe(self):
        return " ".join(f"{n}:{s}" for n, (s, _) in sorted(self.best.items()))


def load(spec):
    """(name, bytes the transform sees, bytes as stored)."""
    name, _, rest = spec.partition("=")
    path, *flags = rest.split(",")
    path, _, rng = path.partition("@")
    data = pathlib.Path(path).read_bytes()
    if "fw" in flags:
        import dualpack
        img, _, text, _ = dualpack.load_map(data)
        data = img[:text]
    if rng:
        data = b"".join(data[int(lo, 0):int(hi, 0)] for lo, hi in (r.split(":") for r in rng.split("+")))
    data = data[:len(data) // 4 * 4]
    return name, (swap32(data) if "le" in flags else data), data


def swap32(d):
    return b"".join(d[i:i + 4][::-1] for i in range(0, len(d), 4))


def full_cut(data, plan, runs=None):
    if runs is None:
        return Cut(mp.split(data, plan))
    streams, raw = mp.split_runs(data, runs, plan)
    return Cut({**streams, "raw": raw}, len(mp.run_table(runs)))


def partial_cut(data, take, plan, runs=None):
    if runs is None:
        return Cut(mp.split_partial(data, take, plan))
    return Cut(mp.split_partial_runs(data, runs, take, plan), len(mp.run_table(runs)))


def cmd_table(specs):
    for spec in specs:
        name, data, stored = load(spec)
        plain = Cut({"x": stored})
        p = plain.best["x"][0]
        print(f"{name}: raw {len(data)}, plain {p} (lc{plain.best['x'][1][0]} lp{plain.best['x'][1][1]} pb{plain.best['x'][1][2]})")
        if stored != data:
            sw = Cut({"x": data}).best["x"][0]
            print(f"  plain on the word-swapped view {sw}, the baseline below is the smaller")
            p = min(p, sw)
        report = []
        for fam, cuts in (("full", {k: lambda d, k=k: full_cut(d, FULL[k]) for k in FULL}),
                          ("partial", {k: lambda d, k=k: partial_cut(d, *PARTIAL[k]) for k in PARTIAL})):
            for k, make in cuts.items():
                c = make(data)
                report.append((c.total, fam, k, c))
                print(f"  {fam:8} {k:20} {c.total:8} {c.total / p:6.3f}  one setting {c.one_setting[1]:8} {c.one_setting[0]}  {c.describe()}")
        runs = mp.code_runs(data)
        code = 4 * sum(b - a for a, b, c in runs if c)
        best_full = min((t, k) for t, f, k, _ in report if f == "full")[1]
        c = full_cut(data, FULL[best_full], runs)
        print(f"  runs     {best_full:20} {c.total:8} {c.total / p:6.3f}  one setting {c.one_setting[1]:8}  {code} of {len(data)} bytes in "
              f"{sum(1 for *_, k in runs if k)} runs, table {len(mp.run_table(runs))}")
        if code < len(data) - 4096:
            for k, (take, plan) in PARTIAL.items():
                c = partial_cut(data, take, plan, runs)
                print(f"  runs-partial {k:16} {c.total:8} {c.total / p:6.3f}  one setting {c.one_setting[1]:8}  {c.describe()}")
        sys.stdout.flush()


def cmd_pair(be_spec, le_spec):
    _, be, _ = load(be_spec)
    _, le, le_stored = load(le_spec)
    alone = Cut({"x": be}).best["x"][0]
    le_alone = Cut({"x": le_stored}).best["x"][0]
    both = Cut({"x": be + le}).best["x"][0]
    print(f"plain: big-endian {alone}, little-endian alone {le_alone}, one stream {both}, so r = {(both - alone) / le_alone:.3f}")
    for k in ("slots", "head", "head+merge-alu-lui"):
        a, b = mp.split(be, FULL[k]), mp.split(le, FULL[k])
        be_t = Cut(a)
        one = Cut({n: a[n] + b[n] for n in a})
        le_t = Cut(b)
        print(f"  {k:20} big-endian {be_t.total}, little-endian alone {le_t.total}, one stream {one.total}, "
              f"so r = {(one.total - be_t.total) / le_t.total:.3f}; pair vs plain pair {one.total / both:.3f}")
    cmd_pair_partial(be, le, both)


def cmd_pair_partial(be, le, both):
    a, b = mp.split_partial(be, ("br",)), mp.split_partial(le, ("br",))
    be_t, le_t, one = Cut(a), Cut(b), Cut({n: a[n] + b[n] for n in a})
    print(f"  partial br           big-endian {be_t.total}, little-endian alone {le_t.total}, one stream {one.total}, "
          f"so r = {(one.total - be_t.total) / le_t.total:.3f}; pair vs plain pair {one.total / both:.3f}")


def main():
    global POOL
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("cmd", choices=("table", "pair"))
    ap.add_argument("specs", nargs="+")
    ap.add_argument("-j", type=int, default=min(32, os.cpu_count() or 1))
    a = ap.parse_args()
    with cf.ProcessPoolExecutor(a.j) as POOL:
        if a.cmd == "table":
            cmd_table(a.specs)
        else:
            cmd_pair(*a.specs)


if __name__ == "__main__":
    main()
