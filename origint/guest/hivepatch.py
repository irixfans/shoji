"""usage: hivepatch.py HIVE KEY VALUE DWORD

Sets an existing inline REG_DWORD in a registry hive without moving anything. hivexsh's setval
rewrites the key and grows the hive by a bin each time.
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


def set_dword(d, key, name, value):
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
            if _u32(d, vk + 4) != 0x80000004 or _u32(d, vk + 12) != 4:
                raise ValueError(f"{name} is not an inline REG_DWORD")
            struct.pack_into("<I", d, vk + 8, value)
            return
    raise KeyError(name)


if __name__ == "__main__":
    path, key, name, value = sys.argv[1:5]
    data = bytearray(open(path, "rb").read())
    set_dword(data, key, name, int(value, 0))
    open(path, "wb").write(data)
