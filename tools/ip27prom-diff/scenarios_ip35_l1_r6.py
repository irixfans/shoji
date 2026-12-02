"""Package ip35-l1-r6 of the IP35 PROM rebuild: four controller request routines in ip35/prom/src/l1.rs (0x53688, 0x53968,
0x57290, 0x57700).

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs, except the copy and fill routines 0x53968 sends its packets with; a stack address is logged as "stk".
"""
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, word
from scenarios_ip35_l1_2 import ARGS, norm, stubs_flow, view


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


TBL = BUF + 0x1000
OUT = BUF + 0x2000
IO = BUF + 0x3000
NODES = BUF + 0x4000

FLOWS = [(3, 20, 0, 0), (-5, 20, 0, 0), (3, -1, 0, 0), (3, 20, 4, 0), (3, 20, -1, 0), (3, 20, 0, -1)]

# ---- 0x53688: command 0x1006 to the controller (number, field), with one word
for i, (num, fld) in enumerate(ARGS):
    for j, (e, n, poll, unpack) in enumerate(FLOWS):
        add(Scenario(name="l1.set_controller_partition_id.%d.%d" % (i, j), function=0x53688,
                     args=(TBL, num, fld, (M64, 0x1234, 1 << 40, 0x80000000, 7, 0, 0x7F, 5)[i]), ram=RAM,
                     stubs=stubs_flow(e, n, poll, M64 if unpack else 0, stack_word=True, unpack_args=2),
                     note="the request address from the two fields, the word's low 32 bits on the stack; failure codes -100, -103, -112"))


# ---- 0x57290: the one word of the table of code 9
def word_unpacker(value, fail):
    def f(m, a):
        if fail:
            return M64 - 4
        m.model.write(a[3], word(value))
        return 0
    return f


for i, (num, fld) in enumerate(ARGS):
    for j, (e, n, poll, unpack) in enumerate(FLOWS):
        for k, value in enumerate((0x12345678, 0x80000001, 0)):
            if k and j:
                continue
            add(Scenario(name="l1.read_table_9_word.%d.%d.%d" % (i, j, k), function=0x57290, args=(TBL, num, fld), ram=RAM,
                         stubs=stubs_flow(e, n, poll, word_unpacker(value, bool(unpack)), unpack_args=4),
                         note="the answer's one word, sign-extended, or the failure code -100, -103 or -112"))


# ---- 0x57700: the hash of the name in the table of code 4
def name_unpacker(fail):
    def f(m, a):
        if fail:
            return M64 - 4
        m.model.write(a[3], b"name\0")
        return 0
    return f


for i, (num, fld) in enumerate(ARGS):
    for j, (e, n, poll, unpack) in enumerate(FLOWS):
        for k, (length, hashed) in enumerate(((4, 0x1122334455667788), (0x80000001, M64), (0, 0))):
            if k and j:
                continue
            extra = {0x3AD4: Stub(ret=TBL + 0x40, args=0), 0x675A0: Stub(ret=length, args=1, view=view(1)),
                     0x42E30: Stub(ret=hashed, args=2, view=lambda m, a: (norm(m, a[:1])[0], a[1] & 0xFFFFFFFF))}
            add(Scenario(name="l1.read_name_hash.%d.%d.%d" % (i, j, k), function=0x57700, args=(num, fld, OUT), ram=RAM,
                         out=[(OUT, 8)], init=[(OUT, b"\xAA" * 8)],
                         stubs=stubs_flow(e, n, poll, name_unpacker(bool(unpack)), extra, unpack_args=4),
                         note="the hash of the answer's string stored through the third argument; 1 on any failure, else 0"))


# ---- 0x53968: a chain of request records sent in packets of at most 118 bytes
def chain(specs):
    """Records of 400 bytes each: link at +0, flags at +37, the length halfword at +32 then bytes."""
    blob = bytearray(400 * len(specs))
    for k, (length, flags) in enumerate(specs):
        at = 400 * k
        link = NODES + 400 * (k + 1) if k + 1 < len(specs) else 0
        blob[at:at + 8] = struct.pack(">Q", link)
        blob[at + 37] = flags
        blob[at + 32:at + 34] = struct.pack(">H", length)
        for b in range(2, min(length, 340)):
            blob[at + 32 + b] = (k * 37 + b * 5 + 1) & 0xFF
    return bytes(blob)


def sent(m, a):
    return (a[0], a[1], norm(m, (a[2],))[0], a[3], a[4], bytes(m.model.read(a[2], a[3])))


for i, specs in enumerate([[(0, 0)], [(5, 0x80)], [(118, 0x81)], [(119, 0x00)], [(120, 0x83)], [(236, 0x80), (3, 0x00)],
                           [(237, 0x80), (0, 0x80), (300, 0x00)], [(2, 0x85), (117, 0x80)], [(10, 0xFF)]]):
    for j, fails in enumerate((None, 0, 1, 2)):
        refuse = (lambda m, a, f=fails: (-3 if m.state.setdefault("n", 0) == f else 0, m.state.update(n=m.state["n"] + 1))[0]) if fails is not None else 0
        add(Scenario(name="l1.send_request_chain.%d.%d" % (i, j), function=0x53968, args=(0x111, 0x222, IO, NODES), ram=RAM,
                     init=[(NODES, chain(specs)), (IO, dword(TBL) + dword(0x1FF00003))], real=(0x64BE8, 0x58948),
                     stubs={0x534B0: Stub(ret=refuse, args=5, view=sent)},
                     note="a header and up to 118 bytes a packet; -1 as soon as a packet is refused, else 0"))
for i, node in enumerate((0, 0)):
    add(Scenario(name="l1.send_request_chain.empty.%d" % i, function=0x53968, args=(1, 2, IO, 0), ram=RAM,
                 init=[(IO, dword(TBL) + dword(1))], real=(0x64BE8, 0x58948), stubs={0x534B0: Stub(ret=0, args=5)},
                 note="no records: nothing sent, 0"))
