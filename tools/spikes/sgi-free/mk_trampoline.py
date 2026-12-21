"""The one assembly routine of the lifted code's runtime: load the guest registers, call SGI's code, store them back.
`ld` and `sd` are .word because the 32-bit target's assembler refuses 64-bit register moves."""
OFF_HI, OFF_LO, OFF_NSP, OFF_TARGET = 256, 264, 272, 276


def ld(rt, off, base):
    return ".word %#x" % (55 << 26 | base << 21 | rt << 16 | off)


def sd(rt, off, base):
    return ".word %#x" % (63 << 26 | base << 21 | rt << 16 | off)


def text():
    L = [".set push", ".set noreorder", ".set noat", ".globl guest_call_raw", "guest_call_raw:", "addiu $sp, $sp, -48",
         "sw $ra, 44($sp)", "sw $fp, 40($sp)", "sw $gp, 36($sp)"]
    L += ["sw $s%d, %d($sp)" % (k, 4 * k) for k in range(8)]
    L += ["lui $1, %hi({gcr})", "sw $4, %lo({gcr})($1)", "move $1, $4", "sw $sp, %d($1)" % OFF_NSP, "sw $5, %d($1)" % OFF_TARGET]
    L += [ld(k, 8 * k, 1) for k in range(2, 32)]
    L += ["lw $1, %d($1)" % OFF_TARGET, "jalr $1", "nop", "lui $1, %hi({gcr})", "lw $1, %lo({gcr})($1)"]
    L += [sd(k, 8 * k, 1) for k in range(2, 31)]
    L += ["mfhi $2", sd(2, OFF_HI, 1), "mflo $2", sd(2, OFF_LO, 1), "lw $sp, %d($1)" % OFF_NSP]
    L += ["lw $s%d, %d($sp)" % (k, 4 * k) for k in range(8)]
    L += ["lw $gp, 36($sp)", "lw $fp, 40($sp)", "lw $ra, 44($sp)", "addiu $sp, $sp, 48", "jr $ra", "nop", ".set pop"]
    return "\n".join(L)
