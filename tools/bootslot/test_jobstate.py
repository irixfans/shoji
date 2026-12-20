import os, subprocess, tempfile, unittest

HERE = os.path.dirname(os.path.abspath(__file__))
JOBSTATE = os.path.join(HERE, "jobstate")
# a stand-in for sacct: prints $SACCT_ROWS and records its arguments
FAKE_SACCT = """#!/bin/bash
printf '%s\\n' "$@" >"$SACCT_LOG"
for a in "$@"; do case $a in --name=*) want=${a#--name=} ;; esac; done
if [ -n "$want" ]; then printf '%s' "$SACCT_ROWS" | awk -F'|' -v n="$want" '$2 == n'; else printf '%s' "$SACCT_ROWS"; fi
"""


def row(job, state, elapsed, exit_code, limit="04:00:00", name="boot-octane-logon", start="2026-12-18T15:00:00"):
    return f"{job}|{name}|{state}|{elapsed}|{limit}|{exit_code}|{start}\n"


class JobstateCase(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        bin_dir = os.path.join(self.tmp.name, "bin")
        os.makedirs(bin_dir)
        with open(os.path.join(bin_dir, "sacct"), "w") as f:
            f.write(FAKE_SACCT)
        os.chmod(os.path.join(bin_dir, "sacct"), 0o755)
        self.log = os.path.join(self.tmp.name, "sacct.log")
        self.env = dict(os.environ, PATH=bin_dir + ":" + os.environ["PATH"], SACCT_LOG=self.log)

    def run_jobstate(self, rows, *args):
        r = subprocess.run([JOBSTATE, *args], env=dict(self.env, SACCT_ROWS=rows), capture_output=True, text=True)
        return r.returncode, r.stdout


class JobstateTest(JobstateCase):
    def test_the_cancelled_boot_of_a_stopped_agent_is_a_harness_fault(self):
        # a batch job: the run agent returned after 81 seconds and its background srun was killed
        rc, out = self.run_jobstate(row(317071, "FAILED", "00:01:21", "0:9"), "octane-logon")
        self.assertEqual(rc, 5)
        self.assertIn("harness fault", out)
        self.assertIn("FAILED", out)
        self.assertIn("00:01:21", out)
        self.assertIn("04:00:00", out)

    def test_a_job_slurm_cancelled_is_a_harness_fault(self):
        rc, out = self.run_jobstate(row(5, "CANCELLED by 1004", "00:03:00", "0:15"), "octane-logon")
        self.assertEqual(rc, 5)
        self.assertIn("harness fault", out)

    def test_a_job_cancelled_while_pending_was_never_run(self):
        # a batch job: cancelled by the driver's own uid 8 seconds after it was queued; sacct has no start time
        rc, out = self.run_jobstate(row(317122, "CANCELLED by 1004", "00:00:00", "0:0", name="boot-onyx2-le-prom-desktop", start="None"), "onyx2-le-prom-desktop")
        self.assertEqual(rc, 7)
        self.assertIn("not run", out)
        self.assertIn("CANCELLED by 1004", out)
        self.assertIn("while pending", out)
        self.assertNotIn("harness fault", out)
        self.assertNotIn("timeout", out.lower())

    def test_any_job_that_ended_before_it_started_was_never_run(self):
        for state, start in (("CANCELLED", "Unknown"), ("FAILED", "None"), ("NODE_FAIL", "None")):
            rc, out = self.run_jobstate(row(6, state, "00:00:00", "0:0", start=start), "octane-logon")
            self.assertEqual(rc, 7, state)
            self.assertIn(f"Slurm state {state}", out)

    def test_a_job_cancelled_after_it_started_is_still_a_harness_fault(self):
        rc, out = self.run_jobstate(row(5, "CANCELLED by 1004", "00:00:30", "0:15", start="2026-12-18T15:00:00"), "octane-logon")
        self.assertEqual(rc, 5)

    def test_a_pending_or_running_job_has_no_result_yet(self):
        for state in ("PENDING", "RUNNING", "CONFIGURING", "COMPLETING"):
            rc, out = self.run_jobstate(row(7, state, "00:10:00", "0:0"), "octane-logon")
            self.assertEqual(rc, 3, state)
            self.assertIn("not finished", out)
            self.assertNotIn("timeout", out.lower())

    def test_only_slurms_own_timeout_is_a_timeout(self):
        rc, out = self.run_jobstate(row(8, "TIMEOUT", "04:00:00", "0:15"), "octane-logon")
        self.assertEqual(rc, 4)
        self.assertIn("timeout", out)

    def test_a_check_that_exited_nonzero_is_a_result_to_read_in_its_log(self):
        rc, out = self.run_jobstate(row(9, "FAILED", "00:07:51", "1:0"), "octane-logon")
        self.assertEqual(rc, 1)
        self.assertNotIn("harness fault", out)
        self.assertIn("exited 1", out)

    def test_a_completed_job_ends_normally(self):
        rc, out = self.run_jobstate(row(10, "COMPLETED", "00:17:50", "0:0"), "octane-logon")
        self.assertEqual(rc, 0)
        self.assertIn("COMPLETED", out)

    def test_an_out_of_memory_kill_is_inconclusive(self):
        rc, out = self.run_jobstate(row(11, "OUT_OF_MEMORY", "00:20:00", "0:125"), "octane-logon")
        self.assertEqual(rc, 6)
        self.assertIn("inconclusive", out)

    def test_the_newest_job_of_the_name_is_the_one_reported(self):
        rows = row(313381, "FAILED", "00:07:51", "1:0") + row(317071, "FAILED", "00:01:21", "0:9") + row(315340, "COMPLETED", "00:17:50", "0:0")
        rc, out = self.run_jobstate(rows, "octane-logon")
        self.assertEqual(rc, 5)
        self.assertIn("317071", out)

    def test_a_named_job_is_asked_for_by_its_boot_job_name(self):
        self.run_jobstate(row(1, "RUNNING", "00:00:01", "0:0"), "octane-logon", "--since", "2026-12-18T15:00:00")
        with open(self.log) as f:
            argv = f.read().split("\n")
        self.assertIn("--name=boot-octane-logon", argv)
        self.assertIn("2026-12-18T15:00:00", argv)

    def test_a_job_id_is_asked_for_by_id(self):
        rc, out = self.run_jobstate(row(317071, "FAILED", "00:01:21", "0:9"), "--job", "317071")
        self.assertEqual(rc, 5)
        with open(self.log) as f:
            self.assertIn("--jobs=317071", f.read().split("\n"))

    def test_no_such_job_is_reported_not_guessed(self):
        rc, out = self.run_jobstate("", "octane-logon")
        self.assertEqual(rc, 2)
        self.assertIn("no job", out)

    def test_wait_returns_as_soon_as_the_job_ends(self):
        rc, out = self.run_jobstate(row(12, "COMPLETED", "00:17:50", "0:0"), "octane-logon", "--wait", "30")
        self.assertEqual(rc, 0)

    def test_wait_gives_up_on_a_running_job_without_calling_it_a_result(self):
        rc, out = self.run_jobstate(row(13, "RUNNING", "00:05:00", "0:0"), "octane-logon", "--wait", "1", "--interval", "1")
        self.assertEqual(rc, 3)
        self.assertIn("not finished", out)

    def test_label_names_a_kill_from_outside_a_harness_fault_and_only_slurms_timeout_a_timeout(self):
        # a batch job (onyx350-usb) was cancelled 38 minutes into a 4 hour limit; the round's header called it a timeout
        for rows, want, code in ((row(320134, "FAILED", "00:38:43", "0:9"), "harness fault", 5),
                                 (row(8, "TIMEOUT", "04:00:00", "0:15"), "timeout", 4),
                                 (row(9, "FAILED", "00:07:51", "1:0"), "check failed", 1),
                                 (row(10, "COMPLETED", "00:17:50", "0:0"), "ended normally", 0),
                                 (row(11, "RUNNING", "00:10:00", "0:0"), "not finished", 3)):
            rc, out = self.run_jobstate(rows, "--job", "1", "--label")
            self.assertEqual((rc, out), (code, want + "\n"))


class RoundTest(JobstateCase):
    """--round CHECK...: one line per check of a round's list, so a check that produced no guest result is never filed as a failure or a timeout."""

    def round(self, rows, *checks, extra=()):
        return self.run_jobstate(rows, "--round", *checks, *extra)

    def test_a_job_killed_in_its_second_minute_is_not_run(self):
        # a batch job: the run agent returned at 20:09:24 and Slurm cancelled the step 79 seconds after it started
        rc, out = self.round(row(317861, "FAILED", "00:01:19", "0:9", name="boot-indigo2-le-prom-desktop", start="2026-12-18T20:08:05"), "indigo2-le-prom-desktop")
        self.assertEqual(rc, 7)
        self.assertRegex(out, r"^indigo2-le-prom-desktop: not run: ")
        self.assertIn("317861", out)
        self.assertNotIn("timeout", out.lower())

    def test_a_job_cancelled_while_pending_is_not_run(self):
        # a batch job: cancelled 25 seconds after submission, never started
        rc, out = self.round(row(317852, "CANCELLED by 1004", "00:00:00", "0:0", name="boot-indigo2-r5000-desktop", start="None"), "indigo2-r5000-desktop")
        self.assertEqual(rc, 7)
        self.assertRegex(out, r"^indigo2-r5000-desktop: not run: ")
        self.assertIn("CANCELLED by 1004", out)

    def test_a_check_with_no_job_is_not_run_and_named(self):
        # indigo2-gdi in round 3: its launch line failed in the shell, so bootslot never submitted it
        rows = row(317864, "COMPLETED", "00:25:43", "0:0", name="boot-indigo2-net")
        rc, out = self.round(rows, "indigo2-net", "indigo2-gdi")
        self.assertEqual(rc, 7)
        self.assertRegex(out, r"(?m)^indigo2-gdi: not run: no job boot-indigo2-gdi ")
        self.assertIn("never submitted", out)
        self.assertRegex(out, r"(?m)^indigo2-net: ended normally")
        self.assertRegex(out, r"(?m)^no job: indigo2-gdi$")

    def test_a_round_whose_checks_all_have_results_exits_zero(self):
        rows = row(1, "COMPLETED", "00:25:43", "0:0", name="boot-a") + row(2, "FAILED", "00:07:51", "1:0", name="boot-b") + row(3, "TIMEOUT", "04:00:00", "0:15", name="boot-c")
        rc, out = self.round(rows, "a", "b", "c")
        self.assertEqual(rc, 0)
        self.assertRegex(out, r"(?m)^b: ended nonzero: .*the command exited 1")
        self.assertRegex(out, r"(?m)^c: timeout: ")
        self.assertNotIn("not run", out)

    def test_a_running_check_is_not_finished_and_not_a_result(self):
        rc, out = self.round(row(4, "RUNNING", "00:10:00", "0:0", name="boot-a"), "a")
        self.assertEqual(rc, 3)
        self.assertRegex(out, r"(?m)^a: not finished")

    def test_a_check_not_run_outranks_one_still_running(self):
        rows = row(4, "RUNNING", "00:10:00", "0:0", name="boot-a")
        rc, out = self.round(rows, "a", "b")
        self.assertEqual(rc, 7)

    def test_each_check_is_looked_up_by_its_own_job_name(self):
        rows = row(10, "COMPLETED", "00:01:00", "0:0", name="boot-a") + row(11, "FAILED", "00:01:19", "0:9", name="boot-b")
        rc, out = self.round(rows, "a", "b")
        self.assertRegex(out, r"(?m)^a: ended normally: ")
        self.assertRegex(out, r"(?m)^b: not run")

    def test_a_round_needs_checks_and_takes_no_job_id(self):
        self.assertEqual(self.run_jobstate("", "--round")[0], 2)
        self.assertEqual(self.run_jobstate("", "--round", "a", "--job", "5")[0], 2)


if __name__ == "__main__":
    unittest.main()
