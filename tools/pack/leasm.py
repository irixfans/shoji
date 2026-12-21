#!/usr/bin/env python3
"""Rewrite the `naked_asm!` and `asm!` blocks of a Rust source tree so they run on a little-endian CPU.

usage: leasm.py [--check] [--stats] [--cfg NAME | --cfg feature=NAME]... [--jumps DATA.TXT]... FILE-or-DIR...

SGI's instruction sequences load and store data in big-endian order, and the PROM's memory keeps SGI's layout in either
build (ip35/prom/src/hw.rs). On a little-endian CPU every `lw`, `ld`, `lh`, `lhu`, `lwu`, `sw`, `sd` and `sh` therefore
moves a reversed value. This tool follows each such access with (loads) or precedes it by (stores) a reversal in the scratch
registers `$k0` and `$k1`, which the compiler never allocates and a block that does not name them leaves free. It reverses
nothing that is already the CPU's order or has no order:

- bytes, and stores of `$zero`;
- loads through `$gp` (the global pointer table is stored in the CPU's order, freelink.py);
- doubleword saves and restores of the registers a callee keeps (`$ra`, `$s0` to `$s7`, `$fp`, `$gp`) through `$sp`.

The R10000 has no byte-swap instruction, so the reversal is shifts and masks, in place. A reversal is several instructions, so
a load or store in a branch's delay slot moves before the branch (the slot becomes a `nop`); when the slot's result is a
register the branch reads, or the branch is a likely one, both paths carry a copy. Time is not compared in a little-endian
build (promdiff does not hold it to SGI's instruction count), so the added instructions cost code space and run time, not a failed check.

The rewritten routine is longer than SGI's, so a jump to `fn_01a24 + 1344` (an offset in SGI's layout) becomes a jump to a label the tool puts
before the instruction at that offset (`k1_fn_01a24 + 0x540` becomes `k1_rb_fn_01a24_at_540`, which the linker script aliases), and so does each `jump` target of a data map
(`--jumps`: the vector table's `j` words). An `asm!` block whose memory operand is a `{name}` placeholder is left to its `cfg` pair in the source, unless it asks for `# leasm: swap` (below).

A block with the line `# leasm: swap` is rewritten although its memory operands are `{name}` placeholders, and `# leasm: cpu {f}` names
the placeholders whose memory holds the CPU's order (a cell only the block and its Rust caller touch), which it leaves alone.
A block with the line `# leasm: raw` is left as it is: it reads memory as the cache or the bus holds it (pk_m.rs, the cache walk).
A block it cannot rewrite is reported and left as it is: one with an unaligned or floating-point access, with no two registers to spare,
that builds its text from a macro it does not know, or hoists a slot that reads the link register.
A template line under `#[cfg(...)]` is kept or dropped by the `--cfg` names the build passes (`free_link`, `feature=os-type`), because the
rewrite reads the lines in order; a predicate it cannot evaluate leaves the block as it is.
`--check` only reports. The big-endian build never runs this tool.
"""
import re
import sys
from pathlib import Path

NAMES = ("zero at v0 v1 a0 a1 a2 a3 a4 a5 a6 a7 t0 t1 t2 t3 s0 s1 s2 s3 s4 s5 s6 s7 t8 t9 k0 k1 gp sp fp ra").split()
ALIAS = {"s8": "fp", "t4": "t0", "t5": "t1", "t6": "t2", "t7": "t3"}   # $t4 to $t7 are $12 to $15 in the o32 names SGI's text uses
CALLEE_SAVED = {"ra", "s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7", "fp", "gp"}

LOADS = {"lb", "lbu", "lh", "lhu", "lw", "lwu", "ld", "ll", "lld", "lwl", "lwr", "ldl", "ldr", "lwc1", "ldc1"}
STORES = {"sb", "sh", "sw", "sd", "sc", "scd", "swl", "swr", "sdl", "sdr", "swc1", "sdc1"}
UNSUPPORTED = {"lwl", "lwr", "ldl", "ldr", "swl", "swr", "sdl", "sdr", "lwc1", "ldc1", "swc1", "sdc1"}
LIKELY = {"beql": "bne", "bnel": "beq", "beqzl": "bnez", "bnezl": "beqz", "bgezl": "bltz", "bltzl": "bgez", "bgtzl": "blez", "blezl": "bgtz"}
LINK_BRANCH = {"bal", "bgezal", "bltzal", "bgezall", "bltzall"}
COND = {"beq", "bne", "beqz", "bnez", "bgez", "bgtz", "blez", "bltz", "bgezal", "bltzal", "bc1t", "bc1f"}
BRANCHES = COND | set(LIKELY) | LINK_BRANCH | {"b", "j", "jal", "jr", "jalr", "bgezall", "bltzall", "bc1tl", "bc1fl"}
MEM_RE = re.compile(r"^(.*)\((\$\w+|\{\w+\})\)$")
REG_RE = re.compile(r"\$(\w+)|(\{\w+\})")
PLACEHOLDER = re.compile(r"\{\w+\}")


class Unsupported(Exception):
    pass


def reg(text):
    """The canonical name of `$a0`, `$4`, `$s8`, or None when `text` is not an integer register."""
    if PLACEHOLDER.fullmatch(text.strip()):      # an `asm!` operand: some register of the compiler's choice
        return text.strip()
    m = re.fullmatch(r"\$(\w+)", text.strip())
    if not m:
        return None
    n = m.group(1)
    if n.isdigit():
        return NAMES[int(n)] if int(n) < 32 else None
    n = ALIAS.get(n, n)
    return n if n in NAMES else None


def regs_in(text):
    out = set()
    for m in REG_RE.finditer(text):
        r = reg("$" + m.group(1)) if m.group(1) else m.group(2)
        if r:
            out.add(r)
    return out


class Ins:
    """One instruction line: mnemonic, operands and the line as written."""

    def __init__(self, text):
        self.text = text.strip()
        parts = self.text.split(None, 1)
        self.mn = parts[0]
        self.ops = [o.strip() for o in parts[1].split(",")] if len(parts) > 1 else []

    def mem(self):
        """(rt, offset, base) of a load or store, else None."""
        if self.mn not in LOADS and self.mn not in STORES:
            return None
        m = MEM_RE.match(self.ops[-1]) if len(self.ops) == 2 else None
        if not m:
            raise Unsupported("unreadable memory operand: " + self.text)
        rt, base = reg(self.ops[0]), reg(m.group(2))
        if rt is None or base is None:
            raise Unsupported("memory operand names no integer register: " + self.text)
        return rt, m.group(1).strip(), base


def defs_uses(ins):
    d, u = _defs_uses(ins)
    return d - {"zero"}, u


def _defs_uses(ins):
    """(registers the instruction writes, registers it reads), conservatively: an instruction this does not know
    writes and reads every register it names."""
    mn, ops = ins.mn, ins.ops
    named = regs_in(" ".join(ops))
    if mn in LOADS:
        rt, _, base = ins.mem()
        return {rt}, {base}
    if mn in STORES:
        rt, _, base = ins.mem()
        return set(), {rt, base}
    if mn == "jal":
        return {"ra"}, set()
    if mn == "jalr":
        rs = regs_in(ops[-1])
        return {reg(ops[0])} if len(ops) == 2 else {"ra"}, rs
    if mn in BRANCHES:
        return ({"ra"} if mn in LINK_BRANCH else set()), named
    if mn in {"mtc0", "dmtc0", "mtc1", "dmtc1", "ctc1", "mthi", "mtlo", "teq", "tne", "cache", "sync", "tlbwi", "tlbr", "tlbp", "tlbwr", "eret", "break", "nop"}:
        return set(), named
    if mn in {"mfc0", "dmfc0", "mfc1", "dmfc1", "cfc1", "mflo", "mfhi", "lui", "li", "dla", "la", "move", "neg", "negu", "dneg", "dnegu"}:
        return regs_in(ops[0]), named - regs_in(ops[0])
    if mn in {"mult", "multu", "dmult", "dmultu", "div", "divu", "ddiv", "ddivu"}:
        return set(), named
    if mn in {"movz", "movn"}:
        return regs_in(ops[0]), named
    if ops and reg(ops[0]) is not None and len(ops) >= 2:       # the common three- and two-operand forms: destination first
        return {reg(ops[0])}, regs_in(" ".join(ops[1:]))
    return named, named


def tag(r):
    """The register as an operand: a name gets its `$`, an `asm!` placeholder stays as it is."""
    return r if r.startswith("{") else "$" + r


# `asm!` placeholders (`{f}`) whose memory the block says holds the CPU's order, from its `# leasm: cpu {f}` lines
CPU_BASES = set()


def neutral(ins):
    """True when the access needs no reversal."""
    rt, _, base = ins.mem()
    if base in CPU_BASES:
        return True
    if ins.mn in ("lb", "lbu", "sb"):
        return True
    if base == "gp" and ins.mn in LOADS:
        return True
    if ins.mn in STORES and rt == "zero":
        return True
    if ins.mn in LOADS and rt == "zero":
        return True
    if base == "sp" and ins.mn in ("ld", "sd") and rt in CALLEE_SAVED and _slot(ins) not in BAD_SLOTS:
        return True
    return False


# stack offsets that the block also reaches with a register that is not callee-saved: SGI's code means those as memory
BAD_SLOTS = set()


def _slot(ins):
    return ins.mem()[1]


def needs_reversal(ins):
    if ins.mn in ("lb", "lbu", "sb"):
        return False
    if ins.mn in UNSUPPORTED:
        if ins.mn in STORES or ins.mn in LOADS:
            raise Unsupported(ins.mn + " has no reversal here: " + ins.text)
    if ins.mn not in LOADS and ins.mn not in STORES:
        return False
    return not neutral(ins)


K0, K1 = "$k0", "$k1"


def bswap32(dst, src, tmp):
    """dst = the low word of src reversed, sign-extended; src and tmp distinct from dst."""
    return [f"srl {dst}, {src}, 24", f"srl {tmp}, {src}, 8", f"andi {tmp}, {tmp}, 0xff00", f"or {dst}, {dst}, {tmp}",
            f"andi {tmp}, {src}, 0xff00", f"sll {tmp}, {tmp}, 8", f"or {dst}, {dst}, {tmp}", f"sll {tmp}, {src}, 24", f"or {dst}, {dst}, {tmp}"]


def bswap32_in_place(r, k0=K0, k1=K1):
    """r = its low word reversed, sign-extended, with `k0` and `k1` as temporaries."""
    return [f"srl {k0}, {r}, 24", f"srl {k1}, {r}, 8", f"andi {k1}, {k1}, 0xff00", f"or {k0}, {k0}, {k1}",
            f"andi {k1}, {r}, 0xff00", f"sll {k1}, {k1}, 8", f"or {k0}, {k0}, {k1}", f"sll {r}, {r}, 24", f"or {r}, {r}, {k0}"]


def shift(op, dst, src, n):
    """A left or right shift by n bits (0 to 63), `op` being 'dsll' or 'dsrl'."""
    if n < 32:
        return f"{op} {dst}, {src}, {n}"
    return f"{op}32 {dst}, {src}, {n - 32}"


def bswap64(dst, src, tmp):
    """dst = src reversed; dst, src and tmp are three registers."""
    out = [shift("dsrl", dst, src, 56)]
    for i in range(7):
        if i == 0:
            out.append(f"andi {tmp}, {src}, 0xff")
        else:
            out += [shift("dsrl", tmp, src, 8 * i), f"andi {tmp}, {tmp}, 0xff"]
        if 8 * (7 - i):
            out.append(shift("dsll", tmp, tmp, 8 * (7 - i)))
        out.append(f"or {dst}, {dst}, {tmp}")
    return out


def mn_is_store(ins):
    return ins.mn in STORES


def expand(ins, k0=K0, k1=K1):
    """The lines that do `ins` on a little-endian CPU for a big-endian value, or [ins] when it needs none."""
    if not needs_reversal(ins):
        return [ins.text]
    rt, _, base = ins.mem()
    r = tag(rt)
    if {tag(rt), tag(base) if mn_is_store(ins) else tag(rt)} & {k0, k1}:
        raise Unsupported("a temporary is an operand: " + ins.text)
    mn = ins.mn
    if mn in ("ld", "lld"):
        return [ins.text] + bswap64(k0, r, k1) + [f"move {r}, {k0}"]
    if mn in ("lw", "ll"):
        return [ins.text] + bswap32_in_place(r, k0, k1)
    if mn == "lwu":
        return [ins.text] + bswap32_in_place(r, k0, k1) + [f"dsll32 {r}, {r}, 0", f"dsrl32 {r}, {r}, 0"]
    if mn in ("lhu", "lh"):
        out = [ins.text.replace("lh ", "lhu ", 1) if mn == "lh" else ins.text, f"srl {k0}, {r}, 8", f"andi {r}, {r}, 0xff", f"sll {r}, {r}, 8", f"or {r}, {r}, {k0}"]
        return out + ([f"sll {r}, {r}, 16", f"sra {r}, {r}, 16"] if mn == "lh" else [])
    mem = ins.ops[1]
    if mn == "sd":
        return bswap64(k0, r, k1) + [f"sd {k0}, {mem}"]
    if mn == "sw":
        return bswap32(k0, r, k1) + [f"sw {k0}, {mem}"]
    # the store-conditional's success flag comes back in the register it stored from
    if mn == "scd":
        return bswap64(k0, r, k1) + [f"scd {k0}, {mem}", f"move {r}, {k0}"]
    if mn == "sc":
        return bswap32(k0, r, k1) + [f"sc {k0}, {mem}", f"move {r}, {k0}"]
    if mn == "sh":
        return [f"srl {k0}, {r}, 8", f"andi {k0}, {k0}, 0xff", f"andi {k1}, {r}, 0xff", f"sll {k1}, {k1}, 8", f"or {k0}, {k0}, {k1}", f"sh {k0}, {mem}"]
    raise Unsupported("no reversal for " + ins.text)


HILO = {"mfhi", "mflo", "mthi", "mtlo", "mult", "multu", "dmult", "dmultu", "div", "divu", "ddiv", "ddivu", "madd"}
SCRATCH_CANDIDATES = ("k0", "k1", "at", "v0", "v1", "t0", "t1", "t2", "t3", "t8", "t9", "a4", "a5", "a6", "a7")


ALL = frozenset(NAMES)
SCRATCHY = frozenset({"k0", "k1", "at"})   # carry nothing across a call or a return
RETURN_LIVE = ALL - SCRATCHY               # the PROM's assembly has its own conventions: only these are free
EXIT_LIVE = ALL - {"at"}                   # a jump out of the block, or running off its end
ARGS = frozenset({"a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "sp", "gp"})


def live_after(items):
    """For each line of the block that is an instruction, the registers that may still be read after it runs (a line
    index -> frozenset). A branch to code outside the block or a fall-off at its end leaves everything live; a return
    leaves everything but $k0, $k1 and $at live; a call may read the argument registers and keeps the rest."""
    idx = [n for n, l in enumerate(items) if classify(l) == "ins"]
    ins = {n: Ins(items[n]) for n in idx}
    labels = {}
    for n, l in enumerate(items):
        if classify(l) == "label":
            labels.setdefault(l.strip()[:-1], []).append(n)

    def next_ins(n):
        return next((m for m in idx if m > n), None)

    def target(n, name):
        if name[:-1].isdigit() and name[-1] in "fb":
            cand = [m for m in labels.get(name[:-1], []) if (m > n if name[-1] == "f" else m < n)]
            return next_ins(min(cand) if name[-1] == "f" else max(cand)) if cand else None
        return next_ins(labels[name][0]) if name in labels else None

    # successors of each instruction: (index or None for "everything live", extra kind)
    succ = {}
    for n in idx:
        m = ins[n]
        nx = next_ins(n)
        if m.mn in BRANCHES:
            slot = nx
            after = next_ins(slot) if slot is not None else None
            succ[n] = [(slot, None)]
            if slot is None:
                succ[n] = [(None, None)]
                continue
            if m.mn in ("jr",) and reg(m.ops[0]) == "ra":
                succ[slot] = [("ret", None)]
            elif m.mn in ("jr", "j", "b"):
                t = target(n, m.ops[-1]) if m.mn in ("j", "b") else None
                succ[slot] = [(t, None)]
            elif m.mn in ("jal", "jalr") or m.mn in LINK_BRANCH:
                succ[slot] = [(after, "call")]
            else:
                t = target(n, m.ops[-1])
                succ[slot] = [(t, None), (after, None)]
        elif n not in succ:
            succ[n] = [(nx, None)]
    live_in = {n: set() for n in idx}
    live_out = {n: set() for n in idx}
    changed = True
    while changed:
        changed = False
        for n in reversed(idx):
            out = set()
            for t, kind in succ[n]:
                if t == "ret":
                    out |= RETURN_LIVE
                elif t is None:
                    out |= EXIT_LIVE
                elif kind == "call":
                    out |= (live_in[t] - SCRATCHY) | ARGS
                else:
                    out |= live_in[t]
            d, u = defs_uses(ins[n])
            lin = u | (out - d)
            if out != live_out[n] or lin != live_in[n]:
                live_out[n], live_in[n] = out, lin
                changed = True
    return {n: frozenset(live_out[n]) for n in idx}


class Rewriter:
    """Rewrites the lines of one block; `serial` numbers the labels it adds."""

    def __init__(self, lines, serial):
        self.items = lines
        self.serial = serial
        self.out = []
        self.changed = False
        self.live = None
        BAD_SLOTS.clear()
        for l in lines:
            if classify(l) == "ins":
                m = Ins(l)
                if (m.mn in LOADS or m.mn in STORES) and m.mem()[2] == "sp" and m.mem()[0] not in CALLEE_SAVED:
                    BAD_SLOTS.add(m.mem()[1])
        self.names_k = any(classify(l) == "ins" and regs_in(l) & {"k0", "k1"} for l in lines)
        self.uses_hilo = any(classify(l) == "ins" and Ins(l).mn in HILO for l in lines)

    def pick(self, i, ins):
        """(k0, k1, spilled): the two temporaries for the reversal at items[i]. Outside a block that names $k0 or
        $k1 they are those two. Inside one they are registers that are dead after it, topped up from registers
        parked in HI and LO around the reversal when the block does not use those."""
        if not self.names_k:
            return K0, K1, []
        rt, _, base = ins.mem()
        busy = {rt} if ins.mn in LOADS else {rt, base}
        if self.live is None:
            self.live = live_after(self.items)
        found = [c for c in SCRATCH_CANDIDATES if c not in busy and c not in self.live[i]][:2]
        spilled = []
        if len(found) < 2:
            if self.uses_hilo:
                raise Unsupported("no two dead registers for: " + ins.text)
            spilled = [c for c in SCRATCH_CANDIDATES if c not in (busy | {base}) and c not in found][:2 - len(found)]
        return ("$" + (found + spilled)[0], "$" + (found + spilled)[1], ["$" + c for c in spilled])

    def reverse(self, i, ins):
        try:
            k0, k1, spilled = self.pick(i, ins)
        except Unsupported:
            return self.constant_store(i, ins)
        body = expand(ins, k0, k1)
        if not spilled or body == [ins.text]:
            return body
        park = [f"mtlo {spilled[0]}"] + ([f"mthi {spilled[1]}"] if len(spilled) > 1 else [])
        back = [f"mflo {spilled[0]}"] + ([f"mfhi {spilled[1]}"] if len(spilled) > 1 else [])
        return park + body + back

    def constant_store(self, i, ins):
        """With no register to spare, `ori rt, $zero, N` then `sd rt, off(base)` becomes a load of N reversed then the
        store, when `rt` is dead after the store."""
        rt, _, base = ins.mem()
        prev = self.out[-1].strip() if self.out else ""
        m = re.fullmatch(r"(?:ori|addiu|daddiu) \$%s\s*,\s*\$zero\s*,\s*(0x[0-9a-fA-F]+|\d+)" % rt, prev)
        if ins.mn not in ("sd", "sw") or not m or rt in self.live[i]:
            raise Unsupported("no two dead registers for: " + ins.text)
        n = int(m.group(1), 0)
        if n >= 0x8000 and not prev.startswith("ori"):
            raise Unsupported("an unsigned constant is not a sign-extended immediate: " + ins.text)
        width = 8 if ins.mn == "sd" else 4
        swapped = int.from_bytes(n.to_bytes(width, "big"), "little")
        self.out.pop()
        return [f"{'dli' if width == 8 else 'li'} ${rt}, {swapped:#x}", ins.text]

    def label(self):
        self.serial += 1
        return str(70000 + self.serial)

    def run(self):
        items = self.items
        i = 0
        while i < len(items):
            line = items[i]
            kind = classify(line)
            if kind != "ins":
                self.out.append(line)
                i += 1
                continue
            ins = Ins(line)
            if ins.mn in BRANCHES:
                j = i + 1
                while j < len(items) and classify(items[j]) in ("label", "dir"):
                    j += 1
                if j >= len(items) or classify(items[j]) != "ins":
                    if j >= len(items):     # the slot is the first word of whatever follows the block
                        self.out += items[i:]
                        break
                    raise Unsupported("a branch without a delay slot instruction: " + line)
                slot = Ins(items[j])
                if slot.mn in BRANCHES:
                    raise Unsupported("a branch in a delay slot: " + line)
                if not needs_reversal(slot):
                    self.out += items[i:j + 1]
                elif j == i + 1:
                    self.branch_with_slot(ins, slot)
                    self.changed = True
                else:
                    # the slot is also the target of the labels before it: the branch's path runs a copy first
                    # and skips the one the labels enter
                    if ins.mn in ("jr", "j", "b"):
                        raise Unsupported("a jump over a shared delay slot: " + line)
                    after = self.label()
                    self.branch_with_slot(ins, slot)
                    self.out += [f"j {after}f", "nop"] + items[i + 1:j] + expand(slot) + [after + ":"]
                    self.changed = True
                i = j + 1
                continue
            if ins.mn in LOADS or ins.mn in STORES:
                new = self.reverse(i, ins) if needs_reversal(ins) else [ins.text]
                self.changed |= new != [ins.text]
                self.out += new
            else:
                self.out.append(line)
            i += 1
        return self.out

    def branch_with_slot(self, br, slot):
        mn = br.mn
        slot_lines = expand(slot)
        d, u = defs_uses(slot)
        bd, bu = defs_uses(br)
        if K0[1:] in (bu | bd) or K1[1:] in (bu | bd):
            raise Unsupported("names $k0 or $k1: " + br.text)
        if mn in LINK_BRANCH or mn == "jal" or mn == "jalr":
            if "ra" in u or "ra" in d or (mn == "jalr" and len(br.ops) == 2 and reg(br.ops[0]) in (u | d)):
                raise Unsupported("the slot of a linking branch uses the link register: " + br.text)
        likely = mn in LIKELY or mn in ("bgezall", "bltzall", "bc1tl", "bc1fl")
        if mn in ("bgezall", "bltzall", "bc1tl", "bc1fl"):
            raise Unsupported("a likely linking branch with a delay slot access: " + br.text)
        if likely:
            skip = self.label()
            target = br.ops[-1]
            self.out += [f"{LIKELY[mn]} {', '.join(br.ops[:-1] + [skip + 'f'])}", "nop"]
            self.out += slot_lines + [f"j {target}", "nop", skip + ":"]
            return
        conflict = d & bu
        if not conflict:
            self.out += slot_lines + [br.text, "nop"]
            return
        if mn not in COND:
            raise Unsupported("the slot writes a register the jump reads: " + br.text)
        taken, done = self.label(), self.label()
        target = br.ops[-1]
        self.out += [f"{mn} {', '.join(br.ops[:-1] + [taken + 'f'])}", "nop"]
        self.out += slot_lines + [f"j {done}f", "nop", taken + ":"]
        self.out += expand(slot) + [f"j {target}", "nop", done + ":"]


def classify(line):
    t = line.strip()
    if re.fullmatch(r"[\w.$]+:", t):
        return "label"
    if t.startswith("."):
        return "dir"
    return "ins"


# ---- jumps to an offset in another function ----
# SGI's code reaches into the middle of a routine as `fn_01a24 + 1344`; the rewritten routine is longer, so the offset must name a label.

REF = re.compile(r"(?<!\w)(k1_)?fn_([0-9a-f]{4,6})\s*\+\s*(0x[0-9a-f]+|\d+)\b")
SIZES = {".word": 4, ".long": 4, ".dword": 8, ".quad": 8, ".half": 2, ".short": 2, ".byte": 1}
PSEUDO = {"li", "dli", "la", "dla", "ulw", "usw", "uld", "usd", "ulh", "ush"}
NEEDED = {}      # function (hex digits) -> the offsets other code jumps to
PLACED = set()   # (function, offset) pairs whose label a rewritten block carries


def label_name(fn, off):
    return "rb_fn_%s_at_%x" % (fn, off)


def with_labels(fn, lines):
    """(`lines` with a label before the instruction at each byte offset other code jumps to in function `fn`, those offsets)."""
    want = NEEDED.get(fn)
    if not want:
        return lines, set()
    out, at, left = [], 0, set(want)
    have = {l.strip()[:-1] for l in lines if classify(l) == "label"}
    for l in lines:
        if at in left:
            left.discard(at)
            if label_name(fn, at) not in have:
                out += [".global " + label_name(fn, at), label_name(fn, at) + ":"]
        kind = classify(l)
        if kind == "ins":
            ins = Ins(l)
            if ins.mn == "li" and len(ins.ops) == 2 and re.fullmatch(r"-?(0x[0-9a-f]+|\d+)", ins.ops[1]) and -0x8000 <= int(ins.ops[1], 0) <= 0xffff:
                pass    # one instruction
            elif ins.mn in PSEUDO:
                raise Unsupported("a pseudo-instruction in a block that others jump into by offset: " + l)
            at += 4
        elif kind == "dir":
            word = l.split()[0]
            if word in SIZES:
                at += SIZES[word] * len(l.split(None, 1)[1].split(","))
            elif word not in (".set", ".global", ".globl", ".type", ".size", ".option"):
                raise Unsupported("a directive of unknown size in a block that others jump into by offset: " + l)
        out.append(l)
    if left:
        raise Unsupported("no instruction at offsets %s of fn_%s" % (sorted(left), fn))
    return out, set(want)


def collect_refs(src):
    """Add the `fn_X + N` jumps in the code of `src` to NEEDED."""
    for line in src.split("\n"):
        if line.lstrip().startswith("//"):
            continue
        for m in REF.finditer(line):
            NEEDED.setdefault(m.group(2), set()).add(int(m.group(3), 0))


def collect_jumps(text):
    """Add the targets of a data map's `jump OFFSET fn_X+0xN` lines (the vector table's `j` words) to NEEDED: they must name a label too."""
    for line in text.split("\n"):
        f = line.split()
        m = re.fullmatch(r"fn_([0-9a-f]+)\+0x([0-9a-f]+)", f[2]) if len(f) == 3 and f[0] == "jump" else None
        if m:
            NEEDED.setdefault(m.group(1), set()).add(int(m.group(2), 16))


def replace_refs(src):
    """`src` with each `fn_X + N` whose label a rewritten block carries turned into the label."""
    def one(m):
        fn, off = m.group(2), int(m.group(3), 0)
        return (m.group(1) or "") + label_name(fn, off) if (fn, off) in PLACED else m.group(0)
    return "\n".join(l if l.lstrip().startswith("//") else REF.sub(one, l) for l in src.split("\n"))


# ---- the Rust side ----

def split_args(body):
    """The top-level comma-separated arguments of a macro invocation's body, comments dropped."""
    args, cur, depth, i = [], [], 0, 0
    while i < len(body):
        c = body[i]
        if c == '"':
            j = i + 1
            while body[j] != '"':
                j += 2 if body[j] == "\\" else 1
            cur.append(body[i:j + 1])
            i = j + 1
            continue
        if body.startswith("//", i):
            while i < len(body) and body[i] != "\n":
                i += 1
            continue
        if body.startswith("/*", i):
            i = body.index("*/", i) + 2
            continue
        if c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
        if c == "," and depth == 0:
            args.append("".join(cur).strip())
            cur = []
        else:
            cur.append(c)
        i += 1
    if "".join(cur).strip():
        args.append("".join(cur).strip())
    return args


def literal(s):
    """The text of a string literal."""
    body = re.sub(r"\\\n\s*", "", s[1:-1])       # a backslash at a line's end joins it to the next, dropping that line's indent
    return bytes(body, "utf-8").decode("unicode_escape")


STR = r'"(?:[^"\\]|\\.)*"'
MACROS = {}      # name -> [(parameters, body)] of the `macro_rules!` of the file being rewritten: a parameter is (name, kind) or a literal token


def macro_end(src, i):
    """The index just past the brace group that opens at src[i - 1]."""
    depth = 1
    while depth:
        if src.startswith("//", i):
            i = src.index("\n", i)
            continue
        if src[i] == '"':
            i += 1
            while src[i] != '"':
                i += 2 if src[i] == "\\" else 1
        else:
            depth += {"{": 1, "}": -1}.get(src[i], 0)
        i += 1
    return i


def collect_macros(src):
    """The `macro_rules!` of `src` whose rules take literal, ident or exact-token arguments, as `MACROS` keeps them."""
    MACROS.clear()
    for m in re.finditer(r"macro_rules!\s+(\w+)\s*\{", src):
        end = macro_end(src, m.end())
        text, rules, i = src[m.end():end - 1], [], 0
        while True:
            r = re.compile(r"\s*\(([^)]*)\)\s*=>\s*\{").match(text, i)
            if not r:
                break
            j = macro_end(text, r.end())
            params = []
            for p in (x.strip() for x in r.group(1).split(",") if x.strip()):
                k = re.fullmatch(r"\$(\w+):(literal|ident|expr|tt)", p)
                params.append((k.group(1), k.group(2)) if k else p)
            rules.append((params, text[r.end():j - 1].strip()))
            i = j
            while i < len(text) and (text[i] in "; \n\t" or text.startswith("//", i)):
                i = text.index("\n", i) if text.startswith("//", i) else i + 1
        if rules and i >= len(text.rstrip()):
            MACROS[m.group(1)] = rules


def macro_body(name, parts):
    """The body of the first rule of macro `name` that takes `parts`, with the arguments put in, or None."""
    for params, body in MACROS.get(name, ()):
        if len(params) != len(parts):
            continue
        ok = True
        for p, a in zip(params, parts):
            if isinstance(p, str):
                ok &= a == p
            elif p[1] == "literal":
                ok &= bool(re.fullmatch(STR + r"|-?(?:0x[0-9a-fA-F]+|\d+)", a))
            elif p[1] == "ident":
                ok &= bool(re.fullmatch(r"\w+", a))
        if ok:
            for p, a in zip(params, parts):
                if not isinstance(p, str):
                    body = re.sub(r"\$%s\b" % p[0], lambda _: a, body)
            return body
    return None


def expand_macro(arg):
    """The text a template argument stands for: a string literal, `concat!`, `lines!` or a macro of the file."""
    if re.fullmatch(STR, arg, re.S):
        return literal(arg)
    if re.fullmatch(r"-?(?:0x[0-9a-fA-F]+|\d+)", arg):
        return arg      # an integer literal, which `concat!` writes as it is
    m = re.fullmatch(r"(concat|lines|\w+)!\((.*)\)", arg, re.S)
    if m:
        parts = split_args(m.group(2))
        if m.group(1) == "concat":
            return "".join(expand_macro(p) for p in parts)
        if m.group(1) == "lines":
            return "".join(expand_macro(p) + "\n" for p in parts)
        body = macro_body(m.group(1), parts)
        if body is not None:
            return expand_macro(body)
    raise Unsupported("a template line built by a macro: " + arg[:60])


def template_lines(arg):
    """The asm lines a template argument holds, a label before an instruction on a line of its own."""
    out = []
    for l in expand_macro(arg).split("\n"):
        m = re.match(r"\s*([\w.$]+:)\s*(\S.*)$", l)
        out += [m.group(1), m.group(2)] if m else [l]
    return out


MEMOP = re.compile(r'\b(?:l[bhwd]u?|lwu|ll|lld|s[bhwd]|sc|scd|[ls]w[lr]|[ls]d[lr]|[ls][wd]c1)\s+\$\w+,\s*[^"]*\(\$\w+\)')


def find_invocations(src):
    """(start, end, body start) of each `naked_asm!(...)` and `asm!(...)`, where `end` is just past the closing parenthesis."""
    out = []
    for m in re.finditer(r"\b(?:naked_)?asm!\(", src):
        i, depth = m.end(), 1
        while depth:
            c = src[i]
            if c == '"':
                i += 1
                while src[i] != '"':
                    i += 2 if src[i] == "\\" else 1
            elif src.startswith("//", i):
                i = src.index("\n", i)
                continue
            elif c == "(":
                depth += 1
            elif c == ")":
                depth -= 1
            i += 1
        out.append((m.start(), i, m.end()))
    return out


INVERSE = {"beq": "bne", "bne": "beq", "beqz": "bnez", "bnez": "beqz", "bgez": "bltz", "bltz": "bgez", "bgtz": "blez", "blez": "bgtz"}
LOCAL = re.compile(r"\d+[fb]$")


FUNCTION = re.compile(r"(?:k1_)?fn_[0-9a-f]+")


def far_branches(lines, serial, only=None):
    """`lines` with each branch to a symbol (with `only`, a pattern: to a symbol it matches) turned into a jump: an outlined body is a
    long way from the code it branches back to, a function the free link moves can land far from its callers, and a branch reaches 128 KiB.
    A conditional branch becomes the opposite one over a `j`; its slot runs first."""
    out, i = [], 0
    while i < len(lines):
        ins = Ins(lines[i]) if classify(lines[i]) == "ins" else None
        if ins is not None and ins.mn == "beq" and ins.ops[:2] == ["$zero", "$zero"]:
            ins = Ins("b " + ins.ops[2])        # always taken
        if ins is not None and only is not None and not only.fullmatch(ins.ops[-1] if ins.ops else ""):
            ins = None
        if ins is not None and ins.mn == "bal" and not LOCAL.match(ins.ops[0]):
            out.append("jal " + ins.ops[0])     # the slot stays where it is
            i += 1
            continue
        if ins is None or ins.mn not in COND or LOCAL.match(ins.ops[-1]) or ins.mn in LINK_BRANCH:
            if ins is not None and ins.mn == "b" and not LOCAL.match(ins.ops[0]):
                out.append("j " + ins.ops[0])
            else:
                out.append(lines[i])
            i += 1
            continue
        slot = Ins(lines[i + 1])
        d, _ = defs_uses(slot)
        if slot.mn in BRANCHES or d & defs_uses(ins)[1]:
            raise Unsupported("a far branch whose slot is not independent of it: " + ins.text)
        serial += 1
        skip = str(70000 + serial)
        keep = [] if slot.mn == "nop" else [slot.text]
        out += keep + [f"{INVERSE[ins.mn]} {', '.join(ins.ops[:-1] + [skip + 'f'])}", "nop", f"j {ins.ops[-1]}", "nop", skip + ":"]
        i += 2
    return out, serial


def render(lines, tail):
    text = ",\n".join('        "%s"' % l.replace("\\", "\\\\").replace('"', '\\"') for l in lines)
    if tail:
        text += ",\n" + ",\n".join("        " + t for t in tail)
    return "\n" + text + ",\n    "


CFG = set()      # the cfg names the build passes: "free_link", ("feature", "os-type")


def cfg_true(pred):
    """Whether a `cfg` predicate holds under CFG (target_endian is little: this tool only runs for that build)."""
    pred = pred.strip()
    m = re.fullmatch(r"(not|all|any)\((.*)\)", pred, re.S)
    if m:
        parts, depth, cur = [], 0, ""
        for c in m.group(2):
            depth += c == "("
            depth -= c == ")"
            if c == "," and depth == 0:
                parts.append(cur)
                cur = ""
            else:
                cur += c
        if cur.strip():
            parts.append(cur)
        vals = [cfg_true(x) for x in parts]
        return not vals[0] if m.group(1) == "not" else all(vals) if m.group(1) == "all" else any(vals)
    m = re.fullmatch(r'(\w+)\s*=\s*"([^"]*)"', pred)
    if m:
        if m.group(1) == "target_endian":
            return m.group(2) == "little"
        if m.group(1) == "feature":
            return ("feature", m.group(2)) in CFG
        raise Unsupported("a cfg predicate this tool cannot evaluate: " + pred)
    if pred in ("free_link", "test"):
        return pred in CFG
    raise Unsupported("a cfg predicate this tool cannot evaluate: " + pred)


def apply_cfg(arg):
    """`arg` without its `#[cfg(...)]` attributes, or None when one is false."""
    keep = True
    while arg.startswith("#[cfg("):
        depth, i = 0, 5
        while True:
            depth += arg[i] == "("
            depth -= arg[i] == ")"
            if depth == 0:
                break
            i += 1
        if not arg[i + 1:].startswith("]"):
            raise Unsupported("an attribute this tool cannot read: " + arg[:60])
        keep = cfg_true(arg[6:i]) and keep
        arg = arg[i + 2:].strip()
    return arg if keep else None


def rewrite_block(body, serial, fn=None, inline=False):
    """(new body, serial, outlined body) of one `naked_asm!` body, the new body None when nothing changes; raises Unsupported.
    The outlined body is None unless the block asks for `# leasm: outline` (see below)."""
    args = [a for a in map(apply_cfg, split_args(body)) if a is not None]
    templates, tail = [], []
    for k, a in enumerate(args):
        if re.match(r'("|concat!|crate::|[a-z_0-9]+!)', a) and not tail:
            templates.append(a)
        else:
            tail = args[k:]
            break
    if any(a.startswith('"') for a in tail):
        raise Unsupported("a template after the operands: " + tail[0][:60])
    lines = []
    try:
        for a in templates:
            lines += [x.strip() for x in template_lines(a) if x.strip()]
    except Unsupported:
        if MEMOP.search(body):
            raise
        return None, serial, None
    if "# leasm: raw" in lines:
        return None, serial, None
    if inline and "# leasm: swap" not in lines and any("{" in l and classify(l) == "ins" and Ins(l).mn in LOADS | STORES for l in lines):
        return None, serial, None       # an operand names the register: the source has a `cfg` pair, or the block says `# leasm: swap`
    outline = "# leasm: outline" in lines
    CPU_BASES.clear()
    for l in lines:
        if l.startswith("# leasm: cpu "):
            CPU_BASES.update(l.split()[3:])
    lines = [l for l in lines if not l.startswith("# leasm:")]
    placed = set()
    if fn:
        lines, placed = with_labels(fn, lines)
    rw = Rewriter(lines, serial)
    out = rw.run()
    out, rw.serial = far_branches(out, rw.serial, FUNCTION)
    if not rw.changed and out == lines:
        return None, rw.serial, None
    PLACED.update((fn, off) for off in placed)
    if outline:
        # the function keeps its place in two words and the rewritten body goes where the link puts it
        keep = [l for l in lines if l.startswith(".set")]
        far, serial = far_branches(out, rw.serial)
        return render(keep + ["j rb_fn_%s_le", "nop"], []), serial, render(far, tail)
    return render(out, tail), rw.serial, None


SECTION = re.compile(r'link_section = "\.text\.(?:k1\.)?fn_([0-9a-f]+)"')


def rewrite_source(src):
    """(new source, number of blocks rewritten, [(line, reason)] blocks left alone)."""
    collect_macros(src)
    pieces, last, done, left, serial = [], 0, 0, [], 0
    for start, end, body_at in find_invocations(src):
        body = src[body_at:end - 1]
        inline = not src.startswith("naked_asm!", start) and not src[start:].startswith("naked_asm")
        if inline and 'cfg(target_endian = "big")' in src[max(0, start - 80):start]:
            continue
        names = SECTION.findall(src[max(0, start - 600):start].rpartition("\n}\n")[2])
        try:
            new, serial, outlined = rewrite_block(body, serial, names[-1] if names else None, inline)
        except Unsupported as e:
            left.append((src.count("\n", 0, start) + 1, str(e)))
            continue
        if new is None:
            continue
        pieces += [src[last:body_at]]
        last = end - 1
        done += 1
        if outlined is None:
            pieces.append(new)
            continue
        if not names:
            left.append((src.count("\n", 0, start) + 1, "# leasm: outline needs the function's .text.fn_ section name"))
            pieces.append(render([], []))
            continue
        fn = names[-1]
        close = src.index("\n}", end) + 2
        pieces.append(new.replace("rb_fn_%s_le", "rb_fn_%s_le" % fn))
        pieces.append(src[end - 1:close])
        pieces.append('\n\n#[unsafe(export_name = "rb_fn_%s_le")]\n#[unsafe(link_section = ".text.ovf.fn_%s.le")]\n#[unsafe(naked)]\n'
                      'pub unsafe extern "C" fn le_body_%s() {\n    naked_asm!(%s)\n}' % (fn, fn, fn, outlined))
        last = close
    pieces.append(src[last:])
    return "".join(pieces), done, left


def main(argv):
    check = "--check" in argv
    CFG.clear()
    for i, a in enumerate(argv):
        if a == "--cfg":
            name = argv[i + 1]
            CFG.add(tuple(name.split("=", 1)) if "=" in name else name)
    jumps = [Path(argv[i + 1]) for i, a in enumerate(argv) if a == "--jumps"]
    paths = [a for i, a in enumerate(argv) if not a.startswith("--") and not (i and argv[i - 1] in ("--cfg", "--jumps"))]
    files = []
    for p in paths:
        p = Path(p)
        files += sorted(p.rglob("*.rs")) if p.is_dir() else [p]
    sources = {f: f.read_text() for f in files}
    NEEDED.clear()
    PLACED.clear()
    for src in sources.values():
        collect_refs(src)
    for j in jumps:
        collect_jumps(j.read_text())
    total, bad, results = 0, 0, {}
    for f, src in sources.items():
        if "asm!" not in src:
            results[f] = src
            continue
        new, n, left = rewrite_source(src)
        total += n
        bad += len(left)
        for line, why in left:
            print(f"{f}:{line}: left as SGI's: {why}")
        results[f] = new
    for f, text in results.items():
        text = replace_refs(text)
        if not check and text != sources[f]:
            f.write_text(text)
    print(f"leasm: {total} blocks rewritten, {bad} left alone")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
