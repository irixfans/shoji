#!/usr/bin/env python3
"""Wrap a little-endian MIPS32 ELF relocatable as a Microsoft MIPS COFF object.

Stand-in for the missing x86-hosted MIPS compiler: clang emits ELF, this makes
the .obj the NT 3.5 LINK32 expects (machine 0x166). Allocated ELF sections are
merged into .text, .rdata, .data and .bss. Handles R_MIPS_26 (JMPADDR),
R_MIPS_32 (REFWORD) and R_MIPS_HI16/LO16 (REFHI + PAIR, REFLO). Every reference
to a defined symbol becomes a COFF symbol at its final section offset, so the
addend is folded in and the instruction or data field is zeroed, as in rustc's
own COFF output.
usage: elf2coff.py in.o out.obj
"""
import struct, sys

MACHINE_R4000 = 0x166
REFWORD, JMPADDR, REFHI, REFLO, PAIR = 2, 3, 4, 5, 0x25
R_MIPS_32, R_MIPS_26, R_MIPS_HI16, R_MIPS_LO16 = 2, 4, 5, 6
SKIP = (".reginfo", ".MIPS.abiflags", ".pdr", ".mdebug")
ALIGN = {1: 0x100000, 2: 0x200000, 4: 0x300000, 8: 0x400000, 16: 0x500000}
# COFF section name -> flags without alignment: code|exec|read, read-only, data, bss
SCN = {".text": 0x60000020, ".rdata": 0x40000040, ".data": 0xC0000040, ".bss": 0xC0000080}
ORDER = [".text", ".rdata", ".data", ".bss"]


def sext16(x):
    return (x & 0xFFFF) - ((x & 0x8000) << 1)


def main(src, dst):
    d = bytearray(open(src, "rb").read())
    assert d[:4] == b"\x7fELF" and d[4] == 1 and d[5] == 1, "need ELF32 LE"
    (_, e_machine, _, _, _, e_shoff, _, _, _, _, e_shentsize, e_shnum, e_shstrndx) = \
        struct.unpack_from("<HHIIIIIHHHHHH", d, 16)
    assert e_machine == 8, "not EM_MIPS"
    # name, type, flags, addr, offset, size, link, info, align, entsize
    sh = [struct.unpack_from("<IIIIIIIIII", d, e_shoff + i * e_shentsize) for i in range(e_shnum)]

    def cstr(off):
        return bytes(d[off:d.index(b"\0", off)]).decode()
    names = [cstr(sh[e_shstrndx][4] + s[0]) for s in sh]

    # place each allocated input section inside one of the four output sections
    out = {n: bytearray() for n in ORDER}
    bss = 0
    align = {n: 1 for n in ORDER}
    place = {}  # input section index -> (output name, offset)
    for i, s in enumerate(sh):
        _, typ, flags, _, off, size, _, _, al, _ = s
        if not flags & 2 or typ not in (1, 8) or names[i].startswith(SKIP):
            continue
        on = ".text" if flags & 4 else (".data" if typ == 1 else ".bss") if flags & 1 else ".rdata"
        al = max(al, 1)
        align[on] = max(align[on], al)
        if on == ".bss":
            bss = -(-bss // al) * al
            place[i] = (on, bss)
            bss += size
        else:
            buf = out[on]
            buf.extend(b"\0" * (-len(buf) % al))
            place[i] = (on, len(buf))
            buf.extend(d[off:off + size])
    secs = [n for n in ORDER if len(out[n]) or (n == ".bss" and bss)]
    secno = {n: k + 1 for k, n in enumerate(secs)}

    si = next(i for i, s in enumerate(sh) if s[1] == 2)
    strtab = sh[sh[si][6]][4]
    elfsyms = []
    for k in range(sh[si][5] // 16):
        n, v, sz, info, oth, shndx = struct.unpack_from("<IIIBBH", d, sh[si][4] + 16 * k)
        elfsyms.append((cstr(strtab + n), v, info, shndx))

    syms, extern, at = [], {}, {}  # COFF symbols: (name, value, section, type, class)

    def external(name, sec, val, typ):
        if name not in extern:
            extern[name] = len(syms)
            syms.append((name, val, sec, typ, 2))
        return extern[name]

    def static_at(on, off):
        if (on, off) not in at:
            at[(on, off)] = len(syms)
            syms.append((f".L{len(syms)}", off, secno[on], 0, 3))
        return at[(on, off)]

    # global definitions first, so the symbol table lists them before the references
    for name, v, info, shndx in elfsyms:
        if name and (info >> 4) == 1 and shndx in place:
            on, base = place[shndx]
            external(name, secno[on], base + v, 0x20 if (info & 15) == 2 else 0)

    relocs = {n: [] for n in ORDER}  # (offset, symbol index, type)
    for s in sh:
        if s[1] != 9 or s[7] not in place:
            continue
        on, base = place[s[7]]
        buf = out[on]
        rl = [struct.unpack_from("<II", d, s[4] + 8 * k) for k in range(s[5] // 8)]
        rl = [(base + o, i >> 8, i & 0xFF) for o, i in rl]
        paired = {}  # LO16 offset -> combined addend of its HI16
        for n, (o, sym, typ) in enumerate(rl):
            if typ == 0:
                continue
            assert typ in (R_MIPS_32, R_MIPS_26, R_MIPS_HI16, R_MIPS_LO16), \
                f"unsupported ELF reloc type {typ}"
            name, v, info, shndx = elfsyms[sym]
            insn = struct.unpack_from("<I", buf, o)[0]
            if typ == R_MIPS_HI16:
                # the addend is split across the lui and the next LO16 on the same symbol
                lo = next((x for x in rl[n + 1:] if x[2] == R_MIPS_LO16 and x[1] == sym), None)
                low = sext16(struct.unpack_from("<I", buf, lo[0])[0]) if lo else 0
                add = ((insn & 0xFFFF) << 16) + low
                if lo:
                    paired[lo[0]] = add
            elif typ == R_MIPS_LO16:
                add = paired.get(o, sext16(insn))
            elif typ == R_MIPS_26:
                add = (insn & 0x3FFFFFF) << 2
            else:
                add = insn
            if shndx in place:
                ton, tbase = place[shndx]
                idx = static_at(ton, tbase + v + add)
            else:
                assert shndx == 0 and add == 0, f"unsupported reference to {name!r}"
                idx = external(name, 0, 0, 0x20 if typ == R_MIPS_26 else 0)
            keep = insn & (0xFFFF0000 if typ in (R_MIPS_HI16, R_MIPS_LO16) else
                           0xFC000000 if typ == R_MIPS_26 else 0)
            struct.pack_into("<I", buf, o, keep)
            if typ == R_MIPS_HI16:
                relocs[on] += [(o, idx, REFHI), (o, 0, PAIR)]
            else:
                relocs[on].append((o, idx, {R_MIPS_LO16: REFLO, R_MIPS_26: JMPADDR}.get(typ, REFWORD)))

    strs = b""

    def symrec(name, val, sec, typ, cls):
        nonlocal strs
        nb = name.encode()
        if len(nb) <= 8:
            nm = nb.ljust(8, b"\0")
        else:
            nm = struct.pack("<II", 0, 4 + len(strs))
            strs += nb + b"\0"
        return nm + struct.pack("<IhHBB", val, sec, typ, cls, 0)
    symtab = b"".join(symrec(*s) for s in syms)
    strtab_b = struct.pack("<I", 4 + len(strs)) + strs

    off = 20 + 40 * len(secs)
    heads, body = b"", b""
    for n in secs:
        raw = bytes(out[n])
        rel = b"".join(struct.pack("<IIH", *r) for r in relocs[n])
        flags = SCN[n] | ALIGN[min(align[n], 16)]
        rawptr = off + len(body) if raw else 0
        relptr = off + len(body) + len(raw) if rel else 0
        heads += struct.pack("<8sIIIIIIHHI", n.encode(), 0, 0, bss if n == ".bss" else len(raw),
                             rawptr, relptr, 0, len(relocs[n]), 0, flags)
        body += raw + rel
    hdr = struct.pack("<HHIIIHH", MACHINE_R4000, len(secs), 0, off + len(body), len(syms), 0, 0)
    open(dst, "wb").write(hdr + heads + body + symtab + strtab_b)


main(*sys.argv[1:3])
