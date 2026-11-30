"""Scenarios for package n of the Indy and Indigo2 PROM rebuild (`run.py --machine ip24`): 25 leaf routines of slice 2's call closure.

Registered by one import at the end of scenarios_ip24.py. Inputs are drawn from seeds (`seeded`), so a scenario reproduces from its name."""
from harness import Scenario, Stub
from scenarios_ip24 import (A8, ARGPOOL, BLK, BUF, R0, R32, RAMJ, STUBP, add, be, patch_word, ps, seeded, sx, word)

K1B = 0xFFFFFFFFBFBD9847                            # a status byte device
K1D = 0xFFFFFFFFBFBD9843                            # a data byte device
DEVB = 0xFFFFFFFFBF000000                           # a device window base for the routines that take one
RAMN = RAMJ + [(BLK + 0x1000, BLK + 0x3000)]


def put(m, addr, v):
    m.model.write(addr, be(v & 0xFFFFFFFF))
    return 0


def pick(r, *c):
    return r.choice(c)


# 0x1f320, 0x1f64c: the two-register channel
def channel_init(r):
    return [(R0 + 328, be(K1B & 0xFFFFFFFF)), (R0 + 332, be(K1D & 0xFFFFFFFF))]


seeded("n.poll_channel_reply", 0x1F320, tuple(range(24)), args=lambda r: (R0, pick(r, 0, 1, 2, 8, 16, 40, 100)), init=channel_init, callees=(0x10AB8, 0x1F230), nargs={0x10AB8: 1, 0x1F230: 1},
       picks={0x1F230: (0, 1, 0, 5)}, ram=RAMN, out=[(R0 + 320, 16)])
seeded("n.send_channel_byte", 0x1F64C, tuple(range(16)), args=lambda r: (R0, pick(r, 0, 0x41, 0x1FF, 0xFFFFFFFF)), init=channel_init, callees=(0x1F230,), nargs={0x1F230: 1},
       picks={0x1F230: (0, 1, 1, 0)}, ram=RAMN)

# 0x1ffdc: the first of seven table words above the argument, as a signed compare
TBL = [0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 0x4000]
for i, a in enumerate((0, 0x10, 0x11, 0x3F, 0x4000, 0x3FFF, 0x5000, 0xFFFFFFFF, 0x80000000, 0x7FFFFFFF)):
    add(Scenario(name="n.first_word_above.%d" % i, function=0x1FFDC, args=(sx(a),), ret_bits=R32, patch=[patch_word(0x77DB0, 0x1234)] + [patch_word(0x77DB4 + 4 * k, v) for k, v in enumerate(TBL)],
                 note="the first of seven words above the argument; the word before the table when none is"))
add(Scenario(name="n.first_word_above.signed", function=0x1FFDC, args=(0xFFFFFFFF,), ret_bits=R32, patch=[patch_word(0x77DB0, 0x1234)] + [patch_word(0x77DB4 + 4 * k, 0xFFFFFFF0 + k) for k in range(7)],
             note="negative table words compare signed"))


# 0x20298: send a byte through a port record
for seed in range(12):
    i = seed & 1
    rec = A8 + 0x21E0 + 1052 * i

    def clear(m, a, rec=rec):
        return put(m, rec + 4, 0)
    seeded("n.send_port_byte.%d" % seed, 0x20298, (seed,), args=lambda r, i=i: (pick(r, 0, 0x41, 0x1FF), i), init=[(rec + 4, be((0, 2, 3)[seed % 3])), (rec + 1040, be(K1B & 0xFFFFFFFF)), (rec + 1044, be(K1D & 0xFFFFFFFF))],
           callees=(0x48B20, 0x10AB8), nargs={0x48B20: 1, 0x10AB8: 1}, stubs={0x0CCF4: Stub(clear, 0)}, ram=RAMN, ret_bits=0, out=[(rec, 16), (rec + 1040, 12)])

# 0x20d5c
for i, (kind, tag, w30) in enumerate((k, t, w) for k in (1, 2, 0) for t in (0x7402, 0x740D, 0x1234) for w in (0, 2, 3)):
    def clear30(m, a):
        return put(m, A8 + 0x2A30, 0)
    add(Scenario(name="n.port_command.%d" % i, function=0x20D5C, args=(R0, kind), ret_bits=R32, ram=RAMN, init=[word(0x2A30, w30), word(0x2A34, 0x77), word(0x2A38, 0x78), (R0 + 12, be(tag)), (R0 + 32, be(0xEEEE))] + ps(0, 0),
                 out=[(R0 + 32, 4), (A8 + 0x2A30, 12)], stubs={0x0CCF4: Stub(clear30, 0)}, note="kind 1 with one of two tags sets pointer words or waits out the busy word; anything else is error 7"))


# 0x21094: key code to string
def key_init(r):
    out = [word(0x2F64, r.choice((0xF0, 0x41, 0))), word(0x2E44, r.choice((0, 0x8, 0x10, 0x18, 0x20, 0x40, 0x60, 0x100, 0x180, 0x1, 0x2, 0x2, 0x3, 0x82, r.getrandbits(32)))),
           word(0x2E48, r.choice((0, 1, r.getrandbits(32))))]
    out += [(A8 + 0x2E58 + 2 * c, (r.randrange(0, 71)).to_bytes(2, "big")) for c in range(134)]
    out += [(BLK + 0x500 + 0x10 * j, b"abc%d\0" % j) for j in range(8)]
    return out + [(BLK, b"\xEE" * 40)]


# the stock table has no entry with flag bit 0, 4 or 5, so ten synthetic entries after it (index 61 on) reach those branches
SYN = [(0x00, f, [BLK + 0x500 + 0x10 * ((j + k) % 8) for k in range(4)]) for j, f in enumerate((0x01, 0x11, 0x21, 0x03, 0x12, 0x22, 0x13, 0x33, 0x10, 0x20))]
SYNP = [(0x7C64C + 20 * (61 + j), (0).to_bytes(2, "big") + f.to_bytes(2, "big") + b"".join((p & 0xFFFFFFFF).to_bytes(4, "big") for p in ptrs)) for j, (_, f, ptrs) in enumerate(SYN)]
seeded("n.translate_key", 0x21094, tuple(range(250)), patch=SYNP, args=lambda r: (pick(r, 0xF0, 0, 1, 5, 0x20, 0x41, 0x84, 0x85, 100, r.randrange(133)), BLK), init=key_init, callees=(0x216D0,), nargs={0x216D0: 0}, ram=RAMN,
       out=[(BLK, 40), (A8 + 0x2E44, 8), (A8 + 0x2F64, 4)])


# 0x21324: an escape sequence replaced by a looked-up string
def esc_init(r):
    seq = bytes([r.choice((27, 27, 27, 1)), r.choice((91, 91, 90)), r.randrange(0x41, 0x5B), r.randrange(0x30, 0x40), r.randrange(0x30, 0x40), r.choice((113, 113, 114)), 0x41, 0x42])
    return [(BLK, seq), (BLK + 0x100, b"found!\0"), (BLK + 0x180, b"x" * 40 + b"\0"), (BLK + 0x300, b"\xEE" * 8)]


seeded("n.expand_escape_key", 0x21324, tuple(range(24)), args=lambda r: (BLK, pick(r, 6, 6, 6, 5), pick(r, 3, 5, 6, 7, 100)), init=esc_init, callees=(0x3E400,), real=(0x441D0,), nargs={0x3E400: 1},
       picks={0x3E400: (0, BLK + 0x100, BLK + 0x180)}, ram=RAMN, out=[(BLK, 16)])

# 0x217ac: a command and its reply byte
seeded("n.read_port_reply", 0x217AC, tuple(range(40)), args=lambda r: (pick(r, 0, 1, 2, 3), pick(r, 0, 0x41, 0xFF)), callees=(0x21930, 0x21718, 0x10AB8), nargs={0x21930: 0, 0x21718: 0, 0x10AB8: 1}, ram=RAMN, budget=2000000)


# 0x22a60: a port's counts
def counts_init(r):
    out = []
    for idx in range(3):
        for sub in range(4):
            out.append(word(0x2F90 + 4 * (idx * 8 + sub), BLK + 0x400 + 0x400 * ((idx * 4 + sub) % 3) if r.random() < 0.7 else 0))
    for k in range(3):
        base = BLK + 0x400 + 0x400 * k
        out += [(base + 836 + 2 * n, r.choice((0, 1, 2, 0xFFFF, r.getrandbits(16))).to_bytes(2, "big")) for n in range(8)]
        out += [(base + 848 + 2 * n, r.choice((0, 1, 2, 5)).to_bytes(2, "big")) for n in range(16)]
    return out + [word(0x0DC0, 0x99)]


seeded("n.update_port_counts", 0x22A60, tuple(range(40)), args=lambda r: (r.randrange(3) << 9 | r.randrange(4) << 5 | r.randrange(16), 0x77, pick(r, 4, 4, 0, 1, 2, 3)),
       init=counts_init, callees=(0x48B20, 0x2478C, 0x223B8, 0x225FC), nargs={0x48B20: 2, 0x2478C: 1, 0x223B8: 2, 0x225FC: 1}, picks={0x2478C: (0, 1)}, ram=RAMN,
       out=[(A8 + 0x0DC0, 4)] + [(BLK + 0x400 + 0x400 * k + 836, 40) for k in range(3)])


# 0x23f50: a status record printed in words
def sense_init(r):
    rec = bytearray(r.getrandbits(8) for _ in range(24))
    rec[0] = pick(r, 0x70, 0xF0, 0xF1, 0x71, 0x31, 0xF0)
    rec[2] = pick(r, 0, 1, 2, 6, 0x21, 0x26, 0x20 | r.randrange(1, 16), r.randrange(1, 16))
    rec[12] = pick(r, 4, 41, 25, 137, 0, 1, 7, 100, 101, 255, r.randrange(256))
    rec[13] = pick(r, 0, 5)
    rec[15] = pick(r, 0, 0x40, 0x80, 0xC0, 0x88, 0xC8, 0x8F, 0x08)
    info = rec[3] << 24 | rec[6] | rec[4] << 16 | rec[5] << 8
    words = [info if r.random() < 0.5 else r.choice((0, 1, 0x100, info + 1)) for _ in range(64)]
    return [(BLK, bytes(rec)), (R0 + 900, be(BLK + 0x200)), (BLK + 0x200, bytes([r.choice((0, 5, 5))]))] + [(R0 + 316 + 4 * k, be(w)) for k, w in enumerate(words)]


seeded("n.report_sense", 0x23F50, tuple(range(150)), args=lambda r: (R0, BLK, pick(r, 0, 1, 2, 0x20, 0x41, 0x200, 0x2E0, 0x3C5)), init=sense_init, callees=(0x246C0, 0x3CE24, 0x48B40), nargs={0x246C0: 3, 0x3CE24: 3, 0x48B40: 4},
       picks={0x246C0: (0,), 0x48B40: (0,), 0x3CE24: (0,)}, ram=RAMN, out=[(A8 + 0x3490, 0x80)], budget=500000)

# 0x2485c: two caller slots
for i, (a, b) in enumerate(((0, 0), (1, 2), (0xFFFFFFFF, 0x80000000), (0x1234, 0xABCD))):
    add(Scenario(name="n.store_two_args.%d" % i, function=0x2485C, args=(a, b), ret_bits=R32, note="a0 and a1 stored at 0(sp) and 4(sp), 1 returned"))


# 0x30088: a descriptor list for a range
def pages_init(r):
    return [(R0 + 12, be(r.choice((1, 2, 3, 6, 40)))), (R0 + 16, be(r.choice((0, 1, 5)))), (R0 + 20, be(BLK + 0x800)), (R0 + 8, be(0x99)), (BLK + 0x800, b"\xEE" * 0x300),
            word(0, 0)] + [(0xFFFFFFFFA87C7AF0, be(r.choice((0, 0, 1))))]


seeded("n.build_page_list", 0x30088, tuple(range(48)), args=lambda r: (R0, pick(r, 0x1000, 0x1004, 0x1FFC, 0x2000, 0x2800, 0x20001000, 0x3001, 0x1ABC, 0xFFC, 0xFFFFF000, 0x7FF00800, 0x2000FFC), pick(r, 0, 1, 0x10, 0xFFF, 0x1000, 0x1001, 0x2000, 0x2FFF, 0x5000, 0x12345)),
       init=pages_init, callees=(0x0E14C,), nargs={0x0E14C: 2}, ram=RAMN, out=[(R0 + 8, 16), (BLK + 0x800, 0x300)])

# 0x318f8: the fill of a ring
for i, (p, q) in enumerate(((0, 0), (5, 3), (3, 5), (0, 1), (0x80000000, 1), (1, 0x80000000), (0x7FFFFFFF, 0xFFFFFFFF), (0x400, 0), (0xFFFFFFFF, 0))):
    add(Scenario(name="n.ring_count.%d" % i, function=0x318F8, args=(R0,), ret_bits=R32, ram=RAMN, init=[(R0 + 4, be(p)), (R0 + 8, be(q))], note="the difference of the two indices, plus 1024 when negative"))


# 0x33930, 0x33a20: the list at 0xa8746520
def nodes_init(r, names=False):
    out = [word(0x6520, BLK + 0x600)]
    for k in range(3):
        n = BLK + 0x600 + 0x40 * k
        out += [(n, be(HOOK)), (n + 4, be(r.choice((0x1, 0x11, 0x20, 0x24, 0x50, 0x4, 0xFFFFFFFF)))), (n + 28, be(n + 0x40 if k < 2 else 0))]
        if names:
            out += [(n + 8, r.choice((b"foo", b"bar", b"foo", b"fo", b"quux")) + b"\0\0\0")]
    return out


HOOK = STUBP & 0xFFFFFFFF


def find_handler_init(r):
    return nodes_init(r) + [(R0 + 52, be(BLK + 0x500)), (BLK + 0x500 + 4, be(r.choice(tuple(range(12, 40)) + (0, 0xFFFFFFFF)))), (R0 + 88, be(0x99)), (R0 + 56, be(0x99))]


seeded("n.find_handler", 0x33930, tuple(range(100)), args=lambda r: (R0,), init=find_handler_init, callees=(0x0E14C,), nargs={0x0E14C: 2}, picks={0x0E14C: (0, 0, 7, 1)}, ram=RAMN, out=[(R0 + 52, 40)])
seeded("n.find_entry", 0x33A20, tuple(range(24)), args=lambda r: (BLK + 0x700, pick(r, 3, 2, 5, 0)), init=lambda r: nodes_init(r, True) + [(BLK + 0x700, pick(r, b"foo\0", b"bar\0", b"quux\0", b"fo\0")), (BLK + 0x5F0, b"\0" * 16)],
       real=(0x44A50, 0x441D0), ram=RAMN, out=[(BLK + 0x600, 0x100)])


# 0x34160: a bracketed list of numbers
def list_init(r):
    text = pick(r, b"(1,2,3)", b"(12,3)", b"(1)", b"(1,2,3,4)", b"(,)", b"(1;2)", b"(", b"()", b"(5,6", b"(1,2,3,x)", b"(99)z", b"")
    return [(BLK, text + b"\0"), (BLK + 0x40, b"\xEE" * 16)]


def digits(m, a):
    p = a[0]
    while m.model.read(p, 1) in (b"0", b"1", b"2", b"3", b"4", b"5", b"6", b"7", b"8", b"9"):
        p += 1
    return p


seeded("n.scan_arguments", 0x34160, tuple(range(32)), args=lambda r: (BLK, pick(r, 1, 2, 3, 4), BLK + 0x40), init=list_init, stubs={0x42710: Stub(digits, 2, view=lambda m, a: (m.model.read(a[0], 4), a[1] - BLK))}, ram=RAMN,
       out=[(BLK + 0x40, 16)])


# 0x344e4: a name resolved through a tree of nodes
def tree_init(r):
    n0, n1, n2 = (BLK + 0x800 + 0x80 * k for k in range(3))
    out = [(n0 + 4, be(r.choice((1, 2, 0xFFFFFFFF)))), (n0 + 16, be(r.choice((1, 2)))), (n0 + 44, be(n1)), (n0 + 40, be(n2 if r.random() < 0.5 else 0)),
           (n1 + 4, be(r.choice((1, 2)))), (n1 + 16, be(r.choice((1, 2)))), (n1 + 44, be(0)), (n1 + 40, be(0)), (n2 + 4, be(r.choice((1, 2)))), (n2 + 16, be(1)), (n2 + 44, be(0)), (n2 + 40, be(0)),
           (BLK + 0x40, b"text\0"), word(0x6590, 0x99)]
    return out


def parsed(m, a):
    n = m.state["n"] = m.state.get("n", 0) + 1
    m.model.write(a[1], be(BLK + 0x40))
    m.model.write(a[2], be(0x1234))
    m.model.write(a[3], be((0, 3, 5, 4, 8, 2, 1, 6, 7, 0x10)[n % 10]))
    return (0, BLK + 0x40, BLK + 0x44, BLK + 0x40)[n % 4]


seeded("n.resolve_path", 0x344E4, tuple(range(400)), args=lambda r: (BLK + 0x800, pick(r, 1, 2, 0xFFFFFFFF), pick(r, 1, 2), BLK + 0x40), init=tree_init, callees=(0x44A50,), nargs={0x44A50: 3}, stubs={0x3436C: Stub(parsed, 4, view=lambda m, a: (a[0],))},
       picks={0x44A50: (0, 1, 0)}, ram=RAMN, out=[(A8 + 0x6590, 4)], budget=600000)


# 0x34cf0: a string to the console with carriage returns
def puts_init(r):
    return [(BLK, pick(r, b"", b"abc", b"a\nb", b"\n\n", b"x\n") + b"\0")]


for seed in range(10):
    lock = (0, 0, 0x77, 0x77, 0x77)[seed % 5]
    seeded("n.print_string_crlf.%d" % seed, 0x34CF0, (seed,), args=lambda r: (BLK,), init=puts_init, patch=[patch_word(0x7EC54, lock)], callees=(0x34D9C, 0x31A1C, 0x31A3C), nargs={0x34D9C: 1, 0x31A1C: 2, 0x31A3C: 2},
           ram=RAMN, ret_bits=0, out=[(A8 + 0x6D24, 4)])

# 0x34e64: a byte device probe
for i, reads in enumerate(([0, 0x55, 0, 0xAA], [0, 0x54], [0, 0x55, 0, 0xAB], [0, 0, 0, 0])):
    add(Scenario(name="n.probe_byte_device.%d" % i, function=0x34E64, args=(DEVB,), ret_bits=R32, ram=RAMN, init=[word(0x65A0, 0x99), word(0x65AC, 0x99), word(0x65B0, 0x99)], dev={DEVB + 0x6C1E0: reads},
                 out=[(A8 + 0x65A0, 16)], note="the byte must read back 0x55 and then 0xaa; a match stores two routine pointers and returns 1"))

# 0x34f74: a register pair through a window
for i, st in enumerate(([0], [0x10, 0], [0x10, 0x10, 0x10, 0], [0x3F, 0x00], [0xEF, 0], [0x01, 0x00], [0x08, 0x20, 0])):
    for a, b in ((0, 0), (3, 0x41), (0xF, 0xFF), (0xFFFFFFFF, 0x1FF)):
        add(Scenario(name="n.write_port_register.%d.%x" % (i, a), function=0x34F74, args=(a, b), ret_bits=R32, ram=RAMN, init=[word(0x65A4, DEVB & 0xFFFFFFFF)], dev={DEVB + 4924: st},
                     note="waits for bit 4 to clear, then stores the shifted value and a byte"))

# 0x3504c, 0x35374, 0x354b8: calls through the pointers the probe stores
for seed in range(2):
    seeded("n.send_init_bytes.%d" % seed, 0x3504C, (seed,), args=lambda r: (), init=[word(0x65B0, HOOK)], callees=(0x0E14C,), nargs={0x0E14C: 2}, ram=RAMN, picks={0x0E14C: (0, 3)})


def reply(m, a):
    if a[1] > 0x10000:
        m.model.write(a[1], be([0, 5, 129, 129][m.state.setdefault("n", 0) % 4]))
        m.state["n"] += 1
    return 0


for seed in range(6):
    add(Scenario(name="n.wait_ready_status.%d" % seed, function=0x35374, ret_bits=R32, ram=RAMN, init=[word(0x65AC, HOOK), word(0x65B0, HOOK)],
                 stubs={0x0E14C: Stub(lambda m, a, k=seed: put(m, a[1], 129) if a[1] > 0x10000 and k < 3 else (put(m, a[1], 5) if a[1] > 0x10000 else 0), 2, view=lambda m, a: (a[0], a[1] if a[1] < 0x10000 else -1))},
                 note="the reply word must read 129 within ten tries"))
for i, (ptr, st) in enumerate((p, s) for p in (0x9FC34E28, 0x9FC34DE0, 0) for s in ([1], [1, 1, 0], [0], [1] * 1100)):
    add(Scenario(name="n.wait_busy_clear.%d" % i, function=0x354B8, ret_bits=0, ram=RAMN, init=[word(0x65B0, ptr), word(0x65A0, DEVB & 0xFFFFFFFF)], dev={DEVB + 0x6C11C: st}, stubs={0x10AB8: Stub(0, 1, quiet=True)}, budget=400000,
                 note="the status byte is polled up to 1000 times, only when the byte-wide routine is installed"))


# 0x39fb0: the clock's tick count folded into a period count
def clock_init(r):
    return [word(0x6B28, r.choice((0, 0, 5, 0xFFFFFFF0))), word(0x6B24, r.choice((7, 20, 99))), word(0x6B2C, r.choice((1, 3, 10, 1000))), word(0x6B20, r.choice((0, 4, 0xFFFFFFFF)))]


seeded("n.update_clock", 0x39FB0, tuple(range(40)), args=lambda r: (), init=clock_init, callees=(0x34A40, 0x311E0), nargs={0x34A40: 0, 0x311E0: 1}, picks={0x34A40: (0, 3, 7, 100, 2000, 1000), 0x311E0: (0, 7, 1000)}, ram=RAMN, out=[(A8 + 0x6B20, 16)])

# 0x3af98: an error code's message through a jump table
for code in list(range(26)) + [0xFFFFFFFF, 0x80000000]:
    add(Scenario(name="n.print_error_text.%d" % (code & 0xFFFF), function=0x3AF98, args=(code,), ret_bits=0, stubs={0x3CAC0: Stub(0, 1)}, note="one message per code below 24 through the table, a default for the rest"))
for i, (a, n) in enumerate(((0x1000, 0), (0x2000, 0x1000), (0x2000, 0x2000), (0x1001, 4), (0x2002, 0x10))):
    add(Scenario(name="n.build_page_list.none.%d" % i, function=0x30088, args=(R0, a, n), ret_bits=R32, ram=RAMN, init=[(R0 + 12, be(0)), (R0 + 16, be(5)), (R0 + 20, be(BLK + 0x800)), (BLK + 0x800, b"\xEE" * 0x40)], out=[(R0 + 8, 16), (BLK + 0x800, 0x40)],
                 stubs={0x0E14C: Stub(0, 2)}, note="a zero entry limit: aligned ranges end with no entries, a misaligned address is refused"))

# 0x21324 and 0x217ac, by hand: the copy of a found string, and a port that never answers
for i, (ret, mx) in enumerate((r, m) for r in (BLK + 0x100, BLK + 0x180, 0) for m in (5, 6, 40, 100)):
    add(Scenario(name="n.expand_escape_key.hand.%d" % i, function=0x21324, args=(BLK, 6, mx), ret_bits=R32, ram=RAMN, real=(0x441D0,), init=[(BLK, bytes([27, 91, 0x41, 0x31, 0x32, 113, 0x41])), (BLK + 0x100, b"found!\0"), (BLK + 0x180, b"x" * 40 + b"\0")],
                 stubs={0x3E400: Stub(ret, 1)}, out=[(BLK, 48)], note="a found string that fits is copied over the sequence and its length returned; one too long or none leaves it"))
for mode in (0, 1, 2, 3):
    add(Scenario(name="n.read_port_reply.silent.%d" % mode, function=0x217AC, args=(mode, 0x41), ret_bits=R32, ram=RAMN, dev={K1B: 0, K1D: 0}, budget=2000000,
                 stubs={0x21930: Stub(0, 0), 0x21718: Stub(0, 0), 0x10AB8: Stub(0, 1, quiet=True)}, note="a status that never shows a reply ends after three retries with -1"))
for i, data in enumerate(([0xFE, 0xFE, 0x41], [0xFE] * 10, [0xFE, 0xFF, 0x41], [0xFF] * 3 + [0x42])):
    add(Scenario(name="n.read_port_reply.retry.%d" % i, function=0x217AC, args=(0, 0x41), ret_bits=R32, ram=RAMN, dev={K1B: 1, K1D: data}, budget=2000000,
                 stubs={0x21930: Stub(0, 0), 0x21718: Stub(0, 0), 0x10AB8: Stub(0, 1, quiet=True)}, note="a reply of 254 restarts the command while retries are left; 255 is polled on"))
for j in range(len(SYN)):
    for st in (0, 1, 2, 3, 0x20, 0x22, 0x40, 0x61, 0x60, 0x18, 0x180):
        add(Scenario(name="n.translate_key.syn%d.%x" % (j, st), function=0x21094, args=(3, BLK), ret_bits=R32, ram=RAMN, patch=SYNP, stubs={0x216D0: Stub(0, 0)},
                     init=[word(0x2F64, 0x41), word(0x2E44, st), word(0x2E48, 0), (A8 + 0x2E58 + 6, (61 + j).to_bytes(2, "big"))] + [(BLK + 0x500 + 0x10 * k, b"abc%d\0" % k) for k in range(8)] + [(BLK, b"\xEE" * 40)],
                     out=[(BLK, 40), (A8 + 0x2E44, 8), (A8 + 0x2F64, 4)], note="a synthetic table entry with flag bit 0, 4 or 5 under each modifier state: the string is picked by the state"))


# 0x344e4 with a table of our own (flash 0x7f880, 12-byte entries ending at a zero word) so a table match recurses into the child
def tree2_init(r):
    n0, n1 = BLK + 0x800, BLK + 0x880
    return [(n0 + 4, be(1)), (n0 + 16, be(r.choice((1, 2)))), (n0 + 44, be(n1)), (n0 + 40, be(0)), (n1 + 4, be(r.choice((0x5A5A, 1)))), (n1 + 16, be(r.choice((0x1234, 1)))), (n1 + 44, be(0)), (n1 + 40, be(0)),
            (BLK + 0x40, b"text\0"), word(0x6590, 0x99)]


seeded("n.resolve_path.table", 0x344E4, tuple(range(40)), args=lambda r: (BLK + 0x800, pick(r, 2, 0xFFFFFFFF), pick(r, 1, 2), BLK + 0x40), init=tree2_init, patch=[(0x7F880, be(BLK + 0x40 & 0xFFFFFFFF) + be(r3) + be(0x5A5A) + bytes(16)) for r3 in (3,)],
       stubs={0x3436C: Stub(parsed, 4, view=lambda m, a: (a[0],))}, callees=(0x44A50,), nargs={0x44A50: 3}, picks={0x44A50: (0, 0, 1)}, ram=RAMN, out=[(A8 + 0x6590, 4)], budget=600000)
