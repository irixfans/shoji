"""Seeded scenarios for the monitor commands of package ip27-monitor-r3 (the self test, mode switch, tag, register, help, call, jump, store commands and two small readers). Every callee is a stub."""
import struct

from fuzz import FZ, fuzz
from scenarios_nw05 import seq

WIN = 0xC000_0000_1FC0_0000
P1 = lambda r: seq([r.getrandbits(64)] * 3)


def pops(r, vals):
    return ("callrng", 1, lambda r: seq(vals(r)))


fuzz("ip27_monitor_r3.fn_2d750.prepare_logic_bist", 0x2D750, 24, lambda r: (r.getrandbits(64),),
     {0x2CED0: (5, "g"), 0x2CE60: (3, "g")}, ret_bits=64, note="each of the three helper results, negative or not")
fuzz("ip27_monitor_r3.fn_306c4.forward_config_lookup", 0x306C4, 4, lambda r: (r.getrandbits(64), r.getrandbits(64)),
     {0x419CC: (2, "a")}, ret_bits=64, note="both arguments go on and the result comes back")
fuzz("ip27_monitor_r3.fn_32418.node_number_9bit", 0x32418, 8, lambda r: (), {}, ret_bits=64,
     note="bits 16:8 of the status doubleword the harness's device model answers")
fuzz("ip27_monitor_r3.fn_301c0.push_table_word_command", 0x301C0, 8, lambda r: (FZ,),
     {0x32CBC: ("callrng", 1, lambda r: seq([r.randrange(0, 8)])), 0x324C0: (2, "a")}, ret_bits=64,
     init=lambda r, a: [(FZ, struct.pack(">Q", FZ + 0x100)), (FZ + 0x100, bytes(r.getrandbits(8) for _ in range(64)))],
     note="the popped index picks the word pushed")
fuzz("ip27_monitor_r3.fn_30168.store_table_word_command", 0x30168, 12, lambda r: (FZ,),
     {0x32CBC: ("callrng", 1, lambda r: seq([r.getrandbits(64), r.choice((0, 5, 31, 32))]))}, ret_bits=0,
     init=lambda r, a: [(FZ, struct.pack(">Q", FZ + 0x100))], out=[(FZ + 0x100, 0x110)],
     note="index 32 lands in slot 31, other indices in their own")
fuzz("ip27_monitor_r3.fn_301fc.store_command", 0x301FC, 12, lambda r: (FZ,),
     {0x32CBC: ("callrng", 1, lambda r: seq([r.getrandbits(64), FZ + 0x200])), 0x57844: "printf"}, ret_bits=64,
     out=[(FZ + 0x200, 8)], note="a store on RAM reads back the same, so no line")
fuzz("ip27_monitor_r3.fn_2e5cc.store_secondary_tag_command", 0x2E5CC, 6, lambda r: (FZ,),
     {0x32CBC: ("callrng", 1, lambda r: seq([r.getrandbits(64), r.getrandbits(64), r.getrandbits(64)])), 0x3DF4: (3, "a")}, ret_bits=64,
     note="three pops, passed to the tag store last first")
# 0x2e50c has no scenario: both builds fault in Unicorn at pc 0 once the real 0x3e04 or a stub at 0x3e04 or 0x3e08 returns, which the harness does not explain.
fuzz("ip27_monitor_r3.fn_2fcc8.print_register_value", 0x2FCC8, 8, lambda r: (FZ, FZ + 0x100, r.getrandbits(64), r.getrandbits(64), r.randrange(0, 4)),
     {0x57844: "printf", 0x315A0: (7, "a")}, ret_bits=64,
     init=lambda r, a: [(FZ + 0x10, struct.pack(">Q", FZ + 0x400)), (FZ + 0x100, struct.pack(">I", r.randrange(0, 64)))],
     note="the name from the offset word, the address, the value with the flag's word, then the field breakdown")
fuzz("ip27_monitor_r3.fn_2fd60.print_pi_register_command", 0x2FD60, 6, lambda r: (FZ, FZ + 0x100),
     {0x32CBC: ("callrng", 1, lambda r: seq([r.getrandbits(64)])), 0x2FCC8: (5, "a")}, ret_bits=64,
     init=lambda r, a: [(FZ + 0x108, struct.pack(">Q", r.getrandbits(20)))], note="the popped value and the register's address go to the printer")
fuzz("ip27_monitor_r3.fn_2fdd8.help_command", 0x2FDD8, 16, lambda r: (FZ, r.choice((0, 1))),
     {0x32560: (2, "a"), 0x2FDA8: ("callrng", 1, lambda r: seq([r.choice((0, 0x1234))])), 0x57844: "printf", 0x32D30: ("callrng", 2, lambda r: seq([1, 1, 1, r.choice((0, 1))]))},
     ret_bits=0, note="no argument lists the table and pages, an argument prints one command's help or says there is none")
for argc in range(1, 6):
    fuzz("ip27_monitor_r3.fn_2fefc.call_command.argc%d" % argc, 0x2FEFC, 8, lambda r, n=argc: (FZ, n),
         {0x32CBC: ("callrng", 1, lambda r, n=argc: seq([r.getrandbits(64) for _ in range(n - 1)] + [WIN + 0x2CED0])),
          0x3F80: ("callrng", 0, lambda r: seq([r.choice((0, 1 << 18, 0x1234))])), 0x5598: (6, "a"), 0x2CED0: (4, "a")}, ret_bits=64,
         init=lambda r, a: [(FZ, struct.pack(">Q", FZ + 0x400)), (FZ + 0x400 + 224, struct.pack(">Q", r.getrandbits(64)))],
         out=[(FZ + 0x410, 8)], note="the popped words in order, the address last; status bit 18 picks the call through the gp switch")
for argc in range(1, 4):
    fuzz("ip27_monitor_r3.fn_300d0.jump_command.argc%d" % argc, 0x300D0, 6, lambda r, n=argc: (FZ, n),
         {0x32CBC: ("callrng", 1, lambda r, n=argc: seq([r.getrandbits(64) for _ in range(n)])), 0x30018: (4, "a"), 0x57844: "printf"}, ret_bits=64,
         init=lambda r, a: [(FZ + 8, struct.pack(">Q", FZ + 0x100))], note="the optional words, then the address, go to the jump and its result is printed")
fuzz("ip27_monitor_r3.fn_30018.jump_to_address", 0x30018, 16, lambda r: (r.getrandbits(64), r.getrandbits(64), r.getrandbits(64), FZ),
     {0x57844: "printf", 0x46D4: (1, "z"), 0x4700: (1, "z"), 0x3AAC: (0, "z"), 0x45F8: (5, "a")}, ret_bits=64,
     init=lambda r, a: [(FZ, struct.pack(">I", r.choice((0, 1, 2, 3)))), (FZ + 15, bytes([r.choice((0, 1))]))],
     note="the address line unless byte 15 is set, the cache invalidation and the fourth argument for kind 2")
fuzz("ip27_monitor_r3.fn_2e36c.mode_switch_command", 0x2E36C, 24, lambda r: (FZ,),
     {0x32560: (2, "a"), 0x4791C: ("callrng", 2, lambda r: seq([r.choice((0, 1)) for _ in range(10)])), 0x57844: "printf", 0x5340: (3, "s"),
      0x580E8: (1, "s"), 0x3F80: (0, "a"), 0x55738: (1, "a"), 0x54F1C: (1, "a"), 0x548FC: (0, "a")}, ret_bits=64,
     init=lambda r, a: [(FZ + 8, struct.pack(">Q", FZ + 0x100)), (FZ + 0x100, struct.pack(">I", r.choice((0, 0, 1))))],
     note="dex, unc, cac and hell by the compare results, with the mode flag set or clear")
fuzz("ip27_monitor_r3.fn_2d7dc.bist_command", 0x2D7DC, 64, lambda r: (FZ, r.choice((0, 1, 2))),
     {0x32CBC: ("callrng", 1, lambda r: seq([r.getrandbits(64)])), 0x5AC1C: (0, "a"), 0x32560: (2, "a"),
      0x5566C: ("callrng", 2, lambda r: seq([r.choice((0, 1)) for _ in range(12)])), 0x57844: "printf", 0x37F90: (2, "z"),
      0x2D750: (1, "g"), 0x2D51C: (2, "z"), 0x2D490: (1, "z"), 0x2D2E8: (2, "z"), 0x2D218: (1, "z"), 0x2D168: (2, "z"), 0x2D0DC: (1, "z"), 0x2D02C: (2, "z")},
     ret_bits=0, note="the five switch letters present or not, local or remote, and each test it picks")
