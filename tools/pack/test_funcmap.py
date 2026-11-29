"""Run: python3 -m unittest test_funcmap (from this directory)."""
import bisect
import glob
import hashlib
import os
import struct
import tempfile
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

    def test_code_ranges_skip_the_data_between_them_and_end_a_function_at_the_range_end(self):
        # code 0-0x20, data 0x20-0x40 with a word that looks like a call, code 0x40-0x60 with a return at 0x48
        ws = [NOP] * 8 + [jal(0x50)] + [NOP] * 7 + [NOP, NOP, JR_RA, NOP, NOP, NOP, NOP, NOP]
        ranges = [(0, 0x20), (0x40, 0x60)]
        starts, calls = funcmap.scan(seg(ws), 0x60, slots=0x10, ranges=ranges)
        self.assertEqual((starts, calls), ([0, 0x40, 0x50], []))
        self.assertEqual(funcmap.format_list(starts, 0x60, "h", ranges=ranges).splitlines()[1:],
                         ["0x00000 0x20 fn_00000", "0x00040 0x10 fn_00040", "0x00050 0x10 fn_00050"])

    def test_a_second_table_span_gives_its_slot_targets_as_starts(self):
        ws = [NOP] * 8 + [j(0x40), NOP] + [NOP] * 5 + [NOP] * 8 + [NOP, JR_RA, NOP]
        starts, _ = funcmap.scan(seg(ws), len(ws) * 4, slots=[(0x20, 0x30)])
        self.assertIn(0x40, starts)

    def test_a_call_into_the_gap_is_not_a_start(self):
        ws = [jal(0x30), NOP] + [NOP] * 14 + [NOP] * 8
        starts, calls = funcmap.scan(seg(ws), 0x60, slots=0x10, ranges=[(0, 0x20), (0x40, 0x60)])
        self.assertNotIn(0x30, starts)
        self.assertEqual(calls, [])


class Text(unittest.TestCase):
    TEXT = [0x0D0A4E6F, 0x20757361, 0x626C6520, 0x6D656D6F, 0x72790000]       # "\r\nNo usable memory"

    def test_a_string_pool_is_a_data_entry_and_the_function_after_it_starts_where_the_text_ends(self):
        ws = [JR_RA, NOP] + self.TEXT + [NOP, NOP, 0x3C020040, JR_RA, NOP]
        # the pool is its own entry and the code after it starts at the first word that is not zero
        blocks = funcmap.text_blocks(seg(ws), len(ws) * 4)
        self.assertEqual(blocks, [(8, 0x24)])

    def test_a_call_looking_word_inside_the_text_is_not_a_start(self):
        ws = [JR_RA, NOP] + self.TEXT + [NOP, NOP, 0x3C020040, JR_RA, NOP]
        ws[3] = jal(0x14)              # a word of the pool that reads as a call into the pool itself: the pool starts after it
        starts, data, _ = funcmap.plan(seg(ws), len(ws) * 4, slots=0x4, text=True)
        self.assertEqual((starts, data), ([0, 0x10, 0x24], {0x10}))

    def test_code_with_a_few_printable_bytes_is_not_text(self):
        ws = [0x3C020040, 0x24420020, 0x03E00008, NOP] * 3
        self.assertEqual(funcmap.text_blocks(seg(ws), len(ws) * 4), [])

    def test_the_list_names_a_text_run_data(self):
        text = funcmap.format_list([0, 8, 0x2C], 0x40, "h", data={8})
        self.assertEqual(text.splitlines()[1:], ["0x00000 0x8 fn_00000", "0x00008 0x24 data_00008", "0x0002c 0x14 fn_0002c"])


def ptr(target, base=0x1FC00000):
    return [0xC0000000, base + target]


class Spans(unittest.TestCase):
    def test_a_data_span_is_one_entry_with_no_start_inside_and_its_call_looking_word_is_no_call(self):
        ws = [NOP] * 8 + [JR_RA, NOP, jal(0x30), NOP] + [NOP] * 6 + [JR_RA, NOP]   # a call-looking word at 0x28
        starts, data, calls = funcmap.plan(seg(ws), len(ws) * 4, slots=0x20, hand=[0x2C], spans=[(0x28, 0x38)])
        self.assertEqual((starts, data, calls), ([0, 0x28, 0x38], {0x28}, []))

    def test_the_hand_list_gives_data_lines_apart_from_starts(self):
        with tempfile.NamedTemporaryFile("w", suffix=".txt") as f:
            f.write("0x10\n-0x20  # drop\ndata 0x30 0x40\n")
            f.flush()
            self.assertEqual(funcmap.read_hand(f.name), ([0x10], [0x20]))
            self.assertEqual(funcmap.read_hand_data(f.name), [(0x30, 0x40)])


class Tables(unittest.TestCase):
    STARTS = [0, 0x40]

    def image(self, entries):
        ws = [NOP] * 16                                                     # 0x00 function
        ws += [NOP] * 10 + [JR_RA, NOP] + [NOP] * 8                         # 0x40 function, a return at 0x68
        ws += [0x67BDFFF0, NOP, JR_RA, NOP]                                 # 0x90 opens with a frame
        for t in entries:
            ws += ptr(t)
        return seg(ws), len(ws) * 4

    def starts(self, entries, spans=()):
        data, end = self.image(entries)
        return sorted(funcmap.table_starts(data, end, self.STARTS, spans))

    def test_a_pointer_table_proves_a_target_that_follows_a_return(self):
        self.assertEqual(self.starts([0x0, 0x70]), [0x70])

    def test_a_frame_allocation_proves_a_target_that_follows_no_return(self):
        self.assertEqual(self.starts([0x60, 0x90]), [0x90])

    def test_labels_that_share_a_function_are_a_switch_and_not_starts(self):
        self.assertEqual(self.starts([0x70, 0x70]), [])

    def test_a_target_in_a_data_span_is_skipped(self):
        self.assertEqual(self.starts([0x0, 0x70], spans=[(0x70, 0x80)]), [])

    def test_a_target_inside_a_rebuilt_function_is_skipped(self):
        data, end = self.image([0x0, 0x70])
        self.assertEqual(sorted(funcmap.table_starts(data, end, self.STARTS, rebuilt={0x40})), [])
        self.assertEqual(sorted(funcmap.table_starts(data, end, self.STARTS, rebuilt={0x0})), [0x70])

    def test_rebuilt_starts_reads_the_export_and_section_names(self):
        with tempfile.TemporaryDirectory() as d:
            with open(os.path.join(d, "pk_x.rs"), "w") as f:
                f.write('#[export_name = "rb_fn_6b600"]\n#[link_section = ".text.fn_1ec20"]\n')
            self.assertEqual(funcmap.rebuilt_starts(d), {0x6B600, 0x1EC20})


def lines(path):
    with open(path) as f:
        return f.read().splitlines()


ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "ip35", "prom")


@unittest.skipUnless(os.path.exists(os.path.join(ROOT, "functions.txt")), "no ip35/prom in this checkout")
class Ip35Map(unittest.TestCase):
    """The checked-in list for the 6.210 segment: the facts the rebuild depends on."""

    @classmethod
    def setUpClass(cls):
        cls.rows = [(int(l.split()[0], 16), int(l.split()[1], 16), l.split()[2])
                    for l in lines(os.path.join(ROOT, "functions.txt")) if l[0] != "#"]
        cls.starts = {a for a, _, _ in cls.rows}

    def test_every_rebuilt_function_is_still_a_start(self):
        rebuilt = funcmap.rebuilt_starts(os.path.join(ROOT, "src"))
        self.assertTrue(rebuilt)
        self.assertEqual(sorted(rebuilt - self.starts), [])

    @unittest.skipUnless(os.path.exists(os.environ.get("IP35PROM_PAYLOAD", "")), "no IP35PROM_PAYLOAD segment")
    def test_no_start_lands_inside_a_rebuilt_function(self):
        """A rebuilt function keeps the size the scan and the hand starts before the table section give it."""
        with open(os.environ["IP35PROM_PAYLOAD"], "rb") as f:
            data = f.read()
        self.assertEqual(hashlib.sha256(data).hexdigest()[:8], "55492438")
        hand = os.path.join(ROOT, "hand.txt")
        with open(hand) as f:
            head = f.read().split("# Starts the code pointer tables prove")[0]
        with tempfile.NamedTemporaryFile("w", suffix=".txt") as t:
            t.write(head)
            t.flush()
            add, drop = funcmap.read_hand(t.name)
            base, _, _ = funcmap.plan(data, 0x8BBB0, [(0, 0x100)], add, drop, spans=funcmap.read_hand_data(t.name))
        rebuilt = funcmap.rebuilt_starts(os.path.join(ROOT, "src"))
        inside = []
        for r in sorted(rebuilt & set(base)):
            end = base[bisect.bisect_right(base, r)] if r < base[-1] else 0x8BBB0
            inside += ["%#x in %#x" % (s, r) for s in sorted(self.starts) if r < s < end]
        self.assertEqual(inside, [])

    def test_no_executed_block_spans_two_entries(self):
        starts = sorted(self.starts)
        for f in glob.glob(os.path.join(ROOT, "executed.d", "*.txt")):
            for l in lines(f):
                if l[0] == "#" or not l.strip():
                    continue
                a, n = (int(x, 16) for x in l.split()[:2])
                self.assertFalse(any(a < s < a + n for s in starts), "%s splits the block at %#x" % (f, a))

    def test_only_a_data_entry_is_over_16k(self):
        self.assertEqual([n for _, size, n in self.rows if size > 0x4000 and not n.startswith("data_")], [])


if __name__ == "__main__":
    unittest.main()
