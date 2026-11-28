"""A small PE32 reader for boot-check: the host's independent view of what the loader's `pe` module must produce.

Written from the published PE/COFF format only (struct, stdlib): headers, sections, exports (names, ordinals,
forwarders), imports, base relocations, and the mapped image after relocation and import snapping."""
import struct, zlib

U16, U32 = struct.Struct("<H"), struct.Struct("<I")


def u16(b, o):
    return U16.unpack_from(b, o)[0]


def u32(b, o):
    return U32.unpack_from(b, o)[0]


def cstr(b, o):
    return bytes(b[o:b.index(0, o)]).decode("latin-1")


class Pe:
    def __init__(self, data):
        self.raw = data
        if data[:2] != b"MZ":
            raise ValueError("no MZ")
        pe = u32(data, 0x3c)
        if data[pe:pe + 4] != b"PE\0\0":
            raise ValueError("no PE signature")
        self.machine, self.nsec, self.stamp = u16(data, pe + 4), u16(data, pe + 6), u32(data, pe + 8)
        osz, self.chars = u16(data, pe + 20), u16(data, pe + 22)
        o = pe + 24
        if u16(data, o) != 0x10b:
            raise ValueError("not PE32")
        self.entry = u32(data, o + 16)
        self.base = u32(data, o + 28)
        self.sect_align = u32(data, o + 32)
        self.image_size = u32(data, o + 56)
        self.hdr_size = u32(data, o + 60)
        self.dirs = [(u32(data, o + 96 + 8 * i), u32(data, o + 100 + 8 * i)) for i in range(u32(data, o + 92))]
        s = o + osz
        self.sections = []
        for i in range(self.nsec):
            q = s + 40 * i
            vsize, va, rawsz, rawptr = u32(data, q + 8), u32(data, q + 12), u32(data, q + 16), u32(data, q + 20)
            self.sections.append((bytes(data[q:q + 8]).rstrip(b"\0").decode("latin-1"), vsize, va, rawsz, rawptr))

    def dir(self, i):
        return self.dirs[i] if i < len(self.dirs) else (0, 0)

    def rva_off(self, rva):
        """File offset of an RVA, or None past the data of every section."""
        if rva < self.hdr_size:
            return rva
        for _, vsize, va, rawsz, rawptr in self.sections:
            if va <= rva < va + max(vsize, rawsz):
                return rawptr + rva - va if rva - va < rawsz else None
        return None

    def at(self, rva):
        o = self.rva_off(rva)
        if o is None:
            raise ValueError(f"rva {rva:#x} has no file data")
        return o

    def exports(self):
        """(dll name, {name: ordinal}, [rva or forwarder string per ordinal-base slot], base ordinal, named count)."""
        rva, size = self.dir(0)
        if not rva:
            return None
        o = self.at(rva)
        base, nfun, nnam = u32(self.raw, o + 16), u32(self.raw, o + 20), u32(self.raw, o + 24)
        aof, aon, aoo = (self.at(u32(self.raw, o + k)) for k in (28, 32, 36))
        funcs = []
        for i in range(nfun):
            r = u32(self.raw, aof + 4 * i)
            funcs.append(cstr(self.raw, self.at(r)) if r and rva <= r < rva + size else r)
        names = {cstr(self.raw, self.at(u32(self.raw, aon + 4 * i))): u16(self.raw, aoo + 2 * i) for i in range(nnam)}
        return cstr(self.raw, self.at(u32(self.raw, o + 12))), names, funcs, base, nnam

    def imports(self):
        """[(dll, [name or ordinal int per thunk])], in table order."""
        rva, _ = self.dir(1)
        out = []
        if not rva:
            return out
        o = self.at(rva)
        while u32(self.raw, o + 12):
            oft, ft = u32(self.raw, o), u32(self.raw, o + 16)
            t = self.at(oft or ft)
            ents = []
            while u32(self.raw, t):
                v = u32(self.raw, t)
                ents.append(v & 0xffff if v & 0x80000000 else cstr(self.raw, self.at(v) + 2))
                t += 4
            out.append((cstr(self.raw, self.at(u32(self.raw, o + 12))), ents))
            o += 20
        return out

    def import_slots(self):
        """[(dll, name or ordinal, rva of the IAT slot)]."""
        rva, _ = self.dir(1)
        out = []
        if not rva:
            return out
        o = self.at(rva)
        while u32(self.raw, o + 12):
            oft, ft = u32(self.raw, o), u32(self.raw, o + 16)
            t, dll, i = self.at(oft or ft), cstr(self.raw, self.at(u32(self.raw, o + 12))), 0
            while u32(self.raw, t):
                v = u32(self.raw, t)
                out.append((dll, v & 0xffff if v & 0x80000000 else cstr(self.raw, self.at(v) + 2), ft + 4 * i))
                t, i = t + 4, i + 1
            o += 20
        return out

    def relocs(self):
        """[(rva, type)] of every base relocation entry that is not padding."""
        rva, size = self.dir(5)
        out = []
        if not rva:
            return out
        o, end = self.at(rva), self.at(rva) + size
        while o < end:
            page, blk = u32(self.raw, o), u32(self.raw, o + 4)
            for i in range((blk - 8) // 2):
                e = u16(self.raw, o + 8 + 2 * i)
                if e >> 12:
                    out.append((page + (e & 0xfff), e >> 12))
            o += blk
        return out

    def map(self, base, snap=None):
        """The mapped image at `base`: headers and sections copied, zero elsewhere, HIGHLOW relocations applied,
        then `snap(dll, name_or_ordinal)` (an absolute address or None) written into each import slot it resolves."""
        img = bytearray(self.image_size)
        img[:self.hdr_size] = self.raw[:self.hdr_size]
        for _, vsize, va, rawsz, rawptr in self.sections:
            n = min(rawsz, vsize) if vsize else rawsz
            img[va:va + n] = self.raw[rawptr:rawptr + n]
        delta = (base - self.base) & 0xffffffff
        if delta:
            for rva, typ in self.relocs():
                if typ != 3:
                    raise ValueError(f"relocation type {typ}")
                img[rva:rva + 4] = U32.pack((u32(img, rva) + delta) & 0xffffffff)
        if snap:
            for dll, name, slot in self.import_slots():
                a = snap(dll, name)
                if a is not None:
                    img[slot:slot + 4] = U32.pack(a)
        return img


def crc(b):
    return f"{zlib.crc32(bytes(b)):08x}"


def lookup(pe, name, mods, depth=0):
    """Absolute address of export `name` (a string or an ordinal) of the module `pe`, following forwarders into `mods`
    ({lower-case dll name: (Pe, base)}); None if it is not there. `pe`'s base must be in `mods` under its own name."""
    ex = pe.exports()
    if ex is None:
        return None
    _, names, funcs, obase, _ = ex
    idx = names.get(name) if isinstance(name, str) else name - obase
    if idx is None or not 0 <= idx < len(funcs) or funcs[idx] == 0:
        return None
    f = funcs[idx]
    base = next(b for p, b in mods.values() if p is pe)
    if isinstance(f, int):
        return base + f
    dll, _, sym = f.partition(".")
    target = mods.get(dll.lower() + ".dll")
    if target is None or depth > 8:
        return None
    return lookup(target[0], int(sym[1:]) if sym.startswith("#") else sym, mods, depth + 1)
