import hashlib
import importlib.machinery
import importlib.util
import pathlib
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("irixfw", str(HERE / "irixfw"))
irixfw = importlib.util.module_from_spec(importlib.util.spec_from_loader("irixfw", loader))
loader.exec_module(irixfw)

PROBE = bytes((i * 13 + 7) & 255 for i in range(irixfw.PROBE_BYTES))
TABLE = bytes((i * 5 + 3) & 255 for i in range(irixfw.TABLE_BYTES))


def sha(b):
    return hashlib.sha256(b).hexdigest()


def put(root, rel, data):
    p = pathlib.Path(root) / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_bytes(data)


def media(root):
    for n, size in irixfw.IMPACT_BIN.items():
        put(root, "usr/gfx/ucode/" + n, bytes([1]) * size)
    for n in irixfw.IMPACT_LISTINGS:
        put(root, "usr/gfx/ucode/MGRAS/" + n, b"\x00\x03\x00\x03" + n.encode())
    for n in irixfw.KONA_FILES:
        put(root, "usr/gfx/ucode/KONA/" + n, n.encode())
    put(root, "var/sysgen/boot/mgras.a", b"junk" * 50 + PROBE + b"tail")
    put(root, "usr/lib32/libGL.so", b"\xaa" * 4096 + TABLE + b"\xbb" * 100)


class Irixfw(unittest.TestCase):
    def run_tool(self, build):
        with tempfile.TemporaryDirectory() as m, tempfile.TemporaryDirectory() as o:
            build(m)
            rep = irixfw.run(m, o, sha(PROBE), sha(TABLE))
            files = sorted(str(p.relative_to(o)) for p in pathlib.Path(o).rglob("*") if p.is_file())
            data = {f: (pathlib.Path(o) / f).read_bytes() for f in files}
            return rep, files, data

    def test_every_file_lands_under_the_service_directories(self):
        rep, files, data = self.run_tool(media)
        self.assertFalse([r for r in rep if r.startswith("missing")], rep)
        self.assertIn("$$/System32/ucode/hq3_revB_HQ4.bin", files)
        self.assertIn("$$/System32/ucode/MGRAS/hq3_revB_HQ4.u", files)
        self.assertIn("$$/System32/arm1.u", files)
        self.assertEqual(data["$$/System32/ucode/gevers.bin"], PROBE)
        self.assertEqual(data["$$/System32/ucode/gltable.bin"], TABLE)
        self.assertEqual(len(files), 6 + 3 + 2 + 4)

    def test_the_table_is_found_off_its_known_offset_and_a_wrong_one_is_not_copied(self):
        rep, files, data = self.run_tool(media)
        self.assertEqual(data["$$/System32/ucode/gltable.bin"], TABLE, "the synthetic table is not at the real offset")

        def other(root):
            media(root)
            put(root, "usr/lib32/libGL.so", b"\xaa" * 4096 + TABLE[:-1] + b"\x00")
        rep, files, _ = self.run_tool(other)
        self.assertIn("missing gltable.bin", rep)
        self.assertNotIn("$$/System32/ucode/gltable.bin", files)

    def test_an_image_of_the_wrong_size_or_blank_is_refused(self):
        def short(root):
            media(root)
            put(root, "usr/gfx/ucode/hq3.bin", b"\x01" * 100)
            put(root, "usr/gfx/ucode/ge11.bin", bytes(irixfw.GE_BYTES))
        rep, files, _ = self.run_tool(short)
        self.assertIn("missing hq3.bin (wrong size)", rep)
        self.assertIn("missing ge11.bin (wrong size)", rep)
        self.assertNotIn("$$/System32/ucode/hq3.bin", files)

    def test_an_empty_media_copies_nothing_and_says_what_is_missing(self):
        rep, files, _ = self.run_tool(lambda root: None)
        self.assertEqual(files, [])
        self.assertTrue(all(r.startswith("missing") for r in rep))
        self.assertIn("missing gevers.bin", rep)


if __name__ == "__main__":
    unittest.main()
