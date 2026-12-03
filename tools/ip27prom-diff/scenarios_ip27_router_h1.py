"""Seeded scenarios for package ip27-router-h1: the link partner wait (0x39124). Every callee is a stub."""
import struct

from fuzz import fuzz, rand_bytes
from harness import M64
from scenarios_bd import FLASH, PRINTF, TOPO, VERBOSE
from scenarios_ip27_router_r4 import reads
from scenarios_nw06 import seq

COUNT = VERBOSE - 28736 + 21376          # the count of partner id mismatches printed
UP = 1 << 17


def wait_init(r, own, idx):
    b = bytearray(rand_bytes(r, 4 * 512))
    struct.pack_into(">i", b, 24, idx if own else idx ^ 1)
    return [(TOPO, bytes(b))]


def wait(name, rows, down, want=-1, own=False, idx=2, polls=(0,), f0=(0,), count=0, note=""):
    fuzz("ip27_router_h1.fn_39124." + name, 0x39124, 1, lambda r: (TOPO, idx, down, want & M64),
         {0x5A7A0: ("callrng", 4, reads(*rows)), 0x4D61C: seq(1, polls), 0x3F80: seq(0, f0), 0x5AD88: (1, "z"), 0x569CC: PRINTF, 0x57844: PRINTF},
         init=lambda r, a: wait_init(r, own, idx), patch=lambda r, a: [(COUNT - FLASH, struct.pack(">i", count))], out=[(TOPO, 2048)], ret_bits=64,
         noise=False, note=note)


ID = lambda v: v << 24
wait("down_wanted_already", [(0, 0)], 0, note="waiting for the link down and its bit clear: 0 with no text")
wait("up_wanted_already", [(0, UP)], 1, note="waiting for the link up and its bit set")
wait("partner_matches", [(0, UP | ID(0x1234))], 1, want=0x1234, note="the partner id is the one wanted: nothing printed")
wait("partner_differs", [(0, UP | ID(0x1235))], 1, want=0x1234, note="another id: printed and counted")
wait("partner_differs_ninth", [(0, UP | ID(7))], 1, want=0x1234, count=9, note="the tenth report adds the last-report text")
wait("partner_differs_silent", [(0, UP | ID(7))], 1, want=0x1234, count=10, note="ten reports already: nothing")
wait("partner_differs_negative_count", [(0, UP | ID(7))], 1, want=0x1234, count=-3, note="a negative count still counts as below ten")
wait("no_id_wanted", [(0, UP | ID(7))], 1, want=0, note="a zero id is not compared")
wait("poll_ends_wait", [(0, 0), (0, 0)], 1, polls=(0, 1), note="the link checker reports on the second poll while the bit is wrong")
wait("poll_ends_wait_down", [(0, UP)], 0, polls=(1,), want=5, note="the same waiting for the link down")
wait("read_fails_first", [(-5, 0)], 1, want=0x44, idx=1, note="the first register read fails: the text and -1")
wait("read_fails_later", [(0, 0), (0, 0), (-9, 0)], 1, own=True, note="a later read fails")
wait("error_bit_own", [(0, 1 << 53)], 1, own=True, f0=(0,), note="the error bit set, the firmware flag clear, our own record: -1")
wait("error_bit_other", [(0, 1 << 53)], 1, own=False, f0=(0,), note="the same on another record: its flag word gets two bits and 0 is given")
wait("error_bit_masked", [(0, 1 << 53), (0, UP)], 1, f0=(1 << 56,), note="the error bit with the flag set is ignored")
wait("code_12_own", [(0, 12 << 44)], 1, own=True, note="status 12 on our own record: -1")
wait("code_12_other", [(0, 12 << 44)], 1, note="status 12 on another: bit 16 of its flag word and 0")
wait("code_not_12", [(0, 11 << 44), (0, UP)], 1, note="other status values do not stop the wait")
wait("one_round", [(0, 0)] * 99 + [(0, UP)], 1, note="a hundredth poll ends the wait after the first progress text")
wait("first_progress", [(0, 0)] * 100 + [(0, UP)], 1, want=7, note="the first progress text after 100 polls, then the closing line")
wait("second_progress", [(0, 0)] * 205 + [(0, UP)], 1, note="the first and second progress texts then the closing line")

