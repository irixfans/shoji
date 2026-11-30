"""Seeded random scenarios for package nw01: the record dump (0x65dc, 0x6124, 0x6aa0, 0x6e3c, 0x80e4, 0x845c).

Every callee is stubbed. The printer 0x8c5c and 0x581b4 log their level and format text and only as many arguments as the format uses."""
import random

from fuzz import fuzz
from harness import M64
from scenarios import NODE_RAM, printf_view

PRINT = ("view", 8, lambda m, a: (a[0],) + printf_view(m, a[1:]))
REC, CFG = NODE_RAM + 0x1000, NODE_RAM + 0x800


def word(rng):
    """Zero, a flag-sized value, or anything: the bit loops and the zero tests all get run."""
    return rng.choice((0, 0, 1, 0x20, 0x8000_0000, rng.getrandbits(8), rng.getrandbits(32), rng.getrandbits(32) | 0x8000_0000))


def fill(base, n, rng, pick=word):
    return [(base + 4 * i, pick(rng).to_bytes(4, "big")) for i in range(n)]


def record(rng, a):
    return fill(REC, 0x80, rng) + fill(CFG, 8, rng)


fuzz("nw01.fn_065dc.call_6598_of_4010", 0x65DC, 4, lambda r: (), {0x4010: (0, "a"), 0x6598: (1, "a")}, noise=True, ret_bits=64,
     note="the second call gets the first's result and its answer comes back")


def resolve(rng):
    seed = rng.getrandbits(32)

    def run(m, args):
        r = random.Random(seed)      # the same answer on SGI's run and the rebuild's
        m.model.write(args[1], r.choice((0, r.getrandbits(64))).to_bytes(8, "big"))
        return r.choice((0, 0, r.getrandbits(32)))
    return run


fuzz("nw01.fn_06124.report_address", 0x6124, 24,
     lambda r: (r.choice((0xFFFFFFFFBFC00000, 0xFFFFFFFFBFC12345, 0xFFFFFFFFBFCFFFFF, 0xFFFFFFFFBFD00000, 0xFFFFFFFFBFBFFFFF, r.getrandbits(64))), r.randrange(1, 60)),
     {0x169D4: ("callrng", 2, resolve), 0x581B4: PRINT}, noise=True, ret_bits=64,
     note="inside, either side of and far from the boot window; the lookup finding nothing, an empty word and a nonzero one")

fuzz("nw01.fn_080e4.dump_record", 0x80E4, 12, lambda r: (REC, CFG, r.getrandbits(64)),
     {0x8C5C: PRINT, 0x7D6C: (1, "z"), 0x75D0: (1, "z"), 0x70A4: (3, "z"), 0x6E3C: (1, "z")}, init=record, ret_bits=0, noise=True,
     note="the config bit that moves the parts by 392 bytes set and clear")

for k in range(16):
    fuzz("nw01.fn_06e3c.dump_mask.%d" % k, 0x6E3C, 4, lambda r: (REC,), {0x8C5C: PRINT},
         init=lambda r, a: [(REC + 8, r.choice((r.getrandbits(64), r.getrandbits(64) | 0x8000000000000004, 0x8000000000000005)).to_bytes(8, "big")),
                            (REC + 16, r.choice((0, r.getrandbits(64), r.getrandbits(40), 0x3eff000000 | r.getrandbits(14) << 24, r.getrandbits(8) << 24)).to_bytes(8, "big"))],
         ret_bits=0, noise=True, note="the flag header, the three byte fields, and the names of bits 24 to 37 quiet and loud")

fuzz("nw01.fn_06aa0.dump_part", 0x6AA0, 32, lambda r: (REC, CFG), {0x8C5C: PRINT}, init=record, ret_bits=0, noise=True,
     note="both part positions, slots with and without bit 5, flags that are only the low bits and flags that are not, and the +12 bit 9 tail")


def entries(rng, a):
    n = rng.randrange(0, 7)
    ws = [(REC + 14, rng.getrandbits(16).to_bytes(2, "big")), (REC + 23, bytes([n]))]
    for i in range(n):
        e = 0x2000 + 0x40 * i
        ws += [(REC + 36 + 4 * i, e.to_bytes(4, "big")), (NODE_RAM + e, bytes([rng.choice((4, 4, 3, 0))])),
               (NODE_RAM + e + 48, (0x3000 + 0x20 * i).to_bytes(4, "big"))]
    return ws


fuzz("nw01.fn_0845c.dump_entries", 0x845C, 24, lambda r: (REC, r.getrandbits(32)), {0x8C5C: PRINT, 0x6AA0: (2, "z")}, init=entries, ret_bits=0, noise=True,
     note="no entries, entries the loop passes over and entries it dumps")


def words_817c(rng, a):
    return fill(REC + 8, 1, rng, lambda r: r.getrandbits(32)) + fill(REC + 32, 1, rng, lambda r: r.getrandbits(32)) + fill(CFG, 8, rng)


fuzz("nw01.fn_0817c.dump_word", 0x817C, 32, lambda r: (REC, r.getrandbits(16), CFG), {0x8C5C: PRINT}, init=words_817c, ret_bits=0, noise=True,
     note="the word at +8 and at +32, each of the four top-bit pairs, and bit names of the field; the default case is unreachable")
