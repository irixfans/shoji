#!/usr/bin/env python3
"""usage: mkflash.py PROM_LE_ELF LAYER_BIN OUT [STOCK_PROM_IMAGE]   Writes the Indy's or Indigo2's little-endian flash image: the PROM's code at the reset vector, the slot
table (tools/pack/layerslot.py) after it and, after the table, the record page and the ARC layer the table names (crates/chainload/src/ip22.rs).
Flash elsewhere is erased (0xff). The layer is devarc's `ip22chain` build.
The file is in the flash's own word order: the chip's bytes are assembled into bus words most significant first, whatever the CPU's byte
order, so a little-endian CPU's words are stored byte-reversed (`flash_order`; inferred from iris, no hardware says so).
With the user's stock IP24 5.3 Rev B10 image (the Indy's) or IP22 5.3 Rev E image (the Indigo2's) as a fourth argument, the Newport timing tables the
PROM's video set-up reads (ip22/prom/src/newport.rs) are copied from it at their own offsets; without it the flash holds our own 1280 x 1024 table
(`own_tables`), so the image has nothing of SGI's. The PROM takes the offsets of the board it finds itself on, so the image given must be that
board's, and our own table is the Indy's alone.
The record page is the packer's: no registers, no ranges and no environment, so the PROM takes RAM and the other fields from the machine
and reads only the layer's length and byte sum from it."""
import hashlib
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
# The stock IP24 5.3 Rev B10 image (part 070-9101-011), whose offsets the Newport page gives, and the span of it that holds the 19 timing
# blocks, the three lists and two small tables (newport.rs TABLES_START and TABLES_END).
PROM_SHA256 = "333a0b2e39bb828a28a758b6f633ae7290030129dc747297a1be68dc317b86ae"
TABLES = (0x7_5e40, 0x7_7b50)
# The stock IP22 5.3 Rev E image (070-1367-012): 17 records and three lists of six pointers (newport.rs INDIGO2_TABLES).
PROM_SHA256_IP22 = "7b3eb33889bcc40c3dadc7093c06d3e221b6e2a5073acc556f62932b08b6cd8a"
TABLES_IP22 = (0x7_1370, 0x7_2fc8)
# The three Indy lists of seven record pointers (newport.rs LISTS).
LISTS = (0x7_7abc, 0x7_7ad8, 0x7_7af4)


def segments(elf):
    """(vaddr, bytes) of each PT_LOAD of a little-endian ELF32 that holds flash content. The segment at file offset 0 is the ELF's own
    headers, which the linker puts in a page of their own when the code is not 64 KiB aligned (the Indigo2's half of the one-image flash)."""
    if elf[:4] != b"\x7fELF" or elf[4] != 1 or elf[5] != 1:
        raise ValueError("not a little-endian ELF32")
    phoff, = struct.unpack_from("<I", elf, 0x1c)
    phentsize, phnum = struct.unpack_from("<HH", elf, 0x2a)
    out = []
    for i in range(phnum):
        p_type, offset, vaddr, _, filesz, _, _, _ = struct.unpack_from("<8I", elf, phoff + i * phentsize)
        if p_type == 1 and filesz and offset:
            out.append((vaddr, elf[offset:offset + filesz]))
    return out


def span_of(prom):
    """(start, end) of the span of the user's stock image the PROM's Newport set-up reads; any other image has other offsets and is refused."""
    spans = {PROM_SHA256: TABLES, PROM_SHA256_IP22: TABLES_IP22}
    try:
        return spans[hashlib.sha256(prom).hexdigest()]
    except KeyError:
        raise ValueError("not the IP24 5.3 Rev B10 image (070-9101-011) or the IP22 5.3 Rev E image (070-1367-012): the Newport tables are at other offsets there") from None


def tables(prom):
    return prom[slice(*span_of(prom))]


def line_program(at, visible):
    """One VC2 line table at halfword `at` for 1280 x 1024 at 60 Hz (VESA: 408 blank and 1280 active pixels), then the pointer back to
    itself. A run is two halfwords: duration in pixel pairs and state A, then state B and C; every channel is active low (VC2
    specification). Only HPOS (A bit 1) and the XMAP blank (C bit 6) are driven: no syncs, so this lights an emulator's screen only."""
    runs = [(372, 0x7f, 0x3f), (36, 0x7d, 0x3f), (1280, 0x7f, 0x7f if visible else 0x3f)]
    split = [(min(254, n - i), a, c) for n, a, c in runs for i in range(0, n, 254)]
    words = []
    for i, (pixels, a, c) in enumerate(split):
        eol = 0x8000 if i == len(split) - 1 else 0
        words += [eol | (pixels // 2) << 8 | a, eol | 0x7f80 | c]
    return words + [at]


def own_tables():
    """The Indy's span with one timing record, every list entry naming it. The Bt445 PLL and clock-chip bytes are zero: their values are
    published nowhere we hold, so the pixel clock is not programmed (iris does not need it)."""
    blank = line_program(0, False)
    lines = blank + line_program(len(blank), True)
    frame = [0, 41, len(blank), 1024, 0, 1, 0, 0]
    base = TABLES[0]
    line_at = base + 0x24
    frame_at = line_at + 2 * len(lines)
    clock_at = frame_at + 2 * len(frame)
    record = struct.pack(">I4HIH2xIH2xII", 0, 1280, 1024, 60, 108, RESET_VECTOR + frame_at, len(frame), RESET_VECTOR + line_at, len(lines),
                         RESET_VECTOR + clock_at, RESET_VECTOR + clock_at + 6)
    out = bytearray(TABLES[1] - base)
    body = record + struct.pack(f">{len(lines)}H", *lines) + struct.pack(f">{len(frame)}H", *frame) + bytes(13)
    out[:len(body)] = body
    for lst in LISTS:
        struct.pack_into(">7I", out, lst - base, *[RESET_VECTOR + base] * 7)
    return bytes(out)


def image(elf, layer, newport_tables=None, at=TABLES[0]):
    """The flash for `elf` and `layer`; `newport_tables` are the bytes of a stock image's span, put at flash offset `at`."""
    if not 0 < len(layer) <= LAYER_MAX:
        raise ValueError(f"the layer is {len(layer)} bytes; the slot holds 1 to {LAYER_MAX}")
    if newport_tables is not None and BLOB_FLASH + layerslot.SLOT_PAGE + len(layer) > at:
        raise ValueError(f"the layer reaches {BLOB_FLASH + layerslot.SLOT_PAGE + len(layer):#x}, into the Newport tables at {at:#x}")
    code = bytearray()
    for vaddr, data in segments(elf):
        off = vaddr - RESET_VECTOR
        if not (0 <= off and off + len(data) <= TABLE_FLASH):
            raise ValueError(f"code at {vaddr:#x} is outside the first {TABLE_FLASH:#x} bytes of the flash")
        code[len(code):] = b"\xff" * (off + len(data) - len(code))
        code[off:off + len(data)] = data
    flash = layerslot.attach_tail(bytes(code), BOARD_NAME, layer, BLOB_FLASH)
    flash = bytearray(flash + b"\xff" * (FLASH_BYTES - len(flash)))
    if newport_tables is not None:
        span = {TABLES[0]: TABLES[1] - TABLES[0], TABLES_IP22[0]: TABLES_IP22[1] - TABLES_IP22[0]}
        if span.get(at) != len(newport_tables):
            raise ValueError(f"the Newport tables are {len(newport_tables)} bytes at {at:#x}; the spans are {TABLES} and {TABLES_IP22}")
        flash[at:at + len(newport_tables)] = newport_tables
    return bytes(flash)


def flash_order(img):
    """The image as the chip holds it: each little-endian word's bytes reversed, so a CPU's word read of the bus gets the word back."""
    if len(img) % 4:
        raise ValueError("a flash image is whole words")
    out = bytearray(img)
    for i in range(0, len(out), 4):
        out[i:i + 4] = out[i:i + 4][::-1]
    return bytes(out)


def main(argv):
    if len(argv) not in (4, 5):
        sys.exit(__doc__)
    with open(argv[1], "rb") as f:
        elf = f.read()
    with open(argv[2], "rb") as f:
        layer = f.read()
    newport, at = own_tables(), TABLES[0]
    if len(argv) == 5:
        with open(argv[4], "rb") as f:
            stock = f.read()
        at = span_of(stock)[0]
        newport = tables(stock)
    with open(argv[3], "wb") as f:
        f.write(flash_order(image(elf, layer, newport, at)))


if __name__ == "__main__":
    main(sys.argv)
