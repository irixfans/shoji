"""Package ip35-router4-h7 of the IP35 PROM rebuild: the router id assignment walk (0x237d0) in ip35/prom/src/router.rs.

The Rust has its own frame and spills, so these scenarios do not require SGI's instruction count. The queue, bitmap, link mask
and id difference routines run as SGI's code; the print and error routines are stubs that log their arguments. The router
tables are random but small and built so that the walk ends: a record 0 hub on router 1, routers 1 to 5 and one more hub.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return (v & 0xFFFF).to_bytes(2, "big")


POOL = 0xC000_0000_1FC6_EFA8
RECS, DATA, FLAGW, TAB, STEPS_A, STEPS_B = BUF + 0x2000, BUF + 0x6000, BUF + 0x5000, BUF + 0x5100, BUF + 0x5400, BUF + 0x5440
GPINIT = [(GP - 31560, dword(POOL)), (GP - 31576, dword(FLAGW)), (GP - 31536, dword(TAB)), (GP - 31528, dword(DATA))]
N = 7
PRINT_ARGS = {12880: 1, 13024: 0}


def print_view(m, a):
    return a[:2]


def error_view(m, a):
    return a[:1 + PRINT_ARGS.get(a[0] - POOL, 1)]


def graph(rng, start_id, express, passthru, flags_ok=True):
    """Seven records of 1024 bytes: 0 a hub on router 1, 1 to 5 routers, 6 a hub; the links of each router are paired back
    when both ends have room, with random port bytes and a link flag byte whose bit 4 skips the link."""
    recs = bytearray(N * 1024)
    for r in range(N):
        o = r * 1024
        recs[o + 32] = 1 if r in (0, 6) else 2
        recs[o + 34:o + 36] = half(rng.choice([0xFFFF, 0, 4, 0x20, 0x41, 0x80, rng.randrange(256)]))
        recs[o + 40:o + 48] = dword(rng.choice([0, 0, 1, 2]))
        fl = (rng.getrandbits(3) << 12) | (rng.getrandbits(4) << 8)
        if r in express:
            fl |= 1
        if r in passthru:
            fl |= 2
        recs[o + 38:o + 40] = half(fl)
        for k in range(8):
            e = o + 64 + 16 * k
            recs[e:e + 2] = b"\xff\xff"
            recs[e + 2] = rng.randrange(8)
            recs[e + 3] = rng.choice([0, 0, 0, 0x10, 0x40, 0x30])
    recs[8:12] = word(N)
    recs[0 * 1024 + 48:0 * 1024 + 50] = half(1)
    recs[1 * 1024 + 34:1 * 1024 + 36] = half(start_id)
    for r in range(1, 6):
        slots = list(range(8))
        rng.shuffle(slots)
        for k in slots[:rng.randrange(2, 6)]:
            far = rng.choice([x for x in range(1, 7) if x != r] + [0xFFFF])
            e = r * 1024 + 64 + 16 * k
            recs[e:e + 2] = half(far)
            if far < N and far in range(1, 6) and rng.random() < 0.8:
                back = far * 1024 + 64 + 16 * rng.randrange(8)
                recs[back:back + 2] = half(r)
                recs[back + 2] = k
                recs[e + 2] = (back - far * 1024 - 64) // 16
    return recs


def steps(rng):
    return b"".join(word((rng.choice([0, 1, 2, 3, 4, 6, 8]) << 8) | rng.getrandbits(8)) for _ in range(10))


def case(seed, tag, count=N, flag=0, dbg=0, start_id=0xFFFF, express=(), passthru=(), index=0, shift=4, note=""):
    rng = random.Random(0x237D0 + seed)
    recs = graph(rng, start_id, express, passthru)
    recs[8:12] = word(count)
    table = b"".join(word(rng.choice([0, 0x100, 0x200, 0x300, 0x400, 0x500])) for _ in range(90))
    add(Scenario(name="router4_h7.assign_router_ids.%s" % tag, function=0x237D0, args=(RECS, index, STEPS_A, STEPS_B), ram=RAM, regs={"gp": GP},
                 init=GPINIT + [(DATA + 7240, word(dbg)), (DATA + 7244, word(shift)), (FLAGW, word(flag)), (TAB, table),
                                (STEPS_A, steps(rng)), (STEPS_B, steps(rng)), (RECS, bytes(recs))],
                 out=[(RECS, N * 1024)], real=(0x23578, 0x23550, 0x2353C, 0x234FC, 0x23470, 0x234AC, 0x233CC, 0x236B4),
                 stubs={0x67D4C: Stub(ret=0, args=2, view=print_view), 0x680CC: Stub(ret=0, args=2, view=error_view),
                        0x24178: Stub(ret=0, args=4)},
                 note=note))


CASES = [
    # seed, DisableExpress word, debug word, start router id, express routers, pass-through routers, id shift
    (105, 2, 1, 0xffff, (2, 4, 5), (3,), 1),
    (60, 0, 1, 0xffff, (1, 4), (), 1),
    (114, 0, 0, 0x0, (2, 4), (3,), 2),
    (32, 0, 0, 0xffff, (1, 5), (), 2),
    (25, 1, 0, 0xffff, (2,), (1, 3), 1),
    (3, 0, 0, 0x0, (), (), 3),
    (7, 0, 0, 0x40, (2, 4, 5), (2, 4, 5), 3),
    (11, 1, 1, 0x40, (3,), (2, 4), 0),
    (20, 3, 0, 0x0, (3, 4), (1, 3, 4), 3),
]
for seed, flag, dbg, sid, express, passthru, shift in CASES:
    case(seed, str(seed), flag=flag, dbg=dbg, start_id=sid, express=express, passthru=passthru, shift=shift,
         note="the id walk: the start router's id, the link and pass-through chain, the three id rules, the hub ids and the checks")
case(900, "no_records", count=0, flag=1, note="DisableExpress set and no records to search: the start router keeps the id it is given")
