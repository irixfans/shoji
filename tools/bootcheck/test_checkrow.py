import os, pathlib, shutil, subprocess, tempfile, tomllib, unittest

HERE = pathlib.Path(__file__).resolve().parent
# stands in for boot: says what it was given, and leaves an audio-install check's disk
BOOT = """#!/bin/sh
echo "$SETUP_DISKS ${INSTALL_DISK:-} ${AUDIO_CD:-}"
mkdir -p "$WORK/boot/$1/disk" && echo d >"$WORK/boot/$1/disk/big.img"
exit ${BOOT_RC:-0}
"""


class CheckRow(unittest.TestCase):
    def setUp(self):
        self.t = pathlib.Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.t)
        for d in ("bin", "release", "tmp", "evidence", "disks"):
            (self.t / d).mkdir()
        shutil.copy(HERE / "checkrow", self.t / "bin")
        for stub, text in (("bin/boot", BOOT), ("release/release", '#!/bin/sh\necho "$@"\n')):
            (self.t / stub).write_text(text)
            (self.t / stub).chmod(0o755)

    def run_row(self, disks, check, **env):
        env = {**os.environ, "SETUP_DISKS": str(self.t / "disks"), "SHOJI_SCRATCH": str(self.t),
               "CHECK_EVIDENCE": str(self.t / "evidence"), **env}
        env.pop("INSTALL_DISK", None), env.pop("AUDIO_CD", None)
        return subprocess.run([self.t / "bin/checkrow", disks, check], env=env, capture_output=True, text=True)

    def test_audio_install_keeps_the_disk_its_check_boots(self):
        self.assertEqual(self.run_row("indy", "indy-audio-install").returncode, 0)
        out = self.run_row("indy", "indy-audio").stdout.split()
        self.assertEqual(out, [f"{self.t}/disks/indy", f"{self.t}/disks/indy-audio-install/big.img"])
        self.assertTrue(pathlib.Path(out[1]).is_file())
        self.assertEqual(list((self.t / "tmp").iterdir()), [])

    def test_failure_keeps_the_work_directory_as_evidence(self):
        r = self.run_row("origin200-iso", "origin200-audio", BOOT_RC="3")
        self.assertEqual((r.returncode, r.stdout.split()[-1]), (3, "1"))
        self.assertTrue((self.t / "evidence/work/boot/origin200-audio").is_dir())

    def test_chd_row_checks_the_ready_made_disk(self):
        r = self.run_row("fuel-chd", "fuel-chd", CHD_DIR="/c", FIRMWARE_DIR="/f", QEMU="/q/qemu-system-mips64", IRIS="/i")
        self.assertIn("check-disk fuel /c/shoji-VERSION-nt4-fuel.chd --version VERSION --firmware-dir /f --qemu /q --iris-dir /i", r.stdout)

class FinalPassSizes(unittest.TestCase):
    def test_a_job_holds_more_memory_than_a_large_guest(self):
        toml = HERE.parent.parent / "docs/release/final-pass.toml"
        short = []
        for c in tomllib.loads(toml.read_text())["check"]:
            r = subprocess.run([HERE / "boot", "--print-resources", c["name"]], capture_output=True, text=True)
            # the desktop and some audio rows cannot be sized this way
            if r.returncode or (ram := int(r.stdout.split()[1])) < 2048:
                continue
            if int(c["mem"].rstrip("G")) < ram // 1024 + 4:  # bootslot's rule
                short.append(f'{c["name"]} {c["mem"]}')
        self.assertEqual(short, [])


if __name__ == "__main__":
    unittest.main()
