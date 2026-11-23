#!/usr/bin/env python3
"""Wrap a little-endian MIPS32 ELF relocatable (.text only) as a Microsoft MIPS COFF object.

Stand-in for the missing x86-hosted MIPS compiler: clang emits ELF, this makes
the .obj the NT 3.5 LINK32 expects (machine 0x166). Supports one .text section,
global/undefined function symbols and R_MIPS_26 (-> IMAGE_REL_MIPS_JMPADDR).
usage: elf2coff.py in.o out.obj
"""
import struct, sys

MACHINE_R4000 = 0x166
REL_JMPADDR = 0x0003
SCN_TEXT = 0x60500020  # code | exec | read | 16-byte align

def main(src, dst):
    d = open(src, "rb").read()
    assert d[:4] == b"\x7fELF" and d[4] == 1 and d[5] == 1, "need ELF32 LE"
    (e_type, e_machine, _, _, _, e_shoff, _, _, _, _, e_shentsize, e_shnum, e_shstrndx) = \
        struct.unpack_from("<HHIIIIIHHHHHH", d, 16)
    assert e_machine == 8, "not EM_MIPS"
    sh = [struct.unpack_from("<IIIIIIIIII", d, e_shoff + i * e_shentsize) for i in range(e_shnum)]
    def cstr(off):
        return d[off:d.index(b"\0", off)].decode()
    shstr = sh[e_shstrndx][4]
    names = [cstr(shstr + s[0]) for s in sh]
    ti = names.index(".text")
    text = d[sh[ti][4]:sh[ti][4] + sh[ti][5]]
    # ELF symbols
    si = next(i for i, s in enumerate(sh) if s[1] == 2)
    strtab = sh[sh[si][6]][4]
    syms = []
    for k in range(sh[si][5] // 16):
        n, v, sz, info, oth, shndx = struct.unpack_from("<IIIBBH", d, sh[si][4] + 16 * k)
        syms.append((cstr(strtab + n), v, info, shndx))
    # relocations against .text (REL, implicit addends)
    relocs = []
    for i, s in enumerate(sh):
        if s[1] == 9 and s[7] == ti:
            for k in range(s[5] // 8):
                off, info = struct.unpack_from("<II", d, s[4] + 8 * k)
                relocs.append((off, info >> 8, info & 0xff))
    # COFF symbol table: defined globals first, then undefined referenced ones
    out_syms, index = [], {}
    for k, (n, v, info, shndx) in enumerate(syms):
        if n and (info >> 4) == 1 and shndx == ti:
            index[k] = len(out_syms); out_syms.append((n, v, 1, 0x20 if (info & 15) == 2 else 0))
    for off, sym, typ in relocs:
        assert typ == 4, f"unsupported ELF reloc type {typ} (only R_MIPS_26)"
        if sym not in index:
            assert syms[sym][3] == 0, "reloc against local symbol unsupported"
            index[sym] = len(out_syms); out_syms.append((syms[sym][0], 0, 0, 0x20))
    strs = b""
    def symrec(n, v, sec, typ):
        nonlocal strs
        nb = n.encode()
        if len(nb) <= 8:
            nm = nb.ljust(8, b"\0")
        else:
            nm = struct.pack("<II", 0, 4 + len(strs)); strs += nb + b"\0"
        return nm + struct.pack("<IhHBB", v, sec, typ, 2, 0)
    symtab = b"".join(symrec(*s) for s in out_syms)
    strtab_b = struct.pack("<I", 4 + len(strs)) + strs
    reltab = b"".join(struct.pack("<IIH", off, index[sym], REL_JMPADDR) for off, sym, _ in relocs)
    text_off = 20 + 40
    rel_off = text_off + len(text)
    sym_off = rel_off + len(reltab)
    hdr = struct.pack("<HHIIIHH", MACHINE_R4000, 1, 0, sym_off, len(out_syms), 0, 0)
    sec = struct.pack("<8sIIIIIIHHI", b".text", 0, 0, len(text), text_off, rel_off, 0,
                      len(relocs), 0, SCN_TEXT)
    open(dst, "wb").write(hdr + sec + text + reltab + symtab + strtab_b)

main(*sys.argv[1:3])
