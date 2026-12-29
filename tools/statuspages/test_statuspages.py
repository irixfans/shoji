import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
TOOL = os.path.join(HERE, "statuspages")

RECORD = """main = "aaaaaaaaa"
qemu = "q-1"
iris = "i-1"

[[run]]
check = "indy-desktop"
date = 2026-12-01T10:00:00-07:00
verdict = "pass"

[[run]]
check = "indy-return"
date = 2026-12-01T11:00:00-07:00
verdict = "fail"
"""

FEATURES = """# Features by machine

[Status overview](README.md)

Prose stays.

## At a glance

| Machine | works | partial | VGA stand-in | blocked | not started | failing | no current run | Biggest gap |
|---|---|---|---|---|---|---|---|---|
| Indy | 9 | 9 | 9 | 9 | 9 | 9 | 9 | A gap |

## Indy (IP22 / IP24)

| Feature | State | Check and last pass, or the gap |
|---|---|---|
| Disk | works | `indy-desktop` 2026-11-01 |
| Switch | partial | `indy-return` and `indy-desktop` |
| Serial | works | `indy-serial`, never recorded |
| USB | not started | None recorded |
"""

OVERVIEW = """# Machine status

Prose stays.

| Machine | State | Page |
|---|---|---|
| Indy | Desktop | [Indy](ip22-indy.md) |
| Crimson | Design only | [Crimson](ip17-crimson.md) |
"""

INDY = """# Indy

[Status overview](README.md)

| Device | Driver | State |
|---|---|---|
| Disk | `wd` | Works (`indy-desktop`) |
| USB | none | None |
"""

SHA = "0123456789abcdef0123456789abcdef01234567"


def record(iris, day, verdict, qemu="sgi-origami-1"):
    return f'''main = "bbbbbbbbb"
qemu = "{qemu}"
iris = "{iris}"

[[run]]
check = "indy-desktop"
date = 2026-12-{day:02}T12:00:00-07:00
verdict = "{verdict}"
'''


class Tree:
    def __init__(self, root):
        self.root = root
        os.mkdir(os.path.join(root, "runs"))
        os.mkdir(os.path.join(root, "checks"))
        os.mkdir(os.path.join(root, "release"))
        self.write("release/iris.toml", f'[[branch]]\nref = "refs/tags/v1"\nsha = "{SHA}"\n')
        self.write("release/release.toml", 'qemu = "1"\n')
        self.write("runs/a.toml", RECORD)
        self.write("checks/indy-serial.toml", "")
        self.write("features.md", FEATURES)
        self.write("README.md", OVERVIEW)
        self.write("ip22-indy.md", INDY)
        self.write("ip17-crimson.md", "# Crimson\n\n[Status overview](README.md)\n\nText.\n")

    def write(self, name, text):
        with open(os.path.join(self.root, name), "w", encoding="utf-8") as f:
            f.write(text)

    def read(self, name):
        with open(os.path.join(self.root, name), encoding="utf-8") as f:
            return f.read()

    def run(self, *args):
        return subprocess.run(
            [sys.executable, "-I", TOOL, "--status", self.root, "--checks", os.path.join(self.root, "checks"),
             "--release-dir", os.path.join(self.root, "release"), *args],
            capture_output=True, text=True,
        )


class StatusPages(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.tree = Tree(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def regenerate(self):
        p = self.tree.run()
        self.assertEqual(p.returncode, 0, p.stderr)

    def test_row_states_and_counts_follow_the_record(self):
        self.regenerate()
        features = self.tree.read("features.md").split("\n")
        self.assertIn("| Disk | works | `indy-desktop` 2026-11-01 | pass 1 of 1 (2026-12-01) |", features)
        self.assertIn("| Switch | failing <!-- partial --> | `indy-return` and `indy-desktop` | fail: `indy-return` |", features)
        self.assertIn("| Serial | no current run <!-- works --> | `indy-serial`, never recorded | no current run |", features)
        self.assertIn("| USB | not started | None recorded | no current run |", features)
        self.assertIn("| Indy | 1 | 0 | 0 | 0 | 1 | 1 | 1 | A gap |", features)
        self.assertIn("Prose stays.", features)

    def test_overview_and_machine_pages(self):
        self.regenerate()
        overview = self.tree.read("README.md").split("\n")
        self.assertIn("| Indy | Desktop | [Indy](ip22-indy.md) | 1 pass, 1 fail (2026-12-01) |", overview)
        self.assertIn("| Crimson | Design only | [Crimson](ip17-crimson.md) | no current run |", overview)
        indy = self.tree.read("ip22-indy.md")
        self.assertIn("1 pass, 1 fail", indy)
        self.assertIn("Failing: `indy-return`.", indy)
        self.assertIn("`aaaaaaaaa`", indy)
        self.assertIn("| Disk | `wd` | Works (`indy-desktop`) | pass 1 of 1 (2026-12-01) |", indy)
        self.assertIn("| USB | none | None | no current run |", indy)
        self.assertIn("no current run", self.tree.read("ip17-crimson.md"))

    def test_a_later_pass_restores_the_judged_state(self):
        self.regenerate()
        self.tree.write("runs/b.toml", RECORD.replace("12-01", "12-02").replace('"fail"', '"pass"'))
        self.regenerate()
        features = self.tree.read("features.md").split("\n")
        self.assertIn("| Switch | partial | `indy-return` and `indy-desktop` | pass 2 of 2 (2026-12-02) |", features)

    def assert_release_failure(self):
        self.regenerate()
        failed = "`indy-desktop` (release build, iris `v1`)"
        features = self.tree.read("features.md").split("\n")
        self.assertIn(f"| Disk | failing <!-- works --> | `indy-desktop` 2026-11-01 | fail: {failed} |", features)
        indy = self.tree.read("ip22-indy.md")
        self.assertIn(f"Failing: {failed}, `indy-return`.", indy)
        self.assertIn(f"| Disk | `wd` | Works (`indy-desktop`) | fail: {failed} |", indy)

    def test_a_newer_bench_pass_does_not_hide_a_release_failure(self):
        self.tree.write("runs/b.toml", record("v1", 2, "fail"))
        self.tree.write("runs/c.toml", record("i-2", 3, "pass"))
        self.assert_release_failure()

    def test_an_iris_machines_release_run_is_matched_by_iris_alone(self):
        self.tree.write("runs/b.toml", record(SHA[:9], 2, "fail", qemu="q-old"))
        self.tree.write("runs/c.toml", record("i-2", 3, "pass"))
        self.regenerate()
        self.assertIn("`indy-desktop` (release build, iris `v1`)", self.tree.read("ip22-indy.md"))

    def test_the_newest_release_run_decides_the_release_verdict(self):
        self.tree.write("runs/b.toml", record("v1", 2, "pass"))
        self.tree.write("runs/c.toml", record(SHA[:7], 3, "fail"))
        self.tree.write("runs/d.toml", record("i-2", 4, "pass"))
        self.assert_release_failure()

    def test_check_reports_stale_pages_and_changes_nothing(self):
        p = self.tree.run("--check")
        self.assertEqual(p.returncode, 1, p.stderr)
        self.assertEqual(self.tree.read("features.md"), FEATURES)
        self.regenerate()
        p = self.tree.run("--check")
        self.assertEqual(p.returncode, 0, p.stderr)

    def test_malformed_input_is_refused_and_nothing_is_written(self):
        bad = {
            "not TOML": "main = ",
            "no revision": RECORD.replace('iris = "i-1"\n', ""),
            "unknown verdict": RECORD.replace('"fail"', '"maybe"'),
            "date without a zone": RECORD.replace("11:00:00-07:00", "11:00:00"),
            "unknown key": RECORD + 'note = "x"\n',
            "check twice in one sweep": RECORD.replace('"indy-return"', '"indy-desktop"'),
        }
        for what, text in bad.items():
            with self.subTest(what):
                self.tree.write("runs/a.toml", text)
                p = self.tree.run()
                self.assertEqual(p.returncode, 2, p.stderr)
                self.assertIn("a.toml", p.stderr)
                self.assertEqual(self.tree.read("features.md"), FEATURES)

    def test_a_page_left_in_a_merge_conflict_is_refused(self):
        self.regenerate()
        for name in ("README.md", "ip17-crimson.md"):
            with self.subTest(name):
                good = self.tree.read(name)
                self.tree.write(name, good.replace("\n", "\n<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> 1234567 (x)\n", 1))
                p = self.tree.run("--check")
                self.assertEqual(p.returncode, 2, p.stderr)
                self.assertIn(name, p.stderr)
                self.tree.write(name, good)

    def test_an_unknown_row_state_is_refused(self):
        self.tree.write("features.md", FEATURES.replace("| Disk | works |", "| Disk | fine |"))
        p = self.tree.run()
        self.assertEqual(p.returncode, 2, p.stderr)
        self.assertIn("fine", p.stderr)


if __name__ == "__main__":
    unittest.main()
