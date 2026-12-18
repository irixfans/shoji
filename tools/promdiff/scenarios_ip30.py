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


# ---- seeded scenarios for the large routines (packages g to i)

M64 = (1 << 64) - 1
SEEDRAM = [(aw(0x20F00000), aw(0x20F40000)), (aw(0x20FB0000), aw(0x20FC0000)), (BUF, BUF + 0x10000),
           (XK | 0x20000000, (XK | 0x20000000) + 0x10000), (XK | 0xA0000000, (XK | 0xA0000000) + 0x10000), (aw(0), aw(0x1000))]
ARGPOOL = (0, 1, 2, 3, 4, 7, 8, 0x10, 0x20, 0x80, 0xFF, 0x100, 0xFFFF, 0xFFFFFFFF, M64)


def mix(seed, addr, width):
    x = (seed * 0x9E3779B97F4A7C15 + addr * 0xBF58476D1CE4E5B9 + 0x1234567) & M64
    x ^= x >> 31
    x = (x * 0x94D049BB133111EB) & M64
    x ^= x >> 29
    return x & ((1 << (8 * width)) - 1)


def results(rng):
    return [rng.choice((0, 1, M64, 2, 3, 5, rng.randrange(64), rng.getrandbits(32))) for _ in range(6)]


def seeded(name, function, seeds, args=None, callees=(), stops=(), cp0=(), regs=None, ptrs=(), budget=300000, entry=0, devmap=None, init=None, picks=None, real=(), nargs=None, ret_bits=64):
    """One scenario per seed: arguments, callee results, CP0 reads, device reads and unwritten RAM all come from the seed, so
    the scenario reproduces from its name. A seed may be (seed, callee): the stock run must call that callee. `callees` are
    the flash offsets whose results are drawn; `stops` end the run (a jump that never comes back); `ptrs` are values arguments may take; `picks` maps a callee to the only results it may give; `real` are callees that run as SGI's code; `nargs` maps a callee to how many argument registers its calls log (the rest hold what a real callee left); `cp0` may be a function of the rng; `ret_bits` 0 for a routine with no result."""
    for s in seeds:
        seed, reach = s if isinstance(s, tuple) else (s, None)
        rng = random.Random(seed * 7919 + function)
        a = args(rng) if args else tuple(rng.choice(ARGPOOL + tuple(ptrs)) for _ in range(4))
        stubs = {off: Stub(results(rng) if not picks or off not in picks else [rng.choice(picks[off]) for _ in range(6)], (nargs or {}).get(off, 4)) for off in callees}
        stubs.update({off: Stub(0, 4, stop=True) for off in stops})
        stubs = {off: st for off, st in stubs.items() if off not in real}

        def dev(m, ea, w, seed=seed):
            k = m.state[ea] = m.state.get(ea, 0) + 1
            return mix(seed, ea + k * 0x1000003, w)
        add(Scenario(name="%s.s%d" % (name, seed), function=function, args=a, ram=SEEDRAM, fill=seed | 1 << 40, init=init(rng) if init else [], dev=devmap(rng) if devmap else {}, dev_default=dev,
                     stubs=stubs, real=real, cp0=cp0(rng) if callable(cp0) else {k: results(rng) for k in cp0}, regs=(regs(rng) if callable(regs) else regs) or {}, ret_bits=ret_bits, budget=budget, entry=entry,
                     reach=(("CALL", "fn_%05x" % reach),) if reach else (), note="seeded: inputs drawn from the seed"))


def lohi(rng):
    """LO as the previous routine left it: the walks and reports test it, 0 meaning no error found."""
    return {"lo": rng.choice((0, 1, 2, 0x20)), "hi": 0}


def ptr_first(rng):
    """A bank or buffer address, then small values."""
    return (rng.choice((BUF, BUF + 0x40, BUF + 0x1000, XK | 0xA0000000)), rng.choice((0, 1, 2)), 0, 0)


def code_first(rng):
    """A small error code, then two words."""
    return (rng.choice((1, 2, 3, 4, 5, 6, 7, 8, 9, 10)), rng.getrandbits(32), rng.getrandbits(32), 0)


def reset_dev(rng):
    """The reset path's HEART reads: which processor this is, which are present, and the polls it waits on."""
    return {0xFFFFFFFFAFF50000: rng.choice((0, 1)), 0xFFFFFFFFAFF00080: rng.choice((0, 0x10, 0x30, 0xF0)),
            0xFFFFFFFFAFF10030: rng.choice((0, M64)), 0x9000000000002000: rng.choice((0, 0xFFFFFFFFBFC30100)),
            0xFFFFFFFFAFF00020: rng.choice((0, 0x80000000)), 0xFFFFFFFFAFF00028: rng.choice((0, 0x80000000)),
            0xFFFFFFFFAFF00030: rng.choice((0, 0x80000000)), 0xFFFFFFFFAFF00038: rng.choice((0, 0x80000000))}


def reset_ram(rng):
    """The hand-off block at 0xa800...0400: its magic word (or not), a processor ID and an entry pointer."""
    return [(aw(0x400), rng.choice((b"XFER", b"\0\0\0\0"))), (aw(0x408), rng.choice((0, 0xFFFFFFFFBFC30100)).to_bytes(8, "big")),
            (aw(0x410), rng.choice((0, 1)).to_bytes(8, "big"))]


# ---- package g: the boot stage's reset and memory-test code, the main PROM's copies and the two start-up routines.
# Each line is a function's seeded scenarios; the comment above it says how much of the function the picked seeds reach.

# reset_path_boot 0x634: 330 of 375 instructions reached
_reset_path_boot_calls = (
    0xc10, 0xdc0, 0x96a0, 0x14418, 0x16120, 0x16130, 0x16140, 0x16190, 0x16300, 0x16e70, 0x17804,
)
_reset_path_boot_stops = (
    0x1b04, 0x1b0c, 0x15870, 0x166f0, 0x30100,
)
seeded("g.reset_path_boot_644", 0x634, (0,),
       entry=0x644, devmap=reset_dev, init=reset_ram, cp0=((12, 0), (13, 0), (14, 0)), callees=_reset_path_boot_calls, stops=_reset_path_boot_stops)
seeded("g.reset_path_boot_66c", 0x634, (0,),
       entry=0x66c, devmap=reset_dev, init=reset_ram, cp0=((12, 0), (13, 0), (14, 0)), callees=_reset_path_boot_calls, stops=_reset_path_boot_stops)
seeded("g.reset_path_boot_694", 0x634, (0,),
       entry=0x694, devmap=reset_dev, init=reset_ram, cp0=((12, 0), (13, 0), (14, 0)), callees=_reset_path_boot_calls, stops=_reset_path_boot_stops)
seeded("g.reset_path_boot_710", 0x634, (0, (1, 0xc10), (13, 0x1b0c),),
       entry=0x710, devmap=reset_dev, init=reset_ram, cp0=((12, 0), (13, 0), (14, 0)), callees=_reset_path_boot_calls, stops=_reset_path_boot_stops)
seeded("g.reset_path_boot_a70", 0x634, ((140, 0x1b04),),
       entry=0xa70, devmap=reset_dev, init=reset_ram, cp0=((12, 0), (13, 0), (14, 0)), callees=_reset_path_boot_calls, stops=_reset_path_boot_stops)

# memory_test_boot 0xdc0: 125 of 125 instructions reached
_memory_test_boot_calls = (
    0xfb4, 0x1350, 0x171c, 0x17a8, 0x17cc, 0x17e4, 0x16414, 0x1653c, 0x165c0, 0x16680,
)
seeded("g.memory_test_boot", 0xdc0, (24, (159, 0xfb4),),
       regs=lohi, callees=_memory_test_boot_calls)

# memory_error_report 0x1108: 146 of 146 instructions reached
_memory_error_report_calls = (
    0x163a4, 0x16414, 0x1643c,
)
seeded("g.memory_error_report", 0x1108, ((4, 0x163a4), 10,),
       regs=lohi, callees=_memory_error_report_calls)

# bank_pattern_test 0x1350: 131 of 176 instructions reached
_bank_pattern_test_calls = (
    0x1064, 0x1108, 0x1610, 0x17a8, 0x17cc,
)
seeded("g.bank_pattern_test", 0x1350, ((0, 0x1064), 6, (9, 0x1610),),
       callees=_bank_pattern_test_calls)

# boot_main 0x1581c: 313 of 577 instructions reached
_boot_main_calls = (
    0x634, 0x17e4, 0x1ac0, 0x146e0, 0x1472c, 0x14788, 0x147ac, 0x14960, 0x14adc, 0x14c60, 0x14d60, 0x14f4c, 0x14f90,
    0x15058, 0x150c0, 0x15218, 0x1527c, 0x15330, 0x1547c, 0x15514, 0x1555c, 0x15670, 0x156a4, 0x16414, 0x1653c, 0x16660,
    0x16f24, 0x1707c, 0x17634, 0x17650, 0x17680, 0x17690, 0x176d4, 0x17740, 0x177cc, 0x17b44,
)
seeded("g.boot_main_15870", 0x1581c, ((2, 0x14adc), (8, 0x634), (188, 0x146e0),),
       entry=0x15870, callees=_boot_main_calls)

# error_register_dump_boot 0x16680: 500 of 508 instructions reached
_error_register_dump_boot_calls = (
    0x16394, 0x163a4, 0x16414, 0x1647c,
)
_error_register_dump_boot_stops = (
    0x1791c,
)
seeded("g.error_register_dump_boot_16680", 0x16680, (0,),
       args=ptr_first, cp0=((30, 0), (27, 0), (14, 0), (8, 0), (13, 0), (12, 0)), callees=_error_register_dump_boot_calls, stops=_error_register_dump_boot_stops)
seeded("g.error_register_dump_boot_166f0", 0x16680, (0, 2, 3, 7, (14, 0x16394),),
       entry=0x166f0, args=code_first, cp0=((30, 0), (27, 0), (14, 0), (8, 0), (13, 0), (12, 0)), callees=_error_register_dump_boot_calls, stops=_error_register_dump_boot_stops)

# reset_path_main 0x304e8: 208 of 208 instructions reached
_reset_path_main_calls = (
    0x30fa0, 0x31150, 0x354e0, 0x354f0, 0x35500, 0x35550, 0x35f80, 0x3a7d0, 0x581c4,
)
_reset_path_main_stops = (
    0x327ec,
)
seeded("g.reset_path_main_304e8", 0x304e8, ((1, 0x30fa0), 6,),
       entry=0x304e8, devmap=reset_dev, init=reset_ram, cp0=((12, 0), (13, 0), (14, 0)), callees=_reset_path_main_calls, stops=_reset_path_main_stops)

# memory_test_main 0x31150: 125 of 125 instructions reached
_memory_test_main_calls = (
    0x31344, 0x316e0, 0x31aec, 0x31b78, 0x31b9c, 0x31bb4, 0x36094, 0x361bc, 0x36240, 0x36300,
)
seeded("g.memory_test_main", 0x31150, (1, (28, 0x31344),),
       regs=lohi, callees=_memory_test_main_calls)

# memory_error_report_main 0x31498: 146 of 146 instructions reached
_memory_error_report_main_calls = (
    0x36024, 0x36094, 0x360bc,
)
seeded("g.memory_error_report_main", 0x31498, ((3, 0x36024), 6,),
       regs=lohi, callees=_memory_error_report_main_calls)

# bank_pattern_test_main 0x316e0: 131 of 192 instructions reached
_bank_pattern_test_main_calls = (
    0x313f4, 0x31498, 0x319e0, 0x31b78, 0x31b9c, 0x36094, 0x360bc,
)
seeded("g.bank_pattern_test_main", 0x316e0, ((0, 0x313f4), 12, (55, 0x319e0),),
       callees=_bank_pattern_test_main_calls)

# main_init 0x327ec: 389 of 687 instructions reached
_main_init_calls = (
    0x31bb4, 0x31e90, 0x332a8, 0x333f0, 0x33584, 0x335e4, 0x3368c, 0x33804, 0x33838, 0x3389c, 0x339b0, 0x34944, 0x3498c,
    0x34ca8, 0x34dac, 0x3592c, 0x36094, 0x361bc, 0x362e0, 0x36ae4, 0x37364, 0x4ae34, 0x4af8c, 0x4b544, 0x4b560, 0x50d48,
    0x50e80, 0x52094, 0x53f50, 0x53f60, 0x53fa4, 0x54024, 0x58100, 0x5818c, 0x6b41c, 0x6b45c, 0x6ba84, 0x6e470, 0x71414,
    0x74aa8, 0x74b10, 0x7f9ec, 0x86034, 0x8a1cc, 0x8a468, 0x8bab0, 0x8fa18,
)
seeded("g.main_init", 0x327ec, ((32, 0x52094), 36, 73, (89, 0x332a8), (136, 0x31e90), (182, 0x3498c),),
       callees=_main_init_calls)


def ptr_args(rng):
    """A structure in the buffer window, then small values."""
    return (rng.choice((BUF, BUF + 0x200, BUF + 0x1000)), rng.choice((0, 1, 2, 8, 0x40)), rng.choice((0, 1, 3, 0x20)), rng.choice((0, 1)))


def copy_args(rng):
    """(offset, length, source): the clock RAM is 242 bytes long."""
    return (rng.choice((0, 1, 14, 100, 127, 128, 200, 230)), rng.choice((0, 1, 5, 14, 40, 128)), rng.choice((BUF, BUF + 0x40)), 0)


def prid_dev(rng):
    """HEART's processor ID: the exception code reads index per-processor save areas with it."""
    return {0xFFFFFFFFAFF50000: rng.choice((0, 1))}


def exception_cp0(rng):
    """Cause with an exception code (bit 31 set or not) and plausible values for the registers the handler saves."""
    d = {(r, 0): results(rng) for r in (0, 1, 2, 3, 4, 5, 6, 8, 9, 10, 11, 12, 14, 16, 17, 18, 19, 20, 26, 27, 28, 29, 30)}
    d[(13, 0)] = [rng.choice((9, 4, 0, 2, 8, 24, 31, 7)) << 2 | rng.choice((0, 1 << 31)) for _ in range(6)]
    return d


def fault_ram(rng):
    """The per-processor handler records at 0x20f25508 (512 bytes each): a mode word at +64 (5 selects the table walk) and two masks."""
    out = []
    for cpu in range(4):
        b = aw(0x20F25508) + cpu * 512
        out += [(b + 64, rng.choice((5, 5, 0, 1, 2, 3)).to_bytes(8, "big")), (b + 40, rng.getrandbits(64).to_bytes(8, "big")),
                (b + 56, rng.getrandbits(64).to_bytes(8, "big"))]
    return out


# ---- package h: the CPU line, the cache tag test, exception save, Bridge set-up, the clock RAM and NVRAM check.

# cpu_line 0x3592c: 178 of 403 instructions reached
_cpu_line_calls = (
    0x356c0, 0x358bc, 0x4add0, 0x4ae14, 0x4b280, 0x5818c,
)
seeded("h.cpu_line", 0x3592c, ((26, 0x356c0),),
       args=ptr_args, callees=_cpu_line_calls)

# error_register_dump_main 0x36300: 500 of 505 instructions reached
_error_register_dump_main_calls = (
    0x36014, 0x36024, 0x36094, 0x360fc,
)
_error_register_dump_main_stops = (
    0x582dc,
)
seeded("h.error_register_dump_main_36300", 0x36300, (0,),
       args=ptr_first, cp0=((30, 0), (27, 0), (14, 0), (8, 0), (13, 0), (12, 0)), callees=_error_register_dump_main_calls, stops=_error_register_dump_main_stops)
seeded("h.error_register_dump_main_36370", 0x36300, ((0, 0x36014), 3, 7, 14, 34,),
       entry=0x36370, args=code_first, cp0=((30, 0), (27, 0), (14, 0), (8, 0), (13, 0), (12, 0)), callees=_error_register_dump_main_calls, stops=_error_register_dump_main_stops)

# scache_tag_test 0x36ae4: 441 of 460 instructions reached
_scache_tag_test_calls = (
    0x33804, 0x356c0, 0x357d4, 0x4add0, 0x4b2c8, 0x4b310, 0x4b370, 0x4b3b0, 0x524d4, 0x5818c,
)
seeded("h.scache_tag_test", 0x36ae4, (0, (35, 0x33804),),
       args=ptr_args, callees=_scache_tag_test_calls)

# exception_state_save 0x4e710: 276 of 383 instructions reached
_exception_state_save_calls = (
    0x5ef30,
)
_exception_state_save_stops = (
    0x4ed0c,
)
seeded("h.exception_state_save", 0x4e710, (14, (73, 0x4ed0c),),
       devmap=prid_dev, cp0=exception_cp0, callees=_exception_state_save_calls, stops=_exception_state_save_stops)

# bridge_window_scan 0x53218: 234 of 256 instructions reached
_bridge_window_scan_calls = (
    0x52b48, 0x52e70, 0x52e8c, 0x52ea8,
)
seeded("h.bridge_window_scan", 0x53218, (2, (78, 0x52b48),),
       args=ptr_args, callees=_bridge_window_scan_calls)

# bridge_device_setup 0x5b67c: 175 of 175 instructions reached
_bridge_device_setup_calls = (
    0x58100, 0x6aaf8, 0x6abac, 0x6b0d4,
)
seeded("h.bridge_device_setup", 0x5b67c, (1, (12, 0x58100),),
       args=ptr_args, callees=_bridge_device_setup_calls)

# console_variable_check 0x5dd24: 54 of 142 instructions reached
_console_variable_check_calls = (
    0x5e494, 0x5e4f8, 0x86034, 0x8bab0, 0x8e5fc, 0x8f8e8,
)
seeded("h.console_variable_check", 0x5dd24, ((4, 0x8bab0),),
       args=ptr_args, callees=_console_variable_check_calls)

# fault_handler_tables 0x5ef30: 121 of 400 instructions reached
_fault_handler_tables_calls = (
    0x4b544, 0x4b560, 0x5818c, 0x5f570, 0x8bab0,
)
seeded("h.fault_handler_tables", 0x5ef30, (0, 18, (92, 0x4b544),),
       init=fault_ram, picks={360844: (0, 1)}, callees=_fault_handler_tables_calls)

# clock_ram_write 0x6b45c: 109 of 109 instructions reached
_clock_ram_write_calls = (
    0x53ed4, 0x53f0c, 0x6b200,
)
seeded("h.clock_ram_write", 0x6b45c, ((0, 0x53ed4), 2, 3, 28,),
       args=copy_args, callees=_clock_ram_write_calls)

# nvram_verify 0x6ba84: 137 of 137 instructions reached
_nvram_verify_calls = (
    0x4cc64, 0x5818c, 0x5b080, 0x6b41c, 0x6b45c, 0x6b70c, 0x6b728, 0x6b7dc, 0x6b84c, 0x6b938, 0x6bca8, 0x6c11c, 0x80a28,
    0x80db8, 0x86018, 0x8bab0,
)
seeded("h.nvram_verify", 0x6ba84, ((0, 0x6bca8), (51, 0x6b938), (74, 0x4cc64),),
       callees=_nvram_verify_calls)

# onewire_search_step 0x6c95c: 71 of 121 instructions reached
_onewire_search_step_calls = (
    0x6c7dc, 0x6c808, 0x6c848, 0x6c874,
)
seeded("h.onewire_search_step", 0x6c95c, (0, 14, (16, 0x6c7dc), 17, 68,),
       args=ptr_args, callees=_onewire_search_step_calls)




def move_args(rng):
    """(dst, src, n) inside the buffer window: overlapping, aligned and unaligned, and lengths either side of the 15-byte cut-over."""
    return (BUF + rng.choice((0, 3, 8, 0x100, 0x1001)), BUF + rng.choice((0, 5, 8, 0x80, 0x101, 0x1000)),
            rng.choice((0, 1, 7, 14, 15, 16, 40, 63, 64, 100, 200, 300)), 0)


def char_args(rng):
    """One character: the ones the console routine treats specially and some plain ones."""
    return (rng.choice((10, 13, 9, 8, 0x41, 0x20, 0x7F, 0xFF, 0x1B)), 0, 0, 0)


def probe_args(rng):
    """(address, size) with sizes the probe accepts and a few it does not."""
    return (rng.choice((BUF, BUF + 4, BUF + 3, aw(0x20F00000), 0xFFFFFFFFAFF00000)), rng.choice((1, 2, 4, 8, 3, 0, 16)), 0, 0)


def text_ram(rng):
    """A number or a format string at the start of the buffer window."""
    return [(BUF, rng.choice((b"123", b"-0x1f", b"0777", b"99999999999999", b"  12ab", b"0b101", b"", b"-", b"0", b"0xFFFFFFFF", b"4294967296", b"7f",
                              b"abc", b"%d|%5.2s|%x|%c|%%", b"%-8ld|%lu|%o|%p|%08X|%*d", b"no conversions", b"%s %s", b"%ll", b"%#x %+d")) + b"\0")]


def text_args(rng):
    """A text pointer (or a callback and a text pointer) and a result or argument-list pointer in the buffer window."""
    return (BUF, BUF + 0x800, BUF + 0x400, 0)


def sink_args(rng):
    """(sink, format, argument list): the sink is a function the stub table covers."""
    return (rng.choice((0xFFFFFFFFBFC00000 + 0x8B04C, 0xFFFFFFFFBFC00000 + 0x58100)), BUF, BUF + 0x400, 0)


def nic_args(rng):
    """(buffer, text, length): a text buffer, a source pointer and a length the routine adds to it."""
    return (BUF, BUF + 0x400, rng.choice((1, 2, 8, 20)), 0)


def console_ram(rng):
    """The console queue: the table pointer at 0x20f00028 aimed at per-processor 128-byte records in the buffer window, and the
    multiprocessor flag word at 0x20f318f8."""
    out = [(aw(0x20F00028), (BUF + 0x2000).to_bytes(8, "big")), (aw(0x20F318F8), rng.choice((0, 1)).to_bytes(4, "big"))]
    for cpu in range(2):
        out += [(BUF + 0x2000 + cpu * 128 + o, rng.choice((0, 1, 2, 5, 0x40)).to_bytes(8, "big")) for o in (0, 8)]
    return out


# ---- package i: the 1-wire part readers, the exception vectors, the copy, console and format routines.

# nic_read_page 0x6ce2c: 92 of 104 instructions reached
_nic_read_page_calls = (
    0x6c760, 0x6c874, 0x6c8f0, 0x6ccd8, 0x8bab0,
)
seeded("i.nic_read_page", 0x6ce2c, ((0, 0x8bab0), 5, (20, 0x6c760), 93,),
       args=ptr_args, picks={445656: (0, 0, 0, 1, 4), 444532: (0, 0, 0, 0, 18446744073709551615), 444656: (0, 1, 9, 51, 255, 128, 240), 444256: (0, 0, 45057, 78, 1), 445288: (0, 0, 3), 444380: (0, 0, 1, 18446744073709551615), 444424: (0, 0, 18446744073709551615), 444488: (0, 1, 2, 3, 18446744073709551615), 443764: (0,), 445248: (0, 0, 1), 447264: (0, 1, 2), 447392: (0, 1), 587912: (0, 3), 588172: (0, 1), 446412: (0, 0, 1), 445996: (0, 0, 0, 1, 2, 3)}, callees=_nic_read_page_calls)

# nic_read_mfg 0x6cfcc: 106 of 176 instructions reached
_nic_read_mfg_calls = (
    0x6c760, 0x6c874, 0x6c8f0, 0x6ccd8, 0x6ce2c, 0x8bab0,
)
seeded("i.nic_read_mfg", 0x6cfcc, ((0, 0x6c760), 1, 2, 3, 13,),
       args=ptr_args, picks={445656: (0, 0, 0, 1, 4), 444532: (0, 0, 0, 0, 18446744073709551615), 444656: (0, 1, 9, 51, 255, 128, 240), 444256: (0, 0, 45057, 78, 1), 445288: (0, 0, 3), 444380: (0, 0, 1, 18446744073709551615), 444424: (0, 0, 18446744073709551615), 444488: (0, 1, 2, 3, 18446744073709551615), 443764: (0,), 445248: (0, 0, 1), 447264: (0, 1, 2), 447392: (0, 1), 587912: (0, 3), 588172: (0, 1), 446412: (0, 0, 1), 445996: (0, 0, 0, 1, 2, 3)}, callees=_nic_read_mfg_calls)

# nic_ethernet_address 0x6d498: 116 of 183 instructions reached
_nic_ethernet_address_calls = (
    0x6c574, 0x6c760, 0x6c874, 0x6c8f0, 0x6cb40, 0x6cb68, 0x8bab0,
)
seeded("i.nic_ethernet_address", 0x6d498, ((0, 0x8bab0), 1, 13, 35, (85, 0x6c760),),
       args=ptr_args, picks={445656: (0, 0, 0, 1, 4), 444532: (0, 0, 0, 0, 18446744073709551615), 444656: (0, 1, 9, 51, 255, 128, 240), 444256: (0, 0, 45057, 78, 1), 445288: (0, 0, 3), 444380: (0, 0, 1, 18446744073709551615), 444424: (0, 0, 18446744073709551615), 444488: (0, 1, 2, 3, 18446744073709551615), 443764: (0,), 445248: (0, 0, 1), 447264: (0, 1, 2), 447392: (0, 1), 587912: (0, 3), 588172: (0, 1), 446412: (0, 0, 1), 445996: (0, 0, 0, 1, 2, 3)}, callees=_nic_ethernet_address_calls)

# nic_describe 0x6d868: 168 of 311 instructions reached
_nic_describe_calls = (
    0x6cb68, 0x6cfcc, 0x6d320, 0x6d3a0, 0x8f888, 0x8f98c,
)
seeded("i.nic_describe", 0x6d868, (0, 1, 2, 5, 6, 14, (23, 0x6cb68),),
       args=nic_args, picks={445656: (0, 0, 0, 1, 4), 444532: (0, 0, 0, 0, 18446744073709551615), 444656: (0, 1, 9, 51, 255, 128, 240), 444256: (0, 0, 45057, 78, 1), 445288: (0, 1, 2, 3, 4, 5, 6, 7), 444380: (0, 0, 1, 18446744073709551615), 444424: (0, 0, 18446744073709551615), 444488: (0, 1, 2, 3, 18446744073709551615), 443764: (0,), 445248: (0, 0, 1), 447264: (0, 1, 2), 447392: (0, 1), 587912: (0, 3), 588172: (0, 1), 446412: (0, 0, 1), 445996: (0, 0, 0, 1, 2, 3)}, callees=_nic_describe_calls)

# exception_vectors_install 0x6e470: 125 of 138 instructions reached
_exception_vectors_install_calls = (
    0x4afc0,
)
seeded("i.exception_vectors_install", 0x6e470, ((0, 0x4afc0),),
       callees=_exception_vectors_install_calls)

# bad_address_probe 0x71270: 100 of 105 instructions reached
_bad_address_probe_calls = (
    0x5811c, 0x58130, 0x5818c, 0x6c574, 0x6e19c, 0x6e31c, 0x6e470, 0x8bab0, 0x8e47c,
)
seeded("i.bad_address_probe", 0x71270, ((0, 0x5811c), 1, 6, 10, 19,),
       args=probe_args, picks={360844: (0, 1)}, callees=_bad_address_probe_calls)

# memmove 0x879a0: 330 of 346 instructions reached
seeded("i.memmove", 0x879a0, (0, 2, 3, 8, 42, 57, 114,),
       args=move_args)

# console_putc 0x8b04c: 117 of 117 instructions reached
_console_putc_calls = (
    0x4fa64, 0x5818c, 0x7f818,
)
seeded("i.console_putc", 0x8b04c, (0, (1, 0x4fa64), 2, 4,),
       args=char_args, init=console_ram, picks={360844: (0, 1), 326244: (0, 1), 522264: (0, 1, 18446744073709551615)}, callees=_console_putc_calls)

# console_flush 0x8b220: 214 of 437 instructions reached
_console_flush_calls = (
    0x4fa64, 0x5818c, 0x7f818, 0x8b04c,
)
seeded("i.console_flush", 0x8b220, (1, 5, 25, (44, 0x4fa64), 52,),
       init=console_ram, picks={360844: (0, 1), 326244: (0, 1), 522264: (0, 1, 18446744073709551615)}, callees=_console_flush_calls)

# printf 0x8bab0: 105 of 105 instructions reached
_printf_calls = (
    0x5818c, 0x8b220, 0x8c318,
)
seeded("i.printf", 0x8bab0, ((1, 0x5818c), 6,),
       init=console_ram, picks={360844: (0, 1)}, callees=_printf_calls)

# format_engine 0x8c318: 297 of 643 instructions reached
_format_engine_calls = (
    0x74ccc, 0x74dc4, 0x87858, 0x8ba24, 0x8c2e0, 0x8cd24, 0x8cdd0, 0x8cdec,
)
seeded("i.format_engine", 0x8c318, ((6, 0x8b04c), 8, 13, (90, 0x58100),),
       args=sink_args, init=text_ram, callees=_format_engine_calls)

# parse_number 0x8e5fc: 138 of 159 instructions reached
_parse_number_calls = (
    0x8bab0, 0x8e568,
)
seeded("i.parse_number", 0x8e5fc, (5, 9, (17, 0x8e568), 42,),
       args=text_args, init=text_ram, callees=_parse_number_calls)



# ---- package j: the flash data store, the variable block and table, the formatted-print helpers and the string leaves (slice 2).

STRS = (b"", b"a", b"abc", b"ABC", b"abd", b"Abc1", b"console", b"CONSOLE", b"dbaud=9600", b"name=value", b"x" * 40)
NAMES = (b"console", b"dbaud", b"eaddr", b"path", b"OSLoadOptions", b"netaddr", b"con")
VALS = (b"", b"d", b"9600", b"8N1", b"a=b", b"scsi(0)disk(1)")
VARS = (b"dbaud", b"eaddr", b"autopower", b"AutoLoad", b"console", b"netaddr", b"monitor", b"bootmaster", b"OSLoadOptions", b"diagmode", b"password_key", b"nosuchvar")
BLK = BUF + 0x2000                       # a 2 KiB variable block: pointer table, text from +512, text top at +1792, count at +1800
PDS = XK | 0x20000000                    # the flash data store's window: header, 24 bytes on, 34-byte records, 0xffff
PDSBASE = aw(0x20F268A8 + 2120)          # the global the store's base is read from (the header is at base + 0xf0000)
RECSZ = 34
CALLBACK = 0xFFFFFFFFBFC00000 + 0x58100  # a function the stub table covers, for the routines that call a pointer
# Argument registers each callee of group j takes: the logged calls ignore the rest, which a real callee's leftovers would fill.
JARGS = {0x6B610: 2, 0x6B744: 2, 0x6B808: 1, 0x80A40: 3, 0x80A98: 2, 0x8E5FC: 2, 0x6B45C: 3, 0x6C1EC: 1, 0x6B810: 0, 0x5E4F8: 1, 0x581C4: 0, 0x80DB8: 3,
         0x8BAB0: 2, 0x62908: 1, 0x62B24: 3, 0x62CA0: 2, 0x62778: 2, 0x619DC: 1, 0x63B2C: 1, 0x88100: 3, 0x9051C: 3, 0x810C4: 1, 0x58100: 1, 0x6D498: 3,
         0x62368: 0, 0x8C318: 3, 0x8BDE0: 1, 0x5818C: 0, 0x62394: 1, 0x8F98C: 1, 0x8CD24: 3, 0x62DD8: 2, 0x62F54: 2, 0x6BE94: 2, 0x8BE88: 3}


def str_pair_args(rng):
    """Two strings in the buffer window and a length for the bounded compare."""
    return (BUF, BUF + 0x200, rng.choice((0, 1, 2, 3, 5, 100)), 0)


def str_pair_ram(rng):
    """Equal, case-swapped, prefix and different strings."""
    a = rng.choice(STRS)
    b = rng.choice((a, a.swapcase(), a + b"z", rng.choice(STRS)))
    return [(BUF, a + b"\0"), (BUF + 0x200, b + b"\0")]


def char_pool_args(rng):
    """One byte value: letters, digits, edges of the table and a few others."""
    return (rng.choice((0, 0x41, 0x5A, 0x61, 0x7A, 0x20, 0x30, 0x7F, 0x80, 0xFF, rng.randrange(256))), 0, 0, 0)


def copy_str_args(rng):
    """(destination, source): disjoint strings in the buffer window."""
    return (BUF + 0x400, BUF, 0, 0)


def int_text_args(rng):
    """(buffer, value, base): bases the formatter uses, negative for signed; never 0, which traps."""
    return (BUF + 0x400, rng.choice((0, 1, 9, 10, 255, 4096, M64, 1 << 63, 123456789, M64 - 41)), rng.choice((2, 8, 10, 16, -10, -2, -16, 3)), 0)


def pad_args(rng):
    """(sink, text, width, max length, pad): a text or null, widths either side of 0 and lengths either side of the text's."""
    return (CALLBACK, rng.choice((BUF, 0)), rng.choice((-12, -3, 0, 3, 12, 100)), rng.choice((-1, 0, 1, 5, 20, 300)), rng.choice((0x20, 0x30)))


def hello_ram(rng):
    return [(BUF, rng.choice((b"hello world", b"x", b"")) + b"\0")]


def sprintf_ram(rng):
    """The per-processor records the print routines use: the table at 0x20f00028, a record per processor with its buffer pointer at +32."""
    out = console_ram(rng)
    out += [(BUF + 0x2000 + cpu * 128 + 32, (BUF + 0x3000).to_bytes(8, "big")) for cpu in range(2)]
    return out


def sprintf_args(rng):
    """(buffer, format, ...): the format text sits in the buffer window."""
    return (BUF + 0x400, BUF, 0x1234, 0x5678)


def sprintf_regs(rng):
    return {8: rng.getrandbits(32), 9: rng.getrandbits(32), 10: 0x55, 11: 0xAA}


def sprintf_text(rng):
    return sprintf_ram(rng) + [(BUF, rng.choice((b"%s", b"%02x", b"no conversion")) + b"\0")]


def block_ram(rng):
    """A variable block with 0 to 62 records `name=value`, names from a small pool so lookups hit and miss, then the name and the value to find or add."""
    n = rng.choice((0, 1, 2, 5, 20, 62))
    out, top = [], BLK + 512
    for i in range(n):
        txt = rng.choice(NAMES[:6]) + b"=" + rng.choice(VALS) + b"\0"
        out += [(top, txt), (BLK + 8 * i, top.to_bytes(8, "big"))]
        top += len(txt)
    out += [(BLK + 8 * n, bytes(8)), (BLK + 1792, top.to_bytes(8, "big")), (BLK + 1800, n.to_bytes(4, "big"))]
    value = rng.choice(VALS + (b"v" * 700,))
    return out + [(BUF, rng.choice(NAMES + (b"CONSOLE", b"Path")) + b"\0"), (BUF + 0x100, value + b"\0")]


def block_args(rng):
    """(name, block, copy buffer or null) for the remover."""
    return (BUF, BLK, rng.choice((0, BUF + 0x300)), 0)


def block_pair_args(rng):
    """(name, value, block) for the adder and the replacer."""
    return (BUF, BUF + 0x100, BLK, 0)


def block_remove_args(rng):
    return (BUF, BLK, 0, 0)


def pds_ram(rng):
    """The flash data store: the base the header is found from, the header (or not) and 0 to 4 records of a fixed size, some erased, then the end marker."""
    out = [(PDSBASE, (0x20000000 - 0xF0000).to_bytes(8, "big")), (PDSBASE + 8, rng.choice((0, 1, PDS + 0x30)).to_bytes(8, "big")),
           (PDSBASE + 16, rng.choice((0, 0, 7)).to_bytes(8, "big")), (PDS, rng.choice((b"FPDS", b"FPDS", b"fpds")))]
    for i in range(rng.choice((0, 1, 2, 4))):
        txt = (rng.choice(NAMES[:6]) + rng.choice((b"=1", b"=", b"")) + b"\0").ljust(RECSZ - 4, b"\0")
        out.append((PDS + 24 + RECSZ * i, (rng.choice((0x100, 0x200, 0x300)) | (RECSZ - 4) // 2).to_bytes(2, "big")
                    + rng.choice((b"\0\0", b"\xff\xff")) + txt))
    out.append((PDS + 24 + RECSZ * 4, b"\xff\xff"))
    return out + [(BUF, rng.choice(NAMES) + b"\0"), (BUF + 0x100, rng.choice(VALS) + b"\0"), (BUF + 0x604, rng.choice((b"dbaud=9600", b"novalue", b"x=")) + b"\0"),
                  (BUF + 0x644, rng.choice((b"console=d", b"eaddr=0")) + b"\0")]


def pds_next_args(rng):
    """(previous record or null, type mask)."""
    return (rng.choice((0, 0, PDS + 24, PDS + 24 + RECSZ, PDS + 24 + 3 * RECSZ, PDS + 0x30, 0xF000)), rng.choice((0x100, 0x200, 0x300, 0xFF00, 0)), 0, 0)


def pds_find_args(rng):
    return (rng.choice((0, PDS + 24)), BUF, 0, 0)


def pds_callback_args(rng):
    """(callback, argument)."""
    return (rng.choice((CALLBACK, 0)), rng.choice((0, 5, BUF)), 0, 0)


def pds_set_args(rng):
    """(name, value): the value may be null or empty, which removes the record."""
    return (BUF, rng.choice((0, BUF + 0x100)), 0, 0)


def pds_locate_args(rng):
    return (rng.choice((0, 1)), 0, 0, 0)


def var_args(rng):
    """(name, value, mode) for the variable setters: values the setter tells apart."""
    return (BUF, rng.choice((0, BUF + 0x100, BUF + 0x180)), rng.choice((0, 1, 2)), 0)


def var_ram(rng):
    return [(BUF, rng.choice(VARS) + b"\0"), (BUF + 0x100, rng.choice((b"9600", b"", b"d", b"x" * 5)) + b"\0"), (BUF + 0x180, b"*\0"),
            (BUF + 0x700, rng.choice((b"console", b"dbaud", b"d", b"")) + b"\0"),
            (aw(0x20F23E54), rng.choice((0, 1, 2)).to_bytes(4, "big"))]


def var_apply_args(rng):
    return (BUF, rng.choice((BUF + 0x100, BUF + 0x180)), 0, 0)


def eaddr_args(rng):
    """(buffer, result pointer or null, length)."""
    return (BUF + 0x200, rng.choice((0, BUF + 0x300)), BUF + 0x240, 0)


def six_bytes_ram(rng):
    return [(BUF, bytes(rng.getrandbits(8) for _ in range(6)))]


def six_bytes_args(rng):
    return (BUF, 0, 0, 0)


# var_set 0x4a21c: 114 of 131 instructions reached
_var_set_calls = (
    0x6b610, 0x6b808, 0x80a40, 0x80a98, 0x8e5fc,
)
seeded("j.var_set", 0x4a21c, (2, (3, 0x80a98), 7, 8, (113, 0x6b610),),
       args=var_args, init=var_ram, picks={439824: (0, 1, 2, 7), 440328: (0, 1)}, real=(581584, 581520), nargs=JARGS, callees=_var_set_calls)

# pds_locate 0x62394: 93 of 93 instructions reached
_pds_locate_calls = (
    0x619dc, 0x62368, 0x63b2c, 0x88100, 0x8bab0,
)
seeded("j.pds_locate", 0x62394, (1, (6, 0x619dc), (16, 0x62368),),
       args=pds_locate_args, init=pds_ram, picks={557312: (0, 65535, 18446744073709551615), 402280: (0, 1, 2)}, nargs=JARGS, callees=_pds_locate_calls)

# pds_ensure 0x62508: 16 of 16 instructions reached
_pds_ensure_calls = (
    0x62394,
)
seeded("j.pds_ensure", 0x62508, ((0, 0x62394),),
       init=pds_ram, nargs=JARGS, callees=_pds_ensure_calls)

# pds_next 0x62778: 88 of 100 instructions reached
_pds_next_calls = (
    0x8bab0,
)
seeded("j.pds_next", 0x62778, (0, (1, 0x8bab0), 3, 4, 8,),
       args=pds_next_args, init=pds_ram, nargs=JARGS, callees=_pds_next_calls)

# pds_find 0x62ca0: 39 of 39 instructions reached
_pds_find_calls = (
    0x62778,
)
seeded("j.pds_find", 0x62ca0, ((52, 0x62778),),
       args=pds_find_args, init=pds_ram, picks={403320: (0, 18446744071563118080, 18446744071563118144)}, real=(588172, 581760, 581520, 588104, 587912, 588008), nargs=JARGS, callees=_pds_find_calls)

# pds_enumerate 0x62dd8: 72 of 72 instructions reached
_pds_enumerate_calls = (
    0x62508, 0x62778, 0x8bab0, 0x58100,
)
seeded("j.pds_enumerate", 0x62dd8, (1, 2, (99, 0x58100),),
       args=pds_callback_args, init=pds_ram, picks={403320: (0, 18446744071563118080, 18446744071563118144)}, real=(588172, 581760, 581520, 588104, 587912, 588008), nargs=JARGS, callees=_pds_enumerate_calls)

# pds_set 0x62f54: 89 of 91 instructions reached
_pds_set_calls = (
    0x62908, 0x62b24, 0x62ca0, 0x8bab0, 0x8be88,
)
seeded("j.pds_set", 0x62f54, (5, 6, (8, 0x62908), (28, 0x8bab0),),
       args=pds_set_args, init=pds_ram, picks={404640: (0, 18446744071563118080, 18446744071563118144), 573064: (0, 5, 127, 128, 200), 403720: (0, 1), 404260: (0, 1)}, real=(588172, 581760, 581520, 588104, 587912, 588008), nargs=JARGS, callees=_pds_set_calls)

# call_var_apply 0x6b610: 7 of 7 instructions reached
_call_var_apply_calls = (
    0x6be94,
)
seeded("j.call_var_apply", 0x6b610, ((0, 0x6be94),),
       nargs=JARGS, callees=_call_var_apply_calls)

# call_pds_enumerate 0x6b728: 7 of 7 instructions reached
_call_pds_enumerate_calls = (
    0x62dd8,
)
seeded("j.call_pds_enumerate", 0x6b728, ((0, 0x62dd8),),
       nargs=JARGS, callees=_call_pds_enumerate_calls)

# call_pds_set 0x6b744: 7 of 7 instructions reached
_call_pds_set_calls = (
    0x62f54,
)
seeded("j.call_pds_set", 0x6b744, ((0, 0x62f54),),
       nargs=JARGS, callees=_call_pds_set_calls)

# post_event 0x6b7dc: 11 of 11 instructions reached
_post_event_calls = (
    0x6b45c,
)
seeded("j.post_event", 0x6b7dc, ((0, 0x6b45c),),
       nargs=JARGS, callees=_post_event_calls)

# var_apply 0x6be94: 141 of 162 instructions reached
_var_apply_calls = (
    0x581c4, 0x5e4f8, 0x6b45c, 0x6b744, 0x6b810, 0x6c1ec, 0x80db8, 0x8bab0,
)
seeded("j.var_apply", 0x6be94, ((1, 0x581c4), (2, 0x6b744), (7, 0x5e4f8), (55, 0x6b810), 68,),
       args=var_apply_args, init=var_ram, picks={386296: (18446744071563118336,), 439388: (0, 1, 7), 442860: (0, 18446744071563118336), 440336: (0, 1)}, real=(588172, 581760, 581520, 588104, 587912, 588008, 581584), nargs=JARGS, callees=_var_apply_calls)

# format_address 0x6c11c: 52 of 52 instructions reached
_format_address_calls = (
    0x8be88,
)
seeded("j.format_address", 0x6c11c, ((0, 0x8be88),),
       args=six_bytes_args, init=six_bytes_ram, nargs=JARGS, callees=_format_address_calls)

# ethernet_address_retry 0x6d774: 61 of 61 instructions reached
_ethernet_address_retry_calls = (
    0x6d498, 0x8bab0,
)
seeded("j.ethernet_address_retry", 0x6d774, (4, (8, 0x6d498),),
       args=eaddr_args, picks={447640: (0, 1, 3, 9)}, nargs=JARGS, callees=_ethernet_address_retry_calls)

# block_set 0x80a40: 22 of 22 instructions reached
_block_set_calls = (
    0x80ab4, 0x80db8,
)
seeded("j.block_set", 0x80a40, ((0, 0x80ab4),),
       args=block_pair_args, init=block_ram, real=(588172, 581760, 581520, 588104, 587912, 588008), nargs=JARGS, callees=_block_set_calls)

# block_remove_all 0x80a98: 7 of 7 instructions reached
_block_remove_all_calls = (
    0x80ab4,
)
seeded("j.block_remove_all", 0x80a98, ((0, 0x80ab4),),
       args=block_remove_args, init=block_ram, real=(588172, 581760, 581520, 588104, 587912, 588008), nargs=JARGS, callees=_block_remove_all_calls)

# block_remove 0x80ab4: 69 of 70 instructions reached
_block_remove_calls = (
    0x9051c,
)
seeded("j.block_remove", 0x80ab4, ((6, 0x9051c),),
       args=block_args, init=block_ram, real=(588172, 581760, 581520, 588104, 587912, 588008), nargs=JARGS, callees=_block_remove_calls)

# block_add 0x80db8: 89 of 100 instructions reached
_block_add_calls = (
    0x810c4, 0x8bab0,
)
seeded("j.block_add", 0x80db8, (0, (12, 0x810c4),),
       args=block_pair_args, init=block_ram, real=(588172, 581760, 581520, 588104, 587912, 588008), nargs=JARGS, callees=_block_add_calls)

# var_set_one 0x86018: 7 of 7 instructions reached
_var_set_one_calls = (
    0x4a21c,
)
seeded("j.var_set_one", 0x86018, ((0, 0x4a21c),),
       nargs=JARGS, callees=_var_set_one_calls)

# sprintf_sink 0x8bde0: 42 of 42 instructions reached
_sprintf_sink_calls = (
    0x5818c,
)
seeded("j.sprintf_sink", 0x8bde0, (0, (1, 0x5818c),),
       init=sprintf_ram, picks={360844: (0, 1)}, nargs=JARGS, callees=_sprintf_sink_calls)

# sprintf 0x8be88: 58 of 58 instructions reached
_sprintf_calls = (
    0x5818c, 0x8bde0, 0x8c318, 0x8f98c,
)
seeded("j.sprintf", 0x8be88, (0, (3, 0x5818c),),
       args=sprintf_args, regs=sprintf_regs, init=sprintf_text, picks={360844: (0, 1), 588172: (0, 5, 20)}, nargs=JARGS, callees=_sprintf_calls)

# int_to_text 0x8cd24: 43 of 43 instructions reached
seeded("j.int_to_text", 0x8cd24, (2,),
       args=int_text_args)

# call_int_to_text 0x8cdd0: 7 of 7 instructions reached
_call_int_to_text_calls = (
    0x8cd24,
)
seeded("j.call_int_to_text", 0x8cdd0, ((0, 0x8cd24),),
       args=int_text_args, nargs=JARGS, callees=_call_int_to_text_calls)

# pad_field 0x8cdec: 83 of 83 instructions reached
_pad_field_calls = (
    0x58100,
)
seeded("j.pad_field", 0x8cdec, ((0, 0x58100), 24,),
       args=pad_args, init=hello_ram, real=(588172,), nargs=JARGS, callees=_pad_field_calls)

# fold_case 0x8df90: 16 of 16 instructions reached
seeded("j.fold_case", 0x8df90, (0, 1, 2, 3, 4, 5, 6, 7, 8, 9,),
       args=char_pool_args)

# str_casecmp 0x8dfd0: 44 of 44 instructions reached
seeded("j.str_casecmp", 0x8dfd0, (0, 2,),
       args=str_pair_args, init=str_pair_ram, real=(581520, 581584))

# str_ncasecmp 0x8e080: 48 of 48 instructions reached
seeded("j.str_ncasecmp", 0x8e080, (1, 4, 12,),
       args=str_pair_args, init=str_pair_ram, real=(581520, 581584))

# str_compare 0x8f8e8: 24 of 24 instructions reached
seeded("j.str_compare", 0x8f8e8, (0, 1, 2, 3, 4, 5, 6, 7,),
       args=str_pair_args, init=str_pair_ram)

# str_copy 0x8f948: 17 of 17 instructions reached
seeded("j.str_copy", 0x8f948, (0, 1, 2, 3,),
       args=copy_str_args, init=str_pair_ram)


# ---- package k: the first group of slice 3 (reset to the graphical "Running power-on diagnostics..." screen)

KARGS = {0x812CC: 4, 0x81570: 4, 0x61ED8: 1, 0x621E4: 2, 0x379E4: 2, 0x53B14: 1, 0x81770: 2, 0x87F08: 2, 0x80528: 2, 0x86034: 1, 0x4D298: 0, 0x3AB10: 1, 0x41FE4: 1}
REC = BUF + 0x1000                       # a record the pointers in the PROM's globals point to
K_RECORD_SLOT = aw(0x20F000D0)           # the global holding the record pointer fn_351c8, fn_3544c and fn_35218 use
K_WORDS = (0, 1, 2, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFF, 0x100, 0xFF00)


def k_record_ram(rng):
    return [(K_RECORD_SLOT, BE(REC, 8))]


def k_record_words_ram(rng):
    return [(aw(0x20F2FB28), BE(REC, 8)), (REC + 64, BE(rng.choice(K_WORDS), 4)), (REC + 68, BE(rng.choice(K_WORDS), 4))]


def k_halfword_args(rng):
    return (REC, 0, 0, 0)


def k_halfword_ram(rng):
    return [(REC + 26, BE(rng.choice((0, 1, 0xFFFE, 0xFFFF, 0x8000, rng.getrandbits(16))), 2))]


def k_cpu_cp0(rng):
    return {(15, 0): [rng.choice((0x2800 | rng.randrange(256), 0x2800 | rng.randrange(256) | 1 << 16, 0x0E00 | rng.randrange(256), rng.getrandbits(32), 0x80002801))]}


def k_bits_args(rng):
    return (rng.choice((0, 1, 3, 0xFF, 0x80000000, 0xFFFFFFFF, 0x100000000, 0x100000001, M64, 0x55555555, 0xFFFFFFFF80000000, rng.getrandbits(32))), 0, 0, 0)


def k_pair_args(rng):
    return (0, rng.choice(K_WORDS), rng.choice(K_WORDS), 0)


def k_pair_ram(rng):
    return [(aw(0x20F2E0D8), bytes([rng.choice((0, 1, 0x7F))]))]


def k_find_args(rng):
    return (rng.choice((0, 1, 5, 0x1234, BUF)), 0, 0, 0)


def k_find_ram(rng):
    return [(aw(0x20F01B88), BE(rng.choice((0, 1, 5, 0x1234, BUF)), 8)), (aw(0x20F01B88 + 88), BE(rng.choice((0, 1, 5, 0x1234, BUF)), 8))]


def k_push_args(rng):
    return (BUF + 0x200, 0, 0, 0)


def k_push_ram(rng):
    return [(aw(0x20F2FB18), BE(rng.choice((BUF + 0x600, BUF + 0x400)), 8))]


def k_base_args(rng):
    return (rng.choice((XK | 0x1F000000, XK | 0x1F400000, XK | 0x1B000000)), 0, 0, 0)


def k_ticks(rng):
    """HEART's counter: it advances a little, then past any wait."""
    b = rng.getrandbits(20)
    return {0xFFFFFFFFAFF20000: [b + d for d in (0, 0, 5, 50, 500, 5000, 70000, 500000, 5000000)]}


def k_wait_args(rng):
    return (rng.choice((0, 1, 2, 10, 1000)), 0, 0, 0)


def k_global_args(rng):
    return (rng.choice(ARGPOOL), 0, 0, 0)


def k_node_args(rng):
    return (rng.choice((BUF, BUF + 0x40)), 0, 0, 0)


def k_node_ram(rng):
    return [(BUF + 8 * i, BE(rng.choice(K_WORDS), 8)) for i in range(0, 20)]


def k_count_args(rng):
    return (rng.choice((0, 1, 2, 3, 100)), rng.choice((0, 1, 8, 24, 4096)), 0, 0)


def k_flags_ram(rng):
    return [(REC, BE(rng.choice((0, 0x4, 0x10, 0x14, 0x5)), 4)), (REC + 4, BE(rng.choice(K_WORDS), 4)), (REC + 8, BE(rng.choice((0, 100, 4096, 0xFFFFFFFF)), 4)),
            (REC + 64, BE(rng.choice((0, 1, 3, 8)), 4))]


def k_flags_args(rng):
    return (REC, BUF + 0x300, BUF + 0x308, 0)


def k_swap_args(rng):
    return (BUF + 0x400, rng.choice((0, 1, 3, 4, 7, 8, 16, 33, M64 - 4, M64 - 1)), 0, 0)


def k_swap_ram(rng):
    return [(BUF + 0x400, bytes(rng.getrandbits(8) for _ in range(64)))]


def k_slot_args(rng):
    return (BUF + 0x800, rng.choice((0, 1, 2, 3)), 0, 0)


def k_slot_ram(rng):
    out = [(BUF + 0x800 + 136 + 4 * r, BE(rng.choice((1, 3, 6, 7)), 4)) for r in range(4)]
    full = rng.choice((0, 0.5, 1))
    out += [(BUF + 0x800 + 200 + 8 * (r * 8 + s), BE(int(rng.random() < full), 8)) for r in range(4) for s in range(8)]
    return out


def k_index_args(rng):
    return (0, rng.choice((0, 1)), 0, 0)


def k_index_ram(rng):
    return [(aw(0x20F019E8 + 416 + 24 + 88 * i), BE(rng.choice((0, 0, 1, 0x1234)), 4)) for i in range(2)]


def k_object_args(rng):
    return (BUF, 0, 0, 0)


def k_object_ram(rng):
    return [(BUF + 48, BE(CALLBACK, 8))]


def k_var_ram(rng):
    return [(BUF + 8, rng.choice((b"v1\0", b"x\0", b"\0", b"vbc\0")))]


# nothing_3a4e4 0x3a4e4, nothing_43e0c 0x43e0c, nothing_84bf8 0x84bf8: 2 of 2 instructions reached
for _off in (0x3A4E4, 0x43E0C, 0x84BF8):
    seeded("k.nothing_%05x" % _off, _off, (0,))

# read_config 0x54024: 4 of 4 instructions reached
seeded("k.read_config", 0x54024, (0, 1, 2, 3), cp0=((16, 0),))

# set_flag_26 0x83210: 4 of 4 instructions reached
seeded("k.set_flag_26", 0x83210, (0, 1, 2, 3), args=k_halfword_args, init=k_halfword_ram, ret_bits=0)

# window_2100_0000 0x34c94: 5 of 5 instructions reached
seeded("k.window_2100_0000", 0x34C94, (0,))

# clear_heart_bits 0x3b7d0: 6 of 6 instructions reached
seeded("k.clear_heart_bits", 0x3B7D0, (0, 1, 2, 3), ret_bits=0)

# table_entry_e8 0x51a54: 8 of 8 instructions reached
seeded("k.table_entry_e8", 0x51A54, (0,))
# table_entry_f0 0x51a74: 8 of 8 instructions reached
seeded("k.table_entry_f0", 0x51A74, (0,))

# set_record_136 0x351c8: 10 of 10 instructions reached
seeded("k.set_record_136", 0x351C8, (0, 1), init=k_record_ram, ret_bits=0)
# set_record_88 0x3544c: 11 of 11 instructions reached
seeded("k.set_record_88", 0x3544C, (0, 1), init=k_record_ram, ret_bits=0)
# set_record_140_76 0x35218: 12 of 12 instructions reached
seeded("k.set_record_140_76", 0x35218, (0, 1), init=k_record_ram, ret_bits=0)

# store_global_1900 0x8bf70: 10 of 10 instructions reached
seeded("k.store_global_1900", 0x8BF70, (0, 1, 2, 3), args=k_global_args, ret_bits=0)

# record_word_68 0x83828: 11 of 11 instructions reached
seeded("k.record_word_68", 0x83828, (0, 1, 2, 3), init=k_record_words_ram)
# record_word_64 0x83854: 11 of 11 instructions reached
seeded("k.record_word_64", 0x83854, (0, 1, 2, 3), init=k_record_words_ram)

# cpu_revision 0x53fa4: 12 of 12 instructions reached
seeded("k.cpu_revision", 0x53FA4, (0, 1, 2, 3, 4, 5), cp0=k_cpu_cp0)

# count_bits 0x7fe34: 13 of 13 instructions reached
seeded("k.count_bits", 0x7FE34, tuple(range(12)), args=k_bits_args)

# store_pair 0x78ea0: 13 of 13 instructions reached
seeded("k.store_pair", 0x78EA0, (0, 1, 2, 3, 4, 5), args=k_pair_args, init=k_pair_ram, ret_bits=0)

# find_record 0x4106c: 17 of 17 instructions reached
seeded("k.find_record", 0x4106C, tuple(range(8)), args=k_find_args, init=k_find_ram)

# list_push 0x82f54: 15 of 15 instructions reached
seeded("k.list_push", 0x82F54, (0, 1), args=k_push_args, init=k_push_ram, ret_bits=0)

# init_block 0x3b9d4: 24 of 24 instructions reached
seeded("k.init_block", 0x3B9D4, (0, 1, 2), args=k_base_args, ret_bits=0)

# wait_n_ticks 0x392ec: 16 of 16 instructions reached
seeded("k.wait_n_ticks", 0x392EC, (0, 1, 2, 3), args=k_wait_args, devmap=k_ticks)
# wait_125000 0x58150: 15 of 15 instructions reached
seeded("k.wait_125000", 0x58150, (0, 1, 2), devmap=k_ticks, cp0=((9, 0),))

# call_812cc 0x412f8: 7 of 7 instructions reached
seeded("k.call_812cc", 0x412F8, (0, 1), callees=(0x812CC,), nargs=KARGS)
# call_81570 0x41314: 7 of 7 instructions reached
seeded("k.call_81570", 0x41314, (0, 1), callees=(0x81570,), nargs=KARGS)
# call_pointer 0x83798: 9 of 9 instructions reached
seeded("k.call_pointer", 0x83798, (0, 1), args=k_object_args, init=k_object_ram, callees=(0x58100,), nargs={0x58100: 2})
# make_record_62368 0x62368: 11 of 11 instructions reached
seeded("k.make_record_62368", 0x62368, (0, 1), callees=(0x61ED8, 0x621E4), nargs=KARGS)
# clear_record_430f4 0x430f4: 13 of 13 instructions reached
seeded("k.clear_record_430f4", 0x430F4, (0, 1), args=k_node_args, init=k_node_ram, callees=(0x41FE4,), nargs=KARGS)
# call_379e4 0x3a790: 14 of 14 instructions reached
seeded("k.call_379e4", 0x3A790, (0, 1), callees=(0x379E4,), nargs=KARGS)
# call_53b14 0x4fdd4: 16 of 16 instructions reached
seeded("k.call_53b14", 0x4FDD4, (0, 1), callees=(0x53B14,), nargs=KARGS)
# call_81770 0x81880: 18 of 18 instructions reached
seeded("k.call_81770", 0x81880, (0, 1, 2, 3), args=k_node_args, init=k_node_ram, callees=(0x81770,), nargs=KARGS)
# alloc_zeroed 0x81720: 20 of 20 instructions reached
seeded("k.alloc_zeroed", 0x81720, (0, 1, 2, 3), args=k_count_args, callees=(0x812CC, 0x87F08), picks={0x812CC: (0, BUF)}, nargs=KARGS)
# alloc_or_report 0x833d8: 24 of 24 instructions reached
seeded("k.alloc_or_report", 0x833D8, (0, 1, 2), callees=(0x812CC, 0x80528), picks={0x812CC: (0, BUF)}, nargs=KARGS)
# tlb_clear 0x31e90: 17 of 17 instructions reached
seeded("k.tlb_clear", 0x31E90, (0,))
# describe_record 0x64028: 21 of 21 instructions reached
seeded("k.describe_record", 0x64028, tuple(range(8)), args=k_flags_args, init=k_flags_ram)
# swap_words 0x44298: 23 of 23 instructions reached
seeded("k.swap_words", 0x44298, tuple(range(8)), args=k_swap_args, init=k_swap_ram)
# next_slot 0x447ec: 25 of 25 instructions reached
seeded("k.next_slot", 0x447EC, tuple(range(8)), args=k_slot_args, init=k_slot_ram)
# variable_is_v 0x6df08: 24 of 25 instructions reached (the rest is dead: a word after an unconditional branch)
seeded("k.variable_is_v", 0x6DF08, tuple(range(6)), init=k_var_ram, callees=(0x86034, 0x4D298), picks={0x86034: (0, BUF + 8), 0x4D298: (0, 1)}, nargs=KARGS)
# record_word_24 0x3b368: 26 of 26 instructions reached
seeded("k.record_word_24", 0x3B368, tuple(range(6)), args=k_index_args, init=k_index_ram, callees=(0x3AB10,), picks={0x3AB10: (0, 1, 7)}, nargs=KARGS)


# query_type 0x3a6d0: the answer's type byte is written into the caller's buffer, so the stub is a function
def _query_stub(ok, typ):
    def f(m, a):
        m.model.write(a[1] + 43, bytes([typ]))
        return ok
    return f


for _i, (_ok, _typ, _addr) in enumerate(((M64, 2, 0x9000000019000000), (0, 1, 0x9000000019000000), (0, 2, 0x9000000019000000), (0, 2, 0x9000000019000008))):
    add(Scenario(name="k.query_type.%d" % _i, function=0x3A6D0, args=(_addr,), stubs={0x3B3D0: Stub(_query_stub(_ok, _typ), 2, view=lambda m, a: (a[0],))},
                 ret_bits=64, reach=(("CALL", "fn_3b3d0"),), note="the query's answer: failed, wrong type, the special address, another address"))


# ---- package l: the second group of slice 3

LARGS = {0x84BF8: 1, 0x428D0: 1, 0x82E7C: 0, 0x86034: 1, 0x66308: 1, 0x82C58: 1, 0x66BB0: 2, 0x91D30: 0, 0x58100: 2, 0x8E210: 3, 0x4106C: 1, 0x879A0: 3,
         0x3B158: 2, 0x6B45C: 3, 0x3D230: 4, 0x42320: 1, 0x497B0: 0, 0x498DC: 1, 0x488A0: 1, 0x783AC: 1, 0x40DDC: 1, 0x81720: 2, 0x7FE68: 0, 0x7FF4C: 1,
         0x80024: 2, 0x41314: 1, 0x7FB24: 2, 0x52EA8: 2, 0x655DC: 1, 0x65758: 0, 0x65AC8: 1, 0x65C30: 0, 0x87F08: 2, 0x40894: 4, 0x5AF84: 1, 0x8BE88: 3,
         0x6C574: 1, 0x49A40: 3, 0x61D6C: 0, 0x6B41C: 2, 0x43128: 3, 0x3B368: 2, 0x3B3D0: 2, 0x3AA90: 2, 0x80528: 1, 0x4CEA8: 3, 0x3B9D4: 1}
LHEAD = aw(0x20F2FB18)                   # the list head the callback walkers and the record routines share
BOARD = (XK | 0x1B000000, XK | 0x1B400000, XK | 0x1C000000)


def l_board_args(rng):
    return (rng.choice(BOARD), rng.choice((0, 1, 2, 0xFF)), 0, 0)


def l_head_ram(rng):
    """The circular list at 0x20f2fb18 with 0 to 3 nodes, each carrying the callback at +48."""
    n = rng.choice((0, 1, 2, 3))
    nodes = [BUF + 0x100 * (i + 1) for i in range(n)]
    out = [(LHEAD, BE((nodes[0] if nodes else LHEAD), 8)), (LHEAD + 8, BE(LHEAD, 8)), (LHEAD + 16, BE(BUF + 0x800, 8))]
    for i, nd in enumerate(nodes):
        out += [(nd, BE(nodes[i + 1] if i + 1 < n else LHEAD, 8)), (nd + 48, BE(CALLBACK, 8))]
    return out


seeded("l.call_list", 0x82E7C, (0, 1, 2, 3), init=l_head_ram, callees=(0x58100,), nargs=LARGS, ret_bits=0)


def l_tail_args(rng):
    return (BUF + 0x400, BUF + 0x500, 0, 0)


def l_tail_ram(rng):
    return [(BUF + 0x400 + 120, BE(rng.choice((0, BUF + 0x600)), 8)), (BUF + 0x400 + 128, BE(BUF + 0x600, 8))]


seeded("l.append_node", 0x42864, (0, 1, 2), args=l_tail_args, init=l_tail_ram, callees=(0x84BF8, 0x428D0), nargs=LARGS)


def l_empty_ram(rng):
    return [(LHEAD, BE(rng.choice((0, LHEAD, BUF + 0x100)), 8)), (LHEAD + 16, BE(rng.choice((0, BUF + 0x800)), 8)),
            (BUF + 0x800 + 136, BE(rng.choice((0, 0xFFFF, 0x0002, 0xFFFD)), 2))]


seeded("l.empty_list", 0x82EE4, tuple(range(8)), init=l_empty_ram, callees=(0x82E7C,), nargs=LARGS, ret_bits=0)


def l_parse_args(rng):
    return (BUF + 0x700, BUF + 0x800, BUF + 0x808, BUF + 0x810)


seeded("l.parse_triple", 0x66398, tuple(range(6)), args=l_parse_args, callees=(0x86034, 0x66308), picks={0x86034: (0, BUF + 0x900)}, nargs=LARGS)


def l_chain_ram(rng):
    return [(aw(0x20F29D28), BE(BUF + 0x700, 8)), (BUF + 0x700, BE(CALLBACK, 8)), (aw(0x20F29D28) + 8, BE(BUF + 0x740, 8))]


seeded("l.start_object", 0x6DE94, (0, 1), init=l_chain_ram, callees=(0x82C58, 0x66BB0, 0x91D30, 0x58100), nargs=LARGS, ret_bits=64)


def l_str_args(rng):
    return (BUF + 0xA00, rng.choice(ARGPOOL), 0, 0)


def l_str_ram(rng):
    return [(BUF + 0xA00, rng.choice((b"\0", b"a\0", b"abc\0", b"\x7fz\0"))), (LHEAD + 16, BE(BUF + 0x800, 8))]


seeded("l.print_string", 0x8568C, (0, 1, 2, 3), args=l_str_args, init=l_str_ram, callees=(0x8E210,), nargs=LARGS, ret_bits=0)


def l_block_args(rng):
    return (rng.choice(ARGPOOL), rng.choice((0, 1, 15, 16, 17, 100, 0x7FFFFFF0, 0xFFFFFFF0, 0x80000000, M64)), rng.choice((0, 1, 0xFFFF, 0x12345)), 0)


def l_block_ram(rng):
    return [(LHEAD + 24, BE(BUF + 0xB00, 8)), (BUF + 0xB00 + 48, BE(CALLBACK, 8)), (LHEAD + 32, BE(BUF + 0xB80, 8))]


for _i in range(4):
    seeded("l.call_with_block.%d" % _i, 0x8403C, (_i,), args=l_block_args, init=l_block_ram, ret_bits=64, callees=(0x58100,), nargs=LARGS)


def l_key_args(rng):
    return (rng.choice((0, 1, 5, 0x1234)), BUF + 0xC00, 0, 0)


def l_records_ram(rng):
    return [(aw(0x20F01B88), BE(rng.choice((0, 1, 5, 0x1234)), 8)), (aw(0x20F01B88 + 88), BE(rng.choice((0, 1, 5, 0x1234)), 8)),
            (aw(0x20F01B88 + 16), BE(BUF + 0xD00, 8)), (aw(0x20F01B88 + 88 + 16), BE(BUF + 0xE00, 8))]


seeded("l.copy_to_record", 0x3AA90, (0, 1, 2, 3), args=l_key_args, init=l_records_ram, callees=(0x4106C, 0x879A0, 0x3B158), picks={0x4106C: (0, 1)}, nargs=LARGS)


def l_kind_args(rng):
    return (rng.choice((0, 3, 15, 1, 7)), rng.choice(ARGPOOL), 0, 0)


def l_flag_2144_ram(rng):
    return [(aw(0x20F268A8 + 2144), BE(rng.choice((0, 0, 1)), 4))]


seeded("l.set_variable", 0x61F84, tuple(range(24)), args=l_kind_args, init=l_flag_2144_ram, callees=(0x6B45C,), nargs=LARGS, ret_bits=0)


def l_scan_args(rng):
    return (rng.choice(ARGPOOL), BUF + 0xF00, 0, 0)


def l_scan_ram(rng):
    return [(BUF + 0xF00 + 44, bytes([rng.choice((0, 1, 2, 3))]))]


seeded("l.scan_pairs", 0x3D75C, tuple(range(24)), args=l_scan_args, init=l_scan_ram, callees=(0x3D230,), picks={0x3D230: (0, 0, 0, 0, 0, 1, 5)}, nargs=LARGS)


def l_flush_ram(rng):
    nodes = [BUF + 0x1000 + 0x40 * i for i in range(rng.choice((0, 1, 2, 3)))]
    out = [(aw(0x20F17E40), BE(nodes[0] if nodes else 0, 8))]
    for i, nd in enumerate(nodes):
        out += [(nd, BE(nodes[i + 1] if i + 1 < len(nodes) else 0, 8)), (nd + 8, BE(BUF + 0x1200 + 0x10 * i, 8)),
                (BUF + 0x1200 + 0x10 * i + 8, BE(rng.choice((0, 4, 5, 0x8004, 0x10)), 2))]
    return out


def _flush_stub(m, a):
    rec = int.from_bytes(m.model.read(a[0] + 8, 8), "big")
    hw = int.from_bytes(m.model.read(rec + 8, 2), "big")
    m.model.write(rec + 8, (hw & ~4 & 0xFFFF).to_bytes(2, "big"))
    return 0


for _seed in range(8):
    add(Scenario(name="l.flush_list.s%d" % _seed, function=0x4228C, ram=SEEDRAM, init=l_flush_ram(random.Random(_seed * 7919 + 0x4228C)), fill=_seed | 1 << 40,
                 stubs={0x42320: Stub(_flush_stub, 1)}, ret_bits=0, note="each pass clears bit 2 of the records it finds, so the repeat ends"))

seeded("l.probe_slots", 0x499A8, (0, 1, 2, 3), args=lambda rng: (BUF + 0x1400, 0, 0, 0), callees=(0x497B0, 0x498DC, 0x488A0),
       picks={0x498DC: (0, 0, BUF + 0x1500, 0x1234)}, nargs=LARGS)


def l_fetch_args(rng):
    return (rng.choice((0, 1, 5, 0x1234)), BUF + 0x1600, BUF + 0x1610, 0)


def l_fetch_ram(rng):
    return [(aw(0x20F01B88 + 16), BE(BUF + 0x1700, 8)), (aw(0x20F01B88 + 88 + 16), BE(BUF + 0x1740, 8)),
            (BUF + 0x1700 + 32, BE(rng.getrandbits(32))), (BUF + 0x1740 + 32, BE(rng.getrandbits(32)))]


seeded("l.fetch_halfwords", 0x78FC0, (0, 1, 2, 3), args=l_fetch_args, init=l_fetch_ram, callees=(0x4106C, 0x783AC, 0x40DDC), picks={0x4106C: (0, 1)}, nargs=LARGS)


def l_count_args(rng):
    return (rng.choice((0, 1, 2, 3, M64, 0x80000000)), 0, 0, 0)


seeded("l.make_random_words", 0x800FC, (0, 1, 2, 3, 4), args=l_count_args, callees=(0x81720, 0x7FE68, 0x7FF4C, 0x80024, 0x41314, 0x7FB24),
       picks={0x81720: (BUF + 0x1800,)}, nargs=LARGS)


def l_once_ram(rng):
    return [(aw(0x20F000C8 + 20), BE(rng.choice((0, 0, 1, 7)), 4)), (aw(0x20F000C8 + 16), BE(rng.choice((0, 1, 0xFFFFFFFF, 0x1234)), 4))]


seeded("l.first_call_probe", 0x35248, (0, 1, 2, 3, 4, 5), init=l_once_ram, callees=(0x52EA8,), picks={0x52EA8: (0x510A9, 0, 5)}, nargs=LARGS)


def _answer_stub(word, ok):
    def f(m, a):
        m.model.write(a[0], BE(word))
        return ok
    return f


for _i, (_ok1, _ok2, _ok3, _word) in enumerate(((0, 0, 0, 3), (1, 0, 0, 3), (1, 1, 0, 3), (1, 1, 1, 3), (1, 1, 1, 4), (1, 1, 1, 7), (1, 1, 1, 0xDEADBEEF))):
    add(Scenario(name="l.probe_mode.%d" % _i, function=0x410B0, args=(0x55, BUF + 0x1900), ram=SEEDRAM, init=[(BUF + 0x1900 + 73, b"\x11")], ret_bits=0, out=[(BUF + 0x1900 + 73, 1)],
                 stubs={0x655DC: _ok1, 0x65758: _ok2, 0x65AC8: Stub(_answer_stub(_word, _ok3), 1), 0x65C30: 0},
                 reach=(("CALL", "fn_655dc"),), note="the three probes, then the word's value picks the byte"))

seeded("l.send_frame", 0x409AC, (0, 1, 2), args=lambda rng: (rng.choice(BOARD), 0, 0, 0), callees=(0x87F08, 0x40894), nargs=LARGS)


def l_slot_args(rng):
    return (rng.choice((0, 1, 2, 3)), 0, 0, 0)


def l_slot_ram(rng):
    return [(aw(0x20F25EE8 + 4 + 4 * n), bytes([rng.choice((0, 0, 1))])) for n in range(4)]


seeded("l.format_slot", 0x5B080, tuple(range(8)), args=l_slot_args, init=l_slot_ram, callees=(0x5AF84, 0x8BE88),
       picks={0x5AF84: (0, 1, 3000000, 0x7FFFFFFF, 0x80000000, 123456789)}, nargs=LARGS)


def l_bytes_args(rng):
    return (rng.choice(BOARD), BUF + 0x1A00, 0, 0)


def l_bytes_ram(rng):
    return [(BUF + 0x1A00 + 56, BE(BUF + 0x1B00, 8)), (BUF + 0x1B00, bytes(rng.getrandbits(8) for _ in range(3)))]


seeded("l.send_three_bytes", 0x3C094, (0, 1, 2), args=l_bytes_args, init=l_bytes_ram, callees=(0x6C574,), nargs=LARGS, ret_bits=64)


def l_slot_record_args(rng):
    return (rng.choice((0, 1)), 0, 0, 0)


def l_slot_record_ram(rng):
    out = []
    for i in range(2):
        r = aw(0x20F19120 + 22152 * i)
        out += [(r + 784, BE(rng.choice((0xFFFF, 0, 1)), 2)), (r + 816, BE(rng.choice((0, BUF + 0x1C00)), 8))]
    out += [(BUF + 0x1C00 + 36, BE(rng.getrandbits(32)))]
    return out


seeded("l.slot_record", 0x498DC, tuple(range(16)), args=l_slot_record_args, init=l_slot_record_ram, callees=(0x49A40,), picks={0x49A40: (0, BUF + 0x1C00)}, nargs=LARGS)


def _copy_stub(m, a):
    m.model.write(a[1], m.model.read(a[0], 4))
    return 0


for _i, (_kind, _flag) in enumerate((k, f) for f in (0, 1) for k in (0, 3, 15, 1, 9)):
    _rng = random.Random(0x61ED8 + _i)
    add(Scenario(name="l.read_setting.s%d" % _i, function=0x61ED8, args=(_kind,), ram=SEEDRAM, fill=_i | 1 << 40,
                 init=[(aw(0x20F268A8 + 2144), BE(_flag, 4)), (BUF + 0x1D00, BE(_rng.getrandbits(32)))],
                 stubs={0x61D6C: [5, 7], 0x6B41C: Stub(BUF + 0x1D00, 2), 0x879A0: Stub(_copy_stub, 3)}, ret_bits=64, note="the three settings and the unsupported kind"))


def l_check_args(rng):
    return (rng.choice((0, 1, 8, 15, 16, 17)), rng.choice((0, 1, 3, 7, 15, 16)), rng.choice((0, 1, 7, 8, 9)), 0)


def l_check_ram(rng):
    tab = aw(0x20F17DC0)
    out = [(tab + 8 * i, BE(rng.choice((0, BUF + 0x1E00)), 8)) for i in range(16)]
    return out + [(BUF + 0x1E00 + 1230, bytes([rng.choice((0, 4, 8, 0x3C, 0x40, 0x0C))]))]


seeded("l.check_pair", 0x432E0, tuple(range(24)), args=l_check_args, init=l_check_ram, callees=(0x43128,), picks={0x43128: (0, 1, 1, 1)}, nargs=LARGS)


def _type_stub(typ, ret):
    def f(m, a):
        m.model.write(a[1] + 43, bytes([typ]))
        return ret
    return f


for _i, (_f368, _f3d0, _f3aa, _f655, _typ) in enumerate(((0, 0, 0, 0, 1), (1, 1, 0, 0, 1), (1, 0, 1, 0, 1), (1, 0, 0, 0, 1), (1, 0, 0, 1, 1), (1, 0, 0, 0, 2), (1, 0, 0, 1, 2))):
    add(Scenario(name="l.query_record.%d" % _i, function=0x3A614, args=(0x9000000019000000,), ram=SEEDRAM, init=[(aw(0x614), b"\x00\x05")],
                 stubs={0x4106C: 1, 0x3B368: _f368, 0x3B3D0: Stub(_type_stub(_typ, _f3d0), 2), 0x3AA90: Stub(_f3aa, 2), 0x655DC: Stub(_f655, 1)},
                 ret_bits=64, note="every early return, then the two counted cases"))


for _i, _a in enumerate((0, 0x1234, 0xFFFFFFFF9FC30100, 0xFFFFFFFFBFFFFFFF, 0xFFFFFFFFC0000000, 0xFFFFFFFFC0000001, 0xFFFFFFFFFFFFFFFF, 0xC0000FBFF0000000, 0xC0000FBFEFFFFFFF, 0x9000000019000000, M64 >> 1)):
    add(Scenario(name="l.phys_mask.%d" % _i, function=0x65440, args=(_a,), stubs={0x80528: Stub(0, 1)}, ret_bits=64, note="the mask, and the report for the top of the address space"))


for _i, _flag in enumerate((0, 0, 1)):
    add(Scenario(name="l.init_slots.%d" % _i, function=0x497B0, ram=SEEDRAM, stubs={0x87F08: Stub(0, 2)}, ret_bits=0,
                 patch=[(0xC1148, BE(_flag))], note="initialises the two records unless the flash word is set"))


def _setting_stub(word, ok):
    def f(m, a):
        m.model.write(a[2], BE(word))
        return ok
    return f


for _i, (_flag, _kind, _word, _ok, _var, _char) in enumerate(((1, 0, 5, 0, 0, b""), (1, 0, 0x1234, M64, 0, b""), (0, 1, 0, 0, BUF + 0x1F00, b"g"), (0, 1, 0, 0, BUF + 0x1F00, b"G"),
                                                           (0, 1, 0, 0, BUF + 0x1F00, b"x"), (0, 1, 0, 0, 0, b""), (0, 0, 0, 0, 0, b""), (0, 2, 0, 0, BUF + 0x1F00, b"g"))):
    add(Scenario(name="l.setting_flag.%d" % _i, function=0x8061C, args=(_kind,), ram=SEEDRAM, init=[(aw(0x20F318F8), BE(_flag)), (BUF + 0x1F00, _char + b"\0")],
                 stubs={0x4CEA8: Stub(_setting_stub(_word, _ok), 3), 0x86034: Stub(_var, 1)}, ret_bits=64,
                 note="the two sources: the setting's word, or the variable's first letter"))


seeded("l.setup_board", 0x3B910, (0, 1, 2, 3), args=lambda rng: (rng.choice(BOARD), rng.choice(ARGPOOL), 0, 0), callees=(0x3B9D4,), nargs=LARGS)

# the leaf routines rebuilt in Rust
seeded("l.board_cmd_bb", 0x78ED4, tuple(range(24)), args=l_board_args, ret_bits=0)
seeded("l.board_mode", 0x3B0D8, tuple(range(24)), args=lambda rng: (rng.choice(BOARD), BUF + 0x2000, 0, 0), init=lambda rng: [(BUF + 0x2000 + 44, bytes([rng.choice((0, 1, 2, 3, 4, 5, 0xFF))]))], ret_bits=0)
seeded("l.board_pair", 0x4114C, tuple(range(24)), args=l_board_args, ret_bits=0)
seeded("l.board_store_n", 0x786E4, tuple(range(24)), args=lambda rng: (rng.choice(BOARD), rng.choice((0, 1, 0x40, 0xFFFFF, 0x100000, 0xFFFFFFFF, 0x1_0000_0001, M64)), 0, 0), ret_bits=0)
seeded("l.board_set_color", 0x40A4C, tuple(range(24)), args=l_board_args, init=lambda rng: [(aw(0x20F01C48), BE(rng.getrandbits(32)))], ret_bits=0)
seeded("l.set_board_words", 0x352E4, tuple(range(6)), args=lambda rng: (rng.choice((0, 1, 2, 0xFF, 0x1234, 0xFFFFFFFF, 0x1_0000_0003, M64)), 0, 0, 0),
       init=lambda rng: [(aw(0x20F000C8), BE(BUF + 0x2100, 8)), (aw(0x20F000D0), BE(BUF + 0x2200, 8))])


def l_global_ram(rng):
    return [(aw(0x20F2FA50), BE(rng.choice(BOARD), 8)), (aw(0x20F2FA50 + 12), BE(rng.getrandbits(32)))]


seeded("l.board_read_word", 0x7FDAC, tuple(range(4)), args=lambda rng: (BUF + 0x2300, 0, 0, 0), init=l_global_ram, ret_bits=0)
seeded("l.board_write_word", 0x7FCF8, tuple(range(4)), args=lambda rng: (rng.choice((0, 1, 0xFFFFFFFF, 0x1_0000_0005, M64, 0x12345678)), 0, 0, 0), init=l_global_ram, ret_bits=0)
seeded("l.nearer_white", 0x6640C, tuple(range(12)),
       args=lambda rng: tuple(rng.choice((0, 1, 0x7F, 0x80, 0xFE, 0xFF, 0x100, 0xFFFFFFFF, 0x1_0000_0002, M64, rng.randrange(256))) for _ in range(3)) + (0,))


def l_str_copy_args(rng):
    return (BUF + 0x2400, BUF + 0x2500, rng.choice((M64, 0, 1, 2, 3, 5, 9, 12, 0x1_0000_0003)), 0)


def l_str_copy_ram(rng):
    return [(BUF + 0x2400, b"\xaa" * 24), (BUF + 0x2500, rng.choice((b"\0", b"a\0", b"abc\0", b"abcdefgh\0", b"abcdefghijklmnop\0")))]


seeded("l.strncpy_pad", 0x9051C, tuple(range(12)), args=l_str_copy_args, init=l_str_copy_ram)


def l_arena_ram(rng):
    return [(aw(0x20F2FAE8 + 32), BE(aw(0x20FB1B28 - rng.choice((0, 0x10, 0x20, 0x100, 0x1000, 0x80000))), 8))]


seeded("l.arena_alloc", 0x814D4, tuple(range(10)), args=lambda rng: (rng.choice((0, 1, 15, 16, 17, 0x20, 0x100, 0x1000, 0x80000, M64)), 0, 0, 0), init=l_arena_ram)
seeded("l.board_send_bytes", 0x3BB3C, (0, 1, 2), args=lambda rng: (rng.choice(BOARD), BUF + 0x2600, 0, 0), init=lambda rng: [(BUF + 0x2600, bytes(rng.getrandbits(8) for _ in range(7)))], ret_bits=0)
seeded("l.init_table", 0x68784, (0,))


def l_edge_dev(n):
    """The FIFO count just at the wait's limit, then under it; the ready byte at 112, then 111."""
    return lambda rng: {BOARD[0] + 0x20100: [2 * n - 1 + 32 * rng.getrandbits(2), 2 * n - 2 + 32 * rng.getrandbits(2), 0],
                        BOARD[0] + 0x20008: [0x70 | rng.getrandbits(8) << 8, 0x6F | rng.getrandbits(8) << 8, 0x6F]}


for _name, _fn, _n in (("board_cmd_bb", 0x78ED4, 7), ("board_mode", 0x3B0D8, 5), ("board_pair", 0x4114C, 6), ("board_set_color", 0x40A4C, 8)):
    seeded("l.%s_edge" % _name, _fn, (0, 1, 2, 3), args=lambda rng: (BOARD[0], rng.choice((0, 1)), 0, 0), devmap=l_edge_dev(_n),
           init=lambda rng: [(BUF + 0x2000 + 44, bytes([rng.choice((0, 1, 2, 5))])), (aw(0x20F01C48), BE(rng.getrandbits(32)))], ret_bits=0)
seeded("l.board_store_n_edge", 0x786E4, (0, 1, 2, 3), args=lambda rng: (BOARD[0], rng.choice((1, 0xFFFFF)), 0, 0), devmap=l_edge_dev(0), ret_bits=0)
seeded("l.board_send_bytes_edge", 0x3BB3C, (0, 1, 2, 3), args=lambda rng: (BOARD[0], BUF + 0x2600, 0, 0), ret_bits=0,
       devmap=lambda rng: {BOARD[0] + 0x20100: [rng.choice((1, 2, 3, 32 + 1, 0x1F)), rng.choice((1, 2, 0)), 0, 0, 1, 0]},
       init=lambda rng: [(BUF + 0x2600, bytes(rng.getrandbits(8) for _ in range(7)))])
for _i, _c in enumerate(((127, 127, 128, 0), (127, 128, 128, 0), (128, 128, 128, 0), (128, 128, 129, 0), (0xFF, 0xFF, 0, 0))):
    seeded("l.nearer_white_edge.%d" % _i, 0x6640C, (0,), args=lambda rng, _c=_c: _c)


# ---- package m: the third group of slice 3
# Every function here is SGI's sequence, so the scenarios show which paths a run reaches; the rebuilt bytes equal SGI's.

MPTRS = (BUF + 0x100, BUF + 0x2000, BUF + 0x4000)
METHOD = 0xFFFFFFFFBFC00000 + 0x84BF8         # a function the stub table covers, for the routines that call a method pointer
MOBJ = BUF + 0x3400                           # an object whose table (+0) holds METHOD at +8, +24 and +48
MFONT = BUF + 0x3600                          # the font table the text routines read: three entries of 24 bytes under it


def m_object_ram(rng):
    """The object at MOBJ: its table at +0 with methods at +8, +24 and +48, a handle at +8, a width at +68, the font table at +16."""
    out = [(MOBJ, BE(BUF + 0x3500, 8)), (MOBJ + 8, BE(0x1234, 8)), (MOBJ + 16, BE(MFONT, 8)), (MOBJ + 68, BE(rng.choice((0, 2, 3, 160)), 4)),
           (MOBJ + 64, BE(rng.choice((0, 2, 3, 100)), 4)), (MOBJ + 72, BE(rng.choice((1, 2, 8)), 4))]
    out += [(BUF + 0x3500 + o, BE(METHOD, 8)) for o in (8, 24, 48)]
    for k in range(3):
        g = BUF + 0x3800 + 0x400 * k
        out += [(MFONT + 24 * k, BE(BUF + 0x3700, 8)), (MFONT + 24 * k + 8, BE(g, 8)), (MFONT + 24 * k + 16, BE(rng.choice((8, 12, 16)), 2))]
        out += [(g + i, bytes(rng.getrandbits(8) for _ in range(8))) for i in range(0, 0x3F0, 8)]
    return out


def m_head_ram(rng):
    """The record at 0x20f2fb18 as the text routines read it: +16 the record with the font table, +24 the method table, +32 its handle."""
    return m_object_ram(rng) + [(LHEAD + 16, BE(BUF + 0x3A00, 8)), (LHEAD + 24, BE(BUF + 0x3500, 8)), (LHEAD + 32, BE(0x77, 8)),
                                (BUF + 0x3A00 + 16, BE(MFONT, 8)), (BUF + 0x3A00 + 48, BE(rng.choice((8, 20, 64)), 4)),
                                (BUF + 0x3A00 + 52, BE(rng.choice((1, 2, 3)), 4))]


# Seeds from a search for clean runs that reach the most of each function; the tuple names its callees (stubbed) in address order.
for _off, _seeds, _callees in (
    (0x34CA8, (43, 85, 0), (0x34C94, 0x34E90, 0x35248, 0x352E4, 0x3536C, 0x3544C, 0x4B140, 0x6B41C, 0x8E5FC)),
    (0x34E90, (0, 6, 17), (0x34F78,)),
    (0x3536C, (1,), (0x351C8, 0x35218, 0x52344, 0x6C574)),
    (0x37214, (96, 0), (0x379E4,)),
    (0x38948, (0, 2, 1, 49, 67, 76, 101), (0x379E4, 0x4468C)),
    (0x391F4, (0, 5), (0x379E4, 0x52B48)),
    (0x3A3B0, (18, 28), (0x3A4EC, 0x3A5C4, 0x3A60C, 0x3A614, 0x3A6D0, 0x44D10, 0x87F08)),
    (0x3A4EC, (1, 26), (0x3A4E4, 0x3AC98, 0x499A8)),
    (0x3B7E8, (7,), (0x3B9D4, 0x4106C, 0x6C574)),
    (0x3BA34, (61, 5, 17), (0x3BBE8, 0x3C864, 0x3CADC, 0x3CD60, 0x3D00C, 0x3D75C, 0x3D7EC, 0x3E654, 0x4106C, 0x4114C, 0x80194)),
    (0x3C6FC, (10,), (0x4106C, 0x412F8, 0x41314, 0x81720, 0x879A0)),
    (0x40894, (79,), (0x40608,)),
    (0x41330, (0, 25), (0x41470, 0x8DEE8)),
    (0x43EA0, (15,), (0x44494, 0x44588, 0x44794, 0x812CC, 0x81570, 0x87F08)),
    (0x44588, (112, 32), (0x432E0, 0x812CC)),
    (0x4468C, (0, 2), (0x43EA0, 0x81880, 0x818C8, 0x879A0, 0x87F08)),
    (0x44D10, (2, 1), (0x44A94, 0x68838, 0x82C58, 0x8BF70)),
    (0x49A40, (0,), (0x6AAC4, 0x6B0D4)),
    (0x53B14, (4,), (0x53A70, 0x53C48, 0x53C8C, 0x8BAB0)),
    (0x5AF84, (23,), (0x58150,)),
    (0x655DC, (4, 0), (0x6C574,)),
    (0x66A98, (2, 4), ()),
    (0x68838, (0,), (0x66BB0, 0x66DBC, 0x67464, 0x68784, 0x82C58, 0x8E140)),
    (0x6DF6C, (1, 9), (0x6DE94, 0x6DF08, 0x82014, 0x830C8, 0x83210, 0x83798, 0x83828, 0x8BAB0)),
    (0x78764, (7, 64), ()),
    (0x7FB24, (2,), ()),
    (0x7FE68, (0, 2), (0x7FB24, 0x7FCF8, 0x7FDAC, 0x7FE34)),
    (0x7FF4C, (0, 3), (0x7FB24, 0x7FC2C)),
    (0x80024, (5, 2), ()),
    (0x80788, (1,), (0x4FDD4,)),
    (0x81570, (1,), ()),
    (0x81770, (5, 0), (0x812CC,)),
    (0x82C58, (14, 10), (0x83828, 0x86034)),
    (0x860D0, (9, 2, 36), (0x81150, 0x8DF90)),
    (0x8E140, (0,), ()),
    (0x8E210, (5,), ()),
    (0x91A58, (51, 12), ()),

):
    seeded("m.f_%05x" % _off, _off, _seeds, ptrs=MPTRS, callees=_callees)

seeded("m.rows", 0x8E140, tuple(range(8)), args=lambda rng: (MOBJ, rng.choice((0, 5, 0x10)), rng.choice((0, 1, 2)), rng.choice((0, 7, 99)), rng.choice((0, 1, 2, 3))),
       init=m_object_ram)
seeded("m.draw_char", 0x8E210, tuple(range(16)),
       args=lambda rng: (MOBJ, rng.choice((0, 1, 6, 7, 0x1F, 0x20, 0x41, 0x7F, 0x80, 0xC2, 0xFF)), rng.choice((0, 1, 2)), 0), init=m_object_ram)
seeded("m.draw_glyph_list", 0x91C10, (0, 1, 2), init=m_head_ram, ret_bits=0)


def m_run_ram(rng):
    return m_head_ram(rng) + [(BUF + 0x3F00, bytes(rng.choice((0, 1, 2, 3, 5, 9, 20)) for _ in range(24)))]


seeded("m.draw_runs", 0x91A58, tuple(range(8)), args=lambda rng: (BUF + 0x3F00, rng.choice((0, 5, 100)), rng.choice((0, 3)), 0), init=m_run_ram, ret_bits=0)


def m_text_ram(rng):
    return m_head_ram(rng) + [(BUF + 0x3F00, rng.choice((b"\0", b"abc\0", b"ab\ncd\0", b"a\n\nb\n\0", b"\x80\x90 x\0", b"\x05\x01\n\x7f\0", b"\nab\0")))]


seeded("m.measure_text", 0x857AC, tuple(range(10)), args=lambda rng: (BUF + 0x3F00, BUF + 0x3F80, BUF + 0x3F90, rng.choice((0, 1, 2))), init=m_text_ram, ret_bits=0)

MWIN = BUF + 0x3000


def m_move_ram(rng):
    n = rng.choice((0, 1, 2, 3))
    nodes = [BUF + 0x3100 + 0x80 * i for i in range(n)]
    out = [(LHEAD, BE(nodes[0] if nodes else LHEAD, 8))] + [(MWIN + o, BE(rng.getrandbits(8), 4)) for o in (28, 32, 36, 40)]
    for i, nd in enumerate(nodes):
        out += [(nd, BE(nodes[i + 1] if i + 1 < n else LHEAD, 8)), (nd + 16, BE(rng.choice((MWIN, MWIN, BUF + 0x3F00)), 8))]
        out += [(nd + o, BE(rng.getrandbits(8), 4)) for o in (28, 32, 36, 40)]
    return out


seeded("m.move_window", 0x830C8, tuple(range(12)), args=lambda rng: (MWIN, rng.choice((0, 1, 5, 100)), rng.choice((0, 2, 9)), 0), init=m_move_ram, ret_bits=0)

_MA = aw(0x20F31B28)
for _i, (_p, _tag, _flags) in enumerate(((0, 0, ()), (_MA + 0x110, 0, ()), (_MA + 0x8, 0xBEEFED, ()), (_MA + 0x110, 0xBEEFED, (1,)), (_MA + 0x110, 0xBEEFED, (0, 1)),
                                         (_MA + 0x110, 0xBEEFED, (0, 0, 1)), (_MA + 0x110, 0xBEEFED, (0, 0, 0, 1)), (_MA + 0x40000000, 0xBEEFED, (1,)))):
    _nodes = [_MA + 0x200 + 0x20 * j for j in range(len(_flags))]
    _init = [(_p - 8, BE(_tag, 8)), (_p - 16, BE(_nodes[0] if _nodes else 0, 8))]
    for _j, _nd in enumerate(_nodes):
        _init += [(_nd, BE(_nodes[_j + 1] if _j + 1 < len(_nodes) else 0, 8)), (_nd + 8, BE(_flags[_j], 8))]
    add(Scenario(name="m.free_block.%d" % _i, function=0x81570, args=(_p,), ram=SEEDRAM + [(_p - 0x100, _p + 0x100)], init=_init, ret_bits=0,
                 note="a null pointer, a missing tag, a header below or past the arena, then the chain of free blocks after the block"))

for _i, (_size, _align, _blk) in enumerate(((40, 3, BUF + 0x3200), (40, 0, BUF + 0x3200), (40, 8, BUF + 0x3200), (40, 16, BUF + 0x3200), (40, 32, 0), (40, 32, BUF + 0x3200),
                                            (40, 32, BUF + 0x3210), (40, 64, BUF + 0x3250), (40, 4096, BUF + 0x3210), (0, 0x10000, BUF + 0x3100))):
    add(Scenario(name="m.aligned_alloc.%d" % _i, function=0x81770, args=(_size, _align), ram=SEEDRAM, stubs={0x812CC: Stub(_blk, 1)}, ret_bits=64,
                 note="a bad alignment, the plain call, and the carve of an aligned block from a larger one"))

MREC, MREQ = BUF + 0x4200, BUF + 0x4300


def m_command_ram(rng):
    return [(MREC + 48, BE(rng.choice((0, 0, 1, 2, 5, 7, 9)), 4)), (MREC + 52, bytes([rng.choice((0, 0, 1))]))]


seeded("m.run_command", 0x43EA0, tuple(range(40)), args=lambda rng: (rng.choice((0, 1)), rng.choice((0, 3)), 0, BUF + 0x4000, 6, BUF + 0x4100, 36), init=m_command_ram,
       callees=(0x44494, 0x44588, 0x44794, 0x812CC, 0x81570, 0x87F08), picks={0x44588: (MREC, MREC, 0), 0x812CC: (MREQ, MREQ, 0)})


def _clock_stub(reads):
    def f(m, a):
        n = m.state["clock"] = m.state.get("clock", 0) + 1
        ret, hw = reads[min(n, len(reads)) - 1]
        m.model.write(a[1], b"".join(BE(v, 2) for v in hw))
        return ret
    return f


_GOOD = (0, (30, 31, 12, 17, 6, 2026))
_BAD = {"call": (128, (30, 31, 12, 17, 6, 2026)), "sec": (0, (60, 31, 12, 17, 6, 2026)), "min": (0, (30, 60, 12, 17, 6, 2026)), "hour": (0, (30, 31, 24, 17, 6, 2026)),
        "day": (0, (30, 31, 12, 32, 6, 2026)), "month": (0, (30, 31, 12, 17, 13, 2026)), "year": (0, (30, 31, 12, 17, 6, 1969))}
for _i, (_name, _reads, _count) in enumerate([("good", [_GOOD], 0)] + [(k, [v, _GOOD], 0) for k, v in _BAD.items()] + [("twice", [_BAD["call"], _GOOD], 1), ("late", [_BAD["call"]], 5)]):
    add(Scenario(name="m.read_clock.%d" % _i, function=0x53B14, args=(BUF + 0x4400,), ram=SEEDRAM, init=[(aw(0x20F25280), BE(_count, 4))], ret_bits=0, out=[(BUF + 0x4400, 14)],
                 stubs={0x53C8C: Stub(_clock_stub(_reads), 2), 0x53A70: 0, 0x53C48: 0, 0x8BAB0: 0}, note="a good read, each field out of range once, and the failure counts"))


def _fold_stub(m, a):
    c = a[0] & 0xFF
    return c | 0x20 if 0x41 <= c <= 0x5A else c


for _i, (_a, _b) in enumerate(((b"PATH\0", b"path=/bin\0"), (b"path=x\0", b"PATH=/bin\0"), (b"pa\0", b"path=/bin\0"), (b"pa\0", b"pbth=1\0"), (b"\0", b"=x\0"), (b"\0", b"\0"),
                               (b"abc\0", b"abd=1\0"), (b"a=\0", b"a=1\0"))):
    add(Scenario(name="m.match_name.%d" % _i, function=0x860D0, args=(BUF + 0x4500, BUF + 0x4540), ram=SEEDRAM, init=[(BUF + 0x4500, _a), (BUF + 0x4540, _b)],
                 stubs={0x8DF90: Stub(_fold_stub, 1)}, ret_bits=64, note="a name against NAME=value: a prefix, the equals sign, a mismatch"))
add(Scenario(name="m.store_cell.0", function=0x860D0, entry=0x86198, args=(BUF + 0x4600,), ram=SEEDRAM, init=[(BUF + 0x4600, BE(0x1234, 8))], stubs={0x81150: Stub(0x5555, 2)}, ret_bits=0,
             reach=(("CALL", "fn_81150"),), note="the routine at the range's end, which has no entry of its own in the function list"))

for _i, (_g, _r1, _r2) in enumerate(((0, 0x55, 0xAA), (0, 0x54, 0xAA), (0, 0x55, 0xA9), (XK | 0x1B000000, 0x55, 0xAA), (XK | 0x1C000000, 0x55, 0xAA))):
    add(Scenario(name="m.probe_scratch.%d" % _i, function=0x655DC, args=(XK | 0x1B000000,), ram=SEEDRAM, init=[(aw(0x20F29CA0), BE(_g, 8))] if _g else [], stubs={0x6C574: 0}, ret_bits=64,
                 dev={XK | 0x1B000000 + 0x70000 + 11272: [_r1, _r2, _r2], XK | 0x1B000000 + 0x70000 + 11400: 0x40},
                 note="the walking 0x55 and 0xaa test of the scratch byte, with each failure and a second board"))

for _i, (_hit, _skip, _present) in enumerate(((0, 0, 1), (3, 0, 1), (6, 0, 1), (3, 1, 1), (6, 2, 1), (None, 0, 1), (3, 0, 0))):
    _dev = {XK | (0x1F000000 - 0x1000000 * k) + 4: 0 for k in range(7)}
    if _hit is not None:
        _dev[XK | (0x1F000000 - 0x1000000 * _hit) + 4] = 0x1234 << 12 | 0x56 << 1 | 1
        _dev[XK | (0x1F000000 - 0x1000000 * min(_hit + 1, 6)) + 4] = 0x1234 << 12 | 0x56 << 1 | 1
    add(Scenario(name="m.find_widget.%d" % _i, function=0x49A40, args=(0x1234, 0x56, _skip), ram=SEEDRAM, dev=_dev, stubs={0x6B0D4: Stub(_present, 2), 0x6AAC4: 0}, ret_bits=64,
                 note="the scan down the widgets: the match, skipped matches, no match, and no widget present"))


def _list_stub(kinds):
    def f(m, a):
        for i, k in enumerate(kinds):
            m.model.write(a[1] + 4 * i, BE(k))
            m.model.write(a[0] + 8 * i, BE(0x100 + i, 8))
        return len(kinds)
    return f


for _i, (_kinds, _r1, _r2, _d) in enumerate((k, a, b, d) for k in ((), (1,), (2,), (1, 2), (2, 1), (3,)) for a, b in ((0, 0), (M64, 0), (0, M64)) for d in (0, 1)):
    add(Scenario(name="m.probe_entries.%d" % _i, function=0x3A3B0, ram=SEEDRAM, ret_bits=64,
                 stubs={0x3A4EC: Stub(_list_stub(_kinds), 2), 0x3A614: _r1, 0x3A6D0: _r2, 0x3A5C4: _r1, 0x3A60C: _r2, 0x44D10: _d, 0x87F08: 0},
                 note="each kind of entry, a failing first or second probe, and the final test"))
add(Scenario(name="m.probe_entries.none", function=0x3A3B0, ram=SEEDRAM, ret_bits=64, stubs={0x3A4EC: M64, 0x44D10: [0, 1], 0x87F08: 0}, note="a negative count"))

for _i, (_t, _b1) in enumerate([(t, 0) for t in range(11)] + [(0x10, 0), (0x11, 0), (0, 0x80), (3, 0x80)]):
    add(Scenario(name="m.report_device.%d" % _i, function=0x38948, args=(1, 2), ram=SEEDRAM, init=[(BUF + 0x4800, bytes([_t, _b1]))], stubs={0x4468C: BUF + 0x4800, 0x379E4: 0}, ret_bits=64,
                 note="each peripheral type's message, the qualifier bit, and a type of ten or more"))
for _i, _r in enumerate((4, 0, 7)):
    add(Scenario(name="m.bridge_slot.%d" % _i, function=0x391F4, args=(3,), ram=SEEDRAM, stubs={0x52B48: _r, 0x379E4: 0}, ret_bits=64, note="the three answers of the probe"))
for _i, (_bit30, _slot, _fill) in enumerate(((0, 1, 0), (1, 1, 0), (1, 0, 0), (0, 0, 0), (1, 1, 5))):
    _key, _p, _tab = BUF + 0x4A00, BUF + 0x4A40, aw(0x20F01C38 + 8)
    add(Scenario(name="m.replace_slot.%d" % _i, function=0x3C6FC, args=(_key, _p), ram=SEEDRAM, fill=_fill and _fill | 1 << 40,
                 init=[(_p, BE(0x40000000 if _bit30 else 0, 4)), (_tab, BE(BUF + 0x4B00 if _slot else 0, 8)), (_p + 24, BE(BUF + 0x4C00, 8)), (_p + 40, BE(BUF + 0x4C80, 8))],
                 stubs={0x4106C: 1, 0x412F8: BUF + 0x4D00, 0x81720: [BUF + 0x4E00, BUF + 0x4E40, BUF + 0x4E80], 0x879A0: 0, 0x41314: 0}, ret_bits=0,
                 note="a new or a replaced slot, with the 36 bytes kept when bit 30 of the record is set"))
for _i, _r in enumerate((0, 1)):
    add(Scenario(name="m.find_record.%d" % _i, function=0x44588, args=(1, 2, 0), ram=SEEDRAM, init=[(aw(0x20F17DC0 + 8), BE(1, 8))], stubs={0x432E0: _r, 0x812CC: BUF + 0x4F00}, ret_bits=64,
                 note="a device the probe does not find, then one it does"))
for _i, (_flash, _word, _r) in enumerate(((1, 0, 5), (1, 1, 5), (0, 1, 5), (0, 0, M64), (0, 0, 0), (0, 0, 7))):
    add(Scenario(name="m.cache_answer.%d" % _i, function=0x44D10, ram=SEEDRAM, patch=[(0xBA620, BE(_flash))], init=[(aw(0x20F2406C), BE(_word, 4))],
                 stubs={0x44A94: _r, 0x68838: 0, 0x82C58: 0, 0x8BF70: 0}, ret_bits=64, note="the cached word, the banner and the one-time answer"))
for _i, _w in enumerate((0, 1)):
    add(Scenario(name="m.paint_screen.%d" % _i, function=0x68838, ram=SEEDRAM, patch=[(0xA30D8, BE(_w))], init=[(aw(0x20F00000), b"")],
                 stubs={0x66BB0: 0, 0x66DBC: 0, 0x67464: 0, 0x68784: 0, 0x82C58: 0, 0x8E140: 0}, ret_bits=0, note="the screen with and without the row fill"))
for _i, (_blk, _link) in enumerate(((BUF + 0x3210, BUF + 0x3F00), (BUF + 0x3220, BUF + 0x3F00), (BUF + 0x3210, BUF + 0x3218), (BUF + 0x3210, 0))):
    add(Scenario(name="m.aligned_alloc.link%d" % _i, function=0x81770, args=(40, 32), ram=SEEDRAM, init=[(_blk - 16, BE(_link, 8))], stubs={0x812CC: Stub(_blk, 1)}, ret_bits=64,
                 note="the carve with the block's own link set: the rest of the block kept or not"))
for _i, (_rec, _pick, _v, _flags, _w) in enumerate(((0, 0, 0, 0, 0), (0, BUF + 0x4900, 0, 0, 0), (BUF + 0x5000, 0, 0, 0, 0), (BUF + 0x5000, 0, 0, 0, 0), (BUF + 0x5000, 0, BUF + 0x5100, 0, 700),
                                                    (BUF + 0x5000, 0, BUF + 0x5100, 0x20000, 699), (BUF + 0x5000, 0, BUF + 0x5100, 0, 699), (BUF + 0x5000, 0, BUF + 0x5110, 0, 700))):
    add(Scenario(name="m.set_display.%d" % _i, function=0x82C58, args=(_rec,), ram=SEEDRAM + [(aw(0x1000), aw(0x2000))], fill=0,
                 init=[(aw(0x1050), BE(BUF + 0x5200, 8)), (BUF + 0x5200 + 64, BE(METHOD, 8)), (BUF + 0x5100, b"n\0"), (BUF + 0x5110, b"x\0"), (BUF + 0x5000, BE(BUF + 0x5300, 8)),
                       (BUF + 0x5008, BE(BUF + 0x5400, 8)), (LHEAD + 48, BE(_flags, 4))],
                 stubs={METHOD - 0xFFFFFFFFBFC00000: Stub(_pick, 0), 0x86034: _v, 0x83828: _w}, ret_bits=0, note="the given record or the one the object hands back, and bit 16 of the flags"))
add(Scenario(name="m.measure_text.newline", function=0x857AC, args=(BUF + 0x3F00, BUF + 0x3F80, BUF + 0x3F90, 1), ram=SEEDRAM, init=m_head_ram(random.Random(1)) + [(BUF + 0x3F00, b"\nab\0")],
             ret_bits=0, note="a string that starts with a newline"))
add(Scenario(name="m.measure_text.empty", function=0x857AC, args=(BUF + 0x3F00, BUF + 0x3F80, BUF + 0x3F90, 1), ram=SEEDRAM, init=m_head_ram(random.Random(1)) + [(BUF + 0x3F00, b"\0")], ret_bits=0,
             note="an empty string"))
