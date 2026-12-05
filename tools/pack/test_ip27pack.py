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


PINNED = [(0x5E000, 0x5E100), (0x60000, 0x60800), (0xCC000, 0xCC040)]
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
        ram, _ = run_unpacker(bytes(packed))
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


PAYLOAD, FREE_ELF = os.environ.get("IP27PROM_PAYLOAD"), os.environ.get("IP27PROM_FREE_ELF")


@unittest.skipUnless(ELF and PAYLOAD and FREE_ELF, "IP27UNPACK_ELF, IP27PROM_PAYLOAD and IP27PROM_FREE_ELF not all set")
class FreeLinkedHybrid(unittest.TestCase):
    """The packed image of the real free-linked hybrid unpacks to the hybrid's copy."""

    def test_the_unpacker_rebuilds_the_copy_of_the_hybrid(self):
        import freelink
        root = Path(__file__).resolve().parents[2] / "ip27" / "prom"
        hybrid, _ = freelink.build_image(freelink.World("ip27", root), Path(PAYLOAD).read_bytes(), Path(FREE_ELF).read_bytes())
        packed, idle, _ = ip27pack.pack(hybrid, Path(ELF).read_bytes(), ip27pack.read_pinned(root / "pinned.txt"))
        self.assertGreater(idle, 0)
        ram, v0 = run_unpacker(packed, count=400_000_000)
        self.assertEqual(v0, 0)
        want = hybrid + b"\xff" * (ip27pack.COPY_LEN - len(hybrid))
        self.assertEqual(ram[:ip27pack.COPY_LEN], want)


if __name__ == "__main__":
    unittest.main()
