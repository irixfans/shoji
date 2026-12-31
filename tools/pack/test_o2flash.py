"""Tests for o2flash.py. A model of the stock first stage's serial loader (chips platforms/ip32/prom-sloader.md,
"Serial recovery loader") applies the hex file to a flash and shows what it leaves."""
import struct
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import o2flash  # noqa: E402
import pack  # noqa: E402

BASE = 0xBFC00000


def segment(name, length, fill):
    seg = bytearray(length)
    seg[8:12] = b"SHDR"
    seg[12:16] = struct.pack(">I", length)
    seg[16], seg[17] = len(name), 3
    seg[20:20 + len(name)] = name.encode()
    seg[0x40:-4] = bytes([fill]) * (length - 0x44)
    return pack.fix_sums(bytes(seg))


def flash(tail=0, fill=0x11):
    """A five-segment image at the stock offsets, `tail` bytes of extra data after the version segment."""
    img = bytearray([pack.FILL]) * pack.FLASH_SIZE
    for at, name, length in ((0, "sloader", 0x4000), (0x4000, "env", 0x400), (0x4400, "post1", 0x4D44),
                             (0x9200, "firmware", 0x5FFFC), (0x69200, "version", 0x388)):
        img[at:at + length] = segment(name, length, fill)
    if tail:
        img[0x69600:0x69600 + tail] = bytes([0x5A]) * tail
    return bytes(img)


class Refused(Exception):
    pass


def run_loader(text, flash_bytes):
    """What one pass of the loader leaves in the flash. Page switches and the unprogrammed last page as the page shows."""
    mem, buf = bytearray(flash_bytes), bytearray(b"\xaa" * PAGE)
    base, seg_base, lin = None, 0, 0

    def switch(a):
        nonlocal base
        if a < BASE + o2flash.SERIAL_FLOOR or a >= BASE + pack.FLASH_SIZE:
            raise Refused(hex(a))
        if base is not None:
            mem[base - BASE:base - BASE + PAGE] = buf
        base = (a + PAGE - 1) // PAGE * PAGE
        buf[:64] = mem[base - BASE:base - BASE + 64]

    try:
        for line in text.split():
            raw = bytes.fromhex(line[1:])
            assert sum(raw) & 0xFF == 0, "record checksum"
            n, addr, kind = raw[0], raw[1] << 8 | raw[2], raw[3]
            if kind == 4:
                lin = struct.unpack(">H", raw[4:6])[0] << 16
            elif kind == 0:
                assert n <= 81
                for i, b in enumerate(raw[4:4 + n]):
                    a = seg_base + lin + addr + i
                    if base is None or not 0 <= a - base < PAGE:
                        switch(a)
                    buf[a - base] = b
            elif kind == 1:
                switch(0)
    except Refused:
        pass
    return bytes(mem)


PAGE = o2flash.PAGE


class Check(unittest.TestCase):
    def verdicts(self, image, stock=None):
        return {w: v for w, v, _ in o2flash.check(image, stock)}

    def test_a_good_image_passes_and_names_the_unknown_route(self):
        v = self.verdicts(flash())
        self.assertEqual((v["size"], v["segment sums"], v["programmer"]), ("ok",) * 3)
        self.assertEqual(v["SGI's own tool"], "unknown")

    def test_a_wrong_size_or_a_bad_sum_fails(self):
        self.assertEqual(self.verdicts(flash()[:0x70000])["size"], "FAIL")
        img = bytearray(flash())
        img[0x9300] ^= 1
        self.assertEqual(self.verdicts(bytes(img))["segment sums"], "FAIL")

    def test_a_missing_segment_fails(self):
        img = bytearray(flash())
        img[0x4000:0x4400] = bytes([pack.FILL]) * 0x400
        self.assertEqual(self.verdicts(bytes(img))["segment sums"], "FAIL")

    def test_the_serial_loader_needs_a_stock_first_stage(self):
        self.assertEqual(self.verdicts(flash())["serial loader"], "refused")
        ours = bytearray(flash())
        ours[0:4] = b"\x10\x00\x00\x40"
        self.assertEqual(self.verdicts(bytes(ours), flash())["serial loader"], "refused")
        stock = flash()[:0x4000] + flash(fill=0x22)[0x4000:]
        self.assertEqual(self.verdicts(flash(), stock)["serial loader"], "ok")

    def test_the_stock_file_is_read_with_or_without_its_header(self):
        raw = flash()[:0x69600]
        boxed = b"PROM" + bytes(8) + struct.pack(">I", len(raw)) + bytes(0xF0) + raw
        self.assertEqual(o2flash.stock_flash(boxed), o2flash.stock_flash(raw))
        self.assertEqual(len(o2flash.stock_flash(raw)), pack.FLASH_SIZE)
        with self.assertRaises(SystemExit):
            o2flash.stock_flash(boxed + b"\0")


class Env(unittest.TestCase):
    def test_seeds_the_defaults_into_the_env_slot_and_nothing_else(self):
        image = flash()
        got = o2flash.with_env(image, {"console": "d", "AutoLoad": "No"})
        self.assertEqual(o2flash.env_variables(got)[:2], ["AutoLoad=No", "console=d"])
        pack.check_segment("env", got[0x4000:0x4000 + pack.ENV_LENGTH])
        self.assertEqual(got[0x4000 + pack.ENV_LENGTH:0x4400], bytes([pack.FILL]) * (0x400 - pack.ENV_LENGTH))
        self.assertEqual((got[:0x4000], got[0x4400:]), (image[:0x4000], image[0x4400:]))

    def test_refuses_an_image_without_an_env_segment(self):
        img = bytearray(flash())
        img[0x4000:0x4400] = bytes([pack.FILL]) * 0x400
        with self.assertRaisesRegex(SystemExit, "no env segment"):
            o2flash.with_env(bytes(img), {})


class Hex(unittest.TestCase):
    def installed(self, image, stock):
        return run_loader(o2flash.intel_hex(image, stock), stock)

    def test_the_loader_leaves_the_image_from_0x4000_and_the_first_stage_alone(self):
        stock = flash(fill=0x22)
        image = flash(tail=0x1234)
        image = stock[:0x4000] + image[0x4000:]
        got = self.installed(image, stock)
        self.assertEqual(got[:0x4000], stock[:0x4000])
        self.assertEqual(got[0x4000:], image[0x4000:])

    def test_the_last_page_needs_the_record_after_it(self):
        stock = flash(fill=0x22)
        image = stock[:0x4000] + flash()[0x4000:]
        text = o2flash.intel_hex(image, stock)
        records = [l for l in text.split() if l[7:9] == "00"]
        dummy = records[-1]
        self.assertEqual(dummy[1:3], "01")
        short = "\n".join(l for l in text.split() if l != dummy) + "\n"
        self.assertNotEqual(run_loader(short, stock)[0x4000:], image[0x4000:])
        self.assertEqual(run_loader(text, stock)[0x4000:], image[0x4000:])

    def test_stock_bytes_past_the_image_are_overwritten(self):
        stock = flash(tail=0x3000)
        image = stock[:0x4000] + flash()[0x4000:]
        got = self.installed(image, stock)
        self.assertEqual(got[0x69600:0x6C700], bytes([pack.FILL]) * (0x6C700 - 0x69600))

    def test_records_stay_within_the_loaders_frame_and_pages(self):
        stock = flash()
        for line in o2flash.intel_hex(stock, stock).split():
            raw = bytes.fromhex(line[1:])
            self.assertLessEqual(raw[0], 81)
            self.assertEqual(sum(raw) & 0xFF, 0)

    def test_an_image_that_fills_the_last_page_has_no_serial_file(self):
        stock = flash()
        image = bytearray(stock)
        image[-1] = 0
        with self.assertRaises(SystemExit):
            o2flash.intel_hex(bytes(image), stock)

    def test_a_different_first_stage_has_no_serial_file(self):
        with self.assertRaises(SystemExit):
            o2flash.intel_hex(flash(), flash(fill=0x22))


if __name__ == "__main__":
    unittest.main()
