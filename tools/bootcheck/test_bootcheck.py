import hashlib
import math
import importlib.machinery
import importlib.util
import pathlib
import re
import struct
import subprocess
import sys
import tempfile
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
        self.assertEqual(got.split("+")[:4], ["236", "160", "326", "120"])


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

    def test_an_unknown_step_is_an_error(self):
        with self.assertRaises(ValueError):
            self.run_script("jump 3", FakeConsole(self.RED))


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

    def test_the_check_file_parses_and_asks_for_four_processors(self):
        check = bc.tomllib.loads((HERE / "checks" / "origin350-mp-prom-desktop.toml").read_text())
        res = [m["re"] for m in check["marker"]]
        for r in res:
            re.compile(r)
        self.assertIn(r"4 System Processors \[[^]]*\] MultiProcessor Kernel", res)
        self.assertEqual(sum("class 1 type 1 key" in r for r in res), 4)
        self.assertNotIn(r"1 System Processor \[", res)
        self.assertEqual({s["shot"] for s in check["screen"]}, {"logon-dialog", "desktop"})
        self.assertIn("to record at the first passing run", check["about"].lower())


if __name__ == "__main__":
    unittest.main()
