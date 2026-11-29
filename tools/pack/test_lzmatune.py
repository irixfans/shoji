"""Tests for lzmatune.py on a small fake firmware pair. The 7z tests skip without p7zip; the cost test needs O2UNPACK_BE and O2UNPACK_LE."""
import os
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import dualpack as dp  # noqa: E402
import lzmatune as lt  # noqa: E402
from test_dualpack import fake_firmware  # noqa: E402

HAVE_7Z = any(shutil.which(x) for x in ("7z", "7za", "7zr"))


def pair():
    _, be_seg, text = fake_firmware(1, False)
    _, le_seg, _ = fake_firmware(1, True)
    d = Path(tempfile.mkdtemp())
    (d / "be").write_bytes(be_seg)
    (d / "le").write_bytes(le_seg)
    return d, lt.images(d / "be", d / "le")


class TuneTests(unittest.TestCase):
    def test_xz_stream_is_the_one_dualpack_makes(self):
        _, (be, le, _) = pair()
        self.assertEqual(lt.xz_raw(be + le, 1, 2, 2), dp.lzma_raw(be + le))

    @unittest.skipUnless(HAVE_7Z, "no 7z")
    def test_7z_stream_decodes_to_the_input_at_a_setting_liblzma_refuses(self):
        _, (be, le, _) = pair()
        data = be + le
        out = lt.sevenz_raw(data, 3, 2, 1)
        self.assertLess(len(out), len(data) // 2)
        with self.assertRaises(Exception):
            lt.xz_raw(data, 3, 2, 1)

    def test_every_order_round_trips_and_a_big_endian_cpu_stops_early_only_in_the_shipped_one(self):
        _, (be, le, text) = pair()
        img, lays = lt.layouts(be, le, text)
        for name, pieces in lays.items():
            self.assertEqual(lt.unlay(lt.lay(img, pieces), pieces, len(be)), (be, le), name)
        shipped = lays["big-endian, then little-endian (shipped)"]
        self.assertEqual(lt.be_prefix(shipped), len(be))
        others = [lt.be_prefix(p) for n, p in lays.items() if "shipped" not in n]
        self.assertTrue(all(x > len(be) for x in others))

    def test_a_truncated_stream_does_not_decode(self):
        _, (be, le, _) = pair()
        data = be + le
        out = lt.xz_raw(data, 1, 2, 2)
        self.assertFalse(lt.decodes(out[:-len(out) // 2], data, 1, 2, 2))

    def test_settings_cover_every_setting_liblzma_takes(self):
        _, (be, le, _) = pair()
        sizes = lt.settings((be + le)[:4096], "xz", 1)
        self.assertEqual(len(sizes), 75)
        self.assertIn(lt.CURRENT, sizes)

    @unittest.skipUnless(os.environ.get("O2UNPACK_BE") and os.environ.get("O2UNPACK_LE"), "no unpackers")
    def test_cost_counts_both_orders(self):
        d, _ = pair()
        bt, bp, ltot, lp = lt.cost(d / "be", d / "le", os.environ["O2UNPACK_BE"], os.environ["O2UNPACK_LE"])
        self.assertGreater(ltot, bt)
        self.assertGreater(bp, 10)


if __name__ == "__main__":
    unittest.main()
