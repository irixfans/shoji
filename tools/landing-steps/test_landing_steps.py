import importlib.machinery
import importlib.util
import os
import re
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
loader = importlib.machinery.SourceFileLoader("landing_steps", str(HERE / "landing-steps"))
spec = importlib.util.spec_from_loader("landing_steps", loader)
landing = importlib.util.module_from_spec(spec)
loader.exec_module(landing)
tloader = importlib.machinery.SourceFileLoader("trace_opens", str(HERE / "trace-opens"))
tspec = importlib.util.spec_from_loader("trace_opens", tloader)
trace = importlib.util.module_from_spec(tspec)
tloader.exec_module(trace)

CHECK, IMAGES = landing.groups(ROOT)
ALL = CHECK + IMAGES


def want(*proms, images=False):
    """The `check` steps with only the named PROM steps among them, then the image steps if asked."""
    return [s for s in CHECK if s not in landing.INPUTS or s in proms] + (IMAGES if images else [])


def git(repo, *args):
    subprocess.run(["git", "-C", str(repo), "-c", "user.name=t", "-c", "user.email=t@t", *args], check=True, capture_output=True)


class DiffTests(unittest.TestCase):
    def repo(self):
        d = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, d, True)
        git(d, "init", "-q", "-b", "main")
        files = ("drivers/a/lib.rs", "ip27/prom/src/main.rs", "ip35/prom/src/main.rs", "tools/build", "README.md", "docs/a.md")
        for f in files:
            (d / f).parent.mkdir(parents=True, exist_ok=True)
            (d / f).write_text("x")
        (d / "tools/toolchain").mkdir(parents=True, exist_ok=True)
        shutil.copy(ROOT / "tools/toolchain/build-all.sh", d / "tools/toolchain/build-all.sh")
        (d / ".gitignore").write_text("ignored/\n")
        git(d, "add", "-A")
        git(d, "commit", "-qm", "base")
        git(d, "branch", "base")
        return d

    def edit(self, d, *edits, remove=()):
        for f in edits:
            (d / f).parent.mkdir(parents=True, exist_ok=True)
            with open(d / f, "a") as fh:
                fh.write("\n# y\n")
        for f in remove:
            (d / f).unlink()

    def steps_after(self, *edits, remove=()):
        d = self.repo()
        self.edit(d, *edits, remove=remove)
        git(d, "add", "-A")
        git(d, "commit", "-qm", "change", "--allow-empty")
        return landing.steps("base", d)

    def test_the_steps_start_from_the_check_set_in_build_all(self):
        self.assertEqual(CHECK[:2], ["tooling", "host-tests"])
        self.assertIn("firmware", CHECK)
        self.assertEqual(self.steps_after("README.md"), want())

    def test_a_docs_or_empty_diff_runs_no_prom_step_and_no_image(self):
        self.assertEqual(self.steps_after("docs/a.md", "README.md"), want())
        self.assertEqual(self.steps_after(), want())

    def test_a_driver_diff_adds_the_images_and_no_prom_step(self):
        self.assertEqual(self.steps_after("drivers/a/lib.rs"), want(images=True))
        self.assertEqual(self.steps_after("ip32/hal/src/lib.rs"), want(images=True))

    def test_a_crate_diff_adds_the_images_and_the_octane_prom_that_builds_with_the_v12_crates(self):
        self.assertEqual(self.steps_after("crates/odsy/src/lib.rs"), want("ip30prom", images=True))

    def test_each_cpu_prom_runs_for_its_own_sources_only(self):
        for step, path in (("ip27prom", "ip27/prom/src/main.rs"), ("ip35prom", "ip35/prom/src/main.rs"),
                           ("io6prom", "ip27/baseio/src/lib.rs"), ("ip35baseio", "ip35/baseio/src/lib.rs"), ("ip30prom", "ip30/prom/src/lib.rs"),
                           ("ip24prom", "ip22/prom/src/lib.rs")):
            self.assertEqual(self.steps_after(path), want(step), path)

    def test_the_o2_prom_runs_for_its_own_sources_and_the_ip32_workspace_images_with_it(self):
        self.assertEqual(self.steps_after("ip32/prom/sloader/src/lib.rs"), want("ip32prom", images=True))

    def test_a_prom_source_change_asks_for_no_image(self):
        self.assertNotIn("hals", self.steps_after("ip27/prom/src/main.rs"))

    def test_the_packer_and_the_diff_harness_run_every_prom(self):
        every = want(*landing.INPUTS)
        for f in ("tools/pack/freelink.py", "tools/promdiff/harness.py"):
            self.assertEqual(self.steps_after(f), every, f)

    def test_the_ip27_target_specs_and_overlay_tool_reach_the_proms_that_borrow_them(self):
        self.assertEqual(self.steps_after("ip27/prom/targets/mips64-r10000-none.json"), want("ip27prom", "io6prom", "ip30prom", "ip35prom", "ip35baseio"))
        self.assertEqual(self.steps_after("ip27/prom/tools/ovf_layout.py"), want("ip27prom", "ip35prom"))

    def test_a_deleted_prom_file_counts(self):
        self.assertEqual(self.steps_after(remove=["ip35/prom/src/main.rs"]), want("ip35prom"))

    def test_a_rename_out_of_a_prom_counts_the_old_path(self):
        d = self.repo()
        (d / "docs").mkdir(exist_ok=True)
        git(d, "mv", "ip35/prom/src/main.rs", "docs/moved.md")
        git(d, "commit", "-qm", "move")
        self.assertEqual(landing.steps("base", d), want("ip35prom"))

    def test_a_build_script_change_runs_every_step(self):
        for f in ("tools/toolchain/build-all.sh", "tools/toolchain/Containerfile", "tools/build", "tools/landing-steps/landing-steps"):
            self.assertEqual(self.steps_after(f), ALL, f)

    def test_an_unknown_or_unusable_base_runs_every_step(self):
        d = self.repo()
        for base in ("no-such-ref", "", "--output=x"):
            self.assertEqual(landing.steps(base, d), ALL, base)
        self.assertEqual(landing.steps("base", d / "not-a-repo"), ["all"])

    def test_unrelated_histories_run_every_step(self):
        d = self.repo()
        git(d, "checkout", "-q", "--orphan", "other")
        git(d, "commit", "-qm", "root", "--allow-empty")
        self.assertEqual(landing.steps("base", d), ALL)

    def test_uncommitted_edits_count(self):
        d = self.repo()
        self.edit(d, "ip27/prom/src/main.rs")
        self.assertEqual(landing.steps("base", d), want("ip27prom"))
        git(d, "add", "-A")
        self.assertEqual(landing.steps("base", d), want("ip27prom"))

    def test_an_untracked_file_counts_and_an_ignored_one_does_not(self):
        d = self.repo()
        self.edit(d, "ip35/prom/src/new.rs", "ignored/ip35/prom/x")
        self.assertEqual(landing.steps("base", d), want("ip35prom"))
        (d / "ip35/prom/src/new.rs").unlink()
        self.assertEqual(landing.steps("base", d), want())

    def test_the_diff_is_from_the_merge_base_not_the_bases_tip(self):
        d = self.repo()
        git(d, "checkout", "-q", "-b", "work")
        self.edit(d, "drivers/a/lib.rs")
        git(d, "commit", "-qam", "driver")
        git(d, "checkout", "-q", "main")
        self.edit(d, "ip27/prom/src/main.rs")
        git(d, "commit", "-qam", "prom landed meanwhile")
        git(d, "checkout", "-q", "work")
        self.assertEqual(landing.steps("main", d), want(images=True))


class TraceTests(unittest.TestCase):
    def test_parse_resolves_relative_paths_against_the_directory_fd_the_cwd_and_a_parents_cwd(self):
        log = [
            '7 chdir("/src/tools/pack") = 0',
            '7 clone(child_stack=NULL, flags=SIGCHLD) = 8',
            '8 openat(AT_FDCWD</somewhere/else>, "a.py", O_RDONLY) = 3</somewhere/else/a.py>',
            '8 stat("freelink.py", {...}) = 0',
            '8 openat(3</src/ip27/prom>, "data.txt", O_RDONLY) = 4</src/ip27/prom/data.txt>',
            '9 stat("lonely.py", {...}) = 0',
            '8 openat(AT_FDCWD</src>, "nope", O_RDONLY) = -1 ENOENT (No such file or directory)',
            '8 openat(AT_FDCWD</x>, "/src/tools/build", O_RDONLY <unfinished ...>',
            '8 <... openat resumed>) = 3',
            '8 write(1, "/src/never", 4) = 4',
        ]
        self.assertEqual(trace.parse(log), ["ip27/prom/data.txt", "nope", "tools/build", "tools/pack/freelink.py"])

    def test_fchdir_moves_the_cwd_and_a_failed_chdir_does_not(self):
        log = [
            '5 fchdir(3</src/ip35/prom>) = 0',
            '5 stat("build.rs", {...}) = 0',
            '6 chdir("/src/tools/pack") = -1 EACCES (Permission denied)',
            '6 stat("x.py", {...}) = 0',
            '7 fchdir(4</src/tools/pack>) = -1 EBADF (Bad file descriptor)',
            '7 stat("y.py", {...}) = 0',
        ]
        self.assertEqual(trace.parse(log), ["ip35/prom/build.rs"])

    def test_mounts_name_the_payloads_and_refuse_paths_ctr_would_split(self):
        out = trace.mounts("/usr/bin/strace", {"IP27PROM_PAYLOAD": "/b/p.bin"})
        self.assertEqual(out, "--cap-add SYS_PTRACE -v /usr/bin/strace:/strace:ro -v /b/p.bin:/IP27PROM_PAYLOAD.bin:ro -e IP27PROM_PAYLOAD=/IP27PROM_PAYLOAD.bin")
        for bad in ("/b/a b.bin", "/b/a:b.bin"):
            with self.assertRaises(SystemExit):
                trace.mounts("/usr/bin/strace", {"IP35PROM_PAYLOAD": bad})
        with self.assertRaises(SystemExit):
            trace.mounts("/opt/my tools/strace", {})


def script_paths(text, names, extra=()):
    """The repository paths /src/... and $root/... that the named shell functions (and the extra scripts) mention."""
    body = ""
    for n in names:
        m = re.search(r"^%s\(\) \{\n(.*?)^\}" % n, text, re.S | re.M)
        body += m[1]
    for e in extra:
        body += (ROOT / e).read_text()
    out = set(re.findall(r"/src/([\w./-]*\w)", body)) | set(re.findall(r"\$root/([\w./-]*\w)", body))
    return {p for p in out if "$" not in p}


class InputTests(unittest.TestCase):
    """Files the scripts name, and (with LANDING_STEPS_OPENED set to a directory of trace-opens lists) files the builds open."""
    free = ("in_%s", "free_link_check", "le_free_link")
    steps = {
        "ip27prom": (tuple(f % "ip27prom" if "%" in f else f for f in free), ("ip27/prom/build.sh", "ip27/prom/unpack/build.sh")),
        "ip35prom": (tuple(f % "ip35prom" if "%" in f else f for f in free), ("ip35/prom/build.sh",)),
        "io6prom": (("in_io6prom",), ("ip27/baseio/build.sh",)),
        "ip35baseio": (("in_ip35baseio",), ("ip35/baseio/build.sh",)),
        "ip30prom": (("in_ip30prom",), ("ip30/prom/build.sh",)),
        "ip24prom": (("in_ip24prom",), ("ip22/prom/build.sh",)),
        "ip32prom": (("in_ip32prom",), ()),
    }
    traced = ("ip27prom", "ip35prom")

    def inputs(self, step, path):
        return step in landing.steps_for_files([path + "/x" if (ROOT / path).is_dir() else path], CHECK, IMAGES)

    def test_every_cpu_prom_step_has_an_input_set_and_every_set_a_step(self):
        self.assertEqual(sorted(s for s in CHECK if s.endswith(("prom", "baseio"))), sorted(landing.INPUTS))
        self.assertEqual(sorted(self.steps), sorted(landing.INPUTS))

    def test_every_path_a_step_script_names_is_an_input(self):
        text = (ROOT / "tools/toolchain/build-all.sh").read_text()
        for step, (funcs, scripts) in self.steps.items():
            paths = script_paths(text, funcs, scripts)
            self.assertIn({"ip35baseio": "tools/pack/overlay.py"}.get(step, "tools/promdiff/run.py" if step not in self.traced else "tools/pack/freelink.py"), paths)
            for p in paths:
                self.assertTrue(self.inputs(step, p), f"{step} names {p}, which landing-steps would not run it for")

    def test_the_target_spec_the_other_build_scripts_copy_is_an_input(self):
        for step, script, ref in (("io6prom", "ip27/baseio/build.sh", "/../prom/targets/mips64-r10000-none"),
                                  ("ip35baseio", "ip35/baseio/build.sh", "ip27/prom/targets/mips64-r10000-none"),
                                  ("ip30prom", "ip30/prom/build.sh", "ip27/prom/targets/$target.json"),
                                  ("ip35prom", "ip35/prom/build.sh", "ip27/prom/targets/$json")):
            self.assertIn(ref, (ROOT / script).read_text())
            self.assertTrue(self.inputs(step, "ip27/prom/targets/mips64-r10000-none.json"), step)
        # the little-endian Octane build copies the little-endian spec
        self.assertTrue(self.inputs("ip30prom", "ip27/prom/targets/mips64el-r10000-none.json"))

    def test_every_file_a_traced_build_opened_is_an_input(self):
        d = os.environ.get("LANDING_STEPS_OPENED")
        if not d:
            self.skipTest("set LANDING_STEPS_OPENED to the directory trace-opens wrote ip27prom.opened and ip35prom.opened to")
        tracked = set(subprocess.run(["git", "-C", str(ROOT), "ls-files"], capture_output=True, text=True, check=True).stdout.split("\n"))
        for step in self.traced:
            opened = (Path(d) / f"{step}.opened").read_text().split()
            files = [p for p in opened if p in tracked]
            self.assertIn(f"{step[:4]}/prom/build.sh", files)
            self.assertIn("tools/promdiff/run.py", files)
            missed = [p for p in files if not self.inputs(step, p) and not landing.matches(p, landing.EVERYTHING)]
            self.assertEqual(missed, [], f"{step} opened files landing-steps would not run it for")


if __name__ == "__main__":
    unittest.main()
