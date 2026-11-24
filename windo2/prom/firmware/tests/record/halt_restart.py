"""Record what SGI's halt, power-off, restart and reboot handlers do, under Unicorn, and write
halt_restart_stock.txt for the Rust host test.

    python3 halt_restart.py SEGMENT > halt_restart_stock.txt

SEGMENT is the 4.18 firmware segment as promkit unpacks it (393212 bytes; load 0x81000000). Each
routine the handlers call is patched to `jr ra` and logged when it is entered, with the stand-in
answers the scenario gives. The Rust host test (src/halt_restart_tests.rs) logs the same lines for
the same scenarios, so the two outputs compare line by line. Needs unicorn; sgi-retools' and shoji's
toolchain images have it.
"""
import struct
import sys

from unicorn import UC_ARCH_MIPS, UC_HOOK_CODE, UC_MODE_BIG_ENDIAN, UC_MODE_MIPS64, Uc
import unicorn.mips_const as mc

RAM = 0x02000000
SENT = 0x80700000
STACK = 0x80800000
FIRST_STAGE = 0xBFC00000
JR_RA = struct.pack(">II", 0x03E00008, 0)
VERBOSE = 0x810720D4
POWER_OFF_TEXT, POWER_OFF_DIALOG, RESTART_DIALOG, UNABLE_TO_BOOT = 0x81049284, 0x810492C8, 0x8104930C, 0x8104934C
BUTTONS_RESTART = 0x81054268
ASSERT_EXPR, ASSERT_FILE = 0x81049378, 0x81049384
# Strings are named by content: the power-off text and the power-off dialog are one string in the image.
LABELS = {POWER_OFF_TEXT: "power_off_text", POWER_OFF_DIALOG: "power_off_text", RESTART_DIALOG: "restart_text",
          UNABLE_TO_BOOT: "unable_to_boot", ASSERT_EXPR: "assert_expr", ASSERT_FILE: "assert_file"}
ENTER_INTERACTIVE = 0x81000578

# Routines the handlers call: address, name, and the stand-in for their return value.
CALLEES = {
    0x81046494: "console_is_display", 0x810463B0: "graphical_menu_enabled", 0x81046414: "set_console_menu_mode",
    0x810442DC: "printf_console", 0x81043720: "getchar_console", 0x810439D4: "putchar_console",
    0x8103BAC8: "dialog", 0x81039AC0: "autoboot_check", 0x81043560: "console_mode_switch",
    0x810457DC: "terminal_attribute_on", 0x8104577C: "terminal_hide_cursor", 0x810457AC: "terminal_show_cursor",
    0x8104584C: "printf_with_newline_handling", 0x81045A20: "start_system", 0x81003F5C: "assert_fail",
    ENTER_INTERACTIVE: "enter_interactive", 0x81002E24: "cpu_harreset", 0x81002F60: "power_off",
    0x810000E0: "maintenance_menu_loop",
}
STOPS = {"assert_fail", "maintenance_menu_loop"}


def se(a):
    """The 64-bit form of a 32-bit kseg address, as Unicorn fetches it."""
    a &= 0xFFFFFFFF
    return a | 0xFFFFFFFF00000000 if a & 0x80000000 else a


def load_segment(path):
    """The three load-map chunks sit 0, 8 and 0x10 bytes into the segment file."""
    seg = open(path, "rb").read()
    flat = bytearray(0x60000)
    for lo, hi, shift in ((0x81000000, 0x81048E70, 0), (0x81048E70, 0x81054100, 8), (0x81054100, 0x8105FFE0, 0x10)):
        flat[lo - 0x81000000:hi - 0x81000000] = seg[lo - 0x81000000 + shift:hi - 0x81000000 + shift]
    return bytes(flat)


SCENARIOS = [
    # name, entry, a0, display, graphical, start_system result, VERBOSE
    ("power_off_message_text", "reason_power_off_message", 0, 0, 0, 0, 0),
    ("power_off_message_display", "reason_power_off_message", 0, 1, 0, 0, 0),
    ("power_off_message_graphical", "reason_power_off_message", 0, 1, 1, 0, 0),
    ("power_off", "reason_power_off", 0x81050000, 0, 0, 0, 0),
    ("restart_message_text", "reason_restart_message", 0, 0, 0, 0, 0),
    ("restart_message_graphical", "reason_restart_message", 0, 1, 1, 0, 0),
    ("unable_to_boot_text_failed", "reason_unable_to_boot", 0, 0, 0, 1, 0),
    ("unable_to_boot_text_started", "reason_unable_to_boot", 0, 0, 0, 0, 0),
    ("unable_to_boot_graphical_failed", "reason_unable_to_boot", 0, 1, 1, 1, 0),
    ("unable_to_boot_verbose_failed", "reason_unable_to_boot", 0, 1, 1, 1, 1),
    ("restart_first_stage", "reason_restart_first_stage", 0, 0, 0, 0, 0),
    # the start-reason dispatch: the audio set-up runs for real here, and a0 leaves it as the reason
    ("dispatch_power_off_message", "dispatch", 3, 0, 0, 0, 0),
    ("dispatch_power_off", "dispatch", 4, 0, 0, 0, 0),
    ("dispatch_restart_message", "dispatch", 5, 0, 0, 0, 0),
    ("dispatch_unable_to_boot", "dispatch", 6, 0, 0, 0, 0),
]
ENTRY = {"reason_power_off_message": 0x81000654, "reason_power_off": 0x810006D4,
         "reason_restart_message": 0x810006F4, "reason_unable_to_boot": 0x81000768,
         "reason_restart_first_stage": 0x81000820, "dispatch": 0x81000848}


class Run:
    def __init__(self, flat, answers):
        self.mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS64 | UC_MODE_BIG_ENDIAN)
        self.mu.mem_map(0, RAM)
        self.mu.mem_map(0x1FC00000, 0x80000)
        self.mu.mem_map(0x14000000, 0x1000)     # CRIME
        self.mu.mem_map(0x1F000000, 0x400000)   # MACE and the ISA bus read as zero: no codec, no devices
        self.mu.mem_write(0x01000000, flat)
        self.mu.mem_write(0x01000000 + 0x60000, bytes(0x40000))
        self.answers = answers
        self.log = []
        self.stopped = False
        self.mu.mem_write(VERBOSE & 0x1FFFFFFF, struct.pack(">I", answers["verbose"]))
        for addr, name in CALLEES.items():
            self.mu.mem_write(addr & 0x1FFFFFFF, JR_RA)
            self.mu.hook_add(UC_HOOK_CODE, self.stub(name), begin=se(addr), end=se(addr))
        self.mu.hook_add(UC_HOOK_CODE, self.stub("first_stage"), begin=se(FIRST_STAGE), end=se(FIRST_STAGE))

    def reg(self, n):
        return self.mu.reg_read(getattr(mc, "UC_MIPS_REG_%d" % n)) & 0xFFFFFFFF

    def text(self, addr):
        if addr in LABELS:
            return LABELS[addr]
        raise SystemExit("unlabelled string %#x" % addr)



    def buttons(self, addr):
        if addr == 0:
            return "none"
        if addr == BUTTONS_RESTART:
            return "[1,-1]"
        raise SystemExit("unknown button list %#x" % addr)

    def stub(self, name):
        def hook(uc, addr, size, ud):
            a = [self.reg(n) for n in (4, 5, 6, 7)]
            if name == "console_is_display":
                self.log.append(name)
                uc.reg_write(mc.UC_MIPS_REG_2, self.answers["display"])
            elif name == "graphical_menu_enabled":
                self.log.append(name)
                uc.reg_write(mc.UC_MIPS_REG_2, self.answers["graphical"])
            elif name == "set_console_menu_mode":
                self.log.append("set_console_menu_mode %d %d" % (a[0], a[1]))
            elif name == "printf_console":
                self.log.append("printf_console %s" % self.text(a[0]))
            elif name == "printf_with_newline_handling":
                self.log.append("printf_with_newline %s" % self.text(a[0]))
            elif name == "getchar_console":
                self.log.append(name)
                uc.reg_write(mc.UC_MIPS_REG_2, ord("k"))
            elif name == "putchar_console":
                self.log.append("putchar_console %d" % a[0])
            elif name == "dialog":
                self.log.append("dialog %s %s %d %d" % (self.text(a[0]), self.buttons(a[1]), a[2], a[3]))
            elif name == "start_system":
                self.log.append("start_system %d %d %d" % (a[0], a[1], a[2]))
                uc.reg_write(mc.UC_MIPS_REG_2, self.answers["start"])
            elif name == "console_mode_switch":
                self.log.append("console_mode_switch %d %d" % (a[1], a[2]))
            elif name == "assert_fail":
                self.log.append("assert_fail %s %s %d" % (self.text(a[0]), self.text(a[1]), a[2]))
            elif name == "power_off":
                self.log.append("power_off %08x" % a[0])
            elif name == "first_stage":
                self.log.append("first_stage %d %d" % (a[0], a[1]))
            else:
                self.log.append(name)
            if name in STOPS or name == "first_stage":
                self.stopped = True
                uc.emu_stop()
        return hook

    def call(self, entry, a0):
        self.mu.reg_write(mc.UC_MIPS_REG_4, a0)
        self.mu.reg_write(mc.UC_MIPS_REG_29, se(STACK))
        self.mu.reg_write(mc.UC_MIPS_REG_31, se(SENT))
        self.mu.emu_start(se(entry), se(SENT), count=100000)


def scenario(flat, name, entry, a0, display, graphical, start, verbose):
    run = Run(flat, dict(display=display, graphical=graphical, start=start, verbose=verbose))
    if name == "restart_first_stage":
        run.mu.mem_write(FIRST_STAGE & 0x1FFFFFFF, bytes(0x80000))
    run.call(ENTRY[entry], a0)
    return run.log


def main():
    flat = load_segment(sys.argv[1])
    for label, addr in sorted({label: addr for addr, label in LABELS.items()}.items()):
        text = flat[addr - 0x81000000:].split(b"\0", 1)[0]
        print("string %s %s" % (label, text.hex()))
    for name, entry, a0, display, graphical, start, verbose in SCENARIOS:
        print("== %s" % name)
        for line in scenario(flat, name, entry, a0, display, graphical, start, verbose):
            print(line)


if __name__ == "__main__":
    main()
