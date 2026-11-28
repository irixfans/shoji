"""Run: python3 -m unittest test_buildcache (from this directory)."""
import contextlib
import errno
import io
import importlib.machinery
import importlib.util
import os
import pathlib
import stat
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
_l = importlib.machinery.SourceFileLoader("buildcache", str(HERE / "buildcache"))
_s = importlib.util.spec_from_loader("buildcache", _l)
bc = importlib.util.module_from_spec(_s)
sys.modules["buildcache"] = bc
_l.exec_module(bc)

# tmpfs cannot reflink; the tests only need the clone to be independent of its source
GOOD_CLONE = ["cp", "--reflink=auto", "-a"]

FAKE_CARGO = """#!/bin/sh
case "$1" in
locate-project) echo "$PROJECT/Cargo.toml" ;;
-vV) echo "cargo 1.0" ;;
build)
  b=$CARGO_TARGET_DIR${TRIPLE:+/$TRIPLE}
  echo $(ls "$b/release/.fingerprint" "$b/release/deps" 2>/dev/null) >> "$LOG"
  [ -z "$FAIL" ] || exit 1
  mkdir -p "$b/release/.fingerprint/dep-0123456789abcdef" "$b/release/.fingerprint/mine-0123456789abcdef" "$b/release/deps"
  touch "$b/release/deps/libdep.rlib" "$b/release/deps/libmine.rlib" ;;
esac
"""


def script(path, text):
    path.write_text(text)
    path.chmod(path.stat().st_mode | stat.S_IXUSR)


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = pathlib.Path(tempfile.mkdtemp())
        self.addCleanup(lambda: __import__("shutil").rmtree(self.tmp, ignore_errors=True))
        self.cache = self.tmp / "cache"
        patch = mock.patch.object(bc, "CLONE", GOOD_CLONE)
        patch.start()
        self.addCleanup(patch.stop)


class CargoBase(Base):
    def setUp(self):
        super().setUp()
        self.project = self.tmp / "project"
        (self.project / "dep").mkdir(parents=True)
        (self.project / "Cargo.toml").write_text('[package]\nname = "mine"\n[dependencies]\ndep = { path = "dep" }\n')
        (self.project / "dep" / "Cargo.toml").write_text('[package]\nname = "dep"\n')
        (self.project / "Cargo.lock").write_text("lock one\n")
        self.bin = self.tmp / "bin"
        self.bin.mkdir()
        script(self.bin / "cargo", FAKE_CARGO)
        self.log = self.tmp / "log"
        env = {"PATH": f"{self.bin}{os.pathsep}{os.environ['PATH']}", "PROJECT": str(self.project), "LOG": str(self.log)}
        patch = mock.patch.dict(os.environ, env)
        patch.start()
        self.addCleanup(patch.stop)

    def build(self, name, args=("--release",), **env):
        target = self.tmp / "w" / "target"  # one path for every task, as /w/target is
        with mock.patch.dict(os.environ, {"CARGO_TARGET_DIR": str(target), **env}), contextlib.chdir(self.project), \
                contextlib.redirect_stderr(io.StringIO()):
            status = bc.run_cargo(self.cache, ["build", *args])
        if target.exists():
            target.rename(self.tmp / name)  # keep this task's result; the next one starts in a fresh /w
        return self.tmp / name, status

    def seen(self):
        return self.log.read_text().splitlines()


class CargoTests(CargoBase):
    def test_a_second_target_starts_from_the_first_build_and_rebuilds_the_trees_own_crates(self):
        self.build("t1")
        self.build("t2")
        self.assertEqual(self.seen()[0].strip(), "")
        # cargo found the seed's compiled crates but no fingerprint of the tree's own two
        self.assertIn("libdep.rlib", self.seen()[-1])
        self.assertNotIn("mine-0123", self.seen()[-1])
        self.assertNotIn("dep-0123", self.seen()[-1])

    def test_a_target_a_script_partly_cleared_is_seeded_with_only_what_is_missing(self):
        args = ("--target", "x.json")
        self.build("t1", args, TRIPLE="x")
        host = self.tmp / "w" / "target" / "release"  # what an earlier build in the same task left
        host.mkdir(parents=True)
        (host / "mine.txt").write_text("this task's own\n")
        self.build("t2", args, TRIPLE="x")
        self.assertIn("libdep.rlib", self.seen()[-1])
        self.assertEqual((self.tmp / "t2" / "release" / "mine.txt").read_text(), "this task's own\n")

    def test_cargos_per_unit_build_directories_are_forgotten_too(self):
        unit = self.tmp / "t/x86/release/build/mine/0123abcd"
        (unit / "fingerprint").mkdir(parents=True)
        (unit / "out").mkdir()
        (self.tmp / "t/x86/release/build/dep/0123abcd/fingerprint").mkdir(parents=True)
        bc.forget_own_crates([self.tmp / "t" / "x86"], {"mine"})
        self.assertFalse((unit / "fingerprint").exists())
        self.assertTrue((unit / "out").exists())
        self.assertTrue((self.tmp / "t/x86/release/build/dep/0123abcd/fingerprint").exists())

    def test_what_a_task_adds_to_its_target_stays_in_that_target(self):
        t1, _ = self.build("t1")
        (t1 / "task.txt").write_text("one")
        t2, _ = self.build("t2")
        (t2 / "release/deps/libdep.rlib").write_text("changed")
        self.assertFalse((t2 / "task.txt").exists())
        t3, _ = self.build("t3")
        self.assertEqual((t3 / "release/deps/libdep.rlib").read_text(), "")

    def test_a_changed_lock_or_a_failed_build_leaves_nothing_to_seed_from(self):
        self.build("t1", FAIL="1")
        self.build("t2")
        self.assertEqual(self.seen()[-1].strip(), "")  # the failure published nothing
        (self.project / "Cargo.lock").write_text("lock two\n")
        self.build("t3")
        self.assertEqual(self.seen()[-1].strip(), "")

    def test_a_filesystem_without_reflinks_starts_cold(self):
        self.build("t1")
        with mock.patch.object(bc, "CLONE", ["cp", "--no-such-flag"]):
            target, _ = self.build("t2")
        self.assertEqual(self.seen()[-1].strip(), "")

    def test_own_packages_follow_members_and_path_dependencies(self):
        ws = self.tmp / "ws"
        (ws / "a").mkdir(parents=True)
        (ws / "Cargo.toml").write_text('[workspace]\nmembers = ["a"]\n')
        (ws / "a" / "Cargo.toml").write_text('[package]\nname = "a"\n[dependencies]\nmine = { path = "../../project" }\n')
        self.assertEqual(bc.own_packages(ws / "Cargo.toml"), {"a", "mine", "dep"})


class NeverFailsABuildTests(CargoBase):
    """A full, unwritable or disabled cache only slows a build down."""

    def full(self):
        def no_space(*args, **kwargs):
            raise OSError(errno.ENOSPC, "No space left on device")
        return mock.patch.object(bc, "publish", no_space)

    def main(self, *args, cache):
        out = io.StringIO()
        with mock.patch.dict(os.environ, {"SHOJI_CACHE": str(cache)}), contextlib.redirect_stdout(out), \
                contextlib.redirect_stderr(io.StringIO()):
            status = bc.main(list(args))
        return status, out.getvalue().strip()

    def unwritable(self):
        blocker = self.tmp / "file"
        blocker.write_text("not a directory")
        return blocker / "cache"

    def test_a_cache_that_is_full_still_builds(self):
        with self.full():
            _, status = self.build("t1")
        self.assertEqual(status, 0)

    def test_a_seed_that_cannot_be_cloned_still_builds(self):
        self.build("t1")
        with mock.patch.object(bc, "clone", side_effect=OSError(errno.ENOSPC, "No space left on device")):
            _, status = self.build("t2")
        self.assertEqual(status, 0)
        self.assertEqual(self.seen()[-1].strip(), "")

    def test_an_unexpected_error_in_the_cache_still_builds(self):
        with mock.patch.object(bc, "find", side_effect=RuntimeError("corrupt entry")):
            _, status = self.build("t1")
        self.assertEqual(status, 0)

    def test_a_cache_that_cannot_be_written_is_skipped_by_every_command(self):
        cache = self.unwritable()
        self.assertEqual(self.main("path", cache=cache), (0, ""))
        self.assertEqual(self.main("cargo-home", cache=cache), (0, ""))
        self.assertEqual(self.main("prefix", "seed", str(self.tmp), cache=cache)[0], 0)
        self.assertEqual(self.main("prefix", "publish", str(self.tmp), cache=cache)[0], 0)
        self.assertEqual(self.main("trim", cache=cache)[0], 0)

    @unittest.skipIf(os.geteuid() == 0, "root can write anywhere")
    def test_a_read_only_cache_is_off(self):
        self.cache.mkdir()
        self.cache.chmod(0o555)
        self.addCleanup(self.cache.chmod, 0o755)
        self.assertIsNone(bc.cache_dir({"SHOJI_CACHE": str(self.cache)}))

    def test_a_cargo_home_that_cannot_be_written_is_not_handed_out(self):
        self.cache.mkdir()
        with mock.patch.object(os, "access", return_value=False), self.assertRaises(OSError):
            bc.cargo_home(self.cache)

    def test_a_wine_prefix_that_cannot_be_published_is_left_alone(self):
        bin = self.tmp / "bin2"
        bin.mkdir()
        script(bin / "wine", "#!/bin/sh\necho wine-9\n")
        script(bin / "wineserver", "#!/bin/sh\nexit 0\n")
        (self.tmp / "p").mkdir()
        (self.tmp / "p" / "system.reg").write_text("reg\n")
        with mock.patch.dict(os.environ, {"PATH": f"{bin}{os.pathsep}{os.environ['PATH']}"}), self.full(), \
                contextlib.redirect_stderr(io.StringIO()):
            bc.prefix(self.cache, "publish", self.tmp / "p")

    def test_kits_are_still_unpacked_when_the_cache_is_full_or_unwritable(self):
        extract = self.tmp / "extract.sh"
        script(extract, '#!/bin/sh\nmkdir -p "$W/kits/$KITS"\necho kit > "$W/kits/$KITS/f"\n')
        with mock.patch.object(bc, "EXTRACT", extract), contextlib.redirect_stderr(io.StringIO()):
            with self.full():
                bc.kits(self.cache, ["ddk40x"], self.tmp / "w1")
            bc.kits(self.unwritable(), ["ddk40x"], self.tmp / "w2")
            bc.kits(None, ["ddk40x"], self.tmp / "w3")
        for work in ("w1", "w2", "w3"):
            self.assertEqual((self.tmp / work / "kits/ddk40x/f").read_text(), "kit\n")

    def test_a_disabled_cache_runs_cargo_untouched(self):
        target = self.tmp / "off-target"
        env = {**os.environ, "SHOJI_CACHE": "off", "CARGO_TARGET_DIR": str(target)}
        done = subprocess.run([sys.executable, "-I", str(HERE / "buildcache"), "cargo", "build"], env=env,
                              cwd=self.project, capture_output=True, text=True)
        self.assertEqual(done.returncode, 0)
        self.assertEqual(len(self.seen()), 1)  # cargo ran once, and nothing was cached
        self.assertFalse(self.cache.exists())


class CacheTests(Base):
    def test_the_cache_is_off_unless_named_or_configured(self):
        self.assertIsNone(bc.cache_dir({"SHOJI_CACHE": "off", "XDG_CONFIG_HOME": str(self.tmp)}))
        self.assertEqual(bc.cache_dir({"SHOJI_CACHE": "/x"}), pathlib.Path("/x"))
        config = self.tmp / "origami"
        config.mkdir()
        (config / "throwaway-root").write_text(f"{self.tmp}\n")
        self.assertIsNone(bc.cache_dir({"XDG_CONFIG_HOME": str(self.tmp)}))  # no cache pool yet
        (self.tmp / "cache").mkdir()
        self.assertEqual(bc.cache_dir({"XDG_CONFIG_HOME": str(self.tmp)}), self.tmp / "cache" / "shoji")

    def test_tasks_share_one_cargo_home(self):
        self.assertEqual(bc.cargo_home(self.cache), bc.cargo_home(self.cache))
        self.assertTrue(str(bc.cargo_home(self.cache)).startswith(str(self.cache)))

    def test_kits_are_unpacked_once_and_linked_into_each_work_directory(self):
        extract = self.tmp / "extract.sh"
        script(extract, '#!/bin/sh\necho x >> "$COUNT"\nmkdir -p "$W/kits/$KITS"\necho kit > "$W/kits/$KITS/f"\n')
        counted = self.tmp / "count"
        with mock.patch.object(bc, "EXTRACT", extract), mock.patch.dict(os.environ, {"COUNT": str(counted)}):
            for work in ("w1", "w2"):
                bc.kits(self.cache, ["ddk40x", "vc40x"], self.tmp / work)
        self.assertEqual(len(counted.read_text().split()), 2)  # once per kit, not per work directory
        self.assertEqual((self.tmp / "w2/kits/ddk40x/f").read_text(), "kit\n")
        self.assertEqual((self.tmp / "w1/kits/vc40x").resolve(), (self.tmp / "w2/kits/vc40x").resolve())

    def test_a_wine_prefix_is_cloned_per_task_and_task_writes_stay_there(self):
        bin = self.tmp / "bin"
        bin.mkdir()
        script(bin / "wine", "#!/bin/sh\necho wine-9\n")
        script(bin / "wineserver", "#!/bin/sh\nexit 0\n")
        with mock.patch.dict(os.environ, {"PATH": f"{bin}{os.pathsep}{os.environ['PATH']}"}):
            first = self.tmp / "p1"
            first.mkdir()
            (first / "system.reg").write_text("reg\n")
            bc.prefix(self.cache, "publish", first)
            (first / "system.reg").write_text("task one wrote this\n")
            second = self.tmp / "p2"
            second.mkdir()
            bc.prefix(self.cache, "seed", second)
            self.assertEqual((second / "system.reg").read_text(), "reg\n")
            (second / "system.reg").write_text("task two\n")
            third = self.tmp / "p3"
            third.mkdir()
            bc.prefix(self.cache, "seed", third)
            self.assertEqual((third / "system.reg").read_text(), "reg\n")

    def test_trim_drops_idle_entries_then_the_least_recently_used_beyond_the_cap(self):
        def make(kind, key, used, size=0):
            d = self.cache / kind / key
            (d / "payload").mkdir(parents=True)
            (d / "payload" / "f").write_bytes(b"x" * size)
            (d / "last-use").write_text(f"{used}\n")
        day = 86400
        make("cargo-seeds", "old", 1000 - 8 * day)
        make("cargo-seeds", "a", 1000 - 3 * day, 100)
        make("cargo-seeds", "b", 1000 - 2 * day, 100)
        make("cargo-seeds", "c", 1000 - day, 100)
        removed = bc.trim(self.cache, cap=250, idle_days=7, now=1000)
        self.assertEqual(sorted(removed), ["cargo-seeds/a", "cargo-seeds/old"])
        self.assertEqual(sorted(p.name for p in (self.cache / "cargo-seeds").iterdir() if not p.name.startswith(".")), ["b", "c"])


if __name__ == "__main__":
    unittest.main()
