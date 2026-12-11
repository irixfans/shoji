"""Package ip35-router-h1 of the IP35 PROM rebuild: the router port status save (0xb1ec), the route distribution (0x22bdc), the
vector status text (0x27b70), the node id write (0x27c20) and the remote node programming (0x27c90) in ip35/prom/src/router.rs.

The Rust retires other counts than SGI's, so these scenarios do not require the same count. Vector register accesses, the
guard and the printers are stubs that log their arguments; the status text routines and the nibble helpers run as SGI's code.
"""
import random

from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return (v & 0xFFFF).to_bytes(2, "big")


POOL = 0xC000_0000_1FC7_6FA8
TABLE = 0xC000_0000_1FC6_CAF8
POOL_HI = 0xC000_0000_1FC7_EFA8
LOW_POOL = 0xC000_0000_1FC6_EFA8


def stack_or(x):
    return "stack" if STACK_TOP - STACK_SIZE <= x < STACK_TOP else x


ENTRIES = tuple(range(0x27BA8, 0x27C20, 12))


# ---- 0x27b70: the status text by code, through the table of routines (one entry is this routine's own return)

for i, code in enumerate([-10, -4, -1, 0, -11, 1, 0x7FFFFFF7 - 0x10, -0x8000_0000, 0x7FFFFFF6, -7]):
    add(Scenario(name="router_h1.vector_status_text.%d" % i, function=0x27B70, args=(code & M64,), ram=RAM, regs={"gp": GP},
                 init=[(GP - 31504, dword(TABLE)), (GP - 31496, dword(POOL)), (GP - 31512, dword(LOW_POOL))], real=ENTRIES,
                 note="a code inside the table runs its entry in our place (the -4 entry is the return), else the undefined text"))


# ---- 0x27c20: replace bits 39:32 of vector register 0x600000

def vec_read(fail, word_value):
    def f(m, a):
        if not fail:
            m.model.write(a[3], dword(word_value))
        return fail & M64
    return f


for i, (rfail, wfail, old, new) in enumerate([(0, 0, 0xABCD_EF12_3456_789A, 0x5A), (0, 0, 0xFFFF_FFFF_FFFF_FFFF, 0), (-5, 0, 0, 7),
                                              (0, -6, 0x1122_3344_5566_7788, 0x1FF), (0, 0, 0x0000_00FF_0000_0000, 0xFF)]):
    add(Scenario(name="router_h1.set_remote_node_id.%d" % i, function=0x27C20, args=(0x0F00 + i, new), ram=RAM, regs={"gp": GP},
                 init=[(GP - 32448, dword(0xFFFFFF00FFFFFFFF))],
                 stubs={0x5875C: Stub(ret=vec_read(rfail, old), args=4, view=lambda m, a: a[:3]), 0x58714: Stub(ret=wfail & M64, args=4)},
                 note="the read, the bits 39:32 replaced by the id (not masked), the write, and each failing access's code"))


# ---- 0x27c90: program a remote chip with its node number

PRINT_ARGS = {7264: 1, 7320: 2, 7360: 1, 7392: 1, 7424: 1, 7440: 0}
NODE_A, NODE_B = 0x9200_0000_0180_0000, 0x9200_0000_01A0_0000


def program_case(tag, nasid, route_fail=0, id_fail=0):
    base = BUF + 0x100
    add(Scenario(name="router_h1.program_remote_node.%s" % tag, function=0x27C90, args=(nasid & M64, 0x4321), ram=RAM, regs={"gp": GP},
                 init=[(GP - 31496, dword(POOL)), (GP - 32680, dword(NODE_A)), (GP - 32536, dword(NODE_B))], ret_bits=0,
                 stubs={0x680CC: Stub(ret=0x77, args=3, view=lambda m, a: a[:1 + PRINT_ARGS[a[0] - POOL]]),
                        0x6B5D0: Stub(ret=3, args=0), 0x274B8: Stub(ret=route_fail & M64, args=3),
                        0x27C20: Stub(ret=id_fail & M64, args=2), 0x27B70: Stub(ret=POOL + 0x40 + 8 * (route_fail | id_fail & 0xF), args=1)},
                 note="the node range warning, the port offsets, the node id, each failure's text and the register marks"))


program_case("ok", 5)
program_case("zero", 0)
program_case("top", 127)
program_case("warn", 128)
program_case("warn_far", 300)
program_case("offsets_fail", 9, route_fail=-3)
program_case("id_fail", 9, id_fail=-4)


# ---- 0x22bdc: set the routes between every node record and the others

RECS, TBL = BUF + 0x1000, BUF + 0x3000
FLAG = BUF + 0x7000
PRINT_FMT = {22112: 1, 22176: 5}


def route_records(layout, count=None):
    """layout: (type, id, neighbour) per record, 1,024 bytes each; the count word is at +8 of the first."""
    out = bytearray(1024 * len(layout))
    for i, (t, ident, nb) in enumerate(layout):
        o = i * 1024
        out[o + 32] = t
        out[o + 34:o + 36] = half(ident)
        out[o + 48:o + 50] = half(nb)
    out[8:12] = word(len(layout) if count is None else count)
    return bytes(out)


def trace(routes):
    def f(m, a):
        return routes.get((a[3], a[4]), 0x21)
    return f


def distribute_case(tag, layout, residue=0, modulus=2, debug=0, routes=None, count=None):
    add(Scenario(name="router_h1.distribute_route_info.%s" % tag, function=0x22BDC,
                 args=(RECS, 0x1111, TBL, 0x2222, 0x3333, residue, modulus), ram=RAM, regs={"gp": GP},
                 init=[(GP - 31608, dword(POOL_LOW)), (GP - 31536, dword(FLAG)), (FLAG, word(debug)), (RECS, route_records(layout, count)),
                       (TBL, bytes(range(256)) * 2)],
                 out=[(RECS, 1024 * len(layout)), (TBL, 512)], real=(0x20E6C, 0x27484),
                 stubs={0x21368: Stub(ret=trace(routes or {}), args=8), 0x20E8C: Stub(ret=0, args=7),
                        0x218DC: Stub(ret=0, args=2, view=lambda m, a: a[:2]), 0x67D4C: Stub(ret=0, args=6)},
                 note="the node records whose id has the remainder, the routes to every node, the table nibbles and each failure"))


POOL_LOW = 0xC000_0000_1FC6_EFA8 - 0x5000
NODES = [(1, 0, 2), (1, 5, 3), (2, 0, 0), (2, 0, 1), (1, 4, 2)]
distribute_case("two_nodes", NODES, residue=0, modulus=2, routes={(0, 1): 0x231, (0, 0): 0, (0, 4): 0x12, (4, 1): 0x300, (4, 0): 0x1, (4, 4): 0})
distribute_case("odd_nodes", NODES, residue=1, modulus=2, debug=1, routes={(1, 0): 0x1, (1, 1): 0x2, (1, 4): 0x302})
distribute_case("trace_fails", NODES, residue=0, modulus=2, routes={(0, 0): 0xF0})
distribute_case("trace_fails_later", NODES, residue=0, modulus=2, routes={(0, 4): 0xF0})
distribute_case("no_neighbour", [(1, 0, -1), (2, 0, 0)], residue=0, modulus=3)
distribute_case("neighbour_not_router", [(1, 0, 0), (1, 1, 1), (2, 0, 0)], residue=0, modulus=3)
distribute_case("other_node_dangling", [(1, 0, 2), (1, 3, -1), (2, 0, 0)], residue=0, modulus=3)
distribute_case("no_match", NODES, residue=3, modulus=7)
distribute_case("empty", NODES, count=0)


# ---- 0xb1ec: save a router's port registers

def guard(fail):
    def f(m, a):
        m.model.write(a[1], dword(0x5A5A))
        return fail
    return f


def chip_read(reg0, fails):
    def f(m, a):
        k = getattr(m.model, "reads", 0)
        m.model.reads = k + 1
        if k == 0:
            m.model.write(a[4], dword(reg0))
            return fails.get(0, 0) & M64
        r = fails.get(k, 0)
        if not r:
            m.model.write(a[4], dword(0xD00D_0000 + k))
        return r & M64
    return f


SAVE = BUF + 0x2000


def save_case(tag, reg0=0, fails=None, fail_guard=0):
    add(Scenario(name="router_h1.save_router_port_status.%s" % tag, function=0xB1EC, args=(0x31, 0x4321, SAVE), ram=RAM, ret_bits=0,
                 init=[(SAVE, bytes(range(1, 97)))], out=[(SAVE, 96)], real=(0x58948,),
                 stubs={0x6B934: Stub(ret=guard(fail_guard), args=2, view=lambda m, a: (a[1] - a[0],)), 0x6B99C: Stub(ret=0, args=1),
                        0x1663C: Stub(ret=chip_read(reg0, fails or {}), args=5, view=lambda m, a: a[:4]),
                        0x680CC: Stub(ret=0, args=2, view=lambda m, a: a[:1 + (a[0] == POOL_HI + 10368)])},
                 note="the clear, the port registers read unless register 0 marks the port, and the failure codes left in the words"))


save_case("all_ports")
save_case("some_skipped", reg0=(1 << 36) | (1 << 40) | (1 << 50))
save_case("first_fails", fails={0: -5})
save_case("port_fails", fails={3: -7, 8: -2})
save_case("exception", fail_guard=1)
