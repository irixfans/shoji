"""Package ip35-error_report-r9 of the IP35 PROM rebuild: six more error report routines in ip35/prom/src/error_report.rs
(0x11c08, 0x12284, 0x17440, 0x1ba24, 0x1bad8, 0x1bd00).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. Every
callee is a stub. The printer's argument registers past a text's conversions hold stale values in SGI's code, so the view
logs only the arguments a text takes; a pointer into the stack is logged as the text it holds.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, word
from scenarios_ip35_error_report_r7 import shown

TEXTS = 0xC000_0000_1FC7_EFA8
FIXED = 0xC000_0000_1FC7_6FA8
PRINT = 0xAC34
SAY = 0xC000_0000_1FC0_0000 + PRINT
LOCAL = 0x6B5D0
WIN = 0x9600_0000_0000_0000
HUB = 0x9200_0000_0180_0000
rnd = random.Random(0x1BD00)


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def taking(base, table):
    """A view of the printer that keeps the arguments the text takes."""
    return lambda m, a: tuple(shown(m, x) for x in a[:table[a[0] - base]])


# ---- 0x1ba24: the CRB flag letters
OUT = BUF + 0x100
FLAGS = [0, 0x200, 0x3FF, 0x203, 0x2, 0x1FC, 0x1, 0x3, 0x155, 0x2AA, 0xFFFF_FFFF_FFFF_FFFF, 0x1_0000_0204, 0x4]
for i, f in enumerate(FLAGS):
    add(Scenario(name="error_report.format_crb_flags.%d" % i, function=0x1BA24, args=(OUT, f), ram=RAM, ret_bits=0,
                 init=[(OUT, b"\x55" * 16)], out=[(OUT, 16)],
                 note="the two lead characters by bit 9 and each of the eight letters by its bit, or a dash"))

# ---- 0x1bad8: one CRB entry
CRB_TAKES = {27104: 2, 27120: 6, 27160: 4, 27192: 4}


def crb_stubs():
    def flags(m, a):
        m.model.write(a[0], b"F%03x\0" % (a[1] & 0xFFF))
        return 0

    def sprintf(m, a):
        m.model.write(a[0], b"U%d\0" % (a[2] & 0xFF))
        return 0
    return {PRINT: Stub(ret=0, args=6, view=taking(TEXTS, CRB_TAKES)), 0x1BA24: Stub(ret=flags, args=2, view=lambda m, a: a[1:2]),
            0x675F4: Stub(ret=sprintf, args=3, view=lambda m, a: a[1:3]),
            0x1B9DC: Stub(ret=lambda m, a: (a[0] * 3 + 5) & 0xFFFF_FFFF, args=1, view=lambda m, a: a)}


def crb_case(label, w):
    return add(Scenario(name="error_report.report_crb_summary.%s" % label, function=0x1BAD8, args=(w, 0x1234, SAY), ram=RAM, ret_bits=0,
                        stubs=crb_stubs(), note="the entry line, the command line with its flag letters, the three fields and the status line"))


# w: flag field (bits 13 to 22, bit 22 selects the extra text), request or reply (bit 30), read or write (bit 12), command, fields
crb_case("request_plain", (0x5 << 23) | (0x3 << 9) | (0x2 << 6) | (0x1 << 3))
crb_case("reply_write", (1 << 30) | (0x9 << 23) | (1 << 12) | (0x1F8 << 13))
crb_case("extra_text", (1 << 22) | (0x3 << 13) | (0x1 << 24) | (0x7 << 3) | (0x15 << 6))
crb_case("extra_bits", (1 << 22) | (0x18 << 13) | (3 << 20) | (0x7F << 31) | (1 << 30))
crb_case("high_bits", M64)
crb_case("zero", 0)
crb_case("command_ff", (0xFF << 23) | (1 << 12))
for i in range(4):
    crb_case("random%d" % i, rnd.getrandbits(64))

# ---- 0x1bd00: the error spool of a processor
SKIP = 0x153848              # the flash word that says to skip entries that are not access errors
SPOOL_TAKES = {27232: 4, 27304: 2, 27336: 1}


def spool_stubs():
    return {PRINT: Stub(ret=0, args=4, view=taking(TEXTS, SPOOL_TAKES)),
            0x1BAD8: Stub(ret=0, args=3, view=lambda m, a: a)}


def spool_start(win, size, write):
    """Where the spool walk starts, by the same arithmetic as the routine, to place the entries there."""
    region = 0
    if size:
        region = (4096 << ((size - 1) & 31)) & 0xFFFF_FFFF
    r1 = (region - 1) & 0xFFFF_FFFF
    mask = ~(r1 - (1 << 32) if r1 >> 31 else r1) & M64
    end = win | (write & (M64 >> 24))
    return win | ((end & mask) & (M64 >> 24))


def spool_case(label, node, cpu, size, write, entries, skip=1):
    """`size` is the region size register (0: none, n: 4096 << (n - 1) bytes) and `write` where the write pointer stands, as an
    offset in the node's window; `entries` are the 8-byte words of the spool from the region's start."""
    win = WIN + (node << 33)
    hub = HUB + (node << 33)
    upper = 0x200000 if cpu & 2 else 0
    start = spool_start(win, size, write)
    init = [(start + 8 * i, dword(e)) for i, e in enumerate(entries)]
    dev = {hub + 0x428 + upper: size, hub + 0x418 + upper + 8 * (cpu & 1): write}
    page = start & ~0xFFF
    return add(Scenario(name="error_report.report_error_spool.%s" % label, function=0x1BD00, args=(node, cpu, SAY),
                        ram=RAM + [(page, page + 0x10000)], ret_bits=0, init=init, dev=dev, patch=[(SKIP, word(skip))],
                        stubs=spool_stubs(), note="the heading, each entry from the region's start to the write pointer, the skipped count and the close"))


ENTRIES = [0x4, 0x1000, 0x0, 0x7, 0x0, 0x2 | 0x1000, 0x8, 0x0]
spool_case("skip_mixed", 0, 0, 1, 0x2000 + 8 * 8, ENTRIES)
spool_case("no_skip", 0, 0, 1, 0x2000 + 8 * 8, ENTRIES, skip=0)
spool_case("skip_all", 0, 1, 1, 0x2000 + 8 * 4, [0, 0x10, 0x0, 0x2000], skip=7)
spool_case("empty", 0, 0, 1, 0x2000, ENTRIES)
spool_case("no_region", 0, 1, 0, 0x40, ENTRIES)
spool_case("region_2", 0, 2, 2, 0x2000 + 8 * 8, ENTRIES)
spool_case("upper_pair", 0, 3, 1, 0x2000 + 8 * 8, ENTRIES, skip=0)
spool_case("node1", 1, 2, 3, 0x2000 + 8 * 6, [0x4, 0x0, 0x1000, 0x0, 0x9, 0x0])
spool_case("region_20", 1, 1, 20, 0x100, [0x1000, 0x2, 0x0, 0x0, 0x5, 0x4])
spool_case("region_32", 0, 0, 32, 0x40, [0x3, 0x0, 0x0])
spool_case("region_33", 0, 0, 33, 0x2000 + 8 * 3, [0x3, 0x0, 0x0])
spool_case("large_pointer", 1, 3, 1, 0xFF_FFFF_F000 + 8 * 2, [0x1, 0x0])
for i in range(3):
    spool_case("random%d" % i, i & 1, i, rnd.choice([1, 2, 3]), 0x2000 + 8 * rnd.randrange(1, 12),
               [rnd.choice([0, 0x1000, rnd.getrandbits(4), rnd.getrandbits(64)]) for _ in range(12)], skip=rnd.choice([0, 1]))

# ---- 0x17440: the message buffer drain
NODE_BLOCK = WIN + 0x20D_0000


def drain_case(label, text, length=None, ctx=0, node=0, extra=()):
    base = NODE_BLOCK + (node << 33)
    n = len(text) if length is None else length
    init = [(base, word(n)), (base + 4, text)] + list(extra)
    if ctx:
        view = lambda m, a: (a[0], shown_line(m, a[1]))
    else:
        view = lambda m, a: (shown_line(m, a[0]),)
    return add(Scenario(name="error_report.drain_log.%s" % label, function=0x17440, args=(SAY, ctx), ram=[(base, base + 0x1000)],
                        ret_bits=64, init=init, out=[(base, 0x80)],
                        stubs={LOCAL: Stub(ret=node, args=0), PRINT: Stub(ret=0, args=2, view=view)},
                        note="each line is cut after its newline while the callback runs, the length word is cleared"))


def shown_line(m, x):
    return bytes(m.model.read(x, 128)).split(b"\0")[0]


drain_case("lines", b"first\nsecond line\nthird\n\0")
drain_case("no_final_newline", b"one\ntwo\0")
drain_case("single", b"only line\n\0")
drain_case("empty", b"\0")
drain_case("length_zero", b"text\nmore\n\0", length=0)
drain_case("length_short", b"abcdef\nghijk\nlmnop\n\0", length=8)
drain_case("blank_lines", b"\n\nx\n\n\0")
drain_case("with_context", b"a\nbb\nccc\n\0", ctx=0x4242)
drain_case("node1", b"node one\nline two\n\0", node=1)
drain_case("nul_inside", b"ab\0cd\n\0")

# ---- 0x11c08: the node walk of the transfer table or the configuration records
LWIN = WIN + 0x2000
CWIN = WIN + 0x200_0000
TABLE = LWIN + 0x1000
OUTREC = BUF + 0x2000
WALK_STUB = Stub(ret=0, args=2, view=lambda m, a: a)


def half(v):
    return (v & 0xFFFF).to_bytes(2, "big")


def walk_case(label, local=0, tag=0x5846_4552, halves=(), cfg_tag=0x5043_4647, entries_=(), count=None, table_ptr=True):
    lw = LWIN + (local << 33)
    cw = CWIN + (local << 33)
    base = TABLE + (local << 33)
    init = [(lw + 0xD0, dword(base if table_ptr else 0)), (base, word(tag))]
    init += [(base + 128 + 2 * i, half(h)) for i, h in enumerate(halves)]
    init += [(cw, word(cfg_tag)), (cw + 8, word(len(entries_) if count is None else count))]
    for i, (kind, flags, node, tag_byte) in enumerate(entries_):
        e = cw + 32 + (i << 10)
        init += [(e, bytes([kind])), (e + 2, half(node)), (e + 4, word(flags)), (e + 8, bytes([tag_byte]))]
    ram = [(BUF, BUF + 0x10000), (WIN + (local << 33), WIN + (local << 33) + 0x4000), (cw, cw + 0x4000)]
    return add(Scenario(name="error_report.walk_error_nodes_quiet.%s" % label, function=0x11C08, args=(OUTREC,), ram=ram, ret_bits=0,
                        init=init, stubs={LOCAL: Stub(ret=local, args=0), 0x1207C: WALK_STUB},
                        note="the nodes of the local table or of the configuration records, with no heading, tail or entry flag test"))


walk_case("table", halves=[3, 5, 7, 0x8000, 0xFFFF])
walk_case("table_first_gap", halves=[4, 0xFFFF, 6])
walk_case("table_full", halves=[(i % 50) + 1 for i in range(128)])
walk_case("table_bad_tag", tag=0x5846_4553, halves=[3, 5, 0xFFFF], entries_=[(1, 0, 0, 7), (1, 0, 5, 7)])
walk_case("table_null", table_ptr=False, entries_=[(1, 0, 0, 7), (1, 0, 5, 7)])
walk_case("table_node1", local=1, halves=[2, 9, 0xFFFF])
CFG_ENTRIES = [(1, 0, 0, 0x37), (1, 0, 2, 0x37), (1, 0, 3, 0x36), (1, 0x8000_0000, 4, 0x37), (2, 0, 5, 0x37), (1, 0, 0xFFFF, 0x37),
               (1, 0x7FFF_FFFF, 1, 0x37), (1, 0, 6, 0x37)]
walk_case("config", table_ptr=False, entries_=CFG_ENTRIES)
walk_case("config_local_node", table_ptr=False, local=1, entries_=[(1, 0, 1, 0x37), (1, 0, 0, 0x37), (1, 0, 1, 0x37), (1, 0, 4, 0x37)])
walk_case("config_none", table_ptr=False, entries_=[])
walk_case("config_bad_tag", table_ptr=False, cfg_tag=0x5043_4648, entries_=CFG_ENTRIES)
walk_case("config_signed_byte", table_ptr=False, entries_=[(1, 0, 0, 0x90), (1, 0, 3, 0x90), (1, 0, 4, 0x10)])
walk_case("config_negative_count", table_ptr=False, entries_=CFG_ENTRIES, count=-3)
walk_case("config_count_large", table_ptr=False, entries_=[(1, 0, 8 + i, 0x37) for i in range(12)])

# ---- 0x12284: the forced error dump command
CMD = BUF + 0x1000
FLAGP = BUF + 0x1800
RECV = BUF + 0x3000


def dump_case(label, mode, flag=1, tag=0xBEED_BABE, node=0, f0=()):
    win = WIN + (node << 33)
    cfg_off = 0x30_0000
    init = [(CMD + 8, dword(FLAGP)), (FLAGP, word(flag)), (win + 0x2000 + 72, dword(cfg_off)), (win + cfg_off, dword(tag))]

    def rec_view(m, a):
        return (a[0], bytes(m.model.read(a[1], 16)))

    stubs = {0x3D28C: Stub(ret=mode, args=1, view=lambda m, a: (a[0] == CMD,)), LOCAL: Stub(ret=node, args=0),
             0x680CC: Stub(ret=0, args=1, view=lambda m, a: a), 0x11E0C: Stub(ret=0, args=0),
             0x11DC8: Stub(ret=0, args=2, view=lambda m, a: a), 0x43D1C: Stub(ret=0, args=1, view=lambda m, a: a),
             0x43D44: Stub(ret=0, args=2, view=lambda m, a: a), 0x18250: Stub(ret=0, args=0),
             0x1207C: Stub(ret=0, args=2, view=rec_view), 0x11E50: Stub(ret=0, args=2, view=rec_view),
             0x3A20: Stub(ret=list(f0) or [0], args=0), 0x353E8: Stub(ret=0, args=1, view=lambda m, a: a),
             0x65204: Stub(ret=0, args=1, view=lambda m, a: a), 0x35240: Stub(ret=0, args=1, view=lambda m, a: a),
             0x5608: Stub(ret=0, args=3, view=lambda m, a: a)}
    return add(Scenario(name="error_report.force_error_dump.%s" % label, function=0x12284, args=(CMD,), ram=RAM + [(win, win + 0x400000)],
                        ret_bits=0, init=init, stubs=stubs,
                        note="mode 2 dumps every node, mode 1 the local node after its tag check, then the cache mode reset when the flag word is zero"))


F0 = [1 << 49, 1 << 48, 1 << 48, 1 << 49, 3 << 48, 3 << 48]
dump_case("invalid_zero", 0)
dump_case("invalid_three", 3)
dump_case("all_nodes", 2)
dump_case("all_nodes_flag0", 2, flag=0, f0=F0)
dump_case("local", 1)
dump_case("local_flag0", 1, flag=0, f0=F0)
dump_case("local_bad_tag", 1, tag=0xBEED_BABF)
dump_case("local_bad_tag_high", 1, tag=0x1_BEED_BABE | (1 << 40))
dump_case("local_node1", 1, node=1, flag=0, f0=[0, 1 << 49, 1 << 48, 0])
