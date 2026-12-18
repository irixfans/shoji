#!/usr/bin/env python3
"""Write one function of the user's Indy PROM image as a Rust `naked_asm!` item that assembles back to the same bytes.

usage: asmgen.py IMAGE FUNCTIONS.txt OFFSET RUST_NAME [--base 0xbfc00000] [--mach mips:4000] [--n64]   (needs mips-linux-gnu-objdump on PATH)
--n64 reads and writes the n64 register names (a4 to a7, t0 to t3) and skips local labels made only of 0 and 1 digits,
which the assembler would read as binary literals; it also decodes as the R10000 (MIPS IV: movz, movn) unless --mach says otherwise.
The IP35 and IP27 PROMs are n64.

Branch and jump targets inside the function become numeric labels, targets at another function's first word become
`fn_<offset>`, and a target inside another function becomes `fn_<start> + n`. Mnemonics are objdump's `no-aliases`
spelling so that `or` and `addu` stay distinct; floating-point words are `.word`, since the soft-float target rejects
them. The output is a starting point: the caller adds the doc comment and checks the bytes against the image.
"""
import re
import subprocess
import sys

COP0 = {"index": 0, "random": 1, "entrylo0": 2, "entrylo1": 3, "context": 4, "pagemask": 5, "wired": 6, "badvaddr": 8,
        "count": 9, "entryhi": 10, "compare": 11, "sr": 12, "cause": 13, "epc": 14, "prid": 15, "config": 16, "lladdr": 17,
        "watchlo": 18, "watchhi": 19, "xcontext": 20, "ecc": 26, "cacheerr": 27, "taglo": 28, "taghi": 29, "errorepc": 30}
REGS = ("zero at v0 v1 a0 a1 a2 a3 t0 t1 t2 t3 t4 t5 t6 t7 s0 s1 s2 s3 s4 s5 s6 s7 t8 t9 k0 k1 gp sp s8 ra").split()
REGS_N64 = ("zero at v0 v1 a0 a1 a2 a3 a4 a5 a6 a7 t0 t1 t2 t3 s0 s1 s2 s3 s4 s5 s6 s7 t8 t9 k0 k1 gp sp s8 ra").split()
BRANCH = {"beq", "bne", "blez", "bgtz", "bltz", "bgez", "bltzal", "bgezal", "beql", "bnel", "blezl", "bgtzl", "bltzl", "bgezl",
          "bltzall", "bgezall", "bc1f", "bc1t", "bc1fl", "bc1tl"}
JUMP = {"j", "jal"}
FP_OPS = {0x11, 0x31, 0x35, 0x39, 0x3D}
# 64-bit arithmetic, loads and stores: the 32-bit register targets (the Indy and Indigo2 PROM's `-gp64`) cannot assemble the shifts
# and adds, and expand `ld` and `sd` into two words, so all are `.word`
DWORD_OPS = {"ld", "sd", "lld", "scd", "ldl", "ldr", "sdl", "sdr", "lwu", "dadd", "daddu", "daddi", "daddiu", "dsub", "dsubu", "dsll", "dsll32", "dsllv", "dsrl", "dsrl32", "dsrlv", "dsra", "dsra32",
             "dsrav", "dmult", "dmultu", "ddiv", "ddivu", "dmfc0", "dmtc0"}


def functions(path):
    out = []
    for line in open(path):
        if line.startswith("#") or not line.strip():
            continue
        off, size, _ = line.split()
        out.append((int(off, 16), int(size, 16)))
    return out


def disassemble(image, base, start, size, mach=None, n64=False):
    mach = mach or ("mips:10000" if n64 else "mips:4000")
    cmd = ["mips-linux-gnu-objdump", "-b", "binary", "-m", mach, "-EB", "-D", "-z", "-M", "no-aliases,gpr-names=64" if n64 else "no-aliases",
           "--adjust-vma=%#x" % base, "--start-address=%#x" % (base + start), "--stop-address=%#x" % (base + start + size), image]
    rows = []
    for line in subprocess.run(cmd, check=True, capture_output=True, text=True).stdout.splitlines():
        m = re.match(r"\s*([0-9a-f]+):\t([0-9a-f]{8}) \t?(.*)", line)
        if m:
            rows.append((int(m.group(1), 16) - base, int(m.group(2), 16), m.group(3).strip()))
    return rows


def operand_text(ops, regs=REGS):
    ops = re.sub(r"\bc0_(\w+)", lambda m: "$%d" % COP0[m.group(1)] if m.group(1) in COP0 else m.group(0), ops)
    ops = re.sub(r"\b(%s)\b" % "|".join(regs), lambda m: "$" + m.group(1), ops)
    return ops.replace("$s8", "$fp").replace(",", ", ")


def render(rows, starts, rust_name, start, n64=False):
    """rows: (offset, word, text). Returns the Rust item's lines."""
    regs = REGS_N64 if n64 else REGS
    lo, hi = rows[0][0], rows[-1][0] + 4
    by_start = sorted(starts)
    targets = {}

    def target(off, base_fn):
        if lo <= off < hi:
            return targets.setdefault(off, len(targets) + 1)
        for s in reversed(by_start):
            if s <= off:
                return "fn_%05x" % s if s == off else "fn_%05x + %d" % (s, off - s)
        raise ValueError("no function for %#x" % off)

    body = []
    for off, word, text in rows:
        parts = text.split(None, 1)
        mn, ops = parts[0], (parts[1] if len(parts) > 1 else "")
        if word >> 26 in FP_OPS or mn.startswith(("bc1", "mfc1", "mtc1", "cfc1", "ctc1", "dmfc1", "dmtc1")) or (not n64 and mn in DWORD_OPS):
            body.append((off, None, ".word 0x%08x # %s" % (word, text.replace("\t", " "))))
        elif mn in BRANCH:
            ops_l = ops.split(",")
            tgt = int(ops_l[-1], 16) & 0xFFFFFFFF
            body.append((off, ("br", mn, ops_l[:-1], tgt), None))
        elif mn in JUMP:
            body.append((off, ("jp", mn, [], int(ops, 16) & 0xFFFFFFFF), None))
        elif mn.startswith("(bad") or mn == ".word" or mn.startswith("0x"):
            body.append((off, None, ".word 0x%08x" % word))
        elif word == 0:
            body.append((off, None, "nop"))
        elif mn in ("dli", "li"):                   # objdump keeps this alias; the assembler wants the real or-immediate
            body.append((off, None, "%s %s, $zero, 0x%x" % ({0x0D: "ori", 0x09: "addiu"}[word >> 26], operand_text(ops.split(",")[0], regs), word & 0xFFFF)))
        else:
            body.append((off, None, ("%s %s" % (mn, operand_text(ops, regs))).strip()))
    # branch targets are flash offsets: the low 29 bits of the address less the window base
    resolved = []
    for off, ins, txt in body:
        if ins is None:
            resolved.append((off, txt))
            continue
        kind, mn, pre, tgt = ins
        toff = tgt & 0x1FFFFFFF
        toff = toff - 0x1FC00000 if toff >= 0x1FC00000 else toff
        resolved.append((off, (kind, mn, [operand_text(p, regs) for p in pre], toff)))
    for off, ins in resolved:
        if isinstance(ins, tuple) and lo <= ins[3] < hi:
            target(ins[3], None)
    # number labels in address order so a forward reference is `Nf` and a backward one `Nb`
    order, n = {}, 0
    for off in sorted(targets):
        n += 1
        while n64 and set(str(n)) <= {"0", "1"}:
            n += 1
        order[off] = n
    lines = ['        ".set noreorder",', '        ".set noat",']
    for off, ins in resolved:
        if off in order:
            lines.append('        "%d:",' % order[off])
        if isinstance(ins, str):
            lines.append('        "%s",' % ins)
            continue
        kind, mn, pre, toff = ins
        if lo <= toff < hi:
            lab = "%d%s" % (order[toff], "f" if toff > off else "b")
            if toff == off:
                lab = "%db" % order[toff]
        else:
            lab = target(toff, None)
        lines.append('        "%s",' % " ".join([mn, ", ".join(pre + [lab])]).replace("  ", " "))
    head = ['#[unsafe(export_name = "rb_fn_%05x")]' % start, '#[unsafe(link_section = ".text.fn_%05x")]' % start, "#[unsafe(naked)]",
            'pub unsafe extern "C" fn %s() {' % rust_name, "    naked_asm!("]
    return head + lines + ["    )", "}"]


def main(argv):
    image, funcs, off, name = argv[1], argv[2], int(argv[3], 0), argv[4]
    base = int(argv[argv.index("--base") + 1], 0) if "--base" in argv else 0xBFC00000
    fl = functions(funcs)
    size = dict(fl)[off]
    mach = argv[argv.index("--mach") + 1] if "--mach" in argv else None
    n64 = "--n64" in argv
    rows = disassemble(image, base, off, size, mach, n64)
    print("\n".join(render(rows, [s for s, _ in fl], name, off, n64)))


if __name__ == "__main__":
    main(sys.argv)
