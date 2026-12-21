"""Synthetic scenarios for ten O2 routines, one of each kind: leaf, loop, table, calls, device registers. Every input is invented here; SGI's routine supplies the answer.

The strcasecmp pairs and the to_upper characters repeat those of tools/promdiff/scenarios_ip32fw.py, so those two routines are
checked on the same inputs promdiff holds them to.
"""
import random
import struct

from harness import BUF, Scn

R = random.Random(20261220)
ADDR = {"fromBcd": 0x81026610, "log2": 0x81003524, "to_upper": 0x81045FE0, "strcasecmp": 0x81046014, "strncpy": 0x8104735C,
        "in_cksum": 0x810216F0, "ec_mdio_rd": 0x81007518, "read_codec_reg": 0x810017F4, "printenv": 0x8100B350, "xdigit": 0x8103E720}


def cstr(run_mem, a):
    out = b""
    while len(out) < 80:
        b = bytes(run_mem.mu.mem_read(a & 0x1FFFFFFF, 1))
        if b == b"\0":
            break
        out += b
    return out


def all_scenarios():
    S = []
    for v in (0, 1, 9, 0x10, 0x59, 0x99, 0xFF, 0x1A5, 0x1234, 0xFFFF, 0x80000000, 0xFFFFFFFF):
        S.append(Scn("fromBcd.%#x" % v, ADDR["fromBcd"], (v,), note="shift, multiply by ten with shifts and adds, mask to 16 bits"))
    for v in (0, 1, 2, 3, 4, 5, 8, 9, 255, 256, 257, 0x10000, 0x3FFFFFFF, 0x40000000, 0xFFFFFFFF, 0x80000000):
        S.append(Scn("log2.%#x" % v, ADDR["log2"], (v,), note="doubling loop, a signed compare"))
    for c in list(range(0, 256, 5)) + [ord("a"), ord("z"), ord("A"), ord("Z"), ord("{"), ord("`"), 0xE9, 0xFF, 0x7F, 0x100, 0xFFFFFFFF]:
        S.append(Scn("to_upper.%#x" % c, ADDR["to_upper"], (c,), note="two lookups in the character-class table"))
    for c in list(range(0, 256, 3)) + [ord("0"), ord("9"), ord("a"), ord("f"), ord("g"), ord("A"), ord("F"), ord("G"), 0x1FF, 0xFFFFFFFF]:
        S.append(Scn("xdigit.%#x" % c, ADDR["xdigit"], (c,), note="class bits pick digit, hex letter or the failure value"))
    S0 = BUF + 0x400
    for nm, a, b in (("equal", b"Hello", b"Hello"), ("equal-ignoring-case", b"HeLLo World", b"hEllO wORLD"), ("empty", b"", b""), ("first-empty", b"", b"a"),
                     ("second-empty", b"a", b""), ("prefix", b"abc", b"abcd"), ("longer", b"abcd", b"abc"), ("less", b"abc", b"abd"),
                     ("greater", b"Abe", b"abd"), ("high-bytes", b"\xe9a", b"\xc9A"), ("high-bit-order", b"\x80", b"a"), ("symbol-case", b"a[", b"a{")):
        S.append(Scn("strcasecmp." + nm, ADDR["strcasecmp"], (S0, S0 + 0x100), init=[(S0, a + b"\0"), (S0 + 0x100, b + b"\0")],
                     note="signed difference after upper-casing; loop over two strings"))
    for nm, dst_fill, src, n in (("short", 0xAA, b"hello\0", 3), ("exact", 0xAA, b"hello\0", 5), ("with-nul", 0xAA, b"hello\0", 6), ("pads", 0xAA, b"hi\0", 9),
                                 ("zero-count", 0xAA, b"hello\0", 0), ("empty-src", 0xAA, b"\0", 4), ("one", 0xAA, b"xyz\0", 1), ("negative-count", 0xAA, b"hi\0", 0xFFFFFFFF)):
        S.append(Scn("strncpy." + nm, ADDR["strncpy"], (BUF + 0x200, S0, n), init=[(BUF + 0x200, bytes([dst_fill]) * 32), (S0, src)],
                     out=[(BUF + 0x200, 32)], note="byte copy and zero padding, branch-likely loop"))
    # in_cksum(packet, length): stubs for the two sums and printf
    SUM1, SUM2, PRINTF = 0x81040EDC, 0x81040F54, 0x810442DC
    for nm, hdr_len, length, off, s1, s2 in (("equal-even", 20, 20, 0, 0x1234, 0xBEEF), ("short-length", 20, 12, 0, 0, 0), ("long-length", 20, 40, 0, 0x7FFF, 0xFFFF),
                                             ("odd-pointer", 20, 20, 1, 0x1234, 0x8001), ("odd-short", 30, 7, 3, 0xFFFF, 0), ("negative-sum", 20, 20, 2, 0x80000000, 0x1),
                                             ("zero", 0, 0, 0, 0, 0xFFFF)):
        pkt = struct.pack(">h", hdr_len) + bytes(0x12) + struct.pack(">I", off) + bytes(0x40)
        S.append(Scn("in_cksum." + nm, ADDR["in_cksum"], (BUF + 0x800, length), init=[(BUF + 0x800, pkt)], out=[(BUF + 0x800, 0x40)],
                     stubs={SUM1: s1, SUM2: s2, PRINTF: lambda run, a, n: 0}, note="two callees, an argument saved in the frame, 64-bit sign fixes, a warning when the length is clipped"))
    # ec_mdio_rd(mac, reg): the MAC's MDIO registers at 0xBF280000, a wait helper stubbed
    MAC, WAIT = 0xBF280000, 0x81006FD0
    def mdio(pattern):
        def dev(addr, size, n):
            return pattern[min(n, len(pattern) - 1)]
        return dev
    for nm, reg, pat, phy in (("ready", 3, [0x0000_1234], 0x1F), ("one-wait", 5, [0x10000, 0x0000_ABCD], 0x1F), ("three-waits", 0x1F, [0x10001, 0x10002, 0x10003, 0xFFFF], 0x01),
                              ("reg-masked", 0x25, [0x0000_0042], 0x00), ("busy-then-high", 2, [0xFFFF0000, 0x00010000, 0x0000FFFF], 0x10)):
        S.append(Scn("ec_mdio_rd." + nm, ADDR["ec_mdio_rd"], (MAC, reg), dev=mdio(pat), init=[(0x810551E0, bytes([phy]))], stubs={WAIT: 0},
                     note="MMIO: write the address, poll the busy bit through a wait helper, return the status word"))
    # read_codec_reg(reg): the 8-bit register number is read back from the argument home area
    FL, FB, RD, WT = 0x81004D84, 0x81004DAC, 0x81004D70, 0x81006240
    for nm, reg, val in (("zero", 0, 0x0000), ("one", 1, 0x00FF), ("mid", 0x20, 0x1234), ("high-bit", 0xFF, 0x8000), ("masked-arg", 0x1234, 0xFFFF)):
        S.append(Scn("read_codec_reg." + nm, ADDR["read_codec_reg"], (reg,),
                     init=[(0x8105FFF0, struct.pack(">I", 7)), (0x8105FFF4, struct.pack(">I", BUF + 0x1000)), (BUF + 0x1000, bytes(0x400))],
                     out=[(BUF + 0x1000, 0x200)], stubs={FL: 0, FB: 0, WT: 0, RD: (0, val)},
                     note="stub calls and an indexed halfword store/load around them; the callee returns the value in v1"))
    # printenv(name): strcmp twice, a string-table search and a printf
    STRCMP, FIND, PR = 0x81046C34, 0x8103AC18, 0x810442DC
    for nm, c1, c2, found in (("all-first", 0, 5, 0), ("all-second", 4, 0, 0), ("found", 3, 4, BUF + 0x300), ("not-found", 3, 4, 0), ("found-second-zero", 3, 4, 0x80000010)):
        S.append(Scn("printenv." + nm, ADDR["printenv"], (BUF + 0x100,), init=[(BUF + 0x100, b"console\0")],
                     stubs={STRCMP: [c1, c2], FIND: found, PR: 0}, note="calls only: the order of the callees and what each is passed"))
    return S
