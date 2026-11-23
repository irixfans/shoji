"""Format vectors: (fmt, args). Args: ('w', int) 32-bit word; ('d', int) 64-bit; ('s', bytes|None) string pointer;
('t', [(mask, shift, name, sub, vals)]) register-field table. base is the slot parity of the first argument."""


def V(fmt, *args, base=0):
    return dict(fmt=fmt, args=list(args), base=base)


def vectors():
    v = []
    W = lambda x: ('w', x & 0xFFFFFFFF)
    D = lambda x: ('d', x & 0xFFFFFFFFFFFFFFFF)
    S = lambda x: ('s', x)
    for b in (0, 1):
        v += [
            V(b"plain text\n", base=b),
            V(b"%d|%d|%d", W(0), W(-1), W(2147483647), base=b),
            V(b"%d", W(-2147483648), base=b),
            V(b"%u|%u", W(-1), W(4000000000), base=b),
            V(b"%x|%X|%p", W(0xdeadbeef), W(0xCAFE), W(0x81000000), base=b),
            V(b"%#x|%#X|%#o|%#d|%#u", W(255), W(255), W(8), W(5), W(5), base=b),
            V(b"%o|%o", W(0), W(-1), base=b),
            V(b"%5d|%-5d|%05d|%-05d|%5s|%-5s|", W(42), W(42), W(42), W(42), S(b"ab"), S(b"ab"), base=b),
            V(b"%05d|%5d|%-5d", W(-42), W(-42), W(-42), base=b),
            V(b"%08x|%-8x|%8x", W(0xabc), W(0xabc), W(0xabc), base=b),
            V(b"%.3d|%.3s|%.0s|%.s|%3.1s|", W(12345), S(b"abcdef"), S(b"abcdef"), S(b"abcdef"), S(b"abcdef"), base=b),
            V(b"%.3x|%.2u", W(0x12345), W(12345), base=b),
            V(b"%*d|%-*d|%*s", W(6), W(7), W(6), W(7), W(4), S(b"x"), base=b),
            V(b"%*d|%*d", W(-6), W(7), W(0), W(7), base=b),
            V(b"%.*s|%.*d", W(2), S(b"hello"), W(2), W(9999), base=b),
            V(b"%-*.*s|", W(8), W(3), S(b"abcdef"), base=b),
            V(b"%s|%s|%10s|%-10s|", S(None), S(b""), S(None), S(None), base=b),
            V(b"%c%c%c|%3c|%-3c|%c", W(65), W(66), W(67), W(68), W(69), W(0x141), base=b),
            V(b"100%%|%5%|%-5%|%05%", base=b),
            V(b"%ld|%lu|%lx|%lX", W(-5), W(-5), W(255), W(255), base=b),
            V(b"%lld|%llu|%llx|%llX|%llo", D(-5), D(-5), D(0x123456789abcdef0), D(0xfedcba9876543210), D(8), base=b),
            V(b"%lld|%lld", D(-1 << 63), D((1 << 63) - 1), base=b),
            V(b"%#llx|%20lld|%-20llx|%020llu|", D(0xabc), D(-123456789012), D(0xabc), D(1 << 40), base=b),
            V(b"%d %lld %d", W(1), D(2), W(3), base=b),
            V(b"%Lx|%Ld", D(0x1122334455667788), D(-7), base=b),
            V(b"%Ix|%Id", W(0x1234), W(-3), base=b),
            V(b"%w32d|%w32x|%w32u", W(-1), W(255), W(7), base=b),
            V(b"%w|%w3|%w33x", W(1), W(2), W(3), base=b),
            V(b"%q|%y|%z", W(1), W(2), W(3), base=b),
            V(b"%5.2f|%e", W(1), W(2), base=b),
            V(b"%#-8x|%-#8x|%#08x", W(255), W(255), W(255), base=b),
            V(b"%x%x%x%x", W(1), W(2), W(0xa), W(0xff), base=b),
            V(b"%010d|%-010d|%+d|% d", W(-123), W(-123), W(5), W(5), base=b),
            V(b"%-d|%-x|", W(5), W(255), base=b),
            V(b"%b", W(0), S(b"\x10\x01BIT0\x03BIT2\x20TOP\x00"), base=b),
            V(b"%b", W(0x80000005), S(b"\x10\x01BIT0\x03BIT2\x20TOP\x00"), base=b),
            V(b"%b", W(3), S(b"\x08\x01ONE\x02TWO\x03THREE\x00"), base=b),
            V(b"%b", W(0xff), S(b"\x0a\x00"), base=b),
            V(b"%b", W(6), S(b"\x10\x01\x02B\x03C\x00"), base=b),
            V(b"%b|%b", W(1), S(b"\x10\x01X\x00"), W(2), S(b"\x10\x02Y\x00"), base=b),
            V(b"%r", W(0x35), ('t', [(0x7, 0, b"LOW", None, [(0, b"zero"), (5, b"five")]),
                                      (0x30, -4, b"HIGH", b"%d", None),
                                      (0x8, 0, b"FLAG", None, None)]), base=b),
            V(b"%R", W(0), ('t', [(0x1, 0, b"A", None, None)]), base=b),
            V(b"%R", W(0x1), ('t', [(0x1, 0, b"A", None, None), (0x2, 0, b"B", None, None)]), base=b),
            V(b"%r", W(0), ('t', [(0x1, 0, b"A", None, None), (0x2, 0, b"B", None, None)]), base=b),
            V(b"%r", W(0xf3), ('t', [(0xf0, -4, None, b"%x", None), (0x3, 0, b"MODE", None, [(1, b"one"), (2, b"two")]),
                                      (0xc, 0, b"X", b"[%d]", [(4, b"four")])]), base=b),
            V(b"%r", W(0x6), ('t', [(0x6, 1, b"S", None, [(2, b"two"), (4, b"four")])]), base=b),
            V(b"%r|%R", W(0x2), ('t', [(0x3, 0, b"M", None, [(1, b"a")])]), W(0x1), ('t', [(0x3, 0, b"M", None, [(1, b"a")])]), base=b),
            V(b"%llr", D(0x1ffffffff), ('t', [(0xffffffff, 0, b"ALL", b"%x", None)]), base=b),
            V(b"%llR", D(0x5), ('t', [(0x4, 0, b"B2", None, None)]), base=b),
        ]
    return v
