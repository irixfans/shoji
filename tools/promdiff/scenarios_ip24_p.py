"""Scenarios for package p of the Indy and Indigo2 PROM rebuild (`run.py --machine ip24`): 25 routines of the text console's window and drawing code.

None of them runs in the second slice, so the inputs are synthetic, from docs/research/specs/spec-ip24prom-p.md. Callees are stubs; the display's operations are
reached through pointers to two stubbed routines."""
from harness import Scenario, Stub
from scenarios_ip24 import A8, BLK, BUF, R0, R32, RAMJ, add, at, be, ps, patch_word, sx, with_stack_args, word

G = A8 + 0x7700                     # the console state record
OP1, OP3, OP6 = 0x0E14C, 0x0E590, 0x0E69C       # stubbed routines the display operations point at
OPS = BLK + 0x800                   # a table of display operations
CTX = BLK + 0x900                   # a context: font array at +8
FONTS = BLK + 0xA00
GT = BUF + 0x2400                   # a glyph table, with room for entries before it
NODES = [BLK + 0x40 * n for n in range(5)]


def opa(off):
    return 0x9FC00000 + off


def p(name, off, bits=R32, **kw):
    return add(Scenario(name="p.%s" % name, function=off, ret_bits=bits, ram=kw.pop("ram", RAMJ), **kw))


def h16(m, a):
    return int.from_bytes(m.model.read(a, 2), "big")


def ops_init():
    return [at(OPS + 4, opa(OP1)), at(OPS + 12, opa(OP3)), at(OPS + 24, opa(OP6))]


# ---- list walks and links: 0x461d8, 0x46af8, 0x46ad0, 0x46298, 0x463d4

HOOK = opa(0x0E14C)


def ring(n, back=False):
    """A circular list of the first n nodes headed at the record: forward links at +0 and backward at +4, hooks at +36."""
    ids = [G] + NODES[:n]
    out = []
    for i, a in enumerate(ids):
        out += [at(a, ids[(i + 1) % len(ids)]), at(a + 4, ids[i - 1])]
        if i:
            out.append(at(a + 36, HOOK))
    return out


def relink(m, a):
    m.model.write(NODES[0], be(G))          # the first hook cuts the list short, after its next link was read
    return 0


for i, n in enumerate((0, 1, 2, 4)):
    p("notify_all_forward.%d" % i, 0x461D8, bits=0, init=ring(n) + ps(0, 0, 0, 0), stubs={0x0E14C: Stub(0, 2)}, note="each node's hook runs with 2, front to back")
    p("notify_all_backward.%d" % i, 0x46AF8, bits=0, init=ring(n) + ps(0, 0, 0, 0), stubs={0x0E14C: Stub(0, 2)}, note="each node's hook runs with 1, last to first")
p("notify_all_forward.cut", 0x461D8, bits=0, init=ring(3) + ps(0, 0, 0, 0), stubs={0x0E14C: Stub(relink, 2)}, note="the next link is read before the hook runs")
p("notify_all_backward.cut", 0x46AF8, bits=0, init=ring(3) + ps(0, 0, 0, 0), stubs={0x0E14C: Stub(lambda m, a: (m.model.write(NODES[2] + 4, be(NODES[0])), 0)[1], 2)}, note="the previous link is read after the hook runs")
for i, r in enumerate((0, 5, 0xFFFFFFFF)):
    p("notify_node_1.%d" % i, 0x46AD0, args=(NODES[0],), init=[at(NODES[0] + 36, HOOK)] + ps(0, 0, 0, 0), stubs={0x0E14C: Stub(r, 2)}, note="the node's hook runs with 1 and its result comes back")
for i, n in enumerate((0, 1, 3)):
    p("link_node_front.%d" % i, 0x46298, bits=0, args=(NODES[4],), init=ring(n) + [(NODES[4], b"\xEE" * 12)], out=[(NODES[4], 12), (G, 8), (NODES[0], 8)],
      note="the node goes first on the list and its parent word is cleared")

# a tree of four nodes: 1 under 0, 2 under 1, 3 under something else
TREE = [(10, 20, 50, 60, 0), (12, 22, 20, 30, NODES[0]), (14, 24, 16, 26, NODES[1]), (100, 200, 120, 220, NODES[4]), (0, 0, 0, 0, 0)]


def tree_init(order=None, bad=False):
    out = []
    for n, (x0, y0, x1, y1, par) in enumerate(TREE):
        out += [at(NODES[n] + 16, x0), at(NODES[n] + 20, y0), at(NODES[n] + 24, x1), at(NODES[n] + 28, y1), at(NODES[n] + 8, par)]
    return out


for i, (x, y) in enumerate(((10, 20), (0, 0), (13, 25), (-5, 1000), (0x7FFFFFF0, 0x7FFFFFF0), (10, 21), (11, 20))):
    p("move_node_tree.%d" % i, 0x463D4, bits=0, args=(NODES[0], sx(x), sx(y)), init=ring(4) + tree_init() + ps(0, 0, 0, 0), out=[(NODES[n] + 16, 16) for n in range(4)],
      note="the rectangle moves to the new corner and each node below it by its own corner plus the old corner minus the new one")
p("move_node_tree.middle", 0x463D4, bits=0, args=(NODES[1], 40, 50), init=ring(4) + tree_init() + ps(0, 0, 0, 0), out=[(NODES[n] + 16, 16) for n in range(4)], note="only the nodes below the one moved change")
p("move_node_tree.leaf", 0x463D4, bits=0, args=(NODES[2], 3, 4), init=ring(4) + tree_init() + ps(0, 0, 0, 0), out=[(NODES[n] + 16, 16) for n in range(4)], note="a node with no children moves alone")
p("move_node_tree.empty", 0x463D4, bits=0, args=(NODES[0], 1, 2), init=ring(0) + tree_init() + ps(0, 0, 0, 0), out=[(NODES[n] + 16, 16) for n in range(4)], note="an empty list leaves the children alone")

for i, v in enumerate((0, 1, 0xFFFE, 0x8000, 0x1234, 0xFFFF)):
    p("set_flag_bit0.%d" % i, 0x464F8, bits=0, args=(BLK,), init=[(BLK + 12, b"\xEE\xEE" + v.to_bytes(2, "big") + b"\xEE\xEE")], out=[(BLK + 12, 6)], note="bit 0 of the halfword at +14 is set")

# ---- rectangle tests: 0x4650c, 0x465e4
RECT = (10, 20, 50, 60)


def rect(n=NODES[0], r=RECT):
    return [at(n + 16 + 4 * k, v) for k, v in enumerate(r)]


for i, (a2, a1, a3) in enumerate((y, x, z) for y in (19, 20, 40, 60, 61) for x, z in ((0, 9), (0, 10), (0, 70), (30, 40), (30, 70), (50, 60), (51, 60), (10, 10), (10, 50))):
    p("segment_hits_node.row.%d" % i, 0x4650C, args=(NODES[0], a1, a2, a3), init=rect() + ps(0, 0, 0, 0, a2), note="a horizontal segment: the row must lie between the top and bottom, the span overlap the left and right")
for i, (a1, a2, a4) in enumerate((x, y, z) for x in (9, 10, 30, 50, 51) for y, z in ((0, 19), (0, 20), (0, 100), (20, 30), (21, 30), (30, 60), (30, 70), (60, 61), (61, 70), (15, 70), (15, 59), (15, 60))):
    p("segment_hits_node.col.%d" % i, 0x4650C, args=(NODES[0], a1, a2, 0x1111), init=rect() + ps(0, 0, 0, 0, a4), note="a vertical segment: the column must lie between the left and right, the span overlap the top and bottom")
for i, (a1, a2, a3, a4) in enumerate(((-30, -50, -20, -50), (-30, -50, -20, -40), (-30, -50, -5, -40), (-15, -25, -5, -25), (-15, -15, -5, -15), (-15, -22, 3, -22))):
    p("segment_hits_node.negative.%d" % i, 0x4650C, args=(NODES[0], sx(a1), sx(a2), sx(a3)), init=rect(r=(sx(-20) & 0xFFFFFFFF, sx(-30) & 0xFFFFFFFF, 10, 10)) + ps(0, 0, 0, 0, a4 & 0xFFFFFFFF),
      note="signed comparisons: negative coordinates order below the rectangle's")
for i, (x, y, r) in enumerate((x, y, r) for r in (RECT, (-10, -20, 10, 20), (5, 5, 5, 5)) for x in (-11, -10, 0, 4, 5, 6, 9, 10, 11, 50, 51) for y in (-21, -20, 0, 4, 5, 6, 19, 20, 21, 60, 61)):
    p("point_in_node.%d" % i, 0x465E4, args=(NODES[0], sx(x & 0xFFFFFFFF), sx(y & 0xFFFFFFFF)), init=rect(r=tuple(v & 0xFFFFFFFF for v in r)), note="the point is inside when each coordinate lies between the edges, edges included, signed")

# ---- the context's words: 0x46b50, 0x46b68, 0x46bf0, 0x46ce8, 0x479f0
for i, (w40, w44) in enumerate(((0, 0), (1, 2), (0xFFFFFFFF, 0x80000000), (0x1234, 0x5678))):
    p("context_word_40.%d" % i, 0x46B68, init=[at(G + 8, CTX), at(CTX + 40, w40), at(CTX + 44, w44)], note="the word at +40 of the current context")
    p("context_word_44.%d" % i, 0x46B50, init=[at(G + 8, CTX), at(CTX + 40, w40), at(CTX + 44, w44)], note="the word at +44 of the current context")
for i, (w48, h0, h2) in enumerate((w, a, b) for w in (0, 1, 2, 3, 0xFFFFFFFE, 0xFFFFFFFF) for a, b in ((8, 20), (0xFFF0, 0x7FFF), (0, 0x8000))):
    p("line_pitch.%d" % i, 0x46BF0, args=(R0,), init=[at(R0 + 48, w48), at(G + 8, CTX), at(CTX + 8, FONTS), (FONTS + 8, h0.to_bytes(2, "big")), (FONTS + 32, h2.to_bytes(2, "big")), (FONTS + 20, (0x1111).to_bytes(2, "big"))],
      note="the height of font entry 0, or entry 2 when bit 0 of the word at +48 is set, plus 18")
for i, (buf, ln) in enumerate(((0, 0), (BLK + 0x200, 0x40), (BLK + 0x200, 0xFFFFFFFF))):
    p("set_text_buffer.%d" % i, 0x46CE8, bits=0, args=(R0, buf, ln), init=[(R0 + 40, b"\xEE" * 28), (BLK + 0x200, b"\xDD" * 4)], out=[(R0 + 40, 28), (BLK + 0x200, 4)],
      note="the first byte of a non-null buffer is cleared and six words are stored")
for i, (a, b) in enumerate(((0, 0), (1, 2), (0xFFFFFFFF, 0x80000000))):
    p("set_pair_7714.%d" % i, 0x479F0, bits=0, args=(a, b), init=[at(G + 20, 0x99), at(G + 24, 0x99), at(G + 28, 0x99)], out=[(G + 16, 16)], note="two words stored at 0xa8747714 and 0xa8747718")
p("return_one_b", 0x48B28, note="returns 1")

# ---- text: 0x47bc0, 0x47d74


def font_init(nfont=3):
    """A context at the record with `nfont` font entries; each has a glyph table of 8-byte records, the halfword at +6 a signed width, and its height at +8."""
    out = [at(G + 8, CTX), at(CTX + 8, FONTS)]
    for f in range(nfont):
        gt = GT + 0x800 * f
        out += [at(FONTS + 12 * f, 0x10000 + f), at(FONTS + 12 * f + 4, gt), (FONTS + 12 * f + 8, (6 + 3 * f).to_bytes(2, "big") + b"\0\0")]
        out.append((gt - 0x400, b"".join(bytes(6) + (((k * 37 + f * 11) % 61) - 10 & 0xFFFF).to_bytes(2, "big") for k in range(0x80 + 0x1A0 + 0x40))))
    return out


TEXTS = (b"", b"\n", b"A", b"Hello", b"Hi\nThere", b"\x80\xffx", b"\x01\x1f A~", b"AB\nC", b"A\n\nB", b"AAA\nB\n", b"\nA", b"abc\ndefgh\nij", b"\n\n", b"xyz\n", b"a\xc8\xfe")
for i, (t, f) in enumerate((t, f) for t in TEXTS for f in (0, 1, 2)):
    p("text_width.%d" % i, 0x47BC0, args=(BLK + 0x600, f), init=font_init() + [(BLK + 0x600, t + b"\0\xEE")], note="the sum of the glyph widths up to the first NUL or line feed")
for i, (t, f) in enumerate((t, f) for t in TEXTS for f in (0, 2)):
    p("text_extent.%d" % i, 0x47D74, args=(BLK + 0x600, BLK + 0x680, BLK + 0x690, f), init=font_init() + [(BLK + 0x600, t + b"\0\xEE"), (BLK + 0x680, b"\xEE" * 32)] + ps(0, 0, 0, 0), out=[(BLK + 0x680, 32)],
      note="the widest line is stored and returned; the height is the line count times the font's height plus twice the count minus 2")

# ---- error text: 0x48820
for i, (code, entries) in enumerate(((0, {}), (3, {3: 0}), (5, {5: 0x9FC12345}), (34, {34: 0x9FC22222}), (34, {}), (35, {35: 0x9FC33333}), (-1, {}), (100, {}), (0x7FFFFFFF, {}))):
    p("error_text.%d" % i, 0x48820, args=(sx(code & 0xFFFFFFFF),), patch=[patch_word(0x7F490 + 4 * k, v) for k, v in entries.items()], init=ps(0, 0, 0, 0),
      stubs={0x3CE24: Stub(0, 3)}, note="a table entry for a code of 0 to 34 when it is not zero, else the code is formatted into the buffer at 0xa8747720")

# ---- drawing through the display's operations: 0x47280, 0x48e00, 0x48eec, 0x492b0, 0x493b4
DEV = 0xA8747000
for i, (flag, f48, top, bottom, left, wide) in enumerate((f, b, t, bt, 0x40, 3) for f in (0, 1) for b in (0, 2, 0xFFFFFFFD) for t, bt in ((20, 60), (20, 61), (20, 10), (20, 11), (20, 20), (-30, -9), (-30, 0))):
    p("draw_caret.%d" % i, 0x47280, bits=0, args=(R0, flag), init=[at(G + 12, OPS), at(G + 16, DEV)] + ops_init() +
      [at(R0 + 16, left), at(R0 + 20, top & 0xFFFFFFFF), at(R0 + 24, 0x200), at(R0 + 28, bottom & 0xFFFFFFFF), at(R0 + 48, f48), at(R0 + 52, wide)] + ps(0, 0, 0, 0),
      stubs={0x0E14C: Stub(0, 2), 0x0E590: Stub(0, 4, view=with_stack_args(1))}, note="the colour is set, then a bar one pixel wide is drawn after the text, centred when bit 1 of the flags is set")

RUNS = BLK + 0xC00


def display(rows, width, runs):
    return [at(G + 8, CTX), at(G + 12, OPS), at(G + 16, DEV), at(CTX + 28, width), at(CTX + 32, rows), at(CTX + 36, RUNS), (RUNS, bytes(runs) + b"\x03" * 64)] + ops_init()


for i, (rows, width, runs, x, y) in enumerate((
        (0, 10, [3, 2, 4], 5, 6), (1, 0, [3], 5, 6), (1, 10, [3, 2, 5], 5, 6), (3, 10, [3, 2, 5], 100, 200), (2, 10, [0, 4, 0, 6], 7, 8), (2, 10, [4, 0, 6], 7, 8), (3, 8, [2, 2, 2, 2, 2, 2, 2, 2, 2], 1, 1),
        (2, 6, [6, 5, 1, 7, 7], 0, 0), (1, 12, [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1], 20, 30), (0xFFFFFFFF, 10, [3], 5, 6), (2, 0xFFFFFFFF, [3], 5, 6), (2, 4, [255, 255], 5, 6))):
    p("draw_run_bitmap.%d" % i, 0x48E00, bits=0, args=(x, y), init=display(sx(rows) & 0xFFFFFFFF, sx(width) & 0xFFFFFFFF, runs) + ps(0, 0, 0, 0),
      stubs={0x0E590: Stub(0, 4, view=with_stack_args(1))}, note="each row alternates gaps and runs from the byte list, and every run is drawn as a one-row rectangle; the list carries on across rows")


def desc(m, a):
    return (a[0], m.model.read(a[1], 18))


GLY = [(0, b"\x00\x00\x08\x07\x03\x04\x00\x09"), (1, b"\x01\x02\x10\x11\xfe\x02\x00\x12"), (2, b"\x00\x05\x00\xff\x7f\x80\x80\x00"), (3, b"\xff\xfe\x11\xaa\x00\x00\xff\xff")]
for i, (lst, ) in enumerate(((b"\xff",), (b"\x00\xff",), (b"\x01\x02\xff",), (b"\x03\x00\x01\x02\xff",), (b"\x02\xff",))):
    p("draw_glyph_list.%d" % i, 0x48EEC, bits=0, init=[at(G + 12, OPS), at(G + 16, DEV)] + ops_init() + ps(0, 0, 0, 0),
      patch=[(0x7F85C, lst + b"\x00" * 4)] + [(0x7F7C4 + 8 * k, rec) for k, rec in GLY], stubs={0x0E69C: Stub(0, 2, view=desc)},
      note="one glyph is drawn for each byte of the list up to 0xff, its descriptor built from an 8-byte record")


def gradient_init(h):
    return [at(CTX, OPS), at(CTX + 4, DEV), at(CTX + 44, h)] + ops_init()


for i, (h, x0, first, x1, last) in enumerate(((2, 5, 0, 9, 0), (2, 5, 0, 9, 3), (5, 1, 0, 8, 4), (101, 1, 7, 8, 6), (101, 1, 10, 18, 12), (0xFFFFFFFD, 1, 2, 3, 5), (11, 0, 0xFFFFFFFE, 7, 1), (0x10000, 3, 100, 4, 102),
                                              (0x80000001, 2, 0, 5, 1), (0, 4, 1, 6, 3))):
    p("fill_gradient_rows.%d" % i, 0x492B0, bits=0, args=(CTX, x0, first, x1), init=gradient_init(h) + ps(0, 0, 0, 0, last), stubs={0x0E14C: Stub(0, 2), 0x0E590: Stub(0, 4, view=with_stack_args(1))},
      note="each row from first to last gets the next colour of a ramp from 96, 160 steps over the context's height less one, and a rectangle row from x0 to x1")

REC0 = FONTS
for i, (c, f) in enumerate((c, f) for c in (0, 1, 6, 7, 31, 32, 0x41, 0x7F, 0x80, 0xC8, 0xFF, 0x141, 0x180) for f in (0, 2)):
    p("draw_char.%d" % i, 0x493B4, args=(CTX, c, f), init=[at(CTX, OPS), at(CTX + 4, DEV), at(CTX + 8, FONTS)] + ops_init() +
      [x for fn in range(3) for x in (at(FONTS + 12 * fn, 0x10000 + 0x100 * fn), at(FONTS + 12 * fn + 4, GT + 0x800 * fn),
                                       (GT + 0x800 * fn - 0x400, bytes((k * 29 + fn * 5 + (k >> 4)) & 0xFF for k in range(0x1000))),
                                       (GT + 0x800 * fn + 33 * 8, b"\x00\x10\x10\x03\xfe\x02\x00\x07"), (GT + 0x800 * fn + 62 * 8, b"\x01\x00\x00\x03\x05\x02\xff\xf9"))] + ps(0, 0, 0, 0),
      stubs={0x0E69C: Stub(0, 2, view=desc)}, note="a glyph is drawn through the operation at +24 and its width returned; a byte below 7 is a symbol of font 1, a byte below the font's first glyph draws nothing")

# ---- 0x499c4, 0x49fb0, 0x4a2d0
p("report_and_unwind.returns", 0x499C4, bits=0, args=(7,), init=ps(0, 0, 0, 0), stubs={0x3CAC0: Stub(0, 2), 0x42064: Stub(0, 2)}, note="the epilogue after the restore, which on SGI's code never returns")
for i, x in enumerate((0, 0x1234, 0xFFFFFFFF)):
    p("report_and_unwind.%d" % i, 0x499C4, bits=0, args=(x,), init=ps(0, 0, 0, 0), stubs={0x3CAC0: Stub(0, 2), 0x42064: Stub(0, 2, stop=True)}, note="a message is printed with the argument, then the saved registers are restored with 1")

TA, TB = BLK + 0x700, BLK + 0x740
for i, (a, b) in enumerate(((None, None), (b"abc", None), (None, b"xy"), (b"abc", b"def"), (b"a;b", b"c;d;"), (b";", b";"), (b"", b""), (b"", b"z"), (b"q", b""), (b";x", b"y;"))):
    pa, pb = (TA if a is not None else 0), (TB if b is not None else 0)
    p("build_search_path.%d" % i, 0x49FB0, args=(), init=[(A8 + 0x7940, b"\xEE" * 64), (TA, (a or b"") + b"\0"), (TB, (b or b"") + b"\0")] + ps(0, 0, 0, 0), out=[(A8 + 0x7940, 64)],
      stubs={0x3E400: Stub([pa, pb], 1)}, note="two texts are joined with ';' turned into '/ ' and a '/ ' after each; no terminator is written after the last")

TOK = BLK + 0x500
for i, (t) in enumerate((b"", b"   ", b" \t ", b"abc", b"  abc def", b"a;b", b";b", b"'a b' c", b'"x y"z w', b"ab'c d'ef gh", b"'unterminated", b'""', b"a b;c d", b"   ;  x", b"abc   ", b"a'b", b"\"q;r\" s", b"x;", b";", b" ;", b"'", b"a\nb", b"it's \"x\"", b"Abc", b"  Abc Def", b"a B", b"a;B", b"aB", b"'a' B", b"  Zq", b"A")):
    p("next_token.%d" % i, 0x4A2D0, args=(R0, BLK + 0x580), init=[at(R0, TOK), (TOK, t + b"\0\xEE"), (BLK + 0x580, b"\xEE" * 48)], out=[(R0, 4), (BLK + 0x580, 48)],
      note="a token is copied with its quotes removed, ending at a blank or ';'; the cursor moves past it and the blanks after; 0 when only blanks were left")
for i, (v) in enumerate((0, TOK)):
    p("next_token.cursor.%d" % i, 0x4A2D0, args=(R0, BLK + 0x580), init=[at(R0, v), (TOK, b"\0abc"), (BLK + 0x580, b"\xEE" * 8)], out=[(R0, 4), (BLK + 0x580, 8)], note="a null cursor or an empty text gives 0 and changes nothing")
