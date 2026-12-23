#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Pack O2 PROM segments into a 512 KiB flash image.

    pack.py PROM.json OUT [--replace NAME=FILE]... [--fix NAME]...
                          [--env NAME=VALUE]... [--keep-env]
                          [--append NAME=FILE]... [--size]

PROM.json is either the committed layout (ip32/prom/layout.json), which names each
segment's data file or the module that builds it, or a promkit `sgi-prom` file
(promkit unpack), whose segments are read from the files it names, in its order.
--replace swaps a segment's bytes for FILE, and a layout's built segments must be
replaced. A replaced segment has its two sums recomputed (the linker
leaves them zero); every other segment must already carry good sums, and the
packer refuses the image otherwise. --fix NAME recomputes the sums of an
unreplaced segment too.

--append NAME=FILE adds a segment after the last one, with FILE as its body. The O2's NT ARC layer
is such a segment: the PROM finds it by name and copies the body to RAM. --size writes nothing and says
how much of the flash the image needs.

--env NAME=VALUE seeds a variable in the env segment, written in the layout
the PROM itself writes on first boot (the stock segment's layout is
rewritten by the PROM, so a seeded flash must not use it).
"""
import argparse
import hashlib
import json
import pathlib
import struct
import sys

FLASH_SIZE = 0x80000
SEGMENT_ALIGN = 0x200
FILL = 0xFF
HEADER_WORDS = 16
MAGIC = b"SHDR"

# The env segment as the PROM writes it, recorded from a stock 4.18 run's
# read-back flash (tools/pack/env-record.md): header, then the default
# variables in order, then zero fill to the body's last word.
ENV_LENGTH = 0x3F0
ENV_BODY_START = 0x40
ENV_BODY_END = ENV_LENGTH - 4  # the last word balances the body


class PackError(Exception):
    pass


def words(data: bytes) -> list[int]:
    return list(struct.unpack(f">{len(data) // 4}I", data))


def word_sum(data: bytes) -> int:
    return sum(words(data)) & 0xFFFFFFFF


def header_good(seg: bytes) -> bool:
    return len(seg) >= 0x40 and seg[8:12] == MAGIC and word_sum(seg[:0x40]) == 0


def body_good(seg: bytes) -> bool:
    return word_sum(seg[0x40:]) == 0


def seg_length(seg: bytes) -> int:
    return struct.unpack(">I", seg[12:16])[0]


def fix_sums(seg: bytes) -> bytes:
    """Return seg with the header balance word (+0x3c) and the last body word set."""
    if len(seg) % 4 or len(seg) < 0x44 or seg[8:12] != MAGIC:
        raise PackError("not a segment: length not a word multiple or no SHDR")
    if seg_length(seg) != len(seg):
        raise PackError(
            f"header length {seg_length(seg):#x} is not the segment's {len(seg):#x}")
    out = bytearray(seg)
    out[-4:] = b"\0\0\0\0"
    out[-4:] = struct.pack(">I", -word_sum(bytes(out[0x40:])) & 0xFFFFFFFF)
    out[0x3C:0x40] = b"\0\0\0\0"
    out[0x3C:0x40] = struct.pack(">I", -word_sum(bytes(out[:0x40])) & 0xFFFFFFFF)
    return bytes(out)


def check_segment(name: str, seg: bytes) -> None:
    """Header and body sums over the segment's own length; bytes after it (the
    erased tail of a rewritten env slot) are not part of it."""
    if len(seg) >= 0x40 and seg_length(seg) < len(seg):
        seg = seg[:seg_length(seg)]
    if not header_good(seg):
        raise PackError(f"{name}: header sum or SHDR magic is wrong")
    if not body_good(seg):
        raise PackError(f"{name}: body sum is wrong")
    if seg_length(seg) != len(seg):
        raise PackError(f"{name}: header length {seg_length(seg):#x}, "
                        f"file {len(seg):#x}")


def align_up(n: int, a: int) -> int:
    return (n + a - 1) // a * a


def layout(segments: list[bytes]) -> list[int]:
    """Flash offset of each segment: the next 0x200 boundary after the last.
    The code is linked for these offsets, so a segment that changes length
    moves its successors and the image is refused by the checks that follow."""
    offsets, at = [], 0
    for seg in segments:
        offsets.append(at)
        at = align_up(at + len(seg), SEGMENT_ALIGN)
    return offsets


def flash_used(segments: list[bytes]) -> int:
    """Bytes of the part the segments take, which may be more than it has."""
    return align_up(layout(segments)[-1] + len(segments[-1]), SEGMENT_ALIGN)


def build_flash(segments: list[bytes]) -> bytes:
    """Gaps, and the tail after the last segment up to its 0x200 boundary, are
    zero; the rest of the part is 0xff."""
    offsets = layout(segments)
    end = flash_used(segments)
    if end > FLASH_SIZE:
        raise PackError(f"segments need {end:#x} bytes, flash is {FLASH_SIZE:#x}")
    flash = bytearray(bytes([FILL]) * FLASH_SIZE)
    flash[:end] = bytes(end)
    for off, seg in zip(offsets, segments):
        flash[off:off + len(seg)] = seg
    return bytes(flash)


def env_segment(header: bytes, defaults: list[str], seeds: dict[str, str]) -> bytes:
    """A PROM-layout env segment: the defaults in order, seeded ones replaced in
    place, new ones appended."""
    names = [d.partition("=")[0] for d in defaults]
    out = [f"{n}={seeds[n]}" if n in seeds else d for n, d in zip(names, defaults)]
    out += [f"{k}={v}" for k, v in seeds.items() if k not in names]
    blob = b"".join(v.encode() + b"\0" for v in out)
    room = ENV_BODY_END - ENV_BODY_START
    if len(blob) > room:
        raise PackError(f"env variables need {len(blob)} bytes, room is {room}")
    seg = bytearray(header + bytes(ENV_LENGTH - len(header)))
    seg[ENV_BODY_START:ENV_BODY_END] = blob + bytes(room - len(blob))
    return fix_sums(bytes(seg[:ENV_LENGTH]))


def load_env_record(path: pathlib.Path) -> tuple[bytes, list[str]]:
    rec = json.loads(path.read_text())
    return bytes.fromhex(rec["header"]), rec["defaults"]


LAYOUT_SCHEMA = "shoji-o2-layout"


def load_segments(prom_json: pathlib.Path) -> list[tuple[str, bytes | None]]:
    """(name, bytes) for each segment, in flash order, from a layout or a promkit file. A layout's built
    segment has no bytes yet (None): the caller supplies it."""
    prom = json.loads(prom_json.read_text())
    if prom.get("schema") == LAYOUT_SCHEMA and prom.get("version") == 1:
        return [(s["name"], (prom_json.parent / s["file"]).read_bytes() if "file" in s else None)
                for s in prom["segments"]]
    if prom.get("schema") != "sgi-prom" or prom.get("version") != 1:
        raise PackError(f"{prom_json}: not a {LAYOUT_SCHEMA} or sgi-prom version 1 file")
    return [(s["name"], (prom_json.parent / s["file"]).read_bytes())
            for s in prom["segments"]]


def load_offsets(prom_json: pathlib.Path) -> dict[str, int]:
    """The flash offsets a layout pins (the code is linked for them); a promkit file pins none."""
    prom = json.loads(prom_json.read_text())
    if prom.get("schema") != LAYOUT_SCHEMA:
        return {}
    return {s["name"]: int(s["offset"], 16) for s in prom["segments"] if "offset" in s}


def appended_segment(name: str, body: bytes) -> bytes:
    """A segment with SGI's header around `body`: type byte 0, the name at +0x14, the last word kept for the balance."""
    body = body + bytes(-len(body) % 4) + bytes(4)
    head = bytearray(0x40)
    head[8:12] = MAGIC
    head[12:16] = struct.pack(">I", 0x40 + len(body))
    head[16:20] = bytes([len(name), 4, 0, 0])
    head[20:20 + len(name)] = name.encode()
    head[0x34:0x37] = b"1.0"
    return fix_sums(bytes(head) + body)


def pack(prom_json: pathlib.Path, replace: dict[str, pathlib.Path],
         fix: set[str], env_seeds: dict[str, str],
         env_record: pathlib.Path | None,
         append: list[tuple[str, pathlib.Path]] = (),
         size_only: bool = False) -> bytes | int:
    segs = load_segments(prom_json)
    names = [n for n, _ in segs]
    for n in list(replace) + list(fix):
        if n not in names:
            raise PackError(f"no segment {n!r}; the image has {', '.join(names)}")
    final = []
    for name, data in segs:
        if name in replace:
            data = fix_sums(replace[name].read_bytes())
        elif data is None:
            raise PackError(f"segment {name!r} is built, not data: pass --replace {name}=FILE")
        elif name in fix:
            data = fix_sums(data)
        if name == "env" and env_seeds:
            header, defaults = load_env_record(env_record)
            slot = len(data)
            data = env_segment(header, defaults, env_seeds)
            # The PROM leaves the rest of the slot erased when it rewrites env.
            data += bytes([FILL]) * (slot - len(data))
        check_segment(name, data)
        final.append(data)
    for name, path in append:
        seg = appended_segment(name, path.read_bytes())
        check_segment(name, seg)
        final.append(seg)
    for (name, _), at in zip(segs, layout(final)):
        pinned = load_offsets(prom_json).get(name)
        if pinned is not None and pinned != at:
            raise PackError(f"{name} would sit at {at:#x}, the layout pins {pinned:#x}: the segment before it outgrew its slot")
    return flash_used(final) if size_only else build_flash(final)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("prom_json", type=pathlib.Path)
    ap.add_argument("out", type=pathlib.Path)
    ap.add_argument("--replace", action="append", default=[], metavar="NAME=FILE")
    ap.add_argument("--fix", action="append", default=[], metavar="NAME")
    ap.add_argument("--env", action="append", default=[], metavar="NAME=VALUE")
    ap.add_argument("--append", action="append", default=[], metavar="NAME=FILE")
    ap.add_argument("--size", action="store_true", help="say what the image needs of the flash and write nothing")
    ap.add_argument("--env-record", type=pathlib.Path,
                    default=pathlib.Path(__file__).with_name("env-record.json"))
    a = ap.parse_args()
    try:
        flash = pack(
            a.prom_json,
            {k: pathlib.Path(v) for k, _, v in (r.partition("=") for r in a.replace)},
            set(a.fix),
            {k: v for k, _, v in (e.partition("=") for e in a.env)},
            a.env_record,
            [(n, pathlib.Path(f)) for n, _, f in (r.partition("=") for r in a.append)],
            a.size)
    except PackError as e:
        print(f"pack: {e}", file=sys.stderr)
        return 1
    if a.size:
        over = "over by" if flash > FLASH_SIZE else "to spare"
        print(f"flash: {flash:#x} of {FLASH_SIZE:#x} bytes, {abs(FLASH_SIZE - flash):#x} {over}")
        return 0
    a.out.write_bytes(flash)
    print(f"{hashlib.sha256(flash).hexdigest()}  {a.out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
