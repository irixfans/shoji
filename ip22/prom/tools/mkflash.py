#!/usr/bin/env python3
"""usage: mkflash.py PROM_LE_ELF LAYER_BIN OUT   Writes the Indy's little-endian flash image: the PROM's code at the reset vector, the slot
table (tools/pack/layerslot.py) after it and, after the table, the record page and the ARC layer the table names (crates/chainload/src/ip22.rs).
Flash elsewhere is erased (0xff). The layer is devarc's `ip22chain` build.
The file is in the flash's own word order: the chip's bytes are assembled into bus words most significant first, whatever the CPU's byte
order, so a little-endian CPU's words are stored byte-reversed (`flash_order`; inferred from iris, no hardware says so).
The record page is the packer's: no registers, no ranges and no environment, so the PROM takes RAM and the other fields from the machine
and reads only the layer's length and byte sum from it."""
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools" / "pack"))
import layerslot  # noqa: E402

BOARD_NAME = "ip22"
FLASH_BYTES = 0x8_0000
RESET_VECTOR = 0xbfc0_0000
TABLE_FLASH = layerslot.TABLE[BOARD_NAME]
BLOB_FLASH = layerslot.BLOB_AT[BOARD_NAME]
LAYER_MAX = layerslot.LAYER_MAX


def segments(elf):
    """(vaddr, bytes) of each PT_LOAD of a little-endian ELF32."""
    if elf[:4] != b"\x7fELF" or elf[4] != 1 or elf[5] != 1:
        raise ValueError("not a little-endian ELF32")
    phoff, = struct.unpack_from("<I", elf, 0x1c)
    phentsize, phnum = struct.unpack_from("<HH", elf, 0x2a)
    out = []
    for i in range(phnum):
        p_type, offset, vaddr, _, filesz, _, _, _ = struct.unpack_from("<8I", elf, phoff + i * phentsize)
        if p_type == 1 and filesz:
            out.append((vaddr, elf[offset:offset + filesz]))
    return out


def image(elf, layer):
    if not 0 < len(layer) <= LAYER_MAX:
        raise ValueError(f"the layer is {len(layer)} bytes; the slot holds 1 to {LAYER_MAX}")
    code = bytearray()
    for vaddr, data in segments(elf):
        at = vaddr - RESET_VECTOR
        if not (0 <= at and at + len(data) <= TABLE_FLASH):
            raise ValueError(f"code at {vaddr:#x} is outside the first {TABLE_FLASH:#x} bytes of the flash")
        code[len(code):] = b"\xff" * (at + len(data) - len(code))
        code[at:at + len(data)] = data
    flash = layerslot.attach_tail(bytes(code), BOARD_NAME, layer, BLOB_FLASH)
    return flash + b"\xff" * (FLASH_BYTES - len(flash))


def flash_order(img):
    """The image as the chip holds it: each little-endian word's bytes reversed, so a CPU's word read of the bus gets the word back."""
    if len(img) % 4:
        raise ValueError("a flash image is whole words")
    out = bytearray(img)
    for i in range(0, len(out), 4):
        out[i:i + 4] = out[i:i + 4][::-1]
    return bytes(out)


def main(argv):
    if len(argv) != 4:
        sys.exit(__doc__)
    with open(argv[1], "rb") as f:
        elf = f.read()
    with open(argv[2], "rb") as f:
        layer = f.read()
    with open(argv[3], "wb") as f:
        f.write(flash_order(image(elf, layer)))


if __name__ == "__main__":
    main(sys.argv)
