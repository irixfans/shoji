"""Scenarios for the Indy and Indigo2 PROM rebuild (`run.py --machine ip24`), one group per work package.

Inputs are synthetic, from the specs (docs/research/specs/spec-ip24prom-*.md) and the rebuild's source; nothing of
SGI's is stored here. The PROM's code is 32-bit: addresses are the sign-extended forms the R4000 family's 64-bit
registers hold, and returns compare in their low 32 bits.
"""
import random

from harness import Scenario, SENTINEL, STACK_TOP, Stub

ALL = []

K1 = 0xFFFFFFFFA0000000           # KSEG1, sign-extended
MC = 0xFFFFFFFFBFA00000           # the memory controller
PBUS_REG = 0xFFFFFFFFBFBD9858     # the peripheral bus register the PROM reads for its board strapping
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


# ---- package b: the next routines of the first slice

LOWRAM = (0xFFFFFFFFA8740000, 0xFFFFFFFFA8742000)
CFG = (0xFFFFFFFFA87C7000, 0xFFFFFFFFA87C8000)    # the PROM's cache-range words (0xa87c7ad8 up)
CACHED = (0xFFFFFFFF88000000, 0xFFFFFFFF88001000)
RAMB = RAM + [CFG, CACHED, LOWRAM]

add(Scenario(name="b.read_after_0d360", function=0x0DC14, ret_bits=R32, ram=RAMB, stubs={0x0D360: 0},
             init=[(0xFFFFFFFFA8741330, (0x1234ABCD).to_bytes(4, "big"))], note="a call with a local's address, then the word at 0xa8741330"))
for c in (0x41, 0x1FF, 0xFFFFFF80):
    add(Scenario(name="b.call_20388.%x" % c, function=0x0BE10, args=(c,), ret_bits=R32, stubs={0x20388: 0x55},
                 note="the low byte of the argument goes to the callee"))
for ready in (0, 1):
    add(Scenario(name="b.put_char.%d" % ready, function=0x34D9C, args=(0x41424344,), ret_bits=R32,
                 stubs={0x0CF58: ready, 0x2CA38: 7, 0x0BE10: 9},
                 note="a nonzero test sends the stored low byte by pointer, zero passes the byte by value"))
for name, off, op in (("icache", 0x0E5E8, 8), ("dcache", 0x0E618, 9)):
    for size, step in ((0x80, 0x20), (0x100, 0x40), (0, 0x10), (0x41, 0x20)):
        add(Scenario(name="b.%s_clear_tags.%x.%x" % (name, size, step), function=off, args=(size, step), ret_bits=0,
                     reach=(("C", op),), note="tag registers zeroed, one cache op per stride from 0x88000000, at least one"))
for name, off, word in (("icache_fill", 0x01E00, 0x7AD8), ("touch_a", 0x01E34, 0x7AE0), ("touch_b", 0x01E68, 0x7AE8)):
    for size, step in ((0x100, 0x40), (0x20, 0x20), (0x31, 0x10)):
        base = 0xFFFFFFFFA87C0000 + word
        add(Scenario(name="b.%s.%x.%x" % (name, size, step), function=off, ret_bits=0, ram=RAMB,
                     init=[(base, size.to_bytes(4, "big") + step.to_bytes(4, "big"))],
                     note="a walk over the range the two words give"))
for third in (0, 5):
    add(Scenario(name="b.prime_caches.%d" % third, function=0x02830, ret_bits=0, ram=RAMB,
                 stubs={0x0E69C: 0, 0x01E68: 0, 0x01E34: 0, 0x01E00: 0},
                 init=[(0xFFFFFFFFA87C7AE8, third.to_bytes(4, "big"))], note="the third range routine runs only when its size word is nonzero"))
add(Scenario(name="b.save_context", function=0x42030, args=(BUF,), ret_bits=R32, ram=RAMB,
             regs={30: 0x1111, 16: 0x10, 17: 0x11, 18: 0x12, 19: 0x13, 20: 0x14, 21: 0x15, 22: 0x16, 23: 0x17},
             init=[(BUF, b"\xEE" * 48)], out=[(BUF, 48)], note="eleven words saved, zero returned, the twelfth word untouched"))
for v in (0, 1, 0x7FFFFFFF):
    add(Scenario(name="b.restore_context.%x" % v, function=0x42064, args=(BUF, v), ret_bits=R32, ram=RAMB,
                 init=[(BUF, SENTINEL.to_bytes(8, "big")[4:] + (0xFFFFFFFF80200000).to_bytes(8, "big")[4:] +
                       b"".join((0x30 + i).to_bytes(4, "big") for i in range(9)))],
                 note="the saved registers come back and the call returns through the saved ra, 1 for a zero value"))
for name, off in (("cached", 0x04798), ("uncached", 0x047D8)):
    for v in (0, 0xC08482, 0xFFFFFFFF, 0x7):
        add(Scenario(name="b.config_k0_%s.%x" % (name, v), function=off, ret_bits=0, cp0={(16, 0): v},
                     note="Config read, low three bits replaced, written back"))
for bank in range(4):
    for old in (0, 0x5FFF5FFF, 0xFFFFFFFF):
        for half in (0, 0x1234, 0xFFFF, 0x12345):
            add(Scenario(name="b.set_bank_half.%d.%x.%x" % (bank, old, half), function=0x01984, args=(bank, half), ret_bits=0,
                         dev={MC + 0xC4: old, MC + 0xCC: old ^ 0x0F0F0F0F, MC + 4: 0x3D402014},
                         note="one half of the bank's register replaced, CPUCTRL0 read after"))
add(Scenario(name="b.set_bank_half.negative", function=0x01984, args=(0xFFFFFFFF, 0x77), ret_bits=0,
             dev={MC + 0xC4: 0xAAAA5555, MC + 0xCC: 0x12345678, MC + 4: 1}, note="a bank below zero takes the first register"))
for size in (0, -3, 1, 2, 7, 0x2A, 0x40, 0x7FFFFFFF):
    for bank in (0, 3):
        add(Scenario(name="b.bank_config.%d.%x" % (bank, size & 0xFFFFFFFF), function=0x01860, args=(bank, size & 0xFFFFFFFF), ret_bits=R32,
                     stubs={0x01984: 0}, note="the value built from the size goes to the bank half routine, returned (zero when size <= 0)"))
add(Scenario(name="b.bank_config.real", function=0x01860, args=(2, 9), ret_bits=R32, real=(0x01984,),
             dev={MC + 0xC4: 0x11112222, MC + 0xCC: 0x33334444, MC + 4: 1}, note="with the half routine run as SGI's code"))
for n in (1, 100, 0x2000, 0xFFFFFFFF, 0x7FFFFF, 0x3FFFFFF):
    add(Scenario(name="b.divisor_for.%x" % n, function=0x1FF90, args=(n,), ret_bits=R32, note="(16n + 0x3807c0) / 32n - 2"))
add(Scenario(name="b.board_class.other", function=0x0B028, ret_bits=R32, dev={PBUS_REG: 0x00}, note="bits 7:5 not 001"))
for v in [0xE0, 0x40, 0x21 | 0xC0] + [0x20 | (f << 1) | b for f in range(16) for b in (0, 1)]:
    add(Scenario(name="b.board_class.%02x" % v, function=0x0B028, ret_bits=R32, dev={PBUS_REG: v}, note="the strapping word's class"))
for ret in (0, 1, 2):
    for v in (0x00, 0xFF, 0x02):
        add(Scenario(name="b.serial_status.%d.%02x" % (ret, v), function=0x132D0, ret_bits=R32, stubs={0x0B028: ret},
                     dev={0xFFFFFFFFBFBD9893: v, 0xFFFFFFFFBFBD9013: v ^ 0xFF}, note="bit 1 of the status byte of the block the class picks"))
for i, (dst, src) in enumerate([(b"", b""), (b"ab", b""), (b"", b"cd"), (b"hello ", b"world"), (b"x" * 40, b"y" * 40)]):
    add(Scenario(name="b.strcat.%d" % i, function=0x44100, args=(BUF, BUF + 0x400), ret_bits=R32, ram=RAMB,
                 init=[(BUF, dst + b"\0" + b"\xAA" * 100), (BUF + 0x400, src + b"\0")], out=[(BUF, 100)],
                 note="the source and its NUL stored after the destination's text, one byte at a time, dst returned"))


# ---- package c: more routines of the first slice

NVW = 0xFFFFFFFFBFBE0100                          # the word-spaced window the NVRAM routines read
SLOTS = (0xFFFFFFFFA8745000, 0xFFFFFFFFA8747000)
CACHED2 = (0xFFFFFFFF88400000, 0xFFFFFFFF88401000)
CACHED3 = (0xFFFFFFFF88500000, 0xFFFFFFFF88501000)
NEWSTACK = [(0xFFFFFFFFA87F0000, 0xFFFFFFFFA8800000), (0xFFFFFFFF88700000, 0xFFFFFFFF88800000)]
RAMC = RAMB + [SLOTS, CACHED2, CACHED3] + NEWSTACK
MCW = MC + 4                                      # the memory controller word the bit-10 pulse edits


def be(v):
    return (v & 0xFFFFFFFF).to_bytes(4, "big")


def patch_word(off, v):
    return (off, be(v))


for i, (idx, cnt) in enumerate([(0, 1), (3, 8), (0x20, 0x10)]):
    add(Scenario(name="c.nvram_read_buf.%d" % i, function=0x1111C, args=(idx, cnt), ret_bits=R32, stubs={0x110B0: 0},
                 note="the read routine runs with the 0xa87416f8 buffer, whose address is returned"))
for i, (idx, cnt) in enumerate([(0, 1), (0, 5), (3, 8), (0x40, 2), (7, 0), (7, -1 & 0xFFFFFFFF)]):
    add(Scenario(name="c.nvram_read.%d" % i, function=0x110B0, args=(idx, cnt, BUF), ret_bits=0, ram=RAMC,
                 dev_default=lambda m, a, w: (a * 0x9E37 + 0x1234) & 0xFFFFFFFF,
                 init=[(BUF, b"\xAA" * 40)], out=[(BUF, 40)],
                 note="count words read into bytes, each word read twice, NUL after; a count of 0 or less reads nothing"))
for ck, b0 in ((0x5A, 0x5A), (0x5A, 0x5B), (0x15A, 0x5A)):
    for b1 in (0x08, 0x48, 0x09, 0xC8, 0x00):
        add(Scenario(name="c.nvram_valid.%x.%x.%02x" % (ck, b0, b1), function=0x116E8, ret_bits=R32, ram=RAMC,
                     init=[(BUF, bytes([b0, b1]))],
                     stubs={0x1111C: Stub(lambda m, a: BUF + a[0], 2), 0x11050: ck},
                     note="the checksum byte equals the stored byte, then byte 1's low six bits are 8"))
for i, (r1, r2) in enumerate([(0x3D402014, 0x3D402414), (0xFFFFFFFF, 0), (0x400, 0xFFFFFBFF)]):
    add(Scenario(name="c.pulse_bit10.%d" % i, function=0x041D4, ret_bits=0, dev={MCW: [r1, r2]}, stubs={0x10AB8: 0, 0x0EA90: 0},
                 note="bit 10 cleared from the first read and set on the second, around the 5-unit wait"))
for i, (a, n) in enumerate([(BUF, 0), (BUF + 0x40, 1), (BUF + 0x80, 0x80), (BUF + 0x80, 0x81), (BUF + 0x10, 300), (0xFFFFFFFF88000000, 0x100)]):
    add(Scenario(name="c.scache_invalidate.%d" % i, function=0x0E590, args=(a, n), ret_bits=0, ram=RAMC, reach=(("C", 0x13),),
                 note="a pass per 128-byte line, at least one, each with a load, an alias load and cache op 0x13"))
for cfg in (0x20000, 0x20030, 0, 0x30, 0xFFFFFFFF):
    for size, step in ((0x80, 0x20), (0x41, 0x40), (0, 0x10)):
        add(Scenario(name="c.scache_clear_tags.%x.%x.%x" % (cfg, size, step), function=0x0E648, args=(size, step), ret_bits=0,
                     cp0={(16, 0): cfg}, reach=(() if cfg & 0x20000 else (("C", 0xB),)),
                     note="Config bit 17 set returns at once; otherwise the tags are zeroed and op 0xb runs per stride"))
add(Scenario(name="c.clear_all_cache_tags", function=0x0E69C, ret_bits=0, ram=RAMC,
             stubs={0x0E5E8: Stub(0, 2), 0x0E618: Stub(0, 2), 0x0E648: Stub(0, 2)},
             init=[(0xFFFFFFFFA87C7AD8 + 4 * i, be(0x100 + i)) for i in range(6)],
             note="the three range word pairs go to the three clears in order"))
for z in (0, 1, 0x80):
    for word in (0xDEADBEEF, 0xDEADBEEE, 0):
        base = BUF - 0x6A07C + 0x100
        add(Scenario(name="c.check_magic.%x.%x" % (z, word), function=0x15C40, args=(base,), ret_bits=R32, ram=RAMC,
                     stubs={0x30FC0: Stub(z, 2)}, init=[(BUF + 0x100, be(word))],
                     note="the callee returns 0 and the word at base + 0x6a07c is 0xdeadbeef"))
for name, ptr, text in (("null", 0, b""), ("v", BUF, b"vx\0"), ("w", BUF, b"wv\0"), ("empty", BUF, b"\0")):
    for cf in (0, 1, 0x100):
        add(Scenario(name="c.env_not_v.%s.%x" % (name, cf), function=0x2CE34, ret_bits=R32, ram=RAMC,
                     stubs={0x3E400: Stub(ptr, 1), 0x0CF58: Stub(cf, 1)}, init=[(BUF, text)],
                     note="a first byte 'v' returns 0 without the second call; otherwise its result is made 0 or 1"))
for i, seed in enumerate((1, 2, 3)):
    rnd = random.Random(seed)
    vals = [rnd.getrandbits(32) for _ in range(256)]
    add(Scenario(name="c.nvram_checksum.%d" % i, function=0x11050, ret_bits=R32,
                 dev={NVW + 4 * k: vals[k] for k in range(256)}, note="the 255 words in order, folded to a byte"))
add(Scenario(name="c.nvram_checksum.zero", function=0x11050, ret_bits=R32, note="all words zero"))
add(Scenario(name="c.nvram_checksum.ones", function=0x11050, ret_bits=R32, dev_default=lambda m, a, w: 0xFFFFFFFF, note="all words 0xffffffff"))
add(Scenario(name="c.nvram_checksum.hibits", function=0x11050, ret_bits=R32, dev_default=lambda m, a, w: 0xFFFFFF00,
             note="only the low byte of a word counts"))
TBL_CLASS = bytes((0x02 if 0x41 <= c <= 0x5A else 0x01 if 0x61 <= c <= 0x7A else 0x04 if 0x30 <= c <= 0x39 else 0) for c in range(256))
for c in (0x30, 0x39, 0x61, 0x7A, 0x41, 0x5A, 0x20, 0x00, 0xFF, 0x161, 0xFFFFFF41):
    add(Scenario(name="c.digit_value.%x" % c, function=0x426B0, args=(c,), ret_bits=R32,
                 patch=[(0x7EEF0 + 1 + i, bytes([x])) for i, x in enumerate(TBL_CLASS)] +
                       [(0x7EEF0 + 0x102 + i, bytes([(i ^ 0x20) & 0xFF])) for i in range(256)],
                 note="a digit gives c - 48, a class without letter bits 999999, a letter the (mapped when bit 0) byte minus 87"))
for fb in (0, 1, 0x7F):
    for a0, a1, a2 in ((0x11, 0x22, 0x33), (BUF, 5, 6)):
        add(Scenario(name="c.call_43764.%02x.%x" % (fb, a0), function=0x43404, args=(a0, a1, a2), ret_bits=R32, ram=RAMC,
                     stubs={0x43484: Stub(lambda m, a, fb=fb: (m.model.write(a[2], bytes([fb])), 0)[1], 3,
                                          view=lambda m, a: (a[0], a[1], "frame")),
                            0x43764: Stub(0x55, 3, view=lambda m, a: ("frame" if m.stack_lo <= a[0] < m.sp0 else a[0], a[1], a[2]))},
                     note="the buffer replaces the first argument when the first call left a nonzero first byte in it"))
for ra in (0xFFFFFFFFBFC7FFF0, 0xFFFFFFFF9FC7FFF0):
    add(Scenario(name="c.boot_stack.%x" % (ra & 0xFFFFFFFF), function=0x009D4, ret_bits=R32, ram=RAMC, regs={"ra": ra},
                 stubs={0x01A5C: 0x1234}, out=[(0xFFFFFFFFA87C7AD0, 8), (0xFFFFFFFFA8740E40, 4), (0xFFFFFFFFA8740DBC, 4)],
                 note="a stack at 0x087ffff0 in the return address's segment; the callee's result stored"))
for a4, a1v in ((0, 0), (1, 0), (1, 1), (1, 2), (1, 5), (1, -1)):
    add(Scenario(name="c.pick_table_word.%d.%d" % (a4, a1v & 0xFF), function=0x0C54C, ret_bits=0, ram=RAMC,
                 stubs={0x0AFE4: Stub(a4, 0), 0x0AFCC: Stub(a1v & 0xFFFFFFFFFFFFFFFF, 0)},
                 patch=[patch_word(0x6DD10, 0x11111111), patch_word(0x6DD14, 0x22222222), patch_word(0x6DD18, 0x33333333)],
                 out=[(0xFFFFFFFFA8740DB0, 4)], note="one of three words by the strapping bit and the field, stored"))
for flag in (0, 1):
    for name, a1p, text in (("null", 0, b""), ("empty", BUF, b"\0"), ("text", BUF, b"x\0")):
        add(Scenario(name="c.call_f568.%d.%s" % (flag, name), function=0x11684, args=(0x77, a1p), ret_bits=R32, ram=RAMC,
                     stubs={0x0F568: Stub(0x66, 2), 0x1130C: Stub(0x99, 1)}, patch=[patch_word(0x556D0, flag)], init=[(BUF, text)],
                     note="a set flag word runs the first call, and the second unless the string is non-empty; its result is returned"))
for n in (0, 1_000_000, 123_456_789, 0x40000000, 3):
    for byte in (0, 1):
        add(Scenario(name="c.scaled_slot.%x.%d" % (n, byte), function=0x31418, args=(2,), ret_bits=R32, ram=RAMC,
                     stubs={0x311E0: Stub(n, 1), 0x3CE24: Stub(0, 3)}, init=[(0xFFFFFFFFA8745DC8 + 8, bytes([byte]))],
                     note="a zero byte in the slot runs the call with twice the result divided by 1,000,000"))
LIST = 0xFFFFFFFFA8746D60
for i, (ptr, entries, rets) in enumerate([(0, [], []), (BUF, [0], []), (BUF, [5, 6, 0], [0, 0]), (BUF, [5, 6, 0], [0, 9]),
                                           (BUF, [5, 6, 0], [7]), (BUF, [5], [0])]):
    add(Scenario(name="c.first_nonzero_match.%d" % i, function=0x3E400, args=(0x1234,), ret_bits=R32, ram=RAMC,
                 stubs={0x3E46C: Stub(rets or [0], 2)}, init=[(LIST, be(ptr)), (BUF, b"".join(be(e) for e in entries) + b"\0\0\0\0")],
                 note="the entries up to the first nonzero result, which is returned"))
for i, (base, size) in enumerate([(BUF, 0x10), (BUF, 0x41), (BUF + 0x100, 0x1000), (BUF + 0xF000, 0x2000), (BUF, 0x2)]):
    add(Scenario(name="c.memtest.%d" % i, function=0x046F0, args=(base, size), ret_bits=R32, ram=RAMC,
                 stubs={0x03CD4: Stub(0, 2)}, note="addresses at doubling offsets hold themselves; a mismatch calls the callee and returns 1"))
LOOPCUT = [patch_word(0xDB28, 0x3C020000), patch_word(0xDB2C, 0x34420003)]
add(Scenario(name="c.rtc_stuck.flagged", function=0x0DB04, ret_bits=R32, ram=RAMC, init=[(0xFFFFFFFFA8741338, be(1))],
             note="a set flag returns 0 without reading the register"))
for name, vals in (("steady", [5]), ("steady_hi", [0x105, 0x205, 0x305, 0x405, 0x505]), ("late", [5, 5, 5, 6]), ("first", [5, 7])):
    add(Scenario(name="c.rtc_stuck.%s" % name, function=0x0DB04, ret_bits=R32, ram=RAMC, dev={0xFFFFFFFFBFBE0000: vals},
                 out=[(0xFFFFFFFFA8741338, 4)], patch=LOOPCUT,
                 note="a changing low byte sets the flag and returns 0; a steady one returns 1 (the count patched to four)"))
for v in (0x00, 0x20, 0xFF, 0xDF, 0x1F):
    add(Scenario(name="c.init_serial.%02x" % v, function=0x00D58, ret_bits=0, dev={PBUS_REG: v},
                 note="strapping bit 5 clear adds four byte writes before the two word writes"))
add(Scenario(name="c.init_chan", function=0x00DCC, ret_bits=0, note="two writes, a read and a write with padding between"))


# ---- package d: more routines of the first slice

RAMD = RAMC + [(0xFFFFFFFFA8741000, 0xFFFFFFFFA8745000)]
REC = 0xFFFFFFFF80100800                          # the record the flash word at 0x7eee0 points at (patched in)
LOWER = Stub(lambda m, a: ord(chr(a[0] & 0x7F).lower()), 1, quiet=True)


def s64(v):
    return v & 0xFFFFFFFFFFFFFFFF


def frame_view(m, a):
    return tuple("frame" if m.stack_lo <= x < m.sp0 else x for x in a)


for n in (0, 4, 5, 15, 0x1F5, 0xFFFFFFF3):
    add(Scenario(name="d.fp_memory_params.%x" % n, function=0x01B08, ret_bits=0, dev={MC + 0x1C: n}, fout=(0, 1, 2, 3, 4),
                 note="the 4-bit field goes to f0; 5 or more sets f1 to f4 one way, less than 5 the other"))
for mode in (0, 1, 2, 3, 0xFFFFFFFD):
    for r in (0, 1):
        add(Scenario(name="d.strap_word_store.%x.%d" % (mode, r), function=0x0ADF4, args=(mode,), ret_bits=0, ram=RAMD,
                     stubs={0x0AFE4: Stub(r, 0)}, patch=[(0x4C63C + i, bytes([1 << i])) for i in range(8)],
                     init=[(0xFFFFFFFFA8740DA8, be(0xA5F0F0F0))], out=[(0xFFFFFFFFA8740DA8, 4)],
                     note="the byte at 2 * (mode & 3) + (strap == 0) in the table is or-ed into the word, which is also written to 0xbfbd9870"))
for ver, c5b8, v31490 in ((1, 80, 0), (1, 0, 99), (0, 77, 100), (2, 5, 0), (0, 0, 0xFFFFFFFFFFFFFFFF), (1, 0x7FFFF, 1)):
    add(Scenario(name="d.scaled_clock_ticks.%x.%x.%x" % (ver, c5b8, v31490 & 0xFFFF), function=0x10A40, ret_bits=R32,
                 stubs={0x0B028: Stub(ver, 0), 0x0C5B8: Stub(c5b8, 0), 0x31490: Stub(v31490, 0)},
                 note="2000 * f / 1024 toward zero from the one callee the board class picks; a zero result becomes 40"))
for byte in (ord("y"), ord("Y"), ord("n"), 0, ord("x")):
    for word in (0, 0xFFFFFFFF, 0x5A):
        add(Scenario(name="d.answer_set_flags.%02x.%x" % (byte, word), function=0x0DB98, ret_bits=0, ram=RAMD,
                     dev={0xFFFFFFFFBFBE002C: word}, stubs={0x028C4: Stub(BUF, 2), 0x0DB74: Stub(0, 0)}, init=[(BUF, bytes([byte]))],
                     note="y or Y edits the word and writes three registers; anything else calls the other routine"))
for flag, ident, c in ((0, 0, 0x41), (1, 0, 0x42), (1, 2, 0x43), (1, 1, 0x1FF)):
    slot = REC + 128 * (ident if flag else 0) + 20
    add(Scenario(name="d.sprintf_putc.%d.%d.%x" % (flag, ident, c), function=0x3CDA8, args=(c,), ret_bits=0, ram=RAMD,
                 stubs={0x0BCF8: Stub(ident, 0)}, patch=[patch_word(0x7EEE0, REC)],
                 init=[(0xFFFFFFFFA8746D20, be(flag)), (slot, be(BUF + 0x1000)), (BUF + 0x1000, b"\xAA" * 4)],
                 out=[(BUF + 0x1000, 4), (slot, 4)], note="the byte goes where the record's pointer says and the pointer advances; the id is 0 unless the flag word is set"))
for i, (flag, key, ptr, text) in enumerate(((1, 0, 0, b""), (0, 0, BUF, b"g\0"), (0, 1, 0, b""), (0, 1, BUF, b"g\0"), (0, 1, BUF, b"G\0"),
                                            (0, 1, BUF, b"x\0"), (0, 1, BUF, b"\0"))):
    add(Scenario(name="d.key_is_g.%d" % i, function=0x0CF58, ret_bits=R32, ram=RAMD,
                 stubs={0x3BBF8: Stub(0x77, 1), 0x3E400: Stub(ptr, 1)},
                 init=[(0xFFFFFFFFA8746D20, be(flag)), (0xFFFFFFFFA8740DC4, be(key)), (BUF, text)],
                 note="a set flag word returns the other routine's result; else 1 only when the key word is set and the string starts with g or G"))


def varargs_view(m, a):
    return (a[0], a[1], a[2] - m.sp0 if m.sp0 <= a[2] < m.sp0 + 0x40 else a[2])


for i, (flag, ident) in enumerate(((0, 0), (1, 0), (1, 3))):
    add(Scenario(name="d.sprintf.%d" % i, function=0x3CE24, args=(BUF + 0x200, 0xFFFFFFFF9FC50000, 0x11, 0x22), ret_bits=R32, ram=RAMD,
                 stubs={0x0BCF8: Stub(ident, 0), 0x3D044: Stub(0, 3, view=varargs_view), 0x3CDA8: Stub(0, 1), 0x441D0: Stub(0x1234, 1)},
                 patch=[patch_word(0x7EEE0, REC)], init=[(0xFFFFFFFFA8746D20, be(flag))], out=[(REC + 128 * (ident if flag else 0) + 20, 4)],
                 note="the buffer goes into the record, the formatter gets the putc routine and the address of the third argument slot, then NUL and strlen"))
P = 0xFFFFFFFFA8740E48
for i, (ident, p72, p76) in enumerate(((0, 0, 0), (0, 0x1234, 0), (0, 0, 0x4321), (1, 0x77, 0x88), (1, 0, 0))):
    base = P + (ident << 9)
    add(Scenario(name="d.cpu_restart.%d" % i, function=0x39680, ret_bits=0, ram=RAMD,
                 stubs={0x0BCF8: Stub(ident, 0), 0x3E238: Stub(0, 0), 0x42064: Stub(0, 2), 0x39710: Stub(0, 1), 0x39600: Stub(0, 1), 0x3BB74: Stub(0, 1)},
                 init=[(base + 36, be(0x5A5A)), (base + 72, be(p72)), (base + 76, be(p76))], out=[(base, 0x60)],
                 note="a zero word 72 is set, a nonzero word 76 is cleared with word 36 and passed on; three routines follow"))
for off in (0, 1, 2, 3):
    for n in (0, 1, 11, 12, 13, 31, 32, 47, 48, 100):
        add(Scenario(name="d.zero_bytes.%d.%d" % (off, n), function=0x3DF58, args=(BUF + 0x200 + off, n), ret_bits=0, ram=RAMD,
                     init=[(BUF + 0x200, b"\xAA" * 160)], out=[(BUF + 0x200, 160)],
                     note="below 12 bytes one at a time; else an unaligned word store to align, 32-byte blocks, words, bytes"))


def bank(valid, size, field):
    return (0x2000 if valid else 0) | (size << 8) | field


BANKS = ((0, 0), (bank(1, 3, 0x90) | bank(1, 1, 0x10) << 16, bank(1, 0x1F, 0xFF) | bank(0, 5, 0xFF) << 16),
         (bank(0, 1, 1) | bank(0, 2, 2) << 16, bank(1, 0, 0x80) | bank(1, 7, 0x7F) << 16), (0xFFFFFFFF, 0xFFFFFFFF))
for f3 in (22, 24):
    for i, (w1, w2) in enumerate(BANKS):
        add(Scenario(name="d.bank_size_sum.%d.%d" % (f3, i), function=0x01A5C, ret_bits=R32, regs={"f3": f3}, dev={MC + 0xC4: w1, MC + 0xCC: w2},
                     stubs={0x01B08: Stub(0, 0)}, fout=(5, 6),
                     note="each valid half adds 0x100 + bits 12:8 << 8; those with the low byte at or above 0x20000000 >> f3 add to the second sum"))
for n in (0, 5):
    add(Scenario(name="d.bank_size_sum.real.%d" % n, function=0x01A5C, ret_bits=R32, real=(0x01B08,), fout=(3, 5, 6),
                 dev={MC + 0x1C: n, MC + 0xC4: BANKS[1][0], MC + 0xCC: BANKS[1][1]}, note="with the parameter routine run as SGI's code"))
for i, (s1, s2) in enumerate(((b"", b""), (b"abc", b"ABC"), (b"abc", b"abd"), (b"abc", b"ab"), (b"ab", b"abc"), (b"a", b"b"), (b"Hello", b"hello"), (b"", b"x"))):
    add(Scenario(name="d.strcmp_mapped.%d" % i, function=0x447A8, args=(BUF, BUF + 0x100), ret_bits=R32, ram=RAMD, stubs={0x44770: LOWER},
                 init=[(BUF, s1 + b"\0"), (BUF + 0x100, s2 + b"\0")], note="the bytes are compared through the mapping routine; the first mismatch gives the difference"))
STATUS = 0xFFFFFFFFBFBD9833
for i, (flag, status, c) in enumerate(((0, [4], 0x41), (1, [4], 0x42), (1, [0, 0, 4], 0x1FF), (0, [0, 4, 4], 0x00))):
    add(Scenario(name="d.console_putc.%d" % i, function=0x20388, args=(c,), ret_bits=0, ram=RAMD, dev={STATUS: status},
                 stubs={0x48B20: Stub(0x55, 1), 0x1F770: Stub(0, 1), 0x10AB8: Stub(0, 1)}, init=[(0xFFFFFFFFA8742A18, be(flag))],
                 out=[(0xFFFFFFFFA87425F8, 4)], note="the first call sets up; bit 2 of the status byte is polled with a wait between reads, then the low byte is written"))
for i, raw in enumerate((bytes(range(1, 7)), bytes([0x08, 0x00, 0x69, 0x0A, 0xFF, 0x00]), bytes(6))):
    add(Scenario(name="d.format_hw_address.%d" % i, function=0x0F7B0, args=(BUF,), ret_bits=R32, ram=RAMD, stubs={0x3CE24: Stub(0, 3)},
                 init=[(BUF, raw), (0xFFFFFFFFA8741678, b"\xAA" * 24)], out=[(0xFFFFFFFFA8741678, 24)],
                 note="six calls, the first five at 3-byte steps and the last at 2, then a NUL"))
for cfg, tags in ((0x20000, [0]), (0, [0]), (0, [5, 0]), (0, [5, 5, 5, 0]), (0, [1] * 12), (0x20030, [1])):
    add(Scenario(name="d.scache_size.%x.%d" % (cfg, len(tags)), function=0x0E4D0, ret_bits=R32, cp0={(16, 0): cfg, (28, 0): list(tags)}, cp0_keep=((28, 0),),
                 reach=(() if cfg & 0x20000 else (("C", 7),)), note="Config bit 17 returns 0; else the first doubling offset whose tag reads zero, at most 0x400000"))
for i, (a1, ok, v) in enumerate(((0, 1, 0), (5, 0, 0), (5, 1, 0), (5, 1, 100), (5, 1, 0xFFFFFFFFFFFFFFD8), (1, 1, 7))):
    add(Scenario(name="d.show_or_error.%d" % i, function=0x2CE8C, args=(0x1234, a1), ret_bits=0, ram=RAMD,
                 stubs={0x2CE34: Stub(ok, 0), 0x2CDC0: Stub(0, 0), 0x3F4EC: Stub(BUF + 0x300, 3), 0x46B50: Stub(v, 1), 0x463D4: Stub(0, 3),
                        0x46AD0: Stub(0, 1), 0x464F8: Stub(0, 1), 0x3CAC0: Stub(0, 3)},
                 init=[(BUF + 0x310, be(0x1111)), (BUF + 0x314, be(0x10)), (BUF + 0x31C, be(0x30))], out=[(0xFFFFFFFFA8744000, 4)],
                 note="a zero second argument or a zero check goes to the error call; else the draw calls, the last sizes from the record's words"))
BEV = (0xFFFFFFFFBFBE0040, 4)
for flag, sr in ((1, 0), (0x100, 0), (0, 0), (0, 0xFFFFFFFF), (0, 0x30004801), (0, 0x10000), (0, 0x400000)):
    add(Scenario(name="d.status_pulse.%x.%x" % (flag, sr), function=0x01F2C, ret_bits=R32, dev={BEV[0]: flag}, cp0={(12, 0): sr},
                 note="a nonzero word is cleared and returns; else Status gets bit 22 set, bit 16 cleared, then bit 22 cleared"))
for i, (name, entry) in enumerate(((b"ab", b"ab=1"), (b"ab", b"AB=1"), (b"ab", b"abc=1"), (b"abc", b"ab=1"), (b"ab", b"ab"), (b"ab", b"a"),
                                   (b"", b"=x"), (b"", b""), (b"a=", b"a=1"), (b"ab", b"xy=1"), (b"a", b"a=b=c"))):
    add(Scenario(name="d.env_name_match.%d" % i, function=0x3E46C, args=(BUF, BUF + 0x100), ret_bits=R32, ram=RAMD, stubs={0x44770: LOWER},
                 init=[(BUF, name + b"\0"), (BUF + 0x100, entry + b"\0")], note="the mapped bytes of the name against the entry; a name ending at the entry's = gives the pointer past it"))


def readback(flip=None):
    def read(m, a, w):
        v = m.state.get(a, 0)
        return v ^ 1 if flip == (a, v) else v
    return read


def remember(m, ea, n, v):
    m.state[ea] = v


for name, flip in (("pass", None), ("mc", (0xFFFFFFFFBFA000D4, 0x00400000)), ("high_a", (0xFFFFFFFFBFB94004, 0x00010000)), ("high_b", (0xFFFFFFFFBFB94000, 0x40000000))):
    add(Scenario(name="d.register_walk_test.%s" % name, function=0x03DE0, ret_bits=0, dev_default=readback(flip), on_dev_write=remember,
                 stubs={0x03CD4: Stub(0, 1, stop=True)}, reach=(() if flip is None else (("CALL",),)),
                 note="a one walked down through three registers with read-back; a mismatch calls the failure routine with the register's address"))
for name, tab, filt in (("empty", [], [0]), ("all", [0x1111, 0x2222, 0x3333], [1, 1, 1]), ("some", [0x1111, 0x2222, 0x3333], [0, 1, 0]), ("none", [0x1111, 0x2222], [0, 0])):
    for fn, tbl, stubs in (("a", 0x75E0C, {0x15C40: Stub(filt, 1), 0x16F30: Stub(0, 2)}), ("b", 0x77B10, {0x1756C: Stub(filt, 2), 0x19808: Stub(0, 2)})):
        add(Scenario(name="d.collect_%s.%s" % (fn, name), function=0x17068 if fn == "a" else 0x198E4, args=(BUF + 0x400,), ret_bits=R32, ram=RAMD, stubs=stubs,
                     patch=[patch_word(tbl + 4 * k, e) for k, e in enumerate(tab + [0])], init=[(BUF + 0x400, b"\xAA" * 16)], out=[(BUF + 0x400, 16)],
                     note="the table's entries the filter accepts go to the output array and to the setup routine; the count is returned"))
for name, ra in (("cached", 0xFFFFFFFF9FC10AC8), ("uncached", 0xFFFFFFFFBFC10AC8), ("low", 0x1FC10AC8)):
    for n, k in ((0, 400), (1, 400), (3, 7), (2, 0)):
        add(Scenario(name="d.delay_units.%s.%d.%d" % (name, n, k), function=0x10AB8, args=(n,), ret_bits=0, ram=RAMD,
                     stubs={0x3E230: Stub(ra, 0), 0x10A40: Stub(250, 0)}, init=[(0xFFFFFFFFA87416D0, be(k)), (0xFFFFFFFFA87416D4, be(k))],
                     out=[(0xFFFFFFFFA87416D0, 8)], note="the word the code's alias picks (calibrated once when zero) divides 1000 * n into the wait's passes"))
for i, (v, b) in enumerate(((0, 10), (5, 10), (255, 16), (255, 10), (1234567, 8), (0xFFFFFFFF80000000, 16), (s64(-5), s64(-10)), (s64(-5), 10), (7, s64(-10)),
                            (1, 2), (0x7FFFFFFF, 36))):
    add(Scenario(name="d.number_to_text.%d" % i, function=0x3D8F4, args=(BUF + 0x100, v, b), ret_bits=0, ram=RAMD,
                 init=[(BUF + 0x100, b"\xAA" * 48)], out=[(BUF + 0x100, 48)],
                 note="digits of the value in the base from the table, reversed into the buffer with a NUL; a minus sign when both are negative"))
CB = 0xFFFFFFFF9FC2F000
for i, (recs, cbs) in enumerate((([0], [0]), ([3, 0], [0]), ([3, 4, 5, 0], [0, 0, 0]), ([3, 4], [0, 9]), ([3, 4], [7]))):
    add(Scenario(name="d.walk_entries.%d" % i, function=0x115F0, args=(CB, 0x5555), ret_bits=R32, ram=RAMD,
                 stubs={0x11508: Stub(recs, 3, view=frame_view), 0x2F000: Stub(cbs, 3, view=frame_view)},
                 note="the callback runs for each record until it returns nonzero, which is returned; zero when the records run out"))


# ---- package e: more routines of the first slice

VEC = (0xFFFFFFFF80000000, 0xFFFFFFFF80002000)
RAME = RAMD + [VEC]
SP0 = STACK_TOP - 0x1000                           # the stack pointer at entry
TB = BUF + 0x1000                                  # an environment table (count at +772, pool pointer at +768)


def write_words(words):
    return lambda m, a: (m.model.write(a[0], b"".join(be(w) for w in words)), len(words))[1]


for n in (0x08000000, 0x02000000, 0x04000000, 0x20000000, 0x3E000000):
    add(Scenario(name="e.tlb_wire_memory.%x" % n, function=0x01A00, ret_bits=0, regs={"f2": n}, reach=(("TLBWI",),),
                 note="PageMask, then one entry per 32 MiB of f2's top seven bits, each pair mapping its range one to one"))

for i, (f0, f3, banks) in enumerate(((4, 22, [0, 0, 0, 0]), (4, 22, [0x1F55, 0x0F11, 0x0722, 0x0333]), (5, 22, [0x1F55, 0x0F11, 0x0722, 0x0333]),
                                     (4, 22, [0x1F01, 0x1F02, 0x1F03, 0x1F04]), (5, 24, [0x1F01, 0x1F02, 0x1F03, 0x1F04]), (5, 22, [0, 0x0F77, 0, 0x0F88]),
                                     (4, 24, [0x0766, 0, 0x0766, 0x0766]), (4, 22, [0x1E55, 0x0E11, 0x0F22, 0x1F33]), (4, 0, [0x1F01, 0x1F02, 0x0F03, 0]),
                                     (5, 16, [0x1F01, 0x1F02, 0x1F03, 0x1F04]))):
    add(Scenario(name="e.place_banks.%d" % i, function=0x018A8, ret_bits=0, regs={"f0": f0, "f3": f3}, ram=RAME,
                 stubs={0x019D4: Stub(lambda m, a, b=banks: b[a[0] & 3], 1), 0x01984: Stub(0, 2), 0x01A5C: Stub(0, 0)},
                 note="sizes 32 down by halves; a bank whose size field is one less gets the next base from the pair of counters by f0 and f3"))

for i, (s1, s2, n) in enumerate(((b"abc", b"ABC", 3), (b"abc", b"abd", 3), (b"abc", b"abd", 2), (b"abc", b"ab", 5), (b"ab", b"abc", 5), (b"", b"", 4),
                                 (b"a", b"b", 1), (b"a", b"b", 0), (b"abc", b"abd", s64(-1)), (b"Hello", b"hello", 9), (b"ab", b"ab", 2), (b"x", b"", 3), (b"a\x01b", b"a\x01c", 5))):
    add(Scenario(name="e.strncmp_mapped.%d" % i, function=0x4485C, args=(BUF, BUF + 0x100, n), ret_bits=R32, ram=RAME, stubs={0x44770: LOWER},
                 init=[(BUF, s1 + b"\0"), (BUF + 0x100, s2 + b"\0")], note="up to n bytes compared through the mapping routine; a common NUL or n equal bytes gives 0"))

NV = 0xFFFFFFFFBFBE0900


def wordtext(text, noise=0):
    return b"".join(be(noise << 8 | c) if c else be(0) for c in text)


for i, (text, noise) in enumerate(((b"ab=cd\0", 0), (b"ab=cd\0", 0xAB0000), (b"ab\0", 0), (b"=x\0", 0), (b"abc=\0", 0), (b"\0", 0),
                                   (b"a" * 127 + b"=v\0", 0), (b"a" * 128 + b"=v\0", 0), (b"k=" + b"v" * 127 + b"\0", 0), (b"k=" + b"v" * 128 + b"\0", 0), (b"ab=cd", 0))):
    add(Scenario(name="e.read_nvram_record.%d" % i, function=0x11508, args=(BUF, BUF + 0x800, BUF + 0x900), ret_bits=R32, ram=RAME,
                 init=[(BUF, wordtext(text, noise) + b"\xCC" * 8), (BUF + 0x800, b"\xAA" * 160), (BUF + 0x900, b"\xAA" * 160)],
                 out=[(BUF + 0x800, 160), (BUF + 0x900, 160)], note="name and value copied from the words' low bytes; the pointer past the value, or 0 on an empty record, no value or 128 bytes"))
add(Scenario(name="e.read_nvram_record.limit", function=0x11508, args=(0xFFFFFFFFBFBE2900, BUF + 0x800, BUF + 0x900), ret_bits=R32, ram=RAME, note="at the end of the window, 0"))
add(Scenario(name="e.read_nvram_record.name_to_limit", function=0x11508, args=(0xFFFFFFFFBFBE28F0, BUF + 0x800, BUF + 0x900), ret_bits=R32, ram=RAME,
             dev_default=lambda m, a, w: 0x41, out=[(BUF + 0x800, 32)], note="a name that runs into the end of the window gives 0"))
add(Scenario(name="e.read_nvram_record.value_to_limit", function=0x11508, args=(0xFFFFFFFFBFBE28F0, BUF + 0x800, BUF + 0x900), ret_bits=R32, ram=RAME,
             dev={0xFFFFFFFFBFBE28F0: 0x41, 0xFFFFFFFFBFBE28F4: 0x3D}, dev_default=lambda m, a, w: 0x42, out=[(BUF + 0x900, 32)],
             note="a value that runs into the end of the window gives 0"))

TIMER0, TIMER1 = 0xFFFFFFFFBFBD903B, 0xFFFFFFFFBFBD98BB
for i, (strap, ra, vals) in enumerate(((0x00, None, [0x10, 0x27, 0x10, 0x27]), (0x00, None, [0x00, 0x10, 0x34, 0x12]), (0x00, None, [1, 2, 0x11, 0x27, 0x00, 0x10, 0x00, 0x10]),
                        (0x28, None, [0x10, 0x27, 0x10, 0x27]), (0x3E, None, [0, 0, 0xFF, 0x0F]), (0x20, None, []), (0x22, 0xFFFFFFFF9FC7FFF0, []), (0x24, None, [0x10, 0x27, 0x50, 0x20]), (0x01, None, [0x10, 0x27, 0x10, 0x27]))):
    add(Scenario(name="e.timer_elapsed_ticks.%d.%02x" % (i, strap), function=0x31490, ret_bits=R32, regs={} if ra is None else {"ra": ra},
                 dev={PBUS_REG: strap, TIMER0: vals or 0, TIMER1: vals or 0}, reach=(() if strap & 0x20 and (strap & 0x1E) < 4 else (("DW",),)),
                 note="strapping bit 5 and the field pick the chip (or the fixed 300 and 20 by the return address's segment); the second latched count is subtracted from 10000, too large starts over"))

for strap in (0x00, 0x08, 0xFF, 0xF7):
    for v in (0, 0x3, 0xFFFFFFFF):
        add(Scenario(name="e.pbus_setup.%02x.%x" % (strap, v), function=0x00A3C, ret_bits=0, dev={PBUS_REG - 0xC: strap, 0xFFFFFFFFBFBB0004: v},
                     note="bit 1 cleared and bit 0 set in one register; strapping bit 3 picks the words at 0xbfb91014 and 0xbfbdd600"))

for i, (a, b) in enumerate((([], []), ([0x11, 0x22], []), ([], [0x33]), ([0x11, 0x22], [0x33, 0x44]), ([0x55], [0x66]), ([], [s64(-1)]))):
    add(Scenario(name="e.collect_devices.%d" % i, function=0x04228, args=(BUF + 0x400, BUF + 0x500), ret_bits=R32, ram=RAME,
                 stubs={0x041D4: Stub(0, 0), 0x17068: Stub(write_words(a), 1, view=lambda m, x: ("frame",)), 0x198E4: Stub(write_words(b) if b != [s64(-1)] else s64(-1), 1, view=lambda m, x: ("frame",))},
                 init=[(BUF + 0x400, b"\xAA" * 24), (BUF + 0x500, b"\xAA" * 24)], out=[(BUF + 0x400, 24), (BUF + 0x500, 24)],
                 note="the first routine's entries get kind 1 and the second's kind 2, in order; the count of all is returned"))

TBLC = 0x55830
NAME = BUF + 0x200
for i, (arg, found, patch) in enumerate(((NAME, b"d\0", []), (NAME, b"x\0", []), (NAME, b"\0", []), (0, b"d\0", []), (0, 0, []),
                                        (NAME, b"d\0", [patch_word(TBLC, 0)]), (NAME, b"x\0", [patch_word(TBLC, 0)]),
                                        (NAME, b"x\0", [patch_word(TBLC + 20, 0), patch_word(TBLC + 24, 0), patch_word(TBLC + 32, 0)]),
                                        (NAME, b"x\0", [patch_word(TBLC + 20, 0), patch_word(TBLC + 24, 0)]))):
    add(Scenario(name="e.set_console_vars.%d" % i, function=0x0CA28, args=(arg,), ret_bits=0, ram=RAME, patch=patch, init=[(NAME, found or b"")],
                 stubs={0x3E400: Stub(NAME if found else 0, 1), 0x43404: Stub(0, 3), 0x0BE04: Stub(0x111, 0), 0x0BDEC: Stub(0x222, 0), 0x0BDF8: Stub(0x333, 0)},
                 note="the table walk stops at a nonzero third word or the end; a zero one or a name starting d takes one value for both calls, else two"))

ENT = [b"PATH=/bin", b"HOME=/", b"TERM=xterm"]


def env_table(entries, count=None):
    init = [(TB, b"".join(be(BUF + 0x2000 + 0x40 * i) for i in range(len(entries))) + be(0)), (TB + 772, be(len(entries) if count is None else count))]
    return init + [(BUF + 0x2000 + 0x40 * i, e + b"\0") for i, e in enumerate(entries)]


for i, (name, ents, buf) in enumerate(((b"HOME", ENT, BUF + 0x800), (b"PATH", ENT, BUF + 0x800), (b"TERM", ENT, BUF + 0x800), (b"home", ENT, BUF + 0x800),
                                       (b"PA", ENT, BUF + 0x800), (b"XYZ", ENT, BUF + 0x800), (b"HOME", ENT, 0), (b"HOMEX", ENT, BUF + 0x800), (b"A" * 80, [b"A" * 80 + b"=1"], BUF + 0x800),
                                       (b"A" * 78, [b"A" * 78 + b"=1"], BUF + 0x800), (b"A" * 79, [b"A" * 79 + b"=1"], BUF + 0x800), (b"X", [], BUF + 0x800), (b"k", [b"k=1"], BUF + 0x800))):
    add(Scenario(name="e.env_unset.%d" % i, function=0x43484, args=(BUF + 0x100, TB, buf), ret_bits=0, ram=RAME, real=(0x441D0, 0x4485C), stubs={0x44770: LOWER, 0x44ACC: Stub(0, 3)},
                 init=[(BUF + 0x100, name + b"\0"), (BUF + 0x800, b"\xAA" * 100)] + env_table(ents), out=[(TB, 40), (TB + 768, 8), (BUF + 0x800, 100)],
                 note="an entry beginning name= is removed, later ones shift down and the count falls; the name is copied to the buffer when it is given and shorter than 79"))

for i, (devs, r62, r63, r2c) in enumerate((([], 0, 0, 1), ([(0x11, 1)], 0, 0, 1), ([(0x11, 1)], s64(-1), 0, 1), ([(0x11, 2)], 0, 0, 1), ([(0x11, 2)], 0, s64(-1), 1),
                                         ([(0x11, 1), (0x22, 2)], 0, 0, 0), ([(0x11, 1), (0x22, 2)], 0, 0, 5), ([(0x11, 3)], s64(-1), s64(-1), 1), ([(0x11, 1), (0x22, 1)], [0, s64(-1)], 0, 1))):
    def listing(m, a, devs=devs):
        m.model.write(a[0], b"".join(be(d) for d, k in devs))
        m.model.write(a[1], b"".join(be(k) for d, k in devs))
        return len(devs)
    add(Scenario(name="e.init_devices.%d" % i, function=0x040B0, ret_bits=R32, ram=RAME,
                 stubs={0x3DF58: Stub(lambda m, a: (m.model.write(a[0], bytes(a[1])), 0)[1], 2), 0x04228: Stub(listing, 2, view=lambda m, a: ("frame", "frame")),
                        0x062C4: Stub(r62, 1), 0x06350: Stub(r63, 1), 0x2C9AC: Stub(r2c, 0)},
                 note="1 with no devices; each kind-1 or kind-2 device is set up, a negative result flags the run; 2 when flagged or the last check is zero, else 0"))

CFGW = (0xFFFFFFFFA87C7AD8, 0xFFFFFFFFA87C7AE0, 0xFFFFFFFFA87C7AE8, 0xFFFFFFFFA87C7B08)
ENDS = ((BUF, 0x80), (BUF, 0x60), (BUF + 7, 88), (BUF, 0x40), (BUF + 4, 0x3C))
for i, (v0, t7, t4, t6, addr, n) in enumerate(((1, 1, 0, 0x10000, BUF + 8, 0x100), (1, 1, 0, 0x10000, BUF, 0x20), (1, 0, 0, 0x10000, BUF + 4, 0x50), (0, 1, 0, 0x10000, BUF + 4, 0x50),
                                                (1, 1, 0, 0, BUF + 8, 0x100), (1, 0, 0, 0, BUF + 8, 0x35), (0, 1, 0, 0, BUF + 3, 0x35), (0, 0, 0, 0, BUF, 0x40), (0, 0, 0, 0x8000, BUF, 0x40),
                                                (1, 1, 5, 0x10000, BUF, 0x40), (1, 1, 0, 0x10000, 0xFFFFFFFFA0100000, 0x40), (1, 1, 0, 0, BUF + 8, 0), (1, 1, 0, 0x10000, BUF + 8, 0x10)) + tuple((1, 1, 0, t6, a, n) for t6 in (0x10000, 0) for a, n in ENDS)):
    add(Scenario(name="e.flush_cache_range.%d" % i, function=0x0E14C, args=(addr, n), ret_bits=0, ram=RAME, stubs={0x0E590: Stub(0, 2)},
                 init=[(CFGW[0], be(v0)), (CFGW[1], be(t7)), (CFGW[2], be(t4)), (CFGW[3], be(t6))],
                 note="not KSEG0 returns; a set word at 0xa87c7ae8 jumps to the other routine; else cache ops 1 and 0 by their flags over 32 or 16-byte lines, with the xor partner when the word is set"))

for i, (s, width, prec, pad) in enumerate(((b"abc", 0, 0, 0x20), (b"abc", 6, 0, 0x30), (b"abc", s64(-6), 0, 0x2A), (b"abcdef", 3, 0, 0x20), (b"abcdef", 8, 4, 0x20), (b"abcdef", s64(-8), 4, 0x20),
                                          (b"ab", 5, 9, 0x20), (b"abcdef", 0, s64(-1), 0x20), (b"", 3, 0, 0x2E), (None, 10, 0, 0x20), (None, s64(-10), 3, 0x20), (b"abc", 3, 0, 0x20), (b"abc", s64(-3), 0, 0x20))):
    add(Scenario(name="e.put_padded.%d" % i, function=0x3D978, args=(CB, BUF if s is not None else 0, width, prec), ret_bits=0, ram=RAME, stubs={0x2F000: Stub(0, 1)},
                 init=[(BUF, (s or b"") + b"\0" + b"zzzzzz"), (SP0 + 16, be(pad))],
                 note="the string (or its null-pointer text) goes through the callback, cut at prec bytes, padded left for a positive width and right for a negative one"))

for i, (cnt, pool, nm, val, c439, e3c) in enumerate(((0, 100, b"ab", b"cdef", None, None), (3, 100, b"ab", b"cdef", None, None), (30, 100, b"", b"", None, None), (31, 100, b"ab", b"cd", None, None),
                                                    (3, 764, b"ab", b"cd", 200, None), (3, 764, b"ab", b"cd", 764, None), (3, 750, b"ab", b"cd", None, None), (3, 761, b"ab", b"cd", None, None), (3, 762, b"ab", b"cd", 100, None))):
    if c439 is None:
        hook = Stub(0, 1)
    else:
        hook = Stub(lambda m, a, c=c439: (m.model.write(TB + 768, be(TB + c)), 0)[1], 1, view=lambda m, a: ("table",))
    add(Scenario(name="e.env_set.%d" % i, function=0x43764, args=(BUF, BUF + 0x100, TB), ret_bits=R32, ram=RAME, real=(0x441D0,),
                 stubs={0x3CAC0: Stub(0, 1), 0x439CC: hook, 0x4419C: Stub(0, 2), 0x44100: Stub(0, 2)},
                 init=[(BUF, nm + b"\0"), (BUF + 0x100, val + b"\0"), (TB + 768, be(TB + pool)), (TB + 772, be(cnt))], out=[(TB, 0x80), (TB + 760, 24)],
                 note="at 31 entries or a full pool an error call and -1; a short pool runs the compaction first; else the pointer, the zero end and the count are stored, name, = and value appended"))

RTC = 0xFFFFFFFFBFBE0000
for i, (write, vals) in enumerate(((0, [0x15, 0x45, 0xFF, 0xFF, 0xFF, 0x99, 0xFF]), (0, [0, 0, 0, 0, 0, 0, 0]), (1, [0xFFFFFFFF] * 7), (1, [1, 2, 0xC3, 0xC4, 0xE5, 6, 0xF7]), (0, [1, 2, 3, 4, 5, 6, 7]), (1, [1, 2, 3, 4, 5, 6, 7]))):
    regs = {0x2C: 0xFFFFFFFF if i < 3 else 0, 0x24: 0xA5A5A5A5, 0x38: 0xFFFFFFFF}
    regs.update({0x04: vals[0], 0x08: vals[1], 0x10: vals[2], 0x20: vals[3], 0x24: vals[4] if not write else 0xA5A5A5A5, 0x28: vals[5], 0x18: vals[6]})
    add(Scenario(name="e.rtc_transfer.%d" % i, function=0x0D9C8, args=(write, BUF), ret_bits=R32, ram=RAME, dev={RTC + k: v for k, v in regs.items()},
                 init=[(BUF, bytes(vals[k] & 0xFF for k in range(7)) if write else b"\xAA" * 7)], out=[(BUF, 8)],
                 note="the control word's bit 7 is cleared around reading seven clock words into the buffer (masked) or writing them back; a read returns the month word"))

REC1 = 0xFFFFFFFFA87421E0
for i, (port, name_p, first, div, verbose) in enumerate(((0, 0x1, 0, 5, 0), (0, 0x1, 0, 0, 0), (0, 0x1, 0, s64(-4), 1), (0, 0, 0, 5, 1), (0, 0x1, 0x30, 5, 1),
                                                           (1, 0x1, 0, 5, 0), (1, 0, 0, 0, 1), (1, 0x1, 0x31, 5, 1), (2, 0x1, 0, 5, 1), (1, 0, 0, 3, 0))):
    rec = REC1 + port * 1052
    add(Scenario(name="e.default_baud.%d" % i, function=0x1F91C, args=(port,), ret_bits=0, ram=RAME,
                 stubs={0x3E400: Stub(BUF if name_p else 0, 1), 0x42710: Stub(BUF + 0x40, 1), 0x1FF90: Stub(div, 1), 0x3CAC0: Stub(0, 2)},
                 init=[(BUF, b"x\0"), (BUF + 0x40, bytes([first, 0])), (rec, be(0xDEADBEEF)), (0xFFFFFFFFA8746D60, be(verbose))], out=[(rec, 4)],
                 note="a port's variable is looked up and parsed; a valid divisor keeps the word, else 9600 for port 0 or 1200, with a warning when the flag is set"))

for i, fill in enumerate((0xAA, 0x00)):
    add(Scenario(name="e.install_vectors.%d" % i, function=0x0EDF8, ret_bits=0, ram=RAME, stubs={0x0E14C: Stub(0, 2)},
                 init=[(P, bytes([fill]) * 0x200)] + [(0xFFFFFFFF80000000 + k, bytes([fill]) * 0x40) for k in (0, 0x80, 0x100, 0x180, 0x1000)],
                 out=[(P + 0x30, 0x50), (0xFFFFFFFF80000000, 0x30), (0xFFFFFFFF80000080, 0x30), (0xFFFFFFFF80000100, 0x30), (0xFFFFFFFF80000180, 0x30), (0xFFFFFFFF80001010, 12)],
                 note="three words of the record cleared, four 48-byte vector stubs copied from flash, two flash addresses stored, the ranges flushed"))


# ---- package f: more routines of the first slice

DEVA = 0xFFFFFFFFBFBE0000                          # a device address the access probe reads
VECW = [(VEC[0] + k, bytes((k + i) & 0xFF for i in range(0x40))) for k in (0, 0x80, 0x100, 0x180)] + [(0xFFFFFFFF80001010, bytes(range(0x91, 0x9D)))]


def stop_after(n):
    """A callee that ends the run at its n-th call: SGI's routine prints and then spins forever."""
    def stop(m, a):
        m.state["stops"] = m.state.get("stops", 0) + 1
        if m.state["stops"] >= n:
            m.stopped = m.done = True
            m.mu.emu_stop()
        return 0
    return stop


for i, (size, addr, jumped, ident) in enumerate(((1, DEVA, 0, 0), (2, DEVA + 2, 0, 0), (4, DEVA + 4, 0, 1), (3, DEVA, 0, 0), (0, DEVA, 0, 1), (8, DEVA, 0, 0),
                                                  (1, DEVA, 1, 0), (4, DEVA, 1, 1), (3, DEVA, 1, 0))):
    add(Scenario(name="f.probe_access.%d.%d" % (i, size), function=0x30FC0, args=(addr, size), ret_bits=R32, ram=RAME, dev={addr: 0x12345678, MC + 0xEC: 0xFFFFFFFF},
                 stubs={0x0BCF8: Stub(ident, 0), 0x3A0A0: Stub(0x4321, 0), 0x0EAC0: Stub(0, 0), 0x0EDF8: Stub(0, 0), 0x42030: Stub(jumped, 1, view=frame_view),
                        0x0EC54: Stub(0, 0), 0x0EAA0: Stub(0x55, 1), 0x3CAC0: Stub(0, 1), 0x10AB8: Stub(0, 1)},
                 init=[(0xFFFFFFFFA8740E94, be(0x1111)), (0xFFFFFFFFA8741094, be(0x2222))], out=[(0xFFFFFFFFA8740E94, 4), (0xFFFFFFFFA8741094, 4)],
                 note="the memory controller word is cleared, the vectors pushed and a jump buffer made; a first return reads size bytes at the address, a second one only restores; a bad size prints"))

for i, (recid, flag, ret, count) in enumerate(((0, 0, 0, 0x33), (0, 1, 0, 0x33), (1, 1, 0, 0x44), (1, 1, s64(-1), 0x44), (0, 0, s64(-1), 0x55), (1, 0, 2, 0x66))):
    def fmt(m, a, recid=recid, flag=flag, count=count):
        m.model.write(REC + 128 * (recid if flag else 0) + 12, be(count))
        return 0
    add(Scenario(name="f.console_printf.%d" % i, function=0x3CAC0, args=(0xFFFFFFFF9FC50000, 0x11, 0x22, 0x33), ret_bits=R32, ram=RAME, patch=[patch_word(0x7EEE0, REC)],
                 stubs={0x0BCF8: Stub(recid, 0), 0x3D044: Stub(fmt, 3, view=varargs_view), 0x3C2D0: Stub(ret, 0)},
                 init=[(0xFFFFFFFFA8746D20, be(flag)), (REC, b"\xAA" * 0x100)], out=[(REC, 0x100)],
                 note="the record's output buffer is the frame's, 128 bytes, count zero; the formatter runs with the sink and the argument slots; -1 from the flush is returned, else the count"))

for i, dev in enumerate(([0x0], [0x8000], [0xFFFF7FFF], [0x7FFF, 0x7FFF]), start=0):
    for j, polls in enumerate(([0], [1, 1, 0, 1, 0, 1, 1, 1, 0], [1, 0], [0, 1, 0, 0])):
        add(Scenario(name="f.bus_block_setup.%d.%d" % (i, j), function=0x00BD0, ret_bits=0, dev={0xFFFFFFFFBFBD8020: dev, 0xFFFFFFFFBFBD8010: polls},
                     note="unless bit 15 of the status word is set, three commands are each written and the busy bit polled, 23 words cleared and three set"))

CPUT = [(REC, bytes(0x300))]


def tx(wr, res):
    return lambda m, a: (m.model.write(a[3], be(wr)), res)[1]


for i, (c, flag, ident, col, route, wr, res) in enumerate((
        (0x41, 0, 0, 0, 0, 1, 0), (0x41, 0, 0, 5, 1, 1, 0), (0x41, 1, 1, 5, 1, 1, 0), (0x41, 0, 0, 5, 0, 0, 0), (0x41, 0, 0, 5, 0, 1, 7), (0x41, 1, 0, 5, 1, 1, 0),
        (0x09, 0, 0, 0, 0, 1, 0), (0x09, 0, 0, 3, 0, 1, 0), (0x09, 0, 0, 7, 0, 1, 0), (0x09, 1, 1, 3, 1, 1, 0), (0x09, 0, 0, 3, 0, 0, 0), (0x09, 0, 0, s64(-3) & 0xFFFFFFFF, 0, 1, 0),
        (0x0A, 0, 0, 5, 0, 1, 0), (0x0A, 1, 1, 9, 1, 1, 0), (0x0A, 0, 0, 5, 0, 0, 0), (0x20, 0, 0, 5, 0, 1, 0), (0x07, 0, 0, 5, 0, 1, 0), (0x80, 0, 0, 5, 0, 1, 0), (0x141, 0, 0, 5, 0, 1, 0),
        (0x7E, 0, 0, 0xFFFFFFFF, 0, 1, 0))):
    add(Scenario(name="f.console_putc.%d.%x" % (i, c), function=0x3C144, args=(c,), ret_bits=R32, ram=RAME, patch=[patch_word(0x7EEE0, REC), patch_word(0x556D0, route)],
                 stubs={0x0BCF8: Stub(ident, 0), 0x1030C: Stub(tx(wr, res), 4, view=frame_view), 0x34D9C: Stub(0x66, 1)},
                 init=[(0xFFFFFFFFA8746D20, be(flag)), (REC + 128 * (ident if flag else 0) + 0x10, be(col))], out=[(REC + 128 * (ident if flag else 0) + 0x10, 4)],
                 note="a tab sends spaces to the next multiple of 8 columns, a newline a carriage return first and zeroes the column, printable characters count; the byte goes out by one of two routines"))

STK = 0xFFFFFFFFA8741340
for d in (0, 1, 3, 4, 5):
    add(Scenario(name="f.push_vectors.%d" % d, function=0x0EAC0, ret_bits=0, ram=RAME, stubs={0x3CAC0: Stub(0, 1), 0x0E14C: Stub(0, 2)},
                 init=VECW + [(STK, b"\xCC" * 0x340), (0xFFFFFFFFA8741660, be(d)), (VEC[0] + 0x1014, be(0x1234)), (VEC[0] + 0x1018, be(0x5678))],
                 out=[(STK, 0x340)], note="the four vector stubs and two words are copied into the slot the depth word picks and the depth rises; a full stack prints first"))
    add(Scenario(name="f.pop_vectors.%d" % d, function=0x0EC54, ret_bits=0, ram=RAME, stubs={0x0E14C: Stub(0, 2)},
                 init=[(VEC[0] + k, b"\xEE" * 0x40) for k in (0, 0x80, 0x100, 0x180)] + [(STK + k, bytes((k + x) & 0xFF for x in range(0x40))) for k in range(0, 0x340, 0x40)] + [(0xFFFFFFFFA8741660, be(d))],
                 out=[(VEC[0], 0x1C0), (VEC[0] + 0x1010, 12), (0xFFFFFFFFA8741660, 4)],
                 note="the depth falls and that slot is copied back over the vectors and the two words, each range flushed; an empty stack returns"))

SER = 0xFFFFFFFFA87421E0
for i, (p, last, count, flags, name) in enumerate(((0, 0, 0, 0, b"d2"), (0, 0, 3, 0x1, b"x"), (0, 0, 1, 0x10, b"r1"), (0, 0, 2, 0x80, b"d1"), (0, 0, 2, 0, b"s1"), (0, 0, 2, 0, None), (0, 0, 0, 0, b""),
                                                   (REC, 0x77, 2, 0, b"d2"), (REC, 0x55, 2, 0, b"d2"), (REC, 0, 1, 0, b"rx"), (REC, 0x99, 0, 0, b"x"))):
    add(Scenario(name="f.serial_init.%d" % i, function=0x1F770, args=(p,), ret_bits=R32, ram=RAME,
                 stubs={0x3DF58: Stub(0, 2), 0x3E400: Stub(BUF + 0x300 if name is not None else 0, 1), 0x1F91C: Stub(0, 1), 0x20440: Stub(0, 1)},
                 init=[(REC + 0x10, be(0x55)), (0xFFFFFFFFA8742A1C, be(last)), (0xFFFFFFFFA8742A18, be(count)), (0xFFFFFFFFA8740DAC, be(flags)), (BUF + 0x300, (name or b"") + b"\0"),
                       (SER, b"\xAA" * 0x40)], out=[(SER, 0x40), (SER + 0x40C, 0x20), (SER + 0x82C, 8), (0xFFFFFFFFA8742A18, 8), (0xFFFFFFFFA8740DAC, 4)],
                 note="a record's word (or a default of 2 ports) fixes the count; the status word gets bits 5 and 4; the console variable swaps the register pair of the two ports; each port is set up in turn"))

BR = 0xFFFFFFFFBFBC0007
EXTRA = {0xFFFFFFFFBFBC0007: 1, 0xFFFFFFFFBFBD4007: 2, 0xFFFFFFFFBFBE00FB: 3, 0xFFFFFFFFBFBE00FF: 4}
for i, (strap, stuck) in enumerate(((0x00, ()), (0x20, ()), (0x01, ()), (0x00, (0xFFFFFFFFBFBC0007,)), (0x20, (0xFFFFFFFFBFBE00FB,)), (0x00, (0xFFFFFFFFBFBE00FF,)), (0x00, (0xFFFFFFFFBFBD9007,)),
                                    (0x20, (0xFFFFFFFFBFBD9897,)), (0x20, (0xFFFFFFFFBFBD9887,)), (0x00, (0xFFFFFFFFBFBD9017,)), (0x00, (0xFFFFFFFFBFBC0007, 0xFFFFFFFFBFBE00FB, 0xFFFFFFFFBFBD9007)))):
    base = 0xFFFFFFFFBFBD9880 if strap & 0x20 else 0xFFFFFFFFBFBD9000

    def rd(m, a, w, stuck=stuck):
        v = m.state.get(a, 0x3C)
        return v ^ 0xFF if a in stuck else v

    def wr(m, a, w, v):
        m.state[a] = v
    bad = [a for a in stuck if a in (BR, 0xFFFFFFFFBFBE00FB, 0xFFFFFFFFBFBE00FF, base + 7, base + 0x17)]
    add(Scenario(name="f.bus_register_selftest.%d.%02x" % (i, strap), function=0x03EB0, ret_bits=0, dev={PBUS_REG: strap}, dev_default=rd, on_dev_write=wr,
                 stubs={0x03C10: Stub(stop_after(2 + len(bad)), 1)}, reach=(("CALL", "fn_03c10"),) if bad else (),
                 note="byte registers written and read back in four places, the failures kept in bits 0, 2 and 3; any failure prints a header and one line each, then spins"))

NUMS = (b"123", b"0", b"0x1F", b"0X1f", b"0b101", b"0B11", b"017", b"-5", b"--5", b"---5", b"  \t42", b"A5", b" A5", b"4294967295", b"4294967296", b"-2147483648", b"2147483648", b"-2147483649",
        b"abc", b"", b"0x", b"-0x10", b"0xFFFFFFFF", b"0x100000000", b"9z", b"0b2", b"08", b"0q", b"1234567890123")
for i, text in enumerate(NUMS):
    add(Scenario(name="f.parse_number.%d" % i, function=0x42710, args=(BUF, BUF + 0x100), ret_bits=R32, ram=RAME, real=(0x426B0,), stubs={0x3CAC0: Stub(0, 1)},
                 init=[(BUF, text + b"\0z"), (BUF + 0x100, b"\xAA" * 8)], out=[(BUF + 0x100, 8)],
                 note="a sign, a 0, 0b or 0x prefix for base 8, 2 or 16, then digits below the base into a word; the pointer past them is returned; an overflow or 0x80000000 with a minus sign prints"))
add(Scenario(name="f.parse_number.null", function=0x42710, args=(0, BUF + 0x100), ret_bits=R32, ram=RAME, real=(0x426B0,), stubs={0x3CAC0: Stub(0, 1)},
             init=[(BUF + 0x100, b"\xAA" * 8)], out=[(BUF + 0x100, 8)], note="a null string gives 0 and a zeroed word"))

VT = 0x7C3C0                                       # the variable table in flash: three-word entries (name, cell, flags), the count at +0x54
VN = (b"a", b"B", b"c", b"d")
VF = (0, 1, 2, 6)


def same_name(m, a):
    x, y = (bytes(m.model.read(p, 8)).split(b"\0")[0].lower() for p in a[:2])
    return 0 if x == y else 1


for mode in (0, 1, 2):
    for name in (b"a", b"b", b"C", b"d", b"zz"):
        for vi, val in enumerate((None, b"", b"12", b"*x", b"\x01")):
            add(Scenario(name="f.set_variable.%d.%s.%d" % (mode, name.decode(), vi), function=0x33F70, args=(BUF + 0x200, BUF + 0x300 if val is not None else 0, mode), ret_bits=R32, ram=RAME,
                         patch=[patch_word(VT + 12 * k, 0xFFFFFFFF & (0x80100400 + 0x10 * k)) for k in range(4)] + [patch_word(VT + 12 * k + 4, 0x80100500 + 0x10 * k) for k in range(4)] +
                               [patch_word(VT + 12 * k + 8, VF[k]) for k in range(4)] + [patch_word(VT + 0x54, 4)],
                         stubs={0x447A8: Stub(same_name, 2), 0x42710: Stub(0, 2), 0x02984: Stub(0, 1), 0x02924: Stub(0, 2), 0x43464: Stub(0, 2), 0x43404: Stub(0, 3)},
                         init=[(BUF + 0x200, name + b"\0"), (BUF + 0x300, (val or b"") + b"\0"), (0xFFFFFFFFA8746580, be(0x77))] +
                              [(BUF + 0x400 + 0x10 * k, VN[k] + b"\0") for k in range(4)] + [(BUF + 0x500 + 0x10 * k, be(0xDEAD)) for k in range(4)],
                         out=[(BUF + 0x500, 0x40), (0xFFFFFFFFA8746580, 4)],
                         note="the name picks a table entry; a read-only one refuses unless the mode is 1; a numeric one is parsed or cleared; the value (or an empty text) goes to the store routine and then the environment table"))
for r in (2, 7):
    add(Scenario(name="f.set_variable.store.%d" % r, function=0x33F70, args=(BUF + 0x200, BUF + 0x300, 0), ret_bits=R32, ram=RAME, patch=[patch_word(VT + 0x54, 0)],
                 stubs={0x02924: Stub(r, 2), 0x43464: Stub(0, 2), 0x43404: Stub(0, 3)}, init=[(BUF + 0x200, b"q\0"), (BUF + 0x300, b"v\0")],
                 note="with no table entries the value goes straight to the store routine, whose result of 2 is returned at once"))

add(Scenario(name="f.serial_chip_setup", function=0x039E0, ret_bits=0, note="twenty byte writes to one register, each after a delay loop"))


# ---- package g: more routines of the first slice

HIGHRAM = [(0xFFFFFFFFA8747000, 0xFFFFFFFFA8748000)]
RAMG = RAME + HIGHRAM
VT2 = 0x6E4F0                                       # the variable table in flash: 44-byte entries (name, then words at +32, +36 type, +40 key), a zero key ends it


def vtable(entries):
    out = [(VT2 + 44 * i, name.ljust(32, b"\0") + be(arg) + be(typ) + be(key)) for i, (name, arg, typ, key) in enumerate(entries)]
    return out + [(VT2 + 44 * len(entries), bytes(44))]


# 0x0d360: the clock record
CLK = 0xFFFFFFFFA8741330
GOOD = bytes((0x45, 0x30, 0x13, 0x27, 0x11, 0x56))


def clock_read(calls):
    def rd(m, a):
        n = m.state.get("calls", 0)
        m.state["calls"] = n + 1
        ret, data = calls[min(n, len(calls) - 1)]
        m.model.write(a[1], data)
        return ret
    return rd


for i, (calls, probe, cnt) in enumerate((
        ([(0, GOOD)], [0], 0), ([(0, GOOD)], [0], 5), ([(0, GOOD)], [0], 6), ([(0, GOOD)], [0], 9),
        ([(0, bytes((0x59, 0x59, 0x23, 0x31, 0x12, 0x99)))], [0], 0), ([(0, bytes((0x00, 0x00, 0x00, 0x01, 0x01, 0x00)))], [0], 0),
        ([(0, bytes((0x60, 0x30, 0x13, 0x27, 0x11, 0x56)))], [0], 0), ([(0, bytes((0x45, 0x60, 0x13, 0x27, 0x11, 0x56)))], [0], 0),
        ([(0, bytes((0x45, 0x30, 0x24, 0x27, 0x11, 0x56)))], [0], 0), ([(0, bytes((0x45, 0x30, 0xD3, 0x27, 0x11, 0x56)))], [0], 0),
        ([(0, bytes((0x45, 0x30, 0x13, 0x00, 0x11, 0x56)))], [0], 0), ([(0, bytes((0x45, 0x30, 0x13, 0x32, 0x11, 0x56)))], [0], 0),
        ([(0, bytes((0x45, 0x30, 0x13, 0xF1, 0x11, 0x56)))], [0], 0), ([(0, bytes((0x45, 0x30, 0x13, 0x27, 0x00, 0x56)))], [0], 0),
        ([(0, bytes((0x45, 0x30, 0x13, 0x27, 0x13, 0x56)))], [0], 0), ([(0, bytes((0x45, 0x30, 0x13, 0x27, 0x11, 0x56)))], [0], 0),
        ([(0, bytes((0x4F, 0x3F, 0x13, 0x1F, 0x0F, 0xFF)))], [0], 0), ([(0, bytes((0x45, 0x30, 0x13, 0x27, 0x11, 0x56)))], [0], 7),
        ([(0, bytes((0x60, 0x30, 0x13, 0x27, 0x11, 0x56)))], [0], 7), ([(0x80, GOOD)], [0], 0), ([(0xFF, GOOD)], [0], 5), ([(0x80, GOOD)], [0], 6),
        ([(0, GOOD)], [1], 0), ([(0, GOOD)], [7], 5), ([(0, GOOD)], [1], 6), ([(0x80, GOOD), (0, GOOD)], [0], 0), ([(0, GOOD), (0, GOOD)], [1, 0], 0),
        ([(0x80, GOOD), (0x80, GOOD)], [0], 0), ([(0x80, GOOD), (0, bytes((0x60, 0, 0, 1, 1, 0)))], [0], 0), ([(0, GOOD), (0x80, GOOD)], [1, 1], 4),
        ([(0x80, GOOD), (0, GOOD)], [0], 5), ([(0x80, GOOD), (0, GOOD)], [0], 4),
        ([(0, bytes((0x60, 0x30, 0x13, 0x27, 0x11, 0x56)))], [0], 6), ([(0, bytes((0x60, 0x30, 0x13, 0x27, 0x11, 0x56)))], [0], 5), ([(1, GOOD)], [0], 0), ([(0x7F, GOOD)], [0], 0), ([(0x81, GOOD)], [2], 0))):
    add(Scenario(name="g.read_clock_record.%d" % i, function=0x0D360, args=(BUF + 0x100,), ret_bits=0, ram=RAMG,
                 stubs={0x0D9C8: Stub(clock_read(calls), 2, view=frame_view), 0x0DB04: Stub(probe, 0), 0x0D970: Stub(0, 0), 0x3CAC0: Stub(0, 1)},
                 init=[(BUF + 0x100, b"\xAA" * 16), (CLK, be(0x77)), (CLK + 4, be(cnt))], out=[(BUF + 0x100, 16), (CLK, 8)],
                 note="six BCD bytes become halfwords (year + 1940); a fault flag, a failed probe or a field out of range prints and counts, up to six times, with one retry for the first fault"))

# 0x311e0: the clock measurement
CLKC = 0xFFFFFFFFA8745DC0


def tick_reads(a, b):
    """The clock register at 0xbfbe0004: each wait starts with two reads, then polls until it changes."""
    return [a, a, a, a + 1, b, b, b, b + 1]


for i, (slot, cached, c1, c2, cfg, prid, wait) in enumerate((
        (1, 0, 0, 0, 0, 0, 0), (7, 0, 0, 0, 0, 0, 0), (0, 0x1234, 0, 0, 0, 0, 0))):
    add(Scenario(name="g.measure_clock_entry.cached.%d" % i, function=0x311E0, args=(slot,), ret_bits=R32, ram=RAMG, stubs={0x0DC14: 0, 0x34A40: c1, 0x34A64: cfg, 0x3E294: prid},
                 init=[(CLKC, be(cached))], out=[(CLKC, 4)], note="a nonzero slot returns 0; slot 0 returns its cached word without measuring"))

DELTAS = (0, 1_000_000, 3_000_000, 5_000_000, 8_000_000, 12_000_000, 20_000_000, 33_000_000, 40_000_000, 50_000_000, 66_000_000, 75_000_000, 100_000_000, 133_000_000, 150_000_000, 200_000_000,
          0xFFFFFFFF, 0x7FFFFFFF)
for i, delta in enumerate(DELTAS):
    for j, (ec, imp, w) in enumerate(((0, 0x0400, 0), (1, 0x0400, 1), (2, 0x2000, 0), (3, 0x2100, 1), (4, 0x2300, 0), (2, 0x0900, 1), (1, 0x2300, 0), (2, 0x2001, 1), (3, 0x2101, 0), (4, 0x2301, 1), (1, 0x2201, 0))):
        if (i + j) % 3 and delta not in (0, 0x7FFFFFFF):
            continue
        base = 1000 + 7 * i
        add(Scenario(name="g.measure_clock_entry.%d.%d" % (i, j), function=0x311E0, args=(0,), ret_bits=R32, ram=RAMG, stubs={0x0DC14: 0, 0x34A40: [base, (base + delta) & 0xFFFFFFFF],
                     0x34A64: (ec << 28) | 0x1234, 0x3E294: Stub(imp, 0)}, dev={0xFFFFFFFFBFBE0004: tick_reads(3, 9) if w else [4, 5, 5, 6, 6, 7, 7, 8]},
                     init=[(CLKC, be(0))], out=[(CLKC, 4)],
                     note="two Count readings across clock ticks give the elapsed count; the nearest table entry, divided by the part's divisor, sets the controller word and is cached and returned"))

# 0x0e2c4: the cache geometry words
CGW = (0xFFFFFFFFA87C7AD8, 0x38)
CGR = [(0xFFFFFFFFA87C7000, 0xFFFFFFFFA87C8000), (0xFFFFFFFFA8747000, 0xFFFFFFFFA8748000)]
for i, (cfg, sc, imp, a904, status) in enumerate((
        (0x00000000, 0x80000, 0x0400, 0, 0xFFFFFFFF), (0x00000E00, 0x20000, 0x0400, 0, 0x30000001), (0x000001C0, 0x20000, 0x0400, 0, 0x10), (0x00000A40, 0x400000, 0x0400, 0, 0),
        (0x00000600, 0x10000, 0x0900, 0, 0xFFFFFFFE), (0x00000240, 0, 0x0400, 0, 0x30000001), (0x00000E00, 0, 0x0900, 0, 0xFFFFFFFF), (0x000001C0, 0, 0x0400, 0x10, 0x5),
        (0x00000A40, 0, 0x2000, 0, 0x30000001), (0x00000A40, 0, 0x2000, 0x10, 0), (0x00000A40, 0, 0x2100, 0, 1), (0x00000A40, 0, 0x2100, 0x11, 0xFFFFFFFF),
        (0x00000E40, 0, 0x2300, 0, 0xFFFFFFFE), (0x000005C0, 0, 0x2300, 1, 0x30000000), (0x00000000, 0, 0x0000, 0, 0), (0x00000A40, 0, 0x2200, 7, 0x30000001),
        (0x00000A40, 0, 0x2400, 0, 0x30000001), (0xFFFFFFFF, 0x1000, 0x2000, 0xFFFFF, 0xFFFFFFFF),
        (0x00000A40, 0, 0x2001, 0, 0x30000001), (0x00000A40, 0, 0x2101, 0, 0x30000001), (0x00000A40, 0, 0x23FF, 0, 0x30000001), (0x00000A40, 0, 0x2201, 0, 0x30000001))):
    add(Scenario(name="g.cache_geometry_words.%d" % i, function=0x0E2C4, ret_bits=0, ram=RAMG + CGR, cp0={(12, 0): status, (16, 0): cfg, (15, 0): imp},
                 stubs={0x0E4D0: Stub(sc, 0), 0x0A904: Stub(a904, 1)}, init=[(CGW[0], b"\xAA" * CGW[1]), (0xFFFFFFFFA8747500, be(0xAAAAAAAA))],
                 out=[CGW, (0xFFFFFFFFA8747500, 4)],
                 note="Status is read and cleared of bit 0, the sizes come from Config's two 3-bit fields, the secondary cache values from the probe or, with none and a PRId of 0x20, 0x21 or 0x23, from the size routine; Status is written back"))

# 0x01640: the alias probe, on a window at 0x20000000 that wraps every `size` bytes
MEM = 0x20000000


class Alias:
    """Memory that wraps every `size` bytes (0: never). Only the words in `mask` of a write that wraps onto the first 16 bytes show through;
    the words in `bad` of the first 16 bytes, and in `bad2` of the 16 at `at2`, read back flipped."""

    def __init__(self, size=0, mask=0xF, bad=0, bad2=0, at2=0):
        self.size, self.mask, self.bad, self.bad2, self.at2 = size, mask, bad, bad2, at2

    def key(self, off):
        return off % self.size if self.size else off

    def read(self, m, ea, w):
        off = ea - MEM
        v = m.state.get(self.key(off), 0)
        if off < 16 and self.bad >> (off >> 2) & 1 or self.at2 <= off < self.at2 + 16 and self.bad2 >> ((off - self.at2) >> 2) & 1:
            v ^= 0x100
        return v

    def write(self, m, ea, w, v):
        off = ea - MEM
        k = self.key(off)
        if off >= self.size > 0 and k < 16 and not self.mask >> (k >> 2) & 1:
            return
        m.state[k] = v


def alias_scn(name, mem, f1, f2, f3, f4, arg=0x5A5A):
    add(Scenario(name="g.probe_alias_size.%s" % name, function=0x01640, args=(arg,), ret_bits=R32, regs={"f1": f1, "f2": f2, "f3": f3, "f4": f4}, dev_default=mem.read, on_dev_write=mem.write,
                 stubs={0x01984: Stub(0, 2)}, budget=400000,
                 note="four marker words are written at 0x20000000 and read back; then at doubling offsets until they show at the base; the size found is shifted by f3, or 0 when the first test fails"))


for i, bad in enumerate((1, 2, 4, 8, 0xF, 5)):
    alias_scn("first_fails.%d" % i, Alias(bad=bad), 0x1000, 0x2000000, 3, 0x20)
for i, (size, mask, f3) in enumerate(((0, 0xF, 3), (0, 0xF, 5), (0x1000, 0xF, 3), (0x4000, 0xF, 4), (0x40000, 0xF, 3), (0x4000, 0x3, 3), (0x4000, 0x5, 3), (0x1000, 0x8, 2), (0x4000, 0x1, 3),
                                      (0x100000, 0xF, 0), (0x100000, 0xE, 3), (0x400000, 0xF, 3))):
    alias_scn("size.%d.%x" % (i, size), Alias(size, mask), 0x1000, 0x2000000, f3, 0x20 + i)
for i, (size, bad2) in enumerate(((0, 1), (0, 8), (0, 0xF), (0x4000, 2), (0x40000, 4), (0x4000, 0))):
    alias_scn("last_fails.%d" % i, Alias(size, 0xF, bad2=bad2, at2=0x1000000), 0x1000, 0x2000000, 3, 0x20 + i)
alias_scn("other_f1", Alias(0x20000), 0x2000, 0x2000000 >> 1 << 1, 3, 0x1000)
alias_scn("other_f1_wide", Alias(0x80000), 0x800, 0x800 * 4 ** 5 * 2, 2, 0xFFFFC000)
alias_scn("arg_zero", Alias(0), 0x1000, 0x2000000, 3, 0, arg=0)

# 0x0f0b0: load the variables from the NVRAM
TB6D60 = 0xFFFFFFFFA8746D60
E0 = 0xFFFFFFFF9FC7E4F0


def frame_word(v):
    """A callee that fills the word its second argument points at (in the caller's frame)."""
    return lambda m, a: (m.model.write(a[1], be(v)), 0)[1]


def frame_bytes_view(n):
    return lambda m, a: tuple(bytes(m.model.read(x, n)).hex() if m.stack_lo <= x < m.sp0 else x for x in a)


for i, (types, s2probe, bit0, d14, c02944, c3e3e0, empty) in enumerate((
        ((250,), 0, 1, 0, 0, 0, False), ((250,), 0, 0, 1, 0, 0, False), ((250,), 0, 0, 0, 0, 0, False), ((250, 181, 197), 1, 0, 1, 0, 0, False),
        ((181,), 0, 0, 0, 0, 0, False), ((181,), 0, 1, 0, 0, 0, False), ((181,), 0, 0, 1, 0, 0, False), ((181, 250, 181), 1, 0, 1, 0, 0, False),
        ((197,), 0, 0, 0, 0, 0, False), ((214, 197), 0, 0, 0, 0, 0, False), ((0x11,), 0, 0, 0, 0, 0, False), ((0x11, 0x12), 0, 0, 0, 0, 1, False), ((0x11,), 0, 0, 0, 0, 1, False),
        ((250, 181, 197, 214, 0x11, 250, 181, 0x12), 0, 0, 0, 0, 0, False), ((250, 181, 197, 214, 0x11, 250, 181, 0x12), 0, 1, 1, 0, 1, False),
        ((250,), 0, 0, 0, 1, 0, False), ((250, 181), 0, 0, 0, 1, 1, False), ((), 0, 0, 0, 0, 0, True), ((), 0, 0, 0, 1, 0, True))):
    ents = [(b"var%d" % k, 0x100 + k, t, 0x20 + k) for k, t in enumerate(types)]
    add(Scenario(name="g.load_variables_from_nvram.%d" % i, function=0x0F0B0, ret_bits=0, ram=RAMG, patch=vtable(ents) if not empty else [(VT2 + 40, be(0))],
                 stubs={0x433F0: Stub(0, 1), 0x02944: Stub(c02944, 0), 0x0AFE4: Stub(bit0, 0), 0x0DC14: Stub(d14, 0), 0x02A24: Stub(0, 0), 0x3CAC0: Stub(0, 2), 0x028C4: Stub(BUF + 0x40, 2),
                        0x0F7B0: Stub(BUF + 0x80, 1), 0x43764: Stub(0, 3), 0x3DD10: Stub(frame_word(0x1234), 3, view=frame_view), 0x44724: Stub(BUF + 0xC0, 1), 0x02904: Stub(0, 3),
                        0x3E3E0: Stub(c3e3e0, 2), 0x02964: Stub(0, 2), 0x0F2AC: Stub(0, 0), 0x0CA28: Stub(0, 1), 0x31418: Stub([0, 0x77][c3e3e0], 1)},
                 init=[(TB6D60, be(0xDEAD))], out=[(TB6D60, 4)],
                 note="the table's entries are loaded by type code (250 and 181 only on some strap and probe results, 197 and 214 from the entry's own word, others by name), then the table pointer is recorded and a nonzero check prints"))

# 0x0f568: store a variable in the NVRAM
def fill_frame(v):
    return lambda m, a: (m.model.write(a[0], be(v)), 0)[1]


# (type code, value text, name looked up, 0xf86c result, 0x29c4 result, 0x2904 result, 0x42b94 result, mode word)
for i, (typ, val, name, r86c, r9c4, r2904, r42b94, mode) in enumerate((
        (178, b"abc", b"var0", 0, 0, 0, 0, 0), (178, b"Abc", b"var0", 0, 0, 0, 0, 0), (178, b"", b"var0", 0, 0, 5, 0, 0), (178, b"\x01x", b"var0", 0, 0, 0, 0, 0), (178, b"~z", b"VAR0", 0, 0, 0, 0, 0),
        (250, b"x", b"var0", 0, 0, 0, 0, 0), (250, b"x", b"var0", BUF + 0x40, 1, 0, 0, 0), (250, b"x", b"var0", BUF + 0x40, 0, 3, 0, 0), (250, b"x", b"var0", BUF + 0x40, 0, 0, 0, 0),
        (181, b"192.168.0.1", b"var0", 0, 0, 0, 0, 0), (181, b"", b"var0", 0, 0, 9, 0, 0),
        (238, b"0", b"var0", 0, 0, 0, 0, 0), (238, b"2400", b"var0", 0, 0, 0, 2400, 0), (238, b"2399", b"var0", 0, 0, 4, 2399, 0), (238, b"36", b"var0", 0, 0, 0, 36, 0), (238, b"3", b"var0", 0, 0, 0, 0xFFFFFFFF, 0),
        (239, b"x", b"var0", 0, 0, 0, 0, 0), (239, b"y", b"var0", 0, 0, 6, 0, 0), (197, b"x", b"var0", 0, 0, 0, 0, 0), (214, b"x", b"var0", 0, 0, 0, 0, 0), (214, b"x", b"var0", 0, 0, 0, 0, 2),
        (0x11, b"x", b"var0", 0, 0, 0, 0, 0), (0x11, b"x", b"var0", 0, 0, 7, 0, 0), (0x13, b"yes", b"var0", 0, 0, 1, 0, 0),
        (178, b"abc", b"nope", 0, 0, 0, 0, 0), (178, b"abc", b"nope", 0, 0, 0, 0, 2), (178, b"abc", b"nope", 0, 0, 0, 0, 1), (178, b"abc", b"", 0, 0, 0, 0, 2))):
    add(Scenario(name="g.store_variable_to_nvram.%d.%d" % (typ, i), function=0x0F568, args=(BUF + 0x200, BUF + 0x300), ret_bits=R32, ram=RAMG,
                 patch=vtable([(b"zzz", 0x1FF, 0x20, 0x10), (b"var0", 0x100, typ, 0x20), (b"yyy", 0x1FE, 0x21, 0x11)]),
                 stubs={0x447A8: Stub(same_name, 2), 0x0F86C: Stub(r86c, 1), 0x029C4: Stub(r9c4, 0), 0x02904: Stub(r2904, 3, view=frame_bytes_view(4)), 0x444B4: Stub(fill_frame(0x0A0B0C0D), 2, view=frame_view),
                        0x42B94: Stub(r42b94, 1), 0x0DB98: Stub(0, 0), 0x02A04: Stub(0, 2)},
                 init=[(BUF + 0x200, name + b"\0"), (BUF + 0x300, val + b"\0"), (0xFFFFFFFFA8746580, be(mode))], out=[(BUF + 0x300, 8)],
                 note="the name picks a table entry; its type code decides how the value is stored: lowercased, as an address, as a number, divided, or as it is; no match and a mode word of 2 calls the other routine"))
add(Scenario(name="g.store_variable_to_nvram.empty", function=0x0F568, args=(BUF + 0x200, BUF + 0x300), ret_bits=R32, ram=RAMG, patch=[(VT2 + 40, be(0))],
             stubs={0x02A04: Stub(0, 2)}, init=[(BUF + 0x200, b"a\0"), (BUF + 0x300, b"b\0"), (0xFFFFFFFFA8746580, be(2))], note="an empty table goes straight to the end"))
add(Scenario(name="g.store_variable_to_nvram.empty_other", function=0x0F568, args=(BUF + 0x200, BUF + 0x300), ret_bits=R32, ram=RAMG, patch=[(VT2 + 40, be(0))],
             stubs={0x02A04: Stub(0, 2)}, init=[(BUF + 0x200, b"a\0"), (BUF + 0x300, b"b\0"), (0xFFFFFFFFA8746580, be(3))], note="an empty table and a mode word other than 2 returns 0"))

# 0x030b4: build and run a routine copied to RAM
PTR = 0xFFFFFFFF9FC0E14C                          # the address the allocator hands back: any stubbed function's entry, called through jalr


def fill_word(v):
    return lambda m, a: (m.model.write(a[1], be(v)), 0)[1]


for i, (mode, bit15, num, low) in enumerate(((0, 0, 0x1234, 0), (1, 0, 5, 0), (2, 0, 0x7FFFFFFF, 0), (3, 0, 9, 0), (0, 1, 0x1234, 0), (1, 1, 0, 0), (0, 0, 0, 0), (2, 0, 0, 0), (9, 0, 1, 0), (0xFFFFFFFF, 0, 0xFFFFFFFF, 0),
                                             (0, 0, 7, 1), (0, 0, 7, 0x7FFF))):
    add(Scenario(name="g.run_ram_routine.%d.%x" % (i, mode & 0xFFFF), function=0x030B4, args=(mode,), ret_bits=0, ram=RAMG, dev={0xFFFFFFFFBFBD8020: bit15 << 15 | low},
                 stubs={0x0355C: Stub([0x80100000, 0x80200000], 1), 0x028C4: Stub(BUF, 2), 0x42710: Stub(fill_word(num), 2, view=lambda m, a: (a[0], "frame")), 0x03578: Stub(0, 3),
                        0x02D60: Stub(0, 0), 0x42CE0: Stub(PTR, 1), 0x3DD10: Stub(0, 3), 0x0E14C: Stub(0, 4), 0x02FF4: Stub(0, 3), 0x02E80: Stub(0, 0), 0x02F0C: Stub(0, 3)},
                 init=[(0xFFFFFFFFA8740008, be(0xAAAA)), (0xFFFFFFFFA8740004, be(0xBBBB))], out=[(0xFFFFFFFFA8740004, 8)],
                 note="two allocations; a set busy bit or a zero parse ends it; the mode picks the text and word the copied routine is called with, mode 2 first calling the timer routine"))

# 0x01ff4: early board bring-up
SB = 0xFFFFFFFFBFBD9000                           # the status block the board class picks: 0x880 higher for a nonzero class


def bring_up(i, polls, cls, afcc, r4830, v3e400, text, m2230=True):
    base = SB + (0x880 if cls else 0)
    add(Scenario(name="g.board_init.%d" % i, function=0x01FF4, ret_bits=0, ram=RAMG, dev={base + 0xB: polls, 0xFFFFFFFFBFBD9850: 0, 0xFFFFFFFFBFBD9870: 0},
                 stubs={0x0B028: Stub(cls, 0), 0x0AFCC: Stub(afcc, 0), 0x04830: Stub(r4830, 0), 0x3E400: Stub(BUF if v3e400 else 0, 1), 0x0E2C4: Stub(0, 0), 0x02830: Stub(0, 0), 0x02230: Stub(0, 1), 0x3E250: Stub(0, 1)},
                 init=[(BUF, text + b"\0"), (0xFFFFFFFFA8740DA8, be(0xAAAA)), (0xFFFFFFFFA8740DAC, be(0xBBBB))], out=[(0xFFFFFFFFA8740DA8, 8)],
                 note="the strap block's status bit is waited on with a write each pass; the status and strap words are set; a strap of 2 or more writes three more words; the end either prints and stops or maybe runs one more routine"))


for i, args in enumerate(((0, 0, 0, 0, False, b""), (0, 1, 1, 0, True, b"M"), (1, 0, 2, 0, True, b"M1"), (1, 1, 3, 0, True, b"x"), (0, 0, 1, 1, False, b""), (1, 0, 0, 1, True, b"M"),
                          (0, 1, 7, 0, True, b"Mx"), (1, 1, 2, 1, True, b""), (0, 0, 0, 0, True, b"m"))):
    cls, polls_n, afcc, r4830, p3e400, text = args
    bring_up(i, [2] * polls_n + [0], cls, afcc, r4830, p3e400, text)
bring_up(9, [1, 0], 0, 0, 0, False, b"")
bring_up(10, [3, 1, 0], 1, 1, 0, False, b"")

# 0x0f2ac: the variables loaded by type
TXT = BUF + 0x1000


def nvram_text(m, a):
    return TXT + 0x100 * (a[1] - 0x20)


for i, (typ, text, r12de0, r43764, r132d0, second) in enumerate((
        (185, b"1", 0, 0, 0, None), (185, b"0", 0, 0, 0, None), (185, b"x", 0, 0, 0, None), (185, b"1", 0, 1, 0, None),
        (197, b"x", 1, 0, 0, None), (197, b"x", 0, 0, 0, None), (214, b"x", 1, 0, 0, None), (214, b"x", 0, 0, 0, 250),
        (232, b"0", 0, 0, 0, None), (232, b"5", 0, 1, 0, None), (232, b"9", 0, 0, 0, None), (232, b"a", 0, 0, 0, None), (232, b"/", 0, 0, 0, None), (232, b":", 0, 0, 0, None),
        (178, b"Y", 0, 0, 0, None), (178, b"n", 0, 0, 0, None), (178, b"y", 0, 1, 0, 250), (250, b"q", 0, 0, 0, None), (250, b"q", 0, 1, 0, 181),
        (181, b"1.2.3.4", 0, 0, 0, None), (181, b"x", 0, 1, 0, 178), (238, b"A", 0, 0, 0, None), (238, b"\x7f", 0, 0, 0, 238), (238, b"\x01", 0, 1, 0, None),
        (2, b"x", 0, 0, 1, None), (2, b"x", 0, 0, 0, None), (2, b"x", 0, 1, 1, 250), (2, b"x", 0, 1, 0, 185),
        (0x11, b"x", 0, 0, 0, None), (0x11, b"x", 0, 1, 0, 250), (0x11, b"", 0, 0, 0, 250), (0x11, b"", 0, 0, 0, 197))):
    ents = [(b"var0", 0x100, typ, 0x20)] + ([(b"var1", 0x101, second, 0x21)] if second else [])
    add(Scenario(name="g.load_variables_by_type.%d.%d" % (typ, i), function=0x0F2AC, ret_bits=0, ram=RAMG, patch=vtable(ents),
                 stubs={0x028C4: Stub(nvram_text, 2), 0x02904: Stub(0, 3), 0x12DE0: Stub(r12de0, 1), 0x43764: Stub(r43764, 3), 0x0F7B0: Stub(BUF + 0x80, 1), 0x3DD10: Stub(frame_word(0x31323334), 3, view=frame_view),
                        0x44724: Stub(BUF + 0xC0, 1), 0x3CE24: Stub(0, 3, view=frame_view), 0x132D0: Stub(r132d0, 1), 0x029E4: Stub(0, 2)},
                 init=[(TXT + 0x100 * k, text + b"\0") for k in range(2)], out=[(BUF, 8)],
                 note="each entry's NVRAM text is turned into the environment record by its type code; an empty text is skipped, a nonzero result of the default store ends the walk"))
add(Scenario(name="g.load_variables_by_type.empty", function=0x0F2AC, ret_bits=0, ram=RAMG, patch=[(VT2 + 40, be(0))], stubs={0x029E4: Stub(0, 2)}, note="an empty table goes straight to the end"))

# 0x1756c: probe a memory bank
BANKB = 0xFFFFFFFFA0400000                          # a base address outside every RAM window: its words are device reads and writes


def bank_scn(name, bank, f556, f1960, afe4, strap, w1a14, r30fc0, poll, readback, budget=300000, db0=0x55AA0000):
    add(Scenario(name="g.probe_bank.%s" % name, function=0x1756C, args=(BANKB, bank), ret_bits=R32, ram=RAMG, patch=[patch_word(0x556D0, f556)],
                 dev={PBUS_REG: strap, BANKB + 0x1338: poll, BANKB + 0x100: readback}, budget=budget,
                 stubs={0x3CEB8: Stub(0, 3), 0x0AFE4: Stub(afe4, 0), 0x30FC0: Stub(r30fc0, 2)},
                 init=[(0xFFFFFFFFA8741960, be(f1960)), (0xFFFFFFFFA8741A14, be(w1a14)), (0xFFFFFFFFA8740DB0, be(db0))], out=[(0xFFFFFFFFA8740DB0, 4), (0xFFFFFFFFA8741A14, 4)],
                 note="the bank's enable bits are set or cleared by a status bit, the base is probed, a word is stored and a poll bit waited on; the word at +0x100 must read back 0x043b2800"))


GOODRB = 0x043B2800
for i, (bank, f556, f1960, afe4, strap, w1a14, r30, poll, rb) in enumerate((
        (0, 0, 0, [0], 0, 0, 0, [0], GOODRB), (0, 0, 1, [0], 0, 2, 0, [8, 8, 0], GOODRB), (1, 0, 1, [0, 0, 0], 0x00, 0, 0, [0], GOODRB), (1, 0, 0, [0, 0, 0], 0x1E, 2, 0, [0], GOODRB),
        (1, 1, 1, [0, 0, 0], 0x08, 0, 0, [0], GOODRB), (2, 0, 1, [0, 1, 1], 0x06, 2, 0, [0], GOODRB), (2, 0, 1, [1, 1, 1], 0x02, 0, 0, [0], GOODRB), (3, 0, 0, [1, 1, 0], 0x10, 2, 0, [0], GOODRB),
        (1, 0, 1, [0, 0, 1], 0x0A, 0, 0, [8, 0], GOODRB), (1, 0, 1, [0, 0, 0], 0x0C, 2, 1, [0], GOODRB), (0, 0, 1, [0], 0, 0, 1, [0], GOODRB), (0, 1, 1, [0], 0, 0, 0, [0], GOODRB ^ 1),
        (0, 0, 1, [0], 0, 2, 0, [0], GOODRB ^ 0x100), (0, 0, 0, [0], 0, 2, 0, [0], 0), (2, 0, 1, [1, 1, 1], 0x04, 2, 0, [0], GOODRB), (31, 0, 1, [0, 0, 0], 0, 0, 0, [0], GOODRB),
        (5, 0, 1, [0, 0, 0], 0x1F, 2, 0, [0], GOODRB))):
    bank_scn("%d.%d" % (bank, i), bank, f556, f1960, afe4, strap, w1a14, r30, poll, rb)
bank_scn("all_ones", 1, 0, 1, [1, 1, 1], 0x00, 0xFFFFFFFF, 0, [0], GOODRB, db0=0xFFFFFFFF)
bank_scn("all_ones_set", 2, 0, 1, [1, 1, 0], 0x00, 0xFFFFFFFF, 0, [0], GOODRB, db0=0xFFFFFFFF)
bank_scn("clear_bit0", 2, 0, 1, [1, 0, 1], 0x00, 1, 0, [0], GOODRB, db0=0xFFFFFFFF)
bank_scn("poll_bit0", 1, 0, 1, [1, 0, 0], 0x00, 2, 0, [1], GOODRB)
bank_scn("timeout", 1, 0, 1, [0, 0, 0], 0, 2, 0, [8], GOODRB, budget=1500000)
bank_scn("timeout_quiet", 0, 1, 0, [0], 0, 0, 0, [8], GOODRB, budget=1500000)
