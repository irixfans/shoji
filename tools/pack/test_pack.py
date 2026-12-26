"""Run: python3 -m unittest test_pack (from this directory).

The round-trip tests need an unpacked stock 4.18 image: set SHOJI_PROM_JSON to
the `ip32prom.image.prom.json` that `promkit unpack` wrote. They skip without
it and say which image they need.
"""
import hashlib
import json
import os
import pathlib
import shutil
import struct
import tempfile
import unittest

import o2data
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


class Size(unittest.TestCase):
    def test_an_image_too_big_for_the_part_still_has_a_size(self):
        segs = [segment(b"a", bytes(0x100)), segment(b"b", bytes(0x80000))]
        self.assertEqual(pack.flash_used(segs), 0x80200 + 0x200)
        with self.assertRaisesRegex(pack.PackError, "flash is"):
            pack.build_flash(segs)


class Env(unittest.TestCase):
    HEADER = struct.pack(">8x4sIBBBx4x", b"SHDR", 0x3F0, 3, 4, 0) + b"env".ljust(0x20, b"\0") + b"v1.0".ljust(8, b"\0") + bytes(4)

    def test_seeded_variable_replaces_in_place_and_new_ones_append(self):
        seg = pack.env_segment(self.HEADER, ["a=1", "b=2"], {"b": "9", "c": "3"})
        pack.check_segment("env", seg)
        self.assertEqual(seg[0x40:0x40 + 12], b"a=1\0b=9\0c=3\0")

    def test_too_many_variables_are_refused(self):
        with self.assertRaisesRegex(pack.PackError, "room"):
            pack.env_segment(self.HEADER, [], {"k": "v" * 0x400})


LAYOUT = pathlib.Path(__file__).resolve().parents[2] / "ip32/prom/layout.json"


def built_segments(d, sizes=(0x4000, 0x4d44, 0x1000, 0x100)):
    """Linker-style sloader, post1, firmware and version files (zero sums) in directory d."""
    out = {}
    for name, size in zip(("sloader", "post1", "firmware", "version"), sizes):
        seg = bytearray(0x40) + bytes([len(name)]) * (size - 0x44) + bytes(4)
        seg[8:12], seg[12:16], seg[0x10], seg[0x14:0x14 + len(name)] = b"SHDR", struct.pack(">I", size), len(name), name.encode()
        out[name] = pathlib.Path(d) / name
        out[name].write_bytes(bytes(seg))
    return out


class OwnLayout(unittest.TestCase):
    """The committed layout and data put an image together with no SGI image."""

    def pack(self, replace, env=None):
        return pack.pack(LAYOUT, replace, set(), env or {}, pathlib.Path(__file__).with_name("env-record.json"))

    def test_the_five_segments_come_in_flash_order(self):
        self.assertEqual([n for n, _ in pack.load_segments(LAYOUT)], ["sloader", "env", "post1", "firmware", "version"])

    def test_a_built_segment_nobody_supplied_is_refused(self):
        with tempfile.TemporaryDirectory() as d:
            built = built_segments(d)
            del built["firmware"]
            with self.assertRaisesRegex(pack.PackError, "firmware.*--replace"):
                self.pack(built)

    def test_the_environment_is_the_committed_data(self):
        data = LAYOUT.parent / "data"
        with tempfile.TemporaryDirectory() as d:
            flash = self.pack(built_segments(d))
        self.assertEqual(flash[0x4000:0x4400], (data / "env-factory.bin").read_bytes())

    def test_seeded_environment_is_the_prom_layout_with_the_erased_tail(self):
        with tempfile.TemporaryDirectory() as d:
            flash = self.pack(built_segments(d), {"console": "d"})
        header, defaults = pack.load_env_record(pathlib.Path(__file__).with_name("env-record.json"))
        want = pack.env_segment(header, defaults, {"console": "d"})
        self.assertEqual(flash[0x4000:0x4000 + len(want)], want)
        self.assertEqual(set(flash[0x4000 + len(want):0x4400]), {pack.FILL})

    def test_a_segment_that_outgrows_its_slot_moves_the_next_and_is_refused(self):
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaisesRegex(pack.PackError, "env.*0x4000"):
                self.pack(built_segments(d, (0x4200, 0x4d44, 0x1000, 0x100)))

    def test_every_segment_of_the_image_has_good_sums(self):
        with tempfile.TemporaryDirectory() as d:
            flash = self.pack(built_segments(d), {"console": "d"})
        at = 0
        for name in ("sloader", "env", "post1", "firmware", "version"):
            n = pack.seg_length(flash[at:at + 0x40])
            pack.check_segment(name, flash[at:at + n])
            at = pack.align_up(at + n, pack.SEGMENT_ALIGN)


class O2Data(unittest.TestCase):
    def test_no_committed_data_carries_sgis_debug_sections(self):
        for f in o2data.DATA.iterdir():
            for mark in (b".mdebug", b".symtab", b"version.s"):
                self.assertNotIn(mark, f.read_bytes(), f.name)

    def test_the_committed_data_is_what_the_manifest_says(self):
        self.assertEqual(o2data.check(), [])

    def test_a_changed_byte_is_reported(self):
        with tempfile.TemporaryDirectory() as d:
            copy = pathlib.Path(d) / "data"
            shutil.copytree(o2data.DATA, copy)
            f = copy / "gfx-logo.bin"
            f.write_bytes(bytes([f.read_bytes()[0] ^ 1]) + f.read_bytes()[1:])
            self.assertEqual(o2data.check(copy), ["gfx-logo.bin: not the manifest's bytes"])

    def test_an_asset_range_without_a_file_is_reported(self):
        with tempfile.TemporaryDirectory() as d:
            ranges = pathlib.Path(d) / "x.txt"
            ranges.write_text("# a range the data lacks\nnew_art 0x81000000 0x81000010\n")
            self.assertIn("new_art: assets.d wants 16 bytes", o2data.check(assets_d=pathlib.Path(d)))

    def image(self):
        """A raw image of the 4.18 shape: container header, then the five segments on 0x200 boundaries."""
        segs = [segment(n.encode(), bytes(0x20)) for n in ("sloader", "env", "post1", "firmware")] + [segment(b"version", b"v" * 0x20)]
        return b"PROM" + bytes(0x100 - 4) + pack.build_flash(segs)[:0x1000], segs

    def test_a_raw_image_is_split_into_its_segments(self):
        raw, segs = self.image()
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "img"
            p.write_bytes(raw)
            ident, got = o2data.segments_of(p)
        self.assertEqual([n for n, _, _ in got], ["sloader", "env", "post1", "firmware", "version"])
        self.assertEqual([data for _, _, data in got], segs)
        self.assertEqual(got[1][1], 0x100 + 0x200)
        self.assertEqual(ident["sha256"], hashlib.sha256(raw).hexdigest())

    def test_a_different_image_is_refused(self):
        raw, _ = self.image()
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "img"
            p.write_bytes(raw)
            with self.assertRaisesRegex(SystemExit, "needs the 4.18 image"):
                o2data.extract(p, pathlib.Path(d))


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

    def test_the_layout_and_data_with_stock_loaders_and_firmware_give_the_same_images(self):
        segs = dict(pack.load_segments(self.prom))
        with tempfile.TemporaryDirectory() as d:
            replace = {}
            for n in ("sloader", "post1", "firmware"):
                replace[n] = pathlib.Path(d) / n
                replace[n].write_bytes(segs[n])
            for env, want in (({}, SEED), ({"console": "d", "AutoLoad": "No"}, SEEDED)):
                flash = pack.pack(LAYOUT, replace, set(), env, pathlib.Path(__file__).with_name("env-record.json"))
                self.assertEqual(hashlib.sha256(flash).hexdigest(), want)

    def test_the_committed_data_is_the_images_bytes(self):
        self.assertEqual(o2data.check(image=self.prom), [])


if __name__ == "__main__":
    unittest.main()
