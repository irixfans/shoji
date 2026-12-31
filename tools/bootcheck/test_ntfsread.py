"""Tests for ntfsread on a small volume made here."""
import importlib.machinery
import importlib.util
import io
import pathlib
import struct
import unittest

HERE = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("ntfsread", str(HERE / "ntfsread"))
nr = importlib.util.module_from_spec(importlib.util.spec_from_loader("ntfsread", loader))
loader.exec_module(nr)

BASE = 1024


def name(n):
    value = bytes(64) + struct.pack("<BB", len(n), 1) + n.encode("utf-16-le")
    size = (24 + len(value) + 7) & ~7
    return (struct.pack("<IIBBHHHIH", 0x30, size, 0, 0, 0, 0, 0, len(value), 24) + b"\0\0" + value).ljust(size, b"\0")


def data(runs, size, first=0):
    out, prev = b"", 0
    for lcn, count in runs:
        out += b"\x33" + count.to_bytes(3, "little") + (lcn - prev).to_bytes(3, "little", signed=True)
        prev = lcn
    out += b"\0"
    n = (64 + len(out) + 7) & ~7
    return (struct.pack("<IIBBHHHQQHHIQQQ", 0x80, n, 1, 0, 0, 0, 0, first, 0, 64, 0, 0, 0, size, size) + out).ljust(n, b"\0")


def record(*attributes, base=0):
    rec = bytearray(struct.pack("<4sHHQHHHHIIQ", b"FILE", 48, 3, 0, 0, 0, 56, 1, 0, 1024, base).ljust(56, b"\0") + b"".join(attributes) + b"\xff" * 4)
    rec = rec.ljust(1024, b"\0")
    rec[48:50] = b"\x01\x00"
    for i in (1, 2):
        rec[48 + 2 * i:50 + 2 * i] = rec[i * 512 - 2:i * 512]
        rec[i * 512 - 2:i * 512] = b"\x01\x00"
    return bytes(rec)


def volume(*records):
    v = bytearray(200 * 512)
    v[3:14] = b"NTFS    " + struct.pack("<HB", 512, 1)
    v[48:56] = struct.pack("<Q", 10)
    v[64] = 0xF6  # 1 << 10 bytes a record
    table = record(name("$MFT"), data([(10, 2 * (len(records) + 1))], 1024)) + b"".join(records)
    v[10 * 512:10 * 512 + len(table)] = table
    v[150 * 512:151 * 512] = b"PAGEDUMP".ljust(512, b"\1")
    v[160 * 512:168 * 512] = b"\2" * 4096
    return io.BytesIO(bytes(BASE) + bytes(v))


class NtfsReadTest(unittest.TestCase):
    def test_it_counts_the_pieces_that_end_inside_a_page_and_reads_the_dumps_head(self):
        page = record(name("page2.sys"), data([(1000, 16385), (30000, 16), (40000, 7), (50000, 90000)], 40 << 20))
        dump = record(name("MEMORY.DMP"), data([(150, 1), (160, 32768)], 16385 * 512))
        lines, head = nr.report(volume(page, dump), BASE, "page2.sys", "MEMORY.DMP")
        self.assertEqual(lines, ["512-byte clusters", "page2.sys 41943040 bytes, the dump in 1 pieces, 0 of them end inside a page", "MEMORY.DMP 8389120 bytes"])
        self.assertEqual(head, b"PAGEDUMP".ljust(512, b"\1") + b"\2" * 3584)
        self.assertEqual(nr.inside_a_page([(1000, 16385), (30000, 16), (40000, 7), (50000, 90000)], 512, 20 << 20), (4, 2), "the third ends on a page")

    def test_a_file_that_goes_on_in_another_record_is_whole(self):
        head = record(name("page2.sys"), data([(1000, 9)], 16384))
        rest = record(data([(2000, 23)], 0, first=9), base=1)
        self.assertEqual(nr.Volume(volume(head, rest), BASE).file("PAGE2.SYS"), (16384, [(1000, 9), (2000, 23)]))

    def test_a_missing_dump_and_a_fat_volume_are_named(self):
        page = record(name("page2.sys"), data([(1000, 9), (2000, 99)], 54 * 1024))
        self.assertEqual(nr.report(volume(page), BASE, "page2.sys", "MEMORY.DMP")[0][1:],
                         ["page2.sys 55296 bytes, the dump in 2 pieces, 1 of them end inside a page", "no MEMORY.DMP"])
        with self.assertRaises(ValueError):
            nr.report(io.BytesIO(bytes(4096)), BASE, "page2.sys", "MEMORY.DMP")


if __name__ == "__main__":
    unittest.main()
