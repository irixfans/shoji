"""Record SGI's CPU and cache initialiser (the family dispatch at 0x810040c0 and the routines it calls) for
every CPU family and several Config values. Prints the text the host test cpu_families_stock.txt holds:

    tools/re-run --workspace DIR python3 rec/cpu_families_stock.py > cpu_families_stock.txt

Each case is `case NAME prid=.. config=..` then the requests in order, then `end`. Lines: `R n v` an mfc0 of CP0
register n, `W name v` a word store to a cache variable (`Tn` is slot n of the routine table, its value the
routine's name), `CALL` a stubbed print or assertion, and `~`-prefixed lines the requests inside an assembly
helper (the tag clears and the secondary-cache size probe), which the Rust runs as assembly.
"""
import hashlib
import sys

sys.path.insert(0, "/work/rec")
from cpu_unicorn import STOCK_ROUTINES, STOCK_TABLE, STOCK_WORDS, Machine, line, load_flat

DISPATCH = 0x810040C0
PRINTF, ASSERT = 0x810442DC, 0x81003F5C
REGIONS = [(0x81005B98, 0x81005C88), (0x81006B7C, 0x81006C50)]

R10K_CASES = [
    ("r10000-1m", 0x0930, 0x6C010000), ("r10000-512k-l128", 0x0930, 0x6C002000), ("r10000-16m", 0x0930, 0x6C050000),
    ("r10000-4k-l128", 0x0930, 0x00002000 | 0x00030000), ("r12000-2m", 0x0E23, 0x4A020000),
]


def cfg5k(ic, dc, ib, db, sc_absent, ss):
    return ic << 9 | dc << 6 | ib << 5 | db << 4 | sc_absent << 17 | ss << 20


R5K_CASES = [
    ("r5000-no-scache", 0x2310, cfg5k(3, 3, 1, 1, 1, 0)),
    ("r5000-512k", 0x2310, cfg5k(3, 3, 1, 1, 0, 0)),
    ("r5000-1m-line16", 0x2310, cfg5k(3, 3, 0, 0, 0, 1)),
    ("r5000-2m", 0x2310, cfg5k(3, 3, 1, 1, 0, 2)),
    ("r5000-ss-reserved", 0x2310, cfg5k(3, 3, 1, 1, 0, 3)),
    ("r5000-small-l", 0x2310, cfg5k(0, 1, 0, 1, 1, 0)),
    ("r5000-stray-bits", 0x2310, 0xFFFFFFFF),
    # The Config the loader writes (read from the stock request trace on QEMU's R5000 offering, 1 MB secondary cache).
    ("r5000-qemu-offering-1m", 0x2321, 0x3551E6F3),
    ("rm5200-1m", 0x2810, cfg5k(3, 3, 1, 1, 0, 1)),
    ("rm5271-2m", 0x2830, cfg5k(3, 3, 1, 1, 0, 2)),
    ("rm5271-no-scache", 0x2830, cfg5k(3, 3, 1, 1, 1, 0)),
]
R46_CASES = [
    ("r4600", 0x2020, cfg5k(2, 2, 1, 1, 1, 0)), ("r4700", 0x2120, cfg5k(3, 3, 1, 1, 1, 0)),
    ("r4700-l16", 0x2120, cfg5k(3, 3, 0, 0, 1, 0)), ("r46xx-0x22", 0x2220, cfg5k(1, 2, 1, 0, 0, 2)),
    ("r4600-stray-bits", 0x2020, 0xFFFFFFFF),
]
R4X_CASES = [("r4400-%s" % n, 0x0450, cfg5k(3, 3, 1, 1, 0, 0) | sb << 22, s)
             for n, sb, s in (("512k-sb0", 0, 0x80000), ("1m-sb1", 1, 0x100000), ("2m-sb2", 2, 0x200000),
                              ("4m-sb3", 3, 0x400000))]
R4X_CASES += [("r4400-no-scache", 0x0450, cfg5k(3, 3, 1, 1, 1, 0), 0), ("r4000-l16", 0x0430, cfg5k(2, 2, 0, 0, 1, 0), 0),
              ("r4400-stray-bits", 0x0450, 0xFFFFFFFF, 0)]
RM7K_CASES = [
    ("rm7000-onchip-and-2m", 0x2720, cfg5k(3, 3, 1, 1, 0, 2)),
    ("rm7000-onchip-only", 0x2720, cfg5k(3, 3, 1, 1, 1, 0)),
    ("rm7000-no-onchip", 0x2720, cfg5k(3, 3, 1, 1, 1, 0) | 0x80000000),
    ("rm7000-no-onchip-1m", 0x2720, cfg5k(3, 3, 1, 1, 0, 1) | 0x80000000),
    ("rm7000-tertiary-reserved", 0x2720, cfg5k(3, 3, 1, 1, 0, 3)),
    ("rm7000-stray-bits", 0x2720, 0xFFFFFFFF),
]
OTHER_CASES = [("unsupported-0x0b", 0x0B00, 0x240), ("unsupported-0x28-zero-impl", 0x0000, 0), ("unsupported-0x24", 0x2400, 0)]


def summary(inner):
    """A run of requests inside an assembly helper: all of them when few, else a count and a hash."""
    text = [line(e) for e in inner]
    reads = [e[2] for e in inner if e[0] == "R"]
    out = "~ n=%d sha1=%s last_read=%s" % (len(text), hashlib.sha1("\n".join(text).encode()).hexdigest()[:12],
                                          "%#x" % reads[-1] if reads else "-")
    return out + ("\n" + "\n".join(text) if len(text) <= 40 else "")


def run(name, prid, config, sc_size=0):
    image = load_flat("/work/rec/fw418.flat")
    m = Machine(image, 0x81000000, STOCK_WORDS, STOCK_TABLE, STOCK_ROUTINES, REGIONS,
                stubs={PRINTF: ("printf", 2), ASSERT: ("assert", 3)})
    m.cp0 = {15: prid, 16: config}
    m.sc_size = sc_size
    m.call(DISPATCH)
    print("case %s prid=%#x config=%#x%s" % (name, prid, config, " sc_size=%#x" % sc_size if sc_size else ""))
    inner = []
    for e in m.ev + [("END",)]:
        if len(e) > 3 and e[0] != "W" and e[-1] == 1 or e[0] == "S" and e[1] == 1:
            inner.append(e)
            continue
        if inner:
            print(summary(inner))
            inner = []
        if e[0] != "END":
            print(line(e))
    print("end")


def main():
    for n, p, c in R10K_CASES + R5K_CASES + R46_CASES:
        run(n, p, c)
    for n, p, c, s in R4X_CASES:
        run(n, p, c, s)
    for n, p, c in RM7K_CASES + OTHER_CASES:
        run(n, p, c)


if __name__ == "__main__":
    main()
