"""Package ip35-l1-2 of the IP35 PROM rebuild: the controller table requests in ip35/prom/src/l1.rs (0x4d2f4, 0x4e6cc,
0x5354c, 0x5358c, 0x53ddc, 0x53df0).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; locals live at different stack addresses on the two sides, so a stack address is logged as "stk".
"""
import struct

from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return struct.pack(">H", v & 0xFFFF)


def norm(m, a):
    return tuple("stk" if STACK_TOP - STACK_SIZE <= x <= STACK_TOP else x for x in a)


def view(n):
    return lambda m, a: norm(m, a[:n])


TBL = BUF + 0x1000
OUT = BUF + 0x2000
SRC = BUF + 0x3000
DST = BUF + 0x4000
ANY = 0x0FFFF000


def u32(m, a):
    return struct.unpack(">I", bytes(m.model.read(a, 4)))[0]


def unpacker(words, fail=False):
    """0x63b24: the first word at a[3] (and the second at a[5]) as given; a negative answer when asked."""
    def f(m, a):
        if fail:
            return M64 - 4
        m.model.write(a[3], word(words[0]))
        m.model.write(a[5], word(words[1]))
        return 0
    return f


def stubs_flow(e, n, poll, unpack, extra=None, stack_word=False, unpack_args=6):
    s = {0x64198: Stub(ret=0, args=2, view=view(2)), 0x640F4: Stub(ret=e, args=2, view=view(2)),
         0x63E78: Stub(ret=n, args=7, view=lambda m, a: norm(m, a[:7]) + ((u32(m, m.r(29) + 4),) if stack_word else ())),
         0x63D38: Stub(ret=poll, args=5, view=lambda m, a: norm(m, a[:4]) + (u32(m, a[4]),)),
         0x63E18: Stub(ret=0, args=2, view=view(2)), 0x63B24: Stub(ret=unpack, args=unpack_args, view=view(6))}
    s.update(extra or {})
    return s


ARGS = [(0, 0), (1, 5), (0x3FF, 0x3F), (0x123, 0x2A), (0x20000, 0x41), (M64, M64), (1 << 40, 7), (0x7F, 0x80)]

# ---- 0x4e6cc
for i, (num, fld) in enumerate(ARGS):
    first = ((num & 0x3FF) << 6) | (fld & 0x3F)
    for j, (e, n, poll, unpack, words) in enumerate([
            (3, 20, 0, None, (first, 0x77)), (3, 20, 0, None, (first ^ 0x40, 0x78)), (3, 20, 0, None, (first ^ 1, 0x79)),
            (-5, 20, 0, None, (0, 0)), (3, -1, 0, None, (0, 0)), (3, 20, 5, None, (0, 0)), (3, 20, -1, None, (0, 0)),
            (3, 20, 0, "fail", (0, 0)), (0, 0, 0, None, (first | 0xFFFF0000, 0x7FFFFFFF))]):
        add(Scenario(name="l1.read_id_checked.%d.%d" % (i, j), function=0x4E6CC, args=(TBL, num, fld, OUT), ram=RAM,
                     out=[(OUT, 16)], init=[(OUT, b"\xAA" * 16)],
                     stubs=stubs_flow(e, n, poll, unpacker(words, unpack == "fail"),
                                      {0x680CC: Stub(ret=0, args=1)}),
                     note="the request address from the two fields, the three failure codes, the answer's second word stored, a warning when the first word names another controller"))

# ---- 0x53df0
for i, (num, fld) in enumerate(ARGS):
    for j, (r, w, packed) in enumerate([(0, 0x11, 0x1234), (0, 0xFFFFFFFF, M64), (-100, 0, 5), (-103, 1, 6), (-112, 2, 7), (M64 - 1, 3, 8)]):
        def read_id(m, a, r=r, w=w):
            m.model.write(a[3], word(w))
            return r
        add(Scenario(name="l1.read_packed_revision.%d.%d" % (i, j), function=0x53DF0, args=(TBL, num, fld),
                     stubs={0x4E6CC: Stub(ret=read_id, args=4, view=view(3)), 0x4E2C8: Stub(ret=packed, args=3)},
                     note="0x4e6cc's error is returned as it is; else the three values go to 0x4e2c8"))

# ---- 0x5354c
for i, (src, dst) in enumerate([(SRC, DST), (SRC + 8, DST + 0x100), (SRC + 3, DST + 0x20)]):
    add(Scenario(name="l1.init_one_node_list.%d" % i, function=0x5354C, args=(src, dst), ram=RAM, out=[(dst, 1100)],
                 init=[(dst, bytes((k * 5 + i) & 0xFF for k in range(1100)))], stubs={0x64BE8: Stub(ret=0, args=3)},
                 note="the head points at the node 1056 bytes in, whose link is cleared, and the 24 bytes at +32 are copied to +1088"))

# ---- 0x53ddc
for i, (st, a1, flag) in enumerate([(DST, 0, 0), (DST + 8, 5, 1), (DST + 0x10, M64, 0x1FF), (DST + 0x18, 1 << 40, M64)]):
    add(Scenario(name="l1.init_request_state.%d" % i, function=0x53DDC, args=(st, a1, flag), ram=RAM, out=[(st, 8)],
                 init=[(st, b"\xCC" * 8)], note="the word at +0 and halfword at +6 cleared, the byte at +4 the third argument"))

# ---- 0x5358c
for i, pid in enumerate((0, 1, 0x7F, M64, 0x80000000, 1 << 40)):
    for j, (e, n, poll, unpack) in enumerate([(2, 30, 0, 0), (-5, 30, 0, 0), (2, -1, 0, 0), (2, 30, 4, 0), (2, 30, -1, 0), (2, 30, 0, -1)]):
        add(Scenario(name="l1.set_partition_id.%d.%d" % (i, j), function=0x5358C, args=(TBL, pid), ram=RAM,
                     stubs=stubs_flow(e, n, poll, M64 if unpack else 0, stack_word=True), note="the request carries the partition id's low 32 bits; the failure codes -100, -103, -112"))

# ---- 0x4d2f4
REG = 0x9000000034000000
for i, ident in enumerate((0, 1, 5, 0xFFFE, 0x7F)):
    reg = (REG + (((ident if ident < 0x8000 else ident - 0x10000) << 33) & M64)) & M64
    for j, (value, via68, e, n, poll, unpack) in enumerate([
            (0x8000, 0, 2, 20, 0, 0), (0x4000, 0, 2, 20, 0, 0), (0x1000, 0, 2, 20, 0, 0), (0x1000, 1, 2, 20, 0, 0),
            (0x0000, 0, -7, 20, 0, 0), (0x8000, 0, 2, -1, 0, 0), (0x8000, 0, 2, 20, 9, 0), (0x8000, 0, 2, 20, 0, -1),
            (0xF123, 0, 2, 20, 0, 0)]):
        def unpack4(m, a, bad=bool(unpack), ident=ident):
            if bad:
                return M64 - 4
            sp = m.r(29)
            ptrs = [a[3], a[5], a[7]] + [struct.unpack(">Q", bytes(m.model.read(sp + o, 8)))[0] for o in (8, 24, 40, 56, 72)]
            for k, p in enumerate(ptrs):
                m.model.write(p, word((ident * 77 + k * 0x4141 + (k // 2) * 0x1F7) & 0xFFFFFFFF if k % 2 == 0 else 0x30 + k))
            return 0
        add(Scenario(name="l1.read_four_id_triples.%d.%d" % (i, j), function=0x4D2F4, args=(TBL + 0x100, OUT, OUT + 0x20, OUT + 0x40), ram=RAM,
                     out=[(OUT, 0x60)], init=[(OUT, b"\x5A" * 0x60), (TBL + 0x100, half(ident))], dev={reg: [value]},
                     stubs=stubs_flow(e, n, poll, unpack4, {0x68BA0: Stub(ret=via68, args=1)}, unpack_args=8),
                     note="the controller address depends on the node's register type bits; four words split into number and field"))
