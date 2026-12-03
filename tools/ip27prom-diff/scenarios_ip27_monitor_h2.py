"""Seeded scenarios for five monitor routines of the CPU PROM: the network programming command (0x24224), the cached-window address line (0x31084),
the mapped-window address lines (0x31164), the argument stack push (0x324c0) and the tagged word push (0x32504). Every callee is a stub."""
import struct

from fuzz import FZ, fuzz
from harness import M64
from scenarios import GP
from scenarios_nw06 import seq

P = "printf"
FLASH = 0xC00000001FC00000
BLK = FZ + 0x1000
ARGS = FZ + 0x4000


def be(v, n=8):
    return (v & ((1 << (8 * n)) - 1)).to_bytes(n, "big")


def slots(*pairs):
    """Patches for gp-table slots (offset, value), which live in the flash image."""
    return [(GP + off - FLASH, be(v)) for off, v in pairs]


# 0x24224: each early exit, then the full run with records the walks print or skip, and each failure after the tables are built
def net_init(count, kinds, halves):
    def init(r, a):
        w = [(BLK + 8, be(count, 4))]
        for i in range(1, 8):
            w += [(BLK + i * 512 + 0x220, bytes([kinds[i % len(kinds)]])), (BLK + i * 512 + 0x222, be(halves[i % len(halves)], 2))]
        return w
    return init


def net_stubs(link=1, pending=0, node=3, found=0, dedef=0, tables=0, dist=0, setid=(0,)):
    return {0x32CBC: seq(1, [0x8001, 0x123456789ABC]), 0x2DF18: seq(0, [link]), 0x24128: (2, "a"), 0x2F204: seq(2, [pending]), 0x5AC1C: seq(0, [node]),
            0x47174: seq(1, [found]), 0x4DEF0: seq(2, [dedef]), 0x4DD10: seq(1, [tables]), 0x4D8A8: seq(0, [dist]), 0x569CC: P, 0x57844: P,
            0x240B8: seq(2, list(setid)), 0x24008: (1, "a")}


def net(name, flag, count=4, kinds=(1, 0, 1), halves=(0x8002, 5, 0x7FFF, 0xFFFF), **kw):
    fuzz("ip27_monitor_h2.fn_24224.program_network_command." + name, 0x24224, 1, lambda r, f=flag: (ARGS, f), net_stubs(**kw), ret_bits=0, init=net_init(count, kinds, halves), patch=lambda r, a: slots((-30584, BLK)),
         note="a flag pops a node and a path and programs it; else the link, pending entry, discovery, NASID and table steps stop at the first failure")


net("flag_link_up", 1)
net("link_down", 0, link=0)
net("pending_entry", 0, pending=1)
net("discovery_fails", 0, found=-1 & M64)
net("nasids_fail", 0, dedef=-5 & M64)
net("no_other_nodes", 0, count=1)
net("tables_fail", 0, tables=-1 & M64)
net("distribution_fails", 0, dist=-2 & M64)
net("all_ok", 0, count=6)
net("all_ok_no_type_one", 0, count=5, kinds=(0, 2, 3))
net("set_id_fails_first", 0, count=5, setid=(-3 & M64,))
net("set_id_fails_later", 0, count=7, kinds=(1,), setid=(0, 0, -9 & M64))

# 0x31084: the cached and uncached text, both names for the count variable, node bits above the low byte and a slot id above a nibble
for cached, flagval in ((0, 0), (0, 1), (1, 0), (1, 5), (7, 1), (7, 0)):
    fuzz("ip27_monitor_h2.fn_31084.describe_cached_address.c%d_f%d" % (cached, flagval), 0x31084, 1,
         lambda r, c=cached: (r.getrandbits(64) | (r.choice((0, 0x5A, 0x1FF)) << 32), c, r.getrandbits(64)),
         {0x30AB8: (3, "a"), 0x5485C: (1, "a"), 0x58B60: (5, "z"), 0x55590: (1, "a"), 0x57844: P}, ret_bits=0,
         patch=lambda r, a: slots((-30880, FZ + 0x100)), init=lambda r, a, fv=flagval: [(FZ + 0x100, be(fv, 4))],
         note="the window's text, the variable name the global picks, the node from bits 39:32, the slot id's low nibble")

# 0x31164: ranges laid out in order and overlapping, with the address on and either side of each edge
BOUNDS = (0x1000, 0x2000, 0x3000, 0x4000)
SETS = {"ordered": BOUNDS, "overlap": (0x2000, 0x4000, 0x1000, 0x3000), "reversed_first": (0x2000, 0x1000, 0x3000, 0x4000), "reversed_second": (0x1000, 0x2000, 0x4000, 0x3000),
        "equal_first": (0x1000, 0x1000, 0x3000, 0x4000), "high": (1 << 63, (1 << 63) + 0x1000, 0x3000, 0x4000)}
for sname, bs in SETS.items():
    edges = sorted({e + d for e in bs for d in (-1, 0, 1)} | {0, M64})
    for k, addr in enumerate(edges):
        if k % 4 and sname != "ordered" or k % 2 and sname == "ordered":
            continue
        fuzz("ip27_monitor_h2.fn_31164.describe_baseio_address.%s_%d" % (sname, k), 0x31164, 1, lambda r, a=addr: (a & M64, r.getrandbits(64)),
             {0x30AB8: (3, "a"), 0x57844: P}, ret_bits=0,
             patch=lambda r, a, b=bs: slots((-30296, b[0]), (-30288, b[1]), (-30272, b[2]), (-30264, b[3]), (-30280, r.getrandbits(64)), (-30256, r.getrandbits(64))),
             note="the first range prints two lines, the second one, else the unknown text; the offset is the address plus the slot's word, low 32 bits")

# 0x324c0: the count below, at and above the limit, and a negative one
for count in (0, 1, 14, 15, 16, 17, 0x7FFFFFFF, 0xFFFFFFFF, 0xFFFFFFFD):
    fuzz("ip27_monitor_h2.fn_324c0.push_word.%x" % count, 0x324C0, 1, lambda r: (ARGS, r.getrandbits(64)), {0x57844: P}, ret_bits=64,
         init=lambda r, a, c=count: [(ARGS + 1200, be(c, 4))], out=[(ARGS + 1000, 0x100)],
         note="a count below 16 stores the word and counts it; otherwise only a line, and the answer is the slot or the print's")

# 0x32504: the -1 tag takes the low 32 bits sign-extended; others put the tag in the top byte of the low 56 bits
for tag, v in ((M64, 0x7FFFFFFF), (M64, 0x80000000), (M64, 0x1234567890ABCDEF), (0, 0x1234567890ABCDEF), (0xFF, 0xFF00000000000001), (0x1FF, 0x80000000), (M64 - 1, 5)):
    fuzz("ip27_monitor_h2.fn_32504.push_tagged_word_command.%x_%x" % (tag, v), 0x32504, 1, lambda r, t=tag: (ARGS, t),
         {0x32CBC: seq(1, [v]), 0x324C0: (2, "a")}, ret_bits=64, note="the popped word is pushed sign-extended for -1, else under the tag's low byte")
