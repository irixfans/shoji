"""Package klconfig-2 of the IP35 PROM rebuild: board record walks, the board info text and four small routines in ip35/prom/src/klconfig.rs.

Routines rebuilt in Rust retire fewer instructions than SGI's, so these scenarios do not require the same count.
"""
import random
import struct

from harness import Scenario, Stub
from scenarios_ip35 import ALL, BUF, M64, RAM, dword, word


def add(scn):
    scn.same_count = False
    ALL.append(scn)
    return scn


def half(v):
    return struct.pack(">H", v & 0xFFFF)


KSEG = 0x9600000000000000


def windows(*nodes):
    return [(KSEG + (n << 33), KSEG + (n << 33) + 0x8000) for n in nodes]


# ---- 0x11e50, 0x1207c: the walk over a node's board records
def chain(node, kinds, seed):
    """Memory for a node whose table (+0x2000+72) names a block that names the first of `kinds` = [(flags4, class5, flags9)] records."""
    r = random.Random(seed)
    base = KSEG + (node << 33)
    reg = 0x3000
    init = [(base + 0x2000 + 72, dword(reg))]
    offs = [0x4000 + 0x100 * i for i in range(len(kinds))]
    init.append((base + reg + 20, word(offs[0] if kinds else 0)))
    for i, (f4, c5, f9) in enumerate(kinds):
        a = base + offs[i]
        init += [(a, word(offs[i + 1] if i + 1 < len(kinds) else 0)), (a + 4, bytes([f4])), (a + 5, bytes([c5])), (a + 9, bytes([f9])),
                 (a + 16, bytes(r.randrange(256) for _ in range(8)))]
    return init


CASES = [
    ("empty", []),
    ("one_each", [(1, 0x10, 0), (1, 0x20, 0), (1, 0x30, 0), (1, 0x40, 0), (1, 0x70, 0), (1, 0x80, 0)]),
    ("disabled", [(0, 0x10, 0), (2, 0x20, 0), (0xFE, 0x30, 0), (0, 0x40, 4)]),
    ("skipped", [(1, 0x10, 4), (1, 0x20, 0xFF), (1, 0x30, 4), (1, 0x40, 0xFB), (1, 0x80, 0x04)]),
    ("other_classes", [(1, 0x00, 0), (1, 0x50, 0), (1, 0x60, 0), (1, 0x90, 0), (1, 0xF0, 0), (1, 0x15, 0), (1, 0x4F, 0), (1, 0x3A, 0x08)]),
    ("mixed", [(3, 0x11, 0xFB), (1, 0x21, 4), (0xFF, 0x32, 0), (0, 0x42, 0), (1, 0x72, 0), (0xFD, 0x83, 0x10), (1, 0x10, 0)]),
    ("long", [(1, 0x10 * (1 + i % 8) + i, i & 5) for i in range(9)]),
]
for node in (0, 1, 3):
    for name, kinds in CASES:
        init = chain(node, kinds, node * 7 + len(kinds))
        for j, outbuf in enumerate((BUF + 0x400,)):
            out = BUF + 0x400
            init2 = init + [(out, dword(0x1122334455667788) + word(0xFFFFFFF0))]
            add(Scenario(name="klconfig.report_node_boards.%d.%s" % (node, name), function=0x11E50, args=(node, out), ram=RAM + windows(node), init=init2,
                         stubs={0xAC34: Stub(ret=0, args=4), 0xAA4C: Stub(ret=0, args=2), 0xA8C0: Stub(ret=0, args=2), 0xA64C: Stub(ret=0, args=2),
                                0xA52C: Stub(ret=0, args=2), 0x17440: Stub(ret=0x1234 + node, args=2)},
                         note="each enabled, not skipped record is reported by its class (the high nibble of +5), then 0x17440 on the output"))
            add(Scenario(name="klconfig.walk_node_boards.%d.%s" % (node, name), function=0x1207C, args=(node, 0x5500 + node), ram=RAM + windows(node), init=init,
                         ret_bits=0,
                         stubs={0xBC68: Stub(ret=0, args=3), 0xBB60: Stub(ret=0, args=3), 0xB9E0: Stub(ret=0, args=3), 0xB8E4: Stub(ret=0, args=3)},
                         note="each enabled, not skipped record is handed to the walker of its class with the node and the context"))

# a node of -1 is the local node (0x6b5d0, its low 16 bits signed)
for i, local in enumerate((0, 1, 2, 0x7F, 0xFFFF, 0x10001, 0x12345678FFFE)):
    n = local & 0xFFFF
    n = n - 0x10000 if n & 0x8000 else n
    if n < 0:
        continue
    init = chain(n, CASES[1][1], 5)
    out = BUF + 0x400
    stubs = {0xAC34: Stub(ret=0, args=4), 0xAA4C: Stub(ret=0, args=2), 0xA8C0: Stub(ret=0, args=2), 0xA64C: Stub(ret=0, args=2),
             0xA52C: Stub(ret=0, args=2), 0x17440: Stub(ret=7, args=2), 0x6B5D0: Stub(ret=local, args=0)}
    add(Scenario(name="klconfig.report_node_boards.local.%d" % i, function=0x11E50, args=(M64, out), ram=RAM + windows(n),
                 init=init + [(out, dword(9) + word(3))], stubs=stubs, note="-1 names the local node"))
    stubs = {0xBC68: Stub(ret=0, args=3), 0xBB60: Stub(ret=0, args=3), 0xB9E0: Stub(ret=0, args=3), 0xB8E4: Stub(ret=0, args=3), 0x6B5D0: Stub(ret=local, args=0)}
    add(Scenario(name="klconfig.walk_node_boards.local.%d" % i, function=0x1207C, args=(M64, 0x77), ram=RAM + windows(n), init=init, ret_bits=0,
                 stubs=stubs, note="-1 names the local node"))

# ---- 0x1d654: the board info text, run end to end on SGI's string routines
INFO = BUF + 0x800
TXT = BUF + 0x2000
REC = BUF + 0x1000


def printf_stub(m, a):
    """Stands for 0x675f4: the number in decimal or hex as the format's last letter says, written at a0."""
    dst, fmt, val = a[0], a[1], a[2] & 0xFFFFFFFF
    kind = bytes(m.model.read(fmt, 2))
    text = (b"%x" % val if kind == b"%x" else b"%u" % val) + b"\0"
    m.model.write(dst, text)
    return 0


for i, (valid, lens) in enumerate([(1, (3, 4, 5)), (1, (0, 0, 0)), (1, (0x3F, 0x3F, 0x3F)), (1, (0x7F, 0xC1, 0xFF)), (1, (1, 0, 9)), (0, (3, 4, 5))]):
    r = random.Random(40 + i)
    body = bytearray(r.randrange(256) for _ in range(256))
    body[96] = valid
    for off, n in zip((152, 161, 170), lens):
        body[off] = n
        for k in range(8):
            body[off + 1 + k] = r.choice(b"0123456789.:;_- \xffAbz")
    for off in (100, 108, 116, 124, 132, 140, 148):
        body[off:off + 4] = struct.pack(">I", r.choice((0, 1, 0x80000000, 0xFFFFFFFF, 0x1234, r.getrandbits(32))))
    add(Scenario(name="klconfig.format_board_info.%d" % i, function=0x1D654, args=(TXT, REC, 0x122), ram=RAM,
                 init=[(REC + 8, dword(INFO)), (INFO, bytes(body)), (TXT, b"\xAA" * 0x200)], out=[(TXT, 0x200)], real=(0x675A0, 0x675C8, 0x1C840),
                 stubs={0x675F4: Stub(ret=printf_stub, args=3), 0x680CC: Stub(ret=0, args=2), 0x1C924: Stub(ret=0x8000, args=1)},
                 note="DataValid text, then each setting after its label, numbers through the formatter and version strings through the printable copy"))
add(Scenario(name="klconfig.format_board_info.no_area", function=0x1D654, args=(TXT, REC, 0x4321), ram=RAM, init=[(REC + 8, dword(0)), (TXT, b"\xAA" * 16)],
             out=[(TXT, 16)], stubs={0x680CC: Stub(ret=5, args=2), 0x1C924: Stub(ret=0x8000, args=1)}, note="no info area: a warning naming the component, 0"))
for i, code in enumerate((0x300, 0, M64)):
    add(Scenario(name="klconfig.format_board_info.name_code.%d" % i, function=0x1D654, args=(TXT, REC, code), ram=RAM, init=[(REC + 8, dword(0))],
                 stubs={0x680CC: Stub(ret=0, args=2), 0x1C924: Stub(ret=0x8000 + i, args=1)}, note="the component code goes to 0x1c924 whole"))

# ---- 0x44e7c, 0x44e84, 0x54128: return 0 whatever they are given
for i, args in enumerate([(0, 0), (1, 0xFF), (M64, M64), (0x1234, 0x5678)]):
    add(Scenario(name="klconfig.xthd_unit_always_zero.%d" % i, function=0x44E7C, args=args, note="0 for any arguments"))
    add(Scenario(name="klconfig.xthd_slot_always_zero.%d" % i, function=0x44E84, args=args, note="0 for any arguments"))
    add(Scenario(name="klconfig.cpu_hook_always_zero.%d" % i, function=0x54128, args=args, note="0 for any arguments"))

# ---- 0x451e4: bits 27:24 of the record's address into the low nibble of the word at +36
for k in range(16):
    for j, w in enumerate((0, M64 & 0xFFFFFFFF, 0x12345670, 0x8000000F, 0xA5A5A5A5)):
        rec = KSEG + (k << 24) + 0x100
        add(Scenario(name="klconfig.store_record_address_nibble.%d.%d" % (k, j), function=0x451E4, args=(rec,), ram=[(rec - 0x100, rec + 0x100)], ret_bits=0,
                     init=[(rec + 32, word(0x11111111) + word(w) + word(0x22222222))], out=[(rec + 32, 12)], note="the address nibble replaces the low four bits"))
