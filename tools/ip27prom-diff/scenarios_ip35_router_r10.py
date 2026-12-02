"""Package ip35-router-r10 of the IP35 PROM rebuild: the neighbour identification (0x26f34) in ip35/prom/src/router.rs.

The Rust retires fewer instructions than SGI's, so these scenarios do not require the same count. The chip id read, the hub
and router builders and the log append are stubs that log their arguments; the route extension runs as SGI's code.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


POOL = 0xC000_0000_1FC6_EFA8
RECS, LOG = BUF + 0x2000, BUF + 0x6000
N = 4
PRINT = {17120: 0, 17168: 2}


def view_print(m, a):
    return a[:1 + PRINT[a[0] - POOL]]


def view_entry(m, a):
    """The log entry's meaningful bytes: the index word, the route and the id (the word after the index is not written)."""
    return (a[0], m.model.read(a[1], 4), m.model.read(a[1] + 8, 16))


def ident_case(tag, seed, chip, read=0, index=2, built=None, flags=0, port=3, hub=5):
    rng = random.Random(0x26F34 + seed)
    idw = (rng.getrandbits(64) & ~(0xFFFF << 12)) | (chip << 12)
    recs = bytearray(rng.getrandbits(8) for _ in range(N * 1024))
    recs[index * 1024 + 38:index * 1024 + 40] = ((rng.getrandbits(16) & 0xFF0F) | (flags << 4)).to_bytes(2, "big")

    def chip_read(m, a):
        m.model.write(a[5], dword(idw))
        return read & M64

    built_ret = index if built is None else built
    add(Scenario(name="router10.identify_neighbour.%s" % tag, function=0x26F34, args=(RECS, 1, port, 0x0000_0000_0000_0231, LOG, 0x77AA), ram=RAM,
                 regs={"gp": GP}, init=[(GP - 31512, dword(POOL)), (RECS, bytes(recs)), (LOG, bytes(8 + 24 * 128))], out=[(RECS, N * 1024), (LOG, 8 + 24 * 128)],
                 real=(0x58268, 0x27484),
                 stubs={0x26CA4: Stub(ret=chip_read, args=6, view=lambda m, a: a[:5]), 0x26938: Stub(ret=hub, args=7, view=lambda m, a: a[:7]),
                        0x264F0: Stub(ret=built_ret & M64, args=7, view=lambda m, a: a[:7]), 0x26454: Stub(ret=0, args=2, view=view_entry),
                        0x680CC: Stub(ret=0, args=3, view=view_print)},
                 note="the chip id read at the end of the route, then a hub, a router, a repeat or an unknown chip handled"))


ident_case("read_fails", 0, 0x3017, read=-5)
ident_case("hub", 1, 0x3012)
ident_case("hub.fails", 2, 0x3012, hub=-1)
ident_case("router.new", 3, 0x3017, flags=0)
ident_case("router.new.index_zero", 4, 0x3017, index=0, flags=0)
ident_case("router.queued", 5, 0x3017, flags=1)
ident_case("router.done", 6, 0x3017, flags=2)
ident_case("router.fails", 7, 0x3017, built=-1)
ident_case("router.fails.far", 8, 0x3017, built=-7, port=8)
ident_case("unknown", 9, 0x3016)
ident_case("unknown.zero", 10, 0)
