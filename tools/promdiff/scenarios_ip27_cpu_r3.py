"""Seeded scenarios for the CPU PROM's TLB print and flush commands (0x2f15c, 0x2f194) and the pair check (0x2f1d4). Every callee is a stub."""
from fuzz import FZ, fuzz
from harness import M64
from scenarios_nw05 import seq
from scenarios_nw06 import PF, pick

fuzz("ip27_cpu_r3.fn_2f15c.tlb_print_command", 0x2F15C, 16, lambda r: (FZ, r.choice((0, 1, 1, 7))),
     {0x32CBC: ("callrng", 1, lambda r: seq([r.choice((0, 5, 63, 64, 0xFFFFFFFF, 0x80000000, 1 << 40, r.getrandbits(64)))])), 0x2F0E8: (1, "a")}, ret_bits=0,
     note="a zero flag prints every slot (-1); otherwise the popped word goes on sign-extended from 32 bits")
fuzz("ip27_cpu_r3.fn_2f194.tlb_flush_command", 0x2F194, 12, lambda r: (r.choice((FZ, r.getrandbits(64))), r.choice((0, 1, 1, 9))),
     {0x57844: PF, 0x32CBC: (1, "a"), 0x58E0: (0, "z")}, ret_bits=0,
     note="a slot argument prints the not-implemented text and pops the argument it was given; none flushes every entry")
fuzz("ip27_cpu_r3.fn_2f1d4.check_pair_entry", 0x2F1D4, 12, lambda r: (r.choice((FZ, r.getrandbits(64))),),
     {0x2F204: pick(2, (0, 0, 1, M64, 0x100000000)), 0x3AAC: (0, "a")}, ret_bits=64,
     note="a nonzero result is returned as it is; zero runs the cache invalidate and returns what it left")
