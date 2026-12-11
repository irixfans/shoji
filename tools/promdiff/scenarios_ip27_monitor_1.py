"""Seeded scenarios for three small monitor commands of the CPU PROM: the two-way cache line print (0x2e620), the reset command (0x2f358) and the table entry field lookup (0x2fda8). Every callee is a stub."""
import struct

from fuzz import FZ, fuzz
from scenarios_nw05 import seq

fuzz("ip27_monitor_1.fn_2e620.print_both_cache_ways", 0x2E620, 8, lambda r: (FZ,),
     {0x32CBC: ("callrng", 1, lambda r: seq([r.getrandbits(64), r.getrandbits(32)])), 0x2E6EC: (3, "a")}, ret_bits=64,
     note="the popped address goes to the line printer for way 0 and way 1, sign-extended from 32 bits")
fuzz("ip27_monitor_1.fn_2f358.reset_system", 0x2F358, 2, lambda r: (), {0x57844: "printf", 0x548FC: (0, "a")}, ret_bits=64,
     note="prints the notice, then the reset's result is returned")
fuzz("ip27_monitor_1.fn_2fda8.table_entry_field", 0x2FDA8, 10, lambda r: (r.getrandbits(40),),
     {0x33078: ("callrng", 1, lambda r: seq([r.choice((0, FZ + 0x100, FZ + 0x200))]))}, ret_bits=64,
     init=lambda r, a: [(FZ + 0x110, struct.pack(">Q", r.getrandbits(64))), (FZ + 0x210, struct.pack(">Q", r.getrandbits(64)))],
     note="no entry gives 0, an entry gives its doubleword at +16")

fuzz("ip27_monitor_1.fn_147c8.print_directory_line", 0x147C8, 12, lambda r: (r.choice((0, 1)), r.getrandbits(64), r.getrandbits(64), r.getrandbits(64)),
     {0x581B4: (3, "s"), 0x54E20: (1, "n"), 0x14574: (4, "a"), 0x57844: "printf"}, ret_bits=64,
     note="the address text, then the decoded line appended after it, then the print")
fuzz("ip27_monitor_1.fn_2c790.cpu_enable_command", 0x2C790, 24, lambda r: (r.getrandbits(8), r.choice((0, 1)), r.choice((0, 1)), r.choice((0, 1))),
     {0x57844: "printf", 0x581B4: (3, "s"), 0x55220: (6, "g")}, ret_bits=64,
     note="temporary or permanent, enable or disable, CPU A or B: the register write, the variable names and the texts")
