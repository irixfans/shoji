"""Function symbols from an NT .dbg file (the separate COFF symbol table the NT 4.0 media ship)."""
import struct


def parse(path):
    """(image base, [(name, begin RVA, end RVA)]).

    The symbols carry no sizes: a function runs to the next function symbol in its section,
    or to the end of the section.
    """
    d = open(path, 'rb').read()
    sig, flags, mach, chars, ts, cks, base, size, nsec, enames, ddsize, salign = struct.unpack_from('<HHHHIIIIIIII', d, 0)
    if sig != 0x4944:
        raise ValueError('not a .dbg file')
    sections = []
    for k in range(nsec):
        vsize, va = struct.unpack_from('<II', d, 48 + 40 * k + 8)
        sections.append((va, vsize))
    dirs = 48 + 40 * nsec + enames
    funcs = []
    for k in range(ddsize // 28):
        kind, _, _, ptr = struct.unpack_from('<IIII', d, dirs + 28 * k + 12)
        if kind != 1:  # COFF symbols
            continue
        nsym, lvasym = struct.unpack_from('<II', d, ptr)
        symoff = ptr + lvasym
        strtab = symoff + 18 * nsym
        i = 0
        while i < nsym:
            raw = d[symoff + 18 * i: symoff + 18 * i + 18]
            value, sec, typ, sclass, naux = struct.unpack('<IhHBB', raw[8:])
            if typ == 0x20 and sec > 0:
                if raw[:4] == b'\0\0\0\0':
                    o = struct.unpack('<I', raw[4:8])[0]
                    name = d[strtab + o: d.index(b'\0', strtab + o)].decode()
                else:
                    name = raw[:8].rstrip(b'\0').decode()
                funcs.append((sec, value, name))
            i += 1 + naux
    funcs.sort()
    out = []
    for k, (sec, value, name) in enumerate(funcs):
        va, vsize = sections[sec - 1]
        nxt = funcs[k + 1] if k + 1 < len(funcs) else None
        end = nxt[1] if nxt and nxt[0] == sec else va + vsize
        out.append((name, value, end))
    return base, out
