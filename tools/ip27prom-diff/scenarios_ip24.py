"""Scenarios for the Indy and Indigo2 PROM rebuild (`run.py --machine ip24`), one group per work package.

Inputs are synthetic, from the specs (docs/research/specs/spec-ip24prom-*.md) and the rebuild's source; nothing of
SGI's is stored here. The PROM's code is 32-bit: addresses are the sign-extended forms the R4000 family's 64-bit
registers hold, and returns compare in their low 32 bits.
"""
import random

from harness import Scenario

ALL = []

K1 = 0xFFFFFFFFA0000000           # KSEG1, sign-extended
MC = 0xFFFFFFFFBFA00000           # the memory controller
PBUS_REG = 0xFFFFFFFFBFBE9858     # the peripheral bus register the PROM reads for its board strapping
WORD = 0xFFFFFFFFA8740008         # the PROM's fetch-and-add word (uncached RAM)
BUF = 0xFFFFFFFF80100000          # a RAM window for the string and table routines
RAM = [(BUF, BUF + 0x10000), (0xFFFFFFFFA8740000, 0xFFFFFFFFA8741000)]
TABLE = 0xFFFFFFFF9FC7EEF0        # the character table in the PROM's data
R32 = 32


def add(scn):
    ALL.append(scn)
    return scn


def words(n, seed):
    r = random.Random(seed)
    return [0, 1, 0xFFFFFFFF, 0x80000000, 0x1E, 0x1F, 0xFFFFFFE1] + [r.getrandbits(32) for _ in range(n)]


# ---- package a: leaf routines and wrappers of the first slice

add(Scenario(name="a.zero", function=0x0BCF8, ret_bits=R32, note="returns 0"))
add(Scenario(name="a.nothing", function=0x48B20, ret_bits=0, note="returns with no effect"))
add(Scenario(name="a.table_ca78", function=0x0BDEC, ret_bits=R32, note="the address 0x9fc4ca78"))
add(Scenario(name="a.table_ca80", function=0x0BDF8, ret_bits=R32, note="the address 0x9fc4ca80"))
add(Scenario(name="a.caller_ra", function=0x3E230, ret_bits=R32, note="the return address as the call arrived"))
add(Scenario(name="a.stack_pointer", function=0x3E238, ret_bits=R32, note="the stack pointer as the call arrived"))

for i, v in enumerate(words(3, 1)):
    add(Scenario(name="a.read_count.%d" % i, function=0x34A40, ret_bits=R32, cp0={(9, 0): v}, note="Count read"))
    add(Scenario(name="a.read_config.%d" % i, function=0x34A64, ret_bits=R32, cp0={(16, 0): v}, note="Config read"))
    add(Scenario(name="a.read_prid.%d" % i, function=0x3E294, ret_bits=R32, cp0={(15, 0): v}, note="PRId read"))
    add(Scenario(name="a.swap_status.%d" % i, function=0x3E250, args=(v,), ret_bits=R32, cp0={(12, 0): v ^ 0x5A5A},
                 note="Status read, then written from the argument"))
    add(Scenario(name="a.swap_status_fast.%d" % i, function=0x0EAA0, args=(v,), ret_bits=R32, cp0={(12, 0): v ^ 0xA5A5},
                 note="Status read, then written from the argument in the return's delay slot"))
    add(Scenario(name="a.pbus_field.%d" % i, function=0x0AFCC, ret_bits=R32, dev={PBUS_REG: v}, note="bits 4:1 of the register"))
    add(Scenario(name="a.pbus_bit.%d" % i, function=0x0AFE4, ret_bits=R32, dev={PBUS_REG: v}, note="bit 0 of the register"))
    add(Scenario(name="a.fetch_add.%d" % i, function=0x0355C, args=(v,), ret_bits=R32, ram=RAM,
                 init=[(WORD, v.to_bytes(4, "big"))], out=[(WORD, 4)], note="the word at 0xa8740008 plus the argument, old value returned"))

add(Scenario(name="a.flush_mc", function=0x0EA90, ret_bits=0, dev={MC + 4: 0x3D402014}, note="a read of CPUCTRL0, value dropped"))
add(Scenario(name="a.store_uncached", function=0x0EAAC, args=(0x1FBD9870, 0x13), ret_bits=0,
             note="a word stored at the uncached alias of the physical address"))
for i, (a, v) in enumerate([(0x1FBDD600, 0x946D), (0x1FA00004, 0x3D402014), (0x08000000, 0xFFFFFFFF)]):
    add(Scenario(name="a.store_uncached.%d" % i, function=0x0EAAC, args=(a, v), ret_bits=0,
                 note="the address's high bits are replaced by the uncached segment"))

for bank in range(4):
    for v in (0, 0x3F800000, 0x5FFF5FFF, 0xFFFF0001, 0x12345678):
        add(Scenario(name="a.bank_half.%d.%08x" % (bank, v), function=0x019D4, args=(bank,), ret_bits=R32,
                     dev={MC + 0xC4: v, MC + 0xCC: v ^ 0xFFFF0000}, note="the bank's half of its register pair"))
add(Scenario(name="a.bank_half.negative", function=0x019D4, args=(0xFFFFFFFF,), ret_bits=R32,
             dev={MC + 0xC4: 0xAAAA5555, MC + 0xCC: 0x12345678}, note="a bank below zero reads the first register, as signed compare"))

for s, text in enumerate([b"", b"a", b"hello", b"x" * 200]):
    add(Scenario(name="a.strlen.%d" % s, function=0x441D0, args=(BUF,), ret_bits=R32, ram=RAM,
                 init=[(BUF, text + b"\0")], note="the NUL-terminated length"))
    add(Scenario(name="a.strcpy.%d" % s, function=0x4419C, args=(BUF + 0x400, BUF), ret_bits=R32, ram=RAM,
                 init=[(BUF, text + b"\0"), (BUF + 0x400, b"\xAA" * 300)], out=[(BUF + 0x400, len(text) + 4)],
                 note="the string and its NUL copied, dst returned; one byte past stays untouched"))

CTYPE = bytes((0x02 if 0x41 <= c <= 0x5A else 0x01 if 0x61 <= c <= 0x7A else 0x04 if 0x30 <= c <= 0x39 else 0) for c in range(256))
for c in (0, 0x30, 0x41, 0x5A, 0x61, 0x7A, 0xFF, 0x80):
    # the table: byte `c + 1` is the class (bit 0 set: mapped) and byte `c + 0x102` its mapping
    add(Scenario(name="a.map_char.%02x" % c, function=0x44770, args=(c,), ret_bits=R32,
                 patch=[(0x7EEF0 + 1 + i, bytes([(x & 1) | (i & 0xF0)])) for i, x in enumerate(CTYPE)] +
                       [(0x7EEF0 + 0x102 + i, bytes([(i ^ 0x20) & 0xFF])) for i in range(256)],
                 note="the byte at +0x102 when the entry's bit 0 is set, else the argument"))

for i, a in enumerate([BUF, BUF + 0x2000]):
    add(Scenario(name="a.init_head.%d" % i, function=0x433F0, args=(a,), ret_bits=0, ram=RAM,
                 init=[(a + o, b"\xEE" * 4) for o in (0, 0x300, 0x304)], out=[(a, 4), (a + 0x300, 8)],
                 note="three words stored in SGI's order"))

for name, off, target in [("call_1111c", 0x028C4, 0x1111C), ("call_110b0", 0x028E4, 0x110B0), ("call_11684", 0x02924, 0x11684),
                          ("call_116e8", 0x02944, 0x116E8), ("call_115f0", 0x029E4, 0x115F0)]:
    add(Scenario(name="a.%s" % name, function=off, ret_bits=R32, stubs={target: 0x1234_5678},
                 note="one call into %#x in SGI's frame, its result returned" % target))
add(Scenario(name="a.call_swap_status_4001", function=0x3A0A0, ret_bits=R32, stubs={0x0EAA0: 0x77}, note="Status call with 0x4001"))
add(Scenario(name="a.call_33f70_1", function=0x3E3E0, ret_bits=R32, args=(5, 6, 7), stubs={0x33F70: 0x99}, note="third argument 1"))
