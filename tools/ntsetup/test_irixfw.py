import hashlib
import importlib.machinery
import importlib.util
import os
import pathlib
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("irixfw", str(HERE / "irixfw"))
irixfw = importlib.util.module_from_spec(importlib.util.spec_from_loader("irixfw", loader))
loader.exec_module(irixfw)

PROBE = bytes((i * 13 + 7) & 255 for i in range(irixfw.PROBE_BYTES))
TABLE = bytes((i * 5 + 3) & 255 for i in range(irixfw.TABLE_BYTES))


ARRAY = irixfw.ARRAY_PREFIX + bytes((i * 11 + 5) & 255 for i in range(irixfw.ARRAY_BYTES - len(irixfw.ARRAY_PREFIX)))
XFORM = bytes((i * 3 + 1) & 255 for i in range(irixfw.XFORM_BYTES))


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
    # a decoy at the prefix first, then the real array inside the board's kernel archive
    put(root, "var/sysgen/boot/odyssey.a", b"!<arch>" + irixfw.ARRAY_PREFIX + b"decoy" * 20 + b"\x00" * 7 + ARRAY + b"tail")
    put(root, "usr/gfx/ucode/ODSY/buzz_xform.bin", XFORM)


class Irixfw(unittest.TestCase):
    def run_tool(self, build):
        with tempfile.TemporaryDirectory() as m, tempfile.TemporaryDirectory() as o:
            build(m)
            rep = irixfw.run(m, o, sha(PROBE), sha(TABLE), (len(ARRAY), sha(ARRAY), irixfw.ARRAY_PREFIX), (len(XFORM), sha(XFORM)))
            files = sorted(str(p.relative_to(o)) for p in pathlib.Path(o).rglob("*") if p.is_file())
            data = {f: (pathlib.Path(o) / f).read_bytes() for f in files}
            return rep, files, data

    def test_every_file_lands_under_the_service_directories(self):
        rep, files, data = self.run_tool(media)
        # the modes INF needs .vfo files and the odsy-modes tool, which the next tests give it
        self.assertFalse([r for r in rep if r.startswith("missing") and "ODSYMODE.INF" not in r], rep)
        self.assertIn("$$/System32/ucode/hq3_revB_HQ4.bin", files)
        self.assertIn("$$/System32/ucode/MGRAS/hq3_revB_HQ4.u", files)
        self.assertIn("$$/System32/arm1.u", files)
        self.assertEqual(data["$$/System32/ucode/gevers.bin"], PROBE)
        self.assertEqual(data["$$/System32/ucode/gltable.bin"], TABLE)
        self.assertEqual(data["$$/System32/ucode/buzz_ucode.bin"], ARRAY)
        self.assertEqual(data["$$/System32/ucode/buzz_xform.bin"], XFORM)
        self.assertEqual(len(files), 6 + 3 + 2 + 2 + 4)

    def test_the_table_is_found_off_its_known_offset_and_a_wrong_one_is_not_copied(self):
        rep, files, data = self.run_tool(media)
        self.assertEqual(data["$$/System32/ucode/gltable.bin"], TABLE, "the synthetic table is not at the real offset")

        def other(root):
            media(root)
            put(root, "usr/lib32/libGL.so", b"\xaa" * 4096 + TABLE[:-1] + b"\x00")
        rep, files, _ = self.run_tool(other)
        self.assertIn("missing gltable.bin", rep)
        self.assertNotIn("$$/System32/ucode/gltable.bin", files)

    def test_a_dangling_link_is_passed_over(self):
        def linked(root):
            media(root)
            lib = pathlib.Path(root) / "usr/lib32"
            (lib / "libGL.so").rename(lib / "libGL.so.1")
            (lib / "libGL.so").symlink_to("../../missing/libGL.so")
        rep, files, data = self.run_tool(linked)
        self.assertEqual(data["$$/System32/ucode/gltable.bin"], TABLE)

    def test_an_image_of_the_wrong_size_or_blank_is_refused(self):
        def short(root):
            media(root)
            put(root, "usr/gfx/ucode/hq3.bin", b"\x01" * 100)
            put(root, "usr/gfx/ucode/ge11.bin", bytes(irixfw.GE_BYTES))
        rep, files, _ = self.run_tool(short)
        self.assertIn("missing hq3.bin (wrong size)", rep)
        self.assertIn("missing ge11.bin (wrong size)", rep)
        self.assertNotIn("$$/System32/ucode/hq3.bin", files)

    def test_a_vpro_image_with_another_digest_is_not_copied(self):
        def other(root):
            media(root)
            put(root, "var/sysgen/boot/odyssey.a", irixfw.ARRAY_PREFIX + b"\x00" * (len(ARRAY) - len(irixfw.ARRAY_PREFIX)))
            put(root, "usr/gfx/ucode/ODSY/buzz_xform.bin", XFORM[:-1] + b"\x00")
        rep, files, _ = self.run_tool(other)
        self.assertIn("missing buzz_ucode.bin", rep)
        self.assertIn("missing buzz_xform.bin", rep)
        self.assertNotIn("$$/System32/ucode/buzz_ucode.bin", files)
        self.assertNotIn("$$/System32/ucode/buzz_xform.bin", files)

    def test_vfo_files_go_to_the_modes_tool_and_its_inf_lands_at_the_tree_root(self):
        import os
        import stat

        def build(root):
            media(root)
            put(root, "usr/gfx/ucode/ODSY/vof/b.vfo", b"b")
            put(root, "usr/gfx/ucode/ODSY/vof/a.vfo", b"a")
            tool = pathlib.Path(root) / "fake-odsy-modes"
            tool.write_text('#!/bin/sh\n[ "$1" = --inf ] || exit 2\nshift\nout=$1\nshift\nprintf "%s\\n" "$@" | sed "s,.*/,," > "$out"\n')
            tool.chmod(tool.stat().st_mode | stat.S_IXUSR)
            self.tool = str(tool)

        with tempfile.TemporaryDirectory() as m, tempfile.TemporaryDirectory() as o:
            build(m)
            rep = irixfw.run(m, o, sha(PROBE), sha(TABLE), (len(ARRAY), sha(ARRAY), irixfw.ARRAY_PREFIX), (len(XFORM), sha(XFORM)), modes_tool=self.tool)
            self.assertIn("copied  ODSYMODE.INF (2 files read)", rep)
            self.assertEqual((pathlib.Path(o) / "ODSYMODE.INF").read_text().split(), ["a.vfo", "b.vfo"])

    def test_without_the_tool_or_the_files_the_inf_is_reported_missing(self):
        rep, files, _ = self.run_tool(media)
        self.assertIn("missing ODSYMODE.INF (no .vfo files under usr/gfx/ucode/ODSY/vof)", rep)
        self.assertNotIn("ODSYMODE.INF", files)

    def test_the_real_digests_are_the_published_ones_and_the_prefix_is_the_first_record(self):
        self.assertTrue(irixfw.ARRAY_SHA256.startswith("9955bc1b") and irixfw.ARRAY_SHA256.endswith("9133"))
        self.assertTrue(irixfw.XFORM_SHA256.startswith("a0201d88"))
        self.assertEqual(irixfw.ARRAY_PREFIX.hex(), "04a400000120c00000080000")
        self.assertEqual((irixfw.ARRAY_BYTES, irixfw.XFORM_BYTES), (27196, 33528))

    def test_an_empty_media_copies_nothing_and_says_what_is_missing(self):
        rep, files, _ = self.run_tool(lambda root: None)
        self.assertEqual(files, [])
        self.assertTrue(all(r.startswith("missing") for r in rep))
        self.assertIn("missing gevers.bin", rep)


if __name__ == "__main__":
    unittest.main()


HQ = b"\x96\x5e" + bytes((i * 3 + 1) & 255 for i in range(3550))
GE = b"\x96\x6e" + bytes((i * 7 + 2) & 255 for i in range(9140))
T60 = bytes((i * 11) & 255 for i in range(irixfw.TIMING_BYTES))
T72 = bytes((i * 13 + 5) & 255 for i in range(irixfw.TIMING_BYTES))
IMAGES = [("gr2hq2", b"\x96\x5e", len(HQ), sha(HQ)), ("gr2ge7", b"\x96\x6e", len(GE), sha(GE))]
TIMING = [("gr2t60", "60hz.u", sha(T60)), ("gr2t72", "72hz.u", sha(T72))]


def express_media(root):
    # the pair sits at different 4-aligned offsets in two archives, as the IP20 and IP22 builds place it
    put(root, "usr/cpu/sysgen/IP22boot/gr2.a", b"!<arch>\n" + b"\xaa" * 1020 + GE + b"\x00" * 6 + HQ + b"tail")
    put(root, "usr/gfx/ucode/GR2/vof/60hz.u", T60)
    put(root, "usr/gfx/ucode/GR2/vof/72hz.u", T72)


class Express(unittest.TestCase):
    def cut(self, build):
        with tempfile.TemporaryDirectory() as m, tempfile.TemporaryDirectory() as o:
            build(m)
            rep = []
            irixfw.express(m, o, rep, IMAGES, TIMING)
            return rep, {p.name: p.read_bytes() for p in pathlib.Path(o).iterdir()}

    def test_the_console_pair_and_both_timing_files_are_cut_under_their_volume_header_names(self):
        rep, files = self.cut(express_media)
        self.assertEqual(files, {"gr2hq2": HQ, "gr2ge7": GE, "gr2t60": T60, "gr2t72": T72})
        self.assertFalse([r for r in rep if r.startswith("missing")], rep)

    def test_a_pair_that_is_not_the_recorded_build_is_left_out_and_named(self):
        def other(root):
            express_media(root)
            put(root, "usr/cpu/sysgen/IP22boot/gr2.a", b"!<arch>\n" + GE[:-1] + b"\x01" + b"\x00" * 6 + HQ)
        rep, files = self.cut(other)
        self.assertEqual(sorted(files), ["gr2hq2", "gr2t60", "gr2t72"])
        self.assertIn("missing gr2ge7 (the console image in gr2.a)", rep)

    def test_a_timing_file_with_other_bytes_is_refused_and_no_archive_is_said(self):
        def other(root):
            put(root, "usr/gfx/ucode/GR2/vof/60hz.u", T60[:-1] + b"\x00")
        rep, files = self.cut(other)
        self.assertEqual(files, {})
        self.assertIn("missing gr2t60 (not the file the gr2 repository records)", rep)
        self.assertIn("missing gr2t72", rep)
        self.assertIn("missing gr2hq2 (the console image in gr2.a, no gr2.a found)", rep)


# the PROM's pair, as the standalone diagnostics carry it
PHQ = b"\x96\x5e" + bytes((i * 5 + 1) & 255 for i in range(3760))
PGE = b"\x96\x6e" + bytes((i * 9 + 4) & 255 for i in range(10284))
PROM = [("gr2hq2", b"\x96\x5e", len(PHQ), sha(PHQ)), ("gr2ge7", b"\x96\x6e", len(PGE), sha(PGE))]


class ExpressPromPair(unittest.TestCase):
    def cut(self, ide):
        with tempfile.TemporaryDirectory() as m, tempfile.TemporaryDirectory() as o:
            express_media(m)
            put(m, "sbin/stand/ide.IP22", b"\x7fELF" + b"\xaa" * 1020 + ide)
            rep = []
            irixfw.express(m, o, rep, IMAGES, TIMING, PROM)
            return rep, (pathlib.Path(o, "gr2hq2").read_bytes(), pathlib.Path(o, "gr2ge7").read_bytes())

    def test_the_pair_with_the_screen_copy_is_cut_from_the_diagnostics(self):
        _, pair = self.cut(PHQ + b"\x00" * 2 + PGE)
        self.assertEqual(pair, (PHQ, PGE))

    def test_half_a_prom_pair_leaves_the_kernel_pair_whole(self):
        rep, pair = self.cut(PHQ)
        self.assertEqual(pair, (HQ, GE))
        self.assertIn("note: no screen copy (ide.IP22 with the PROM's console pair not found)", rep)


MEDIA = os.environ.get("IRIX_MEDIA")


# set IRIX_MEDIA to run this against SGI's own file
@unittest.skipUnless(MEDIA, "needs IRIX_MEDIA, an unpacked IRIX 6.5 media tree")
class HeldMedia(unittest.TestCase):
    def test_the_prom_pair_is_cut_from_the_held_diagnostics(self):
        with tempfile.TemporaryDirectory() as o:
            rep = []
            irixfw.express(MEDIA, o, rep)
            self.assertEqual([(pathlib.Path(o, n).stat().st_size, sha(pathlib.Path(o, n).read_bytes())) for n, *_ in irixfw.EXPRESS_PROM_IMAGES],
                             [(size, digest) for _, _, size, digest in irixfw.EXPRESS_PROM_IMAGES], rep)
