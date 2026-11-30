"""Tests for dualpack.py. The unpackers run in Unicorn when O2UNPACK_BE and O2UNPACK_LE name their raw builds."""
import os
import random
import struct
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import dualpack as dp  # noqa: E402
import pack  # noqa: E402

BE_BIN, LE_BIN = os.environ.get("O2UNPACK_BE"), os.environ.get("O2UNPACK_LE")
RAM_BASE = 0x81000000


def fake_firmware(seed, little, n=0x10000, text=0x6000):
    """A built segment's shape: three chunks tiling the RAM image, `text` bytes of code-like words first, the
    segment header and the first record being the image's own first 0x48 bytes."""
    r = random.Random(seed)
    code = b"".join(struct.pack("<I" if little else ">I", 0x27BD0000 | r.randrange(8) * 8 | r.randrange(4) << 16) for _ in range(text // 4))
    img = bytearray(code + bytes(r.choice(b"abcdef\0\0\0") for _ in range(n - text)))
    mid = text + (n - text) // 2
    img[0x40:0x48] = struct.pack(">II", RAM_BASE, text)
    img[8:12], img[0x12] = b"SHDR", 3
    seg = bytearray(img[:text])
    seg += struct.pack(">II", RAM_BASE + text, mid - text) + img[text:mid]
    seg += struct.pack(">II", RAM_BASE + mid, n - mid) + img[mid:n]
    seg += struct.pack(">III", RAM_BASE, 0, 0)
    seg[12:16] = struct.pack(">I", len(seg))
    return bytes(img), pack.fix_sums(bytes(seg)), text


def model_load_map(seg):
    """post1's load map copy (ip32/prom/post1/src/logic.rs): the entry, the RAM chunks, or None when a sum is off."""
    if seg[0x12] != 3:
        return None
    w = lambda o: struct.unpack(">I", seg[o:o + 4])[0]
    total, at, rec, skip, ram = 0, 0, 0x40, 0, {}
    while True:
        addr, n = w(rec), w(rec + 4)
        if skip:
            total += addr + n
        if n == 0:
            return (addr, ram) if (total + w(at + 8)) & 0xFFFFFFFF == 0 else None
        src = at + skip
        for i in range(src, src + n, 4):
            total += w(i)
        ram[addr] = seg[src:src + n]
        at, rec, skip = src + n, src + n, 8


def le_read(word_bytes):
    return struct.unpack("<I", word_bytes)[0]


class PackTests(unittest.TestCase):
    def test_load_map_rejoins_the_chunks(self):
        img, seg, text = fake_firmware(1, False)
        got, entry, text_len, base = dp.load_map(seg)
        self.assertEqual((got[0x40:], text_len, base), (img[0x40:], text, RAM_BASE))

    def test_packed_layer_carries_its_length_and_decodes(self):
        import lzma
        body = bytes(random.Random(8).choice(b"ab\0") for _ in range(3000))
        packed = dp.pack_layer(body)
        self.assertEqual((packed[:4], struct.unpack(">I", packed[4:8])[0]), (b"LZMA", len(body)))
        f = [{"id": lzma.FILTER_LZMA1, "lc": dp.LC, "lp": dp.LP, "pb": dp.PB, "dict_size": 1 << 16}]
        self.assertEqual(lzma.decompress(packed[8:], format=lzma.FORMAT_RAW, filters=f), body)

    def test_stream_round_trips_with_the_code_swapped_back(self):
        be, _, _ = fake_firmware(2, False)
        le, _, text = fake_firmware(3, True)
        import lzma
        f = [{"id": lzma.FILTER_LZMA1, "lc": dp.LC, "lp": dp.LP, "pb": dp.PB, "dict_size": 1 << 20}]
        raw = lzma.decompress(dp.dual_stream(be, le, text), format=lzma.FORMAT_RAW, filters=f)
        self.assertEqual(raw[:len(be)], be)
        self.assertEqual(dp.swap32(raw[len(be):len(be) + text]) + raw[len(be) + text:], le)

    def test_swapped_little_endian_code_shares_the_big_endian_stream(self):
        be, _, _ = fake_firmware(4, False)
        le = bytes(a for w in (be[i:i + 4][::-1] for i in range(0, 0x6000, 4)) for a in w) + be[0x6000:]
        self.assertLess(len(dp.dual_stream(be, le, 0x6000)), len(dp.lzma_raw(be)) + 600)

    def test_firmware_segment_is_accepted_by_posts_copy(self):
        chunk = dp.staging(b"\x11" * 64, b"\x22" * 64, b"\x33" * 300, 0x6000, 0x6000, 0x4000, RAM_BASE)
        seg = dp.firmware_segment(chunk)
        pack.check_segment("firmware", seg)
        entry, ram = model_load_map(seg)
        self.assertEqual(entry, dp.STAGE + dp.THUNK)
        self.assertEqual(ram[dp.STAGE][0x48:], chunk[0x48:])

    def test_thunk_branches_by_byte_order(self):
        t = dp.jump_pair(dp.STAGE + dp.BE_AT, dp.STAGE + dp.LE_AT, dp.STAGE + dp.THUNK)
        be0, le2 = struct.unpack(">I", t[:4])[0], le_read(t[8:12])
        self.assertEqual(be0 >> 16, 0x1000)
        self.assertEqual(dp.STAGE + dp.THUNK + 4 + 4 * struct.unpack(">h", t[2:4])[0], dp.STAGE + dp.BE_AT)
        self.assertEqual(le_read(t[:4]) & 0xFC00F83F, 0x00000010)       # read little-endian: mfhi $0 (rd $0, so harmless)
        self.assertEqual(dp.STAGE + dp.THUNK + 12 + 4 * struct.unpack("<h", t[8:10])[0], dp.STAGE + dp.LE_AT)
        self.assertEqual(le2 >> 16, 0x1000)

    def test_start_block_branches_both_orders_to_their_loader(self):
        sl = bytearray(0x4000)
        sl[0x48:0x50] = struct.pack(">II", 0x10000000 | ((0x400 - 0x4C) // 4), 0)
        out = dp.start_block(bytes(sl), dp.SHIFT)
        self.assertEqual(out[:8], struct.pack(">II", 0x10000010, 0))
        self.assertEqual(le_read(out[:4]), 0x10000010)                   # its own mirror image
        j_be = struct.unpack(">I", out[0x44:0x48])[0]
        self.assertEqual((j_be & 0x3FFFFFF) << 2 & 0xFFFFFFF, 0x1FC00400 & 0xFFFFFFF)
        w = le_read(out[0x44:0x48])                                      # a little-endian CPU: movn $30,$0,$1
        self.assertEqual((w >> 26, w & 0x3F, (w >> 11) & 31), (0, 0x0B, 30))
        j_le = le_read(out[0x4C:0x50])
        self.assertEqual((j_le >> 26, (j_le & 0x3FFFFFF) << 2), (2, (0x1FC00000 + dp.SHIFT) & 0xFFFFFFF))
        self.assertEqual(struct.unpack(">I", out[0x44:0x48])[0] >> 26, 2)

    def test_start_block_refuses_a_reset_entry_off_a_kilobyte(self):
        sl = bytearray(0x4000)
        sl[0x48:0x50] = struct.pack(">II", 0x10000000 | ((0x440 - 0x4C) // 4), 0)
        with self.assertRaises(SystemExit):
            dp.start_block(bytes(sl), dp.SHIFT)


class CheckTests(unittest.TestCase):
    def setUp(self):
        _, self.be_seg, _ = fake_firmware(5, False)
        _, self.le_seg, _ = fake_firmware(6, True)
        be, _, _, _ = dp.load_map(self.be_seg)
        le, _, text, base = dp.load_map(self.le_seg)
        self.layer = bytes(random.Random(7).choice(b"ab\0") for _ in range(3000))
        chunk = dp.staging(b"\x11" * 64, b"\x22" * 64, dp.dual_stream(be, le, text), len(be), len(le), text, base)
        segs = [pack.appended_segment(n, b"x" * 100) for n in ("sloader", "post1")]
        segs += [dp.firmware_segment(chunk), pack.appended_segment("env", b"y" * 60), pack.appended_segment("version", b"z" * 60),
                 pack.appended_segment("arcfw", dp.pack_layer(self.layer))]
        self.flash = pack.build_flash(segs)

    def verdicts(self, flash=None, le_seg=None):
        res = dp.check(flash or self.flash, self.be_seg, le_seg or self.le_seg, self.layer)
        return {what: ok for what, ok, _ in res}

    def test_an_image_made_from_the_builds_passes(self):
        self.assertTrue(all(self.verdicts().values()), self.verdicts())

    def test_a_half_that_differs_from_its_build_fails(self):
        _, other, _ = fake_firmware(9, True)
        self.assertEqual([k for k, ok in self.verdicts(le_seg=other).items() if not ok], ["little-endian half"])

    def test_an_image_over_the_part_fails(self):
        self.assertFalse(self.verdicts(self.flash + b"\xff")["size"])


class GapTests(unittest.TestCase):
    def test_silence_runs_from_the_steps_start_through_each_dot_to_its_end(self):
        import dualgaps as dg
        tb = lambda ic, va: '{"n":1,"ic":%d,"k":"tb","va":"%s"}' % (ic, va)
        w = lambda ic, v: '{"n":2,"ic":%d,"k":"io","pa":"0x1f390007","w":1,"d":"w","v":"%s"}' % (ic, v)
        lines = [w(5, "0x41"), tb(100, dg.STAGE_TWO), w(150, "0xc"), w(400, "0x2e"), w(1000, "0x2e"), tb(1300, dg.FIRMWARE), w(2000, "0x2e")]
        start, end, dots = dg.window_and_dots(lines)
        self.assertEqual((start, end, dots), (100, 1300, [400, 1000]))
        self.assertEqual(dg.longest(start, end, dots), 600)


def run_stage_two(binfile, little, chunk, entry_pc, expect_len):
    """Runs stage two from its thunk in Unicorn until the firmware entry and returns the RAM image it leaves."""
    from unicorn import Uc, UC_ARCH_MIPS, UC_MODE_MIPS64, UC_MODE_BIG_ENDIAN, UC_MODE_LITTLE_ENDIAN, UC_HOOK_MEM_WRITE
    from unicorn import mips_const as mc
    mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | (UC_MODE_LITTLE_ENDIAN if little else UC_MODE_BIG_ENDIAN))
    mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
    mu.mem_map(0x1000000, 0x400000)
    mu.mem_write(0x1000000 + 0x80000, chunk)
    mu.mem_map(0x1F390000, 0x1000)                      # MACE UART A: line status reads transmitter-empty
    mu.mem_write(0x1F390500, b"\x20" * 8)
    sent = bytearray()
    thr = 0x1F390000 if little else 0x1F390007
    mu.hook_add(UC_HOOK_MEM_WRITE, lambda uc, access, addr, size, value, ud: sent.append(value & 0xFF) if addr & 0x1FFFFFFF == thr else None)
    mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x20000000 | (1 << 26) | 0x80)
    mu.reg_write(mc.UC_MIPS_REG_4, 5)
    mu.reg_write(mc.UC_MIPS_REG_5, 0x7D83)
    mu.emu_start(0xFFFFFFFF81000000 + 0x80000 + dp.THUNK, 0xFFFFFFFF81000000, count=20_000_000)
    assert mu.reg_read(mc.UC_MIPS_REG_PC) == 0xFFFFFFFF81000000
    return bytes(mu.mem_read(0x1000000, expect_len)), mu.reg_read(mc.UC_MIPS_REG_4), mu.reg_read(mc.UC_MIPS_REG_5), bytes(sent)


@unittest.skipUnless(BE_BIN and LE_BIN, "O2UNPACK_BE and O2UNPACK_LE not set")
class UnpackerTests(unittest.TestCase):
    def stage(self):
        be, _, _ = fake_firmware(5, False, n=0x18000)
        le, _, text = fake_firmware(6, True, n=0x18000)
        stream = dp.dual_stream(be, le, text)
        chunk = dp.staging(Path(BE_BIN).read_bytes(), Path(LE_BIN).read_bytes(), stream, len(be), len(le), text, RAM_BASE)
        seg = dp.firmware_segment(chunk)
        self.stream_len = len(stream)
        return be, le, model_load_map(seg)[1][dp.STAGE]

    def test_big_endian_cpu_gets_the_big_endian_image(self):
        be, _, chunk = self.stage()
        ram, a0, a1, _ = run_stage_two(BE_BIN, False, chunk, dp.THUNK, len(be))
        self.assertEqual((ram, a0, a1), (be, 5, 0x7D83))

    def test_little_endian_cpu_gets_the_little_endian_image(self):
        _, le, chunk = self.stage()
        ram, a0, a1, _ = run_stage_two(LE_BIN, True, chunk, dp.THUNK, len(le))
        self.assertEqual((ram, a0, a1), (le, 5, 0x7D83))

    def test_one_dot_goes_to_the_console_for_every_64_kib_decoded(self):
        for little, binfile in ((False, BE_BIN), (True, LE_BIN)):
            be, le, chunk = self.stage()
            out = len(le if little else be) + (len(be) if little else 0)
            _, _, _, sent = run_stage_two(binfile, little, chunk, dp.THUNK, len(le if little else be))
            divisor, dots = sent[0], sent[1:]               # the divisor latch shares the transmit register's address
            self.assertEqual((divisor, set(dots)), (12, {ord(".")}))
            self.assertEqual(len(dots), (out - 1) // 0x10000)


if __name__ == "__main__":
    unittest.main()
