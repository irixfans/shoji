"""The O2 profile on hand-encoded code (no SGI bytes): map reading and the engine rules the O2's own layout needs.

    python3 -m unittest test_o2        (in the toolchain image, which has unicorn)

The scenarios against the user's segments run from run.py --machine ip32 (the ip32prom step of tools/toolchain/build-all.sh).
"""
import os
import struct
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import o2image  # noqa: E402

try:
    import harness as H
    import o2board as B
    from test_harness import ADDU, CACHE, MFC0, JAL, JR_RA, LW, NOP, SW, DADDIU, i_, image, li, lui, r_
except ImportError:            # no unicorn outside the toolchain image
    H = None

NM = """\
bfc00000 T _start
bfc00048 t first_entry
bfc01718 00000090 t sloader::segment::find_segment::<sloader::hw::target::Mmio>
bfc017c8 000000c8 t sloader::segment::next_segment::<sloader::hw::target::Mmio>
bfc02901 00000008 r $anon.1
00000000 A SHIFT
"""
MAP = """\
# a comment
0xbfc00000 0xbfc00050 _start,first_entry  header
0xbfc016d0 0xbfc01750 segment::find_segment   with strlen
0xbfc01750 0xbfc017b8 ~segment::find_checked  inlined
0xbfc017b8 0xbfc01874 segment::next_segment
0xbfc01874 0xbfc018f4 ~segment::body_ok
0xbfc07f00 0xbfc08000 -  dead
0x80010000 0x80010020 copy_stub_start  in RAM
support core::panicking::panic_fmt
"""


class MapReading(unittest.TestCase):
    def test_a_rust_name_loses_its_crate_and_generic_arguments(self):
        self.assertEqual(o2image.norm("sloader::segment::find_segment::<sloader::hw::target::Mmio>"), "segment::find_segment")
        self.assertEqual(o2image.norm("<sloader::serial::Frame>::word"), "<serial::Frame>::word")
        self.assertEqual(o2image.norm("loader_main"), "loader_main")

    def test_nm_text_gives_sorted_text_symbols_with_sizes_and_no_constants(self):
        syms = o2image.parse_nm(NM)
        self.assertEqual([(hex(a), n) for a, _, n in syms],
                         [("0xbfc00000", "_start"), ("0xbfc00048", "first_entry"), ("0xbfc01718", "sloader::segment::find_segment::<sloader::hw::target::Mmio>"),
                          ("0xbfc017c8", "sloader::segment::next_segment::<sloader::hw::target::Mmio>")])
        self.assertEqual([s for _, s, _ in syms], [0, 0, 0x90, 0xC8])

    def test_nm_data_gives_the_statics_by_name_with_no_text_or_local_labels(self):
        text = NM + "81060ec4 00000470 b firmware::env_core::ENV_TABLE\n81052a5c 00000070 r firmware::env_core::MIRRORS\n81052a00 00000004 r $anon.2\n"
        self.assertEqual(o2image.parse_nm_data(text), {"env_core::ENV_TABLE": (0x81060EC4, 0x470), "env_core::MIRRORS": (0x81052A5C, 0x70)})

    def test_the_map_lists_the_flash_ranges_only(self):
        with tempfile.NamedTemporaryFile("w", suffix=".txt") as f:
            f.write(MAP)
            f.flush()
            got = o2image.load_map(f.name)
        self.assertEqual([(hex(lo), hex(hi), items[0]) for lo, hi, items in got],
                         [("0x0", "0x50", "_start"), ("0x16d0", "0x1750", "segment::find_segment"), ("0x1750", "0x17b8", "~segment::find_checked"),
                          ("0x17b8", "0x1874", "segment::next_segment"), ("0x1874", "0x18f4", "~segment::body_ok"), ("0x7f00", "0x8000", "-")])

    def test_a_function_is_placed_where_its_item_is_and_an_inlined_one_is_not(self):
        syms = o2image.parse_nm(NM)
        with tempfile.NamedTemporaryFile("w", suffix=".txt") as f:
            f.write(MAP)
            f.flush()
            sizes = {0x0: 0x50, 0x16D0: 0x80, 0x1750: 0x68, 0x17B8: 0xBC, 0x1874: 0x80}
            start, length, reserved = o2image.stage_placement(f.name, syms, sizes)
        self.assertEqual(start, {0x0: 0x0, 0x16D0: 0x1718, 0x17B8: 0x17C8})
        self.assertEqual((length[0x16D0], length[0x17B8]), (0x90, 0xC8))
        self.assertEqual(length[0x0], 0x48)         # an assembly label has no size: up to the next symbol
        self.assertIn((0x1718, 0x1718 + 0x90), reserved)

    def test_a_ram_resident_segment_is_placed_by_the_maps_of_a_directory_at_its_own_base(self):
        syms = [(0x81008000, 0x40, "firmware::libc_string_mem::strcasecmp"), (0x81008100, 0, "firmware::libc_string_mem::inlined_label")]
        with tempfile.TemporaryDirectory() as d:
            for name, text in (("a.txt", "0x81040000 0x81040040 libc_string_mem::strcasecmp  note\n"), ("b.txt", "0x81040040 0x81040080 ~libc_string_mem::strcat\n"),
                               ("c.md", "0x81040080 0x810400c0 libc_string_mem::strcasecmp\n")):
                with open(os.path.join(d, name), "w") as f:
                    f.write(text)
            start, length, reserved = o2image.stage_placement(d, [(a, n, s_) for a, n, s_ in syms], {0x40000: 0x40, 0x40040: 0x40, 0x40080: 0x40},
                                                              o2image.FW_BASE, o2image.FW_SIZE)
        self.assertEqual(start, {0x40000: 0x8000})
        self.assertEqual(length, {0x40000: 0x40})
        self.assertIn((0x8000, 0x8040), reserved)

    def test_the_firmware_segments_are_laid_out_by_the_regions_of_the_payloads_json(self):
        import json
        with tempfile.TemporaryDirectory() as d:
            os.makedirs(os.path.join(d, "segments"))
            regions = [{"address": "0x81000000", "offset": "0x40", "length": "0x8"}, {"address": "0x81000010", "offset": "0x50", "length": "0x4"}]
            with open(os.path.join(d, o2image.PROM_JSON), "w") as f:
                json.dump({"segments": [{"name": "post1", "regions": []}, {"name": "firmware", "regions": regions}]}, f)
            seg = bytes(0x40) + b"ABCDEFGH" + bytes(8) + b"wxyz"
            with open(os.path.join(d, "segments", "firmware.bin"), "wb") as f:
                f.write(seg)
            os.makedirs(os.path.join(d, "build", "firmware"))
            with open(os.path.join(d, "build", "firmware", "firmware.bin"), "wb") as f:
                f.write(bytes(0x40) + b"12345678" + bytes(8) + b"WXYZ")
            stock, ours = o2image.fw_images(d, os.path.join(d, "build"))
        self.assertEqual((len(stock), stock[:8], stock[0x10:0x14]), (o2image.FW_SIZE, b"ABCDEFGH", b"wxyz"))
        self.assertEqual((ours[:8], ours[0x10:0x14]), (b"12345678", b"WXYZ"))


@unittest.skipIf(H is None, "needs unicorn")
class O2Engine(unittest.TestCase):
    """SGI's function 0 and its callee 0x100 against a rebuild laid out its own way: our code for 0 is at 0x300 and for 0x100 there is none."""
    fns = {0x0: "fn_0", 0x100: "callee"}
    sizes = {0x0: 0x40, 0x100: 0x40}

    def setUp(self):
        H.use_profile("ip32")
        self.addCleanup(H.use_profile, "ip27")
        self.place = H.Placement({0x0: 0x300}, [(0x100, 0x140), (0x300, 0x340)], self.sizes, {0x0: 0x40}, strict=True)

    def run_pair(self, stock, ours, scn):
        return H.check(scn, image((0, stock)), image((0x300, ours)), self.fns, self.sizes, {0}, place=self.place)

    def test_the_firmware_profile_runs_the_segment_from_its_load_address_and_ip27_is_restored(self):
        H.use_profile("ip32fw")
        self.assertEqual((H.FLASH, hex(H.KSEG1), H.IMAGE_RAM, H.HOME), (0x60000, "0xffffffff81000000", True, 16))
        self.assertEqual(H.flash_offset(0xFFFFFFFF81040AE0), 0x40AE0)
        self.assertEqual(H.flash_offset(0xFFFFFFFFA1040AE0), 0x40AE0)
        H.use_profile("ip27")
        self.assertEqual((H.HOME, H.IMAGE_RAM), (0, False))

    def test_the_profile_is_the_o2s_512_kib_flash(self):
        self.assertEqual((H.FLASH, hex(H.FLASH_PA), hex(H.SAVED_PATTERN), H.HOME), (0x80000, "0x1fc00000", "0x5a5a0000", 16))
        H.use_profile("ip27")
        self.assertEqual((H.FLASH, hex(H.SAVED_PATTERN), H.HOME), (0x100000, "0x5a5a000000000000", 0))

    def test_a_rebuild_whose_signature_differs_runs_on_its_own_arguments(self):
        stock = [ADDU(2, 4, 5), JR_RA, NOP]                     # a0 + a1
        ours = [ADDU(2, 5, 6), JR_RA, NOP]                      # a1 + a2: the length slot moved the operands up
        scn = H.Scenario("t", 0, args=(30, 12), ours_args=(0, 30, 12), ret_bits=32)
        self.assertEqual(self.run_pair(stock, ours, scn).status, "pass")
        self.assertEqual(self.run_pair(stock, ours, H.Scenario("t", 0, args=(30, 12), ret_bits=32)).status, "diverge")

    def test_a_different_result_is_a_divergence(self):
        stock = [ADDU(2, 4, 5), JR_RA, NOP]
        ours = [r_(5, 6, 2, 0x23), JR_RA, NOP]                  # subu v0, a1, a2
        scn = H.Scenario("t", 0, args=(30, 12), ours_args=(0, 30, 12), ret_bits=32)
        self.assertEqual(self.run_pair(stock, ours, scn).status, "diverge")

    def test_sgis_function_the_rebuild_has_no_counterpart_of_is_not_stubbed_over_the_rebuilds_code(self):
        # ours has other code at 0x100 and calls it; a stub for SGI's callee must not be written there
        stock = [DADDIU(29, 29, -16), i_(0x3F, 29, 31, 8), li(2, 0), i_(0x37, 29, 31, 8), DADDIU(29, 29, 16), JR_RA, NOP]
        ours = [DADDIU(29, 29, -16), i_(0x3F, 29, 31, 8), JAL(0x100), NOP, i_(0x37, 29, 31, 8), DADDIU(29, 29, 16), JR_RA, NOP]
        img_ours = image((0x300, ours), (0x100, [li(2, 0), JR_RA, NOP]))
        scn = H.Scenario("t", 0, ret_bits=32)
        o = H.check(scn, image((0, stock)), img_ours, self.fns, self.sizes, {0}, place=self.place)
        self.assertEqual((o.status, o.detail), ("pass", []))

    def test_a_stub_the_scenario_names_is_placed_even_where_the_rebuild_has_code(self):
        stock = [DADDIU(29, 29, -16), i_(0x3F, 29, 31, 8), JAL(0x100), NOP, i_(0x37, 29, 31, 8), DADDIU(29, 29, 16), JR_RA, NOP]
        ours = [DADDIU(29, 29, -16), i_(0x3F, 29, 31, 8), JAL(0x100), NOP, i_(0x37, 29, 31, 8), DADDIU(29, 29, 16), JR_RA, NOP]
        img_ours = image((0x300, ours), (0x100, [li(2, 9), JR_RA, NOP]))
        scn = H.Scenario("t", 0, ret_bits=32, stubs={0x100: H.Stub(ret=5, args=0)})
        o = H.check(scn, image((0, stock)), img_ours, self.fns, self.sizes, {0}, place=self.place)
        self.assertIn(o.status, ("pass", "identical"))
        self.assertEqual([e[:2] for e in H.run_one(img_ours, scn, self.fns, place=self.place).events], [("CALL", "callee")])

    def table_pair(self, **kw):
        """SGI's function stores a pointer to table+8 at the table it is given; ours does it on its static at 0x81060000."""
        stock = [DADDIU(12, 4, 8), SW(4, 12, 0), JR_RA, NOP]
        ours = [lui(9, 0x8106), DADDIU(12, 9, 8), SW(9, 12, 0), JR_RA, NOP]
        buf = 0xFFFFFFFF80200000
        place = H.Placement({0x0: 0x300}, [(0x100, 0x140), (0x300, 0x340)], self.sizes, {0x0: 0x40}, strict=True, data={"TAB": (0x81060000, 0x10)},
                            ram_extra=[(0xFFFFFFFF81060000, 0xFFFFFFFF81060100)])
        scn = H.Scenario("t", 0, args=(buf,), ours_args=(), ram=[(buf, buf + 0x100)], out=[(buf, 16)], ours_out=lambda p: [("TAB", 16)],
                         ours_init=lambda p: [(p.sym("TAB"), bytes(16))], ret_bits=0, **kw)
        return H.check(scn, image((0, stock)), image((0x300, ours)), self.fns, self.sizes, {0}, place=place)

    def test_a_table_at_the_rebuilds_own_address_compares_as_the_same_table_once_rebased(self):
        o = self.table_pair(rebase=(("TAB", 0x80200000, 0x10),))
        self.assertEqual((o.status, o.detail), ("pass", []))

    def test_without_the_rebase_the_two_addresses_are_a_divergence(self):
        self.assertEqual(self.table_pair().status, "diverge")

    def test_a_symbol_the_rebuild_lacks_is_refused(self):
        with self.assertRaises(H.HarnessError):
            H.Placement({}, [], {}).sym("NOPE")

    def test_the_argument_home_area_is_not_compared_but_the_stack_arguments_above_it_are(self):
        spill = [i_(0x2B, 29, 4, 0), ADDU(2, 4, 0), JR_RA, NOP]          # sw a0, 0(sp): a compiler's spill into the caller's home slot
        plain = [ADDU(2, 4, 0), JR_RA, NOP]
        scn = H.Scenario("t", 0, args=(7,), ret_bits=32)
        self.assertEqual(self.run_pair(spill, plain, scn).status, "pass")
        above = [i_(0x2B, 29, 4, 16), ADDU(2, 4, 0), JR_RA, NOP]         # sw a0, 16(sp): the fifth argument's slot
        o = self.run_pair(above, plain, scn)
        self.assertEqual(o.status, "diverge")

    def test_a_callee_saved_register_restored_through_32_bit_moves_is_restored(self):
        save = [DADDIU(29, 29, -8), SW(29, 16, 0), li(16, 5), LW(29, 16, 0), JR_RA, DADDIU(29, 29, 8)]
        scn = H.Scenario("t", 0, ret_bits=32)
        self.assertEqual(H.run_one(image((0, save)), scn, self.fns).saved, {})
        self.assertIn(self.run_pair(save, save, scn).status, ("pass", "identical"))

    def test_a_tlb_read_is_logged_and_the_entry_registers_that_follow_read_the_script(self):
        code = [0x42000001, MFC0(2, 2), JR_RA, NOP]                  # tlbr; mfc0 v0, EntryLo0
        scn = H.Scenario("t", 0, ret_bits=32, cp0={(2, 0): [0x1234]})
        o = H.run_one(image((0, code)), scn, self.fns)
        self.assertEqual((o.error, o.ret, [e[0] for e in o.events]), (None, 0x1234, ["TLBR", "MF"]))

    def test_the_wait_a_scenario_shortens_is_shortened_in_both_images(self):
        dsll = r_(0, 6, 6, 0x3C, 0)                       # dsll32 a2, a2, 0
        loop = [li(6, 1), dsll, i_(0x09, 6, 6, -1), i_(5, 6, 0, -2), NOP, ADDU(2, 6, 0), JR_RA, NOP]    # a2 = 1 << 32, counted down
        scn = H.Scenario("t", 0, ret_bits=32, budget=100, wordpatch=((0, 0x100, dsll, 0x24060003),))      # a2 = 3
        stock = H.run_one(image((0, loop)), scn, self.fns)
        self.assertEqual((stock.error, stock.ret), (None, 0))
        self.assertEqual(H.patch_words(image((0, [dsll, NOP])), ((0, 0x100, dsll, 0x24060003),))[:8], struct.pack(">II", 0x24060003, 0))
        self.assertEqual(H.patch_words(image((0x200, [dsll])), ((0, 0x100, dsll, 1),))[0x200:0x204], struct.pack(">I", dsll))      # outside the range: left


BOARD = dict(prid=0x0900, config=0, crime_id=0xA1, mte=[0x1E000000], banks=[128, 32, 0] + [128] * 5, uart=[{}, {}])


@unittest.skipIf(H is None, "needs unicorn")
class Post1Board(unittest.TestCase):
    """The scripted board and the whole-stage comparison, on hand-encoded code."""
    fns = {0x0: "fn_0"}

    def setUp(self):
        H.use_profile("ip32")
        self.addCleanup(H.use_profile, "ip27")

    def run_code(self, code, **kw):
        sc = dict(BOARD, **kw.pop("board", {}))
        scn = H.Scenario("t", 0, ret_bits=32, board=lambda: B.Post1Board(sc), dev_default=B.dev_read, on_dev_write=B.dev_write,
                         halt=(B.RETURN_TO,), **kw)
        return H.run_one(image((0, code)), scn, self.fns)

    def test_the_stack_page_holds_two_images_until_the_first_cache_operation(self):
        store = [lui(8, 0x8000), li(9, 0x55), SW(8, 9, 0x100), lui(10, 0xA000)]      # KSEG0 store, KSEG1 base
        before = self.run_code(store + [LW(10, 2, 0x100), JR_RA, NOP])
        after = self.run_code(store + [CACHE(0, 8, 0), LW(10, 2, 0x100), JR_RA, NOP])
        self.assertEqual((before.error, before.ret, after.ret), (None, 0, 0x55))

    def test_a_kseg1_store_to_the_copy_out_marker_makes_the_page_one_image_at_the_next_instruction(self):
        marker = 0x201 * 8                                      # the doubleword whose store marks the stack as copied out
        code = [lui(8, 0x8000), li(9, 0x55), SW(8, 9, 0x100), lui(10, 0xA000), SW(10, 0, marker), LW(10, 2, 0x100), JR_RA, NOP]
        self.assertEqual(self.run_code(code).ret, 0x55)

    def test_a_device_read_is_the_boards_and_a_lamp_write_is_logged_as_a_device_write(self):
        code = [lui(8, 0xB400), LW(8, 2, 0), lui(9, 0xBF31), li(10, 0x30), SW(9, 10, 8), JR_RA, NOP]
        o = self.run_code(code)
        self.assertEqual((o.ret, [e[:2] for e in o.events if e[0] in ("DR", "DW")], o.result[1]), (0xA1, [("DR", 0xFFFFFFFFB4000000), ("DW", 0xFFFFFFFFBF310008)], (0x30,)))

    def test_a_bank_of_32_mib_wraps_an_absent_bank_reads_zero_and_takes_no_store(self):
        b = B.Post1Board(dict(BOARD))
        base1 = B.BANK_BASE + B.BANK_SPAN
        self.assertEqual(b.bank_key(base1 + 0x2000008), b.bank_key(base1 + 8))
        self.assertIsNone(b.bank_key(B.BANK_BASE + 2 * B.BANK_SPAN))
        self.assertNotEqual(b.bank_key(B.BANK_BASE + 0x2000008), b.bank_key(B.BANK_BASE + 8))
        with self.assertRaises(H.HarnessError):
            b.bank_key(B.BANK_BASE + 8 * B.BANK_SPAN)

    def test_a_mapped_address_is_the_physical_one_of_the_tlb_entry_written_by_tlbwi(self):
        cp0 = {(0, 0): 5, (5, 0): 0, (10, 0): 0x4000, (2, 0): 0x41 << 6 | 0x17, (3, 0): 0x42 << 6 | 0x17}
        t = B.Tlb()
        t.write(cp0)
        self.assertEqual((t.pa(0x4008), t.pa(0x5008), t.pa(0x6008)), (0x41008, 0x42008, None))
        out = {(0, 0): 5}
        t.read(out)
        self.assertEqual({k: out[k] for k in ((10, 0), (2, 0), (3, 0))}, {k: cp0[k] for k in ((10, 0), (2, 0), (3, 0))})

    def test_a_uart_loopback_returns_the_byte_and_a_stuck_scratch_register_reads_wrong(self):
        for echo, want in (("ok", 0x5A), ("none", 0), ("corrupt", 0x5B)):
            u = B.Uart(echo=echo)
            u.write(4, 0x10)                                    # loopback on
            u.write(0, 0x5A)
            self.assertEqual(u.read(0), want, echo)
        u = B.Uart(scratch="stuck")
        u.write(7, 0xA5)
        self.assertEqual(u.read(7), 0xA4)

    def trace(self, events, result=("firmware",), skip=((0x1000, 0x2000),), novalue=()):
        rule = B.Rule(skip, novalue)
        return H.Trace(events, 0, {}, [], 1, None, result=result, rule=rule)

    def test_requests_in_order_and_stores_outside_the_skipped_ranges_are_compared_and_the_result_too(self):
        R = B.R
        same = [("DW", 0xFFFFFFFFBF310008, 4, 0x30), ("W", R | 0x500, 4, 7), ("W", R | 0x1100, 4, 9), ("C", 0, 0x80000000)]
        a = self.trace(same)
        self.assertEqual(H.compare(a, self.trace(same)), [])
        skipped = [e if e[0] != "W" or e[1] != R | 0x1100 else ("W", R | 0x1100, 4, 99) for e in same]
        self.assertEqual(H.compare(a, self.trace(skipped)), [])                     # a store in a skipped range may differ
        self.assertIn("requests", " ".join(H.compare(a, self.trace([e if e[0] != "DW" else ("DW", e[1], 4, 0) for e in same]))))
        self.assertIn("ram stores", " ".join(H.compare(a, self.trace([e if e[:2] != ("W", R | 0x500) else ("W", R | 0x500, 4, 8) for e in same]))))
        self.assertIn("outcome", " ".join(H.compare(a, self.trace(same, result=("return", 1)))))

    def test_polls_of_a_clock_register_are_one_request_and_a_read_of_a_device_register_does_not_carry_its_value(self):
        t = B.Rule(()).time
        read = lambda a, v: ("DR", a, 4, v)
        clock = 0xFFFFFFFFBF340000
        polls = [read(clock, 1), ("W", B.R | 8, 4, 1), read(clock, 2), read(clock, 3)]
        self.assertEqual(H.requests(polls, B.Rule(())), [("DR", clock, 4)])
        self.assertEqual(H.requests([read(0xFFFFFFFFBF310000, 1), read(0xFFFFFFFFBF310000, 2)], B.Rule(())), [("DR", 0xFFFFFFFFBF310000, 4)])
        self.assertIn(B.R | 0x14000038, t)

    def test_runs_of_stores_at_a_constant_stride_are_one_record(self):
        runs = list(H.fold_stores([(4, 0x100 + 4 * i, 0x10 + i) for i in range(5)] + [(4, 0x200, 1)]))
        self.assertEqual(runs, [(4, 0x100, 4, 5, 0x10, 1), (4, 0x200, 0, 1, 1, 0)])


if __name__ == "__main__":
    unittest.main()
