"""Seeded random scenarios for the record limit logger and clamp routine at 0xcd64, with the code SGI's list splits off at 0xcfbc.

Every callee is stubbed, so a scenario compares the calls, their arguments, the stores and the return value of SGI's bytes with the Rust."""
import struct

from fuzz import fuzz
from scenarios_ba import CELLB, D, cell
from scenarios_ip27_error_report_1 import BUF
from scenarios_nw03 import BYTES, LOG as REC_LOG, PTR, RANDREC, SEL


def limits_init(r, a):
    return RANDREC(r, a) + [(BYTES + 16 * k, bytes([r.choice((95, 7, 0, SEL(r), SEL(r)))])) for k in range(8, 11)]


def node_word(r, node_hit=0.7):
    """A node word: valid bit, node id (0, 1 or 2; the patch makes 1 this node), low two bits, pointer index."""
    return (r.getrandbits(1) << 63 | (r.choice((0, 1, 1, 2)) << 54) | r.getrandbits(2) | (r.randrange(8) << 51) | (r.getrandbits(1) << 62))


def flag_word(r):
    return sum(1 << b for b in (42, 45, 46, 48) if r.random() < 0.5) | r.getrandbits(8) << 8


def clamp_patch(r, a):
    return cell(CELLB, [(14192, struct.pack(">h", r.choice((1, 1, 1, 0, -1)))), (12528, PTR(r, 9)), (12568, PTR(r, 10)), (12696, PTR(r, 8)), (12536, PTR(r, 8))]
                + [(12576 + 8 * k, PTR(r, k)) for k in range(8)]
                + [(12880, D(node_word(r))), (12888, D(node_word(r))), (12896, D(flag_word(r))), (12904, D(flag_word(r)))])


# 0x0cd64: the record logged with code 266, or the setting bytes raised by the node words.
fuzz("ip27er_h2.fn_0cd64.log_or_clamp_limits", 0x0CD64, 400, lambda r: (r.choice((0, 0, 0, BUF)),), {0xE49C: (1, "b"), 0xF594: REC_LOG}, init=limits_init,
     patch=clamp_patch, out=[(BUF, 168), (BYTES, 0xb0)], noise=False,
     note="a record and none; each node word's valid bit, id, low bits and pointer index; every flag bit; each pointer set and not")
