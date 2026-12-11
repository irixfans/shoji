"""Package ip35-klconfig-r6 of the IP35 PROM rebuild: the component and board record builders, the presence text and the
halfword table store in ip35/prom/src/klconfig.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
Callees are stubs; one that takes a pointer into the caller's frame logs through a view, because the frames differ.
"""
import random
import struct

from harness import STACK_SIZE, STACK_TOP, Scenario, Stub
from scenarios_ip35 import ALL, BUF, GP, M64, RAM, dword, word

KSEG = 0x9600000000000000
FLASH = 0xC00000001FC00000


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return struct.pack(">H", v & 0xFFFF)


def cstr(m, addr, n=64):
    return bytes(m.model.read(addr, n)).split(b"\0")[0].hex()


REC = BUF + 0x3000
NEW = BUF + 0x3200
SRC = BUF + 0x3400
NAMES = FLASH + 0x76FA8
NAMES2 = FLASH + 0x86FA8
gp_init = [(GP - 29032, dword(NAMES)), (GP - 28952, dword(FLASH + 0x6EFA8))]
IDS = [(0, 0), (1, 0x5A), (5, 0xFF), (0x7F, 0x01), (3, 0x80)]
MODES = ("ok", "no_record", "no_parent")

# ---- 0x4f4c4: a halfword at +(8 * index - 8)
for i, (idx, val) in enumerate([(1, 0x1234), (0, 0xFFFF), (3, 0x10001), (8, 0), (2, M64), (5, 0x8001)]):
    add(Scenario(name="klconfig.store_halfword_at_index.%d" % i, function=0x4F4C4, args=(BUF + 0x100, idx, val), ram=RAM, ret_bits=0,
                 init=[(BUF + 0x100 - 8, b"\xAA" * 0x80)], out=[(BUF + 0x100 - 8, 0x80)],
                 note="the low 16 bits of the value stored at the base plus eight times the index, less eight"))

# ---- 0x5325c: the presence text
for i, state in enumerate((0, 1, 2, 3, M64, 0x100000002, 0x2)):
    add(Scenario(name="klconfig.presence_text.%d" % i, function=0x5325C, args=(state,), regs={"gp": GP}, ram=RAM, init=gp_init,
                 note="2 and 1 name their texts and anything else the third; the pool address plus its offset"))

# ---- 0x49344, 0x493b8, 0x4942c: board records of class 35, 34 and 33
for fn, kind in ((0x49344, 35), (0x493B8, 34), (0x4942C, 33)):
    for i, (node, byte) in enumerate(IDS):
        for mode in ("ok", "no_record"):
            arg = (node << 33) | (byte << 24) | 0xABCDEF
            add(Scenario(name="klconfig.build_board_class_%d.%d.%s" % (kind, i, mode), function=fn, args=(arg,), ram=RAM, regs={"gp": GP},
                         init=gp_init + [(REC, b"\xCC" * 192)], out=[(REC, 192)],
                         stubs={0x54A90: Stub(ret=0 if mode == "no_record" else REC, args=1), 0x54568: Stub(ret=0x7000 + node, args=2),
                                0x680CC: Stub(ret=0, args=1)},
                         note="the class byte at +5 and the record added; a failed take gives 0 and a warning"))

# ---- 0x491ac: a board record copying the type byte and halfword of another
for i, (node, byte) in enumerate(IDS):
    for src_kind, src_half in ((2, 0x0123), (2, 0xFFEE), (0, 0x0456), (5, 0x7FFF), (3, 0x8001)):
        for mode in ("ok", "no_record"):
            arg = (node << 33) | (byte << 24) | 0xABCDEF
            add(Scenario(name="klconfig.build_board_record.%d.%d.%x.%s" % (i, src_kind, src_half, mode), function=0x491AC, args=(arg, 0x2B + i, SRC),
                         ram=RAM, regs={"gp": GP},
                         init=gp_init + [(REC, b"\xCC" * 192), (SRC + 4, bytes([src_kind])), (SRC + 150, half(src_half))], out=[(REC, 192)],
                         stubs={0x54A90: Stub(ret=0 if mode == "no_record" else REC, args=1), 0x54568: Stub(ret=0x7000 + node, args=2),
                                0x680CC: Stub(ret=0, args=1)},
                         note="the node from the source's halfword when its byte at +4 is 2, else from the address; the class, byte and halfword stored"))

# ---- 0x45358: a component of type 28
for i, (node, byte) in enumerate(IDS):
    frm = KSEG + (node << 33) + (byte << 24) + 0x100
    for mode in MODES:
        stubs = {0x54A90: Stub(ret=0 if mode == "no_record" else REC, args=1), 0x54494: Stub(ret=0 if mode == "no_parent" else NEW, args=2),
                 0x54568: Stub(ret=0x7000 + node, args=2), 0x680CC: Stub(ret=0, args=2)}
        add(Scenario(name="klconfig.build_class_130_component.%d.%s" % (i, mode), function=0x45358, args=(frm,), ram=RAM + [(frm - 0x100, frm + 0x200)],
                     regs={"gp": GP}, init=gp_init + [(REC, b"\xCC" * 192), (NEW, b"\xDD" * 192), (frm + 4, word(0xA5000000 | node << 4 | i * 0x11000000))],
                     out=[(REC, 192), (NEW, 192)], stubs=stubs,
                     note="class 130 in the record, kind 28 with the address byte and the nibble from the word at +4 in the component"))

# ---- 0x46af4: an IOC4 component
for i, (node, byte) in enumerate(IDS):
    for n in (0, 1, 2, 3, 7):
        for mode in ("ok", "no_record"):
            idv = BUF + 0x1000 + (i << 4)
            add(Scenario(name="klconfig.build_ioc4_component.%d.%d.%s" % (i, n, mode), function=0x46AF4, args=(idv, SRC, n),
                         ram=RAM + [(BUF + 0x20000, BUF + 0x30000)], regs={"gp": GP},
                         init=gp_init + [(NEW, b"\xDD" * 192), (SRC + 9, bytes([byte])), (SRC + 32, half(node * 0x111 + 0x8000 * (i & 1))),
                                         (idv + (n << 12) + 0x20008, word(0x1F2E3D00 | (n * 17 + i)))],
                         out=[(NEW, 192), (SRC, 64)],
                         stubs={0x54494: Stub(ret=0 if mode == "no_record" else NEW, args=2), 0x680CC: Stub(ret=0, args=2)},
                         note="the component's fields from the source record, the id and the IOC4's word at +0x20008; the source flagged"))

# ---- 0x46324: a VGA graphics component
KEYS = [0, M64, 0x8001_23_80_0000_0000 | 0xABCD, (0x7FFF << 48) | (0x12 << 40) | (1 << 39) | (3 << 35) | (7 << 32) | 5,
        (0x1234 << 48) | (0xFF << 40) | (0 << 35) | (5 << 32), (0x8000 << 48) | (1 << 39) | (1 << 35), 0xAA55_AA55_AA55_AA55]
for i, key in enumerate(KEYS):
    for mode in ("ok", "no_record"):
        idv = (3 << 33) | (0x5A << 24) | (i << 23) | 0x1234
        add(Scenario(name="klconfig.build_vga_component.%d.%s" % (i, mode), function=0x46324, args=(idv, SRC, 0x35 + i, 0x91 - i),
                     ram=RAM, regs={"gp": GP},
                     init=gp_init + [(NEW, b"\xDD" * 192), (SRC + 32, half(0x0200 + i))], out=[(NEW, 192)],
                     stubs={0x54494: Stub(ret=0 if mode == "no_record" else NEW, args=2), 0x680CC: Stub(ret=0, args=2),
                            0x47B04: Stub(ret=key, args=5)},
                     note="the record's fields, the address word built from the key 0x47b04 gives; a failed take gives 0 and a warning"))

# ---- 0x4a324, 0x4adf4: the TPU and graphics widget components, with the NIC text
SUB = BUF + 0x3600
FRM = BUF + 0x2000
HEAP_OFF = 0x4000
HEAP_NODE = 2
HEAP = KSEG + (HEAP_NODE << 33) + HEAP_OFF
nic_texts = [b"", b"HELLO", b"x" * 100]


def frame(m, v):
    """A pointer into the caller's stack as the text it holds, since the frames differ."""
    return cstr(m, v) if STACK_TOP - STACK_SIZE <= v < STACK_TOP else v


ARGS_OF = {NAMES2 + 5224: 4, NAMES2 + 5272: 3}


def shown(m, a):
    """The message's own arguments only (the rest of a1 to a3 is whatever the caller left); frame pointers as their text."""
    return (a[0],) + tuple(frame(m, v) for v in a[1:ARGS_OF.get(a[0], 1)])


def nic_reader(text):
    def read(m, a):
        if text:
            m.model.write(a[1], text + b"\0")
        return 1 if text else 0
    return read


def items(m, a):
    m.model.write(a[2], b"4660\0" if bytes(m.model.read(a[1], 5)) == b"Laser" else b"Nm\0")
    return 0


def item_name(m, a):
    return cstr(m, a[1], 8)


def number(m, a):
    return len(bytes(m.model.read(a[0], 8)).split(b"\0")[0]) + 0x100


def tpu_stubs(text, status, comp, sub, heap, widget=False):
    s = {0x45440: Stub(ret=0, args=1), 0x45358: Stub(ret=comp, args=1), 0x44E8C: Stub(ret=comp, args=1),
         0x49B84: Stub(ret=nic_reader(text) if status is None else (lambda m, a, t=text, st=status: (nic_reader(t)(m, a), st)[1]), args=2,
                       view=lambda m, a: (a[0],)),
         0x680CC: Stub(ret=0, args=4, view=shown),
         0x45238: Stub(ret=items, args=3, view=lambda m, a: (cstr(m, a[0]), item_name(m, a))),
         0x683B8: Stub(ret=number, args=3, view=lambda m, a: (cstr(m, a[0]), a[1], a[2])),
         0x58A88: Stub(ret=sub, args=3), 0x50934: Stub(ret=heap, args=2)}
    return s


for ti, text in enumerate(nic_texts):
    for (name, comp, sub, heap) in (("ok", REC, SUB, HEAP_OFF), ("no_comp", 0, SUB, HEAP_OFF), ("no_sub", REC, 0, HEAP_OFF), ("no_heap", REC, SUB, 0)):
        for flags in (0, 1):
            for status in (1, 0, 5):
                if name != "ok" and (flags or status != 1):
                    continue
                add(Scenario(name="klconfig.build_tpu_component.%d.%s.%d.%d" % (ti, name, flags, status), function=0x4A324, args=(FRM, flags),
                             ram=RAM + [(HEAP, HEAP + 0x800)], regs={"gp": GP}, real=(0x45208, 0x675A0),
                             init=gp_init + [(REC, b"\xCC" * 192), (SUB, b"\xEE" * 96), (REC + 32, half(HEAP_NODE)), (HEAP, b"\x77" * 0x200)],
                             out=[(REC, 192), (SUB, 96), (HEAP, 0x200)],
                             stubs=tpu_stubs(text, status, comp, sub, heap),
                             note="the NIC text read, its items stored, the text copied to the node heap and recorded in the sub-record"))

for ti, text in enumerate(nic_texts):
    for sysv in (0, 1, 2, 7, 8, 9):
        for (name, comp, sub, heap) in (("ok", REC, SUB, HEAP_OFF), ("no_comp", 0, SUB, HEAP_OFF), ("no_sub", REC, 0, HEAP_OFF), ("no_heap", REC, SUB, 0)):
            if name != "ok" and (sysv != 1 or ti == 0):
                continue
            w36 = [0xFFFFFFFF, 0x12345678, 0][ti]
            add(Scenario(name="klconfig.build_gfx_widget_component.%d.%d.%s" % (ti, sysv, name), function=0x4ADF4, args=(FRM + 0x40 * ti, 0xC102 + sysv), ram=RAM + [(HEAP, HEAP + 0x800)],
                         regs={"gp": GP}, real=(0x675A0, 0x675C8, 0x45208),
                         init=gp_init + [(REC, b"\xCC" * 192), (SUB, b"\xEE" * 96), (REC + 32, half(HEAP_NODE)), (HEAP, b"\x77" * 0x200), (FRM + 0x40 * ti + 36, word(w36)),
                                         (FRM + 0x40 * ti + 100, word(0xFFFFFFF8 | sysv))],
                         out=[(REC, 192), (SUB, 96), (HEAP, 0x200), (FRM + 0x40 * ti + 36, 4)],
                         stubs={**tpu_stubs(text, 1, comp, sub, heap), 0x4AB14: Stub(ret=0x4AB, args=2)},
                         note="the word at +36 updated, then by the subsystem: 0x4ab14, the XTHD component with the NIC text, or a note and 0"))

# ---- 0x4a068: the GSN component and its two-board lock


def countdown(m, a):
    """The retry message's number; the other messages take no argument and leave a1 as it was."""
    return (a[0], a[1] if a[0] == RETRY else 0)


COUNT = BUF + 0x80
RETRY = FLASH + 0x88458
OTHER_FLAGS = [(0, 0), (1, 1), (1, 0), (0, 1), (1, 2)]
for part in (0xC104, 0xC105, 0, M64):
    for i, (other, turn) in enumerate(OTHER_FLAGS):
        for flags in (0, 1):
            for name, comp in (("ok", REC), ("no_comp", 0)):
                if name != "ok" and (i or flags):
                    continue
                add(Scenario(name="klconfig.build_gsn_component.%x.%d.%d.%s" % (part & 0xFFFF, i, flags, name), function=0x4A068, args=(FRM, part, flags),
                             ram=RAM, regs={"gp": GP},
                             init=gp_init + [(FRM + 2592, word(0)), (FRM + 2600, word(0)), (FRM + 2608, word(0))] +
                                  [(FRM + (2600 if part == 0xC104 else 2592), word(other))],
                             out=[(FRM + 2592, 24)],
                             dev={}, stubs={0x451E4: Stub(ret=0, args=1), 0x450E4: Stub(ret=comp, args=2), 0x40E0: Stub(ret=0, args=1),
                                            0x680CC: Stub(ret=0, args=2, view=countdown), 0x44F8C: Stub(ret=0, args=4)},
                             note="the flag, the turn word and the wait; a lock obtained reads the NIC, one not obtained warns; the flag cleared"))
# the other side writing the turn while this side waits: the turn word changes on the wait call
for part in (0xC104, 0xC105):
    for after in (1, 2, 5, 99, 100, 101):
        def flip(m, a, part=part, after=after):
            n = struct.unpack(">I", bytes(m.model.read(COUNT, 4)))[0] + 1
            m.model.write(COUNT, word(n))
            if n == after + 1:
                m.model.write(FRM + 2608, word(0 if part == 0xC104 else 1))
            return 0
        add(Scenario(name="klconfig.build_gsn_component.wait.%x.%d" % (part, after), function=0x4A068, args=(FRM, part, 1),
                     ram=RAM, regs={"gp": GP},
                     init=gp_init + [(FRM + 2592, word(1)), (FRM + 2600, word(1)), (FRM + 2608, word(0)), (COUNT, word(0))], out=[(FRM + 2592, 24)],
                     stubs={0x451E4: Stub(ret=0, args=1), 0x450E4: Stub(ret=REC, args=2), 0x40E0: Stub(ret=flip, args=1),
                            0x680CC: Stub(ret=0, args=2, view=countdown), 0x44F8C: Stub(ret=0, args=4)},
                     note="the turn given back after some waits: the countdown printed each second, the lock lost after 100"))
