"""Run: python3 -m unittest test_mkflash (from this directory)."""
import hashlib
import os
import re
import struct
import unittest

import mkflash
import layerslot

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..")


def rust_const(path, name):
    with open(os.path.join(ROOT, path)) as f:
        m = re.search(rf"pub const {name}: u32 = ([0-9a-fx_]+)", f.read())
    return int(m[1].replace("_", ""), 0)


def elf(*segs):
    """A little-endian ELF32 with one PT_LOAD per (vaddr, data)."""
    hdr = bytearray(52)
    hdr[:6] = b"\x7fELF\x01\x01"
    struct.pack_into("<I", hdr, 0x1c, 52)
    struct.pack_into("<HH", hdr, 0x2a, 32, len(segs))
    body = bytearray()
    phdrs = bytearray()
    off = 52 + 32 * len(segs)
    for vaddr, data in segs:
        phdrs += struct.pack("<8I", 1, off + len(body), vaddr, vaddr, len(data), len(data), 5, 4)
        body += data
    return bytes(hdr + phdrs + body)


def read_record(page):
    """What the PROM's read_header and chainload's reader accept: magic, version, a zero byte sum over the used part."""
    assert page[:4] == b"NTCL" and page[4] == 1
    end = 28 + 16 * page[6] + 12 * page[7] + 2
    assert sum(page[:end]) & 0xff == 0
    return struct.unpack(">5I", page[8:28])


class MkFlash(unittest.TestCase):
    def test_the_elf_headers_the_linker_puts_in_a_page_of_their_own_are_not_flash_content(self):
        # lld does this for code that is not 64 KiB aligned, as the Indigo2's half of the one-image flash is (linked at 0x41000)
        e = bytearray(elf((0xbfc40000, bytes(0xd4)), (0xbfc41000, b"\x01\x02\x03\x04")))
        struct.pack_into("<I", e, 52 + 4, 0)        # the first segment is the file's own head
        self.assertEqual(mkflash.segments(bytes(e))[0][0], 0xbfc41000)
        self.assertEqual(len(mkflash.segments(bytes(e))), 1)

    def test_the_constants_are_the_chain_loaders(self):
        c = "crates/chainload/src/ip22.rs"
        self.assertEqual(mkflash.TABLE_FLASH, rust_const(c, "SLOT_TABLE"))
        self.assertEqual(mkflash.BLOB_FLASH, rust_const(c, "BLOB_FLASH"))
        self.assertEqual(layerslot.FLASH_END[mkflash.BOARD_NAME], rust_const(c, "FLASH_BYTES"))
        self.assertEqual(mkflash.FLASH_BYTES, rust_const(c, "FLASH_BYTES"))
        self.assertEqual(mkflash.LAYER_MAX, rust_const("crates/chainload/src/ip27.rs", "LAYER_MAX"))

    def test_the_hand_over_pages_are_the_chain_loaders(self):
        with open(os.path.join(ROOT, "ip22", "prom", "src", "le.rs")) as f:
            le = f.read()
        c = "crates/chainload/src/ip22.rs"
        for name, const in [("HANDOFF", "HANDOFF_PHYS"), ("HANDOFF_MAGIC", "HANDOFF_MAGIC"), ("EXPRESS_PHYS", "EXPRESS_PHYS"), ("SEED_SIZE", "SEED_SIZE")]:
            got = int(re.search(rf"const {name}: u32 = ([0-9a-fx_]+);", le)[1].replace("_", ""), 0)
            self.assertEqual(got, rust_const(c, const), name)
        seed = int(re.search(r"const SEED_PHYS: u32 = HANDOFF \+ ([0-9a-fx_]+);", le)[1], 0)
        with open(os.path.join(ROOT, c)) as f:
            self.assertIn(f"pub const SEED_PHYS: u32 = HANDOFF_PHYS + {seed:#x};", f.read())

    def test_the_layout_and_the_record(self):
        layer = bytes(range(251)) * 20
        code = b"\x11\x22\x33\x44" * 8
        img = mkflash.image(elf((mkflash.RESET_VECTOR, code), (mkflash.RESET_VECTOR + 0x200, b"\xaa\xbb")), layer)
        self.assertEqual(len(img), mkflash.FLASH_BYTES)
        self.assertEqual(img[:32], code)
        self.assertEqual(img[0x200:0x202], b"\xaa\xbb")
        blob = layerslot.read(img, mkflash.TABLE_FLASH)
        self.assertEqual(blob, layerslot.blob(mkflash.BOARD_NAME, layer))
        entry, stack, at, length, total = read_record(blob[:layerslot.SLOT_PAGE])
        self.assertEqual((entry, stack, at, length, total), (0xa0411000, 0xa0060000, 0x411000, len(layer), sum(layer)))
        self.assertEqual(blob[layerslot.SLOT_PAGE:], layer)
        self.assertEqual(img[mkflash.BLOB_FLASH + layerslot.SLOT_PAGE:][:len(layer)], layer)

    def test_the_file_holds_each_word_most_significant_byte_first(self):
        # j 0xbfc00400 is 0x0bf00100 to the CPU; iris, reading the chip as bus words, only runs it from the bytes 0b f0 01 00
        img = mkflash.image(elf((mkflash.RESET_VECTOR, bytes.fromhex("0001f00b"))), b"x" * 100)
        out = mkflash.flash_order(img)
        self.assertEqual(out[:4], bytes.fromhex("0bf00100"))
        self.assertEqual(len(out), mkflash.FLASH_BYTES)
        self.assertEqual(mkflash.flash_order(out), img)

    def test_everything_else_reads_as_erased_flash(self):
        img = mkflash.image(elf((mkflash.RESET_VECTOR, b"\0" * 16)), b"x" * 100)
        end = mkflash.BLOB_FLASH + layerslot.SLOT_PAGE + 100
        self.assertEqual(set(img[end:]), {0xff})
        self.assertEqual(set(img[16:mkflash.TABLE_FLASH]), {0xff})
        self.assertEqual(set(img[0x7ff00:]), {0xff})

    def test_a_damaged_table_or_record_is_not_accepted(self):
        img = bytearray(mkflash.image(elf((mkflash.RESET_VECTOR, b"\0" * 16)), b"abc"))
        bad = bytearray(img)
        bad[mkflash.TABLE_FLASH + 9] ^= 1
        self.assertIsNone(layerslot.read(bytes(bad), mkflash.TABLE_FLASH))
        page = bytearray(layerslot.read(bytes(img), mkflash.TABLE_FLASH)[:layerslot.SLOT_PAGE])
        page[10] ^= 1
        with self.assertRaises(AssertionError):
            read_record(bytes(page))

    def test_a_layer_that_does_not_fit_or_code_outside_the_slot_is_refused(self):
        with self.assertRaises(ValueError):
            mkflash.image(elf((mkflash.RESET_VECTOR, b"\0")), b"")
        with self.assertRaises(ValueError):
            mkflash.image(elf((mkflash.RESET_VECTOR, b"\0")), b"x" * (mkflash.LAYER_MAX + 1))
        with self.assertRaises(ValueError):
            mkflash.image(elf((mkflash.RESET_VECTOR + mkflash.TABLE_FLASH, b"\0")), b"x")
        with self.assertRaises(ValueError):
            mkflash.image(b"\x7fELF\x02\x01" + bytes(60), b"x")


    def test_the_newport_tables_come_from_the_users_image_at_the_offsets_the_prom_reads(self):
        n = "ip22/prom/src/newport.rs"
        self.assertEqual(mkflash.TABLES, (rust_const(n, "TABLES_START"), rust_const(n, "TABLES_END")))
        with open(os.path.join(ROOT, n)) as f:
            m = re.search(r"INDIGO2_TABLES: Tables = Tables \{ start: ([0-9a-fx_]+), lists: \[[^]]*\], end: ([0-9a-fx_]+) \}", f.read())
        self.assertEqual(mkflash.TABLES_IP22, tuple(int(g.replace("_", ""), 0) for g in m.groups()))
        for sha, (lo, hi) in (("PROM_SHA256", mkflash.TABLES), ("PROM_SHA256_IP22", mkflash.TABLES_IP22)):
            span = (bytes(range(251)) * 40)[:hi - lo]
            prom = bytearray(b"\xff" * mkflash.FLASH_BYTES)
            prom[lo:hi] = span
            prom[0x100] = 0x5a
            old = getattr(mkflash, sha)
            setattr(mkflash, sha, hashlib.sha256(prom).hexdigest())
            try:
                self.assertEqual(mkflash.span_of(bytes(prom)), (lo, hi))
                self.assertEqual(mkflash.tables(bytes(prom)), span)
                prom[0x100] = 0
                with self.assertRaises(ValueError):
                    mkflash.tables(bytes(prom))
            finally:
                setattr(mkflash, sha, old)
            img = mkflash.image(elf((mkflash.RESET_VECTOR, b"\0" * 16)), b"x" * 100, span, lo)
            self.assertEqual(img[lo:hi], span)
            self.assertEqual(set(img[hi:]), {0xff})
            self.assertEqual(set(img[mkflash.BLOB_FLASH + layerslot.SLOT_PAGE + 100:lo]), {0xff})
            self.assertEqual(mkflash.image(elf((mkflash.RESET_VECTOR, b"\0" * 16)), b"x" * 100)[lo:hi], b"\xff" * len(span))

    @unittest.skipUnless(os.environ.get("IP22PROM_PAYLOAD"), "needs the user's IP22 Rev E image")
    def test_the_rev_e_images_lists_resolve_to_records_inside_its_span(self):
        with open(os.environ["IP22PROM_PAYLOAD"], "rb") as f:
            prom = f.read()
        lo, hi = mkflash.span_of(prom)
        self.assertEqual((lo, hi), mkflash.TABLES_IP22)
        n = "ip22/prom/src/newport.rs"
        with open(os.path.join(ROOT, n)) as f:
            lists = re.search(r"INDIGO2_TABLES: Tables = Tables \{ start: [0-9a-fx_]+, lists: \[([^]]*)\]", f.read())[1]
        for at in (int(x.replace("_", ""), 0) for x in lists.split(",")):
            for i in range(6):
                (ptr,) = struct.unpack_from(">I", prom, at + 4 * i)
                self.assertTrue(0x9fc0_0000 + lo <= ptr < 0x9fc0_0000 + hi, (hex(at), i, hex(ptr)))

    def test_a_span_is_not_taken_for_the_other_boards_offsets(self):
        span = b"\0" * (mkflash.TABLES[1] - mkflash.TABLES[0])
        with self.assertRaises(ValueError):
            mkflash.image(elf((mkflash.RESET_VECTOR, b"\0")), b"x", span, mkflash.TABLES_IP22[0])

    def test_a_layer_that_reaches_the_tables_is_refused(self):
        lo, hi = mkflash.TABLES_IP22
        with self.assertRaises(ValueError):
            mkflash.image(elf((mkflash.RESET_VECTOR, b"\0")), b"x" * (lo - mkflash.BLOB_FLASH - layerslot.SLOT_PAGE + 1), b"\0" * (hi - lo), lo)

    def test_a_tables_span_of_the_wrong_size_is_refused_and_the_biggest_layer_stops_short_of_it(self):
        with self.assertRaises(ValueError):
            mkflash.image(elf((mkflash.RESET_VECTOR, b"\0")), b"x", b"\0" * 16)
        self.assertLessEqual(mkflash.BLOB_FLASH + layerslot.SLOT_PAGE + mkflash.LAYER_MAX, min(mkflash.TABLES[0], mkflash.TABLES_IP22[0]))

    def test_our_own_tables_are_vesa_1280_by_1024_with_syncs_and_clocks(self):
        span, base = mkflash.own_tables(), mkflash.TABLES[0]
        self.assertEqual(len(span), mkflash.TABLES[1] - base)
        at = lambda ptr, fmt: struct.unpack_from(fmt, span, ptr - mkflash.RESET_VECTOR - base)
        # entries 0 to 2 (monitors up to 60 Hz), then 3 and 4 (72 and 76 Hz)
        for lst in mkflash.LISTS:
            ptrs = struct.unpack_from(">7I", span, lst - base)
            rates = [at(p, ">I4H")[3] for p in ptrs[:5]]
            self.assertEqual(rates, [60, 60, 60, 75, 75])
            self.assertTrue(set(ptrs[5:]) <= set(ptrs[:5]))
        for ptr, hz, mhz, fp, sync in [(ptrs[2], 60, 108, 48, 112), (ptrs[4], 75, 135, 16, 144)]:
            rec = at(ptr, ">I4HIH2xIH2xII")
            self.assertEqual(rec[1:5], (1280, 1024, hz, mhz))
            self.check_frame(at(rec[5], f">{rec[6]}H"), at(rec[7], f">{rec[8]}H"), fp, sync)
            self.assertAlmostEqual(mhz * 1e6 / (1688 * 1066), hz, delta=0.1)
            # Bt445: 20 MHz x M / (N + 1) / 2^L, inside the data sheet's ranges
            m, n, l = at(rec[9], ">3H")
            self.assertTrue(24 <= m <= 63 and 3 <= n <= 14 and l <= 3, (m, n, l))
            self.assertEqual(20 * m / (n + 1) / (1 << l), mhz)
            self.assertEqual(ics1562_mhz(at(rec[10], ">7B")), mhz)

    def check_frame(self, frame, lines, fp, sync):
        """Walk the tables as the VC2 does and check each line's signals, x in pixels from the start of the horizontal blank."""
        rows = []
        for start, count in zip(frame[::2], frame[1::2]):
            i, x, on = start, 0, {}
            while count:
                w1 = lines[i]
                self.assertEqual(w1 & 0x80, 0)
                w2, i = lines[i + 1], i + 2
                n = 2 * (w1 >> 8 & 0x7f)
                for name, word, bit in SIGNALS:
                    if not (w1, w2)[word] >> bit & 1:
                        on.setdefault(name, set()).update(range(x, x + n))
                x += n
                self.assertEqual(w1 >> 15, w2 >> 15)
                if w1 & 0x8000:
                    break
            if count:
                self.assertEqual((x, lines[i]), (1688, start))
                rows += [on] * count
        self.assertEqual((frame[-2:][1], len(rows)), (0, 1066))
        visible = [r for r in rows if "dsply_en" in r]
        self.assertEqual(rows[:1024], visible)
        hsync = set(range(fp, fp + sync))
        for y, r in enumerate(rows):
            vsync = 1025 <= y < 1028
            self.assertEqual(r.get("csync", set()), set(range(1688)) - hsync if vsync else hsync, y)
            self.assertEqual(r.get("vsync", set()), set(range(1688)) if vsync else set(), y)
            blank = set(range(408)) if y < 1024 else set(range(1688))
            for name in ("blank_dac", "blank_cmap", "blank_xmap"):
                self.assertEqual(r.get(name), blank, (y, name))
            self.assertEqual("set_tsc" in r, vsync)
            self.assertIn("hpos", r)
        for r in visible:
            self.assertEqual(r["dsply_en"], set(range(408, 1688)))
            # RO1: display enable 60 to 65 pixel clocks after serial enable, about 1300 clocks of it for a line
            self.assertIn(408 - min(r["ser_en"]), range(60, 66))
            self.assertEqual(len(r["ser_en"]), 1300)
            # REX3 needs 750 ns (at most 102 pixels at 135 MHz) from a transfer request to the new line
            self.assertGreaterEqual(min(r["ser_en"]) - min(r["tx_req"]), 102)
        self.assertEqual(sum("tx_req" in r for r in rows), 1024)
        # the VC2 line counter starts 31 lines above the picture
        self.assertEqual([y for y, r in enumerate(rows) if "vpos" in r], [1066 - 31])


# (name, state word, bit), from the VC2 specification's channel list; every channel is active low
SIGNALS = [("hpos", 0, 1), ("dsply_en", 0, 2), ("ser_en", 0, 3), ("tx_req", 0, 4), ("csync", 0, 5), ("blank_dac", 0, 6),
           ("blank_cmap", 1, 10), ("set_tsc", 1, 11), ("vpos", 1, 14), ("vsync", 1, 1), ("blank_xmap", 1, 6)]


def ics1562_mhz(seven):
    """The word as Linux's tgafb.c builds it for an ICS1562, sent byte 0 and bit 0 first, with the 20 MHz reference."""
    v = int.from_bytes(bytes(seven), "little")
    field = lambda at, n: v >> at & (1 << n) - 1
    assert field(0, 12) == 1 and field(14, 10) == 0 and field(26, 6) == 0b101001 and field(55, 1) == 0
    m, a, r, s = field(32, 8), field(40, 8), field(48, 7) + 1, field(12, 2)
    n = 6 * (m + 1) + a if a else 7 * (m + 1)
    assert field(24, 2) == (1 if 20 * n / (r << s) > 120 else 0)
    return 20 * n / (r << s)


if __name__ == "__main__":
    unittest.main()
