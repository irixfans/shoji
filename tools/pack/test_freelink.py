"""Run: python3 -m unittest test_freelink (from this directory).

A hand-made port (no SGI bytes): five functions, a vector `j` word, pointer tables and a 32-bit address, linked freely
by tools/pack/freelink.py. IP27PROM_PAYLOAD and IP35PROM_PAYLOAD with IP27PROM_FREE_ELF and IP35PROM_FREE_ELF (builds with
`build.sh --layout free`) also run each port's committed files against the user's payload."""
import os
import re
import struct
import sys
import tempfile
import unittest
from pathlib import Path

import datamap
import freelink as F

M = F.MAPPED
FUNCS = [(0x00, 0x08, "fn_00000"), (0x40, 0x40, "fn_00040"), (0x80, 0x40, "fn_00080"), (0xC0, 0x40, "fn_000c0"), (0x100, 0x40, "fn_00100")]
PROF = dict(F.PORTS["ip35"], vector_end=0x40, reset=0x40, walk=(), window=0x400, sum_byte=None, windows={}, gp_cpu_order=False)


def ptr(off):
    return struct.pack(">II", 0xC0000000, datamap.WINDOW + off)


def payload():
    p = bytearray(0x400)
    p[0x08:0x0C] = struct.pack(">I", datamap.jump_word(0xC4))       # the vector table's j word, into fn_000c0
    p[0x140:0x14C] = b"hello world\0"
    p[0x200:0x218] = ptr(0xC0) + ptr(0xD0) + ptr(0x100)             # entry, a label inside fn_000c0, entry
    p[0x240:0x244] = struct.pack(">I", datamap.WINDOW + 0xC0)       # a 32-bit address in a record
    p[0x300:0x308] = ptr(0x108)                                     # a table nothing reads (dead)
    return bytes(p)


def make_elf(sections, symbols=(), little=False):
    """An ELF64 (big-endian unless `little`) with one allocated PROGBITS section per (name, address, bytes), and a symbol table."""
    o = "<" if little else ">"
    names, strtab = bytearray(b"\0"), bytearray(b"\0")

    def add(buf, s):
        buf.extend(s.encode() + b"\0")
        return len(buf) - len(s) - 1
    body, hdrs = bytearray(), [bytes(64)]
    base = 64
    for name, addr, data in sections:
        hdrs.append(struct.pack(o + "IIQQQQIIQQ", add(names, name), 1, 6, addr, base + len(body), len(data), 0, 0, 4, 0))
        body += data
    nsec = len(sections)
    syms = bytearray(24)
    for name, value in symbols:
        syms += struct.pack(o + "IBBHQQ", add(strtab, name), 0x12, 0, 1, value, 0)
    for nm, typ, blob, link, ent in ((".symtab", 2, syms, nsec + 3, 24), (".shstrtab", 3, None, 0, 0), (".strtab", 3, strtab, 0, 0)):
        hdrs.append(None)
    shstr_at = add(names, ".shstrtab")
    sym_at, str_at = add(names, ".symtab"), add(names, ".strtab")
    off = base + len(body)
    hdrs[nsec + 1] = struct.pack(o + "IIQQQQIIQQ", sym_at, 2, 0, 0, off, len(syms), nsec + 3, 0, 8, 24)
    off += len(syms)
    hdrs[nsec + 2] = struct.pack(o + "IIQQQQIIQQ", shstr_at, 3, 0, 0, off, len(names), 0, 0, 1, 0)
    off += len(names)
    hdrs[nsec + 3] = struct.pack(o + "IIQQQQIIQQ", str_at, 3, 0, 0, off, len(strtab), 0, 0, 1, 0)
    blob = bytes(body) + bytes(syms) + bytes(names) + bytes(strtab)
    shoff = base + len(blob)
    ehdr = b"\x7fELF\x02" + bytes([1 if little else 2]) + b"\x01" + bytes(9) + struct.pack(o + "HHIQQQIHHHHHH", 2, 8, 1, 0, 0, shoff, 0, 64, 0, 0, 64, len(hdrs), nsec + 2)
    return ehdr + blob + b"".join(hdrs)


def code(n, fill=0x24):
    return bytes([fill]) * n


# our code: where the free link may put it. The label sits 0x10 into fn_000c0.
OURS = {"fn_00000": (".text.fn_00000", 0x00, 8), "fn_00040": (".text.fn_00040", 0x40, 0x20), "fn_00080": (".text.fn_00080", 0x80, 0x30),
        "fn_000c0": (".text.fn_000c0", 0xE0, 0x20), "fn_00100": (".text.fn_00100", 0x100, 0x20)}


def asm(*words, little=False):
    return b"".join(struct.pack("<I" if little else ">I", w) for w in words)


LUI, DADDIU, DADD, DSLL32, JAL, NOP = 0x3C000000, 0x64000000, 0x2C, 0x3C, 0x0C000000, 0


def lui(rt, imm):
    return LUI | rt << 16 | imm


def daddiu(rt, rs, imm):
    return DADDIU | rs << 21 | rt << 16 | imm & 0xFFFF


def elf(moves=None, drop=(), extra=(), label=None, little=False, bodies=None):
    secs, syms = [], []
    for fn, (name, off, ln) in OURS.items():
        off = (moves or {}).get(fn, off)
        if fn not in drop:
            secs.append((name, M + off, (bodies or {}).get(fn, code(ln))))
            if fn == "fn_000c0":
                syms.append(("rb_fn_000c0_at_10", M + (label or off + 0x10)))
    return make_elf(secs + list(extra), syms, little)


FIXED = "fn_00000 vector\nfn_00040 reset\nfn_00080 k1alias\nfn_00100 precopy\n"


def world(root, fixed=FIXED, prof=PROF):
    root = Path(root)
    p = payload()
    spans, relocs, jumps = datamap.classify(p, FUNCS, set(), None, 0x40)
    tabs = datamap.tables(relocs)
    states = [(t[0][0], len(t), "live" if t[0][0] == 0x200 else "dead") for t in tabs]
    (root / "functions.txt").write_text("".join("0x%05x 0x%x %s\n" % f for f in FUNCS))
    (root / "data.txt").write_text(datamap.dumps(p, spans, relocs, "ip00", 0x300, states, jumps))
    (root / "fixed.txt").write_text(fixed)
    (root / "pre_copy.txt").write_text("0x00100 fn_00100\n")
    (root / "src").mkdir(exist_ok=True)
    (root / "src" / "a.rs").write_text('naked_asm!("jal k1_fn_00080");\n')
    w = F.World("ip35", root)
    w.prof = prof
    return w


class FreeLink(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.TemporaryDirectory()
        self.addCleanup(self.d.cleanup)
        self.w = world(self.d.name)
        self.p = payload()
        self.src = F.source_texts(self.d.name)

    def image(self, e=None, w=None):
        w = w or self.w
        e = e or elf()
        img, mt = F.build_image(w, self.p, e)
        return bytearray(img), mt, e

    def errs(self, img, mt, e, w=None):
        return F.check(w or self.w, self.p, bytes(img), mt, e, self.src)

    def test_the_pinned_set_stays_and_the_rest_goes_into_the_gaps_of_the_code_spans(self):
        secs = F.elf_sections(elf(moves={"fn_000c0": 0x310}))[0]
        offs = F.layout(self.w, secs)
        self.assertEqual([offs[".text.fn_%05x" % o] for o in (0, 0x40, 0x80, 0x100)], [0, 0x40, 0x80, 0x100])
        spans = sorted((offs[s.name], offs[s.name] + len(s.data)) for s in F.text_sections(secs))
        for (a, b), (c, d) in zip(spans, spans[1:]):
            self.assertLessEqual(b, c)
        for lo, hi in spans:
            self.assertTrue(any(a <= lo and hi <= b for a, b in self.w.code_spans), (lo, hi))
        self.assertIn(offs[".text.fn_000c0"], (0x60, 0x120))        # the smallest gap that holds it; SGI's place is no gap while fn_00080 is pinned

    def window_world(self, window=(0xB0, 0x100)):
        w = world(self.d.name)
        w.prof = dict(w.prof, windows={"oscredit": window})
        return w

    def credit_elf(self, at):
        return elf(extra=[(".text.ovf.fn_000c0.oscredit", M + at, bytes([0x80, 0, 0, 0]))])

    def test_a_piece_with_a_window_is_placed_inside_it_though_a_snugger_gap_lies_outside(self):
        w = self.window_world()
        offs = F.layout(w, F.elf_sections(self.credit_elf(0x120))[0])
        at = offs[".text.ovf.fn_000c0.oscredit"]
        self.assertTrue(0xB0 <= at and at + 4 <= 0x100 and at % 4 == 0, hex(at))
        self.assertEqual(F.layout(self.w, F.elf_sections(self.credit_elf(0x120))[0])[".text.ovf.fn_000c0.oscredit"], 0x120)

    def test_a_piece_whose_window_has_no_room_says_so(self):
        w = self.window_world((0x60, 0x62))
        with self.assertRaisesRegex(SystemExit, "no gap holds .text.ovf.fn_000c0.oscredit"):
            F.layout(w, F.elf_sections(self.credit_elf(0x120))[0])

    def test_the_checks_name_a_piece_that_lies_outside_its_window(self):
        w = self.window_world()
        for at, ok in ((0xB4, True), (0x120, False)):
            with self.subTest(at=at):
                e = self.credit_elf(at)
                errs = F.elf_check(w, F.elf_sections(e)[0], ">")
                img, mt = F.build_image(w, self.p, e)
                errs += F.check(w, self.p, img, mt, e, self.src)
                self.assertEqual(bool([x for x in errs if "window" in x]), not ok, errs)

    def test_a_layout_that_does_not_fit_says_so(self):
        big = elf(extra=[(".text.fn_0xxxx", M, bytes(0x1000))])
        w = world(self.d.name)
        w.funcs.append((0x500, 8, "fn_00500"))
        with self.assertRaisesRegex(SystemExit, "no gap holds"):
            F.layout(w, F.elf_sections(big.replace(b".text.fn_0xxxx", b".text.fn_00500"))[0])

    def test_a_little_endian_layout_may_use_the_monitor_stream_and_a_big_endian_one_may_not(self):
        big = elf(extra=[(".text.fn_00500", M, bytes(0x100))])
        w = world(self.d.name)
        w.funcs.append((0x500, 8, "fn_00500"))
        w.sizes[0x500] = 8
        w.gzip_spans = [(0x340, 0x3C0)]
        secs = F.elf_sections(big)[0]
        for s in secs:
            if s.name == ".text.fn_00500":
                s.data = bytes(0x70)
        with self.assertRaisesRegex(SystemExit, "no gap holds"):
            F.layout(w, secs)
        offs = F.layout(w, secs, "<")
        self.assertTrue(0x340 <= offs[".text.fn_00500"] and offs[".text.fn_00500"] + 0x70 <= 0x3C0)

    def test_the_compiler_made_helpers_are_one_section_the_layout_places(self):
        e = elf(extra=[(F.HELPERS, M + 0x10, bytes(0x20))])
        secs = F.elf_sections(e)[0]
        offs = F.layout(self.w, secs)
        at = offs[F.HELPERS]
        self.assertTrue(any(lo <= at and at + 0x20 <= hi for lo, hi in self.w.code_spans))
        taken = [(offs[s.name], offs[s.name] + len(s.data)) for s in F.text_sections(secs)]
        self.assertFalse(any(at < b and a < at + 0x20 for a, b in taken))

    def test_the_image_carries_the_compiler_made_helpers_where_the_link_put_them(self):
        e = elf(extra=[(F.HELPERS, M + 0x120, bytes([0x55]) * 0x20)])
        img, mt, e = self.image(e)
        self.assertEqual(img[0x120:0x140], bytes([0x55]) * 0x20)
        self.assertEqual(self.errs(img, mt, e), [])
        img[0x125] ^= 1
        self.assertTrue(any("other bytes than .text.helpers" in x for x in self.errs(img, mt, e)))

    def test_any_other_unnamed_section_is_refused_by_the_layout(self):
        secs = F.elf_sections(elf(extra=[(".text.memcpy", M + 0x10, bytes(8))]))[0]
        with self.assertRaisesRegex(SystemExit, "cannot place: .text.memcpy"):
            F.layout(self.w, secs)

    def test_the_elf_check_catches_overlap_a_moved_pin_and_a_section_over_data(self):
        for kind, e, want in (
            ("clean", elf(), None),
            ("overlap", elf(moves={"fn_000c0": 0x110}), "overlap"),
            ("pin", elf(moves={"fn_00040": 0xC0}), "pinned fn_00040"),
            ("data", elf(moves={"fn_000c0": 0x180}), "runs over data"),
        ):
            with self.subTest(kind):
                errs = F.elf_check(self.w, *F.elf_sections(e)[::2])
                if want:
                    self.assertTrue(any(want in x for x in errs), errs)
                else:
                    self.assertEqual(errs, [])

    def test_the_elf_check_lets_little_endian_code_sit_in_the_monitor_stream(self):
        self.w.gzip_spans = [(0x340, 0x3C0)]
        e = elf(extra=[(F.HELPERS, M + 0x340, bytes(0x20))])
        secs = F.elf_sections(e)[0]
        self.assertTrue(any("runs over data" in x for x in F.elf_check(self.w, secs, ">")))
        self.assertEqual(F.elf_check(self.w, secs, "<"), [])

    def test_a_pinned_function_that_outgrew_its_span_cannot_move_if_hard_and_may_if_soft(self):
        secs = F.elf_sections(elf())[0]
        for s in secs:
            if s.name in (".text.fn_00100", ".text.fn_00040"):
                s.data = bytes(0x50)
        with self.assertRaisesRegex(SystemExit, "fn_00040 .reset. cannot move"):
            F.layout(self.w, secs)
        secs = F.elf_sections(elf())[0]
        for s in secs:
            if s.name == ".text.fn_00100":
                s.data = bytes(0x50)
        self.assertNotEqual(F.layout(self.w, secs)[".text.fn_00100"], 0x100)

    def test_the_image_has_every_pointer_and_j_word_at_the_new_address_and_checks_clean(self):
        img, mt, e = self.image()
        self.assertEqual(self.errs(img, mt, e), [])
        self.assertEqual(struct.unpack_from(">Q", img, 0x200)[0], 0xC0000000 << 32 | datamap.WINDOW + 0xE0)
        self.assertEqual(struct.unpack_from(">Q", img, 0x208)[0] & 0xFFFFFFFF, datamap.WINDOW + 0xE0 + 0x10)   # the label
        self.assertEqual(struct.unpack_from(">I", img, 0x240)[0], datamap.WINDOW + 0xE0)
        self.assertEqual(struct.unpack_from(">I", img, 0x08)[0], datamap.jump_word(0xE4))
        self.assertEqual(img[0x300:0x308], self.p[0x300:0x308])                                     # a dead table stays SGI's
        self.assertEqual(img[0x140:0x14C], b"hello world\0")
        self.assertIn("\nfn_000c0 0xe0 0x20 span=0x40 rb_fn_000c0_at_10=0x10\n", mt)

    def little_world(self):
        """The test port with a monitor stream at 0x340 (SGI's bytes there) that a little-endian image leaves out."""
        w = world(self.d.name)
        w.gzip_spans = [(0x340, 0x3C0)]
        w.spans = sorted([x for x in w.spans if x[0] + x[1] <= 0x340 or x[0] >= 0x3C0] + [(0x340, 0x80, "gzip")])
        p = bytearray(self.p)
        p[0x340:0x3C0] = b"\x1f\x8b" * 0x40
        return w, bytes(p)

    def test_a_little_endian_elf_gives_an_image_with_our_code_in_the_monitor_stream_and_none_of_sgis(self):
        w, p = self.little_world()
        e = elf(moves={"fn_000c0": 0x340}, little=True)
        img, mt = F.build_image(w, p, e)
        self.assertEqual(F.check(w, p, img, mt, e, self.src), [])
        self.assertEqual(img[0x340:0x360], code(0x20))
        self.assertNotIn(b"\x1f\x8b", img[0x360:0x3C0])
        # the vector table's j word is an instruction, so little-endian; a pointer is data and stays big-endian
        self.assertEqual(struct.unpack_from("<I", img, 0x08)[0], datamap.jump_word(0x344))
        self.assertEqual(struct.unpack_from(">I", img, 0x240)[0], datamap.WINDOW + 0x340)
        self.assertEqual(struct.unpack_from(">Q", img, 0x208)[0] & 0xFFFFFFFF, datamap.WINDOW + 0x340 + 0x10)

    def test_a_little_endian_image_holds_the_gp_table_as_a_load_reads_it_and_a_big_endian_one_as_sgi_stores_it(self):
        w = world(self.d.name, prof=dict(PROF, gp_cpu_order=True))
        want = [0xC0000000 << 32 | datamap.WINDOW + x for x in (0xE0, 0xF0, 0x100)]      # the table at 0x200, its label moved to 0xE0 + 0x10
        img, mt = F.build_image(w, self.p, elf(little=True))
        self.assertEqual(F.check(w, self.p, img, mt, elf(little=True), self.src), [])
        self.assertEqual([struct.unpack_from("<Q", img, 0x200 + 8 * i)[0] for i in range(3)], want)
        img, mt = F.build_image(w, self.p, elf())
        self.assertEqual([struct.unpack_from(">Q", img, 0x200 + 8 * i)[0] for i in range(3)], want)

    def test_a_little_endian_image_with_the_gp_table_left_in_sgis_order_fails(self):
        w = world(self.d.name, prof=dict(PROF, gp_cpu_order=True))
        e = elf(little=True)
        img, mt = F.build_image(w, self.p, e)
        img = bytearray(img)
        img[0x200:0x208] = img[0x200:0x208][::-1]
        self.assertTrue(any("pointer at 0x200" in x for x in F.check(w, self.p, bytes(img), mt, e, self.src)))

    def test_the_gp_table_window_is_what_a_16_bit_offset_from_gp_reaches_and_only_for_a_port_that_loads_it_raw(self):
        w = world(self.d.name, prof=dict(PROF, gp_cpu_order=True))
        w.gp, w.length = 0x16F740, 0x1686A8
        self.assertEqual(w.cpu_order_window("<"), (0x167740, 0x1686A8))
        self.assertIsNone(w.cpu_order_window(">"))
        w.prof = PROF
        self.assertIsNone(w.cpu_order_window("<"))
        self.assertTrue(F.PORTS["ip27"]["gp_cpu_order"] and F.PORTS["ip35"]["gp_cpu_order"])

    def test_the_copy_end_words_sit_in_the_gp_table_so_a_little_endian_image_holds_them_in_the_cpu_order(self):
        w = world(self.d.name, prof=dict(PROF, gp_cpu_order=True, words=(0x380, 0x388)))
        img = bytearray(self.p)
        img[0x380:0x390] = struct.pack("<QQ", 0xC00000001FC00000 + 0x3D0, 0xC00000001FC00000)
        self.assertEqual(w.copy_end(bytes(img), "<"), 0x3D0)
        img[0x380:0x390] = struct.pack(">QQ", 0xC00000001FC00000 + 0x3D0, 0xC00000001FC00000)
        self.assertEqual(w.copy_end(bytes(img), ">"), 0x3D0)

    def test_a_big_endian_elf_keeps_the_monitor_stream(self):
        w, p = self.little_world()
        img, mt = F.build_image(w, p, elf())
        self.assertEqual(img[0x340:0x3C0], p[0x340:0x3C0])

    def test_a_little_endian_image_with_a_changed_j_word_fails(self):
        w, p = self.little_world()
        e = elf(little=True)
        img, mt = F.build_image(w, p, e)
        img = bytearray(img)
        img[0x08:0x0C] = struct.pack(">I", datamap.jump_word(0xE4))
        self.assertTrue(any("j word" in x for x in F.check(w, p, bytes(img), mt, e, self.src)))

    def test_the_layers_flash_is_not_given_to_code(self):
        w, _ = self.little_world()
        w.prof = dict(w.prof, le_reserve=(0x340, 0x3A0))
        self.assertEqual(w.spans_for(">"), w.code_spans)
        self.assertEqual(w.spans_for("<"), w.code_spans + [(0x3A0, 0x3C0)])
        e = elf(extra=[(F.HELPERS, M + 0x340, bytes(0x20))], little=True)
        self.assertTrue(any("runs over data" in x for x in F.elf_check(w, F.elf_sections(e)[0], "<")))

    def test_the_map_is_the_comparers(self):
        _, mt, _ = self.image()
        import sys
        sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "compare"))
        import promtrace
        link = promtrace.parse_link_map(mt)
        self.assertEqual(link.named(0xE0 + 4), 0xC0 + 4)

    def test_a_map_line_carries_the_sgi_span_and_an_overflow_piece_names_its_function(self):
        post = (".text.ovf.fn_000c0.post", M + 0x120, code(0x10))
        img, mt, e = self.image(elf(extra=[post]))
        self.assertIn("\nfn_000c0 0xe0 0x20 span=0x40 ", mt)
        self.assertIn("\nfn_000c0 0x120 0x10 piece\n", mt)            # the function's own offset, not one that continues the main piece
        self.assertEqual(self.errs(img, mt, e), [])
        self.assertEqual(struct.unpack_from(">Q", img, 0x200)[0], 0xC0000000 << 32 | datamap.WINDOW + 0xE0)   # pointers go to the main piece
        sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "compare"))
        import promtrace
        link = promtrace.parse_link_map(mt)
        self.assertEqual((link.named(0xE0 + 0x1C), link.named(0x120 + 4)), (0xC0 + 0x1C, 0xC0))

    def test_a_label_at_the_end_of_a_section_is_in_the_map(self):
        _, mt, _ = self.image(elf(label=0xE0 + 0x20))
        self.assertIn("\nfn_000c0 0xe0 0x20 span=0x40 rb_fn_000c0_at_10=0x20\n", mt)

    def test_a_label_inside_an_overflow_piece_is_resolved_to_the_piece(self):
        post = (".text.ovf.fn_000c0.post", M + 0x120, code(0x10))
        img, mt, e = self.image(elf(extra=[post], label=0x124))
        self.assertIn("\nfn_000c0 0x120 0x10 piece rb_fn_000c0_at_10=0x4\n", mt)
        self.assertEqual(struct.unpack_from(">Q", img, 0x208)[0] & 0xFFFFFFFF, datamap.WINDOW + 0x124)   # the table entry for fn_000c0+0x10
        self.assertEqual(self.errs(img, mt, e), [])
        img[0x208:0x210] = struct.pack(">II", 0xC0000000, datamap.WINDOW + 0xE0 + 0x10)                   # main piece + the addend
        self.assertTrue(any("0x208" in x for x in self.errs(img, mt, e)))

    def test_a_piece_left_at_a_wrong_place_in_the_map_fails(self):
        post = (".text.ovf.fn_000c0.post", M + 0x120, code(0x10))
        img, mt, e = self.image(elf(extra=[post]))
        self.assertTrue(any("different sections" in x for x in self.errs(img, mt.replace("0x120 0x10", "0x130 0x10"), e)))

    def test_a_code_pointer_left_at_its_sgi_value_fails(self):
        img, mt, e = self.image()
        img[0x200:0x208] = self.p[0x200:0x208]
        self.assertTrue(any("pointer at 0x200" in x for x in self.errs(img, mt, e)))

    def test_a_32_bit_address_and_a_label_pointer_left_unrelocated_fail(self):
        img, mt, e = self.image()
        img[0x240:0x244] = self.p[0x240:0x244]
        img[0x208:0x210] = self.p[0x208:0x210]
        errs = self.errs(img, mt, e)
        self.assertTrue(any("pointer at 0x240" in x for x in errs) and any("pointer at 0x208" in x for x in errs), errs)

    def test_a_pointer_to_the_wrong_function_fails(self):
        img, mt, e = self.image()
        img[0x200:0x208] = struct.pack(">Q", 0xC0000000 << 32 | datamap.WINDOW + 0x100)
        self.assertTrue(any("pointer at 0x200" in x for x in self.errs(img, mt, e)))

    def test_a_j_word_left_at_sgis_target_fails(self):
        img, mt, e = self.image()
        img[0x08:0x0C] = self.p[0x08:0x0C]
        self.assertTrue(any("j word at 0x8" in x for x in self.errs(img, mt, e)))

    def test_a_pinned_section_that_moved_fails(self):
        img, mt, e = self.image(elf(moves={"fn_00040": 0xC0, "fn_000c0": 0x40}))
        errs = self.errs(img, mt, e)
        self.assertTrue(any("pinned fn_00040" in x and "moved" in x for x in errs), errs)

    def test_a_soft_pinned_function_may_move_only_by_growing(self):
        img, mt, e = self.image(elf(moves={"fn_00100": 0x120}))
        self.assertTrue(any("pinned fn_00100" in x for x in self.errs(img, mt, e)))

    def test_a_code_entry_with_no_section_fails(self):
        img, mt, e = self.image(elf(drop=("fn_000c0",)))
        self.assertTrue(any("fn_000c0 has no section" in x for x in self.errs(img, mt, e)))

    def test_a_function_missing_from_fixed_txt_fails(self):
        img, mt, e = self.image()
        w = world(self.d.name, fixed="fn_00000 vector\nfn_00040 reset\nfn_00080 k1alias\n")
        errs = self.errs(img, mt, e, w)
        self.assertTrue(any("fn_00100 (precopy)" in x and "fixed.txt" in x for x in errs), errs)
        w = world(self.d.name, fixed=FIXED.replace("fn_00000 vector\n", ""))
        self.assertTrue(any("fn_00000 (vector)" in x for x in self.errs(img, mt, e, w)))

    def test_a_function_called_through_the_reset_alias_must_be_listed(self):
        img, mt, e = self.image()
        w = world(self.d.name, fixed=FIXED.replace("fn_00080 k1alias\n", ""))
        self.assertTrue(any("fn_00080 (k1alias)" in x for x in self.errs(img, mt, e, w)))

    def test_code_that_runs_after_the_copy_must_lie_inside_the_copied_range(self):
        w = world(self.d.name, prof=dict(PROF, window=0xC0))
        img, mt, e = self.image(w=w)
        errs = self.errs(img, mt, e, w)
        self.assertTrue(any(".text.fn_00100" not in x and "past the copied range" in x for x in errs), errs)
        self.assertFalse(any(".text.fn_00100" in x for x in errs))          # only before the copy: may sit anywhere

    def test_a_section_over_another_fails_and_one_over_data_is_refused(self):
        img, mt, e = self.image(elf(moves={"fn_000c0": 0xF0}))
        self.assertTrue(any("overlap" in x for x in self.errs(img, mt, e)))
        with self.assertRaisesRegex(SystemExit, "not inside the code spans"):
            self.image(elf(moves={"fn_000c0": 0x130}))

    def test_a_changed_data_byte_fails(self):
        img, mt, e = self.image()
        img[0x143] ^= 1
        self.assertTrue(any("neither SGI's nor a rewritten pointer" in x for x in self.errs(img, mt, e)))

    def test_a_section_the_link_has_no_rule_for_is_refused(self):
        with self.assertRaisesRegex(SystemExit, "cannot place"):
            self.image(elf(extra=[(".text.memcpy", M + 0x180, bytes(8))]))

    def test_a_function_in_an_adjacent_range_is_pinned_and_cannot_outgrow_its_span(self):
        (Path(self.d.name) / "adjacent.txt").write_text("# a run of readers\n0xc0 0xc1 entered by a computed jump\n")
        w = F.World("ip35", self.d.name)
        w.prof = PROF
        secs = F.elf_sections(elf())[0]
        self.assertEqual(F.required_pins(w, secs, self.src)[0xC0], ["adjacent"])
        w.fixed = F.read_fixed("fn_000c0 adjacent\n")
        for s in secs:
            if s.name == ".text.fn_000c0":
                s.data = bytes(0x50)
        with self.assertRaisesRegex(SystemExit, "fn_000c0 .adjacent. cannot move"):
            F.layout(w, secs)

    def stale(self, sgi, ours, little=False):
        """The check's complaints about the address constants of fn_00100 when SGI's function builds `sgi` and ours `ours` (instruction words),
        with fn_000c0 moved to 0xe0 (its label at 0xf0) and the rest where SGI had them."""
        p = bytearray(self.p)
        p[0x100:0x100 + 4 * len(sgi)] = asm(*sgi)
        e = elf(bodies={"fn_00100": asm(*ours, little=little)}, little=little)
        img, mt = F.build_image(self.w, bytes(p), e)
        return [x for x in F.check(self.w, bytes(p), img, mt, e, self.src) if "builds SGI's flash address" in x]

    def test_a_flash_address_left_as_sgis_for_a_function_that_moved_fails(self):
        words = [lui(8, 0x1FC0), daddiu(8, 8, 0xC0)]
        for little in (False, True):
            errs = self.stale(words, words, little)
            self.assertEqual(len(errs), 1, errs)
            self.assertIn("0x1fc000c0", errs[0])
            self.assertIn("fn_000c0 moved to 0xe0", errs[0])

    def test_the_mapped_64_bit_form_and_an_address_inside_a_moved_function_fail_too(self):
        words = [lui(8, 0xC000), daddiu(8, 8, 0), DSLL32 | 8 << 16 | 8 << 11, lui(9, 0x1FC0), daddiu(9, 9, 0xD0), 8 << 21 | 9 << 16 | 8 << 11 | DADD]
        errs = self.stale(words, words)
        self.assertEqual(len(errs), 1, errs)
        self.assertIn("0x1fc000d0", errs[0])

    def test_an_address_taken_from_a_symbol_or_naming_a_function_that_stayed_passes(self):
        sgi = [lui(8, 0x1FC0), daddiu(8, 8, 0xC0)]
        for at in (0xE0, 0xF0):                                          # fn_000c0 where it moved, and the label inside it
            self.assertEqual(self.stale(sgi, [lui(8, 0x1FC0), daddiu(8, 8, at)]), [], hex(at))
        stayed = [lui(8, 0x1FC0), daddiu(8, 8, 0x50)]                    # inside fn_00040, which did not move
        self.assertEqual(self.stale(stayed, stayed), [])

    def test_a_call_ends_what_the_caller_saved_registers_held(self):
        words = [lui(8, 0x1FC0), JAL, NOP, daddiu(8, 8, 0xC0)]
        self.assertEqual(self.stale(words, words), [])

    def test_a_port_that_does_not_ask_for_the_check_is_not_failed_by_it(self):
        self.w.prof = dict(PROF, stale_check=False)
        words = [lui(8, 0x1FC0), daddiu(8, 8, 0xC0)]
        self.assertEqual(self.stale(words, words), [])

    def test_every_port_asks_for_the_check(self):
        self.assertEqual({p: v["stale_check"] for p, v in F.PORTS.items()}, {"ip27": True, "ip35": True})

    def test_pinned_lists_each_class_from_its_source(self):
        secs = F.elf_sections(elf())[0]
        need = F.required_pins(self.w, secs, self.src)
        self.assertEqual(need, {0: ["vector"], 0x40: ["reset"], 0x80: ["k1alias"], 0x100: ["precopy"]})


def reads_writes(x):
    """(registers read, registers written) by the MIPS IV instruction word `x`, as far as a call's aftermath needs."""
    op, rs, rt, rd, fn = x >> 26, x >> 21 & 31, x >> 16 & 31, x >> 11 & 31, x & 63
    if op == 0:
        if fn in (8, 9, 0x11, 0x13):                                  # jr, jalr, mthi, mtlo
            return {rs}, {rd} if fn == 9 else set()
        if fn in (0x10, 0x12):                                        # mfhi, mflo
            return set(), {rd}
        if 0x18 <= fn <= 0x1F or fn in (0xC, 0xD, 0xF) or 0x30 <= fn <= 0x36:
            return {rs, rt}, set()                                    # multiply, divide, syscall, break, sync, traps
        return {rs, rt}, {rd}
    if op == 0x0F:
        return set(), {rt}
    if op in (1, 6, 7, 0x16, 0x17):
        return {rs}, set()
    if op in (4, 5, 0x14, 0x15, 0x1C):
        return {rs, rt}, {rd} if op == 0x1C else set()
    if op in (0x10, 0x11, 0x12):                                      # coprocessor moves
        return ({rt}, set()) if rs in (4, 5, 6, 7) else (set(), {rt} if rs < 4 else set())
    if op in (0x1A, 0x1B, 0x22, 0x26):                                # ldl, ldr, lwl, lwr merge into rt
        return {rs, rt}, {rt}
    if 0x20 <= op <= 0x27 or op in (0x30, 0x34, 0x37):
        return {rs}, {rt}
    if op in (0x28, 0x29, 0x2B, 0x2C, 0x2D, 0x2E, 0x3F, 0x38, 0x3C, 0x2A):
        return {rs, rt}, {rt} if op in (0x38, 0x3C) else set()
    if op >= 0x28:                                                    # cache, floating-point loads and stores
        return {rs}, set()
    return {rs}, {rt} if op >= 8 else set()


def stale_reads(order, bodies):
    """{(caller, callee, register)}: after a `jal`, the caller reads a register the callee (and what it calls) may write before writing it,
    in a straight line up to the next branch. `bodies` maps a name to (address, instruction words). `$v0`, `$v1`, `$ra` and the
    registers a callee keeps are left out, and an unknown target writes every other register."""
    by = {a: n for n, (a, _) in bodies.items()}
    kept = {0, 2, 3, 28, 29, 30, 31} | set(range(16, 24))
    memo = {}

    def target(a, i, x):
        return by.get((a + 4 * i) & ~0xFFFFFFF | (x & 0x3FFFFFF) << 2)

    def writes(n, seen=()):
        if n not in memo:
            a, words = bodies[n]
            out = set()
            for i, x in enumerate(words):
                out |= reads_writes(x)[1]
                if x >> 26 in (2, 3) or x >> 26 == 0 and x & 63 == 9:
                    t = target(a, i, x) if x >> 26 != 0 else None
                    out |= set(range(32)) if t is None else writes(t, seen + (n,)) if t not in seen + (n,) else set()
            memo[n] = out
        return memo[n]

    found = set()
    for n, (a, words) in bodies.items():
        for i, x in enumerate(words):
            t = target(a, i, x) if x >> 26 == 3 else None
            lost = writes(t) - kept if t else set()
            for y in words[i + 2:] if lost else ():
                r, w = reads_writes(y)
                found |= {(n, t, reg) for reg in r & lost}
                lost -= w | r
                if y >> 26 in (1, 2, 3, 4, 5, 6, 7, 0x14, 0x15, 0x16, 0x17) or y >> 26 == 0 and y & 63 in (8, 9) or not lost:
                    break
    return found


class Committed(unittest.TestCase):
    """Each port's committed files against the user's payload and a free-linked build of our code."""

    def run_port(self, port, var, elf_var):
        pay, elf_path = os.environ.get(var), os.environ.get(elf_var)
        if not (pay and elf_path):
            self.skipTest("%s and %s not set" % (var, elf_var))
        root = Path(__file__).resolve().parents[2] / port / "prom"
        w, payload_ = F.World(port, root), Path(pay).read_bytes()
        e = Path(elf_path).read_bytes()
        image, mt = F.build_image(w, payload_, e)
        self.assertEqual(F.check(w, payload_, image, mt, e, F.source_texts(root)), [])
        secs = F.elf_sections(e)[0]
        self.assertEqual(F.required_pins(w, secs, F.source_texts(root)).keys(), w.fixed.keys(), "fixed.txt is stale: freelink.py pinned")

    def le_port(self, port):
        up = port.upper()
        pay, elf_path = os.environ.get(up + "PROM_PAYLOAD"), os.environ.get(up + "PROM_LE_FREE_ELF")
        if not (pay and elf_path):
            self.skipTest("%sPROM_PAYLOAD and %sPROM_LE_FREE_ELF not set" % (up, up))
        w = F.World(port, Path(__file__).resolve().parents[2] / port / "prom")
        payload_, e = Path(pay).read_bytes(), Path(elf_path).read_bytes()
        image, _ = F.build_image(w, payload_, e)
        return w, payload_, e, image

    def le_pointers_read_as_addresses(self, port, most):
        w, payload_, _, image = self.le_port(port)
        lo, hi = w.cpu_order_window("<")
        n = 0
        for off, size, kind in w.spans:
            for at in range(max(off + 7 & ~7, lo), min(off + size, hi) - 7, 8) if kind == "ptr" else ():
                v = struct.unpack_from("<Q", image, at)[0]
                self.assertTrue(v == 0 or v >> 32 == 0xC0000000, "%#x reads %#x" % (at, v))      # the flash window, or another mapped one
                n += v != 0
        self.assertGreater(n, most)

    def le_every_slot_reads_as_sgis_ld_does(self, port):
        w, payload_, e, image = self.le_port(port)
        lo, hi = w.cpu_order_window("<")
        order, code, _, syms = datamap.elf_image(e)
        moved = {r[0] for r in w.relocs}
        slots, other = set(), []
        tables = syms["rb_fn_04e8c"] + 0xF4 if port == "ip35" else 0     # the cache-lock pad ends in constant tables (SGI 0x4f80 to 0x5010), not instructions
        for base, text in code:
            for i in range(0, len(text) - 3, 4):
                if tables and tables <= base + i < tables + 0x90:
                    continue
                x = struct.unpack_from(order + "I", text, i)[0]
                op, rs, imm = x >> 26, x >> 21 & 31, x & 0xFFFF
                if rs != 28 or op == 0 or op < 0x20 and op not in (0x09, 0x19):
                    continue
                at = w.gp + (imm - 0x10000 if imm & 0x8000 else imm)
                if op == 0x37 and at % 8 == 0 and lo <= at < hi:
                    slots.add(at)
                elif lo <= at < hi:
                    other.append((i, op, at))     # a store, a narrower load or an address made from gp: it would see the swap
        self.assertEqual(other, [])
        self.assertGreater(len(slots), 200)
        for at in sorted(slots):
            got = struct.unpack_from("<Q", image, at)[0]
            if at in moved:
                self.assertEqual(got >> 32, 0xC0000000, hex(at))
            else:
                self.assertEqual(got, struct.unpack_from(">Q", payload_, at)[0], hex(at))

    def test_ip35_le_runs_the_code_it_would_lock_from_memory(self):
        """How a little-endian R10000 lays out Index Store Data is not established, so the LE build runs the code 0x4980 would lock
        into the secondary cache from memory: no cache instruction in it."""
        le_path = os.environ.get("IP35PROM_LE_FREE_ELF")
        if not le_path:
            self.skipTest("IP35PROM_LE_FREE_ELF not set")
        order, code, _, syms = datamap.elf_image(Path(le_path).read_bytes())
        a = syms["rb_fn_04980"]
        nxt = min(v for v in syms.values() if v > a)
        base, text = next((b, t) for b, t in code if b <= a < b + len(t))
        words = struct.unpack_from(order + "%dI" % ((nxt - a) // 4), text, a - base)
        self.assertEqual([hex(w) for w in words if w >> 26 == 0x2F], [])

    def test_ip35_le_handover_carries_on_after_starting_a_processor(self):
        """0x4854 returns through the address its caller passed, so a Rust body the compiler sees ends in a no-return jump; the hand-over's
        call to it was then its last instruction, and the master ran on into the next function once the first processor started."""
        le_path = os.environ.get("IP35PROM_LE_FREE_ELF")
        if not le_path:
            self.skipTest("IP35PROM_LE_FREE_ELF not set")
        order, code, _, syms = datamap.elf_image(Path(le_path).read_bytes())
        if "rb_nt_handover" not in syms:
            self.skipTest("built without nt-handover")
        target = syms["rb_fn_04854"]
        # the call sits in the hand-over or in a function it was split into (Board::launch once it grew a wait loop)
        starts = sorted(set(syms.values()))
        calls = []
        for base, text in code:
            for i, w in enumerate(struct.unpack_from(order + "%dI" % (len(text) // 4), text)):
                pc = base + 4 * i
                if w >> 26 == 3 and (pc & ~0xFFFFFFF | (w & 0x3FFFFFF) << 2) == target:
                    start = max(x for x in starts if x <= pc)
                    if any("handover" in n for n, v in syms.items() if v == start):
                        calls.append((pc, min(x for x in starts if x > pc)))
        self.assertTrue(calls)
        self.assertEqual([hex(pc) for pc, end in calls if pc + 8 >= end], [])

    def test_ip35_le_keeps_no_frame_where_the_reset_path_runs_with_sp_zero(self):
        """A reset-vector processor has `$sp` zero until 0x5010 or 0x518c sets it. Every function it reaches before that is frameless in SGI's
        build; out-of-line byte-order helpers gave six of them a frame, and the first `sd $ra,-8($sp)` of wait_scratch1_idle faulted."""
        be_path, le_path = os.environ.get("IP35PROM_ELF"), os.environ.get("IP35PROM_LE_FREE_ELF")
        if not (be_path and le_path):
            self.skipTest("IP35PROM_ELF and IP35PROM_LE_FREE_ELF not set")
        stack_setters = {"rb_fn_698dc", "rb_fn_69438", "rb_fn_05608", "rb_fn_05010", "rb_fn_0518c"}

        def functions(path):
            order, code, _, syms = datamap.elf_image(Path(path).read_bytes())
            starts = sorted((a, n) for n, a in syms.items() if re.fullmatch(r"rb_fn_[0-9a-f]+", n))
            bodies = {}
            for (a, n), nxt in zip(starts, starts[1:] + [(1 << 64, "")]):
                for base, text in code:
                    if base <= a < base + len(text):
                        words = struct.unpack_from(order + "%dI" % ((min(nxt[0], base + len(text)) - a) // 4), text, a - base)
                        bodies[n] = (a, words)
            return bodies

        def uses_sp(words):
            return any(x >> 26 >= 0x20 and x >> 21 & 31 == 29 or x >> 26 in (8, 9, 0x18, 0x19) and 29 in (x >> 21 & 31, x >> 16 & 31) for x in words)

        be, le = functions(be_path), functions(le_path)
        by_addr = {a: n for n, (a, _) in be.items()}
        todo, seen = [n for n in be if re.fullmatch(r"rb_fn_00[0-4][0-9a-f]{2}", n)], set()
        while todo:
            n = todo.pop()
            if n in seen:
                continue
            seen.add(n)
            a, words = be[n]
            if uses_sp(words) and not re.fullmatch(r"rb_fn_00[0-4][0-9a-f]{2}", n):
                continue
            for i, x in enumerate(words):
                if x >> 26 in (2, 3):                    # j, jal: calls in address order, up to the call that sets the stack
                    t = by_addr.get((a + 4 * i) & ~0xFFFFFFF | (x & 0x3FFFFFF) << 2)
                    if t in stack_setters:
                        break
                    if t:
                        todo.append(t)
        framed = sorted(n for n in seen if n in le and uses_sp(le[n][1]) and not uses_sp(be[n][1]))
        self.assertGreater(len(seen), 60)
        self.assertEqual(framed, [])

    def test_ip35_no_call_leaves_a_register_the_callee_wrote_for_the_caller_to_read(self):
        """A `jal` inside our `asm!` keeps whatever the compiler held in a register the callee writes and the block does not name (`$1`, which
        Rust cannot name, or a register the little-endian callee needs more of): slave_wait_and_run and launch_slave_task lost the node and the entry
        that way. Each caller's read of such a register before writing it must also be in SGI's code."""
        pay, be_path, le_path = (os.environ.get(v) for v in ("IP35PROM_PAYLOAD", "IP35PROM_ELF", "IP35PROM_LE_FREE_ELF"))
        if not (pay and be_path and le_path):
            self.skipTest("IP35PROM_PAYLOAD, IP35PROM_ELF and IP35PROM_LE_FREE_ELF not set")
        root = Path(__file__).resolve().parents[2] / "ip35" / "prom"
        stock = Path(pay).read_bytes()
        funcs = [(o, n, name) for o, n, name in datamap.read_functions(root / "functions.txt")]
        sgi = stale_reads(">", {name: (M + o, struct.unpack_from(">%dI" % (n // 4), stock, o)) for o, n, name in funcs})
        for path in (be_path, le_path):
            order, code, _, syms = datamap.elf_image(Path(path).read_bytes())
            starts = sorted((a, n[3:]) for n, a in syms.items() if re.fullmatch(r"rb_fn_[0-9a-f]+", n))
            bodies = {}
            for (a, n), nxt in zip(starts, starts[1:] + [(1 << 64, "")]):
                for base, text in code:
                    if base <= a < base + len(text):
                        bodies[n] = (a, struct.unpack_from(order + "%dI" % ((min(nxt[0], base + len(text)) - a) // 4), text, a - base))
            self.assertEqual(sorted(stale_reads(order, bodies) - sgi), [], path)

    def test_ip35_le_pointers_in_the_gp_table_read_as_addresses(self):
        self.le_pointers_read_as_addresses("ip35", 300)

    def test_ip35_le_every_slot_our_code_loads_through_gp_reads_as_sgis_ld_does(self):
        self.le_every_slot_reads_as_sgis_ld_does("ip35")

    def test_ip27_le_pointers_in_the_gp_table_read_as_addresses(self):
        self.le_pointers_read_as_addresses("ip27", 200)

    def test_ip27_le_every_slot_our_code_loads_through_gp_reads_as_sgis_ld_does(self):
        self.le_every_slot_reads_as_sgis_ld_does("ip27")

    def test_ip27_le_text_base_and_copy_length_read_as_sgis_ld_does(self):
        """The text-base pointer at gp-31152 (flash 0xdd678) and the copy's end and start words (0xdd700): the first load of read_device_bytes
        took 0xd0ddcd1f000000c0 for the first, and the byte sums over the copy are taken over the length the second pair gives."""
        w, payload_, _, image = self.le_port("ip27")
        self.assertEqual(struct.unpack_from("<Q", image, 0xDD678)[0], 0xC00000001FCDDDD0)
        self.assertEqual(w.copy_end(image, "<"), len(payload_))

    def test_ip27(self):
        self.run_port("ip27", "IP27PROM_PAYLOAD", "IP27PROM_FREE_ELF")

    def test_ip35(self):
        self.run_port("ip35", "IP35PROM_PAYLOAD", "IP35PROM_FREE_ELF")


if __name__ == "__main__":
    unittest.main()
