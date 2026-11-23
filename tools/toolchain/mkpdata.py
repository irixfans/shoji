#!/usr/bin/env python3
"""usage: mkpdata.py PDATA.obj OBJ...

Writes PDATA.obj, a .pdata section with one entry for every function in the objects that
allocates a stack frame, ready to link with them. The entries are relocated against the
functions' symbols, so the linker fixes the addresses and base relocations. Static
functions are made external first, in place, under unique names. One object holds the whole
table because LINK32 pads each object's contribution.

A function with an exception handler lists itself in a .w2seh section of its object, three
words per record: the function, the handler, the handler data (0 for none), each a symbol
reference. In hand-written assembly only function entries may be symbols in a code section;
local labels (.L) keep a function in one piece.
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))  # -I drops it
import coff  # noqa: E402
import pdata  # noqa: E402


def seh_records(obj):
    """{(section, offset) of a function: (handler symbol index, data symbol index or None)}"""
    out = {}
    for sec in obj.sections:
        if sec.name != '.w2seh':
            continue
        by_off = {off: sym for off, sym, typ in sec.relocs}
        for rec in range(0, sec.size, 12):
            f, h, d = by_off.get(rec), by_off.get(rec + 4), by_off.get(rec + 8)
            if f is None or h is None:
                raise SystemExit("mkpdata: malformed .w2seh record at %d" % rec)
            fs = obj.by_index[f]
            addend = int.from_bytes(sec.data[rec:rec + 4], 'little')
            out[(fs.section, fs.value + addend)] = (h, d)
    return out


def process(n, path):
    """Entries for one object as (function, size, prologue offset, handler, data) with global
    names, offsets relative to the function; rewrites the object so those names exist."""
    raw = open(path, 'rb').read()
    obj = coff.Obj(raw)
    seh = seh_records(obj)
    found = []
    for sym, sec, size in obj.functions():
        e = pdata.entry(sec.data[sym.value:sym.value + size])
        if e is not None:
            found.append((sym, sec, e))
    needed = {}  # symbol index -> global name
    def want(i):
        s = obj.by_index[i]
        needed[i] = s.name if s.sclass == coff.SYM_EXTERNAL else 'w2p%d$%s' % (n, s.name)
        return needed[i]
    entries = []
    for sym, sec, (size, pro) in found:
        h = d = None
        if (sym.section, sym.value) in seh:
            hi, di = seh[(sym.section, sym.value)]
            h, d = want(hi), (want(di) if di is not None else None)
        entries.append((want(sym.idx), size, pro, h, d))
    rename = {i: nm for i, nm in needed.items() if obj.by_index[i].sclass == coff.SYM_STATIC}
    if rename:
        open(path, 'wb').write(coff.promote_and_rename(raw, rename))
    return entries


def main(argv):
    out, paths = argv[0], argv[1:]
    data, relocs, undefined = bytearray(), [], []
    for n, path in enumerate(paths):
        for name, size, pro, h, d in process(n, path):
            base = len(data)
            data += struct.pack('<5I', 0, size, 0, 0, pro)
            relocs += [(base, name, coff.REL_REFWORD), (base + 4, name, coff.REL_REFWORD),
                       (base + 16, name, coff.REL_REFWORD)]
            if h:
                relocs.append((base + 8, h, coff.REL_REFWORD))
            if d:
                relocs.append((base + 12, d, coff.REL_REFWORD))
    flags = coff.SCN_CNT_INITIALIZED_DATA | coff.SCN_MEM_READ | coff.SCN_ALIGN_4
    open(out, 'wb').write(coff.write_object('.pdata', bytes(data), relocs, flags, undefined))
    print('%d functions' % (len(data) // 20), file=sys.stderr)


if __name__ == '__main__':
    main(sys.argv[1:])
