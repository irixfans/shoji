import contextlib
import fcntl
import hashlib
import importlib.machinery
import importlib.util
import io
import json
import os
import pathlib
import re
import shutil
import tempfile
import tomllib
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("setupcache", str(HERE / "setupcache"))
sc = importlib.util.module_from_spec(importlib.util.spec_from_loader("setupcache", loader))
loader.exec_module(sc)

INPUTS = "recipe 1\ncd abc\n"


def run(*argv):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        rc = sc.main(["setupcache", *argv])
    return rc, out.getvalue()


class StageTest(unittest.TestCase):
    def setUp(self):
        t = tempfile.TemporaryDirectory()
        self.addCleanup(t.cleanup)
        self.root = pathlib.Path(t.name)
        self.put("devarc/Cargo.toml", '[features]\nboard = ["dep:used"]\nother = ["dep:unused"]\nwith = ["board"]\n'
                 '[dependencies]\nbase = { path = "../crates/base" }\nused = { path = "../crates/used", optional = true }\n'
                 'unused = { path = "../crates/unused", optional = true }\n')
        self.put("devarc/src/main.rs", "fn main() {}")
        self.put("devarc/README.md", "docs")
        self.put("devarc/test_x.py", "t")
        self.put("devarc/target/junk", "junk")
        for c in ("base", "used", "unused", "deep"):
            self.put(f"crates/{c}/Cargo.toml", "[package]\nname = 'x'\n" + ('[dependencies]\ndeep = { path = "../deep" }\n' if c == "used" else ""))
            self.put(f"crates/{c}/src/lib.rs", c)
        self.put("prom/a.rs", "prom")

    def put(self, name, text):
        p = self.root / name
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)

    def stage(self, features="board", trees=()):
        return sc.stage_hash(self.root, features.split(","), trees)

    def test_a_source_of_the_stage_or_a_crate_it_uses_changes_the_hash(self):
        a = self.stage()
        for name in ("devarc/src/main.rs", "crates/base/src/lib.rs", "crates/used/src/lib.rs", "crates/deep/src/lib.rs"):
            with self.subTest(name):
                p = self.root / name
                old = p.read_text()
                p.write_text(old + "x")
                self.assertNotEqual(self.stage(), a)
                p.write_text(old)
                self.assertEqual(self.stage(), a)

    def test_what_the_features_leave_out_and_build_output_do_not(self):
        a = self.stage()
        for name in ("crates/unused/src/lib.rs", "devarc/README.md", "devarc/test_x.py", "devarc/target/junk"):
            with self.subTest(name):
                (self.root / name).write_text("changed")
                self.assertEqual(self.stage(), a)

    def test_a_feature_that_names_another_feature_reaches_its_crate_and_a_different_one_has_a_different_hash(self):
        self.assertEqual(self.stage("with"), self.stage("board"))
        self.assertNotEqual(self.stage("other"), self.stage("board"))

    def test_an_extra_tree_is_an_input_and_a_missing_one_is_an_error(self):
        a = self.stage(trees=["prom"])
        (self.root / "prom/a.rs").write_text("changed")
        self.assertNotEqual(self.stage(trees=["prom"]), a)
        with self.assertRaises(SystemExit):
            self.stage(trees=["nowhere"])

    def test_the_real_devarc_has_a_hash_for_every_board(self):
        root = HERE.parent.parent
        hashes = {b: sc.stage_hash(root, [b]) for b in ("ip27", "o2", "ip22")}
        self.assertEqual(len(set(hashes.values())), 3)


class CachedDisk(unittest.TestCase):
    def setUp(self):
        t = tempfile.TemporaryDirectory()
        self.addCleanup(t.cleanup)
        self.root = pathlib.Path(t.name)
        self.dir = self.root / "disk"
        self.dir.mkdir()
        (self.dir / "disk.raw").write_bytes(b"disk")
        self.inputs = self.root / "inputs"
        self.inputs.write_text(INPUTS)
        self.key = sc.key_of(INPUTS)
        self.ins = self.root / "ins"
        self.ins.mkdir()
        (self.ins / "setuplog.txt").write_bytes(b"setup log")
        self.emu = self.root / "emu"
        self.emu.write_bytes(b"emulator")

    def inspected(self, failed=0, assertions=3):
        (self.ins / "checkinstall.json").write_text(json.dumps({"assertions": assertions, "failed": failed}))
        (self.ins / "checkinstall.log").write_text("checkinstall: log\n")

    def record(self, **kw):
        args = dict(key=self.key, check="indy-setup", inputs_file=self.inputs, inspected=self.ins, emulator=str(self.emu), args="-m 128M", wall=912)
        args.update(kw)
        return sc.record(self.dir, **args)

    def prov(self):
        return tomllib.loads((self.dir / "provenance.toml").read_text())


class RecordTest(CachedDisk):
    def test_a_passing_disk_is_recorded_with_what_the_design_lists(self):
        self.inspected()
        self.assertTrue(self.record())
        p = self.prov()
        self.assertIs(p["recorded"], True)
        self.assertEqual((p["key"], p["check"], p["args"], p["wall_seconds"], p["checkinstall"], p["checkinstall_assertions"]),
                         (self.key, "indy-setup", "-m 128M", 912, "passed", 3))
        self.assertEqual(p["inputs"], INPUTS)
        self.assertEqual(p["emulator_sha256"], hashlib.sha256(b"emulator").hexdigest())
        self.assertEqual(p["setup_log_sha256"], hashlib.sha256(b"setup log").hexdigest())
        self.assertEqual((self.dir / "setuplog.txt").read_bytes(), b"setup log")
        self.assertEqual(sc.refusal(self.dir, self.key), None)

    def test_a_failing_checkinstall_records_nothing_a_consumer_accepts(self):
        self.inspected(failed=2)
        self.assertFalse(self.record())
        p = self.prov()
        self.assertIs(p["recorded"], False)
        self.assertEqual(p["checkinstall"], "failed")
        self.assertIn("2 of 3", p["unrecorded_reason"])
        self.assertIn("not recorded", sc.refusal(self.dir, self.key))

    def test_no_checkinstall_result_is_not_a_pass(self):
        self.assertFalse(self.record())
        self.assertEqual(self.prov()["checkinstall"], "missing")
        self.assertIsNotNone(sc.refusal(self.dir, self.key))

    def test_inputs_that_do_not_hash_to_the_key_are_refused_at_record_time(self):
        self.inspected()
        with self.assertRaises(SystemExit):
            self.record(key="0" * 16)


class InspectTest(unittest.TestCase):
    """inspect, with a disk that holds files in a dict (the real one needs mtools and hivexsh)."""
    HAL = b"hal"

    def run_inspect(self, files, manifest_text):
        t = tempfile.TemporaryDirectory()
        self.addCleanup(t.cleanup)
        root = pathlib.Path(t.name)
        (root / "m.toml").write_text(manifest_text)

        class Disk:
            def __init__(self, path):
                pass

            def cat(self, drive, name):
                return files.get((drive, name))

            def walk(self, drive):
                return [n for d, n in files if d == drive]

        fake_pc = mock.Mock(Disk=Disk, hive_reader=mock.Mock(side_effect=AssertionError("no hive was asked for")))
        real = sc.load_module
        with mock.patch.object(sc, "load_module", lambda n: fake_pc if n == "probecheck" else real(n)), contextlib.redirect_stdout(io.StringIO()):
            rc = sc.inspect("disk.raw", root / "out", [root / "m.toml"])
        return rc, root / "out"

    def manifest(self):
        return f'[[file]]\ndrive = "D"\npath = "/WINNT/system32/hal.dll"\nsha256 = "{hashlib.sha256(self.HAL).hexdigest()}"\n'

    def test_a_disk_that_holds_the_files_passes_and_its_setup_log_is_kept(self):
        rc, out = self.run_inspect({("D", "/WINNT/system32/hal.dll"): self.HAL, ("D", "/WINNT/setuplog.txt"): b"log"}, self.manifest())
        self.assertEqual(rc, 0)
        self.assertEqual(json.loads((out / "checkinstall.json").read_text()), {"assertions": 1, "failed": 0})
        self.assertEqual((out / "setuplog.txt").read_bytes(), b"log")

    def test_a_changed_file_fails_and_a_disk_with_no_log_leaves_none(self):
        rc, out = self.run_inspect({("D", "/WINNT/system32/hal.dll"): b"other"}, self.manifest())
        self.assertEqual(rc, 1)
        self.assertEqual(json.loads((out / "checkinstall.json").read_text())["failed"], 1)
        self.assertFalse((out / "setuplog.txt").exists())


class VerifyTest(CachedDisk):
    def setUp(self):
        super().setUp()
        self.inspected()
        self.record()

    def refused(self, key=None):
        return sc.refusal(self.dir, key or self.key)

    def test_a_missing_or_empty_disk_is_refused(self):
        (self.dir / "disk.raw").write_bytes(b"")
        self.assertIn("missing", self.refused())
        (self.dir / "disk.raw").unlink()
        self.assertIn("missing", self.refused())

    def test_a_disk_with_no_provenance_is_refused(self):
        (self.dir / "provenance.toml").unlink()
        self.assertIn("no provenance.toml", self.refused())

    def test_an_unreadable_provenance_is_refused(self):
        (self.dir / "provenance.toml").write_text("recorded = [")
        self.assertIn("does not parse", self.refused())

    def test_an_unrecorded_disk_is_refused_whatever_else_it_says(self):
        p = self.dir / "provenance.toml"
        p.write_text(p.read_text().replace("recorded = true", "recorded = false\nunrecorded_reason = \"devrefresh\""))
        self.assertIn("devrefresh", self.refused())
        p.write_text(p.read_text().replace("recorded = false", "recorded = 1"))
        self.assertIn("not recorded", self.refused())

    def test_another_key_is_refused(self):
        self.assertIn("not " + "f" * 16, self.refused("f" * 16))

    def test_edited_inputs_that_no_longer_hash_to_the_key_are_refused(self):
        p = self.dir / "provenance.toml"
        p.write_text(p.read_text().replace("cd abc", "cd abd"))
        self.assertIn("do not hash", self.refused())

    def test_a_checkinstall_that_did_not_pass_is_refused(self):
        p = self.dir / "provenance.toml"
        p.write_text(p.read_text().replace('checkinstall = "passed"', 'checkinstall = "failed"'))
        self.assertIn("'failed'", self.refused())

    def test_the_command_exits_nonzero_with_the_reason(self):
        self.assertEqual(run("verify", str(self.dir), "--key", self.key)[0], 0)
        rc, out = run("verify", str(self.dir), "--key", "f" * 16)
        self.assertEqual(rc, 1)
        self.assertIn("setupcache: refused:", out)


class PruneTest(unittest.TestCase):
    H1, H2 = "a" * 64, "b" * 64

    def setUp(self):
        t = tempfile.TemporaryDirectory()
        self.addCleanup(t.cleanup)
        self.root = pathlib.Path(t.name)

    def disk(self, check, n, inputs=None, hal=None, day=1, recorded=True, raw=True, suffix=""):
        """CHECK's disk N: with INPUTS a recorded one named by its real key (N changes the key, not the variant), without a bare unrecorded directory dated by DAY."""
        text = f"recipe {n}\n{inputs}" if inputs is not None else None
        d = self.root / (f"{check}-{sc.key_of(text) if text else format(n, '016x')}{suffix}")
        d.mkdir()
        if raw:
            (d / "disk.raw").write_text("x")
        if text:
            key = sc.key_of(text)
            (d / "provenance.toml").write_text(f"recorded = {json.dumps(recorded)}\ncreated = \"2026-12-{day:02d}T00:00:00Z\"\nkey = \"{key}\"\ncheckinstall = \"passed\"\n"
                                               f"inputs = {json.dumps(text)}\n" + (f"hal = {json.dumps(hal)}\n" if hal is not None else ""))
        else:
            os.utime(d, (day * 86400,) * 2)
        return d

    def test_a_rebuild_is_the_same_variant_and_an_option_or_hal_is_not(self):
        base = f"recipe 2\ncd {self.H1}\n{self.H1}  ip27/setup-rad4/a.inf\nbuild:hal {self.H1}\nprofile\nmachine=origin200\n"
        rebuilt = f"recipe 3\ncd {self.H2}\n{self.H2}  ip27/setup-rad4/a.inf\n{self.H2}  ip27/setup-rad4/new.inf\nbuild:hal {self.H2}\nprofile\nmachine=origin200\n"
        self.assertEqual(sc.variant_of(base), sc.variant_of(rebuilt))
        self.assertNotEqual(sc.variant_of(base), sc.variant_of(base + f"crashdump {self.H1}  tools/ntsetup/bench/dumpon.inf\n"))
        self.assertNotEqual(sc.variant_of(base), sc.variant_of(base + f"{self.H1}  ucode.bin\n"))
        self.assertNotEqual(sc.variant_of(base), sc.variant_of(base.replace("origin200", "origin2000")))
        self.assertEqual(sc.variant_of(base), sc.variant_of(base + "build:mgras.dll made from the CD\n"))
        self.assertNotEqual(sc.variant_of(base + f"{self.H1}  gr2hq2\n"), sc.variant_of(base + f"{self.H2}  gr2hq2\n"))
        self.assertNotEqual(sc.variant_of(base + f"{self.H1}  /p/segments/firmware.bin\n"), sc.variant_of(base + f"{self.H2}  /p/segments/firmware.bin\n"))
        self.assertEqual(sc.variant_of(base + f"{self.H1}  /p/segments/firmware.bin\n"), sc.variant_of(base + f"{self.H1}  /q/segments/firmware.bin\n"))
        self.assertNotEqual(sc.variant_of(base + f"user {self.H1}  MGRAS/hq3.u\n"), sc.variant_of(base + f"user {self.H2}  MGRAS/hq3.u\n"))
        self.assertNotEqual(sc.variant_of(base, "/b/hals/ip27.dll"), sc.variant_of(base, "/b/hals/mine.dll"))
        self.assertEqual(sc.variant_of(base, "/wt1/build/hals/ip27.dll"), sc.variant_of(base, "/wt2/build/hals/ip27.dll"))

    def test_prune_removes_the_variants_other_keys_and_unrecorded_refused_disks_only(self):
        inp, dump = "profile\nx\n", "profile\nx\ncrashdump  f\n"
        keep = self.disk("rad4-setup", 1, inp, "", day=20)
        older = self.disk("rad4-setup", 2, inp)  # recorded before the HAL was kept
        refused = self.disk("rad4-setup", 3, suffix=".replaced-1-2")
        stay = [self.disk("rad4-setup", 4, dump, ""), self.disk("rad4-setup", 5, inp, "/other.dll"),
                self.disk("rad4-server-setup", 6, inp, ""), self.disk("rad4-setup", 7, inp, "", suffix=".part")]
        rc, out = run("prune", str(self.root), str(keep))
        self.assertEqual(rc, 0)
        self.assertFalse(older.exists() or refused.exists())
        self.assertTrue(keep.exists() and all(d.exists() for d in stay))
        self.assertEqual(out.count("removing superseded"), 2)

    def test_prune_sweeps_the_whole_root_not_just_the_check_that_was_built(self):
        inp = "profile\nx\n"
        keep = self.disk("rad4-setup", 1, inp, "", day=20)
        old, new = self.disk("o2-setup", 2, inp, "", day=5), self.disk("o2-setup", 3, inp, "", day=9)
        rc, _ = run("prune", str(self.root), str(keep))
        self.assertEqual(rc, 0)
        self.assertFalse(old.exists())
        self.assertTrue(new.exists() and keep.exists())

    def test_prune_without_a_disk_sweeps_every_check(self):
        inp = "profile\nx\n"
        old, new = self.disk("o2-setup", 2, inp, "", day=5), self.disk("o2-setup", 3, inp, "", day=9)
        run("prune", str(self.root))
        self.assertFalse(old.exists())
        self.assertTrue(new.exists())

    def test_prune_removes_an_unrecorded_disk_only_for_a_newer_recorded_one_of_its_check(self):
        inp = "profile\nx\n"
        gone = self.disk("o2-setup", 1, day=3)
        newer = self.disk("o2-setup", 2, inp, "", day=9)
        alone = self.disk("indy-setup", 3, day=3)  # the only disk of its check
        failed = self.disk("fuel-setup", 4, day=3)
        self.disk("fuel-setup", 5, inp, "", day=9, recorded=False)  # a failed disk replaces nothing
        run("prune", str(self.root))
        self.assertFalse(gone.exists())
        self.assertTrue(newer.exists() and alone.exists() and failed.exists())

    def test_prune_keeps_the_only_recorded_disk_of_a_check(self):
        only = self.disk("o2-setup", 1, "profile\nx\n", "", day=3)
        run("prune", str(self.root), str(only))
        self.assertTrue(only.exists())

    def test_a_replaced_directory_never_replaces_another(self):
        old = self.disk("o2-setup", 1, "profile\nx\n", "", day=3)
        self.disk("o2-setup", 2, "profile\nx\n", "", day=9, suffix=".replaced-1-2")
        run("prune", str(self.root))
        self.assertTrue(old.exists())

    def test_a_newer_disk_that_is_not_usable_keeps_the_older_one(self):
        inp = "profile\nx\n"
        good = self.disk("o2-setup", 1, inp, "", day=3)
        self.disk("o2-setup", 2, inp, "", day=9, raw=False)
        (self.disk("o2-setup", 3, inp, "", day=10) / "disk.raw").write_text("")
        bad = self.disk("o2-setup", 4, inp, "", day=11)
        (bad / "provenance.toml").write_text(re.sub(r'checkinstall = "passed"', 'checkinstall = "failed"', (bad / "provenance.toml").read_text()))
        run("prune", str(self.root))
        self.assertTrue(good.exists())

    def test_prune_leaves_a_disk_whose_key_lock_is_held_for_a_copy(self):
        inp = "profile\nx\n"
        keep = self.disk("rad4-setup", 1, inp, "", day=20)
        copied = self.disk("rad4-setup", 2, inp, "")
        idle = self.disk("rad4-setup", 3, inp, "")
        mine = self.disk("rad4-setup", 1, inp, "", suffix=".replaced-1-2")
        with open(self.root / (".lock-" + keep.name), "w") as mine_lock, open(self.root / (".lock-" + copied.name), "w") as f:
            fcntl.flock(mine_lock, fcntl.LOCK_EX)  # setup_disk holds its own key's lock while it prunes
            fcntl.flock(f, fcntl.LOCK_EX)
            rc, out = run("prune", str(self.root), str(keep))
        self.assertEqual(rc, 0)
        self.assertTrue(copied.exists())
        self.assertFalse(idle.exists() or mine.exists())

    def test_prune_holds_the_key_lock_while_it_removes_a_disk(self):
        inp = "profile\nx\n"
        old, new = self.disk("o2-setup", 1, inp, "", day=3), self.disk("o2-setup", 2, inp, "", day=9)
        seen = []

        def rmtree(d):
            fd = os.open(self.root / (".lock-" + pathlib.Path(d).name), os.O_RDONLY)
            try:
                fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
                seen.append("free")
            except BlockingIOError:
                seen.append("held")
            finally:
                os.close(fd)

        with mock.patch.object(sc.shutil, "rmtree", rmtree):
            run("prune", str(self.root))
        self.assertEqual(seen, ["held"])
        self.assertTrue(new.exists())

    def test_a_directory_another_prune_removes_mid_pass_is_not_an_error(self):
        inp = "profile\nx\n"
        a, b = self.disk("o2-setup", 1, inp, "", day=3), self.disk("o2-setup", 2, inp, "", day=4)
        new = self.disk("o2-setup", 3, inp, "", day=9)
        real = sc.shutil.rmtree

        def rival(d):
            real(d)  # another prune finishes this directory first
            raise FileNotFoundError(d)

        with mock.patch.object(sc.shutil, "rmtree", rival):
            rc, _ = run("prune", str(self.root))
        self.assertEqual(rc, 0)
        self.assertTrue(new.exists())
        self.assertFalse(a.exists() or b.exists())

    def test_a_disk_rebuilt_after_the_decision_is_kept(self):
        inp = "profile\nx\n"
        old, new = self.disk("o2-setup", 1, inp, "", day=3), self.disk("o2-setup", 2, inp, "", day=9)
        decided = sc.superseded(self.root)
        self.assertEqual(list(decided), [old])
        (old / "provenance.toml").write_text((old / "provenance.toml").read_text().replace("2026-12-03", "2026-12-20"))  # a rebuild of its key finished
        with mock.patch.object(sc, "superseded", lambda r, k=None: decided):
            run("prune", str(self.root))
        self.assertTrue(old.exists() and new.exists())

    def test_a_directory_gone_after_the_decision_releases_its_lock(self):
        inp = "profile\nx\n"
        old, new = self.disk("o2-setup", 1, inp, "", day=3), self.disk("o2-setup", 2, inp, "", day=9)
        decided = sc.superseded(self.root)
        shutil.rmtree(old)
        with mock.patch.object(sc, "superseded", lambda r, k=None: decided):
            rc, _ = run("prune", str(self.root))
        self.assertEqual(rc, 0)
        fd = os.open(self.root / (".lock-" + old.name), os.O_RDONLY)
        self.addCleanup(os.close, fd)
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)

    def test_a_disk_that_vanishes_while_it_is_checked_is_not_an_error(self):
        inp = "profile\nx\n"
        self.disk("o2-setup", 1, inp, "", day=3), self.disk("o2-setup", 2, inp, "", day=9)
        with mock.patch.object(sc, "refusal", side_effect=FileNotFoundError):
            rc, _ = run("prune", str(self.root))
        self.assertEqual(rc, 0)


if __name__ == "__main__":
    unittest.main()
