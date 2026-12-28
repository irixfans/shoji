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
    layer = random.Random(7).randbytes(70000)


@unittest.skipUnless(PAYLOAD_IGO, "IP22PROM_PAYLOAD names the user's IP22 5.3 Rev E image")
class IndigoPacked(unittest.TestCase):
    """The Indigo2's flash: Rev E's code compressed behind the little-endian PROM, which sits above the stream."""
    B = D.INDIGO2
    le = elf(True, [(D.FLASH_BASE + B.le_at, 5, bytes(range(256)) * 4), (D.FLASH_BASE + B.le_at + 0x500, 5, b"\x11\x22\x33\x44" * 3)])

    @classmethod
    def setUpClass(cls):
        cls.stock = Path(PAYLOAD_IGO).read_bytes()
        cls.lay = D.load(board=cls.B)
        cls.flash, cls.rep = D.build(cls.stock, cls.lay, cls.le, Fake.layer, Fake.unpack, board=cls.B)

    def checks(self, flash):
        return D.check(flash, self.stock, self.lay, self.le, Fake.layer, Fake.unpack, board=self.B)

    def test_every_check_passes(self):
        res = self.checks(self.flash)
        self.assertEqual([r for r in res if not r[1]], [])

    def test_the_image_is_the_flash_size_and_the_same_inputs_give_the_same_image(self):
        self.assertEqual(len(self.flash), R.FLASH_BYTES)
        self.assertEqual(D.build(self.stock, self.lay, self.le, Fake.layer, Fake.unpack, board=self.B)[0], self.flash)

    def test_a_flipped_bit_in_the_stream_fails_the_check(self):
        bad = bytearray(self.flash)
        bad[self.rep["stream_at"] + 100] ^= 4
        self.assertTrue([r for r in self.checks(bytes(bad)) if not r[1]])

    def test_sgis_call_to_the_automatic_boot_is_left_as_sgi_wrote_it(self):
        plain = R.relocate(self.stock, self.lay, patches=self.B.retype)
        self.assertEqual(self.rep["relocated"].ram, plain.ram, "SGI's code in RAM is the plain relocation: nothing of ours is called before the automatic boot")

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
                 (D.UNPACK_AT, D.UNPACK_AT + D.UNPACK_ROOM), (D.TABLE_AT, D.TABLE_AT + layerslot.TABLE_BYTES)]
        for i, (a, b) in enumerate(taken):
            for c, d in taken[i + 1:]:
                self.assertFalse(a < d and c < b, (hex(a), hex(c)))
        for a, n in self.rep["pieces"]:
            for lo, hi in taken:
                self.assertFalse(a < hi and lo < a + n, (hex(a), hex(lo)))
            for off in range(a, a + n, 4):
                self.assertTrue(self.lay.moved(off) and off not in self.rep["relocated"].plan.veneers)
        self.assertEqual(sum(n for _, n in self.rep["pieces"]), len(Fake.layer) + layerslot.SLOT_PAGE)

    def test_the_express_files_get_their_own_slot_and_leave_the_layer_and_the_rest_alone(self):
        files = [random.Random(k).randbytes(n) for k, n in enumerate((3552, 9142, 2176, 2176))]
        flash, rep = D.build(self.stock, self.lay, self.le, Fake.layer, Fake.unpack, board=self.B, express=files)
        res = D.check(flash, self.stock, self.lay, self.le, Fake.layer, Fake.unpack, board=self.B, express=files)
        self.assertEqual([r for r in res if not r[1]], [])
        self.assertIn("the Express files through their slot table", [r[0] for r in res])
        le = D.flash_order(flash)
        blob = layerslot.read(le, D.EXPRESS_TABLE_AT)
        self.assertEqual(struct.unpack_from(">4I", blob), (3552, 9142, 2176, 2176))
        self.assertEqual(blob[16:], b"".join(files))
        self.assertEqual(layerslot.read(le, D.TABLE_AT), layerslot.blob("ip22", Fake.layer))
        bad = bytearray(flash)
        bad[D.EXPRESS_TABLE_AT + 8] ^= 1
        self.assertIn("the Express files through their slot table", [r[0] for r in D.check(bytes(bad), self.stock, self.lay, self.le, Fake.layer, Fake.unpack, board=self.B, express=files) if not r[1]])

    def test_an_express_file_longer_than_its_place_in_ram_or_missing_is_refused(self):
        for files in ([b"x" * 4097, b"x", b"x", b"x"], [b"x", b"x" * 12289, b"x", b"x"], [b"x", b"x", b"", b"x"], [b"x"] * 3):
            with self.assertRaises(D.PackError):
                D.build(self.stock, self.lay, self.le, Fake.layer, Fake.unpack, board=self.B, express=files)

    def test_the_newport_tables_are_SGIs_bytes_as_the_little_endian_half_reads_them(self):
        # the stock Rev E tables stay big-endian words in the flash; newport::in_stock_tables makes the little-endian PROM read them lane-swapped
        lo, hi = 0x71370, 0x72FC8
        self.assertEqual(self.flash[lo:hi], self.stock[lo:hi])

    def test_the_data_past_the_code_is_SGIs_but_for_the_words_that_follow_the_move(self):
        changed = {at for at, _ in self.rep["relocated"].plan.words}
        for at in range(self.lay.code_end, R.FLASH_BYTES, 4):
            if at not in changed:
                self.assertEqual(self.flash[at:at + 4], self.stock[at:at + 4], hex(at))

    def test_a_little_endian_prom_linked_for_the_indy_is_refused(self):
        with self.assertRaises(D.PackError):
            D.build(self.stock, self.lay, Fake.le, Fake.layer, Fake.unpack, board=self.B)

    def test_the_indys_image_is_refused(self):
        if not PAYLOAD:
            self.skipTest("IP24PROM_PAYLOAD names the user's IP24 5.3 Rev B10 image")
        with self.assertRaises(R.RelocError):
            D.build(Path(PAYLOAD).read_bytes(), self.lay, self.le, Fake.layer, Fake.unpack, board=self.B)

    def test_the_command_line_builds_and_checks_it_and_names_the_paths_it_wants(self):
        import contextlib
        import io
        import tempfile
        with tempfile.TemporaryDirectory() as t:
            t = Path(t)
            for name, data in (("be", self.stock), ("le", self.le), ("layer", Fake.layer), ("unpack", Fake.unpack)):
                (t / name).write_bytes(data)
            args = ["--board", "indigo2", *(str(t / n) for n in ("be", "le", "layer", "unpack"))]
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(D.main(["x", "image", *args, str(t / "out")]), 0)
                self.assertEqual((t / "out").read_bytes(), self.flash)
                self.assertEqual(D.main(["x", "check", "--board", "indigo2", str(t / "out"), *args[2:]]), 0)
            with self.assertRaises(SystemExit), contextlib.redirect_stderr(io.StringIO()):
                D.main(["x", "image", *args, str(t / "unpack"), str(t / "out")])

    def test_le_env_names_the_boards_own_address(self):
        import contextlib
        import io
        for board, at in (("indy", "0x20000"), ("indigo2", "0x40800")):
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
        cls.flash, cls.rep = D.build(cls.stock, cls.lay, Fake.le, Fake.layer, Fake.unpack)

    def test_every_check_passes(self):
        res = D.check(self.flash, self.stock, self.lay, Fake.le, Fake.layer, Fake.unpack)
        self.assertEqual([r for r in res if not r[1]], [])

    def test_the_image_is_the_flash_size_and_the_same_inputs_give_the_same_image(self):
        self.assertEqual(len(self.flash), R.FLASH_BYTES)
        self.assertEqual(D.build(self.stock, self.lay, Fake.le, Fake.layer, Fake.unpack)[0], self.flash)

    def test_a_flipped_bit_in_the_stream_fails_the_check(self):
        bad = bytearray(self.flash)
        bad[self.rep["stream_at"] + 100] ^= 4
        self.assertTrue([r for r in D.check(bytes(bad), self.stock, self.lay, Fake.le, Fake.layer, Fake.unpack) if not r[1]])

    def test_a_flipped_bit_in_the_layer_fails_the_check(self):
        bad = bytearray(self.flash)
        bad[self.rep["pieces"][1][0] + 8] ^= 1
        self.assertIn("the layer through the slot table", [r[0] for r in D.check(bytes(bad), self.stock, self.lay, Fake.le, Fake.layer, Fake.unpack) if not r[1]])

    def test_sgis_call_to_the_automatic_boot_is_left_as_sgi_wrote_it(self):
        plain = R.relocate(self.stock, self.lay, patches=R.RETYPE)
        self.assertEqual(self.rep["relocated"].ram, plain.ram, "SGI's code in RAM is the plain relocation: nothing of ours is called before the automatic boot")

    def test_the_vectors_reach_sgis_targets_and_ours(self):
        for v in D.VECTORS:
            first = be(self.stock, v)
            target = ((first & 0x3FFFFFF) << 2 & 0x0FFFFFFF) - 0x0FC00000
            self.assertEqual(run(self.flash, v, True), target, hex(v))
            self.assertEqual(run(self.flash, v, False), D.LE_AT + v, hex(v))

    def test_the_layer_pieces_avoid_everything_else_and_read_back(self):
        taken = [(D.LE_AT, D.LE_AT + D.LE_ROOM), (self.rep["stream_at"], D.UNPACK_AT + D.UNPACK_ROOM), (D.TABLE_AT, D.TABLE_AT + layerslot.TABLE_BYTES)]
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
        veneers = {v + k for v in self.rep["relocated"].plan.veneers for k in range(16)}
        for off, size in self.lay.moved_funcs:
            for at in range(off, off + size):
                if at not in veneers and not any(lo <= at < hi for lo, hi in used):
                    self.assertEqual(self.flash[at], 0xFF, hex(at))

    def test_a_layer_that_does_not_fit_is_refused(self):
        with self.assertRaises(D.PackError):
            D.build(self.stock, self.lay, Fake.le, bytes(200000), Fake.unpack)

    def test_a_little_endian_prom_outside_its_room_is_refused(self):
        for at, size in ((D.LE_AT + 4, 64), (D.LE_AT, D.LE_ROOM + 4), (D.LE_AT + 2, 64)):
            le = elf(True, [(D.FLASH_BASE + at, 5, bytes(size))])
            with self.assertRaises(D.PackError):
                D.build(self.stock, self.lay, le, Fake.layer, Fake.unpack)

    def test_an_unpacker_linked_elsewhere_or_too_big_is_refused(self):
        for at, size in ((D.UNPACK_AT + 0x80, 64), (D.UNPACK_AT + 0x40, D.UNPACK_ROOM)):
            u = elf(False, [(D.FLASH_BASE + at, 5, bytes(size))])
            with self.assertRaises(D.PackError):
                D.build(self.stock, self.lay, Fake.le, Fake.layer, u)

    def test_an_image_that_is_not_SGIs_is_refused(self):
        with self.assertRaises(R.RelocError):
            D.build(bytes(R.FLASH_BYTES), self.lay, Fake.le, Fake.layer, Fake.unpack)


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


if __name__ == "__main__":
    unittest.main()
