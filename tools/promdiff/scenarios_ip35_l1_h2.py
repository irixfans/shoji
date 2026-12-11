"""Package ip35-l1-h2 of the IP35 PROM rebuild: the revision text and two controller table reads (0x293f4, 0x44ba4, 0x4e1b0), the
four revisions reader (0x4d4ec) in ip35/prom/src/l1.rs, and the board unit, the node-behind-port iterator, the router board maker
and the board processor records (0x44ca8, 0x51db4, 0x51e88, 0x5fddc) in ip35/prom/src/klconfig.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; locals live at different stack addresses on the two sides, so a stack address is logged as "stk".
"""
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word
from scenarios_ip35_l1_2 import ARGS, norm, stubs_flow, unpacker, view

KSEG = 0x9600000000000000
FLASH = 0xC00000001FC00000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return struct.pack(">H", v & 0xFFFF)


TBL = BUF + 0x1000
OUT = BUF + 0x2000

# ---- 0x293f4: "a.b.c" of the controller revision
for i, (node, r, vals) in enumerate([(5, 0, (1, 2, 3)), (6, 0, (0xFFFF, 0, 0x7FFFFFFF)), (7, 4, (-1, -2, -3)), (8, -5, (9, 9, 9)),
                                     (M64, M64, (0, 0, 0)), (1 << 40, 0x7FFFFFFF, (4, 5, 6))]):
    def read(m, a, r=r, vals=vals):
        for p, v in zip(a[1:4], vals):
            m.model.write(p, word(v & 0xFFFFFFFF))
        return r
    add(Scenario(name="l1.format_controller_version.%d" % i, function=0x293F4, args=(node, OUT), ram=RAM, regs={"gp": GP}, out=[(OUT, 16)],
                 init=[(OUT, b"\xAA" * 16), (GP - 31496, dword(FLASH + 0x6EFA8))],
                 stubs={0x63008: Stub(ret=read, args=4, view=lambda m, a: (a[0],)), 0x675F4: Stub(ret=0, args=5)},
                 note="the three numbers formatted into the buffer and 0, or an empty string and the negative answer"))

# ---- 0x44ba4: the table of code 3 from any controller
CASES = [(3, 20, 0, None, (0x41, 0x77)), (-5, 20, 0, None, (0, 0)), (3, -1, 0, None, (0, 0)), (3, 20, 5, None, (0, 0)),
         (3, 20, -1, None, (0, 0)), (3, 20, 0, "fail", (0, 0)), (0, 0, 0, None, (0xFFFF0000, 0x7FFFFFFF))]
for i, node in enumerate((0, 0x23, M64, 1 << 40)):
    for j, (e, n, poll, unpack, words) in enumerate(CASES):
        add(Scenario(name="l1.read_any_controller_id.%d.%d" % (i, j), function=0x44BA4, args=(node, OUT), ram=RAM, out=[(OUT, 16)],
                     init=[(OUT, b"\xAA" * 16)],
                     stubs=stubs_flow(e, n, poll, unpacker(words, unpack == "fail"), {0x68F48: Stub(ret=0, args=2, view=lambda m, a: ("stk", a[1]))}),
                     note="the request table for the node, the failure codes -100, -103 and -112, the second word stored"))

# ---- 0x4e1b0: the rate code of a controller
for i, (num, fld) in enumerate(ARGS):
    for j, (e, n, poll, unpack, words) in enumerate([(3, 20, 0, None, (0, 0)), (3, 20, 0, None, (1, 0)), (3, 20, 0, None, (0x80000000, 0)),
                                                     (-5, 20, 0, None, (0, 0)), (3, -1, 0, None, (0, 0)), (3, 20, 5, None, (0, 0)),
                                                     (3, 20, -1, None, (0, 0)), (3, 20, 0, "fail", (0, 0))]):
        add(Scenario(name="l1.read_rate_code.%d.%d" % (i, j), function=0x4E1B0, args=(TBL, num, fld), ram=RAM,
                     stubs=stubs_flow(e, n, poll, unpacker(words, unpack == "fail")),
                     note="400 when the first word is zero, else 600; the controller address from the two arguments; the failure codes"))

# ---- 0x4d4ec: four revisions
def triples(numbers, fields, values, r):
    def f(m, a):
        for p, vs in zip(a[1:4], (numbers, fields, values)):
            for k, v in enumerate(vs):
                m.model.write(p + 4 * k, word(v & 0xFFFFFFFF))
        return r
    return f


for i, (numbers, fields, values, r) in enumerate([
        ((1, 2, 3, 4), (5, 6, 7, 8), (38, 54, 1, 2), 0), ((10, 20, 30, 40), (1, 2, 3, 4), (10, 20, 30, 40), 0),
        ((0x3FF, 0, 5, 7), (0x3F, 1, 2, 3), (54, 54, 38, 38), 0), ((1, 1, 1, 1), (2, 2, 2, 2), (38, 38, 38, 38), 0),
        ((1, 2, 3, 4), (5, 6, 7, 8), (54, 0, 0, 54), 0), ((9, 9, 9, 9), (9, 9, 9, 9), (0xFFFFFFFF, 0x80000000, 37, 39), 0),
        ((1, 2, 3, 4), (5, 6, 7, 8), (38, 54, 1, 2), -100), ((1, 2, 3, 4), (5, 6, 7, 8), (38, 54, 1, 2), -103),
        ((1, 2, 3, 4), (5, 6, 7, 8), (38, 54, 1, 2), -112)]):
    add(Scenario(name="l1.read_four_revisions.%d" % i, function=0x4D4EC, args=(TBL, OUT, OUT + 0x10, OUT + 0x20, OUT + 0x30), ram=RAM,
                 out=[(OUT, 0x40)], init=[(OUT, b"\x5A" * 0x40)],
                 stubs={0x4D2F4: Stub(ret=triples(numbers, fields, values, r), args=4, view=lambda m, a: (a[0],)),
                        0x4E2C8: Stub(ret=lambda m, a: 0x12340000 + (((a[0] << 8) ^ (a[1] << 4) ^ a[2]) & 0xFFFFFFFF), args=3)},
                 note="values 38 and 54 become 78 and 67, each triple is packed to a halfword stored through its pointer; the error returned as it is"))

# ---- 0x44ca8: the unit of a board record
REC = BUF + 0x3000
COMP = BUF + 0x3100
for i, (rec, comp, flag, byte24) in enumerate([(0, 0, 0, 0), (REC, 0, 0, 0), (REC, COMP, 1, 0x33), (REC, COMP, 0, 0x33), (REC, COMP, 0xFE, 0xF3),
                                               (REC, COMP, 0xFF, 0xF3), (REC, COMP, 2, 0x80)]):
    add(Scenario(name="klconfig.board_unit.%d" % i, function=0x44CA8, args=(rec,), ram=RAM,
                 init=[(REC + 32, half(0xFFF5)), (COMP + 2, bytes([flag])), (COMP + 24, bytes([byte24]))],
                 stubs={0x5F778: Stub(ret=comp, args=2)},
                 note="-1 for no record or no component; the record's halfword when bit 0 is set, else the component's byte"))

# ---- 0x51db4: the next node behind a port
ENT = BUF + 0x20000


def entries(spec):
    """init items for {index: (type, flags38, {port: neighbour})}; unused links are 0xFFFF."""
    init = []
    for k, (typ, fl, links) in spec.items():
        b = bytearray(1024)
        b[32] = typ
        b[38:40] = half(fl)
        for p in range(10):
            b[48 + 16 * p:50 + 16 * p] = half(0xFFFF)
        for p, n in links.items():
            b[48 + 16 * p:50 + 16 * p] = half(n)
        init.append((ENT + (k << 10), bytes(b)))
    return init


ROUTER = {1: (2, 0, {1: 4, 2: 5, 3: 6, 5: 3, 8: 7}), 2: (2, 1, {1: 4}), 3: (2, 0, {1: 9}), 4: (1, 0, {}), 5: (1, 0, {}), 6: (2, 0, {}),
          7: (1, 0, {}), 8: (1, 0, {}), 9: (2, 0, {}), 10: (2, 0, {1: 4, 2: 0xFFFF, 3: 5})}
SPEC = {0: (1, 0, {1: 1, 2: 2, 3: 4, 4: 3, 5: 0xFFFF, 6: 10, 7: 8, 8: 6})}
SPEC.update(ROUTER)
for i, (port, state) in enumerate([(1, -1), (1, 0), (1, 3), (1, 7), (1, 8), (1, 9), (1, -2), (1, -3), (1, 0x7FFFFFFF), (1, M64 & 0xFFFFFFFF),
                                   (2, -1), (2, -2), (3, -1), (4, -1), (4, -2), (4, 5), (5, -1), (6, -1), (6, 0), (7, -1), (7, 6), (8, -1),
                                   (8, 3), (8, 0xF), (0, -1), (9, -1)]):
    st = state & 0xFFFFFFFF
    add(Scenario(name="klconfig.next_node_behind_port.%d" % i, function=0x51DB4, args=(ENT, 0, port, OUT), ram=RAM + [(ENT, ENT + 0x4000)],
                 out=[(OUT, 8)], init=entries(SPEC) + [(OUT, word(st) + b"\xAA" * 4)],
                 note="the node at a port: given once; a router's nodes by port, resumed after the port in the state word; none at the end"))
for i, (index, port, state) in enumerate([(10, 1, -1), (10, 1, 1), (10, 1, 2), (10, 2, -1), (10, 3, -1), (3, 1, -1), (3, 1, 0)]):
    add(Scenario(name="klconfig.next_node_behind_port.r%d" % i, function=0x51DB4, args=(ENT, index, port, OUT), ram=RAM + [(ENT, ENT + 0x4000)],
                 out=[(OUT, 8)], init=entries(SPEC) + [(OUT, word(state & 0xFFFFFFFF) + b"\xAA" * 4)],
                 note="the same from other entries"))

# ---- 0x51e88: a router board record
GPS = FLASH + 0x6EFA8
SRC = BUF + 0x3200
for i, (rec, flags, code, id_) in enumerate([(0, 0, 51, 0x44), (REC, 0, 50, 0x45), (REC, 1, 50, 0x46), (REC, 0, 51, 0x47), (REC, 1, 52, 0x48),
                                             (REC, 0, 0x132, 0x49), (REC, 1, 0xFF, M64), (REC, 0, 52, 1 << 40)]):
    add(Scenario(name="klconfig.make_router_board.%d" % i, function=0x51E88, args=(0x1234, id_, SRC, code), ram=RAM, regs={"gp": GP},
                 out=[(REC, 0x40)],
                 init=[(REC, b"\xAA" * 0x40), (SRC + 6, half(flags)), (SRC + 8, dword(0x1122334455667788)), (SRC + 161, b"\x9C"),
                       (SRC + 162, half(0xFE01)), (GP - 28944, dword(GPS))],
                 stubs={0x54A90: Stub(ret=rec, args=1), 0x54568: Stub(ret=0x77, args=2, view=lambda m, a: (a[0], norm(m, a[1:2])[0])),
                        0x51C74: Stub(ret=0, args=4), 0x67D4C: Stub(ret=0, args=1)},
                 note="the record's fields from the entry, the refinement for any code but 50, the record added; a message when none can be taken"))

# ---- 0x5fddc: the board processor records
WIN = 0x9200000001800000
DIR = 0x3000


def cpu_records(name, node, half_, link, lo, hi, board, local=0x10005):
    n = (local if node == M64 else node)
    n = (n & 0xFFFF) - 0x10000 if n & 0x8000 else n & 0xFFFF
    base = KSEG + ((n << 33) & M64)
    off = 0x200000 if half_ else 0
    add(Scenario(name="klconfig.build_board_cpu_records.%s" % name, function=0x5FDDC, args=(node, half_), ram=RAM + [(base, base + 0x8000)],
                 regs={"gp": GP},
                 init=[(GP - 32680, dword(WIN)), (GP - 28888, dword(GPS)), (base + 0x2048, dword(DIR)), (base + DIR + 20, word(link))],
                 dev={WIN + ((n << 33) & M64) + off + 64: lo, WIN + ((n << 33) & M64) + off + 72: hi},
                 stubs={0x6B5D0: Stub(ret=local, args=0), 0x5442C: Stub(ret=board, args=2), 0x54170: Stub(ret=0, args=4),
                        0x680CC: Stub(ret=0, args=2)},
                 note="the board record found from the node's table, then a processor record for each non-zero register of the side; -1 with a message without one"))


for i, (node, h, link, lo, hi, board) in enumerate([(3, 0, 0x4000, 5, 6, 0x5000), (3, 1, 0x4000, 5, 0, 0x5000), (4, 0, 0x4000, 0, 7, 0x5000),
                                                    (5, 5, 0x4000, 0, 0, 0x5000), (6, 0, 0, 1, 1, 0x5000), (7, 1, 0x4000, 1, 1, 0),
                                                    (M64, 0, 0x4000, 2, 3, 0x5000), (M64, 2, -0x2000, 2, 3, 0x5000), (0x7F, 0x100000000, 0x4000, 9, 9, 0x5000),
                                                    (0, 0, 0x4000, 0x8000000000000000, 1, 0x5000)]):
    cpu_records("%d" % i, node, h, link, lo, hi, board)
