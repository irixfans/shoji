"""engine puts containers started in a Slurm job into the job's cgroup (python3 -I tools/toolchain/test_engine.py)."""
import importlib.machinery
import importlib.util
import pathlib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("engine", str(HERE / "engine"))
engine = importlib.util.module_from_spec(importlib.util.spec_from_loader("engine", loader))
loader.exec_module(engine)

JOB = {"SLURM_JOB_ID": "4242"}
LEAD = ["--cgroups=disabled", "--label", "slurm.job_id=4242"]


class EngineTest(unittest.TestCase):
    def test_run_in_a_job_leaves_podmans_cgroup_manager_out(self):
        argv = ["run", "--rm", "--userns=keep-id", "-e", "A=1", "-v", "/w:/w", "img", "sh", "-c", "true"]
        self.assertEqual(engine.rewrite(argv, JOB), ["run"] + LEAD + argv[1:])

    def test_resource_flags_podman_refuses_are_dropped_in_every_spelling(self):
        argv = ["create", "--memory", "8g", "--memory=4g", "-m", "1g", "-m512m", "--cpus", "4", "--cpuset-cpus=0-3", "--pids-limit", "100", "--oom-kill-disable",
                "--cgroup-parent", "x", "--cgroups", "enabled", "--rm", "img"]
        self.assertEqual(engine.rewrite(argv, JOB), ["create"] + LEAD + ["--rm", "img"])

    def test_a_flag_value_that_looks_like_the_image_is_not_the_image(self):
        argv = ["run", "-e", "memory", "--name", "m", "--memory", "2g", "img", "--memory", "9"]
        self.assertEqual(engine.rewrite(argv, JOB), ["run"] + LEAD + ["-e", "memory", "--name", "m", "img", "--memory", "9"])

    def test_the_container_command_is_left_as_given(self):
        argv = ["run", "img", "sh", "-c", "--cpus 3 --memory 1g"]
        self.assertEqual(engine.rewrite(argv, JOB), ["run"] + LEAD + argv[1:])

    def test_outside_a_job_podman_gets_what_the_caller_wrote(self):
        argv = ["run", "--rm", "--memory", "8g", "img"]
        self.assertEqual(engine.rewrite(argv, {}), argv)
        self.assertEqual(engine.rewrite(argv, {"SLURM_JOB_ID": ""}), argv)

    def test_other_subcommands_pass_through_in_a_job(self):
        for argv in (["build", "--memory", "48g", "-t", "x", "."], ["image", "exists", "x"], ["unshare", "rm", "-rf", "d"]):
            self.assertEqual(engine.rewrite(argv, JOB), argv)


if __name__ == "__main__":
    unittest.main()
