"""Seeded random scenarios for package aq: the BASEIO PROM load and the hub passes of slices 5 and 6."""

from fuzz import FZ, fuzz
from scenarios_an import blk_table

BLK = FZ + 0x4000
ARGS = (0, 1, 2, 7, 0x40, BLK, BLK, FZ + 0x1000, FZ + 0x2000)

fuzz("aq.fn_47c9c.load_baseio_prom.s0", 0x47C9C, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x03AAC: (6, "s"), 0x2A674: (6, "s"), 0x2A718: (6, "s"), 0x2A840: (6, "s"), 0x2A9A0: (6, "s"), 0x2AA0C: (6, "s"), 0x2AA8C: (6, "s"), 0x2AC04: (6, "s"), 0x2AC3C: (6, "s"), 0x2AD8C: (6, "s"), 0x478D0: (6, "s"), 0x4791C: (6, "s"), 0x47C9C: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x58A40: (6, "s"), 0x58AC4: (6, "s"), 0x5AC1C: (6, "s"), 0x5AEE4: (6, "s"), 0x5AF4C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_47c9c.load_baseio_prom.s1", 0x47C9C, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x03AAC: (6, "s"), 0x2A674: (6, "s"), 0x2A718: (6, "s"), 0x2A840: (6, "s"), 0x2A9A0: (6, "s"), 0x2AA0C: (6, "s"), 0x2AA8C: (6, "s"), 0x2AC04: (6, "s"), 0x2AC3C: (6, "s"), 0x2AD8C: (6, "s"), 0x478D0: (6, "s"), 0x4791C: (6, "s"), 0x47C9C: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x58A40: (6, "s"), 0x58AC4: (6, "s"), 0x5AC1C: (6, "s"), 0x5AEE4: (6, "s"), 0x5AF4C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_47c9c.load_baseio_prom.s3", 0x47C9C, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x03AAC: (6, "s"), 0x2A674: (6, "s"), 0x2A718: (6, "s"), 0x2A840: (6, "s"), 0x2A9A0: (6, "s"), 0x2AA0C: (6, "s"), 0x2AA8C: (6, "s"), 0x2AC04: (6, "s"), 0x2AC3C: (6, "s"), 0x2AD8C: (6, "s"), 0x478D0: (6, "s"), 0x4791C: (6, "s"), 0x47C9C: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x58A40: (6, "s"), 0x58AC4: (6, "s"), 0x5AC1C: (6, "s"), 0x5AEE4: (6, "s"), 0x5AF4C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_47c9c.load_baseio_prom.s4", 0x47C9C, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x03AAC: (6, "s"), 0x2A674: (6, "s"), 0x2A718: (6, "s"), 0x2A840: (6, "s"), 0x2A9A0: (6, "s"), 0x2AA0C: (6, "s"), 0x2AA8C: (6, "s"), 0x2AC04: (6, "s"), 0x2AC3C: (6, "s"), 0x2AD8C: (6, "s"), 0x478D0: (6, "s"), 0x4791C: (6, "s"), 0x47C9C: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x58A40: (6, "s"), 0x58AC4: (6, "s"), 0x5AC1C: (6, "s"), 0x5AEE4: (6, "s"), 0x5AF4C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_47c9c.load_baseio_prom.s5", 0x47C9C, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x03AAC: (6, "s"), 0x2A674: (6, "s"), 0x2A718: (6, "s"), 0x2A840: (6, "s"), 0x2A9A0: (6, "s"), 0x2AA0C: (6, "s"), 0x2AA8C: (6, "s"), 0x2AC04: (6, "s"), 0x2AC3C: (6, "s"), 0x2AD8C: (6, "s"), 0x478D0: (6, "s"), 0x4791C: (6, "s"), 0x47C9C: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x58A40: (6, "s"), 0x58AC4: (6, "s"), 0x5AC1C: (6, "s"), 0x5AEE4: (6, "s"), 0x5AF4C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_47c9c.load_baseio_prom.s6", 0x47C9C, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x03AAC: (6, "s"), 0x2A674: (6, "s"), 0x2A718: (6, "s"), 0x2A840: (6, "s"), 0x2A9A0: (6, "s"), 0x2AA0C: (6, "s"), 0x2AA8C: (6, "s"), 0x2AC04: (6, "s"), 0x2AC3C: (6, "s"), 0x2AD8C: (6, "s"), 0x478D0: (6, "s"), 0x4791C: (6, "s"), 0x47C9C: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x58A40: (6, "s"), 0x58AC4: (6, "s"), 0x5AC1C: (6, "s"), 0x5AEE4: (6, "s"), 0x5AF4C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_482f0.note_hub_boards.s1", 0x482F0, 1, lambda r: (),
     {0x393CC: (6, "s"), 0x3952C: (6, "s"), 0x45884: (6, "s"), 0x585A8: (6, "s"), 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("aq.fn_482f0.note_hub_boards.s3", 0x482F0, 1, lambda r: (),
     {0x393CC: (6, "s"), 0x3952C: (6, "s"), 0x45884: (6, "s"), 0x585A8: (6, "s"), 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("aq.fn_482f0.note_hub_boards.s19", 0x482F0, 1, lambda r: (),
     {0x393CC: (6, "s"), 0x3952C: (6, "s"), 0x45884: (6, "s"), 0x585A8: (6, "s"), 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("aq.fn_484c0.choose_xbox_nasid.s0", 0x484C0, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x394BC: (6, "s"), 0x39508: (6, "s"), 0x50FC0: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("aq.fn_484c0.choose_xbox_nasid.s1", 0x484C0, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x394BC: (6, "s"), 0x39508: (6, "s"), 0x50FC0: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("aq.fn_484c0.choose_xbox_nasid.s2", 0x484C0, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x394BC: (6, "s"), 0x39508: (6, "s"), 0x50FC0: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("aq.fn_484c0.choose_xbox_nasid.s3", 0x484C0, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x394BC: (6, "s"), 0x39508: (6, "s"), 0x50FC0: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("aq.fn_484c0.choose_xbox_nasid.s4", 0x484C0, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x394BC: (6, "s"), 0x39508: (6, "s"), 0x50FC0: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("aq.fn_484c0.choose_xbox_nasid.s5", 0x484C0, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x394BC: (6, "s"), 0x39508: (6, "s"), 0x50FC0: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("aq.fn_48634.announce_master.s0", 0x48634, 1, lambda r: (BLK,),
     {0x3952C: (6, "s"), 0x3D0B4: (6, "s"), 0x45884: (6, "s"), 0x474A8: (6, "s"), 0x5566C: (6, "s"), 0x58B60: (6, "s"), 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_48634.announce_master.s1", 0x48634, 1, lambda r: (BLK,),
     {0x3952C: (6, "s"), 0x3D0B4: (6, "s"), 0x45884: (6, "s"), 0x474A8: (6, "s"), 0x5566C: (6, "s"), 0x58B60: (6, "s"), 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_48634.announce_master.s3", 0x48634, 1, lambda r: (BLK,),
     {0x3952C: (6, "s"), 0x3D0B4: (6, "s"), 0x45884: (6, "s"), 0x474A8: (6, "s"), 0x5566C: (6, "s"), 0x58B60: (6, "s"), 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_48634.announce_master.s6", 0x48634, 1, lambda r: (BLK,),
     {0x3952C: (6, "s"), 0x3D0B4: (6, "s"), 0x45884: (6, "s"), 0x474A8: (6, "s"), 0x5566C: (6, "s"), 0x58B60: (6, "s"), 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_48634.announce_master.s7", 0x48634, 1, lambda r: (BLK,),
     {0x3952C: (6, "s"), 0x3D0B4: (6, "s"), 0x45884: (6, "s"), 0x474A8: (6, "s"), 0x5566C: (6, "s"), 0x58B60: (6, "s"), 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_48634.announce_master.s8", 0x48634, 1, lambda r: (BLK,),
     {0x3952C: (6, "s"), 0x3D0B4: (6, "s"), 0x45884: (6, "s"), 0x474A8: (6, "s"), 0x5566C: (6, "s"), 0x58B60: (6, "s"), 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_4899c.ust_change.s0", 0x4899C, 1, lambda r: (BLK,),
     {0x04010: (6, "s"), 0x39BAC: (6, "s"), 0x39C14: (6, "s"), 0x3AB30: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_4899c.ust_change.s1", 0x4899C, 1, lambda r: (BLK,),
     {0x04010: (6, "s"), 0x39BAC: (6, "s"), 0x39C14: (6, "s"), 0x3AB30: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_4899c.ust_change.s2", 0x4899C, 1, lambda r: (BLK,),
     {0x04010: (6, "s"), 0x39BAC: (6, "s"), 0x39C14: (6, "s"), 0x3AB30: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_4899c.ust_change.s3", 0x4899C, 1, lambda r: (BLK,),
     {0x04010: (6, "s"), 0x39BAC: (6, "s"), 0x39C14: (6, "s"), 0x3AB30: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_4899c.ust_change.s4", 0x4899C, 1, lambda r: (BLK,),
     {0x04010: (6, "s"), 0x39BAC: (6, "s"), 0x39C14: (6, "s"), 0x3AB30: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_4899c.ust_change.s5", 0x4899C, 1, lambda r: (BLK,),
     {0x04010: (6, "s"), 0x39BAC: (6, "s"), 0x39C14: (6, "s"), 0x3AB30: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_48b08.check_frequencies.s0", 0x48B08, 1, lambda r: (BLK,),
     {0x39C8C: (6, "s"), 0x46B84: (6, "s"), 0x5390C: (6, "s"), 0x53954: (6, "s"), 0x54ECC: (6, "s"), 0x55104: (6, "s"), 0x55590: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x58B60: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_48b08.check_frequencies.s1", 0x48B08, 1, lambda r: (BLK,),
     {0x39C8C: (6, "s"), 0x46B84: (6, "s"), 0x5390C: (6, "s"), 0x53954: (6, "s"), 0x54ECC: (6, "s"), 0x55104: (6, "s"), 0x55590: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x58B60: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_48b08.check_frequencies.s2", 0x48B08, 1, lambda r: (BLK,),
     {0x39C8C: (6, "s"), 0x46B84: (6, "s"), 0x5390C: (6, "s"), 0x53954: (6, "s"), 0x54ECC: (6, "s"), 0x55104: (6, "s"), 0x55590: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x58B60: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_48b08.check_frequencies.s3", 0x48B08, 1, lambda r: (BLK,),
     {0x39C8C: (6, "s"), 0x46B84: (6, "s"), 0x5390C: (6, "s"), 0x53954: (6, "s"), 0x54ECC: (6, "s"), 0x55104: (6, "s"), 0x55590: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x58B60: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_48b08.check_frequencies.s4", 0x48B08, 1, lambda r: (BLK,),
     {0x39C8C: (6, "s"), 0x46B84: (6, "s"), 0x5390C: (6, "s"), 0x53954: (6, "s"), 0x54ECC: (6, "s"), 0x55104: (6, "s"), 0x55590: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x58B60: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_48b08.check_frequencies.s5", 0x48B08, 1, lambda r: (BLK,),
     {0x39C8C: (6, "s"), 0x46B84: (6, "s"), 0x5390C: (6, "s"), 0x53954: (6, "s"), 0x54ECC: (6, "s"), 0x55104: (6, "s"), 0x55590: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x58B60: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_491e8.set_hub_fences.s0", 0x491E8, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x39FF0: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("aq.fn_491e8.set_hub_fences.s1", 0x491E8, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x39FF0: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("aq.fn_491e8.set_hub_fences.s2", 0x491E8, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x39FF0: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("aq.fn_491e8.set_hub_fences.s3", 0x491E8, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x39FF0: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("aq.fn_491e8.set_hub_fences.s4", 0x491E8, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x39FF0: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("aq.fn_491e8.set_hub_fences.s5", 0x491E8, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x39FF0: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("aq.fn_492d0.test_node_cpus.s0", 0x492D0, 1, lambda r: (r.choice(ARGS), r.choice(ARGS)),
     {0x45884: (6, "s"), 0x474A8: (6, "s"), 0x4A90C: (6, "s"), 0x50320: (6, "s"), 0x55220: (6, "s"), 0x57844: "printf", 0x581B4: (6, "s"), 0x58AC4: (6, "s"), 0x5AEE4: (6, "s"), 0x5AF4C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_492d0.test_node_cpus.s1", 0x492D0, 1, lambda r: (r.choice(ARGS), r.choice(ARGS)),
     {0x45884: (6, "s"), 0x474A8: (6, "s"), 0x4A90C: (6, "s"), 0x50320: (6, "s"), 0x55220: (6, "s"), 0x57844: "printf", 0x581B4: (6, "s"), 0x58AC4: (6, "s"), 0x5AEE4: (6, "s"), 0x5AF4C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_492d0.test_node_cpus.s2", 0x492D0, 1, lambda r: (r.choice(ARGS), r.choice(ARGS)),
     {0x45884: (6, "s"), 0x474A8: (6, "s"), 0x4A90C: (6, "s"), 0x50320: (6, "s"), 0x55220: (6, "s"), 0x57844: "printf", 0x581B4: (6, "s"), 0x58AC4: (6, "s"), 0x5AEE4: (6, "s"), 0x5AF4C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_492d0.test_node_cpus.s3", 0x492D0, 1, lambda r: (r.choice(ARGS), r.choice(ARGS)),
     {0x45884: (6, "s"), 0x474A8: (6, "s"), 0x4A90C: (6, "s"), 0x50320: (6, "s"), 0x55220: (6, "s"), 0x57844: "printf", 0x581B4: (6, "s"), 0x58AC4: (6, "s"), 0x5AEE4: (6, "s"), 0x5AF4C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_492d0.test_node_cpus.s4", 0x492D0, 1, lambda r: (r.choice(ARGS), r.choice(ARGS)),
     {0x45884: (6, "s"), 0x474A8: (6, "s"), 0x4A90C: (6, "s"), 0x50320: (6, "s"), 0x55220: (6, "s"), 0x57844: "printf", 0x581B4: (6, "s"), 0x58AC4: (6, "s"), 0x5AEE4: (6, "s"), 0x5AF4C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("aq.fn_492d0.test_node_cpus.s5", 0x492D0, 1, lambda r: (r.choice(ARGS), r.choice(ARGS)),
     {0x45884: (6, "s"), 0x474A8: (6, "s"), 0x4A90C: (6, "s"), 0x50320: (6, "s"), 0x55220: (6, "s"), 0x57844: "printf", 0x581B4: (6, "s"), 0x58AC4: (6, "s"), 0x5AEE4: (6, "s"), 0x5AF4C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")
