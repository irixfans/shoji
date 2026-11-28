"""Record SGI's password scrambling (0x81025cf8) and stored-password format check (0x81025a4c) under
Unicorn. Writes tests/password_stock.txt, which the password_scramble unit tests replay.

    tools/re-run --workspace DIR python3 rec/password.py > password_stock.txt
"""
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from uc import load_flat

SCRAMBLE = 0x81025CF8
FORMAT = 0x81025A4C
IN = 0x80600000
OUT = 0x80601000


def main():
    texts = ["a", "abc", "password", "toolongpassword", "A1!", "12345678", "~~~~~~~~", "\x01\x7f ", "zzzzzzz", "q" * 9]
    for t in texts:
        fw = load_flat("/work/rec/fw418.flat")
        fw.wb(OUT, b"\xaa" * 32)
        fw.wb(IN, t.encode("latin1") + b"\0")
        fw.call(SCRAMBLE, (IN, OUT))
        got = bytes(fw.mu.mem_read(OUT & 0x1FFFFFFF, 17))
        pad = bytes(fw.mu.mem_read((OUT + 17) & 0x1FFFFFFF, 3))
        assert pad == b"\xaa" * 3
        print("scramble %s %s" % (t.encode("latin1").hex(), got.hex()))
    cases = [b"abcdefghijklmnop\0", b"abcdefghijklmno@\0", b"abcdefghijklmnopq\0", b"\0", b"ABCDEFGHIJKLMNOP\0", b"abcdefghijklmn{p\0",
             b"`bcdefghijklmnop\0", b"abcdefghijklmnopabcdefghijklmnop\0", b"abcdefghijklmnoz\0", b"abcdefghijklmnoa\x80\0"]
    for c in cases:
        fw = load_flat("/work/rec/fw418.flat")
        fw.wb(IN, c)
        fw.call(FORMAT, (IN,))
        print("format %s %d" % (c.hex(), fw.mu.reg_read(mc.UC_MIPS_REG_2) & 0xFFFFFFFF))


main()
