"""Host tests for tools/release: python3 -m unittest test_release."""
import hashlib
import importlib.machinery
import importlib.util
import os
import pathlib
import re
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parent.parent
_loader = importlib.machinery.SourceFileLoader("release", str(HERE / "release"))
_spec = importlib.util.spec_from_loader("release", _loader)
release = importlib.util.module_from_spec(_spec)
_loader.exec_module(release)


def put(root, rel, data=b"our own bytes\n"):
    p = pathlib.Path(root) / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_bytes(data if isinstance(data, bytes) else data.encode())
    return p


class Refusal(unittest.TestCase):
    """Nothing that is Microsoft's or SGI's is packaged: by name, by hash and by what a binary says about its maker."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self.tmp.name)
        self.denied = release.load_denied()

    def tearDown(self):
        self.tmp.cleanup()

    def problems(self):
        return release.scan_tree(self.root, self.denied)

    def test_clean_tree_passes(self):
        put(self.root, "cd/MIPS/WINNT.SIF", "[Unattended]\nComputerType = \"SGI Indy (IP22)\", OEM\n")
        put(self.root, "oem-disk/windy.dll", b"MZ\0\0 our HAL\0")
        put(self.root, "docs/notes.md", "This is not a Microsoft Corporation product, and Silicon Graphics, Inc. made the machine.\n")
        self.assertEqual(self.problems(), [])

    def test_microsoft_file_names_are_refused_in_any_case(self):
        for name in ("cd/MIPS/I8042PRT.SYS", "oem-disk/Hal.dll", "x/NTOSKRNL.EXE", "x/kbdus.dll", "x/setupldr"):
            with self.subTest(name=name):
                put(self.root, name)
                self.assertTrue(any(name.rsplit("/", 1)[-1].lower() in p.lower() for p in self.problems()), self.problems())
                (self.root / name).unlink()

    def test_microsoft_compressed_names_are_refused(self):
        put(self.root, "cd/MIPS/ATDISK.SY_")
        self.assertTrue(self.problems())

    def test_sgi_file_names_are_refused(self):
        for name in ("x/sash", "x/ip24prom-5.3revB10.bin", "x/ip27prom.bin", "x/gltable.bin", "x/ge11rev1.bin", "x/fw.tardist", "x/disc.iso"):
            with self.subTest(name=name):
                put(self.root, name)
                self.assertTrue(self.problems(), name)
                (self.root / name).unlink()

    def test_a_known_hash_is_refused_under_any_name(self):
        data = b"pretend this is a PROM image\n"
        denied = dict(self.denied, hashes={hashlib.sha256(data).hexdigest(): "a test image"})
        put(self.root, "harmless-name.dat", data)
        self.assertTrue(release.scan_tree(self.root, denied))
        self.assertEqual(release.scan_tree(self.root, self.denied), [])

    def test_a_binary_that_names_microsoft_as_its_maker_is_refused(self):
        for text in ("Microsoft Corporation", "Microsoft(R) Windows NT(TM)", "Copyright (c) Microsoft Corp."):
            for enc in ("ascii", "utf-16-le"):
                with self.subTest(text=text, enc=enc):
                    put(self.root, "oem-disk/our.sys", b"MZ\0\0\0" + text.encode(enc) + b"\0\0")
                    self.assertTrue(self.problems())

    def test_a_binary_that_names_sgi_as_its_maker_is_refused(self):
        for enc in ("ascii", "utf-16-le"):
            with self.subTest(enc=enc):
                put(self.root, "chain/layer.bin", b"\0\0\0\0" + "Silicon Graphics, Inc.".encode(enc) + b"\0")
                self.assertTrue(self.problems())

    def test_a_signature_split_across_the_read_buffer_is_found(self):
        pad = b"\0" * (release.CHUNK - 5)
        put(self.root, "x/big.bin", pad + b"Microsoft Corporation" + b"\0")
        self.assertTrue(self.problems())

    def test_scan_tar_reads_the_members(self):
        put(self.root, "pkg/ok.txt", "fine")
        put(self.root, "pkg/HAL.DLL", b"\0\0")
        t = self.root / "out.tar"
        with tarfile.open(t, "w") as tf:
            tf.add(self.root / "pkg", arcname="pkg")
        self.assertTrue(release.scan_tar(t, self.denied))

    def test_the_denylist_does_not_name_a_file_we_ship(self):
        """Every destination of every shipped OEM set, and every firmware file, is allowed."""
        cfg = release.load_config()
        names = set()
        for m in cfg["family"]:
            for v in m["variant"]:
                manifest = tomllib.loads((REPO / v["src"] / "manifest.toml").read_text())
                names |= {f["dest"].rsplit("/", 1)[-1] for f in manifest.get("file", [])}
                for d in manifest.get("driver", []):
                    names |= {f"{d['name']}.sys", f"{d['name']}.dll"}
        names |= {"shim.elf", "layer-ip22.bin", "ip24prom-le.elf", "ip24unpack.elf", "ip24nt.elf", "ip22dual.py", "vhdisk", "functions.txt", "early.txt"}
        for n in sorted(names):
            if n.startswith(("build:", "drv:")):
                continue
            with self.subTest(name=n):
                self.assertEqual(release.deny_name(n, self.denied), None)


def build_names(src):
    """The build:NAME files an answer set's manifest asks for."""
    m = tomllib.loads((REPO / src / "manifest.toml").read_text())
    names = {f["source"][6:] for f in m.get("file", []) if f["source"].startswith("build:")}
    for d in m.get("driver", []):
        names |= {d[k][6:] for k in ("sys", "dll") if d.get(k)}
    return names - {"hal"}


def fake_build(root, cfg):
    names = set()
    for m in cfg["family"]:
        for v in m["variant"]:
            names |= build_names(v["src"])
    for n in names:
        put(root, f"drivers/{n}", b"MZ\0\0" + n.encode())
    for h in {v["hal"] for m in cfg["family"] for v in m["variant"]}:
        put(root, f"hals/{h}.dll", b"MZ\0\0 hal " + h.encode())
    return root


def fake_firmware(root, cfg):
    for c in cfg["chain"]:
        put(root, f"chain/{c['port']}/shim.elf", b"\x7fELF shim " + c["port"].encode())
        put(root, f"chain/{c['port']}/layer-{c['id']}.bin", b"layer " + c["id"].encode())
    for p in cfg["indy-firmware"]["parts"]:
        put(root, f"indy/{p}", b"part " + p.encode())
    return root


class Packaging(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        t = pathlib.Path(cls.tmp.name)
        cls.cfg, cls.denied, cls.mkoem = release.load_config(), release.load_denied(), release.load_mkoem()
        cls.build = fake_build(t / "build", cls.cfg)
        cls.fw = fake_firmware(t / "fw", cls.cfg)
        cls.commit = release.git("rev-parse", "HEAD")
        cls.trees = release.stage_assets(cls.cfg, REPO, cls.commit, "t1", cls.build, cls.fw, t / "stage", cls.mkoem)
        cls.source = release.asset_names(cls.cfg, "t1")[1][2]
        cls.t = t

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_every_variant_is_a_clean_answer_set_whose_binaries_stage_build_makes(self):
        stage_build = (REPO / "tools/bootcheck/stage-build").read_text()
        made = set(re.findall(r"\$work/out/(?:[a-z0-9]+/)?([A-Za-z0-9_.-]+\.(?:sys|dll))", stage_build))
        hals = set(re.findall(r"for port in ([a-z0-9 ]+); do", stage_build)[0].split())
        for m in self.cfg["family"]:
            for v in m["variant"]:
                with self.subTest(set=v["src"]):
                    self.assertEqual(self.mkoem.lint(REPO / v["src"]), [])
                    self.assertIn(v["hal"], hals)
                    self.assertEqual(build_names(v["src"]) - made, set())

    def test_the_staged_trees_hold_no_denied_file(self):
        for name, d in self.trees.items():
            with self.subTest(name=name):
                self.assertEqual(release.scan_tree(d, self.denied), [])

    def test_there_is_one_oem_asset_per_ip_family_made_from_its_family_answer_set(self):
        got = {f["id"]: [v["src"] for v in f["variant"]] for f in self.cfg["family"]}
        self.assertEqual(got, {p: [f"{p}/family"] for p in ("ip22", "ip27", "ip32", "ip35")})
        self.assertEqual({n for n in self.trees if "-oem-" in n}, {f"shoji-t1-oem-{p}.tar.gz" for p in got})

    def test_an_oem_set_has_the_driver_disk_and_the_overlay_and_nothing_unlisted(self):
        d = self.trees["shoji-t1-oem-ip22.tar.gz"] / "default"
        self.assertTrue((d / "oem-disk/TXTSETUP.OEM").is_file())
        self.assertTrue((d / "cd/MIPS/WINNT.SIF").is_file())
        self.assertTrue((d / "oem-disk/WINDY.DLL").read_bytes().startswith(b"MZ"))

    def test_chain_boot_disks_hold_what_the_check_boots(self):
        out = self.trees["shoji-t1-chainload.tar.gz"]
        for c in self.cfg["chain"]:
            dump = subprocess.run([sys.executable, "-I", str(REPO / "tools/vhdisk/vhdisk"), "dump", str(out / f"boot-{c['id']}.img")],
                                  capture_output=True, text=True, check=True).stdout
            for n in c["files"]:
                self.assertIn(n, dump, (c["id"], n))

    def test_the_indy_firmware_asset_runs_the_packer_from_where_it_unpacks(self):
        d = self.trees["shoji-t1-indy-firmware.tar.gz"]
        r = subprocess.run([sys.executable, "-I", str(d / "tools/pack/ip22dual.py"), "unpack-at"], capture_output=True, text=True, cwd=d)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertTrue(r.stdout.strip())

    def test_packaging_writes_archives_that_repeat_byte_for_byte_and_sums_that_match(self):
        a, b = self.t / "out-a", self.t / "out-b"
        for o in (a, b):
            o.mkdir()
            release.package(self.cfg, REPO, self.trees, self.source, self.commit, 1700000000, o, self.denied)
        for f in sorted(p.name for p in a.iterdir()):
            self.assertEqual((a / f).read_bytes(), (b / f).read_bytes(), f)
        sums = dict(reversed(l.split("  ")) for l in (a / "SHA256SUMS").read_text().splitlines())
        self.assertEqual(set(sums), {p.name for p in a.iterdir()} - {"SHA256SUMS"})
        for n, h in sums.items():
            self.assertEqual(hashlib.sha256((a / n).read_bytes()).hexdigest(), h)
        with tarfile.open(a / "shoji-t1-oem-ip22.tar.gz") as tf:
            names = tf.getnames()
        for want in ("LICENSE", "NOTICES/qlogic-isp12160-firmware.txt", "NOTICES/bcm570x-openbsd-bge.txt", "SOURCE-COMMIT", "default/oem-disk/TXTSETUP.OEM"):
            self.assertIn("shoji-t1-oem-ip22/" + want, names)

    def test_a_microsoft_file_in_any_asset_stops_packaging_and_writes_nothing(self):
        out = self.t / "out-refused"
        out.mkdir()
        bad = put(self.trees["shoji-t1-oem-ip22.tar.gz"], "default/cd/MIPS/KBDUS.DLL", b"\0")
        try:
            with self.assertRaises(release.Refused) as cm:
                release.package(self.cfg, REPO, self.trees, self.source, self.commit, 0, out, self.denied)
        finally:
            bad.unlink()
        self.assertIn("kbdus.dll", str(cm.exception).lower())
        self.assertEqual(list(out.iterdir()), [])

    def test_the_command_line_refuses_a_directory_with_a_denied_file(self):
        d = self.t / "scan-me"
        put(d, "HAL.DLL", b"\0")
        r = subprocess.run([sys.executable, "-I", str(HERE / "release"), "scan", str(d)], capture_output=True, text=True)
        self.assertEqual(r.returncode, 1)
        self.assertIn("refused", r.stderr)


if __name__ == "__main__":
    unittest.main()
