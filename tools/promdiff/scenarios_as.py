"""Seeded random scenarios for package as: the node's configuration build of slices 5 and 6."""

from fuzz import FZ, fuzz
from scenarios_an import blk_table

BLK = FZ + 0x4000
ARGS = (0, 1, 2, 7, 0x40, BLK, BLK, FZ + 0x1000, FZ + 0x2000)

fuzz("as.fn_4bccc.build_node_config.s1", 0x4BCCC, 1, lambda r: (r.choice(ARGS), r.choice(ARGS)),
     {0x03F80: (6, "s"), 0x46B04: (6, "s"), 0x46DC0: (6, "s"), 0x474A8: (6, "s"), 0x4A90C: (6, "s"), 0x4B778: (6, "s"), 0x4C61C: (6, "s"), 0x4C980: (6, "s"), 0x4CAEC: (6, "s"), 0x4ED34: (6, "s"), 0x4EE80: (6, "s"), 0x4F0D0: (6, "s"), 0x50320: (6, "s"), 0x507F4: (6, "s"), 0x50A28: (6, "s"), 0x50AD4: (6, "s"), 0x50D6C: (6, "s"), 0x50FC0: (6, "s"), 0x50FF8: (6, "s"), 0x51228: (6, "s"), 0x512D8: (6, "s"), 0x5485C: (6, "s"), 0x54D88: (6, "s"), 0x55104: (6, "s"), 0x55220: (6, "s"), 0x5566C: (6, "s"), 0x559CC: (6, "s"), 0x55FD8: (6, "s"), 0x562CC: (6, "s"), 0x566C8: (6, "s"), 0x568EC: (6, "s"), 0x569CC: "printf", 0x56B9C: (6, "s"), 0x56D68: (6, "s"), 0x57844: "printf", 0x57AFC: (6, "s"), 0x581B4: (6, "s"), 0x58438: (6, "s"), 0x58AC4: (6, "s"), 0x58B60: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("as.fn_4bccc.build_node_config.s7", 0x4BCCC, 1, lambda r: (r.choice(ARGS), r.choice(ARGS)),
     {0x03F80: (6, "s"), 0x46B04: (6, "s"), 0x46DC0: (6, "s"), 0x474A8: (6, "s"), 0x4A90C: (6, "s"), 0x4B778: (6, "s"), 0x4C61C: (6, "s"), 0x4C980: (6, "s"), 0x4CAEC: (6, "s"), 0x4ED34: (6, "s"), 0x4EE80: (6, "s"), 0x4F0D0: (6, "s"), 0x50320: (6, "s"), 0x507F4: (6, "s"), 0x50A28: (6, "s"), 0x50AD4: (6, "s"), 0x50D6C: (6, "s"), 0x50FC0: (6, "s"), 0x50FF8: (6, "s"), 0x51228: (6, "s"), 0x512D8: (6, "s"), 0x5485C: (6, "s"), 0x54D88: (6, "s"), 0x55104: (6, "s"), 0x55220: (6, "s"), 0x5566C: (6, "s"), 0x559CC: (6, "s"), 0x55FD8: (6, "s"), 0x562CC: (6, "s"), 0x566C8: (6, "s"), 0x568EC: (6, "s"), 0x569CC: "printf", 0x56B9C: (6, "s"), 0x56D68: (6, "s"), 0x57844: "printf", 0x57AFC: (6, "s"), 0x581B4: (6, "s"), 0x58438: (6, "s"), 0x58AC4: (6, "s"), 0x58B60: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("as.fn_4bccc.build_node_config.s8", 0x4BCCC, 1, lambda r: (r.choice(ARGS), r.choice(ARGS)),
     {0x03F80: (6, "s"), 0x46B04: (6, "s"), 0x46DC0: (6, "s"), 0x474A8: (6, "s"), 0x4A90C: (6, "s"), 0x4B778: (6, "s"), 0x4C61C: (6, "s"), 0x4C980: (6, "s"), 0x4CAEC: (6, "s"), 0x4ED34: (6, "s"), 0x4EE80: (6, "s"), 0x4F0D0: (6, "s"), 0x50320: (6, "s"), 0x507F4: (6, "s"), 0x50A28: (6, "s"), 0x50AD4: (6, "s"), 0x50D6C: (6, "s"), 0x50FC0: (6, "s"), 0x50FF8: (6, "s"), 0x51228: (6, "s"), 0x512D8: (6, "s"), 0x5485C: (6, "s"), 0x54D88: (6, "s"), 0x55104: (6, "s"), 0x55220: (6, "s"), 0x5566C: (6, "s"), 0x559CC: (6, "s"), 0x55FD8: (6, "s"), 0x562CC: (6, "s"), 0x566C8: (6, "s"), 0x568EC: (6, "s"), 0x569CC: "printf", 0x56B9C: (6, "s"), 0x56D68: (6, "s"), 0x57844: "printf", 0x57AFC: (6, "s"), 0x581B4: (6, "s"), 0x58438: (6, "s"), 0x58AC4: (6, "s"), 0x58B60: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("as.fn_4bccc.build_node_config.s10", 0x4BCCC, 1, lambda r: (r.choice(ARGS), r.choice(ARGS)),
     {0x03F80: (6, "s"), 0x46B04: (6, "s"), 0x46DC0: (6, "s"), 0x474A8: (6, "s"), 0x4A90C: (6, "s"), 0x4B778: (6, "s"), 0x4C61C: (6, "s"), 0x4C980: (6, "s"), 0x4CAEC: (6, "s"), 0x4ED34: (6, "s"), 0x4EE80: (6, "s"), 0x4F0D0: (6, "s"), 0x50320: (6, "s"), 0x507F4: (6, "s"), 0x50A28: (6, "s"), 0x50AD4: (6, "s"), 0x50D6C: (6, "s"), 0x50FC0: (6, "s"), 0x50FF8: (6, "s"), 0x51228: (6, "s"), 0x512D8: (6, "s"), 0x5485C: (6, "s"), 0x54D88: (6, "s"), 0x55104: (6, "s"), 0x55220: (6, "s"), 0x5566C: (6, "s"), 0x559CC: (6, "s"), 0x55FD8: (6, "s"), 0x562CC: (6, "s"), 0x566C8: (6, "s"), 0x568EC: (6, "s"), 0x569CC: "printf", 0x56B9C: (6, "s"), 0x56D68: (6, "s"), 0x57844: "printf", 0x57AFC: (6, "s"), 0x581B4: (6, "s"), 0x58438: (6, "s"), 0x58AC4: (6, "s"), 0x58B60: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("as.fn_4bccc.build_node_config.s13", 0x4BCCC, 1, lambda r: (r.choice(ARGS), r.choice(ARGS)),
     {0x03F80: (6, "s"), 0x46B04: (6, "s"), 0x46DC0: (6, "s"), 0x474A8: (6, "s"), 0x4A90C: (6, "s"), 0x4B778: (6, "s"), 0x4C61C: (6, "s"), 0x4C980: (6, "s"), 0x4CAEC: (6, "s"), 0x4ED34: (6, "s"), 0x4EE80: (6, "s"), 0x4F0D0: (6, "s"), 0x50320: (6, "s"), 0x507F4: (6, "s"), 0x50A28: (6, "s"), 0x50AD4: (6, "s"), 0x50D6C: (6, "s"), 0x50FC0: (6, "s"), 0x50FF8: (6, "s"), 0x51228: (6, "s"), 0x512D8: (6, "s"), 0x5485C: (6, "s"), 0x54D88: (6, "s"), 0x55104: (6, "s"), 0x55220: (6, "s"), 0x5566C: (6, "s"), 0x559CC: (6, "s"), 0x55FD8: (6, "s"), 0x562CC: (6, "s"), 0x566C8: (6, "s"), 0x568EC: (6, "s"), 0x569CC: "printf", 0x56B9C: (6, "s"), 0x56D68: (6, "s"), 0x57844: "printf", 0x57AFC: (6, "s"), 0x581B4: (6, "s"), 0x58438: (6, "s"), 0x58AC4: (6, "s"), 0x58B60: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("as.fn_4bccc.build_node_config.s15", 0x4BCCC, 1, lambda r: (r.choice(ARGS), r.choice(ARGS)),
     {0x03F80: (6, "s"), 0x46B04: (6, "s"), 0x46DC0: (6, "s"), 0x474A8: (6, "s"), 0x4A90C: (6, "s"), 0x4B778: (6, "s"), 0x4C61C: (6, "s"), 0x4C980: (6, "s"), 0x4CAEC: (6, "s"), 0x4ED34: (6, "s"), 0x4EE80: (6, "s"), 0x4F0D0: (6, "s"), 0x50320: (6, "s"), 0x507F4: (6, "s"), 0x50A28: (6, "s"), 0x50AD4: (6, "s"), 0x50D6C: (6, "s"), 0x50FC0: (6, "s"), 0x50FF8: (6, "s"), 0x51228: (6, "s"), 0x512D8: (6, "s"), 0x5485C: (6, "s"), 0x54D88: (6, "s"), 0x55104: (6, "s"), 0x55220: (6, "s"), 0x5566C: (6, "s"), 0x559CC: (6, "s"), 0x55FD8: (6, "s"), 0x562CC: (6, "s"), 0x566C8: (6, "s"), 0x568EC: (6, "s"), 0x569CC: "printf", 0x56B9C: (6, "s"), 0x56D68: (6, "s"), 0x57844: "printf", 0x57AFC: (6, "s"), 0x581B4: (6, "s"), 0x58438: (6, "s"), 0x58AC4: (6, "s"), 0x58B60: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")
