"""Package ip35-l1-h1 of the IP35 PROM rebuild: three controller request routines in ip35/prom/src/l1.rs (0x1da84, 0x24ef0,
0x44a10).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; locals live at different stack addresses on the two sides, so a stack address is logged as "stk".
"""
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, word
from scenarios_ip35_l1_2 import ANY, norm, stubs_flow, view

PLATFORM_ID = 0x9000000014000000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


TBL = BUF + 0x1000
REC = BUF + 0x2000
OUT = BUF + 0x3000
NAME = BUF + 0x4000

# ---- 0x1da84: the NIC transfer for a node
STALE = 0xFFFFFFFF80C0FFEE


def claim(e, stale):
    """0x640f4: gives `e`; for a table in the stack, leaves the word after it (SGI's stale one) as `stale`."""
    def f(m, a):
        if a[0] > 0xFFFFFFFF00000000 or 0x7F000000 <= a[0] < 0x80000000 or m.r(29) - 4096 <= a[0] <= m.r(29) + 4096:
            m.model.write(a[0] + 1464, word(stale))
        return e
    return f


for i, (flags, node, local, cls, reg, e, ret, stale) in enumerate([
        (0x800, 5, 5, 0, 0x4000, 3, 0, 0), (0x800, 5, 5, 1, 0x1000, 3, 0, 0), (0x800, 5, 6, 1, 0x1000, 3, 0, 0),
        (0x800, 5, 6, 1, 0x4000, 3, 0x77, 0), (0x800, 5, 6, 0, 0x1000, 3, 0, 0x1234), (0x800, 5, 6, 0, 0x1000, 3, 9, 0x80000001),
        (0x800, 5, 6, 0, 0x4000, 3, 0, 0x55), (0x7FF, 5, 5, 0, 0x4000, 3, 0, 0), (0x0, 5, 6, 1, 0, 3, 0, 0),
        (0xFFFFFFFFFFFFF7FF, 5, 5, 1, 0, 3, 0, 0), (0x800, 5, 6, 1, 0x1000, -1, 0, 0), (0x800, 5, 5, 0, 0x1000, -9, 0, 0),
        (0x1800, M64, M64, 0, 0xF000, 0, M64, 0), (0x800, 5, 6, 1, 0x1FFF, 0, 5, 0)]):
    add(Scenario(name="l1.run_nic_transfer_for_node.%d" % i, function=0x1DA84, args=(REC, node, flags), ram=RAM, dev={PLATFORM_ID: [reg]},
                 init=[(REC, dword(0x1111) + dword(0x2222333344445555))],
                 stubs={0x68BA0: Stub(ret=cls, args=1), 0x6B5D0: Stub(ret=local, args=0), 0x3AD4: Stub(ret=TBL, args=0),
                        0x503BC: Stub(ret=0, args=3, view=lambda m, a: norm(m, a[:3])),
                        0x640F4: Stub(ret=claim(e, stale), args=2, view=lambda m, a: norm(m, a[:1]) + (a[1],)),
                        0x500A8: Stub(ret=ret, args=4, view=lambda m, a: (norm(m, a[:1])[0], a[1], a[2], a[3])),
                        0x63E18: Stub(ret=0, args=2, view=view(2))},
                 note="bit 11 of the flags, this node or another, the platform ID type, the classifier and the word after the table that decide the mode; -1 or 1 when no entry"))

# ---- 0x24ef0: the hash of the name in the table of code 4, any controller
def text_unpacker(fail):
    def f(m, a):
        if fail:
            return M64 - 4
        m.model.write(a[3], b"serial\0")
        return 0
    return f


for i, (node, arg) in enumerate([(0, 0), (5, 0x30), (M64, 1 << 40), (0x7F, 0x80000000)]):
    for j, (e, n, poll, unpack) in enumerate([(3, 20, 0, 0), (-5, 20, 0, 0), (3, -1, 0, 0), (3, 20, 4, 0), (3, 20, -1, 0), (3, 20, 0, -1)]):
        for k, (length, hashed) in enumerate(((6, 0x1122334455667788), (0x80000001, M64), (0, 0))):
            if k and j:
                continue
            extra = {0x503BC: Stub(ret=0, args=3, view=lambda m, a: norm(m, a[:3])), 0x675A0: Stub(ret=length, args=1, view=view(1)),
                     0x63B24: Stub(ret=text_unpacker(bool(unpack)), args=4, view=view(4)),
                     0x42E30: Stub(ret=hashed, args=2, view=lambda m, a: (norm(m, a[:1])[0], a[1] & 0xFFFFFFFF))}
            add(Scenario(name="l1.read_any_name_hash.%d.%d.%d" % (i, j, k), function=0x24EF0, args=(node, arg, OUT), ram=RAM,
                         out=[(OUT, 8)], init=[(OUT, b"\xAA" * 8)],
                         stubs=stubs_flow(e, n, poll, 0, extra, unpack_args=4),
                         note="the hash of the answer's string stored through the third argument; 1 on any failure, else 0"))

# ---- 0x44a10: the command 0x1004 + n with a short name


def sent_name(m, a):
    return norm(m, a[:8]) + (struct.unpack(">Q", bytes(m.model.read(m.r(29), 8)))[0],)


for i, (name, n) in enumerate([(b"", 0), (b"abc", 1), (b"123456789012", 5), (b"1234567890123", 5), (b"x" * 40, 0), (b"ok", 0x7000), (b"a", 0xFFFF),
                               (b"zz", M64), (b"n", 1 << 40)]):
    for j, (e, nn, poll, unpack) in enumerate([(3, 20, 0, 0), (-5, 20, 0, 0), (3, -1, 0, 0), (3, 20, 4, 0), (3, 20, -1, 0), (3, 20, 0, -1)]):
        if len(name) > 12 and j:
            continue
        extra = {0x675A0: Stub(ret=len(name), args=1, view=lambda m, a: (a[0],)), 0x63E78: Stub(ret=nn, args=8, view=sent_name),
                 0x63B24: Stub(ret=M64 - 4 if unpack else 0, args=2, view=view(2))}
        add(Scenario(name="l1.send_name_command.%d.%d" % (i, j), function=0x44A10, args=(TBL, NAME, n), ram=RAM,
                     init=[(NAME, name + b"\0")], stubs=stubs_flow(e, nn, poll, 0, extra),
                     note="a name over 12 characters is refused with -103 before any request; the command code is the halfword 0x1004 + n; -100, -103, -112; a positive poll goes on"))
