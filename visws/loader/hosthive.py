"""A small regf registry hive reader for boot-check: the host's independent view of what the loader's `hive` module must read.

Written from the public hive format description (base block, bins, cells, key nodes, value lists; struct only)."""
import struct

BIN = 0x1000


class Hive:
    def __init__(self, data):
        if data[:4] != b"regf":
            raise ValueError("no regf signature")
        self.d = data
        self.seq = struct.unpack_from("<II", data, 4)
        self.root = struct.unpack_from("<I", data, 0x24)[0]

    def cell(self, off):
        return self.d[BIN + off + 4:]

    def nk(self, off):
        c = self.cell(off)
        if c[:2] != b"nk":
            raise ValueError(f"cell {off:#x} is not a key")
        nsub, lst = struct.unpack_from("<II", c, 0x14)[0], struct.unpack_from("<I", c, 0x1c)[0]
        nval, vlst = struct.unpack_from("<II", c, 0x24)
        flags, nlen = struct.unpack_from("<H", c, 2)[0], struct.unpack_from("<H", c, 0x48)[0]
        raw = c[0x4c:0x4c + nlen]
        return raw.decode("latin-1" if flags & 0x20 else "utf-16-le"), nsub, lst, nval, vlst

    def subkeys(self, off):
        """(name, offset) of each subkey in the hive's own order."""
        _, nsub, lst, _, _ = self.nk(off)
        return [(self.nk(o)[0], o) for o in self._list(lst)] if nsub else []

    def _list(self, lst):
        c = self.cell(lst)
        sig, n = c[:2], struct.unpack_from("<H", c, 2)[0]
        if sig in (b"lf", b"lh"):
            return [struct.unpack_from("<I", c, 4 + 8 * i)[0] for i in range(n)]
        if sig == b"li":
            return [struct.unpack_from("<I", c, 4 + 4 * i)[0] for i in range(n)]
        if sig == b"ri":
            return [o for i in range(n) for o in self._list(struct.unpack_from("<I", c, 4 + 4 * i)[0])]
        raise ValueError(f"unknown subkey list {sig!r}")

    def key(self, path, start=None):
        off = self.root if start is None else start
        for part in filter(None, path.split("\\")):
            for name, o in self.subkeys(off):
                if name.lower() == part.lower():
                    off = o
                    break
            else:
                return None
        return off

    def values(self, off):
        """{name: (type, data bytes)}; names are kept in their stored case."""
        _, _, _, nval, vlst = self.nk(off)
        out = {}
        vl = self.cell(vlst) if nval else b""
        for i in range(nval):
            v = self.cell(struct.unpack_from("<I", vl, 4 * i)[0])
            nl, ln, do, ty, fl = struct.unpack_from("<HIIIH", v, 2)
            name = v[0x14:0x14 + nl].decode("latin-1" if fl & 1 else "utf-16-le")
            data = struct.pack("<I", do)[:ln & 0x7fffffff] if ln & 0x80000000 else self.cell(do)[:ln]
            out[name] = (ty, data)
        return out


def sz(v):
    """A REG_SZ or REG_EXPAND_SZ value's text."""
    return v[1].decode("utf-16-le").rstrip("\0")


def dword(v):
    return struct.unpack("<I", v[1][:4])[0]


def multi_sz(v):
    return [s for s in v[1].decode("utf-16-le").split("\0") if s]


def boot_drivers(h, boot_fs="Fastfat"):
    """The Start=0 services of the current control set, plus the file system driver of the boot volume whatever its Start says, in
    the order the boot loader hands them over: by the position of their group in ServiceGroupOrder (unlisted groups last), then
    by their tag's position in the group's GroupOrderList (untagged last), then in the hive's own order. Each row is (key name,
    file path, group, tag position or 0xffffffff, error control, has ImagePath)."""
    cur = dword(h.values(h.key("Select"))["Current"])
    cs = h.key(f"ControlSet{cur:03d}")
    order = [g.lower() for g in multi_sz(h.values(h.key("Control\\ServiceGroupOrder", cs))["List"])]
    gol = h.key("Control\\GroupOrderList", cs)
    tags = {}
    for name, v in (h.values(gol) if gol else {}).items():
        words = struct.unpack(f"<{len(v[1]) // 4}I", v[1][:len(v[1]) // 4 * 4])
        tags[name.lower()] = list(words[1:1 + words[0]])
    rows = []
    for idx, (name, off) in enumerate(h.subkeys(h.key("Services", cs))):
        v = h.values(off)
        is_fs = name.lower() == boot_fs.lower()
        if not is_fs and ("Start" not in v or dword(v["Start"]) != 0):
            continue
        group = sz(v["Group"]) if "Group" in v else ""
        tag = dword(v["Tag"]) if "Tag" in v and not is_fs else None
        pos = tags.get(group.lower(), []).index(tag) + 1 if tag in tags.get(group.lower(), []) else 0xffffffff
        gi = order.index(group.lower()) if group.lower() in order else len(order)
        path = sz(v["ImagePath"]) if "ImagePath" in v else f"System32\\Drivers\\{name}.sys"
        rows.append(((gi, pos, idx), (name, path, group, pos, 3 if is_fs else dword(v["ErrorControl"]) if "ErrorControl" in v else 1, "ImagePath" in v)))
    return [r for _, r in sorted(rows, key=lambda x: x[0])]
