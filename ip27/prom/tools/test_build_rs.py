"""Run: python3 -m unittest test_build_rs (from this directory). Compiles both ports' build.rs with the host rustc
(skipped when there is none) and runs it on a hand-made source tree and on the real ones."""
import os
import shutil
import subprocess
import tempfile
import unittest

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..")
PORTS = ("ip27", "ip35")
BIN = {}
WORK = tempfile.mkdtemp(prefix="build_rs_")


def tearDownModule():
    shutil.rmtree(WORK, ignore_errors=True)


def compiled(port):
    if port not in BIN:
        BIN[port] = os.path.join(WORK, port)
        subprocess.run(["rustc", "--edition", "2021", "-o", BIN[port], os.path.join(ROOT, port, "prom", "build.rs")], check=True, capture_output=True)
    return BIN[port]


def put(path, text):
    with open(path, "w") as f:
        f.write(text)


def run_build(port, manifest):
    """(exit status, stderr, link.ld) of the port's build.rs on the tree at `manifest`."""
    out = tempfile.mkdtemp(dir=WORK)
    env = dict(os.environ, CARGO_MANIFEST_DIR=manifest, OUT_DIR=out, CARGO_CFG_TARGET_ARCH="x86")
    p = subprocess.run([compiled(port)], env=env, capture_output=True, text=True)
    ld = os.path.join(out, "link.ld")
    if not os.path.exists(ld):
        return p.returncode, p.stderr, ""
    with open(ld) as f:
        return p.returncode, p.stderr, f.read()


def per_port(test):
    """Runs the test once for each port, passing its name."""
    def wrapper(self):
        for port in PORTS:
            with self.subTest(port=port):
                test(self, port)
    return wrapper


@unittest.skipUnless(shutil.which("rustc"), "needs rustc")
class BuildRs(unittest.TestCase):
    def tree(self, src, functions, tsv=None, layout=None):
        d = tempfile.mkdtemp(dir=WORK)
        os.mkdir(os.path.join(d, "src"))
        put(os.path.join(d, "src", "a.rs"), src)
        put(os.path.join(d, "functions.txt"), "# c\n" + functions)
        if tsv is not None:
            put(os.path.join(d, "subsystems.tsv"), tsv)
        if layout is not None:
            put(os.path.join(d, "ovf-layout.txt"), layout)
        return d

    FUNCS = "0x00100 0x80 fn_00100\n0x3d138 0x170 fn_3d138\n"
    SRC = '#[link_section = ".text.fn_00100"]\nfn a() {}\n#[link_section = ".text.ovf.fn_3d138_ak"]\nfn b() {}\n'

    @per_port
    def test_an_alias_suffix_is_kept_on_the_input_and_dropped_from_the_output(self, port):
        rc, err, ld = run_build(port, self.tree(self.SRC, self.FUNCS))
        self.assertEqual(rc, 0, err)
        self.assertIn("KEEP(*(.text.ovf.fn_3d138_ak))", ld)
        self.assertRegex(ld, r"\n  \.text\.ovf\.fn_3d138 [^\n]*KEEP")

    @per_port
    def test_an_aliased_overflow_function_goes_where_the_layout_puts_it(self, port):
        rc, err, ld = run_build(port, self.tree(self.SRC, self.FUNCS, layout="fn_3d138 0xc00000001fc7a000\n"))
        self.assertEqual(rc, 0, err)
        self.assertIn(".text.ovf.fn_3d138 0xc00000001fc7a000 :", ld)

    @per_port
    def test_a_code_entry_with_no_section_fails_the_build(self, port):
        rc, err, _ = run_build(port, self.tree(self.SRC, self.FUNCS + "0x00200 0x20 fn_00200\n"))
        self.assertNotEqual(rc, 0)
        self.assertIn("0x200 fn_00200", err)

    @per_port
    def test_data_entries_need_no_section(self, port):
        tsv = "0x00300\tx\tfoo_data\tdata and not code: a table\tspec\n"
        rc, err, _ = run_build(port, self.tree(self.SRC, self.FUNCS + "0x00300 0x20 fn_00300\n0x00400 0x20 data_00400\n", tsv))
        self.assertEqual(rc, 0, err)

    @per_port
    def test_a_section_name_that_is_not_the_pattern_fails_the_build(self, port):
        for bad in ('.text.fn_00100ak', '.text.fn_', '.text.fn_00100_', '.text.fn_00100.x', '.text.fn_0010G', '.text.ovf.fn_00100.', '.text.fn_00100_a.b'):
            src = self.SRC + '#[link_section = "%s"]\nfn c() {}\n' % bad
            rc, err, _ = run_build(port, self.tree(src, self.FUNCS))
            self.assertNotEqual(rc, 0, bad)
            self.assertIn("a.rs:5", err)

    @per_port
    def test_two_spellings_of_one_function_fail_the_build(self, port):
        src = self.SRC + '#[link_section = ".text.ovf.fn_3d138_zz"]\nfn c() {}\n'
        rc, err, _ = run_build(port, self.tree(src, self.FUNCS))
        self.assertNotEqual(rc, 0)
        self.assertIn("both place", err)

    @per_port
    def test_comments_may_name_the_pattern(self, port):
        rc, err, _ = run_build(port, self.tree("// the section `.text.fn_<offset>`\n" + self.SRC, self.FUNCS))
        self.assertEqual(rc, 0, err)

    @per_port
    def test_every_code_entry_of_the_real_trees_has_a_section(self, port):
        rc, err, _ = run_build(port, os.path.join(ROOT, port, "prom"))
        self.assertEqual(rc, 0, err)


if __name__ == "__main__":
    unittest.main()
