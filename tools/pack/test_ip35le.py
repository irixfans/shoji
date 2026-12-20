"""Run: python3 -m unittest test_ip35le (from this directory). A made-up little-endian image (no SGI bytes) laid in the code area."""
import struct
import unittest

import ip35le
import layerslot
import test_freelink


CREDIT_AT = 0x5DC2   # even, inside sector 0, away from the record page


def le_image():
    """A payload-sized image: a counter pattern, a big-endian record, and the fix-up byte set so the sum over the payload is zero."""
    img = bytearray(ip35le.PAYLOAD_END)
    for i in range(0, len(img), 4):
        img[i:i + 4] = struct.pack("<I", (i * 2654435761 + 1) & 0xFFFFFFFF)
    img[0x60:0x68] = struct.pack(">II", 0x1234, 0x549AA985)
    img[0x68:0x70] = b"ip27conf"
    img[CREDIT_AT:CREDIT_AT + 4] = bytes([0x80, 0, 0, 0])
    img[ip35le.PROM_BALANCE] = 0
    img[ip35le.PROM_BALANCE] = -sum(img) & 0xFF
    return bytes(img)


LAYER = bytes(range(251)) * 100


class Ip35Le(unittest.TestCase):
    def test_the_payload_is_stored_unchanged_beside_the_slot(self):
        img = le_image()
        flash = ip35le.flash_image(img, LAYER, CREDIT_AT)
        for at in (0, 4, 0x38, 0x100, 0x4980, 0x8BBB0, 0x1686A0):
            self.assertEqual(flash[at:at + 4], img[at:at + 4], hex(at))
        self.assertEqual(layerslot.read(flash, ip35le.SLOT_TABLE), layerslot.blob("ip35", LAYER))
        self.assertEqual(flash[ip35le.BLOB_AT + 0x200:ip35le.BLOB_AT + 0x200 + len(LAYER)], LAYER)

    def test_the_mode_word_is_little_endian_and_both_sums_are_zero(self):
        flash = ip35le.flash_image(le_image(), LAYER, CREDIT_AT)
        self.assertEqual(struct.unpack_from(">I", flash, 0x64)[0], 0x549AA985 & ~0x8000)
        self.assertEqual(sum(flash[:ip35le.PAYLOAD_END]) & 0xFF, 0)
        self.assertEqual(sum(flash) & 0xFF, 0)

    def test_a_layer_of_odd_length_still_gives_a_whole_number_of_units(self):
        for layer in (LAYER[:-1], LAYER):
            flash = ip35le.flash_image(le_image(), layer, CREDIT_AT)
            self.assertEqual(len(flash) % 2, 0)
            self.assertEqual(sum(flash) & 0xFF, 0)
            self.assertEqual(ip35le.check(flash, le_image(), layer, CREDIT_AT), [])

    def test_check_accepts_what_image_wrote_and_names_what_is_wrong(self):
        img = le_image()
        flash = ip35le.flash_image(img, LAYER, CREDIT_AT)
        self.assertEqual(ip35le.check(flash, img, LAYER, CREDIT_AT), [])
        bad = bytearray(flash)
        bad[0x5000] ^= 1
        self.assertTrue(any("0x5000 is not the image" in e for e in ip35le.check(bytes(bad), img, LAYER, CREDIT_AT)))
        bad = bytearray(flash)
        bad[0x66] |= 0x80
        self.assertTrue(any("big-endian" in e for e in ip35le.check(bytes(bad), img, LAYER, CREDIT_AT)))
        self.assertTrue(any("slot table" in e for e in ip35le.check(ip35le.flash_image(img, LAYER[::-1], CREDIT_AT), img, LAYER, CREDIT_AT)))
        bad = bytearray(flash)
        bad[ip35le.BLOB_AT + 0x300] ^= 1
        self.assertTrue(any("file's bytes" in e for e in ip35le.check(bytes(bad), img, LAYER, CREDIT_AT)))

    def test_an_image_that_does_not_sum_to_zero_is_refused(self):
        img = bytearray(le_image())
        img[0x1000] ^= 1
        with self.assertRaisesRegex(SystemExit, "sum to zero"):
            ip35le.flash_image(bytes(img), LAYER, CREDIT_AT)

    def test_an_image_that_is_not_the_payload_is_refused(self):
        with self.assertRaisesRegex(SystemExit, "the payload"):
            ip35le.flash_image(le_image()[:-8], LAYER, CREDIT_AT)

    def test_a_layer_too_big_for_the_staging_area_is_refused(self):
        with self.assertRaisesRegex(SystemExit, "staging area holds"):
            ip35le.flash_image(le_image(), bytes(0x3F001), CREDIT_AT)

    def test_the_credits_top_bit_is_clear_beside_the_mode_words_and_only_that(self):
        img = le_image()
        flash = ip35le.flash_image(img, LAYER, CREDIT_AT)
        self.assertEqual(flash[CREDIT_AT:CREDIT_AT + 4], bytes(4))
        self.assertEqual(img[CREDIT_AT:CREDIT_AT + 4], bytes([0x80, 0, 0, 0]))
        self.assertEqual(sum(flash[:ip35le.PAYLOAD_END]) & 0xFF, 0)
        self.assertEqual(ip35le.check(flash, img, LAYER, CREDIT_AT), [])
        armed = bytearray(flash)
        armed[CREDIT_AT] = 0x80
        self.assertTrue(any("credit word" in e for e in ip35le.check(bytes(armed), img, LAYER, CREDIT_AT)))

    def test_an_image_whose_credit_is_not_the_armed_word_is_refused(self):
        img = bytearray(le_image())
        img[CREDIT_AT] = 0
        img[ip35le.PROM_BALANCE] = (img[ip35le.PROM_BALANCE] + 0x80) & 0xFF
        with self.assertRaisesRegex(SystemExit, "not the armed word"):
            ip35le.flash_image(bytes(img), LAYER, CREDIT_AT)

    def elf_with_credit(self, at):
        return test_freelink.make_elf([(".text.fn_00000", test_freelink.M, bytes(8))], [(ip35le.CREDIT_SYMBOL, test_freelink.M + at)], little=True)

    def test_the_credit_is_found_by_its_symbol_and_must_be_even_in_sector_0_and_off_the_mode_word(self):
        self.assertEqual(ip35le.credit_offset(self.elf_with_credit(0x5DC2)), 0x5DC2)
        for at in (0x47C63, 0x5DC3, 0x10000, 0xFFFE, 0x62, 0x66):
            with self.subTest(at=hex(at)), self.assertRaisesRegex(SystemExit, "even offset of sector 0"):
                ip35le.credit_offset(self.elf_with_credit(at))
        with self.assertRaisesRegex(SystemExit, "no rb_os_type_credit"):
            ip35le.credit_offset(test_freelink.make_elf([(".text.fn_00000", test_freelink.M, bytes(8))], [], little=True))


if __name__ == "__main__":
    unittest.main()
