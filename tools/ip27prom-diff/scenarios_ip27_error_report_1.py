"""Seeded random scenarios for the Hub register printers and the fault analysis summary (0x70a4, 0x7d6c, 0xbc28).

Every callee is stubbed, so a scenario compares the calls, their arguments, the stores and the return value of SGI's bytes with the Rust."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios import NODE_RAM, in_frame, printf_view
from scenarios_ba import CELL, DATA, FLASH

SLOTS = CELL + 0xB3A0
PRINTF = "printf"
W = lambda v: struct.pack(">I", v & 0xFFFFFFFF)


def slot_table(r, a):
    """The PROM's RAM data reads as flash in the harness, so the table goes in as a patch: five 168-byte slots: random bytes, a first word that is sometimes -1, and a byte at +48 around the 90 and 95 cut-offs in runs of equal values."""
    kinds = (0, 7, 89, 90, 91, 95, 96, 200)
    cur = r.choice(kinds)
    out = bytearray()
    for k in range(5):
        slot = bytearray(rand_bytes(r, 168))
        if r.random() < 0.7:
            cur = r.choice(kinds) if r.random() < 0.5 else cur
        slot[48] = cur
        if k == 0 and r.random() < 0.15:
            slot[0:4] = W(M64)
        elif r.random() < 0.15:
            slot[0:4] = W(M64)
        elif slot[0:4] == W(M64):
            slot[0] = 1
        out += slot
    if r.random() < 0.2:
        out[48::168] = bytes([cur]) * 5
    return [(SLOTS - 168 - FLASH, rand_bytes(r, 168) + bytes(out))]


# 0x0bc28: the analysis summary.
fuzz("ip27er1.fn_0bc28.print_fault_analysis", 0x0BC28, 40, lambda r: (r.choice((0, 1, 2, 3, 4, 5, 7)),), {0xBB0C: (0, "z"), 0xB598: (1, "z"), 0x117E8: PRINTF},
     patch=slot_table, ram=DATA, ret_bits=64, note="empty, all-equal and mixed tables; each limit from none to past the end")


def view_log(m, a):
    return in_frame(m, (a[0],) + printf_view(m, a[1:]))


LOG = {0x8C5C: ("view", 6, view_log)}
BUF = FZ + 0x400


def sparse(r, n, p=0.5):
    """`n` doublewords, each bit set with probability `p` (random words sit near half the bits, so single-bit tests need the bias)."""
    return b"".join(sum(1 << b for b in range(64) if r.random() < p).to_bytes(8, "big") for _ in range(n))


# 0x07d6c: the error interrupt and the two status sets.
def ints_init(r, a):
    rec = bytearray(rand_bytes(r, 96))
    rec[16:24] = r.choice((b"\0" * 8, sparse(r, 1, 0.1), sparse(r, 1, 0.5)))
    for k in (0, 1):
        rec[40 + 8 * k:48 + 8 * k] = sparse(r, 1, r.choice((0.2, 0.5, 0.8)))
        rec[56 + 8 * k:64 + 8 * k] = sparse(r, 1, r.choice((0.2, 0.5, 0.8)))
    return [(BUF, bytes(rec))]


fuzz("ip27er1.fn_07d6c.print_hub_error_interrupt_registers", 0x07D6C, 40, lambda r: (BUF,), LOG, init=ints_init, ram=DATA, ret_bits=0,
     note="interrupt word zero and set; each status set with its valid, over-run and write bits set and clear")


# 0x070a4: the I/O interface registers.
def io_init(r, a):
    nasid = (a[0] >> 32) & 0xFF
    hi = nasid << 32
    rec = bytearray(rand_bytes(r, 0x400))
    rec[176:184] = sparse(r, 1, r.choice((0.05, 0.5)))
    for i in range(15):
        rec[184 + 8 * i:192 + 8 * i] = sparse(r, 1, r.choice((0.2, 0.5, 0.8)))
    for o in (304, 312):
        rec[o:o + 8] = sparse(r, 1, r.choice((0.1, 0.5, 0.9)))
    off = r.choice((0x4000, 0x4000, 0x5000, 0xFFFFFFFF))
    rec[788:792] = off.to_bytes(4, "big")
    out = [(a[0], bytes(rec))]
    if off != 0xFFFFFFFF:
        out.append((NODE_RAM + hi + off, sparse(r, 24, r.choice((0.1, 0.5, 0.9)))))
    return out


fuzz("ip27er1.fn_070a4.print_hub_io_registers", 0x070A4, 60,
     lambda r: (NODE_RAM + (r.choice((0, 2)) << 32) + 0x1000, r.choice((0, 1, 0x100, 0x101)), r.getrandbits(8)), {**LOG, 0x9124: (2, "n")},
     init=io_init, ret_bits=0, note="each entry bit and status bit set and clear, both layouts, the pointer set and -1, the node rated below and above 3")
