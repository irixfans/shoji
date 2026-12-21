"""Tier 0: one Rust statement group per instruction over a `Regs` struct, delay slots folded into their branch, the routine
as `loop { match pc { ... } }`. Memory goes through the accessors in rt/rt.rs, which fix the guest's byte order (big endian
words), so the same text builds for a big- and a little-endian CPU. o32 images only: addresses are 32 bits here."""
import collections

from mips import *

M = 0xFFFFFFFF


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
