import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
LEAKCHECK = os.path.join(HERE, "leakcheck")

# One planted leak for each kind terms.txt names. The private hosts and domains come from the private term list,
# which the tests write themselves, so nothing here names a real one.
PLANTED = {
    "private IPv4 address": "ssh 10.4.5.6\n",
    "internal host name": "see buildbox.local for it\n",
    "forge link": "https://git.example.org/jamesb/shoji/src/branch/main\n",
    "forge name": "pushed to the Forgejo registry\n",
    "repository of the author's account": "from jamesb/kona at a commit\n",
    "email address": "mail someone@example.org\n",
    "host path": "export X=/scratch/work/x\n",
    "home directory": "cd /home/someone/src\n",
    "runtime directory": "dir=/run/user/1000/x\n",
    "account name": "-rw-r--r-- 1 jamesb staff x.log\n",
    "agent scratch path": "dir=/tmp/claude-1000/x\n",
    "private run tool": "$ORIGAMI/tools/origami worktree new x\n",
    "private run tool variable": "it reads ORIGAMI_PROM_HYBRID, then boots\n",
    "private run tool by name": "the Origami pc-trace plugin\n",
    "private run tool name": "the datasheet in origami-docs\n",
    "forge pull request": "landed by PR 2445\n",
    "private repository issue": "the mirror, infra/tofu #158\n",
    "cluster job id": "passed (Slurm 370345)\n",
    "queue name": 'BOOTSLOT_PARTITION="gpu1"\n',
    "proof bench": "the proof bench holds the images\n",
    "secret store reference or gateway": "key from the Subrouter, or op://Lab/key/token\n",
    "batch queue": "srun -p cpu --qos=origami true\n",
    "forge branch prefix": "QEMU fj/sgi-origami-x at a commit\n",
    "agent or model name": "then a sub-agent did it\n",
    "session reference": "left in another session's scratch\n",
    "internal role or branch": "branch lane/packer-1 carries it\n",
    "planning vocabulary": "see workstream B for it\n",
}


def run(*args, cwd, **env):
    e = {k: v for k, v in os.environ.items() if k not in ("DENYLIST", "SHOJI_LEAK_TERMS", "SHOJI_LEAK_DENYLIST")}
    e.update(HOME=cwd, XDG_CONFIG_HOME=os.path.join(cwd, ".config"), **env)
    return subprocess.run([sys.executable, "-I", LEAKCHECK, *args], cwd=cwd, env=e, capture_output=True, text=True)


def git(cwd, *args):
    subprocess.run(("git", "-C", cwd, "-c", "user.name=T", "-c", "user.email=t@example.org", *args),
                   check=True, capture_output=True)


class Repo(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.d = self._tmp.name
        git(self.d, "init", "-q")

    def put(self, name, text):
        path = os.path.join(self.d, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as f:
            f.write(text)
        git(self.d, "add", name)

    def commit(self, msg="change"):
        git(self.d, "commit", "-q", "-m", msg)

    def check(self, *args, **env):
        return run(*args, cwd=self.d, **env)


class OrgLinkTest(Repo):
    def test_a_link_to_the_org_on_another_forge_is_refused_and_on_github_passes(self):
        self.put("a.md", "https://git.example.org/irixfans/keyring\n")
        self.commit()
        self.assertEqual(self.check().returncode, 1)
        self.put("a.md", "https://github.com/irixfans/shoji\n")
        self.commit()
        r = self.check()
        self.assertEqual((r.returncode, r.stdout.strip()), (0, "leakcheck: clean"), r.stderr)


class TreeTest(Repo):
    def test_clean_tree_passes(self):
        self.put("a.md", "Use 192.0.2.7 and /path/to/bench, as in docs.\nhttps://github.com/example/x\n")
        self.commit()
        r = self.check()
        self.assertEqual((r.returncode, r.stdout.strip()), (0, "leakcheck: clean"), r.stderr)

    def test_public_names_like_the_private_ones_pass(self):
        self.put("a.md", "QEMU's sgi-origami build, the \"Origami\" vendor string, renderer Origami VPro spans and "
                         "glShojiHardware. BOOTSLOT_PARTITION=\"example-partition\", job 12.\n")
        self.commit()
        r = self.check()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_each_kind_is_caught(self):
        for label, text in PLANTED.items():
            with self.subTest(label):
                self.put("note.txt", "fine\n" + text)
                r = self.check()
                self.assertEqual(r.returncode, 1, r.stdout)
                self.assertIn("note.txt:2: %s:" % label, r.stdout)

    def test_a_path_that_is_a_shell_default_is_caught(self):
        for label, path in (("host path", "/storage/x/bench"), ("home directory", "/home/someone/src")):
            with self.subTest(label):
                self.put("note.txt", "bench=${BENCH:-%s}\n" % path)
                self.assertIn("note.txt:1: %s:" % label, self.check().stdout)

    def test_documentation_ranges_and_public_urls_are_not_leaks(self):
        self.put("a.md", "192.0.2.1 198.51.100.2 203.0.113.3 https://github.com/techomancer/iris https://www.example.org/\n")
        self.assertEqual(self.check().returncode, 0)

    def test_a_leak_in_a_path_is_caught(self):
        self.put("docs/buildbox.local.txt", "fine\n")
        r = self.check()
        self.assertEqual(r.returncode, 1)
        self.assertIn("docs/buildbox.local.txt: path: internal host name", r.stdout)

    def test_binary_files_are_skipped(self):
        path = os.path.join(self.d, "x.bin")
        with open(path, "wb") as f:
            f.write(b"\0\0 10.4.5.6\n")
        git(self.d, "add", "x.bin")
        self.assertEqual(self.check().returncode, 0)

    def test_the_head_message_is_checked(self):
        self.put("a.md", "fine\n")
        self.commit("mention /scratch/x in the message")
        r = self.check()
        self.assertEqual(r.returncode, 1)
        self.assertIn("message:1: host path", r.stdout)

    def test_the_checker_and_its_lists_are_not_scanned(self):
        self.put("tools/leakcheck/terms.txt", "10.4.5.6 /scratch/x\n")
        self.assertEqual(self.check().returncode, 0)


class PrivateTermsTest(Repo):
    def test_a_term_file_names_the_hosts_and_a_hit_shows_only_its_length(self):
        self.put("a.md", "build on thehost.example.net today\n")
        terms = os.path.join(self.d, "terms")
        with open(terms, "w") as f:
            f.write("# the lab\nthehost\\.example\\.net\n")
        r = self.check(SHOJI_LEAK_TERMS=terms)
        self.assertEqual(r.returncode, 1)
        self.assertIn("a.md:1: private name: <19 characters>", r.stdout)
        self.assertNotIn("thehost", r.stdout + r.stderr)

    def test_the_ignored_term_file_in_the_checkout_is_read(self):
        self.put("a.md", "ask secrethost\n")
        with open(os.path.join(self.d, ".leak-terms"), "w") as f:
            f.write("secrethost\n")
        self.assertEqual(self.check().returncode, 1)

    def test_a_gitleaks_denylist_is_read(self):
        self.put("a.md", "ask secrethost\n")
        r = self.check(DENYLIST='[[rules]]\nid = "lab"\nregex = \'\'\'(?i)secrethost\'\'\'\n')
        self.assertEqual(r.returncode, 1)
        self.assertIn("private name", r.stdout)

    def test_without_a_term_list_it_says_so(self):
        self.put("a.md", "fine\n")
        self.assertIn("checking terms.txt only", self.check().stderr)


class AllowTest(unittest.TestCase):
    """allow.txt sits next to the tool, so these run a copy of the tool with its own lists."""

    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.d = self._tmp.name
        git(self.d, "init", "-q")
        self.tool = os.path.join(self.d, "tools", "leakcheck")
        os.makedirs(self.tool)
        for n in ("leakcheck", "terms.txt"):
            with open(os.path.join(HERE, n)) as s, open(os.path.join(self.tool, n), "w") as t:
                t.write(s.read())
        os.chmod(os.path.join(self.tool, "leakcheck"), 0o755)

    def allow(self, text):
        with open(os.path.join(self.tool, "allow.txt"), "w") as f:
            f.write(text)

    def put(self, name, text):
        path = os.path.join(self.d, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as f:
            f.write(text)
        git(self.d, "add", name)

    def check(self, *args):
        e = {k: v for k, v in os.environ.items() if k not in ("DENYLIST", "SHOJI_LEAK_TERMS")}
        e.update(HOME=self.d, XDG_CONFIG_HOME=os.path.join(self.d, ".config"))
        return subprocess.run([sys.executable, "-I", os.path.join(self.tool, "leakcheck"), *args], cwd=self.d,
                              env=e, capture_output=True, text=True)

    def test_an_allowed_string_hides_only_itself(self):
        self.allow("10.4.5.6\ttest input\n")
        self.put("a.md", "10.4.5.6 is fine\n10.4.5.6 but /scratch/x is not\n")
        r = self.check()
        self.assertEqual(r.returncode, 1)
        self.assertEqual(r.stdout.count("\n"), 1, r.stdout)
        self.assertIn("a.md:2: host path", r.stdout)

    def test_a_row_without_a_reason_is_an_error(self):
        self.allow("10.4.5.6\n")
        self.put("a.md", "x\n")
        r = self.check()
        self.assertEqual(r.returncode, 2)
        self.assertIn("needs a reason", r.stderr)

    def test_an_allowed_identity_is_still_a_leak_anywhere_else(self):
        self.allow("identity:T <owner@lab.example>\tthe owner\n")
        with open(os.path.join(self.d, ".leak-terms"), "w") as f:
            f.write("lab\\.example\n")
        self.put("a.md", "fine\n")
        git(self.d, "-c", "user.email=owner@lab.example", "commit", "-q", "-m", "add")
        r = self.check()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.put("a.md", "T <owner@lab.example>\n")
        git(self.d, "-c", "user.email=owner@lab.example", "commit", "-q", "-m", "from T <owner@lab.example>")
        r = self.check()
        self.assertEqual(r.returncode, 1)
        self.assertIn("a.md:1: private name", r.stdout)
        self.assertIn("message:1: private name", r.stdout)
        self.assertNotIn("identity:", r.stdout)

    def test_an_exemption_can_be_limited_to_one_kind(self):
        self.allow("@notes/#planning vocabulary\tthe notes use the plan's words\n")
        self.put("notes/run.md", "see workstream B\n")
        self.assertEqual(self.check().returncode, 0)
        self.put("notes/run.md", "see workstream B\nand 10.4.5.6\n")
        r = self.check()
        self.assertEqual(r.returncode, 1)
        self.assertIn("notes/run.md:2: private IPv4 address", r.stdout)
        self.assertNotIn("workstream", r.stdout)
        self.assertEqual(self.check("--publish").stdout.count("\n"), 2)

    def test_an_exempt_file_is_skipped_until_publish(self):
        self.allow("@notes/\tinternal runbook, move or drop before publishing\n")
        self.put("notes/run.md", "ssh 10.4.5.6\n")
        self.put("a.md", "fine\n")
        self.assertEqual(self.check().returncode, 0)
        r = self.check("--publish")
        self.assertEqual(r.returncode, 1)
        self.assertIn("notes/run.md:1: private IPv4 address", r.stdout)


class RangeTest(Repo):
    def test_only_added_lines_and_new_messages_count(self):
        self.put("old.md", "ssh 10.4.5.6\n")
        self.commit("old")
        git(self.d, "tag", "base")
        self.put("new.md", "fine\n/scratch/x\n")
        self.commit("add the note")
        r = self.check("--range", "base..HEAD")
        self.assertEqual(r.returncode, 1)
        self.assertIn(" new.md: host path", r.stdout)
        self.assertNotIn("old.md", r.stdout)

    def test_a_message_leak_is_caught_in_a_range(self):
        self.put("old.md", "fine\n")
        self.commit("old")
        git(self.d, "tag", "base")
        self.put("new.md", "fine\n")
        self.commit("move it to 10.9.9.9")
        r = self.check("--range", "base..HEAD")
        self.assertEqual(r.returncode, 1)
        self.assertIn("message:1: private IPv4 address", r.stdout)

    def test_a_clean_range_passes(self):
        self.put("old.md", "ssh 10.4.5.6\n")
        self.commit("old")
        git(self.d, "tag", "base")
        self.put("new.md", "fine\n")
        self.commit("add the note")
        self.assertEqual(self.check("--range", "base..HEAD").returncode, 0)

    def test_a_bad_range_is_a_tool_error(self):
        self.put("a.md", "fine\n")
        self.commit()
        self.assertEqual(self.check("--range", "nonesuch..HEAD").returncode, 2)


class HistoryTest(Repo):
    def test_history_counts_commits_per_kind(self):
        self.put("a.md", "ssh 10.4.5.6\n")
        self.commit("first")
        self.put("b.md", "cd /scratch/x\n")
        self.commit("second, from /scratch/y")
        self.put("c.md", "fine\n")
        self.commit("third")
        r = self.check("--history")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("commits scanned: 3", r.stdout)
        self.assertRegex(r.stdout, r"\n\s+1  private IPv4 address")
        self.assertRegex(r.stdout, r"\n\s+1  host path")
        self.assertIn("commits with any hit: 2", r.stdout)


if __name__ == "__main__":
    unittest.main()
