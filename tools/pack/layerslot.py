#!/usr/bin/env python3
"""The ARC layer's slot in a CPU PROM image, for the PROM's own NT hand-over (ip27/prom, ip35/prom, ip30/prom and ip22/prom, src/handover.rs).

    layerslot.py attach ip35|ip30|ip22 IMAGE LAYER OUT [--at OFFSET]
    layerslot.py region ip22 LAYER OFFSET     (to stdout, for recomp-link's Indy image)

The slot is a table of the flash pieces that hold, in order, a record page (SLOT_PAGE bytes) and the layer. The PROM reads the
table at a fixed offset, so the pieces can sit in whatever flash the image leaves idle. Table bytes are big-endian and sum to
zero: magic "NTLS", version, piece count, a zero byte, the balance byte, then (flash offset, length) per piece. The record page is the
chain loader's saved-data record (crates/chainload/src/saved.rs) with no registers, ranges or environment: the PROM reads only
its layer address, length and byte sum, and writes a fresh record from the node it is running on.

`attach` appends the page and layer to the image, in the flash after the code, and writes the table at TABLE[board]. The IP35's
follows its payload; the Octane's and the Indy's code image is a few KiB at the reset vector, so their table comes right after it
and their blob after the table. The IP27's pieces are chosen by ip27pack.py from the flash the packing leaves idle.
"""
import struct
import sys
from pathlib import Path

MAGIC = b"NTLS"
VERSION = 1
MAX_PIECES = 8
HEADER = 8
TABLE_BYTES = HEADER + 8 * MAX_PIECES
SLOT_PAGE = 0x200
# The chain loader's staging area (crates/chainload/src/ip27.rs): the record, then the layer, and the layer's entry and stack.
RECORD_PHYS, LAYER_PHYS = 0x0041_0000, 0x0041_1000
ENTRY, STACK = 0xA041_1000, 0xA006_0000
LAYER_MAX = 0x3_F000
BOARD = {"ip27": 27, "ip35": 35, "ip30": 30, "ip22": 22}
# Where each PROM reads its table (handover.rs, SLOT_TABLE). The IP27's is the 72 bytes between the unpacker's patch and its code.
TABLE = {"ip27": 0x5_B1B8, "ip35": 0x16_86C0, "ip30": 0x1_0000, "ip22": 0x1_0000}
# The IP35 payload's end; the chain loader's own tail slot starts at 0x168800.
IP35_PAYLOAD_END = 0x16_86A8
IP35_BLOB_AT = 0x16_9000
IP35_FLASH_END = 0x20_0000
# The little-endian PROMs' images hold no SGI code, so their reset path fits below the table. The Octane's flash is 1 MiB with the
# PROM's own variables in the last 64 KiB block (chainload::ip30::PDS_FLASH); the Indy's is the 512 KiB IP24 part.
BLOB_AT = {"ip35": IP35_BLOB_AT, "ip30": 0x1_0100, "ip22": 0x1_0100}
FLASH_END = {"ip35": IP35_FLASH_END, "ip30": 0xF_0000, "ip22": 0x8_0000}


def sum32(data):
    return sum(data) & 0xFFFF_FFFF


def record_page(board, layer):
    """The saved-data record for `layer`, padded with zeros to SLOT_PAGE bytes."""
    if not 0 < len(layer) <= LAYER_MAX:
        raise SystemExit("layerslot: the layer is %d bytes; the staging area holds 1 to %d" % (len(layer), LAYER_MAX))
    head = b"NTCL" + bytes([1, BOARD[board], 0, 0]) + struct.pack(">5I", ENTRY, STACK, LAYER_PHYS, len(layer), sum32(layer))
    rec = head + b"\0"                      # no registers or ranges; the environment ends at its empty string
    rec += bytes([(-sum(rec)) & 0xFF])      # then the balance byte
    return rec.ljust(SLOT_PAGE, b"\0")


def blob(board, layer):
    """What the slot's pieces hold together: the record page, then the layer."""
    return record_page(board, layer) + bytes(layer)


def table(pieces):
    """The table bytes for `pieces`, (flash offset, length) in the order their contents run."""
    if not 0 < len(pieces) <= MAX_PIECES:
        raise SystemExit("layerslot: %d pieces; a table holds 1 to %d" % (len(pieces), MAX_PIECES))
    t = MAGIC + bytes([VERSION, len(pieces), 0, 0]) + b"".join(struct.pack(">II", *p) for p in pieces)
    return t[:7] + bytes([(-sum(t)) & 0xFF]) + t[8:]


def region(board, layer, at):
    """A table and, 256 bytes on, the blob it names: what goes at flash offset `at` in a PROM that looks for the table."""
    data = blob(board, layer)
    return table([(at + 0x100, len(data))]).ljust(0x100, b"\xff") + data


def read(image, at):
    """The slot's contents (record page and layer) from `image` through the table at `at`, or None: the PROM's reader, in Python."""
    t = image[at:at + HEADER]
    if len(t) < HEADER or t[:4] != MAGIC or t[4] != VERSION or t[6] != 0 or not 0 < t[5] <= MAX_PIECES:
        return None
    t = image[at:at + HEADER + 8 * t[5]]
    if len(t) != HEADER + 8 * t[5] or sum(t) & 0xFF:
        return None
    out = b""
    for k in range(t[5]):
        off, n = struct.unpack_from(">II", t, HEADER + 8 * k)
        if n == 0 or off + n > len(image):
            return None
        out += image[off:off + n]
    return out


def attach_tail(image, board, layer, at):
    """`image` with the blob at `at` and the table at TABLE[board], both in flash that is erased in the image and below FLASH_END[board]."""
    data = blob(board, layer)
    tab = TABLE[board]
    image = bytearray(image)
    end = FLASH_END[board]
    if len(image) > tab or at < tab + TABLE_BYTES or at + len(data) > end:
        raise SystemExit("layerslot: the image (%#x bytes), the table at %#x and the blob at %#x, %#x bytes, do not fit in order below %#x"
                         % (len(image), tab, at, len(data), end))
    image += b"\xff" * (at + len(data) - len(image))
    image[tab:tab + 8 * MAX_PIECES + HEADER] = b"\xff" * TABLE_BYTES
    t = table([(at, len(data))])
    image[tab:tab + len(t)] = t
    image[at:at + len(data)] = data
    return bytes(image)


def main(argv):
    args = list(argv[1:])
    if len(args) == 4 and args[0] == "region" and args[1] in BOARD:
        sys.stdout.buffer.write(region(args[1], Path(args[2]).read_bytes(), int(args[3], 0)))
        return 0
    at = None
    if "--at" in args:
        i = args.index("--at")
        at = int(args[i + 1], 0)
        del args[i:i + 2]
    if len(args) != 5 or args[0] != "attach" or args[1] not in BLOB_AT:
        raise SystemExit(__doc__)
    at = BLOB_AT[args[1]] if at is None else at
    image = Path(args[2]).read_bytes()
    out = attach_tail(image, args[1], Path(args[3]).read_bytes(), at)
    Path(args[4]).write_bytes(out)
    print("layerslot: %d byte layer at %#x, table at %#x" % (len(Path(args[3]).read_bytes()), at, TABLE[args[1]]))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
