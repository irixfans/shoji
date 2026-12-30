import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
GAPSUMMARY = os.path.join(HERE, "gapsummary")

STREAM_FILES = ["firmware.md", "graphics.md", "ip22.md", "ip27.md", "ip30.md", "ip32.md", "ip35.md"]

SUMMARY_HEADER = "| Stream | done | needs_code | blocked_fact | total |"
SIZE_HEADER = "| Stream | S | M | L | total |"
GAP_HEADER = "| Id | Machine | Item | Status | Size |"
GAP_DELIM = "|---|---|---|---|---|"

# Not gap rows: no Id column, so they must not be counted even when a cell says "done".
CHECKS_TABLE = """| Check | Last recorded result | Verdict | Items |
|---|---|---|---|
| `thing-desktop` | ok, done 2026-12-01 | pass stands | IP27-01 |
"""
LADDER_TABLE = """| Rung | State | Next |
|---|---|---|
| 1 | done | - |
"""


def gap_table(*rows):
    return "\n".join([GAP_HEADER, GAP_DELIM, *rows]) + "\n"


def readme(*tables):
    return "\n".join(["# Gap list", "", "## Summary", "", *tables]) + "\n"


def size_table():
    return [SIZE_HEADER, "|---|---|---|---|---|", "| [firmware](firmware.md) | 0 | 0 | 0 | 0 |"]


def stream_summary():
    return [SUMMARY_HEADER, "|---|---|---|---|---|", "| [firmware](firmware.md) | 0 | 0 | 0 | 0 |", "", *size_table()]


class Tree:
    """A gap directory: one file per stream, README.md holding the summary table."""

    def __init__(self, root):
        self.root = root
        for name in STREAM_FILES:
            self.write(name, "# stream\n")
        self.write("README.md", readme(*stream_summary(), "", "| Id | Machine | Item | Status | Size |", GAP_DELIM))

    def write(self, name, text):
        with open(os.path.join(self.root, name), "w", encoding="utf-8") as f:
            f.write(text)

    def read(self, name):
        with open(os.path.join(self.root, name), encoding="utf-8") as f:
            return f.read()

    def run(self, *args):
        return subprocess.run(
            [sys.executable, GAPSUMMARY, "--gaps", self.root, *args],
            capture_output=True, text=True,
        )


class GapSummary(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.tree = Tree(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def test_counts_only_rows_of_tables_with_an_id_and_status_column(self):
        # Two headings each with a gap table, and a checks table and a ladder that must not count.
        self.tree.write("firmware.md", "\n".join([
            "## Items", "", gap_table(
                "| FW-1 | a | one | done | S |",
                "| FW-2 | a | two | needs_code | M |",
            ),
            "## More", "", gap_table("| FW-3 | b | three | done | L |"),
            CHECKS_TABLE, LADDER_TABLE,
        ]))
        p = self.tree.run("--check")
        self.assertEqual(p.returncode, 1, p.stderr)
        p = self.tree.run()
        self.assertEqual(p.returncode, 0, p.stderr)
        table = self.tree.read("README.md").split("\n")
        self.assertIn("| [firmware](firmware.md) | 2 | 1 | 0 | 3 |", table)
        self.assertIn("| **all** | **2** | **1** | **0** | **3** |", table)

    def test_readme_gap_table_counts_as_this_page(self):
        self.tree.write("README.md", readme(
            *stream_summary(), "",
            gap_table("| TOOL-A | all | a | needs_code | S |", "| TOOL-B | all | b | blocked_fact | S |"),
        ))
        self.assertEqual(self.tree.run().returncode, 0)
        table = self.tree.read("README.md")
        self.assertIn("| this page (TOOL) | 0 | 1 | 1 | 2 |", table)

    def test_refuses_a_status_with_no_column_and_names_the_row(self):
        self.tree.write("ip27.md", gap_table("| IP27-40 | a | sound | open | - |"))
        before = self.tree.read("README.md")
        p = self.tree.run()
        self.assertEqual(p.returncode, 2)
        self.assertIn("IP27-40", p.stderr)
        self.assertIn("'open'", p.stderr)
        self.assertEqual(self.tree.read("README.md"), before)

    def test_refuses_a_row_whose_cells_do_not_match_the_header(self):
        self.tree.write("ip30.md", gap_table("| IP30-01 | a | x | done | S | extra | cell |"))
        p = self.tree.run()
        self.assertEqual(p.returncode, 2)
        self.assertIn("IP30-01", p.stderr)
        self.assertIn("7 cells, the header has 5", p.stderr)

    def test_refuses_a_gap_file_the_summary_does_not_list(self):
        self.tree.write("new-stream.md", gap_table("| NEW-1 | a | x | done | S |"))
        p = self.tree.run()
        self.assertEqual(p.returncode, 2)
        self.assertIn("new-stream.md", p.stderr)

    def test_check_fails_on_a_stale_table_and_passes_once_rewritten(self):
        self.tree.write("graphics.md", gap_table("| GFX-1 | a | x | done | S |"))
        self.assertEqual(self.tree.run().returncode, 0)
        self.assertEqual(self.tree.run("--check").returncode, 0)

        self.tree.write("graphics.md", gap_table("| GFX-1 | a | x | blocked_fact | S |"))
        before = self.tree.read("README.md")
        p = self.tree.run("--check")
        self.assertEqual(p.returncode, 1)
        self.assertEqual(self.tree.read("README.md"), before)

        self.assertEqual(self.tree.run().returncode, 0)
        self.assertEqual(self.tree.run("--check").returncode, 0)
        self.assertIn("| [graphics](graphics.md) | 0 | 0 | 1 | 1 |", self.tree.read("README.md").split("\n"))

    def test_rewrites_a_stale_size_table_from_needs_code_rows(self):
        self.tree.write("ip35.md", gap_table(
            "| IP35-1 | a | x | needs_code | S |",
            "| IP35-2 | a | x | needs_code | L |",
            "| IP35-3 | a | x | needs_code | L |",
            "| IP35-4 | a | x | done | M |",
        ))
        self.assertEqual(self.tree.run().returncode, 0)
        table = self.tree.read("README.md").split("\n")
        self.assertIn("| [ip35](ip35.md) | 1 | 0 | 2 | 3 |", table)
        self.assertIn("| **all** | **1** | **0** | **2** | **3** |", table)

    def test_does_not_count_a_size_the_table_has_no_column_for(self):
        self.tree.write("ip30.md", gap_table(
            "| IP30-1 | a | x | needs_code | - |",
            "| IP30-2 | a | x | needs_code | M |",
        ))
        p = self.tree.run()
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertIn("| [ip30](ip30.md) | 0 | 1 | 0 | 1 |", self.tree.read("README.md").split("\n"))

    def test_check_fails_on_a_stale_size_table(self):
        self.tree.write("graphics.md", gap_table("| GFX-1 | a | x | needs_code | S |"))
        self.assertEqual(self.tree.run().returncode, 0)
        self.tree.write("graphics.md", gap_table("| GFX-1 | a | x | needs_code | M |"))
        before = self.tree.read("README.md")
        p = self.tree.run("--check")
        self.assertEqual(p.returncode, 1)
        self.assertIn("size table", p.stderr)
        self.assertEqual(self.tree.read("README.md"), before)

    def test_refuses_a_readme_without_the_size_table(self):
        summary = stream_summary()[:3]
        self.tree.write("README.md", readme(*summary))
        before = self.tree.read("README.md")
        p = self.tree.run()
        self.assertEqual(p.returncode, 2)
        self.assertIn("no size table", p.stderr)
        self.assertEqual(self.tree.read("README.md"), before)


if __name__ == "__main__":
    unittest.main()
