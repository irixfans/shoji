"""Run: python3 -m unittest test_pack (from this directory).

The round-trip tests need an unpacked stock 4.18 image: set SHOJI_PROM_JSON to
the `ip32prom.image.prom.json` that `promkit unpack` wrote. They skip without
it and say which image they need.
"""
import hashlib
import json
import os
import pathlib
import struct
import tempfile
import unittest

import pack

NEED = "11230c353cb14fcc50ede286df228e169e32fc9e5a2206276ae29c259fafb23c"
SEED = "8c1898c1a2288f513b620bd4160831b7b1c7c5318b4ffd76be4c51aa5de61165"
SEEDED = "b3072966726c4f0d40e532fa22fe49232b6d5b4b704d8068b25e818fc333bde6"


def segment(name: bytes, body: bytes) -> bytes:
    """A segment with good sums, `body` padded to a word multiple."""
    body += bytes(-len(body) % 4)
    seg = bytearray(0x40) + body + bytes(4)
    seg[8:12] = b"SHDR"
    seg[12:16] = struct.pack(">I", len(seg))
    seg[0x10] = len(name)
    seg[0x14:0x14 + len(name)] = name
    return pack.fix_sums(bytes(seg))


class Sums(unittest.TestCase):
    def test_fixed_segment_passes_both_sums(self):
        seg = segment(b"x", b"hello world!")
        pack.check_segment("x", seg)

    def test_damaged_body_is_refused(self):
        seg = bytearray(segment(b"x", b"hello world!"))
        seg[0x44] ^= 1
        with self.assertRaisesRegex(pack.PackError, "body sum"):
            pack.check_segment("x", bytes(seg))

    def test_damaged_header_is_refused(self):
        seg = bytearray(segment(b"x", b"hello world!"))
        seg[0x14] ^= 1
        with self.assertRaisesRegex(pack.PackError, "header sum"):
            pack.check_segment("x", bytes(seg))

    def test_length_field_must_match(self):
        seg = segment(b"x", b"hello world!")
        with self.assertRaisesRegex(pack.PackError, "header length"):
            pack.fix_sums(seg + bytes(4))


class Layout(unittest.TestCase):
    def test_segments_sit_on_0x200_boundaries(self):
        a, b = segment(b"a", bytes(0x1c0)), segment(b"b", bytes(8))
        self.assertEqual(pack.layout([a, b]), [0, 0x200 * -(-len(a) // 0x200)])

    def test_gaps_are_zero_and_the_rest_erased(self):
        a, b = segment(b"a", bytes(0x10)), segment(b"b", bytes(0x10))
        flash = pack.build_flash([a, b])
        self.assertEqual(len(flash), pack.FLASH_SIZE)
        self.assertEqual(flash[len(a):0x200], bytes(0x200 - len(a)))
        self.assertEqual(flash[0x200 + len(b):0x400], bytes(0x400 - 0x200 - len(b)))
        self.assertEqual(set(flash[0x400:]), {0xFF})


class Append(unittest.TestCase):
    def test_appended_segment_has_good_sums_the_name_and_the_body(self):
        seg = pack.appended_segment("arcfw", b"\x01\x02\x03\x04\x05")
        pack.check_segment("arcfw", seg)
        self.assertEqual(seg[0x10], 5)
        self.assertEqual(seg[0x14:0x19], b"arcfw")
        self.assertEqual(seg[0x40:0x45], b"\x01\x02\x03\x04\x05")
        self.assertEqual(len(seg), 0x40 + 8 + 4)


class Env(unittest.TestCase):
    HEADER = struct.pack(">8x4sIBBBx4x", b"SHDR", 0x3F0, 3, 4, 0) + b"env".ljust(0x20, b"\0") + b"v1.0".ljust(8, b"\0") + bytes(4)

    def test_seeded_variable_replaces_in_place_and_new_ones_append(self):
        seg = pack.env_segment(self.HEADER, ["a=1", "b=2"], {"b": "9", "c": "3"})
        pack.check_segment("env", seg)
        self.assertEqual(seg[0x40:0x40 + 12], b"a=1\0b=9\0c=3\0")

    def test_too_many_variables_are_refused(self):
        with self.assertRaisesRegex(pack.PackError, "room"):
            pack.env_segment(self.HEADER, [], {"k": "v" * 0x400})


class RoundTrip(unittest.TestCase):
    def setUp(self):
        path = os.environ.get("SHOJI_PROM_JSON")
        if not path:
            self.skipTest(f"needs SHOJI_PROM_JSON (promkit unpack of image {NEED})")
        self.prom = pathlib.Path(path)
        ident = json.loads(self.prom.read_text())["identity"]["sha256"]
        if ident != NEED:
            self.skipTest(f"needs image {NEED}, got {ident}")

    def pack(self, **kw):
        env_record = pathlib.Path(__file__).with_name("env-record.json")
        return pack.pack(self.prom, kw.get("replace", {}), set(), kw.get("env", {}), env_record)

    def test_stock_segments_reproduce_the_seed_image(self):
        self.assertEqual(hashlib.sha256(self.pack()).hexdigest(), SEED)

    def test_seeded_env_reproduces_the_console_d_variant(self):
        flash = self.pack(env={"console": "d", "AutoLoad": "No"})
        self.assertEqual(hashlib.sha256(flash).hexdigest(), SEEDED)

    def test_a_replaced_segment_is_summed_and_the_rest_unchanged(self):
        segs = dict(pack.load_segments(self.prom))
        with tempfile.TemporaryDirectory() as d:
            new = pathlib.Path(d) / "sloader.bin"
            raw = bytearray(segs["sloader"])
            raw[0x3C:0x40] = bytes(4)       # as a linker leaves it
            raw[-4:] = bytes(4)
            new.write_bytes(bytes(raw))
            flash = self.pack(replace={"sloader": new})
        self.assertEqual(flash[:0x4000], segs["sloader"])
        self.assertEqual(flash[0x4400:0x4400 + len(segs["post1"])], segs["post1"])


if __name__ == "__main__":
    unittest.main()
