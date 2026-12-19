"""Tests for ip22dual.py: the vector dispatchers on a small interpreter, the packer on SGI's image with stand-in ELFs when IP24PROM_PAYLOAD (the Indy's)
or IP22PROM_PAYLOAD (the Indigo2's) names it, and the unpacker's own code under Unicorn when IP24UNPACK_ELF names its build."""
import lzma
import os
import random
import struct
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ip22dual as D  # noqa: E402
import ip22reloc as R  # noqa: E402
import layerslot  # noqa: E402

PAYLOAD = os.environ.get("IP24PROM_PAYLOAD")
PAYLOAD_IGO = os.environ.get("IP22PROM_PAYLOAD")


def be(buf, at):
    return struct.unpack_from(">I", buf, at)[0]


def run(flash, vector, big):
    """The flash offset a CPU reaches that leaves the vector's nine words through a `j`, as a CPU with Config.BE set (big) or clear."""
    regs, pc, delay = [0] * 32, vector, None
    for _ in range(40):
        w = be(flash, pc)
        op, rs, rt, imm = w >> 26, w >> 21 & 31, w >> 16 & 31, w & 0xFFFF
        nxt, jump = pc + 4, None
        if w == 0:
            pass
        elif op == 0x10 and rs == 0 and w >> 11 & 31 == 16 and w & 7 == 0:       # mfc0 rt, Config
            regs[rt] = 0x8000 if big else 0
        elif op == 0xC:
            regs[rt] = regs[rs] & imm
        elif op == 4:
            if regs[rs] == regs[rt]:
                jump = pc + 4 + ((imm - (imm & 0x8000) * 2) << 2)
        elif op == 2:
            jump = ((w & 0x03FFFFFF) << 2 & 0x0FFFFFFF) - 0x0FC00000
            if delay is None and be(flash, pc + 4) == 0:
                return jump
        else:
            raise AssertionError("unmodelled word %#x at %#x" % (w, pc))
        if delay is not None:
            pc, delay = delay, None
            continue
        if jump is not None:
            delay = jump
        pc = nxt
    raise AssertionError("no jump out of the vector at %#x" % vector)


def elf(little, segments, entry=0):
    """A minimal ELF32 with one PT_LOAD per (vaddr, flags, bytes)."""
    e = ">" if not little else "<"
    head = b"\x7fELF" + bytes([1, 1 if little else 2, 1]) + bytes(9)
    phoff = 52
    data_at = phoff + 32 * len(segments)
    out = head + struct.pack(e + "HHIIIIIHHHHHH", 2, 8, 1, entry, phoff, 0, 0, 52, 32, len(segments), 0, 0, 0)
    body = b""
    for i, (vaddr, flags, data) in enumerate(segments):
        out += struct.pack(e + "8I", 1, data_at + len(body), vaddr, vaddr, len(data), len(data), flags, 4)
        body += data
    return out + body


class Dispatch(unittest.TestCase):
    def test_the_encodings_are_the_assemblers(self):
        self.assertEqual(D.mfc0_config(26), 0x401A8000)        # mfc0 k0, c0_config
        self.assertEqual(D.andi(26, 26, 0x8000), 0x335A8000)    # andi k0, k0, 0x8000
        self.assertEqual(D.dispatcher(0, 0)[3], 0x13400003)     # beqz k0, +3 words

    def test_a_big_endian_cpu_takes_sgis_jump_and_a_little_endian_one_ours(self):
        f = bytearray(0x1000)
        for v in D.VECTORS:
            stock = 0x08000000 | (D.FLASH_BASE + 0x900 + v) >> 2 & 0x3FFFFFF
            for k, w in enumerate(D.dispatcher(stock, D.LE_AT + v)):
                struct.pack_into(">I", f, v + 4 * k, w)
            self.assertEqual(run(f, v, True), 0x900 + v, hex(v))
            self.assertEqual(run(f, v, False), D.LE_AT + v, hex(v))

    def test_the_dispatcher_uses_only_k0(self):
        for w in D.dispatcher(0x08000000, 0):
            if w >> 26 in (0x10, 0xC):
                self.assertEqual(w >> 16 & 31, 26)
                self.assertIn(w >> 21 & 31, (0, 26))

    def test_the_dispatcher_fits_before_the_next_vector(self):
        self.assertLessEqual(4 * len(D.dispatcher(0, 0)), 0x40)


class Fake:
    """Stand-in ELFs and a layer for the packer."""
    le = elf(True, [(D.FLASH_BASE + D.LE_AT, 5, bytes(range(256)) * 4), (D.FLASH_BASE + D.LE_AT + 0x500, 5, b"\x11\x22\x33\x44" * 3)])
    unpack = elf(False, [(D.FLASH_BASE + D.UNPACK_AT, 4, b"\0" * 8), (D.FLASH_BASE + D.UNPACK_AT + 0x40, 5, struct.pack(">4I", 1, 2, 3, 4) * 20)])
    hook = elf(False, [(D.FLASH_BASE + D.HOOK_AT, 5, struct.pack(">4I", 5, 6, 7, 8) * 100)], entry=D.FLASH_BASE + D.HOOK_AT)
    hook_igo = elf(False, [(D.FLASH_BASE + D.INDIGO2.hook_at, 5, struct.pack(">4I", 5, 6, 7, 8) * 100)], entry=D.FLASH_BASE + D.INDIGO2.hook_at)
    layer = random.Random(7).randbytes(70000)


@unittest.skipUnless(PAYLOAD_IGO, "IP22PROM_PAYLOAD names the user's IP22 5.3 Rev E image")
class IndigoPacked(unittest.TestCase):
    """The Indigo2's flash: Rev E's code compressed behind the little-endian PROM, which sits above the stream, and the os_type hook."""
    B = D.INDIGO2
    le = elf(True, [(D.FLASH_BASE + B.le_at, 5, bytes(range(256)) * 4), (D.FLASH_BASE + B.le_at + 0x500, 5, b"\x11\x22\x33\x44" * 3)])

    @classmethod
    def setUpClass(cls):
        cls.stock = Path(PAYLOAD_IGO).read_bytes()
        cls.lay = D.load(board=cls.B)
        cls.flash, cls.rep = D.build(cls.stock, cls.lay, cls.le, Fake.layer, Fake.unpack, Fake.hook_igo, board=cls.B)

    def checks(self, flash):
        return D.check(flash, self.stock, self.lay, self.le, Fake.layer, Fake.unpack, Fake.hook_igo, board=self.B)

    def test_every_check_passes(self):
        res = self.checks(self.flash)
        self.assertEqual([r for r in res if not r[1]], [])
        self.assertIn("the os_type hook", [r[0] for r in res])

    def test_the_image_is_the_flash_size_and_the_same_inputs_give_the_same_image(self):
        self.assertEqual(len(self.flash), R.FLASH_BYTES)
        self.assertEqual(D.build(self.stock, self.lay, self.le, Fake.layer, Fake.unpack, Fake.hook_igo, board=self.B)[0], self.flash)

    def test_a_flipped_bit_in_the_stream_fails_the_check(self):
        bad = bytearray(self.flash)
        bad[self.rep["stream_at"] + 100] ^= 4
        self.assertTrue([r for r in self.checks(bytes(bad)) if not r[1]])

    def test_the_vectors_reach_sgis_targets_and_ours(self):
        for v in D.VECTORS:
            first = be(self.stock, v)
            target = ((first & 0x3FFFFFF) << 2 & 0x0FFFFFFF) - 0x0FC00000
            self.assertEqual(run(self.flash, v, True), target, hex(v))
            self.assertEqual(run(self.flash, v, False), self.B.le_at + v, hex(v))

    def test_the_stream_ends_in_the_free_run_before_the_inline_text(self):
        self.assertLessEqual(self.rep["stream_at"] + self.rep["stream"], self.B.stream_end)
        self.assertTrue(self.lay.moved(self.B.stream_end - 4) and not self.lay.moved(0x4047C))

    def test_the_parts_and_the_layer_pieces_do_not_overlap_and_read_back(self):
        taken = [(self.B.le_at, self.B.le_at + D.LE_ROOM), (self.rep["stream_at"], self.rep["stream_at"] + self.rep["stream"]),
                 (D.UNPACK_AT, D.UNPACK_AT + D.UNPACK_ROOM), (D.TABLE_AT, D.TABLE_AT + layerslot.TABLE_BYTES),
                 (self.B.hook_at, self.B.hook_at + len(D.hook_code(Fake.hook_igo, self.B)))]
        for i, (a, b) in enumerate(taken):
            for c, d in taken[i + 1:]:
                self.assertFalse(a < d and c < b, (hex(a), hex(c)))
        for a, n in self.rep["pieces"]:
            for lo, hi in taken:
                self.assertFalse(a < hi and lo < a + n, (hex(a), hex(lo)))
            for off in range(a, a + n, 4):
                self.assertTrue(self.lay.moved(off) and off not in self.rep["relocated"].plan.veneers)
        self.assertEqual(sum(n for _, n in self.rep["pieces"]), len(Fake.layer) + layerslot.SLOT_PAGE)

    def test_the_newport_tables_are_SGIs_bytes_as_the_little_endian_half_reads_them(self):
        # the stock Rev E tables stay big-endian words in the flash; newport::in_stock_tables makes the little-endian PROM read them lane-swapped
        lo, hi = 0x71370, 0x72FC8
        self.assertEqual(self.flash[lo:hi], self.stock[lo:hi])

    def test_the_data_past_the_code_is_SGIs_but_for_the_words_that_follow_the_move(self):
        changed = {at for at, _ in self.rep["relocated"].plan.words}
        for at in range(self.lay.code_end, R.FLASH_BYTES, 4):
            if at not in changed:
                self.assertEqual(self.flash[at:at + 4], self.stock[at:at + 4], hex(at))

    def test_each_board_needs_a_hook_linked_for_it(self):
        with self.assertRaises(D.PackError):
            D.build(self.stock, self.lay, self.le, Fake.layer, Fake.unpack, None, board=self.B)
        with self.assertRaises(D.PackError):
            D.build(self.stock, self.lay, self.le, Fake.layer, Fake.unpack, Fake.hook, board=self.B)
        with self.assertRaises(D.PackError):
            D.build(bytes(R.FLASH_BYTES), D.load(), Fake.le, Fake.layer, Fake.unpack, None)

    def test_the_call_after_a_failed_power_on_test_is_left_alone_and_the_normal_call_goes_to_the_veneer(self):
        site, old = D.hook_site(self.stock, self.B)
        self.assertEqual((site, old), (0x2490, 0x0FF04090), "jal to the automatic boot at 0x10240")
        self.assertEqual(be(self.stock, 0x2424), old, "the diagmode=dc path calls it too")
        rel, hole = D.relocated(self.stock, self.lay, self.B)
        self.assertEqual(be(rel.ram, site), D.jal(R.RAM_PHYS + hole))
        self.assertEqual(be(rel.ram, 0x2424), D.jal(R.RAM_PHYS + 0x10240), "still the automatic boot, in the RAM image")
        self.assertEqual([be(rel.ram, hole + 4 * k) for k in range(10)], D.veneer_words(hole, self.B))
        self.assertEqual(be(rel.ram, hole + 32), 0x08000000 | (R.RAM_PHYS + 0x10240) >> 2 & 0x03FFFFFF)
        self.assertEqual(R.undo(rel, self.lay), self.stock)

    def test_the_hook_is_called_with_the_boards_own_printf(self):
        self.assertEqual(self.B.printf, 0x44D40)
        self.assertEqual(be(self.stock, 0x44D40), 0x27BDFF50, "addiu sp,sp,-176: the printf's prologue, as the Indy's at 0x3cac0")
        import contextlib
        import io
        for board, printf in (("indy", 0x3CAC0), ("indigo2", 0x44D40)):
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                D.main(["x", "hook-env", "--board", board])
            self.assertEqual(out.getvalue().split()[1], "PRINTF_AT=%#x" % (0xA0000000 | R.RAM_PHYS + printf))

    def test_a_little_endian_prom_linked_for_the_indy_is_refused(self):
        with self.assertRaises(D.PackError):
            D.build(self.stock, self.lay, Fake.le, Fake.layer, Fake.unpack, None, board=self.B)

    def test_the_indys_image_is_refused(self):
        if not PAYLOAD:
            self.skipTest("IP24PROM_PAYLOAD names the user's IP24 5.3 Rev B10 image")
        with self.assertRaises(R.RelocError):
            D.build(Path(PAYLOAD).read_bytes(), self.lay, self.le, Fake.layer, Fake.unpack, Fake.hook_igo, board=self.B)

    def test_the_command_line_builds_and_checks_it_and_names_the_paths_it_wants(self):
        import contextlib
        import io
        import tempfile
        with tempfile.TemporaryDirectory() as t:
            t = Path(t)
            for name, data in (("be", self.stock), ("le", self.le), ("layer", Fake.layer), ("unpack", Fake.unpack), ("hook", Fake.hook_igo)):
                (t / name).write_bytes(data)
            args = ["--board", "indigo2", *(str(t / n) for n in ("be", "le", "layer", "unpack", "hook"))]
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(D.main(["x", "image", *args, str(t / "out")]), 0)
                self.assertEqual((t / "out").read_bytes(), self.flash)
                self.assertEqual(D.main(["x", "check", "--board", "indigo2", str(t / "out"), *args[2:]]), 0)
            with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
                D.main(["x", "image", *args, str(t / "hook"), str(t / "out")])

    def test_le_env_names_the_boards_own_address(self):
        import contextlib
        import io
        for board, at in (("indy", "0x20000"), ("indigo2", "0x41000")):
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                D.main(["x", "le-env", "--board", board])
            self.assertEqual(out.getvalue().split()[0], "LE_AT=" + at)


@unittest.skipUnless(PAYLOAD, "IP24PROM_PAYLOAD names the user's IP24 5.3 Rev B10 image")
class Packed(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.stock = Path(PAYLOAD).read_bytes()
        cls.lay = D.load()
        cls.flash, cls.rep = D.build(cls.stock, cls.lay, Fake.le, Fake.layer, Fake.unpack, Fake.hook)

    def test_every_check_passes(self):
        res = D.check(self.flash, self.stock, self.lay, Fake.le, Fake.layer, Fake.unpack, Fake.hook)
        self.assertEqual([r for r in res if not r[1]], [])

    def test_the_image_is_the_flash_size_and_the_same_inputs_give_the_same_image(self):
        self.assertEqual(len(self.flash), R.FLASH_BYTES)
        self.assertEqual(D.build(self.stock, self.lay, Fake.le, Fake.layer, Fake.unpack, Fake.hook)[0], self.flash)

    def test_a_flipped_bit_in_the_stream_fails_the_check(self):
        bad = bytearray(self.flash)
        bad[self.rep["stream_at"] + 100] ^= 4
        self.assertTrue([r for r in D.check(bytes(bad), self.stock, self.lay, Fake.le, Fake.layer, Fake.unpack, Fake.hook) if not r[1]])

    def test_a_flipped_bit_in_the_layer_fails_the_check(self):
        bad = bytearray(self.flash)
        bad[self.rep["pieces"][1][0] + 8] ^= 1
        self.assertIn("the layer through the slot table", [r[0] for r in D.check(bytes(bad), self.stock, self.lay, Fake.le, Fake.layer, Fake.unpack, Fake.hook) if not r[1]])

    def test_the_vectors_reach_sgis_targets_and_ours(self):
        for v in D.VECTORS:
            first = be(self.stock, v)
            target = ((first & 0x3FFFFFF) << 2 & 0x0FFFFFFF) - 0x0FC00000
            self.assertEqual(run(self.flash, v, True), target, hex(v))
            self.assertEqual(run(self.flash, v, False), D.LE_AT + v, hex(v))

    def test_the_layer_pieces_avoid_everything_else_and_read_back(self):
        taken = [(D.LE_AT, D.LE_AT + D.LE_ROOM), (self.rep["stream_at"], D.UNPACK_AT + D.UNPACK_ROOM), (D.TABLE_AT, D.TABLE_AT + layerslot.TABLE_BYTES),
                 (D.HOOK_AT, D.HOOK_AT + len(D.hook_code(Fake.hook)))]
        for a, n in self.rep["pieces"]:
            for lo, hi in taken:
                self.assertFalse(a < hi and lo < a + n, (hex(a), hex(lo)))
            for off in range(a, a + n, 4):
                self.assertTrue(self.lay.moved(off) and off not in self.rep["relocated"].plan.veneers)
        self.assertEqual(sum(n for _, n in self.rep["pieces"]), len(Fake.layer) + layerslot.SLOT_PAGE)

    def test_the_data_past_the_code_is_SGIs_but_for_the_words_that_follow_the_move(self):
        changed = {at for at, _ in self.rep["relocated"].plan.words}
        for at in range(self.lay.code_end, R.FLASH_BYTES, 4):
            if at not in changed:
                self.assertEqual(self.flash[at:at + 4], self.stock[at:at + 4], hex(at))

    def test_erased_flash_stays_erased(self):
        used = [(D.LE_AT, D.LE_AT + D.LE_ROOM), (D.TABLE_AT, D.TABLE_AT + 0x100)] + [(a, a + n) for a, n in self.rep["pieces"]]
        used += [(self.rep["stream_at"], D.UNPACK_AT + D.UNPACK_ROOM)]
        used += [(D.HOOK_AT, D.HOOK_AT + len(D.hook_code(Fake.hook)))]
        veneers = {v + k for v in self.rep["relocated"].plan.veneers for k in range(16)}
        for off, size in self.lay.moved_funcs:
            for at in range(off, off + size):
                if at not in veneers and not any(lo <= at < hi for lo, hi in used):
                    self.assertEqual(self.flash[at], 0xFF, hex(at))

    def test_a_layer_that_does_not_fit_is_refused(self):
        with self.assertRaises(D.PackError):
            D.build(self.stock, self.lay, Fake.le, bytes(200000), Fake.unpack, Fake.hook)

    def test_a_little_endian_prom_outside_its_room_is_refused(self):
        for at, size in ((D.LE_AT + 4, 64), (D.LE_AT, D.LE_ROOM + 4), (D.LE_AT + 2, 64)):
            le = elf(True, [(D.FLASH_BASE + at, 5, bytes(size))])
            with self.assertRaises(D.PackError):
                D.build(self.stock, self.lay, le, Fake.layer, Fake.unpack, Fake.hook)

    def test_an_unpacker_linked_elsewhere_or_too_big_is_refused(self):
        for at, size in ((D.UNPACK_AT + 0x80, 64), (D.UNPACK_AT + 0x40, D.UNPACK_ROOM)):
            u = elf(False, [(D.FLASH_BASE + at, 5, bytes(size))])
            with self.assertRaises(D.PackError):
                D.build(self.stock, self.lay, Fake.le, Fake.layer, u, Fake.hook)

    def test_a_hook_linked_elsewhere_too_big_or_entered_elsewhere_is_refused(self):
        entry = D.FLASH_BASE + D.HOOK_AT
        for at, size, e in ((D.HOOK_AT + 0x40, 64, entry + 0x40), (D.HOOK_AT, D.HOOK_ROOM + 4, entry), (D.HOOK_AT, 64, entry + 4)):
            h = elf(False, [(D.FLASH_BASE + at, 5, bytes(size))], entry=e)
            with self.assertRaises(D.PackError):
                D.build(self.stock, self.lay, Fake.le, Fake.layer, Fake.unpack, h)

    def test_the_boards_call_to_the_automatic_boot_goes_to_a_veneer_that_calls_the_hook_and_goes_on(self):
        rel, hole = D.relocated(self.stock, self.lay)
        site, old = D.hook_site(self.stock)
        self.assertEqual(old, 0x0FF03EC4, "jal to the automatic boot at 0xfb10")
        self.assertEqual(be(rel.ram, site), D.jal(R.RAM_PHYS + hole))
        self.assertEqual([be(rel.ram, hole + 4 * k) for k in range(10)], D.veneer_words(hole))
        # in a hole: no moved function, no trampoline, only zeros in the plain relocation
        plain = R.relocate(self.stock, self.lay, patches=R.RETYPE)
        self.assertEqual(plain.ram[hole:hole + 40], bytes(40))
        self.assertFalse(any(self.lay.moved(hole + k) for k in range(0, 40, 4)))
        # and SGI's image comes back from the relocated pair, the veneer and the patched call undone
        self.assertEqual(R.undo(rel, self.lay), self.stock)

    def test_the_hook_site_is_found_once_and_refused_when_it_is_not(self):
        with self.assertRaises(D.PackError):
            D.hook_site(bytes(R.FLASH_BYTES))
        twice = bytearray(self.stock)
        site, old = D.hook_site(self.stock)
        for o in range(D.BOARD_INIT[0], D.BOARD_INIT[1], 4):
            if o != site and be(twice, o) == 0:
                struct.pack_into(">I", twice, o, old)
                break
        with self.assertRaises(D.PackError):
            D.hook_site(bytes(twice))

    def test_an_image_that_is_not_SGIs_is_refused(self):
        with self.assertRaises(R.RelocError):
            D.build(bytes(R.FLASH_BYTES), self.lay, Fake.le, Fake.layer, Fake.unpack, Fake.hook)


UNPACK_ELF = os.environ.get("IP24UNPACK_ELF")
try:
    import unicorn
except ImportError:
    unicorn = None


@unittest.skipUnless(UNPACK_ELF and unicorn, "IP24UNPACK_ELF names the unpacker's build, and Unicorn is installed")
class Unpacker(unittest.TestCase):
    """The unpacker's own code, from the ELF the build makes, run on a big-endian MIPS under Unicorn."""
    STACK = 0xA87F8000
    GOAL = 0xA0000000 | R.RAM_PHYS + D.MAIN

    def run_flash(self, flash, regs, goal=None):
        from unicorn import Uc, UC_ARCH_MIPS, UC_MODE_MIPS32, UC_MODE_BIG_ENDIAN, UC_HOOK_CODE
        from unicorn import mips_const as mc
        mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS32 | UC_MODE_BIG_ENDIAN)
        mu.mem_map(0x1FC00000, R.FLASH_BYTES)
        mu.mem_write(0x1FC00000, bytes(flash))
        mu.mem_map(0x08600000, 0x200000)
        for i, v in regs.items():
            mu.reg_write(mc.UC_MIPS_REG_0 + i, v)
        mu.reg_write(mc.UC_MIPS_REG_PC, D.FLASH_BASE + D.UNPACK_AT + 0x40)
        mu.emu_start(D.FLASH_BASE + D.UNPACK_AT + 0x40, goal or self.GOAL, count=300_000_000)
        return mu, mc

    def flash_with(self, ram, board=D.INDY):
        flash = bytearray(b"\xff" * R.FLASH_BYTES)
        at, code = D.unpacker(Path(UNPACK_ELF).read_bytes())
        stream = D.encode(ram)
        stream_at = 0x10000
        flash[stream_at:stream_at + len(stream)] = stream
        flash[D.UNPACK_AT:D.UNPACK_AT + 28] = D.MAGIC + struct.pack(">6I", stream_at, R.RAM_PHYS, len(ram), board.probs_phys, R.RAM_PHYS + board.main, len(stream))
        flash[at:at + len(code)] = code
        return flash

    def check_registers(self, mu, mc, regs, goal=None):
        for i, v in regs.items():
            if i not in (1, 26 + 100):
                self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_0 + i), v, "register %d" % i)
        self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_1), goal or self.GOAL)

    def regs(self):
        r = {i: random.Random(i).getrandbits(32) | 0x1000 for i in range(2, 32)}
        r[29] = self.STACK
        return r

    def test_it_decodes_a_stream_leaves_every_register_but_at_and_enters_the_code(self):
        ram = random.Random(5).randbytes(3000) + bytes(5000) + b"the PROM " * 2000
        flash = self.flash_with(ram)
        regs = self.regs()
        mu, mc = self.run_flash(flash, regs)
        self.assertEqual(bytes(mu.mem_read(R.RAM_PHYS, len(ram))), ram)
        self.check_registers(mu, mc, regs)

    @unittest.skipUnless(PAYLOAD, "IP24PROM_PAYLOAD names the user's IP24 5.3 Rev B10 image")
    def test_it_decodes_SGIs_relocated_code(self):
        stock = Path(PAYLOAD).read_bytes()
        rel = R.relocate(stock, D.load(), patches=R.RETYPE)
        flash = self.flash_with(rel.ram)
        regs = self.regs()
        mu, mc = self.run_flash(flash, regs)
        self.assertEqual(bytes(mu.mem_read(R.RAM_PHYS, len(rel.ram))), rel.ram)
        self.check_registers(mu, mc, regs)

    @unittest.skipUnless(PAYLOAD_IGO, "IP22PROM_PAYLOAD names the user's IP22 5.3 Rev E image")
    def test_it_decodes_the_indigo2s_relocated_code_with_its_own_model_and_entry(self):
        b = D.INDIGO2
        stock = Path(PAYLOAD_IGO).read_bytes()
        rel = R.relocate(stock, D.load(board=b), patches=b.retype)
        flash = self.flash_with(rel.ram, b)
        regs = self.regs()
        goal = 0xA0000000 | R.RAM_PHYS + b.main
        mu, mc = self.run_flash(flash, regs, goal)
        self.assertEqual(bytes(mu.mem_read(R.RAM_PHYS, len(rel.ram))), rel.ram)
        self.check_registers(mu, mc, regs, goal)


@unittest.skipUnless(unicorn, "Unicorn is installed")
class Veneer(unittest.TestCase):
    """The veneer the board bring-up's call goes to, run on a big-endian MIPS under Unicorn with stand-ins for the hook and the automatic boot."""

    def test_it_calls_the_hook_then_the_automatic_boot_which_returns_to_the_board_bring_up_with_sp_and_the_return_address_kept(self):
        for board in (D.INDY, D.INDIGO2):
            with self.subTest(board=board.name):
                self.call_hook(board)

    def call_hook(self, board):
        from unicorn import Uc, UC_ARCH_MIPS, UC_MODE_MIPS32, UC_MODE_BIG_ENDIAN
        from unicorn import mips_const as mc
        hole, caller, marks = 0x1000, 0x100, 0x08700000
        mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS32 | UC_MODE_BIG_ENDIAN)
        mu.mem_map(0x1FC00000, R.FLASH_BYTES)
        mu.mem_map(0x08600000, 0x200000)
        ram = lambda off: R.RAM_PHYS + off
        words = lambda at, ws: mu.mem_write(at, b"".join(struct.pack(">I", w) for w in ws))
        # the hook: marks 1 at `marks` and returns; the automatic boot: marks 2 at `marks + 4` and returns to its caller
        store = lambda v, off: [R.lui(8, marks >> 16), 0x24090000 | v, 0xAD090000 | off, 0]
        words(0x1FC00000 + board.hook_at, store(1, 0)[:3] + [0x03E00008, 0])
        words(ram(board.autoload), store(2, 4)[:3] + [0x03E00008, 0])
        words(ram(hole), D.veneer_words(hole, board))
        # the board bring-up's site: jal to the veneer, a nop in the delay slot, then the landing word the run stops on
        words(ram(caller), [D.jal(ram(hole)), 0, 0])
        mu.reg_write(mc.UC_MIPS_REG_29, 0xA86F8000)
        mu.reg_write(mc.UC_MIPS_REG_31, 0x12345678)
        mu.emu_start(0xA0000000 | ram(caller), 0xA0000000 | ram(caller + 8), count=100)
        self.assertEqual(struct.unpack(">2I", bytes(mu.mem_read(marks, 8))), (1, 2))
        self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_29), 0xA86F8000)
        self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_31), 0xA0000000 | ram(caller + 8), "the automatic boot returned to the call's next word")


if __name__ == "__main__":
    unittest.main()
