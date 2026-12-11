"""Package ip35-memory-r6 of the IP35 PROM rebuild: the directory-range pattern run, the monitor's memory test command, the DIMM name of a failing bit
and the PROM text, bss and stack initializers in ip35/prom/src/memory.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Every callee is a stub.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word
from scenarios_ip35_memory1 import DIMM_SWAP, view

POOL = 0xC000_0000_1FC7_6FA8
NODE_MODE = 0x9200_0000_01FC_0000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


# ---- 0x32e38: the pattern run on the directory image of a range
r = random.Random(3238)
RANGES = [(0, 0), (0x4000, 0x8000), (0x10000, 0x20000), (0x1_2345_6000, 0x1_2346_8000), (0x7F << 33, (0x7F << 33) + 0x10000), (0xFFF0, 0x4000),
          (M64, M64), (1 << 63, 1 << 62), (0x12345678, 0x7FFF_FFFF)] + [(r.getrandbits(41), r.getrandbits(41)) for _ in range(8)]
for i, (start, end) in enumerate(RANGES):
    for j, (ret, wide, mode) in enumerate([(0, 0, 0), (M64, 1, 2), (5, 7, 1), (1 << 63, 0, 9)]):
        add(Scenario(name="memory.run_patterns_on_directory_range.%d.%d" % (i, j), function=0x32E38, args=(wide, start, end, mode, BUF + 8 * i, 4 + j),
                     stubs={0x1113C: Stub(ret=ret, args=6, view=view)},
                     note="the pattern run called on the two directory-space addresses formed from the range, end plus 2048, the rest passed on; -1 when it fails, else 0"))

# ---- 0x32db0: the monitor's memory test command
DEV = BUF + 0x100
REC = BUF + 0x300
for i, (length, start, n, ret, f0) in enumerate([(0x1000, 0x9000_0000_0200_0000, 4, 0, 0), (0, 0x80000000, 0, M64, 0x10000), (0x40, 0x1234, -5, 1 << 63, M64),
                                                 (M64, 1, 0x7FFF_FFFF, 5, 0x5555), (8, M64, 1 << 31, 0, 1 << 40)]):
    add(Scenario(name="memory.monitor_test_memory_range.%d" % i, function=0x32DB0, args=(DEV,), ram=RAM, init=[(DEV + 8, dword(REC)), (REC + 16, word(n & 0xFFFFFFFF))],
                 stubs={0x3D28C: Stub(ret=[length, start], args=1, view=view), 0x3A4C0: Stub(ret=0, args=2, view=view), 0x3A20: Stub(ret=f0, args=0),
                        0x3A14: Stub(ret=ret, args=1, view=view), 0x3288C: Stub(ret=ret, args=5, view=view)},
                 note="the length then the start popped, the access warning given the start, bit 16 of $f0 set and restored around mode 1 on [start, start + length) with the count from the record"))

# ---- 0x3ab28: the DIMM name of a bit
SWAPS = [0, 0x1_0000_0000, 0x2_0000_0000, 0x3_0000_0000, M64]
ADDRS = [0, 8, 0x1_C000_0000, 0x1_FFFF_FFF8, 0x2_0000_0008, 0x4000_0000, 0x8000_0008, 0xC000_0000, 0x1_2345_6789, M64]
NS = [0, 1, 7, 8, 9, 15, 24, 31, 32, 63, 64, 0x1F8, 0x7FFF_FFFF, -1, -8, 1 << 63, 0x1_0000_0003]
for i, (swap, addr, n) in enumerate((s, a, n) for s in SWAPS for a in ADDRS for n in NS):
    add(Scenario(name="memory.format_dimm_of_bit.%d" % i, function=0x3AB28, args=(BUF, addr, n & M64), ram=RAM, regs={"gp": GP}, dev={DIMM_SWAP: swap},
                 init=[(GP - 32288, dword(DIMM_SWAP)), (GP - 31400, dword(POOL)), (GP - 30696, dword(0xC000_0000_1FC6_75F4))],
                 stubs={0x675F4: Stub(ret=0x77 + i, args=3 if n >= 0 else 4, view=view)},
                 note="a negative bit gives both DIMMs of the pair; else bit n/8 of 426 (bit 3 of the address clear) or 30 picks the DIMM of the pair"))

# ---- 0x353e8, 0x35240: the PROM text, bss and stack initializers
NODES = [0, 1, 3, 0x7F, 0x7FFF, 0x8000, 0xFFFF, 0x1_0001, M64, 0xFFFF_FFFF_8003]
for i, (node, flag, ret, mode) in enumerate((n, f, rv, m) for n in NODES for f in (0, 1, 0xFE, M64) for rv in (0, -1, 3, -(1 << 62)) for m in (0, 2)):
    off = ((node & 0xFFFF) - ((node & 0x8000) << 1)) << 33 & M64
    add(Scenario(name="memory.initialize_prom_text_data.%d" % i, function=0x353E8, args=(mode,), dev={NODE_MODE + off & M64: flag},
                 stubs={0x6B5D0: Stub(ret=node & M64, args=0), 0x11740: Stub(ret=ret & M64, args=5, view=view)},
                 note="0x11740 called on the text and data range of the node the low halfword of 0x6b5d0 names, the node register's bit 0 passed; -1 when it fails"))
    add(Scenario(name="memory.initialize_prom_bss_and_stack.%d" % i, function=0x35240, args=(mode,), dev={NODE_MODE + off & M64: flag},
                 stubs={0x6B5D0: Stub(ret=node & M64, args=0), 0x11740: Stub(ret=[ret & M64, (ret + 1) & M64, 0], args=5, view=view), 0x67D4C: Stub(ret=0, args=1)},
                 note="the bss then the stack and structures range initialized, Done printed; -1 as soon as either fails"))

# ---- 0x21970: the group-wise route spreading over a random graph of entries; the bump allocator and the counter step run as SGI's code
GRAPH = BUF + 0x2000
GROUPS = BUF + 0x1600
ROUTES = BUF + 0x5000
HEAP = BUF + 0x9100
FLAG = BUF + 0x1500


def graph(r, n, linkp):
    """`n` entries of 1024 bytes: kind at +32, a byte at +36, flags at +38 and eight 16-byte links (neighbor halfword at +64, port byte at +66)."""
    img = bytearray(n * 1024)
    for k in range(n):
        e = k * 1024
        img[e + 32] = 2 if r.random() < 0.85 else r.choice([0, 1, 3])
        img[e + 36] = 0 if r.random() < 0.7 else r.choice([1, 5])
        img[e + 38:e + 40] = (r.getrandbits(16) | (1 if r.random() < 0.6 else 0) if r.random() < 0.3 else (1 if r.random() < 0.6 else 0)).to_bytes(2, "big")
        for q in range(8):
            nb = r.randrange(n) if r.random() < linkp else 0xFFFF
            img[e + 64 + 16 * q:e + 66 + 16 * q] = nb.to_bytes(2, "big")
            img[e + 66 + 16 * q] = 255 if r.random() < 0.15 else r.randrange(8)
    img[8:12] = word(n)
    return bytes(img)


r = random.Random(21970)
for i in range(60):
    n = [0, 1, 2, 3, 4, 5, 6, 8, 9, 12, 12, 7][i % 12]
    seed = [0, 1, 2, 7, 12345, (5 << 32) | 3, 0x7FFFFFFF, (0xABCD << 32) | 0x1234, 6, 3, 99, 1000][(i // 3) % 12]
    groups = b"".join(word(r.choice([-1, 0, 0, 1, 1, 2, 3])) for _ in range(n))
    flag = 0 if r.random() < 0.8 else r.getrandbits(32) | 1
    add(Scenario(name="memory.spread_routes_by_group.%d" % i, function=0x21970, args=(GRAPH, GROUPS, ROUTES, seed, HEAP), ram=RAM, regs={"gp": GP}, ret_bits=0,
                 init=[(ROUTES, b"".join(word(0x1000 + k) for k in range(n * 256))), (GRAPH, graph(r, n, 0.55 + 0.04 * (i % 10))), (GROUPS, groups),
                       (GP - 31576, dword(FLAG)), (GP - 32504, dword(M64)), (FLAG, word(flag)), (HEAP, bytes(0x1100))],
                 real=(0x2338C, 0x21914), budget=2000000, out=[(GROUPS, 4 * n + 4), (ROUTES, n * 1024 + 16), (HEAP, 0x1100)],
                 note="per group not yet done: one seeded neighbor choice per member, a breadth first spread through flagged neighbors, a second spread through unflagged ones, the route rows and roots filled"))
