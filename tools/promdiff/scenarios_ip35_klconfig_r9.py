"""Package ip35-klconfig-r9 of the IP35 PROM rebuild: the three router board adders, the clock record reader, the node register
set-up, the flagged node board adder, the laneless entry marker, the CPU pair refresh and the type 2 slot halfword setter in
ip35/prom/src/klconfig.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; one that takes a pointer into the caller's frame logs through a view, because the frames differ.
"""
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

KSEG = 0x9600000000000000
FLASH = 0xC00000001FC00000
GP_STRINGS = FLASH + 0x6EFA8          # gp - 28944 points here: the pool the warnings are formed from
TBL = BUF + 0x20000                   # 1024-byte entries
TBL_RAM = [(TBL, TBL + 0x10000)]
OUT = BUF + 0x3000                    # records the stubs hand back
NONE = M64


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return struct.pack(">H", v & 0xFFFF)


def sx(v):
    return v - 0x10000 if v & 0x8000 else v


def build(entries):
    """init items for the entries {index: dict(type, id, flags, kind, nbr=[(port, neighbour, flagbyte)])}."""
    init = []
    for i, e in entries.items():
        b = bytearray(1024)
        b[32] = e.get("type", 0)
        b[34:36] = half(e.get("id", 0))
        b[36:40] = word(e.get("flags", 0))
        b[40] = e.get("kind", 0)
        for j in range(8):
            b[64 + 16 * j:66 + 16 * j] = half(0xFFFF)
        for j, n, fl in e.get("nbr", []):
            b[64 + 16 * j:66 + 16 * j] = half(n)
            b[67 + 16 * j] = fl
        init.append((TBL + (i << 10), bytes(b)))
    return init


def cursor_stub(lists):
    """0x51db4 as an iterator: the state word counts the answers given for (record, port); -1 starts it."""
    def ret(m, a):
        seq = lists.get((a[1], a[2]), [])
        k = struct.unpack(">i", bytes(m.model.read(a[3], 4)))[0] + 1
        m.model.write(a[3], word(k))
        return seq[k] if k < len(seq) else NONE
    return Stub(ret=ret, args=4, view=lambda m, a: (a[0], a[1], a[2], struct.unpack(">i", bytes(m.model.read(a[3], 4)))[0]))


def board_stub(results):
    return Stub(ret=results, args=4, view=lambda m, a: (a[0], a[1] & M64, a[2], a[3]))


def shown(count):
    return Stub(ret=0, args=count)


# ---- 0x51f44: the fat-tree router board, searched through router neighbours
COUNT = BUF + 0x2F00
SEEN = BUF + 0x2F40


def fat(name, index, rec_index, kind, entries, results, count=0, seen=(), note=""):
    rec = TBL + (rec_index << 10) + 32
    init = build(entries) + [(OUT, b"\xAA" * 0x80), (COUNT, word(count)), (SEEN, b"".join(half(s) for s in seen) + b"\xEE" * 40),
                             (GP - 28944, dword(GP_STRINGS))]
    add(Scenario(name="klconfig.add_fat_tree_router_board.%s" % name, function=0x51F44, args=(TBL, index, rec, kind, COUNT, SEEN),
                 ram=RAM + TBL_RAM, regs={"gp": GP}, init=init, out=[(OUT, 0x80), (COUNT, 4), (SEEN, 48)],
                 stubs={0x51E88: board_stub(results), 0x67D4C: shown(2)},
                 note=note or "the router board search through neighbours by port count, or a board made for a type 1 neighbour"))


R = OUT + 0x10
# an entry with no ports: its type 1 neighbours with the kind and bit 31 clear get a board; one is refused
LEAF = {0: dict(type=1, id=5, kind=7, nbr=[(0, 1, 0), (1, 2, 0), (3, 3, 0), (4, 4, 0), (5, 5, 0)]),
        1: dict(type=1, id=0x11, kind=7, flags=0),
        2: dict(type=2, id=0x12, kind=7, flags=0),
        3: dict(type=1, id=0x13, kind=6, flags=0),
        4: dict(type=1, id=0x14, kind=7, flags=0x80000000),
        5: dict(type=1, id=0xFFF0, kind=7, flags=0x7FFFFFFF)}
fat("leaf_first", 0, 0, 7, LEAF, [R])
fat("leaf_none", 0, 0, 9, LEAF, [R])
fat("leaf_refused_then_made", 0, 0, 7, LEAF, [0, R + 0x20])
fat("leaf_all_refused", 0, 0, 7, LEAF, [0])
# routers: entry 0 has three ports (bits 14:12 of its halfword at +38) and walks the routers beside it with fewer
FAT = {0: dict(type=2, id=1, flags=0x3000, kind=7, nbr=[(0, 1, 0), (1, 2, 0), (2, 3, 0), (3, 4, 2), (4, 5, 0), (5, 6, 0), (6, 1, 0)]),
       1: dict(type=2, id=2, flags=0x2000, nbr=[(0, 8, 0)]),
       2: dict(type=2, id=3, flags=0x3000, nbr=[(0, 9, 0)]),
       3: dict(type=1, id=4, flags=0x1000),
       4: dict(type=2, id=5, flags=0x1000, nbr=[(0, 9, 0)]),
       5: dict(type=2, id=6, flags=0x0000, nbr=[(0, 10, 0)]),
       6: dict(type=2, id=7, flags=0x7000, nbr=[(0, 8, 0)]),
       8: dict(type=1, id=0x21, kind=7),
       9: dict(type=1, id=0x22, kind=7),
       10: dict(type=1, id=0x23, kind=7)}
fat("router_first", 0, 0, 7, FAT, [R], note="the first router with fewer ports is searched and its board returned")
fat("router_second", 0, 0, 5, {**FAT, 8: dict(type=1, id=0x21, kind=5), 9: dict(type=1, id=0x22, kind=7)}, [0, R + 0x10],
    note="a refused board in the first router and a board in the next")
fat("router_none", 0, 0, 3, FAT, [R], note="no board in any router: zero")
fat("router_known", 0, 0, 7, FAT, [R], count=2, seen=(1, 0x77), note="a router already in the list is not searched again")
fat("router_listed_all", 0, 0, 7, FAT, [R], count=3, seen=(1, 2, 5), note="the routers with a free link are all in the list")
fat("router_count_negative", 0, 0, 7, FAT, [R], count=-1, note="a negative count skips every router")
fat("router_nested", 4, 0, 7, {**FAT, 0: dict(type=2, id=1, flags=0x4000, kind=7, nbr=[(0, 4, 0)]), 4: dict(type=2, id=5, flags=0x3000, nbr=[(0, 5, 0)]),
    5: dict(type=2, id=6, flags=0x1000, nbr=[(0, 9, 0)])}, [R], note="a router below a router: the walk recurses twice")
fat("router_full_list", 0, 0, 7, FAT, [R], count=7, seen=(1, 2, 3, 4, 5, 6, 8), note="a long list of routers already met")

# ---- 0x52208: the meta router board for each used port
META = {0: dict(type=2, id=0x10, kind=3, nbr=[(0, 1, 0), (2, 1, 0), (4, 1, 0), (7, 1, 0)]),
        1: dict(type=1, id=0x20, kind=3, flags=0),
        2: dict(type=1, id=0x21, kind=3, flags=0),
        3: dict(type=1, id=0x22, kind=4, flags=0),
        4: dict(type=1, id=0xFFE0, kind=3, flags=0x80000000),
        5: dict(type=1, id=0x24, kind=3, flags=0x7FFFFFFF)}
WARN = GP_STRINGS + 31296
GROUPS = {(1, 1): [1, 2], (3, 1): [3, 4, 5, 2], (5, 1): [4], (8, 1): [5, 1]}


def meta(name, kind, results, lists, entries=META, index=0, note=""):
    add(Scenario(name="klconfig.add_meta_router_board.%s" % name, function=0x52208, args=(TBL, index, kind), ram=RAM + TBL_RAM, regs={"gp": GP},
                 init=build(entries) + [(OUT, b"\x55" * 0x80), (OUT + 0x40, b"\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0b\x0c\x0d\x0e\x0f"),
                                        (GP - 28944, dword(GP_STRINGS))],
                 out=[(OUT, 0x80)],
                 stubs={0x51DB4: cursor_stub(lists), 0x51E88: board_stub(results), 0x680CC: Stub(ret=0, args=2)},
                 note=note or "each used port's records of the kind with bit 31 clear get a board; all but the first are marked"))


meta("first_only", 3, [OUT + 0x40], {(0, 1): [1], (0, 3): [2], (0, 5): [3, 4, 5]}, note="one board for the first record, the others get no board")
meta("two_marked", 3, [OUT + 0x40, OUT + 0x50, OUT + 0x60], {(0, 1): [1, 2], (0, 3): [1], (0, 5): [2]},
     note="the second and third boards are marked with bit 2 of +9")
meta("refused", 3, [0, OUT + 0x50], {(0, 1): [1, 2], (0, 3): [1], (0, 5): [5]}, note="a refused board prints a warning and the next is the first")
meta("none_match", 9, [OUT + 0x40], {(0, 1): [1, 2], (0, 3): [3], (0, 5): [4]}, note="no record has the kind: zero")
meta("no_ports", 3, [OUT + 0x40], {}, entries={0: dict(type=2, id=0x10, kind=3)}, note="an entry with no used port: zero")
meta("silent_ports", 3, [OUT + 0x40], {(0, 1): [], (0, 3): [], (0, 5): []}, note="ports the iterator gives nothing for")
meta("high_index", 3, [OUT + 0x40, OUT + 0x50], {(2, 1): [3, 1], (2, 3): [2], (2, 5): [5]},
     entries={2: dict(type=2, id=0x10, kind=3, nbr=[(0, 1, 0), (2, 1, 0), (4, 1, 0)]), 1: META[1]},
     index=2, note="an entry beyond the first")
meta("all_ports", 3, [OUT + 0x40, OUT + 0x50, OUT + 0x60, OUT + 0x70],
     {(0, j): [1, 2] for j in range(1, 9)}, entries={**META, 0: dict(type=2, id=0x10, kind=3, nbr=[(j, 1, 0) for j in range(8)])},
     note="all eight ports used")

# ---- 0x5236c: the repeater router board
REP = {0: dict(type=1, id=0x10, kind=3, nbr=[(0, 1, 0), (1, 2, 0), (2, 3, 2), (3, 1, 0), (4, 4, 0), (5, 5, 0)]),
       1: dict(type=2, id=0x31, nbr=[(0, 6, 0), (2, 7, 0)]),
       2: dict(type=2, id=0x32, nbr=[(1, 6, 0)]),
       3: dict(type=2, id=0x33, nbr=[(1, 6, 0)]),
       4: dict(type=1, id=0x34, nbr=[(0, 6, 0)]),
       5: dict(type=2, id=0x35),
       6: dict(type=1, id=0x40, kind=3, flags=0),
       7: dict(type=1, id=0x41, kind=3, flags=0),
       8: dict(type=1, id=0x42, kind=5, flags=0),
       9: dict(type=1, id=0x43, kind=3, flags=0x80000000)}


def repeater(name, kind, results, lists, entries=REP, index=0, note=""):
    add(Scenario(name="klconfig.add_repeater_router_board.%s" % name, function=0x5236C, args=(TBL, index, kind), ram=RAM + TBL_RAM, regs={"gp": GP},
                 init=build(entries) + [(OUT, b"\x55" * 0x100), (OUT + 0x80, bytes(range(1, 0x80))), (GP - 28944, dword(GP_STRINGS))],
                 out=[(OUT, 0x100)],
                 stubs={0x51DB4: cursor_stub(lists), 0x51E88: board_stub(results), 0x680CC: Stub(ret=0, args=2)},
                 note=note or "each router beside the entry, once, is searched port by port for records of the kind; boards are made, all but the first marked"))


GATE = {(1, 1): [6, 7], (1, 3): [8], (2, 2): [6], (3, 2): [9, 6], (4, 1): [7], (1, 2): [], (5, 1): [6]}
repeater("first_and_marked", 3, [OUT + 0x80, OUT + 0x90, OUT + 0xA0], GATE)
repeater("refused", 3, [0, OUT + 0x90], GATE, note="a refused board prints a warning")
repeater("none_match", 4, [OUT + 0x80], GATE, note="no record has the kind: zero")
repeater("no_neighbours", 3, [OUT + 0x80], {}, entries={0: dict(type=1, id=0x10, kind=3)}, note="an entry with no neighbour: zero")
repeater("router_twice", 3, [OUT + 0x80, OUT + 0x90],
         {(1, 1): [6], (1, 3): [7]}, entries={**REP, 0: dict(type=1, id=0x10, kind=3, nbr=[(0, 1, 0), (1, 1, 0), (2, 1, 0)])},
         note="one router at three ports is searched once")
repeater("all_ports", 3, [OUT + 0x80 + 0x10 * k for k in range(8)],
         {(n, p): [6, 7] for n in range(1, 9) for p in range(1, 9)},
         entries={**REP, 0: dict(type=1, id=0x10, kind=3, nbr=[(j, j + 1, 0) for j in range(8)]),
                              **{k: dict(type=2, id=0x30 + k, nbr=[(j, 9 if j % 2 else 8, 0) for j in range(8)]) for k in range(1, 9)}},
         note="eight routers at the eight ports, each with eight used ports")

# ---- 0x53e34: the clock and bus record
CLOCK_PTR = 0x9200000001C00000


def clock(name, node, hz, reg, prid, rec=OUT):
    add(Scenario(name="klconfig.read_clock_record.%s" % name, function=0x53E34, args=(node, rec), ret_bits=0, ram=RAM, regs={"gp": GP},
                 init=[(GP - 32720, dword(CLOCK_PTR)), (OUT, b"\xCC" * 0x60)],
                 dev={CLOCK_PTR + (node << 33) + 112: hz, CLOCK_PTR + (node << 33) + 100: reg},
                 stubs={0x039F8: Stub(ret=prid, args=0)}, out=[(OUT, 0x60)],
                 note="the clock in MHz, the bus fields, the PRId and the halved or scaled clock"))


R14K = 0x00000F10
clock("half_p2", 0, 600_000_000, 0x00A8_0000 | 0x2_0000 | 0x10_0000, R14K)            # bit 23, ports 2
clock("half_p1", 1, 500_000_000, 0x0080_0000 | 0x0008_0000 | 0x0003_0000, R14K)
clock("half_p4", 2, 700_000_123, 0x0080_0000 | 0x0020_0000 | 0x0004_0000 | 0x0200_0000, R14K)
clock("ports0", 0, 600_000_000, 0x0080_0000 | 0x0001_0000, R14K)
clock("ports5", 3, 400_000_000, 0x0080_0000 | 0x0028_0000 | 0x0005_0000, R14K)
clock("ports7", 4, 300_000_000, 0xFFFF_FFFF, R14K)
clock("bit23_clear", 5, 500_000_000, 0x0000_0000 | 0x0018_0000, R14K)
clock("other_cpu", 6, 450_000_000, 0x0080_0000 | 0x0018_0000, 0x00000E10)
clock("big_clock", 7, 0x7FFF_FFFF_FFFF_FFFF, 0x0098_0000 | 0x7, R14K)
clock("slow", 0x7F, 999_999, 0x1234_5678, R14K)
clock("zero_count", 8, 66_000_000, 0x0000_0000, 0x0000_0F00)
clock("fields", 9, 333_000_000, 0x0A5A_5A5A, 0xFFFF_FFFF_FFFF_0F23)

# ---- 0x57864: the node's start-up register values
SLOTS = {-31992: 0x9200000001000000, -31984: 0x9200000002000000 + 0x1234, -31976: 0x9200000003000000, -32016: 0x9200000004000000 + 0x8000,
         -32528: 0x9200000005000000}
for i, node in enumerate([0, 1, 0x7F, 0x2A]):
    shift = i * 0x10000
    slots = {k: v + shift for k, v in SLOTS.items()}
    add(Scenario(name="klconfig.init_node_registers.%d" % i, function=0x57864, args=(node,), ret_bits=0, ram=RAM, regs={"gp": GP},
                 init=[(GP + k, dword(v)) for k, v in slots.items()],
                 dev={slots[-31992] + (node << 33) + 288: 0xFEEDFACE00000000 + node},
                 note="the stores of the start-up values in their order, and the unused read between them"))

# ---- 0x59650: the flagged node boards
FLAGGED = [(1, 0x11, 4, 0x80000000), (1, 0x12, 4, 0x80010000), (1, 0x13, 4, 0x00010000), (1, 0x14, 5, 0x80000000), (2, 0x15, 4, 0x80000000),
           (1, 0xFFE6, 4, 0x80000000), (1, 0x17, 4, 0xFFFFFFFF)]
WINDOW = 0x9200000001000000


def flagged(name, kind, count, rows=FLAGGED, shrink=None, host=0x2A):
    entries = {i: dict(type=t, id=v, kind=k, flags=f) for i, (t, v, k, f) in enumerate(rows)}
    init = build(entries) + [(TBL + 8, word(count)), (TBL + 34, half(host)), (GP - 32680, dword(WINDOW)), (OUT, b"\x77" * 0x40)]

    def rec_of(m, a):
        return OUT

    def drop(m, a):
        if shrink is not None:
            m.model.write(TBL + 8, word(shrink))
        return 0

    add(Scenario(name="klconfig.add_flagged_node_boards.%s" % name, function=0x59650, args=(TBL, kind), ret_bits=0, ram=RAM + TBL_RAM, regs={"gp": GP},
                 init=init, out=[(OUT, 0x40), (TBL + 8, 4)],
                 stubs={0x4F1A0: Stub(ret=drop, args=1), 0x4F068: Stub(ret=rec_of, args=3), 0x4FBF0: Stub(ret=0, args=2)},
                 note="expansion bricks for bit 16, else a board record of type 2 for each flagged entry of the kind"))


flagged("all", 4, 7)
flagged("other_kind", 5, 7)
flagged("none", 9, 7)
flagged("empty", 4, 0)
flagged("negative", 4, -3)
flagged("shrinks", 4, 7, shrink=1)
flagged("grows", 4, 3, rows=FLAGGED + [(1, 0x18, 4, 0x80000000)] * 3, shrink=6)
flagged("hosts", 4, 2, rows=[(1, 0x40, 4, 0x80000000), (1, 0x41, 4, 0x80000000)], host=0xFFF5)

# ---- 0x5a49c: marking the entries whose lanes are all idle
LANES = [bytes(8), bytes([1, 0, 0, 0, 0, 0, 0, 0]), bytes([0, 2, 0, 0, 0, 0, 0, 0]), bytes([0, 0, 3, 0, 0, 0, 0, 0]),
         bytes([0, 0, 0, 4, 0, 0, 0, 0]), bytes([0, 0, 0, 0, 5, 6, 7, 8]), bytes([0xFF] * 8)]


def lanes_scenario(name, count, rows, lanes, shrink=None):
    entries = {i: dict(type=t, id=0x30 + i, flags=f) for i, (t, f) in enumerate(rows)}

    def unpack(m, a):
        k = (a[0] - 0x30) % len(lanes)
        m.model.write(a[1], lanes[k])
        if shrink is not None:
            m.model.write(TBL + 8, word(shrink))
        return 0

    add(Scenario(name="klconfig.mark_entries_without_lanes.%s" % name, function=0x5A49C, args=(TBL,), ret_bits=0, ram=RAM + TBL_RAM,
                 init=build(entries) + [(TBL + 8, word(count))], out=[(TBL + 8, 4)] + [(TBL + 36 + (i << 10), 4) for i in range(len(rows))],
                 stubs={0x56E2C: Stub(ret=unpack, args=2, view=lambda m, a: (a[0],))},
                 note="bit 31 is set when the first four lanes are zero, for a type 1 entry with bit 28 clear"))


lanes_scenario("each_lane", 7, [(1, 0)] * 7, LANES)
lanes_scenario("skipped", 6, [(1, 0x10000000), (2, 0), (0, 0), (1, 0x1000_0000 | 0x80000000), (1, 0x7FFFFFF), (1, 0)], LANES[:1])
lanes_scenario("empty", 0, [(1, 0)], LANES)
lanes_scenario("negative", -2, [(1, 0)], LANES)
lanes_scenario("shrinks", 4, [(1, 0)] * 4, LANES[:1], shrink=2)
lanes_scenario("all_ones_after", 3, [(1, 0x20000000)] * 3, [LANES[0], LANES[5], LANES[6]])

# ---- 0x5bda4: the CPU pair refresh
TABLE_A, TABLE_B, WIN = 0x9200000002C00000, 0x9200000002D00000, 0x9200000001C00000


def pair(name, node, half_, lo, hi):
    off = 0x200000 if half_ else 0
    add(Scenario(name="klconfig.refresh_cpu_pair.%s" % name, function=0x5BDA4, args=(node, half_), ram=RAM, regs={"gp": GP},
                 init=[(GP - 31896, dword(TABLE_A)), (GP - 31904, dword(TABLE_B)), (GP - 32680, dword(WIN))],
                 dev={WIN + (node << 33) + off + 0x40: lo, WIN + (node << 33) + off + 0x48: hi},
                 stubs={0x5FDDC: Stub(ret=0, args=2), 0x5FC7C: Stub(ret=0, args=2)},
                 note="two table doublewords cleared, the pair set up, and each processor register that is not zero updates its CPU"))


for i, (node, h, lo, hi) in enumerate([(0, 0, 0, 0), (1, 0, 1, 0), (2, 0, 0, 0x100000000), (3, 0, 5, 6), (4, 1, 0, 0), (5, 1, 9, 0), (6, 1, 0, 1),
                                       (0x7F, 1, 0x8000000000000000, 7), (7, 2, 3, 4), (8, 0x100000001, 1, 1), (9, M64, 0, 5)]):
    pair("%d" % i, node, h, lo, hi)

# ---- 0x600d0: the halfword of the node's type 2 slot
SLOT = BUF + 0x3400
REC17 = BUF + 0x3000


def slot_halfword(name, node, mode_bits, link, slot=SLOT, rec=REC17, base_ptr=0x3000):
    base = KSEG + (node << 33)
    directory = base | base_ptr
    window = 0x9200000001800000
    add(Scenario(name="klconfig.set_slot_halfword.%s" % name, function=0x600D0, args=(node,), ret_bits=0, ram=RAM + [(base, base + 0x8000)], regs={"gp": GP},
                 init=[(GP - 32432, dword(window)), (base + 0x2048, dword(base_ptr | 0xFF00000000000000 if node & 1 else base_ptr)),
                       (directory + 20, word(link)), (SLOT, b"\xEE" * 16)],
                 dev={window + (node << 33) + 296: mode_bits << 12 | 0xA5A5000000000FFF},
                 out=[(SLOT, 16)],
                 stubs={0x5442C: Stub(ret=rec, args=2), 0x5F778: Stub(ret=slot, args=2)},
                 note="155 for the two low values of the field, else 0, in the slot of the record the chain gives"))


for i, (node, mode, link) in enumerate([(0, 0, 0x4000), (1, 1, 0x4000), (2, 2, 0x4000), (3, 3, 0x4000), (0, 0, 0), (4, 2, 0), (5, 1, -0x2000),
                                        (0x7F, 3, 0x4000), (6, 0, 0x4000)]):
    slot_halfword("%d" % i, node, mode, link)
