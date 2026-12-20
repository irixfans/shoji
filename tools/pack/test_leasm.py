"""Run: python3 -m unittest test_leasm (from this directory). Text tests need nothing; the behaviour tests assemble with llvm-mc
and run under Unicorn (the toolchain image has both): SGI's lines on a big-endian CPU and leasm's lines on a little-endian CPU
see the same bytes at the same addresses and must leave the same registers and the same bytes."""
import os
import random
import shutil
import struct
import subprocess
import tempfile
import unittest

import leasm

try:
    from unicorn import (UC_ARCH_MIPS, UC_MODE_BIG_ENDIAN, UC_MODE_LITTLE_ENDIAN, UC_MODE_MIPS64, Uc, UcError)
    from unicorn import mips_const as mc
except ImportError:
    Uc = None

MC = shutil.which("llvm-mc") and shutil.which("ld.lld")
CODE, DATA, STACK = 0x1000000, 0x2000000, 0x3000000
SIZE = 0x10000


def rewrite(lines):
    out, _ = leasm.Rewriter(list(lines), 0), 0
    return out.run()


def assemble(lines, little):
    text = "\n".join([".set noreorder", ".set noat"] + lines) + "\n"
    with tempfile.TemporaryDirectory() as d:
        src = os.path.join(d, "a.s")
        with open(src, "w") as f:
            f.write(text)
        subprocess.run(["llvm-mc", "-triple=mips64el" if little else "-triple=mips64", "-mcpu=mips4", "-target-abi=n64",
                        "-filetype=obj", src, "-o", os.path.join(d, "a.o")], check=True, capture_output=True)
        subprocess.run(["ld.lld", "-m", "elf64ltsmip" if little else "elf64btsmip", "-Ttext=%#x" % CODE, "-e", "0", "--oformat=binary",
                        os.path.join(d, "a.o"), "-o", os.path.join(d, "a.bin")], check=True, capture_output=True)
        with open(os.path.join(d, "a.bin"), "rb") as f:
            return f.read()


REGS = {n: getattr(mc, "UC_MIPS_REG_%d" % i) for i, n in enumerate(leasm.NAMES)} if Uc else {}


def run(lines, little, seed, regs=("a0", "a1", "a2", "a3", "v0", "v1", "t0", "t1")):
    """Run `lines` to the `halt` label's address; (registers, data bytes, stack bytes)."""
    code = assemble(lines + ["nop", "nop"], little)
    rnd = random.Random(seed)
    mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | (UC_MODE_LITTLE_ENDIAN if little else UC_MODE_BIG_ENDIAN))
    for base in (CODE, DATA, STACK):
        mu.mem_map(base, SIZE)
    mu.mem_write(DATA, bytes(rnd.getrandbits(8) for _ in range(SIZE)))
    mu.mem_write(CODE, code)
    for n in regs:
        mu.reg_write(REGS[n], rnd.getrandbits(64))
    mu.reg_write(REGS["a0"], DATA + 0x100)
    mu.reg_write(REGS["a1"], DATA + 0x200)
    mu.reg_write(REGS["sp"], STACK + 0x8000)
    mu.reg_write(REGS["ra"], CODE + 0x800)
    try:
        mu.emu_start(CODE, CODE + 0x800, count=5000)
    except UcError as e:
        raise AssertionError("run failed: %s" % e)
    # $ra after a call is an address in code whose length differs
    got = {n: mu.reg_read(REGS[n]) for n in leasm.NAMES if n not in ("k0", "k1", "at", "ra")}
    return got, bytes(mu.mem_read(DATA, SIZE)), bytes(mu.mem_read(STACK + 0x7000, 0x1000))


@unittest.skipUnless(Uc and MC, "needs unicorn and llvm-mc")
class Behaviour(unittest.TestCase):
    def same(self, lines, seeds=range(6)):
        new = rewrite(lines)
        self.assertNotEqual(new, lines, "nothing was rewritten")
        for seed in seeds:
            self.assertEqual(run(lines, False, seed), run(new, True, seed), "seed %d\n%s" % (seed, "\n".join(new)))

    def test_word_load_signed_and_unsigned(self):
        self.same(["lw $v0, 8($a0)", "lwu $v1, 12($a0)", "jr $ra", "nop"])

    def test_doubleword_load_and_store(self):
        self.same(["ld $v0, 8($a0)", "sd $v0, 24($a1)", "ld $v1, 24($a1)", "jr $ra", "nop"])

    def test_halfword_loads_and_store(self):
        self.same(["lh $v0, 2($a0)", "lhu $v1, 6($a0)", "sh $v0, 10($a1)", "sh $v1, 12($a1)", "jr $ra", "nop"])

    def test_word_store_and_a_byte_view_of_it(self):
        self.same(["sw $a2, 16($a1)", "lbu $v0, 16($a1)", "lbu $v1, 19($a1)", "jr $ra", "nop"])

    def test_a_set_bit_loop_on_a_word(self):
        self.same(["addiu $v1, $zero, 1", "1:", "ll $v0, 8($a0)", "or $t0, $v0, $v1", "sc $t0, 8($a0)", "beql $t0, $zero, 1b", "nop",
                   "lw $a2, 8($a0)", "jr $ra", "nop"])

    def test_a_store_conditional_of_a_doubleword(self):
        self.same(["lld $v0, 16($a0)", "daddiu $t1, $v0, 5", "scd $t1, 16($a0)", "ld $a2, 16($a0)", "jr $ra", "nop"])

    def test_unrewritten_lines_differ(self):
        """The control: SGI's own lines on a little-endian CPU read the other order, so the tests above can fail."""
        lines = ["lw $v0, 8($a0)", "ld $v1, 8($a0)", "jr $ra", "nop"]
        self.assertNotEqual(run(lines, False, 1), run(lines, True, 1))

    def test_load_into_its_own_base(self):
        self.same(["ld $a0, 0($a0)", "lw $a1, 4($a1)", "jr $ra", "nop"])

    def test_a_negative_word_keeps_its_sign_extension(self):
        self.same(["lw $v0, 0($a0)", "bltz $v0, 1f", "nop", "daddiu $v1, $zero, 1", "1:", "jr $ra", "nop"])

    def test_stack_saves_of_callee_saved_registers_are_left_alone(self):
        lines = ["daddiu $sp, $sp, -32", "sd $ra, 0($sp)", "sd $s0, 8($sp)", "ld $s0, 8($sp)", "ld $ra, 0($sp)", "jr $ra", "daddiu $sp, $sp, 32"]
        self.assertEqual(rewrite(lines), lines)

    def test_a_slot_that_an_argument_was_saved_to_is_reversed_for_every_access(self):
        self.same(["daddiu $sp, $sp, -32", "sd $a1, 0($sp)", "ld $s3, 0($sp)", "sd $s3, 8($a0)", "jr $ra", "daddiu $sp, $sp, 32"])

    def test_stack_saves_of_arguments_are_reversed_and_read_back_alike(self):
        self.same(["daddiu $sp, $sp, -32", "sd $a2, 8($sp)", "sw $a3, 16($sp)", "ld $v0, 8($sp)", "lw $v1, 16($sp)", "jr $ra", "daddiu $sp, $sp, 32"])

    def test_global_pointer_loads_are_left_alone(self):
        lines = ["ld $v0, -31736($gp)", "jr $ra", "nop"]
        self.assertEqual(rewrite(lines), lines)

    def test_a_zero_store_is_left_alone(self):
        lines = ["sd $zero, 0($a0)", "sw $zero, 8($a0)", "jr $ra", "nop"]
        self.assertEqual(rewrite(lines), lines)

    def test_a_store_in_the_delay_slot_of_a_return(self):
        self.same(["jr $ra", "sd $a2, 0($a0)"])

    def test_a_load_in_the_delay_slot_of_a_branch_that_does_not_read_it(self):
        self.same(["beqz $a2, 1f", "lw $v0, 0($a0)", "daddiu $v1, $zero, 7", "1:", "jr $ra", "nop"])

    def test_a_load_in_a_slot_that_the_branch_reads_runs_on_both_paths(self):
        # the branch tests the old $v0; the slot then loads into it
        self.same(["andi $v0, $a2, 1", "bnez $v0, 1f", "lw $v0, 0($a0)", "daddiu $v1, $zero, 7", "1:", "jr $ra", "nop"])

    def test_a_load_in_the_slot_of_a_call(self):
        self.same(["jal 1f", "ld $a2, 8($a0)", "b 2f", "nop", "1:", "sd $a2, 0($a1)", "jr $ra", "nop", "2:", "jr $ra", "nop"])

    def test_a_likely_branch_runs_its_slot_only_when_taken(self):
        self.same(["andi $v0, $a2, 1", "beql $v0, $zero, 1f", "lw $v1, 0($a0)", "daddiu $v1, $zero, 7", "1:", "jr $ra", "nop"])

    def test_the_slot_two_paths_share(self):
        self.same(["andi $v0, $a2, 1", "beqz $v0, 2f", "nop", "bnez $a3, 3f", "1:", "lw $v1, 4($a0)", "2:", "daddiu $a2, $a2, 1", "jr $ra", "nop", "3:", "b 1b", "nop"])


    def test_a_live_k0_is_not_used_as_a_temporary(self):
        self.same(["or $k0, $a2, $zero", "lw $v0, 0($a0)", "ld $t0, 8($a0)", "or $v1, $k0, $zero", "jr $ra", "nop"])

    def test_a_load_through_k0_into_k1(self):
        self.same(["or $k0, $a0, $zero", "ld $k1, 8($k0)", "or $v0, $k1, $zero", "sd $k1, 24($a1)", "jr $ra", "nop"])

    def test_a_store_through_k0(self):
        self.same(["or $k0, $a1, $zero", "ld $a2, 8($a0)", "sd $a2, 16($k0)", "jr $ra", "nop"])


    def test_parked_registers_come_back(self):
        reads = ["daddu $v1, $v1, $%s" % n for n in leasm.SCRATCH_CANDIDATES if n not in ("v0", "v1")]
        self.same(["or $k0, $a2, $zero", "or $at, $a3, $zero", "ld $v0, 0($a0)", "sd $v0, 8($a1)"] + reads + ["jr $ra", "nop"])

    def test_a_constant_store_when_no_register_is_spare(self):
        # every candidate temporary is read at the end and HI/LO are in use, so only the constant can be reversed
        reads = ["daddu $v1, $v1, $%s" % n for n in leasm.SCRATCH_CANDIDATES if n not in ("k1", "v1")]
        self.same(["mflo $a3", "ori $k1, $zero, 0x1", "sd $k1, 8($a0)", "ori $k1, $zero, 0x2a", "sw $k1, 16($a0)"] + reads + ["jr $ra", "nop"])


class Text(unittest.TestCase):
    def test_a_block_with_no_dead_register_is_reported_not_rewritten(self):
        # every candidate temporary is read afterwards and HI/LO are in use, so nothing can be parked
        reads = ["daddu $v1, $v1, $%s" % n for n in leasm.SCRATCH_CANDIDATES if n != "v0"]
        with self.assertRaises(leasm.Unsupported):
            leasm.Rewriter(["or $k0, $k0, $zero", "mflo $a3", "ld $v0, 0($a0)"] + reads + ["jr $ra", "nop"], 0).run()

    def test_a_block_that_can_park_registers_in_hi_and_lo_is_rewritten(self):
        reads = ["daddu $v1, $v1, $%s" % n for n in leasm.SCRATCH_CANDIDATES if n != "v0"]
        out = leasm.Rewriter(["or $k0, $k0, $zero", "ld $v0, 0($a0)"] + reads + ["jr $ra", "nop"], 0).run()
        self.assertIn("mtlo $k0", out)
        self.assertIn("mflo $k0", out)

    def test_a_linking_branch_whose_slot_reads_the_link_register_is_refused(self):
        with self.assertRaises(leasm.Unsupported):
            rewrite(["jal 1f", "sd $ra, 8($a0)", "1:", "jr $ra", "nop"])

    def test_the_rust_block_is_rewritten_and_its_operands_kept(self):
        src = 'fn f() { naked_asm!(".set noreorder", "lw $v0, 0($a0)", "jr $ra", "nop", options(raw)) }'
        new, n, left = leasm.rewrite_source(src)
        self.assertEqual((n, left), (1, []))
        self.assertIn('"srl $k0, $v0, 24"', new)
        self.assertIn("options(raw)", new)

    def test_a_jump_into_the_middle_of_a_rewritten_routine_names_a_label_at_that_offset(self):
        target = (
            '#[unsafe(link_section = ".text.fn_00010")]\n'
            'fn t() { naked_asm!(".set noreorder", "nop", "lw $v0, 0($a0)", "nop", "jr $ra", "nop") }\n'
        )
        caller = 'fn c() { naked_asm!(".set noreorder", "j fn_00010 + 8", "nop") }\n'
        leasm.NEEDED.clear()
        leasm.PLACED.clear()
        leasm.collect_refs(caller)
        new, n, left = leasm.rewrite_source(target)
        self.assertEqual((n, left), (1, []))
        # offset 8 is the nop after the load, which the reversal pushed later
        self.assertLess(new.index('"or $v0, $v0, $k0"'), new.index("rb_fn_00010_at_8:"))
        self.assertLess(new.index("rb_fn_00010_at_8:"), new.index('"jr $ra"'))
        self.assertIn("j rb_fn_00010_at_8", leasm.replace_refs(caller))
        leasm.NEEDED.clear()
        leasm.PLACED.clear()
        self.assertIn("j fn_00010 + 8", leasm.replace_refs(caller))

    def test_a_block_with_no_memory_access_is_untouched(self):
        src = 'naked_asm!(".set noreorder", "jr $ra", "nop")'
        self.assertEqual(leasm.rewrite_source(src), (src, 0, []))

    def test_a_concat_template_is_read(self):
        src = 'naked_asm!(concat!("lw $v0, 0($a0)\\n", "jr $ra\\n", "nop\\n"))'
        new, n, left = leasm.rewrite_source(src)
        self.assertEqual(n, 1)
        self.assertIn('"srl $k0, $v0, 24"', new)

    def test_an_unknown_template_macro_with_a_memory_access_is_reported(self):
        src = 'naked_asm!(".set noreorder", other!("lw $v0, 0($a0)", "nop"))'
        new, n, left = leasm.rewrite_source(src)
        self.assertEqual(n, 0)
        self.assertEqual(len(left), 1)

    def test_lines_and_the_files_literal_macros_are_expanded(self):
        src = (
            'macro_rules! addr { ($r:literal, $lo:literal) => { concat!("ori ", $r, ", $zero, ", $lo, "\\n") }; }\n'
            'naked_asm!(".set noreorder", addr!("$a1", 0x20), lines!("sd $a1, 0($a0)", "jr $ra", "nop"))'
        )
        new, n, left = leasm.rewrite_source(src)
        self.assertEqual((n, left), (1, []))
        self.assertIn('"ori $a1, $zero, 0x20"', new)
        self.assertIn("$k0", new)

    def test_a_cfg_line_is_resolved_and_the_code_after_it_is_still_rewritten(self):
        src = ('naked_asm!(".set noreorder", "sd $a0, 0($a1)", #[cfg(free_link)] "dla $a0, sym", #[cfg(not(free_link))] "li $a0, 5", '
               '"ld $a2, 0($a1)", "jr $ra", "nop")')
        for cfg, kept, dropped in (({"free_link"}, "dla $a0, sym", "li $a0, 5"), (set(), "li $a0, 5", "dla $a0, sym")):
            leasm.CFG = cfg
            new, n, left = leasm.rewrite_source(src)
            self.assertEqual((n, left), (1, []))
            self.assertIn(kept, new)
            self.assertNotIn(dropped, new)
            self.assertNotIn("#[cfg", new)
            self.assertIn("$k0", new.split('"ld $a2, 0($a1)"')[1])     # the load after the line was reversed too
        leasm.CFG = set()

    def test_a_cfg_on_a_feature_and_an_unknown_predicate(self):
        src = 'naked_asm!(".set noreorder", #[cfg(feature = "os-type")] "lw $v0, 0($a0)", #[cfg(not(test))] "jr $ra", "nop")'
        leasm.CFG = {("feature", "os-type")}
        new, n, left = leasm.rewrite_source(src)
        self.assertEqual((n, left), (1, []))
        self.assertIn('"srl $k0, $v0, 24"', new)
        leasm.CFG = set()
        self.assertEqual(leasm.rewrite_source(src)[1], 0)
        new, n, left = leasm.rewrite_source('naked_asm!(".set noreorder", #[cfg(unix)] "lw $v0, 0($a0)", "nop")')
        self.assertEqual((n, len(left)), (0, 1))

    def test_a_template_after_the_operands_is_reported_not_copied(self):
        new, n, left = leasm.rewrite_source('naked_asm!(".set noreorder", "lw $v0, 0($a0)", options(raw), "sw $v0, 0($a0)")')
        self.assertEqual((n, len(left)), (0, 1))


if __name__ == "__main__":
    unittest.main()
