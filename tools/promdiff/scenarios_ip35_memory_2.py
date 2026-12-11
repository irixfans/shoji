"""Package memory-2 of the IP35 PROM rebuild: the alternating check, the RAM pattern test, the memory range set-up, the record sum check and the self-test start in ip35/prom/src/memory.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Every callee is a stub; the pattern routines run over RAM, or over device addresses whose reads come back wrong where a scenario says so.
"""
import itertools
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword
from scenarios_ip35_memory1 import BIG, DATA, FAULTS, REC, r64, stubs, view


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


# ---- 0x10784: the alternating check
r = random.Random(10784)


def alt_image(even, odd, n, flips=()):
    words = []
    for k in range(n):
        w = even if (k & 1) == 0 else odd
        for idx, x in flips:
            if idx == k:
                w ^= x
        words.append(w)
    return b"".join(dword(w) for w in words)


CASES = [  # (words, flips, mask, max, deadline)
    (4, (), M64, 9, 0), (8, (), M64, 9, 0), (1, (), M64, 9, 0), (0, (), M64, 9, 0), (3, (), M64, 9, 0), (5, (), M64, 9, 0), (4, ((0, 1),), M64, 9, 0),
    (8, ((1, 1 << 63),), M64, 9, 0), (8, ((2, 0xF0), (5, 0x1)), M64, 9, 0), (8, ((2, 0xF0), (5, 0x1)), M64, 2, 0), (8, ((2, 0xF0), (5, 0x1)), M64, 1, 0),
    (8, ((3, 0xF0),), 0xF, 9, 0), (8, ((3, 0xF0),), 0xF0, 9, 0), (8, ((3, 7),), M64, 9, 4), (8, ((3, 7),), M64, 0, 0), (8, ((3, 7),), M64, -1, 0),
    (8, ((0, 1), (1, 1), (2, 1), (3, 1)), M64, 9, 0), (8, ((0, 1), (1, 1), (2, 1), (3, 1)), M64, 3, 0), (8, (), M64, 9, 3), (8, (), M64, 9, [0, 1]),
    (6, ((5, 5),), M64, 9, 0), (5, ((4, 5),), M64, 9, 0), (8192, (), M64, 9, 0), (8200, (), M64, 9, [0, 0, 6]), (8200, ((8192, 3), (8199, 9)), M64, 9, 0),
    (8200, ((0, 3), (8199, 9)), M64, 9, [0, 7]), (16400, ((1, 4),), M64, 9, 0), (8192, ((8191, 4),), M64, 9, 0),
]
for i, (n, flips, mask, mx, deadline) in enumerate(CASES):
    even, odd = r64(r), r64(r)
    add(Scenario(name="memory2.verify_alternating.%d" % i, function=0x10784, args=(DATA, DATA + 8 * n, even, odd, mask, REC, mx), ram=BIG, budget=600000,
                 init=[(DATA, alt_image(even, odd, n + 8, flips))], out=[(REC, 0x60)], stubs=stubs(deadline=deadline),
                 note="each bad doubleword reported (the record, the read again, the mark register, the node words), a count against the limit, the deadline polled after each report and each block"))
for i, f in enumerate(FAULTS):
    add(Scenario(name="memory2.verify_alternating.fault.%d" % i, function=0x10784, args=(DATA, DATA + 0x40, 1, 2, M64, REC, 5), ram=BIG, out=[(REC, 0x60)], stubs=stubs(fault=f),
                 note="a bus error: reported through the record and -1 returned"))

# ---- 0x10df8: the RAM pattern test; the device window reads back what was written except where a word is listed as bad
WIN = 0x9200_0000_0300_0000
BAD = {WIN + 0x08: 0x10, WIN + 0x18: 1 << 63, WIN + 0x20: 0xFF, WIN + 0x38: 0x1, WIN + 0x40: 0x100}


def dev_store(m, a, w, v):
    m.state[a] = v


def dev_read(m, a, w):
    return m.state.get(a, 0) ^ BAD.get(a, 0)


for i, (n, p1, p2, mask, mx, deadline) in enumerate([
        (0, 5, 6, M64, 9, 0), (8, 5, 6, M64, 9, 0), (0x40, 5, 6, M64, 9, 0), (0x48, 0, M64, M64, 9, 0), (0x40, 5, 6, 0xF0, 9, 0), (0x40, 5, 6, 0x0F, 9, 0),
        (0x40, 5, 6, M64, 2, 0), (0x40, 5, 6, M64, 1, 0), (0x40, 5, 6, M64, 0, 0), (0x40, 5, 6, M64, 9, 3), (0x40, 5, 6, M64, 9, [0, 0, 1]), (0x40, 5, 6, 1 << 63, 9, 0),
        (-8, 5, 6, M64, 9, 0), (0x44, 7, 8, M64, 9, 0)]):
    add(Scenario(name="memory2.ram_pattern_test.dev.%d" % i, function=0x10DF8, args=(WIN, WIN + n, p1, p2, mask, REC, mx), ram=BIG, budget=600000,
                 dev_default=dev_read, on_dev_write=dev_store, out=[(REC, 0x60)], stubs=stubs(deadline=deadline),
                 note="each word written with the first pattern and read back, then the second; a word that reads back wrong under the mask is reported, counted against the limit, with the deadline polled after each report"))
r = random.Random(10)
for i, (n, deadline) in enumerate([(0, 0), (8, 0), (0x100, 0), (0x10000, 0), (0x10008, 0), (0x10010, [0, 0, 5]), (0x20000, 0), (0x1FFF8, [0, 4]), (0x1FFFD, 0), (0x10001, 0)]):
    add(Scenario(name="memory2.ram_pattern_test.ram.%d" % i, function=0x10DF8, args=(DATA, DATA + n, r64(r), r64(r), M64, REC, 9), ram=BIG, budget=900000,
                 out=[(DATA, min(max(n, 0) + 64, 0x20100)), (REC, 0x60)], stubs=stubs(deadline=deadline),
                 note="the second pattern left in every doubleword, the range walked in 64 KiB blocks with the deadline polled after each"))
for i, f in enumerate(FAULTS):
    add(Scenario(name="memory2.ram_pattern_test.fault.%d" % i, function=0x10DF8, args=(DATA, DATA + 0x40, 1, 2, M64, REC, 5), ram=BIG, out=[(REC, 0x60)], stubs=stubs(fault=f),
                 note="a bus error: reported through the record and -1 returned"))

# ---- 0x11740: the memory range set-up
POOL = 0xC000_0000_1FC7_6FA8
CTX = BUF + 0x700


def fmt_view(m, a):
    a = view(m, a)
    return a[:4] if a[0] == POOL + 17608 else a[:1]


def rng_stubs(local, r32, r3288):
    return {0x6B5D0: Stub(ret=local, args=0), 0x67D4C: Stub(ret=0, args=4, view=fmt_view), 0x32E38: Stub(ret=r32, args=6, view=view), 0x3288C: Stub(ret=r3288, args=5, view=view),
            0x5C2C0: Stub(ret=0, args=3), 0x116C0: Stub(ret=0, args=3), 0x58948: Stub(ret=0, args=3), 0x3084: Stub(ret=0, args=0), 0x55B34: Stub(ret=0, args=2)}


COMBOS = list(itertools.product((0, 3, 0x7F), (0, 0x1000, 0x1_FFFF_F000), (0, 0xA8 << 56), (0, 1, 0x1000, 0x1001, 0x4000), (0, 1, 2), (0, 1), (0, 1, 0xF0)))
for i, (node, low, top, length, mode, local_same, reg) in enumerate(random.Random(11740).sample(COMBOS, 150)):
    addr = top | (node << 33) | low
    regaddr = 0x9200_0000_01FE_0000 + (node << 33)
    add(Scenario(name="memory2.initialize_memory_range.%d" % i, function=0x11740, args=(BUF + 0x680, addr, length, CTX, mode), ram=RAM, dev={regaddr: [reg, reg]},
                 stubs=rng_stubs(node if local_same else node ^ 1, 0, 0),
                 note="the node register's bit 0 set while the range is set up and put back; a remote node's first page skipped at a 4 GiB multiple; the directory test, the clears and the memory test in order, none of the tests in mode 2"))
for i, (r32, r3288, mode) in enumerate([(-1, 0, 0), (-5, 0, 1), (0, -1, 0), (0, -2, 1), (3, 4, 0), (-1, -1, 0), (-1, 0, 2), (0, -1, 2), (1 << 63, 0, 0), (0, 1 << 63, 0)]):
    add(Scenario(name="memory2.initialize_memory_range.fail.%d" % i, function=0x11740, args=(BUF + 0x680, (5 << 33) | 0x1000, 0x2000, CTX, mode), ram=RAM, dev={0x9200_0000_01FE_0000 + (5 << 33): [0, 0]},
                 stubs=rng_stubs(5, r32, r3288),
                 note="a negative result of the directory test or the memory test ends the set-up with -1 and the register bit still set; mode 2 skips both"))

# ---- 0x2d89c: the record sum
r = random.Random(2)
for i in range(24):
    body = bytes(r.getrandbits(8) for _ in range(63))
    s = sum(body) & 0xFF
    last = [s, s, s, (s + 1) & 0xFF, s ^ 0x80, 0, 0xFF, s, (s - 1) & 0xFF][i % 9]
    if i >= 18:
        body = bytes([0xFF] * 63) if i & 1 else bytes(63)
        last = (sum(body) & 0xFF) ^ (i & 2)
    add(Scenario(name="memory2.check_record_sum.%d" % i, function=0x2D89C, args=(BUF + 0x100,), ram=RAM, init=[(BUF + 0x100, body + bytes([last]))], ret_bits=32,
                 note="1 when the byte at +63 equals the low byte of the sum of the 63 before it"))

# ---- 0x30cd4: the self-test start
for i, (addr, verbose, limit, r568) in enumerate(itertools.product((0, 1 << 30, 3 << 31, 5 << 33 | (2 << 31) | (1 << 30), 0x7F << 33, M64), (0, 1, 0x100), (0, 5, -1, 100), (0, 5, 6, -1, 100))):
    add(Scenario(name="memory2.run_memory_self_test.%d" % i, function=0x30CD4, args=(addr, verbose, limit), ret_bits=64,
                 stubs={0x680CC: Stub(ret=0, args=1), 0x568F4: Stub(ret=r568, args=5)},
                 note="the banner when asked, then the node, bits 32:31, bit 30 and the limit handed to the self-test; 0 when its count is not negative nor above the limit, else -1"))
