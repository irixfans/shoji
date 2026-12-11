"""Package ip35-baseio-r7 of the IP35 PROM rebuild: the program jump (0x411c) and the register-keeping call (0x4190), the segment entry
(0x2fcd0), the table search, dump and magic check (0x2ff38, 0x2ffbc, 0x30158) and the segment loader (0x58c34) in ip35/prom/src/baseio.rs.

The two assembly routines retire SGI's count; the Rust ones do not, so their scenarios do not require it. Callees are stubs, and each
print is logged with as many arguments as its format takes, so a register the format ignores never differs.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword

FLASH = 0xC000_0000_1FC0_0000
POOL = FLASH + 0x6EFA8
KSEG1 = 0xFFFFFFFFBFC00000
TAB = BUF + 0x3000
GOAL = 0x3A2C          # a function start the jump scenarios land on: its stub ends the run


def add(scn, same=False):
    scn.same_count = same
    ALL.append(scn)
    return scn


def cstr(m, a, n=32):
    return bytes(m.model.read(a, n)).split(b"\0")[0]


def printed(formats):
    return lambda m, a: tuple(a[:1 + formats[a[0]]]) if a[0] in formats else tuple(a[:8])


# ---- 0x411c: the cache clean-ups its flags ask for, then the jump on a new stack when one is given
LANDING = {GOAL: Stub(stop=True, args=2, view=lambda m, a: (a[0], a[1], m.r(29), m.r(31)))}
CLEAN = {0x2EF0: Stub(args=0), 0x2F80: Stub(args=0), 0x2FFC: Stub(args=0)}
for i, (flags, stack, arg, zero) in enumerate([(0, 0, 0x1111, 0), (1, 0, 0x2222, 0), (2, 0xFFFFFFFF80008000, 0x3333, 0), (4, 0, 0x4444, 5), (7, 0xFFFFFFFF80009000, 0x5555, 0x66),
                                                (6, 0, M64, M64), (5, 0xFFFFFFFF8000A000, 0, 1), (0xF8, 0, 7, 8)]):
    add(Scenario(name="baseio7.jump_to_program.%d" % i, function=0x411C, args=(KSEG1 + GOAL, arg, zero, flags, stack), ret_bits=0, ram=RAM,
                 regs={"ra": 0xFFFFFFFFBFC12340 + i}, stubs={**LANDING, **CLEAN},
                 note="bits 0, 1 and 2 of the flags call the three clean-ups in order; the program gets the two arguments, the caller's return address and a new stack unless it is 0"),
        same=True)

# ---- 0x4190: a call with the saved registers kept in a block
BLOCK = BUF + 0x800


def clobber(m, a):
    for n in (16, 17, 18, 19, 20, 21, 22, 30):
        m.w(n, 0xDEAD000000000000 | n)
    return 0x99


for i, (func, arg, ret) in enumerate([(0x3A2C, 0x1234, 0x5), (0x3A2C, M64, 0x9), (0x3A38, 0, clobber), (0x3A70, 0x77, clobber)]):
    add(Scenario(name="baseio7.call_keeping_registers.%d" % i, function=0x4190, args=(BLOCK, KSEG1 + func, arg), ram=RAM, ret_bits=64,
                 init=[(BLOCK, b"\xCC" * 96)], out=[(BLOCK, 96)],
                 stubs={func: Stub(ret=ret, args=2, view=lambda m, a: (a[0], a[1]))},
                 note="ten registers stored at the block, the callee run with the argument, the registers loaded back from the block (a callee that clobbers the saved ones changes nothing)"),
        same=True)

# ---- 0x2fcd0: report the entry and jump to it
ENTER_FORMATS = {POOL + 24504: 1, POOL + 24464: 0}


for i, (idx, entry, seg, arg, stack) in enumerate([
        (3, 0x1234, None, 0x55, 0x66),
        (2, 0, (0xA800000010000000, 0xA800000010000000, 0x1000), 0x77, 0),
        (2, 0, (0xA800000010000FFF, 0xA800000010000000, 0x1000), 0x78, 0x99),
        (2, 0, (0xA800000010001000, 0xA800000010000000, 0x1000), 0x79, 0),
        (2, 0, (0xA80000001000FFFF, 0xA800000010010000, 0x1000), 0x7A, 0),
        (5, 0, (0xA800000010000000, 0xA800000010000000, 0), 0x7B, 0),
        (1, 0, (0xFFFFFFFFFFFFFFF8, 0xFFFFFFFFFFFFFFF0, 0x20), 0x7C, 0),
        (1, 0, (0x10, 0xFFFFFFFFFFFFFFF0, 0x20), 0x7D, 0)]):
    e = TAB + (idx << 7)
    init = [(e + 160, dword(seg[0])), (e + 168, dword(seg[1])), (e + 176, dword(seg[2]))] if seg else []
    add(Scenario(name="baseio7.enter_segment.%d" % i, function=0x2FCD0, args=(TAB, idx, entry, arg, stack), ram=RAM, init=init, ret_bits=64,
                 stubs={0x67D4C: Stub(ret=0, args=3, view=printed(ENTER_FORMATS)), 0x680CC: Stub(ret=0, args=3, view=printed(ENTER_FORMATS)),
                        0x411C: Stub(ret=0x4141, args=5)},
                 note="an entry given is reported and jumped to; none is taken from the segment's +160 and must lie in [+168, +168 plus +176) else -1; the jump passes flags 6"))

# ---- 0x2ff38: the index of the entry whose name matches
NAMES = [b"alpha", b"beta", b"gamma", b"beta", b"delta", b"io7prom"]


def namer(m, a):
    return 0 if cstr(m, a[0]) == cstr(m, a[1]) else 1


for i, (count, names, key) in enumerate([
        (3, NAMES, b"alpha"), (3, NAMES, b"gamma"), (3, NAMES, b"zeta"), (0, NAMES, b"alpha"), (1, NAMES, b"beta"), (6, NAMES, b"io7prom"),
        (4, NAMES, b"beta"), (2, NAMES, b"delta"), (6, NAMES, b"")]):
    init = [(TAB + 120, dword(count)), (BUF + 0x2800, key + b"\0")]
    init += [(TAB + 128 + 128 * k, n + b"\0") for k, n in enumerate(names)]
    add(Scenario(name="baseio7.find_entry.%d" % i, function=0x2FF38, args=(TAB, BUF + 0x2800), ram=RAM, init=init,
                 stubs={0x667F0: Stub(ret=namer, args=2, view=lambda m, a: (a[0], cstr(m, a[0]), cstr(m, a[1])))},
                 note="the entries from +128 in steps of 128 are compared with the name in order; the first match gives its index, none or no entries gives -1"))

# ---- 0x2ffbc: print the table's segments
DUMP_FORMATS = {POOL + 24040: 1, POOL + 24088: 2}
DUMP_FORMATS.update({POOL + o: 1 for o in (24104, 24128, 24152, 24176, 24200, 24224, 24248, 24272, 24296)})
FLAGS = [0, 1, 3, 8, 7, 0x10, 0xFFFFFFFF_FFFFFFF0, 2]
rnd = random.Random(35)
for i, count in enumerate([0, 1, 2, 6, 7, 0x100, M64, 4]):
    init = [(TAB + 120, dword(count))]
    for k in range(6):
        p = TAB + 128 * k
        init.append((p + 128, b"seg%d\0" % k))
        for off in (144, 152, 160, 168, 176, 184, 192, 200, 208):
            init.append((p + off, dword(FLAGS[(k + i) % len(FLAGS)] if off == 144 else rnd.getrandbits(64))))
    add(Scenario(name="baseio7.dump_table.%d" % i, function=0x2FFBC, args=(TAB,), ram=RAM, init=init,
                 stubs={0x680CC: Stub(ret=0, args=3, view=lambda m, a, f=DUMP_FORMATS: (a[0],) + tuple(a[1:1 + f.get(a[0], 2)]) if a[0] != POOL + 24088 else (a[0], a[1], cstr(m, a[2])))},
                 note="more than six entries gives -1 with the count; else each prints its index and name, its fields, the compressed pair only when the flags' low three bits are set, and the memory length"))

# ---- 0x30158: the header's magic number
MAGIC = 0x4A464B535743534D
for i, magic in enumerate([MAGIC, 0, MAGIC ^ 1, MAGIC ^ (1 << 63), M64, MAGIC << 32 & M64, MAGIC >> 32]):
    add(Scenario(name="baseio7.check_table_magic.%d" % i, function=0x30158, args=(TAB,), ram=RAM, init=[(TAB + 64, dword(magic))],
                 stubs={0x680CC: Stub(ret=0, args=2, view=printed({POOL + 24008: 1}))},
                 note="the doubleword at +64 must equal the magic number, else it is printed and the answer is -1"))

# ---- 0x58c34: load a named segment from the flash's table
REC = BUF + 0x3000                  # the record the pointer table's -28880 slot gives; the table is at +600
HDR = REC + 600
NAME = BUF + 0x2800
G1, G2, G3, G4 = 0xA800010000000000, 0xF9FFFFFFFFFFFFFF, 0x9000010000000000, 0xA800000001900000
LOAD_FORMATS = {POOL + 2072: 0, POOL + 2104: 1, POOL + 2152: 2, POOL + 2192: 0, POOL + 2216: 1, POOL + 2248: 0}


def stubs_for(node, magic, find, same_name, copy, enter):
    return {0x6B5D0: Stub(ret=node, args=0), 0x30158: Stub(ret=magic & M64, args=1, view=lambda m, a: (a[0] - REC,)),
            0x2FFBC: Stub(ret=0, args=1, view=lambda m, a: (a[0] - REC,)),
            0x2FF38: Stub(ret=find & M64, args=2, view=lambda m, a: (a[0] - REC, cstr(m, a[1]))),
            0x667F0: Stub(ret=0 if same_name else 1, args=2, view=lambda m, a: (cstr(m, a[0]), a[1] - POOL)),
            0x67D4C: Stub(ret=0, args=3, view=lambda m, a: (a[0] - POOL, a[1] - POOL, a[2] - POOL if (a[2] - POOL) & M64 < 0x10000 else cstr(m, a[2]))),
            0x2FD9C: Stub(ret=copy & M64, args=6, view=lambda m, a: (a[0] - REC, a[1], a[2] - REC, a[3], a[4], a[5])),
            0x3084: Stub(args=0),
            0x2FCD0: Stub(ret=enter & M64, args=5, view=lambda m, a: (a[0] - REC, a[1], a[2], a[3], a[4])),
            0x680CC: Stub(ret=0, args=3, view=printed(LOAD_FORMATS))}


LOADS = [  # name, flags, node, magic, find, same_name, copy, enter, flagfield, load, entry
    (b"io7prom", 0, 3, 0, 1, 1, 0, 0, 0, 0xA800000012340000, 0xA800000012340100),
    (b"io7prom", 2, 3, 0, 1, 1, 0, 0, 5, 0xA800000012340000, 0xA800000012340100),
    (b"other", 0, 0x7F, 0, 2, 0, 0, -1, 3, 0x9000000010000000, 0x9000000010000040),
    (b"other", 0, 0x8005, 0, 0, 0, 0, 0, 8, 0xA800010000100000, 0xA800010000100008),
    (b"io7prom", 0, 0x1_0003, 0, 3, 1, -1, 0, 0, 0x9200000000100000, 0x9200000000100010),
    (b"io7prom", 2, 4, 0, 1, 0, 0, 0, 1, 0x0000000010000000, 0x0000000010000040),
    (b"io7prom", 0, 4, -1, 1, 1, 0, 0, 0, 0xA800000012340000, 0xA800000012340100),
    (b"nosuch", 0, 4, 0, -1, 0, 0, 0, 0, 0xA800000012340000, 0xA800000012340100),
    (b"", 0, 4, 0, 1, 1, 0, 0, 0, 0xA800000012340000, 0xA800000012340100),
    (b"io7prom", 0, 4, 0, 6, 1, 0, 1, 7, 0x9000010000000000, 0x9000010000000100),
    (b"io7prom", 1, 4, 0, 1, 1, 0, 0, 0, 0xFFFFFFFF80000000, 0xFFFFFFFF80000100),
    (b"io7prom", 2, 0xFFFF, 0, 2, 1, 0, 0, 0, 0xA7FFFFFFFFFFFFFF, 0xA800000000000000)]
for i, (name, flags, node, magic, find, same_name, copy, enter, flagfield, load, entry) in enumerate(LOADS):
    idx = find & 7 if find >= 0 else 0
    e = HDR + 128 + 128 * idx
    add(Scenario(name="baseio7.load_segment.%d" % i, function=0x58C34, args=(NAME if name else 0, flags, 0x7001 + i), ram=RAM, regs={"gp": GP},
                 init=[(GP - 28880, dword(REC)), (GP - 28872, dword(POOL)), (GP - 31936, dword(G1)), (GP - 31928, dword(G2)), (GP - 31920, dword(G3)),
                       (GP - 31912, dword(G4)), (NAME, name + b"\0"), (e + 16, dword(flagfield)), (e + 24, dword(0x2468 + i)),
                       (e + 32, dword(entry)), (e + 40, dword(load))],
                 stubs=stubs_for(node, magic, find, same_name, copy, enter),
                 note="a bad magic or an unknown name is reported with -1; no name dumps the table; the entry and load addresses go into the node's window by the region the load address is in; "
                      "bit 1 of the flags only reports the jump; the copy and the entry report failure with -1"))
