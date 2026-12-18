"""Run: python3 -m unittest test_freelink (from this directory).

A hand-made port (no SGI bytes): five functions, a vector `j` word, pointer tables and a 32-bit address, linked freely
by tools/pack/freelink.py. IP27PROM_PAYLOAD and IP35PROM_PAYLOAD with IP27PROM_FREE_ELF and IP35PROM_FREE_ELF (builds with
`build.sh --layout free`) also run each port's committed files against the user's payload."""
import os
import struct
import sys
import tempfile
import unittest
from pathlib import Path

import datamap
import freelink as F

M = F.MAPPED
FUNCS = [(0x00, 0x08, "fn_00000"), (0x40, 0x40, "fn_00040"), (0x80, 0x40, "fn_00080"), (0xC0, 0x40, "fn_000c0"), (0x100, 0x40, "fn_00100")]
PROF = dict(F.PORTS["ip35"], vector_end=0x40, reset=0x40, walk=(), window=0x400, sum_byte=None)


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


def elf(moves=None, drop=(), extra=(), label=None, little=False):
    secs, syms = [], []
    for fn, (name, off, ln) in OURS.items():
        off = (moves or {}).get(fn, off)
        if fn not in drop:
            secs.append((name, M + off, code(ln)))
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

    def test_pinned_lists_each_class_from_its_source(self):
        secs = F.elf_sections(elf())[0]
        need = F.required_pins(self.w, secs, self.src)
        self.assertEqual(need, {0: ["vector"], 0x40: ["reset"], 0x80: ["k1alias"], 0x100: ["precopy"]})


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

    def test_ip27(self):
        self.run_port("ip27", "IP27PROM_PAYLOAD", "IP27PROM_FREE_ELF")

    def test_ip35(self):
        self.run_port("ip35", "IP35PROM_PAYLOAD", "IP35PROM_FREE_ELF")


if __name__ == "__main__":
    unittest.main()
