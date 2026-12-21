"""Floating point: the coprocessor 1 registers as locals f0..f31 holding bit patterns, and each operation as a call into rt.rs.

An o32 image runs with 32-bit registers (a double is an even/odd pair); an n64 one with 64-bit registers. Arithmetic is IEEE
round-to-nearest, so a routine that reads or writes the control and status register is declined, and so is one that
returns a value in f0..f3 (the lifted function returns only v0)."""
import abi
from expr import *
from mips import Insn

FMT = {16: "s", 17: "d", 20: "w", 21: "l"}
WIDTH = {"s": 32, "w": 32, "d": 64, "l": 64}
ARITH = {0: "add", 1: "sub", 2: "mul", 3: "div"}
UNARY = {4: "sqrt", 5: "abs", 7: "neg"}
TO_INT = {8: ("round", "l"), 9: ("trunc", "l"), 10: ("ceil", "l"), 11: ("floor", "l"), 12: ("round", "w"), 13: ("trunc", "w"),
          14: ("ceil", "w"), 15: ("floor", "w")}
RETURN_REGS = ("f0", "f1", "f2", "f3")


class FpUnsup(Exception):
    pass


def F(n):
    return "f%d" % n


def is_fp_var(v):
    return v == "fcc" or (v[0] == "f" and v[1:].isdigit())


def clobbered():
    """Floating point registers a call may change: the caller-saved ones, and the condition flag."""
    return ["fcc"] + [F(n) for n in range(24 if abi.cur().word == 64 else 20)]


def single(n):
    """f<n> as a 32-bit value."""
    return ("tr", V(F(n))) if abi.cur().word == 64 else V(F(n))


def double(n):
    if abi.cur().word == 64:
        return V(F(n))
    if n & 1:
        raise FpUnsup("odd double register")
    return ("b", "or", ("zx", V(F(n))), ("b", "dshl", ("zx", V(F(n + 1))), CW(32)))


def set_single(n, e):
    return [("set", F(n), ("zx", e) if abi.cur().word == 64 else e)]


def set_double(n, e):
    if abi.cur().word == 64:
        return [("set", F(n), e)]
    if n & 1:
        raise FpUnsup("odd double register")
    return [("set", "fdt", e), ("set", F(n), ("tr", V("fdt"))), ("set", F(n + 1), ("tr", ("b", "dshr", V("fdt"), CW(32))))]


def get(n, fmt):
    return double(n) if WIDTH[fmt] == 64 else single(n)


def put(n, fmt, e):
    return set_double(n, e) if WIDTH[fmt] == 64 else set_single(n, e)


def call(op, fmt, args, ret):
    return ("ac", "fp_%s_%s" % (op, fmt), args, WIDTH[ret])


def fp_stmts(i, a, b, dst, frame_access, slots_used, padd):
    """Statements for a coprocessor 1 instruction (not a branch). a, b: the values of rs and rt; dst(reg, expr) sets a GPR."""
    n, fmt, ft, fs, fd = i.name, FMT.get(i.rs), i.rt, i.rd, i.sa
    if n in ("lwc1", "swc1", "ldc1", "sdc1"):
        w = 8 if n in ("ldc1", "sdc1") else 4
        if n in ("ldc1", "sdc1") and abi.cur().word == 32 and ft & 1:
            raise FpUnsup("odd double register")
        load = n[0] == "l"
        if i.rs == 29:
            if load:
                return frame_access(i, "ld" if w == 8 else "lw", w, None, lambda _, e: put(ft, "d" if w == 8 else "s", e), slots_used)
            return frame_access(i, "sd" if w == 8 else "sw", w, get(ft, "d" if w == 8 else "s"), None, slots_used)
        addr = padd(a, i.imm)
        if load:
            return put(ft, "d" if w == 8 else "s", ("ld", w, False, addr))
        return [("st", w, addr, get(ft, "d" if w == 8 else "s"))]
    if n != "cop1":
        raise FpUnsup(n)
    if i.rs in (2, 6):
        raise FpUnsup("fp control register")
    if i.rs == 0:
        return dst(ft, single(fs))
    if i.rs == 4:
        return set_single(fs, ("tr", b))
    if i.rs in (1, 5):
        if abi.cur().word != 64:
            raise FpUnsup("doubleword move in an o32 image")
        return dst(ft, V(F(fs))) if i.rs == 1 else [("set", F(fs), b)]
    if fmt is None:
        raise FpUnsup("cop1 format %d" % i.rs)
    f = i.fn
    if f in ARITH:
        return put(fd, fmt, call(ARITH[f], fmt, [get(fs, fmt), get(ft, fmt)], fmt))
    if f in UNARY:
        return put(fd, fmt, call(UNARY[f], fmt, [get(fs, fmt)], fmt))
    if f == 6:
        return put(fd, fmt, get(fs, fmt))
    if f in TO_INT:
        mode, to = TO_INT[f]
        return put(fd, to, call("%s_%s" % (mode, to), fmt, [get(fs, fmt)], to))
    if f in (32, 33, 36, 37):
        to = {32: "s", 33: "d", 36: "w", 37: "l"}[f]
        if to == fmt:
            raise FpUnsup("conversion to the same format")
        return put(fd, to, ("ac", "fp_cvt_%s_%s" % (to, fmt), [get(fs, fmt)], WIDTH[to]))
    if 48 <= f <= 63 and fmt in ("s", "d"):
        return [("set", "fcc", call("c%d" % (f & 15), fmt, [get(fs, fmt), get(ft, fmt)], "s"))]
    raise FpUnsup("cop1 op %d fmt %s" % (f, fmt))
