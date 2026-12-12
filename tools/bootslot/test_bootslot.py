import os, shutil, subprocess, tempfile, time, unittest

HERE = os.path.dirname(os.path.abspath(__file__))
BOOTSLOT = os.path.join(HERE, "bootslot")
# a stand-in for srun that records its arguments, skips the options bootslot gives it and runs the command
FAKE_SRUN = """#!/bin/bash
printf '%s\\n' "$@" >"$SRUN_LOG"
while [ $# -gt 0 ]; do case $1 in --quiet|--qos=*|--mem=*) shift ;; -p|-w|-c|-t|-J) shift 2 ;; *) break ;; esac; done
exec "$@"
"""
OPTIONS = ["--quiet", "-p", "cpu", "-w", subprocess.check_output(["hostname", "-s"], text=True).strip(), "--qos=$QUEUE"]


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(text)
    os.chmod(path, 0o755)


class BootslotLocalTest(unittest.TestCase):
    def setUp(self):
        # the flock slots are the fallback where srun is missing (CI) or BOOTSLOT_LOCAL=1 asks for them
        self._env = os.environ.get("BOOTSLOT_LOCAL")
        os.environ["BOOTSLOT_LOCAL"] = "1"
        self.addCleanup(lambda: os.environ.pop("BOOTSLOT_LOCAL", None) if self._env is None else os.environ.update(BOOTSLOT_LOCAL=self._env))

    def test_more_commands_than_slots_wait_their_turn(self):
        with tempfile.TemporaryDirectory() as d:
            env = dict(os.environ, BOOTSLOTS="2", BOOTSLOT_DIR=d)
            start = time.monotonic()
            procs = [subprocess.Popen([os.path.join(HERE, "bootslot"), "sleep", "1"], env=env) for _ in range(3)]
            self.assertEqual([p.wait() for p in procs], [0, 0, 0])
            # Two run at once; the third waits for a slot (it polls every few seconds).
            self.assertGreaterEqual(time.monotonic() - start, 2)

    def test_exit_status_is_the_commands(self):
        with tempfile.TemporaryDirectory() as d:
            env = dict(os.environ, BOOTSLOT_DIR=d)
            self.assertEqual(subprocess.run([os.path.join(HERE, "bootslot"), "sh", "-c", "exit 7"], env=env).returncode, 7)

    def test_slots_go_in_arrival_order(self):
        with tempfile.TemporaryDirectory() as d:
            env = dict(os.environ, BOOTSLOTS="1", BOOTSLOT_DIR=d)
            log = os.path.join(d, "order")
            procs = []
            for i in range(5):
                cmd = ["sh", "-c", 'echo "$0" >> "$1"; sleep 0.5', str(i), log]
                procs.append(subprocess.Popen([os.path.join(HERE, "bootslot")] + cmd, env=env))
                time.sleep(0.3)
            self.assertEqual([p.wait() for p in procs], [0] * 5)
            with open(log) as f:
                self.assertEqual(f.read().split(), ["0", "1", "2", "3", "4"])

    def test_killed_waiter_does_not_stall_those_behind(self):
        with tempfile.TemporaryDirectory() as d:
            env = dict(os.environ, BOOTSLOTS="1", BOOTSLOT_DIR=d)
            bs = os.path.join(HERE, "bootslot")
            holder = subprocess.Popen([bs, "sleep", "3"], env=env)
            time.sleep(0.5)
            doomed = subprocess.Popen([bs, "true"], env=env)
            time.sleep(0.5)
            behind = subprocess.Popen([bs, "true"], env=env)
            time.sleep(0.5)
            doomed.kill()
            doomed.wait()
            self.assertEqual(holder.wait(), 0)
            self.assertEqual(behind.wait(timeout=15), 0)


class BootslotSlurmTest(unittest.TestCase):
    """What bootslot hands srun, with a stand-in srun on PATH (no Slurm needed)."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.d = self.tmp.name
        write(os.path.join(self.d, "bin", "srun"), FAKE_SRUN)
        self.log = os.path.join(self.d, "srun.log")
        self.env = {k: v for k, v in os.environ.items() if not k.startswith(("BOOTSLOT", "SLURM"))}
        self.env.update(PATH=os.path.join(self.d, "bin") + ":" + os.environ["PATH"], SRUN_LOG=self.log, BOOTSLOT_DIR=os.path.join(self.d, "slots"))
        # tools/bootcheck/boot sized a check by its own --print-resources
        self.boot = os.path.join(self.d, "tools", "bootcheck", "boot")
        write(self.boot, '#!/bin/bash\n[ "$1" != --print-resources ] || { shift; echo "${SIZE-4 2048}"; exit "${SIZE_RC-0}"; }\necho "ran $*"\n')

    def run_bootslot(self, *cmd, **env):
        return subprocess.run([BOOTSLOT, *cmd], env=dict(self.env, **env), capture_output=True, text=True)

    def srun_argv(self):
        with open(self.log) as f:
            return f.read().split("\n")[:-1]

    def test_a_command_runs_as_a_job_with_default_size_and_its_status(self):
        r = self.run_bootslot("sh", "-c", "echo hi; exit 7")
        self.assertEqual((r.returncode, r.stdout), (7, "hi\n"))
        self.assertEqual(self.srun_argv(), OPTIONS + ["-c", "8", "--mem=16G", "-t", "04:00:00", "-J", "sh", "sh", "-c", "echo hi; exit 7"])

    def test_a_boot_is_sized_by_the_guest_it_starts(self):
        r = self.run_bootslot(self.boot, "--video", "origin350-prom-desktop")
        self.assertEqual((r.returncode, r.stdout), (0, "ran --video origin350-prom-desktop\n"))
        # 4 guest processors + 2 host threads, 2048 MiB of RAM + 4 GiB
        self.assertEqual(self.srun_argv(), OPTIONS + ["-c", "6", "--mem=6G", "-t", "04:00:00", "-J", "boot-origin350-prom-desktop", self.boot, "--video", "origin350-prom-desktop"])

    def test_guest_ram_rounds_up_to_whole_gigabytes(self):
        self.run_bootslot(self.boot, "origin200-desktop", SIZE="1 128")
        self.assertEqual(self.srun_argv()[6:10], ["-c", "3", "--mem=5G", "-t"])
        self.run_bootslot(self.boot, "origin200-desktop", SIZE="2 1025")
        self.assertEqual(self.srun_argv()[6:10], ["-c", "4", "--mem=6G", "-t"])

    def test_a_boot_that_cannot_be_sized_still_runs_with_the_default_size(self):
        for size, rc in (("", "2"), ("not a size", "0")):
            r = self.run_bootslot(self.boot, "origin200-audio", SIZE=size, SIZE_RC=rc)
            self.assertEqual((r.returncode, r.stdout), (0, "ran origin200-audio\n"))
            self.assertEqual(self.srun_argv()[6:10], ["-c", "8", "--mem=16G", "-t"])

    def test_a_landing_build_gets_a_big_job(self):
        build = os.path.join(self.d, "tools", "build")
        write(build, "#!/bin/sh\necho built \"$@\"\n")
        r = self.run_bootslot(build, "-w", "bw", "tooling")
        self.assertEqual((r.returncode, r.stdout), (0, "built -w bw tooling\n"))
        self.assertEqual(self.srun_argv(), OPTIONS + ["-c", "32", "--mem=64G", "-t", "04:00:00", "-J", "build", build, "-w", "bw", "tooling"])

    def test_script_runners_are_named_after_the_script(self):
        write(os.path.join(self.d, "devarc", "build.sh"), "#!/bin/sh\n")
        self.run_bootslot("sh", os.path.join(self.d, "devarc", "build.sh"), "o2prom")
        self.assertEqual(self.srun_argv()[12], "build.sh")

    def test_the_size_and_time_can_be_set(self):
        self.run_bootslot(self.boot, "x", BOOTSLOT_CPUS="12", BOOTSLOT_MEM="30G", BOOTSLOT_TIME="01:30:00")
        self.assertEqual(self.srun_argv()[6:12], ["-c", "12", "--mem=30G", "-t", "01:30:00", "-J"])

    def test_inside_a_job_the_command_runs_directly(self):
        r = self.run_bootslot("sh", "-c", "echo $SLURM_JOB_ID", SLURM_JOB_ID="77")
        self.assertEqual((r.returncode, r.stdout), (0, "77\n"))
        self.assertFalse(os.path.exists(self.log))

    def test_bootslot_local_keeps_the_flock_slots(self):
        r = self.run_bootslot("echo", "local", BOOTSLOT_LOCAL="1")
        self.assertEqual((r.returncode, r.stdout), (0, "local\n"))
        self.assertFalse(os.path.exists(self.log))
        self.assertTrue(os.path.isdir(os.path.join(self.d, "slots", "queue")))

    def test_without_srun_the_flock_slots_admit_the_command(self):
        farm = os.path.join(self.d, "farm")
        os.makedirs(farm)
        for tool in ("bash", "flock", "seq", "sleep", "head", "mkdir", "rm", "id", "echo", "cat"):
            os.symlink(shutil.which(tool), os.path.join(farm, tool))
        r = self.run_bootslot("echo", "slots", PATH=farm)
        self.assertEqual((r.returncode, r.stdout), (0, "slots\n"))
        self.assertTrue(os.path.isdir(os.path.join(self.d, "slots", "queue")))


if __name__ == "__main__":
    unittest.main()
