"""Scenarios for work package m of the Indy and Indigo2 PROM rebuild (docs/research/specs/spec-ip24prom-m.md): 25 routines,
one group per routine, driving the paths no slice runs. Registered by the one import at the end of scenarios_ip24.py."""
from harness import Scenario, Stub
from scenarios_ip24 import A8, PBUS_REG, BLK, BUF, HOOKP, R0, R32, RAMJ, add, at, be, patch_word, ps, sx, word

DEV = 0xFFFFFFFFBFB70000                             # a device window: not RAM, so reads come from `dev`
HOOK = HOOKP & 0xFFFFFFFF                            # a stubbed routine's address as a loaded word
HOOKOFF = 0x0E14C
KSEG0RAM = [(0xFFFFFFFF88740000, 0xFFFFFFFF88800000)]


def m(name, off, bits=R32, **kw):
    return add(Scenario(name="m.%s" % name, function=off, ret_bits=bits, ram=kw.pop("ram", RAMJ), **kw))


# 0x0b000: the inverse of bit 0 of the peripheral bus register
for i, v in enumerate((0, 1, 2, 3, 0xFFFFFFFE, 0xFFFFFFFF)):
    m("pbus_bit_clear.%d" % i, 0x0B000, dev={PBUS_REG: v}, note="1 when bit 0 of the register is clear, else 0")

# 0x00828: caches invalidated, the top of memory zeroed, caches invalidated again; ends in the next routine
for i, cfg in enumerate((0, 0x20000, 0x20000 | 0x40 | 0x200, 0x20000 | 0x1C0 | 0xE00, 0x20000 | 0x80 | 0x400)):
    m("clear_ram.%d" % i, 0x00828, bits=0, ram=RAMJ + KSEG0RAM, cp0={(16, 0): cfg}, budget=600000, stubs={0x009D4: Stub(0, 0, stop=True)},
      out=[(0xFFFFFFFF88740000, 64), (0xFFFFFFFF887FFFC0, 64)], init=[(0xFFFFFFFF88740000, b"\xEE" * 64), (0xFFFFFFFF887FFFC0, b"\xEE" * 64)],
      note="the Config secondary-cache bit picks one cache sweep or two sized from Config, around the zeroing")

# 0x00b58: nine device words
m("init_channels", 0x00B58, bits=0, note="one word of 1, then 0x20 into eight words 0x2000 apart")

# 0x04df0: three nibbles of a word, each counted unless 0 or 0xf and named by its bits unless the argument is set
for i, (w, q) in enumerate(((0, 0), (0xFFFF, 0), (0x1234, 0), (0x1234, 1), (0x8421, 0), (0x0F0F, 0), (0xA5C3, 0), (0xF1F8, 0), (0x4F00, 0), (0x2480, 1))):
    m("report_bank_nibbles.%d" % i, 0x04DF0, args=(q,), init=[(0xFFFFFFFFA87C7AD4, be(w << 16 | 0x5A5A))], stubs={0x3CAC0: Stub(0, 2)},
      note="a nibble of 0 or 15 is skipped, others counted, and each of bits 12 to 15 gets its own call unless the argument is set")

# 0x07270: a key code's name
for c in (0, 3, 27, 29, 59, 60, 1, 0x41, 0xFF, 0x103, 28, 61):
    m("key_name.%02x" % c, 0x07270, args=(c,), init=[(A8 + 0xD30, b"\xEE" * 16)], out=[(A8 + 0xD30, 16)], stubs={0x3CE24: Stub(0, 2)},
      note="six codes name constant strings, any other is formatted into the buffer at 0xa8740d30")

# 0x0cbc8: control request on a record
CB = BLK + 0x100
OUTP = BLK + 0x300
for i, (r, flags, op, v, w4) in enumerate(((0, 0, 0x6601, 0, 0), (1, 0, 0x6601, 0, 0), (1, 4, 0x6601, 0, 0), (1, 0, 0x6601, 1, 0), (1, 4, 0x6601, 1, 0), (1, 5, 0x6601, 0, 0),
                                           (1, 1, 0x7409, OUTP, 0x14), (1, 1, 0x7409, OUTP, 0x15), (1, 1, 0x740A, 0x77, 0), (1, 1, 0x740B, 0, 0), (1, 1, 0x740B, 5, 0),
                                           (1, 1, 0x740C, OUTP, 0), (1, 1, 0x1234, 9, 0), (1, 1, 0x6602, 0x4321, 0))):
    m("control_request.%d" % i, 0x0CBC8, args=(0x55, op, v), init=[at(BLK + 44, flags), at(BLK + 48, HOOK), at(BLK + 52, CB), at(CB + 4, w4), (OUTP, b"\xEE" * 4),
      word(0xDCC, 0x1111), word(0x5DD4, 0x2222)] + ps(0, 0, 0, 0), out=[(BLK, 64), (OUTP, 4), (A8 + 0xDCC, 4), (A8 + 0x5DD4, 4)],
      stubs={0x0CE6C: Stub(BLK if r else 0, 1), 0x0CEF0: Stub(0x77, 1), HOOKOFF: Stub(5, 1)}, note="one record control code per case, and the default one calls the record's routine")

# 0x0d220: one channel record
for i, (ret, e40, e44) in enumerate(((0, 0x1111, 0x2222), (1, 0x3333, 0x4444), (7, 0xFFFFFFFF, 0))):
    m("init_channel_table.%d" % i, 0x0D220, bits=0, init=[word(0xE40, e40), word(0xE44, e44), (A8 + 0xE48, b"\xEE" * 512)], out=[(A8 + 0xE40, 8 + 512)],
      stubs={0x0BCF8: Stub(ret, 0), 0x0D348: Stub(0, 0)}, note="the record is filled with a counter run; the index the first routine names gets the pair at 0xa8740e40")


def req(r, flags, f88=0, f24=0, f20=0, f16=0, f12=0, f32=0, f28=0xAA):
    return [at(r + 44, flags), at(r + 88, f88), at(r + 48, HOOK), at(r + 52, 0x9876), at(r + 24, f24), at(r + 20, f20), at(r + 16, f16), at(r + 12, f12), at(r + 32, f32),
            at(r + 28, f28), at(BUF + 0x300, 0xEEEEEEEE)] + ps(0, 0, 0, 0)


RQOUT = [(BLK, 128), (BUF + 0x300, 4)]
# 0x1030c: start a read request
for i, (r, flags, f88, f24, f20, cb, f32) in enumerate((
        (0, 0, 0, 0, 0, 0, 0), (1, 0, 0, 0, 0, 0, 0), (1, 0x400, 0, 0, 0, 0, 0), (1, 0x402, 0, 0, 0, 0, 0), (1, 0x2, HOOK, 0, 0, 0, 0), (1, 0x2, HOOK, 0, 0, 5, 0),
        (1, 0x2, HOOK, 0, 0, 5, 9), (1, 0x2, 0, 0x10, 3, 0, 0), (1, 0x22, 0, 0x200, 0, 0, 0), (1, 0x22, 0, 0x1FF, 0, 0, 0), (1, 0x22, 0, 0, 0x55, 0, 0),
        (1, 0x2, 0, 0x12345678, 3, 7, 0), (1, 0x2, 0, 0x12345678, 3, 7, 4))):
    m("start_read_request.%d" % i, 0x1030C, args=(0x55, 0x1234, 0x5678, BUF + 0x300), init=req(BLK, flags, f88, f24, f20, 0x9999, 0, f32), out=RQOUT,
      stubs={0x0CE6C: Stub(BLK if r else 0, 1), 0x0CCF4: Stub(0, 0), HOOKOFF: Stub(cb, 1), 0x3CAC0: Stub(0, 2), 0x449E8: Stub(0, 2)},
      note="the record's state bits gate it; its own routine or a second one runs it, and the result goes to the output word")

# 0x1053c: set or add to a 64-bit counter
PAIR = BLK + 0x300
for i, (r, f44, mode, p, c) in enumerate(((0, 0, 0, (1, 2), (3, 4)), (1, 0, 0, (1, 2), (3, 4)), (1, 1, 0, (1, 2), (3, 4)), (1, 1, 0, (0xFFFFFFFF, 2), (3, 4)), (1, 1, 1, (1, 0xFFFFFFFF), (3, 4)),
                                         (1, 1, 1, (0x7FFFFFFF, 5), (0x7FFFFFFF, 6)), (1, 1, 1, (0, 1), (0, 2)), (1, 1, 1, (0xFFFFFFFF, 0xFFFFFFF0), (0, 5)), (1, 1, 2, (1, 2), (3, 4)),
                                         (1, 1, 7, (1, 2), (3, 4)))):
    m("adjust_counter.%d" % i, 0x1053C, args=(0x55, PAIR, mode), init=[at(BLK + 44, f44), at(BLK + 20, c[0]), at(BLK + 24, c[1]), at(PAIR, p[0]), at(PAIR + 4, p[1])] + ps(0, 0, 0, 0),
      out=[(BLK + 16, 16), (PAIR, 8)], stubs={0x0CE6C: Stub(BLK if r else 0, 1)}, real=(0x44940,), note="mode 0 sets and mode 1 adds, kept unless the high word is negative; the pair is read back")

# 0x107b4: start a write request
for i, (r, flags, f88, cb, f32) in enumerate(((0, 0, 0, 0, 0), (1, 0, 0, 0, 0), (1, 1, 0, 0, 0), (1, 0x401, 0, 0, 0), (1, 1, HOOK, 0, 0), (1, 1, HOOK, 3, 0), (1, 1, HOOK, 3, 11),
                                              (1, 1, 0, 0, 0), (1, 1, 0, 6, 12), (1, 1, 0, 6, 0))):
    m("start_write_request.%d" % i, 0x107B4, args=(0x55,), init=req(BLK, flags, f88, 0x1400, 5, 0x9999, 0, f32), out=[(BLK, 128)],
      stubs={0x0CE6C: Stub(BLK if r else 0, 1), 0x0CCF4: Stub(0, 0), HOOKOFF: Stub(cb, 1)}, note="as the read request, without the print path or the counter")

# 0x10b90: a record's value
for i, (p, tag, val) in enumerate(((0, 0, 0), (R0, 0x4B45565E, 0x1234), (R0, 0x4B45565F, 0x1234), (R0, 0, 0x77), (R0, 0x4B45565E, 0))):
    m("record_value.%d" % i, 0x10B90, args=(p,), init=[at(R0 + 12, tag), at(R0 + 16, val), word(0x16E0, 0x6666)],
      note="a null record gives the word at 0xa87416e0, a tagged one its +16 word, any other 0")

# 0x10d40: return a page range to the list and merge the free runs
def node(n, kind, start, ln, nxt):
    b = BLK + 0x40 * n
    return [at(b, kind), at(b + 4, start), at(b + 8, ln), at(b + 16, BLK + 0x40 * nxt if nxt is not None else 0)]


LISTS = {
    "empty": ([], 0), "one": (node(0, 1, 0x10, 0x10, None), 0),
    "three": (node(0, 1, 0x10, 0x10, 1) + node(1, 2, 0x20, 0x10, 2) + node(2, 1, 0x30, 0x10, None), 0),
    "runs": (node(0, 3, 0x10, 0x10, 1) + node(1, 3, 0x20, 0x10, 2) + node(2, 3, 0x30, 0x10, 3) + node(3, 1, 0x40, 0x10, None), 0),
    "tail": (node(0, 1, 0x10, 0x10, 1) + node(1, 1, 0x20, 0x10, 2) + node(2, 3, 0x30, 0x10, 3) + node(3, 3, 0x40, 0x10, None), 0),
}
for i, (name, page) in enumerate((("empty", 0x12), ("one", 0x05), ("one", 0x10), ("one", 0x1F), ("one", 0x20), ("three", 0x25), ("three", 0x30), ("three", 0x3F), ("three", 0x40),
                                  ("runs", 0x12), ("runs", 0x45), ("tail", 0x15), ("tail", 0x35), ("tail", 0x20), ("runs", 0x2F))):
    ln, _ = LISTS[name]
    m("free_page_region.%d" % i, 0x10D40, args=(page,), init=[word(0x16E0, BLK if ln else 0)] + ln + ps(0, 0, 0, 0), out=[(BLK, 0x100), (A8 + 0x16E0, 4)],
      stubs={0x3CAC0: Stub(0, 2), 0x43038: Stub(0, 1)}, note="the first node holding the page is marked 3 and every run of nodes of that kind is merged; no node gives 1")

# 0x13044: eight characters of a string folded through two tables into 16 bytes
for i, s in enumerate((b"", b"a", b"abcdefgh", b"abcdefghij", b"ABCDEFG", b"\xff\x80\x7f\x01x", b"12345678", b"pass\0word")):
    m("encode_key.%d" % i, 0x13044, args=(BUF + 0x100, BUF + 0x800), init=[(BUF + 0x100, s + b"\0"), (BUF + 0x800, b"\xEE" * 32)], out=[(BUF + 0x800, 32)],
      note="at most eight characters are used; the output is 16 bytes of nibble sums and a cleared 17th")

# 0x135d0: the handler tables
for i, tab in enumerate((BUF + 0x1000, BUF + 0x2000)):
    m("init_handler_tables.%d" % i, 0x135D0, bits=0, patch=[patch_word(0x718E4, tab)], init=[(A8 + 0x17B0, b"\xEE" * 96), (tab, bytes(range(80)))] +
      [at(tab + k, 0x10 * i + k) for k in (24, 40, 56, 72)], out=[(A8 + 0x17B0, 96), (tab, 80)], note="eighteen routine pointers stored, then bit 1 of four words of the table")

# 0x16340: constants, and one byte stored; runs on into 0x16378
for i, a1 in enumerate((BUF + 0x500, BUF + 0x540)):
    m("load_constants.%d" % i, 0x16340, bits=0, args=(0x11, a1), init=[(a1 + 54, b"\xEE")], out=[(a1 + 48, 16)], stubs={0x16378: Stub(0, 4, stop=True)},
      note="a byte of 1 at +54 and the pattern constants held in registers for the routine that follows")

# 0x17520: position in a zero-terminated word table
for i, (tab, key) in enumerate((([], 5), ([5], 5), ([5, 6, 7], 7), ([5, 6, 7], 6), ([5, 6, 7], 9), ([0x80000000, 3], 0x80000000), ([1, 2, 3, 4, 5, 6], 6), ([0, 7], 0))):
    m("table_index.%d" % i, 0x17520, args=(key,), patch=[(0x77B10, b"".join(be(x) for x in tab + [0]))], note="the index of the key, 0 when it is missing")


def busy(*vals):
    return list(vals) + [0]


# 0x187d0: a 256-entry ramp, waiting on a status bit every sixteenth
for i, st in enumerate(([0], busy(0x10), busy(0x10, 0x10, 0x10), busy(0, 0x10, 0, 0x10, 0x10), busy(*[0x10] * 8), busy(0x1F, 0x0F, 0x10), [0x10] * 1 + [0] * 40)):
    m("load_gray_ramp.%d" % i, 0x187D0, args=(DEV,), dev={DEV + 4924: st}, budget=400000, note="the status bit at 4924 is read before every sixteenth word and waited out")

# 0x18a9c: a run of halfwords
HW = b"".join((0x1111 * k & 0xFFFF).to_bytes(2, "big") for k in range(1, 40))
for i, (n, v, st) in enumerate(((0, 0, [0]), (1, 0x1234, [0]), (2, 0xFFFFF, busy(0x10)), (16, 7, busy(0x10, 0x10)), (17, 7, [0]), (17, 7, busy(0x10, 0, 0x10, 0x10)),
                                (33, 0x80, busy(0, 0, 0, 0x10)), (3, 9, busy(0x10, 0x10, 0x10, 0x10)))):
    m("load_halfwords.%d" % i, 0x18A9C, args=(DEV, BUF + 0x300, v, n), init=[(BUF + 0x300, HW)], dev={DEV + 4924: st}, note="n halfwords go to the data port, with a status wait at the start and every sixteenth")

# 0x18ddc: write and read back a pattern in the register file
for i, (rb, st, p) in enumerate(((0x0ABCDEF, [0], BUF + 0x300), (0xFABCDEF, [0], BUF + 0x300), (0x0ABCDEE, [0], BUF + 0x300), (0, [0], BUF + 0x300),
                                 (0x0ABCDEF, busy(8, 8), BUF + 0x300), (0x1ABCDEF, busy(8, 0, 8, 8), BUF + 0x300), (0x0ABCDEF, busy(8, 8, 8, 8, 8, 8), BUF + 0x340), (0x0ABCDEF, [8, 0] * 5, BUF + 0x300))):
    m("probe_register_file.%d" % i, 0x18DDC, args=(DEV, p), dev={DEV + 4924: st, DEV + 2608: rb}, init=[(p + 46, b"\xEE"), word(0x1A14, 0x3C3C)] + ps(0, 0, 0, 0), out=[(p + 40, 8)],
      stubs={0x10AB8: Stub(0, 1)}, note="the pattern read back equal in its low 28 bits stores 24, any other 8; the status bit is waited out between steps")

# 0x19c54: the port's state block and its two bridge words
for i, (r, b) in enumerate(((0, 0), (1, 0), (0, 5), (1, 0x100), (1, 0xAB))):
    m("init_port_state.%d" % i, 0x19C54, init=[word(0x1A98, 0x7777), word(0x20E0, 0x8888), word(0x20E4, 0x9999)], out=[(A8 + 0x1A98, 4), (A8 + 0x20E0, 8)],
      dev={0xFFFFFFFFBFBD4000: b}, stubs={0x3DF58: Stub(0, 2), 0x19FA0: Stub(0, 0), 0x0C500: Stub(r, 0)}, note="the second routine's result picks the bridge words; a zero byte at the block loads three more words")

# 0x1cd90: a code's level
for c in (0, 1, 25, 26, 38, 39, 49, 50, 51, 74, 75, 100, 175, 176, 177, 255, 0x1A5, 0x131):
    m("level_for_code.%d" % c, 0x1CD90, args=(c,), note="0 from 176 up, 10, 11 or 12 below 50, else (code + 24) / 25")

# 0x1ce84, 0x1d98c: a pending count and an index/data pair
for i, h in enumerate((0, 1, 0xFFFF, 0x7FFF)):
    m("bump_pending.%d" % i, 0x1CE84, bits=0, args=(R0,), init=[(R0 + 318, h.to_bytes(2, "big")), at(R0 + 320, 0x4242)], out=[(R0 + 316, 8)],
      stubs={0x1DF08: Stub(0, 2), 0x48B20: Stub(0, 3)}, note="the halfword at +318 grows by one, then the queue step and the free run")
for i, v in enumerate((0, 8, 0xFF, 0x1FF)):
    m("write_index_pair.%d" % i, 0x1D98C, bits=0, args=(R0, v), init=[at(R0 + 328, BUF + 0x600), at(R0 + 332, BUF + 0x610), at(R0 + 12, BUF + 0x620), (BUF + 0x620 + 36, bytes([0x5A + i])),
      (BUF + 0x600, b"\xEE" * 4), (BUF + 0x610, b"\xEE" * 4)] + ps(0, 0, 0, 0), out=[(BUF + 0x600, 4), (BUF + 0x610, 4)], note="three index and data byte pairs through two port pointers")

# 0x1dde4: queue a request on a channel
GATE = 0x77BA0
QW = BLK + 0x200


def clear_flags(m_, a):
    m_.model.write(R0, b"\0")
    return 0


def feed(m_, a):
    m_.model.write(QW + 12, be(0x1234))
    return 0


for i, (flag, f0, gate, q12, w280, st) in enumerate((
        (2, 0x11, 0, 5, 0, None), (2, 0x11, 0, 5, BLK, None), (0, 0x01, 0, 5, 0, None), (0, 0x11, 0, 5, BLK, None), (2, 0x10, 0, 5, 0, None), (2, 0x11, 3, 5, 0, None),
        (0, 0x00, 0, 5, 0, None), (0, 0x11, 0, 0, 0, clear_flags), (0, 0x11, 0, 0, 0, feed), (2, 0x11, 0, 0, 0, feed))):
    m("queue_request.%d" % i, 0x1DDE4, args=(R0, QW, flag), patch=[patch_word(GATE, gate)], budget=20000,
      init=[(R0, bytes([f0])), at(R0 + 12, 0x99), at(R0 + 276, 0x55), at(R0 + 280, w280), at(R0 + 320, 0x4242), (R0 + 316, b"\0\3"), at(QW + 12, q12), at(QW + 76, 0x66), at(BLK + 76, 0x77)] + ps(0, 0, 0, 0),
      out=[(R0, 16), (R0 + 276, 12), (R0 + 316, 2), (QW + 76, 4), (BLK + 76, 4)], stubs={0x48B20: Stub(st if st else 0, 3)},
      note="a free slot queues the request and returns 0; a waiting request counts and polls again; a gate word or clear flags take it directly")

# 0x1dfe0: finish a request
FRQ = BLK + 0x400
for i, (flag, f33, state, gate, f68, cb, f35, f28, f40) in enumerate((
        (0, 0, 0, 0, 0, 0, 0, 0, 0), (1, 0, 0, 0, 0, 0, 0, 0, 0), (0, 1, 0, 0, 0, 0, 0, 0, 0), (1, 0x41, 0, 0, 0, 0, 0, 0, 0), (1, 0xFF, 3, 0, 0, 0, 0, 0, 0),
        (0, 0xFF, 4, 0, 0, 0, 0, 0, 0), (0, 1, 0, 0, 0, HOOK, 2, 0, 0), (0, 1, 0, 0, 0x88, HOOK, 2, 1, 0), (0, 1, 0, 1, 0x88, HOOK, 2, 0, 0), (0, 1, 0, 2, 0x88, 0, 0, 0, 0),
        (1, 1, 3, 0, 0x88, 0, 1, 0, 0x99), (0, 1, 4, 0, 0, HOOK, 9, 0, 0x99))):
    m("finish_request.%d" % i, 0x1DFE0, args=(R0, FRQ, flag), patch=[patch_word(GATE, gate)], budget=20000,
      init=[(FRQ + 33, bytes([f33])), at(FRQ + 24, state), (FRQ + 29, b"\x07\x08"), (FRQ + 28, bytes([f28])), (FRQ + 35, bytes([f35])), at(FRQ + 68, f68), at(FRQ + 12, cb), at(FRQ + 8, R0), at(FRQ + 40, f40),
            at(FRQ + 76, 0x1111), at(R0 + 56, 0x2222)] + ps(0, 0, 0, 0), out=[(FRQ + 24, 64), (R0 + 56, 4)],
      stubs={0x1DF08: Stub(0, 2), 0x48B20: Stub(0, 3), 0x48B40: Stub(0, 4), HOOKOFF: Stub(0, 1)}, note="the finish clears the request's bits, prints for two states and hands it to its routine or a free run")
