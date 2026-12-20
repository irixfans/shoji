"""Tests for ip27pack.py. The unpacker runs in Unicorn when IP27UNPACK_ELF names its build and the module is installed."""
import gzip
import os
import random
import struct
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ip27pack  # noqa: E402
import layerslot  # noqa: E402
from test_overlay import elf as make_elf  # noqa: E402

ELF = os.environ.get("IP27UNPACK_ELF")
# Physical flash and RAM, and the KSEG1 and KSEG0 addresses the PROM reaches them by.
FLASH_PA, RAM_PA = 0x1FC00000, 0x1000000
FLASH, RAM, STOP = 0xFFFFFFFFBFC00000, 0xFFFFFFFF81000000, 0xFFFFFFFFBFCFFFF0


def image(seed=7):
    """A stand-in for the hybrid: code-like repeats, noise, one gzip stream where SGI's image has it."""
    r = random.Random(seed)
    img = bytearray(0xE0000)
    for i in range(0, len(img), 64):
        kind = r.randrange(24)
        if kind == 0:
            img[i:i + 64] = bytes(r.randrange(256) for _ in range(64))
        elif kind < 6:
            img[i:i + 64] = struct.pack(">16I", *[0x27BDFF00 + r.randrange(8) * 8] * 16)
        elif kind < 10:
            img[i:i + 64] = (b"Copying PROM code to memory " * 3)[:64]
    stream = gzip.compress(bytes(r.randrange(256) for _ in range(40000)), mtime=0)
    img[0x75E00:0x75E00 + len(stream)] = stream
    img[0xDD700:0xDD710] = struct.pack(">QQ", 0x9600000001DDDDD0, 0x9600000001A00000)
    return bytes(img), 0x75E00 + len(stream)


PINNED = [(0x5E4D0, 0x5E558), (0x66000, 0x66800), (0xCC000, 0xCC040)]
PAYLOAD_LEN = 0xDDDD0       # the stock payload's length: a free-linked hybrid is no longer, since no code goes in the tail


def run_unpacker(packed, count=40_000_000):
    """Runs the packed image's copy routine in Unicorn and returns (RAM after, v0)."""
    from unicorn import Uc, UC_ARCH_MIPS, UC_MODE_MIPS64, UC_MODE_BIG_ENDIAN
    from unicorn import mips_const as mc
    mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | UC_MODE_BIG_ENDIAN)
    mu.ctl_set_cpu_model(mc.UC_CPU_MIPS64_VR5432)
    mu.mem_map(FLASH_PA, 0x100000)
    mu.mem_map(RAM_PA, 0x200000)
    mu.mem_write(FLASH_PA, packed)
    mu.mem_write(RAM_PA, b"\xa5" * 0x200000)
    mu.reg_write(mc.UC_MIPS_REG_CP0_STATUS, 0x20000000 | (1 << 26) | 0x80)
    for reg, val in ((mc.UC_MIPS_REG_4, FLASH), (mc.UC_MIPS_REG_5, RAM), (mc.UC_MIPS_REG_6, ip27pack.COPY_LEN),
                     (mc.UC_MIPS_REG_29, RAM + 0x1FFFF0), (mc.UC_MIPS_REG_31, STOP)):
        mu.reg_write(reg, val)
    mu.emu_start(FLASH + ip27pack.COPY_FN, STOP, count=count)
    assert mu.reg_read(mc.UC_MIPS_REG_PC) == STOP
    return bytes(mu.mem_read(RAM_PA, 0x200000)), mu.reg_read(mc.UC_MIPS_REG_2)


class PackTests(unittest.TestCase):
    def test_gzip_range(self):
        img, end = image()
        self.assertEqual(ip27pack.gzip_range(img), (0x75E00, end))

    def test_second_gzip_stream_is_refused(self):
        img, end = image()
        img = img[:end + 16] + b"\x1f\x8b\x08" + img[end + 19:]
        with self.assertRaises(SystemExit):
            ip27pack.gzip_range(img)

    def test_lzma_stream_round_trips(self):
        data = bytes(random.Random(1).randrange(4) for _ in range(5000))
        self.assertEqual(ip27pack.lzma_stream(data)[0], 0)

    @unittest.skipUnless(ELF, "IP27UNPACK_ELF not set")
    def test_unpacker_rebuilds_the_copy(self):
        img, _ = image()
        packed, idle, _ = ip27pack.pack(img, Path(ELF).read_bytes(), PINNED)
        self.assertGreater(idle, 0)
        for lo, hi in PINNED:
            self.assertEqual(packed[lo:hi], img[lo:hi])
        ram, v0 = run_unpacker(packed)
        self.assertEqual(v0, 0)
        self.assertEqual(ram[:ip27pack.COPY_LEN], img[:ip27pack.COPY_LEN])
        self.assertEqual(ram[ip27pack.COPY_LEN:0x1F0000], b"\xa5" * (0x1F0000 - ip27pack.COPY_LEN))

    @unittest.skipUnless(ELF, "IP27UNPACK_ELF not set")
    def test_a_flipped_stream_byte_breaks_the_copy(self):
        img, _ = image()
        packed, _, _ = ip27pack.pack(img, Path(ELF).read_bytes(), PINNED)
        packed = bytearray(packed)
        packed[0x5C800] ^= 0x10
        try:
            ram, _ = run_unpacker(bytes(packed))
        except Exception:   # the damaged stream may also send the decoder out of RAM
            return
        self.assertNotEqual(ram[:ip27pack.COPY_LEN], img[:ip27pack.COPY_LEN])

    def test_an_image_shorter_than_the_rounded_copy_is_refused(self):
        img, _ = image()
        with self.assertRaises(SystemExit):
            ip27pack.pack(img[:ip27pack.COPY_LEN - 64], b"")

    @unittest.skipUnless(ELF, "IP27UNPACK_ELF not set")
    def test_an_image_the_length_of_the_payload_is_padded_with_erased_flash(self):
        img, _ = image()
        img = img[:PAYLOAD_LEN]
        packed, _, _ = ip27pack.pack(img, Path(ELF).read_bytes(), PINNED)
        ram, v0 = run_unpacker(packed)
        self.assertEqual(v0, 0)
        self.assertEqual(ram[:ip27pack.COPY_LEN], img + b"\xff" * (ip27pack.COPY_LEN - PAYLOAD_LEN))


def fake_unpacker():
    """An ELF with one .text where the unpacker's code goes, enough for the packer's layout; nothing runs it."""
    return make_elf([(".text", 0xFFFFFFFFBFC00000 + ip27pack.CODE, bytes(0x400))])


def gz_image(seed=7, n=160_000):
    """`image` with the stream `gzip -6` makes of code-like bytes where SGI's has it: the unpacker can rebuild this one."""
    img, _ = image(seed)
    r = random.Random(seed)
    raw = bytearray()
    while len(raw) < n:
        if raw and r.randrange(3) == 0:
            at = r.randrange(len(raw))
            raw += raw[at:at + r.randrange(4, 400)]
        else:
            raw += struct.pack(">16I", *[0x27BDFF00 + r.randrange(40) * 8 for _ in range(16)])
    stream = b"\x1f\x8b\x08\x00\x01\x02\x03\x04\x00\x03" + ip27pack.gzip6(bytes(raw))[ip27pack.GZIP_HEADER:]
    img = bytearray(img)
    img[0x75E00:0xDD000] = bytes([0xFF]) * (0xDD000 - 0x75E00)
    img[0x75E00:0x75E00 + len(stream)] = stream
    return bytes(img), bytes(raw), 0x75E00 + len(stream)


def segments(packed):
    n, = struct.unpack_from(">I", packed, ip27pack.DESC + 4)
    return [struct.unpack_from(">5I", packed, ip27pack.DESC + 8 + 20 * k) for k in range(n)]


class RebuiltGzip(unittest.TestCase):
    """A gzip stream that `gzip -6` makes is stored as LZMA of what it inflates to, and the unpacker deflates it again."""

    def test_gzip_6_makes_the_stream_the_unpacker_will_rebuild(self):
        img, raw, end = gz_image()
        self.assertEqual(ip27pack.regenerable(img[0x75E00:end]), raw)

    def test_a_stream_gzip_6_does_not_make_is_stored_as_it_is(self):
        img, _ = image()
        packed, _, _ = ip27pack.pack(img, fake_unpacker(), PINNED)
        self.assertEqual([k for k, *_ in segments(packed)], [ip27pack.KIND_LZMA] * 2 + [ip27pack.KIND_RAW] * 4)

    def test_the_stream_is_left_out_and_its_flash_becomes_idle(self):
        img, raw, end = gz_image()
        packed, idle, _ = ip27pack.pack(img, fake_unpacker(), PINNED)
        segs = segments(packed)
        self.assertEqual(segs[0][:3], (ip27pack.KIND_GZIP, 0x75E00, len(raw)))
        self.assertEqual(segs[0][4], end - 0x75E00)
        self.assertEqual([k for k, *_ in segs[1:]], [ip27pack.KIND_LZMA] * 2 + [ip27pack.KIND_RAW] * 3)
        self.assertEqual(packed[0x75E00:0x75E0A], img[0x75E00:0x75E0A])
        # the stream's own bytes are not there: the LZMA of the monitor takes a fraction of its flash and the rest is idle
        self.assertGreater(idle, 0.4 * (end - 0x75E00))
        self.assertNotIn(img[0x75E40:0x75E80], packed)

    def test_the_code_over_pinned_flash_is_refused(self):
        img, _, _ = gz_image()
        with self.assertRaises(SystemExit):
            ip27pack.pack(img, make_elf([(".text", 0xFFFFFFFFBFC00000 + ip27pack.CODE, bytes(0x100)),
                                         (".deflate", 0xFFFFFFFFBFC00000 + 0x5F700, bytes(0x1000))]), [(0x60000, 0x60800)])

    def test_the_second_code_section_stays_out_of_the_streams_chunks(self):
        img, _, _ = gz_image()
        code = bytes([0xAA]) * 0x1000
        elf = make_elf([(".text", 0xFFFFFFFFBFC00000 + ip27pack.CODE, bytes(0x400)), (".deflate", 0xFFFFFFFFBFC00000 + 0x5F700, code)])
        packed, _, _ = ip27pack.pack(img, elf, PINNED)
        self.assertEqual(packed[0x5F700:0x60700], code)
        n, = struct.unpack_from(">I", packed, ip27pack.CHUNK_TABLE)
        for a, k in (struct.unpack_from(">II", packed, ip27pack.CHUNK_TABLE + 4 + 8 * i) for i in range(n)):
            self.assertTrue(a + k <= 0x5F700 or a >= 0x60700, hex(a))

    @unittest.skipUnless(ELF, "IP27UNPACK_ELF not set")
    def test_the_unpacker_rebuilds_the_stream_byte_for_byte(self):
        img, _, _ = gz_image()
        packed, _, _ = ip27pack.pack(img, Path(ELF).read_bytes(), PINNED)
        ram, v0 = run_unpacker(packed, count=1_000_000_000)
        self.assertEqual(v0, 0)
        self.assertEqual(ram[:ip27pack.COPY_LEN], img[:ip27pack.COPY_LEN])

    @unittest.skipUnless(ELF, "IP27UNPACK_ELF not set")
    def test_a_stream_of_the_wrong_length_fails_the_unpack(self):
        img, _, _ = gz_image()
        packed = bytearray(ip27pack.pack(img, Path(ELF).read_bytes(), PINNED)[0])
        struct.pack_into(">I", packed, ip27pack.DESC + 8 + 16, struct.unpack_from(">I", packed, ip27pack.DESC + 8 + 16)[0] + 1)
        _, v0 = run_unpacker(bytes(packed), count=1_000_000_000)
        self.assertEqual(v0, 0xFFFFFFFFFFFFFFFF)


class LayerSlot(unittest.TestCase):
    """The ARC layer's slot in the packed image: the table the PROM reads and the flash its pieces occupy."""

    def packed(self, layer, pinned=PINNED, img=None):
        return ip27pack.pack(img or image()[0], fake_unpacker(), pinned, layer)

    def test_the_layer_and_its_page_come_back_through_the_table_the_proms_reader_uses(self):
        layer = bytes(random.Random(5).randrange(256) for _ in range(72_932))
        packed, _, ranges = self.packed(layer)
        self.assertEqual(layerslot.read(packed, ip27pack.SLOT_TABLE), layerslot.blob("ip27", layer))
        self.assertIn((ip27pack.SLOT_TABLE, ip27pack.SLOT_TABLE + 8 + 8 * (len(ranges) - 4)), ranges)

    def test_the_pieces_touch_no_stream_chunk_pinned_flash_or_the_unpackers_own_bytes(self):
        layer = bytes(range(256)) * 200
        packed, idle, ranges = self.packed(layer)
        without, idle_without, _ = self.packed(None)
        self.assertEqual(idle_without - idle, len(layer) + layerslot.SLOT_PAGE)
        pieces = [r for r in ranges[3:] if r[0] != ip27pack.SLOT_TABLE]
        taken = pieces + [(ip27pack.DESC, ip27pack.CODE + 0x400)] + list(PINNED)
        for i, (a, b) in enumerate(taken):
            for c, d in taken[i + 1:]:
                self.assertTrue(b <= c or d <= a, (hex(a), hex(b), hex(c), hex(d)))
        n, = struct.unpack_from(">I", packed, ip27pack.CHUNK_TABLE)
        chunks = [struct.unpack_from(">II", packed, ip27pack.CHUNK_TABLE + 4 + 8 * k) for k in range(n)]
        for a, b in pieces:
            for off, length in chunks:
                self.assertTrue(b <= off or off + length <= a, (hex(a), hex(off)))
        # every other byte is what the layer-less packing wrote
        keep = bytearray(packed)
        for a, b in pieces + [(ip27pack.SLOT_TABLE, ip27pack.SLOT_TABLE + layerslot.TABLE_BYTES)]:
            keep[a:b] = without[a:b]
        self.assertEqual(bytes(keep), without)

    def test_without_a_layer_the_table_is_left_erased(self):
        packed, _, ranges = self.packed(None)
        self.assertEqual(packed[ip27pack.SLOT_TABLE:ip27pack.SLOT_TABLE + layerslot.TABLE_BYTES], b"\xff" * layerslot.TABLE_BYTES)
        self.assertEqual(len(ranges), 3)
        self.assertIsNone(layerslot.read(packed, ip27pack.SLOT_TABLE))

    def test_the_pieces_are_the_largest_idle_runs_and_at_most_eight(self):
        spans = [(0x1000 * i, 0x1000 * i + 100 * (i + 1)) for i in range(1, 12)]
        got = ip27pack.slot_pieces(spans, 3000)
        self.assertEqual(got, [(0x9000, 700), (0xA000, 1100), (0xB000, 1200)])
        with self.assertRaises(SystemExit):
            ip27pack.slot_pieces([(0x1000 * i, 0x1000 * i + 64) for i in range(9)], 64 * 9)
        with self.assertRaises(SystemExit):
            ip27pack.slot_pieces(spans, 100_000)

    def test_a_layer_the_idle_flash_cannot_hold_is_refused(self):
        with self.assertRaises(SystemExit):
            self.packed(bytes(layerslot.LAYER_MAX), pinned=[(0x5E000, 0xD0000)])

    def test_the_table_sits_in_the_gap_between_the_patch_and_the_unpackers_code(self):
        self.assertEqual((ip27pack.SLOT_TABLE, layerslot.TABLE_BYTES), (0x5B1B8, 72))
        self.assertEqual(ip27pack.PATCH + 0x78, ip27pack.SLOT_TABLE)
        self.assertEqual(ip27pack.SLOT_TABLE + layerslot.TABLE_BYTES, ip27pack.CODE)

    @unittest.skipUnless(ELF, "IP27UNPACK_ELF not set")
    def test_the_unpacker_still_rebuilds_the_copy_with_a_layer_in_the_idle_flash(self):
        img, _ = image()
        packed, _, _ = ip27pack.pack(img, Path(ELF).read_bytes(), PINNED, bytes(range(256)) * 280)
        ram, v0 = run_unpacker(packed)
        self.assertEqual(v0, 0)
        self.assertEqual(ram[:ip27pack.COPY_LEN], img[:ip27pack.COPY_LEN])


PAYLOAD, FREE_ELF = os.environ.get("IP27PROM_PAYLOAD"), os.environ.get("IP27PROM_FREE_ELF")


@unittest.skipUnless(ELF and PAYLOAD, "IP27UNPACK_ELF and IP27PROM_PAYLOAD not both set")
class StockPayload(unittest.TestCase):
    """SGI's own image: its monitor stream is the one `gzip -6` makes, so the unpacker rebuilds it."""

    def test_the_unpacker_rebuilds_sgis_monitor_stream(self):
        stock = Path(PAYLOAD).read_bytes()
        pinned = ip27pack.read_pinned(Path(__file__).resolve().parents[2] / "ip27" / "prom" / "pinned.txt")
        packed, idle, _ = ip27pack.pack(stock, Path(ELF).read_bytes(), pinned)
        self.assertEqual(segments(packed)[0][0], ip27pack.KIND_GZIP)
        # stored as it is, with this unpacker's code, 118,038 bytes stay idle; as LZMA of the monitor, 189,115
        self.assertEqual((idle, ip27pack.pack(stock, Path(ELF).read_bytes(), pinned, regenerate=False)[1]), (189_115, 118_038))
        ram, v0 = run_unpacker(packed, count=4_000_000_000)
        self.assertEqual(v0, 0)
        self.assertEqual(ram[:ip27pack.COPY_LEN], stock + b"\xff" * (ip27pack.COPY_LEN - len(stock)))


@unittest.skipUnless(ELF and PAYLOAD and FREE_ELF, "IP27UNPACK_ELF, IP27PROM_PAYLOAD and IP27PROM_FREE_ELF not all set")
class FreeLinkedHybrid(unittest.TestCase):
    """The packed image of the real free-linked hybrid unpacks to the hybrid's copy."""

    def test_the_unpacker_rebuilds_the_copy_of_the_hybrid(self):
        import freelink
        root = Path(__file__).resolve().parents[2] / "ip27" / "prom"
        hybrid, _ = freelink.build_image(freelink.World("ip27", root), Path(PAYLOAD).read_bytes(), Path(FREE_ELF).read_bytes())
        packed, idle, _ = ip27pack.pack(hybrid, Path(ELF).read_bytes(), ip27pack.read_pinned(root / "pinned.txt"))
        self.assertGreater(idle, 0)
        ram, v0 = run_unpacker(packed, count=4_000_000_000)
        self.assertEqual(v0, 0)
        want = hybrid + b"\xff" * (ip27pack.COPY_LEN - len(hybrid))
        self.assertEqual(ram[:ip27pack.COPY_LEN], want)

    def test_the_layer_fits_the_idle_flash_of_the_hybrid_and_the_copy_is_unchanged(self):
        import freelink
        root = Path(__file__).resolve().parents[2] / "ip27" / "prom"
        hybrid, _ = freelink.build_image(freelink.World("ip27", root), Path(PAYLOAD).read_bytes(), Path(FREE_ELF).read_bytes())
        layer = bytes(random.Random(9).randrange(256) for _ in range(72_932))
        packed, idle, ranges = ip27pack.pack(hybrid, Path(ELF).read_bytes(), ip27pack.read_pinned(root / "pinned.txt"), layer)
        self.assertGreater(idle, 0)
        self.assertEqual(layerslot.read(packed, ip27pack.SLOT_TABLE), layerslot.blob("ip27", layer))
        ram, v0 = run_unpacker(packed, count=4_000_000_000)
        self.assertEqual(v0, 0)
        self.assertEqual(ram[:ip27pack.COPY_LEN], hybrid + b"\xff" * (ip27pack.COPY_LEN - len(hybrid)))


if __name__ == "__main__":
    unittest.main()
