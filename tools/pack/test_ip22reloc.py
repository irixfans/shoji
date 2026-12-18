"""Tests for ip22reloc.py: small images built from hand-encoded words, then the user's IP24 image when IP24PROM_PAYLOAD names it."""
import os
import struct
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ip22reloc as R  # noqa: E402

NOP = 0
JR_RA = 0x03E00008
CODE_END = 0x400
# 0x000 raw entry, 0x040 raw helper, 0x100 and 0x200 moved, 0x300 moved with data inside, 0x3f0 raw text
FUNCS = [(0x000, 0x40, "fn_000"), (0x040, 0x40, "fn_040"), (0x080, 0x80, "fn_080"), (0x100, 0x100, "fn_100"), (0x200, 0x100, "fn_200"),
         (0x300, 0xF0, "fn_300"), (0x3F0, 0x10, "data_3f0")]
EARLY = {0x000, 0x040}
P9 = R.ALIASES[0]
PB = R.ALIASES[1]


def jal(off, alias=P9):
    return 0x0C000000 | ((alias + off) & 0x0FFFFFFF) >> 2


def j(off):
    return 0x08000000 | ((P9 + off) & 0x0FFFFFFF) >> 2


def lui(rt, imm):
    return 0x3C000000 | rt << 16 | imm & 0xFFFF


def addiu(rt, rs, imm):
    return 0x24000000 | rs << 21 | rt << 16 | imm & 0xFFFF


def lw(rt, base, off):
    return 0x8C000000 | base << 21 | rt << 16 | off & 0xFFFF


def beq(rs, rt, off):
    return 0x10000000 | rs << 21 | rt << 16 | off & 0xFFFF


def image(words):
    """A flash image with `words` ({offset: word}) over zeros, as the packer sees it."""
    img = bytearray(R.FLASH_BYTES)
    for at, w in words.items():
        struct.pack_into(">I", img, at, w)
    return img


def layout():
    return R.Layout(FUNCS, EARLY, code_end=CODE_END)


def relocated(words, strict=True):
    img = bytes(image(words))
    lay = layout()
    return img, lay, R.relocate(img, lay)


def word(buf, at):
    return struct.unpack_from(">I", buf, at)[0]


class Jumps(unittest.TestCase):
    def test_a_call_between_moved_functions_follows_the_move(self):
        _, lay, r = relocated({0x100: jal(0x200), 0x104: NOP, 0x108: j(0x280)})
        self.assertEqual(word(r.ram, 0x100), 0x0C000000 | (R.RAM_PHYS + 0x200) >> 2)
        self.assertEqual(word(r.ram, 0x108), 0x08000000 | (R.RAM_PHYS + 0x280) >> 2)

    def test_a_call_into_a_raw_function_lands_on_its_trampoline(self):
        _, lay, r = relocated({0x100: jal(0x040)})
        self.assertEqual(word(r.ram, 0x100), 0x0C000000 | (R.RAM_PHYS + 0x040) >> 2)
        self.assertEqual([word(r.ram, 0x40 + 4 * i) for i in range(4)], R.trampoline(0x40))
        self.assertEqual(R.trampoline(0x40)[2], R.JR_AT)

    def test_a_call_from_raw_code_keeps_its_target_and_the_flash_there_holds_a_veneer(self):
        img, lay, r = relocated({0x000: jal(0x200), 0x040: JR_RA})
        self.assertEqual(word(r.flash, 0x000), jal(0x200))
        self.assertEqual([word(r.flash, 0x200 + 4 * i) for i in range(4)], R.veneer(0x200))
        self.assertEqual(R.veneer(0x200)[0], R.lui(R.AT, (R.K1 | R.RAM_PHYS + 0x200) >> 16))

    def test_the_moved_code_is_erased_from_flash_and_the_raw_code_is_not(self):
        img, lay, r = relocated({0x040: 0x12345678, 0x100: 0x87654321})
        self.assertEqual(word(r.flash, 0x040), 0x12345678)
        self.assertEqual(r.flash[0x100:0x104], b"\xff" * 4)
        self.assertEqual(word(r.ram, 0x100), 0x87654321)

    def test_a_branch_from_moved_code_to_the_next_raw_function_reaches_its_trampoline(self):
        funcs = [(0x000, 0x40, "fn_000"), (0x040, 0x40, "fn_040"), (0x080, 0x40, "fn_080")]
        img = bytes(image({0x084: beq(0, 0, (0x40 - 0x88) // 4), 0x040: JR_RA}))     # at 0x84, back to the raw function at 0x40
        lay = R.Layout(funcs, {0x000, 0x040}, code_end=0xC0)
        r = R.relocate(img, lay)
        self.assertEqual([word(r.ram, 0x40 + 4 * i) for i in range(4)], R.trampoline(0x40))

    def test_a_branch_from_raw_code_into_moved_code_is_refused(self):
        funcs = [(0x000, 0x40, "fn_000"), (0x040, 0x40, "fn_040")]
        img = bytes(image({0x03C: beq(0, 0, 1), 0x000: NOP}))
        lay = R.Layout(funcs, {0x000}, code_end=0x80)
        with self.assertRaises(R.RelocError):
            R.relocate(img, lay)

    def test_a_call_into_a_raw_function_too_small_for_a_trampoline_is_refused(self):
        funcs = [(0x000, 0x40, "fn_000"), (0x040, 8, "fn_040"), (0x048, 0x38, "fn_048")]
        img = bytes(image({0x048: jal(0x040)}))
        with self.assertRaises(R.RelocError):
            R.relocate(img, R.Layout(funcs, {0x000, 0x040}, code_end=0x80))


class Constants(unittest.TestCase):
    def test_a_pair_that_names_moved_code_has_its_high_half_moved_and_its_low_half_kept(self):
        # lui t0,0x9fc0 ; addiu t0,t0,0x200 : the function at 0x200 (moved), in a moved function
        _, lay, r = relocated({0x100: lui(8, 0x9FC0), 0x104: addiu(8, 8, 0x200)})
        self.assertEqual(word(r.ram, 0x100), lui(8, 0x9FC0 + R.DELTA_HI))
        self.assertEqual(word(r.ram, 0x100) & 0xFFFF, (0x9FC0 + R.DELTA_HI) & 0xFFFF)
        self.assertEqual(word(r.ram, 0x104), addiu(8, 8, 0x200))
        self.assertEqual(0x886A0000 + 0x200, ((word(r.ram, 0x100) & 0xFFFF) << 16) + 0x200)

    def test_the_uncached_alias_stays_uncached(self):
        _, lay, r = relocated({0x100: lui(8, 0xBFC0), 0x104: addiu(8, 8, 0x200)})
        self.assertEqual(((word(r.ram, 0x100) & 0xFFFF) << 16) + 0x200, 0xA86A0000 + 0x200)

    def test_a_pair_that_names_raw_code_or_data_is_left_alone(self):
        _, lay, r = relocated({0x100: lui(8, 0x9FC0), 0x104: addiu(8, 8, 0x40), 0x108: lui(9, 0x9FC5), 0x10C: addiu(9, 9, 0x1234)})
        self.assertEqual(word(r.ram, 0x100), lui(8, 0x9FC0))
        self.assertEqual(word(r.ram, 0x108), lui(9, 0x9FC5))

    def test_a_load_through_the_constant_counts_as_a_use(self):
        _, lay, r = relocated({0x100: lui(8, 0x9FC0), 0x104: lw(9, 8, 0x210)})
        self.assertEqual(word(r.ram, 0x100), lui(8, 0x9FC0 + R.DELTA_HI))

    def test_a_negative_low_half_with_the_high_half_one_up_still_lands(self):
        funcs = [(0x000, 0x40, "fn_000"), (0x040, 0xF1C0, "fn_040"), (0xF200, 0x100, "fn_f200")]
        # 0x9fc1 and -0xe00 is 0x9fc0f200
        img = bytes(image({0x100: lui(8, 0x9FC1), 0x104: addiu(8, 8, -0xE00)}))
        r = R.relocate(img, R.Layout(funcs, {0x000}, code_end=0x10300))
        self.assertEqual(word(r.ram, 0x100), lui(8, 0x9FC1 + R.DELTA_HI))
        self.assertEqual(((word(r.ram, 0x100) & 0xFFFF) << 16) - 0xE00, 0x886A0000 + 0xF200)

    def test_a_constant_set_in_a_branch_delay_slot_reaches_the_branch_target(self):
        # beq t6,at,L ; lui v0,0x9fc0 (delay) ; ... ; b end ; nop ; L: addiu v0,v0,0x200 ; end:
        words = {0x100: beq(14, 1, 4), 0x104: lui(2, 0x9FC0), 0x108: NOP, 0x10C: beq(0, 0, 3), 0x110: NOP, 0x114: NOP, 0x118: NOP,
                 0x11C: addiu(2, 2, 0x200)}
        _, lay, r = relocated(words)
        self.assertEqual(word(r.ram, 0x104), lui(2, 0x9FC0 + R.DELTA_HI))

    def test_a_constant_is_not_carried_past_an_unconditional_branch(self):
        words = {0x100: lui(2, 0x9FC0), 0x104: beq(0, 0, 4), 0x108: NOP, 0x10C: addiu(2, 2, 0x200), 0x110: NOP, 0x114: NOP, 0x118: NOP}
        _, lay, r = relocated(words)
        # the addiu at 0x10c is reached only by a branch that never comes: no constant, so the lui names nothing
        self.assertEqual(word(r.ram, 0x100), lui(2, 0x9FC0))

    def test_a_constant_that_names_moved_code_and_data_is_refused(self):
        with self.assertRaises(R.RelocError):
            relocated({0x100: lui(8, 0x9FC0), 0x104: addiu(8, 8, 0x200), 0x108: addiu(9, 8, 0x4000)})

    def test_a_call_ends_what_the_scratch_registers_held(self):
        words = {0x100: lui(8, 0x9FC0), 0x104: jal(0x040), 0x108: NOP, 0x10C: addiu(8, 8, 0x200)}
        _, lay, r = relocated(words)
        self.assertEqual(word(r.ram, 0x100), lui(8, 0x9FC0))

    def test_a_saved_register_survives_a_call(self):
        words = {0x100: lui(16, 0x9FC0), 0x104: jal(0x040), 0x108: NOP, 0x10C: addiu(16, 16, 0x200)}
        _, lay, r = relocated(words)
        self.assertEqual(word(r.ram, 0x100), lui(16, 0x9FC0 + R.DELTA_HI))

    def test_a_constant_in_raw_code_is_patched_in_flash(self):
        words = {0x000: lui(30, 0x9FC0), 0x004: addiu(30, 30, 0x200), 0x040: JR_RA}
        _, lay, r = relocated(words)
        self.assertEqual(word(r.flash, 0x000), lui(30, 0x9FC0 + R.DELTA_HI))
        self.assertEqual(r.plan.raw_luis, [0])

    def test_the_range_bound_pair_is_moved_to_the_images_bounds(self):
        saved = dict(R.RANGE_BOUND_LUIS)
        try:
            R.RANGE_BOUND_LUIS.clear()
            R.RANGE_BOUND_LUIS[0x100] = "start"
            _, lay, r = relocated({0x100: lui(8, 0x9FC0), 0x104: addiu(8, 8, 0)})
            self.assertEqual(word(r.ram, 0x100), lui(8, 0x9FC0 + R.DELTA_HI))
        finally:
            R.RANGE_BOUND_LUIS.update(saved)


class Words(unittest.TestCase):
    def test_a_data_word_that_names_moved_code_follows_it_in_either_alias(self):
        words = {0x1000: P9 + 0x210, 0x1004: PB + 0x230, 0x1008: P9 + 0x40, 0x100C: 0x12345678, 0x1010: P9 + 0x2000}
        _, lay, r = relocated(words)
        self.assertEqual(word(r.flash, 0x1000), 0x886A0000 + 0x210)
        self.assertEqual(word(r.flash, 0x1004), 0xA86A0000 + 0x230)
        self.assertEqual(word(r.flash, 0x1008), P9 + 0x40)         # raw code stays in flash
        self.assertEqual(word(r.flash, 0x100C), 0x12345678)
        self.assertEqual(word(r.flash, 0x1010), P9 + 0x2000)       # data


class Whole(unittest.TestCase):
    def test_undoing_the_edits_gives_the_image_back(self):
        words = {0x000: jal(0x200), 0x100: jal(0x200), 0x104: jal(0x040), 0x108: lui(8, 0x9FC0), 0x10C: addiu(8, 8, 0x210), 0x1000: P9 + 0x210,
                 0x040: JR_RA, 0x204: 0xDEADBEEF}
        img, lay, r = relocated(words)
        self.assertEqual(R.undo(r, lay), img)

    def test_a_reference_the_scan_missed_is_found_dangling(self):
        img, lay, r = relocated({0x100: jal(0x200), 0x1000: P9 + 0x210})
        broken = bytearray(r.flash)
        struct.pack_into(">I", broken, 0x1000, P9 + 0x210)
        r2 = R.Result(r.ram, bytes(broken), r.edits, r.plan)
        self.assertEqual(R.dangling(r2, lay), [("data", 0x1000, 0x210)])
        self.assertEqual(R.dangling(r, lay), [])

    def test_a_veneer_entry_is_not_dangling(self):
        img, lay, r = relocated({0x000: jal(0x200)})
        self.assertEqual(R.dangling(r, lay), [])

    def test_a_constant_the_scan_missed_is_found_dangling(self):
        img, lay, r = relocated({0x100: jal(0x200), 0x108: lui(8, 0x9FC0), 0x10C: addiu(8, 8, 0x210)})
        broken = bytearray(r.ram)
        struct.pack_into(">I", broken, 0x108, lui(8, 0x9FC0))
        r2 = R.Result(bytes(broken), r.flash, r.edits, r.plan)
        self.assertEqual(R.dangling(r2, lay), [("ram", 0x108, 0x210)])
        self.assertEqual(R.dangling(r, lay), [])

    def test_a_patch_rewrites_its_word_in_the_ram_image_and_undo_restores_it(self):
        img, lay = bytes(image({0x100: 0x11111111})), layout()
        r = R.relocate(img, lay, patches={0x100: (0x11111111, 0x22222222)})
        self.assertEqual(word(r.ram, 0x100), 0x22222222)
        self.assertEqual(R.undo(r, lay), img)

    def test_a_patch_for_another_image_is_refused(self):
        img, lay = bytes(image({0x100: 0x11111111})), layout()
        with self.assertRaises(R.RelocError):
            R.relocate(img, lay, patches={0x100: (0x33333333, 0x22222222)})
        with self.assertRaises(R.RelocError):
            R.relocate(img, lay, patches={0x000: (0, 1)})

    def test_early_names_that_are_not_functions_are_refused(self):
        with self.assertRaises(R.RelocError):
            R.Layout(FUNCS, {0x000, 0x044}, code_end=CODE_END)


@unittest.skipUnless(os.environ.get("IP24PROM_PAYLOAD"), "IP24PROM_PAYLOAD names the user's IP24 5.3 Rev B10 image")
class UsersImage(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        root = Path(__file__).resolve().parents[2] / "ip22" / "prom"
        cls.img = Path(os.environ["IP24PROM_PAYLOAD"]).read_bytes()
        cls.lay = R.Layout(R.load_functions(root / "functions.txt"), R.load_early(root / "early.txt"))
        cls.plan = R.Plan(cls.img, cls.lay)
        cls.result = R.relocate(cls.img, cls.lay, cls.plan, R.RETYPE)

    def test_what_the_move_touches(self):
        c = self.plan.census()
        self.assertEqual(c[("jal/j in moved code", "to moved")], 4429)
        self.assertEqual(c[("jal/j in moved code", "to raw")], 39)
        self.assertEqual(c[("data words naming moved code", "")], 1046)
        self.assertEqual(c[("lui constants that disagree", "")], 0)
        self.assertEqual({0x6B8, 0x7C4, 0x828, 0x2000, 0x30B4, 0x32A4}, self.plan.veneers)

    def test_undoing_the_edits_gives_SGIs_image_back(self):
        self.assertEqual(R.undo(self.result, self.lay), self.img)

    def test_no_reference_is_left_to_the_cleared_flash(self):
        self.assertEqual(R.dangling(self.result, self.lay), [])

    def test_the_raw_code_is_the_stock_bytes_but_for_the_patched_constants(self):
        patched = {at for where, at, _, _ in self.result.edits if where == "flash"}
        for off, size in self.lay.raw_funcs:
            for at in range(off, off + size, 4):
                if at not in patched:
                    self.assertEqual(self.result.flash[at:at + 4], self.img[at:at + 4], hex(at))

    def test_the_memory_descriptor_call_covers_the_code_and_the_old_region(self):
        words = [struct.unpack_from(">I", self.result.ram, a)[0] for a in (0x2810, 0x2814)]
        self.assertEqual(words, [0x3C04086A, 0x24050160])

    def test_the_code_compresses_below_the_rows_figure(self):
        import lzma
        f = [{"id": lzma.FILTER_LZMA1, "preset": 9 | lzma.PRESET_EXTREME, "lc": 1, "lp": 2, "pb": 2, "dict_size": 1 << 20}]
        self.assertLess(len(lzma.compress(self.result.ram, format=lzma.FORMAT_RAW, filters=f)), 116512)


@unittest.skipUnless(os.environ.get("IP22PROM_PAYLOAD"), "IP22PROM_PAYLOAD names the user's IP22 5.3 Rev E image")
class IndigoImage(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        root = Path(__file__).resolve().parents[2] / "ip22" / "prom"
        cls.img = Path(os.environ["IP22PROM_PAYLOAD"]).read_bytes()
        cls.lay = R.Layout(R.load_functions(root / "functions-reve.txt"), R.load_early(root / "early-reve.txt"), R.CODE_END_REVE, R.RANGE_BOUND_LUIS_REVE)
        cls.plan = R.Plan(cls.img, cls.lay)
        cls.result = R.relocate(cls.img, cls.lay, cls.plan, R.RETYPE_REVE)

    def test_what_the_move_touches(self):
        c = self.plan.census()
        self.assertEqual(c[("jal/j in moved code", "to moved")], 4791)
        self.assertEqual(c[("jal/j in moved code", "to raw")], 39)
        self.assertEqual(c[("data words naming moved code", "")], 1129)
        self.assertEqual(c[("lui constants that disagree", "")], 0)
        self.assertEqual(c[("lui range bounds", "")], 2)
        # the reset routine's jump to the main routine, to the monitor entry and the default vector handler
        self.assertEqual({0x6CC, 0x7D8, 0x21A0}, self.plan.veneers)

    def test_undoing_the_edits_gives_SGIs_image_back(self):
        self.assertEqual(R.undo(self.result, self.lay), self.img)

    def test_no_reference_is_left_to_the_cleared_flash(self):
        self.assertEqual(R.dangling(self.result, self.lay), [])

    def test_the_error_path_function_before_the_main_routine_stays_in_flash(self):
        # fn_02070 calls it and runs before main RAM is usable; the function list once made it part of the main routine
        self.assertIn((0x212C, 0x74), self.lay.raw_funcs)
        self.assertTrue(self.lay.moved(0x21A0))

    def test_the_memory_descriptor_call_covers_the_code_and_the_old_region(self):
        words = [struct.unpack_from(">I", self.result.ram, a)[0] for a in (0x2AB4, 0x2AB8)]
        self.assertEqual(words, [0x3C04086A, 0x24050160])

    def test_the_range_test_names_the_ram_images_bounds(self):
        words = [struct.unpack_from(">I", self.result.ram, a)[0] for a in (0x640, 0x644)]
        self.assertEqual([w & 0xFFFF for w in words], [0x886A, 0x886F])

    def test_the_relocated_code_ends_below_the_memory_the_prom_already_owned(self):
        self.assertLess(R.RAM_PHYS + self.lay.code_end, 0x08740000)


if __name__ == "__main__":
    unittest.main()
