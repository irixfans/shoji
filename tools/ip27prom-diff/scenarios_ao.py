"""Seeded random scenarios for package ao: the decompressor of slice 6."""

from fuzz import FZ, fuzz
from scenarios_an import blk_table

BLK = FZ + 0x4000
ARGS = (0, 1, 2, 7, 0x40, BLK, BLK, FZ + 0x1000, FZ + 0x2000)

fuzz("ao.fn_298b4.dynamic_block.s0", 0x298B4, 1, lambda r: (),
     {0x28A48: (6, "s"), 0x28F78: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ao.fn_298b4.dynamic_block.s1", 0x298B4, 1, lambda r: (),
     {0x28A48: (6, "s"), 0x28F78: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ao.fn_298b4.dynamic_block.s2", 0x298B4, 1, lambda r: (),
     {0x28A48: (6, "s"), 0x28F78: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ao.fn_298b4.dynamic_block.s3", 0x298B4, 1, lambda r: (),
     {0x28A48: (6, "s"), 0x28F78: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ao.fn_298b4.dynamic_block.s4", 0x298B4, 1, lambda r: (),
     {0x28A48: (6, "s"), 0x28F78: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ao.fn_298b4.dynamic_block.s5", 0x298B4, 1, lambda r: (),
     {0x28A48: (6, "s"), 0x28F78: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ao.fn_29f70.read_block.s3", 0x29F70, 1, lambda r: (r.choice(ARGS),),
     {0x295A4: (6, "s"), 0x296C8: (6, "s"), 0x298B4: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ao.fn_29f70.read_block.s5", 0x29F70, 1, lambda r: (r.choice(ARGS),),
     {0x295A4: (6, "s"), 0x296C8: (6, "s"), 0x298B4: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ao.fn_29f70.read_block.s6", 0x29F70, 1, lambda r: (r.choice(ARGS),),
     {0x295A4: (6, "s"), 0x296C8: (6, "s"), 0x298B4: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ao.fn_29f70.read_block.s7", 0x29F70, 1, lambda r: (r.choice(ARGS),),
     {0x295A4: (6, "s"), 0x296C8: (6, "s"), 0x298B4: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ao.fn_29f70.read_block.s8", 0x29F70, 1, lambda r: (r.choice(ARGS),),
     {0x295A4: (6, "s"), 0x296C8: (6, "s"), 0x298B4: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ao.fn_29f70.read_block.s9", 0x29F70, 1, lambda r: (r.choice(ARGS),),
     {0x295A4: (6, "s"), 0x296C8: (6, "s"), 0x298B4: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ao.fn_2a220.inflate_stream.s0", 0x2A220, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x2A0F4: (6, "s"), 0x2A144: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ao.fn_2a220.inflate_stream.s1", 0x2A220, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x2A0F4: (6, "s"), 0x2A144: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ao.fn_2a220.inflate_stream.s2", 0x2A220, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x2A0F4: (6, "s"), 0x2A144: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ao.fn_2a220.inflate_stream.s3", 0x2A220, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x2A0F4: (6, "s"), 0x2A144: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ao.fn_2a220.inflate_stream.s4", 0x2A220, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x2A0F4: (6, "s"), 0x2A144: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ao.fn_2a220.inflate_stream.s5", 0x2A220, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x2A0F4: (6, "s"), 0x2A144: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

KS = {'28a48': [0, 1, 5, 6, 8, 9, 10], '28f78': [0, 2, 11, 13], '4a90c': [0, 1, 2, 3, 4, 5, 6, 7]}

import struct  # noqa: E402

from fuzz import rand_bytes  # noqa: E402

D = 0xC00000001FCC4CC8        # the PROM's data: the slots at gp-32504 point into it
WIN = [(FZ, FZ + 0x10000), (0xC00000001FCCB000, 0xC00000001FCCD000)]
CBA = 0xC00000001FC2B000      # the input routine: a stub at this flash offset
TL, TD = FZ + 0x2000, FZ + 0x2400


def byte_in(rng):
    return lambda m, a: rng.getrandbits(8)


def inflate_state(r, bits, count):
    return [(D + 28772, struct.pack(">I", bits)), (D + 28776, struct.pack(">I", count)), (D + 28752, struct.pack(">Q", CBA)), (D + 28720, struct.pack(">Q", FZ + 0x8000)),
            (D + 28728, struct.pack(">I", r.choice((0, 3, 100)))), (D + 28760, struct.pack(">Q", CBA)), (D + 28768, struct.pack(">I", 0))]


def huft(e, b, v):
    return bytes([e, b]) + bytes(6) + struct.pack(">Q", v)


def codes_init(r, a):
    lit = lambda: huft(16, 2, r.choice((0x41, 0x42, 0x43)))
    out = inflate_state(r, r.getrandbits(32), r.choice((0, 5, 20)))
    for i in range(4):
        out.append((TL + 16 * i, r.choice((lit, lambda: huft(15, 2, 0), lambda: huft(r.choice((0, 1, 2)), 2, r.choice((3, 5))), lambda: huft(99, 2, 0)))()))
        out.append((TD + 16 * i, huft(r.choice((0, 1, 2, 3)), 2, r.choice((1, 5, 9, 17)))))
    return out


# 0x28a48: one block's literal/length and distance codes, from two tables of four entries.
for k in KS.get("28a48", range(12)):
    fuzz("ao.fn_28a48.decode_codes.t%d" % k, 0x28A48, 1, lambda r: (TL, TD, 2, 2), {0x29EF4: (0, "z"), 0x2B000: ("callrng", 0, byte_in)}, ram=WIN, init=codes_init,
         ret_bits=64, noise=False, note="literals, an end code, length and distance pairs and a bad code, from random bits")

LEN, ARR, TOUT, MBITS = FZ + 0x1000, FZ + 0x2000, FZ + 0x2200, FZ + 0x2210


def table_init(r, a):
    n = a[1]
    out = [(LEN, b"".join(struct.pack(">I", r.choice((0, 1, 2, 2, 3, 3, 4))) for _ in range(n))), (ARR, b"".join(struct.pack(">H", r.choice((3, 4, 5, 7, 9))) for _ in range(16))),
           (ARR + 0x100, b"".join(struct.pack(">H", r.choice((0, 1, 2, 3))) for _ in range(16))), (MBITS, struct.pack(">I", r.choice((2, 3, 4, 5)))),
           (D + 28736, struct.pack(">Q", FZ + 0x4000)), (D + 28744, struct.pack(">Q", FZ + 0xF000))]
    return out


# 0x28f78: a decoding table from a list of code lengths: complete, incomplete and over-subscribed sets.
for k in KS.get("28f78", range(14)):
    fuzz("ao.fn_28f78.build_table.t%d" % k, 0x28F78, 1, lambda r: (LEN, r.choice((2, 3, 4, 5, 6)), r.choice((0, 2, 3)), ARR, ARR + 0x100, TOUT, MBITS), {}, ram=WIN, init=table_init,
         ret_bits=64, out=[(TOUT, 8), (MBITS, 4), (FZ + 0x4000, 0x400)], noise=False, note="lengths drawn from 0 to 4, so complete, incomplete and over-subscribed sets all occur")
