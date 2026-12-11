"""Package o of the Indy and Indigo2 PROM rebuild: 25 leaf routines of slice 2's call closure (docs/research/specs/spec-ip24prom-o.md).

Registered by scenarios_ip24, which imports this module last. Inputs are synthetic; every function here is SGI's own instructions,
so a scenario shows its reach and the mutation count shows how much of each word it notices.
"""
from harness import Scenario, Stub

from scenarios_ip24 import A8, BLK, BUF, HOOKP, R0, R32, RAMJ, add, at, be, ps, sx, word

RAMO = RAMJ + [(0xFFFFFFFFA8746000, 0xFFFFFFFFA8748000)]
TB = BUF + 0x2000


def o(name, off, bits=R32, **kw):
    return add(Scenario(name="o.%s" % name, function=off, ret_bits=bits, ram=kw.pop("ram", RAMO), **kw))


def h16(v):
    return (v & 0xFFFF).to_bytes(2, "big")


# ---- the printers that pick a text by value
for n in list(range(0, 21)) + [0xFFFFFFFF, 100, 0x80000000]:
    o("print_code_text.%x" % n, 0x3B104, args=(sx(n),), stubs={0x3CAC0: Stub(0, 1)}, note="n - 1 below 18 picks a text from the table, else the default")
for n in list(range(0, 34)) + [40, 63, 64, 65, 100, 127, 128, 129, 255, 256, 257, 511, 512, 513, 1000, 1024, 1025, 2048, 2049, 4096, 0x8000000, 0x8000001, 0x10000000,
                               0x20000000, 0x40000000, 0x40000001, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFF, 0xFFFFFFE0, 0x80000001]:
    o("print_flag_text.%x" % n, 0x3B22C, args=(sx(n),), stubs={0x3CAC0: Stub(0, 1)}, note="a value picks one text: the table for 0 to 32, a compare chain for the powers of two, else the default")

# ---- call on another stack
for i, (s, ret) in enumerate(((0, 0x1234), (BUF + 0x3000, 0x77), (BUF + 0x3000, 0xFFFFFFFF), (0, 0))):
    def view(m, a):
        sp = m.r(29)
        return (a[0], a[1], a[2], sp - m.sp0 if m.stack_lo <= sp < m.sp0 else sp)
    o("call_on_stack.%d" % i, 0x3B400, args=(0x11, 0x22, 0x33, HOOKP), init=ps(0, 0, 0, 0, s) + [(BUF + 0x3000 - 32, b"\xEE" * 32)], out=[(BUF + 0x3000 - 32, 32)],
      stubs={0x0E278: Stub(0, 0), 0x0E14C: Stub(ret, 3, view=view)}, note="the function runs with sp 32 below the fifth argument (or below the stack) and the old sp stored 16 below it")

# ---- the clock to seconds
for i, (y, mo, d, hh, mi, ss) in enumerate(((95, 1, 1, 0, 0, 0), (96, 3, 15, 12, 30, 45), (70, 12, 31, 23, 59, 59), (99, 2, 0, 1, 1, 1), (0, 0, 5, 0, 0, 0), (1, 13, 31, 0, 0, 0),
                                              (255, 12, 31, 23, 59, 59), (2, 2, 1, 0, 0, 1), (30, 6, 28, 9, 8, 7), (0, 1, 0, 0, 0, 0), (65535, 12, 65535, 65535, 65535, 65535))):
    o("seconds_from_clock.%d" % i, 0x3BC6C, init=[(BLK, b"".join(h16(v) for v in (y, mo, d, hh, mi, ss)))], stubs={0x106D0: Stub(BLK, 0)},
      note="year, month, day, hour, minute and second halfwords summed into seconds; a zero month or day adds nothing, month 1 skips the table")

# ---- the cached record walk
FLAG, CACHED = A8 + 0x6D10, A8 + 0x6D14
R = [BLK + 0x100 * n for n in range(5)]


def rec(a, b, c=0x5000):
    return (a.to_bytes(4, "big") + b.to_bytes(4, "big") + b"\0" * 8 + c.to_bytes(4, "big"))


for i, (flag, tree, root0) in enumerate((
        (1, {}, 0), (0, {0: 0}, 0), (0, {0: R[0]}, 1), (0, {0: R[0]}, 0), (0, {0: R[0], R[0]: R[1], R[1]: R[2]}, 0), (0, {0: R[0], R[0]: R[1]}, 0),
        (0, {0: R[0], R[0]: R[1], R[1]: R[2], R[2]: R[3]}, 0), (0, {0: R[0], R[0]: R[1], R[1]: R[2]}, 0), (0, {0: R[0], R[0]: R[1]}, 0))):
    kids = {k: v for k, v in tree.items()}
    sibs = {R[1]: R[2], R[2]: R[3]} if i in (4, 6, 7) else ({R[1]: R[2]} if i == 8 else {})
    fields = {4: ((1, 1), (2, 2), (1, 1)), 5: ((9, 9),), 6: ((1, 2), (2, 1), (3, 3), (1, 1)), 7: ((1, 2), (1, 2), (1, 1)), 8: ((2, 1), (1, 2))}.get(i, ((1, 1),))
    inits = [(A8 + 0x6D10, be(flag)), (A8 + 0x6D14, be(0xAAAA)), (R[0], rec(root0, 0))]
    for n, (a, b) in enumerate(fields):
        inits.append((R[n + 1], rec(a, b, 0x6000 + n)))
    o("cached_matching_word.%d" % i, 0x3BD54, init=inits, out=[(FLAG, 8)],
      stubs={0x2C204: Stub(lambda m, a, kids=kids: kids.get(a[0], 0), 1), 0x2C1F8: Stub(lambda m, a, sibs=sibs: sibs.get(a[0], 0), 1)},
      note="a set flag returns the cached word; else the first record below the root with both words 1 is cached, -1 when there is none or the root's word is set")

# ---- the memory move
PAT = bytes((7 * i + 3) & 0xFF for i in range(0x400))
MV = BUF + 0x4000
for i, (s, d, n) in enumerate((
        (0, 0x200, 0), (0, 0, 40), (0, 0x200, 5), (0, 0x200, 15), (0, 0x200, 16), (0, 0x200, 40), (0, 0x200, 100), (1, 0x201, 100), (2, 0x202, 99), (3, 0x203, 70), (1, 0x202, 40), (3, 0x201, 20),
        (0x40, 0x20, 100), (0x41, 0x21, 100), (0x42, 0x22, 90), (0x43, 0x23, 90), (0x40, 0x22, 40), (0x40, 0x3F, 20), (0x10, 0x30, 8), (0, 0x10, 40), (0, 0x10, 100), (1, 0x11, 100),
        (2, 0x12, 100), (3, 0x13, 100), (0, 0x1, 100), (0, 0x2, 36), (0, 0x3, 17), (0, 4, 4), (0, 0x6, 35), (0, 0x28, 35), (1, 0x29, 35), (2, 0x2A, 35), (3, 0x2B, 35), (0, 0x1D, 40),
        (0, 0x20, 0x39), (1, 0x15, 0x30), (2, 0x16, 0x31), (3, 0x17, 0x32), (0x20, 0x8, 20), (0x21, 0x9, 21), (0x22, 0xA, 22), (0x23, 0xB, 23), (0x24, 0x0, 3), (0x25, 0x5, 2), (0, 0x15, 2),
        (0, 0x18, 9), (3, 6, 6), (0, 0x100, 16))):
    o("move_bytes.%d" % i, 0x3DD10, bits=0, args=(MV + s, MV + d, n), init=[(MV, PAT)], out=[(MV, 0x400)],
      note="forward when dst is below src or past it, backward when dst lies inside the source; words of 16 or 32 when both ends are aligned alike")

# ---- byte swaps and small stores
for i, v in enumerate((0, 1, 0x1234, 0xABCD1234, 0xFFFFFFFF, 0x80000000, 0x00FF00FF, 0x12345678)):
    o("swap16.%d" % i, 0x3E178, args=(sx(v),), note="the low halfword with its bytes exchanged")
    o("swap32.%d" % i, 0x3E190, args=(sx(v),), note="the four bytes reversed")
o("set_flag_7380", 0x3E874, bits=0, init=[(A8 + 0x7380, be(0x55))], out=[(A8 + 0x7380, 4)], note="the word becomes 1")
o("clear_flag_7380", 0x3E884, bits=0, init=[(A8 + 0x7380, be(0x55))], out=[(A8 + 0x7380, 4)], note="the word becomes 0")
for i, v in enumerate((0, 0x10001, 0x10000, 1, 0xFFFFFFFF, 0x5A5A5A5A, 0x00010000)):
    o("masked_word_771c.%d" % i, 0x46164, init=[(A8 + 0x771C, be(v))], note="the word masked with 0x10001")

# ---- space left in a buffer record
for i, (p24, n, slots, lens) in enumerate((
        (1000, -1, (), ()), (1000, 0, (0,), ()), (1000, 0, (1,), (100, 30)), (1000, 1, (0, 1), (60, 10)), (1000, 2, (1, 0, 1), (60, 10)), (1000, 3, (1, 1, 1, 1), (20, 10)),
        (1000, 0, (1,), (10, 50)), (50, 2, (0, 0, 0), ()), (0, -3, (), ()))):
    inits = [(R0 + 24, be(p24))]
    for k, s in enumerate(slots):
        inits.append((R0 + 44 + 4 * k, be(BLK + 0x40 * k if s else 0)))
        if s:
            inits.append((BLK + 0x40 * k + 16, be(lens[0] if k % 2 == 0 else lens[1] if len(lens) > 1 else lens[0])))
            inits.append((BLK + 0x40 * k + 24, be((lens[0] if k % 2 == 0 else lens[1] if len(lens) > 1 else lens[0]) + 40 + k)))
    o("space_left.%d" % i, 0x3F360, args=(R0, sx(n & 0xFFFFFFFF)), init=inits, note="the word at +24 less 12 and 8 per count, less each present slot's span or 75 for an empty one")

# ---- one-line wrappers
for i, w in enumerate((0, 0x1234, 0xFFFFFFFF)):
    o("print_name_line.%d" % i, 0x40860, bits=0, args=(R0,), init=[(R0 + 8, be(w))], stubs={0x3CAC0: Stub(0, 2)}, note="the format text and the word at +8")
o("spill_args", 0x4323C, args=(0x11, 0x22, 0x33), note="a0 to a2 go to the argument slots; returns 0")
o("set_word_48", 0x45990, bits=0, args=(R0, 0xCAFE), init=[(R0 + 48, be(0))], out=[(R0 + 48, 4)], note="a word stored at +48")
o("set_words_40_44", 0x45AB8, bits=0, args=(R0, 0x1111, 0x2222), init=[(R0 + 40, be(0)), (R0 + 44, be(0))], out=[(R0 + 40, 8)], note="two words stored at +40 and +44")
for f in (0, 1, 5):
    for hv in (0, 0xFFFF, 0x1234, 0x000C, 0x0002, 0x8001):
        o("set_halfword_flags.%d.%x" % (f, hv), 0x45A30, bits=0, args=(R0, f), init=[(R0 + 14, h16(hv))], out=[(R0 + 12, 4)],
          note="a flag clears bits 3:2 and sets bit 1; no flag clears bit 1 and sets bits 3:2")
for i, v in enumerate((0, 1, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFF, 0x12345678)):
    o("widen_pair.%d" % i, 0x44A1C, bits=0, args=(sx(v), R0), init=[(R0, b"\xEE" * 8)], out=[(R0, 8)], note="the value at +4 and its sign at +0")

# ---- strings
SA, SB = BUF + 0x800, BUF + 0x900
for i, (a, b) in enumerate(((b"abc\0", b"abc\0"), (b"abc\0", b"abd\0"), (b"abd\0", b"abc\0"), (b"\0", b"\0"), (b"a\0", b"\0"), (b"\0", b"a\0"), (b"ab\0", b"abc\0"), (b"abc\0", b"ab\0"),
                            (b"\xff\0", b"\x01\0"), (b"x\0", b"x\0"))):
    o("strcmp.%d" % i, 0x44150, args=(SA, SB), init=[(SA, a), (SB, b)], note="the difference of the first mismatching bytes, 0 at a common end")
for i, (s, c) in enumerate(((b"a/b/c\0", 0x2F), (b"abc\0", 0x2F), (b"abc\0", 0), (b"\0", 0), (b"\0", 0x41), (b"/x\0", 0x2F), (b"aaa\0", 0x61), (b"a\xffb\0", 0xFF))):
    o("strrchr.%d" % i, 0x44BF0, args=(SA, c), init=[(SA, s)], note="the address of the last matching byte, the NUL included, else 0")

# ---- the size suffix
for i, (txt, k) in enumerate(((b"4K\0", 1), (b"4k\0", 1), (b"4M\0", 1), (b"4m\0", 1), (b"4P\0", 1), (b"4p\0", 1), (b"4x\0", 1), (b"4\0", 1), (b"4Kb\0", 1), (b"4L\0", 1), (b"4O\0", 1), (b"4q\0", 1))):
    o("parse_size_suffix.%d" % i, 0x456A0, args=(BLK, R0), init=[(BLK, txt), (R0, be(5))], out=[(R0, 4)], stubs={0x42710: Stub(BLK + 1, 2)},
      note="a K, M or P after the number shifts the result left by 10, 20 or 12 and is skipped")

# ---- the name table
def table(entries, count, base=TB):
    out, text = [], base + 0x1000
    for e in entries:
        out.append((text, e))
        text += len(e)
    img = [(base + 4 * i, be(a)) for i, (a, _) in enumerate(out)] + [(a, e) for a, e in out] + [(base + 772, be(count))]
    return img, [a for a, _ in out]


for i, (ents, count, res, name_len) in enumerate((
        ((), 0, [], 3), ((b"abc=1\0",), 1, [0], 3), ((b"abc\0", b"abc=2\0"), 2, [0, 0], 3), ((b"abd=1\0", b"abc=2\0", b"x\0"), 3, [5, 0, 7], 3), ((b"a=1\0",), 1, [3], 1),
        ((b"abc=1\0", b"abc=2\0"), 2, [0, 0], 3), ((b"ab=1\0",), 1, [0], 3), ((b"abcd\0", b"abc=3\0"), 2, [0, 0], 3), ((b"abc=1\0",), 0, [0], 3))):
    img, ptrs = table(ents, count)
    o("find_name_entry.%d" % i, 0x435A4, args=(BUF + 0x700, TB), init=img + [(BUF + 0x700, b"abc\0")], stubs={0x441D0: Stub(name_len, 1), 0x4485C: Stub(res, 3)},
      note="the first pointer whose compare is zero and whose byte past the name is = is returned, else 0")


def nt(count, pool, extra=()):
    return [(TB + 768, be(pool)), (TB + 772, be(count))] + list(extra)


FIT = lambda m, a: (m.model.write(TB + 768, be(TB + 0x80)), 0)[1]
for i, (count, pool, L, comp) in enumerate((
        (31, TB + 0x80, 3, None), (40, TB + 0x80, 3, None), (30, TB + 0x80, 3, None), (0, TB + 0x80, 3, None), (5, TB + 0x100, 0, None), (0, TB + 768 - 5, 3, None), (0, TB + 768 - 4, 3, None),
        (0, TB + 768 - 3, 3, None), (0, TB + 768 - 5, 3, FIT), (4, TB + 768 - 4, 3, FIT), (0, TB + 767, 100, None), (2, TB + 768 - 9, 4, FIT))):
    o("add_name_string.%d" % i, 0x43668, args=(BLK, TB), init=nt(count, pool, [(BLK, b"name\0")]), out=[(TB + 768, 8), (TB + 4 * count, 8)],
      stubs={0x441D0: Stub(L, 1), 0x4419C: Stub(0, 2), 0x3CAC0: Stub(0, 1), 0x439CC: Stub(comp or 0, 1)},
      note="31 entries refuse; a string that does not fit compacts the table first, and refuses when it still does not fit; else it is entered and the pool pointer moves on")
STR = [b"alpha\0", b"beta=2\0", b"gamma\0", b"x\0"]
for i, strs in enumerate(((), (STR[0],), STR[:3], STR)):
    img, ptrs = table(strs, len(strs), TB + 0x300)
    img = [(a - 0x300 + 0x300, v) for a, v in img]
    pool = TB + 0x300 + 0x80
    o("compact_name_table.%d" % i, 0x439CC, bits=0, args=(TB + 0x300,), init=img + [(TB + 0x300 + 768, be(pool)), (TB + 0x300 + 0x80, b"".join(strs))] + [(TB + 0x300 + 0x80 + 0x10, b"")],
      out=[(TB + 0x300, 0x400)], ram=RAMO + [(TB, TB + 0x2000)], stubs={0x3CAC0: Stub(0, 1)}, real=(0x43668, 0x441D0, 0x4419C, 0x433F0),
      note="the strings of the table go through a scratch table and back; the pair of routines run together")
o("compact_name_table.stubs", 0x439CC, bits=0, args=(TB + 0x300,), init=table(STR[:2], 2, TB + 0x300)[0], stubs={0x433F0: Stub(0, 1), 0x43668: Stub(0, 2)},
  note="with the callees stubbed: the calls and their order")
for i, (count, strs) in enumerate(((30, None), (3, STR[:3]), (2, STR[:2]))):
    s = strs or []
    img, ptrs = table(s, len(s), TB + 0x300)
    # fill a table close to the pool end so the push compacts it
    pool = TB + 0x300 + 0x80
    big = [b"p" * 120 + b"\0"] * 5
    img2, _ = table(big, 5, TB + 0x300)
    o("add_name_string.real.%d" % i, 0x43668, args=(BLK, TB + 0x300), ram=RAMO + [(TB, TB + 0x2000)],
      init=img2 + [(TB + 0x300 + 768, be(TB + 0x300 + 0x80 + 5 * 121))] + [(BLK, b"z" * (40 + 80 * i) + b"\0")],
      out=[(TB + 0x300, 0x400)], stubs={0x3CAC0: Stub(0, 1)}, real=(0x439CC, 0x441D0, 0x4419C, 0x433F0),
      note="a string too long for the rest of the pool compacts it, through the other routine, before it is entered")
