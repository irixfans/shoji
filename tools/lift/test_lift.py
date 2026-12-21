"""Tests of the lifter that need no SGI image: hand-assembled routines, the decoder, names and the manifest.
The checks against the test bench's images skip without TESTBENCH and CHIPS_DIR."""
import json
import os
import tempfile
import unittest

import emit
import images
import mips
import mipsasm
import names
import restructure

BASE = 0x81000000
HAVE_BENCH = bool(os.environ.get("TESTBENCH") and os.environ.get("CHIPS_DIR"))


def lift(lines, size=None, sizes=None, name=None, abi="o32"):
    restructure.ARITY.clear()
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

    def test_trapping_adds_are_taken_as_wrapping(self):
        self.assertIn("return a0.wrapping_add(a1);", lift(["add v0, a0, a1", "jr ra", "nop"])[0])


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

    def test_another_saved_register_read_first_is_still_declined(self):
        with self.assertRaises(restructure.Unsup):
            lift(["or v0, s0, zero", "jr ra", "nop"])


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

    def test_a_branch_to_a_routine_nothing_calls_is_refused(self):
        lines = ["beq a0, zero, other", "nop", "jr ra", "or v0, a1, zero", "other:", "jr ra", "or v0, a2, zero"]
        with self.assertRaises(restructure.Unsup):
            lift(lines, size=16, sizes={BASE: 16, BASE + 16: 8})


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

    def test_a_jump_through_an_unrelated_register_is_still_declined(self):
        with self.assertRaises(restructure.Unsup):
            lift(["jr t0", "nop"])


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
                "lwc1 f0, 0(a0)", "jr ra", "nop",                                  # 0x81000010: floating point: declined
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


class NotCode(unittest.TestCase):
    def test_big_run_with_a_tenth_undecodable_words_is_data(self):
        words = [0x70000000 if k % 8 == 0 else 0x24020001 for k in range(2048)]        # 12.5 percent op 28, the rest addiu
        data = b"".join(w.to_bytes(4, "big") for w in words)
        img = images.Image("t", data, ((BASE, BASE + len(data), 0),), "o32", "", "")
        self.assertTrue(emit.not_code(img, images.Routine(BASE, len(data))))
        self.assertFalse(emit.not_code(img, images.Routine(BASE + 4, 28)))     # small, and no undecodable word in it


@unittest.skipUnless(HAVE_BENCH, "needs TESTBENCH and CHIPS_DIR")
class WholeImages(unittest.TestCase):
    def test_o2_coverage_does_not_fall(self):
        res = emit.lift_image(images.load("o2"), os.environ["CHIPS_DIR"])
        self.assertGreaterEqual(emit.coverage(res)["lifted"], 744)

    def test_positive_hit_for_a_named_routine(self):
        res = emit.lift_image(images.load("o2"), os.environ["CHIPS_DIR"], {0x81026610})
        r = res["routines"][0]
        self.assertEqual(r["status"], "lifted")
        self.assertIn("a0", r["text"])


if __name__ == "__main__":
    unittest.main()
