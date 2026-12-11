"""Seeded random scenarios for 0x16b3c, 0x16ba0, 0x18580, 0x185a0, 0x186b8, 0x1c32c, 0x1c36c, 0x25dd4, 0x25e48, 0x285c0, 0x287ec, 0x2cbe8 and 0x2cc84.

Every callee is stubbed. The scripted answers are replayed in order in the stock and the rebuilt run."""
from fuzz import FZ, FZ_WIN, fuzz
from harness import M64
from scenarios import in_frame, printf_view
from scenarios_ip27_unknown_r3 import answers
from scenarios_nw06 import pick, run_index, scripted

L = FZ + 0x100


def fmt_view(m, a):
    """A formatting stub's destination (a frame mark when in the stack) and its format text with the arguments the format consumes."""
    return in_frame(m, (a[0],)) + printf_view(m, a[1:])


fuzz("ip27unk4.fn_16b3c.print_hex_word", 0x16B3C, 5, lambda r: (r.choice((0, 0x9ABCDEF0, 0xFFFFFFFF, 0x1_2345_6789, r.getrandbits(64))),),
     {0x32D00: (1, "z")}, ret_bits=0, note="digits below and above ten, and the bits above 32 ignored")

NAME = FZ + 0x400
fuzz("ip27unk4.fn_16ba0.format_symbol_offset", 0x16BA0, 8, lambda r: (r.getrandbits(64), L, r.choice((0, 1))),
     {0x169D4: scripted(2, lambda r: (r.choice((0, NAME, NAME, NAME)), [(1, r.choice((0, 0, 5, 0x2000, 0x1234)).to_bytes(8, "big"))])),
      0x581B4: ("view", 8, fmt_view)},
     note="no symbol; a symbol with a distance; a symbol at distance 0 with the bare flag set and clear")

fuzz("ip27unk4.fn_18580.disassemble_one", 0x18580, 4, lambda r: (r.choice((FZ, r.getrandbits(64))),),
     {0x16C74: pick(3, (0, 4, 8, 0x40, M64))}, note="the address goes on with both options zero and the length comes back")

PAGE = lambda n: (0x9600_0000_0000_0000 + (n << 32)) | 0x2000
BLOCK = FZ + 0x1000


def sym_case(tag, f0, blk, start, ans):
    """One 0x185a0 scenario: the word 0x3f80 gives, the block pointer in the node's page, the table start in the block and the answers of 0x611c."""
    fuzz("ip27unk4.fn_185a0.find_symbol_record_" + tag, 0x185A0, 1, lambda r: (FZ + 0x40,),
         {0x3F80: (0, "z") if f0 == 0 else ("call", 0, lambda m, a: f0), 0x5AC1C: ("call", 0, lambda m, a: 3),
          0x611C: ("callrng", 4, answers(lambda r: list(ans)))},
         dev=lambda r, a: {PAGE(3) + 0xD0: blk},
         init=lambda r, a: [(BLOCK + 0x30, start.to_bytes(8, "big")), (BLOCK + 0x38, (FZ + 0x30).to_bytes(8, "big")), (BLOCK + 0x2C, (0xFFFFFFF0).to_bytes(4, "big"))],
         note="bit 13 clear, no block, no table start, the node's table accepted or answered -1 and the PROM's table used")


sym_case("no_bit", 0xDFFF, BLOCK, FZ + 0x10, (5,))
sym_case("no_block", 0x2000, 0, FZ + 0x10, (5,))
sym_case("no_start", 0x2000, BLOCK, 0, (5,))
sym_case("accepted", 0x2000, BLOCK, FZ + 0x10, (7,))
sym_case("minus_one", 0x2000, BLOCK, FZ + 0x10, (M64, 9))
sym_case("minus_one_again", 0x6000, BLOCK, FZ + 0x20, (M64, M64))


def rec_stub(r):
    """0x185a0: fills the record the caller passed: the start of the symbol `off` below the address and the word at +16 as its size."""
    script, st = [(r.choice((0, 0, 1, M64)), r.choice((0, 8, 0x40, 0x41, 3)), r.choice((0, 0x10, 0x100, 0x7, M64, 0x80000000))) for _ in range(3)], [None, 0]

    def f(m, a):
        res, off, size = script[min(run_index(m, st), 2)]
        addr = int.from_bytes(m.model.read(a[0] + 8, 8), "big")
        m.model.write(a[0] + 8, ((addr - off) & M64).to_bytes(8, "big"))
        m.model.write(a[0] + 16, (size & 0xFFFFFFFF).to_bytes(4, "big"))
        return res
    return f


COUNTS = (0, 1, 2, 3, 5, M64, M64 - 6, 0x80000000, 0x7FFFFFFF)
ADDRS = (0x1000, 0x1FFC, FZ + 0x400, 0x100, M64 - 0x100)
fuzz("ip27unk4.fn_186b8.disassemble_command", 0x186B8, 16, lambda r: (L, r.choice((0, 1, 2, 3))),
     {0x32CBC: ("callrng", 1, answers(lambda r: [r.choice(COUNTS), r.choice(ADDRS), r.choice(ADDRS)])),
      0x4D61C: scripted(1, lambda r: (r.choice((0, 0, 0, 0, 1, 5)), [])), 0x18580: scripted(1, lambda r: (r.choice((4, 4, 8, 0, 2, 0x100)), [])),
      0x185A0: ("callrngview", 1, rec_stub, lambda m, a: ("frame",))},
     note="a count popped or not; a negative count asks for the symbol's end, with or without a record and a size; the link check stops the walk")


def drain_stub(r):
    def f(m, a):
        n = int.from_bytes(m.model.read(a[0], 4), "big")
        m.model.write(a[0], ((n - 1) & 0xFFFFFFFF).to_bytes(4, "big"))
        return 0
    return f


fuzz("ip27unk4.fn_1c32c.run_parked_contexts", 0x1C32C, 4, lambda r: (L,), {0x1D8C8: ("callrng", 2, drain_stub)}, ret_bits=0,
     init=lambda r, a: [(L, r.choice((0, 1, 3, 5)).to_bytes(4, "big"))], note="an empty list returns at once; a list of n entries is parked on n times")

fuzz("ip27unk4.fn_1c36c.park_and_start", 0x1C36C, 8, lambda r: (L, r.getrandbits(64), r.getrandbits(64), r.getrandbits(64)),
     {0x5AD4C: scripted(0, lambda r: (r.getrandbits(64), [])), 0x5AE70: pick(1, (0, 0, 7, M64)), 0x5AF80: scripted(4, lambda r: (r.getrandbits(64), []))},
     init=lambda r, a: [(L, r.choice((0, 1, 2, 3, 0xFFFFFFFF)).to_bytes(4, "big"))],
     note="the record's stamp and count go in; a first return starts the entry on the new stack, a later one gives its value")


def vec_view(m, a):
    return in_frame(m, a)[:3] + (int.from_bytes(bytes(m.model.read(a[3], 8)), "big"),)


def vec_stub(r):
    script, st = [(r.choice((0, 0, 1, M64, 5)), r.getrandbits(64)) for _ in range(2)], [None, 0]

    def f(m, a):
        res, data = script[min(run_index(m, st), 1)]
        m.model.write(a[3], data.to_bytes(8, "big"))
        return res
    return f


for off, name in ((0x25DD4, "vector_rddata_command"), (0x25E48, "vector_code1_command")):
    fuzz("ip27unk4.fn_%05x.%s" % (off, name), off, 6, lambda r: (L,),
         {0x32CBC: ("callrng", 1, answers(lambda r: [r.getrandbits(64) for _ in range(3)])), 0x25EA0: ("callrngview", 4, vec_stub, vec_view), 0x57844: "printf"},
         note="three words popped, the first is the buffer the transaction starts with; its answer returned when not zero, else (code 3) the buffer printed")

fuzz("ip27unk4.fn_285c0.probe_memory_command", 0x285C0, 8, lambda r: (L,),
     {0x2F204: ("callrng", 2, answers(lambda r: [r.choice((0, 0, 1)), r.choice((0, 0, 1))])), 0x5AC1C: pick(0, (0, 1, 5)), 0x568EC: (2, "z"),
      0x566C8: scripted(2, lambda r: (r.getrandbits(64), []), lambda m, a: (a[0], "frame"))},
     dev=lambda r, a: {0x9000_0000_1000_0078: r.getrandbits(64)}, note="refused in mode 2, in mode 1, or the refresh set up with the Hub clock and node 0 probed")

fuzz("ip27unk4.fn_287ec.copy_error_message", 0x287EC, 4, lambda r: (FZ + 0x80, r.getrandbits(64)),
     {0x58AC4: pick(1, (FZ + 0x400, 0xC000_0000_1FC6_1000)), 0x4CF50: (2, "a")}, note="only the low byte of the code goes to the text lookup; the copy's answer comes back")

fuzz("ip27unk4.fn_2cbe8.reverse_bits64", 0x2CBE8, 5, lambda r: (r.choice((0, 1, M64, 0x8000000000000000, r.getrandbits(64))),), {}, ret_bits=64,
     note="the 64 bits come back in reverse order")


def bits_init(r, a):
    return [(L - 0x40 + 8 * i, r.getrandbits(64).to_bytes(8, "big")) for i in range(24)]


fuzz("ip27unk4.fn_2cc84.extract_scan_bits", 0x2CC84, 12, lambda r: (L, r.choice((0, 1, 5, 63, 64, 100, M64, M64 - 63, M64 - 69)), r.choice((0, 1, 5, 64, 70, M64 - 2))),
     {}, init=bits_init, ret_bits=64, note="counts of zero and below, within a word and across one, and starts below zero with the signed division of the word index")
