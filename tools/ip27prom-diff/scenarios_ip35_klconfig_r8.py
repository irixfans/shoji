"""Package ip35-klconfig-r8 of the IP35 PROM rebuild: the graphics board and expansion brick record builders, the board slot
lookup, the unit setter, the fat-tree router entry adder and the board code table lookup in ip35/prom/src/klconfig.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; one that takes a pointer into the caller's frame logs through a view, because the frames differ.
"""
import struct

from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

KSEG = 0x9600000000000000
FLASH = 0xC00000001FC00000
NAMES = FLASH + 0x76FA8
LOW_POOL = FLASH + 0x6EFA8
BOARD_NAMES = FLASH + 0x86FA8
# the PROM's pointer table: the string pool, the brick table and the table holding the brick count
gp_init = [(GP - 28944, dword(NAMES)), (GP - 28928, dword(FLASH + 0x8A958)), (GP - 28960, dword(FLASH + 0x12A958))]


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


def shown(counts):
    """A print's format address and as many of its arguments as that message takes (the rest of a1 to a3 is whatever the caller left)."""
    return lambda m, a: (a[0],) + tuple(a[1:1 + counts.get(a[0], 0)])


REC = BUF + 0x3000
SUB = BUF + 0x3400
WIDGET = BUF + 0x3800

# ---- 0x54130: the byte-to-halfword table of eight entries
TABLE = BUF + 0x2000
ENTRIES = [(0xA6, 0xA2), (0x83, 0x1B), (0x84, 0x1A), (0x81, 0x22), (0x91, 0x23), (0x98, 0x2E), (0x9B, 0x29), (0xB4, 0xFFFF)]


def table(entries):
    out = b""
    for b, h in entries:
        out += bytes([b, 0x55]) + half(h)
    return out


for i, (code, entries) in enumerate([(0xA6, ENTRIES), (0xB4, ENTRIES), (0x81, ENTRIES), (0x77, ENTRIES), (0x1A6, ENTRIES),
                                     (0x84, [(0x84, 7)] + ENTRIES[1:7] + [(0x84, 9)]), (0x00, [(0, 0x1234)] * 8), (M64, ENTRIES)]):
    add(Scenario(name="klconfig.lookup_board_code.%d" % i, function=0x54130, args=(code,), ram=RAM, regs={"gp": GP},
                 init=[(GP - 28928, dword(TABLE - 0xD6B70)), (TABLE, table(entries))],
                 note="the first of the eight entries whose byte is the code gives its halfword; no entry gives 32"))

# ---- 0x51bfc: the value stored in a record and in its type 2 components
NODES = [0, 3, 0x7F]


def comp_scenario(name, node, kinds, offsets=None, v=0x1122334455667788, count=None):
    base = KSEG + (node << 33)
    rec = base + 0x1000
    comps = [0x3000 + 0x100 * j for j in range(len(kinds))] if offsets is None else offsets
    init = [(rec, b"\xAA" * 0x80), (rec + 23, bytes([len(kinds) if count is None else count]))]
    for j, (k, off) in enumerate(zip(kinds, comps)):
        init.append((rec + 36 + 4 * j, word(off)))
        init.append((base + off, bytes([k]) + b"\xBB" * 0x20))
    add(Scenario(name="klconfig.set_units.%s" % name, function=0x51BFC, args=(rec, v), ret_bits=0, ram=[(base, base + 0x8000)], init=init,
                 out=[(rec, 0x80)] + [(base + off, 0x30) for off in comps if 0 <= off < 0x7000],
                 note="the value at +24 of the record and at +16 of each component of type 2"))


comp_scenario("none", 0, [])
comp_scenario("one", 3, [2])
comp_scenario("mixed", 0x7F, [2, 1, 2, 0, 2])
comp_scenario("no_type2", 0, [1, 3, 0xFF])
comp_scenario("backwards", 2, [2, 2], offsets=[-0x400 + 0x1000, 0x3000])
comp_scenario("many", 1, [2] * 9)
# a component 7 bytes into the record: its store rewrites the count byte with the top byte of the value
comp_scenario("reload_zero", 0, [2], offsets=[0x1007], v=0x0033333333333333)
comp_scenario("reload_more", 0, [2, 2, 2], offsets=[0x1007, 0x3000, 0x3100], v=0x0500000000000001)

# ---- 0x525b4: the fat-tree router for an entry
BASE = BUF + 0x6000
for i, (index, ret) in enumerate([(0, 1), (3, 0), (0x20, 5), (0, 0), (1, 0xFFFFFFFF)]):
    add(Scenario(name="klconfig.add_fat_tree_router_for_entry.%d" % i, function=0x525B4, args=(BASE, index, 0x77 + i), ret_bits=0, ram=RAM, regs={"gp": GP},
                 init=gp_init + [(BASE + (index << 10) + 40, dword(0x1234567800000000 + i))],
                 stubs={0x51F44: Stub(ret=ret, args=6, view=lambda m, a: (a[0], a[1], a[2], a[3], cstr(m, a[4], 4))),
                        0x680CC: Stub(ret=0, args=2)},
                 note="the router board is added with a cleared flag; when it cannot be, the entry's doubleword at +40 is printed"))

# ---- 0x51000: the record and type 2 slot of a node
HEAD_OFF = 0x4000
RECORD = 0x5000


def board_slot(name, node, key, link, rec, slot, outs, base_ptr=0x3000):
    base = KSEG + (node << 33)
    directory = base | base_ptr
    add(Scenario(name="klconfig.find_board_slot.%s" % name, function=0x51000, args=(node, key, BUF + 0x100 if outs[0] else 0, BUF + 0x180 if outs[1] else 0),
                 ram=RAM + [(base, base + 0x8000)],
                 init=[(base + 0x2048, dword(base_ptr | 0xFF00000000000000 if node & 1 else base_ptr)), (directory + 20, word(link)),
                       (BUF + 0x100, b"\xEE" * 8), (BUF + 0x180, b"\xEE" * 8)],
                 out=[(BUF + 0x100, 8), (BUF + 0x180, 8)],
                 stubs={0x5442C: Stub(ret=rec, args=2), 0x50CEC: Stub(ret=rec, args=2), 0x58A88: Stub(ret=slot, args=3)},
                 note="the chain head from the directory link, the record by type 17 or by key, its type 2 slot, both stored when asked"))


for i, (node, key, link, rec, slot, outs) in enumerate([
        (0, M64, 0x4000, REC, SUB, (1, 1)), (3, M64, 0x4000, REC, SUB, (1, 0)), (0x7F, M64, -0x2000, REC, SUB, (0, 1)),
        (2, M64, 0x4000, REC, SUB, (0, 0)), (1, M64, 0, REC, SUB, (1, 1)), (4, M64, 0x4000, 0, SUB, (1, 1)), (5, M64, 0x4000, REC, 0, (1, 1)),
        (0, 7, 0x4000, REC, SUB, (1, 1)), (3, 0x1234, 0, REC, SUB, (1, 0)), (6, 9, 0x4000, 0, SUB, (1, 1)), (0x7F, 0, 0x4000, REC, 0, (1, 1)),
        (7, 1, 0x4000, REC, SUB, (0, 1)), (2, 5, 0x4000, REC, SUB, (0, 0))]):
    board_slot("%d" % i, node, key, link, rec, slot, outs)

# ---- 0x4ab14: the graphics board record
HEAP_NODE = 2
HEAP = KSEG + (HEAP_NODE << 33)
HEAP_ROOM = 0x4000
REG = 0x9000000014000000
IDS = [KSEG + (0 << 33) + 0x2000000, KSEG + (5 << 33) + 0xA3000000, KSEG + (0x7F << 33) + 0xF000000]
print_args = {BOARD_NAMES + 5112: 3}


def gfx(name, idv, part, hubreg=0, classify=0, sys_bits=0, rec=REC, slot=SUB, room=HEAP_ROOM, text=b"gfx-text", w36=0xFFFFFFFF):
    def read_text(m, a):
        m.model.write(a[1], text + b"\0")
        return 0

    def get_text(m, a):
        m.model.write(a[0], text + b"\0")
        return 0

    add(Scenario(name="klconfig.build_graphics_board.%s" % name, function=0x4AB14, args=(idv, part), ram=RAM + [(HEAP, HEAP + 0x8000), (idv & ~0xFFF, (idv & ~0xFFF) + 0x1000)],
                 regs={"gp": GP}, real=(0x675A0, 0x675C8),
                 dev={REG & M64: hubreg},
                 init=gp_init + [(idv + 36, word(w36)), (idv + 100, word(0xFFFFFFF8 | sys_bits)), (REC, b"\xCC" * 256), (SUB, b"\xEE" * 128),
                                 (REC + 32, half(HEAP_NODE)), (REC + 10, b"\x09"), (REC + 14, half(0xFFF3)), (HEAP, b"\x77" * 0x200)],
                 out=[(idv + 36, 4), (REC, 256), (SUB, 128), (HEAP, 0x200)],
                 stubs={0x44D7C: Stub(ret=rec, args=1), 0x58A88: Stub(ret=slot, args=3), 0x68BA0: Stub(ret=classify, args=1),
                        0x62FE8: Stub(ret=get_text, args=4, view=lambda m, a: (a[1], a[2], a[3])),
                        0x49B84: Stub(ret=read_text, args=2, view=lambda m, a: (a[0] - idv,)),
                        0x50934: Stub(ret=room, args=2), 0x680CC: Stub(ret=0, args=4, view=shown(print_args))},
                 note="the word at +36, the board kind and name from the part code, the identity text read and kept in the heap room"))


for pi, part in enumerate([0xC102, 0xC003, 0xC013, 0x1234, 0x1C102, 0xC103]):
    for ii, idv in enumerate(IDS[:2] if pi < 5 else IDS[:1]):
        for ti, (hubreg, classify) in enumerate([(0x4000, 0), (0xB000, 0), (0xF000, 1), (0x0123, 0)]):
            if pi == 3 or pi >= 4:
                if ti > 1:
                    continue
            if ii and ti > 1:
                continue
            gfx("%x.%d.%d" % (part, ii, ti), idv, part, hubreg, classify)
gfx("c102.sys1", IDS[0], 0xC102, sys_bits=1)
gfx("c102.sys7", IDS[2], 0xC102, sys_bits=7)
gfx("c102.sys8", IDS[1], 0xC102, sys_bits=8)
gfx("c003.no_record", IDS[0], 0xC003, rec=0)
gfx("c003.no_slot", IDS[0], 0xC003, slot=0)
gfx("c003.no_room", IDS[1], 0xC003, room=0)
gfx("c013.empty_text", IDS[0], 0xC013, text=b"")
gfx("unknown.no_record", IDS[1], 0x4321, rec=0)
gfx("unknown.no_slot", IDS[1], 0x4321, slot=0)
gfx("unknown.no_room", IDS[2], 0x4321, room=0)
gfx("unknown.long_text", IDS[0], 0x4321, text=b"t" * 200)

# ---- 0x4f1a0: the expansion brick
BRICK_COUNT_AT = 0x12A958 + 5412
BRICK_TABLE_AT = 0x8A958
CHILD = BUF + 0x3C00
BRICK_MSGS = {LOW_POOL + 9080: 3, LOW_POOL + 9040: 1, LOW_POOL + 9008: 1, LOW_POOL + 9120: 1, LOW_POOL + 9168: 1}


def brick(name, node, count, host, hub_ok=1, child=CHILD, room=0x4000, board=REC):
    patch = [(BRICK_COUNT_AT, word(count))]
    if 0 <= count < 4:
        patch.append((BRICK_TABLE_AT + 568 + 8 * count, word(0x55555555) + half(0x3333) + half(host)))
    add(Scenario(name="klconfig.add_expansion_brick.%s" % name, function=0x4F1A0, args=(node,), ret_bits=0, regs={"gp": GP}, ram=RAM, patch=patch,
                 init=gp_init + [(REC, b"\xCC" * 192), (CHILD, b"\xDD" * 64)], out=[(REC, 192), (CHILD, 64)],
                 stubs={0x58218: Stub(ret=0, args=1), 0x4F068: Stub(ret=board, args=3), 0x4FBF0: Stub(ret=0, args=2),
                        0x57620: Stub(ret=[0x11, 0x22], args=1), 0x680CC: Stub(ret=0, args=4, view=shown(BRICK_MSGS)),
                        0x67868: Stub(ret=0, args=1), 0x671EC: Stub(ret=hub_ok, args=1), 0x66B08: Stub(ret=0, args=3),
                        0x6017C: Stub(ret=0, args=2), 0x54494: Stub(ret=child, args=2), 0x53FB0: Stub(ret=room, args=3)},
                 note="the brick added to the table with its host node, its board record, the hub check and the child record"))


for i, (node, count, host) in enumerate([(5, 0, 1), (0x7F, 1, 0), (0x12, 2, 0x7E), (3, 3, 0x40)]):
    brick("ok.%d" % i, node, count, host)
brick("many", 6, 4, 1)
brick("many_more", 7, 9, 1)
brick("no_host", 8, 1, 0xFFFF)
brick("hub_silent", 9, 2, 3, hub_ok=0)
brick("no_child", 10, 0, 2, child=0)
brick("no_room", 11, 3, 2, room=0xFFFFFFFF)
brick("room_zero", 12, 3, 2, room=0)
brick("negative_count", 13, -1, 2)
