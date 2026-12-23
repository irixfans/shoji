"""Tests of recomp that need no SGI image: hand-assembled routines, the decoder, names and the manifest.
The checks against the test bench's images skip without SHOJI_BENCH and CHIPS_DIR."""
import json
import os
import tempfile
import unittest

import emit
import images
import jumps
import mips
import mipsasm
import names
import restructure
import sgifree

BASE = 0x81000000
HAVE_BENCH = bool(os.environ.get("SHOJI_BENCH") and os.environ.get("CHIPS_DIR"))


def lift(lines, size=None, sizes=None, name=None, abi="o32"):
    jumps.reset()
    restructure.ARITY.clear()
    restructure.INPUTS.clear()
    restructure.CLOBBERS.clear()
    restructure.WRITES.clear()
    restructure.STACKARGS.clear()
    w = mipsasm.assemble(lines, BASE)
    return restructure.restructure(mipsasm.fetcher(w, BASE), BASE, size or 4 * len(w), sizes, name, abi)


def body(text):
    """The function text of a lift, without the allow attribute and the register-file entry."""
    return text.split("\n\n")[0].split("\n", 1)[1]


class Decode(unittest.TestCase):
    def test_known_words(self):
        self.assertEqual(mips.Insn(0, 0x03E00008).name, "jr")
        self.assertEqual(mips.Insn(0, 0x27BDFFF8).imm, -8)
        self.assertEqual(mips.Insn(0, 0x46000000).kind, "fp")

    def test_little_endian_reading_is_a_different_instruction(self):
        swapped = int.from_bytes((0x03E00008).to_bytes(4, "big"), "little")
        self.assertNotEqual(mips.Insn(0, swapped).name, "jr")

    def test_jump_target_keeps_the_high_bits_of_a_64_bit_address(self):
        i = mips.Insn(0xC00000001FC011F8, 0x0FF16B14)
        self.assertEqual(i.target(), 0xC00000001FC5AC50)


class Restructure(unittest.TestCase):
    def test_leaf_becomes_one_expression(self):
        text, st = lift(["srl t0, a0, 4", "sll t1, t0, 3", "addu t1, t1, t0", "addu t1, t1, t0", "andi t2, a0, 15", "addu v0, t1, t2",
                         "andi v0, v0, 0xffff", "jr ra", "nop"], name="bcd")
        self.assertIn("pub unsafe fn bcd(g: &mut Regs, a0: u32) -> u32", text)
        self.assertIn("return (a0 >> 4).wrapping_mul(0xa).wrapping_add(a0 & 0xf) & 0xffff;", text)
        self.assertEqual(st["stmts_after_fold_dce"], 0)

    def test_frame_traffic_is_gone(self):
        text, _ = lift(["addiu sp, sp, -24", "sw ra, 20(sp)", "sw s0, 16(sp)", "move_a0:", "addu s0, a0, a1", "jal 0x81000100", "nop",
                        "addu v0, v0, s0", "lw s0, 16(sp)", "lw ra, 20(sp)", "jr ra", "addiu sp, sp, 24"])
        for junk in ("slot_", "ra =", "sp"):
            self.assertNotIn(junk, text)
        self.assertIn("callg(g, 0x81000100", text)

    def test_loop_is_structured(self):
        text, _ = lift(["move_v0:", "addu v0, zero, zero", "top:", "beq a1, zero, done", "nop", "addu v0, v0, a0", "b top", "addiu a1, a1, -1",
                        "done:", "jr ra", "nop"])
        self.assertIn("while", text)

    def test_unsupported_is_declined_not_guessed(self):
        with self.assertRaises(restructure.Unsup):
            restructure.build_cfg(lambda a: 0x46000000, 0x1000, 8)  # a floating-point word


class MulDiv(unittest.TestCase):
    def test_low_word_of_a_product_is_a_wrapping_multiply(self):
        text, _ = lift(["mult a0, a1", "mflo v0", "jr ra", "nop"])
        self.assertIn("return a0.wrapping_mul(a1);", text)

    def test_high_word_of_an_unsigned_product(self):
        text, _ = lift(["multu a0, a1", "mfhi v0", "jr ra", "nop"])
        self.assertIn("return mulhu(a0, a1);", text)

    def test_signed_and_unsigned_quotient_and_remainder(self):
        text, _ = lift(["div a0, a1", "mflo v0", "mfhi t0", "sw t0, 0(a2)", "jr ra", "nop"])
        self.assertIn("return divs(a0, a1);", text)
        self.assertIn("st32(a2, rems(a0, a1));", text)
        text, _ = lift(["divu a0, a1", "mfhi v0", "jr ra", "nop"])
        self.assertIn("return remu(a0, a1);", text)

    def test_hi_and_lo_set_by_a_move_are_read_back(self):
        text, _ = lift(["mtlo a0", "mflo v0", "jr ra", "nop"])
        self.assertIn("return a0;", text)

    def test_a_read_of_lo_nobody_wrote_is_declined(self):
        with self.assertRaises(restructure.Unsup):
            lift(["mflo v0", "jr ra", "nop"])

    def test_a_call_leaves_lo_undefined(self):
        with self.assertRaises(restructure.Unsup):
            lift(["mult a0, a1", "jal 0x81000100", "nop", "mflo v0", "jr ra", "nop"])


class Arity(unittest.TestCase):
    def test_an_argument_read_only_in_a_calls_delay_slot_counts(self):
        jumps.reset()
        w = mipsasm.assemble(["addiu sp, sp, -24", "jal 0x81000100", "sw a3, 16(sp)", "jr ra", "addiu sp, sp, 24"], BASE)
        self.assertEqual(restructure.raw_arity(mipsasm.fetcher(w, BASE), BASE, 4 * len(w)), 4)


class Privileged(unittest.TestCase):
    def test_coprocessor_zero_reads_and_writes_are_small_calls(self):
        text, _ = lift(["mfc0 v0, 12", "ori v0, v0, 1", "mtc0 v0, 12, 0", "mfc0 v0, 15, 1", "jr ra", "nop"])
        self.assertIn("cp0_write::<12, 0>(cp0_read::<12, 0>() | 1);", text)
        self.assertIn("return cp0_read::<15, 1>();", text)

    def test_a_read_nobody_uses_is_still_made(self):
        text, _ = lift(["mfc0 t0, 9", "jr ra", "nop"])
        self.assertIn("cp0_read::<9, 0>();", text)

    def test_cache_and_sync_and_tlb_keep_their_order(self):
        text, _ = lift(["cache 0x14, 8(a0)", "sync", "tlbwi", "tlbp", "jr ra", "nop"])
        order = [text.index(x) for x in ("cache::<20>(a0.wrapping_add(8));", "sync();", "tlbwi();", "tlbp();")]
        self.assertEqual(order, sorted(order))

    def test_privileged_instruction_in_a_delay_slot(self):
        text, _ = lift(["jr ra", "mtc0 a0, 12"])
        self.assertIn("cp0_write::<12, 0>(a0);", text)

    def test_trap_and_syscall(self):
        text, _ = lift(["break 7", "syscall", "jr ra", "nop"])
        self.assertIn("brk::<0, 7>();", text)
        self.assertIn("syscall();", text)

    def test_exception_return_ends_the_routine(self):
        text, _ = lift(["mfc0 k0, 14", "mtc0 a0, 12", "eret", "nop"])
        self.assertIn("eret();", text)
        self.assertNotIn("return", text)


class Wide(unittest.TestCase):
    def test_an_xkphys_address_is_declined_in_a_32_bit_build_not_cut_to_32_bits(self):
        code = ["lui a1, 0x9000", "dsll a1, a1, 16", "dsll a1, a1, 16", "or a0, a1, a0", "lw v0, 0(a0)", "jr ra", "nop"]
        with self.assertRaisesRegex(restructure.Unsup, "64-bit address"):
            lift(code)
        self.assertIn("ld32(", lift(code, abi="n64")[0])

    """64-bit values and the MIPS III/IV instructions: the n64 convention (eight argument registers, 64-bit pointers and results)."""

    def n64(self, *lines):
        return lift(list(lines), abi="n64")[0]

    def test_pointer_arithmetic_is_64_bit(self):
        self.assertIn("fn f(g: &mut Regs, a0: u64) -> u64", self.n64("daddiu v0, a0, 8", "jr ra", "nop").replace("r_81000000", "f"))
        self.assertIn("return a0.wrapping_add(8);", self.n64("daddiu v0, a0, 8", "jr ra", "nop"))

    def test_doubleword_load_and_store(self):
        t = self.n64("ld v0, 8(a0)", "sd v0, 16(a1)", "jr ra", "nop")
        self.assertIn("v0 = ld64(a0.wrapping_add(8));", t)
        self.assertIn("st64(a1.wrapping_add(0x10), v0);", t)

    def test_a_pair_of_shifts_by_32_is_a_zero_extension(self):
        self.assertIn("return ((a0 as u32) as u64);", self.n64("dsll32 t0, a0, 0", "dsrl32 v0, t0, 0", "jr ra", "nop"))

    def test_shift_left_and_arithmetic_right_by_32_is_a_sign_extension(self):
        self.assertIn("return sx32((a0 as u32));", self.n64("dsll32 t0, a0, 0", "dsra32 v0, t0, 0", "jr ra", "nop"))

    def test_eight_argument_registers(self):
        t = self.n64("daddu v0, a4, a5", "jr ra", "nop")
        self.assertIn("a3: u64, a4: u64, a5: u64) -> u64", t)
        self.assertIn("return a4.wrapping_add(a5);", t)

    def test_a_32_bit_op_on_a_64_bit_local_takes_its_low_word(self):
        self.assertIn("return sx32((a0 as u32));", self.n64("sll v0, a0, 0", "jr ra", "nop"))

    def test_compare_is_as_wide_as_its_operands(self):
        self.assertIn("(a0 as i64) < (a1 as i64)", self.n64("slt v0, a0, a1", "jr ra", "nop"))
        self.assertIn("a0 < a1", self.n64("sltu v0, a0, a1", "jr ra", "nop"))

    def test_doubleword_multiply_and_divide(self):
        self.assertIn("return dmulhu(a0, a1);", self.n64("dmultu a0, a1", "mfhi v0", "jr ra", "nop"))
        self.assertIn("return ddivs(a0, a1);", self.n64("ddiv a0, a1", "mflo v0", "jr ra", "nop"))

    def test_a_select_between_two_literals_has_a_type(self):
        self.assertIn("if a0 == 0 { 9u32 } else { 7u32 }", lift(["ori v0, zero, 7", "ori t0, zero, 9", "movz v0, t0, a0", "jr ra", "nop"])[0])

    def test_conditional_move(self):
        self.assertIn("return if a1 == 0 { a0 } else { 5 };", self.n64("ori v0, zero, 5", "movz v0, a0, a1", "jr ra", "nop"))

    def test_doubleword_frame_slots_vanish_like_word_slots(self):
        t = self.n64("daddiu sp, sp, -16", "sd ra, 8(sp)", "jal 0x81000100", "nop", "ld ra, 8(sp)", "jr ra", "daddiu sp, sp, 16")
        self.assertNotIn("slot", t)
        self.assertNotIn("ra", t.replace("ra\n", ""))

    def test_zero_extending_word_load(self):
        self.assertIn("return (ld32(a0) as u64);", self.n64("lwu v0, 0(a0)", "jr ra", "nop"))

    def test_doubleword_in_an_o32_routine_keeps_32_bit_pointers(self):
        t = lift(["ld v0, 0(a0)", "jr ra", "nop"])[0]
        self.assertIn("(a0: u32) -> u32", t.replace("g: &mut Regs, ", ""))
        self.assertIn("return (ld64(a0) as u32);", t)

    def test_doubleword_coprocessor_register(self):
        self.assertIn("return dcp0_read::<12, 0>();", self.n64("dmfc0 v0, 12", "jr ra", "nop"))

    def test_a_constant_built_by_shifts_is_one_64_bit_constant(self):
        self.assertIn("return ld64(0xffff900000000001);", self.n64("lui t0, 0x9000", "dsll t0, t0, 16", "ori t0, t0, 1", "ld v0, 0(t0)", "jr ra", "nop"))

    def test_trapping_adds_trap_on_overflow(self):
        self.assertIn("return add_ov(a0, a1);", lift(["add v0, a0, a1", "jr ra", "nop"])[0])
        self.assertIn("return add_ov(a0, 0xfffffffb);", lift(["addi v0, a0, -5", "jr ra", "nop"])[0])
        self.assertIn("return dsub_ov(a0, a1);", self.n64("dsub v0, a0, a1", "jr ra", "nop"))

    def test_a_trapping_add_with_the_zero_register_is_a_plain_move(self):
        self.assertIn("return a0;", lift(["add v0, a0, zero", "jr ra", "nop"])[0])
        self.assertIn("return a0;", self.n64("dadd v0, zero, a0", "jr ra", "nop"))
        self.assertIn("sub_ov(0, a0)", lift(["sub v0, zero, a0", "jr ra", "nop"])[0])


class ReturnsInput(unittest.TestCase):
    def test_a_result_computed_from_v0_as_it_comes_in_is_returned(self):
        text = lift(["sll v0, v0, 2", "jr ra", "nop"])[0]
        self.assertIn("-> u32", text)
        self.assertIn("let mut v0: u32 = g.r[2] as u32;", text)

    def test_a_routine_that_only_returns_what_it_was_given_returns_nothing(self):
        text = lift(["jr ra", "nop"])[0]
        self.assertNotIn("-> u32", text)


class SignedCompare(unittest.TestCase):
    def test_a_constant_on_the_left_with_its_top_bit_set_is_moved_to_the_right(self):
        for abi, want in (("n64", "(a0 as i64) > -2145841076"), ("o32", "(a0 as i32) > -32768")):
            const = ["lui t0, 0x8019", "ori t0, t0, 0x104c"] if abi == "n64" else ["lui t0, 0xffff", "ori t0, t0, 0x8000"]
            text = lift(const + ["slt v0, t0, a0", "jr ra", "nop"], abi=abi)[0]
            self.assertIn(want, text)


class Unaligned(unittest.TestCase):
    def test_a_pair_at_both_ends_of_a_word_loads_all_of_it(self):
        t = lift(["lwl v0, 0(a0)", "lwr v0, 3(a0)", "jr ra", "nop"])[0]
        self.assertIn("return lwr(a0.wrapping_add(3), lwl(a0, 0));", t)

    def test_the_pair_in_the_other_order_is_the_same_load(self):
        t = lift(["lwr v0, 3(a0)", "lwl v0, 0(a0)", "jr ra", "nop"])[0]
        self.assertIn("return lwl(a0, lwr(a0.wrapping_add(3), 0));", t)

    def test_a_single_half_keeps_the_old_register(self):
        t = lift(["lwl a1, 1(a0)", "or v0, a1, zero", "jr ra", "nop"])[0]
        self.assertIn("lwl(a0.wrapping_add(1), a1)", t)

    def test_stores(self):
        t = lift(["swl a1, 0(a0)", "swr a1, 3(a0)", "jr ra", "nop"])[0]
        self.assertIn("swl(a0, a1);", t)
        self.assertIn("swr(a0.wrapping_add(3), a1);", t)

    def test_doubleword_pair(self):
        t = lift(["ldl v0, 0(a0)", "ldr v0, 7(a0)", "jr ra", "nop"], abi="n64")[0]
        self.assertIn("return ldr(a0.wrapping_add(7), ldl(a0, 0));", t)
        t = lift(["sdl a1, 0(a0)", "sdr a1, 7(a0)", "jr ra", "nop"], abi="n64")[0]
        self.assertIn("sdr(a0.wrapping_add(7), a1);", t)


class GlobalPointer(unittest.TestCase):
    def test_gp_is_an_input_read_from_the_register_file(self):
        t = lift(["ld v0, 8(gp)", "jr ra", "nop"], abi="n64")[0]
        self.assertIn("let mut gp: u64 = g.r[28] as u64;", t)
        self.assertIn("return ld64(gp.wrapping_add(8));", t)

    def test_another_register_read_first_is_an_input_too(self):
        t = lift(["or v0, s0, zero", "jr ra", "nop"])[0]
        self.assertIn("let mut s0: u32 = g.r[16] as u32;", t)
        self.assertIn("return s0;", t)

    def test_hi_and_lo_read_first_are_still_declined(self):
        with self.assertRaises(restructure.Unsup):
            lift(["mfhi v0", "jr ra", "nop"])


class Handoff(unittest.TestCase):
    """A register a callee reads that is not an argument: the caller leaves it in the register file."""
    CALLEE = ["or v0, s0, zero", "jr ra", "nop"]

    def caller(self, lines, callee=None):
        code = ["addiu sp, sp, -24", "sw ra, 20(sp)"] + lines + ["jal 0x81000100", "nop", "lw ra, 20(sp)", "jr ra", "addiu sp, sp, 24"]
        n = len(code)
        return lift(code + ["nop"] * (64 - n) + (callee or self.CALLEE), size=4 * n, sizes={BASE: 4 * n, BASE + 0x100: 12})[0]

    def test_a_register_the_caller_set_is_stored_before_the_call(self):
        self.assertIn("rfset::<16>(g, a0.wrapping_add(1));", self.caller(["sw s0, 16(sp)", "addiu s0, a0, 1"]))

    def test_a_register_the_caller_never_set_is_left_as_it_is(self):
        self.assertNotIn("rfset", self.caller([]))

    def test_the_return_address_is_the_one_the_call_leaves(self):
        text = self.caller([], ["sw ra, 0(a0)", "jr ra", "nop"])
        self.assertIn("rfset::<31>(g, 0x%x);" % (BASE + 16), text)


class Recursion(unittest.TestCase):
    CODE = ["addiu sp, sp, -24", "sw ra, 20(sp)", "beq a0, zero, done", "nop", "jal 0x81000000", "addiu a0, a0, -1", "done:", "lw ra, 20(sp)",
            "jr ra", "addiu sp, sp, 24"]

    def test_a_call_to_itself_is_a_direct_call_of_the_lifted_routine(self):
        n = 4 * (len(self.CODE) - 1)      # the label takes no word
        text = lift(self.CODE, size=n, sizes={BASE: n}, name="rec")[0]
        self.assertIn("callh(g, h_81000000", text)
        self.assertNotIn("callg(g, 0x81000000", text)


class SgiFree(unittest.TestCase):
    """The build check: no SGI instruction word is copied into the output as code."""
    PROG = ["lui t0, 0x8000", "ori t0, t0, 0x1234", "jr ra", "addu v0, t0, a0", "sw a1, 0(a0)"]

    def setUp(self):
        data = b"".join(w.to_bytes(4, "big") for w in mipsasm.assemble(self.PROG, BASE))
        self.img = images.Image("t", data, ((BASE, BASE + len(data), 0),), "o32", "", "")
        self.w = [self.img.word(BASE + 4 * k) for k in range(len(self.PROG))]

    def found(self, text):
        return sgifree.check_text(self.img, text, "x.rs")

    def test_a_data_directive_in_asm_is_found(self):
        self.assertTrue(self.found('asm!(".word %#x");' % self.w[0]))

    def test_an_image_word_handed_to_the_stop_is_found(self):
        self.assertTrue(self.found("unsupported(%#x); // lui" % self.w[0]))

    def test_a_run_of_image_words_as_literals_is_found(self):
        self.assertTrue(self.found("static CODE: [u32; 3] = [%#x, %#x, %#x];" % tuple(self.w[:3])))

    def test_a_lifted_routine_and_an_address_for_the_stop_are_not(self):
        text = lift(self.PROG[:4], name="r")[0]
        self.assertEqual(self.found(text + "\nunsupported(0x81000004); // x\nasm!(\"mfc0 {0}, $12, 0\");"), [])

    def test_calls_the_build_does_not_lift_are_listed(self):
        res = {"routines": [{"address": 0x81000000, "text": "callg(g, 0x81000100, &[]); callh(g, h_81000000, &[]); callg(g, 0x81000000, &[]);"}]}
        self.assertEqual(sgifree.external_calls(res), [0x81000100])


class Boundaries(unittest.TestCase):
    """Control flow that crosses the routine map's boundaries."""

    def setUp(self):
        restructure.CALLED.clear()

    def test_an_unconditional_branch_at_the_end_does_not_fall_through(self):
        lines = ["top:", "addiu a0, a0, -1", "bne a0, zero, again", "nop", "jr ra", "or v0, a0, zero", "again:", "beq zero, zero, top", "nop"]
        self.assertIn("loop", lift(lines)[0])

    def test_a_delay_slot_in_the_next_routine_belongs_to_this_one(self):
        t = lift(["or v0, a0, zero", "jr ra", "addiu v0, v0, 1"], size=8)[0]
        self.assertIn("return a0.wrapping_add(1);", t)

    def test_a_shared_tail_is_part_of_the_routine(self):
        lines = ["beq a0, zero, tail", "nop", "or v0, a1, zero", "jr ra", "nop", "tail:", "addiu v0, a2, 1", "jr ra", "nop"]
        t = lift(lines, size=20)[0]
        self.assertIn("a2.wrapping_add(1)", t)

    def test_a_branch_to_a_called_routine_is_a_tail_call(self):
        lines = ["beq a0, zero, other", "nop", "jr ra", "or v0, a1, zero", "other:", "jr ra", "or v0, a2, zero"]
        restructure.CALLED.add(BASE + 16)
        t = lift(lines, size=16, sizes={BASE: 16, BASE + 16: 8})[0]
        self.assertIn("callg(g, 0x81000010", t)


class IndirectCalls(unittest.TestCase):
    def test_jalr_is_a_call_through_the_register(self):
        t = lift(["or t9, a0, zero", "jalr ra, t9", "or a0, a1, zero", "jr ra", "nop"])[0]
        self.assertIn("return callg(g, a0, &[a1, a1]);", t)

    def test_the_target_is_read_before_the_delay_slot_runs(self):
        t = lift(["lw t9, 0(a0)", "jalr ra, t9", "lw t9, 4(a0)", "jr ra", "nop"])[0]
        self.assertIn("jt1 = ld32(a0);", t)
        self.assertIn("callg(g, jt1, &[a0])", t)

    def test_another_link_register_is_declined(self):
        with self.assertRaises(restructure.Unsup):
            lift(["jalr t0, t9", "nop", "jr ra", "nop"])

    def test_an_argument_register_set_on_one_path_only_reaches_a_callee_of_unknown_arity(self):
        code = ["addiu sp, sp, -24", "sw ra, 20(sp)", "beq a0, zero, skip", "nop", "addiu a3, zero, 2", "skip:", "jalr a1", "or a0, a2, zero",
                "lw ra, 20(sp)", "jr ra", "addiu sp, sp, 24"]
        self.assertIn("callg(g, a1, &[a2, a1, a2, a3])", lift(code)[0])


class FloatingPointRegisters(unittest.TestCase):
    CODE = ["dmtc1 a0, f4", "ldc1 f6, 8(a1)", "dmfc1 v0, f4", "sdc1 f6, 0(a2)", "mtc1 a0, f8", "mfc1 v1, f8", "jr ra", "daddu v0, v0, v1"]

    def test_moves_and_doubleword_copies_through_the_registers_are_ordered_calls(self):
        text = lift(self.CODE, abi="n64")[0]
        for call in ("fpr_set(4, a0)", "fpr_set(6, ld64(a1.wrapping_add(8)))", "fpr_get(4)", "fpr_set_lo(8, a0)", "fpr_lo(8)"):
            self.assertIn(call, text)

    def test_an_o32_image_still_declines_them(self):
        with self.assertRaises(restructure.Unsup):
            lift(["dmtc1 a0, f4", "jr ra", "nop"], abi="o32")


class BranchAndLink(unittest.TestCase):
    CODE = ["addiu sp, sp, -24", "sw ra, 20(sp)", "bal 0x81000100", "addiu a0, a0, 1", "lw ra, 20(sp)", "jr ra", "addiu sp, sp, 24"]

    def lift(self, callee):
        n = len(self.CODE)
        return lift(self.CODE + ["nop"] * (64 - n) + callee, size=4 * n, sizes={BASE: 4 * n, BASE + 0x100: 4 * len(callee)})[0]

    def test_a_bal_to_a_routine_is_a_call(self):
        text = self.lift(["addu v0, a0, a0", "jr ra", "nop"])
        self.assertIn("callg(g, 0x81000100, &[a0.wrapping_add(1)])", text)

    ACCESSOR = ["sll t0, a0, 3", "addu k1, ra, zero", "bal next", "nop", "next:", "addu k0, ra, zero", "addu ra, k1, zero",
                "addu k0, k0, t0", "addiu k0, k0, 24", "jr k0", "nop", "jr ra", "mfc0 v0, 0", "jr ra", "mfc0 v0, 1", "jr ra", "mfc0 v0, 2"]

    def test_a_bal_that_only_reads_the_program_counter_is_a_register_numbered_switch(self):
        t = lift(self.ACCESSOR, size=44)[0]
        for want in ("cp0_read::<0, 0>()", "cp0_read::<1, 0>()", "cp0_read::<2, 0>()"):
            self.assertIn(want, t)

    def test_a_bal_whose_link_is_not_put_back_is_still_declined(self):
        with self.assertRaisesRegex(restructure.Unsup, "branch and link"):
            lift([x for x in self.ACCESSOR if x != "addu ra, k1, zero"], size=40)

    def test_a_bal_into_the_middle_of_a_routine_is_still_declined(self):
        with self.assertRaisesRegex(restructure.Unsup, "branch and link"):
            lift(["bal next", "nop", "next:", "jr ra", "nop"])


class ExplicitStackPointer(unittest.TestCase):
    """A routine that writes sp outside a prologue and an epilogue (a stack switch, two adjustments): sp is then a value like the rest."""

    def test_a_stack_switch_sets_sp_from_a_register(self):
        text = lift(["or sp, a0, zero", "lw v0, 0(sp)", "jr ra", "nop"])[0]
        self.assertIn("v0 = ld32(a0);", text)
        self.assertIn("sp_set(g, a0);", text)

    def test_a_write_of_sp_computed_from_sp_does_not_borrow_the_register_file_twice(self):
        text = lift(["lui t0, 0x1fff", "ori t0, t0, 0xffff", "and sp, sp, t0", "or sp, sp, a0", "jr ra", "nop"])[0]
        self.assertIn("{ let t = (sp_get(g, 0) & 0x1fffffff) | a0; sp_set(g, t) }", text)

    def test_a_second_adjustment_of_sp_is_an_ordinary_add(self):
        text = lift(["beq a0, zero, out", "nop", "addiu sp, sp, -8", "addiu sp, sp, -4", "sw a0, 0(sp)", "lw v0, 0(sp)", "addiu sp, sp, 12",
                     "out:", "jr ra", "nop"])[0]
        self.assertIn("sp = sp.wrapping_sub(12);", text)
        self.assertIn("sp = sp.wrapping_add(0xc);", text)

    def test_a_return_address_read_from_a_frame_it_did_not_set_up_is_declined(self):
        with self.assertRaises(restructure.Unsup) as e:
            lift(["addiu sp, sp, -16", "sw ra, 12(sp)", "addiu sp, sp, -4", "lw ra, 16(sp)", "jr ra", "addiu sp, sp, 20"])
        self.assertIn("return address", str(e.exception))


    def test_a_return_address_reloaded_from_the_slot_it_was_saved_in_after_a_stack_switch_is_a_return(self):
        text = lift(["addiu sp, sp, -24", "sw ra, 20(sp)", "addu v1, sp, zero", "addiu v1, v1, -16", "addu sp, v1, zero", "addiu sp, sp, 16",
                     "lw v0, 0(sp)", "addu sp, v1, zero", "addiu sp, sp, 16", "lw ra, 20(sp)", "jr ra", "addiu sp, sp, 24"])[0]
        self.assertIn("return", text)


class LoadLinked(unittest.TestCase):
    def test_a_load_linked_and_store_conditional_pair_is_lifted(self):
        text = lift(["again:", "ll t0, 0(a0)", "addiu t1, t0, 1", "sc t1, 0(a0)", "beq t1, zero, again", "nop", "jr ra", "addu v0, t0, zero"])[0]
        self.assertIn("ll32(a0)", text)
        self.assertIn("sc32(a0,", text)


class Irreducible(unittest.TestCase):
    def test_a_loop_entered_at_two_places_runs_as_a_loop_over_a_block_number(self):
        text = lift(["beq a0, zero, B", "nop", "A:", "addiu v0, v0, 1", "B:", "addiu v0, v0, 2", "bne v0, a1, A", "nop", "jr ra", "nop"])[0]
        self.assertIn("loop {", text)
        self.assertIn("pc = ", text)


class FloatingPoint(unittest.TestCase):
    """Arithmetic, compares, conversions and the control register: ordered calls on the runtime's global register file."""

    def test_single_arithmetic_and_a_compare_feed_a_branch_on_the_flag(self):
        t = lift(["lwc1 f4, 0(a0)", "lwc1 f6, 4(a0)", "add.s f8, f4, f6", "c.lt.s f4, f6", "bc1f out", "nop", "swc1 f8, 0(a1)", "out:", "jr ra", "nop"])[0]
        for want in ("fp_arith::<16, 0, false>(8, 4, 6);", "fp_cmp::<16, 12, false>(4, 6);", "if fcc() != 0 {", "st32(a1, fpr_lo32(8));"):
            self.assertIn(want, t)

    def test_a_double_is_an_even_odd_pair_in_o32_and_one_register_in_n64(self):
        o32 = lift(["ldc1 f4, 0(a0)", "mul.d f6, f4, f4", "sdc1 f6, 8(a0)", "jr ra", "nop"])[0]
        self.assertIn("fpr_set_pair(4, ld64(a0));", o32)
        self.assertIn("fp_arith::<17, 2, false>(6, 4, 4);", o32)
        self.assertIn("st64(a0.wrapping_add(8), fpr_pair(6));", o32)
        n64 = lift(["ldc1 f4, 0(a0)", "mul.d f6, f4, f4", "sdc1 f6, 8(a0)", "jr ra", "nop"], abi="n64")[0]
        self.assertIn("fpr_set(4, ld64(a0));", n64)
        self.assertIn("fp_arith::<17, 2, true>(6, 4, 4);", n64)

    def test_conversions_name_the_formats_and_the_rounding(self):
        t = lift(["cvt.d.w f2, f0", "trunc.w.d f4, f2", "cvt.w.d f6, f2", "jr ra", "nop"])[0]
        for want in ("fp_to_float::<20, 17, false>(2, 0);", "fp_to_int::<17, 20, 1, false>(4, 2);", "fp_to_int::<17, 20, 4, false>(6, 2);"):
            self.assertIn(want, t)

    def test_the_control_register_is_read_and_written_through_the_runtime(self):
        t = lift(["cfc1 v0, $31", "ctc1 a0, $31", "jr ra", "nop"])[0]
        self.assertIn("cfc1()", t)
        self.assertIn("ctc1(a0);", t)

    def test_the_condition_flag_a_delay_slot_compare_sets_is_not_the_one_the_branch_sees(self):
        t = lift(["c.eq.s f0, f2", "bc1t out", "c.lt.s f0, f2", "addiu v0, zero, 1", "out:", "jr ra", "nop"])[0]
        self.assertRegex(t, r"c\d+ = \(fcc\(\) != 0\) as u32;")

    def test_a_routine_that_tests_the_status_flags_is_declined(self):
        with self.assertRaisesRegex(restructure.Unsup, "status flags"):
            lift(["cfc1 t0, $31", "nop", "andi t0, t0, 4", "jr ra", "or v0, t0, zero"])
        lift(["cfc1 t0, $31", "nop", "andi t0, t0, 3", "jr ra", "or v0, t0, zero"])      # the rounding mode alone is fine

    def test_sqrt_and_the_implementation_register_are_declined(self):
        for line in ("sqrt.s f2, f0", "cfc1 v0, $0"):
            with self.assertRaises(restructure.Unsup):
                lift([line, "jr ra", "nop"])


class LoadOnce(unittest.TestCase):
    def test_a_load_used_twice_in_one_statement_is_read_once(self):
        text = lift(["lw t0, 0(a0)", "addu t1, t0, a1", "sw t1, 0(t0)", "jr ra", "addu v0, zero, zero"])[0]
        self.assertEqual(text.count("ld32(a0)"), 1)


class ReturnCopy(unittest.TestCase):
    def test_a_jump_through_a_copy_of_ra_after_calls_is_a_return(self):
        code = ["addu s1, a0, zero", "addu k1, ra, zero", "lui a0, 0x9fc0", "jal 0x81000100", "addiu a0, a0, 8", "jal 0x81000100", "addu a0, s1, zero",
                "jr k1", "nop"]
        text = lift(code + ["nop"] * (64 - len(code)) + ["jr ra", "nop"], size=4 * len(code), sizes={BASE: 4 * len(code), BASE + 0x100: 8})[0]
        self.assertNotIn("callg(g, ra", text)
        self.assertIn("rfset::<17>(g, a0)", text)


    def test_a_return_through_another_alias_of_ra_is_a_return(self):
        code = ["addu t4, ra, zero", "lui at, 0x1fff", "ori at, at, 0xffff", "and t4, t4, at", "lui at, 0x8000", "or t4, t4, at", "jr t4", "nop"]
        text = lift(code)[0]
        self.assertNotIn("callg(g,", text)

    def test_a_callee_that_hops_to_its_own_code_through_a_register_keeps_the_copy(self):
        code = ["addu t4, ra, zero", "jal 0x81000100", "nop", "jr t4", "addu v0, a0, zero"]
        callee = ["lui t5, 0x8100", "ori t5, t5, 0x110", "jr t5", "nop"] + ["nop"] * 4 + ["jr ra", "nop"]
        text = lift(code + ["nop"] * (64 - len(code)) + callee, size=4 * len(code), sizes={BASE: 4 * len(code), BASE + 0x100: 4 * len(callee)})[0]
        self.assertNotIn("callg(g, ra", text)

    def test_a_message_after_the_callees_return_does_not_make_it_write_everything(self):
        code = ["addu k1, ra, zero", "jal 0x81000100", "nop", "jr k1", "addu v0, a0, zero"]
        callee = ["addu t8, ra, zero", "jr t8", "nop", ".word 0x0300f809"]       # the word after the return is text that decodes as a jalr
        text = lift(code + ["nop"] * (64 - len(code)) + callee, size=4 * len(code), sizes={BASE: 4 * len(code), BASE + 0x100: 4 * len(callee)})[0]
        self.assertNotIn("callg(g, ra", text)


class WriteBack(unittest.TestCase):
    def test_a_register_changed_and_not_saved_is_left_in_the_register_file(self):
        text = lift(["addu s0, a0, a0", "addiu v1, zero, 5", "jr ra", "addiu v0, a0, 1"])[0]
        self.assertIn("rfset::<16>(g, a0.wrapping_add(a0))", text)
        self.assertIn("rfset::<3>(g, 5)", text)

    def test_v1_spilled_to_the_frame_is_still_written_back(self):
        text = lift(["addiu sp, sp, -8", "addiu v1, a0, 3", "sw v1, 4(sp)", "addu v0, v1, a0", "jr ra", "addiu sp, sp, 8"])[0]
        self.assertIn("rfset::<3>(g, v1)", text)

    def test_a_saved_and_restored_register_is_not_written_back(self):
        text = lift(["addiu sp, sp, -8", "sw s0, 4(sp)", "addu s0, a0, a0", "addu v0, s0, a0", "lw s0, 4(sp)", "jr ra", "addiu sp, sp, 8"])[0]
        self.assertNotIn("rfset::<16>", text)

    def test_a_register_set_on_one_path_only_keeps_its_value_from_the_register_file_on_the_other(self):
        text = lift(["beq a0, zero, out", "nop", "addiu s1, zero, 7", "out:", "jr ra", "addu v0, a0, zero"])[0]
        self.assertIn("let mut s1: u32 = g.r[17] as u32;", text)
        self.assertIn("rfset::<17>(g, s1)", text)


class FrameInMemory(unittest.TestCase):
    CALLER = ["addiu sp, sp, -32", "sw ra, 28(sp)", "sw a0, 16(sp)", "jal 0x81000100", "addiu a1, sp, 16", "lw v0, 16(sp)",
              "lw ra, 28(sp)", "jr ra", "addiu sp, sp, 32"]
    CALLEE = ["sw a0, 0(a1)", "jr ra", "nop"]

    def test_an_address_taken_frame_is_guest_memory_that_callees_see_below_it(self):
        text = lift(self.CALLER + ["nop"] * (64 - len(self.CALLER)) + self.CALLEE, size=36, sizes={BASE: 36, BASE + 0x100: 12})[0]
        self.assertIn("sp = sp_get(g, 0x20);", text)
        self.assertIn("callg(g, 0x81000100, &[a0, sp.wrapping_add(0x10)])", text)
        self.assertIn("sp_set(g, sp);", text)
        self.assertIn("sp_set(g, sp.wrapping_add(0x20));", text)
        self.assertIn("ld32(sp.wrapping_add(0x10))", text)

    def test_a_fifth_argument_is_stored_where_the_callee_reads_it(self):
        caller = ["addiu sp, sp, -32", "sw ra, 28(sp)", "addiu t0, zero, 9", "sw t0, 16(sp)", "jal 0x81000100", "nop", "lw ra, 28(sp)", "jr ra",
                  "addiu sp, sp, 32"]
        callee = ["lw v0, 16(sp)", "jr ra", "nop"]
        text = lift(caller + ["nop"] * (64 - len(caller)) + callee, size=36, sizes={BASE: 36, BASE + 0x100: 12})[0]
        self.assertIn("st32(sp.wrapping_add(0x10), 9);", text)

    def test_a_fifth_argument_read_into_a_saved_register_is_a_memory_load(self):
        text = lift(["addiu sp, sp, -16", "sw s0, 8(sp)", "lw s0, 24(sp)", "addu v0, s0, a0", "lw s0, 8(sp)", "jr ra", "addiu sp, sp, 16"])[0]
        self.assertIn("ld32(sp.wrapping_add(0x18))", text)

    def test_a_saved_register_slot_that_also_holds_data_is_memory(self):
        caller = ["addiu sp, sp, -32", "sw ra, 28(sp)", "sw a0, 16(sp)", "jal 0x81000100", "addiu a1, sp, 16", "lw s0, 16(sp)",
                  "or v0, s0, zero", "lw ra, 28(sp)", "jr ra", "addiu sp, sp, 32"]
        text = lift(caller + ["nop"] * (64 - len(caller)) + self.CALLEE, size=40, sizes={BASE: 40, BASE + 0x100: 12})[0]
        self.assertIn("ld32(sp.wrapping_add(0x10))", text)

    def test_a_saved_register_slot_loaded_into_another_register_is_memory(self):
        caller = ["addiu sp, sp, -32", "sw ra, 28(sp)", "sw s1, 20(sp)", "jal 0x81000100", "addiu a1, sp, 16", "lw a1, 20(sp)",
                  "jal 0x81000100", "nop", "lw ra, 28(sp)", "jr ra", "addiu sp, sp, 32"]
        text = lift(caller + ["nop"] * (64 - len(caller)) + self.CALLEE, size=44, sizes={BASE: 44, BASE + 0x100: 12})[0]
        self.assertIn("st32(sp.wrapping_add(0x14), s1);", text)

    def test_a_saved_register_is_saved_in_memory_where_a_callee_can_overwrite_it(self):
        caller = ["addiu sp, sp, -32", "sw ra, 28(sp)", "sw s0, 24(sp)", "addu s0, a0, a0", "jal 0x81000100", "addiu a1, sp, 16",
                  "addu v0, s0, a0", "lw s0, 24(sp)", "lw ra, 28(sp)", "jr ra", "addiu sp, sp, 32"]
        text = lift(caller + ["nop"] * (64 - len(caller)) + self.CALLEE, size=44, sizes={BASE: 44, BASE + 0x100: 12})[0]
        self.assertIn("st32(sp.wrapping_add(0x18)", text)
        self.assertIn("ld32(sp.wrapping_add(0x18))", text)

    def test_a_register_restored_from_memory_is_written_back(self):
        caller = ["addiu sp, sp, -32", "sw ra, 28(sp)", "sw s0, 24(sp)", "addu s0, a0, a0", "jal 0x81000100", "addiu a1, sp, 16",
                  "lw s0, 24(sp)", "lw ra, 28(sp)", "jr ra", "addiu sp, sp, 32"]
        text = lift(caller + ["nop"] * (64 - len(caller)) + self.CALLEE, size=40, sizes={BASE: 40, BASE + 0x100: 12})[0]
        self.assertIn("rfset::<16>(g, s0)", text)

    def test_a_slot_only_loaded_into_a_saved_register_is_memory_a_callee_filled(self):
        caller = ["addiu sp, sp, -32", "sw ra, 28(sp)", "sw s0, 8(sp)", "jal 0x81000100", "addiu a1, sp, 16", "lw s0, 20(sp)", "addu v0, s0, a0",
                  "lw s0, 8(sp)", "lw ra, 28(sp)", "jr ra", "addiu sp, sp, 32"]
        text = lift(caller + ["nop"] * (64 - len(caller)) + self.CALLEE, size=44, sizes={BASE: 44, BASE + 0x100: 12})[0]
        self.assertIn("ld32(sp.wrapping_add(0x14))", text)

    def test_a_byte_of_the_frame_is_a_byte_of_memory(self):
        text = lift(["addiu sp, sp, -16", "sb a0, 3(sp)", "lb v0, 3(sp)", "jr ra", "addiu sp, sp, 16"])[0]
        self.assertIn("st8(sp.wrapping_add(3), a0 as u8);", text)

    def test_a_frame_with_no_such_use_stays_in_locals(self):
        text = lift(["addiu sp, sp, -16", "sw a0, 4(sp)", "lw v0, 4(sp)", "jr ra", "addiu sp, sp, 16"])[0]
        self.assertNotIn("sp_get", text)


class Traps(unittest.TestCase):
    def test_a_conditional_trap_tests_in_rust_and_traps_with_the_instruction(self):
        text = lift(["div a0, a1", "teq a1, zero, 7", "mflo v0", "jr ra", "nop"])[0]
        self.assertIn("trap::<0, 7>(a1, 0);", text)

    def test_every_conditional_trap_is_lifted_in_both_widths(self):
        for abi in ("o32", "n64"):
            text = lift(["tge a0, a1, 1", "tgeu a0, a1, 2", "tlt a0, a1, 3", "tltu a0, a1, 4", "tne a0, a1, 5", "jr ra", "nop"], abi=abi)[0]
            for want in ("trap::<2, 1>", "trap::<3, 2>", "trap::<4, 3>", "trap::<5, 4>", "trap::<1, 5>"):
                self.assertIn(want, text)

    def test_a_trap_may_sit_in_a_delay_slot(self):
        text = lift(["bne a0, zero, out", "teq a1, zero, 7", "addiu v0, zero, 1", "out:", "jr ra", "nop"])[0]
        self.assertIn("trap::<0, 7>(a1, 0);", text)

    def test_a_trapping_doubleword_add_may_sit_in_a_delay_slot(self):
        text = lift(["jr ra", "dadd v0, a0, a1"], abi="n64")[0]
        self.assertIn("dadd_ov(a0, a1)", text)


class Precedence(unittest.TestCase):
    def test_a_complement_that_is_a_method_receiver_is_parenthesised(self):
        text = lift(["nor t0, a0, zero", "sltiu t1, a1, 1", "jr ra", "addu v0, t0, t1"])[0]
        self.assertIn("(!a0).wrapping_add(", text)


class ReturnValue(unittest.TestCase):
    def test_a_v0_set_on_some_paths_is_the_callers_v0_on_the_others(self):
        text = lift(["beq a0, zero, out", "nop", "addiu v0, zero, 5", "out:", "jr ra", "nop"])[0]
        self.assertIn("let mut v0: u32 = g.r[2] as u32;", text)
        self.assertIn("-> u32", text)

    def test_a_routine_that_never_sets_v0_returns_nothing(self):
        text = lift(["sw a1, 0(a0)", "jr ra", "nop"])[0]
        self.assertNotIn("-> u32", text)


class PassThrough(unittest.TestCase):
    def test_a_register_set_above_an_unset_one_is_still_passed(self):
        code = ["addiu sp, sp, -24", "sw ra, 20(sp)", "jal 0x81000200", "nop", "or a3, v0, zero", "jal 0x81000100", "or a0, v0, zero",
                "lw ra, 20(sp)", "jr ra", "addiu sp, sp, 24"]
        callee = ["addu v0, a0, a3", "jr ra", "nop"]
        text = lift(code + ["nop"] * (64 - len(code)) + callee, size=40, sizes={BASE: 40, BASE + 0x100: 12})[0]
        self.assertIn("&[v0, 0, 0, v0])", text)

    def test_an_argument_passed_straight_on_is_a_parameter(self):
        wrapper = ["addiu sp, sp, -24", "sw ra, 20(sp)", "jal 0x81000100", "nop", "lw ra, 20(sp)", "jr ra", "addiu sp, sp, 24"]
        callee = ["addu v0, a0, a1", "jr ra", "nop"]
        text = lift(wrapper + ["nop"] * (64 - len(wrapper)) + callee, size=28, sizes={BASE: 28, BASE + 0x100: 12})[0]
        self.assertIn("(g: &mut Regs, a0: u32, a1: u32) -> u32", text)
        self.assertIn("callg(g, 0x81000100, &[a0, a1])", text)


class StaleArguments(unittest.TestCase):
    """An argument register a call cleared on one path and not on the other: the callee sees the register file's value."""
    CODE = ["addiu sp, sp, -24", "sw ra, 20(sp)", "beq a0, zero, again", "nop", "jal 0x81000100", "addiu a2, zero, 5", "again:",
            "jal 0x81000100", "nop", "lw ra, 20(sp)", "jr ra", "addiu sp, sp, 24"]
    CALLEE = ["addu v0, a0, a1", "addu v0, v0, a2", "addiu a2, zero, 9", "jr ra", "nop"]

    def lift(self, code):
        n = sum(not ln.endswith(":") for ln in code)
        return lift(code + ["nop"] * (64 - n) + self.CALLEE, size=4 * n, sizes={BASE: 4 * n, BASE + 0x100: 20})[0]

    def test_the_register_is_reloaded_after_the_call_and_passed_on(self):
        text = self.lift(self.CODE)
        self.assertIn("(g: &mut Regs, a0: u32, a1: u32, mut a2: u32)", text)
        self.assertIn("a2 = g.r[6] as u32;", text)
        self.assertIn("callg(g, 0x81000100, &[a0, a1, a2])", text)
        self.assertNotIn(", 0])", text)

    def test_a_register_no_call_cleared_is_not_reloaded(self):
        code = list(self.CODE)
        code[4:6] = ["addiu a2, zero, 5", "nop"]       # the first call is gone: only the set of a2 stays on one path
        text = self.lift(code)
        self.assertIn("&[a0, a1, a2])", text)
        self.assertNotIn("a2 = g.r[6]", text)


class CalleeWrites(unittest.TestCase):
    """What a call changes is what the callee, and the routines it calls, write: the rest of the caller's registers survive it."""
    CALLER = ["addiu sp, sp, -24", "sw ra, 20(sp)", "addiu t0, a0, 3", "jal 0x81000100", "nop", "addu v0, v0, t0", "lw ra, 20(sp)", "jr ra",
              "addiu sp, sp, 24"]

    def lift(self, callee):
        n = len(self.CALLER)
        return lift(self.CALLER + ["nop"] * (64 - n) + callee, size=4 * n, sizes={BASE: 4 * n, BASE + 0x100: 4 * len(callee)})[0]

    def test_a_register_the_callee_does_not_write_is_still_there_after_the_call(self):
        text = self.lift(["addiu v0, a0, 1", "jr ra", "nop"])
        self.assertIn("wrapping_add(a0.wrapping_add(3))", text)

    def test_a_register_the_callee_writes_is_not(self):
        with self.assertRaises(restructure.Unsup):
            self.lift(["addiu t0, zero, 1", "addiu v0, a0, 1", "jr ra", "nop"])

    def test_a_register_a_callee_of_the_callee_writes_is_not_either(self):
        with self.assertRaises(restructure.Unsup):
            self.lift(["addiu sp, sp, -8", "sw ra, 4(sp)", "jal 0x81000200", "nop", "lw ra, 4(sp)", "jr ra", "addiu sp, sp, 8"] + ["nop"] * 57
                      + ["addiu t0, zero, 1", "jr ra", "nop"])


class JumpTables(unittest.TestCase):
    CODE = ["sltiu at, a0, 3", "beq at, zero, dflt", "nop", "sll t0, a0, 2", "lui at, 0x8100", "addu at, at, t0", "lw t1, 0x80(at)", "jr t1", "nop",
            "dflt:", "jr ra", "addiu v0, zero, -1", "c0:", "jr ra", "addiu v0, zero, 10", "c1:", "jr ra", "addiu v0, zero, 11",
            "c2:", "jr ra", "addiu v0, zero, 12"]

    def switch(self, code):
        n = sum(not ln.endswith(":") for ln in code)
        words = mipsasm.assemble(code + ["nop"] * (32 - n) + [".word c0", ".word c1", ".word c2"], BASE)      # the table is at BASE + 0x80
        return restructure.restructure(mipsasm.fetcher(words, BASE), BASE, 4 * n, None, None, "o32")[0]

    def test_a_switch_is_a_tree_of_branches_over_the_index(self):
        text = self.switch(self.CODE)
        for k in ("0xa", "0xb", "0xc"):
            self.assertIn("return %s;" % k, text)
        self.assertIn("if a0 == 0", text)

    def test_the_loaded_target_may_reuse_the_index_register(self):
        text = self.switch(["addu t0, a0, zero"] + [ln.replace("a0", "t0").replace("t1", "t0") for ln in self.CODE])
        self.assertIn("return 0xb;", text)
        self.assertNotIn("t0 = ld32", text)         # the target the table loads is not the index the tree tests

    def test_a_table_the_guard_does_not_bound_is_read_while_it_looks_like_code(self):
        text = self.switch([ln for ln in self.CODE if not ln.startswith(("sltiu", "beq at"))])
        self.assertIn("return 0xc;", text)

    def test_a_jump_through_a_register_the_caller_set_is_a_tail_call_through_it(self):
        text = lift(["jr t0", "nop"])[0]
        self.assertIn("return callg(g, t0, &[]);", text)

    def test_a_jump_through_a_floating_point_register_is_a_tail_call_through_it(self):
        text = lift(["dmfc1 k0, $f2", "jr k0", "nop"], abi="n64")[0]
        self.assertIn("callg(g, k0, &[", text)


class Neighbours(unittest.TestCase):
    """The map splits one routine into pieces: a cold block of a neighbour that nothing calls is part of the routine that jumps to it."""
    PAD = ["nop"] * 12

    def test_a_branch_to_a_neighbour_nothing_calls_is_followed(self):
        code = ["beq a0, zero, cold", "nop", "jr ra", "addiu v0, zero, 1"] + self.PAD + ["cold:", "jr ra", "addiu v0, zero, 2"]
        text, st = lift(code, 16, {BASE: 16, BASE + 0x40: 8})
        self.assertIn("return 2;", text)
        self.assertEqual(st["borrowed"], 2)

    def test_a_fall_through_into_a_neighbour_nothing_calls_is_followed(self):
        code = ["bne a0, zero, out", "nop", "addiu v0, zero, 1", "out:", "addiu v0, v0, 5"]
        text, st = lift(code + ["jr ra", "nop"], 16, {BASE: 16, BASE + 0x10: 8})
        self.assertIn("if a0 == 0", text)
        self.assertEqual(st["borrowed"], 2)

    def test_a_branch_to_a_routine_that_is_called_is_still_a_tail_call(self):
        code = ["beq a0, zero, cold", "nop", "jr ra", "addiu v0, zero, 1"] + self.PAD + ["cold:", "jr ra", "addiu v0, zero, 2"]
        restructure.CALLED.add(BASE + 0x40)
        self.addCleanup(restructure.CALLED.discard, BASE + 0x40)
        text, st = lift(code, 16, {BASE: 16, BASE + 0x40: 8})
        self.assertEqual(st["tail_calls"], 1)
        self.assertEqual(st["borrowed"], 0)


class ComputedJumps(unittest.TestCase):
    """Jumps that are not returns and not o32 switch tables: a built address, a table read through gp, a copy of ra."""

    def setUp(self):
        self.addCleanup(jumps.reset)

    def alias_image(self, abi="o32"):
        return images.Image("t", bytes(0x1000), ((BASE, BASE + 0x1000, 0),), abi, "", "")

    def test_a_jump_to_the_uncached_alias_of_the_routines_own_code(self):
        code = ["lui t0, 0x8100", "ori t0, t0, 0x18", "lui t1, 0xa000", "or t0, t0, t1", "jr t0", "nop", "jr ra", "addiu v0, zero, 7"]
        words = mipsasm.assemble(code, BASE)
        jumps.reset()
        jumps.CTX["canon"] = self.alias_image().canon
        text = restructure.restructure(mipsasm.fetcher(words, BASE), BASE, 4 * len(words), None, None, "o32")[0]
        self.assertIn("return 7;", text)

    def test_the_alias_maps_into_the_image_in_both_word_sizes(self):
        o = self.alias_image()
        self.assertEqual(o.canon(0xA1000040), 0x81000040)
        self.assertEqual(o.canon(0x00000040), 0x40)
        n = images.Image("t", bytes(0x1000), ((0xC00000001FC00000, 0xC00000001FC01000, 0),), "n64", "", "")
        for alias in (0xFFFFFFFFBFC00040, 0xFFFFFFFF9FC00040, 0x900000001FC00040, 0x980000001FC00040):
            self.assertEqual(n.canon(alias), 0xC00000001FC00040)
        self.assertEqual(n.canon(0xC00000001FC00040), 0xC00000001FC00040)

    def test_a_return_through_a_copy_of_ra(self):
        code = ["or t9, ra, zero", "jal 0x81000100", "nop", "jr t9", "addiu v0, v0, 1"]
        callee = ["jr ra", "addiu v0, a0, 1"]
        words = mipsasm.assemble(code + ["nop"] * (64 - len(code)) + callee, BASE)
        sizes = {BASE: 20, BASE + 0x100: 8}
        jumps.reset()
        text = restructure.restructure(mipsasm.fetcher(words, BASE), BASE, 20, sizes, None, "o32")[0]
        self.assertIn("return", text)
        self.assertNotIn("t9", text)

    def test_a_copy_of_ra_a_callee_overwrites_is_not_a_return(self):
        code = ["or t9, ra, zero", "jal 0x81000100", "nop", "jr t9", "nop"]
        callee = ["jr ra", "addiu t9, a0, 1"]
        words = mipsasm.assemble(code + ["nop"] * (64 - len(code)) + callee, BASE)
        jumps.reset()
        with self.assertRaisesRegex(restructure.Unsup, "computed jump"):
            restructure.restructure(mipsasm.fetcher(words, BASE), BASE, 20, {BASE: 20, BASE + 0x100: 8}, None, "o32")

    def test_a_table_of_doublewords_read_through_a_gp_pointer(self):
        code = ["sltiu a5, a0, 2", "beq a5, zero, dflt", "nop", "ld a4, 0(gp)", "dsll a6, a0, 3", "daddu a4, a4, a6", "ld a7, 0(a4)", "jr a7", "nop",
                "dflt:", "jr ra", "addiu v0, zero, -1", "c0:", "jr ra", "addiu v0, zero, 10", "c1:", "jr ra", "addiu v0, zero, 11"]
        n = sum(not ln.endswith(":") for ln in code)
        words = mipsasm.assemble(code + ["nop"] * (32 - n) + [".word 0", ".word tbl"] + ["nop"] * 62 + ["tbl:", ".word 0", ".word c0", ".word 0", ".word c1"], BASE)
        jumps.reset()
        jumps.CTX["gp"] = BASE + 0x80
        text = restructure.restructure(mipsasm.fetcher(words, BASE), BASE, 4 * n, None, None, "n64")[0]
        for k in ("0xa", "0xb"):
            self.assertIn("return %s;" % k, text)

    def test_a_jump_through_a_pointer_in_memory_is_a_tail_call_through_it(self):
        self.assertIn("return callg(g, t0, &[a0]);", lift(["lw t0, 0(a0)", "jr t0", "nop"])[0])

    def test_a_jump_through_a_table_nothing_bounds_is_still_declined(self):
        with self.assertRaisesRegex(restructure.Unsup, "computed jump"):
            lift(["sll t1, a0, 2", "addu t1, t1, a1", "lw t0, 0(t1)", "jr t0", "nop"])


class ImageMap(unittest.TestCase):
    def test_a_later_chunk_is_found_by_its_shift_from_the_image_base(self):
        img = images.Image("o2", bytes(0x60000), images.O2_CHUNKS, "o32", "", "")
        self.assertEqual(img.offset(0x81058840), 0x58850)     # chips: the table at 0x81058840 is at file offset 0x58850
        self.assertEqual(img.offset(0x81048E70), 0x48E78)


class Names(unittest.TestCase):
    R = [images.Routine(0x1000, 8, "memcpy", 65), images.Routine(0x1008, 8, "tolower", 64, "inferred"), images.Routine(0x1010, 8, None),
         images.Routine(0x1018, 8, "dup", 90), images.Routine(0x1020, 8, "dup", 80)]

    def test_confidence_threshold(self):
        nm, side = names.assign(self.R)
        self.assertEqual(nm[0x1000], "memcpy")
        self.assertEqual(nm[0x1008], "fn_00001008")
        self.assertEqual(nm[0x1010], "fn_00001010")
        self.assertEqual(side["fn_00001008"]["candidate"], "tolower")
        self.assertEqual(side["fn_00001008"]["confidence"], 64)

    def test_a_name_two_routines_claim_names_neither_wrongly(self):
        nm, _ = names.assign(self.R)
        self.assertNotEqual(nm[0x1018], nm[0x1020])
        self.assertTrue(nm[0x1018].startswith("dup_"))

    def test_keywords_are_not_names(self):
        self.assertEqual(names.ident("match"), "match_")
        self.assertEqual(names.ident("9lives"), "_9lives")


class Manifest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        prog = ["srl t0, a0, 4", "addu v0, t0, a0", "jr ra", "nop",                # 0x81000000: lifted, named
                "sqrt.s f0, f2", "jr ra", "nop",                                   # 0x81000010: floating point square root: declined
                "bne a0, zero, x", "nop", "x:", "jr ra", "nop"]                    # 0x81000020
        words = mipsasm.assemble(prog, BASE) + [0x70000000] * 4
        data = b"".join(w.to_bytes(4, "big") for w in words)
        self.img = images.Image("test", data, ((BASE, BASE + len(data), 0),), "o32", "map.json", "seg", "test.bin")
        chips = os.path.join(self.tmp.name, "chips")
        os.makedirs(chips)
        fn = lambda a, s, n=None, c=None: {"address": {"address": hex(a), "segment": "seg"}, "size": hex(s), "kind": "function", "grade": "x",
                                           **({"name": n, "confidence": c} if n else {})}
        json.dump({"functions": [fn(BASE, 16, "shift_add", 70), fn(BASE + 16, 12, "to_float", 50), fn(BASE + 28, 16), fn(BASE + 44, 16)]},
                  open(os.path.join(chips, "map.json"), "w"))
        self.chips = chips

    def test_a_jal_look_alike_in_data_is_not_a_call(self):
        epilogue = mipsasm.assemble(["lw ra, 20(sp)", "addiu sp, sp, 24", "jr ra", "nop"], BASE)
        text = b"Usable m" + (0x0c000000 | (BASE >> 2) & 0x3FFFFFF).to_bytes(4, "big") + b"emory found. Mak"
        data = b"".join(w.to_bytes(4, "big") for w in epilogue) + text
        img = images.Image("test", data, ((BASE, BASE + len(data), 0),), "o32", "map.json", "seg", "test.bin")
        chips = os.path.join(self.tmp.name, "chips2")
        os.makedirs(chips)
        fn = lambda a, s: {"address": {"address": hex(a), "segment": "seg"}, "size": hex(s), "kind": "function", "grade": "x"}
        json.dump({"functions": [fn(BASE, 16), fn(BASE + 16, len(text))]}, open(os.path.join(chips, "map.json"), "w"))
        by = {r["address"]: r for r in emit.lift_image(img, chips)["routines"]}
        self.assertEqual((by[BASE]["status"], by[BASE + 16]["status"]), ("not code", "not code"))

    def test_manifest_lists_lifted_declined_and_not_code(self):
        res = emit.lift_image(self.img, self.chips)
        out = os.path.join(self.tmp.name, "out")
        emit.write(res, out)
        m = json.load(open(os.path.join(out, "manifest.json")))
        by = {r["address"]: r for r in m["routines"]}
        self.assertEqual(by["0x81000000"]["status"], "lifted")
        self.assertEqual(by["0x81000000"]["rust_name"], "shift_add")
        self.assertEqual(by["0x81000000"]["module"], "routines/shift_add.rs")
        self.assertEqual(by["0x81000000"]["entry"], "h_81000000")
        self.assertEqual(by["0x81000010"]["status"], "declined")
        self.assertTrue(by["0x81000010"]["reason"])
        self.assertEqual(by["0x8100002c"]["status"], "not code")
        self.assertEqual(m["coverage"]["routines"], 3)
        self.assertEqual(m["coverage"]["not_code"], 1)
        self.assertEqual(m["coverage"]["lifted"], 2)
        self.assertTrue(os.path.exists(os.path.join(out, "routines", "shift_add.rs")))
        side = json.load(open(os.path.join(out, "names.sidecar.json")))
        self.assertEqual(side["fn_81000010"]["candidate"], "to_float")


class DeclineReports(unittest.TestCase):
    def lift(self, prog, routines, only=None):
        """lift_image over `prog` placed at BASE; routines: [(offset, size)] of the map."""
        data = b"".join(w.to_bytes(4, "big") for w in mipsasm.assemble(prog, BASE))
        img = images.Image("test", data, ((BASE, BASE + len(data), 0),), "o32", "map.json", "seg", "test.bin")
        fn = lambda a, s: {"address": {"address": hex(BASE + a), "segment": "seg"}, "size": hex(s), "kind": "function", "grade": "x"}
        with tempfile.TemporaryDirectory() as tmp:
            with open(os.path.join(tmp, "map.json"), "w") as f:
                json.dump({"functions": [fn(a, s) for a, s in routines]}, f)
            return emit.lift_image(img, tmp, only)["routines"]

    def test_a_decline_names_the_registers_it_read_unwritten(self):
        r = self.lift(["mfhi v0", "jr ra", "nop"], [(0, 12)])[0]
        self.assertEqual(r["reason"], "reads values the routine never wrote")
        self.assertIn("'hi'", r["detail"])

    def test_a_routine_picked_by_address_still_sees_its_callees(self):
        prog = ["jal 0x81000010", "nop", "jr ra", "nop", "addu v0, a0, a1", "jr ra", "nop"]      # the caller passes its own a1 on
        r = self.lift(prog, [(0, 16), (0x10, 12)], {BASE})[0]
        self.assertEqual(r["args"], 2)


class NotCode(unittest.TestCase):
    def test_words_whose_flow_leaves_the_image_and_nothing_calls_are_data(self):
        data = (0x27bdffe8).to_bytes(4, "big") + (0x0bffffff).to_bytes(4, "big") + bytes(4)        # addiu sp, sp, -24; j far away; nop
        img = images.Image("t", data, ((BASE, BASE + len(data), 0),), "o32", "", "")
        emit.CODE_CALLED.clear()
        self.assertEqual(emit.lift_routine(img, images.Routine(BASE, 12), "r", {BASE: 12})[0], "not code")
        emit.CODE_CALLED.add(BASE)
        self.assertEqual(emit.lift_routine(img, images.Routine(BASE, 12), "r", {BASE: 12})[0], "declined")
        emit.CODE_CALLED.clear()


    def test_an_epilogue_nothing_calls_is_not_a_routine_but_a_called_one_is_declined(self):
        words = mipsasm.assemble(["lw ra, 20(sp)", "addiu sp, sp, 24", "jr ra", "nop"], BASE)
        img = images.Image("t", b"".join(w.to_bytes(4, "big") for w in words), ((BASE, BASE + 16, 0),), "o32", "", "")
        emit.CODE_CALLED.clear()
        self.assertEqual(emit.lift_routine(img, images.Routine(BASE, 16), "r", {BASE: 16})[0], "not code")
        emit.CODE_CALLED.add(BASE)
        self.assertEqual(emit.lift_routine(img, images.Routine(BASE, 16), "r", {BASE: 16})[0], "declined")
        emit.CODE_CALLED.clear()

    def test_a_message_the_map_lists_as_a_routine_is_data(self):
        data = b"\r\nUsable memory found. Make sure you have a full bank\r\n\0\0"
        data += bytes(-len(data) % 4)
        img = images.Image("t", data, ((BASE, BASE + len(data), 0),), "o32", "", "")
        self.assertTrue(emit.not_code(img, images.Routine(BASE, len(data))))

    def test_big_run_with_a_tenth_undecodable_words_is_data(self):
        words = [0x70000000 if k % 8 == 0 else 0x24020001 for k in range(2048)]        # 12.5 percent op 28, the rest addiu
        data = b"".join(w.to_bytes(4, "big") for w in words)
        img = images.Image("t", data, ((BASE, BASE + len(data), 0),), "o32", "", "")
        self.assertTrue(emit.not_code(img, images.Routine(BASE, len(data))))
        self.assertFalse(emit.not_code(img, images.Routine(BASE + 4, 28)))     # small, and no undecodable word in it


@unittest.skipUnless(HAVE_BENCH, "needs SHOJI_BENCH and CHIPS_DIR")
class WholeImages(unittest.TestCase):
    def test_o2_coverage_does_not_fall(self):
        res = emit.lift_image(images.load("o2"), os.environ["CHIPS_DIR"])
        self.assertGreaterEqual(emit.coverage(res)["lifted"], 1250)

    def test_positive_hit_for_a_named_routine(self):
        res = emit.lift_image(images.load("o2"), os.environ["CHIPS_DIR"], {0x81026610})
        r = res["routines"][0]
        self.assertEqual(r["status"], "lifted")
        self.assertIn("a0", r["text"])


if __name__ == "__main__":
    unittest.main()
