"""The one assembly routine of the lifted code's runtime: load the guest registers, call SGI's code, store them back.
For o32 `ld` and `sd` are .word because the 32-bit target's assembler refuses 64-bit register moves."""
OFF_HI, OFF_LO, OFF_NSP, OFF_TARGET = 256, 264, 272, 276


def ld(rt, off, base):
    return ".word %#x" % (55 << 26 | base << 21 | rt << 16 | off)


def sd(rt, off, base):
    return ".word %#x" % (63 << 26 | base << 21 | rt << 16 | off)


def text(abi="o32"):
    return text64() if abi == "n64" else text32()


def text64():
    """The same routine for the 64-bit target: native ld and sd, a 64-bit slot for the saved stack pointer and target."""
    L = [".set push", ".set noreorder", ".set noat", ".globl guest_call_raw", "guest_call_raw:", "daddiu $sp, $sp, -96", "sd $ra, 88($sp)",
         "sd $fp, 80($sp)", "sd $gp, 72($sp)"]
    L += ["sd $s%d, %d($sp)" % (k, 8 * k) for k in range(8)]
    L += ["lui $1, %hi({gcr})", "sd $4, %lo({gcr})($1)", "move $1, $4", "sd $sp, 272($1)", "sd $5, 280($1)"]
    L += ["ld $%d, %d($1)" % (k, 8 * k) for k in range(2, 32)]
    L += ["ld $1, 280($1)", "jalr $1", "nop", "lui $1, %hi({gcr})", "ld $1, %lo({gcr})($1)"]
    L += ["sd $%d, %d($1)" % (k, 8 * k) for k in range(2, 31)]
    L += ["mfhi $2", "sd $2, 256($1)", "mflo $2", "sd $2, 264($1)", "ld $sp, 272($1)"]
    L += ["ld $s%d, %d($sp)" % (k, 8 * k) for k in range(8)]
    L += ["ld $gp, 72($sp)", "ld $fp, 80($sp)", "ld $ra, 88($sp)", "daddiu $sp, $sp, 96", "jr $ra", "nop", ".set pop"]
    return "\n".join(L)


def text32():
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
