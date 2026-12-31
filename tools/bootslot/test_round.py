import os, shutil, signal, subprocess, tempfile, time, unittest

HERE = os.path.dirname(os.path.abspath(__file__))
# stand-ins: srun only has to exist (bootslot's detach path needs it on PATH); sbatch numbers the jobs and keeps each batch script;
# sacct plays one row per call from $SACCT_DIR/JOBID and repeats the last; scancel records that it was called
FAKE_SRUN = "#!/bin/bash\nexit 99\n"
FAKE_SBATCH = """#!/bin/bash
script=$(cat)
case $script in *"$SBATCH_FAIL"*) [ -z "$SBATCH_FAIL" ] || { echo "sbatch: error: Batch job submission failed" >&2; exit 1; } ;; esac
n=$(( $(cat "$SB_DIR/count" 2>/dev/null || echo 99) + 1 )); echo $n >"$SB_DIR/count"; echo "sub $n" >>"$SB_DIR/events"
printf '%s\\n' "$@" >"$SB_DIR/$n.args"; printf '%s\\n' "$script" >"$SB_DIR/$n.script"
echo $n
"""
FAKE_SACCT = """#!/bin/bash
prev=
for a in "$@"; do case $a in --name=*) name=${a#--name=} ;; --jobs=*) job=${a#--jobs=} ;; esac; [ "$prev" != -S ] || since=$a; prev=$a; done
for f in "$SACCT_DIR"/*; do
  [ -f "$f" ] || continue
  [ -z "$job" ] || [ "${f##*/}" = "$job" ] || continue  # a poll of one job advances only that job's rows
  row=$(head -1 "$f"); [ "$(wc -l <"$f")" -le 1 ] || sed -i 1d "$f"
  [ "$row" != FAIL ] || { echo "sacct: error: unreachable" >&2; exit 1; }
  IFS='|' read -r id n _ _ _ _ start <<<"$row"
  [[ $since == [0-9]* ]] || since=0  # a relative time such as now-2days reaches back past every row
  [[ $start != [0-9]* || -n $job || ! $start < $since ]] || continue
  [ -z "$name" ] || [ "$n" = "$name" ] || continue
  [ -z "$job" ] || [ "$id" = "$job" ] || continue
  [ -z "$job" ] || [[ $row != *"|COMPLETED|"* ]] || echo "end $job" >>"$SB_DIR/events"
  printf '%s\\n' "$row"
done
"""
FAKE_SCANCEL = '#!/bin/bash\necho "$@" >>"$SB_DIR/scancel"\n'


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(text)
    os.chmod(path, 0o755)


def row(job, check, state, elapsed, exit_code, start="2999-01-01T00:00:00"):  # a start after any round began
    return f"{job}|boot-{check}|{state}|{elapsed}|04:00:00|{exit_code}|{start}\n"


class RoundTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.d = tmp.name
        # a tree like the repository's, so the tools find each other the way they do there
        os.makedirs(os.path.join(self.d, "tools/bootslot"))
        for tool in ("bootslot", "jobstate", "round"):
            if os.path.exists(os.path.join(HERE, tool)):
                shutil.copy(os.path.join(HERE, tool), os.path.join(self.d, "tools/bootslot", tool))
        write(os.path.join(self.d, "tools/bootcheck/boot"), "#!/bin/bash\nexit 1\n")
        bin_dir = os.path.join(self.d, "bin")
        for name, text in (("srun", FAKE_SRUN), ("sbatch", FAKE_SBATCH), ("sacct", FAKE_SACCT), ("scancel", FAKE_SCANCEL)):
            write(os.path.join(bin_dir, name), text)
        self.sb, self.sacct, self.logs = (os.path.join(self.d, n) for n in ("sb", "sacct", "logs"))
        for p in (self.sb, self.sacct, self.logs):
            os.makedirs(p)
        self.env = dict(os.environ, PATH=bin_dir + ":" + os.environ["PATH"], SB_DIR=self.sb, SACCT_DIR=self.sacct, SBATCH_FAIL="")
        self.env.pop("SLURM_JOB_ID", None)
        self.env.pop("BOOTSLOT_LOCAL", None)

    def jobs(self, *rows_by_job):
        """Each argument is (job id, the rows sacct shows for it over successive calls)."""
        for job, rows in rows_by_job:
            with open(os.path.join(self.sacct, str(job)), "w") as f:
                f.write("".join(rows))

    def start(self, *checks, extra=()):
        return subprocess.Popen([os.path.join(self.d, "tools/bootslot/round"), "--log-dir", self.logs, "--interval", "0.05", *extra, *checks],
                                env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

    def round(self, *checks, extra=()):
        p = self.start(*checks, extra=extra)
        out, err = p.communicate(timeout=60)
        return p.returncode, out, err

    def submitted(self):
        return sorted(f for f in os.listdir(self.sb) if f.endswith(".script"))

    def peak(self):
        """The most jobs that were submitted and not yet seen ended at once."""
        live = peak = 0
        with open(os.path.join(self.sb, "events")) as f:
            for line in f:
                live += 1 if line.startswith("sub ") else -1
                peak = max(peak, live)
        return peak

    def test_max_jobs_holds_the_rest_back_until_one_ends(self):
        checks = "abcde"
        self.jobs(*((n, [row(n, c, "RUNNING", "00:05:00", "0:0"), row(n, c, "COMPLETED", "00:10:00", "0:0")]) for n, c in enumerate(checks, 100)))
        rc, out, err = self.round(*checks, extra=("--max-jobs", "2"))
        self.assertEqual(rc, 0, err)
        self.assertEqual(len(self.submitted()), 5, err)
        self.assertEqual(self.peak(), 2)
        for check in checks:
            self.assertRegex(out, rf"(?m)^{check}: ended normally: ")

    def test_without_max_jobs_every_check_is_submitted_at_once(self):
        checks = "abcde"
        self.jobs(*((n, [row(n, c, "COMPLETED", "00:10:00", "0:0")]) for n, c in enumerate(checks, 100)))
        rc, out, err = self.round(*checks)
        self.assertEqual(rc, 0, err)
        self.assertEqual(self.peak(), 5)

    def test_max_jobs_keeps_the_slot_of_a_job_whose_end_is_unknown(self):
        done = row(100, "a", "COMPLETED", "00:10:00", "0:0")
        # not in accounting yet, then sacct failing
        self.jobs((100, ["\n", "FAIL\n", done]), (101, [row(101, "b", "COMPLETED", "00:10:00", "0:0")]))
        rc, out, err = self.round("a", "b", extra=("--max-jobs", "1"))
        self.assertEqual(rc, 0, err)
        self.assertEqual(self.peak(), 1)
        self.assertIn("sacct failed", err)

    def test_max_jobs_below_one_is_refused(self):
        rc, out, err = self.round("a", extra=("--max-jobs", "0"))
        self.assertEqual(rc, 2, err)

    def test_each_check_is_submitted_detached_once_with_its_own_log(self):
        self.jobs((100, [row(100, "a", "COMPLETED", "00:10:00", "0:0")]), (101, [row(101, "b", "FAILED", "00:07:51", "1:0")]))
        rc, out, err = self.round("a", "b")
        self.assertEqual(self.submitted(), ["100.script", "101.script"], err)
        for n, check in ((100, "a"), (101, "b")):
            with open(os.path.join(self.sb, f"{n}.script")) as f:
                script = f.read()
            self.assertIn("tools/bootcheck/boot " + check, script)
            with open(os.path.join(self.sb, f"{n}.args")) as f:
                args = f.read().split("\n")
            self.assertEqual(args[args.index("-o") + 1], os.path.join(self.logs, f"{check}.log"))
        self.assertEqual(rc, 0, err)
        self.assertRegex(out, r"(?m)^a: ended normally: ")
        self.assertRegex(out, r"(?m)^b: ended nonzero: ")

    def test_a_job_killed_from_outside_is_not_run_and_never_a_timeout(self):
        # FAILED 0:9 with the step cancelled by the job owner, no guest result
        self.jobs((100, [row(100, "origin200-os-type", "FAILED", "00:00:41", "0:9")]),
                  (101, [row(101, "onyx2-prom-desktop", "FAILED", "00:10:28", "0:9")]))
        rc, out, err = self.round("origin200-os-type", "onyx2-prom-desktop")
        self.assertEqual(rc, 7, err)
        self.assertRegex(out, r"(?m)^origin200-os-type: not run: ")
        self.assertRegex(out, r"(?m)^onyx2-prom-desktop: not run: ")
        self.assertNotIn("timeout", (out + err).lower())

    def test_a_check_is_waited_for_while_its_job_runs(self):
        self.jobs((100, [row(100, "a", "PENDING", "00:00:00", "0:0", start="None"), row(100, "a", "RUNNING", "00:05:00", "0:0"),
                         row(100, "a", "COMPLETED", "00:25:00", "0:0")]))
        rc, out, err = self.round("a")
        self.assertEqual(rc, 0, err)
        self.assertRegex(out, r"(?m)^a: ended normally: ")

    def test_a_job_slurm_timed_out_is_the_only_timeout(self):
        self.jobs((100, [row(100, "a", "TIMEOUT", "04:00:00", "0:15")]), (101, [row(101, "b", "FAILED", "00:30:00", "0:9")]))
        rc, out, err = self.round("a", "b")
        self.assertRegex(out, r"(?m)^a: timeout: ")
        self.assertRegex(out, r"(?m)^b: not run: ")

    def test_a_launch_that_fails_is_named_and_not_retried(self):
        self.jobs((100, [row(100, "b", "COMPLETED", "00:10:00", "0:0")]))
        self.env["SBATCH_FAIL"] = "boot a"
        rc, out, err = self.round("a", "b")
        self.assertEqual(self.submitted(), ["100.script"], err)
        self.assertEqual(rc, 7)
        self.assertRegex(out, r"(?m)^a: not run: no job boot-a ")
        self.assertRegex(out, r"(?m)^no job: a$")
        self.assertRegex(out, r"(?m)^b: ended normally: ")

    def test_only_this_rounds_jobs_are_reported(self):
        # an older boot-a that ended normally must not stand in for a submission that never happened
        self.jobs((90, [row(90, "a", "COMPLETED", "00:10:00", "0:0", start="2026-12-17T10:00:00")]))
        self.env["SBATCH_FAIL"] = "boot a"
        rc, out, err = self.round("a")
        self.assertEqual(rc, 7)
        self.assertRegex(out, r"(?m)^a: not run: ")

    def test_killing_the_round_leaves_the_jobs_to_slurm(self):
        self.jobs((100, [row(100, "a", "RUNNING", "00:05:00", "0:0")]))
        p = self.start("a")
        try:
            end = time.monotonic() + 30
            while "100.script" not in self.submitted() and time.monotonic() < end:
                time.sleep(0.05)
            time.sleep(0.3)
            p.send_signal(signal.SIGTERM)
            p.communicate(timeout=30)
        finally:
            if p.poll() is None:
                p.kill()
                p.communicate()
        self.assertFalse(os.path.exists(os.path.join(self.sb, "scancel")), "the round cancelled a job that Slurm owns")

    def test_a_round_needs_checks_and_a_log_directory(self):
        r = subprocess.run([os.path.join(self.d, "tools/bootslot/round"), "--log-dir", self.logs], env=self.env, capture_output=True, text=True)
        self.assertEqual(r.returncode, 2)
        r = subprocess.run([os.path.join(self.d, "tools/bootslot/round"), "a"], env=self.env, capture_output=True, text=True)
        self.assertEqual(r.returncode, 2)


if __name__ == "__main__":
    unittest.main()
