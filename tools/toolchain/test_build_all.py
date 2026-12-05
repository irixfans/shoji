"""The ip27prom and ip35prom steps of build-all.sh also link the little-endian free ELF last, and the ip27prom step builds and checks
the free layout as its main build (python3 -I tools/toolchain/test_build_all.py)."""
import itertools
import os
import pathlib
import re
import subprocess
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
                self.assertEqual(len([c for c in ran if LE in c]), 1)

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
                     "python3 -W ignore -I /src/tools/ip27prom-diff/run.py --machine ip27 --free --only  /payload " + self.ELF):
            self.assertIn(want, ran)
        # the scenario tests and the packed image's test read the same ELF
        self.assertIn("elf " + self.ELF + " ", ran)
        self.assertIn("elf  " + self.ELF, ran)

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


if __name__ == "__main__":
    unittest.main()
