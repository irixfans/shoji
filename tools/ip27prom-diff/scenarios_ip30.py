"""Scenarios for the IP30 PROM rebuild (`run.py --machine ip30`), one group per work package.

Inputs are synthetic, from the specs (docs/research/specs/spec-ip30prom-*.md) and the rebuild's source; nothing of
SGI's is stored here. A scenario's `reach` events prove the stock run took the path it claims.
"""
import random

from harness import Scenario, Stub

ALL = []


def add(scn):
    ALL.append(scn)
    return scn


# ---- package a: the reset vector, its Status test, and the three cache-size readers

STATUS_SR, STATUS_NMI = 1 << 20, 1 << 19         # the soft-reset and NMI bits the reset code tests (Status 20:19)

for i, st in enumerate([0, STATUS_SR, STATUS_NMI, STATUS_SR | STATUS_NMI, 0x34410080, 0x34000000 | STATUS_SR | STATUS_NMI,
                        0xFFFFFFFF, 0xFFE7FFFF]):
    add(Scenario(
        name="a.reset_kind.%d" % i, function=0x3C0, ret_bits=0, cp0={(12, 0): st},
        stubs={0x3E0: Stub(stop=True, args=0), 0x634 + 0xDC: Stub(stop=True, args=0)},
        reach=(("MF", 12, 0),),
        note="Status bits 20:19 both set go to the NMI entry, anything else to the cold-reset code"))
add(Scenario(name="a.reset_vector.0", function=0x0, ret_bits=0, stubs={0x3C0: Stub(stop=True, args=0)},
             note="the reset vector jumps to the Status test"))

for name, fn, shift in (("secondary", 0x16EC0, 16), ("icache", 0x16EE0, 29), ("dcache", 0x16F04, 26)):
    rng = random.Random(shift)
    for field in range(8):
        for k in range(2):
            cfg = (field << shift) | (rng.getrandbits(32) & ~(7 << shift) & 0xFFFFFFFF)
            add(Scenario(name="a.%s_size.%d.%d" % (name, field, k), function=fn, cp0={(16, 0): cfg}, reach=(("MF", 16, 0),),
                         note="Config field %d at bit %d gives the size in bytes, the other bits ignored" % (field, shift)))


# ---- packages b to d: the helpers and leaf routines of the first slice (reset to the first console line)

BUF = 0xFFFFFFFF80100000                 # a RAM window for the string, table and structure routines
RAM = [(BUF, BUF + 0x10000)]
XK = 0x9000000000000000                  # uncached xkphys, the base of the PROM's device accesses
MASK32 = 0xFFFFFFFF


def words(n, seed):
    r = random.Random(seed)
    return [0, 1, MASK32, 0x80000000, 0x20, 0x78000, 0x4001] + [r.getrandbits(32) for _ in range(n)]


for name, fn, shift, base in (("scache_bytes", 0x4ADD0, 16, 19), ("icache_bytes", 0x4ADF0, 29, 12), ("dcache_bytes", 0x4AE14, 26, 12)):
    rng = random.Random(fn)
    for field in range(8):
        cfg = (field << shift) | (rng.getrandbits(32) & ~(7 << shift) & MASK32)
        add(Scenario(name="d.%s.%d" % (name, field), function=fn, cp0={(16, 0): cfg}, reach=(("MF", 16, 0),),
                     note="Config field %d at bit %d gives the size in bytes, the other bits ignored" % (field, shift)))

for i, v in enumerate(words(3, 30)):
    add(Scenario(name="d.ioc3_select.%d" % i, function=0x53ED4, ret_bits=32, dev={XK | 0x1F600028: v},
                 note="bits 18:15 of the IOC3 register cleared, bit 18 set, the rest kept, the old value returned"))
    add(Scenario(name="d.bridge_revision.%d" % i, function=0x5C09C, ret_bits=32, dev={XK | 0x18000004: v},
                 note="bits 31:28 of the word, as 0 to 15"))
    add(Scenario(name="d.ds1687_ack.%d" % i, function=0x53F0C, args=(v,), ret_bits=32, dev={XK | 0x1F6C0000: v},
                 note="the address port written 14, the data port read, the argument stored in the IOC3 register"))

for slot in (0, 3, 9):
    for bits in range(4):
        w316 = 0x20 if bits & 1 else 0xFFFFFFDF
        w276 = 0x80000000 if bits & 2 else 0x7FFFFFFF
        add(Scenario(name="d.slot_ready.%d.%d" % (slot, bits), function=0x6B098, args=(BUF, slot), ret_bits=32, ram=RAM,
                     init=[(BUF + (slot & 7) * 64 + 316, w316.to_bytes(4, "big")), (BUF + (slot & 7) * 64 + 276, w276.to_bytes(4, "big"))],
                     note="1 only when bit 5 of the word at +316 and bit 31 of the word at +276 are both set"))

add(Scenario(name="d.init_block_header.0", function=0x80A28, args=(BUF + 0x2000,), ret_bits=0, ram=RAM,
             init=[(BUF + 0x2000 + o, b"\xEE" * 8) for o in (0, 1792, 1800)],
             out=[(BUF + 0x2000, 8), (BUF + 0x2000 + 1792, 16)], note="two doublewords and a word stored"))

CLASS = bytes(0x04 if 0x30 <= c <= 0x39 else 0x01 for c in range(256))
for c in (0x30, 0x39, 0x2F, 0x3A, 0x41, 0x46, 0x47, 0x40, 0x5B, 0x61, 0x66, 0x67, 0x60, 0x7B, 0x00, 0xFF):
    for hex_ok in (0, 1):
        add(Scenario(name="d.digit_value.%02x.%d" % (c, hex_ok), function=0x8E568, args=(c, hex_ok), ret_bits=32,
                     patch=[(0xD5A38 + 1 + i, bytes([x])) for i, x in enumerate(CLASS)],
                     note="digit value from the character table's class bit 2; letters A-F, a-f only when hex is set; else 999999"))

for i, (a, b) in enumerate([(b"", b""), (b"abc", b""), (b"", b"abc"), (b"abc", b"def"), (b"x" * 40, b"y" * 3)]):
    add(Scenario(name="d.str_cat.%d" % i, function=0x8F888, args=(BUF, BUF + 0x400), ret_bits=64, ram=RAM,
                 init=[(BUF, a + b"\0"), (BUF + 0x400, b + b"\0"), (BUF + 0x100, b"\xAA" * 200)],
                 out=[(BUF, len(a) + len(b) + 8)], note="the second string and its NUL appended to the first, dst returned"))
    add(Scenario(name="d.str_len.%d" % i, function=0x8F98C, args=(BUF,), ret_bits=32, ram=RAM,
                 init=[(BUF, a + b"\0")], note="the length"))

rng = random.Random(0x8FA18)
for i in range(60):
    hay = bytes(rng.choice(b"ab") for _ in range(rng.randrange(0, 14)))
    ned = bytes(rng.choice(b"ab") for _ in range(rng.randrange(0, 5)))
    add(Scenario(name="d.str_str.%d" % i, function=0x8FA18, args=(BUF, BUF + 0x400), ret_bits=64, ram=RAM,
                 init=[(BUF, hay + b"\0"), (BUF + 0x400, ned + b"\0")], note="the first occurrence, hay for an empty needle, 0 for none"))
add(Scenario(name="d.str_str.null_needle", function=0x8FA18, args=(BUF, 0), ret_bits=64, ram=RAM, init=[(BUF, b"abc\0")],
             note="a null needle returns the haystack"))

for flag, dev_word in (("zero", 0), ("set", 5)):
    add(Scenario(name="d.call_53a00.%s" % flag, function=0x52724, ret_bits=0, patch=[(0xC14D0, dev_word.to_bytes(4, "big"))],
                 stubs={0x53A00: 0, 0x5C030: 0}, note="fn_5c030 runs only when the word in the PROM's data is zero"))
add(Scenario(name="d.call_6dd44.0", function=0x6DE58, args=(0x11, 0x22), ret_bits=64, stubs={0x6DD44: 0x77},
             note="fn_6dd44 called with the table's address and the two arguments"))


# ---- package e: the Bridge and HEART set-up, UART, lookup, slot and cache-sweep routines

def aw(phys):
    return 0xA800000000000000 | phys                    # the cached window the PROM's globals sit in


GRAM = [(aw(0x20F00000), aw(0x20F40000))]
KS1 = 0xFFFFFFFFA0000000                                 # kseg1: HEART's registers at 0xaff1xxxx
BE = lambda v, n=4: (v & ((1 << (8 * n)) - 1)).to_bytes(n, "big")


def put(*chunks):
    """A stub that stores big-endian values (width, value) through its argument registers, one per register."""
    def f(m, a):
        for ptr, (n, v) in zip(a, chunks):
            m.model.write(ptr, BE(v, n))
        return 0
    return f


# 6b41c, 34944: the lookup buffer and the flag test on its first byte
LB = aw(0x20F2BF60)
for i, args in enumerate([(0x78, 1), (0, 0), (0xFFFFFFFF, 0x123456789)]):
    add(Scenario(name="e.lookup_buffer.%d" % i, function=0x6B41C, args=args, stubs={0x6B280: Stub(7, 3)}, ret_bits=64,
                 reach=(("CALL", "fn_6b280"),), note="fn_6b280 called with the two arguments and the buffer, the buffer returned"))
for i, (b, ptr) in enumerate([(b"1", LB), (b"y", LB), (b"0", LB), (b"Y", LB), (b"\0", LB), (b"1", 0)]):
    add(Scenario(name="e.value_not_yes.%d" % i, function=0x34944, ret_bits=64, stubs={0x6B41C: Stub(ptr, 2)}, ram=GRAM,
                 init=[(LB, b)], note="0 only for a value starting 1 or y; a null pointer counts as no"))

# 52c68: the slot byte, via the base's words at 268 and 308 + 8n
for i, (n, v) in enumerate([(0, 0x55), (3, 0x1FF), (7, 0xFFFFFFFF), (2, 0), (5, 0x80)]):
    add(Scenario(name="e.set_slot_byte.%d" % i, function=0x52C68, args=(BUF, n, v), ret_bits=0, ram=RAM,
                 init=[(BUF + 268, BE(0xFFFFFFFF)), (BUF + 308 + 8 * n, BE(0xA5A5A5A5))],
                 out=[(BUF + 256, 0x80)], note="bit n cleared and set again; the low byte of the word at +308+8n replaced"))

# 618e4, 61934, 62d3c: the register window and the id check
W = aw(0x20F268A8)
add(Scenario(name="e.call_6137c.0", function=0x618E4, args=(0x11, 0x22), ret_bits=64, ram=GRAM,
             init=[(W + 2120, BE(0x1FC00000, 8))], stubs={0x6137C: Stub(0x1234, 5)}, reach=(("CALL", "fn_6137c"),),
             note="fn_6137c called with 0x9090, the doubleword at +2120 ORed with the xkphys base, the two arguments and 0"))
add(Scenario(name="e.call_6137c.1", function=0x618E4, args=(0x11, 0x22), ret_bits=64, ram=GRAM,
             init=[(W + 2120, BE(0x1FE00000, 8))], stubs={0x6137C: Stub(5, 5)}, note="another window value"))
for i, (a, b) in enumerate([(0xB0, 0x66A8), (0xB0, 0), (0, 0x66A8), (0xB1, 0x66A8), (0xB0, 0x66A9)]):
    add(Scenario(name="e.ids_match.%d" % i, function=0x61934, ret_bits=64,
                 stubs={0x618E4: Stub(put((2, a), (2, b)), 2)}, note="1 only for the pair 0xb0, 0x66a8 (halfwords through the two pointers)"))
for i, rets in enumerate([[1], [0, 1], [0, 0]]):
    add(Scenario(name="e.find_flash_window.%d" % i, function=0x62D3C, ret_bits=32, ram=GRAM, out=[(W + 2120, 8)],
                 stubs={0x61934: Stub(rets, 0), 0x8BAB0: Stub(0, 3)}, note="window 0x1fc00000, then 0x1fe00000, then the error call; 1 once one answers, else 0"))

# 529e4, 74aa8, 53a00, 4d298: PROM counters and tables in RAM
C = aw(0x20F25228)
for i, v in enumerate([0, 5, 0xFFFFFFFF, 0x7FFFFFFF]):
    add(Scenario(name="e.bump_count.%d" % i, function=0x529E4, ret_bits=0, ram=GRAM, init=[(C, BE(v))], out=[(C, 4)],
                 stubs={0x52A38: Stub(lambda m, a: (m.model.write(C, BE(9)), 0)[1], 0)},
                 note="one added to the word, after fn_52a38 when it was zero"))
Q = aw(0x20F2D7D0)
add(Scenario(name="e.reset_queue.0", function=0x74AA8, ret_bits=0, ram=GRAM, init=[(Q, b"\xEE" * 0x340)], out=[(Q, 0x340)],
             stubs={0x87F08: Stub(0, 2)}, reach=(("CALL", "fn_87f08"),), note="fn_87f08(area, 800), then words 0,1,2,200 zeroed and word 3 set"))
for i, (n, ents) in enumerate([(0, []), (1, [0x1111]), (3, [0x11, 0x22, 0x33]), (-1, [5]), (2, [0xFFFFFFFFFFFFFFFF, 0x7])]):
    add(Scenario(name="e.call_each_539d4.%d" % i, function=0x53A00, ret_bits=0, ram=GRAM, stubs={0x539D4: Stub(0, 1)},
                 init=[(C + 72, BE(n))] + [(C + 8 + 8 * k, BE(e, 8)) for k, e in enumerate(ents)],
                 note="fn_539d4 on each of the first n doublewords of the table"))
for i, (x, y) in enumerate([(0, 0), (1, 0), (0, 1), (0x80000000, 5)]):
    add(Scenario(name="e.pending_check.%d" % i, function=0x4D298, ret_bits=64, ram=GRAM, stubs={0x8061C: Stub(0x55, 1)},
                 init=[(aw(0x20F318F8), BE(x)), (aw(0x20F2406C), BE(y))], note="0 when both words are zero, else fn_8061c(1)"))

# 50e80, 50ff0, 50dfc, 50d48: Bridge and HEART set-up
add(Scenario(name="e.bridge_setup.0", function=0x50E80, ret_bits=0, stubs={0x5B67C: Stub(0, 2), 0x50FF0: Stub(0, 1)},
             reach=(("DW", XK | 0x1F600034, 4, 3),), note="five calls and the word written to 0x1f600034, in SGI's order"))
for i, a0 in enumerate([0, 1, 2, 0xFFFFFFFF, 7]):
    add(Scenario(name="e.set_pair_state.%d" % i, function=0x50FF0, args=(a0,), ret_bits=0,
                 reach=(("DW", XK | 0x1F600040, 4),), note="the two words at 0x1f600040 and 0x1f600044 written 0,0 / 1,0 / 0,1"))
IDX = aw(0x20F25188 + 4)
for i, (idx, v) in enumerate([(0, 0xFFFFFFFFFFFFFFFF), (3, 0x200_0000_0000), (1, 0)]):
    reg = KS1 + 0x0FF10000 + 8 * idx
    add(Scenario(name="e.clear_int_bit.%d" % i, function=0x50DFC, ret_bits=0, ram=GRAM, init=[(IDX, BE(idx))],
                 dev={reg: v}, stubs={0x53F50: Stub(0x1FFF, 0), 0x53F60: Stub(0, 1), 0x52CAC: Stub(0, 2)},
                 reach=(("DW", reg, 8),), note="Status-style value masked, then bit 41 of the indexed HEART doubleword cleared"))
    add(Scenario(name="e.bridge_enable.%d" % (2 * i), function=0x50D48, ret_bits=0, ram=GRAM, init=[(IDX, BE(idx))],
                 dev={reg: v}, stubs={0x52C68: Stub(0, 3), 0x5C09C: Stub(1, 0), 0x53F50: Stub(0x40, 0), 0x53F60: Stub(0, 1)},
                 reach=(("DW", reg, 8),), note="bit 41 set; the revision under 2 takes the first branch"))
    add(Scenario(name="e.bridge_enable.%d" % (2 * i + 1), function=0x50D48, ret_bits=0, ram=GRAM, init=[(IDX, BE(idx))],
                 dev={reg: v}, stubs={0x52C68: Stub(0, 3), 0x5C09C: Stub(2 + i, 0), 0x53F50: Stub(0x40, 0), 0x53F60: Stub(0, 1)},
                 note="the revision 2 or more writes slot 7 first"))
for i, (h40, h30, b60) in enumerate([(0x10000, 0x5A5A, 0x1234567890), (0, 0x5A5A, 0), (0x10000, 0, 7), (0xFFFF, 0, 0), (0xFFFF0000, 3, 9)]):
    add(Scenario(name="e.ack_heart_sources.%d" % i, function=0x5C030, ret_bits=0, stubs={0x58100: Stub(0, 0)},
                 dev={KS1 + 0x0FF10040: h40, KS1 + 0x0FF10030: h30, XK | 0x18000060: b60},
                 note="bit 16 of the first register gates the bridge acknowledge; a nonzero second register is copied on"))

# 6c8f0, 6c874, 6c760, 6d28c, 6d320: bit gathering, CRC and hex output
for i, rets in enumerate([[1, 0, 1, 1, 0, 0, 1, 0], [0] * 8, [1, 1, -1], [-5], [0x80000000, 2, 3, 4, 5, 6, 7, 8], [-1 & MASK32] * 8]):
    add(Scenario(name="e.gather_bits.%d" % i, function=0x6C8F0, args=(0x1234,), ret_bits=64,
                 stubs={0x6C848: Stub([r & 0xFFFFFFFFFFFFFFFF for r in rets], 1)},
                 note="eight calls, result i shifted left by i and ORed; a negative result ends it and is returned"))
for i, (rets, a1) in enumerate([([0] * 8, 0xA5), ([0, 0, 0, -3], 0xFF), ([-1], 0), ([0] * 8, 0x1FF), ([5] * 8, 0x80)]):
    add(Scenario(name="e.write_bits.%d" % i, function=0x6C874, args=(0x77, a1), ret_bits=64,
                 stubs={0x6C808: Stub([r & 0xFFFFFFFFFFFFFFFF for r in rets], 2)},
                 note="fn_6c808 called per bit of the low byte; the first negative result is returned, else 0"))
rng = random.Random(0x6C760)
for i in range(24):
    byte, crc = rng.getrandbits(8) if i > 3 else (0, 0xFF, 0x100, 0)[i], rng.getrandbits(16) if i > 3 else (0, 0xFFFF, 0x8001, 1)[i]
    add(Scenario(name="e.crc16_step.%d" % i, function=0x6C760, args=(byte, BUF), ret_bits=0, ram=RAM, init=[(BUF, BE(crc, 2))],
                 out=[(BUF, 2)], note="the halfword stored after each change: shifted, xored with 0xc001 on odd parity, then the final value"))
for i, v in enumerate([0, 0xF, 0x10, 0x5A, 0xFF, 0xAB, 0x1234, 0xFFFFFFFF, 0x7, 0x80]):
    add(Scenario(name="e.hex_pair.%d" % i, function=0x6D28C, args=(BUF, v), ret_bits=0, ram=RAM, init=[(BUF, b"\xEE" * 4)],
                 out=[(BUF, 4)], note="the two digit characters of the byte's nibbles, high first"))
for i, (n, ln) in enumerate([(0, 3), (1, 0), (4, 2), (2, 7)]):
    add(Scenario(name="e.append_hex.%d" % i, function=0x6D320, args=(BUF, BUF + 0x400, n), ret_bits=0, ram=RAM,
                 stubs={0x8F98C: Stub(ln, 1), 0x6D28C: Stub(0, 2)}, init=[(BUF + 0x400, bytes(range(1, 9))), (BUF, b"\xEE" * 64)],
                 out=[(BUF, 64)], note="fn_6d28c per source byte at the end of the string, the NUL after the last pair"))

# 6abac, 6b0d4, 6aaf8, 6b200: slot tables
rng = random.Random(0x6ABAC)
for i in range(4):
    init = [(BUF + 268 + 64 * s, BE(rng.getrandbits(32))) for s in range(8)] + \
           [(BUF + 300 + 64 * s, BE(rng.choice([0, 0x80000000, 0x7FFFFFFF, rng.getrandbits(32)]))) for s in range(8)] + \
           [(BUF + 36, BE(0xEEEEEEEE)), (BUF + 52, BE(0xEEEEEEEE)), (BUF + 60, BE(0xEEEEEEEE)), (BUF + 284, BE(1)), (BUF + 292, BE(1))]
    add(Scenario(name="e.init_slots.%d" % i, function=0x6ABAC, args=(BUF,), ret_bits=0, ram=RAM, init=init, out=[(BUF, 0x300)],
                 note="three header words, then each slot's word at 268 rebuilt from bit 31 of its word at 300"))
for i, (ready, answers, slot) in enumerate([(0, [], 3), (1, [1], 3), (1, [0, 1], 9), (1, [0, 0, 1], 0), (1, [0, 0, 0], 5)]):
    add(Scenario(name="e.probe_slot.%d" % i, function=0x6B0D4, args=(BUF, slot), ret_bits=64, ram=RAM, stubs={0x6B098: Stub(ready, 2),
                 0x71414: Stub(answers or [0], 2)}, init=[(BUF + 268 + 64 * (slot & 7), BE(0xFFFFFFFF))],
                 out=[(BUF + 268 + 64 * (slot & 7), 4)], note="three probes of the slot's window; an answer clears bits of word 67 and returns 0"))
for i, (p1, q1, f) in enumerate([(0, 0xC001000, 7), (0x10000000, 0xC002000, 9), (0x30000000, 0xC001000, 1), (0xFFFFFFFF, 0xC002000, 2),
                                 (0x2000, 0x12345000, 3), (0x2000, 0, 0xFFFF)]):
    add(Scenario(name="e.update_class.%d" % i, function=0x6AAF8, args=(BUF, f, BUF + 0x200), ret_bits=0, ram=RAM,
                 stubs={0x6AAC4: Stub(0, 3), 0x529E4: Stub(0, 1)},
                 init=[(BUF + 4, BE(p1)), (BUF + 0x204, BE(q1)), (BUF + 0x200 + 36, BE(0xFFFF0FF0 ^ f))], out=[(BUF + 0x200, 0x40)],
                 note="word 9 of q rebuilt from the class of p, then fn_6aac4 and fn_529e4 by q's code"))
for i, (flag, seedb) in enumerate([(5, 1), (0, 2), (0xFFFFFFFF, 3)]):
    rg = random.Random(seedb)
    add(Scenario(name="e.checksum_240.%d" % i, function=0x6B200, ret_bits=64, ram=GRAM, stubs={0x6B280: Stub(0, 3)},
                 init=[(LB - 0x100 + 2, bytes(rg.getrandbits(8) for _ in range(240))), (LB - 0x100 + 248, BE(flag))],
                 note="a rotating byte checksum of 240 bytes starting 0xa5; fn_6b280 first when the word at +248 is zero"))

# 6b760, 6167c, 33838, 52ea8, 6dd44, 5e4f8: stores, a range test and call chains
add(Scenario(name="e.store_four_words.0", function=0x6B760, ret_bits=0,
             stubs={0x61D6C: Stub(lambda m, a: 0xAA00 + a[0], 1),
                    0x6B45C: Stub(0, 3, view=lambda m, a: (a[0], a[1], int.from_bytes(m.model.read(a[2], 4), "big")))},
             reach=(("CALL", "fn_6b45c", 116, 4, 0),), note="fn_61d6c(0, 3, 15) results stored through fn_6b45c at 104, 108, 112, then 0 at 116"))
for i, v in enumerate([0xA800000000000000, 0xA7FFFFFFFFFFFFFF, 0xA800010000000000, 0xA80000FFFFFFFFFF, 0xFFFFFFFF80000000,
                       0xFFFFFFFF7FFFFFFF, 0xFFFFFFFF9FFFFFFF, 0xFFFFFFFFA0000000, 0, 0xFFFFFFFFFFFFFFFF, 0x9000000000000000]):
    add(Scenario(name="e.address_in_window.%d" % i, function=0x6167C, ret_bits=64, stubs={0x88230: Stub(v, 0)},
                 note="1 inside the 0xa8 window's first terabyte or kseg0, else 0"))
for i, w in enumerate([0, 0x12345678, 0x80000001]):
    add(Scenario(name="e.init_xfer_block.%d" % i, function=0x33838, ret_bits=0, ram=GRAM + [(aw(0), aw(0x1000))], init=[(aw(0x20F2518C), BE(w))],
                 out=[(aw(0x400), 0x40)], note="XFER, zeros, and the sign-extended word at +16, stored in SGI's order"))
for i, (rc, p268) in enumerate([(0, 0x12345678), (1, 0xFFFFFFFF), (0xFFFFFFFF, 0)]):
    add(Scenario(name="e.probe_with_flag.%d" % i, function=0x52EA8, args=(BUF, 0x55), ret_bits=64, ram=RAM,
                 stubs={0x71270: Stub(lambda m, a, rc=rc: (m.model.write(a[2], BE(0x89ABCDEF)), rc)[1], 3)},
                 init=[(BUF + 268, BE(p268))], out=[(BUF + 268, 4)], reach=(("W", BUF + 268, 4, p268 | 0x800),),
                 note="bit 11 set around fn_71270; the word it stored returned if it succeeded, else 0; word 67 restored"))
for i, (r1, r2) in enumerate([(-1, [0]), (0, [3]), (5, [0, 0, 9]), (0, [0, 2])]):
    add(Scenario(name="e.run_to_done.%d" % i, function=0x6DD44, args=(0x11, 0x22, BUF + 0x100), ret_bits=64, ram=RAM,
                 stubs={0x6CB40: Stub(r1 & 0xFFFFFFFFFFFFFFFF, 3), 0x6D868: Stub(r2, 2)}, init=[(BUF + 0x100, b"\xAA" * 4)],
                 out=[(BUF + 0x100, 4)], note="the byte cleared, fn_6cb40, then fn_6d868 repeated until nonzero unless the first was negative"))
TAB = [0x11111111, 0x22222222, 0xFFFFFFFF, 0x44444444, 0x55555555, 0x66666666, 0x77777777, 0x88888888]
for i, (a0, r) in enumerate([(0, 0x11111111), (0x1234, 0x11111111), (0x1234, 0x88888888), (0x1234, 0xFFFFFFFFFFFFFFFF),
                             (0x1234, 0xFFFFFFFF), (0x1234, 0x99), (0x1234, 0x44444444)]):
    add(Scenario(name="e.pick_known.%d" % i, function=0x5E4F8, args=(a0,), ret_bits=64, stubs={0x8EB20: Stub(r, 1)},
                 patch=[(0xC73E8 + 4 * k, BE(w)) for k, w in enumerate(TAB)],
                 note="0 for a null argument; the argument when fn_8eb20's result is one of the eight words (full-register compare); else a fixed address"))

# 31d70, 31e00: cache sweeps over half of a cache's size
for i, size in enumerate([0x40, 0x100, 0x400, 0x2000]):
    add(Scenario(name="e.sweep_dcache.%d" % i, function=0x31D70, ret_bits=0, stubs={0x4AE14: Stub(size, 0)}, reach=(("C", 0x1D),),
                 note="CP0 28, 29 and 26 zeroed, 16 cache operations per 32 bytes over half the size from the RAM base"))
    add(Scenario(name="e.sweep_scache.%d" % i, function=0x31E00, ret_bits=0, stubs={0x4ADD0: Stub(size * 4, 0)}, reach=(("C", 0x1F),),
                 note="the same with operation 0x1f, 128-byte steps"))

# 5e800, 5e890: UART output and set-up, the pointer to the UART in the PROM's own table
UART = XK | 0x1F620170
UPTR = [(0xC73D8, BE(UART, 8))]
for i, (flag, st, c) in enumerate([(1, [0x20], 0x41), (1, [0, 0, 0x20], 0x1FF), (0, [0x20], 0x0A), (1, [0x00, 0xFF], 0)]):
    add(Scenario(name="e.uart_putc.%d" % i, function=0x5E800, args=(c,), ret_bits=0, ram=GRAM, patch=UPTR, stubs={0x5DC04: Stub(0, 1)},
                 init=[(aw(0x20F26898), BE(flag))], dev={UART + 5: st}, reach=(("DW", UART, 1),),
                 note="status bit 5 awaited, then the byte stored; fn_5dc04(0) first when the flag word is zero"))
for i, (n, rc, st) in enumerate([(0, 0x0C, [0, 0x40]), (1, 0x1234, [0x40]), (2, 0, [0x40]), (0, 0xFFFFFFFFFFFFFFFF, [0x40])]):
    ent = aw(0x20F25FC8 + 1072 * n)
    add(Scenario(name="e.uart_setup.%d" % i, function=0x5E890, args=(n,), ret_bits=0, ram=GRAM, stubs={0x5E494: Stub(rc, 1)},
                 init=[(ent, BE(UART, 8)), (ent + 8, BE(9600)), (ent + 24, b"\xEE" * 16)], dev={UART + 5: st}, out=[(ent, 64)],
                 note="status bit 6 awaited, the divisor and line set-up written when fn_5e494 gives a positive value"))

# 86034: the table walk
TB = BUF + 0x1000
for i, (ptr, ents, rets) in enumerate([(0, [], [0]), (TB, [0], [0]), (TB, [0x11, 0x22, 0x33, 0], [0, 0, 0]), (TB, [0x11, 0x22, 0x33, 0], [0, 7]),
                                      (TB, [0x11, 0x22], [5])]):
    add(Scenario(name="e.call_table_entries.%d" % i, function=0x86034, args=(0xABC,), ret_bits=64, ram=GRAM + RAM, stubs={0x860D0: Stub(rets, 2)},
                 init=[(aw(0x20F309C0), BE(ptr, 8))] + [(TB + 8 * k, BE(e, 8)) for k, e in enumerate(ents)],
                 note="fn_860d0(a0, entry) for each entry until one result is nonzero; 0 for no table or none"))


# ---- package f: the third group of slice 1's functions

BE8 = lambda v: BE(v, 8)
MASK64 = (1 << 64) - 1
FRAM = GRAM + [(aw(0x20FB0000), aw(0x20FC0000))]


# 30100, 00c10, 30fa0: the vector slot and the two stack set-ups
add(Scenario(name="f.main_vector_slot.0", function=0x30100, ret_bits=0, stubs={0x304E8: Stub(stop=True, args=0)},
             note="the main PROM's first vector slot jumps to fn_304e8"))
for fn, callee in ((0x00C10, 0x184C), (0x30FA0, 0x31C1C)):
    marks = [(XK | 0x20F99BA0, 0x20), (XK | 0x20F17EF0, 8), (XK | 0x20F00008, 8), (XK | 0x20FB8430, 0x20), (XK | 0x20F254F8, 8), (XK | 0x20F25198, 8)]
    for i, (prid, ret) in enumerate([(0, 0x1234), (1, 0), (3, 0xFFFFFFFFFFFFFFFF)]):
        add(Scenario(name="f.stack_setup_%x.%d" % (fn, i), function=fn, ret_bits=0, dev={KS1 + 0x0FF50000: prid}, stubs={callee: Stub(ret, 0)},
                     ram=[(XK | 0x20F00000, XK | 0x21000000)], out=marks + [(XK | 0x20FEF000, 0x1000)],
                     note="marks stored, sp set from the HEART ID doubleword, the call's result stored"))

# 31ca0, 4ae34, 4afc0: ECC tag clearing, the cache geometry words and the range flush
for i, size in enumerate([0x40, 0x100, 0x400]):
    add(Scenario(name="f.clear_ecc_icache.%d" % i, function=0x31CA0, ret_bits=0, stubs={0x4ADF0: Stub(size, 0)}, reach=(("C", 0x1C),),
                 note="CP0 28, 29 and 26 zeroed, 32 cache operations per 64 bytes over half the size"))
for i, (s, ic, dc) in enumerate([(0x100000, 0x8000, 0x8000), (0x400000, 0x4000, 0x2000)]):
    add(Scenario(name="f.record_cache_geometry.%d" % i, function=0x4AE34, ret_bits=0, ram=FRAM, out=[(aw(0x20FB8440), 0xC0), (aw(0x20F2FB10), 8)],
                 stubs={0x4ADD0: Stub(s, 0), 0x4ADF0: Stub(ic, 0), 0x4AE14: Stub(dc, 0)},
                 note="size, line size and line mask of the three caches stored in the PROM's variables"))
FL = aw(0x20FB8470)
for i, (addr, ln, half) in enumerate([(BUF + 0x10, 0x40, 0x400), (BUF + 0x10, 0x1000, 0x400), (BUF + 0x7F, 1, 0x400), (aw(0x20000000) + 5, 0x200, 0x80),
                                      (0xA800010000000000 + 0x100, 0x300, 0x400), (0x9800000000000000 + 0x80, 0x100, 0x400), (0xA000000000000000 + 0x80, 0x100, 0x400),
                                      (XK + 0x100, 0x100, 0x400), (0xFFFFFFFFA0000100, 0x100, 0x400), (0xFFFFFFFFC0000100, 0x40, 0x400), (BUF, 0, 0x400)]):
    add(Scenario(name="f.flush_range.%d" % i, function=0x4AFC0, args=(addr, ln), ret_bits=0, ram=FRAM, init=[(FL, BE(half * 2))],
                 note="cached windows and kseg0 are flushed by index, any other address returns at once"))

# 6137c, 616f4: calling the RAM copy of the flash routine and installing it
B = aw(0x20F268A8)
RAMFN = 0xFFFFFFFF9FC00000 + 0x71000
for i, (ptr, flag) in enumerate([(RAMFN, 0), (RAMFN, 1), (0, 0), (0, 5)]):
    def mk(m, a, p=B + 2112):
        m.model.write(p, BE8(RAMFN))
        return 0
    add(Scenario(name="f.call_flash_ram_routine.%d" % i, function=0x6137C, args=(1, 2, 3, 4, 5), ret_bits=64, ram=GRAM,
                 init=[(B + 2112, BE8(ptr)), (B + 2140, BE(flag))], out=[(B + 2100, 48)],
                 stubs={0x616F4: Stub(mk, 0), 0x50D48: Stub(0, 0), 0x50DFC: Stub(0, 0), 0x71000: Stub(0x4242, 5)},
                 reach=(("CALL", "fn_50dfc"),) if flag == 0 else (("CALL", "fn_71000"),),
                 note="the pointer installed when null, the interrupt masked around the call unless the flag says it is"))
for i, cached in enumerate([1, 0]):
    add(Scenario(name="f.install_flash_routine.%d" % i, function=0x616F4, ret_bits=0, ram=GRAM, out=[(B + 2096, 24)],
                 stubs={0x6167C: Stub(cached, 0), 0x4B140: Stub(0, 2), 0x879A0: Stub(0, 3), 0x8BAB0: Stub(0, 2)},
                 reach=(("CALL", "fn_4b140"),) if cached else (("CALL", "fn_879a0"),),
                 note="the range flushed when cached, the code copied, its address and entry kept"))

# 87f08: the byte clear
for i, (off, n) in enumerate([(0, 0), (0, 1), (3, 7), (0, 14), (1, 15), (0, 16), (5, 31), (0, 63), (2, 64), (0, 65), (7, 100), (0, 200), (3, 255)]):
    add(Scenario(name="f.zero_bytes.%d" % i, function=0x87F08, args=(BUF + off, n), ret_bits=0, ram=RAM, init=[(BUF, b"\xEE" * 0x200)],
                 out=[(BUF, 0x200)], note="byte stores under 15, otherwise doublewords in blocks of 64, 32, 16 and 8 with unaligned ends"))

# 6b62c, 6b84c: the clock-RAM copy's checks
B2 = aw(0x20F2BE60)
for i, (sums, bit5, a0, p0, p1) in enumerate([([7], 0, 5, 7, 5), ([7], 0, 5, 7, 6), ([9, 7], 0x20, 5, 7, 5), ([9, 9], 0x20, 5, 7, 5), ([9], 0, 5, 7, 5)]):
    add(Scenario(name="f.check_nvram_byte.%d" % i, function=0x6B62C, args=(a0,), ret_bits=64, ram=GRAM, out=[(B2 + 96, 16)],
                 init=[(LB, bytes([p0])), (LB + 16, bytes([p1])), (B2 + 102, bytes([bit5 | 0x11]))],
                 stubs={0x6B41C: Stub([LB, LB + 16], 2), 0x6B200: Stub(sums, 0), 0x8BAB0: Stub(0, 1), 0x6B45C: Stub(0, 3), 0x6B818: Stub(0, 0)},
                 reach=(("CALL", "fn_8bab0"),) if i == 2 else (),
                 note="checksum matching or repaired by clearing bit 5 of byte 102, then the byte compared with the argument"))
for i, rets in enumerate([[1], [0, 1], [0, 0, 1], [0, 0, 0, 1], [0, 0, 0, 0, 1], [0, 0, 0, 0, 0]]):
    add(Scenario(name="f.find_nvram_version.%d" % i, function=0x6B84C, ret_bits=64, ram=GRAM, out=[(B2 + 0xF8, 16)],
                 init=[(B2 + 252, BE(0xEE))], stubs={0x6B62C: Stub(rets, 1), 0x6B818: Stub(0, 0), 0x6B760: Stub(0, 0)}, reach=(("CALL", "fn_6b760"),) if i == 5 else (),
                 note="the first of 2 to 6 that fn_6b62c accepts is kept, fn_6b760 when none is"))

# 51288: the identification string
IDW = aw(0x20F25190)
for i, (r1, r2, r3, v, r4) in enumerate([(0, 0, 0, 0, 0), (LB, LB + 16, LB + 32, 42, LB), (LB, LB + 16, LB + 32, 7, 0), (LB, 0, 0, 0, LB), (LB, LB + 16, 0, 0, LB)]):
    add(Scenario(name="f.parse_id_string.%d" % i, function=0x51288, ret_bits=0, ram=GRAM, out=[(IDW, 4)],
                 init=[(LB + 9, b"\x5A"), (LB + 16 + 9, b"\x5B"), (IDW, BE(0xEEEEEEEE))],
                 stubs={0x6DE58: Stub(0, 2), 0x8FA18: Stub([r1, r4], 2), 0x8FAD4: Stub([r2, r3], 2), 0x8EB20: Stub(v, 1)},
                 note="number << 16 | the byte at +9 of the second match, from the two strings and two separators"))

# 6d3a0: the printable copy
SRC = bytes([0x41, 0x20, 0x00, 0x3A, 0x3B, 0xFF, 0x7F, 0x80, 0x1F, 0x21, 0x7E, 0x39, 0x30, 0x5A, 0x20, 0x20])
for i, (n, ln) in enumerate([(0, 0), (1, 3), (len(SRC), 0), (len(SRC), 5), (2, 0), (5, 1), (1, 0)]):
    add(Scenario(name="f.append_printable.%d" % i, function=0x6D3A0, args=(BUF, BUF + 0x400, n), ret_bits=0, ram=RAM,
                 init=[(BUF, b"ab\0" + b"\xEE" * 64), (BUF + 0x400, SRC if i != 4 else b"\x01\x20")], out=[(BUF, 64), (BUF + 0x400, 16)],
                 stubs={0x8F98C: Stub(ln, 1)}, note="printable bytes copied, spaces dropped, the rest as dots, a space if empty, the NUL"))

# 74ccc, 74b10: the two-processor lock and the queue entry
QL = aw(0x20F2D7D0)
for i, (cpu, n, init, fix) in enumerate([(0, 0, (0, 0, 0), None), (1, 0, (0, 0, 0), None), (0, 0, (0, 0, 1), None), (1, 3, (0, 0, 0), None), (0, 2, (0, 1, 0), None),
                                         (1, 1, (1, 2, 1), "other")]):
    def clear(m, a, e=QL + 16 * n, cpu=cpu, fix=fix):
        m.model.calls58100 = getattr(m.model, "calls58100", 0) + 1
        if m.model.calls58100 == 2 and fix:
            m.model.write(e + 4 * (1 - cpu), BE(0))
        return 0
    add(Scenario(name="f.lock_entry.%d" % i, function=0x74CCC, args=(n,), ret_bits=0, ram=GRAM, out=[(QL + 16 * n, 16)],
                 init=[(QL + 16 * n + 4 * k, BE(v)) for k, v in enumerate(init)], stubs={0x5818C: Stub(cpu, 0), 0x58100: Stub(clear, 0)},
                 note="flag 1, turn, flag 2, then a wait that restarts while the other flag is 2"))
for i, (used, lock) in enumerate([(0, 3), (1, 4), (4, 9), (49, 1), (50, 0)]):
    init = [(QL + 16 * k + 12, BE(1 if k < used or used == 50 else 0)) for k in range(50)] + [(QL + 800, BE(lock))]
    add(Scenario(name="f.alloc_queue_entry.%d" % i, function=0x74B10, args=(BUF,), ret_bits=0, ram=GRAM + RAM, init=init + [(BUF, BE(0xEEEEEEEE))],
                 out=[(QL, 0x340), (BUF, 4)], stubs={0x74CCC: Stub(0x5A, 1), 0x74DC4: Stub(0, 2), 0x80528: Stub(0, 1)},
                 reach=(("CALL", "fn_80528"),) if used == 50 else (("CALL", "fn_74dc4"),),
                 note="the first entry whose word 3 is not 1 taken, its index stored, words cleared, bit 0 set; fn_80528 when all 50 are in use"))

# 52a38, 52cdc: unit initialisation and window sizing
for i, (w36, w4, w12) in enumerate([(0, 0xD002000, 0), (1, 0x1234000, 0x20), (0x15, 0x1234000, 0), (0xF, 0xD002000, 0x20), (0x8, 0xFFFF000, 0xFF)]):
    add(Scenario(name="f.init_unit.%d" % i, function=0x52A38, args=(BUF,), ret_bits=0, ram=RAM, out=[(BUF, 0x140)],
                 init=[(BUF + 36, BE(w36)), (BUF + 4, BE(w4)), (BUF + 12, BE(w12)), (BUF + 268, BE(0xFFFFFFFF))],
                 stubs={0x52B3C: Stub(0, 1), 0x53218: Stub(0, 1), 0x52CDC: Stub(0, 1)},
                 note="the header words set from the low nibble of word 9, then fn_53218 and fn_52cdc by the ID and bit 5 of word 3"))
P = XK | 0x10000000
for i, (rd, probes) in enumerate([(0x1111, [1, 1]), (0x1111, [1, 0]), (0x1111, [0]), (0x2222, [1, 1]), (0x4444, [0]), (0xABCD, [1, 1])]):
    ram = [(P + 0x80000, P + 0x80008)] if rd == 0x1111 else []
    add(Scenario(name="f.size_window.%d" % i, function=0x52CDC, args=(P,), ret_bits=0, ram=ram, budget=2000000,
                 dev={P + 0x80000: rd, P + 36: 0xFFFFFFFF, P + 268: 0x5A5A5A5A, P + 148: 7, P + 84: 3},
                 stubs={0x71414: Stub(probes, 3), 0x58100: Stub(0, 0)},
                 note="the window that reads back its pattern sets bits 18:17 and is probed with fn_71414; the ID 0 case is untouched"))

# 61d6c: reading a word of the flash block
W2 = aw(0x20F268A8)
for i, (n, ok) in enumerate([(0, 1), (0, 0), (3, 1), (3, 0), (15, 1), (15, 0), (1, 1), (7, 1), (0xFFFFFFFF, 1)]):
    off = {0: 0x2FF00, 3: 0x30000, 15: 0xF0000}.get(n, 0)
    add(Scenario(name="f.flash_read_word.%d" % i, function=0x61D6C, args=(n,), ret_bits=64, ram=GRAM, init=[(W2 + 2120, BE8(0x1FC00000))],
                 dev={XK | (0x1FC00000 + off) + 4: 0xDEADBEEF}, stubs={0x61C18: Stub(ok, 1), 0x61BCC: Stub(ok, 1)},
                 note="the word at +4 when the check accepts the window, else 0"))

# 52b48: the 4-bit field table (the release half at 52c00 is in the same function)
rng = random.Random(0x52B48)
for i, (a, fl, n, w) in enumerate([(0, 1, 0, 0), (1, 0, 1, 0), (2, 1, 3, 0), (3, 0, 2, 0xFFFFFFFF), (4, 1, 8, 0x88888888), (5, 1, 2, 0x8888888), (0, 0, 9, 0), (2, 1, 2, 0x8),
                                   (6, 0, 4, rng.getrandbits(32)), (7, 1, 5, rng.getrandbits(32)), (2, 0, 1, 0xC), (3, 1, 1, 0x8 | 3)]):
    add(Scenario(name="f.claim_fields.%d" % i, function=0x52B48, args=(BUF, a, fl, n), ret_bits=64, ram=RAM,
                 init=[(BUF + 644, BE(w)), (BUF + 652, BE(w ^ 0x5A5A5A5A))], out=[(BUF + 640, 16)],
                 note="free 4-bit fields of the word at +644 (+652 for odd a) claimed with a >> 1 and the flag, up to n"))

# 5dc04: the UART table
T = aw(0x20F25FC8)
for i, (a0, cnt, last, d32) in enumerate([(0, 0, 0, 0), (0, 1, 0, 0), (0, 3, 0, 0), (BUF, 2, 0x1234, 0x1234), (BUF, 2, 0x1234, 0x4321), (BUF, 0, 5, 6)]):
    add(Scenario(name="f.uart_table_init.%d" % i, function=0x5DC04, args=(a0,), ret_bits=64, ram=GRAM + RAM, patch=[(0xC73D8, BE8(UART)), (0xC73E0, BE8(UART + 0x40))],
                 init=[(T + 2256, BE(cnt)), (T + 2268, BE(last)), (BUF + 32, BE8(d32))], out=[(T, 0x8E8), (T + 2256, 20)],
                 stubs={0x87F08: Stub(0, 2), 0x5DD24: Stub(0, 1), 0x5E890: Stub(0, 1)},
                 note="the count defaulted to 2, the tables cleared, the pointers copied in and each UART set up; a repeat only when a0's word changed"))

# 16190, 35550: the clock register walking-one test
IOC = XK  # the kseg1 view the test uses for the IOC3 register
for fn, cb, cc in ((0x16190, 0x16414, 0x1653C), (0x35550, 0x36094, 0x361BC)):
    for i, bad in enumerate([None, 0x80, 0x10, 0x01]):
        st = {"idx": 0, "val": 0}

        def rd(m, a, w, st=st, bad=bad):
            v = st["val"]
            return v ^ 1 if bad is not None and v == bad and st["idx"] == 14 else v

        def wr(m, a, w, v, st=st):
            if (a & 0x1FFFFFFF) == 0x1F6A0000:
                st["idx"] = v
            elif (a & 0x1FFFFFFF) == 0x1F6C0000:
                st["val"] = v
        add(Scenario(name="f.rtc_register_test_%x.%d" % (fn, i), function=fn, ret_bits=0, regs={30: 0x1234},
                     dev_default=lambda m, a, w: 0, dev={XK | 0x1F6C0000: rd, 0xFFFFFFFFBF600028: 0x12345678}, on_dev_write=wr,
                     stubs={cb: Stub(0, 1), cc: Stub(0, 0)}, reach=(("CALL", "fn_%05x" % cb),) if bad else (),
                     note="register 14 written and read back with 0x80 down to 1; a mismatch prints three strings and runs the error routine"))

# 6c574: microseconds to ticks
Q2 = aw(0x20F2C090)
for i, (t, us, c8, c16, r) in enumerate([(0, 7, 0, 0, 5000), (0, 0xFFFFFFFF, 123, 0, 5000), (0x9000000000001234, 100, 0, 0, 2000), (0x9000000000001234, 100, 0, 77, 2000),
                                         (0xA800000000000000, 3, 0, 0, 3000), (0xA800000000000000, 3, 9, 0, 3000), (0x90000100FFFFFFFF, 0x80000000, 4, 4, 100)]):
    add(Scenario(name="f.microseconds_to_ticks.%d" % i, function=0x6C574, args=(us,), ret_bits=64, ram=GRAM, out=[(Q2, 0x20)],
                 init=[(Q2 + 8, BE8(c8)), (Q2 + 16, BE8(c16))], stubs={0x88230: Stub([t, t], 0), 0x6C53C: Stub(r, 0), 0x6C740: Stub(0x66, 2)},
                 note="fn_6c740(us * 1000, scale), the scale cached on first use (999/1000 of it for the middle range of fn_88230)"))

# 6ccd8, 6cb68: the 1-wire ROM bytes
OW = BUF + 0x2000
for i, (rst, fails) in enumerate([(-1, 0), (1, 0), (0, 0), (0, 1), (0, 2), (0, 3), (0, 4), (0, 5), (0, 6), (0, 7), (0, 8), (0, 9)]):
    rets = [0] * max(fails - 1, 0) + ([-3 & MASK64] if fails else [])
    add(Scenario(name="f.onewire_send_rom.%d" % i, function=0x6CCD8, args=(0x77, OW, OW + 16, OW + 32), ret_bits=64, ram=RAM,
                 init=[(OW, b"\x11"), (OW + 16, bytes(range(0x20, 0x26))), (OW + 32, b"\x99")],
                 stubs={0x6C7DC: Stub(rst & MASK64, 1), 0x6C874: Stub(rets or [0], 2), 0x8BAB0: Stub(0, 1)},
                 note="reset, then 0x55, the family byte, six serial bytes high first and the CRC byte, stopping at the first error"))


def crc8(bs):
    c = 0
    for b in bs:
        c ^= b
        for _ in range(8):
            c = (c >> 1) ^ 0x8C if c & 1 else c >> 1
    return c


ROM = bytes([0x28, 1, 2, 3, 4, 5, 6])
good = ROM + bytes([crc8(ROM)])
bad = good[:3] + bytes([good[3] ^ 4]) + good[4:]
OUT = BUF + 0x4000
for i, (rom, ptrs, rc) in enumerate([(good, (1, 1, 1), 0), (bad, (1, 1, 1), 0), (good, (0, 1, 1), 0), (good, (0, 0, 1), 0), (good, (1, 0, 0), 0), (good, (0, 0, 0), 0),
                                     (good, (1, 1, 1), 5), (good, (0, 1, 0), 0)]):
    bits = b"".join(bytes((byte >> k) & 1 for k in range(8)) for byte in rom)
    add(Scenario(name="f.onewire_read_rom.%d" % i, function=0x6CB68, args=(OW, OUT if ptrs[0] else 0, OUT + 16 if ptrs[1] else 0, OUT + 32 if ptrs[2] else 0),
                 ret_bits=64, ram=RAM, init=[(OW + 32, bits), (OUT, b"\xEE" * 64)], out=[(OUT, 64)],
                 patch=[], stubs={0x6C95C: Stub(rc, 1)},
                 note="64 bits gathered LSB first from the bytes at +32, the CRC-8 checked (3 on failure), the pieces stored through the non-null pointers"))

# 6e19c, 6e31c: pushing and popping the exception vectors
Q3 = aw(0x20F2C0B8)
VEC = [(0xFFFFFFFF80000000, 0xFFFFFFFF80000200), (aw(0x1000), aw(0x1100))]
for fn, name in ((0x6E19C, "push"), (0x6E31C, "pop")):
    for i, cnt in enumerate([0, 1, 3] if name == "push" else [0, 1, 3]):
        r = random.Random(fn + cnt)
        init = [(0xFFFFFFFF80000000 + o, bytes(r.getrandbits(8) for _ in range(0x80))) for o in (0, 0x80, 0x100, 0x180)]
        init += [(aw(0x1028), BE8(0x1111111111111111)), (aw(0x1030), BE8(0x2222222222222222)), (Q3 + 2120, BE(cnt))]
        init += [(Q3 + 8 + 128 * k + j * 512, bytes(r.getrandbits(8) for _ in range(128))) for k in range(4) for j in range(4)]
        init += [(Q3 + 2056 + 8 * k, BE8(0x3000 + k)) for k in range(4)] + [(Q3 + 2088 + 8 * k, BE8(0x4000 + k)) for k in range(4)]
        add(Scenario(name="f.%s_vectors.%d" % (name, i), function=fn, ret_bits=0, ram=GRAM + VEC, init=init,
                     out=[(Q3, 2124), (0xFFFFFFFF80000000, 0x200), (aw(0x1028), 16)], stubs={0x4AFC0: Stub(0, 2), 0x8BAB0: Stub(0, 1)},
                     note="four 128-byte vectors and two words moved between the vectors and the save area, each flushed"))
add(Scenario(name="f.push_vectors.full", function=0x6E19C, ret_bits=0, ram=GRAM + VEC, init=[(Q3 + 2120, BE(4)), (0xFFFFFFFF80000000, b"\x77" * 0x200)],
             out=[(Q3, 2124)], stubs={0x4AFC0: Stub(0, 2), 0x8BAB0: Stub(0, 1)}, reach=(("CALL", "fn_8bab0"),), note="four already saved: fn_8bab0 first"))

# 5f620: the per-processor check
E4 = aw(0x20F25508)
for i, (cpu, ptr, pend, ok) in enumerate([(0, 0, 0, 1), (0, 1, 0, 1), (1, 0, 0x7000, 1), (1, 1, 0, 0), (0, 1, 0x7000, 0), (2, 0, 0, 1), (5, 1, 0, 1),
                                          (0xFFFFFFFFFFFFFFFF, 0, 0, 1)]):
    pbase = aw(0x20F25908) if ptr == 0 else aw(0x20F26000)
    ent = E4 + ((cpu << 9) & MASK64 if cpu < 0x10 else 0)
    add(Scenario(name="f.processor_check.%d" % i, function=0x5F620, ret_bits=0, ram=GRAM + RAM, out=[(E4, 0x600), (BUF, 64)],
                 init=[(ent + 144, BE8(pbase if ptr else 0)), (ent + 152, BE8(pend)), (aw(0x20F26000) + 248, BE8(0x1234)), (aw(0x20F25908) + 248, BE8(0x4321))],
                 stubs={0x5818C: Stub(cpu, 0), 0x51CBC: Stub(ok, 2), 0x52724: Stub(0, 0), 0x8E4B8: Stub(0, 2), 0x5F780: Stub(0, 1), 0x5EE7C: Stub(0, 0),
                        0x80528: Stub(0, 1), 0x7F710: Stub(0, 1), 0x8CDD0: Stub(0, 3)},
                 note="processors 0 and 1 run fn_51cbc on their entry (pending pointer released first), a failure runs three calls; others print an error"))

# 156a4, 339b0: the HEART peer poll
H0, H1, HC = KS1 + 0x0FF00000, KS1 + 0x0FF10000, KS1 + 0x0FF20000
for fn, cpu_fn in ((0x156A4, 0x177CC), (0x339B0, 0x5818C)):
    for i, (cpu, mask, us, d80, d00, d30, cnt) in enumerate([
            (5, 0, 1, 0, 0, [0], [0]), (0, 2, 0, 0x20, 0, [1 << 47, 0], [0]), (0, 2, 1, 0x20, 0, [1 << 47], [0, 5, 5000, 99999, 99999]),
            (5, 3, 0, 0x30, 0, [1 << 46, 0, 1 << 47, 0], [0]), (5, 3, 3, 0x30, 0, [1 << 46, 1 << 46, 1 << 47, 0], [0, 40000, 80000]),
            (1, 3, 0, 0x30, 0, [1 << 46, 0], [0]),  (5, 1, 0, 0x10, 1 << 60, [0], [0]), (5, 1, 0, 0, 0, [0], [0])]):
        add(Scenario(name="f.poll_peers_%x.%d" % (fn, i), function=fn, args=(mask, us), ret_bits=64, stubs={cpu_fn: Stub(cpu, 0)},
                     dev={H0 + 0x80: d80, H0: d00, H1 + 0x30: d30, HC: cnt}, budget=2000000,
                     reach=(("DW", H1 + 0x20, 8),) if i in (1, 2, 3, 4, 5) else (),
                     note="per processor in the mask: bit 46+i raised and polled until it clears or the counter passes the limit; 1 unless one never cleared"))

# 6b280: reading the clock-RAM cache
state = {}
for i, (a0, a1, c248, ln) in enumerate([(0xB210, 5, 1, 0), (555, 3, 1, 0), (10, 20, 1, 0), (240, 30, 1, 0), (250, 4, 1, 0), (0, 242, 1, 0), (5, 0, 1, 0), (20, 10, 0, 0), (0xB210, 4, 0, 0)]):
    st = {"idx": 0}

    def rd(m, a, w, st=st):
        return (st["idx"] * 3 + 1) & 0xFF

    def wr(m, a, w, v, st=st):
        if (a & 0x1FFFFFFF) == 0x1F6A0000:
            st["idx"] = v
    add(Scenario(name="f.read_nvram_bytes.%d" % i, function=0x6B280, args=(a0, a1, BUF + 0x100), ret_bits=0, ram=GRAM + RAM,
                 init=[(B2 + 248, BE(c248)), (BUF + 0x100, b"\xEE" * 0x100)] + [(B2 + k, bytes([(k * 7) & 0xFF])) for k in range(256)],
                 out=[(B2, 256), (BUF + 0x100, 0x100)], dev={XK | 0x1F6C0000: rd}, on_dev_write=wr,
                 stubs={0x53ED4: Stub(0x55, 0), 0x53F0C: Stub(0, 1), 0x6D774: Stub(0, 3)},
                 note="the clock RAM read once into the cache, then len bytes from the index copied and NUL-terminated; two special requests"))

# 01610, 319e0: the bank probe
PAT = [0x1111111111111111, 0x2222222222222222, 0x4444444444444444, 0x8888888888888888]
BASE = XK | 0x30000000
bi = 0
for fn in (0x01610, 0x319E0):
    for a_eq in (0, 1):
        for path in ("b", "c0", "c1"):
            for d_eq in (0, 1):
                for rev in ((3, 7) if path != "b" else (3,)):
                    p1 = PAT[0] if a_eq else 0
                    if path == "b":
                        reads = [PAT[1], PAT[2] if d_eq else 0]
                    else:
                        reads = [0, PAT[2] if path == "c1" else 0, PAT[3] if d_eq else 0]
                    dev = {BASE + 256: p1, BASE: reads, 0xFFFFFFFFB8000004: rev << 28}
                    add(Scenario(name="f.bank_probe_%x.%d" % (fn, bi), function=fn, args=(BASE,), ret_bits=32, dev=dev,
                                 note="the address-bit mask built from the four alias tests (offset 0x4000000 from Bridge revision 6)"))
                    bi += 1
    bi = 0

# 17804, 581c4: the clock set-up
for fn in (0x17804, 0x581C4):
    for i, (b, t, c, io) in enumerate([(0, 0x6E, 0, 0x12345678), (0x80, 0x4E, 0x20, 0xFFFFFFFF), (0xFF, 0, 0xFF, 0), (0x13, 0xEE, 0x21, 0xFFF87FFF), (0x7F, 0x6E, 0xA0, 0x40000),
                                       (0x90, 0x4E, 0x00, 0x1), (0x01, 0x80, 0x5F, 0x80000000)]):
        st = {"idx": 0}

        def rd(m, a, w, st=st, b=b, t=t, c=c):
            return {11: b, 117: t, 74: 0x3C, 75: c}.get(st["idx"], 0x55)

        def wr(m, a, w, v, st=st):
            if (a & 0x1FFFFFFF) == 0x1F6A0000:
                st["idx"] = v
        add(Scenario(name="f.rtc_setup_%x.%d" % (fn, i), function=fn, ret_bits=64, dev={XK | 0x1F6C0000: rd, XK | 0x1F600028: io}, on_dev_write=wr,
                     note="register A, B (bit 7 kept, 6 set), the extended RAM byte 117 tested for n, N or other, register 4a returned and cleared, 4b rebuilt"))
