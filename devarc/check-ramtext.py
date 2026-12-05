#!/usr/bin/env python3
"""usage: check-ramtext.py ELF FLASH.BIN   Checks that the Origin stage's code runs from RAM and that the flash image carries it.

QEMU serves a little-endian CPU's flash fetches one instruction per translated block, and under -icount guest time follows
instructions, so code run from flash takes hours of host time to reach a one-second timeout. The reset code copies .text to RAM;
this reads the linked ELF and the lane-swapped image the way the little-endian reset code does."""
import struct
import sys

RAM = (0xA0002000, 0xA0050000)
TEXT_LOAD = 0xBFC00400


def sections(d):
    shoff, = struct.unpack_from("<I", d, 32)
    shentsize, shnum, shstrndx = struct.unpack_from("<HHH", d, 46)
    sh = [struct.unpack_from("<IIIIIIIIII", d, shoff + i * shentsize) for i in range(shnum)]
    names = sh[shstrndx][4]
    return {d[names + s[0]:d.index(b"\0", names + s[0])].decode(): s for s in sh}


def le_fetch(image, a):
    """The word a little-endian CPU gets at flash offset a: the doubleword unchanged, so the image's big-endian word at a ^ 4."""
    return struct.unpack(">I", image[a ^ 4:(a ^ 4) + 4])[0]


def check(elf, image):
    text = sections(elf).get(".text")
    if text is None or text[5] == 0:
        return "no .text section"
    addr, off, size = text[3], text[4], text[5]
    if not (RAM[0] <= addr and addr + size <= RAM[1]):
        return f".text {addr:#x}..{addr + size:#x} is outside RAM {RAM[0]:#x}..{RAM[1]:#x}, so it runs from flash"
    base = TEXT_LOAD & 0x1FFFFF
    for i in range(0, size, 4):
        want, = struct.unpack_from("<I", elf, off + i)
        if base + i + 8 > len(image) or le_fetch(image, base + i) != want:
            return f"the flash image does not hold .text word {i // 4} at offset {base + i:#x}"
    return None


if __name__ == "__main__":
    err = check(open(sys.argv[1], "rb").read(), open(sys.argv[2], "rb").read())
    if err:
        sys.exit(f"check-ramtext: {err}")
    print("check-ramtext: ok")
