#!/usr/bin/env python3
"""usage: python3 -I test_mkchip.py   Tests mkchip against synthetic images: no SGI bytes are involved."""
import contextlib
import hashlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import mkchip  # noqa: E402

BLAKE3 = next(iter(mkchip.PROMS))
HOOK = 0xBFC7FA00 - 0xBFC00000


def image():
    return bytes((i * 7 + (i >> 8)) & 0xFF for i in range(mkchip.IMAGE_BYTES))


def patch(pin=BLAKE3, words=None):
    words = words or {0x3F4: 0x08000000 | ((0xBFC7FA00 >> 2) & 0x3FFFFFF), HOOK: 0x27BDFFE0, HOOK + 4: 0x03E00008}
    return "# test\nprom-blake3 " + pin + "\n" + "".join(f"{o:x} {w:08x}\n" for o, w in words.items())


class Pinned(unittest.TestCase):
    def setUp(self):
        # the synthetic image stands in for the stock one
        self.img = image()
        name, _ = mkchip.PROMS[BLAKE3]
        mkchip.PROMS[BLAKE3] = (name, hashlib.sha256(self.img).hexdigest())
        self.addCleanup(mkchip.PROMS.__setitem__, BLAKE3, (name, _))

    def test_it_writes_the_patch_words_big_endian_and_changes_nothing_else(self):
        out = mkchip.apply(patch(), self.img)
        self.assertEqual(len(out), len(self.img))
        self.assertEqual(out[0x3F4:0x3F8], bytes([0x0B, 0xF1, 0xFE, 0x80]))
        self.assertEqual(out[HOOK:HOOK + 8], bytes([0x27, 0xBD, 0xFF, 0xE0, 0x03, 0xE0, 0x00, 0x08]))
        changed = [i for i in range(len(out)) if out[i] != self.img[i]]
        self.assertTrue(all(0x3F4 <= i < 0x3F8 or HOOK <= i < HOOK + 8 for i in changed))

    def test_a_wrong_size_or_hash_is_refused_and_a_swapped_dump_is_named(self):
        with self.assertRaisesRegex(mkchip.Refused, "bytes"):
            mkchip.apply(patch(), self.img[:-4])
        with self.assertRaisesRegex(mkchip.Refused, "not the"):
            mkchip.apply(patch(), b"\x01" + self.img[1:])
        for form, data in mkchip.swapped(self.img).items():
            with self.assertRaisesRegex(mkchip.Refused, form):
                mkchip.apply(patch(), data)

    def test_a_patch_that_changes_nothing_or_is_malformed_is_refused(self):
        stock = {0x3F4: int.from_bytes(self.img[0x3F4:0x3F8], "big")}
        with self.assertRaisesRegex(mkchip.Refused, "already"):
            mkchip.apply(patch(words=stock), self.img)
        with self.assertRaisesRegex(mkchip.Refused, "neither known"):
            mkchip.apply(patch(pin="00" * 32), self.img)
        with self.assertRaisesRegex(mkchip.Refused, "aligned"):
            mkchip.apply("prom-blake3 " + BLAKE3 + "\n3f5 08000000\n", self.img)
        with self.assertRaisesRegex(mkchip.Refused, "outside"):
            mkchip.apply(patch(words={mkchip.IMAGE_BYTES: 1}), self.img)

    def test_the_command_writes_the_file_and_reports_its_hash(self):
        with tempfile.TemporaryDirectory() as d:
            p, i, o = Path(d, "p.txt"), Path(d, "stock.bin"), Path(d, "chip.bin")
            p.write_text(patch())
            i.write_bytes(self.img)
            with contextlib.redirect_stdout(io.StringIO()) as out, contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(mkchip.main(["mkchip", str(p), str(i), str(o)]), 0)
                self.assertEqual(o.read_bytes(), mkchip.apply(patch(), self.img))
                self.assertEqual(mkchip.main(["mkchip", str(p), str(o), str(Path(d, "again.bin"))]), 1)
                self.assertFalse(Path(d, "again.bin").exists())
                self.assertEqual(mkchip.main(["mkchip"]), 2)
            self.assertIn(hashlib.sha256(o.read_bytes()).hexdigest(), out.getvalue())


class Table(unittest.TestCase):
    def test_both_proms_are_listed_with_full_hashes(self):
        self.assertEqual(len(mkchip.PROMS), 2)
        for blake3, (_, sha) in mkchip.PROMS.items():
            self.assertEqual((len(blake3), len(sha)), (64, 64))


if __name__ == "__main__":
    unittest.main()
