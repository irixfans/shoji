"""Run: python3 -m unittest test_layerslot (from this directory)."""
import re
import unittest
from pathlib import Path

import layerslot

ROOT = Path(__file__).resolve().parents[2]
BOARD_BYTE = {"ip30": 30, "ip22": 22}


def rust_const(path, name):
    m = re.search(r"const %s: \w+ = ([0-9a-fx_]+);" % name, (ROOT / path).read_text(), re.I)
    return int(m[1].replace("_", ""), 0)


class Slot(unittest.TestCase):
    def test_the_table_is_the_one_the_proms_reader_is_tested_with(self):
        # ip27/prom/src/handover.rs and ip35/prom/src/handover.rs hold the same bytes as `golden`
        golden = bytes([0x4e, 0x54, 0x4c, 0x53, 1, 2, 0, 0xa7, 0, 5, 0xc0, 0, 0, 0, 3, 0, 0, 7, 0, 0, 0, 0, 0x12, 0x34])
        self.assertEqual(layerslot.table([(0x5c000, 0x300), (0x70000, 0x1234)]), golden)
        for port in ("ip27", "ip35", "ip30", "ip22"):
            src = (ROOT / port / "prom/src/handover.rs").read_text()
            self.assertIn("[0x4e, 0x54, 0x4c, 0x53, 1, 2, 0, 0xa7, 0, 5, 0xc0, 0, 0, 0, 3, 0, 0, 7, 0, 0, 0, 0, 0x12, 0x34]", src)

    def test_the_constants_are_the_proms_and_the_chain_loaders(self):
        for port in ("ip27", "ip35"):
            src = "%s/prom/src/handover.rs" % port
            self.assertEqual(rust_const(src, "SLOT_TABLE"), layerslot.TABLE[port], port)
        self.assertEqual(rust_const("crates/chainload/src/ip30.rs", "SLOT_TABLE"), layerslot.TABLE["ip30"])
        self.assertEqual(rust_const("ip30/prom/src/handover.rs", "SLOT_TABLE"), layerslot.TABLE["ip30"])
        self.assertEqual(rust_const("crates/chainload/src/ip30.rs", "BLOB_FLASH"), layerslot.BLOB_AT["ip30"])
        self.assertEqual(rust_const("crates/chainload/src/ip30.rs", "SLOT_PAGE"), layerslot.SLOT_PAGE)
        self.assertEqual(rust_const("crates/chainload/src/ip22.rs", "SLOT_TABLE"), layerslot.TABLE["ip22"])
        self.assertEqual(rust_const("ip22/prom/src/handover.rs", "SLOT_TABLE"), layerslot.TABLE["ip22"])
        self.assertEqual(rust_const("crates/chainload/src/ip22.rs", "BLOB_FLASH"), layerslot.BLOB_AT["ip22"])
        self.assertEqual(rust_const("crates/chainload/src/ip22.rs", "SLOT_PAGE"), layerslot.SLOT_PAGE)
        common = "ip27/prom/src/handover.rs"
        self.assertEqual(rust_const(common, "RECORD_PHYS"), layerslot.RECORD_PHYS)
        self.assertEqual(rust_const(common, "RECORD_MAX") + layerslot.RECORD_PHYS, layerslot.LAYER_PHYS)
        self.assertEqual(rust_const(common, "LAYER_MAX"), layerslot.LAYER_MAX)
        self.assertEqual(rust_const(common, "STACK"), layerslot.STACK)
        self.assertEqual(layerslot.ENTRY, 0xA000_0000 | layerslot.LAYER_PHYS)
        self.assertEqual(rust_const(common, "READ_MAX"), layerslot.SLOT_PAGE)
        self.assertEqual(rust_const(common, "SLOT_PIECES"), layerslot.MAX_PIECES)

    def test_a_region_is_a_table_and_after_it_the_blob_it_names(self):
        layer = bytes(range(256)) * 20
        out = layerslot.region("ip22", layer, 0x41300)
        self.assertEqual(out[0x100:], layerslot.blob("ip22", layer))
        self.assertEqual(layerslot.read(b"\xff" * 0x41300 + out, 0x41300), layerslot.blob("ip22", layer))

    def test_the_record_page_is_a_whole_record_the_proms_reader_accepts(self):
        layer = bytes(range(256)) * 20
        page = layerslot.record_page("ip35", layer)
        self.assertEqual(len(page), layerslot.SLOT_PAGE)
        self.assertEqual(page[:4], b"NTCL")
        self.assertEqual((page[4], page[5], page[6], page[7]), (1, 35, 0, 0))
        entry, stack, at, n, total = (int.from_bytes(page[8 + 4 * i:12 + 4 * i], "big") for i in range(5))
        self.assertEqual((entry, stack, at, n, total), (0xA041_1000, 0xA006_0000, 0x41_1000, len(layer), sum(layer)))
        # header, the environment's empty string, then the balance: the first 30 bytes sum to zero, the rest is padding
        self.assertEqual(sum(page[:30]) & 0xFF, 0)
        self.assertEqual(page[30:], bytes(layerslot.SLOT_PAGE - 30))

    def test_the_record_page_is_the_one_the_proms_test_reads(self):
        # the same bytes ip27/prom/src/handover.rs and ip35/prom/src/handover.rs read back with their header reader
        want = [0x4e, 0x54, 0x43, 0x4c, 0x01, 0x1b, 0x00, 0x00, 0xa0, 0x41, 0x10, 0x00, 0xa0, 0x06, 0x00, 0x00, 0x00, 0x41, 0x10, 0x00, 0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x1c, 0xe0, 0x00, 0x8f]
        page = layerslot.record_page("ip27", bytes((i * 7 + 3) & 0xFF for i in range(64)))
        self.assertEqual(list(page[:30]), want)
        for port in ("ip27", "ip35", "ip30", "ip22"):
            self.assertIn(", ".join("0x%02x" % b for b in want), (ROOT / port / "prom/src/handover.rs").read_text())

    def test_a_layer_the_staging_area_cannot_hold_is_refused(self):
        for n in (0, layerslot.LAYER_MAX + 1):
            with self.assertRaises(SystemExit):
                layerslot.record_page("ip27", bytes(n))

    def test_the_contents_come_back_through_the_table(self):
        layer = bytes((i * 7) & 0xFF for i in range(3000))
        data = layerslot.blob("ip27", layer)
        image = bytearray(b"\xff" * 0x4000)
        cuts = [(0x1000, 100), (0x2000, 600), (0x3000, len(data) - 700)]
        pos = 0
        for off, n in cuts:
            image[off:off + n] = data[pos:pos + n]
            pos += n
        t = layerslot.table(cuts)
        image[0x100:0x100 + len(t)] = t
        self.assertEqual(layerslot.read(bytes(image), 0x100), data)
        for i in range(len(t)):
            bad = bytearray(image)
            bad[0x100 + i] ^= 0x20
            self.assertIsNone(layerslot.read(bytes(bad), 0x100), i)
        self.assertIsNone(layerslot.read(b"\xff" * 0x200, 0x100))

    def test_a_table_holds_one_to_eight_pieces(self):
        layerslot.table([(0, 1)] * 8)
        for n in (0, 9):
            with self.assertRaises(SystemExit):
                layerslot.table([(0, 1)] * n)
        self.assertEqual(layerslot.TABLE_BYTES, 72)

    def test_the_ip35_blob_goes_after_the_payload_and_its_table_before_the_chain_loaders_slot(self):
        layer = bytes(1000)
        payload = bytes(layerslot.IP35_PAYLOAD_END)
        image = layerslot.attach_tail(payload, "ip35", layer, layerslot.IP35_BLOB_AT)
        self.assertEqual(image[:len(payload)], payload)
        self.assertEqual(layerslot.read(image, layerslot.TABLE["ip35"]), layerslot.blob("ip35", layer))
        self.assertLess(layerslot.TABLE["ip35"] + layerslot.TABLE_BYTES, 0x16_8800)
        self.assertEqual(len(image), layerslot.IP35_BLOB_AT + layerslot.SLOT_PAGE + len(layer))

    def test_the_octanes_and_the_indys_blob_goes_after_their_table_and_ends_clear_of_the_proms_variables(self):
        layer = bytes(range(251)) * 40
        for board, flash_bytes in (("ip30", 0x10_0000), ("ip22", 0x8_0000)):
            code = bytes(0x2000)
            image = layerslot.attach_tail(code, board, layer, layerslot.BLOB_AT[board])
            self.assertEqual(image[:len(code)], code)
            self.assertEqual(layerslot.read(image, layerslot.TABLE[board]), layerslot.blob(board, layer), board)
            self.assertEqual(len(image), layerslot.BLOB_AT[board] + layerslot.SLOT_PAGE + len(layer))
            self.assertEqual(image[layerslot.BLOB_AT[board] + 5], BOARD_BYTE[board], "the record page names the board")
            self.assertLessEqual(layerslot.BLOB_AT[board] + layerslot.SLOT_PAGE + layerslot.LAYER_MAX, layerslot.FLASH_END[board])
            self.assertLessEqual(layerslot.FLASH_END[board], flash_bytes)
            # the largest layer the staging area takes still fits
            layerslot.attach_tail(code, board, bytes(layerslot.LAYER_MAX), layerslot.BLOB_AT[board])

    def test_a_flash_end_below_the_blob_is_refused(self):
        # the Octane's last 64 KiB block holds the PROM's variables
        with self.assertRaises(SystemExit):
            layerslot.attach_tail(bytes(0x2000), "ip30", bytes(0x4_0000), 0xc_0000)
        with self.assertRaises(SystemExit):
            layerslot.attach_tail(bytes(0x2000), "ip22", bytes(1000), 0x8_0000 - 0x200)

    def test_a_blob_that_would_cover_the_table_or_leave_the_flash_is_refused(self):
        payload = bytes(layerslot.IP35_PAYLOAD_END)
        for at in (layerslot.TABLE["ip35"], layerslot.IP35_FLASH_END - 100):
            with self.assertRaises(SystemExit):
                layerslot.attach_tail(payload, "ip35", bytes(1000), at)
        with self.assertRaises(SystemExit):
            layerslot.attach_tail(bytes(layerslot.TABLE["ip35"] + 1), "ip35", bytes(10), layerslot.IP35_BLOB_AT)


if __name__ == "__main__":
    unittest.main()
