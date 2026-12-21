"""Calling convention of the image being lifted: register names, argument registers and the width of pointers and results."""

REG32 = ["zero", "at", "v0", "v1", "a0", "a1", "a2", "a3", "t0", "t1", "t2", "t3", "t4", "t5", "t6", "t7", "s0", "s1", "s2", "s3", "s4", "s5",
         "s6", "s7", "t8", "t9", "k0", "k1", "gp", "sp", "s8", "ra"]
REG64 = REG32[:8] + ["a4", "a5", "a6", "a7", "t0", "t1", "t2", "t3"] + REG32[16:]


class Abi:
    def __init__(self, name, regs, nargs, word):
        self.name, self.regs, self.nargs, self.word = name, regs, nargs, word
        # registers a call may change: v0 and v1 carry results; hi and lo are caller-saved too
        self.clobber = [regs[n] for n in list(range(4, 16)) + [24, 25, 1]] + ["hi", "lo"]


O32 = Abi("o32", REG32, 4, 32)
N64 = Abi("n64", REG64, 8, 64)
CURRENT = [O32]


def use(name):
    CURRENT[0] = {"o32": O32, "n64": N64}[name]
    return CURRENT[0]


def cur():
    return CURRENT[0]
