"""Run: python3 -m unittest test_buildcache (from this directory)."""
import contextlib
import errno
import fcntl
import io
import importlib.machinery
import importlib.util
import os
import pathlib
import stat
import subprocess
import sys
import tempfile
import time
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


class NeverFailsABuildTests(Base):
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

    def test_builds_that_need_a_kit_at_once_unpack_it_once(self):
        extract = self.tmp / "extract.sh"
        script(extract, '#!/bin/sh\nsleep 0.5\necho x >> "$COUNT"\nmkdir -p "$W/kits/$KITS"\necho kit > "$W/kits/$KITS/f"\n')
        counted = self.tmp / "count"
        env = {**os.environ, "COUNT": str(counted), "SHOJI_CACHE": str(self.cache)}
        code = "import sys, importlib.machinery as m, importlib.util as u, pathlib\n" \
               f"l = m.SourceFileLoader('bc', {str(HERE / 'buildcache')!r}); b = u.module_from_spec(u.spec_from_loader('bc', l)); l.exec_module(b)\n" \
               f"b.CLONE = {GOOD_CLONE!r}; b.EXTRACT = pathlib.Path({str(extract)!r}); b.kits(pathlib.Path({str(self.cache)!r}), ['ddk40x'], pathlib.Path(sys.argv[1]))\n"
        procs = [subprocess.Popen([sys.executable, "-c", code, str(self.tmp / f"w{n}")], env=env) for n in range(4)]
        self.assertEqual([p.wait() for p in procs], [0] * 4)
        self.assertEqual(len(counted.read_text().split()), 1)
        self.assertTrue(all((self.tmp / f"w{n}/kits/ddk40x/f").is_file() for n in range(4)))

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
        make("prefix", "old", 1000 - 8 * day)
        make("prefix", "a", 1000 - 3 * day, 100)
        make("prefix", "b", 1000 - 2 * day, 100)
        make("prefix", "c", 1000 - day, 100)
        removed = bc.trim(self.cache, cap=250, idle_days=7, now=1000)
        self.assertEqual(sorted(removed), ["prefix/a", "prefix/old"])
        self.assertEqual(sorted(p.name for p in (self.cache / "prefix").iterdir() if not p.name.startswith(".")), ["b", "c"])

    def test_trim_drops_an_idle_unpack_staging_directory_and_keeps_a_fresh_one(self):
        day = 86400
        for name, mtime in (("ddk.unpack-41", 1000 - 8 * day), ("nt4.unpack-42", 1000 - 60)):
            (self.cache / "kits" / name).mkdir(parents=True)
            os.utime(self.cache / "kits" / name, (mtime, mtime))
        bc.trim(self.cache, idle_days=7, now=1000)
        self.assertEqual(sorted(p.name for p in (self.cache / "kits").iterdir()), ["nt4.unpack-42"])


    def fill(self, kind, keys, size=100):
        for n, key in enumerate(keys):
            d = self.cache / kind / key
            (d / "payload").mkdir(parents=True)
            (d / "payload" / "f").write_bytes(b"x" * size)
            (d / "last-use").write_text(f"{int(time.time()) - 1000 + n}\n")

    def names(self, kind):
        return sorted(p.name for p in (self.cache / kind).iterdir() if not p.name.startswith("."))

    def test_publishing_a_wine_prefix_trims_the_store_without_a_build_all_run(self):
        bin = self.tmp / "bin"
        bin.mkdir()
        script(bin / "wine", "#!/bin/sh\necho wine-9\n")
        script(bin / "wineserver", "#!/bin/sh\nexit 0\n")
        self.fill("prefix", ["a", "b"])
        (self.tmp / "p").mkdir()
        (self.tmp / "p" / "system.reg").write_text("x" * 100)
        with mock.patch.dict(os.environ, {"PATH": f"{bin}{os.pathsep}{os.environ['PATH']}", "SHOJI_CACHE": str(self.cache)}), \
                mock.patch.object(bc, "CAP_BYTES", 250):
            self.assertEqual(bc.main(["prefix", "publish", str(self.tmp / "p")]), 0)
        self.assertEqual(len(self.names("prefix")), 2)
        self.assertNotIn("a", self.names("prefix"))

    def test_unpacking_a_kit_trims_the_store(self):
        extract = self.tmp / "extract.sh"
        script(extract, '#!/bin/sh\nmkdir -p "$W/kits/$KITS"\nhead -c 100 /dev/zero > "$W/kits/$KITS/f"\n')
        self.fill("kits", ["a", "b"])
        with mock.patch.object(bc, "EXTRACT", extract), mock.patch.object(bc, "CAP_BYTES", 250):
            bc.kits(self.cache, ["ddk40x"], self.tmp / "w")
        self.assertEqual(len(self.names("kits")), 2)
        self.assertNotIn("a", self.names("kits"))


class CargoHomeBoundTests(Base):
    def home(self, crates=4, extracted=1000, crate_size=100):
        """A cargo home with crates .crate files (the first the oldest) and one extraction of extracted bytes."""
        home = bc.cargo_home(self.cache)
        reg = home / "registry"
        (reg / "cache" / "idx").mkdir(parents=True)
        (reg / "src" / "idx" / "c-1").mkdir(parents=True)
        (reg / "src" / "idx" / "c-1" / "lib.rs").write_bytes(b"x" * extracted)
        for n in range(crates):
            crate = reg / "cache" / "idx" / f"c{n}.crate"
            crate.write_bytes(b"x" * crate_size)
            os.utime(crate, (1000 + n, 1000 + n))
        return home

    def test_over_the_cap_the_extractions_go_before_any_download(self):
        home = self.home()
        bc.trim_cargo_home(self.cache, cap=500)
        self.assertFalse((home / "registry" / "src").exists())
        self.assertEqual(len(list((home / "registry" / "cache" / "idx").iterdir())), 4)

    def test_still_over_the_cap_the_oldest_downloads_go_next(self):
        home = self.home()
        bc.trim_cargo_home(self.cache, cap=250)
        left = sorted(p.name for p in (home / "registry" / "cache" / "idx").iterdir())
        self.assertEqual(left, ["c2.crate", "c3.crate"])

    def test_under_the_cap_nothing_is_removed(self):
        home = self.home()
        bc.trim_cargo_home(self.cache, cap=10_000)
        self.assertTrue((home / "registry" / "src" / "idx" / "c-1" / "lib.rs").exists())

    def test_a_build_using_the_home_keeps_its_extractions(self):
        home = self.home()
        with open(home.parent / "users.lock", "w") as build:
            fcntl.flock(build, fcntl.LOCK_SH)
            bc.trim_cargo_home(self.cache, cap=250)
        self.assertTrue((home / "registry" / "src").exists())
        self.assertEqual(len(list((home / "registry" / "cache" / "idx").iterdir())), 4)

    def test_handing_out_the_home_and_the_trim_command_both_enforce_the_cap(self):
        home = self.home()
        with mock.patch.object(bc, "CARGO_HOME_CAP", 500):
            bc.cargo_home(self.cache)
            self.assertFalse((home / "registry" / "src").exists())
            (home / "registry" / "src").mkdir()
            (home / "registry" / "src" / "big").write_bytes(b"x" * 1000)
            with mock.patch.dict(os.environ, {"SHOJI_CACHE": str(self.cache)}):
                self.assertEqual(bc.main(["cargo-trim"]), 0)
            self.assertFalse((home / "registry" / "src").exists())


class SharedTargetTests(Base):
    def setUp(self):
        super().setUp()
        self.lock = self.tmp / "Cargo.lock"
        self.lock.write_text("lock one\n")
        bin = self.tmp / "bin"
        bin.mkdir()
        script(bin / "rustc", '#!/bin/sh\necho "rustc 1.0 $RUSTC_ID"\n')
        patch = mock.patch.dict(os.environ, {"PATH": f"{bin}{os.pathsep}{os.environ['PATH']}", "RUSTC_ID": "a"})
        patch.start()
        self.addCleanup(patch.stop)

    def share(self, name="target-nt-x", profile="release", triple="mipsel-nt-coff", environ=None):
        return bc.shared_target(self.cache, f"/w/{name}", self.lock, profile, triple, environ or {})

    def test_the_key_changes_with_each_thing_a_target_depends_on(self):
        base = ("target-nt", "lock", "rustc 1", "release", "mipsel-nt-coff", ["RUSTFLAGS=-Ca"])
        self.assertEqual(bc.target_key(*base), bc.target_key(*base))
        for i, other in enumerate(("target-host", "lock 2", "rustc 2", "debug", "x86_64", ["RUSTFLAGS=-Cb"])):
            changed = list(base)
            changed[i] = other
            self.assertNotEqual(bc.target_key(*base), bc.target_key(*changed), i)

    def test_work_trees_of_one_lock_and_toolchain_share_a_target_and_others_do_not(self):
        first, lock = self.share()
        self.assertEqual(self.share()[0], first)
        self.assertTrue(first.is_dir() and str(first).startswith(str(self.cache / "cargo-targets")))
        self.assertNotEqual(self.share("target-nt-y")[0], first)
        self.assertNotEqual(self.share(profile="debug")[0], first)
        self.assertNotEqual(self.share(environ={"RUSTFLAGS": "-Zx"})[0], first)
        self.lock.write_text("lock two\n")
        self.assertNotEqual(self.share()[0], first)
        with mock.patch.dict(os.environ, {"RUSTC_ID": "b"}):
            self.assertNotEqual(self.share()[0], first)

    def test_a_shared_target_and_its_key_directory_are_tagged_as_caches(self):
        target, _ = self.share()
        for tagged in (target, target.parent):
            lines = (tagged / "CACHEDIR.TAG").read_text().splitlines()
            self.assertEqual(lines[0], "Signature: 8a477f597d28d172789f06886806bc55")

    def test_no_lock_file_or_toolchain_means_no_shared_target(self):
        self.lock.unlink()
        self.assertIsNone(self.share())
        self.assertFalse(self.cache.exists())

    def test_the_tag_command_marks_a_work_tree(self):
        work = self.tmp / "work"
        work.mkdir()
        with mock.patch.dict(os.environ, {"SHOJI_CACHE": "off"}):
            self.assertEqual(bc.main(["tag", str(work)]), 0)
        self.assertTrue((work / "CACHEDIR.TAG").read_text().startswith("Signature: 8a477f597d28d172789f06886806bc55\n"))

    def keys(self, count, start=0):
        """Make count targets under distinct locks, each used one second after the last."""
        for n in range(start, start + count):
            before = set((self.cache / "cargo-targets").glob("*")) if self.cache.exists() else set()
            self.lock.write_text(f"lock {n}\n")
            self.share()
            (key,) = {p for p in (self.cache / "cargo-targets").glob("*") if not p.name.startswith(".")} - before
            (key / "last-use").write_text(f"{1000 + n}\n")
            yield key

    def test_a_new_key_retires_all_but_the_most_recently_used(self):
        with mock.patch.object(bc, "MAX_TARGETS", 3):
            made = []
            for key in self.keys(5):
                made.append(key)
        kept = {p.name for p in (self.cache / "cargo-targets").iterdir() if not p.name.startswith(".")}
        self.assertEqual(kept, {k.name for k in made[-3:]})

    def test_a_target_in_use_is_not_retired(self):
        old = next(self.keys(1))
        busy = open(self.cache / "cargo-targets" / ".locks" / f"{old.name}.lock", "w")
        fcntl.flock(busy, fcntl.LOCK_EX)
        self.addCleanup(busy.close)
        for _ in self.keys(3, start=1):
            pass
        (old / "last-use").write_text("1\n")
        removed = bc.trim_targets(self.cache, keep=1)
        self.assertEqual(len(removed), 2)  # the other old ones
        self.assertNotIn(old.name, removed)
        self.assertTrue(old.exists())

    def test_trim_drops_the_store_old_builds_seeded_from(self):
        (self.cache / "cargo-seeds" / "k" / "payload").mkdir(parents=True)
        (self.cache / "kits").mkdir()
        with mock.patch.dict(os.environ, {"SHOJI_CACHE": str(self.cache)}):
            bc.main(["trim"])
        self.assertFalse((self.cache / "cargo-seeds").exists())
        self.assertTrue((self.cache / "kits").exists())

    def test_the_shell_helper_judges_by_content_with_or_without_the_cache(self):
        for cache in (str(self.cache), ""):
            done = subprocess.run(["sh", "-c", f'. {HERE.parent / "toolchain" / "shared-target.sh"}; shared_target {self.tmp}/t {self.lock} release t; '
                                   'echo "$CARGO_BUILD_FINGERPRINT $CARGO_UNSTABLE_CHECKSUM_FRESHNESS"'],
                                  env={**os.environ, "SHOJI_CACHE": cache}, capture_output=True, text=True)
            self.assertEqual(done.stdout.split(), ["content", "true"], done.stderr)

    def test_the_shell_helper_links_the_target_and_holds_its_lock(self):
        helper = self.tmp / "shared-target.sh"
        helper.write_text((HERE.parent / "toolchain" / "shared-target.sh").read_text().replace("/src/tools/buildcache", str(HERE)))
        work = self.tmp / "w"
        work.mkdir()
        (work / "target-nt-x").mkdir()  # a directory an older run left
        env = {**os.environ, "SHOJI_CACHE": str(self.cache)}
        done = subprocess.run(["sh", "-c", f'. {helper}; shared_target {work}/target-nt-x {self.lock} release t; '
                               f'echo "$CARGO_TARGET_DIR"; readlink {work}/target-nt-x; flock -n 9 || echo held'],
                              env=env, capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        shown, linked, *rest = done.stdout.split()
        self.assertEqual(shown, f"{work}/target-nt-x")
        self.assertEqual(pathlib.Path(linked), self.share("target-nt-x", triple="t")[0])
        self.assertEqual(rest, [])  # flock 9 succeeded in the shell that took it
        # while a script that took the target runs, its lock is held
        first = subprocess.Popen(["sh", "-c", f'. {helper}; shared_target {work}/target-nt-x {self.lock} release t; echo ready; read x'],
                                 env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        self.addCleanup(first.stdout.close)
        self.addCleanup(first.wait)
        self.assertEqual(first.stdout.readline().strip(), "ready")
        lockfile = next((self.cache / "cargo-targets" / ".locks").glob("*.lock"))
        with open(lockfile, "w") as probe, self.assertRaises(BlockingIOError):
            fcntl.flock(probe, fcntl.LOCK_EX | fcntl.LOCK_NB)
        first.stdin.close()


class UnitsTests(Base):
    """The std and host units of a cargo target, kept for the next target of the same build."""

    def setUp(self):
        super().setUp()
        bin = self.tmp / "bin"
        bin.mkdir()
        script(bin / "rustc", '#!/bin/sh\necho "rustc 1.0"\n')
        patch = mock.patch.dict(os.environ, {"PATH": f"{bin}{os.pathsep}{os.environ['PATH']}"})
        patch.start()
        self.addCleanup(patch.stop)
        self.ws = self.tmp / "ws"
        self.ws.mkdir()
        (self.ws / "Cargo.toml").write_text("[workspace]\n[profile.release]\nopt-level = 2\n")
        (self.ws / "Cargo.lock").write_text("lock one\n")
        (self.ws / "mips.json").write_text("{}")
        self.cwd = mock.patch("os.getcwd", return_value=str(self.ws))
        self.cwd.start()
        self.addCleanup(self.cwd.stop)

    def target(self, name, units=True):
        """A target dir as cargo's build directory leaves it: std units, a host build script, a crate of the workspace."""
        t = self.tmp / name
        if units:
            for rel in ("mips/release/build/core/h1", "mips/release/build/compiler_builtins/h2", "release/build/compiler_builtins/h3",
                        "release/build/bindgen/h4", "mips/release/build/mycrate/h5"):
                (t / rel / "out").mkdir(parents=True)
                (t / rel / "out" / "x").write_text(rel)
        return t

    def run_units(self, action, target, environ=None):
        with mock.patch.dict(os.environ, environ or {}):
            bc.units(self.cache, action, str(target), str(self.ws / "mips.json"), "release", "core")

    def test_a_target_gets_the_std_and_host_units_of_an_earlier_one_and_not_its_workspace_crates(self):
        self.run_units("keep", self.target("a"))
        fresh = self.target("b", units=False)
        self.run_units("seed", fresh)
        have = sorted(str(p.relative_to(fresh)) for p in fresh.glob("**/build/*/*"))
        self.assertEqual(have, ["mips/release/build/compiler_builtins/h2", "mips/release/build/core/h1", "release/build/bindgen/h4", "release/build/compiler_builtins/h3"])
        self.assertEqual((fresh / "mips/release/build/core/h1/out/x").read_text(), "mips/release/build/core/h1")

    def test_units_a_target_already_has_are_left_as_they_are(self):
        self.run_units("keep", self.target("a"))
        fresh = self.target("b", units=False)
        (fresh / "mips/release/build/core/h1/out").mkdir(parents=True)
        (fresh / "mips/release/build/core/h1/out/x").write_text("newer")
        self.run_units("seed", fresh)
        self.assertEqual((fresh / "mips/release/build/core/h1/out/x").read_text(), "newer")

    def test_the_std_units_follow_the_flags_spec_and_profile_but_not_the_lock_file_and_the_host_units_follow_the_lock_file(self):
        base = bc.unit_keys(str(self.ws / "mips.json"), "release", "core", {})
        self.assertEqual(base, bc.unit_keys(str(self.ws / "mips.json"), "release", "core", {"CARGO_TARGET_DIR": "/elsewhere", "CARGO_BUILD_JOBS": "3", "PATH": "x"}))
        for what, keys in (("RUSTFLAGS", bc.unit_keys(str(self.ws / "mips.json"), "release", "core", {"RUSTFLAGS": "-Zx"})),
                           ("profile flag", bc.unit_keys(str(self.ws / "mips.json"), "release", "core", {"CARGO_PROFILE_RELEASE_CODEGEN_UNITS": "10000"})),
                           ("profile", bc.unit_keys(str(self.ws / "mips.json"), "debug", "core", {})),
                           ("crates", bc.unit_keys(str(self.ws / "mips.json"), "release", "core,alloc", {}))):
            self.assertNotEqual(keys[0], base[0], what)
        (self.ws / "mips.json").write_text('{"a": 1}')
        self.assertNotEqual(bc.unit_keys(str(self.ws / "mips.json"), "release", "core", {})[0], base[0])
        (self.ws / "mips.json").write_text("{}")
        (self.ws / "Cargo.lock").write_text("lock two\n")
        again = bc.unit_keys(str(self.ws / "mips.json"), "release", "core", {})
        self.assertEqual((again[0], again[1] != base[1]), (base[0], True))
        (self.ws / "Cargo.toml").write_text("[workspace]\n[profile.release]\nopt-level = 2\n[profile.firmware]\ninherits = \"release\"\n# a comment\n")
        self.assertEqual(bc.unit_keys(str(self.ws / "mips.json"), "release", "core", {}), again)   # another profile, and a comment, change nothing
        self.assertNotEqual(bc.unit_keys(str(self.ws / "mips.json"), "firmware", "core", {})[0], base[0])
        (self.ws / "Cargo.toml").write_text("[workspace]\n[profile.release]\nopt-level = 3\n")
        self.assertNotEqual(bc.unit_keys(str(self.ws / "mips.json"), "release", "core", {})[0], base[0])

    def test_a_build_that_compiled_no_std_keeps_none(self):
        t = self.target("a", units=False)
        (t / "release/build/bindgen/h4/out").mkdir(parents=True)
        self.run_units("keep", t)
        self.assertFalse((self.cache / bc.STD).exists())
        self.assertTrue((self.cache / bc.HOST).exists())

    def test_a_clone_that_fails_adds_nothing(self):
        self.run_units("keep", self.target("a"))
        fresh = self.target("b", units=False)
        with mock.patch.object(bc, "CLONE", ["false"]):
            self.run_units("seed", fresh)
        self.assertEqual(list(fresh.glob("**/build/*/*")) if fresh.exists() else [], [])

    def test_the_units_command_never_fails_a_build(self):
        with mock.patch.dict(os.environ, {"SHOJI_CACHE": str(self.cache)}):
            self.assertEqual(bc.main(["units", "keep", str(self.target("a")), str(self.ws / "mips.json"), "release", "core"]), 0)
            self.assertEqual(bc.main(["units", "seed", str(self.tmp / "b"), str(self.ws / "mips.json"), "release", "core"]), 0)
        self.assertTrue((self.tmp / "b/mips/release/build/core/h1").is_dir())


if __name__ == "__main__":
    unittest.main()
