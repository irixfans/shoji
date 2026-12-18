#!/usr/bin/env python3
"""The start-up block of a dual-order IP27 or IP35 flash: the words the CPU reads first, in either byte order.

    startblock.py PORT IMAGE LE_START OUT      write IMAGE with the block and LE_START laid in

A big-endian CPU must still reach SGI's reset code, and a little-endian one must reach the little-endian half's start code
(`LE_START`, already encoded for the flash lane, see `neutral`). What a little-endian CPU reads from a flash word is not
known (chips platforms/ip27/dual-boot.md, platforms/ip35/dual-boot.md: the word, or the swapped word pair), so the block
runs under both readings: every instruction sits in a doubleword with a nop, and the stock reset word becomes a jump to
the stub. The stub tests Config.BE and sends a big-endian CPU on to the stock reset code. This is the layout of
`crates/nodeflash/src/bootblock.rs` (`Lane::Either`), written for the packer, which builds the whole image offline.
"""
import struct
import sys
from pathlib import Path

KSEG1_FLASH = 0xBFC00000
NOP = 0
ZERO, T0 = 0, 8
BALANCE = 0x97      # the record's balance byte: the flash tools set it so the payload's byte sum stays zero (nodeflash image.rs)
RECORD_END = 0xB0   # the configuration record at 0x60 is 80 bytes; nothing of ours goes below it

# stock: SGI's reset code; stub_at, stub_end: the room for our stub; start_at: where the little-endian start code goes;
# payload_len: the byte-sum range; flash_end: the end of the code area. IP27's stub sits past the copy (flash 0xdde00 on is
# idle); the IP35's goes over unused vector-table slots, its start code after the payload.
PORTS = {
    "ip27": dict(stock=0x800, stub_at=0xDDE00, stub_end=0xDDE80, start_at=0xDDE80, payload_len=0xDDDD0, flash_end=0xE0000),
    "ip35": dict(stock=0x400, stub_at=0x110, stub_end=0x200, start_at=0x168800, payload_len=1_476_264, flash_end=0x200000),
}


def j(target):
    return 0x08000000 | (target >> 2) & 0x03FFFFFF


def beq(rs, rt, off):
    return 4 << 26 | rs << 21 | rt << 16 | off & 0xFFFF


def andi(rt, rs, imm):
    return 0xC << 26 | rs << 21 | rt << 16 | imm


def mfc0_config(rt):
    return 0x40000000 | rt << 16 | 16 << 11


def neutral(words):
    """One instruction to a doubleword, the other word a nop, so a CPU that reads the pair in either order runs the same
    code. Branch offsets double (plus one); every delay slot must be a nop."""
    delay = lambda w: w >> 26 in (4, 5) or (w >> 26 == 0 and w & 0x3F == 8)
    out = []
    for i, w in enumerate(words):
        if i and delay(words[i - 1]) and w != NOP:
            raise SystemExit("startblock: a lane-neutral delay slot must be a nop")
        if w >> 26 in (4, 5):
            off = (w & 0xFFFF) - ((w & 0x8000) << 1)
            w = w & 0xFFFF0000 | (off * 2 + 1) & 0xFFFF
        out += [w, NOP]
    return b"".join(struct.pack(">I", w) for w in out)


def stub(port, le_entry):
    """The stub as the flash holds it: a big-endian CPU (Config.BE set) goes to the stock reset code, a little-endian one
    to `le_entry`, a flash offset."""
    return neutral([mfc0_config(T0), andi(T0, T0, 0x8000), beq(T0, ZERO, 3), NOP, j(KSEG1_FLASH + PORTS[port]["stock"]), NOP, NOP,
                    j(KSEG1_FLASH + le_entry), NOP])


def word(img, at):
    return struct.unpack(">I", img[at:at + 4])[0]


def apply(port, image, le_start=b""):
    """(flash image, le_entry): `image` (SGI's hybrid or the stock payload, big-endian) with the reset vector pointing at the
    stub, the stub and `le_start` in their rooms, and the balance byte set so the payload's byte sum is as it was. Refuses an
    image whose first words are not SGI's `j stock; nop`, or whose rooms hold anything."""
    p = PORTS[port]
    if len(image) > p["flash_end"]:
        raise SystemExit("startblock: the image is longer than the code area")
    img = bytearray(image) + bytes([0xFF]) * (p["flash_end"] - len(image))
    if word(img, 0) != j(KSEG1_FLASH + p["stock"]) or word(img, 4) != NOP or word(img, 12) != NOP:
        raise SystemExit("startblock: the first words are not SGI's `j %#x; nop` reset vector" % p["stock"])
    at, le_entry = p["stub_at"], p["start_at"]
    s = stub(port, le_entry)
    if at < RECORD_END or at + len(s) > p["stub_end"]:
        raise SystemExit("startblock: the %d-byte stub does not fit %#x..%#x" % (len(s), at, p["stub_end"]))
    if le_entry + len(le_start) > p["flash_end"]:
        raise SystemExit("startblock: %d bytes of little-endian start code at %#x run past the code area (%#x)" % (len(le_start), le_entry, p["flash_end"]))
    old = img[at:at + len(s) + -len(s) % 8]
    if port == "ip27":
        free = all(b == 0xFF for b in old)
    else:   # the IP35's slots: runs of one repeated `j` and nop, which the stock PROM never enters
        slots = [bytes(old[i:i + 8]) for i in range(0, len(old), 8)]
        free = all(x[4:] == bytes(4) and x == slots[0] for x in slots)
    if not free or any(b != 0xFF for b in img[le_entry:le_entry + len(le_start)]):
        raise SystemExit("startblock: the flash for the stub or the little-endian start code is in use")
    before = sum(img[:p["payload_len"]])
    img[0:8] = struct.pack(">II", j(KSEG1_FLASH + at), NOP)
    img[at:at + len(s)] = s
    img[le_entry:le_entry + len(le_start)] = le_start
    img[BALANCE] = (img[BALANCE] + before - sum(img[:p["payload_len"]])) & 0xFF
    return bytes(img), le_entry


def main(argv):
    if len(argv) != 5 or argv[1] not in PORTS:
        raise SystemExit(__doc__)
    img, entry = apply(argv[1], Path(argv[2]).read_bytes(), Path(argv[3]).read_bytes())
    Path(argv[4]).write_bytes(img)
    print("startblock: stub at %#x, little-endian start code at %#x" % (PORTS[argv[1]]["stub_at"], entry))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
