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


# VESA DMT 1280 x 1024 (the two modes as Linux's drm_edid.c tables them): 1688 by 1066 in all, 408 blank pixels and 42 blank
# lines, a 1-line front porch and 3 lines of sync. The NT display driver draws 1280 x 1024 only, so no other size is offered.
HTOTAL, HBLANK, WIDTH = 1688, 408, 1280
# (refresh, MHz, front porch, sync, Bt445 (M, N field, L), ICS1562 (M, A, R, post-scaler))
# Bt445: 20 MHz x M / (N + 1) / 2^L (data sheet's rate registers; the reference is iris's, inferred). ICS1562: see ics1562().
MODE_60 = (60, 108, 48, 112, (27, 4, 0), (53, 0, 35, 1))
MODE_75 = (75, 135, 16, 144, (27, 3, 0), (3, 3, 4, 0))
# The list entries (newport.rs entry_for): 1024x768 at 70 and 60 and 1280x1024 at 60, then 72 and 76 Hz, which VESA lacks, and
# the two flat panels, which the set-up refuses before it reads a record.
ENTRIES = (MODE_60,) * 3 + (MODE_75,) * 2 + (MODE_60,) * 2
# VC2 channels (VC2 specification), by their bit in (state A, state B, state C); all are active low.
HPOS, DSPLY_EN, SER_EN, TX_REQ, CSYNC, BLANK_DAC, VIS_LN = (0, 1), (0, 2), (0, 3), (0, 4), (0, 5), (0, 6), (0, 0)
HBLANK_AB, EOF_AB, BLANK_CMAP, SET_TSC, EOF_VC, VPOS = (1, 0), (1, 1), (1, 2), (1, 3), (1, 5), (1, 6)
VERT_INT, VSYNC_ARC, HSYNC_ARC, CSYNC_ARC, VERT_STAT, BLANK_XMAP = (2, 0), (2, 1), (2, 2), (2, 3), (2, 4), (2, 6)


def ics1562(m, a, r, s):
    """The seven bytes for the external clock chip of Indy board revisions 1 to 5, byte 0 and bit 0 first: the word Linux's tgafb.c
    sends an ICS1562. The output is reference x N / (R << s), N = 7(M + 1), or 6(M + 1) + A when A is not 0. Unverified: that this
    board's reference is 20 MHz like the Bt445's."""
    n = 6 * (m + 1) + a if a else 7 * (m + 1)
    fast = 20 * n / (r << s) > 120
    word = 1 | s << 12 | fast << 24 | 0b101001 << 26 | m << 32 | a << 40 | (r - 1) << 48
    return word.to_bytes(7, "little")


def line_program(at, mode, kind):
    """One VC2 line at halfword `at`, then the pointer back to itself. `kind` is "picture", "blank", "vsync" or "vpos". The line
    starts with the horizontal blank. A run is two halfwords: duration in pixel pairs and state A, then state B and C."""
    _, _, fp, sync, _, _ = mode
    line = (0, HTOTAL)
    hsync = (fp, fp + sync)
    # the cursor's horizontal reference, 36 pixels before the picture as the NT driver's cursor offset expects on iris
    on = {HPOS: [(HBLANK - 36, HBLANK)]}
    csync = [(0, hsync[0]), (hsync[1], HTOTAL)] if kind == "vsync" else [hsync]
    on[CSYNC] = on[CSYNC_ARC] = csync
    on[HSYNC_ARC] = [hsync]
    blank = [(0, HBLANK)] if kind == "picture" else [line]
    for channel in (BLANK_DAC, BLANK_CMAP, BLANK_XMAP, HBLANK_AB):
        on[channel] = blank
    if kind == "picture":
        # REX3 fetches the next line after TX_REQ; RO1 wants display enable 60 to 65 clocks after serial enable, which runs for
        # 1300 clocks (RO1 specification)
        on[TX_REQ] = [(0, 32)]
        on[SER_EN] = [(HBLANK - 62, HBLANK - 62 + 1300)]
        on[DSPLY_EN] = on[VIS_LN] = [(HBLANK, HBLANK + WIDTH)]
    else:
        on[VERT_STAT] = [line]
    if kind == "vsync":
        for channel in (VSYNC_ARC, VERT_INT, SET_TSC, EOF_AB, EOF_VC):
            on[channel] = [line]
    if kind == "vpos":
        on[VPOS] = [line]
    edges = sorted({0, HTOTAL} | {x for runs in on.values() for run in runs for x in run})
    runs = [(min(254, end - x), x) for start, end in zip(edges, edges[1:]) for x in range(start, end, 254)]
    words = []
    for i, (pixels, x) in enumerate(runs):
        state = [0x7f, 0x7f, 0x7f]
        for (group, bit), spans in on.items():
            if any(start <= x < end for start, end in spans):
                state[group] &= ~(1 << bit)
        eol = 0x8000 if i == len(runs) - 1 else 0
        words += [eol | (pixels // 2) << 8 | state[0], eol | state[1] << 8 | 0x80 | state[2]]
    return words + [at]


def timing_tables(mode):
    """(line table, frame table) of one mode. The frame runs picture, front porch, sync, back porch; the VC2's line counter is
    reset 31 lines above the picture, where the back porch's one "vpos" line is."""
    lines, start = [], {}
    for kind in ("picture", "blank", "vsync", "vpos"):
        start[kind] = len(lines)
        lines += line_program(start[kind], mode, kind)
    rows = [("picture", 1024), ("blank", 1), ("vsync", 3), ("blank", 7), ("vpos", 1), ("blank", 30)]
    frame = [v for kind, count in rows for v in (start[kind], count)]
    return lines, frame + [0, 0]


def own_tables():
    """The Indy's span with our own timing records, from published display timings and chip documents only."""
    base = TABLES[0]
    body, records = bytearray(), {}
    for mode in (MODE_60, MODE_75):
        hz, mhz, _, _, bt445, ics = mode
        lines, frame = timing_tables(mode)
        records[mode] = RESET_VECTOR + base + len(body)
        line_at = records[mode] + 0x24
        frame_at = line_at + 2 * len(lines)
        clock_at = frame_at + 2 * len(frame)
        body += struct.pack(">I4HIH2xIH2xII", 0, WIDTH, 1024, hz, mhz, frame_at, len(frame), line_at, len(lines), clock_at, clock_at + 6)
        body += struct.pack(f">{len(lines)}H{len(frame)}H3H", *lines, *frame, *bt445) + ics1562(*ics)
        body += bytes(-len(body) % 4)
    if len(body) > LISTS[0] - base:
        raise ValueError(f"the timing tables are {len(body)} bytes, over the lists at {LISTS[0]:#x}")
    out = bytearray(TABLES[1] - base)
    out[:len(body)] = body
    for lst in LISTS:
        struct.pack_into(">7I", out, lst - base, *[records[mode] for mode in ENTRIES])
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
