#!/usr/bin/env python3
"""Runs the Indy PROM hook from prom-patch.txt under Unicorn and checks its contract.

usage: python3 -I test_hook.py PROM-PATCH.TXT...

Each patch file is for one PROM image, named by the blake3 it is pinned to: the Indy's IP24 5.3 Rev B10 or the
Indigo2's IP22 5.3 Rev E. The two hooks differ only in the address of the PROM's flip routine.

The hook replaces the stock PROM's call to its byte-order flip. These tests place only the
patch's own words in an otherwise empty PROM window, so no PROM bytes are involved.

The hook runs little-endian, and Indy memory is doubleword-invariant: the bytes a big-endian
store puts at address a are what a little-endian byte load reads at a ^ 7 (a word load at a ^ 4).
Unicorn's little-endian memory is flat, so the tests lay the stub's big-endian stores out in a
buffer and give Unicorn that buffer with every doubleword reversed. PROM words are values, not
bytes (the PROM reads the same in either order), so they are packed as the CPU reads them.
"""
import re
import struct
import sys
import unittest
from pathlib import Path

from unicorn import (UC_ARCH_MIPS, UC_HOOK_MEM_WRITE, UC_MODE_LITTLE_ENDIAN, UC_MODE_MIPS32, Uc, UcError)
import unicorn.mips_const as mc

PATCH = None
COMMON = (Path(__file__).resolve().parents[2] / "crates" / "chainload" / "src" / "ip22.rs").read_text()
BLAKE3_IP24_5_3_B10 = "08712626f4b43cc3b42c439f73f48c2ecc45888643f0f1879b2f0809989bb7c5"
BLAKE3_IP22_5_3_E = "cb37a7122629b367e418eda87660a627a2e7d79a7cf28401bd1162b90328d57a"


def const(name):
    return int(re.search(rf"pub const {name}: u32 = ([0-9a-fx_]+);", COMMON).group(1).replace("_", ""), 0)


HANDOFF_PHYS, MAGIC = const("HANDOFF_PHYS"), const("HANDOFF_MAGIC")
ENTRY, STACK, STATUS = const("LAYER_ENTRY"), const("LAYER_STACK"), const("LAYER_STATUS")
CONTINUE = const("PROM_CONTINUE")
FLIPS = {BLAKE3_IP24_5_3_B10: const("PROM_FLIP_IP24"), BLAKE3_IP22_5_3_E: const("PROM_FLIP_IP22")}
CALL_SITE, HOOK = 0x3F4, 0xBFC7FA00
PROM_BASE = 0xBFC00000


def words():
    out = {}
    text = PATCH.read_text().splitlines()
    for line in text:
        if line.startswith("prom-blake3 "):
            out["blake3"] = line.split()[1]
        elif line and not line.startswith("#"):
            off, word = line.split()
            out[int(off, 16)] = int(word, 16)
    return out


class PatchFile(unittest.TestCase):
    def test_it_is_pinned_to_one_of_the_two_proms(self):
        self.assertIn(words()["blake3"], FLIPS)

    def test_it_changes_one_reset_path_word_and_fills_the_free_area_from_its_start(self):
        w = words()
        w.pop("blake3")
        self.assertEqual(w[CALL_SITE], 0x08000000 | ((HOOK >> 2) & 0x3FFFFFF), "j hook")
        rest = sorted(k for k in w if k != CALL_SITE)
        self.assertEqual(rest, [HOOK - PROM_BASE + 4 * i for i in range(len(rest))])
        self.assertLessEqual(4 * len(rest), 1536, "the image's free area")


def le_view(be):
    """Memory as a little-endian CPU reads it, from the bytes a big-endian CPU stored."""
    return b"".join(bytes(reversed(be[i:i + 8])) for i in range(0, len(be), 8))


def stub_block(block, slotted=True):
    """The hand-off block as the stub stores it: word i in the slot a little-endian load of word i reads."""
    be = bytearray(64)
    for i, w in enumerate(block):
        slot = i ^ 1 if slotted else i
        be[4 * slot:4 * slot + 4] = struct.pack(">I", w)
    return bytes(be)


class Hook(unittest.TestCase):
    def machine(self, marker, block=None, slotted=True):
        mu = Uc(UC_ARCH_MIPS, UC_MODE_MIPS32 | UC_MODE_LITTLE_ENDIAN)
        mu.mem_map(0, 0x100000)                 # low RAM, with the hand-off block
        mu.mem_map(0x1FA00000, 0x100000)        # the MC
        mu.mem_map(0x1FC00000, 0x80000)         # the PROM window
        for off, word in words().items():
            if off != "blake3":
                mu.mem_write(0x1FC00000 + off, struct.pack("<I", word))
        mu.mem_write(0x1FC00000 + (FLIPS[words()["blake3"]] - PROM_BASE), struct.pack("<II", 0x03E00008, 0))   # jr ra; nop
        mu.mem_write(0x1FC00000 + (CONTINUE - PROM_BASE), struct.pack("<I", 0x0000000D))  # break: the stock path
        block = block or [MAGIC, ENTRY, 0x11, 0x22, 0x33, STACK, STATUS, 0x44, 7]
        if marker:
            mu.mem_write(HANDOFF_PHYS, le_view(stub_block(block, slotted)))
        stores = []
        mu.hook_add(UC_HOOK_MEM_WRITE, lambda uc, t, a, s, v, ud: stores.append((a, v & 0xFFFFFFFF)), None, 0x1FA00000, 0x1FAFFFFF)
        return mu, stores

    def run_hook(self, mu, until):
        mu.reg_write(mc.UC_MIPS_REG_PC, CALL_SITE + PROM_BASE)
        mu.reg_write(mc.UC_MIPS_REG_RA, 0x1234)
        try:
            mu.emu_start(CALL_SITE + PROM_BASE, until, count=200)
        except UcError as e:
            self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFF, CONTINUE, e)  # the break

    def test_with_the_marker_it_enters_the_layer_and_touches_no_device(self):
        mu, stores = self.machine(True)
        self.run_hook(mu, ENTRY)
        self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFF, ENTRY)
        self.assertEqual(stores, [], "no MC register is written")
        r = lambda n: mu.reg_read(n) & 0xFFFFFFFF
        self.assertEqual([r(mc.UC_MIPS_REG_A0), r(mc.UC_MIPS_REG_A1), r(mc.UC_MIPS_REG_A2)], [0x11, 0x22, 0x33])
        self.assertEqual((r(mc.UC_MIPS_REG_SP), r(mc.UC_MIPS_REG_RA)), (STACK, 0x44))

    def test_without_the_marker_it_does_what_the_prom_did(self):
        mu, stores = self.machine(False)
        self.run_hook(mu, CONTINUE)
        self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFF, CONTINUE, "the stock path after the flip routine")
        self.assertEqual(stores, [], "the stock path sees the machine as the PROM left it")

    def test_a_block_stored_word_for_word_is_not_a_hand_off(self):
        # what the stub wrote while memory was taken to be word-invariant: the hook reads the slot's neighbour
        mu, _ = self.machine(True, slotted=False)
        self.run_hook(mu, CONTINUE)
        self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFF, CONTINUE)

    def test_a_block_with_another_magic_is_not_a_hand_off(self):
        mu, _ = self.machine(True, [MAGIC ^ 1, ENTRY, 0, 0, 0, STACK, STATUS, 0, 0])
        self.run_hook(mu, CONTINUE)
        self.assertEqual(mu.reg_read(mc.UC_MIPS_REG_PC) & 0xFFFFFFFF, CONTINUE)


if __name__ == "__main__":
    patches = [Path(a) for a in sys.argv[1:]]
    del sys.argv[1:]
    ok = True
    for PATCH in patches:
        print(f"== {PATCH}")
        ok &= unittest.main(exit=False).result.wasSuccessful()
    sys.exit(not ok)
