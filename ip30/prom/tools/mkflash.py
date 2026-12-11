#!/usr/bin/env python3
"""usage: mkflash.py PROM_LE_ELF LAYER_BIN OUT   Writes the Octane's little-endian flash image: the PROM's code at the reset vector, the slot
table (tools/pack/layerslot.py) after it and, after the table, the record page and the ARC layer the table names (crates/chainload/src/ip30.rs).
Flash elsewhere is erased (0xff), so the PROM's variable block at the end of the part reads as blank. The layer is devarc's `ip30chain` build.
The record page is the packer's: no registers, no ranges and no environment, so the PROM takes RAM and the other fields from the machine
and reads only the layer's length and byte sum from it."""
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools" / "pack"))
import layerslot  # noqa: E402

BOARD_NAME = "ip30"
FLASH_BYTES = 0x10_0000
RESET_VECTOR = 0xffff_ffff_bfc0_0000
TABLE_FLASH = layerslot.TABLE[BOARD_NAME]
BLOB_FLASH = layerslot.BLOB_AT[BOARD_NAME]
LAYER_MAX = layerslot.LAYER_MAX


def segments(elf):
    """(vaddr, bytes) of each PT_LOAD of a little-endian ELF64."""
    if elf[:4] != b"\x7fELF" or elf[4] != 2 or elf[5] != 1:
        raise ValueError("not a little-endian ELF64")
    phoff, = struct.unpack_from("<Q", elf, 0x20)
    phentsize, phnum = struct.unpack_from("<HH", elf, 0x36)
    out = []
    for i in range(phnum):
        p_type, _, offset, vaddr, _, filesz, _, _ = struct.unpack_from("<IIQQQQQQ", elf, phoff + i * phentsize)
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


def main(argv):
    if len(argv) != 4:
        sys.exit(__doc__)
    with open(argv[1], "rb") as f:
        elf = f.read()
    with open(argv[2], "rb") as f:
        layer = f.read()
    with open(argv[3], "wb") as f:
        f.write(image(elf, layer))


if __name__ == "__main__":
    main(sys.argv)
