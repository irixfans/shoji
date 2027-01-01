"""stage-build against a fake checkout and a fake `ctr` that runs the build scripts on the host."""
import os
import pathlib
import re
import shutil
import subprocess
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
STAGE = HERE / "stage-build"
# the files stage-build copies from WORK/out, less the ones the HAL, envtest and os_type builds write
OUTPUTS = sorted(p for p in set(re.findall(r'"\$work/out/([^"]+)"', STAGE.read_text()))
                 if p != "hal/hal.dll" and not p.startswith(("envtest/", "os-type-nt/")))

CTR = r'''#!/bin/bash
# fake ctr: WORK cmd...; /w/ and /src/ in the command point at the fake work directory and checkout
work=$1; shift
args=()
for a in "$@"; do a=${a//\/w\//$work/}; args+=("${a//\/src\//$SRC/}"); done
exec env W="$work" "${args[@]}"
'''
# writes OUTPUTS (as GEN) except the names in SKIP, then fails when FAIL is set
DRIVER = r'''#!/bin/sh
for f in $OUTPUTS; do
  case " $SKIP " in *" $f "*) continue ;; esac
  mkdir -p "$W/out/$(dirname "$f")"; echo "$GEN" > "$W/out/$f"
done
[ -z "${FAIL:-}" ] || { echo "error: could not compile mgras" >&2; exit 1; }
'''
HAL = r'''#!/bin/sh
[ -z "${HALFAIL:-}" ] || { echo "error: hal" >&2; exit 1; }
mkdir -p "$W/out/hal"; echo "$GEN" > "$W/out/hal/hal.dll"
'''
ENVTEST = r'''#!/bin/sh
mkdir -p "$W/out/envtest"; for f in envtest.exe; do echo "$GEN" > "$W/out/envtest/$f"; done
'''
OSTYPE = r'''#!/bin/sh
[ -z "${OSTYPEFAIL:-}" ] || { echo "error: os_type" >&2; exit 1; }
mkdir -p "$W/out/os-type-nt"; echo "$GEN" > "$W/out/os-type-nt/os_type.exe"
'''


class StageBuild(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        t = pathlib.Path(self.tmp.name)
        self.src, self.work, self.build = t / "src", t / "work", t / "build"
        for rel, text in (("tools/toolchain/ctr", CTR), ("tools/buildcache/buildcache", "pass\n"),
                          ("tools/bootcheck/envtest/build.sh", ENVTEST), ("tools/os-type-nt/build.sh", OSTYPE), ("drivers/aaa/build.sh", DRIVER),
                          ("drivers/zzz/build.sh", '#!/bin/sh\ntouch "$W/zzz-ran"\n')):
            self.put(rel, text)
        for port in ("ip27", "ip35", "ip30", "ip22", "ip32"):
            self.put(port + "/build.sh", HAL)
        shutil.copy(STAGE, self.src / "tools/bootcheck/stage-build")
        (self.work / "kits").mkdir(parents=True)

    def tearDown(self):
        self.tmp.cleanup()

    def put(self, rel, text):
        p = self.src / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)
        p.chmod(0o755)

    def stage(self, gen, **env):
        e = dict(os.environ, SRC=str(self.src), GEN=gen, OUTPUTS=" ".join(OUTPUTS), **env)
        return subprocess.run(["bash", str(self.src / "tools/bootcheck/stage-build"), str(self.work), str(self.build)],
                              env=e, capture_output=True, text=True)

    def staged(self, name):
        p = self.build / "drivers" / name
        return p.read_text().strip() if p.exists() else None

    def test_a_good_build_stages_the_new_outputs(self):
        self.assertEqual(self.stage("old").returncode, 0)
        r = self.stage("new")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(self.staged("mgras.sys"), "new")
        self.assertEqual((self.build / "hals/ip27.dll").read_text().strip(), "new")

    def test_os_type_is_staged_beside_the_other_test_programs(self):
        r = self.stage("new")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual((self.build / "tests/os_type.exe").read_text().strip(), "new")
        self.assertEqual((self.build / "tests/envtest.exe").read_text().strip(), "new")
        self.assertEqual(sorted(p.name for p in (self.build / "tests").glob("*.exe") if p.name in ("autochk.exe", "osmode.exe")), [], "a stock Microsoft file name")

    def test_the_drivers_the_new_checks_install_are_staged(self):
        r = self.stage("new")
        self.assertEqual(r.returncode, 0, r.stderr)
        for name in ("sccser.sys", "ice1724.sys", "ice1724.dll", "usbehci.sys", "gr2.sys", "gr2.dll", "gr2gl.dll", "konagl.dll", "odsygl.dll", "rad4disp.dll",
                     "newport-bench.dll", "newport-bench.sys", "newptgl-bench.dll", "crime-bench.dll", "crime-bench.sys", "crimegl-bench.dll", "macenet-bench.sys"):
            self.assertEqual(self.staged(name), "new", name)

    def test_a_failed_os_type_build_stops_the_stage(self):
        r = self.stage("new", OSTYPEFAIL="1")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("the os_type build failed, see %s/os-type.log" % self.build, r.stderr)

    def test_a_failed_driver_build_stops_the_stage_and_leaves_no_old_driver(self):
        self.assertEqual(self.stage("old").returncode, 0)
        r = self.stage("new", FAIL="1", SKIP="mgras.sys")
        self.assertNotEqual(r.returncode, 0)
        self.assertIsNone(self.staged("mgras.sys"))

    def test_a_driver_that_fails_after_writing_its_outputs_stops_the_loop(self):
        self.assertEqual(self.stage("old").returncode, 0)
        (self.work / "zzz-ran").unlink()
        r = self.stage("new", FAIL="1")
        self.assertNotEqual(r.returncode, 0)
        self.assertFalse((self.work / "zzz-ran").exists(), "a later driver build ran after the failure")
        self.assertIn("a driver build failed, see %s/drivers.log" % self.build, r.stderr)
        self.assertIn("could not compile", (self.build / "drivers.log").read_text())
        self.assertIsNone(self.staged("mgras.sys"))

    def test_a_build_that_writes_nothing_cannot_stage_the_previous_output(self):
        self.assertEqual(self.stage("old").returncode, 0)
        r = self.stage("new", SKIP="mgras.sys")
        self.assertNotEqual(r.returncode, 0)
        self.assertIsNone(self.staged("mgras.sys"))

    def test_a_failed_hal_build_stops_the_stage_and_leaves_no_old_hal(self):
        self.assertEqual(self.stage("old").returncode, 0)
        r = self.stage("new", HALFAIL="1")
        self.assertNotEqual(r.returncode, 0)
        self.assertFalse((self.build / "hals/ip27.dll").exists())
        self.assertIn("the ip27 HAL build failed, see %s/hal-ip27.log" % self.build, r.stderr)
        self.assertFalse((self.build / "hal-ip35.log").exists(), "an old log was left")
        self.assertFalse((self.build / "drivers.log").exists(), "an old log was left")


class StagedSet(unittest.TestCase):
    """What stage-build copies against what a check installs: the build: names of every manifest, and the files boot takes from BUILD."""

    def test_stage_build_copies_what_the_checks_install_and_nothing_else(self):
        repo = HERE.parent.parent
        copies = [l for l in STAGE.read_text().splitlines() if l.lstrip().startswith(("cp ", '"$work/out/'))]
        staged = {p.rsplit("/", 1)[-1] for l in copies for p in re.findall(r'"\$work/out/([^"$]+)"', l)} - {"hal.dll"}
        used = {n for f in repo.glob("ip*/*/manifest.toml") for n in re.findall(r'"build:([^"]+)"', f.read_text())} - {"hal"}
        boot = "\n".join(l for l in (HERE / "boot").read_text().splitlines() if not l.lstrip().startswith("#"))
        used |= set(re.findall(r"\$BUILD/(?:drivers|tests)/([\w-]+\.(?:sys|dll|exe))", boot))
        used |= set(re.findall(r"""\bbench=["']?([\w-]+\.exe)""", boot))
        used |= {f"{n}.exe" for n in re.findall(r"(?:\breport=|\$\{report:-)(\w+)", boot)}
        used |= {f"{d}-bench.{e}" for d in re.findall(r"bench_display=(\w+)", boot) for e in ("sys", "dll")}
        used |= {f for pair in re.findall(r"install_check \w+ (\S+\.sys) (\S+\.dll)", boot) for f in pair}
        # the Display applet probe installs its driver from BUILD too; the one it builds itself is not staged
        used |= set(re.findall(r'mcopy .*"\$BUILD/drivers/([\w-]+\.sys)"', (repo / "tools/ntsetup/probes/behaviour").read_text()))
        self.assertEqual(sorted(used - staged), [], "installed by a check, not staged")
        self.assertEqual(sorted(staged - used), [], "staged, installed by no check")

    def test_every_hal_a_check_defaults_to_is_built(self):
        boot = (HERE / "boot").read_text()
        ports = re.search(r"for port in (.+); do", STAGE.read_text())[1].split()
        self.assertEqual(set(ports), set(re.findall(r"\$BUILD/hals/(ip\d+)\.dll", boot)))


if __name__ == "__main__":
    unittest.main()
