"""waitsites.py on a synthetic trace, and its MARKS against the real address map.

    python3 ip32/prom/tools/test_waitsites.py"""
import json
import pathlib
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import waitsites as W

MAPDIR = HERE.parent / "firmware" / "address-map.d"
AMAP = W.load_map(str(MAPDIR))


def entry(name):
    return next(s for s, _, n in AMAP if name in [x.lstrip("~") for x in n.split(",")])


def j(**kw):
    return json.dumps(kw, separators=(",", ":"))


def tb(ic, name):
    return j(n=0, ic=ic, k="tb", va="0xffffffff%08x" % entry(name), len=8)


def io(ic, pc, pa, d="r", v="0x0", **kw):
    return j(n=0, ic=ic, k="io", pc="0xffffffff%08x" % pc, pa=pa, w=8, d=d, v=v, **kw)


class Marks(unittest.TestCase):
    def test_every_mark_resolves(self):
        known = {x.lstrip("~") for _, _, n in AMAP for x in n.split(",")}
        for stretch, name in W.MARKS:
            self.assertTrue(name is None or name in known, "%s: %s not in the address map" % (stretch, name))


class Survey(unittest.TestCase):
    def trace(self):
        d = W.DELAY[0][0]
        return [
            '{"schema":"prom-trace-draft/1"}',
            tb(0, "gbe_display::target::display_init"),
            # one delay wait: zero the timer, then a folded read run ending at 132 ticks (2 us) after 40 instructions
            io(110, d + 8, "0x14000020", d="w"),
            io(111, d + 12, "0x14000020", v="0x1", rep=5, last="0x84", ic2=151),
            tb(1000, "autoboot_check::autoboot_check"),
            # three passes of 400 instructions, read by the PS/2 status helper
            io(1010, 0x81004D70, W.POLL_PA),
            io(1410, 0x81004D70, W.POLL_PA),
            io(1810, 0x81004D70, W.POLL_PA),
            tb(3000, "text_prompts_target::wait_for_key"),
            # a folded run of 11 reads over 3000 instructions: passes of 300
            io(3010, 0x81004D70, W.POLL_PA, v="0xb", rep=11, last="0xb", ic2=6010),
            tb(7000, "boot_start_system::boot_start_system_fn_047570"),
            j(k="end", n=9, ic=8000, stop="ic"),
        ]

    def test_stretches_in_order(self):
        rows, end = W.survey(self.trace(), AMAP)
        self.assertEqual(end, 8000)
        self.assertEqual([r["stretch"] for r in rows],
                         ["reset to display bring-up", "GBE bring-up (EDID, panel, timing)",
                          "autoboot check, then the menu", "Esc wait", "boot attempt"])

    def test_delay_loop(self):
        gbe = W.survey(self.trace(), AMAP)[0][1]
        self.assertEqual((gbe["waits"], gbe["delay_instr"]), (1, 40))
        self.assertAlmostEqual(gbe["timer_ms"], 132 / W.TICKS_PER_US / 1000)
        self.assertEqual(gbe["polls"], 0)

    def test_poll_pass_and_site(self):
        rows = {r["stretch"]: r for r in W.survey(self.trace(), AMAP)[0]}
        auto = rows["autoboot check, then the menu"]
        self.assertEqual((auto["polls"], auto["pass_len"], auto["delay_instr"]), (3, 400, 0))
        self.assertEqual(auto["poll_pc"][0], 0x81004D70)
        self.assertEqual(auto["waiter"][0], entry("autoboot_check::autoboot_check"))
        self.assertEqual(rows["Esc wait"]["pass_len"], 300)

    def test_table_is_small(self):
        text = W.table(*W.survey(self.trace(), AMAP))
        self.assertIn("Esc wait", text)
        self.assertLess(len(text.splitlines()), 20)


if __name__ == "__main__":
    unittest.main()
