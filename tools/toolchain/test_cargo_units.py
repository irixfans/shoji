"""The cargo shim reuses -Zbuild-std crates between builds, and cargo-outputs.py lists only the rlibs a build used
(python3 -I tools/toolchain/test_cargo_units.py). The last test runs a real build-std build and skips outside the toolchain image."""
import importlib.machinery
import importlib.util
import json
import os
import pathlib
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
SHIM = HERE / "shim" / "cargo"
BUILDCACHE = HERE.parent / "buildcache" / "buildcache"
_l = importlib.machinery.SourceFileLoader("cargo_shim", str(SHIM))
shim = importlib.util.module_from_spec(importlib.util.spec_from_loader("cargo_shim", _l))
_l.exec_module(shim)
_r = importlib.machinery.SourceFileLoader("cargo_outputs", str(HERE / "cargo-outputs.py"))
rl = importlib.util.module_from_spec(importlib.util.spec_from_loader("cargo_outputs", _r))
_r.exec_module(rl)


def script(path, text):
    path.write_text(text)
    path.chmod(path.stat().st_mode | stat.S_IXUSR)


class RlibsTests(unittest.TestCase):
    def messages(self, *files, reason="compiler-artifact"):
        return [json.dumps({"reason": reason, "filenames": list(files)}), "not json", json.dumps(["list"])]

    def test_only_the_rlibs_of_the_build_under_the_triples_directory_are_listed(self):
        t = "/w/target/mips"
        got = rl.rlibs(self.messages(t + "/release/build/core/h/out/libcore-h.rlib", t + "/release/build/core/h/out/libcore-h.rmeta",
                                     "/w/target/release/build/x/h/out/libhost-h.rlib", "/w/target/mipsel/release/libother.rlib")
                       + self.messages(t + "/release/build/a/h/out/liba-h.rlib", reason="build-script-executed"), t)
        self.assertEqual(got, [t + "/release/build/core/h/out/libcore-h.rlib"])

    def test_an_rlib_an_earlier_build_left_in_the_target_is_not_listed(self):
        with tempfile.TemporaryDirectory() as tmp:
            tdir = pathlib.Path(tmp) / "target" / "mips" / "release" / "build"
            for crate in ("old", "new"):
                (tdir / crate / "h" / "out").mkdir(parents=True)
                (tdir / crate / "h" / "out" / f"lib{crate}-h.rlib").write_bytes(b"")
            used = str(tdir / "new" / "h" / "out" / "libnew-h.rlib")
            self.assertEqual(rl.rlibs(self.messages(used), str(pathlib.Path(tmp) / "target" / "mips")), [used])

    def test_a_linked_target_directory_matches_by_its_real_path(self):
        with tempfile.TemporaryDirectory() as tmp:
            real = pathlib.Path(tmp) / "real"
            real.mkdir()
            (pathlib.Path(tmp) / "link").symlink_to(real)
            lib = str(real / "mips" / "release" / "libx-h.rlib")
            self.assertEqual(rl.rlibs(self.messages(lib), str(pathlib.Path(tmp) / "link" / "mips")), [lib])


class DefsTests(unittest.TestCase):
    def test_the_def_files_of_every_build_script_that_ran_are_copied_even_when_cargo_found_its_output_fresh(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = pathlib.Path(tmp) / "build" / "nt-bindings" / "h" / "out"
            out.mkdir(parents=True)
            (out / "ndis.def").write_text("NAME ndis.sys\n")
            (out / "ndis.rs").write_text("not a def")
            lines = [json.dumps({"reason": "build-script-executed", "package_id": "nt-bindings", "out_dir": str(out)}),
                     json.dumps({"reason": "build-script-executed", "out_dir": str(pathlib.Path(tmp) / "gone")})]
            dest = pathlib.Path(tmp) / "work" / "out"
            self.assertEqual(rl.defs(lines, str(dest)), ["ndis.def"])
            self.assertEqual(sorted(p.name for p in dest.iterdir()), ["ndis.def"])
            self.assertEqual((dest / "ndis.def").read_text(), "NAME ndis.sys\n")


class ParseTests(unittest.TestCase):
    def test_a_build_std_call_gives_its_target_directory_spec_profile_and_crates(self):
        env = {"CARGO_TARGET_DIR": "/t"}
        self.assertEqual(shim.parse(["rustc", "-p", "x", "--release", "--target", "a.json", "-Zbuild-std=core,alloc", "--", "--emit", "obj"], env),
                         ("/t", "a.json", "release", "core,alloc"))
        self.assertEqual(shim.parse(["build", "--profile", "firmware", "--target=b.json", "-Z", "build-std=core", "--target-dir", "/o"], {}),
                         ("/o", "b.json", "firmware", "core"))
        self.assertEqual(shim.parse(["build", "--profile=dev", "--target", "c.json", "-Zbuild-std"], env), ("/t", "c.json", "debug", ""))

    def test_a_call_without_build_std_or_a_target_or_a_target_directory_is_left_alone(self):
        env = {"CARGO_TARGET_DIR": "/t"}
        self.assertIsNone(shim.parse(["test", "-p", "x"], env))
        self.assertIsNone(shim.parse(["build", "--target", "a.json"], env))
        self.assertIsNone(shim.parse(["build", "-Zbuild-std=core"], env))
        self.assertIsNone(shim.parse(["build", "--target", "a.json", "-Zbuild-std=core"], {}))
        self.assertIsNone(shim.parse(["rustc", "--target", "a.json", "--", "-Zbuild-std=core"], env))


class ShimTests(unittest.TestCase):
    """The shim in front of a stand-in cargo that records what the target directory held when it ran."""

    def setUp(self):
        self.tmp = pathlib.Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)
        bin = self.tmp / "bin"
        bin.mkdir()
        script(bin / "rustc", '#!/bin/sh\necho "rustc 1.0"\n')
        # a build-std build writes the units core and a host build script, as cargo's build directory holds them
        script(bin / "cargo", '#!/bin/sh\nls "$CARGO_TARGET_DIR"/*/release/build/core 2>/dev/null >> "$LOG"; echo "args $*" >> "$LOG"\n'
               '[ -e "$CARGO_TARGET_DIR/mips/release/build/core/h1" ] || { mkdir -p "$CARGO_TARGET_DIR/mips/release/build/core/h1/out" "$CARGO_TARGET_DIR/release/build/bs/h2"; echo made >> "$LOG"; }\n'
               'echo "fingerprint $CARGO_BUILD_FINGERPRINT" >> "$LOG"\nexit ${CARGO_RC:-0}\n')
        self.work = self.tmp / "ws"
        (self.work / "t").mkdir(parents=True)
        (self.work / "Cargo.toml").write_text('[workspace]\n[profile.release]\nopt-level = 2\n')
        (self.work / "Cargo.lock").write_text("lock\n")
        self.log = self.tmp / "log"
        self.env = {**os.environ, "PATH": f"{SHIM.parent}{os.pathsep}{bin}{os.pathsep}{os.environ['PATH']}", "SHOJI_CACHE": str(self.tmp / "cache"),
                    "LOG": str(self.log)}
        self.env.pop("CARGO_TARGET_DIR", None)

    def cargo(self, target, *args, rc=0, **env):
        env = {**self.env, "CARGO_TARGET_DIR": str(target), "CARGO_RC": str(rc), **env}
        self.log.write_text("")
        done = subprocess.run(["cargo", *args], cwd=self.work, env=env, capture_output=True, text=True)
        return done.returncode, self.log.read_text().split("\n")

    def build(self, target, **kw):
        return self.cargo(target, "rustc", "--release", "--target", "t/mips.json", "-Zbuild-std=core", **kw)

    def test_a_second_target_starts_with_the_units_the_first_build_compiled(self):
        (self.work / "t" / "mips.json").write_text("{}")
        rc, first = self.build(self.tmp / "t1")
        self.assertEqual((rc, "made" in first), (0, True))
        rc, second = self.build(self.tmp / "t2")
        self.assertEqual(rc, 0)
        self.assertNotIn("made", second)                      # cargo found core and the host unit already there
        self.assertIn("h1", second)
        self.assertTrue((self.tmp / "t2" / "release" / "build" / "bs" / "h2").is_dir())
        self.assertIn("fingerprint content", second)

    def test_a_different_flag_or_target_spec_or_profile_does_not_get_the_units(self):
        (self.work / "t" / "mips.json").write_text("{}")
        self.build(self.tmp / "t1")
        _, other = self.build(self.tmp / "t2", RUSTFLAGS="-Zx")
        self.assertIn("made", other)
        (self.work / "t" / "mips.json").write_text('{"x": 1}')
        _, other = self.build(self.tmp / "t3")
        self.assertIn("made", other)
        _, other = self.cargo(self.tmp / "t4", "rustc", "--target", "t/mips.json", "-Zbuild-std=core")
        self.assertIn("made", other)

    def test_a_failed_build_keeps_nothing(self):
        (self.work / "t" / "mips.json").write_text("{}")
        rc, _ = self.build(self.tmp / "t1", rc=3)
        self.assertEqual(rc, 3)
        _, second = self.build(self.tmp / "t2")
        self.assertIn("made", second)

    def test_other_calls_and_a_missing_cache_run_cargo_as_it_is(self):
        rc, log = self.cargo(self.tmp / "t1", "test", "-p", "x")
        self.assertEqual((rc, "args test -p x" in log, "fingerprint " in " ".join(log)), (0, True, True))
        self.assertFalse((self.tmp / "cache").exists())
        (self.work / "t" / "mips.json").write_text("{}")
        self.env.pop("SHOJI_CACHE")
        rc, log = self.build(self.tmp / "t2")
        self.assertEqual(rc, 0)
        self.assertIn("fingerprint ", log)
        self.assertFalse((self.tmp / "cache").exists())


@unittest.skipUnless(shutil.which("cargo") and shutil.which("rustc"), "no cargo")
class RealBuildStdTests(unittest.TestCase):
    def test_a_second_target_compiles_neither_core_nor_the_build_scripts_crates(self):
        sysroot = subprocess.run(["rustc", "--print", "sysroot"], capture_output=True, text=True).stdout.strip()
        if not pathlib.Path(sysroot, "lib", "rustlib", "src", "rust", "library").is_dir():
            self.skipTest("no rust-src")
        tmp = pathlib.Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        # the cache keeps units only by reflink, which ext4 and tmpfs lack
        (tmp / "probe").write_text("")
        if subprocess.run(["cp", "--reflink=always", str(tmp / "probe"), str(tmp / "probe2")], capture_output=True).returncode:
            self.skipTest(f"{tmp} cannot reflink")
        crate = tmp / "crate"
        (crate / "src").mkdir(parents=True)
        (crate / "Cargo.toml").write_text('[package]\nname = "probe"\nversion = "0.0.0"\nedition = "2021"\n[profile.release]\npanic = "abort"\n')
        (crate / "Cargo.lock").write_text('version = 4\n\n[[package]]\nname = "probe"\nversion = "0.0.0"\n')
        (crate / "src" / "lib.rs").write_text("#![no_std]\npub fn f() -> u32 { 7 }\n")
        shutil.copy(HERE / "mipsel-nt-coff.json", crate / "t.json")
        env = {**os.environ, "SHOJI_CACHE": str(tmp / "cache"), "PATH": f"{SHIM.parent}{os.pathsep}{os.environ['PATH']}"}

        def build(target):
            run = subprocess.run(["cargo", "build", "--release", "--target", "t.json", "-Zbuild-std=core", "-Zjson-target-spec"], cwd=crate,
                                 env={**env, "CARGO_TARGET_DIR": str(target)}, capture_output=True, text=True)
            self.assertEqual(run.returncode, 0, run.stderr[-2000:])
            return run.stderr
        self.assertIn("Compiling core", build(tmp / "t1"))
        second = build(tmp / "t2")
        self.assertNotIn("Compiling core", second)
        self.assertIn("Compiling probe", second)


if __name__ == "__main__":
    unittest.main()
