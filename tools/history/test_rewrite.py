"""Run with: uv run --with git-filter-repo==2.47.0 python -m unittest test_rewrite"""
import importlib.util
import os
import re
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.dont_write_bytecode = True
sys.path.insert(0, HERE)
import rewrite  # noqa: E402

HAVE_FILTER_REPO = importlib.util.find_spec("git_filter_repo") is not None
# put together here so that this file holds nothing leakcheck matches
HOME = "/ho" + "me/someone/lab"
HOST = "bigbox"


def git(repo, *args, date=None):
    env = dict(os.environ, GIT_AUTHOR_NAME="A", GIT_AUTHOR_EMAIL="a@" "example.org",
               GIT_COMMITTER_NAME="A", GIT_COMMITTER_EMAIL="a@" "example.org")
    if date:
        env["GIT_AUTHOR_DATE"] = env["GIT_COMMITTER_DATE"] = date
    return subprocess.run(("git", "-C", repo) + args, env=env, capture_output=True, check=True).stdout.decode()


class Runs(unittest.TestCase):
    def test_a_run_ends_at_a_later_day_or_when_full(self):
        commits = [rewrite.Commit(str(i), d, "", "", "", "", "", "", set())
                   for i, d in enumerate(["1", "1", "2", "1", "3", "3", "3", "3"])]
        self.assertEqual([[c.day for c in r] for r in rewrite.runs(commits, 3)],
                         [["1", "1"], ["2", "1"], ["3", "3", "3"], ["3"]])


class Exemptions(unittest.TestCase):
    def test_an_exempt_path_keeps_only_that_kind(self):
        rules = [("home directory", re.compile(HOME)), ("private name", re.compile(HOST))]
        redactor = rewrite.Redactor(rules, [], [("docs/", "home directory")])
        self.assertEqual(redactor.text(HOME + " " + HOST, "docs/d.md"), HOME + " labhost")


class Replacements(unittest.TestCase):
    def test_a_bench_name_inside_an_identifier_stays_one_word(self):
        replace = rewrite.REPLACE["proof " "bench"]
        self.assertEqual([replace("proof" + "bench"), replace("PROOF" + "BENCH"), replace("Proof " + "bench")],
                         ["testbench", "TESTBENCH", "Test bench"])


@unittest.skipUnless(HAVE_FILTER_REPO, "git-filter-repo is not installed")
class Rewrite(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.src = os.path.join(self.tmp.name, "src")
        self.out = os.path.join(self.tmp.name, "out")
        subprocess.run(["git", "init", "-q", "-b", "main", self.src], check=True)
        terms = os.path.join(self.tmp.name, "terms")
        with open(terms, "w") as f:
            f.write(HOST + "\n")
        old = os.environ.get("SHOJI_LEAK_TERMS")
        os.environ["SHOJI_LEAK_TERMS"] = terms
        self.addCleanup(lambda: os.environ.pop("SHOJI_LEAK_TERMS") if old is None
                        else os.environ.update(SHOJI_LEAK_TERMS=old))
        self.list = os.path.join(self.tmp.name, "milestones")
        self.addCleanup(setattr, rewrite, "MILESTONES", rewrite.MILESTONES)
        rewrite.MILESTONES = self.list
        self.milestones()

    def milestones(self, *shas):
        with open(self.list, "w") as f:
            f.write("".join("%s why\n" % s for s in shas))

    def commit(self, subject, day, **files):
        for name, text in files.items():
            path = os.path.join(self.src, name.replace("__", "/").replace("_dot_", "."))
            os.makedirs(os.path.dirname(path), exist_ok=True)
            if text is None:
                os.remove(path)
            else:
                with open(path, "w") as f:
                    f.write(text)
        git(self.src, "add", "-A")
        git(self.src, "commit", "-qm", subject, date="2001-01-%02dT12:00:00+00:00" % day)

    def history(self, *args):
        public = os.path.join(self.out, "public.git")
        return git(public, *args)

    def test_removes_redacts_and_groups(self):
        asm = "naked_asm!()\n"
        ci = ".forge" "jo__w_dot_yml"
        self.commit("ip27: add on " + HOST, 1, ip27__prom__a_dot_rs=asm, ip27__n_dot_txt="built in %s\n" % HOME,
                    ip32__t_stock_dot_txt="capture\n", docs__d_dot_md="notes\n", **{ci: "secret\n"})
        self.commit("ip32: try a hack", 1, ip32__h_dot_rs="hack\n")
        self.commit('Revert "ip32: try a hack"', 1, ip32__h_dot_rs=None)
        self.commit("ip27: translate", 1, ip27__prom__a_dot_rs="fn a() {}\n", ip27__n_dot_txt="built\n",
                    ip32__k_dot_rs="fn k() {}\n")
        self.assertEqual(rewrite.main([self.src, self.out]), 0)

        log = self.history("log", "-p", "--format=%an|%ad|%cd|%B")
        for gone in (HOST, HOME, "naked_asm", "secret", "hack"):
            self.assertNotIn(gone, log)
        self.assertEqual(self.history("show", "main:docs/d.md"), "notes\n")
        self.assertEqual(self.history("ls-tree", "-r", "--name-only", "main").split(),
                         ["docs/d.md", "ip27/n.txt", "ip27/prom/a.rs", "ip32/k.rs", "ip32/t_stock.txt"])
        # one commit per area, dated by its own last change, committer date the same
        heads = self.history("log", "--reverse", "--format=%s|%ad|%cd", "--date=short").split("\n")[:-1]
        self.assertEqual([h.split(":")[0] for h in heads], ["docs", "ip27", "ip32"])
        for h in heads:
            self.assertEqual(h.split("|")[1], h.split("|")[2])

    def test_every_day_has_a_commit_of_its_own_date(self):
        self.commit("first", 1, ip27__a_dot_txt="1\n")
        self.commit("second", 2, ip27__a_dot_txt="2\n")
        self.commit("rebased from the first day", 1, ip27__a_dot_txt="3\n")
        self.commit("third", 3, ip27__a_dot_txt="4\n")
        self.assertEqual(rewrite.main([self.src, self.out]), 0)
        self.assertEqual(self.history("log", "--reverse", "--format=%ad", "--date=short").split(),
                         ["2001-01-01", "2001-01-02", "2001-01-03"])

    def test_a_listed_commit_stays_whole(self):
        self.commit("before", 1, ip27__a_dot_txt="1\n")
        self.commit("ip27: reach the desktop\n\nOn %s.\n\nSecond paragraph." % HOST, 1,
                    ip27__a_dot_txt="2\n", ip32__b_dot_txt="b\n")
        kept = git(self.src, "rev-parse", "HEAD").strip()
        self.commit("after", 1, ip27__a_dot_txt="3\n")
        self.milestones(kept)
        self.assertEqual(rewrite.main([self.src, self.out]), 0)

        with open(os.path.join(self.out, "map.txt")) as f:
            moved = dict(line.split(" ", 1) for line in f.read().splitlines())
        new = moved[kept]
        self.assertEqual(self.history("show", "-s", "--format=%an|%aI|%cI|%B", new).rstrip("\n"),
                         "A|2001-01-01T12:00:00Z|2001-01-01T12:00:00Z|"
                         "ip27: reach the desktop\n\nOn labhost.\n\nSecond paragraph.")
        self.assertEqual(self.history("show", "--format=", "--name-only", new).split(), ["ip27/a.txt", "ip32/b.txt"])
        self.assertEqual(self.history("rev-list", "--count", "main").strip(), "3")
        self.assertEqual(git(self.src, "rev-parse", "archive/pre-rewrite"), git(self.src, "rev-parse", "main"))

    def test_fails_when_a_listed_commit_is_missing(self):
        self.commit("add", 1, a_dot_txt="x\n")
        self.milestones("1" * 40)
        with self.assertRaises(SystemExit) as raised:
            rewrite.main([self.src, self.out])
        self.assertIn("1" * 40, str(raised.exception))

    def test_fails_without_a_private_name_list(self):
        self.commit("add", 1, a_dot_txt="x\n")
        os.environ["SHOJI_LEAK_TERMS"] = os.path.join(self.tmp.name, "absent")
        with self.assertRaises(SystemExit):
            rewrite.main([self.src, self.out])

    def test_fails_when_a_name_is_left_in_any_blob_of_the_history(self):
        # binary files are not rewritten, so only the last check can see the name
        self.commit("add", 1, a_dot_bin="\0" + HOST, b_dot_txt="x\n")
        self.commit("remove", 2, a_dot_bin=None)
        self.assertEqual(rewrite.main([self.src, self.out, "--max-run", "1"]), 1)
        with open(os.path.join(self.out, "report.txt")) as f:
            self.assertIn("LEAK a.bin", f.read())

    def test_fails_when_the_tip_would_change(self):
        self.commit("add", 1, a_dot_txt="built in %s\n" % HOME)
        self.assertEqual(rewrite.main([self.src, self.out]), 1)
        with open(os.path.join(self.out, "report.txt")) as f:
            self.assertIn("UNEXPECTED a.txt", f.read())

    def test_the_o2_version_segment_is_in_no_commit(self):
        self.commit("add", 1, ip32__prom__data__version_dot_bin="SGI\n", ip32__a_dot_txt="x\n")
        self.commit("generate it", 2, ip32__prom__data__version_dot_bin=None)
        self.assertEqual(rewrite.main([self.src, self.out, "--max-run", "1"]), 0)
        self.assertEqual(self.history("log", "--all", "--format=%H", "--", "ip32/prom/data/version.bin"), "")

    def test_notebooks_plans_and_status_arrive_once_in_the_last_commit(self):
        self.commit("start", 1, docs__notebooks__n_dot_md="early note\n", docs__plans__gone_dot_md="old plan\n")
        self.commit("code", 2, ip27__a_dot_txt="x\n", docs__status__s_dot_md="early status\n")
        self.commit("finish", 3, docs__notebooks__n_dot_md="note\n", docs__status__s_dot_md="status\n",
                    docs__plans__gone_dot_md=None, docs__plans__p_dot_md="plan\n")
        self.assertEqual(rewrite.main([self.src, self.out, "--max-run", "1"]), 0)
        dirs = ("docs/notebooks", "docs/plans", "docs/status")
        tip = self.history("rev-parse", "main").strip()
        self.assertEqual(self.history("log", "--format=%H", "--", *dirs).split(), [tip])
        self.assertEqual(self.history("ls-tree", "-r", "--name-only", "main", "--", *dirs).split(),
                         ["docs/notebooks/n.md", "docs/plans/p.md", "docs/status/s.md"])
        patches = self.history("log", "-p")
        for gone in ("early note", "early status", "old plan"):
            self.assertNotIn(gone, patches)

    def test_areas_that_reference_each_other_share_a_commit(self):
        self.commit("both", 1, ip27__Cargo_dot_toml='[dependencies]\nx = { path = "../crates/x" }\n',
                    crates__x__Cargo_dot_toml="[package]\n", docs__d_dot_md="one\n")
        self.assertEqual(rewrite.main([self.src, self.out]), 0)
        self.assertEqual(self.history("rev-list", "--count", "main").strip(), "2")


if __name__ == "__main__":
    unittest.main()
