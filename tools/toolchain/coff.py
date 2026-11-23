"""Read and edit Microsoft COFF objects (the MIPS flavour rustc writes).

Only what the build tools need: sections, symbols, relocations, and appending
one section with relocations to an existing object.
"""
import struct

IMAGE_FILE_MACHINE_R4000 = 0x166
SCN_CNT_CODE = 0x20
SCN_CNT_INITIALIZED_DATA = 0x40
SCN_LNK_COMDAT = 0x1000
SCN_ALIGN_1 = 0x100000
SCN_ALIGN_4 = 0x300000
SCN_MEM_READ = 0x40000000
SCN_MEM_EXECUTE = 0x20000000
SYM_EXTERNAL, SYM_STATIC, SYM_WEAK_EXTERNAL = 2, 3, 105
REL_REFWORD = 2


class Section:
    def __init__(self, idx, name, size, flags, data, relocs):
        self.idx, self.name, self.size, self.flags = idx, name, size, flags
        self.data, self.relocs = data, relocs  # relocs: (offset, symidx, type)

    @property
    def is_code(self):
        return bool(self.flags & SCN_CNT_CODE)


class Symbol:
    def __init__(self, idx, name, value, section, typ, sclass, naux):
        self.idx, self.name, self.value = idx, name, value
        self.section, self.type, self.sclass, self.naux = section, typ, sclass, naux


class Obj:
    def __init__(self, raw):
        self.raw = raw
        (self.machine, nsec, self.timestamp, symptr, nsym, optsz,
         self.characteristics) = struct.unpack_from('<HHIIIHH', raw, 0)
        if self.machine != IMAGE_FILE_MACHINE_R4000:
            raise ValueError("not a MIPS COFF object (machine %#x)" % self.machine)
        self.sections = []
        strtab = symptr + 18 * nsym
        self._strtab = strtab
        for i in range(nsec):
            o = 20 + optsz + 40 * i
            name, vsize, vaddr, rsize, rptr, relptr, lnptr, nrel, nln, flags = \
                struct.unpack_from('<8sIIIIIIHHI', raw, o)
            name = self._section_name(name)
            data = raw[rptr:rptr + rsize] if rptr and not flags & 0x80 else b''
            relocs = [struct.unpack_from('<IIH', raw, relptr + 10 * k) for k in range(nrel)]
            self.sections.append(Section(i + 1, name, rsize, flags, data, relocs))
        self.symbols = []
        i = 0
        while i < nsym:
            rec = raw[symptr + 18 * i: symptr + 18 * i + 18]
            value, sec, typ, sclass, naux = struct.unpack('<IhHBB', rec[8:])
            self.symbols.append(Symbol(i, self._symbol_name(rec[:8]), value, sec, typ, sclass, naux))
            i += 1 + naux
        self.nsym = nsym
        self.by_index = {s.idx: s for s in self.symbols}

    def _str(self, off):
        e = self.raw.index(b'\0', self._strtab + off)
        return self.raw[self._strtab + off:e].decode()

    def _section_name(self, raw8):
        if raw8[:1] == b'/':
            return self._str(int(raw8[1:].rstrip(b'\0')))
        return raw8.rstrip(b'\0').decode()

    def _symbol_name(self, raw8):
        if raw8[:4] == b'\0\0\0\0':
            return self._str(struct.unpack('<I', raw8[4:])[0])
        return raw8.rstrip(b'\0').decode()

    def defined(self):
        """External symbols this object defines. A weak external counts: its default is here."""
        return [s for s in self.symbols
                if (s.sclass == SYM_EXTERNAL and s.section > 0) or s.sclass == SYM_WEAK_EXTERNAL]

    def undefined(self):
        return [s for s in self.symbols if s.sclass == SYM_EXTERNAL and s.section == 0 and s.value == 0]

    def functions(self):
        """(symbol, section, size) for every named symbol in a code section; size runs to
        the next symbol in the same section, or the section end."""
        out = []
        for sec in self.sections:
            if not sec.is_code:
                continue
            syms = sorted((s for s in self.symbols
                           if s.section == sec.idx and s.sclass in (SYM_EXTERNAL, SYM_STATIC)
                           and not s.name.startswith('.')), key=lambda s: s.value)
            for k, s in enumerate(syms):
                end = syms[k + 1].value if k + 1 < len(syms) else sec.size
                if end > s.value:
                    out.append((s, sec, end - s.value))
        return out


def promote_and_rename(raw, rename):
    """Return a copy of the object with symbols made external and renamed.

    rename: {symbol index: new name}. A static symbol becomes an external, so another object
    can refer to it. New names go on the end of the string table; indices do not move.
    """
    obj = Obj(raw)
    symptr = struct.unpack_from('<I', raw, 8)[0]
    strtab = symptr + 18 * obj.nsym
    size = struct.unpack_from('<I', raw, strtab)[0]
    out = bytearray(raw)
    extra = bytearray()
    for idx, name in rename.items():
        rec = symptr + 18 * idx
        out[rec:rec + 8] = struct.pack('<II', 0, size + len(extra))
        extra += name.encode() + b'\0'
        if obj.by_index[idx].sclass == SYM_STATIC:
            out[rec + 16] = SYM_EXTERNAL
    struct.pack_into('<I', out, strtab, size + len(extra))
    return bytes(out) + bytes(extra)


def write_object(section_name, data, relocs, flags, undefined):
    """A new object holding one section whose relocations name `undefined` symbols.

    relocs: (offset, symbol name, type).
    """
    names = sorted(set(n for _, n, _ in relocs) | set(undefined))
    index = {n: i for i, n in enumerate(names)}
    strings = bytearray()
    syms = bytearray()
    for n in names:
        if len(n) <= 8:
            nm = n.encode().ljust(8, b'\0')
        else:
            nm = struct.pack('<II', 0, 4 + len(strings))
            strings += n.encode() + b'\0'
        syms += nm + struct.pack('<IhHBB', 0, 0, 0, SYM_EXTERNAL, 0)
    rawptr = 20 + 40
    relptr = rawptr + len(data)
    rel = b''.join(struct.pack('<IIH', off, index[n], t) for off, n, t in relocs)
    symptr = relptr + len(rel)
    hdr = struct.pack('<HHIIIHH', IMAGE_FILE_MACHINE_R4000, 1, 0, symptr, len(names), 0, 0)
    sec = struct.pack('<8sIIIIIIHHI', section_name.encode().ljust(8, b'\0'), 0, 0, len(data), rawptr,
                      relptr if relocs else 0, 0, len(relocs), 0, flags)
    return hdr + sec + data + rel + bytes(syms) + struct.pack('<I', 4 + len(strings)) + bytes(strings)


def normalize(raw):
    """Makes an object something LINK32 2.42 links correctly.

    A weak external counts as undefined to it, so a weak definition (as compiler_builtins'
    are) is never found: it becomes an ordinary external for the symbol it falls back to,
    its aux record zeroed so symbol indices stay put. It also cannot read section names
    kept in the string table (`.text$unlikely`): a name with a `$` group suffix is cut to the
    eight characters that fit in the header, which still sorts it with its group.
    """
    obj = Obj(raw)
    out = bytearray(raw)
    symptr = struct.unpack_from('<I', raw, 8)[0]
    for s in obj.symbols:
        if s.sclass != SYM_WEAK_EXTERNAL:
            continue
        tag = struct.unpack_from('<I', raw, symptr + 18 * (s.idx + 1))[0]
        target = obj.by_index[tag]
        rec = symptr + 18 * s.idx
        out[rec + 8:rec + 18] = struct.pack('<IhHBB', target.value, target.section, 0x20, SYM_EXTERNAL, 1)
        out[rec + 18:rec + 36] = bytes(18)
    for sec in obj.sections:
        if len(sec.name) > 8 and '$' in sec.name:
            out[20 + 40 * (sec.idx - 1):28 + 40 * (sec.idx - 1)] = sec.name[:8].encode()
    return bytes(out)
