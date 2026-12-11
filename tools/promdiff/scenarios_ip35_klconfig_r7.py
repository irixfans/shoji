"""Package ip35-klconfig-r7 of the IP35 PROM rebuild: the record chain search, the first-slot lookup, the IP35 board and
midplane record builders and the board kind classifier in ip35/prom/src/klconfig.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; one that takes a pointer into the caller's frame logs through a view, because the frames differ.
The part number prefixes are read from the pool at run time, so none is written here.
"""
import struct

from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, RAM, dword, word

KSEG = 0x9600000000000000
FLASH = 0xC00000001FC00000
POOL = FLASH + 0x7EFA8
M64 = 0xFFFFFFFFFFFFFFFF


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return struct.pack(">H", v & 0xFFFF)


def on_stack(v):
    return STACK_TOP - STACK_SIZE <= v < STACK_TOP


def cstr(m, addr, n=64):
    return bytes(m.model.read(addr, n)).split(b"\0")[0].hex()


def frame(m, v, n=16):
    """A pointer into the caller's stack as the text it holds, since the frames differ."""
    return cstr(m, v, n) if on_stack(v) else v


REC = BUF + 0x3000
COMP = BUF + 0x3200
SUB = BUF + 0x3400
WIDGET = BUF + 0x3600

# ---- 0x5f778: the first slot of a kind
for i, (rec, kind, ret) in enumerate([(BUF, 2, SUB), (0, 9, 0), (M64, 0x1FF, REC), (BUF + 0x40, 0, 0), (0x1234, M64, 1)]):
    add(Scenario(name="klconfig.first_slot_by_kind.%d" % i, function=0x5F778, args=(rec, kind), ret_bits=64,
                 stubs={0x58A88: Stub(ret=ret, args=3)},
                 note="the slot search is asked from slot 0 for the kind, and its answer returned"))

# ---- 0x50cec: a chain of records linked by offsets within a node
SPOTS = [0x1000, 0x2400, 0x3800, 0x5000]


def chain(node, keys, ends=True, links=None):
    """Records at SPOTS in the node; each links to the next by its offset, the last (when `ends`) to none."""
    base = KSEG + (node << 33)
    init, ram = [], []
    for j, key in enumerate(keys):
        a = base + SPOTS[j]
        nxt = 0 if j == len(keys) - 1 and ends else SPOTS[(j + 1) % 4] if links is None else links[j]
        init += [(a, word(nxt)), (a + 24, dword(key))]
        ram.append((a, a + 0x40))
    return base + SPOTS[0], init, ram


for i, (node, keys, want) in enumerate([(0, [7], 7), (1, [1, 2, 3], 3), (0x7F, [5, 6, 7, 8], 5), (3, [1, 2, 3, 4], 9), (9, [M64, 2], M64),
                                        (2, [0x100000000, 0x1], 1), (0, [4, 4], 4)]):
    head, init, ram = chain(node, keys)
    add(Scenario(name="klconfig.find_chained_record_by_key.%d" % i, function=0x50CEC, args=(head, want), ram=ram, init=init,
                 note="the first record whose doubleword at +24 is the key; the end of the chain gives 0"))
add(Scenario(name="klconfig.find_chained_record_by_key.null", function=0x50CEC, args=(0, 5), note="no record gives 0"))
# a link backwards, to a record before this one in the node
base = KSEG + (4 << 33)
add(Scenario(name="klconfig.find_chained_record_by_key.back", function=0x50CEC, args=(base + 0x5000, 6),
             ram=[(base + 0x1000, base + 0x1040), (base + 0x5000, base + 0x5040)],
             init=[(base + 0x5000, word(-0x4000)), (base + 0x5018, dword(1)), (base + 0x1000, word(0)), (base + 0x1018, dword(6))],
             note="a negative offset is sign-extended and the node of the record kept"))

# ---- 0x4f068: the IP35 board record
NUMBERS = [0, 7, 123456, 0xFFFF, 0x10005, 0xFFFFFFFF]


for i, (node_id, hub, name) in enumerate([(0, 0, "ok"), (1, 0xF0000000, "ok"), (5, 0x30000000, "ok"), (0x7F, 0x0FFFFFFF, "ok"), (3, 0x80000000, "ok"),
                                           (2, 0x10000000, "no_record")]):
    idv = KSEG + (node_id << 33) + 0x1000
    for j in range(len(NUMBERS)):
        if name != "ok" and j:
            continue

        def var(m, a, j=j):
            m.model.write(a[2], str(j).encode() + b"\0")
            return 0

        def num(m, a):
            return NUMBERS[int(bytes(m.model.read(a[0], 8)).split(b"\0")[0] or b"0")]

        add(Scenario(name="klconfig.build_ip35_board_record.%d.%d.%s" % (i, j, name), function=0x4F068, args=(idv, 0x5555, 0x30 + i),
                     ram=[(idv, idv + 0x40), (idv + 0x600000, idv + 0x600010)] + RAM,
                     init=[(idv + 0x600000, dword(hub)), (REC, b"\xCC" * 192)], out=[(REC, 192)], real=(0x675C8,),
                     stubs={0x54A90: Stub(ret=0 if name == "no_record" else REC, args=1), 0x680CC: Stub(ret=0, args=1),
                            0x44D68: Stub(ret=0, args=1), 0x697EC: Stub(ret=var, args=5, view=lambda m, a: (a[0], a[1], a[3], a[4])),
                            0x67518: Stub(ret=num, args=1, view=lambda m, a: (cstr(m, a[0], 8),)),
                            0x54898: Stub(ret=0, args=2), 0x546C8: Stub(ret=0, args=2), 0x58A88: Stub(ret=0, args=3),
                            0x54568: Stub(ret=0x7000 + i, args=2)},
                     note="the class, hub nibble and module number in the record, the name copied, then the sub-builders and the append"))

# ---- 0x4a758: the midplane record
SERIALS = [b"0123456789ABCDEF", b";", b"abc;defghijkl", b"123456789;X", b"1234567890;X", b"ABCDEFGHIJKLMNOPQRST", b"x" * 9 + b";"]
TEXT = BUF + 0x4000
NODES = [(0, 0), (3, 0x7FFF), (0x7F, 0x8001)]


def mid_stubs(rec, sub, found, serial, mpln, laser, value):
    def read_laser(m, a):
        return value
    return {0x54A90: Stub(ret=rec, args=1), 0x49E48: Stub(ret=COMP, args=5), 0x58A88: Stub(ret=sub, args=3),
            0x62F48: Stub(ret=[found, serial, mpln, laser], args=2, view=lambda m, a: (a[0] if not on_stack(a[0]) else 1, a[1])),
            0x49C90: Stub(ret=0, args=2, view=lambda m, a: (cstr(m, a[0], 10), a[1] - COMP)),
            0x683B8: Stub(ret=read_laser, args=3, view=lambda m, a: (a[0] - TEXT, a[1], a[2])),
            0x680CC: Stub(ret=0, args=1), 0x54568: Stub(ret=0x7000, args=2)}


for ni, (node, wnode) in enumerate(NODES):
    idv = KSEG + (node << 33) + 0x2000
    for si, ser in enumerate(SERIALS):
        add(Scenario(name="klconfig.build_midplane_component.%d.%d" % (ni, si), function=0x4A758, args=(idv, WIDGET), ram=RAM,
                     init=[(REC, b"\xCC" * 192), (COMP, b"\xDD" * 64), (SUB + 80, word(0x1234 + si)), (WIDGET + 32, half(wnode)),
                           (TEXT + 0x107, ser + b"\0" * 8), (REC + 23, bytes([3 + si]))],
                     out=[(REC, 192), (COMP, 64)],
                     stubs=mid_stubs(REC, SUB, KSEG, TEXT + 0x100, TEXT + 0x200, TEXT + 0x300, 0x1234ABCD0000 + si),
                     note="the serial text copied up to ten bytes or a semicolon, spread into the child; the laser number stored"))
for name, kw in [("no_record", dict(rec=0)), ("no_sub", dict(sub=0)), ("no_modid", dict(found=0)), ("no_mpln", dict(mpln=0)),
                 ("no_laser", dict(laser=0)), ("no_offset", dict(offset=0))]:
    args = dict(rec=REC, sub=SUB, found=KSEG, serial=TEXT + 0x100, mpln=TEXT + 0x200, laser=TEXT + 0x300, offset=0x4000)
    args.update(kw)
    offset = args.pop("offset")
    add(Scenario(name="klconfig.build_midplane_component.%s" % name, function=0x4A758, args=(KSEG + (2 << 33) + 0x2000, WIDGET), ram=RAM,
                 init=[(REC, b"\xCC" * 192), (COMP, b"\xDD" * 64), (SUB + 80, word(offset)), (WIDGET + 32, half(2)),
                       (TEXT + 0x107, b"serial12;" + b"\0" * 8), (REC + 23, b"\x01")],
                 out=[(REC, 192), (COMP, 64)], stubs=mid_stubs(value=0x77, **args),
                 note="a missing record warns and gives 0; a missing sub-record, offset or key leaves the record as far as it was built"))

# ---- 0x494a0: the board kind from the part number items
PREFIX = POOL + 29112
NAME_TEXT = b"nameval"
ITEMS = BUF + 0x5000
OUT = BUF + 0x5400
FLAGS = BUF + 0x5500
UNKNOWN = b"unknown-prefix"


def prefix(m, k):
    s = bytes(m.model.read(PREFIX + 16 * k, 16)).split(b"\0")[0]
    return s[:9] + b"xyz" if len(s) >= 9 else s


def finder(values):
    """find_option: the 32-byte distance between key and output buffer marks the first (name) lookup; the others read item
    j at ITEMS + 16 * j, give its value and return the next item (0 after the last)."""
    def run(m, a):
        if a[2] - a[1] == 32:
            m.model.write(a[2], NAME_TEXT + b"\0")
            return 0
        j = (a[0] - ITEMS) // 16
        v = values[j]
        m.model.write(a[2], (prefix(m, v) if isinstance(v, int) else v) + b"\0")
        return ITEMS + 16 * (j + 1) if j + 1 < len(values) else 0
    return run


def kind_scenario(name, values, text=ITEMS, out=0, flags0=0x11):
    add(Scenario(name="klconfig.identify_board_by_part_number.%s" % name, function=0x494A0, args=(text, FLAGS, out), ram=RAM, real=(0x675C8, 0x41FB8),
                 init=[(ITEMS, b"x" * 0x300), (FLAGS, bytes([flags0])), (OUT, b"\xEE" * 40)], out=[(FLAGS, 1), (OUT, 40)],
                 stubs={0x45238: Stub(ret=finder(values), args=3, view=lambda m, a: (a[0], a[2] - a[1])),
                        0x680CC: Stub(ret=0, args=2, view=lambda m, a: (a[0], frame(m, a[1], 16)))},
                 note="each part item compared by nine-byte prefix with the pool's in order; the kind of the last match"))


for k in range(44):
    kind_scenario("prefix.%d" % k, [k])
kind_scenario("name_out", [0], out=OUT)
kind_scenario("name_out_flag", [11], out=OUT, flags0=0)
kind_scenario("null_text", [0], text=0)
kind_scenario("null_text_out", [0], text=0, out=OUT)
kind_scenario("unknown", [UNKNOWN])
kind_scenario("known_unknown", [2, UNKNOWN])
kind_scenario("unknown_known", [UNKNOWN, 4])
kind_scenario("unknown_unknown", [UNKNOWN, UNKNOWN + b"2"])
kind_scenario("flag_unknown", [11, UNKNOWN])
kind_scenario("last_wins", [2, 18, 26])
kind_scenario("flag_then_kind", [11, 43, 11])
kind_scenario("many", [0, 5, 9, 11, 22, 29, 33, 37, 43])

# an empty text is kind 33 without a search
add(Scenario(name="klconfig.identify_board_by_part_number.empty", function=0x494A0, args=(BUF + 0x5800, FLAGS, 0), ram=RAM,
             init=[(BUF + 0x5800, b"\0" * 8), (FLAGS, b"\x11")], out=[(FLAGS, 1)],
             stubs={0x45238: Stub(ret=0, args=3), 0x680CC: Stub(ret=0, args=2)}, real=(0x675C8,),
             note="a text that starts with its terminator is kind 33 and nothing is searched"))
