"""Run: python3 -m unittest test_ip27le (from this directory). A made-up little-endian image (no SGI bytes) laid in the flash for each reading."""
import struct
import unittest

import ip27le
import layerslot

LANES = ("pairs", "words", "bytes")


def le_image():
    """A 0xdddd0-byte image: a counter pattern, the record, the PROM's end and start words, a zeroed range for the layer."""
    img = bytearray(0xDDDD0)
    for i in range(0, len(img), 4):
        img[i:i + 4] = struct.pack("<I", (i * 2654435761 + 1) & 0xFFFFFFFF)
    img[0x60:0x68] = struct.pack(">II", 0x1234, 0x1211A785)
    img[0x68:0x70] = b"ip27conf"
    img[ip27le.WORDS_AT[0]:ip27le.WORDS_AT[1] + 8] = struct.pack("<QQ", 0x1A00000 + 0xDDE00, 0x1A00000)
    img[ip27le.RESERVE[0]:ip27le.RESERVE[1]] = bytes(ip27le.RESERVE[1] - ip27le.RESERVE[0])
    return bytes(img)


def cpu_word(flash, at, lane):
    """The word a little-endian CPU gets at flash offset `at`, from the reading `lane` (crates/nodeflash bootblock.rs, Lane::le_fetch)."""
    be = lambda o: struct.unpack_from(">I", flash, o)[0]
    return {"bytes": lambda: struct.unpack_from("<I", flash, at)[0], "words": lambda: be(at), "pairs": lambda: be(at ^ 4)}[lane]()


LAYER = bytes(range(251)) * 100


class Ip27Le(unittest.TestCase):
    def test_the_cpu_reads_the_image_back_in_every_reading(self):
        img = le_image()
        for lane in LANES:
            flash = ip27le.flash_image(img, LAYER, lane)
            for at in (0, 4, 0x38, 0x5B000, 0xA0000, 0xDDD00):
                self.assertEqual(cpu_word(flash, at, lane), struct.unpack_from("<I", img, at)[0], (lane, hex(at)))

    def test_the_record_the_slot_table_and_the_layer_are_stored_as_they_are(self):
        img = le_image()
        flash = ip27le.flash_image(img, LAYER, "pairs")
        self.assertEqual(flash[0x68:0x70], b"ip27conf")
        self.assertEqual(layerslot.read(flash, ip27le.SLOT_TABLE), layerslot.blob("ip27", LAYER))
        self.assertEqual(flash[ip27le.LAYER_AT + 0x200:ip27le.LAYER_AT + 0x200 + len(LAYER)], LAYER)

    def test_the_sum_covers_the_length_the_end_and_start_words_give_in_the_cpu_order(self):
        # the words are in the gp table, which a little-endian image stores for the CPU's ld; the flash's sum is checked over that length
        self.assertEqual(ip27le.sum_length(le_image()), 0xDDE00)

    def test_the_mode_word_is_little_endian_and_the_sum_is_zero(self):
        for lane in LANES:
            flash = ip27le.flash_image(le_image(), LAYER, lane)
            self.assertEqual(struct.unpack_from(">I", flash, 0x64)[0], 0x1211A785 & ~0x8000)
            self.assertEqual(sum(flash[:0xDDE00]) & 0xFF, 0)

    def test_check_accepts_what_image_wrote_and_names_what_is_wrong(self):
        img = le_image()
        for lane in LANES:
            flash = ip27le.flash_image(img, LAYER, lane)
            self.assertEqual(ip27le.check(flash, img, LAYER, lane), [])
        flash = bytearray(ip27le.flash_image(img, LAYER, "pairs"))
        flash[0x5000] ^= 1
        self.assertTrue(any("0x5007 is not the image" in e for e in ip27le.check(bytes(flash), img, LAYER)))
        flash = bytearray(ip27le.flash_image(img, LAYER, "pairs"))
        flash[0x66] |= 0x80
        self.assertTrue(any("big-endian" in e for e in ip27le.check(bytes(flash), img, LAYER)))
        self.assertTrue(any("slot table" in e for e in ip27le.check(ip27le.flash_image(img, LAYER[:-1], "pairs"), img, LAYER)))

    def test_the_origin_200_record_carries_its_machine_type_and_flash_cycles(self):
        img = le_image()
        for lane in LANES:
            flash = ip27le.flash_image(img, LAYER, lane, origin200=True)
            self.assertEqual([struct.unpack_from(">I", flash, o)[0] for o in (0x8C, 0x90, 0x9C)], [15, 1, 4])
            self.assertEqual(sum(flash[:0xDDE00]) & 0xFF, 0)
            self.assertEqual(ip27le.check(flash, img, LAYER, lane, origin200=True), [])
            self.assertTrue(any("machine type" in e for e in ip27le.check(ip27le.flash_image(img, LAYER, lane), img, LAYER, lane, origin200=True)))

    def test_without_the_option_the_record_keeps_the_images_words(self):
        img = bytearray(le_image())
        img[0x8C:0x90] = struct.pack(">I", 8)
        flash = ip27le.flash_image(bytes(img), LAYER)
        self.assertEqual([struct.unpack_from(">I", flash, o)[0] for o in (0x8C, 0x90, 0x9C)], [8, struct.unpack_from(">I", img, 0x90)[0], struct.unpack_from(">I", img, 0x9C)[0]])

    def test_code_in_the_layers_range_is_refused(self):
        img = bytearray(le_image())
        img[ip27le.LAYER_AT + 8] = 0x24
        with self.assertRaisesRegex(SystemExit, "reserved for the layer"):
            ip27le.flash_image(bytes(img), LAYER)

    def test_the_range_holds_the_onyx2s_layer(self):
        # the largest layer: devarc's ip27chain with the origin2000 and kona-display features, 2026-12-31
        img = le_image()
        flash = ip27le.flash_image(img, bytes(100_064))
        self.assertEqual(ip27le.check(flash, img, bytes(100_064)), [])

    def test_a_layer_too_big_for_its_range_is_refused(self):
        with self.assertRaisesRegex(SystemExit, "reserved range holds"):
            ip27le.flash_image(le_image(), bytes(ip27le.RESERVE[1] - ip27le.LAYER_AT))

    def test_fits_judges_a_layer_file_by_itself(self):
        import tempfile
        room = ip27le.RESERVE[1] - ip27le.LAYER_AT - ip27le.layerslot.SLOT_PAGE
        with tempfile.NamedTemporaryFile() as f:
            f.write(bytes(room))
            f.flush()
            self.assertEqual(ip27le.main(["fits", f.name]), 0)
            f.write(b"\0")
            f.flush()
            with self.assertRaisesRegex(SystemExit, "reserved range holds"):
                ip27le.main(["fits", f.name])


if __name__ == "__main__":
    unittest.main()
