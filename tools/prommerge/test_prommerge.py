import os
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
TOOL = os.path.join(HERE, "prommerge.py")
LIB = "ip35/prom/src/lib.rs"
SCEN = "tools/ip27prom-diff/scenarios_ip35.py"
TSV = "ip35/prom/subsystems.tsv"
HAND = "ip35/prom/hand.txt"
ENV = dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@e", GIT_COMMITTER_NAME="t", GIT_COMMITTER_EMAIL="t@e")


class Repo:
    def __init__(self, d):
        self.d = d
        self.git("init", "-q", "-b", "main")
        self.git("config", "commit.gpgsign", "false")

    def git(self, *a):
        return subprocess.run(["git", *a], cwd=self.d, env=ENV, capture_output=True, text=True, check=True).stdout.strip()

    def write(self, path, text):
        p = os.path.join(self.d, path)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w") as f:
            f.write(text)

    def read(self, path):
        with open(os.path.join(self.d, path)) as f:
            return f.read()


    def commit(self, msg, files, date="2026-01-02T03:04:05+00:00"):
        for path, text in files.items():
            self.write(path, text)
        self.git("add", "-A")
        subprocess.run(["git", "commit", "-q", "-m", msg, "--date", date], cwd=self.d, env=ENV, check=True)
        return self.git("rev-parse", "HEAD")

    def pm(self, *args):
        return subprocess.run(["python3", "-I", TOOL, *args], cwd=self.d, env=ENV, capture_output=True, text=True)


class PromMergeTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.r = Repo(self.tmp.name)

    def branch_pair(self, files, main_files, topic_files):
        """main and topic both change the same spot of the base files; returns the topic commit."""
        r = self.r
        r.commit("base", files)
        r.git("checkout", "-q", "-b", "topic")
        topic = r.commit("topic", topic_files, date="2026-03-04T05:06:07+00:00")
        r.git("checkout", "-q", "main")
        r.commit("main", main_files)
        return topic

    def test_list_files_are_unioned_without_duplicates(self):
        lib = lambda *mods: "//! doc\npub mod a;\n" + "".join(f"pub mod {m};\n" for m in mods) + "pub mod z;\n"
        scen = lambda *mods: "import harness\n" + "".join(f"import scenarios_ip35_{m}  # noqa: E402\n" for m in mods)
        topic = self.branch_pair(
            {LIB: lib(), SCEN: scen()},
            {LIB: lib("b", "c"), SCEN: scen("b", "c")},
            {LIB: lib("c", "d"), SCEN: scen("c", "d")},
        )
        out = self.r.pm("pick", topic, "--port", "ip35")
        self.assertEqual(out.returncode, 0, out.stderr)
        self.assertTrue(out.stdout.startswith("resolved"), out.stdout)
        self.assertEqual(self.r.read(LIB), lib("b", "c", "d"))
        self.assertEqual(self.r.read(SCEN), scen("b", "c", "d"))
        # The picked commit keeps its author date as committer date.
        self.assertEqual(self.r.git("log", "-1", "--format=%aI %cI"), "2026-03-04T05:06:07Z 2026-03-04T05:06:07Z")
        self.assertEqual(self.r.git("status", "--porcelain"), "")

    def test_ip27_port_uses_its_own_files(self):
        lib = lambda *mods: "pub mod a;\n" + "".join(f"pub mod {m};\n" for m in mods) + "pub mod z;\n"
        path = "ip27/prom/src/lib.rs"
        topic = self.branch_pair({path: lib()}, {path: lib("b")}, {path: lib("c")})
        out = self.r.pm("pick", topic, "--port", "ip27")
        self.assertEqual(out.returncode, 0, out.stderr)
        self.assertEqual(self.r.read(path), lib("b", "c"))

    def test_tsv_merges_rows_by_offset_and_keeps_branch_only_rows(self):
        row = lambda off, name: f"{off}\tsub\t{name}\tp\trebuilt"
        tsv = lambda *rows: "# offset\tsubsystem\tname\tpurpose\tevidence\n" + "".join(r + "\n" for r in rows)
        topic = self.branch_pair(
            {TSV: tsv(row("0x00", "a"), row("0x40", "d"))},
            {TSV: tsv(row("0x00", "a"), row("0x10", "branch_only"), row("0x40", "d"))},
            {TSV: tsv(row("0x00", "a"), row("0x08", "topic_new"), row("0x40", "d"))},
        )
        out = self.r.pm("pick", topic, "--port", "ip35")
        self.assertEqual(out.returncode, 0, out.stderr)
        self.assertTrue(out.stdout.startswith("resolved"), out.stdout)
        self.assertEqual(
            self.r.read(TSV),
            tsv(row("0x00", "a"), row("0x08", "topic_new"), row("0x10", "branch_only"), row("0x40", "d")),
        )

    def test_tsv_changed_row_takes_the_commits_and_sorts_numerically(self):
        row = lambda off, ev: f"{off}\tsub\tn\tp\t{ev}"
        tsv = lambda *rows: "# h\n" + "".join(r + "\n" for r in rows)
        topic = self.branch_pair(
            {TSV: tsv(row("0x9", "x"), row("0xa", "x"))},
            {TSV: tsv(row("0x9", "x"), row("0xa", "x"), row("0x100", "kept"))},
            {TSV: tsv(row("0x9", "rebuilt"), row("0xa", "x"))},
        )
        out = self.r.pm("pick", topic, "--port", "ip35")
        self.assertEqual(out.returncode, 0, out.stderr)
        self.assertEqual(self.r.read(TSV), tsv(row("0x9", "rebuilt"), row("0xa", "x"), row("0x100", "kept")))

    def test_rust_source_conflict_is_refused_and_left_untouched(self):
        src = "ip35/prom/src/cpu.rs"
        body = lambda x: f"fn f() {{\n    let a = {x};\n}}\n"
        topic = self.branch_pair({src: body(0)}, {src: body(1)}, {src: body(2)})
        before = self.r.git("rev-parse", "HEAD")
        out = self.r.pm("pick", topic, "--port", "ip35")
        self.assertEqual(out.returncode, 1)
        self.assertIn("refused", out.stderr)
        self.assertIn(src, out.stderr)
        self.assertEqual(self.r.git("rev-parse", "HEAD"), before)
        self.assertEqual(self.r.git("status", "--porcelain"), "")
        self.assertEqual(self.r.read(src), body(1))

    def test_code_inside_a_lib_rs_conflict_is_refused(self):
        lib = lambda mid: f"pub mod a;\n{mid}pub mod z;\n"
        topic = self.branch_pair(
            {LIB: lib("")},
            {LIB: lib("pub mod b;\n")},
            {LIB: lib("pub mod c;\npub fn init() {\n    run();\n}\n")},
        )
        out = self.r.pm("pick", topic, "--port", "ip35")
        self.assertEqual(out.returncode, 1)
        self.assertIn("merge by hand", out.stderr)
        self.assertEqual(self.r.read(LIB), lib("pub mod b;\n"))

    HAND_TEXT = (
        "# head\n0x8\n0x10\n{head}"
        "# The span after fn_x\ndata 0x100 0x200\n"
        "# Starts the code pointer tables prove (funcmap.py): {n} entries of tables\n# more prose\n{table}"
    )

    def hand(self, head, table):
        return self.HAND_TEXT.format(head="".join(h + "\n" for h in head), table="".join(t + "\n" for t in table), n=len(table))

    def test_hand_reapplies_moves_by_section_and_recounts(self):
        r = self.r
        r.commit("base", {HAND: self.hand([], ["0x30", "0x40", "0x50"])})
        r.git("checkout", "-q", "-b", "a")
        ca = r.commit("a", {HAND: self.hand(["# 0x30 is a start", "0x30"], ["0x40", "0x50"])})
        r.git("checkout", "-q", "-b", "b", "main")
        cb = r.commit("b", {HAND: self.hand(["0x50"], ["0x30", "0x40"])})
        r.git("checkout", "-q", "main")
        # The branch gained a table start of its own and moved nothing.
        r.commit("main", {HAND: self.hand([], ["0x30", "0x40", "0x50", "0x60"])})
        out = r.pm("hand", "--port", "ip35", ca, cb)
        self.assertEqual(out.returncode, 0, out.stderr)
        want = self.hand(["# 0x30 is a start", "0x30", "0x50"], ["0x40", "0x60"])
        self.assertEqual(r.read(HAND), want)
        self.assertIn("): 2 entries", want)
        # Re-running changes nothing.
        r.pm("hand", "--port", "ip35", ca, cb)
        self.assertEqual(r.read(HAND), want)

    def test_pick_resolves_a_hand_conflict_by_moving_the_starts(self):
        topic = self.branch_pair(
            {HAND: self.hand([], ["0x30", "0x40", "0x50"])},
            {HAND: self.hand([], ["0x30", "0x40", "0x50", "0x60"])},
            {HAND: self.hand(["0x40"], ["0x30", "0x50"])},
        )
        out = self.r.pm("pick", topic, "--port", "ip35")
        self.assertEqual(out.returncode, 0, out.stderr)
        self.assertTrue(out.stdout.startswith("resolved"), out.stdout)
        self.assertEqual(self.r.read(HAND), self.hand(["0x40"], ["0x30", "0x50", "0x60"]))

    def test_pick_refuses_a_hand_change_that_is_not_a_move(self):
        text = self.hand([], ["0x30", "0x40"])
        topic = self.branch_pair(
            {HAND: text},
            {HAND: text + "0x60\n"},
            {HAND: text.replace("data 0x100 0x200", "data 0x100 0x300") + "0x70\n"},
        )
        out = self.r.pm("pick", topic, "--port", "ip35")
        self.assertEqual(out.returncode, 1)
        self.assertIn("more than moving starts", out.stderr)

    def test_clean_pick_just_applies(self):
        self.r.commit("base", {"a.txt": "1\n"})
        self.r.git("checkout", "-q", "-b", "topic")
        topic = self.r.commit("t", {"b.txt": "2\n"})
        self.r.git("checkout", "-q", "main")
        out = self.r.pm("pick", topic, "--port", "ip27")
        self.assertEqual(out.returncode, 0, out.stderr)
        self.assertTrue(out.stdout.startswith("ok"), out.stdout)


if __name__ == "__main__":
    unittest.main()
