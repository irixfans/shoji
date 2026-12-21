"""Run: python3 -m unittest test_build_sh (from this directory). Runs build.sh in place (SHOJI_NATIVE) with cargo and the
pack tools stubbed, and checks which layout it builds, which tools it runs on the result and what it names the ELF."""
import os
import shutil
import stat
import subprocess
import tempfile
import unittest

PROM = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

CARGO = r"""#!/bin/sh
echo "cargo PROM_LAYOUT=${PROM_LAYOUT:-} $*" >> "$STUB_LOG"
target=$(echo "$*" | sed 's/.*targets\/\([a-z0-9-]*\)\.json.*/\1/')
mkdir -p "$CARGO_TARGET_DIR/$target/release"
: > "$CARGO_TARGET_DIR/$target/release/ip27prom"
"""

# The pack tools only log (the free layout writer also writes its file); `-c`, the overflow probe, finds nothing.
PYTHON = r"""#!/bin/sh
case "$*" in
*freelink.py*) echo "freelink $*" >> "$STUB_LOG"; [ "$3" != layout ] || : > "$6" ;;
*leasm.py*) echo "leasm $*" >> "$STUB_LOG" ;;
*check_frameless.py*) echo "frameless $*" >> "$STUB_LOG" ;;
*ovf_layout.py*) echo "ovf_layout $*" >> "$STUB_LOG" ;;
*) exit 1 ;;
esac
"""


def stub(directory, name, text):
    path = os.path.join(directory, name)
    with open(path, "w") as f:
        f.write(text)
    os.chmod(path, os.stat(path).st_mode | stat.S_IXUSR)


class BuildSh(unittest.TestCase):
    def build(self, *args):
        """(exit status, stderr, the stubs' log lines, the output directory's names) of build.sh with ARGS and a fresh output directory."""
        work = tempfile.mkdtemp(prefix="build_sh_")
        self.addCleanup(shutil.rmtree, work, True)
        bin_ = os.path.join(work, "bin")
        os.mkdir(bin_)
        stub(bin_, "cargo", CARGO)
        stub(bin_, "python3", PYTHON)
        out = os.path.join(work, "out")
        log = os.path.join(work, "log")
        env = dict(os.environ, SHOJI_NATIVE="1", STUB_LOG=log, PATH=bin_ + os.pathsep + os.environ["PATH"])
        p = subprocess.run(["sh", os.path.join(PROM, "build.sh"), *args, out], capture_output=True, text=True, env=env)
        lines = []
        if os.path.exists(log):
            with open(log) as f:
                lines = f.read().splitlines()
        return p.returncode, p.stderr, lines, sorted(n for n in os.listdir(out) if n.endswith(".elf")) if os.path.isdir(out) else []

    def test_the_free_layout_is_the_default_and_its_elf_is_ip27prom_elf(self):
        for args in ((), ("--layout", "free")):
            with self.subTest(args=args):
                rc, err, log, elfs = self.build(*args)
                self.assertEqual(rc, 0, err)
                self.assertEqual(elfs, ["ip27prom.elf"])
                cargo = [l for l in log if l.startswith("cargo")]
                self.assertEqual(len(cargo), 2)
                self.assertTrue(all(l.startswith("cargo PROM_LAYOUT=free ") for l in cargo), cargo)
                kinds = [l.split()[0] for l in log]
                self.assertEqual(kinds, ["cargo", "freelink", "cargo", "frameless"])
                self.assertNotIn("ovf_layout", kinds)

    def test_the_main_routines_frame_is_checked_on_the_free_elf(self):
        rc, err, log, _ = self.build()
        self.assertEqual(rc, 0, err)
        self.assertRegex(log[-1], r"^frameless .*check_frameless\.py .*/target/mips64-r10000-none/release/ip27prom$")

    def test_the_sgi_layout_is_an_option_and_keeps_its_own_name(self):
        rc, err, log, elfs = self.build("--layout", "sgi")
        self.assertEqual(rc, 0, err)
        self.assertEqual(elfs, ["ip27prom-sgi.elf"])
        self.assertTrue(all(l.startswith("cargo PROM_LAYOUT= ") for l in log if l.startswith("cargo")), log)
        self.assertNotIn("freelink", [l.split()[0] for l in log])
        self.assertEqual(log[-1].split()[0], "frameless")

    def test_little_endian_builds_follow_the_same_default(self):
        rc, err, log, elfs = self.build("--order", "le")
        self.assertEqual((rc, elfs), (0, ["ip27prom-le.elf"]), err)
        log = [l for l in log if not l.startswith("leasm")]
        self.assertIn("cargo PROM_LAYOUT=free ", log[0])
        self.assertIn("mips64el-r10000-none", log[0])
        self.assertEqual(log[-1].split()[0], "frameless")
        rc, err, log, elfs = self.build("--order", "le", "--layout", "sgi")
        self.assertEqual((rc, elfs), (0, ["ip27prom-sgi-le.elf"]), err)
        self.assertIn("--noinhibit-exec", [l for l in log if not l.startswith("leasm")][0])

    def test_the_little_endian_sources_are_rewritten_with_the_builds_cfg_before_cargo_runs(self):
        rc, err, log, _ = self.build("--order", "le", "--features", "os-type,nt-handover")
        self.assertEqual(rc, 0, err)
        self.assertEqual(log[0].split()[0], "leasm")
        self.assertIn("--cfg free_link --cfg feature=os-type --cfg feature=nt-handover", log[0])
        self.assertRegex(log[0], r"/tree/src$")
        # the vector table's `j` words must land on labels in the longer little-endian routines
        self.assertRegex(log[0], r"--jumps \S+/tree/data\.txt ")
        rc, err, log, _ = self.build("--order", "le", "--layout", "sgi")
        self.assertEqual(rc, 0, err)
        self.assertNotIn("free_link", log[0])

    def test_the_big_endian_build_never_runs_the_rewriter(self):
        for args in ((), ("--layout", "sgi")):
            rc, err, log, _ = self.build(*args)
            self.assertEqual(rc, 0, err)
            self.assertNotIn("leasm", [l.split()[0] for l in log])

    def test_an_unknown_layout_or_order_is_refused_before_building(self):
        for args in (("--layout", "hybrid"), ("--order", "mixed")):
            with self.subTest(args=args):
                rc, _, log, elfs = self.build(*args)
                self.assertEqual((rc, log, elfs), (2, [], []))


if __name__ == "__main__":
    unittest.main()
