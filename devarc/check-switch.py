#!/usr/bin/env python3
"""usage: check-switch.py ELF MAP [MAX_STACK]   Checks that ip35_irix_entry, which NT calls after freeing the stage's temporary pages,
reaches only the staged image, the permanent pages 0x82 and 0x83 and a stack of at most MAX_STACK bytes. Calls and code or constant
pointers come from the relocations (--emit-relocs), sized by the link map. The panic handler is the one boundary: it halts while serving."""
import bisect, re, struct, sys

IMG = (0xA0411000, 0xA0450000)
PERM = (0xA0082000, 0xA0084000)
ROOT = "ip35_irix_entry"
BOUNDARY = "rust_begin_unwind"
HI16, LO16, MIPS32, MIPS26 = 5, 6, 2, 4


def elf(path):
    d = open(path, "rb").read()
    shoff = struct.unpack_from("<I", d, 32)[0]
    shentsize, shnum = struct.unpack_from("<HH", d, 46)
    sh = [struct.unpack_from("<IIIIIIIIII", d, shoff + i * shentsize) for i in range(shnum)]
    code = [(s[3], s[4], s[5]) for s in sh if s[1] == 1 and s[2] & 2 and s[3] >= IMG[0] and s[3] < IMG[1]]
    rels = []
    for s in sh:
        if s[1] == 9:
            for i in range(s[5] // 8):
                off, info = struct.unpack_from("<II", d, s[4] + 8 * i)
                rels.append((off, info & 0xFF, info >> 8))
    rels.sort()
    text = [(s[3], s[3] + s[5]) for s in sh if s[2] & 4]

    def word(a):
        for base, fo, size in code:
            if base <= a < base + size:
                return struct.unpack_from("<I", d, fo + a - base)[0]
        return None
    return word, rels, code, text


def linkmap(path):
    """Input sections (start, end, name) and symbols (addr, name), from lld's map."""
    secs, syms = [], []
    for line in open(path):
        m = re.match(r"^\s*([0-9a-f]+)\s+[0-9a-f]+\s+([0-9a-f]+)\s+\d+ (\s*)(\S.*)$", line)
        if not m:
            continue
        addr, size, indent, text = int(m[1], 16), int(m[2], 16), len(m[3]), m[4]
        if indent == 8 and ":(" in text and not text.split(":(")[1].startswith(".rel"):
            secs.append((addr, addr + size, text.split(":(")[1].rstrip(")")))
        elif indent == 16:
            syms.append((addr, text))
    secs.sort()
    syms.sort()
    return secs, syms


def main():
    elf_path, map_path = sys.argv[1], sys.argv[2]
    max_stack = int(sys.argv[3], 0) if len(sys.argv) > 3 else 0x4000
    word, rels, code, text = elf(elf_path)
    secs, syms = linkmap(map_path)
    sec_at = [s[0] for s in secs]
    sym_at = [s[0] for s in syms]

    def node(a):
        """(start, end, name) of the symbol or, with none in its input section, the input section holding a."""
        i = bisect.bisect_right(sec_at, a) - 1
        if i < 0 or not secs[i][0] <= a < secs[i][1]:
            return None
        s0, s1, sname = secs[i]
        j = bisect.bisect_right(sym_at, a) - 1
        if j >= 0 and syms[j][0] >= s0:
            k = j + 1
            while k < len(syms) and syms[k][0] == syms[j][0]:
                k += 1
            return syms[j][0], min(s1, syms[k][0]) if k < len(syms) else s1, syms[j][1]
        return s0, s1, sname

    edges, bad, unread = {}, [], {}
    for n, (off, typ, _) in enumerate(rels):
        src = node(off)
        if src is None:
            continue
        if typ == MIPS26:
            tgt = ((word(off) & 0x3FFFFFF) << 2) | (off & 0xF0000000)
        elif typ == MIPS32:
            tgt = word(off)
        elif typ == HI16:
            lo = next((r for r in rels[n + 1:] if r[1] == LO16 and r[2] == rels[n][2]), None)
            if lo is None:
                unread.setdefault(src[0], []).append(f"HI16 at {off:#x} with no LO16")
                continue
            imm = word(lo[0]) & 0xFFFF
            tgt = ((word(off) & 0xFFFF) << 16) + imm - ((imm & 0x8000) << 1) & 0xFFFFFFFF
        elif typ == LO16:
            continue
        else:
            unread.setdefault(src[0], []).append(f"relocation type {typ} at {off:#x} in {src[2]}")
            continue
        dst = node(tgt)
        if dst is None:
            unread.setdefault(src[0], []).append(f"{src[2]} references {tgt:#x}, in no input section")
            continue
        if tgt != dst[0] and any(a <= tgt < b for a, b in text):
            continue  # a label inside a function (a jump table entry, a local call) is not a call
        edges.setdefault(src[0], set()).add(dst)

    root = node(next((a for a, n in syms if n == ROOT), None) or 0)
    if root is None:
        sys.exit(f"check-switch: no symbol {ROOT} in the map")
    nodes = {root[0]: root}
    todo = [root]
    while todo:
        n = todo.pop()
        if BOUNDARY in n[2]:
            continue
        for d in edges.get(n[0], ()):
            if d[0] not in nodes:
                nodes[d[0]] = d
                todo.append(d)

    for a in nodes:
        bad += unread.get(a, [])
    for s, e, name in sorted(nodes.values()):
        if not (IMG[0] <= s and e <= IMG[1] or PERM[0] <= s and e <= PERM[1]):
            bad.append(f"reached {name} at {s:#x}, outside the staged image and the permanent pages")

    def frame(n):
        total = 0
        for a in range(n[0], n[1], 4):
            w = word(a)
            if w is not None and w >> 16 == 0x27BD and w & 0x8000:
                total += 0x10000 - (w & 0xFFFF)
        return total

    depth, stack = {}, set()

    def deep(n):
        if n[0] in depth:
            return depth[n[0]]
        if n[0] in stack:
            bad.append(f"recursion through {n[2]}")
            return 0
        stack.add(n[0])
        below = max((deep(d) for d in edges.get(n[0], ()) if BOUNDARY not in n[2]), default=0)
        stack.discard(n[0])
        depth[n[0]] = frame(n) + below
        return depth[n[0]]
    peak = deep(root)
    if peak > max_stack:
        bad.append(f"the deepest call chain needs {peak:#x} bytes of stack, over {max_stack:#x}")

    if bad:
        print("check-switch: the way back to IRIX is not closed over permanent memory:", file=sys.stderr)
        for b in sorted(set(bad)):
            print("  " + b, file=sys.stderr)
        sys.exit(1)
    perm = sum(1 for s, e, _ in nodes.values() if PERM[0] <= s < PERM[1])
    print(f"check-switch: ok, {len(nodes)} nodes ({perm} in the permanent pages), stack at most {peak:#x} bytes")


main()
