"""Seeded random scenarios for package ah: the leaf routines of slice 6."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios import in_frame, printf_view
from scenarios_ae import table

GPSLOT = 0xC00000001FCE5028 - 30472
CELL = 0xC00000001FCDDDD0
MACHINE = 0x9000000010000090
BLK = FZ + 0x4000
BUF = FZ + 0x2000
DATA = [(FZ, FZ + 0x10000), (CELL + 28672, CELL + 28672 + 0x100)]

# 0x2ac04: the record's doubleword against the PROM's own (the record placed so that its +64 is that word, or elsewhere).
fuzz("ah.fn_2ac04.check_record", 0x2AC04, 6, lambda r: (r.choice((GPSLOT - 64, FZ + 0x100)),), {0x57844: ("view", 8, lambda m, a: in_frame(m, printf_view(m, a)))},
     init=lambda r, a: [(FZ + 0x100, rand_bytes(r, 80))], ret_bits=64, noise=False, note="a match and a mismatch")

# The PROM's data lies in the flash window, which the model reads as the image: the values these two routines read are patched into it.
FLASH = 0xC00000001FC00000


def cell_patch(values):
    return lambda r, a: [(CELL + off - FLASH, v(r)) for off, v in values.items()]


# 0x326d0: a byte to the output cursor.
fuzz("ah.fn_326d0.put_byte", 0x326D0, 6, lambda r: (r.getrandbits(64),), {}, ram=DATA, init=lambda r, a: [(BUF, rand_bytes(r, 16))], ret_bits=0, out=[(BUF, 16)], noise=False,
     patch=cell_patch({28712: lambda r: struct.pack(">Q", BUF)}), note="the byte written and the cursor moved")

# 0x326e8: the next byte of the stream, with the count left or run out.
fuzz("ah.fn_326e8.next_byte", 0x326E8, 20, lambda r: (), {}, ram=DATA, init=lambda r, a: [(FZ + 0x2100, rand_bytes(r, 16))], ret_bits=64, noise=False,
     patch=cell_patch({28688: lambda r: struct.pack(">Q", FZ + 0x2100), 28696: lambda r: struct.pack(">Q", r.getrandbits(64)), 28704: lambda r: struct.pack(">I", r.choice((0, 0, 1, 8)))}),
     note="a count left, a count run out")


def entries(r, a=None):
    out = table(r)
    for i in range(6):
        e = BLK + 32 + 512 * i
        out += [(e + 16, struct.pack(">H", r.choice((0xFFFF, 0, 1, 2)))), (e + 8, bytes([r.choice((0, 1, 2))])), (e + 19, bytes([r.getrandbits(8)]))]
    return out


# 0x3cdb4: a mismatch of byte +40 with the entry's neighbour sets a flag.
fuzz("ah.fn_3cdb4.mark_mismatch", 0x3CDB4, 20, lambda r: (BLK, r.randrange(4)), {}, init=entries, ret_bits=0, out=[(BLK, 3200)], noise=False,
     note="equal and different bytes")

# 0x44c94: the interface register's nibble.
fuzz("ah.fn_44c94.interface_nibble", 0x44C94, 4, lambda r: (r.choice((0, 2)),), {}, ret_bits=64, noise=False, note="the register's low nibble")


def byte_stub(m, args):
    m.model.write(args[2], bytes([args[1] & 0xFF]))
    return (-1 & M64) if args[1] & 1 else 0


# 0x46dc0: a byte of text from the record.
fuzz("ah.fn_46dc0.record_byte", 0x46DC0, 12, lambda r: (FZ + 0x100,), {0x3D2A8: (1, "g"), 0x3D138: ("call", 4, byte_stub)}, ret_bits=64, noise=False,
     note="each failure and the byte")

# 0x478d0: the local node's setting, on the machine whose word is non-zero.
fuzz("ah.fn_478d0.local_node_setting", 0x478D0, 8, lambda r: (), {0x5AC1C: (0, "p", (0, 2)), 0x2A614: (1, "g")},
     dev=lambda r, a: {MACHINE: r.choice((0, 1))}, ret_bits=64, noise=False, note="each value of the machine word")

# 0x4b33c: marks the entries.
fuzz("ah.fn_4b33c.mark_entries", 0x4B33C, 40, lambda r: (BLK,), {0x3CDEC: (2, "z"), 0x3CDB4: (2, "z")}, init=lambda r, a: table(r),
     dev=lambda r, a: {MACHINE: r.choice((0, 1))}, ret_bits=64, noise=False, note="no entries, hubs and routers on each machine word")
