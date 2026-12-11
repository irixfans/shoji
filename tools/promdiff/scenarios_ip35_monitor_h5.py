"""Package ip35-monitor-h5 of the IP35 PROM rebuild: eight monitor routines in ip35/prom/src/monitor.rs (0x3c39c, 0x3c69c,
0x3d504, 0x3d69c, 0x3d780, 0x3d8a0, 0x3d98c, 0x3db30). Callees that take or give words are stubs; the string routines
0x3d47c, 0x675a0, 0x41fb8 and 0x667f0 run as real code over small tables in RAM.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

WINDOW = 0xC000_0000_1FC0_0000
R = random.Random(0x35485)
POP, PUSH = 0x3D28C, 0x3D948
STRINGS = (0x3D47C, 0x675A0, 0x41FB8, 0x667F0)
DATA = BUF + 0xA000


def add(scn, same_count=False):
    scn.same_count = same_count
    ALL.append(scn)
    return scn


def slots(table):
    return [(GP + slot, dword(value if value >= BUF else WINDOW + value)) for slot, value in table.items()]


def raw(table):
    return [(GP + slot, dword(value)) for slot, value in table.items()]


# ---- 0x3c39c: pop an address and push it back remapped by mode (0 and 1 alike, 2 with a second pop, 3, others unchanged)
CONST = {-32192: 0x1111_0000_0000_0001, -32200: 0x2222_0000_0000_0002, -32208: 0x3333_0000_0000_0004}
for i, (mode, pops) in enumerate(((0, (0x0000_00AB_CDEF_1238,)), (1, (0x0000_00AB_CDEF_1238,)), (2, (0x0000_00AB_CDEF_1238, 0x3E)),
                                  (2, (M64, M64)), (2, (0x1_0000_0008, 0)), (3, (0x0000_00AB_CDEF_1238,)), (3, (M64,)),
                                  (4, (0x1234_5678_9ABC_DEF0,)), (M64, (0x55,)), (1 << 32 | 3, (0x1234_5678_9ABC_DEF0,)),
                                  (0, (R.getrandbits(64),)), (3, (R.getrandbits(64),)), (2, (R.getrandbits(64), R.getrandbits(64))))):
    add(Scenario(name="monitor_h5.push_remapped_address.%d" % i, function=0x3C39C, args=(BUF + 0xB000, mode), ret_bits=0, ram=RAM,
                 regs={"gp": GP}, init=slots({-31280: POP, -30752: PUSH}) + raw(CONST),
                 stubs={POP: Stub(ret=list(pops), args=1), PUSH: Stub(args=2)},
                 note="modes 0 and 1 shift right three under one mask, 2 mixes two words, 3 flips the low three bits, others pass the word"))

# ---- 0x3c69c: an address masked, a node number in bits 39:33, bit 23 when the pattern hits and the node is not the local one
LOCAL = 0x3C688
for i, (address, node, local) in enumerate(((0x4000_0000, 3, 3), (0x4000_0000, 4, 3), (0x4000_0000, 0x1_0000_0003, 3),
                                            (0x4000_0000, 0xFFFF_FFFF, M64), (0x4000_0000, 0x8000_0000, 0xFFFF_FFFF_8000_0000),
                                            (0x4000_0000, 0x8000_0000, 0x8000_0000), (0x0, 4, 3), (0x1_4000_0000, 4, 3),
                                            (M64, 0x7F, 0), (0x4000_0000 | 0xFF, 5, 6), (R.getrandbits(64), R.getrandbits(7), 1))):
    add(Scenario(name="monitor_h5.push_node_address.%d" % i, function=0x3C69C, args=(BUF + 0xB000,), ret_bits=0, ram=RAM,
                 regs={"gp": GP}, init=slots({-31280: POP, -30752: PUSH, -30848: LOCAL}) + raw({-32280: 0x0000_00FF_FFFF_FFFF,
                                                                                               -32176: 0x1_C000_0000, -32424: 0x4000_0000}),
                 stubs={POP: Stub(ret=[address, node], args=1), PUSH: Stub(args=2), LOCAL: Stub(ret=local, args=0)},
                 note="the node is read from the stack second; the local node is compared with it as a sign-extended 32-bit value"))


# ---- 0x3d504, 0x3d98c: the name finders, over a table of names and a string pool
NAMES = (b"HELP", b"HEX", b"LIST", b"LS", b"DUMP", b"DUMPX", b"G")
POOL = DATA + 0x400


def pool():
    blob, offsets = b"\0", []      # a pad first: a zero name offset ends a table
    for n in NAMES:
        offsets.append(len(blob))
        blob += n + b"\0"
    return blob, offsets


POOL_BLOB, OFFSETS = pool()
QUERIES = (b"help", b"HELP", b"he", b"hex", b"l", b"li", b"ls", b"du", b"dump", b"dumpx", b"zzz", b"", b"g", b"G", b"d", b"dumpxx",
           b"x" * 70)

# 24-byte records: the name offset word, then filler the finder must not read
TABLE24 = DATA + 0x100
REC24 = b"".join(word(o) + b"\x5a" * 20 for o in OFFSETS) + word(0) + b"\x5a" * 20
CTX = DATA
for i, q in enumerate(QUERIES):
    for partial in (0, 1):
        add(Scenario(name="monitor_h5.find_record_by_name.%d.%d" % (i, partial), function=0x3D504, args=(CTX, DATA + 0x800, partial),
                     ram=RAM, real=STRINGS,
                     init=[(CTX, dword(TABLE24) + dword(0xAA) + dword(POOL)), (TABLE24, REC24), (POOL, POOL_BLOB),
                           (DATA + 0x800, q + b"\0")],
                     note="exact match by the uppercased name; with partial set a single prefix match counts, an exact one wins"))
for partial in (0, 1):                     # an empty table, and a table whose first record has a zero name offset
    add(Scenario(name="monitor_h5.find_record_by_name.empty.%d" % partial, function=0x3D504, args=(CTX, DATA + 0x800, partial),
                 ram=RAM, real=STRINGS, init=[(CTX, dword(TABLE24) + dword(0) + dword(POOL)), (TABLE24, word(0) + b"\x5a" * 20),
                                              (POOL, POOL_BLOB), (DATA + 0x800, b"help\0")],
                 note="a zero first word ends the table"))

# 16-byte entries: the name offset word at +0; the header gives the first entry (halfword at +0x10) and the count (byte at +0x12)
TABLE16 = DATA + 0x200
REC16 = b"".join(word(o) + b"\x5a" * 12 for o in OFFSETS)
for i, (first, count, q, partial, skew) in enumerate(((0, 7, b"help", 0, 0), (0, 7, b"he", 1, 0), (2, 5, b"dump", 0, 0),
                                                       (2, 5, b"dum", 1, 1), (2, 3, b"li", 1, 2), (2, 3, b"l", 1, 3),
                                                       (0, 0, b"help", 0, 0), (0, 0, b"help", 1, 0), (1, 1, b"hex", 0, 0),
                                                       (1, 1, b"hex", 1, 1), (3, 4, b"g", 1, 2), (3, 4, b"d", 1, 3),
                                                       (0, 7, b"zzz", 1, 0), (6, 1, b"G", 0, 0), (0x101, 2, b"help", 0, 0),
                                                       (0, 255, b"ls", 0, 1), (0, 7, b"dumpx", 1, 0), (0, 7, b"x" * 70, 0, 0))):
    header = DATA + 0x600 + skew
    add(Scenario(name="monitor_h5.find_table_entry_by_name.%d" % i, function=0x3D98C, args=(CTX, header, DATA + 0x800, partial),
                 ram=RAM, real=STRINGS,
                 init=[(CTX, dword(0) + dword(TABLE16) + dword(POOL)), (TABLE16, REC16), (POOL, POOL_BLOB), (DATA + 0x800, q + b"\0"),
                       (header + 0x10, bytes([first >> 8, first & 255, count]))],
                 note="the range comes from an unaligned halfword and byte of the header; partial gives the one prefix match"))

# ---- 0x3d69c: a string looked up in the first `count` 16-byte entries (a doubleword, then the name offset word); a hit rewrites the cursor
CUR = DATA + 0x900
ENTRIES = b"".join(dword(1) + word(o) + word(0) for o in OFFSETS)
for i, (q, count, table) in enumerate(((b"HELP", 7, ENTRIES), (b"HEX", 7, ENTRIES), (b"G", 7, ENTRIES), (b"DUMPX", 7, ENTRIES),
                                        (b"HEX\0XX", 7, ENTRIES), (b"HE", 7, ENTRIES), (b"HELPX", 7, ENTRIES), (b"", 7, ENTRIES),
                                        (b"DUMP", 3, ENTRIES), (b"HELP", 0, ENTRIES), (b"HELP", -1, ENTRIES),
                                        (b"HEX", 7, dword(0) + ENTRIES[8:]), (b"LS", 7, ENTRIES[:48] + dword(0) + ENTRIES[56:]),
                                        (b"DUMPX", 7, ENTRIES), (b"G", 1, ENTRIES), (b"HELP", 7, ENTRIES))):
    add(Scenario(name="monitor_h5.resolve_named_entry.%d" % i, function=0x3D69C, args=(CUR, TABLE16, POOL, count & M64), ram=RAM,
                 init=[(TABLE16, table), (POOL, POOL_BLOB), (DATA + 0x800, q + b"\0"), (CUR, dword(DATA + 0x800) + dword(0x77) + dword(0x88))],
                 out=[(CUR, 24)], stubs={0x3D66C: Stub(ret=lambda m, a: 0x1234_0000_0000 + a[0], args=2),
                                         0x3D65C: Stub(ret=lambda m, a: 0x5678_0000_0000_0000 + a[0], args=2),
                                         0x3D648: Stub(ret=lambda m, a: 0x9ABC_0000_0000 + a[0], args=3)},
                 note="exact string match including the terminator; a zero first doubleword or the count ends the walk with -1"))

# ---- 0x3d780: the command record whose name pointer matches, found through the first table and answered from the second
A, B = BUF + 0x2000, BUF + 0x2000 + 0x1_0000
NAMEP = DATA + 0xA00
for i, (recs, want) in enumerate((((("go", 1), ("quit", 1), (None, 0)), b"quit"), ((("go", 1), ("quit", 1), (None, 0)), b"go"),
                                  ((("go", 1), ("quit", 1), (None, 0)), b"stop"), ((("go", 1), ("", 1), ("quit", 1), (None, 0)), b"quit"),
                                  (((None, 1), ("quit", 1), (None, 0)), b"quit"), (((None, 0),), b"quit"),
                                  ((("quit", 0),), b"quit"), ((("go", 1),), b"quit"), ((("quit", 1), ("quit", 1), (None, 0)), b"quit"))):
    blob, strs, at = b"", b"", NAMEP
    for name, live in recs:
        ptr = 0
        if name is not None:
            ptr, strs, at = at, strs + name.encode() + b"\0", at + len(name) + 1
        blob += dword(ptr) + dword(0) + dword(live)
    base = A + 0x4930
    add(Scenario(name="monitor_h5.find_command_by_name.%d" % i, function=0x3D780, args=(DATA + 0x800,), ram=RAM, real=(0x667F0, 0x41FB8),
                 regs={"gp": GP}, init=raw({-30360: A, -30352: B}) + [(base, b"\0" * 0x100), (base, blob), (NAMEP, strs), (DATA + 0x800, want + b"\0")],
                 note="the first record whose +16 doubleword is nonzero and whose name matches; a nameless record is skipped"))

# ---- 0x3d8a0: a string pushed as 8-byte chunks, last to first, then its length
TEXT = DATA + 0xB00
for i, (text, skew) in enumerate(((b"", 0), (b"a", 0), (b"abcdefg", 0), (b"abcdefgh", 0), (b"abcdefghi", 0), (b"0123456789abcdef", 3),
                                  (b"0123456789abcdefg", 5), (b"x" * 40, 1), (b"\xff\x80\x01\x7f" * 5, 2))):
    add(Scenario(name="monitor_h5.push_string_words.%d" % i, function=0x3D8A0, args=(BUF + 0xB800, TEXT + skew), ret_bits=0, ram=RAM,
                 real=(0x675A0, 0x64BE8), regs={"gp": GP}, init=raw({-30344: 0x1234_5678}) + [(TEXT, b"\xee" * skew + text + b"\0" + b"\xdd" * 24)],
                 stubs={0x3DEA8: Stub(args=3)},
                 note="the length rounds down to a multiple of eight for the first chunk; an empty string pushes only its length"))

# ---- 0x3db30: a register name by its RR_ or NI_ prefix, in either case
NAMEBUF = DATA + 0xC00
TABLES = BUF + 0x3000
FMTS = BUF + 0x4000
for i, (name, rec) in enumerate(((b"RR_ROUTE", 0x1234_5678_9ABC_DEF0), (b"rr_route", 0x1F_FFFF), (b"Rr_x", 0x20_0001), (b"rR_x", 0x8),
                                 (b"NI_STATUS", 0x1234), (b"ni_status", M64), (b"nI_x", 0x1F_FFFF), (b"Ni_x", 0), (b"RR_unknown", None),
                                 (b"NI_unknown", None), (b"RN_x", 0), (b"RX_x", 0), (b"RR-x", 0), (b"RR", 0), (b"R", 0), (b"NR_x", 0),
                                 (b"NI", 0), (b"NIx", 0), (b"xyz", 0), (b"", 0), (b"`R_x", 0), (b"{R_x", 0), (b"R\x40_x", 0),
                                 (b"RR\x5f", 0x10), (b"RRr_x", 0), (b"N\x69_x", 0x40))):
    add(Scenario(name="monitor_h5.parse_prefixed_register.%d" % i, function=0x3DB30, args=(0xABC, NAMEBUF), ram=RAM, regs={"gp": GP},
                 init=raw({-30368: TABLES, -30376: FMTS}) + [(NAMEBUF, name + b"\0"), (DATA + 0xD00, dword(0) + dword(rec or 0))],
                 stubs={0x3DC94: Stub(ret=lambda m, a, rec=rec: 0 if rec is None else DATA + 0xD00, args=4),
                        0x680CC: Stub(ret=0, args=2, view=lambda m, a: (a[0] - FMTS, a[1] - NAMEBUF))},
                 note="a name needs RR_ or NI_ in either case; a bad name or an unknown register prints and returns -1, else the low 21 bits"))
