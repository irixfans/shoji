"""Run: python3 -m unittest test_datamap (from this directory).

IP27PROM_PAYLOAD and IP35PROM_PAYLOAD (promkit's unpacked CPU PROM segments) also run the committed maps against them,
and IP27PROM_ELF and IP35PROM_ELF (our builds) check each map's tables against our code."""
import contextlib
import io
import os
import shutil
import struct
import tempfile
import unittest
from pathlib import Path

import datamap

FUNCS = [(0x00, 0x40, "fn_00000"), (0x40, 0x40, "fn_00040"), (0x80, 0x100, "data_00080")]
HERE = Path(__file__).resolve().parent


def ptr(off):
    return struct.pack(">II", 0xC0000000, datamap.WINDOW + off)


def payload():
    """0x00-0x80 code, then a data span with text, a pointer table, a flash address in a record and zero fill."""
    p = bytearray(0x208)
    p[:0x80] = b"\x3c" * 0x80
    p[0x80:0x8C] = b"hello world\0"
    p[0x90:0xB0] = ptr(0x00) + ptr(0x50) + bytes(8) + ptr(0x80)     # an entry, a label inside fn_00040, a null, data
    p[0xB0:0xB8] = struct.pack(">II", 0x1FC00000 + 0x44, 0x1234)    # a 32-bit address into fn_00040 and a number
    p[0xB8:0xC0] = ptr(0x40)                                        # a second entry
    p[0x180:0x188] = ptr(0x1F0)                                     # a pointer past the functions, not a code pointer
    return bytes(p)


def classify(p=None, funcs=FUNCS, mon=None):
    return datamap.classify(p or payload(), funcs, datamap.data_functions(funcs), mon)[:2]


class Jumps(unittest.TestCase):
    """The vector table's `j` words are instructions in data bytes: the map lists them by target."""
    p = bytearray(payload())
    p[0xC0:0xC4] = struct.pack(">I", datamap.jump_word(0x44))      # into fn_00040
    p[0xC8:0xCC] = struct.pack(">I", datamap.jump_word(0x1F0))     # past the functions
    p[0x1C0:0x1C4] = struct.pack(">I", datamap.jump_word(0x00))    # beyond the vector area
    p = bytes(p)

    def listed(self, vector_end=0x100):
        return datamap.classify(self.p, FUNCS, datamap.data_functions(FUNCS), None, vector_end)

    def test_only_a_j_word_in_the_vector_area_that_lands_in_a_function_is_listed(self):
        self.assertEqual(self.listed()[2], [(0xC0, "fn_00040", 4)])
        self.assertEqual(self.listed(0)[2], [])

    def test_a_j_word_is_written_afresh_from_the_new_address_of_its_target(self):
        spans, relocs, jumps = self.listed()
        out = datamap.build(self.p, spans, relocs, lambda f, a: 0x1000 + a, jumps=jumps)
        self.assertEqual(struct.unpack_from(">I", out, 0xC0)[0], datamap.jump_word(0x1004))
        self.assertEqual(out[0xC8:0xCC], self.p[0xC8:0xCC])

    def test_the_map_round_trips_its_jump_lines_and_a_wrong_target_fails_the_check(self):
        spans, relocs, jumps = self.listed()
        text = datamap.dumps(self.p, spans, relocs, "ip00", jumps=jumps)
        self.assertIn("jump 0x000c0 fn_00040+0x4\n", text)
        self.assertEqual(datamap.load_jumps(text), jumps)
        datamap.check(self.p, text)
        with self.assertRaisesRegex(SystemExit, "differs"):
            datamap.check(self.p, text.replace("jump 0x000c0 fn_00040+0x4", "jump 0x000c0 fn_00000+0x4"))


class Classify(unittest.TestCase):
    def test_every_byte_has_one_kind_and_the_spans_tile_the_payload(self):
        spans, _ = classify()
        self.assertEqual([k for _, _, k in spans], ["code", "str", "ptr", "tab", "ptr", "zero", "ptr", "zero"])
        pos = 0
        for off, ln, _ in spans:
            self.assertEqual(off, pos)
            pos += ln
        self.assertEqual(pos, len(payload()))

    def test_kinds_of_the_data_span(self):
        spans, _ = classify()
        by = {off: k for off, _, k in spans}
        self.assertEqual(by[0x00], "code")
        self.assertEqual(by[0x80], "str")           # the text and its padding to the table
        self.assertEqual(by[0x90], "ptr")
        self.assertEqual(by[0xB0], "tab")
        self.assertEqual(by[0xC0], "zero")

    def test_code_pointers_are_listed_with_their_function_and_addend(self):
        _, relocs = classify()
        self.assertEqual(relocs, [(0x90, 8, "fn_00000", 0), (0x98, 8, "fn_00040", 0x10), (0xB0, 4, "fn_00040", 4),
                                  (0xB8, 8, "fn_00040", 0)])

    def test_a_pointer_to_data_or_past_the_functions_is_not_a_code_pointer(self):
        _, relocs = classify()
        self.assertNotIn(0xA8, [r[0] for r in relocs])             # the pointer to the data span
        self.assertNotIn(0x180, [r[0] for r in relocs])

    def test_a_data_function_is_not_code(self):
        spans, _ = classify()
        self.assertEqual([s for s in spans if s[2] == "code"], [(0, 0x80, "code")])

    def test_text_needs_a_terminator_and_four_characters(self):
        p = bytearray(payload())
        p[0xC0:0xC4] = b"abc\0"                      # three characters
        p[0xD0:0xD6] = b"abcdef"                     # no terminator: runs into the numbers that follow
        p[0xD6:0xD8] = b"\x01\x02"
        spans, _ = classify(bytes(p))
        kinds = {off: k for off, _, k in spans}
        self.assertNotEqual(kinds.get(0xC0), "str")
        self.assertNotIn("str", [k for off, ln, k in spans if 0xC0 <= off < 0x180])

    def test_a_short_gap_of_zeros_stays_in_the_table(self):
        p = bytearray(payload())
        p[0xB0:0xC0] = bytes([1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 4, 0, 0, 5])
        spans, _ = classify(bytes(p))
        self.assertIn((0xB0, 0x10, "tab"), spans)

    def test_a_flash_address_whose_last_byte_is_zero_stays_in_one_span(self):
        p = bytearray(payload())
        p[0xB0:0xB4] = struct.pack(">I", datamap.WINDOW + 0x40)
        p[0xB4:0xB8] = bytes(4)
        spans, relocs = classify(bytes(p))
        self.assertIn((0xB0, 4, "fn_00040", 0), relocs)
        self.assertTrue(any(off <= 0xB0 and off + ln >= 0xB4 for off, ln, _ in spans))

    def test_data_functions_come_from_data_names_and_the_subsystem_rows_that_say_so(self):
        funcs = FUNCS + [(0x200, 8, "fn_00200"), (0x208, 8, "fn_00208")]
        tsv = ("# offset\tsubsystem\tname\tpurpose\tevidence\n"
               "0x00200\treset\trecord\tdata and not code: a record\tspec\n"
               "0x00208\tcache\tstore_data\tindex Store Data on the cache\trebuilt\n")
        self.assertEqual(datamap.data_functions(funcs, tsv), {0x80, 0x200})


class Build(unittest.TestCase):
    def setUp(self):
        self.p = payload()
        self.spans, self.relocs = classify(self.p)

    def test_the_sgi_layout_rebuilds_every_non_code_byte(self):
        out = datamap.build(self.p, self.spans, self.relocs)
        self.assertEqual(out[0x80:], self.p[0x80:])
        self.assertEqual(out[:0x80], bytes(0x80))

    def test_a_moved_function_moves_its_pointers_and_nothing_else(self):
        moved = datamap.build(self.p, self.spans, self.relocs, lambda f, a: datamap.sgi_address(f, a) + 0x1000)
        self.assertEqual(moved[0x90:0x98], ptr(0x1000))
        self.assertEqual(moved[0x98:0xA0], ptr(0x1050))
        self.assertEqual(moved[0xB0:0xB4], struct.pack(">I", datamap.WINDOW + 0x1044))
        same = datamap.build(self.p, self.spans, self.relocs)
        diff = [i for i in range(len(self.p)) if moved[i] != same[i]]
        self.assertTrue(all(any(o <= i < o + w for o, w, _, _ in self.relocs) for i in diff))

    def test_dropped_kinds_are_left_zero(self):
        out = datamap.build(self.p, self.spans, self.relocs, drop=("str",))
        self.assertEqual(out[0x80:0x8C], bytes(12))
        self.assertEqual(out[0x90:0xB0], self.p[0x90:0xB0])

    def test_a_cpu_order_window_holds_each_doubleword_as_a_little_endian_load_reads_it(self):
        out = datamap.build(self.p, self.spans, self.relocs, lambda f, a: datamap.sgi_address(f, a) + 0x1000, cpu_order=(0x90, 0xB0))
        self.assertEqual([struct.unpack_from("<Q", out, o)[0] for o in (0x90, 0x98, 0xA0, 0xA8)],
                         [0xC0000000 << 32 | datamap.WINDOW + 0x1000, 0xC0000000 << 32 | datamap.WINDOW + 0x1050, 0, 0xC0000000 << 32 | datamap.WINDOW + 0x80])
        self.assertEqual(out[0xB0:0xB4], struct.pack(">I", datamap.WINDOW + 0x1044))      # past the window: still SGI's order

    def test_the_reloc_is_what_writes_the_pointer_not_the_copied_bytes(self):
        bad = [(0x90, 8, "fn_00040", 0)] + self.relocs[1:]
        out = datamap.build(self.p, self.spans, bad)
        self.assertNotEqual(out[0x90:0x98], self.p[0x90:0x98])


class Text(unittest.TestCase):
    def setUp(self):
        self.p = payload()
        self.text = datamap.dumps(self.p, *classify(self.p), "ip00")

    def test_a_map_loads_back_as_written(self):
        spans, relocs = classify(self.p)
        self.assertEqual(datamap.loads(self.text)[2:], (spans, relocs))

    def test_the_map_has_no_payload_bytes(self):
        self.assertNotIn("hello", self.text)

    def test_check_passes_for_its_own_payload(self):
        self.assertEqual(datamap.check(self.p, self.text)["relocs"], 4)

    def test_check_refuses_another_payload(self):
        with self.assertRaises(SystemExit):
            datamap.check(self.p[:-1] + b"\1", self.text)

    def test_check_fails_when_a_relocation_names_the_wrong_function(self):
        bad = self.text.replace("reloc 0x00090 8 fn_00000", "reloc 0x00090 8 fn_00040")
        self.assertNotEqual(bad, self.text)
        with self.assertRaises(SystemExit):
            datamap.check(self.p, bad)

    def test_check_refuses_a_relocation_inside_code(self):
        with self.assertRaises(SystemExit):
            datamap.check(self.p, self.text + "reloc 0x00010 8 fn_00000\n")

    def test_a_gap_in_the_spans_is_refused(self):
        bad = self.text.replace("0x00080 ", "0x00084 ", 1)
        with self.assertRaises(SystemExit):
            datamap.loads(bad)

    def test_generate_and_check_through_the_command_line(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            (d / "ip00" / "prom").mkdir(parents=True)
            (d / "pay").write_bytes(self.p)
            fl = d / "ip00" / "prom" / "functions.txt"
            fl.write_text("# c\n" + "".join("0x%05x 0x%x %s\n" % f for f in FUNCS))
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertEqual(datamap.main(["generate", str(d / "pay"), str(fl)]), 0)
            self.assertEqual(out.getvalue(), self.text)
            (d / "data.txt").write_text(out.getvalue())
            with contextlib.redirect_stdout(io.StringIO()) as shown:
                self.assertEqual(datamap.main(["check", str(d / "pay"), str(d / "data.txt")]), 0)
            self.assertIn("relocations 4", shown.getvalue())
            datamap.main(["build", str(d / "pay"), str(d / "data.txt"), str(d / "out")])
            self.assertEqual((d / "out").read_bytes()[0x80:], self.p[0x80:])


def mips(op, rs=0, rt=0, imm=0):
    return op << 26 | rs << 21 | rt << 16 | imm & 0xFFFF


def mips_r(fn, rd, rs=0, rt=0, sa=0):
    return rs << 21 | rt << 16 | rd << 11 | sa << 6 | fn


def make_elf(words, symbols=(), order=">", base=0xC00000001FC10000):
    """A 64-bit ELF with one executable section of `words` at `base` and a symbol table of (name, address)."""
    text = b"".join(struct.pack(order + "I", w) for w in words)
    strtab = b"\0" + b"".join(n.encode() + b"\0" for n, _ in symbols)
    at, syms = 1, b"\0" * 24
    for n, a in symbols:
        syms += struct.pack(order + "IBBHQQ", at, 0x10, 0, 1, a, 0)
        at += len(n) + 1
    shstr = b"\0.text\0.symtab\0.strtab\0"
    body = [text, syms, strtab, shstr]
    offs, pos = [], 64
    for b in body:
        offs.append(pos)
        pos += len(b)
    shoff = pos + (-pos % 8)

    def sh(name, typ, flags, addr, off, size, link=0):
        return struct.pack(order + "IIQQQQIIQQ", name, typ, flags, addr, off, size, link, 0, 1, 24 if typ == 2 else 0)

    heads = (b"\0" * 64 + sh(1, 1, 6, base, offs[0], len(text)) + sh(7, 2, 0, 0, offs[1], len(syms), 3)
             + sh(15, 3, 0, 0, offs[2], len(strtab)) + sh(23, 3, 0, 0, offs[3], len(shstr)))
    ident = b"\x7fELF" + bytes([2, 1 if order == "<" else 2, 1]) + bytes(9)
    hdr = ident + struct.pack(order + "HHIQQQIHHHHHH", 2, 8, 1, 0, 0, shoff, 0, 64, 0, 0, 64, 5, 4)
    return hdr + b"".join(body) + bytes(shoff - pos) + heads


TABLE_PAYLOAD_SIZE = 0x400


def table_map():
    """A payload with functions at 0 and 0x80 and a three-entry table at 0x100 whose labels lie inside 0x80."""
    p = bytearray(TABLE_PAYLOAD_SIZE)
    for k, a in enumerate((0x90, 0x98, 0xA0)):
        p[0x100 + 8 * k:0x108 + 8 * k] = ptr(a)
    funcs = [(0, 0x80, "fn_00000"), (0x80, 0x80, "fn_00080"), (0x180, 0x80, "data_00180")]
    spans, relocs = datamap.classify(bytes(p), funcs, {0x180}, None)[:2]
    return bytes(p), relocs


def load_table_base(register=9, reg_hi=0x1FC0, reg_lo=0x0100):
    """lui/ori building 0x1fc00100 in `register`, then a load through it."""
    return [mips(0x0F, 0, register, reg_hi), mips(0x0D, register, register, reg_lo), mips(0x37, register, 10, 0)]


LABELS = [("rb_fn_00080_at_10", 0), ("rb_fn_00080_at_18", 0), ("rb_fn_00080_at_20", 0)]


class Tables(unittest.TestCase):
    def test_pointers_into_one_function_are_a_table_and_entries_alone_are_not(self):
        r = [(0x100, 8, "fn_a", 4), (0x108, 8, "fn_a", 8), (0x110, 8, "fn_b", 0), (0x118, 8, "fn_c", 0)]
        self.assertEqual([[x[0] for x in t] for t in datamap.tables(r)], [[0x100, 0x108]])

    def test_a_short_run_of_another_function_between_two_runs_belongs_to_the_table(self):
        r = [(0x100 + 8 * k, 8, "fn_" + f, 4) for k, f in enumerate("aabbbaa")]
        self.assertEqual([len(t) for t in datamap.tables(r)], [7])

    def test_a_run_of_nineteen_defaults_between_two_runs_belongs_to_the_table(self):
        r = [(0x100 + 8 * k, 8, "fn_" + f, 4) for k, f in enumerate("aa" + "b" * 19 + "aa")]
        self.assertEqual([len(t) for t in datamap.tables(r)], [23])

    def test_a_run_that_does_not_come_back_starts_another_table(self):
        r = [(0x100 + 8 * k, 8, "fn_" + f, 4) for k, f in enumerate("aabbcc")]
        self.assertEqual([len(t) for t in datamap.tables(r)], [2, 2, 2])

    def test_a_pointer_past_a_gap_and_a_flash_address_are_tables_of_one(self):
        r = [(0x100, 8, "fn_a", 4), (0x110, 8, "fn_a", 4), (0x120, 4, "fn_a", 4)]
        self.assertEqual([len(t) for t in datamap.tables(r)], [1, 1, 1])


class CodeRefs(unittest.TestCase):
    def refs(self, words, order=">", symbols=()):
        p, _ = table_map()
        return datamap.code_refs(datamap.elf_image(make_elf(words, symbols, order)), p, 0x300)

    def test_a_constant_built_from_lui_and_ori_is_a_reference(self):
        self.assertIn(0x100, self.refs(load_table_base()))

    def test_the_address_of_a_load_with_an_offset_is_a_reference(self):
        self.assertIn(0x108, self.refs([mips(0x0F, 0, 9, 0x1FC0), mips(0x37, 9, 10, 0x108)]))

    def test_a_little_endian_elf_reads_the_same(self):
        self.assertIn(0x100, self.refs(load_table_base(), "<"))

    def test_a_constant_summed_by_dadd_is_a_reference(self):
        words = [mips(0x0F, 0, 9, 0xC000), mips_r(0x3C, 9, 0, 9, 0), mips(0x0F, 0, 10, 0x1FC0), mips(0x0D, 10, 10, 0x100),
                 mips_r(0x2C, 11, 9, 10), mips(0x19, 11, 11, 8)]
        self.assertIn(0x108, self.refs(words))

    def test_a_value_loaded_through_gp_is_a_reference_when_the_slot_holds_a_table_address(self):
        p, _ = table_map()
        p = bytearray(p)
        p[0x300:0x308] = ptr(0x108)
        words = [mips(0x37, 28, 9, 0)]
        self.assertIn(0x108, datamap.code_refs(datamap.elf_image(make_elf(words)), bytes(p), 0x300))

    def test_a_bounded_index_added_to_a_constant_addresses_the_span_when_asked(self):
        words = [mips(0x0F, 0, 9, 0x1FC0), mips(0x0D, 9, 9, 0x100), mips(0x0B, 10, 8, 3), mips_r(0x38, 11, 0, 10, 3),
                 mips_r(0x2D, 12, 9, 11), mips(0x37, 12, 13, 0)]
        elf = datamap.elf_image(make_elf(words))
        p, _ = table_map()
        self.assertEqual({x for x in datamap.code_refs(elf, p, 0x300, True) if 0x100 <= x < 0x140}, {0x100, 0x104, 0x108, 0x10C, 0x110, 0x114})
        self.assertEqual({x for x in datamap.code_refs(elf, p, 0x300) if 0x100 <= x < 0x140}, {0x100})

    def test_a_bounded_index_addresses_the_span_only_from_the_bases_the_map_names(self):
        words = [mips(0x0F, 0, 9, 0x1FC0), mips(0x0D, 9, 9, 0x100), mips(0x0B, 10, 8, 3), mips_r(0x38, 11, 0, 10, 3),
                 mips_r(0x2D, 12, 9, 11), mips(0x37, 12, 13, 0)]
        elf = datamap.elf_image(make_elf(words))
        p, _ = table_map()
        span = lambda only: {x for x in datamap.code_refs(elf, p, 0x300, only) if 0x100 <= x < 0x140}
        self.assertEqual(span((0x100,)), {0x100, 0x104, 0x108, 0x10C, 0x110, 0x114})
        self.assertEqual(span((0x200,)), {0x100})
        self.assertEqual(datamap.load_indexed("scan indexed 0x100 0x200\n"), (0x100, 0x200))
        self.assertIs(datamap.load_indexed("scan indexed\n"), True)
        self.assertIs(datamap.load_indexed("gp 0x300\n"), False)

    def test_a_register_overwritten_by_an_unmodelled_instruction_forgets_its_constant(self):
        words = [mips(0x0F, 0, 9, 0x1FC0), mips(0x0D, 9, 9, 0x100), mips_r(0x3F, 9, 0, 11, 0),     # dsra32 t1, t3, 0
                 mips(0x19, 9, 9, 8)]
        self.assertNotIn(0x108, self.refs(words))

    def test_a_constant_that_is_no_address_of_the_payload_is_not_a_reference(self):
        self.assertEqual(self.refs([mips(0x0F, 0, 9, 0x1234), mips(0x0D, 9, 9, 0x100)]), set())


class TableStates(unittest.TestCase):
    def setUp(self):
        self.p, self.relocs = table_map()
        self.tabs = datamap.tables(self.relocs)

    def text(self, state, gp=0x300):
        return datamap.dumps(self.p, *datamap.classify(self.p, [(0, 0x80, "fn_00000"), (0x80, 0x80, "fn_00080"), (0x180, 0x80, "data_00180")],
                                                       {0x180}, None)[:2], "ip00", gp, [(0x100, 3, state)])

    def check(self, state, words, symbols=()):
        return datamap.check(self.p, self.text(state), make_elf(words, symbols))

    def test_a_table_our_code_never_addresses_is_dead(self):
        self.assertEqual(datamap.table_states(self.tabs, set()), [(0x100, 3, "dead")])
        self.assertEqual(datamap.table_states(self.tabs, {0x108}), [(0x100, 3, "live")])
        self.assertEqual(datamap.table_states(self.tabs, {0x118}), [(0x100, 3, "dead")])
        self.check("dead", [mips(0x0F, 0, 9, 0x1234)])

    def test_an_inner_pointer_in_a_vector_whose_base_our_code_holds_is_live(self):
        r = [(0x200, 8, "fn_a", 0), (0x208, 8, "fn_b", 0), (0x210, 8, "fn_c", 0x24)]
        tabs = datamap.tables(r)
        self.assertEqual(datamap.table_states(tabs, {0x200}, r), [(0x210, 1, "live")])
        self.assertEqual(datamap.table_states(tabs, {0x208}, r), [(0x210, 1, "dead")])

    def test_a_dead_table_that_our_code_reads_fails(self):
        with self.assertRaisesRegex(SystemExit, "marked dead"):
            self.check("dead", load_table_base())

    def test_a_live_table_with_a_label_for_every_inner_pointer_passes(self):
        base = 0xC00000001FC10000
        syms = [(n, base + 4 * i) for i, (n, _) in enumerate(LABELS)]
        self.assertEqual(self.check("live", load_table_base(), syms)["tables"], [(0x100, 3, "live")])

    def test_a_live_table_missing_a_label_fails(self):
        with self.assertRaisesRegex(SystemExit, "rb_fn_00080_at_20"):
            self.check("live", load_table_base(), [(n, 0) for n, _ in LABELS[:2]])

    def test_a_live_table_our_code_does_not_read_fails(self):
        with self.assertRaisesRegex(SystemExit, "marked live"):
            self.check("live", [mips(0x0F, 0, 9, 0x1234)], [(n, 0) for n, _ in LABELS])

    def test_a_map_whose_table_lines_do_not_match_its_pointers_fails(self):
        with self.assertRaisesRegex(SystemExit, "regenerate"):
            datamap.check(self.p, self.text("dead").replace("table 0x00100 3", "table 0x00100 2"), make_elf([0]))

    def test_the_command_line_marks_the_tables_from_the_elf(self):
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            (d / "ip00" / "prom").mkdir(parents=True)
            (d / "pay").write_bytes(self.p)
            (d / "e.elf").write_bytes(make_elf(load_table_base()))
            fl = d / "ip00" / "prom" / "functions.txt"
            fl.write_text("".join("0x%05x 0x%x %s\n" % f for f in [(0, 0x80, "fn_00000"), (0x80, 0x80, "fn_00080"), (0x180, 0x80, "data_00180")]))
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                datamap.main(["generate", str(d / "pay"), str(fl), "--elf", str(d / "e.elf"), "--gp", "0x300"])
            self.assertIn("gp 0x300\n", out.getvalue())
            self.assertIn("table 0x00100 3 live\n", out.getvalue())


@unittest.skipUnless(shutil.which("gzip"), "no gzip")
class Container(unittest.TestCase):
    def test_the_monitor_container_is_a_header_and_a_stream_and_the_stream_is_kept(self):
        import test_baseio
        box = test_baseio.container(test_baseio.elf(3, 4000))
        p = bytes(0x200) + box + bytes(0x100)
        mon = datamap.monitor(p)
        self.assertEqual(mon[:2], (0x200, 0x1200))
        spans, _ = datamap.classify(p, [(0, 0x40, "fn_00000")], set(), mon)[:2]
        kinds = {k: (off, ln) for off, ln, k in spans}
        self.assertEqual(kinds["hdr"], (0x200, 0x1000))
        self.assertEqual(kinds["gzip"], (0x1200, len(box) - 0x1000))
        out = datamap.build(p, spans, [])
        self.assertEqual(out[0x200:], p[0x200:])

    def test_a_payload_without_a_container_has_none(self):
        self.assertIsNone(datamap.monitor(payload()))


class Committed(unittest.TestCase):
    """The committed maps against the user's payloads: the proof that the data rebuilds byte for byte."""

    def run_port(self, port, var, relocs, elf_var):
        path = os.environ.get(var)
        if not path:
            self.skipTest(var + " not set")
        root = HERE.parents[1] / port / "prom"
        pay = Path(path).read_bytes()
        text = (root / "data.txt").read_text()
        self.assertEqual(datamap.check(pay, text)["relocs"], relocs)
        if os.environ.get(elf_var):
            datamap.check(pay, text, Path(os.environ[elf_var]).read_bytes())
        funcs = datamap.read_functions(root / "functions.txt")
        spans, rel, jumps = datamap.classify(pay, funcs, datamap.data_functions(funcs, (root / "subsystems.tsv").read_text()),
                                             datamap.monitor(pay), datamap.VECTOR_AREA[port])
        gp, states = datamap.load_tables(text)
        self.assertEqual(datamap.dumps(pay, spans, rel, port, gp, states, jumps, datamap.load_indexed(text)), text, "data.txt is stale: regenerate it")

    def test_ip27(self):
        self.run_port("ip27", "IP27PROM_PAYLOAD", 1690, "IP27PROM_ELF")

    def test_ip35(self):
        self.run_port("ip35", "IP35PROM_PAYLOAD", 1891, "IP35PROM_ELF")


if __name__ == "__main__":
    unittest.main()
