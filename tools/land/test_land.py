import os
import runpy
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
TOOLS = os.path.dirname(HERE)
LAND = os.path.join(HERE, "land")
PAGE = "docs/status/ip32-o2.md"
GENERATORS = ("tools/gapsummary/gapsummary", "tools/statuspages/statuspages")

FIXTURE = {
    "docs/status/README.md": "# Status\n\n| Machine | Page |\n|---|---|\n| O2 | [O2](ip32-o2.md) |\n",
    "docs/status/features.md": "# Features\n\n[Status overview](README.md)\n\n## At a glance\n\n"
                               "| Machine | works | Notes |\n|---|---|---|\n| O2 | 0 | none |\n\n## O2 (IP32)\n\n"
                               "| Feature | State | Checks |\n|---|---|---|\n| Boot | works | `o2-boot` |\n",
    PAGE: "# O2\n\n[Status overview](README.md)\n\nProse.\n\n| Check | State |\n|---|---|\n| `o2-boot` | works |\n",
    "docs/status/gaps/README.md": "# Gaps\n\n| Stream | done | needs_code | total |\n|---|---|---|---|\n\n"
                                  "| Stream | S | M | L | total |\n|---|---|---|---|---|\n\n"
                                  "| Stream | never run | total |\n|---|---|---|\n| by hand | 7 | 7 |\n",
    "docs/status/gaps/ip32.md": "# O2 gaps\n\n| Id | Status | Size |\n|---|---|---|\n| A-1 | done | S |\n",
    "docs/status/gaps/ip30.md": "# Octane gaps\n\n| Id | Status | Size |\n|---|---|---|\n| B-1 | done | S |\n",
    "tools/release/iris.toml": '[[branch]]\nref = "refs/tags/v1"\nsha = "0123456789"\n',
    "tools/release/release.toml": 'qemu = "1"\n',
    "tools/bootcheck/checks/o2-boot.toml": "",
    "source.txt": "one\n",
}


def record(name, hour, verdict):
    return {f"docs/status/runs/{name}.toml":
            f'main = "{name}"\nqemu = "sgi-origami-1"\niris = "v1"\n[[run]]\ncheck = "o2-boot"\n'
            f'date = 2026-12-20T{hour:02}:00:00Z\nverdict = "{verdict}"\n'}


class LandTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.d = tmp.name
        self.env = {k: v for k, v in os.environ.items()
                    if not k.startswith(("GIT_", "SHOJI_")) and k not in ("DENYLIST", "XDG_CONFIG_HOME")}
        self.env.update(HOME=self.d, GIT_CONFIG_NOSYSTEM="1", PYTHONDONTWRITEBYTECODE="1",
                        GIT_AUTHOR_NAME="T", GIT_AUTHOR_EMAIL="t@localhost",
                        GIT_COMMITTER_NAME="T", GIT_COMMITTER_EMAIL="t@localhost")
        self.terms = os.path.join(self.d, ".config", "shoji", "private-terms")
        os.makedirs(os.path.dirname(self.terms))
        with open(self.terms, "w") as f:
            f.write("zzprivatename\n")
        self.origin, self.work, self.other = (os.path.join(self.d, n) for n in ("origin", "work", "other"))
        self.sh(self.d, "git", "init", "-q", "--bare", "-b", "main", self.origin)
        self.sh(self.d, "git", "clone", "-q", self.origin, self.work)
        for tool in ("gapsummary", "statuspages", "leakcheck"):
            shutil.copytree(os.path.join(TOOLS, tool), os.path.join(self.work, "tools", tool),
                            ignore=shutil.ignore_patterns("test_*", "__pycache__", "allow.txt"))
        self.commit(self.work, {**FIXTURE, **record("base", 1, "pass")}, "base")
        self.sh(self.work, "git", "push", "-q", "origin", "HEAD:main")
        self.sh(self.d, "git", "clone", "-q", self.origin, self.other)
        self.sh(self.work, "git", "checkout", "-q", "-b", "topic")

    def sh(self, cwd, *cmd, **env):
        return subprocess.run(cmd, cwd=cwd, env={**self.env, **env}, check=True, capture_output=True,
                              text=True).stdout.strip()

    def commit(self, repo, files, message, **env):
        for name, text in files.items():
            path = os.path.join(repo, name)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w") as f:
                f.write(text)
        for tool in GENERATORS:
            self.sh(repo, sys.executable, tool)
        self.sh(repo, "git", "add", "-A")
        date = "2026-12-21T00:00:00Z"
        self.sh(repo, "git", "commit", "-q", "-m", message,
                **{"GIT_AUTHOR_DATE": date, "GIT_COMMITTER_DATE": date, **env})

    def upstream(self, files):
        self.commit(self.other, files, "upstream change")
        self.sh(self.other, "git", "push", "-q", "origin", "HEAD:main")

    def read(self, repo, name):
        with open(os.path.join(repo, name)) as f:
            return f.read()

    def land(self, *args):
        return subprocess.run([sys.executable, LAND, "topic", *args], cwd=self.work, env=self.env,
                              capture_output=True, text=True)

    def main_sha(self):
        return self.sh(self.origin, "git", "rev-parse", "main")

    def assert_landed(self, result):
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn(f"main is now {self.main_sha()}", result.stdout)
        self.assertEqual(self.sh(self.work, "git", "symbolic-ref", "--short", "HEAD"), "topic")
        dates = self.sh(self.origin, "git", "log", "--format=%ad|%cd", "main").split("\n")
        self.assertEqual([d for d in dates if len(set(d.split("|"))) != 1], [])

    def assert_refused(self, result, why):
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(why, result.stderr)
        self.assertEqual(self.sh(self.work, "git", "symbolic-ref", "--short", "HEAD"), "topic")
        self.assertEqual(self.sh(self.work, "git", "status", "--porcelain"), "")

    def test_a_fast_forward_lands(self):
        self.commit(self.work, {"source.txt": "two\n"}, "change")
        self.assert_landed(self.land())
        self.assertEqual(self.sh(self.origin, "git", "show", "main:source.txt"), "two")

    def test_generated_conflicts_are_resolved_and_prose_from_both_sides_kept(self):
        self.commit(self.work, {**record("mine", 3, "fail"),
                                PAGE: self.read(self.work, PAGE).replace("Prose.", "Branch prose."),
                                "docs/status/gaps/ip32.md": FIXTURE["docs/status/gaps/ip32.md"]
                                + "| A-2 | needs_code | M |\n"}, "branch run")
        self.upstream({**record("theirs", 2, "pass"),
                       "docs/status/gaps/ip30.md": FIXTURE["docs/status/gaps/ip30.md"] + "| B-2 | done | L |\n"})
        self.assert_landed(self.land())
        self.sh(self.other, "git", "pull", "-q", "--rebase")
        self.assertIn("Branch prose.", self.read(self.other, PAGE))
        self.assertIn("Failing: `o2-boot`", self.read(self.other, PAGE))
        self.assertIn("failing <!-- works -->", self.read(self.other, "docs/status/features.md"))
        gaps = self.read(self.other, "docs/status/gaps/README.md")
        self.assertIn("| **all** | **3** | **1** | **4** |", gaps)
        self.assertIn("| by hand | 7 | 7 |", gaps)

    def test_a_prose_conflict_on_a_status_page_aborts(self):
        self.commit(self.work, {PAGE: self.read(self.work, PAGE).replace("Prose.", "Mine.")}, "mine")
        self.upstream({PAGE: self.read(self.other, PAGE).replace("Prose.", "Theirs.")})
        before = self.main_sha()
        self.assert_refused(self.land(), f"resolve by hand: {PAGE}")
        self.assertEqual(self.main_sha(), before)

    def test_a_conflict_elsewhere_aborts_and_names_the_file(self):
        self.commit(self.work, {"source.txt": "mine\n"}, "mine")
        self.upstream({"source.txt": "theirs\n"})
        before = self.main_sha()
        self.assert_refused(self.land(), "resolve by hand: source.txt")
        self.assertEqual(self.main_sha(), before)

    def test_a_committer_date_mismatch_is_refused(self):
        self.commit(self.work, {"source.txt": "two\n"}, "change", GIT_COMMITTER_DATE="2026-12-22T00:00:00Z")
        # the tool's own rebase rewrites dates, so the check is only reachable directly
        probe = "import runpy, sys; runpy.run_path(sys.argv[1])['check_commits']()"
        p = subprocess.run([sys.executable, "-c", probe, LAND], cwd=self.work, env=self.env,
                           capture_output=True, text=True)
        self.assertIn("committer date differs from author date", p.stderr)
        self.assert_landed(self.land())

    def test_a_trailer_is_refused(self):
        for trailer in ("Co-Authored-By", "Signed-off-by"):
            with self.subTest(trailer):
                self.commit(self.work, {"source.txt": trailer}, f"change\n\n{trailer}: X <x@localhost>")
                self.assert_refused(self.land(), "trailer")
                self.sh(self.work, "git", "reset", "-q", "--hard", "origin/main")

    def test_a_private_name_is_refused_without_being_printed(self):
        self.commit(self.work, {"source.txt": "on zzprivatename\n"}, "change")
        result = self.land()
        self.assert_refused(result, "leakcheck")
        self.assertNotIn("zzprivatename", result.stdout + result.stderr)

    def test_a_missing_private_term_list_is_refused(self):
        self.commit(self.work, {"source.txt": "two\n"}, "change")
        os.remove(self.terms)
        before = self.main_sha()
        self.assert_refused(self.land(), "no private term list")
        self.assertEqual(self.main_sha(), before)

    def test_a_dry_run_does_not_push(self):
        self.commit(self.work, {"source.txt": "two\n"}, "change")
        before = self.main_sha()
        result = self.land("--dry-run")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("would push", result.stdout)
        self.assertEqual(self.main_sha(), before)

    def test_main_moving_during_the_push_is_retried(self):
        self.commit(self.work, {"source.txt": "two\n"}, "change")
        self.commit(self.other, {"other.txt": "x\n"}, "racing change")
        hook = os.path.join(self.work, ".git", "hooks", "pre-push")
        with open(hook, "w") as f:
            f.write(f'#!/bin/sh\nrm "$0"\nenv -u GIT_DIR git -C "{self.other}" push -q origin HEAD:main\n')
        os.chmod(hook, 0o755)
        result = self.land()
        self.assert_landed(result)
        self.assertIn("main moved", result.stderr)
        self.assertEqual(self.sh(self.origin, "git", "show", "main:other.txt"), "x")


if __name__ == "__main__":
    unittest.main()
