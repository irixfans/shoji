"""Seeded random scenarios for package ar: the module NIC, router and console passes of slice 6."""

from fuzz import FZ, fuzz
from scenarios_an import blk_table

BLK = FZ + 0x4000
ARGS = (0, 1, 2, 7, 0x40, BLK, BLK, FZ + 0x1000, FZ + 0x2000)

fuzz("ar.fn_4966c.describe_modules.s3", 0x4966C, 1, lambda r: (BLK,),
     {0x04010: (6, "s"), 0x3A7DC: (6, "s"), 0x3A9D8: (6, "s"), 0x3AB30: (6, "s"), 0x41E5C: (6, "s"), 0x46DC0: (6, "s"), 0x474A8: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4966c.describe_modules.s4", 0x4966C, 1, lambda r: (BLK,),
     {0x04010: (6, "s"), 0x3A7DC: (6, "s"), 0x3A9D8: (6, "s"), 0x3AB30: (6, "s"), 0x41E5C: (6, "s"), 0x46DC0: (6, "s"), 0x474A8: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4966c.describe_modules.s5", 0x4966C, 1, lambda r: (BLK,),
     {0x04010: (6, "s"), 0x3A7DC: (6, "s"), 0x3A9D8: (6, "s"), 0x3AB30: (6, "s"), 0x41E5C: (6, "s"), 0x46DC0: (6, "s"), 0x474A8: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4966c.describe_modules.s7", 0x4966C, 1, lambda r: (BLK,),
     {0x04010: (6, "s"), 0x3A7DC: (6, "s"), 0x3A9D8: (6, "s"), 0x3AB30: (6, "s"), 0x41E5C: (6, "s"), 0x46DC0: (6, "s"), 0x474A8: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4966c.describe_modules.s8", 0x4966C, 1, lambda r: (BLK,),
     {0x04010: (6, "s"), 0x3A7DC: (6, "s"), 0x3A9D8: (6, "s"), 0x3AB30: (6, "s"), 0x41E5C: (6, "s"), 0x46DC0: (6, "s"), 0x474A8: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4966c.describe_modules.s9", 0x4966C, 1, lambda r: (BLK,),
     {0x04010: (6, "s"), 0x3A7DC: (6, "s"), 0x3A9D8: (6, "s"), 0x3AB30: (6, "s"), 0x41E5C: (6, "s"), 0x46DC0: (6, "s"), 0x474A8: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_49a20.read_meta_router_nic.s0", 0x49A20, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3AC48: (6, "s"), 0x3AE4C: (6, "s"), 0x3C248: (6, "s"), 0x40510: (6, "s"), 0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x569CC: "printf"},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_49a20.read_meta_router_nic.s1", 0x49A20, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3AC48: (6, "s"), 0x3AE4C: (6, "s"), 0x3C248: (6, "s"), 0x40510: (6, "s"), 0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x569CC: "printf"},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_49a20.read_meta_router_nic.s2", 0x49A20, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3AC48: (6, "s"), 0x3AE4C: (6, "s"), 0x3C248: (6, "s"), 0x40510: (6, "s"), 0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x569CC: "printf"},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_49a20.read_meta_router_nic.s3", 0x49A20, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3AC48: (6, "s"), 0x3AE4C: (6, "s"), 0x3C248: (6, "s"), 0x40510: (6, "s"), 0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x569CC: "printf"},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_49a20.read_meta_router_nic.s4", 0x49A20, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3AC48: (6, "s"), 0x3AE4C: (6, "s"), 0x3C248: (6, "s"), 0x40510: (6, "s"), 0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x569CC: "printf"},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_49a20.read_meta_router_nic.s5", 0x49A20, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3AC48: (6, "s"), 0x3AE4C: (6, "s"), 0x3C248: (6, "s"), 0x40510: (6, "s"), 0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x569CC: "printf"},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_49bc4.read_module_nic.s2", 0x49BC4, 1, lambda r: (),
     {0x04010: (6, "s"), 0x3A9D8: (6, "s"), 0x3AAF0: (6, "s"), 0x3AB30: (6, "s"), 0x3AC20: (6, "s"), 0x40510: (6, "s"), 0x41DF4: (6, "s"), 0x41E5C: (6, "s"), 0x45884: (6, "s"), 0x46DC0: (6, "s"), 0x474A8: (6, "s"), 0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_49bc4.read_module_nic.s5", 0x49BC4, 1, lambda r: (),
     {0x04010: (6, "s"), 0x3A9D8: (6, "s"), 0x3AAF0: (6, "s"), 0x3AB30: (6, "s"), 0x3AC20: (6, "s"), 0x40510: (6, "s"), 0x41DF4: (6, "s"), 0x41E5C: (6, "s"), 0x45884: (6, "s"), 0x46DC0: (6, "s"), 0x474A8: (6, "s"), 0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_49bc4.read_module_nic.s9", 0x49BC4, 1, lambda r: (),
     {0x04010: (6, "s"), 0x3A9D8: (6, "s"), 0x3AAF0: (6, "s"), 0x3AB30: (6, "s"), 0x3AC20: (6, "s"), 0x40510: (6, "s"), 0x41DF4: (6, "s"), 0x41E5C: (6, "s"), 0x45884: (6, "s"), 0x46DC0: (6, "s"), 0x474A8: (6, "s"), 0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_49bc4.read_module_nic.s10", 0x49BC4, 1, lambda r: (),
     {0x04010: (6, "s"), 0x3A9D8: (6, "s"), 0x3AAF0: (6, "s"), 0x3AB30: (6, "s"), 0x3AC20: (6, "s"), 0x40510: (6, "s"), 0x41DF4: (6, "s"), 0x41E5C: (6, "s"), 0x45884: (6, "s"), 0x46DC0: (6, "s"), 0x474A8: (6, "s"), 0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_49bc4.read_module_nic.s11", 0x49BC4, 1, lambda r: (),
     {0x04010: (6, "s"), 0x3A9D8: (6, "s"), 0x3AAF0: (6, "s"), 0x3AB30: (6, "s"), 0x3AC20: (6, "s"), 0x40510: (6, "s"), 0x41DF4: (6, "s"), 0x41E5C: (6, "s"), 0x45884: (6, "s"), 0x46DC0: (6, "s"), 0x474A8: (6, "s"), 0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_49bc4.read_module_nic.s14", 0x49BC4, 1, lambda r: (),
     {0x04010: (6, "s"), 0x3A9D8: (6, "s"), 0x3AAF0: (6, "s"), 0x3AB30: (6, "s"), 0x3AC20: (6, "s"), 0x40510: (6, "s"), 0x41DF4: (6, "s"), 0x41E5C: (6, "s"), 0x45884: (6, "s"), 0x46DC0: (6, "s"), 0x474A8: (6, "s"), 0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a008.read_router_nics.s0", 0x4A008, 1, lambda r: (),
     {0x3AC48: (6, "s"), 0x3BA14: (6, "s"), 0x40510: (6, "s"), 0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x569CC: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a008.read_router_nics.s1", 0x4A008, 1, lambda r: (),
     {0x3AC48: (6, "s"), 0x3BA14: (6, "s"), 0x40510: (6, "s"), 0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x569CC: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a008.read_router_nics.s2", 0x4A008, 1, lambda r: (),
     {0x3AC48: (6, "s"), 0x3BA14: (6, "s"), 0x40510: (6, "s"), 0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x569CC: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a008.read_router_nics.s3", 0x4A008, 1, lambda r: (),
     {0x3AC48: (6, "s"), 0x3BA14: (6, "s"), 0x40510: (6, "s"), 0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x569CC: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a008.read_router_nics.s4", 0x4A008, 1, lambda r: (),
     {0x3AC48: (6, "s"), 0x3BA14: (6, "s"), 0x40510: (6, "s"), 0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x569CC: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a008.read_router_nics.s5", 0x4A008, 1, lambda r: (),
     {0x3AC48: (6, "s"), 0x3BA14: (6, "s"), 0x40510: (6, "s"), 0x4CF50: (6, "s"), 0x54E20: (6, "s"), 0x569CC: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a308.link_pass.s0", 0x4A308, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3B844: (6, "s"), 0x3BA14: (6, "s"), 0x3BB24: (6, "s"), 0x3BB8C: (6, "s"), 0x3C248: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a308.link_pass.s1", 0x4A308, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3B844: (6, "s"), 0x3BA14: (6, "s"), 0x3BB24: (6, "s"), 0x3BB8C: (6, "s"), 0x3C248: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a308.link_pass.s2", 0x4A308, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3B844: (6, "s"), 0x3BA14: (6, "s"), 0x3BB24: (6, "s"), 0x3BB8C: (6, "s"), 0x3C248: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a308.link_pass.s3", 0x4A308, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3B844: (6, "s"), 0x3BA14: (6, "s"), 0x3BB24: (6, "s"), 0x3BB8C: (6, "s"), 0x3C248: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a308.link_pass.s4", 0x4A308, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3B844: (6, "s"), 0x3BA14: (6, "s"), 0x3BB24: (6, "s"), 0x3BB8C: (6, "s"), 0x3C248: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a308.link_pass.s5", 0x4A308, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3B844: (6, "s"), 0x3BA14: (6, "s"), 0x3BB24: (6, "s"), 0x3BB8C: (6, "s"), 0x3C248: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a5e0.add_routers.s0", 0x4A5E0, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3C248: (6, "s"), 0x3C2C8: (6, "s"), 0x3C430: (6, "s"), 0x50320: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a5e0.add_routers.s1", 0x4A5E0, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3C248: (6, "s"), 0x3C2C8: (6, "s"), 0x3C430: (6, "s"), 0x50320: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a5e0.add_routers.s2", 0x4A5E0, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3C248: (6, "s"), 0x3C2C8: (6, "s"), 0x3C430: (6, "s"), 0x50320: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a5e0.add_routers.s3", 0x4A5E0, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3C248: (6, "s"), 0x3C2C8: (6, "s"), 0x3C430: (6, "s"), 0x50320: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a5e0.add_routers.s4", 0x4A5E0, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3C248: (6, "s"), 0x3C2C8: (6, "s"), 0x3C430: (6, "s"), 0x50320: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a5e0.add_routers.s5", 0x4A5E0, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3C248: (6, "s"), 0x3C2C8: (6, "s"), 0x3C430: (6, "s"), 0x50320: (6, "s"), 0x569CC: "printf", 0x57844: "printf", 0x5AC1C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4a82c.mark_headless.s0", 0x4A82C, 1, lambda r: (BLK,),
     {0x55FD8: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("ar.fn_4a82c.mark_headless.s1", 0x4A82C, 1, lambda r: (BLK,),
     {0x55FD8: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("ar.fn_4a82c.mark_headless.s2", 0x4A82C, 1, lambda r: (BLK,),
     {0x55FD8: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("ar.fn_4a82c.mark_headless.s3", 0x4A82C, 1, lambda r: (BLK,),
     {0x55FD8: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("ar.fn_4a82c.mark_headless.s4", 0x4A82C, 1, lambda r: (BLK,),
     {0x55FD8: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("ar.fn_4a82c.mark_headless.s5", 0x4A82C, 1, lambda r: (BLK,),
     {0x55FD8: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("ar.fn_4aa70.check_sn_name.s0", 0x4AA70, 1, lambda r: (r.choice(ARGS),),
     {0x57844: "printf"},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4aa70.check_sn_name.s1", 0x4AA70, 1, lambda r: (r.choice(ARGS),),
     {0x57844: "printf"},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4aa70.check_sn_name.s3", 0x4AA70, 1, lambda r: (r.choice(ARGS),),
     {0x57844: "printf"},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4aa70.check_sn_name.s6", 0x4AA70, 1, lambda r: (r.choice(ARGS),),
     {0x57844: "printf"},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4aa70.check_sn_name.s7", 0x4AA70, 1, lambda r: (r.choice(ARGS),),
     {0x57844: "printf"},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4aa70.check_sn_name.s8", 0x4AA70, 1, lambda r: (r.choice(ARGS),),
     {0x57844: "printf"},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4abb8.meta_router_setup.s0", 0x4ABB8, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3C9B4: (6, "s"), 0x3CBAC: (6, "s"), 0x3CD44: (6, "s"), 0x46B84: (6, "s"), 0x57844: "printf"},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4abb8.meta_router_setup.s1", 0x4ABB8, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3C9B4: (6, "s"), 0x3CBAC: (6, "s"), 0x3CD44: (6, "s"), 0x46B84: (6, "s"), 0x57844: "printf"},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4abb8.meta_router_setup.s2", 0x4ABB8, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3C9B4: (6, "s"), 0x3CBAC: (6, "s"), 0x3CD44: (6, "s"), 0x46B84: (6, "s"), 0x57844: "printf"},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4abb8.meta_router_setup.s3", 0x4ABB8, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3C9B4: (6, "s"), 0x3CBAC: (6, "s"), 0x3CD44: (6, "s"), 0x46B84: (6, "s"), 0x57844: "printf"},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4abb8.meta_router_setup.s4", 0x4ABB8, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3C9B4: (6, "s"), 0x3CBAC: (6, "s"), 0x3CD44: (6, "s"), 0x46B84: (6, "s"), 0x57844: "printf"},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4abb8.meta_router_setup.s5", 0x4ABB8, 1, lambda r: (BLK, r.choice(ARGS)),
     {0x3C9B4: (6, "s"), 0x3CBAC: (6, "s"), 0x3CD44: (6, "s"), 0x46B84: (6, "s"), 0x57844: "printf"},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4add4.set_console.s0", 0x4ADD4, 1, lambda r: (BLK,),
     {0x3C740: (6, "s"), 0x4793C: (6, "s"), 0x548FC: (6, "s"), 0x55104: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s"), 0x5AD88: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4add4.set_console.s1", 0x4ADD4, 1, lambda r: (BLK,),
     {0x3C740: (6, "s"), 0x4793C: (6, "s"), 0x548FC: (6, "s"), 0x55104: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s"), 0x5AD88: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4add4.set_console.s2", 0x4ADD4, 1, lambda r: (BLK,),
     {0x3C740: (6, "s"), 0x4793C: (6, "s"), 0x548FC: (6, "s"), 0x55104: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s"), 0x5AD88: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4add4.set_console.s3", 0x4ADD4, 1, lambda r: (BLK,),
     {0x3C740: (6, "s"), 0x4793C: (6, "s"), 0x548FC: (6, "s"), 0x55104: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s"), 0x5AD88: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4add4.set_console.s4", 0x4ADD4, 1, lambda r: (BLK,),
     {0x3C740: (6, "s"), 0x4793C: (6, "s"), 0x548FC: (6, "s"), 0x55104: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s"), 0x5AD88: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

fuzz("ar.fn_4add4.set_console.s5", 0x4ADD4, 1, lambda r: (BLK,),
     {0x3C740: (6, "s"), 0x4793C: (6, "s"), 0x548FC: (6, "s"), 0x55104: (6, "s"), 0x57844: "printf", 0x5AC1C: (6, "s"), 0x5AD88: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; outline only: the first paths its random inputs reach")

KS = {'28a48': [0, 1, 5, 6, 8, 9, 10], '28f78': [0, 2, 11, 13], '4a90c': [0, 1, 2, 3, 4, 5, 6, 7]}

import struct  # noqa: E402

from fuzz import rand_bytes  # noqa: E402
from scenarios import NODE_RAM  # noqa: E402


def node_init(r, a):
    """The node's table pointer, its two list offsets and a short chain of component records (flag byte +4, next offset +0)."""
    base = NODE_RAM + (a[0] << 32)
    out = [(base + 0x2000 + 72, struct.pack(">Q", 0x3000)), (base + 0x3000 + 16, struct.pack(">I", r.choice((0, 0x100)))), (base + 0x3000 + 20, struct.pack(">I", r.choice((0, 0x5000))))]
    for i in range(3):
        rec = base + 0x5000 + 0x100 * i
        out += [(rec, struct.pack(">I", 0x100 * (i + 1) + 0x5000 if i < 2 and r.getrandbits(1) else 0)), (rec + 4, bytes([r.choice((0, 1))])), (rec + 136, struct.pack(">Q", r.choice((0, 0x1000))))]
    return out


# 0x4a90c: the node's two component lists and its frequency check.
for k in KS.get("4a90c", range(8)):
    fuzz("ar.fn_4a90c.update_modules.t%d" % k, 0x4A90C, 1, lambda r: (r.choice((0, 2)), r.choice((0, 1))), {0x3A3A4: (2, "g"), 0x3A5AC: (2, "z"), 0x3A60C: (2, "z")}, init=node_init,
         ret_bits=0, noise=False, note="empty and non-empty lists, records with and without the flag")
