"""Package ip35-router-r7 of the IP35 PROM rebuild: the router record helpers (link, append, search, id difference), the
port code text, the configuration error report, the foreign neighbor check and the route assignment in ip35/prom/src/router.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. Print
and string routines are stubs that log their arguments; the fill routine runs as SGI's code.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return (v & 0xFFFF).to_bytes(2, "big")


POOL = 0xC000_0000_1FC6_EFA8
POOL2 = 0xC000_0000_1FC7_6FA8
RECS, DATA, FLAGW, DBGW, NEXT, OUT = BUF + 0x8000, BUF + 0x4000, BUF + 0x1300, BUF + 0x1100, BUF + 0x2000, BUF + 0x6000
GPINIT = [(GP - 31560, dword(POOL)), (GP - 31608, dword(POOL2))]
NODES = 5


def records(rng, n, kinds=(1, 2, 2, 2, 0), ids=(0, 0x20, 0x80, 0x100, 0x180, 0xFF80, 0x7F)):
    """`n` 1024-byte records with a type byte at +32, an id at +34, flag bits at +38 and eight links at +64 (the far
    record, the port byte at +66)."""
    recs = bytearray(rng.getrandbits(8) for _ in range(n * 1024))
    for r in range(n):
        o = r * 1024
        recs[o + 32] = rng.choice(kinds)
        recs[o + 34:o + 36] = half(rng.choice(ids))
        recs[o + 36] = 0
        recs[o + 38:o + 40] = half(rng.choice([0, 1, 0x8001, 0xFFFE]))
        for k in range(8):
            e = o + 64 + 16 * k
            recs[e:e + 2] = half(rng.choice([0xFFFF, 0xFFFF, rng.randrange(n), rng.randrange(n), 0xFFFE]))
            recs[e + 2] = rng.choice([255, 255, rng.randrange(8)])
    return recs


# ---- 0x27454: the low nibbles of a route word
rng = random.Random(0x27454)
for i, (w, n) in enumerate([(0x76543210FEDCBA98, 0), (0x76543210FEDCBA98, 1), (0x76543210FEDCBA98, 5), (M64, 15), (M64, 16),
                            (0x1234, 17), (0x1234, 1 << 32), (M64, 33)] + [(rng.getrandbits(64), rng.randrange(20)) for _ in range(4)]):
    add(Scenario(name="router7.low_nibbles.%d" % i, function=0x27454, args=(w, n),
                 note="the low n nibbles of the word, nothing for 0, the shift count taken modulo 64 for 16 and more"))

# ---- 0x2366c: link two records
for i, (a, b, port) in enumerate([(0, 1, 0), (1, 3, 7), (2, 2, 4), (4, 0, 3), (3, 1, 0x1FF), (0, 4, 2)]):
    rng = random.Random(0x2366C + i)
    add(Scenario(name="router7.link_records.%d" % i, function=0x2366C, args=(RECS, a, b, port), ram=RAM, ret_bits=0,
                 init=[(RECS, bytes(rng.getrandbits(8) for _ in range(NODES * 1024)))], out=[(RECS, NODES * 1024)],
                 note="the far record, the port and bit 5 of the flags stored at the entry of each end, both ends the same record included"))

# ---- 0x24178: the configuration error message
for i, (idx, ports, text, mod) in enumerate([(0, 0x5, 0x123456, 7), (2, 0xF0, POOL + 99, 0x8001), (3, 0, 0, 0xFFFF), (1, M64, M64, 0x7FFF)]):
    add(Scenario(name="router7.report_configuration_error.%d" % i, function=0x24178, args=(RECS, idx, ports, text), ram=RAM,
                 regs={"gp": GP}, init=GPINIT + [(RECS + idx * 1024 + 194, half(mod))],
                 stubs={0x680CC: Stub(ret=0, args=4)},
                 note="the message printed with the module halfword of the record, sign-extended, and the two arguments passed on"))

# ---- 0x2572c and 0x263fc: search by key
for fn, kind, off in [(0x2572C, 2, 40), (0x263FC, 1, 64)]:
    for i in range(8):
        rng = random.Random(fn + i)
        n = [0, 1, NODES, NODES, NODES, NODES, 3, -1][i]
        recs = bytearray(rng.getrandbits(8) for _ in range(NODES * 1024))
        keys = [rng.getrandbits(64) for _ in range(NODES)]
        types = [rng.choice([kind, kind, 3 - kind, 0]) for _ in range(NODES)]
        for r in range(NODES):
            recs[r * 1024 + 32] = types[r]
            recs[r * 1024 + off:r * 1024 + off + 8] = dword(keys[r])
        recs[8:12] = word(n)
        key = [keys[min(2, NODES - 1)], keys[0], keys[NODES - 1], 0x1234, keys[1], keys[4], keys[2], keys[0]][i]
        if i == 4:      # the same key on a record of the other type, then on one of this type
            recs[2 * 1024 + 32], recs[3 * 1024 + 32] = 3 - kind, kind
            recs[3 * 1024 + off:3 * 1024 + off + 8] = dword(key)
            recs[2 * 1024 + off:2 * 1024 + off + 8] = dword(key)
        add(Scenario(name="router7.find_by_key_%x.%d" % (fn, i), function=fn, args=(RECS, key), ram=RAM,
                     init=[(RECS, bytes(recs))],
                     note="the first record of the type whose key doubleword matches, -1 when none or when the count is not positive"))

# ---- 0x2565c: append a router record
for i in range(7):
    rng = random.Random(0x2565C + i)
    cap, n = [(6, 2), (6, 0), (3, 3), (6, 5), (2, 0), (6, 1), (4, 1)][i]
    key = rng.getrandbits(64) if i % 2 else 0x1122334455667788
    recs = bytearray(rng.getrandbits(8) for _ in range(6 * 1024))
    recs[4:8], recs[8:12], recs[20:24] = word(cap), word(n), word(rng.choice([0, 7, 0xFFFFFFFF]))
    add(Scenario(name="router7.append_router_record.%d" % i, function=0x2565C, args=(RECS, key), ram=RAM,
                 init=[(RECS, bytes(recs))], real=(0x58948,), out=[(RECS, 6 * 1024)],
                 note="a free record cleared and set up as a router with unused links, both counts raised, its index returned; -1 when full"))

# ---- 0x236b4: how two router ids differ
SHIFT, DEBUG = DATA + 7244, DATA + 7240
cases = []
for fa in (0, 1):
    for fb in (0, 1):
        cases += [(fa, fb, 0x0005, 0x0005, 3, 0), (fa, fb, 0x0010, 0x0014, 3, 0), (fa, fb, 0x0010, 0x0030, 4, 1),
                  (fa, fb, 0x00F0, 0x0F0F, 4, 0), (fa, fb, 0x8003, 0x0003, 2, 1), (fa, fb, 0x0003, 0x0003, 31, 0),
                  (fa, fb, 0x0009, 0x0019, 36, 1), (fa, fb, 0x7FFF, 0x8000, 0, 0)]
for i, (fa, fb, ia, ib, shift, dbg) in enumerate(cases):
    add(Scenario(name="router7.router_id_difference.%d" % i, function=0x236B4, args=(RECS, RECS + 1024), ram=RAM, regs={"gp": GP},
                 init=GPINIT + [(GP - 31528, dword(DATA)), (SHIFT, word(shift)), (DEBUG, word(dbg)),
                                (RECS + 2, half(ia)), (RECS + 6, half(fa | 0x5550)), (RECS + 1024 + 2, half(ib)), (RECS + 1024 + 6, half(fb | 0x5550))],
                 stubs={0x67D4C: Stub(ret=0, args=2)}, ret_bits=64,
                 note="flags in bit 0 of the halfword at +6 pick the low bit mask check, the shifted difference, the shift itself or the single differing bit"))

# ---- 0x24034: the text for a port code
for i, code in enumerate([0x40, 0x41, 0x52, 0x63, 0x7E, 0x80, 0x91, 0xA2, 0xB3, 0x0000, 0x0512, 0x00F1, 0xC0AB, 0xDEC3, 0x1F20_00C2, 0xFF40_0070]):
    add(Scenario(name="router7.decode_port_code.%d" % i, function=0x24034, args=(code, BUF + 0x200), ram=RAM, regs={"gp": GP},
                 init=GPINIT, ret_bits=0,
                 stubs={0x675C8: Stub(ret=0, args=2), 0x674D8: Stub(ret=0, args=2), 0x675F4: Stub(ret=0, args=3)},
                 note="bits 7:6, 5:4 and 3:0 of the code pick the words appended; a set or other code prints its number only"))

# ---- 0x23220: routers with a neighbor in another group
for i in range(14):
    rng = random.Random(0x23220 + i)
    n = [NODES, NODES, NODES, NODES, 1, 0, 3][i % 7]
    recs = records(rng, NODES)
    recs[8:12] = word(n)
    flag, dbg = (i // 2) % 2, (i // 4) % 2
    add(Scenario(name="router7.flag_routers_with_foreign_neighbors.%d" % i, function=0x23220, args=(RECS,), ram=RAM, regs={"gp": GP},
                 init=GPINIT + [(GP - 31576, dword(FLAGW)), (FLAGW, word(flag)), (GP - 31536, dword(DBGW)), (DBGW, word(dbg)),
                                (RECS, bytes(recs))],
                 out=[(RECS, NODES * 1024)], stubs={0x67D4C: Stub(ret=0, args=2)},
                 note="byte +36 of a router set at its first link to a router whose id differs above bit 6, with a message while the debug word is set"))

# ---- 0x22e70: assign the routes
for i in range(6):
    rng = random.Random(0x22E70 + i)
    n = [NODES, NODES, 2, 1, 0, NODES][i]
    recs = records(rng, NODES, kinds=(2, 2, 2, 1, 0))
    recs[8:12] = word(n)
    dbg = i % 2
    cursor = BUF + 0x3000 + 0x100 * i
    allocs = [OUT, OUT + 0x20000]

    def alloc(m, a, allocs=allocs):
        old = int.from_bytes(m.model.read(a[1], 8), "big")
        m.model.write(a[1], (old + a[0]).to_bytes(8, "big"))
        return allocs[0] if a[0] == 0x40000 else allocs[1]

    next_rows = bytearray(rng.getrandbits(8) for _ in range(NODES * 1024))
    add(Scenario(name="router7.assign_routes.%d" % i, function=0x22E70, args=(RECS, NEXT, 0x55 + i, DATA, cursor), ram=RAM, regs={"gp": GP},
                 ret_bits=64, budget=400000,
                 init=GPINIT + [(GP - 31536, dword(DBGW)), (DBGW, word(dbg)), (RECS, bytes(recs)), (NEXT, bytes(next_rows))],
                 stubs={0x2338C: Stub(ret=alloc, args=2, view=lambda m, a: a[:1]), 0x229BC: Stub(ret=0, args=2, view=lambda m, a: a[:1] + (a[1] - BUF,)),
                        0x2270C: Stub(ret=0, args=5, view=lambda m, a: a[:3]), 0x220A8: Stub(ret=0, args=7, view=lambda m, a: a[:3] + a[4:]),
                        0x21970: Stub(ret=0, args=5, view=lambda m, a: a[:2] + a[3:]),
                        0x67D4C: Stub(ret=0, args=2, view=lambda m, a: a[:2] if a[0] == POOL2 + 21872 else a[:1])},
                 note="the two arrays taken from the allocator, the id table and next hops built for each kind, the matrix printed before and after the spread while the debug word is set"))
