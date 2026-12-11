"""Package ip35-router-r5 of the IP35 PROM rebuild: the route entry setter, the stride table, the link mask and two byte
routines in ip35/prom/src/router.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
The nibble routines run as SGI's code; the route extender and the two print routines are stubs.
"""
import random
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return struct.pack(">H", v & 0xFFFF)


POOL = 0xC000_0000_1FC6_EFA8
DEBUG, COUNT, TAB = BUF + 0x1100, BUF + 0x1200, BUF + 0x3000

# ---- 0x26e04, 0x270ac: two bytes
for i, (a, b) in enumerate([(0, 0), (1, 1), (0x80, 0x80), (1, 2), (0xFF, 0), (0, 0xFF)]):
    add(Scenario(name="router.first_bytes_equal.%d" % i, function=0x26E04, args=(BUF + 0x40,), ram=RAM,
                 init=[(BUF + 0x40, bytes([a, b]))], note="1 when the first two bytes are equal"))
for i, junk in enumerate([b"\x00\x00\x55\x66", b"\xff\xff\xff\xff", b"\x12\x34\x56\x78"]):
    add(Scenario(name="router.clear_first_two_bytes.%d" % i, function=0x270AC, args=(BUF + 0x40,), ram=RAM, ret_bits=0,
                 init=[(BUF + 0x40, junk)], out=[(BUF + 0x40, 4)], note="the first two bytes cleared, the rest kept"))

# ---- 0x23184: running products of per-record counts
rng = random.Random(0x23184)
for i, n in enumerate([0, 1, 2, 3, 5, 8, -1, -9, 2, 4]):
    words = b"".join(word(rng.choice([0x20, 0x30, 0x20, 0x00, 0x25, 0xFFFFFFFF, rng.getrandbits(32)])) for _ in range(80))
    add(Scenario(name="router.compute_strides.%d" % i, function=0x23184, args=(BUF + 0x2000,), ram=RAM, ret_bits=0, regs={"gp": GP},
                 init=[(GP - 31576, dword(COUNT)), (GP - 31536, dword(TAB)), (COUNT, word(n)), (TAB, words), (BUF + 0x2000, b"\xA5" * 64)],
                 out=[(BUF + 0x2000, 64)], note="out[0] is 1, then running products of the counts of words with bits 5:4 equal to 2"))

# ---- 0x233cc: the link mask
REC = BUF + 0x4000
for i in range(24):
    rng = random.Random(0x233CC + i)
    data = bytearray(rng.getrandbits(8) for _ in range(4096))
    for r in range(4):
        data[r * 1024] = rng.choice([2, 2, 2, 1, 0])
        if rng.random() < 0.7:
            data[r * 1024 + 8:r * 1024 + 16] = bytes(8) if rng.random() < 0.3 else data[8:16]
        if rng.random() < 0.7:
            data[r * 1024 + 6:r * 1024 + 8] = half(rng.choice([0x0100, 0x0100, 0x0200, 0x0F00, 0]))
        for j in range(8):
            data[r * 1024 + 144 - 16 * j:r * 1024 + 146 - 16 * j] = half(rng.choice([-1, 0, 1, 2, 3, 3, 0x7FFF]) if rng.random() < 0.9 else rng.getrandbits(16))
            if rng.random() < 0.7:
                data[r * 1024 + 147 - 16 * j] &= 0xEF
    for r in range(4):
        data[r * 1024 + 6:r * 1024 + 8] = data[6:8] if rng.random() < 0.7 else data[r * 1024 + 6:r * 1024 + 8]
    add(Scenario(name="router.link_mask.%d" % i, function=0x233CC, args=(REC, i % 4), ram=RAM, init=[(REC, bytes(data))],
                 note="a bit for each link whose far record is a router with another id word, the same nibble and the flag clear"))

# ---- 0x20e8c: the route entry setter
OUTR, OUTE = BUF + 0x2000, BUF + 0x2100
NODES = 6


def nibbles(n, rng):
    v = 0
    for k in range(n):
        v |= rng.randrange(1, 8) << (4 * k)
    return v


def entry_word(rng):
    return word(rng.choice([15, 15, 15, 0, 1, 2, 3, 4, 5, 6, 7, rng.getrandbits(32)]))


def packed_word(rng):
    w = 0
    for k in range(8):
        w |= (15 if rng.random() < 0.6 else rng.randrange(0, 8)) << (4 * k)
    return word(w)


def build_records(rng):
    data = bytearray(NODES * 1024)
    for r in range(NODES):
        o = r * 1024
        data[o + 32] = rng.choice([1, 2, 2, 2])
        data[o + 34:o + 36] = half(rng.choice([0x0080, 0x00A5, 0x0102, 0x0185, 0x0001, 0x7F7F, 0xFF80]))
        data[o + 36] = rng.choice([0, 0, 1])
        data[o + 40:o + 48] = dword(rng.getrandbits(64))
        data[o + 64:o + 72] = dword(rng.getrandbits(64))
        for j in range(8):
            e = o + 48 + 16 * j
            data[e:e + 2] = half(rng.randrange(NODES))
            data[e + 2] = rng.randrange(0, 8)
        for t in range(72, 584, 4):
            data[o + t:o + t + 4] = entry_word(rng)
        for t in range(584, 648, 4):
            data[o + t:o + t + 4] = entry_word(rng)
        for t in range(196, 704, 4):
            if rng.random() < 0.8:
                data[o + t:o + t + 4] = packed_word(rng)
    return bytes(data)


for i in range(40):
    rng = random.Random(0x20E8C + i)
    recs = build_records(rng)
    n = [0, 1, 2, 3, 4, 5, 6][i % 7] if i % 7 else rng.choice([0, 1, 2])
    route = nibbles(n, rng)
    target = rng.choice([rng.randrange(0, 128), rng.randrange(128, 400), 0x85, 0x1A5])
    node = rng.randrange(NODES)
    debug = i % 2
    long_form = (i // 2) % 2
    rev, end = (OUTR if i % 3 else 0), (OUTE if i % 5 else 0)
    add(Scenario(name="router.set_route_entries.%d" % i, function=0x20E8C, args=(BUF + 0x8000, node, target, route, rev, end, long_form, 0x77),
                 ram=RAM, ret_bits=0, regs={"gp": GP},
                 init=[(GP - 31560, dword(POOL)), (GP - 31536, dword(DEBUG)), (DEBUG, word(debug)), (BUF + 0x8000, recs), (OUTR, b"\xA5" * 16), (OUTE, b"\xA5" * 16)],
                 out=[(BUF + 0x8000, NODES * 1024), (OUTR, 16), (OUTE, 16)],
                 real=(0x27444, 0x27484, 0x20E6C),
                 stubs={0x58268: Stub(ret=lambda m, a: ((a[1] << 4) | (a[0] & 0xF)) & M64, args=2), 0x67D4C: Stub(ret=0, args=8, view=lambda m, a: a[:7] if a[0] == POOL + 17472 else a), 0x680CC: Stub(ret=0, args=8, view=lambda m, a: a[:6] if a[0] == POOL + 17528 else a)},
                 note="the table entry for the target set where unset, reported where it differs, along the hops of the route"))

# ---- 0x21368: the route ports between two records
RECS, NEXT, USED, IDS = BUF + 0xA000, BUF + 0x2000, BUF + 0x4000, BUF + 0x5000
FLAG, SHIFTP, POOL2 = BUF + 0x1300, BUF + 0xC000, 0xC000_0000_1FC7_0000
M16 = 0xFFFF


def make_trace(i):
    rng = random.Random(0x21368 + i)
    recs = bytearray(NODES * 1024)
    for r in range(NODES):
        o = r * 1024
        recs[o + 32] = rng.choice([1, 2, 2])
        recs[o + 34:o + 36] = half(rng.choice([0x0080, 0x00A5, 0x0102, 0x0185, 0x0001, 0x0100, 0xFF80]))
        recs[o + 38:o + 40] = half(rng.randrange(4))
        recs[o + 193] = rng.choice([1, 1, 2])
        for p in range(0, 9):
            e = o + 48 + 16 * p
            recs[e:e + 2] = half(rng.choice([(r + 1) % NODES, (r + 1) % NODES, -1, rng.randrange(NODES)]))
            recs[e + 2] = rng.randrange(0, 9)
    flag_one = i % 3 == 0
    recs[20:24] = word(1 if flag_one else rng.choice([0, 2]))
    if flag_one:
        recs[178] = 1 if i % 6 else 2
        recs[146] = 7
        recs[114] = rng.choice([5, 5, 4])
    nxt = bytearray(NODES * 256 * 4)
    a, b = rng.randrange(NODES), rng.randrange(NODES)
    for cur in range(NODES):
        for dst in range(NODES):
            v = (cur + 1) % NODES if rng.random() > 0.1 else rng.choice([dst, -1])
            nxt[(cur * 256 + dst) * 4:(cur * 256 + dst) * 4 + 4] = word(v)
    return rng, bytes(recs), bytes(nxt), a, b


for i in range(48):
    rng, recs, nxt, a, b = make_trace(i)
    if i % 8 == 7:
        b = a
    c, d = rng.randrange(NODES), rng.randrange(NODES)
    flag_word = i % 2
    debug = (i // 2) % 2
    add(Scenario(name="router.trace_route_ports.%d" % i, function=0x21368, args=(BUF + 0xA000, a, b, c, d, NEXT, USED, IDS), ram=RAM,
                 regs={"gp": GP}, budget=400000,
                 init=[(GP - 31576, dword(FLAG)), (FLAG, word(flag_word)), (GP - 31528, dword(SHIFTP)), (SHIFTP + 7244, word(rng.choice([7, 5, 3, 8]))),
                       (GP - 31536, dword(DEBUG)), (DEBUG, word(debug)), (GP - 31560, dword(POOL)), (GP - 31608, dword(POOL2)), (RECS, recs),
                       (NEXT, nxt), (USED, bytes(rng.getrandbits(8) for _ in range(160))), (IDS, b"\xA5" * 1200)],
                 out=[(USED, 160), (IDS, 1200), (RECS, 32)],
                 stubs={0x67D4C: Stub(ret=0, args=2, view=lambda m, x: x[:1] if x[0] == POOL2 + 21920 else x[:2]), 0x218DC: Stub(ret=0, args=2), 0x23368: Stub(ret=0, args=1)},
                 note="the ports along the route between two records, the used-port bits and ids stored, and a fixed route for one board arrangement"))

# The fixed routes: the third byte of the records picked by the entry port of the first hop and the far port of the last.
for k, (v114, port_c, port_d) in enumerate([(4, 2, 0), (4, 3, 0), (4, 4, 0), (4, 5, 0), (4, 6, 0), (5, 2, 2), (5, 2, 3), (5, 2, 4), (4, 4, 3)]):
    rng, recs, nxt, a, b = make_trace(3 * (100 + k))
    c, d = 1, 2
    recs = bytearray(recs)
    recs[a * 1024 + 114], recs[a * 1024 + 178], recs[a * 1024 + 146] = v114, 1, 7
    recs[20:24] = word(1)
    recs[c * 1024 + 50], recs[d * 1024 + 50] = port_c, port_d
    add(Scenario(name="router.trace_route_ports.fixed.%d" % k, function=0x21368, args=(BUF + 0xA000, a, b, c, d, NEXT, USED, IDS), ram=RAM,
                 regs={"gp": GP}, budget=400000,
                 init=[(GP - 31576, dword(FLAG)), (FLAG, word(1)), (GP - 31528, dword(SHIFTP)), (SHIFTP + 7244, word(7)),
                       (GP - 31536, dword(DEBUG)), (DEBUG, word(0)), (GP - 31560, dword(POOL)), (GP - 31608, dword(POOL2)), (RECS, bytes(recs)),
                       (NEXT, nxt), (USED, bytes(160)), (IDS, b"\xA5" * 1200)],
                 out=[(USED, 160), (IDS, 1200)],
                 stubs={0x67D4C: Stub(ret=0, args=2), 0x218DC: Stub(ret=0, args=2), 0x23368: Stub(ret=0, args=1)},
                 note="the fixed route for the board arrangement whose record has port 6 far port 7, port 8 far port 1 and port 4 far port 4 or 5"))
