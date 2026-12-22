"""Floating point: the coprocessor 1 registers are the runtime's one global register file (fpr_*), because the PROMs park values in
them across routines, and each instruction is an ordered call into rt.rs. An o32 image runs with 32-bit registers (a double is an
even/odd pair: FR=0), an n64 one with 64-bit registers (FR=1).

The control register is the machine's own (cfc1 and ctc1 run for real), so arithmetic follows its rounding mode, sets its flags and
traps where the program enabled it. What recomp does not model: conversions to a float round to nearest, conversions to an integer
do not set the inexact or invalid flags and saturate, and sqrt and the implementation register (cfc1 from 0) are declined."""
import abi

FMT = {16: "s", 17: "d", 20: "w", 21: "l"}
ARITH = {0, 1, 2, 3, 5, 6, 7}                 # add sub mul div abs mov neg (sqrt is declined)
TO_INT = {8: (0, 1), 9: (1, 1), 10: (2, 1), 11: (3, 1), 12: (0, 0), 13: (1, 0), 14: (2, 0), 15: (3, 0)}   # fn: (mode, to a doubleword)
CVT = {32: 16, 33: 17, 36: 20, 37: 21}


class FpUnsup(Exception):
    pass


def W():
    return "true" if abi.cur().word == 64 else "false"


def do(name, *args):
    return [("do", ("ac", name, [("c", a) for a in args], False))]


def stmts(i, a, b, dst, padd, memframe, unsup):
    """Statements for a coprocessor 1 instruction that is not a branch. a, b: the values of rs and rt; dst(reg, expr) sets a GPR."""
    n, rs, rt, ft, fs, fd = i.name, i.rs, i.rt, i.rt, i.rd, i.sa
    wide = abi.cur().word == 64
    if n in ("lwc1", "swc1", "ldc1", "sdc1"):
        if rs == 29 and not memframe:
            raise unsup("sp used as a value: a floating-point frame access")
        addr = padd(a, i.imm)
        f = ("c", ft)
        if n == "lwc1":
            return [("do", ("ac", "fpr_set_lo", [f, ("ld", 4, False, addr)], False))]
        if n == "swc1":
            return [("st", 4, addr, ("ac", "fpr_lo32", [f], 32))]
        if n == "ldc1":
            return [("do", ("ac", "fpr_set" if wide else "fpr_set_pair", [f, ("ld", 8, False, addr)], False))]
        return [("st", 8, addr, ("ac", "fpr_get" if wide else "fpr_pair", [f], 64))]
    if n != "cop1":
        raise unsup(n)
    f = ("c", fs)
    if rs == 0:
        return dst(rt, ("ac", "fpr_lo", [f], 64) if wide else ("ac", "fpr_lo32", [f], 32))
    if rs == 4:
        return [("do", ("ac", "fpr_set_lo", [f, b], False))]
    if rs in (1, 5):
        if not wide:
            raise unsup("doubleword move in an o32 image")
        return dst(rt, ("ac", "fpr_get", [f], 64)) if rs == 1 else [("do", ("ac", "fpr_set", [f, b], False))]
    if rs in (2, 6):
        if fs != 31:
            raise unsup("fp implementation register" if rs == 2 else "fp control register")
        return dst(rt, ("ac", "cfc1", [], abi.cur().word)) if rs == 2 else [("do", ("ac", "ctc1", [b], False))]
    fmt = FMT.get(rs)
    if fmt is None:
        raise unsup("cop1 format %d" % rs)
    fn = i.fn
    if fn == 4:
        raise unsup("cop1 sqrt")
    if fn in ARITH:
        if fmt not in ("s", "d"):
            raise unsup("cop1 arithmetic on an integer format")
        return do("fp_arith::<%d, %d, %s>" % (rs, fn, W()), fd, fs, ft)
    if fn in TO_INT:
        mode, long = TO_INT[fn]
        if fmt not in ("s", "d"):
            raise unsup("cop1 conversion from an integer format")
        return do("fp_to_int::<%d, %d, %d, %s>" % (rs, 21 if long else 20, mode, W()), fd, fs)
    if fn in CVT:
        to = CVT[fn]
        if to == rs:
            raise unsup("conversion to the same format")
        if to in (20, 21):
            if fmt not in ("s", "d"):
                raise unsup("cop1 conversion from an integer format")
            return do("fp_to_int::<%d, %d, 4, %s>" % (rs, to, W()), fd, fs)
        return do("fp_to_float::<%d, %d, %s>" % (rs, to, W()), fd, fs)
    if 48 <= fn <= 63 and fmt in ("s", "d"):
        return do("fp_cmp::<%d, %d, %s>" % (rs, fn & 15, W()), fs, ft)
    raise unsup("cop1 op %d format %s" % (fn, fmt))
