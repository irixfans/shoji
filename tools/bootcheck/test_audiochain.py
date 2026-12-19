import os
import pathlib
import shutil
import subprocess
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent

# A stand-in for tools/bootslot/bootslot: runs the command, as a job would.
FAKE_BOOTSLOT = '#!/bin/bash\nexec "$@"\n'

# A stand-in for tools/bootcheck/boot. $RCS holds "CHECK RC" lines (default 0). Like the real one it refuses an audio check with exit 2 unless INSTALL_DISK
# has a provenance.toml beside it, and an install check leaves $WORK/boot/CHECK/disk/{big.img,provenance.toml} only when it passes.
FAKE_BOOT = r'''#!/bin/bash
check=$1
echo "start $check INSTALL_DISK=${INSTALL_DISK:-}" >>"$LOG"
case $check in
*-audio|*-audio-bus1)
  if [ ! -f "${INSTALL_DISK%/*}/provenance.toml" ] || [ ! -s "${INSTALL_DISK:-/nonexistent}" ]; then echo "boot: $check has no install disk" >&2; echo "end $check 2" >>"$LOG"; exit 2; fi
  # the real boot copies the disk to its own directory, so the install disk is read and never written
  mkdir -p "$WORK/boot/$check/disk"; cp "$INSTALL_DISK" "$WORK/boot/$check/disk/big.img" ;;
esac
rc=$(sed -n "s/^$check //p" "$RCS" 2>/dev/null); rc=${rc:-0}
case $check in
*-audio-install)
  if [ "$rc" = 0 ]; then mkdir -p "$WORK/boot/$check/disk"; echo disk >"$WORK/boot/$check/disk/big.img"; echo "recorded = true" >"$WORK/boot/$check/disk/provenance.toml"; fi ;;
esac
echo "end $check $rc" >>"$LOG"
exit "$rc"
'''

AUDIO = ["origin200-audio", "origin2000-audio", "origin2000-audio-bus1", "onyx2-audio"]
INSTALL = {"origin200-audio": "origin200-audio-install", "origin2000-audio": "origin2000-audio-install",
           "origin2000-audio-bus1": "origin2000-audio-install", "onyx2-audio": "onyx2-audio-install"}


def put(path, text, mode=0o755):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
    path.chmod(mode)


class AudioChainTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.d = pathlib.Path(tmp.name)
        # the tool finds boot and bootslot beside itself, as in the repository
        self.tool = self.d / "tools/bootcheck/audiochain"
        self.tool.parent.mkdir(parents=True)
        shutil.copy(HERE / "audiochain", self.tool)
        put(self.d / "tools/bootcheck/boot", FAKE_BOOT)
        put(self.d / "tools/bootslot/bootslot", FAKE_BOOTSLOT)
        self.log, self.rcs, self.work = self.d / "log", self.d / "rcs", self.d / "work"
        self.rcs.write_text("")

    def run_chain(self, *checks, rcs=""):
        self.rcs.write_text(rcs)
        self.log.write_text("")
        env = dict(os.environ, LOG=str(self.log), RCS=str(self.rcs), WORK=str(self.work))
        env.pop("INSTALL_DISK", None)
        return subprocess.run([str(self.tool), *checks], env=env, capture_output=True, text=True)

    def events(self):
        return [line.split() for line in self.log.read_text().splitlines()]

    def test_each_audio_check_boots_after_its_install_check_on_that_disk(self):
        r = self.run_chain(*AUDIO)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        ev = self.events()
        for a in AUDIO:
            i = INSTALL[a]
            self.assertIn(["start", a, f"INSTALL_DISK={self.work}/boot/{i}/disk/big.img"], ev)
            self.assertLess(ev.index(["end", i, "0"]), ev.index(next(e for e in ev if e[:2] == ["start", a])), a)
            self.assertTrue((self.work / "boot" / i / "disk/provenance.toml").is_file())

    def test_a_shared_install_check_runs_once_and_the_audio_checks_do_not_overlap(self):
        self.run_chain("origin2000-audio", "origin2000-audio-bus1")
        ev = self.events()
        self.assertEqual([e[1] for e in ev if e[:1] == ["start"]].count("origin2000-audio-install"), 1)
        # one at a time: each audio check ends before the next starts, so the shared disk is never under two runs
        self.assertEqual([e[0] + " " + e[1] for e in ev if "audio-install" not in e[1]],
                         ["start origin2000-audio", "end origin2000-audio", "start origin2000-audio-bus1", "end origin2000-audio-bus1"])

    def test_boot_copies_the_install_disk_so_audio_runs_can_share_it(self):
        # the shared disk is only read: boot boots a copy under the audio check's own directory
        boot = (HERE / "boot").read_text()
        self.assertIn('cp --sparse=always "$INSTALL_DISK" "$out/disk/big.img"', boot)

    def test_a_failed_install_blocks_its_audio_checks_and_only_those(self):
        r = self.run_chain(*AUDIO, rcs="origin2000-audio-install 1\n")
        started = [e[1] for e in self.events() if e[0] == "start"]
        self.assertNotIn("origin2000-audio", started)
        self.assertNotIn("origin2000-audio-bus1", started)
        self.assertIn("origin200-audio", started)
        self.assertIn("onyx2-audio", started)
        self.assertIn("origin2000-audio: blocked-by-install", r.stdout)
        self.assertIn("origin2000-audio-bus1: blocked-by-install", r.stdout)
        self.assertNotIn("origin2000-audio: failed", r.stdout)
        self.assertEqual(r.returncode, 1)

    def test_a_refused_install_blocks_too(self):
        r = self.run_chain("onyx2-audio", rcs="onyx2-audio-install 2\n")
        self.assertEqual([e[1] for e in self.events() if e[0] == "start"], ["onyx2-audio-install"])
        self.assertIn("onyx2-audio: blocked-by-install", r.stdout)

    def test_a_guest_failure_is_a_failure_and_a_refusal_is_a_driver_error(self):
        r = self.run_chain("origin200-audio", "onyx2-audio", rcs="origin200-audio 1\nonyx2-audio 2\n")
        self.assertIn("origin200-audio: failed", r.stdout)
        self.assertIn("onyx2-audio: driver-error", r.stdout)
        self.assertNotIn("onyx2-audio: failed", r.stdout)
        self.assertEqual(r.returncode, 2)

    def test_an_install_that_left_no_provenance_is_blocked_not_booted(self):
        put(self.d / "tools/bootcheck/boot", FAKE_BOOT.replace('echo "recorded = true" >"$WORK/boot/$check/disk/provenance.toml"', ""))
        r = self.run_chain("origin200-audio")
        self.assertNotIn("origin200-audio", [e[1] for e in self.events() if e[0] == "start"])
        self.assertIn("origin200-audio: blocked-by-install", r.stdout)

    def test_only_the_four_audio_checks_are_taken(self):
        r = self.run_chain("origin200-desktop")
        self.assertEqual(r.returncode, 2)
        self.assertEqual(self.events(), [])

    def test_work_is_required(self):
        env = {k: v for k, v in os.environ.items() if k != "WORK"}
        r = subprocess.run([str(self.tool), "onyx2-audio"], env=env, capture_output=True, text=True)
        self.assertEqual(r.returncode, 2)
        self.assertIn("WORK", r.stderr)


if __name__ == "__main__":
    unittest.main()
