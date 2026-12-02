"""Package ip35-router-r8 of the IP35 PROM rebuild: the port connection check (0x241ac), the port dimension assignment (0x245b8) and
the log entry store (0x26454) in ip35/prom/src/router.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count. The record tables
are random but small (four records, so links meet), with the print and error routines as stubs that log their arguments; the link
maker and the id difference run as SGI's code.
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
POOL2 = 0xC000_0000_1FC7_6FA8
RECS, DATA, DIMS, SEEN, WEIGHT, LOG = BUF + 0x2000, BUF + 0x6000, BUF + 0x5000, BUF + 0x5100, BUF + 0x5104, BUF + 0x4000
GPINIT = [(GP - 31560, dword(POOL)), (GP - 31608, dword(POOL2)), (GP - 31528, dword(DATA))]
N = 4
LOOPS = (11, 80)      # seeds of the second set whose chains of routers loop back on themselves and never end, in SGI's code too
# the arguments each message of 0x245b8 takes (the rest of the registers hold what the caller left)
PRINT_ARGS = {13392: 0, 13592: 1, 13464: 2, 13496: 2, 13664: 2, 13688: 2}
FORMAT_ARGS = {13528: 2}


def print_view(m, a):
    return a[:1 + PRINT_ARGS.get(a[0] - POOL, 0)]


def format_view(m, a):
    return a[1:2 + FORMAT_ARGS.get(a[1] - POOL, 0)]


def table(rng, kinds, flags, links=(0xFFFF, 0xFFFF, 0xFFFE) + tuple(range(N)) * 2):
    """`N` records of 1024 bytes of noise with a type byte at +32, an id at +34, flag bits at +38, the module halfword at +194 and
    eight 16-byte links from +64 (far record halfword, far port byte at +2, flag byte at +3), half of them paired back."""
    recs = bytearray(rng.getrandbits(8) for _ in range(N * 1024))
    for r in range(N):
        o = r * 1024
        recs[o + 32] = rng.choice(kinds)
        recs[o + 34:o + 36] = half(rng.choice([0xFFFF, 0, 0x20, 0x80, 0x100, rng.getrandbits(16)]))
        recs[o + 38:o + 40] = half(rng.choice(flags) | (rng.getrandbits(16) & 0xFF00))
        for k in range(8):
            e = o + 64 + 16 * k
            recs[e:e + 2] = half(rng.choice(links))
            recs[e + 2] = rng.choice([0, 1, 2, 3, 4, 5, 6, 7, 8, 255])
            recs[e + 3] = rng.choice([0x00, 0x10, 0x00, 0x30, 0x25, 0xE0, 0x0F])
    for r in range(N):
        for k in range(8):
            e = r * 1024 + 64 + 16 * k
            far = int.from_bytes(recs[e:e + 2], "big")
            if far < N and rng.random() < 0.5:
                back = far * 1024 + 64 + 16 * rng.choice([k, 7 - k, rng.randrange(8)])
                recs[back:back + 2] = half(r)
    return recs


# ---- 0x241ac: the connections of one router
for i in range(70):
    rng = random.Random(0x241AC + i)
    recs = table(rng, [2, 2, 2, 2, 2, 1, 3], [0, 0, 0, 1, 1, 2, 3])
    dbg = i % 3 == 0
    add(Scenario(name="router8.check_port_connections.%d" % i, function=0x241AC, args=(RECS, i % N), ram=RAM, regs={"gp": GP},
                 init=GPINIT + [(DATA + 7240, word(dbg)), (RECS, bytes(recs))], out=[(RECS, N * 1024)], real=(0x2366C,),
                 stubs={0x67D4C: Stub(ret=0, args=1), 0x680CC: Stub(ret=0, args=3), 0x24178: Stub(ret=0, args=4)},
                 note="links to routers counted good or marked, the far and near neighbours compared, a missing back link made, a wrong one reported"))

# the missing back link: record 0 reaches router 1 at slot 7 and router 2 at slot 6, router 2 reaches router 3 at slot 7, and router 1 and 3
# have nothing at slot 6; the module halfword of router 1 is what the message shows
for i, (marks, f38s) in enumerate([(0x00, (0, 0, 0, 0)), (0x00, (1, 1, 1, 1)), (0x10, (0, 0, 0, 0)), (0x00, (0, 0, 0, 1)), (0x00, (0, 0, 1, 0)), (0x00, (0, 0, 0, 2))]):
    recs = bytearray(N * 1024)
    for r in range(N):
        recs[r * 1024 + 32] = 2
        recs[r * 1024 + 38:r * 1024 + 40] = half(f38s[r])
        for k in range(8):
            recs[r * 1024 + 64 + 16 * k:r * 1024 + 66 + 16 * k] = b"\xff\xff"
    for r, slot, far in [(0, 7, 1), (0, 6, 2), (2, 7, 3)]:
        recs[r * 1024 + 64 + 16 * slot:r * 1024 + 66 + 16 * slot] = half(far)
    recs[1024 + 194:1024 + 196] = half(0x8007)
    recs[0 * 1024 + 64 + 16 * 6 + 3] = marks
    add(Scenario(name="router8.check_port_connections.link.%d" % i, function=0x241AC, args=(RECS, 0), ram=RAM, regs={"gp": GP},
                 init=GPINIT + [(DATA + 7240, word(i == 1)), (RECS, bytes(recs))], out=[(RECS, N * 1024)], real=(0x2366C,),
                 stubs={0x67D4C: Stub(ret=0, args=1), 0x680CC: Stub(ret=0, args=3), 0x24178: Stub(ret=0, args=4)},
                 note="a router reached through two ports whose neighbours lack the link between them: the link is made after a message"))

# ---- 0x245b8: the dimension of each port
for i in range(90):
    if i in (37, 61):       # chains of routers that loop back on themselves never end, in SGI's code too
        continue
    rng = random.Random(0x245B8 + i)
    recs = table(rng, [2, 2, 2, 2, 1, 3, 0, 0x12], [0, 0, 0, 1, 1, 2, 3])
    if i % 2:
        for r in range(N):
            recs[r * 1024 + 38:r * 1024 + 40] = half(rng.choice([0, 1, 2, 2, 3]))
    dims = b"".join(word(rng.choice([0, 0x40, 0x80, 0xC0, 0x42, 0x55, 0x10, 0x20, 0x41, 0x82, 0x90, 0x0A00, 0x2A40, 0xFFFFFFFF, rng.getrandbits(32)]))
                    for _ in range(9))
    dbg = i % 4 < 2
    limit = rng.choice([0, 7, 8, 9, 12, -1])
    recs[20:24] = word(limit & 0xFFFFFFFF)
    add(Scenario(name="router8.assign_port_dimensions.%d" % i, function=0x245B8, args=(RECS, i % N, DIMS, SEEN, WEIGHT), ram=RAM, regs={"gp": GP},
                 init=GPINIT + [(DATA + 7240, word(dbg)), (DATA + 7244, word(rng.choice([3, 4, 7, 31]))), (RECS, bytes(recs)), (DIMS, dims),
                                (SEEN, word(0)), (WEIGHT, word(rng.choice([0, 1, 6, 0xFFFFFFF0])))],
                 out=[(RECS, N * 1024), (DIMS, 36), (SEEN, 8)], real=(0x236B4,),
                 stubs={0x67D4C: Stub(ret=0, args=3, view=print_view), 0x675F4: Stub(ret=0, args=4, view=format_view),
                        0x24178: Stub(ret=0, args=3, view=lambda m, a: a[:3])},
                 note="links to nodes and routers, the chain through routers with bit 1, the id difference, the dimension bits and the checks after the walk"))

# ---- 0x26454: one entry added to a log
for i, (head, oldest) in enumerate([(0, 5), (0, 0), (1, 0), (126, 3), (127, 0), (127, 9), (128, 0), (200, 72), (255, 0), (5, 6), (6, 5), (0x7F, 0x7F)]):
    rng = random.Random(0x26454 + i)
    add(Scenario(name="router8.store_log_entry.%d" % i, function=0x26454, args=(LOG, LOG + 0x3000), ram=RAM, regs={"gp": GP}, ret_bits=0,
                 init=GPINIT + [(LOG, bytes([head, oldest]) + bytes(rng.getrandbits(8) for _ in range(0x1FFE))),
                                (LOG + 0x3000, bytes(rng.getrandbits(8) for _ in range(24)))],
                 out=[(LOG, 0x2000)], stubs={0x680CC: Stub(ret=0, args=2)},
                 note="a word and two doublewords stored at the slot, the slot number wrapped at 128, a message when it meets the oldest"))

# more of the same with the flag bits and links that give long chains, nonzero weights and the debug words on
for i in range(100):
    rng = random.Random(0x245B9 + i)
    recs = table(rng, [2, 2, 2, 2, 2, 1], [0, 1, 1, 0, 2], links=tuple(range(N)) * 3 + (0xFFFF,))
    for r in range(N):
        if rng.random() < 0.7:
            recs[r * 1024 + 34:r * 1024 + 36] = half(rng.choice([0, 0x20, 0x80, 0x100, 0x7F]))
        for k in range(8):
            recs[r * 1024 + 64 + 16 * k + 3] = rng.choice([0x00, 0x00, 0x10])
    dims = b"".join(word(rng.choice([0, 0x40, 0x80, 0xC0, 0x42, 0x82, 0x90, 0x0A00, 0x2A40, 0x1182, 0x1240, rng.getrandbits(32)])) for _ in range(9))
    recs[20:24] = word(rng.choice([0, 8, 9, 12]))
    if i in LOOPS:
        continue
    add(Scenario(name="router8.assign_port_dimensions.more.%d" % i, function=0x245B8, args=(RECS, i % N, DIMS, SEEN, WEIGHT), ram=RAM, regs={"gp": GP},
                 init=GPINIT + [(DATA + 7240, word(i % 3 != 0)), (DATA + 7244, word(rng.choice([3, 4, 7, 31]))), (RECS, bytes(recs)), (DIMS, dims),
                                (SEEN, word(0)), (WEIGHT, word(rng.choice([1, 6, 0xFFFFFFF0, 0x40])))],
                 out=[(RECS, N * 1024), (DIMS, 36), (SEEN, 8)], real=(0x236B4,), budget=60000,
                 stubs={0x67D4C: Stub(ret=0, args=3, view=print_view), 0x675F4: Stub(ret=0, args=4, view=format_view),
                        0x24178: Stub(ret=0, args=3, view=lambda m, a: a[:3])},
                 note="the same walk over tables with more links to routers and a nonzero weight word"))
