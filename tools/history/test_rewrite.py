"""Run with: uv run --with git-filter-repo==2.47.0 python -m unittest test_rewrite"""
import importlib.util
import os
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
        self.assertEqual([[c.day for c in r] for r in rewrite.runs(commits, 2, 3)],
                         [["1", "1"], ["2", "1"], ["3", "3", "3"], ["3"]])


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
                    ip32__t_stock_dot_txt="capture\n", docs__d_dot_md="Owner " "rulings\n", **{ci: "secret\n"})
        self.commit("ip32: try a hack", 1, ip32__h_dot_rs="hack\n")
        self.commit('Revert "ip32: try a hack"', 1, ip32__h_dot_rs=None)
        self.commit("ip27: translate", 1, ip27__prom__a_dot_rs="fn a() {}\n", ip27__n_dot_txt="built\n",
                    ip32__k_dot_rs="fn k() {}\n")
        self.assertEqual(rewrite.main([self.src, self.out, "--min-run", "9"]), 0)

        log = self.history("log", "-p", "--format=%an|%ad|%cd|%B")
        for gone in (HOST, HOME, "naked_asm", "secret", "hack"):
            self.assertNotIn(gone, log)
        # captures stay, and allow.txt leaves the planning words under docs/ alone
        self.assertEqual(self.history("show", "main:docs/d.md"), "Owner " "rulings\n")
        self.assertEqual(self.history("ls-tree", "-r", "--name-only", "main").split(),
                         ["docs/d.md", "ip27/n.txt", "ip27/prom/a.rs", "ip32/k.rs", "ip32/t_stock.txt"])
        # one commit per area, dated by its own last change, committer date the same
        heads = self.history("log", "--reverse", "--format=%s|%ad|%cd", "--date=short").split("\n")[:-1]
        self.assertEqual([h.split(":")[0] for h in heads], ["docs", "ip27", "ip32"])
        for h in heads:
            self.assertEqual(h.split("|")[1], h.split("|")[2])

    def test_fails_when_the_tip_would_change(self):
        self.commit("add", 1, a_dot_txt="built in %s\n" % HOME)
        self.assertEqual(rewrite.main([self.src, self.out]), 1)
        with open(os.path.join(self.out, "report.txt")) as f:
            self.assertIn("UNEXPECTED a.txt", f.read())

    def test_areas_that_reference_each_other_share_a_commit(self):
        self.commit("both", 1, ip27__Cargo_dot_toml='[dependencies]\nx = { path = "../crates/x" }\n',
                    crates__x__Cargo_dot_toml="[package]\n", docs__d_dot_md="one\n")
        self.assertEqual(rewrite.main([self.src, self.out]), 0)
        self.assertEqual(self.history("rev-list", "--count", "main").strip(), "2")


if __name__ == "__main__":
    unittest.main()
