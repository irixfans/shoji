"""Scenarios for the IP35 PROM rebuild (`run.py --machine ip35`), one group per work package.

Inputs are synthetic, from the specs (docs/research/specs/spec-ip35prom-*.md) and the rebuild's source; nothing of
SGI's is stored here. A scenario's `reach` events prove the stock run took the path it claims.
"""
import itertools
import random
import struct

from harness import SENTINEL, STACK_SIZE, STACK_TOP, Scenario, Stub

ALL = []

DIVIDER = 0x9200000001604200       # the node-local block's real-time clock divider
COUNTER = 0x9200000001030100       # the real-time counter
CONFIG = 0x9000000018000060        # the CPU configuration record in the boot flash, uncached


def add(scn):
    # QEMU schedules the two processors by instruction count, so a rebuilt function must retire SGI's.
    scn.same_count = True
    ALL.append(scn)
    return scn


# ---- package a (flash 0x6b600-0x6b84c): the microsecond timer

def divider_values(n, seed):
    """Divider register values: the field in bits 13:4 anywhere in its range, other bits random."""
    r = random.Random(seed)
    return [(r.getrandbits(64) & ~0x3FF0) | (r.randrange(0x400) << 4) for _ in range(n)]


for i, (bus, rt) in enumerate([(200_000_000, 1_250_000), (133_000_000, 1_250_000), (1 << 40, 3), (7, 9), (0, 5),
                               (2, 1), (3, 1), (0xFFFFFFFFFFFFFFFF, 0x10001)]):
    add(Scenario(
        name="a.timer_start.%d" % i, function=0x6B600, ret_bits=0,
        dev={CONFIG + 0x18: bus, CONFIG + 0x20: rt},
        note="the divider and counter writes and the quotient of the record's two clocks, in SGI's order"))

for i, v in enumerate(divider_values(12, 1)):
    add(Scenario(name="a.timer_hold.%d" % i, function=0x6B68C, ret_bits=0, dev={DIVIDER: v},
                 note="bit 0 of the divider cleared, the rest written back as read"))
    add(Scenario(name="a.timer_release.%d" % i, function=0x6B6B4, ret_bits=0, dev={DIVIDER: v},
                 note="bit 0 of the divider set, the rest written back as read"))

for i, v in enumerate(divider_values(12, 2)):
    r = random.Random(100 + i)
    us = [0, 1, 200, 0xFFFFFFFF, 1 << 56, r.getrandbits(64), r.getrandbits(40)][i % 7]
    add(Scenario(name="a.timer_set.%d" % i, function=0x6B6D8, args=(us,), ret_bits=0, dev={DIVIDER: v},
                 note="microseconds scaled by 200 (modulo 2^64) over the divider's ticks, stored to the counter"))

for i, v in enumerate(divider_values(12, 3)):
    r = random.Random(200 + i)
    c = [0, 1, 0xFFFFFFFFFFFFFFFF, 1 << 63, r.getrandbits(64), r.getrandbits(48), 200][i % 7]
    add(Scenario(name="a.timer_read.%d" % i, function=0x6B73C, dev={DIVIDER: v, COUNTER: c},
                 note="the counter times the divider's ticks (modulo 2^64) over 200, divider read first"))


def ticking(start, step):
    """A counter that advances `step` on each read; the count lives in the run's own state, so each run starts at `start`."""
    def read(machine, address, width):
        n = machine.state.get(address, 0)
        machine.state[address] = n + 1
        return start + n * step
    return read


for i, (us, step, div) in enumerate([(5, 3, 0x1230), (100, 7, 0x0), (1, 1, 0x3FF0), (0, 1, 0x40)]):
    add(Scenario(name="a.delay.%d" % i, function=0x6B79C, args=(us,), ret_bits=0, budget=2_000_000,
                 dev={DIVIDER: div, COUNTER: ticking(10, step)},
                 note="the wait reads the counter until it passes the deadline; SGI's instructions, so the same pass"))


# ---- package b: leaf routines of the first slice

CPU_NUM = 0x9200000001000020
SCRATCH3 = 0x9200000001608018
BUF = 0xFFFFFFFF80100000
RAM = [(BUF, BUF + 0x10000)]
WORDS = [0, 1, 2, 0xFFFFFFFFFFFFFFFF, 0x8000000000000000, 0x12345678ABCDEF01, 0x10000, 0xFFFE0000]

for i, v in enumerate(WORDS):
    add(Scenario(name="b.set_f3.%d" % i, function=0x3A2C, args=(v,), ret_bits=0, note="$f3 written from the argument"))
    add(Scenario(name="b.get_f3.%d" % i, function=0x3A38, regs={"f3": v}, note="$f3 returned"))
    add(Scenario(name="b.f0_bit16.%d" % i, function=0x3A70, regs={"f0": v}, note="bit 16 of $f0"))
    add(Scenario(name="b.set_f4.%d" % i, function=0x3A80, args=(v,), ret_bits=0, note="$f4 written from the argument"))
    add(Scenario(name="b.set_lladdr.%d" % i, function=0x6B890, args=(v,), ret_bits=0, note="LLAddr written from the argument"))
for i, n in enumerate([0, 1, 2, 7, 1000]):
    add(Scenario(name="b.count_down.%d" % i, function=0x40E0, args=(n,), ret_bits=0, budget=100000,
                 note="a counted loop: the instruction count is SGI's"))
for i, v in enumerate([0, 1, 2, 3, 0xFFFFFFFFFFFFFFFF]):
    add(Scenario(name="b.cpu_number.%d" % i, function=0x6B530, dev={CPU_NUM: v}, note="the processor interface's CPU number read"))
add(Scenario(name="b.clear_scratch3.0", function=0x66DC, ret_bits=0, note="a zero doubleword written to local scratch 3"))
for i, (a, b) in enumerate([(0x11, 0x22), (0xFFFFFFFFFFFFFFFF, 0), (0x123456789ABCDEF0, 0x0FEDCBA987654321)]):
    node = BUF - 0x400000
    add(Scenario(name="b.copy_pair.%d" % i, function=0xB4D8, args=(node, BUF + 0x100), ret_bits=0, ram=RAM,
                 init=[(node + 0x400220, a.to_bytes(8, "big")), (node + 0x400228, b.to_bytes(8, "big"))],
                 dev={}, out=[(BUF + 0x100 + 184, 16)], note="two doublewords copied between records"))
for i, w in enumerate([0, 2, 0xFFFFFFFF, 0x5555AAAA, 0xFFFFFFFD]):
    add(Scenario(name="b.clear_flag.%d" % i, function=0xFA38, args=(BUF,), ret_bits=0, ram=RAM,
                 init=[(BUF + 732, w.to_bytes(4, "big"))], out=[(BUF + 732, 4)], note="bit 1 of the flag word cleared, the others kept"))
for i, (idx, v) in enumerate([(0, 0x11), (2, 0xFFFFFFFFFFFFFFFF), (100, 0x123456789ABCDEF0)]):
    add(Scenario(name="b.table_store.%d" % i, function=0x128F4, args=(BUF, idx, v), ret_bits=0, ram=RAM,
                 init=[(BUF, (BUF + 0x1000).to_bytes(8, "big"))], out=[(BUF + 0x1000 + idx * 4, 8)],
                 note="a doubleword stored at the table base plus four times the index"))


# ---- package c: leaf routines of slice 2

NODE = 0x9200000001C00000          # node n's register block at +(n << 33)
NODE_B = 0x9200000001800000


def word(v):
    return (v & 0xFFFFFFFF).to_bytes(4, "big")


W32 = [0, 1, 0x10, 0x20, 0x30, 0xFFFFFFCF, 0xFFFFFFFF, 0x80000000, 0x5555AAAA]
add(Scenario(name="c.one_a.0", function=0x29EBC, note="returns 1"))
add(Scenario(name="c.one_b.0", function=0x683B0, note="returns 1"))
add(Scenario(name="c.zero.0", function=0x30CCC, note="returns 0"))
for i, w in enumerate(W32):
    add(Scenario(name="c.mode_is_zero.%d" % i, function=0x4C81C, args=(BUF,), ram=RAM, init=[(BUF + 36, word(w))],
                 note="bits 5:4 of the word at +36 tested against zero"))
for i, (idx, v) in enumerate([(0, 0x11), (1, 0x22), (5, 0xFFFFFFFFFFFFFFFF), (0xFFFFFFFF, 7), (0x1FFFFFFFF, 8), (0xFFFFFFFD, 9)]):
    add(Scenario(name="c.table_store8.%d" % i, function=0x132B8, args=(BUF, idx, v), ret_bits=0, ram=RAM,
                 init=[(BUF, (BUF + 0x1000).to_bytes(8, "big"))], out=[(BUF + 0x1000 - 64, 128)],
                 note="the index doubled as a 32-bit number, times four, from the table base"))
for i, n in enumerate([0, 1, 7, 8, 0xFF, 0x1_0000_0003, 13]):
    add(Scenario(name="c.slot_flag.%d" % i, function=0x4BDD4, args=(BUF, n), ram=RAM,
                 init=[(BUF + 64 * k + 284, word(0x5A5A5A5A + k)) for k in range(8)],
                 note="bit 0 of the word at the 64-byte slot (n & 7), +284"))
for i, w in enumerate([0, 6, 0xFFFFFFF9, 0xFFFFFFFF, 0x80000000]):
    add(Scenario(name="c.enable_bits.%d" % i, function=0x2C7A4, args=(BUF,), ret_bits=0, ram=RAM,
                 init=[(BUF + 8, (BUF + 0x2000).to_bytes(8, "big")), (BUF + 0x2004, word(w))], out=[(BUF + 0x2000, 16)],
                 note="bits 2:1 set in one word, 0xff00 stored in another"))
add(Scenario(name="c.clear_scratch3_b.0", function=0x641B8, ret_bits=0, note="a zero doubleword written to local scratch 3"))
for i, b in enumerate([(0, 0, 0), (1, 2, 3), (0xFF, 0xFF, 0xFF), (0x80, 0, 0x80), (0, 0xFF, 0x7F)]):
    add(Scenario(name="c.load24.%d" % i, function=0x1C9B4, args=(BUF + 0x100,), ram=RAM, init=[(BUF + 0x100, bytes(b))],
                 note="three bytes, least significant first"))
for i, (base, off) in enumerate([(0, 3), (0, 0), (BUF + 0x100, 0), (BUF + 0x100, 5), (BUF + 0x100, 0x1_0000_0002 - 0x1_0000_0000)]):
    add(Scenario(name="c.byte_at.%d" % i, function=0x29DF0, args=(base, off), ram=RAM,
                 init=[(BUF + 0x100, bytes(range(0x90, 0xA0)))], note="a null base returns 0, else one byte"))
for i, (v, f) in enumerate([(0x11, 0), (0x22, 1), (0xFF, 2), (0x80, 0xFFFFFFFF00000000), (0x7F, 0)]):
    add(Scenario(name="c.store_byte_pair.%d" % i, function=0x2AFC0, args=(BUF - 0x20000, v, f), ret_bits=0, ram=RAM,
                 out=[(BUF + 360, 24)], note="the byte goes to +368 for a set flag and to +376 for a clear one"))
for i, (a, b) in enumerate([(0, 0), (1, 1), (2, 5), (3, 5), (4, 0xFFF), (0xFFFFFFFFFFFFFFFF, 1), (0x80000000, 0x10000),
                            (0x7FFFFFFF, 0x1F), (2, 0x7FFFFFFFF)]):
    add(Scenario(name="c.pack_fields.%d" % i, function=0x2C0D8, args=(a, b), note="two small fields packed in the high bits of a word"))
for i, w in enumerate([0, 1, 0x80000000]):
    add(Scenario(name="c.claim.%d" % i, function=0x67D28, args=(BUF,), ram=RAM,
                 init=[(BUF + 320, word(w)), (BUF + 424, word(0x1111)), (BUF + 432, word(0x2222))],
                 out=[(BUF + 320, 4), (BUF + 424, 12)], note="a word set and two cleared only when it was zero; 1 both ways"))
for i, (idx, w) in enumerate([(0, 0xFFFFFFFF), (0, 5), (1, 0xFFFFFFFF), (3, 0xFFFFFFFE), (2, 0x7FFFFFFF)]):
    add(Scenario(name="c.entry_in_use.%d" % i, function=0xD7B8, args=(BUF, idx), ram=RAM,
                 init=[(BUF + 24 * idx + 328, word(w))], note="a 24-byte entry's word against -1"))
for i, w in enumerate([0, 1, 0x1234, 0xFFFF, 0x8000, 0x7FFF]):
    add(Scenario(name="c.set_windows.%d" % i, function=0x13280, args=(BUF,), ret_bits=0, ram=RAM,
                 init=[(BUF + 152, word(w))], out=[(BUF + 160, 24)], note="four addresses made from a base shifted left 16"))
for i, x in enumerate([0, 1, 3, 7, 0x8000000000000000, 0xFFFFFFFFFFFFFFFF, 0x123456789ABCDEF0, 0x100000000]):
    add(Scenario(name="c.parity64.%d" % i, function=0x38A0, args=(x,), note="even or odd number of set bits"))
for i, w in enumerate([0, 0x40000000, 0xFFFFFFFF, 0x12345678]):
    add(Scenario(name="c.device_setup.%d" % i, function=0x2B094, args=(BUF,), ret_bits=0, ram=RAM,
                 init=[(BUF + 44, word(w))], out=[(BUF + 40, 24)], note="a fixed sequence of word stores, bit 30 of one cleared"))
for i, (n, v, old) in enumerate([(0, 0x3F, 0), (0, 0x7F, 0xFFFFFFFFFFFFFFFF), (1, 5, 0x123456789ABCDEF0), (1, 0xFFFFFFFFFFFFFFC0, 0x3F)]):
    reg = NODE + (n << 33) + 296
    add(Scenario(name="c.set_low6.%d" % i, function=0x4E878, args=(n, v), ret_bits=0, dev={reg: old},
                 note="bits 5:0 of a node register replaced"))
for i, n in enumerate([0, 1]):
    add(Scenario(name="c.init_node_regs.%d" % i, function=0x4EE60, args=(n,), ret_bits=0, note="four stores to a node's registers"))
    add(Scenario(name="c.clear_node_table.%d" % i, function=0x4E838, args=(n,), ret_bits=0, budget=1000,
                 note="sixty doubleword stores of zero over a node's table"))
for i, s in enumerate([b"", b"a", b"hello", b"x" * 40]):
    add(Scenario(name="c.str_len.%d" % i, function=0x675A0, args=(BUF + 0x100,), ram=RAM, init=[(BUF + 0x100, s + b"\0")],
                 note="the length of a string"))
    add(Scenario(name="c.str_copy.%d" % i, function=0x675C8, args=(BUF + 0x400, BUF + 0x100), ram=RAM,
                 init=[(BUF + 0x100, s + b"\0Q"), (BUF + 0x400, b"\xAA" * 64)], out=[(BUF + 0x400, 64)],
                 note="the string and its terminator copied, the return is the destination"))
for i, (s, n) in enumerate([(b"", 0), (b"abc", 0), (b"abc", 1), (b"abc", 3), (b"abc", 4), (b"abc", 10), (b"x" * 20, 5)]):
    add(Scenario(name="c.str_copy_n.%d" % i, function=0x18514, args=(BUF + 0x400, BUF + 0x100, n), ram=RAM,
                 init=[(BUF + 0x100, s + b"\0Q" + b"Z" * 30), (BUF + 0x400, b"\xAA" * 64)], out=[(BUF + 0x3F8, 80)],
                 note="a bounded string copy: the byte before the limit and the terminator cases"))
add(Scenario(name="c.save_context.0", function=0x6B8C0, args=(BUF,), ram=RAM, out=[(BUF, 88)], note="eleven registers saved, zero returned"))

GP = BUF + 0x9000
for i, (n, ptr, v) in enumerate([(0, 0x9200000001C00000, 0xABCD), (1, 0x9200000001C00000, 0xFFFF), (0, 0x9200000000000000, 0x10)]):
    add(Scenario(name="c.node_nibble.%d" % i, function=0x53208, args=(n,), ram=RAM, regs={"gp": GP},
                 init=[(GP - 32432, ptr.to_bytes(8, "big"))], dev={ptr + (n << 33) + 32: v},
                 note="the low nibble of a node register, the base from the global pointer table"))
for i, v in enumerate([0, 1, 0x7FFF, 0x8000, 0xFFFF, 0x123456789ABC8001]):
    add(Scenario(name="c.cpu_number16.%d" % i, function=0x17268, dev={CPU_NUM: v}, note="the CPU number register sign-extended from 16 bits"))
for i, n in enumerate([0, 1, 3]):
    add(Scenario(name="c.set_node_reg.%d" % i, function=0x4DBEC, args=(n,), ret_bits=0, note="0xff01 stored to a node register"))
add(Scenario(name="c.set_scratch1.0", function=0x125C, ret_bits=0, note="0x07f80000 stored to local scratch 1"))
for i, v in enumerate([0, 0xFF, 0xFF00000000, 0x123456789ABCDEF0, 0xFFFFFFFFFFFFFFFF]):
    add(Scenario(name="c.local_byte.%d" % i, function=0x6B5D0, dev={0x9200000001600000: v}, note="bits 39:32 of a local block register"))
for i, (x, k) in enumerate([(0x11, 0), (0x66, 5), (0xFFFFFFFF, 3), (0x1_0000_0033, 2), (0x77, 5), (0, 0), (-1, 0)]):
    tbl = BUF + 0x200
    ptr = tbl - 0xB0000 + 3104
    words = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66]
    words[k] = x & 0xFFFFFFFF
    add(Scenario(name="c.in_word_table.%d" % i, function=0x2C768, args=(x & 0xFFFFFFFFFFFFFFFF,), ram=RAM, regs={"gp": GP},
                 init=[(GP - 31480, (ptr & 0xFFFFFFFFFFFFFFFF).to_bytes(8, "big"))] + [(tbl + 4 * j, word(w)) for j, w in enumerate(words)],
                 note="a six-word table searched, 32-bit words compared as signed 64-bit values"))
for i, (cpu, v) in enumerate([(0, 0x1234), (1, 0xFFFFFFFFFFFFFFFF), (3, 5)]):
    add(Scenario(name="c.set_cpu_slot.%d" % i, function=0x6B54C, args=(v,), ret_bits=0, dev={CPU_NUM: cpu},
                 note="a value stored to the processor's slot, address from the CPU number"))
for i, (a, b) in enumerate([(0, 0), (0x1234, 0x56), (0xFFFF, 0xFF), (0x8000, 0x7F), (0xFFFFFFFF, 0x1), (0x80000000, 0)]):
    add(Scenario(name="c.crc16_step.%d" % i, function=0xD700, args=(a, b), note="one step of a table-driven 16-bit checksum, the table read from flash"))
for i, (n, fl, w) in enumerate([(0, 0, 0), (3, 2, 0x10), (9, 3, 0xFFFFFFFF), (7, 1, 0x80000000), (0, 0xFFFFFFFFFFFFFFFF, 5)]):
    add(Scenario(name="c.slot_set.%d" % i, function=0x4D5D4, args=(BUF, n, fl), ret_bits=0, ram=RAM,
                 init=[(BUF + 64 * k + 284, word(w + k * 4)) for k in range(8)], out=[(BUF, 0x200)],
                 note="bit 0 of a slot's word set, and bit 1 when flag bit 1 is set"))


# ---- package d: more leaf routines of slice 2

def dword(v):
    return (v & 0xFFFFFFFFFFFFFFFF).to_bytes(8, "big")


def line_slot(addr, table):
    """Where 0x556d4 and 0x554f8 keep the check word of the 16 bytes at `addr`."""
    return (addr & (127 << 33)) | ((((addr >> 3) & 0x3FFFFFFE) ^ 6)) | table


R = random.Random(35)
T_OFF = GP - 32208
for i, (c, s) in enumerate([(ord("l"), b"hello"), (ord("h"), b"hello"), (ord("z"), b"hello"), (0, b"hello"), (0x16C, b"hello"),
                            (ord("o"), b"hello"), (ord("a"), b"")]):
    add(Scenario(name="d.find_byte.%d" % i, function=0x57264, args=(BUF + 0x100, c), ram=RAM, init=[(BUF + 0x100, s + b"\0")],
                 note="a pointer to the first matching byte, or null at the terminator"))
for i in range(4):
    words, flags = [R.getrandbits(64) & ~(1 << 58) for _ in range(15)], [R.getrandbits(64) for _ in range(15)]
    if i == 0:
        flags = [1 << 48] * 15
    if i == 1:
        flags = [0] * 15
    add(Scenario(name="d.copy_flagged_words.%d" % i, function=0xB4F4, args=(BUF - 0x400000, BUF + 0x1000), ret_bits=0, ram=RAM,
                 init=[(BUF + 0x400 + 32 * k, dword(words[k])) for k in range(15)] + [(BUF + 0x410 + 32 * k, dword(flags[k])) for k in range(15)],
                 out=[(BUF + 0x1000, 160)], note="fifteen doublewords copied, bit 58 set from bit 48 of the next one"))
for i, c in enumerate([0, 0x41, 0xFF, 0x1234]):
    add(Scenario(name="d.put_byte_inc.%d" % i, function=0x3C994, args=(c, BUF + 0x100), ram=RAM,
                 init=[(BUF + 0x100, dword(BUF + 0x200))], out=[(BUF + 0x100, 8), (BUF + 0x1F8, 16)],
                 note="a byte stored through a pointer that is then advanced"))
for i, fill in enumerate([0, 0xA5]):
    add(Scenario(name="d.seq_regs_a.%d" % i, function=0x45AE0, args=(BUF - 0x20000,), ram=RAM, init=[(BUF + 360, bytes([fill]) * 32)],
                 out=[(BUF + 360, 32)], note="eight byte stores, then reads of two of the registers"))
    add(Scenario(name="d.seq_regs_b.%d" % i, function=0x45B38, args=(BUF - 0x20000,), ram=RAM, init=[(BUF + 360, bytes([fill]) * 32)],
                 out=[(BUF + 360, 32)], note="eight byte stores to the neighbouring set, then the same two reads"))
for i, c in enumerate([0, 47, 48, 57, 58, 64, 65, 70, 90, 91, 96, 97, 102, 122, 123, 255, 0x130]):
    add(Scenario(name="d.digit_value.%d" % i, function=0x1ACE8, args=(c,), note="an ASCII digit or letter to its base-36 value"))
for i, (a, b, n) in enumerate([(b"abc", b"abc", 3), (b"abc", b"abd", 3), (b"abd", b"abc", 3), (b"abc", b"abd", 2), (b"", b"", 4), (b"a", b"ab", 5),
                               (b"ab", b"a", 5), (b"\xff", b"a", 1), (b"x", b"y", 0), (b"abc", b"abc", 10)]):
    add(Scenario(name="d.compare_n.%d" % i, function=0x41FB8, args=(BUF + 0x100, BUF + 0x200, n), ram=RAM,
                 init=[(BUF + 0x100, a + b"\0\0"), (BUF + 0x200, b + b"\0\0")], note="a bounded string compare: -1, 0, 1"))
for i, (flag, a0, tbl) in enumerate([(0, BUF + 0x400, 0xFFFFFFFF80200000), (1, BUF + 0x400, 0xFFFFFFFF80200000), (2, BUF + 0x408, 0xFFFFFFFF80200000),
                                     (0, BUF + 0x3F8, 0xFFFFFFFF80200000), (0, BUF + 0x408, 0x2000), (1, BUF + 0x418, 0x2000)]):
    slot = line_slot(a0, tbl)
    add(Scenario(name="d.write_line.%d" % i, function=0x556D4, args=(a0, BUF + 0x800, flag), ret_bits=0, ram=RAM + [(slot & ~0xFFF, (slot & ~0xFFF) + 0x1000)],
                 regs={"gp": GP}, init=[(T_OFF, dword(tbl)), (BUF + 0x800, dword(0x0123456789ABCDEF) + dword(0xFEDCBA9876543210) + b"\x5A\xA5")],
                 out=[(a0, 16), (slot, 2)], note="a line stored, inverted for flag 1, with its 16-bit check word"))
for i, (n, v) in enumerate([(0, 0), (0, 0xFFFFFFFF), (0, 0x0F0F0F0F), (0, 0x35241302), (0, 0x1234567812345678), (1, 0xFFFF0000FFFF), (0, 0x8C8C8C8C8C8C8C8C)]):
    tbl = BUF + 0x2000
    ptr = tbl - 8 + (n << 33)
    add(Scenario(name="d.unpack_lanes.%d" % i, function=0x56E2C, args=(n, BUF + 0x400), ret_bits=0, ram=RAM + [(ptr + 8 + (n << 33) & ~0xFFF, (ptr + 8 + (n << 33) & ~0xFFF) + 0x1000)], regs={"gp": GP},
                 init=[(GP - 32104, dword(tbl - 8)), (tbl + (n << 33), dword(v))], out=[(BUF + 0x3F8, 24)],
                 note="eight lanes of a node doubleword: a nibble where the lane's flag bit is set"))
for i, (n, null) in enumerate([(0, False), (0, True), (1, False)]):
    t1, t2, t3 = BUF + 0x2000, BUF + 0x3000, BUF + 0x4000
    add(Scenario(name="d.gather_node_words.%d" % i, function=0x55B34, args=(n, 0 if null else BUF + 0x800), ret_bits=0,
                 ram=RAM + [((t + (n << 33)) & ~0xFFF, ((t + (n << 33)) & ~0xFFF) + 0x1000) for t in (t1, t2, t3)], regs={"gp": GP},
                 init=[(GP - 32272, dword(t1)), (GP - 32112, dword(t2)), (GP - 32104, dword(t3))]
                 + [(t + (n << 33) + o, dword(0x1111111111111111 * (j + 1))) for j, (t, o) in enumerate([(t1, 24), (t1, 40), (t2, 24), (t3, 64), (t3, 88)])],
                 out=[(BUF + 0x800, 96)], note="five node-table doublewords gathered through a stack frame"))
for i, (id_, fld) in enumerate([(0xD102, 36), (0xD112, 36), (0xD102, 35), (0xD112, 5), (0xC000, 36), (0, 0), (0xD102, 0x7FF)]):
    w = (id_ << 12) | (fld << 1) | 1
    add(Scenario(name="d.reset_record_fields.%d" % i, function=0x41F38, args=(BUF,), ret_bits=0, ram=RAM,
                 init=[(BUF + 4, word(w)), (BUF + 256, b"\xCC" * 64)], out=[(BUF + 256, 64)], note="two ids and a field select which record words are written"))
for i, (v, base, dig) in enumerate([(0, 10, 0), (0, 10, 4), (255, 16, 0), (255, 16, 4), (12345678, 10, 0), (7, 2, 8), (0xFFFFFFFFFFFFFFFF, 16, 0),
                                    (35, 36, 1), (1000, 8, 0), (5, 10, 2)]):
    add(Scenario(name="d.format_number.%d" % i, function=0x6624, args=(BUF + 0x100, v, base, dig), ret_bits=0, ram=RAM,
                 init=[(BUF + 0x100, b"\xAA" * 80)], out=[(BUF + 0x100, 80)], note="a number written as text in a base, padded with zero digits"))
for i, (idx, v, o1, o2) in enumerate([(0, 0x0, 1, 1), (0, 0x1F, 1, 1), (1, 0x2F2, 1, 1), (3, 0x80F0, 1, 1), (4, 0xFF00FF00FF, 1, 1), (2, 0x30000, 0, 1),
                                      (5, 0xF000F00, 1, 0), (7, 0xFFFFFFFFFFFFFFFF, 1, 1), (6, 0xB00, 0, 0), (1, 0x100000001, 1, 1)]):
    tbl = BUF + 0x2000
    add(Scenario(name="d.slot_info.%d" % i, function=0x571E0, args=(0, idx, BUF + 0x400 if o1 else 0, BUF + 0x440 if o2 else 0), ret_bits=0, ram=RAM, regs={"gp": GP},
                 init=[(GP - 32104, dword(tbl - 8)), (tbl, dword(v)), (BUF + 0x400, b"\xEE" * 8), (BUF + 0x440, b"\xEE" * 8)], out=[(BUF + 0x400, 8), (BUF + 0x440, 8)],
                 note="a record word and a mask taken from one node doubleword"))
for i, bit in enumerate([8, 9, 15, 39, 40, 7, 1, 0]):
    add(Scenario(name="d.clear_bit_in_words.%d" % i, function=0x62A60, args=(BUF, bit), ret_bits=0, ram=RAM,
                 init=[(BUF + 132 + 8 * k, word(0xFFFFFFFF if k % 2 == 0 else 0xA5A5A5A5)) for k in range(8)], out=[(BUF + 120, 100)],
                 note="one bit cleared in each of eight words"))
for i, s in enumerate([b"123", b"-45", b"", b"0", b"99999999999", b"12ab", b"-", b"007", b"-0", b"4294967297", b"2147483648"]):
    add(Scenario(name="d.parse_decimal.%d" % i, function=0x67518, args=(BUF + 0x100,), ram=RAM, init=[(BUF + 0x100, s + b"\0")],
                 note="a signed decimal number in 32-bit arithmetic"))
for i, (a, b, c, d, e, w) in enumerate([(0, 1, 2, 3, 0, 0xD102 << 12 | 36 << 1), (1, 2, 3, 4, 1, 0xD112 << 12 | 36 << 1), (0xFFFF, 0xFF, 3, 5, 1, 0xD102 << 12 | 36 << 1),
                                        (0, 1, 0, 7, 0, 0xD102 << 12 | 35 << 1), (2, 0, 1, 7, 1, 0xC000 << 12 | 36 << 1), (0x8000, 3, 3, 1, 0, 0xD112 << 12 | 7 << 1),
                                        (5, 0x7F, 1, 2, 1, 0), (0, 0, 0, 0, 0, 0xD102 << 12 | 36 << 1)]):
    add(Scenario(name="d.config_key.%d" % i, function=0x47B04, args=(a, b, c, d, e), dev_default=w,
                 note="a key from five fields; two more fields when the addressed word has a known id"))
for i, (flags, en, go, r64, r72) in enumerate([(0, 0, 0, 1, 1), (0x10, 1, 1, 1, 1), (0x10, 1, 1, 1, 0), (0x10, 1, 1, 0, 1), (0x10, 0, 1, 0, 0), (0, 1, 1, 1, 1), (0xFF, 1, 1, 1, 1),
                                               (0, 1, 1, 1, 0), (0, 1, 1, 0, 1), (0x20, 0, 1, 1, 1), (0x10, 0, 1, 1, 1), (0, 1, 1, 0, 0)]):
    add(Scenario(name="d.set_masks.%d" % i, function=0x62984, args=(flags, en, go, BUF), ret_bits=0, ram=RAM,
                 init=[(BUF + 64, dword(r64)), (BUF + 72, dword(r72)), (BUF + 1024, b"\xDD" * 200)], out=[(BUF + 1024, 200)],
                 note="a record's mask words written from two flags of the record and the arguments"))
SRC = bytes([0x41, 0x5F, 0x3A, 0x3B, 0xFF, 0x1F, 0x7E, 0x7F, 0x80, 0x20, 0x61])
for i, (n, fl) in enumerate([(0, 0), (-1, 0), (1, 0), (len(SRC), 0), (len(SRC), 1), (5, 1), (4, 2), (3, 0)]):
    add(Scenario(name="d.printable_copy.%d" % i, function=0x1C840, args=(BUF + 0x400, BUF + 0x100, n & 0xFFFFFFFFFFFFFFFF, fl), ret_bits=0, ram=RAM,
                 init=[(BUF + 0x100, SRC), (BUF + 0x400, b"\xAA" * 24)], out=[(BUF + 0x400, 24)],
                 note="a copy that replaces unprintable and some punctuation bytes, ends with a terminator"))
for i, (n, v, k) in enumerate([(0, 0, 1), (0, 0x55, 7), (0, 0x45, 3), (0, 0x4D, 3), (0, 0xAA33, 100), (1, 0x5000, 2000000000), (0, 0x7777, 5), (0, 0x4F, 9), (0, 0xFFFFFFFF, 1),
                               (0, 0x4D4D, 77)]):
    add(Scenario(name="d.scale_store_node.%d" % i, function=0x2D044, args=(n, k), ret_bits=0, dev={0x9200000001F80008 + (n << 33): v},
                 note="four lanes of a node register tested, then a scaled store to another one"))
for i, (c, n) in enumerate([(0x41, 0), (0x41, 1), (0x41, 7), (0x42, 8), (0xFF, 20), (0, 31), (0x77, 32), (0x11, 33), (0x22, 100), (0x33, 5), (0x44, 63)]):
    for off in (0, 3) if i % 3 == 0 else (0,):
        add(Scenario(name="d.fill_bytes.%d.%d" % (i, off), function=0x58948, args=(BUF + 0x400 + off, c, n), ram=RAM, init=[(BUF + 0x3F0, b"\x5C" * 0x100)],
                     out=[(BUF + 0x3F0, 0x100)], note="a byte fill, unaligned head, 32-byte and 8-byte bodies, byte tail"))
EV = [0x9200000001000400, 0x9200000001680100, 0x92000000017C0010, 0x92000000017E0010, 0x92000000017C0020, 0x9200000001780040]
for i, vals in enumerate([[0, 0, 0, 0, 0, 0], [0xFF, 0x1FFFFFFFF000000, 1 << 63, 3 << 28, 1 << 31, 1], [1, 0, 0x2AAAAAAAAAAAAAAA, 0, 0, 0], [0x7FFF, 0xFFFFFFFFFFFFFFFF, 0, 0, 0, 0],
                          [0, 0, 1 << 63, 0, 0, 0], [0, 0, 1 << 63, 0x30000000, 0, 0], [0, 0, 0, 0x300000, 0x80000000, 1], [0x3, 1 << 24, 1 << 62, 1 << 61, 1 << 63, 0xFFFFFFFF]]):
    d = dict(zip(EV, vals))
    d.update({0x9200000001400400 + 32 * k: (1 << 55) if (i * 5 + k) % 3 == 0 else 0 for k in range(15)})
    add(Scenario(name="d.event_count_low.%d" % i, function=0x63980, dev=d, note="set bits and flags of node registers counted against sixteen"))
for i, (flag, d0, d1, dc) in enumerate([(0, 0, 0, 0), (1, 0, 0, 0), (0, 1 << 9, 0, 0), (1, 0, 1 << 40, 0), (0, 0, 0, 0x10), (1, 1 << 3, 1 << 4, 1), (0, 0x300, 3, 0),
                                        (1, 0, 0, 0x8000), (0, 1 << 63, 1 << 62, 0x4000), (1, 0, 0xF0F0, 0x2)]):
    a0 = BUF + 0x400
    slot = line_slot(a0, 0xFFFFFFFF80200000)
    m = (0x0123456789ABCDEF, 0xFEDCBA9876543210, 0x5AA5)
    inv = 0xFFFFFFFFFFFFFFFF if flag else 0
    add(Scenario(name="d.read_line.%d" % i, function=0x554F8, args=(a0, BUF + 0x800, flag, BUF + 0xC00), ret_bits=0, ram=RAM + [(slot & ~0xFFF, (slot & ~0xFFF) + 0x1000)], regs={"gp": GP},
                 init=[(T_OFF, dword(0xFFFFFFFF80200000)), (a0, dword(m[0] ^ inv ^ d0) + dword(m[1] ^ inv ^ d1)), (slot, (m[2] ^ (inv & 0xFFFF) ^ dc).to_bytes(2, "big")),
                       (BUF + 0x800, dword(m[0]) + dword(m[1]) + m[2].to_bytes(2, "big")), (BUF + 0xC00, b"\xEE" * 96)],
                 out=[(BUF + 0xC00, 96)], note="a line and its check word compared with a record, differing fields stored"))


# ---- package e: cache, TLB and coprocessor 0 leaves, and routines that make one call

CONFIG_REG = (16, 0)
for i, (reg, sh, base, name) in enumerate([(CONFIG_REG, 16, 0x2AF0, "scache_size"), (CONFIG_REG, 29, 0x2B10, "icache_size"), (CONFIG_REG, 26, 0x2B34, "dcache_size")]):
    for f in range(8):
        r = random.Random(500 + 8 * i + f)
        cfg = (r.getrandbits(32) & ~(7 << sh)) | (f << sh)
        add(Scenario(name="e.%s.%d" % (name, f), function=base, cp0={reg: cfg}, note="a Config field turned into a size in bytes by a shift"))
for i, v in enumerate([0, 1, 0xFFFFFFFFFFFFFFFF, 0x8000000000000000, 0x1234567890ABCDEF]):
    for fn, c0, nm in [(0x3CD0, (13, 0), "read_cause"), (0x3CE0, (15, 0), "read_prid"), (0x3D58, (30, 0), "read_error_epc")]:
        add(Scenario(name="e.%s.%d" % (nm, i), function=fn, cp0={c0: v}, note="a coprocessor 0 register read as a doubleword"))
add(Scenario(name="e.clear_tlb.0", function=0x5C20, note="64 zero entries written, the index counted down to -1"))
for i in range(4):
    r = random.Random(600 + i)
    add(Scenario(name="e.tlb_access.%d" % i, function=0x5B30, args=(r.getrandbits(8), r.getrandbits(64), r.getrandbits(64), r.getrandbits(64), r.getrandbits(64)), ret_bits=0,
                 note="EntryHi from two arguments, both EntryLo words and the index written, one entry written, through the uncached alias"))
add(Scenario(name="e.restore_cache_tags.0", function=0x28CC, ret_bits=0, note="a table of eight records of tag values walked, 136 cache ops and 288 tag writes"))
for i, (start, step) in enumerate([(0, 1_000_000), (5, 0x1000000), (0xFFFFFFFFFFFF0000, 0x1000), (0x100, 0x393870)]):
    add(Scenario(name="e.clear_caches_and_wait.%d" % i, function=0x29A4, ret_bits=0, budget=400000, dev={COUNTER: ticking(start, step)},
                 note="the cache invalidation, a pattern stored to a node register, a wait of 0x393870 counts"))

FLAG_6B = 0x8A9D0       # the word the two floating-point routines test, in the PROM's data
for i, (flag, a0, a1, f1) in enumerate([(0, 0x1234, 0, 0xAAAA), (1, 0x1234, 0, 0xAAAA), (0, 0, BUF + 0x100, 0xBBBB), (0, 0x55, BUF + 0x100, 0xCCCC), (1, 7, BUF + 0x100, 0xDDDD),
                                        (0, 0x1_0000_0000, 0, 1)]):
    add(Scenario(name="e.swap_f1_context.%d" % i, function=0x6B934, args=(a0, a1), ram=RAM, patch=[(FLAG_6B, word(flag))], regs={"f1": f1}, fout=(1,), out=[(BUF + 0x100, 8)],
                 init=[(BUF + 0x100, b"\xEE" * 8)], stubs={0x6B8C0: Stub(ret=0x77, args=4)}, note="$f1 stored and replaced unless the flag is set, then the register-save routine for a non-zero value"))
for i, (flag, a0, f1) in enumerate([(0, 0x1234, 0xAAAA), (1, 0x1234, 0xAAAA), (0, 0, 0xBBBB), (1, 0xFFFFFFFFFFFFFFFF, 0)]):
    add(Scenario(name="e.set_f1_unless_flag.%d" % i, function=0x6B99C, args=(a0,), ret_bits=0, patch=[(FLAG_6B, word(flag))], regs={"f1": f1}, fout=(1,),
                 note="a sync and $f1 = the argument, unless the flag word is set"))


def forward(fn, callee, tag, n=3, **kw):
    """Scenarios of a routine that calls one function: its eight argument registers and the callee's result go through, the callee's arguments are compared."""
    for i in range(n):
        r = random.Random(700 + fn + i)
        add(Scenario(name="e.%s.%d" % (tag, i), function=fn, args=tuple(r.getrandbits(64) for _ in range(8)), budget=1000,
                     stubs={callee: Stub(ret=r.getrandbits(64), args=8)}, note="the callee's arguments and result", **kw))


forward(0x12E70, 0x12758, "forward_12758")
forward(0x1371C, 0x134B8, "forward_134b8")
forward(0x1ED30, 0x12DE4, "forward_12de4")
forward(0x4EA30, 0x17354, "forward_17354_flag")
forward(0x4EAA0, 0x4E080, "forward_4e080")
forward(0x503BC, 0x0F308, "forward_0f308")
forward(0x5FEF0, 0x33598, "forward_33598_zero")
forward(0x67B74, 0x6B54C, "forward_6b54c")
forward(0x68F48, 0x503BC, "forward_503bc_15")
forward(0x132D0, 0x132B8, "call_132b8_85_152")
forward(0x134B8, 0x132B8, "call_132b8_0_240")
forward(0x4BDB4, 0x4D20C, "call_4d20c_mask")
forward(0x62FE8, 0x42020, "shift_args_42020")
forward(0x667F0, 0x41FB8, "compare_bounded")
forward(0x12758, 0x12788, "call_12788_a")
forward(0x12908, 0x12788, "call_12788_b")
forward(0x49B84, 0x2AE88, "call_2ae88_text")

for i, (a0, a1, a2) in enumerate([(BUF, 0x1111111111111111, 0x2222222222222222), (BUF + 0x40, 0, 0xFFFFFFFFFFFFFFFF), (BUF, 0xFFFFFFFFFFFFFFFF, 5)]):
    add(Scenario(name="e.set_callback_record.%d" % i, function=0x2AE60, args=(a0, a1, a2), ram=RAM, init=[(BUF, b"\xCC" * 0x60)], out=[(BUF, 0x60)], budget=1000,
                 stubs={0x2AB6C: Stub(ret=9 + i, args=4)}, note="four doublewords of the record set, then the callee's arguments"))
PTR = 0xFFFFFFFFBFC00000 + 0x300000      # a function pointer the scenario passes in: a stub in the flash tail, past the payload
for i, v in enumerate([0, 0x1234567890ABCDEF, 0xFFFFFFFFFFFFFFFF]):
    add(Scenario(name="e.call_record_callback.%d" % i, function=0x2AB6C, args=(BUF,), ram=RAM, init=[(BUF, dword(PTR)), (BUF + 8, dword(v))], budget=1000,
                 stubs={0x300000: Stub(ret=0x42 + i, args=4, name="callback")}, note="the function pointer in the record called with the record's second word and three constants"))
for i, (v, n) in enumerate([(5, 1), (-5, 1), (0, 2), (-1, 0), (-0x8000000000000000, 16), (123456, 10), (0x7FFFFFFFFFFFFFFF, 8)]):
    add(Scenario(name="e.number_to_text_signed.%d" % i, function=0x66A8, args=(BUF + 0x100, v & 0xFFFFFFFFFFFFFFFF, 10 + i, n), ram=RAM, init=[(BUF + 0x100, b"\xAA" * 8)], out=[(BUF + 0x100, 8)],
                 budget=1000, stubs={0x6624: Stub(ret=0, args=4)}, note="a minus sign stored and the value negated for a negative number, then the callee"))
for i, (a0, a1, a2, a3, a4, a5, a6, a7) in enumerate([(0x1234, 1, 2, 3, 4, 5, 6, 7), (0x8001, 0xA, 0xB, 0xC, 0xD, 0xE, 0xF, 0x10), (0xFFFFFFFFFFFF0000, 0, 0, 0, 0, 0, 0, 0),
                                                       (0x123456789, 9, 8, 7, 6, 5, 4, 3)]):
    add(Scenario(name="e.spill_args_62418.%d" % i, function=0x53220, args=(a0, a1, a2, a3, a4, a5, a6, a7), budget=1000, stubs={0x62418: Stub(ret=0x99, args=4)},
                 note="a0 sign-extended from 16 bits, the block's address passed on"))
for i, (a0, ret, slot) in enumerate([(0, 0, 0x1111), (1 << 33, 1, 0x2222), (0x7F << 33, 0, 0x3333), (0xFFFFFFFFFFFFFFFF, 0, 0x4444), (0x80 << 33, 5, 0x5555), (0x5A << 33, 0, 0)]):
    def callee(m, args, slot=slot, ret=ret):
        m.model.write(args[1], dword(slot))
        return ret
    add(Scenario(name="e.lookup_42f84.%d" % i, function=0x43004, args=(a0,), budget=1000, stubs={0x42F84: Stub(ret=callee, args=4)},
                 note="a 7-bit field of the argument looked up; 1 when the callee says so, else the slot it filled"))
FLAG_4D = 0x153758      # the word 0x4d61c tests, in the PROM's data
for i, (flag, a0) in enumerate([(0, 100), (1, 100), (0, 0xFFFFFFFFFFFFFFFF), (0xFFFFFFFF, 7)]):
    add(Scenario(name="e.delay_unless_flag.%d" % i, function=0x4D61C, args=(a0,), ret_bits=0, patch=[(FLAG_4D, word(flag))], budget=1000, stubs={0x6B79C: Stub(ret=0, args=2)},
                 note="the microsecond wait called unless the flag word is set"))
for i, (n, v) in enumerate([(0, 0), (0, 0xFFFFFFFFFFFFFFFF), (1, 0x5555AAAA5555AAAA), (3, 0x10)]):
    for fn, off, tag in [(0x4DC98, 0x20, "node_set_bit4"), (0x4EABC, 0x128, "node_set_bit10")]:
        a = NODE + (n << 33) + off
        add(Scenario(name="e.%s.%d" % (tag, i), function=fn, args=(n,), ret_bits=0, dev={a: v}, budget=1000, stubs={0x40E0: Stub(ret=0, args=1)},
                     note="one bit of a node register set, the count-down called with 10000"))
    for fn, off, tag in [(0x4DC44, 0x20, "node_set_field_15_13"), (0x4EA4C, 0x20, "node_set_field_3_0"), (0x4EAFC, 0x20, "node_set_bit17"), (0x4EB50, 0x128, "node_set_field_27_26")]:
        a = NODE + (n << 33) + off
        for j, arg in enumerate([0, 1, 5, 0xFFFFFFFFFFFFFFFF]):
            add(Scenario(name="e.%s.%d.%d" % (tag, i, j), function=fn, args=(n, arg), ret_bits=0, dev={a: v}, budget=1000, stubs={0x40E0: Stub(ret=0, args=1)},
                         note="a field of a node register replaced by the low bits of the argument, the count-down called with 10000"))
for i, s in enumerate([b"", b"a", b"hello world", b"x" * 40]):
    add(Scenario(name="e.call_675c8_at_end.%d" % i, function=0x674D8, args=(BUF + 0x100,), ram=RAM, init=[(BUF + 0x100, s + b"\0")], budget=1000, stubs={0x675C8: Stub(ret=0x31, args=2)},
                 note="the string scanned to its terminator, which the callee gets; the start comes back"))
for i, (ret, size) in enumerate([(0, 0x200000), (0, 0x1FFFFF), (0, 0x80000000), (0, 0), (-1 & 0xFFFFFFFFFFFFFFFF, 0x300000), (4, 0)]):
    add(Scenario(name="e.check_size_132f0.%d" % i, function=0x1EDEC, args=(BUF, BUF + 0x400, BUF + 0x408), ram=RAM, regs={"gp": GP}, budget=1000,
                 init=[(BUF, b"\xCC" * 0xA0), (BUF + 8, word(size)), (GP - 31600, dword(0x0123456789ABCDEF)), (BUF + 0x400, b"\xAA" * 16)], out=[(BUF, 0xA0), (BUF + 0x400, 16)],
                 stubs={0x132F0: Stub(ret=ret, args=4)}, note="two words cleared, a pointer stored in the record, the callee's result or the size test"))
for i, adv in enumerate([0, 7, 1]):
    def fmt_callee(m, args, adv=adv):
        m.model.write(args[1], dword(BUF + 0x100 + adv))
        return 0
    add(Scenario(name="e.format_into_buffer.%d" % i, function=0x3368C, args=(BUF + 0x100, 0x1111, 0x2222), ram=RAM, init=[(BUF + 0x100, b"\xAA" * 16)], out=[(BUF + 0x100, 16)], budget=1000,
                 stubs={0x29548: Stub(ret=fmt_callee, args=4)}, note="the formatter called with a pointer slot, a zero byte stored where the slot ends"))


# ---- package f: the leaves that were left, and routines that make one call

LOCAL = 0x9200000001000000       # the node-local register block
M64 = 0xFFFFFFFFFFFFFFFF


def noise(m, a, w):
    """A device read that depends on the address alone, with every bit of the doubleword varying."""
    x = (a * 0x9E3779B97F4A7C15) & M64
    x = ((x ^ (x >> 29)) * 0xBF58476D1CE4E5B9) & M64
    return (x ^ (x >> 32)) & ((1 << (8 * w)) - 1)


for i, (w20, w40, b40, b48) in enumerate(itertools.product([0, 1, 2, 3], [0, 5], [0, 7], [0, 9])):
    add(Scenario(name="f.node_ports_idle.%d" % i, function=0x1284, dev={LOCAL + 0x20: w20, LOCAL + 0x40: w40, LOCAL + 0x800040: b40, LOCAL + 0x800048: b48},
                 note="bits 1 and 0 of the node word, then the words that must be zero"))
add(Scenario(name="f.count_cache_ops.0", function=0x27CC, budget=6_000_000, stubs={0x4980: Stub(ret=0, args=4)}, note="100,001 rounds of six cache ops, the counters programmed first"))
for i, a in enumerate([0, 1, 0xFFFFFFFF00000000, 5]):
    add(Scenario(name="f.continue_cached.%d" % i, function=0x295C, args=(a,), ret_bits=0, stubs={0x27F4: Stub(stop=True, name="cached_continuation")},
                 note="a jump to the cached alias of 0x27f4 unless the argument is zero"))
CP0_ALL = {(i, 0): (0x1111111100000000 * (i + 1) + 0x10001 * i + 7) & M64 for i in range(32)}
for n in [i for i in range(32) if i != 7]:      # Unicorn has no register 7
    add(Scenario(name="f.read_cp0_by_number.%d" % n, function=0x3C40, args=(n,), cp0=CP0_ALL, real=tuple(0x3C70 + 8 * i for i in range(31)),
                 note="a jump into the table of eight-byte `jr ra; dmfc0` entries"))


def dallas(bs):
    crc = 0
    for b in bs:
        crc ^= b
        for _ in range(8):
            crc = (crc >> 1) ^ (0x8C if crc & 1 else 0)
    return crc


def id_bits(block, seed):
    """64 bytes whose low bits are `block`'s bits, the first bit of each byte first; the other bits are noise."""
    r = random.Random(seed)
    return bytes((r.getrandbits(8) & 0xFE) | ((block[i // 8] >> (i % 8)) & 1) for i in range(64))


for i, (fam, ser, bad, nul, cb) in enumerate([(0x28, b"\x01\x02\x03\x04\x05\x06", 0, 0, 0), (0x28, b"\x01\x02\x03\x04\x05\x06", 1, 0, 0), (0xFF, b"\xA5" * 6, 0, 0, 0),
                                              (0x28, b"\x11\x22\x33\x44\x55\x66", 0, 1, 0), (0x28, b"\x11\x22\x33\x44\x55\x66", 0, 2, 0), (0x01, b"\x7F\x80\x00\xFF\x10\x20", 0, 3, 0),
                                              (0x28, b"\x01\x02\x03\x04\x05\x06", 0, 0, 7)]):
    blk = bytes([fam]) + ser
    blk += bytes([dallas(blk) ^ (0x40 if bad else 0)])
    p1, p2, p3 = BUF + 0x300, BUF + 0x340, BUF + 0x348
    args = (BUF + 0x100, 0 if nul == 1 else p1, 0 if nul == 2 else p2, 0 if nul == 3 else p3)
    add(Scenario(name="f.read_id_record.%d" % i, function=0x2AA04, args=args, ram=RAM, regs={"gp": GP}, budget=20000,
                 init=[(GP - 31480, dword(0xC00000001FC8A958)), (BUF + 0x100, b"\xCC" * 32 + id_bits(blk, 900 + i)), (BUF + 0x300, b"\xEE" * 8), (BUF + 0x340, b"\xEE" * 16)],
                 out=[(BUF + 0x300, 8), (BUF + 0x340, 16)], stubs={0x2A3D8: Stub(ret=cb, args=3)}, note="64 bits gathered from bytes, a table CRC over eight bytes, the fields stored where pointers are set"))


def tag_walk(fn, size_fn, table, lines, rec_len, injection, iters, pass2):
    """The icache and dcache tag checks: a patched table of synthetic tag values, scripted reads of the tag registers, one of them wrong."""
    rec = [[0x10000000 + r * 0x111, 0x22000000 + r, 0x33 + r, 0xEEEEEEEE, 0x4400 + r, 0x5500 + r] for r in range(4)]
    seq = {29: [], 28: [], 26: []}
    for r in range(4):                                  # pass 1: each way of each line reads back the high and low tag
        for _ in range(2 * lines):
            seq[29].append(rec[r][0])
            seq[28].append(rec[r][1])
    for r in range(4):                                  # pass 2: `iters` rounds per line, each way reading the fields in `pass2`
        for _ in range(2 * lines * iters):
            for k, v in pass2:
                seq[k].append(rec[r][v])
    if injection:
        seq[injection[0]][injection[1]] ^= 0x80
    keys = {(k, 0): s for k, s in seq.items() if s}
    return dict(function=fn, patch=[(table + 24 * r, b"".join(word(v) for v in rec[r])) for r in range(4)], cp0=keys, cp0_keep=tuple(keys),
                budget=60000, stubs={size_fn: Stub(ret=lines * rec_len, args=0)})


add(Scenario(name="f.check_icache_tags.ok2", **tag_walk(0x2B54, 0x2B10, 0x8A130, 2, 128, None, 16, [(29, 4), (28, 5), (26, 2)]), note="two lines per record: the line step"))
add(Scenario(name="f.check_dcache_tags.ok2", **tag_walk(0x2D30, 0x2B34, 0x8A190, 2, 64, None, 8, [(28, 5), (26, 2)]), note="two lines per record: the line step"))
for inj, name in [(None, "ok"), ((29, 0), "hi0"), ((28, 0), "lo0"), ((29, 1), "hi1"), ((28, 1), "lo1"), ((29, 2), "rec1hi"), ((29, 8), "p2hi0"), ((28, 8), "p2lo0"),
                  ((26, 0), "p2err0"), ((29, 9), "p2hi1"), ((28, 9), "p2lo1"), ((26, 1), "p2err1")]:
    add(Scenario(name="f.check_icache_tags.%s" % name, **tag_walk(0x2B54, 0x2B10, 0x8A130, 1, 128, inj, 16, [(29, 4), (28, 5), (26, 2)]),
                 note="tag and error words written and read back through both ways, one read wrong"))
for inj, name in [(None, "ok"), ((29, 0), "hi0"), ((28, 0), "lo0"), ((29, 1), "hi1"), ((28, 1), "lo1"), ((29, 2), "rec1hi"), ((28, 8), "p2lo0"), ((26, 0), "p2err0"),
                  ((28, 9), "p2lo1"), ((26, 1), "p2err1")]:
    add(Scenario(name="f.check_dcache_tags.%s" % name, **tag_walk(0x2D30, 0x2B34, 0x8A190, 1, 64, inj, 8, [(28, 5), (26, 2)]),
                 note="tag and error words written and read back through both ways, one read wrong"))
for fn, sz_fn, sizes, tag in [(0x2EF0, 0x2B10, [0x80, 0x400, 0x2000], "clear_icache_tags"), (0x2F80, 0x2B34, [0x40, 0x200, 0x1000], "clear_dcache_tags"),
                              (0x2FFC, 0x2AF0, [0x100, 0x800, 0x2000], "clear_scache_tags")]:
    for i, s in enumerate(sizes):
        add(Scenario(name="f.%s.%d" % (tag, i), function=fn, ret_bits=0, budget=200000, stubs={sz_fn: Stub(ret=s, args=0)},
                     regs={"f6": 0xFFFFFFFFFFFFFFFF ^ (i << 3), "f7": 0x1234 + i} if fn == 0x2EF0 else {}, fout=(6, 7) if fn == 0x2EF0 else (),
                     note="every line of the cache cleared by index: the cache op counts follow the size"))
R6 = random.Random(61)
for i, (hi, lo, a1) in enumerate([(7, 0, 0), (1, 0, 5), (0, 3, 0xFFFFFFFF), (2, 0, 1), (3, 1, 0x1234), (5, 2, 0), (4, 0, 7), (1, 2, 3)]):
    for j in range(2):
        ret = (R6.getrandbits(64) & ~(0x7F << 32)) | (hi << 32) | (lo << 37) | (R6.getrandbits(2) << 35 if j else 0)
        add(Scenario(name="f.decode_node_word.%d.%d" % (i, j), function=0x45C2C, args=(R6.getrandbits(64), a1), budget=1000, stubs={0x47B04: Stub(ret=ret, args=4)},
                     note="the callee's result split into three fields and recombined: both sides of the field difference test"))
for i, (a, b, w) in enumerate([(0, 0, 0xD000 << 12), (0, 0, (0xD000 << 12) | 0x10), (2, 3, 0xD100 << 12), (2, 3, (0xD100 << 12) | 4), (0, 0, 0xD002 << 12 | 0x48),
                               (0, 0, 0xD002 << 12 | 0x40), (1, 1, 0xD102 << 12 | 0x48), (1, 1, 0xD102 << 12 | 0x2), (0, 0, 0xD112 << 12 | 0x48), (0, 0, 0xD112 << 12),
                               (3, 4, 0x1234 << 12 | 1), (0, 0, 0xD000 << 12 | 1), (0, 0, 0xD001 << 12), (0, 0, 0xD101 << 12), (0, 0, 0xD003 << 12 | 0x48), (0, 0, 0xD103 << 12 | 0x48),
                               (0, 0, 0xD113 << 12 | 0x48), (0, 0, 0xD111 << 12 | 0x48)]):
    addr = 0x9200000000000004 + (a << 33) + (b << 24)
    add(Scenario(name="f.is_known_device.%d" % i, function=0x49BC0, args=(a, b), dev={addr: w}, note="the device id compared with five known ids and a field with zero or 36"))
for i, (key, rows) in enumerate([(0x11, [0x11, 0x22, 0x33]), (0x22, [0x11, 0x22, 0x33]), (0x33, [0x11, 0x22, 0x33]), (0x44, [0x11, 0x22, 0x33]), (0xFFFFFFFF80000001, [0x80000001, 0x22]),
                                 (0x80000001, [0x80000001, 0x22]), (0x22, [0x22, 0x22]), (0, [])]):
    tbl = b"".join(word(rows[r] if r < len(rows) else 0x77000000 + r) + b"\xAA" * 12 for r in range(14))
    add(Scenario(name="f.find_row_by_word.%d" % i, function=0x4BA5C, args=(key,), patch=[(0x163AD8, tbl)], note="fourteen rows searched, the word sign-extended before the compare"))
for i, key in enumerate([0x11, 0x22, 0x9A, 0xFF, 0x00, 0x123, 0xFFFFFFFFFFFFFF9A]):
    tbl = b"".join(bytes([0x11 + 0x11 * (r % 15) if r < 12 else 0x9A if r == 142 else 0x20 + r]) + b"\xAA" * 7 + dword(0x0102030405060700 + r) for r in range(143))
    add(Scenario(name="f.find_row_by_byte.%d" % i, function=0x69728, args=(key,), patch=[(0x160BD8, tbl)], note="143 rows searched by a byte read through a word load; the default address when absent"))
for i, (port, st, calls) in enumerate([(0, 0x80000000, 0), (3, 0x80000000, 0), (9, 0, 5), (7, 0, 100), (2, 0x7FFFFFFF, 0), (5, 0, 0)]):
    def ready(m, args, port=port, calls=calls):
        n = m.state["n"] = m.state.get("n", 0) + 1
        if n >= calls:
            m.model.write(BUF + (port & 7) * 64 + 276, word(0x80000000))
        return 0
    add(Scenario(name="f.wait_port_ready.%d" % i, function=0x4BD30, args=(BUF, port), ret_bits=0, ram=RAM, init=[(BUF + (port & 7) * 64 + 276, word(st))], budget=10000,
                 out=[(BUF, 0x200)], stubs={0x4D61C: Stub(ret=ready if calls else 0, args=1)}, note="three words of a port record set, then a bounded poll of bit 31 with 10 microsecond waits"))
for i, (first, rets) in enumerate([(0, [0, 0, 1]), (5, [1]), (8, [0, 0, 0, 1]), (12, [0, 0, 0]), (15, [0]), (16, [1]), (20, [1]), (-3 & M64, [0, 1]), (9, [0, 5])]):
    add(Scenario(name="f.find_ready_port.%d" % i, function=0x4BDEC, args=(BUF, first), budget=10000, stubs={0x4F3EC: Stub(ret=rets, args=2)},
                 note="ports 8 to 15 tried in turn through the callee; -1 when none or the start is too high"))
for i, k in enumerate([None, 0, 1, 5, 7, (2, 4), "bit0"]):
    words = [1 if k == "bit0" else 0] * 8
    for q in ([k] if isinstance(k, int) else list(k) if isinstance(k, tuple) else []):
        words[q] = 0x4 | (0x3 << 8)
    add(Scenario(name="f.find_flagged_port.%d" % i, function=0x4C440, args=(BUF,), ram=RAM, init=[(BUF + 64 * q + 284, word(w)) for q, w in enumerate(words)], budget=10000,
                 stubs={0x67D4C: Stub(ret=0, args=2)}, note="bit 2 of the status words of ports 8 to 15; the first one reported through the callee"))
for i, (mask, value, rets) in enumerate([(0x3C00, 0x1400, [0x1400]), (0xFF, 0x34, [0x1234]), (0xFFFF, 0x1C00, [0, 0, 0, 0x1C00]), (0xF, 0x3, [0]),
                                          (0x3C00, 0x400, [0] * 63 + [0x400]), (0, 0, [0x10]), (0, 0, [0x400]), (0x3C00, 0x400, [0x401]), (0x3C01, 0x401, [0x401])]):
    add(Scenario(name="f.wait_cause_match.%d" % i, function=0x62818, args=(mask, value), budget=10000, stubs={0x3C40: Stub(ret=rets, args=1)},
                 note="Cause read up to 64 times for a masked value, then its interrupt bits compared"))
for i, (n, cpu) in enumerate(itertools.product([0, 5, 63, 64, 100, 127], [0, 1])):
    for fn, tag, off in [(0x628A4, "set_interrupt_bit", 0), (0x62660, "clear_interrupt_bit", 0)]:
        regs_dev = {LOCAL + o: R6.getrandbits(64) for o in (0xA8, 0xB0, 0xB8, 0xC0)}
        add(Scenario(name="f.%s.%d" % (tag, i), function=fn, args=(n,), ret_bits=0, dev=regs_dev, budget=1000, stubs={0x6B530: Stub(ret=cpu | (R6.getrandbits(8) << 1), args=0)},
                     note="bit n of the 128-bit mask in the register block chosen by the processor number's low bit"))
for i, (limit, pos, hit, neg) in enumerate([(0x200, 0, 3, None), (0x100, 0, None, None), (0x100, 0x100, 3, None), (0x200, 0x40, None, 2), (0xFFFFFF00, 0xFFFFFFC0, None, None), (0x80000000, 0, 2, None),
                                            (0x200, 0, 1, None), (0x40, 0, None, None)]):
    def step(m, args, hit=hit, neg=neg):
        n = m.state["n"] = m.state.get("n", 0) + 1
        m.model.write(args[0] + 184, word(0xF0000000 if n == hit else 0x30000000))
        return -7 & M64 if n == neg else 0
    add(Scenario(name="f.scan_to_end_marker.%d" % i, function=0x142D8, args=(BUF + 0x100,), ram=RAM, budget=10000, out=[(BUF + 0x100, 0xC0)],
                 init=[(BUF + 0x100 + 168, word(limit)), (BUF + 0x100 + 180, word(pos)), (BUF + 0x100 + 184, word(0x30000000)), (BUF + 0x100, b"\x11" * 168)],
                 stubs={0x13D8C: Stub(ret=step, args=2)}, note="a position stepped by 64 until the callee shows a marker nibble, the limit reached, or an error"))
for i, v in enumerate([0, 1, 0xFFFFFFFFFFFFFFFF, 0x123456789ABCDEF0, 0x00000000DEADBEEF, 0x8000000000000001]):
    add(Scenario(name="f.format_hex64.%d" % i, function=0x1C7B8, args=(BUF + 0x100, v), ram=RAM, budget=2000, init=[(BUF + 0x100, b"\xAA" * 24)], out=[(BUF + 0x100, 24)],
                 note="sixteen digits from a flash table, a terminator"))
for i, (v, d) in enumerate([(0, 0), (0, 1), (7, 0), (7, 3), (1234567890, 0), (1234567890, 12), (0xFFFFFFFFFFFFFFFF, 0), (10, 20), (100, 2), (99, 2)]):
    add(Scenario(name="f.format_decimal.%d" % i, function=0x6244, args=(BUF + 0x100, v, d), ram=RAM, budget=5000, init=[(BUF + 0x100, b"\xAA" * 40)], out=[(BUF + 0x100, 40)],
                 note="decimal digits by repeated division, padded to the requested count"))
for i, (w0, w1) in enumerate([(0x310A9, 0), (0x100A10A9, 0x10), (0, 5), (0x310A9, 0xFFFFFFFF), (0x100A10A9, 0), (0x80310A9, 1)]):
    add(Scenario(name="f.set_device_defaults.%d" % i, function=0x2C0FC, args=(BUF + 0x100, BUF + 0x200), ret_bits=0, ram=RAM, budget=1000,
                 init=[(BUF + 0x100, b"\xAA" * 64), (BUF + 0x200, word(w0) + word(w1) + b"\xBB" * 8)], out=[(BUF + 0x100, 64), (BUF + 0x200, 16)],
                 note="two words of the source set; five of the destination for one of two ids"))
for n in range(32, 99):
    add(Scenario(name="f.map_code_char.%d" % n, function=0x4EC80, args=(n,), real=(0x4ECD0,), budget=1000, note="a jump through the 52-entry table, or the argument back"))
for c in (0, 0x25, 0x100):
    add(Scenario(name="f.map_code_char.x%d" % c, function=0x4EC80, args=(c,), real=(0x4ECD0,), budget=1000, note="out of range: the argument back"))
add(Scenario(name="f.code_char_stubs.0", function=0x4ECD0, budget=1000, note="the first stub: a letter code and a branch into the epilogue of 0x4ec80"))
for i, (idw, a1, port, stub_id) in enumerate([(0xD100, 5, 5, 0), (0xD100, 6, 5, 0), (0xD000, 10, 10, 0xD102), (0xD000, 11, 11, 0xD102), (0xD000, 10, 10, 0xD1FF), (0xD000, 7, 7, 0xD102),
                                              (0xD002, 10, 10, 0xD102), (0x1234, 3, 4, 0), (0xD100, 10, 2, 0), (0xD000, 0x1A, 3, 0xD102), (0xD000, 11, 4, 0xD102)]):
    a0 = 0x9200000000000000 | (3 << 33) | (port << 24) | (0x10000 if i % 3 == 1 else 0)
    add(Scenario(name="f.set_port_entry.%d" % i, function=0x4D20C, args=(a0, a1, R6.getrandbits(64)), ret_bits=0, dev={a0 + 4: (idw << 12) | 0x24}, dev_default=noise, budget=1000,
                 stubs={0x4EA30: Stub(ret=(stub_id << 12) | 0x48, args=1)}, note="a port-select field rewritten, two device words stored for some ids and port numbers"))
VALID_N = [3, 26, 104, 133, 162, 1, 38, 111, 8, 144]
ER = [(n, k, c) for n, k, c in [(200, 5, ord("K")), (0, 0, ord("K")), (199, 63, ord("K")), (9, 5, ord("K")), (137, 64, ord("K")), (137, 255, ord("K")), (101, 0, ord("K"))]]
ER += [(VALID_N[c % len(VALID_N)], (c * 5) % 64, c) for c in range(32, 100)] + [(5, 63, ord("K")), (8, 0, ord("K")), (38, 1, ord("C")), (4, 7, 0x130)]
for i, (n, k, c) in enumerate(ER):
    add(Scenario(name="f.encode_revision.%d" % i, function=0x4E2C8, args=(n, k, c), budget=1000, note="number, field and letter packed; out-of-range values give -1"))
for i, n in enumerate([0, 1, 3, 6]):
    add(Scenario(name="f.reset_node_block.%d" % i, function=0x4EEA0, args=(n,), ret_bits=0, dev_default=noise, budget=5000, stubs={0x4E838: Stub(ret=0, args=2)},
                 note="a node's register block cleared and set up, two copy loops, one call"))
PC = [(idw, nib, port, w276, w316) for idw in (0xD100, 0xD000) for nib in (3,) for port in (15, 9) for w276 in (0, 1 << 31) for w316 in (0, 0x20)]
PC += [(0xD100, 0, 15, 0, 0), (0xD100, 8, 15, 0, 0x20), (0xD100, 3, 7, 0, 0), (0x1234, 3, 15, 0, 0x20), (0xD000, 3, 9, 0x7FFFFFFF, 0x20), (0xD000, 3, 9, 1 << 31, 0x1),
       (0xD000, 3, 9, 0, 0x1), (0xD000, 3, 9, 1 << 31, 0x21), (0xD000, 3, 9, 0x80000001, 0xFFFFFFDF), (0xD100, 3, 15, 0x80000001, 0x1), (0xD100, 3, 15, 0, 0x21), (0xD100, 3, 15, 0x1, 0x20)]
for i, (idw, nib, port, w276, w316) in enumerate(PC):
    s = BUF + (port & 7) * 64
    add(Scenario(name="f.port_check.%d" % i, function=0x4F3EC, args=(BUF, port), ram=RAM, budget=1000, regs={"gp": GP},
                 init=[(BUF + 4, word((nib << 28) | (idw << 12))), (s + 276, word(w276)), (s + 316, word(w316))], stubs={0x680CC: Stub(ret=0, args=2)},
                 note="bit 31 of one status word and bit 5 of another, the id and its nibble, then the failing combination reported through the callee"))
add(Scenario(name="f.map_flash_entry.0", function=0x5C54, ret_bits=0, budget=1000, stubs={0x5B30: Stub(ret=0, args=5)}, note="a jump through the uncached alias, the page mask, one TLB entry write, a return through the mapped alias"))
for i, (r, v) in enumerate(itertools.product([0, 1, 2, 3, 4, 0x15], [0, 0x10, 0x40, 0x50, 1, 0x20])):
    add(Scenario(name="f.processor_enabled.%d" % i, function=0x5FF0C, ram=RAM, regs={"gp": GP}, budget=1000, init=[(GP - 32072, dword(BUF + 0x200)), (BUF + 0x200, dword(v))],
                 stubs={0x6B530: Stub(ret=r, args=0)}, note="by processor number: always, bit 4, bit 6 of a flag word, or never"))
MB = []
for n in [0, 1, 7, 8, 9, 16, 63, 64, 65, 72, 127, 128, 129, 191, 192, 200]:
    for a in (0, 3):
        MB += [(a, 0x100 + a, n), (0x200 + a, a, n), (0x10 + a, a, n), (0x40 + a, 0x101 + a, n), (0x41 + a, 0x20 + a, n), (a, a, n)]
MB += [(0x11, 1, 127), (0x11, 1, 191), (0x41, 1, 127)]
for i, (d, s, n) in enumerate(MB):
    add(Scenario(name="f.move_bytes.%d" % i, function=0x64BE8, args=(BUF + 0x100 + d, BUF + 0x100 + s, n), ram=RAM, budget=20000,
                 init=[(BUF + 0x100, bytes((j * 7 + 3) & 0xFF for j in range(0x400)))], out=[(BUF + 0x100, 0x400)],
                 note="an overlap-safe copy: forward or backward, aligned or not, bytes, doublewords and 64-byte blocks"))
for i, (regs, adv) in enumerate([((0x1111, BUF + 0x300, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77), 0), ((0xFFFFFFFFFFFFFFFF, 0x1234, 0, 1, 2, 3, 4, 5), 0), ((0, 0, 0, 0, 0, 0, 0, 0), 5), ((BUF + 0x300, BUF + 0x340, 7, 8, 9, 10, 11, 12), 20)]):
    def fmt_cb(m, args, adv=adv):
        m.model.write(args[1], dword(BUF + 0x300 + adv))
        return 0
    add(Scenario(name="f.format_with_arguments.%d" % i, function=0x675F4, args=(BUF + 0x300,) + regs[1:], ram=RAM, budget=1000, init=[(BUF + 0x300, b"\xAA" * 48)], out=[(BUF + 0x300, 48)],
                 stubs={0x29548: Stub(ret=fmt_cb, args=4, view=lambda m, a: (a[0], a[2]) + tuple(m.model.read(a[3], 48)[k:k + 8].hex() for k in range(0, 48, 8)))},
                 note="the argument registers spilled, the formatter called with a pointer slot and the spilled block, a zero byte stored where the slot ends"))
for i, (sec, ms, us, ret) in enumerate([(1, 2, 3, 0), (0, 0, 0, 0), (4000, 999, 999, 0), (5000, 1, 1, 0), (0xFFFFFFFF, 5, 6, 0), (7, 8, 9, -3 & M64), (-1 & 0xFFFFFFFF, 0x7FFFFFFF, 1, 0)]):
    def clock(m, args, sec=sec, ms=ms, us=us, ret=ret):
        for k, v in enumerate((sec, ms, us)):
            m.model.write(args[1 + k], word(v))
        return ret
    add(Scenario(name="f.read_time_microseconds.%d" % i, function=0x67660, budget=1000, ram=RAM, stubs={0x63008: Stub(ret=clock, args=4)},
                 note="three words from the callee combined as seconds, milliseconds and microseconds in 32 bits; an error result passed back"))
add(Scenario(name="f.init_port_regs.0", function=0x676C8, ret_bits=0, budget=1000, note="a fixed sequence of node register stores"))
add(Scenario(name="f.init_port_regs.1", function=0x676C8, ret_bits=0, budget=1000, dev_default=noise, note="the same, with the one register read returning noise"))
for i, n in enumerate([0, 1, 2, 3, 7]):
    add(Scenario(name="f.init_node_regs.%d" % i, function=0x67868, args=(n,), ret_bits=0, budget=5000, dev_default=noise, note="node n's registers set, two read-modify-write loops and a clearing loop"))
for i, r in enumerate([0, 5, (-1 & M64), (-3 & M64), (-7 & M64), 0x7FFFFFFF, 0x80000000]):
    add(Scenario(name="f.call_op_pointer.%d" % i, function=0xD748, args=(BUF + 0x100, BUF + 0x180, BUF + 0x188), ram=RAM, budget=1000,
                 init=[(BUF + 0x100, b"\x00" * 32 + dword(PTR)), (BUF + 0x180, b"\xEE" * 16)], out=[(BUF + 0x180, 16)], stubs={0x300000: Stub(ret=r, args=3, name="op")},
                 note="the pointer in the object called; its result stored and the status word set to 0, -4 or -5"))
STR = [b"123", b"  \t-77", b"+9z", b"0x1f", b"0X1F", b"0b101", b"0B11", b"0777", b"0", b"", b"xyz", b"zz", b"Zz9", b"0x", b"0b", b"0xg", b"1_2", b"99999999999999999999",
       b"-0x10", b"  0", b"\t\t 5 6", b"0b102", b"-", b"+", b"7fffffffffffffff", b"0xFFFFFFFFFFFFFFFF", b"a0", b"Az", b"0y1", b"0a1", b"0c1", b"0w1", b"0Y1", b"0W1",
       b"0b2", b"0b0", b"0b3", b"0x0", b"0xA", b"0xa", b"0xF", b"0xG", b"0xf", b"0xg"]
for i, s in enumerate(STR):
    for j, base in enumerate([0, 10, 16] if i % 2 else [0, 8, 2, 36]):
        add(Scenario(name="f.parse_integer.%d.%d" % (i, j), function=0x683B8, args=(BUF + 0x100, BUF + 0x300 if (i + j) % 5 else 0, base), ram=RAM, budget=5000,
                     init=[(BUF + 0x100, s + b"\0"), (BUF + 0x300, b"\xEE" * 8)], out=[(BUF + 0x300, 8)], note="blanks, sign, base prefix and digits; the end pointer stored when given"))
for ch in range(1, 128):         # every character as the first, after a digit, a zero, a blank and a hex prefix, so each class boundary is crossed
    for tag, text, bases in [("a", bytes([ch]), (0, 16, 36)), ("b", b"1" + bytes([ch]), (36,)), ("c", b"0" + bytes([ch]), (0,)), ("d", b" " + bytes([ch]), (0, 16)),
                             ("f", b"0x" + bytes([ch]), (0, 16))]:
        for base in bases:
            add(Scenario(name="f.parse_integer.%s%d.%d" % (tag, ch, base), function=0x683B8, args=(BUF + 0x100, BUF + 0x300, base), ram=RAM, budget=5000,
                         init=[(BUF + 0x100, text + b"\0"), (BUF + 0x300, b"\xEE" * 8)], out=[(BUF + 0x300, 8)], note="a character at each class boundary of the digit tests"))


# ---- package g: routines that make two calls

OBJ = BUF + 0x100
FLAG58, FLAG18 = LOCAL + 0x608058, LOCAL + 0x608018
for fn, tag in [(0x66F8, "wait_scratch_clear"), (0x641D4, "wait_scratch_clear_b")]:
    for i, (flags, times) in enumerate([([0], [5]), ([1, 1, 0], [100, 10_000_100, 10_000_101]), ([5, 0], [M64 - 15, 3]), ([1, 1, 0], [M64 - 15, 3, 0x989680]),
                                        ([1, 1, 1, 0], [7, 20_000_000, 7, 20_000_000]), ([M64, 0], [0, 10_000_001]), ([1 << 40, 0], [0, 10_000_000])]):
        add(Scenario(name="g.%s.%d" % (tag, i), function=fn, ret_bits=0, budget=2000, dev={FLAG58: flags}, stubs={0x6B73C: Stub(ret=times, args=0)},
                     note="a deadline ten seconds after the first time read; the clear is written once a later read is past it"))
for i, (r1, r2) in enumerate([(0, 0), (5, 0x1234), (M64, 7), (0x123456789, M64)]):
    add(Scenario(name="g.call_with_result.%d" % i, function=0xDAA8, budget=1000, stubs={0x3AD4: Stub(ret=r1, args=0), 0xDA58: Stub(ret=r2, args=1)},
                 note="the first callee's result passed to the second, whose result is returned"))
    add(Scenario(name="g.call_with_arg.%d" % i, function=0x4E080, args=(r1 ^ 0x55,), budget=1000, stubs={0x3AD4: Stub(ret=r2, args=0), 0x4DFF8: Stub(ret=r1, args=1)},
                 note="the first callee run for its effect, the argument passed on to the second"))

RB = BUF + 0x400
RING = bytes((i * 13 + 5) & 0xFF for i in range(128))
MSGS = sorted({(a4, p) for a4 in (0, 5, 100, 120, 127) for p in (0, 1, 3, 40, 127 - a4, 128 - a4, 129 - a4, 133 - a4) if 0 <= p <= 127})
for i, (a4, pay) in enumerate(MSGS):
    h0 = (a4 - 2) & 127
    ring = bytearray(RING)
    ring[h0] = pay + 1
    add(Scenario(name="g.pop_ring_message.%d" % i, function=0xDDE4, args=(OBJ, BUF + 0x600, OBJ + 0x80), ram=RAM, real=(0x64BE8,), budget=5000,
                 init=[(OBJ + 8, word(5)), (OBJ + 16, dword(RB)), (OBJ + 0x80, b"\xEE" * 8), (RB, bytes(ring)), (RB + 132, word(h0)), (BUF + 0x600, b"\xAA" * 160)],
                 out=[(BUF + 0x600, 160), (OBJ + 8, 4), (OBJ + 0x80, 8), (RB + 132, 4)], ret_bits=0,
                 note="a length-prefixed message taken from a 128-byte ring: whole, ending exactly at the end, or wrapped"))

DATA = bytes((i * 29 + 7) & 0xFF for i in range(96))
for i, (delta, off, count, stop, big) in enumerate((d, o, c, s, b) for d in (0, 3) for o in (0, 1, 6, 9) for c in (0, 1, 2, 5, 8, 9, 20) for s, b in ((None, 0), (0, 0), (3, 1)) if s is None or s < c):
    def cb(m, a, stop=stop, big=big):
        k = m.state["k"] = m.state.get("k", 0)
        m.state["k"] = k + 1
        return (1 << 40 if big else 9) if k == stop else 0
    add(Scenario(name="g.visit_bytes.%d" % i, function=0x12788, args=(OBJ, off, 0x100 + i, count, PTR), ram=RAM, budget=5000, init=[(OBJ, dword(BUF + 0x500 + delta)), (BUF + 0x500, DATA)],
                 stubs={0x300000: Stub(ret=cb, args=2, name="visit")}, note="doublewords read from an unaligned start, the top byte given to the function each time, the count and a stop on the first nonzero result"))

B12F = BUF + 0x500
for i, (hook, byte, want, rets, flip) in enumerate([(0, 0x25, 0x25, [0], 0), (0, 0x20, 0x25, [0], 0), (0, 0x30, 0x25, [0], 0), (1, 0x25, 0x25, [0], 0), (1, 0x25, 0x25, [3], 0), (1, 0x01, 0x25, [0, 0], 2),
                                                    (1, 0x01, 0x25, [0, 0, 0, 0], 4), (1, 0x01, 0x25, [0, 1, 0], 9), (1, 0x01, 0x25, [0, 0, 0x100000000], 9), (1, 0x30, 0x25, [0], 0), (1, 0x20, 0x20, [0], 0),
                                                    (1, 0x01, 0x25, [0, 0, 0, 5], 9), (1, 0x01, 0x25, [0], 1)]):
    def hk(m, a, rets=rets, flip=flip, want=want):
        n = m.state["n"] = m.state.get("n", 0) + 1
        if n == flip:
            m.model.write(B12F + 0x11, bytes([want]))
        return rets[min(n - 1, len(rets) - 1)]
    add(Scenario(name="g.wait_byte_value.%d" % i, function=0x12F1C, args=(OBJ, 0x10, want), ram=RAM, budget=5000,
                 init=[(OBJ, dword(B12F)), (OBJ + 16, dword(PTR if hook else 0)), (B12F + 0x11, bytes([byte]))], stubs={0x300000: Stub(ret=hk, args=1, name="hook")},
                 note="a status byte polled for a value, a hook called first and between polls: -5 from it, -2 for bit 5, or the value seen"))

for i, (code, nib, r1, r2) in enumerate(itertools.product([3, 98, 5, 15, 0], [15, 5, 3, 0, 2, 12, 14], [-3 & M64, 0, 7], [0, 9])):
    add(Scenario(name="g.read_record_step.%d" % i, function=0x186D8, args=(OBJ, code), ram=RAM, budget=1000, init=[(OBJ + 164, word(0x1111)), (OBJ + 172, word(0x2222)), (OBJ + 184, word((nib << 28) | 0x0ABCDEF))],
                 out=[(OBJ + 160, 0x28)], stubs={0x13D8C: Stub(ret=r1, args=2), 0x13AC0: Stub(ret=r2, args=2)},
                 note="two callees, the second only when the marker nibble is not the code's; -11 when it is 15 after that"))

SRC = BUF + 0x500
for i, (l1, l2) in enumerate([(3, 4), (0x43, 0x45), (0, 0), (0x3F, 1), (0xFF, 0xC2), (1, 0x7F)]):
    p1 = bytes(0x10 + k for k in range(l1 & 63))
    p2 = bytes(0x70 + k for k in range(l2 & 63))
    add(Scenario(name="g.copy_two_fields.%d" % i, function=0x1CBA0, args=(OBJ, BUF + 0x200), ram=RAM, real=(0x64BE8,), budget=5000, ret_bits=0,
                 init=[(OBJ, dword(SRC)), (SRC, bytes([l1]) + p1 + bytes([l2]) + p2), (BUF + 0x200, b"\xAA" * 0x100)], out=[(BUF + 0x200, 0x100), (OBJ, 8)],
                 note="two length-prefixed fields copied through the byte copy, the pointer advanced past them"))
    add(Scenario(name="g.copy_fields_c.%d" % i, function=0x1CCE0, args=(OBJ, BUF + 0x200), ram=RAM, real=(0x64BE8,), budget=5000, ret_bits=0,
                 init=[(OBJ, dword(SRC)), (SRC, bytes([l1]) + p1 + bytes([0xB1, 0xB2, l2]) + p2), (BUF + 0x200, b"\xAA" * 0x100)], out=[(BUF + 0x200, 0x100), (OBJ, 8)],
                 note="a length-prefixed field, two bytes, a second field with its length stored, the pointer advanced"))

for i, (start, n) in enumerate([(0, 0), (0, 1), (0, 5), (100, 3), (32750, 8), (32752, 7), (32759, 0), (32758, 0), (5, 0), (32755, 3)]):
    add(Scenario(name="g.read_text_bytes.%d" % i, function=0x29E10, args=(7, start, n, BUF + 0x100), ram=RAM, budget=5000, init=[(BUF + 0x100, b"\xAA" * 48)], out=[(BUF + 0x100, 48)],
                 stubs={0x29DF0: Stub(ret=lambda m, a: (a[1] * 3 + 0x41) & 0x1FF, args=2), 0x40E0: Stub(ret=0, args=1)},
                 note="a byte read per index through the callee with a short delay between, a zero byte after them; none past index 32758"))

for i, (r1, rets) in enumerate([(-1 & M64, [5]), (-5 & M64, [5]), (0, [3]), (4, [0, 0, 0, 9]), (0, [0, 0x100000000]), (1, [-2 & M64])]):
    add(Scenario(name="g.run_until_result.%d" % i, function=0x2AE88, args=(0x11, 0x22, BUF + 0x100), ram=RAM, budget=1000, init=[(BUF + 0x100, b"\xEE" * 8)], out=[(BUF + 0x100, 8)],
                 stubs={0x2AE60: Stub(ret=r1, args=3), 0x2AB98: Stub(ret=rets, args=2)}, note="the first callee's sign decides whether the second is called until it returns nonzero"))

S2B = 0x92000000010C0000 + 0x20000
for i, (which, ready, clear, setv) in enumerate([(1, 0, 0, 1), (1, 1, 2, 3), (1, 5, 0x80, 0xFF), (1, 998, 0xFE, 0x01), (1, 999, 2, 3), (1, None, 0xFE, 0), (0, 0, 0, 1), (0, 3, 2, 0x81), (0, None, 2, 0), (0, 999, 0xFE, 1)]):
    reg, other = (S2B + 373, S2B + 381) if which else (S2B + 381, S2B + 373)
    seq = [clear] * (ready if ready is not None else 1) + ([setv] if ready is not None else [])
    add(Scenario(name="g.wait_status_bit.%d" % i, function=0x2AFE0, args=(S2B - 0x20000, which, 0x1234), regs={"gp": GP}, ram=RAM, budget=200000,
                 init=[(GP - 31488, dword(0xC00000001FC8A958))], dev={reg: seq, other: [0], S2B + 368: 0xA5, S2B + 376: 0x5A}, stubs={0x6B79C: Stub(ret=0, args=1), 0x680CC: Stub(ret=0, args=3)},
                 note="a status bit polled up to 1000 times with a 10 microsecond wait between, the error reported on a timeout, the other byte returned"))

for i, (w, r) in enumerate(itertools.product([0x310A9, 0x100A10A9, 0, 0x310AA, 0xFFFFFFFF], [0x12345678, 0x8000, 0xFFFF, 0x7FFF, 0, M64 - 4])):
    add(Scenario(name="g.read_device_number.%d" % i, function=0x2C16C, args=(BUF + 0x100, BUF + 0x200), ram=RAM, budget=1000, init=[(BUF + 0x200, word(w))],
                 stubs={0x29E10: Stub(ret=0, args=4), 0x67518: Stub(ret=r, args=1)}, note="the base moved by 0x80000 for two ids, the text read from index 663, the number's low 16 bits sign-extended"))

for i, (obj, r) in enumerate([(OBJ, 0), (OBJ, 0x1234567890), (OBJ, M64)]):
    add(Scenario(name="g.call_through_object.%d" % i, function=0x3C9AC, args=(0x77 + i,), ram=RAM, regs={"gp": GP}, budget=1000, init=[(GP - 30512, dword(PTR)), (OBJ + 32, dword(PTR + 8))],
                 stubs={0x300000: Stub(ret=obj, args=0, name="first"), 0x300008: Stub(ret=r, args=1, name="second")}, note="a function pointer from the global table, then one from the object it returns"))

for i, (idw, bit0, hi) in enumerate([(0xC002, 1, 0), (0xD002, 1, 0), (0xD102, 1, 0), (0xD112, 1, 0), (0xC003, 1, 0), (0, 1, 0), (0xD000, 1, 0), (0xFFFF, 1, 0), (0xD002, 0, 0), (0xC001, 0, 0), (0xD112, 1, 0xF),
                                       (0xD102, 3, 0), (0xD002, 0x10000, 0)]):
    add(Scenario(name="g.check_device_id.%d" % i, function=0x42184, args=(OBJ, 0x123456), ram=RAM, regs={"gp": GP}, budget=1000, init=[(OBJ + 4, word((hi << 28) | (idw << 12) | bit0)), (GP - 29016, dword(0xC00000001FC8B000))],
                 stubs={0x680CC: Stub(ret=0, args=6)}, note="the id in bits 27:12 compared with four known ids, the word's low bit checked first; errors reported through the callee"))

HS = [b"0", b"9", b"az", b"AZ", b"/:@[`{", b"hello world!", b"Zz09Aa-_", b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789", b"", b"---", b"x" * 40, b"0123456789abcdefghijklmnopqrstuvwxyz"]
for i, (s, tm) in enumerate((s, t) for s in HS for t in (0x12345, 0x1FFFFFFFF)):
    add(Scenario(name="g.hash_alnum.%d" % i, function=0x42E30, args=(BUF + 0x200, len(s) - (1 if i % 5 == 4 and s else 0)), ram=RAM, real=(0x1ACE8,), budget=5000, init=[(BUF + 0x200, s + b"\0")],
                 stubs={0x6B73C: Stub(ret=tm, args=0)}, note="digits and letters hashed by 36, other bytes skipped, the microsecond time when the sum is zero"))

W445, ST445, MK445 = 0x9200000001008000, 0x9200000001008100, 0x9200000001008200
R445 = random.Random(445)
STV = [0, 1 << 49, 1 << 48, (1 << 49) | (1 << 48), 0x123456789ABC]
MKV = [0, 16, 32, 48, 0xF0, M64, 1, 2, 0x11, 0x21, 0x3]
for i in range(240):
    s0, v = R445.choice([0, 1, 2, 3, 0x12, 0x13]), R445.choice([0, 1, 2, 3, 4, 5])
    st = [R445.choice(STV) for _ in range(R445.randrange(1, 5))]
    mk = [R445.choice(MKV) for _ in range(R445.randrange(1, 5))] + [0]
    add(Scenario(name="g.handshake_processors.%d" % i, function=0x445C0, ret_bits=0, regs={"gp": GP}, ram=RAM, budget=5000,
                 init=[(GP - 32160, dword(ST445)), (GP - 32144, dword(W445)), (GP - 32072, dword(MK445))], dev={ST445: st, MK445: mk}, stubs={0x6B530: Stub(ret=[s0, v], args=0)},
                 note="two register writes, each after a wait on a status bit and a mask bit chosen by the processor number, both parities"))

LISTS = [b"abc:12;de:345;f:;gh;i:x", b"k:" + b"v" * 40 + b";z:1", b"a:1;a:2", b"ab:1;abc:2;abcd:3", b";;:;x:y", b"nocolon", b"q:r"]
KEYS = [b"abc", b"de", b"f", b"gh", b"i", b"zz", b"a", b"", b"abc:", b"k", b"z", b"abcd", b"x", b"q"]
for i, (lst, key) in enumerate((l, k) for l in LISTS for k in KEYS):
    add(Scenario(name="g.find_option.%d" % i, function=0x45238, args=(BUF + 0x200, BUF + 0x300, BUF + 0x400 if i % 11 else 0), ram=RAM, real=(0x675A0, 0x41FB8), budget=5000,
                 init=[(BUF + 0x200, lst + b"\0"), (BUF + 0x300, key + b"\0"), (BUF + 0x400, b"\xAA" * 48)], out=[(BUF + 0x400, 48)],
                 note="items split at semicolons, a key compared by length, a value of at most 31 bytes copied after a colon"))

ROWS = b"".join(word(0x11 * (r + 1)) + word([1, 2, 5, 31, 0x40, 0x12345, 0, 3, 4, 6, 7, 8, 9, 10][r]) + b"\xAA" * 8 for r in range(14))
for i, (key, port, old) in enumerate([(0x11, 0, 0), (0x22, 3, M64), (0x55, 7, 0x5A5A5A5A), (0x66, 9, 0), (0x33, 8, M64), (0x44, 15, 0x1234), (0xE0, 2, 0), (0x99, 5, M64), (0x77, 1, 0), (0xEE, 4, 0), (0x12, 3, 0)]):
    add(Scenario(name="g.set_port_field.%d" % i, function=0x4BAB4, args=(BUF + 0x400, port, key), ret_bits=0, ram=RAM, real=(0x4BA5C,), budget=2000, patch=[(0x163AD8, ROWS)],
                 init=[(BUF + 0x400 + (port & 7) * 64 + 268, word(old))], out=[(BUF + 0x400, 0x200)], stubs={0x680CC: Stub(ret=0, args=2)},
                 note="a row found by key, its second word set in bits 22:18 of the port's word; 2 and a message when it is not found"))

for i, n in enumerate([0, 1, 5, 31, 32, 63, 64, 65]):
    add(Scenario(name="g.clear_flag_bit.%d" % i, function=0x5FD98, args=(n,), ret_bits=0, ram=RAM, regs={"gp": GP}, budget=1000, init=[(GP - 31736, dword(OBJ)), (OBJ, dword(M64 if i % 2 else 0x123456789ABCDEF0))], out=[(OBJ, 8)],
                 stubs={0x66F8: Stub(ret=0, args=0), 0x66DC: Stub(ret=0, args=0)}, note="bit n of a doubleword cleared between the two callees"))

for i, (sel, name) in enumerate([(3, b"abcdefghijklmnopqr"), (0x13, b"short"), (0xF3, b""), (2, b"abc"), (4, b"abc"), (0, b"x"), (0x3, b"abcdefghijklmn")]):
    # 0x45208 runs real and is Rust now, retiring fewer instructions than SGI's, so the count is not compared.
    add(Scenario(name="g.report_device_name.%d" % i, function=0x64258, args=(BUF + 0x200, sel), ram=RAM, regs={"gp": GP}, budget=2000, real=(0x45208,), init=[(BUF + 0x200, name + b"\0")],
                 stubs={0x680CC: Stub(ret=0x31 + i, args=2, view=lambda m, a: (a[0], bytes(m.model.read(a[1], 16)).hex()))}, note="14 bytes of the name copied and reported when the low four bits of the selector are 3")).same_count = False

for i, (r, args) in enumerate([(0x80, (0x1111, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88)), (0, (0x1111, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88)), (0x7F, (1, 2, 3, 4, 5, 6, 7, 8)),
                               (0xFF, (BUF, 0x1234, 0, M64, 0, 0, 0, 5)), (0x100, (BUF, 9, 9, 9, 9, 9, 9, 9)), (0x180, (0, 0, 0, 0, 0, 0, 0, 0))]):
    add(Scenario(name="g.print_if_enabled.%d" % i, function=0x66D3C, args=args, ram=RAM, budget=1000,
                 stubs={0x3A20: Stub(ret=r, args=0), 0x303F4: Stub(ret=5, args=2, view=lambda m, a: (a[0],) + tuple(m.model.read(a[1], 56)[k:k + 8].hex() for k in range(0, 56, 8)))},
                 note="arguments spilled, a flag word tested, the callee given the first argument and the block of the rest"))

for i, (ret, n, k, c) in enumerate([(-1 & M64, 3, 5, 75), (0, 0, 0, 75), (0, 3, 5, 75), (4, 3, 0, 75), (0, 0, 5, 75), (0, 200, 0, 75), (0, 26, 63, 75), (0, 104, 1, 67), (2, 133, 4, 73), (0, 0, 0, 0), (-7 & M64, 0, 0, 0)]):
    def blk(m, a, ret=ret, n=n, k=k, c=c):
        for j, v in enumerate((n, k, c)):
            m.model.write(a[1 + j], word(v))
        return ret
    add(Scenario(name="g.read_revision_code.%d" % i, function=0x68724, args=(0x4444,), ram=RAM, real=(0x4E2C8,), budget=3000, stubs={0x24CC8: Stub(ret=blk, args=5)},
                 note="a block of three words from the callee: its sign, a zero pair, or the encoded revision"))

CL = 0x9000000034000000
CLASS_REG = LOCAL + 0x608008
for i, (n, typ, reg, code, r44) in enumerate([(0, 0x8000, 0, 55, 0), (1, 0x4000, 0, 55, 0), (3, 0xC000, 0, 55, 0), (0, 0x0000, 0, 55, 0), (1, 0x1000, 0, 56, 0), (2, 0x2000, 0, 57, 0), (0, 0xF000, 0, 48, 0),
                                              (0, 0x0000, 0, 81, 0), (0, 0x0000, 0, 99, 0), (0, 0x0000, 0, 0, 0), (1, 0x0000, 0, 55, -3 & M64), (0, 0x0000, 1 << 61, 55, 0), (0, 0x0000, (1 << 61) | (1 << 62), 56, 0),
                                              (0, 0x0000, 1 << 62, 57, 0), (2, 0x0000, 0x1234, 48, 0), (0, 0x0000, (1 << 61) | (1 << 62) | 0xF, 81, 0), (0, 0x0000, 0, 54, 0), (0, 0x0000, 0, 58, 0), (0, 0x0000, 0, 47, 0), (0, 0x0000, 0, 82, 0), (0, 0x0000, 0, 55, 0), (0, 0x8000, 0, 55, 0), (0, 0x0000, 0, 56, 0), (0, 0xC000, 0, 55, 0)]):
    add(Scenario(name="g.classify_node.%d" % i, function=0x68BA0, args=(n,), budget=1000, dev={CL + (n << 33): typ | 0x0F0F0F0F0F0F0000 | (0x0FFF if i % 2 else 0x0ABC), CLASS_REG: reg}, ram=RAM,
                 stubs={0x44BA4: Stub(ret=lambda m, a, code=code, r44=r44: (m.model.write(a[1], word(code)), r44)[1], args=2), 0x680CC: Stub(ret=0, args=3)},
                 note="the node's word tested for three types, a register's bits 61 and 62, the callee's class mapped to 1 to 5; bits 61 and 62 set"))

C150 = LOCAL + 0x400150
for i, (cnt, val) in enumerate(itertools.product([0, 1, 2, 4], [0, 0x10, 0x20, 0x30, 0x40, 0x80, 0xFF, 0xF0, 0x8, 0x1, 1 << 40, M64])):
    add(Scenario(name="g.no_enabled_bits.%d" % i, function=0x68F64, budget=2000, dev={C150: val}, stubs={0x6B530: Stub(ret=cnt, args=0)},
                 note="bit 4 plus the processor index of a word, over as many processors as the callee counts; 1 when none is set"))

for i, (flag, r) in enumerate([(0, 0), (1, 5), (0x100000000, M64), (0, 7), (M64, 0x1234)]):
    add(Scenario(name="g.maybe_set_f3.%d" % i, function=0x697BC, args=(flag,), budget=1000, stubs={0x3A2C: Stub(ret=0, args=1), 0x3A38: Stub(ret=r, args=0)},
                 note="the first callee only for a nonzero flag, the second's result returned"))


# ---- package h: routines that make three calls

CPU_REG = LOCAL + 0x20
for i, cpu in enumerate([0, 1, 2, 3, 0x12]):
    add(Scenario(name="h.init_processor.%d" % i, function=0x1580, ret_bits=0, budget=3000, dev={CPU_REG: cpu}, stubs={0x50C34: Stub(ret=0, args=0), 0x5C20: Stub(ret=0, args=0)},
                 note="Status and the cleared registers, marks written to two per-processor doublewords chosen by the processor number, the floating-point tests passed"))
add(Scenario(name="h.init_processor.fp_fail", function=0x1580, ret_bits=0, budget=3000, dev={CPU_REG: 1}, patch=[(0x17C8, bytes(4)), (0x1874, bytes(4))], stubs={0x50C34: Stub(ret=0, args=0), 0x5C20: Stub(ret=0, args=0)},
             note="the two floating-point test branches replaced by nops so the failure blocks run: a mark of 0x81 and the call for each"))

BUSCLK = CONFIG + 0x18
for i, v in enumerate([200_000_000, 1_000_000, 2_000_000, 133_000_000, 999_999, M64, 3_000_000_001, 0]):
    add(Scenario(name="h.timer_reload_value.%d" % i, function=0x6144, dev={BUSCLK: v}, note="the clock in the record divided by one million, halved, less one, placed in two fields"))
REG8, REG4 = 0x9200000001008300, 0x9200000001008400
for i, (a1, a2, a3, poll) in enumerate([(0, 0, 5, [2]), (0x3FF, 0x3F, 0, [0, 0, 3]), (0x123, 0x5, 100, [1, 1, 2]), (M64, M64, 7, [0, 2]), (1, 2, 3, [0xFFFFFFFFFFFFFFFE, 0x3])]):
    add(Scenario(name="h.timer_command.%d" % i, function=0x6144, entry=0x6188, args=(REG8, a1, a2, a3), budget=5000, dev={BUSCLK: 200_000_000, REG8: poll}, stubs={0x6B79C: Stub(ret=0, args=1)},
                 note="a command word written as a doubleword, polled for bit 1, the delay called, bit 0 returned"))
    add(Scenario(name="h.timer_command_w.%d" % i, function=0x6144, entry=0x61FC, args=(REG4, a1, a2, a3), budget=5000, dev={REG4: [v & 0xFFFFFFFF for v in poll]}, stubs={0x6B79C: Stub(ret=0, args=1)},
                 note="the same through a word register"))

for i, (idx, lim, rets) in enumerate([(0, 0, [0]), (3, 3, [0]), (5, 3, [0]), (0, 3, [0, 0, 0]), (0, 3, [0, 5, 0]), (0, 2, [-1 & M64] * 40), (0, 3, [-1 & M64, -1 & M64, 0, 0, 0]), (1, 4, [-7 & M64]),
                                      (0, 3, [0, -2 & M64]), (2, 40, [-1 & M64] * 29 + [0] * 12), (2, 40, [-1 & M64] * 30 + [0]), (0, 1, [0x100000000])]):
    add(Scenario(name="h.run_poll_callback.%d" % i, function=0xD160, args=(OBJ,), ram=RAM, budget=20000, init=[(OBJ + 16, word(idx) + word(lim) + dword(PTR))], out=[(OBJ + 16, 16)],
                 stubs={0x300000: Stub(ret=rets, args=1, name="step")}, note="the callback called until the index reaches the limit; -1 retried 29 times then the index set to the limit; another negative returned"))
add(Scenario(name="h.run_poll_callback.entry2", function=0xD160, entry=0xD204, budget=1000, stubs={0x3AD4: Stub(ret=0x99, args=0), 0xD228: Stub(ret=5, args=1)}, note="the second routine: the first callee's result handed to the second"))

for i, n in enumerate([0, 1, 3, 5]):
    add(Scenario(name="h.clear_slot_and_flush.%d" % i, function=0xDA58, args=(OBJ,), ram=RAM, ret_bits=0, budget=1000, init=[(OBJ, bytes(range(256)) * 6)], out=[(OBJ + 300, 0x200)],
                 stubs={0xF2E8: Stub(ret=n, args=0), 0x64198: Stub(ret=0, args=2)}, note="a word cleared in the 24-byte slot the callee names, two calls on the slot's pointer and a fixed offset"))
add(Scenario(name="h.write_three_patterns.0", function=0x128A8, args=(0x1234,), ret_bits=0, budget=1000, stubs={0x132B8: Stub(ret=0, args=3)}, note="three calls with fixed pattern pairs"))
for i, (w88, r1, r2, r3) in enumerate(itertools.product([0, 5], [0, 7, -3 & M64], [0, 4], [0, 9, -2 & M64])):
    add(Scenario(name="h.call_chain_pick.%d" % i, function=0x12DE4, args=(OBJ, 11, 22, 33), ram=RAM, budget=1000, init=[(OBJ + 88, word(w88))],
                 stubs={0x12B10: Stub(ret=r1, args=1), 0x12938: Stub(ret=r2, args=0), 0x12908: Stub(ret=r3, args=4)}, note="one of two callees by a flag word, a nonzero result returned, else the third"))
for i, (w152, n, r) in enumerate(itertools.product([0, 0x10, 0x7FFF, 0x8000], [0, 5, 0xFFFF, 0x12345], [0, 3, -4 & M64])):
    add(Scenario(name="h.call_and_report.%d" % i, function=0x1320C, args=(OBJ, n), ram=RAM, budget=1000, init=[(OBJ + 152, word(w152))],
                 stubs={0x12E70: Stub(ret=r, args=4), 0x1EDD0: Stub(ret=0x77, args=1), 0x680CC: Stub(ret=0, args=3)}, note="the sum shifted left 16 passed on; a negative result reported and -1 returned"))
for i, (nib, d1, d2, r) in enumerate(itertools.product([15, 5, 0], [0, BUF + 0x300], [0, BUF + 0x340], [-3 & M64, 0, 4])):
    add(Scenario(name="h.read_two_fields.%d" % i, function=0x18558, args=(OBJ, d1, d2), ram=RAM, budget=1000, init=[(OBJ + 184, word((nib << 28) | 0x123456))],
                 stubs={0x13D8C: Stub(ret=r, args=2), 0x18514: Stub(ret=0, args=3)}, note="a record read; -6 for the end nibble, else the two optional copies"))

NAME = b"NAME-FIELD-0123"
HDR = [(10, 20, 5, 7, 5), (10, 5, 5, 7, 5), (10, 20, 15, 7, 5), (10, 20, 15, 20, 5), (10, 20, 15, 7, 3), (10, 20, 15, 7, 98), (10, 20, 25, 7, 5), (10, 25, 25, 7, 5), (0x80000000, 0x90000000, 0x7FFFFFFF, 7, 5)]
FLOW = [("match", [(0, 0)]), ("second", [(0, 1), (0, 0)]), ("fail13", [(0, 1), (-4 & M64, 1)]), ("err18", [(-2 & M64, 0)])]
for i, ((lo, hi, pos, ref, arg), (tag, seq)) in enumerate(itertools.product(HDR, FLOW)):
    def rec18(m, a, seq=seq):
        n = m.state["n"] = m.state.get("n", 0) + 1
        r, ok = seq[min(n - 1, len(seq) - 1)]
        m.model.write(a[1], NAME[:14] if (ok == 0 and n == len(seq)) or tag == "match" else b"OTHER-FIELD-XYZ"[:14])
        return r
    r13 = [s[0] for s in seq[1:]] if tag == "fail13" else [0]
    add(Scenario(name="h.read_matching_record.%d" % i, function=0x185FC, args=(OBJ, BUF + 0x300, arg), ram=RAM, real=(0x41FB8,), budget=5000,
                 init=[(OBJ + 164, word(ref)), (OBJ + 172, word(lo)), (OBJ + 176, word(hi)), (OBJ + 180, word(pos)), (BUF + 0x300, NAME + b"\0")], out=[(OBJ + 160, 0x30)],
                 stubs={0x18558: Stub(ret=rec18, args=3), 0x13AC0: Stub(ret=r13, args=2)}, note="the position reset from a reference word by the limits, then records read until the name matches or a call fails"))

for i, (l1, l2, l3) in enumerate([(3, 4, 5), (0x43, 0x45, 0x47), (0, 0, 0), (0x3F, 1, 2), (0xFF, 0xC2, 0xC3)]):
    data = b"".join(bytes([l]) + bytes((0x20 * k + j) & 0xFF for j in range(l & 63)) for k, l in enumerate((l1, l2, l3), 1))
    add(Scenario(name="h.copy_three_fields.%d" % i, function=0x1CC2C, args=(OBJ, BUF + 0x200), ram=RAM, real=(0x64BE8,), budget=5000, ret_bits=0,
                 init=[(OBJ, dword(BUF + 0x500)), (BUF + 0x500, data), (BUF + 0x200, b"\xAA" * 0x100)], out=[(BUF + 0x200, 0x100), (OBJ, 8)],
                 note="three length-prefixed fields copied through the byte copy, the pointer advanced past them"))

for i, (r142, r141, r13f) in enumerate([(0, 0, 0), (0, 0, 9), (-5 & M64, 0, 0), (-5 & M64, 5, 9), (-5 & M64, -2 & M64, 9), (7, 0, 0), (-3 & M64, 0, 0), (0x100000000, 0, 0)]):
    add(Scenario(name="h.read_record_fixed.%d" % i, function=0x33128, args=(OBJ, 0x11, 0x22), ram=RAM, budget=1000,
                 stubs={0x142D8: Stub(ret=r142, args=1), 0x14108: Stub(ret=r141, args=1), 0x13F60: Stub(ret=r13f, args=5)}, note="the first callee's result decides: pass it on, or retry through 0x14108, or the final call"))

TBL = 0x9200000001C00000
for i, (typ, r57, nn) in enumerate(itertools.product([0xC000, 0x8000, 0xC001, 0x0000, 0xF000, 0x1C000, 0xB000], [0, 5], [0, 1, 2])):
    word_v = typ | 0x0A0A0000
    def r834(m, a, r57=r57):
        m.model.write(a[1], word(0x1111)); m.model.write(a[2], word(0x2222))
        return r57
    add(Scenario(name="h.read_table_entry.%d" % i, function=0x42D98, args=(0x4000, nn, 0x5000), ram=RAM, regs={"gp": GP}, budget=1000, init=[(GP - 32648, dword(TBL))], dev={TBL + (nn << 33): word_v},
                 stubs={0x57834: Stub(ret=r834, args=3), 0x1D2C8: Stub(ret=0x31, args=4), 0x1CFAC: Stub(ret=0x32, args=0)}, note="a table word's type compared with 0xc000, then two results read and passed on or the other callee"))
    add(Scenario(name="h.read_entry_by_table.%d" % i, function=0x42F84, args=(nn, 0x5000), ram=RAM, regs={"gp": GP}, budget=1000, init=[(GP - 32648, dword(TBL))], dev={TBL + (nn << 33): word_v},
                 stubs={0x57834: Stub(ret=r834, args=3), 0x57700: Stub(ret=0x33, args=3), 0x42F04: Stub(ret=0x34, args=3)}, note="a table word's type compared with 0xc000, then two results read and passed on or the other callee"))
for i, (r, lb, tm) in enumerate(itertools.product([0, 5, M64], [3, 0x43, 0, 0x3F], [0x12345, 0x1FFFFFFFF])):
    def rec42(m, a, r=r, lb=lb):
        base = int.from_bytes(m.model.read(a[0] + 8, 8), "big")
        m.model.write(base + 34, bytes([lb]) + b"txt-" + b"\0" * 4)
        return r
    add(Scenario(name="h.read_entry_hash.%d" % i, function=0x42F04, args=(0x4000, BUF + 0x200, 0x5000), ram=RAM, budget=1000, init=[(BUF + 0x200, b"\xAA" * 8)], out=[(BUF + 0x200, 8)],
                 stubs={0x42D98: Stub(ret=rec42, args=4, view=lambda m, a: a + tuple(int.from_bytes(m.model.read(a[0] + k, 8), "big") for k in (0, 8, 16))), 0x6B73C: Stub(ret=tm, args=0), 0x42E30: Stub(ret=0x1234, args=2)}, note="the callee's frame record hashed, or the microsecond time on failure; stored through the pointer"))
for tag, fn, off, ret_ok in [("call_hook_a", 0x43730, 0, False), ("call_hook_b", 0x64F48, 48, True)]:
    for i, (w, r) in enumerate([(0, 0), (1, 0x55), (1, M64), (1, 0)]):
        add(Scenario(name="h.%s.%d" % (tag, i), function=fn, args=(0x77 + i,), ram=RAM, budget=1000, init=[(OBJ + off, dword(PTR if w else 0))],
                     stubs={0x3A38: Stub(ret=OBJ, args=0), 0x300000: Stub(ret=r, args=1, name="hook")}, note="the pointer from the callee tested, then called with the argument when set"))

for i, (r697, w, r29) in enumerate([(0, 0x310A9, 0), (-1 & M64, 0x310A9, 0), (-1 & M64, 0x310A9, 1), (-1 & M64, 0x100A10A9, 0), (-1 & M64, 0x100A10A9, 1), (-1 & M64, 0x55, 0), (5, 0x310A9, 0), (-3 & M64, 0xFFFFFFFF, 1)]):
    add(Scenario(name="h.check_device_ids.%d" % i, function=0x47A50, args=(0x12345 << 33 | 0x123, BUF + 0x200, 0x99), ram=RAM, regs={"gp": GP}, budget=1000, init=[(BUF + 0x200, word(w)), (GP - 29056, dword(0xC00000001FC80000)), (GP - 29016, dword(0xC00000001FC8B000))],
                 stubs={0x697EC: Stub(ret=r697, args=5), 0x29EBC: Stub(ret=r29, args=2), 0x680CC: Stub(ret=0, args=1)}, note="a lookup by the node number; for two ids a second callee, reported when it fails"))

def id_rec(k, l1, l2, ok):
    r = bytearray(((j * 37 + 11) & 0xFF) for j in range(80))
    r[0], r[1], r[2], r[3] = 0x28, k, 0x5A, l1
    r[(l1 & 63) + 4] = l2
    r[8 * k - 1] = 0
    if ok:
        r[8 * k - 1] = (-sum(r[:8 * k - 1])) & 0xFF
    else:
        r[8 * k - 1] = (1 - sum(r[:8 * k - 1])) & 0xFF
    return bytes(r)
for i, (r1ce, k, l1, l2, ok) in enumerate([(5, 1, 3, 4, 1), (0, 0, 3, 4, 1), (0, 1, 3, 4, 1), (0, 2, 3, 4, 0), (0, 3, 0x43, 0x45, 1), (0, 4, 0, 0, 0), (0, 6, 10, 2, 1), (0, 6, 0x3F, 0xFF, 0), (0, 7, 5, 1, 1)]):
    rec = id_rec(k, l1, l2, ok) if k else b"\x28\x00" + bytes(78)
    def r1ce_f(m, a, rec=rec, r1ce=r1ce):
        m.model.write(a[4], rec)
        return r1ce
    add(Scenario(name="h.read_id_record.%d" % i, function=0x502D8, args=(1, 2, 3, BUF + 0x600), ram=RAM, real=(0x64BE8,), budget=5000, init=[(BUF + 0x600, b"\xAA" * 64)], out=[(BUF + 0x600, 64)],
                 stubs={0x1CE6C: Stub(ret=r1ce_f, args=5)}, note="an id record fetched, its fields copied, a byte sum over 8 times the count of bytes checked"))

for i, (hay, nd) in enumerate([(b"hello world", b"o w"), (b"abc", b"abc"), (b"abc", b"abcd"), (b"abc", b""), (b"", b""), (b"aaa", b"aa"), (b"abcabc", b"ca"), (b"xyz", b"q"), (b"abcabc", b"c"), (b"abc", b"d")]):
    add(Scenario(name="h.find_substring.%d" % i, function=0x62F48, args=(BUF + 0x200, BUF + 0x300), ram=RAM, real=(0x675A0, 0x41FB8), budget=5000, init=[(BUF + 0x200, hay + b"\0"), (BUF + 0x300, nd + b"\0")],
                 note="the last start position from the two lengths, each position compared"))

for i, (v, word_v, a, rec0) in enumerate([(0, 0x2400, 0, 0), (0, 0x2400, 1, 5), (1, 0x2400, 3, 0), (3, 0x2400, 2, 5), (0, 0x0000, 0, 0), (0, 0x2000, 1, 0), (0, 0x0400, 1, 0), (0, 0x1400, 1, 0), (0, M64, 1, 0), (1, 0x2400 | 0x7777000, 0, 5)]):
    add(Scenario(name="h.probe_node_block.%d" % i, function=0x66978, args=(BUF + 0x200, a, 0x1111, 0x2222, 0x3333), ram=RAM, regs={"gp": GP}, budget=1000,
                 init=[(BUF + 0x200, b"\xCC" * 64)], out=[(BUF + 0x200, 64)], dev={0x9200000001800000 + (v << 33) + 0x400128: word_v},
                 stubs={0x6B5D0: Stub(ret=v, args=0), 0x43598: Stub(ret=lambda m, aa, rec0=rec0: (m.model.write(aa[1], dword(rec0)), 0)[1], args=5), 0x680CC: Stub(ret=0, args=2)},
                 note="the node's word tested for two bits, a callee filling the record, a message for bit 0 of the first argument"))

for i, (r62, n, idw) in enumerate(itertools.product([0, 1], [0, 1, 3, 0x7F, 0x80, 0x81], [0, 0xD000, 0xD100, 0xD001, 0x1234])):
    base = 0x9200000000000000 + ((n & 0x7F) << 33)
    add(Scenario(name="h.enable_node_ports.%d" % i, function=0x66A64, args=(n,), ret_bits=0, budget=1000, dev={base + 4: idw << 12 | 0x48},
                 stubs={0x62AE8: Stub(ret=r62, args=0), 0x62A60: Stub(ret=0, args=2)}, note="the id of the node's block compared with 0, 0xd000 and 0xd100, then two calls with 10 and 11"))
for i, v in enumerate([0, 1, 5]):
    add(Scenario(name="h.call_node_pair.%d" % i, function=0x677D8, args=(0x11, 0x22, 0x33), ret_bits=0, budget=1000, stubs={0x6B5D0: Stub(ret=v, args=0), 0x62984: Stub(ret=0, args=4)},
                 note="two calls with the node's block address at two offsets"))
for i, args in enumerate([(BUF + 0x300, 1, 2, 3, 4, 5, 6, 7), (0, 0, 0, 0, 0, 0, 0, 0), (BUF, M64, 0, M64, 0, M64, 0, M64)]):
    add(Scenario(name="h.print_formatted.%d" % i, function=0x680CC, args=args, ram=RAM, budget=1000,
                 stubs={0x5FEF0: Stub(ret=0, args=1), 0x29548: Stub(ret=0, args=4, view=lambda m, a: (a[0], a[1], a[2]) + tuple(m.model.read(a[3], 56)[k:k + 8].hex() for k in range(0, 56, 8))), 0x5FD98: Stub(ret=0, args=1)},
                 note="the arguments spilled, a lock taken, the formatter called with the output routine, the format and the spilled block, the lock released"))


# ---- package i: routines that make four or five calls

def args_view(m, a):
    """The arguments with a stack address shown as its offset from sp, so a frame address does not depend on where the stack sits."""
    sp = m.r(29)
    return tuple("sp+%d" % (x - sp) if STACK_TOP - STACK_SIZE <= x < STACK_TOP else x for x in a)


def stk(m, offs):
    sp = m.r(29)
    return tuple(int.from_bytes(m.model.read(sp + o, 4), "big") for o in offs)


def mix(seed, a, w):
    """A device read that depends on the seed and the address alone."""
    x = (seed * 0x9E3779B97F4A7C15 + a * 0xBF58476D1CE4E5B9) & M64
    x = ((x ^ (x >> 31)) * 0x94D049BB133111EB) & M64
    return (x ^ (x >> 29)) & ((1 << (8 * w)) - 1)


FMT_PTR = 0xC00000001FC80000     # a pointer the routines add a constant to: any address does, the callee is a stub
for i, (r, f1) in enumerate([(0, 0x1234), (5, 0), (M64, 0x77), (1, M64)]):
    def guard(m, a, r=r, f1=f1):
        m.model.write(a[1], dword(f1))
        return r
    add(Scenario(name="i.guarded_set_state.%d" % i, function=0x2C340, args=(OBJ,), ram=RAM, regs={"gp": GP}, budget=1000, init=[(GP - 31488, dword(FMT_PTR)), (OBJ + 272, b"\xAA" * 16)], out=[(OBJ + 272, 16)],
                 stubs={0x6B934: Stub(ret=guard, args=2, view=args_view), 0x680CC: Stub(ret=0, args=3, view=args_view), 0x6B99C: Stub(ret=0, args=1)},
                 note="the floating-point guard taken: 0x41 stored at +276 and 1 returned; refused: reported and 0 returned; the saved register handed back either way"))

for i, (node, mine) in enumerate([(3, 3), (3, 4), (0, 0), (0x7F, 1), (M64, 5)]):
    add(Scenario(name="i.call_with_node_block.%d" % i, function=0x2CFDC, args=(OBJ, node, 0x77 + i), budget=1000,
                 stubs={0x6B5D0: Stub(ret=mine, args=0), 0x3AD4: Stub(ret=0xABC000 + i, args=0), 0x503BC: Stub(ret=0, args=3, view=args_view),
                        0x4FD80: Stub(ret=0x99 + i, args=3, view=args_view)},
                 note="this node: the callee's block; another node: a 1,024-byte buffer filled by 0x503bc; then the third callee"))


def decode(rets, w):
    def f(m, a):
        n = m.state["n"] = m.state.get("n", 0) + 1
        for k in range(3):
            m.model.write(a[1 + k], word(w[k]))
        return rets[min(n - 1, len(rets) - 1)]
    return f


for i, (rets, y) in enumerate([([0], 5), ([-4 & M64, 0], 5), ([-4 & M64, -9 & M64], 5), ([7], 0), ([0], M64), ([-1 & M64, 3], 0x1234)]):
    add(Scenario(name="i.decode_code_pair.%d" % i, function=0x5E480, args=(0x1111 + i, y), budget=1000,
                 stubs={0x4E494: Stub(ret=decode(rets, (0x11 + i, 0x22, 0x33)), args=5, view=args_view), 0x4EC80: Stub(ret=0x61, args=1), 0x4E2C8: Stub(ret=0x55 + i, args=3)},
                 note="the first call's failure retried once with 0, its second failure returned; else the three words decoded through 0x4ec80 into 0x4e2c8"))

for i, (r, args) in enumerate([(1, (0x2000, 1, 2, 3, 4, 5, 6, 7)), (0, (0x2000, 1, 2, 3, 4, 5, 6, 7)), (M64, (BUF, 0x1234, 0, M64, 0, 0, 0, 5)), (0x100000000, (0, 0, 0, 0, 0, 0, 0, 0))]):
    add(Scenario(name="i.print_if_fp_flag.%d" % i, function=0x67D4C, args=args, ram=RAM, budget=1000,
                 stubs={0x3A70: Stub(ret=r, args=0), 0x5FEF0: Stub(ret=0, args=1),
                        0x29548: Stub(ret=0, args=4, view=lambda m, a: (a[0], a[1], a[2]) + tuple(m.model.read(a[3], 56)[k:k + 8].hex() for k in range(0, 56, 8))), 0x5FD98: Stub(ret=0, args=1)},
                 note="floating-point register 0 bit 16 tested; when set the arguments spilled and passed to the formatter between lock calls"))

for i, (node, w, r, f1) in enumerate([(0, 0x00000FC0, 0, 0x11), (5, 0x12345678, 0, 0), (0x7F, 0xFFFFFFFF, 0, M64), (3, 0x40, 1, 0x22), (9, 0x80, M64, 0x33)]):
    def guard(m, a, r=r, f1=f1):
        m.model.write(a[1], dword(f1))
        return r
    add(Scenario(name="i.read_node_nibble.%d" % i, function=0x4DFF8, args=(node,), budget=1000, regs={"gp": GP}, ram=RAM, dev={0x9200000000000000 + (node << 33) + 12: w},
                 stubs={0x6B934: Stub(ret=guard, args=2, view=args_view), 0x6B99C: Stub(ret=0, args=1), 0x67D4C: Stub(ret=0, args=3, view=args_view)},
                 note="the guard taken: bits 9:6 of the node's word at +12 reported and returned; refused: 0; the saved register handed back"))

STR1, STR2 = BUF + 0x4000, BUF + 0x4010
TXT_PTR = STR1 - 28864              # 0x46d20 reaches its two strings at +28864 and +28880 of one table pointer
for i, (r49, text, w48) in enumerate(itertools.product([0, 1, 2, M64], [b"xxFOOxx", b"BARyy", b"none"], [0, 0x200000, 0x100000])):
    def fill49(m, a, r49=r49, text=text):
        m.model.write(a[1], text + b"\0")
        return r49
    add(Scenario(name="i.check_record_text.%d" % i, function=0x46D20, args=(OBJ,), ram=RAM, regs={"gp": GP}, real=(0x62F48, 0x675A0, 0x41FB8), budget=5000,
                 init=[(GP - 29008, dword(TXT_PTR)), (STR1, b"FOO\0"), (STR2, b"BAR\0"), (OBJ + 48, word(w48)), (OBJ + 52, word(0xFFFFFFFF)), (OBJ + 56, word(0xAAAA5555))], out=[(OBJ + 48, 16)],
                 stubs={0x64198: Stub(ret=0, args=2, view=args_view), 0x49B84: Stub(ret=fill49, args=2, view=args_view)},
                 note="a 128-byte buffer cleared and filled; bit 21 of the first word copied to +56; for results 0 and 1 the buffer searched for two strings"))

for i, (r13, w184, r1e, w180) in enumerate(itertools.product([-3 & M64, 0, 7], [0xF1234567, 0x31234567, 0x01234567], [0, -5 & M64, 3], [0, 0x77])):
    add(Scenario(name="i.read_masked_record.%d" % i, function=0x13EB0, args=(OBJ,), ram=RAM, budget=1000, init=[(OBJ + 180, word(w180)), (OBJ + 184, word(w184))], out=[(OBJ + 176, 16)],
                 stubs={0x13D8C: Stub(ret=r13, args=2), 0x1ED30: Stub(ret=r1e, args=4), 0x1EDD0: Stub(ret=0x4242, args=1), 0x680CC: Stub(ret=0, args=2)},
                 note="the record read; a negative result returned, then end nibble 15 (-6); else the word's top four bits cleared, 0x1ed30 called, a negative result reported (-1)"))

DST = BUF + 0x300
DFLT = BUF + 0x400
for i, (r1, r2, r3, dst, dflt) in enumerate(itertools.product([0, -3 & M64], [0, -5 & M64], [0, -7 & M64, 4], [0, DST], [0, DFLT])):
    if (r1 or r2) and r3 != 0:
        continue                                    # a failed earlier step skips the later call: only its first result matters
    add(Scenario(name="i.read_named_field.%d" % i, function=0x18780, args=(OBJ, BUF + 0x500, dst, dflt), ram=RAM, real=(0x18514,), budget=2000,
                 init=[(DST, b"\xAA" * 64), (DFLT, b"d" * 60 + b"\0"), (BUF + 0x500, b"name\0")], out=[(DST, 64)],
                 stubs={0x186D8: Stub(ret=r1, args=2), 0x185FC: Stub(ret=r2, args=3), 0x18558: Stub(ret=r3, args=3)},
                 note="three reads in turn, a failure skipping the rest; a negative result copies up to 47 bytes of the default (or a zero byte) to the destination"))

LOCKREG = 0x9200000001790010
for i, (bit, timeout, seq, times) in enumerate([
        (0, 0, [0, 0, 0], []), (3, 100, [0, 0, 0], [7]), (63, 5, [1 << 63, 1 << 63, 0, 0, 0], [10, 11, 12]),
        (3, 100, [8, 8, 8, 8, 0, 0, 0], [10, 20, 30, 200, 300]), (3, 100, [8, 8, 8, 8, 8, 8], [10, 20, 30, 40, 50, 60, 70, 80, 90, 5000]),
        (0, 0, [1, 1, 0, 0, 0], [1, 2, 3]), (7, 20, [0, 0x80, 0, 0, 0], [5, 6]), (7, 20, [0, 0x80, 0, 0, 0x80, 0, 0, 0], [5, 6, 7, 8]),
        (1, 3, [2, 2, 2, 2], [4, 5, 6, 7, 8, 9, 11, M64]), (2, 0, [4 | 1, 0, 0, 0], [1]), (5, 50, [0x20, 0, 0x20, 0, 0, 0], [3, 9, 20]), (31, 10, [1 << 31, 0, 0, 0], [0xFFFFFFFFFFFFFFF0, 3])]):
    add(Scenario(name="i.take_bit_lock.%d" % i, function=0x33598, args=(bit, timeout), budget=3000, dev={LOCKREG: seq}, stubs={0x6B73C: Stub(ret=times or [0], args=0), 0x66F8: Stub(ret=0, args=0), 0x66DC: Stub(ret=0, args=0)},
                 note="a bit of a node register tested against a deadline from the microsecond time (none for 0), set between two calls, retried when another processor took it"))

OBJD = 0x9200000001A00000
add(Scenario(name="i.claim_busy_bit.low_bit", function=0xFA4C, args=(OBJD, 1, 0x77), budget=20000, dev={OBJD + 732: [1, 1, 0, 0x10, 1]}, stubs={0x6B79C: Stub(ret=0, args=1), 0x680CC: Stub(ret=0, args=2)},
             note="bit 0 alone does not count as busy or as set"))
for i, (k, rb) in enumerate(itertools.product([0, 1, 5, 120, 499, 500, 501, 600], [0, 2, 3, 1])):
    seq = [2] * k + [0, 0x10, rb]
    add(Scenario(name="i.claim_busy_bit.%d" % i, function=0xFA4C, args=(OBJD, i % 2, 0x1234), ram=RAM, budget=20000, dev={OBJD + 732: seq}, init=[],
                 stubs={0x6B79C: Stub(ret=0, args=1), 0x680CC: Stub(ret=0, args=2)},
                 note="bit 1 of the word at +732 polled every 50 microseconds, set, and read back; reported when it did not stick (and the report flag is set)"))


def chain(counts, r63e, r63d, r63b):
    def b24(m, a):
        n = m.state["n"] = m.state.get("n", 0) + 1
        m.model.write(a[3], word(counts[min(n - 1, len(counts) - 1)]))
        return r63b[min(n - 1, len(r63b) - 1)]
    return b24


V63E = lambda m, a: args_view(m, a) + stk(m, (4, 12, 20, 28, 36, 44, 52))
for fn, tag, argc in [(0x1CE6C, "a", 5), (0x1D504, "b", 4)]:
    for i, (r63e, r63d, counts, r63b) in enumerate([
            (0, 0, [64, 64, 0], [0]), (0, 0, [10, 0], [0]), (5, 0, [64, 0], [0]), (-2 & M64, 0, [64], [0]), (0, 9, [64], [0]), (0, 0, [64], [-107 & M64]), (0, 0, [64], [-5 & M64]),
            (3, 0, [200, 64, 1, 0], [0]), (0, 0, [0], [0]), (0, 0, [64, 64, 64, 0], [0, 0, 0, -107 & M64]), (0, 0, [64], [-108 & M64])]):
        a = (BUF + 0x10, 0x22, 0x33, BUF + 0x600, BUF + 0x700)[:argc] if tag == "a" else (BUF + 0x10, 0x22, 0x33, BUF + 0x600)
        add(Scenario(name="i.read_chained_blocks_%s.%d" % (tag, i), function=fn, args=a, ram=RAM, budget=5000, init=[(BUF + 0x600, b"\xEE" * 0x100)], out=[(BUF + 0x600, 0x100)],
                     stubs={0x64198: Stub(ret=0, args=2, view=args_view), 0x63E78: Stub(ret=r63e, args=8, view=V63E), 0x63D38: Stub(ret=r63d, args=5, view=args_view),
                                0x63B24: Stub(ret=chain(counts, r63e, r63d, r63b), args=7, view=args_view)},
                     note="a 64-byte block fetched, decoded and checked in turn until a short one; any failing step returns 1 (1 or 3 after the last, by its code)"))

PUT = 0x300000
for i, (st, w, mx, pad) in enumerate(itertools.product([b"hello", b"", b"a-longer-string-here"], [0, 3, 12, -12, -5, 1, -1], [0, 4, 100, -2], [0x20, 0x30])):
    add(Scenario(name="i.put_padded_string.%d" % i, function=0x64D8, args=(PTR, 0x77 + i, BUF + 0x200, w, mx, pad), ram=RAM, real=(0x675A0,), ret_bits=0, budget=5000, init=[(BUF + 0x200, st + b"\0")],
                 stubs={PUT: Stub(ret=0, args=2, name="put")}, note="the string (cut at the limit) written through the callback, padded on the left to a positive width or on the right to a negative one"))
for i, (w, mx) in enumerate([(0, 0), (40, 0), (-40, 7), (5, 3)]):
    add(Scenario(name="i.put_padded_string.default.%d" % i, function=0x64D8, args=(PTR, 0x77, 0, w, mx, 0x2E), ram=RAM, real=(0x675A0,), ret_bits=0, budget=5000, stubs={PUT: Stub(ret=0, args=2, name="put")},
                 note="a null string replaced by the PROM's own default text"))

CACHE_A = 0xFFFFFFFF80200000
for i, (a1, nbytes, size) in enumerate(itertools.product([0, 0x12345670, 0x12345FDF, 0x12345FBF, 0xFFFFFFFFFFFFF000], [0, 64, 128, 288, 640], [0x40, 0x100, 0x1000])):
    add(Scenario(name="i.init_dcache_range.%d" % i, function=0x30E8, args=(CACHE_A, a1, nbytes), ret_bits=0, real=(0x38A0,), budget=40000, stubs={0x2B34: Stub(ret=size, args=0)},
                 note="data cache tags (op 0x9) and data (op 0x1d) written for nbytes / 32 lines, in runs of at most size / 64 lines, a parity bit in each tag"))
for i, (a1, taglo, taghi) in enumerate([(0, 0, 0), (BUF + 0x300, 0x80000001, 0x12345678), (BUF + 0x300, 0x7FFFFFFF, 0xFFFFFFFF), (BUF + 0x300, 0x11, 0xF0000000)]):
    add(Scenario(name="i.read_dcache_tags.%d" % i, function=0x30E8, entry=0x3218, args=(CACHE_A, a1), ram=RAM, budget=2000, init=[(BUF + 0x300, b"\xAA" * 80)], out=[(BUF + 0x300, 80)],
                 cp0={(28, 0): [taglo + 4 * k for k in range(17)], (29, 0): [taghi]}, note="16 tag words read (op 0x18) into the buffer when it is not null, then the tag of the line (op 0x4) from TagHi and TagLo"))


def seeded_i(name, function, seeds, args, callees, init=None, pool=(), budget=5000, ret_bits=0, extra=None):
    """One scenario per seed: callee results, unwritten RAM and the 32-bit device reads come from the seed (a read picks one of `pool` for half the addresses)."""
    for seed in seeds:
        r = random.Random(seed * 7919 + function)
        stubs = {off: Stub([r.choice((0, 1, M64, 2, 5, r.getrandbits(32), r.getrandbits(64))) for _ in range(3)], 5, view=args_view) for off in callees}
        stubs.update(extra(r) if extra else {})

        def dev(m, ea, w, seed=seed):
            h = mix(seed, ea, 8)
            return pool[(h >> 8) % len(pool)] if w == 4 and h & 1 else mix(seed, ea, w)
        add(Scenario(name="%s.s%d" % (name, seed), function=function, args=args(r), ram=RAM, fill=seed | 1 << 40, init=init(r) if init else [], dev_default=dev, stubs=stubs, ret_bits=ret_bits, budget=budget,
                     out=[(BUF + 0x200, 0x80), (BUF + 0x300, 0x80)], note="seeded: callee results, unwritten RAM and device words drawn from the seed"))


IDS = [0x000310A9, 0x100A10A9, 0, 0x30, 0x4F, 0x10, 0x5555AAAA]


def key64(r):
    return (r.getrandbits(64) & ~3) | 0x9000000000000000


seeded_i("i.probe_device_slot", 0x2C39C, range(60),
         lambda r: (key64(r), r.choice((0, 1, 7, 0x12345)), r.choice((0, 3, 0xFF)), BUF + 0x200, r.choice((0, BUF + 0x300)), r.getrandbits(32), r.getrandbits(32)),
         (0x46DCC, 0x47A50, 0x2C16C), init=lambda r: [(BUF + 0x200, dword(r.choice((0, 5)))), (BUF + 0x300, dword(r.choice((0, 7))))], pool=IDS,
         extra=lambda r: {0x47B04: Stub([r.getrandbits(64) | 1 << 63 for _ in range(3)], 5, view=args_view)})
def ordered(vals):
    def read(m, ea, w):
        n = m.state["n"] = m.state.get("n", 0) + 1
        return vals[min(n - 1, len(vals) - 1)]
    return read


def key47(t2, b):
    return (0x92 << 56) | (t2 << 32) | (b << 37) | 0x12345678


for i, (v47, vals) in enumerate([(key47(0, 0), [0x100A10A9, 0x5A, 0, 0x123F]), (key47(3, 1), [0x100A10A9, 79, 1, 0x1235]), (key47(2, 0), [0x100A10A9, 78, 0, 0x123F]), (key47(3, 0), [0x100A10A9, 80, 0x10, 0]),
                                 (key47(5, 1), [0x100A10A9, 0x5A, 0x20, 0]), (key47(1, 0), [0x000310A9, 0x5A, 0, 0])]):
    add(Scenario(name="i.probe_device_slot.id_b.%d" % i, function=0x2C39C, args=(0x9000000000001230, 1, 2, BUF + 0x200, 0, 0x55, 0x66), ram=RAM, ret_bits=0, budget=5000, init=[(BUF + 0x200, dword(0))], out=[(BUF + 0x200, 0x80)],
                 dev_default=ordered(vals), stubs={0x46DCC: Stub(ret=0, args=5, view=args_view), 0x47B04: Stub(ret=v47, args=5, view=args_view), 0x47A50: Stub(ret=1, args=5, view=args_view), 0x2C16C: Stub(ret=7, args=5, view=args_view)},
                 note="the second id with a byte of +8 at 79 or more and no bits 5:4 in the owner's word: those bits cleared; the address's field difference of 1 to 4"))

seeded_i("i.configure_device", 0x46DCC, range(40), lambda r: (key64(r), r.choice((0, 1, 9)), r.choice((0, 2)), r.getrandbits(32)), (0x4662C, 0x46D20, 0x2C0FC), pool=IDS[:3] + [0, 0, 5],
         extra=lambda r: {0x47B04: Stub([r.getrandbits(64) | 1 << 63 for _ in range(3)], 5, view=args_view)})

for i, (t2, b, idw) in enumerate(itertools.product([0, 1, 2, 3], [0, 1], [0x000310A9, 0x100A10A9])):
    add(Scenario(name="i.configure_device.id.%d" % i, function=0x46DCC, args=(0x9000000000001230, 1, 2, 3), ram=RAM, ret_bits=0, budget=3000, dev_default=ordered([0, idw]),
                 stubs={0x47B04: Stub(ret=key47(t2, b), args=5, view=args_view), 0x4662C: Stub(ret=0, args=6, view=args_view), 0x46D20: Stub(ret=0, args=1), 0x2C0FC: Stub(ret=0, args=2, view=args_view)},
                 note="the address's field difference of 0 to 3 and no bits 4:3, then the id word choosing between two ways to finish"))

MAGIC = 0x504C4F49
SRCH = bytes((k * 7 + 3) & 0xFF for k in range(152))
for i, (r1, r2, m1, m2, a24, b24) in enumerate([(0, 0, MAGIC, MAGIC, 3, 9), (0, 0, MAGIC, MAGIC, 9, 3), (0, 0, MAGIC, MAGIC, 5, 5), (0, 0, MAGIC, 0x4321, 3, 9), (0, 0, 0x1234, MAGIC, 9, 3),
                                                  (0, 0, 0x1234, 0x4321, 3, 9), (-4 & M64, 0, MAGIC, MAGIC, 3, 9), (0, -9 & M64, MAGIC, MAGIC, 3, 9)]):
    def blk(m, a, r1=r1, r2=r2, m1=m1, m2=m2, a24=a24, b24=b24):
        n = m.state["n"] = m.state.get("n", 0) + 1
        m.model.write(a[2] + 16, word(m1 if n == 1 else m2))
        m.model.write(a[2] + 24, word(a24 if n == 1 else b24))
        return (r1, r2)[n - 1]
    add(Scenario(name="i.load_header_record.%d" % i, function=0x1364C, args=(OBJ, BUF + 0x600, 0x22, 0x33), ram=RAM, real=(0x64BE8, 0x13280), budget=3000, init=[(BUF + 0x600, SRCH), (OBJ + 164, word(0x444)), (OBJ + 160, word(0x555))],
                 out=[(OBJ, 0x100)], stubs={0x1320C: Stub(ret=blk, args=3, view=args_view), 0x131D4: Stub(ret=0, args=1)},
                 note="152 bytes copied in, two blocks read; either magic word 0x504c4f49 accepted (the first needing the second's counter above its own), else -2; a failed read returned"))

for i, (b0, num, fields) in enumerate([(0x11, b"\x01\x02\x03", [b"ab", b"", b"cdef", b"g"]), (0xFF, b"\xFF\xFF\xFF", [b"x" * 63, b"y" * 63, b"z" * 63, b"w" * 63]), (0, b"\0\0\0", [b"", b"", b"", b""]),
                                       (0x7F, b"\x00\x01\x00", [b"abc", b"d", b"", b"efghij"])]):
    data = bytes([b0]) + num + b"".join(bytes([0xC0 | len(f)]) + f for f in fields)
    add(Scenario(name="i.copy_four_fields.%d" % i, function=0x1CD7C, args=(OBJ, BUF + 0x200), ram=RAM, real=(0x1C9B4, 0x64BE8), ret_bits=0, budget=5000,
                 init=[(OBJ, dword(BUF + 0x500)), (BUF + 0x500, data), (BUF + 0x200, b"\xAA" * 0x80)], out=[(BUF + 0x200, 0x80), (OBJ, 8)],
                 note="a byte and a 24-bit number, then four length-prefixed fields (length in the low six bits) copied through the byte copy, the pointer advanced past them"))

for i, (r3336, r18780, dflt, dst, opts) in enumerate(itertools.product([-3 & M64, 0], [0, -5 & M64], [0, BUF + 0x400], [0, BUF + 0x300], [0, 4, 1])):
    add(Scenario(name="i.read_field_or_default.%d" % i, function=0x697EC, args=(0x1234, BUF + 0x500, dst, dflt, opts), ram=RAM, real=(0x675C8,), regs={"gp": GP}, budget=3000,
                 init=[(BUF + 0x300, b"\xAA" * 32), (BUF + 0x400, b"default\0"), (BUF + 0x500, b"name\0")], out=[(BUF + 0x300, 32)],
                 stubs={0x3336C: Stub(ret=r3336, args=3, view=args_view), 0x18780: Stub(ret=r18780, args=4, view=args_view), 0x33190: Stub(ret=0x31, args=1),
                        0x680CC: Stub(ret=0, args=3)},
                 note="a record opened and a field read; on failure (unless a default is given) reported when bit 2 of the options is set, and the default or an empty string stored"))

for i, v in enumerate([0, 0x3F, 0x40, 0x7FF, 0x800, 0x1000, 0x1840, 0xF7FF, 0xFFFF, 0x12345, 0x7000, 0x5C0, 0x0840, 0xA0A0, 0x8800, 0xBEEF]):
    for mode in (0, 1, 2, 3):
        add(Scenario(name="i.format_port_id.%d.%d" % (i, mode), function=0x62D90, args=(BUF + 0x400, v, mode), ram=RAM, real=(0x675C8, 0x675A0), ret_bits=0, budget=3000, init=[(BUF + 0x400, b"\xAA" * 64)], out=[(BUF + 0x400, 64)],
                     stubs={0x6244: Stub(ret=0, args=3)}, note="mode 1: four characters from the bits of the value (one through a table in the PROM's data) and the number; mode 2: after two strings; then the number printer"))

D4C = 0x9200000000800000
W4 = [0xCD102048, 0xCD112048, 0xCD102046, 0xC0022000, 0xC0021000, 0x00001000, 0xDEAD0000, 0xCD112042, 0x2C002000, 0x1C002000, 0x10001000]
for i, (cls, w4, extra) in enumerate(itertools.product([61, 35, 7], W4, [0, 1 << 28 | 1 << 32])):
    n, nib = [1, 0x12, 0x7F][i % 3], [0x5, 0x1AB][i // 3 % 2]
    dev_a = D4C + (n << 33) + extra
    add(Scenario(name="i.init_device_node.%d" % i, function=0x4C830, args=(dev_a,), ram=RAM, ret_bits=0, budget=3000,
                 dev={dev_a + 4: w4, dev_a + 12: 0x1234 * n, dev_a + 36: [0xABCDEF05, 0x00001204][i // 6 % 2], dev_a + 76: 0x5A5A5BFF, dev_a + 196: 0xF0F0F0F0},
                 stubs={0x4ECF8: Stub(ret=cls, args=2), 0x40E0: Stub(ret=0, args=1), 0x41F38: Stub(ret=0, args=1), 0x53208: Stub(ret=nib, args=1), 0x680CC: Stub(ret=0, args=2)},
                 note="the node's word at +36 given the low nibble of the address, bits 27:24 cleared and restored unless the class is 61 or 35, the bus words loaded by the node's id (0xd102, 0xd112 at 36) or an error and a default"))

SRC_E = BUF + 0x800
FRAMES = [(b"hello", 5, 0x01), (b"\x7e\x7d\x00\x01", 4, 0x41), (b"", 0, 0x10), (b"", 0, 0x19), (b"", 0, 0x2a), (bytes(range(1, 201)), 200, 0x02), (bytes(range(1, 128)), 127, 0x03), (bytes(range(1, 129)), 128, 0x04), (b"M", 1, 0x01), (b"\xdb", 1, 0x01), (b"\xe8", 1, 0x01),
          (b"c\xaa", 2, 0x01), (b"\x7d", 1, 0x7e), (b"\x7e" * 4, 4, 0x7d)]
for i, ((data, n, tag), r8, wait, step) in enumerate(itertools.product(FRAMES, [15, 0], [0, 1], [0, 100])):
    if wait and not step:
        continue

    def poll(m, a, step=step):
        idx = int.from_bytes(m.model.read(a[0] + 16, 4), "big")
        m.model.write(a[0] + 16, word(idx + step))
        return 0
    add(Scenario(name="i.send_frame.%d" % i, function=0xEC04, args=(OBJ, SRC_E, n, tag, wait), ram=RAM, real=(0xD700,), budget=60000, init=[(SRC_E, data + b"\0"), (OBJ + 8, dword(r8)), (OBJ + 51, b"\xAA" * 0x200)],
                 out=[(OBJ, 0x200)], stubs={0xD160: Stub(ret=poll, args=1), 0x5FEF0: Stub(ret=0, args=1), 0x5FD98: Stub(ret=0, args=1)},
                 note="a frame built at +51: flag 0x7e, tag, up to 127 bytes with 0x7e and 0x7d escaped, the 16-bit check (low byte first, escaped too), flag; polled until the index passes the limit"))

P0, P1, P2, P3 = BUF + 0x300, BUF + 0x320, BUF + 0x340, BUF + 0x360


def tyw(t):
    return 0xDEAD00000000 | t


def W():
    return b"\x00\x11\x22\x33\x44"


def S(s):
    return b"\x01" + s + b"\0"


def B(d):
    return bytes([0x80 | len(d)]) + d


UNPACK = [
    (b"\0\0\0\0\x00", 0, ()), (b"\0\0\0\0\x01" + W(), 2, (0, P0)), (b"\0\0\0\0\x01" + S(b"abc"), 2, (1, P0)), (b"\0\0\0\0\x01" + B(b"xyz12"), 3, (0x80, P0, P1)),
    (b"\0\0\0\0\x02" + W() + B(b"12345678"), 5, (0, P0, 0xFF, P1, P2)), (b"\0\0\0\0\x02" + S(b"hello") + B(b"ab"), 5, (1, P0, 0x80, P1, P2)), (b"\0\0\0\0\x02" + W() + S(b"x"), 4, (0, P0, 1, P1)),
    (b"\0\0\0\0\x03" + W() + W() + W(), 6, (0, P0, 0, P1, 0, P2)), (b"\0\0\0\0\x02" + B(b"abc") + B(b"defgh"), 6, (0x80, P0, P1, 0x80, P2, P3)), (b"\0\0\0\0\x02" + S(b"") + S(b"zz"), 4, (1, P0, 1, P1)),
    (b"\0\0\0\0\x03" + S(b"q") + W() + S(b"rs"), 6, (1, P0, 0, P1, 1, P2)), (b"\0\0\1\0\x01" + W(), 2, (0, P0)), (b"\0\0\0\0\x01" + W(), 2, (2, P0)), (b"\0\0\0\0\x01\x05\x11\x22\x33\x44", 2, (0, P0)),
    (b"\0\0\0\0\x01\x00\x11\x22\x33\x44", 2, (1, P0)), (b"\0\0\0\0\x01" + S(b"abc"), 2, (0, P0)), (b"\0\0\0\0\x02" + W(), 2, (0, P0)), (b"\0\0\0\0\x01" + W(), 1, (0, P0)), (b"\0\0\0\0\x03", 0, ()),
    (b"\0\0\0\0\x00", M64, ()), (b"\0\0\0\0\x01" + W(), 3, (0, P0, 0x7, P1)), (b"\0\0\0\0\x01" + B(b"abc"), 3, (0x40, P0, P1)), (b"\0\0\0\0\x01" + B(b""), 3, (0x80, P0, P1)),
    (b"\0\0\0\0\x02" + B(b"a") + W(), 4, (0x80, P0, P1, 0, P2)),
]
for i, (src, n, slots) in enumerate(UNPACK):
    sl = [tyw(x) if k % 1 == 0 and x < 0x1000 else x for k, x in enumerate(slots)]
    add(Scenario(name="i.unpack_items.%d" % i, function=0x63B24, args=(BUF + 0x200, n) + tuple(sl) + (0,) * (6 - len(sl)), ram=RAM, real=(0x64BE8, 0x675C8, 0x675A0), budget=8000,
                 init=[(BUF + 0x200, src + b"\0" * 8)] + [(p, b"\xAA" * 32) for p in (P0, P1, P2, P3)], out=[(BUF + 0x300, 0x80)],
                 note="four zero bytes, a count, then items: a word (type 0), a string (1) or a length-prefixed block (bit 7), stored through the pointers that follow; -1 when a tag, the count or the slot count does not match"))


# ---- package j: the smallest routines that make six or more calls. SGI's bytes, so a scenario shows that the stock run
# reaches the code; each routine gets the seeds that reached most of it.

REAL_GP = 0xC00000001FD6F740   # the PROM's own global pointer: its tables below it are the image's
JPOOL = (0, 0, 1, 2, 3, 4, 8, 0x10, 0x40, 0x7F, 0xFF, 0x1000, M64, M64 - 1, 0x80000000, 0xFFFFFFFF, BUF, BUF + 0x40, BUF + 0x200, BUF + 0x400, OBJ, GP, PTR)
JRES = (0, 0, 0, 1, 2, 3, 4, M64, -2 & M64, -3 & M64, -5 & M64, -6 & M64, -11 & M64, -100 & M64, 0x7F)


def j_scenario(function, seed, callees, entry=0, budget=300000, args=None, init=None, dev=None, over=None, name="", nres=4, stops=(), gp=GP):
    """Arguments, callee results, unwritten RAM and device words come from the seed, so the scenario reproduces from its name;
    `args`, `init` (functions of the generator), `dev` and `over` (callee results) pin what a path needs."""
    r = random.Random(seed * 7919 + function)
    a = args(r) if args else tuple(r.choice(JPOOL) for _ in range(8))
    stubs = {off: Stub([r.choice(JRES + (r.getrandbits(32), r.getrandbits(64))) for _ in range(nres)], 8, view=args_view) for off in callees}
    stubs.update({off: Stub(v, 8, view=args_view) for off, v in (over or {}).items()})
    stubs.update({off: Stub(0, 8, stop=True) for off in stops})
    return Scenario(name=name or "j.%05x.s%d%s%s%s" % (function, seed, ".%x" % entry if entry else "", ".n%d" % nres if nres != 4 else "", ".g" if gp != GP else ""), function=function, args=a, ram=RAM, fill=seed | 1 << 40, dev=dev or {}, dev_default=lambda m, ea, w: mix(seed, ea, w),
                    regs={"gp": gp}, init=init(r) if init else [], stubs=stubs, ret_bits=64, budget=budget, entry=entry, out=[(BUF + 0x200, 0x80), (BUF + 0x300, 0x80)],
                    note="seeded: arguments, callee results, unwritten RAM and device words drawn from the seed")


def seeded_j(function, seeds, callees, **kw):
    for s in seeds:
        add(j_scenario(function, s, callees, **kw))


seeded_j(0x668B0, (8,), (0x3A80, 0x66D3C, 0x2C7A4, 0x2C768, 0x2C648))
seeded_j(0x57554, (73, 0, 7), (0x3AD4, 0x6B5D0, 0x68F48, 0x5E480, 0x57834, 0x680CC, 0x53DF0))
seeded_j(0x634C0, (1, 18), (0x6B934, 0x680CC, 0x6B99C, 0x58948))
seeded_j(0x4EBA4, (5, 0, 23), (0x3AD4, 0x6B5D0, 0x68F48, 0x4E0AC, 0x57834, 0x680CC, 0x4E1B0))
seeded_j(0x57620, (63, 23, 0, 48), (0x6B5D0, 0x68F48, 0x68724, 0x3AD4, 0x57834, 0x680CC, 0x4E6CC, 0x4E2C8))
seeded_j(0x17354, (0, 5), (0x6B934, 0x680CC, 0x172B4, 0x1728C, 0x6B99C, 0x2C1EC))
seeded_j(0x62CA4, (4, 1, 7, 0, 42), (0x64198, 0x640F4, 0x63E78, 0x63D38, 0x63E18, 0x63B24))
seeded_j(0x689EC, (21, 1, 0, 2, 92), (0x64198, 0x640F4, 0x63E78, 0x63D38, 0x63E18, 0x63B24))
seeded_j(0x67C38, (7,), (0x68FE0, 0x68F64, 0x3A20, 0x3A14))
seeded_j(0x0EE08, (14, 8, 1, 0, 20), (0x64198, 0x640F4, 0x63E78, 0x63D38, 0x63E18, 0x63B24))
seeded_j(0x633C4, (5, 0), (0x6B934, 0x680CC, 0x6B99C, 0x58948))
seeded_j(0x4E0AC, (10, 5, 9, 0, 25), (0x64198, 0x640F4, 0x63E78, 0x63D38, 0x63E18, 0x63B24))
seeded_j(0x632C0, (116, 0), (0x6B934, 0x680CC, 0x6B99C, 0x58948))
seeded_j(0x63008, (2, 4, 17, 0), (0x64198, 0x640F4, 0x63E78, 0x63D38, 0x63E18, 0x63B24))
seeded_j(0x63598, (6, 0), (0x6B934, 0x680CC, 0x6B99C, 0x58948, 0xB4F4, 0xB4D8))
seeded_j(0x68E30, (21, 0, 4, 1), (0x64198, 0x640F4, 0x63E78, 0x63D38, 0x63E18, 0x63B24))
seeded_j(0x2C648, (0,), (0x66D3C, 0x6B73C, 0x40E0))
seeded_j(0x13D8C, (61, 4, 0), (0x12E70, 0x1EDD0, 0x680CC, 0x3C7A4, 0x3D28C, 0x65108, 0x6B5D0))
seeded_j(0x14368, (50, 23, 87, 6, 0), (0x186D8, 0x185FC, 0x13F60, 0x13EB0, 0x142D8, 0x14108))
seeded_j(0x43044, (112,), (0x53208, 0x43004, 0x4BDEC, 0x4BDD4, 0x4EA30, 0x43194, 0x4C440))
seeded_j(0x636B0, (110, 1, 48, 22), (0x6B934, 0x680CC, 0x6B99C, 0x58948))
seeded_j(0x42020, (142, 73, 3, 0), (0x64198, 0x1DA84, 0x2CFDC, 0x42D98, 0x1D654, 0x503D8))
seeded_j(0x4ECF8, (3, 37, 18, 4), (0x3AD4, 0x6B5D0, 0x68F48, 0x4E494, 0x57834, 0x680CC, 0x4E6CC))
seeded_j(0x63114, (8, 0, 46, 57, 160), (0x6B934, 0x680CC, 0x6B99C, 0x58948))
seeded_j(0x63810, (117, 0, 128, 74), (0x6B934, 0x680CC, 0x6B99C, 0x58948))
seeded_j(0x4E8AC, (8, 1, 5), (0x4DCD8, 0x4DC98, 0x4DC44, 0x4EB50, 0x4EAFC, 0x4EABC, 0x4DC10, 0x4DBEC, 0x58218, 0x680CC))
seeded_j(0x64F90, (28, 2), (0x33598, 0x3336C, 0x667F0, 0x14368, 0x5FD98, 0x33128, 0x33190, 0x680CC))
seeded_j(0x679B8, (0,), (0x63980, 0x6B5D0, 0x63810, 0x636B0, 0x63598, 0x634C0, 0x633C4, 0x632C0, 0x63114))
seeded_j(0x0D228, (102, 52), (0x64BE8, 0xF2E8, 0xEC04, 0x3AD4, 0xD3B4))
seeded_j(0x132F0, (0,), (0x134B8, 0x132D0))
seeded_j(0x13F60, (16, 114, 0), (0x675A0, 0x18514, 0x1EDD0, 0x680CC))
seeded_j(0x47D44, (6, 0, 1, 30), (0x2C340, 0x47B04, 0x6B934, 0x6B99C, 0x40E0, 0x2C1EC))
seeded_j(0x43598, (22, 0), (0x57620, 0x64198, 0x6B934, 0x680CC, 0x6B99C, 0x64BE8, 0x43044, 0x43194))
seeded_j(0x62AE8, (76, 0, 1), (0x3AD4, 0x57620, 0x4E494, 0x67D4C, 0x57834, 0x4E6CC))
seeded_j(0x65F14, (46, 0, 12, 4, 7, 114), (0x6B5D0, 0x697EC, 0x683B8, 0x3AD4, 0x503BC, 0x64198, 0x640F4, 0x63E78, 0x63D38, 0x63E18, 0x63B24, 0x675A0, 0x42E30))

# The paths no seed reached: the second routine of 0x13d8c, the bits of 0x636b0's word that are all clear, 0x43044's port ids and 0x42020's modes.
for i, flags in enumerate((0, 4, 0x14, 3)):
    add(j_scenario(0x13D8C, i, (0x3C7A4, 0x3D28C, 0x65108, 0x6B5D0), entry=0x13E48, args=lambda r, f=flags: (BUF + 0x40, f), name="j.13d8c.second.%d" % i))
add(j_scenario(0x636B0, 1, (0x6B934, 0x680CC, 0x6B99C, 0x58948), args=lambda r: (0x9200000000000000, BUF + 0x200), over={0x6B934: 0},
               dev={0x9200000000000000 + 0x7C0010: 0x0000000000001234, 0x9200000000000000 + 0x7E0010: 0x00C0AA5500000000}, name="j.636b0.clear_bits"))
for i, rsp in enumerate(((0xC002000, 0xD002000, 0xD102000, 0x12345000), (M64, 0xC002FFF, 0xD003000, 0xC102000))):
    add(j_scenario(0x43044, i, (0x53208, 0x43004, 0x4BDEC, 0x4BDD4, 0x4EA30, 0x43194, 0x4C440), args=lambda r: (0x9200000000000000 | 5 << 33, 0x11, 0x22, 0x33, 1),
                   over={0x4BDEC: (0, 1, 2, 3, -1 & M64), 0x4BDD4: 0, 0x4EA30: rsp}, name="j.43044.ids.%d" % i))
for i, (mode, a) in enumerate(itertools.product((0x110, 0x410, 0x810, 0x100, 0x400, 0x800, 0x120, 0x1000), (0, 1, 2))):
    add(j_scenario(0x42020, i, (0x64198, 0x1DA84, 0x2CFDC, 0x42D98, 0x1D654, 0x503D8), args=lambda r, m=mode, a=a: (BUF + 0x100, 0x77, m, a, BUF + 0x300),
                   over={0x1DA84: (0, 5), 0x2CFDC: (0, 7), 0x42D98: (0, 9), 0x1D654: (i % 2, 0), 0x503D8: (i % 2, 1)}, name="j.42020.mode.%d" % i))
for i, (code, r) in enumerate(itertools.product((0, 1, 0xC001, 0xC002, 0xC003, 0xC004, 0xC102, 0xC103, 0xD000, 0xD001, 0xD002, 0xD003, 0xD100, 0xD101, 0xE000), (1, -1 & M64))):
    add(j_scenario(0x4E8AC, i, (0x4DCD8, 0x4DC98, 0x4DC44, 0x4EB50, 0x4EAFC, 0x4EABC, 0x4DC10, 0x4DBEC, 0x58218, 0x680CC), args=lambda q, c=code: (0x9200000000000000 | 3 << 33, c << 12),
                   over={0x4DCD8: r}, name="j.4e8ac.type.%d" % i))
for i, w in enumerate([0x1000 | n << 8 | 0x5A0000 for n in range(16)] + [0x0F00, 0]):
    add(j_scenario(0x63114, i, (0x6B934, 0x680CC, 0x6B99C, 0x58948), args=lambda q: (0x9200000000000000, BUF + 0x200), over={0x6B934: 0},
                   dev={0x9200000000700090: w, **{0x9200000000700000 + 32 + 8 * k: 0x1111 * (k + 1) for k in range(14)}}, name="j.63114.sel.%d" % i))
add(j_scenario(0x679B8, 1, (0x63980, 0x6B5D0, 0x63810, 0x636B0, 0x63598, 0x634C0, 0x633C4, 0x632C0, 0x63114), dev={0x9200000001680100: 0x100F0000000000}, name="j.679b8.read_second"))


def hw(v):
    return (v & 0xFFFF).to_bytes(2, "big")


for i, (head, tail, sent) in enumerate([(5, 2, 0), (2, 5, 0), (0, 0, 0), (127, 0, 0), (3, 126, 0), (9, 4, 1), (4, 120, 1), (6, 1, 2), (5, 2, 3)]):
    send = {0: lambda m, a: a[2], 1: lambda m, a: -1 & M64, 2: lambda m, a: max(1, a[2] // 2), 3: lambda m, a: -3 & M64}[sent]
    add(j_scenario(0xD228, i, (0x64BE8, 0xF2E8, 0xEC04, 0x3AD4, 0xD3B4), args=lambda r: (OBJ,), over={0xEC04: send, 0xF2E8: 5},
                   init=lambda r, h=head, t=tail: [(OBJ + 1452, word(h)), (OBJ + 1456, word(t))], name="j.0d228.ring.%d" % i))
add(j_scenario(0xD228, 0, (0x3AD4, 0xD3B4), entry=0xD384, args=lambda r: (0x77,), name="j.0d228.second"))

VQ = BUF + 0x400


def query_init(n, m, k, bad=None, w80=1):
    def init(r):
        f = {32: 0x51, 34: 0x52, 36: 0x59, 38: 2, 40: 0, 78: k, 80: w80, 84: m, 88: n}
        if bad:
            f[bad[0]] = bad[1]
        out = [(OBJ, dword(VQ))] + [(VQ + o, hw(v)) for o, v in f.items()]
        return out + [(VQ + 90 + 2 * j, hw(r.getrandbits(12))) for j in range(24)]
    return init


for i, (n, m, k, bad, w80) in enumerate([(0, 0, 3, None, 1), (1, 3, 5, None, 1), (2, 1, 0, None, 3), (4, 0, 7, None, 1), (5, 1, 2, None, 1), (3, 2, 4, None, 1), (1, 1, 1, (32, 0x50), 1), (1, 1, 1, (34, 0x53), 1),
                                         (1, 1, 1, (36, 0x58), 1), (1, 1, 1, (38, 3), 1), (1, 1, 1, (40, 1), 1), (1, 1, 1, None, 0), (1, 1, 1, None, 2)]):
    add(j_scenario(0x132F0, i, (0x134B8, 0x132D0), args=lambda r: (OBJ,), init=query_init(n, m, k, bad, w80), name="j.132f0.record.%d" % i))

NAME_P, DFLT_P = BUF + 0x500, BUF + 0x540
for i, (ln, flag, res) in enumerate(itertools.product([(3, 4), (15, 4), (3, 48), (14, 47)], [0, 1], [0, -3 & M64, -7 & M64])):
    add(j_scenario(0x13F60, i, (0x675A0, 0x18514, 0x1ED30, 0xCCD0, 0x1EDD0, 0x680CC), args=lambda r, f=flag: (OBJ, NAME_P, DFLT_P, 5, f),
                   over={0x675A0: ln, 0x1ED30: (res,), 0xCCD0: (res,)}, name="j.13f60.write.%d" % i))


# 0x47d44 past its type test, 0x43598 with each id word, 0x62ae8 with a word the callee gives.
for i, (e, w372, w260, wait) in enumerate(itertools.product((0xD002048, 0xD002040, 0x5), (0, 0x800), (0, 0x800), (0, 1))):
    add(j_scenario(0x47D44, i, (0x2C340, 0x47B04, 0x6B934, 0x6B99C, 0x40E0, 0x2C1EC), args=lambda r, w=wait: (OBJ, 1, 2, 3, BUF + 0x600, w), over={0x2C340: 1, 0x6B934: 0},
                   init=lambda r, e=e, a=w372, b=w260: [(OBJ + 4, word(e)), (OBJ + 372, word(a)), (OBJ + 260, word(b))], name="j.47d44.type.%d" % i))
for i, (code, guard, a3, a2) in enumerate(itertools.product((0xC002000, 0xD002000, 0, 0xD000000, 0xD100000, 0x1234000), (0, 1), (0, 5), (0, 5))):
    n = 3
    add(j_scenario(0x43598, i, (0x57620, 0x64198, 0x6B934, 0x6B99C, 0x680CC, 0x43194, 0x43044, 0x64BE8), args=lambda r, a3=a3, a2=a2: (n << 33, BUF + 0x700, a2, a3, 0x99),
                   over={0x6B934: guard}, dev={0x9200000000000000 + (n << 33) + 4: code}, name="j.43598.id.%d" % i))


def fills(w):
    def f(m, a):
        m.model.write(a[3], word(w))
        return 0
    return f


for i, (w2, local) in enumerate(itertools.product((0x55, 0, 0x1FF), (3, 5))):
    add(j_scenario(0x62AE8, i, (0x3AD4, 0x57620, 0x6B5D0, 0x68F48, 0x4E494, 0x67D4C, 0x57834, 0x4E6CC), args=lambda r: (3,), over={0x6B5D0: local, 0x4E494: fills(w2)},
                   dev={0x9200000001C00000 + (3 << 33) + 296: 0x2000, 0x9000000034000000 + (3 << 33): 0}, name="j.62ae8.word.%d" % i))


# ---- package k: the last routines of slice 2, SGI's bytes, with seeds as for package j. `entry` starts at a routine inside the function,
# `nres` is how many results each callee stub gives before repeating, `stops` are callees that never return, `gp=REAL_GP` reads the PROM's tables.

seeded_j(0x00400, (2, 0), (330804, 5504, 6692, 4740, 4700, 4648, 23636, 439808, 11092, 12016, 10444, 10588, 10660, 11568, 12160, 12284, 12520, 432348), stops=(432348,), budget=400000)
seeded_j(0x01A24, (0, 6), (4740, 23636, 4980, 12420, 22024, 330804, 21392, 22372, 21508))
seeded_j(0x0C434, (772, 46), (426188, 440628, 287432, 287384, 287336, 431740, 440732, 285740, 49900, 410200, 49844, 49872, 440220, 49284, 48912, 48596), entry=0xC540, nres=10)
seeded_j(0x0C434, (10, 119, 4, 0, 22), (426188, 440628, 287432, 287384, 287336, 431740, 440732, 285740, 49900, 410200, 49844, 49872, 440220, 49284, 48912, 48596), entry=0xC540)
seeded_j(0x0C434, (83,), (426188, 440628, 287432, 287384, 287336, 431740, 440732, 285740, 49900, 410200, 49844, 49872, 440220, 49284, 48912, 48596), entry=0xC540, nres=24)
seeded_j(0x0C434, (67,), (426188, 440628, 287432, 287384, 287336, 431740, 440732, 285740, 49900, 410200, 49844, 49872, 440220, 49284, 48912, 48596), entry=0xCC88)
seeded_j(0x0C434, (0,), (426188, 440628, 287432, 287384, 287336, 431740, 440732, 285740, 49900, 410200, 49844, 49872, 440220, 49284, 48912, 48596), entry=0xCC7C)
seeded_j(0x0CCA0, (7, 26, 4), (75656, 91708, 440124, 91044, 61180, 439628), entry=0xCD80)
seeded_j(0x0CCA0, (6, 4), (75656, 91708, 440124, 91044, 61180, 439628), entry=0xCED4)
seeded_j(0x0CCA0, (57, 4, 13, 0), (75656, 91708, 440124, 91044, 61180, 439628), entry=0xCCEC)
seeded_j(0x0CCA0, (0, 4, 20), (75656, 91708, 440124, 91044, 61180, 439628), entry=0xCE68)
seeded_j(0x0CCA0, (0,), (75656, 91708, 440124, 91044, 61180, 439628), entry=0xCCD0)
seeded_j(0x0D3B4, (118,), (62184, 423412, 53800), nres=10)
seeded_j(0x0D3B4, (36, 1, 61), (62184, 423412, 53800))
seeded_j(0x0DED0, (1122, 1045, 971), (55224, 55112, 55040, 392944, 392600, 440124), nres=10, budget=100000)
seeded_j(0x0DED0, (0, 1045), (55224, 55112, 55040, 392944, 392600, 440124), budget=100000)
seeded_j(0x0F308, (3,), (410008, 61208, 427812, 167172, 62184, 392944, 392600, 61792))
seeded_j(0x12938, (108, 62, 1, 13, 47), (75944, 76020, 77596))
seeded_j(0x13AC0, (20, 45, 2), (81292, 247716, 250508, 209772, 100056, 99836, 99672, 426188, 439760), entry=0x13C10)
seeded_j(0x13AC0, (43, 48), (81292, 247716, 250508, 209772, 100056, 99836, 99672, 426188, 439760))
seeded_j(0x1CFAC, (204, 97, 172, 0, 47), (439760, 322808, 15060, 328636, 428960, 409844, 409112, 327848, 328408))
seeded_j(0x24CC8, (810, 595), (410008, 409844, 409208, 408888, 409112, 408356, 60936), nres=10)
seeded_j(0x24CC8, (2, 9, 0, 19), (410008, 409844, 409208, 408888, 409112, 408356, 60936))
seeded_j(0x28D04, (11, 1, 7, 0, 3), (410008, 409844, 409208, 408888, 409112, 408356, 426188, 428388, 14880, 362404, 250508, 168020))
seeded_j(0x28D04, (3, 92), (410008, 409844, 409208, 408888, 409112, 408356, 426188, 428388, 14880, 362404, 250508, 168020), entry=0x28EC8)
seeded_j(0x28D04, (92, 3), (410008, 409844, 409208, 408888, 409112, 408356, 426188, 428388, 14880, 362404, 250508, 168020), entry=0x28F9C)
seeded_j(0x28D04, (3, 92), (410008, 409844, 409208, 408888, 409112, 408356, 426188, 428388, 14880, 362404, 250508, 168020), entry=0x28E14)
seeded_j(0x29548, (0,), (413512, 26148, 25816, 26280, 423368, 404880, 25564, 439600))
seeded_j(0x2A3D8, (720,), (174956, 172888, 172780, 172844), nres=24)
seeded_j(0x2A3D8, (921, 10, 65, 138, 393), (174956, 172888, 172780, 172844))
seeded_j(0x2A3D8, (444,), (174956, 172888, 172780, 172844), nres=10)
seeded_j(0x2AB98, (14, 17, 21, 2, 1), (423328, 174596, 173876, 423368, 423128, 173500, 173628), gp=REAL_GP)
seeded_j(0x2AB98, (10,), (423328, 174596, 173876, 423368, 423128, 173500, 173628))
seeded_j(0x2B0D4, (1185, 451, 957), (440628, 426188, 287432, 287384, 287336, 431740, 440732, 286588, 285968, 410200, 285740, 176276, 285408, 176096, 176004, 440220, 284196, 175996, 176064, 175840, 285496), nres=24)
seeded_j(0x2B0D4, (1024, 795), (440628, 426188, 287432, 287384, 287336, 431740, 440732, 286588, 285968, 410200, 285740, 176276, 285408, 176096, 176004, 440220, 284196, 175996, 176064, 175840, 285496), nres=10)
seeded_j(0x2B0D4, (0, 890, 976, 26, 3, 65, 33), (440628, 426188, 287432, 287384, 287336, 431740, 440732, 286588, 285968, 410200, 285740, 176276, 285408, 176096, 176004, 440220, 284196, 175996, 176064, 175840, 285496))
seeded_j(0x2B9FC, (1078,), (440628, 426188, 287432, 287384, 287336, 431740, 440732, 286588, 285968, 285740, 410200), nres=24)
seeded_j(0x2B9FC, (872, 0, 9, 280, 166, 49, 57, 162), (440628, 426188, 287432, 287384, 287336, 431740, 440732, 286588, 285968, 285740, 410200))
seeded_j(0x2D18C, (100, 72, 13), (439760, 432108, 426188))
seeded_j(0x2D524, (121, 29), (439760, 199116, 15060, 199884, 426188), nres=10)
seeded_j(0x2D524, (2,), (439760, 199116, 15060, 199884, 426188))
seeded_j(0x2D8CC, (2, 0, 56), (184284, 232360, 417976, 250508, 440628, 426188, 440732), entry=0x2D98C)
seeded_j(0x2D8CC, (33, 0), (184284, 232360, 417976, 250508, 440628, 426188, 440732), entry=0x2D928)
seeded_j(0x2D8CC, (13, 4), (184284, 232360, 417976, 250508, 440628, 426188, 440732))
seeded_j(0x309CC, (0, 65, 56), (439628, 440124, 426188))
for _s in ALL[-3:]:   # the Rust collector calls 0x6b54c with one argument, 0x6b73c with none and the hang print with four, and retires fewer instructions
    _s.stubs[0x6B54C].args, _s.stubs[0x6B73C].args, _s.stubs[0x680CC].args = 1, 0, 5
    _s.same_count = False
seeded_j(0x3336C, (138,), (79644, 126444, 126416, 426188, 439600, 79436, 79064, 209296, 439760), nres=10)
seeded_j(0x3336C, (3, 172, 11, 152, 0), (79644, 126444, 126416, 426188, 439600, 79436, 79064, 209296, 439760))
seeded_j(0x4223C, (9,), (290080, 294212, 426188, 181148, 290252, 293636))
seeded_j(0x4247C, (595,), (440628, 426188, 287432, 287384, 287336, 431740, 440732, 294212, 439760, 428960, 410200), nres=10)
seeded_j(0x4247C, (516, 405, 2, 13, 0), (440628, 426188, 287432, 287384, 287336, 431740, 440732, 294212, 439760, 428960, 410200))
seeded_j(0x43194, (123, 18), (314008, 313876, 426188, 302016, 405480, 300192, 283192, 439760, 428960, 271484, 426936, 322808, 322688, 301956, 270908, 313392, 294212))
seeded_j(0x45D10, (31, 342, 0, 4, 186), (285740, 426188, 431740))
seeded_j(0x45F7C, (63, 242, 0, 6, 9, 21), (285740, 426188, 431740))
seeded_j(0x4662C, (39, 1, 2), (180440, 178684, 313876, 426188, 176340, 439760))
seeded_j(0x4BB40, (30, 2), (309940, 309852, 316956, 426188, 313372, 318532))
seeded_j(0x4BE6C, (140, 0, 19, 11, 45), (440628, 426188, 287432, 287384, 287336, 431740, 440732, 64076, 94824, 340488, 64056, 410200))
seeded_j(0x4C5E4, (169,), (340488, 312384, 310892, 432108, 423192, 426188, 310764, 310740, 310080, 425292, 310708, 322096, 310576, 315916), nres=10)
seeded_j(0x4C5E4, (0,), (340488, 312384, 310892, 432108, 423192, 426188, 310764, 310740, 310080, 425292, 310708, 322096, 310576, 315916))
seeded_j(0x4CA98, (71, 0, 43), (440628, 426188, 287432, 287384, 287336, 431740, 440732, 270724, 440220, 439600, 410200))
seeded_j(0x4D65C, (214,), (15060, 427812, 439760, 429896, 423412, 425292, 324588, 428960, 322808, 322688, 316652, 426188, 316884), nres=10)
seeded_j(0x4D65C, (4, 1, 42, 6), (15060, 427812, 439760, 429896, 423412, 425292, 324588, 428960, 322808, 322688, 316652, 426188, 316884))
seeded_j(0x4D65C, (237,), (15060, 427812, 439760, 429896, 423412, 425292, 324588, 428960, 322808, 322688, 316652, 426188, 316884), nres=24)
seeded_j(0x4DCD8, (1, 358, 175), (340488, 316956, 426188, 317020, 324588, 440124, 425292))
seeded_j(0x4E494, (110,), (428960, 409844, 410008, 409208, 408888, 409112, 408356), nres=10)
seeded_j(0x4E494, (50, 2, 0, 86), (428960, 409844, 410008, 409208, 408888, 409112, 408356))
seeded_j(0x4FD80, (85, 103, 147, 47, 0, 15), (428960, 432108, 426936, 409844, 409112, 327848, 120068, 328408, 119928))
seeded_j(0x4FD80, (68,), (428960, 432108, 426936, 409844, 409112, 327848, 120068, 328408, 119928), nres=10)
seeded_j(0x500A8, (51, 20, 9, 0), (410008, 118380, 118140, 117984, 117804, 117664, 412648, 426188, 117204))
seeded_j(0x503D8, (181, 5, 8, 56, 64, 0), (423368, 423328, 117028, 426188, 116800, 273968, 116664, 423128))
seeded_j(0x55BB0, (246, 369, 64, 70, 75), (349908, 349432, 349084))
seeded_j(0x55BB0, (78,), (349908, 349432, 349084), nres=24)
seeded_j(0x56260, (29, 395, 113), (350724,))
seeded_j(0x568F4, (76, 257), (439760, 199116, 198132, 15060, 199884), nres=24)
seeded_j(0x568F4, (264, 322, 9, 21, 7), (439760, 199116, 198132, 15060, 199884))
seeded_j(0x568F4, (169, 230), (439760, 199116, 198132, 15060, 199884), nres=10)
seeded_j(0x56E98, (145, 19, 22, 2), (356832, 352864, 354548, 351152, 426188, 431740, 351028))
seeded_j(0x56E98, (103, 40), (356832, 352864, 354548, 351152, 426188, 431740, 351028), nres=10)
seeded_j(0x62418, (88, 64, 29), (423368, 423328, 210572, 210328, 209772, 209192, 392600, 209296, 426188))
seeded_j(0x63E78, (219, 20, 17, 19, 346), (412648, 423328, 423368))
seeded_j(0x64300, (57, 151, 42, 56, 0, 23, 30, 9, 59), (419824, 423368, 432108, 423192, 423412, 413584, 340512, 423328, 356964, 413960))
seeded_j(0x6587C, (139, 0), (423328, 14880, 356964, 356832, 355992, 426188, 355884, 355732))
seeded_j(0x6587C, (554, 52), (423328, 14880, 356964, 356832, 355992, 426188, 355884, 355732), nres=24)
seeded_j(0x6587C, (19,), (423328, 14880, 356964, 356832, 355992, 426188, 355884, 355732), nres=10)
seeded_j(0x65BBC, (14, 1, 26, 4, 9, 15, 0, 3), (403620, 403480, 403468, 439600, 403280, 431912, 431740, 403040, 410200, 426188))
seeded_j(0x660B8, (341,), (439628, 186572, 186524, 440220, 432108, 426188, 185636, 184716, 184636, 425292, 184388), nres=24)
seeded_j(0x660B8, (31, 311, 153), (439628, 186572, 186524, 440220, 432108, 426188, 185636, 184716, 184636, 425292, 184388))
seeded_j(0x66B08, (13, 0, 5), (440628, 426188, 440732, 312804, 312512, 314008, 313876, 313392, 313372))
seeded_j(0x66D8C, (34,), (439760, 410008, 405480, 405320, 14880, 423368, 423328, 432108, 423192, 423412, 413584, 15060, 404644, 16608, 426188, 427812, 404880, 431912, 410368), nres=10)
seeded_j(0x66D8C, (13, 163, 0, 5), (439760, 410008, 405480, 405320, 14880, 423368, 423328, 432108, 423192, 423412, 413584, 15060, 404644, 16608, 426188, 427812, 404880, 431912, 410368))
seeded_j(0x671EC, (470, 0, 11), (15060, 323232, 323168, 404200, 16608, 360984, 426188, 357716, 322808, 322688, 322468, 322300, 322236, 322208, 322124, 322096, 321708, 321656, 322384))
seeded_j(0x6813C, (36, 0, 9, 64), (432060, 14880, 14868, 15060, 439760, 429896, 428388, 439628, 276272, 429924, 276420, 420216, 15012, 439600, 276336, 14976))
seeded_j(0x68FE0, (9, 3, 1, 7), (280000, 439600, 392972, 392944, 392600))
seeded_j(0x698DC, (56, 78, 2, 4, 76, 75), (439628, 439760, 432108, 432060, 440124, 16608, 430644, 440220, 430048, 429924, 15048, 15060, 429896, 429616, 428960, 428524, 428388, 14880, 427908, 427812, 426928, 14868, 426300, 14904, 426188, 425416, 425292, 425256, 425016, 14916, 440464, 424820, 424376, 424040, 423896, 423624, 421260, 420616, 420452, 420216, 419824, 15424, 431912, 431740, 417976, 417556, 426936, 439600, 416700, 415868, 415192, 414840, 414212, 23776, 413960, 413512, 423412, 413584, 413432, 412648, 10992, 412064, 410368, 410296, 12284, 16668, 431160, 424848, 420016, 419856, 429344, 428760, 22024, 421180, 423520, 423368, 423328, 423192, 423128, 422380, 410200, 415788, 415344, 411676, 411592), budget=200000)
seeded_j(0x698DC, (216, 145, 112), (439628, 439760, 432108, 432060, 440124, 16608, 430644, 440220, 430048, 429924, 15048, 15060, 429896, 429616, 428960, 428524, 428388, 14880, 427908, 427812, 426928, 14868, 426300, 14904, 426188, 425416, 425292, 425256, 425016, 14916, 440464, 424820, 424376, 424040, 423896, 423624, 421260, 420616, 420452, 420216, 419824, 15424, 431912, 431740, 417976, 417556, 426936, 439600, 416700, 415868, 415192, 414840, 414212, 23776, 413960, 413512, 423412, 413584, 413432, 412648, 10992, 412064, 410368, 410296, 12284, 16668, 431160, 424848, 420016, 419856, 429344, 428760, 22024, 421180, 423520, 423368, 423328, 423192, 423128, 422380, 410200, 415788, 415344, 411676, 411592), nres=10, budget=200000)


# 0x69234 needs the node block's words 0x40 and 0x48 nonzero and its claim word to read 36 before it goes on; the cpu parity picks which word that is.
LOC = 0x9200000001000000
for i, (cpu, z, claim, poll) in enumerate(itertools.product((0, 1), (1, 0), (36, 5), ([0, 0, 36], 0))):
    if claim != 36 and poll == [0, 0, 36]:
        continue
    add(j_scenario(0x69234, i, (0x6B54C, 0x6B530, 0x69438, 0x641D4, 0x641B8, 0x6B79C), over={0x6B530: cpu}, budget=2000000 if poll == 0 else 300000,
                   dev={LOC + 0x40: z, LOC + 0x48: 1, LOC + 0x108: claim, LOC + 0x110: claim if poll == 0 else poll}, name="j.69234.claim.%d" % i))

# The reset slot jumps to the reset handler, which is a stub here.
seeded_j(0x0, (0,), (0x400,))


# 0x29548 is a formatter: the output routine, its argument, the format string and the values; its conversion table and text base are pointers
# in the global pointer table (their values are addresses, not SGI's data).
FMTS = (b"abc", b"%d", b"%5d|%-5d|%05d", b"%x %X %o %u", b"%c%c", b"%s|%10s|%-10s|%.3s", b"%lx %ld %lld %hd %Lx", b"%#x %#o %+d % d",
        b"%*d %-*d %.*s", b"%%", b"%p", b"%e %5.2f", b"%z", b"%08lx", b"%-8d|", b"%l", b"%", b"%2$d %hhx %lu %ho")
for i, (fmt, vals) in enumerate(itertools.product(FMTS, ((42, M64 - 6, BUF + 0x600, 0x12345678, 5), (0, 0xFFFFFFFF, 0, M64, 100000)))):
    add(j_scenario(0x29548, i, (0x64F48, 0x6624, 0x64D8, 0x66A8, 0x675C8, 0x62D90, 0x63DC, 0x6B530),
                   args=lambda r, f=fmt, v=vals: (PTR, 0x77, BUF + 0x500) + v, over={0x300000: 0},
                   init=lambda r, f=fmt: [(GP - 31504, dword(0xC00000001FC6CAF8)), (GP - 31512, dword(0xC00000001FC6EFA8)), (BUF + 0x500, f + b"\0"), (BUF + 0x600, b"hello world\0")],
                   name="j.29548.fmt.%d" % i))


# ---- package m: the 11 routines slice 3 adds (the PROM's copy of itself to RAM and its checks). SGI's bytes, so a scenario shows that the stock
# run reaches the code. 0x4980 locks cache lines and reads tags back: the model has no cache, so its tag checks fail and only the early paths run.

seeded_j(0x0392C, (1,), (0x4980,))
seeded_j(0x05910, (0,), (0x4980,))
seeded_j(0x059D0, (3, 19), (0x4980,))
seeded_j(0x2F744, (1, 9, 0), (0x392C,))
seeded_j(0x54F34, (31, 12), (0x697EC, 0x56E2C, 0x57264, 0x675A0, 0x54E2C, 0x69728, 0x64300, 0x64F90, 0x675F4, 0x65108))
seeded_j(0x65108, (27, 3, 7), (0x3336C, 0x186D8, 0x185FC, 0x680CC, 0x13EB0, 0x33190))
seeded_j(0x65204, (1, 5, 7, 0), (0x6B5D0, 0x67D4C, 0x5910, 0x59D0, 0x2F744, 0x680CC, 0x6967C))
seeded_j(0x65478, (4, 0, 24), (0x697EC, 0x675A0, 0x64300))
seeded_j(0x655D8, (1,), (0x54F34, 0x57264, 0x54EBC))

# 0x4980: the lock state in $f6 and $f7 picks the path; the callers pass the end of their own code.
CODE = 0xC00000001FC00000
for i, (end, f6, f7) in enumerate(((0x39A8, 0, 0), (0x39A8, 0x40, 0), (0x39A8, 0, "ra"), (0x59C4, 0, 0), (0x5B2C, 0, 0), (0x5B2C, 0x40, 0))):
    s = j_scenario(0x4980, i, (), args=lambda r, e=end: (CODE + e,) + (0,) * 7, name="m.4980.lock.%d" % i)
    s.regs.update({"f6": f6, "f7": SENTINEL if f7 == "ra" else f7})
    add(s)

# 0x4e8c is data but for the jump through a6 at 0x4f10, which the lock routine runs out of the cache and which returns to its link.
add(j_scenario(0x4E8C, 0, (), entry=0x4F10, args=lambda r: (0,) * 6 + (SENTINEL, 0), name="m.4e8c.jump"))

# The copy and compare routines on sizes and positions the seeds do not pick: a length that is not a multiple of 64, and a difference in each doubleword of a pass.
SRC, DST = BUF + 0x800, BUF + 0x1000
data = bytes((i * 37 + 11) & 0xFF for i in range(256))
for i, n in enumerate((0, 1, 63, 64, 65, 128)):
    add(j_scenario(0x5910, i, (0x4980,), args=lambda r, n=n: (SRC, DST, n), init=lambda r: [(SRC, data), (DST, bytes(256))], name="m.5910.len.%d" % i))
for i, (n, at) in enumerate(itertools.product((64, 100), (None, 0, 8, 16, 24, 32, 40, 48, 56))):
    cmp_data = data if at is None else data[:at] + bytes([data[at] ^ 0x10]) + data[at + 1:]
    add(j_scenario(0x59D0, i, (0x4980,), args=lambda r, n=n: (SRC, DST, n, BUF + 0x200), init=lambda r, d=cmp_data: [(SRC, data), (DST, d)], name="m.59d0.diff.%d" % i))

# The byte sum on every alignment and on lengths around the 1,024-byte block (0x392c is a stub returning the seeded lane sums).
for i, (off, n) in enumerate(itertools.product((0, 1, 7), (0, 1, 9, 1023, 1024, 1025, 2100))):
    add(j_scenario(0x2F744, i, (0x392C,), args=lambda r, o=off, n=n: (SRC + o, n), init=lambda r: [(SRC, bytes((i * 29 + 5) & 0xFF for i in range(2200)))], name="m.2f744.len.%d" % i))


import scenarios_ip35_n  # noqa: E402,F401  (package n, in its own file)
import scenarios_ip35_x01  # noqa: E402,F401  (package x01)
import scenarios_ip35_x04  # noqa: E402,F401  (package x04, in its own file)
import scenarios_ip35_new06  # noqa: E402,F401  (package new-06, in its own file)
import scenarios_ip35_cpu1  # noqa: E402,F401  (package cpu-2, in its own file)
import scenarios_ip35_l11  # noqa: E402,F401  (package l1-1, in its own file)
import scenarios_ip35_memory1  # noqa: E402,F401  (package memory-1, in its own file)
import scenarios_ip35_memory_2  # noqa: E402,F401  (package memory-2, in its own file)
import scenarios_ip35_error_report1  # noqa: E402,F401  (package error_report-1, in its own file)
import scenarios_ip35_klconfig1  # noqa: E402,F401  (package klconfig-1, in its own file)
import scenarios_ip35_monitor1  # noqa: E402,F401  (package monitor-1, in its own file)
import scenarios_ip35_console1  # noqa: E402,F401  (package console-1, in its own file)
import scenarios_ip35_boot1  # noqa: E402,F401  (package boot-1, in its own file)
import scenarios_ip35_diag1  # noqa: E402,F401  (package diag-1, in its own file)
import scenarios_ip35_cache1  # noqa: E402,F401  (package cache-1, in its own file)
import scenarios_ip35_nic1  # noqa: E402,F401  (package nic-1, in its own file)
import scenarios_ip35_environment1  # noqa: E402,F401  (package environment-1, in its own file)
import scenarios_ip35_reset1  # noqa: E402,F401  (package reset-1, in its own file)
# ---- package p: the config-record builders for a bridge and its devices, the IOC3 serial DMA diagnostic and the request entry helpers.
# SGI's bytes, so a scenario shows that the stock run reaches the code; a record a stubbed callee returns is a RAM address.

KIND_L = 0x9000000034000000      # the node kind word table (gp - 32648)
KIND_G = 0x9000000014000000      # the global kind word (gp - 32624)
PREC = BUF + 0x200               # a record or parent the routine is given
CHILD = BUF + 0xC00              # the record a stubbed allocator returns
HEAPD = 0x9600000000000000       # the cached RAM window


def kinds(rec, local, glob):
    return {KIND_L + (((rec >> 33) & 0x7F) << 33): local, KIND_G: glob}


def p_scn(function, i, callees, name, **kw):
    kw.setdefault("gp", REAL_GP)
    return add(j_scenario(function, i, callees, name="p.%05x.%s" % (function, name), **kw))


KINDS = ((0x8000, 0), (0, 0x4000), (0x1000, 0x2000), (0xF000, 0xF000))
for i, (loc, glob) in enumerate(KINDS):
    for fn in (0x45990, 0x45A2C):
        p_scn(fn, i, (0x6B79C,), "kind.%d" % i, args=lambda r: (PREC,), dev=kinds(PREC, loc, glob))

for n in (0, 1, 2, 3):
    p_scn(0x45B90, n, (), "pattern.%d" % n, args=lambda r, n=n: (BUF + 0x1000, n))
for n in (0, 1, 3):
    p_scn(0x45C08, n, (), "clear.%d" % n, args=lambda r, n=n: (BUF + 0x1000, n), init=lambda r: [(BUF + 0x1000, bytes(range(256)) * 16)])

PPAR = BUF + 0x800                  # a parent record: node halfword at +32, child count byte at +23
for i, (res, node, count, byte10) in enumerate(itertools.product((0x1000, M64), (0, 5), (0, 2), (0, 0xC0))):
    p_scn(0x54494, i, (0x53FB0,), "child.%d" % i, args=lambda r, nd=node: (nd, PPAR), over={0x53FB0: [res]},
          init=lambda r, c=count, b=byte10: [(PPAR + 23, bytes([c])), (PPAR + 10, bytes([0, b]))])

# The builders read the node number from +32 of the parent and take two allocations: the record (0x54494) and a block (0x53fb0).
for fn, extra in ((0x46470, ()), (0x46BCC, ()), (0x47EE4, ()), (0x46A04, (0x2E, 3)), (0x46A04, (0x25, 0)), (0x49E48, (0x31, 1)), (0x49E48, (0x25, 0))):
    for i, (rec, blk) in enumerate(((0, 0), (CHILD, M64), (CHILD, 0x500), (CHILD, 0x10))):
        p_scn(fn, i, (0x54494, 0x53FB0, 0x680CC), "build.%x.%d" % (extra[0] if extra else 0, i),
              args=lambda r, e=extra: (PREC + 0x300, PPAR, 3) + e, over={0x54494: [rec], 0x53FB0: [blk]},
              init=lambda r: [(PPAR + 32, b"\x00\x07"), (PPAR + 9, b"\x40"), (PREC + 0x300, bytes(range(64)))])

for i, w in enumerate((0x00000000, 0x00110000, 0x000F0010, 0xABCDEF12, 0x00230000)):
    p_scn(0x46F58, i, (0x680CC,), "fields.%d" % i, args=lambda r: (2,), dev={0x9200000001C00000 + (2 << 33) + 936: w})

for i, (a, b, w) in enumerate(((0x4000, 0x4000, 0), (0x4000, 0x4000, 0x7FF0), (0x10, 0x20, 0x100), (0x1000, 0, 0))):
    p_scn(0x50934, i, (0x44D08,), "room.%d" % i, args=lambda r: (0, 0x10),
          dev={HEAPD + 0x2048: a, HEAPD + 0x2058: b, HEAPD + (((a + b - 3065) & ~7) + 16): w})

for i, res in enumerate(([0], [-6 & M64] * 3 + [0], [-6 & M64] * 60, [-3 & M64], [5], [-6 & M64, -3 & M64])):
    p_scn(0x63D38, i, (0x534B0, 0x533E4, 0xEEFC), "poll.%d" % i, args=lambda r: (PPAR, 2, BUF + 0x900, 0x77, BUF + 0xA00), over={0x534B0: res, 0x533E4: [0x55]},
          init=lambda r: [(BUF + 0xA00, b"\x00\x00\x00\x09")], nres=4)
p_scn(0x64198, 0, (0x58948,), "clear_bytes", args=lambda r: (BUF + 0x900, 0x40))

for i, (idx, w) in enumerate(itertools.product((0, 1), (0, 0xFFFFFFFF, 5))):
    p_scn(0x63E18, i, (0x64198,), "release.%d" % i, args=lambda r, ix=idx: (PPAR, ix),
          init=lambda r, ix=idx, w=w: [(PPAR + ix * 24 + 328, word(w)), (PPAR + ix * 24 + 344, dword(PPAR + 0x400))])
for i, (n, w) in enumerate(itertools.product((0, 3, 4, 5, 9), (0xFFFFFFFF, 0, 7))):
    p_scn(0x640F4, i, (0xF2E8,), "claim.%d" % i, args=lambda r: (PPAR, 0x1234), over={0xF2E8: [n]},
          init=lambda r, n=n, w=w: [(PPAR + (n | 16) * 24 + 328, word(w))])

# The request: kind 0x8000 skips 0x68ba0; each callee is scripted to succeed or fail in turn.
for i, (loc, ba0, claim, rd, poll) in enumerate(itertools.product((0x8000, 0), (0, 1), (5, -1 & M64), (7, -4 & M64), (0, 1))):
    if loc == 0x8000 and ba0:
        continue
    p_scn(0x49CF8, i, (0x68BA0, 0x640F4, 0x64198, 0x63E78, 0x63D38, 0x63E18, 0x63B24), "request.%d" % i, args=lambda r: (BUF + 0x300, BUF + 0x500),
          over={0x68BA0: [ba0], 0x640F4: [claim, claim], 0x63E78: [rd], 0x63D38: [poll], 0x63E18: [0], 0x63B24: [0x66]},
          init=lambda r: [(BUF + 0x300, b"\x00\x04")], dev=kinds(0x400 << 33, loc, 0), nres=2)

for i, (a, b) in enumerate(((0x2_0000_0003_0000_0000, 0), (0x3_8000_0000_0000_0000, 0x7), (0, 0), (0x1234_5678_9ABC_DEF0, 1), (M64, 0x80))):
    p_scn(0x47BE0, i, (0x47B04,), "bit23.%d" % i, args=lambda r, a=a, b=b: (a, b, 3), over={0x47B04: [a ^ b, a, b << 16]})

def p_seeded(function, seeds, callees, **kw):
    for sd in seeds:
        p_scn(function, sd, callees, "s%d" % sd, **kw)


RAWR = BUF + 0x700               # the "raw" record 0x48ff0 reads: id word at +4, flag word at +12
for i, (idw, w12, name, found, add47, room) in enumerate(itertools.product((0xD112 << 12 | 36 << 1, 0xC002 << 12, 0x1000), (0, 0x20), (0, BUF + 0x900), (0, BUF + 0x900), (CHILD, 0), (0, 0x2000))):
    if i % 3 or (name == 0 and found):
        continue
    p_scn(0x48FF0, i, (0x675C8, 0x62F48, 0x683B8, 0x47EE4, 0x675A0, 0x50934, 0x680CC), "register.%d" % i, args=lambda r: (PREC, RAWR, i & 1, name, BUF + 0x980, BUF + 0xA00),
          over={0x62F48: [found], 0x47EE4: [add47, add47], 0x50934: [room], 0x675A0: [5]},
          init=lambda r, w=idw, x=w12: [(RAWR + 4, word(w)), (RAWR + 12, word(x)), (PREC + 32, b"\x00\x03")], dev=kinds(PREC, 0, 0))
for i, (a0, a1) in enumerate(((0, RAWR), (PREC, 0))):
    p_scn(0x48FF0, 100 + i, (0x680CC,), "null.%d" % i, args=lambda r, a0=a0, a1=a1: (a0, a1, 0, 0, 0, 0))

for i, (typ, rec, node_hw, bit23) in enumerate(itertools.product((1, 2), (CHILD, 0), (3,), (0, 1 << 23))):
    p_scn(0x4925C, i, (0x54A90, 0x680CC, 0x54568), "copy.%d" % i, args=lambda r, b=bit23: (b | 0x600000000, PREC, 9),
          over={0x54A90: [rec], 0x54568: [0]}, init=lambda r, t=typ, h=node_hw: [(PREC + 4, bytes([t])), (PREC + 150, b"\x00" + bytes([h]))])
for i, res in enumerate((0x1000, 0x3340, M64)):
    p_scn(0x54A90, i, (0x53FB0,), "node.%d" % i, args=lambda r: (3,), over={0x53FB0: [res]})

p_seeded(0x46FA0, (30, 0, 4, 22), (0x6B934, 0x680CC, 0x462C8, 0x46298, 0x46268, 0x6967C, 0x6B99C, 0x45F7C, 0x45D10, 0x6B79C, 0x45C2C, 0x456A0, 0x45C08, 0x45B90, 0x45AE0, 0x45B38, 0x45A2C, 0x45990, 0x458D8, 0x4572C, 0x45624, 0x455D4, 0x45578, 0x454F4, 0x64258), gp=REAL_GP)


# These two read pointer tables through gp; this gp's table points into RAM, so the reads land in the scenario and the polled status reads as done.
PBLK, PBUF = BUF + 0x2000, BUF + 0x4000


def p_tables():
    return [(GP - 29008, dword(FMT_PTR)), (GP - 29032, dword(FMT_PTR)), (GP - 29056, dword(FMT_PTR)), (GP - 28976, dword(PBLK)), (PBLK + 3784, dword(PBUF)),
            (GP - 32648, dword(KIND_L)), (GP - 32624, dword(KIND_G)), (GP - 32040, dword(0x10)), (GP - 32432, dword(0x9200000001C00000)),
            (PBUF + 0x1000 + 2024, dword(0x10)), (PBUF + 0x1000 + 4072, dword(0x10)), (BUF + 0x6000 + 0x20000, bytes(8))]


for i, (mode, flags, kind, polls) in enumerate(itertools.product((3, 4), (0, 0x10, 0x20, 0x30, 0x70), (0, 0x8000), (0x10, 0))):
    if i % 2:
        continue
    p_scn(0x46FA0, 200 + i, (0x6B934, 0x680CC, 0x45F7C, 0x45D10, 0x45C2C, 0x456A0, 0x4572C, 0x6B79C, 0x64258, 0x6967C, 0x6B99C), "dma.%d" % i,
          args=lambda r, m=mode, f=flags: (m | f, BUF + 0x300, 1), nres=2, budget=900000,
          over={0x6B934: [0], 0x45F7C: [0, 0], 0x45D10: [0], 0x45C2C: [BUF + 0x6000, BUF + 0x6000], 0x456A0: [BUF + 0x8000], 0x4572C: [0, 1], 0x6B79C: [0]},
          init=lambda r, p=polls: p_tables() + [(PBUF + 0x1000 + 2024, dword(p))], dev=kinds(BUF + 0x300, kind, 0))


# The slot walker: 0x47d44 hands back each slot's id through a frame pointer, 0x47c98 the class word; the ids are the vendor and device pairs it tells apart.
WALK = (0x680CC, 0x49E48, 0x4662C, 0x46A04, 0x47B04, 0x68BA0, 0x6B5D0, 0x4CA14, 0x47C98, 0x47A50, 0x46FA0, 0x46F58, 0x46DCC, 0x4ECF8, 0x4EC80,
        0x47BE0, 0x46D20, 0x46BCC, 0x46AF4, 0x4653C, 0x46470, 0x46324)


def slot_ids(ids):
    def f(m, a):
        m.model.write(a[4], word(ids[a[1] % len(ids)]))
        return 1
    return f


IDSETS = ([0x12161077], [0x000310A9], [0x100A10A9], [0x12345678, 0x000310A9, 0x12161077, 0x100A10A9], [0xFFFFFFFF], [0x00010000, 0x12161077])
for i, (ids, cls, mf, flags) in enumerate(itertools.product(IDSETS, (0x03000000, 0x02000000, 0x01000000), (0, 1), (0, 1))):
    if i % 2:
        continue
    scn = p_scn(0x47FE8, 300 + i, WALK, "walk.%d" % i, args=lambda r, f=flags: (BUF + 0x300, PREC, f, BUF + 0xE00), nres=2, budget=900000,
                over={0x49E48: [CHILD, 0], 0x4662C: [CHILD], 0x46A04: [CHILD, 0], 0x47C98: [cls], 0x47BE0: [mf, 0], 0x46470: [CHILD], 0x46BCC: [CHILD], 0x46DCC: [0], 0x47A50: [0, 1], 0x4CA14: [0], 0x46AF4: [CHILD], 0x4653C: [CHILD], 0x46324: [CHILD],
                      0x46D20: [0], 0x4EC80: [0x41], 0x4ECF8: [0], 0x68BA0: [1, 0], 0x6B5D0: [0], 0x47B04: [0x1234]},
                init=lambda r: p_tables() + [(BUF + 0x300 + 4, word(0x12161077 << 1 | 0)), (PREC + 32, b"\x00\x03")])
    scn.stubs[0x47D44] = Stub(ret=slot_ids(ids), args=6, view=args_view)
# ---- package q: 23 routines of slice 4 (the configuration records built for each node). SGI's bytes, so a scenario shows that the stock run reaches
# the code; each routine gets the seeds that reached most of it.

Q = {
    0x49F70: (0x54494, 0x4C440, 0x53FB0, 0x680CC),
    0x4A500: (0x54568, 0x680CC, 0x54A90),
    0x4A64C: (0x58A88, 0x5442C),
    0x4A9B8: (0x64198, 0x54A90, 0x49F70, 0x675C8, 0x49E48, 0x03AD4, 0x49CF8, 0x49C90, 0x54568, 0x680CC),
    0x4AFBC: (0x53208, 0x680CC, 0x4A758, 0x4C440, 0x4A500, 0x4BDEC, 0x4A64C, 0x4BDD4, 0x4B384, 0x4AB14, 0x4A324, 0x4A068, 0x4A9B8, 0x4ADF4, 0x4EA30, 0x4A4D4, 0x4A4EC),
    0x4B384: (0x49BC0, 0x62FE8, 0x680CC, 0x494A0, 0x491AC, 0x48FF0, 0x47FE8, 0x4ECF8, 0x4EC80, 0x49B84, 0x4942C, 0x4925C, 0x49344, 0x493B8, 0x675C8),
    0x4F89C: (0x5442C, 0x44B34, 0x58A88),
    0x4F9D0: (0x53208, 0x4F89C, 0x4F588, 0x4F4D4, 0x680CC, 0x67D4C, 0x4F4C4, 0x4F4F0),
    0x54170: (0x58A88, 0x697EC, 0x57264, 0x53FB0, 0x54494, 0x680CC, 0x67518, 0x54130, 0x69728, 0x675F4, 0x54128, 0x64300),
    0x54668: (0x54494, 0x680CC),
    0x546C8: (0x54494, 0x697EC, 0x683B8, 0x53FB0, 0x680CC),
    0x54898: (0x54494, 0x62FE8, 0x675A0, 0x50934, 0x675C8, 0x53FB0, 0x680CC),
    0x54C6C: (0x67D4C, 0x64198, 0x54BB0, 0x54B54, 0x680CC, 0x6B5D0),
    0x578EC: (0x03A20, 0x67D4C, 0x67868, 0x57864, 0x65F14, 0x680CC, 0x660B8, 0x675F4, 0x64F90, 0x697EC, 0x6587C, 0x655D8, 0x65478, 0x5B3B4, 0x69728, 0x64300, 0x68F48, 0x68724,
              0x5E480, 0x5E878, 0x5E784, 0x57700, 0x57620, 0x57554, 0x03AD4, 0x57398, 0x57290, 0x60694, 0x60564, 0x60424, 0x671EC, 0x66B08, 0x6017C, 0x57834, 0x5E4FC, 0x5BDA4,
              0x5F778, 0x58A88, 0x600D0),
    0x587A4: (0x6B73C, 0x34B50, 0x6B5D0, 0x272DC, 0x680CC, 0x69728, 0x6967C, 0x67D4C),
    0x5AE70: (0x52C74, 0x52BE0),
    0x5B3B4: (0x64198, 0x697EC, 0x64F90, 0x56E2C, 0x5325C, 0x53220, 0x680CC, 0x57264),
    0x5E784: (0x64198, 0x640F4, 0x63E78, 0x63D38, 0x63E18, 0x63B24),
    0x5E878: (0x68724, 0x640F4, 0x63E78, 0x63D38, 0x63B24, 0x53DDC, 0x53AE0, 0x53968, 0x53798, 0x63E18, 0x5358C),
    0x6017C: (0x57620, 0x6B934, 0x680CC, 0x6B99C, 0x4B384, 0x4AFBC, 0x4ADF4, 0x4AB14),
    0x60424: (0x54A90, 0x54898, 0x546C8, 0x54668, 0x58A88, 0x675C8, 0x54568, 0x680CC),
    0x60564: (0x54C6C,),
    0x60694: (),
}


def q_scenario(function, seed, args=None, dev=None, init=None, over=None, name="", gp=GP, budget=300000):
    """A package q scenario with arguments, device words, RAM and callee results pinned; the rest comes from the seed."""
    return j_scenario(function, seed, Q[function], args=(lambda r: args) if args else None, dev=dev, init=(lambda r: init) if init else None, over=over,
                      name="q.%05x.%s" % (function, name), budget=budget, gp=gp)


def q_add(*a, **kw):
    add(q_scenario(*a, **kw))


NODE = 0x9200000000000000 + (5 << 33)           # node 5's register window
PARTS = (0, 0xC001, 0xC002, 0xC003, 0xC004, 0xC013, 0xC102, 0xC105, 0xC110, 0xC202, 0xD000, 0xD002, 0xD100, 0xD102, 0xD112, 0xE000)

# Pinned to the part numbers and tables the seeds did not pick, then seeds, per routine (the routines' own notes are in the spec).
q_add(0x5AE70, 0, args=(0xffffffff80102000,), dev=None, init=[(0xffffffff80102008, b'\x00\x00\x00\x03'), (0xffffffff80102020, b'\x01'), (0xffffffff80102420, b'\x02'), (0xffffffff80102820, b'\x03')], name='kinds123.s0')
q_add(0x5AE70, 0, args=(0xffffffff80102000,), dev=None, init=[(0xffffffff80102008, b'\x00\x00\x00\x02'), (0xffffffff80102020, b'\x02'), (0xffffffff80102420, b'\x02')], name='kinds22.s0')
q_add(0x4A64C, 1, args=(0x9200000a00000000, 3, 49424, 0x9200001800000000), dev={0x9200000a00002048: 4096, 0x9200000a00000014: 0}, init=None, name='typec110.s1')
q_add(0x4A64C, 1, args=(0x9200000a00000000, 3, 0, 0x9200001800000000), dev={0x9200000a00002048: 4096, 0x9200000a00000014: 0}, init=None, name='type0.s1')
q_add(0x54170, 1, args=(0x9200000a00000000, 0xffffffff80100400, 3), init=[(0xffffffff80100420, b'\x00\x05')], over={0x58a88: 0}, name='kind3.s1')
q_add(0x54170, 12, name='s12')
q_add(0x54170, 1, args=(0x9200000a00000000, 0xffffffff80100400, 1), init=[(0xffffffff80100420, b'\x00\x05')], over={0x58a88: 0}, name='kind1.s1')
q_add(0x54170, 1, args=(0x9200000a00000000, 0xffffffff80100400, 2), init=[(0xffffffff80100420, b'\x00\x05')], over={0x58a88: 0}, name='kind2.s1')
q_add(0x54170, 1, args=(0x9200000a00000000, 0xffffffff80100400, 0), init=[(0xffffffff80100420, b'\x00\x05')], over={0x58a88: 0}, name='kind0.s1')
q_add(0x6017C, 2, args=(0xffffffff80100400, 1), dev={0x9200000a00000004: 0xd000000}, init=[(0xffffffff80100420, b'\x00\x05')], over={0x6b934: 0}, name='partd000.f1.s2')
q_add(0x6017C, 0, args=(0xffffffff80100400, 257), dev={0x9200000a00000004: 0xc001000}, init=[(0xffffffff80100420, b'\x00\x05')], over={0x6b934: 0}, name='partc001.f101.s0')
q_add(0x6017C, 1, name='s1')
q_add(0x6017C, 2, args=(0xffffffff80100400, 0), dev={0x9200000a00000004: 0xd100000}, init=[(0xffffffff80100420, b'\x00\x05')], over={0x6b934: 0}, name='partd100.f0.s2')
q_add(0x6017C, 0, args=(0xffffffff80100400, 0), dev={0x9200000a00000004: 0xc004000}, init=[(0xffffffff80100420, b'\x00\x05')], over={0x6b934: 0}, name='partc004.f0.s0')
q_add(0x6017C, 0, args=(0xffffffff80100400, 0), dev={0x9200000a00000004: 0xc110000}, init=[(0xffffffff80100420, b'\x00\x05')], over={0x6b934: 0}, name='partc110.f0.s0')
q_add(0x6017C, 2, args=(0xffffffff80100400, 0), dev={0x9200000a00000004: 0}, init=[(0xffffffff80100420, b'\x00\x05')], over={0x6b934: 0}, name='part0.f0.s2')
q_add(0x4AFBC, 1, args=(0x9200000a00000000, 1, 3, 0), over={0x53208: 7, 0x4c440: 7, 0x4bdec: (3, 5, 0xffffffffffffffff), 0x4bdd4: (0, 0), 0x4ea30: (0xc110000, 0)}, name='part0.f1.qc110.s1')
q_add(0x4AFBC, 0, args=(0x9200000a00000000, 0, 3, 53504), over={0x53208: 7, 0x4c440: 7, 0x4bdec: (3, 5, 0xffffffffffffffff), 0x4bdd4: (0, 0), 0x4ea30: (0xc102000, 0xd100000)}, name='partd100.f0.qc102.s0')
q_add(0x4AFBC, 0, args=(0x9200000a00000000, 0, 3, 49153), over={0x53208: 7, 0x4c440: 7, 0x4bdec: (3, 5, 0xffffffffffffffff), 0x4bdd4: (0, 0), 0x4ea30: (0, 0xc001000)}, name='partc001.f0.q0.s0')
q_add(0x4AFBC, 25, name='s25')
q_add(0x4AFBC, 0, args=(0x9200000a00000000, 0, 3, 53248), over={0x53208: 7, 0x4c440: 7, 0x4bdec: (3, 5, 0xffffffffffffffff), 0x4bdd4: (0, 0), 0x4ea30: (0xc110000, 0xd000000)}, name='partd000.f0.qc110.s0')
q_add(0x578EC, 6, args=(0, 0), init=[(0xffffffff80101148, b'\xff\xff\xff\xff\x80\x10 \x00'), (0xffffffff80102008, b'\x00\x00\x00\x01'), (0xffffffff80102020, b'\x01'), (0xffffffff80102024, b'\x00\x01\x00\x00')], name='cnt1.f0.s6')
q_add(0x49F70, 80, name="s80")
q_add(0x49F70, 18, name="s18")
q_add(0x4A500, 5, name="s5")
q_add(0x4A9B8, 4, name="s4")
q_add(0x4A9B8, 2, name="s2")
q_add(0x4F89C, 92, name="s92")
q_add(0x4F89C, 6, name="s6")
q_add(0x4F89C, 8, name="s8")
q_add(0x4F9D0, 0, name="s0")
q_add(0x4F9D0, 5, name="s5")
q_add(0x4F9D0, 1, name="s1")
q_add(0x54668, 3, name="s3")
q_add(0x54668, 0, name="s0")
q_add(0x546C8, 33, name="s33")
q_add(0x546C8, 1, name="s1")
q_add(0x546C8, 84, name="s84")
q_add(0x54898, 2, name="s2")
q_add(0x54898, 6, name="s6")
q_add(0x54C6C, 6, name="s6")
q_add(0x587A4, 69, name="s69")
q_add(0x587A4, 3, name="s3")
q_add(0x5B3B4, 59, name="s59")
q_add(0x5B3B4, 35, name="s35")
q_add(0x5E784, 2, name="s2")
q_add(0x5E784, 8, name="s8")
q_add(0x5E784, 0, name="s0")
q_add(0x5E784, 3, name="s3")
q_add(0x5E784, 7, name="s7")
q_add(0x5E878, 99, name="s99")
q_add(0x5E878, 1, name="s1")
q_add(0x60424, 26, name="s26")
q_add(0x60424, 3, name="s3")
q_add(0x60564, 0, name="s0")
q_add(0x60694, 0, name="s0")
q_add(0x4B384, 2, args=(0x9200000a00000010, 1, 0xffffffff80100300), dev={0x9200000a00000014: 0xd112049}, over={0x49bc0: 1}, name='partd112.f1.m36.s2')
q_add(0x4B384, 2, args=(0x9200000a00000010, 1, 0xffffffff80100300), dev={0x9200000a00000014: 0xd102001}, over={0x49bc0: 1}, name='partd102.f1.m0.s2')
q_add(0x4B384, 0, args=(0x9200000a00000010, 1, 0xffffffff80100300), dev={0x9200000a00000014: 0xd002049}, over={0x49bc0: 1}, name='partd002.f1.m36.s0')
q_add(0x4B384, 16, name='s16')
q_add(0x4B384, 2, args=(0x9200000a00000010, 1, 0xffffffff80100300), dev={0x9200000a00000014: 0xd102049}, over={0x49bc0: 1}, name='partd102.f1.m36.s2')


# 0x4f9d0 asks 0x4f89c for the node's record and slot twice (once for the node, once for the remote node 0x4f588 names): the stub hands back two RAM records.
SLOT, SLOT2 = BUF + 0x3000, BUF + 0x3400


def two_records(m, a):
    m.model.write(a[1], dword(SLOT))
    m.model.write(a[2], dword(SLOT2))
    return 0


for i, (word184, flags) in enumerate(itertools.product((3, 9), (0x2, 0x0, 0xFF))):
    q_add(0x4F9D0, i, args=(5,), over={0x53208: 3, 0x4F588: (7, 0xFFFF), 0x4F89C: two_records},
          init=[(SLOT2 + 184, word184.to_bytes(4, "big"))] + [(SLOT2 + 58 + 8 * k, bytes([flags])) for k in range(8)] + [(SLOT + 184, (3).to_bytes(4, "big"))], name="slots.%d" % i)
# ---- package r: 24 routines of slice 4 (node discovery and the master routine). SGI's bytes, so a scenario shows that the stock run reaches the code;
# the seeds are the ones that reached most of each routine.

NODE_TAB = 0xA800000002000000     # the node record table the global pointer table names; node n's is at bits 39:33


def node_tab(seed):
    """Device words for every node's table: a record count at +8 and, per record of 1,024 bytes, the valid byte at +32, an id at +34 and flags at +36;
    the rest of each record reads as the seed's address hash."""
    r = random.Random(seed * 131 + 7)
    dev = {}
    for node in range(8):
        b = NODE_TAB | node << 33
        dev[b + 8] = r.choice((0, 1, 2, 2, 3, 3, 4, 5))
        for i in range(1, 6):
            rb = b + 1024 * i
            dev[rb + 32] = 1 if r.random() < 0.8 else 0
            dev[rb + 34] = r.randrange(8)
            dev[rb + 48] = r.choice((-1 & 0xFFFF, 0, 1, 2, 3, 4, 5))
            dev[rb + 36] = r.choice((0, 0x10000, 0x1010000, 0x20010000, 0x6000, r.getrandbits(32), r.getrandbits(32) & ~0x1000000, 0x80010000))
    return dev


def r_scenario(f, seed):
    kw = {}
    tab = lambda r: NODE_TAB | r.randrange(8) << 33
    if f in (0x5E680, 0x5F1C0):
        kw["args"] = lambda r: (tab(r), r.choice((0, 1, 0x50000)))
    elif f in (0x5BE80, 0x5F2B8):
        kw["args"] = lambda r: (tab(r), r.getrandbits(8))
    elif f == 0x5D63C:
        kw["args"] = lambda r: (tab(r), r.randrange(1, 4))
    elif f == 0x5F798:
        kw["args"] = lambda r: (r.choice((0, 1, 2, 3)),)
        rr = random.Random(seed)
        kw["over"] = {0x34B50: rr.choice((0, 1)), 0x5875C: rr.choice((0, 0, -1 & M64, 5)), 0x64258: rr.choice((0, 1)), 0x6280C: 0, 0x6B530: rr.choice((0, 1))}
    return j_scenario(f, seed, R_CALLEES[f], gp=REAL_GP, dev=node_tab(seed), name="pkr.%05x.s%d" % (f, seed), **kw)


R_CALLEES_5B8C0 = (0x4F9D0, 0x4FBF0, 0x4FD38)


def heap_list(node, head, chain, z):
    """The node's heap header (the word at +0x2048 of its RAM names a block), the block's two offsets and a chain of records, each a flag byte and the next one's offset."""
    b = 0x9600000000000000 | node << 33
    blk = b | 0x10000
    dev = {b + 0x2048: 0x10000, blk + 16: 0x40, blk + 0x40: z, blk + 20: head}
    for i, (flag, nxt) in enumerate(chain):
        rec = b + head + 0x100 * i
        dev[rec + 4] = flag
        dev[rec] = nxt
        dev[rec + 136] = i % 2
    return dev


for i, (node, head, chain, z) in enumerate(((0, 0, [], 0), (0, 0x300, [(1, 0x400), (0, 0x500), (1, 0)], 1), (3, 0x300, [(0, 0x400), (1, 0)], 0), (2, 0x300, [(1, 0)], 1))):
    add(j_scenario(0x5B8C0, i, R_CALLEES_5B8C0, gp=REAL_GP, args=lambda r, n=node: (n, 0x77), dev=heap_list(node, head, chain, z), name="pkr.5b8c0.chain.%d" % i))


R_SEEDS = {
    0x5B334: (0,),
    0x5BA24: (1,),
    0x5BB44: (47, 1,),
    0x5BE80: (103, 418, 16,),
    0x5C328: (1,),
    0x5C3C4: (36,),
    0x5CC60: (28, 0, 4, 6, 21, 2,),
    0x5CFF0: (813, 0, 1, 8, 27, 40, 47, 96, 554, 4, 12,),
    0x5D450: (11, 6, 3, 9, 13, 16, 31,),
    0x5D63C: (47, 510, 112, 13, 0, 4, 3, 24, 226,),
    0x5E680: (36, 0,),
    0x5EA08: (423, 4, 16, 349,),
    0x5EE40: (12, 71, 8, 98, 0, 11,),
    0x5F1C0: (1, 3, 0,),
    0x5F2B8: (701, 39, 4,),
    0x5F798: (7, 0, 6, 446, 1,),
    0x5F950: (431, 3, 0, 46,),
    0x5FC7C: (33, 0, 37, 665,),
    0x5FF88: (23, 8,),
    0x60580: (1, 0,),
    0x60760: (627, 388, 135, 395, 637, 151, 103, 1033, 552, 969, 787, 614,),
    0x649A0: (57, 25, 0,),
    0x64EF8: (0,),
}
R_CALLEES = {
    0x5B334: (0x531F4, 0x53208,),
    0x5B8C0: (0x4F9D0, 0x4FBF0, 0x4FD38,),
    0x5BA24: (0x53290, 0x62AE8,),
    0x5EA08: (0x44758, 0x50B14, 0x5860C, 0x67D4C, 0x680CC, 0x68F64, 0x6B5D0,),
    0x5BB44: (0x578EC, 0x58218, 0x5B8C0, 0x5EA08, 0x680CC, 0x68FE0,),
    0x5BE80: (0x5608, 0x5CF3C, 0x67D4C, 0x680CC, 0x6B5D0,),
    0x5C328: (0x40E0, 0x40F8,),
    0x5C3C4: (0x43C78, 0x50CC4, 0x680CC, 0x6B73C,),
    0x5CC60: (0x3A20, 0x5CE88, 0x5CF3C, 0x67D4C, 0x6B5D0,),
    0x5CFF0: (0x27444, 0x527DC, 0x52800, 0x5306C, 0x5CE88, 0x5CF3C, 0x67D4C, 0x680CC, 0x6B5D0,),
    0x5D450: (0x22A58, 0x22BDC, 0x22E70, 0x23184, 0x23220, 0x23368, 0x2338C, 0x67D4C,),
    0x5D63C: (0x237D0, 0x24034, 0x24178, 0x241AC, 0x245B8, 0x5C438, 0x675F4, 0x67D4C, 0x680CC, 0x683B8, 0x697EC, 0x6B5D0,),
    0x5E680: (0x5306C, 0x5875C,),
    0x5EE40: (0x67D4C, 0x680CC, 0x6B5D0,),
    0x5F1C0: (0x680CC,),
    0x5F2B8: (0x587A4, 0x5C3C4, 0x5CF3C, 0x5E160, 0x67D4C, 0x680CC, 0x6B73C, 0x6B79C,),
    0x5F798: (0x343BC, 0x34ABC, 0x34B50, 0x5875C, 0x62750, 0x6280C, 0x64258, 0x680CC, 0x6967C, 0x69728, 0x6B530,),
    0x5F950: (0x588EC, 0x58948, 0x62750, 0x6280C, 0x64258, 0x680CC, 0x6967C, 0x69728, 0x6B530, 0x6B73C,),
    0x5FC7C: (0x53E34, 0x5442C, 0x58A88, 0x5F778, 0x680CC, 0x6B5D0,),
    0x5FF88: (0x58A88, 0x64BE8, 0x680CC, 0x6B5D0,),
    0x60580: (0x58B9C,),
    0x60760: (0x2EF0, 0x2F80, 0x2FFC, 0x3084, 0x3A14, 0x3A20, 0x3A80, 0x3A8C, 0x3AA4, 0x3AB0, 0x3AC8, 0x3AD4, 0x3AE0, 0x3AEC, 0x3B04, 0x40E0, 0x5608, 0x5CE0, 0x5D5C, 0x5DD8, 0x58C34, 0x58EAC, 0x59338, 0x59650, 0x59764, 0x59A84, 0x59AA8, 0x59C40, 0x59F20, 0x5A204, 0x5A49C, 0x5A588, 0x5AAE0, 0x5AB38, 0x5AD40, 0x5AE70, 0x5AF34, 0x5B080, 0x5B2C8, 0x5B334, 0x5B3B4, 0x5B8C0, 0x5BA24, 0x5BABC, 0x5BB44, 0x5BDA4, 0x5BE80, 0x5C2C0, 0x5C328, 0x5C3C4, 0x5C438, 0x5CC60, 0x5CE88, 0x5CF3C, 0x5CFF0, 0x5D450, 0x5D63C, 0x5E160, 0x5E480, 0x5E4FC, 0x5E680, 0x5E784, 0x5E878, 0x5EA08, 0x5ED3C, 0x5EE40, 0x5F0E8, 0x5F1C0, 0x5F2B8, 0x5F778, 0x5F798, 0x5F950, 0x5FC7C, 0x5FD98, 0x5FDDC, 0x5FEF0, 0x5FF0C, 0x5FF88, 0x600D0, 0x6017C, 0x60424, 0x60510, 0x60564, 0x60580, 0x60694, 0x64BE8, 0x64F48, 0x64F90, 0x667F0, 0x67518, 0x675F4, 0x67B74, 0x67C38, 0x67D28, 0x67D4C, 0x680CC, 0x683B8, 0x68F48, 0x68F64, 0x68FE0, 0x69438, 0x697BC, 0x697EC, 0x6B530, 0x6B5D0, 0x6B79C, 0x6B884, 0x6B890,),
    0x649A0: (0x2AF0, 0x3464, 0x36B0, 0x35FD4, 0x36474, 0x36824, 0x36F28, 0x67D4C, 0x68F64,),
    0x64EF8: (0x64BE8, 0x6B5D0,),
}
for _f, _seeds in R_SEEDS.items():
    for _s in _seeds:
        add(r_scenario(_f, _s))

# The device-type word of the node block (bits 27:12 of the word at +4) picks the paths of 0x5b334 and 0x5ba24 that the seeds do not take.
for _i, _v in enumerate((0, 0xD000, 0xD100, 0x1234)):
    _dev = {0x9200000000000000 | 2 << 33 | 4: _v << 12}
    add(j_scenario(0x5B334, _i, R_CALLEES[0x5B334], gp=REAL_GP, args=lambda r: (2,), dev=_dev, name="pkr.5b334.type.%d" % _i))
    add(j_scenario(0x5BA24, _i, R_CALLEES[0x5BA24], gp=REAL_GP, args=lambda r: (2,), dev=_dev, over={0x62AE8: 1}, name="pkr.5ba24.type.%d" % _i))
# ---- package u: 24 small routines at the start of the flash code (SGI's bytes, so a scenario shows that the stock run reaches the code)

# Both orders and both zero cases, equal and coprime pairs, and values near 2^63 (the order test is signed, so bit 63 is left out).
GCDS = [(0, 0), (0, 7), (9, 0), (12, 18), (18, 12), (17, 5), (5, 17), (7, 7), (1, 1), (270, 192), (1 << 40, 3 << 20), (0x7FFFFFFFFFFFFFFF, 3),
        (1000000007, 998244353), (1 << 62, 3 << 31), (0x7FFFFFFFFFFFFFFE, 0x7FFFFFFFFFFFFFFF)]
for i, (a, b) in enumerate(GCDS):
    add(Scenario(name="u.gcd.%d" % i, function=0x39A8, args=(a, b), note="Euclid's loop through both order branches and both zero returns"))

for i, v in enumerate([0, 0x000004, 0x00000901, 0x0000_0B20, 0xFFFFFFFF, M64]):
    add(Scenario(name="u.prid.%d" % i, function=0x39F8, cp0={(15, 0): v}, note="coprocessor 0 register 15 returned"))
add(Scenario(name="u.fir.0", function=0x3A04, note="floating-point control register 0 returned (the model's own)"))

# Floating-point register accessors: a setter writes its register and the scenario compares it afterwards, a getter returns what the register held.
SETTERS = {0x3A14: 0, 0x3AA4: 4, 0x3AC8: 5, 0x3AEC: 6, 0x3B04: 7, 0x3B38: 14, 0x3B44: 15}
GETTERS = {0x3A20: 0, 0x3A8C: 4, 0x3AB0: 4, 0x3AD4: 5, 0x3AE0: 6, 0x3AF8: 7}
for fn, n in SETTERS.items():
    for i, v in enumerate(WORDS[:6]):
        add(Scenario(name="u.set_f%d.%05x.%d" % (n, fn, i), function=fn, args=(v,), ret_bits=0, fout=(n,), note="$f%d written from the argument" % n))
for fn, n in GETTERS.items():
    for i, v in enumerate(WORDS[:6]):
        add(Scenario(name="u.get_f%d.%05x.%d" % (n, fn, i), function=fn, regs={"f%d" % n: v}, note="$f%d returned" % n))

for fn in (0x3A98, 0x3ABC):
    add(Scenario(name="u.baud.%05x" % fn, function=fn, note="9600 returned"))

# 0x3a44 sets or clears bit 16 of $f0 by its flag and returns the new value; the other bits must survive.
for i, (flag, f0) in enumerate(itertools.product((0, 1, 2, M64), (0, 0x10000, M64, 0xFFFFFFFFFFFEFFFF, 0x123456789ABCDEF0, 0x8000000000000000))):
    add(Scenario(name="u.f0_bit16.%d" % i, function=0x3A44, args=(flag,), regs={"f0": f0}, fout=(0,), note="bit 16 of $f0 follows the flag, the others are kept"))

# The stack and global pointer moves sit in the delay slot of the return.
for i, v in enumerate([STACK_TOP - 0x100, 0x1234, M64, 0]):
    add(Scenario(name="u.set_sp.%d" % i, function=0x3B10, args=(v,), ret_bits=0, note="$sp = the argument as the routine returns"))
    add(Scenario(name="u.set_gp.%d" % i, function=0x3B20, args=(v,), ret_bits=0, note="$gp = the argument as the routine returns"))
    add(Scenario(name="u.get_gp.%d" % i, function=0x3B28, regs={"gp": v}, note="$gp returned"))
add(Scenario(name="u.get_sp.0", function=0x3B18, note="$sp returned"))
add(Scenario(name="u.get_ra.0", function=0x3B30, note="$ra returned: the caller's return address"))
# ---- package o: 24 routines of node heap and record helpers (flash 0x47c98-0x5b2c8). Records live in node 0's window (address bits 39:33 zero),
# which the model backs with RAM, so the node-relative links the routines follow land in it.

NB = 0x9600000000000000
NODE_RAM = [(NB + (n << 33) + lo, NB + (n << 33) + hi) for n in (0, 1) for lo, hi in ((0, 0x1010000), (0x3000000, 0x3002000))]
CTX, FLAGW, CNTW, SPW, TABLE = BUF + 0x4000, BUF + 0x2000, BUF + 0x2010, BUF + 0x2020, BUF + 0x6000
O_SEEDS = {}


def o_scenario(function, seed, callees, name="", **kw):
    s = j_scenario(function, seed, callees, name=name or "pk_o.%05x.s%d" % (function, seed), **kw)
    s.ram = RAM + NODE_RAM
    s.same_count = True
    s.out = s.out + [(BUF + 0x400, 0x100)]
    return s


def o_gp(r, flag=None, cnt=None, sp=None, magic=None):
    """The global pointer table's slots these routines read: the pointers to a context, a flag, a class count and a word, and a magic doubleword."""
    out = [(GP - 28960, dword(CTX)), (GP - 32072, dword(FLAGW)), (GP - 28880, dword(CNTW)), (GP - 28936, dword(SPW))]
    if flag is not None:
        out.append((FLAGW, dword(flag)))
    if cnt is not None:
        out.append((CNTW, word(cnt)))
    if sp is not None:
        out.append((SPW, word(sp)))
    if magic is not None:
        out.append((GP - 32024, dword(magic)))
    return out


def records(base, kinds, r, rec=1024):
    """`len(kinds)` 1,024-byte records at `base` (count at +8), each with the kind byte, a random index, flag word and flag halfword from small pools."""
    out = [(base + 8, word(len(kinds)))]
    for k, kind in enumerate(kinds):
        b = base + k * rec
        out += [(b + 32, bytes([kind])), (b + 36, word(r.choice((0, 0x10000, 0x10000000, 0x10010000, 0x20000, 5, 0xFFFFFFFF)))),
                (b + 38, bytes([r.choice((0, 1, 2, 3, 0x10, 0x11, 0x12, 0x21)), r.choice((0, 1, 2, 3, 0x10, 0x11, 0x12))])),
                (b + 40, bytes([r.choice((0, 0, 1, 3, 0x80, 0xFB))])), (b + 41, bytes([r.choice((0, 3, 5, 6, 9))])),
                (b + 193, bytes([r.getrandbits(8)]))]
    return out


def seeded_o(function, seeds, callees, **kw):
    for s in seeds:
        add(o_scenario(function, s, callees, **kw))


seeded_o(0x47C98, (0, 1, 2, 3), (0x47B04,))
seeded_o(0x49C90, (0, 1), (), args=lambda r: (BUF + 0x100, BUF + 0x420), init=lambda r: [(BUF + 0x100, bytes(r.getrandbits(8) for _ in range(10))), (BUF + 0x420, b"\xAA" * 16)])
seeded_o(0x4F4D4, (0, 1), (), args=lambda r: (BUF + 0x400, r.choice((0, 1, 0x1234, 0xFFFF, 0x12345))))
seeded_o(0x4FD38, (0, 1, 2), (), args=lambda r: (BUF + 0x400, r.choice((0, 1, 0x7F, 0x80, 0x1234))),
         init=lambda r: [(BUF + 0x400 + 8 * k, dword(r.getrandbits(64))) for k in range(3)])
seeded_o(0x531F4, (0, 1, 2, 3), (), args=lambda r: (BUF + 0x400, r.choice((0, 3, 7, 8, 13, 0x1_0000_0002))), init=lambda r: [(BUF + 0x400 + 284 + 64 * k, word(0x5A5A5A5A + k)) for k in range(8)])
seeded_o(0x53290, (0, 1, 2, 3, 4), (), args=lambda r: (BUF + 0x400, r.choice((8, 9, 15, 16, 31, 0, 40))), init=lambda r: [(BUF + 0x400 + 124 + 4 * k, word(r.getrandbits(32))) for k in range(24)])

# 0x50b14: the counter goes to one of four texts; the first two guards leave without touching it.
CASES = [(a, c, 1, 1) for a, c in itertools.product((0, 5), (0, 1, 2, 3, 6, -1, -2, -3, -6))] + [(0, 3, 0, 1), (0, 3, 1, 0)]
for i, (a0, ctr, flag, allow) in enumerate(CASES):
    add(o_scenario(0x50B14, i, (0x680CC,), args=lambda r, a=a0: (a,), over={0x68F64: allow}, name="pk_o.50b14.%d" % i,
                   init=lambda r, c=ctr, f=flag: o_gp(r, flag=f) + [(CTX + 5416, word(c))]))

for i, v in enumerate((0, 1, 5, 0xFFFF)):
    add(o_scenario(0x50CC4, i, (), over={0x3A38: BUF + 0x400, 0x300000: v}, name="pk_o.50cc4.%d" % i,
                   init=lambda r: [(BUF + 0x408, dword(PTR))]))

# 0x52be0: a record's parent (the halfword link at +48) decides bit 1 of the byte at +51.
for i, (link, pkind, pa, pb, mine, stub) in enumerate(itertools.product((-1, 1), (1, 2, 0), (5, 6), (5, 7), (5,), (0, 1))):
    base = TABLE
    add(o_scenario(0x52BE0, i, (), over={0x52B58: stub}, args=lambda r: (base, 0), name="pk_o.52be0.%d" % i,
                   init=lambda r, l=link, k=pkind, a=pa, b=pb, m=mine: [(base + 48, struct.pack(">h", l)), (base + 40, bytes([m])), (base + 51, bytes([r.getrandbits(8)])),
                                                                        (base + 1024 + 32, bytes([k])), (base + 1024 + 40, bytes([a])), (base + 1024 + 193, bytes([b]))]))

# 0x5306c: a memo table of 1,024 doublewords at +7248 of the context, made on first use; (a1, a2, a3) and the table's entry pick the path.
TABPTR = NB + 0x3000000
for i, (a1, a2, a3, have, entry, flag) in enumerate(itertools.product((0, 3), (0, 1, 7, 2000), (0, 2), (0, 1), (-1, 0x77), (0, 1))):
    if (a1 or a3) and (entry != -1 or flag) or a2 >= 1024 and entry != -1 or a2 < 1024 and flag or not have and (entry != -1 or flag):
        continue
    add(o_scenario(0x5306C, i, (0x20AD0, 0x67D4C), over={0x6B5D0: 0}, args=lambda r, a=a1, b=a2, c=a3: (BUF + 0x500, a, b, c), name="pk_o.5306c.%d" % i,
                   init=lambda r, h=have, e=entry, f=flag, b=a2: o_gp(r, sp=f) + [(CTX + 7248, dword(TABPTR if h else 0))] + [(TABPTR + 8 * b, dword(e))] * (b < 1024)))

# 0x533e4 and 0x534b0: 24-byte entries at +328 of the base, -1 in the first word for an unused one.
ENT = BUF + 0x3000
for i, (idx, used, ready, ticks) in enumerate(itertools.product((0, 2), (1, 0), (0, 1), (0, 4))):
    if not used and (ready or ticks):
        continue
    add(o_scenario(0x533E4, i, (0xDED0, 0xDDE4), over={0x6B73C: list(range(100, 140))}, args=lambda r, x=idx, t=ticks: (ENT, x, 0x11, 0x22, t), name="pk_o.533e4.%d" % i,
                   init=lambda r, x=idx, u=used, d=ready: [(ENT + 24 * x + 328, word(5 if u else -1)), (ENT + 24 * x + 336, word(d))]))
for i, (idx, used, res, want) in enumerate(itertools.product((-1, 0, 5, 23, 24), (1, 0), (0, 3, -2, 9), (0, 5))):
    if idx not in (0, 5) and (res != 0 or want != 0 or not used) or not used and (res or want):
        continue
    add(o_scenario(0x534B0, i, (), over={0x0EC04: res}, args=lambda r, x=idx, w=want: (ENT, x, 0x33, w), name="pk_o.534b0.%d" % i,
                   init=lambda r, x=idx, u=used: [(ENT + 24 * x + 328, word(5 if u else -1))] * (0 <= x < 24)))

# The node heap: a header at the offset held at +0x2048 of the node's window, four pools of (limit, top) words after the header's +12 offset.
HDR = 0x1000
MAGIC = 0x1234567890ABCDEF


def heap(r, tops=(0x100, 0x200, 0x300, 0x400), limit=0x10000, magic=MAGIC, node=0):
    nb = NB + (node << 33)
    pools = 0x40
    out = [(nb + 0x2048, dword(HDR)), (nb + HDR, dword(MAGIC if magic is None else magic)), (nb + HDR + 12, word(pools)), (nb + HDR + 16, word(0x30))]
    for k, t in enumerate(tops):
        out += [(nb + HDR + pools + 12 * k + 4, word(limit)), (nb + HDR + pools + 12 * k + 8, word(t))]
    return out


for i, (node, pool, size, limit, magic) in enumerate(itertools.product((0, 1, -1), (0, 1, 2, 3, 4), (1, 8, 100), (0x10000, 0x120), (MAGIC, 0))):
    if node != 0 and (pool not in (0, 3) or size != 8 or limit != 0x10000 or magic == 0) or pool == 4 and (size != 8 or limit != 0x10000 or magic == 0):
        continue
    add(o_scenario(0x53FB0, i, (0x680CC,), over={0x6B5D0: 1}, args=lambda r, n=node, p=pool, s=size: (n & M64, p, s), name="pk_o.53fb0.%d" % i,
                   init=lambda r, n=node, lim=limit, m=magic: o_gp(r, magic=MAGIC) + heap(r, limit=lim, magic=m, node=1 if n == -1 else n)))
for i, (node, pool) in enumerate(itertools.product((0, 1), (0, 1, 2, 3))):
    add(o_scenario(0x54BB0, i, (), args=lambda r, n=node: (n,), name="pk_o.54bb0.%d" % i,
                   init=lambda r, n=node: o_gp(r, magic=MAGIC) + [(NB + (n << 33) + 0x2048, dword(HDR)), (NB + (n << 33) + 0x2048 + 16, dword(0x4000)), (NB + (n << 33) + 0x2198, dword(0x2000 << 14))]))
for i, a0 in enumerate((0, 1, 2, 3, M64)):
    add(o_scenario(0x54B54, i, (0x680CC,), args=lambda r, a=a0: (a,), init=lambda r: o_gp(r), name="pk_o.54b54.%d" % i))

# 0x5442c: a chain of records, each with the type at +5 and a 32-bit link to the next at +0 (within the node).
CH = [NB + 0x1000, NB + 0x1100, NB + 0x1200]
for i, (head, kind) in enumerate(itertools.product((0, 1), (7, 8, 9, 0x30))):
    add(o_scenario(0x5442C, i, (), args=lambda r, h=head, k=kind: (CH[0] if h else 0, k), name="pk_o.5442c.%d" % i,
                   init=lambda r: [(CH[0], word(0x1100)), (CH[0] + 5, b"\x07"), (CH[1], word(0x1200)), (CH[1] + 5, b"\x08"), (CH[2], word(0)), (CH[2] + 5, b"\x09")]))

import scenarios_ip35_x02  # noqa: E402,F401  (package x02, in its own file)

# ---- package x03: floating-point registers 18 to 24 and coprocessor 0 registers 1 to 12 and 14 read back

for fn, n in zip((0x3BEC, 0x3BF8, 0x3C04, 0x3C10, 0x3C1C, 0x3C28, 0x3C34), range(18, 25)):
    for i, v in enumerate(WORDS):
        add(Scenario(name="x03.get_f%d.%d" % (n, i), function=fn, regs={"f%d" % n: v}, note="$f%d returned whole" % n))

CP0_READS = dict(zip((0x3C70, 0x3C78, 0x3C80, 0x3C88, 0x3C90, 0x3C98, 0x3CA0, 0x3CA8, 0x3CB0, 0x3CB8, 0x3CC0, 0x3CC8, 0x3CD8), (1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14)))
for fn, n in CP0_READS.items():
    for i, v in enumerate(WORDS):
        add(Scenario(name="x03.get_cp0_%d.%d" % (n, i), function=fn, cp0={(n, 0): v}, note="coprocessor 0 register %d returned in 64 bits" % n))

# ---- package new-05: 20 coprocessor 0 doubleword write routines (0x3db8-0x3e50), one per register 5 to 24. The harness logs each move as a CP0 request, so a
# wrong register number, source register or width shows in the trace.
for r in range(5, 25):
    fn = 0x3DB8 + (r - 5) * 8
    for i, (junk, v) in enumerate([(0, 0), (M64, 1), (0x1234, 0x12345678), (7, 0x80000000), (0, 0xFFFFFFFF), (M64, 0x1_89ABCDEF), (5, M64)]):
        add(Scenario(name="x05.set_cp0_%d.%d" % (r, i), function=fn, args=(junk, v), ret_bits=0,
                     note="coprocessor 0 register %d written from the second argument as a doubleword; the first is ignored" % r))
import scenarios_ip35_router1  # noqa: E402,F401  (package router-1, in its own file)
import scenarios_ip35_flash_1  # noqa: E402,F401  (package ip35-flash-1, in its own file)
import scenarios_ip35_l1_2  # noqa: E402,F401  (package ip35-l1-2, in its own file)
import scenarios_ip35_klconfig_2  # noqa: E402,F401  (package klconfig-2, in its own file)
import scenarios_ip35_router_2  # noqa: E402,F401  (package router-2, in its own file)
import scenarios_ip35_decompress_1  # noqa: E402,F401  (package decompress-1, in its own file)
import scenarios_ip35_util_1  # noqa: E402,F401  (package util-1, in its own file)
import scenarios_ip35_cache_h1  # noqa: E402,F401  (package ip35-cache-h1, in its own file)
import scenarios_ip35_small_r7  # noqa: E402,F401  (package ip35-small-r7, in its own file)
import scenarios_ip35_l1_r6  # noqa: E402,F401  (package ip35-l1-r6, in its own file)
import scenarios_ip35_uart_1  # noqa: E402,F401  (package uart-1, in its own file)
import scenarios_ip35_hub_1  # noqa: E402,F401  (package hub-1, in its own file)
import scenarios_ip35_monitor_2  # noqa: E402,F401  (package monitor-2, in its own file)
import scenarios_ip35_unknown_r5  # noqa: E402,F401  (package ip35-unknown-r5, in its own file)
import scenarios_ip35_router_r5  # noqa: E402,F401  (package ip35-router-r5, in its own file)
import scenarios_ip35_error_report_r5  # noqa: E402,F401  (package ip35-error_report-r5, in its own file)
import scenarios_ip35_reset_r5  # noqa: E402,F401  (package reset-r5, in its own file)
import scenarios_ip35_reset_h1  # noqa: E402,F401  (package reset-h1, in its own file)
import scenarios_ip35_diag_r5  # noqa: E402,F401  (package diag-r5, in its own file)
import scenarios_ip35_monitor_r5  # noqa: E402,F401  (package monitor-r5, in its own file)
import scenarios_ip35_cpu_r5  # noqa: E402,F401  (package cpu-r5, in its own file)
import scenarios_ip35_klconfig_r5  # noqa: E402,F401  (package ip35-klconfig-r5, in its own file)
import scenarios_ip35_memory_r5  # noqa: E402,F401  (package ip35-memory-r5, in its own file)
import scenarios_ip35_cache_r5  # noqa: E402,F401  (package ip35-cache-r5, in its own file)
import scenarios_ip35_unknown_r6  # noqa: E402,F401  (package ip35-unknown-r6, in its own file)
import scenarios_ip35_monitor_r6  # noqa: E402,F401  (package ip35-monitor-r6, in its own file)
import scenarios_ip35_router_r6  # noqa: E402,F401  (package ip35-router-r6, in its own file)
import scenarios_ip35_cpu_r6  # noqa: E402,F401  (package ip35-cpu-r6, in its own file)
import scenarios_ip35_cpu_r7  # noqa: E402,F401  (package ip35-cpu-r7, in its own file)
import scenarios_ip35_klconfig_r6  # noqa: E402,F401  (package ip35-klconfig-r6, in its own file)
import scenarios_ip35_error_report_r6  # noqa: E402,F401  (package ip35-error_report-r6, in its own file)
import scenarios_ip35_memory_r6  # noqa: E402,F401  (package ip35-memory-r6, in its own file)
import scenarios_ip35_boot_r6  # noqa: E402,F401  (package ip35-boot-r6, in its own file)
import scenarios_ip35_environment_r6  # noqa: E402,F401  (package ip35-environment-r6, in its own file)
import scenarios_ip35_monitor_r7  # noqa: E402,F401  (package ip35-monitor-r7, in its own file)
import scenarios_ip35_router_r7  # noqa: E402,F401  (package ip35-router-r7, in its own file)
import scenarios_ip35_router_r8  # noqa: E402,F401  (package ip35-router-r8, in its own file)
import scenarios_ip35_klconfig_r7  # noqa: E402,F401  (package ip35-klconfig-r7, in its own file)
import scenarios_ip35_error_report_r7  # noqa: E402,F401  (package ip35-error_report-r7, in its own file)
import scenarios_ip35_memory_r7  # noqa: E402,F401  (package ip35-memory-r7, in its own file)
import scenarios_ip35_memory_r8  # noqa: E402,F401  (package ip35-memory-r8, in its own file)
import scenarios_ip35_baseio_r7  # noqa: E402,F401  (package ip35-baseio-r7, in its own file)
import scenarios_ip35_xtalk_r7  # noqa: E402,F401  (package ip35-xtalk-r7, in its own file)
import scenarios_ip35_ioc3_r7  # noqa: E402,F401  (package ip35-ioc3-r7, in its own file)
import scenarios_ip35_monitor_r8  # noqa: E402,F401  (package ip35-monitor-r8, in its own file)
import scenarios_ip35_cpu_r8  # noqa: E402,F401  (package ip35-cpu-r8, in its own file)
import scenarios_ip35_klconfig_r8  # noqa: E402,F401  (package ip35-klconfig-r8, in its own file)
import scenarios_ip35_error_report_r8  # noqa: E402,F401  (package ip35-error_report-r8, in its own file)
import scenarios_ip35_error_report_r9  # noqa: E402,F401  (package ip35-error_report-r9, in its own file)
import scenarios_ip35_error_report_r10  # noqa: E402,F401  (package ip35-error_report-r10, in its own file)
import scenarios_ip35_decompress_r8  # noqa: E402,F401  (package ip35-decompress-r8, in its own file)
import scenarios_ip35_leaf_r8  # noqa: E402,F401  (package ip35-leaf-r8, in its own file)
import scenarios_ip35_monitor_r9  # noqa: E402,F401  (package ip35-monitor-r9, in its own file)
import scenarios_ip35_router_r9  # noqa: E402,F401  (package ip35-router-r9, in its own file)
import scenarios_ip35_klconfig_r9  # noqa: E402,F401  (package ip35-klconfig-r9, in its own file)
import scenarios_ip35_cpu_r9  # noqa: E402,F401  (package ip35-cpu-r9, in its own file)
import scenarios_ip35_libc_r9  # noqa: E402,F401  (package ip35-libc-r9, in its own file)
import scenarios_ip35_unknown_r9  # noqa: E402,F401  (package ip35-unknown-r9, in its own file)
import scenarios_ip35_leaf_r9  # noqa: E402,F401  (package ip35-leaf-r9, in its own file)
import scenarios_ip35_leaf_r10  # noqa: E402,F401  (package ip35-leaf-r10, in its own file)
import scenarios_ip35_diag_r9  # noqa: E402,F401  (package ip35-diag-r9, in its own file)
import scenarios_ip35_monitor_r10  # noqa: E402,F401  (package ip35-monitor-r10, in its own file)
import scenarios_ip35_monitor_h1  # noqa: E402,F401  (package ip35-monitor-h1, in its own file)
import scenarios_ip35_router_r10  # noqa: E402,F401  (package ip35-router-r10, in its own file)
import scenarios_ip35_misca_r10  # noqa: E402,F401  (package ip35-misca-r10, in its own file)
import scenarios_ip35_miscb_r10  # noqa: E402,F401  (package ip35-miscb-r10, in its own file)
import scenarios_ip35_unknown_r10  # noqa: E402,F401  (package ip35-unknown-r10, in its own file)
import scenarios_ip35_unknown2_r10  # noqa: E402,F401  (package ip35-unknown2-r10, in its own file)
import scenarios_ip35_unknown_h1  # noqa: E402,F401  (package ip35-unknown-h1, in its own file)
import scenarios_ip35_router_h1  # noqa: E402,F401  (package ip35-router-h1, in its own file)
import scenarios_ip35_klconfig_h1  # noqa: E402,F401  (package ip35-klconfig-h1, in its own file)
import scenarios_ip35_l1_h1  # noqa: E402,F401  (package ip35-l1-h1, in its own file)
import scenarios_ip35_flash_h1  # noqa: E402,F401  (package ip35-flash-h1, in its own file)
import scenarios_ip35_boot_h1  # noqa: E402,F401  (package ip35-boot-h1, in its own file)
import scenarios_ip35_ovf  # noqa: E402,F401  (the overflow function 0x37c0c, in its own file)
