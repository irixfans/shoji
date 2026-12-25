"""Host tests for tools/release/build-iris: python3 -m unittest test_build_iris. They merge branches of a local fixture repository and never start a container."""
import importlib.machinery
import importlib.util
import os
import pathlib
import subprocess
import tempfile
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
_loader = importlib.machinery.SourceFileLoader("build_iris", str(HERE / "build-iris"))
_spec = importlib.util.spec_from_loader("build_iris", _loader)
bi = importlib.util.module_from_spec(_spec)
_loader.exec_module(bi)

ENV = {**os.environ, "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@localhost", "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@localhost"}


def run(repo, *args, date=None):
    env = dict(ENV)
    if date:
        env.update(GIT_AUTHOR_DATE=f"{date} +0000", GIT_COMMITTER_DATE=f"{date} +0000")
    return subprocess.run(["git", "-C", str(repo), *args], check=True, capture_output=True, text=True, env=env).stdout.strip()


def commit(repo, files, msg, date):
    for name, text in files.items():
        p = pathlib.Path(repo) / name
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)
    run(repo, "add", "-A")
    run(repo, "commit", "-q", "-m", msg, date=date)
    return run(repo, "rev-parse", "HEAD")


def fixture(root):
    """A repository whose two branches each add a line after the same marker, so they conflict the way the iris branches do."""
    repo = pathlib.Path(root) / "up"
    repo.mkdir()
    run(repo, "init", "-q", "-b", "main")
    base = commit(repo, {"CHANGELOG.md": "# log\n\nTOP\n", "src/ps2.rs": "fn a() {\n    one();\n}\n", "other.txt": "x\n"}, "base", 1700000000)
    run(repo, "checkout", "-q", "-b", "one")
    one = commit(repo, {"CHANGELOG.md": "# log\n\nTOP\nfrom one\n", "src/ps2.rs": "fn a() {\n    one();\n}\nfn t1() {\n}\n"}, "one", 1700001000)
    run(repo, "checkout", "-q", "-b", "two", base)
    two = commit(repo, {"CHANGELOG.md": "# log\n\nTOP\nfrom two\n", "src/ps2.rs": "fn a() {\n    one();\n}\nfn t2() {\n}\n"}, "two", 1700002000)
    return repo, one, two


def cfg_for(one, two, resolve):
    return {"repo": "unused", "branch": [{"name": "one", "sha": one}, {"name": "two", "sha": two}], "resolve": resolve}


RESOLVE = [{"path": "CHANGELOG.md", "join": ""}, {"path": "src/ps2.rs", "join": ""}]


class Merge(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self.tmp.name)
        self.repo, self.one, self.two = fixture(self.root)

    def tearDown(self):
        self.tmp.cleanup()

    def merge(self, work, resolve=RESOLVE, one=None, two=None):
        return bi.merge_sources(cfg_for(one or self.one, two or self.two, resolve), self.root / work, str(self.repo))

    def test_both_sides_of_a_conflict_are_kept_first_branch_first(self):
        info = self.merge("w1")
        self.assertEqual((info["src"] / "CHANGELOG.md").read_text(), "# log\n\nTOP\nfrom one\nfrom two\n")
        self.assertEqual(info["resolved"], ["CHANGELOG.md", "src/ps2.rs"])
        text = (info["src"] / "src/ps2.rs").read_text()
        self.assertLess(text.index("t1"), text.index("t2"))
        self.assertNotIn("<<<<<<<", text)

    def test_the_merge_is_the_same_commit_and_tree_on_every_run_in_any_directory(self):
        a, b = self.merge("w1"), self.merge("elsewhere/w2")
        self.assertEqual((a["commit"], a["tree"]), (b["commit"], b["tree"]))

    def test_the_merge_takes_the_newest_branch_date_and_a_fixed_author(self):
        info = self.merge("w1")
        self.assertEqual(run(info["src"], "show", "-s", "--format=%ct %an %ae %cn", "HEAD"), "1700002000 shoji release release@localhost shoji release")

    def test_a_conflict_with_no_listed_resolution_is_refused(self):
        with self.assertRaises(bi.Failed) as cm:
            self.merge("w1", resolve=[{"path": "CHANGELOG.md", "join": ""}])
        self.assertIn("src/ps2.rs", str(cm.exception))

    def test_a_rewritten_branch_is_refused_with_a_hint_to_move_the_pin(self):
        run(self.repo, "checkout", "-q", "one")
        run(self.repo, "commit", "-q", "--amend", "-m", "one again", date=1700001500)
        run(self.repo, "branch", "-f", "scratch", self.one)
        run(self.repo, "checkout", "-q", "main")
        run(self.repo, "branch", "-D", "scratch")
        run(self.repo, "reflog", "expire", "--expire=now", "--all")
        run(self.repo, "gc", "-q", "--prune=now")
        with self.assertRaises(bi.Failed) as cm:
            self.merge("w1")
        self.assertIn("pin", str(cm.exception))

    def test_a_pin_by_tag_outlives_a_rewrite_of_its_branch(self):
        run(self.repo, "tag", "-a", "-m", "keep", "keep", self.one)
        run(self.repo, "branch", "-f", "one", self.two)
        cfg = {"repo": "unused", "branch": [{"name": "one", "ref": "refs/tags/keep", "sha": self.one}]}
        info = bi.merge_sources(cfg, self.root / "w1", str(self.repo))
        self.assertEqual(info["commit"], self.one)

    def test_source_record_names_the_repository_branches_and_merged_commit(self):
        cfg = {**cfg_for(self.one, self.two, RESOLVE), "build": {"toolchain": "nightly-x", "image": "img", "features": "f", "bins": ["iris", "mkvh"],
                                                                "packages": ["p"], "notices": []}}
        info = self.merge("w1")
        rec = bi.source_record(info, cfg)
        for want in (f"branch one {self.one}", f"branch two {self.two}", f"merged-commit {info['commit']}", f"merged-tree {info['tree']}", "toolchain nightly-x"):
            self.assertIn(want, rec)


class Container(unittest.TestCase):
    def test_the_build_runs_through_the_engine_that_stays_in_the_slurm_job(self):
        cfg, calls = bi.load_config(), []
        with tempfile.TemporaryDirectory() as t:
            t = pathlib.Path(t)
            (t / "work/target/release").mkdir(parents=True)

            def fake_run(argv, **kw):
                calls.append(argv[0])
                for n in cfg["build"]["bins"]:
                    (t / "work/target/release" / n).write_text("x")

            info = {"src": t / "src", "repository": "r", "branches": [], "resolved": [], "commit": "c" * 40, "tree": "t" * 40}
            with mock.patch.dict(os.environ), mock.patch.object(bi.subprocess, "run", fake_run):
                os.environ.pop("CONTAINER_ENGINE", None)
                bi.build(cfg, info, t / "out", t / "work")
        self.assertEqual(set(calls), {str(HERE.parent / "toolchain" / "engine")})


class Proms(unittest.TestCase):
    def test_iris_is_built_without_its_embedded_sgi_prom_images(self):
        cfg, calls = bi.load_config(), []
        with tempfile.TemporaryDirectory() as t:
            t = pathlib.Path(t)
            (t / "work/target/release").mkdir(parents=True)

            def fake_run(argv, **kw):
                calls.append(argv)
                for n in cfg["build"]["bins"]:
                    (t / "work/target/release" / n).write_text("x")

            info = {"src": t / "src", "repository": "r", "branches": [], "resolved": [], "commit": "c" * 40, "tree": "t" * 40}
            with mock.patch.object(bi.subprocess, "run", fake_run):
                bi.build(cfg, info, t / "out", t / "work")
        self.assertIn("--no-default-features", calls[-1][-1])
        self.assertNotIn("embedded-proms", cfg["build"]["features"].split(","))


class Text(unittest.TestCase):
    def test_resolve_text_keeps_both_sides_with_the_join_between(self):
        t = "a\n<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> sha\nz\n"
        self.assertEqual(bi.resolve_text(t, "--\n"), "a\nours\n--\ntheirs\nz\n")

    def test_an_unterminated_hunk_is_refused(self):
        with self.assertRaises(bi.Failed):
            bi.resolve_text("<<<<<<< HEAD\nours\n=======\ntheirs\n", "")

    def test_the_real_config_pins_full_commits_and_every_resolution_has_a_join(self):
        cfg = bi.load_config()
        for b in cfg["branch"]:
            self.assertRegex(b["sha"], r"^[0-9a-f]{40}$")
        self.assertTrue(all("join" in r for r in cfg.get("resolve", [])))
        self.assertIn("DEBIAN_FRONTEND=noninteractive", bi.containerfile(cfg))


if __name__ == "__main__":
    unittest.main()
