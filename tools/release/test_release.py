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
from unittest import mock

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

    def test_a_listed_binary_may_carry_its_one_listed_signature_and_nothing_else(self):
        put(self.root, "iris", b"\x7fELF" + b"\0Microsoft Corporation\0")
        self.assertEqual(self.problems(), [])
        put(self.root, "iris", b"\x7fELF" + b"\0Silicon Graphics, Inc.\0")
        self.assertTrue(self.problems())
        put(self.root, "other", b"\x7fELF" + b"\0Microsoft Corporation\0")
        (self.root / "iris").unlink()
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
        """Every destination of every family answer set and every firmware part is allowed."""
        cfg = release.load_config()
        names = set()
        for f in cfg["family"]:
            manifest = tomllib.loads((REPO / f["answers"] / "manifest.toml").read_text())
            names |= {x["dest"].rsplit("/", 1)[-1] for x in manifest.get("file", [])}
            for d in manifest.get("driver", []):
                names |= {f"{d['name']}.sys", f"{d['name']}.dll"}
            names |= {part["to"].rsplit("/", 1)[-1] for part in f.get("part", [])}
            names |= {b["to"].rsplit("/", 1)[-1] for b in f.get("blank", [])}
        names |= {"shim.elf", "indy.bin", "nvram.bin", "origin200.bin", "boot-fuel.img", "sgimkiso", "iris", "mkvh", "IRIS-SOURCE", "README.md", "what-works.md", *release.user_pages(cfg)}
        for n in sorted(names):
            if n.startswith(("build:", "drv:")):
                continue
            with self.subTest(name=n):
                self.assertEqual(release.deny_name(n, self.denied), None)


def fake_build(root, cfg):
    for f in cfg["family"]:
        for n in release.build_names(REPO, f):
            put(root, f"hals/{f['hal']}.dll" if n == "hal" else f"drivers/{n}", b"MZ\0\0 ours " + n.encode())
    return root


def fake_firmware(root, cfg):
    for f in cfg["family"]:
        for part in f.get("part", []):
            put(root, part["from"], b"part " + part["from"].encode())
    for c in cfg["chain"]:
        put(root, f"chain/{c['port']}/shim.elf", b"\x7fELF shim " + c["port"].encode())
        put(root, f"chain/{c['port']}/layer-{c['id']}.bin", b"layer " + c["id"].encode())
    return root


def fake_sgi(root, cfg):
    """Stand-ins for SGI's PROM images, and CFG pinned to them."""
    for key, want in cfg["sgi-prom"].items():
        data = b"stand-in " + key.encode() * 1000
        put(root, want["file"], data)
        want["sha256"] = hashlib.sha256(data).hexdigest()
    return root


def fake_tool(repo, script, *args):
    """What the pack tools would write, without the PROM sources they need."""
    if args[0] == "check":
        return
    outputs = {"ip22dual.py": [-1], "bootcheck": [1], "freelink.py": [4, 5], "ip27le.py": [3], "ip35le.py": [4], "vhdisk": [1]}
    for i in outputs[script.rsplit("/", 1)[-1]]:
        pathlib.Path(args[i]).write_bytes(b"\0 settings" if script.endswith("bootcheck") else b"\0 joined")


def fake_iris(root):
    for n in ("iris", "mkvh"):
        os.chmod(put(root, n, b"\x7fELF this build has no built-in PROM " + n.encode()), 0o755)
    put(root, "IRIS-SOURCE", "repository: example\nmerged-commit: 0123\n")
    put(root, "LICENSE", "licence text\n")
    return root


class Packaging(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        t = pathlib.Path(cls.tmp.name)
        cls.cfg, cls.denied = release.load_config(), release.load_denied()
        cls.build = fake_build(t / "build", cls.cfg)
        cls.fw = fake_firmware(t / "fw", cls.cfg)
        cls.iris = fake_iris(t / "iris")
        cls.mkiso = put(t, "sgimkiso", b"\x7fELF fake sgimkiso")
        cls.sgi = fake_sgi(t / "sgi", cls.cfg)
        cls.commit = release.git("rev-parse", "HEAD")
        with mock.patch.object(release, "tool", fake_tool):
            cls.trees = release.stage_assets(cls.cfg, REPO, cls.commit, "t1", cls.build, cls.fw, cls.mkiso, cls.sgi, cls.iris, t / "stage")
        cls.source = release.asset_names(cls.cfg, "t1")[1][-1]
        cls.t = t

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def family(self, fid):
        return self.trees[f"shoji-t1-{fid}.tar.gz"]

    def test_there_is_one_archive_per_family_plus_iris_and_source(self):
        self.assertEqual(set(self.trees), {f"shoji-t1-{p}.tar.gz" for p in ("ip22", "ip27", "ip32", "ip35")}
                         | {"shoji-t1-iris-linux-x86_64.tar.gz", "shoji-t1-source.tar.gz"})

    def test_the_staged_trees_hold_no_denied_file(self):
        for name, d in self.trees.items():
            with self.subTest(name=name):
                self.assertEqual(release.scan_tree(d, self.denied), [])

    def test_a_family_archive_holds_the_cd_builder_the_built_files_and_the_notices(self):
        for f in self.cfg["family"]:
            d = self.family(f["id"])
            with self.subTest(family=f["id"]):
                self.assertTrue(os.access(d / "bin/sgimkiso", os.X_OK))
                self.assertTrue((d / "built/hals" / f"{f['hal']}.dll").is_file())
                for n in release.build_names(REPO, f):
                    if n != "hal":
                        self.assertTrue((d / "built/drivers" / n).is_file(), n)
                for part in f.get("part", []):
                    self.assertTrue((d / part["to"]).is_file(), part["to"])
                for want in ("LICENSE", "SOURCE-COMMIT", "known-issues.md", "what-works.md", "NOTICES/qlogic-isp12160-firmware.txt"):
                    self.assertTrue((d / want).exists(), want)

    def test_every_top_level_entry_is_described_in_the_readme_list(self):
        for f in self.cfg["family"]:
            d = self.family(f["id"])
            readme = (d / "README.md").read_text()
            self.assertIn("- `SHA256SUMS`:", readme)
            for p in d.iterdir():
                if p.name not in ("README.md", "SHA256SUMS"):
                    self.assertIn(f"- `{p.name}`:", readme, (f["id"], p.name))

    def test_an_entry_with_no_description_is_refused(self):
        d = self.t / "undescribed"
        put(d, "surprise.bin", b"x")
        with self.assertRaises(release.Refused):
            release.archive_readme(self.cfg, REPO, self.cfg["family"][0], "t1", d)

    def test_the_readme_points_at_the_guide_and_what_works_lists_only_its_family(self):
        d = self.family("ip32")
        readme = (d / "README.md").read_text()
        self.assertIn("](install.md)", readme)
        self.assertIn("](o2.md)", readme)
        mine = {c["check"] for c in release.claims_for(REPO, "ip32")}
        theirs = {c["check"] for c in release.claims_for(REPO) if c["family"] != "ip32"}
        text = (d / "what-works.md").read_text()
        self.assertTrue(all(f"`{c}`" in text for c in mine))
        self.assertFalse(any(f"`{c}`" in text for c in theirs - mine))

    def test_the_readme_links_resolve_inside_the_archive(self):
        for f in self.cfg["family"]:
            release.check_links(self.family(f["id"]), f)

    def test_a_link_out_of_the_archive_is_refused(self):
        d = self.t / "badlink"
        put(d, "README.md", "see [x](../docs/nowhere.md)\n")
        with self.assertRaises(release.Refused):
            release.check_links(d, {"id": "ip22"})

    def test_the_inner_sums_match_the_files(self):
        d = self.family("ip22")
        lines = (d / "SHA256SUMS").read_text().splitlines()
        self.assertTrue(lines)
        for line in lines:
            h, n = line.split("  ", 1)
            self.assertEqual(hashlib.sha256((d / n).read_bytes()).hexdigest(), h, n)
        self.assertNotIn("SHA256SUMS", "".join(lines))

    def test_chain_boot_disks_hold_what_the_check_boots(self):
        for c in self.cfg["chain"]:
            d = self.family(c["family"])
            dump = subprocess.run([sys.executable, "-I", str(REPO / "tools/vhdisk/vhdisk"), "dump", str(d / f"firmware/chain-loader/boot-{c['id']}.img")],
                                  capture_output=True, text=True, check=True).stdout
            for n in c["files"]:
                self.assertIn(n, dump, (c["id"], n))

    def test_every_rebuilt_prom_is_a_ready_file_and_nothing_is_left_to_join(self):
        want = {"ip22": {"indy.bin", "nvram.bin", "nvram.bin.cpu-eerom"}, "ip27": {"origin200.bin"}, "ip32": {"prom.bin"},
                "ip35": {"boot-origin300.img", "boot-fuel.img", "boot-origin350-tezro-onyx350.img", "nvram0.raw"}}
        for fid, names in want.items():
            d = self.family(fid)
            with self.subTest(family=fid):
                self.assertEqual({p.name for p in (d / "firmware/rebuilt-prom").iterdir()}, names)
                self.assertFalse((d / "join").exists())

    def test_ip35_firmware_is_padded_and_has_blank_clock_storage(self):
        d = self.family("ip35") / "firmware/devarc"
        for n in ("origin300", "fuel", "origin350-tezro-onyx350"):
            self.assertEqual((d / f"flash-{n}.bin").stat().st_size, 1476264, n)
        # the last 8 bytes are the calendar: all zero makes QEMU seed it from the host, 0xff is an invalid date in NT
        self.assertEqual((d / "nvram0.raw").read_bytes(), b"\xff" * 32760 + bytes(8))
        self.assertEqual((d / "nvram0-clock.raw").read_bytes(), b"\xff" * 16)

    def test_an_sgi_prom_that_is_missing_or_not_the_pinned_one_is_refused(self):
        d = self.t / "wrong-sgi"
        d.mkdir()
        with self.assertRaises(SystemExit) as cm:
            release.sgi_prom(self.cfg, "ip27", d)
        self.assertIn("missing", str(cm.exception))
        put(d, self.cfg["sgi-prom"]["ip27"]["file"], b"another image")
        with self.assertRaises(SystemExit) as cm:
            release.sgi_prom(self.cfg, "ip27", d)
        self.assertIn("pins", str(cm.exception))

    def test_archive_guides_name_this_release_and_its_qemu(self):
        text = (self.family("ip35") / "install.md").read_text()
        self.assertNotIn("VERSION", text)
        self.assertIn("shoji-t1-nt4-origin300.chd", text)
        self.assertIn(f"sgi-origami-{self.cfg['qemu']}", text)

    def test_no_guide_asks_the_reader_to_join_or_patch_a_file(self):
        for name in release.user_pages(self.cfg):
            text = (REPO / "docs/release" / name).read_text()
            with self.subTest(page=name):
                for bad in ("join/", "python3", "truncate ", "tail -c", "head -c"):
                    self.assertNotIn(bad, text)

    def test_iris_archive_has_the_binary_and_its_source_record(self):
        d = self.trees["shoji-t1-iris-linux-x86_64.tar.gz"]
        self.assertTrue(os.access(d / "iris", os.X_OK))
        self.assertIn("merged-commit", (d / "IRIS-SOURCE").read_text())

    def test_an_iris_that_carries_sgis_prom_images_is_refused(self):
        d = fake_iris(self.t / "iris-with-proms")
        put(d, "iris", b"\x7fELF built with embedded-proms")
        with self.assertRaises(release.Refused) as cm:
            release.iris_tree(d, self.t / "iris-out")
        self.assertIn("PROM", str(cm.exception))

    def test_the_source_archive_is_the_commit_and_holds_no_scratch(self):
        d = self.trees[self.source]
        self.assertTrue((d / "README.md").is_file())
        self.assertTrue((d / "tools/release/release").is_file())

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
        with tarfile.open(a / "shoji-t1-ip35.tar.gz") as tf:
            names = tf.getnames()
        for want in ("README.md", "bin/sgimkiso", "firmware/chain-loader/boot-fuel.img", "built/hals/ip35.dll"):
            self.assertIn("shoji-t1-ip35/" + want, names)

    def test_a_microsoft_file_in_any_asset_stops_packaging_and_writes_nothing(self):
        out = self.t / "out-refused"
        out.mkdir()
        bad = put(self.family("ip22"), "built/drivers/KBDUS.DLL", b"\0")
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

    def test_a_build_without_the_iris_decision_is_refused(self):
        r = subprocess.run([sys.executable, "-I", str(HERE / "release"), "build", "--version", "x", "--out", str(self.t / "o"), "--sgimkiso", str(self.mkiso)],
                           capture_output=True, text=True)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("--iris-dir", r.stderr)


class ShippedLayers(unittest.TestCase):
    def test_the_ip35_layers_are_built_as_release_toml_says_and_as_the_boot_checks_build_them(self):
        cfg = tomllib.loads((HERE / "release.toml").read_text())
        want = {c["id"]: c["features"] for c in cfg["chain"] if c["family"] == "ip35"}
        built = dict(re.findall(r'(?m)^layer ip35 (\S+) "([^"]*)"$', (HERE / "build-firmware").read_text()))
        self.assertEqual(built, want)
        boot = (REPO / "tools/bootcheck/boot").read_text()
        self.assertIn(f'nfeatures="{want["fuel"]}"', boot)
        self.assertIn(f'FEATURES="{want["origin350-tezro-onyx350"]}$(', boot)


class Claims(unittest.TestCase):
    """Each row of claims.toml names a check that exists and a record that mentions it; the user guides hold no check names."""

    def test_every_claim_names_a_check_that_exists_and_a_record_that_mentions_it(self):
        for c in release.claims_for(REPO):
            with self.subTest(check=c["check"], family=c["family"]):
                self.assertTrue(any((REPO / d / f"{c['check']}.toml").is_file() for d in ("tools/bootcheck/checks", "tools/release/checks")))
                self.assertIn(c["check"], (REPO / c["record"]).read_text())

    def test_every_family_has_claims_and_no_user_page_names_a_check(self):
        cfg = release.load_config()
        checks = {c["check"] for c in release.claims_for(REPO)}
        for f in cfg["family"]:
            self.assertTrue(release.claims_for(REPO, f["id"]), f["id"])
        for rel in ["README.md", "docs/release/README.md", *[f"docs/release/{n}" for n in release.user_pages(cfg)]]:
            with self.subTest(page=rel):
                self.assertEqual([c for c in checks if f"`{c}`" in (REPO / rel).read_text()], [])

    def test_every_iris_command_in_a_guide_comes_with_a_config_that_names_no_default_disk(self):
        """Without one iris adds scsi1.raw of its own and stops because there is no such file."""
        for name in release.user_pages(release.load_config()):
            for block in re.findall(r"```\n(.*?)```", (REPO / "docs/release" / name).read_text(), re.S):
                if "./iris " in block:
                    with self.subTest(page=name, block=block):
                        self.assertIn("echo 'devices = []' > iris.toml", block)


class Firmware(unittest.TestCase):
    def test_the_indy_layers_hold_the_display_node_newport_needs(self):
        builds = [l for l in (HERE / "build-firmware").read_text().splitlines() if re.search(r"devarc/build\.sh ip22(chain|rom)", l)]
        self.assertEqual(len(builds), 2)
        for line in builds:
            self.assertIn('FEATURES=",newport"', line)


if __name__ == "__main__":
    unittest.main()
