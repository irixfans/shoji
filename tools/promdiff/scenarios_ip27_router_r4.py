"""Seeded scenarios for package ip27-router-r4: the routing table assignment (0x1fb4c), the router NIC cache (0x21f44, with its tail) and two vector error texts (0x2404c, 0x24058). Every callee is a stub."""
import struct

from fuzz import FZ, fuzz, rand_bytes
from harness import M64
from scenarios_nw06 import run_index
from scenarios_bd import BUF, MAT, PRINTF, TOPO, tinit
from scenarios_ip27_router_r3 import debug_word

TEXT = FZ + 0x200


def words(r, a=None):
    """A topology and rows of random words, so the matrix dump prints different values on every record."""
    return tinit(r) + [(MAT + 2048 * i, rand_bytes(r, 2048)) for i in range(6)]


fuzz("ip27_router_r4.fn_1fb4c.assign_routes", 0x1FB4C, 8, lambda r: (TOPO, MAT),
     {0x1FF64: (1, "n"), 0x1F820: (2, "z"), 0x1F5B4: (5, "z"), 0x1F00C: (5, "z"), 0x1EABC: (3, "z"), 0x569CC: PRINTF},
     init=words, patch=debug_word, ret_bits=64, noise=False, note="the debug flag clear and set, topologies with and without router records, the matrix dump")


def calls(*rows):
    """A callee that answers `rows` in order, then the last one again."""
    def fac(rng):
        st = [None, 0]
        return lambda m, a: rows[min(run_index(m, st), len(rows) - 1)] & M64
    return fac


def reads(*rows):
    """0x53954: the k-th call writes the doubleword of `rows[k]` at its fourth argument and answers its code."""
    def fac(rng):
        st = [None, 0]

        def stub(m, a):
            code, val = rows[min(run_index(m, st), len(rows) - 1)]
            m.model.write(a[3], (val & M64).to_bytes(8, "big"))
            return code & M64
        return stub
    return fac


def nic(code, val):
    """0x216f8: writes `val` at its second argument when `code` is not negative."""
    def fac(rng):
        def stub(m, a):
            if code >= 0:
                m.model.write(a[1], val.to_bytes(8, "big"))
            return code & M64
        return stub
    return fac


HI = 0xABCD000000000000
STUBS = {0x57844: PRINTF, 0x24008: (1, "z")}


def nic_cache(name, rd, lock, unlock, nicf=(0, 0x123456789A), wr=(0,), note=""):
    fuzz("ip27_router_r4.fn_21f44." + name, 0x21F44, 1, lambda r: (0x4A0, BUF),
         {**STUBS, 0x53954: ("callrng", 4, reads(*rd)), 0x3C5CC: ("callrng", 3, calls(*lock)), 0x3C5A8: ("callrng", 1, calls(*unlock)),
                        0x216F8: ("callrng", 2, nic(*nicf)), 0x5390C: ("callrng", 4, calls(*wr))},
         init=lambda r, a: [(BUF, bytes(8))], out=[(BUF, 8)], ret_bits=64, noise=False, note=note)


nic_cache("read_fails", [(-3, 0)], [0], [0], note="the first read fails: the error is printed and -1 given")
nic_cache("already_set", [(0, 5 | HI)], [0], [0], note="the low 48 bits are set: nothing is locked and 0 given")
nic_cache("lock_fails", [(0, HI)], [-5], [0], note="a failed lock prints and gives -1 without unlocking")
nic_cache("reread_fails", [(0, HI), (-2, 0)], [0], [0], note="the second read fails: unlock and -1")
nic_cache("reread_fails_unlock_fails", [(0, HI), (-2, 0)], [0], [-4], note="both the second read and the unlock fail")
nic_cache("raced_set", [(0, HI), (0, 7)], [0], [0], note="the second read finds the ID set by another: unlock and 0")
nic_cache("raced_set_unlock_fails", [(0, HI), (0, 7)], [0], [-4], note="the unlock fails after the ID was found set: -1")
nic_cache("write_nic", [(0, HI), (0, HI)], [0], [0], note="the register is still clear: the NIC is written with the top 16 bits kept")
nic_cache("nic_read_fails", [(0, HI), (0, HI)], [0], [0], nicf=(-1, 0), note="a failed NIC read is reported and the write goes on with the stale word")
nic_cache("write_fails", [(0, HI), (0, HI)], [0], [0], wr=(-6,), note="the register write fails: unlock and -1")
nic_cache("unlock_fails", [(0, HI), (0, HI)], [0], [-4], note="the write works and the unlock fails: -1")

for off, nm in ((0x2404C, "hardware_error"), (0x24058, "extra_responses")):
    fuzz("ip27_router_r4.fn_%x.vector_text_%s" % (off, nm), off, 1, lambda r: (), {}, ret_bits=64, note="the text's address from the PROM's pointer table")
