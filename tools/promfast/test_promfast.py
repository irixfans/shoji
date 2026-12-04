"""promfast tests that need neither the payload nor the toolchain image: argument parsing, the block and
branch analysis on a hand-encoded word sequence, and the size table."""
import contextlib
import hashlib
import importlib.machinery
import importlib.util
import io
import json
import os
import subprocess
import tempfile
import unittest
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
_loader = importlib.machinery.SourceFileLoader("promfast", os.path.join(HERE, "promfast"))
pf = importlib.util.module_from_spec(importlib.util.spec_from_loader("promfast", _loader))
_loader.exec_module(pf)

R = {n: i for i, n in enumerate(pf.N64)}


def i_(op, rs, rt, imm):
    return op << 26 | rs << 21 | rt << 16 | imm & 0xFFFF


def r_(rs, rt, rd, fn, sh=0):
    return rs << 21 | rt << 16 | rd << 11 | sh << 6 | fn


def branch(op, rs, rt, at, to):
    return i_(op, R[rs], R[rt], (to - at - 4) >> 2)


NOP = 0
JR_RA = r_(31, 0, 0, 8)
B = 0x100       # the sequence's flash offset


def sample():
    """A function written for this test: frame, a conditional skip, a constant, two calls, a jump out, a return."""
    return [
        i_(0x19, R["sp"], R["sp"], -32),                      # 00 daddiu sp,sp,-32
        i_(0x3F, R["sp"], R["ra"], 24),                       # 04 sd ra,24(sp)
        branch(4, "a0", "zero", B + 0x08, B + 0x34),          # 08 beq a0,zero,34
        i_(0x0F, 0, R["a1"], 0x1FC7),                         # 0c lui a1,0x1fc7 (delay slot)
        i_(0x0D, R["a1"], R["a1"], 0x6FA8),                   # 10 ori a1,a1,0x6fa8
        3 << 26 | (0x2000 + 0x0FC00000) >> 2,                 # 14 jal flash 0x2000
        i_(0x37, R["gp"], R["t9"], 16),                       # 18 ld t9,16(gp) (delay slot)
        r_(R["t9"], 0, R["ra"], 9),                           # 1c jalr t9
        NOP,                                                  # 20
        branch(4, "zero", "zero", B + 0x24, B + 0x34),        # 24 b 34
        NOP,                                                  # 28
        2 << 26 | (0x4000 + 0x0FC00000) >> 2,                 # 2c j flash 0x4000
        NOP,                                                  # 30
        i_(0x37, R["sp"], R["ra"], 24),                       # 34 ld ra,24(sp)
        JR_RA,                                                # 38
        i_(0x19, R["sp"], R["sp"], 32),                       # 3c daddiu sp,sp,32 (delay slot)
    ]


FUNCS = {B: (0x40, "fn_00100"), 0x2000: (8, "fn_02000"), 0x4000: (8, "fn_04000")}
SUBS = {0x2000: ("util", "do_thing")}


class Decode(unittest.TestCase):
    def test_fields(self):
        i = pf.decode(i_(0x19, R["sp"], R["sp"], -32), 0)
        self.assertEqual((i.op, i.kind, pf.sx(i.imm)), ("daddiu", "alu", -32))
        j = pf.decode(3 << 26 | (0x2000 + 0x0FC00000) >> 2, 0)
        self.assertEqual((j.op, j.kind, j.target), ("jal", "call", 0x2000))
        self.assertEqual(pf.decode(JR_RA, 0).kind, "ret")
        self.assertEqual(pf.decode(branch(5, "a0", "a1", 0x10, 0x4), 0x10).target, 0x4)

    def test_cop0_and_cache(self):
        mf = pf.decode(16 << 26 | 0 << 21 | R["t0"] << 16 | 12 << 11, 0)
        self.assertEqual((mf.op, mf.rd, mf.kind), ("mfc0", 12, "cop0"))
        self.assertEqual(pf.decode(16 << 26 | 16 << 21 | 24, 0).op, "eret")
        c = pf.decode(i_(0x2F, R["a0"], 0x15, 0), 0)
        self.assertEqual((c.op, c.kind, c.rt), ("cache", "cache", 0x15))


class Summary(unittest.TestCase):
    def setUp(self):
        self.words = sample()
        self.insns = pf.decode_all(self.words, B)

    def test_blocks(self):
        bl = pf.blocks_of(self.insns, B, 0x40)
        spans = [(b["start"] - B, b["end"] - B) for b in bl]
        self.assertEqual(spans, [(0, 0x10), (0x10, 0x2C), (0x2C, 0x34), (0x34, 0x40)])
        self.assertEqual([(l, t - B) for l, t in bl[0]["succs"]], [("taken", 0x34), ("fall", 0x10)])
        self.assertEqual([(l, t - B) for l, t in bl[1]["succs"]], [("jump", 0x34)])
        self.assertEqual([b["term"] for b in bl], ["branch", "jump", "tail", "return"])

    def test_frame_and_calls(self):
        self.assertEqual(pf.frame(self.insns), (32, [(R["ra"], 24)]))
        sites = pf.call_sites(self.insns, B, 0x40, FUNCS, SUBS)
        self.assertEqual([(o - B, "util do_thing" in t, "gp slot +0x10" in t) for o, t in sites], [(0x14, True, False), (0x1C, False, True)])

    def test_constants_report_the_built_value_once(self):
        cs = pf.constants(self.insns)
        self.assertEqual([(o - B, r, v) for o, r, v in cs], [(0x10, R["a1"], 0x1FC76FA8)])
        self.assertIn("flash offset 0x76fa8", pf.flash_note(0x1FC76FA8))
        self.assertEqual(pf.flash_note(0x1234), "")

    def test_text(self):
        t = pf.summarize(self.words, B, FUNCS, SUBS, "fn_00100")
        for want in ("size 64 bytes, 16 instructions", "frame 32 bytes; saved: ra@sp+0x18", "gp+0x10 w8", "a1 = 0x1fc76fa8 (flash offset 0x76fa8)",
                     "b0 +0x0..+0x10 4 on beq a0,zero -> taken b3, fall b1", "tail to 0x4000 fn_04000", "ends: 1 return(s); 1 tail jump(s)"):
            self.assertIn(want, t)

    def test_jump_table_and_privileged(self):
        w = [r_(0, R["a0"], R["t0"], 0x38, 3),                # dsll t0,a0,3
             r_(R["t0"], R["a1"], R["t0"], 0x2D),             # daddu t0,t0,a1
             i_(0x37, R["t0"], R["t0"], 0),                   # ld t0,0(t0)
             r_(R["t0"], 0, 0, 8), NOP,                       # jr t0 ; nop
             16 << 26 | 4 << 21 | R["t1"] << 16 | 12 << 11,   # mtc0 t1,c0_12
             i_(0x2F, R["a0"], 0x15, 0), JR_RA, NOP]
        t = pf.summarize(w, 0, {0: (36, "fn_00000")}, {})
        self.assertIn("jump table", t)
        self.assertIn("mtc0 t1, c0 12 (Status)", t)
        self.assertIn("cache op 0x15", t)

    def test_loop_and_likely_branch(self):
        w = [branch(0x15, "a0", "zero", 0, 0), NOP, JR_RA, NOP]    # bnel a0,zero,self
        bl = pf.blocks_of(pf.decode_all(w, 0), 0, 16)
        self.assertEqual([(l, t) for l, t in bl[0]["succs"]], [("taken", 0), ("likely-fall", 8)])


class Sizes(unittest.TestCase):
    SECTIONS = [(".text.fn_100", 16), (".text.k1.fn_200", 32), (".text.ovf.fn_300", 40), (".text.ovf.fn_300.post", 8), (".rodata", 4), (".text.fn_400", 12)]
    FN = {0x100: (16, "a"), 0x200: (24, "b"), 0x300: (32, "c"), 0x400: (12, "d")}

    def test_pieces_add_up(self):
        p = pf.piece_sizes(self.SECTIONS)
        self.assertEqual(p, {0x100: ("text", 16), 0x200: ("text", 32), 0x300: ("ovf", 48), 0x400: ("text", 12)})

    def test_rows(self):
        rows = pf.size_rows(pf.piece_sizes(self.SECTIONS), self.FN)
        self.assertEqual(pf.format_rows(rows), "0x100 16 16 yes\n0x200 32 24 no\n0x300 48 32 ovf\n0x400 12 12 yes\n")
        self.assertEqual([r[0] for r in pf.size_rows(pf.piece_sizes(self.SECTIONS), self.FN, {0x200})], [0x200])


class Layout(unittest.TestCase):
    def test_the_ip27_builds_the_free_layout_by_default_and_the_ip35_still_the_sgi_one(self):
        self.assertEqual((pf.layout_of("ip27", None), pf.layout_of("ip35", None)), ("free", "sgi"))
        self.assertEqual((pf.layout_of("ip27", "sgi"), pf.layout_of("ip35", "free")), ("sgi", "free"))

    def test_the_free_layout_is_placed_by_the_free_link_and_the_sgi_layout_by_the_overflow_list(self):
        self.assertEqual(pf.layout_pass("ip27", "free", "/e.elf"), ["python3", "-I", "/src/tools/pack/freelink.py", "layout", "ip27", "/e.elf", "free-layout.txt"])
        self.assertEqual(pf.layout_pass("ip35", "sgi", "/e.elf"),
                         ["python3", "-I", "/src/ip27/prom/tools/ovf_layout.py", "--port", "ip35", "/e.elf", "functions.txt", "ovf-layout.txt"])

    def test_only_the_free_layout_sets_prom_layout(self):
        self.assertEqual((pf.layout_env("free"), pf.layout_env("sgi")), ({"PROM_LAYOUT": "free"}, {}))

    def test_the_free_layout_always_has_a_second_pass_and_the_sgi_layout_only_for_overflow_code(self):
        self.assertEqual([pf.needs_layout_pass(l, ovf) for l in ("free", "sgi") for ovf in (False, True)], [True, True, False, True])

    def test_the_scenarios_run_on_the_free_image_for_a_free_link(self):
        self.assertEqual(pf.run_argv("ip27", "free", "/e.elf"), ["--machine", "ip27", "--free", "/payload", "/e.elf"])
        self.assertEqual(pf.run_argv("ip35", "sgi", "/e.elf"), ["--machine", "ip35", "/payload", "/e.elf"])

    def test_a_function_that_outgrew_sgis_span_moves_in_the_free_layout(self):
        sections, fn = [(".text.fn_100", 16), (".text.fn_200", 32), (".text.ovf.fn_300", 40)], {0x100: (16, "a"), 0x200: (24, "b"), 0x300: (32, "c")}
        rows = pf.size_rows(pf.piece_sizes(sections), fn, layout="free")
        self.assertEqual(pf.format_rows(rows), "0x100 16 16 yes\n0x200 32 24 moves\n0x300 40 32 moves\n")

    def test_the_layout_option_is_checked_before_building(self):
        for cmd in ("sizes", "scen"):
            with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as e:
                pf.main([cmd, "--port", "ip27", "--layout", "hybrid"] + (["f.py"] if cmd == "scen" else []))
            self.assertEqual(e.exception.code, 2)


class Order(unittest.TestCase):
    def test_build_dirs(self):
        self.assertEqual(pf.build_dirs("ip27", "be"), ("mips64-r10000-none", "mips64-r10000-none", "ip27"))
        self.assertEqual(pf.build_dirs("ip27", "le"), ("mips64el-r10000-none", "mips64el-r10000-none", "ip27-le"))
        self.assertEqual(pf.build_dirs("ip35", "be"), ("mips64-r10000-none", "target", "ip35"))
        self.assertEqual(pf.build_dirs("ip35", "le"), ("mips64el-r10000-none", "target-le", "ip35-le"))

    def test_little_endian_target_differs_only_in_byte_order(self):
        def load(order):
            with open(os.path.join(pf.REPO, "ip27/prom/targets", pf.TARGETS[order] + ".json")) as f:
                return json.load(f)
        be, le = load("be"), load("le")
        self.assertEqual((le["target-endian"], le["llvm-target"], le["data-layout"][0]), ("little", "mips64el-unknown-none", "e"))
        for k in ("target-endian", "llvm-target", "data-layout", "metadata"):
            be.pop(k), le.pop(k)
        self.assertEqual(be, le)

    def test_sizes_takes_an_order(self):
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as e:
            pf.main(["sizes", "--port", "ip35", "--order", "mixed"])
        self.assertEqual(e.exception.code, 2)

    def test_build_scripts_check_the_order_before_building(self):
        for port in ("ip27", "ip35"):
            r = subprocess.run(["sh", os.path.join(pf.REPO, port, "prom", "build.sh"), "--order", "mixed", "/nonexistent"], capture_output=True, text=True)
            self.assertEqual((r.returncode, "--order be|le" in r.stderr), (2, True), port)


class Link(unittest.TestCase):
    def test_overlap_warnings_are_deduplicated(self):
        log = "\n".join(["warning: linker stderr: rust-lld: section .text.fn_03bf4 file range overlaps with .text.fn_03bf8",
                         "         rust-lld: section .text.fn_03bf4 virtual address range overlaps with .text.fn_03bf8",
                         "         rust-lld: section .text.fn_03bf4 load address range overlaps with .text.fn_03bf8",
                         "         ld.lld: error: undefined symbol: foo", "warning: unused macro"])
        self.assertEqual(pf.link_problems(log), [".text.fn_03bf4 overlaps .text.fn_03bf8", "error: undefined symbol: foo"])


    def test_assertion_message_and_data_sections(self):
        log = "warning: linker stderr: rust-lld: the PROM rebuild has no data of its own yet\nwarning: unused macro"
        self.assertEqual(pf.link_problems(log), ["the PROM rebuild has no data of its own yet"])
        secs = [(".text.fn_100", 16), (".rodata", 12), (".sdata", 0)]
        self.assertEqual(pf.data_problems(secs, pf.PORTS["ip35"]["data"]), [".rodata has 12 bytes of data the PROM rebuild has no place for"])
        self.assertEqual(pf.data_problems(secs, pf.PORTS["ip27"]["data"]), [])      # IP27 keeps its data objects in .rodata

    def test_sizes_exits_non_zero_on_a_data_section(self):
        args = mock.Mock(port="ip35", offsets=[])
        for errs, want in (([".text.fn_1 overlaps .text.fn_2"], 0), ([], 0), ([".rodata has 12 bytes of data"], 1)):
            with mock.patch.object(pf, "load_functions", return_value={}), mock.patch.object(pf, "run_build", return_value=("x.elf", errs)), \
                    mock.patch.object(pf, "read_sections", return_value=[]), contextlib.redirect_stdout(io.StringIO()) as out:
                self.assertEqual(pf.cmd_sizes(args), want, errs)
            self.assertEqual(out.getvalue().count("# link: "), len(errs))


class Decompile(unittest.TestCase):
    def test_cache_key_follows_what_was_analysed(self):
        base = pf.cache_key("aa" * 32, "img1")
        self.assertEqual(base, pf.cache_key("aa" * 32, "img1"))
        self.assertEqual(len(base), 16)
        for other in (pf.cache_key("ab" + "aa" * 31, "img1"), pf.cache_key("aa" * 32, "img2"),
                      pf.cache_key("aa" * 32, "img1", lang="MIPS:BE:32:default"), pf.cache_key("aa" * 32, "img1", base=0x1FC00000)):
            self.assertNotEqual(base, other)

    def test_payload_hash_is_of_the_bytes(self):
        with tempfile.NamedTemporaryFile() as f:
            f.write(b"abc")
            f.flush()
            self.assertEqual(pf.sha256_file(f.name), hashlib.sha256(b"abc").hexdigest())

    def test_names_use_subsystem_names_and_ghidra_addresses(self):
        funcs = {0x100: (0x20, "fn_00100"), 0x200: (0x8, "fn_00200")}
        rows = pf.ghidra_names(funcs, {0x100: ("cache", "icache clear")}).splitlines()
        self.assertEqual(rows, ["0xc00000001fc00100 0x20 icache_clear", "0xc00000001fc00200 0x8 fn_00200"])

    def test_script_arguments(self):
        self.assertEqual(pf.ghidra_script_args("/job/n", 0x1A24, 0x40, "/job/o"),
                         ["-postScript", "PromDecompile.java", "/job/n", "0xc00000001fc01a24", "0x40", "/job/o"])

    def test_the_load_is_big_endian_mips64_in_the_cached_window(self):
        self.assertEqual((pf.GHIDRA_LANG, pf.GHIDRA_BASE), ("MIPS:BE:64:default", 0xC00000001FC00000))


class Args(unittest.TestCase):
    def run_main(self, argv, env=None):
        out, err = io.StringIO(), io.StringIO()
        with mock.patch.dict(os.environ, env or {}), contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            try:
                rc = pf.main(argv)
            except SystemExit as e:
                rc = e.code
        return rc, out.getvalue(), err.getvalue()

    def test_offsets(self):
        self.assertEqual([pf.parse_offset(x) for x in ("0x438c8", "438c8", "100")], [0x438C8, 0x438C8, 0x100])
        with self.assertRaises(pf.Die):
            pf.parse_offset("zz")

    def test_port_is_required_and_checked(self):
        self.assertEqual(self.run_main(["summary", "0x0"])[0], 2)
        self.assertEqual(self.run_main(["summary", "--port", "ip99", "0x0"])[0], 2)

    def test_missing_payload_is_named(self):
        env = {k: "" for k in ("IP35PROM_PAYLOAD", "IP27PROM_PAYLOAD")}
        rc, _, err = self.run_main(["summary", "--port", "ip35", "0x0"], env)
        self.assertEqual(rc, 2)
        self.assertIn("IP35PROM_PAYLOAD", err)

    def test_not_a_function_start(self):
        rc, _, err = self.run_main(["summary", "--port", "ip35", "0x3"], {"IP35PROM_PAYLOAD": "/nonexistent"})
        self.assertEqual(rc, 2)
        self.assertIn("not a function start", err)

    def test_work_dir_required(self):
        rc, _, err = self.run_main(["sizes", "--port", "ip35"], {"PROMFAST_WORK": ""})
        self.assertEqual((rc, "PROMFAST_WORK" in err), (2, True))

    def test_decompile_argument_errors(self):
        env = {"IP35PROM_PAYLOAD": "/nonexistent", "PROMFAST_WORK": ""}
        self.assertEqual(self.run_main(["decompile", "0x0"])[0], 2)                       # no --port
        rc, _, err = self.run_main(["decompile", "--port", "ip35", "0x3"], env)
        self.assertEqual((rc, "not a function start" in err), (2, True))
        rc, _, err = self.run_main(["decompile", "--port", "ip35", "0x0"], env)
        self.assertEqual((rc, "no such payload" in err), (2, True))
        with tempfile.NamedTemporaryFile() as f:
            rc, _, err = self.run_main(["decompile", "--port", "ip35", "0x0"], dict(env, IP35PROM_PAYLOAD=f.name))
        self.assertEqual((rc, "PROMFAST_WORK" in err), (2, True))

    def test_container_paths(self):
        self.assertEqual(pf.container_path(os.path.join(pf.REPO, "tools", "x.py"), "/nowhere"), "/src/tools/x.py")
        with self.assertRaises(pf.Die):
            pf.container_path("/etc/passwd", "/nowhere")


if __name__ == "__main__":
    unittest.main()
