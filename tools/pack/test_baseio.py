"""Tests for baseio.py. They need GNU gzip, which the toolchain image has."""
import random
import shutil
import struct
import sys
import unittest
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import baseio  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "ip27" / "baseio" / "tools"))
import mkfunc  # noqa: E402

SEG = baseio.SEG
LEN_WORD, START_WORD, HEADER_AT = 0xDD700, 0xDD708, 0x74E00


def elf(seed, size=40000):
    """A stand-in for the monitor: a one-segment big-endian ELF64 header and compressible words."""
    r = random.Random(seed)
    hdr = bytearray(0x140)
    hdr[:6] = b"\x7fELF\x02\x02"
    struct.pack_into(">QQ", hdr, 0x18, 0xC000000011C00140, 0x40)
    struct.pack_into(">HH", hdr, 0x36, 56, 1)
    struct.pack_into(">IIQQQQQQ", hdr, 0x40, 1, 7, 0, 0xC000000011C00000, 0xC000000011C00000, size, size * 4, 0x4000)
    body = b"".join(struct.pack(">I", 0x27BDFF00 + r.randrange(16) * 8) + bytes(r.randrange(4) for _ in range(12)) for _ in range(size // 16))
    return bytes(hdr) + body


def container(image, stock=b"\x1f\x8b\x08\x00\xd2\x55\xba\x3f\x00\x03" + b"\0" * 8):
    """A promgen container for `image`: the 4 KiB header with its one segment record, then the gzip stream."""
    stream = baseio.regzip(stock, image)
    hdr = bytearray(0x1000)
    hdr[0x40:0x48] = baseio.MAGIC
    struct.pack_into(">I", hdr, 0x7C, 1)
    hdr[SEG:SEG + 7] = b"io6prom"
    struct.pack_into(baseio.SEG_FIELDS, hdr, SEG + 0x10, 0x13, 0x1000, 0xC000000011C00140, 0xC000000011C00000, len(image), len(stream),
                     sum(image), sum(stream), 0x364B20)
    return bytes(hdr) + stream


def payload(image):
    """A CPU PROM stand-in: the container where SGI's is, address words so the byte sum rule applies."""
    box = container(image)
    out = bytearray(b"\x5a" * 0xE0000)
    out[HEADER_AT:HEADER_AT + len(box)] = box
    out[LEN_WORD:LEN_WORD + 16] = struct.pack(">QQ", 0x96000000_1FC00000 + 0xDDDD0, 0x96000000_1FC00000)
    n = 0xDDDD0
    out[n - 1] = 0
    out[n - 1] = -sum(out[:n]) & 0xFF
    return bytes(out), len(box) - 0x1000


@unittest.skipUnless(shutil.which("gzip"), "no gzip")
class Embed(unittest.TestCase):
    def test_the_same_image_gives_the_same_payload(self):
        image = elf(1)
        p, _ = payload(image)
        out, _ = baseio.embed(p, image)
        self.assertEqual(out, p)
        h = baseio.header_at(p)
        self.assertEqual((h, baseio.segment(p, h)[3]), (HEADER_AT, image))

    def test_a_changed_image_replaces_the_stream_and_the_headers_sums_and_keeps_the_byte_sum(self):
        image = bytearray(elf(2))
        p, room = payload(bytes(image))
        image[0x500:0x2000] = bytes(0x1B00)       # compresses better, which leaves room for the checksum byte
        out, report = baseio.embed(p, bytes(image))
        f, at, stream, body = baseio.segment(out, HEADER_AT)       # it checks the header's length and both sums
        self.assertEqual(body, bytes(image))
        self.assertEqual((f[baseio.BODY_SUM], f[baseio.STORED]), (sum(image), len(stream)))
        self.assertEqual(sum(out[:0xDDDD0]) & 0xFF, 0)
        self.assertIn("checksum byte", report)
        self.assertEqual(out[:HEADER_AT], p[:HEADER_AT])
        # what the shorter stream leaves is reported, aligned and short of the checksum byte
        lo, hi = (int(v, 16) for v in report.rsplit("free ", 1)[1].split("-"))
        fix = int(report.split("checksum byte at ")[1].split(",")[0], 16)
        end = HEADER_AT + 0x1000 + room
        self.assertEqual((lo, hi), (at + len(stream) + 15 & ~15, fix & ~3 if fix < end else end))
        self.assertEqual(out[lo:hi], bytes(hi - lo))

    def test_a_flash_summed_as_a_whole_still_sums_to_zero(self):
        image = bytearray(elf(10))
        p, _ = payload(bytes(image))
        p = bytearray(p)
        p[LEN_WORD:LEN_WORD + 16] = b"\x5a" * 16      # the IP35 keeps no address words and sums all of it
        p[-1] = 0
        p[-1] = -sum(p) & 0xFF
        image[0x500:0x2000] = bytes(0x1B00)
        out, report = baseio.embed(bytes(p), bytes(image))
        self.assertEqual(sum(out) & 0xFF, 0)
        self.assertIn("checksum byte", report)
        self.assertEqual(baseio.segment(out, HEADER_AT)[3], bytes(image))

    def test_a_stream_larger_than_sgis_is_refused(self):
        p, _ = payload(elf(3, 4000))
        with self.assertRaises(SystemExit):
            baseio.embed(p, bytes(random.Random(4).randrange(256) for _ in range(30000)) + elf(3, 4000))

    def test_when_gzip_6_is_too_long_a_smaller_valid_stream_is_used(self):
        image = elf(8, 60000)
        z = zlib.compressobj(9, zlib.DEFLATED, -15)
        best = b"\x1f\x8b\x08\x00\xd2\x55\xba\x3f\x00\x03" + z.compress(image) + z.flush() + struct.pack("<II", zlib.crc32(image), len(image))
        self.assertGreater(len(baseio.regzip(best, image)), len(best))
        stream, codec = baseio.smallest_stream(best, image)
        self.assertLessEqual(len(stream), len(best))
        self.assertNotEqual(codec, "gzip -6")
        self.assertEqual(zlib.decompress(stream, 31), image)

    def test_a_named_codec_is_used_whether_or_not_gzip_6_fits(self):
        image = elf(8, 60000)
        stock = b"\x1f\x8b\x08\x00\xd2\x55\xba\x3f\x00\x03" + bytes(len(image))
        stream, codec = baseio.smallest_stream(stock, image, "gzip7")
        self.assertEqual(codec, "gzip -7")
        self.assertEqual(stream[:10], stock[:10])
        self.assertEqual(zlib.decompress(stream, 31), image)

    def test_deflate_data_made_elsewhere_is_wrapped_in_sgis_header(self):
        image = bytearray(elf(11))
        p, _ = payload(bytes(image))
        image[0x500:0x2000] = bytes(0x1B00)
        z = zlib.compressobj(1, zlib.DEFLATED, -15)
        data = z.compress(bytes(image)) + z.flush()
        out, report = baseio.embed(p, bytes(image), deflated=data)
        _, _, stream, body = baseio.segment(out, HEADER_AT)
        self.assertEqual((body, stream[10:-8]), (bytes(image), data))
        self.assertIn("given", report)
        with self.assertRaisesRegex(SystemExit, "does not inflate"):
            baseio.embed(p, bytes(image), deflated=zlib.compress(b"other", wbits=-15))

    def test_a_padded_stream_keeps_sgis_stored_length_and_the_byte_sum(self):
        image = bytearray(elf(9))
        p, _ = payload(bytes(image))
        image[0x500:0x2000] = bytes(0x1B00)
        out, report = baseio.embed(p, bytes(image), "gzip7p")
        f, at, stream, body = baseio.segment(out, HEADER_AT)
        self.assertEqual((body, f[baseio.STORED]), (bytes(image), len(baseio.segment(p, HEADER_AT)[2])))
        self.assertEqual(sum(out[:0xDDDD0]) & 0xFF, 0)
        self.assertIn("padded", report)

    def test_elf_facts_read_the_one_segment(self):
        f = baseio.elf_facts(elf(5))
        self.assertEqual((f["load"], f["entry"], f["filesz"]), (0xC000000011C00000, 0xC000000011C00140, 40000))


@unittest.skipUnless(shutil.which("gzip"), "no gzip")
class Card(unittest.TestCase):
    def card(self, image):
        box = container(image, b"\x1f\x8b\x08\x00\x69\x56\xba\x3f\x00\x03" + b"\0" * 8)
        out = bytearray(box + bytes(-len(box) % 8))
        struct.pack_into(">Q", out, 0x50, len(out))       # the file's declared end
        return bytes(out)

    def test_a_card_image_is_rebuilt_byte_for_byte(self):
        img = self.card(elf(6))
        self.assertEqual(baseio.card_embed(img, elf(6)), img)

    def test_a_changed_image_gets_new_lengths_and_sums(self):
        image = bytearray(elf(7))
        img = self.card(bytes(image))
        image[0x600:0x2000] = bytes(0x1A00)       # a shorter stream, so a shorter file
        out = baseio.card_embed(img, bytes(image))
        self.assertLess(len(out), len(img))
        self.assertEqual(struct.unpack_from(">Q", out, 0x50)[0], len(out))
        f, at, stream, body = baseio.segment(out)
        self.assertEqual(body, bytes(image))
        self.assertEqual((f[baseio.LENGTH], f[baseio.BODY_SUM]), (len(image), sum(image)))
        self.assertLess(len(out) - at - len(stream), 8)
        self.assertEqual(zlib.decompress(stream, 31), bytes(image))


class Mkfunc(unittest.TestCase):
    def run_mkfunc(self, *extra):
        import contextlib
        import io
        import tempfile
        nop, jr_ra = 0, 0x03E00008
        base = 0x13000000
        ws = [3 << 26 | (base + 0x20) >> 2, nop, 0x1000FFFD, nop,       # 0x00: calls 0x20, then loops back to 0
              0x67BDFFF0, nop, jr_ra, nop,                              # 0x10: a callback only the table below names
              jr_ra, nop, 0, 0,                                         # 0x20
              0xC0000000, base + 0x10]                                  # 0x30: the table
        with tempfile.NamedTemporaryFile() as f:
            f.write(struct.pack(">%dI" % len(ws), *ws))
            f.flush()
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                mkfunc.main([f.name, "--code", "0:0x28", "--base", hex(base), *extra])
        return [line.split()[0] for line in out.getvalue().splitlines()[1:]]

    def test_a_branch_ended_callback_is_a_start_only_with_table_starts(self):
        self.assertNotIn("0x00010", self.run_mkfunc())
        self.assertIn("0x00010", self.run_mkfunc("--table-starts"))


if __name__ == "__main__":
    unittest.main()
