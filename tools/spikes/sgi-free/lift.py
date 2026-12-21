"""Tier 0: a minimal instruction-by-instruction lifter from SGI MIPS (o32, MIPS III/IV) to Rust. SPIKE, see README.md.

One Rust statement group per instruction over a `Regs` struct, delay slots folded into their branch, the routine as
`loop { match pc { ... } }`. Memory goes through the accessors in rt/src/lib.rs, which fix the guest's byte order (big
endian words) so the same text builds for a big- and a little-endian CPU. Nothing here is a product: it exists to
count what a tool can and cannot do (docs/research/sgi-free-gap.md).
"""
import collections
import struct

M = 0xFFFFFFFF


def sx(v, bits):
    v &= (1 << bits) - 1
    return v - (1 << bits) if v >> (bits - 1) else v


class Insn:
    __slots__ = ("addr", "w", "op", "rs", "rt", "rd", "sa", "fn", "imm", "name", "kind")

    def __init__(self, addr, w):
        self.addr, self.w = addr, w
        self.op, self.rs, self.rt, self.rd = w >> 26, (w >> 21) & 31, (w >> 16) & 31, (w >> 11) & 31
        self.sa, self.fn, self.imm = (w >> 6) & 31, w & 63, sx(w, 16)
        self.name, self.kind = decode(self)

    @property
    def uimm(self):
        return self.w & 0xFFFF

    def target(self):
        return (self.addr & 0xF0000000) | ((self.w & 0x3FFFFFF) << 2)

    def btarget(self):
        return (self.addr + 4 + (self.imm << 2)) & M


SPECIAL = {0: "sll", 2: "srl", 3: "sra", 4: "sllv", 6: "srlv", 7: "srav", 8: "jr", 9: "jalr", 10: "movz", 11: "movn", 12: "syscall",
           13: "break", 15: "sync", 16: "mfhi", 17: "mthi", 18: "mflo", 19: "mtlo", 20: "dsllv", 22: "dsrlv", 23: "dsrav", 24: "mult",
           25: "multu", 26: "div", 27: "divu", 28: "dmult", 29: "dmultu", 30: "ddiv", 31: "ddivu", 32: "add", 33: "addu", 34: "sub",
           35: "subu", 36: "and", 37: "or", 38: "xor", 39: "nor", 42: "slt", 43: "sltu", 44: "dadd", 45: "daddu", 46: "dsub", 47: "dsubu",
           48: "tge", 49: "tgeu", 50: "tlt", 51: "tltu", 52: "teq", 54: "tne", 56: "dsll", 58: "dsrl", 59: "dsra", 60: "dsll32",
           62: "dsrl32", 63: "dsra32"}
REGIMM = {0: "bltz", 1: "bgez", 2: "bltzl", 3: "bgezl", 16: "bltzal", 17: "bgezal", 18: "bltzall", 19: "bgezall"}
OPS = {2: "j", 3: "jal", 4: "beq", 5: "bne", 6: "blez", 7: "bgtz", 8: "addi", 9: "addiu", 10: "slti", 11: "sltiu", 12: "andi", 13: "ori",
       14: "xori", 15: "lui", 20: "beql", 21: "bnel", 22: "blezl", 23: "bgtzl", 24: "daddi", 25: "daddiu", 26: "ldl", 27: "ldr",
       32: "lb", 33: "lh", 34: "lwl", 35: "lw", 36: "lbu", 37: "lhu", 38: "lwr", 39: "lwu", 40: "sb", 41: "sh", 42: "swl", 43: "sw",
       44: "sdl", 45: "sdr", 46: "swr", 47: "cache", 48: "ll", 49: "lwc1", 50: "lwc2", 51: "pref", 52: "lld", 53: "ldc1", 55: "ld",
       56: "sc", 57: "swc1", 60: "scd", 61: "sdc1", 63: "sd"}
BRANCH = {"beq", "bne", "blez", "bgtz", "bltz", "bgez", "beql", "bnel", "blezl", "bgtzl", "bltzl", "bgezl",
          "bltzal", "bgezal", "bltzall", "bgezall"}
LIKELY = {"beql", "bnel", "blezl", "bgtzl", "bltzl", "bgezl", "bltzall", "bgezall"}
LINK = {"bltzal", "bgezal", "bltzall", "bgezall"}
LOAD = {"lb", "lbu", "lh", "lhu", "lw", "lwu", "ld", "lwl", "lwr"}
STORE = {"sb", "sh", "sw", "sd", "swl", "swr"}


def decode(i):
    """(mnemonic, kind). kind: alu, branch, jump, load, store, cp0, fp, sys, bad."""
    if i.op == 0:
        n = SPECIAL.get(i.fn)
    elif i.op == 1:
        n = REGIMM.get(i.rt)
    elif i.op == 16:
        n = {0: "mfc0", 1: "dmfc0", 4: "mtc0", 5: "dmtc0"}.get(i.rs) if i.rs < 16 else {1: "tlbr", 2: "tlbwi", 6: "tlbwr", 8: "tlbp", 24: "eret"}.get(i.fn)
    elif i.op in (17, 18, 19):
        n = "cop%d" % (i.op - 16)
    else:
        n = OPS.get(i.op)
    if n is None:
        return "bad", "bad"
    if n in BRANCH:
        k = "branch"
    elif n in ("j", "jal", "jr", "jalr"):
        k = "jump"
    elif n in LOAD:
        k = "load"
    elif n in STORE:
        k = "store"
    elif n in ("mfc0", "mtc0", "dmfc0", "dmtc0", "cache", "sync", "tlbr", "tlbwi", "tlbwr", "tlbp", "eret", "syscall", "break"):
        k = "cp0"
    elif n.startswith("cop") or n in ("lwc1", "swc1", "ldc1", "sdc1", "lwc2"):
        k = "fp"
    elif n in ("ll", "lld", "sc", "scd", "ldl", "ldr", "sdl", "sdr", "dmult", "dmultu", "ddiv", "ddivu", "dadd", "dsub", "daddi", "tge", "tgeu",
               "tlt", "tltu", "teq", "tne", "pref"):
        k = "unsup"
    else:
        k = "alu"
    return n, k


def R(n):
    return "0u64" if n == 0 else "g.r[%d]" % n


def R32(n):
    return "0u32" if n == 0 else "(g.r[%d] as u32)" % n


def setr(n, expr):
    return "" if n == 0 else "g.r[%d] = %s;" % (n, expr)


def ea(i):
    return "%s.wrapping_add(%#x)" % (R32(i.rs), i.imm & M)


def effect(i, stats):
    """Statements for a non-control instruction, or None when the instruction needs another route."""
    n, rs, rt, rd, sa, imm, u = i.name, i.rs, i.rt, i.rd, i.sa, i.imm, i.uimm
    a, b = R(rs), R(rt)
    a32, b32 = R32(rs), R32(rt)
    sx32 = "sx32"
    if n == "nop" or (n == "sll" and i.w == 0):
        return ""
    t = {
        "addu": setr(rd, "sx32(%s.wrapping_add(%s))" % (a32, b32)), "subu": setr(rd, "sx32(%s.wrapping_sub(%s))" % (a32, b32)),
        "add": setr(rd, "sx32(add_ov(%s, %s))" % (a32, b32)), "sub": setr(rd, "sx32(sub_ov(%s, %s))" % (a32, b32)),
        "and": setr(rd, "%s & %s" % (a, b)), "or": setr(rd, "%s | %s" % (a, b)), "xor": setr(rd, "%s ^ %s" % (a, b)),
        "nor": setr(rd, "!(%s | %s)" % (a, b)),
        "slt": setr(rd, "((%s as i64) < (%s as i64)) as u64" % (a, b)), "sltu": setr(rd, "(%s < %s) as u64" % (a, b)),
        "sll": setr(rd, "sx32(%s << %d)" % (b32, sa)), "srl": setr(rd, "sx32(%s >> %d)" % (b32, sa)),
        "sra": setr(rd, "sx32(((%s as i32) >> %d) as u32)" % (b32, sa)),
        "sllv": setr(rd, "sx32(%s << (%s & 31))" % (b32, a32)), "srlv": setr(rd, "sx32(%s >> (%s & 31))" % (b32, a32)),
        "srav": setr(rd, "sx32(((%s as i32) >> (%s & 31)) as u32)" % (b32, a32)),
        "dsll": setr(rd, "%s << %d" % (b, sa)), "dsrl": setr(rd, "%s >> %d" % (b, sa)), "dsra": setr(rd, "((%s as i64) >> %d) as u64" % (b, sa)),
        "dsll32": setr(rd, "%s << %d" % (b, sa + 32)), "dsrl32": setr(rd, "%s >> %d" % (b, sa + 32)),
        "dsra32": setr(rd, "((%s as i64) >> %d) as u64" % (b, sa + 32)),
        "dsllv": setr(rd, "%s << (%s & 63)" % (b, a)), "dsrlv": setr(rd, "%s >> (%s & 63)" % (b, a)),
        "dsrav": setr(rd, "((%s as i64) >> (%s & 63)) as u64" % (b, a)),
        "daddu": setr(rd, "%s.wrapping_add(%s)" % (a, b)), "dsubu": setr(rd, "%s.wrapping_sub(%s)" % (a, b)),
        "daddiu": setr(rt, "%s.wrapping_add(%#x)" % (a, imm & 0xFFFFFFFFFFFFFFFF)),
        "movz": "if %s == 0 { %s }" % (b, setr(rd, a)) if rd else "", "movn": "if %s != 0 { %s }" % (b, setr(rd, a)) if rd else "",
        "mfhi": setr(rd, "g.hi"), "mflo": setr(rd, "g.lo"), "mthi": "g.hi = %s;" % a, "mtlo": "g.lo = %s;" % a,
        "mult": "{ let p = (%s as i32 as i64) * (%s as i32 as i64); g.lo = sx32(p as u32); g.hi = sx32((p >> 32) as u32); }" % (a32, b32),
        "multu": "{ let p = (%s as u64) * (%s as u64); g.lo = sx32(p as u32); g.hi = sx32((p >> 32) as u32); }" % (a32, b32),
        "div": "{ let (x, y) = (%s as i32, %s as i32); if y != 0 { g.lo = sx32(x.wrapping_div(y) as u32); g.hi = sx32(x.wrapping_rem(y) as u32); } }" % (a32, b32),
        "divu": "{ let (x, y) = (%s, %s); if y != 0 { g.lo = sx32(x / y); g.hi = sx32(x %% y); } }" % (a32, b32),
        "addiu": setr(rt, "sx32(%s.wrapping_add(%#x))" % (a32, imm & M)), "addi": setr(rt, "sx32(add_ov(%s, %#x))" % (a32, imm & M)),
        "slti": setr(rt, "((%s as i64) < %d) as u64" % (a, imm)), "sltiu": setr(rt, "(%s < %#x) as u64" % (a, imm & 0xFFFFFFFFFFFFFFFF)),
        "andi": setr(rt, "%s & %#x" % (a, u)), "ori": setr(rt, "%s | %#x" % (a, u)), "xori": setr(rt, "%s ^ %#x" % (a, u)),
        "lui": setr(rt, "sx32(%#x)" % ((u << 16) & M)),
    }.get(n)
    if t is not None:
        return t
    if n in LOAD:
        e = ea(i)
        load = {"lb": "ld8(%s) as i8 as i64 as u64", "lbu": "ld8(%s) as u64", "lh": "ld16(%s) as i16 as i64 as u64", "lhu": "ld16(%s) as u64",
                "lw": "sx32(ld32(%s))", "lwu": "ld32(%s) as u64", "ld": "ld64(%s)",
                "lwl": "lwl(%s, " + R(rt) + ")", "lwr": "lwr(%s, " + R(rt) + ")"}[n] % e
        return setr(rt, load) if rt else "let _ = %s;" % load
    if n in STORE:
        e = ea(i)
        return {"sb": "st8(%s, %s as u8);", "sh": "st16(%s, %s as u16);", "sw": "st32(%s, %s as u32);", "sd": "st64(%s, %s);",
                "swl": "swl(%s, %s);", "swr": "swr(%s, %s);"}[n] % (e, b)
    if n == "mfc0":
        stats["cp0_asm"] += 1
        return "{ let v: u32; asm!(\"mfc0 {0}, $%d, %d\", out(reg) v, options(nostack)); %s }" % (rd, i.w & 7, setr(rt, "sx32(v)"))
    if n == "mtc0":
        stats["cp0_asm"] += 1
        return "asm!(\"mtc0 {0}, $%d, %d\", in(reg) %s, options(nostack));" % (rd, i.w & 7, R32(rt))
    if n == "cache":
        stats["cp0_asm"] += 1
        return "asm!(\"cache %d, 0({0})\", in(reg) %s, options(nostack));" % (rt, ea(i))
    if n in ("sync", "eret", "tlbr", "tlbwi", "tlbwr", "tlbp"):
        stats["cp0_asm"] += 1
        return "asm!(\"%s\", options(nostack));" % n
    if n in ("syscall", "break"):
        stats["trap"] += 1
        return "asm!(\"%s\", options(nostack));" % n
    return None


def cond_of(i):
    """The Rust condition of a branch (without the likely and link variants' suffixes)."""
    n = i.name
    base = {"bltzal": "bltz", "bgezal": "bgez", "bltzall": "bltz", "bgezall": "bgez", "beql": "beq", "bnel": "bne", "blezl": "blez",
            "bgtzl": "bgtz", "bltzl": "bltz", "bgezl": "bgez"}.get(n, n)
    return {"beq": "%s == %s" % (R(i.rs), R(i.rt)), "bne": "%s != %s" % (R(i.rs), R(i.rt)),
            "blez": "(%s as i64) <= 0" % R(i.rs), "bgtz": "(%s as i64) > 0" % R(i.rs),
            "bltz": "(%s as i64) < 0" % R(i.rs), "bgez": "(%s as i64) >= 0" % R(i.rs)}[base]


def lift_function(fetch, start, size, known, stats, name=None):
    """Rust text of one routine. fetch(addr) -> word; known: start addresses of the other lifted routines (for the call statistics)."""
    end = start + size
    ins = {a: Insn(a, fetch(a)) for a in range(start, end, 4)}
    inside = lambda t: start <= t < end
    # a `bal` into the routine's own body is an inline subroutine: its `jr ra` is a jump, not a return
    inline_link = any((i.name == "jal" and inside(i.target())) or (i.name in LINK and inside(i.btarget())) for i in ins.values()
                      if i.kind in ("branch", "jump"))
    arms, calls = [], set()
    for a in range(start, end, 4):
        i = ins[a]
        stats["insns"] += 1
        stats["kind_" + i.kind] += 1
        body = []
        d = ins.get(a + 4)
        if i.kind in ("branch", "jump"):
            stats["delay_slots"] += 1
            dly = effect(d, stats) if d is not None and d.kind in ("alu", "load", "store", "cp0") else None
            if dly is None:
                stats["branch_in_delay"] += d is not None and d.kind in ("branch", "jump")
                stats["unsupported"] += 1
                arms.append((a, ["unsupported(%#x); // delay slot" % i.w], None))
                continue
            n, after = i.name, a + 8
            if n in ("jr", "jalr"):
                body.append("let t = %s as u32;" % R(i.rs))
                if n == "jalr":
                    body.append(setr(i.rd, "sx32(%#x)" % after))
                body.append(dly)
                if n == "jalr":
                    stats["jalr"] += 1
                    body += ["call(g, t);", "pc = %#x;" % after]
                elif i.rs == 31 and not inline_link:
                    stats["returns"] += 1
                    body.append("return;")
                elif i.rs == 31:
                    stats["returns"] += 1
                    body.append("if t >= %#x && t < %#x { pc = t; continue; } return;" % (start, end))
                else:
                    stats["jr_computed"] += 1
                    body.append("pc = t; continue;")
            elif n in ("j", "jal"):
                t = i.target()
                if n == "jal":
                    body.append(setr(31, "sx32(%#x)" % after))
                body.append(dly)
                if n == "jal" and not inside(t):
                    stats["calls"] += 1
                    stats["calls_to_lifted"] += t in known
                    calls.add(t)
                    body += ["call(g, %#x);" % t, "pc = %#x;" % after]
                elif n == "jal":
                    stats["calls"] += 1
                    body += ["pc = %#x; continue;" % t]
                elif inside(t):
                    stats["branches"] += 1
                    body.append("pc = %#x; continue;" % t)
                else:
                    stats["tail_jumps"] += 1
                    calls.add(t)
                    body += ["call(g, %#x);" % t, "return;"]
            else:
                t = i.btarget()
                likely = n in LIKELY
                stats["branches"] += 1
                stats["likely"] += likely
                body.append("let c = %s;" % cond_of(i))
                if n in LINK:
                    body.append("if c {")
                    body.append(setr(31, "sx32(%#x)" % after))
                    body.append("}")
                if likely:
                    body += ["if c {", dly]
                else:
                    body += [dly, "if c {"]
                if inside(t):
                    body.append("pc = %#x; continue;" % t)
                else:
                    calls.add(t)
                    body.append("call(g, %#x); %s" % (t, "pc = %#x; continue;" % after if n in LINK else "return;"))
                body += ["} else {", "pc = %#x; continue;" % after, "}"]
            arms.append((a, body, "done"))
            continue
        e = effect(i, stats) if i.kind in ("alu", "load", "store", "cp0") else None
        if e is None:
            stats["unsupported"] += 1
            stats["unsupported_" + i.kind] += 1
            body.append("unsupported(%#x); // %s" % (i.w, i.name))
        else:
            body.append(e)
        arms.append((a, body, a + 4))
    out = ["#[allow(unused_mut, unused_variables, unused_assignments, unreachable_code, unused_unsafe)]",
           "pub unsafe fn f_%08x(g: &mut Regs) {" % start, "    let mut pc: u32 = %#x;" % start, "    loop {", "        match pc {"]
    for a, body, nxt in arms:
        out.append("            %#x => {" % a)
        out.extend("                " + b for b in body if b)
        if nxt not in (None, "done"):
            out.append("                pc = %#x;" % nxt)
        out.append("            }")
    out += ["            _ => { call(g, pc); return; }", "        }", "    }", "}"]
    stats["routines"] += 1
    return "\n".join(out), calls


def new_stats():
    return collections.Counter()
