"""Package ip35-router-h7 of the IP35 PROM rebuild: the monitor reset command (0x38c10) and the route port offset writer
(0x274b8), in ip35/prom/src/router.rs.

Both make many calls, so the Rust does not retire SGI's instruction count. The callees are stubs that log their arguments, except the
route nibble routines and the hop adder, which run as SGI's code.
"""
import random

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, REAL_GP, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


POOL = 0xC000_0000_1FC6_EFA8


# ---- 0x274b8: the port offsets along a route
PORT_PRINT = {22848: 0, 22896: 1, 22936: 1, 22968: 2, 23008: 2, 23048: 2, 23088: 4, 23152: 1, 23176: 2, 23224: 1}
ENTRY = BUF + 0x2000


def view_port_print(m, a):
    return a[:1 + PORT_PRINT[a[0] - POOL]]


def low(route, i):
    return route & ((1 << (4 * i)) - 1) if i else 0


def port_case(tag, route, hub_slot=3, router_slot=5, ids=None, arrive=None, ports=None, read_fail=None, write_fail=None, note=""):
    """`route` has nonzero nibbles; hop i's router reports id `ids[i]` (default 0x3017), arrival port `arrive[i]` and the port bits
    `ports[i]` (default: only bit for the hop's own port set); a read of hop `read_fail` fails, a write number `write_fail` fails."""
    rng = random.Random(0x274B8 + len(tag) * 977 + route)
    n = len(hex(route)) - 2
    nib = [(route >> (4 * i)) & 0xF for i in range(n)]
    heads = {}
    for i in range(n):
        idv = (ids or {}).get(i, 0x3017)
        arr = (arrive or [rng.randrange(8) for _ in range(n)])[i]
        bits = (ports or {}).get(i, 1 << (2 * nib[i] + 35 - 32))
        heads[low(route, i)] = (rng.getrandbits(12) | (idv << 12) | (arr << 52) | (bits << 32) | (rng.getrandbits(8) << 44 & 0xF << 44)) & M64
    wr = {"n": 0}

    def read(m, a):
        key = a[0]
        if read_fail is not None and key == low(route, read_fail):
            return (-3) & M64
        m.model.write(a[3], dword(heads[key]))
        return 0

    def write(m, a):
        k = m.model.calls.setdefault("w", [0])
        k[0] += 1
        return (-5) & M64 if write_fail == k[0] else 1 if write_fail == -1 else 0

    add(Scenario(name="router_h7.write_route_port_offsets.%s" % tag, function=0x274B8, args=(route, hub_slot, router_slot), ram=RAM, regs={"gp": GP},
                 init=[(GP - 31512, dword(POOL)), (GP - 32456, dword(ENTRY)), (ENTRY, bytes(0x2200))], out=[(ENTRY + 0x1000, 0x400)],
                 real=(0x27484, 0x27444, 0x27454, 0x58268),
                 stubs={0x5875C: Stub(ret=read, args=4, view=lambda m, a: a[:3]), 0x58714: Stub(ret=write, args=4), 0x67D4C: Stub(ret=0, args=5, view=view_port_print),
                        0x680CC: Stub(ret=0, args=5, view=view_port_print), 0x27B70: Stub(ret=0x1234, args=1)},
                 note=note))


port_case("empty", 0)
port_case("one_hop", 0x3, arrive=[2], note="a single router: the first hop's entry and the hub write, no return pass")
port_case("one_hop_wrap", 0x2, arrive=[6], note="the arrival port above the hop port: the difference wraps")
port_case("two_hops", 0x52, arrive=[1, 6], note="both loops, one return step")
port_case("three_hops", 0x321, arrive=[3, 3, 7])
port_case("three_hops_b", 0x765, arrive=[0, 5, 4])
port_case("four_hops", 0x4567, arrive=[7, 2, 1, 6])
port_case("read_fails_first", 0x321, read_fail=0)
port_case("read_fails_later", 0x321, read_fail=2)
port_case("wrong_id", 0x321, ids={1: 0x3012})
port_case("wrong_id_first", 0x31, ids={0: 0x0})
port_case("port_bit_clear", 0x321, ports={2: 0})
port_case("write_fails_first_loop", 0x321, write_fail=1, arrive=[1, 2, 3])
port_case("write_fails_hub", 0x321, write_fail=3, arrive=[1, 2, 3])
port_case("write_fails_return", 0x4321, write_fail=5, arrive=[4, 3, 2, 1])
port_case("write_fails_last", 0x4321, write_fail=6, arrive=[4, 3, 2, 1])
port_case("write_fails_single_hub", 0x5, write_fail=1)


# ---- 0x38c10: the monitor reset command
RESET_PRINT = {4080: 0, 4104: 0, 4152: 0, 4168: 0}
FLASH = 0xC000_0000_1FC0_0000
TABLE = BUF + 0x4000
KINDS = (1, 2, 3, 2, 1)


def view_reset_print(m, a):
    return a[:1]


def reset_case(tag, argc=1, word=b"all\0", refuse=0, read=1, answer=b"y", discover=0, kinds=(), seen=0x0000_0000_0000_0300, note=""):
    """`word` is what the argument parser leaves in the buffer, `answer` what the prompt reads; `kinds` the type byte of each table record."""
    t = bytearray(1024 * max(len(kinds), 1) + 16)
    t[8:12] = len(kinds).to_bytes(4, "big")
    for i, k in enumerate(kinds):
        t[0x20 + 1024 * i] = k

    def parse(m, a):
        m.model.write(a[1], word)
        return 0

    def edit(m, a):
        m.model.write(a[0], answer + b"\0")
        return read

    def lookup(m, a):
        return 0x7000 + a[2]

    def regread(m, a):
        m.model.write(a[3], dword(seen))
        return 0

    add(Scenario(name="router_h7.reset_system_command.%s" % tag, function=0x38C10, args=(0x1234, argc), ram=RAM, regs={"gp": REAL_GP}, ret_bits=0,
                 init=[(TABLE, bytes(t))], patch=[(REAL_GP - FLASH - 32440, dword(TABLE))],
                 stubs={0x3C7A4: Stub(ret=parse, args=2, view=lambda m, a: a[:1]), 0x667F0: Stub(ret=lambda m, a: 0 if m.model.read(a[0], 4) == b"all\0" else 1, args=2,
                                                                                         view=lambda m, a: (m.model.read(a[0], 4), a[1])),
                        0x38BA8: Stub(ret=refuse, args=2), 0x680CC: Stub(ret=0, args=1, view=view_reset_print),
                        0x67DC8: Stub(ret=edit, args=4, view=lambda m, a: a[1:4]), 0x587A4: Stub(ret=(-1 if discover else 0) & M64, args=1),
                        0x6B5D0: Stub(ret=0, args=0), 0x5306C: Stub(ret=lookup, args=4), 0x58714: Stub(ret=0, args=4),
                        0x5875C: Stub(ret=regread, args=4, view=lambda m, a: a[:3]), 0x642B8: Stub(ret=0, args=0)},
                 note=note))


reset_case("no_argument", argc=0, note="no argument: no questions, straight to the reset")
reset_case("wrong_word", word=b"now\0")
reset_case("refused", refuse=1)
reset_case("prompt_fails", read=0)
reset_case("answer_no", answer=b"n")
reset_case("answer_yes", answer=b"y", kinds=())
reset_case("answer_capital", answer=b"Y", kinds=(1,))
reset_case("discovery_fails", discover=1, kinds=(1, 2))
reset_case("mixed_records", kinds=KINDS, note="hubs, a router, a record of another kind and a second router")
reset_case("router_only", kinds=(2,), seen=0xFFFF_0000_0000_0000)
