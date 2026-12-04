"""Seeded random scenarios for package ap: the Hub's I2C write, the backplane frequency check, the EEPROM write and the board description of slice 6."""

from fuzz import FZ, fuzz
from scenarios_an import blk_table

BLK = FZ + 0x4000
ARGS = (0, 1, 2, 7, 0x40, BLK, BLK, FZ + 0x1000, FZ + 0x2000)

fuzz("ap.fn_3958c.i2c_write.s3", 0x3958C, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x3978C: (6, "s"), 0x5AD4C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3958c.i2c_write.s4", 0x3958C, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x3978C: (6, "s"), 0x5AD4C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3958c.i2c_write.s5", 0x3958C, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x3978C: (6, "s"), 0x5AD4C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3958c.i2c_write.s8", 0x3958C, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x3978C: (6, "s"), 0x5AD4C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3958c.i2c_write.s9", 0x3958C, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x3978C: (6, "s"), 0x5AD4C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3958c.i2c_write.s10", 0x3958C, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x3978C: (6, "s"), 0x5AD4C: (6, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3a3a4.check_backplane_frequency.s0", 0x3A3A4, 1, lambda r: (r.choice(ARGS), r.choice(ARGS)),
     {0x3A20C: (6, "s"), 0x3A21C: (6, "s"), 0x3A238: (6, "s"), 0x3A2D0: (6, "s"), 0x3D124: (6, "s"), 0x42758: (6, "s"), 0x44C94: (6, "s"), 0x569CC: "printf", 0x57844: "printf"},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3a3a4.check_backplane_frequency.s1", 0x3A3A4, 1, lambda r: (r.choice(ARGS), r.choice(ARGS)),
     {0x3A20C: (6, "s"), 0x3A21C: (6, "s"), 0x3A238: (6, "s"), 0x3A2D0: (6, "s"), 0x3D124: (6, "s"), 0x42758: (6, "s"), 0x44C94: (6, "s"), 0x569CC: "printf", 0x57844: "printf"},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3a3a4.check_backplane_frequency.s2", 0x3A3A4, 1, lambda r: (r.choice(ARGS), r.choice(ARGS)),
     {0x3A20C: (6, "s"), 0x3A21C: (6, "s"), 0x3A238: (6, "s"), 0x3A2D0: (6, "s"), 0x3D124: (6, "s"), 0x42758: (6, "s"), 0x44C94: (6, "s"), 0x569CC: "printf", 0x57844: "printf"},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3a3a4.check_backplane_frequency.s3", 0x3A3A4, 1, lambda r: (r.choice(ARGS), r.choice(ARGS)),
     {0x3A20C: (6, "s"), 0x3A21C: (6, "s"), 0x3A238: (6, "s"), 0x3A2D0: (6, "s"), 0x3D124: (6, "s"), 0x42758: (6, "s"), 0x44C94: (6, "s"), 0x569CC: "printf", 0x57844: "printf"},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3a3a4.check_backplane_frequency.s4", 0x3A3A4, 1, lambda r: (r.choice(ARGS), r.choice(ARGS)),
     {0x3A20C: (6, "s"), 0x3A21C: (6, "s"), 0x3A238: (6, "s"), 0x3A2D0: (6, "s"), 0x3D124: (6, "s"), 0x42758: (6, "s"), 0x44C94: (6, "s"), 0x569CC: "printf", 0x57844: "printf"},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3a3a4.check_backplane_frequency.s5", 0x3A3A4, 1, lambda r: (r.choice(ARGS), r.choice(ARGS)),
     {0x3A20C: (6, "s"), 0x3A21C: (6, "s"), 0x3A238: (6, "s"), 0x3A2D0: (6, "s"), 0x3D124: (6, "s"), 0x42758: (6, "s"), 0x44C94: (6, "s"), 0x569CC: "printf", 0x57844: "printf"},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3a64c.eeprom_write.s0", 0x3A64C, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x3958C: (6, "s"), 0x546B0: (2, "s"), 0x54E20: (1, "s"), 0x556D8: (1, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3a64c.eeprom_write.s1", 0x3A64C, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x3958C: (6, "s"), 0x546B0: (2, "s"), 0x54E20: (1, "s"), 0x556D8: (1, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3a64c.eeprom_write.s2", 0x3A64C, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x3958C: (6, "s"), 0x546B0: (2, "s"), 0x54E20: (1, "s"), 0x556D8: (1, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3a64c.eeprom_write.s3", 0x3A64C, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x3958C: (6, "s"), 0x546B0: (2, "s"), 0x54E20: (1, "s"), 0x556D8: (1, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3a64c.eeprom_write.s4", 0x3A64C, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x3958C: (6, "s"), 0x546B0: (2, "s"), 0x54E20: (1, "s"), 0x556D8: (1, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3a64c.eeprom_write.s5", 0x3A64C, 1, lambda r: (r.choice(ARGS), r.choice(ARGS), r.choice(ARGS), r.choice(ARGS)),
     {0x3958C: (6, "s"), 0x546B0: (2, "s"), 0x54E20: (1, "s"), 0x556D8: (1, "s")},
     init=blk_table, ret_bits=64, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3a7dc.board_description.s1", 0x3A7DC, 1, lambda r: (r.choice(ARGS),),
     {0x04010: (6, "s"), 0x3A64C: (6, "s"), 0x3AAF0: (6, "s"), 0x54E20: (6, "s"), 0x581B4: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3a7dc.board_description.s3", 0x3A7DC, 1, lambda r: (r.choice(ARGS),),
     {0x04010: (6, "s"), 0x3A64C: (6, "s"), 0x3AAF0: (6, "s"), 0x54E20: (6, "s"), 0x581B4: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3a7dc.board_description.s5", 0x3A7DC, 1, lambda r: (r.choice(ARGS),),
     {0x04010: (6, "s"), 0x3A64C: (6, "s"), 0x3AAF0: (6, "s"), 0x54E20: (6, "s"), 0x581B4: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3a7dc.board_description.s8", 0x3A7DC, 1, lambda r: (r.choice(ARGS),),
     {0x04010: (6, "s"), 0x3A64C: (6, "s"), 0x3AAF0: (6, "s"), 0x54E20: (6, "s"), 0x581B4: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3a7dc.board_description.s9", 0x3A7DC, 1, lambda r: (r.choice(ARGS),),
     {0x04010: (6, "s"), 0x3A64C: (6, "s"), 0x3AAF0: (6, "s"), 0x54E20: (6, "s"), 0x581B4: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")

fuzz("ap.fn_3a7dc.board_description.s10", 0x3A7DC, 1, lambda r: (r.choice(ARGS),),
     {0x04010: (6, "s"), 0x3A64C: (6, "s"), 0x3AAF0: (6, "s"), 0x54E20: (6, "s"), 0x581B4: (6, "s")},
     init=blk_table, ret_bits=0, noise=False,
     note="random table and register values; paths read")
