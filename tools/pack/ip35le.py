#!/usr/bin/env python3
"""The code-area image of a little-endian IP35 PROM that boots on its own: the image `freelink.py image ip35` writes from a little-endian
ELF, the ARC layer in its slot, the mode word set little-endian, the byte sums balanced.

    ip35le.py image LE_IMAGE.bin LAYER.bin OUT
    ip35le.py check FLASH LE_IMAGE.bin LAYER.bin

OUT is what the shim's `reflash` writes (its file `flash`) and what `tools/bootcheck/ip35flash` seeds the model's boot flash from. The
board's own record (0x60 to 0xaf) replaces the image's at a reflash, so the mode word set here counts only for a flash read as it is.

QEMU's IP35 model gives a little-endian CPU the flash byte by byte (`Lane::Bytes`, the PROM build's reading), so the PROM's RAM image is
stored unchanged and the CPU sees it as ordinary little-endian memory. The hardware's reading is unknown (chips `platforms/ip35/dual-boot.md`
does not exist yet), so this is an approximation, as `ip27le.py --lane` is for the IP27.

Two byte sums are zero: the PROM's, over the payload it copies to RAM (the fix-up byte `freelink.py` keeps, 0xff, takes the mode word's change), and
the shim's, over the whole file, which `reflash` and `flashcommit` check (its length is the sum's range). The slot table (layerslot.py) sits
where the PROM's hand-over reads it, the record page and the layer behind it; one byte in the idle flash between them balances the tail.
"""
import argparse
import struct
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import layerslot  # noqa: E402

PAYLOAD_END = layerslot.IP35_PAYLOAD_END
CODE_AREA = layerslot.IP35_FLASH_END
MODE_WORD = 0x64
MODE_BIG_ENDIAN = 1 << 15   # mode-word bit 15 (MemEnd): set is big-endian
PROM_BALANCE = 0xFF         # the last of the 80 zero bytes before the entry stubs; nothing fetches it
SLOT_TABLE = layerslot.TABLE["ip35"]
BLOB_AT = layerslot.IP35_BLOB_AT
TAIL_BALANCE = SLOT_TABLE + layerslot.TABLE_BYTES   # idle flash between the table and the record page


def flash_image(le_image, layer):
    if len(le_image) != PAYLOAD_END:
        raise SystemExit("ip35le: the image is %d bytes, the payload %d" % (len(le_image), PAYLOAD_END))
    if sum(le_image) & 0xFF:
        raise SystemExit("ip35le: the image's bytes do not sum to zero over the payload, so the PROM would stop at its check")
    img = bytearray(le_image)
    mode, = struct.unpack_from(">I", img, MODE_WORD)
    struct.pack_into(">I", img, MODE_WORD, mode & ~MODE_BIG_ENDIAN)
    img[PROM_BALANCE] = (img[PROM_BALANCE] - sum(img)) & 0xFF
    img = bytearray(layerslot.attach_tail(bytes(img), "ip35", layer, BLOB_AT))
    if len(img) % 2:
        img.append(0xFF)   # the part is 16 bits wide: the shim programs whole units
    img[TAIL_BALANCE] = (img[TAIL_BALANCE] - sum(img)) & 0xFF
    return bytes(img)


def check(flash, le_image, layer):
    """What is wrong with `flash`; empty when it holds the image, the layer in its slot, a little-endian mode word and both sums at zero."""
    errs = []
    want = BLOB_AT + len(layerslot.blob("ip35", layer))
    want += want % 2
    if len(flash) != want:
        return ["the flash is %d bytes, the image and the slot %d" % (len(flash), want)]
    skip = (MODE_WORD, MODE_WORD + 4)
    for at in range(PAYLOAD_END):
        if flash[at] != le_image[at] and at != PROM_BALANCE and not skip[0] <= at < skip[1]:
            errs.append("flash byte %#x is not the image's" % at)
            break
    mode, = struct.unpack_from(">I", flash, MODE_WORD)
    if mode & MODE_BIG_ENDIAN:
        errs.append("the mode word %#x is big-endian" % mode)
    if layerslot.read(flash, SLOT_TABLE) != layerslot.blob("ip35", layer):
        errs.append("the slot table does not give the record page and the layer")
    if sum(flash[:PAYLOAD_END]) & 0xFF:
        errs.append("the payload's bytes do not sum to zero")
    if sum(flash) & 0xFF:
        errs.append("the file's bytes do not sum to zero")
    return errs


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("cmd", choices=("image", "check"))
    ap.add_argument("files", nargs="+")
    a = ap.parse_args(argv)
    if a.cmd == "image" and len(a.files) == 3:
        le, layer, out = (Path(f) for f in a.files)
        data = flash_image(le.read_bytes(), layer.read_bytes())
        out.write_bytes(data)
        print("ip35le: %d byte image, slot table at %#x, layer at %#x" % (len(data), SLOT_TABLE, BLOB_AT + layerslot.SLOT_PAGE))
        return 0
    if a.cmd == "check" and len(a.files) == 3:
        flash, le, layer = (Path(f).read_bytes() for f in a.files)
        errs = check(flash, le, layer)
        for e in errs:
            print("ip35le: " + e, file=sys.stderr)
        if not errs:
            print("ip35le: ok")
        return 1 if errs else 0
    ap.error("wrong number of files")


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
