"""Seeded scenarios for package q: the last 43 routines of the second slice (all SGI's instructions in assembly).

Imported at the end of scenarios_ip24.py. Every input comes from the seed, so a scenario reproduces from its name; the seeds are spread over those of a pool of 96 on which stock and rebuild both run to the end."""
import os

from scenarios_ip24 import R0, at, seeded
from scenarios_ip24_u import ARENA, RAMU, arena, known

IP24_Q_ONLY = os.environ.get("IP24_Q_ONLY", "")
POOL = int(os.environ.get("IP24_Q_SEEDS", "0"))                  # a number replaces every routine's seeds with 0..n-1, to search for new ones
SEEDS = {
    "startup_after_reset": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "program_serial_controllers": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "menu_loop": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "report_stage": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "report_command_failure": (0, 5, 11, 18, 23, 30, 35, 42, 47, 52, 60, 65, 72, 77, 85, 90),
    "describe_device": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "start_unit": (0, 5, 11, 18, 23, 30, 35, 42, 47, 52, 60, 65, 72, 77, 85, 90),
    "scan_pass": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "set_up_ports_and_parity": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "start_services": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "open_console": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "set_boot_names": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "autoload": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "find_memory_descriptor": (0, 6, 12, 17, 23, 28, 33, 40, 47, 52, 57, 63, 72, 77, 82, 89),
    "add_memory_descriptor": (0, 5, 11, 17, 23, 29, 35, 41, 47, 53, 59, 65, 71, 77, 83, 90),
    "add_graphics_nodes": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "add_ethernet_node": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "finish_host_command": (0, 1, 6, 8, 13, 22, 32, 40, 44, 47, 63, 68, 70, 78, 82, 89),
    "add_scsi_adapter_node": (1, 7, 14, 22, 27, 32, 39, 45, 50, 55, 61, 67, 72, 78, 85, 91),
    "alloc_scsi_devices": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "rescan_host": (0, 1, 9, 11, 21, 26, 31, 32, 38, 41, 48, 55, 61, 64, 70, 83),
    "restart_host_command": (0, 5, 11, 17, 23, 29, 35, 41, 47, 52, 58, 64, 71, 77, 83, 89),
    "spurious_interrupt": (0, 5, 10, 16, 22, 30, 38, 44, 50, 56, 63, 69, 74, 79, 84, 90),
    "check_transfer_alignment": (9, 20, 24, 28, 33, 45, 48, 51, 54, 56, 70, 72, 80, 83, 84, 85),
    "poll_channels": (0, 6, 12, 17, 22, 27, 32, 41, 48, 53, 58, 64, 69, 78, 84, 90),
    "add_serial_nodes": (0, 6, 12, 18, 25, 31, 37, 43, 50, 55, 61, 66, 73, 79, 84, 90),
    "probe_keyboard_controller": (1, 5, 14, 18, 27, 32, 39, 46, 56, 60, 63, 70, 74, 80, 83, 88),
    "add_keyboard_nodes": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "select_keyboard_map": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "run_ten_byte_command": (0, 5, 15, 22, 28, 35, 38, 42, 48, 56, 62, 68, 76, 82, 86, 91),
    "run_command_retry": (3, 7, 11, 19, 24, 33, 36, 42, 53, 56, 70, 78, 82, 84, 88, 93),
    "check_status": (0, 6, 12, 19, 26, 31, 38, 44, 51, 57, 63, 68, 74, 79, 84, 89),
    "run_short_command": (0, 5, 10, 17, 21, 26, 33, 36, 40, 49, 55, 64, 72, 76, 80, 86),
    "read_block_size": (0, 7, 16, 21, 27, 35, 43, 48, 54, 59, 65, 69, 75, 82, 86, 91),
    "init_scsi_hosts": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "scsi_dma_done": (5, 10, 17, 23, 26, 27, 40, 45, 49, 50, 54, 65, 74, 76, 79, 87),
    "split_path_component": (0, 6, 12, 18, 24, 30, 36, 42, 49, 54, 60, 66, 72, 78, 84, 90),
    "match_cdrom_vendor": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "console_getc_step": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "console_putc_step": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "write_centred_text": (1, 7, 13, 19, 25, 30, 35, 40, 47, 54, 60, 65, 72, 79, 84, 89),
    "run_menu": (0, 6, 12, 18, 24, 30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90),
    "select_menu_item": (1, 5, 15, 22, 28, 34, 39, 44, 50, 56, 60, 66, 73, 77, 84, 90),
}
SMALL = (0, 1, 2, 3, 5, 8, 0x10, 0xFF, 0x7A120)


def args(r):
    """Each argument is mostly a pointer into the arena and sometimes a small value, so a routine that follows pointers and one that counts both get inputs."""
    return tuple(r.choice((R0, R0 + 0x40, R0 + 0x80, R0 + 0xC0)) if r.random() < 0.7 else r.choice(SMALL) for _ in range(4))


def q(name, off, callees, init=None, **kw):
    if IP24_Q_ONLY and name not in IP24_Q_ONLY.split(","):
        return
    seeded("q." + name, off, tuple(range(POOL)) if POOL else SEEDS[name], args=kw.pop("args", args), init=lambda r: arena(r) + known(r) + (init(r) if init else []), ram=RAMU, callees=callees, **kw)


q("startup_after_reset", 0x00624, (0x3BC1C, 0x02A50, 0x00B58, 0x00BD0, 0x00828, 0x041D4, 0x02470, 0x02624, 0x0DB98, 0x025D4, 0x026A8, 0x0E2C4, 0x0E278), stops=(0x0276C, 0x007EC), init=lambda r: [at(0xFFFFFFFFA87C7AD0, r.choice((0xFEEDDEAD, 0xFEEDDEAD, 0)))])
q("program_serial_controllers", 0x02470, (0x3E240, 0x3E250, 0x0E2C4, 0x0E278, 0x0EDF8, 0x0B028, 0x0F0B0, 0x0C630, 0x02808, 0x01E9C, 0x0EA90))
q("menu_loop", 0x02A50, (0x41F88, 0x135D0, 0x15AA0, 0x42030, 0x3BC1C, 0x3E400, 0x420B0, 0x0CCF4), stops=(0x403B0,))
q("report_stage", 0x063C0, (0x0ADF4, 0x3CAC0, 0x3CE24, 0x3DBC8, 0x3CC38))
q("report_command_failure", 0x074BC, (0x1B570, 0x07270, 0x063C0, 0x07328))
q("describe_device", 0x078EC, (0x1C0A8, 0x063C0))
q("start_unit", 0x07BE0, (0x3BC6C, 0x074BC, 0x063C0, 0x07B04, 0x10AB8))
q("scan_pass", 0x08120, (0x1B494, 0x2FBD4, 0x07D9C, 0x09A98))
q("set_up_ports_and_parity", 0x0AB00, (0x3E294, 0x0C54C, 0x0EA90, 0x0B028, 0x3E400, 0x0AD64, 0x2FBD4))
q("start_services", 0x0C630, (0x0D220, 0x42C40, 0x317EC, 0x31928, 0x0AB00, 0x31A00, 0x2C0A0, 0x43394, 0x3E400, 0x42710, 0x10BD0, 0x31A64, 0x336A0, 0x41E90, 0x0CB48, 0x0C838, 0x33770, 0x33AC0, 0x33CC0, 0x0D018, 0x0C874, 0x21E54, 0x106F8, 0x15A60, 0x3BC6C))
q("open_console", 0x0C874, (0x1046C, 0x3E400, 0x0FC34, 0x3CAC0, 0x0CA28, 0x3E3C0, 0x3BB74))
q("set_boot_names", 0x0D018, (0x3E400, 0x2C204, 0x43FD8, 0x44420, 0x4419C, 0x0FC34, 0x0CBC8, 0x1046C, 0x3CE24, 0x43404, 0x3CAC0))
q("autoload", 0x0FB10, (0x3E400, 0x3ED20, 0x3E75C, 0x3E874, 0x3E6FC, 0x3EE0C, 0x3ED90, 0x3FD30, 0x3C144, 0x3E300, 0x3E72C, 0x3E7CC, 0x3BE80, 0x00624))
q("find_memory_descriptor", 0x10C14, (0x3CAC0, 0x10E8C))
q("add_memory_descriptor", 0x10E8C, (0x42CE0,), picks={0x42CE0: (ARENA + 0x600, ARENA + 0x640, ARENA + 0x680, 0)},
  args=lambda r: (r.choice((0, 0x1000, 0x80000, 0x7FFFF000)), r.choice((0, 1, ARENA + 0x700)), ARENA + 0x740),
  init=lambda r: [at(0xFFFFFFFFA87416E0, r.choice((0, ARENA + 0x600, ARENA + 0x600, ARENA + 0x640))), at(ARENA + 0x604, r.choice((0, 1, 0x80, 0x1000))), at(ARENA + 0x610, r.choice((0, ARENA + 0x640))),
                  at(ARENA + 0x644, r.choice((0, 2, 0x100, 0x8000))), at(ARENA + 0x650, r.choice((0, ARENA + 0x680)))])
q("add_graphics_nodes", 0x19A44, (0x1756C, 0x19808, 0x18DDC, 0x2C284, 0x0BEE8, 0x4419C, 0x0AFE4, 0x44100, 0x2C15C),
  picks={0x1756C: (0, 1), 0x2C284: (ARENA + 0x600, ARENA + 0x640, 0), 0x0AFE4: (0, 1)}, args=lambda r: (R0,))
q("add_ethernet_node", 0x19D70, (0x4419C, 0x029A4, 0x2C284, 0x0BEE8, 0x2C15C))
q("finish_host_command", 0x1B570, (0x0CFDC, 0x1DA78, 0x38BF0, 0x1F230, 0x10AB8, 0x1C380, 0x1D460, 0x48B20))
q("add_scsi_adapter_node", 0x1B7D4, (0x48B40, 0x2C284, 0x0BEE8, 0x3DF58, 0x2C168))
q("alloc_scsi_devices", 0x1BEEC, (0x431F0, 0x48B40, 0x1C044, 0x30044, 0x48B20, 0x1D57C))
q("rescan_host", 0x1C1F4, (0x1B204, 0x431F0, 0x3DF58, 0x1B570, 0x10AB8, 0x1B494, 0x38D50))
q("restart_host_command", 0x1C3FC, (0x1DDE4, 0x1CE00, 0x1CE84, 0x1C780, 0x1DF08))
q("spurious_interrupt", 0x1F130, (0x1D828, 0x2FEAC))
q("check_transfer_alignment", 0x1F4A0, (0x30088, 0x48B20, 0x48B40, 0x1D828, 0x2FD98))
q("poll_channels", 0x1FAE4, (0x20024, 0x3164C, 0x0CCF4, 0x31820, 0x20298))
q("add_serial_nodes", 0x20818, (0x1F770, 0x2C284, 0x0BEE8, 0x2C15C))
q("probe_keyboard_controller", 0x20E84, (0x20930, 0x20970, 0x209C4, 0x20A60, 0x20D5C, 0x20E1C, 0x20C40))
q("add_keyboard_nodes", 0x21ABC, (0x2C284, 0x0BEE8, 0x214C8, 0x3E400, 0x2C15C, 0x21C0C, 0x21424))
q("select_keyboard_map", 0x21C0C, (0x3E400, 0x3DD10, 0x44150))
q("run_ten_byte_command", 0x23AF8, (0x242E0, 0x3DD10, 0x1B570, 0x243A4, 0x23DCC))
q("run_command_retry", 0x23C48, (0x242E0, 0x3DD10, 0x1B570, 0x243A4, 0x23DCC))
q("check_status", 0x23DCC, (0x31120, 0x246C0, 0x242E0, 0x3DD10, 0x1B570, 0x243A4, 0x23F50))
q("run_short_command", 0x24444, (0x242E0, 0x3DD10, 0x1B570, 0x243A4, 0x23DCC, 0x245D0))
q("read_block_size", 0x2486C, (0x43250, 0x3DF58, 0x3DD10, 0x23C48, 0x432BC))
q("init_scsi_hosts", 0x2FBD4, (0x0AFE4, 0x3E400, 0x0C500, 0x1BEEC))
q("scsi_dma_done", 0x2FEAC, (0x3BB74, 0x0E14C))
q("split_path_component", 0x34244, (0x44BC4, 0x44A50, 0x34160, 0x441D0, 0x42CE0, 0x3CE24, 0x44100))
q("match_cdrom_vendor", 0x38D98, (0x2C228, 0x1C0A8, 0x44A50, 0x38F7C, 0x39114, 0x2C204, 0x2C1F8),
  picks={0x2C228: (ARENA + 0x440, ARENA + 0x480, 0), 0x1C0A8: (0, ARENA + 0x500, ARENA + 0x540), 0x44A50: (0, 1), 0x38F7C: (0, 1), 0x2C204: (0, ARENA + 0x440), 0x2C1F8: (0,)},
  args=lambda r: (ARENA + 0x400,), init=lambda r: [at(ARENA + 0x404, r.choice((26, 26, 26, 5))), at(ARENA + 0x444, r.choice((14, 14, 16))), at(ARENA + 0x484, r.choice((11, 11, 3)))])
q("console_getc_step", 0x3C960, (0x0BCF8, 0x3CA58, 0x3C2D0))
q("console_putc_step", 0x3CC38, (0x0BCF8, 0x3D044, 0x3C2D0))
q("write_centred_text", 0x3E890, (0x441D0, 0x3C144, 0x3C960))
q("run_menu", 0x420B0, (0x3ED20, 0x3ED90, 0x421E0, 0x42464, 0x12E38), picks={0x42464: (0, ARENA + 0x400, ARENA + 0x440), 0x3ED20: (0, 1), 0x12E38: (0, 1)},
  init=lambda r: [at(ARENA + 0x404, 0x9FC3ED90), at(ARENA + 0x444, 0x9FC3ED90)])
q("select_menu_item", 0x42464, (0x3CAC0, 0x3C120, 0x107B4, 0x3BE80, 0x0C44C))
