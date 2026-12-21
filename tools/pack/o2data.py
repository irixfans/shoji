#!/usr/bin/env python3
"""The SGI data the O2 PROM build keeps: extract it from the user's 4.18 image once, and check the committed copy.

    o2data.py extract IMAGE [--out DIR]    write the data files and MANIFEST.json
    o2data.py check [--image IMAGE]        the files against the manifest (and, with IMAGE, against the image's bytes)

IMAGE is SGI's `ip32prom.image` (the installer file with its 0x100-byte header) or the `ip32prom.image.prom.json`
that `promkit unpack` wrote beside its segments. DIR is `ip32/prom/data`. The data is what the rebuild must carry
to match the stock image bit for bit and cannot compute: the graphical console's fonts, icons and logo, the start-up
tunes, the cursor, the dialog marks and the tab bitmaps, the Adaptec sequencer program, the version segment and the
factory environment segment. The byte ranges come from `ip32/prom/firmware/assets.d`.
"""
import argparse
import hashlib
import json
import pathlib
import struct
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import pack  # noqa: E402

REPO = pathlib.Path(__file__).resolve().parents[2]
DATA = REPO / "ip32/prom/data"
ASSETS_D = REPO / "ip32/prom/firmware/assets.d"
IMAGE_SHA256 = "11230c353cb14fcc50ede286df228e169e32fc9e5a2206276ae29c259fafb23c"
CONTAINER = 0x100
NOTES = {
    "scsi_adaptec_sequencer": "code for the controller's own sequencer, which the driver downloads and reads back",
    "version": "the version segment, whole",
    "env-factory": "the environment segment as the installer ships it, before the PROM first rewrites it",
}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def read_ranges(assets_d=ASSETS_D):
    """[(name, lo, hi)] from assets.d/*.txt, in file order: the stock firmware's run-time byte ranges."""
    out = []
    for f in sorted(pathlib.Path(assets_d).glob("*.txt")):
        for line in f.read_text().splitlines():
            parts = line.split("#")[0].split()
            if parts:
                out.append((parts[0], int(parts[1], 16), int(parts[2], 16)))
    return out


def load_map(seg):
    """[(address, file offset, length)] of a built firmware segment's chunks, as dualpack's load map reads them."""
    chunks, rec, at, skip = [], 0x40, 0, 0
    while True:
        addr, n = struct.unpack(">II", seg[rec:rec + 8])
        if n == 0:
            return chunks
        chunks.append((addr, at + skip, n))
        at, rec, skip = at + skip + n, at + skip + n, 8


def address_offset(seg, addr, end):
    """The segment offset of run-time address `addr`; the range up to `end` must lie in one chunk."""
    for base, off, n in load_map(seg):
        if base <= addr < base + n:
            if end > base + n:
                raise SystemExit(f"o2data: the range {addr:#x}..{end:#x} crosses a chunk")
            return off + addr - base
    raise SystemExit(f"o2data: {addr:#x} is outside the firmware segment")


def segments_of(path):
    """(identity, [(name, image offset, bytes)]) from a raw image or a promkit unpack."""
    path = pathlib.Path(path)
    if path.suffix == ".json":
        prom = json.loads(path.read_text())
        if prom.get("schema") != "sgi-prom":
            raise SystemExit(f"o2data: {path} is not an sgi-prom file")
        ident = prom["identity"]
        segs = [(s["name"], int(s["offset"], 16), (path.parent / s["file"]).read_bytes()) for s in prom["segments"]]
        return {"name": ident["file"], "sha256": ident["sha256"], "size": ident["size"]}, segs
    raw = path.read_bytes()
    ident = {"name": path.name, "sha256": sha(raw), "size": len(raw)}
    start = CONTAINER if raw[:4] == b"PROM" else 0
    segs, at = [], start
    while at + 0x40 <= len(raw) and raw[at + 8:at + 12] == pack.MAGIC:
        n = pack.seg_length(raw[at:at + 0x40])
        name = raw[at + 0x14:at + 0x14 + raw[at + 0x10]].decode()
        segs.append((name, at, raw[at:at + n]))
        at = start + pack.align_up(at - start + n, pack.SEGMENT_ALIGN)
    return ident, segs


def extract(image, out):
    ident, segs = segments_of(image)
    if ident["sha256"] != IMAGE_SHA256:
        raise SystemExit(f"o2data: needs the 4.18 image {IMAGE_SHA256}, got {ident['sha256']}")
    by = {n: (off, data) for n, off, data in segs}
    for need in ("firmware", "version", "env"):
        if need not in by:
            raise SystemExit(f"o2data: the image has no {need} segment")
    fw_off, fw = by["firmware"]
    files = []

    def add(name, data, segment, seg_off, **extra):
        (out / f"{name}.bin").write_bytes(data)
        files.append({"file": f"{name}.bin", "bytes": len(data), "sha256": sha(data), "segment": segment,
                      "segment_offset": hex(seg_off), "image_offset": hex(by[segment][0] + seg_off), **extra,
                      **({"note": NOTES[name]} if name in NOTES else {})})

    for name, lo, hi in read_ranges():
        off = address_offset(fw, lo, hi)
        add(name, fw[off:off + hi - lo], "firmware", off, address=hex(lo))
    add("version", by["version"][1], "version", 0)
    add("env-factory", by["env"][1], "env", 0)
    manifest = {"image": ident | {"release": "PROM 4.18"}, "files": files}
    (out / "MANIFEST.json").write_text(json.dumps(manifest, indent=1) + "\n")
    (out / "SHA256SUMS").write_text("".join(f"{f['sha256']}  {f['file']}\n" for f in files))
    return manifest


def check(data=DATA, image=None, assets_d=ASSETS_D):
    """[problem] with the committed data: empty when every file is the manifest's, every asset range has its file
    at the right length, the two segments carry good sums and, given the image, every file is the image's bytes."""
    manifest = json.loads((data / "MANIFEST.json").read_text())
    files = {f["file"]: f for f in manifest["files"]}
    bad = []
    for f in files.values():
        p = data / f["file"]
        if not p.is_file():
            bad.append(f"{f['file']}: missing")
        elif len(p.read_bytes()) != f["bytes"] or sha(p.read_bytes()) != f["sha256"]:
            bad.append(f"{f['file']}: not the manifest's bytes")
    for name, lo, hi in read_ranges(assets_d):
        if files.get(f"{name}.bin", {}).get("bytes") != hi - lo:
            bad.append(f"{name}: assets.d wants {hi - lo} bytes")
    for name, key in (("version", "version.bin"), ("env", "env-factory.bin")):
        try:
            pack.check_segment(name, (data / key).read_bytes())
        except (pack.PackError, OSError) as e:
            bad.append(str(e))
    if image is not None:
        ident, segs = segments_of(image)
        by = {n: (off, d) for n, off, d in segs}
        if ident["sha256"] != manifest["image"]["sha256"]:
            bad.append(f"the image is {ident['sha256']}, the manifest's is {manifest['image']['sha256']}")
        for f in files.values():
            off = by[f["segment"]][0]
            want = by[f["segment"]][1][int(f["segment_offset"], 16):][:f["bytes"]]
            if sha(want) != f["sha256"] or off + int(f["segment_offset"], 16) != int(f["image_offset"], 16):
                bad.append(f"{f['file']}: not the image's bytes at {f['image_offset']}")
    return bad


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    e = sub.add_parser("extract")
    e.add_argument("image", type=pathlib.Path)
    e.add_argument("--out", type=pathlib.Path, default=DATA)
    c = sub.add_parser("check")
    c.add_argument("--image", type=pathlib.Path)
    a = ap.parse_args()
    if a.cmd == "extract":
        a.out.mkdir(parents=True, exist_ok=True)
        m = extract(a.image, a.out)
        print(f"o2data: {len(m['files'])} files, {sum(f['bytes'] for f in m['files'])} bytes, from image {m['image']['sha256'][:8]}")
        return 0
    bad = check(image=a.image)
    for b in bad:
        print("o2data:", b, file=sys.stderr)
    print("o2data: data " + ("FAILS" if bad else "ok"))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
