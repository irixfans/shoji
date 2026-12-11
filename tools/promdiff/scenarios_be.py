"""Seeded random scenarios for package be: 27 functions no slice runs (0x2321c to 0x28820): the ring of 24-byte entries, the nibble helpers, the table-address
getters and their dispatcher, the small report and parse routines, the two memory checks and the trap address decoder."""
import struct

from fuzz import FZ, FZ_WIN, fuzz, rand_bytes
from harness import Scenario
from scenarios import GP, NODE_RAM, add

BUF = FZ + 0x400
OUT = FZ + 0x2400

# 0x2321c, 0x23258, 0x234f8: the ring. The index bytes are small, equal, unequal and 255 (the last entry).
fuzz("be.fn_2321c.ring_take", 0x2321C, 10, lambda r: (BUF, OUT), {}, noise=False, ret_bits=64,
     init=lambda r, a: [(BUF, rand_bytes(r, 6200)), (BUF + 1, bytes([r.choice((0, 1, 2, 9, 254, 255))]))], out=[(OUT, 24), (BUF, 8)],
     note="an entry's word and two doublewords copied out, the index byte stepped")
fuzz("be.fn_23258.ring_empty", 0x23258, 12, lambda r: (BUF,), {}, noise=False, ret_bits=64,
     init=lambda r, a: [(BUF, (lambda b: bytes([b, r.choice((b, b ^ 1, b ^ 0x80, r.getrandbits(8)))]))(r.getrandbits(8)))], note="the two bytes equal and not")
fuzz("be.fn_234f8.ring_clear", 0x234F8, 2, lambda r: (BUF,), {}, noise=False, ret_bits=64, init=lambda r, a: [(BUF, rand_bytes(r, 8))], out=[(BUF, 8)],
     note="two bytes cleared and the rest left")

# 0x23884 to 0x238dc: nibble helpers; the index runs past 15 and wraps.
fuzz("be.fn_23884.nibble_set", 0x23884, 12, lambda r: (r.getrandbits(64), r.choice((0, 1, 7, 15, 16, 17, 31, 40)), r.choice((0, 5, 0xF, 0x1F, r.getrandbits(64)))), {},
     noise=False, ret_bits=64, note="the nibble replaced, the value not masked")
fuzz("be.fn_238a4.nibble_get", 0x238A4, 10, lambda r: (r.getrandbits(64), r.choice((0, 1, 7, 15, 16, 17, 31, 40))), {}, noise=False, ret_bits=64, note="each nibble and the wrap")
fuzz("be.fn_238b4.nibbles_low", 0x238B4, 14, lambda r: (r.getrandbits(64), r.choice((0, 1, 2, 7, 8, 15, 16, 17, 20, 33))), {}, noise=False, ret_bits=64,
     note="zero nibbles, each count and the counts past 16")


def run_word(r):
    """A word with a zero nibble from 1 up (so the walk ends) and nibble 0 zero one time in five."""
    w = r.getrandbits(64) & ~(0xF << (4 * r.randrange(1, 16)))
    if r.random() < 0.2:
        return w & ~0xF
    return w if w & 0xF else w | r.randrange(1, 16)


fuzz("be.fn_238dc.nibble_run", 0x238DC, 14, lambda r: (run_word(r),), {}, noise=False, ret_bits=64, budget=2000,
     note="nibble 0 zero, and the first zero nibble at each place; all sixteen non-zero never ends and is not run")

# 0x24008: the dispatcher runs the getters it jumps to; the index is below, inside and above the table.
TABLE = (0x240AC, 0x240A0, 0x24094, 0x24088, 0x2407C, 0x24070, 0x24038, 0x24064, 0x24058, 0x2404C, 0x24040)
for i in (-12, -11, -10, -9, -7, -5, -4, -1, 0, 1, 5):
    add(Scenario("be.fn_24008.dispatch.%d" % i, 0x24008, args=(i & 0xFFFFFFFFFFFFFFFF,), regs={"gp": GP}, real=TABLE,
                 note="index %d: the getter the table names, or the object past the table" % i))

# 0x24040 to 0x240ac: one address each.
for off in (0x24040, 0x2404C, 0x24058, 0x24064, 0x24070, 0x2407C, 0x24088, 0x24094, 0x240A0, 0x240AC):
    add(Scenario("be.fn_%05x.table_addr" % off, off, regs={"gp": GP}, note="the doubleword at the gp slot plus the constant"))

# 0x25d0c: the callee answers -1, 0, 1 or 2 in turn.
fuzz("be.fn_25d0c.write_two", 0x25D0C, 10, lambda r: (BUF, r.getrandbits(64), r.getrandbits(64)), {0x3D2A8: (1, "g"), 0x3D138: (4, "g")}, noise=False, ret_bits=64,
     note="a failure at each of the three calls and none")

# 0x25d84: the two flag words.
fuzz("be.fn_25d84.apply_flags", 0x25D84, 8, lambda r: (), {0x580E8: (1, "z"), 0x3F80: (0, "a"), 0x47174: (1, "s")}, noise=False, ret_bits=64,
     note="bits 49 and 48 of the two readings, in each combination")

# 0x26268 and 0x262bc: the check answers zero and non-zero.
fuzz("be.fn_26268.report_37e30", 0x26268, 4, lambda r: (), {0x37E30: (0, "b"), 0x57844: "printf", 0x58B30: (1, "s"), 0x32740: (1, "s")}, noise=False, ret_bits=64,
     regs={"gp": GP}, note="the check zero (one line) and not (a line, a call and a delay)")
fuzz("be.fn_262bc.report_5aa30", 0x262BC, 4, lambda r: (), {0x5AA30: (0, "b"), 0x57844: "printf", 0x58B30: (1, "s"), 0x32740: (1, "s")}, noise=False, ret_bits=64,
     regs={"gp": GP}, note="the check zero (one line) and not (a line, a call and a delay)")


def digits(r):
    """A string of digits, sometimes with a stray byte, a leading prefix's worth of bytes or no digits."""
    n = r.choice((0, 1, 2, 4, 5, 6, 8, 12))
    s = bytearray(r.choice(b"0123456789") for _ in range(n))
    if s and r.random() < 0.3:
        s[r.randrange(len(s))] = r.choice((0x2F, 0x3A, 0x20, 0x41, 0xFF, 0))
    return bytes(s) + b"\0" + rand_bytes(r, 8)


fuzz("be.fn_26d94.parse_decimal", 0x26D94, 24, lambda r: (BUF,), {0x41E5C: ("callrng", 2, lambda r: (lambda hit: lambda m, a: a[0] + hit)(r.choice((0, 1)))),
                                                                   0x54E20: ("callrng", 1, lambda r: (lambda n: lambda m, a: n)(r.choice((0, 1, 2, 3, 7))))},
     noise=False, ret_bits=64, regs={"gp": GP}, init=lambda r, a: [(BUF, digits(r))], note="strings with and without the prefix, digits and strays, values past 16 bits")

# 0x2702c: bits 7:4 equal to 5 and not.
fuzz("be.fn_2702c.even_unless_5x", 0x2702C, 24, lambda r: (r.choice((0x50, 0x5F, 0x51, 0x40, 0x60, 0x10, 0x30, 0x70, 0xB0, 0xD0, 0x150, 0x4F, 0x4E, 0, 1, 2, 0xFF, r.getrandbits(64))),), {}, noise=False, ret_bits=64,
     note="the 0x5x case and each parity")

# 0x280f8: the node number, the wait and the line.
fuzz("be.fn_280f8.local_wait_report", 0x280F8, 3, lambda r: (), {0x5AC1C: (0, "s"), 0x2B948: (2, "z"), 0x57844: "printf"}, noise=False, ret_bits=64, regs={"gp": GP},
     note="the call on the local node, then the line")

# 0x2812c: the alias check. In RAM the 0x55 reads back; at a device address the read is the seeded word.
RAM2 = FZ_WIN + [(NODE_RAM + (n << 32) + 0x4020000, NODE_RAM + (n << 32) + 0x4022000) for n in (0, 2)] + [(NODE_RAM + (n << 32) + 0x20000, NODE_RAM + (n << 32) + 0x22000) for n in (0, 2)]
fuzz("be.fn_2812c.alias_test_ram", 0x2812C, 8, lambda r: (NODE_RAM + (r.choice((0, 2)) << 32) + 0x20000, r.choice((0, 1, 5))),
     {0x4D28C: (3, "z"), 0x47364: (3, "z"), 0x2B948: (2, "z")}, noise=False, ret_bits=64, regs={"gp": GP}, ram=RAM2,
     init=lambda r, a: [(a[0], rand_bytes(r, 16))], out=[(a_, 16) for a_ in (NODE_RAM + 0x20000, NODE_RAM + 0x4020000)], note="flag clear and set, nodes 0 and 2, the read returning 0x55")
fuzz("be.fn_2812c.alias_test_dev", 0x2812C, 8, lambda r: (0x9800000000400000 + (r.choice((0, 2, 3)) << 32), r.choice((0, 1, 5))),
     {0x4D28C: (3, "z"), 0x47364: (3, "z"), 0x2B948: (2, "z")}, noise=False, ret_bits=64, regs={"gp": GP}, note="the read not 0x55: the aliased region differs")

# 0x28820: the saved context. Cause bit 31 (branch delay), the opcode below and above 26, the read faulting.
CTX = FZ + 0x1000


def trap_ctx(r, a):
    cause = r.choice((0, 0x80000000, 0x80000000, 0x10, 0xFFFFFFFF80000000, 0x7FFFFFFF))
    bd = cause & 0x80000000
    pc = BUF + 0x800
    op = r.choice((0, 3, 25, 26, 32, 35, 40, 43, 55, 63, r.randrange(64)))
    word = (op << 26) | (r.randrange(32) << 21) | (r.randrange(32) << 16) | r.choice((0, 8, 0x7FFF, 0x8000, 0xFFF8, r.getrandbits(16)))
    return [(CTX, rand_bytes(r, 256)), (CTX + 264, struct.pack(">Q", cause & 0xFFFFFFFFFFFFFFFF)), (CTX + 272, struct.pack(">Q", pc)),
            (pc + (4 if bd else 0), struct.pack(">I", word))]


fuzz("be.fn_28820.trap_address", 0x28820, 24, lambda r: (CTX,),
     {0x5AEE4: ("callrng", 2, lambda r: (lambda v: lambda m, a: (m.model.write(a[1], bytes(8)), v)[1])(r.choice((0, 0, 0, 1)))), 0x5AF4C: (1, "z")}, noise=False, ret_bits=64,
     init=trap_ctx, note="a plain and a delay-slot trap, opcodes either side of 26, and the catcher reporting a fault")
