"""Record SGI's keyboard routines under Unicorn: the layout lookup (0x8101ffb8) and the scancode
decoder (0x8101f438). Writes tests/keyboard_stock.txt, which the keyboard_ps2 unit tests replay.

    tools/re-run --workspace DIR python3 rec/keyboard_stock.py > keyboard_stock.txt

DIR/rec holds uc.py, fw418.flat (the 4.18 firmware segment at its run-time addresses) and this script.
The LED-setting routine and getenv are replaced by stubs in the emulated memory: the first stores
its argument at LED_SLOT, the second returns the name this script has put at NAME.
"""
import struct
import sys

sys.path.insert(0, "/work/rec")
import unicorn.mips_const as mc
from uc import load_flat

LOOKUP = 0x8101FFB8
DECODE = 0x8101F438
SET_LEDS = 0x8101F93C
GETENV = 0x81040850
KEYMAP = 0x810621E8
MODS = 0x810621D4
LEDS = 0x810621D8
PREV = 0x81062304
NAME = 0x80600000
OUT = 0x80601000
LED_SLOT = 0x80710000
SLOTS = 149

LAYOUTS = [None, "XX", "US", "DE", "FR", "IT", "DK", "ES", "de_CH", "SE", "FI", "GB", "BE", "NO", "PT", "JP",
           "fr_CH", "D", "d", "F", "f"]
DECODE_LAYOUTS = [None, "DE", "fr_CH"]
MOD_STATES = [0x0, 0x20, 0x2, 0x22, 0x80, 0x8, 0x1, 0x21]
SEQUENCES = {
    "shift-and-release": [0x12, 0x1C, 0xF0, 0x1C, 0xF0, 0x12, 0x1C],
    "caps-lock": [0x14, 0xF0, 0x14, 0x1C, 0x12, 0x1C, 0xF0, 0x12, 0x14, 0xF0, 0x14, 0x1C],
    "num-lock-keypad": [0x76, 0xF0, 0x76, 0x70, 0x69, 0x12, 0x70, 0x76, 0x70],
    "control-alt": [0x11, 0x1C, 0xF0, 0x11, 0x19, 0x1C, 0x39, 0x1C, 0xF0, 0x39, 0xF0, 0x19, 0x1C],
    "function-and-cursor-keys": [0x07, 0x08, 0x5F, 0x63, 0x61, 0x6A, 0x6D, 0x6E, 0x2F],
    "no-key-and-out-of-range": [0x00, 0x8D, 0x8E, 0xFF, 0x7F, 0x1C],
}


def word(fw, a):
    return struct.unpack(">I", bytes(fw.mu.mem_read(a & 0x1FFFFFFF, 4)))[0]


def fresh(name):
    fw = load_flat("/work/rec/fw418.flat")
    fw.w32(SET_LEDS, 0x3C018071)       # lui at,0x8071
    fw.w32(SET_LEDS + 4, 0xAC240000)   # sw a0,0(at)
    fw.w32(SET_LEDS + 8, 0x03E00008)   # jr ra
    fw.w32(SET_LEDS + 12, 0)
    if name is None:
        fw.w32(GETENV, 0x03E00008)
        fw.w32(GETENV + 4, 0x00001025)  # or v0,zero,zero
    else:
        fw.w32(GETENV, 0x3C028060)      # lui v0,0x8060
        fw.w32(GETENV + 4, 0x03E00008)
        fw.w32(GETENV + 8, 0)
        fw.wb(NAME, name.encode() + b"\0")
    fw.call(LOOKUP)
    return fw


def keymap(fw):
    return struct.unpack(">%dh" % SLOTS, bytes(fw.mu.mem_read(KEYMAP & 0x1FFFFFFF, SLOTS * 2)))


def decode(fw, code):
    fw.w32(LED_SLOT, 0xFFFFFFFF)
    fw.call(DECODE, (code, OUT))
    n = fw.mu.reg_read(mc.UC_MIPS_REG_2) & 0xFFFFFFFF
    text = bytes(fw.mu.mem_read(OUT & 0x1FFFFFFF, n))
    led = word(fw, LED_SLOT)
    return n, text, word(fw, MODS), word(fw, LEDS), word(fw, PREV), (None if led == 0xFFFFFFFF else led)


def main():
    for name in LAYOUTS:
        print("layout %s: %s" % (name or "-", " ".join(str(v) for v in keymap(fresh(name)))))
    for name in DECODE_LAYOUTS:
        for mods in MOD_STATES:
            fw = fresh(name)
            cells = []
            for code in range(0x90):
                fw.w32(MODS, mods)
                fw.w32(LEDS, 0)
                fw.w32(PREV, 0)
                n, text, *_ = decode(fw, code)
                if n:
                    cells.append("%x=%s" % (code, text.hex()))
            print("keys %s %x: %s" % (name or "-", mods, " ".join(cells)))
    for name in DECODE_LAYOUTS:
        for title, codes in SEQUENCES.items():
            fw = fresh(name)
            for var in (MODS, LEDS, PREV):
                fw.w32(var, 0)
            steps = []
            for code in codes:
                n, text, mods, leds, prev, led = decode(fw, code)
                steps.append("%x:%s:%x:%x:%x:%s" % (code, text.hex() or "-", mods, leds, prev, "-" if led is None else "%x" % led))
            print("seq %s %s: %s" % (name or "-", title.replace(" ", "-"), " ".join(steps)))


main()
