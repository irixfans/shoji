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
    from test_harness import ADDU, MFC0, JAL, JR_RA, LW, NOP, SW, DADDIU, i_, image, li, r_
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


if __name__ == "__main__":
    unittest.main()
