"""The O2 (ip32) profile: SGI's flash image and the rebuild's, and where each rebuilt item sits.

The other PROM rebuilds keep SGI's function boundaries, so a function is swapped in place. The O2's is idiomatic Rust: each
stage links as one unit and `ip32/prom/*/address-map.txt` says which Rust item does the work of each stock range. This module
packs the user's segments (promkit's unpack, `tools/pack/pack.py`) once as they are and once with the rebuilt stages laid
over them, and reads the maps and the ELF symbols into a harness.Placement: SGI's offset of a function to the rebuild's
address of the item that replaces it. A range whose item was inlined, or has no symbol, has no counterpart and is not
placed. Only the user's segments carry SGI's bytes; nothing of SGI's is stored here.
"""
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
PROM = os.path.join(HERE, "..", "..", "ip32", "prom")
FLASH_BASE = 0xBFC00000
FLASH_SIZE = 0x80000
STAGES = ("sloader", "post1", "firmware")     # the flash segments the rebuild replaces, in flash order
MAPS = {"sloader": "sloader/address-map.txt", "post1": "post1/address-map.txt"}
PROM_JSON = "ip32prom.image.prom.json"
FW_BASE = 0x81000000        # the firmware segment's load address: it runs from RAM, laid out by the regions of the image's json
FW_SIZE = 0x60000
FW_MAPS = os.path.join(PROM, "firmware", "address-map.d")


class O2Error(Exception):
    pass


def norm(name):
    """An item's name as the address maps write it: no generic arguments, no crate prefix."""
    name = re.sub(r"::<.*>$", "", name)
    return re.sub(r"\b(sloader|post1|firmware)::", "", name)


def parse_nm(text):
    """(address, size, name) of each text symbol of `nm -C -n -S --defined-only` output (a symbol with no size has size 0), sorted."""
    out = []
    for line in text.splitlines():
        m = re.match(r"([0-9a-f]{8}) (?:([0-9a-f]{8}) )?[Tt] (.+)$", line)
        if m and not m.group(3).startswith("$"):
            out.append((int(m.group(1), 16), int(m.group(2) or "0", 16), m.group(3)))
    return sorted(set(out))


def parse_nm_data(text):
    """{name: (address, size)} of each data symbol (an initialised, zeroed or read-only object) of `nm -C -n -S --defined-only` output,
    with the crate prefix dropped."""
    out = {}
    for line in text.splitlines():
        m = re.match(r"([0-9a-f]{8}) ([0-9a-f]{8}) [BbDdRr] (.+)$", line)
        if m and not m.group(3).startswith(("$", ".")):
            out[norm(m.group(3))] = (int(m.group(1), 16), int(m.group(2), 16))
    return out


def elf_data_symbols(elf_path):
    nm = os.environ.get("NM", "mips-linux-gnu-nm")
    r = subprocess.run([nm, "-C", "-n", "-S", "--defined-only", elf_path], capture_output=True, text=True)
    if r.returncode:
        raise O2Error("%s failed on %s: %s" % (nm, elf_path, r.stderr.strip()))
    return parse_nm_data(r.stdout)


def elf_symbols(elf_path):
    """The text symbols of an ELF, demangled, by the binutils `nm` that reads big-endian MIPS (NM names it; the toolchain image has one)."""
    nm = os.environ.get("NM", "mips-linux-gnu-nm")
    r = subprocess.run([nm, "-C", "-n", "-S", "--defined-only", elf_path], capture_output=True, text=True)
    if r.returncode:
        raise O2Error("%s failed on %s: %s" % (nm, elf_path, r.stderr.strip()))
    return parse_nm(r.stdout)


def load_map(path, base=FLASH_BASE, size=FLASH_SIZE):
    """[(lo, hi, [item, ...])] of an address map, as offsets from `base`, the ranges in the window base..base+size only."""
    out = []
    with open(path) as f:
        for line in f:
            line = line.split("#")[0].split()
            if len(line) >= 3 and line[0].startswith("0x"):
                lo, hi = int(line[0], 16), int(line[1], 16)
                if base <= lo < base + size:
                    out.append((lo - base, hi - base, line[2].split(",")))
    return out


def extents(syms):
    """{address: length} of each symbol: its size, else up to the next symbol."""
    addrs = sorted({a for a, _, _ in syms})
    nxt = {a: addrs[i + 1] if i + 1 < len(addrs) else a + 4 for i, a in enumerate(addrs)}
    out = {}
    for a, size, _ in syms:
        out[a] = max(out.get(a, 0), size or nxt[a] - a)
    return out


def stage_placement(map_path, syms, sizes, base=FLASH_BASE, size=FLASH_SIZE):
    """For one stage: ({SGI offset: rebuild offset}, {SGI offset: rebuild length}, [(lo, hi)] of the rebuild's code). A function is
    placed when its offset starts a map range whose first item is a symbol of the ELF."""
    by_name = {}
    for addr, _, name in syms:
        by_name.setdefault(norm(name), addr)
    ext = extents(syms)
    start, length = {}, {}
    maps = [map_path] if os.path.isfile(map_path) else sorted(os.path.join(map_path, f) for f in os.listdir(map_path) if f.endswith(".txt"))
    for path in maps:
        for lo, hi, items in load_map(path, base, size):
            if lo in sizes and items[0] in by_name:
                start[lo] = by_name[items[0]] - base
                length[lo] = ext[by_name[items[0]]]
    return start, length, [(a - base, a - base + n) for a, n in ext.items()]


def unpack_json(payload):
    return os.path.join(payload, PROM_JSON) if os.path.isdir(payload) else payload


def images(payload, build):
    """(stock flash, rebuilt flash, [stage names rebuilt]). `payload` is promkit's unpack of the 4.18 image (a directory or its
    ip32prom.image.prom.json); `build` holds each stage's build as STAGE/STAGE.bin and STAGE/STAGE.elf."""
    import pathlib
    sys.path.insert(0, os.path.join(HERE, "..", "pack"))
    import pack
    js = pathlib.Path(unpack_json(payload))
    stock = pack.pack(js, {}, set(), {}, None)
    rebuilt = {s: pathlib.Path(build) / s / (s + ".bin") for s in STAGES if (pathlib.Path(build) / s / (s + ".bin")).exists()}
    if "sloader" not in rebuilt:
        raise O2Error("%s has no sloader/sloader.bin" % build)
    return stock, pack.pack(js, rebuilt, set(), {}, None), list(rebuilt)


def placement(build, stages, sizes):
    """(start, reserved, lengths) over the stages that have a map and an ELF."""
    start, reserved, lengths = {}, [], {}
    for s in stages:
        if s not in MAPS:
            continue
        syms = elf_symbols(os.path.join(build, s, s + ".elf"))
        st, ln, res = stage_placement(os.path.join(PROM, MAPS[s]), syms, sizes)
        start.update(st)
        lengths.update(ln)
        reserved += res
    return start, reserved, lengths


def fw_images(payload, build):
    """(SGI's firmware at its run-time addresses, the rebuild's), each as FW_SIZE bytes where offset = address - FW_BASE. Both segments
    are laid out by the regions of the payload's json: the rebuild keeps SGI's chunk addresses and lengths."""
    import json
    js = os.path.join(unpack_json(payload))
    top = os.path.dirname(js)
    regions = next(s for s in json.load(open(js))["segments"] if s["name"] == "firmware")["regions"]

    def flat(segment):
        out = bytearray(FW_SIZE)
        for r in regions:
            at, src, n = (int(r[k], 0) for k in ("address", "offset", "length"))
            out[at - FW_BASE:at - FW_BASE + n] = segment[src:src + n]
        return bytes(out)

    ours = os.path.join(build, "firmware", "firmware.bin")
    if not os.path.exists(ours):
        raise O2Error("%s has no firmware/firmware.bin" % build)
    return flat(open(os.path.join(top, "segments", "firmware.bin"), "rb").read()), flat(open(ours, "rb").read())


# The firmware's zeroed statics start where the segment's file image ends: RAM no image bytes back.
FW_BSS = (0xFFFFFFFF81060000, 0xFFFFFFFF81080000)


def fw_data(build):
    """The firmware rebuild's data symbols and the RAM window its statics sit in."""
    return elf_data_symbols(os.path.join(build, "firmware", "firmware.elf")), [FW_BSS]


def fw_placement(build, sizes):
    """(start, reserved, lengths) of the firmware's items, from firmware/address-map.d and the ELF's symbols."""
    start, lengths, reserved = stage_placement(FW_MAPS, elf_symbols(os.path.join(build, "firmware", "firmware.elf")), sizes, FW_BASE, FW_SIZE)
    return start, reserved, lengths
