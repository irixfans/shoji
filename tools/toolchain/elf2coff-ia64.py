#!/usr/bin/env python3
"""Turn an IA-64 ELF relocatable (GCC or rustc_codegen_gcc output, after `ld -r`) into a
Microsoft IA-64 COFF object for the WDK's IA-64 LINK.

Allocated sections merge into .text, .rdata, .sdata, .data and .bss; unwind and debug
sections are dropped. Every reference to a defined symbol becomes a COFF symbol at its
final offset, so ELF addends fold in and the fields stay zero. Microsoft's convention is
kept: `.name` is a function's code, `name` its 16-byte descriptor (code address, gp),
which this tool emits for each global function and each function whose address is taken.
usage: elf2coff-ia64.py in.o out.obj
"""
import struct, sys

MACHINE_IA64 = 0x200
# ELF R_IA64_* -> IMAGE_REL_IA64_*; LDXMOV only marks the ld8.mov the LTOFF22X slot feeds
REL = {0x21: 0x01, 0x22: 0x02, 0x23: 0x03, 0x25: 0x04, 0x27: 0x05, 0x49: 0x06, 0x4a: 0x07,
       0x4b: 0x08, 0x2a: 0x09, 0x32: 0x0A, 0x86: 0x0A, 0x2b: 0x1A, 0x2d: 0x1C}
LDXMOV, FPTR64LSB, LTOFF_FPTR22 = 0x87, 0x47, 0x52
PCREL = (0x49, 0x4a, 0x4b)
DIR64 = 0x05
SKIP = (".IA_64.unwind", ".debug", ".comment", ".note")
ALIGN = {1: 0x100000, 2: 0x200000, 4: 0x300000, 8: 0x400000, 16: 0x500000,
         32: 0x600000, 64: 0x700000}
SCN = {".text": 0x60000020, ".rdata": 0x40000040, ".sdata": 0xC0000040,
       ".data": 0xC0000040, ".bss": 0xC0000080}
ORDER = [".text", ".rdata", ".sdata", ".data", ".bss"]


def kind(name, typ, flags):
    if flags & 4:
        return ".text"
    if name.startswith((".sdata", ".sbss", ".srodata")):
        return ".sdata"
    if typ == 8:
        return ".bss"
    return ".data" if flags & 1 else ".rdata"


def main(src, dst):
    d = bytearray(open(src, "rb").read())
    assert d[:4] == b"\x7fELF" and d[4] == 2 and d[5] == 1, "need ELF64 LE"
    (e_type, e_machine, _, _, _, e_shoff, _, _, _, _, e_shentsize, e_shnum, e_shstrndx) = \
        struct.unpack_from("<HHIQQQIHHHHHH", d, 16)
    assert e_machine == 50 and e_type == 1, "not an IA-64 relocatable"
    # name, type, flags, addr, offset, size, link, info, align, entsize
    sh = [struct.unpack_from("<IIQQQQIIQQ", d, e_shoff + i * e_shentsize) for i in range(e_shnum)]

    def cstr(off):
        return bytes(d[off:d.index(b"\0", off)]).decode()
    names = [cstr(sh[e_shstrndx][4] + s[0]) for s in sh]

    out = {n: bytearray() for n in ORDER}
    bss = 0
    align = {n: 1 for n in ORDER}
    place = {}  # input section index -> (output name, offset)
    for i, s in enumerate(sh):
        _, typ, flags, _, off, size, _, _, al, _ = s
        if not flags & 2 or typ not in (1, 8) or names[i].startswith(SKIP):
            continue
        on = kind(names[i], typ, flags)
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
            buf.extend(d[off:off + size] if typ == 1 else bytes(size))

    si = next(i for i, s in enumerate(sh) if s[1] == 2)
    strtab = sh[sh[si][6]][4]
    elfsyms = []
    for k in range(sh[si][5] // 24):
        n, info, _, shndx, v, _ = struct.unpack_from("<IBBHQQ", d, sh[si][4] + 24 * k)
        elfsyms.append((cstr(strtab + n), v, info, shndx))

    # descriptors go at the end of .rdata; collect the functions that need one first
    fns = {}  # (output section, offset) -> name or None for an anonymous one
    for name, v, info, shndx in elfsyms:
        if (info >> 4) == 1 and (info & 15) == 2 and shndx in place:
            on, base = place[shndx]
            fns[(on, base + v)] = name
    rels = []
    for s in sh:
        if s[1] != 4 or s[7] not in place:
            continue
        on, base = place[s[7]]
        for k in range(s[5] // 24):
            o, info, add = struct.unpack_from("<QQq", d, s[4] + 24 * k)
            rels.append((on, base + o, info >> 32, info & 0xFFFFFFFF, add))
            name, v, _, shndx = elfsyms[info >> 32]
            if (info & 0xFFFFFFFF) in (FPTR64LSB, LTOFF_FPTR22) and shndx in place:
                ton, tbase = place[shndx]
                fns.setdefault((ton, tbase + v + add), None)

    rd = out[".rdata"]
    rd.extend(b"\0" * (-len(rd) % 16))
    align[".rdata"] = max(align[".rdata"], 16)
    desc = {}  # code (section, offset) -> descriptor offset in .rdata
    for key in fns:
        desc[key] = len(rd)
        rd.extend(bytes(16))

    secs = [n for n in ORDER if len(out[n]) or (n == ".bss" and bss)]
    secno = {n: k + 1 for k, n in enumerate(secs)}
    syms, extern, at = [], {}, {}  # COFF symbols: (name, value, section, type, class)

    def external(name, sec, val, typ):
        if name not in extern:
            extern[name] = len(syms)
            syms.append((name, val, sec, typ, 2))
        return extern[name]

    def static_at(on, off):
        if (on, off) not in at:
            at[(on, off)] = len(syms)
            syms.append((f"$L{len(syms)}", off, secno[on], 0, 3))
        return at[(on, off)]

    relocs = {n: [] for n in ORDER}  # (offset, symbol index, type)
    gp = external("_gp", 0, 0, 0)
    code, descsym = {}, {}
    for key, name in fns.items():
        on, off = key
        if name:
            code[key] = external("." + name, secno[on], off, 0x20)
            descsym[key] = external(name, secno[".rdata"], desc[key], 0)
        else:
            code[key] = static_at(on, off)
            descsym[key] = static_at(".rdata", desc[key])
        relocs[".rdata"] += [(desc[key], code[key], DIR64), (desc[key] + 8, gp, DIR64)]
    for name, v, info, shndx in elfsyms:
        if name and (info >> 4) == 1 and shndx in place and (info & 15) != 2:
            on, base = place[shndx]
            external(name, secno[on], base + v, 0)

    for on, o, sym, typ, add in rels:
        if typ == LDXMOV or typ == 0:
            continue
        name, v, info, shndx = elfsyms[sym]
        if typ in (FPTR64LSB, LTOFF_FPTR22):
            assert shndx in place, f"address of undefined function {name!r}"
            ton, tbase = place[shndx]
            idx = descsym[(ton, tbase + v + add)]
            ctyp = DIR64 if typ == FPTR64LSB else 0x0A
        else:
            assert typ in REL, f"unsupported ELF reloc type {typ:#x} at {on}+{o:#x}"
            ctyp = REL[typ]
            if shndx in place:
                ton, tbase = place[shndx]
                key = (ton, tbase + v + add)
                idx = code[key] if key in code and typ in PCREL else static_at(*key)
            else:
                assert shndx == 0 and add == 0, f"unsupported reference to {name!r}"
                idx = external("." + name if typ in PCREL else name, 0, 0,
                               0x20 if typ in PCREL else 0)
        relocs[on].append((o, idx, ctyp))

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
        rel = b"".join(struct.pack("<IIH", *r) for r in sorted(relocs[n]))
        flags = SCN[n] | ALIGN[min(align[n], 64)]
        rawptr = off + len(body) if raw else 0
        relptr = off + len(body) + len(raw) if rel else 0
        heads += struct.pack("<8sIIIIIIHHI", n.encode(), 0, 0, bss if n == ".bss" else len(raw),
                             rawptr, relptr, 0, len(relocs[n]), 0, flags)
        body += raw + rel
    hdr = struct.pack("<HHIIIHH", MACHINE_IA64, len(secs), 0, off + len(body), len(syms), 0, 0)
    open(dst, "wb").write(hdr + heads + body + symtab + strtab_b)


main(*sys.argv[1:3])
