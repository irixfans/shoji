import os
import pathlib
import shutil
import subprocess
import tempfile
import tomllib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
CHECKS = HERE / "checks"

# Stand-ins for the tools runchecks starts: each logs its own name and arguments, and exits with the code RCS gives that check ("CHECK RC" lines, default 0).
STUB = '#!/bin/bash\necho "$(basename "$0") $*" >>"$LOG"\nlast=${@: -1}\nrc=$(sed -n "s/^$last //p" "$RCS"); exit "${rc:-0}"\n'
FAKE_BOOTSLOT = '#!/bin/bash\necho "bootslot ${1##*/} ${*:2} IRIS=${IRIS:-}" >>"$LOG"\nlast=${@: -1}\nrc=$(sed -n "s/^$last //p" "$RCS"); exit "${rc:-0}"\n'

AUDIO = ["origin200-audio", "origin2000-audio", "origin2000-audio-bus1", "onyx2-audio"]


def put(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
    path.chmod(0o755)


class RunChecksTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.d = pathlib.Path(tmp.name)
        # the tool finds the check files, boot, audiochain and bootslot beside itself, as in the repository
        self.tool = self.d / "tools/bootcheck/runchecks"
        self.tool.parent.mkdir(parents=True)
        shutil.copy(HERE / "runchecks", self.tool)
        (self.d / "tools/bootcheck/checks").symlink_to(CHECKS)
        put(self.d / "tools/bootcheck/boot", STUB)
        put(self.d / "tools/bootcheck/audiochain", STUB)
        put(self.d / "tools/bootslot/bootslot", FAKE_BOOTSLOT)
        self.log, self.rcs = self.d / "log", self.d / "rcs"

    def run_checks(self, *checks, rcs=""):
        self.rcs.write_text(rcs)
        self.log.write_text("")
        env = dict(os.environ, LOG=str(self.log), RCS=str(self.rcs))
        env.pop("IRIS", None)
        return subprocess.run([str(self.tool), *checks], env=env, capture_output=True, text=True)

    def launched(self):
        return [line.split() for line in self.log.read_text().splitlines()]

    def test_each_audio_check_starts_as_audiochain_and_never_as_a_bare_boot(self):
        for check in AUDIO:
            with self.subTest(check):
                r = self.run_checks(check)
                self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
                # audiochain queues its own boots through bootslot, so it is not wrapped in a job
                self.assertEqual(self.launched(), [["audiochain", check]])

    def test_a_check_with_a_boot_run_line_boots_through_bootslot(self):
        r = self.run_checks("origin200-desktop", "origin200-audio-install")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertEqual(self.launched(), [["bootslot", "boot", "origin200-desktop", "IRIS="], ["bootslot", "boot", "origin200-audio-install", "IRIS="]])

    def test_the_check_a_run_line_names_is_the_one_started(self):
        # o2-prom-dualboot's twins run the same check, as their run lines say
        twins = [n for n in sorted(p.stem for p in CHECKS.glob("*.toml"))
                 if n != "o2-prom-dualboot" and tomllib.loads((CHECKS / f"{n}.toml").read_text())["run"].split("#")[0].split()[-1] == "o2-prom-dualboot"]
        self.assertTrue(twins)
        r = self.run_checks(twins[0])
        self.assertEqual(self.launched(), [["bootslot", "boot", "o2-prom-dualboot", "IRIS="]], r.stderr)

    def test_the_placeholder_values_of_a_run_line_are_not_exported(self):
        # `IRIS=.../iris-dir` documents what the caller sets; starting the check with it would point boot at a path that does not exist
        r = self.run_checks("indy-net")
        self.assertEqual(self.launched(), [["bootslot", "boot", "indy-net", "IRIS="]], r.stderr)

    def test_every_check_file_starts_through_audiochain_or_boot(self):
        for check in sorted(p.stem for p in CHECKS.glob("*.toml")):
            with self.subTest(check):
                r = self.run_checks(check)
                self.assertEqual(r.returncode, 0, r.stderr)
                (event,) = self.launched()
                self.assertEqual(event[0] == "audiochain", check in AUDIO)
                self.assertTrue(event[0] == "audiochain" or event[:2] == ["bootslot", "boot"], event)

    def test_a_failure_does_not_stop_the_batch_and_the_exit_is_the_worst(self):
        r = self.run_checks("origin200-desktop", "onyx2-audio", "origin200-serial", rcs="origin200-desktop 1\nonyx2-audio 2\n")
        self.assertEqual([e[-2 if e[0] == "bootslot" else -1] for e in self.launched()], ["origin200-desktop", "onyx2-audio", "origin200-serial"])
        self.assertIn("origin200-desktop: failed (exit 1)", r.stdout)
        self.assertIn("onyx2-audio: failed (exit 2)", r.stdout)
        self.assertIn("origin200-serial: ok", r.stdout)
        self.assertEqual(r.returncode, 2)

    def test_an_unknown_check_is_a_driver_error_and_starts_nothing(self):
        r = self.run_checks("no-such-check")
        self.assertEqual(r.returncode, 2)
        self.assertEqual(self.launched(), [])
        self.assertIn("no-such-check", r.stderr)

    def test_no_check_is_a_usage_error(self):
        r = self.run_checks()
        self.assertEqual(r.returncode, 2)
        self.assertEqual(self.launched(), [])

    def test_the_driver_holds_no_setup_or_install_disk_logic(self):
        # boot and audiochain own what a check needs; a copy here drifts, as the batch scripts' did
        self.assertNotIn("INSTALL_DISK", (HERE / "runchecks").read_text())


if __name__ == "__main__":
    unittest.main()
