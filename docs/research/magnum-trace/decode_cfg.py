"""Decode GetConfigurationData results (CM_PARTIAL_RESOURCE_LIST) from an arctrace log.
usage: python3 -I decode_cfg.py LOG"""
import re
import struct
import sys

RT = {0: "Null", 1: "Port", 2: "Interrupt", 3: "Memory", 4: "Dma", 5: "DeviceSpecific"}
seen = set()
for line in open(sys.argv[1], errors="replace"):
    m = re.match(r"\d+ GetConfigurationData .*id='([^']*)'.*", line)
    if m:
        ident = m.group(1)
        cls = re.search(r"\{(\w+/\w+)", line).group(1)
        continue
    m = re.match(r"\d+   -> ESUCCESS data\[(\d+)\]=([0-9a-f]+)", line)
    if not m or ident in seen:
        continue
    seen.add(ident)
    b = bytes.fromhex(m.group(2))
    ver, rev, count = struct.unpack_from("<HHI", b)
    out, off = [], 8
    if ver != 1 or rev != 2 or 8 + 16 * count > len(b):
        print("%-20s %-28s raw %d bytes: %s" % (cls, ident, len(b), b.hex()))
        continue
    for _ in range(count):
        t, share, flags = struct.unpack_from("<BBH", b, off)
        u = b[off + 4:off + 16]
        if t in (1, 3):
            lo, hi, ln = struct.unpack("<IIi", u)
            out.append("%s %#x len %#x" % (RT[t], lo | hi << 32, ln))
        elif t == 2:
            lvl, vec, aff = struct.unpack("<III", u)
            out.append("Interrupt level %d vector %#x" % (lvl, vec))
        elif t == 4:
            ch, port, _ = struct.unpack("<III", u)
            out.append("Dma channel %d port %d" % (ch, port))
        elif t == 5:
            size, _, _ = struct.unpack("<III", u)
            out.append("DeviceSpecific %d bytes: %s" % (size, b[off + 16:off + 16 + size].hex()))
            off += size
        else:
            out.append("type %d %s" % (t, u.hex()))
        off += 16
    print("%-20s %-28s v%d.%d | %s" % (cls, ident, ver, rev, "; ".join(out)))
