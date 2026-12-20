"""Tests for ip27dual.py. The big-endian unpacker runs in Unicorn when IP27UNPACK_ELF names its build and the module is installed."""
import os
import random
import struct
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ip27dual  # noqa: E402
import ip27pack  # noqa: E402
import startblock  # noqa: E402
from test_ip27pack import PAYLOAD_LEN, PINNED, fake_unpacker, gz_image, image, run_unpacker  # noqa: E402

ELF = os.environ.get("IP27UNPACK_ELF")


def halves(seed=7, gz=False):
    """(big-endian hybrid, little-endian image, swap spans, monitor, g0, g1): the hybrid is the unpacker test's, with SGI's reset
    vector; the little-endian image is the same bytes with each code block in the other order and some words changed."""
    img, end = (gz_image(seed)[0], None) if gz else image(seed)
    be = bytearray(img[:PAYLOAD_LEN])
    be[:16] = struct.pack(">4I", startblock.j(startblock.KSEG1_FLASH + 0x800), 0, startblock.j(startblock.KSEG1_FLASH + 0x900), 0)
    struct.pack_into(">I", be, 0x64, 0x8000)     # the record's mode word: big-endian
    be[0x97] = 0
    be[0x97] = -sum(be[:PAYLOAD_LEN]) & 0xFF      # the PROM's byte sum over the image comes to zero
    g0, g1 = ip27pack.gzip_range(bytes(be))
    code = [(i, i + 64) for i in range(0x5C000, 0xDC000, 64) if be[i:i + 4] == struct.pack(">I", 0x27BDFF00 + (be[i + 3] & 0xF8)) and not g0 <= i < g1]
    le = bytearray(be)
    r = random.Random(seed)
    for lo, hi in code:
        le[lo:hi] = ip27dual.swap32(bytes(be[lo:hi]))
        k = lo + 4 * r.randrange(16)
        le[k:k + 4] = struct.pack("<I", r.randrange(1 << 32))
    le[0x97] = 0
    le[0x97] = -sum(le[:PAYLOAD_LEN]) & 0xFF
    le += bytes([0xFF]) * (ip27pack.COPY_LEN - len(le))
    spans = []
    for lo, hi in code:
        if spans and spans[-1][1] == lo:
            spans[-1] = (spans[-1][0], hi)
        else:
            spans.append((lo, hi))
    monitor = bytes(random.Random(9).randrange(256) for _ in range(3000)) * 4
    return bytes(be), bytes(le), spans, monitor, g0, g1


START = bytes(range(64))


class Dual(unittest.TestCase):
    gz = False      # whether the big-endian half's gzip stream is one the unpacker rebuilds

    def setUp(self):
        self.be, self.le, self.spans, self.monitor, self.g0, self.g1 = halves(gz=self.gz)
        self.flash, self.idle, self.free = ip27dual.pack_dual(self.be, fake_unpacker(), PINNED, self.le, self.spans, self.monitor, START)

    def test_both_halves_come_back_from_the_flash_alone(self):
        res = ip27dual.check(self.flash, self.be, self.le, self.spans, self.monitor, START)
        self.assertEqual([(w, ok) for w, ok, _ in res], [(w, True) for w, _, _ in res])

    def test_the_flash_names_what_a_little_endian_unpacker_needs(self):
        be, le, monitor, entry, (g0, g1) = ip27dual.unpack_halves(self.flash)
        self.assertEqual((g0, g1, entry), (self.g0, self.g1, startblock.PORTS["ip27"]["start_at"]))
        self.assertEqual(monitor, self.monitor)
        self.assertEqual(self.flash[entry:entry + len(START)], START)

    def test_the_big_endian_half_is_the_hybrid_with_the_start_block(self):
        be, *_ = ip27dual.unpack_halves(self.flash)
        want, _ = startblock.apply("ip27", self.be + bytes([0xFF]) * (ip27pack.COPY_LEN - len(self.be)), START)
        self.assertEqual(be, want[:ip27pack.COPY_LEN])
        self.assertEqual(sum(be[:0xDDDD0]) % 256, sum(self.be) % 256)

    def test_pinned_flash_stays(self):
        for lo, hi in PINNED:
            self.assertEqual(self.flash[lo:hi], self.be[lo:hi])

    def test_swapping_the_code_words_makes_the_second_half_cheaper(self):
        # the swapped little-endian code is the big-endian code again, so it follows it in the stream at a fraction of its cost
        unswapped = ip27dual.pack_dual(self.be, fake_unpacker(), PINNED, self.le, [], self.monitor, START)[1]
        self.assertGreater(self.idle, unswapped)

    def test_the_check_notices_a_changed_little_endian_word(self):
        le = bytearray(self.le)
        le[0x70000] ^= 1
        res = dict((w, ok) for w, ok, _ in ip27dual.check(self.flash, self.be, bytes(le), self.spans, self.monitor, START))
        self.assertFalse(res["little-endian half"])
        self.assertTrue(res["big-endian half"])

    def test_no_monitor_is_refused(self):
        with self.assertRaises(SystemExit):
            ip27dual.pack_dual(self.be, fake_unpacker(), PINNED, self.le, self.spans, b"", START)

    def test_a_span_over_the_gzip_range_is_refused(self):
        with self.assertRaises(SystemExit):
            ip27dual.pack_dual(self.be, fake_unpacker(), PINNED, self.le, self.spans + [(self.g0, self.g0 + 64)], self.monitor, START)

    def test_a_short_little_endian_image_is_refused(self):
        with self.assertRaises(SystemExit):
            ip27dual.pack_dual(self.be, fake_unpacker(), PINNED, self.le[:-4], self.spans, self.monitor, START)

    def test_start_code_that_does_not_fit_the_code_area_is_refused(self):
        with self.assertRaises(SystemExit):
            ip27dual.pack_dual(self.be, fake_unpacker(), PINNED, self.le, self.spans, self.monitor, bytes(0x2200))

    def test_a_corrupted_tail_fails_the_check(self):
        flash = bytearray(self.flash)
        lo, hi = ip27dual.chunk_ranges(flash)[-1]
        flash[hi - 40] ^= 0x55
        try:
            res = ip27dual.check(bytes(flash), self.be, self.le, self.spans, self.monitor, START)
        except SystemExit:
            return      # the stream no longer decodes: refused
        self.assertFalse(all(ok for _, ok, _ in res))

    @unittest.skipUnless(ELF, "IP27UNPACK_ELF not set")
    def test_the_big_endian_unpacker_ignores_the_tails(self):
        flash, _, _ = ip27dual.pack_dual(self.be, Path(ELF).read_bytes(), PINNED, self.le, self.spans, self.monitor, START)
        ram, v0 = run_unpacker(flash, count=1_000_000_000)
        self.assertEqual(v0, 0)
        want, _ = startblock.apply("ip27", self.be + bytes([0xFF]) * (ip27pack.COPY_LEN - len(self.be)), START)
        self.assertEqual(ram[:ip27pack.COPY_LEN], want[:ip27pack.COPY_LEN])


    def flash_with(self, at, value):
        flash = bytearray(self.flash)
        flash[at] = value
        return ip27dual.check(bytes(flash), self.be, self.le, self.spans, self.monitor, START)

    def failing(self, res):
        return [w for w, ok, _ in res if not ok]

    def test_sector_0_holds_the_record_with_a_big_endian_mode_word(self):
        self.assertEqual(self.failing(ip27dual.check(self.flash, self.be, self.le, self.spans, self.monitor, START)), [])
        # the mode word's big-endian bit cleared, as a little-endian-only image has it
        self.assertIn("sector 0 record", self.failing(self.flash_with(0x66, self.flash[0x66] & ~0x80)))

    def test_a_changed_record_byte_is_noticed(self):
        self.assertIn("sector 0 record", self.failing(self.flash_with(0x70, self.flash[0x70] ^ 1)))

    def test_a_big_endian_half_whose_bytes_do_not_sum_to_zero_is_noticed(self):
        be = bytearray(self.be)
        be[0x97] ^= 1
        flash, _, _ = ip27dual.pack_dual(bytes(be), fake_unpacker(), PINNED, self.le, self.spans, self.monitor, START)
        self.assertEqual(self.failing(ip27dual.check(flash, bytes(be), self.le, self.spans, self.monitor, START)), ["big-endian byte sum"])

    def test_a_little_endian_half_whose_bytes_do_not_sum_to_zero_is_noticed(self):
        le = bytearray(self.le)
        le[0x97] ^= 1
        flash, _, _ = ip27dual.pack_dual(self.be, fake_unpacker(), PINNED, bytes(le), self.spans, self.monitor, START)
        self.assertEqual(self.failing(ip27dual.check(flash, self.be, bytes(le), self.spans, self.monitor, START)), ["little-endian byte sum"])


class DualWithRebuiltGzip(Dual):
    """The same halves with a monitor stream that `gzip -6` makes: the big-endian half stores it as LZMA."""
    gz = True

    def test_the_stream_is_rebuilt_not_stored(self):
        first, = struct.unpack_from(">I", self.flash, ip27pack.DESC + 8)
        self.assertEqual(first, ip27pack.KIND_GZIP)
        self.assertEqual(self.failing(ip27dual.check(self.flash, self.be, self.le, self.spans, self.monitor, START)), [])

    def test_the_idle_flash_is_larger_than_with_the_stream_stored(self):
        _, idle_stored, _ = ip27dual.pack_dual(self.be, fake_unpacker(), PINNED, self.le, self.spans, self.monitor, START, regenerate=False)
        self.assertGreater(self.idle, idle_stored)


if __name__ == "__main__":
    unittest.main()
