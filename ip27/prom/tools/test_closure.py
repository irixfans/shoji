"""Run: python3 -m unittest test_closure (from this directory).

Hand-made ELF files with a few functions each: the walk's edges, the copy barrier, indirect calls, both byte orders."""
import contextlib
import io
import struct
import tempfile
import unittest
from pathlib import Path

import closure

BASE = 0x1FC00000
NOP = 0


def j(off):
    return 0x08000000 | ((BASE + off) >> 2) & 0x3FFFFFF


def jal(off):
    return 0x0C000000 | ((BASE + off) >> 2) & 0x3FFFFFF


JR_RA, JALR_T9, JR_K0 = 0x03E00008, 0x0320F809, 0x03400008


def lui(rt, imm):
    return 0x3C000000 | rt << 16 | imm


def ori(rt, rs, imm):
    return 0x34000000 | rs << 21 | rt << 16 | imm


def beqz(off):
    return 0x10000000 | 0x04000000 | (off & 0xFFFF)        # beq r0, r0 is `b`; with rs=r0, rt=r0


def bne(off):
    return 0x14000000 | 1 << 21 | (off & 0xFFFF)           # bne at, r0, off


def elf(sections, order=">"):
    """An ELF64 with the given (name, address, [words]) PROGBITS sections and nothing else."""
    names = b"\0" + b"".join(n.encode() + b"\0" for n, _, _ in sections) + b".shstrtab\0"
    body, hdrs, off = b"", [], 0x40
    pos = 1
    for n, addr, words in sections:
        data = struct.pack(order + "%dI" % len(words), *words)
        hdrs.append((pos, 1, 6, addr, off + len(body), len(data)))
        body += data
        pos += len(n) + 1
    strpos = off + len(body)
    hdrs.append((pos, 3, 0, 0, strpos, len(names)))
    body += names
    shoff = off + len(body)
    out = bytearray(b"\x7fELF" + bytes([2, 1 if order == "<" else 2, 1]) + bytes(9))
    out += struct.pack(order + "HHIQQQIHHHHHH", 2, 8, 1, 0, 0, shoff, 0, 64, 0, 0, 64, len(hdrs) + 1, len(hdrs))
    out += bytes(0x40 - len(out)) + body
    out += bytes(64)                                        # the null section header
    for h in hdrs:
        out += struct.pack(order + "IIQQQQIIQQ", h[0], h[1], h[2], h[3], h[4], h[5], 0, 0, 0, 0)
    return bytes(out)


# fn_00000 (reset, vector area) calls A; A calls B; C is never called; D is called after the copy
FUNCS = ["0x00000 0x10 fn_00000", "0x00100 0x10 fn_00100", "0x00200 0x10 fn_00200", "0x00300 0x10 fn_00300",
         "0x00400 0x10 fn_00400", "0x00500 0x10 fn_00500", "0x00600 0x10 fn_00600"]
A, B, C, D, COPY, E = 0x100, 0x200, 0x300, 0x400, 0x500, 0x600


def section(off, words):
    return (".text.fn_%05x" % off, 0xC00000001FC00000 + off, words)


def build(reset, order=">", extra=()):
    a = [jal(B), NOP, JR_RA, NOP]
    leaf = [JR_RA, NOP, NOP, NOP]
    return elf([section(0, reset), section(A, a), section(B, leaf), section(C, leaf), section(D, leaf),
                section(COPY, leaf), section(E, leaf), *extra], order)


class Closure(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        (self.tmp / "functions.txt").write_text("# header\n" + "\n".join(FUNCS) + "\n")

    def run_closure(self, image, data="", copy=("fn_00500",), extra=()):
        (self.tmp / "data.txt").write_text(data)
        functions = closure.read_functions(self.tmp / "functions.txt")
        relocs = closure.datamap.loads("payload 8 sha256 x\n0x0 0x8 code\n" + data)[3]
        graph = closure.Graph(image, functions, relocs, list(copy), *extra)
        return {functions[2][o] for o in closure.closure(graph, {0})}

    def test_follows_calls_and_leaves_out_what_nothing_calls(self):
        got = self.run_closure(build([jal(A), NOP, JR_RA, NOP]))
        self.assertEqual(got, {"fn_00000", "fn_00100", "fn_00200"})

    def test_removing_a_call_edge_loses_the_callee(self):
        got = self.run_closure(build([NOP, NOP, JR_RA, NOP]))
        self.assertEqual(got, {"fn_00000"})
        # the same with the call one level down: A no longer calls B
        image = build([jal(A), NOP, JR_RA, NOP], extra=())
        broken = elf([section(0, [jal(A), NOP, JR_RA, NOP]), section(A, [NOP, NOP, JR_RA, NOP]),
                      section(B, [JR_RA, NOP])])
        self.assertIn("fn_00200", self.run_closure(image))
        self.assertNotIn("fn_00200", self.run_closure(broken))

    def test_little_endian_words_read_the_same(self):
        for order in "<>":
            got = self.run_closure(build([jal(A), NOP, JR_RA, NOP], order))
            self.assertEqual(got, {"fn_00000", "fn_00100", "fn_00200"}, order)

    def test_copy_stops_what_follows_its_call(self):
        reset = [jal(COPY), NOP, jal(D), NOP, JR_RA, NOP]
        got = self.run_closure(build(reset))
        self.assertIn("fn_00500", got)
        self.assertNotIn("fn_00400", got)

    def test_nothing_after_the_copy_calls_delay_slot_is_followed(self):
        reset = [jal(COPY), ori(4, 0, 1), jal(D), NOP, JR_RA, NOP]
        self.assertNotIn("fn_00400", self.run_closure(build(reset)))

    def test_calls_before_the_copy_and_on_either_branch_path_are_followed(self):
        reset = [bne(2), NOP, jal(A), NOP, jal(COPY), NOP, JR_RA, NOP]
        got = self.run_closure(build(reset))
        self.assertIn("fn_00100", got)
        self.assertNotIn("fn_00400", got)

    def test_code_after_a_return_is_not_walked(self):
        got = self.run_closure(build([JR_RA, NOP, jal(A), NOP]))
        self.assertEqual(got, {"fn_00000"})

    def test_a_tail_jump_out_of_the_section_is_an_edge(self):
        got = self.run_closure(build([j(A), NOP]))
        self.assertEqual(got, {"fn_00000", "fn_00100", "fn_00200"})

    def test_indirect_call_reaches_a_function_a_data_pointer_names(self):
        reset = [JALR_T9, NOP, JR_RA, NOP]
        self.assertNotIn("fn_00300", self.run_closure(build(reset)))
        got = self.run_closure(build(reset), data="reloc 0x0 8 fn_00300\n")
        self.assertIn("fn_00300", got)
        self.assertNotIn("fn_00600", got)

    def test_a_pointer_to_a_label_inside_a_function_reaches_that_function(self):
        got = self.run_closure(build([JALR_T9, NOP, JR_RA, NOP]), data="reloc 0x0 8 fn_00300+0x8\n")
        self.assertIn("fn_00300", got)

    def test_a_pointer_with_no_indirect_call_reaches_nothing(self):
        got = self.run_closure(build([JR_RA, NOP]), data="reloc 0x0 8 fn_00300\n")
        self.assertNotIn("fn_00300", got)

    def test_indirect_call_reaches_a_function_whose_address_the_code_builds(self):
        reset = [lui(25, BASE >> 16 & 0xFFFF), ori(25, 25, 0x300 | (BASE & 0xFFFF)), JALR_T9, NOP, JR_RA, NOP]
        self.assertIn("fn_00300", self.run_closure(build(reset)))
        plain = [lui(25, 0x1234), ori(25, 25, 0x300), JALR_T9, NOP, JR_RA, NOP]
        self.assertNotIn("fn_00300", self.run_closure(build(plain)))

    def test_a_function_with_no_section_is_scanned_from_the_image(self):
        image = bytearray(0x700)
        struct.pack_into(">4I", image, C, jal(E), NOP, JR_RA, NOP)
        no_c = elf([section(0, [jal(C), NOP, JR_RA, NOP]), section(E, [JR_RA, NOP])])
        self.assertEqual(self.run_closure(no_c), {"fn_00000", "fn_00300"})
        self.assertEqual(self.run_closure(no_c, extra=(bytes(image),)), {"fn_00000", "fn_00300", "fn_00600"})

    def test_pre_copy_check_names_a_missing_function(self):
        (self.tmp / "data.txt").write_text("payload 8 sha256 x\n0x0 0x8 code\n")
        elf_path = self.tmp / "a.elf"
        elf_path.write_bytes(build([jal(A), NOP, JR_RA, NOP]))
        pre = self.tmp / "pre.txt"
        argv = ["--functions", str(self.tmp / "functions.txt"), "--data", str(self.tmp / "data.txt"),
                "--copy", "fn_00500", "--vector-end", "0x10", "--pre-copy", str(pre), str(elf_path)]
        pre.write_text("0x00200 fn_00200\n")
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(closure.main(argv), 0)
            pre.write_text("0x00200 fn_00200\n0x00300 fn_00300\n")
            self.assertEqual(closure.main(argv), 1)


if __name__ == "__main__":
    unittest.main()
