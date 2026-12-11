"""Package ip35-error_report-r8 of the IP35 PROM rebuild: three more error report routines in ip35/prom/src/error_report.rs
(0x970c, 0xbc68, 0x119cc).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. Every
callee is a stub. The printer's argument registers past a text's conversions hold stale values in SGI's code, so the view
logs only the arguments a text takes.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, word
from scenarios_ip35_error_report_r7 import CFG, E_BASE, E_RAM, N_BASE, N_RAM, REC, REC_N, entries, shrink

TEXTS = 0xC000_0000_1FC7_EFA8
PRINT = 0xAC34
rnd = random.Random(0x970C)


def r64():
    return rnd.getrandbits(64)


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def taking(table):
    return lambda m, a: tuple(a[:table[a[1] - TEXTS]])


# ---- 0x970c: the status bits, two spool entries with their spools, and two trailing words
HUB = 0x9200_0000_0180_0000
WIN = 0x9600_0000_0000_0000
REGS = BUF + 0x1000
SPOOL_RAM = RAM + [(WIN, WIN + 0x10000), (WIN + (1 << 33), WIN + (1 << 33) + 0x10000)]
# the number of values each text takes, plus the level and the text itself
PRINT_TAKES = {12016: 4, 11808: 3, 12064: 5, 12120: 3, 12152: 3, 12184: 3, 12224: 3, 12264: 5, 12304: 4, 12352: 2, 12392: 2,
               12440: 5, 12496: 3, 12528: 3, 12568: 3, 12608: 2, 12640: 3, 12672: 3, 12704: 3, 12736: 5, 12768: 3, 12824: 3,
               12864: 4, 12920: 2, 12960: 2, 13000: 3, 13032: 3, 13056: 2, 13088: 4}
SPOOL_ENTRIES = [0x1000 | 0x20, 0x4, 0x3 | (1 << 31), 0x0, 0x0 | (1 << 31), 0x4 | (7 << 3), 0x5, 0x0 | (1 << 12), 0x7, 0x4]


def spool(base, words):
    return [(base + 8 * i, dword(w)) for i, w in enumerate(words)]


def error_case(label, which, node, status, w, d, tail, limits=(0, 0), writes=(0x40, 0x40), words=SPOOL_ENTRIES, base=0x2000):
    """`w` and `d` are the two entry words and their detail words, `limits` the spool size registers of the two entries
    (0: no region, n: 4096 << (n - 1) bytes) and `writes` where each spool's write pointer stands in its region."""
    win = WIN + (node << 33)
    hub = HUB + (node << 33)
    init = [(REGS + 16, dword(status)), (REGS + 40, dword(w[0])), (REGS + 48, dword(w[1])), (REGS + 56, dword(d[0])),
            (REGS + 64, dword(d[1])), (REGS + 72, dword(tail[0])), (REGS + 80, dword(tail[1]))]
    init += spool(win + base, words) + spool(win + base + 0x400, words[::-1])
    off = 0x200418 if which else 0x418
    dev = {hub + (0x200428 if which else 0x428): limits[0]}
    dev[hub + off] = base + writes[0]
    dev[hub + off + 8] = base + writes[1]
    ram = SPOOL_RAM
    return add(Scenario(name="error_report.report_error_status.%s" % label, function=0x970C, args=(REGS, node, which), ram=ram, ret_bits=0,
                        init=init, dev=dev,
                        stubs={PRINT: Stub(ret=0, args=8, view=taking(PRINT_TAKES)), 0x7754: Stub(ret=0, args=2, view=lambda m, a: a),
                               0x7968: Stub(ret=lambda m, a: (a[0] >> 7) & 1, args=1, view=lambda m, a: a)},
                        note="the status bit names, each valid spool entry's fields, the spool walk and the trailing words"))


QUIET = (0, 0)
error_case("quiet", 0, 0, 0, QUIET, QUIET, QUIET)
error_case("status_bits", 1, 0, (1 << 35) - 1, QUIET, QUIET, QUIET)
error_case("status_high", 0, 0, 0x7_FFFF_FFFF | (0x55 << 40), QUIET, QUIET, QUIET)
# entry words: a code, a size field, the field at bit 3, the field at bit 6, a command with bit 7 set or clear, and bit 62
ENTRY_A = (1 << 63) | (0x1234 << 25) | (0x85 << 17) | (0x2A5 << 6) | (5 << 3) | 3
ENTRY_B = (1 << 63) | (1 << 62) | (0x0F << 25) | (0x12 << 17) | 6
ENTRY_C = (1 << 63) | (0x5 << 25)           # code 0: the bank check decides whether it is described
ENTRY_D = (1 << 63) | (0x5 << 25) | (1 << 3)
DETAIL = (0x1F_FFFF) | (0xAB << 21) | (0x3FF << 29) | (5 << 39) | (0x2C3 << 43) | (0x7FF << 53)
ALT = 1 << 42
error_case("entries", 0, 0, 0, (ENTRY_A, ENTRY_B), (DETAIL, DETAIL & ~(0x7 << 39)), QUIET)
error_case("alt_detail", 1, 0, 0, (ENTRY_B, ENTRY_A), (DETAIL | ALT, ALT | 0x1234), QUIET)
error_case("code0_far", 0, 0, 0, (ENTRY_C | (1 << 31), ENTRY_C), (0, DETAIL), QUIET)
error_case("code0_near", 0, 0, 0, (ENTRY_D, ENTRY_C | (1 << 31)), (DETAIL, ALT), QUIET)
error_case("one_entry", 0, 0, 0, (ENTRY_A >> 1, ENTRY_B), (DETAIL, DETAIL), QUIET)
# the spool, with and without a region size, and with write pointers at the ends
error_case("spool_open", 0, 0, 0, (ENTRY_A, ENTRY_B), (DETAIL, 0), QUIET, (0, 0), (0x50, 0x20))
error_case("spool_region", 1, 0, 0, (ENTRY_B, ENTRY_A), (0, DETAIL), QUIET, (1, 1), (0x48, 0x10))
error_case("spool_region_big", 0, 0, 0, (ENTRY_B, ENTRY_A), (0, DETAIL), QUIET, (3, 3), (0x30, 0x60))
error_case("spool_empty", 0, 0, 0, (ENTRY_A, ENTRY_B), (DETAIL, DETAIL), QUIET, (1, 1), (0, 0))
error_case("spool_mixed", 0, 0, 0, (ENTRY_A, ENTRY_B), (DETAIL, 0), QUIET, (0, 0), (0x50, 0x50),
           [0x4, 0x4, 0x0, 0x0 | (1 << 31), 0x1000, 0x4 | (1 << 12), 0x2, 0x4, 0x0 | (1 << 31), 0x6])
error_case("spool_quiet", 0, 0, 0, (ENTRY_A, ENTRY_B), (DETAIL, 0), QUIET, (0, 0), (0x30, 0x30), [0x4] * 8)
error_case("spool_code0", 1, 0, 0, (ENTRY_B, ENTRY_B), (0, 0), QUIET, (0, 0), (0x30, 0x30), [0x0] * 6)
# trailing words: valid with bits 0 and 1 and each field, or not valid
TAIL_A = (1 << 63) | 1 | (0x3F5 << 6) | (0xA7 << 17) | (0x1ABC << 25)
TAIL_B = (1 << 63) | 2 | (1 << 62) | (0x7FF << 6)
error_case("tail_bits", 0, 0, 0, QUIET, QUIET, (TAIL_A, 0x1234_5678_9ABC_DEF0))
error_case("tail_second", 1, 0, 0, QUIET, QUIET, (TAIL_B, r64()))
error_case("tail_invalid", 0, 0, 0, QUIET, QUIET, (TAIL_A & ~(1 << 63), r64()))
error_case("node1", 1, 1, 0x1_2345_6789, (ENTRY_A, ENTRY_B), (DETAIL, 0), (TAIL_A, TAIL_B), (1, 1), (0x44, 0x24))
error_case("node1_which0", 0, 1, 0x80, (ENTRY_B, ENTRY_A), (0, DETAIL | ALT), (TAIL_B, TAIL_A), (2, 2), (0x44, 0x24))
for i in range(4):
    words = [r64() & ~(0x7 << 61) if rnd.random() < 0.5 else (r64() & ~0x7) | (rnd.choice([0, 4]) & 7) for _ in range(10)]
    error_case("mix%d" % i, i & 1, (i >> 1) & 1, r64() & ((1 << 35) - 1),
               (r64() | (1 << 63), r64() | (1 << 63)), (r64(), r64()), (r64() | (1 << 63), r64()),
               (rnd.choice([0, 1, 2]), 0), (0x10 + 8 * rnd.randrange(8), 0x10 + 8 * rnd.randrange(8)), words)

# ---- 0xbc68: a board record's entries of kinds 1 and 2
FLAG = 0x04
KINDS = [(0, []), (1, [1]), (1, [2]), (3, [1, 2, 1]), (4, [3, 1, 0, 2]), (5, [2, 1, 2, 1, 2])]


def hub_stubs(callees):
    stubs = {0xB878: Stub(ret=0, args=1, view=lambda m, a: a), 0xB700: Stub(ret=0, args=3, view=lambda m, a: a),
             0xB548: Stub(ret=0, args=1, view=lambda m, a: a)}
    stubs.update(callees)
    return stubs


for i, (count, kinds) in enumerate(KINDS):
    for flag in (FLAG, 0):
        add(Scenario(name="error_report.refresh_hub_entries.%d_%s" % (i, "flag" if flag else "noflag"), function=0xBC68, args=(0x1234_5678, REC, CFG),
                     ram=E_RAM, ret_bits=0, init=[(REC + 23, bytes([count])), (CFG + 12, word(flag | 0xFFFF_FFF3))] + entries(REC, E_BASE, kinds)[1:],
                     stubs=hub_stubs({}),
                     note="kind 1 entries refresh their samples only with bit 2 of the context word, kind 2 entries read the hub "
                          "blocks and refresh with it"))
for name, fn, nargs in [("b878", 0xB878, 1), ("b700", 0xB700, 3), ("b548", 0xB548, 1)]:
    add(Scenario(name="error_report.refresh_hub_entries.shrinks_%s" % name, function=0xBC68, args=(9, REC, CFG), ram=E_RAM, ret_bits=0,
                 init=[(CFG + 12, word(FLAG))] + entries(REC, E_BASE, [1, 2, 2, 1]),
                 stubs=hub_stubs({fn: Stub(ret=shrink(REC), args=nargs, view=lambda m, a: a)}),
                 note="the entry count is read again after each call: a callee that cuts it to one ends the walk"))
add(Scenario(name="error_report.refresh_hub_entries.node", function=0xBC68, args=(5, REC_N, CFG), ram=N_RAM + RAM, ret_bits=0,
             init=[(CFG + 12, word(FLAG))] + entries(REC_N, N_BASE, [2, 1, 2]), stubs=hub_stubs({}),
             note="a record whose address has node bits: the entries are found through them"))

# ---- 0x119cc: the node reports for the local node's table, or for the configuration block's node records
LWIN = 0x9600_0000_0000_2000
CWIN = 0x9600_0000_0200_0000
LOCAL = 0x6B5D0
OUT = BUF + 0x2000
TABLE = LWIN + 0x1000
PRINT_CALLS = Stub(ret=0, args=2, view=lambda m, a: a)


def half(v):
    return (v & 0xFFFF).to_bytes(2, "big")


def walk_case(label, local=0, table=None, tag=0x5846_4552, halves=None, cfg_tag=0x5043_4647, entries_=(), count=None, table_ptr=True):
    lw = LWIN + (local << 33)
    cw = CWIN + (local << 33)
    init = [(OUT, dword(0xC000_0000_1FC6_80CC)), (OUT + 8, word(0)), (OUT + 12, word(1))]
    base = TABLE + (local << 33)
    init.append((lw + 0xD0, dword(base if table_ptr else 0)))
    init.append((base, word(tag)))
    for i, h in enumerate(halves if halves is not None else []):
        init.append((base + 128 + 2 * i, half(h)))
    init.append((cw, word(cfg_tag)))
    init.append((cw + 8, word(len(entries_) if count is None else count)))
    for i, (kind, flags, node, tag_byte) in enumerate(entries_):
        e = cw + 32 + (i << 10)
        init += [(e, bytes([kind])), (e + 2, half(node)), (e + 4, word(flags)), (e + 8, bytes([tag_byte]))]
    ram = [(BUF, BUF + 0x10000), (WIN + (local << 33), WIN + (local << 33) + 0x4000), (cw, cw + 0x4000)]
    return add(Scenario(name="error_report.walk_error_nodes.%s" % label, function=0x119CC, args=(0xAAAA_0001, 0xBBBB_0002, OUT), ram=ram, ret_bits=0,
                        init=init,
                        stubs={LOCAL: Stub(ret=local, args=0), 0x18250: Stub(ret=0, args=0), PRINT: Stub(ret=0, args=3, view=lambda m, a: a[:2]),
                               0x11E50: PRINT_CALLS, 0x17440: PRINT_CALLS},
                        note="the heading, the nodes of the local table or of the configuration records, the trailer and the output drain"))


walk_case("table", halves=[3, 5, 7, 0x8000, 0xFFFF])
walk_case("table_first_gap", halves=[4, 0xFFFF, 6])
walk_case("table_full", halves=[(i % 50) + 1 for i in range(128)])
walk_case("table_bad_tag", tag=0x5846_4553, halves=[3, 5, 0xFFFF], entries_=[(1, 0, 0, 7), (1, 0, 5, 7)])
walk_case("table_null", table_ptr=False, entries_=[(1, 0, 0, 7), (1, 0, 5, 7)])
walk_case("table_node1", local=1, halves=[2, 9, 0xFFFF])
# the configuration records: kind 1, bit 31 of the flags clear, a node other than the local one, the byte equal to entry 0's
CFG_ENTRIES = [(1, 0, 0, 0x37), (1, 0, 2, 0x37), (1, 0, 3, 0x36), (1, 0x8000_0000, 4, 0x37), (2, 0, 5, 0x37), (1, 0, 0xFFFF, 0x37),
               (1, 0x7FFF_FFFF, 1, 0x37), (1, 0, 6, 0x37)]
walk_case("config", table_ptr=False, entries_=CFG_ENTRIES)
walk_case("config_local_node", table_ptr=False, local=1, entries_=[(1, 0, 1, 0x37), (1, 0, 0, 0x37), (1, 0, 1, 0x37), (1, 0, 4, 0x37)])
walk_case("config_none", table_ptr=False, entries_=[])
walk_case("config_bad_tag", table_ptr=False, cfg_tag=0x5043_4648, entries_=CFG_ENTRIES)
walk_case("config_signed_byte", table_ptr=False, entries_=[(1, 0, 0, 0x90), (1, 0, 3, 0x90), (1, 0, 4, 0x10)])
walk_case("config_count_large", table_ptr=False, entries_=[(1, 0, 8 + i, 0x37) for i in range(12)])
