import glob, os, shutil, signal, subprocess, tempfile, time, unittest

HERE = os.path.dirname(os.path.abspath(__file__))
BOOTSLOT = os.path.join(HERE, "bootslot")
# a stand-in for srun that records its arguments, skips the options bootslot gives it and runs the command once per task
FAKE_SRUN = """#!/bin/bash
printf '%s\\n' "$@" >"$SRUN_LOG"
n=${SLURM_NTASKS-1}
while [ $# -gt 0 ]; do case $1 in --quiet|--qos=*|--mem=*) shift ;; -n) n=$2; shift 2 ;; -p|-w|-c|-t|-J) shift 2 ;; *) break ;; esac; done
for ((i = 1; i < n; i++)); do "$@"; done
exec "$@"
"""
# a stand-in for sbatch that records its arguments and the batch script it reads from stdin, and prints a job id
FAKE_SBATCH = """#!/bin/bash
printf '%s\\n' "$@" >"$SBATCH_LOG"
cat >"$SBATCH_LOG.script"
echo "${JOB_ID-4242}"
"""
QOS = "example-qos"
HOST = subprocess.check_output(["hostname", "-s"], text=True).strip()
OPTIONS = ["-w", HOST]
SRUN = ["--quiet", "-n", "1"] + OPTIONS


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(text)
    os.chmod(path, 0o755)


def wait_arrival(proc, slots, log, line):
    """Until the waiter has its queue ticket or has run: a loaded host starts processes out of order."""
    while proc.poll() is None and not glob.glob(os.path.join(slots, "queue", f"*-{proc.pid}")):
        if os.path.exists(log) and line in open(log).read().split():
            return
        time.sleep(0.01)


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
                p = subprocess.Popen([os.path.join(HERE, "bootslot")] + cmd, env=env)
                procs.append(p)
                wait_arrival(p, d, log, str(i))
            self.assertEqual([p.wait() for p in procs], [0] * 5)
            with open(log) as f:
                self.assertEqual(f.read().split(), ["0", "1", "2", "3", "4"])

    def queue(self):
        """One slot, and a `sleep` on PATH that logs the shell calling it: a waiter sleeps once per poll."""
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.d = tmp.name
        self.polls = os.path.join(self.d, "polls")
        write(os.path.join(self.d, "bin", "sleep"), '#!/bin/sh\necho $PPID >>"$POLLS"\nexec %s "$@"\n' % shutil.which("sleep"))
        self.env = dict(os.environ, BOOTSLOTS="1", BOOTSLOT_DIR=self.d, POLLS=self.polls, PATH=os.path.join(self.d, "bin") + ":" + os.environ["PATH"])

    def start(self, *cmd, **kw):
        p = subprocess.Popen(list(cmd), env=self.env, text=True, **kw)
        self.addCleanup(p.communicate)
        self.addCleanup(p.kill)
        return p

    def hold_the_slot(self):
        p = self.start(BOOTSLOT, "sh", "-c", "echo held; read x", stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        self.assertEqual(p.stdout.readline(), "held\n")
        return p

    def within_polls(self, pid, done):
        """Wait for done(), failing if the waiter polls again and again without it: a loaded host only slows each poll."""
        def count():
            if not os.path.exists(self.polls):
                return 0
            with open(self.polls) as f:
                return f.read().split().count(str(pid))
        before = count()
        while not done():
            self.assertLessEqual(count() - before, 3, "the waiter is still polling")
            time.sleep(0.01)

    def test_killed_waiter_does_not_stall_those_behind(self):
        self.queue()
        holder = self.hold_the_slot()
        doomed = self.start(BOOTSLOT, "true")
        wait_arrival(doomed, self.d, "", "")
        behind = self.start(BOOTSLOT, "true")
        wait_arrival(behind, self.d, "", "")
        doomed.kill()
        doomed.wait()
        holder.communicate("\n")
        self.within_polls(behind.pid, lambda: behind.poll() is not None)
        self.assertEqual(behind.returncode, 0)

    def test_a_waiter_whose_ticket_is_gone_gives_up(self):
        self.queue()
        self.hold_the_slot()
        waiter = self.start(BOOTSLOT, "true", stderr=subprocess.PIPE)
        wait_arrival(waiter, self.d, "", "")
        shutil.rmtree(os.path.join(self.d, "queue"))
        self.within_polls(waiter.pid, lambda: waiter.poll() is not None)
        self.assertEqual(waiter.returncode, 1)
        self.assertIn("queue ticket", waiter.stderr.read())

    def test_a_waiter_whose_caller_dies_leaves_the_queue(self):
        self.queue()
        self.hold_the_slot()
        caller = self.start("sh", "-c", '"$0" echo ran & echo $!; wait', BOOTSLOT, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        pid = int(caller.stdout.readline())
        self.addCleanup(lambda: os.path.exists(f"/proc/{pid}") and os.kill(pid, signal.SIGKILL))
        ticket = os.path.join(self.d, "queue", f"*-{pid}")
        while not glob.glob(ticket):
            time.sleep(0.01)
        caller.kill()
        caller.wait()
        self.within_polls(pid, lambda: not os.path.exists(f"/proc/{pid}"))
        self.assertEqual((caller.stdout.read(), glob.glob(ticket)), ("", []))


class BootslotSlurmTest(unittest.TestCase):
    """What bootslot hands srun, with a stand-in srun on PATH (no Slurm needed)."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.d = self.tmp.name
        write(os.path.join(self.d, "bin", "srun"), FAKE_SRUN)
        write(os.path.join(self.d, "bin", "sbatch"), FAKE_SBATCH)
        self.log = os.path.join(self.d, "srun.log")
        self.sblog = os.path.join(self.d, "sbatch.log")
        self.job_log = os.path.join(self.d, "job.log")
        self.env = {k: v for k, v in os.environ.items() if not k.startswith(("BOOTSLOT", "SLURM"))}
        self.env.update(PATH=os.path.join(self.d, "bin") + ":" + os.environ["PATH"], SRUN_LOG=self.log, SBATCH_LOG=self.sblog, BOOTSLOT_DIR=os.path.join(self.d, "slots"))
        # the launcher's shell keeps an inherited $PWD through a symlink, as CI's /src is
        self.env["PWD"] = os.getcwd()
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
        self.assertEqual(self.srun_argv(), SRUN + ["-c", "8", "--mem=16G", "-t", "04:00:00", "-J", "sh", "sh", "-c", "echo hi; exit 7"])

    def test_an_inherited_task_count_does_not_run_the_command_twice(self):
        r = self.run_bootslot("echo", "ran", SLURM_NTASKS="2")
        self.assertEqual((r.returncode, r.stdout), (0, "ran\n"))

    def test_a_boot_is_sized_by_the_guest_it_starts(self):
        r = self.run_bootslot(self.boot, "--video", "origin350-prom-desktop")
        self.assertEqual((r.returncode, r.stdout), (0, "ran --video origin350-prom-desktop\n"))
        # 4 guest processors + 2 host threads, 2048 MiB of RAM + 4 GiB
        self.assertEqual(self.srun_argv(), SRUN + ["-c", "6", "--mem=6G", "-t", "04:00:00", "-J", "boot-origin350-prom-desktop", self.boot, "--video", "origin350-prom-desktop"])

    def test_guest_ram_rounds_up_to_whole_gigabytes(self):
        self.run_bootslot(self.boot, "origin200-desktop", SIZE="1 128")
        self.assertEqual(self.srun_argv()[5:9], ["-c", "3", "--mem=5G", "-t"])
        self.run_bootslot(self.boot, "origin200-desktop", SIZE="2 1025")
        self.assertEqual(self.srun_argv()[5:9], ["-c", "4", "--mem=6G", "-t"])

    def test_a_boot_that_cannot_be_sized_still_runs_with_the_default_size(self):
        for size, rc in (("", "2"), ("not a size", "0")):
            r = self.run_bootslot(self.boot, "origin200-audio", SIZE=size, SIZE_RC=rc)
            self.assertEqual((r.returncode, r.stdout), (0, "ran origin200-audio\n"))
            self.assertEqual(self.srun_argv()[5:9], ["-c", "8", "--mem=16G", "-t"])

    def test_a_landing_build_gets_a_big_job(self):
        build = os.path.join(self.d, "tools", "build")
        write(build, "#!/bin/sh\necho built \"$@\"\n")
        r = self.run_bootslot(build, "-w", "bw", "tooling")
        self.assertEqual((r.returncode, r.stdout), (0, "built -w bw tooling\n"))
        self.assertEqual(self.srun_argv(), SRUN + ["-c", "16", "--mem=16G", "-t", "04:00:00", "-J", "build", build, "-w", "bw", "tooling"])

    def test_script_runners_are_named_after_the_script(self):
        write(os.path.join(self.d, "devarc", "build.sh"), "#!/bin/sh\n")
        self.run_bootslot("sh", os.path.join(self.d, "devarc", "build.sh"), "o2prom")
        self.assertEqual(self.srun_argv()[11], "build.sh")

    def test_the_size_and_time_can_be_set(self):
        self.run_bootslot(self.boot, "x", BOOTSLOT_CPUS="12", BOOTSLOT_MEM="30G", BOOTSLOT_TIME="01:30:00")
        self.assertEqual(self.srun_argv()[5:11], ["-c", "12", "--mem=30G", "-t", "01:30:00", "-J"])

    def test_the_partition_and_qos_are_passed_only_when_named(self):
        self.run_bootslot("true", BOOTSLOT_PARTITION="example-partition", BOOTSLOT_QOS=QOS)
        self.assertEqual(self.srun_argv()[:8], ["--quiet", "-n", "1", "-p", "example-partition", "--qos=" + QOS, "-w", HOST])
        self.detach("true", BOOTSLOT_PARTITION="example-partition", BOOTSLOT_QOS=QOS)
        self.assertEqual(self.sbatch_argv()[:5], ["--parsable", "-p", "example-partition", "--qos=" + QOS, "-w"])
        self.run_bootslot("true", BOOTSLOT_PARTITION="example-partition")
        self.assertEqual(self.srun_argv()[:6], ["--quiet", "-n", "1", "-p", "example-partition", "-w"])
        self.run_bootslot("true")
        self.assertEqual(self.srun_argv()[:4], ["--quiet", "-n", "1", "-w"])

    def test_inside_a_job_the_command_runs_directly(self):
        r = self.run_bootslot("sh", "-c", "echo $SLURM_JOB_ID", SLURM_JOB_ID="77")
        self.assertEqual((r.returncode, r.stdout), (0, "77\n"))
        self.assertFalse(os.path.exists(self.log))

    def test_a_launcher_killed_while_the_job_runs_says_so_in_its_log(self):
        # An agent's turn ending kills its background bootslot; the log stayed empty and was read as a timeout.
        pidfile = os.path.join(self.d, "pid")
        write(self.boot, '#!/bin/bash\n[ "$1" != --print-resources ] || { echo "4 2048"; exit 0; }\necho $$ >"$PIDFILE"; exec sleep 60\n')
        p = subprocess.Popen([BOOTSLOT, self.boot, "origin350-setup"], env=dict(self.env, PIDFILE=pidfile), stderr=subprocess.PIPE, text=True)
        for _ in range(100):
            if os.path.exists(pidfile) and os.path.getsize(pidfile):
                break
            time.sleep(0.1)
        p.terminate()
        err = p.communicate(timeout=15)[1]
        self.assertEqual(p.returncode, 143)
        self.assertIn("boot-origin350-setup", err)
        self.assertIn("SIGTERM", err)
        self.assertIn("no verdict, harness fault", err)
        with self.assertRaises(ProcessLookupError):
            with open(pidfile) as f:
                os.kill(int(f.read()), 0)

    def detach(self, *cmd, **env):
        return self.run_bootslot(*cmd, **dict(dict(BOOTSLOT_DETACH="1", BOOTSLOT_LOG=self.job_log), **env))

    def sbatch_argv(self):
        with open(self.sblog) as f:
            return f.read().split("\n")[:-1]

    def test_detach_submits_a_batch_job_and_prints_only_its_id(self):
        # srun is a child of the launcher and dies with it; a batch job belongs to slurmd and outlives the agent that submitted it.
        r = self.detach("sh", "-c", "echo hi")
        self.assertEqual((r.returncode, r.stdout, r.stderr), (0, "4242\n", ""))
        self.assertFalse(os.path.exists(self.log))
        self.assertEqual(self.sbatch_argv(), ["--parsable"] + OPTIONS + ["-c", "8", "--mem=16G", "-t", "04:00:00", "-J", "sh",
                         "--chdir=" + os.getcwd(), "--export=ALL", "-o", self.job_log])

    def test_detach_prints_the_job_id_without_the_cluster_name(self):
        self.assertEqual(self.detach("true", JOB_ID="88;cluster").stdout, "88\n")

    def test_detach_needs_a_log_path(self):
        r = self.run_bootslot("true", BOOTSLOT_DETACH="1")
        self.assertEqual((r.returncode, r.stdout), (2, ""))
        self.assertIn("BOOTSLOT_LOG", r.stderr)
        self.assertFalse(os.path.exists(self.sblog))
        r = self.detach("true", BOOTSLOT_LOG=os.path.join(self.d, "nodir", "j.log"))
        self.assertEqual((r.returncode, r.stdout), (2, ""))
        self.assertFalse(os.path.exists(self.sblog))

    def test_detach_keeps_every_argument_whole(self):
        args = ["two words", "*.txt", "it's", 'say "hi"', "$HOME `id`", "a;b|c", "new\nline", "", "-n"]
        r = self.detach("printf", "<%s>", *args)
        self.assertEqual(r.returncode, 0)
        with open(self.sblog + ".script") as f:
            script = f.read()
        self.assertTrue(script.startswith("#!/bin/bash\n"))
        # run where a glob matches a file: it must stay a literal
        work = os.path.join(self.d, "work")
        os.makedirs(work)
        open(os.path.join(work, "a.txt"), "w").close()
        out = subprocess.run(["bash", "-c", script], cwd=work, env=dict(self.env, HOME="/h"), capture_output=True, text=True).stdout
        self.assertEqual(out, "".join("<%s>" % a for a in args))

    def test_detach_sizes_a_boot_and_a_build_like_the_foreground(self):
        build = os.path.join(self.d, "tools", "build")
        write(build, "#!/bin/sh\n")
        for cmd in ([self.boot, "--video", "origin350-prom-desktop"], [build, "-w", "bw", "tooling"], ["sh", "-c", "true"]):
            self.run_bootslot(*cmd)
            fg = self.srun_argv()
            self.detach(*cmd)
            bg = self.sbatch_argv()
            for opt in ("-c", "-t", "-J"):
                self.assertEqual(bg[bg.index(opt) + 1], fg[fg.index(opt) + 1])
            self.assertEqual([a for a in bg if a.startswith("--mem")], [a for a in fg if a.startswith("--mem")])
        self.assertEqual(bg[bg.index("-c") + 1], "8")
        self.run_bootslot(build)
        self.detach(build)
        self.assertEqual(self.sbatch_argv()[self.sbatch_argv().index("-c") + 1], "16")

    def test_stdin_reaches_the_command(self):
        r = subprocess.run([BOOTSLOT, "cat"], env=self.env, input="piped\n", capture_output=True, text=True)
        self.assertEqual((r.returncode, r.stdout), (0, "piped\n"))

    def test_bootslot_local_keeps_the_flock_slots(self):
        r = self.run_bootslot("echo", "local", BOOTSLOT_LOCAL="1")
        self.assertEqual((r.returncode, r.stdout), (0, "local\n"))
        self.assertFalse(os.path.exists(self.log))
        self.assertTrue(os.path.isdir(os.path.join(self.d, "slots", "queue")))

    def test_the_slot_directory_must_be_named_when_there_is_no_runtime_directory(self):
        env = {k: v for k, v in self.env.items() if k not in ("BOOTSLOT_DIR", "XDG_RUNTIME_DIR")}
        r = subprocess.run([BOOTSLOT, "echo", "x"], env=dict(env, BOOTSLOT_LOCAL="1"), capture_output=True, text=True)
        self.assertEqual(r.returncode, 1)
        self.assertIn("set BOOTSLOT_DIR", r.stderr)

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
