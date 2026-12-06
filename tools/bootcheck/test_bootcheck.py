import hashlib
import math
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

    def test_boot_names_the_check_and_stages_the_driver_disk(self):
        self.assertRegex(self.BOOT, r"(?m)^o2-audio-install\) port=ip32 desktop=1 audio=1 install=1")
        self.assertRegex(self.BOOT, r"(?m)^#\s+o2-audio-install ")
        self.assertIn("install_check maceaud maceaud.sys maceaud.dll", self.BOOT)
        self.assertIn("drivers/maceaud/oemsetup.inf", self.BOOT)

    def test_the_o2_driver_names_satisfy_the_install_check(self):
        d32 = {"wave1": "maceaud.dll", "aux1": "maceaud.dll", "mixer1": "maceaud.dll"}
        svc = {"Type": (4, b"\1\0\0\0"), "Start": (4, b"\1\0\0\0")}
        self.assertEqual(ic.check(svc, d32, {"maceaud.sys", "maceaud.dll"}, "maceaud", "maceaud.sys", "maceaud.dll")[1], [])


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

    def test_boot_names_the_check_and_stages_the_driver_disk(self):
        self.assertRegex(self.BOOT, r"(?m)^indy-audio-install\) port=ip22 .*install=1")
        self.assertRegex(self.BOOT, r"(?m)^#\s+indy-audio-install ")
        self.assertIn("install_check hal2 hal2.sys hal2.dll", self.BOOT)
        self.assertIn("drivers/hal2/oemsetup.inf", self.BOOT)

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
OSMODE: marker file status 00000000
OSMODE: first boot, OSMODE absent (query c0000001, privilege 00000000)
OSMODE: set OSMODE=irix status 00000000
OSMODE: read back OSMODE=irix
OSMODE: restarting
HAL: OSMODE irix: restarting in IRIX
HAL: return to IRIX: rewriting sector 0 from the stock copy
HAL: return to IRIX: sector 0 rewritten, big-endian, block kept; resetting the node
Option? 5
Sindows HAL (IP35): Bedrock 0x2c11006c, XBridge 0x2d002049 at widget 14, nasid 0, cpu A, Count 250016372 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).
2 System Processors [256 MB Memory] MultiProcessor Kernel
usbohci: controller at bus address 10100000
usbohci: ready
OSMODE: marker file status c0000035
OSMODE: second boot, OSMODE absent (query c0000001, privilege 00000000)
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

    def test_the_second_boots_report_comes_after_the_drivers_and_finds_no_variable(self):
        swapped = self.LOG.replace(b"OSMODE: marker file status c0000035\nOSMODE: second boot, OSMODE absent (query c0000001, privilege 00000000)\n", b"")
        swapped = swapped.replace(b"usbohci: controller", b"OSMODE: marker file status c0000035\nOSMODE: second boot, OSMODE absent\nusbohci: controller")
        self.assertTrue(self.problems(swapped))
        self.assertEqual(len(self.problems(self.LOG.replace(b"second boot, OSMODE absent", b"second boot, OSMODE=irix"))), 1)

    def test_the_screens_are_origin300_prom_desktops(self):
        base = bc.tomllib.loads((HERE / "checks" / "origin300-prom-desktop.toml").read_text())
        for k in ("screen", "proof", "begin_logon", "proof_dismiss"):
            self.assertEqual(self.check[k], base[k], k)

    def test_the_prelude_goes_back_to_the_menu_a_third_time(self):
        boot = (HERE / "boot").read_text()
        self.assertIn("origin300-return) check=origin300-prom-desktop; return_check=1", boot)
        self.assertIn('prelude="$prelude;expect:Option?#3;send:5;sleep:3;send:boot -f $commit"', boot)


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


class OsTypeCheckTest(unittest.TestCase):
    LOG = b"""board Origin 300 (IP35), CPU R14000, RAM 256 MiB
Sindows HAL (IP35): Bedrock 0x2c11006c, XBridge 0x2d002049 at widget 14, nasid 0, cpu A, Count 250016372 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).
OSMODE: marker file status 00000000
OSMODE: first boot, OSMODE absent (query c0000001, privilege 00000000)
OSMODE: first boot, os_type=nt
OSMODE: set os_type=irix status 00000000
OSMODE: read back os_type=irix
OSMODE: set OSMODE=irix status 00000000
OSMODE: restarting
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).
OSMODE: marker file status c0000035
OSMODE: second boot, OSMODE absent (query c0000001, privilege 00000000)
OSMODE: second boot, os_type=irix
"""

    def problems(self, name, log):
        check = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
        keep = [m for m in check["marker"] if not m["re"].startswith(("board ", "Sindows", "OrigiNT"))]
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "log"
            p.write_bytes(log)
            return bc.verify(dict(name="t", marker=keep), p, {})

    def test_the_program_reads_nt_sets_irix_and_reads_irix_after_the_restart(self):
        for name in ("origin300-os-type", "origin200-os-type"):
            self.assertEqual(self.problems(name, self.LOG), [], name)

    def test_a_start_that_reads_irix_or_a_second_boot_that_reads_nt_fails(self):
        for name in ("origin300-os-type", "origin200-os-type"):
            self.assertTrue(self.problems(name, self.LOG.replace(b"first boot, os_type=nt", b"first boot, os_type=irix")), name)
            self.assertTrue(self.problems(name, self.LOG.replace(b"second boot, os_type=irix", b"second boot, os_type=nt")), name)
            self.assertTrue(self.problems(name, self.LOG.replace(b"set os_type=irix status 00000000", b"set os_type=irix status c000000d")), name)

    def test_the_checks_are_wired_to_their_machines_and_end_on_the_second_boot(self):
        boot = (HERE / "boot").read_text()
        self.assertIn("origin300-os-type) check=origin300-logon; return_check=1; os_type_check=1", boot)
        self.assertIn("origin200-os-type) check=origin200-desktop; os_type_check=1", boot)
        self.assertIn("DEVARC_UNTIL_LOG='OSMODE: second boot, os_type=irix'", boot)
        self.assertIn('"$here/bootcheck" nvram "$out/stores/nvram0.raw" --os-type irix', boot)

    def test_the_check_needs_no_installed_disk_on_the_origin_200_only(self):
        text = (HERE / "boot").read_text()
        free = re.search(r'^case \$check in ([^)]*)\) ;; \*\) : "\$\{INSTALLED:\?\}"', text, re.M).group(1).split("|")
        self.assertIn("origin200-os-type", free)
        self.assertNotIn("origin300-os-type", free)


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
               b"PIC at widget 15, Bedrock at widget 0xa (assumed), IOC4 console at 0xc3600380\nsecond PIC at widget 11: PCI buses 2 and 3\n"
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
        self.assertIn("tezro-two-pic-desktop) machine=tezro,topology=tezro-ip53,nodes=1 smp=4 mem=4G vgabus=pic-pic-xio-f-head-1.0", boot)
        self.assertIn("#          tezro-two-pic-desktop (", boot)

    def test_each_marker_is_the_one_processor_tezros_or_a_string_the_source_prints(self):
        base = {m["re"] for m in bc.tomllib.loads((HERE / "checks" / "tezro-prom-desktop.toml").read_text())["marker"]}
        repo = HERE.parent.parent
        # marker regex prefix -> (file, the format string or constant the line comes from)
        cited = {
            "PIC head 2:": ("devarc/src/ip53.rs", '"PIC head {}: id {:#010x}, {}, bus speed code {}, little-endian\\n"'),
            "PIC head 3:": ("devarc/src/ip53.rs", '"PIC head {}: id {:#010x}, {}, bus speed code {}, little-endian\\n"'),
            "second PIC at widget 11": ("devarc/src/ip53.rs", '"second PIC at widget {}: PCI buses 2 and 3\\n"'),
            "class 0 type 0 key 0 flags 0x0 cfg 88": ("devarc/src/ip35.rs", "fn platform_config(slots: u32, io_slots: u32) -> ([u8; 88], usize)"),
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

    def kernel_env(self, check):
        line = next(l for l in self.BOOT.splitlines() if "KERNEL_MP=1" in l and "kbd_env" in l)
        out = subprocess.run(["bash", "-c", f'check={check}; kbd_env=(A=1); {line}; echo "${{kbd_env[@]}}"'], capture_output=True, text=True, check=True).stdout
        return out.split()

    def test_only_the_mp_check_boots_the_multiprocessor_kernel(self):
        self.assertIn("KERNEL_MP=1", self.kernel_env("origin350-mp-prom-desktop"))
        self.assertNotIn("KERNEL_MP=1", self.kernel_env("origin350-prom-desktop"))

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
        self.assertIn(': "${INSTALLED_SERVER:?}"', self.BOOT)
        self.assertEqual(self.kernel_env("origin350-mp-prom-desktop-server").count("KERNEL_MP=1"), 0)

    def test_the_server_setup_check_installs_from_the_server_cd(self):
        self.assertRegex(self.BOOT, r"origin300-server-setup\) echo \"\$NT_KITS/[^\"]*NTSVR40C\.iso\"")
        check = bc.tomllib.loads((HERE / "checks" / "origin300-server-setup.toml").read_text())
        for m in check["marker"]:
            re.compile(m["re"])
        self.assertIn("PerServer", (HERE / ".." / ".." / "ip35" / "setup-server" / "winnt.sif").read_text())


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

    def test_peer_sends_the_padded_pattern_after_each_marker(self):
        pat = st.pattern()
        (self.p / "PATZ_64K.BIN").write_bytes(pat + b"\x1a" + b"x" * (65536 - len(pat) - 1))
        srv = socket.socket(socket.AF_UNIX)
        srv.bind(str(self.p / "b.sock"))
        srv.listen(1)
        got = []

        def guest():
            c, _ = srv.accept()
            c.settimeout(20)
            for mark in (b"rxreadya\r\n", b"rxreadyb\r\n"):
                c.sendall(pat + mark)
                buf = b""
                while len(buf) < 65536:
                    buf += c.recv(65536)
                got.append(buf)
            c.close()

        t = threading.Thread(target=guest)
        t.start()
        st.peer(self.p, 6, delay=0.2)
        t.join()
        self.assertEqual([len(g) for g in got], [65536, 65536])
        self.assertEqual(got[0][4096], 0x1a)
        rx = (self.p / "b.rx").read_bytes()
        self.assertEqual(rx, (pat + b"rxreadya\r\n") + (pat + b"rxreadyb\r\n"))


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
        self.assertIn("PUT_FILES=/o/PAT.BIN", boot)
        self.assertIn("bcm570x.sys", boot)
        readme = (HERE / "README.md").read_text()
        for c in ("origin350-net", "origin350-serial"):
            self.assertIn(f"| `{c}` |", readme)


class SetupDiskTest(unittest.TestCase):
    """`boot`'s setup_disk, run against a copy of the files its stamp reads and a `boot` that only records its calls."""
    CHECK, DIR = "indy-setup", "ip22"
    FILES = ["ip22/setup/txtsetup.oem", "ip22/setup/winnt.sif", "ip22/setup/manifest.toml", "tools/ntsetup/prepare", "tools/ntsetup/mkoem", "tools/ntsetup/mkdisk.sh",
             "tools/ntsetup/mkiso.sh", "tools/ntsetup/mklocalsrc.sh", "tools/ntsetup/checkdisplay", "tools/bootcheck/checks/indy-setup.toml"]

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = pathlib.Path(tmp.name)
        for f in self.FILES:
            self.put(f, f)
        here = self.root / "tools/bootcheck"
        (here / "boot").write_text('#!/bin/sh\necho "$@" >>"$WORK/runs.log"\n[ -z "${FAIL:-}" ] || exit 1\n'
                                   'mkdir -p "$WORK/boot/$1/media"; printf "disk made with %s" "$2" >"$WORK/boot/$1/media/disk.raw"\n')
        (here / "boot").chmod(0o755)
        self.put("ftp.zx.net.nz/Media/Microsoft/NTWKS40A.iso", "a CD", base="kits")
        text = (HERE / "boot").read_text()
        self.funcs = "".join(re.search(rf"^{name}\(\) \{{\n.*?^\}}\n", text, re.S | re.M).group(0)
                             for name in ("setup_src", "setup_cd", "cd_hash", "setup_stamp", "setup_disk"))

    def put(self, name, text, base="."):
        p = self.root / base / name
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)

    def setup_disk(self, check=None, hal="hal.dll", **env):
        check = check or self.CHECK
        script = f'set -eu\nrepo=$ROOT here=$ROOT/tools/bootcheck\n{self.funcs}\nsetup_disk {check} {hal}'
        e = {**os.environ, "ROOT": str(self.root), "WORK": str(self.root / "work"), "NT_KITS": str(self.root / "kits"), **env}
        (self.root / "work").mkdir(exist_ok=True)
        return subprocess.run(["bash", "-c", script], env=e, capture_output=True, text=True)

    def runs(self):
        log = self.root / "work/runs.log"
        return log.read_text().splitlines() if log.exists() else []

    def test_the_setup_check_runs_once_and_its_disk_is_kept(self):
        a = self.setup_disk(hal="hal-one.dll")
        self.assertEqual(a.returncode, 0, a.stderr)
        disk = pathlib.Path(a.stdout.strip())
        self.assertRegex(str(disk), rf"/work/setup-disks/{self.CHECK}-[0-9a-f]{{16}}/disk\.raw$")
        self.assertEqual(disk.read_text(), "disk made with hal-one.dll")
        b = self.setup_disk(hal="hal-two.dll")
        self.assertEqual(b.stdout, a.stdout)
        self.assertEqual(self.runs(), [f"{self.CHECK} hal-one.dll"])

    def test_each_input_of_the_stamp_makes_a_new_disk(self):
        self.setup_disk()
        for n, name in enumerate(self.FILES):
            with self.subTest(name):
                (self.root / name).write_text(f"changed {n}")
                self.assertEqual(self.setup_disk().returncode, 0)
                self.assertEqual(len(self.runs()), n + 2)
        (self.root / "kits/ftp.zx.net.nz/Media/Microsoft/NTWKS40A.iso").write_text("another CD")
        self.setup_disk()
        self.assertEqual(len(self.runs()), len(self.FILES) + 2)

    def test_a_new_hal_or_driver_does_not_make_a_new_disk(self):
        self.put(f"build/hals/{self.DIR}.dll", "hal one")
        self.put("build/drivers/newport.dll", "driver one")
        self.setup_disk(BUILD=str(self.root / "build"))
        self.put(f"build/hals/{self.DIR}.dll", "hal two")
        self.put("build/drivers/newport.dll", "driver two")
        self.setup_disk(BUILD=str(self.root / "build"))
        self.assertEqual(len(self.runs()), 1)

    def test_a_failed_setup_run_keeps_nothing_and_is_tried_again(self):
        a = self.setup_disk(FAIL="1")
        self.assertNotEqual(a.returncode, 0)
        self.assertEqual(list((self.root / "work/setup-disks").glob(f"{self.CHECK}-*/disk.raw")), [])
        self.assertEqual(self.setup_disk().returncode, 0)
        self.assertEqual(len(self.runs()), 2)

    def test_a_missing_input_is_an_error_not_a_smaller_stamp(self):
        (self.root / "tools/ntsetup/checkdisplay").unlink()
        a = self.setup_disk()
        self.assertNotEqual(a.returncode, 0)
        self.assertEqual(self.runs(), [])
        self.put("tools/ntsetup/checkdisplay", "x")
        (self.root / "kits/ftp.zx.net.nz/Media/Microsoft/NTWKS40A.iso").unlink()
        self.assertNotEqual(self.setup_disk().returncode, 0)
        self.assertEqual(self.runs(), [])

    def test_a_check_that_is_not_a_setup_check_is_refused(self):
        a = self.setup_disk(check="indy-desktop")
        self.assertNotEqual(a.returncode, 0)
        self.assertIn("is not a Setup check", a.stderr)
        self.assertEqual(self.runs(), [])

    def test_origin200_setup_stamps_the_vga_answer_files_and_no_other_set(self):
        for f in ("ip27/setup/winnt.sif", "ip27/setup-vga/winnt.sif", "ip27/setup-rad4/winnt.sif", "tools/bootcheck/checks/origin200-setup.toml"):
            self.put(f, f)
        self.setup_disk(check="origin200-setup")
        for name, rerun in (("ip27/setup-vga/winnt.sif", False), ("ip27/setup-rad4/winnt.sif", False),
                            ("ip27/setup/winnt.sif", True), ("tools/bootcheck/checks/origin200-setup.toml", True)):
            with self.subTest(name):
                before = len(self.runs())
                (self.root / name).write_text("changed " + name)
                self.assertEqual(self.setup_disk(check="origin200-setup").returncode, 0)
                self.assertEqual(len(self.runs()) - before, int(rerun))

    def test_the_origin_2000_setup_checks_stamp_their_own_answer_files(self):
        files = ["ip27/setup/winnt.sif", "ip27/setup-vga/winnt.sif", "ip27/setup-mp/winnt.sif",
                 "tools/bootcheck/checks/origin2000-setup.toml", "tools/bootcheck/checks/origin2000-mp2-setup.toml"]
        for f in files:
            self.put(f, f)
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


class Origin200DesktopOnSetupDiskTest(unittest.TestCase):
    """origin200-desktop and origin200-prom-desktop take a refreshed copy of origin200-setup's disk, with no INSTALLED."""
    CHECKS = ("origin200-desktop", "origin200-prom-desktop")
    BOOT = (HERE / "boot").read_text()
    BRANCH = re.search(r'^elif \[ "\$check" = origin200-desktop \].*?(?=^else$)', BOOT, re.S | re.M).group(0)

    def run_branch(self, check, **env):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "out").mkdir()
            pre = ('check=%s out=%s/out hal=/h.dll iso=/cd.iso\nctr() { echo "ctr $*" >>%s/log; }\n'
                   'setup_disk() { echo "setup_disk $*" >>%s/log; setup_disk_path=%s/disk.raw; echo x >"$setup_disk_path"; }\n') % (check, d, d, d, d)
            r = subprocess.run(["bash", "-c", pre + "if false; then :\n" + self.BRANCH + "fi\n"], env={**os.environ, **env}, capture_output=True, text=True)
            log = (d / "log").read_text().splitlines() if (d / "log").exists() else []
            return r, log, (d / "out/disk/big.img").exists()

    def test_each_check_makes_its_disk_through_origin200_setup_and_refreshes_a_copy(self):
        for check in self.CHECKS:
            with self.subTest(check):
                r, log, copied = self.run_branch(check)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual(log[0], "setup_disk origin200-setup /h.dll")
                self.assertTrue(copied)
                self.assertTrue(any("MIPS/FRAMEBUF.DL_" in l and "/o/rad4.dll" in l for l in log))
                refresh = [l for l in log if "ntsetup/refresh" in l]
                self.assertEqual(len(refresh), 1)
                mode = " --mode 1280x1024x32@60" if check.endswith("-prom-desktop") else ""
                self.assertEqual(refresh[0].split("refresh ", 1)[1],
                                 "/o/disk/big.img --hal /o/hal.dll --file i8042prt.sys=/o/ioc3kbd.sys --display rad4=/o/rad4.sys,/o/rad4.dll" + mode)

    def test_a_display_mode_the_bigdisk_path_would_set_is_refused(self):
        r, log, _ = self.run_branch("origin200-prom-desktop", DISPLAY_MODE="800 600 16 60")
        self.assertEqual((r.returncode, log), (2, []))

    def test_the_other_origin_200_checks_stay_on_the_bigdisk_path(self):
        for check in ("origin200-gdi-scene", "origin200-audio", "origin200-net", "origin200-serial"):
            self.assertNotIn(check, self.BRANCH)

    def test_no_installed_is_asked_for_but_the_checks_that_stayed_still_ask(self):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            for check in (*self.CHECKS, "origin200-gdi-scene", "origin200-audio"):
                with self.subTest(check):
                    env = dict(PATH="/usr/bin:/bin", WORK=str(d / "w"), BUILD=str(d), NT_KITS=str(d))
                    r = subprocess.run(["bash", str(HERE / "boot"), check], env=env, capture_output=True, text=True)
                    self.assertNotEqual(r.returncode, 0)
                    self.assertEqual("INSTALLED" in r.stderr, check not in self.CHECKS, r.stderr)

    def test_the_desktop_reads_its_disk_through_devarc_not_a_ram_disk(self):
        line = re.search(r"^case \$check in [^\n]*\|origin200-desktop\|[^\n]*RAMDISK=0[^\n]*esac$", self.BOOT, re.M).group(0)
        for check, ramdisk, code in (("origin200-desktop", 1, 2), ("origin200-desktop", 0, 0), ("origin200-prom-desktop", 1, 0)):
            r = subprocess.run(["bash", "-c", f"check={check} ramdisk={ramdisk}\n{line}"], capture_output=True, text=True)
            self.assertEqual(r.returncode, code, (check, ramdisk, r.stderr))

    def test_the_setup_disk_installs_on_vga_so_the_rad4_service_has_no_mode_of_its_own(self):
        sif = (HERE.parent.parent / "ip27/setup/winnt.sif").read_text()
        self.assertNotIn("[DisplayDrivers]", sif)
        self.assertIn("XResolution = 800", sif)

    def test_the_proof_crops_leave_out_the_computer_name_and_the_product_id(self):
        for check in self.CHECKS:
            with self.subTest(check):
                toml = bc.tomllib.loads((HERE / "checks" / f"{check}.toml").read_text())
                self.assertIn("origin200-setup", toml["about"])
                crops = {(p["name"], tuple(p["crop"])) for p in toml["proof"]}
                self.assertEqual(crops & {("winmsd-version", (426, 290, 428, 88)), ("winmsd-system", (426, 290, 428, 88))}, set())
                self.assertIn(("winmsd-version", (426, 310, 428, 68)), crops)
                self.assertEqual([s["crop"] for s in toml["screen"] if s["shot"] == "winmsd-version"], [[458, 545, 220, 34]])


class O2SetupDiskTest(SetupDiskTest):
    """The same stamp rules for o2-setup: its answer-file directory and check file are inputs."""
    CHECK, DIR = "o2-setup", "ip32"
    FILES = [f.replace("ip22", "ip32").replace("indy-setup", "o2-setup") for f in SetupDiskTest.FILES]


class Origin200MpSetupDiskTest(SetupDiskTest):
    """The same stamp rules for the two-processor Origin 200's Setup check: each of its answer files is an input."""
    CHECK, DIR = "origin200-mp-setup", "ip27"
    FILES = [f.replace("ip22/setup", "ip27/setup-vga-mp").replace("indy-setup", "origin200-mp-setup") for f in SetupDiskTest.FILES]

    def test_the_stamp_reads_the_real_answer_file_directory(self):
        self.assertEqual(sorted(p.name for p in (HERE.parent.parent / "ip27/setup-vga-mp").iterdir()), ["manifest.toml", "txtsetup.oem", "winnt.sif"])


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
        self.assertNotIn("[Files.display", oem)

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
        guard = next(l for l in self.BOOT.splitlines() if l.startswith("case $check in") and "INSTALLED:?" in l)
        for name in ("origin200-mp-desktop", "origin200-mp-prom-desktop"):
            self.assertIn(f"|{name}|", guard)
            self.assertIn(f"[ $check = {name} ]", self.BOOT)
        self.assertIn("setup_disk origin200-mp-setup", self.BOOT)
        self.assertIn("--file i8042prt.sys=/o/ioc3kbd.sys", self.BOOT)
        for name in ("origin200-mp-desktop", "origin200-mp-prom-desktop"):
            check = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
            self.assertIn("origin200-mp-setup", check["about"])
            self.assertEqual({s["shot"] for s in check["screen"] if not s.get("proof")}, {"logon-dialog", "desktop"})


class Origin2000DesktopOnSetupDiskTest(unittest.TestCase):
    """The five Origin 2000 desktop checks take a refreshed copy of their Setup check's disk, with no INSTALLED."""
    CHECKS = {"origin2000-desktop": "origin2000-setup", "origin2000-prom-desktop": "origin2000-setup",
              "origin2000-mp2-desktop": "origin2000-mp2-setup", "origin2000-mp2-prom-desktop": "origin2000-mp2-setup",
              "origin2000-mp4-desktop": "origin2000-mp2-setup"}
    BOOT = (HERE / "boot").read_text()
    BRANCH = re.search(r'^elif \[ "\$check" = origin200-desktop \].*?(?=^else$)', BOOT, re.S | re.M).group(0)

    def run_branch(self, check, **env):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "out").mkdir()
            script = ('if false; then :\n' + self.BRANCH + 'fi\n')
            pre = ('check=%s out=%s/out hal=/h.dll iso=/cd.iso\nctr() { echo "ctr $*" >>%s/log; }\n'
                   'setup_disk() { echo "setup_disk $*" >>%s/log; setup_disk_path=%s/disk.raw; echo x >"$setup_disk_path"; }\n') % (check, d, d, d, d)
            r = subprocess.run(["bash", "-c", pre + script], env={**os.environ, **env}, capture_output=True, text=True)
            log = (d / "log").read_text().splitlines() if (d / "log").exists() else []
            return r, log, (d / "out/disk/big.img").exists()

    def test_each_check_makes_its_disk_through_its_own_setup_check_and_refreshes_a_copy(self):
        for check, setup in self.CHECKS.items():
            with self.subTest(check):
                r, log, copied = self.run_branch(check)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual(log[0], f"setup_disk {setup} /h.dll")
                self.assertTrue(copied)
                refresh = [l for l in log if "ntsetup/refresh" in l]
                self.assertEqual(len(refresh), 1)
                self.assertIn("/o/disk/big.img --hal /o/hal.dll --file i8042prt.sys=/o/ioc3kbd.sys --display rad4=/o/rad4.sys,/o/rad4.dll", refresh[0])
                self.assertTrue(any("MIPS/FRAMEBUF.DL_" in l and "/o/rad4.dll" in l for l in log))

    def test_a_display_mode_the_bigdisk_path_would_set_is_refused(self):
        r, log, _ = self.run_branch("origin2000-desktop", DISPLAY_MODE="800 600 16 60")
        self.assertEqual(r.returncode, 2)
        self.assertEqual(log, [])

    def test_the_gdi_scene_and_audio_checks_stay_on_the_bigdisk_path(self):
        for check in ("origin2000-rad4-gdi-scene", "origin2000-audio"):
            self.assertNotIn(check, self.BRANCH)

    def test_no_installed_is_asked_for_but_the_checks_that_stayed_still_ask(self):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "io6").write_bytes(b"")
            for check in (*self.CHECKS, "origin2000-rad4-gdi-scene", "origin2000-audio"):
                with self.subTest(check):
                    env = dict(PATH="/usr/bin:/bin", WORK=str(d / "w"), BUILD=str(d), NT_KITS=str(d), IO6_PROM=str(d / "io6"))
                    r = subprocess.run(["bash", str(HERE / "boot"), check], env=env, capture_output=True, text=True)
                    self.assertNotEqual(r.returncode, 0)
                    self.assertEqual("INSTALLED" in r.stderr, check not in self.CHECKS, r.stderr)

    def test_setup_dir_names_the_answer_files_each_origin_setup_check_installs_from(self):
        src = re.search(r"^setup_src\(\) \{\n.*?^\}\n", self.BOOT, re.S | re.M).group(0)
        fn = re.search(r"^setup_dir\(\) \{\n.*?^\}\n", self.BOOT, re.S | re.M).group(0)
        for check, dirname in (("origin200-setup", "ip27/setup"), ("origin2000-setup", "ip27/setup-vga"), ("origin2000-mp2-setup", "ip27/setup-mp")):
            # the stamp reads the directory the Setup run hands to prepare as SETUP
            r = subprocess.run(["bash", "-c", src + f"setup_src {check}"], capture_output=True, text=True)
            self.assertEqual(r.stdout.strip(), dirname)
            r = subprocess.run(["bash", "-c", "repo=/r\n" + fn + f"setup_dir {check}"], capture_output=True, text=True)
            self.assertEqual(r.stdout.strip(), "/r/" + dirname)

    def test_the_setup_disk_layout_puts_d_at_the_sector_the_tools_read(self):
        loader = importlib.machinery.SourceFileLoader("refresh", str(HERE.parent / "ntsetup" / "refresh"))
        refresh = importlib.util.module_from_spec(importlib.util.spec_from_loader("refresh", loader))
        loader.exec_module(refresh)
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
            self.assertEqual(refresh.partitions(str(disk)), (32 * 512, 12320 * 512))
        self.assertIn("12320", (HERE.parent / "ntsetup" / "mkdisk.sh").read_text())

    def test_the_proof_crops_leave_out_the_computer_name_and_the_product_id(self):
        for check in self.CHECKS:
            with self.subTest(check):
                toml = bc.tomllib.loads((HERE / "checks" / f"{check}.toml").read_text())
                self.assertIn(setup := self.CHECKS[check], toml["about"])
                if "proof" not in toml:
                    self.assertIn("proof stage", toml["about"])  # a check without the stage must say so
                    continue
                crops = {(p["name"], tuple(p["crop"])) for p in toml["proof"]}
                self.assertEqual(crops & {("winmsd-version", (426, 290, 428, 88)), ("winmsd-system", (426, 290, 428, 88))}, set())
                self.assertIn(("winmsd-version", (426, 310, 428, 68)), crops)
                version = [s for s in toml["screen"] if s["shot"] == "winmsd-version"]
                self.assertEqual([s["crop"] for s in version], [[458, 545, 220, 34]])


class BootFunctionTest(unittest.TestCase):
    """`boot`'s refresh_files and d_offset, run on their own."""

    def setUp(self):
        text = (HERE / "boot").read_text()
        self.funcs = "".join(re.search(rf"^{name}\(\) \{{\n.*?^\}}\n", text, re.S | re.M).group(0) for name in ("refresh_files", "d_offset"))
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

    def test_the_o2_refresh_list_installs_the_keyboard_driver_as_i8042prt(self):
        r = self.sh("refresh_files o2-desktop")
        self.assertEqual(r.stdout.split(), ["crime.sys=/o/crime.sys", "crime.dll=/o/crime.dll", "i8042prt.sys=/o/macekbd.sys"])

    def test_the_indy_refresh_list_is_unchanged(self):
        r = self.sh("refresh_files indy-desktop")
        self.assertEqual(r.stdout.split(), ["wd33c93.sys=/o/wd33c93.sys", "newport.sys=/o/newport.sys", "newport.dll=/o/newport.dll"])

    def test_the_three_o2_desktop_checks_need_no_installed_disk(self):
        text = (HERE / "boot").read_text()
        free = re.search(r'^case \$check in ([^)]*)\) ;; \*\) : "\$\{INSTALLED:\?\}"', text, re.M).group(1).split("|")
        for check in ("o2-desktop", "o2-prom-desktop", "o2-r10000-prom-desktop"):
            self.assertIn(check, free)
        for check in ("o2-gdi-scene-8", "o2-gl-scene", "o2-stop", "o2-ntdll"):
            self.assertNotIn(check, free)

    def test_a_check_with_no_refresh_list_is_refused(self):
        self.assertNotEqual(self.sh("refresh_files origin200-desktop").returncode, 0)

    def test_d_is_the_second_partition_of_the_bigdisk_image(self):
        d = self.disk((1, 32), (6, 4128))
        self.assertEqual(self.sh(f"d_offset {d}").stdout.strip(), str(4128 * 512))

    def test_d_is_the_first_logical_drive_of_a_setup_disk(self):
        d = self.disk((6, 32), (5, 12288), ebr=32, ebr_at=12288)
        self.assertEqual(self.sh(f"d_offset {d}").stdout.strip(), str(12320 * 512))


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

    def test_the_net_disk_keeps_the_display_mode_the_serial_branch_would_drop(self):
        # without it first logon opens Display Properties and its Invalid Display Settings box, which take the typed ping
        branch = re.search(r'if \[ "\$serial" = net \]; then\n(.*?)\n  fi', self.BOOT, re.S).group(1)
        self.assertIn('"DISPLAY_MODE=800 600 16 60"', branch)

    def test_origin2000_net_has_a_check_file_that_wants_ten_replies_both_ways(self):
        a = tomllib.loads((CHECKS / "origin200-net.toml").read_text())
        b = tomllib.loads((CHECKS / "origin2000-net.toml").read_text())
        self.assertEqual(b["name"], "origin2000-net")
        self.assertEqual(b["run"], "tools/bootcheck/boot origin2000-net")
        self.assertEqual(b["blob"], a["blob"])


if __name__ == "__main__":
    unittest.main()
