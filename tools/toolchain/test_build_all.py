"""The ip27prom and ip35prom steps of build-all.sh also link the little-endian free ELF last, and the ip27prom step builds and checks
the free layout as its main build (python3 -I tools/toolchain/test_build_all.py)."""
import itertools
import os
import pathlib
import re
import stat
import subprocess
import tempfile
import time
import unittest

SCRIPT = pathlib.Path(__file__).resolve().parent / "build-all.sh"
LE = "--order le --layout free"
# the little-endian free ELF's directory and file: the IP27's free layout is its main one, the IP35's keeps the -free names
LE_ELF = {"27": ("/w/out/ip27prom-le", "ip27prom-le.elf"), "35": ("/w/out/ip35prom-le-free", "ip35prom-le-free.elf")}


def function_text(name):
    return re.search(r"^%s\(\) \{\n.*?^\}\n" % name, SCRIPT.read_text(), re.S | re.M).group(0)


def run_step(port, fail=None, with_payload=True, step=None):
    """Runs the step function with its tools stubbed; returns (exit code, commands it ran).

    `fail` is a substring: a command containing it fails, as a broken build or check would."""
    step = step or "in_ip%sprom" % port
    funcs = [function_text(name) for name in ("free_link_check", "le_free_link", step)]
    stubs = r"""
cd() { :; }
env() { echo "env $*" >&2; }
python3() { echo "python3 $*" >&2; [ -z "${IP27PROM_ELF:-}${IP27PROM_FREE_ELF:-}" ] || echo "elf ${IP27PROM_ELF:-} ${IP27PROM_FREE_ELF:-}" >&2; case "$*" in *"${FAIL:-@@}"*) return 1 ;; esac; }
sh() { echo "sh $*" >&2; case "$*" in *"${FAIL:-@@}"*) return 1 ;; esac; }
"""
    script = stubs + "".join(funcs) + 'FAIL=%r\n( set -e; %s ); echo "rc $?"\n' % (fail or "@@", step)
    # a payload set or not, as in CI and in a package build: the little-endian commands come last either way
    env = {k: v for k, v in os.environ.items() if not k.endswith("PROM_PAYLOAD")}
    env["IP%sPROM_PAYLOAD" % port] = "/payload" if with_payload else ""
    res = subprocess.run(["bash", "-c", script], capture_output=True, text=True, check=True, env=env)
    return int(res.stdout.split()[-1]), res.stderr.splitlines()


class LittleEndianFreeLink(unittest.TestCase):
    def test_the_little_endian_free_elf_is_built_and_checked_last(self):
        for port, with_payload in itertools.product(("27", "35"), (True, False)):
            with self.subTest(port=port, with_payload=with_payload):
                rc, ran = run_step(port, with_payload=with_payload)
                d, f = LE_ELF[port]
                self.assertEqual(rc, 0)
                self.assertEqual(ran[-2:], [
                    "sh /src/ip%s/prom/build.sh %s %s" % (port, LE, d),
                    "python3 -I /src/tools/pack/freelink.py elf ip%s %s/%s" % (port, d, f),
                ])
                self.assertEqual(len([c for c in ran if LE in c and "--features" not in c]), 1)
                # the ship build (os-type with nt-handover) is linked and checked before it
                ship = "sh /src/ip%s/prom/build.sh %s --features os-type,nt-handover %s-nt" % (port, LE, d)
                self.assertEqual(ran[-4], ship)
                self.assertTrue(ran[-3].startswith("python3 -I /src/tools/pack/freelink.py elf ip%s " % port))

    def test_a_broken_little_endian_build_or_check_fails_the_step(self):
        for port in ("27", "35"):
            for what in ("build.sh %s" % LE, "freelink.py elf"):
                with self.subTest(port=port, fail=what):
                    rc, _ = run_step(port, fail=what)
                    self.assertNotEqual(rc, 0)

    def test_a_broken_big_endian_build_fails_the_step_before_the_little_endian_one_runs(self):
        for port in ("27", "35"):
            with self.subTest(port=port):
                rc, ran = run_step(port, fail="/prom/build.sh /w/out/ip%sprom" % port)
                self.assertNotEqual(rc, 0)
                self.assertFalse([c for c in ran if LE in c])


class Ip27FreeLayoutIsMain(unittest.TestCase):
    ELF = "/w/out/ip27prom/ip27prom.elf"

    def test_the_main_build_takes_no_layout_option_and_nothing_builds_the_sgi_layout(self):
        for with_payload in (True, False):
            with self.subTest(with_payload=with_payload):
                rc, ran = run_step("27", with_payload=with_payload)
                self.assertEqual(rc, 0)
                self.assertIn("sh /src/ip27/prom/build.sh /w/out/ip27prom", ran)
                self.assertFalse([c for c in ran if "--layout sgi" in c or "sgi.elf" in c])

    def test_every_check_of_the_main_build_runs_on_its_elf(self):
        rc, ran = run_step("27")
        self.assertEqual(rc, 0)
        for want in ("python3 -I /src/tools/pack/datamap.py check /payload /src/ip27/prom/data.txt " + self.ELF,
                     "python3 -I /src/tools/pack/freelink.py image ip27 /payload %s /w/out/ip27prom/ip27.free.img /w/out/ip27prom/ip27.free.map" % self.ELF,
                     "python3 -I /src/tools/pack/freelink.py check ip27 /payload /w/out/ip27prom/ip27.free.img /w/out/ip27prom/ip27.free.map " + self.ELF):
            self.assertIn(want, ran)
        # the scenario tests and the packed image's test read the same ELF
        self.assertIn("elf " + self.ELF + " ", ran)
        self.assertIn("elf  " + self.ELF, ran)

    def test_the_free_image_scenarios_run_once_in_the_scenario_test_and_not_again_by_run_py_on_the_same_elf(self):
        rc, ran = run_step("27")
        self.assertEqual(rc, 0)
        self.assertEqual([c for c in ran if "PayloadTests" in c], ["python3 -m unittest -v test_harness.PayloadTests"])
        self.assertEqual([c for c in ran if "run.py" in c and self.ELF in c], [])       # the ship build's own scenarios still run

    def test_without_a_payload_only_the_builds_and_the_unit_tests_run(self):
        rc, ran = run_step("27", with_payload=False)
        self.assertEqual(rc, 0)
        self.assertFalse([c for c in ran if "freelink.py image" in c or "datamap.py" in c or "run.py" in c])

    def test_the_sgi_layout_is_a_reference_step_outside_the_default_set(self):
        text = SCRIPT.read_text()
        for group in ("CHECK", "IMAGES"):
            self.assertNotIn("ip27prom-sgi", re.search(r'^%s="([^"]*)"' % group, text, re.M).group(1).split())
        rc, ran = run_step("27", step="in_ip27prom_sgi")
        self.assertEqual(rc, 0)
        self.assertIn("sh /src/ip27/prom/build.sh --layout sgi /w/out/ip27prom-sgi", ran)
        self.assertIn("python3 -I /src/tools/pack/datamap.py check /payload /src/ip27/prom/data.txt /w/out/ip27prom-sgi/ip27prom-sgi.elf", ran)
        self.assertFalse([c for c in ran if "freelink.py" in c])

    def test_a_broken_sgi_layout_build_fails_its_step(self):
        rc, _ = run_step("27", step="in_ip27prom_sgi", fail="--layout sgi")
        self.assertNotEqual(rc, 0)


# A container engine that runs nothing: `run` finds the work directory and the job in its arguments, leaves files in the job's out/, takes
# FAKE_SLEEP seconds and fails for the jobs FAKE_FAIL names. Every start and end goes to FAKE_LOG.
FAKE_ENGINE = r"""#!/bin/sh
case $1 in image | build) exit 0 ;; esac
prev=
for a in "$@"; do
  case $prev in -v) case $a in *:/w) w=${a%:/w} ;; esac ;; esac
  prev=$a
  job=$a
done
echo "start $job $(date +%s.%N)" >> "$FAKE_LOG"
echo "$*" >> "${FAKE_ARGS:-/dev/null}"
mkdir -p "$w/out" "$w/prefix"
echo big > "$w/prefix/wine-prefix-clone"
echo "$(ls -d "$w"/../*/prefix | wc -l)" >> "$FAKE_LOG.prefixes"
echo "$job" > "$w/out/shared.txt"
echo "$job" > "$w/out/$(echo "$job" | tr ':' '_').txt"
echo "== $job"
sleep "${FAKE_SLEEP:-0.5}"
echo "end $job $(date +%s.%N)" >> "$FAKE_LOG"
case " ${FAKE_FAIL:-} " in *" $job "*) echo "-- $job FAILED"; exit 1 ;; esac
echo "-- $job ok"
"""


class HostJobs(unittest.TestCase):
    """The host side of build-all.sh: jobs in containers of their own, a bounded number at a time."""

    def setUp(self):
        self.tmp = pathlib.Path(tempfile.mkdtemp())
        self.addCleanup(lambda: __import__("shutil").rmtree(self.tmp, ignore_errors=True))
        engine = self.tmp / "engine"
        engine.write_text(FAKE_ENGINE)
        engine.chmod(engine.stat().st_mode | stat.S_IXUSR)
        self.engine, self.log, self.work = engine, self.tmp / "log", self.tmp / "work"

    def build(self, *args, cache=True, **env):
        env = {**{k: v for k, v in os.environ.items() if not k.endswith("PROM_PAYLOAD")}, "CONTAINER_ENGINE": str(self.engine), "FAKE_LOG": str(self.log), "SHOJI_CACHE": str(self.tmp / "cache") if cache else "off",
               "SHOJI_JOBS": "", **env}
        env.pop("SHOJI_NATIVE", None)   # the toolchain image sets it, and the host side is what runs here
        self.log.write_text("")
        pathlib.Path(str(self.log) + ".prefixes").write_text("")
        done = subprocess.run(["bash", str(SCRIPT), "-w", str(self.work), *args], env=env, capture_output=True, text=True, timeout=120)
        return done.returncode, done.stdout + done.stderr

    def spans(self):
        times = {}
        for line in self.log.read_text().splitlines():
            what, job, t = line.split()
            times.setdefault(job, {})[what] = float(t)
        return times

    def most_at_once(self):
        events = sorted([(t["start"], 1) for t in self.spans().values()] + [(t["end"], -1) for t in self.spans().values()])
        now = best = 0
        for _, d in events:
            now += d
            best = max(best, now)
        return best

    def test_jobs_run_together_up_to_the_limit(self):
        rc, out = self.build("-j", "3", "tooling", "host-tests", "firmware", "devarc", "ip24prom", "io6prom")
        self.assertEqual(rc, 0, out)
        self.assertEqual(self.most_at_once(), 3)
        rc, out = self.build("-j", "1", "tooling", "host-tests", "firmware")
        self.assertEqual((rc, self.most_at_once()), (0, 1), out)

    def test_a_failed_job_leaves_the_rest_running_and_fails_the_build(self):
        rc, out = self.build("-j", "2", "tooling", "host-tests", "firmware", FAKE_FAIL="host-tests")
        self.assertEqual(rc, 1)
        self.assertEqual(set(self.spans()), {"tooling", "host-tests", "firmware"})
        self.assertIn("FAILED: host-tests", out)
        self.assertNotIn("all steps ok", out)
        self.assertRegex(out, r"host-tests +FAILED +\d+s")
        self.assertRegex(out, r"tooling +ok +\d+s")

    def test_each_job_has_a_log_of_its_own_and_the_summary_gives_each_wall_time(self):
        rc, out = self.build("-j", "2", "tooling", "firmware", FAKE_SLEEP="1")
        self.assertEqual(rc, 0, out)
        self.assertEqual((self.work / "logs" / "tooling.log").read_text().split(), ["==", "tooling", "--", "tooling", "ok"])
        self.assertIn("all steps ok", out.splitlines()[-1])
        for job in ("tooling", "firmware"):
            self.assertRegex(out, r"%s +ok +[1-9]\d*s" % job)
        self.assertRegex(out, r"wall time \d+s")

    def test_a_rebuild_in_the_same_work_directory_waits_for_its_jobs_not_the_last_builds_finish_marks(self):
        self.assertEqual(self.build("-j", "2", "tooling", "firmware", FAKE_SLEEP="1")[0], 0)
        rc, out = self.build("-j", "2", "tooling", "firmware", FAKE_SLEEP="1")
        self.assertEqual(rc, 0, out)
        for job in ("tooling", "firmware"):
            self.assertRegex(out, r"%s +ok +[1-9]\d*s" % job)

    def test_the_images_of_hals_and_drivers_are_jobs_and_their_outputs_merge_in_order(self):
        rc, out = self.build("-j", "4", "hals", "drivers", FAKE_SLEEP="0.1")
        self.assertEqual(rc, 0, out)
        jobs = set(self.spans())
        self.assertTrue({"hals:ip32", "hals:ip27", "hals:smoke", "drivers:bcm570x", "drivers:bochsvga", "drivers:envtest", "drivers:os-type-nt", "drivers:checks"} <= jobs, jobs)
        self.assertNotIn("hals", jobs)
        # the same name in many jobs' out/ ends as the last job's, as when they ran in turn; nothing else is left behind
        self.assertEqual((self.work / "out" / "shared.txt").read_text().strip(), "drivers:checks")
        self.assertTrue((self.work / "out" / "hals_ip32.txt").exists())
        self.assertFalse((self.work / "jobs").exists())

    def test_a_finished_job_keeps_only_its_output_so_the_work_directory_holds_the_running_jobs_prefixes(self):
        # each job leaves a Wine prefix clone of over 600 MB behind; with 50 jobs the old end-of-run cleanup held 35 GB at once
        rc, out = self.build("-j", "1", "hals", "drivers", FAKE_SLEEP="0.05")
        self.assertEqual(rc, 0, out)
        seen = [int(n) for n in pathlib.Path(str(self.log) + ".prefixes").read_text().split()]
        self.assertGreater(len(seen), 10)
        self.assertEqual(max(seen), 1, "an earlier job's prefix was still on disk when a later job started")

    def test_a_failed_job_keeps_everything_for_its_logs_paths(self):
        rc, out = self.build("-j", "1", "hals", FAKE_FAIL="hals:ip32", FAKE_SLEEP="0.05")
        self.assertEqual(rc, 1)
        self.assertTrue((self.work / "jobs" / "hals_ip32" / "prefix" / "wine-prefix-clone").exists())
        self.assertFalse((self.work / "jobs" / "hals_ip27" / "prefix").exists())

    BENCH = {"IP27PROM_PAYLOAD": "ip27/ip27prom.payload.bin", "IO6PROM_PAYLOAD": "ip27/io6prom.elf", "IP30PROM_PAYLOAD": "ip30/ip30prom.payload.bin",
             "IP35PROM_PAYLOAD": "ip35/ip35prom.payload.bin", "IP24PROM_PAYLOAD": "ip24/ip24prom-5.3revB10.bin",
             "IP32PROM_PAYLOAD": "ip32/prom-unpack"}

    def bench(self, missing=()):
        root = self.tmp / "bench"
        for var, rel in self.BENCH.items():
            if var not in missing:
                (root / rel).parent.mkdir(parents=True, exist_ok=True)
                (root / rel).write_text(var)
        return root

    def mounted(self, **env):
        """The payload variables the job's container got, and the file each is mounted from."""
        args = self.tmp / "args"
        args.write_text("")
        rc, out = self.build("-j", "1", "ip24prom", FAKE_ARGS=str(args), **env)
        self.assertEqual(rc, 0, out)
        line = args.read_text()
        return {var: re.search(r"-v (\S+):\S+:ro -e %s=" % var, line).group(1) for var in self.BENCH if "-e %s=" % var in line}

    def test_each_prom_payload_defaults_to_its_image_on_the_proof_bench(self):
        root = self.bench()
        self.assertEqual(self.mounted(TESTBENCH=str(root)), {var: str(root / rel) for var, rel in self.BENCH.items()})

    def test_a_payload_that_is_set_wins_and_one_set_to_nothing_skips_its_scenarios(self):
        root = self.bench()
        mine = self.tmp / "mine.bin"
        mine.write_text("mine")
        got = self.mounted(TESTBENCH=str(root), IP35PROM_PAYLOAD=str(mine), IP30PROM_PAYLOAD="")
        want = {var: str(root / rel) for var, rel in self.BENCH.items() if var not in ("IP35PROM_PAYLOAD", "IP30PROM_PAYLOAD")}
        self.assertEqual(got, want | {"IP35PROM_PAYLOAD": str(mine)})

    def test_an_image_missing_from_the_proof_bench_leaves_its_scenarios_to_skip(self):
        root = self.bench(missing=("IO6PROM_PAYLOAD", "IP24PROM_PAYLOAD"))
        self.assertEqual(set(self.mounted(TESTBENCH=str(root))), set(self.BENCH) - {"IO6PROM_PAYLOAD", "IP24PROM_PAYLOAD"})

    def test_without_the_cache_the_steps_run_in_turn_in_the_work_directory(self):
        rc, out = self.build("-j", "4", "tooling", "firmware", "hals", cache=False)
        self.assertEqual(rc, 0, out)
        self.assertEqual(self.most_at_once(), 1)
        self.assertIn("hals", self.spans())
        self.assertFalse((self.work / "jobs").exists())
        self.assertTrue((self.work / "out" / "tooling.txt").exists())


class ShipBuildRunsTheSameChecks(unittest.TestCase):
    """The ship build (os-type with nt-handover) gets the default build's scenarios and address checks, not only a link."""
    SHIP = {"27": ["sh /src/ip27/prom/build.sh --features os-type,nt-handover /w/out/ip27prom-nt"],
            "35": ["sh /src/ip35/prom/build.sh --features os-type,nt-handover /w/out/ip35prom-nt",
                   "sh /src/ip35/prom/build.sh --layout free --features os-type,nt-handover /w/out/ip35prom-free-nt"]}
    ELF = {"27": "/w/out/ip27prom-nt/ip27prom.elf", "35": "/w/out/ip35prom-free-nt/ip35prom-free.elf"}

    def test_the_ship_builds_are_made_with_or_without_a_payload(self):
        for port, with_payload in itertools.product(("27", "35"), (True, False)):
            with self.subTest(port=port, with_payload=with_payload):
                rc, ran = run_step(port, with_payload=with_payload)
                self.assertEqual(rc, 0)
                for cmd in self.SHIP[port]:
                    self.assertIn(cmd, ran)

    def test_the_free_ship_elf_gets_the_free_link_checks_and_the_scenarios(self):
        for port in ("27", "35"):
            with self.subTest(port=port):
                rc, ran = run_step(port)
                elf = self.ELF[port]
                self.assertEqual(rc, 0)
                self.assertIn("python3 -I /src/tools/pack/freelink.py check ip%s /payload %s/ip%s.free.img %s/ip%s.free.map %s"
                              % (port, os.path.dirname(elf), port, os.path.dirname(elf), port, elf), ran)
                self.assertIn("python3 -W ignore -I /src/tools/promdiff/run.py --machine ip%s --free --only  /payload %s" % (port, elf), ran)

    def test_the_ip35_ship_build_at_sgi_addresses_gets_the_address_map_and_scenarios(self):
        rc, ran = run_step("35")
        elf = "/w/out/ip35prom-nt/ip35prom.elf"
        self.assertEqual(rc, 0)
        self.assertIn("python3 -I /src/tools/pack/datamap.py check /payload /src/ip35/prom/data.txt " + elf, ran)
        self.assertIn("python3 -W ignore /src/tools/promdiff/run.py --machine ip35 /payload " + elf, ran)

    def test_without_a_payload_the_ship_builds_run_no_check(self):
        for port in ("27", "35"):
            with self.subTest(port=port):
                rc, ran = run_step(port, with_payload=False)
                self.assertEqual(rc, 0)
                self.assertFalse([c for c in ran if "-nt" in c and not c.startswith("sh ") and "freelink.py elf" not in c])

    def test_a_broken_ship_build_or_check_fails_the_step(self):
        for port in ("27", "35"):
            checks = ["run.py --machine ip%s --free --only  /payload %s" % (port, self.ELF[port])]
            if port == "35":
                checks.append("run.py --machine ip35 /payload /w/out/ip35prom-nt/ip35prom.elf")
            for what in [c[len("sh "):] for c in self.SHIP[port]] + checks:
                with self.subTest(port=port, fail=what):
                    rc, _ = run_step(port, fail=what)
                    self.assertNotEqual(rc, 0)


class TestsAreRun(unittest.TestCase):
    """A host test file that no step runs guards nothing: the install tooling's and the drivers' test modules are all named by the tooling step."""
    ROOT = SCRIPT.parent.parent.parent

    def test_every_install_tooling_test_module_is_in_the_tooling_step(self):
        tooling = function_text("in_tooling")
        for d in ("tools/ntsetup", "tools/ntsetup/probes", "tools/bootcheck"):
            for f in sorted((self.ROOT / d).glob("test_*.py")):
                self.assertRegex(tooling, r"\b%s\b" % f.stem, f"{d}/{f.name}")

    def test_every_setup_directory_test_is_run_by_the_tooling_step(self):
        tooling = function_text("in_tooling")
        for f in sorted(self.ROOT.glob("ip*/setup*/test_*.py")):
            rel = str(f.relative_to(self.ROOT))
            self.assertIn("cd /src/%s &&" % f.parent.relative_to(self.ROOT), tooling, rel)


if __name__ == "__main__":
    unittest.main()
