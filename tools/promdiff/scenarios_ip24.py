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


# ---- package h: the reset path, the memory set-up and test, the self tests, the serial channel, the exception handler and the formatted print

import os

SEED_POOL = int(os.environ.get("IP24_SEED_POOL", "0"))        # a number replaces every group's seeds with 0..n-1, to search for new ones
M64 = (1 << 64) - 1
ARGPOOL = (0, 1, 2, 3, 4, 7, 8, 0x10, 0x20, 0x80, 0xFF, 0x100, 0xFFFF, 0xFFFFFFFF, 0xFFFFFFFFFFFFFFFF)


def sx(v):
    return v | 0xFFFFFFFF00000000 if v & 0x80000000 else v


def mix(seed, addr, width):
    x = (seed * 0x9E3779B97F4A7C15 + addr * 0xBF58476D1CE4E5B9 + 0x1234567) & M64
    x ^= x >> 31
    x = (x * 0x94D049BB133111EB) & M64
    x ^= x >> 29
    return x & ((1 << (8 * width)) - 1)


def drawn(rng, off, pick=None):
    """A callee's results, drawn from the seed: v0 from `pick` or the usual small values, v1 always drawn, one pair per call (the last repeated)."""
    v0 = [rng.choice(pick) if pick else sx(rng.choice((0, 1, 0xFFFFFFFF, 2, 3, 5, rng.randrange(64), rng.getrandbits(32)))) for _ in range(6)]
    v1 = [sx(rng.choice((0, 1, 0xFFFFFFFF, 0xF000, rng.getrandbits(16), rng.getrandbits(32)))) for _ in range(6)]

    def ret(m, a):
        n = m.state[off] = m.state.get(off, 0) + 1
        m.w(3, v1[min(n - 1, 5)])
        return v0[min(n - 1, 5)]
    return ret


def seeded(name, function, seeds, args=None, callees=(), stops=(), cp0=(), regs=None, ram=None, init=None, devmap=None, picks=None,
           nargs=None, budget=300000, entry=0, patch=None, out=None, ret_bits=R32, reach=(), cp0_keep=(), real=(), stubs=None):
    """One scenario per seed: arguments, callee results, CP0 reads, device reads and unwritten RAM all come from the seed, so a scenario
    reproduces from its name. `callees` are the flash offsets whose results are drawn (`picks` limits some to given values, `nargs`
    says how many argument registers each logs), `stops` end the run where it jumps out, and `init`, `regs`, `devmap`, `cp0` and `patch` may be functions of the rng."""
    for seed in (range(SEED_POOL) if SEED_POOL else seeds):
        rng = random.Random(seed * 7919 + function)
        a = args(rng) if args else tuple(rng.choice(ARGPOOL) for _ in range(4))
        table = {off: Stub(drawn(rng, off, (picks or {}).get(off)), (nargs or {}).get(off, 4)) for off in callees}
        table.update({off: Stub(0, 4, stop=True) for off in stops})
        table.update(stubs(rng) if callable(stubs) else stubs or {})
        table = {off: st for off, st in table.items() if off not in real}

        def dev(m, ea, w, seed=seed):
            k = m.state[ea] = m.state.get(ea, 0) + 1
            return mix(seed, ea + k * 0x1000003, w)
        add(Scenario(name="%s.s%d" % (name, seed), function=function, args=a, ram=ram or RAMG, fill=seed | 1 << 40, init=init(rng) if callable(init) else (init or []),
                     dev=devmap(rng) if devmap else {}, dev_default=dev, stubs=table, real=real, patch=patch(rng) if callable(patch) else (patch or []),
                     cp0={k: [sx(rng.getrandbits(32)) for _ in range(4)] for k in cp0} if not callable(cp0) else cp0(rng),
                     regs=(regs(rng) if callable(regs) else regs) or {}, out=out or [], ret_bits=ret_bits, budget=budget, entry=entry, reach=reach, cp0_keep=cp0_keep,
                     note="seeded: inputs drawn from the seed"))


# 0x00000: the reset-vector table, one scenario per slot; each slot is a jump and its delay slot
VECTOR_TARGET = {0x000: 0x003C0, 0x200: 0x00F20, 0x280: 0x00F28, 0x300: 0x00F18, 0x380: 0x00E40}
for slot in range(0, 0x3C0, 8):
    tgt = VECTOR_TARGET.get(slot, 0x007C4)
    add(Scenario(name="h.reset_vectors.%03x" % slot, function=0x00000, entry=slot, ret_bits=0, reach=(("CALL", "fn_%05x" % tgt),),
                 note="the slot jumps to the reset routine, one of three vector handlers or the common one"))

# 0x3c620: one character through the console line buffers
RECS = 0xFFFFFFFFA8747510                          # the console line records, 128 bytes each (the table's first word points here)


def console_init(rng):
    out = [(0xFFFFFFFFA8746D20, be(rng.choice((0, 0, 1))))]
    for i in range(2):
        out.append((RECS + 128 * i, be(BUF + 0x1000 * (i + 1)) + be(rng.choice((0, 5, 100, 4000))) + be(rng.choice((0, 8, 100, 4000)))))
        out.append((RECS + 128 * i + 16, be(rng.choice((0, 1, 7, 8, 9, 15, 16, 0xFFFFFFFF)))))
    return out


seeded("h.console_buffer_putc", 0x3C620, (1, 3, 4, 28, 237, 238), args=lambda r: (r.choice((0, 9, 10, 13, 0x20, 0x41, 0x7F, 0x80, 0xFF, 7)),),
       callees=(0x0BCF8, 0x3C144, 0x3C2D0), picks={0x0BCF8: (0, 1)}, nargs={0x0BCF8: 0, 0x3C144: 1, 0x3C2D0: 0}, init=console_init,
       patch=lambda r: [patch_word(0x556D0, r.choice((0, 1, 1)))], out=[(RECS, 256), (BUF + 0x1000, 0x100), (BUF + 0x2000, 0x100)], budget=100000)

# 0x20440: set up one serial channel (a table of 1052-byte records at 0xa87421e0 names the chip's register address, a reset flag and the baud setting)
SERREC = 0xFFFFFFFFA87421E0


def serial_init(rng):
    out = []
    for i in range(2):
        r = SERREC + 1052 * i
        out += [(r, be(rng.choice((0, 9600, 38400, 0x1000)))), (r + 1040, be(rng.choice((0xBFBD9830, 0xBFBD9838, 0xBFBD9831, 0xBFBD9800, 0xBFBD983B, 0xBFBD9000, 0x4, 0)))), (r + 1048, be(rng.choice((0, 1))))]
    return out


seeded("h.serial_channel_init", 0x20440, (0, 3, 1, 2, 5, 8), args=lambda r: (r.choice((0, 1)),), callees=(0x10AB8, 0x1FF90, 0x34CF0), picks={0x1FF90: (0, 1, 0x1A, 0x1234, 0xFFFFFFFF, 0x30D)},
       nargs={0x10AB8: 1, 0x1FF90: 1, 0x34CF0: 1}, init=serial_init, ret_bits=0, out=[(SERREC, 2104)], budget=600000)

# 0x003c0: the reset routine, from the reset vector and from the four entry points the later code jumps to
RESET_CALLS = (0x0A810, 0x00A3C, 0x00BD0, 0x00DCC, 0x00D58, 0x039E0, 0x03DE0, 0x03EB0, 0x01070, 0x009D4, 0x00828, 0x030B4, 0x032A4)
RESET_STOPS = (0x2000, 0x06B8, 0x0E80)                # the jumps into the middle of board_init, the exception set-up and the next stage
for ent in (0, 0x5EC, 0x5F4, 0x614, 0x61C):
    seeded("h.reset_routine.%x" % ent, 0x003C0, ((0, 1, 2, 3, 4, 5, 23) if ent == 0 else (0, 1)), callees=RESET_CALLS, stops=RESET_STOPS, entry=ent, ret_bits=0,
           cp0=((16, 0), (12, 0), (13, 0)), cp0_keep=((16, 0),), budget=100000, nargs={c: 1 for c in RESET_CALLS})

# 0x01070: size, place and test the four memory banks (the loop count, shifts and sizes the earlier set-up left in f0 and f3 to f6)
CFGMEM = (0xFFFFFFFF88000000, 0xFFFFFFFF88400000)
MEM_CALLS = (0x01B08, 0x01A00, 0x01984, 0x01640, 0x01860, 0x04350, 0x014F0, 0x018A8, 0x03C10, 0x015E8, 0x03BD0, 0x046F0)


def mem_regs(r):
    return {"f0": r.choice((0, 4, 5, 6, 8)), "f3": r.choice((22, 24, 23)), "f4": r.getrandbits(32), "f5": r.choice((0, 0x100, 0x200, 0x80)), "f6": r.choice((0, 0x1000, 0x2000, 0x4000, 0x30)),
            "hi": r.choice((0, 0xF000, 0x1234))}


seeded("h.configure_memory", 0x01070, (13, 0, 2, 6, 7, 8, 12), callees=MEM_CALLS, picks={0x01640: (0, 1, 0x1000, 0x2000, 0x400000, 0x10000000), 0x04350: (0, 0x1000, 0x20000000, 0x88000000), 0x018A8: (0, 0, 1, 0x20)},
       nargs={0x01B08: 0, 0x01A00: 0, 0x01984: 2, 0x01640: 1, 0x01860: 2, 0x04350: 2, 0x014F0: 3, 0x018A8: 0, 0x03C10: 1, 0x015E8: 0, 0x03BD0: 1, 0x046F0: 2},
       ram=RAMG + [CFGMEM], cp0=((12, 0),), regs=mem_regs, budget=200000)

# 0x04350: the memory test over the first and middle words of a range, run on a device window that can misbehave
TB0 = 0xFFFFFFFFA0400000


class Faulty:
    """Words at a window of device addresses: `stuck` maps an address to (bits forced to 0, bits forced to 1) on read, `alias` maps an
    address to the one a write to it also reaches, `after` makes a word read back wrong once it has been written that many times."""

    def __init__(self, stuck=None, alias=None, after=None):
        self.stuck, self.alias, self.after = stuck or {}, alias or {}, after or {}

    def read(self, m, ea, w):
        v = m.state.get(("v", ea), 0)
        z, o = self.stuck.get(ea, (0, 0))
        if m.state.get(("n", ea), 0) >= self.after.get(ea, 1 << 30):
            v ^= 0x1000
        return (v & ~z | o) & 0xFFFFFFFF

    def write(self, m, ea, w, v):
        for a in (ea, self.alias.get(ea)):
            if a is not None:
                m.state[("v", a)] = v
                m.state[("n", a)] = m.state.get(("n", a), 0) + 1


def mem_test(name, mem, size=0x2000, base=TB0):
    add(Scenario(name="h.memory_test.%s" % name, function=0x04350, args=(base, size), ret_bits=R32, dev_default=mem.read, on_dev_write=mem.write, stubs={0x03CD4: Stub(0, 3)},
                 budget=400000, note="the first and middle words of the range are written with zero then ones and checked for stuck bits and coupling, then a walking one is run through each word"))


mem_test("good", Faulty())
S1, S2 = TB0, TB0 + 0x1000
LOCS = [S1 + 4 * i for i in range(4)] + [S2 + 4 * i for i in range(4)]
for i, a in enumerate(LOCS):
    mem_test("stuck_high.%d" % i, Faulty(stuck={a: (0, 1)}))
    mem_test("stuck_low.%d" % i, Faulty(stuck={a: (0xFFFFFFFF, 0)}))
    mem_test("stuck_bit31.%d" % i, Faulty(stuck={a: (0x80000000, 0)}))
    mem_test("stuck_bit5.%d" % i, Faulty(stuck={a: (0, 0x20)}))
    mem_test("wear.%d" % i, Faulty(after={a: 3}))
    mem_test("wear_late.%d" % i, Faulty(after={a: 40}))
for i, a in enumerate(LOCS):
    for j, b in enumerate(LOCS):
        if i != j and (i + j) % 3 == 0:
            mem_test("alias.%d.%d" % (i, j), Faulty(alias={a: b}))
mem_test("small", Faulty(), size=0x20)
mem_test("odd_base", Faulty(), size=0x40, base=TB0 + 0x100)

# 0x04830: the power-on self tests, each a callee whose result sets a bit of the failure mask that the report then prints
TESTS = (0x3E400, 0x0ADF4, 0x2CE8C, 0x040B0, 0x030B4, 0x032A4, 0x04DF0, 0x06660, 0x06B50, 0x08120, 0x1BEEC, 0x08230, 0x082D4, 0x08378, 0x3CAC0, 0x0AFE4, 0x2CF50, 0x04798, 0x04760, 0x0477C, 0x04818)


def test_text(r):
    return [(BUF + 0x10 * i, c + b"\0") for i, c in enumerate((b"v", b"d", b"x", b"d"))]


seeded("h.power_on_tests", 0x04830, (96, 35, 17, 94, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25), callees=TESTS, picks={0x3E400: (0, BUF, BUF + 0x10, BUF + 0x20, BUF + 0x30), 0x040B0: (0, 2, 3, 1), 0x08120: (0, 1, 0xFF, 0x100, 0xFFFF, 0x1000000, 0x1234567, 0xFF00, 0x10001),
       0x04DF0: (0, 1), 0x06660: (0, 1), 0x06B50: (0, 1), 0x1BEEC: (0, 1), 0x08230: (0, 1), 0x082D4: (0, 1), 0x08378: (0, 1), 0x0AFE4: (0, 1)},
       nargs={c: 2 for c in TESTS}, init=test_text, ret_bits=R32, budget=200000)
for i, txt in enumerate((0, BUF, BUF + 0x10, BUF + 0x20)):
    add(Scenario(name="h.power_on_tests.all_pass.%d" % i, function=0x04830, ret_bits=R32, ram=RAMG, init=test_text(None), stubs={**{c: Stub(0, 2) for c in TESTS}, 0x3E400: Stub(txt, 2)},
                 note="every test passes: the mask stays zero, nothing is printed and the strap routine is called with 1"))

# 0x30590: the general exception handler: the vector entry, the entries for the other exception types and the return path
H_SAVE = 0xFFFFFFFFA8740E48                          # the handler's save words (k0 points here)
H_EXC = (0xFFFFFFFF80001000, 0xFFFFFFFF80001100)
STUBP = 0xFFFFFFFF9FC0E14C                           # an address every pointer the handler jumps through may hold: a stubbed routine


def handler_init(r, restore=False):
    return [(H_SAVE + 60, be(STUBP)), (H_SAVE + 36, be(r.choice((0, 0, 1)))), (H_SAVE + 72, be(r.choice((0xA8741048, BUF + 0x400) if restore else (0, 0, 0xA8741048, BUF + 0x400)))), (0xFFFFFFFFA8741048 + 304, bytes(8)), (BUF + 0x400 + 304, bytes(8)), (0xFFFFFFFFA8741048 + 124, be(0xBFC7FFF0)), (BUF + 0x400 + 124, be(0xBFC7FFF0)),
            (0xFFFFFFFFA87C7B0C, be(r.choice((0, STUBP)))), (0xFFFFFFFF80001010, be(BUF + 0x200)), (BUF + 0x204, be(r.choice((0, STUBP)))), (BUF + 0x300, be(0x0001000D)),
            (0xFFFFFFFF80001014, be(STUBP)), (0xFFFFFFFF80001018, be(STUBP))]


def handler_dev(r):
    """The strap and status words the entry reads: which register block, whether the serial interrupt is pending, and the handshake word the exit polls (it ends on 0xf0)."""
    return {0xFFFFFFFFBFBD9858: r.choice((0x21, 0x20, 0x01, 0)), 0xFFFFFFFFBFBD988B: r.choice((2, 0)), 0xFFFFFFFFBFBD900B: r.choice((2, 0)),
            0xFFFFFFFFBFBD9850: r.choice(([0xF0], [0x02, 0xF0], [0x00, 0x00, 0xF0]))}


def handler_cp0(r):
    return {(13, 0): [sx(r.choice((0x24, 0x08, 0x20, 0x0C, 0x30, 0x24, 0x65 << 2)) | (r.choice((0, 0x80000000)))) for _ in range(2)], (15, 0): [r.choice((0x2000, 0x2100, 0x2300, 0x0400, 0x0900, 0x2200)) for _ in range(3)],
            (12, 0): [sx(r.getrandbits(32) & ~0x20000000 | r.choice((0, 0x20000000))) for _ in range(3)], (14, 0): [sx(r.choice((r.getrandbits(32), BUF + 0x300, BUF + 0x2FC))) for _ in range(2)]}


HANDLER_SEEDS = {0x30590: (39, 33, 19, 9, 13), 0x30BAC: (0, 1), 0x30BDC: (4, 38, 1), 0x30E38: (0, 1), 0x30E64: (0, 1), 0x30EE8: (1, 0, 2)}
# the entries (the main vector, three for other exception types, the serial interrupt label, the return path) and, after a call through k0, the `eret` that follows it
for ent, back in ((0x30590, 0), (0x3068C, 0), (0x306B8, 0), (0x306E4, 0), (0x30E38, 0x30E5C), (0x30E64, 0x30E88), (0x30E90, 0x30EAC), (0x30EB4, 0x30EDC), (0x30EE8, 0), (0x30BAC, 0), (0x30BDC, 0)):
    seeded("h.exception_handler.%x" % ent, 0x30590, HANDLER_SEEDS.get(ent, (39, 0, 33, 5)), callees=(0x0BC4C, 0x39680), entry=ent, init=lambda r, e=ent: handler_init(r, e == 0x30BDC), cp0=handler_cp0, devmap=handler_dev, ram=RAMG + [H_EXC],
           regs={"k1": 0xFFFFFFFFBFC7FFF0, **({"ra": 0xFFFFFFFFBFC00000 + back} if back else {})}, nargs={0x0BC4C: 0, 0x39680: 0}, budget=100000, cp0_keep=((12, 0), (13, 0)))

# 0x3d044: the formatted print: a character-output routine, a format string and a pointer to the arguments
PUTC = 0xFFFFFFFF9FC3CDA8
FMTS = (b"%d", b"%5d", b"%-5d|", b"%05d", b"%x", b"%#x", b"%#o", b"%o", b"%u", b"%c", b"%s", b"%10s", b"%-10s|", b"%.3s", b"%*d", b"%.*s", b"%ld", b"%lld", b"%lx", b"%llx", b"%Ix",
        b"%%", b"%b", b"%R", b"%r", b"%lR", b"%R", b"%r", b"%R", b"%r", b"%Ix", b"%Id", b"abc", b"%q", b"%L", b"%X", b"%#X", b"%08lx", b"%-*s|", b"%5c", b"%.0d", b"%s=%d", b"%c%c%c", b"%#08x", b"%5.2s", b"%3b")
FAUX = BUF + 0x2000                                    # a descriptor table, a name and a value table for the %b and %R forms


def format_init(rng):
    fmt = b"".join(rng.choice(FMTS) for _ in range(rng.choice((1, 1, 2, 3))))
    words = [rng.choice((0, 1, 5, 0xFFFFFFFF, 0x80000000, 0x1234, 0xA5, 0x41, 8, 12, rng.getrandbits(32), rng.getrandbits(8))) for _ in range(12)]
    words = [w if rng.random() < 0.7 else rng.choice((BUF + 0x1000, BUF + 0x1100, FAUX, FAUX + 0x100, 0)) for w in words]
    def rec(mask):
        return b"".join(be(x) for x in (mask, rng.choice((0, 4, 0xFFFFFFFE, 0xFFFFFFFC)), FAUX + 0x80, rng.choice((0, FAUX + 0x40)), rng.choice((0, FAUX + 0x100))))
    desc = rec(rng.choice((0xF0, 0xFF00, 0x7, 0x3, 0xF))) + rec(rng.choice((0, 0x3, 0xF0, 0xF, 0xFF00))) + bytes(20)
    table = b"".join(be(x) for x in (0, FAUX + 0x80, 1, FAUX + 0x84, 2, FAUX + 0x80, 3, FAUX + 0x84, 0x10, FAUX + 0x80, 0, 0))
    return [(BUF + 0x100, fmt + b"\0"), (BUF + 0x800, b"".join(be(w) for w in words)), (BUF + 0x1000, b"hello\0"), (BUF + 0x1100, b"\0"), (FAUX, desc), (FAUX + 0x40, b"%x\0"),
            (FAUX + 0x80, b"field\0name\0"), (FAUX + 0x100, table)]


seeded("h.format", 0x3D044, (45, 33, 98, 115, 121, 26, 9, 27, 17, 11, 18, 53, 38, 1, 2, 3, 4, 5, 6, 7, 10, 12, 13, 14, 16, 19, 20, 21, 22, 24, 29, 31, 32, 34, 35, 36, 37, 39, 40, 42, 43, 44, 46, 47, 48), args=lambda r: (PUTC, BUF + 0x100, BUF + 0x800, 0), callees=(0x3D8F4, 0x3D7E8, 0x3D978, 0x3CA58, 0x31A1C, 0x31A3C), init=format_init,
       nargs={0x3D8F4: 3, 0x3D7E8: 4, 0x3D978: 4, 0x3CA58: 2, 0x31A1C: 2, 0x31A3C: 2, 0x3CDA8: 1}, budget=200000, ret_bits=R32,
       patch=lambda r: [patch_word(0x7EC54, r.choice((0, 0, 0xA8747800))), patch_word(0x7EC50, r.choice((0, 0, 1)))])

# 0x0bc4c is called at 0x30610 when bit 1 of the status byte is set and the strap word's bit 0 is: that routine does not come back in SGI's code, so the run stops at the call
for base_bit, strap in ((0x20, 0x21), (0, 0x01)):
    seeded("h.exception_handler.30590.call_%02x" % base_bit, 0x30590, (0, 1), stops=(0x0BC4C,), cp0=handler_cp0, init=handler_init, ram=RAMG + [H_EXC], budget=100000, regs={"k1": 0xFFFFFFFFBFC7FFF0},
           devmap=lambda r, s=strap: {0xFFFFFFFFBFBD9858: s, 0xFFFFFFFFBFBD988B: 2, 0xFFFFFFFFBFBD900B: 2}, cp0_keep=((12, 0), (13, 0)), reach=(("CALL", "fn_0bc4c"),))


# ---- package i: the first small routines of the second slice

RAMI = [(0xFFFFFFFFA8740000, 0xFFFFFFFFA8748000), (BUF, BUF + 0x10000)]
POOL = (0, 1, 0xFFFFFFFF, 0x80000000, 0x7FFFFFFF, 0x1234, 0xA5A5A5A5)


def sp_slot(v, n):
    return [("W", STACK_TOP - 0x1000 + 4 * i, 4, v[i] & 0xFFFFFFFF) for i in range(n)]


# leaf routines that return a constant or nothing
add(Scenario(name="i.return_08000000", function=0x0BDE4, ret_bits=R32, note="returns 0x08000000"))
add(Scenario(name="i.return_one", function=0x31920, ret_bits=R32, note="returns 1"))
add(Scenario(name="i.address_ca8c", function=0x0BE04, ret_bits=R32, note="the address 0x9fc4ca8c"))
add(Scenario(name="i.nothing_b", function=0x0D348, ret_bits=0, note="returns with no effect"))

# word moves through a pointer
for i, v in enumerate(POOL):
    add(Scenario(name="i.set_field_48.%d" % i, function=0x2C15C, args=(BUF, sx(v)), ret_bits=R32, ram=RAMI, init=[(BUF + 48, be(0xDEADBEEF))], out=[(BUF + 44, 12)],
                 note="the second argument goes to +48 and 0 comes back; the words either side stay"))
    add(Scenario(name="i.get_field_40.%d" % i, function=0x2C1F8, args=(BUF,), ret_bits=R32, ram=RAMI, init=[(BUF + 40, be(v))], note="the word at +40"))
    add(Scenario(name="i.get_field_36.%d" % i, function=0x2C228, args=(BUF,), ret_bits=R32, ram=RAMI, init=[(BUF + 36, be(v))], note="the word at +36"))
    add(Scenario(name="i.init_pair.%d" % i, function=0x44A38, args=(sx(v), BUF + 0x40), ret_bits=0, ram=RAMI, init=[(BUF + 0x40, be(0xFFFFFFFF) * 3)], out=[(BUF + 0x3C, 16)],
                 note="word 0 is cleared and word 1 takes the first argument"))
    add(Scenario(name="i.set_pair_7380.%d" % i, function=0x3E6B0, args=(sx(v),), ret_bits=0, ram=RAMI, init=[(0xFFFFFFFFA8747380, be(0x55555555) * 3)], out=[(0xFFFFFFFFA8747380, 12)],
                 note="the argument goes to 0xa8747384 and 0xa8747380 is cleared"))
    add(Scenario(name="i.byte_bit7.%d" % i, function=0x1F230, args=(BUF,), ret_bits=R32, ram=RAMI, init=[(BUF + 328, be(BUF + 0x100 + (i & 3))), (BUF + 0x100, bytes([v & 0xFF, 0x80, 0x7F, 0xFF]))],
                 note="bit 7 of the byte the word at +328 points to"))
    add(Scenario(name="i.pack_fields.%d" % i, function=0x22000, args=(BUF,), ret_bits=R32, ram=RAMI, init=[(BUF + 4, be(v)), (BUF + 8, be(v ^ 0x1234)), (BUF + 36, be(v >> 3))],
                 note="word 8, the low four bits of word 4 shifted by 5 and word 36 shifted by 9, or-ed"))
add(Scenario(name="i.clear_alarm_flag", function=0x336A0, ret_bits=0, ram=RAMI, init=[(0xFFFFFFFFA8746514, be(0xFFFFFFFF))], out=[(0xFFFFFFFFA8746514, 4)], note="the flag word is cleared"))
add(Scenario(name="i.clear_words_6530", function=0x33AC0, ret_bits=0, ram=RAMI, init=[(0xFFFFFFFFA874652C, be(0xFFFFFFFF) * 6)], out=[(0xFFFFFFFFA874652C, 24)],
             note="three words cleared in order, the words either side stay"))
add(Scenario(name="i.clear_words_5de8", function=0x31A64, ret_bits=0, ram=RAMI, init=[(0xFFFFFFFFA8745DE4, be(0xFFFFFFFF) * 8)], out=[(0xFFFFFFFFA8745DE4, 32)],
             note="four words cleared in the order the routine does it"))
for a, b in ((1, 2), (2, 1), (5, 5), (-1, 0), (0, -1), (0x7FFFFFFF, -0x80000000), (-0x80000000, 0x7FFFFFFF), (-7, -3)):
    add(Scenario(name="i.min_signed.%x.%x" % (a & 0xFFFFFFFF, b & 0xFFFFFFFF), function=0x3DC80, args=(sx(a & 0xFFFFFFFF), sx(b & 0xFFFFFFFF)), ret_bits=R32, note="the smaller signed word"))
for p, d in ((0, 0x1111), (BUF, 0x2222), (BUF + 0x100, 0)):
    add(Scenario(name="i.field_44_or_default.%x" % (p & 0xFFFF), function=0x2C204, args=(p,), ret_bits=R32, ram=RAMI,
                 init=[(BUF + 44, be(0xA0A0A0A0)), (BUF + 0x100 + 44, be(0xB0B0B0B0)), (0xFFFFFFFFA8743FE0, be(d))], note="the word at +44, or the default word when the pointer is zero"))
for n in (-5, 0, 1, 2, 3, 4, 5, 8, 9, 100, 0x1000, 0x3FFFFFFF, 0x40000000, 0xFFFFFFFF):
    add(Scenario(name="i.ceil_log2.%x" % n, function=0x0B078, args=(sx(n),), ret_bits=R32, note="the smallest k with 2^k at least n, 0 below 2"))
for text, c in ((b"hello", 0x6C), (b"hello", 0), (b"", 0), (b"", 0x41), (b"abc", 0x7A), (b"abc", 0x141), (b"abc", 0x61), (b"a\x80b", 0x80), (b"a\x80b", 0xFFFFFF80)):
    add(Scenario(name="i.find_byte.%d.%x" % (len(text), c), function=0x44BC4, args=(BUF, c), ret_bits=R32, ram=RAMI, init=[(BUF, text + b"\0")], note="the first match, the NUL included, or 0; the byte is zero-extended"))
for i, idx in enumerate((-1, 0, 5, 19, 20, 100, -0x80000000, 0x7FFFFFFF)):
    add(Scenario(name="i.hook_entry.%d" % i, function=0x0CE6C, args=(sx(idx & 0xFFFFFFFF),), ret_bits=R32, ram=RAMI,
                 init=[(0xFFFFFFFFA8740DD0 + 4 * k, be(0x1000 + k)) for k in range(21)], note="entry idx of the 20-word table, 0 outside it"))

# CP0 and control-register accessors
for i, v in enumerate(words(2, 11)):
    add(Scenario(name="i.read_status.%d" % i, function=0x3E240, ret_bits=R32, cp0={(12, 0): v}, note="Status read"))
    add(Scenario(name="i.read_cause.%d" % i, function=0x3E268, ret_bits=R32, cp0={(13, 0): v}, note="Cause read"))
    add(Scenario(name="i.swap_cause.%d" % i, function=0x3E27C, args=(v,), ret_bits=R32, cp0={(13, 0): v ^ 0x5A5A}, note="Cause read, then written from the argument"))
    add(Scenario(name="i.swap_fcsr.%d" % i, function=0x3E2B0, args=((0, 0x01000000, 0x7C, 3)[i % 4] if i < 4 else 0,), ret_bits=R32,
                 note="the floating-point control register read, then written from the argument (no enabled cause bit, which would trap)"))
    add(Scenario(name="i.set_stack_segment.%d" % i, function=0x04818, args=(v & 0xE0000000,), ret_bits=0, note="sp's segment bits replaced by the argument's"))
add(Scenario(name="i.return_to_cached", function=0x04760, ret_bits=0, note="ra moved into KSEG0 and returned through"))

# argument slots in the caller's frame
for i, (a, b) in enumerate(((0, 0), (1, 2), (0xFFFFFFFF, 0x80000000), (0x1234, 0xABCD))):
    add(Scenario(name="i.save_arg0_a.%d" % i, function=0x31A00, args=(a,), ret_bits=0, note="a0 stored at 0(sp) in the return's delay slot"))
    add(Scenario(name="i.save_arg0_b.%d" % i, function=0x31A14, args=(a,), ret_bits=0, note="a0 stored at 0(sp) in the return's delay slot"))
    add(Scenario(name="i.save_args01.%d" % i, function=0x31A08, args=(a, b), ret_bits=0, note="a0 and a1 stored at 0(sp) and 4(sp)"))
    add(Scenario(name="i.save_arg0_zero.%d" % i, function=0x42020, args=(a,), ret_bits=R32, note="a0 stored at 0(sp), 0 returned"))
    add(Scenario(name="i.save_args01_zero.%d" % i, function=0x48B30, args=(a, b), ret_bits=R32, note="a0 and a1 stored at 0(sp) and 4(sp), 0 returned"))

# wrappers: one or two calls in SGI's frame, the arguments they pass and what they return
WRAP = ((0x029A4, 0x118DC, 0), (0x38BF0, 0x3BC6C, 0), (0x38D50, 0x43038, 0), (0x3E3C0, 0x33F70, 3), (0x31A3C, 0x48B20, 1), (0x02808, 0x10C14, 3), (0x032A4, 0x03578, 3),
        (0x09A98, 0x063C0, 2), (0x0CB48, 0x3DF58, 2), (0x106D0, 0x0D360, 1), (0x118DC, 0x110B0, 3), (0x33CC0, 0x3DF58, 2), (0x37B04, 0x3DF58, 2), (0x21D10, 0x3DF58, 2),
        (0x21930, 0x21718, 0), (0x3BBF8, 0x0CBC8, 3), (0x28B10, 0x337D0, 3))
for off, callee, n in WRAP:
    seeded("i.wrapper.%05x" % off, off, (0, 1, 2), callees=(callee,), nargs={callee: n}, ram=RAMI, ret_bits=R32,
           args=lambda r: (r.choice(POOL), r.choice(POOL)), out=[(0xFFFFFFFFA8746A90, 8), (0xFFFFFFFFA8742F78, 12), (0xFFFFFFFFA8746A94, 4)])
for off, (c1, c2) in ((0x38C80, (0x3DD10, None)), (0x38D70, (0x2C204, 0x38D98)), (0x4336C, (0x2C204, 0x432F0))):
    seeded("i.wrapper.%05x" % off, off, (0, 1, 2), callees=(c1,) + ((c2,) if c2 else ()), nargs={c1: 1, c2: 1} if c2 else {c1: 0}, ram=RAMI, ret_bits=R32)
seeded("i.call_through_pointer", 0x31A1C, (0, 1, 2, 3), args=lambda r: (r.choice(POOL), STUBP), callees=(0x0E14C,), nargs={0x0E14C: 2}, ram=RAMI, ret_bits=R32)


# 0x3371c: the alarm check, run on every sixteenth idle pass
def alarm_init(rng):
    return [(0xFFFFFFFFA8746514, be(rng.choice((0, 1, 7)))), (0xFFFFFFFFA8746510, be(rng.choice((0, 5, 10, 0xFFFFFFFF))))]


seeded("i.alarm_check", 0x3371C, (0, 1, 2, 3, 4, 5, 6, 7), callees=(0x39FB0, 0x15B2C), picks={0x39FB0: (0, 4, 5, 6, 9, 10, 11, 0xFFFFFFFF)}, nargs={0x39FB0: 0, 0x15B2C: 1},
       init=alarm_init, ram=RAMI + [(0xFFFFFFFFA8746000, 0xFFFFFFFFA8747000)], out=[(0xFFFFFFFFA8746510, 8)], ret_bits=0)


# 0x0ccf4: one pass of the idle poll: count, every sixteenth call the alarm check, the poll hook, then the 20 hook records
def idle_init(rng):
    out = [(0xFFFFFFFFA8740E3C, be(rng.choice((0, 14, 15, 16, 31, 0xFFFFFFFF, rng.getrandbits(32)))))]
    for k in range(20):
        rec = BUF + 0x100 * (k + 1)
        live = rng.random() < 0.6
        out.append((0xFFFFFFFFA8740DD0 + 4 * k, be(rec if live else 0)))
        out += [(rec + 0x2C, be(rng.choice((8, 8, 0, 0xFFFFFFF7, 0x18)))), (rec + 0x30, be(STUBP)), (rec + 0x34, be(rng.getrandbits(32))), (rec, be(0xFFFFFFFF))]
    return out


seeded("i.idle_poll", 0x0CCF4, tuple(range(12)), callees=(0x3371C, 0x0C3C8, 0x0E14C), nargs={0x3371C: 0, 0x0C3C8: 0, 0x0E14C: 4}, init=idle_init, ram=RAMI,
       stubs=lambda r: {0x15B6C: Stub([r.choice((0, 5, 9)), r.choice((0, 7)), 0], 0), 0x15BA4: Stub(0, 1)},
       out=[(BUF + 0x100 * (k + 1), 4) for k in range(20)] + [(0xFFFFFFFFA8740E3C, 4)], ret_bits=0, budget=200000)


# ---- package j: the next small routines of the second slice

A8 = 0xFFFFFFFFA8740000
RAMJ = RAMI + [(0xFFFFFFFFA87C7000, 0xFFFFFFFFA87C8000), (0xFFFFFFFFA0001000, 0xFFFFFFFFA0002000), (0xFFFFFFFFA0080000, 0xFFFFFFFFA0081000)]
HEAD = 0xFFFFFFFFA000100C
R0 = BUF + 0x100


def j(name, off, bits=R32, **kw):
    return add(Scenario(name="j.%s" % name, function=off, ret_bits=bits, ram=kw.pop("ram", RAMJ), **kw))


def word(a, v):
    return (A8 + a, be(v))


def ps(*vals):
    return [(STACK_TOP - 0x1000 + 4 * i, be(v)) for i, v in enumerate(vals)]


# leaves
for i, (ptr, byte) in enumerate(((0, 0), (R0, 3), (R0, 2), (R0, 0x13), (R0, 0xFF), (R0, 0))):
    j("record_state_is_3.%d" % i, 0x3EE0C, init=[word(0x7708, ptr), (R0 + 88, bytes([byte]))], note="1 only when the record's byte at +88 is 3; a null pointer gives 0")
j("halfwords_clear.zero", 0x2478C, args=(R0,), init=[(R0 + 836, bytes(12))], note="all six halfwords zero")
for k in range(6):
    for v in (1, 0x8000):
        j("halfwords_clear.at%d.%x" % (k, v), 0x2478C, args=(R0,), init=[(R0 + 836, bytes(12)), (R0 + 836 + 2 * k, v.to_bytes(2, "big"))], note="a nonzero halfword at each place ends the scan")
for k in (6, 7):
    j("halfwords_clear.past%d" % k, 0x2478C, args=(R0,), init=[(R0 + 836, bytes(12) + b"\x00\x01\x00\x01"[:2] * 4)], note="only the first six halfwords are read: a nonzero seventh does not count")
for i, v in enumerate((0, 1, 2, 3, 4, 6, 8, 0x10, 0x100, 0x00800000, 0x12340000, 0x80000000, 0xFFFFFFFF)):
    j("lowest_bit_plus_one.%d" % i, 0x15BF8, args=(sx(v),), note="1 plus the lowest set bit, 0 for zero")
for i, v in enumerate((0, 1, 5, 20, 0xFFFFFFFF, 0x7FFFFFFF)):
    j("call_10ab8_times_10000.%d" % i, 0x31120, args=(sx(v),), bits=0, stubs={0x10AB8: Stub(0, 1)}, note="the argument times 10000, wrapped to 32 bits")
for i, n in enumerate((-3, -2, -1, 0, 1, 2, 3, 4, 5, 0x7FFFFFFF, -0x80000000)):
    j("controller_half.%d" % i, 0x0AE68, args=(sx(n & 0xFFFFFFFF),), dev={MC + 0xC4: 0xA1B2C3D4, MC + 0xCC: 0x1E2D3C4B}, note="the high half for even n, the low half for odd; the first register below 2")
for i, v in enumerate((0, 0xFF, 0x1234, 0xFFFFFFFF)):
    j("set_default_words.%d" % i, 0x317EC, bits=0, init=[word(0x5DD0, v), word(0x0DCC, 0xAAAAAAAA)], out=[(A8 + 0x0DCC, 4), (A8 + 0x5DD0, 4)], note="the word at 0xa8745dd0 is replaced only when zero")
j("init_slot_table", 0x15A60, bits=0, init=[(A8 + 0x1870, b"\x55" * 0x70)], out=[(A8 + 0x1870, 0x70)], note="19 words, the second one different, the word at 0xa87418cc cleared; the words either side stay")
for n in (0, 1, 2, 5, 8):
    j("swap_words.%d" % n, 0x3E1B8, bits=0, args=(R0, n), init=[(R0, random.Random(5).randbytes(40))], out=[(R0 - 4, 48)], note="n words byte-reversed in place, the words either side stay")
for i, (heads, k) in enumerate(((0, 1), (1, 7), (1, 8), (2, 8), (3, 9), (3, 7), (3, 10), (3, 8))):
    recs = [R0 + 0x100 * (n + 1) for n in range(3)]
    ini = [(HEAD, be(recs[0] if heads else 0))]
    for n in range(3):
        ini += [(recs[n] + 24, be((7, 8, 9)[n])), (recs[n] + 12, be(recs[n + 1] if n + 1 < heads else 0))]
    j("find_record.%d" % i, 0x41FDC, args=(k,), init=ini, note="the first record whose key matches, else 0; the list is the word at 0xa000100c and the +12 links")

# small callers
j("call_337d0_a", 0x2B6B8, bits=0, stubs={0x337D0: Stub(0, 3)}, note="calls 0x337d0(0x9fc2b6f0, 0x9fc50be0, 4)")
j("init_then_call_337d0", 0x294BC, bits=0, stubs={0x29634: Stub(0, 0), 0x337D0: Stub(0, 3)}, note="calls 0x29634 then 0x337d0(0x9fc294f8, 0x9fc502f0, 16)")
for i, r in enumerate((0, 1, 7, 0xFFFFFFFF, 0x80000000, 0x7FFFFFFF)):
    j("call_15bf8_on_18cc.%d" % i, 0x15B6C, init=[word(0x18CC, 0x1234 + i)], stubs={0x15BF8: Stub(sx(r), 1)}, note="the callee's result when above zero, else 0")
for i, got in enumerate((0, 1, 0xFFFFFFFF)):
    j("call_3c960_then_3e6b0.%d" % i, 0x3E6C4, bits=0, stubs={0x3BBF8: Stub(sx(got), 1), 0x3C960: Stub(0, 1), 0x3E6B0: Stub(0, 1)}, note="the message routine runs only when 0x3bbf8(1) is not zero")
for i, v in enumerate((0, 1, 0xFFFFFFFF)):
    j("count_and_call_0c778.%d" % i, 0x0C838, bits=0, init=[word(0x0E38, v)], out=[(A8 + 0x0E38, 4)], stubs={0x2C204: Stub(0x4321, 1), 0x0C778: Stub(0, 1)}, note="the counter word goes up by 1, wrapping")
for i, lo in enumerate((0, 1, 0x1FF, 0xFFFFFFFF)):
    for c, k in enumerate((0, 1, 4, 5, 7)):
        j("half_byte_shifted.%d.%d" % (i, c), 0x0AF00, args=(c,), init=[word(0x0D80, k)], stubs={0x0AE68: Stub(sx(lo), 1)}, note="the low byte of 0x0ae68's result shifted by 22 below 5 and by 24 otherwise")
for i, flag in enumerate((0, 1)):
    for k, v in enumerate((0, 0x80, 0x8, 0xFFFFFFFF, 0x7F)):
        j("read_word_masked.%d.%d" % (i, k), 0x0C500, stubs={0x0AFE4: Stub(flag, 0)}, dev={0xFFFFFFFFBFBD9900: v, 0xFFFFFFFFBFBD984C: v ^ 0x88}, note="bit 7 of the first word or bit 3 of the second, by the routine's result")
j("reset_and_call_10c14", 0x10BD0, bits=0, init=[word(0x16E0, 0x7777)], out=[(A8 + 0x16E0, 4)], stubs={0x0BE84: Stub(0, 0), 0x10C14: Stub(0, 3)}, note="the word is cleared before the first call, and 0x10c14 runs twice")
j("call_462c0_if_set.none", 0x2CF50, bits=0, init=[word(0x4000, 0)], stubs={0x3EE0C: Stub(1, 0), 0x462C0: Stub(0, 1)}, note="no call when the word is zero")
for i, (got, w) in enumerate(((0, 0), (0, 0x1234), (1, 0), (1, 0x1234), (1, 0xFFFFFFFF), (5, 0x42))):
    j("call_462c0_if_set.%d" % i, 0x2CF50, bits=0, init=[word(0x4000, w)], stubs={0x3EE0C: Stub(got, 0), 0x462C0: Stub(0, 1)}, note="0x462c0(word) runs when 0x3ee0c() and the word are both not zero")

# SGI's own instructions: wrappers, spilled arguments and table walks (these run as identical bytes, so a scenario shows its reach)
for i, (p, w) in enumerate(((R0 + 4, 0), (R0 + 4, 0x1234), (R0 + 4, 0xFFFFFFFF))):
    j("call_43038_on_word_before.%d" % i, 0x432BC, bits=0, args=(p,), init=[(R0, be(w))], stubs={0x43038: Stub(0, 1)}, note="0x43038(word) when the word before the argument is not zero")
for i, w in enumerate((0, 0x1234)):
    j("call_432bc_then_38d50.%d" % i, 0x2FE78, bits=0, args=(R0,), init=[(R0 + 44, be(w))], stubs={0x432BC: Stub(0, 1), 0x38D50: Stub(0, 1)}, note="0x432bc(word at +44), then 0x38d50(p)")
for i, (a, b) in enumerate(((0, 0), (R0, 7), (0x1234, 0xFFFFFFFF))):
    j("call_44a38_then_44940.%d" % i, 0x449E8, bits=0, args=(sx(a), sx(b)), stubs={0x44A38: Stub(0, 2), 0x44940: Stub(0, 3)}, init=ps(1, 2, 3, 4), note="0x44a38(a, &local), then 0x44940(&local, b, b)")
j("clear_tlb", 0x01E9C, bits=0, note="the TLB is cleared entry by entry: EntryLo0 and 1, PageMask and EntryHi set once, Index 0 to 47 and a tlbwi each")
for i, (a, b) in enumerate(((0, 0), (0, 1), (0, 2), (1, 0), (0, 0xFFFFFFFF), (0, 0x80000000), (0xFFFFFFFF, 1))):
    j("claim_record_5ac0.%d" % i, 0x30044, args=(sx(a), sx(b), 0x11, 0x22), init=[word(0x5AC0 + off, 0xA5A5A5A5) for off in (-4, 0, 4, 8, 24, 28, 32, 48, 52)],
      out=[(A8 + 0x5AC0 - 4, 64), (STACK_TOP - 0x1000, 16)], note="a record is claimed for a below 2 and a zero; anything else gives -1; c and d go to the caller's slots")
for i, (r, a) in enumerate(((250, 0x1234), (250, 0xFFFFFFFF), (0, 5), (7, 5), (0xFFFFFFFF, 1))):
    j("call_217ac_twice.%d" % i, 0x216D0, bits=0, args=(sx(a),), stubs={0x217AC: Stub([sx(r), 0], 2)}, init=ps(0), note="0x217ac(0, 237), then 0x217ac(0, a & 7) when the first returns 250")
for i, (r, p2) in enumerate(((0, 0), (0x1234, 0), (0xFFFFFFFF, 0))):
    j("call_2c284_or_report.%d" % i, 0x0B0A4, args=(), stubs={0x2C284: Stub(sx(r), 3), 0x0BEE8: Stub(0, 1)}, note="the report routine runs only when 0x2c284 returns 0; its result comes back")
for i, (blk, nxt) in enumerate(((0, 0x1234), (R0 + 0x400, 0x5678), (R0 + 0x400, 0))):
    j("new_record_after_head.%d" % i, 0x41F3C, args=(7,), stubs={0x42CE0: Stub(blk, 1)}, init=[(0xFFFFFFFFA0001000 + 12, be(nxt)), (R0 + 0x400, bytes(64))], out=[(0xFFFFFFFFA0001000, 32), (R0 + 0x400, 32)], note="a block is linked after the head; none gives 0 and no change")
for i, (n, size, blk) in enumerate(((2, 3, R0 + 0x400), (0, 5, R0 + 0x400), (4, 4, 0), (0x10000, 0x10000, R0 + 0x400))):
    j("alloc_cleared_product.%d" % i, 0x431F0, args=(n, size), stubs={0x42CE0: Stub(blk, 1), 0x3DF58: Stub(0, 2)}, note="n times size bytes from 0x42ce0, cleared by 0x3df58 when one came; the block comes back")
for i, (n, blk) in enumerate(((0, R0 + 0x400), (5, R0 + 0x400), (5, 0))):
    j("copy_string_alloc.%d" % i, 0x441F8, args=(R0,), stubs={0x441D0: Stub(n, 1), 0x42CE0: Stub(blk, 1), 0x4419C: Stub(0, 2)}, init=ps(0), note="a block of length plus one from 0x42ce0, filled by 0x4419c; none gives 0")
for i, (flag, old) in enumerate(((0, 0x5A), (1, 0x5A), (1, 0xFF), (1, 0))):
    j("pulse_byte_bit1.%d" % i, 0x0C44C, bits=0, init=[word(0x0DB4, flag), (0xFFFFFFFFA0080061, bytes([old]))], out=[(0xFFFFFFFFA0080060, 4)], stubs={0x10AB8: Stub(0, 1)}, note="bit 1 of the byte at 0xa0080061 set around the delay call and the old byte put back")
for i, (a, f) in enumerate(((0, 0), (1, 1), (0x101, 0), (2, 5), (0xFF, 1))):
    base = R0 + 0x400
    rec = base + 336 * (a & 0xFF)
    j("set_record_bytes.%d" % i, 0x1B784, args=(sx(a), sx(f)), init=[word(0x5AF0, base), (rec + 328, be(R0 + 0x2000)), (rec + 332, be(R0 + 0x2010)), (R0 + 0x2000, b"\xee" * 32)] + ps(0), out=[(R0 + 0x2000, 32)], note="2 and then 8 or 64 are stored through the record's two pointers; the record comes back")
for i, (e, w) in enumerate(((0, 0x1234), (0xFFFFFFFF, 0), (5, 0x42))):
    err = lambda m, a, e=e: (m.model.write(0xFFFFFFFFA8740DC0, be(e)), 0x2222)[1]
    j("run_22a60_with_error.%d" % i, 0x22080, bits=0, args=(R0,), stubs={0x22000: Stub(0x2222, 1), 0x22A60: Stub(err, 3)}, init=[(R0 + 44, be(w)), word(0x0DC0, 0x99)], out=[(R0 + 32, 4), (A8 + 0x0DC0, 4)], note="the error word is cleared, set by the callee and stored at +32")
    j("run_22ba0_with_error.%d" % i, 0x2219C, bits=0, args=(R0,), stubs={0x22000: Stub(0x3333, 1), 0x22BA0: Stub(err, 4)}, init=[(R0 + 12, be(w)), (R0 + 16, be(w ^ 0x55)), word(0x0DC0, 0x99)], out=[(R0 + 32, 4), (A8 + 0x0DC0, 4)], note="the same with the 0x22ba0 call")
for i, vals in enumerate(((1, 2, 3, 4, 5), (0xFFFFFFFF, 0, 0x1234, 0x5678, 0x9ABC))):
    j("call_3ce24_format.%d" % i, 0x38C10, args=tuple(sx(v) for v in vals[:4]), init=ps(*vals), stubs={0x3CE24: Stub(0x77, 4)}, out=[(STACK_TOP - 0x1000, 20)], note="0x3ce24(b, format, a, c, d, e); the second argument comes back")
for i, a in enumerate((0, 1, 0xFFFFFFFF)):
    j("call_3cc38_format.%d" % i, 0x48B40, args=(sx(a), 0x111, 0x222, 0x333), stubs={0x3DBC8: Stub(0, 3), 0x3BB74: Stub(0, 2), 0x3CC38: Stub(0x4444, 2)}, out=[(STACK_TOP - 0x1000, 16)], init=ps(0, 0, 0, 0), note="the setup runs when a is zero; 0x3cc38 runs always and its result comes back")
for i, (q, idx) in enumerate(((0, 0), (R0 + 0x300, 5), (R0 + 0x300, 19), (0, 3), (R0 + 0x300, 0))):
    j("release_record_92.%d" % i, 0x0CE9C, bits=0, args=(R0,), init=[(R0 + 92, be(q)), (R0 + 96, be(idx))] + [word(0x0DD0 + 4 * k, 0x1000 + k) for k in range(20)] + ps(0, 0), out=[(A8 + 0x0DD0, 80)], stubs={0x43038: Stub(0, 1)}, note="the record's +92 block released first when set, the table entry cleared, then the record released")
for i, (head, flags) in enumerate(((0, 0), (R0 + 0x500, 0), (R0 + 0x500, 0xF0))):
    j("tag_head_record.%d" % i, 0x41F88, bits=0, args=(0x0F,), init=[(HEAD, be(head)), (R0 + 0x500 + 28, be(flags)), (R0 + 0x500 + 32, be(0xFFFFFFFF))], out=[(R0 + 0x500, 48)], stubs={0x42020: Stub(0x5555, 1)}, note="the head's flag word gets the argument or-ed in and its +32 word the callee's result")
for i, flags in enumerate(((0,) * 20, (1,) * 20, (0, 1) * 10, (1, 0, 0) * 6 + (0, 1))):
    j("poll_20_hooks.%d" % i, 0x3BC1C, bits=0, stubs={0x0CEF0: Stub(list(flags), 1), 0x1046C: Stub(0, 1)}, note="0x1046c(i) for each i from 0 to 19 whose 0x0cef0 result is zero")
j("make_blocks_904", 0x2254C, stubs={0x431F0: Stub(R0 + 0x600, 2), 0x43250: Stub([0x1111, 0x2222, 0x3333], 1)}, out=[(R0 + 0x600 + 820, 88)], note="three pointers stored at +832, +900 and +824; the block comes back")
for i, a in enumerate((0, 0x7FFFFFFF, 0x80000000, 0x80001234, 0x9FFFFFFF, 0xA0000000, 0xBFC00000, 0xFFFFFFFF)):
    j("call_0e14c_if_kseg0.%d" % i, 0x0CFDC, bits=0, args=(sx(a), 0x55), stubs={0x0E14C: Stub(0, 2)}, note="0x0e14c runs only for an address in KSEG0")
for i, (x, y, z, order) in enumerate(((0, 0, 0, 0), (0, 0x1234, 0x5678, 0), (0x11, 0x1234, 0x5678, 0), (0, 0, 0x5678, 0), (0, 0x1234, 0, 0))):
    j("call_0e14c_with_default.%d" % i, 0x0E278, bits=0, init=[(0xFFFFFFFFA87C7AE8, be(x)), (0xFFFFFFFFA87C7B08, be(y)), (0xFFFFFFFFA87C7AE0, be(z))], stubs={0x0E14C: Stub(0, 2)}, note="the second argument is the first word, else the third when not zero, else the second")
for i, flag in enumerate((0, 1, 0xFFFFFFFF)):
    j("fail_unless_2e50.%d" % i, 0x20930, args=(R0,), init=[word(0x2E50, flag), (R0 + 32, be(0xFFFFFFFF))], out=[(R0 + 32, 4)], stubs={0x21D10: Stub(0, 0)}, note="a flag word set calls 0x21d10 and gives 0; clear stores 13 at +32 and gives -1")
    j("reset_unless_2e4c.%d" % i, 0x20970, args=(R0,), init=[word(0x2E4C, flag), word(0x2E48, 0x77), word(0x2E44, 0x88), (R0 + 32, be(0xFFFFFFFF))], out=[(R0 + 32, 4), (A8 + 0x2E44, 8)], stubs={0x216D0: Stub(0, 1)}, note="a flag word set clears two words around 0x216d0(0) and gives 0; clear stores 13 at +32 and gives -1")
for k in range(3):
    j("init_four_records.%d" % k, 0x29634, bits=0, init=[(A8 + 0x3ED8 - 16, b"\x66" * 0xE0)], out=[(A8 + 0x3ED8 - 16, 0xE0)], stubs={0x3DF58: Stub(0, 2)}, note="the first word of four 48-byte records set; the rest stays")
for i, (b, nz) in enumerate(((0, 0), (1, 1), (2, 1), (3, 0))):
    wr = lambda m, a, nz=nz: (m.model.write(0xFFFFFFFFA87475E0, bytes([nz])), 0)[1]
    j("call_44384_into_75e0.%d" % i, 0x44420, args=(R0 + b,), stubs={0x44384: Stub(wr, 2)}, init=[(A8 + 0x75E0, b"\x99\x99")], out=[(A8 + 0x75E0, 4)], note="the buffer byte is cleared before the call; the buffer address comes back when it is then not zero")


# ---- package k: 45 more small routines of the second slice

BLK = BUF + 0x400
PX, PY = 0xFFFFFFFFBFB90000, 0xFFFFFFFFBFB90004


def k(name, off, bits=R32, **kw):
    return add(Scenario(name="k.%s" % name, function=off, ret_bits=bits, ram=kw.pop("ram", RAMJ), **kw))


def w32(m, a):
    return int.from_bytes(m.model.read(a, 4), "big")


def with_stack_args(*slots):
    """A stub view: the register arguments and the words the caller stored at 16(sp), 20(sp)... for a call with more than four."""
    return lambda m, a: tuple(a[:4]) + tuple(w32(m, m.r(29) + 16 + 4 * i) for i in range(slots[0]))


# leaves
for i, (r, kk) in enumerate((r, kk) for kk in (4, 5) for r in (0, 0x1FFF, 0x2000, 0x3F00, 0x2100, 0xFFFFFFFF, 0x12345678)):
    k("bank_size.%d" % i, 0x0AEA4, args=(i,), init=[word(0x0D80, kk)], stubs={0x0AE68: Stub(sx(r), 1)}, note="0 without bit 13; else 256 plus bits 12:8 shifted by 14 (word below 5) or 16")
for i, n in enumerate((-1, 0, 1, 2, 18, 19, 20, 21, 0x7FFFFFFF, -0x80000000)):
    for v in (0, 1, 0x1234):
        k("replace_slot.%d.%d" % (i, v), 0x15AA0, args=(sx(n & 0xFFFFFFFF), v), init=[word(0x1880 + 4 * s, 0x1000 + s) for s in range(21)], out=[(A8 + 0x1880, 0x58)],
          note="7 outside 1 to 19; else the old word comes back and 0 and 1 pick the two routine addresses")
for i, reads in enumerate(([0, 1, 2, 3, 4, 5, 6, 7], [0, 1, 2, 9], [5], [0, 1, 2, 3, 4, 5, 6, 0x17], [0])):
    k("probe_register_pairs.dev.%d" % i, 0x1C044, args=(R0,), init=[(R0 + 328, be(PX)), (R0 + 332, be(PY))], dev={PY: reads}, note="the read-back must equal the loop index eight times running")
k("probe_register_pairs.ram", 0x1C044, args=(R0,), init=[(R0 + 328, be(BLK)), (R0 + 332, be(BLK + 0x10)), (BLK, b"\xEE" * 32)], out=[(BLK, 32)], note="the two pointers are plain bytes: the second echoes its index")
for i, (p0, p4) in enumerate(((0, 0xB), (3, 0xB), (4, 0xB), (4, 0xE), (5, 0x1A), (5, 0x12), (6, 0x12), (6, 0x24), (6, 0x1C), (6, 0x1D), (7, 0xB), (0xFFFFFFFF, 0xB), (4, 0))):
    k("name_for_record.%d" % i, 0x44300, args=(R0,), init=[(R0, be(p0)), (R0 + 4, be(p4))], note="the first table entry whose key matches, else the string at 0x9fc55054; other types the one at 0x9fc55050")
k("name_for_record.empty", 0x44300, args=(R0,), patch=[patch_word(0x7F880, 0)], init=[(R0, be(5)), (R0 + 4, be(0xB))], note="an empty table gives the string at 0x9fc55054")
k("name_for_record.cut", 0x44300, args=(R0,), patch=[patch_word(0x7F880 + 12 * 4, 0), patch_word(0x7F880 + 12 * 2 + 8, 0x77)], init=[(R0, be(6)), (R0 + 4, be(0x77))], note="a key changed in the third entry matches")
k("name_for_record.past_end", 0x44300, args=(R0,), patch=[patch_word(0x7F880 + 12 * 4, 0)], init=[(R0, be(6)), (R0 + 4, be(0x21))], note="a key past the zero first word is not reached")
NSTR = ((b"", b""), (b"a", b"a"), (b"abc", b"abc"), (b"abc", b"abd"), (b"abd", b"abc"), (b"ab", b"abc"), (b"abc", b"ab"), (b"\x80", b"\x7f"), (b"\x7f", b"\x80"))
for i, ((x, y), n) in enumerate((s, n) for s in NSTR for n in (-1, 0, 1, 2, 3, 4, 9)):
    k("strncmp.%d" % i, 0x44A50, args=(BUF + 0x1000, BUF + 0x1100, sx(n & 0xFFFFFFFF)), init=[(BUF + 0x1000, x + b"\0zz"), (BUF + 0x1100, y + b"\0zz")],
      note="0 for equal or an empty count, else the first differing byte of the first string minus the second's")
for i, (mem, kk) in enumerate(((0, 0), (1, 1), (2, 1), (4, 0), (3, 4))):
    k("count_live_entries.%d" % i, 0x1CE00, args=(R0,), note="live records in the groups other than the skipped one", init=[(R0 + 3, bytes([mem])), (A8 + 0x2108 + mem, bytes([kk])),
      (R0 + 12, be(BLK))] + [(R0 + 32 * g + 20 + 4 * h, be((BLK + 0x40 * ((g + h) % 4)) if (g * h + i) % 3 else 0)) for g in range(8) for h in range(8)] +
      [(BLK + 0x40 * c + 33, bytes([(c + i) & 1 | 0x10 * c])) for c in range(4)])
k("count_live_entries.group8", 0x1CE00, args=(R0,), note="only the eight groups are scanned",
  init=[(R0 + 3, bytes([7])), (A8 + 0x2108 + 7, bytes([0])), (R0 + 12, be(0)), (R0 + 32 * 8 + 20, be(BLK)), (BLK + 33, b"\x01")])
for i, (e0, e1) in enumerate(((0, 0), (1, 1), (BLK, BLK), (BLK, BLK + 0x40), (BLK + 0x40, BLK))):
    k("count_live_entries.same.%d" % i, 0x1CE00, args=(R0,), note="an entry equal to the word at +12 is not counted",
      init=[(R0 + 3, bytes([7])), (A8 + 0x2108 + 7, bytes([0])), (R0 + 12, be(e0)), (R0 + 20, be(e1)), (R0 + 24, be(BLK)), (R0 + 28, be(BLK + 0x40)), (BLK + 33, b"\x01"), (BLK + 0x40 + 33, b"\x02")])

# small callers and walkers
for i, (n, flag) in enumerate(((0, 0), (1, 0), (2, 0), (5, 0), (0xFFFFFFFF, 0), (2, 0x1234), (0, 0x1234))):
    k("call_4336c_then_report.%d" % i, 0x43394, bits=0, patch=[patch_word(0x7EEE0, flag)], stubs={0x4336C: Stub(sx(n), 0), 0x42CE0: Stub(BLK, 1), 0x3BB74: Stub(0, 1)},
      note="a result of 2 or more allocates 128 times it and stores it in a flash word; the report runs while that word reads zero")
for i, e in enumerate((0, 5, 7, 13, 0xFFFFFFFF)):
    err = lambda m, a, e=e: (m.model.write(0xFFFFFFFFA8740DC0, be(e)), 0x2222)[1]
    k("run_22680_with_error.%d" % i, 0x22024, args=(R0,), init=[(R0 + 44, be(0x1234 + i)), (R0 + 32, be(0xFFFFFFFF)), word(0x0DC0, 0x99)] + ps(0), out=[(R0 + 32, 4), (A8 + 0x0DC0, 4)],
      stubs={0x22000: Stub(0x2222, 1), 0x22680: Stub(err, 3)}, note="the error word is cleared, set by the callee, stored at +32 and returned; 5 becomes 13")
for i in range(2):
    k("free_three_then_38d50.%d" % i, 0x225A0, args=(R0,), init=[(R0 + 832, be(0x1111 * (i + 1))), (R0 + 900, be(0x2222)), (R0 + 824, be(0x3333 * (i + 1)))] + ps(0), stubs={0x432BC: Stub(0, 1), 0x38D50: Stub(0, 1)},
      note="0x432bc on the words at +832, +900 and +824, then 0x38d50(p)")
HOOK = (0x28B10, 0x294C0, 0x2B6C0)
for i, tab in enumerate(((), (0,), (0, 1), (0, 1, 2))):
    k("run_init_table.%d" % i, 0x33770, bits=0, patch=[patch_word(0x558E0 + 4 * n, 0x9FC00000 + HOOK[tab[n]] if n < len(tab) else 0) for n in range(4)], init=[word(0x6520, 0x7777)],
      out=[(A8 + 0x6520, 4)], stubs={h: Stub(0, 0) for h in HOOK}, note="the hooks run in table order and the counter word is cleared first")
for i, (a, b, c) in enumerate(((0x1000, 0x2000, 0), (0x1234, 0x80000, 0x5000), (0xFFFFFFFF, 0, 0xFFFFFFFF), (0x7FFFFFFF, 0x10, 0x1000), (0, 0xFFFFE000, 0x12345))):
    k("map_memory.%d" % i, 0x0BE84, stubs={0x0BD70: Stub(sx(a), 0), 0x0BDE4: Stub(sx(b), 0), 0x3DC80: Stub(sx(c), 2), 0x10E8C: Stub(0, 3)},
      note="0x3dc80(first, 0x10000000); 0x10e8c(second + 8192, ((result + 4095) >> 12) - 2, 3), then 0x10e8c(0, 2, 3)")
for i, (ptr, r) in enumerate(((0, 0), (R0 + 0x100, 18), (R0 + 0x100, 20), (R0 + 0x100, 32), (R0 + 0x100, 33), (R0 + 0x100, 35), (R0 + 0x100, 17), (R0 + 0x100, 19), (R0 + 0x100, 21),
                              (R0 + 0x100, 31), (R0 + 0x100, 34), (R0 + 0x100, 36), (R0 + 0x100, 0), (R0 + 0x100, 0xFFFFFFFF))):
    k("record_type_listed.%d" % i, 0x0CEF0, stubs={0x0CE6C: Stub(ptr, 0)}, init=[(ptr + 52, be(R0 + 0x200)), (R0 + 0x200 + 4, be(r))], note="1 for the record types 18, 20, 32, 33 and 35, else 0")
for i, (idx, f) in enumerate(((0, 0), (0, 1), (1, 0), (1, 5), (0, 0xFFFFFFFF), (1, 0x80000000))):
    k("program_record_pointer.%d" % i, 0x2FD98, args=(R0, 0x1234, sx(f)), init=[(R0 + 4, be(idx)), (R0 + 8, be(3 + i)), (R0 + 16, be(0x100 * (i + 1)))] + ps(0, 0),
      note="pointer plus 16 times the count stored through the record's first pointer, then 20 or 16 through its second")
for i, idx in enumerate((0, 1, 0, 1)):
    k("pulse_record_pointer.%d" % i, 0x2FD34, args=(idx,), stubs={0x10AB8: Stub(0, 1)}, note="64 stored through the record's pointer, a 25 delay, then 0")
for i, (s, text) in enumerate(((BUF + 0x200, b"abc\0"), (BUF + 0x200, b"\0"), (0, b"\0"), (BUF + 0x200, b"\xff\x01x\0"), (BUF + 0x200, b"a\0"))):
    k("put_string.%d" % i, 0x3CA58, args=(PUTC, s), patch=[(0x54078, b"hi\0\0")], init=[(BUF + 0x200, text)], stubs={0x3CDA8: Stub(0, 1)},
      note="one call per byte up to the NUL; a null string means the default one in flash")
for i, (n, w, blk) in enumerate(((0, 7, BLK), (1, 7, BLK), (5, 3, BLK + 1), (16, 15, BLK + 7), (0x100, 7, 0), (3, 0, BLK), (4, 7, BLK + 5), (9, 1, BLK + 4))):
    k("alloc_aligned.%d" % i, 0x43250, args=(n,), init=[word(0x7500, w), (BLK - 8, b"\xEE" * 48)], stubs={0x42CE0: Stub(blk, 1)}, out=[(BLK - 8, 48)],
      note="both sizes rounded up to a multiple of the alignment; the block address is stored in the word before the returned pointer")
for i, (w, rs) in enumerate(((0x1234, (1, 2, 3, 4)), (0, (1, 2, 3, 4)), (0, (0, 0, 0, 0)), (0, (0x100000, 0x200000, 0, 0xFFFFFFFF)))):
    k("total_memory.%d" % i, 0x0BD00, init=[word(0x0DBC, w)], out=[(A8 + 0x0DBC, 4)], stubs={0x0AEA4: Stub([sx(r) for r in rs], 1)}, note="the sum of four bank sizes is cached in a word, which is returned once set")
for i, (w, b, x) in enumerate(((0, 0, 1), (0, 5, 2), (BLK, 5, 3), (BLK, 0x45, 4), (BLK, 0x3F, 5), (BLK, 0, 6), (BLK, 0xC5, 7), (BLK, 6, 8))):
    k("run_242e0_chain.%d" % i, 0x223B8, bits=0, args=(R0, x), init=[(R0 + 820, be(w)), (R0 + 900, be(R0 + 0x500)), (R0 + 0x500, bytes([b]))] + ps(0, 0),
      stubs={0x242E0: Stub(0, 1), 0x1C3FC: Stub(0, 2), 0x243A4: Stub(0, 1)}, note="three calls unless the word is zero or the masked byte is 5")
for i, (r31920, ptr, r3bbf8) in enumerate(((0, 0, 0), (0, R0 + 0x100, 5), (1, 0, 0), (1, 0, 5), (1, R0 + 0x100, 0), (1, R0 + 0x100, 7), (1, R0 + 0x110, 0), (1, R0 + 0x120, 3), (2, R0 + 0x130, 1), (1, 1, 5))):
    k("option_enabled.%d" % i, 0x3ED20, dev={1: 0x79}, init=[(R0 + 0x100, b"yes\0"), (R0 + 0x110, b"no\0"), (R0 + 0x120, b"Yes\0"), (R0 + 0x130, b"\0")],
      stubs={0x3E400: Stub(ptr, 1), 0x31920: Stub(r31920, 0), 0x3BBF8: Stub(r3bbf8, 1)}, note="0 unless 0x31920 is set; a string starting with y also gives 0; otherwise 1 when 0x3bbf8(1) is not zero")
for i, (cur, n, lim) in enumerate(((0, 0, 0x80000), (0, 1, 0x80000), (0, 3, 0x80000), (0x100, 4, 0x80000), (0x100, 5, 0x80000), (0x7FFF0, 0x10, 0x80000), (0x7FFFC, 4, 0x80000),
                                   (0x20, 0x10, 0x20), (0x10, 0x10, 0x20), (0x10, 0xFFFFFFFC, 0x80000), (0, 0xFFFFFFFF, 0x80000), (0x100, 0x7FFFFFF0, 0x80000), (0x100, 0, 0x80000))):
    k("bump_alloc.%d" % i, 0x42FC8, args=(sx(n),), patch=[patch_word(0x7F9F0, lim)], init=[word(0x74FC, 0xA8747AD0 + cur if cur else 0)], out=[(A8 + 0x74FC, 4)],
      note="the cursor starts at the area's start; a request ending outside the area gives -1 and leaves the cursor")
k("bump_alloc.below", 0x42FC8, args=(0x10,), init=[word(0x74FC, 0xA8700000)], out=[(A8 + 0x74FC, 4)], note="a cursor below the area start fails")
seeded("k.sum_bank_sizes", 0x0BD70, tuple(range(6)), callees=(0x0AF00, 0x0AEA4), picks={0x0AF00: (0, 0x1FFFFFFF, 0x20000000, 0x3F000000, 0xFFFFFFFF)}, nargs={0x0AF00: 1, 0x0AEA4: 1}, ram=RAMI, ret_bits=R32)
k("pulse_controller_flags", 0x19FA0, bits=0, patch=[patch_word(0x77B50, 0x800EB000)], init=[(BUF + 0x2000 * j, b"\xAA" * 0x20) for j in range(2)], out=[(BUF, 0x20), (BUF + 0x2000, 0x10)],
  stubs={0x31120: Stub(0, 1)}, note="0 at +0x15004 and +0x17004, 1 at +0x15014, a delay, then 0 at +0x15014 again")
for i, (v, rec) in enumerate(((0x8000, R0 + 0x100), (0x1234, R0 + 0x100), (0x12348000, R0 + 0x100), (0xFFFF, 0), (0, 0), (0xABCD1234, R0 + 0x100), (0x7FFF, 0))):
    k("store_report_word.%d" % i, 0x02CE8, bits=0, args=(0x55,), dev={0xFFFFFFFFBFBD8020: v}, init=[(R0 + 0x100 + 16, be(0xFFFFFFFF))], out=[(R0 + 0x100 + 16, 4)],
      stubs={0x2C284: Stub(rec, 3), 0x0BEE8: Stub(0, 1)}, note="bit 15 set returns; else the low halfword is stored at +16 of the record, after the report when there is none")
for i, (p, b1, b2) in enumerate(((0, BLK, 0x12345678), (R0 + 0x40, BLK, 0x12345678), (R0 + 0x40, BLK, 0xA8123456), (R0 + 0x40, BLK, 0xFFFFFFFF), (R0 + 0x40, BLK, 0))):
    k("new_record_48.%d" % i, 0x2FE00, args=(p,), init=[(R0 + 0x44, be(0x5A5A)), (BLK, b"\xEE" * 64)], out=[(BLK, 64)], stubs={0x42CE0: Stub(b1, 1), 0x43250: Stub(sx(b2), 1)},
      note="a 48-byte block takes the 1064-byte block's address and the template's +4 word")
for i, (src, n) in enumerate((s, n) for s in (b"", b"a", b"abc", b"abcdefgh") for n in (-1, 0, 1, 2, 3, 4, 9)):
    k("strncpy.%d" % i, 0x44ACC, args=(BUF + 0x2000, BUF + 0x1000, sx(n & 0xFFFFFFFF)), init=[(BUF + 0x2000, b"\xAA" * 16), (BUF + 0x1000, src + b"\0")], out=[(BUF + 0x2000, 16)],
      note="at most n bytes, zero-padded to n; the destination comes back")
for i, (dst, src, n) in enumerate((d, s, n) for d in (b"", b"ab") for s in (b"", b"x", b"xyz", b"xyzzy") for n in (-1, 0, 1, 2, 3, 8)):
    k("strncat.%d" % i, 0x44B44, args=(BUF + 0x2000, BUF + 0x1000, sx(n & 0xFFFFFFFF)), init=[(BUF + 0x2000, dst + b"\0" + b"\xAA" * 15), (BUF + 0x1000, src + b"\0")], out=[(BUF + 0x2000, 16)],
      note="at most n bytes of the source after the destination's NUL, then a NUL; the destination comes back")
for i, (hd, flag) in enumerate(((0, 0x80), (0, 0), (0, 0xFF), (7, 0x80), (0xFFFFFFFF, 0x80), (0, 0x01), (0, 0x7F))):
    for idx in (0, 3):
        rec = BLK + 336 * idx
        k("flag_record_and_call.%d.%d" % (i, idx), 0x1C380, bits=0, args=(idx,), init=[word(0x5AF0, BLK), word(0x2120 + 4 * idx, hd), (rec + 328, be(BLK + 0x1000)), (BLK + 0x1000, bytes([flag])), (rec, b"\x40")],
          out=[(rec, 4)], stubs={0x1E134: Stub(0, 1)}, note="a record with a zero slot word and bit 7 of its status byte gets bit 0 set and is passed on")
NODES = [R0 + 0x100 * n for n in range(6)]
for i, (own, links) in enumerate((((1, 1), ((0, 1, 2), (1, 3, 4), (2, 5, 0))), ((0, 1), ((0, 1, 2), (1, 3, 4), (2, 5, 0))), ((1, 0), ()), ((1, 1), ()), ((1, 1), ((0, 1, 0), (1, 2, 0), (2, 3, 0), (3, 4, 0), (4, 5, 0))))):
    ini = [(NODES[n] + 0, be(1)) for n in range(1, 6)] + [(NODES[n] + 4, be(1)) for n in range(1, 6)] + [(NODES[0], be(own[0])), (NODES[0] + 4, be(own[1])), (NODES[4], be(0)), (NODES[2] + 4, be(0))]
    for p, c, nx in links:
        ini += [(NODES[p] + 12, be(NODES[c])), (NODES[c] + 8, be(NODES[nx] if nx else 0))]
    k("count_ready_records.%d" % i, 0x432F0, args=(NODES[0],), init=ini, stubs={0x2C204: Stub(lambda m, a: w32(m, a[0] + 12), 1), 0x2C1F8: Stub(lambda m, a: w32(m, a[0] + 8), 1)},
      note="records whose first two words are 1, summed over the tree walked by first-child and next-sibling links")
for i, (idx, v) in enumerate(((0, [0x1FF, 0x80, 0]), (1, [0, 0]), (7, [0x41, 0xFFFFFFFF, 0x100, 0]))):
    k("drain_ring.%d" % i, 0x1FC84, bits=0, args=(R0,), init=[(R0 + 36, be(idx)), (R0 + 32, be(0xFFFFFFFF))], out=[(R0 + 32, 4)], stubs={0x20024: Stub([sx(x) for x in v], 1), 0x3164C: Stub(0, 2)},
      note="the ring's bytes go to the queue at 0xa87421e4 plus 1052 times the channel; the busy word is cleared")
for i, (w, r48b90) in enumerate(((0x0BE5A941, 0), (0x0BE5A941, 1), (0x0BE5A941, 0xFFFFFFFF), (0x41A9E50B, 0), (0x41A9E50B, 5), (0x12345678, 0), (0, 0), (0xFFFFFFFF, 0))):
    def swap(m, a):
        m.model.write(a[0], w32(m, a[0]).to_bytes(4, "little"))
        return 0
    k("check_magic_record.%d" % i, 0x48C78, args=(R0,), init=[(R0, be(w))] + ps(0), stubs={0x3E1B8: Stub(swap, 2), 0x48BC0: Stub(0, 1), 0x48B90: Stub(sx(r48b90), 1)},
      note="the magic word is accepted as it is or after the swap; 0x48b90 must then return 0")
for i, (r0b028, sb, sa, w, afe4) in enumerate(((0, 2, 0, 2, 0), (0, 2, 0, 0, 0), (0, 2, 0, 2, 1), (0, 0, 0, 0, 0), (1, 0, 2, 0, 0), (1, 3, 3, 2, 1), (1, 3, 3, 2, 0), (1, 0, 0, 0, 1), (1, 1, 1, 0, 0), (0, 0xFF, 0xFF, 0xFFFFFFFF, 0), (1, 0, 2, 1, 0))):
    k("report_console_status.%d" % i, 0x0C3C8, bits=0, dev={0xFFFFFFFFBFBD988B: sa, 0xFFFFFFFFBFBD900B: sb, 0xFFFFFFFFBFBD9850: w}, stubs={0x0B028: Stub(r0b028, 0), 0x0AFE4: Stub(afe4, 0), 0x0BC4C: Stub(0, 0)},
      note="the status byte comes from one of two addresses; bit 1 set and (the word's bit 1 clear or 0x0afe4 set) calls 0x0bc4c")
for i, (b, trip) in enumerate(((0, (1, 2, 3)), (BLK + 0x300, (0, 0, 0)), (BLK + 0x300, (1, 2, 3)), (BLK + 0x300, (3, 1, 0)), (BLK + 0x300, (2, 0, 5)))):
    k("release_channel.%d" % i, 0x225FC, bits=0, args=(R0,), init=[(R0 + 820, be(b)), (R0 + 884, be(0x4444)), (BLK + 0x300 + 29, bytes(trip)), (A8 + 0x2F90, b"\x77" * 0xB0)] + ps(0),
      out=[(A8 + 0x2F90, 0xB0)], stubs={0x1B494: Stub(0, 1), 0x31A14: Stub(0, 1), 0x48B20: Stub(0, 1), 0x225A0: Stub(0, 1)}, note="the slot at 32 * b[29] + 4 * (b[30] + b[31]) is cleared, then four calls")
for i, (n, flags, lim) in enumerate(((0xFFFFFFFF, 0, 8), (0, 0, 8), (5, 0, 8), (7, 0, 8), (8, 0, 8), (9, 0, 8), (5, 0x1000, 8), (5, 0x2000, 8), (5, 0xFFFFFFFF, 8), (0x80000000, 0, 8), (5, 1, 8))):
    k("start_channel.%d" % i, 0x1FA5C, args=(R0,), init=[(R0 + 36, be(n)), (R0 + 44, be(flags)), (R0 + 32, be(0xFFFFFFFF)), word(0x2A18, lim)], out=[(R0 + 32, 16)], stubs={0x1F91C: Stub(0, 1), 0x20440: Stub(0, 1)},
      note="20 for a channel outside the range, 7 when bit 12 is set, else bit 3 is set and the two start routines run")
for i, cnt in enumerate((0, 1, 0xFFFFFFFF)):
    k("run_hook_table.%d" % i, 0x371B0, patch=[patch_word(0x558D8, cnt)], stubs={0x3DF58: Stub(0, 2), 0x37B04: Stub(0, 0), 0x19C64: Stub(0, 0)}, note="the hooks from the table run in order, then 0x37b04; 0 comes back")
for i, a in enumerate((0, 0x1234, 0xFFFFFFFF, 0xA5A5A5A5)):
    k("print_two_messages.%d" % i, 0x246C0, bits=0, args=(sx(a), 0x22, 0x33, 0x44), init=ps(a, 0x22, 0x33, 0x44, 0x55 + i), out=[(STACK_TOP - 0x1000, 20)],
      stubs={0x38C10: Stub(R0, 4, view=with_stack_args(1)), 0x48B40: Stub(0, 4, view=with_stack_args(1))}, note="the formatted word and then the arguments are printed with 0x48b40")
for i, (a0afe4, r30fc0, old) in enumerate(((0, 0, 0x5A), (1, 1, 0x5A), (1, 0, 0x5A), (1, 0, 0xFF), (1, 0, 0), (1, 0, 0x03))):
    k("start_tone.%d" % i, 0x0AD64, bits=0, init=[(0xFFFFFFFFA0080061, bytes([old])), word(0x0DB4, 0)], out=[(0xFFFFFFFFA0080040, 0x30), (A8 + 0x0DB4, 4)],
      stubs={0x0AFE4: Stub(a0afe4, 0), 0x30FC0: Stub(r30fc0, 2), 0x0EA90: Stub(0, 0), 0x31120: Stub(0, 1)}, note="only when 0x0afe4 is set and 0x30fc0 returns 0: the byte is edited, two control bytes written, two flushes")
for i, (a, b, c) in enumerate(((1, 2, 3), (0x1FF, 0x2FF, 0x3FF), (0xFFFFFFFF, 0, 0x80))):
    d = R0 + 0x100
    k("format_and_return_0.%d" % i, 0x1C164, args=(sx(a), sx(b), sx(c), d), init=ps(a, b, c, d) + [(R0 + 0x200, be(0x1111) + be(0x2222)), (d + 16, b"\xEE" * 16)], out=[(d + 16, 16), (STACK_TOP - 0x1000, 16)],
      stubs={0x3DF58: Stub(0, 2), 0x43250: Stub(R0 + 0x200, 1), 0x1C1F4: Stub(0, 4, view=lambda m, a: tuple(a[:3]) + (bytes(m.model.read(a[3], 10)),) + with_stack_args(3)(m, a)[4:]), 0x432BC: Stub(0, 1)}, note="the three low bytes and a ten-byte format are passed on; the allocated words are copied to the record")
for i, (a, b, node) in enumerate(((7, 9, R0 + 0x100), (0, 0xFFFFFFFF, R0 + 0x100), (3, 4, 0))):
    for hd in (0, R0 + 0x400):
        k("append_node.%d.%d" % (i, hd), 0x2C168, bits=0, args=(sx(a), sx(b)), init=[word(0x3FD0, hd), word(0x3FD4, R0 + 0x500), (R0 + 0x100, b"\xEE" * 12), (R0 + 0x500, b"\xDD" * 8)] + ps(0, 0),
          out=[(A8 + 0x3FD0, 8), (R0 + 0x100, 12), (R0 + 0x500, 8)], stubs={0x42CE0: Stub(node, 1), 0x3BB74: Stub(0, 1)}, note="a 12-byte node is appended to the list whose head is zero or not")
for i, q in enumerate((R0 + 0x400, R0 + 0x500)):
    k("write_register_pairs.%d" % i, 0x1D9E4, bits=0, args=(R0, q), init=[(R0 + 328, be(PX)), (R0 + 332, be(PY)), (q + 36, bytes([0x12 + i])), (q + 31, bytes([0x34 + i]))] + ps(0, 0), stubs={0x1D828: Stub(0, 5)},
      note="three register-select and data pairs through two device pointers")
k("write_register_pairs.nullq", 0x1D9E4, bits=0, args=(R0, 0), init=[(R0 + 328, be(PX)), (R0 + 332, be(PY))] + ps(0, 0), stubs={0x1D828: Stub(0, 5)}, note="a null second argument runs 0x1d828 first, then reads at +36 and +31 of address zero")
for i, ss in enumerate(([0], [0x21, 0x21, 0], [0x02, 0x02, 0x02, 0], [0x01, 0], [0x22, 0x20, 0x00])):
    k("wait_status_clear.%d" % i, 0x21718, bits=0, dev={0xFFFFFFFFBFBD9847: ss, 0xFFFFFFFFBFBD9843: 0}, stubs={0x10AB8: Stub(0, 1)}, budget=400000, note="polls the status byte with delays until bit 1 clears or the count runs out")
k("wait_status_clear.timeout", 0x21718, bits=0, dev={0xFFFFFFFFBFBD9847: 2, 0xFFFFFFFFBFBD9843: 0}, stubs={0x10AB8: Stub(0, 1, quiet=True)}, budget=1500000, note="a status bit that never clears ends after 20,834 passes")
TREE = [R0 + 0x100 * n for n in range(5)]
KIDS = {TREE[0]: TREE[1], TREE[1]: TREE[2], TREE[3]: 0}
SIBS = {TREE[0]: TREE[3], TREE[1]: TREE[4], TREE[2]: 0, TREE[4]: 0}
for i, (p, key) in enumerate(((0, 5), (TREE[0], 5), (TREE[0], 7), (TREE[0], 9), (TREE[0], 11), (TREE[0], 13), (TREE[0], 99))):
    k("find_in_tree.%d" % i, 0x43FD8, args=(p, key), init=[(TREE[n] + 4, be(5 + 2 * n)) for n in range(5)] + ps(0, 0),
      stubs={0x2C204: Stub(lambda m, a: KIDS.get(a[0], 0), 1), 0x2C1F8: Stub(lambda m, a: SIBS.get(a[0], 0), 1)}, note="the node itself, then the first child's subtree, then the next sibling's")
for i, (flag, w54, w50) in enumerate(((1, 0x20, 252), (1, 0x20, 251), (1, 0x00, 252), (0, 0x20, 252), (2, 0xFFFFFFFF, 252), (1, 0x3F, 0xFC), (1, 0x20, 0x1FC), (1, 0x01, 252))):
    k("call_063c0_twice.%d" % i, 0x08378, patch=[patch_word(0x556D0, flag)], init=[word(0x0D54, w54), word(0x0D50, w50)], stubs={0x063C0: Stub(0, 2), 0x09A58: Stub(0, 1), 0x09A98: Stub(0, 0)},
      note="the two calls with 4, then the success call or the other one by the three flags")
for i, (q, p44) in enumerate(((0, 0), (0, 0x1000), (1, 0), (5, 0x1000), (0xFFFFFFFF, 0xFFFFFFFF), (0, 1))):
    k("select_mode.%d" % i, 0x209C4, args=(R0, sx(q)), init=[(R0 + 44, be(p44)), word(0x2E54, 0x77), word(0x2A34, 0x88), word(0x2A38, 0x99)] + ps(0, 0), out=[(R0 + 44, 4), (A8 + 0x2E54, 4), (A8 + 0x2A34, 8)],
      stubs={0x217AC: Stub(0, 2)}, note="mode 0 stores a flag word and two list words; either mode ends by setting bit 3 of the flags")
for i, (w, r3bbf8, r0fc34, x, y) in enumerate(((0, 1, 0, 80, 48), (0, 0, 0, 80, 48), (0, 1, 1, 80, 48), (5, 1, 0, 80, 48), (0, 1, 0, 0x7FFFFFFF, 0xFFFFFFF8), (0, 1, 0, 0, 7), (0, 1, 0xFFFFFFFF, 1, 1))):
    k("conditional_resize.%d" % i, 0x21E54, bits=0, init=[word(0x2F70, w)], out=[(A8 + 0x2F70, 4)],
      stubs={0x3BBF8: Stub(r3bbf8, 1), 0x0BF24: Stub(0x4321, 0), 0x0FC34: Stub(sx(r0fc34), 3), 0x46B68: Stub(sx(x), 0), 0x46B50: Stub(sx(y), 0), 0x46180: Stub(0, 2)},
      note="the resize runs when the first routine succeeds, the second returns 0 and the word read first was 0")
CH = [R0 + 0x100 * n for n in range(4)]
for i, (p, parents, name, ns) in enumerate(((0, {}, b"x", 3), (CH[0], {CH[0]: 0}, b"\0", 2), (CH[0], {CH[0]: 0}, b"ab\0", 4), (CH[1], {CH[1]: CH[0], CH[0]: 0}, b"ab\0", 4),
                                            (CH[2], {CH[2]: CH[1], CH[1]: CH[0], CH[0]: 0}, b"c\0", 1))):
    k("build_path_text.%d" % i, 0x44384, args=(p, BLK), init=[(CH[n] + 16, be(0x30 + n)) for n in range(4)] + [(R0 + 0x800, name + b"\0")] + ps(0, 0),
      stubs={0x2C228: Stub(lambda m, a, pr=parents: pr.get(a[0], 0), 1), 0x44300: Stub(R0 + 0x800, 1), 0x44100: Stub(0, 2), 0x441D0: Stub(ns, 1), 0x3CE24: Stub(0, 3)},
      note="the path text grows one record at a time up the parent chain")


# ---- package l: 34 more small routines of the second slice

HOOKP = 0xFFFFFFFF9FC0E14C                          # a stubbed routine's address, for the pointers a record holds
TXTL = BUF + 0x3000


def l(name, off, bits=R32, **kw):
    return add(Scenario(name="l.%s" % name, function=off, ret_bits=bits, ram=kw.pop("ram", RAMJ), **kw))


def cstr(m, a):
    """A stub view: the first argument's text, so a pointer into the frame does not show."""
    out, p = b"", a[0]
    while len(out) < 64 and m.model.read(p, 1) != b"\0":
        out, p = out + m.model.read(p, 1), p + 1
    return (out,)


def at(addr, v):
    return (addr, be(v))


for i, (free, r) in enumerate(((0, BLK), (1, BLK), (19, BLK), (5, 0), (20, BLK))):
    l("new_call_record.%d" % i, 0x0CDCC, init=[word(0x0DD0 + 4 * s, 0x1234 if s != free else 0) for s in range(20)] + [(BLK, b"\xEE" * 128)], out=[(A8 + 0x0DD0, 80), (BLK, 128)],
      stubs={0x42CE0: Stub(r, 1), 0x3DF58: Stub(0, 2)}, note="the first zero slot takes a 100-byte record with its index at +96; no free slot or no memory gives 0")
for i, (x, rs) in enumerate(((0x12, [0x12]), (0x34, [0, 0, 0x34]), (0x56, [1, 2, 3, 4, 0x56]), (0x78, [1, 2, 3, 4, 5]), (0x9A, [0x9B, 0x9A]), (0, [0]))):
    l("write_pair_until_echo.%d" % i, 0x21A1C, args=(x,), stubs={0x21718: Stub(0, 0), 0x217AC: Stub(rs, 2)}, dev={0xFFFFFFFFBFBD9847: 0, 0xFFFFFFFFBFBD9843: 0},
      note="up to five tries of two byte writes and a read-back, stopping at the first echo")
for i, (gate, c48b30, w660) in enumerate((g, c, w) for g in (0, 5) for c in (0, 1) for w in (0, 9)):
    l("sync_record_after.%d" % i, 0x243A4, bits=0, args=(R0,), patch=[patch_word(0x77FD4, gate), patch_word(0x7C1F8, 0x5A5A)], init=[(R0 + 884, be(0x1111)), (R0 + 660, be(w660)), (R0 + 600, b"\xEE" * 320)] + ps(0, 0, 0, 0),
      out=[(R0 + 600, 320)], stubs={0x31A1C: Stub(0x77, 2), 0x48B30: Stub(c48b30, 1), 0x31A3C: Stub(0, 2), 0x234F8: Stub(0, 2)}, note="the gate word skips all; else one of two paths by the 0x48b30 result and the word at +660")
for i, (r, ln) in enumerate((r, n) for r in (0, BLK) for n in (0, 16, 17, 40)):
    l("add_named_entry.%d" % i, 0x337D0, args=(0x11, TXTL, 0x33), init=[word(0x6520, 0x7777), (BLK, b"\xEE" * 40), (TXTL, b"name\0")] + ps(0, 0, 0), out=[(BLK, 40), (A8 + 0x6520, 4)],
      stubs={0x42CE0: Stub(r, 1), 0x441D0: Stub(ln, 1), 0x43038: Stub(0, 1), 0x4419C: Stub(0, 2)}, note="no memory gives 16, a name of 17 or more gives 12, else the entry is pushed on the list")
for i, (gate, rs, q16) in enumerate(((5, [BLK], 0), (0, [BLK], 0x00050000), (0, [BLK], 0x001F0000), (0, [BLK], 0x00200000), (0, [BLK], 0xFF1F1234), (0, [0, BLK], 0x00030000), (0, [0, BLK], 0x00000000))):
    l("init_pool_mask.%d" % i, 0x42C40, bits=0, init=[word(0x7500, gate), word(0x74FC, 0x99), word(0x74F0, 0x99), (BLK + 16, be(q16))] + ps(0, 0, 0, 0), out=[(A8 + 0x74F0, 16)],
      stubs={0x3DF58: Stub(0, 2), 0x2C204: Stub(0x5555, 1), 0x43FD8: Stub(rs, 2)}, note="a set mask word skips the rest; else the mask is (1 << bits 23:16 of the record's word) - 1, from the first or second lookup")
for i, (r, b47, b43) in enumerate((r, x, y) for r in (0x55, 0x56, 0, 0x155) for x, y in ((0x21, 0xFC), (0, 0))):
    l("probe_device_a.%d" % i, 0x08230, init=[word(0x0D50, 0x99), word(0x0D54, 0x99)], out=[(A8 + 0x0D50, 8)], dev={0xFFFFFFFFBFBD9847: b47, 0xFFFFFFFFBFBD9843: b43}, patch=[patch_word(0x6DCC0, 0x1234)],
      stubs={0x063C0: Stub(0, 2), 0x217AC: Stub(r, 2), 0x09A58: Stub(0, 1), 0x09A98: Stub(0, 0)}, note="the two status bytes are kept in words; 0x55 from the probe gives 0, anything else 1")
for i, (flag, w54, w50) in enumerate(((1, 0x01, 252), (1, 0x21, 252), (1, 0x20, 252), (1, 0x01, 251), (0, 0x01, 252), (2, 0x01, 252), (1, 0xFFFFFFFF, 252), (1, 0x03, 252))):
    l("probe_device_b.%d" % i, 0x082D4, patch=[patch_word(0x556D0, flag), patch_word(0x6DCC4, 0x4321)], init=[word(0x0D54, w54), word(0x0D50, w50)],
      stubs={0x063C0: Stub(0, 2), 0x09A58: Stub(0, 1), 0x09A98: Stub(0, 0)}, note="success only for a flag of 1, a status word of 1 under the mask 0x21 and 252")
for i, rs in enumerate(([250, 0, 0], [1, 250, 0, 0], [1, 2, 3], [250, 5, 6, 7], [0xFFFFFFFF, 250], [3, 0xFA, 0, 0])):
    l("reset_sequence_a.%d" % i, 0x21424, stubs={0x21A1C: Stub(0, 1), 0x21960: Stub(0, 0), 0x217AC: Stub([sx(x) for x in rs], 2)}, note="two tries of a command and a read of the reply; 13 when the reply is not 250")
for i, (text, args) in enumerate(((b"", ()), (b"abc", ()), (b"abc\n", ()), (b"\n", ()), (b"a\nb\nc", ()), (b"a\n\nb\n", ()), (b"x" * 5 + b"\n" + b"y" * 5, (7, 8, 9)))):
    wr = lambda m, a, text=text: (m.model.write(a[0], text + b"\0"), 0)[1]
    l("print_formatted.%d" % i, 0x3E7CC, bits=0, args=(0x1000,) + args, stubs={0x3DBC8: Stub(wr, 3, view=lambda m, a: (a[1], w32(m, a[2]), w32(m, a[2] + 4), w32(m, a[2] + 8))), 0x3E890: Stub(0, 1, view=cstr), 0x3C144: Stub(0, 1)},
      note="the buffer is printed one line at a time, with a line feed after each line break")
OV = ((0, 0), (0, 1), (0, 0xFFFFFFFF), (0xFFFFFFFF, 0xFFFFFFFF), (0x7FFFFFFF, 0xFFFFFFFF), (0x80000000, 0), (0x7FFFFFFF, 0), (1, 0x80000000), (0x12345678, 0x9ABCDEF0), (0x80000000, 0xFFFFFFFF))
for i, ((ah, al), (bh, bl)) in enumerate((x, y) for x in OV for y in OV):
    l("add_i64_overflow.%d" % i, 0x44940, args=(R0, R0 + 16, R0 + 32), init=[at(R0, ah), at(R0 + 4, al), at(R0 + 16, bh), at(R0 + 20, bl), (R0 + 32, b"\xEE" * 8)], out=[(R0 + 32, 8)],
      note="the signed 64-bit sum, and 1 when it left the range")
for i, (ah, al) in enumerate(OV):
    l("add_i64_overflow.alias.%d" % i, 0x44940, args=(R0, R0 + 16, R0), init=[at(R0, ah), at(R0 + 4, al), at(R0 + 16, 0x7FFFFFFF), at(R0 + 20, 0xFFFFFFFF)], out=[(R0, 8)],
      note="the result over the first operand: the low word is stored before the carry is worked out")
for i, (t, u) in enumerate(((BLK, 0), (BLK, BLK + 0x400), (0, BLK + 0x400), (0, 0))):
    l("build_header_record.%d" % i, 0x41E90, init=[(BLK, b"\xEE" * 600), (BLK + 0x400, b"\xDD" * 600), at(BLK + 12, 0xABCD), at(BLK + 0x400 + 12, 0xDCBA)] + ps(0, 0, 0, 0), out=[(BLK, 64), (BLK + 0x400, 64)],
      stubs={0x3BD54: Stub(0x5555, 0), 0x41FDC: Stub(t, 1), 0x41F3C: Stub(u, 1), 0x3DF58: Stub(0, 2), 0x42020: Stub(0x66, 1)}, note="a record from either lookup is tagged and sized; neither gives 0")
for i, p in enumerate((0, BLK)):
    l("copy_id_string.%d" % i, 0x106F8, bits=0, init=[(BLK, bytes(range(0x30, 0x50))), word(0x16C8, 0xEEEEEEEE), word(0x16CC, 0xEEEEEEEE)] + ps(0, 0), out=[(A8 + 0x16C0, 16)],
      stubs={0x4419C: Stub(0, 2), 0x3DF58: Stub(0, 2), 0x3E400: Stub(p, 1)}, note="eight bytes of the looked-up text at +6, +7, +9, +10, +12, +13, +15 and +16, or nothing for none")
for i, (text, q) in enumerate(((b"f(abc)x", 5), (b"f(abc)x", 4), (b"abc", 0), (b"f(abc", 0), (b"(x)", 2), (b")(", 0), (b"((x))", 4), (b"", 0))):
    l("find_parenthesised.%d" % i, 0x3436C, args=(BUF + 0x2000, R0 + 0x100, R0 + 0x104, R0 + 0x108), init=[(BUF + 0x2000, text + b"\0")] + [at(R0 + 0x100 + 4 * n, 0xEEEEEEEE) for n in range(3)] + ps(0, 0, 0, 0),
      out=[(R0 + 0x100, 12)], real=(0x44BC4,), stubs={0x42710: Stub(lambda m, a, q=q: BUF + 0x2000 + q, 2)}, note="the span of the first parenthesised group; a failed parse or a missing bracket resets the three outputs")
for i, (v1, wd, ln) in enumerate(((0, 0, 3), (0, 7, 12), (1, 7, 0), (2, 0, 5))):
    l("format_to_buffer.%d" % i, 0x3DBC8, args=(BUF + 0x2800, BUF + 0x2900, BUF + 0x2A00), patch=[patch_word(0x7EEE0, 0x80103000)], init=[word(0x6D20, wd), (BUF + 0x3000, b"\xEE" * 0x300)] + ps(0, 0, 0, 0), out=[(BUF + 0x3000, 0x300)],
      stubs={0x0BCF8: Stub(v1, 0), 0x3D044: Stub(0, 3), 0x3CDA8: Stub(0, 1), 0x441D0: Stub(ln, 1)}, note="the record is chosen by 0x0bcf8 when the word at 0xa8746d20 is set, else the first; the buffer pointer is stored at +20")
for i, (r, a, b, c) in enumerate(((1, 0x1234, 0x5678, 0x9ABC), (0, 0x1FF, 0x2EE, 0x3DD), (1, 0, 0, 0xFF), (5, 0xFFFFFFFF, 0x80, 0x7F))):
    l("request_36_bytes.%d" % i, 0x1C0A8, args=(a, b, c), init=[(BLK, b"\xEE" * 48), (A8 + 0x21D8, b"\xDD" * 8)] + ps(0, 0, 0, 0), out=[(A8 + 0x21D8, 8)],
      stubs={0x43250: Stub(BLK, 1), 0x3DF58: Stub(0, 2), 0x1C1F4: Stub(r, 4, view=with_stack_args(3)), 0x3DD10: Stub(0, 3), 0x432BC: Stub(0, 1)}, note="a 36-byte request with the channel in bits 7:5 of byte 1; a nonzero answer returns the copy")
for i, ss in enumerate(([0], [1, 0], [0x21, 0x20, 0x01, 0], [0x23, 0x11, 0], [0x20, 0x20, 0], [1] * 40 + [0], [0x02, 0])):
    l("drain_device_input.%d" % i, 0x21960, bits=0, dev={0xFFFFFFFFBFBD9847: ss, 0xFFFFFFFFBFBD9843: [0x41, 0x42, 0x43, 0x44]}, stubs={0x10AB8: Stub(0, 1), 0x21094: Stub(0, 2, view=lambda m, a: (a[0], a[1] & 3))}, budget=400000,
      note="data is read while the status under 0x21 is set, and passed on when it is exactly 1")
l("drain_device_input.limit", 0x21960, bits=0, dev={0xFFFFFFFFBFBD9847: 0x21, 0xFFFFFFFFBFBD9843: 0x41}, stubs={0x10AB8: Stub(0, 1, quiet=True), 0x21094: Stub(0, 2, quiet=True)}, budget=1500000,
  note="a status that never clears ends after 24,999 reads of the data byte")
for i, kind in enumerate((0, 1, 2, 3, 4, 5, 6, 7, 8, 15, 16, 17, 0x7FFFFFFF, 0xFFFFFFFF)):
    l("dispatch_by_kind_a.%d" % i, 0x21F44, args=(0x1000, R0), init=[at(R0, kind), at(R0 + 32, 0xEEEE)] + ps(0, 0), out=[(R0 + 32, 4)],
      stubs={t: Stub(0x40 + n, 2) for n, t in enumerate((0x22024, 0x22080, 0x220D0, 0x221EC, 0x2219C))}, note="one of five routines by the record's kind; 0 for kind 0, else error 7 stored at +32")
for i, kind in enumerate((0, 1, 2, 3, 4, 5, 6, 7, 8, 15, 16, 17, 0x7FFFFFFF, 0xFFFFFFFF)):
    l("dispatch_by_kind_b.%d" % i, 0x37A30, args=(0x1000, R0), init=[at(R0, kind)] + ps(0, 0),
      stubs={t: Stub(0x40 + n, 2) for n, t in enumerate((0x371B0, 0x37368, 0x37910, 0x3752C, 0x37764, 0x374B0, 0x377B0))}, note="one of seven routines by the record's kind, -1 for any other")
for i, kind in enumerate((0, 1, 2, 3, 4, 5, 6, 7, 8, 15, 16, 17, 0x7FFFFFFF, 0xFFFFFFFF)):
    l("dispatch_by_kind_c.%d" % i, 0x1FEC4, args=(0x1000, R0), init=[at(R0, kind), at(R0 + 32, 0xEEEE)] + ps(0, 0), out=[(R0 + 32, 4)],
      stubs={t: Stub(0x40 + n, 2) for n, t in enumerate((0x1F770, 0x1FA5C, 0x1FAE4, 0x1FE58, 0x1FC84, 0x1FD04))}, note="one of six routines by the record's kind; kinds 2 and 7 return 0, any other error 7 stored at +32")
NODE = [BLK + 0x40 * n for n in range(4)]
for i, (head, extra) in enumerate(((0, 0), (1, 0), (3, 0), (1, 1))):
    ini = [at(NODE[n], 0x100 + n) for n in range(4)] + [at(NODE[n] + 4, NODE[n + 1] if n + 1 < head else 0) for n in range(3)] + [at(NODE[n] + 8, HOOKP) for n in range(4)] + [at(NODE[3] + 4, 0)]

    def queue(m, a, head=head):
        if head:
            m.model.write(A8 + 0x3FD0, be(NODE[0]) + be(NODE[head - 1]))
        return 0

    def grow(m, a, extra=extra):
        if extra and not m.state.get("grown"):
            m.state["grown"] = 1
            m.model.write(A8 + 0x3FD0, be(NODE[3]))
        return 0
    l("run_deferred_calls.%d" % i, 0x2C0A0, bits=0, init=ini + ps(0, 0, 0, 0), out=[(A8 + 0x3FD0, 16)], stubs={0x0B0A4: Stub(0x77, 0), 0x2C694: Stub(queue, 2), 0x43038: Stub(0, 1), 0x0E14C: Stub(grow, 1)},
      note="the queue 0x2c694 fills is emptied into a second list and every node's function runs with its argument; a node queued meanwhile runs in a second round")
CHL = {BLK + 0x100: BLK + 0x200, BLK + 0x200: 0}
SBL = {BLK + 0x100: BLK + 0x300, BLK + 0x200: 0, BLK + 0x300: 0}
for i, (hook1, hook2, hook3, r1, rec) in enumerate(((1, 0, 0, 1, 0xB00), (1, 1, 0, 0, 0xB00), (0, 0, 0, 0, 0xB00), (1, 1, 1, 7, 0), (1, 0, 1, 1, 0xB00))):
    l("visit_tree_with_hooks.%d" % i, 0x0C778, bits=0, args=(BLK + 0x100,), init=[word(0x0E38, 0x5A)] + [at(BLK + 0x100 * n + 48, HOOKP if h else 0) for n, h in ((1, hook1), (2, hook2), (3, hook3))] +
      [at(BLK + 0x100 * n + 8, 0x10) for n in (1, 2, 3)] + [(BLK + 0xB00, b"\xEE" * 32)] + ps(0, 0, 0, 0), out=[(BLK + 0x108, 4), (BLK + 0x208, 4), (BLK + 0x308, 4), (BLK + 0xB00, 32)],
      stubs={0x0CDCC: Stub(BLK + rec if rec else 0, 0), 0x0CE9C: Stub(0, 1), 0x0E14C: Stub([r1, 0, 1], 2), 0x2C204: Stub(lambda m, a: CHL.get(a[0], 0), 1), 0x2C1F8: Stub(lambda m, a: SBL.get(a[0], 0), 1)},
      note="each record with a hook gets a call record and its hook run; the hook's result sets bit 0 of the flags; then the children and the next record")
for i, (n, tab, shrink) in enumerate(((0, (), 0), (1, (5,), 0), (3, (5, 0, 7), 0), (4, (0xFFFFFFFF, 5, 0, 0xFFFFFFFF), 0), (5, (5, 5, 5, 5, 5), 3), (40, (5, 6), 0))):
    def shr(m, a, shrink=shrink):
        if shrink:
            m.model.write(A8 + 0x5AF4, be(shrink))
        return 0
    l("visit_records.%d" % i, 0x1BE2C, bits=0, args=(0x1234,), init=[word(0x5AF4, n), word(0x5AF0, BLK)] + [at(BLK + 336 * j + 8, tab[j] if j < len(tab) else 0) for j in range(8)] + ps(0, 0, 0, 0), out=[(A8 + 0x21AC, 4)],
      stubs={0x43250: Stub(0x42, 1), 0x1B7D4: Stub(shr, 2)}, note="records whose word at +8 is neither 0 nor -1 are passed on with their index; the count is read again after each call")
for i, (gate, flag, clr) in enumerate(((5, 1, 1), (0, 0, 0), (0, 1, 1), (0, 1, 2), (0, 1, 3))):
    def drop(m, a, clr=clr):
        n = m.state["drop"] = m.state.get("drop", 0) + 1
        if n >= clr:
            m.model.write(R0 + 672, b"\0")
        return 0
    l("sync_record_before.%d" % i, 0x242E0, bits=0, args=(R0,), patch=[patch_word(0x77FD4, gate)], init=[(R0 + 884, be(0x1111)), (R0 + 672, bytes([flag]))] + ps(0, 0, 0, 0), out=[(R0 + 672, 1)],
      stubs={0x31A1C: Stub(0x77, 2), 0x31A3C: Stub(0, 2), 0x48B20: Stub(drop, 3)}, note="a set gate word skips all; else the flag byte is waited on until it clears, then set to 1")
NAMES = (b"foo", b"bar", b"quux")
for i, (text, hit) in enumerate(((b"foo(1)", 0), (b"bar(x)", 1), (b"quux(y)", 2), (b"foo", None), (b"(x)", None), (b"baz(1)", None), (b"fo(1)", None), (b"foox(1)", None), (b"", None), (b"bar(", 1))):
    l("lookup_command.%d" % i, 0x34420, args=(BUF + 0x2000, 0x1111, 0x2222), init=[(BUF + 0x2000, text + b"\0")] + [(TXTL + 8 * n, NAMES[n] + b"\0") for n in range(3)] + ps(0, 0, 0, 0), real=(0x44BC4, 0x44A50),
      patch=[patch_word(0x7C420 + 12 * n + o, v) for n in range(3) for o, v in ((0, (TXTL + 8 * n) & 0xFFFFFFFF), (4, len(NAMES[n])), (8, HOOKP & 0xFFFFFFFF))] + [patch_word(0x7C420 + 36, 0)],
      stubs={0x0E14C: Stub(0x1234, 3)}, note="the text before the first bracket is matched, by length and bytes, against the table of three entries and the entry's handler runs")
for i, gate in enumerate((0, 1, 5)):
    l("write_parameter_block.%d" % i, 0x31928, bits=0, patch=[patch_word(0x556D0, gate)], init=[(0xFFFFFFFFA0001000, b"\xEE" * 0x30)], real=(0x3DD10,),
      out=[(0xFFFFFFFFA0001000, 48), (0xFFFFFFFFA0001800, 140), (0xFFFFFFFFA0001C00, 52)], note="a zero gate word skips the copies and the header; else the two tables and the 48-byte header are written")
POOLB, TAG = A8 + 0x7B00, 0xBEEFED


def blocks(first, marks):
    """Blocks of 0x40 bytes: word 0 the link to the next block, word 4 the tag of one in use or 0 for a free one."""
    return [x for n, m in enumerate(marks) for x in (at(first + 0x40 * n, first + 0x40 * (n + 1)), at(first + 0x40 * n + 4, m))]


for i, (hdr, marks) in enumerate(((POOLB, (TAG, 0, 0, TAG)), (POOLB, (TAG, TAG)), (POOLB, (TAG, 0, TAG)), (POOLB, (TAG, 0, 0, 0, 0, TAG)), (POOLB, (0x12345, 0, 0)), (A8 + 0x7AC8, (TAG, TAG)),
                                  (A8 + 0x7AD0, (TAG, TAG)), (A8 + 0x7EC8, (TAG, TAG)), (A8 + 0x7ED0, (TAG, TAG)))):
    l("free_block.%d" % i, 0x43038, bits=0, args=(hdr + 8,), patch=[patch_word(0x7F9F0, 0x400)], init=blocks(hdr, marks) + [word(0x74F8, 0x99)], out=[(hdr, 0x100), (A8 + 0x74F8, 4)], stubs={0x4323C: Stub(0, 3)},
      note="a block with the tag inside the pool is marked free and the free blocks after it are unlinked; any other pointer goes to 0x4323c")
l("free_block.null", 0x43038, bits=0, args=(0,), stubs={0x4323C: Stub(0, 3)}, note="a null pointer does nothing")
for i, (p, p44, p88, rs, p32) in enumerate(((0, 0, 0, [], 0), (R0, 0, 0, [], 0), (R0, 5, 0, [0, 0], 0), (R0, 5, HOOKP, [0, 0], 0), (R0, 5, HOOKP, [3, 0], 0), (R0, 5, HOOKP, [0, 4], 0), (R0, 5, 0, [0, 6], 7), (R0, 5, HOOKP, [1, 1], 7), (R0, 5, 0, [0, 0], 7))):
    l("finish_request.%d" % i, 0x1046C, init=[at(R0 + 44, p44), at(R0 + 88, p88), at(R0 + 48, HOOKP), at(R0 + 52, 0x77), at(R0 + 32, p32), at(R0 + 56, 0xEEEE), at(R0, 0xEEEE)] + ps(0, 0, 0, 0), out=[(R0, 4), (R0 + 56, 4)],
      stubs={0x0CE6C: Stub(p, 0), 0x0CE9C: Stub(0, 1), 0x0E14C: Stub(rs, 1)}, note="4 without a record or a word at +44; else two hooks and a result of 0, the word at +32 or 8")
for i, (r1, r2, r3) in enumerate(((0x1000, 0, 0), (17, 0x1000 | 142, 0), (17, 142, 0), (17, 0x1000, 0), (17, 5, 0), (142, 0, 0), (5, 0, 0), (0x1011, 0, 0), (0x1000 | 142, 0, 0))):
    l("poll_two_stages.%d" % i, 0x1F24C, args=(R0 + 0x400, R0), init=[at(R0 + 328, BLK), at(R0 + 332, BLK + 8), (BLK, b"\xEE" * 16), at(R0 + 0x400 + 24, 0xEEEE)] + ps(0, 0, 0, 0), out=[(BLK, 16), (R0 + 0x400 + 24, 4)],
      stubs={0x1F320: Stub([r1, r2, r3], 2)}, note="two bytes go to the device; the first poll's bit 12 or code 17 or 142 picks the result and the record's state word")
for i, (a, b, n, ra, rb) in enumerate(((0, 1, 0, [0], [0]), (0, 1, 0xFFFFFFFF, [2], [2]), (0, 1, 3, [0], [0]), (0, 1, 3, [2, 2, 0], [0, 0, 0]), (0, 1, 3, [0, 0, 0], [2, 0, 0]), (2, 3, 2, [2, 2, 2], [2, 2, 2]),
                                       (1, 0, 4, [0x80000002, 0, 0, 0], [0, 0, 0, 0]), (0, 1, 1, [1], [1]))):
    l("wait_while_busy.%d" % i, 0x03578, bits=0, args=(a, b, sx(n)), dev={0xFFFFFFFFBFB81000 + (a << 13): ra, 0xFFFFFFFFBFB81000 + (b << 13): rb}, stubs={0x10AB8: Stub(0, 1)},
      note="up to n polls of two registers with a delay of 1000 each time bit 1 of either is set")
for i, (gate, flags, h318, h316, w276, q76, n, r) in enumerate((
        (5, 0x11, 3, 3, BLK, 9, 1, 0), (0, 0x11, 3, 3, BLK, 9, 1, 0), (0, 0x01, 0, 3, BLK, 9, 1, 0), (0, 0x11, 3, 3, BLK, 9, 0, 0), (0, 0x11, 3, 3, BLK, 9, 0xFFFFFFFF, 0), (0, 0x11, 3, 3, BLK, 9, 1, 7),
        (0, 0x00, 0, 0, BLK, 9, 1, 0), (0, 0x00, 0, 0, BLK, 0, 1, 0), (0, 0x03, 0, 0, 0, 9, 1, 0), (0, 0x10, 0, 2, 0, 0, 5, 0))):
    l("step_record.%d" % i, 0x1DF08, bits=0, args=(R0, sx(n)), patch=[patch_word(0x77BA0, gate)], init=[(R0, bytes([flags])), at(R0 + 12, 0x99), (R0 + 316, h316.to_bytes(2, "big")), (R0 + 318, h318.to_bytes(2, "big")), at(R0 + 276, w276),
      at(R0 + 280, 0x55), at(BLK + 76, q76)] + ps(0, 0, 0, 0), out=[(R0, 16), (R0 + 276, 12), (R0 + 316, 4), (BLK + 76, 4)], stubs={0x1CE00: Stub(r, 1), 0x48B20: Stub(0, 1), 0x1DA78: Stub(0, 2)},
      note="a set gate word skips all; else one pending count, or the next queued entry, is consumed")
for i, (rs, gate) in enumerate((([0x55], 1), ([0xAA, 0xAA, 0x77], 1), ([0xAA, 0xAA, 0xAA, 0x01], 0), ([0xFFFFFFFF], 1), ([0xAA, 0xFFFFFFFF], 0), ([1], 0), ([3, 4, 5, 6, 7, 8, 9], 5))):
    l("reset_sequence_b.%d" % i, 0x214C8, patch=[patch_word(0x556D0, gate)], stubs={0x21A1C: Stub(0, 1), 0x21960: Stub(0, 0), 0x0C44C: Stub(0, 0), 0x217AC: Stub([sx(x) for x in rs] + [0] * 8, 2)},
      note="the reply is read until it is not 170; -1 gives 13; else seven more commands and 0x0c44c when the flash flag is set")
TREEL = [BLK + 0x100 * n for n in range(4)]
KID = {TREEL[0]: TREEL[1], TREEL[1]: TREEL[2], TREEL[2]: 0}
SIB = {TREEL[1]: TREEL[3], TREEL[2]: 0, TREEL[3]: 0}
for i, (k0, ents) in enumerate(((1, ((1, 1),)), (2, ((1, 1),)), (1, ((1, 1), (1, 2), (1, 1))), (2, ((1, 1), (1, 2), (1, 2))), (1, ()), (3, ((1, 3),)))):
    tab = [x for e in ents for x in (HOOKP & 0xFFFFFFFF, e[1], 0)] + [0, 0, 0]
    l("run_table_hooks.%d" % i, 0x2C694, bits=0, args=(k0, TREEL[0]), patch=[(0x55830, b"".join(be(x) for x in tab))], init=ps(0, 0, 0, 0),
      stubs={0x0E14C: Stub(0, 1), 0x2C204: Stub(lambda m, a: KID.get(a[0], 0), 1), 0x2C1F8: Stub(lambda m, a: SIB.get(a[0], 0), 1)},
      note="entries whose key at +4 matches have their routine run with the object, and are then run over the records below it")
for i, (rs, b6) in enumerate((([5], 6), ([0, 7], 6), ([0, 0], 6), ([0, 0], 5), ([0], 0), ([0, 9, 9], 6))):
    l("retry_command.%d" % i, 0x07B04, init=[word(0x0D28, BLK), (BLK, b"\xEE" * 24), (A8 + 0x0CB0, bytes([b6])), word(0x0CC0 + 44, 0x99), word(0x0CC0 + 48, 0x99), word(0x0CC0 + 16, 0x99)] + ps(0, 0, 0, 0),
      out=[(BLK, 24), (A8 + 0x0CC0, 64)], stubs={0x074BC: Stub([sx(x) for x in rs], 0)}, note="the command runs once; a zero result with the status byte at 6 runs it a second time")
for i, (p, i29, f30, f31, f33, tb) in enumerate(((0, 0, 0, 0, 0, 0), (R0, 0, 1, 2, 0x00, 0), (R0, 3, 1, 2, 0x08, 1), (R0, 3, 1, 2, 0x08, 9), (R0, 3, 1, 2, 0x88, 1), (R0, 3, 1, 2, 0x80, 1), (R0, 3, 1, 2, 0x88, 9), (R0, 7, 4, 3, 0x08, 4), (R0, 3, 1, 2, 0x01, 1), (R0, 3, 1, 2, 0x89, 1))):
    l("release_record.%d" % i, 0x1B494, bits=0, args=(p,), init=[(R0 + 29, bytes([i29, f30, f31])), (R0 + 33, bytes([f33])), at(R0 + 80, 0x1234), word(0x5AF0, BLK), (A8 + 0x2118, bytes([tb] * 16)),
      (BLK + 336 * i29 + 32 * f30 + 4 * f31 + 20, b"\xEE" * 4)] + ps(0, 0, 0, 0), out=[(A8 + 0x2118, 16), (BLK + 336 * i29 + 32 * f30 + 4 * f31 + 20, 4), (R0 + 33, 1)],
      stubs={0x1C3FC: Stub(0, 2), 0x48B20: Stub(0, 1), 0x2FE78: Stub(0, 1), 0x38D50: Stub(0, 1)}, note="a record in the table is detached: its slot byte and word are cleared and three clean-up routines run")

import scenarios_ip24_m  # noqa: E402,F401  (work package m registers its own scenarios)
import scenarios_ip24_n  # noqa: E402,F401  package n's scenarios register themselves
import scenarios_ip24_o  # noqa: E402,F401  (package o)
import scenarios_ip24_p  # noqa: E402,F401  (and of package p)
import scenarios_ip24_u  # noqa: E402,F401  (and of package u)
import scenarios_ip24_q  # noqa: E402,F401  (package q, which builds on package u's helpers)
import scenarios_ip24_y  # noqa: E402,F401  (and of package y)
import scenarios_ip24_z  # noqa: E402,F401  (package z: 25 leaf routines no slice runs)
