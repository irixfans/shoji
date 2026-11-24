"""Record SGI's program loader under Unicorn: the ARCS Load, Invoke and Execute entries and the private entries,
the load list, and the COFF and a.out readers. The services around them (the ARCS I/O calls, the memory allocator,
the string tables, the relocating loader, the ELF loaders) are scripted. Writes tests/arcs_loader_stock.txt,
which loader_tests.rs replays.

    tools/re-run --workspace DIR python3 rec/arcs_loader.py > arcs_loader_stock.txt

DIR/rec holds uc.py, loader_world.py, fw418.flat (the 4.18 firmware segment at its run-time addresses) and this script.
"""
import struct
import sys

sys.path.insert(0, "/work/rec")
from loader_world import run_scenario

IMAGE = open("/work/rec/fw418.flat", "rb").read()

SCENARIOS = []


def scen(name):
    def deco(fn):
        SCENARIOS.append((name, fn))
        return fn

    return deco


def be32(*v):
    return b"".join(struct.pack(">I", x & 0xFFFFFFFF) for x in v)


def be16(*v):
    return b"".join(struct.pack(">H", x & 0xFFFF) for x in v)


def cstr(s):
    return s.encode() + b"\0"


class S:
    """Builds the lines of one scenario."""

    def __init__(self):
        self.lines = []

    def add(self, *l):
        self.lines.extend(l)
        return self

    def wb(self, addr, data):
        self.lines.append("WB %#x %s" % (addr, data.hex()))
        return self

    def w32(self, addr, v):
        self.lines.append("W32 %#x %s" % (addr, v if isinstance(v, str) else "%#x" % v))
        return self

    def string(self, addr, text):
        return self.wb(addr, cstr(text))

    def var(self, name, v):
        self.lines.append("VAR %s %s" % (name, v if isinstance(v, str) else "%#x" % v))
        return self

    def svc(self, name, *vals):
        self.lines.append("SVC %s %s" % (name, ",".join(v if isinstance(v, str) else "%#x" % v for v in vals)))
        return self

    def call(self, name, *args):
        self.lines.append("CALL %s %s" % (name, " ".join(a if isinstance(a, str) else "%#x" % a for a in args)))
        return self


LOAD_VARS = "OPPOSITE_ENDIAN FIXED_ADDRESS LOAD_STARTED LOAD_LIST LOAD_NEWEST DEBUG_NODE DEBUG_FILE"
PATH = 0x81500000
BUF = 0x81500400
OUT = 0x81501000
LOW = 0x81501010


# ---------------------------------------------------------------- the load list

@scen("list-init")
def _():
    s = S()
    for n, v in (("LOAD_LIST", 5), ("LOAD_NEWEST", 6), ("DEBUG_FILE", 1), ("DEBUG_NODE", 7), ("OPPOSITE_ENDIAN", 1)):
        s.var(n, v)
    s.add("WATCHVAR " + LOAD_VARS)
    s.call("loader_list_init")
    return s


def descriptor(base, pages, typ=3):
    return be32(typ, base, pages)


@scen("add-node-empty")
def _():
    s = S().add("WATCHVAR " + LOAD_VARS, "WATCHMEM 0x81400000 0x40")
    s.svc("split_descriptor_type", 0x81700000)
    s.call("add_node", 0x80200123, 0x2001)
    s.call("add_node", 0x80300000, 0x1000)
    s.svc("split_descriptor_type", 0)
    s.call("add_node", 0x80400000, 0x10)
    return s


@scen("add-node-fails")
def _():
    s = S().add("WATCHVAR " + LOAD_VARS, "WATCHMEM 0x81400000 0x40")
    s.svc("split_descriptor_type", 0x81700000, 0, 0x81700020)
    s.call("add_node", 0x80200000, 0x1000)
    s.call("add_node", 0x80300000, 0x1000)
    s.call("add_node", 0x80400000, 0x1000)
    s.add("MALLOCFAIL 3")
    s.call("add_node", 0x80500000, 0x1000)
    return s


@scen("add-node-first-descriptor-fails")
def _():
    s = S().add("WATCHVAR " + LOAD_VARS)
    s.svc("split_descriptor_type", 0)
    s.call("add_node", 0x80200000, 0x1000)
    s.add("MALLOCFAIL 0")
    s.call("add_node", 0x80200000, 0x1000)
    return s


@scen("add-node-debug-file")
def _():
    s = S().add("WATCHVAR " + LOAD_VARS)
    s.var("DEBUG_FILE", 1)
    s.svc("split_descriptor_type", 0x81700000)
    s.call("add_node", 0x80200000, 0x1000)
    s.call("add_node", 0x80300000, 0x1000)
    return s


def build_list(s, n):
    """n nodes in the list: node i at 0x81600000 + 0x20 i, descriptor at 0x81610000 + 0x20 i."""
    for i in range(n):
        node, desc = 0x81600000 + 0x20 * i, 0x81610000 + 0x20 * i
        s.w32(node, 0x81600000 + 0x20 * (i + 1) if i + 1 < n else 0)
        s.w32(node + 4, desc)
        s.w32(node + 8, 0x80200000 + 0x100000 * i)
        s.wb(desc, descriptor(0x200 + 0x100 * i, 0x20))
    if n:
        s.var("LOAD_LIST", 0x81600000)
        s.var("LOAD_NEWEST", 0x81600000 + 0x20 * (n - 1))


@scen("free-node")
def _():
    s = S().add("WATCHVAR " + LOAD_VARS)
    build_list(s, 3)
    s.svc("free_descriptor_range", 0)
    s.call("free_node", 0x81600040)  # last
    s.call("free_node", 0x81600000)  # first
    s.call("free_node", 0x81600000)  # not in the list any more
    s.call("free_node", 0x81600020)  # the only one left, which now is the head
    return s


@scen("free-node-middle-and-errors")
def _():
    s = S().add("WATCHVAR " + LOAD_VARS)
    build_list(s, 4)
    s.svc("free_descriptor_range", 1, 0)
    s.call("free_node", 0x81600000)  # head: the descriptor free fails
    s.call("free_node", 0x81600020)  # middle: fails? (second answer is 0 and sticks)
    s.call("free_node", 0x81600060)
    s.call("free_node", 0x81600099)
    return s


@scen("free-node-middle-fails")
def _():
    s = S().add("WATCHVAR " + LOAD_VARS)
    build_list(s, 3)
    s.svc("free_descriptor_range", 1)
    s.call("free_node", 0x81600020)
    s.call("free_node", 0x81600000)
    return s


@scen("note-pages")
def _():
    s = S().add("WATCHVAR " + LOAD_VARS)
    s.svc("split_descriptor_type", 0x81700000, 0)
    s.call("note_pages", 0x80201234, 0)
    s.call("note_pages", 0x80201234, 0x80205000)
    s.call("note_pages", 0x80201234, 0x80205000)
    return s


@scen("cannot-load")
def _():
    s = S()
    s.string(PATH, "/unix")
    s.string(0x81500100, "bad %s %d 0x%x")
    s.string(0x81500200, "deep")
    s.call("cannot_load", PATH, 0x81500100, 0x81500200, 7, 0xabc)
    s.string(0x81500300, "plain.")
    s.call("cannot_load", PATH, 0x81500300, 1, 2, 3)
    return s



# ---------------------------------------------------------------- COFF and a.out files

def coff(sections, tsize=0, dsize=0, bsize=0, entry=0, text_start=0, data_start=0, bss_start=0, symptr=0, nsyms=0,
         magic=0x160, aout_magic=0x107, little=False, extra=b""):
    """A MIPS COFF file header, a.out header and section headers (name, paddr, vaddr, size, scnptr, relptr, nreloc, flags),
    in the order of the file; `little` writes every field in the other byte order."""
    P32, P16 = (lambda *v: b"".join(struct.pack("<I", x & 0xFFFFFFFF) for x in v)), (lambda *v: b"".join(struct.pack("<H", x & 0xFFFF) for x in v))
    if not little:
        P32, P16 = be32, be16
    head = P16(magic, len(sections)) + P32(0, symptr, nsyms) + P16(0x38, 0)
    aout = P16(aout_magic, 0) + P32(tsize, dsize, bsize, entry, text_start, data_start, bss_start, 0, 0, 0, 0, 0, 0)
    assert len(head) == 20 and len(aout) == 56, (len(head), len(aout))
    table = b""
    for name, paddr, vaddr, size, scnptr, relptr, nreloc, flags in sections:
        table += name.ljust(8, b"\0") + P32(paddr, vaddr, size, scnptr, relptr, 0) + P16(nreloc, 0) + P32(flags)
    return head + aout + table + extra


def padto(data, n):
    return data + bytes(n - len(data))


TEXT_AT, DATA_AT, BSS_AT = 0x80300000, 0x80310000, 0x80320000
STYP_TEXT, STYP_DATA, STYP_BSS, STYP_RDATA = 0x20, 0x40, 0x80, 0x100


def omagic_file(little=False, aout_magic=0x107, magic=None, bss=0x40, text=None, data=None):
    text = text if text is not None else bytes(range(1, 0x41))
    data = data if data is not None else bytes(range(0x80, 0x80 + 0x20))
    sections = [(b".text", TEXT_AT, TEXT_AT, len(text), 0x100, 0, 0, STYP_TEXT),
                (b".data", DATA_AT, DATA_AT, len(data), 0x200, 0, 0, STYP_DATA),
                (b".bss", BSS_AT, BSS_AT, bss, 0, 0, 0, STYP_BSS)]
    hdr = coff(sections, len(text), len(data), bss, TEXT_AT + 8, TEXT_AT, DATA_AT, BSS_AT, little=little, aout_magic=aout_magic,
               **({"magic": magic} if magic is not None else ({"magic": 0x162} if little else {})))
    return padto(hdr, 0x100) + padto(text, 0x100) + data


def loadbin_common(s, image, *, debug=0, verbose=0):
    s.add("FILE " + image.hex())
    s.var("DEBUG", debug).var("VERBOSE", verbose)
    s.svc("fits_free_memory", 0x81700000).svc("split_descriptor_type", 0x81700000)
    s.string(PATH, "scsi(0)disk(1)partition(8)/unix")
    s.add("WATCHVAR " + LOAD_VARS, "WATCHMEM %#x 0x50" % TEXT_AT, "WATCHMEM %#x 0x30" % DATA_AT, "WATCHMEM %#x 0x50" % BSS_AT,
          "WATCHMEM %#x 8" % OUT, "WATCHMEM 0x81400000 0x60")
    # dirty the bss so that its clearing shows
    s.wb(BSS_AT, bytes([0xAA] * 0x50)).wb(TEXT_AT + 0x40, bytes([0xBB] * 0x10))
    return s


@scen("loadbin-omagic")
def _():
    s = loadbin_common(S(), omagic_file())
    s.call("loadbin", PATH, OUT, 0x80200000)
    return s


@scen("loadbin-omagic-verbose")
def _():
    s = loadbin_common(S(), omagic_file(), debug=1, verbose=1)
    s.call("loadbin", PATH, OUT, 0x80200000)
    return s


@scen("loadbin-opposite-endian")
def _():
    s = loadbin_common(S(), omagic_file(little=True), debug=1)
    s.call("loadbin", PATH, OUT, 0x80200000)
    return s


@scen("loadbin-opposite-endian-other-magics")
def _():
    s = S()
    first = True
    for magic in (0x166, 0x142, 0x162):
        s = loadbin_common(s, omagic_file(little=True, magic=magic))
        s.call("loadbin", PATH, OUT, 0x80200000)
    return s


@scen("loadbin-big-endian-magics")
def _():
    s = S()
    for magic in (0x163, 0x140, 0x160):
        s = loadbin_common(s, omagic_file(magic=magic))
        s.call("loadbin", PATH, OUT, 0x80200000)
    return s


@scen("loadbin-bad-magic")
def _():
    s = loadbin_common(S(), omagic_file(magic=0x1234))
    s.call("loadbin", PATH, OUT, 0x80200000)
    s.add("FILE " + omagic_file(magic=0x6001).hex())
    s.call("loadbin", PATH, OUT, 0x80200000)
    return s


@scen("loadbin-open-errors")
def _():
    s = loadbin_common(S(), omagic_file())
    s.svc("Open", 7)
    s.call("loadbin", PATH, OUT, 0x80200000)
    s.svc("Open", 5)
    s.svc("prompt_retry", 0)
    s.call("loadbin", PATH, OUT, 0x80200000)
    return s


@scen("loadbin-open-busy-retries")
def _():
    s = loadbin_common(S(), omagic_file(), verbose=1)
    s.svc("Open", 5, 5, 0)
    s.svc("prompt_retry", 1)
    s.call("loadbin", PATH, OUT, 0x80200000)
    return s


@scen("loadbin-open-busy-gives-up")
def _():
    s = loadbin_common(S(), omagic_file())
    s.svc("Open", 5)
    s.svc("prompt_retry", 1)
    s.call("loadbin", PATH, OUT, 0x80200000)
    return s


@scen("loadbin-no-memory")
def _():
    s = loadbin_common(S(), omagic_file())
    s.add("MALLOCFAIL 0")
    s.call("loadbin", PATH, OUT, 0x80200000)
    return s


@scen("loadbin-no-memory-for-sections")
def _():
    s = loadbin_common(S(), omagic_file())
    s.add("MALLOCFAIL 1")
    s.call("loadbin", PATH, OUT, 0x80200000)
    return s


@scen("loadbin-read-errors")
def _():
    s = loadbin_common(S(), omagic_file())
    for seq in ((8,), (0, 8), (0, 0, 8)):
        s.svc("Read", *seq)
        s.add("FILE " + omagic_file().hex())
        s.call("loadbin", PATH, OUT, 0x80200000)
    return s


@scen("loadbin-short-files")
def _():
    s = loadbin_common(S(), omagic_file())
    img = omagic_file()
    for n in (3, 5, 0x30, 0x4c, 0x4c + 0x20, 0x4c + 0x78, 0x100, 0x140):
        s.add("FILE " + img[:n].hex())
        s.call("loadbin", PATH, OUT, 0x80200000)
    return s


@scen("loadbin-elf")
def _():
    s = loadbin_common(S(), b"\x7fELF\x01" + bytes(0x80), debug=1)
    s.svc("load_elf32", 0x1234)
    s.call("loadbin", PATH, OUT, 0x80200000)
    s.add("FILE " + (b"\x7fELF\x02" + bytes(0x80)).hex())
    s.svc("load_elf64", 0)
    s.call("loadbin", PATH, OUT, 0x80200000)
    s.add("FILE " + (b"\x7fELF\x03" + bytes(0x80)).hex())
    s.call("loadbin", PATH, OUT, 0x80200000)
    s.add("FILE " + (b"\x7fELG\x01" + bytes(0x80)).hex())
    s.call("loadbin", PATH, OUT, 0x80200000)
    return s


@scen("loadbin-no-room")
def _():
    s = loadbin_common(S(), omagic_file())
    s.svc("fits_free_memory", 0)
    s.call("loadbin", PATH, OUT, 0x80200000)
    return s


@scen("loadbin-omagic-errors")
def _():
    s = S()
    s = loadbin_common(s, omagic_file(aout_magic=0x108), debug=1, verbose=1)
    s.call("loadbin", PATH, OUT, 0x80200000)
    s.add("FILE " + omagic_file().hex())
    s.svc("Seek", 7)
    s.call("loadbin", PATH, OUT, 0x80200000)
    s.svc("Seek", 0)
    for seq in ((1,), (0, 1), (0, 0, 1), (0, 0, 0, 1)):  # text, data, bss: the range check refuses
        s.svc("range_unusable", *seq)
        s.add("FILE " + omagic_file().hex())
        s.call("loadbin", PATH, OUT, 0x80200000)
    s.svc("range_unusable", 0)
    for seq in ((0, 0, 0, 0, 8), (0, 0, 0, 0, 0, 8)):
        pass
    s.svc("Read", 0, 0, 0, 8)
    s.add("FILE " + omagic_file().hex())
    s.call("loadbin", PATH, OUT, 0x80200000)
    s.svc("Read", 0, 0, 0, 0, 8)
    s.add("FILE " + omagic_file().hex())
    s.call("loadbin", PATH, OUT, 0x80200000)
    # the file ends inside the text and the data
    s.svc("Read", 0)
    s.add("FILE " + omagic_file()[:0x130].hex())
    s.call("loadbin", PATH, OUT, 0x80200000)
    s.add("FILE " + omagic_file()[:0x210].hex())
    s.call("loadbin", PATH, OUT, 0x80200000)
    s.svc("split_descriptor_type", 0)
    s.add("FILE " + omagic_file().hex())
    s.call("loadbin", PATH, OUT, 0x80200000)
    return s


@scen("loadbin-fixed-address-with-relocations")
def _():
    text = bytes(range(1, 0x41))
    sections = [(b".text", TEXT_AT, TEXT_AT, 0x40, 0x100, 0x200, 2, STYP_TEXT), (b".data", DATA_AT, DATA_AT, 0x20, 0x200, 0, 0, STYP_DATA)]
    hdr = coff(sections, 0x40, 0x20, 0, TEXT_AT + 8, TEXT_AT, DATA_AT, BSS_AT)
    img = padto(hdr, 0x100) + padto(text, 0x100) + bytes(0x20)
    s = loadbin_common(S(), img)
    s.var("FIXED_ADDRESS", 1)
    s.call("loadbin", PATH, OUT, 0x80200000)
    s.var("FIXED_ADDRESS", 0)
    s.add("FILE " + img.hex())
    s.call("loadbin", PATH, OUT, 0x80200000)  # relocation records, no symbol table: stripped
    return s



# ---------------------------------------------------------------- loadit, Load, Invoke, Execute

DIRS = 0x81580000


def loaded_program(s, image=None, **kw):
    """The environment of a program that loads and can be invoked: the descriptor the split service hands out covers it."""
    s = loadbin_common(s, image if image is not None else omagic_file(), **kw)
    s.wb(0x81700000, be32(5, 0x300, 0x40))
    s.wb(0x81620000, be32(3, 0x400, 0x1C00))
    s.string(0x81590200, "No such file")
    s.string(0x81590300, "scsi(0)disk(1)partition(8)/unix")
    return s


def path_list(s, names):
    for i, n in enumerate(names):
        s.string(DIRS + 0x40 * i, n)
    s.add("PATHS " + " ".join("%#x" % (DIRS + 0x40 * i) for i in range(len(names))))
    s.string(0x81570000, "scsi(0)disk(1)partition(8)/")  # what the default path variable names
    s.svc("default_path_variable", 0x81570000)
    s.svc("split_path_list", len(names))
    return s


@scen("loadit-device-path")
def _():
    s = loaded_program(S(), debug=1)
    s.call("loadit", PATH, OUT, 0x81500800, 0x80200000)
    s.svc("Open", 14)
    s.call("loadit", PATH, OUT, 0x81500800, 0x80200000)
    return s


@scen("loadit-search-path")
def _():
    s = loaded_program(S(), debug=1)
    s = path_list(s, ["scsi(0)disk(1)partition(8)/", "scsi(0)disk(2)partition(8)/", "dksc(0,3,8)/"])
    s.string(0x81500500, "unix")
    s.add("WATCHMEM @PATH_BUFFER 0x30")
    s.svc("Open", 14, 0)
    s.call("loadit", 0x81500500, OUT, 0x81500800, 0x80200000)
    s.svc("Open", 0)
    s.call("loadit", 0x81500500, OUT, 0x81500800, 0x80200000)
    s.svc("Open", 14)
    s.call("loadit", 0x81500500, OUT, 0x81500800, 0x80200000)
    s.svc("Open", 14, 14, 14)
    s.call("loadit", 0x81500500, OUT, 0x81500800, 0x80200000)
    s.svc("Open", 14, 7, 0)
    s.call("loadit", 0x81500500, OUT, 0x81500800, 0x80200000)
    return s


@scen("loadit-search-path-stops")
def _():
    s = loaded_program(S(), debug=1)
    s = path_list(s, ["scsi(0)disk(1)partition(8)/", "scsi(0)disk(2)partition(8)/"])
    s.string(0x81500500, "unix")
    s.svc("fits_free_memory", 0)
    s.call("loadit", 0x81500500, OUT, 0x81500800, 0x80200000)
    s.svc("fits_free_memory", 0x81700000)
    s.add("FILE " + omagic_file(magic=0x1234).hex())
    s.call("loadit", 0x81500500, OUT, 0x81500800, 0x80200000)
    s.svc("split_path_list", 0)
    s.call("loadit", 0x81500500, OUT, 0x81500800, 0x80200000)
    s.svc("default_path_variable", 0)
    s.call("loadit", 0x81500500, OUT, 0x81500800, 0x80200000)
    return s


def load_watch(s):
    return s.add("WATCHMEM %#x 8" % OUT, "WATCHMEM %#x 8" % LOW)


@scen("load")
def _():
    s = load_watch(loaded_program(S(), debug=1))
    s.svc("path_variable_list", 0x81570000).svc("split_path_list", 1)
    s.call("load", "0x81590300", 0x80200000, OUT, LOW)
    return s


@scen("load-errors")
def _():
    s = load_watch(loaded_program(S()))
    s.svc("path_variable_list", 0x81570000).svc("split_path_list", 0)
    s.call("load", "0x81590300", 0x80200000, OUT, LOW)
    s.svc("split_path_list", 1).svc("Open", 14)
    s.call("load", "0x81590300", 0x80200000, OUT, LOW)
    return s


@scen("load-dbg")
def _():
    s = load_watch(loaded_program(S()))
    s.svc("path_variable_list", 0x81570000).svc("split_path_list", 1)
    s.string(0x81590400, "scsi(0)disk(1)partition(8)/unix.DbG")
    s.call("load", "0x81590400", 0x80200000, OUT, LOW)
    s.string(0x81590440, "scsi(0)disk(1)partition(8)/unix.dbgx")
    s.add("FILE " + omagic_file().hex())
    s.call("load", "0x81590440", 0x80200000, OUT, LOW)
    return s


@scen("load-top")
def _():
    s = load_watch(loaded_program(S()))
    s.svc("path_variable_list", 0x81570000).svc("split_path_list", 1)
    s.svc("free_memory_descriptor", 0)
    s.call("load_top", "0x81590300", OUT)
    s.svc("free_memory_descriptor", 0x81620000)
    s.call("load_top", "0x81590300", OUT)
    return s


@scen("load-top-fixed-address-and-relocations")
def _():
    text = bytes(range(1, 0x41))
    sections = [(b".text", TEXT_AT, TEXT_AT, 0x40, 0x100, 0x200, 2, STYP_TEXT), (b".data", DATA_AT, DATA_AT, 0x20, 0x200, 0, 0, STYP_DATA)]
    hdr = coff(sections, 0x40, 0x20, 0, TEXT_AT + 8, TEXT_AT, DATA_AT, BSS_AT)
    img = padto(hdr, 0x100) + padto(text, 0x100) + bytes(0x20)
    s = load_watch(loaded_program(S(), img))
    s.svc("path_variable_list", 0x81570000).svc("split_path_list", 1)
    s.svc("free_memory_descriptor", 0x81620000)
    s.call("load_top", "0x81590300", OUT)
    s.call("load", "0x81590300", 0x80200000, OUT, LOW)
    return s


def invoke_setup(s, n=1, **kw):
    s = loaded_program(s, **kw)
    build_list(s, n)
    s.string(0x81590500, "unix")
    s.string(0x81590510, "-x")
    s.wb(0x81590600, be32(0x81590500, 0x81590510, 0))
    s.string(0x81590520, "TERM=iris")
    s.wb(0x81590700, be32(0x81590520, 0))
    s.string(0x81590800, "ConsoleIn")
    s.add("ENV ConsoleIn 0x81590810", "ENV OSLoader 0x81590820", "ENV OSLoadOptions 0x81590830")
    s.add("WATCHVAR " + LOAD_VARS)
    return s


@scen("invoke")
def _():
    s = invoke_setup(S())
    s.call("invoke", 0x80200100, 0x80100000, 2, 0x81590600, 0x81590700)
    return s


@scen("invoke-defaults")
def _():
    s = invoke_setup(S(), 2)
    s.svc("strtab_get_entry", 0, 1, 0, 0, 1, 0, 0)
    s.var("ENV_TABLE", 0x81590700)
    s.call("invoke", 0x80300000, 0, 0, 0, 0)
    s.call("invoke", 0x80200001, 0, 1, 0x81590600, 0)
    return s


@scen("invoke-not-found")
def _():
    s = invoke_setup(S(), 2)
    s.call("invoke", 0, 0, 0, 0, 0)
    s.call("invoke", 0x80500000, 0, 0, 0, 0)
    s.call("invoke", 0x80220000, 0, 0, 0, 0)
    s.call("invoke", 0xa0220001, 0, 0, 0, 0)
    s.call("invoke_private", 0x80300001, 0, 0, 0, 0)
    return s


@scen("invoke-boundaries")
def _():
    s = invoke_setup(S(), 2)
    s.call("invoke", 0x80220000, 0, 0, 0, 0)
    s.call("invoke", 0x80220000, 0, 0, 0, 0)
    return s


@scen("invoke-table-errors")
def _():
    for_each = []
    s = invoke_setup(S(), 3)
    s.svc("strtab_delete", 1)
    s.call("invoke", 0x80200000, 0, 2, 0x81590600, 0x81590700)
    s.svc("strtab_delete", 0, 0, 1)
    s.call("invoke", 0x80200000, 0, 2, 0x81590600, 0x81590700)
    s.svc("strtab_delete", 0)
    s.svc("strtab_get_entry", 0)
    s.svc("strtab_add", 1)
    s.call("invoke", 0x80200000, 0, 2, 0x81590600, 0x81590700)
    s.svc("strtab_add", 0)
    s.svc("strtab_delete", 0, 0, 0, 0, 0, 0, 1)
    s.call("invoke", 0x80200000, 0, 2, 0x81590600, 0x81590700)
    return s


@scen("invoke-free-errors")
def _():
    s = invoke_setup(S(), 3)
    s.svc("free_descriptor_range", 1)
    s.call("invoke", 0x80200000, 0, 0, 0, 0)
    s.svc("free_descriptor_range", 0)
    s.var("DEBUG_NODE", 0x81600040)
    s.call("invoke", 0x80200000, 0, 0, 0, 0)
    s.var("DEBUG_NODE", 0x81600040)
    s.svc("free_descriptor_range", 0, 1)
    s.call("invoke", 0x80200100, 0, 0, 0, 0)
    return s


def execute_setup(s, image=None, **kw):
    s = loaded_program(s, image, **kw)
    s.svc("free_memory_descriptor", 0x81620000)
    s.svc("path_variable_list", 0x81570000).svc("split_path_list", 1)
    s.string(0x81590500, "unix")
    s.wb(0x81590600, be32(0x81590500, 0))
    s.wb(0x81700000, be32(5, 0x300, 0x40))
    s.add("WATCHVAR " + LOAD_VARS)
    return s


@scen("execute")
def _():
    s = execute_setup(S())
    s.call("execute", "0x81590300", 1, 0x81590600, 0)
    return s


@scen("execute-top")
def _():
    s = execute_setup(S(), debug=1)
    s.call("execute_top", "0x81590300", 1, 0x81590600, 0)
    return s


@scen("execute-errors")
def _():
    s = execute_setup(S())
    s.svc("free_memory_descriptor", 0)
    s.call("execute", "0x81590300", 1, 0x81590600, 0)
    s.svc("free_memory_descriptor", 0x81620000)
    s.svc("Open", 14)
    s.call("execute", "0x81590300", 1, 0x81590600, 0)
    s.var("DEBUG", 1)
    s.call("execute", "0x81590300", 1, 0x81590600, 0)
    s.svc("Open", 7)
    s.svc("error_text", 0x81590200)
    s.call("execute", "0x81590300", 1, 0x81590600, 0)
    s.svc("Open", 0)
    s.add("FILE " + omagic_file(little=True).hex())
    s.call("execute", "0x81590300", 1, 0x81590600, 0)
    return s


@scen("execute-invoke-fails")
def _():
    s = execute_setup(S(), debug=1)
    s.svc("fits_free_memory", 0x81700000)
    s.svc("split_descriptor_type", 0x81700000)
    s.svc("split_descriptor_type", 0x81700000)
    # the program's own page lies outside the descriptor: Invoke says no descriptor
    s.wb(0x81700000, be32(5, 0x100, 0x10))
    s.call("execute", "0x81590300", 1, 0x81590600, 0)
    s.var("DEBUG", 0)
    s.add("FILE " + omagic_file().hex())
    s.call("execute", "0x81590300", 1, 0x81590600, 0)
    return s


@scen("start-program")
def _():
    s = S()
    s.w32(0x81590000 + 0x46C, 3)
    s.call("start_program", 0x80200100, 0x80100000, 0x81590000, 0x81591000)
    return s


# ---------------------------------------------------------------- relocatable COFF files

def reloc_file(symptr=0x300, text_size=0x42, data_size=0x1f, bss_size=0x13):
    """A COFF file with relocation records on its text, which Load hands to the relocating loader."""
    sections = [(b".text", TEXT_AT, TEXT_AT, text_size, 0x100, 0x200, 2, STYP_TEXT),
                (b".data", DATA_AT, DATA_AT, data_size, 0x200, 0, 0, STYP_DATA)]
    hdr = coff(sections, text_size, data_size, bss_size, TEXT_AT + 8, TEXT_AT, DATA_AT, BSS_AT, symptr=symptr)
    return padto(hdr, 0x100) + padto(bytes(text_size), 0x100) + bytes(data_size)


HEADER = 0x81630000


def reloc_setup(s, image=None, **kw):
    """The file and the 0x50 bytes of its header the way loadbin has them."""
    image = image if image is not None else reloc_file()
    s = load_watch(loaded_program(s, image, **kw))
    s.wb(0x81700000, be32(5, 0x300, 0x40)).wb(HEADER, image[:0x50])
    return s


@scen("load-reloc-file")
def _():
    s = reloc_setup(S(), debug=1, verbose=1)
    s.svc("reloc_load", 0x80300008)
    s.call("load_reloc_file", PATH, HEADER, 3, OUT, 0x80500000)
    s.call("load_reloc_file", PATH, HEADER, 3, OUT, 0x80500003)
    return s


@scen("load-reloc-file-stripped")
def _():
    s = reloc_setup(S(), reloc_file(symptr=0))
    s.call("load_reloc_file", PATH, HEADER, 3, OUT, 0x80500000)
    return s


@scen("load-reloc-file-fails")
def _():
    s = reloc_setup(S())
    s.add("WATCHMEM 0x81400000 0x40")
    s.svc("reloc_load", 0)
    s.call("load_reloc_file", PATH, HEADER, 3, OUT, 0x80500000)
    s.svc("split_descriptor_type", 0)
    s.call("load_reloc_file", PATH, HEADER, 3, OUT, 0x80500000)
    s.add("MALLOCFAIL 0")
    s.call("load_reloc_file", PATH, HEADER, 3, OUT, 0x80500000)
    return s


@scen("loadbin-relocatable")
def _():
    s = reloc_setup(S(), debug=1)
    s.svc("reloc_load", 0x80300008)
    s.call("loadbin", PATH, OUT, 0x80500000)
    s.svc("reloc_load", 0)
    s.add("FILE " + reloc_file().hex())
    s.call("loadbin", PATH, OUT, 0x80500000)
    return s


@scen("load-relocatable")
def _():
    s = load_watch(loaded_program(S(), reloc_file(), debug=1))
    s.svc("path_variable_list", 0x81570000).svc("split_path_list", 1)
    s.svc("reloc_load", 0x80300008)
    s.call("load", "0x81590300", 0x80500000, OUT, LOW)
    return s


def emit(only=None):
    out = ["# Recorded from the 4.18 firmware routines under Unicorn; see tests/record/arcs_loader.py."]
    for name, fn in SCENARIOS:
        if only and name not in only:
            continue
        s = fn()
        out.append("SCEN " + name)
        out.extend(run_scenario(IMAGE, s.lines))
    return out


if __name__ == "__main__":
    only = sys.argv[1:] or None
    print("\n".join(emit(only)))
