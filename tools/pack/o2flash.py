#!/usr/bin/env python3
"""Check that a built O2 flash image can be put into a real O2, and make the serial recovery file for it.

    o2flash.py check IMAGE [--stock STOCK]    each route's verdict; exit status 1 when the image itself is bad
    o2flash.py hex IMAGE OUT.hex --stock STOCK   Intel HEX for the stock first stage's serial recovery loader
    o2flash.py env IMAGE OUT --env NAME=VALUE... the image with its variables replaced by the defaults and these

STOCK is the stock image the target holds: SGI's `ip32prom.image` (with its 0x100-byte `PROM` header) or a raw
flash dump. The procedure is docs/designs/o2-flash-install.md. The routes:

  programmer  the 512 KiB file as it is, written to the part with an external programmer.
  serial      the first stage's recovery loader (UART A, Intel HEX). It refuses addresses below flash 0x4000,
              so it can only carry an image whose first 16 KiB is the stock first stage, byte for byte.
  SGI's own   unknown: IRIX's `flashinst` takes a container with a `PROM` header, which is not built here.
"""
import argparse
import pathlib
import struct
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import dualpack  # noqa: E402
import pack  # noqa: E402

FLASH_BASE = 0xBFC00000
SERIAL_FLOOR = 0x4000       # the loader's page switch fails with `A` below 0xbfc04000
PAGE = 256
RECORD = 64                 # a record of more than 81 data bytes overruns the loader's frame
CONTAINER = 0x100
SEGMENTS = ("sloader", "env", "post1", "firmware", "version")


def stock_flash(data):
    """The flash contents of a stock file: SGI's installer image without its header, or a raw dump, padded with 0xff."""
    if data[:4] == b"PROM":
        if len(data) < CONTAINER or CONTAINER + struct.unpack(">I", data[12:16])[0] != len(data):
            raise SystemExit("o2flash: the stock file's PROM header does not give its length")
        data = data[CONTAINER:]
    if len(data) > pack.FLASH_SIZE:
        raise SystemExit("o2flash: the stock file is larger than the part")
    return data + bytes([pack.FILL]) * (pack.FLASH_SIZE - len(data))


def programmed_end(flash):
    """The first page boundary after the last byte that is not erased."""
    n = len(flash.rstrip(bytes([pack.FILL])))
    return pack.align_up(n, PAGE)


def with_env(image, seeds):
    """`image` with its env slot rewritten as the PROM writes it: the factory defaults, `seeds` over them."""
    at = dualpack.find_segment(image, "env")
    post1 = dualpack.find_segment(image, "post1")
    if at is None or post1 is None:
        raise SystemExit("o2flash: no env segment before post1 in the image")
    seg = pack.env_segment(*pack.load_env_record(pathlib.Path(pack.__file__).with_name("env-record.json")), seeds)
    return image[:at] + seg + bytes([pack.FILL]) * (post1 - at - len(seg)) + image[post1:]


def env_variables(image):
    at = dualpack.find_segment(image, "env")
    if at is None:
        return []
    body = dualpack.segment_at(image, at)[0x40:-4]
    out = []
    for item in body.split(b"\0"):
        if not item:
            break
        out.append(item.decode("latin-1"))
    return out


def serial_plan(image, stock):
    """(first, end) flash offsets the loader must write, or a reason it cannot carry this image."""
    if stock is None:
        return "needs --stock: the first 16 KiB must equal the installed first stage"
    if image[:SERIAL_FLOOR] != stock[:SERIAL_FLOOR]:
        n = sum(a != b for a, b in zip(image[:SERIAL_FLOOR], stock[:SERIAL_FLOOR]))
        return f"the first 16 KiB differs from the stock first stage in {n} bytes, and the loader refuses addresses below 0x4000"
    # the stock bytes past our image's end must be overwritten as well, and the page after the last one is never programmed
    end = max(programmed_end(image), programmed_end(stock))
    if end >= pack.FLASH_SIZE:
        return "the last flash page holds data, and the loader never programs the last page it is given"
    return SERIAL_FLOOR, end


def check(image, stock=None):
    """[(what, verdict, detail)]; verdict is ok, FAIL, refused or unknown."""
    out = []
    out.append(("size", "ok" if len(image) == pack.FLASH_SIZE else "FAIL",
                f"{len(image)} bytes, the part holds {pack.FLASH_SIZE}"))
    bad = []
    for name in SEGMENTS:
        at = dualpack.find_segment(image, name)
        try:
            if at is None:
                raise pack.PackError("not found")
            pack.check_segment(name, dualpack.segment_at(image, at))
        except pack.PackError as e:
            bad.append(f"{name}: {e}")
    out.append(("segment sums", "FAIL" if bad else "ok", "; ".join(bad) or "every segment's header and body sum is good"))
    env = env_variables(image)
    out.append(("environment", "ok", f"{len(env)} variables replace the target's: " + " ".join(env) if env else "none seeded; the PROM starts with its defaults"))
    out.append(("programmer", "FAIL" if len(image) != pack.FLASH_SIZE else "ok", "write all 524,288 bytes at offset 0"))
    plan = serial_plan(image, stock)
    if isinstance(plan, str):
        out.append(("serial loader", "refused", plan))
    else:
        out.append(("serial loader", "ok", f"pages {plan[0]:#x} to {plan[1]:#x} ({(plan[1] - plan[0]) // PAGE} pages)"))
    # chips software/firmware/ip32/prom-software.md has the header; no container writer yet
    out.append(("SGI's own tool", "unknown", "IRIX flashinst writes a container with a PROM header, which is not built here"))
    return out


def hex_record(addr, kind, data):
    body = bytes([len(data), addr >> 8 & 0xFF, addr & 0xFF, kind]) + bytes(data)
    return ":" + (body + bytes([-sum(body) & 0xFF])).hex().upper()


def intel_hex(image, stock):
    """The records the stock loader takes. Whole pages in order, so no page keeps stale buffer bytes, then one byte in
    the page after the last, because the loader programs a page only when a later record pushes it out."""
    plan = serial_plan(image, stock)
    if isinstance(plan, str):
        raise SystemExit("o2flash: no serial file: " + plan)
    if len(image) != pack.FLASH_SIZE:
        raise SystemExit("o2flash: the image is not the size of the part")
    first, end = plan
    lines, window = [], None
    for at in list(range(first, end, RECORD)) + [end]:
        if at >> 16 != window:
            window = at >> 16
            lines.append(hex_record(0, 4, struct.pack(">H", (FLASH_BASE >> 16) + window)))
        chunk = image[at:at + RECORD] if at < end else b"\xff"
        lines.append(hex_record(at & 0xFFFF, 0, chunk))
    lines.append(hex_record(0, 1, b""))
    return "\n".join(lines) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("check")
    c.add_argument("image", type=pathlib.Path)
    c.add_argument("--stock", type=pathlib.Path)
    h = sub.add_parser("hex")
    h.add_argument("image", type=pathlib.Path)
    h.add_argument("out", type=pathlib.Path)
    h.add_argument("--stock", type=pathlib.Path, required=True)
    e = sub.add_parser("env")
    e.add_argument("image", type=pathlib.Path)
    e.add_argument("out", type=pathlib.Path)
    e.add_argument("--env", action="append", required=True, metavar="NAME=VALUE")
    a = ap.parse_args()
    if a.cmd == "env":
        a.out.write_bytes(with_env(a.image.read_bytes(), dict(v.split("=", 1) for v in a.env)))
        return
    image = a.image.read_bytes()
    stock = stock_flash(a.stock.read_bytes()) if a.stock else None
    if a.cmd == "check":
        results = check(image, stock)
        for what, verdict, detail in results:
            print(f"{what:15} {verdict:8} {detail}")
        sys.exit(1 if any(v == "FAIL" for _, v, _ in results) else 0)
    else:
        a.out.write_text(intel_hex(image, stock))


if __name__ == "__main__":
    main()
