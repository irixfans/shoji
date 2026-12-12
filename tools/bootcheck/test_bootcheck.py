import fnmatch
import hashlib
import math
import shutil
import importlib.machinery
import importlib.util
import ast
import os
import os
import pathlib
import re
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import tomllib
import unittest
import zlib

HERE = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("bootcheck", str(HERE / "bootcheck"))
spec = importlib.util.spec_from_loader("bootcheck", loader)
bc = importlib.util.module_from_spec(spec)
loader.exec_module(bc)
ic_loader = importlib.machinery.SourceFileLoader("installcheck", str(HERE / "installcheck"))
ic = importlib.util.module_from_spec(importlib.util.spec_from_loader("installcheck", ic_loader))
ic_loader.exec_module(ic)
st_loader = importlib.machinery.SourceFileLoader("serialtest", str(HERE / "serialtest"))
st = importlib.util.module_from_spec(importlib.util.spec_from_loader("serialtest", st_loader))
st_loader.exec_module(st)
CHECKS = HERE / "checks"


def png(w, h, rgb, ctype=2):
    """A PNG with filter 1 (sub) on every row, to exercise the unfilter."""
    bpp = 3 if ctype == 2 else 4
    raw = b""
    for y in range(h):
        row = rgb[y * w * 3:(y + 1) * w * 3]
        if ctype == 6:
            row = b"".join(row[3 * x:3 * x + 3] + b"\xff" for x in range(w))
        sub = bytes((row[i] - (row[i - bpp] if i >= bpp else 0)) & 255 for i in range(len(row)))
        raw += b"\x01" + sub

    def chunk(k, b):
        return struct.pack(">I", len(b)) + k + b + struct.pack(">I", zlib.crc32(k + b))

    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, ctype, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


class ImageTest(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.TemporaryDirectory()
        self.p = pathlib.Path(self.d.name)
        self.w, self.h = 5, 4
        self.rgb = bytes((x * 7 + y * 13 + c) & 255 for y in range(self.h) for x in range(self.w) for c in range(3))

    def tearDown(self):
        self.d.cleanup()

    def want(self, crop):
        x, y, w, h = crop
        m = hashlib.sha256()
        for r in range(y, y + h):
            m.update(self.rgb[(r * self.w + x) * 3:(r * self.w + x + w) * 3])
        return m.hexdigest()

    def test_ppm_and_png_agree(self):
        (self.p / "a.ppm").write_bytes(b"P6\n# c\n5 4\n255\n" + self.rgb)
        (self.p / "a.png").write_bytes(png(self.w, self.h, self.rgb))
        (self.p / "b.png").write_bytes(png(self.w, self.h, self.rgb, 6))
        for name in ("a.ppm", "a.png", "b.png"):
            self.assertEqual(bc.crop_hash(self.p / name, [1, 1, 3, 2]), self.want([1, 1, 3, 2]), name)

    def test_crop_outside_is_an_error(self):
        (self.p / "a.ppm").write_bytes(b"P6\n5 4\n255\n" + self.rgb)
        with self.assertRaises(ValueError):
            bc.crop_hash(self.p / "a.ppm", [3, 0, 3, 1])


class GateTest(unittest.TestCase):
    def test_the_gate_is_the_check_files_crop_and_hash(self):
        check = HERE / "checks" / "origin200-desktop.toml"
        got = subprocess.run([sys.executable, str(HERE / "bootcheck"), "gate", str(check), "logon-dialog"], capture_output=True, text=True, check=True).stdout
        s = next(s for s in bc.tomllib.loads(check.read_text())["screen"] if s["shot"] == "logon-dialog")
        self.assertEqual(got.strip(), "+".join(map(str, s["crop"])) + "+" + s["sha256"])


    def test_the_begin_logon_box_is_a_gate_too(self):
        check = HERE / "checks" / "origin200-mp-desktop.toml"
        got = subprocess.run([sys.executable, str(HERE / "bootcheck"), "gate", str(check), "begin-logon"], capture_output=True, text=True, check=True).stdout
        self.assertEqual(got.split("+")[:4], ["160", "125", "320", "110"])


class VerifyTest(unittest.TestCase):
    def check(self, markers):
        return {"name": "t", "marker": [{"re": m} for m in markers]}

    def run_log(self, text, markers):
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "log"
            p.write_bytes(text)
            return bc.verify(self.check(markers), p, {})

    def test_markers_match_in_order(self):
        log = b"banner A\r\nVersion 4.0\r\nbanner B\r\n"
        self.assertEqual(self.run_log(log, [r"banner A", r"Version 4\.0", r"banner B"]), [])

    def test_out_of_order_marker_fails(self):
        log = b"Version 4.0\nbanner A\n"
        self.assertEqual(len(self.run_log(log, [r"banner A", r"Version 4\.0"])), 1)

    def test_an_absent_line_fails_the_check_wherever_it_appears(self):
        check = {"name": "t", "absent": [{"re": r"notice: \w+"}]}
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "log"
            for text, want in ((b"banner\n", 0), (b"banner\nnotice: nt\n", 1), (b"notice: nt\nbanner\n", 1)):
                p.write_bytes(text)
                self.assertEqual(len(bc.verify(check, p, {})), want, text)


class InstallKeysTest(unittest.TestCase):
    """A check with `[install] keys = 0` fails when the key log shows a key sent during the install."""

    def problems(self, keys, want=0):
        check = {"name": "t", "install": {"keys": want}}
        with tempfile.TemporaryDirectory() as d:
            log = pathlib.Path(d) / "log"
            log.write_bytes(b"")
            k = None
            if keys is not None:
                k = pathlib.Path(d) / "keys"
                k.write_text(keys)
            return bc.verify(check, log, {}, keys=k)

    def test_no_install_key_passes_and_proof_keys_do_not_count(self):
        self.assertEqual(self.problems(""), [])
        self.assertEqual(self.problems("10.1 proof sendkey esc\n"), [])

    def test_an_install_key_fails(self):
        p = self.problems("9.5 install sendkey ret\n10.1 proof sendkey esc\n")
        self.assertEqual(len(p), 1)
        self.assertIn("1 keys were sent during the install", p[0])

    def test_a_missing_key_log_fails(self):
        self.assertEqual(self.problems(None), ["the check counts the keys sent during the install and there is no key log"])


class CounterTest(unittest.TestCase):
    LOG = b"newport: phase=1 bus_writes=100\nnoise\nnewport: phase=2 bus_writes=250\n"

    def problems(self, count, sum_max):
        check = {"name": "t", "counter": [{"re": r"bus_writes=(\d+)", "count": count, "sum_max": sum_max}]}
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "log"
            p.write_bytes(self.LOG)
            return bc.verify(check, p, {})

    def test_the_numbers_the_guest_printed_must_add_up_to_no_more_than_the_limit(self):
        self.assertEqual(self.problems(2, 350), [])
        self.assertEqual(len(self.problems(2, 349)), 1)

    def test_a_missing_line_fails(self):
        self.assertEqual(len(self.problems(3, 1000)), 1)


class SimilarTest(unittest.TestCase):
    """Two crops of one screen: the engine's window against the software window's."""

    def shot(self, d, edit=None):
        w, h = 8, 2
        rgb = bytearray(b"\x10\x20\x30" * (w * h))
        # the right crop starts at column 4: its pixel (0, 0) is at 4
        for i in range(4 * 3):
            rgb[i] = (i * 5) & 255
            rgb[12 + i] = (i * 5) & 255
        if edit:
            edit(rgb)
        path = pathlib.Path(d) / "s.ppm"
        path.write_bytes(b"P6\n%d %d\n255\n" % (w, h) + bytes(rgb))
        return path

    def check(self, edit=None, delta=2, pct=10.0):
        s = {"shot": "scene", "a": [0, 0, 4, 2], "b": [4, 0, 4, 2], "delta": delta, "max_percent": pct}
        with tempfile.TemporaryDirectory() as d:
            return bc.similar_problems(self.shot(d, edit), s)

    def test_crops_that_agree_within_the_delta_pass(self):
        self.assertEqual(self.check(), [])
        # the pixels of crop b are the ones at column 4 on: a difference of 2 is within the delta

    def test_a_pixel_over_the_delta_counts_and_too_many_fail(self):
        def edit(r):
            r[4 * 3] = (r[4 * 3] + 3) & 255
        # one of eight pixels differs by 3: 12.5 percent
        self.assertEqual(self.check(edit, pct=12.5), [])
        self.assertEqual(len(self.check(edit, pct=12.4)), 1)

    def test_a_crop_of_one_colour_is_not_varied(self):
        with tempfile.TemporaryDirectory() as d:
            path = pathlib.Path(d) / "f.ppm"
            path.write_bytes(b"P6\n4 2\n255\n" + b"\x01\x02\x03" * 8)
            self.assertEqual(len(bc.varied_problems(path, {"shot": "x", "crop": [0, 0, 4, 2]})), 1)
            path.write_bytes(b"P6\n4 2\n255\n" + bytes(range(24)))
            self.assertEqual(bc.varied_problems(path, {"shot": "x", "crop": [0, 0, 4, 2]}), [])


class PixelTest(unittest.TestCase):
    def check(self, rgb):
        with tempfile.TemporaryDirectory() as d:
            path = pathlib.Path(d) / "p.ppm"
            path.write_bytes(b"P6\n2 1\n255\n" + bytes([1, 2, 3, 229, 127, 25]))
            return bc.pixel_problems(path, {"shot": "x", "at": [1, 0], "rgb": rgb})

    def test_a_pixel_must_match_exactly(self):
        self.assertEqual(self.check([229, 127, 25]), [])
        # one off in a channel is the rounding the delta of a similar entry would let through
        self.assertEqual(len(self.check([229, 128, 25])), 1)


class ProofTest(unittest.TestCase):
    def check(self, **extra):
        def gate(name):
            return dict(name=name, crop=[1, 2, 3, 4], sha256=name)

        screen = [dict(shot="desktop", crop=[0, 9, 8, 7], sha256="desk")]
        return dict(name="t", screen=screen, proof=[gate(n) for n in ("welcome", "run", "sysdm", "winmsd-version", "winmsd-system")],
                    proof_dismiss=["welcome"], **extra)

    def test_every_step_waits_for_the_screen_it_needs(self):
        steps = bc.proof_script(self.check(), "/o").split("|")
        self.assertEqual(steps[0], "gate 0+9+8+7+desk 600")
        self.assertEqual(steps[1:5], ["gate 1+2+3+4+welcome 600", "key esc", "wait 4", "key esc"])
        self.assertEqual([s for s in steps if s.startswith("shot")], ["shot /o/sysdm.ppm", "shot /o/winmsd-version.ppm", "shot /o/winmsd-system.ppm"])
        self.assertEqual(steps.count("key ctrl-esc"), 2)
        self.assertIn("type control sysdm.cpl", steps)
        self.assertIn("type winmsd", steps)
        self.assertIn("key ctrl-tab", steps)
        for i, s in enumerate(steps):
            if s.startswith(("shot", "type")):
                self.assertTrue(steps[i - 2].startswith("gate") or steps[i - 1].startswith("gate"), steps[i - 2:i + 1])

    def test_the_screens_take_the_emulators_extension(self):
        self.assertIn("shot /o/sysdm.png", bc.proof_script(self.check(), "/o", "png").split("|"))

    def test_proof_screens_are_checked_only_when_the_stage_ran(self):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "log").write_bytes(b"")
            (d / "a.ppm").write_bytes(b"P6\n2 1\n255\n" + bytes(6))
            check = {"name": "t", "screen": [dict(shot="sysdm", proof=True, crop=[0, 0, 2, 1], sha256="0" * 64)]}
            self.assertEqual(bc.verify(check, d / "log", {}), [])
            self.assertEqual(len(bc.verify(check, d / "log", {}, proof=True)), 1)
            self.assertTrue(bc.verify(check, d / "log", {"sysdm": d / "a.ppm"}, proof=True)[0].startswith("screen sysdm"))

    def test_a_screen_may_list_the_hashes_two_stages_give(self):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "log").write_bytes(b"")
            (d / "a.ppm").write_bytes(b"P6\n2 1\n255\n" + bytes(6))
            got = bc.crop_hash(d / "a.ppm", [0, 0, 2, 1])
            check = {"name": "t", "screen": [dict(shot="s", crop=[0, 0, 2, 1], sha256=["0" * 64, got])]}
            self.assertEqual(bc.verify(check, d / "log", {"s": d / "a.ppm"}), [])
            check["screen"][0]["sha256"] = ["0" * 64, "1" * 64]
            self.assertEqual(len(bc.verify(check, d / "log", {"s": d / "a.ppm"})), 1)

    def test_a_screen_the_stage_never_saved_is_a_problem_not_a_crash(self):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "log").write_bytes(b"")
            check = {"name": "t", "screen": [dict(shot="winmsd-version", proof=True, crop=[0, 0, 2, 1], sha256="0" * 64)]}
            got = bc.verify(check, d / "log", {"winmsd-version": d / "missing.ppm"}, proof=True)
            self.assertEqual(len(got), 1)
            self.assertIn("winmsd-version", got[0])

    def test_the_ip35_winmsd_gates_match_the_plain_and_the_network_install(self):
        # the network install's Diagnostics has a fourth tab in the top row, which the gate crop must leave out
        notes = HERE.parent.parent / "docs/notebooks/ip35"
        shots = [notes / "origin350-prom-desktop-codename-winmsd-version-20261128.png",
                 notes / "2026-12-02-origin350-prom-desktop-FAILED.winmsd-version-never-showed.png"]
        for name in ("origin350-prom-desktop", "tezro-prom-desktop"):
            check = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
            gate = next(g for g in check["proof"] if g["name"] == "winmsd-version")
            for shot in shots:
                self.assertEqual(bc.crop_hash(shot, gate["crop"]), gate["sha256"], f"{name} on {shot.name}")

    def test_the_check_files_with_a_proof_stage_make_a_script(self):
        for f in sorted((HERE / "checks").glob("*.toml")):
            check = bc.tomllib.loads(f.read_text())
            if check.get("proof"):
                self.assertTrue(bc.proof_script(check, "/o").startswith("gate "), f.name)


class FakeConsole:
    """A screen that shows each of `screens` (RGB of a 1x1 image) in turn, then the last one, and the keys sent to it."""
    ext = "ppm"

    def __init__(self, *screens):
        self.screens, self.seen, self.sent = list(screens), 0, []

    def screen(self, path):
        pathlib.Path(path).write_bytes(b"P6\n1 1\n255\n" + bytes(self.screens[min(self.seen, len(self.screens) - 1)]))
        self.seen += 1

    def key(self, name):
        self.sent.append(name)

    def type(self, text):
        self.sent.append("type " + text)

    def mouse(self, dx, dy):
        self.sent.append(f"mouse {dx} {dy}")
        self.seen = max(self.seen, self.moved_at)

    def button(self, mask):
        self.sent.append(f"button {mask}")

    moved_at = 0


class ScriptTest(unittest.TestCase):
    RED, BLUE = (255, 0, 0), (0, 0, 255)
    GATE = "0+0+1+1+" + hashlib.sha256(bytes((0, 0, 255))).hexdigest()

    def run_script(self, script, drv, deadline=1000):
        now = [0.0]

        def sleep(s):
            now[0] += s

        with tempfile.TemporaryDirectory() as d:
            failed = pathlib.Path(d) / "failed.ppm"
            ok = bc.run_script(script, drv, deadline, str(failed), sleep, lambda: now[0])
            return ok, failed.exists(), now[0]

    def test_a_gate_waits_for_the_screen_and_the_steps_follow_it(self):
        drv = FakeConsole(self.RED, self.RED, self.BLUE)
        ok, failed, _ = self.run_script(f"gate {self.GATE} 100|key ret|type ab", drv)
        self.assertEqual((ok, failed, drv.screens and drv.sent), (True, False, ["ret", "type ab"]))
        self.assertEqual(drv.seen, 3)

    def test_a_gate_that_never_shows_saves_the_screen_and_ends_the_script(self):
        drv = FakeConsole(self.RED)
        ok, failed, now = self.run_script(f"gate {self.GATE} 20|key ret", drv)
        self.assertEqual((ok, failed, drv.sent), (False, True, []))
        self.assertGreaterEqual(now, 20)

    def test_a_retry_sends_its_keys_and_starts_again_at_the_label(self):
        drv = FakeConsole(self.RED, self.RED, self.BLUE)
        ok, _, _ = self.run_script(f"label a|key open|gate {self.GATE} 2 retry a 2 esc,esc|key done", drv)
        self.assertEqual((ok, drv.sent), (True, ["open", "esc", "esc", "open", "done"]))

    def test_the_retries_run_out(self):
        drv = FakeConsole(self.RED)
        ok, failed, _ = self.run_script(f"label a|key open|gate {self.GATE} 4 retry a 1|key done", drv)
        self.assertEqual((ok, failed, drv.sent), (False, True, ["open", "open"]))

    def test_the_run_deadline_ends_the_retries(self):
        drv = FakeConsole(self.RED)
        ok, _, _ = self.run_script(f"label a|key open|gate {self.GATE} 4 retry a 50", drv, deadline=30)
        self.assertFalse(ok)
        self.assertLess(drv.sent.count("open"), 10)

    def test_a_pointer_move_waits_for_the_screen_to_change(self):
        # the first two screens are the unmoved one: the move step takes one before it sends, then polls
        drv = FakeConsole(self.RED, self.RED, self.RED, self.BLUE)
        ok, failed, now = self.run_script("move 10 20 100|click|key done", drv)
        self.assertEqual((ok, failed, drv.sent), (True, False, ["mouse 10 20", "button 1", "button 0", "done"]))
        self.assertEqual(drv.seen, 5)

    def test_a_click_is_followed_until_the_screen_changes_from_the_last_shot(self):
        with tempfile.TemporaryDirectory() as d:
            drv = FakeConsole(self.RED, self.RED, self.BLUE)
            ok, failed, _ = self.run_script(f"shot {d}/a.ppm|click|change 100|shot {d}/b.ppm", drv)
            self.assertEqual((ok, failed, drv.sent), (True, False, ["button 1", "button 0"]))
            self.assertNotEqual((pathlib.Path(d) / "a.ppm").read_bytes(), (pathlib.Path(d) / "b.ppm").read_bytes())

    def test_a_pointer_that_is_never_drawn_ends_the_script_with_the_screen_saved(self):
        drv = FakeConsole(self.RED)
        ok, failed, now = self.run_script("move 10 20 20|click", drv)
        self.assertEqual((ok, failed, drv.sent), (False, True, ["mouse 10 20"]))
        self.assertGreaterEqual(now, 20)

    def test_an_unknown_step_is_an_error(self):
        with self.assertRaises(ValueError):
            self.run_script("jump 3", FakeConsole(self.RED))


def window_screen(ox, oy, w=200, h=120, tweak=0, bar=(0, 0, 128)):
    """A grey screen with a 100 x 50 'window' at (ox, oy): an 80-pixel navy title bar over a patterned body."""
    rgb = bytearray(bytes((192, 192, 192)) * (w * h))
    for j in range(50):
        for i in range(100):
            if j < 18:
                px = bar if 2 <= i < 82 and j >= 2 else (192, 192, 192)
            else:
                px = ((i * 7 + j * 13 + tweak) % 251, (i * 3 + j) % 251, 40)
            at = ((oy + j) * w + ox + i) * 3
            rgb[at:at + 3] = bytes(px)
    return w, h, bytes(rgb)


class ImageConsole(FakeConsole):
    """FakeConsole with screens of any size: each screen is (w, h, rgb), shown in turn and then the last."""

    def screen(self, path):
        w, h, rgb = self.screens[min(self.seen, len(self.screens) - 1)]
        pathlib.Path(path).write_bytes(b"P6\n%d %d\n255\n" % (w, h) + rgb)
        self.seen += 1


class MovableWindowTest(unittest.TestCase):
    WANT = [20, 20, 100, 50]

    def sha(self, **kw):
        w, h, rgb = window_screen(20, 20, **kw)
        return bc.crop_hash_of(w, rgb, self.WANT)

    def test_a_window_is_found_where_the_cascade_put_it(self):
        self.assertEqual(bc.find_window(window_screen(20, 20), self.WANT, self.sha()), (0, 0))
        self.assertEqual(bc.find_window(window_screen(63, 41), self.WANT, self.sha()), (43, 21))
        self.assertEqual(bc.find_window(window_screen(5, 3), self.WANT, self.sha()), (-15, -17))

    def test_a_window_is_found_by_the_navy_of_the_vga_16_colour_palette(self):
        shot = window_screen(63, 41, bar=(0, 0, 168))
        self.assertEqual(bc.find_window(shot, self.WANT, bc.crop_hash_of(shot[0], shot[2], [63, 41, 100, 50])), (43, 21))

    def test_a_window_with_other_content_or_none_is_not_found(self):
        self.assertIsNone(bc.find_window(window_screen(63, 41, tweak=1), self.WANT, self.sha()))
        w, h, rgb = window_screen(20, 20)
        self.assertIsNone(bc.find_window((w, h, bytes((192, 192, 192)) * (w * h)), self.WANT, self.sha()))

    def test_a_title_bar_matched_across_pixels_is_skipped(self):
        w, h, rgb = 200, 120, bytearray(bytes((192, 192, 192)) * (200 * 120))
        rgb[1:121] = bytes((0, 0, 128)) * 40  # starts one byte into a pixel: not a bar
        self.assertIsNone(bc.find_window((w, h, bytes(rgb)), self.WANT, self.sha()))

    def run_script(self, script, drv):
        now = [0.0]
        with tempfile.TemporaryDirectory() as d:
            ok = bc.run_script(script.replace("OUT", d), drv, 1000, d + "/failed.ppm", lambda s: now.__setitem__(0, now[0] + s),
                               lambda: now[0])
            return ok, {f.name: f.read_text() for f in pathlib.Path(d).glob("*.offset")}

    def test_a_movable_gate_passes_on_the_window_elsewhere_and_the_shot_records_where(self):
        gate = "20+20+100+50+" + self.sha() + "+move"
        ok, offsets = self.run_script(f"gate {gate} 30|shot OUT/s.ppm", ImageConsole(window_screen(63, 41)))
        self.assertEqual((ok, offsets), (True, {"s.ppm.offset": "43 21\n"}))

    def test_a_gate_without_move_still_wants_the_window_in_its_place(self):
        gate = "20+20+100+50+" + self.sha()
        ok, offsets = self.run_script(f"gate {gate} 10|shot OUT/s.ppm", ImageConsole(window_screen(63, 41)))
        self.assertEqual((ok, offsets), (False, {}))

    def test_a_window_in_its_place_leaves_no_offset_and_the_next_shot_forgets_the_last(self):
        moved = "20+20+100+50+" + self.sha() + "+move"
        drv = ImageConsole(window_screen(63, 41), window_screen(63, 41), window_screen(20, 20))
        ok, offsets = self.run_script(f"gate {moved} 30|shot OUT/a.ppm|shot OUT/b.ppm|gate {moved} 30|shot OUT/c.ppm", drv)
        self.assertEqual((ok, sorted(offsets)), (True, ["a.ppm.offset"]))

    def test_verify_looks_for_the_crop_where_the_window_was_found(self):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "log").write_bytes(b"")
            w, h, rgb = window_screen(63, 41)
            (d / "sysdm.ppm").write_bytes(b"P6\n%d %d\n255\n" % (w, h) + rgb)
            check = {"name": "t", "screen": [dict(shot="sysdm", proof=True, crop=[30, 30, 20, 10], sha256=bc.crop_hash_of(
                window_screen(20, 20)[0], window_screen(20, 20)[2], [30, 30, 20, 10]))]}
            self.assertEqual(len(bc.verify(check, d / "log", {"sysdm": d / "sysdm.ppm"}, proof=True)), 1)
            (d / "sysdm.ppm.offset").write_text("43 21\n")
            self.assertEqual(bc.verify(check, d / "log", {"sysdm": d / "sysdm.ppm"}, proof=True), [])

    def test_a_movable_proof_entry_makes_a_movable_gate_and_only_that_one(self):
        gate = lambda n, **kw: dict(name=n, crop=[1, 2, 3, 4], sha256=n, **kw)
        check = dict(name="t", screen=[dict(shot="desktop", crop=[0, 9, 8, 7], sha256="desk")],
                     proof=[gate(n, **({"movable": True} if n == "sysdm" else {})) for n in ("welcome", "run", "sysdm", "winmsd-version", "winmsd-system")],
                     proof_dismiss=["welcome"])
        steps = bc.proof_script(check, "/o").split("|")
        self.assertEqual([s.split(" ")[1] for s in steps if s.startswith("gate") and s.split(" ")[1].endswith("+move")], ["1+2+3+4+sysdm+move"])


class QuietTest(unittest.TestCase):
    def run_quiet(self, drv, seconds, until):
        now = [0.0]
        with tempfile.TemporaryDirectory() as d:
            ok = bc.quiet(drv, seconds, until, d + "/q.ppm", lambda s: now.__setitem__(0, now[0] + s), lambda: now[0])
        return ok, now[0]

    def test_it_waits_for_the_screen_to_hold_still(self):
        drv = FakeConsole((1, 0, 0), (2, 0, 0), (3, 0, 0), (4, 0, 0))
        ok, now = self.run_quiet(drv, 9, 1000)
        self.assertTrue(ok)
        self.assertGreaterEqual(now, 3 * 3 + 9)  # three changes, then nine still seconds

    def test_a_screen_that_never_settles_gives_up_at_the_cap(self):
        class Flicker(FakeConsole):
            def screen(self, path):
                self.seen += 1
                super().screen(path)
                pathlib.Path(path).write_bytes(b"P6\n1 1\n255\n" + bytes((self.seen % 250, 0, 0)))

        ok, now = self.run_quiet(Flicker((0, 0, 0)), 9, 30)
        self.assertEqual(ok, False)
        self.assertLess(now, 40)


class ProofRetryTest(unittest.TestCase):
    def test_the_run_box_and_the_dialog_keep_separate_retry_budgets(self):
        gate = lambda n: dict(name=n, crop=[1, 2, 3, 4], sha256=n)
        check = dict(name="t", screen=[dict(shot="desktop", crop=[0, 9, 8, 7], sha256="desk")],
                     proof=[gate(n) for n in ("welcome", "run", "sysdm", "winmsd-version", "winmsd-system")], proof_dismiss=["welcome"])
        steps = bc.proof_script(check, "/o").split("|")
        run = next(s for s in steps if s.startswith("gate 1+2+3+4+run"))
        dialog = next(s for s in steps if s.startswith("gate 1+2+3+4+sysdm"))
        self.assertIn("retry sysdm-run 4 esc,esc", run)
        self.assertIn("retry sysdm 2 esc,esc", dialog)
        self.assertTrue(steps.index("label sysdm-run") < steps.index("key ctrl-esc"))
        self.assertIn("quiet 60", steps[:steps.index("label sysdm")])

    def test_an_opening_that_loses_its_keys_is_tried_four_times_before_the_dialog_gives_up(self):
        drv = FakeConsole((255, 0, 0))
        run_gate = "0+0+1+1+" + hashlib.sha256(bytes((0, 0, 255))).hexdigest()
        now = [0.0]
        with tempfile.TemporaryDirectory() as d:
            ok = bc.run_script(f"label a|label a-run|key ctrl-esc|key r|gate {run_gate} 5 retry a-run 4 esc,esc|key done", drv, 1000,
                               d + "/f.ppm", lambda s: now.__setitem__(0, now[0] + s), lambda: now[0])
        self.assertFalse(ok)
        self.assertEqual(drv.sent.count("ctrl-esc"), 5)


class ClickTest(unittest.TestCase):
    CHECK = {"name": "t", "click": {"after": "welcome", "moves": [[-600, -600], [342, 0]]}, "proof_dismiss": ["welcome"],
             "screen": [{"shot": "desktop", "crop": [0, 0, 1, 1], "sha256": "aa"}], "proof": [{"name": n, "crop": [0, 0, 1, 1], "sha256": "bb"} for n in ("welcome", "run", "sysdm", "winmsd-version", "winmsd-system")]}

    def test_the_proof_script_moves_the_pointer_clicks_and_takes_two_shots_before_the_dialog_is_closed(self):
        steps = bc.proof_script(self.CHECK, "/o").split("|")
        click = steps.index("click")
        self.assertEqual([s for s in steps if s.startswith(("move", "shot /o/next", "click", "change"))],
                         ["move -600 -600 300", "move 342 0 300", "shot /o/next-tip-before.ppm", "click", "change 300", "shot /o/next-tip-after.ppm"])
        self.assertLess(click, steps.index("key esc"))

    def test_a_tip_that_did_not_change_fails_the_check(self):
        check = dict(self.CHECK, differs=[{"a": "next-tip-before", "b": "next-tip-after", "crop": [0, 0, 1, 1]}])
        with tempfile.TemporaryDirectory() as d:
            log = pathlib.Path(d) / "log"
            log.write_bytes(b"")
            shots = {}
            for name, rgb in (("next-tip-before", b"\1\2\3"), ("next-tip-after", b"\1\2\3")):
                shots[name] = pathlib.Path(d) / name
                shots[name].write_bytes(b"P6\n1 1\n255\n" + rgb)
            self.assertEqual(len(bc.verify(dict(check, screen=[]), log, shots, proof=True)), 1)
            shots["next-tip-after"].write_bytes(b"P6\n1 1\n255\n\4\5\6")
            self.assertEqual(bc.verify(dict(check, screen=[]), log, shots, proof=True), [])


class BlobTest(unittest.TestCase):
    def run_blob(self, data, blob):
        with tempfile.TemporaryDirectory() as d:
            log, f = pathlib.Path(d) / "log", pathlib.Path(d) / "b"
            log.write_bytes(b"")
            f.write_bytes(data)
            return bc.verify({"name": "t", "blob": [dict(name="p", **blob)]}, log, {}, {"p": f})

    def test_a_range_matches_its_hash(self):
        data = b"A" * 4 + b"B" * 4
        self.assertEqual(self.run_blob(data, dict(offset=4, length=4, sha256=hashlib.sha256(b"B" * 4).hexdigest())), [])

    def test_a_changed_byte_fails_the_hash(self):
        data = b"A" * 3 + b"X" + b"B" * 4
        self.assertEqual(len(self.run_blob(data, dict(offset=0, length=4, sha256=hashlib.sha256(b"A" * 4).hexdigest()))), 1)

    def test_a_short_blob_fails(self):
        self.assertEqual(len(self.run_blob(b"AA", dict(offset=0, length=4, sha256=hashlib.sha256(b"AA").hexdigest()))), 1)

    def test_text_after_the_offset_matches_a_pattern(self):
        self.assertEqual(self.run_blob(b"no match here, FC: no differences encountered\r\n", dict(offset=4, re=r"no differences")), [])
        self.assertEqual(len(self.run_blob(b"differences at 0x10", dict(offset=0, re=r"no differences"))), 1)


def echo_frame(src, dst, typ, ident, seq):
    ip = bytes([0x45, 0, 0, 28, 0, 0, 0, 0, 64, 1, 0, 0]) + bytes(src) + bytes(dst)
    icmp = bytes([typ, 0, 0, 0]) + struct.pack(">HH", ident, seq)
    return bytes(12) + b"\x08\x00" + ip + icmp


def pcap(frames):
    out = bytearray(struct.pack("<IHHiIII", 0xa1b2c3d4, 2, 4, 0, 0, 65535, 1))
    for f in frames:
        out += struct.pack("<IIII", 0, 0, len(f), len(f)) + f
    return bytes(out)


class PcapTest(unittest.TestCase):
    G, H = (10, 77, 0, 2), (10, 77, 0, 1)

    def counts(self, frames, a, b):
        return bc.echo_counts(bc.icmp_echoes(pcap(frames)), ".".join(map(str, a)), ".".join(map(str, b)))

    def test_requests_and_their_replies_are_counted_per_direction(self):
        frames = []
        for i in range(10):
            frames += [echo_frame(self.G, self.H, 8, 1, i), echo_frame(self.H, self.G, 0, 1, i)]
            frames += [echo_frame(self.H, self.G, 8, 7, i), echo_frame(self.G, self.H, 0, 7, i)]
        self.assertEqual(self.counts(frames, self.G, self.H), (10, 10))
        self.assertEqual(self.counts(frames, self.H, self.G), (10, 10))

    def test_an_unanswered_request_is_not_a_reply(self):
        frames = [echo_frame(self.G, self.H, 8, 1, 0), echo_frame(self.G, self.H, 8, 1, 1), echo_frame(self.H, self.G, 0, 1, 1)]
        self.assertEqual(self.counts(frames, self.G, self.H), (2, 1))

    def test_other_traffic_is_ignored(self):
        arp = bytes(12) + b"\x08\x06" + bytes(30)
        self.assertEqual(bc.icmp_echoes(pcap([arp])), [])


class Bar2Test(unittest.TestCase):
    BAR = ((1024 - 40 + 1) * 1280 + 1280 - 124) * 4

    def scene(self):
        return [("w", 0x100000, 3, 0), ("w", 0, 20, 0x10101), ("w", 0x400, 10, 0xfe), ("r", 0x400, 2, 0),  # boot: a short clear, a load
                ("w", 0, 120, 0x20202),  # the image (run_min is 110 here)
                ("w", 0x5000, 4, 1), ("w", 0x6400, 4, 2),  # fills
                ("r", 0x5000, 4, 5), ("w", 0x7000, 4, 5), ("r", 0x5400, 4, 6), ("w", 0x7400, 4, 6),  # copies
                ("w", 0x900004, 1, 7), ("w", 0x8000, 6, 0xffffff),  # text and a register
                ("w", self.BAR, 100, 0xffffff), ("r", 0x10, 9, 0)]

    def test_each_part_gets_what_it_drew(self):
        r = bc.bar2_report(self.scene(), run_min=110)
        self.assertEqual(r["image_run"], 120)
        self.assertEqual(r["parts"], {"image": [0, 120, 0, 0], "fills": [0, 8, 0, 0], "copies": [8, 8, 0, 0], "text": [0, 6, 0, 1]})

    def test_offsets_are_taken_from_the_bars_own_16_mib_page(self):
        # QEMU traces the address the HAL placed BAR2 at (0x30000000), not an offset in the BAR
        moved = [(k, o + 0x3000_0000, n, v) for k, o, n, v in self.scene()]
        self.assertEqual(bc.bar2_report(moved, run_min=110), bc.bar2_report(self.scene(), run_min=110))

    def test_a_trace_without_the_bar_has_no_report(self):
        self.assertIsNone(bc.bar2_report(self.scene()[:-2], run_min=110))

    def test_runs_come_from_the_rle_text(self):
        self.assertEqual(list(bc.bar2_runs(["w 16 2 0xff", "r 24 1 0x1"])), [("w", 16, 2, 255), ("r", 24, 1, 1)])


def tlb(cpu, idx, lo0=0, lo1=0, hi=0xc0000fff80000000, mask=0, pc=0xffffffff800ff2e4):
    return f"mips_tlb_write cpu {cpu} idx {idx} entryhi {hi:#x} lo0 {lo0:#x} lo1 {lo1:#x} pagemask {mask:#x} pc {pc:#x}"


HAL = dict(lo0=0x4000000000200017, lo1=1, hi=0xc0000ffff6000000, mask=0x1ffe000, pc=0xffffffff8019a57c)


class TlbTest(unittest.TestCase):
    def problems(self, lines, wired=5):
        return bc.tlb_problems(bc.tlb_writes("\n".join(lines)), wired)

    def boot(self, cpus=(0,)):
        """Each processor flushes the fixed entries, then the HAL writes entry 4."""
        out = []
        for c in cpus:
            out += [tlb(c, i) for i in range(8)] + [tlb(c, 4, **HAL), tlb(c, 2, lo0=0x40a8af, hi=0xc0000fffffffe000, pc=0xffffffff800fe958)]
        return out

    def test_one_entry_per_processor_passes(self):
        self.assertEqual(self.problems(self.boot()), [])
        self.assertEqual(self.problems(self.boot((0, 1))), [])

    def test_trace_prefix_is_ignored(self):
        self.assertEqual(self.problems(["12345@0.5:" + line for line in self.boot()]), [])

    def test_a_missing_entry_on_the_second_processor_fails(self):
        lines = self.boot() + [tlb(1, i) for i in range(8)]
        self.assertTrue(any("cpu 1" in p for p in self.problems(lines)))

    def test_a_flush_of_the_fixed_entries_after_the_hal_wrote_them_fails(self):
        lines = self.boot() + [tlb(0, i) for i in range(5)]
        self.assertTrue(any("no HAL entry after its last flush" in p for p in self.problems(lines)))

    def test_a_kernel_write_into_a_hal_index_fails(self):
        lines = self.boot() + [tlb(0, 4, lo0=0x40a8af, pc=0xffffffff80111208)]
        self.assertTrue(any("index 4 written after" in p for p in self.problems(lines)))

    def test_a_refill_at_the_second_hal_index_before_the_hal_raises_wired_passes(self):
        early = [tlb(0, i) for i in range(8)] + [tlb(0, 5, lo0=0x4000112f, pc=0xffffffff800000bc), tlb(0, 4, **HAL), tlb(0, 5, **dict(HAL, lo0=0x4000000001400017, lo1=1))]
        self.assertEqual(self.problems(early, wired=6), [])
        self.assertTrue(any("index 5 written after" in p for p in self.problems(early + [tlb(0, 5, lo0=0x4000112f, pc=0xffffffff800000bc)], wired=6)))

    def test_a_hal_write_below_index_4_fails(self):
        lines = self.boot() + [tlb(0, 3, **HAL)]
        self.assertTrue(any("below index 4" in p for p in self.problems(lines)))

    def test_the_budget_is_checked(self):
        self.assertTrue(any("budget" in p for p in self.problems(self.boot(), wired=6)))

    def test_entries_that_differ_between_processors_fail(self):
        other = dict(HAL, hi=0xc0000ffff8000000)
        lines = self.boot() + [tlb(1, i) for i in range(8)] + [tlb(1, 4, **other)]
        self.assertTrue(any("different HAL entries" in p for p in self.problems(lines)))

    def test_a_trace_with_no_hal_entry_fails(self):
        self.assertEqual(self.problems([tlb(0, i) for i in range(8)]), ["no HAL wired entry was written"])


class AudioTest(unittest.TestCase):
    A = dict(rate=48000, left_hz=1000, right_hz=2000, seconds=0.25, lead=240, click=8, amplitude=16384, margin=100,
             gain=[0.97, 1.02], offset=[-0.1, 0.1], residual_max=1e-3, tone_share=0.999, length=[-1.5, 2.5])

    def wav(self, left, right):
        return bc.wav_bytes(left, right, self.A["rate"])

    def late(self, x, p):
        """What a converter that interpolates linearly p of a frame late plays."""
        return [round((1 - p) * x[i] + p * x[i - 1]) if i else x[0] for i in range(len(x))]

    def test_the_reference_has_the_click_then_each_channels_tone(self):
        l, r = bc.audio_reference(self.A)
        self.assertEqual(len(l), 12000)
        self.assertEqual(l[240:248], [32767] * 8)
        self.assertEqual(l[248], 0)
        self.assertEqual(l[248 + 12], 16384)  # a quarter of 1 kHz's 48 frames
        self.assertEqual(r[248 + 6], 16384)   # a quarter of 2 kHz's 24 frames

    def test_the_source_played_late_and_trailed_by_silence_passes(self):
        l, r = bc.audio_reference(self.A)
        cap = self.wav([0] * 700 + l + [0] * 90, [0] * 700 + r + [0] * 90)
        problems, report = bc.audio_problems(self.A, cap)
        self.assertEqual(problems, [])
        self.assertIn("click starts at frame 940.000", report[1])

    def test_a_converter_a_quarter_frame_late_passes_and_the_click_says_how_late(self):
        l, r = bc.audio_reference(self.A)
        cap = self.wav([0] * 700 + self.late(l, 0.25) + [0] * 90, [0] * 700 + self.late(r, 0.25) + [0] * 90)
        problems, report = bc.audio_problems(self.A, cap)
        self.assertEqual(problems, [])
        self.assertIn("frame 940.", report[1])

    def test_a_tone_two_frames_after_where_the_click_puts_it_fails(self):
        l, r = bc.audio_reference(self.A)
        problems, _ = bc.audio_problems(self.A, self.wav(l[:248] + [0, 0] + l[248:], r[:248] + [0, 0] + r[248:]))
        self.assertTrue(any("left tone is +2.000 frames" in p for p in problems), problems)

    def test_a_loud_chime_before_the_click_is_not_the_click(self):
        l, r = bc.audio_reference(self.A)
        chime = [round(32767 * math.sin(i * 0.05)) for i in range(5000)]
        cap = self.wav(chime + [0] * 500 + l, chime + [0] * 500 + r)
        problems, report = bc.audio_problems(self.A, cap)
        self.assertEqual(problems, [])
        self.assertIn("click starts at frame 5740.000", report[1])

    def test_a_halved_capture_has_half_the_gain_and_fails(self):
        l, r = bc.audio_reference(self.A)
        half = lambda x: x[:248] + [v // 2 for v in x[248:]]
        problems, _ = bc.audio_problems(self.A, self.wav(half(l), half(r)))
        self.assertTrue(any("gain 0.50" in p for p in problems), problems)

    def test_a_clipped_capture_fails_the_residual(self):
        l, r = bc.audio_reference(self.A)
        clip = lambda x: [max(-12000, min(12000, v)) if abs(v) < 20000 else v for v in x]
        problems, _ = bc.audio_problems(self.A, self.wav(clip(l), clip(r)))
        self.assertTrue(any("residual" in p for p in problems), problems)

    def test_swapped_channels_fail_the_tone_check(self):
        l, r = bc.audio_reference(self.A)
        problems, _ = bc.audio_problems(self.A, self.wav(r, l))
        self.assertTrue(any("left carries 1000 Hz" in p for p in problems), problems)

    def test_a_capture_cut_short_fails_and_one_frame_short_passes(self):
        l, r = bc.audio_reference(self.A)
        problems, _ = bc.audio_problems(self.A, self.wav(l[:-1], r[:-1]))
        self.assertEqual(problems, [])
        problems, _ = bc.audio_problems(self.A, self.wav(l[:-100], r[:-100]))
        self.assertTrue(any("last frame" in p for p in problems), problems)

    def test_a_header_with_zero_sizes_reads_to_the_end_of_the_file(self):
        l, r = bc.audio_reference(self.A)
        w = bytearray(self.wav(l, r))
        w[4:8] = b"\0\0\0\0"
        w[40:44] = b"\0\0\0\0"
        self.assertEqual(bc.audio_problems(self.A, bytes(w))[0], [])

    def test_silence_has_no_click(self):
        self.assertEqual(bc.audio_problems(self.A, self.wav([0] * 100, [0] * 100))[0], ["no click in the capture"])

    def volume_capture(self, gl, gr, then=(0.75, 0.375)):
        """The signal at full volume, then at `gl` and `gr` of it after a gap, trailed by silence."""
        l, r = bc.audio_reference(self.A)
        sc = lambda x, g: [round(v * g) for v in x]
        return self.wav([0] * 700 + l + [0] * 500 + sc(l, gl) + [0] * 90, [0] * 700 + r + [0] * 500 + sc(r, gr) + [0] * 90)

    def volume_check(self, gain=(0.75, 0.375)):
        return dict(audio=self.A, volume=[dict(set=[49152, 24576], gain=list(gain))])

    def test_a_second_pass_at_the_volume_the_guest_set_passes(self):
        problems, report = bc.capture_problems(self.volume_check(), self.volume_capture(0.75, 0.375))
        self.assertEqual(problems, [])
        self.assertTrue(any(line.startswith("volume 1 (set 49152, 24576): click starts at frame 13440.000") for line in report), report)
        self.assertTrue(any("gain 1.0000 of the expected 0.7500" in line for line in report), report)

    def test_a_second_pass_at_full_volume_fails_when_the_volume_did_not_take(self):
        problems, _ = bc.capture_problems(self.volume_check(), self.volume_capture(1.0, 1.0))
        self.assertEqual([p for p in problems if "gain" in p], ["volume 1: left gain 1.3333 is outside 0.98 to 1.02", "volume 1: right gain 2.6667 is outside 0.98 to 1.02"])

    def test_a_second_pass_with_one_channel_at_the_wrong_gain_fails_that_channel(self):
        problems, _ = bc.capture_problems(self.volume_check(), self.volume_capture(0.75, 0.5))
        self.assertTrue(any(p.startswith("volume 1: right gain 1.3333") for p in problems), problems)
        self.assertFalse(any("left" in p for p in problems), problems)

    def test_a_volume_entry_with_no_second_pass_fails(self):
        l, r = bc.audio_reference(self.A)
        problems, _ = bc.capture_problems(self.volume_check(), self.wav([0] * 700 + l + [0] * 90, [0] * 700 + r + [0] * 90))
        self.assertEqual(problems, ["volume 1: no click in the capture"])

    def test_the_click_of_a_quiet_pass_is_found_at_its_own_level(self):
        l, r = bc.audio_reference(self.A)
        q = [round(v * 0.09) for v in l[:300]]
        self.assertIsNone(bc.find_click([0] * 200 + q, [0] * 200 + q, 8))
        self.assertEqual(bc.find_click([0] * 200 + q, [0] * 200 + q, 8, (0.09, 0.09)), 440.0)

    def dump(self, *bursts):
        """An iris dump: one record a burst of (rate, left, right)."""
        return b"".join(b"\0" + struct.pack("<II", r, len(l)) + b"".join(struct.pack("<hh", x, y) for x, y in zip(l, rr))
                        for r, l, rr in bursts)

    def test_a_dump_gives_the_frames_played_at_the_rate_and_counts_the_rest(self):
        d = self.dump((44100, [1, 2], [3, 4]), (48000, [5, 6, 7], [8, 9, 10]), (48000, [11], [12]))
        self.assertEqual(bc.dump_frames(d, 48000), ([5, 6, 7, 11], [8, 9, 10, 12], 2))

    def exact(self, **kw):
        return dict(self.A, exact=True, **kw)

    def test_an_exact_capture_of_the_source_passes_the_exact_check(self):
        l, r = bc.audio_reference(self.A)
        cap = self.wav([0] * 700 + l + [0] * 90, [0] * 700 + r + [0] * 90)
        problems, report = bc.audio_problems(self.exact(), cap)
        self.assertEqual(problems, [])
        self.assertIn("exact: 12000 of 12000 source frames equal", report[-1])

    def test_one_wrong_sample_or_swapped_bytes_fail_the_exact_check_that_the_tolerances_let_by(self):
        l, r = bc.audio_reference(self.A)
        bad = list(l)
        bad[5000] += 1
        problems, _ = bc.audio_problems(self.exact(), self.wav([0] * 700 + bad, [0] * 700 + r))
        self.assertEqual(bc.audio_problems(self.A, self.wav([0] * 700 + bad, [0] * 700 + r))[0], [])
        self.assertTrue(any("1 source frames differ" in p and "frame 5000" in p for p in problems), problems)
        swap = lambda x: [v if i < 248 else ((v & 0xff) << 8 | (v >> 8) & 0xff) - (65536 if ((v & 0xff) << 8) & 0x8000 else 0) for i, v in enumerate(x)]
        problems, _ = bc.audio_problems(self.exact(), self.wav(swap(l), swap(r)))
        self.assertTrue(problems)

    def test_a_late_converter_is_not_exact(self):
        l, r = bc.audio_reference(self.A)
        cap = self.wav([0] * 700 + self.late(l, 0.25) + [0] * 90, [0] * 700 + self.late(r, 0.25) + [0] * 90)
        problems, _ = bc.audio_problems(self.exact(), cap)
        self.assertTrue(any(p.startswith("exact:") for p in problems), problems)


class BootPreflightTest(unittest.TestCase):
    def test_a_qemu_without_the_flash_doubleword_reading_stops_the_chain_check_before_it_builds(self):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "hals").mkdir()
            (d / "hals" / "ip27.dll").write_bytes(b"")
            for n in ("qemu", "payload", "installed"):
                (d / n).write_bytes(b"sn0.node%u.cpu%u.flash.reset.uncached%u")
            env = dict(PATH="/usr/bin:/bin", WORK=str(d / "w"), BUILD=str(d), NT_KITS=str(d), INSTALLED=str(d / "installed"),
                       QEMU=str(d / "qemu"), IP27PROM_PAYLOAD=str(d / "payload"))
            r = subprocess.run(["bash", str(HERE / "boot"), "origin200-prom-desktop"], env=env, capture_output=True, text=True)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("lacks QEMU an earlier change", r.stderr)


class InstallCheckTest(unittest.TestCase):
    DLL = "rad1.dll"
    D32 = {"wave": "mmdrv.dll", "midi": "mmdrv.dll", "aux": "mmdrv.dll", "wave1": "rad1.dll", "aux1": "rad1.dll", "mixer1": "rad1.dll"}
    FILES = {"rad1.sys", "rad1.dll", "kernel32.dll"}

    SVC = {"Type": (4, b"\1\0\0\0"), "Start": (4, b"\1\0\0\0")}

    def run_check(self, svc=SVC, d32=D32, files=FILES):
        return ic.check(svc, d32, files, "rad1", "rad1.sys", self.DLL)[1]

    def test_the_service_the_values_and_both_files_pass(self):
        self.assertEqual(self.run_check(), [])

    def test_hand_edited_names_pass_beside_a_stock_entry_of_the_same_type(self):
        d32 = dict(self.D32, wave="rad1.dll", aux="rad1.dll", mixer="rad1.dll", wave1="mmdrv.dll")
        self.assertEqual(self.run_check(d32=d32), [])

    def test_the_applets_trailing_space_on_later_types_passes(self):
        d32 = dict(self.D32, aux1="rad1.dll ", mixer1="rad1.dll ")
        self.assertEqual(self.run_check(d32=d32), [])

    def test_each_missing_item_fails_by_name(self):
        cases = [
            ("service", dict(svc=None), "no service key rad1"),
            ("user-mode type", dict(svc={"Type": (4, b"\2\0\0\0"), "Start": (4, b"\1\0\0\0")}), "not a kernel driver"),
            ("demand start", dict(svc={"Type": (4, b"\1\0\0\0"), "Start": (4, b"\3\0\0\0")}), "does not start by itself"),
            ("wave", dict(d32={k: v for k, v in self.D32.items() if k != "wave1"}), "no wave value names rad1.dll"),
            ("aux", dict(d32={k: v for k, v in self.D32.items() if k != "aux1"}), "no aux value names rad1.dll"),
            ("mixer", dict(d32={k: v for k, v in self.D32.items() if k != "mixer1"}), "no mixer value names rad1.dll"),
            ("kernel file", dict(files=self.FILES - {"rad1.sys"}), "rad1.sys is not in system32"),
            ("dll file", dict(files=self.FILES - {"rad1.dll"}), "rad1.dll is not in system32"),
        ]
        for name, kw, want in cases:
            with self.subTest(name):
                problems = self.run_check(**kw)
                self.assertTrue(any(want in p for p in problems), problems)

    def test_another_chips_dll_does_not_satisfy_the_check(self):
        d32 = {k: ("hal2.dll" if v == "rad1.dll" else v) for k, v in self.D32.items()}
        problems = self.run_check(d32=d32)
        self.assertEqual(len(problems), 3, problems)


class O2AudioInstallCheckTest(unittest.TestCase):
    TOML = HERE / "checks" / "o2-audio-install.toml"
    BOOT = (HERE / "boot").read_text()

    def test_the_check_file_parses_and_its_markers_compile(self):
        check = bc.tomllib.loads(self.TOML.read_text())
        self.assertEqual(check["name"], "o2-audio-install")
        for m in check["marker"]:
            re.compile(m["re"])
        self.assertIn("begin_logon", check)
        self.assertIn("audio", check)
        self.assertEqual({s["shot"] for s in check["screen"]}, {"logon-dialog", "desktop"})

    def test_the_script_is_accepted_and_ends_the_install_dialogs(self):
        with tempfile.TemporaryDirectory() as d:
            r = subprocess.run([sys.executable, "-I", str(HERE / "serialtest"), "seq", str(HERE / "o2-audio-install.script"), d, str(self.TOML)],
                               capture_output=True, text=True, env={"PATH": "/nonexistent"})  # CI has no uv
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("screendump", r.stdout)
        self.assertEqual(r.stdout.count("mm-devices.ppm"), 1)

    def test_boot_names_the_check_and_puts_the_driver_disk_on_the_o2_setup_disk(self):
        self.assertRegex(self.BOOT, r"(?m)^o2-audio-install\) port=ip32 desktop=1 audio=1 install=1")
        self.assertRegex(self.BOOT, r"(?m)^#\s+o2-audio-install ")
        self.assertIn("install_check maceaud maceaud.sys maceaud.dll", self.BOOT)
        self.assertIn("o2-audio-install) audio_install_disk maceaud; files=$audio_files ;;", self.BOOT)

    def test_the_o2_driver_names_satisfy_the_install_check(self):
        d32 = {"wave1": "maceaud.dll", "aux1": "maceaud.dll", "mixer1": "maceaud.dll"}
        svc = {"Type": (4, b"\1\0\0\0"), "Start": (4, b"\1\0\0\0")}
        self.assertEqual(ic.check(svc, d32, {"maceaud.sys", "maceaud.dll"}, "maceaud", "maceaud.sys", "maceaud.dll")[1], [])


class OriginAudioInstallCheckTest(unittest.TestCase):
    BOOT = (HERE / "boot").read_text()
    NAMES = ("origin200-audio-install", "origin2000-audio-install")

    def test_the_check_files_parse_and_carry_the_screens_and_signal_the_install_needs(self):
        for name in self.NAMES:
            with self.subTest(name):
                check = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
                self.assertEqual(check["name"], name)
                for m in check["marker"]:
                    re.compile(m["re"])
                self.assertIn("begin_logon", check)
                self.assertIn("audio", check)
                self.assertNotIn("volume", check)
                self.assertEqual({s["shot"] for s in check["screen"]}, {"logon-dialog", "desktop"})
                self.assertFalse([m for m in check["marker"] if "rad1:" in m["re"]], "the driver is not installed when the guest boots")

    def test_the_script_is_accepted_and_ends_the_install_dialogs(self):
        for name in self.NAMES:
            with self.subTest(name), tempfile.TemporaryDirectory() as d:
                r = subprocess.run([sys.executable, "-I", str(HERE / "serialtest"), "seq", str(HERE / "origin-audio-install.script"), d, str(HERE / "checks" / f"{name}.toml")],
                                   capture_output=True, text=True, env={"PATH": "/nonexistent"})
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual(r.stdout.count("mm-devices.ppm"), 1)

    def test_boot_puts_the_driver_disk_on_the_setup_disk_and_reads_the_install_back(self):
        self.assertIn("octane-audio-install|origin200-audio-install|origin2000-audio-install) audio_install_disk rad1; files=$audio_files ;;", self.BOOT)
        self.assertRegex(self.BOOT, r"origin200-audio\|origin200-audio-install\) port=ip27")
        self.assertRegex(self.BOOT, r"origin2000-audio\|origin2000-audio-install\) port=ip27")
        self.assertIn("origin200-audio-install|origin2000-audio-install) install=1 audio_script=origin-audio-install", self.BOOT)
        branch = self.BOOT[self.BOOT.index("elif [ $port = ip27 ]; then"):]
        self.assertIn("install_check rad1 rad1.sys rad1.dll", branch[:branch.index('elif [ "$serial" = net ]')])


class OriginSerialCheckTest(unittest.TestCase):
    BOOT = (HERE / "boot").read_text()

    def test_boot_puts_the_pattern_on_d_and_the_one_node_origin_2000_starts_its_batch_from_the_run_value(self):
        self.assertIn('origin200-serial) "$here/serialtest" pattern "$out" >/dev/null; files=/o/PAT.BIN ;;', self.BOOT)
        self.assertIn("""bench_batch "$out/BENCH.BAT" 'D:\\SERIAL.BAT'; batch=1; files="/o/PAT.BIN /o/SERIAL.BAT" ;;""", self.BOOT)

    def test_the_batch_the_run_value_starts_finds_com1_and_moves_the_pattern_both_ways(self):
        with tempfile.TemporaryDirectory() as d:
            r = subprocess.run([sys.executable, "-I", str(HERE / "serialtest"), "batch", d], capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)
            text = pathlib.Path(d, "SERIAL.BAT").read_text()
        for want in ("SERIALCOMM", r"copy d:\pat.bin %P%", r"copy %P% d:\rx9600.bin", r"fc /b d:\rx115200.bin d:\pat.bin>%P%"):
            self.assertIn(want, text)


class IndyAudioInstallCheckTest(unittest.TestCase):
    TOML = HERE / "checks" / "indy-audio-install.toml"
    SCRIPT = HERE / "indy-audio-install.script"
    BOOT = (HERE / "boot").read_text()

    def test_the_check_file_parses_and_its_markers_compile(self):
        check = bc.tomllib.loads(self.TOML.read_text())
        self.assertEqual(check["name"], "indy-audio-install")
        for m in check["marker"]:
            re.compile(m["re"])
        self.assertEqual({s["shot"] for s in check["screen"]}, {"logon-dialog", "desktop"})

    def test_every_script_line_is_a_monitor_command_the_launcher_runs(self):
        lines = [l for l in self.SCRIPT.read_text().splitlines() if l and not l.startswith("#")]
        ok = re.compile(r"(wait \d+|shot [a-z-]+|ps2 (esc|enter|type \S.*|key (ctrl|alt|tab) (down|up)))$")
        self.assertEqual([l for l in lines if not ok.match(l)], [])
        self.assertNotIn("\\", self.SCRIPT.read_text())
        self.assertEqual(sum(l == "shot mm-devices" for l in lines), 1)

    def test_boot_joins_the_script_into_monitor_commands_with_shots_in_the_run_directory(self):
        m = re.search(r'keys="\$keys;\$\((sed .*?indy-audio-install\.script"[^)]*)\)"', self.BOOT)
        self.assertIsNotNone(m)
        cmd = m[1].replace('$out', '/o').replace('"$here/', '"' + str(HERE) + '/')
        r = subprocess.run(["bash", "-c", cmd], capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        steps = r.stdout.strip().split(";")
        self.assertIn("shot /o/mm-devices.png", steps)
        self.assertIn("ps2 type d:/", steps)
        self.assertFalse([s for s in steps if s.startswith("#")])

    def test_boot_names_the_check_and_puts_the_driver_disk_on_the_indy_setup_disk(self):
        self.assertRegex(self.BOOT, r"(?m)^indy-audio-install\) port=ip22 .*install=1")
        self.assertRegex(self.BOOT, r"(?m)^#\s+indy-audio-install ")
        self.assertIn("install_check hal2 hal2.sys hal2.dll", self.BOOT)
        self.assertIn("indy-audio-install|indigo2-audio-install) audio_install_disk hal2; files=$audio_files ;;", self.BOOT)

    def test_the_hal2_names_satisfy_the_install_check(self):
        d32 = {"wave1": "hal2.dll", "aux1": "hal2.dll", "mixer1": "hal2.dll"}
        svc = {"Type": (4, b"\1\0\0\0"), "Start": (4, b"\1\0\0\0")}
        self.assertEqual(ic.check(svc, d32, {"hal2.sys", "hal2.dll"}, "hal2", "hal2.sys", "hal2.dll")[1], [])


class OriginReturnCheckTest(unittest.TestCase):
    LOG = b"""Option? 5
Sindows HAL (IP35): Bedrock 0x2c11006c, XBridge 0x2d002049 at widget 14, nasid 0, cpu A, Count 250016372 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).
2 System Processors [256 MB Memory] MultiProcessor Kernel
usbohci: ready
HAL: OSMODE irix: restarting in IRIX
HAL: return to IRIX: rewriting sector 0 from the stock copy
HAL: return to IRIX: sector 0 rewritten, big-endian, block kept; resetting the node
Option? 5
Sindows HAL (IP35): Bedrock 0x2c11006c, XBridge 0x2d002049 at widget 14, nasid 0, cpu A, Count 250016372 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).
2 System Processors [256 MB Memory] MultiProcessor Kernel
usbohci: controller at bus address 10100000
usbohci: ready
"""

    def setUp(self):
        self.check = bc.tomllib.loads((HERE / "checks" / "origin300-return.toml").read_text())
        self.markers = self.check["marker"]

    def problems(self, log):
        # the shim and stage lines the log above leaves out are not what is under test
        keep = [m for m in self.markers if not m["re"].startswith(("shim:", "entered from", "board "))]
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "log"
            p.write_bytes(log)
            return bc.verify(dict(name="t", marker=keep), p, {})

    def test_the_program_and_hal_lines_in_the_order_they_are_printed_pass(self):
        self.assertEqual(self.problems(self.LOG), [])

    TOOL = b"os_type was irix\r\nos_type set irix, status 00000000\r\nos_type reads back irix\r\nOSMODE set irix, status 00000000\r\nrestarting\r\n"

    def blob_problems(self, text):
        with tempfile.TemporaryDirectory() as d:
            p, b = pathlib.Path(d) / "log", pathlib.Path(d) / "ostype.log"
            p.write_bytes(self.LOG)
            b.write_bytes(text)
            return bc.verify(dict(name="t", marker=[], blob=self.check["blob"]), p, {}, {"ostype": b})

    def test_the_tools_log_with_both_variables_set_and_read_back_passes(self):
        self.assertEqual(self.blob_problems(self.TOOL), [])
        self.assertEqual(self.blob_problems(self.TOOL.replace(b"was irix", b"was nt")), [])

    def test_a_log_that_is_missing_a_set_or_read_back_as_nt_fails(self):
        for bad in (self.TOOL.replace(b"status 00000000\r\nos_type reads", b"status c000000d\r\nos_type reads"),
                    self.TOOL.replace(b"reads back irix", b"reads back nt"),
                    self.TOOL.replace(b"OSMODE set irix, status 00000000\r\n", b""),
                    self.TOOL.replace(b"restarting\r\n", b""), b""):
            self.assertTrue(self.blob_problems(bad), bad)

    def test_a_second_boot_that_ran_the_tool_again_fails(self):
        self.assertTrue(self.blob_problems(self.TOOL + b"os_type was irix\r\n"))

    def test_no_boot_time_program_stands_in_for_autochk(self):
        self.assertNotIn("OSMODE:", "".join(m["re"] for m in self.markers))

    def test_the_screens_are_origin300_prom_desktops(self):
        base = bc.tomllib.loads((HERE / "checks" / "origin300-prom-desktop.toml").read_text())
        same = lambda c: [x for x in c["screen"] if x["shot"] != "next-tip"]
        self.assertEqual(same(self.check), same(base))
        for k in ("proof", "begin_logon", "proof_dismiss"):
            self.assertEqual(self.check[k], base[k], k)

    def test_the_next_tip_is_the_second_one_because_the_first_boots_logon_showed_the_first(self):
        base = bc.tomllib.loads((HERE / "checks" / "origin300-prom-desktop.toml").read_text())
        tip = lambda c: next(x for x in c["screen"] if x["shot"] == "next-tip")
        self.assertEqual(tip(self.check)["crop"], tip(base)["crop"])
        self.assertNotEqual(tip(self.check)["sha256"], tip(base)["sha256"])

    def test_the_prelude_goes_back_to_the_menu_a_third_time(self):
        boot = (HERE / "boot").read_text()
        self.assertIn("origin300-return) check=origin300-prom-desktop; return_check=1", boot)
        self.assertIn('expect:Option?#3;send:5;sleep:3;send:boot -f $commit"', boot)

    def test_the_first_boot_logs_on_so_the_run_value_runs_and_the_tool_replaces_no_stock_file(self):
        boot = (HERE / "boot").read_text()
        self.assertIn('prelude="$prelude;gate:$(gate begin-logon);key:ctrl-alt-delete;gate:$(gate logon-dialog);key:ret;', boot)
        self.assertNotIn("RUN_EXE", boot)
        self.assertNotIn("AUTOCHK=/o/os", boot)


def nv_checksum(img):
    """The Origin PROM's table checksum, written out here on its own: 8 bits, seed 0xa5, XOR each byte from 0x0e up to 0x7fd1
    except 0x4bc and 0x46f, rotating left one bit after every position (skipped ones too)."""
    c = 0xa5
    for p in range(0x0e, 0x7fd1):
        if p not in (0x4bc, 0x46f):
            c ^= img[p]
        c = ((c << 1) | (c >> 7)) & 0xff
    return c


class NvramTest(unittest.TestCase):
    def table(self, os_type=0, rev=4):
        img = bytearray(0x8000)
        img[0x0e] = rev
        img[0x7c00] = os_type
        img[0x4bc] = nv_checksum(img)
        return bytes(img)

    def problems(self, img, want="irix"):
        return bc.nvram_problems(img, want)[0]

    def test_a_valid_table_with_the_byte_at_the_wanted_mode_passes(self):
        self.assertEqual(self.problems(self.table(0), "irix"), [])
        self.assertEqual(self.problems(self.table(1), "nt"), [])

    def test_the_report_names_the_byte_and_both_checksums(self):
        report = "\n".join(bc.nvram_problems(self.table(1), "nt")[1])
        self.assertIn("os_type byte at 0x7c00 = 1 (nt)", report)
        self.assertIn(f"stored {nv_checksum(self.table(1)):#04x}, the table's rule gives {nv_checksum(self.table(1)):#04x}", report)

    def test_the_other_mode_fails(self):
        self.assertEqual(len(self.problems(self.table(1), "irix")), 1)
        self.assertEqual(len(self.problems(self.table(0), "nt")), 1)

    def test_a_byte_changed_without_the_checksum_fails(self):
        img = bytearray(self.table(0))
        img[0x7c00] = 1
        self.assertTrue(any("checksum" in p for p in self.problems(bytes(img), "nt")))

    def test_a_wrong_revision_or_a_short_image_fails(self):
        self.assertTrue(any("revision" in p for p in self.problems(self.table(0, rev=3))))
        self.assertTrue(self.problems(self.table(0)[:0x7000]))

    def test_the_byte_and_checksum_are_the_only_bytes_a_mode_change_moves(self):
        a, b = self.table(0), self.table(1)
        self.assertEqual([i for i in range(0x8000) if a[i] != b[i]], [0x4bc, 0x7c00])

    def test_a_seed_is_a_valid_table_at_the_given_mode_and_keeps_the_rest(self):
        base = bytearray(0x8000)
        base[0x3883] = 1
        base[0x100] = 0x55
        seeded = bc.nvram_seed(bytes(base), "nt")
        self.assertEqual(self.problems(seeded, "nt"), [])
        self.assertEqual((seeded[0x3883], seeded[0x100]), (1, 0x55))
        self.assertEqual(seeded[0x4bc], nv_checksum(seeded))


    def test_a_bare_seed_sets_the_byte_only_and_leaves_the_table_for_the_firmware_to_start(self):
        seeded = bc.nvram_seed(bytes(0x8000), "nt", valid=False)
        self.assertEqual([i for i in range(0x8000) if seeded[i]], [0x7c00])
        self.assertTrue(self.problems(seeded, "nt"))


class RAD4SceneBenchRunTest(unittest.TestCase):
    NAMES = ("origin200-gdi-scene", "origin2000-rad4-gdi-scene")

    def problems(self, name, note):
        check = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
        with tempfile.TemporaryDirectory() as d:
            b = pathlib.Path(d) / "benchrun.log"
            b.write_bytes(note)
            log = pathlib.Path(d) / "log"
            log.write_bytes(b"")
            return bc.verify(dict(name="t", marker=[], blob=check["blob"]), log, {}, {"benchrun": b})

    def test_a_batch_that_the_run_value_started_passes_and_one_that_never_ran_fails_on_its_own_line(self):
        for name in self.NAMES:
            self.assertEqual(self.problems(name, b"started\r\nreturned\r\n"), [], name)
            self.assertEqual(self.problems(name, b"started\r\n"), [], "the program may still be drawing when the run ends")
            self.assertTrue(self.problems(name, b""), name)

    def test_boot_keeps_the_disk_and_reads_the_note_for_both_checks(self):
        boot = (HERE / "boot").read_text()
        self.assertIn("origin200-gdi-scene|origin2000-rad4-gdi-scene)\n        bench_run=1; export DISK_SNAPSHOT=off", boot)
        self.assertIn("--blob benchrun=$out/benchrun.log", boot)
        self.assertIn("'echo started>>D:\\BENCHRUN.LOG'", boot)


class OsTypeCheckTest(unittest.TestCase):
    # os_type.exe's log on D:, the evidence of both checks
    TOOL = (b"os_type was nt\r\nos_type set irix, status 00000000\r\nos_type reads back irix\r\nrestarting\r\n"
            b"os_type is irix\r\n")
    BANNERS_200 = b"Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).\n" * 2
    BANNERS = (b"board Origin 300 (IP35), CPU R14000, RAM 256 MiB\n"
               b"Sindows HAL (IP35): Bedrock 0x2c11006c, XBridge 0x2d002049 at widget 14, nasid 0, cpu A, Count 250016372 Hz\n"
               + b"Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).\n" * 2)

    def problems(self, name, log, blob=None):
        check = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
        keep = [m for m in check["marker"] if not m["re"].startswith(("board ", "Sindows", "OrigiNT"))]
        with tempfile.TemporaryDirectory() as d:
            p, b = pathlib.Path(d) / "log", pathlib.Path(d) / "ostype.log"
            p.write_bytes(log)
            b.write_bytes(blob or b"")
            return bc.verify(dict(name="t", marker=keep, blob=check.get("blob", [])), p, {}, {"ostype": b} if blob is not None else {})

    def test_the_origin_200_tool_reads_nt_sets_irix_and_reads_irix_after_the_restart(self):
        self.assertEqual(self.problems("origin200-os-type", self.BANNERS_200, self.TOOL), [])

    def test_an_origin_200_start_that_reads_irix_a_second_logon_that_reads_nt_or_one_boot_fails(self):
        name = "origin200-os-type"
        for bad in (self.TOOL.replace(b"was nt", b"was irix"), self.TOOL.replace(b"is irix", b"is nt"), self.TOOL.replace(b"status 00000000", b"status c000000d"),
                    self.TOOL.replace(b"os_type is irix\r\n", b""), b""):
            self.assertTrue(self.problems(name, self.BANNERS_200, bad), bad)
        self.assertTrue(self.problems(name, self.BANNERS_200.rsplit(b"Microsoft", 1)[0], self.TOOL))

    def test_no_boot_time_program_stands_in_for_autochk_in_either_check(self):
        for name in ("origin200-os-type", "origin300-os-type"):
            check = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
            self.assertNotIn("OSMODE:", "".join(m["re"] for m in check["marker"]), name)

    def test_the_origin_300_tool_reads_nt_sets_irix_and_reads_irix_after_the_restart(self):
        self.assertEqual(self.problems("origin300-os-type", self.BANNERS, self.TOOL), [])

    def test_an_origin_300_start_that_reads_irix_a_second_logon_that_reads_nt_or_one_boot_fails(self):
        name = "origin300-os-type"
        for bad in (self.TOOL.replace(b"was nt", b"was irix"), self.TOOL.replace(b"is irix", b"is nt"), self.TOOL.replace(b"status 00000000", b"status c000000d"),
                    self.TOOL.replace(b"os_type is irix\r\n", b""), b""):
            self.assertTrue(self.problems(name, self.BANNERS, bad), bad)
        self.assertTrue(self.problems(name, self.BANNERS.rsplit(b"Microsoft", 1)[0], self.TOOL))

    def test_the_checks_are_wired_to_their_machines_and_origin_200_ends_on_the_second_boot(self):
        boot = (HERE / "boot").read_text()
        self.assertIn("origin300-os-type) check=origin300-desktop; os_type_check=1; ostype_log=1", boot)
        self.assertIn("origin200-os-type) check=origin200-desktop; os_type_check=1; ostype_log=1", boot)
        self.assertNotIn("DEVARC_UNTIL_LOG='OSMODE", boot)
        self.assertIn('"$here/bootcheck" nvram "$out/stores/nvram0.raw" --os-type irix', boot)

    def test_the_origin_200_check_shoots_both_boots_logon_dialogs_and_has_time_for_two_boots(self):
        # a run stopped short once left no screen to say which boot it had reached
        boot = (HERE / "boot").read_text()
        block = boot.split('if [ -n "$os_type_check" ]; then\n    # the Run value starts', 1)[1].split("fi\n", 1)[0]
        self.assertIn("--shot logon-dialog=$out/logon-dialog.ppm --shot logon-dialog-2=$out/logon-dialog-2.ppm", block)
        self.assertIn("secs=${SECS:-3000}", block)
        load = lambda n: bc.tomllib.loads((HERE / "checks" / f"{n}.toml").read_text())
        want = [s for s in load("origin200-desktop")["screen"] if s["shot"] == "logon-dialog"][0]
        got = {s["shot"]: s for s in load("origin200-os-type")["screen"]}
        for shot in ("logon-dialog", "logon-dialog-2"):
            self.assertEqual((got[shot]["crop"], got[shot]["sha256"]), (want["crop"], want["sha256"]))

    def test_the_origin_and_onyx2_checks_keep_the_ram_of_a_bug_check_except_the_ones_that_raise_one(self):
        boot = (HERE / "boot").read_text()
        line = [l for l in boot.splitlines() if "DEVARC_STOP_DUMP" in l and l.startswith("origin200*")]
        self.assertEqual(len(line), 1)
        self.assertIn('[ -n "$dump_check" ] ||', line[0])
        self.assertIn("*-stop) ;;", line[0])
        self.assertIn('DEVARC_STOP_DUMP="$out/stop-ram.raw"', line[0])

    def test_the_origin_300_checks_run_the_tool_from_a_run_value_and_replace_no_stock_file(self):
        boot = (HERE / "boot").read_text()
        self.assertIn('if [ -n "$os_type_check" ]; then ostype_batch "$out/BENCH.BAT" \'irix /y\' \'\'; else ostype_batch "$out/BENCH.BAT" \'irix /y /stage\'; fi', boot)
        self.assertNotIn("RUN_EXE", boot)
        self.assertNotIn("AUTOCHK=/o/os", boot)
        self.assertIn("--blob ostype=", boot)

    def test_the_origin_200_check_runs_the_tool_from_the_bench_inf_with_keys_for_both_logons_and_keeps_the_disk(self):
        boot = (HERE / "boot").read_text()
        self.assertIn('ostype_batch "$out/BENCH.BAT" \'irix /y\' \'\'', boot)
        self.assertIn('cp "$BUILD/tests/os_type.exe" "$out/"; files=/o/os_type.exe', boot)
        self.assertIn("bench_put ${batch:+/o/BENCH.BAT} $files", boot)
        self.assertNotIn("osmode.exe", boot)
        self.assertNotIn("autochk.exe=", boot)
        self.assertIn('keys="$keys|154@$(gate begin-logon):sendkey ctrl-alt-delete|156@$(gate logon-dialog):sendkey ret"', boot)
        self.assertIn("gate_toml=origin200-desktop", boot)
        self.assertIn("export DISK_SNAPSHOT=off", boot)

    def test_neither_check_needs_an_installed_disk_and_each_boots_its_setup_disk(self):
        text = (HERE / "boot").read_text()
        self.assertNotIn("INSTALLED:?", text)
        self.assertIn("origin300-desktop) want=origin300-setup ;;", text)


class IndyRestartCheckTest(unittest.TestCase):
    LOG = (b"ENVTEST: NTENVTEST absent (query c0000100, privilege 00000000)\r\nENVTEST: set NTENVTEST=shoji-1 status 00000000\r\n"
           b"ENVTEST: read back NTENVTEST=shoji-1\r\nENVTEST: NTENVTEST=shoji-1\r\n")
    BOOT = (HERE / "boot").read_text()

    def problems(self, data):
        check = bc.tomllib.loads((HERE / "checks" / "indy-restart.toml").read_text())
        with tempfile.TemporaryDirectory() as d:
            log, f = pathlib.Path(d) / "log", pathlib.Path(d) / "b"
            log.write_bytes(b"")
            f.write_bytes(data)
            return bc.verify(dict(name="t", blob=check["blob"]), log, {}, {"envtest": f})

    def test_absent_set_read_back_and_set_after_the_restart_pass(self):
        self.assertEqual(self.problems(self.LOG), [])

    def test_a_failed_set_a_second_logon_that_finds_nothing_or_no_file_fails(self):
        self.assertTrue(self.problems(self.LOG.replace(b"status 00000000", b"status c000000d")))
        self.assertTrue(self.problems(self.LOG.replace(b"privilege 00000000", b"privilege c0000061")), "a refused privilege")
        self.assertTrue(self.problems(self.LOG.rsplit(b"ENVTEST:", 1)[0]), "no second boot's line")
        self.assertTrue(self.problems(self.LOG.replace(b"ENVTEST: NTENVTEST=shoji-1", b"ENVTEST: NTENVTEST absent (query c0000100, privilege 00000000)")))
        self.assertTrue(self.problems(b"File not found - ::/ENVTEST.LOG\n"))

    def test_boot_starts_the_win32_program_from_a_run_value_and_replaces_no_stock_file(self):
        self.assertIn("indy-restart|indigo2-restart) bench='envtest.exe >>D:\\ENVTEST.LOG' ;;", self.BOOT)
        self.assertNotIn("ENVTEST.BAT", self.BOOT)
        self.assertNotIn("AUTOCHK=", self.BOOT)
        self.assertNotIn("tests/autochk.exe", self.BOOT)

    def test_the_run_keeps_the_disk_and_boot_reads_the_log_back(self):
        self.assertIn("--blob envtest=$out/envtest.log", self.BOOT)
        self.assertIn("export DEVARC_KEEP_DISK=1", self.BOOT)
        self.assertIn("::/ENVTEST.LOG", self.BOOT)

    def test_the_program_is_a_win32_console_program_and_nothing_names_a_native_one(self):
        build = (HERE / "envtest" / "build.sh").read_text()
        self.assertIn("-subsystem:console", build)
        self.assertNotIn("native", build)
        self.assertNotIn("NtProcessStartup", build)
        self.assertNotIn("osmode", (HERE / "envtest" / "Cargo.toml").read_text())


class BenchWiringTest(unittest.TestCase):
    """The Setup checks' disks carry the bench INF, and the checks that run a program put it and BENCH.BAT on D: with no registry edit."""
    BOOT = (HERE / "boot").read_text()

    def test_every_prepare_call_asks_for_the_bench_tree(self):
        calls = re.findall(r'"\$repo/tools/ntsetup/prepare" "\$out/media"', self.BOOT)
        self.assertGreaterEqual(len(calls), 3)
        self.assertEqual(self.BOOT.count("BENCH=1 NT_CD="), len(calls))

    def test_the_bench_inf_is_one_of_the_files_the_setup_disks_key_hashes(self):
        self.assertIn("probecheck,bench/bench.inf}", self.BOOT)

    def test_the_batch_file_runs_the_program_by_its_path_on_d(self):
        self.assertIn('bench_batch "$out/BENCH.BAT" "D:\\\\${bench}"', self.BOOT)
        func = re.search(r"^bench_batch\(\) .*$", self.BOOT, re.M).group(0)
        with tempfile.TemporaryDirectory() as d:
            f = pathlib.Path(d, "BENCH.BAT")
            r = subprocess.run(["bash", "-c", func + '\nbench_batch "$1" "D:\\\\stopdesk.exe"', "x", str(f)], capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertEqual(f.read_bytes(), b"@echo off\r\nD:\\stopdesk.exe\r\n")

    def test_the_dump_and_profile_checks_start_from_bench_bat_and_no_hive_is_edited(self):
        self.assertIn('bench_put ${batch:+/o/BENCH.BAT} $files', self.BOOT)
        self.assertNotIn("exedisk", self.BOOT)
        self.assertFalse((HERE / "exedisk").exists())

    def test_the_dump_check_asks_for_a_setup_disk_made_with_the_crash_dump_inf(self):
        self.assertIn("origin200-dump) check=origin200-desktop; dump_check=1; export SETUP_CRASHDUMP=1 ;;", self.BOOT)
        self.assertIn("CRASHDUMP=${SETUP_CRASHDUMP:-}", self.BOOT)
        self.assertIn("tools/ntsetup/bench/dumpon.inf", self.BOOT)

    def test_bench_put_copies_to_the_root_of_d_without_touching_a_hive(self):
        body = re.search(r"^bench_put\(\) \{\n.*?^\}\n", self.BOOT, re.S | re.M).group(0)
        self.assertIn("mcopy -o", body)
        self.assertIn("::/", body)
        self.assertNotIn("hive", body)


class OriginDumpCheckTest(unittest.TestCase):
    HEAD = b"""Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).
1 System Processor [128 MB Memory]
ioc3kbd: ready
"""
    DUMP = HEAD + b"""STOP: c000021a {Fatal System Error}
Beginning dump of physical memory
Dumping physical memory to disk:   100
Physical memory dump complete.
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).
1 System Processor [128 MB Memory]
"""
    def problems(self, name, log):
        check = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
        keep = [m for m in check["marker"] if not m["re"].startswith(("board ", "OrigiNT"))]
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "log"
            p.write_bytes(log)
            return bc.verify(dict(name="t", marker=keep), p, {})

    def test_the_dump_check_wants_the_dump_to_finish_and_a_second_boot(self):
        self.assertEqual(self.problems("origin200-dump", self.DUMP), [])
        self.assertTrue(self.problems("origin200-dump", self.DUMP.replace(b"Physical memory dump complete.", b"")))
        self.assertTrue(self.problems("origin200-dump", self.DUMP.rsplit(b"Microsoft", 1)[0]), "no second boot")

    def test_boot_wires_it_to_origin200_desktop_and_needs_no_installed_disk(self):
        text = (HERE / "boot").read_text()
        self.assertIn("origin200-dump) check=origin200-desktop; dump_check=1", text)
        self.assertNotIn("INSTALLED:?", text)

    def test_the_dump_run_keeps_the_disk_and_boot_reads_the_dump_back(self):
        text = (HERE / "boot").read_text()
        self.assertIn("dump-dir=$out/dump-dir.txt", text)
        self.assertIn("dump-head=$out/dump-head.bin", text)
        self.assertIn("DISK_SNAPSHOT=off", text)


class OriginProfileCheckTest(unittest.TestCase):
    FILE = b"""PROFTEST: create status 00000000\r
PROFTEST: start status 00000000\r
PROFTEST: stop status 00000000\r
PROFTEST: hits 1999\r
PROFTEST: no hits after stop\r
PROFTEST: done\r
"""

    def problems(self, data):
        check = bc.tomllib.loads((HERE / "checks" / "origin200-profile.toml").read_text())
        with tempfile.TemporaryDirectory() as d:
            log, f = pathlib.Path(d) / "log", pathlib.Path(d) / "b"
            log.write_bytes(b"")
            f.write_bytes(data)
            return bc.verify(dict(name="t", blob=check["blob"]), log, {}, {"proftest": f})

    def test_hits_and_none_after_the_stop_pass(self):
        self.assertEqual(self.problems(self.FILE), [])

    def test_no_hits_a_failed_create_hits_after_the_stop_or_no_file_fail(self):
        self.assertTrue(self.problems(self.FILE.replace(b"hits 1999", b"hits 0")))
        self.assertTrue(self.problems(self.FILE.replace(b"hits 1999", b"hits 999")), "1 ms intervals over two seconds give about 2000")
        self.assertEqual(self.problems(self.FILE.replace(b"hits 1999", b"hits 1000")), [])
        self.assertTrue(self.problems(self.FILE.replace(b"create status 00000000", b"create status c0000022")))
        self.assertTrue(self.problems(self.FILE.replace(b"no hits after stop", b"hits after stop")))
        self.assertTrue(self.problems(b"File not found - ::/proftest.txt\n"))

    def test_boot_starts_the_program_from_the_run_key_and_waits_for_its_bar(self):
        text = (HERE / "boot").read_text()
        self.assertIn("origin200-profile) check=origin200-desktop; profile_check=1", text)
        self.assertIn("bench=proftest.exe", text)
        self.assertNotIn("autochk.exe=/o/proftest.exe", text)
        self.assertIn("--blob proftest=$out/proftest.txt", text)
        self.assertNotIn("INSTALLED:?", text)


class TezroTwoPicTest(unittest.TestCase):
    def setUp(self):
        self.check = bc.tomllib.loads((HERE / "checks" / "tezro-two-pic-desktop.toml").read_text())
        self.res = [m["re"] for m in self.check["marker"]]

    def test_every_marker_compiles_and_the_second_pics_lines_are_in_the_stages_order(self):
        for r in self.res:
            bc.re.compile(r)
        at = {k: next(i for i, r in enumerate(self.res) if k in r) for k in ("PIC head 1:", "PIC head 2:", "PIC head 3:", "PIC at widget 15", "second PIC at widget 11", "device 1:")}
        self.assertEqual(sorted(at.values()), list(at.values()))

    def test_the_stages_lines_for_two_pics_pass_and_one_pic_fails(self):
        two = (b"PIC head 0: id 0x3d102049, PCI, bus speed code 0, little-endian\nPIC head 1: id 0x3d112049, PCI, bus speed code 0, little-endian\n"
               b"PIC head 2: id 0x3d102049, PCI, bus speed code 0, little-endian\nPIC head 3: id 0x3d112049, PCI, bus speed code 0, little-endian\n"
               b"PIC at widget 15, Bedrock at widget 0xa (read from its widget control register), IOC4 console at 0xc3600380\nsecond PIC at widget 11: PCI buses 2 and 3\n"
               b"PIC head 0 device 1: 10a9:100a class 0b4000\n")
        pics = {"name": "t", "marker": [m for m in self.check["marker"] if bc.re.match(r"(PIC head [0-3]:|PIC at widget|second PIC|PIC head 0 device 1:)", m["re"])]}
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "log"
            p.write_bytes(two)
            self.assertEqual(bc.verify(pics, p, {}), [])
            p.write_bytes(two.replace(b"second PIC at widget 11: PCI buses 2 and 3\n", b""))
            self.assertEqual(len(bc.verify(pics, p, {})), 1)

    def test_the_boot_script_starts_the_two_pic_topology_with_the_vga_on_widget_15_head_1(self):
        boot = (HERE / "boot").read_text()
        self.assertIn("tezro-two-pic-desktop|tezro-audio) machine=tezro,topology=tezro-ip53,nodes=1 smp=4 mem=4G vgabus=pic-pic-xio-f-head-1.0", boot)
        self.assertIn("#          tezro-two-pic-desktop (", boot)

    def test_each_marker_is_the_one_processor_tezros_or_a_string_the_source_prints(self):
        base = {m["re"] for m in bc.tomllib.loads((HERE / "checks" / "tezro-prom-desktop.toml").read_text())["marker"]}
        repo = HERE.parent.parent
        # marker regex prefix -> (file, the format string or constant the line comes from)
        cited = {
            "PIC head 2:": ("devarc/src/ip53.rs", '"PIC head {}: id {:#010x}, {}, bus speed code {}, little-endian\\n"'),
            "PIC head 3:": ("devarc/src/ip53.rs", '"PIC head {}: id {:#010x}, {}, bus speed code {}, little-endian\\n"'),
            "second PIC at widget 11": ("devarc/src/ip53.rs", '"second PIC at widget {}: PCI buses 2 and 3\\n"'),
            "PCI2050 at head 0 device 2": ("devarc/src/ip53.rs", '"PCI2050 at head 0 device {}, bus {} device {}: {:04x}:{:04x}\\n"'),
            # version 7 (a second PIC and the bridge) is 25 words with the HAL's: 100 bytes
            "class 0 type 0 key 0 flags 0x0 cfg 100": ("devarc/src/ip35.rs", "fn platform_config(slots: u32, io_slots: u32) -> ([u8; 100], usize)"),
        }
        for m in self.check["marker"]:
            r = m["re"]
            if r in base:
                continue
            hit = [v for k, v in cited.items() if r.startswith(k)]
            self.assertEqual(len(hit), 1, f"marker not in tezro-prom-desktop and not cited: {r}")
            self.assertIn(hit[0][1], (repo / hit[0][0]).read_text(), r)
        # the 88 bytes are the six header words, version 6's thirteen and the HAL's three
        self.assertIn("pub const WORDS_2: usize = 13;", (repo / "crates/pic/src/block.rs").read_text())
        self.assertIn("pub const SECOND_WIDGET: u8 = 11;", (repo / "crates/pic/src/lib.rs").read_text())
        self.assertEqual(4 * (6 + 13 + 3), 88)

    def test_the_screens_are_the_one_processor_tezros(self):
        base = bc.tomllib.loads((HERE / "checks" / "tezro-prom-desktop.toml").read_text())
        for k in ("screen", "proof", "begin_logon", "proof_dismiss"):
            self.assertEqual(self.check[k], base[k], k)

class PicBedrockLineTest(unittest.TestCase):
    FORMAT = '"PIC at widget {}, Bedrock at widget {:#x} (read from its widget control register), IOC4 console at {:#x}\\n"'

    def test_the_format_is_the_stages_and_every_checks_marker_matches_what_it_prints(self):
        self.assertIn(self.FORMAT, (HERE.parent.parent / "devarc/src/ip53.rs").read_text())
        found = 0
        for path in sorted((HERE / "checks").glob("*.toml")):
            for m in bc.tomllib.loads(path.read_text()).get("marker", []):
                if not m["re"].startswith("PIC at widget 15,"):
                    continue
                found += 1
                for widget in ("0xa", "0xb", "0xc"):
                    line = f"PIC at widget 15, Bedrock at widget {widget} (read from its widget control register), IOC4 console at 0xc3600380"
                    self.assertTrue(bc.re.search(m["re"], line), f"{path.name}: {widget}")
                self.assertFalse(bc.re.search(m["re"], "PIC at widget 15, Bedrock at widget 0xa (assumed), IOC4 console at 0xc3600380"), path.name)
        self.assertEqual(found, 15)


class Onyx350VgaTest(unittest.TestCase):
    def test_the_vga_is_in_head_1_since_qemus_usb_card_has_head_0s_device_2(self):
        boot = (HERE / "boot").read_text()
        self.assertIn("onyx350-prom-desktop|onyx350-usb|onyx350-net|onyx350-serial) machine=onyx350,topology=onyx350-ip53,nodes=1 smp=4 mem=8G vgabus=pic-pic-head-1.0", boot)
        res = [m["re"] for m in bc.tomllib.loads((HERE / "checks" / "onyx350-prom-desktop.toml").read_text())["marker"]]
        self.assertIn("PIC head 1 device 2: 1234:1111 class 030000", res)


class Origin2000AudioBus1Test(unittest.TestCase):
    BOOT = (HERE / "boot").read_text()

    def fixture(self, check):
        start = self.BOOT.index("o2k_rad4km=")
        end = self.BOOT.index('*) echo "boot: unknown check')
        script = f'check={check}; out=/o; secs=1\n' + self.BOOT[start:end] + 'esac\necho "$machine|$qemu_extra|$audio_global|${audio:-}"'
        return subprocess.run(["bash", "-c", script], capture_output=True, text=True, check=True).stdout.strip().split("|")

    def test_the_card_sits_in_the_carrier_and_the_baseio_has_no_mediaio(self):
        machine, extra, audio_global, audio = self.fixture("origin2000-audio-bus1")
        self.assertNotIn("baseio-preset", machine)
        self.assertIn("sgi-rad1-pci,bus=io2.0,addr=1", extra)
        self.assertIn("sgi-ioc3,bus=io2.0,addr=2,subsystem-id=0xffff", extra)
        self.assertEqual((audio_global, audio), ("sgi-rad1-pci.aes-audiodev=snd0", "1"))
        self.assertIn("baseio-preset=io6g", self.fixture("origin2000-audio")[0])

    def test_with_no_environment_the_check_stops_at_the_unset_variables(self):
        r = subprocess.run(["bash", str(HERE / "boot"), "origin2000-audio-bus1"], env=dict(PATH="/usr/bin:/bin"), capture_output=True, text=True)
        self.assertEqual(r.returncode, 1, r.stderr)
        self.assertIn("WORK", r.stderr)
        self.assertNotIn("unknown check", r.stderr)

    def test_the_markers_expect_the_rad1_on_bus_1_and_keep_the_audio_and_screens_of_the_mediaio_check(self):
        check = bc.tomllib.loads((HERE / "checks" / "origin2000-audio-bus1.toml").read_text())
        base = bc.tomllib.loads((HERE / "checks" / "origin2000-audio.toml").read_text())
        res = [m["re"] for m in check["marker"]]
        for r in res:
            re.compile(r)
        self.assertEqual(res.count("rad1: RAD1 on PCI bus 00000001"), 1)
        self.assertIn("rad1: PCI revision 000000d0", res)
        self.assertFalse([r for r in res if r.startswith("PCI slot 7")])
        for k in ("audio", "screen", "begin_logon", "volume"):
            self.assertEqual(check[k], base[k], k)

    def seq(self, script, toml="origin2000-audio-bus1"):
        with tempfile.TemporaryDirectory() as d:
            r = subprocess.run([sys.executable, "-I", str(HERE / "serialtest"), "seq", str(HERE / script), d, str(HERE / "checks" / f"{toml}.toml")],
                               capture_output=True, text=True, env={"PATH": "/nonexistent"})
        self.assertEqual(r.returncode, 0, r.stderr)
        return [s.split(":", 1)[1].replace(d, "OUT") for s in r.stdout.strip().split("|")]

    def test_the_add_in_ioc3_is_made_the_keyboard_before_the_first_key(self):
        # sendkey goes to the first PS/2 keyboard QEMU has: the RAD4-KM's, earlier on the command line, unless the add-in's controller is activated
        extra = self.fixture("origin2000-audio-bus1")[1]
        ident = re.search(r"-device sgi-ioc3,\S*\bid=(\w+)", extra).group(1)
        cmds = self.seq("origin2000-audio-bus1.script")
        want = f"qom-set /machine/peripheral/{ident}/kbc activate-keyboard true"
        self.assertEqual(cmds.count(want), 1, cmds[:3])
        self.assertLess(cmds.index(want), next(i for i, c in enumerate(cmds) if c.startswith("sendkey")))

    def test_the_bus1_script_plays_the_mediaio_checks_steps_after_its_own(self):
        cmds = self.seq("origin2000-audio-bus1.script")
        base = self.seq("origin2000-audio.script", "origin2000-audio")
        self.assertEqual(cmds[1:], base)
        self.assertFalse([c for c in base if c.startswith("qom-set")])
        self.assertRegex(self.BOOT, r"(?m)^origin2000-audio-bus1\).*\n.* audio_script=origin2000-audio-bus1 ")


class RecordTest(unittest.TestCase):
    R = dict(rate=48000, seconds=1.0, left_hz=1000, right_hz=2000, amplitude=16384, record_rate=22050, min_frames=2000, skip=500,
             gain=[0.95, 1.05], residual_max=0.02, tone_share=0.999)

    def sine(self, hz, amp, phase, n=4000, rate=22050):
        return [round(amp * math.sin(2 * math.pi * hz * i / rate + phase)) for i in range(n)]

    def wav(self, l, r, rate=22050):
        return bc.wav_bytes(l, r, rate)

    def test_the_reference_is_a_whole_number_of_cycles_of_each_channel(self):
        l, r = bc.record_reference(self.R)
        self.assertEqual(len(l), 48000)
        self.assertEqual((l[12], r[6]), (16384, 16384))
        self.assertEqual((l[0], r[0], l[24], r[12]), (0, 0, 0, 0))

    def test_a_recording_of_the_tones_at_any_phase_passes(self):
        for phase in (0.0, 1.3, 4.0):
            problems, report = bc.record_problems(self.R, self.wav(self.sine(1000, 16384, phase), self.sine(2000, 16384, phase + 0.5)))
            self.assertEqual(problems, [], (phase, report))

    def test_a_recording_at_half_the_level_fails_the_gain(self):
        problems, _ = bc.record_problems(self.R, self.wav(self.sine(1000, 8192, 0), self.sine(2000, 16384, 0)))
        self.assertEqual(len(problems), 1)
        self.assertIn("left gain 0.5000", problems[0])

    def test_swapped_channels_fail_the_share(self):
        problems, _ = bc.record_problems(self.R, self.wav(self.sine(2000, 16384, 0), self.sine(1000, 16384, 0)))
        self.assertTrue(any("left carries 1000 Hz" in p for p in problems), problems)

    def test_silence_a_wrong_rate_and_a_short_recording_fail(self):
        problems, _ = bc.record_problems(self.R, self.wav([0] * 4000, [0] * 4000))
        self.assertTrue(any("residual" in p for p in problems), problems)
        problems, _ = bc.record_problems(self.R, self.wav(self.sine(1000, 16384, 0), self.sine(2000, 16384, 0), rate=44100))
        self.assertTrue(any("recording rate 44100" in p for p in problems), problems)
        problems, _ = bc.record_problems(self.R, self.wav(self.sine(1000, 16384, 0, 1000), self.sine(2000, 16384, 0, 1000)))
        self.assertEqual(problems, ["1000 frames recorded, want at least 2000"])

    def test_noise_over_the_residual_bound_fails(self):
        noisy = [v + (4000 if i % 7 == 0 else -600) for i, v in enumerate(self.sine(1000, 16384, 0))]
        problems, _ = bc.record_problems(self.R, self.wav(noisy, self.sine(2000, 16384, 0)))
        self.assertTrue(any("left residual" in p for p in problems), problems)


class Origin350MpTest(unittest.TestCase):
    BOOT = (HERE / "boot").read_text()

    def test_the_kernel_is_the_one_the_setup_disk_installed_not_a_boot_option(self):
        self.assertNotIn("KERNEL_MP", self.BOOT)
        self.assertIn("origin350-mp-prom-desktop) want=origin350-setup ;;", self.BOOT)

    def test_both_origin350_checks_run_four_processors_with_the_desktop_flow(self):
        self.assertIn("smp=4 mem=2G", self.BOOT)
        for name in ("origin350-prom-desktop", "origin350-mp-prom-desktop"):
            self.assertRegex(self.BOOT, rf"(?m)^case \$check in origin350-prom-stage\|[^\n]*\|{name}\|")
            self.assertIn(f"[ $check = {name} ]", self.BOOT)

    def test_the_check_file_parses_and_asks_for_the_two_processors_a_workstation_install_runs(self):
        check = bc.tomllib.loads((HERE / "checks" / "origin350-mp-prom-desktop.toml").read_text())
        res = [m["re"] for m in check["marker"]]
        for r in res:
            re.compile(r)
        # NT 4.0 Workstation runs two processors (the install's RegisteredProcessors and LicensedProcessors are 2), however many the stage lists
        self.assertIn(r"2 System Processors \[[^]]*\] MultiProcessor Kernel", res)
        self.assertNotIn(r"4 System Processors \[[^]]*\] MultiProcessor Kernel", res)
        self.assertEqual(sum("class 1 type 1 key" in r for r in res), 4)
        self.assertNotIn(r"1 System Processor \[", res)
        self.assertEqual({s["shot"] for s in check["screen"]}, {"logon-dialog", "desktop"})
        self.assertIn("to record at the first passing run", check["about"].lower())

    def test_the_server_check_asks_for_four_processors_and_boots_the_server_install(self):
        check = bc.tomllib.loads((HERE / "checks" / "origin350-mp-prom-desktop-server.toml").read_text())
        res = [m["re"] for m in check["marker"]]
        self.assertIn(r"4 System Processors \[[^]]*\] MultiProcessor Kernel", res)
        self.assertNotIn(r"2 System Processors \[[^]]*\] MultiProcessor Kernel", res)
        self.assertRegex(self.BOOT, r"(?m)^case \$check in origin350-prom-stage\|[^\n]*\|origin350-mp-prom-desktop-server\|")
        self.assertIn("origin350-mp-prom-desktop-server) want=origin350-server-setup ;;", self.BOOT)
        self.assertNotIn("INSTALLED_SERVER", self.BOOT)

    def test_the_server_setup_check_installs_from_the_server_cd(self):
        self.assertRegex(self.BOOT, r"origin300-server-setup\) echo \"\$NT_KITS/[^\"]*NTSVR40C\.iso\"")
        check = bc.tomllib.loads((HERE / "checks" / "origin300-server-setup.toml").read_text())
        for m in check["marker"]:
            re.compile(m["re"])
        self.assertIn("PerServer", (HERE / ".." / ".." / "ip35" / "setup-server" / "winnt.sif").read_text())

    SERVER_ORIGINS = ["origin200-server-setup", "origin2000-server-setup", "origin2000-mp2-server-setup", "rad4-server-setup", "origin2000-rad4km-server-setup",
                      "origin2000-rad4km-mp2-server-setup", "origin200-server-desktop", "origin2000-server-desktop", "origin2000-mp4-server-desktop",
                      "origin2000-3node-server-desktop", "origin2000-4node-server-desktop"]

    def test_the_origin_200_and_2000_server_checks_are_wired_to_the_server_cd(self):
        self.assertRegex(self.BOOT, r"origin200-server-setup\|origin2000-server-setup\|origin2000-mp2-server-setup\) echo \"\$NT_KITS/[^\"]*NTSVR40C\.iso\"")
        self.assertRegex(self.BOOT, r"rad4-server-setup\|origin2000-rad4km-server-setup\|origin2000-rad4km-mp2-server-setup\) echo \"\$NT_KITS/[^\"]*NTSVR40C\.iso\"")
        for name in self.SERVER_ORIGINS:
            check = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
            self.assertEqual(check["run"], f"tools/bootcheck/boot {name}")
            self.assertIn(name, self.BOOT)
            for m in check["marker"]:
                re.compile(m["re"])
        for src in ("setup-server", "setup-vga-server", "setup-mp-server", "setup-rad4-server", "setup-rad4km-server", "setup-rad4km-mp-server"):
            self.assertIn("SERVERNT", (HERE / ".." / ".." / "ip27" / src / "winnt.sif").read_text())

    def test_each_server_setup_check_builds_its_oem_tree_from_the_directory_it_installs_from(self):
        # setup_dir() feeds mkoem and setup_src() names the answer files; the default branch is the Workstation tree
        funcs = "\n".join(re.search(rf"^{f}\(\) \{{.*?^\}}", self.BOOT, re.S | re.M).group(0) for f in ("setup_dir", "setup_src"))
        for name, src in (("origin200-server-setup", "ip27/setup-server"), ("origin2000-server-setup", "ip27/setup-vga-server"),
                          ("origin2000-mp2-server-setup", "ip27/setup-mp-server"), ("rad4-server-setup", "ip27/setup-rad4-server"),
                          ("origin2000-rad4km-server-setup", "ip27/setup-rad4km-server"), ("origin2000-rad4km-mp2-server-setup", "ip27/setup-rad4km-mp-server"),
                          ("origin2000-rad4km-setup", "ip27/setup-rad4km"), ("origin2000-rad4km-mp2-setup", "ip27/setup-rad4km-mp"), ("origin2000-impact-setup", "ip27/setup-impact")):
            out = subprocess.run(["bash", "-c", f'repo=/r\n{funcs}\nsetup_dir "$1"; setup_src "$1"', "bash", name],
                                 capture_output=True, text=True, check=True).stdout.split()
            self.assertEqual(out, [f"/r/{src}", src], name)

    def test_the_four_processor_origin_2000_server_check_expects_four(self):
        res = [m["re"] for m in bc.tomllib.loads((HERE / "checks" / "origin2000-mp4-server-desktop.toml").read_text())["marker"]]
        self.assertIn(r"4 System Processors \[[^]]*\] MultiProcessor Kernel", res)
        self.assertNotIn(r"2 System Processors \[[^]]*\] MultiProcessor Kernel", res)

    def test_the_three_and_four_node_checks_expect_every_node_numbered_and_every_processor_started(self):
        for nodes in (3, 4):
            res = [m["re"] for m in bc.tomllib.loads((HERE / "checks" / f"origin2000-{nodes}node-server-desktop.toml").read_text())["marker"]]
            for k in range(1, nodes):
                self.assertIn(f"Hub on the other node numbered {k}", res)
                self.assertIn(rf"OrigiNT HAL \(IP27\): processor {k} started on node {k}, cpu A", res)
            self.assertIn(rf"{nodes} System Processors \[[^]]*\] MultiProcessor Kernel", res)

    def test_the_three_and_four_node_profiles_fit_one_processor_to_each_node(self):
        for nodes, mem in ((3, "384M"), (4, "512M")):
            m = re.search(rf"(?m)^origin2000-{nodes}node-server-desktop\) .*\n  machine=origin2000,topology=origin2000-deskside,nodes={nodes},[^\n]* mp=1 smp={nodes} mem={mem} ;;", self.BOOT)
            self.assertIsNotNone(m, nodes)


class PromVariantTest(unittest.TestCase):
    def variant(self, **env):
        # a stub toolchain records the variant the first firmware build gets, then fails so nothing else runs
        with tempfile.TemporaryDirectory() as d:
            repo = pathlib.Path(d, "repo")
            (repo / "ip32" / "toolchain").mkdir(parents=True)
            (repo / "ip32" / "toolchain" / "build.sh").write_text('echo "$SHOJI_VARIANT" >> "$SEEN"; exit 1\n')
            out = pathlib.Path(d, "out")
            out.mkdir()
            run = subprocess.run(["bash", "-c", f'repo={repo} out={out} PROM_UNPACK={d}; . {HERE}/o2prom-image.sh; o2prom_image'],
                                 env={"PATH": "/usr/bin:/bin", "SEEN": str(out / "seen"), **env}, capture_output=True, text=True)
            seen = out / "seen"
            return run, seen.read_text().split() if seen.exists() else []

    def test_the_proof_variant_reaches_the_firmware_build(self):
        self.assertEqual(self.variant(PROM_VARIANT="proof")[1], ["proof"])

    def test_the_default_stays_ship(self):
        self.assertEqual(self.variant()[1], ["ship"])

    def test_an_unknown_variant_is_refused_before_any_build(self):
        run, seen = self.variant(PROM_VARIANT="art")
        self.assertEqual((run.returncode, seen), (2, []))


class SetupDirTest(unittest.TestCase):
    BOOT = (HERE / "boot").read_text()
    REPO = HERE.parent.parent

    def setup_dir(self, check):
        fn = re.search(r"(?ms)^setup_dir\(\) \{.*?^\}$", self.BOOT).group(0)
        return subprocess.run(["sh", "-c", f'repo=/r; {fn}; setup_dir {check}'], capture_output=True, text=True, check=True).stdout.strip()

    def test_origin200_setup_reads_the_vga_answer_file(self):
        self.assertEqual(self.setup_dir("origin200-setup"), "/r/ip27/setup")
        sif = (self.REPO / "ip27/setup/winnt.sif").read_text()
        oem = (self.REPO / "ip27/setup/txtsetup.oem").read_text()
        self.assertNotIn("[DisplayDrivers]", sif)
        self.assertIn("XResolution = 800", sif)
        self.assertNotIn("[Display]", oem)

    def test_rad4_setup_reads_the_rad4_set_and_the_two_sets_differ(self):
        self.assertEqual(self.setup_dir("rad4-setup"), "/r/ip27/setup-rad4")
        def digest(d):
            return hashlib.sha256(b"".join((self.REPO / d / f).read_bytes() for f in ("txtsetup.oem", "winnt.sif"))).hexdigest()
        self.assertNotEqual(digest("ip27/setup"), digest("ip27/setup-rad4"))
        self.assertIn("rad4.sys", (self.REPO / "ip27/setup-rad4/txtsetup.oem").read_text())

    def test_the_microsoft_display_dll_is_never_shipped_under_another_name(self):
        oem = (self.REPO / "ip27/setup-rad4/txtsetup.oem").read_text()
        self.assertRegex(oem, r"(?m)^dll = d1, rad4disp\.dll$")
        self.assertIn('InstalledDisplayDrivers, REG_MULTI_SZ, "rad4disp"', oem)
        self.assertNotIn("framebuf", oem)
        self.assertNotIn("RAD4.DLL", (self.REPO / "ip27/setup-rad4/manifest.toml").read_text())
        self.assertNotRegex(self.BOOT, r"cp\s+framebuf\.dll")

    def test_rad4_setup_gates_on_the_three_setup_screens(self):
        check = bc.tomllib.loads((HERE / "checks/rad4-setup.toml").read_text())
        self.assertEqual(check["run"], "tools/bootcheck/boot rad4-setup")
        self.assertEqual([s["shot"] for s in check["screen"]], ["install-done", "logon-dialog", "desktop"])
        self.assertRegex(self.BOOT, r"(?m)^  rad4-setup\) card=\"-device psitech-rad4,addr=5\"")

    def test_the_origin_2000_checks_keep_their_own_sets(self):
        self.assertEqual(self.setup_dir("origin2000-setup"), "/r/ip27/setup-vga")
        self.assertEqual(self.setup_dir("origin2000-mp2-setup"), "/r/ip27/setup-mp")


class SerialtestTest(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.TemporaryDirectory()
        self.p = pathlib.Path(self.d.name)

    def tearDown(self):
        self.d.cleanup()


    def test_pattern_files(self):
        subprocess.run([sys.executable, "-I", str(HERE / "serialtest"), "pattern", str(self.p)], check=True, capture_output=True)
        pat = (self.p / "PAT.BIN").read_bytes()
        self.assertEqual(len(pat), 4096)
        self.assertNotEqual(pat, pat[::-1])
        self.assertFalse(re.search(rb"rxready", pat))
        z = (self.p / "PATZ_64K.BIN").read_bytes()
        self.assertEqual((len(z), z[:4096], z[4096]), (65536, pat, 0x1a))

    def test_peer_pads_only_while_the_guest_is_still_reading_so_nothing_is_left_in_flight(self):
        # the guest reads slowly, takes `need` bytes (the stand-in for copy's buffer), then echoes the file back; the old
        # one-shot 64 KiB send left tens of thousands of bytes to arrive during the next round
        pat, need = st.pattern(), 3000
        (self.p / "PATZ_64K.BIN").write_bytes(pat + b"\x1a" + b"x" * (65536 - len(pat) - 1))
        srv = socket.socket(socket.AF_UNIX)
        srv.bind(str(self.p / "b.sock"))
        srv.listen(1)
        got = []

        def guest():
            c, _ = srv.accept()
            c.settimeout(20)
            for mark in (b"rxreadya\r\n", b"rxreadyb\r\n"):
                c.sendall(mark)
                buf = b""
                while len(buf) < len(pat) + 1 + need:
                    buf += c.recv(8)
                    time.sleep(0.001)
                c.sendall(pat)
                c.settimeout(1.0)
                try:
                    while True:
                        more = c.recv(65536)
                        if not more:
                            break
                        buf += more
                except socket.timeout:
                    pass
                c.settimeout(20)
                got.append(buf)
            c.close()

        t = threading.Thread(target=guest)
        t.start()
        st.peer(self.p, 12, delay=0.2)
        t.join()
        for g in got:
            self.assertEqual(g[:len(pat) + 1], pat + b"\x1a")
            self.assertEqual(set(g[len(pat) + 1:]), {ord("x")})
            self.assertLessEqual(len(g), len(pat) + 1 + need + 64)
        rx = (self.p / "b.rx").read_bytes()
        self.assertEqual(rx, (b"rxreadya\r\n" + pat) + (b"rxreadyb\r\n" + pat))


class Origin2000SerialTest(unittest.TestCase):
    BOOT = (HERE / "boot").read_text()

    def toml(self, name):
        return tomllib.loads((CHECKS / f"{name}.toml").read_text())

    def fixture(self, check):
        start = self.BOOT.index("o2k_rad4km=")
        end = self.BOOT.index('*) echo "boot: unknown check')
        script = f'check={check}; out=/o; secs=1\n' + self.BOOT[start:end] + 'esac\necho "$machine|$qemu_extra|${serial:-}|$secs"'
        return subprocess.run(["bash", "-c", script], capture_output=True, text=True, check=True).stdout.strip().split("|")

    def test_the_machine_is_the_one_node_origin_2000_with_the_peer_on_port_b(self):
        machine, extra, serial, secs = self.fixture("origin2000-serial")
        self.assertIn("origin2000,", machine)
        self.assertIn("baseio-preset=io6g", machine)
        self.assertEqual(serial, "peer")
        self.assertEqual(self.fixture("origin200-serial")[2], "1")

    def test_the_check_file_has_the_two_rounds_each_way_and_the_logon_screens_of_the_setup_disk(self):
        c, e = self.toml("origin2000-serial"), self.toml("origin2000-setup")
        for m in c["marker"]:
            re.compile(m["re"])
        self.assertEqual([m["re"] for m in c["marker"]][1:], [m["re"] for m in self.toml("origin200-serial")["marker"]])
        pat = [x for x in c["blob"] if x.get("length") == 4096]
        self.assertEqual(len(pat), 4)
        self.assertEqual({x["sha256"] for x in pat}, {hashlib.sha256(st.pattern()).hexdigest()})
        # the disk is origin2000-setup's, so its logon, desktop and Begin Logon screens are that check's
        for k in ("logon-dialog", "desktop"):
            self.assertEqual([g for g in c["screen"] if g["shot"] == k], [g for g in e["screen"] if g["shot"] == k], k)
        self.assertEqual(c["begin_logon"], e["begin_logon"])

    def test_the_batch_file_runs_what_origin_350_types_and_every_wait_follows_a_read(self):
        lines = st.batch().decode().split("\r\n")[:-1]
        self.assertEqual(lines[0], "@echo off")
        self.assertEqual([l for l in lines if l.startswith("echo rxready")],
                         [r"echo rxreadya>com1&copy com1 d:\rx9600.bin", r"echo rxreadyb>com1&copy com1 d:\rx115200.bin"])
        text = st.script("/o", CHECKS / "origin350-serial.toml", CHECKS / "origin350-prom-desktop.toml")
        for l in lines[1:-1]:
            if not l.startswith("ping"):
                self.assertIn("type " + l, text)
        # the last padding bytes must arrive before the next round opens the port, and fc runs after both
        pings = [i for i, l in enumerate(lines) if l.startswith("ping -n 250")]
        self.assertEqual(len(pings), 2)
        self.assertLess(pings[1], next(i for i, l in enumerate(lines) if l.startswith("fc ")))

    def test_the_batch_script_waits_for_the_desktop_then_shoots_the_window_and_the_end(self):
        text = st.batchscript("/o", CHECKS / "origin2000-serial.toml")
        steps = text.split("|")
        desk = next(g for g in self.toml("origin2000-serial")["screen"] if g["shot"] == "desktop")
        self.assertEqual(steps[0], "gate " + "+".join(str(n) for n in desk["crop"]) + "+" + desk["sha256"] + " 900")
        self.assertEqual([x for x in steps if x.startswith("shot")], ["shot /o/cmd.ppm", "shot /o/done.ppm"])
        self.assertFalse([x for x in steps if x.split(" ")[0] in ("key", "type")])

    def test_the_serial_run_goes_through_the_peer_and_gates_not_fixed_times(self):
        start = self.BOOT.index('elif [ "$serial" = peer ]; then')
        branch = self.BOOT[start:self.BOOT.index('elif [ -n "$serial" ]; then', start)]
        self.assertIn('serialtest" peer', branch)
        for var, env, gates in (("shots", "DEVARC_SHOTS", ("logon-dialog", "desktop")), ("keys", "DEVARC_INPUT", ("begin-logon", "logon-dialog"))):
            line = next(l for l in branch.splitlines() if l.strip().startswith(var + "="))
            for g in gates:
                self.assertIn(f"$(gate {g})", line, var)
            self.assertIn(f"{env}=${var}", branch)


class O2SerialTest(unittest.TestCase):
    BOOT = (HERE / "boot").read_text()

    def toml(self, name):
        return tomllib.loads((CHECKS / f"{name}.toml").read_text())

    def branch(self):
        start = self.BOOT.index("elif [ $check = o2-serial ]; then")
        return self.BOOT[start:self.BOOT.index("elif [ $check = o2-audio ]", start)]

    def test_the_check_file_has_two_rounds_each_way_and_the_screens_of_the_o2_desktop(self):
        c, a = self.toml("o2-serial"), self.toml("o2-audio")
        for m in c["marker"]:
            re.compile(m["re"])
        self.assertFalse([m for m in c["marker"] if "maceser:" in m["re"]])
        pat = [x for x in c["blob"] if x.get("length") == 4096]
        self.assertEqual(len(pat), 4)
        self.assertEqual({x["sha256"] for x in pat}, {hashlib.sha256(st.pattern()).hexdigest()})
        self.assertEqual(c["begin_logon"], a["begin_logon"])
        self.assertEqual([x for x in c["screen"] if x["shot"] != "batch-done"], a["screen"])
        self.assertEqual([x["shot"] for x in c["screen"]][-1], "batch-done")

    def test_the_runs_that_boot_macenet_use_icount(self):
        # the HAL reads eaddr by one-wire bit-banging, which QEMU's part judges in virtual time: without -icount macenet fails to start
        for tail in ("net.pcap ${BOOT_QEMU_EXTRA--icount shift=3,sleep=off}\"", "serial_update_parameters ${BOOT_QEMU_EXTRA--icount shift=3,sleep=off}\"",
                     "drive=d0 ${BOOT_QEMU_EXTRA--icount shift=3,sleep=off}\" \\\n    python3 \"$repo/devarc/run-qemu.py\" o2"):
            self.assertIn(tail, self.BOOT)

    def test_the_trace_pattern_needs_the_load_loopback_and_both_modes_twice(self):
        (rx,) = [x["re"] for x in self.toml("o2-serial")["blob"] if x["name"] == "trace"]
        line = lambda b: f"serial_update_parameters baudrate={b} parity='N' data=8 stop=1\n"
        good = line(9600) + line(115200)
        self.assertTrue(re.search(rx, good * 3))
        self.assertFalse(re.search(rx, good * 2))
        self.assertFalse(re.search(rx, line(9600) * 6))

    def test_maceser_replaces_serial_sys_and_the_serial_service_stays_on(self):
        self.assertIn("o2-serial) port=ip32 serial=peer ;;", self.BOOT)
        self.assertNotIn("maceser.sys", "".join(l for l in self.BOOT.splitlines(True) if not l.lstrip().startswith("#")))
        self.assertRegex(self.BOOT, r"\{ \[ \$check = o2-audio \] \|\| \[ \$check = o2-audio-install \] \|\| \[ \$check = o2-serial \] \|\| \[ \$check = o2-net \]; \} && \[ -n \"\$\{PROM_UNPACK:-\}\" \] && stage=prom")

    def test_the_serial_and_net_checks_boot_the_o2_setup_disk_and_are_not_refused(self):
        start = self.BOOT.index("ip22_ip32_setup_for() {")
        fn = self.BOOT[start:self.BOOT.index("\n}\n", start)]
        self.assertIn("o2-desktop|o2-prom-desktop|o2-audio-install|o2-gdi-scene-8|o2-stop|o2-net|o2-serial) want=o2-setup ;;", fn)
        self.assertNotRegex(fn, r"(?m)^\s+o2-(net|serial)\) why=")
        self.assertIn('o2-serial) "$here/serialtest" pattern "$out" >/dev/null; "$here/serialtest" batch "$out"', self.BOOT)

    def test_maceser_stays_off_the_hal_console_because_serial_loads_after_win32(self):
        # a HalDisplayString once a video driver owns the display makes the HAL take the screen back: the logon never shows
        drivers = HERE.parent.parent / "drivers"
        build = (drivers / "maceser" / "build.sh").read_text()
        self.assertNotIn("HalDisplayString", build)
        self.assertRegex(build, r"(?m)^NT=(.*,)?DbgPrint(,.*)?$")
        self.assertIn("const SCREEN: bool = false;", (drivers / "maceser" / "src" / "lib.rs").read_text())
        for chip in ("ioc3ser", "ioc4ser"):
            self.assertIn("const SCREEN: bool = true;", (drivers / chip / "src" / "lib.rs").read_text(), chip)

    def test_the_batch_ends_green_and_the_run_waits_for_that_screen_not_a_time(self):
        self.assertIn("color 2f", self.BOOT)
        b = self.branch()
        self.assertIn('DEVARC_SERIAL_B=chardev:sb', b)
        self.assertIn('serialtest" peer', b)
        self.assertIn("gate $(gate batch-done) $secs", b)
        for var, env, gates in (("shots", "DEVARC_SHOTS", ("logon-dialog", "desktop")), ("keys", "DEVARC_INPUT", ("begin-logon", "logon-dialog"))):
            line = next(l for l in b.splitlines() if l.strip().startswith(var + "="))
            for g in gates:
                self.assertIn(f"$(gate {g})", line, var)
            self.assertIn(f"{env}=${var}", b)

    def test_the_script_prefix_serialtest_gives_is_the_one_the_run_cuts_the_wait_from(self):
        text = st.batchscript("/o", CHECKS / "o2-serial.toml")
        cut = re.sub(r"\|wait [^|]*\|shot [^|]*$", "", text)
        self.assertEqual(cut.split("|")[-1], "shot /o/cmd.ppm")
        self.assertTrue(cut.startswith("gate 0+997+58+27+"))


class StageBuildTest(unittest.TestCase):
    def test_every_driver_boot_copies_from_the_build_is_staged(self):
        # a driver missing here stops its check at the first cp, after the stage-build that was meant to prepare it
        boot, stage = (HERE / "boot").read_text(), (HERE / "stage-build").read_text()
        names = set(re.findall(r"\$BUILD/drivers/([A-Za-z0-9_.-]+)", boot))
        self.assertEqual(sorted(n for n in names if n not in stage), [])


class Origin350SerialTest(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.TemporaryDirectory()
        self.p = pathlib.Path(self.d.name)

    def tearDown(self):
        self.d.cleanup()

    def toml(self, name):
        return tomllib.loads((CHECKS / f"{name}.toml").read_text())

    def test_pattern_matches_the_check_files_hash(self):
        # the hash is of the 4096-byte pattern, not of the padded file the host sends: copy stops at the Ctrl-Z
        blobs = [b for b in self.toml("origin350-serial")["blob"] if b.get("length") == 4096]
        self.assertEqual(len(blobs), 4)
        for b in blobs:
            self.assertEqual(b["sha256"], hashlib.sha256(st.pattern()).hexdigest())

    def test_script_gates_exist_in_both_check_files(self):
        serial, desktop = self.toml("origin350-serial"), self.toml("origin350-prom-desktop")
        text = st.script("/o", CHECKS / "origin350-serial.toml", CHECKS / "origin350-prom-desktop.toml")
        crop = lambda g: "+".join(str(n) for n in g["crop"]) + "+" + g["sha256"]
        have = {crop(g) for t in (serial, desktop) for k in ("screen", "proof") for g in t.get(k, [])}
        gates = [s.split(" ")[1] for s in text.split("|") if s.startswith("gate ")]
        self.assertEqual(len(gates), 3)
        for g in gates:
            self.assertIn(g, have)
        desk = next(g for g in desktop["screen"] if g["shot"] == "desktop")
        self.assertEqual(gates[0], crop(desk))
        self.assertEqual(crop(next(g for g in serial["screen"] if g["shot"] == "desktop")), crop(desk))

    def test_script_steps_run_and_type_keys_the_monitor_knows(self):
        text = st.script("/o", CHECKS / "origin350-serial.toml", CHECKS / "origin350-prom-desktop.toml")
        src = (HERE.parent.parent / "devarc" / "run-qemu.py").read_text()
        names = next(ast.literal_eval(n.value) for n in ast.walk(ast.parse(src))
                     if isinstance(n, ast.Assign) and getattr(n.targets[0], "id", "") == "NAMES")
        shots = []
        for step in text.split("|"):
            verb, _, arg = step.partition(" ")
            self.assertIn(verb, ("gate", "key", "type", "shot", "wait", "label"), step)
            if verb == "type":
                for c in arg:
                    self.assertTrue(c in names or c.isalnum() and c.islower() or c.isdigit(), f"{c!r} in {step!r}")
            if verb == "shot":
                shots.append(arg)
        self.assertEqual(shots, ["/o/cmd.ppm", "/o/done.ppm"])
        for want in (r"copy d:\pat.bin com1", r"echo rxreadya>com1&copy com1 d:\rx9600.bin", r"echo rxreadyb>com1&copy com1 d:\rx115200.bin"):
            self.assertIn("type " + want, text)
        # fc and dir print what NT words them, so nothing of a fixed length may follow them in the capture
        self.assertLess(text.index(r"type copy d:\rx115200.bin com1"), text.index("type fc /b"))

    def blobs(self, fc="FC: no differences encountered\r\n\r\n"):
        pat = st.pattern()
        fc9 = f"Comparing files D:\\RX9600.BIN and D:\\PAT.BIN\r\n{fc}".encode()
        fc115 = fc9.replace(b"RX9600", b"RX115200")
        dirlist = (b" Volume in drive D\r\n\r\n04/01/96  12:00p  4,096 rx115200.bin\r\n04/01/96  12:00p  4,096 rx9600.bin\r\n")
        com1 = pat + pat + b"rxreadya\r\n" + pat + b"rxreadyb\r\n" + pat + fc9 + fc115 + dirlist
        trace = "".join(f"serial_write [0x00] <- 0x{d:02x}\nserial_update_parameters baudrate={b} parity='N' data=8 stop=1\n"
                        for d, b in ((0xd9, 9600), (0x12, 115740)))
        (self.p / "b.rx").write_bytes(com1)
        (self.p / "trace.txt").write_text(trace)
        return {"com1": self.p / "b.rx", "trace": self.p / "trace.txt"}

    def test_check_files_parse_and_a_good_capture_passes(self):
        self.toml("origin350-net")
        serial = self.toml("origin350-serial")
        for m in serial["marker"] + serial["blob"]:
            re.compile(m.get("re", ""))
        (self.p / "serial.log").write_bytes(b"")
        problems = bc.verify({"blob": serial["blob"]}, self.p / "serial.log", {}, self.blobs())
        self.assertEqual(problems, [])

    def test_a_short_or_swapped_capture_fails(self):
        serial = self.toml("origin350-serial")
        (self.p / "serial.log").write_bytes(b"")
        blobs = self.blobs()
        blobs["com1"].write_bytes(blobs["com1"].read_bytes()[:12000])
        self.assertTrue(bc.verify({"blob": serial["blob"]}, self.p / "serial.log", {}, blobs))

    def test_boot_dispatches_both_checks(self):
        boot = (HERE / "boot").read_text()
        case = next(l for l in boot.splitlines() if l.startswith("case $check in origin350-prom-stage"))
        for c in ("origin350-net", "origin350-serial"):
            self.assertIn(c, case)
        self.assertIn("bench_put /o/PAT.BIN", boot)
        readme = (HERE / "README.md").read_text()
        for c in ("origin350-net", "origin350-serial"):
            self.assertIn(f"| `{c}` |", readme)


class SetupDiskTest(unittest.TestCase):
    """`boot`'s setup_disk, run against a copy of the files its key reads, a `boot` that only records its calls and a stand-in for the container step."""
    CHECK, DIR = "indy-setup", "ip22"
    ANSWERS = ["ip22/setup/txtsetup.oem", "ip22/setup/winnt.sif", "ip22/setup/manifest.toml"]
    TOOLS = ["tools/ntsetup/prepare", "tools/ntsetup/mkoem", "tools/ntsetup/mktxtsetup", "tools/ntsetup/sifedit.py", "tools/ntsetup/mkdisk.sh", "tools/ntsetup/mkiso.sh",
             "tools/ntsetup/mklocalsrc.sh", "tools/ntsetup/checkdisplay", "tools/ntsetup/checkinstall", "tools/ntsetup/probecheck", "tools/ntsetup/bench/bench.inf", "devarc/src/main.rs"]
    TOML = "tools/bootcheck/checks/indy-setup.toml"
    NOT_INPUTS = ({"BOOT_QEMU_EXTRA": "-icount shift=4"}, {"STAGE_FEATURES": ",park-delay"})
    FUNCS = ("setup_src", "setup_cd", "cd_hash", "setup_profile", "setup_default_hal", "setup_build_file", "setup_inputs", "setup_emulator", "setup_inspect", "setup_disk")

    @property
    def INPUTS(self):
        return self.ANSWERS + self.TOOLS

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = pathlib.Path(tmp.name)
        for f in self.INPUTS + [self.TOML]:
            self.put(f, f)
        self.put("devarc/Cargo.toml", "[features]\nip22 = []\nip27 = []\nip35 = []\no2 = []\no2prom = []\nnewport = []\norigin2000 = []\n[dependencies]\n")
        self.put(self.ANSWERS[2], "# no build files\n")
        # the real record and verify tools: the cache's own rules are what these tests exercise
        (self.root / "tools/ntsetup").mkdir(parents=True, exist_ok=True)
        shutil.copy(HERE.parent / "ntsetup/setupcache", self.root / "tools/ntsetup/setupcache")
        here = self.root / "tools/bootcheck"
        (here / "boot").write_text('#!/bin/sh\necho "$@" >>"$WORK/runs.log"\n[ -z "${FAIL:-}" ] || exit 1\n'
                                   'echo "${BOOTCHECK_PROVENANCE:-unset}" >>"$WORK/provenance.log"\n'
                                   'mkdir -p "$WORK/boot/$1/media"; printf "disk made with %s" "$2" >"$WORK/boot/$1/media/disk.raw"\n')
        (here / "boot").chmod(0o755)
        self.put("ftp.zx.net.nz/Media/Microsoft/NTWKS40A.iso", "a CD", base="kits")
        self.put("ftp.zx.net.nz/Media/Microsoft/NTSVR40C.iso", "a Server CD", base="kits")
        text = (HERE / "boot").read_text()
        self.funcs = "".join(re.search(rf"^{name}\(\) \{{\n.*?^\}}\n", text, re.S | re.M).group(0) for name in self.FUNCS)
        # the container step needs mtools and a disk image: the stand-in writes what it would have read (INSPECT=fail: two failed assertions, none: no result)
        self.funcs += ('setup_inspect() { mkdir -p "$2"; case ${INSPECT:-pass} in\n'
                       '  pass) echo \'{"assertions": 4, "failed": 0}\' >"$2/checkinstall.json"; echo "setup log of $1" >"$2/setuplog.txt" ;;\n'
                       '  fail) echo \'{"assertions": 4, "failed": 2}\' >"$2/checkinstall.json" ;; esac; }\n')

    def put(self, name, text, base="."):
        p = self.root / base / name
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)

    def setup_disk(self, *args, check=None, hal="hal.dll", **env):
        check = check or self.CHECK
        script = f'set -eu\nrepo=$ROOT here=$ROOT/tools/bootcheck\n{self.funcs}\nsetup_disk {" ".join(args)} {check} {hal}'
        e = {**os.environ, "ROOT": str(self.root), "WORK": str(self.root / "work"), "NT_KITS": str(self.root / "kits"), "BUILD": str(self.root / "build"), **env}
        (self.root / "work").mkdir(exist_ok=True)
        return subprocess.run(["bash", "-c", script], env=e, capture_output=True, text=True)

    def runs(self):
        log = self.root / "work/runs.log"
        return log.read_text().splitlines() if log.exists() else []

    def disks(self):
        return sorted((self.root / "work/setup-disks").glob(f"{self.CHECK}-????????????????"))

    def prov(self, disk=None):
        return tomllib.loads(((disk or self.disks()[0]) / "provenance.toml").read_text())

    def test_the_setup_check_runs_once_and_its_disk_is_kept(self):
        a = self.setup_disk(hal="hal-one.dll")
        self.assertEqual(a.returncode, 0, a.stderr)
        disk = pathlib.Path(a.stdout.strip())
        self.assertRegex(str(disk), rf"/work/setup-disks/{self.CHECK}-[0-9a-f]{{16}}/disk\.raw$")
        self.assertEqual(disk.read_text(), "disk made with hal-one.dll")
        b = self.setup_disk(hal="hal-one.dll")
        self.assertEqual(b.stdout, a.stdout)
        self.assertIn("kept", b.stderr)
        self.assertEqual(self.runs(), [f"{self.CHECK} hal-one.dll"])

    def test_each_input_of_the_key_makes_a_new_disk(self):
        self.setup_disk()
        for n, name in enumerate(self.INPUTS):
            with self.subTest(name):
                (self.root / name).write_text(f"changed {n}")
                self.assertEqual(self.setup_disk().returncode, 0)
                self.assertEqual(len(self.runs()), n + 2)
        (self.root / "kits/ftp.zx.net.nz/Media/Microsoft/NTWKS40A.iso").write_text("another CD")
        self.setup_disk()
        self.assertEqual(len(self.runs()), len(self.INPUTS) + 2)

    def test_the_checks_toml_is_not_an_input(self):
        self.setup_disk()
        (self.root / self.TOML).write_text("a new marker")
        self.assertEqual(self.setup_disk().returncode, 0)
        self.assertEqual(len(self.runs()), 1)

    def test_a_driver_inf_the_manifest_names_and_a_subfolder_of_the_answer_files_are_inputs(self):
        answers = pathlib.PurePath(self.ANSWERS[0]).parent
        self.put(f"{answers}/manifest.toml", 'source = "drv:ioc3kbd/oemsetup.inf"\n')
        self.put(f"{answers}/inf/autologn.inf", "one")
        self.put("drivers/ioc3kbd/oemsetup.inf", "one")
        self.put("drivers/other/oemsetup.inf", "one")
        self.assertEqual(self.setup_disk().returncode, 0)
        for name, reruns in ((f"{answers}/inf/autologn.inf", 1), ("drivers/ioc3kbd/oemsetup.inf", 1), ("drivers/other/oemsetup.inf", 0)):
            with self.subTest(name):
                before = len(self.runs())
                (self.root / name).write_text("changed " + name)
                self.assertEqual(self.setup_disk().returncode, 0)
                self.assertEqual(len(self.runs()) - before, reruns)
        (self.root / "drivers/ioc3kbd/oemsetup.inf").unlink()
        self.assertNotEqual(self.setup_disk().returncode, 0)

    def named_builds(self, *names):
        answers = pathlib.PurePath(self.ANSWERS[0]).parent
        self.put(f"{answers}/manifest.toml", "".join(f'[[file]]\nsource = "build:{n}"\n' for n in names))
        self.put("hal.dll", "hal one")
        self.put("build/drivers/extra.sys", "driver one")
        self.put("build/tests/probe.exe", "test one")

    def test_a_new_hal_or_driver_binary_the_manifest_names_is_a_new_key_and_a_new_setup_run(self):
        self.named_builds("hal", "extra.sys", "probe.exe")
        hal = str(self.root / "hal.dll")
        self.assertEqual(self.setup_disk(hal=hal).returncode, 0)
        self.assertEqual(self.setup_disk(hal=hal).returncode, 0)
        self.assertEqual(len(self.runs()), 1)
        for name in ("hal.dll", "build/drivers/extra.sys", "build/tests/probe.exe"):
            with self.subTest(name):
                before = len(self.runs())
                (self.root / name).write_text("changed " + name)
                self.assertEqual(self.setup_disk(hal=hal).returncode, 0)
                self.assertEqual(len(self.runs()) - before, 1)
        # a binary the manifest does not name is not an input
        self.put("build/drivers/unrelated.sys", "one")
        before = len(self.runs())
        self.setup_disk(hal=hal)
        self.put("build/drivers/unrelated.sys", "two")
        self.setup_disk(hal=hal)
        self.assertEqual(len(self.runs()), before)

    def test_a_build_file_the_manifest_names_and_the_build_lacks_is_an_error_not_a_smaller_key(self):
        self.named_builds("hal", "extra.sys")
        (self.root / "build/drivers/extra.sys").unlink()
        a = self.setup_disk(hal=str(self.root / "hal.dll"))
        self.assertNotEqual(a.returncode, 0)
        self.assertIn("build:extra.sys", a.stderr)
        self.assertEqual(self.runs(), [])

    def test_the_machine_profile_and_the_stage_sources_are_inputs(self):
        self.setup_disk()
        # the Indy's machine reads neither of these, so they are not its inputs
        for env in self.NOT_INPUTS:
            self.setup_disk(**env)
        self.assertEqual(len(self.runs()), 1)
        (self.root / "devarc/Cargo.toml").write_text((self.root / "devarc/Cargo.toml").read_text() + "# changed\n")
        self.setup_disk()
        self.assertEqual(len(self.runs()), 2)

    def test_the_recipe_and_the_key_lines_are_recorded_in_the_provenance(self):
        self.setup_disk(QEMU="/nowhere/qemu")
        p = self.prov()
        self.assertIs(p["recorded"], True)
        self.assertTrue(p["inputs"].startswith("recipe 2\ncd "))
        self.assertEqual(p["key"], self.disks()[0].name.split("-")[-1])
        self.assertEqual((p["check"], p["checkinstall"], p["checkinstall_assertions"]), (self.CHECK, "passed", 4))
        self.assertGreaterEqual(p["wall_seconds"], 0)
        self.assertEqual(p["check_toml_sha256"], hashlib.sha256((self.root / self.TOML).read_bytes()).hexdigest())
        self.assertEqual(p["setup_log_sha256"], hashlib.sha256(f"setup log of {self.CHECK}\n".encode()).hexdigest())
        self.assertTrue((self.disks()[0] / "setuplog.txt").is_file())
        self.assertFalse((self.disks()[0] / "inputs.txt").exists())

    def test_the_wall_time_is_the_setup_runs(self):
        slow = self.root / "tools/bootcheck/boot"
        slow.write_text(slow.read_text() + "sleep 2\n")
        self.setup_disk()
        self.assertGreaterEqual(self.prov()["wall_seconds"], 2)

    def test_a_disk_whose_checkinstall_fails_is_not_recorded_and_not_used_and_is_made_again(self):
        a = self.setup_disk(INSPECT="fail")
        self.assertNotEqual(a.returncode, 0)
        self.assertIs(self.prov()["recorded"], False)
        b = self.setup_disk()
        self.assertEqual(b.returncode, 0, b.stderr)
        self.assertEqual(len(self.runs()), 2)
        self.assertIn("not used", b.stderr)
        self.assertEqual(len(list((self.root / "work/setup-disks").glob(f"{self.CHECK}-*.replaced-*"))), 1)
        self.assertEqual(self.setup_disk(INSPECT="fail").stdout, b.stdout)
        self.assertEqual(len(self.runs()), 2)

    def test_a_disk_checkinstall_could_not_read_is_not_recorded(self):
        self.assertNotEqual(self.setup_disk(INSPECT="none").returncode, 0)
        self.assertEqual(self.prov()["checkinstall"], "missing")

    def test_each_way_a_kept_disk_can_lose_its_standing_makes_the_next_call_refuse_it_and_run_setup_again(self):
        self.setup_disk()
        for n, damage in enumerate(("no provenance", "unrecorded", "another key", "failed checkinstall", "no disk"), 2):
            with self.subTest(damage):
                d = self.disks()[0]
                p = d / "provenance.toml"
                text = p.read_text()
                if damage == "no provenance":
                    p.unlink()
                elif damage == "unrecorded":
                    p.write_text(text.replace("recorded = true", "recorded = false"))
                elif damage == "another key":
                    p.write_text(text.replace(f'key = "{d.name.split("-")[-1]}"', 'key = "0123456789abcdef"'))
                elif damage == "failed checkinstall":
                    p.write_text(text.replace('checkinstall = "passed"', 'checkinstall = "failed"'))
                else:
                    (d / "disk.raw").unlink()
                r = self.setup_disk()
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual(len(self.runs()), n)
                self.assertIs(self.prov()["recorded"], True)

    def test_rebuild_makes_a_new_disk_for_the_same_key_and_keeps_the_old_one_beside_it(self):
        a = self.setup_disk()
        b = self.setup_disk("--rebuild")
        self.assertEqual(b.returncode, 0, b.stderr)
        self.assertEqual(b.stdout, a.stdout)
        self.assertEqual(len(self.runs()), 2)
        self.assertEqual(len(list((self.root / "work/setup-disks").glob(f"{self.CHECK}-*.replaced-*"))), 1)
        self.assertEqual(self.setup_disk(SETUP_REBUILD="1").returncode, 0)
        self.assertEqual(len(self.runs()), 3)

    def test_boot_runs_the_setup_check_without_a_provenance_and_exports_the_disks_to_the_check_that_takes_it(self):
        script = f'set -eu\nrepo=$ROOT here=$ROOT/tools/bootcheck\n{self.funcs}\nexport BOOTCHECK_PROVENANCE=/stale; setup_disk {self.CHECK} hal.dll >/dev/null\necho "$BOOTCHECK_PROVENANCE"'
        e = {**os.environ, "ROOT": str(self.root), "WORK": str(self.root / "work"), "NT_KITS": str(self.root / "kits"), "BUILD": str(self.root / "build")}
        (self.root / "work").mkdir(exist_ok=True)
        r = subprocess.run(["bash", "-c", script], env=e, capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual((self.root / "work/provenance.log").read_text().strip(), "unset")
        self.assertEqual(r.stdout.strip(), str(self.disks()[0] / "provenance.toml"))

    def test_a_failed_setup_run_keeps_nothing_and_is_tried_again(self):
        a = self.setup_disk(FAIL="1")
        self.assertNotEqual(a.returncode, 0)
        self.assertEqual(list((self.root / "work/setup-disks").glob(f"{self.CHECK}-*/disk.raw")), [])
        self.assertEqual(self.setup_disk().returncode, 0)
        self.assertEqual(len(self.runs()), 2)

    def test_a_missing_input_is_an_error_not_a_smaller_key(self):
        for name in [t for t in self.TOOLS if not t.startswith("devarc/src")] + [self.ANSWERS[2], "devarc/Cargo.toml"]:
            with self.subTest(name):
                p = self.root / name
                text = p.read_text()
                p.unlink()
                a = self.setup_disk()
                self.assertNotEqual(a.returncode, 0)
                self.assertEqual(self.runs(), [])
                p.write_text(text)
        (self.root / "kits/ftp.zx.net.nz/Media/Microsoft/NTWKS40A.iso").unlink()
        self.assertNotEqual(self.setup_disk().returncode, 0)
        self.assertEqual(self.runs(), [])

    def test_a_check_that_is_not_a_setup_check_is_refused(self):
        a = self.setup_disk(check="indy-desktop")
        self.assertNotEqual(a.returncode, 0)
        self.assertIn("is not a Setup check", a.stderr)
        self.assertEqual(self.runs(), [])

    def put_setup(self, check, answers):
        for f in (f"{answers}/winnt.sif", f"{answers}/manifest.toml", f"tools/bootcheck/checks/{check}.toml"):
            self.put(f, f)

    def test_origin200_setup_keys_the_vga_answer_files_and_no_other_set(self):
        for d in ("ip27/setup", "ip27/setup-vga", "ip27/setup-rad4"):
            self.put_setup("origin200-setup", d)
        self.setup_disk(check="origin200-setup")
        for name, rerun in (("ip27/setup-vga/winnt.sif", False), ("ip27/setup-rad4/winnt.sif", False),
                            ("ip27/setup/winnt.sif", True), ("tools/bootcheck/checks/origin200-setup.toml", False)):
            with self.subTest(name):
                before = len(self.runs())
                (self.root / name).write_text("changed " + name)
                self.assertEqual(self.setup_disk(check="origin200-setup").returncode, 0)
                self.assertEqual(len(self.runs()) - before, int(rerun))

    def test_the_origin_2000_setup_checks_key_their_own_answer_files(self):
        for d in ("ip27/setup", "ip27/setup-vga", "ip27/setup-mp"):
            self.put_setup("origin2000-setup", d)
        self.put_setup("origin2000-mp2-setup", "ip27/setup-mp")
        self.setup_disk(check="origin2000-setup")
        self.setup_disk(check="origin2000-mp2-setup")
        self.assertEqual(self.runs(), ["origin2000-setup hal.dll", "origin2000-mp2-setup hal.dll"])
        # each answer-file directory is an input of its own Setup check only
        for name, reruns in (("ip27/setup/winnt.sif", []), ("ip27/setup-vga/winnt.sif", ["origin2000-setup"]), ("ip27/setup-mp/winnt.sif", ["origin2000-mp2-setup"])):
            with self.subTest(name):
                before = len(self.runs())
                (self.root / name).write_text("changed " + name)
                for check in ("origin2000-setup", "origin2000-mp2-setup"):
                    self.assertEqual(self.setup_disk(check=check).returncode, 0)
                self.assertEqual([l.split()[0] for l in self.runs()[before:]], reruns)

    def test_a_desktop_check_is_not_a_setup_check_for_the_origin_2000_either(self):
        a = self.setup_disk(check="origin2000-desktop")
        self.assertIn("is not a Setup check", a.stderr)

    def test_the_origin_300_stage_features_and_the_server_cd_are_inputs_of_their_checks(self):
        for check, d in (("origin300-setup", "ip35/setup"), ("origin300-server-setup", "ip35/setup-server")):
            self.put_setup(check, d)
        self.setup_disk(check="origin300-setup")
        self.setup_disk(check="origin300-setup")
        self.assertEqual(len(self.runs()), 1)
        self.setup_disk(check="origin300-setup", STAGE_FEATURES=",slow-start")
        self.assertEqual(len(self.runs()), 2)
        self.setup_disk(check="origin300-server-setup")
        before = len(self.runs())
        (self.root / "kits/ftp.zx.net.nz/Media/Microsoft/NTSVR40C.iso").write_text("another Server CD")
        self.setup_disk(check="origin300-server-setup")
        self.setup_disk(check="origin300-setup", STAGE_FEATURES=",slow-start")
        self.assertEqual(len(self.runs()) - before, 1)


class SetupInputsOnTheRepoTest(unittest.TestCase):
    """setup_inputs on the real answer-file directories, manifests and devarc, with a build that has the files the Setup branches hand prepare."""
    BOOT = (HERE / "boot").read_text()
    CHECKS = ["origin200-setup", "origin200-mp-setup", "rad4-setup", "origin2000-setup", "origin2000-mp2-setup", "origin300-setup", "origin300-usb-setup", "origin300-usb-up-setup", "origin300-server-setup",
              "origin200-server-setup", "origin2000-server-setup", "origin2000-mp2-server-setup", "o2-setup", "o2-16-setup", "o2-32-setup", "o2-server-setup", "indy-setup", "indigo2-setup",
              "origin350-setup", "origin350-up-setup", "origin350-server-setup", "tezro-setup", "tezro-up-setup", "tezro-audio-up-setup", "tezro-server-setup", "onyx350-setup", "onyx350-up-setup", "onyx350-usb-setup",
              "onyx350-server-setup", "fuel-setup", "fuel-vpro-setup", "tezro-vpro-up-setup", "onyx350-vpro-up-setup",
              "rad4-server-setup", "origin2000-rad4km-setup", "origin2000-rad4km-server-setup", "origin2000-rad4km-mp2-setup", "origin2000-rad4km-mp2-server-setup", "origin2000-impact-setup"]
    CHECKS += ["octane-setup", "octane2-setup", "octane-vga-setup", "octane2-vga-setup", "octane-vga-mp-setup", "indigo2-express-setup"]

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = pathlib.Path(tmp.name)
        for sub in ("drivers", "hals", "tests"):
            (self.root / "build" / sub).mkdir(parents=True)
        for name in ("ioc3kbd.sys", "ioc4kbd.sys", "bcm570x.sys", "ioc4ser.sys", "usbohci.sys", "usbehci.sys", "ioc3ser.sys", "odsy.sys", "odsy.dll", "odsygl.dll", "ql12160.sys", "macekbd.sys", "rad4.sys", "rad4disp.dll", "crime.sys", "crime.dll", "newport.sys", "newport.dll", "wd33c93.sys",
                     "ioc3net.sys", "crimegl.dll", "newptgl.dll", "maceser.sys", "macenet.sys", "sccser.sys", "seeq8003.sys", "rad1.sys", "rad1.dll", "ice1724.sys", "ice1724.dll", "mgras.sys", "mgras.dll", "bochsvga.sys", "gr2.sys", "gr2.dll", "gr2gl.dll"):
            (self.root / "build/drivers" / name).write_text(name)
        (self.root / "express").mkdir()
        for name in ("gr2hq2", "gr2ge7", "gr2t60", "gr2t72"):
            (self.root / "express" / name).write_text(name)
        for port in ("ip22", "ip27", "ip30", "ip32", "ip35"):
            (self.root / "build/hals" / f"{port}.dll").write_text(port)
        for name in ("NTWKS40A", "NTSVR40C"):
            p = self.root / f"kits/ftp.zx.net.nz/Media/Microsoft/{name}.iso"
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_text(name)
        names = ("setup_src", "setup_cd", "cd_hash", "setup_profile", "setup_default_hal", "setup_build_file", "express_files", "express_board", "setup_inputs")
        self.funcs = "".join(re.search(rf"^{n}\(\) \{{\n.*?^\}}\n", self.BOOT, re.S | re.M).group(0) for n in names)

    def inputs(self, check, hal="", **env_extra):
        env = {**os.environ, "WORK": str(self.root / "work"), "BUILD": str(self.root / "build"), "NT_KITS": str(self.root / "kits"), "EXPRESS_FILES": str(self.root / "express"), **env_extra}
        return subprocess.run(["bash", "-c", f'set -eu\nrepo={HERE.parent.parent} here={HERE}\n{self.funcs}\nsetup_inputs {check} {hal}'], env=env, capture_output=True, text=True)

    def test_every_setup_check_has_inputs_that_name_its_hal_and_drivers_by_hash(self):
        for check in self.CHECKS:
            with self.subTest(check):
                r = self.inputs(check)
                self.assertEqual(r.returncode, 0, r.stderr)
                lines = r.stdout.splitlines()
                self.assertEqual(lines[:1], ["recipe 2"])
                self.assertTrue(lines[1].startswith("cd "))
                port = ("ip35" if re.match(r"(origin300|origin350|tezro|onyx350|fuel)-", check) else "ip30" if check.startswith("octane") else "ip32" if check.startswith("o2-")
                        else "ip22" if check in ("indy-setup", "indigo2-setup", "indigo2-express-setup") else "ip27")
                hal = hashlib.sha256((self.root / "build/hals" / port).with_suffix(".dll").read_bytes()).hexdigest()
                self.assertIn(f"build:hal {hal}", lines)
                self.assertTrue(any(l.startswith("stage ") for l in lines))

    def test_the_indigo2_key_is_its_own_and_hashes_its_own_answer_set(self):
        indy, indigo2 = self.inputs("indy-setup").stdout, self.inputs("indigo2-setup").stdout
        self.assertNotEqual(indy, indigo2)
        self.assertTrue([l for l in indy.splitlines() if "ip22/setup/" in l])
        self.assertFalse([l for l in indigo2.splitlines() if "ip22/setup/" in l])
        self.assertTrue([l for l in indigo2.splitlines() if "ip22/setup-indigo2/" in l])
        self.assertIn("machine=indigo2_ip22", indigo2)
        self.assertIn("newport,indigo2", [l for l in indigo2.splitlines() if l.startswith("stage ")][0])

    def test_the_express_key_hashes_the_users_files_and_wants_them_all(self):
        lines = self.inputs("indigo2-express-setup").stdout.splitlines()
        want = hashlib.sha256(b"gr2ge7").hexdigest()
        self.assertIn(f"{want}  gr2ge7", lines)
        self.assertTrue([l for l in lines if "ip22/setup-indigo2-express/" in l])
        self.assertIn("machine=indigo2_ip22", lines)
        self.assertIn("ip22,gr2,indigo2", [l for l in lines if l.startswith("stage ")][0].split()[1])
        self.assertIn("board xz", lines)
        self.assertIn("board extreme", self.inputs("indigo2-express-setup", GR2_BOARD="extreme").stdout.splitlines())
        (self.root / "express" / "gr2t72").unlink()
        r = self.inputs("indigo2-express-setup")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("gr2t72 is missing", r.stderr)
        self.assertNotEqual(self.inputs("indigo2-express-setup", EXPRESS_FILES="").returncode, 0)

    def test_the_key_hashes_the_bench_inf(self):
        want = hashlib.sha256((HERE.parent / "ntsetup/bench/bench.inf").read_bytes()).hexdigest()
        self.assertIn(f"{want}  tools/ntsetup/bench/bench.inf", self.inputs("origin200-setup").stdout.splitlines())

    def test_the_rad4_hashes_its_miniport_and_its_own_display_dll_and_no_stand_in(self):
        lines = self.inputs("rad4-setup").stdout.splitlines()
        self.assertFalse(any("rad4.dll" in l for l in lines))
        self.assertIn("build:rad4.sys " + hashlib.sha256(b"rad4.sys").hexdigest(), lines)
        self.assertIn("build:rad4disp.dll " + hashlib.sha256(b"rad4disp.dll").hexdigest(), lines)
        self.assertFalse(any(l.startswith(("build:display", "build:kbd")) for l in lines))

    def test_a_caller_hal_replaces_the_default_in_the_key(self):
        (self.root / "other.dll").write_text("a HAL under test")
        a = self.inputs("origin200-setup").stdout
        b = self.inputs("origin200-setup", str(self.root / "other.dll")).stdout
        self.assertNotEqual(a, b)
        self.assertIn("build:hal " + hashlib.sha256(b"a HAL under test").hexdigest(), b.splitlines())

    def test_a_driver_missing_from_the_build_is_an_error_naming_it(self):
        (self.root / "build/drivers/newport.dll").unlink()
        r = self.inputs("indy-setup")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("build:newport.dll", r.stderr)


class SetupProfileTest(unittest.TestCase):
    """setup_profile is what the Origin Setup branch and the key both read; its values are the ones the branch had before it moved there."""
    BOOT = (HERE / "boot").read_text()

    def profile(self, check, **env):
        fn = "".join(re.search(rf"^{n}\(\) \{{\n.*?^\}}\n", self.BOOT, re.S | re.M).group(0) for n in ("setup_profile",))
        out = subprocess.run(["bash", "-c", fn + f'eval "$(setup_profile {check})"\n'
                              'for v in port board machine nfeatures ssmp smem isp scsi card extra stage; do printf "%s=%s\\n" $v "${!v}"; done'],
                             env={**os.environ, **env}, capture_output=True, text=True, check=True).stdout
        return dict(l.split("=", 1) for l in out.splitlines())

    def test_the_origin_200_and_2000_checks(self):
        vga = "-device VGA,romfile=,addr=5"
        o2k = "origin2000,topology=origin2000-deskside,nodes=%d,baseio-preset=io6g"
        km = "-device sgi-pci-carrier,slot=io2,id=io2 -device psitech-rad4,bus=io2.0,addr=0,product=rad4-km"
        want = {
            "origin200-setup": ("origin200", "", 1, "128M", vga, "ip27"),
            "origin200-server-setup": ("origin200", "", 1, "128M", vga, "ip27"),
            "origin200-mp-setup": ("origin200", "", 2, "128M", vga, "ip27"),
            "rad4-setup": ("origin200", "", 1, "128M", "-device psitech-rad4,addr=5", "ip27"),
            "origin2000-setup": (o2k % 1, ",origin2000", 1, "128M", vga, "ip27,origin2000"),
            "origin2000-server-setup": (o2k % 1, ",origin2000", 1, "128M", vga, "ip27,origin2000"),
            "origin2000-mp2-setup": (o2k % 2, ",origin2000", 2, "256M", vga, "ip27,origin2000"),
            "origin2000-mp2-server-setup": (o2k % 2, ",origin2000", 2, "256M", vga, "ip27,origin2000"),
            "rad4-server-setup": ("origin200", "", 1, "128M", "-device psitech-rad4,addr=5", "ip27"),
            "origin2000-rad4km-setup": (o2k % 1, ",origin2000", 1, "128M", km, "ip27,origin2000"),
            "origin2000-rad4km-server-setup": (o2k % 1, ",origin2000", 1, "128M", km, "ip27,origin2000"),
            "origin2000-rad4km-mp2-setup": (o2k % 2, ",origin2000", 2, "256M", km, "ip27,origin2000"),
            "origin2000-rad4km-mp2-server-setup": (o2k % 2, ",origin2000", 2, "256M", km, "ip27,origin2000"),
            "origin2000-impact-setup": (o2k % 1, ",origin2000", 1, "128M", "-device sgi-mgras,slot=io3,product=si", "ip27,origin2000"),
        }
        for check, (machine, features, smp, mem, card, stage) in want.items():
            with self.subTest(check):
                p = self.profile(check)
                self.assertEqual((p["port"], p["board"], p["machine"], p["nfeatures"], int(p["ssmp"]), p["smem"], p["isp"], p["scsi"], p["card"], p["stage"]),
                                 ("ip27", "ip27", machine, features, smp, mem, "", "bus=scsi.0", card, stage))

    def test_no_origin_check_shrinks_the_vga_cards_frame_buffer_to_fit_a_device_window(self):
        # the HAL places the card's 16 MiB BAR0 through a Hub big window, as it does the RAD4's BAR2
        for n, line in enumerate(self.BOOT.splitlines(), 1):
            if "-device VGA" in line and ("port=ip27" in line or "addr=5" in line and "bus=" not in line):
                self.assertNotIn("vgamem_mb", line, f"boot:{n}")

    def test_no_octane_check_shrinks_the_vga_cards_frame_buffer_either(self):
        # the Octane HAL maps the card's 16 MiB BAR0 through a wired page (ip30/hal/src/bigbar.rs)
        lines = [n for n, line in enumerate(self.BOOT.splitlines(), 1) if "-device VGA,bus=pci," in line]
        self.assertGreaterEqual(len(lines), 8)
        for n, line in enumerate(self.BOOT.splitlines(), 1):
            if "-device VGA,bus=pci," in line:
                self.assertNotIn("vgamem_mb", line, f"boot:{n}")

    def test_the_origin_300_checks_read_the_stage_features_from_the_environment(self):
        for check in ("origin300-setup", "origin300-server-setup"):
            with self.subTest(check):
                p = self.profile(check, STAGE_FEATURES=",park-delay")
                self.assertEqual((p["port"], p["board"], p["machine"], p["nfeatures"], p["ssmp"], p["smem"], p["scsi"], p["stage"]),
                                 ("ip35", "ip35", "origin300", ",park-delay", "2", "512M", "bus=isp0.0", "ip35,park-delay"))
                self.assertIn("qlogic-isp1040,bus=head-e.0,addr=1,id=isp0", p["isp"])
                self.assertIn("-device cirrus-vga,bus=head-e.0,addr=3,romfile=", p["card"])
        self.assertEqual(self.profile("origin300-setup")["nfeatures"], "")

    def test_the_origin_300_usb_setup_has_no_cad_duo_and_the_cirrus_card_in_the_second_slot(self):
        p = self.profile("origin300-usb-setup")
        self.assertEqual((p["port"], p["machine"], p["ssmp"], p["smem"], p["scsi"]), ("ip35", "origin300", "2", "512M", "bus=isp0.0"))
        self.assertEqual(p["card"], "-device cirrus-vga,bus=head-e.0,addr=2,romfile= -device usb-kbd -device usb-mouse")
        self.assertNotIn("sgi-ioc3", p["card"])

    def test_the_origin_300_uniprocessor_setup_is_the_usb_setup_with_a_computer_id_without_the_mp_ending(self):
        self.assertEqual(self.profile("origin300-usb-up-setup"), self.profile("origin300-usb-setup"))
        for f in ("txtsetup.oem", "winnt.sif"):
            mp, up = ((HERE.parent.parent / "ip35" / d / f).read_text() for d in ("setup-origin300-usb", "setup-origin300-usb-up"))
            self.assertNotIn("_MP", up)
            self.assertNotIn("Multiprocessor", up)
            self.assertIn("Multiprocessor", mp)
        self.assertIn(r"Setup is loading files \(SGI Origin 300 \(IP35\)\)", (CHECKS / "origin300-usb-up-setup.toml").read_text())

    def test_the_o2_and_indy_lines_name_the_machines_the_branches_start(self):
        o2 = self.profile("o2-setup")
        self.assertEqual((o2["machine"], o2["stage"], o2["extra"]), ("o2", "o2", "-icount shift=3,sleep=off"))
        for part in (o2["isp"], o2["scsi"]):
            self.assertIn(part.replace("-drive if=none,id=d0,format=raw ", "").replace("-device scsi-cd,", "").replace("-device scsi-hd,", ""), self.BOOT)
        self.assertEqual(self.profile("o2-setup", BOOT_QEMU_EXTRA="")["extra"], "")
        self.assertEqual(self.profile("o2-prom-setup")["stage"], "o2prom")
        indy = self.profile("indy-setup")
        self.assertEqual((indy["machine"], indy["stage"]), ("indy_ip24", "ip22,newport"))
        indigo2 = self.profile("indigo2-setup")
        self.assertEqual((indigo2["machine"], indigo2["nfeatures"], indigo2["stage"]), ("indigo2_ip22", ",newport,indigo2", "ip22,newport,indigo2"))
        express = self.profile("indigo2-express-setup")
        self.assertEqual((express["machine"], express["nfeatures"], express["stage"]), ("indigo2_ip22", ",gr2,indigo2", "ip22,gr2,indigo2"))
        self.assertIn('FEATURES="$nfeatures" sh /src/devarc/build.sh ip22', self.BOOT)
        self.assertIn("DEVARC_IRIS_MACHINE=$machine", self.BOOT)

    def test_the_origin_branch_takes_its_machine_from_the_profile(self):
        self.assertIn('eval "$(setup_profile $check)"', self.BOOT)


class IndyIrisRunWiringTest(unittest.TestCase):
    """The Indy and Indigo2 branches of boot that start iris: SCC channel A's host peer and the Express board's files."""
    BOOT = (HERE / "boot").read_text()

    def express_files(self, **env):
        fn = re.search(r"^express_files\(\) \{\n.*?^\}\n", self.BOOT, re.S | re.M).group(0)
        return subprocess.run(["bash", "-c", fn + "express_files indigo2-express-desktop"], env={**os.environ, **env}, capture_output=True, text=True)

    def test_the_serial_check_moves_the_pattern_over_channel_a_at_rates_the_scc_can_make(self):
        self.assertIn('indy-serial|indigo2-serial) "$here/serialtest" pattern "$out" >/dev/null; "$here/serialtest" batch "$out" 9600,38400', self.BOOT)
        self.assertIn("export DEVARC_SERIAL_A=$out/a.sock", self.BOOT)
        self.assertIn('python3 "$here/serialtest" peer "$out" $((secs + 60)) a &', self.BOOT)
        self.assertIn('--blob com1=$out/a.rx', self.BOOT)
        check = tomllib.loads((HERE / "checks" / "indy-serial.toml").read_text())
        com1 = [b for b in check["blob"] if b["name"] == "com1"]
        self.assertEqual(sum(1 for b in com1 if b.get("length") == 4096), 4)
        self.assertTrue(any("rx38400" in b.get("re", "") for b in com1))
        self.assertFalse(any("115200" in b.get("re", "") for b in com1))

    def test_the_indigo2_serial_check_runs_the_indy_serial_steps_on_the_indigo2_disk(self):
        self.assertIn('indy-serial|indigo2-serial) "$here/serialtest" pattern', self.BOOT)
        self.assertIn("if [ $check = indy-serial ] || [ $check = indigo2-serial ]; then", self.BOOT)
        self.assertRegex(self.BOOT, r'indigo2-desktop\|indigo2-prom-desktop\|indigo2-net\|indigo2-serial\|indigo2-restart\|indigo2-gdi\|indigo2-gl-scene\|indigo2-stop\) port=ip22 features=",newport,indigo2" iris_machine=indigo2_ip22')
        check = tomllib.loads((HERE / "checks" / "indigo2-serial.toml").read_text())
        indy = tomllib.loads((HERE / "checks" / "indy-serial.toml").read_text())
        self.assertEqual(check["blob"], indy["blob"], "the same pattern moves over the same channel")
        self.assertTrue(any("Windigo2 HAL" in m["re"] for m in check["marker"]))

    def test_the_express_board_is_xz_or_extreme_and_nothing_else(self):
        fn = re.search(r"^express_board\(\) \{\n.*?^\}\n", self.BOOT, re.S | re.M).group(0)
        def run(**env):
            return subprocess.run(["bash", "-c", fn + "express_board"], env={**{k: v for k, v in os.environ.items() if k != "GR2_BOARD"}, **env}, capture_output=True, text=True)
        self.assertEqual(run().stdout, "xz\n")
        self.assertEqual(run(GR2_BOARD="extreme").stdout, "extreme\n")
        r = run(GR2_BOARD="elan")
        self.assertEqual((r.returncode, r.stdout), (2, ""))
        self.assertIn("GR2_BOARD is xz or extreme", r.stderr)
        self.assertEqual(self.BOOT.count("DEVARC_GRAPHICS=xz"), 0, "both Express runs take the board from GR2_BOARD")

    def test_the_express_setup_check_can_trace_the_fifo_in_iris_and_no_other_check_does(self):
        self.assertIn('DEVARC_MON="wait 1${gr2_trace:+;gr2 trace $gr2_trace hq,cpu}"', self.BOOT)
        self.assertIn("gr2_trace=${GR2_TRACE:+$out/gr2-fifo.trace}", self.BOOT)
        # reset to empty for the other Setup checks, so only the Express one passes the monitor command
        self.assertIn('display=newport gr2_trace=\n', self.BOOT)

    def test_the_express_files_are_all_four_or_the_run_is_refused(self):
        with tempfile.TemporaryDirectory() as d:
            self.assertEqual(self.express_files().returncode, 2)
            self.assertIn("EXPRESS_FILES names the directory", self.express_files().stderr)
            for n in ("gr2hq2", "gr2ge7", "gr2t60"):
                pathlib.Path(d, n).write_bytes(b"x")
            r = self.express_files(EXPRESS_FILES=d)
            self.assertEqual(r.returncode, 2)
            self.assertIn("gr2t72 is missing", r.stderr)
            pathlib.Path(d, "gr2t72").write_bytes(b"x")
            self.assertEqual(self.express_files(EXPRESS_FILES=d).returncode, 0)

    def test_the_express_desktop_boots_the_express_setup_disk_on_iris_with_the_xz_board(self):
        self.assertIn("indigo2-express-desktop) want=indigo2-express-setup ;;", self.BOOT)
        self.assertRegex(self.BOOT, r"(?m)^indigo2-express-desktop\) port=ip22 features=\",gr2,indigo2\" iris_machine=indigo2_ip22 express=1")
        self.assertIn('[ -z "${express:-}" ] || { DEVARC_GRAPHICS=$(express_board) || exit 2; export DEVARC_GRAPHICS; }', self.BOOT)
        self.assertIn("    DEVARC_GRAPHICS=$(express_board) || exit 2; export DEVARC_GRAPHICS\n", self.BOOT)
        self.assertIn("indigo2-express*) nfeatures=\",gr2,indigo2\"", self.BOOT)
        self.assertIn('checkdisplay /o/media/disk.raw $display', self.BOOT)
        for name in ("indigo2-express-setup", "indigo2-express-desktop"):
            self.assertTrue((HERE / "checks" / f"{name}.toml").is_file())


class O2SetupDiskTest(SetupDiskTest):
    """The same key rules for o2-setup: its answer-file directory is an input and its check file is not."""
    CHECK, DIR = "o2-setup", "ip32"
    ANSWERS = [f.replace("ip22", "ip32") for f in SetupDiskTest.ANSWERS]
    TOML = "tools/bootcheck/checks/o2-setup.toml"
    NOT_INPUTS = ({"STAGE_FEATURES": ",park-delay"},)

    def test_the_emulator_arguments_the_run_takes_from_the_environment_are_an_input(self):
        self.setup_disk()
        self.setup_disk(BOOT_QEMU_EXTRA="-icount shift=4")
        self.assertEqual(len(self.runs()), 2)


class Origin200MpSetupDiskTest(SetupDiskTest):
    """The same key rules for the two-processor Origin 200's Setup check: each of its answer files is an input."""
    CHECK, DIR = "origin200-mp-setup", "ip27"
    ANSWERS = [f.replace("ip22/setup", "ip27/setup-vga-mp") for f in SetupDiskTest.ANSWERS]
    TOML = "tools/bootcheck/checks/origin200-mp-setup.toml"

    def test_the_key_reads_the_real_answer_file_directory(self):
        self.assertEqual(sorted(p.name for p in (HERE.parent.parent / "ip27/setup-vga-mp").iterdir()), ["cmdlines.txt", "inf", "installed.toml", "manifest.toml", "txtsetup.oem", "winnt.sif"])


class VerdictTest(unittest.TestCase):
    """A step that failed outside `verify` (the audio comparison) must turn the final verdict line into FAILED."""
    BOOT = (HERE / "boot").read_text()

    def verify(self, *extra):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "t.toml").write_text('name = "t"\n')
            (d / "log").write_bytes(b"")
            return subprocess.run([sys.executable, str(HERE / "bootcheck"), "verify", str(d / "t.toml"), "--log", str(d / "log"), *extra],
                                  capture_output=True, text=True)

    def test_verify_prints_ok_when_nothing_failed(self):
        v = self.verify()
        self.assertEqual((v.returncode, v.stdout.strip()), (0, "bootcheck: t: ok"))

    def test_a_step_failed_elsewhere_makes_the_verdict_failed(self):
        v = self.verify("--failed", "audio")
        self.assertEqual(v.returncode, 1)
        self.assertIn("bootcheck: t: audio", v.stdout)
        self.assertEqual(v.stdout.strip().splitlines()[-1], "bootcheck: t: FAILED")

    def test_a_note_file_is_printed_before_the_verdict_and_does_not_fail_it(self):
        with tempfile.TemporaryDirectory() as d:
            note = pathlib.Path(d) / "notes.txt"
            note.write_text("APPROXIMATION: the harness set the byte order\n\n")
            v = self.verify("--note-file", str(note))
        self.assertEqual(v.returncode, 0)
        self.assertEqual(v.stdout.strip().splitlines(), ["bootcheck: t: note: APPROXIMATION: the harness set the byte order", "bootcheck: t: ok"])

    def provenance(self, text):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        p = pathlib.Path(d.name) / "provenance.toml"
        if text is not None:
            p.write_text(text)
        return str(p)

    def test_the_verdict_function_never_says_ok_for_an_unrecorded_disk(self):
        for problems in ([], ["a marker is absent"]):
            for recorded in (True, False):
                word, rc = bc.verdict(problems, recorded)
                self.assertEqual(word == "ok", not problems and recorded)
                self.assertEqual(rc == 0, word == "ok")
        self.assertEqual(bc.verdict([], False), ("unrecorded", bc.EXIT_UNRECORDED))
        self.assertNotIn(bc.EXIT_UNRECORDED, (0, 1))
        # a check that failed on an unrecorded disk is still a failure
        self.assertEqual(bc.verdict(["x"], False), ("FAILED", 1))

    def test_a_check_on_an_unrecorded_disk_ends_unrecorded_with_its_own_exit_code(self):
        v = self.verify("--provenance", self.provenance('recorded = false\nunrecorded_reason = "devrefresh"\n'))
        self.assertEqual(v.returncode, bc.EXIT_UNRECORDED)
        self.assertEqual(v.stdout.strip().splitlines()[-1], "bootcheck: t: unrecorded")
        self.assertNotIn(": ok", v.stdout)

    def test_a_recorded_disk_ends_ok_and_the_environment_names_the_provenance_too(self):
        path = self.provenance("recorded = true\n")
        self.assertEqual(self.verify("--provenance", path).stdout.strip(), "bootcheck: t: ok")
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "t.toml").write_text('name = "t"\n')
            (d / "log").write_bytes(b"")
            run = lambda p: subprocess.run([sys.executable, str(HERE / "bootcheck"), "verify", str(d / "t.toml"), "--log", str(d / "log")],
                                           env={**os.environ, "BOOTCHECK_PROVENANCE": p}, capture_output=True, text=True)
            self.assertEqual(run(path).returncode, 0)
            self.assertEqual(run(self.provenance("recorded = false\n")).returncode, bc.EXIT_UNRECORDED)

    def test_a_missing_or_unreadable_provenance_fails_the_check(self):
        for text in (None, "recorded = [", "key = 'x'\n", 'recorded = "yes"\n'):
            with self.subTest(text):
                v = self.verify("--provenance", self.provenance(text))
                self.assertEqual(v.returncode, 1)
                self.assertEqual(v.stdout.strip().splitlines()[-1], "bootcheck: t: FAILED")

    def test_boot_hands_a_failed_audio_verdict_to_verify(self):
        self.assertRegex(self.BOOT, r'(?m)^\[ "\$\{audio_rc:-0\}" = 0 \] \|\| failed="--failed audio"$')
        self.assertRegex(self.BOOT, r'(?m)^"\$here/bootcheck" verify .* \$failed$')


class Origin200MpSetupTest(unittest.TestCase):
    BOOT = (HERE / "boot").read_text()
    CHECK = HERE / "checks" / "origin200-mp-setup.toml"
    ROOT = HERE.parent.parent

    def run_bootcheck(self, *args):
        return subprocess.run([sys.executable, str(HERE / "bootcheck"), *args], capture_output=True, text=True)

    def test_the_check_file_parses_and_names_the_origin_200_hal_on_two_processors(self):
        check = bc.tomllib.loads(self.CHECK.read_text())
        res = [m["re"] for m in check["marker"]]
        for r in res:
            re.compile(r)
        self.assertEqual(check["name"], "origin200-mp-setup")
        self.assertIn(r"board Origin 200 \(IP27\)", res)
        self.assertIn(r"Setup is loading files \(SGI Origin 200 \(IP27\) Multiprocessor\)", res)
        self.assertIn(r"2 System Processors \[[^]]*\] MultiProcessor Kernel", res)
        self.assertEqual(res.count(r"executing scsi\(0\)disk\(1\)rdisk\(0\)partition\(1\)\\os\\winnt40\\osloader\.exe"), 2)
        self.assertEqual(res[-1], "ioc3kbd: ready")
        self.assertEqual({s["shot"] for s in check["screen"] if not s.get("proof")}, {"install-done", "logon-dialog", "desktop"})
        self.assertEqual(sum(1 for s in check["screen"] if s["shot"] == "winmsd-system"), 3)
        self.assertEqual(check["proof_dismiss"], ["welcome"])

    def test_the_answer_files_name_the_hal_the_check_expects_and_end_the_id_in_mp(self):
        oem = (self.ROOT / "ip27/setup-vga-mp/txtsetup.oem").read_text()
        sif = (self.ROOT / "ip27/setup-vga-mp/winnt.sif").read_text()
        name = "SGI Origin 200 (IP27) Multiprocessor"
        self.assertIn(f'SGI_IP27_MP = "{name}", SGI_IP27_MP', oem)
        self.assertIn(f'ComputerType = "{name}", OEM', sif)
        # QEMU's VGA card is the display, under bochsvga.sys and no other display file
        self.assertEqual(oem.count("[Files.display"), 1)
        self.assertIn("[Files.display.BOCHSVGA]", oem)

    def test_proof_and_gate_print(self):
        p = self.run_bootcheck("proof", str(self.CHECK), "/o/shot")
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertIn("sysdm", p.stdout)
        self.assertIn("winmsd", p.stdout)
        for shot in ("install-done", "logon-dialog", "desktop", "begin-logon"):
            g = self.run_bootcheck("gate", str(self.CHECK), shot)
            self.assertEqual(g.returncode, 0, (shot, g.stderr))
            self.assertRegex(g.stdout.strip(), r"^\d+\+\d+\+\d+\+\d+\+[0-9a-f]{64}$")

    def test_verify_fails_on_an_empty_log(self):
        with tempfile.TemporaryDirectory() as d:
            log = pathlib.Path(d) / "serial.log"
            log.write_bytes(b"")
            v = self.run_bootcheck("verify", str(self.CHECK), "--log", str(log))
        self.assertNotEqual(v.returncode, 0)

    def test_boot_runs_it_as_a_setup_check_on_two_processors_with_the_vga_card(self):
        self.assertRegex(self.BOOT, r"(?m)^case \$check in origin200-setup\|origin200-mp-setup\|")
        self.assertRegex(self.BOOT, r"(?m)^  origin200-mp-setup\) ssmp=2 ;;")
        self.assertRegex(self.BOOT, r'(?m)^  origin200-mp-setup\) echo "\$repo/ip27/setup-vga-mp" ;;')
        self.assertNotRegex(self.BOOT, r"(?m)^  origin200-mp-setup\) .*card=")

    def test_both_mp_desktops_boot_the_kept_setup_disk_and_need_no_installed(self):
        self.assertNotIn("INSTALLED:?", self.BOOT)
        self.assertIn("origin200-mp-desktop|origin200-mp-prom-desktop) want=origin200-mp-setup ;;", self.BOOT)
        for name in ("origin200-mp-desktop", "origin200-mp-prom-desktop"):
            check = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
            self.assertIn("origin200-mp-setup", check["about"])
            self.assertEqual({s["shot"] for s in check["screen"] if not s.get("proof")}, {"logon-dialog", "desktop"})


def boot_funcs(*names):
    """The text of boot's shell functions NAMES, to run on their own."""
    boot = (HERE / "boot").read_text()
    return "".join(re.search(rf"^{n}\(\) (?:\{{\n.*?^\}}\n|[^\n]*\n)", boot, re.S | re.M).group(0) for n in names)


class Ip27DispatchTest(unittest.TestCase):
    """ip27_setup_for names the Setup check an Origin 200, Origin 2000 or Onyx2 check boots, or refuses with what is missing."""
    BOOT = (HERE / "boot").read_text()
    FUNCS = boot_funcs("setup_src", "ip27_setup_for")
    # check -> the Setup check it boots; every other Origin 200, 2000 and Onyx2 check is refused. os-type, dump and profile are origin200-desktop under boot's rewrite
    MAPPED = {
        "origin200-desktop": "rad4-setup", "origin200-prom-desktop": "rad4-setup", "origin200-gdi-scene": "rad4-setup",
        "origin200-mp-desktop": "origin200-mp-setup", "origin200-mp-prom-desktop": "origin200-mp-setup",
        "onyx2-desktop": "origin2000-setup",
        "onyx2-kona-desktop": "onyx2-setup", "onyx2-kona-gdi-scene": "onyx2-setup", "onyx2-kona-stop": "onyx2-setup",
        "origin200-server-desktop": "rad4-server-setup",
        "origin2000-desktop": "origin2000-rad4km-setup", "origin2000-prom-desktop": "origin2000-rad4km-setup", "origin2000-rad4-gdi-scene": "origin2000-rad4km-setup",
        "origin2000-server-desktop": "origin2000-rad4km-server-setup",
        "origin2000-mp2-desktop": "origin2000-rad4km-mp2-setup", "origin2000-mp2-prom-desktop": "origin2000-rad4km-mp2-setup", "origin2000-mp4-desktop": "origin2000-rad4km-mp2-setup",
        "origin2000-mp4-server-desktop": "origin2000-rad4km-mp2-server-setup",
        "origin2000-3node-server-desktop": "origin2000-rad4km-mp2-server-setup", "origin2000-4node-server-desktop": "origin2000-rad4km-mp2-server-setup",
        "origin2000-impact-desktop": "origin2000-impact-setup", "origin2000-impact-gdi-scene": "origin2000-impact-setup",
        "origin2000-impact-gl-scene": "origin2000-impact-setup", "origin2000-impact-stop": "origin2000-impact-setup",
        "origin200-net": "origin200-setup", "origin200-serial": "origin200-setup", "origin200-audio-install": "origin200-setup",
        "origin2000-net": "origin2000-setup", "origin2000-serial": "origin2000-setup", "origin2000-audio-install": "origin2000-rad4km-setup",
    }
    REWRITTEN = ("origin200-os-type", "origin200-dump", "origin200-profile")

    def names(self):
        out = set()
        for f in CHECKS.glob("*.toml"):
            n = f.stem
            if re.match(r"(origin200|origin2000|onyx2)-", n) and not n.endswith("-setup") and n not in self.REWRITTEN:
                out.add(n)
        return out

    def run_for(self, check, repo=None, checks=None, install_disk=False, provenance=False):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            env = dict(os.environ)
            env.pop("INSTALL_DISK", None)
            if install_disk:
                (d / "run").mkdir()
                (d / "run/big.img").write_text("")
                if provenance:
                    (d / "run/provenance.toml").write_text("recorded = true\n")
                env["INSTALL_DISK"] = str(d / "run/big.img")
            r = repo
            if r is None:
                r = d / "repo"
                for setup in set(self.MAPPED.values()):
                    src = subprocess.run(["bash", "-c", self.FUNCS + f"setup_src {setup}"], capture_output=True, text=True).stdout.strip()
                    (r / src).mkdir(parents=True)
                    (r / src / "manifest.toml").write_text("")
            here = d / "here"
            (here / "checks").mkdir(parents=True)
            for n in (checks if checks is not None else set(self.MAPPED.values())):
                (here / "checks" / f"{n}.toml").write_text("")
            return subprocess.run(["bash", "-c", f'repo={r} here={here}\n{self.FUNCS}ip27_setup_for {check} && echo "setup=$setup_check"'], capture_output=True, text=True, env=env)

    def test_each_mapped_check_boots_the_setup_check_that_made_its_display(self):
        for check, setup in self.MAPPED.items():
            with self.subTest(check):
                r = self.run_for(check)
                self.assertEqual((r.returncode, r.stdout.strip()), (0, f"setup={setup}"), r.stderr)

    def test_every_origin_200_2000_and_onyx2_check_file_is_mapped_or_refused_by_name(self):
        self.assertTrue(set(self.MAPPED) <= self.names())
        for check in sorted(self.names()):
            with self.subTest(check):
                r = self.run_for(check)
                self.assertNotIn("is not an Origin 200", r.stderr)
                if check in self.MAPPED:
                    self.assertEqual(r.returncode, 0, r.stderr)
                else:
                    self.assertEqual(r.returncode, 2)
                    self.assertTrue(r.stderr.startswith(f"boot: {check} boots a disk NT Setup made"), r.stderr)
                    self.assertTrue(r.stderr.strip().endswith("Not run."), r.stderr)

    def test_a_refused_check_file_says_so_and_a_mapped_one_does_not(self):
        for check in self.names():
            with self.subTest(check):
                about = tomllib.loads((CHECKS / f"{check}.toml").read_text())["about"]
                self.assertEqual(about.startswith("Refused by tools/bootcheck/boot"), check not in self.MAPPED)

    def test_a_check_that_is_none_of_the_three_families_is_not_dispatched(self):
        r = self.run_for("origin300-desktop")
        self.assertEqual(r.returncode, 2)
        self.assertIn("is not an Origin 200", r.stderr)

    def test_an_audio_check_is_refused_without_its_install_disk_and_names_the_check_that_makes_it(self):
        for check, maker in (("origin200-audio", "origin200-audio-install"), ("origin2000-audio", "origin2000-audio-install"), ("origin2000-audio-bus1", "origin2000-audio-install")):
            with self.subTest(check):
                r = self.run_for(check)
                self.assertEqual(r.returncode, 2)
                self.assertIn(f"run {maker}, then INSTALL_DISK=", r.stderr)

    def test_an_audio_check_boots_only_an_install_disk_with_its_provenance(self):
        for check in ("origin200-audio", "origin2000-audio", "origin2000-audio-bus1"):
            with self.subTest(check):
                r = self.run_for(check, install_disk=True)
                self.assertEqual(r.returncode, 2)
                self.assertIn("provenance.toml", r.stderr)
                r = self.run_for(check, install_disk=True, provenance=True)
                self.assertEqual((r.returncode, r.stdout.strip()), (0, "setup="), r.stderr)

    def test_the_net_and_serial_checks_boot_the_disk_made_under_the_display_they_run_with(self):
        for check in ("origin200-net", "origin200-serial", "origin2000-net", "origin2000-serial"):
            about = tomllib.loads((CHECKS / f"{check}.toml").read_text())["about"]
            self.assertIn("ioc3ser.sys", about, check)
            self.assertIn(f"origin200{'0' if '2000' in check else ''}-setup made", about, check)

    def test_a_setup_check_without_its_check_file_or_answer_set_is_refused_naming_it(self):
        r = self.run_for("origin200-desktop", checks=set())
        self.assertEqual(r.returncode, 2)
        self.assertIn("the check file rad4-setup.toml", r.stderr)
        with tempfile.TemporaryDirectory() as d:
            (pathlib.Path(d) / "ip27/setup-rad4").mkdir(parents=True)
            r = self.run_for("origin200-desktop", repo=pathlib.Path(d), checks={"rad4-setup"})
            self.assertEqual(r.returncode, 2)
            self.assertIn("ip27/setup-rad4 (it has no manifest.toml)", r.stderr)

    def test_on_the_repository_the_rad4_and_vga_setups_exist_and_the_onyx2_one_is_refused_until_it_does(self):
        repo = HERE.parent.parent
        for check, setup in (("origin200-desktop", "rad4-setup"), ("origin200-mp-prom-desktop", "origin200-mp-setup"), ("onyx2-desktop", "origin2000-setup"),
                             ("origin2000-mp4-server-desktop", "origin2000-rad4km-mp2-server-setup"), ("origin2000-impact-stop", "origin2000-impact-setup")):
            r = self.run_for(check, repo=repo, checks={p.stem for p in CHECKS.glob("*.toml")})
            self.assertEqual((r.returncode, r.stdout.strip()), (0, f"setup={setup}"), (check, r.stderr))
        if not (repo / "ip27/setup-onyx2/manifest.toml").exists():
            r = self.run_for("onyx2-kona-desktop", repo=repo, checks={p.stem for p in CHECKS.glob("*.toml")})
            self.assertEqual(r.returncode, 2)
            self.assertIn("ip27/setup-onyx2", r.stderr)

    def test_boot_dispatches_before_it_builds_anything_and_asks_for_no_installed_disk(self):
        text = self.BOOT
        self.assertLess(text.index('ip27_setup_for "$check" || exit 2'), text.index("o2k_rad4km="))
        self.assertNotIn("INSTALLED:?", text)
        with tempfile.TemporaryDirectory() as d:
            for check in sorted(self.names()):
                with self.subTest(check):
                    env = dict(PATH="/usr/bin:/bin", WORK=str(pathlib.Path(d) / "w"), BUILD=d, NT_KITS=d, IO6_PROM=d)
                    r = subprocess.run(["bash", str(HERE / "boot"), check], env=env, capture_output=True, text=True)
                    self.assertNotEqual(r.returncode, 0)
                    self.assertNotIn("INSTALLED", r.stderr)


class SetupDiskBranchTest(unittest.TestCase):
    """The one branch of boot that makes a check's disk for the Origin 200, Origin 2000, Onyx2, O2, Indy and Indigo2 families: a copy of its Setup check's disk, nothing written over it but the files put on D:."""
    BOOT = (HERE / "boot").read_text()
    BRANCH = re.search(r'^elif \[ -n "\$setup_check" \]; then\n.*?(?=^else$)', BOOT, re.S | re.M).group(0)
    FUNCS = boot_funcs("bench_batch", "ostype_batch", "use_setup_disk")

    def run_branch(self, check, setup, dump="", profile="", os_type="", ret="", **env):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "out").mkdir()
            pre = (f'check={check} out={d}/out hal=/h.dll setup_check={setup} dump_check={dump} profile_check={profile} os_type_check={os_type} return_check={ret} ostype_log={os_type or ret} BUILD=/b\n'
                   f'ctr() {{ echo "ctr $*" >>{d}/log; }}\ncp() {{ case "$1" in /b/*) echo "cp $1" >>{d}/log ;; *) command cp "$@" ;; esac; }}\n'
                   f'd_offset() {{ echo 12320; }}\nbench_put() {{ echo "bench_put $*" >>{d}/log; }}\n'
                   f'audio_install_disk() {{ echo "audio_install_disk $1" >>{d}/log; audio_files="/o/oemsetup.inf /o/$1.sys /o/$1.dll"; }}\n'
                   f'setup_disk() {{ echo "setup_disk $*" >>{d}/log; setup_disk_path={d}/disk.raw; echo x >"$setup_disk_path"; echo recorded=true >{d}/provenance.toml; }}\n'
                   + self.FUNCS)
            r = subprocess.run(["bash", "-c", pre + "if false; then :\n" + self.BRANCH + f'fi\necho "prov=${{BOOTCHECK_PROVENANCE#$out/}}" >>{d}/log\n'],
                               env={**os.environ, **env}, capture_output=True, text=True)
            log = (d / "log").read_text().splitlines() if (d / "log").exists() else []
            bat = (d / "out/BENCH.BAT").read_bytes() if (d / "out/BENCH.BAT").exists() else None
            return r, log, bat, (d / "out/disk/big.img").exists(), (d / "out/disk/provenance.toml").exists()

    def test_a_desktop_boots_a_copy_of_its_setup_disk_and_writes_nothing_over_it(self):
        for check, setup in (("origin200-desktop", "rad4-setup"), ("origin200-prom-desktop", "rad4-setup"), ("origin200-mp-desktop", "origin200-mp-setup"),
                             ("origin200-mp-prom-desktop", "origin200-mp-setup"), ("onyx2-desktop", "origin2000-setup"), ("onyx2-kona-desktop", "onyx2-setup"),
                             ("o2-desktop", "o2-setup"), ("o2-prom-desktop", "o2-setup"), ("indy-desktop", "indy-setup"), ("indy-prom-desktop", "indy-setup"),
                             ("indigo2-desktop", "indigo2-setup"), ("indigo2-prom-desktop", "indigo2-setup"),
                             ("origin300-desktop", "origin300-setup"), ("origin350-mp-prom-desktop", "origin350-setup"),
                             ("origin350-mp-prom-desktop-server", "origin350-server-setup"), ("fuel-prom-desktop", "fuel-setup"),
                             ("octane-desktop", "octane-vga-setup"), ("octane-prom-desktop", "octane-vga-setup"), ("octane-logon", "octane-vga-setup"), ("octane2-desktop", "octane2-vga-setup"),
                             ("octane-impact-desktop", "octane-setup"), ("octane2-vpro-desktop", "octane2-setup"), ("octane-mp-desktop", "octane-vga-mp-setup")):
            with self.subTest(check):
                r, log, bat, copied, prov = self.run_branch(check, setup)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual(log, [f"setup_disk {setup} /h.dll", "prov=disk/provenance.toml"])
                self.assertTrue(copied and prov)
                self.assertIsNone(bat)

    def test_the_scene_and_stop_checks_start_their_program_from_the_bench_batch_file(self):
        for check, setup, batch, files in (
                # the two RAD4 scene checks note the Run value's start and the program's return in D:\BENCHRUN.LOG, which the check reads
                ("origin200-gdi-scene", "rad4-setup", b"echo started>>D:\\BENCHRUN.LOG\r\nD:\\gdiscene.exe\r\necho returned>>D:\\BENCHRUN.LOG", "/o/gdiscene.exe"),
                ("origin2000-rad4-gdi-scene", "origin2000-rad4km-setup", b"echo started>>D:\\BENCHRUN.LOG\r\nD:\\gdiscene.exe\r\necho returned>>D:\\BENCHRUN.LOG", "/o/gdiscene.exe"),
                ("onyx2-kona-gdi-scene", "onyx2-setup", b"D:\\gdiscene.exe", "/o/gdiscene.exe"),
                ("onyx2-kona-stop", "onyx2-setup", b"D:\\stopdesk.exe ack", "/o/stopdesk.exe"),
                ("origin2000-impact-stop", "origin2000-impact-setup", b"D:\\stopdesk.exe ack", "/o/stopdesk.exe"),
                ("origin2000-impact-gl-scene", "origin2000-impact-setup", b"D:\\glscene.exe", "/o/mgrasgl.dll /o/glscene.exe")):
            with self.subTest(check):
                r, log, bat, _, _ = self.run_branch(check, setup)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual(bat, b"@echo off\r\n" + batch + b"\r\n")
                self.assertIn(f"bench_put /o/BENCH.BAT {files.strip()}", log)
                self.assertIn("cp /b/tests/" + files.split()[-1].rsplit("/", 1)[1], log)
                self.assertFalse([l for l in log if l.startswith("ctr")], log)

    def test_the_indy_programs_start_from_the_bench_batch_file_with_their_arguments(self):
        for check, env, batch, files, display in (
                ("indy-gdi-scene", {}, b"D:\\gdiscene.exe ack", "/o/gdiscene.exe", True),
                ("indy-stop", {}, b"D:\\stopdesk.exe ack", "/o/stopdesk.exe", False),
                ("indy-stop", {"STOP_BUSY": "1"}, b"D:\\stopdesk.exe busy ack", "/o/stopdesk.exe", False),
                ("indy-gl-scene", {}, b"D:\\glscene.exe", "/o/newptgl.dll /o/glscene.exe", True),
                ("indy-restart", {}, b"D:\\envtest.exe >>D:\\ENVTEST.LOG", "/o/envtest.exe", False),
                ("indigo2-gdi", {}, b"D:\\gdiscene.exe ack", "/o/gdiscene.exe", True),
                ("indigo2-gl-scene", {}, b"D:\\glscene.exe", "/o/newptgl.dll /o/glscene.exe", True),
                ("indigo2-restart", {}, b"D:\\envtest.exe >>D:\\ENVTEST.LOG", "/o/envtest.exe", False)):
            with self.subTest(check, env=env):
                r, log, bat, _, _ = self.run_branch(check, "indigo2-setup" if check.startswith("indigo2") else "indy-setup", **env)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual(bat, b"@echo off\r\n" + batch + b"\r\n")
                self.assertIn(f"bench_put /o/BENCH.BAT {files}", log)
                self.assertIn("cp /b/tests/" + files.split()[-1].rsplit("/", 1)[1], log)
                # the scene checks copy the bench display pair over the installed one; no other check touches the disk
                self.assertEqual(len([l for l in log if l.startswith("ctr")]), 1 if display else 0, log)

    def test_an_audio_install_check_puts_its_driver_disk_on_d_and_no_batch_file(self):
        for check, setup, driver in (("o2-audio-install", "o2-setup", "maceaud"), ("indy-audio-install", "indy-setup", "hal2"),
                                     ("octane-audio-install", "octane-vga-setup", "rad1")):
            with self.subTest(check):
                r, log, bat, _, _ = self.run_branch(check, setup)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertIsNone(bat)
                self.assertEqual(log, [f"setup_disk {setup} /h.dll", f"audio_install_disk {driver}",
                                       f"bench_put /o/oemsetup.inf /o/{driver}.sys /o/{driver}.dll", "prov=disk/provenance.toml"])

    def test_a_jazz_made_disks_choices_are_refused_for_the_o2_and_indy_too(self):
        for check, setup, var in (("o2-desktop", "o2-setup", "PUNT"), ("indy-gdi-scene", "indy-setup", "REF"), ("o2-desktop", "o2-setup", "DISPLAY_MODE")):
            with self.subTest(check, var=var):
                r, log, _, _, _ = self.run_branch(check, setup, **{var: "1"})
                self.assertEqual((r.returncode, log), (2, []))
                self.assertIn(var, r.stderr)

    def test_the_dump_profile_and_os_type_checks_run_origin200_desktops_disk_through_the_bench_inf(self):
        r, log, bat, _, _ = self.run_branch("origin200-desktop", "rad4-setup", dump="1")
        self.assertEqual(bat, b"@echo off\r\nD:\\stopdesk.exe\r\n")
        self.assertIn("bench_put /o/BENCH.BAT /o/stopdesk.exe", log)
        r, log, bat, _, _ = self.run_branch("origin200-desktop", "rad4-setup", profile="1")
        self.assertEqual(bat, b"@echo off\r\nD:\\proftest.exe\r\n")
        r, log, bat, _, _ = self.run_branch("origin200-desktop", "rad4-setup", os_type="1")
        self.assertIn(b"D:\\os_type.exe irix /y >>D:\\OSTYPE.LOG", bat)
        self.assertIn("bench_put /o/BENCH.BAT /o/os_type.exe", log)
        self.assertFalse([l for l in log if l.startswith("ctr")])
        r, log, bat, _, _ = self.run_branch("origin300-desktop", "origin300-setup", os_type="1")
        self.assertIn(b"D:\\os_type.exe irix /y >>D:\\OSTYPE.LOG", bat)
        self.assertIn("bench_put /o/BENCH.BAT /o/os_type.exe", log)
        self.assertFalse([l for l in log if l.startswith("ctr")])

    def test_the_return_check_stages_the_batch_that_restarts_into_the_proms_menu_once(self):
        r, log, bat, _, _ = self.run_branch("origin300-prom-desktop", "origin300-setup", ret="1")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn(b"D:\\os_type.exe irix /y /stage >>D:\\OSTYPE.LOG", bat)
        self.assertIn("bench_put /o/BENCH.BAT /o/os_type.exe", log)

    def test_the_dump_check_edits_no_registry(self):
        r, log, _, _, _ = self.run_branch("origin200-desktop", "rad4-setup", dump="1")
        self.assertEqual([l for l in log if l.startswith("ctr")], [])

    def test_nothing_here_calls_devrefresh_or_bigdisk_or_copies_a_microsoft_file(self):
        for word in ("devrefresh", "bigdisk", "FRAMEBUF", "framebuf", "refresh_args"):
            self.assertNotIn(word, self.BRANCH)

    def test_a_choice_that_only_a_jazz_made_disk_takes_is_refused_before_anything_runs(self):
        for var in ("DISPLAY_MODE", "KONA_DLL", "MGRAS_DLL", "REF"):
            with self.subTest(var):
                r, log, _, _, _ = self.run_branch("onyx2-kona-desktop", "onyx2-setup", **{var: "x"})
                self.assertEqual((r.returncode, log), (2, []))
                self.assertIn(var, r.stderr)

    def test_bigdisk_and_its_disk_options_are_gone_for_every_port(self):
        code = "".join(l for l in self.BOOT.splitlines(True) if not l.lstrip().startswith("#"))
        for word in ("bigdisk", "disk_env", "KERNEL_MP", "hivepatch", "/installed.raw"):
            self.assertNotIn(word, code)
        for gone in ("ip27/guest/bigdisk.sh", "ip27/guest/hivepatch.py", "ip27/guest/test_hivepatch.py"):
            self.assertFalse((HERE.parent.parent / gone).exists(), gone)
        self.assertNotIn("test_hivepatch", (HERE.parent / "toolchain/build-all.sh").read_text())

    def test_a_check_with_neither_a_setup_disk_nor_an_install_disk_is_refused_not_given_another(self):
        self.assertRegex(self.BOOT, r'(?m)^else\n  echo "boot: \$check has no NT disk to boot" >&2; exit 2\nfi$')


class Ip22Ip32DispatchTest(unittest.TestCase):
    """ip22_ip32_setup_for names the Setup check an Indy, Indigo2 or O2 check boots, or refuses with what is missing."""
    BOOT = (HERE / "boot").read_text()
    FUNCS = boot_funcs("setup_src", "express_files", "ip22_ip32_setup_for")
    MAPPED = {
        "indy-desktop": "indy-setup", "indy-prom-desktop": "indy-setup", "indy-serial": "indy-setup", "indy-restart": "indy-setup", "indy-gdi-scene": "indy-setup",
        "indy-gl-scene": "indy-setup", "indy-stop": "indy-setup", "indy-audio-install": "indy-setup",
        "indigo2-desktop": "indigo2-setup", "indigo2-prom-desktop": "indigo2-setup", "indigo2-express-desktop": "indigo2-express-setup",
        "indy-net": "indy-setup", "indigo2-net": "indigo2-setup", "indigo2-serial": "indigo2-setup",
        "indigo2-gdi": "indigo2-setup", "indigo2-stop": "indigo2-setup", "indigo2-audio-install": "indigo2-setup",
        "indigo2-restart": "indigo2-setup", "indigo2-gl-scene": "indigo2-setup",
        "o2-desktop": "o2-setup", "o2-prom-desktop": "o2-setup", "o2-audio-install": "o2-setup",
        "o2-gdi-scene-8": "o2-setup", "o2-stop": "o2-setup", "o2-gdi-scene-16": "o2-16-setup",
        "o2-gdi-scene-32": "o2-32-setup", "o2-gl-scene": "o2-32-setup", "o2-gl-tri": "o2-32-setup",
        "o2-net": "o2-setup", "o2-serial": "o2-setup",
    }
    # boot rewrites these to o2-prom-desktop before it dispatches; the dualboot halves are verified by the dualboot run and never booted on their own
    REWRITTEN = ("o2-r10000-prom-desktop", "o2-net-node", "o2-prom-dualboot", "o2-prom-dualboot-irix-half", "o2-prom-dualboot-mismatch", "o2-prom-dualboot-mismatch-autoload")
    # the Setup checks that exist on the repository: indigo2-setup has no check file yet
    HAVE = {"indy-setup", "o2-setup", "o2-16-setup", "o2-32-setup"}

    def names(self):
        return {f.stem for f in CHECKS.glob("*.toml") if re.match(r"(o2|indy|indigo2)-", f.stem) and not f.stem.endswith("-setup") and f.stem not in self.REWRITTEN}

    def run_for(self, check, have=None, answers=True, install_disk=None, provenance=False):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            r, here = d / "repo", d / "here"
            (here / "checks").mkdir(parents=True)
            if answers:
                for setup in ("indy-setup", "indigo2-setup", "indigo2-express-setup", "o2-setup", "o2-16-setup", "o2-32-setup"):
                    src = subprocess.run(["bash", "-c", self.FUNCS + f"setup_src {setup}"], capture_output=True, text=True).stdout.strip()
                    (r / src).mkdir(parents=True, exist_ok=True)
                    (r / src / "manifest.toml").write_text("")
            for n in (self.HAVE if have is None else have):
                (here / "checks" / f"{n}.toml").write_text("")
            env = dict(os.environ)
            env.pop("INSTALL_DISK", None)
            (d / "express").mkdir()
            for n in ("gr2hq2", "gr2ge7", "gr2t60", "gr2t72"):
                (d / "express" / n).write_text("")
            env["EXPRESS_FILES"] = str(d / "express")
            if install_disk:
                (d / "run").mkdir()
                (d / "run/big.img").write_text("")
                if provenance:
                    (d / "run/provenance.toml").write_text("recorded = true\n")
                env["INSTALL_DISK"] = str(d / "run/big.img")
            return subprocess.run(["bash", "-c", f'repo={r} here={here}\n{self.FUNCS}ip22_ip32_setup_for {check} && echo "setup=[$setup_check]"'],
                                  capture_output=True, text=True, env=env)

    def test_each_mapped_check_boots_the_setup_check_that_made_its_display(self):
        for check, setup in self.MAPPED.items():
            with self.subTest(check):
                r = self.run_for(check, have=set(self.MAPPED.values()))
                self.assertEqual((r.returncode, r.stdout.strip()), (0, f"setup=[{setup}]"), r.stderr)

    def test_every_check_file_is_mapped_or_refused_by_name(self):
        self.assertTrue(set(self.MAPPED) <= self.names())
        for check in sorted(self.names()):
            with self.subTest(check):
                r = self.run_for(check, have=set(self.MAPPED.values()))
                self.assertNotIn("is not an Indy", r.stderr)
                if check in self.MAPPED:
                    self.assertEqual(r.returncode, 0, r.stderr)
                else:
                    self.assertEqual(r.returncode, 2)
                    self.assertTrue(r.stderr.startswith(f"boot: {check} boots a disk NT Setup made"), r.stderr)
                    self.assertTrue(r.stderr.strip().endswith("Not run."), r.stderr)

    def test_a_refused_check_file_says_so_and_a_mapped_one_does_not(self):
        for check in self.names():
            with self.subTest(check):
                about = tomllib.loads((CHECKS / f"{check}.toml").read_text())["about"]
                self.assertEqual(about.startswith("Refused by tools/bootcheck/boot"), check not in self.MAPPED)

    def test_the_indigo2_is_refused_until_its_setup_check_file_exists(self):
        for check in ("indigo2-desktop", "indigo2-prom-desktop"):
            r = self.run_for(check)
            self.assertEqual(r.returncode, 2)
            self.assertIn("the check file indigo2-setup.toml", r.stderr)
            self.assertNotIn("indy-setup", r.stderr)

    def test_what_no_setup_installs_is_refused_and_says_which_driver(self):
        for check, word in (("o2-ntdll", "display driver"),):
            with self.subTest(check):
                r = self.run_for(check, have=set(self.MAPPED.values()))
                self.assertEqual(r.returncode, 2)
                self.assertIn(word, r.stderr)

    def test_a_setup_check_without_its_check_file_or_answer_set_is_refused_naming_it(self):
        r = self.run_for("o2-desktop", have=set())
        self.assertEqual(r.returncode, 2)
        self.assertIn("the check file o2-setup.toml", r.stderr)
        r = self.run_for("indy-desktop", answers=False)
        self.assertEqual(r.returncode, 2)
        self.assertIn("ip22/setup (it has no manifest.toml)", r.stderr)

    def test_an_audio_check_boots_only_an_install_disk_with_its_provenance(self):
        for check in ("o2-audio", "indy-audio"):
            with self.subTest(check):
                r = self.run_for(check)
                self.assertEqual(r.returncode, 2)
                self.assertIn(f"run {check}-install", r.stderr)
                r = self.run_for(check, install_disk=True)
                self.assertEqual(r.returncode, 2)
                self.assertIn("provenance.toml of INSTALL_DISK", r.stderr)
                r = self.run_for(check, install_disk=True, provenance=True)
                self.assertEqual((r.returncode, r.stdout.strip()), (0, "setup=[]"), r.stderr)

    def test_a_check_of_another_family_is_not_dispatched(self):
        r = self.run_for("origin300-desktop")
        self.assertEqual(r.returncode, 2)
        self.assertIn("is not an Indy", r.stderr)

    def test_each_o2_depth_has_its_own_answer_set_and_the_server_its_cd(self):
        funcs = boot_funcs("setup_src", "setup_cd")
        for check, src in (("o2-setup", "ip32/setup"), ("o2-16-setup", "ip32/setup-16"), ("o2-32-setup", "ip32/setup-32"), ("o2-server-setup", "ip32/setup-server")):
            with self.subTest(check):
                r = subprocess.run(["bash", "-c", funcs + f'NT_KITS=/k\nsetup_src {check}; setup_cd {check}'], capture_output=True, text=True)
                want = "NTSVR40C.iso" if check == "o2-server-setup" else "NTWKS40A.iso"
                self.assertEqual(r.stdout.split(), [src, f"/k/ftp.zx.net.nz/Media/Microsoft/{want}"], r.stderr)
                self.assertTrue((HERE.parent.parent / src / "manifest.toml").exists())
                self.assertTrue((CHECKS / f"{check}.toml").exists())

    def test_the_scene_and_stop_checks_start_the_bench_program_of_their_display(self):
        for check, bench in (("o2-gdi-scene-8", "bench=gdiscene.exe"), ("o2-gdi-scene-16", "bench=gdiscene.exe"), ("o2-gdi-scene-32", "bench=gdiscene.exe"),
                             ("o2-stop", 'bench="stopdesk.exe ack"'), ("o2-gl-scene", "bench=glscene.exe"), ("o2-gl-tri", 'bench="glscene.exe tri"')):
            with self.subTest(check):
                line = next(l for l in self.BOOT.splitlines() if re.match(r"\s+(o2-[a-z0-9|-]+)\)", l) and re.match(r"\s+(o2-[a-z0-9|-]+)\)", l).group(1).split("|").count(check) and "bench" in l)
                self.assertIn(bench, line)
        self.assertIn('cp "$BUILD/drivers/crimegl-bench.dll"', self.BOOT)

    def test_boot_dispatches_before_it_builds_anything_and_asks_for_no_installed_disk(self):
        text = self.BOOT
        self.assertLess(text.index('ip22_ip32_setup_for "$check" || exit 2'), text.index("o2k_rad4km="))
        self.assertNotIn("INSTALLED:?", text)
        with tempfile.TemporaryDirectory() as d:
            for check in sorted(self.names()):
                with self.subTest(check):
                    env = dict(PATH="/usr/bin:/bin", WORK=str(pathlib.Path(d) / "w"), BUILD=d, NT_KITS=d)
                    r = subprocess.run(["bash", str(HERE / "boot"), check], env=env, capture_output=True, text=True)
                    self.assertNotEqual(r.returncode, 0)
                    self.assertNotIn("INSTALLED", r.stderr)

    def test_the_o2_and_indy_checks_no_longer_use_a_refresh_or_the_installed_disk(self):
        text = "".join(l for l in self.BOOT.splitlines(True) if not l.lstrip().startswith("#"))
        self.assertNotIn("devrefresh_files", text)
        self.assertNotIn("AIC78XX", text)


class InstallDiskBranchTest(unittest.TestCase):
    """The disk an audio-install check left is booted with the provenance that sat beside it."""
    BOOT = (HERE / "boot").read_text()
    BRANCH = re.search(r'^if \[ -n "\$\{INSTALL_DISK:-\}" \]; then\n.*?(?=^elif)', BOOT, re.S | re.M).group(0)

    def run_branch(self, check, provenance=True):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "run").mkdir()
            (d / "run/big.img").write_text("disk")
            if provenance:
                (d / "run/provenance.toml").write_text("recorded = true\n")
            pre = f'check={check} out={d}/out INSTALL_DISK={d}/run/big.img\nrecord_input() {{ echo record_input >>{d}/log; }}\n'
            r = subprocess.run(["bash", "-c", pre + self.BRANCH + f'elif false; then :\nfi\necho "prov=${{BOOTCHECK_PROVENANCE#$out/}}" >>{d}/log\n'],
                               capture_output=True, text=True, env={k: v for k, v in os.environ.items() if k != "BOOTCHECK_PROVENANCE"})
            log = (d / "log").read_text().splitlines() if (d / "log").exists() else []
            return r, log, (d / "out/disk/big.img").read_text() if (d / "out/disk/big.img").exists() else None, (d / "out/disk/provenance.toml").exists()

    def test_the_disk_and_its_provenance_are_copied_and_the_verdict_reads_the_copy(self):
        r, log, disk, prov = self.run_branch("indy-audio")
        self.assertEqual((r.returncode, disk, prov, log), (0, "disk", True, ["prov=disk/provenance.toml"]))

    def test_the_o2_audio_check_takes_the_recording_input_the_other_does_not(self):
        self.assertEqual(self.run_branch("o2-audio")[1], ["record_input", "prov=disk/provenance.toml"])


class AudioInstallDiskTest(unittest.TestCase):
    """audio_install_disk builds the OEM driver disk's files for D: of the run's copy."""

    def run_fn(self, driver):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "repo/drivers" / driver).mkdir(parents=True)
            (d / "repo/drivers" / driver / "oemsetup.inf").write_text("[Version]\nSignature=$Windows NT$\n")
            (d / "build/drivers").mkdir(parents=True)
            (d / "build/tests").mkdir()
            for f in (f"drivers/{driver}.sys", f"drivers/{driver}.dll", "tests/audiotool.exe"):
                (d / "build" / f).write_text("x")
            (d / "here/checks").mkdir(parents=True)
            (d / "here/bootcheck").write_text('#!/bin/sh\necho "$@" >>"$OUT/bootcheck.log"\n')
            (d / "here/bootcheck").chmod(0o755)
            (d / "out").mkdir()
            script = (f'repo={d}/repo BUILD={d}/build here={d}/here out={d}/out toml=x-audio-install\n' + boot_funcs("audio_install_disk")
                      + f'audio_install_disk {driver}\necho "$audio_files"')
            r = subprocess.run(["bash", "-c", script], capture_output=True, text=True, env={**os.environ, "OUT": str(d / "out")})
            files = sorted(p.name for p in (d / "out").iterdir())
            return r, files, (d / "out/oemsetup.inf").read_bytes(), (d / "out/bootcheck.log").read_text()

    def test_the_inf_gets_crlf_line_ends_and_the_files_and_tag_are_staged(self):
        for driver in ("maceaud", "hal2"):
            with self.subTest(driver):
                r, files, inf, log = self.run_fn(driver)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual(inf, b"[Version]\r\nSignature=$Windows NT$\r\n")
                self.assertEqual(files, sorted(["oemsetup.inf", f"{driver}.sys", f"{driver}.dll", "sgiaudio", "audiotool.exe", "bootcheck.log"]))
                self.assertIn("audio-make", log)
                self.assertEqual(r.stdout.split(), ["/o/oemsetup.inf", f"/o/{driver}.sys", f"/o/{driver}.dll", "/o/sgiaudio", "/o/tone.wav", "/o/audiotool.exe"])


class Origin200DesktopDisplayTest(unittest.TestCase):
    """What the Origin 200 desktop checks keep from before: the devarc read of the disk, and the proof crops that leave out the computer name."""
    BOOT = (HERE / "boot").read_text()
    CHECKS = ("origin200-desktop", "origin200-prom-desktop")

    def test_the_desktop_reads_its_disk_through_devarc_not_a_ram_disk(self):
        line = re.search(r'^\[ \$ramdisk = 0 \] \|\| \{ echo "boot: RAMDISK=1 [^\n]*$', self.BOOT, re.M).group(0)
        for ramdisk, code in ((1, 2), (0, 0)):
            r = subprocess.run(["bash", "-c", f"check=origin200-desktop ramdisk={ramdisk}\n{line}"], capture_output=True, text=True)
            self.assertEqual(r.returncode, code, (ramdisk, r.stderr))

    def test_the_vga_setup_answer_file_has_no_display_entry_and_the_rad4_one_has_it(self):
        sif = (HERE.parent.parent / "ip27/setup/winnt.sif").read_text()
        self.assertNotIn("[DisplayDrivers]", sif)
        self.assertIn("XResolution = 800", sif)
        self.assertIn("[DisplayDrivers]", (HERE.parent.parent / "ip27/setup-rad4/winnt.sif").read_text())

    def test_the_proof_crops_leave_out_the_computer_name_and_the_product_id(self):
        for check in self.CHECKS:
            with self.subTest(check):
                toml = bc.tomllib.loads((HERE / "checks" / f"{check}.toml").read_text())
                self.assertIn("rad4-setup", toml["about"])
                crops = {(p["name"], tuple(p["crop"])) for p in toml["proof"]}
                self.assertEqual(crops & {("winmsd-version", (426, 290, 428, 88)), ("winmsd-system", (426, 290, 428, 88))}, set())
                self.assertIn(("winmsd-version", (426, 310, 428, 68)), crops)
                self.assertEqual([s["crop"] for s in toml["screen"] if s["shot"] == "winmsd-version"], [[458, 545, 220, 34]])


class Onyx2SetupWiringTest(unittest.TestCase):
    """onyx2-setup: the Setup check the Onyx2 pipe checks boot, with the machine its desktop check has."""
    BOOT = (HERE / "boot").read_text()

    def fn(self, *names):
        return "".join(re.search(rf"^{n}\(\) \{{\n.*?^\}}\n", self.BOOT, re.S | re.M).group(0) for n in names)

    def test_it_reads_its_own_answer_set_and_the_workstation_cd(self):
        out = subprocess.run(["bash", "-c", "repo=/r NT_KITS=/k\n" + self.fn("setup_src", "setup_dir", "setup_cd") + "setup_src onyx2-setup; setup_dir onyx2-setup; setup_cd onyx2-setup"],
                             capture_output=True, text=True, check=True).stdout.split()
        self.assertEqual(out, ["ip27/setup-onyx2", "/r/ip27/setup-onyx2", "/k/ftp.zx.net.nz/Media/Microsoft/NTWKS40A.iso"])

    def test_its_machine_is_the_onyx2_rack_with_the_pipe_and_no_vga_card(self):
        out = subprocess.run(["bash", "-c", self.fn("setup_profile") + 'eval "$(setup_profile onyx2-setup)"\nfor v in port machine nfeatures ssmp card stage; do echo "$v=${!v}"; done'],
                             capture_output=True, text=True, check=True).stdout
        p = dict(l.split("=", 1) for l in out.splitlines())
        self.assertEqual(p, {"port": "ip27", "machine": "onyx2,topology=onyx2-rack,nodes=1", "nfeatures": ",origin2000,kona-display", "ssmp": "1",
                             "card": "-device sgi-kona,slot=io3,product=ir3", "stage": "ip27,origin2000,kona-display"})

    def test_the_display_it_hashes_into_the_key_is_kona_sys_and_the_branch_checks_the_installed_display(self):
        self.assertIn("build:kona.sys", (HERE.parent.parent / "ip27/setup-onyx2/manifest.toml").read_text())
        self.assertNotIn("onyx2-setup) f=$BUILD/drivers/kona.sys", self.BOOT, "the display is named by its manifest, not by a role")
        self.assertIn('[ $check != onyx2-setup ] || ctr sh /src/tools/ntsetup/checkdisplay /o/media/disk.raw kona', self.BOOT)
        self.assertNotIn("displaysys=$BUILD/drivers/kona.sys", self.BOOT)

    def test_boot_runs_it_as_a_setup_check_and_asks_for_no_installed_disk(self):
        self.assertRegex(self.BOOT, r"case \$check in origin200-setup\|origin200-mp-setup\|rad4-setup\|onyx2-setup\|")
        with tempfile.TemporaryDirectory() as d:
            env = dict(PATH="/usr/bin:/bin", WORK=str(pathlib.Path(d) / "w"), BUILD=d, NT_KITS=d)
            r = subprocess.run(["bash", str(HERE / "boot"), "onyx2-setup"], env=env, capture_output=True, text=True)
            self.assertNotEqual(r.returncode, 0)
            self.assertNotIn("INSTALLED", r.stderr)


class OriginSetupAnswerSetsTest(unittest.TestCase):
    """The answer-file directories the Origin Setup checks install from, and the disk layout the tools read."""
    BOOT = (HERE / "boot").read_text()

    def test_setup_dir_names_the_answer_files_each_origin_setup_check_installs_from(self):
        src = re.search(r"^setup_src\(\) \{\n.*?^\}\n", self.BOOT, re.S | re.M).group(0)
        fn = re.search(r"^setup_dir\(\) \{\n.*?^\}\n", self.BOOT, re.S | re.M).group(0)
        for check, dirname in (("origin200-setup", "ip27/setup"), ("origin2000-setup", "ip27/setup-vga"), ("origin2000-mp2-setup", "ip27/setup-mp"), ("rad4-setup", "ip27/setup-rad4")):
            # the stamp reads the directory the Setup run hands to prepare as SETUP
            r = subprocess.run(["bash", "-c", src + f"setup_src {check}"], capture_output=True, text=True)
            self.assertEqual(r.stdout.strip(), dirname)
            r = subprocess.run(["bash", "-c", "repo=/r\n" + fn + f"setup_dir {check}"], capture_output=True, text=True)
            self.assertEqual(r.stdout.strip(), "/r/" + dirname)

    def test_the_setup_disk_layout_puts_d_at_the_sector_the_tools_read(self):
        loader = importlib.machinery.SourceFileLoader("devrefresh", str(HERE.parent / "ntsetup" / "devrefresh"))
        devrefresh = importlib.util.module_from_spec(importlib.util.spec_from_loader("devrefresh", loader))
        loader.exec_module(devrefresh)
        entry = lambda typ, start, size: struct.pack("<B3sB3sII", 0, b"\0\0\0", typ, b"\0\0\0", start, size)
        with tempfile.TemporaryDirectory() as d:
            disk = pathlib.Path(d, "disk.raw")
            mbr = bytearray(512)
            mbr[446:462], mbr[462:478], mbr[510:] = entry(6, 32, 12256), entry(5, 12288, 4182016), b"\x55\xaa"
            ebr = bytearray(512)
            ebr[446:462], ebr[510:] = entry(6, 32, 4181984), b"\x55\xaa"
            with open(disk, "wb") as f:
                f.write(mbr)
                f.seek(12288 * 512)
                f.write(ebr)
            self.assertEqual(devrefresh.partitions(str(disk)), (32 * 512, 12320 * 512))
        self.assertIn("12320", (HERE.parent / "ntsetup" / "mkdisk.sh").read_text())


class LintTest(unittest.TestCase):
    CALL = "  ctr python3 /src/tools/ntsetup/devrefresh /o/disk/big.img --hal /o/hal.dll\n"

    def test_a_check_file_that_names_devrefresh_fails(self):
        got = bc.lint_problems({"checks/x.toml": 'name = "x"\nsetup = "devrefresh --hal h"\n'}, "")
        self.assertEqual(len(got), 1)
        self.assertIn("checks/x.toml:2", got[0])

    def test_a_check_file_that_does_not_name_it_passes(self):
        self.assertEqual(bc.lint_problems({"checks/x.toml": 'about = "kept and refreshed"\n'}, ""), [])

    def test_boot_may_keep_the_calls_it_has_and_no_more(self):
        self.assertEqual(bc.lint_problems({}, self.CALL * bc.LEGACY_BOOT_DEVREFRESH), [])
        got = bc.lint_problems({}, self.CALL * (bc.LEGACY_BOOT_DEVREFRESH + 1))
        self.assertEqual(len(got), 1)
        self.assertIn("boot calls devrefresh", got[0])

    def test_a_comment_that_names_the_tool_is_not_a_call(self):
        self.assertEqual(bc.lint_problems({}, "# tools/ntsetup/devrefresh puts files on a copy\n" * 20), [])

    def test_a_check_file_that_sets_a_station_address_fails(self):
        for text in ('env = "NET_MAC=080069e10000"\n', 'reg = "NetworkAddress"\n'):
            got = bc.lint_problems({"checks/o2-net.toml": text}, "")
            self.assertEqual(len(got), 1, text)
            self.assertIn("station address", got[0])

    def test_a_check_named_as_an_override_test_may_set_it(self):
        self.assertEqual(bc.lint_problems({"checks/o2-net-address-override.toml": 'env = "NET_MAC=0a0000000001"\n'}, ""), [])

    def test_boot_may_not_set_net_mac_unless_the_line_is_marked(self):
        got = bc.lint_problems({}, "  disk_env+=(NET_SYS=/o/a.sys NET_MAC=080069e10000)\n")
        self.assertEqual(len(got), 1)
        self.assertIn("boot:1", got[0])
        self.assertEqual(bc.lint_problems({}, "  # NET_MAC=080069e10000 was invented\n"), [])
        self.assertEqual(bc.lint_problems({}, "  disk_env+=(NET_MAC=0a0000000001) # netaddr-override\n"), [])

    def test_boot_may_not_pin_the_guest_clock(self):
        got = bc.lint_problems({}, '  qemu_extra="-device usb-kbd -rtc base=2026-11-25T11:30:00,clock=vm"\n')
        self.assertEqual(len(got), 1)
        self.assertIn("pins the guest clock", got[0])
        self.assertEqual(bc.lint_problems({}, "# no -rtc base= here\n"), [])
        self.assertEqual(bc.lint_problems({}, '  qemu_extra="-rtc clock=vm"\n'), [])

    def test_the_repository_passes_and_the_ceiling_is_the_number_of_calls_boot_has(self):
        boot = (HERE / "boot").read_text()
        files = {str(f): f.read_text() for f in (HERE / "checks").glob("*.toml")}
        self.assertEqual(bc.lint_problems(files, boot), [])
        self.assertEqual(len([l for l in boot.splitlines() if bc.DEVREFRESH_CALL.search(l)]), bc.LEGACY_BOOT_DEVREFRESH)

    def test_the_command_exits_1_for_a_failing_check_file(self):
        with tempfile.TemporaryDirectory() as d:
            c = pathlib.Path(d, "bad.toml")
            c.write_text('name = "bad"\nrun = "devrefresh"\n')
            r = subprocess.run([sys.executable, str(HERE / "bootcheck"), "lint", str(c)], capture_output=True, text=True)
        self.assertEqual(r.returncode, 1)
        self.assertIn("lint: FAILED", r.stdout)


class DevrefreshCallSitesTest(unittest.TestCase):
    """Every boot branch that runs devrefresh points the verdict at the edited disk's provenance."""
    BOOT = (HERE / "boot").read_text()

    def test_boot_calls_devrefresh_nowhere(self):
        self.assertEqual([l for l in self.BOOT.splitlines() if "ntsetup/devrefresh" in l and not l.lstrip().startswith("#")], [])

    def test_each_copy_of_a_setup_disk_takes_its_provenance_along(self):
        copies = [l for l in self.BOOT.splitlines() if 'cp --sparse=always "$setup_disk_path"' in l]
        self.assertEqual(len(copies), 1)  # use_setup_disk, which the PIC block and the common branch both call
        for l in copies:
            self.assertIn('cp "${setup_disk_path%/*}/provenance.toml" "$out/disk/"', l)


class BootFunctionTest(unittest.TestCase):
    """`boot`'s d_offset and clear_screens, run on their own."""

    def setUp(self):
        text = (HERE / "boot").read_text()
        self.funcs = "".join(re.search(rf"^{name}\(\) \{{\n.*?^\}}\n", text, re.S | re.M).group(0) for name in ("d_offset",))
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = pathlib.Path(tmp.name)

    def sh(self, call):
        return subprocess.run(["bash", "-c", f"set -eu\nout=/o\n{self.funcs}\n{call}"], capture_output=True, text=True)

    def disk(self, *entries, ebr=None, ebr_at=0):
        """A disk file with MBR entries (index, type, start) and optionally an extended boot record at sector ebr_at holding one logical drive."""
        def ent(typ, start):
            return struct.pack("<B3sB3sII", 0, b"\0" * 3, typ, b"\0" * 3, start, 1000)
        mbr = bytearray(512)
        for i, (typ, start) in enumerate(entries):
            mbr[446 + 16 * i:462 + 16 * i] = ent(typ, start)
        path = self.dir / "disk.raw"
        with open(path, "wb") as f:
            f.write(mbr)
            if ebr is not None:
                f.seek(ebr_at * 512)
                f.write(b"\0" * 446 + ent(6, ebr))
        return str(path)

    def test_clear_screens_removes_the_last_runs_screens_and_keeps_the_disk(self):
        text = (HERE / "boot").read_text()
        fn = re.search(r"^clear_screens\(\) \{.*?\}\n", text, re.S | re.M).group(0)
        out = self.dir / "out"
        for f in ("logon.ppm", "desktop.png", "devarc/gate.ppm", "disk/big.img", "serial.log", "disk/keep.png"):
            (out / f).parent.mkdir(parents=True, exist_ok=True)
            (out / f).write_bytes(b"x")
        r = subprocess.run(["bash", "-c", f"set -eu\n{fn}\nclear_screens {out}"], capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        left = sorted(str(f.relative_to(out)) for f in out.rglob("*") if f.is_file())
        self.assertEqual(left, ["disk/big.img", "disk/keep.png", "serial.log"])

    def test_boot_clears_the_screens_before_the_first_run_step(self):
        text = (HERE / "boot").read_text()
        self.assertLess(text.index('clear_screens "$out"'), text.index("DEVARC_SHOTS"))

    def test_d_is_the_second_partition_of_the_bigdisk_image(self):
        d = self.disk((1, 32), (6, 4128))
        self.assertEqual(self.sh(f"d_offset {d}").stdout.strip(), str(4128 * 512))

    def test_d_is_the_first_logical_drive_of_a_setup_disk(self):
        d = self.disk((6, 32), (5, 12288), ebr=32, ebr_at=12288)
        self.assertEqual(self.sh(f"d_offset {d}").stdout.strip(), str(12320 * 512))


class O2DualBootVerdictTest(unittest.TestCase):
    """The verdict of each o2-prom-dualboot half fails on a missing or an unwanted os_type notice."""
    NOTICE_NT = 'os_type is "nt" and this machine started in IRIX mode.\nset the CPU module for Windows NT (little-endian)\n'
    NOTICE_IRIX = 'os_type is "irix" and this machine started in Windows NT mode.\nset the CPU module for IRIX (big-endian)\n'

    def problems(self, name, text):
        check = bc.tomllib.loads((CHECKS / f"{name}.toml").read_text())
        check.pop("screen", None), check.pop("proof", None), check.pop("begin_logon", None), check.pop("differs", None)
        with tempfile.TemporaryDirectory() as d:
            log = pathlib.Path(d) / "log"
            log.write_text(text)
            return bc.verify(check, log, {})

    def test_a_mismatch_half_fails_without_the_notice(self):
        for name, notice, tail in (("o2-prom-dualboot-mismatch", self.NOTICE_NT, "System Maintenance Menu\nOption? "),
                                   ("o2-prom-dualboot-mismatch-autoload", self.NOTICE_IRIX, "Starting up the system\n")):
            log = "Running power-on diagnostics\n"
            self.assertEqual(self.problems(name, log + notice + tail), [], name)
            self.assertTrue(self.problems(name, log + tail), name)

    def test_the_autoload_notice_must_come_before_the_autoboot_starts(self):
        name = "o2-prom-dualboot-mismatch-autoload"
        self.assertTrue(self.problems(name, "Running power-on diagnostics\nStarting up the system\n" + self.NOTICE_IRIX))

    def test_a_matching_half_fails_with_a_notice(self):
        irix = "Running power-on diagnostics\nSystem Maintenance Menu\nCommand Monitor.\nos_type=irix\n"
        irix += 'os_type must be "irix" or "nt".\nos_type=irix\n'
        self.assertEqual(self.problems("o2-prom-dualboot-irix-half", irix), [])
        self.assertTrue(self.problems("o2-prom-dualboot-irix-half", self.NOTICE_NT + irix))
        nt = bc.tomllib.loads((CHECKS / "o2-prom-dualboot.toml").read_text())
        with tempfile.TemporaryDirectory() as d:
            log = pathlib.Path(d) / "log"
            for text, want in (("Starting up the system\n", 0), (self.NOTICE_IRIX + "Starting up the system\n", 1)):
                log.write_text(text)
                self.assertEqual(len(bc.verify({"name": "t", "absent": nt["absent"]}, log, {})), want)

    def test_every_half_has_its_own_check_file_and_the_boot_script_runs_it(self):
        boot = (HERE / "boot").read_text()
        for half in ("irix-half", "mismatch", "mismatch-autoload"):
            self.assertTrue((CHECKS / f"o2-prom-dualboot-{half}.toml").exists())
            self.assertIn(half, boot)
        self.assertNotIn("nt-half", boot)


class NetworkChecksTest(unittest.TestCase):
    """origin200-net and origin2000-net run the same ping test, on their own machines."""
    BOOT = (HERE / "boot").read_text()

    def case(self, check):
        return re.search(r"^%s\) (.*?)(?=^\S[^\n]*\) |^[a-z0-9|-]+\) )" % check, self.BOOT, re.S | re.M).group(1)

    def test_origin2000_net_is_the_one_node_origin_2000_with_the_origin_200_nets_wiring(self):
        a, b = self.case("origin200-net"), self.case("origin2000-net")
        self.assertIn("machine=origin2000,topology=origin2000-deskside,nodes=1,baseio-preset=io6g", b)
        self.assertNotIn("machine=", a)
        for want in ("serial=net", "-nic tap,id=n0,ifname=tap0", "filter-dump", "display5,origin2000"):
            self.assertIn(want, b)

    def test_origin2000_net_has_a_check_file_that_wants_ten_replies_both_ways(self):
        a = tomllib.loads((CHECKS / "origin200-net.toml").read_text())
        b = tomllib.loads((CHECKS / "origin2000-net.toml").read_text())
        self.assertEqual(b["name"], "origin2000-net")
        self.assertEqual(b["run"], "tools/bootcheck/boot origin2000-net")
        self.assertEqual(b["blob"], a["blob"])


class Ip35Ip30DispatchTest(unittest.TestCase):
    """ip35_ip30_setup_for names the Setup check an Origin 300 family, Fuel, Octane or Octane2 check boots, or refuses with what is missing."""
    BOOT = (HERE / "boot").read_text()
    FUNCS = boot_funcs("setup_src", "ip35_ip30_setup_for")
    # a check -> the Setup check whose disk it boots; "" is a check that boots no NT disk
    MAPPED = {
        "origin300-desktop": "origin300-setup",
        "origin350-mp-prom-desktop": "origin350-setup", "origin350-mp-prom-desktop-server": "origin350-server-setup",
        "origin350-prom-desktop": "origin350-up-setup", "origin350-prom-boot": "origin350-up-setup", "origin350-net": "origin350-up-setup", "origin350-serial": "origin350-up-setup",
        "tezro-prom-desktop": "tezro-up-setup", "tezro-two-pic-desktop": "tezro-up-setup", "onyx350-prom-desktop": "onyx350-up-setup", "onyx350-usb": "onyx350-usb-setup",
        "tezro-net": "tezro-up-setup", "tezro-serial": "tezro-up-setup", "tezro-audio": "tezro-audio-up-setup", "onyx350-net": "onyx350-up-setup", "onyx350-serial": "onyx350-up-setup",
        "fuel-prom-desktop": "fuel-setup", "fuel-head-e-isp": "fuel-isp-setup", "fuel-net": "fuel-setup", "origin300-net": "origin300-usb-setup",
        "origin300-prom-desktop": "origin300-usb-setup", "origin300-usb": "origin300-usb-setup", "origin300-mp-logon": "origin300-usb-setup",
        "fuel-vpro-desktop": "fuel-vpro-setup", "fuel-vpro-stop": "fuel-vpro-setup", "fuel-vpro-stop-cut": "fuel-vpro-setup",
        "octane-desktop": "octane-vga-setup", "octane-prom-desktop": "octane-vga-setup", "octane-logon": "octane-vga-setup", "octane-audio-install": "octane-vga-setup",
        "octane2-desktop": "octane2-vga-setup",
        "octane-impact-desktop": "octane-setup", "octane-impact-stop": "octane-setup",
        "octane2-vpro-desktop": "octane2-setup", "octane2-vpro-gdi-scene": "octane2-setup", "octane2-vpro-stop": "octane2-setup", "octane2-vpro-stop-cut": "octane2-setup",
        "octane-mp-desktop": "octane-vga-mp-setup",
        "octane-net": "octane-vga-setup", "octane-serial": "octane-vga-setup",
        "origin350-prom-stage": "",
    }
    # boot rewrites these before it dispatches (origin300-desktop and origin300-prom-desktop with a program); origin300-switch has no NT disk and is handled before
    OUTSIDE = ("origin300-os-type", "origin300-return", "origin300-switch")

    def names(self):
        return {f.stem for f in CHECKS.glob("*.toml") if re.match(r"(origin300|origin350|onyx350|tezro|fuel|octane2?)-", f.stem)
                and not f.stem.endswith("-setup") and f.stem not in self.OUTSIDE}

    def run_for(self, check, repo=None, have=None, install_disk=False, provenance=False):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            r, here = repo or d / "repo", d / "here"
            (here / "checks").mkdir(parents=True)
            if repo is None:
                for setup in {s for s in self.MAPPED.values() if s}:
                    src = subprocess.run(["bash", "-c", self.FUNCS + f"setup_src {setup}"], capture_output=True, text=True).stdout.strip()
                    (r / src).mkdir(parents=True, exist_ok=True)
                    (r / src / "manifest.toml").write_text("")
                (r / "devarc/src").mkdir(parents=True, exist_ok=True)
                (r / "devarc/src/ip35.rs").write_text('t.add(kb, "SGI-USB-KEYB");\n')
            for n in ({s for s in self.MAPPED.values() if s} if have is None else have):
                (here / "checks" / f"{n}.toml").write_text("")
            env = dict(os.environ)
            env.pop("INSTALL_DISK", None)
            if install_disk:
                (d / "run").mkdir()
                (d / "run/big.img").write_text("")
                if provenance:
                    (d / "run/provenance.toml").write_text("recorded = true\n")
                env["INSTALL_DISK"] = str(d / "run/big.img")
            return subprocess.run(["bash", "-c", f'repo={r} here={here}\n{self.FUNCS}ip35_ip30_setup_for {check} && echo "setup=[$setup_check]"'],
                                  capture_output=True, text=True, env=env)

    def test_each_mapped_check_boots_the_setup_check_made_on_its_machine(self):
        for check, setup in self.MAPPED.items():
            with self.subTest(check):
                r = self.run_for(check)
                self.assertEqual((r.returncode, r.stdout.strip()), (0, f"setup=[{setup}]"), r.stderr)

    def test_every_check_file_is_mapped_or_refused_by_name_and_its_about_says_which(self):
        self.assertTrue(set(self.MAPPED) <= self.names())
        for check in sorted(self.names()):
            with self.subTest(check):
                r = self.run_for(check)
                self.assertNotIn("is not an Origin 300", r.stderr)
                about = tomllib.loads((CHECKS / f"{check}.toml").read_text())["about"]
                self.assertEqual(about.startswith("Refused by tools/bootcheck/boot"), check not in self.MAPPED, check)
                if check in self.MAPPED:
                    self.assertEqual(r.returncode, 0, r.stderr)
                else:
                    self.assertEqual(r.returncode, 2)
                    self.assertTrue(r.stderr.startswith(f"boot: {check} boots a disk NT Setup made"), r.stderr)
                    self.assertTrue(r.stderr.strip().endswith("Not run."), r.stderr)

    def test_what_no_setup_fits_is_refused_and_says_what_is_missing(self):
        for check, word in (("origin300-logon", "Service Control Manager"),
                            ("origin300-stop7b", "STOP 0x7B"), ("octane-stop7b", "STOP 0x7B"),
                            ("fuel-vpro-prom-desktop", "graphics console"), ("origin300-serial", "port B"), ("fuel-serial", "port B"),
                            ("origin350-stop", "STOP text"), ("tezro-stop", "STOP text"), ("onyx350-stop", "STOP text"), ("octane-audio", "Multimedia applet")):
            with self.subTest(check):
                r = self.run_for(check)
                self.assertEqual(r.returncode, 2)
                self.assertIn(word, r.stderr)

    def test_the_ioc3_net_checks_are_the_prom_desktop_checks_on_a_tap_device_with_the_origin_350_steps(self):
        for alias, base in (("origin300-net", "origin300-prom-desktop"), ("fuel-net", "fuel-prom-desktop")):
            with self.subTest(alias):
                self.assertIn(f"{alias}) check={base}; net_ip35=1", self.BOOT)
                t = tomllib.loads((CHECKS / f"{alias}.toml").read_text())
                self.assertFalse(t["about"].startswith("Refused"))
                self.assertEqual({b["name"] for b in t["blob"]}, {"guest", "guest1400", "adapter", "host", "host1400"})
                self.assertIn(r"Description[ .]*: SGI IOC3 Ethernet\s+IP Address", {b["name"]: b["re"] for b in t["blob"]}["adapter"])
                self.assertTrue(any("ioc3net: the PROM" in m["re"] for m in t["marker"]))
        self.assertIn("-nic tap,id=n0,ifname=tap0", self.BOOT.split('[ -z "$net_ip35" ] ||')[1].split("\n")[0])
        self.assertIn('"${netns[@]}" python3 "$repo/devarc/run-qemu.py" $runboard', self.BOOT)

    def test_the_origin_300_usb_checks_boot_the_usb_setup_once_the_stage_names_its_keyboard(self):
        with tempfile.TemporaryDirectory() as d:
            repo = pathlib.Path(d)
            (repo / "ip35/setup-origin300-usb").mkdir(parents=True)
            (repo / "ip35/setup-origin300-usb/manifest.toml").write_text("")
            (repo / "devarc/src").mkdir(parents=True)
            for check in ("origin300-usb", "origin300-prom-desktop", "origin300-return", "origin300-mp-logon"):
                with self.subTest(check):
                    (repo / "devarc/src/ip35.rs").write_text('t.add(kb, "SGI-IOC3-KEYB");\n')
                    r = self.run_for(check, repo=repo, have={"origin300-usb-setup"})
                    self.assertEqual(r.returncode, 2)
                    self.assertIn("SGI-USB-KEYB and SGI-USBM", r.stderr)
                    (repo / "devarc/src/ip35.rs").write_text('t.add(kb, "SGI-USB-KEYB");\n')
                    r = self.run_for(check, repo=repo, have={"origin300-usb-setup"})
                    self.assertEqual((r.returncode, r.stdout.strip()), (0, "setup=[origin300-usb-setup]"), r.stderr)

    def test_a_setup_check_without_its_check_file_or_answer_set_is_refused_naming_it(self):
        r = self.run_for("fuel-prom-desktop", have=set())
        self.assertEqual(r.returncode, 2)
        self.assertIn("the check file fuel-setup.toml", r.stderr)
        with tempfile.TemporaryDirectory() as d:
            r = self.run_for("octane-desktop", repo=pathlib.Path(d), have={"octane-vga-setup"})
            self.assertEqual(r.returncode, 2)
            self.assertIn("ip30/setup-vga (it has no manifest.toml)", r.stderr)

    def test_the_octane_audio_check_boots_only_an_install_disk_with_its_provenance(self):
        r = self.run_for("octane-audio", install_disk=True)
        self.assertEqual(r.returncode, 2)
        self.assertIn("provenance.toml", r.stderr)
        r = self.run_for("octane-audio", install_disk=True, provenance=True)
        self.assertEqual((r.returncode, r.stdout.strip()), (0, "setup=[]"), r.stderr)

    def test_a_check_of_another_family_is_not_dispatched(self):
        r = self.run_for("origin200-desktop")
        self.assertEqual(r.returncode, 2)
        self.assertIn("is not an Origin 300", r.stderr)

    def test_on_the_repository_a_set_that_is_not_there_yet_is_refused_and_one_that_is_maps(self):
        repo = HERE.parent.parent
        have = {p.stem for p in CHECKS.glob("*.toml")}
        for check, setup in self.MAPPED.items():
            if not setup:
                continue
            r = self.run_for(check, repo=repo, have=have)
            src = subprocess.run(["bash", "-c", self.FUNCS + f"setup_src {setup}"], capture_output=True, text=True).stdout.strip()
            if (repo / src / "manifest.toml").exists() and setup in have:
                self.assertEqual((r.returncode, r.stdout.strip()), (0, f"setup=[{setup}]"), (check, r.stderr))
            else:
                self.assertEqual(r.returncode, 2, check)

    def test_boot_dispatches_before_any_of_these_checks_builds_anything_and_asks_for_no_installed_disk(self):
        text = self.BOOT
        self.assertLess(text.index('ip35_ip30_setup_for "$check" || exit 2'), text.index("case $check in origin350-prom-stage|"))
        with tempfile.TemporaryDirectory() as d:
            for check in sorted(self.names()):
                with self.subTest(check):
                    env = dict(PATH="/usr/bin:/bin", WORK=str(pathlib.Path(d) / "w"), BUILD=d, NT_KITS=d, QEMU="/q", IP35PROM_PAYLOAD=d)
                    r = subprocess.run(["bash", str(HERE / "boot"), check], env=env, capture_output=True, text=True)
                    self.assertNotEqual(r.returncode, 0)
                    self.assertNotIn("INSTALLED", r.stderr)


class Ip35Ip30SetupWiringTest(unittest.TestCase):
    """The Setup checks of the PIC boards, the Fuel, the Octane and the Octane2: answer set, CD, HAL, machine and the branch that runs them."""
    BOOT = (HERE / "boot").read_text()
    PIC = {  # check -> (answer set, machine, VGA bus, server)
        "origin350-setup": ("ip35/setup-origin350", "origin350,topology=origin350-ip53,nodes=1", "pic-pic-head-0.0", False),
        "origin350-up-setup": ("ip35/setup-origin350-up", "origin350,topology=origin350-ip53,nodes=1", "pic-pic-head-0.0", False),
        "origin350-server-setup": ("ip35/setup-origin350-server", "origin350,topology=origin350-ip53,nodes=1", "pic-pic-head-0.0", True),
        "tezro-setup": ("ip35/setup-tezro", "tezro,topology=tezro-ip53,nodes=1", "pic-pic-xio-f-head-1.0", False),
        "tezro-up-setup": ("ip35/setup-tezro-up", "tezro,topology=tezro-ip53,nodes=1", "pic-pic-xio-f-head-1.0", False),
        "tezro-audio-up-setup": ("ip35/setup-tezro-audio-up", "tezro,topology=tezro-ip53,nodes=1", "pic-pic-xio-f-head-1.0", False),
        "tezro-server-setup": ("ip35/setup-tezro-server", "tezro,topology=tezro-ip53,nodes=1", "pic-pic-xio-f-head-1.0", True),
        "onyx350-setup": ("ip35/setup-onyx350", "onyx350,topology=onyx350-ip53,nodes=1", "pic-pic-head-1.0", False),
        "onyx350-up-setup": ("ip35/setup-onyx350-up", "onyx350,topology=onyx350-ip53,nodes=1", "pic-pic-head-1.0", False),
        "onyx350-server-setup": ("ip35/setup-onyx350-server", "onyx350,topology=onyx350-ip53,nodes=1", "pic-pic-head-1.0", True),
    }

    def shell(self, names, script, **env):
        fn = "".join(re.search(rf"^{n}\(\) \{{\n.*?^\}}\n", self.BOOT, re.S | re.M).group(0) for n in names)
        return subprocess.run(["bash", "-c", f"repo=/r NT_KITS=/k BUILD=/b\n{fn}{script}"], env={**os.environ, **env}, capture_output=True, text=True, check=True).stdout.strip()

    def profile(self, check):
        out = self.shell(("setup_profile",), f'eval "$(setup_profile {check})"\n'
                         'for v in port board machine nfeatures ssmp smem isp scsi card stage; do printf "%s=%s\\n" $v "${!v}"; done')
        return dict(l.split("=", 1) for l in out.splitlines())

    def test_each_set_is_the_directory_the_check_installs_from_and_the_server_ones_use_the_server_cd(self):
        for check, (src, _, _, server) in self.PIC.items():
            with self.subTest(check):
                self.assertEqual(self.shell(("setup_dir",), f"setup_dir {check}"), f"/r/{src}")
                self.assertEqual(self.shell(("setup_src",), f"setup_src {check}"), src)
                self.assertEqual(self.shell(("setup_cd",), f"setup_cd {check}").endswith("NTSVR40C.iso"), server)
        self.assertEqual(self.shell(("setup_src",), "setup_src fuel-setup"), "ip35/setup-fuel")
        for check, src in (("octane-setup", "ip30/setup"), ("octane2-setup", "ip30/setup-octane2"), ("octane-vga-setup", "ip30/setup-vga"),
                           ("octane2-vga-setup", "ip30/setup-vga-octane2"), ("octane-vga-mp-setup", "ip30/setup-vga-mp")):
            self.assertEqual(self.shell(("setup_src",), f"setup_src {check}"), src)
            self.assertEqual(self.shell(("setup_dir",), f"setup_dir {check}"), f"/r/{src}")
            self.assertTrue(self.shell(("setup_cd",), f"setup_cd {check}").endswith("NTWKS40A.iso"))

    def test_the_usb_setup_builds_the_stage_that_describes_the_usb_card_and_the_others_do_not(self):
        p = self.profile("onyx350-usb-setup")
        self.assertEqual((p["machine"], p["nfeatures"], p["ssmp"], p["stage"]), ("onyx350,topology=onyx350-ip53,nodes=1", ",pic,usb-input", "4", "ip35,pic,usb-input"))
        self.assertEqual(self.shell(("setup_src",), "setup_src onyx350-usb-setup"), "ip35/setup-onyx350-usb")
        self.assertNotIn("usb-input", self.profile("onyx350-up-setup")["nfeatures"])
        self.assertIn('FEATURES=",pic$([ $check != onyx350-usb ] || echo ,usb-input)"', self.BOOT)

    def test_the_pic_boards_have_four_processors_the_onboard_isp12160_and_a_bench_vga_card_on_the_bus_their_prom_checks_use(self):
        for check, (_, machine, bus, _) in self.PIC.items():
            with self.subTest(check):
                p = self.profile(check)
                self.assertEqual((p["port"], p["board"], p["machine"], p["nfeatures"], p["ssmp"], p["smem"], p["isp"], p["scsi"], p["stage"]),
                                 ("ip35", "ip35", machine, ",pic", "4", "512M", "", "bus=scsi.0", "ip35,pic"))
                self.assertEqual(p["card"], f"-device cirrus-vga,bus={bus},addr=2,romfile=")
        for name, bus in (("origin350-mp-prom-desktop", "pic-pic-head-0.0"), ("onyx350-prom-desktop", "pic-pic-head-1.0"), ("tezro-two-pic-desktop", "pic-pic-xio-f-head-1.0")):
            self.assertIn(f"vgabus={bus}", self.BOOT)

    def test_the_audio_set_is_the_uniprocessor_tezro_set_plus_the_ice1724_files_and_command(self):
        repo = HERE.parent.parent
        up, audio = repo / "ip35/setup-tezro-up", repo / "ip35/setup-tezro-audio-up"
        for f in ("txtsetup.oem", "winnt.sif"):
            self.assertEqual((audio / f).read_text(), (up / f).read_text(), f)
        cmd = (audio / "cmdlines.txt").read_text().splitlines()
        self.assertEqual(cmd[:len((up / "cmdlines.txt").read_text().splitlines())], (up / "cmdlines.txt").read_text().splitlines())
        self.assertIn(r'"rundll32 setupapi,InstallHinfSection DefaultInstall 128 .\ICE1724\UNATTEND.INF"', cmd)
        files = {f["source"]: f for f in tomllib.loads((audio / "manifest.toml").read_text())["file"]}
        self.assertEqual(files["drv:ice1724/unattend.inf"]["dest"], "$OEM$/ICE1724/UNATTEND.INF")
        self.assertEqual(files["build:ice1724.sys"]["installed"], ["D:/WINNT/system32/drivers/ice1724.sys"])
        self.assertEqual(files["build:ice1724.dll"]["installed"], ["D:/WINNT/system32/ice1724.dll"])
        self.assertIn('name = "ice1724"', (audio / "installed.toml").read_text())
        self.assertNotIn("ice1724", (up / "manifest.toml").read_text())

    def test_the_audio_check_records_a_wav_audiodev_with_the_wav_and_audiotool_on_d(self):
        chain = self.BOOT.split("tezro-prom-desktop|tezro-two-pic-desktop|tezro-audio|tezro-net")[1].split("\nesac\n")[0]
        for text in ("tezro-two-pic-desktop|tezro-audio) machine=tezro,topology=tezro-ip53", "bench_put /o/tone.wav /o/audiotool.exe", "-audiodev wav,id=snd0,path=$out/audio.wav,out.frequency=48000,out.channels=2",
                     "tezro-audio.script", "export DEVARC_QUIT=1"):
            self.assertIn(text, chain)
        self.assertIn("tezro-audio", self.BOOT.split("ip35_ip30_setup_for() {")[1].split("\n}\n")[0])

    def test_the_fuel_has_one_processor_and_a_vga_card_with_no_other_display(self):
        p = self.profile("fuel-setup")
        self.assertEqual((p["machine"], p["nfeatures"], p["ssmp"], p["smem"], p["scsi"], p["stage"]), ("fuel,topology=fuel,nodes=1", ",fuel", "1", "512M", "bus=scsi.0", "ip35,fuel"))
        self.assertEqual(p["card"], "-vga none -device VGA,bus=head-e.0,addr=2,romfile=,vgamem_mb=1")
        self.assertIn("-vga none -device VGA,bus=head-e.0,addr=2,romfile=,vgamem_mb=1", self.BOOT.split("fuel-prom-desktop) port=ip35")[1])

    def test_the_fuels_isp_setup_adds_an_isp1040_card_and_its_disk_to_the_fuel_setup_and_installs_from_the_same_answer_set(self):
        p = self.profile("fuel-isp-setup")
        base = self.profile("fuel-setup")
        self.assertEqual({k: v for k, v in p.items() if k not in ("card", "stage")}, {k: v for k, v in base.items() if k not in ("card", "stage")})
        # head E device 1 is the option slot the IRIX PROM and the HAL's interrupt map use; device 2 keeps the display
        self.assertEqual(p["card"], base["card"] + " -drive if=none,id=d1,file=@ISPDISK@,format=raw,snapshot=on -device qlogic-isp1040,bus=head-e.0,addr=1,id=isp1 -device scsi-hd,bus=isp1.0,scsi-id=1,drive=d1")
        for fn in ("setup_src", "setup_dir"):
            self.assertEqual(self.shell((fn,), f"{fn} fuel-isp-setup").removeprefix("/r/"), "ip35/setup-fuel")

    def test_the_isp_check_boots_the_card_and_its_disk_and_runs_the_batch_file_from_the_system_directory(self):
        self.assertIn("file=$out/isp-disk.raw,format=raw,snapshot=on -device qlogic-isp1040,bus=head-e.0,addr=1,id=isp1 -device scsi-hd,bus=isp1.0,scsi-id=1,drive=d1", self.BOOT)
        self.assertIn("case $check in fuel-head-e-isp) check=fuel-prom-desktop; isp_card=1 ;; esac", self.BOOT)
        # the system volume's letter is not assumed: the batch file lives in %SystemRoot% and lists every letter
        self.assertIn("for %%d in (c d e f g h) do dir %%d:\\ >>%SystemRoot%\\ISP.TXT", self.BOOT)
        self.assertIn("sys_put /o/SYSBENCH.BAT", self.BOOT)
        self.assertIn("SYSBENCH=$([ $check != fuel-isp-setup ] || echo 1)", self.BOOT)
        self.assertIn("sysbench.inf", self.BOOT.split("setup_inputs()")[1].split("setup_build_file")[0])
        script = (HERE / "fuel-head-e-isp.script").read_text()
        self.assertIn("@desktop", script)
        t = tomllib.loads((CHECKS / "fuel-head-e-isp.toml").read_text())
        self.assertEqual({b["name"] for b in t["blob"]}, {"listing", "volume"})
        self.assertIn("--blob volume=$out/isp-listing.txt", self.BOOT)

    def test_the_option_card_disk_is_a_16_mib_fat16_volume_called_fuelisp_with_the_marker_file_and_its_own_disk_signature(self):
        loader = importlib.machinery.SourceFileLoader("ispdisk", str(HERE / "ispdisk"))
        spec = importlib.util.spec_from_loader("ispdisk", loader)
        mod = importlib.util.module_from_spec(spec)
        loader.exec_module(mod)
        with tempfile.TemporaryDirectory() as d:
            img = pathlib.Path(d) / "isp.raw"
            mod.build(img)
            raw = img.read_bytes()
            self.assertEqual(len(raw), 16 << 20)
            self.assertEqual(raw[510:512], b"\x55\xaa")
            self.assertEqual(struct.unpack("<I", raw[0x1B8:0x1BC])[0], 0x31534946)
            self.assertNotEqual(struct.unpack("<I", raw[0x1B8:0x1BC])[0], 0)
            start, count = struct.unpack("<II", raw[454:462])
            self.assertEqual((raw[450], start), (6, 32))
            part = raw[start * 512:(start + count) * 512]
            self.assertEqual(part[43:54], b"FUELISP    ")
            self.assertIn(b"FUELINTX", raw)

    def test_the_fuels_vpro_setup_has_the_v12_where_the_vpro_desktop_checks_put_it_and_no_vga(self):
        p = self.profile("fuel-vpro-setup")
        self.assertEqual((p["machine"], p["nfeatures"], p["ssmp"], p["stage"]), ("fuel,topology=fuel,nodes=1", ",fuel,vpro", "1", "ip35,fuel,vpro"))
        self.assertEqual(p["card"], "-device sgi-odyssey,slot=widget-13,product=v12")
        self.assertIn('qemu_extra="-device sgi-odyssey,slot=widget-13,product=v12"', self.BOOT)

    def test_the_pic_boards_vpro_setups_have_the_v12_at_widget_12_and_no_cirrus_card(self):
        for check, machine in (("tezro-vpro-up-setup", "tezro,topology=tezro-ip53,nodes=1"), ("onyx350-vpro-up-setup", "onyx350,topology=onyx350-ip53,nodes=1")):
            with self.subTest(check):
                p = self.profile(check)
                self.assertEqual((p["machine"], p["nfeatures"], p["ssmp"], p["stage"]), (machine, ",pic,vpro", "4", "ip35,pic,vpro"))
                self.assertEqual(p["card"], "-device sgi-odyssey,slot=widget-12,product=v12")
        self.assertNotIn("no stage or QEMU slot starts one there", self.BOOT)

    def test_the_tezro_and_onyx_350_net_and_serial_checks_are_the_origin_350s_on_their_board(self):
        branch = [l for l in self.BOOT.splitlines() if l.startswith("case $check in origin350-prom-stage|")][0]
        for check, desk in (("tezro-net", "tezro-prom-desktop"), ("tezro-serial", "tezro-prom-desktop"), ("onyx350-net", "onyx350-prom-desktop"), ("onyx350-serial", "onyx350-prom-desktop")):
            with self.subTest(check):
                self.assertRegex(branch, rf"\|{check}[|)]")
                kind = check.rsplit("-", 1)[1]
                got = tomllib.loads((CHECKS / f"{check}.toml").read_text())
                want = tomllib.loads((CHECKS / f"origin350-{kind}.toml").read_text())
                res = [m["re"] for m in got["marker"]]
                self.assertEqual([m for m in res if "bcm570x" in m or "ioc4ser" in m], [m["re"] for m in want["marker"] if "bcm570x" in m["re"] or "ioc4ser" in m["re"]])
                self.assertEqual(got["blob"], want["blob"])
                self.assertIn(desk.split("-")[0], got["run"])
        self.assertIn("${check%-serial}-prom-desktop.toml", self.BOOT)

    def test_the_octane_and_the_octane2_default_to_their_own_graphics_and_the_vga_fixture_is_a_variant(self):
        a, b = self.profile("octane-setup"), self.profile("octane2-setup")
        self.assertEqual((a["port"], a["board"], a["machine"], a["smem"], a["ssmp"], a["nfeatures"], a["stage"]), ("ip30", "ip30", "octane", "128M", "1", ",impact", "ip30,impact"))
        self.assertEqual((b["port"], b["board"], b["machine"], b["smem"], b["ssmp"], b["nfeatures"], b["stage"]), ("ip30", "ip30", "octane2", "256M", "1", ",vpro", "ip30,vpro"))
        self.assertEqual({k: a[k] for k in ("scsi", "isp")}, {k: b[k] for k in ("scsi", "isp")})
        # the same boards the impact and vpro desktop checks boot
        self.assertEqual(a["card"], "-vga none -device sgi-mgras,slot=widget-11,product=si")
        self.assertEqual(b["card"], "-vga none -device sgi-odyssey,slot=widget-11,product=v12")
        self.assertIn('qemu_extra="-device sgi-mgras,slot=widget-11,product=si"', self.BOOT)
        self.assertIn('qemu_extra="-device sgi-odyssey,slot=widget-11,product=v12"', self.BOOT)
        fixture = "-vga none -device VGA,bus=pci,addr=5,romfile="
        for check, machine, smem, ssmp in (("octane-vga-setup", "octane", "128M", "1"), ("octane2-vga-setup", "octane2", "256M", "1"), ("octane-vga-mp-setup", "octane", "128M", "2")):
            p = self.profile(check)
            self.assertEqual((p["machine"], p["smem"], p["ssmp"], p["nfeatures"], p["card"], p["stage"]), (machine, smem, ssmp, "", fixture, "ip30"), check)
        self.assertIn("qemu_extra=\"-device VGA,bus=pci,addr=5,romfile=\"", self.BOOT)

    def test_an_octane_setup_run_gets_a_writable_boot_flash_for_the_boot_variables_and_no_other_board_does(self):
        branch = re.search(r"^case \$check in origin200-setup\|.*?^esac\n", self.BOOT, re.S | re.M).group(0)
        self.assertIn("DEVARC_IP30_PFLASH=$([ $board != ip30 ] || echo 1)", branch)
        out = subprocess.run(["bash", "-c", "board=ip30; printf '[%s]' $([ $board != ip30 ] || echo 1); board=ip35; printf '[%s]' $([ $board != ip30 ] || echo 1)"], capture_output=True, text=True).stdout
        self.assertEqual(out, "[1][]")

    def test_each_machine_has_its_own_hal(self):
        for check, hal in (("origin350-setup", "ip35"), ("tezro-server-setup", "ip35"), ("fuel-setup", "ip35"), ("origin350-mp-prom-desktop", "ip35"), ("octane-setup", "ip30"), ("octane2-setup", "ip30"), ("octane-vga-mp-setup", "ip30")):
            self.assertEqual(self.shell(("setup_default_hal",), f"setup_default_hal {check}"), f"/b/hals/{hal}.dll", check)

    def test_the_setup_branch_runs_all_nine_on_the_board_the_profile_names(self):
        head = re.search(r"^case \$check in (origin200-setup\|[^)]*)\)\n  # Setup on the Origin 200", self.BOOT, re.M).group(1).split("|")
        for check in list(self.PIC) + ["fuel-setup", "octane-setup", "octane2-setup", "octane-vga-setup", "octane2-vga-setup", "octane-vga-mp-setup"]:
            self.assertIn(check, head)
        branch = re.search(r"^case \$check in origin200-setup\|.*?^esac\n", self.BOOT, re.S | re.M).group(0)
        self.assertIn('python3 "$repo/devarc/run-qemu.py" $board "$QEMU" "$out/devarc/flash-$board.bin"', branch)
        self.assertIn("DEVARC_MACHINE=$machine DEVARC_MEM=$smem DEVARC_SMP=$ssmp", branch)

    def test_the_octane_mp_desktop_asks_for_two_processors_and_the_run_passes_them_on(self):
        start, end = self.BOOT.index("o2k_rad4km="), self.BOOT.index('*) echo "boot: unknown check')
        script = f'check=octane-mp-desktop; out=/o; secs=1\n{self.BOOT[start:end]}esac\necho "$machine|$smp|$mp|$port|$mem"'
        self.assertEqual(subprocess.run(["bash", "-c", script], capture_output=True, text=True, env={**os.environ, "SMP": ""}).stdout.strip(), "octane|2|1|ip30|128M")
        self.assertEqual(subprocess.run(["bash", "-c", script], capture_output=True, text=True, env={**os.environ, "SMP": "4"}).stdout.strip(), "octane|4|1|ip30|128M")
        self.assertIn('DEVARC_QEMU_ARGS="-vga none ${mp:+-smp $smp} -drive', self.BOOT)

    def octane_profile(self, check):
        start, end = self.BOOT.index("o2k_rad4km="), self.BOOT.index('*) echo "boot: unknown check')
        script = f'check={check}; out=/o; secs=1\n{self.BOOT[start:end]}esac\necho "$port|$machine|$mem|$serial|$qemu_extra"'
        return subprocess.run(["bash", "-c", script], capture_output=True, text=True, env={**os.environ, "SECS": ""}).stdout.strip().split("|")

    def test_the_octane_prom_desktop_boots_octane_desktops_disk_from_a_flash_the_prom_and_the_chain_layer_make(self):
        port, machine, mem, serial, extra = self.octane_profile("octane-prom-desktop")
        self.assertEqual((port, machine, mem, serial), ("ip30", "octane", "128M", ""))
        self.assertIn("-device VGA,bus=pci,addr=5,romfile=", extra)
        for needle in ("devarc/build.sh ip30chain", "ip30/prom/build.sh --order le", '"$repo/ip30/prom/tools/mkflash.py" "$out/prom/ip30prom-le.elf" "$out/devarc-chain/layer-ip30.bin" "$out/devarc/flash-ip30.bin"'):
            self.assertIn(needle, self.BOOT)
        desk = tomllib.loads((CHECKS / "octane-desktop.toml").read_text())
        prom = tomllib.loads((CHECKS / "octane-prom-desktop.toml").read_text())
        self.assertEqual(prom["screen"], desk["screen"])
        self.assertIn("entered from the PROM", prom["marker"][0]["re"])

    def test_an_octane_setup_run_seeds_the_system_partition_in_the_flash_pds_and_takes_extra_qemu_arguments(self):
        # the stage cannot write the PDS, and Setup stops at "No valid system partitions" without SystemPartition there
        self.assertIn("DEVARC_IP30_PDS=$([ $board != ip30 ] || echo 'SystemPartition=scsi(0)disk(1)rdisk(0)partition(1)')", self.BOOT)
        self.assertIn("-device scsi-cd,$scsi,scsi-id=4,drive=c0 $card ${BOOT_QEMU_EXTRA:-}", self.BOOT)

    def test_the_octane_net_check_puts_the_iocs_ethernet_on_a_tap_device_and_captures_it(self):
        port, machine, mem, serial, extra = self.octane_profile("octane-net")
        self.assertEqual((port, machine, mem, serial), ("ip30", "octane", "128M", "net"))
        self.assertIn("-nic tap,id=n0,ifname=tap0,script=,downscript=", extra)
        self.assertIn("filter-dump,id=fd,netdev=n0,file=/o/net.pcap", extra)
        self.assertIn("-device VGA,bus=pci,addr=5,romfile=", extra)
        self.assertIn('"$here/netns" python3 "$repo/devarc/run-qemu.py" ip30', self.BOOT)
        # the answer sets use 10.77.1.x, which NT's TCP/IP setup accepts
        self.assertIn('\n  net=1\n', self.BOOT)
        self.assertIn('"$here/bootcheck" pcap "$out/net.pcap" --guest 10.77.$net.2 --host 10.77.$net.1 --count 10', self.BOOT)
        self.assertIn('Reply from 10\\\\.77\\\\.$net\\\\.1: bytes=32', self.BOOT)

    def test_the_octane_serial_check_puts_port_b_on_a_host_socket_and_sends_the_pattern_to_d(self):
        port, machine, mem, serial, extra = self.octane_profile("octane-serial")
        self.assertEqual((port, machine, mem, serial), ("ip30", "octane", "128M", "peer"))
        self.assertNotIn("-nic", extra)
        self.assertIn("DEVARC_SERIAL_B=chardev:sb", self.BOOT)
        self.assertIn("-trace sgi_ioc3_serial_write,file=$out/trace.txt", self.BOOT)
        self.assertRegex(self.BOOT, r'(?m)^    octane-serial\) "\$here/serialtest" pattern "\$out" >/dev/null; files=/o/PAT\.BIN ;;$')

    def test_both_new_octane_checks_log_on_through_the_octane_desktops_screens_and_name_the_ioc3_drivers(self):
        desk = tomllib.loads((CHECKS / "octane-desktop.toml").read_text())
        for check in ("octane-net", "octane-serial"):
            with self.subTest(check):
                c = tomllib.loads((CHECKS / f"{check}.toml").read_text())
                for key in ("screen", "begin_logon"):
                    self.assertEqual(c[key], desk[key] if key == "begin_logon" else [s for s in desk[key] if s.get("proof") is None and s["shot"] in ("logon-dialog", "desktop")])
                self.assertFalse(c["about"].startswith("Refused"))
                self.assertIn("ioc3", c["about"])
        self.assertIn("ioc3ser: COM1 is the IOC3's port B", (CHECKS / "octane-serial.toml").read_text())
        self.assertIn("SGI IOC3 Ethernet Adapter", (HERE.parent.parent / "drivers/ioc3net/oemsetup.inf").read_text())
        # NT's ipconfig prints the INF's description without its trailing " Adapter" (observed on the Octane, 2026-12-11)
        self.assertIn(r"Description[ .]*: SGI IOC3 Ethernet\s+IP Address", (CHECKS / "octane-net.toml").read_text())


class O2BenchDisplayTest(unittest.TestCase):
    """The ship crime.sys, crime.dll and crimegl.dll answer no test escape or hook, so the O2's scene checks, which read the display
    driver's counters, run the bench pair over the installed files as the Indy's do."""
    BOOT = (HERE / "boot").read_text()

    def test_the_scene_checks_put_the_bench_driver_pair_over_the_installed_one(self):
        for pattern in (r"o2-gdi-scene-8\|o2-gdi-scene-16\|o2-gdi-scene-32\) bench=gdiscene\.exe; bench_display=crime ;;",
                        r"o2-gl-scene\|o2-gl-tri\) bench=glscene\.exe; bench_display=crime;"):
            self.assertRegex(self.BOOT, pattern)
        self.assertIn('cp "$BUILD/drivers/$bench_display-bench.sys" "$out/bench-display/$bench_display.sys"', self.BOOT)

    def test_the_gl_checks_register_the_bench_icd_under_the_ship_name(self):
        self.assertIn('cp "$BUILD/drivers/crimegl-bench.dll" "$out/crimegl.dll"', self.BOOT)
        self.assertNotIn('cp "$BUILD/drivers/crimegl.dll"', self.BOOT)

    def test_stage_build_stages_the_bench_files_the_checks_copy(self):
        stage = (HERE / "stage-build").read_text()
        for name in ("crime-bench.sys", "crime-bench.dll", "crimegl-bench.dll"):
            self.assertIn('"$work/out/%s"' % name, stage)

    def test_the_stop_check_keeps_the_ship_driver(self):
        self.assertRegex(self.BOOT, r'o2-stop\) bench="stopdesk\.exe ack" ;;')

    def test_the_node_check_is_the_net_check_on_the_bench_driver_and_wants_the_prom_route(self):
        self.assertIn("o2-net-node)", self.BOOT)
        self.assertIn('check=o2-net node_only=1', self.BOOT)
        self.assertIn('cp "$BUILD/drivers/macenet-bench.sys" "$out/bench-display/macenet.sys"', self.BOOT)
        with tempfile.TemporaryDirectory() as d:
            env = dict(PATH="/usr/bin:/bin", WORK=str(pathlib.Path(d) / "w"), BUILD=d, NT_KITS=d)
            r = subprocess.run(["bash", str(HERE / "boot"), "o2-net-node"], env=env, capture_output=True, text=True)
        self.assertEqual(r.returncode, 2)
        self.assertIn("needs the PROM route", r.stderr)
        body = (CHECKS / "o2-net-node.toml").read_text()
        self.assertEqual(tomllib.loads(body)["name"], "o2-net-node")
        self.assertEqual(body.split("\n[[marker]]", 1)[1], (CHECKS / "o2-net.toml").read_text().split("\n[[marker]]", 1)[1])

    def test_the_bench_driver_ignores_eaddr_only_in_its_own_build(self):
        src = (HERE.parent.parent / "drivers/macenet/src/lib.rs").read_text()
        self.assertRegex(src, r'if cfg!\(feature = "test-hooks"\) \{\s+return None;')
        self.assertIn("macenet-bench.sys equals the ship build", (HERE.parent.parent / "drivers/macenet/build.sh").read_text())


if __name__ == "__main__":
    unittest.main()
