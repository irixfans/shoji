"""Package cache-1 of the IP35 PROM rebuild: the cache routines in ip35/prom/src/cache.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; the routines that call through the global pointer table get its slots set to flash-window addresses.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

XK = 0xA800000000000000
POOL = 0xC000_0000_1FC7_6FA8
WINDOW = 0xC000_0000_1FC0_0000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def gp_slots(table):
    return [(GP + slot, dword(WINDOW + off)) for slot, off in table.items()]


OUT = BUF + 0x1000
REC = BUF + 0x2000
DEV = BUF + 0x3000
PTR = BUF + 0x4000
R = random.Random(0xCAC4E)

# ---- 0x37c5c: the number of set bits
for i, v in enumerate((0, 1, 2, 3, 0xFF, 0x8000000000000000, M64, 0x8000000000000001, 0x0F0F0F0F0F0F0F0F, 1 << 32, R.getrandbits(64), R.getrandbits(20))):
    add(Scenario(name="cache.count_set_bits.%d" % i, function=0x37C5C, args=(v,), note="the set bits counted by clearing the lowest each time; zero gives zero"))

# ---- 0x4318: the instruction cache line read: the tag, then 16 words and their ECC bytes
for i, index in enumerate((0xA800000000001000, 0x1000, 0xFFFFFFFFA0000040, 0x7FFFFFFFFFFFFF00 - 0x100, BUF)):
    lo = [R.getrandbits(32) for _ in range(17)]
    hi = [R.getrandbits(32) for _ in range(17)]
    ecc = [R.getrandbits(8) | (0x100 if k % 5 == 0 else 0) for k in range(16)]
    lo[1] = 0x80000000
    hi[0] = 0xFFFFFFFF
    add(Scenario(name="cache.read_icache_line.%d" % i, function=0x4318, args=(index, OUT), ram=RAM, ret_bits=0, init=[(OUT, b"\xAA" * 160)],
                 out=[(OUT, 160)], cp0={(28, 0): lo, (29, 0): hi, (26, 0): ecc},
                 note="Index Load Tag, then Index Load Data on four-byte steps; each pair of registers stored as a doubleword and the ECC as a byte"))

# ---- 0x35f68: the secondary cache tag check
TAGLOAD, TAGFAIL = 0x3424, 0x36474
for i, (index, expected, tag) in enumerate([(0x1000, 0x55, 0x55), (0x1000, 0x55, 0x56), (M64, 0, 0), (0xA800000000002000, M64, 0), (0, 1 << 63, 1 << 63), (7, 8, M64)]):
    def load(m, a, tag=tag):
        m.model.write(a[1] + 16, dword(tag))
        return tag
    add(Scenario(name="cache.check_scache_tag.%d" % i, function=0x35F68, args=(index, expected, REC), ram=RAM, regs={"gp": GP},
                 init=gp_slots({-31440: TAGLOAD, -31432: TAGFAIL}) + [(REC, b"\xAA" * 32)], out=[(REC, 32)],
                 stubs={TAGLOAD: Stub(ret=load, args=2, view=lambda m, a: (a[0],)), TAGFAIL: Stub(ret=0, args=1, view=lambda m, a: (m.model.read(a[0], 24),))},
                 note="the tag loaded into the record, the index and expected tag stored, the record reported and 1 given when they differ"))

# ---- 0x37c80: both ways of an instruction cache line
POP, PRINT, CLEAR, READ, LRU = 0x3D28C, 0x680CC, 0x64198, 0x4318, 0x3812C
ICACHE_SLOTS = gp_slots({-31280: POP, -31392: PRINT, -31160: CLEAR, -31152: READ, -31144: LRU}) + [(GP - 31400, dword(POOL))]


def tag_of(addr):
    return (addr * 0x9E3779B97F4A7C15) & M64


def fill_line(m, a):
    m.model.write(a[1], dword(tag_of(a[0])))
    return 0


for i, popped in enumerate((0x1000, 0xA800000000001240, M64, 0x123456789ABCDEF1, 0, 1)):
    add(Scenario(name="cache.print_icache_way.%d" % i, function=0x37C80, args=(DEV,), ram=RAM, regs={"gp": GP}, ret_bits=0,
                 init=ICACHE_SLOTS, stubs={POP: Stub(ret=popped, args=1, view=lambda m, a: (a[0],)),
                                           PRINT: Stub(ret=0, args=3, view=lambda m, a: a[:3]),
                                           CLEAR: Stub(ret=0, args=2, view=lambda m, a: (a[1],)),
                                           READ: Stub(ret=fill_line, args=2, view=lambda m, a: (a[0],)),
                                           LRU: Stub(ret=0, args=1, view=lambda m, a: (int.from_bytes(m.model.read(a[0], 8), "big"),))},
                 note="the index masked to 40 bits and ORed with the cached window and each way; the text, the cleared 152 bytes, the line read and the tag shown"))

# ---- 0x37d8c: a secondary cache line read and its tag printed
SREAD, SSHOW = 0x32AC, 0x37FFC


def line_reader(tag):
    def f(m, a):
        m.model.write(a[1], dword(tag))
        if a[3]:
            m.model.write(a[3], bytes((k * 7 + a[0]) & 0xFF for k in range(128)))
        return 0
    return f


def shown(m, a):
    """What the printer gets: the tag, and the line's data bytes when it is given a buffer."""
    return (a[0], m.model.read(a[1], 128) if a[1] else None)


for i, (addr, off, with_data, tag) in enumerate([(0x1234, 8, 1, 0x1111), (0x1234, 8, 0, 0x2222), (0xA800000000004080 | 5, 0x40, 1, M64), (M64, M64, 0, 0), (0, 0, M64, 7), (0x7F, 1 << 40, 1, 1 << 63)]):
    add(Scenario(name="cache.print_scache_line.%d" % i, function=0x37D8C, args=(addr, off, with_data), ram=RAM, regs={"gp": GP},
                 init=gp_slots({-31128: SREAD, -31120: SSHOW}),
                 stubs={SREAD: Stub(ret=line_reader(tag), args=4, view=lambda m, a: (a[0], a[2], a[3] != 0)),
                        SSHOW: Stub(ret=0x4000 + i, args=2, view=shown)},
                 note="the line address cached and rounded to 128 bytes plus the offset; data only when asked; the printer's answer returned"))

# ---- 0xdae4: the instruction cache start-up listing
SKIP_PRINT_ARGS = {13608: 1, 13648: 1, 13704: 1, 13760: 1, 13832: 1, 13840: 2, 13880: 4, 13928: 6, 13992: 1}


def listing_view(m, a):
    return a[:SKIP_PRINT_ARGS.get(a[0] - POOL, 6)]


def popcount_stub(m, a):
    return bin(a[0]).count("1")


def line_filler(m, a):
    for k in range(17):
        m.model.write(a[1] + 8 * k, dword(tag_of(a[0] + k)))
    return 0


for i, (flag, start) in enumerate([(1, 0x1000), (1, 0xA800000000102345), (1, M64), (1, 0), (0, 0x1000), (2, 0x1000), (0xFFFFFFFF, 0x1000)]):
    add(Scenario(name="cache.print_icache_init_sequence.%d" % i, function=0xDAE4, args=(DEV,), ram=RAM, ret_bits=0,
                 init=[(DEV + 8, dword(PTR)), (PTR, word(flag))], budget=400000,
                 stubs={0x2EF0: Stub(ret=0, args=0), 0x27CC: Stub(ret=start, args=1), PRINT: Stub(ret=0, args=6, view=listing_view),
                        CLEAR: Stub(ret=0, args=2, view=lambda m, a: (a[1],)), READ: Stub(ret=line_filler, args=2, view=lambda m, a: (a[0],)),
                        0x37C5C: Stub(ret=popcount_stub, args=1)},
                 note="not 1 at the word: one text and out; else the heading, then 8 lines of tag and 16 words with parity and address, then the closing text"))

# ---- 0x14ac8: continue on a stack, made from the local node when none is given
for i, (top, node, reg, flags) in enumerate([(0x9800000000100000, 0, 0, 0), (0, 3, 0x200, 0x1234), (0, 0x7F, 0xFFFF, M64), (0, 0, M64, 0x40000), (0xA800000000300000, 5, 5, 0), (0, 1 << 40, 0x123456789A, 7)]):
    add(Scenario(name="cache.start_on_stack_top.%d" % i, function=0x14AC8, args=(top,), ret_bits=0,
                 dev={0x9200000001000020: reg}, stubs={0x6B5D0: Stub(ret=node, args=0), 0x3A20: Stub(ret=flags, args=0), 0x3A14: Stub(ret=0, args=1),
                                                       0x56F0: Stub(ret=0, args=1)},
                 note="the flag word with bit 18 set stored; the stack top as given, or the node's window or'd with 0x3fff000 less the register shifted up 16"))
