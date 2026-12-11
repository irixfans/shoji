"""Seeded scenarios for package ip27-misc-1: fifteen scattered CPU PROM routines (a router NIC read, TLB printing, the XboxNasid variable, a
console UART set-up, two Hub widget helpers, the system controller interrupt message and the permanent CPU disable). Callees are stubs."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios_nw06 import PF, pick, scripted

OUT = FZ + 0x3000
IOC3 = 0x9200000008000000


def nibble_writer(vals):
    """0x53954: stores a doubleword whose low nibble is the NIC kind (1 selects the read path)."""
    return scripted(4, lambda r: (r.choice(vals), [(3, r.choice((1, 1, 0x21, 2, 0xf1, r.getrandbits(64))).to_bytes(8, "big"))]))


# 0x216f8: the kind lookup failing, the wrong kind (-8), the reader or the ROM read failing, and a stamp when the output stays zero.
fuzz("ip27_misc_1.fn_216f8.read_router_nic", 0x216F8, 40, lambda r: (r.getrandbits(8), OUT),
     {0x53954: nibble_writer((0, 0, 0, -1, 3)), 0x3E054: pick(3, (0, 0, -1, -4)), 0x3DED8: scripted(4, lambda r: (r.choice((0, 0, -3, 5)), [(1, rand_bytes(r, 8))])),
      0x5AD4C: pick(0, (0x1234, 0, M64))},
     noise=False, ret_bits=64, out=[(OUT, 16)], init=lambda r, a: [(OUT, r.choice((bytes(8), rand_bytes(r, 8))) + rand_bytes(r, 8))],
     note="every failure of the three reads, the success that leaves the output set, and the stamp")

# 0x2efec and 0x2f0e8: the three words and the flag letters of each half.
fuzz("ip27_misc_1.fn_2efec.print_tlb_entry", 0x2EFEC, 24, lambda r: (r.getrandbits(8),),
     {0x5840: pick(1, (0, M64, 0xFFFFFFFFFFFFE0FF, 0x123456789ABCDEF0)), 0x5884: scripted(2, lambda r: (r.getrandbits(64) & r.choice((M64, 0xFFFF)), [])), 0x57844: PF},
     noise=False, ret_bits=0, note="the entry words with every combination of dirty, valid and global in each half")
fuzz("ip27_misc_1.fn_2f0e8.print_tlb_slots", 0x2F0E8, 14, lambda r: (r.choice((M64, M64 - 4, 0, 1, 63, 64, 65, 1 << 31, 1 << 40, r.getrandbits(64))),),
     {0x2EFEC: (1, "b"), 0x57844: PF}, noise=False, ret_bits=0, note="negative (all slots), in range, 64 and above, and wide values")

# 0x38fe0: the select word picks which of the two bits is cleared.
fuzz("ip27_misc_1.fn_38fe0.disable_cpu_permanently", 0x38FE0, 8, lambda r: (), {0x57844: PF, 0x5AC1C: pick(0, (0, 2, 5)), 0x5AA80: pick(0, (0, 1)), 0x38EE8: (2, "b")},
     noise=False, ret_bits=0, note="the node and processor numbers handed on and the message")

# 0x394bc: the number text and the variable write.
fuzz("ip27_misc_1.fn_394bc.set_xbox_nasid_variable", 0x394BC, 8, lambda r: (r.getrandbits(8), r.getrandbits(16)),
     {0x581B4: pick(3, (0,)), 0x55104: pick(4, (0, 1, -1))}, noise=False, ret_bits=64, note="the id formatted and set on the node; the setter's result returned")

# 0x3e7cc: the UART programming sequence, with random status and data reads.
fuzz("ip27_misc_1.fn_3e7cc.program_ioc3_uart", 0x3E7CC, 6, lambda r: (IOC3 + (r.getrandbits(3) << 32),), {}, noise=False, ret_bits=64,
     note="the ten stores and three reads of the console UART, the data byte returned")

# 0x44d8c and 0x45350: a Hub register bit and the delay gated by a PROM flag word.
fuzz("ip27_misc_1.fn_44d8c.ii_wcr_set_bit4", 0x44D8C, 8, lambda r: (r.getrandbits(2),), {0x45BC: (1, "a")}, noise=False, ret_bits=0,
     note="the widget control register read, bit 4 set, then the wait")
for flag in (0, 1, 0x100):
    fuzz("ip27_misc_1.fn_45350.delay_unless_flagged.%d" % flag, 0x45350, 4, lambda r: (r.getrandbits(32),), {0x5AD88: (1, "a")}, noise=False, ret_bits=0,
         patch=lambda r, a, f=flag: [(0xD1CF8, struct.pack(">I", f))], note="the wait taken with the flag word clear and skipped with it set")

# 0x5aa38: a waiting message.
fuzz("ip27_misc_1.fn_5aa38.handle_l1_interrupt", 0x5AA38, 8, lambda r: (r.getrandbits(8), r.getrandbits(32) | 0xFFFFFFFF80000000),
     {0x5AA30: pick(1, (0, 1, 7)), 0x5AA28: (1, "b")}, noise=False, ret_bits=0, note="no message, and a message announced then printed")
