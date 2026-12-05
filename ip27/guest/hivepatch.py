"""usage: hivepatch.py HIVE KEY VALUE DWORD|hex:BYTES

Sets an existing inline REG_DWORD (or, with hex:, the one to four bytes of an existing inline REG_BINARY) in a registry
hive without moving anything. hivexsh's setval rewrites the key and grows the hive by a bin each time.
"""
import struct
import sys

HBIN = 0x1000  # cell offsets are relative to the first hbin


def _u32(d, o):
    return struct.unpack_from("<I", d, o)[0]


def _u16(d, o):
    return struct.unpack_from("<H", d, o)[0]


def _children(d, nk):
    def walk(lst, out):
        c = HBIN + lst + 4
        sig, n = bytes(d[c:c + 2]), _u16(d, c + 2)
        if sig in (b"lf", b"lh"):
            out += [_u32(d, c + 4 + 8 * i) for i in range(n)]
        elif sig == b"li":
            out += [_u32(d, c + 4 + 4 * i) for i in range(n)]
        elif sig == b"ri":
            for i in range(n):
                walk(_u32(d, c + 4 + 4 * i), out)
        else:
            raise ValueError(f"subkey list {sig!r}")
        return out
    return walk(_u32(d, nk + 28), []) if _u32(d, nk + 20) else []


def lh_to_lf(d):
    """Rewrites every "lh" subkey list as the "lf" list NT 4 reads (hivex writes lh, from NT 5): the cells keep their size."""
    off, end = 0, _u32(d, 0x28)
    while off < end:
        size, c = _u32(d, HBIN + off + 8), HBIN + off + 0x20
        while c < HBIN + off + size:
            cell = struct.unpack_from("<i", d, c)[0]
            if cell < 0 and bytes(d[c + 4:c + 6]) == b"lh":
                d[c + 4:c + 6] = b"lf"
                for i in range(_u16(d, c + 6)):
                    e = c + 8 + 8 * i
                    nk = HBIN + _u32(d, e) + 4
                    if not _u16(d, nk + 2) & 0x20:
                        raise ValueError("a key name that is not ASCII")
                    d[e + 4:e + 8] = bytes(d[nk + 76:nk + 76 + min(4, _u16(d, nk + 72))]).ljust(4, b"\0")
            c += abs(cell)
        off += size


def _value_cell(d, key, name):
    nk = HBIN + _u32(d, 0x24) + 4
    for part in key.strip("\\").split("\\"):
        for off in _children(d, nk):
            c = HBIN + off + 4
            if bytes(d[c + 76:c + 76 + _u16(d, c + 72)]).decode("latin1").lower() == part.lower():
                nk = c
                break
        else:
            raise KeyError(part)
    vals = HBIN + _u32(d, nk + 40) + 4
    for i in range(_u32(d, nk + 36)):
        vk = HBIN + _u32(d, vals + 4 * i) + 4
        if bytes(d[vk + 20:vk + 20 + _u16(d, vk + 2)]).decode("latin1").lower() == name.lower():
            return vk
    raise KeyError(name)


def set_dword(d, key, name, value):
    vk = _value_cell(d, key, name)
    if _u32(d, vk + 4) != 0x80000004 or _u32(d, vk + 12) != 4:
        raise ValueError(f"{name} is not an inline REG_DWORD")
    struct.pack_into("<I", d, vk + 8, value)


def set_binary(d, key, name, data):
    vk = _value_cell(d, key, name)
    if _u32(d, vk + 4) != 0x80000000 | len(data) or _u32(d, vk + 12) != 3 or not 0 < len(data) <= 4:
        raise ValueError(f"{name} is not an inline REG_BINARY of {len(data)} bytes")
    d[vk + 8:vk + 8 + len(data)] = data


if __name__ == "__main__":
    path, key, name, value = sys.argv[1:5]
    data = bytearray(open(path, "rb").read())
    if value.startswith("hex:"):
        set_binary(data, key, name, bytes.fromhex(value[4:]))
    else:
        set_dword(data, key, name, int(value, 0))
    open(path, "wb").write(data)
