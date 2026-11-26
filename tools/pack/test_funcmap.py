"""Run: python3 -m unittest test_funcmap (from this directory)."""
import struct
import unittest

import funcmap

NOP, JR_RA = 0, 0x03E00008


def jal(target, base=0x1FC00000):
    return 3 << 26 | ((base + target) >> 2) & 0x3FFFFFF


def j(target, base=0x1FC00000):
    return 2 << 26 | ((base + target) >> 2) & 0x3FFFFFF


def seg(ws):
    return struct.pack(">%dI" % len(ws), *ws)


class Starts(unittest.TestCase):
    def test_a_call_target_a_slot_target_and_the_word_after_a_return_are_starts(self):
        ws = [j(0x20)] + [NOP] * 7 + [jal(0x38), NOP, JR_RA, NOP] + [NOP] * 4 + [JR_RA, NOP, NOP]
        # 0x20 is the slot target and holds the call to 0x38; the return at 0x28 ends it, so 0x30 starts the next
        starts, calls = funcmap.scan(seg(ws), len(ws) * 4, slots=0x20)
        self.assertEqual(starts, [0, 0x20, 0x30, 0x38, 0x48])
        self.assertEqual(calls, [(0x20, 0x38)])

    def test_a_branch_past_a_return_keeps_the_function_going(self):
        beq_far = 4 << 26 | 5      # beq zero, zero, +5 words from the delay slot's next word
        ws = [NOP] * 8 + [beq_far, NOP, JR_RA, NOP, NOP, NOP, NOP, NOP, JR_RA, NOP, NOP, NOP]
        starts, _ = funcmap.scan(seg(ws), len(ws) * 4, slots=0x20)
        self.assertNotIn(0x30, starts, "the word after the first return is inside the branch's reach")
        self.assertIn(0x48, starts)

    def test_an_eret_ends_a_function_with_no_delay_slot(self):
        ws = [NOP] * 8 + [funcmap.ERET, NOP, NOP, NOP]
        starts, _ = funcmap.scan(seg(ws), len(ws) * 4, slots=0x20)
        self.assertIn(0x24, starts)

    def test_a_call_outside_the_code_is_not_a_start(self):
        ws = [NOP] * 8 + [jal(0x9000000), NOP]
        starts, calls = funcmap.scan(seg(ws), len(ws) * 4, slots=0x20)
        self.assertEqual(calls, [])
        self.assertEqual(starts, [0])

    def test_a_dropped_start_is_removed_and_a_hand_start_added(self):
        ws = [NOP] * 8 + [jal(0x30), NOP] + [NOP] * 10
        starts, _ = funcmap.scan(seg(ws), len(ws) * 4, slots=0x20, hand=[0x10], drop=[0x30])
        self.assertEqual(starts, [0, 0x10])

    def test_the_list_gives_each_function_its_size_up_to_the_next_start(self):
        text = funcmap.format_list([0, 0x400, 0x1228], 0x2000, "h")
        self.assertEqual(text.splitlines()[1:], ["0x00000 0x400 fn_00000", "0x00400 0xe28 fn_00400", "0x01228 0xdd8 fn_01228"])


if __name__ == "__main__":
    unittest.main()
