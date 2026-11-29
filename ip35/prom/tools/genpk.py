#!/usr/bin/env python3
"""Write functions of the user's IP35 PROM payload as Rust `naked_asm!` items that assemble back to the same bytes.

usage: genpk.py PAYLOAD FUNCTIONS.txt OFFSET... [--calls|--listing]   (needs mips-linux-gnu-objdump on PATH)

Prints one item per OFFSET with a placeholder doc comment; the author replaces it. Registers are written with the n64
names the assembler reads (objdump's own names for 8 to 15 are the o32 ones), branch targets inside the function become
numeric labels, a target at another function's first word is `fn_<offset>` and one inside another function is
`fn_<start> + n`. Floating-point words other than the register moves are `.word`, which the soft-float target needs.
`--calls` prints each function's call targets instead, `--listing` the instructions with flash offsets.
"""
import re
import subprocess
import sys

FLASH = 0x1FC00000
N64 = ("zero at v0 v1 a0 a1 a2 a3 a4 a5 a6 a7 t0 t1 t2 t3 s0 s1 s2 s3 s4 s5 s6 s7 t8 t9 k0 k1 gp sp s8 ra").split()
COP0 = {"index": 0, "random": 1, "entrylo0": 2, "entrylo1": 3, "context": 4, "pagemask": 5, "wired": 6, "badvaddr": 8,
        "count": 9, "entryhi": 10, "compare": 11, "sr": 12, "cause": 13, "epc": 14, "prid": 15, "config": 16, "lladdr": 17,
        "watchlo": 18, "watchhi": 19, "xcontext": 20, "ecc": 26, "cacheerr": 27, "taglo": 28, "taghi": 29, "errorepc": 30}
BRANCH = {"beq", "bne", "blez", "bgtz", "bltz", "bgez", "bltzal", "bgezal", "beql", "bnel", "blezl", "bgtzl", "bltzl", "bgezl",
          "bltzall", "bgezall"}
JUMP = {"j", "jal"}
# coprocessor 1 words the soft-float target rejects: everything but the register moves
FP_OPS = {0x11, 0x13, 0x31, 0x35, 0x39, 0x3D}
FP_MOVES = ("mfc1", "dmfc1", "mtc1", "dmtc1", "cfc1", "ctc1")
COP0_FORMS = ("mfc0", "mtc0", "dmfc0", "dmtc0")


def functions(path):
    out = []
    for line in open(path):
        if line.startswith("#") or not line.strip():
            continue
        off, size, _ = line.split()
        out.append((int(off, 16), int(size, 16)))
    return out


def disassemble(image, start, size):
    cmd = ["mips-linux-gnu-objdump", "-b", "binary", "-m", "mips:10000", "-EB", "-D", "-z", "-M", "gpr-names=numeric,no-aliases",
           "--adjust-vma=%#x" % FLASH, "--start-address=%#x" % (FLASH + start), "--stop-address=%#x" % (FLASH + start + size), image]
    rows = []
    for line in subprocess.run(cmd, check=True, capture_output=True, text=True).stdout.splitlines():
        m = re.match(r"\s*([0-9a-f]+):\t([0-9a-f]{8}) \t?(.*)", line)
        if m:
            rows.append((int(m.group(1), 16) - FLASH, int(m.group(2), 16), m.group(3).strip()))
    return rows


def gpr(m):
    return "$" + N64[int(m.group(1))]


def operands(mn, ops):
    """Operand text with numeric general registers written as n64 names; coprocessor 0 and control registers stay numbers."""
    ops = re.sub(r"\bc0_(\w+)", lambda m: "$%d" % COP0[m.group(1)] if m.group(1) in COP0 else m.group(0), ops)
    parts = [p.strip() for p in ops.split(",")]
    keep = 1 if mn in COP0_FORMS + ("cfc1", "ctc1", "cfc2", "ctc2") else None
    out = []
    for i, p in enumerate(parts):
        if keep is not None and i == keep:
            out.append(p)
        else:
            out.append(re.sub(r"\$(\d+)\b", gpr, p))
    return ", ".join(out)


def parse(rows):
    """(offset, word, kind, mnemonic, operand-text, target) per row; target is a flash offset for branches and jumps."""
    out = []
    for off, word, text in rows:
        parts = text.split(None, 1)
        mn, ops = parts[0], (parts[1] if len(parts) > 1 else "")
        if word >> 26 in FP_OPS and mn not in FP_MOVES or mn.startswith("bc1") or mn.startswith("(bad") or mn.startswith(".") or mn.startswith("0x"):
            out.append((off, word, "word", None, None, None))
        elif mn in BRANCH or mn in JUMP:
            head, _, tgt = ops.rpartition(",")
            tgt = int(tgt, 16) & 0xFFFFFFFF
            out.append((off, word, "br" if mn in BRANCH else "jp", mn, operands(mn, head) if head else "", (tgt & 0x1FFFFFFF) - 0x1FC00000))
        elif mn in ("li", "dli"):  # objdump's alias for one real instruction
            real = {0x0D: "ori", 0x09: "addiu", 0x19: "daddiu"}[word >> 26]
            out.append((off, word, "op", real, "%s, $zero, %s" % (operands(mn, ops.split(",")[0]), ops.split(",")[1].strip()), None))
        else:
            out.append((off, word, "op", mn, operands(mn, ops), None))
    return out


def render(parsed, starts, rust_name, start, doc):
    lo, hi = parsed[0][0], parsed[-1][0] + 4
    by_start = sorted(starts)
    inside = sorted({t for _, _, k, _, _, t in parsed if t is not None and lo <= t < hi and k == "br"})
    label = {off: i + 1 for i, off in enumerate(inside)}

    def outside(t):
        for s in reversed(by_start):
            if s <= t:
                return "fn_%05x" % s if s == t else "fn_%05x + %d" % (s, t - s)
        raise ValueError("no function for %#x" % t)

    lines = ['        ".set noreorder",', '        ".set noat",']
    for off, word, kind, mn, ops, tgt in parsed:
        if off in label:
            lines.append('        "%d:",' % label[off])
        if kind == "word":
            lines.append('        ".word 0x%08x",' % word)
        elif kind == "op":
            lines.append('        "%s",' % (("%s %s" % (mn, ops)).strip()))
        else:
            if kind == "br" and lo <= tgt < hi:
                dest = "%d%s" % (label[tgt], "f" if tgt > off else "b")
            else:
                dest = outside(tgt)
            lines.append('        "%s",' % ("%s %s" % (mn, ", ".join(x for x in (ops, dest) if x))))
    head = [doc, '#[unsafe(export_name = "rb_fn_%05x")]' % start, '#[unsafe(link_section = ".text.fn_%05x")]' % start, "#[unsafe(naked)]",
            'pub unsafe extern "C" fn %s() {' % rust_name, "    naked_asm!("]
    return head + lines + ["    )", "}"]


def main(argv):
    image, funcs = argv[1], argv[2]
    offs = [int(a, 0) for a in argv[3:] if not a.startswith("--")]
    fl = functions(funcs)
    size = dict(fl)
    for off in offs:
        parsed = parse(disassemble(image, off, size[off]))
        if "--listing" in argv:
            for o, w, kind, mn, ops, tgt in parsed:
                body = ".word 0x%08x" % w if kind == "word" else ("%s %s" % (mn, ", ".join(x for x in (ops, "%#x" % tgt if tgt is not None else "") if x))).strip()
                print("%05x  %s" % (o, body))
        elif "--calls" in argv:
            calls = sorted({t for _, _, k, _, _, t in parsed if k == "jp"})
            print("%#x %d %s" % (off, size[off] // 4, " ".join("%#x" % c for c in calls)))
        else:
            print("\n".join(render(parsed, [s for s, _ in fl], "fn_%05x_" % off, off, "/// TODO %#x" % off)))
            print()


if __name__ == "__main__":
    main(sys.argv)
