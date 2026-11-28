#!/usr/bin/env python3
"""Check that the rebuilt main routine's body has no stack frame of its own.

    check_frameless.py ELF [OBJDUMP]

The body (`rb_fn_58c3c_body`, and the piece after the copy, `rb_fn_58c3c_post`) runs at SGI's stack pointer
and addresses SGI's frame with fixed offsets, and it calls SGI's code through inline assembly whose clobbers
the compiler is told. The compiler must therefore not move the stack pointer, not use a callee-saved register
(it would save it in a frame), and not keep a value in `$at` (the one caller-saved register an asm clobber list
cannot name) across a call. The post piece ends in SGI's epilogue, which reloads the saved registers and
restores the stack pointer. Prints each offending instruction and exits 1, otherwise exits 0.
"""
import re
import subprocess
import sys

ELF = sys.argv[1]
OBJDUMP = sys.argv[2] if len(sys.argv) > 2 else "mips-linux-gnu-objdump"
PIECES = ((".text.ovf.fn_58c3c", "rb_fn_58c3c_body"), (".text.ovf.fn_58c3c.post", "rb_fn_58c3c_post"))
# Instructions whose first operand is written; for every other instruction all operands are read.
WRITES = {
    "ld", "lw", "lwu", "lbu", "lhu", "li", "lui", "daddiu", "addiu", "daddu", "addu", "dsubu", "subu", "move", "dsll",
    "dsll32", "dsrl", "dsrl32", "dsra", "dsra32", "sll", "srl", "sra", "andi", "ori", "xori", "or", "and", "xor", "nor",
    "sltiu", "slti", "sltu", "slt", "mfc0", "dmfc0", "mflo", "mfhi", "dsllv", "dsrlv", "sllv", "srlv", "movz", "movn",
}
CALLEE_SAVED = re.compile(r"s[0-8]|fp")


def run(*args):
    return subprocess.run(args, capture_output=True, text=True, check=True).stdout


def names(operands):
    return [r for o in operands for r in re.findall(r"[a-z][a-z0-9]*", o)]


def check(nm, section, symbol, bad):
    start = next(int(f[0], 16) for f in map(str.split, nm) if len(f) == 3 and f[2] == symbol)
    at_valid = True      # `at` was written since the last call
    after_call = False   # the previous instruction was a jump-and-link: this one is its delay slot
    for line in run(OBJDUMP, "-d", "--section=" + section, ELF).splitlines():
        m = re.match(r"\s*([0-9a-f]+):\t[0-9a-f]+ \t(\S+)\s*(\S*)", line)
        if not m or int(m.group(1), 16) < start:
            continue
        addr, op, args = int(m.group(1), 16), m.group(2), m.group(3)
        ops = args.split(",") if args else []
        dest, srcs = (ops[0], ops[1:]) if op in WRITES else (None, ops)
        if op in ("movz", "movn"):
            srcs = ops
        for r in names(srcs) + ([dest] if dest else []):
            if CALLEE_SAVED.fullmatch(r) and not (symbol.endswith("_post") and op == "ld" and dest == r):
                bad.append((addr, op, args, "callee-saved register"))
        if dest == "sp" and not (symbol.endswith("_post") and (op, args) == ("daddiu", "sp,sp,1184")):
            bad.append((addr, op, args, "moves the stack pointer"))
        if "at" in names(srcs) and not at_valid:
            bad.append((addr, op, args, "`at` read after a call"))
        if after_call:
            at_valid, after_call = False, False
        if op in ("jal", "jalr"):
            after_call = True
        if dest == "at":
            at_valid = True


def main():
    nm = run(OBJDUMP.replace("objdump", "nm"), "-n", ELF).splitlines()
    bad = []
    for section, symbol in PIECES:
        check(nm, section, symbol, bad)
    for addr, op, args, why in bad:
        print("%x: %s %s  (%s)" % (addr, op, args, why))
    if bad:
        print("check_frameless: %d problems; the body must keep nothing live across a call" % len(bad))
        return 1
    print("check_frameless: ok")
    return 0


sys.exit(main())
