import fnmatch
import gzip
import hashlib
import math
import shutil
import importlib.machinery
import itertools
import importlib.util
import ast
import os
import os
import pathlib
import re
import select
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import tomllib
import types
import unittest
import unittest.mock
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

    def test_an_absent_line_fails_the_check_wherever_it_appears(self):
        check = {"name": "t", "absent": [{"re": r"notice: \w+"}]}
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "log"
            for text, want in ((b"banner\n", 0), (b"banner\nnotice: nt\n", 1), (b"notice: nt\nbanner\n", 1)):
                p.write_bytes(text)
                self.assertEqual(len(bc.verify(check, p, {})), want, text)


class AudioMarkerOrderTest(unittest.TestCase):
    """The installed NT loads ice1724.sys before ioc4kbd.sys, so the audio markers come first."""

    def test_the_installed_boot_of_tezro_audio_up_setup_matches_its_markers(self):
        check = bc.tomllib.loads((CHECKS / "tezro-audio-up-setup.toml").read_text())
        log = HERE / "testdata" / "tezro-audio-up-setup-serial.txt"
        self.assertEqual(bc.verify({"name": check["name"], "marker": check["marker"]}, log, {}), [])

    def test_the_ice1724_markers_precede_ioc4kbd_in_the_tezro_and_fuel_audio_checks(self):
        for f in sorted(list(CHECKS.glob("tezro*audio*.toml")) + list(CHECKS.glob("fuel*audio*.toml"))):
            res = [m["re"] for m in bc.tomllib.loads(f.read_text()).get("marker", [])]
            ice = [i for i, r in enumerate(res) if r.startswith("ice1724:")]
            kbd = [i for i, r in enumerate(res) if r.startswith("ioc4kbd:")]
            self.assertTrue(ice, f.name)
            if kbd:
                self.assertLess(max(ice), min(kbd), f.name)


class ProofStageBudgetTest(unittest.TestCase):
    """The facts stage may lengthen a run but never shorten it: it cut Setup's 4200 s to 1800 and a loaded host's GUI mode ran out."""

    def secs_after(self, before, env=None):
        fn = re.search(r"^proof_stage\(\) \{\n.*?\n\}\n", (HERE / "boot").read_text(), re.M | re.S)[0]
        script = f'{fn}\nproof=1 port=ip22 toml=indy-setup out=/o here=/nowhere shotargs= secs={before}\nproof_stage >/dev/null 2>&1\necho $secs'
        r = subprocess.run(["bash", "-c", script], env={**{k: v for k, v in os.environ.items() if k != "SECS"}, **(env or {})}, capture_output=True, text=True)
        return r.stdout.strip()

    def test_setups_budget_survives_the_facts_stage(self):
        self.assertEqual(self.secs_after("4200"), "4200")

    def test_a_shorter_run_gets_the_stages_time_and_secs_still_wins(self):
        self.assertEqual((self.secs_after("440"), self.secs_after("4200", {"SECS": "600"})), ("1800", "600"))


class MachineInitTest(unittest.TestCase):
    """The release archive puts qemu-sgi-machine-init beside QEMU; a build tree keeps it in tools/sgi."""

    def tool_for(self, *files):
        fn = re.search(r"^machine_init\(\) \{.*?\n\}\n", (HERE / "boot").read_text(), re.M | re.S)[0]
        with tempfile.TemporaryDirectory() as d:
            for f in files:
                (pathlib.Path(d) / f).parent.mkdir(parents=True, exist_ok=True)
                (pathlib.Path(d) / f).touch(mode=0o755)
            env = {k: v for k, v in os.environ.items() if k != "QEMU_SGI_MACHINE_INIT"}
            r = subprocess.run(["bash", "-c", f"{fn}\nmachine_init"], env=dict(env, QEMU=f"{d}/qemu-system-mips64"), capture_output=True, text=True)
            return r.stdout.strip().removeprefix(d + "/")

    def test_release_and_build_tree_layouts(self):
        self.assertEqual(self.tool_for("qemu-sgi-machine-init"), "qemu-sgi-machine-init")
        self.assertEqual(self.tool_for("tools/sgi/qemu-sgi-machine-init"), "tools/sgi/qemu-sgi-machine-init")


class GuestIpconfigTest(unittest.TestCase):
    """The adapter blob reads what the typed `ipconfig /all > d:\\ipconfig.txt` wrote, not FACTS.TXT's copy elsewhere on the disk."""

    TEXT = "Description . . . : SGI IOC3 Ethernet\r\n   IP Address. . . . : 198.51.100.2\r\n"

    def readback(self, written):
        fn = re.search(r"^guest_ipconfig\(\) \{\n.*?\n\}\n", (HERE / "boot").read_text(), re.M | re.S)[0]
        with tempfile.TemporaryDirectory() as d:
            out = pathlib.Path(d)
            (out / "disk").mkdir()
            (out / "disk/big.img").write_text(self.TEXT)  # FACTS.TXT's copy
            if written:
                (out / "ipconfig.txt").write_text(self.TEXT)
            stubs = 'd_offset() { echo 0; }\nctr() { case "$3" in *::/ipconfig.txt) cat "$out/ipconfig.txt";; *) return 1;; esac; }\n'
            subprocess.run(["bash", "-c", f"{stubs}{fn}guest_ipconfig 'SGI IOC3 Ethernet'"], env={**os.environ, "out": d}, check=True)
            return (out / "guest-ipconfig.txt").read_text()

    def test_a_command_that_never_ran_leaves_nothing_to_match(self):
        self.assertEqual(self.readback(written=False), "")

    def test_the_commands_file_is_what_the_blob_matches(self):
        blob = tomllib.loads((CHECKS / "origin300-net.toml").read_text())["blob"]
        adapter = next(b["re"] for b in blob if b["name"] == "adapter")
        self.assertRegex(self.readback(written=True), adapter)

    def test_no_check_greps_the_whole_disk_for_the_adapter(self):
        for line in (HERE / "boot").read_text().splitlines():
            self.assertFalse("IP Address" in line and "big.img" in line, line)


class KnownRaceTest(unittest.TestCase):
    STOP = ("*** STOP: 0x0000000A (0x00000000,0x00000002,0x00000000,0x{pc:08X})\r\n"
            "IRQL_NOT_LESS_OR_EQUAL*** {pc:08X} has base at {base:08X} - ntoskrnl.exe\r\n")

    def test_the_image_header_race_is_named_whatever_the_kernels_base(self):
        # seen at base 0x80060000 (Octane) and 0x80450000 (two-node Origin 2000)
        for base in (0x80060000, 0x80450000):
            note = bc.known_nt_race(self.STOP.format(pc=base + 0xA96CC, base=base).replace("\r", ""))
            self.assertIn("image-header mapping race", note)
            # ruling 5: a known-cause failure is never retried, so the note must not tell the reader to rerun
            self.assertIn("not retried", note)
            self.assertNotIn("rerun", note)

    def test_another_null_read_is_not_called_the_race(self):
        self.assertIsNone(bc.known_nt_race(self.STOP.format(pc=0x80060000 + 0x1234, base=0x80060000)))
        self.assertIsNone(bc.known_nt_race("ioc3kbd: ready\r\n"))


class MultiprocessorStop3bTest(unittest.TestCase):
    """The two-processor win32k start-up stop (D-0029): the serial log has only the STOP text and ntoskrnl frames."""
    LOG = ("Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).\n"
           "{cpus} [256 MB Memory] {kind}\n"
           "ioc3kbd: ready\n"
           "*** STOP: 0x0000003B (0x00000000,0x00000000,0x00000000,0x00000000)\n"
           "SYSTEM_SERVICE_EXCEPTION\n"
           "Callee-Sp Return-Ra  Dll Base - Name\n"
           " ED060140 800F9568 : 80060000 - ntoskrnl.exe\n")

    def test_the_stop_on_a_two_processor_kernel_is_named_and_not_retried(self):
        note = bc.known_nt_race(self.LOG.format(cpus="2 System Processors", kind="MultiProcessor Kernel"))
        self.assertIn("D-0029", note)
        self.assertIn("not retried", note)
        self.assertNotIn("rerun", note)

    def test_the_failure_stays_a_problem_with_the_named_cause(self):
        with tempfile.TemporaryDirectory() as d:
            log = pathlib.Path(d) / "log"
            log.write_text(self.LOG.format(cpus="2 System Processors", kind="MultiProcessor Kernel"))
            problems = bc.verify({"name": "t"}, log, {})
        self.assertEqual(len(problems), 1)
        self.assertIn("D-0029", problems[0])

    def test_the_origin300_log_that_d0029_rests_on_is_named(self):
        text = (HERE / "testdata" / "origin300-setup-stop3b-serial.txt").read_text(errors="replace")
        self.assertIn("D-0029", bc.known_nt_race(text))

    def test_the_octane2_stop_in_the_registry_is_not_called_the_win32k_race(self):
        # lsass, a registry key control block: the frame list reaches ntoskrnl routines past the bug check's own call
        text = (HERE / "testdata" / "octane2-mp-setup-stop3b-serial.txt").read_text(errors="replace")
        self.assertIsNone(bc.known_nt_race(text))
        with tempfile.TemporaryDirectory() as d:
            log = pathlib.Path(d) / "log"
            log.write_text(text)
            self.assertFalse(any("D-0029" in p for p in bc.verify({"name": "t", "marker": [{"re": "Logon Information"}]}, log, {})))

    def test_a_stop_with_no_frame_list_is_not_called_the_race(self):
        text = self.LOG.format(cpus="2 System Processors", kind="MultiProcessor Kernel").split(" ED060140")[0]
        self.assertIsNone(bc.known_nt_race(text))

    def test_a_uniprocessor_stop_or_another_stop_is_not_called_the_race(self):
        self.assertIsNone(bc.known_nt_race(self.LOG.format(cpus="1 System Processor", kind="MultiProcessor Kernel")))
        other = self.LOG.format(cpus="2 System Processors", kind="MultiProcessor Kernel").replace("0000003B", "0000001E")
        self.assertIsNone(bc.known_nt_race(other))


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


class AnswersScriptTest(unittest.TestCase):
    def test_each_answer_waits_for_its_screen_saves_it_and_presses_its_keys(self):
        check = {"answer": [{"name": "licence", "crop": [0, 40, 640, 160], "sha256": "ab" * 32, "keys": ["pgdn*3", "f8"], "within": 300},
                            {"name": "restart", "crop": [1, 2, 3, 4], "sha256": "cd" * 32, "keys": ["ret"], "wait": 20}]}
        self.assertEqual(bc.answers_script(check, "/o", "ppm"),
                         f"gate 0+40+640+160+{'ab' * 32} 300|shot /o/licence.ppm|key pgdn|key pgdn|key pgdn|key f8|gate 1+2+3+4+{'cd' * 32} 900|shot /o/restart.ppm|key ret|wait 20")

    def test_a_click_moves_the_pointer_in_steps_presses_the_button_and_returns_the_pointer(self):
        check = {"answer": [{"name": "net", "crop": [1, 2, 3, 4], "sha256": "ef" * 32, "click": [-12, 7], "keys": ["ret"]}]}
        self.assertEqual(bc.answers_script(check, "/o", "ppm"),
                         f"gate 1+2+3+4+{'ef' * 32} 900|shot /o/net.ppm|move -5 5 300|move -5 2 300|move -2 0 300|shot /o/net-pointer.ppm|click|change 300|move 5 -5 300|move 5 -2 300|move 2 0 300|key ret")

    def test_until_presses_the_key_again_each_time_the_screen_does_not_show_the_crop(self):
        check = {"answer": [{"name": "lic", "crop": [1, 2, 3, 4], "sha256": "ab" * 32, "until": {"key": "pgdn", "crop": [5, 6, 7, 8], "sha256": "cd" * 32, "max": 40}, "keys": ["f8"]}]}
        self.assertEqual(bc.answers_script(check, "/o", "ppm"),
                         f"gate 1+2+3+4+{'ab' * 32} 900|shot /o/lic.ppm|label lic-more|key pgdn|gate 5+6+7+8+{'cd' * 32} 5 retry lic-more 40|key f8")

    def test_a_check_without_answers_has_no_steps(self):
        self.assertEqual(bc.answers_script({}, "/o", "ppm"), "")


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


class ScreenTest(unittest.TestCase):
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
            check = {"name": "t", "screen": [dict(shot="desktop", crop=[0, 0, 2, 1], sha256="0" * 64)]}
            got = bc.verify(check, d / "log", {"desktop": d / "missing.ppm"})
            self.assertEqual(len(got), 1)
            self.assertIn("desktop", got[0])

    def test_no_check_file_gates_on_system_properties_or_winmsd_pixels(self):
        self.assertEqual([p for p in bc.lint_problems({f.name: f.read_text() for f in (HERE / "checks").glob("*.toml")}, "") if "pixels" in p], [])
        bad = 'name = "t"\n[[proof]]\nname = "sysdm"\n[[screen]]\nshot = "winmsd-version"\n'
        self.assertEqual(len([p for p in bc.lint_problems({"t.toml": bad}, "") if "pixels" in p]), 2)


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

    def wheel(self, notches):
        self.sent.append(f"wheel {notches}")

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

    def test_a_wheel_step_turns_the_wheel_and_waits_for_nothing_on_the_screen(self):
        drv = FakeConsole(self.RED)
        ok, failed, _ = self.run_script("wheel 2|wheel -1|key done", drv)
        self.assertEqual((ok, failed, drv.sent), (True, False, ["wheel 2", "wheel -1", "done"]))

    def test_a_key_the_guest_drops_is_pressed_again_until_the_page_shows(self):
        # the first press changes nothing (a dropped key), so the key goes again; the second shows the end page
        drv = FakeConsole(self.RED, self.RED, self.RED, self.RED, self.BLUE)
        ok, failed, _ = self.run_script(f"label m|key pgdn|gate {self.GATE} 5 retry m 40|key f8", drv)
        self.assertEqual((ok, failed, drv.sent), (True, False, ["pgdn", "pgdn", "f8"]))

    def test_an_unknown_step_is_an_error(self):
        with self.assertRaises(ValueError):
            self.run_script("jump 3", FakeConsole(self.RED))


class GateRetryTest(unittest.TestCase):
    def test_a_gate_that_never_shows_resends_its_keys_the_number_of_times_asked(self):
        drv = FakeConsole((255, 0, 0))
        run_gate = "0+0+1+1+" + hashlib.sha256(bytes((0, 0, 255))).hexdigest()
        now = [0.0]
        with tempfile.TemporaryDirectory() as d:
            ok = bc.run_script(f"label a|label a-run|key ctrl-esc|key r|gate {run_gate} 5 retry a-run 4 esc,esc|key done", drv, 1000,
                               d + "/f.ppm", lambda s: now.__setitem__(0, now[0] + s), lambda: now[0])
        self.assertFalse(ok)
        self.assertEqual(drv.sent.count("ctrl-esc"), 5)


class ClickTest(unittest.TestCase):
    CHECK = {"name": "t", "click": {"after": "welcome", "moves": [[-600, -600], [342, 0]]},
             "screen": [{"shot": "desktop", "crop": [0, 0, 1, 1], "sha256": "aa"}], "proof": [{"name": "welcome", "crop": [0, 0, 1, 1], "sha256": "bb"}]}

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

    def test_a_file_the_run_never_wrote_fails_the_check(self):
        with tempfile.TemporaryDirectory() as d:
            log = pathlib.Path(d) / "log"
            log.write_bytes(b"")
            check = {"name": "t", "blob": [{"name": "host", "re": "0% packet loss"}, {"name": "host1400", "re": "0% packet loss"}]}
            missing = {n: pathlib.Path(d) / f"{n}.txt" for n in ("host", "host1400")}
            problems = bc.verify(check, log, {}, missing)
        self.assertEqual(len(problems), 2, problems)
        self.assertRegex(problems[0], r"^blob host: .*No such file.*host\.txt")
        self.assertRegex(problems[1], r"^blob host1400: .*No such file.*host1400\.txt")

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
    G, H = (192, 0, 2, 2), (192, 0, 2, 1)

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


class PcapSourceTest(unittest.TestCase):
    G, H = (192, 0, 2, 2), (192, 0, 2, 1)

    def frame(self, src, mac):
        f = bytearray(echo_frame(src, self.H, 8, 1, 0))
        f[6:12] = bytes.fromhex(mac)
        return bytes(f)

    def test_the_guests_source_addresses_are_what_its_frames_carry(self):
        frames = [self.frame(self.G, "080069123456"), self.frame(self.G, "080069123456"), self.frame(self.H, "0a0000000001")]
        self.assertEqual(bc.ip_source_macs(pcap(frames), "192.0.2.2"), {"08:00:69:12:34:56"})

    def test_a_second_source_address_shows_up(self):
        frames = [self.frame(self.G, "080069123456"), self.frame(self.G, "080069abcdef")]
        self.assertEqual(bc.ip_source_macs(pcap(frames), "192.0.2.2"), {"08:00:69:12:34:56", "08:00:69:ab:cd:ef"})

    def test_a_guest_that_sent_nothing_has_no_address(self):
        self.assertEqual(bc.ip_source_macs(pcap([self.frame(self.H, "0a0000000001")]), "192.0.2.2"), set())


class FakeHive:
    """Just enough of hivex: nodes are (name, children, values) lists."""

    def __init__(self, sets):
        self.tree = ("root", [(cs, [("Services", [(n, [("Parameters", [], {})] if params else [], {}) for n, params in services], {})], {})
                              for cs, services in sets.items()], {})

    def root(self):
        return self.tree

    def node_name(self, n):
        return n[0]

    def node_children(self, n):
        return n[1]

    def node_get_child(self, n, name):
        return next((c for c in n[1] if c[0].lower() == name.lower()), None)

    def node_set_value(self, n, v):
        n[2][v["key"]] = (v["t"], v["value"])


class NetworkAddressTest(unittest.TestCase):
    def values(self, h, cs, service):
        services = h.node_get_child(h.node_get_child(h.root(), cs), "Services")
        params = h.node_get_child(h.node_get_child(services, service), "Parameters")
        return params and params[2]

    def test_every_control_set_gets_the_string_on_the_adapter_and_not_on_the_driver_service(self):
        services = [("bcm570x", True), ("bcm570x1", True), ("Tcpip", True)]
        h = FakeHive({"ControlSet001": services, "ControlSet002": services})
        self.assertEqual(bc.set_network_address(h, "02:00:00:aa:bb:cc"), ["bcm570x1", "bcm570x1"])
        want = {"NetworkAddress": (1, "020000AABBCC\0".encode("utf-16le"))}
        self.assertEqual(self.values(h, "ControlSet001", "bcm570x1"), want)
        self.assertEqual(self.values(h, "ControlSet002", "bcm570x1"), want)
        self.assertEqual(self.values(h, "ControlSet001", "bcm570x"), {})
        self.assertEqual(self.values(h, "ControlSet001", "Tcpip"), {})

    def test_a_hive_with_no_adapter_of_ours_is_reported_by_an_empty_list(self):
        self.assertEqual(bc.set_network_address(FakeHive({"ControlSet001": [("Tcpip", True)]}), "02:00:00:aa:bb:cc"), [])


class StationTest(unittest.TestCase):
    STATUS = "Station MAC : 02:00:00:aa:bb:cc\nGateway MAC : 02:00:de:ad:be:ef\n"
    IPCONFIG = "Ethernet adapter seeq80031:\r\n   Physical Address. . . . . . . . . : 02-00-00-AA-BB-CC\r\n"

    def test_the_chip_and_the_stack_must_both_hold_the_address(self):
        self.assertEqual(bc.station_problems("02:00:00:aa:bb:cc", self.STATUS, self.IPCONFIG), [])
        self.assertEqual(len(bc.station_problems("08:00:69:12:34:56", self.STATUS, self.IPCONFIG)), 2)

    def test_a_missing_report_is_a_problem(self):
        self.assertEqual(len(bc.station_problems("02:00:00:aa:bb:cc", "", self.IPCONFIG)), 1)
        self.assertEqual(len(bc.station_problems("02:00:00:aa:bb:cc", self.STATUS, "File Not Found")), 1)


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

    def test_a_missing_capture_fails_the_check_without_a_traceback(self):
        with tempfile.TemporaryDirectory() as d:
            r = subprocess.run([sys.executable, str(HERE / "bootcheck"), "audio", str(HERE / "checks" / "onyx350-audio.toml"), str(pathlib.Path(d) / "audio.wav")],
                               capture_output=True, text=True)
        self.assertEqual(r.returncode, 1, r.stderr)
        self.assertNotIn("Traceback", r.stderr)
        self.assertEqual(r.stdout.splitlines()[-1], "bootcheck: onyx350-audio: audio: FAILED")
        self.assertIn("audio.wav", r.stdout.splitlines()[0])


class NetnsVideoTest(unittest.TestCase):
    """The net checks run in their own user namespace, where podman is refused: a recorded run's video is encoded after it has left."""
    # unshare stands in for the namespace (netns passes it -Urn sh -c SETUP sh CMD...) and the engine refuses inside it, as podman does
    UNSHARE = '#!/bin/sh\nshift 5\nINSIDE=1 exec "$@"\n'
    ENGINE = ('#!/bin/sh\n[ -z "${INSIDE:-}" ] || { echo "Error: permission denied" >&2; exit 125; }\n'
              '[ "$1" = run ] || exit 0\nfor a; do case $a in *:/v) echo video >"${a%:/v}/out.mp4" ;; esac; done\n')
    # what run-qemu.py does with a recording: a captured frame, then encode() once the emulator has exited; it ends with the check's status
    RUNNER = ('import importlib.machinery, importlib.util, sys\n'
              'loader = importlib.machinery.SourceFileLoader("videorec", sys.argv[1])\n'
              'v = importlib.util.module_from_spec(importlib.util.spec_from_loader("videorec", loader))\n'
              'loader.exec_module(v)\n'
              'c = v.Capture(sys.argv[2] + ".frames", lambda: b"P6 2 2 255\\n" + bytes(12), 2)\n'
              'c.sample(0.0)\nc.finish(1.0)\n'
              'rec = object.__new__(v.Recording)\nrec.prefix, rec.extra = sys.argv[2], []\nrec.encode()\n'
              'sys.exit(3)\n')

    def netns(self, d, *cmd):
        for name, text in (("unshare", self.UNSHARE), ("engine", self.ENGINE)):
            (d / name).write_text(text)
            (d / name).chmod(0o755)
        env = {**os.environ, "PATH": f"{d}:{os.environ['PATH']}", "CONTAINER_ENGINE": str(d / "engine"), "DEVARC_VIDEO": str(d / "check")}
        return subprocess.run([str(HERE / "netns"), *cmd], env=env, capture_output=True, text=True)

    def test_a_namespaced_run_gets_its_video_and_keeps_its_exit_status(self):
        with tempfile.TemporaryDirectory() as tmp:
            d = pathlib.Path(tmp)
            r = self.netns(d, sys.executable, "-c", self.RUNNER, str(HERE / "videorec"), str(d / "check"))
            self.assertEqual(r.returncode, 3, r.stderr)
            self.assertTrue((d / "check.mp4").exists(), r.stderr)
            self.assertNotIn("permission denied", r.stderr)

    def test_a_run_that_recorded_nothing_gets_no_video_from_an_earlier_runs_frames(self):
        with tempfile.TemporaryDirectory() as tmp:
            d = pathlib.Path(tmp)
            (d / "check.frames").mkdir()
            (d / "check.frames" / "index.tsv").write_text("0.000\tf000001.png\n")
            (d / "check.frames" / "f000001.png").write_bytes(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\2\0\0\0\2" + bytes(9))
            r = self.netns(d, "false")
            self.assertEqual(r.returncode, 1, r.stderr)
            self.assertFalse((d / "check.mp4").exists())


class UsbTraceTest(unittest.TestCase):
    """origin300-net traces the keystroke path and keeps the trace only of a failed run."""

    BOOT = (HERE / "boot").read_text()
    # one NAKed poll, then one that completed with a report
    LOG = """t usb_ohci_ed_pkt_flags fa=1 en=1 idle
t usb_ohci_td_pkt_full OUT data:  00
t usb_ohci_td_packet_status status=-2
t input_event_key_qcode con -1, key qcode a, down 1
t usb_ohci_ed_pkt_flags fa=1 en=1 done
t usb_ohci_td_pkt_full OUT data:  00
t usb_ohci_td_packet_status status=0
t usb_ohci_td_pkt_full IN data:  00 00 04
"""

    def run_trace(self, ending, usb_trace="1"):
        fns = "".join(re.search(rf"^usb_trace_{n}\(\) \{{\n.*?\n\}}\n", self.BOOT, re.M | re.S)[0] for n in ("start", "end"))
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        out = pathlib.Path(tmp.name)
        script = f'set -eu\nhere={HERE} out={out} usb_trace={usb_trace} nt_disk=-disk\n{fns}usb_trace_start\necho "$nt_disk"\n{ending}\n'
        r = subprocess.run(["bash", "-c", script], capture_output=True, text=True, timeout=30)
        return r, out

    def qemu(self, rc):
        return f"cat >\"$out/usb-trace.fifo\" <<'END'\n{self.LOG}END\nexit {rc}"

    def test_the_qemu_command_line_gets_the_trace_options(self):
        r, out = self.run_trace("exit 0")
        self.assertEqual(r.stdout.strip(), f"-disk -msg timestamp=on -D {out}/usb-trace.fifo -trace events={HERE}/usbtrace.events")
        self.assertLess(self.BOOT.index("\n  usb_trace_start\n"), self.BOOT.index('DEVARC_QEMU_ARGS="$nt_disk $shim_disk'))

    def test_only_the_origin300_net_route_is_traced(self):
        part = self.BOOT[self.BOOT.index('net_ip35=""'):self.BOOT.index("# the station address a net check")]
        for check, want in (("origin300-net", "1"), ("fuel-net", ""), ("origin300-serial", ""), ("origin350-net", "")):
            r = subprocess.run(["bash", "-c", f'check={check}\n{part}\necho "$usb_trace"'], capture_output=True, text=True)
            self.assertEqual(r.stdout.strip(), want, check)
        r, out = self.run_trace("exit 1", usb_trace="")
        self.assertEqual((r.stdout.strip(), list(out.iterdir())), ("-disk", []))

    def test_a_failed_run_keeps_the_trace_compressed_without_the_idle_polls(self):
        r, out = self.run_trace(self.qemu(3))
        self.assertEqual(r.returncode, 3, r.stderr)
        self.assertEqual([p.name for p in out.iterdir()], ["usb-trace.log.gz"])
        kept = gzip.decompress((out / "usb-trace.log.gz").read_bytes()).decode()
        lines = self.LOG.splitlines(True)
        self.assertEqual(kept, "".join(lines[3:]))

    def test_a_passing_run_removes_the_trace(self):
        r, out = self.run_trace(self.qemu(0))
        self.assertEqual((r.returncode, list(out.iterdir())), (0, []), r.stderr)

    def test_a_run_that_fails_before_qemu_opens_the_log_still_ends(self):
        r, _ = self.run_trace("exit 1")
        self.assertEqual(r.returncode, 1, r.stderr)


class NetEvidenceTest(unittest.TestCase):
    """A net check keeps NT's whole ping output and the keys it sent, however the run ends."""

    BOOT = (HERE / "boot").read_text()

    def test_a_run_that_dies_keeps_the_whole_ping_files_and_its_status(self):
        fns = "".join(re.search(rf"^{n}\(\) \{{(?:.*?\n\}}|[^\n]*\}})\n", self.BOOT, re.M | re.S)[0]
                      for n in ("keylog_start", "ping_evidence_start", "ping_evidence"))
        with tempfile.TemporaryDirectory() as d:
            # the guest's D: holds only the first ping's output
            stubs = 'ctr() { case "$3" in *::/ping.txt*) echo "Request timed out." >"$out/ping.txt" ;; *) return 1 ;; esac; }\nd_offset() { echo 0; }\n'
            script = f'set -eu\nout={d}\n{stubs}{fns}ping_evidence_start\necho "$DEVARC_KEYLOG"\nexit 3\n'
            r = subprocess.run(["bash", "-c", script], capture_output=True, text=True)
            self.assertEqual(r.returncode, 3, r.stderr)
            self.assertEqual(r.stdout.splitlines(), [f"{d}/keys.log", "guest ping.txt:", "Request timed out.", "guest ping1400.txt: not on D:", f"keys sent: {d}/keys.log"])

    def test_every_qemu_net_route_starts_the_evidence(self):
        for script in ("origin350-net", "o2-net", "octane-net"):
            for m in re.finditer(rf'serialtest" seq "\$here/{script}\.script"', self.BOOT):
                block = self.BOOT[self.BOOT.rfind(" then\n", 0, m.start()):self.BOOT.find("run-qemu.py", m.start())]
                self.assertIn("ping_evidence_start", block, script)
        self.assertIn('keylog_start\n    QEMU_EXTRA="$qemu_extra" DEVARC_MACHINE=${machine:-origin200},mac=$station_mac', self.BOOT)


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
        self.assertIn("lacks QEMU commit 26d07c743ec", r.stderr)


class BootConcurrentTest(unittest.TestCase):
    """A second boot of a check already running under the same WORK must not touch the first one's output."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        d = self.d = pathlib.Path(self.tmp.name)
        (d / "hals").mkdir()
        (d / "hals" / "ip30.dll").write_bytes(b"")
        # a stand-in engine: it logs each build command; the first one also holds its run until the test makes d/go
        (d / "engine").write_text(f'#!/bin/sh\nfor a; do case $a in */ctr-run) shift; [ ! -e {d}/log ] || {{ echo "$@" >>{d}/log; exit 0; }}; echo "$@" >{d}/log; while [ ! -e {d}/go ]; do sleep 0.1; done; exit 0 ;; esac; shift; done\n')
        (d / "engine").chmod(0o755)
        self.env = dict(PATH="/usr/bin:/bin", BUILD=str(d), NT_KITS=str(d), QEMU=str(d / "qemu"), CONTAINER_ENGINE=str(d / "engine"))

    def start(self, check, work="w"):
        env = dict(self.env, WORK=str(self.d / work))
        return subprocess.Popen(["bash", str(HERE / "boot"), check], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

    def running(self, check):
        out = self.d / "w" / "boot" / check
        for _ in range(100):
            if (self.d / "log").exists():
                return out
            time.sleep(0.1)
        self.fail("the first boot never reached the engine")

    def test_a_second_boot_of_a_running_check_is_refused_and_leaves_its_output(self):
        first = self.start("octane2-mp-desktop")
        try:
            out = self.running("octane2-mp-desktop")
            (out / "screen.ppm").write_bytes(b"first")
            second = self.start("octane2-mp-desktop")
            _, err = second.communicate(timeout=30)
            self.assertNotEqual(second.returncode, 0, err)
            self.assertIn("already running", err)
            self.assertEqual((out / "screen.ppm").read_bytes(), b"first")
            self.assertEqual(len((self.d / "log").read_text().splitlines()), 1)
        finally:
            (self.d / "go").write_text("")
            first.communicate(timeout=60)

    def test_another_check_or_another_work_directory_is_not_held_up(self):
        first = self.start("octane2-mp-desktop")
        try:
            self.running("octane2-mp-desktop")
            (self.d / "go").write_text("")
            for check, work in (("octane-desktop", "w"), ("octane2-mp-desktop", "w2")):
                _, err = self.start(check, work).communicate(timeout=60)
                self.assertNotIn("already running", err)
        finally:
            (self.d / "go").write_text("")
            first.communicate(timeout=60)

    def test_a_finished_boot_leaves_the_check_free_to_run_again(self):
        (self.d / "go").write_text("")
        for _ in range(2):
            _, err = self.start("octane2-mp-desktop").communicate(timeout=60)
            self.assertNotIn("already running", err)

    def waits_for_the_standalone_setup(self, setup, dependent):
        """A dependent check run while its Setup check runs on its own under one WORK waits for that run's disk, as a round starts them."""
        d = self.d
        (d / "hals" / "ip27.dll").write_bytes(b"")
        iso = d / "ftp.zx.net.nz" / "Media" / "Microsoft" / "NTWKS40A.iso"
        iso.parent.mkdir(parents=True)
        iso.write_bytes(b"")
        (d / "drivers").mkdir()
        manifest = (HERE.parent.parent / "ip27").glob("setup*/manifest.toml")
        for name in {n for m in manifest for n in re.findall(r'"build:([^"]+)"', m.read_text())} - {"hal"}:
            (d / "drivers" / name).write_bytes(b"")
        self.env["STAGE"] = "devarc"  # needs no PROM
        first = self.start(setup)
        err = d / "dependent.err"
        second = None
        try:
            self.running(setup)
            with err.open("w") as f:
                second = subprocess.Popen(["bash", str(HERE / "boot"), dependent], env=dict(self.env, WORK=str(d / "w")), stdout=subprocess.DEVNULL, stderr=f)
            for _ in range(300):
                if second.poll() is not None or f"waiting for the {setup} Setup disk" in err.read_text():
                    break
                time.sleep(0.1)
            self.assertNotIn("already running", err.read_text())
            self.assertIn(f"waiting for the {setup} Setup disk", err.read_text())
            self.assertIsNone(second.poll(), err.read_text())
        finally:
            (d / "go").write_text("")
            first.communicate(timeout=120)
            if second:
                second.wait(timeout=120)
        self.assertNotIn("already running", err.read_text())

    def test_the_audio_install_of_the_origin_2000_waits_for_its_running_setup_check(self):
        self.waits_for_the_standalone_setup("origin2000-rad4km-setup", "origin2000-audio-install")

    def test_the_audio_install_of_the_onyx2_waits_for_its_running_setup_check(self):
        self.waits_for_the_standalone_setup("origin2000-setup", "onyx2-audio-install")


class OctanePromRouteTest(unittest.TestCase):
    """Every Octane check that boots an installed disk starts from the little-endian PROM rebuild; OCTANE_STAGE=1 is the bench path."""

    CHECKS = ("octane-audio-install", "octane-audio", "octane-desktop", "octane-dump", "octane-impact-desktop", "octane-impact-gdi-scene",
              "octane-impact-gl-scene", "octane-impact-mxi-desktop", "octane-impact-ssi-desktop", "octane-impact-stop", "octane-impact-stop-cut", "octane-logon", "octane-mp-desktop", "octane-net", "octane-profile",
              "octane-restart", "octane-serial", "octane-stop", "octane2-audio", "octane2-audio-install", "octane2-desktop", "octane2-mp-desktop",
              "octane2-vpro-desktop", "octane2-vpro-gdi-scene", "octane2-vpro-gl-scene", "octane2-vpro-stop", "octane2-vpro-stop-cut",
              "octane2-net", "octane2-serial",
              "octane-vga-setup", "octane2-vga-setup", "octane-vga-mp-setup")
    SETUPS = ("octane-setup", "octane2-setup", "octane-vga-setup", "octane2-vga-setup", "octane-vga-mp-setup", "octane2-vga-mp-setup")

    def builds(self, check, **env):
        """The toolchain commands boot sends the engine before it looks for a disk, with a stand-in engine that logs and succeeds."""
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "hals").mkdir()
            (d / "hals" / "ip30.dll").write_bytes(b"")
            (d / "engine").write_text(f'#!/bin/sh\nfor a; do case $a in */ctr-run) shift; echo "$@" >>{d}/log; exit 0 ;; esac; shift; done\n')
            (d / "engine").chmod(0o755)
            e = dict(PATH="/usr/bin:/bin", WORK=str(d / "w"), BUILD=str(d), NT_KITS=str(d), QEMU=str(d / "qemu"), CONTAINER_ENGINE=str(d / "engine"), **env)
            subprocess.run(["bash", str(HERE / "boot"), check], env=e, capture_output=True, text=True)
            return (d / "log").read_text().splitlines() if (d / "log").exists() else []

    def test_a_desktop_check_builds_the_proms_flash_and_no_stage(self):
        for check in ("octane-desktop", "octane-prom-desktop", "octane2-prom-desktop"):
            log = self.builds(check)
            self.assertTrue(any("devarc/build.sh ip30chain" in l for l in log), (check, log))
            self.assertTrue(any("ip30/prom/build.sh --order le" in l for l in log), (check, log))
            self.assertFalse(any(re.search(r"devarc/build.sh ip30 ", l) for l in log), (check, log))

    def test_a_setup_check_builds_the_proms_flash_and_no_stage(self):
        for check in self.SETUPS:
            log = self.builds(check)
            self.assertTrue(any("devarc/build.sh ip30chain" in l for l in log), (check, log))
            self.assertTrue(any("ip30/prom/build.sh --order le" in l for l in log), (check, log))
            self.assertFalse(any(re.search(r"devarc/build.sh ip30 ", l) for l in log), (check, log))
        log = self.builds("octane2-setup")
        self.assertTrue(any("FEATURES=,vpro " in l and "build.sh ip30chain" in l for l in log), log)

    def test_the_bench_stage_runs_a_setup_check_too(self):
        log = self.builds("octane-vga-setup", OCTANE_STAGE="1")
        self.assertTrue(any(re.search(r"build.sh ip30 ", l) for l in log), log)
        self.assertFalse(any("ip30chain" in l or "ip30/prom" in l for l in log), log)

    def test_the_board_checks_build_the_layer_with_their_boards_feature(self):
        for check, feat in (("octane-impact-desktop", ",impact"), ("octane2-vpro-stop", ",vpro")):
            log = self.builds(check)
            self.assertTrue(any(f"FEATURES={feat} " in l and "build.sh ip30chain" in l for l in log), (check, log))

    def test_the_bench_stage_is_opt_in_and_builds_no_prom(self):
        log = self.builds("octane-impact-desktop", OCTANE_STAGE="1")
        self.assertTrue(any("FEATURES=,impact " in l and re.search(r"build.sh ip30 ", l) for l in log), log)
        self.assertFalse(any("ip30chain" in l or "ip30/prom" in l for l in log), log)

    def test_each_check_expects_the_proms_hand_over_before_every_board_line(self):
        for name in self.CHECKS:
            markers = [m["re"] for m in bc.tomllib.loads((CHECKS / f"{name}.toml").read_text())["marker"]]
            boards = [i for i, r in enumerate(markers) if r.startswith(r"board Octane")]
            self.assertTrue(boards, name)
            for i in boards:
                self.assertTrue(markers[i - 1].startswith("entered from the PROM: layer [0-9]+ bytes, RAM "), (name, markers[i - 1]))


class Ip22PromRouteTest(unittest.TestCase):
    """Every Indy and Indigo2 check that boots an installed disk starts from the little-endian PROM in the one-image flash; IP22_STAGE=1 and the Express checks take the stage."""

    INDY = ("indy-audio-install", "indy-audio", "indy-desktop", "indy-dump", "indy-gdi-scene", "indy-gl-scene", "indy-net", "indy-poweroff", "indy-profile",
            "indy-profile-floor", "indy-r5000-desktop", "indy-restart", "indy-serial", "indy-stop")
    INDIGO2 = ("indigo2-audio-install", "indigo2-desktop", "indigo2-desktop-384m", "indigo2-desktop-384m-3banks", "indigo2-dump", "indigo2-gdi", "indigo2-gl-scene", "indigo2-net", "indigo2-poweroff", "indigo2-profile",
               "indigo2-r5000-desktop", "indigo2-restart", "indigo2-scsi2-disk", "indigo2-serial", "indigo2-sound", "indigo2-stop")

    def builds(self, check, **env):
        """The toolchain commands boot sends the engine before it looks for a disk, with a stand-in engine that logs and succeeds."""
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "hals").mkdir()
            (d / "hals" / "ip22.dll").write_bytes(b"")
            (d / "engine").write_text(f'#!/bin/sh\nfor a; do case $a in */ctr-run) shift; echo "$@" >>{d}/log; exit 0 ;; esac; shift; done\n')
            (d / "engine").chmod(0o755)
            for f in ("gr2hq2", "gr2ge7", "gr2t60", "gr2t72"):
                (d / f).write_bytes(b"")
            e = dict(PATH="/usr/bin:/bin", WORK=str(d / "w"), BUILD=str(d), NT_KITS=str(d), IRIS=str(d), CONTAINER_ENGINE=str(d / "engine"),
                     IP24PROM_PAYLOAD=str(d / "none"), IP22PROM_PAYLOAD=str(d / "none"), EXPRESS_FILES=str(d), **env)
            subprocess.run(["bash", str(HERE / "boot"), check], env=e, capture_output=True, text=True)
            return (d / "log").read_text().splitlines() if (d / "log").exists() else []

    def test_a_desktop_check_builds_the_proms_flash_and_no_stage(self):
        for check in ("indy-desktop", "indy-restart", "indigo2-desktop", "indigo2-stop"):
            log = self.builds(check)
            self.assertTrue(any("devarc/build.sh ip22chain" in l for l in log), (check, log))
            self.assertTrue(any("ip22/prom/build.sh --order le" in l for l in log), (check, log))
            self.assertFalse(any(re.search(r"devarc/build.sh ip22 ", l) for l in log), (check, log))

    def test_every_indigo2_check_builds_the_rev_e_flash_and_seeds_its_93cs56(self):
        text = (HERE / "boot").read_text()
        self.assertEqual(text.count('[ -n "${prom:-}" ] && [ "${iris_machine:-}" = indigo2_ip22 ]'), 2)
        self.assertNotIn('"$check" = indigo2-le-prom-desktop', text)

    def refusal(self, check, **env):
        """What boot says and does when it is asked for a check: the status and what it sent the engine."""
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "engine").write_text(f'#!/bin/sh\necho "$@" >>{d}/log\n')
            (d / "engine").chmod(0o755)
            for f in ("gr2hq2", "gr2ge7", "gr2t60", "gr2t72"):
                (d / f).write_bytes(b"")
            e = dict(PATH="/usr/bin:/bin", WORK=str(d / "w"), BUILD=str(d), NT_KITS=str(d), IRIS=str(d), CONTAINER_ENGINE=str(d / "engine"),
                     IP24PROM_PAYLOAD=str(d / "none"), IP22PROM_PAYLOAD=str(d / "none"), EXPRESS_FILES=str(d), **env)
            r = subprocess.run(["bash", str(HERE / "boot"), check], env=e, capture_output=True, text=True)
            return r.returncode, r.stderr, (d / "log").exists()

    def test_the_stock_prom_route_is_refused_before_anything_is_built(self):
        for check, env in (("indy-desktop", {"IP22_STAGE": "1"}), ("indigo2-desktop", {"IP22_STAGE": "1"}), ("indy-prom-desktop", {}), ("indigo2-prom-desktop", {})):
            rc, err, built = self.refusal(check, **env)
            self.assertEqual((rc, built), (2, False), (check, err))
            self.assertIn("SGI's PROM cannot hand the CPU to NT little-endian without a patched chip", err)

    def test_the_express_desktop_checks_start_from_the_proms_flash_with_the_boards_files_in_it(self):
        rc, err, built = self.refusal("indigo2-express-desktop", SETUP_INNER="1")
        self.assertIn("no HAL at", err, "it gets as far as the inputs of any IP22 check")
        self.assertIn('[ -z "${express:-}" ] || { express_files $check || exit 2; express_dir=$EXPRESS_FILES; }', (HERE / "boot").read_text())
        for name in ("desktop", "gdi", "gl-scene", "stop", "poweroff"):
            check = tomllib.loads((HERE / "checks" / f"indigo2-express-{name}.toml").read_text())
            self.assertTrue(any("handing over to the ARC layer" in m["re"] for m in check["marker"]), name)

    def test_setup_starts_from_the_proms_flash_and_builds_no_stage(self):
        for check in ("indy-setup", "indy-le-prom-setup", "indigo2-setup"):
            log = self.builds(check, SETUP_INNER="1")
            self.assertTrue(any("devarc/build.sh ip22chain" in l for l in log), (check, log))
            self.assertTrue(any("ip22/prom/build.sh --order le" in l for l in log), (check, log))
            self.assertFalse(any(re.search(r"devarc/build.sh ip22 ", l) for l in log), (check, log))

    def test_each_check_expects_the_proms_hand_over_before_its_first_layer_line(self):
        for name in self.INDY + self.INDIGO2:
            markers = [m["re"] for m in bc.tomllib.loads((CHECKS / f"{name}.toml").read_text())["marker"]]
            want = r"shoji PROM \(Indy, little-endian\): handing over to the ARC layer" if name.startswith("indy") else r"shoji PROM \(Indigo2, little-endian\): handing over to the ARC layer"
            self.assertIn(want, markers, name)
            first_hal = next(i for i, r in enumerate(markers) if r.startswith(("Windy HAL \\(", "Windigo2 HAL \\(")))
            self.assertLess(markers.index(want), first_hal, name)

    def test_a_restart_or_dump_expects_the_hand_over_before_each_boot(self):
        for name in ("indy-restart", "indigo2-restart", "indy-dump", "indigo2-dump"):
            markers = [m["re"] for m in bc.tomllib.loads((CHECKS / f"{name}.toml").read_text())["marker"]]
            hals = [i for i, r in enumerate(markers) if r.startswith(("Windy HAL \\(", "Windigo2 HAL \\("))]
            self.assertEqual(len(hals), 2, name)
            for h in hals:
                self.assertIn("handing over to the ARC layer", " ".join(markers[:h][-4:]), (name, h))
            self.assertEqual(sum("handing over" in r for r in markers), 2, name)


class OctaneLogonCropTest(unittest.TestCase):
    def test_the_fixed_time_logon_screen_leaves_out_the_animated_hand_icon(self):
        # the Begin Logon window's hand icon, in screen pixels (x 276 to 323, y 202 to 252), changes frame with time
        screens = bc.tomllib.loads((CHECKS / "octane-logon.toml").read_text())["screen"]
        self.assertTrue(screens)
        for s in screens:
            x, y, w, h = s["crop"]
            self.assertTrue(x >= 324 or x + w <= 276 or y >= 253 or y + h <= 202, s["crop"])


class IndyTranslatedDesktopTest(unittest.TestCase):
    """indy-translated-desktop boots the user's translated Indy image and proves what indy-desktop proves."""
    BOOT = (HERE / "boot").read_text()

    def test_it_proves_the_screens_and_guest_facts_indy_desktop_does(self):
        check, desktop = (bc.tomllib.loads((CHECKS / f"indy-{n}.toml").read_text()) for n in ("translated-desktop", "desktop"))
        self.assertEqual((check["screen"], check["fact"]), (desktop["screen"], desktop["fact"]))
        res = [m["re"] for m in check["marker"]]
        self.assertTrue(any(r.startswith("entered from the PROM: layer") for r in res))
        self.assertFalse(any("handing over to the ARC layer" in r for r in res), "ip22/prom's line; the translated PROM has none")

    def test_without_the_image_it_is_refused_and_sizing_still_works(self):
        with tempfile.TemporaryDirectory() as d:
            env = dict(PATH="/usr/bin:/bin", WORK=f"{d}/w", BUILD=d, NT_KITS=d)
            for image in ({}, {"IP24_TRANSLATED_IMAGE": f"{d}/absent.bin"}):
                r = subprocess.run(["bash", str(HERE / "boot"), "indy-translated-desktop"], env={**env, **image}, capture_output=True, text=True)
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn("IP24_TRANSLATED_IMAGE", r.stderr)
            r = subprocess.run(["bash", str(HERE / "boot"), "--print-resources", "indy-translated-desktop"], env=env, capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)

    def test_the_image_is_the_flash_iris_starts(self):
        self.assertIn('cp "$ip22_image" "$out/devarc/flash-ip24.bin"', self.BOOT)


class O2TranslatedDesktopTest(unittest.TestCase):
    """o2-translated-desktop boots the user's translated O2 image and proves what o2-desktop proves."""
    BOOT = (HERE / "boot").read_text()

    def test_it_proves_the_screens_and_guest_facts_o2_desktop_does(self):
        check, desktop = (bc.tomllib.loads((CHECKS / f"o2-{n}.toml").read_text()) for n in ("translated-desktop", "desktop"))
        self.assertEqual((check["screen"], check["begin_logon"], check["fact"]), (desktop["screen"], desktop["begin_logon"], desktop["fact"]))
        res = [m["re"] for m in check["marker"]]
        self.assertTrue(any("volume header not valid" in r for r in res), "SGI's own autoboot, reading NT's disk")
        self.assertFalse(any("arcfw" in r for r in res), "the layer's console is the display, not the serial line")

    def test_without_the_image_it_is_refused_and_sizing_still_works(self):
        with tempfile.TemporaryDirectory() as d:
            env = dict(PATH="/usr/bin:/bin", WORK=f"{d}/w", BUILD=d, NT_KITS=d)
            for image in ({}, {"IP32_TRANSLATED_IMAGE": f"{d}/absent.bin"}):
                r = subprocess.run(["bash", str(HERE / "boot"), "o2-translated-desktop"], env={**env, **image}, capture_output=True, text=True)
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn("IP32_TRANSLATED_IMAGE", r.stderr)
            r = subprocess.run(["bash", str(HERE / "boot"), "--print-resources", "o2-translated-desktop"], env=env, capture_output=True, text=True)
            self.assertEqual(r.returncode, 0, r.stderr)

    def test_the_image_is_the_flash_the_o2_starts(self):
        self.assertIn('cp "$o2_image" "$out/prom.bin"', self.BOOT)


class O2TranslatedIrixTest(unittest.TestCase):
    """o2-translated-irix boots the user's big-endian translated image to IRIX's login."""
    BOOT = (HERE / "boot").read_text()

    def test_it_proves_irix_reaches_its_login_cleanly(self):
        c = bc.tomllib.loads((CHECKS / "o2-translated-irix.toml").read_text())
        self.assertEqual([m["re"] for m in c["marker"]][-2:], [r"IRIX Release 6\.5 IP32", "console login:"])
        self.assertEqual([a["re"] for a in c["absent"]], [r"((ALERT|PANIC): |XFS internal error).*", r"shoji: exception"])

    def test_without_the_image_it_is_refused_and_sizing_still_works(self):
        with tempfile.TemporaryDirectory() as d:
            env = dict(PATH="/usr/bin:/bin", WORK=f"{d}/w", BUILD=d, NT_KITS=d, QEMU_O2="/nonexistent")
            for image in ({}, {"IP32_TRANSLATED_BE_IMAGE": f"{d}/absent.bin"}):
                r = subprocess.run(["bash", str(HERE / "boot"), "o2-translated-irix"], env={**env, **image}, capture_output=True, text=True)
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn("IP32_TRANSLATED_BE_IMAGE", r.stderr)
            r = subprocess.run(["bash", str(HERE / "boot"), "--print-resources", "o2-translated-irix"], env=env, capture_output=True, text=True)
            self.assertEqual((r.returncode, r.stdout), (0, "1 1024\n"), r.stderr)

    def test_only_the_console_and_autoload_are_set_on_a_copy_of_the_image(self):
        self.assertIn('o2flash.py" env "$IP32_TRANSLATED_BE_IMAGE" "$out/prom.bin" --env console=d --env AutoLoad=No', self.BOOT)


class IndyTranslatedIrixTest(unittest.TestCase):
    """indy-translated-irix boots the user's big-endian translated image to IRIX's login."""
    BOOT = (HERE / "boot").read_text()

    def test_it_proves_irix_reaches_its_login_cleanly(self):
        c = bc.tomllib.loads((CHECKS / "indy-translated-irix.toml").read_text())
        self.assertEqual([m["re"] for m in c["marker"]], [r"IRIX Release 6\.5 IP22", "console login:"])
        self.assertEqual([a["re"] for a in c["absent"]], [r"((ALERT|PANIC): |XFS internal error).*", r"shoji: exception"])

    def test_without_the_image_it_is_refused_and_sizing_still_works(self):
        with tempfile.TemporaryDirectory() as d:
            env = dict(PATH="/usr/bin:/bin", WORK=f"{d}/w", BUILD=d, NT_KITS=d, IRIS="/nonexistent")
            for image in ({}, {"IP24_TRANSLATED_BE_IMAGE": f"{d}/absent.bin"}):
                r = subprocess.run(["bash", str(HERE / "boot"), "indy-translated-irix"], env={**env, **image}, capture_output=True, text=True)
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn("IP24_TRANSLATED_BE_IMAGE", r.stderr)
            r = subprocess.run(["bash", str(HERE / "boot"), "--print-resources", "indy-translated-irix"], env=env, capture_output=True, text=True)
            self.assertEqual((r.returncode, r.stdout), (0, "1 256\n"), r.stderr)

    def test_iris_starts_the_image_big_endian_with_irix_asked_for(self):
        self.assertIn('indy-nvram-seed "$out/nvram-seed.bin" --os-type irix', self.BOOT)
        self.assertIn('DEVARC_LE_FLASH=$IP24_TRANSLATED_BE_IMAGE DEVARC_EEROM_WORD0=0x7fff', self.BOOT)


class BootResourcesTest(unittest.TestCase):
    """boot --print-resources sizes a Slurm job without any input a real run needs and without touching the work directory."""

    def sizes(self, check, **env):
        with tempfile.TemporaryDirectory() as d:
            e = dict(PATH="/usr/bin:/bin", WORK=str(pathlib.Path(d) / "w"), **env)
            r = subprocess.run(["bash", str(HERE / "boot"), "--print-resources", check], env=e, capture_output=True, text=True)
            self.assertFalse((pathlib.Path(d) / "w").exists(), "sizing made the work directory")
        return r.returncode, r.stdout

    def test_a_check_prints_its_guests_processors_and_ram_in_mib(self):
        self.assertEqual(self.sizes("origin350-prom-desktop"), (0, "4 2048\n"))
        self.assertEqual(self.sizes("origin2000-mp4-desktop"), (0, "4 256\n"))
        self.assertEqual(self.sizes("o2-desktop"), (0, "1 128\n"))

    def test_a_setup_check_prints_its_own_size(self):
        self.assertEqual(self.sizes("origin300-setup"), (0, "2 512\n"))

    def test_a_check_that_may_run_its_setup_check_first_needs_the_larger_of_the_two(self):
        # the one-processor Tezro desktop boots a Setup disk made on four processors
        self.assertEqual(self.sizes("tezro-prom-desktop"), (0, "4 4096\n"))

    def test_a_check_that_cannot_be_sized_exits_2(self):
        self.assertEqual(self.sizes("no-such-check")[0], 2)


class IrixDiskTest(unittest.TestCase):
    """irix-disk.sh attaches a published IRIX image behind a snapshot, and says so when there is none."""

    def sh(self, script, **env):
        e = dict(PATH="/usr/bin:/bin", **env)
        return subprocess.run(["bash", "-c", f". {HERE}/irix-disk.sh; {script}"], env=e, capture_output=True, text=True)

    def test_a_chd_is_attached_behind_a_snapshot_the_guest_can_write(self):
        with tempfile.TemporaryDirectory() as d:
            (pathlib.Path(d) / "o2-uber-1ee192e6.chd").write_bytes(b"")
            r = self.sh("irix_drive o2 i0 aic0.0 1", IRIX_DISKS=d)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn(f"file={d}/o2-uber-1ee192e6.chd,format=chd,snapshot=on", r.stdout)
        self.assertNotIn("readonly", r.stdout)
        self.assertIn("-device scsi-hd,bus=aic0.0,scsi-id=1,drive=i0", r.stdout)

    def test_a_missing_image_is_refused_with_its_name(self):
        with tempfile.TemporaryDirectory() as d:
            r = self.sh("irix_drive o2 i0 aic0.0 1", IRIX_DISKS=d)
        self.assertEqual((r.returncode, r.stdout), (2, ""))
        self.assertIn("o2-uber-1ee192e6", r.stderr)

    def test_an_unset_directory_is_refused(self):
        r = self.sh("irix_drive o2 i0 aic0.0 1")
        self.assertEqual((r.returncode, r.stdout), (2, ""))
        self.assertIn("IRIX_DISKS", r.stderr)

    def fake_dist(self, d, body):
        # a stand-in for the distribution site: the family's image under its release directory, which curl reads as a file:// URL
        pub = pathlib.Path(d) / "dist" / "6.5.30"
        pub.mkdir(parents=True)
        (pub / "ip35-uber-48e7ad79.chd").write_bytes(body)
        return f"file://{pathlib.Path(d) / 'dist'}"

    def test_a_published_image_is_fetched_checked_and_left_read_only(self):
        with tempfile.TemporaryDirectory() as d:
            url = self.fake_dist(d, b"disk")
            sha = hashlib.sha256(b"disk").hexdigest()
            r = self.sh(f'irix_image_published() {{ echo "6.5.30 {sha}"; }}; irix_fetch {d}/out ip35', IRIX_DIST_URL=url)
            out = pathlib.Path(d) / "out"
            self.assertEqual((r.returncode, r.stderr), (0, ""))
            self.assertEqual(sorted(p.name for p in out.iterdir()), ["ip35-uber-48e7ad79.chd"])
            self.assertEqual((out / "ip35-uber-48e7ad79.chd").stat().st_mode & 0o222, 0)

    def test_an_image_that_does_not_match_its_published_hash_is_not_kept(self):
        with tempfile.TemporaryDirectory() as d:
            url = self.fake_dist(d, b"truncated")
            r = self.sh(f'irix_image_published() {{ echo "6.5.30 {"0" * 64}"; }}; irix_fetch {d}/out ip35', IRIX_DIST_URL=url)
            self.assertEqual(r.returncode, 1)
            self.assertIn("expected " + "0" * 64, r.stderr)
            self.assertEqual(list((pathlib.Path(d) / "out").iterdir()), [])

    def test_an_image_already_there_with_the_right_hash_is_not_fetched_again(self):
        with tempfile.TemporaryDirectory() as d:
            out = pathlib.Path(d) / "out"
            out.mkdir()
            (out / "ip35-uber-48e7ad79.chd").write_bytes(b"disk")
            sha = hashlib.sha256(b"disk").hexdigest()
            r = self.sh(f'irix_image_published() {{ echo "6.5.30 {sha}"; }}; irix_fetch {out} ip35', IRIX_DIST_URL=f"file://{d}/nowhere")
            self.assertEqual((r.returncode, r.stderr), (0, ""))

    def test_every_machine_has_a_family_and_every_family_an_image(self):
        for m, fam in [("indy", "indy"), ("indigo2", "indigo2"), ("o2", "o2"), ("octane", "ip30"), ("octane2", "ip30"), ("origin200", "ip27"),
                       ("origin2000", "ip27"), ("onyx2", "ip27"), ("origin300", "ip35"), ("origin350", "ip35"), ("tezro", "ip35"),
                       ("onyx350", "ip35"), ("fuel", "ip35")]:
            r = self.sh(f'f=$(irix_family {m}) && irix_image_name "$f"')
            self.assertEqual(r.returncode, 0, (m, r.stderr))
            self.assertEqual(self.sh(f"irix_family {m}").stdout.strip(), fam)
        self.assertEqual(self.sh("irix_family visws").returncode, 2)


class O2SgiPromIrixCheckTest(unittest.TestCase):
    """SGI's own PROM to IRIX, the boot routine calls are recorded from."""

    def test_the_check_drives_the_menu_and_monitor_to_the_irix_login(self):
        c = bc.tomllib.loads((HERE / "checks" / "o2-sgi-prom-irix.toml").read_text())
        self.assertEqual([m["re"] for m in c["marker"]],
                         ["Running power-on diagnostics", "System Maintenance Menu", r"Command Monitor\.", r"IRIX Release 6\.5", "login:"])

    def test_the_image_is_sgis_code_with_only_the_console_and_autoload_set(self):
        boot = (HERE / "boot").read_text()
        self.assertIn('pack.py" "$PROM_UNPACK/ip32prom.image.prom.json" "$out/prom.bin" --env console=d --env AutoLoad=No ', boot)

    def test_extra_qemu_arguments_are_added_to_the_icount_not_put_in_its_place(self):
        # a recording run passes -plugin; the stock PROM's first environment rewrite needs shift=5 all the same
        boot = (HERE / "boot").read_text()
        self.assertIn('DEVARC_QEMU_ARGS="$irix_args -icount shift=5,sleep=off ${BOOT_QEMU_EXTRA:-}"', boot)


class O2IrixCheckTest(unittest.TestCase):
    def test_the_check_waits_for_the_irix_login_with_no_notice(self):
        c = bc.tomllib.loads((HERE / "checks" / "o2-prom-irix.toml").read_text())
        self.assertEqual([m["re"] for m in c["marker"]][-2:], [r"IRIX Release 6\.5", "login:"])
        self.assertEqual([a["re"] for a in c["absent"]], ['os_type is "'])

    def test_boot_boots_the_kernel_from_the_published_image(self):
        boot = (HERE / "boot").read_text()
        self.assertIn("irix_args=$(irix_drive o2 irix0 aic0.0 1) || exit 2", boot)
        self.assertIn("PROM_OS_TYPE=irix PROM_AUTOLOAD=No", boot)
        self.assertIn("send:ls dksc(0,1,8);expect:> #6;send:boot;expect:sash: ;send:boot -f dksc(0,1,0)/unix'", boot)

    def test_the_irix_check_runs_without_icount(self):
        boot = (HERE / "boot").read_text()
        self.assertIn('DEVARC_QEMU_ARGS="$irix_args ${BOOT_QEMU_EXTRA-}"', boot)

    def test_the_irix_variables_are_set_at_the_monitor_not_seeded(self):
        # sash is loaded from the volume header at dksc(0,1,8) and then loads /unix from partition 0; no image seeds a boot variable
        boot = (HERE / "boot").read_text()
        for want in ("setenv SystemPartition dksc(0,1,8)", "setenv OSLoader sash", "setenv OSLoadPartition dksc(0,1,0)", "setenv OSLoadFilename /unix"):
            self.assertIn(want, boot)
        sh = (HERE / "o2prom-image.sh").read_text()
        for name in ("SystemPartition", "OSLoader", "OSLoadPartition", "OSLoadFilename", "OSLoadOptions"):
            self.assertNotIn(f"--env '{name}=", sh)
            self.assertNotIn(f"--env {name}=", sh)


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


class PreinstalledDriverRemovalTest(unittest.TestCase):
    """Setup installs rad1 on every Octane disk, so the Octanes' audio-install checks take it off the run's copy first."""
    BOOT = (HERE / "boot").read_text()

    def removed_for(self, check):
        line = re.search(r"^  case \$check in [^\n]*\) driver_remove [^\n]*;; esac$", self.BOOT, re.M)
        self.assertIsNotNone(line)
        r = subprocess.run(["bash", "-c", f"driver_remove() {{ echo \"$@\"; }}\ncheck={check}\n{line.group(0)}"], capture_output=True, text=True)
        return r.stdout.strip()

    def test_only_the_octanes_audio_install_checks_remove_it(self):
        for check, want in (("octane-audio-install", "rad1 rad1.sys rad1.dll"), ("octane2-audio-install", "rad1 rad1.sys rad1.dll"),
                            ("octane-audio", ""), ("octane2-audio", ""), ("origin200-audio-install", "")):
            with self.subTest(check):
                self.assertEqual(self.removed_for(check), want)

    def test_both_files_are_renamed_away_and_the_edited_hives_written_back(self):
        script = 'out=/nowhere\nd_offset() { echo 512; }\nctr() { echo "$3"; }\n' + boot_funcs("driver_remove") + "driver_remove rad1 rad1.sys rad1.dll\n"
        with tempfile.TemporaryDirectory() as d:
            r = subprocess.run(["bash", "-c", script.replace("out=/nowhere", f"out={d}")], capture_output=True, text=True)
            sent = (pathlib.Path(d) / "bench.log").read_text()
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("installcheck --remove system.hive software.hive rad1 rad1.dll", sent)
        self.assertIn("mcopy -o -i disk/big.img@@512 $h.hive ::/WINNT/system32/config/$h", sent)
        self.assertIn("mren -i disk/big.img@@512 ::/WINNT/system32/drivers/rad1.sys rad1-sys.old", sent)
        self.assertIn("mren -i disk/big.img@@512 ::/WINNT/system32/rad1.dll rad1-dll.old", sent)

    def test_the_service_and_only_the_values_naming_the_dll_are_removed(self):
        class Hive:
            def __init__(self, tree):
                self.tree = tree

            def root(self):
                return self.tree

            def node_get_child(self, n, name):
                return n.get(name)

            def node_delete_child(self, n):
                for parent in self.tree.values():
                    if parent.get("Services", {}).get("rad1") is n:
                        del parent["Services"]["rad1"]

            def node_values(self, n):
                return list(n["values"])

            def value_key(self, v):
                return v[0]

            def value_value(self, v):
                return 1, v[1].encode("utf-16-le")

            def node_set_values(self, n, values):
                n["values"] = [(v["key"], v["value"].decode("utf-16-le")) for v in values]

        system = Hive({cs: {"Services": {"rad1": {"v": 1}, "other": {}}} for cs in ("ControlSet001", "ControlSet002")})
        d32 = {"values": [("wave", "rad1.dll"), ("aux1", "RAD1.DLL "), ("midi", "mmdrv.dll")]}
        ic.remove(system, Hive({"Microsoft": {"Windows NT": {"CurrentVersion": {"Drivers32": d32}}}}), "rad1", "rad1.dll")
        self.assertEqual(system.tree, {cs: {"Services": {"other": {}}} for cs in ("ControlSet001", "ControlSet002")})
        self.assertEqual(d32["values"], [("midi", "mmdrv.dll")])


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
    NAMES = ("origin200-audio-install", "origin2000-audio-install", "onyx2-audio-install")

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
        self.assertIn("octane-audio-install|origin200-audio-install|origin2000-audio-install|onyx2-audio-install) audio_install_disk rad1; files=$audio_files ;;", self.BOOT)
        self.assertRegex(self.BOOT, r"origin200-audio\|origin200-audio-install\) port=ip27")
        self.assertRegex(self.BOOT, r"origin2000-audio\|origin2000-audio-install\) port=ip27")
        self.assertIn("origin200-audio-install|origin2000-audio-install|onyx2-audio-install) install=1 audio_script=origin-audio-install", self.BOOT)
        branch = self.BOOT[self.BOOT.index("elif [ $port = ip27 ]; then"):]
        self.assertIn("install_check rad1 rad1.sys rad1.dll", branch[:branch.index('elif [ "$serial" = net ]')])


class SerialtestRunTest(unittest.TestCase):
    # origin200-net and origin200-serial typed into the Begin Logon box when a slower PROM start left NT 100 s behind the script's fixed times.
    def test_the_scripts_wait_for_begin_logon_and_keep_their_spacing(self):
        for script, check in (("net", "origin200-net"), ("net", "origin2000-net"), ("net", "origin2000-mp2-net"), ("net", "onyx2-net"), ("serial", "origin200-serial")):
            with self.subTest(check):
                steps, sends = st.gated(HERE / f"{script}.script", pathlib.Path("/o"), str(HERE / "checks" / f"{check}.toml"))
                first, second, *rest = steps.split("|")
                self.assertRegex(first, r"^5@\d+\+\d+\+\d+\+\d+\+[0-9a-f]{64}:sendkey ctrl-alt-delete$")
                self.assertEqual(second, "23.0:sendkey ret")
                due = "host /o/send0.due true" if script == "serial" else "host /o/ping-in.txt ping -c 10 -i 1 -W 3 198.51.100.2"
                self.assertEqual(sum(s.endswith(due) for s in rest), 1)
                self.assertEqual([n for _, n in sends], ["@OUT@/PATZ_PAD.BIN"] if script == "serial" else [])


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


class FuelReturnCheckTest(unittest.TestCase):
    """fuel-return is fuel-prom-desktop and the Origin 300's way back: one processor, the IOC3's PS/2 keyboard, IRIX from its own disk id."""
    LOG = b"""shim: sector 0 rewritten with the dual-order block and the stub; the mode word is still big-endian
shim: record and layer written to the flash tail
shim: mode word bit 15 cleared
entered from the boot block: record for IP35, layer 100 bytes
RAM 256 MiB from the PROM's memory configuration (its top answers)
board Fuel (IP34), CPU R14000, RAM 512 MiB
Sindows HAL (IP35): Bedrock 0x2c11006c, XBridge 0x2d002049 at widget 14, nasid 0, cpu A, Count 200000000 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381
1 System Processor [512 MB Memory] Uniprocessor Kernel
HAL: OSMODE irix: restarting in IRIX
HAL: return to IRIX: rewriting sector 0 from the stock copy
HAL: return to IRIX: sector 0 rewritten, big-endian, block kept; resetting the node
Option? 5
IRIX Release 6.5 IP35 Version 6.5.30
login:
shim: record and layer written to the flash tail
shim: mode word bit 15 cleared
entered from the boot block: record for IP35, layer 100 bytes
Sindows HAL (IP35): Bedrock 0x2c11006c, XBridge 0x2d002049 at widget 14, nasid 0, cpu A, Count 200000000 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381
1 System Processor [512 MB Memory] Uniprocessor Kernel
ioc3kbd: keyboard reset replies 00aafa02
ioc3kbd: mouse reset replies 00aafa03
ioc3kbd: ready
"""

    def setUp(self):
        self.check = bc.tomllib.loads((HERE / "checks" / "fuel-return.toml").read_text())
        self.base = bc.tomllib.loads((HERE / "checks" / "fuel-prom-desktop.toml").read_text())

    def problems(self, log):
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "log"
            p.write_bytes(log)
            return bc.verify(dict(name="t", marker=self.check["marker"]), p, {})

    def test_the_two_boots_around_irix_in_the_order_they_are_printed_pass(self):
        self.assertEqual(self.problems(self.LOG), [])

    def test_a_log_that_never_reaches_the_irix_login_or_never_comes_back_fails(self):
        self.assertTrue(self.problems(self.LOG.replace(b"login:\n", b"")))
        self.assertTrue(self.problems(self.LOG.replace(b"ioc3kbd: ready\n", b"")))
        self.assertTrue(self.problems(self.LOG.replace(b"HAL: OSMODE irix: restarting in IRIX\n", b"")))

    def test_the_screens_facts_and_mouse_are_fuel_prom_desktops_and_the_tool_log_is_origin300_returns(self):
        for k in ("screen", "begin_logon", "fact", "click", "differs"):
            self.assertEqual(self.check[k], self.base[k], k)
        o300 = bc.tomllib.loads((HERE / "checks" / "origin300-return.toml").read_text())
        self.assertEqual(self.check["blob"], o300["blob"])

    def test_it_is_a_uniprocessor_run_on_the_ps2_keyboard_with_no_usb_driver(self):
        res = "".join(m["re"] for m in self.check["marker"])
        self.assertIn("1 System Processor", res)
        self.assertNotIn("usbohci", res)
        self.assertNotIn("2 System Processors", res)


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
IRIX Release 6.5 IP35 Version 6.5.30 System=IRIX64 Node=origin300
login:
Option? 5
Sindows HAL (IP35): Bedrock 0x2c11006c, XBridge 0x2d002049 at widget 14, nasid 0, cpu A, Count 250016372 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).
2 System Processors [256 MB Memory] MultiProcessor Kernel
usbohci: bus address 10100000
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
        # the Setup disk keeps the Welcome box off, so the pointer crop is the same on the second boot as on the first
        base = bc.tomllib.loads((HERE / "checks" / "origin300-prom-desktop.toml").read_text())
        for k in ("screen", "begin_logon", "fact"):
            self.assertEqual(self.check[k], base[k], k)

    def test_the_prelude_goes_back_to_the_menu_a_third_time(self):
        boot = (HERE / "boot").read_text()
        self.assertIn("origin300-return) check=origin300-prom-desktop; return_check=1", boot)
        self.assertIn('key:ret;expect:Option?#3;send:5;sleep:3;${irix_root}send:boot -f dksc(0,$irix_id,0)/unix;expect:login:;reset;expect:Option?#4;send:5;sleep:3;send:boot -f $commit"', boot)

    def test_the_return_lands_in_irix_from_the_published_image_read_only(self):
        boot = (HERE / "boot").read_text()
        self.assertIn("irix_args=$(irix_drive ip35 irix0 scsi.0 $irix_id) || exit 2", boot)
        self.assertIn('shim_disk="$shim_disk $irix_args"', boot)

    def irix_id_for(self, toml):
        # the lines of boot that choose the IRIX image's SCSI id and attach it, run with the image named in a throwaway directory
        boot = (HERE / "boot").read_text()
        part = boot[boot.index('irix_args="" irix_id=1'):boot.index("# fuel-head-e-isp is fuel-prom-desktop")]
        with tempfile.TemporaryDirectory() as d:
            (pathlib.Path(d) / "ip35-uber-48e7ad79.chd").write_text("")
            script = f'toml={toml} return_check=1 print_res=\n. {HERE}/irix-disk.sh\n{part}\necho "$irix_id|$irix_args"'
            r = subprocess.run(["bash", "-c", script], env={**os.environ, "IRIX_DISKS": d}, capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        return r.stdout.strip().split("|")

    def test_the_fuel_points_the_kernels_root_at_its_irix_disk_and_the_origin_300_keeps_the_default(self):
        # the first run's kernel looked for its root on SCSI id 1, the NT disk, and reset: "Root device .../target/1/... not available"
        boot = (HERE / "boot").read_text()
        part = boot[boot.index('irix_args="" irix_id=1'):boot.index("# fuel-head-e-isp is fuel-prom-desktop")]
        for toml, root in (("fuel-return", "send:setenv root dks0d3s0;sleep:2;"), ("origin300-return", "")):
            with self.subTest(toml):
                with tempfile.TemporaryDirectory() as d:
                    (pathlib.Path(d) / "ip35-uber-48e7ad79.chd").write_text("")
                    script = f'toml={toml} return_check=1 print_res=\n. {HERE}/irix-disk.sh\n{part}\necho "$irix_root"'
                    r = subprocess.run(["bash", "-c", script], env={**os.environ, "IRIX_DISKS": d}, capture_output=True, text=True)
                self.assertEqual((r.returncode, r.stdout.strip()), (0, root), r.stderr)

    def test_the_fuels_irix_image_is_not_on_the_scsi_id_its_nt_disk_has(self):
        boot = (HERE / "boot").read_text()
        self.assertIn("scsi.0,scsi-id=1,drive=d0", boot.split("fuel-prom-desktop|fuel-vpro-desktop")[1].split("\n")[0])
        self.assertIn("fuel-return) check=fuel-prom-desktop; return_check=1", boot)
        fuel_id, fuel_args = self.irix_id_for("fuel-return")
        self.assertEqual(fuel_id, "3")
        self.assertIn("scsi.0,scsi-id=3,drive=irix0", fuel_args)
        self.assertEqual(self.irix_id_for("origin300-return")[0], "1")

    def test_a_log_that_never_reaches_the_irix_login_fails(self):
        self.assertTrue(self.problems(self.LOG.replace(b"login:\n", b"")))

    def test_the_first_boot_logs_on_so_the_run_value_runs_and_the_tool_replaces_no_stock_file(self):
        boot = (HERE / "boot").read_text()
        self.assertIn('prelude="$prelude;gate:$(gate begin-logon);key:ctrl-alt-delete;gate:$(gate logon-dialog);key:ret;', boot)
        self.assertNotIn("RUN_EXE", boot)
        self.assertNotIn("AUTOCHK=/o/os", boot)


class UsbInputDevicesTest(unittest.TestCase):
    """The USB checks plug a keyboard and mouse into the card the machine has; without them the logon keys reach no guest."""

    def usb_card_for(self, check):
        # the lines of boot that choose usb_card, run for one check with the Tezro's card function stubbed
        boot = (HERE / "boot").read_text()
        part = boot[boot.index('  usb_card=""\n'):boot.index("  case $check in tezro-prom-desktop|tezro-net")]
        script = f'check={check}\ntezro_usb_card() {{ echo "-device usb-kbd -device usb-mouse"; }}\n{part}\necho "$usb_card"'
        r = subprocess.run(["bash", "-c", script], capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        return r.stdout.strip()

    def test_every_usb_check_fits_a_keyboard_and_a_mouse(self):
        for check in ("onyx350-usb", "origin350-usb", "tezro-usb"):
            with self.subTest(check):
                card = self.usb_card_for(check)
                self.assertIn("-device usb-kbd", card)
                self.assertIn("-device usb-mouse", card)

    def test_the_onyx_350_fits_no_second_controller_to_carry_them(self):
        # QEMU's Onyx 350 already has the NEC card at head 0 device 2; a second one would take its place
        self.assertEqual(self.usb_card_for("onyx350-usb"), "-device usb-kbd -device usb-mouse")

    def test_a_check_with_no_usb_input_fits_none(self):
        self.assertEqual(self.usb_card_for("onyx350-prom-desktop"), "")


class Origin350ReturnCheckTest(unittest.TestCase):
    """origin350-return is origin350-prom-desktop and the Fuel's way back: the PIC board's stage, the IOC4's PS/2 keyboard, IRIX from its own disk id."""
    LOG = b"""shim: sector 0 rewritten with the dual-order block and the stub; the mode word is still big-endian
shim: record and layer written to the flash tail
shim: mode word bit 15 cleared
entered from the boot block: record for IP35, layer 100 bytes
board IP53 (Origin 350 or Onyx 350), CPU R16000, RAM 2048 MiB
PIC head 0: id 0x3d102049, PCI, bus speed code 0, little-endian
PIC head 1: id 0x3d112049, PCI, bus speed code 0, little-endian
PIC at widget 15, Bedrock at widget 0x0 (read from its widget control register), IOC4 console at 0xc3600380
PIC head 0 device 1: 10a9:100a class 0b4000
PIC head 0 device 3: 1077:1216 class 010000
PIC head 0 device 4: 14e4:1645 class 020000
scsi(0) target 2: Fake disk 4 MiB, 512-byte blocks
class 0 type 0 key 0 flags 0x0 cfg 76 id 'SGI-IP35_mp'
class 3 type 12 key 0 flags 0x0 cfg 0 id 'IOC4'
executing scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe
Sindows HAL (IP35): Bedrock 0x2c11006c, PIC 0x3d102049 at widget 15, nasid 0, cpu A, Count 200000000 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381
1 System Processor [2044 MB Memory] Uniprocessor Kernel
HAL: OSMODE irix: restarting in IRIX
HAL: return to IRIX: rewriting sector 0 from the stock copy
HAL: return to IRIX: sector 0 rewritten, big-endian, block kept; resetting the node
Option? 5
IRIX Release 6.5 IP35 Version 6.5.30
login:
shim: record and layer written to the flash tail
shim: mode word bit 15 cleared
entered from the boot block: record for IP35, layer 100 bytes
Sindows HAL (IP35): Bedrock 0x2c11006c, PIC 0x3d102049 at widget 15, nasid 0, cpu A, Count 200000000 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381
1 System Processor [2044 MB Memory] Uniprocessor Kernel
ioc4ser: IOC4 at bus address 1
ioc4ser: loopback at 9600 bytes ok 00000100
ioc4ser: loopback at 115200 bytes ok 00000100
ioc4ser: COM1 is the IOC4's UART 1
ioc4kbd: keyboard reset replies 00aafa02
ioc4kbd: mouse reset replies 00aafa03
ioc4kbd: ready
"""

    def setUp(self):
        self.check = bc.tomllib.loads((HERE / "checks" / "origin350-return.toml").read_text())
        self.base = bc.tomllib.loads((HERE / "checks" / "origin350-prom-desktop.toml").read_text())
        self.boot = (HERE / "boot").read_text()

    def problems(self, log):
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "log"
            p.write_bytes(log)
            return bc.verify(dict(name="t", marker=self.check["marker"]), p, {})

    def test_the_two_boots_around_irix_in_the_order_they_are_printed_pass(self):
        self.assertEqual(self.problems(self.LOG), [])

    def test_a_log_that_never_reaches_the_irix_login_or_never_comes_back_fails(self):
        self.assertTrue(self.problems(self.LOG.replace(b"login:\n", b"")))
        self.assertTrue(self.problems(self.LOG.replace(b"ioc4kbd: ready\n", b"")))
        self.assertTrue(self.problems(self.LOG.replace(b"HAL: OSMODE irix: restarting in IRIX\n", b"")))

    def test_the_screens_facts_and_mouse_are_origin350_prom_desktops_and_the_tool_log_is_origin300_returns(self):
        for k in ("screen", "begin_logon", "fact", "click", "differs"):
            self.assertEqual(self.check[k], self.base[k], k)
        o300 = bc.tomllib.loads((HERE / "checks" / "origin300-return.toml").read_text())
        self.assertEqual(self.check["blob"], o300["blob"])

    def test_it_is_a_uniprocessor_run_on_the_pic_with_the_ps2_keyboard_and_no_usb_driver(self):
        res = "".join(m["re"] for m in self.check["marker"])
        self.assertIn("1 System Processor", res)
        self.assertIn("PIC 0x3d102049 at widget 15", res)
        self.assertNotIn("XBridge", res)
        self.assertNotIn("usbohci", res)

    def test_boot_runs_it_as_origin350_prom_desktop_with_the_tool_and_the_return_steps(self):
        self.assertIn("origin350-return) check=origin350-prom-desktop; return_check=1; ostype_log=1", self.boot)
        pic = self.boot[self.boot.index("pic_prelude="):self.boot.index("DEVARC_SEQ=$seq")]
        self.assertIn("key:ret;expect:Option?#3;send:5;sleep:3;${irix_root}send:boot -f dksc(0,$irix_id,0)/unix;expect:login:;reset;expect:Option?#4;send:5;sleep:3;send:boot -f $boot commit", pic)
        self.assertIn("$irix_args", self.boot[self.boot.index("pic_prelude="):self.boot.index('"${netns[@]}" python3 "$repo/devarc/run-qemu.py" ip35prom')])

    def test_the_tool_and_its_batch_reach_the_disk_and_its_log_is_read_back(self):
        pic = self.boot[self.boot.index("use_setup_disk\n    [ -z \"$serial_check\""):self.boot.index('"$here/bootcheck" verify "$here/checks/$toml.toml" --log "$out/serial.log" $shotargs $failed\n  exit $audio_rc')]
        self.assertIn('ostype_batch "$out/BENCH.BAT" \'irix /y /stage\'', pic)
        self.assertIn("ostype_blobs", pic)

    def test_the_irix_image_takes_scsi_id_3_with_the_root_pointed_at_it_like_the_fuels(self):
        self.assertIn("scsi.0,scsi-id=1,drive=d0", self.boot[self.boot.index("nt_disk=\"-drive if=none,id=d0,file=$out/disk/big.img,format=raw$nt_snapshot -device scsi-hd,bus=scsi.0"):][:200])
        part = self.boot[self.boot.index('irix_args="" irix_id=1'):self.boot.index("# fuel-head-e-isp is fuel-prom-desktop")]
        with tempfile.TemporaryDirectory() as d:
            (pathlib.Path(d) / "ip35-uber-48e7ad79.chd").write_text("")
            script = f'toml=origin350-return return_check=1 print_res=\n. {HERE}/irix-disk.sh\n{part}\necho "$irix_id|$irix_root|$irix_args"'
            r = subprocess.run(["bash", "-c", script], env={**os.environ, "IRIX_DISKS": d}, capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        irix_id, root, args = r.stdout.strip().split("|")
        self.assertEqual((irix_id, root), ("3", "send:setenv root dks0d3s0;sleep:2;"))
        self.assertIn("scsi.0,scsi-id=3,drive=irix0", args)


class TezroReturnCheckTest(unittest.TestCase):
    """tezro-return is tezro-two-pic-desktop and origin350-return's way back: both PICs' heads go back before SGI's PROM runs, and the second PIC is found again after IRIX."""
    LOG = b"""shim: sector 0 rewritten with the dual-order block and the stub; the mode word is still big-endian
shim: record and layer written to the flash tail
shim: mode word bit 15 cleared
entered from the boot block: record for IP35, layer 100 bytes
board IP53 (Tezro), CPU R16000, RAM 4080 MiB
PIC head 0: id 0x3d102049, PCI, bus speed code 0, little-endian
PIC head 1: id 0x3d112049, PCI, bus speed code 0, little-endian
PIC head 2: id 0x3d102049, PCI-X, bus speed code 3, little-endian
PIC head 3: id 0x3d112049, PCI-X, bus speed code 3, little-endian
PIC at widget 15, Bedrock at widget 0x0 (read from its widget control register), IOC4 console at 0xc3600380
second PIC at widget 11: PCI buses 2 and 3
PIC head 0 device 1: 10a9:100a class 0b4000
PCI2050 at head 0 device 2, bus 16 device 2: 1412:1724
PIC head 0 device 3: 1077:1216 class 010000
PIC head 0 device 4: 14e4:1645 class 020000
scsi(0) target 2: Fake disk 4 MiB, 512-byte blocks
class 0 type 0 key 0 flags 0x0 cfg 100 id 'SGI-IP35_mp'
class 3 type 12 key 0 flags 0x0 cfg 0 id 'IOC4'
executing scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe
Sindows HAL (IP35): Bedrock 0x2c11006c, PIC 0x3d102049 at widget 15, nasid 0, cpu A, Count 200000000 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381
1 System Processor [256 MB Memory] Uniprocessor Kernel
HAL: OSMODE irix: restarting in IRIX
HAL: return to IRIX: rewriting sector 0 from the stock copy
HAL: return to IRIX: sector 0 rewritten, big-endian, block kept; resetting the node
Option? 5
IRIX Release 6.5 IP35 Version 6.5.30
login:
shim: record and layer written to the flash tail
shim: mode word bit 15 cleared
entered from the boot block: record for IP35, layer 100 bytes
PIC head 2: id 0x3d102049, PCI-X, bus speed code 3, little-endian
PIC head 3: id 0x3d112049, PCI-X, bus speed code 3, little-endian
second PIC at widget 11: PCI buses 2 and 3
Sindows HAL (IP35): Bedrock 0x2c11006c, PIC 0x3d102049 at widget 15, nasid 0, cpu A, Count 200000000 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381
1 System Processor [256 MB Memory] Uniprocessor Kernel
ioc4ser: IOC4 at bus address 1
ioc4ser: loopback at 9600 bytes ok 00000100
ioc4ser: loopback at 115200 bytes ok 00000100
ioc4ser: COM1 is the IOC4's UART 1
ioc4kbd: keyboard reset replies 00aafa02
ioc4kbd: mouse reset replies 00aafa03
ioc4kbd: ready
"""

    def setUp(self):
        self.check = bc.tomllib.loads((HERE / "checks" / "tezro-return.toml").read_text())
        self.base = bc.tomllib.loads((HERE / "checks" / "tezro-two-pic-desktop.toml").read_text())
        self.boot = (HERE / "boot").read_text()

    def problems(self, log):
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "log"
            p.write_bytes(log)
            return bc.verify(dict(name="t", marker=self.check["marker"]), p, {})

    def test_the_two_boots_around_irix_in_the_order_they_are_printed_pass(self):
        self.assertEqual(self.problems(self.LOG), [])

    def test_a_log_that_never_reaches_irix_or_never_finds_the_second_pic_again_fails(self):
        self.assertTrue(self.problems(self.LOG.replace(b"login:\n", b"")))
        self.assertTrue(self.problems(self.LOG.replace(b"ioc4kbd: ready\n", b"")))
        first, second = self.LOG.split(b"login:\n")
        for line in (b"PIC head 2: id 0x3d102049, PCI-X, bus speed code 3, little-endian\n", b"second PIC at widget 11: PCI buses 2 and 3\n"):
            self.assertTrue(self.problems(first + b"login:\n" + second.replace(line, b"")), line)

    def test_the_screens_and_facts_are_the_two_pic_desktops_and_the_tool_log_is_origin300_returns(self):
        for k in ("screen", "begin_logon", "fact"):
            self.assertEqual(self.check[k], self.base[k], k)
        o300 = bc.tomllib.loads((HERE / "checks" / "origin300-return.toml").read_text())
        self.assertEqual(self.check["blob"], o300["blob"])

    def test_the_second_pic_is_asserted_both_before_irix_and_after_it(self):
        res = [m["re"] for m in self.check["marker"]]
        for line in ("second PIC at widget 11: PCI buses 2 and 3", "PIC head 3: id 0x3d112049, PCI-X, bus speed code 3, little-endian"):
            self.assertEqual(len([r for r in res if bc.re.search(r, line)]), 2, line)

    def test_boot_runs_it_as_the_two_pic_desktop_on_the_origin350_return_steps(self):
        self.assertIn("tezro-return) check=tezro-two-pic-desktop; return_check=1; ostype_log=1", self.boot)
        self.assertIn("fuel-return|origin350-return|onyx350-return|tezro-return) irix_id=3;", self.boot)
        pic = self.boot[self.boot.index("pic_prelude="):self.boot.index("DEVARC_SEQ=$seq")]
        self.assertIn("key:ret;expect:Option?#3;send:5;sleep:3;${irix_root}send:boot -f dksc(0,$irix_id,0)/unix;expect:login:;reset;expect:Option?#4;send:5;sleep:3;send:boot -f $boot commit", pic)


class Onyx350ReturnCheckTest(unittest.TestCase):
    """onyx350-return is onyx350-prom-desktop and origin350-return's way back: the Onyx 350's board and Setup disk, IRIX from SCSI id 3, then NT again."""
    LOG = b"""shim: sector 0 rewritten with the dual-order block and the stub; the mode word is still big-endian
shim: record and layer written to the flash tail
shim: mode word bit 15 cleared
entered from the boot block: record for IP35, layer 116 bytes
board IP53 (Onyx 350), CPU R16000, RAM 4080 MiB
PIC head 0: id 0x3d102049, PCI, bus speed code 0, little-endian
PIC head 1: id 0x3d112049, PCI, bus speed code 0, little-endian
PIC at widget 15, Bedrock at widget 0xb (read from its widget control register), IOC4 console at 0xc3600380
PIC head 0 device 1: 10a9:100a class 0b4000
PIC head 0 device 3: 1077:1216 class 010000
PIC head 0 device 4: 14e4:1645 class 020000
PIC head 1 device 2: 1013:00b8 class 030000
scsi(0) target 2: Fake disk 4 MiB, 512-byte blocks
class 0 type 0 key 0 flags 0x0 cfg 124 id 'SGI-IP35_mp'
class 3 type 12 key 0 flags 0x0 cfg 0 id 'IOC4'
executing scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe
Sindows HAL (IP35): Bedrock 0x2c11006c, PIC 0x3d102049 at widget 15, nasid 0, cpu A, Count 200000000 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381
1 System Processor [256 MB Memory] Uniprocessor Kernel
HAL: OSMODE irix: restarting in IRIX
HAL: return to IRIX: rewriting sector 0 from the stock copy
HAL: return to IRIX: sector 0 rewritten, big-endian, block kept; resetting the node
Option? 5
IRIX Release 6.5 IP35 Version 6.5.30
login:
shim: record and layer written to the flash tail
shim: mode word bit 15 cleared
entered from the boot block: record for IP35, layer 116 bytes
Sindows HAL (IP35): Bedrock 0x2c11006c, PIC 0x3d102049 at widget 15, nasid 0, cpu A, Count 200000000 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381
1 System Processor [256 MB Memory] Uniprocessor Kernel
ioc4ser: IOC4 at bus address 1
ioc4ser: loopback at 9600 bytes ok 00000100
ioc4ser: loopback at 115200 bytes ok 00000100
ioc4ser: COM1 is the IOC4's UART 1
ioc4kbd: keyboard reset replies 00aafa02
ioc4kbd: mouse reset replies 00aafa03
ioc4kbd: ready
"""

    def setUp(self):
        self.check = bc.tomllib.loads((HERE / "checks" / "onyx350-return.toml").read_text())
        self.base = bc.tomllib.loads((HERE / "checks" / "onyx350-prom-desktop.toml").read_text())
        self.boot = (HERE / "boot").read_text()

    def problems(self, log):
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "log"
            p.write_bytes(log)
            return bc.verify(dict(name="t", marker=self.check["marker"]), p, {})

    def test_the_two_boots_around_irix_in_the_order_they_are_printed_pass(self):
        self.assertEqual(self.problems(self.LOG), [])

    def test_a_log_that_never_reaches_the_irix_login_or_never_comes_back_fails(self):
        self.assertTrue(self.problems(self.LOG.replace(b"login:\n", b"")))
        self.assertTrue(self.problems(self.LOG.replace(b"ioc4kbd: ready\n", b"")))
        self.assertTrue(self.problems(self.LOG.replace(b"HAL: OSMODE irix: restarting in IRIX\n", b"")))

    def test_the_screens_and_facts_are_onyx350_prom_desktops_and_the_tool_log_is_origin300_returns(self):
        for k in ("screen", "begin_logon", "fact"):
            self.assertEqual(self.check[k], self.base[k], k)
        o300 = bc.tomllib.loads((HERE / "checks" / "origin300-return.toml").read_text())
        self.assertEqual(self.check["blob"], o300["blob"])

    def test_the_boards_markers_are_the_onyx_350s_in_both_the_first_boot_and_the_check(self):
        res = [m["re"] for m in self.check["marker"]]
        for r in ("board IP53 \\(Onyx 350\\), CPU R16000, RAM 4080 MiB", "PIC head 1 device 2: 1013:00b8 class 030000", "class 0 type 0 key 0 flags 0x0 cfg 124 id 'SGI-IP35_mp'"):
            self.assertIn(r, res)

    def test_boot_runs_it_as_onyx350_prom_desktop_with_the_return_steps_and_irix_at_scsi_id_3(self):
        self.assertIn("onyx350-return) check=onyx350-prom-desktop; return_check=1; ostype_log=1", self.boot)
        part = self.boot[self.boot.index('irix_args="" irix_id=1'):self.boot.index("# fuel-head-e-isp is fuel-prom-desktop")]
        with tempfile.TemporaryDirectory() as d:
            (pathlib.Path(d) / "ip35-uber-48e7ad79.chd").write_text("")
            script = f'toml=onyx350-return return_check=1 print_res=\n. {HERE}/irix-disk.sh\n{part}\necho "$irix_id|$irix_root|$irix_args"'
            r = subprocess.run(["bash", "-c", script], env={**os.environ, "IRIX_DISKS": d}, capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        irix_id, root, args = r.stdout.strip().split("|")
        self.assertEqual((irix_id, root), ("3", "send:setenv root dks0d3s0;sleep:2;"))
        self.assertIn("scsi.0,scsi-id=3,drive=irix0", args)


class OriginVarCheckTest(unittest.TestCase):
    """origin300-var: a variable the first boot sets is read back from the flash log by the stage of the second."""
    LOG = b"""entered from the boot block: record for IP35, layer 100 bytes
board Origin 300 (IP35), CPU R14000, RAM 256 MiB
Sindows HAL (IP35): Bedrock 0x2c11006c, XBridge 0x2d002049 at widget 14, nasid 0, cpu A, Count 250016372 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).
entered from the boot block: record for IP35, layer 100 bytes
flash log: COUNTDOWN=7
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).
"""
    TOOL = b"var COUNTDOWN set 7, status 00000000\r\nvar COUNTDOWN reads back 7\r\nrestarting\r\nvar COUNTDOWN is 7\r\n"

    def setUp(self):
        self.check = bc.tomllib.loads((HERE / "checks" / "origin300-var.toml").read_text())

    def problems(self, log=LOG, tool=TOOL):
        keep = [m for m in self.check["marker"] if not m["re"].startswith(("shim:", "board ", "Sindows"))]
        with tempfile.TemporaryDirectory() as d:
            p, b = pathlib.Path(d) / "log", pathlib.Path(d) / "ostype.log"
            p.write_bytes(log)
            b.write_bytes(tool)
            return bc.verify(dict(name="t", marker=keep, blob=self.check["blob"]), p, {}, {"ostype": b})

    def test_a_second_boot_that_read_the_variable_back_passes(self):
        self.assertEqual(self.problems(), [])

    def test_a_second_boot_with_no_flash_log_line_fails(self):
        self.assertTrue(self.problems(log=self.LOG.replace(b"flash log: COUNTDOWN=7\n", b"")))
        self.assertTrue(self.problems(log=self.LOG.replace(b"COUNTDOWN=7", b"COUNTDOWN=8")))

    def test_a_tool_log_that_does_not_read_it_again_after_the_restart_fails(self):
        self.assertTrue(self.problems(tool=self.TOOL.replace(b"var COUNTDOWN is 7\r\n", b"")))
        self.assertTrue(self.problems(tool=self.TOOL.replace(b"is 7", b"is 6")))

    def test_every_gate_the_chain_branch_asks_for_is_in_the_check_file_and_none_is_a_desktop_one(self):
        lines = (HERE / "boot").read_text().splitlines()
        start = next(i for i, l in enumerate(lines) if "Ctrl+Alt+Delete and Enter log on, typed on the USB keyboard" in l)
        gates = lines[start + 1 : next(i for i in range(start, len(lines)) if lines[i] == "  netns=()")]
        var = next(i for i in range(start, len(lines)) if lines[i] == '  if [ -n "$var_check" ]; then')
        tail = lines[var : next(i for i in range(var, len(lines)) if lines[i] == "  fi") + 1]
        with tempfile.TemporaryDirectory() as d:
            # the script's own interpreter line is not on every host: run it with this one
            (pathlib.Path(d) / "bootcheck").write_text(f'#!/bin/sh\nexec {sys.executable} {HERE}/bootcheck "$@"\n')
            (pathlib.Path(d) / "bootcheck").chmod(0o755)
            (pathlib.Path(d) / "checks").symlink_to(HERE / "checks")
            pre = f'var_check=1 gate_toml=origin300-var toml=origin300-prom-desktop here={d} out=/o hal=/h.dll kbd="" isp_card=""\n'
            r = subprocess.run(["bash", "-c", pre + "\n".join(gates + tail) + '\necho "$shots"\necho "$keys"\necho "$seq|$shotargs"'],
                               capture_output=True, text=True)
        self.assertEqual((r.returncode, r.stderr), (0, ""))
        shots, keys, rest = r.stdout.splitlines()
        self.assertNotIn("desktop", shots + rest)
        self.assertEqual(keys.count("sendkey ctrl-alt-delete"), 2)

    def test_the_gates_are_the_checks_own_and_the_restart_needs_no_menu(self):
        boot = (HERE / "boot").read_text()
        self.assertIn("origin300-var) check=origin300-prom-desktop; var_check=1; ostype_log=1; gate_toml=origin300-var", boot)
        self.assertIn('gate() { "$here/bootcheck" gate "$here/checks/${gate_toml:-$toml}.toml" "$1"; }', boot)
        self.assertIn("'var COUNTDOWN 7 /y' 'var COUNTDOWN'", boot)
        self.assertEqual([s["shot"] for s in self.check["screen"]], ["logon-dialog"])
        self.assertIn("--shot logon-dialog=$out/logon-dialog.ppm", boot)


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

    def test_a_clocks_leap_cycle_byte_is_the_marker_its_date_takes_and_under_the_checksum(self):
        # written out from the rule's prose: the cell counts from 1970; 2 from March of cell 2 mod 4 to February of cell 0 mod 4
        for date, marker in (("2024-03-15", 2), ("2024-02-29", 1), ("2025-07-01", 2), ("2026-02-28", 2), ("2026-03-01", 1), ("2027-12-31", 1)):
            img = bytearray(self.table(1))
            img[0x3883] = marker
            img[0x4bc] = nv_checksum(img)
            self.assertEqual(bc.nvram_problems(bytes(img), "nt", date)[0], [], date)
            img[0x3883] = 3 - marker
            img[0x4bc] = nv_checksum(img)
            self.assertTrue(any("leap-cycle" in p for p in bc.nvram_problems(bytes(img), "nt", date)[0]), date)

    def test_a_named_row_must_hold_its_text_under_a_valid_checksum(self):
        img = bytearray(self.table(1))
        img[0x31d:0x31d + 7] = b"EST5EDT"
        img[0x4bc] = nv_checksum(img)
        self.assertEqual(bc.nvram_problems(bytes(img), "nt", rows={"TimeZone": "EST5EDT"})[0], [])
        self.assertTrue(any("TimeZone" in p for p in bc.nvram_problems(bytes(img), "nt", rows={"TimeZone": "PST8PDT"})[0]))
        self.assertTrue(any("TimeZone" in p for p in bc.nvram_problems(self.table(1), "nt", rows={"TimeZone": "EST5EDT"})[0]), "an empty row")

    def test_a_blank_leap_cycle_byte_fails_a_clock_that_was_set(self):
        self.assertTrue(any("leap-cycle" in p for p in bc.nvram_problems(self.table(1), "nt", "2024-03-15")[0]))
        self.assertEqual(self.problems(self.table(1), "nt"), [])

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


class IndyNvramTest(unittest.TestCase):
    def golden(self, loader):
        # the block ip22/hal and ip22/prom assert in their own tests: revision 8, a station address, OSLoader sash (checksum 0x23) or nt (0x42)
        t = bytearray(256)
        t[1] = 8
        t[250:] = bytes([8, 0, 0x69, 0x12, 0x34, 0x56])
        t[52:52 + len(loader)] = loader
        return bytes(t)

    def test_the_checksum_is_the_one_the_hal_and_the_prom_agree_on(self):
        self.assertEqual(bc.indy_checksum(self.golden(b"sash")), 0x23)
        self.assertEqual(bc.indy_checksum(self.golden(b"nt")), 0x42)

    def test_a_seed_is_a_valid_table_at_the_given_mode_after_64_bytes_of_clock(self):
        for mode, loader in (("irix", b"sash"), ("nt", b"nt")):
            seed = bc.indy_nvram_seed(mode)
            t = seed[64:]
            self.assertEqual((len(seed), seed[:64]), (64 + 256, bytes(64)))
            self.assertEqual((t[1], bytes(t[52:70]).rstrip(b"\0"), t[242], t[0]), (8, loader, 0, bc.indy_checksum(t)))

    def test_a_seed_carries_a_station_address_so_iris_leaves_the_checksum_alone(self):
        self.assertEqual(bc.indy_nvram_seed("nt")[64 + 250:], bytes([8, 0, 0x69, 0x12, 0x34, 0x56]))

    def test_the_indigo2s_eeprom_seed_is_the_same_table_without_the_clock(self):
        for mode in ("irix", "nt"):
            self.assertEqual(bc.indigo2_eeprom_seed(mode), bc.indy_nvram_seed(mode)[64:])
        t = bc.indigo2_eeprom_seed("nt")
        self.assertEqual((len(t), t[1], bytes(t[52:54]), t[0]), (256, 8, b"nt", bc.indy_checksum(t)))

    def test_a_seed_names_the_partitions_the_stock_prom_loads_irix_from(self):
        t = bc.indy_nvram_seed("irix")[64:]
        self.assertEqual(bytes(t[4:40]).rstrip(b"\0"), b"scsi(0)disk(1)rdisk(0)partition(8)")
        self.assertEqual(bytes(t[130:166]).rstrip(b"\0"), b"scsi(0)disk(1)rdisk(0)partition(0)")


class Ip22TableTest(unittest.TestCase):
    """What a power-cycled run's settings file may differ from its seed by: only the bytes NT's variables map to, and a valid checksum."""
    def after(self, seed, board, sets):
        t = bytearray(seed[64:] if board == "indy" else seed)
        for at, v in sets.items():
            t[at] = v
        t[0] = bc.indy_checksum(t)
        return bytes(bytes(64) + t if board == "indy" else t)

    def test_a_table_changed_only_at_the_named_byte_with_its_checksum_fixed_is_clean(self):
        for board, seed in (("indy", bc.indy_nvram_seed("nt")), ("indigo2", bc.indigo2_eeprom_seed("nt"))):
            final = self.after(seed, board, {178: ord("N")})
            problems, report = bc.ip22_table_problems(seed, final, board, {178: ord("N")})
            self.assertEqual(problems, [], board)
            self.assertIn("table byte 178: Y -> N", report)

    def test_a_byte_the_run_did_not_have_to_change_is_named(self):
        seed = bc.indy_nvram_seed("nt")
        final = self.after(seed, "indy", {178: ord("N"), 70: ord("x")})
        problems, _ = bc.ip22_table_problems(seed, final, "indy", {178: ord("N")})
        self.assertEqual(len(problems), 1)
        self.assertIn("byte 70", problems[0])

    def test_a_named_byte_that_did_not_change_and_a_stale_checksum_both_fail(self):
        seed = bc.indy_nvram_seed("nt")
        problems, _ = bc.ip22_table_problems(seed, seed, "indy", {178: ord("N")})
        self.assertTrue(any("byte 178" in p for p in problems))
        final = bytearray(self.after(seed, "indy", {178: ord("N")}))
        final[64] ^= 1
        problems, _ = bc.ip22_table_problems(seed, bytes(final), "indy", {178: ord("N")})
        self.assertTrue(any("checksum" in p for p in problems))


class SceneBenchRunTest(unittest.TestCase):
    NAMES = ("origin200-gdi-scene", "origin2000-rad4-gdi-scene", "origin2000-impact-gdi-scene", "octane-impact-gdi-scene", "origin2000-impact-gl-scene", "octane-impact-gl-scene",
             "fuel-vpro-gdi-scene", "fuel-vpro-gl-scene", "octane2-vpro-gl-scene", "onyx2-kona-gl-scene")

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
        self.assertIn("origin200-gdi-scene|origin2000-rad4-gdi-scene|*-impact-gdi-scene|*-impact-gl-scene|onyx2-kona-gl-scene|octane2-vpro-gdi-scene|octane2-vpro-gl-scene|fuel-vpro-gdi-scene|fuel-vpro-gl-scene|origin200-rad4-modes|origin2000-rad4-modes)\n        bench_run=1; export DISK_SNAPSHOT=off; nt_snapshot=\n", boot)  # the Octane's launch reads nt_snapshot, the Origin's DISK_SNAPSHOT
        self.assertIn("--blob benchrun=$out/benchrun.log", boot)
        self.assertIn("'echo started>>D:\\BENCHRUN.LOG'", boot)


class Rad4ModesCheckTest(unittest.TestCase):
    """The RAD4 mode checks' log and screen hashes follow from the RAD4's mode table and the pattern rad4modes.exe draws."""
    BOOT = (HERE / "boot").read_text()
    CHECKS = [bc.tomllib.loads((HERE / "checks" / f"{m}-rad4-modes.toml").read_text()) for m in ("origin200", "origin2000")]

    def modes(self):
        """(width, height, hz) of the offered modes in the order the program sets them: the boot mode last."""
        src = (HERE.parent.parent / "crates/rad4/src/lib.rs").read_text()
        table = [tuple(map(int, m)) for m in re.findall(r"^    m\((\d+), (\d+), (\d+),", src, re.M)]
        self.assertEqual(len(table), 13)
        offered = table[:9] + table[10:]
        self.assertEqual(table[9], (1024, 768, 60))
        return offered[1:] + offered[:1]

    def log(self):
        line = lambda m: "%dx%dx32@%d" % m
        steps = self.modes()
        return "".join(f"{l}\r\n" for l in [f"listed {line(m)}" for m in steps[-1:] + steps[:-1]]
                       + ["unlisted 1024x768x32@60 result=0 now=1024x768x32@70"]
                       + [f"set {line(m)} result=0 now={line(m)}" for m in steps] + ["done"])

    def test_the_log_is_the_offered_modes_set_and_mode_9_never(self):
        good = self.log()
        for check in self.CHECKS:
            (blob,) = [b for b in check["blob"] if b["name"] == "modes"]
            self.assertTrue(re.search(blob["re"], good))
            for bad in (good.replace("now=1024x768x32@70", "now=1024x768x32@60"), good.replace("now=640x480x32@72", "now=800x600x32@56"), good.replace("done\r\n", "")):
                self.assertFalse(re.search(blob["re"], bad))

    def test_each_screen_hash_is_the_patterns_and_each_size_the_modes(self):
        for check in self.CHECKS:
            screens = {s["shot"]: s for s in check["screen"]}
            sizes = ""
            for step, (w, h, _) in enumerate(self.modes(), 1):
                mark = bytes((step * 20, 0, 255)) * 64
                self.assertEqual(screens[f"marker-{step}"]["sha256"], hashlib.sha256(mark * 64).hexdigest())
                plain = b"".join(b"\xff\xff\xff" if x % 64 < 16 else b"\x40\x40\x40" for x in range(w))
                rows = [b"\x00\xff\x00" * w if y >= 32 and (y - 32) % 64 < 8 else plain for y in range(h - 40)]
                rows[:64] = [mark + r[len(mark):] for r in rows[:64]]
                self.assertEqual(screens[f"mode-{step}"]["crop"], [0, 0, w, h - 40])
                self.assertEqual(screens[f"mode-{step}"]["sha256"], hashlib.sha256(b"".join(rows)).hexdigest(), step)
                sizes += f"{step} {w}x{h}\n"
            (blob,) = [b for b in check["blob"] if b["name"] == "sizes"]
            self.assertTrue(re.search(blob["re"], sizes))

    def test_boot_holds_each_mode_for_the_host_and_reads_the_log_off_the_disk(self):
        for piece in ("origin200-rad4-modes|origin2000-rad4-modes) bench=rad4modes.exe ;;", "gate $(gate marker-$i) 600|wait 3|shot $out/mode-$i.ppm|key ctrl",
                      "::/RAD4MODE.TXT", "--blob modes=$out/rad4mode.txt --blob sizes=$out/sizes.txt"):
            self.assertIn(piece, self.BOOT)


class OctaneImpactVariantChecksTest(unittest.TestCase):
    """The SSI and MXI desktop checks are octane-impact-desktop on the board QEMU's sgi-mgras reports for that product."""
    BOOT = (HERE / "boot").read_text()
    # what the stage prints for the board-version words QEMU answers (SSI 0x46/0x0f, MXI 0x66/0x00), after the lane rule
    LINES = {"ssi": "product 2, 2 geometry engines, 2 raster engines, TRAMs 0+0", "mxi": "product 3, 2 geometry engines, 2 raster engines, TRAMs 4+4"}

    def load(self, name):
        return bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())

    def test_each_check_pins_its_boards_line_and_nothing_else_differs_from_the_si_check(self):
        si = self.load("octane-impact-desktop")
        board = lambda c: [m["re"] for m in c["marker"] if m["re"].startswith("IMPACT at widget")]
        rest = lambda c: [m["re"] for m in c["marker"] if not m["re"].startswith("IMPACT at widget")]
        for product, tail in self.LINES.items():
            name = f"octane-impact-{product}-desktop"
            with self.subTest(name):
                c = self.load(name)
                self.assertEqual(c["run"], f"tools/bootcheck/boot {name}")
                self.assertEqual(rest(c), rest(si))
                for table in ("screen", "begin_logon", "fact"):
                    self.assertEqual(c[table], si[table], table)
                (pin,) = board(c)
                line = "IMPACT at widget 11: identity 0x00000000, HQ revision 2, lane rule Through, "
                self.assertTrue(re.search(pin, line + tail))
                for other, other_tail in self.LINES.items():
                    self.assertEqual(bool(re.search(pin, line + other_tail)), other == product)
                # the SI's line is not either variant's
                self.assertFalse(re.search(pin, line + "product 2, 1 geometry engines, 1 raster engines, TRAMs 4+0"))

    def test_boot_fits_the_matching_product_on_the_octanes_graphics_port(self):
        for product in self.LINES:
            name = f"octane-impact-{product}-desktop"
            with self.subTest(name):
                (case,) = re.findall(rf"^{name}\) (.*\n.*)$", self.BOOT, re.M)
                self.assertIn(f'qemu_extra="-device sgi-mgras,slot=widget-11,product={product}"', case)
                self.assertIn("machine=octane", case)
                self.assertTrue(any(name in l and l.rstrip().endswith(") want=octane-setup ;;") for l in self.BOOT.splitlines()))


class FuelVproSceneChecksTest(unittest.TestCase):
    """The Fuel's V12 drawing and OpenGL checks are the Octane2's and the Octane's, on the Fuel's board and disk."""
    BOOT = (HERE / "boot").read_text()

    def load(self, name):
        return bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())

    def test_the_drawing_check_has_the_octane2s_scene_screens_and_bound_and_the_fuels_desktop_markers(self):
        fuel, octane2, desktop = self.load("fuel-vpro-gdi-scene"), self.load("octane2-vpro-gdi-scene"), self.load("fuel-vpro-desktop")
        for table in ("screen", "begin_logon", "counter"):
            self.assertEqual(fuel[table], octane2[table], table)
        self.assertEqual([m["re"] for m in fuel["marker"]], [m["re"] for m in desktop["marker"]])
        self.assertEqual(fuel["run"], "tools/bootcheck/boot fuel-vpro-gdi-scene")

    def test_the_opengl_check_asks_for_the_icds_own_renderer_string_and_the_impact_checks_frame(self):
        fuel, impact = self.load("fuel-vpro-gl-scene"), self.load("octane-impact-gl-scene")
        icd = (HERE.parent.parent / "drivers/odsy-gl/src/lib.rs").read_text()
        renderer = re.search(r'renderer: "([^"]+)"', icd).group(1)
        self.assertEqual(renderer, "VPRO/B/128")
        self.assertIn("gl renderer=" + renderer.replace("(", r"\(").replace(")", r"\)"), [m["re"] for m in fuel["marker"]])
        # everything after the board lines is the ICD's own output: the same lines, screens and blob as the IMPACT check but for the renderer
        gl = lambda c: [m["re"] for m in c["marker"] if m["re"].startswith("gl ") and not m["re"].startswith("gl renderer")]
        self.assertEqual(gl(fuel), gl(impact))
        self.assertEqual(fuel["screen"][-2:], impact["screen"][-2:])
        self.assertEqual(fuel["blob"], impact["blob"])
        self.assertNotIn("counter", fuel)

    def test_boot_runs_both_on_the_v12_fuel_with_the_bench_display_pair_and_ends_on_the_programs_last_line(self):
        names = "fuel-vpro-desktop|fuel-vpro-gdi-scene|fuel-vpro-gl-scene|fuel-vpro-stop|fuel-vpro-stop-cut"
        for case in (") port=ip35 machine=fuel,nodes=1", ") nfeatures=\",fuel,vpro\"", ") nt_disk=", ") want=fuel-vpro-setup"):
            self.assertRegex(self.BOOT, re.escape(names) + re.escape(case), case)
        self.assertIn("octane2-vpro-gdi-scene|fuel-vpro-gdi-scene) bench=gdiscene.exe; bench_display=odsy ;;", self.BOOT)
        self.assertIn('fuel-vpro-gl-scene) bench=glscene.exe; bench_display=odsy; cp "$BUILD/drivers/odsygl-bench.dll" "$out/odsygl.dll"; files=/o/odsygl.dll ;;', self.BOOT)
        self.assertIn('DEVARC_UNTIL_LOG="gdi geometry"', self.BOOT)
        self.assertIn('export DEVARC_UNTIL_LOG="gl geometry" DEVARC_QUIT=1', self.BOOT)
        self.assertIn("DEVARC_STOP_AFTER=${scene_stop:-2}", self.BOOT)

    def test_the_tezro_has_the_fuels_desktop_drawing_and_stop_checks_on_its_own_v12_setup_disk(self):
        for name in ("desktop", "gdi-scene", "stop"):
            tezro, fuel = self.load(f"tezro-vpro-{name}"), self.load(f"fuel-vpro-{name}")
            self.assertEqual(tezro["screen"], fuel["screen"], name)
            self.assertEqual(tezro.get("counter"), fuel.get("counter"), name)
        self.assertIn("qemu_extra=\"-device sgi-odyssey,slot=widget-12,product=v12\" ;;", self.BOOT.split("tezro-vpro-stop) port=ip35 machine=tezro,nodes=1 smp=4")[1][:200])
        self.assertIn('tezro-vpro-*) nfeatures=",pic,vpro"', self.BOOT)
        self.assertIn('tezro-vpro-stop|octane2-vpro-stop|fuel-vpro-stop) bench="stopdesk.exe ack" ;;', self.BOOT)

    def test_the_onyx350s_pipe_stop_check_is_its_desktop_check_with_the_onyx2s_stop_screens(self):
        mine, desk, onyx2 = self.load("onyx350-kona-stop"), self.load("onyx350-kona-desktop"), self.load("onyx2-kona-stop")
        self.assertEqual([m["re"] for m in mine["marker"]], [m["re"] for m in desk["marker"]] + ["STOP: c000021a"])
        self.assertEqual(mine["screen"], onyx2["screen"])
        self.assertIn('onyx2-kona-stop|onyx350-kona-stop|origin200-stop|origin2000-rad4-stop) bench="stopdesk.exe ack" ;;', self.BOOT)
        self.assertIn("|| [ $check = onyx350-kona-stop ]; then", self.BOOT)

    def test_the_fuels_stop_checks_get_their_program_and_the_cut_checks_display_dll_as_the_octane2s_do(self):
        self.assertIn('octane2-vpro-stop|fuel-vpro-stop) bench="stopdesk.exe ack" ;;', self.BOOT)
        self.assertIn('octane2-vpro-stop-cut|fuel-vpro-stop-cut) bench="stopdesk.exe ack cut" ;;', self.BOOT)
        self.assertIn("if [ $check = octane2-vpro-stop-cut ] || [ $check = fuel-vpro-stop-cut ]; then", self.BOOT)

    def test_the_impact_cut_checks_get_the_cut_program_and_the_cut_display_dll(self):
        self.assertIn('origin2000-impact-stop-cut|octane-impact-stop-cut) bench="stopdesk.exe ack cut" ;;', self.BOOT)
        self.assertIn("if [ $check = octane-impact-stop-cut ] || [ $check = origin2000-impact-stop-cut ]; then", self.BOOT)
        self.assertIn('cp "$BUILD/drivers/mgras-cut.dll" "$out/bench-display/mgras.dll"', self.BOOT)
        self.assertIn("octane-impact-gl-scene|octane-impact-stop|octane-impact-stop-cut) want=octane-setup", self.BOOT)
        self.assertIn("origin2000-impact-gl-scene|origin2000-impact-stop|origin2000-impact-stop-cut) want=origin2000-impact-setup", self.BOOT)

    def test_the_last_lines_the_run_waits_for_are_the_ones_the_programs_print_last(self):
        root = HERE.parent.parent / "drivers"
        for src, prefix in (("gdiscene/src/app.rs", "gdi"), ("glscene/src/lib.rs", "gl")):
            says = re.findall(r'o\.s\("(%s [a-z]+)' % prefix, (root / src).read_text())
            self.assertEqual(says[-1], prefix + " geometry", src)


class Octane2VproGlSceneTest(unittest.TestCase):
    """The Octane2's V12 OpenGL check is the Fuel's on the Octane2's board and disk: the same ICD, scene and frame."""
    BOOT = (HERE / "boot").read_text()

    def load(self, name):
        return bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())

    def test_the_board_lines_are_the_octane2s_and_everything_the_icd_prints_is_the_fuels(self):
        gl, gdi, fuel = self.load("octane2-vpro-gl-scene"), self.load("octane2-vpro-gdi-scene"), self.load("fuel-vpro-gl-scene")
        res = lambda c, pre: [m["re"] for m in c["marker"] if m["re"].startswith(pre)]
        self.assertEqual([m["re"] for m in gl["marker"] if not m["re"].startswith("gl ")], [m["re"] for m in gdi["marker"]])
        self.assertEqual(res(gl, "gl "), res(fuel, "gl "))
        for table in ("begin_logon", "blob"):
            self.assertEqual(gl[table], fuel[table], table)
        self.assertEqual(gl["screen"], fuel["screen"])
        self.assertNotIn("counter", gl)
        self.assertEqual(gl["run"], "tools/bootcheck/boot octane2-vpro-gl-scene")

    def test_boot_runs_it_on_the_octane2s_v12_from_the_setup_disk_with_the_bench_icd_and_ends_on_the_programs_last_line(self):
        self.assertIn("octane2-vpro-desktop|octane2-vpro-gdi-scene|octane2-vpro-gl-scene|octane2-vpro-stop|octane2-vpro-stop-cut) want=octane2-setup ;;", self.BOOT)
        self.assertIn(") port=ip30 machine=octane2 mem=256M secs=${SECS:-1800} display=1 desktop=1 vpro=1", self.BOOT)
        self.assertRegex(self.BOOT, r"octane2-vpro-desktop\|octane2-vpro-gdi-scene\|octane2-vpro-gl-scene\|octane2-vpro-stop\|octane2-vpro-stop-cut\) port=ip30")
        self.assertRegex(self.BOOT, r'octane2-vpro-gl-scene\|fuel-vpro-gl-scene\) bench=glscene.exe; bench_display=odsy; cp "\$BUILD/drivers/odsygl-bench.dll" "\$out/odsygl.dll"; files=/o/odsygl.dll ;;')
        self.assertIn("octane2-vpro-gdi-scene|octane2-vpro-gl-scene|octane-impact-gdi-scene|octane-impact-gl-scene)", self.BOOT)
        self.assertIn('[ $check != octane2-vpro-gl-scene ] || { STOP_AFTER=120; export DEVARC_UNTIL_LOG="gl geometry" DEVARC_QUIT=1; }', self.BOOT)

    def test_the_v12_miniport_passes_on_a_request_as_long_as_the_program_sends_it_whole(self):
        # glscene.exe sends all its lines in one request; a 128-byte line in odsy.sys cut the serial log mid-line (observed on the Octane2)
        root = HERE.parent.parent
        miniport = (root / "drivers/odsy/src/lib.rs").read_text()
        arm = miniport[miniport.index("IOCTL_SAY => "):]
        self.assertIn("port_core::nt::say(r)", arm[:arm.index("IOCTL_REGS")])
        said = int(re.search(r"SAY_LINE: usize = (\d+)", (root / "crates/port-core/src/req.rs").read_text()).group(1))
        sent = int(re.search(r"buf: \[u8; (\d+)\]", (root / "drivers/glscene/src/lib.rs").read_text()).group(1))
        self.assertLess(sent, said)


class O2PromRouteTest(unittest.TestCase):
    """The O2 scene, OpenGL, STOP and Setup checks start from the rebuilt PROM, not the stand-alone stage."""
    BOOT = (HERE / "boot").read_text()
    DESKTOP = ("o2-gdi-scene-8", "o2-gdi-scene-16", "o2-gdi-scene-32", "o2-gl-scene", "o2-gl-tri", "o2-stop")
    SETUP = ("o2-16-setup", "o2-32-setup", "o2-server-setup")
    STAGE_MARKERS = {"devarc: bring-up and diagnostics firmware", r"board O2 \(IP32\)", "RAM 1024 MiB", "no NT system on disk: running Setup from the CD"}

    def markers(self, name):
        return {m["re"] for m in bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())["marker"]}

    def test_only_the_blank_disk_check_still_builds_the_stage(self):
        # arcinst writes the disk, which the PROM route's layer cannot do yet (ARC status 21), so that one check runs the stage; the others build the PROM image
        i = self.BOOT.index('if [ -n "$blank" ]; then\n    # arcinst writes the disk')
        block = self.BOOT[i:self.BOOT.index("if [[ $check = *-iso-setup ]]", i)]
        self.assertIn("build.sh o2 /o/devarc", block)
        self.assertIn("flash=$out/devarc/flash-o2.bin", block)
        self.assertIn("o2prom_image", block.split("else", 1)[1])
        self.assertEqual(self.BOOT.count("build.sh o2 /o/devarc"), 1)

    def test_every_setup_check_runs_checkinstall_on_its_answer_sets_assertions(self):
        tail = self.BOOT[self.BOOT.index("  # the installed system runs the OEM display entry, not the CD's framebuf.dll\n  ctr sh /src/tools/ntsetup/checkdisplay /o/media/disk.raw crime"):]
        funcs = boot_funcs("iso_family", "setup_src")
        for name, src in (("o2-setup", "ip32/setup"), ("o2-16-setup", "ip32/setup-16"), ("o2-32-setup", "ip32/setup-32"),
                          ("o2-server-setup", "ip32/setup-server"), ("o2-iso-setup", "ip32/family")):
            r = subprocess.run(["bash", "-c", f'{funcs}ctr() {{ echo "$@"; }}\nrepo={HERE.parent.parent} here={HERE} check={name} blank=\n{tail[:tail.index("  exit ;;")]}'],
                               capture_output=True, text=True)
            self.assertIn(f"checkinstall /o/media/disk.raw /src/{src}/installed.toml /o/media/oem/manifest.toml", r.stdout, name + r.stderr)

    def test_the_checks_expect_the_proms_start_up_and_none_of_the_stages(self):
        for name in self.DESKTOP + self.SETUP:
            with self.subTest(name):
                res = self.markers(name)
                self.assertLessEqual({"Starting up the system", "arcfw: NT ARC layer in the PROM, CPU MIPS-R5000"}, res)
                self.assertFalse(res & self.STAGE_MARKERS)

    def test_the_desktop_checks_wait_for_the_layer_to_run_the_os_loader(self):
        for name in self.DESKTOP:
            with self.subTest(name):
                self.assertIn(r"arcfw: executing scsi\(0\)disk\(1\)rdisk\(0\)partition\(1\)\\os\\winnt40\\osloader\.exe", self.markers(name))

    def test_o2_gdi_scene_8_is_the_prom_route_scene_check_and_has_no_twin(self):
        self.assertFalse((HERE / "checks" / "o2-prom-gdi-scene.toml").exists())

    def test_the_boot_variables_come_through_the_proms_flash_writer(self):
        # no variable is seeded in the image: a write dropped while the part is busy prints these, and a restart then derives the variables again
        for name in ("o2-setup", "o2-iso-setup", "o2-desktop", "o2-prom-desktop"):
            c = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
            self.assertEqual({a["re"] for a in c["absent"]}, {"NO VALID FLASH SEGMENT", "Error updating environment variables in FLASH"}, name)
            if name.endswith("-setup"):
                res = [m["re"] for m in c["marker"]]
                self.assertEqual(res.count("boot variables read from the PROM.s environment"), 2, name)
                for i, r in enumerate(res):
                    if r.endswith(r"osloader\.exe"):
                        self.assertEqual(res[i - 1], "boot variables read from the PROM.s environment", name)

    def test_boot_starts_each_of_them_from_the_prom_image(self):
        self.assertIn("case $check in o2-*) stage=prom ;; esac", self.BOOT)
        self.assertNotIn("prom_scene", self.BOOT)

    # the 16 and 32 bit Setup trees carry the Welcome INF (the box is off); only o2-setup's disk, which the pointer test clicks in, keeps it
    WELCOME = ("o2-gdi-scene-8", "o2-stop")

    def test_the_desktop_checks_on_the_o2_setup_disk_close_the_welcome_box_once_its_heading_shows(self):
        self.assertIn('o2-gdi-scene-8|o2-stop) keys="$keys|153.5@$(gate welcome):sendkey esc|153.6@$(gate desktop):sendkey esc" ;;', self.BOOT)
        for name in self.WELCOME:
            with self.subTest(name):
                (proof,) = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())["proof"]
                # the facts batch and the bench window take the focus from the box, so a crop with its title bar never matches and the gate waits out the run
                self.assertEqual((proof["name"], proof["crop"]), ("welcome", [412, 390, 316, 34]))
                r = subprocess.run([sys.executable, "-I", str(HERE / "bootcheck"), "gate", str(HERE / "checks" / f"{name}.toml"), "welcome"], capture_output=True, text=True)
                self.assertEqual(r.stdout.strip(), "412+390+316+34+" + proof["sha256"], r.stderr)

    def test_the_desktop_checks_on_a_welcome_free_disk_wait_for_no_box(self):
        for name in sorted(set(self.DESKTOP) - set(self.WELCOME)):
            with self.subTest(name):
                self.assertNotIn("proof", bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text()))

    def test_the_scene_program_holds_its_pointer_moves_until_the_host_has_saved_the_scene_and_pressed_ctrl(self):
        # without `ack` the SetCursorPos steps run on guest sleeps that -icount sleep=off skips, so the scene was saved with the pointer inside the crop
        self.assertIn('o2-gdi-scene-8|o2-gdi-scene-16|o2-gdi-scene-32) bench="gdiscene.exe ack"; bench_display=crime ;;', self.BOOT)
        shot = re.search(r'shots="\$shots,(\d+(?:\.\d+)?)@\$\(gate scene-done\):\$out/scene\.ppm"', self.BOOT)
        key = re.search(r'o2-gdi-scene-\*\) keys="\$keys\|(\d+(?:\.\d+)?)@\$\(gate scene-done\):sendkey ctrl" ;;', self.BOOT)
        self.assertTrue(shot and key, "the scene shot and the Ctrl that releases the program")
        self.assertGreater(float(key.group(1)), float(shot.group(1)))

    def test_the_scene_hashes_are_the_pointer_free_ones_of_the_2026_11_27_screens(self):
        # the program parks the pointer under the taskbar before it draws, so the saved scene (with `ack`) has none in its crop
        for n in (8, 16, 32):
            with self.subTest(n):
                (scene,) = [s for s in bc.tomllib.loads((HERE / "checks" / f"o2-gdi-scene-{n}.toml").read_text())["screen"] if s["shot"] == "scene"]
                ref = HERE.parent.parent / f"docs/notebooks/graphics/o2-gdi-scene-{n}-20261127.png"
                self.assertEqual(scene["sha256"], bc.crop_hash(ref, scene["crop"]))

    def test_the_setup_checks_run_the_proms_start_system_and_their_disks_are_keyed_on_it(self):
        fn = "".join(re.search(rf"^{n}\(\) \{{\n.*?^\}}\n", self.BOOT, re.S | re.M).group(0) for n in ("setup_profile",))
        for name in ("o2-setup", "o2-iso-setup") + self.SETUP:
            with self.subTest(name):
                out = subprocess.run(["bash", "-c", fn + f'eval "$(setup_profile {name})"; echo $stage'], capture_output=True, text=True, check=True).stdout
                self.assertEqual(out.strip(), "o2prom")
        self.assertIn("case ${1/-iso-setup/-setup} in o2-setup|o2-16-setup|o2-32-setup|o2-server-setup) trees=(--tree ip32/prom --tree ip32/toolchain)", self.BOOT)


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

    def test_the_store_check_sets_a_row_restarts_then_power_cycles_and_reads_the_row_back_from_the_file(self):
        boot = (HERE / "boot").read_text()
        self.assertIn("origin300-store) check=origin300-desktop; os_type_check=1; ostype_log=1; store_check=1", boot)
        self.assertIn("'var TimeZone EST5EDT /y' 'var TimeZone'", boot)
        self.assertIn('echo "== power cycle ==" >>"$out/serial.log"', boot)
        self.assertIn('--os-type nt --row TimeZone=EST5EDT', boot)
        check = bc.tomllib.loads((HERE / "checks" / "origin300-store.toml").read_text())
        res = [m["re"] for m in check["marker"]]
        self.assertLess(res.index("== power cycle =="), next(i for i, r in enumerate(res) if "read from the PROM" in r))

    def test_the_boot_variable_returns_start_irix_with_nothing_set_after_nt(self):
        boot = (HERE / "boot").read_text()
        again = [line for line in boot.splitlines() if "$irix_disk_args" in line or 'DEVARC_PRELUDE="expect:Option?;send:1"' in line]
        self.assertEqual(sum("send:1" in line for line in again), 2, "one IRIX start for each family")
        self.assertFalse([line for line in again if "setenv" in line])
        # exported, AutoLoad=No would reach the o2-setup run that makes the disk, which then waits at the PROM's menu
        self.assertNotIn("export ", [line for line in boot.splitlines() if line.startswith("o2-return)")][0])
        for name in ("origin200-return", "origin2000-return", "onyx2-return", "o2-return"):
            check = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
            res = [m["re"] for m in check["marker"]]
            self.assertLess(res.index("== IRIX =="), res.index("login:"))

    def test_the_origin_returns_boot_their_own_machine_and_irix_keeps_the_onyx2_pipe(self):
        boot = (HERE / "boot").read_text()
        part = boot[boot.index('irix_vars="" irix_disk_args=""'):boot.index("# The Indy's and Indigo2's switch checks")]
        for name, desktop, pipe in (("origin200", "origin200-prom-desktop", ""), ("origin2000", "origin2000-prom-desktop", ""), ("onyx2", "onyx2-prom-desktop", " -device sgi-kona,slot=io3,product=ir3")):
            script = f'irix_drive() {{ echo "$*"; }}\ncheck={name}-return print_res=\n{part}\necho "$check|$irix_vars|$irix_disk_args"'
            r = subprocess.run(["bash", "-c", script], capture_output=True, text=True)
            self.assertEqual(r.stdout.strip(), f"{desktop}|ip27|ip27 irix0 scsi.0 1{pipe}", r.stderr)

    def test_the_clock_check_sets_the_date_from_the_one_date_it_checks_the_marker_for(self):
        boot = (HERE / "boot").read_text()
        self.assertIn("origin200-clock) check=origin200-desktop; clock_check=1; clock_set=2024-03-15", boot)
        self.assertIn('"date ${clock_set#*-}-${clock_set%%-*}"', boot)
        self.assertIn('"$here/bootcheck" nvram "$out/stores/nvram0.raw" --os-type nt --clock-date "$clock_set"', boot)
        # a batch file with no program beside it still has to reach D: (the first run found no BENCH.BAT there and no CLOCK.LOG)
        self.assertIn('[ -z "$files$batch" ] || bench_put ${batch:+/o/BENCH.BAT} $files', boot)
        check = bc.tomllib.loads((HERE / "checks" / "origin200-clock.toml").read_text())
        self.assertEqual([b["re"] for b in check["blob"]], ["03/15/2024"])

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
        self.assertIn('[ -n "$dump_check$stop_check" ] ||', line[0])
        self.assertIn("*-stop|*-stop-cut) ;;", line[0])
        self.assertIn('DEVARC_STOP_DUMP="$out/stop-ram.raw"', line[0])

    def test_the_octane_checks_that_can_bug_check_keep_the_ram(self):
        line = [l for l in (HERE / "boot").read_text().splitlines() if "DEVARC_STOP_DUMP" in l and l.startswith("origin200*")]
        self.assertEqual(len(line), 1)
        self.assertIn("|octane-mp-desktop|octane-vga-mp-setup|octane2-mp-desktop|octane2-vga-mp-setup|octane-setup|octane-impact-*|octane2-setup|octane2-vpro-*|", line[0])

    def test_the_ip35_checks_keep_the_ram_of_a_bug_check(self):
        line = [l for l in (HERE / "boot").read_text().splitlines() if "DEVARC_STOP_DUMP" in l and l.startswith("origin200*")]
        self.assertEqual(len(line), 1)
        self.assertIn("|origin300-*|origin350-*|tezro-*|onyx350-*|fuel-*)", line[0])

    def test_the_origin_300_checks_run_the_tool_from_a_run_value_and_replace_no_stock_file(self):
        boot = (HERE / "boot").read_text()
        self.assertIn('if [ -n "$os_type_check" ]; then ostype_batch "$out/BENCH.BAT" \'irix /y\' \'\'', boot)
        self.assertIn('else ostype_batch "$out/BENCH.BAT" \'irix /y /stage\'; fi', boot)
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


class PowerOffCheckTest(unittest.TestCase):
    BOOT = (HERE / "boot").read_text()
    HAL = {"indy-poweroff": b"shoji PROM (Indy, little-endian): handing over to the ARC layer\r\nWindy HAL (IP24 Indy): MC rev 3, IOC 1.3, R4400SC, Count 74999000 Hz\r\n",
           "indigo2-poweroff": b"shoji PROM (Indigo2, little-endian): handing over to the ARC layer\r\nWindigo2 HAL (IP22 Indigo2): MC rev 3, IOC 1.2, R4400SC, Count 74999000 Hz\r\n",
           "indigo2-express-poweroff": b"shoji PROM (Indigo2, little-endian): handing over to the ARC layer\r\nboard Indigo2 (IP22), CPU R4400\r\n[ip22] Express files staged: console 3552+9142 bytes, timing 2176+2176 bytes\r\n"
                                       b"Windigo2 HAL (IP22 Indigo2): MC rev 3, IOC 1.2, R4400SC, Count 74999000 Hz\r\n"}
    NT = b"Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 0)\r\n"
    HALT = b"\r\nIt is now safe to turn off your computer.\r\n"

    def problems(self, name, text):
        check = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
        with tempfile.TemporaryDirectory() as d:
            log = pathlib.Path(d) / "log"
            log.write_bytes(text)
            return bc.verify(dict(name="t", marker=check["marker"], absent=check["absent"]), log, {}, {})

    def test_the_machine_reaches_the_halt_message_after_nt_started(self):
        for name, hal in self.HAL.items():
            with self.subTest(name):
                self.assertEqual(self.problems(name, hal + self.NT + self.HALT), [])
                self.assertTrue(self.problems(name, hal + self.NT), "no halt message")
                self.assertTrue(self.problems(name, hal + self.HALT + self.NT), "the message before NT started")

    def test_a_restart_instead_of_the_halt_fails(self):
        for name, hal in self.HAL.items():
            with self.subTest(name):
                restarted = hal + self.NT + b"\r\nWindy HAL: restarting, routine 3\r\n" + hal + self.NT + self.HALT
                self.assertTrue(self.problems(name, restarted))

    def test_boot_picks_shut_down_and_ends_the_run_at_iris_noting_the_power_off(self):
        block = self.BOOT.split("if [ $check = indy-poweroff ] || [ $check = indigo2-poweroff ] || [ $check = indigo2-express-poweroff ]; then", 1)[1].split("\n  fi\n", 1)[0]
        self.assertIn("ps2 type s;", block)
        self.assertNotIn("ps2 type r;", block)
        self.assertIn("export DEVARC_POWER_OFF=1", block)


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
        self.assertIn("origin200-dump|indy-dump|indigo2-dump) check=${check%-dump}-desktop; dump_check=1", text)
        self.assertNotIn("INSTALLED:?", text)

    MP = DUMP.replace(b"1 System Processor [128 MB Memory]", b"2 System Processors [128 MB Memory] MultiProcessor Kernel")

    def test_the_two_processor_dump_check_wants_the_multiprocessor_kernel_in_both_boots(self):
        self.assertEqual(self.problems("origin200-mp-dump", self.MP), [])
        self.assertTrue(self.problems("origin200-mp-dump", self.DUMP), "the uniprocessor kernel")
        self.assertTrue(self.problems("origin200-mp-dump", self.MP.replace(b"Physical memory dump complete.", b"")))
        first, rest = self.MP.split(b"STOP:", 1)
        self.assertTrue(self.problems("origin200-mp-dump", first + b"STOP:" + rest.replace(b"2 System Processors", b"1 System Processor")), "second boot on one processor")

    def test_the_two_processor_dump_check_reads_two_processors_from_the_dump_header(self):
        check = bc.tomllib.loads((HERE / "checks" / "origin200-mp-dump.toml").read_text())
        heads = {b["offset"]: b["sha256"] for b in check["blob"] if b["name"] == "dump-head"}
        for offset, value in ((0, b"PAGEDUMP"), (32, bytes([0x66, 1, 0, 0])), (36, bytes([2, 0, 0, 0])), (40, bytes([0x1a, 2, 0, 0xc0]))):
            self.assertEqual(heads[offset], hashlib.sha256(value).hexdigest(), offset)

    def test_boot_wires_the_two_processor_dump_to_the_two_processor_desktop_and_its_own_setup_disk(self):
        text = (HERE / "boot").read_text()
        self.assertIn("origin200-mp-dump) check=origin200-mp-desktop; dump_check=1; export SETUP_CRASHDUMP=1", text)
        self.assertIn("origin200-desktop|origin200-mp-desktop|origin2000-desktop|origin2000-mp2-desktop|octane-desktop|o2-prom-desktop) [ -z \"$dump_check$profile_check\" ]", text)

    O2K = b"""carrier (widget 12) slot 0: 12d1:0105
RAD4 in slot 0 of the Bridge at widget 12: 1280x1024
"""

    def o2k(self, log, two_nodes=False):
        log = log.replace(b"Microsoft", self.O2K + b"Microsoft", 1)
        return (b"Hub on the other node numbered 1\n" if two_nodes else b"") + log

    def test_the_one_node_origin_2000_dump_check_is_the_origin_200s_on_the_carrier_display(self):
        self.assertEqual(self.problems("origin2000-dump", self.o2k(self.DUMP)), [])
        self.assertTrue(self.problems("origin2000-dump", self.DUMP), "no RAD4-KM in the carrier")
        self.assertTrue(self.problems("origin2000-dump", self.o2k(self.DUMP.replace(b"Physical memory dump complete.", b""))))
        self.assertTrue(self.problems("origin2000-dump", self.o2k(self.DUMP.rsplit(b"Microsoft", 1)[0])), "no second boot")
        ref = bc.tomllib.loads((HERE / "checks" / "origin200-dump.toml").read_text())
        check = bc.tomllib.loads((HERE / "checks" / "origin2000-dump.toml").read_text())
        self.assertEqual(check["blob"], ref["blob"], "the same 128 MiB and header")
        self.assertEqual(check["screen"], ref["screen"], "the RAD4 display's logon dialog is the same 1280 x 1024 one")
        self.assertEqual(check["begin_logon"], ref["begin_logon"])

    def test_the_two_node_dump_check_wants_the_multiprocessor_kernel_and_both_nodes_ram_in_the_file(self):
        self.assertEqual(self.problems("origin2000-mp2-dump", self.o2k(self.MP, two_nodes=True)), [])
        self.assertTrue(self.problems("origin2000-mp2-dump", self.o2k(self.DUMP, two_nodes=True)), "the uniprocessor kernel")
        self.assertTrue(self.problems("origin2000-mp2-dump", self.o2k(self.MP)), "node 1 never joined")
        check = bc.tomllib.loads((HERE / "checks" / "origin2000-mp2-dump.toml").read_text())
        mp = bc.tomllib.loads((HERE / "checks" / "origin200-mp-dump.toml").read_text())
        hashed = [b for b in check["blob"] if "sha256" in b]
        self.assertEqual(hashed[:4], [b for b in mp["blob"] if "sha256" in b], "the same header: PAGEDUMP, 0x166, two processors, c000021a")
        (node1,) = hashed[4:]
        self.assertEqual((node1["offset"], node1["length"]), (0x94, 8), "the sixth memory run of the header's physical memory block (at 0x64)")
        self.assertEqual(node1["sha256"], hashlib.sha256(struct.pack("<II", 0x100019, 0x7fe7)).hexdigest(), "node 1: base page 4 GiB >> 12, 128 MiB, both less the low 100 KiB")
        (size,) = [b["re"] for b in check["blob"] if b["name"] == "dump-dir"]
        self.assertIn(str((2 * 0x7fe7 - 0x40 + 2 + 1) * 4096), size, "each node less its low 100 KiB, node 0 less the switch region too, the vectors' two pages listed twice and the header page")

    def test_boot_wires_the_origin_2000_dump_and_profile_checks_to_the_carrier_desktops(self):
        text = (HERE / "boot").read_text()
        self.assertIn("origin2000-dump) check=origin2000-desktop; dump_check=1; export SETUP_CRASHDUMP=1", text)
        self.assertIn("origin2000-mp2-dump) check=origin2000-mp2-desktop; dump_check=1; export SETUP_CRASHDUMP=1", text)
        self.assertIn("origin2000-profile) check=origin2000-desktop; profile_check=1", text)

    def test_the_dump_run_keeps_the_disk_and_boot_reads_the_dump_back(self):
        text = (HERE / "boot").read_text()
        self.assertIn("dump-dir=$out/dump-dir.txt", text)
        self.assertIn("dump-head=$out/dump-head.bin", text)
        self.assertIn("DISK_SNAPSHOT=off", text)


class Ip22DumpCheckTest(unittest.TestCase):
    """indy-dump and indigo2-dump: origin200-dump's check on the IP22 desktop disks, which iris keeps in an overlay until the script ends."""
    BOOT = (HERE / "boot").read_text()
    LOG = {
        "indy-dump": b"""Windy HAL (IP24 Indy): MC rev 3, IOC 1.3, R4400SC, Count 75000000 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).
1 System Processor [254 MB Memory]
STOP: c000021a {Fatal System Error}
Beginning dump of physical memory
Dumping physical memory to disk:   100
Physical memory dump complete.
Windy HAL (IP24 Indy): MC rev 3, IOC 1.3, R4400SC, Count 75000000 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).
1 System Processor [254 MB Memory]
""",
        "indigo2-dump": b"""Windigo2 HAL (IP22 Indigo2): MC rev 3, IOC 1.3, R4400SC, Count 75000000 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).
1 System Processor [254 MB Memory]
STOP: c000021a {Fatal System Error}
Beginning dump of physical memory
Dumping physical memory to disk:   100
Physical memory dump complete.
Windigo2 HAL (IP22 Indigo2): MC rev 3, IOC 1.3, R4400SC, Count 75000000 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).
1 System Processor [254 MB Memory]
""",
    }

    def problems(self, name, log):
        check = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
        keep = [m for m in check["marker"] if not m["re"].startswith("board ")]
        # each start of the machine goes through the PROM first
        hand = b"shoji PROM (%s, little-endian): handing over to the ARC layer\n" % name.split("-")[0].capitalize().encode()
        log = log.replace(b"Windy HAL (", hand + b"Windy HAL (").replace(b"Windigo2 HAL (", hand + b"Windigo2 HAL (")
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "log"
            p.write_bytes(log)
            return bc.verify(dict(name="t", marker=keep), p, {})

    def test_the_dump_must_finish_and_the_machine_boot_a_second_time(self):
        for name, log in self.LOG.items():
            with self.subTest(name):
                self.assertEqual(self.problems(name, log), [])
                self.assertTrue(self.problems(name, log.replace(b"Physical memory dump complete.", b"")))
                self.assertTrue(self.problems(name, log.rsplit(b"Microsoft", 1)[0]), "no second boot")

    def test_the_size_is_the_headers_page_count_plus_the_header(self):
        # The header's page count (offset 104) is 64894 on the 256 MiB IP22 guests, 642 short of RAM, so the file is not 256 MiB + 4 KiB as on the Origin 200.
        origin = bc.tomllib.loads((HERE / "checks" / "origin200-dump.toml").read_text())["blob"]
        for name in self.LOG:
            blobs = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())["blob"]
            hashed = [b for b in blobs if "sha256" in b]
            self.assertEqual(hashed[:3], [b for b in origin if "sha256" in b])
            pages = next(b for b in hashed if b["offset"] == 104)
            self.assertEqual(pages["sha256"], hashlib.sha256((64894).to_bytes(4, "little")).hexdigest())
            self.assertEqual([b["re"] for b in blobs if "re" in b], [rf"MEMORY\s+DMP\s+{(64894 + 1) * 4096} "])

    def test_the_run_waits_for_the_second_boots_begin_logon_box_and_keeps_the_disk(self):
        block = re.search(r'  if \[ -n "\$dump_check" \]; then\n    # stopdesk.*?\n  fi\n', self.BOOT, re.S).group(0)
        self.assertIn("gate $(gate begin-logon) $secs", block)
        self.assertIn("DEVARC_KEEP_DISK=1", block)
        self.assertNotIn("wait 150", block)
        self.assertIn("wait 900", block)  # savedump.exe copies after the box shows: 30 s left no file, 300 s a 168 MB part-copy under load 138
        for name in self.LOG:
            self.assertIn("begin_logon", bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text()))

    def test_the_profile_checks_ask_for_the_same_hits_as_the_origin_200s(self):
        origin = bc.tomllib.loads((HERE / "checks" / "origin200-profile.toml").read_text())["blob"]
        for name in ("indy-profile", "indigo2-profile"):
            with self.subTest(name):
                self.assertEqual(bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())["blob"], origin)
        block = re.search(r'  if \[ -n "\$profile_check" \]; then\n    # proftest\.exe writes.*?\n  fi\n', self.BOOT, re.S).group(0)
        self.assertIn("gate $bar $secs", block)
        self.assertIn("DEVARC_KEEP_DISK=1", block)


class OriginProfileCheckTest(unittest.TestCase):
    FILE = b"""PROFTEST: create status 00000000\r
PROFTEST: start status 00000000\r
PROFTEST: stop status 00000000\r
PROFTEST: hits 1999\r
PROFTEST: no hits after stop\r
PROFTEST: done\r
"""

    def problems(self, data, name="origin200-profile"):
        check = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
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
        self.assertIn("origin200-profile|indy-profile|indigo2-profile) check=${check%-profile}-desktop; profile_check=1", text)
        self.assertIn("bench=proftest.exe", text)
        self.assertNotIn("autochk.exe=/o/proftest.exe", text)
        self.assertIn("--blob ${report:-proftest}=$out/${report:-proftest}.txt", text)
        self.assertNotIn("INSTALLED:?", text)

    MP_FILE = FILE.replace(b"PROFTEST: done\r\n", b"") + FILE.replace(b"PROFTEST: ", b"PROFTEST: cpu 1 ").replace(b"cpu 1 done", b"done")

    def mp(self, data):
        return self.problems(data, "origin200-mp-profile")

    def test_the_two_processor_check_wants_hits_from_each_processors_own_profile(self):
        self.assertEqual(self.mp(self.MP_FILE), [])
        self.assertTrue(self.mp(self.FILE), "a run that profiled one processor only")
        self.assertTrue(self.mp(self.MP_FILE.replace(b"cpu 1 hits 1999", b"cpu 1 hits 0")), "processor 1 took none")
        self.assertTrue(self.mp(self.MP_FILE.replace(b"PROFTEST: hits 1999", b"PROFTEST: hits 999")), "processor 0 took too few")
        self.assertTrue(self.mp(self.MP_FILE.replace(b"cpu 1 no hits after stop", b"cpu 1 hits after stop")))
        self.assertTrue(self.mp(self.MP_FILE.replace(b"cpu 1 start status 00000000", b"cpu 1 start status c0000061")))

    def test_the_one_processor_check_still_takes_the_one_processor_file(self):
        self.assertEqual(self.problems(self.FILE), [])
        self.assertEqual(self.problems(self.MP_FILE), [])

    def test_the_origin_2000_profile_check_asks_what_the_origin_200_asks_and_waits_for_the_1280_x_1024_bar(self):
        self.assertEqual(self.problems(self.FILE, "origin2000-profile"), [])
        self.assertTrue(self.problems(self.FILE.replace(b"hits 1999", b"hits 999"), "origin2000-profile"))
        ref = bc.tomllib.loads((HERE / "checks" / "origin200-profile.toml").read_text())
        check = bc.tomllib.loads((HERE / "checks" / "origin2000-profile.toml").read_text())
        self.assertEqual(check["blob"], ref["blob"])
        self.assertEqual(check["screen"], ref["screen"])
        self.assertEqual(check["begin_logon"], ref["begin_logon"])
        self.assertIn(r"RAD4 in slot 0 of the Bridge at widget 12: 1280x1024", [m["re"] for m in check["marker"]])

    def test_boot_wires_the_two_processor_profile_to_the_two_processor_desktop_with_its_own_bar(self):
        text = (HERE / "boot").read_text()
        self.assertIn("origin200-mp-profile) check=origin200-mp-desktop; profile_check=1", text)
        self.assertIn("bar_at=1156+985; [ $toml != origin200-mp-profile ] || bar_at=676+561", text)


class Ip22ProfileFloorTest(unittest.TestCase):
    """indy-profile-floor: proftest.exe asked for 100 us (the HAL's floor) and the file shows more hits than a 1 ms interval can give."""

    FILE = b"""PROFTEST: interval status 00000000\r
PROFTEST: create status 00000000\r
PROFTEST: start status 00000000\r
PROFTEST: stop status 00000000\r
PROFTEST: hits 9000\r
PROFTEST: no hits after stop\r
PROFTEST: done\r
"""

    def problems(self, data):
        check = bc.tomllib.loads((HERE / "checks" / "indy-profile-floor.toml").read_text())
        with tempfile.TemporaryDirectory() as d:
            log, f = pathlib.Path(d) / "log", pathlib.Path(d) / "b"
            log.write_bytes(b"")
            f.write_bytes(data)
            return bc.verify(dict(name="t", blob=check["blob"]), log, {}, {"proftest": f})

    def test_a_100_us_run_takes_more_hits_than_the_default_interval_can(self):
        self.assertEqual(self.problems(self.FILE), [])
        self.assertTrue(self.problems(self.FILE.replace(b"hits 9000", b"hits 2004")), "2000 is what the 1 ms default gives over two seconds")
        self.assertTrue(self.problems(self.FILE.replace(b"interval status 00000000", b"interval status c0000061")))
        self.assertTrue(self.problems(self.FILE.replace(b"no hits after stop", b"hits after stop")))
        self.assertTrue(self.problems(self.FILE.replace(b"PROFTEST: interval status 00000000\r\n", b"")), "a run that never set the interval")

    def test_boot_passes_floor_to_the_program_and_runs_it_on_the_indys_desktop_disk(self):
        text = (HERE / "boot").read_text()
        self.assertIn("indy-profile-floor) check=indy-desktop; profile_check=1; profile_arg=floor", text)
        self.assertIn('bench="proftest.exe${profile_arg:+ $profile_arg}"', text)

    def test_the_program_sets_the_interval_to_100_us_when_asked(self):
        src = (HERE.parent.parent / "drivers" / "proftest" / "src" / "lib.rs").read_text()
        self.assertIn("NtSetIntervalProfile(FLOOR_INTERVAL, 0)", src)
        self.assertIn("const FLOOR_INTERVAL: u32 = 1_000;", src)
        self.assertIn('has(b"floor")', src)
        build = (HERE.parent.parent / "drivers" / "proftest" / "build.sh").read_text()
        self.assertIn("NtSetIntervalProfile", build)
        self.assertIn("GetCommandLineA", build)


class OctaneDumpProfileRestartTest(unittest.TestCase):
    BOOT = (HERE / "boot").read_text()
    HEAD = b"""entered from the PROM: layer 524288 bytes, RAM 128 MiB from its bank descriptors
board Octane (IP30), CPU R10000, RAM 128 MiB
Octant HAL (IP30): HEART 0x00000001, Bridge 0x00000002 at widget 15, Count 200000000 Hz
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).
1 System Processor [128 MB Memory]
ioc3kbd: ready
"""
    DUMP = HEAD + b"""STOP: c000021a {Fatal System Error}
Beginning dump of physical memory
Dumping physical memory to disk:   100
Physical memory dump complete.
""" + HEAD.rsplit(b"ioc3kbd", 1)[0]

    def check(self, name):
        return bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())

    def verify(self, name, log, blobs=None):
        check = self.check(name)
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "log"
            p.write_bytes(log)
            files = {}
            for n, data in (blobs or {}).items():
                files[n] = pathlib.Path(d) / n
                files[n].write_bytes(data)
            return bc.verify(dict(name="t", marker=check.get("marker", []), blob=check.get("blob", [])), p, {}, files)

    def test_the_dump_wants_the_dump_to_finish_a_second_boot_and_a_header_that_says_what_crashed(self):
        head = bytearray(4096)
        head[0:8] = b"PAGEDUMP"
        head[32:36] = (0x166).to_bytes(4, "little")
        head[40:44] = (0xC000021A).to_bytes(4, "little")
        blobs = {"dump-dir": b"MEMORY   DMP    133959680 12-17-26  1:00a\n", "dump-head": bytes(head)}
        self.assertEqual(self.verify("octane-dump", self.DUMP, blobs), [])
        self.assertTrue(self.verify("octane-dump", self.DUMP.replace(b"Physical memory dump complete.", b""), blobs))
        self.assertTrue(self.verify("octane-dump", self.DUMP.rsplit(b"Microsoft", 1)[0], blobs), "no second boot")
        head[40:44] = (0x0000000A).to_bytes(4, "little")
        self.assertTrue(self.verify("octane-dump", self.DUMP, dict(blobs, **{"dump-head": bytes(head)})), "another bug check")
        self.assertTrue(self.verify("octane-dump", self.DUMP, dict(blobs, **{"dump-dir": b"File not found\n"})))

    PROF = b"""PROFTEST: create status 00000000\r
PROFTEST: start status 00000000\r
PROFTEST: stop status 00000000\r
PROFTEST: hits 1999\r
PROFTEST: no hits after stop\r
PROFTEST: done\r
"""

    def test_the_profile_wants_hits_none_after_the_stop_and_every_call_answered(self):
        self.assertEqual(self.verify("octane-profile", self.HEAD, {"proftest": self.PROF}), [])
        self.assertTrue(self.verify("octane-profile", self.HEAD, {"proftest": self.PROF.replace(b"hits 1999", b"hits 999")}))
        self.assertTrue(self.verify("octane-profile", self.HEAD, {"proftest": self.PROF.replace(b"no hits after stop", b"hits after stop")}))
        self.assertTrue(self.verify("octane-profile", self.HEAD, {"proftest": self.PROF.replace(b"start status 00000000", b"start status c0000061")}))
        self.assertTrue(self.verify("octane-profile", self.HEAD, {"proftest": b"File not found - ::/proftest.txt\n"}))

    def test_the_restart_wants_the_whole_boot_twice(self):
        self.assertEqual(self.verify("octane-restart", self.HEAD + self.HEAD), [])
        self.assertTrue(self.verify("octane-restart", self.HEAD), "no second boot")
        self.assertTrue(self.verify("octane-restart", self.HEAD + self.HEAD.replace(b"ioc3kbd: ready\n", b"")), "no keyboard after the restart")

    def test_the_restart_check_names_every_screen_boot_waits_for(self):
        c = self.check("octane-restart")
        shots = {s["shot"] for s in c["screen"]}
        self.assertTrue({"logon-dialog", "desktop", "restart-logon-dialog", "restart-desktop"} <= shots)
        self.assertIn("begin_logon", c)
        # the restart's crops are the first boot's: the same dialog and desktop come back
        by = {s["shot"]: (s["crop"], s["sha256"]) for s in c["screen"]}
        self.assertEqual(by["logon-dialog"], by["restart-logon-dialog"])
        self.assertEqual(by["desktop"], by["restart-desktop"])

    def test_boot_makes_each_check_octane_desktop_with_its_own_program_and_setup_disk(self):
        self.assertIn("octane-dump) check=octane-desktop; dump_check=1; export SETUP_CRASHDUMP=1", self.BOOT)
        self.assertIn("octane-profile) check=octane-desktop; profile_check=1", self.BOOT)
        self.assertIn("octane-restart) check=octane-desktop; restart_check=1", self.BOOT)
        self.assertIn("origin200-desktop|origin200-mp-desktop|origin2000-desktop|origin2000-mp2-desktop|octane-desktop|o2-prom-desktop) [ -z \"$dump_check$profile_check\" ]", self.BOOT)
        self.assertNotIn("INSTALLED:?", self.BOOT)

    def test_the_restart_script_presses_the_keys_the_indys_does_and_the_dump_run_keeps_its_disk(self):
        i = self.BOOT.index('if [ -n "$restart_check" ]; then')
        script = self.BOOT[i:i + 1500]
        for step in ("key ctrl-esc", "key u", "key alt-r", "key ret", "key ctrl-alt-delete", "gate $(gate restart-desktop)"):
            self.assertIn(step, script)
        j = self.BOOT.index('if [ -n "$dump_check" ]; then\n    # as origin200-dump')
        self.assertIn("nt_snapshot=", self.BOOT[j:j + 700])
        self.assertIn('DEVARC_UNTIL_LOG="Physical memory dump complete"', self.BOOT[j:j + 1000])

    def test_the_profile_bar_sits_above_an_800_by_600_taskbar_where_proftest_draws_it(self):
        # proftest.exe fills the 100 by 10 bar at the screen's width less 124 and height less 39
        self.assertIn('bar="676+561+100+10+', self.BOOT)
        self.assertIn("GetDeviceCaps(hdc, 8) - 124, GetDeviceCaps(hdc, 10) - 39", (HERE.parent.parent / "drivers" / "proftest" / "src" / "lib.rs").read_text())


class Ip35CrashChecksTest(unittest.TestCase):
    """origin300-dump, origin350-dump and the two profile checks are origin200's on the IP35 machines: same program, same blobs, their own console and boot lines."""
    SECOND_BOOT = {"origin300": b"", "origin350": b"executing scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe\n"}

    def dump_log(self, machine, complete=True, second_boot=True):
        first = {
            "origin300": b"Sindows HAL (IP35): Bedrock 0x2c11006c, XBridge 0x2d002049 at widget 14, nasid 0, cpu A, Count 100000000 Hz\nusbohci: ready\n",
            "origin350": (b"PIC at widget 15, Bedrock at widget 0xa (read from its widget control register), IOC4 console at 0xc3600380\n"
                          b"executing scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe\n"
                          b"Sindows HAL (IP35): Bedrock 0x2c11006c, PIC 0x3d102049 at widget 15, nasid 0, cpu A, Count 100000000 Hz\nioc4kbd: ready\n"),
        }[machine]
        nt = b"Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).\n2 System Processors [256 MB Memory] MultiProcessor Kernel\n"
        # the markers are in file order, so the banner follows the HAL line and the keyboard line follows the banner
        head = first.split(b"Sindows")[0] + b"Sindows" + first.split(b"Sindows")[1].split(b"\n", 1)[0] + b"\n" + nt + first.split(b"\n")[-2] + b"\n"
        log = head + b"STOP: c000021a {Fatal System Error}\nBeginning dump of physical memory\nDumping physical memory to disk:   100\n"
        if complete:
            log += b"Physical memory dump complete.\n"
        if second_boot:
            log += self.SECOND_BOOT[machine] + nt
        return log

    def problems(self, name, log):
        check = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
        keep = [m for m in check["marker"] if not m["re"].startswith(("board ", "Sindows"))]
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "log"
            p.write_bytes(log)
            return bc.verify(dict(name="t", marker=keep), p, {})

    def test_the_dump_checks_want_the_dump_to_finish_and_a_second_boot(self):
        for machine in ("origin300", "origin350"):
            name = f"{machine}-dump"
            with self.subTest(name):
                self.assertEqual(self.problems(name, self.dump_log(machine)), [])
                self.assertTrue(self.problems(name, self.dump_log(machine, complete=False)))
                self.assertTrue(self.problems(name, self.dump_log(machine, second_boot=False)), "no second boot")

    def firmware_pages(self):
        """Pages the origin350 stage (chain loader and IRIX switch-back) marks firmware-permanent in RAM; NT leaves them out of the dump."""
        const = lambda path, name: int(re.search(rf"const {name}: u32 = ([0-9a-fx_]+);", (HERE.parent.parent / path).read_text()).group(1).replace("_", ""), 0)
        ip27, ip35 = "crates/chainload/src/ip27.rs", "devarc/src/ip35.rs"
        staging = (const(ip27, "RECORD_MAX") + const(ip27, "LAYER_MAX")) // 4096
        return staging + const(ip35, "SWITCH_BYTES") // 4096

    def test_the_origin350_dump_leaves_out_the_pages_its_stage_keeps_permanent(self):
        self.assertEqual(self.firmware_pages(), 208, "64 staged pages and 144 of switch-back region")

    def test_the_dump_checks_read_the_same_header_and_the_ram_size_off_the_kept_disk(self):
        ref = bc.tomllib.loads((HERE / "checks" / "origin200-dump.toml").read_text())["blob"]
        for name in ("origin300-dump", "origin350-dump", "fuel-dump"):
            blobs = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())["blob"]
            self.assertEqual([b for b in blobs if "sha256" in b and b["offset"] != 104], [b for b in ref if "sha256" in b], name)
            (size,) = [b["re"] for b in blobs if b["name"] == "dump-dir"]
            # the Origin 350's header lists 2 GiB less the stage's pages (the 208, 30 low, 2 at 0x82000, 1 at 512 MiB), with pages 0 and 1 twice,
            # and less the 786 that would leave a partial last 4 MiB
            want = {"origin300-dump": 512 * 1024 * 1024 - 28 * 4096 + 4096,
                    # the same without the page at 512 MiB, where the Fuel has no RAM
                    "fuel-dump": 512 * 1024 * 1024 - (self.firmware_pages() + 32 - 2) * 4096 + 4096,
                    "origin350-dump": 2 * 1024 * 1024 * 1024 - (self.firmware_pages() + 33 - 2) * 4096 + 4096}[name]
            want = want // (4 << 20) * (4 << 20) if want > 1 << 30 else want
            self.assertIn(f"{want} ", size, "NT's memory less the stage's pages it leaves out, and the 4 KiB header")
            if name == "origin350-dump":
                # a copy that lost its last view has the wanted size too, so the count in the header is pinned
                (count,) = [b["sha256"] for b in blobs if b.get("offset") == 104]
                self.assertEqual(count, hashlib.sha256((want // 4096 - 1).to_bytes(4, "little")).hexdigest())

    @unittest.skipUnless(shutil.which("mformat") and shutil.which("mdir"), "needs mtools")
    def test_the_dump_disk_is_one_empty_logical_volume_at_sector_64(self):
        loader = importlib.machinery.SourceFileLoader("ispdisk", str(HERE / "ispdisk"))
        mod = importlib.util.module_from_spec(importlib.util.spec_from_loader("ispdisk", loader))
        loader.exec_module(mod)
        with tempfile.TemporaryDirectory() as d:
            disk = pathlib.Path(d) / "dump.img"
            mod.blank(disk, 3)
            mbr = disk.read_bytes()[:512]
            self.assertEqual((mbr[450], disk.stat().st_size), (0x05, 3 << 30), "an extended partition, so E: and not a letter ahead of D:")
            r = subprocess.run(["mdir", "-i", f"{disk}@@32768", "::/"], capture_output=True, text=True, env={"MTOOLS_SKIP_CHECK": "1", "PATH": "/usr/bin:/bin"})
            self.assertEqual(r.returncode, 0, r.stderr)

    def test_the_profile_checks_ask_what_the_two_processor_origin200_check_asks(self):
        ref = bc.tomllib.loads((HERE / "checks" / "origin200-mp-profile.toml").read_text())["blob"]
        for name in ("origin300-profile", "origin350-profile"):
            blobs = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())["blob"]
            self.assertEqual([b for b in blobs if b["name"] == "proftest"], ref, name)

    def test_the_origin350_profile_wants_a_device_interrupt_taken_on_the_second_processor(self):
        check = bc.tomllib.loads((HERE / "checks" / "origin350-profile.toml").read_text())
        (blob,) = [b for b in check["blob"] if b["name"] == "irq"]
        mask, line = "sgi_bedrock_pi_mask_write pi0 mask 0x{} <- 0x{} by cpu {}\n".format, "sgi_bedrock_irq_drive processor line {} driven {}\n".format
        disk = mask("a8", "40000", 0) + line(0, 1) + line(0, 0)
        prom = mask("b8", "8000000000000000", 2) + line(5, 1) + line(5, 0) + mask("b8", "0", 2)
        spread = prom + disk + mask("b8", "10000", 2) + line(0, 1) + line(5, 1) + line(5, 1) + line(0, 0) + line(5, 0)
        for trace, ok in ((spread, True), (prom + disk + mask("a8", "50000", 0) + line(0, 1) + line(0, 0), False),
                          (prom + disk + mask("b8", "10000", 2) + line(0, 1), False), (spread.removesuffix(line(5, 0)), False)):
            with self.subTest(trace), tempfile.TemporaryDirectory() as d:
                f = pathlib.Path(d) / "irq"
                f.write_text(trace)
                self.assertEqual(not bc.verify(dict(name="t", marker=[], blob=[blob]), f, {}, {"irq": f}), ok)

    def test_every_new_check_compiles_and_has_the_gates_boot_waits_for(self):
        for name in ("origin300-dump", "origin300-profile", "origin350-dump", "origin350-profile", "fuel-dump", "fuel-profile", "tezro-profile", "onyx350-profile"):
            check = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
            for m in check["marker"]:
                bc.re.compile(m["re"])
            self.assertEqual(check["run"], f"tools/bootcheck/boot {name}")
            self.assertEqual([s["shot"] for s in check["screen"]], ["logon-dialog"], name)
            self.assertIn("crop", check["begin_logon"], name)

    def test_the_one_processor_profile_checks_ask_what_the_one_processor_origin200_check_asks(self):
        ref = bc.tomllib.loads((HERE / "checks" / "origin200-profile.toml").read_text())["blob"]
        for name in ("fuel-profile", "tezro-profile", "onyx350-profile"):
            self.assertEqual(bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())["blob"], ref, name)

    def bench_case(self):
        """The bench-program `case $check in` block of boot, as its lines."""
        lines = (HERE / "boot").read_text().splitlines()
        first = next(i for i, l in enumerate(lines) if l.startswith("    origin300-desktop)"))
        start = max(i for i in range(first) if lines[i] == "    case $check in")
        end = next(i for i in range(first, len(lines)) if lines[i] == "    esac")
        return lines[start:end + 1]

    def test_the_bench_program_of_origin300_stop_dump_and_profile_is_the_one_the_check_needs(self):
        block = "\n".join(self.bench_case())
        for name, env, want in (("origin300-stop", "stop_check=1", "stopdesk.exe"), ("origin300-dump", "dump_check=1", "stopdesk.exe"),
                                ("origin300-profile", "profile_check=1", "proftest.exe"), ("origin300-desktop", "", "")):
            with self.subTest(name):
                r = subprocess.run(["bash", "-c", f'check=origin300-desktop bench=; {env}\n{block}\nprintf "%s" "$bench"'], capture_output=True, text=True)
                self.assertEqual((r.returncode, r.stdout), (0, want), r.stderr)

    def test_the_bench_program_of_the_fuels_dump_and_profile_is_the_one_the_check_needs(self):
        block = "\n".join(self.bench_case())
        for env, want in (("dump_check=1", "stopdesk.exe"), ("profile_check=1", "proftest.exe"), ("", "")):
            r = subprocess.run(["bash", "-c", f'check=fuel-prom-desktop bench=; {env}\n{block}\nprintf "%s" "$bench"'], capture_output=True, text=True)
            self.assertEqual((r.returncode, r.stdout), (0, want), r.stderr)

    def test_no_label_of_the_bench_case_is_there_twice(self):
        labels = [t for l in self.bench_case() if (m := re.match(r"    ([A-Za-z0-9_*|-]+)\)", l)) for t in m.group(1).split("|")]
        self.assertEqual([t for t in set(labels) if labels.count(t) > 1], [], "bash takes the first match, so the second arm never runs")

    def test_boot_wires_them_to_the_desktop_checks_and_ends_the_profile_run_at_the_bar(self):
        text = (HERE / "boot").read_text()
        for line in ("fuel-dump) check=fuel-prom-desktop; dump_check=1; export SETUP_CRASHDUMP=1",
                     "fuel-profile|tezro-profile|onyx350-profile) check=${check%-profile}-prom-desktop; profile_check=1",
                     "origin300-dump) check=origin300-desktop; dump_check=1; export SETUP_CRASHDUMP=1",
                     "origin300-profile) check=origin300-desktop; profile_check=1",
                     "origin350-dump) check=origin350-mp-prom-desktop; dump_check=1; export SETUP_CRASHDUMP=1 SETUP_DISK_GIB=3; dump_disk=1",
                     "origin350-profile) check=origin350-mp-prom-desktop; profile_check=1",
                     "origin300-desktop) [ -z \"$stop_check$dump_check$profile_check\" ] || { bench=stopdesk.exe",
                     "[ -z \"$dump_check$profile_check\" ] || crash_bench_put"):
            self.assertIn(line, text)
        self.assertIn('if [ -z "$var_check$dump_check$profile_check" ]; then\n    shots="$shots,8@$(gate desktop)', text, "the Fuel's gate on that screen")
        self.assertIn('[ -n "$dump_check$profile_check" ] || shots="$shots,8@$(gate desktop)', text, "the Origin 350's gate on a desktop screen these checks do not have")
        # 640 x 480, the Setup disk's stock vga.sys: the bar is 124 right and 39 up from the corner; the dump's disk is no snapshot
        self.assertEqual(text.count("crash_run_env 640 480"), 3)
        self.assertIn('[ -z "$ostype_log$facts$clock_check$dump_check$profile_check" ] || nt_snapshot=', text)
        self.assertEqual(len([l for l in text.splitlines() if l.strip() == "crash_blobs"]), 2, "after the Origin 300's run and before the Origin 350's verify")


class TezroTwoPicTest(unittest.TestCase):
    def setUp(self):
        self.check = bc.tomllib.loads((HERE / "checks" / "tezro-two-pic-desktop.toml").read_text())
        self.res = [m["re"] for m in self.check["marker"]]

    def test_every_marker_compiles_and_the_second_pics_lines_are_in_the_stages_order(self):
        for r in self.res:
            bc.re.compile(r)
        at = {k: next(i for i, r in enumerate(self.res) if k in r) for k in ("PIC head 1:", "PIC head 2:", "PIC head 3:", "PIC at widget 15", "second PIC at widget 11", "device 1:", "PCI2050 at head 0", "device 3:", "device 4:")}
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
        self.assertIn("tezro-two-pic-desktop|tezro-mp-prom-desktop|tezro-usb|tezro-audio) machine=tezro,nodes=1 smp=4 mem=4G vgabus=pic-pic-xio-f-head-1.0", boot)
        self.assertIn("#          tezro-two-pic-desktop (", boot)

    def test_each_marker_is_the_one_processor_tezros_or_a_string_the_source_prints(self):
        # tezro-prom-desktop pins the RAM count NT printed on the one-PIC board; this board's has not been measured
        base = {m["re"].replace(r"\[4080 MB Memory\]", r"\[") for m in bc.tomllib.loads((HERE / "checks" / "tezro-prom-desktop.toml").read_text())["marker"]}
        repo = HERE.parent.parent
        # marker regex prefix -> (file, the format string or constant the line comes from)
        cited = {
            "PIC head 2:": ("devarc/src/ip53.rs", '"PIC head {}: id {:#010x}, {}, bus speed code {}, little-endian\\n"'),
            "PIC head 3:": ("devarc/src/ip53.rs", '"PIC head {}: id {:#010x}, {}, bus speed code {}, little-endian\\n"'),
            "second PIC at widget 11": ("devarc/src/ip53.rs", '"second PIC at widget {}: PCI buses 2 and 3\\n"'),
            "PCI2050 at head 0 device 2": ("devarc/src/ip53.rs", '"PCI2050 at head 0 device {}, bus {} device {}: {:04x}:{:04x}\\n"'),
            # version 7 (a second PIC and the bridge) is 25 words with the HAL's: 100 bytes
            "class 0 type 0 key 0 flags 0x0 cfg 100": ("devarc/src/ip35.rs", "fn platform_config(slots: u32, io_slots: u32) -> ([u8; 4 * (11 + pic::block::WORDS_4)], usize)"),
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
        for k in ("screen", "begin_logon"):
            self.assertEqual(self.check[k], base[k], k)

    def test_the_facts_are_the_one_processor_tezros_but_for_the_four_processors_the_stage_describes(self):
        # the board starts four CPUs and the stage names each of them; the uniprocessor kernel runs one
        base = bc.tomllib.loads((HERE / "checks" / "tezro-prom-desktop.toml").read_text())["fact"]
        counts = [f for f in self.check["fact"] if "centralprocessor" in f.get("keys", "")]
        self.assertEqual([f["count"] for f in counts], [4])
        # more than one processor makes the stage name the system SGI-IP35_mp
        mp = [dict(f, value=f["value"] + "_mp") if f.get("name") == "Identifier" and "value" in f else f for f in base if "centralprocessor" not in f.get("keys", "")]
        self.assertEqual([f for f in self.check["fact"] if f not in counts], mp)


class TezroMpTest(unittest.TestCase):
    def setUp(self):
        self.check = bc.tomllib.loads((HERE / "checks" / "tezro-mp-prom-desktop.toml").read_text())
        self.two = bc.tomllib.loads((HERE / "checks" / "tezro-two-pic-desktop.toml").read_text())
        self.res = [m["re"] for m in self.check["marker"]]

    def test_the_markers_are_the_two_pic_boards_with_four_processors_for_one(self):
        for r in self.res:
            bc.re.compile(r)
        two = [m["re"] for m in self.two["marker"]]
        self.assertEqual([r for r in two if r not in self.res], [r"1 System Processor \["])
        self.assertEqual([r for r in self.res if r not in two if not r.startswith("class 1 type 1 key")], [r"4 System Processors \[[^]]*\] MultiProcessor Kernel"])
        # the stage's four processor nodes come before the IOC4's
        nodes = [i for i, r in enumerate(self.res) if r.startswith("class 1 type 1 key")]
        self.assertEqual([self.res[i] for i in nodes], [f"class 1 type 1 key {k} flags 0x0 cfg 0 id 'MIPS-R1[46]000'" for k in range(4)])
        self.assertLess(nodes[-1], next(i for i, r in enumerate(self.res) if "'IOC4'" in r))

    def test_the_banner_marker_wants_four_processors_and_the_multiprocessor_kernel(self):
        banner = next(r for r in self.res if "System Processor" in r)
        self.assertTrue(bc.re.search(banner, "4 System Processors [256 MB Memory] MultiProcessor Kernel"))
        for wrong in ("2 System Processors [256 MB Memory] MultiProcessor Kernel", "1 System Processor [256 MB Memory]", "4 System Processors [256 MB Memory] Uniprocessor"):
            self.assertIsNone(bc.re.search(banner, wrong), wrong)

    def test_the_facts_say_four_processors_on_the_multiprocessor_kernel(self):
        facts = self.check["fact"]
        self.assertIn({"section": "set", "re": "^NUMBER_OF_PROCESSORS=4$"}, facts)
        self.assertEqual([f["count"] for f in facts if "centralprocessor" in f.get("keys", "")], [4])
        kernel = [f for f in facts if f.get("name") == "CurrentType"]
        self.assertEqual(len(kernel), 1)
        self.assertTrue(bc.re.search(kernel[0]["value_re"], "MIPS Multiprocessor Free"))
        self.assertIsNone(bc.re.search(kernel[0]["value_re"], "MIPS Uniprocessor Free"))

    def test_the_screens_are_the_two_pic_checks(self):
        for k in ("screen", "begin_logon"):
            self.assertEqual(self.check[k], self.two[k], k)

    def test_boot_starts_the_four_cpu_two_pic_topology_on_the_server_disk(self):
        boot = (HERE / "boot").read_text()
        self.assertIn("tezro-two-pic-desktop|tezro-mp-prom-desktop|tezro-usb|tezro-audio) machine=tezro,nodes=1 smp=4 mem=4G vgabus=pic-pic-xio-f-head-1.0", boot)
        self.assertIn("  tezro-mp-prom-desktop) want=tezro-server-setup ;;", boot)
        self.assertIn("#          tezro-mp-prom-desktop (", boot)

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
        self.assertEqual(found, 37)


class Ip35BannerRevisionTest(unittest.TestCase):
    """The banner prints the Bedrock widget ID the model reports, and QEMU changed its low byte (0x6c, then 0x49 from the PROM table), so a check
    pins the part number and not the revision."""

    def test_every_hal_banner_marker_matches_both_revisions(self):
        found = 0
        for path in sorted((HERE / "checks").glob("*.toml")):
            for m in bc.tomllib.loads(path.read_text()).get("marker", []):
                if not m["re"].startswith(r"Sindows HAL \(IP35\): Bedrock"):
                    continue
                found += 1
                for rev in ("0x2c11006c", "0x2c110049"):
                    for bridge in ("XBridge 0x2d002049 at widget 14", "PIC 0x3d102049 at widget 15"):
                        line = f"Sindows HAL (IP35): Bedrock {rev}, {bridge}, nasid 0, cpu A, Count 250016372 Hz"
                        if "XBridge" in m["re"] and "XBridge" not in bridge or "PIC" in m["re"] and "PIC" not in bridge:
                            continue
                        self.assertTrue(bc.re.search(m["re"], line), f"{path.name}: {rev} {bridge}")
        self.assertGreater(found, 40)


class Ip35MemoryCountTest(unittest.TestCase):
    # NT's kernel banner count: the stand-alone stage (the Setup checks) and the stock PROM's route both describe the model's banks up to 4080 MB
    # (the IP35 HAL adds an Onyx 350's up to 8188), and keep back what would leave a crash dump of 1 to 2 GiB a partial last 4 MiB
    NT_MB = {
        "origin300-setup": 512, "origin300-prom-desktop": 512, "fuel-setup": 512, "origin350-setup": 2044,
        "origin350-prom-desktop": 2044, "tezro-setup": 4080, "tezro-prom-desktop": 4080, "onyx350-setup": 8188,
    }

    def test_each_check_pins_the_memory_count_in_nts_kernel_banner(self):
        for name, mb in self.NT_MB.items():
            marks = [m["re"] for m in bc.tomllib.loads((CHECKS / f"{name}.toml").read_text())["marker"] if "System Processor" in m["re"]]
            self.assertEqual(len(marks), 1, name)
            procs = "1 System Processor" if marks[0].startswith("1 ") else "2 System Processors"
            for wrong in (mb * 2, mb // 2):
                self.assertIsNone(bc.re.search(marks[0], f"{procs} [{wrong} MB Memory] MultiProcessor Kernel"), f"{name}: {wrong}")
            self.assertTrue(bc.re.search(marks[0], f"{procs} [{mb} MB Memory] MultiProcessor Kernel"), name)


class Ip53BoardLineTest(unittest.TestCase):
    """The stage names an IP53 board from its L1's brick type (`bedrock::l1::Ip53Board`) and its processor from the processor id
    (`bedrock::cpu`); each check's board marker must take its machine's line and no other's. The model answers 7 for the Origin 350,
    8 for the Onyx 350 and 9 for the deskside Tezro, and the R16000 boards' processor id says R16000."""
    LINES = {
        "origin350": "board IP53 (Origin 350 or Onyx 350), CPU R16000, RAM 256 MiB",
        "onyx350": "board IP53 (Onyx 350), CPU R16000, RAM 256 MiB",
        "tezro": "board IP53 (Tezro), CPU R16000, RAM 256 MiB",
        "rack": "board IP53 (Tezro rack), CPU R16000, RAM 256 MiB",
        "r14000": "board IP53 (Tezro), CPU R14000, RAM 256 MiB",
    }

    def test_each_pic_check_matches_its_machines_line_only(self):
        found = 0
        for f in sorted(CHECKS.glob("*.toml")):
            marks = [m["re"] for m in tomllib.loads(f.read_text()).get("marker", []) if m["re"].startswith("board IP53")]
            if not marks:
                continue
            found += 1
            want = f.name.split("-")[0]
            self.assertEqual(len(marks), 1, f.name)
            for kind, line in self.LINES.items():
                # the count differs by route and machine (Ip35MemoryCountTest); this test is about the board and processor
                line = line.replace("RAM 256", re.search(r"RAM \d+", marks[0]).group(0))
                self.assertEqual(bool(re.search(marks[0], line)), kind == want, f"{f.name}: {kind}")
        self.assertGreaterEqual(found, 40)


class Ip35StopChecksTest(unittest.TestCase):
    """origin300-stop, origin350-stop, tezro-stop and onyx350-stop: the desktop check's machine and Setup disk with stopdesk.exe from the bench INF's Run value,
    ending on the HAL's STOP line on the IOC3's or IOC4's console, and the screen saved ten seconds later, where the HAL has drawn the text on the VGA card."""
    BOOT = (HERE / "boot").read_text()
    DESKTOP = {"origin300-stop": "origin300-desktop", "origin350-stop": "origin350-prom-desktop", "tezro-stop": "tezro-prom-desktop", "onyx350-stop": "onyx350-prom-desktop"}

    def load(self, name):
        return tomllib.loads((CHECKS / f"{name}.toml").read_text())

    def test_each_is_its_desktop_check_with_the_stop_flag_set(self):
        for stop, desk in self.DESKTOP.items():
            with self.subTest(stop):
                self.assertIn(f"{stop}) check={desk}; stop_check=1", self.BOOT)
                self.assertRegex(self.BOOT, rf"(?m)^stop_check=\"\"$")

    def test_the_check_file_is_the_desktops_markers_and_screens_then_the_stop_line_and_asks_for_no_facts(self):
        for stop, desk in self.DESKTOP.items():
            with self.subTest(stop):
                s, d = self.load(stop), self.load(desk)
                self.assertFalse(s["about"].startswith("Refused"))
                self.assertTrue(s["run"].endswith(f"tools/bootcheck/boot {stop}"), s["run"])
                self.assertEqual(s["marker"][:-1], d["marker"])
                self.assertEqual(s["marker"][-1]["re"], r"STOP: c000021a \{Fatal System Error\}")
                # the STOP text on the VGA card is a crop of its own, after the desktop's
                shown = s["screen"][len(d["screen"]):]
                self.assertEqual(s["screen"][:len(d["screen"])], d["screen"])
                self.assertEqual([x["shot"] for x in shown], ["stop"])
                self.assertEqual(s["begin_logon"], d["begin_logon"])
                for table in ("fact", "proof", "click", "differs") + (() if stop == "tezro-stop" else ("blob",)):
                    self.assertNotIn(table, s, "the run ends at the STOP line, before the facts stage")

    def test_the_tezro_stop_check_reads_both_lines_of_the_l1_display_off_qemus_trace(self):
        blobs = self.load("tezro-stop")["blob"]
        lines = "".join(f"sgi_l1_request profile=ip35 command=0x{c:04x} count=1 args=00{t.ljust(12).encode().hex()}00\n"
                        for c, t in ((0x1004, "NT STOP"), (0x1005, "c000021a")))
        for b in blobs:
            self.assertEqual(b["name"], "l1")
            self.assertRegex(lines, b["re"])
        self.assertIn("-trace sgi_l1_request\" shotargs=\"$shotargs --blob l1=$out/l1-trace.txt\"", self.BOOT)

    def test_a_pic_board_stop_check_puts_stopdesk_on_d_and_ends_the_run_on_the_stop_line(self):
        chain = self.BOOT.split("origin350-audio|onyx350-prom-desktop")[1].split("\nesac\n")[0]
        self.assertIn("""[ -z "$stop_check" ] || { bench_batch "$out/BENCH.BAT" 'D:\\stopdesk.exe'; cp "$BUILD/tests/stopdesk.exe" "$out/"; bench_put /o/BENCH.BAT /o/stopdesk.exe; }""", chain)
        self.assertIn("""[ -z "$stop_check" ] || { secs=${SECS:-1800} stop=$STOP_SCREEN_AFTER; export DEVARC_UNTIL_LOG='STOP: c000021a' DEVARC_QUIT=1 DEVARC_HMP="screendump $out/stop.ppm"; shotargs="$shotargs --shot stop=$out/stop.ppm"; }""", chain)

    def test_the_origin300_run_ends_on_the_stop_line(self):
        self.assertIn("""[ -z "$stop_check" ] || { secs=${SECS:-1800} stop_after=$STOP_SCREEN_AFTER; export DEVARC_UNTIL_LOG='STOP: c000021a' DEVARC_QUIT=1 DEVARC_HMP="screendump $out/stop.ppm"; shotargs="$shotargs --shot stop=$out/stop.ppm"; }""", self.BOOT.split("elif [ $port = ip35 ]; then")[1])


class Ip35Ps2ClickTest(unittest.TestCase):
    # the checks whose pointer is a PS/2 mouse on the IOC3 or IOC4 (the USB ones click through boot's own steps)
    CHECKS = ("origin300-desktop", "fuel-prom-desktop", "origin350-prom-desktop", "tezro-prom-desktop")
    W, H, TASKBAR = 640, 480, 30

    def check(self, name):
        return bc.tomllib.loads((CHECKS / f"{name}.toml").read_text())

    def pointer_after(self, moves):
        # NT doubles a packet over 6 counts (the Origin 200 check measured it on the IOC3 route); the pointer starts mid-screen and stops at the edges
        x, y = self.W // 2, self.H // 2
        for dx, dy in moves:
            x = min(max(x + dx * (2 if abs(dx) > 6 else 1), 0), self.W - 1)
            y = min(max(y + dy * (2 if abs(dy) > 6 else 1), 0), self.H - 1)
        return x, y

    def test_each_check_clicks_the_start_button_and_the_menu_must_open(self):
        for name in self.CHECKS:
            c = self.check(name)
            self.assertEqual(c["click"]["after"], "desktop", name)
            self.assertEqual([(d["a"], d["b"]) for d in c["differs"]], [("next-tip-before", "next-tip-after")], name)

    def test_the_pointer_ends_on_the_start_button_after_a_move_the_screen_test_can_see(self):
        for name in self.CHECKS:
            c = self.check(name)
            desktop = {s["shot"]: s["crop"] for s in c["screen"]}["desktop"]
            moves = c["click"]["moves"]
            x, y = self.pointer_after(moves)
            # the Start button is the desktop gate's crop less its border
            self.assertTrue(desktop[0] + 2 <= x < desktop[0] + desktop[2] - 2 and desktop[1] + 2 <= y < desktop[1] + desktop[3] - 2, (name, x, y))
            # the screen test leaves the taskbar's strip out, so the last move must start above it or no change is seen
            self.assertLess(self.pointer_after(moves[:-1])[1], self.H - self.TASKBAR, name)
            # QEMU keeps what a long move leaves over for the next one, so only the first may be long
            self.assertTrue(all(abs(v) <= 100 for m in moves[1:] for v in m), name)

    def test_the_menu_is_looked_for_above_the_taskbar(self):
        for name in self.CHECKS:
            x, y, w, h = self.check(name)["differs"][0]["crop"]
            self.assertLessEqual(y + h, self.H - self.TASKBAR, name)
            self.assertLessEqual(x + w, self.W, name)


class Onyx350VgaTest(unittest.TestCase):
    def test_the_vga_is_in_head_1_since_qemus_usb_card_has_head_0s_device_2(self):
        boot = (HERE / "boot").read_text()
        self.assertIn("onyx350-prom-desktop|onyx350-usb|onyx350-net|onyx350-serial|onyx350-audio) machine=onyx350,nodes=1 smp=4 mem=8G vgabus=pic-pic-head-1.0", boot)
        res = [m["re"] for m in bc.tomllib.loads((HERE / "checks" / "onyx350-prom-desktop.toml").read_text())["marker"]]
        self.assertIn("PIC head 1 device 2: 1013:00b8 class 030000", res)

    def test_the_screen_gates_are_the_origin_350s_since_both_boot_vga_sys_at_640_by_480(self):
        # 2026-12-18 run: Begin Logon, the logon dialog and the Start button land where they do on the Origin 350
        load = lambda n: bc.tomllib.loads((HERE / "checks" / f"{n}.toml").read_text())
        origin = load("origin350-prom-desktop")
        for name in ("onyx350-prom-desktop", "onyx350-stop"):
            c = load(name)
            # onyx350-stop adds the STOP text's crop after the desktop's
            self.assertEqual(c["screen"][:len(origin["screen"])], origin["screen"], name)
            self.assertEqual(c["begin_logon"], origin["begin_logon"], name)

    def test_the_stage_lists_the_four_processors_under_the_uniprocessor_kernel_as_on_the_origin_350(self):
        # 2026-12-18 run: four CentralProcessor keys, NUMBER_OF_PROCESSORS=1
        counts = lambda n: [f["count"] for f in bc.tomllib.loads((HERE / "checks" / f"{n}.toml").read_text())["fact"] if "keys" in f]
        self.assertEqual(counts("onyx350-prom-desktop"), counts("origin350-prom-desktop"))
        self.assertEqual(counts("onyx350-prom-desktop"), [4])

    # onyx350-net belongs to the net-check group; onyx350-kona-desktop has no VGA card
    OWN = ("onyx350-prom-desktop", "onyx350-return", "onyx350-stop", "onyx350-serial", "onyx350-usb", "onyx350-audio")

    def test_every_onyx350_check_names_the_cirrus_card_and_the_four_processor_node(self):
        # 2026-12-18 onyx350-serial and onyx350-usb runs: serial.log prints 1013:00b8 and cfg 124, never 1234:1111, cfg 76 or a UART clock line
        for name in self.OWN:
            text = (HERE / "checks" / f"{name}.toml").read_text()
            res = [m["re"] for m in bc.tomllib.loads(text)["marker"]]
            self.assertIn("PIC head 1 device 2: 1013:00b8 class 030000", res, name)
            self.assertIn("class 0 type 0 key 0 flags 0x0 cfg 124 id 'SGI-IP35_mp'", res, name)
            for stale in ("1234:1111", "cfg 76", "UART clock Hz"):
                self.assertNotIn(stale, text, name)

    def test_every_onyx350_crop_lies_inside_the_640_by_480_screen(self):
        def crops(c):
            for k in ("screen", "proof", "differs"):
                for s in c.get(k, []):
                    if "crop" in s and s.get("shot") != "stop":  # the STOP text is a 720 x 400 text-mode screen
                        yield s["crop"]
            if "begin_logon" in c:
                yield c["begin_logon"]["crop"]
        for name in self.OWN:
            for x, y, w, h in crops(bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())):
                self.assertLessEqual((x + w, y + h), (640, 480), name)

    def test_onyx350_usb_takes_the_desktops_screens_and_four_processor_keys(self):
        load = lambda n: bc.tomllib.loads((HERE / "checks" / f"{n}.toml").read_text())
        desktop, usb = load("onyx350-prom-desktop"), load("onyx350-usb")
        self.assertEqual(usb["screen"], desktop["screen"])
        self.assertEqual(usb["begin_logon"], desktop["begin_logon"])
        keys = lambda c: [f["count"] for f in c["fact"] if "keys" in f]
        self.assertEqual(keys(usb), keys(desktop))

    def test_onyx350_usb_lists_its_markers_in_the_order_the_guest_prints_them(self):
        # 2026-12-18 run: PIC head 0 device 2 between devices 1 and 3, and ioc4ser before usbohci; markers match in order
        res = [m["re"] for m in bc.tomllib.loads((HERE / "checks" / "onyx350-usb.toml").read_text())["marker"]]
        at = lambda prefix: next(i for i, r in enumerate(res) if r.startswith(prefix))
        self.assertLess(at("PIC head 0 device 1"), at("PIC head 0 device 2"))
        self.assertLess(at("PIC head 0 device 2"), at("PIC head 0 device 3"))
        self.assertLess(at("ioc4ser: COM1"), at("usbohci: EHCI function"))
        self.assertLess(at("usbohci: EHCI function"), at("usbohci: bus address 10608000"))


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
        self.assertEqual((audio_global, audio), ("sgi-rad1-pci.aes-audiodev=snd0 -global sgi-rad1-pci.aes-input-rate=44100", "1"))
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
        for k in ("audio", "screen", "begin_logon", "volume", "record"):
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
        base = self.seq("origin2000-audio-rec.script", "origin2000-audio")
        self.assertEqual(cmds[1:], base)
        self.assertFalse([c for c in base if c.startswith("qom-set")])
        self.assertRegex(self.BOOT, r"(?m)^origin2000-audio-bus1\).*\n.* audio_script=origin2000-audio-bus1 ")


class MixerLogTest(unittest.TestCase):
    SPEC = {"expect": ["mixerGetDevCaps 00000000 destinations 00000003", "record source get 00000000 00000001 00000000"]}
    LOG = "mixer devices 00000001\r\nmixerGetDevCaps 00000000 destinations 00000003\r\nrecord source get 00000000 00000001 00000000\r\n"

    def test_a_log_with_every_expected_line_passes(self):
        self.assertEqual(bc.mixer_problems(self.SPEC, self.LOG), [])

    def test_a_missing_line_or_a_changed_value_fails(self):
        self.assertEqual(len(bc.mixer_problems(self.SPEC, self.LOG.replace("00000003", "00000001", 1))), 1)
        self.assertEqual(len(bc.mixer_problems(self.SPEC, self.LOG.replace("00000001 00000000\r", "00000000 00000001\r"))), 1)

    def test_an_empty_log_says_audiotool_did_not_run(self):
        self.assertEqual(len(bc.mixer_problems(self.SPEC, "")), 1)

    def test_the_o2_audio_check_expects_the_mixer_lines_and_boot_compares_them_without_tee_hiding_the_status(self):
        spec = tomllib.loads((HERE / "checks" / "o2-audio.toml").read_text())["mixer"]
        self.assertIn("record source set microphone 00000000", spec["expect"])
        boot = (HERE / "boot").read_text()
        self.assertEqual(re.findall(r'bootcheck" mixer[^\n]*\| tee', boot), [])
        self.assertRegex(boot, r'bootcheck" mixer[^\n]*>"\$out/mixer.txt" \|\| audio_rc=1')


class RecordExitTest(unittest.TestCase):
    def test_boot_does_not_hide_a_failing_recording_compare_behind_tee(self):
        # `cmd | tee || audio_rc=1` takes tee's status, so a recording that failed its bounds still passed the run
        boot = (HERE / "boot").read_text()
        self.assertEqual(re.findall(r'bootcheck" record[^\n]*\| tee', boot), [])
        self.assertEqual(len(re.findall(r'bootcheck" record[^\n]*>"\$out/record.txt" \|\| audio_rc=1', boot)), 2)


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

    def run_record_play(self, l, r):
        with tempfile.TemporaryDirectory() as d:
            wav = pathlib.Path(d) / "recplay.wav"
            wav.write_bytes(self.wav(l, r))
            p = subprocess.run([sys.executable, "-I", str(HERE / "bootcheck"), "record", "--table", "record_play", str(HERE / "checks" / "o2-audio.toml"), str(wav)],
                               capture_output=True, text=True)
            return p.returncode, p.stdout

    def test_o2_audio_checks_a_recording_made_while_playing_and_a_gap_in_it_fails(self):
        n = 66150
        rc, out = self.run_record_play(self.sine(1000, 16384, 0.3, n), self.sine(2000, 16384, 0.8, n))
        self.assertEqual(rc, 0, out)
        self.assertIn("o2-audio: record-play: ok", out)
        # what an overflow leaves: the capture stops, restarts, and the sines carry on from another phase
        gap_l = self.sine(1000, 16384, 0.3, 30000) + self.sine(1000, 16384, 2.0, n - 30000)
        gap_r = self.sine(2000, 16384, 0.8, 30000) + self.sine(2000, 16384, 1.0, n - 30000)
        rc, out = self.run_record_play(gap_l, gap_r)
        self.assertEqual(rc, 1, out)
        self.assertIn("residual", out)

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
        self.assertIn("^NUMBER_OF_PROCESSORS=2$", [f.get("re") for f in check["fact"]])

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
                      "origin2000-3node-server-desktop", "origin2000-4node-server-desktop", "onyx2-server-setup", "onyx2-server-desktop"]

    def test_the_origin_200_and_2000_server_checks_are_wired_to_the_server_cd(self):
        self.assertRegex(self.BOOT, r"origin200-server-setup\|origin2000-server-setup\|origin2000-mp2-server-setup\) echo \"\$NT_KITS/[^\"]*NTSVR40C\.iso\"")
        self.assertRegex(self.BOOT, r"rad4-server-setup\|origin2000-rad4km-server-setup\|origin2000-rad4km-mp2-server-setup\) echo \"\$NT_KITS/[^\"]*NTSVR40C\.iso\"")
        self.assertRegex(self.BOOT, r"o2-server-setup\|onyx2-server-setup\) echo \"\$NT_KITS/[^\"]*NTSVR40C\.iso\"")
        for name in self.SERVER_ORIGINS:
            check = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
            self.assertEqual(check["run"], f"tools/bootcheck/boot {name}")
            self.assertIn(name, self.BOOT)
            for m in check["marker"]:
                re.compile(m["re"])
        for src in ("setup-server", "setup-vga-server", "setup-mp-server", "setup-rad4-server", "setup-rad4km-server", "setup-rad4km-mp-server", "setup-onyx2-server"):
            self.assertIn("SERVERNT", (HERE / ".." / ".." / "ip27" / src / "winnt.sif").read_text())

    def test_each_server_setup_check_builds_its_oem_tree_from_the_directory_it_installs_from(self):
        # setup_dir() feeds mkoem and setup_src() names the answer files; the default branch is the Workstation tree
        funcs = "\n".join(re.search(rf"^{f}\(\) \{{.*?^\}}", self.BOOT, re.S | re.M).group(0) for f in ("setup_dir", "setup_src"))
        for name, src in (("origin200-server-setup", "ip27/setup-server"), ("origin2000-server-setup", "ip27/setup-vga-server"),
                          ("origin2000-mp2-server-setup", "ip27/setup-mp-server"), ("rad4-server-setup", "ip27/setup-rad4-server"),
                          ("origin2000-rad4km-server-setup", "ip27/setup-rad4km-server"), ("origin2000-rad4km-mp2-server-setup", "ip27/setup-rad4km-mp-server"),
                          ("onyx2-server-setup", "ip27/setup-onyx2-server"),
                          ("origin2000-rad4km-setup", "ip27/setup-rad4km"), ("origin2000-rad4km-mp2-setup", "ip27/setup-rad4km-mp"), ("origin2000-impact-setup", "ip27/setup-impact")):
            out = subprocess.run(["bash", "-c", f'repo=/r\n{funcs}\nsetup_dir "$1"; setup_src "$1"', "bash", name],
                                 capture_output=True, text=True, check=True).stdout.split()
            self.assertEqual(out, [f"/r/{src}", src], name)

    def test_the_origin_2000_server_setup_check_takes_the_800_by_600_screens_of_the_vga_set(self):
        # setup-vga-server asks bochsvga.sys for its first mode like setup-vga: crops taken at 640 x 480 match no screen and the run waits out its budget
        c, e = (bc.tomllib.loads((HERE / "checks" / f"{n}.toml").read_text()) for n in ("origin2000-server-setup", "origin2000-setup"))
        self.assertEqual(c["screen"], e["screen"])
        self.assertEqual(c["begin_logon"], e["begin_logon"])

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
            m = re.search(rf"(?m)^origin2000-{nodes}node-server-desktop\) .*\n  machine=origin2000-deskside,nodes={nodes},[^\n]* mp=1 smp={nodes} mem={mem} ;;", self.BOOT)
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
        srv.settimeout(120)
        got, finished = [], threading.Event()

        def guest():
            try:
                serve()
            finally:
                finished.set()

        def serve():
            c, _ = srv.accept()
            c.settimeout(20)
            for mark in (b"rxreadya\r\n", b"rxreadyb\r\n"):
                c.sendall(mark)
                buf = b""
                while len(buf) < len(pat) + 1 + need:
                    more = c.recv(8)
                    if not more:
                        raise EOFError("the peer hung up")
                    buf += more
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
            # the peer calls again only once it has read everything
            srv.accept()[0].close()

        # the peer runs until its time is up: end it when the guest is done, however long that takes on a busy host
        clock = types.SimpleNamespace(sleep=time.sleep, time=lambda: float("inf") if finished.is_set() else time.time())
        t = threading.Thread(target=guest)
        t.start()
        with unittest.mock.patch.object(st, "time", clock):
            st.peer(self.p, 120, delay=0.2)
        t.join()
        srv.close()
        self.assertEqual(len(got), 2)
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
        self.assertIn("origin2000-deskside,nodes=1,", machine)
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

    def test_the_runs_that_boot_macenet_run_without_icount(self):
        # run-qemu.py keeps the DS2502 line, which eaddr is read over, good without -icount
        for tail in ("net.pcap ${BOOT_QEMU_EXTRA-}\"", "serial_update_parameters ${BOOT_QEMU_EXTRA-}\""):
            self.assertIn(tail, self.BOOT)

    def test_the_o2_desktop_runs_use_no_icount_on_either_module(self):
        self.assertIn("drive=d0 ${BOOT_QEMU_EXTRA-}\" \\\n    python3 \"$repo/devarc/run-qemu.py\" o2", self.BOOT)
        self.assertNotIn("o2_icount", self.BOOT)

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
        self.assertIn("case $check in o2-*) stage=prom ;; esac", self.BOOT)

    def test_the_serial_and_net_checks_boot_the_o2_setup_disk_and_are_not_refused(self):
        start = self.BOOT.index("ip22_ip32_setup_for() {")
        fn = self.BOOT[start:self.BOOT.index("\n}\n", start)]
        self.assertIn("o2-desktop|o2-prom-desktop|o2-audio-install|o2-gdi-scene-8|o2-stop|o2-poweroff|o2-net|o2-serial) want=o2-setup ;;", fn)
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

    EXPORT = (
        "==== registry\nREGEDIT4\n\n[HKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Services\\maceser]\n"
        '"Start"=dword:00000001\n"Loopback"="%s"\n"Delivery"="%s"\n'
        '\n[HKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Services\\Serial]\n"Start"=dword:00000002\n==== end\n')

    def test_the_facts_hold_maceser_s_loopback_result_and_delivery_mode(self):
        check = self.toml("o2-serial")
        good = self.EXPORT % ("9600 ok 256 bad 0, 115200 ok 256 bad 0", "interrupt")
        self.assertEqual(bc.facts_problems(check, good), [])
        for mode in ("polling", "polling after the interrupt gave up"):
            slow = bc.facts_problems(check, self.EXPORT % ("9600 ok 256 bad 0, 115200 ok 256 bad 0", mode))
            self.assertEqual(len(slow), 1, mode)
            self.assertIn("Delivery", slow[0])
        bad = bc.facts_problems(check, self.EXPORT % ("9600 ok 250 bad 6, 115200 ok 256 bad 0", "interrupt"))
        self.assertEqual(len(bad), 1)
        self.assertIn("Loopback", bad[0])
        self.assertEqual(len(bc.facts_problems(check, self.EXPORT % ("9600 ok 256 bad 0, 115200 ok 256 bad 0", "unknown"))), 1)
        self.assertIn("no value 'Delivery'", bc.facts_problems(check, good.replace('"Delivery"', '"Other"'))[0])

    @staticmethod
    def event(source, event, strings, address):
        """An .Evt record laid out as NT 4.0 writes a driver's: 56 bytes, the names, the strings, the error-log packet."""
        wide = lambda items: "".join(s + "\0" for s in items).encode("utf-16-le")
        names, text = wide([source, "HOST"]), wide(strings)
        packet = struct.pack("<12I", 0, 0, 0, event, 0, 0, 0, 0, 0, 0, address, 0)
        at = 56 + len(names)
        size = at + len(text) + len(packet) + 4
        head = struct.pack("<I4sIIIIHHHHIIIIII", size, b"LfLe", 1, 0, 0, event, 1, len(strings), 0, 0, 0, at, 0, 0, len(packet), at + len(text))
        return head + names + text + packet + struct.pack("<I", size)

    def test_the_system_log_must_show_stock_serial_refusing_maceser_s_port(self):
        check = self.toml("o2-serial")
        # the records of an O2 boot with maceser installed: stock Serial's "already in use" for COM2 and the kernel's conflict with maceser
        in_use = self.event("Serial", 0xc006000b, ["", "COM2"], 0x1f398000)
        conflict = self.event("Serial", 0xc0040015, ["", "maceser", ".Translated"], 0x1f398000)
        other = self.event("Serial", 0xc0060008, [""], 0x1f390000)
        self.assertEqual(bc.events_problems(check, b"\0" * 48 + other + in_use + conflict), [])
        # stock Serial took the port: it logs neither
        self.assertEqual(len(bc.events_problems(check, b"\0" * 48 + other)), 2)
        self.assertEqual(len(bc.events_problems(check, b"")), 2)
        # a refusal of the other UART says nothing about maceser's
        [bad] = bc.events_problems(check, conflict + self.event("Serial", 0xc006000b, ["", "COM2"], 0x1f390000))
        self.assertIn("event 11", bad)

    def test_stock_serial_is_enabled_so_the_claim_is_what_stops_it(self):
        check = self.toml("o2-serial")
        export = self.EXPORT % ("9600 ok 256 bad 0, 115200 ok 256 bad 0", "interrupt")
        [bad] = bc.facts_problems(check, export.replace('Serial]\n"Start"=dword:00000002', 'Serial]\n"Start"=dword:00000004'))
        self.assertIn("Services\\Serial", bad)

    def test_the_run_drops_the_setup_disk_s_system_log_before_it_boots(self):
        start = self.BOOT.index("o2-serial) \"$here/serialtest\" pattern")
        branch = self.BOOT[start:self.BOOT.index(";;", start)]
        self.assertIn('"$here/bootcheck" unlink "$out/disk/big.img" /WINNT/system32/config/SysEvent.Evt', branch)

    def test_the_batch_writes_the_facts_again_after_the_traffic_and_the_run_reads_them(self):
        start = self.BOOT.index("o2-serial) \"$here/serialtest\" pattern")
        batch = self.BOOT[start:self.BOOT.index("bench_batch", start)]
        # the logon's run must have ended (its last line is there) before this one rewrites FACTS.TXT, and the window turns green after it
        order = [batch.index(x) for x in ("winmsd-end", "call %SystemRoot%\\FACTS.BAT", "color 2f")]
        self.assertEqual(order, sorted(order))
        b = self.branch()
        self.assertIn("|facts $out/disk/big.img", b)
        self.assertIn("--facts-disk $out/disk/big.img", b)
        self.assertLess(b.index("gate $(gate batch-done) $secs"), b.index("|facts $out/disk/big.img"))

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

    def test_script_gates_exist_in_the_check_file(self):
        serial = self.toml("origin350-serial")
        text = st.script("/o", CHECKS / "origin350-serial.toml", CHECKS / "origin350-serial.toml")
        crop = lambda g: "+".join(str(n) for n in g["crop"]) + "+" + g["sha256"]
        have = {crop(g) for k in ("screen", "proof") for g in serial.get(k, [])}
        gates = [s.split(" ")[1] for s in text.split("|") if s.startswith("gate ")]
        # the desktop and the Run box: the Setup disk keeps the Welcome box away
        self.assertEqual(len(gates), 2)
        for g in gates:
            self.assertIn(g, have)
        self.assertEqual(gates[0], crop(next(g for g in serial["screen"] if g["shot"] == "desktop")))

    def test_script_steps_run_and_type_keys_the_monitor_knows(self):
        text = st.script("/o", CHECKS / "origin350-serial.toml", CHECKS / "origin350-serial.toml")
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
                        for d, b in ((0xb2, 4800), (0x24, 57870)))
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


class Ip35NetCheckFilesTest(unittest.TestCase):
    """The net checks boot the same Setup disks as their prom-desktop and serial siblings, so they take their console size, crops and markers."""
    NET = ("origin300-net", "origin350-net", "tezro-net", "onyx350-net", "fuel-net")
    CONSOLE = (640, 480)

    def toml(self, name):
        return tomllib.loads((CHECKS / f"{name}.toml").read_text())

    def crops(self, t):
        got = {s["shot"]: (s["crop"], s["sha256"]) for s in t.get("screen", [])}
        got["begin_logon"] = (t["begin_logon"]["crop"], t["begin_logon"]["sha256"])
        return got

    def test_every_crop_lies_inside_the_640_x_480_console(self):
        for name in self.NET:
            for shot, (crop, _) in self.crops(self.toml(name)).items():
                with self.subTest(name, shot=shot):
                    x, y, w, h = crop
                    self.assertTrue(x >= 0 and y >= 0 and x + w <= self.CONSOLE[0] and y + h <= self.CONSOLE[1], crop)

    def test_the_crops_and_hashes_are_the_siblings(self):
        for name in self.NET:
            desk = self.crops(self.toml(name.replace("-net", "-prom-desktop")))
            ser = self.crops(self.toml(name.replace("-net", "-serial")))
            got = self.crops(self.toml(name))
            with self.subTest(name):
                for shot in ("logon-dialog", "desktop", "begin_logon"):
                    self.assertEqual(got[shot], desk[shot], shot)
                    self.assertEqual(got[shot], ser[shot], shot)

    def test_the_markers_are_the_siblings_in_the_guests_order(self):
        for name in self.NET:
            net = [m["re"] for m in self.toml(name)["marker"]]
            sib = [m["re"] for m in self.toml(name.replace("-net", "-prom-desktop"))["marker"]] + \
                  [m["re"] for m in self.toml(name.replace("-net", "-serial"))["marker"]]
            with self.subTest(name):
                # ioc3net and bcm570x have no sibling; ioc3net reports through DbgPrint, which the stage's PROM console does not print
                self.assertEqual([m for m in net if m not in sib and "bcm570x" not in m], [])
                self.assertEqual([m for m in net if "ioc3net:" in m or "UART clock Hz" in m], [])
                serial = [m["re"] for m in self.toml(name.replace("-net", "-serial"))["marker"]]
                driver = [m for m in net if re.match(r"(ioc[34]|usbohci)", m)]
                self.assertEqual(driver, sorted(driver, key=serial.index))

    def test_the_broadcom_net_checks_load_bcm570x_after_the_ioc4_drivers(self):
        for name in ("origin350-net", "tezro-net", "onyx350-net"):
            net = [m["re"] for m in self.toml(name)["marker"]]
            at = lambda s: [i for i, m in enumerate(net) if m.startswith(s)]
            with self.subTest(name):
                self.assertTrue(at("ioc4ser:") and at("ioc4kbd:") and at("bcm570x:"))
                self.assertLess(max(at("ioc4ser:")), min(at("ioc4kbd:")))
                self.assertLess(max(at("ioc4kbd:")), min(at("bcm570x:")))

    EXPORT = (
        "==== registry\nREGEDIT4\n\n[HKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Services\\ioc3net1\\Parameters]\n"
        '"BusType"=dword:00000005\n"BusNumber"=dword:0000000%d\n==== end\n')

    WINMSD = ("==== winmsd\nIRQ and Port Report\n" + "-" * 70 + "\nDevices                       Vector Level  Affinity\n" + "-" * 70 +
              "\nioc3net                         %3d   %3d 0x00000000\nql12160                            2     2 0x00000000\n" + "-" * 70 + "\n==== winmsd-end\n")

    def test_the_ioc3_net_checks_want_ioc3net_installed_on_bus_1(self):
        # the IOC3 is on head F, which NT sees as bus 1; NDIS maps its registers and takes its interrupt from the registry's BusNumber
        for name in ("fuel-net", "origin300-net"):
            check = self.toml(name)
            winmsd = self.WINMSD % (5, 5)
            with self.subTest(name):
                self.assertEqual(bc.facts_problems(check, self.EXPORT % 1 + winmsd), [])
                [bad] = bc.facts_problems(check, self.EXPORT % 0 + winmsd)
                self.assertIn("BusNumber", bad)

    def test_the_ioc3_net_checks_want_the_interrupt_at_the_ethernet_inta_level_5(self):
        # head F's IOC3 has Ethernet INTA on input 4, level 5; ioc3ser's SuperIO line is input 0, level 1, which no frame raises
        for name in ("fuel-net", "origin300-net"):
            check = self.toml(name)
            text = self.EXPORT % 1
            with self.subTest(name):
                self.assertEqual(bc.facts_problems(check, text + self.WINMSD % (5, 5)), [])
                [bad] = bc.facts_problems(check, text + self.WINMSD % (1, 1))
                self.assertIn("ioc3net", bad)

    def test_the_net_run_reads_the_facts_after_the_pings_and_does_not_wait_for_them(self):
        boot = (HERE / "boot").read_text()
        block = boot[boot.index('  if [ -n "$net_ip35" ]; then\n    # as origin350-net'):]
        block = block[:block.index("  serial_peer=")]
        # a facts stage would end the run at the desktop, before the pings; the Setup run's FACTS.TXT must not stand in for the run's own
        self.assertIn('proof=""', block)
        self.assertIn('"$here/bootcheck" unlink "$out/disk/big.img" /FACTS.TXT /FACTS.NEW', block)
        self.assertIn('--facts-disk $out/disk/big.img', block)

    def test_the_onyx_350_names_its_cirrus_bench_card_and_the_stage_config_size(self):
        net = [m["re"] for m in self.toml("onyx350-net")["marker"]]
        self.assertIn("PIC head 1 device 2: 1013:00b8 class 030000", net)
        self.assertIn("class 0 type 0 key 0 flags 0x0 cfg 124 id 'SGI-IP35_mp'", net)


class SetupInputsOnTheRepoTest(unittest.TestCase):
    """setup_inputs on the real answer-file directories, manifests and devarc, with a build that has the files the Setup branches hand prepare."""
    BOOT = (HERE / "boot").read_text()
    CHECKS = ["origin200-setup", "origin200-mp-setup", "rad4-setup", "origin2000-setup", "origin2000-mp2-setup", "origin300-setup", "origin300-usb-setup", "origin300-usb-up-setup", "origin300-server-setup",
              "origin200-server-setup", "origin2000-server-setup", "origin2000-mp2-server-setup", "o2-setup", "o2-16-setup", "o2-32-setup", "o2-server-setup", "indy-setup", "indigo2-setup",
              "origin350-setup", "origin350-up-setup", "origin350-audio-up-setup", "origin350-server-setup", "tezro-setup", "tezro-up-setup", "tezro-audio-up-setup", "tezro-usb-setup", "tezro-server-setup", "onyx350-setup", "onyx350-up-setup", "onyx350-audio-up-setup", "onyx350-usb-setup", "origin350-usb-setup",
              "onyx350-server-setup", "fuel-setup", "fuel-vpro-setup", "tezro-vpro-up-setup", "onyx350-vpro-up-setup", "onyx350-kona-up-setup",
              "rad4-server-setup", "origin2000-rad4km-setup", "origin2000-rad4km-server-setup", "origin2000-rad4km-mp2-setup", "origin2000-rad4km-mp2-server-setup", "origin2000-impact-setup"]
    CHECKS += ["octane-setup", "octane2-setup", "octane-vga-setup", "octane2-vga-setup", "octane-vga-mp-setup", "octane2-vga-mp-setup", "indigo2-express-setup"]
    ISO = {"indy-iso-setup": "indy-setup", "indigo2-iso-setup": "indigo2-setup", "o2-iso-setup": "o2-setup", "origin200-iso-setup": "origin200-setup", "origin2000-iso-setup": "origin2000-setup",
           "origin300-iso-setup": "origin300-setup", "fuel-iso-setup": "fuel-setup", "origin350-iso-setup": "origin350-setup", "tezro-iso-setup": "tezro-setup", "onyx350-iso-setup": "onyx350-setup",
           "origin200-mp-iso-setup": "origin200-mp-setup", "rad4-iso-setup": "rad4-setup", "origin2000-rad4km-iso-setup": "origin2000-rad4km-setup", "origin2000-mp2-iso-setup": "origin2000-mp2-setup", "origin2000-impact-iso-setup": "origin2000-impact-setup",
           "onyx2-iso-setup": "onyx2-setup", "fuel-vpro-iso-setup": "fuel-vpro-setup", "tezro-vpro-iso-setup": "tezro-vpro-up-setup", "onyx350-vpro-iso-setup": "onyx350-vpro-up-setup",
           "onyx350-kona-iso-setup": "onyx350-kona-up-setup"}
    FAMILY = {"indy-iso-setup": "ip22", "indigo2-iso-setup": "ip22", "o2-iso-setup": "ip32", "origin200-iso-setup": "ip27", "origin2000-iso-setup": "ip27",
              "origin300-iso-setup": "ip35", "fuel-iso-setup": "ip35", "origin350-iso-setup": "ip35", "tezro-iso-setup": "ip35", "onyx350-iso-setup": "ip35",
              "origin200-mp-iso-setup": "ip27", "rad4-iso-setup": "ip27", "origin2000-rad4km-iso-setup": "ip27", "origin2000-mp2-iso-setup": "ip27", "origin2000-impact-iso-setup": "ip27", "onyx2-iso-setup": "ip27",
              "fuel-vpro-iso-setup": "ip35", "tezro-vpro-iso-setup": "ip35", "onyx350-vpro-iso-setup": "ip35", "onyx350-kona-iso-setup": "ip35"}
    # a board beside the bench VGA card has no plain Setup check of its own
    CHECKS += list(ISO)

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = pathlib.Path(tmp.name)
        for sub in ("drivers", "hals", "tests"):
            (self.root / "build" / sub).mkdir(parents=True)
        for name in ("ioc3kbd.sys", "ioc4kbd.sys", "bcm570x.sys", "ioc4ser.sys", "usbohci.sys", "usbehci.sys", "ioc3ser.sys", "odsy.sys", "odsy.dll", "odsygl.dll", "kona.sys", "kona.dll", "ql12160.sys", "macekbd.sys", "rad4.sys", "rad4disp.dll", "crime.sys", "crime.dll", "newport.sys", "newport.dll", "wd33c93.sys",
                     "ioc3net.sys", "crimegl.dll", "newptgl.dll", "maceser.sys", "macenet.sys", "sccser.sys", "seeq8003.sys", "rad1.sys", "rad1.dll", "ice1724.sys", "ice1724.dll", "mgras.sys", "mgras.dll", "mgrasgl.dll", "bochsvga.sys", "gr2.sys", "gr2.dll", "gr2gl.dll", "konagl.dll", "hal2.sys", "hal2.dll", "maceaud.sys", "maceaud.dll"):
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
        names = ("iso_family", "setup_src", "setup_cd", "cd_hash", "setup_profile", "setup_default_hal", "setup_build_file", "express_files", "express_board", "impact_ucode_files", "impact_ucode", "impact_ucode_tree", "setup_inputs")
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
                        else "ip22" if check in ("indy-setup", "indy-iso-setup", "indigo2-setup", "indigo2-iso-setup", "indigo2-express-setup") else "ip27")
                hal = hashlib.sha256((self.root / "build/hals" / port).with_suffix(".dll").read_bytes()).hexdigest()
                self.assertIn(f"build:hal {hal}", lines)
                self.assertTrue(any(l.startswith("stage ") for l in lines))

    def test_an_origin_setup_keys_on_every_tool_that_makes_its_prom(self):
        tools, todo = set(), ["ip27le", "leasm"]
        while todo:
            if (t := todo.pop()) not in tools:
                tools.add(t)
                found = re.findall(r"(?m)^import (\w+)", (HERE.parent / f"pack/{t}.py").read_text())
                todo += [m for m in found if (HERE.parent / f"pack/{m}.py").exists()]
        lines = self.inputs("origin200-setup").stdout.splitlines()
        for t in sorted(tools):
            with self.subTest(t):
                self.assertTrue([l for l in lines if l.endswith(f"tools/pack/{t}.py")])

    def test_an_iso_check_keys_on_the_sgimkiso_tool_and_its_familys_answer_set_not_its_machines(self):
        for iso, plain in self.ISO.items():
            with self.subTest(iso):
                a, b = self.inputs(iso).stdout.splitlines(), self.inputs(plain).stdout.splitlines()
                family = self.FAMILY[iso]
                self.assertTrue([l for l in a if l.endswith("tools/sgimkiso/src/lib.rs")])
                self.assertFalse([l for l in b if l.endswith("tools/sgimkiso/src/lib.rs")])
                self.assertTrue([l for l in a if f"{family}/family/manifest.toml" in l])
                self.assertFalse([l for l in a if re.search(rf"{family}/setup[^ ]*/manifest.toml", l)])
                self.assertFalse([l for l in b if f"{family}/family/" in l])

    def test_the_iso_checks_of_one_family_share_its_answer_set_and_differ_by_machine(self):
        keys = {iso: self.inputs(iso).stdout for iso in self.ISO}
        for iso, family in self.FAMILY.items():
            for other, fam2 in self.FAMILY.items():
                if iso < other and family == fam2:
                    with self.subTest((iso, other)):
                        self.assertNotEqual(keys[iso], keys[other])
                        pick = lambda k: [l for l in k.splitlines() if f"{family}/family/" in l]
                        self.assertEqual(pick(keys[iso]), pick(keys[other]))

    def test_an_iso_check_expects_what_its_plain_check_expects(self):
        # the family's HAL has a name of its own, which the loader's line shows
        def keep(name):
            t = {k: v for k, v in tomllib.loads((CHECKS / f"{name}.toml").read_text()).items() if k not in ("name", "about", "run")}
            # the family CD's computer name and kernel come from the firmware's identifier, and its facts add the display and the identifier it reports
            # and its Setup installs the machine's Ethernet adapter, which the plain answer sets do not all do
            t["marker"] = [m for m in t.get("marker", []) if "Setup is loading files" not in m["re"] and "System Processor" not in m["re"] and m["re"] != "bcm570x: up"]
            t.pop("fact", None)
            # the plain Origin 2000 and two-processor checks draw on the bench's OEM bochsvga at 800 x 600; the family CD has none, so its screens' crops and hashes are the Origin 200's.
            # The family's answer file asks the RAD4 for 800 x 600 where the plain RAD4 check's asks 1280 x 1024
            if name in ("origin2000-iso-setup", "origin2000-setup", "origin2000-mp2-iso-setup", "origin2000-mp2-setup", "origin200-mp-iso-setup", "origin200-mp-setup", "rad4-iso-setup", "rad4-setup", "origin2000-rad4km-iso-setup", "origin2000-rad4km-setup"):
                strip = lambda e: {x: y for x, y in e.items() if x not in ("crop", "sha256")}
                t = {k: [strip(e) for e in v] if isinstance(v, list) and v and isinstance(v[0], dict) else strip(v) if isinstance(v, dict) else v for k, v in t.items()}
            # the Onyx2's plain answer file logs on by itself; the family's has Setup's keys pressed
            if name in ("onyx2-iso-setup", "onyx2-setup"):
                t = {k: v for k, v in t.items() if k not in ("install", "screen", "begin_logon")}
            return t
        for iso, plain in self.ISO.items():
            self.assertEqual(keep(iso), keep(plain), iso)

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

    def cut_ucode(self, skip=None):
        """What `irixfw MEDIA OUT` leaves for an IMPACT board, as synthetic files."""
        out = self.root / "irixfw-out"
        shutil.rmtree(out, ignore_errors=True)
        ucode = out / "$$/System32/ucode"
        (ucode / "MGRAS").mkdir(parents=True)
        for n in ("ge11.bin", "ge11_revB.bin", "ge11_revB_HQ4.bin", "hq3.bin", "hq3_revB.bin", "hq3_revB_HQ4.bin", "MGRAS/hq3.u", "MGRAS/hq3_revB.u", "MGRAS/hq3_revB_HQ4.u", "gevers.bin", "gltable.bin", "buzz_ucode.bin"):
            if n != skip:
                (ucode / n).write_bytes(n.encode())
        return out

    def test_the_impact_setup_key_hashes_the_users_microcode_only_when_it_is_staged(self):
        for check in ("octane-setup", "origin2000-impact-setup"):
            plain = self.inputs(check).stdout
            self.assertFalse(any("gevers.bin" in l for l in plain.splitlines()), check)
            staged = self.inputs(check, IMPACT_UCODE=str(self.cut_ucode()))
            self.assertEqual(staged.returncode, 0, staged.stderr)
            self.assertIn(f"user {hashlib.sha256(b'MGRAS/hq3_revB_HQ4.u').hexdigest()}  MGRAS/hq3_revB_HQ4.u", staged.stdout.splitlines())
            self.assertIn(f"user {hashlib.sha256(b'gltable.bin').hexdigest()}  gltable.bin", staged.stdout.splitlines())
            self.assertFalse(any("buzz_ucode" in l for l in staged.stdout.splitlines()), "only the IMPACT files are kept")
            (self.root / "irixfw-out/$$/System32/ucode/ge11.bin").write_bytes(b"another release")
            self.assertNotEqual(self.inputs(check, IMPACT_UCODE=str(self.root / "irixfw-out")).stdout, staged.stdout)
        self.assertEqual(self.inputs("octane2-setup", IMPACT_UCODE=str(self.cut_ucode())).stdout, self.inputs("octane2-setup").stdout, "no other check stages it")

    def test_a_missing_microcode_file_refuses_the_impact_setup_run(self):
        for n in ("gevers.bin", "ge11_revB.bin", "MGRAS/hq3.u"):
            r = self.inputs("octane-setup", IMPACT_UCODE=str(self.cut_ucode(skip=n)))
            self.assertNotEqual(r.returncode, 0, n)
            self.assertIn(f"no $$/System32/ucode/{n}", r.stderr)

    def test_the_staged_tree_holds_the_impact_files_under_the_system_directory(self):
        out = self.root / "run"
        out.mkdir()
        fn = self.funcs + 'impact_ucode_tree "$1" "$2"'
        run = lambda check, **env: subprocess.run(["bash", "-c", fn, "x", check, str(out)], env={**os.environ, **env}, capture_output=True, text=True)
        self.assertEqual(run("octane-setup").stdout, "", "unset: nothing is staged")
        r = run("octane-setup", IMPACT_UCODE=str(self.cut_ucode()))
        self.assertEqual((r.returncode, r.stdout.strip()), (0, f"{out}/ucode-tree"), r.stderr)
        names = sorted(str(p.relative_to(out / "ucode-tree/$$/System32/ucode")) for p in (out / "ucode-tree").rglob("*") if p.is_file())
        self.assertEqual(names, sorted(["ge11.bin", "ge11_revB.bin", "ge11_revB_HQ4.bin", "hq3.bin", "hq3_revB.bin", "hq3_revB_HQ4.bin", "MGRAS/hq3.u", "MGRAS/hq3_revB.u", "MGRAS/hq3_revB_HQ4.u", "gevers.bin", "gltable.bin"]))
        self.assertEqual(run("octane2-setup", IMPACT_UCODE=str(self.cut_ucode())).stdout, "")

    def test_the_setup_run_hands_prepare_the_staged_tree_and_checks_it_on_the_kept_disk(self):
        boot = (HERE / "boot").read_text()
        self.assertIn('ucode_tree=$(impact_ucode_tree $check "$out") || exit 2', boot)
        self.assertIn('HAL=$hal SETUP=$oemset OEM_TREE_LS=$ucode_tree "$repo/tools/ntsetup/prepare"', boot)
        self.assertIn('[ -z "$ucode_tree" ] || ctr sh /src/tools/ntsetup/checkucode /o/media/disk.raw /o/ucode-tree || exit 1', boot)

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


class MachineNameTest(unittest.TestCase):
    def test_nothing_passes_qemus_removed_topology_option(self):
        repo = HERE.parent.parent
        for p in [HERE / "boot", HERE / "ostype-prom", *CHECKS.glob("*.toml"), repo / "tools/release/release.toml", repo / "devarc/run-qemu.py"]:
            self.assertNotIn("topology=", p.read_text(), p)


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
        o2k = "origin2000-deskside,nodes=%d,baseio-preset=io6g"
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
                self.assertIn("-device cirrus-vga,bus=head-e.0,addr=2,romfile= -device usb-kbd -device usb-mouse", p["card"])
        self.assertEqual(self.profile("origin300-setup")["nfeatures"], "")

    def test_the_origin_300_usb_setup_has_no_ioc3_card_and_the_cirrus_card_in_the_second_slot(self):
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
        self.assertEqual((o2["machine"], o2["stage"], o2["extra"]), ("o2", "o2prom", ""))
        for part in (o2["isp"], o2["scsi"]):
            self.assertIn(part.replace("-drive if=none,id=d0,format=raw ", "").replace("-device scsi-cd,", "").replace("-device scsi-hd,", ""), self.BOOT)
        self.assertEqual(self.profile("o2-setup", BOOT_QEMU_EXTRA="")["extra"], "")
        indy = self.profile("indy-setup")
        self.assertEqual((indy["machine"], indy["stage"]), ("indy_ip24", "ip22,chain,newport"))
        indigo2 = self.profile("indigo2-setup")
        self.assertEqual((indigo2["machine"], indigo2["nfeatures"], indigo2["stage"]), ("indigo2_ip22", ",newport,indigo2", "ip22,chain,newport,indigo2"))
        express = self.profile("indigo2-express-setup")
        self.assertEqual((express["machine"], express["nfeatures"], express["stage"]), ("indigo2_ip22", ",gr2,indigo2", "ip22,gr2,indigo2"))
        self.assertIn('FEATURES="$nfeatures" sh /src/devarc/build.sh ip22chain', self.BOOT)
        self.assertIn("DEVARC_IRIS_MACHINE=$machine", self.BOOT)

    def test_the_origin_branch_takes_its_machine_from_the_profile(self):
        self.assertIn('eval "$(setup_profile $check)"', self.BOOT)


class IndyIrisRunWiringTest(unittest.TestCase):
    """The Indy and Indigo2 branches of boot that start iris: SCC channel A's host peer and the Express board's files."""
    BOOT = (HERE / "boot").read_text()

    def express_files(self, **env):
        fn = re.search(r"^express_files\(\) \{\n.*?^\}\n", self.BOOT, re.S | re.M).group(0)
        base = {**{k: v for k, v in os.environ.items() if k != "EXPRESS_FILES"}, "SHOJI_BENCH": "/nonexistent"}  # the host's real bench has the files
        return subprocess.run(["bash", "-c", fn + 'express_files indigo2-express-desktop && printenv EXPRESS_FILES'], env={**base, **env}, capture_output=True, text=True)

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

    def test_the_indigo2_le_prom_desktop_boots_indigo2_setups_disk_from_the_one_image_flash_of_the_rev_e_image(self):
        self.assertRegex(self.BOOT, r'indigo2-le-prom-desktop\) port=ip22 features=",newport,indigo2" iris_machine=indigo2_ip22 ;;')
        for needle in ('"${IP22PROM_PAYLOAD:?', "ip22dual.py\" le-env --board indigo2) FEATURES=dual-image sh /src/ip22/prom/build.sh --order le /o/prom",
                       '"$repo/tools/pack/ip22dual.py" image --board indigo2 "$IP22PROM_PAYLOAD" "$out/prom/ip24prom-le.elf" "$out/devarc-chain/layer-ip22.bin" "$out/unpack/ip24unpack.elf" "$out/devarc/flash-ip22.bin"',
                       '"$repo/tools/pack/ip22dual.py" check --board indigo2 "$out/devarc/flash-ip22.bin" "$IP22PROM_PAYLOAD"'):
            self.assertIn(needle, self.BOOT)
        self.assertNotIn("ip22/prom/tools/mkflash.py", self.BOOT)
        stock = tomllib.loads((HERE / "checks" / "indigo2-prom-desktop.toml").read_text())
        le = tomllib.loads((HERE / "checks" / "indigo2-le-prom-desktop.toml").read_text())
        self.assertEqual((le["screen"], le["fact"]), (stock["screen"], stock["fact"]), "the same desktop as the stock route")
        self.assertTrue(any("Indigo2, little-endian" in m["re"] for m in le["marker"]))
        self.assertTrue(any("93CS56 settings table valid" in m["re"] for m in le["marker"]))

    def test_the_indigo2_switch_checks_are_the_le_prom_checks_machine_with_a_seeded_93cs56_the_nt_boot_program_and_the_irix_image(self):
        for needle in ("indigo2-os-type) check=indigo2-le-prom-desktop; ip22_switch=os-type ;;", "indigo2-return) check=indigo2-le-prom-desktop; ip22_switch=return; ostype_log=1 ;;",
                       '"$here/bootcheck" indigo2-eeprom-seed "$out/nveeprom-seed.bin" --os-type nt', "export DEVARC_NVEEPROM_SEED=$out/nveeprom-seed.bin",
                       'ip22_nt_disk indigo2', "export DEVARC_IRIX_DISK=$out/nt.img DEVARC_EEROM_WORD0=0x7fff", 'irix_image "${check%%-*}"'):
            self.assertIn(needle, self.BOOT)
        self.assertNotIn("hook", re.sub(r"test[- ]hooks", "", self.BOOT))
        nt_disk = re.search(r"^ip22_nt_disk\(\) \{\n.*?^\}\n", self.BOOT, re.S | re.M).group(0)
        self.assertIn('FEATURES="$1" sh /src/chainload/ip22/build.sh /o/nt', nt_disk)
        self.assertIn('vhdisk" build "$out/nt.img"', nt_disk)
        os_type = tomllib.loads((HERE / "checks" / "indigo2-os-type.toml").read_text())
        ret = tomllib.loads((HERE / "checks" / "indigo2-return.toml").read_text())
        res = [m["re"] for m in os_type["marker"]]
        self.assertTrue(any('os_type is "nt" and this machine started in IRIX mode' in r for r in res))
        self.assertTrue(any("CPU-config EEPROM word 0 0xfbff" in r for r in res))
        self.assertTrue(any("Indigo2, little-endian" in r for r in res))
        res = [m["re"] for m in ret["marker"]]
        self.assertTrue(any('os_type is "irix" and this machine started in Windows NT mode' in r for r in res))
        self.assertTrue(any("login:" in r for r in res))
        self.assertTrue(any(b["name"] == "ostype" for b in ret["blob"]))

    def test_the_ip22_return_checks_fail_on_a_kernel_alert_on_the_console(self):
        line = 'ALERT: Filesystem "/": XFS internal error xfs_itobp at line 458'
        for name in ("indy-return", "indigo2-return"):
            absent = tomllib.loads((HERE / "checks" / f"{name}.toml").read_text()).get("absent", [])
            for text in (line, "PANIC: KERNEL FAULT"):
                self.assertTrue(any(re.search(a["re"], text) for a in absent), (name, text))

    def test_the_var_checks_set_a_variable_that_fits_sgis_table_and_one_that_does_not_then_power_cycle_on_the_table_the_run_left(self):
        for needle in ("indy-var) check=indy-le-prom-desktop; ip22_switch=var; ostype_log=1 ;;", "indigo2-var) check=indigo2-le-prom-desktop; ip22_switch=var; ostype_log=1 ;;",
                       "var OSLOADFILENAME nt-wrong >>D:\\OSTYPE.LOG & D:\\os_type.exe var AutoLoad No /y", "DEVARC_STATE_OUT=$out/state",
                       "seed_env=DEVARC_NVEEPROM_SEED", 'env "$seed_env=$out/state/', 'echo "== power cycle ==" >>"$out/serial.log"',
                       '"$here/bootcheck" ip22-table "$seed" "$final" --board $board --set 178=N', "--failed table"):
            self.assertIn(needle, self.BOOT)
        for board in ("indy", "indigo2"):
            check = tomllib.loads((HERE / "checks" / f"{board}-var.toml").read_text())
            res = [m["re"] for m in check["marker"]]
            self.assertEqual([r for r in res if "halted" in r], ["AutoLoad is off: halted"] * 2)
            self.assertLess(res.index("== power cycle =="), len(res) - 1 - res[::-1].index("AutoLoad is off: halted"), "the second halt follows the power cycle")
            self.assertTrue(any("restored from the NT block" in r for r in res) and any("seeded from the volume-header disk" in r for r in res))

    def test_the_rom_checks_start_the_indy_checks_from_devarcs_flash(self):
        for needle in ("indy-rom-desktop) ip22_rom=1 check=indy-le-prom-desktop toml=indy-le-prom-desktop ;;", "ip22_rom=1 check=indy-iso-setup toml=indy-blank-iso-setup;",
                       "sh /src/devarc/build.sh ip22rom /o/devarc", "export DEVARC_LE_FLASH=$out/devarc/flash-ip22rom.bin"):
            self.assertIn(needle, self.BOOT)

    def test_the_ip22_return_checks_run_os_type_without_the_stage_page_the_origin_300_uses(self):
        self.assertIn('elif [ -n "$ip22_switch" ]; then ostype_batch "$out/BENCH.BAT" \'irix /y\'', self.BOOT)

    def test_the_indigo2_serial_check_runs_the_indy_serial_steps_on_the_indigo2_disk(self):
        self.assertIn('indy-serial|indigo2-serial) "$here/serialtest" pattern', self.BOOT)
        self.assertIn("if [ $check = indy-serial ] || [ $check = indigo2-serial ]; then", self.BOOT)
        self.assertRegex(self.BOOT, r'indigo2-desktop\|indigo2-prom-desktop\|indigo2-net\|indigo2-serial\|indigo2-restart\|indigo2-poweroff\|indigo2-gdi\|indigo2-gl-scene\|indigo2-stop\|indigo2-scsi2-disk\) port=ip22 features=",newport,indigo2" iris_machine=indigo2_ip22')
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
        self.assertIn('display=newport gr2_trace= express_dir=\n', self.BOOT)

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

    def test_without_a_proof_bench_unset_express_files_are_refused_not_looked_up_in_a_fixed_directory(self):
        r = subprocess.run(["bash", "-c", re.search(r"^express_files\(\) \{\n.*?^\}\n", self.BOOT, re.S | re.M).group(0) + "express_files indigo2-express-desktop"],
                           env={k: v for k, v in os.environ.items() if k not in ("EXPRESS_FILES", "SHOJI_BENCH")}, capture_output=True, text=True)
        self.assertEqual(r.returncode, 2)
        self.assertIn("EXPRESS_FILES names the directory", r.stderr)
        self.assertNotIn("nvme", self.BOOT)

    def test_unset_express_files_default_to_the_proof_benchs_copy_and_an_empty_one_is_refused(self):
        with tempfile.TemporaryDirectory() as bench:
            vh = pathlib.Path(bench, "ip22", "express-files")
            vh.mkdir(parents=True)
            self.assertEqual(self.express_files(SHOJI_BENCH=bench).returncode, 2)
            for n in ("gr2hq2", "gr2ge7", "gr2t60"):
                (vh / n).write_bytes(b"x")
            r = self.express_files(SHOJI_BENCH=bench)
            self.assertEqual(r.returncode, 2)
            self.assertIn("gr2t72 is missing", r.stderr)
            (vh / "gr2t72").write_bytes(b"x")
            r = self.express_files(SHOJI_BENCH=bench)
            self.assertEqual((r.returncode, r.stdout.strip()), (0, str(vh)))
            with tempfile.TemporaryDirectory() as other:
                self.assertEqual(self.express_files(SHOJI_BENCH=bench, EXPRESS_FILES=other).returncode, 2)
            self.assertEqual(self.express_files(SHOJI_BENCH=bench, EXPRESS_FILES="").returncode, 2)

    def test_the_kernel_pair_check_reads_the_benchs_kernel_pair_whatever_the_env_file_names(self):
        arm = re.search(r"^indigo2-express-gdi-kernel\) check=.*?;;\n", self.BOOT, re.S | re.M).group(0)
        script = 'case indigo2-express-gdi-kernel in\n' + arm + 'esac; printenv EXPRESS_FILES'
        for env, want in (({}, "/bench/ip22/express-files-kernel"), ({"EXPRESS_KERNEL_FILES": "/other"}, "/other")):
            base = {"PATH": os.environ["PATH"], "SHOJI_BENCH": "/bench", "EXPRESS_FILES": "/bench/ip22/express-files"}
            r = subprocess.run(["bash", "-c", script], env={**base, **env}, capture_output=True, text=True)
            self.assertEqual(r.stdout.strip(), want, r.stderr)

    def test_the_express_desktop_boots_the_express_setup_disk_on_iris_with_the_xz_board(self):
        self.assertIn("indigo2-express-desktop|indigo2-express-gdi|indigo2-express-gl-scene|indigo2-express-stop|indigo2-express-poweroff) want=indigo2-express-setup ;;", self.BOOT)
        self.assertRegex(self.BOOT, r"(?m)^indigo2-express-desktop\|indigo2-express-gdi\|indigo2-express-gl-scene\|indigo2-express-stop\|indigo2-express-poweroff\) port=ip22 features=\",gr2,indigo2\" iris_machine=indigo2_ip22 express=1")
        self.assertIn('[ -z "${express:-}" ] || { DEVARC_GRAPHICS=$(express_board) || exit 2; export DEVARC_GRAPHICS; }', self.BOOT)
        self.assertIn("    DEVARC_GRAPHICS=$(express_board) || exit 2; export DEVARC_GRAPHICS\n", self.BOOT)
        self.assertIn("indigo2-express*) nfeatures=\",gr2,indigo2\"", self.BOOT)
        self.assertIn('checkdisplay /o/media/disk.raw $display', self.BOOT)
        for name in ("indigo2-express-setup", "indigo2-express-desktop", "indigo2-express-gdi", "indigo2-express-gdi-kernel", "indigo2-express-gl-scene", "indigo2-express-stop", "indigo2-express-poweroff"):
            self.assertTrue((HERE / "checks" / f"{name}.toml").is_file())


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
        self.assertIn("^NUMBER_OF_PROCESSORS=2$", [f.get("re") for f in check["fact"]])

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
        p = self.run_bootcheck("proof", str(self.CHECK), "/o/shot", "--disk", "/o/disk.raw")
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertIn("facts /o/disk.raw", p.stdout)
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
        self.assertIn("origin200-mp-desktop|origin200-mp-prom-desktop|origin200-mp-le-prom-desktop) want=origin200-mp-setup ;;", self.BOOT)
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
    FUNCS = boot_funcs("iso_family", "setup_src", "ip27_setup_for")
    # check -> the Setup check it boots; every other Origin 200, 2000 and Onyx2 check is refused. os-type, dump and profile are origin200-desktop under boot's rewrite; origin200-reflash needs no disk and exits before ip27_setup_for
    MAPPED = {
        "origin200-desktop": "rad4-setup", "origin200-prom-desktop": "rad4-setup", "origin200-gdi-scene": "rad4-setup", "origin200-rad4-modes": "rad4-setup", "origin200-stop": "rad4-setup",
        "origin200-mp-desktop": "origin200-mp-setup", "origin200-mp-prom-desktop": "origin200-mp-setup",
        "onyx2-desktop": "origin2000-setup", "onyx2-prom-desktop": "origin2000-setup", "onyx2-mp-desktop": "origin2000-mp2-setup",
        "onyx2-kona-desktop": "onyx2-setup", "onyx2-kona-gdi-scene": "onyx2-setup", "onyx2-kona-gl-scene": "onyx2-setup", "onyx2-kona-stop": "onyx2-setup",
        "onyx2-server-desktop": "onyx2-server-setup",
        "origin200-server-desktop": "rad4-server-setup",
        "origin2000-desktop": "origin2000-rad4km-setup", "origin2000-prom-desktop": "origin2000-rad4km-setup", "origin2000-rad4-gdi-scene": "origin2000-rad4km-setup", "origin2000-rad4-modes": "origin2000-rad4km-setup", "origin2000-rad4-stop": "origin2000-rad4km-setup",
        "origin2000-server-desktop": "origin2000-rad4km-server-setup",
        "origin2000-mp2-desktop": "origin2000-rad4km-mp2-setup", "origin2000-mp2-prom-desktop": "origin2000-rad4km-mp2-setup", "origin2000-mp4-desktop": "origin2000-rad4km-mp2-setup",
        "origin2000-mp4-server-desktop": "origin2000-rad4km-mp2-server-setup",
        "origin2000-3node-server-desktop": "origin2000-rad4km-mp2-server-setup", "origin2000-4node-server-desktop": "origin2000-rad4km-mp2-server-setup",
        "origin2000-impact-desktop": "origin2000-impact-setup", "origin2000-impact-gdi-scene": "origin2000-impact-setup",
        "origin2000-impact-gl-scene": "origin2000-impact-setup", "origin2000-impact-stop": "origin2000-impact-setup", "origin2000-impact-stop-cut": "origin2000-impact-setup",
        "origin200-net": "origin200-setup", "origin200-serial": "origin200-setup", "origin200-audio-install": "origin200-setup",
        "origin2000-net": "origin2000-setup", "origin2000-serial": "origin2000-setup", "origin2000-mp2-net": "origin2000-mp2-setup", "origin2000-audio-install": "origin2000-rad4km-setup",
        "onyx2-net": "origin2000-setup", "onyx2-serial": "origin2000-setup", "onyx2-audio-install": "origin2000-setup",
        "origin200-le-prom-desktop": "rad4-setup", "origin200-mp-le-prom-desktop": "origin200-mp-setup", "origin2000-le-prom-desktop": "origin2000-rad4km-setup",
        "origin2000-mp2-le-prom-desktop": "origin2000-rad4km-mp2-setup", "onyx2-le-prom-desktop": "origin2000-setup",
    }
    REWRITTEN = ("origin200-os-type", "origin200-return", "origin2000-return", "onyx2-return", "origin200-clock", "origin200-dump", "origin200-mp-dump", "origin200-profile", "origin200-mp-profile", "origin200-reflash",
                 "origin2000-dump", "origin2000-mp2-dump", "origin2000-profile", "origin200-prom-setup-desktop", "origin200-ntfs-dump", "origin2000-ntfs-dump")

    def names(self):
        out = set()
        for f in CHECKS.glob("*.toml"):
            n = f.stem
            if re.match(r"(origin200|origin2000|onyx2)-", n) and not n.endswith("-setup") and n not in self.REWRITTEN and not n.endswith("-address-override"):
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

    def test_audio_cd_plays_on_the_disk_the_family_cd_installed(self):
        for check, setup in (("origin200-audio", "origin200-iso-setup"), ("origin2000-audio", "origin2000-iso-setup")):
            with self.subTest(check), unittest.mock.patch.dict(os.environ, AUDIO_CD="1"):
                r = self.run_for(check, checks=[setup], repo=HERE.parents[1])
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
        for check, maker in (("origin200-audio", "origin200-audio-install"), ("origin2000-audio", "origin2000-audio-install"), ("origin2000-audio-bus1", "origin2000-audio-install"),
                              ("onyx2-audio", "onyx2-audio-install")):
            with self.subTest(check):
                r = self.run_for(check)
                self.assertEqual(r.returncode, 2)
                self.assertIn(f"run {maker}, then INSTALL_DISK=", r.stderr)

    AUDIO = ("origin200-audio", "origin2000-audio", "origin2000-audio-bus1", "onyx2-audio")

    def test_a_driver_that_runs_a_check_files_run_line_starts_each_audio_check_through_audiochain(self):
        # a bare `boot` of these exits 2 with no guest: the disk is the one their install check left (audiochain runs it first)
        for check in sorted(self.names()):
            run = tomllib.loads((CHECKS / f"{check}.toml").read_text())["run"].split("#")[0].strip()
            with self.subTest(check):
                if check in self.AUDIO:
                    self.assertEqual(run, f"tools/bootcheck/audiochain {check}")
                else:
                    self.assertTrue(run.endswith(f"tools/bootcheck/boot {check}"), run)

    def test_audiochain_takes_every_check_whose_boot_refuses_without_an_install_disk(self):
        refused = {c for c in self.names() if tomllib.loads((CHECKS / f"{c}.toml").read_text())["about"].startswith("Refused by tools/bootcheck/boot unless INSTALL_DISK")}
        self.assertEqual(refused, set(self.AUDIO))

    def test_an_audio_check_boots_only_an_install_disk_with_its_provenance(self):
        for check in ("origin200-audio", "origin2000-audio", "origin2000-audio-bus1", "onyx2-audio"):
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


class SetupDiskCacheTest(unittest.TestCase):
    """setup_disk run on its own, with Setup stubbed: a new key's disk replaces the check's older ones and the copy is made under the lock."""
    FUNCS = boot_funcs("setup_prune", "setup_disk")

    def run_setup_disk(self, root, work, dest, status=0):
        here = work / "here"
        (here / "checks").mkdir(parents=True, exist_ok=True)
        (here / "checks/rad4-setup.toml").write_text("")
        (here / "boot").write_text('#!/bin/bash\nmkdir -p "$WORK/boot/$1/media"; echo setup >"$WORK/boot/$1/media/disk.raw"\n' f"exit {status}\n")
        (here / "boot").chmod(0o755)
        pre = (f'set -u\nrepo={HERE.parent.parent} here={here} WORK={work} SETUP_DISKS={root}\nexport WORK\n'
               'setup_inputs() { echo "inputs for $1"; }\nsetup_emulator() { :; }\nsetup_profile() { :; }\n'
               'setup_inspect() { mkdir -p "$2"; echo \'{"assertions": 1, "failed": 0}\' >"$2/checkinstall.json"; }\n')
        return subprocess.run(["bash", "-c", pre + self.FUNCS + f'setup_disk rad4-setup /h.dll {dest}\n'], capture_output=True, text=True)

    def test_a_new_key_removes_its_variants_older_disks_and_nothing_else(self):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            root = d / "setup-disks"
            same = 'created = "2026-12-01T00:00:00Z"\ninputs = """inputs for rad4-setup\n"""\n'
            dump = 'created = "2026-12-01T00:00:00Z"\ninputs = """inputs for rad4-setup\ncrashdump  tools/ntsetup/bench/dumpon.inf\n"""\n'
            keep = {"rad4-server-setup-0123456789abcdef": same, "rad4-setup-notes": same, "rad4-setup-1111111111111111": dump}
            gone = {"rad4-setup-0123456789abcdef": same, "rad4-setup-fedcba9876543210.replaced-1700000000-42": None}
            for name, prov in {**keep, **gone}.items():
                (root / name).mkdir(parents=True)
                (root / name / "disk.raw").write_text("old")
                if prov:
                    (root / name / "provenance.toml").write_text(prov)
                else:
                    os.utime(root / name, (86400, 86400))  # an unrecorded disk is dated by its directory
            r = self.run_setup_disk(root, d, d / "out/disk")
            self.assertEqual(r.returncode, 0, r.stderr)
            new = [p.name for p in root.iterdir() if p.name.startswith("rad4-setup-") and p.name not in keep]
            self.assertEqual(len(new), 1, new)
            self.assertEqual(sorted(p.name for p in root.iterdir() if not p.name.startswith(".")), sorted([*keep, *new]))
            self.assertEqual((d / "out/disk/big.img").read_text(), "setup\n")
            self.assertTrue((d / "out/disk/provenance.toml").is_file())

    def test_a_passed_setup_run_drops_its_media_and_build_and_a_failed_one_keeps_them(self):
        for status in (0, 1):
            with self.subTest(status=status), tempfile.TemporaryDirectory() as d:
                d = pathlib.Path(d)
                out = d / "boot/rad4-setup"
                (out / "devarc/target").mkdir(parents=True)
                (out / "serial.log").write_text("log")
                r = self.run_setup_disk(d / "setup-disks", d, d / "out/disk", status)
                self.assertEqual(r.returncode, status, r.stderr)
                self.assertEqual([(out / p).exists() for p in ("media", "devarc/target", "serial.log")], [status == 1, status == 1, True])

    def test_a_run_in_place_prunes_unless_its_disk_still_has_a_reader(self):
        # the Origin, O2 and Indy Setup branches, each past its last assertion
        self.assertEqual((HERE / "boot").read_text().count('  setup_prune "$out"\n  exit'), 3)
        for reader in ("", "SETUP_INNER", "RELEASE_DISK"):
            with self.subTest(reader), tempfile.TemporaryDirectory() as d:
                (pathlib.Path(d) / "media").mkdir()
                env = {"PATH": "/usr/bin:/bin", **({reader: "1"} if reader else {})}
                subprocess.run(["bash", "-c", "set -eu\n" + boot_funcs("setup_prune") + f"setup_prune {d}\n"], env=env, check=True)
                self.assertEqual((pathlib.Path(d) / "media").exists(), bool(reader))

    def start_setup_disk(self, work, root, tag, dest):
        """setup_disk of rad4-setup whose inputs say TAG (so TAG is its key) and whose stubbed Setup waits for work/go-TAG."""
        here = work / "here"
        (here / "checks").mkdir(parents=True, exist_ok=True)
        (here / "checks/rad4-setup.toml").write_text("")
        (here / "boot").write_text('#!/bin/bash\necho "$TAG" >>"$GATE/built"\n: >"$GATE/started-$TAG"\n'
                                   'while [ ! -e "$GATE/go-$TAG" ]; do sleep 0.05; done\n'
                                   'mkdir -p "$WORK/boot/$1/media"; echo "setup $TAG" >"$WORK/boot/$1/media/disk.raw"\n')
        (here / "boot").chmod(0o755)
        pre = (f'set -u\nrepo={HERE.parent.parent} here={here} WORK={work} SETUP_DISKS={root}\nexport WORK\n'
               'setup_inputs() { echo "inputs for $1 $TAG"; }\nsetup_emulator() { :; }\nsetup_profile() { :; }\n'
               'setup_inspect() { mkdir -p "$2"; echo \'{"assertions": 1, "failed": 0}\' >"$2/checkinstall.json"; }\n')
        env = {**os.environ, "TAG": tag, "GATE": str(work / "gate")}
        return subprocess.Popen(["bash", "-c", pre + self.FUNCS + f'setup_disk rad4-setup /h.dll {dest}\n'], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

    def wait_for(self, path, secs=10):
        end = time.monotonic() + secs
        while not path.exists() and time.monotonic() < end:
            time.sleep(0.05)
        return path.exists()

    def test_a_kept_disk_does_not_wait_for_another_keys_build_and_two_builds_do_not_share_the_work_dir(self):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            root, gate = d / "setup-disks", d / "gate"
            gate.mkdir()
            (gate / "go-a").write_text("")
            procs = []

            def start(tag, dest):
                procs.append(self.start_setup_disk(d, root, tag, d / dest))

            try:
                start("a", "out-a")  # key a is kept
                procs[0].communicate(timeout=30)
                start("b", "out-b")  # key b, say the crash-dump variant, is building
                self.assertTrue(self.wait_for(gate / "started-b"), "key b never started building")
                start("a", "out-a2")
                start("b", "out-b2")
                start("c", "out-c")
                p = procs[2]
                try:
                    out, err = p.communicate(timeout=10)
                except subprocess.TimeoutExpired:
                    self.fail("a kept disk waited behind another key's Setup build")
                self.assertEqual(p.returncode, 0, err)
                self.assertEqual((d / "out-a2" / "big.img").read_text(), "setup a\n")
                time.sleep(1)
                # b's second asker waits for b's disk and c's build waits for b's: one Setup at a time writes the check's work directory
                self.assertFalse((gate / "started-c").exists(), "two Setup builds of one check ran at once")
                (gate / "go-b").write_text("")
                (gate / "go-c").write_text("")
                for p in (procs[1], procs[3], procs[4]):
                    out, err = p.communicate(timeout=30)
                    self.assertEqual(p.returncode, 0, err)
            finally:
                for tag in "abc":  # let any stubbed Setup finish, so a failed assertion leaves nothing running
                    (gate / f"go-{tag}").write_text("")
                for p in procs:
                    p.communicate(timeout=30)
            self.assertEqual(sorted((gate / "built").read_text().split()), ["a", "b", "c"])
            for out, tag in (("out-b", "b"), ("out-b2", "b"), ("out-c", "c")):
                self.assertEqual((d / out / "big.img").read_text(), f"setup {tag}\n")

    def test_a_check_waiting_for_a_keys_setup_disk_says_so_once_and_says_when_it_has_the_lock(self):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            root, gate = d / "setup-disks", d / "gate"
            gate.mkdir()
            builder = self.start_setup_disk(d, root, "b", d / "out-b")
            waiter = None
            try:
                self.assertTrue(self.wait_for(gate / "started-b"), "key b never started building")
                waiter = self.start_setup_disk(d, root, "b", d / "out-b2")
                seen = ""
                end = time.monotonic() + 10
                while "waiting" not in seen and time.monotonic() < end:
                    if select.select([waiter.stderr], [], [], 0.1)[0]:
                        seen += os.read(waiter.stderr.fileno(), 4096).decode()
                self.assertFalse((gate / "go-b").exists())
                self.assertRegex(seen, r"boot: waiting for the rad4-setup Setup disk for key [0-9a-f]{16}, held by another job")
                time.sleep(0.5)
                (gate / "go-b").write_text("")
                err = seen + waiter.communicate(timeout=30)[1]
                self.assertEqual(waiter.returncode, 0, err)
                self.assertEqual(err.count("waiting for the rad4-setup Setup disk"), 1, err)
                self.assertRegex(err, r"boot: got the rad4-setup Setup disk lock for key [0-9a-f]{16} after \d+s")
                self.assertNotIn("waiting", builder.communicate(timeout=30)[1])
            finally:
                (gate / "go-b").write_text("")
                for p in (builder, waiter):
                    if p:
                        p.communicate(timeout=30)

    def test_a_check_that_gets_the_lock_at_once_says_nothing_of_waiting(self):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "gate").mkdir()
            (d / "gate/go-a").write_text("")
            out, err = self.start_setup_disk(d, d / "setup-disks", "a", d / "out").communicate(timeout=30)
            self.assertNotIn("waiting", err)
            self.assertNotIn("got the", err)

    def test_a_setup_check_run_on_its_own_keeps_its_disk_for_the_checks_that_boot_it(self):
        boot = (HERE / "boot").read_text()
        head = re.search(r'^if \[ \$check = indy-setup \].*?then\n(.*?)^  : "\$\{IRIS:\?\}"', boot, re.S | re.M).group(1)
        for check in ("indy-setup", "indigo2-setup", "indigo2-express-setup"):
            # (SETUP_INNER, what setup_disk returns) -> (what runs, the exit status): setup_disk runs the check itself with SETUP_INNER set
            # a blank-disk check makes no disk to keep: it goes straight to its guest run
            for inner, blank, rc, ran, status in (("", "", 0, f"setup_disk --rebuild {check} /h.dll", 0), ("", "", 1, f"setup_disk --rebuild {check} /h.dll", 1), ("1", "", 0, "guest run", 0),
                                                  ("", "1", 0, "guest run", 0)):
                with self.subTest(check=check, inner=inner, blank=blank, setup_disk_rc=rc):
                    script = (f'set -eu\ncheck={check}; blank={blank}; print_res=""; set -- {check} /h.dll; SETUP_INNER={inner}\n'
                              f'[ -n "$SETUP_INNER" ] || unset SETUP_INNER\nexec {{check_lock}}>/dev/null\n'
                              f'setup_disk() {{ echo "setup_disk $*" >&2; return {rc}; }}\n{head}echo "guest run"\n')
                    r = subprocess.run(["bash", "-c", script], capture_output=True, text=True)
                    self.assertEqual(((r.stdout + r.stderr).strip(), r.returncode), (ran, status))


class SetupDiskBranchTest(unittest.TestCase):
    """The one branch of boot that makes a check's disk for the Origin 200, Origin 2000, Onyx2, O2, Indy and Indigo2 families: a copy of its Setup check's disk, nothing written over it but the files put on D:."""
    BOOT = (HERE / "boot").read_text()
    BRANCH = re.search(r'^elif \[ -n "\$setup_check" \]; then\n.*?(?=^else$)', BOOT, re.S | re.M).group(0)
    FUNCS = boot_funcs("bench_batch", "ostype_batch", "ntfs_dump_batch", "use_setup_disk")

    def run_branch(self, check, setup, dump="", ntfs="", profile="", os_type="", ret="", var="", **env):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "out").mkdir()
            pre = (f'check={check} out={d}/out hal=/h.dll setup_check={setup} dump_check={dump} dump_ntfs={ntfs} profile_check={profile} os_type_check={os_type} return_check={ret} var_check={var} ostype_log={os_type or ret or var} BUILD=/b\n'
                   f'ctr() {{ echo "ctr $*" >>{d}/log; }}\ncp() {{ case "$1" in /b/*) echo "cp $1" >>{d}/log ;; *) command cp "$@" ;; esac; }}\n'
                   f'd_offset() {{ echo 12320; }}\nbench_put() {{ echo "bench_put $*" >>{d}/log; }}\n'
                   f'audio_install_disk() {{ echo "audio_install_disk $1" >>{d}/log; audio_files="/o/oemsetup.inf /o/$1.sys /o/$1.dll"; }}\n'
                   f'setup_disk() {{ echo "setup_disk $1 $2" >>{d}/log; mkdir -p "$3"; echo x >"$3/big.img"; echo recorded=true >"$3/provenance.toml"; export BOOTCHECK_PROVENANCE=$3/provenance.toml; }}\n'
                   + self.FUNCS)
            r = subprocess.run(["bash", "-c", pre + "if false; then :\n" + self.BRANCH + f'fi\necho "prov=${{BOOTCHECK_PROVENANCE#$out/}}" >>{d}/log\n'],
                               env={**os.environ, **env}, capture_output=True, text=True)
            log = (d / "log").read_text().splitlines() if (d / "log").exists() else []
            bat = (d / "out/BENCH.BAT").read_bytes() if (d / "out/BENCH.BAT").exists() else None
            return r, log, bat, (d / "out/disk/big.img").exists(), (d / "out/disk/provenance.toml").exists()

    def test_a_desktop_boots_a_copy_of_its_setup_disk_and_writes_nothing_over_it(self):
        for check, setup in (("origin200-desktop", "rad4-setup"), ("origin200-prom-desktop", "rad4-setup"), ("origin200-mp-desktop", "origin200-mp-setup"),
                             ("origin200-mp-prom-desktop", "origin200-mp-setup"), ("onyx2-desktop", "origin2000-setup"), ("onyx2-kona-desktop", "onyx2-setup"),
                             ("o2-desktop", "o2-setup"), ("o2-prom-desktop", "o2-setup"), ("indy-desktop", "indy-setup"), ("indy-prom-desktop", "indy-setup"), ("indy-le-prom-desktop", "indy-setup"),
                             ("indigo2-desktop", "indigo2-setup"), ("indigo2-prom-desktop", "indigo2-setup"), ("indigo2-le-prom-desktop", "indigo2-setup"),
                             ("origin300-desktop", "origin300-setup"), ("origin350-mp-prom-desktop", "origin350-setup"),
                             ("origin350-mp-prom-desktop-server", "origin350-server-setup"), ("fuel-prom-desktop", "fuel-setup"),
                             ("octane-desktop", "octane-vga-setup"), ("octane-prom-desktop", "octane-vga-setup"), ("octane-logon", "octane-vga-setup"), ("octane2-desktop", "octane2-vga-setup"), ("octane2-prom-desktop", "octane2-vga-setup"),
                             ("octane-impact-desktop", "octane-setup"), ("octane-impact-ssi-desktop", "octane-setup"), ("octane-impact-mxi-desktop", "octane-setup"),
                             ("octane2-vpro-desktop", "octane2-setup")):
            with self.subTest(check):
                r, log, bat, copied, prov = self.run_branch(check, setup)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual(log, [f"setup_disk {setup} /h.dll", "prov=disk/provenance.toml"])
                self.assertTrue(copied and prov)
                self.assertIsNone(bat)

    def test_highmem_gets_its_pattern_file_from_the_host(self):
        r, log, *_ = self.run_branch("o2-prom-desktop", "o2-setup", profile="1", report="highmem")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("bench_put /o/BENCH.BAT /o/highmem.exe /o/highmem.bin", log)

    def test_the_scene_and_stop_checks_start_their_program_from_the_bench_batch_file(self):
        for check, setup, batch, files in (
                # the gdi scene checks note the Run value's start in D:\BENCHRUN.LOG, which the check reads, and `start` the program so the batch's console closes
                ("origin200-gdi-scene", "rad4-setup", b"echo started>>D:\\BENCHRUN.LOG\r\nstart D:\\gdiscene.exe", "/o/gdiscene.exe"),
                ("origin2000-rad4-gdi-scene", "origin2000-rad4km-setup", b"echo started>>D:\\BENCHRUN.LOG\r\nstart D:\\gdiscene.exe", "/o/gdiscene.exe"),
                ("origin200-rad4-modes", "rad4-setup", b"echo started>>D:\\BENCHRUN.LOG\r\nstart D:\\rad4modes.exe", "/o/rad4modes.exe"),
                ("origin2000-rad4-modes", "origin2000-rad4km-setup", b"echo started>>D:\\BENCHRUN.LOG\r\nstart D:\\rad4modes.exe", "/o/rad4modes.exe"),
                ("onyx2-kona-gdi-scene", "onyx2-setup", b"start D:\\gdiscene.exe", "/o/gdiscene.exe"),
                ("onyx2-kona-gl-scene", "onyx2-setup", b"echo started>>D:\\BENCHRUN.LOG\r\nD:\\glscene.exe\r\necho returned>>D:\\BENCHRUN.LOG", "/o/konagl.dll /o/glscene.exe"),
                ("onyx2-kona-stop", "onyx2-setup", b"D:\\stopdesk.exe ack", "/o/stopdesk.exe"),
                # no VGA screen to save, so no `ack`: the program raises its hard error a minute after logon
                ("octane-stop", "octane-vga-setup", b"D:\\stopdesk.exe", "/o/stopdesk.exe"),
                ("origin2000-impact-stop", "origin2000-impact-setup", b"D:\\stopdesk.exe ack", "/o/stopdesk.exe"),
                ("origin2000-impact-gdi-scene", "origin2000-impact-setup", b"echo started>>D:\\BENCHRUN.LOG\r\nstart D:\\gdiscene.exe", "/o/gdiscene.exe"),
                ("origin2000-impact-gl-scene", "origin2000-impact-setup", b"echo started>>D:\\BENCHRUN.LOG\r\nD:\\glscene.exe\r\necho returned>>D:\\BENCHRUN.LOG", "/o/mgrasgl.dll /o/glscene.exe")):
            with self.subTest(check):
                r, log, bat, _, _ = self.run_branch(check, setup)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual(bat, b"@echo off\r\n" + batch + b"\r\n")
                self.assertIn(f"bench_put /o/BENCH.BAT {files.strip()}", log)
                self.assertIn("cp /b/tests/" + files.split()[-1].rsplit("/", 1)[1], log)
                # the IMPACT and KONA scene checks put the bench driver pair over the installed files; the others copy nothing over them
                ctr = [l for l in log if l.startswith("ctr")]
                self.assertEqual(bool(ctr), check.startswith("origin2000-impact-g") or check in ("onyx2-kona-gdi-scene", "onyx2-kona-gl-scene"), log)

    def test_every_gdi_scene_batch_ends_with_the_program_started_so_no_console_blinks_over_the_scene(self):
        # a console left open under the scene XORs its cursor into the screen every half second: 24 pixels of the scene hash varied between runs
        for check, setup in (("origin200-gdi-scene", "rad4-setup"), ("origin2000-rad4-gdi-scene", "origin2000-rad4km-setup"),
                             ("origin2000-impact-gdi-scene", "origin2000-impact-setup"), ("octane-impact-gdi-scene", "octane-setup"),
                             ("octane2-vpro-gdi-scene", "octane2-setup"), ("fuel-vpro-gdi-scene", "fuel-vpro-setup"), ("onyx2-kona-gdi-scene", "onyx2-setup"),
                             ("o2-gdi-scene-8", "o2-setup"), ("o2-gdi-scene-16", "o2-16-setup"), ("o2-gdi-scene-32", "o2-32-setup"),
                             ("indy-gdi-scene", "indy-setup"), ("indigo2-gdi", "indigo2-setup"), ("indigo2-express-gdi", "indigo2-express-setup")):
            with self.subTest(check):
                _, _, bat, _, _ = self.run_branch(check, setup)
                lines = bat.decode().splitlines()
                self.assertRegex(lines[-1], r"^start D:\\gdiscene\.exe\b")
                self.assertNotIn("echo returned>>D:\\BENCHRUN.LOG", lines)

    def test_the_impact_cut_checks_run_stopdesk_with_cut_and_put_the_cut_dll_over_the_installed_one(self):
        for check, setup in (("origin2000-impact-stop-cut", "origin2000-impact-setup"), ("octane-impact-stop-cut", "octane-setup")):
            with self.subTest(check):
                r, log, bat, _, _ = self.run_branch(check, setup)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual(bat, b"@echo off\r\nD:\\stopdesk.exe ack cut\r\n")
                self.assertIn("cp /b/drivers/mgras-cut.dll", log)
                self.assertTrue(any("bench-display/mgras.dll ::/WINNT/SYSTEM32/" in l for l in log), log)

    def test_the_origin300_stop_check_is_its_desktop_check_with_stopdesk_in_the_bench_batch_file(self):
        r, log, bat, copied, _ = self.run_branch("origin300-desktop", "origin300-setup", stop_check="1")
        self.assertEqual(r.returncode, 0, r.stderr)
        # no VGA screen to save, so no `ack`: the program raises its hard error a minute after logon
        self.assertEqual(bat, b"@echo off\r\nD:\\stopdesk.exe\r\n")
        self.assertEqual(log, ["setup_disk origin300-setup /h.dll", "cp /b/tests/stopdesk.exe", "bench_put /o/BENCH.BAT /o/stopdesk.exe", "prov=disk/provenance.toml"])
        self.assertTrue(copied)

    def test_the_octane_multiprocessor_desktops_start_mptest_from_the_bench_batch_file(self):
        for check, setup in (("octane-mp-desktop", "octane-vga-mp-setup"), ("octane2-mp-desktop", "octane2-vga-mp-setup")):
            with self.subTest(check):
                r, log, bat, copied, _ = self.run_branch(check, setup)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual(bat, b"@echo off\r\nD:\\mptest.exe\r\n")
                self.assertEqual(log, [f"setup_disk {setup} /h.dll", "cp /b/tests/mptest.exe", "bench_put /o/BENCH.BAT /o/mptest.exe", "prov=disk/provenance.toml"])
                self.assertTrue(copied)

    def test_the_octane_multiprocessor_desktops_read_mptests_file_off_the_kept_disk(self):
        text = (HERE / "boot").read_text()
        self.assertIn("::/MPTEST.TXT", text)
        self.assertIn("--blob mptest=$out/mptest.txt", text)
        self.assertIn("if [ $check = octane-mp-desktop ] || [ $check = octane2-mp-desktop ]; then", text)
        for name in ("octane-mp-desktop", "octane2-mp-desktop"):
            check = tomllib.loads((HERE / f"checks/{name}.toml").read_text())
            self.assertEqual(check["wait_file"], dict(name="MPTEST.TXT", end="MPTEST: done"), name)

    MPTEST = ("MPTEST: processors 2\r\n"
              "MPTEST: cpu 0 affinity ok blocks 42 sum deadbeef user_ms 2950 span_ms 3010 share ok irq 301 5\r\n"
              "MPTEST: cpu 0 reference sum deadbeef same\r\n"
              "MPTEST: cpu 1 affinity ok blocks 40 sum 00c0ffee user_ms 2900 span_ms 3010 share ok irq 7 299\r\n"
              "MPTEST: cpu 1 reference sum 00c0ffee same\r\n"
              "MPTEST: disk reads 400 device ok irq 31 436\r\n"
              "MPTEST: done\r\n")

    def mptest_problems(self, text, name="octane-mp-desktop"):
        check = tomllib.loads((HERE / f"checks/{name}.toml").read_text())
        check = dict(name="t", blob=check["blob"])
        with tempfile.TemporaryDirectory() as d:
            f = pathlib.Path(d) / "mptest.txt"
            f.write_text(text)
            log = pathlib.Path(d) / "log"
            log.write_bytes(b"")
            return bc.verify(check, log, {}, {"mptest": f})

    def test_the_octane2_check_asks_for_the_same_mptest_lines_as_the_octane_but_the_disk_one(self):
        a = tomllib.loads((HERE / "checks/octane-mp-desktop.toml").read_text())
        b = tomllib.loads((HERE / "checks/octane2-mp-desktop.toml").read_text())
        disk = [x for x in a["blob"] if "disk reads" in x["re"]]
        self.assertEqual(len(disk), 1, "the Octane's check asks for the disk's interrupts on processor 1")
        self.assertEqual([x for x in a["blob"] if x not in disk], b["blob"])
        self.assertEqual(self.mptest_problems(self.MPTEST, "octane2-mp-desktop"), [])

    def test_mptests_lines_satisfy_the_check_and_each_failure_it_looks_for_fails_it(self):
        self.assertEqual(self.mptest_problems(self.MPTEST), [])
        for what, old, new in (("processor 1 charged under half", "cpu 1 affinity ok blocks 40 sum 00c0ffee user_ms 2900 span_ms 3010 share ok", "cpu 1 affinity ok blocks 40 sum 00c0ffee user_ms 0 span_ms 3010 share low"),
                               ("the affinity call failed", "cpu 1 affinity ok", "cpu 1 affinity failed"),
                               ("no interrupt on processor 1", "irq 7 299", "irq 7 0"),
                               ("no interrupt on processor 0", "irq 301 5", "irq 0 5"),
                               ("the disk's interrupts did not reach processor 1", "disk reads 400 device ok", "disk reads 400 device low"),
                               ("no disk phase", "MPTEST: disk reads 400 device ok irq 31 436\r\n", ""),
                               ("the sums differ", "cpu 0 reference sum deadbeef same", "cpu 0 reference sum 00000001 differs"),
                               ("never finished", "MPTEST: done\r\n", "")):
            with self.subTest(what):
                self.assertTrue(self.mptest_problems(self.MPTEST.replace(old, new)), what)

    def test_the_indy_programs_start_from_the_bench_batch_file_with_their_arguments(self):
        for check, env, batch, files, display in (
                ("indy-gdi-scene", {}, b"start D:\\gdiscene.exe ack", "/o/gdiscene.exe", True),
                ("indy-stop", {}, b"D:\\stopdesk.exe ack", "/o/stopdesk.exe", False),
                ("indy-stop", {"STOP_BUSY": "1"}, b"D:\\stopdesk.exe busy ack", "/o/stopdesk.exe", False),
                ("indy-gl-scene", {}, b"D:\\glscene.exe", "/o/newptgl.dll /o/glscene.exe", True),
                ("indy-restart", {}, b"D:\\envtest.exe >>D:\\ENVTEST.LOG", "/o/envtest.exe", False),
                ("indigo2-gdi", {}, b"start D:\\gdiscene.exe ack", "/o/gdiscene.exe", True),
                ("indigo2-gl-scene", {}, b"D:\\glscene.exe", "/o/newptgl.dll /o/glscene.exe", True),
                ("indigo2-express-gl-scene", {}, b"D:\\glscene.exe", "/o/gr2gl.dll /o/glscene.exe", True),
                ("indigo2-restart", {}, b"D:\\envtest.exe >>D:\\ENVTEST.LOG", "/o/envtest.exe", False)):
            with self.subTest(check, env=env):
                r, log, bat, _, _ = self.run_branch(check, "indigo2-express-setup" if "express" in check else "indigo2-setup" if check.startswith("indigo2") else "indy-setup", **env)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual(bat, b"@echo off\r\n" + batch + b"\r\n")
                self.assertIn(f"bench_put /o/BENCH.BAT {files}", log)
                self.assertIn("cp /b/tests/" + files.split()[-1].rsplit("/", 1)[1], log)
                # the scene checks copy the bench display pair over the installed one; no other check touches the disk
                self.assertEqual(len([l for l in log if l.startswith("ctr")]), 1 if display else 0, log)

    def test_the_indy_and_indigo2_dump_and_profile_checks_run_their_desktop_disk_through_the_bench_inf(self):
        for check, setup in (("indy-desktop", "indy-setup"), ("indigo2-desktop", "indigo2-setup")):
            with self.subTest(check):
                r, log, bat, _, _ = self.run_branch(check, setup, dump="1")
                self.assertEqual((r.returncode, bat), (0, b"@echo off\r\nD:\\stopdesk.exe\r\n"), r.stderr)
                self.assertIn("bench_put /o/BENCH.BAT /o/stopdesk.exe", log)
                r, log, bat, _, _ = self.run_branch(check, setup, profile="1")
                self.assertEqual((r.returncode, bat), (0, b"@echo off\r\nD:\\proftest.exe\r\n"), r.stderr)
                self.assertIn("bench_put /o/BENCH.BAT /o/proftest.exe", log)
                self.assertEqual([l for l in log if l.startswith("ctr")], [])

    def test_an_ntfs_dump_check_converts_d_then_moves_the_pagefile_then_crashes_one_step_a_logon(self):
        r, log, bat, _, _ = self.run_branch("indy-desktop", "indy-setup", dump="1", ntfs="272")
        self.assertEqual(r.returncode, 0, r.stderr)
        steps = [bat.index(s) for s in (b"convert D: /fs:ntfs", b"D:\\pageholes.exe\r\n", b":gaps", b"D:\\pageholes.exe 272\r\n", b":dump", b"D:\\stopdesk.exe\r\n")]
        self.assertEqual(steps, sorted(steps))
        self.assertIn("bench_put /o/BENCH.BAT /o/stopdesk.exe /o/pageholes.exe", log)

    def test_each_ntfs_dump_check_wants_a_piece_of_the_pagefile_that_ends_inside_a_page(self):
        files = sorted(CHECKS.glob("*-ntfs-dump.toml"))
        self.assertEqual(len(files), 6)
        for f in files:
            with self.subTest(f.stem):
                want = [b["re"] for b in bc.tomllib.loads(f.read_text())["blob"] if b["name"] == "dump-dir"]
                good = "512-byte clusters\npage2.sys 285212672 bytes, the dump in 32 pieces, 31 of them end inside a page\n"
                self.assertTrue(all(re.search(r, good) for r in want[:2]))
                self.assertFalse(re.search(want[1], good.replace("31 of", "0 of")))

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

    def test_the_variable_check_sets_a_variable_and_restarts_once_then_reads_it(self):
        r, log, bat, _, _ = self.run_branch("origin300-prom-desktop", "origin300-setup", var="1")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn(b"D:\\os_type.exe var COUNTDOWN 7 /y >>D:\\OSTYPE.LOG", bat)
        self.assertIn(b"D:\\os_type.exe var COUNTDOWN >>D:\\OSTYPE.LOG", bat)
        self.assertIn(b"if exist %SystemRoot%\\ostype.done goto later", bat)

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


class O2DumpProfileTest(unittest.TestCase):
    """o2-dump and o2-profile are o2-prom-desktop's machine with a crash, or a profiling program, started from the bench Run value."""
    BOOT = (HERE / "boot").read_text()
    HEAD = b"""Starting up the system
arcfw: NT ARC layer in the PROM, CPU MIPS-R5000
arcfw: executing scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe
Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381: Service Pack 1).
1 System Processor [1015 MB Memory]
macekbd: ready
"""
    DUMP = HEAD + b"""STOP: c000021a {Fatal System Error}
Beginning dump of physical memory
Dumping physical memory to disk:   100
Physical memory dump complete.
""" + HEAD.split(b"\n", 1)[1].split(b"\n", 1)[1].rsplit(b"macekbd", 1)[0]

    def check(self, name):
        return bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())

    def verify(self, name, log, blobs=None):
        check = self.check(name)
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "log"
            p.write_bytes(log)
            files = {}
            for n, data in (blobs or {}).items():
                files[n] = pathlib.Path(d) / n
                files[n].write_bytes(data)
            return bc.verify(dict(name="t", marker=check.get("marker", []), blob=check.get("blob", [])), p, {}, files)

    def head(self, code=0xC000021A):
        head = bytearray(4096)
        head[0:8] = b"PAGEDUMP"
        head[32:36] = (0x166).to_bytes(4, "little")
        head[40:44] = code.to_bytes(4, "little")
        return bytes(head)

    def test_the_dump_wants_the_dump_to_finish_a_second_boot_and_a_header_that_says_what_crashed(self):
        blobs = {"dump-dir": b"MEMORY   DMP   1064308736 12-18-26  1:00a\n", "dump-head": self.head()}
        self.assertEqual(self.verify("o2-dump", self.DUMP, blobs), [])
        self.assertTrue(self.verify("o2-dump", self.DUMP.replace(b"Physical memory dump complete.", b""), blobs))
        self.assertTrue(self.verify("o2-dump", self.HEAD + self.DUMP.split(b"macekbd: ready\n", 1)[1].rsplit(b"arcfw: executing", 1)[0], blobs), "no second boot")
        self.assertTrue(self.verify("o2-dump", self.DUMP, dict(blobs, **{"dump-head": self.head(0xA)})), "another bug check")
        self.assertTrue(self.verify("o2-dump", self.DUMP, dict(blobs, **{"dump-dir": b"File not found\n"})))

    PROF = b"""PROFTEST: create status 00000000\r
PROFTEST: start status 00000000\r
PROFTEST: stop status 00000000\r
PROFTEST: hits 1999\r
PROFTEST: no hits after stop\r
PROFTEST: done\r
"""

    HIGHMEM = b"""HIGHMEM: total phys 1039360 KiB\r
HIGHMEM: reads 640 of 640\r
HIGHMEM: mismatches 0\r
HIGHMEM: done\r
"""

    def test_highmem_wants_a_gigabyte_every_read_whole_and_no_word_wrong(self):
        ok = {"highmem": self.HIGHMEM}
        self.assertEqual(self.verify("o2-highmem", self.HEAD, ok), [])
        for was, now in ((b"1039360", b"131072"), (b"reads 640", b"reads 639"), (b"mismatches 0", b"mismatches 1"), (b"mismatches 0", b"mismatches 08")):
            self.assertTrue(self.verify("o2-highmem", self.HEAD, {"highmem": self.HIGHMEM.replace(was, now)}), now)

    def test_highmem_runs_from_the_bench_run_value(self):
        self.assertIn("o2-highmem) check=o2-prom-desktop; profile_check=1 report=highmem ;;", self.BOOT)
        self.assertIn("\"$work/out/highmem.exe\"", (HERE / "stage-build").read_text())

    def test_the_profile_wants_hits_none_after_the_stop_and_every_call_answered(self):
        self.assertEqual(self.verify("o2-profile", self.HEAD, {"proftest": self.PROF}), [])
        self.assertTrue(self.verify("o2-profile", self.HEAD, {"proftest": self.PROF.replace(b"hits 1999", b"hits 999")}))
        self.assertTrue(self.verify("o2-profile", self.HEAD, {"proftest": self.PROF.replace(b"no hits after stop", b"hits after stop")}))
        self.assertTrue(self.verify("o2-profile", self.HEAD, {"proftest": self.PROF.replace(b"start status 00000000", b"start status c0000061")}))
        self.assertTrue(self.verify("o2-profile", self.HEAD, {"proftest": b"File not found - ::/proftest.txt\n"}))

    def test_each_check_names_the_screens_boot_waits_for(self):
        stop = self.check("o2-stop")
        for name in ("o2-dump", "o2-profile"):
            c = self.check(name)
            self.assertIn("logon-dialog", {s["shot"] for s in c["screen"]})
            self.assertEqual(c["begin_logon"], stop["begin_logon"])
            self.assertNotIn("proof", c)

    def test_boot_makes_each_check_o2_prom_desktop_with_its_own_program_and_setup_disk(self):
        self.assertIn("o2-dump) check=o2-prom-desktop; dump_check=1; export SETUP_CRASHDUMP=1 SETUP_DISK_GIB=3 ;;", self.BOOT)
        self.assertIn("o2-profile) check=o2-prom-desktop; profile_check=1", self.BOOT)
        self.assertIn("origin200-desktop|origin200-mp-desktop|origin2000-desktop|origin2000-mp2-desktop|octane-desktop|o2-prom-desktop) [ -z \"$dump_check$profile_check\" ]", self.BOOT)

    def test_the_o2_setup_run_turns_the_crash_dump_on_when_the_dump_check_asks(self):
        i = self.BOOT.index("  # Setup on the O2:")
        prepare = self.BOOT[i:self.BOOT.index("tools/ntsetup/prepare", i)]
        self.assertIn("CRASHDUMP=${SETUP_CRASHDUMP:-}", prepare)

    def test_the_o2_run_keeps_the_disk_and_ends_on_the_dump_or_the_bar(self):
        i = self.BOOT.index('    if [ -n "$dump_check$profile_check" ]; then\n      # as octane-dump')
        block = self.BOOT[i:self.BOOT.index("    case $check in o2-gdi-scene-*|o2-gl-scene|o2-gl-tri)", i)]
        self.assertNotIn("gate welcome", block)
        self.assertIn("nt_snapshot=", block)
        self.assertIn('DEVARC_UNTIL_LOG="Physical memory dump complete"', block)
        self.assertIn("1156+985+100+10+", block)


class Ip22Ip32DispatchTest(unittest.TestCase):
    """ip22_ip32_setup_for names the Setup check an Indy, Indigo2 or O2 check boots, or refuses with what is missing."""
    BOOT = (HERE / "boot").read_text()
    FUNCS = boot_funcs("setup_src", "express_files", "ip22_ip32_setup_for")
    MAPPED = {
        "indy-desktop": "indy-setup", "indy-prom-desktop": "indy-setup", "indy-le-prom-desktop": "indy-setup", "indy-translated-desktop": "indy-setup", "indy-os-type": "indy-setup", "indy-return": "indy-setup", "indy-var": "indy-setup", "indigo2-var": "indigo2-setup", "indy-serial": "indy-setup", "indy-restart": "indy-setup", "indy-gdi-scene": "indy-setup",
        "indy-gl-scene": "indy-setup", "indy-stop": "indy-setup", "indy-audio-install": "indy-setup",
        "indigo2-desktop": "indigo2-setup", "indigo2-prom-desktop": "indigo2-setup", "indigo2-le-prom-desktop": "indigo2-setup", "indigo2-os-type": "indigo2-setup", "indigo2-return": "indigo2-setup", "indigo2-express-desktop": "indigo2-express-setup",
        "indigo2-express-gdi": "indigo2-express-setup", "indigo2-express-gdi-kernel": "indigo2-express-setup", "indigo2-express-gl-scene": "indigo2-express-setup", "indigo2-express-stop": "indigo2-express-setup", "indigo2-express-poweroff": "indigo2-express-setup",
        "indy-net": "indy-setup", "indigo2-net": "indigo2-setup", "indigo2-serial": "indigo2-setup",
        "indigo2-gdi": "indigo2-setup", "indigo2-stop": "indigo2-setup", "indigo2-audio-install": "indigo2-setup",
        "indigo2-restart": "indigo2-setup", "indigo2-gl-scene": "indigo2-setup", "indigo2-scsi2-disk": "indigo2-setup",
        "indy-poweroff": "indy-setup", "indigo2-poweroff": "indigo2-setup",
        "o2-desktop": "o2-setup", "o2-translated-desktop": "o2-setup", "o2-prom-desktop": "o2-setup", "o2-audio-install": "o2-setup",
        "o2-gdi-scene-8": "o2-setup", "o2-stop": "o2-setup", "o2-gdi-scene-16": "o2-16-setup",
        "o2-gdi-scene-32": "o2-32-setup", "o2-gl-scene": "o2-32-setup", "o2-gl-tri": "o2-32-setup",
        "o2-net": "o2-setup", "o2-serial": "o2-setup", "o2-poweroff": "o2-setup",
    }
    # boot rewrites these to o2-prom-desktop before it dispatches; the dualboot halves are verified by the dualboot run and never booted on their own
    REWRITTEN = ("indy-r5000-desktop", "indigo2-r5000-desktop", "indigo2-desktop-384m", "indigo2-desktop-384m-3banks", "o2-r10000-prom-desktop", "o2-net-node", "o2-input", "o2-prom-dualboot", "o2-prom-dualboot-irix-half", "o2-prom-dualboot-mismatch", "o2-prom-dualboot-mismatch-autoload", "o2-prom-irix", "o2-return", "o2-sgi-prom-irix", "indy-translated-irix", "o2-translated-irix", "indy-dump", "indy-profile", "indy-profile-floor", "indigo2-dump", "indigo2-profile", "o2-dump", "o2-profile", "o2-highmem", "indy-ntfs-dump", "indigo2-ntfs-dump", "o2-ntfs-dump")
    # the Setup checks that exist on the repository: indigo2-setup has no check file yet
    HAVE = {"indy-setup", "o2-setup", "o2-16-setup", "o2-32-setup"}

    def names(self):
        return {f.stem for f in CHECKS.glob("*.toml") if re.match(r"(o2|indy|indigo2)-", f.stem) and not f.stem.endswith(("-setup", "-address-override")) and f.stem not in self.REWRITTEN}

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
        for check in ("indigo2-desktop", "indigo2-prom-desktop", "indigo2-le-prom-desktop"):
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
        for check, bench in (("o2-gdi-scene-8", 'bench="gdiscene.exe ack"'), ("o2-gdi-scene-16", 'bench="gdiscene.exe ack"'), ("o2-gdi-scene-32", 'bench="gdiscene.exe ack"'),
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
    """What the Origin 200 desktop checks keep from before: the devarc read of the disk and the answer files."""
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
        self.assertEqual(p, {"port": "ip27", "machine": "onyx2-rack,nodes=1", "nfeatures": ",origin2000,kona-display", "ssmp": "1",
                             "card": "-device sgi-kona,slot=io3,product=ir3", "stage": "ip27,origin2000,kona-display"})

    def test_the_display_it_hashes_into_the_key_is_kona_sys_and_the_branch_checks_the_installed_display(self):
        self.assertIn("build:kona.sys", (HERE.parent.parent / "ip27/setup-onyx2/manifest.toml").read_text())
        self.assertNotIn("onyx2-setup) f=$BUILD/drivers/kona.sys", self.BOOT, "the display is named by its manifest, not by a role")
        self.assertIn('case $check in onyx2-setup|onyx2-server-setup) ctr sh /src/tools/ntsetup/checkdisplay /o/media/disk.raw kona ;; esac', self.BOOT)
        self.assertNotIn("displaysys=$BUILD/drivers/kona.sys", self.BOOT)

    def test_the_server_check_reads_its_own_answer_set_and_the_server_cd_on_the_same_machine(self):
        out = subprocess.run(["bash", "-c", "repo=/r NT_KITS=/k\n" + self.fn("setup_src", "setup_dir", "setup_cd", "setup_profile")
                              + "setup_src onyx2-server-setup; setup_dir onyx2-server-setup; setup_cd onyx2-server-setup\n"
                              + 'for c in onyx2-setup onyx2-server-setup; do eval "$(setup_profile $c)"; echo "$machine|$nfeatures|$ssmp|$card|$stage"; done'],
                             capture_output=True, text=True, check=True).stdout.split("\n")
        self.assertEqual(out[:3], ["ip27/setup-onyx2-server", "/r/ip27/setup-onyx2-server", "/k/ftp.zx.net.nz/Media/Microsoft/NTSVR40C.iso"])
        self.assertEqual(out[3], out[4])
        self.assertIn("kona-display", out[4])

    def test_the_server_desktop_boots_the_pipe_machine_with_the_pipe_stage(self):
        self.assertRegex(self.BOOT, r"onyx2-kona-desktop\|onyx2-server-desktop\|onyx2-kona-gdi-scene\|onyx2-kona-gl-scene\|onyx2-kona-stop\) port=ip27 features=\"[^\"]*kona-display\"")
        self.assertIn("onyx2-kona-*|onyx2-server-desktop) nfeatures=\",origin2000,kona-display\"", self.BOOT)

    def test_boot_runs_it_as_a_setup_check_and_asks_for_no_installed_disk(self):
        self.assertRegex(self.BOOT, r"case \$check in origin200-setup\|origin200-mp-setup\|rad4-setup\|onyx2-setup\|")
        self.assertRegex(self.BOOT, r"\|onyx2-server-setup\|rad4-server-setup\|")
        with tempfile.TemporaryDirectory() as d:
            env = dict(PATH="/usr/bin:/bin", WORK=str(pathlib.Path(d) / "w"), BUILD=d, NT_KITS=d)
            r = subprocess.run(["bash", str(HERE / "boot"), "onyx2-setup"], env=env, capture_output=True, text=True)
            self.assertNotEqual(r.returncode, 0)
            self.assertNotIn("INSTALLED", r.stderr)


class PromSetupChecksTest(unittest.TestCase):
    """origin200-prom-setup and origin300-prom-setup are their devarc Setup twins reached through SGI's stock PROM and the chain loader."""
    BOOT = (HERE / "boot").read_text()
    TWINS = {"origin200-prom-setup": "origin200-setup", "origin200-rad4-prom-setup": "rad4-setup", "origin300-prom-setup": "origin300-usb-setup"}
    # the desktop check that boots the disk each Setup check made, as its own check file
    DESKTOPS = {"origin200-prom-setup-desktop": ("origin200-prom-desktop", "origin200-rad4-prom-setup"), "origin300-prom-setup-desktop": ("origin300-prom-desktop", "origin300-prom-setup")}

    def shell(self, names, script, **env):
        fn = "".join(re.search(rf"^{n}\(\) \{{\n.*?^\}}\n", self.BOOT, re.S | re.M).group(0) for n in names)
        return subprocess.run(["bash", "-c", f"repo=/r NT_KITS=/k BUILD=/b\n{fn}{script}"], env={**os.environ, **env}, capture_output=True, text=True, check=True).stdout.strip()

    def profile(self, check):
        out = self.shell(("setup_profile",), f'eval "$(setup_profile {check})"\n'
                         'for v in port board machine nfeatures ssmp smem isp scsi card stage; do printf "%s=%s\\n" $v "${!v}"; done')
        return dict(l.split("=", 1) for l in out.splitlines())

    def test_each_runs_its_twins_machine_and_answer_set_with_the_chain_stage(self):
        for check, twin in self.TWINS.items():
            with self.subTest(check):
                p, t = self.profile(check), self.profile(twin)
                stage = p.pop("stage")
                t.pop("stage")
                self.assertEqual(p, t)
                self.assertEqual(stage, "ip35,chain" if "origin300" in check else "ip27,chain")
                self.assertEqual(self.shell(("setup_src",), f"setup_src {check}"), self.shell(("setup_src",), f"setup_src {twin}"))
                self.assertEqual(self.shell(("setup_dir",), f"setup_dir {check}"), self.shell(("setup_dir",), f"setup_dir {twin}"))

    def test_the_setup_branch_runs_both_and_builds_the_shim_before_it_starts_the_run(self):
        branch = re.search(r"^case \$check in origin200-setup\|.*?^esac\n", self.BOOT, re.S | re.M).group(0)
        head = branch.split(")\n", 1)[0].split("|")
        for check in self.TWINS:
            self.assertIn(check, head)
        self.assertIn("chain_setup_image", branch)
        self.assertIn("chain_setup_run", branch)
        self.assertRegex(self.BOOT, r"case \$check in origin200-\*setup\|origin2000-\*setup\|onyx2-\*setup\|rad4-\*setup\|origin300-prom-setup\)")

    def test_the_run_is_started_through_the_PROM_menu_the_prom_desktop_checks_use(self):
        o200 = self.shell(("chain_setup_run",), 'board=ip27 IP27PROM_PAYLOAD=/p out=/o secs=1; chain_setup_run; echo "$runboard|$flash|$prelude|$shim_disk"')
        self.assertEqual(o200.split("|")[:2], ["ip27prom", "/p"])
        self.assertIn("send:boot -f dksc(0,2,8)shim install;expect:cold reset;expect:Option?#2;send:5;sleep:3;send:boot -f dksc(0,2,8)shim commit", o200)
        self.assertIn("scsi-id=2", o200)
        o300 = self.shell(("chain_setup_run",), 'board=ip35 out=/o secs=1; chain_setup_run; echo "$runboard|$flash|$prelude"')
        self.assertEqual(o300.split("|")[:2], ["ip35prom", "/o/node-flash.raw"])
        self.assertTrue(o300.endswith("send:boot -f dksc(0,2,8)nt"))

    def test_the_disk_key_covers_the_shim_it_was_made_with(self):
        self.assertRegex(self.BOOT, r"origin200-prom-setup\|origin200-rad4-prom-setup\) trees=\(--tree chainload/ip27\)")
        self.assertRegex(self.BOOT, r"origin300-prom-setup\) trees=\(--tree chainload/ip35\)")

    def test_the_jobs_are_sized_like_their_twins(self):
        for check, twin in self.TWINS.items():
            sizes = []
            for c in (check, twin):
                with tempfile.TemporaryDirectory() as d:
                    r = subprocess.run(["bash", str(HERE / "boot"), "--print-resources", c], env=dict(PATH="/usr/bin:/bin", WORK=str(pathlib.Path(d) / "w")), capture_output=True, text=True)
                sizes.append((r.returncode, r.stdout))
            self.assertEqual(sizes[0], sizes[1], check)
            self.assertEqual(sizes[0][0], 0)

    def test_the_check_files_expect_the_shim_then_the_twins_setup_and_facts(self):
        for check, twin in self.TWINS.items():
            with self.subTest(check):
                t, w = (tomllib.loads((CHECKS / f"{n}.toml").read_text()) for n in (check, twin))
                res = [m["re"] for m in t["marker"]]
                self.assertTrue(res[0].startswith("shim: "), res[0])
                self.assertTrue(any(r.startswith("entered from the boot block: record for IP") for r in res))
                self.assertLess(next(i for i, r in enumerate(res) if r.startswith("entered from")), res.index(r"no NT system on disk: running Setup from the CD"))
                # behind the PROM the Origin 300 has both its banks, where the reset-vector twin describes one
                twins = [m["re"] for m in w["marker"]]
                if "origin300" in check:
                    twins = [r.replace("RAM 256 MiB", "RAM 512 MiB").replace("[256 MB", "[512 MB") for r in twins]
                self.assertEqual([r for r in twins if r in res], twins)
                self.assertEqual(t.get("fact"), w.get("fact"))
                self.assertEqual(t.get("screen"), w.get("screen"))

    def test_a_setup_desktop_check_boots_the_disk_the_prom_setup_check_made_and_the_plain_one_does_not(self):
        for desktop, (twin, made) in self.DESKTOPS.items():
            with self.subTest(desktop):
                fn = "ip27_setup_for" if "origin200" in desktop else "ip35_ip30_setup_for"
                got = []
                for flag in ("", "prom_setup_disk=1; "):
                    script = (f'repo=$(mktemp -d); here=$repo; mkdir -p $here/checks $repo/devarc/src; echo \'"SGI-USB-KEYB"\' >$repo/devarc/src/ip35.rs\n'
                              f'for c in rad4-setup origin300-usb-setup {made}; do d=$repo/$(setup_src $c); mkdir -p $d; : >$d/manifest.toml; : >$here/checks/$c.toml; done\n'
                              f'{flag}{fn} {twin} >/dev/null && echo "$setup_check"')
                    got.append(self.shell(("setup_src", fn), script))
                self.assertEqual(got, ["rad4-setup" if "origin200" in desktop else "origin300-usb-setup", made])
                self.assertIn(f"{desktop}) check={twin}; prom_setup_disk=1", self.BOOT)
                self.assertTrue((CHECKS / f"{desktop}.toml").is_file())

    def test_the_readme_has_a_row_for_each(self):
        readme = (HERE / "README.md").read_text()
        for check in list(self.TWINS) + list(self.DESKTOPS):
            self.assertIn(f"| `{check}` |", readme)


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
        self.assertEqual(len(copies), 1)  # setup_disk's, under the key's lock, for use_setup_disk
        for l in copies:
            self.assertIn('cp "${setup_disk_path%/*}/provenance.toml" "$3/"', l)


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
        for f in ("logon.ppm", "desktop.png", "devarc/gate.ppm", "ping-in.txt", "ping-in-1400.txt", "disk/big.img", "serial.log", "disk/keep.png"):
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

    def test_the_nt_half_clicks_next_tip_where_the_other_o2_desktop_checks_do(self):
        # same disk, same 1280 x 1024 Welcome box: moves and tip crop measured for 1024 x 768 miss the button
        want = bc.tomllib.loads((CHECKS / "o2-prom-desktop.toml").read_text())
        got = bc.tomllib.loads((CHECKS / "o2-prom-dualboot.toml").read_text())
        self.assertEqual(got["click"], want["click"])
        self.assertEqual(got["differs"], want["differs"])

    def test_every_half_has_its_own_check_file_and_the_boot_script_runs_it(self):
        boot = (HERE / "boot").read_text()
        for half in ("irix-half", "mismatch", "mismatch-autoload"):
            self.assertTrue((CHECKS / f"o2-prom-dualboot-{half}.toml").exists())
            self.assertIn(half, boot)
        self.assertNotIn("nt-half", boot)


class SccSerialReceivePathTest(unittest.TestCase):
    """The SCC serial checks pass only when the driver says channel A's interrupt is connected, not polled."""
    LOG = "Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381\n1 System Processor [\n"
    OK = "sccser: interrupt connected, port 00000001\n"

    def problems(self, name, text):
        check = bc.tomllib.loads((CHECKS / f"{name}.toml").read_text())
        keep = {"marker": [m for m in check["marker"] if "sccser" in m["re"] or "Build 1381" in m["re"] or "System Processor" in m["re"]]}
        with tempfile.TemporaryDirectory() as d:
            log = pathlib.Path(d) / "log"
            log.write_text(text)
            return bc.verify({"name": "t", **keep}, log, {})

    def test_the_interrupt_path_passes(self):
        for name in ("indy-serial", "indigo2-serial"):
            self.assertEqual(self.problems(name, self.LOG + self.OK), [], name)

    def test_a_polled_port_fails(self):
        for name in ("indy-serial", "indigo2-serial"):
            self.assertTrue(self.problems(name, self.LOG + "sccser: polled, port 00000001\n"), name)

    def test_no_report_of_the_path_fails(self):
        for name in ("indy-serial", "indigo2-serial"):
            self.assertTrue(self.problems(name, self.LOG), name)


class NetworkChecksTest(unittest.TestCase):
    """origin200-net and origin2000-net run the same ping test, on their own machines."""
    BOOT = (HERE / "boot").read_text()

    def case(self, check):
        return re.search(r"^%s\) (.*?)(?=^\S[^\n]*\) |^[a-z0-9|-]+\) )" % check, self.BOOT, re.S | re.M).group(1)

    def test_origin2000_net_is_the_one_node_origin_2000_with_the_origin_200_nets_wiring(self):
        a, b = self.case("origin200-net"), self.case("origin2000-net")
        self.assertIn("machine=origin2000-deskside,nodes=1,baseio-preset=io6g", b)
        self.assertNotIn("machine=", a)
        for want in ("serial=net", "-nic tap,id=n0,ifname=tap0", "filter-dump", "display5,origin2000"):
            self.assertIn(want, b)

    def test_origin2000_net_has_a_check_file_that_wants_ten_replies_both_ways(self):
        a = tomllib.loads((CHECKS / "origin200-net.toml").read_text())
        b = tomllib.loads((CHECKS / "origin2000-net.toml").read_text())
        self.assertEqual(b["name"], "origin2000-net")
        self.assertEqual(b["run"], "tools/bootcheck/boot origin2000-net")
        self.assertEqual(b["blob"], a["blob"])


class OriginAudioStageTest(unittest.TestCase):
    """The Origin audio checks boot through SGI's PROM unless STAGE names the bring-up stage."""

    def stage(self, check, **env):
        lines = (HERE / "boot").read_text()
        block = lines[lines.index("stage=${STAGE:-devarc}\n"):lines.index("case $stage in devarc)")]
        block = block[:block.index("# SGI's PROM needs")]
        block = "\n".join(l for l in block.splitlines() if l.startswith(("stage=", "case ")))
        return subprocess.run(["bash", "-c", f'check={check} out=/o\n{block}\necho $stage'], capture_output=True, text=True,
                              env={**{k: v for k, v in os.environ.items() if k != "STAGE"}, **env}).stdout.strip()

    def test_stage_devarc_is_honoured_and_the_default_is_the_prom(self):
        for check in ("origin200-audio", "origin2000-audio"):
            with self.subTest(check):
                self.assertEqual((self.stage(check), self.stage(check, STAGE="devarc")), ("chain", "devarc"))


class Ip35Ip30DispatchTest(unittest.TestCase):
    """ip35_ip30_setup_for names the Setup check an Origin 300 family, Fuel, Octane or Octane2 check boots, or refuses with what is missing."""
    BOOT = (HERE / "boot").read_text()
    FUNCS = boot_funcs("iso_family", "setup_src", "ip35_ip30_setup_for")
    # a check -> the Setup check whose disk it boots; "" is a check that boots no NT disk
    MAPPED = {
        "origin300-desktop": "origin300-setup", "origin300-dualnet": "origin300-dualnet-iso-setup",
        "origin350-mp-prom-desktop": "origin350-setup", "origin350-mp-prom-desktop-server": "origin350-server-setup",
        "origin350-prom-desktop": "origin350-up-setup", "origin350-prom-boot": "origin350-up-setup", "origin350-net": "origin350-up-setup", "origin350-serial": "origin350-up-setup",
        "tezro-prom-desktop": "tezro-up-setup", "tezro-two-pic-desktop": "tezro-up-setup", "tezro-mp-prom-desktop": "tezro-server-setup", "onyx350-prom-desktop": "onyx350-up-setup", "onyx350-kona-desktop": "onyx350-kona-up-setup", "onyx350-usb": "onyx350-usb-setup", "tezro-usb": "tezro-usb-setup", "origin350-usb": "origin350-usb-setup",
        "tezro-net": "tezro-up-setup", "tezro-serial": "tezro-up-setup", "tezro-audio": "tezro-audio-up-setup", "origin350-audio": "origin350-audio-up-setup", "onyx350-net": "onyx350-up-setup", "onyx350-serial": "onyx350-up-setup", "onyx350-audio": "onyx350-audio-up-setup",
        "fuel-prom-desktop": "fuel-setup", "fuel-head-e-isp": "fuel-isp-setup", "fuel-net": "fuel-setup", "fuel-audio": "fuel-audio-setup", "origin300-audio": "origin300-iso-setup", "fuel-usb": "fuel-usb-setup", "origin300-net": "origin300-usb-setup",
        "fuel-serial": "fuel-setup", "origin300-serial": "origin300-usb-setup",
        "origin300-prom-desktop": "origin300-usb-setup", "origin300-usb": "origin300-usb-setup", "origin300-mp-logon": "origin300-usb-setup",
        "onyx350-kona-stop": "onyx350-kona-up-setup",
        "fuel-vpro-desktop": "fuel-vpro-setup", "fuel-vpro-stop": "fuel-vpro-setup", "fuel-vpro-stop-cut": "fuel-vpro-setup",
        "fuel-vpro-gdi-scene": "fuel-vpro-setup", "fuel-vpro-gl-scene": "fuel-vpro-setup",
        "tezro-vpro-desktop": "tezro-vpro-up-setup", "tezro-vpro-gdi-scene": "tezro-vpro-up-setup", "tezro-vpro-stop": "tezro-vpro-up-setup",
        "octane-desktop": "octane-vga-setup", "octane-prom-desktop": "octane-vga-setup", "octane-logon": "octane-vga-setup", "octane-audio-install": "octane-vga-setup",
        "octane-audio": "octane-vga-setup", "octane2-audio": "octane2-vga-setup", "octane2-audio-install": "octane2-vga-setup", "octane-stop": "octane-vga-setup",
        "octane2-desktop": "octane2-vga-setup", "octane2-prom-desktop": "octane2-vga-setup",
        "octane-impact-desktop": "octane-setup", "octane-impact-stop": "octane-setup", "octane-impact-stop-cut": "octane-setup",
        "octane-impact-ssi-desktop": "octane-setup", "octane-impact-mxi-desktop": "octane-setup",
        "octane-impact-gdi-scene": "octane-setup", "octane-impact-gl-scene": "octane-setup",
        "octane2-vpro-desktop": "octane2-setup", "octane2-vpro-gdi-scene": "octane2-setup", "octane2-vpro-gl-scene": "octane2-setup", "octane2-vpro-stop": "octane2-setup", "octane2-vpro-stop-cut": "octane2-setup",
        "octane-mp-desktop": "octane-vga-mp-setup", "octane2-mp-desktop": "octane2-vga-mp-setup",
        "octane-net": "octane-vga-setup", "octane-serial": "octane-vga-setup",
        "octane2-net": "octane2-vga-setup", "octane2-serial": "octane2-vga-setup",
        "octane-prom-memory": "octane-vga-setup", "octane2-prom-memory": "octane2-vga-setup",
        "origin350-prom-stage": "",
    }
    # boot rewrites these before it dispatches (origin300-desktop and origin300-prom-desktop with a program, octane-desktop with a crash, a profile or a restart,
    # origin300-desktop and origin350-mp-prom-desktop with a crash or a profile); origin300-switch, origin300-le-prom-start and octane-sgi-prom-irix have no NT disk and are handled before; the *-le-prom-desktop checks are aliased to their twins
    OUTSIDE = ("octane-sgi-prom-irix", "origin300-os-type", "origin300-store", "origin300-return", "fuel-return", "origin350-return", "onyx350-return", "tezro-return", "origin300-switch", "origin300-le-prom-start", "origin300-var", "origin300-le-prom-desktop", "fuel-le-prom-desktop", "fuel-vpro-prom-desktop", "onyx350-kona-prom-desktop",
               "origin350-le-prom-desktop", "tezro-le-prom-desktop", "onyx350-le-prom-desktop", "octane-dump", "octane-ntfs-dump", "octane-profile", "octane-restart",
               "origin300-prom-setup-desktop", "origin300-stop", "origin350-stop", "tezro-stop", "onyx350-stop", "origin300-dump", "origin300-profile", "origin350-dump", "origin350-profile", "fuel-dump", "fuel-profile", "tezro-profile", "onyx350-profile")

    def names(self):
        return {f.stem for f in CHECKS.glob("*.toml") if re.match(r"(origin300|origin350|onyx350|tezro|fuel|octane2?)-", f.stem)
                and not f.stem.endswith(("-setup", "-address-override")) and f.stem not in self.OUTSIDE}

    def run_for(self, check, repo=None, have=None, install_disk=False, provenance=False, pre=""):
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
            return subprocess.run(["bash", "-c", f'repo={r} here={here}\n{pre}{self.FUNCS}ip35_ip30_setup_for {check} && echo "setup=[$setup_check]"'],
                                  capture_output=True, text=True, env=env)

    def test_the_fuel_audio_and_usb_aliases_boot_their_own_disks_and_the_plain_prom_desktop_check_keeps_fuel_setups(self):
        # boot rewrites fuel-audio and fuel-usb to fuel-prom-desktop with audio_ip35 or usb_fuel set before it dispatches
        for pre, setup in (("audio_ip35=1\n", "fuel-audio-setup"), ("usb_fuel=1\n", "fuel-usb-setup"), ("", "fuel-setup")):
            with self.subTest(pre):
                r = self.run_for("fuel-prom-desktop", pre=pre)
                self.assertEqual((r.returncode, r.stdout.strip()), (0, f"setup=[{setup}]"), r.stderr)

    def test_audio_cd_plays_on_the_disk_the_family_cd_installed(self):
        for check, setup in (("fuel-prom-desktop", "fuel-iso-setup"), ("tezro-audio", "tezro-iso-setup")):
            with self.subTest(check), unittest.mock.patch.dict(os.environ, AUDIO_CD="1"):
                r = self.run_for(check, repo=HERE.parents[1], have=[setup], pre="audio_ip35=1\n")
                self.assertEqual((r.returncode, r.stdout.strip()), (0, f"setup=[{setup}]"), r.stderr)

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

    def test_the_jazz_disk_origin_300_checks_are_gone(self):
        for check in ("origin300-logon", "origin300-stop7b"):
            with self.subTest(check):
                self.assertFalse((CHECKS / f"{check}.toml").exists())
                self.assertNotIn(check, self.BOOT)

    def test_the_vpro_prom_check_is_the_fuels_prom_desktop_check_on_the_vpro_setups_disk(self):
        # boot rewrites fuel-vpro-prom-desktop to fuel-prom-desktop with vpro_prom set before it dispatches
        r = self.run_for("fuel-prom-desktop", pre="vpro_prom=1\n")
        self.assertEqual((r.returncode, r.stdout.strip()), (0, "setup=[fuel-vpro-setup]"), r.stderr)
        self.assertIn("fuel-vpro-prom-desktop) check=fuel-prom-desktop; vpro_prom=1", self.BOOT)

    def test_the_ioc3_net_checks_are_the_prom_desktop_checks_on_a_tap_device_with_the_origin_350_steps(self):
        for alias, base in (("origin300-net", "origin300-prom-desktop"), ("fuel-net", "fuel-prom-desktop")):
            with self.subTest(alias):
                self.assertIn(f"{alias}) check={base}; net_ip35=1", self.BOOT)
                t = tomllib.loads((CHECKS / f"{alias}.toml").read_text())
                self.assertFalse(t["about"].startswith("Refused"))
                self.assertEqual({b["name"] for b in t["blob"]}, {"guest", "guest1400", "adapter", "host", "host1400"})
                self.assertIn(r"Description[ .]*: SGI IOC3 Ethernet\s+IP Address", {b["name"]: b["re"] for b in t["blob"]}["adapter"])
        self.assertIn("-nic tap,id=n0,ifname=tap0", self.BOOT.split('[ -z "$net_ip35" ] ||')[1].split("\n")[0])
        self.assertIn('"${netns[@]}" python3 "$repo/devarc/run-qemu.py" $runboard', self.BOOT)

    def test_the_ioc3_serial_checks_are_the_prom_desktop_checks_with_a_host_peer_on_port_b(self):
        for alias, base in (("origin300-serial", "origin300-prom-desktop"), ("fuel-serial", "fuel-prom-desktop")):
            with self.subTest(alias):
                self.assertIn(f"{alias}) check={base}; serial_ip35=1", self.BOOT)
                t = tomllib.loads((CHECKS / f"{alias}.toml").read_text())
                self.assertFalse(t["about"].startswith("Refused"))
                self.assertEqual({b["name"] for b in t["blob"]}, {"com1", "trace"})
                self.assertTrue(any("ioc3ser: COM1 is the IOC3's port B" in m["re"] for m in t["marker"]))
                self.assertEqual({s["shot"] for s in t["screen"]}, {"logon-dialog", "desktop"})
        wiring = [l for l in self.BOOT.splitlines() if l.lstrip().startswith('[ -z "$serial_ip35" ] || nt_disk=')]
        self.assertEqual(len(wiring), 1)
        self.assertIn("-chardev socket,id=sb,path=$out/b.sock", wiring[0])
        self.assertIn("-trace sgi_ioc3_serial_write", wiring[0])
        self.assertIn("DEVARC_SERIAL_B=chardev:sb", self.BOOT.split('if [ -n "$serial_ip35" ]; then')[1].split("\n  fi\n")[0])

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

    def test_the_octane_audio_checks_boot_the_setup_disk_and_stage_the_tone_and_audiotool(self):
        self.assertIn("octane-audio|octane2-audio) cp \"$BUILD/tests/audiotool.exe\"", self.BOOT)
        self.assertIn('files="/o/tone.wav /o/audiotool.exe"; record_input', self.BOOT)

    def test_the_octane2_audio_install_check_leaves_a_disk_octane2_audio_can_boot(self):
        self.assertRegex(self.BOOT, r"octane2-audio-install\|[^)]*\) audio_install_disk rad1")
        self.assertRegex(self.BOOT, r"octane2-audio-install\) port=ip30 machine=octane2 mem=256M .* audio=1 install=1")
        # INSTALL_DISK boots must still feed the wave-in input
        self.assertRegex(self.BOOT, r"case \$check in [^\n]*\|octane2-audio[|)][^\n]*record_input ;; esac")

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
        "origin350-setup": ("ip35/setup-origin350", "origin350,nodes=1", "pic-pic-head-0.0", False),
        "origin350-up-setup": ("ip35/setup-origin350-up", "origin350,nodes=1", "pic-pic-head-0.0", False),
        "origin350-server-setup": ("ip35/setup-origin350-server", "origin350,nodes=1", "pic-pic-head-0.0", True),
        "tezro-setup": ("ip35/setup-tezro", "tezro,nodes=1", "pic-pic-xio-f-head-1.0", False),
        "tezro-up-setup": ("ip35/setup-tezro-up", "tezro,nodes=1", "pic-pic-xio-f-head-1.0", False),
        "tezro-audio-up-setup": ("ip35/setup-tezro-audio-up", "tezro,nodes=1", "pic-pic-xio-f-head-1.0", False),
        "tezro-server-setup": ("ip35/setup-tezro-server", "tezro,nodes=1", "pic-pic-xio-f-head-1.0", True),
        "onyx350-setup": ("ip35/setup-onyx350", "onyx350,nodes=1", "pic-pic-head-1.0", False),
        "onyx350-up-setup": ("ip35/setup-onyx350-up", "onyx350,nodes=1", "pic-pic-head-1.0", False),
        "onyx350-server-setup": ("ip35/setup-onyx350-server", "onyx350,nodes=1", "pic-pic-head-1.0", True),
    }

    def shell(self, names, script, **env):
        fn = "".join(re.search(rf"^{n}\(\) \{{\n.*?^\}}\n", self.BOOT, re.S | re.M).group(0) for n in names)
        return subprocess.run(["bash", "-c", f"repo=/r NT_KITS=/k BUILD=/b\n{fn}{script}"], env={**os.environ, **env}, capture_output=True, text=True, check=True).stdout.strip()

    def profile(self, check):
        out = self.shell(("tezro_usb_card", "setup_profile"), f'eval "$(setup_profile {check})"\n'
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
                           ("octane2-vga-setup", "ip30/setup-vga-octane2"), ("octane-vga-mp-setup", "ip30/setup-vga-mp"),
                           ("octane2-vga-mp-setup", "ip30/setup-vga-mp-octane2")):
            self.assertEqual(self.shell(("setup_src",), f"setup_src {check}"), src)
            self.assertEqual(self.shell(("setup_dir",), f"setup_dir {check}"), f"/r/{src}")
            self.assertTrue(self.shell(("setup_cd",), f"setup_cd {check}").endswith("NTWKS40A.iso"))

    def test_the_usb_setup_builds_the_stage_that_describes_the_usb_card_and_the_others_do_not(self):
        p = self.profile("onyx350-usb-setup")
        self.assertEqual((p["machine"], p["nfeatures"], p["ssmp"], p["stage"]), ("onyx350,nodes=1", ",pic,usb-input", "4", "ip35,pic,usb-input"))
        self.assertEqual(self.shell(("setup_src",), "setup_src onyx350-usb-setup"), "ip35/setup-onyx350-usb")
        self.assertIn("-device usb-kbd -device usb-mouse", p["card"], "the stage describes the card, and nothing is plugged into it unless the machine is given a keyboard and a mouse")
        self.assertNotIn("usb-input", self.profile("onyx350-up-setup")["nfeatures"])
        self.assertIn('FEATURES=",pic,vpro,kona-display$([ $check != onyx350-usb ] && [ $check != origin350-usb ] && [ $check != tezro-usb ] || echo ,usb-input)"', self.BOOT)

    def test_the_origin_350_usb_card_is_the_nec_card_at_head_0_device_2_ehci_first_and_the_vga_moves_to_head_1(self):
        card = ("-device nec-ehci,bus=pic-pic-head-0.0,addr=2.2,multifunction=on,id=ehci "
                "-device nec-ohci,bus=pic-pic-head-0.0,addr=2.0,multifunction=on,masterbus=ehci.0,firstport=0 "
                "-device nec-ohci,bus=pic-pic-head-0.0,addr=2.1,multifunction=on,masterbus=ehci.0,firstport=2")
        p = self.profile("origin350-usb-setup")
        self.assertEqual((p["machine"], p["nfeatures"], p["ssmp"], p["smem"], p["stage"]), ("origin350,nodes=1", ",pic,usb-input", "4", "2G", "ip35,pic,usb-input"))
        self.assertEqual(p["card"], f"{card} -device usb-kbd -device usb-mouse -device cirrus-vga,bus=pic-pic-head-1.0,addr=2,romfile=")
        self.assertEqual(self.shell(("setup_src",), "setup_src origin350-usb-setup"), "ip35/setup-origin350-usb")
        # the run check fits the same card and the same keyboard, beside the VGA card in head 1
        self.assertIn(f'case $check in origin350-usb) vgabus=pic-pic-head-1.0 usb_card="{card} -device usb-kbd -device usb-mouse" ;; esac', self.BOOT)
        self.assertIn("romfile= $usb_card\"", self.BOOT)
        self.assertNotIn("usb-input", self.profile("origin350-up-setup")["nfeatures"])

    def test_the_tezro_usb_setup_fits_the_necs_three_functions_in_head_1_device_3_and_the_prom_check_fits_the_same_card(self):
        p = self.profile("tezro-usb-setup")
        self.assertEqual((p["machine"], p["nfeatures"], p["ssmp"], p["smem"], p["stage"]), ("tezro,nodes=1", ",pic,usb-input", "4", "4G", "ip35,pic,usb-input"))
        self.assertEqual(self.shell(("setup_src",), "setup_src tezro-usb-setup"), "ip35/setup-tezro-usb")
        card = p["card"]
        # the bench display keeps device 2, the card takes device 3 of the same head, the EHCI first so the OpenHCI functions can name its bus
        self.assertIn("-device cirrus-vga,bus=pic-pic-xio-f-head-1.0,addr=2,romfile=", card)
        self.assertEqual(re.findall(r"-device (nec-\w+),[^ ]*addr=3\.(\d)", card), [("nec-ehci", "2"), ("nec-ohci", "0"), ("nec-ohci", "1")])
        self.assertIn("addr=3.0,multifunction=on", card)
        self.assertEqual(card.count("masterbus=ehci.0"), 2)
        self.assertIn("-device usb-kbd,bus=ehci.0 -device usb-mouse,bus=ehci.0", card, "nothing is plugged into the card unless the machine is given a keyboard and a mouse")
        # the PROM check boots that disk with the same card, and the Tezro's other checks stay on the PS/2 stage
        self.assertIn("tezro-usb) want=tezro-usb-setup", self.BOOT)
        self.assertIn("case $check in tezro-usb) usb_card=$(tezro_usb_card) ;; esac", self.BOOT)
        self.assertIn("tezro-two-pic-desktop|tezro-mp-prom-desktop|tezro-usb|tezro-audio) machine=tezro", self.BOOT)
        self.assertNotIn("usb-input", self.profile("tezro-up-setup")["nfeatures"])
        self.assertNotIn("nec-", self.profile("tezro-up-setup")["card"])

    def test_the_pic_boards_have_four_processors_the_onboard_isp12160_and_a_bench_vga_card_on_the_bus_their_prom_checks_use(self):
        for check, (_, machine, bus, _) in self.PIC.items():
            with self.subTest(check):
                p = self.profile(check)
                # QEMU takes one memory size per IP53 topology
                mem = {"origin350": "2G", "tezro": "4G", "onyx350": "8G"}[machine.split(",")[0]]
                self.assertEqual((p["port"], p["board"], p["machine"], p["nfeatures"], p["ssmp"], p["smem"], p["isp"], p["scsi"], p["stage"]),
                                 ("ip35", "ip35", machine, ",pic", "4", mem, "", "bus=scsi.0", "ip35,pic"))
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

    def test_the_origin350_audio_setup_adds_a_dm8_in_head_1_device_1_beside_the_bench_card_on_the_uniprocessor_answer_set(self):
        p, base = self.profile("origin350-audio-up-setup"), self.profile("origin350-up-setup")
        self.assertEqual({k: v for k, v in p.items() if k != "card"}, {k: v for k, v in base.items() if k != "card"})
        # head 0 is full (devices 1 to 4 taken, 5 reserved) and device 2 keeps the display; the card has a null audio backend so the Setup run never opens the host's sound
        self.assertEqual(p["card"], base["card"] + " -audiodev none,id=snd0 -device sgi-dm8,bus=pic-pic-head-1.0,addr=1,audiodev=snd0")
        for fn in ("setup_src", "setup_dir"):
            self.assertEqual(self.shell((fn,), f"{fn} origin350-audio-up-setup").removeprefix("/r/"), "ip35/setup-origin350-audio-up")

    def test_the_origin350_audio_check_fits_the_dm8_on_head_1_and_records_a_wav_audiodev_with_the_wav_and_audiotool_on_d(self):
        chain = self.BOOT.split("origin350-audio|onyx350-prom-desktop")[1].split("\nesac\n")[0]
        self.assertIn("[ $check = tezro-audio ] || [ $check = origin350-audio ] || [ $check = onyx350-audio ]", chain)
        self.assertIn('[ $check != origin350-audio ] && [ $check != onyx350-audio ] || nt_disk="$nt_disk -device sgi-dm8,bus=pic-pic-head-1.0,addr=1,audiodev=snd0"', chain)
        # the card is the audiodev's only user: its name is the one the wav recorder gets
        self.assertIn("-audiodev wav,id=snd0,path=$out/audio.wav", chain)
        self.assertIn("origin350-audio) want=origin350-audio-up-setup", self.BOOT.split("ip35_ip30_setup_for() {")[1].split("\n}\n")[0])

    def test_the_audio_check_records_a_wav_audiodev_with_the_wav_and_audiotool_on_d(self):
        chain = self.BOOT.split("tezro-prom-desktop|tezro-two-pic-desktop|tezro-mp-prom-desktop|tezro-audio|tezro-net")[1].split("\nesac\n")[0]
        for text in ("tezro-two-pic-desktop|tezro-mp-prom-desktop|tezro-usb|tezro-audio) machine=tezro", "bench_put /o/tone.wav /o/audiotool.exe", "-audiodev wav,id=snd0,path=$out/audio.wav,out.frequency=48000,out.channels=2",
                     "tezro-audio.script", "export DEVARC_QUIT=1"):
            self.assertIn(text, chain)
        self.assertIn("tezro-audio", self.BOOT.split("ip35_ip30_setup_for() {")[1].split("\n}\n")[0])

    def test_the_onyx350_audio_setup_adds_a_dm8_in_head_1_device_1_beside_the_vga_card_and_installs_from_its_own_answer_set(self):
        p, base = self.profile("onyx350-audio-up-setup"), self.profile("onyx350-up-setup")
        self.assertEqual({k: v for k, v in p.items() if k != "card"}, {k: v for k, v in base.items() if k != "card"})
        # device 2 keeps the display; the card has a null audio backend so the Setup run never opens the host's sound
        self.assertEqual(p["card"], base["card"] + " -audiodev none,id=snd0 -device sgi-dm8,bus=pic-pic-head-1.0,addr=1,audiodev=snd0")
        for fn in ("setup_src", "setup_dir"):
            self.assertEqual(self.shell((fn,), f"{fn} onyx350-audio-up-setup").removeprefix("/r/"), "ip35/setup-onyx350-audio-up")

    def test_the_onyx350_audio_check_is_the_prom_desktop_boot_with_the_dm8_beside_the_vga_card_and_a_wav_audiodev(self):
        chain = self.BOOT.split("tezro-prom-desktop|tezro-two-pic-desktop|tezro-mp-prom-desktop|tezro-audio|tezro-net")[1].split("\nesac\n")[0]
        for text in ("[ $check = onyx350-audio ]", "bench_put /o/tone.wav /o/audiotool.exe", "tezro-audio.script", "export DEVARC_QUIT=1"):
            self.assertIn(text, chain)
        # the check boots the Onyx 350's board and bench VGA card, as onyx350-prom-desktop does
        for text in ("|onyx350-serial|onyx350-audio|tezro-prom-desktop", "onyx350-serial|onyx350-audio) machine=onyx350,nodes=1 smp=4 mem=8G vgabus=pic-pic-head-1.0"):
            self.assertIn(text, self.BOOT)
        self.assertIn("onyx350-audio) want=onyx350-audio-up-setup", self.BOOT.split("ip35_ip30_setup_for() {")[1].split("\n}\n")[0])

    def test_the_fuel_has_one_processor_and_a_vga_card_with_no_other_display(self):
        p = self.profile("fuel-setup")
        self.assertEqual((p["machine"], p["nfeatures"], p["ssmp"], p["smem"], p["scsi"], p["stage"]), ("fuel,nodes=1", ",fuel", "1", "512M", "bus=scsi.0", "ip35,fuel"))
        self.assertEqual(p["card"], "-vga none -device VGA,bus=head-e.0,addr=2,romfile=,vgamem_mb=1")
        self.assertIn("-vga none -device VGA,bus=head-e.0,addr=2,romfile=,vgamem_mb=1", self.BOOT.split("fuel-prom-desktop) port=ip35")[1])

    def test_the_fuels_isp_setup_adds_an_isp1040_card_and_its_disk_to_the_fuel_setup_and_installs_from_the_same_answer_set(self):
        p = self.profile("fuel-isp-setup")
        base = self.profile("fuel-setup")
        self.assertEqual({k: v for k, v in p.items() if k not in ("card", "stage")}, {k: v for k, v in base.items() if k not in ("card", "stage")})
        # head E device 1 is the option slot the IRIX PROM and the HAL's interrupt map use; device 2 keeps the display
        self.assertEqual(p["card"], base["card"] + " -drive if=none,id=d1,file=@ISPDISK@,format=raw,snapshot=on -device qlogic-isp1040,bus=head-e.0,addr=1,id=isp1 -device scsi-hd,bus=isp1.0,scsi-id=1,drive=d1")
        for fn in ("setup_src", "setup_dir"):
            self.assertEqual(self.shell((fn,), f"{fn} fuel-isp-setup").removeprefix("/r/"), "ip35/setup-fuel-isp")

    def test_the_isp_check_boots_the_card_and_its_disk_and_runs_the_batch_file_from_the_system_directory(self):
        self.assertIn("file=$out/isp-disk.raw,format=raw,snapshot=on -device qlogic-isp1040,bus=head-e.0,addr=1,id=isp1 -device scsi-hd,bus=isp1.0,scsi-id=1,drive=d1", self.BOOT)
        self.assertIn("case $check in fuel-head-e-isp) check=fuel-prom-desktop; isp_card=1 ;; esac", self.BOOT)
        # the system volume's letter is not assumed: the batch file lives in %SystemRoot% and lists every letter
        self.assertIn("for %%d in (c d e f g h) do dir %%d:\\ >>%SystemRoot%\\ISP.TXT", self.BOOT)
        self.assertIn("sys_put /o/SYSBENCH.BAT", self.BOOT)
        self.assertIn("-D $out/xbridge-trace.txt -trace sgi_xbridge_irq_pin -trace sgi_xbridge_irq_packet", self.BOOT)
        self.assertIn("SYSBENCH=$([ $check != fuel-isp-setup ] || echo 1)", self.BOOT)
        self.assertIn("sysbench.inf", self.BOOT.split("setup_inputs()")[1].split("setup_build_file")[0])
        script = (HERE / "fuel-head-e-isp.script").read_text()
        self.assertIn("@desktop", script)
        t = tomllib.loads((CHECKS / "fuel-head-e-isp.toml").read_text())
        self.assertEqual({b["name"] for b in t["blob"]}, {"listing", "volume"})
        self.assertIn("--blob volume=$out/isp-listing.txt", self.BOOT)

    def test_the_fuels_audio_setup_adds_a_dm8_in_head_e_device_1_beside_the_vga_card_and_installs_from_its_own_answer_set(self):
        p, base = self.profile("fuel-audio-setup"), self.profile("fuel-setup")
        self.assertEqual({k: v for k, v in p.items() if k != "card"}, {k: v for k, v in base.items() if k != "card"})
        # device 2 keeps the display; the card has a null audio backend so the Setup run never opens the host's sound
        self.assertEqual(p["card"], base["card"] + " -audiodev none,id=snd0 -device sgi-dm8,bus=head-e.0,addr=1,audiodev=snd0")
        for fn in ("setup_src", "setup_dir"):
            self.assertEqual(self.shell((fn,), f"{fn} fuel-audio-setup").removeprefix("/r/"), "ip35/setup-fuel-audio")

    def test_the_fuels_usb_setup_builds_the_stage_that_describes_the_usb_controller_and_adds_the_keyboard_and_mouse_to_the_vga_card(self):
        p, base = self.profile("fuel-usb-setup"), self.profile("fuel-setup")
        self.assertEqual({k: v for k, v in p.items() if k not in ("card", "nfeatures", "stage")}, {k: v for k, v in base.items() if k not in ("card", "nfeatures", "stage")})
        self.assertEqual((p["nfeatures"], p["stage"]), (",fuel,usb-input", "ip35,fuel,usb-input"))
        self.assertEqual(p["card"], base["card"] + " -device usb-kbd -device usb-mouse")
        for fn in ("setup_src", "setup_dir"):
            self.assertEqual(self.shell((fn,), f"{fn} fuel-usb-setup").removeprefix("/r/"), "ip35/setup-fuel-usb")
        self.assertNotIn("usb-input", base["nfeatures"])

    def test_the_fuel_usb_check_is_the_prom_desktop_check_on_the_usb_disk_with_the_usb_stage_and_devices_and_no_mouse_steps(self):
        self.assertIn("case $check in fuel-usb) check=fuel-prom-desktop; usb_fuel=1 ;; esac", self.BOOT)
        self.assertIn('[ -z "$usb_fuel" ] || qemu_extra="$qemu_extra -device usb-kbd -device usb-mouse"', self.BOOT)
        self.assertIn('[ -z "$usb_fuel" ] || nfeatures="$nfeatures,usb-input"', self.BOOT)
        # kbd=1 is what empties the mouse steps
        self.assertRegex(self.BOOT, r"fuel-prom-desktop\) port=ip35 machine=fuel,[^\n]* kbd=1\n")

    def test_the_fuel_audio_check_is_the_prom_desktop_check_on_the_audio_disk_with_the_dm8_and_a_wav_audiodev(self):
        self.assertIn("case $check in fuel-audio) check=fuel-prom-desktop; audio_ip35=1 ;; esac", self.BOOT)
        self.assertIn('[ -z "$audio_ip35" ] || qemu_extra="$qemu_extra -device sgi-dm8,bus=head-e.0,addr=1,audiodev=snd0"', self.BOOT)
        chain = self.BOOT.split('  audio_check=""\n  if [ -n "$audio_ip35" ]; then')[1].split("\n  fi\n")[0]
        for text in ("bench_put /o/tone.wav /o/audiotool.exe", "tezro-audio.script", "export DEVARC_QUIT=1", "shots=\"\" keys=\"\""):
            self.assertIn(text, chain)
        self.assertIn("-audiodev wav,id=snd0,path=$out/audio.wav,out.frequency=48000,out.channels=2 ${BOOT_QEMU_EXTRA:-}", self.BOOT.split('[ -z "$audio_check" ] ||')[1].split("\n")[0])

    def test_the_head_e_summary_counts_the_packets_of_widget_14(self):
        line = next(l for l in self.BOOT.splitlines() if "sgi_xbridge_irq_packet/" in l and "awk" in l)
        prog = line.split("awk '")[1].split("' \"$out")[0]
        trace = "\n".join([
            "sgi_xbridge_irq_packet vtime 100 source_widget 14 pin 1 set 1 host 0x20010 target_widget 10",
            "sgi_xbridge_irq_packet vtime 200 source_widget 14 pin 1 set 0 host 0x20010 target_widget 10",
            "sgi_xbridge_irq_packet vtime 300 source_widget 15 pin 1 set 1 host 0x20019 target_widget 10",
            "sgi_xbridge_irq_pin vtime 400 source_widget 14 pin 1 1->0 status 0 enable 2 mode 255",
        ]) + "\n"
        out = subprocess.run(["awk", prog], input=trace, capture_output=True, text=True, check=True).stdout
        self.assertEqual(out, "head E packets: 1 set, 1 clear, last at vtime 200 ns\n")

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
        self.assertEqual((p["machine"], p["nfeatures"], p["ssmp"], p["stage"]), ("fuel,nodes=1", ",fuel,vpro", "1", "ip35,fuel,vpro"))
        self.assertEqual(p["card"], "-device sgi-odyssey,slot=widget-13,product=v12")
        self.assertIn('qemu_extra="-device sgi-odyssey,slot=widget-13,product=v12"', self.BOOT)

    def test_the_pic_boards_vpro_setups_have_the_v12_at_widget_12_and_no_cirrus_card(self):
        for check, machine in (("tezro-vpro-up-setup", "tezro,nodes=1"), ("onyx350-vpro-up-setup", "onyx350,nodes=1")):
            with self.subTest(check):
                p = self.profile(check)
                self.assertEqual((p["machine"], p["nfeatures"], p["ssmp"], p["stage"]), (machine, ",pic,vpro", "4", "ip35,pic,vpro"))
                self.assertEqual(p["card"], "-device sgi-odyssey,slot=widget-12,product=v12")
        self.assertNotIn("no stage or QEMU slot starts one there", self.BOOT)

    def test_the_onyx_350_pipe_setup_has_the_pipe_at_widget_10_and_no_cirrus_card(self):
        p = self.profile("onyx350-kona-up-setup")
        self.assertEqual((p["machine"], p["nfeatures"], p["ssmp"], p["stage"]), ("onyx350,nodes=1", ",pic,kona-display", "4", "ip35,pic,kona-display"))
        self.assertEqual(p["card"], "-device sgi-kona,slot=widget-10,product=ir4")

    def test_the_onyx_350_pipe_desktop_takes_the_stage_route_since_the_stock_prom_is_silent_with_a_pipe(self):
        self.assertIn("  onyx350-kona-desktop) want=onyx350-kona-up-setup ;;", self.BOOT)
        self.assertIn('onyx350-kona-desktop) nfeatures=",pic,kona-display" ;;', self.BOOT)
        self.assertIn('qemu_extra="-device sgi-kona,slot=widget-10,product=ir4" ;;', self.BOOT)
        branch = [l for l in self.BOOT.splitlines() if l.startswith("case $check in origin350-prom-stage|")][0]
        self.assertNotIn("onyx350-kona-desktop", branch)
        self.assertNotIn("shim:", (CHECKS / "onyx350-kona-desktop.toml").read_text())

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
                # the rates QEMU derives from the divisors follow each model's UART clock, so only the divisor bytes are shared
                shared = lambda t: [b for b in t["blob"] if b["name"] != "trace" or "baudrate" not in b["re"]]
                self.assertEqual(shared(got), shared(want))
                self.assertIn(desk.split("-")[0], got["run"])
        self.assertIn('serialtest" script "$out" "$here/checks/$toml.toml" "$here/checks/$toml.toml"', self.BOOT)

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
        for check, machine, smem, ssmp in (("octane-vga-setup", "octane", "128M", "1"), ("octane2-vga-setup", "octane2", "256M", "1"), ("octane-vga-mp-setup", "octane", "128M", "2"),
                                           ("octane2-vga-mp-setup", "octane2", "256M", "2")):
            p = self.profile(check)
            self.assertEqual((p["machine"], p["smem"], p["ssmp"], p["nfeatures"], p["card"], p["stage"]), (machine, smem, ssmp, "", fixture, "ip30"), check)
        self.assertIn("qemu_extra=\"-device VGA,bus=pci,addr=5,romfile=\"", self.BOOT)

    def test_an_octane_setup_run_gets_a_writable_boot_flash_for_the_boot_variables_and_no_other_board_does(self):
        branch = re.search(r"^case \$check in origin200-setup\|.*?^esac\n", self.BOOT, re.S | re.M).group(0)
        self.assertIn("DEVARC_IP30_PFLASH=$([ $board != ip30 ] || echo 1)", branch)
        out = subprocess.run(["bash", "-c", "board=ip30; printf '[%s]' $([ $board != ip30 ] || echo 1); board=ip35; printf '[%s]' $([ $board != ip30 ] || echo 1)"], capture_output=True, text=True).stdout
        self.assertEqual(out, "[1][]")

    def test_each_machine_has_its_own_hal(self):
        for check, hal in (("origin350-setup", "ip35"), ("tezro-server-setup", "ip35"), ("fuel-setup", "ip35"), ("origin350-mp-prom-desktop", "ip35"), ("octane-setup", "ip30"), ("octane2-setup", "ip30"), ("octane-vga-mp-setup", "ip30"), ("octane2-vga-mp-setup", "ip30")):
            self.assertEqual(self.shell(("setup_default_hal",), f"setup_default_hal {check}"), f"/b/hals/{hal}.dll", check)

    def test_the_setup_branch_runs_all_nine_on_the_board_the_profile_names(self):
        head = re.search(r"^case \$check in (origin200-setup\|[^)]*)\)\n  # Setup on the Origin 200", self.BOOT, re.M).group(1).split("|")
        for check in list(self.PIC) + ["fuel-setup", "octane-setup", "octane2-setup", "octane-vga-setup", "octane2-vga-setup", "octane-vga-mp-setup", "octane2-vga-mp-setup"]:
            self.assertIn(check, head)
        branch = re.search(r"^case \$check in origin200-setup\|.*?^esac\n", self.BOOT, re.S | re.M).group(0)
        self.assertIn('python3 "$repo/devarc/run-qemu.py" $runboard "$QEMU" "$flash"', branch)
        self.assertIn('runboard=$board flash=$out/devarc/flash-$board.bin', branch)
        self.assertIn("DEVARC_MACHINE=$machine DEVARC_MEM=$smem DEVARC_SMP=$ssmp", branch)

    def test_the_octane_mp_desktops_ask_for_two_processors_and_the_run_passes_them_on(self):
        start, end = self.BOOT.index("o2k_rad4km="), self.BOOT.index('*) echo "boot: unknown check')
        for check, machine, mem in (("octane-mp-desktop", "octane", "128M"), ("octane2-mp-desktop", "octane2", "256M")):
            script = f'check={check}; out=/o; secs=1\n{self.BOOT[start:end]}esac\necho "$machine|$smp|$mp|$port|$mem"'
            self.assertEqual(subprocess.run(["bash", "-c", script], capture_output=True, text=True, env={**os.environ, "SMP": ""}).stdout.strip(), f"{machine}|2|1|ip30|{mem}", check)
            self.assertEqual(subprocess.run(["bash", "-c", script], capture_output=True, text=True, env={**os.environ, "SMP": "4"}).stdout.strip(), f"{machine}|4|1|ip30|{mem}", check)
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
        self.assertIn("NVRAM checksum is incorrect", prom["marker"][0]["re"])
        self.assertIn("entered from the PROM", prom["marker"][1]["re"])

    def test_the_octane2_prom_desktop_boots_octane2_desktops_disk_through_the_octane_prom_route(self):
        port, machine, mem, serial, extra = self.octane_profile("octane2-prom-desktop")
        self.assertEqual((port, machine, mem, serial), ("ip30", "octane2", "256M", ""))
        self.assertIn("-device VGA,bus=pci,addr=5,romfile=", extra)
        self.assertNotRegex(self.BOOT, r"(?m)^octane2-prom-desktop\) .* prom=1$")  # the PROM route is every Octane check's default
        desk = tomllib.loads((CHECKS / "octane2-desktop.toml").read_text())
        prom = tomllib.loads((CHECKS / "octane2-prom-desktop.toml").read_text())
        self.assertEqual(prom["screen"], desk["screen"])
        self.assertEqual(prom["begin_logon"], desk["begin_logon"])
        self.assertEqual(prom["fact"], desk["fact"])
        self.assertIn("entered from the PROM", prom["marker"][0]["re"])
        self.assertIn("CPU R12000", prom["marker"][1]["re"])

    def test_an_octane_setup_run_seeds_the_system_partition_in_the_flash_pds_and_takes_extra_qemu_arguments(self):
        # the stage cannot write the PDS, and Setup stops at "No valid system partitions" without SystemPartition there
        self.assertIn("DEVARC_IP30_PDS=$([ $board != ip30 ] || echo 'SystemPartition=scsi(0)disk(1)rdisk(0)partition(1)')", self.BOOT)
        self.assertIn("-device scsi-cd,$scsi,scsi-id=4,drive=c0 $card $shim_disk $iso_nics $qemu_extra ${BOOT_QEMU_EXTRA:-}", self.BOOT)

    def test_the_octane_stop_check_boots_octane_desktops_machine_and_ends_on_the_hals_stop_line(self):
        port, machine, mem, serial, extra = self.octane_profile("octane-stop")
        self.assertEqual((port, machine, mem, serial), ("ip30", "octane", "128M", ""))
        self.assertIn("-device VGA,bus=pci,addr=5,romfile=", extra)
        self.assertRegex(self.BOOT, r"(?m)^  octane-stop\)\n.*\n    secs=\$\{SECS:-1800\}\n    export DEVARC_UNTIL_LOG='STOP: c000021a' DEVARC_QUIT=1 ;;$")
        desk = tomllib.loads((CHECKS / "octane-desktop.toml").read_text())
        stop = tomllib.loads((CHECKS / "octane-stop.toml").read_text())
        self.assertEqual(stop["begin_logon"], desk["begin_logon"])
        self.assertEqual(stop["screen"], [s for s in desk["screen"] if s.get("proof") is None and s["shot"] in ("logon-dialog", "desktop")])
        self.assertEqual(stop["marker"][-1]["re"], r"STOP: c000021a \{Fatal System Error\}")
        self.assertFalse((CHECKS / "octane-stop7b.toml").exists())

    def test_the_octane_net_check_puts_the_iocs_ethernet_on_a_tap_device_and_captures_it(self):
        port, machine, mem, serial, extra = self.octane_profile("octane-net")
        self.assertEqual((port, machine, mem, serial), ("ip30", "octane", "128M", "net"))
        self.assertIn("-nic tap,id=n0,ifname=tap0,script=,downscript=", extra)
        self.assertIn("filter-dump,id=fd,netdev=n0,file=/o/net.pcap", extra)
        self.assertIn("-device VGA,bus=pci,addr=5,romfile=", extra)
        self.assertIn('"$here/netns" python3 "$repo/devarc/run-qemu.py" ip30', self.BOOT)
        # the answer sets use 198.51.100.x, which NT's TCP/IP setup accepts
        self.assertIn('\n  net=198.51.100; ', self.BOOT)
        self.assertIn('"$here/bootcheck" pcap "$out/net.pcap" --guest 198.51.100.2 --host 198.51.100.1 --count 10 --guest-mac', self.BOOT)
        self.assertIn('Reply from $net_re\\\\.1: bytes=32', self.BOOT)

    def test_the_octane_serial_check_puts_port_b_on_a_host_socket_and_sends_the_pattern_to_d(self):
        port, machine, mem, serial, extra = self.octane_profile("octane-serial")
        self.assertEqual((port, machine, mem, serial), ("ip30", "octane", "128M", "peer"))
        self.assertNotIn("-nic", extra)
        self.assertIn("DEVARC_SERIAL_B=chardev:sb", self.BOOT)
        self.assertIn("-trace sgi_ioc3_serial_write,file=$out/trace.txt", self.BOOT)
        # the batch file starts from the bench INF's Run value, as origin2000-serial's: no key is typed
        self.assertRegex(self.BOOT, r'(?m)^    octane-serial\|octane2-serial\) "\$here/serialtest" pattern "\$out" >/dev/null; "\$here/serialtest" batch "\$out"\n\s+bench_batch "\$out/BENCH\.BAT" \'D:\\SERIAL\.BAT\'; batch=1; files="/o/PAT\.BIN /o/SERIAL\.BAT" ;;$')
        start = self.BOOT.index('DEVARC_SERIAL_B=chardev:sb DEVARC_MACHINE=$machine')
        branch = self.BOOT[self.BOOT.rindex("else", 0, start):start]
        self.assertIn('serialtest" batchscript "$out" "$here/checks/$toml.toml"', branch)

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

    def test_the_octane2_net_and_serial_checks_are_the_octanes_on_the_octane2s_machine_and_setup_disk(self):
        for kind, serial in (("net", "net"), ("serial", "peer")):
            octane, octane2 = self.octane_profile(f"octane-{kind}"), self.octane_profile(f"octane2-{kind}")
            self.assertEqual(octane2[:4], ["ip30", "octane2", "256M", serial])
            self.assertEqual(octane2[4], octane[4])
            a, b = (tomllib.loads((CHECKS / f"{n}.toml").read_text()) for n in (f"octane-{kind}", f"octane2-{kind}"))
            self.assertEqual(b["run"], f"tools/bootcheck/boot octane2-{kind}")
            self.assertEqual(b["marker"][0]["re"], a["marker"][0]["re"].replace("RAM 128 MiB", "RAM 256 MiB"))
            self.assertEqual(b["marker"][1]["re"], r"board Octane \(IP30\), CPU R12000, RAM 255 MiB")
            self.assertEqual(b["marker"][2:], a["marker"][2:])
            for key in set(a) - {"name", "about", "run", "marker"}:
                self.assertEqual(b[key], a[key], key)
        self.assertIn("octane-serial|octane2-serial) \"$here/serialtest\" pattern", self.BOOT)

    def test_the_octane2_net_check_asks_for_its_own_station_address_and_the_capture_must_carry_it(self):
        stations = {}
        for check in ("octane-net", "octane2-net"):
            line = re.search(rf"^{check}:\*\) station_mac=(\S+) ;;$", self.BOOT, re.M)
            stations[check] = line.group(1)
            self.assertRegex(stations[check], r"^08:00:69:0e:9a:[0-9a-f]{2}$")
        self.assertEqual(len(set(stations.values())), 2)


class NetAddressCheckTest(unittest.TestCase):
    BOOT = (HERE / "boot").read_text()
    OVERRIDES = ("indy", "indigo2", "o2", "octane", "origin200", "origin300", "fuel", "origin350", "tezro", "onyx350")

    def test_an_override_check_is_its_net_check_under_its_own_name(self):
        aliased = re.search(r"(?m)^(\S+)\)\n  station_override=\S+ check=\$\{check%-address-override\}", self.BOOT).group(1).split("|")
        self.assertEqual(sorted(aliased), sorted(f"{m}-net-address-override" for m in self.OVERRIDES))
        for m in self.OVERRIDES:
            base, over = (tomllib.loads((CHECKS / f"{m}-net{x}.toml").read_text()) for x in ("", "-address-override"))
            self.assertEqual(over["name"], f"{m}-net-address-override")
            self.assertEqual(over["run"], base["run"].replace(f"boot {m}-net", f"boot {m}-net-address-override"))
            self.assertEqual({k: v for k, v in over.items() if k not in ("name", "about", "run")},
                             {k: v for k, v in base.items() if k not in ("name", "about", "run")}, m)

    def station(self, check, net_ip35=""):
        block = re.search(r"(?ms)^case \$check:\$net_ip35 in\n.*?^esac$", self.BOOT).group(0)
        script = f'check={check} net_ip35={net_ip35}\n{block}\nprintf %s "$station_mac"'
        return subprocess.run(["bash", "-euc", script], capture_output=True, text=True, check=True).stdout

    def test_every_net_check_has_a_station_address_and_other_checks_none(self):
        for check in ("indy-net", "indigo2-net", "o2-net", "octane-net", "octane2-net", "origin200-net", "origin2000-net", "origin2000-mp2-net",
                      "onyx2-net", "origin350-net", "tezro-net", "onyx350-net"):
            self.assertRegex(self.station(check), r"^08:00:69(:[0-9a-f]{2}){3}$", check)
        for check in ("origin300-prom-desktop", "fuel-prom-desktop"):
            self.assertRegex(self.station(check, "1"), r"^08:00:69(:[0-9a-f]{2}){3}$", check)
            self.assertEqual(self.station(check), "", check)

    def test_every_qemu_net_run_gives_its_machine_the_address_and_checks_it_on_the_wire(self):
        for given in ("DEVARC_MACHINE=$machine,mac=$station_mac", "DEVARC_MACHINE=${machine:-origin200},mac=$station_mac", "drive=d0 -machine mac=$station_mac -nic tap"):
            self.assertIn(given, self.BOOT)
        self.assertEqual(self.BOOT.count("-machine mac=$station_mac -nic tap"), 3)
        self.assertIn('[ -z "$net_check" ] || net_pcap', self.BOOT)
        self.assertIn('[ -z "$station_mac" ] || [ $port = ip22 ] || net_pcap', self.BOOT)
        self.assertEqual(len(re.findall(r'bootcheck" pcap ', self.BOOT)), 1)

    def test_a_wrong_source_address_fails_the_run_and_the_override_is_the_one_wanted(self):
        fn = re.search(r"(?ms)^net_pcap\(\) \{\n.*?^\}$", self.BOOT).group(0)
        # the build image has no uv, which bootcheck's first line starts it with
        fn = fn.replace('"$here/bootcheck"', f'"{sys.executable}" "$here/bootcheck"')
        with tempfile.TemporaryDirectory() as d:
            frames = []
            for i in range(10):
                for a, b, t, ident in ((2, 1, 8, 1), (1, 2, 0, 1), (1, 2, 8, 7), (2, 1, 0, 7)):
                    f = bytearray(echo_frame((198, 51, 100, a), (198, 51, 100, b), t, ident, i))
                    f[6:12] = bytes.fromhex("020000aabbcc" if a == 2 else "0a0000000001")
                    frames.append(bytes(f))
            pathlib.Path(d, "net.pcap").write_bytes(pcap(frames))
            for override, want in (("02:00:00:aa:bb:cc", ""), ("", " --failed pcap")):
                script = f'here={HERE} out={d} failed= station_mac=08:00:69:0e:9a:14 station_override={override}\n{fn}\nnet_pcap >/dev/null\nprintf %s "$failed"'
                r = subprocess.run(["bash", "-euc", script], capture_output=True, text=True, check=True)
                self.assertEqual(r.stdout, want, r.stderr + pathlib.Path(d, "pcap.txt").read_text())


class O2SceneEndTest(unittest.TestCase):
    def test_scene_checks_end_on_the_programs_last_serial_line_not_a_fixed_wait(self):
        boot = (HERE / "boot").read_text()
        i = boot.index("secs=${SECS:-3000} DEVARC_STOP_AFTER=15")
        block = boot[i:i + 500]
        self.assertIn('o2-gdi-scene-*) DEVARC_UNTIL_LOG="gdi geometry cx="', block)
        self.assertIn('DEVARC_UNTIL_LOG="gl geometry cx=1280 cy=1024"', block)
        # glscene.exe's tri mode ends on its frame-hash line and prints no geometry line, so waiting for one runs to the cap
        self.assertIn('o2-gl-tri) DEVARC_UNTIL_LOG="gl tri frame hash="', block)
        self.assertNotIn("DEVARC_STOP_AFTER=100", boot)
        # the last lines the programs print
        self.assertIn('o.s("gdi geometry")', (HERE.parent.parent / "drivers/gdiscene/src/app.rs").read_text())
        self.assertIn('o.s("gl geometry")', (HERE.parent.parent / "drivers/glscene/src/lib.rs").read_text())


class O2HalMarkersTest(unittest.TestCase):
    """The O2 HAL writes no banner and no restart line; the checks read the registry export in FACTS.TXT instead."""
    ROOT = HERE.parent.parent
    HAL_KEY = r"hkey_local_machine\\hardware\\resourcemap\\hardware abstraction layer\\windo2 hal \(ip32\)"

    def o2_checks(self):
        return {f.stem: tomllib.loads(f.read_text()) for f in CHECKS.glob("o2-*.toml")}

    def test_no_o2_check_waits_for_a_line_the_hal_writes(self):
        for name, c in self.o2_checks().items():
            for m in c.get("marker", []):
                self.assertNotRegex(m["re"], r"(?i)windo2 HAL|cold reset", name)

    def test_the_hal_source_prints_neither_the_banner_nor_the_restart_marker(self):
        src = "".join(p.read_text() for p in (self.ROOT / "ip32/hal/src").glob("*.rs"))
        for text in ("windo2 HAL:", "CRIME id", "banner::banner", "rule_line"):
            self.assertNotIn(text, src)

    def test_every_o2_check_with_facts_wants_the_hal_key_the_hal_reports(self):
        checked = 0
        for name, c in self.o2_checks().items():
            # the desktop and Setup checks count processors; a driver check's facts (o2-serial) read something else
            if any("centralprocessor" in f.get("keys", "") for f in c.get("fact", [])):
                self.assertIn(self.HAL_KEY, [f.get("keys") for f in c["fact"]], name)
                checked += 1
        self.assertGreaterEqual(checked, 6)

    def test_the_facts_batch_exports_the_key_the_hal_reports_under(self):
        bat = (self.ROOT / "tools/ntsetup/bench/facts.bat").read_text()
        self.assertIn('regedit /e %SystemRoot%\\FACTS5.REG "HKEY_LOCAL_MACHINE\\HARDWARE\\RESOURCEMAP\\Hardware Abstraction Layer"', bat)

    def test_the_facts_batch_exports_the_video_devices_that_started(self):
        bat = (self.ROOT / "tools/ntsetup/bench/facts.bat").read_text()
        self.assertIn('regedit /e %SystemRoot%\\FACTS6.REG "HKEY_LOCAL_MACHINE\\HARDWARE\\DEVICEMAP\\VIDEO"', bat)

    def test_a_video_device_fact_names_the_miniport_that_is_video0_and_fails_for_another_or_a_second_device(self):
        key = "HKEY_LOCAL_MACHINE\\HARDWARE\\DEVICEMAP\\VIDEO"
        export = (f"==== registry\nREGEDIT4\n\n[{key}]\n"
                  '"MaxObjectNumber"=dword:00000000\n"\\\\Device\\\\Video0"="\\\\Registry\\\\Machine\\\\System\\\\ControlSet001\\\\Services\\\\rad4\\\\Device0"\n\n==== end\n')
        fact = dict(key=key, name="\\Device\\Video0", value_re=r"(?i)\\Registry\\Machine\\System\\(CurrentControlSet|ControlSet001)\\Services\\rad4\\Device0")
        none = dict(re=r'^"\\\\Device\\\\Video1"', absent=True)
        self.assertEqual(bc.facts_problems({"fact": [fact, none]}, export), [])
        self.assertEqual(len(bc.facts_problems({"fact": [fact]}, export.replace("rad4", "vga"))), 1)
        self.assertEqual(len(bc.facts_problems({"fact": [none]}, export.replace("Video0", "Video1"))), 1)

    def test_the_hal_key_fact_matches_an_export_with_the_key_and_fails_without_it(self):
        export = ("==== registry\nREGEDIT4\n\n[HKEY_LOCAL_MACHINE\\HARDWARE\\RESOURCEMAP\\Hardware Abstraction Layer\\Windo2 HAL (IP32)]\n"
                  '".Raw"=hex(8):01,00\n\n==== end\n')
        fact = dict(keys=self.HAL_KEY, count=1)
        self.assertEqual(bc.facts_problems({"fact": [fact]}, export), [])
        self.assertEqual(len(bc.facts_problems({"fact": [fact]}, export.replace("Windo2", "Other"))), 1)


class O2MemoryMarkerTest(unittest.TestCase):
    """The O2 runs with 1 GiB; a kernel that is handed only the first bank, or only what KSEG0 reaches, must fail the check."""
    CHECKS = ("o2-prom-desktop", "o2-setup")
    BANNER_MB = {"o2-prom-desktop": 1015, "o2-setup": 1015}  # what the kernel counts: the layer in the PROM keeps 9 MiB back

    def banner_markers(self, name):
        c = tomllib.loads((CHECKS / (name + ".toml")).read_text())
        return [m["re"] for m in c.get("marker", []) if "System Processor" in m["re"]]

    def test_the_banner_marker_wants_the_memory_above_the_first_256_mib(self):
        for name in self.CHECKS:
            res = self.banner_markers(name)
            self.assertEqual(len(res), 1, name)
            self.assertRegex(f"1 System Processor [{self.BANNER_MB[name]} MB Memory] ", res[0], name)
            for size in (119, 124, 128, 254, 256, 512, 1014, 1016, 1019, 1021, 1024):
                self.assertNotRegex(f"1 System Processor [{size} MB Memory] ", res[0], f"{name} {size}")

    REPORT = ("==== end\n==== winmsd\nMemory Report\n----------\nHandles: 871\n \nPhysical Memory (K)\n   Total: %s\n   Available: 973,088\n"
              " \nKernel Memory (K)\n   Total: 22,252\n\n==== winmsd-end\n")

    def test_the_memory_fact_reads_winmsds_physical_total_and_fails_on_a_smaller_machine(self):
        for name in self.CHECKS:
            c = tomllib.loads((CHECKS / (name + ".toml")).read_text())
            facts = [f for f in c["fact"] if f.get("section") == "winmsd"]
            self.assertEqual(len(facts), 1, name)
            self.assertEqual(bc.facts_problems({"fact": facts}, self.REPORT % "1,048,576"), [], name)
            for total in ("131,072", "262,144", "973,088", "22,252"):
                self.assertEqual(len(bc.facts_problems({"fact": facts}, self.REPORT % total)), 1, f"{name} {total}")


class OctaneMemoryVariantTest(unittest.TestCase):
    """The Octane checks ran 128 MiB and 256 MiB. The memory variants run the PROM route with 512 MiB: the model's widget windows hide the RAM above 256 MiB, so
    NT must be given 255 MiB, not the 512 MiB the record lists (offered, it was a STOP 0x2E on a page-table page taken from the hidden bank)."""
    BOOT = (HERE / "boot").read_text()
    CHECKS = ("octane-prom-memory", "octane2-prom-memory")
    REPORT = ("==== end\n==== winmsd\nMemory Report\n----------\nHandles: 871\n \nPhysical Memory (K)\n   Total: %s\n   Available: 217,088\n"
              " \nKernel Memory (K)\n   Total: 22,252\n\n==== winmsd-end\n")

    def profile(self, check):
        start, end = self.BOOT.index("o2k_rad4km="), self.BOOT.index('*) echo "boot: unknown check')
        script = f'check={check}; out=/o; secs=1\n{self.BOOT[start:end]}esac\necho "$port|$machine|$mem|$qemu_extra"'
        return subprocess.run(["bash", "-c", script], capture_output=True, text=True, env={**os.environ, "SECS": ""}).stdout.strip().split("|")

    def test_the_octane_gets_two_256_mib_banks_and_the_octane2_one_512_mib_bank_through_the_prom_route(self):
        port, machine, mem, _ = self.profile("octane-prom-memory")
        self.assertEqual((port, machine, mem), ("ip30", "octane,bank0-size=268435456,bank1-size=268435456", "512M"))
        self.assertEqual(self.profile("octane2-prom-memory")[:3], ["ip30", "octane2", "512M"])

    def test_each_check_asserts_what_the_layer_reads_what_it_offers_and_nts_own_count(self):
        for name, cpu in (("octane-prom-memory", "R10000"), ("octane2-prom-memory", "R12000")):
            c = tomllib.loads((CHECKS / (name + ".toml")).read_text())
            self.assertEqual(c["run"], f"tools/bootcheck/boot {name}")
            res = [m["re"] for m in c["marker"]]
            self.assertIn("entered from the PROM: layer [0-9]+ bytes, RAM 512 MiB from its bank descriptors", res)
            self.assertIn("RAM from 256 MiB up lies under the widget windows: not offered", res)
            self.assertIn(rf"board Octane \(IP30\), CPU {cpu}, RAM 255 MiB", res)
            banner = [r for r in res if "System Processor" in r]
            self.assertEqual(len(banner), 1, name)
            self.assertRegex("1 System Processor [255 MB Memory] ", banner[0], name)
            for mb in (128, 254, 256, 300, 511, 512):
                self.assertNotRegex(f"1 System Processor [{mb} MB Memory] ", banner[0], f"{name} {mb}")
            facts = [f for f in c["fact"] if f.get("section") == "winmsd"]
            self.assertEqual(len(facts), 1, name)
            self.assertEqual(bc.facts_problems({"fact": facts}, self.REPORT % "262,144"), [], name)
            for total in ("131,072", "261,120", "262,145", "523,264", "524,288", "217,088", "22,252"):
                self.assertEqual(len(bc.facts_problems({"fact": facts}, self.REPORT % total)), 1, f"{name} {total}")

    def test_the_variants_are_the_prom_desktops_otherwise(self):
        for variant, base in (("octane-prom-memory", "octane-prom-desktop"), ("octane2-prom-memory", "octane2-desktop")):
            a, b = (tomllib.loads((CHECKS / f"{n}.toml").read_text()) for n in (base, variant))
            self.assertEqual(b["screen"], a["screen"], variant)
            self.assertEqual(b["fact"][:len(a["fact"])], a["fact"], variant)
            self.assertEqual(b["begin_logon"], a["begin_logon"], variant)


class O2PoweroffTest(unittest.TestCase):
    """o2-poweroff passes only when QEMU quits by itself with status 0; a run the harness ended, or a crash, fails."""
    BOOT = (HERE / "boot").read_text()
    CHECK = tomllib.loads((CHECKS / "o2-poweroff.toml").read_text())

    def blob_problems(self, text):
        with tempfile.TemporaryDirectory() as d:
            f = pathlib.Path(d) / "exit.txt"
            f.write_text(text)
            log = pathlib.Path(d) / "log"
            log.write_text("")
            return [p for p in bc.verify({"blob": self.CHECK["blob"]}, log, {}, {"exit": f}) if "blob" in p]

    def test_a_clean_exit_after_the_request_passes(self):
        self.assertEqual(self.blob_problems("qemu exited by itself with status 0 41 s after the shutdown request\n"), [])

    def test_a_qemu_the_run_had_to_end_a_crash_and_a_script_that_stopped_short_fail(self):
        for text in ("qemu still running 2900 s after the shutdown request\n",
                     "qemu exited by itself with status -11 41 s after the shutdown request\n",
                     "qemu exited by itself with status 1 41 s after the shutdown request\n",
                     "qemu not asked to quit: the script ended before the shutdown request\n"):
            with self.subTest(text):
                self.assertEqual(len(self.blob_problems(text)), 1)

    def test_the_hal_line_for_a_supply_that_stayed_on_is_forbidden(self):
        self.assertIn({"re": "Power supply did not shut down"}, self.CHECK["absent"])

    def test_the_check_waits_for_no_hal_banner_and_reads_the_power_down_value(self):
        for m in self.CHECK["marker"]:
            self.assertNotRegex(m["re"], r"(?i)windo2 HAL|cold reset")
        self.assertIn("PowerdownAfterShutdown", [f.get("name") for f in self.CHECK["fact"]])

    def test_boot_shuts_down_after_the_facts_and_waits_for_qemu_to_quit(self):
        i = self.BOOT.index("if [ $check = o2-poweroff ]; then")
        block = self.BOOT[i:self.BOOT.index("fi ;;", i)]
        self.assertGreater(i, self.BOOT.index("    proof_stage\n"))
        self.assertIn("|key ctrl-esc|", block)
        self.assertIn("|key u|", block)
        self.assertTrue(block.index("|key u|") < block.index("|key ret"))
        self.assertIn("DEVARC_EXPECT_EXIT=$out/exit.txt", block)
        self.assertIn("--blob exit=$out/exit.txt", block)


class Ip22SecondScsiTest(unittest.TestCase):
    """indigo2-setup wants the HPC3's second SCSI port in NT's hardware tree; the Indy has one port and asks for none."""
    SCSI = "[HKEY_LOCAL_MACHINE\\HARDWARE\\DESCRIPTION\\System\\ScsiAdapter\\{n}]\n\"Identifier\"=\"WD33C93\"\n\n"

    def problems(self, name, adapters):
        check = bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())
        text = "==== registry\nREGEDIT4\n\n" + "".join(self.SCSI.format(n=n) for n in range(adapters)) + "==== end\n"
        return [p for p in bc.facts_problems(check, text) if "ScsiAdapter" in p or "scsiadapter" in p]

    def test_indigo2_setup_passes_with_both_adapters_and_fails_with_one(self):
        self.assertEqual(self.problems("indigo2-setup", 2), [])
        self.assertTrue(self.problems("indigo2-setup", 1))

    def test_indigo2_setup_wants_the_second_port_claimed_in_winmsds_report(self):
        check = bc.tomllib.loads((HERE / "checks" / "indigo2-setup.toml").read_text())
        report = "==== winmsd\nWd33c93                            1     0 0x00000000\nWd33c93                         0x1fbc4000  0x00000400\n"
        second = "Wd33c93                            2     0 0x00000000\nWd33c93                         0x1fbc8000  0x00000400\n"
        mine = lambda text: [p for p in bc.facts_problems(check, text) if "Wd33c93" in p]
        self.assertEqual(len(mine(report + "==== winmsd-end\n")), 2, "one port claimed")
        self.assertEqual(mine(report + second + "==== winmsd-end\n"), [])

    def test_indy_setup_names_no_scsi_adapter(self):
        self.assertNotIn("ScsiAdapter", (HERE / "checks" / "indy-setup.toml").read_text())


class Ip22SecondScsiDiskTest(unittest.TestCase):
    """indigo2-scsi2-disk: a disk on the HPC3's second SCSI port, listed and read by the stage, copied by NT, compared by the host."""
    BOOT = (HERE / "boot").read_text()
    GOOD_LOG = "\n".join(["shoji PROM (Indigo2, little-endian): handing over to the ARC layer", "board Indigo2 (IP22), CPU R4400, RAM 256 MiB", "scsi(0) target 2: QEMU HARDDISK 4096 MiB, 512-byte blocks",
                          "scsi(1) target 2: QEMU HARDDISK 16 MiB, 512-byte blocks", "scsi(1) target 2: sector 0 read, MBR signature 55aa",
                          "Windigo2 HAL (IP22 Indigo2): MC rev 3, IOC 1.2, R4400SC, Count 74999000 Hz", "Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381", "1 System Processor ["])
    LISTING = " Volume in drive E is IP22SCSI2\n 1,048,576 SCSI2.TXT\n        1 file(s) copied.\n"
    SAME = "SCSI2.OUT sha256 " + "ab" * 32 + "\nSCSI2.TXT sha256 " + "ab" * 32 + "\n"

    def problems(self, log=GOOD_LOG, listing=LISTING, compare=SAME):
        check = bc.tomllib.loads((HERE / "checks" / "indigo2-scsi2-disk.toml").read_text())
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            (d / "serial.log").write_text(log)
            (d / "listing").write_text(listing)
            (d / "compare").write_text(compare)
            got = bc.verify(check, d / "serial.log", {}, {"listing": d / "listing", "compare": d / "compare"})
        return [p for p in got if "screen" not in p and "shot" not in p]

    def test_the_check_passes_when_the_stage_reads_the_second_disk_and_the_copy_matches(self):
        self.assertEqual(self.problems(), [])

    def test_the_stage_not_finding_the_disk_or_failing_its_read_fails_the_check(self):
        for line in ("scsi(1) target 2: sector 0 read, MBR signature 55aa", "scsi(1) target 2: QEMU HARDDISK 16 MiB, 512-byte blocks"):
            with self.subTest(line):
                self.assertTrue(self.problems(log=self.GOOD_LOG.replace(line, "scsi(1) target 2: sector 0 read failed")))

    def test_a_copy_that_differs_from_the_original_or_is_missing_fails_the_check(self):
        self.assertTrue(self.problems(compare="SCSI2.OUT sha256 " + "cd" * 32 + "\nSCSI2.TXT sha256 " + "ab" * 32 + "\n"))
        self.assertTrue(self.problems(compare="SCSI2.TXT sha256 " + "ab" * 32 + "\n"))

    def test_the_volume_not_being_listed_fails_the_check(self):
        self.assertTrue(self.problems(listing=self.LISTING.replace("IP22SCSI2", "OTHER")))

    def test_boot_builds_the_disk_on_indigo2_setups_disk_and_hands_it_to_irises_second_port(self):
        self.assertRegex(self.BOOT, r"indigo2-desktop\|[^\n]*\|indigo2-scsi2-disk\) want=indigo2-setup")
        self.assertRegex(self.BOOT, r'indigo2-scsi2-disk\) ctr python3 -I /src/tools/bootcheck/ispdisk /o/scsi2-disk.raw --label IP22SCSI2 --file SCSI2.TXT --bytes 1048576 --signature 32495053 --logical')
        self.assertIn("export DEVARC_DISK_PORT1=$out/scsi2-disk.raw", self.BOOT)
        self.assertRegex(self.BOOT, r'\|indigo2-scsi2-disk\) port=ip22 features=",newport,indigo2" iris_machine=indigo2_ip22')

    def test_the_disk_is_a_fat16_volume_with_the_pattern_file_and_a_signature_other_than_the_setup_disks(self):
        loader = importlib.machinery.SourceFileLoader("ispdisk", str(HERE / "ispdisk"))
        mod = importlib.util.module_from_spec(importlib.util.spec_from_loader("ispdisk", loader))
        loader.exec_module(mod)
        data = mod.pattern(1 << 20)
        self.assertEqual(len(data), 1 << 20)
        self.assertEqual(len({data[i:i + 32] for i in range(0, len(data), 32)}), len(data) // 32, "every 32-byte block differs")
        with tempfile.TemporaryDirectory() as d:
            img = pathlib.Path(d) / "p1.raw"
            mod.build(img, "IP22SCSI2", "SCSI2.TXT", data, 0x32495053)
            raw = img.read_bytes()
            self.assertEqual((len(raw), raw[510:512], struct.unpack("<I", raw[0x1B8:0x1BC])[0]), (16 << 20, b"\x55\xaa", 0x32495053))
            self.assertEqual(raw[32 * 512 + 43:32 * 512 + 54], b"IP22SCSI2  ")
            self.assertIn(data[:512], raw)
            self.assertIn(data[-512:], raw)
            mod.build(img, "IP22SCSI2", "SCSI2.TXT", data, 0x32495053, logical=True)
            raw = img.read_bytes()
            self.assertEqual(len(raw), 16 << 20)
            entry = lambda sector, i: struct.unpack("<B3sB3sII", sector[446 + 16 * i:462 + 16 * i])
            _, _, kind, _, start, _ = entry(raw, 0)
            self.assertEqual((kind, start), (5, 32), "the only primary partition is the extended one, with no volume of its own")
            self.assertEqual(entry(raw, 1)[2], 0)
            ebr = raw[start * 512:(start + 1) * 512]
            _, _, kind, _, rel, _ = entry(ebr, 0)
            self.assertEqual((ebr[510:512], kind), (b"\x55\xaa", 6))
            self.assertEqual(raw[(start + rel) * 512 + 43:(start + rel) * 512 + 54], b"IP22SCSI2  ")
            self.assertEqual(entry(ebr, 1)[2], 0, "one logical drive")


class Ip22LargeMemoryTest(unittest.TestCase):
    def test_the_check_wants_the_sum_of_the_banks_boot_gives_it_and_setup_runs_without_them(self):
        boot = (HERE / "boot").read_text()
        for check in ("indigo2-desktop-384m", "indigo2-desktop-384m-3banks"):
            with self.subTest(check):
                self.wants_the_sum(boot, check)
        self.assertIn("-u DEVARC_BANKS SETUP_INNER=1", boot)

    def wants_the_sum(self, boot, check):
        banks = re.search(check + r"\) check=indigo2-desktop; export DEVARC_BANKS=([0-9,]+)", boot)[1]
        mib = sum(int(b) for b in banks.split(","))
        self.assertTrue(256 < mib <= 384, banks)
        c = bc.tomllib.loads((HERE / "checks" / f"{check}.toml").read_text())
        self.assertIn(f"board Indigo2 \\(IP22\\), CPU R4400, RAM {mib} MiB", [m["re"] for m in c["marker"]])
        report = f"==== winmsd\nPhysical Memory (K)\n   Total: {mib * 1024:,}\n==== end\n"
        ram = {"fact": [f for f in c["fact"] if f.get("section") == "winmsd"]}
        self.assertEqual(bc.facts_problems(ram, report), [])
        self.assertTrue(bc.facts_problems(ram, report.replace(f"{mib * 1024:,}", "262,144")))


class Ip22CpuVariantTest(unittest.TestCase):
    """The Indy and Indigo2 desktops run on iris's R4400 and, as their r5000 variants, on its R5000, and each names its own part and Count rate."""
    STAGE = {"R4400": ("board {b}, CPU R4400, RAM 256 MiB", "[ip22] Count 74999000 Hz, measured against 8254 counter 2", "R4400SC, Count 74999000 Hz", "MIPS-R4400"),
             "R5000": ("board {b}, CPU R5000, RAM 256 MiB", "[ip22] Count 89998000 Hz, measured against 8254 counter 2", "R5000, Count 89998000 Hz", "MIPS-R5000")}
    BOARDS = {"indy": "Indy (IP24)", "indigo2": "Indigo2 (IP22)"}
    HAL = {"indy": "Windy HAL (IP24 Indy): MC rev 3, IOC 1.3, ", "indigo2": "Windigo2 HAL (IP22 Indigo2): MC rev 3, IOC 1.2, "}

    def check(self, name):
        return bc.tomllib.loads((HERE / "checks" / f"{name}.toml").read_text())

    def log(self, board, cpu):
        stage, count, hal, _ = self.STAGE[cpu]
        prom = ["shoji PROM: 93CS56 settings table valid", "Newport: monitor ID 10, 1280 x 1024 at 60 Hz, 24 planes"] if board == "indigo2" else []
        prom.append(f"shoji PROM ({board.capitalize()}, little-endian): handing over to the ARC layer")
        layer = ["[ip22] Config 0x1234 (BE 0), MC CPUCTRL0 0x5678 (LITTLE 1)", "[ip22] CPU-config EEPROM word 0 0xfbff"]
        return "\n".join(prom + [stage.format(b=self.BOARDS[board]), count] + layer + [self.HAL[board] + hal, "Microsoft (R) Windows NT (TM) Version 4.0 (Build 1381", "1 System Processor ["])

    def markers(self, name, board, cpu):
        pos, bad = 0, []
        log = self.log(board, cpu)
        for m in self.check(name).get("marker", []):
            hit = bc.re.compile(m["re"]).search(log, pos)
            if hit is None:
                bad.append(m["re"])
            else:
                pos = hit.end()
        return bad

    def test_each_check_takes_its_own_part_and_rate_and_refuses_the_others(self):
        for board in ("indy", "indigo2"):
            for cpu, name in (("R4400", f"{board}-desktop"), ("R5000", f"{board}-r5000-desktop")):
                other = "R5000" if cpu == "R4400" else "R4400"
                self.assertEqual(self.markers(name, board, cpu), [], name)
                self.assertTrue(self.markers(name, board, other), f"{name} accepts the {other}'s log")

    def test_the_cpu_fact_is_the_checks_own_part(self):
        for name, want in (("indy-desktop", "MIPS-R4400"), ("indigo2-desktop", "MIPS-R4400"), ("indy-r5000-desktop", "MIPS-R5000"), ("indigo2-r5000-desktop", "MIPS-R5000")):
            ids = [f for f in self.check(name)["fact"] if f.get("name") == "Identifier" and f["key"].endswith("CentralProcessor\\0")]
            self.assertEqual([f.get("value") for f in ids], [want], name)

    def test_the_variants_boot_the_desktops_machine_and_disk_on_iris_r5000_and_setup_stays_on_the_r4400(self):
        boot = (HERE / "boot").read_text()
        self.assertIn('case $check in indy-r5000-desktop|indigo2-r5000-desktop) check=${check/-r5000/}; export DEVARC_CPU=r5000 ;; esac', boot)
        self.assertLess(boot.index("export DEVARC_CPU=r5000"), boot.index('env -u BOOTCHECK_PROVENANCE -u DEVARC_O2_MODULE -u DEVARC_CPU -u DEVARC_BANKS SETUP_INNER=1 "$here/boot"'))
        self.assertIn("DEVARC_CPU", (HERE.parent.parent / "devarc/run-iris.py").read_text())


class O2SetupModuleTest(unittest.TestCase):
    def test_setup_runs_on_the_r5000_even_for_an_r10000_check(self):
        boot = (HERE / "boot").read_text()
        # the module is exported when the check is chosen, before the Setup disk is made
        self.assertLess(boot.index("export DEVARC_O2_MODULE=r10000"), boot.index('env -u BOOTCHECK_PROVENANCE -u DEVARC_O2_MODULE -u DEVARC_CPU -u DEVARC_BANKS SETUP_INNER=1 "$here/boot"'))
        self.assertNotIn('env -u BOOTCHECK_PROVENANCE "$here/boot"', boot)


class O2BenchDisplayTest(unittest.TestCase):
    """The ship crime.sys, crime.dll and crimegl.dll answer no test escape or hook, so the O2's scene checks, which read the display
    driver's counters, run the bench pair over the installed files as the Indy's do."""
    BOOT = (HERE / "boot").read_text()

    def test_the_scene_checks_put_the_bench_driver_pair_over_the_installed_one(self):
        for pattern in (r'o2-gdi-scene-8\|o2-gdi-scene-16\|o2-gdi-scene-32\) bench="gdiscene\.exe ack"; bench_display=crime ;;',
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

    def test_the_onyx2_scene_check_runs_the_kona_bench_pair_and_the_stop_check_the_ship_driver(self):
        self.assertRegex(self.BOOT, r"onyx2-kona-gdi-scene\) bench=gdiscene\.exe; bench_display=kona ;;")
        self.assertRegex(self.BOOT, r'\|onyx2-kona-stop\|[^\n]*\) bench="stopdesk\.exe ack" ;;')
        stage = (HERE / "stage-build").read_text()
        for name in ("kona-bench.sys", "kona-bench.dll"):
            self.assertIn('"$work/out/%s"' % name, stage)

    def test_the_onyx2_opengl_check_runs_glscene_over_the_bench_icd_on_the_kona_bench_pair(self):
        self.assertIn('onyx2-kona-gl-scene) bench=glscene.exe; bench_display=kona; cp "$BUILD/drivers/konagl-bench.dll" "$out/konagl.dll"; files=/o/konagl.dll ;;', self.BOOT)
        self.assertIn("onyx2-kona-gdi-scene|onyx2-kona-gl-scene)\n", self.BOOT)
        stage = (HERE / "stage-build").read_text()
        self.assertIn('"$work/out/konagl-bench.dll"', stage)

    def test_the_onyx2_opengl_check_asks_for_the_icds_own_renderer_string_and_the_lines_glscene_prints(self):
        check = bc.tomllib.loads((HERE / "checks" / "onyx2-kona-gl-scene.toml").read_text())
        icd = (HERE.parent.parent / "drivers/kona-gl/src/dll.rs").read_text()
        renderer = re.search(r'renderer: "([^"]+)"', icd).group(1)
        self.assertIn("gl renderer=" + renderer.replace("(", r"\(").replace(")", r"\)"), [m["re"] for m in check["marker"]])
        printed = re.findall(r'o\.s\("(gl [a-z]+)', (HERE.parent.parent / "drivers/glscene/src/lib.rs").read_text())
        for m in check["marker"]:
            if m["re"].startswith("gl ") and not m["re"].startswith("gl renderer"):
                self.assertIn(m["re"].split(" ")[0] + " " + m["re"].split(" ")[1].split("=")[0], printed, m["re"])
        self.assertEqual(check["run"], "tools/bootcheck/boot onyx2-kona-gl-scene")

    def test_the_node_check_is_the_net_check_on_the_bench_driver(self):
        self.assertIn("o2-net-node)", self.BOOT)
        self.assertIn('check=o2-net node_only=1', self.BOOT)
        self.assertIn('cp "$BUILD/drivers/macenet-bench.sys" "$out/bench-display/macenet.sys"', self.BOOT)
        body = (CHECKS / "o2-net-node.toml").read_text()
        self.assertEqual(tomllib.loads(body)["name"], "o2-net-node")
        self.assertEqual(body.split("\n[[marker]]", 1)[1], (CHECKS / "o2-net.toml").read_text().split("\n[[marker]]", 1)[1])

    def test_the_bench_driver_ignores_eaddr_only_in_its_own_build(self):
        src = (HERE.parent.parent / "drivers/macenet/src/lib.rs").read_text()
        self.assertRegex(src, r'if cfg!\(feature = "test-hooks"\) \{\s+return None;')
        self.assertIn("macenet-bench.sys equals the ship build", (HERE.parent.parent / "drivers/macenet/build.sh").read_text())


NT_SECTOR = 12320  # where mkdisk.sh puts D:


class Fat16:
    """A FAT16 volume of 4 sectors a cluster built in memory, with a root directory and subdirectories."""
    SPC, CLUSTERS, ROOT = 4, 4200, 512

    def __init__(self):
        self.fat_sectors = (self.CLUSTERS * 2 + 511) // 512
        self.root_start = 1 + 2 * self.fat_sectors
        self.data_start = self.root_start + self.ROOT * 32 // 512
        total = self.data_start + self.CLUSTERS * self.SPC
        self.img = bytearray(total * 512)
        b = self.img
        b[0:3] = b"\xeb\x3c\x90"
        struct.pack_into("<HBHBHHBH", b, 11, 512, self.SPC, 1, 2, self.ROOT, total, 0xf8, self.fat_sectors)
        b[510:512] = b"\x55\xaa"
        self.fat = [0xfff8, 0xffff] + [0] * (self.CLUSTERS)
        self.dirs = {"": None}  # path -> first cluster (None is the root)
        self.next_free = 2

    def alloc(self, n):
        cl = list(range(self.next_free, self.next_free + n))
        self.next_free += n
        for a, c in zip(cl, cl[1:]):
            self.fat[a] = c
        self.fat[cl[-1]] = 0xffff
        return cl

    def write_clusters(self, cl, data):
        size = self.SPC * 512
        for i, c in enumerate(cl):
            at = (self.data_start + (c - 2) * self.SPC) * 512
            chunk = data[i * size:(i + 1) * size]
            self.img[at:at + len(chunk)] = chunk

    def add_entry(self, parent, name, attr, first, size):
        stem, _, ext = name.upper().partition(".")
        entry = stem.ljust(8).encode() + ext.ljust(3).encode() + bytes([attr]) + bytes(14) + struct.pack("<HI", first, size)
        entry = entry[:26] + struct.pack("<H", first) + struct.pack("<I", size)
        if self.dirs[parent] is None:
            base = self.root_start * 512
            limit = self.ROOT * 32
            slot = next(i for i in range(0, limit, 32) if self.img[base + i] in (0, 0xe5))
            self.img[base + slot:base + slot + 32] = entry
            return
        cl = self.dirs[parent]
        at = (self.data_start + (cl - 2) * self.SPC) * 512
        slot = next(i for i in range(0, self.SPC * 512, 32) if self.img[at + i] in (0, 0xe5))
        self.img[at + slot:at + slot + 32] = entry

    def mkdir(self, path):
        parent, _, name = path.rpartition("/")
        cl = self.alloc(1)
        self.dirs[path] = cl[0]
        self.add_entry(parent, name, 0x10, cl[0], 0)

    def put(self, path, data):
        parent, _, name = path.rpartition("/")
        cl = self.alloc(max(1, -(-len(data) // (self.SPC * 512))))
        self.write_clusters(cl, data)
        self.add_entry(parent, name, 0x20, cl[0], len(data))

    def volume(self):
        for i in range(self.next_free):
            struct.pack_into("<H", self.img, 512 + i * 2, self.fat[i])
            struct.pack_into("<H", self.img, (1 + self.fat_sectors) * 512 + i * 2, self.fat[i])
        return bytes(self.img)


def nt_disk(path, fat):
    """A raw disk as mkdisk.sh lays it out: the MBR's extended partition at sector 12288, whose first logical drive (the NT volume) starts 32 sectors in."""
    img = fat.volume()
    with open(path, "wb") as f:
        mbr = bytearray(512)
        mbr[446 + 16 + 4] = 5
        struct.pack_into("<II", mbr, 446 + 16 + 8, 12288, 4182016)
        mbr[510:512] = b"\x55\xaa"
        f.write(mbr)
        f.seek(12288 * 512)
        ebr = bytearray(512)
        ebr[446 + 4] = 6
        struct.pack_into("<II", ebr, 446 + 8, 32, len(img) // 512)
        ebr[510:512] = b"\x55\xaa"
        f.write(ebr)
        f.seek(NT_SECTOR * 512)
        f.write(img)


REG = """REGEDIT4

[HKEY_LOCAL_MACHINE\\HARDWARE\\DESCRIPTION\\System]
"Identifier"="SGI-IP35"
"Component Information"=hex:00,00,00,00,00,00,00,00,01,00,00,00,00,00,00,00,\\
  00,00,00,00

[HKEY_LOCAL_MACHINE\\HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0]
"Identifier"="MIPS-R14000"

[HKEY_LOCAL_MACHINE\\HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\1]
"Identifier"="MIPS-R14000"

[HKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Services\\ioc3kbd]
"Type"=dword:00000001
"Start"=dword:00000001
"ImagePath"="\\\\SystemRoot\\\\system32\\\\drivers\\\\ioc3kbd.sys"
"""
FACTS = ("==== ver\nWindows NT Version 4.0\n==== set\nNUMBER_OF_PROCESSORS=2\nPROCESSOR_ARCHITECTURE=MIPS\n"
         "==== registry\n" + REG + "\n==== end\n")


class FatTest(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.TemporaryDirectory()
        self.disk = pathlib.Path(self.d.name) / "disk.raw"
        fat = Fat16()
        fat.mkdir("/WINNT")
        fat.put("/FACTS.TXT", FACTS.replace("\n", "\r\n").encode())
        fat.put("/WINNT/BIG.DAT", bytes(range(256)) * 100)  # three clusters
        fat.put("/BENCHRUN.LOG", b"started\r\n")
        nt_disk(self.disk, fat)

    def tearDown(self):
        self.d.cleanup()

    def read(self, path):
        with open(self.disk, "rb") as f:
            return bc.FatVolume(f, bc.nt_partition_offset(f)).read(path)

    def test_a_file_in_the_root_and_one_in_a_directory_read_back_whole(self):
        self.assertEqual(self.read("/BENCHRUN.LOG"), b"started\r\n")
        self.assertEqual(self.read("/winnt/big.dat"), bytes(range(256)) * 100)

    def test_a_missing_file_or_a_file_used_as_a_directory_is_none(self):
        self.assertIsNone(self.read("/WINNT/NOPE.TXT"))
        self.assertIsNone(self.read("/BENCHRUN.LOG/X"))
        self.assertIsNone(self.read("/WINNT"))

    def test_the_volume_agrees_with_mtools(self):
        if not (shutil.which("mformat") and shutil.which("mcopy")):
            self.skipTest("no mtools")
        img = pathlib.Path(self.d.name) / "m.raw"
        subprocess.run(["truncate", "-s", "20M", img], check=True)
        env = {"MTOOLS_SKIP_CHECK": "1", "PATH": "/usr/bin:/bin"}
        vol = f"{img}@@{4 * 512}"
        subprocess.run(["mformat", "-T", "30000", "-h", "64", "-s", "32", "-H", "4", "-c", "4", "-t", "0", "-i", vol, "::"], env=env, check=True)
        data = bytes(range(256)) * 700
        src = pathlib.Path(self.d.name) / "src.bin"
        src.write_bytes(data)
        subprocess.run(["mmd", "-i", vol, "::/WINNT"], env=env, check=True)
        subprocess.run(["mcopy", "-i", vol, str(src), "::/WINNT/FACTS.TXT"], env=env, check=True)
        with open(img, "rb") as f:
            self.assertEqual(bc.FatVolume(f, 4 * 512).read("/WINNT/FACTS.TXT"), data)

    def test_a_disk_that_is_not_fat_is_not_an_error_to_the_poller(self):
        junk = pathlib.Path(self.d.name) / "junk.raw"
        junk.write_bytes(bytes(1 << 20))
        self.assertIsNone(bc.read_facts(junk))
        self.assertIsNone(bc.read_facts(pathlib.Path(self.d.name) / "absent.raw"))

    def test_the_facts_come_back_without_carriage_returns(self):
        self.assertEqual(bc.read_facts(self.disk), FACTS)

    def torn_disk(self):
        """A FACTS.TXT whose directory entry reached the disk and whose chain did not: the guest was powered off with its FAT cache dirty."""
        fat = Fat16()
        fat.put("/FACTS.TXT", bytes(3 * 4 * 512))
        fat.put("/KEEP.TXT", b"kept\r\n")
        fat.fat[2] = 0
        nt_disk(self.disk, fat)

    def fat_bytes(self):
        raw = self.disk.read_bytes()
        at = (NT_SECTOR + 1) * 512
        return raw[at:at + 2 * 512]

    def test_unlink_deletes_a_file_with_a_torn_chain_and_leaves_the_fat_as_it_was(self):
        self.torn_disk()
        before = self.fat_bytes()
        bc.unlink_files(self.disk, ["/facts.txt", "/FACTS.NEW"])
        self.assertIsNone(self.read("/FACTS.TXT"))
        self.assertEqual(self.read("/KEEP.TXT"), b"kept\r\n")
        self.assertEqual(self.fat_bytes(), before)
        self.assertEqual(before[:4], bytes.fromhex("f8ffffff"))

    def test_unlink_deletes_a_file_in_a_subdirectory_and_only_that_one(self):
        fat = Fat16()
        fat.mkdir("/WINNT")
        fat.mkdir("/WINNT/CONFIG")
        fat.put("/WINNT/CONFIG/SYSEVENT.EVT", b"old")
        fat.put("/SYSEVENT.EVT", b"root's")
        nt_disk(self.disk, fat)
        bc.unlink_files(self.disk, ["/WINNT/config/SysEvent.Evt", "/WINNT/none/SysEvent.Evt"])
        self.assertIsNone(bc.read_bytes(self.disk, "/WINNT/CONFIG/SYSEVENT.EVT"))
        self.assertEqual(bc.read_bytes(self.disk, "/SYSEVENT.EVT"), b"root's")

    def test_mdel_of_that_file_clears_the_media_byte_of_fat_entry_0_which_fastfat_then_refuses(self):
        if not shutil.which("mdel"):
            self.skipTest("no mtools")
        self.torn_disk()
        with open(self.disk, "rb") as f:
            offset = bc.nt_partition_offset(f)
        subprocess.run(["mdel", "-i", f"{self.disk}@@{offset}", "::/FACTS.TXT"], env={"MTOOLS_SKIP_CHECK": "1", "PATH": "/usr/bin:/bin"}, check=True)
        self.assertEqual(self.fat_bytes()[:4], bytes.fromhex("0000ffff"))

    def test_boot_clears_the_stale_facts_with_unlink_and_not_mdel(self):
        boot = (HERE / "boot").read_text()
        self.assertIn('"$here/bootcheck" unlink "$img" /FACTS.TXT /FACTS.NEW', boot)
        self.assertNotIn("mdel", boot)

    def test_a_disk_with_no_facts_file_reads_none(self):
        fat = Fat16()
        fat.mkdir("/WINNT")
        nt_disk(self.disk, fat)
        self.assertIsNone(bc.read_facts(self.disk))


class FactsTest(unittest.TestCase):
    def check(self, *facts):
        return {"name": "t", "fact": list(facts)}

    def problems(self, *facts, text=FACTS):
        return bc.facts_problems(self.check(*facts), text)

    def test_a_match_in_a_section_passes_and_a_miss_fails(self):
        self.assertEqual(self.problems(dict(section="set", re=r"^NUMBER_OF_PROCESSORS=2$")), [])
        self.assertEqual(len(self.problems(dict(section="set", re=r"^NUMBER_OF_PROCESSORS=1$"))), 1)

    def test_a_section_is_where_the_text_is_looked_for(self):
        # PROCESSOR_ARCHITECTURE is in `set`, not in `ver`
        self.assertEqual(len(self.problems(dict(section="ver", re=r"^PROCESSOR_ARCHITECTURE=MIPS$"))), 1)
        self.assertEqual(self.problems(dict(re=r"^PROCESSOR_ARCHITECTURE=MIPS$")), [])

    def test_a_section_the_file_lacks_is_a_problem(self):
        self.assertIn("no `==== ipconfig` part", self.problems(dict(section="ipconfig", re="x"))[0])

    def test_an_absent_line_fails_only_when_it_is_there(self):
        self.assertEqual(self.problems(dict(re="STOP: 0x", absent=True)), [])
        self.assertEqual(len(self.problems(dict(re="Version 4.0", absent=True))), 1)

    def test_registry_strings_dwords_and_continued_binary_values_parse(self):
        reg = bc.reg_values(FACTS)
        system = reg["hkey_local_machine\\hardware\\description\\system"]
        self.assertEqual(system["identifier"], "SGI-IP35")
        self.assertTrue(system["component information"].startswith("hex:00,00") and system["component information"].endswith("00,00,00,00"))
        ioc3 = reg["hkey_local_machine\\system\\currentcontrolset\\services\\ioc3kbd"]
        self.assertEqual((ioc3["start"], ioc3["type"]), ("dword:00000001", "dword:00000001"))
        self.assertEqual(ioc3["imagepath"], "\\SystemRoot\\system32\\drivers\\ioc3kbd.sys")

    def test_a_registry_value_must_equal_or_match(self):
        key = "HKEY_LOCAL_MACHINE\\HARDWARE\\DESCRIPTION\\System"
        self.assertEqual(self.problems(dict(key=key, name="Identifier", value="SGI-IP35"), dict(key=key.upper(), name="IDENTIFIER", value_re="SGI-IP\\d+")), [])
        got = self.problems(dict(key=key, name="Identifier", value="SGI-IP27"))
        self.assertIn("'SGI-IP35'", got[0])
        self.assertIn("no value", self.problems(dict(key=key, name="Nope", value="x"))[0])
        self.assertIn("not a match", self.problems(dict(key=key, name="Identifier", value_re="SGI-IP2."))[0])

    def test_the_processors_are_the_numbered_keys_under_central_processor(self):
        n = r"hkey_local_machine\\hardware\\description\\system\\centralprocessor\\[0-9]+"
        self.assertEqual(self.problems(dict(keys=n, count=2)), [])
        self.assertIn("2 registry keys", self.problems(dict(keys=n, count=1))[0])

    def test_a_service_start_value_is_a_dword(self):
        svc = "HKEY_LOCAL_MACHINE\\SYSTEM\\CurrentControlSet\\Services\\ioc3kbd"
        self.assertEqual(self.problems(dict(key=svc, name="Start", value="dword:00000001")), [])
        self.assertEqual(len(self.problems(dict(key=svc, name="Start", value="dword:00000004"))), 1)

    def test_a_file_the_batch_did_not_finish_fails_whatever_it_holds(self):
        cut = FACTS.replace("==== end\n", "")
        got = self.problems(dict(re="Version 4.0"), text=cut)
        self.assertEqual(len(got), 1)
        self.assertIn("incomplete", got[0])

    def test_verify_takes_facts_only_when_the_stage_ran(self):
        with tempfile.TemporaryDirectory() as d:
            log = pathlib.Path(d) / "log"
            log.write_bytes(b"")
            check = self.check(dict(re="no such line"))
            self.assertEqual(bc.verify(check, log, {}), [])
            self.assertEqual(len(bc.verify(check, log, {}, facts=FACTS)), 1)

    def test_verify_from_the_command_line_reads_the_disk_and_keeps_a_copy_beside_the_log(self):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            fat = Fat16()
            fat.mkdir("/WINNT")
            fat.put("/FACTS.TXT", FACTS.encode())
            nt_disk(d / "disk.raw", fat)
            (d / "log").write_bytes(b"")
            (d / "t.toml").write_text('name = "t"\n[[fact]]\nsection = "set"\nre = \'^NUMBER_OF_PROCESSORS=2$\'\n')
            run = lambda *a: subprocess.run([bc.sys.executable, str(HERE / "bootcheck"), "verify", str(d / "t.toml"), "--log", str(d / "log"), *a],
                                            capture_output=True, text=True)
            ok = run("--facts-disk", str(d / "disk.raw"))
            self.assertEqual(ok.returncode, 0, ok.stdout)
            self.assertEqual((d / "facts.txt").read_text(), FACTS)
            fat = Fat16()
            fat.mkdir("/WINNT")
            nt_disk(d / "empty.raw", fat)
            bad = run("--facts-disk", str(d / "empty.raw"))
            self.assertEqual(bad.returncode, 1)
            self.assertIn("did not write one", bad.stdout)


class FactsScriptTest(unittest.TestCase):
    CHECK = {"name": "t", "screen": [dict(shot="desktop", crop=[0, 9, 8, 7], sha256="desk")], "fact": [dict(re="x")]}

    def test_the_script_waits_for_the_desktop_and_then_for_the_facts(self):
        steps = bc.facts_script(self.CHECK, "/o", "ppm", "/o/disk/big.img").split("|")
        self.assertEqual(steps, ["gate 0+9+8+7+desk 600", "facts /o/disk/big.img 1800"])

    def test_it_sends_no_key_and_moves_no_pointer(self):
        steps = bc.facts_script(self.CHECK, "/o", "ppm", "/o/disk/big.img").split("|")
        self.assertEqual([s for s in steps if s.split(" ")[0] in ("key", "type", "move", "click")], [])

    def test_an_overlay_disk_gets_a_fixed_wait_it_is_told_is_blind(self):
        self.assertEqual(bc.facts_script(self.CHECK, "/o", "png", "/o/disk/big.img", blind=True).split("|")[-1], "facts /o/disk/big.img 300 blind")

    def test_a_pointer_test_stays_and_the_facts_follow_it(self):
        check = dict(self.CHECK, click=dict(after="welcome", moves=[[-600, -600], [100, 0]]),
                     proof=[dict(name="welcome", crop=[1, 2, 3, 4], sha256="wel")])
        steps = bc.facts_script(check, "/o", "ppm", "/d").split("|")
        self.assertEqual(steps[:4], ["gate 0+9+8+7+desk 600", "gate 1+2+3+4+wel 600", "move -600 -600 300", "move 100 0 300"])
        self.assertEqual(steps[-4:], ["key esc", "wait 4", "key esc", "facts /d 1800"])
        self.assertEqual(steps.count("click"), 1)
        self.assertLess(steps.index("click"), steps.index("key esc"))

    def test_the_input_steps_follow_the_pointer_test_and_come_before_the_facts(self):
        check = dict(self.CHECK, click=dict(after="welcome", moves=[[1, 1]]), proof=[dict(name="welcome", crop=[1, 2, 3, 4], sha256="wel")],
                     keys=dict(steps=["key caps_lock", "wheel 1"]))
        steps = bc.facts_script(check, "/o", "ppm", "/d").split("|")
        self.assertEqual(steps[-4:], ["key caps_lock", "wheel 1", "wait 3", "facts /d 1800"])
        self.assertLess(steps.index("key esc"), steps.index("key caps_lock"))

    def test_a_file_the_check_names_is_waited_for_after_the_facts(self):
        check = dict(self.CHECK, wait_file=dict(name="MPTEST.TXT", end="MPTEST: done"))
        steps = bc.facts_script(check, "/o", "ppm", "/d").split("|")
        self.assertEqual(steps[-2:], ["facts /d 1800", "file /d MPTEST.TXT 1800 MPTEST: done"])
        # the end line has spaces: the step splits it off last
        verb, _, arg = steps[-1].partition(" ")
        self.assertEqual(arg.split(" ", 3), ["/d", "MPTEST.TXT", "1800", "MPTEST: done"])

    def test_a_blind_disk_waits_a_fixed_time_for_the_file_too(self):
        check = dict(self.CHECK, wait_file=dict(name="MPTEST.TXT", end="MPTEST: done"))
        self.assertEqual(bc.facts_script(check, "/o", "png", "/d", blind=True).split("|")[-2:], ["facts /d 300 blind", "wait 300"])

    def test_a_check_that_closes_the_welcome_box_does_it_before_it_waits_for_the_facts(self):
        # Explorer starts the Run values, and so the facts batch, only after the first-logon Welcome box has closed
        # and only once its heading shows: a key sent earlier lands on the desktop (the Alt+F4 that was sent there left o2-setup without its facts)
        check = dict(self.CHECK, close_welcome=True, proof=[dict(name="welcome", crop=[1, 2, 3, 4], sha256="w")])
        steps = bc.facts_script(check, "/o", "ppm", "/d").split("|")
        self.assertEqual(steps, ["gate 0+9+8+7+desk 600", "gate 1+2+3+4+w 600", "key esc", "wait 4", "key esc", "facts /d 1800"])
        click = dict(check, click=dict(after="welcome", moves=[[1, 1]]))
        steps = bc.facts_script(click, "/o", "ppm", "/d").split("|")
        self.assertEqual(steps.count("key esc"), 2)
        self.assertNotIn("key alt-f4", steps)

    def test_the_o2_setup_checks_close_the_welcome_box_and_the_desktop_checks_leave_it_for_the_pointer_test(self):
        for n in ("o2-setup",):
            self.assertIn("welcome", [p["name"] for p in tomllib.loads((CHECKS / f"{n}.toml").read_text())["proof"]], n)
        # no O2 answer set turns the box off (Tips\\Show): an autologon Setup run never starts the facts batch while it is open, and a
        # desktop run's batch runs with it open, so a key there would close the batch's own window
        seen = []
        for f in CHECKS.glob("o2-*.toml"):
            c = tomllib.loads(f.read_text())
            if c.get("fact"):
                self.assertEqual(bool(c.get("close_welcome")), f.stem.endswith("-setup"), f.stem)
                seen.append(f.stem)
        self.assertGreaterEqual(len(seen), 6)

    def test_every_check_that_closes_the_welcome_box_defines_the_gate_that_waits_for_it(self):
        # facts_script reads gates["welcome"] for close_welcome, so a check without one died before QEMU launched
        for f in sorted(CHECKS.glob("*.toml")):
            c = tomllib.loads(f.read_text())
            if c.get("close_welcome"):
                names = [g.get("name", g.get("shot")) for g in c.get("screen", []) + c.get("proof", [])]
                self.assertIn("welcome", names, f.stem)

    def test_the_welcome_gate_of_the_pointer_tests_does_not_depend_on_the_box_being_active(self):
        # the facts batch takes the focus, so a crop with the title bar never matches
        for n in ("o2-prom-desktop", "o2-r10000-prom-desktop", "o2-prom-dualboot"):
            (g,) = [p for p in tomllib.loads((CHECKS / f"{n}.toml").read_text())["proof"] if p["name"] == "welcome"]
            self.assertGreater(g["crop"][1], 380, n)

    def test_a_clock_test_types_the_date_and_time_into_the_run_box_after_the_facts(self):
        check = dict(self.CHECK, clock=dict(date="01-15-2031", time="12:00:00"))
        steps = bc.facts_script(check, "/o", "ppm", "/d").split("|")
        self.assertEqual(steps[:2], ["gate 0+9+8+7+desk 600", "facts /d 1800"])
        self.assertEqual(steps[2:6], ["key ctrl-esc", "wait 3", "key r", "wait 5"])
        self.assertEqual(steps[6], "type cmd /c date 01-15-2031 & time 12:00:00")
        self.assertEqual(steps[-2:], ["key ret", "wait 15"])

    def test_keys_a_check_presses_go_in_before_the_facts(self):
        check = dict(self.CHECK, keys=dict(press=["caps_lock", "caps_lock"]))
        steps = bc.facts_script(check, "/o", "ppm", "/d").split("|")
        self.assertEqual(steps, ["gate 0+9+8+7+desk 600", "key caps_lock", "key caps_lock", "wait 3", "facts /d 1800"])

    def test_the_origin_2000_and_onyx2_desktops_press_caps_lock_in_a_stage_that_runs(self):
        # boot sends the keys only inside the facts stage, which a check with no [[fact]] table never runs
        for n in ("origin2000-desktop", "origin2000-mp2-desktop", "origin2000-mp4-desktop", "onyx2-desktop", "onyx2-kona-desktop", "onyx2-mp-desktop"):
            c = tomllib.loads((CHECKS / f"{n}.toml").read_text())
            self.assertEqual(c["keys"]["press"], ["caps_lock", "caps_lock"], n)
            self.assertTrue(c.get("fact"), n)
            (led,) = [b["re"] for b in c["blob"] if b["name"] == "ps2"]
            self.assertTrue(re.search(led, "ps2_set_ledstate 0x1 ledstate 4\nps2_set_ledstate 0x1 ledstate 0\n"), n)
            self.assertFalse(re.search(led, "ps2_set_ledstate 0x1 ledstate 0\nps2_set_ledstate 0x1 ledstate 4\n"), n)

    def test_the_proof_command_asks_for_a_disk(self):
        with tempfile.TemporaryDirectory() as d:
            t = pathlib.Path(d) / "t.toml"
            t.write_text('name = "t"\n[[screen]]\nshot = "desktop"\ncrop = [0, 0, 1, 1]\nsha256 = "ab"\n[[fact]]\nre = "x"\n')
            run = lambda *a: subprocess.run([bc.sys.executable, str(HERE / "bootcheck"), "proof", str(t), "/o", *a], capture_output=True, text=True)
            self.assertNotEqual(run().returncode, 0)
            self.assertEqual(run("--disk", "/o/d.img").stdout.strip(), "gate 0+0+1+1+ab 600|facts /o/d.img 1800")


class FactsStepTest(unittest.TestCase):
    """The `facts` step of run_script, with the disk read stubbed."""

    def run_step(self, reads, blind=False, cap=100):
        now, shots = [0.0], []
        texts = iter(reads)
        last = [None]

        def read(image):
            last[0] = next(texts, last[0])
            return last[0]

        class Drv:
            ext = "ppm"

            def screen(self, path):
                shots.append(path)

        real = bc.read_facts
        bc.read_facts = read
        try:
            with tempfile.TemporaryDirectory() as d:
                ok = bc.run_script(f"facts /img {cap}" + (" blind" if blind else ""), Drv(), 1000, f"{d}/failed.ppm", lambda s: now.__setitem__(0, now[0] + s), lambda: now[0])
        finally:
            bc.read_facts = real
        return ok, shots, now[0]

    def test_the_step_ends_when_the_file_is_whole(self):
        ok, shots, now = self.run_step([None, "==== set\n", "==== set\n==== end\n" + bc.FACTS_WINMSD_END + "\n"])
        self.assertEqual((ok, shots), (True, []))
        self.assertEqual(now, 10)  # two polls that found nothing whole

    def test_winmsd_is_waited_for_a_while_and_then_given_up_on(self):
        ok, _, now = self.run_step(["==== end\n"], cap=1000)
        self.assertTrue(ok)
        self.assertGreaterEqual(now, 120)

    def test_a_file_that_never_gets_whole_ends_the_script_with_the_screen_saved(self):
        ok, shots, _ = self.run_step(["==== set\n"], cap=30)
        self.assertEqual((ok, len(shots)), (False, 1))

    def test_a_blind_step_sleeps_and_reads_nothing(self):
        ok, shots, now = self.run_step([], blind=True, cap=300)
        self.assertEqual((ok, shots, now), (True, [], 300))


class FileStepTest(unittest.TestCase):
    """The `file` step of run_script: the disk read is stubbed."""

    def run_step(self, reads, cap=100):
        now, shots = [0.0], []
        texts = iter(reads)
        last = [None]

        def read(image, path):
            self.assertEqual((image, path), ("/img", "/MPTEST.TXT"))
            last[0] = next(texts, last[0])
            return last[0]

        class Drv:
            ext = "ppm"

            def screen(self, path):
                shots.append(path)

        real = bc.read_file
        bc.read_file = read
        try:
            with tempfile.TemporaryDirectory() as d:
                ok = bc.run_script(f"file /img MPTEST.TXT {cap} MPTEST: done", Drv(), 1000, f"{d}/failed.ppm", lambda s: now.__setitem__(0, now[0] + s), lambda: now[0])
        finally:
            bc.read_file = real
        return ok, shots, now[0]

    def test_the_step_ends_at_the_line_even_though_it_has_spaces(self):
        ok, shots, now = self.run_step([None, "MPTEST: processors 2\n", "MPTEST: processors 2\nMPTEST: done\n"])
        self.assertEqual((ok, shots, now), (True, [], 10))

    def test_a_file_without_its_last_line_ends_the_script_with_the_screen_saved(self):
        ok, shots, _ = self.run_step(["MPTEST: processors 2\n"], cap=30)
        self.assertEqual((ok, len(shots)), (False, 1))

    def test_a_line_that_only_contains_the_end_text_does_not_count(self):
        ok, _, _ = self.run_step(["MPTEST: done later\n"], cap=20)
        self.assertFalse(ok)


class FactsBatchTest(unittest.TestCase):
    BAT = (HERE.parent / "ntsetup" / "bench" / "facts.bat")

    def test_every_section_the_check_files_name_is_one_the_batch_writes(self):
        written = set()
        for line in self.BAT.read_text().splitlines():
            if line.lower().startswith("echo ==== "):
                written.add(line.split()[2].split(">")[0])
        used = set()
        for f in (HERE / "checks").glob("*.toml"):
            used |= {t["section"] for t in tomllib.loads(f.read_text()).get("fact", []) if "section" in t}
        self.assertEqual(used - written, set(), "a [[fact]] names a part the guest's batch never writes")
        self.assertTrue({"end", "winmsd-end"} <= written)

    def test_the_file_is_renamed_whole_after_the_end_line_and_winmsd_runs_last(self):
        lines = [l.strip().lower() for l in self.BAT.read_text().splitlines()]
        end = next(i for i, l in enumerate(lines) if l.startswith("echo ==== end"))
        ren = next(i for i, l in enumerate(lines) if l.startswith("ren "))
        winmsd = next(i for i, l in enumerate(lines) if l.startswith("start") and " winmsd " in l)
        self.assertLess(end, ren)
        self.assertLess(ren, winmsd)

    def test_the_lines_end_in_crlf_so_cmd_reads_them(self):
        self.assertNotIn(b"\n", self.BAT.read_bytes().replace(b"\r\n", b""))

    def test_an_old_file_is_removed_before_anything_is_written(self):
        lines = [l.strip().lower() for l in self.BAT.read_text().splitlines()]
        first_write = next(i for i, l in enumerate(lines) if l.startswith("echo ==== ver"))
        for old in ("del %systemdrive%\\facts.txt", "del %systemdrive%\\facts.new"):
            self.assertLess(next(i for i, l in enumerate(lines) if old in l), first_write)

    def test_a_windows_program_is_waited_for_so_its_file_is_whole_when_it_is_read(self):
        for l in self.BAT.read_text().splitlines():
            if "regedit" in l.lower() and not l.lower().startswith("rem"):
                self.assertIn("/wait", l)


class ClockStoreTest(unittest.TestCase):
    @staticmethod
    def store(host, counter):
        return b"DS168RF1" + struct.pack("<qq", host, counter)

    def test_the_counter_is_printed_as_utc_text_with_the_host_time_it_was_saved_at(self):
        # 2031-01-15 12:00:07 UTC is 1926244807; the host saved it at 2026-12-18 01:30:00 UTC (1797557400)
        self.assertEqual(bc.clock_store_text(self.store(1797557400, 1926244807)),
                         "saved at host time 2026-12-18 01:30:00 UTC\ncounter 2031-01-15 12:00:07 UTC\n")

    def test_a_store_the_model_never_saved_is_refused(self):
        for data in (bytes(24), b"DS168RF1", b""):
            with self.subTest(len(data)), self.assertRaises(ValueError):
                bc.clock_store_text(data)

    def test_the_command_prints_the_text_and_fails_on_a_store_with_no_record(self):
        with tempfile.TemporaryDirectory() as d:
            good, bad = pathlib.Path(d) / "good", pathlib.Path(d) / "bad"
            good.write_bytes(self.store(0, 1926244807))
            bad.write_bytes(bytes(24))
            run = lambda p: subprocess.run([bc.sys.executable, str(HERE / "bootcheck"), "clock", str(p)], capture_output=True, text=True)
            self.assertEqual((run(good).returncode, "counter 2031-01-15 12:00:07 UTC" in run(good).stdout), (0, True))
            self.assertEqual(run(bad).returncode, 1)

    def test_the_octane_desktop_check_takes_a_counter_set_by_the_guest_and_refuses_the_host_date(self):
        check = tomllib.loads((CHECKS / "octane-desktop.toml").read_text())
        want = [b["re"] for b in check["blob"] if b["name"] == "clock"]
        self.assertEqual(len(want), 1)
        text = lambda host, counter: bc.clock_store_text(self.store(host, counter))
        self.assertTrue(re.search(want[0], text(1797557400, 1926244807)))
        # the minutes the script's last wait and the run's end leave are allowed; the host's own date and a counter left at the set time are not
        self.assertTrue(re.search(want[0], text(1797557400, 1926244807 + 240)))
        self.assertFalse(re.search(want[0], text(1797557400, 1797557400)))
        self.assertFalse(re.search(want[0], text(1797557400, 1926244807 + 3600)))
        self.assertFalse(re.search(want[0], text(1797557400, 1926244807 - 60)))


class OnyxChecksTest(unittest.TestCase):
    """The Onyx2 desktop checks assert the processor count and the memory the guest reports, and the click stage only runs where the facts stage does."""
    # winmsd's Memory Report as FACTS.TXT holds it (an Origin 200 run with 128 MiB)
    FACTS = ("==== set\nNUMBER_OF_PROCESSORS=%d\n==== winmsd\nMemory Report\n----\nHandles: 872\n \nPhysical Memory (K)\n   Total: %s\n   Available: 88,248\n"
             " \nKernel Memory (K)\n   Total: 4,588\n==== winmsd-end\n")

    def check(self, name):
        return tomllib.loads((CHECKS / f"{name}.toml").read_text())

    def memory_facts(self, name):
        return [f for f in self.check(name).get("fact", []) if f.get("section") == "winmsd"]

    def test_a_check_with_a_click_has_fact_tables_or_the_click_never_runs(self):
        for f in sorted(CHECKS.glob("*.toml")):
            with self.subTest(f.stem):
                check = tomllib.loads(f.read_text())
                if "click" in check:
                    self.assertTrue(check.get("fact"), "boot runs the click only in the facts stage, which a [[fact]] table switches on")

    def test_the_kona_click_ends_on_the_close_button_of_the_second_welcome_tip(self):
        # NT doubles each 100-count packet (five of them ended at x = 1000), and the first move only parks the pointer in the corner
        moves = self.check("onyx2-kona-desktop")["click"]["moves"][1:]
        x, y = (2 * sum(m[i] for m in moves) for i in (0, 1))
        close = (754, 595, 868, 617)  # measured on the box the run of 2026-12-18 showed
        self.assertTrue(close[0] <= x <= close[2] and close[1] <= y <= close[3], (x, y))

    def test_the_kona_and_the_multiprocessor_desktops_match_the_memory_winmsd_reports_and_not_another_size(self):
        for name, cpus in (("onyx2-kona-desktop", 1), ("onyx2-mp-desktop", 2)):
            with self.subTest(name):
                check = dict(self.check(name), fact=self.memory_facts(name))
                self.assertEqual(len(check["fact"]), 1)
                self.assertEqual(bc.facts_problems(check, self.FACTS % (cpus, "131,072") + "==== end\n"), [])
                self.assertEqual(len(bc.facts_problems(check, self.FACTS % (cpus, "262,144") + "==== end\n")), 1)
                # the kernel's own 4,588 K is not the physical size
                self.assertEqual(len(bc.facts_problems(check, self.FACTS.replace("Total: %s", "Total: 4,588") % (cpus,) + "==== end\n")), 1)

    def test_every_onyx2_desktop_wants_the_banner_with_its_processor_count_and_memory(self):
        want = {"onyx2-desktop": r"1 System Processor \[128 MB Memory\]", "onyx2-kona-desktop": r"1 System Processor \[120 MB Memory\]",
                "onyx2-mp-desktop": r"2 System Processors \[128 MB Memory\] MultiProcessor Kernel"}
        for name, banner in want.items():
            with self.subTest(name):
                self.assertIn(banner, [m["re"] for m in self.check(name)["marker"]])

    def test_onyx2_desktop_gates_on_the_screens_of_the_setup_that_made_its_disk(self):
        mine, setup = self.check("onyx2-desktop"), self.check("origin2000-setup")
        pick = lambda c: ({s["shot"]: (s["crop"], s["sha256"]) for s in c["screen"] if s["shot"] != "install-done"}, (c["begin_logon"]["crop"], c["begin_logon"]["sha256"]))
        self.assertEqual(pick(mine), pick(setup))

    def test_onyx2_prom_desktop_is_onyx2_desktop_behind_the_stock_prom_and_the_chain_loader(self):
        mine, base = self.check("onyx2-prom-desktop"), self.check("onyx2-desktop")
        pick = lambda c: ({s["shot"]: (s["crop"], s["sha256"]) for s in c["screen"]}, (c["begin_logon"]["crop"], c["begin_logon"]["sha256"]))
        self.assertEqual(pick(mine), pick(base))
        res = [m["re"] for m in mine["marker"]]
        # the base check's markers all stand, and the shim's and the stage's hand-over lines come in front of them
        self.assertEqual([r for r in res if r in [m["re"] for m in base["marker"]]], [m["re"] for m in base["marker"]])
        for line in ("shim: mode word bit 15 cleared", "entered from the boot block: record for IP27"):
            self.assertIn(line, "".join(res))

    def test_boot_gives_onyx2_prom_desktop_the_chain_loader_the_base_io_prom_and_the_pipe(self):
        boot = (HERE / "boot").read_text()
        line = re.search(r"(?m)^onyx2-prom-desktop\|onyx2-le-prom-desktop\) .*\n.*$", boot).group(0)
        self.assertIn("io-prom=$IO6_PROM", line)
        self.assertIn("machine=onyx2-rack,nodes=1", line)
        self.assertIn("-device sgi-kona,slot=io3,product=ir3", line)
        self.assertIn("-device VGA,romfile=,addr=5", line)
        # every list that names the chain loader's checks names it, and the stage is built with the Origin 2000's feature
        for pattern in (r"(?m)^case \$check in [^\n]*onyx2-prom-desktop[^\n]*\) stage=chain ;; esac$", r'case \$check in [^\n]*onyx2-prom-desktop[^\n]*\) ;; \*\) echo "boot: STAGE=chain',
                        r'case \$check in origin2000\*\|onyx2-prom-desktop\) nfeatures=",origin2000"'):
            self.assertRegex(boot, pattern)

    def test_the_monitors_hinv_runs_before_the_install_on_the_onyx2_only(self):
        boot = (HERE / "boot").read_text()
        steps = re.search(r'hinv=""; \[ \$check != onyx2-prom-desktop \] \|\| hinv="([^"]*)"', boot).group(1)
        self.assertEqual(steps.count("send:hinv"), 2)
        self.assertRegex(boot, r'DEVARC_PRELUDE="expect:Option\?;send:5;sleep:3;\$\{hinv\}send:boot -f \$boot install\$nodes;')
        # each command waits for the monitor's next prompt, not for a sleep
        self.assertEqual(steps, "expect:>> ;send:hinv;expect:>> #2;send:hinv -v;expect:>> #3;")

    def test_the_multiprocessor_desktop_counts_two_processors_on_the_kernel_the_mp_disk_installed(self):
        facts = self.check("onyx2-mp-desktop")["fact"]
        self.assertIn("^NUMBER_OF_PROCESSORS=2$", [f.get("re") for f in facts])
        self.assertIn(2, [f.get("count") for f in facts])
        self.assertIn("Multiprocessor Free", [f.get("value_re", "") for f in facts if f.get("name") == "CurrentType"][0])
        # ip27/setup-mp keeps the Welcome box off, so there is none to close and no gate for it
        self.assertFalse(self.check("onyx2-mp-desktop").get("close_welcome"))

    def test_boot_runs_it_on_one_onyx2_node_with_two_processors_and_the_vga_stand_in(self):
        boot = (HERE / "boot").read_text()
        line = re.search(r"(?m)^onyx2-mp-desktop\) .*\n.*$", boot).group(0)
        self.assertIn("-device VGA,romfile=,addr=5", line)
        self.assertIn("machine=onyx2-rack,nodes=1", line)
        self.assertIn("smp=2", line)
        self.assertRegex(boot, r"origin2000\*\|onyx2-desktop\|onyx2-mp-desktop\|[^)]*\) nfeatures=")


class OnyxIoc3ChecksTest(unittest.TestCase):
    """onyx2-net, onyx2-serial, onyx2-audio-install and onyx2-audio: the Origin 2000's IOC3 and RAD1 checks on the Onyx2's own machine."""
    BOOT = (HERE / "boot").read_text()
    NAMES = ("onyx2-net", "onyx2-serial", "onyx2-audio-install", "onyx2-audio")

    def toml(self, name):
        return tomllib.loads((CHECKS / f"{name}.toml").read_text())

    def fixture(self, check):
        start = self.BOOT.index("o2k_rad4km=")
        end = self.BOOT.index('*) echo "boot: unknown check')
        script = f'check={check}; out=/o; secs=1\n' + self.BOOT[start:end] + 'esac\necho "$machine|$qemu_extra|${serial:-}|${audio_global:-}|${audio:-}"'
        return subprocess.run(["bash", "-c", script], capture_output=True, text=True, check=True).stdout.strip().split("|")

    def test_each_check_runs_on_the_one_node_onyx2_rack_with_the_pipe_and_the_vga_stand_in(self):
        for name in self.NAMES:
            with self.subTest(name):
                machine, extra, *_ = self.fixture(name)
                self.assertEqual(machine, "onyx2-rack,nodes=1")
                self.assertIn("-device VGA,romfile=,addr=5", extra)
                self.assertIn("-device sgi-kona,slot=io3,product=ir3", extra)

    def test_net_has_the_tap_and_the_capture_serial_has_the_peer_and_audio_has_the_wav_device(self):
        _, extra, serial, *_ = self.fixture("onyx2-net")
        self.assertEqual(serial, "net")
        for want in ("-nic tap,id=n0,ifname=tap0", "filter-dump"):
            self.assertIn(want, extra)
        self.assertEqual(self.fixture("onyx2-serial")[2], "peer")
        for name in ("onyx2-audio", "onyx2-audio-install"):
            self.assertEqual(self.fixture(name)[3:], ["sgi-rad1-audio.audiodev=snd0", "1"], name)

    def test_the_stage_is_built_with_the_origin_2000_features_and_not_the_pipe_display(self):
        line = re.search(r'(?m)^  nfeatures=""; case \$check in [^\n]*', self.BOOT).group(0)
        for name in self.NAMES:
            with self.subTest(name):
                out = subprocess.run(["bash", "-c", f'check={name}\n{line.strip()}\necho "$nfeatures"'], capture_output=True, text=True, check=True).stdout.strip()
                self.assertEqual(out, ",origin2000")

    def test_the_net_and_serial_checks_boot_the_disk_made_under_the_display_they_run_with(self):
        for name in ("onyx2-net", "onyx2-serial", "onyx2-audio-install"):
            about = self.toml(name)["about"]
            self.assertIn("origin2000-setup", about, name)
        for name in ("onyx2-net", "onyx2-serial"):
            self.assertIn("ioc3ser.sys", self.toml(name)["about"], name)

    def test_net_and_serial_want_what_the_origin_2000_checks_want_and_the_onyx2_banner(self):
        for name, base in (("onyx2-net", "origin2000-net"), ("onyx2-serial", "origin2000-serial")):
            c, b = self.toml(name), self.toml(base)
            with self.subTest(name):
                self.assertEqual(c["run"], f"tools/bootcheck/boot {name}")
                self.assertEqual(c["blob"], b["blob"])
                res = [m["re"] for m in c["marker"]]
                self.assertEqual([r for r in res if "InfiniteReality" not in r and "128 MB" not in r], [m["re"] for m in b["marker"]])
                self.assertIn(r"1 System Processor \[128 MB Memory\]", res)
                self.assertTrue(any("InfiniteReality at widget 15" in r for r in res))

    def test_the_screens_are_the_ones_onyx2_desktop_gates_on_the_same_setup_disk(self):
        d = self.toml("onyx2-desktop")
        pick = lambda c: ({s["shot"]: (s["crop"], s["sha256"]) for s in c.get("screen", []) if s["shot"] in ("logon-dialog", "desktop")}, (c["begin_logon"]["crop"], c["begin_logon"]["sha256"]))
        for name in ("onyx2-serial", "onyx2-audio-install", "onyx2-audio"):
            with self.subTest(name):
                self.assertEqual(pick(self.toml(name)), pick(d))

    def test_audio_plays_and_records_the_origin_2000_signal(self):
        a, b = self.toml("onyx2-audio"), self.toml("origin2000-audio")
        self.assertEqual(a["audio"], b["audio"])
        self.assertEqual(a["volume"], b["volume"])
        self.assertEqual(a["record"], b["record"])
        self.assertTrue(a["about"].startswith("Refused by tools/bootcheck/boot"))
        res = [m["re"] for m in a["marker"]]
        for want in ("rad1: RAD1 in slot 00000007", "rad1: ready", "PCI slot 7: 10a9:0005 class 040100"):
            self.assertIn(want, res)
        self.assertFalse([r for r in res if "RAD4" in r or "carrier" in r], "no RAD4-KM on the Onyx2")

    def test_the_boot_log_names_the_pci_slots_before_the_pipe_and_the_markers_keep_that_order(self):
        # markers match in log order: the stage prints the slots (devarc ip27.rs) and then the pipe
        for name in ("onyx2-audio", "onyx2-audio-install"):
            res = [m["re"] for m in self.toml(name)["marker"]]
            self.assertLess(res.index("PCI slot 7: 10a9:0005 class 040100"), next(i for i, r in enumerate(res) if "InfiniteReality" in r), name)

    def test_serial_puts_its_pattern_and_batch_on_the_disk_as_the_origin_2000_does(self):
        self.assertIn("origin2000-serial|onyx2-serial) \"$here/serialtest\" pattern", self.BOOT)


class OriginRecordTest(unittest.TestCase):
    """origin2000-audio and onyx2-audio record the MediaIO's analog wave-in device; origin200-audio and origin2000-audio-bus1 record the PCI Digital Audio Board's AES3 input."""
    BOOT = (HERE / "boot").read_text()
    MEDIAIO = ("origin2000-audio", "onyx2-audio")
    PCI_BOARD = ("origin200-audio", "origin2000-audio-bus1")
    RECORDERS = MEDIAIO + PCI_BOARD

    def toml(self, name):
        return tomllib.loads((CHECKS / f"{name}.toml").read_text())

    def seq(self, script, toml):
        with tempfile.TemporaryDirectory() as d:
            r = subprocess.run([sys.executable, "-I", str(HERE / "serialtest"), "seq", str(HERE / script), d, str(HERE / "checks" / f"{toml}.toml")],
                               capture_output=True, text=True, env={"PATH": "/nonexistent"})
        self.assertEqual(r.returncode, 0, r.stderr)
        return [s.split(":", 1)[1].replace(d, "OUT") for s in r.stdout.strip().split("|")]

    def test_the_recording_checks_carry_a_record_table_at_the_rate_the_models_input_runs_at(self):
        for name in self.RECORDERS:
            r = self.toml(name)["record"]
            with self.subTest(name):
                # the model's analog input runs at 44.1 kHz, and the AES3 input's rate is set to it, so a 44.1 kHz source is not resampled
                self.assertEqual((r["rate"], r["record_rate"]), (44100, 44100))
                # the loop has no seam when each tone makes a whole number of cycles in it
                self.assertEqual((r["left_hz"] * r["seconds"] % 1, r["right_hz"] * r["seconds"] % 1), (0, 0))

    def test_the_pci_board_records_its_aes3_input_at_the_rate_the_checks_set_on_the_card(self):
        # QEMU's AES3 input runs at aes-input-rate, or 48 kHz with none, so a 44.1 kHz source needs the property set on the command line
        self.assertEqual(self.toml("origin200-audio")["record"], self.toml("origin2000-audio")["record"])
        for name in self.PCI_BOARD:
            self.assertRegex(self.BOOT, rf'(?m)^{name}\|?.*\n\s+audio_global="sgi-rad1-pci.aes-audiodev=snd0 -global sgi-rad1-pci.aes-input-rate=44100" ')

    def test_the_recorders_play_the_script_that_records(self):
        for name in self.RECORDERS:
            with self.subTest(name):
                cmds = self.seq("origin2000-audio-rec.script", name)
                base = self.seq("origin2000-audio.script", name)
                self.assertEqual(cmds[:len(base)], base)
                keys = " ".join(c.split()[1] for c in cmds[len(base):] if c.startswith("sendkey"))
                self.assertIn("r e c spc 4 4 1 0 0 ret", keys)
        self.assertRegex(self.BOOT, r"(?m)^origin2000-audio\|origin2000-audio-install\) .*\n.* audio_script=origin2000-audio-rec ")
        self.assertRegex(self.BOOT, r"(?m)^onyx2-audio\|onyx2-audio-install\) .*\n.* audio_script=origin2000-audio-rec ")
        self.assertRegex(self.BOOT, r"(?m)^origin200-audio\|origin200-audio-install\) .*\n.* audio_script=origin2000-audio-rec ")
        self.assertIn("audio_script=origin2000-audio-bus1 ", self.BOOT)
        # the bus 1 script is the plain recording one behind the keyboard switch
        self.assertEqual(self.seq("origin2000-audio-bus1.script", "origin2000-audio-bus1")[1:], self.seq("origin2000-audio-rec.script", "origin2000-audio-bus1"))
        self.assertNotIn("r e c spc 4 4 1 0 0", " ".join(c.split()[1] for c in self.seq("origin2000-audio.script", "origin2000-audio") if c.startswith("sendkey")))

    def test_boot_feeds_the_input_and_compares_the_recording_in_the_origin_branch(self):
        self.assertIn("case $check in o2-audio|octane-audio|octane2-audio|origin2000-audio|onyx2-audio|origin2000-audio-bus1|origin200-audio) record_input ;; esac", self.BOOT)
        self.assertIn("out.frequency=44100,out.channels=2$inwav -global $audio_global", self.BOOT)
        self.assertRegex(self.BOOT, r'bootcheck" audio "\$here/checks/\$toml.toml" "\$out/audio.wav" >"\$out/audio.txt" \|\| audio_rc=1\n\s+cat "\$out/audio.txt"\n\s+record_check\n\s+fi\n\s+audiotool_log')

    def run_record(self, name, l, r, rate):
        with tempfile.TemporaryDirectory() as d:
            wav = pathlib.Path(d) / "rec.wav"
            wav.write_bytes(bc.wav_bytes(l, r, rate))
            p = subprocess.run([sys.executable, "-I", str(HERE / "bootcheck"), "record", str(HERE / "checks" / f"{name}.toml"), str(wav)], capture_output=True, text=True)
            return p.returncode, p.stdout + p.stderr

    def test_a_three_second_recording_at_any_phase_passes_and_the_wrong_rate_or_a_silent_one_fails(self):
        n = 3 * 44100
        sine = lambda hz, ph: [round(16384 * math.sin(2 * math.pi * hz * i / 44100 + ph)) for i in range(n)]
        for name in self.RECORDERS:
            with self.subTest(name):
                rc, out = self.run_record(name, sine(1000, 0.7), sine(2000, 1.9), 44100)
                self.assertEqual(rc, 0, out)
                rc, out = self.run_record(name, sine(1000, 0.7), sine(2000, 1.9), 22050)
                self.assertEqual(rc, 1, out)
                self.assertIn("recording rate 22050", out)
                rc, out = self.run_record(name, [0] * n, [0] * n, 44100)
                self.assertEqual(rc, 1, out)


class O2InputTest(unittest.TestCase):
    """o2-input's trace tables read QEMU's PS/2 events as the run of 2026-12-18 wrote them (`-D FILE`: the event name first, no prefix)."""
    CHECK = tomllib.loads((CHECKS / "o2-input.toml").read_text())

    @staticmethod
    def trace(*events):
        return "".join(f"{e}\n" for e in events)

    GOOD = [f"ps2_write_mouse 0x5 val {v}" for v in (255, 243, 200, 243, 100, 243, 80, 242)] + [
        "ps2_write_keyboard 0x6 val 243", "ps2_write_keyboard 0x6 val 32"] + [
        e for led, mask in ((4, 4), (0, 0), (2, 2), (0, 0)) for e in
        ("ps2_write_keyboard 0x6 val 237", f"ps2_write_keyboard 0x6 val {mask}", f"ps2_set_ledstate 0x6 ledstate {led}")] + [
        "ps2_mouse_send_packet 0x5 x 0 y 0 z -1 bs 0x8", "ps2_mouse_send_packet 0x5 x 0 y 0 z 1 bs 0x8"]

    def problems(self, events):
        with tempfile.TemporaryDirectory() as d:
            blob = pathlib.Path(d) / "ps2.trace"
            blob.write_text(self.trace(*events))
            log = pathlib.Path(d) / "log"
            log.write_bytes(b"")
            return bc.verify({"name": "t", "blob": self.CHECK["blob"]}, log, {}, {"ps2": blob})

    def test_the_trace_of_a_guest_that_did_it_all_passes(self):
        self.assertEqual(self.problems(self.GOOD), [])

    def test_each_missing_part_of_the_trace_is_a_problem(self):
        for gone in ("ps2_write_mouse 0x5 val 80", "ledstate 2", "z -1", "val 32"):
            with self.subTest(gone):
                kept = [e for e in self.GOOD if gone not in e]
                self.assertNotEqual(self.problems(kept), [])

    def test_the_input_steps_are_steps_the_script_runner_knows(self):
        for step in self.CHECK["keys"]["steps"]:
            self.assertIn(step.split(" ")[0], ("key", "wait", "wheel", "move"), step)


class FuelVproPromCheckTest(unittest.TestCase):
    """fuel-vpro-prom-desktop is the stock PROM and the chain loader on the Fuel with the V12 as its only display."""
    BOOT = (HERE / "boot").read_text()

    def load(self, name):
        return tomllib.loads((CHECKS / f"{name}.toml").read_text())

    def test_the_check_is_the_prom_twins_shim_lines_then_the_v12_desktops_markers_screens_and_facts(self):
        mine, prom, vpro = self.load("fuel-vpro-prom-desktop"), self.load("fuel-prom-desktop"), self.load("fuel-vpro-desktop")
        res = lambda c: [m["re"] for m in c["marker"]]
        board = res(prom).index(r"board Fuel \(IP34\), CPU R14000, RAM 512 MiB")
        self.assertEqual(res(mine), res(prom)[:board + 1] + res(vpro)[res(vpro).index(r"board Fuel \(IP34\), CPU R14000, RAM 512 MiB") + 1:])
        for table in ("screen", "begin_logon", "fact"):
            self.assertEqual(mine[table], vpro[table], table)
        self.assertFalse(mine["about"].startswith("Refused"))
        self.assertIn("boot fuel-vpro-prom-desktop", mine["run"])

    def test_the_run_fits_only_the_v12_builds_the_stage_for_it_and_binds_a_store_the_prom_set_console_d_in(self):
        boot = self.BOOT
        self.assertIn('[ -z "$vpro_prom" ] || qemu_extra="-device sgi-odyssey,slot=widget-13,product=v12"', boot)
        self.assertIn('[ $check != fuel-prom-desktop ] || nfeatures=",fuel,vpro"', boot)
        # a first PROM run on a new store, with no V12 so that its menu is on the serial line, sets console through the PROM's own monitor
        self.assertIn("send:setenv console d", boot)
        # with console=d the Fuel's default AutoLoad=Yes would boot past the menu the V12 run types at
        self.assertIn("send:setenv AutoLoad No", boot)
        # the store stays the PROM's: the first run keeps its copies, the check reads the byte back, and the V12 run binds the same directory
        self.assertIn("DEVARC_NVRAM=$out/stores DEVARC_NVRAM_KEEP=1 DEVARC_PRELUDE='expect:Option?", boot)
        self.assertIn('skip=15 count=1', boot)
        self.assertIn("DEVARC_NVRAM=${vpro_prom:+$out/stores}$nvram DEVARC_PRELUDE=$prelude", boot)
        self.assertIn('os.environ.get("DEVARC_NVRAM_KEEP")', (HERE.parent.parent / "devarc/run-qemu.py").read_text())


class Onyx350KonaPromCheckTest(unittest.TestCase):
    """onyx350-kona-prom-desktop is the stock PROM and the chain loader on the Onyx 350 with the pipe as its only display."""
    BOOT = (HERE / "boot").read_text()

    def load(self, name):
        return tomllib.loads((CHECKS / f"{name}.toml").read_text())

    def test_the_check_is_the_shim_lines_then_the_pipe_desktops_markers_screens_and_facts(self):
        mine, prom, pipe = (self.load(f"onyx350-{n}") for n in ("kona-prom-desktop", "prom-desktop", "kona-desktop"))
        res = lambda c: [m["re"] for m in c["marker"]]
        # the shim lines and the board line are the PROM route's, which sees more RAM than the reset-vector stage
        self.assertEqual(res(mine), res(prom)[:5] + res(pipe)[1:])
        for table in ("screen", "begin_logon", "fact"):
            self.assertEqual(mine[table], pipe[table], table)

    def test_the_run_binds_a_store_the_prom_set_console_d_in_and_fits_the_pipe_alone(self):
        self.assertIn("onyx350-kona-prom-desktop) check=onyx350-prom-desktop; kona_prom=1", self.BOOT)
        self.assertIn('want=onyx350-up-setup; [ -z "${kona_prom:-}" ] || want=onyx350-kona-up-setup ;;', self.BOOT)
        first = self.BOOT.split('if [ -n "$kona_prom$vpro_prom" ]; then')[1].split("\n  fi\n")[0]
        # the store goes back to the directory the check's run binds, and is read back; AutoLoad=Y would boot past the menu that run types at
        for text in ("DEVARC_NVRAM=$out/stores DEVARC_NVRAM_KEEP=1", "send:setenv console d", "send:setenv AutoLoad No", 'if="$out/stores/nvram0.raw" bs=1 skip=15 count=1'):
            self.assertIn(text, first)
        self.assertIn("/-device sgi-kona,slot=widget-10,product=ir4}", self.BOOT)
        self.assertIn('FEATURES=",pic,vpro,kona-display', self.BOOT)


class Ip35LittleEndianPromChecksTest(unittest.TestCase):
    """The IP35 little-endian PROM is written by one shim run, `reflashcommit`, because QEMU rewrites the board record when it creates the machine."""
    BOOT = (HERE / "boot").read_text()
    TWINS = {
        "origin300-le-prom-desktop": "origin300-prom-desktop", "fuel-le-prom-desktop": "fuel-vpro-prom-desktop", "origin350-le-prom-desktop": "origin350-prom-desktop",
        "onyx350-le-prom-desktop": "onyx350-kona-prom-desktop",
    }

    def check(self, name):
        return tomllib.loads((CHECKS / f"{name}.toml").read_text())

    def test_each_is_its_twins_check_with_the_three_shim_lines_replaced_by_the_one_run_the_shim_prints(self):
        for mine, twin in self.TWINS.items():
            with self.subTest(mine):
                c, base = self.check(mine), self.check(twin)
                self.assertIn(f"{mine}) check={twin.replace('-vpro', '').replace('-kona', '')}; le_ip35=1", self.BOOT)
                pick = lambda x: ({s["shot"]: (s["crop"], s["sha256"]) for s in x["screen"]}, x.get("begin_logon"), x.get("fact"), x.get("click"), x.get("keys"), x.get("blob"))
                self.assertEqual(pick(c), pick(base))
                res = [m["re"] for m in base["marker"]]
                self.assertEqual(res[:3], ["shim: sector 0 rewritten with the dual-order block and the stub; the mode word is still big-endian", "shim: record and layer written to the flash tail", "shim: mode word bit 15 cleared"])
                # the shim's disk carries the whole image and the saved code area, 8 MiB to the twin's 4
                disk = [r.replace(" 4 MiB,", " 8 MiB,") if r.startswith("scsi\\(0\\) target 2:") else r for r in res[3:]]
                # the running PROM keeps its 248 KiB of low memory from NT; a dump from 1 to 2 GiB makes both counts end on the same whole 4 MiB
                disk = [re.sub(r"\[(\d+) MB Memory", lambda m: f"[{int(m[1]) - (not 1024 < int(m[1]) < 2048)} MB Memory", r) for r in disk]
                # the layer's own line: it gives the PROM its exception vectors back before NT's loader
                self.assertIn('vectors: the PROM.s words back, BEV on', [m["re"] for m in c["marker"]])
                self.assertEqual([m["re"] for m in c["marker"] if m["re"] != 'vectors: the PROM.s words back, BEV on'], ["shim: code area rewritten with the full image; mode word bit 15 cleared"] + disk)
                self.assertIn(f"boot {mine}", c["run"])

    def test_the_tezro_takes_the_v12_desktops_screens_and_lines(self):
        c, v12 = self.check("tezro-le-prom-desktop"), self.check("tezro-vpro-desktop")
        self.assertIn("tezro-le-prom-desktop) check=tezro-prom-desktop; le_ip35=1 vpro_prom=1", self.BOOT)
        for table in ("screen", "begin_logon"):
            self.assertEqual(c[table], v12[table], table)
        self.assertLessEqual({m["re"] for m in v12["marker"] if m["re"].startswith("VPro:")}, {m["re"] for m in c["marker"]})
        self.assertIn("boot tezro-le-prom-desktop", c["run"])

    def test_the_route_writes_the_image_and_commits_it_in_one_shim_run_with_no_install_between(self):
        self.assertIn('[ -z "$le_ip35" ] || prelude="expect:Option?;send:5;sleep:3;send:boot -f $boot reflashcommit"', self.BOOT)
        self.assertIn('[ -z "$le_ip35" ] || pic_prelude="expect:Option?;send:5;sleep:3;send:boot -f $boot reflashcommit;expect:$last"', self.BOOT)
        # the assignments before the python3 command must stay one continued line, or the machine and the prelude never reach the runner
        self.assertRegex(self.BOOT, r'DEVARC_SEQ=\$seq DEVARC_NVRAM="\$out/stores"[^\n]*\\\n  DEVARC_PRELUDE=\$pic_prelude \\\n  DEVARC_QEMU_ARGS=[^\n]*\\\n[^\n]*run-qemu.py" ip35prom')
        self.assertEqual(self.BOOT.count("reflashcommit;") + self.BOOT.count("reflashcommit\""), 3)

    def test_the_start_check_needs_a_little_endian_config0_after_the_reset(self):
        c = self.check("origin300-le-prom-start")
        log = ["Option? 5", "shim: sectors rewritten 00000015", "shim: code area rewritten with the full image; mode word bit 15 cleared", "shim: mode word 549a2985",
               "shim: little-endian", "shim: payload byte sum 0", "shim: cold reset of the node"]
        for config0, ok in (("6c9a2984", True), ("6c9aa985", False)):
            with self.subTest(config0), tempfile.TemporaryDirectory() as d:
                d = pathlib.Path(d)
                (d / "log").write_text("\n".join(log) + "\n")
                (d / "regs").write_text(f"CPU#0\npc=0x1\nCP0 Status  0x24407c80\n    Config0 0x{config0} Config1 0x7e000001\n")
                problems = bc.verify(c, d / "log", {}, {"regs": d / "regs"})
                self.assertEqual(problems == [], ok, problems)


class Ip35LogonGateStartTest(unittest.TestCase):
    """NT moves the Begin Logon box after a few idle seconds and the gate's crop is its first position, so the gate has to poll from the start of the run."""

    def test_the_prom_desktop_checks_poll_for_begin_logon_from_the_start_of_the_run(self):
        text = (HERE / "boot").read_text()
        prom = text[text.index("case $check in origin350-prom-stage|"):]
        chain = text[text.index("elif [ $port = ip35 ] && {"):text.index("elif [ $port = ip35 ]; then")]
        starts = [float(t) for part in (prom[:prom.index("\nesac")], chain) for t in re.findall(r"(\d+(?:\.\d+)?)@\$\([^)]*[ -]logon\)", part)]
        self.assertGreaterEqual(len(starts), 4, "the gates were not found")
        self.assertEqual([t for t in starts if t > 10], [], "a gate that starts polling late misses the box at its first position")


class Ip27LittleEndianPromChecksTest(unittest.TestCase):
    """The *-le-prom-desktop checks reach each chain-loaded desktop's disk and screens through the little-endian PROM rebuild in the node's own flash."""
    BOOT = (HERE / "boot").read_text()
    # check -> (its chain-loader twin, the Setup check whose disk both boot)
    TWINS = {
        "origin200-le-prom-desktop": ("origin200-prom-desktop", "rad4-setup"),
        "origin200-mp-le-prom-desktop": ("origin200-mp-prom-desktop", "origin200-mp-setup"),
        "origin2000-le-prom-desktop": ("origin2000-prom-desktop", "origin2000-rad4km-setup"),
        "origin2000-mp2-le-prom-desktop": ("origin2000-mp2-prom-desktop", "origin2000-rad4km-mp2-setup"),
        "onyx2-le-prom-desktop": ("onyx2-prom-desktop", "origin2000-setup"),
    }

    def check(self, name):
        return tomllib.loads((CHECKS / f"{name}.toml").read_text())

    def test_each_is_its_twins_desktop_without_the_shim_and_the_stock_monitors_commands(self):
        for mine, (twin, _) in self.TWINS.items():
            with self.subTest(mine):
                c, base = self.check(mine), self.check(twin)
                pick = lambda x: ({s["shot"]: (s["crop"], s["sha256"]) for s in x["screen"]}, x.get("begin_logon"), x.get("fact"), x.get("click"), x.get("keys"), x.get("blob"))
                self.assertEqual(pick(c), pick(base))
                stock = [m["re"] for m in base["marker"] if "shim:" in m["re"] or "Graphics" in m["re"] or "KONA" in m["re"]]
                self.assertTrue(stock)
                # the layer's own line: it gives the PROM its exception vectors back before NT's loader
                self.assertIn('vectors: the PROM.s words back, BEV on', [m["re"] for m in c["marker"]])
                self.assertEqual([m["re"] for m in c["marker"] if m["re"] != 'vectors: the PROM.s words back, BEV on'], [m["re"] for m in base["marker"] if m["re"] not in stock])
                self.assertIn("shim: ", [a["re"] for a in c["absent"]])
                self.assertIn("entered from the boot block: record for IP27", [m["re"] for m in c["marker"]])

    def test_each_run_line_names_the_inputs_the_route_reads(self):
        for mine in self.TWINS:
            with self.subTest(mine):
                run = self.check(mine)["run"]
                for want in ("IP27PROM_PAYLOAD=", "QEMU=", f"boot {mine}"):
                    self.assertIn(want, run)
                self.assertEqual("IO6_PROM=" in run, not mine.startswith("origin200-"))

    def test_boot_gives_each_the_setup_disk_and_the_machine_of_its_twin(self):
        for mine, (twin, setup) in self.TWINS.items():
            with self.subTest(mine):
                self.assertRegex(self.BOOT, rf"(?m)^  [^\n#]*\b{mine}\b[^\n]*\) want={setup} ;;")
                # every machine line that names the twin names this check too
                for line in re.findall(rf"(?m)^[a-z0-9|-]*\b{twin}\b[a-z0-9|-]*\) [^\n]*", self.BOOT):
                    self.assertRegex(line, rf"\b{mine}\b", twin)

    def test_the_route_builds_the_little_endian_prom_and_runs_the_image_as_the_nodes_own_flash(self):
        for mine in self.TWINS:
            self.assertRegex(self.BOOT, rf"(?m)^case \$check in [^\n]*\b{mine}\b[^\n]*\) stage=le ;; esac$")
        for want in ("ip27/prom/build.sh --order le --features nt-handover /o/prom", 'freelink.py" image ip27', 'freelink.py" check ip27', 'ip27le.py" image ', 'ip27le.py" check ',
                     "ip27_flash=$out/devarc/flash-ip27le.bin", "export IP27_BOARD=ip27le", 'run.sh" "$QEMU" "$ip27_flash"'):
            self.assertIn(want, self.BOOT)
        self.assertIn('run-qemu.py" "${IP27_BOARD:-ip27}"', (HERE.parent.parent / "ip27/guest/run.sh").read_text())

    def stage(self, port, **env):
        """What `boot` picks before the lists that name the chain loader's checks."""
        block = self.BOOT[self.BOOT.index("stage=${STAGE:-devarc}\n"):self.BOOT.index("ramdisk=${RAMDISK:-0}")]
        return subprocess.run(["bash", "-c", f"port={port}\n{block}\necho $stage"], capture_output=True, text=True, env={"PATH": "/usr/bin:/bin", **env}).stdout.strip()

    def test_every_other_origin_check_takes_the_route_too_unless_the_bench_stage_is_named(self):
        self.assertEqual([self.stage("ip27"), self.stage("ip27", STAGE="devarc"), self.stage("ip35")], ["le", "devarc", "devarc"])

    def test_the_origin_200_checks_set_the_origin_200_record_and_no_other_does(self):
        # QEMU patches the Origin 200's machine type into an unbound flash only; the node's own flash needs it set when the image is made
        self.assertRegex(self.BOOT, r'ip27le.py" image [^\n]*\$o200_record')
        self.assertRegex(self.BOOT, r'ip27le.py" check [^\n]*\$o200_record')
        # `origin200*` also matched the Origin 2000's checks, whose PROM then named its board MotherBoard
        line = re.search(r'(?m)^  local (o200_record="".*)$', self.BOOT).group(1)
        for machine, want in (("", "--origin200"), ("origin200", "--origin200"), ("origin2000-deskside,nodes=1,baseio-preset=io6g", ""), ("onyx2-rack,nodes=1", "")):
            with self.subTest(machine):
                got = subprocess.run(["bash", "-c", f"machine={machine}; {line}; printf %s \"$o200_record\""], capture_output=True, text=True, check=True).stdout
                self.assertEqual(got, want)

    def test_setup_and_its_restarts_run_from_the_little_endian_prom(self):
        build = self.BOOT[self.BOOT.index('  if [ -n "$chain_setup" ]; then\n    chain_setup_image'):]
        build = build[:build.index("\n  fi\n") + 6]
        stubs = "chain_setup_image() { echo chain; }; octane_prom_flash() { echo octane; }; ip27_le_flash() { echo le; }; ctr() { echo stage; }; tail() { :; }; out=/nonexistent;"
        for want, env in (("le", "board=ip27"), ("stage", "board=ip27 STAGE=devarc"), ("stage", "board=ip27 blank=1"), ("chain", "board=ip27 chain_setup=1"), ("stage", "board=ip35")):
            with self.subTest(env):
                r = subprocess.run(["bash", "-c", f'{stubs} nfeatures= blank= chain_setup= ip27_flash= {env}\n{build.replace(">" + chr(34) + "$out/devarc-build.log" + chr(34) + " 2>&1", "")}\necho "flash=$ip27_flash"'],
                                   capture_output=True, text=True)
                self.assertEqual(r.stdout.split("\n")[:2], [want, "flash=/nonexistent/devarc/flash-ip27le.bin" if want == "le" else "flash="], r.stderr)

    def test_each_node_gets_a_flash_of_its_own(self):
        block = self.BOOT[self.BOOT.index("ip27_le_machine() {"):self.BOOT.index("# `indy_le_flash` builds")] + "ip27_le_machine"
        for machine, others in (("", 0), ("origin2000-deskside,nodes=1,baseio-preset=io6g", 0), ("origin2000-deskside,nodes=2,baseio-preset=io6g", 1), ("origin2000-deskside,nodes=4,baseio-preset=io6g", 3)):
            with self.subTest(machine), tempfile.TemporaryDirectory() as d:
                (pathlib.Path(d) / "f").write_bytes(b"flash")
                r = subprocess.run(["bash", "-euc", f"machine={machine} qemu_extra= IO6_PROM=io6 out={d} ip27_flash={d}/f\n{block}\necho $machine; echo $qemu_extra"], capture_output=True, text=True)
                self.assertEqual(r.returncode, 0, r.stderr)
                m, extra = r.stdout.splitlines()
                self.assertEqual(re.findall(r"node(\d)-flash=flash(\d)", m), [(str(n), str(n)) for n in range(1, others + 1)])
                self.assertEqual(extra.count("-blockdev"), others)
                self.assertEqual([f.stat().st_size for f in pathlib.Path(d).glob("flash*.raw")], [1 << 20] * others)

    def test_every_machine_but_the_origin_200_gets_the_base_io_prom(self):
        # `origin200*` also matched the Origin 2000's machines, which ran with no base I/O PROM
        line = re.search(r"(?m)^  (case \$machine in [^\n]*io-prom=\$\{IO6_PROM.*)$", self.BOOT).group(1)
        for machine, want in (("", ""), ("origin200", "origin200"), ("origin200,nodes=2", "origin200,nodes=2"), ("onyx2-rack,nodes=1,io-prom=mine", "onyx2-rack,nodes=1,io-prom=mine"),
                              ("origin2000-deskside,nodes=1", "origin2000-deskside,nodes=1,io-prom=io6"), ("onyx2-rack,nodes=1", "onyx2-rack,nodes=1,io-prom=io6")):
            with self.subTest(machine):
                got = subprocess.run(["bash", "-c", f"machine={machine} IO6_PROM=io6; {line}; printf %s \"$machine\""], capture_output=True, text=True, check=True).stdout
                self.assertEqual(got, want)


class CheckTextRunStateTest(unittest.TestCase):
    # These said "Never run" or "Not run" after the status pages recorded passes (octane-prom-desktop 2026-12-11, the Origin 300 pair on an earlier disk).
    def test_a_check_that_has_passed_does_not_say_it_never_ran(self):
        le = [f"{m}-le-prom-desktop" for m in ("origin300", "fuel", "origin350", "tezro", "onyx350", "origin200", "origin200-mp", "origin2000", "origin2000-mp2", "onyx2")]
        for check in ("octane-prom-desktop", "octane2-prom-desktop", "origin300-prom-desktop", "origin300-return", *le):
            with self.subTest(check):
                about = tomllib.loads((CHECKS / f"{check}.toml").read_text())["about"]
                self.assertIsNone(re.search(r"\b(never|not) run\b", about, re.I), about)


class SetupDoneCropTest(unittest.TestCase):
    # The Indigo2 run of 2026-12-18 put the pointer's tip at y 494 over the old 90-row crop (to y 504), so the gate never matched and the Setup run waited out its cap.
    def test_the_install_done_crop_stops_above_the_pointer(self):
        for check in ("indy-setup", "indigo2-setup", "indigo2-express-setup"):
            with self.subTest(check):
                screen = next(s for s in tomllib.loads((CHECKS / f"{check}.toml").read_text())["screen"] if s["shot"] == "install-done")
                _, y, _, h = screen["crop"]
                self.assertLessEqual(y + h, 490)


class Ip22SetupCrashDumpTest(unittest.TestCase):
    # The Setup disks of the dump checks had no crash dump INF: only the generic Setup branch passed CRASHDUMP to prepare, so the pagefile was never armed.
    def test_the_ip22_setup_run_builds_the_tree_with_the_crash_dump_inf_when_asked(self):
        boot = (HERE / "boot").read_text()
        prepare = re.search(r'^  (\S+ )*?BENCH=1 NT_CD=\$NT_KITS\S+ HAL=\S+ip22\.dll\S* OEM_FILES.*?tools/ntsetup/prepare', boot, re.S | re.M).group(0)
        self.assertIn("CRASHDUMP=${SETUP_CRASHDUMP:-}", prepare)


class Origin300UsbTextTest(unittest.TestCase):
    """The three Origin 300 checks that boot the USB Setup disk: their usbohci lines are lines the driver prints, and their crops fit its 640 x 480 console."""
    NAMES = ("origin300-usb", "origin300-prom-desktop", "origin300-serial")

    def check(self, name):
        return tomllib.loads((CHECKS / f"{name}.toml").read_text())

    def test_each_usbohci_marker_is_a_line_the_driver_prints(self):
        src = (HERE.parent.parent / "drivers/usbohci/src/lib.rs").read_text()
        said = re.findall(r'say(?:_hex)?\(NAME, "([^"]*)"', src)
        self.assertIn("bus address ", said)
        # the port-driver core prints "ready" for every chip
        self.assertIn('say(C::NAME, "ready")', (HERE.parent.parent / "drivers/ps2port/src/lib.rs").read_text())
        said.append("ready")
        for name in self.NAMES:
            marks = [m["re"][len("usbohci: "):] for m in self.check(name)["marker"] if m["re"].startswith("usbohci: ")]
            self.assertGreaterEqual(len(marks), 6, name)
            for mark in marks:
                self.assertTrue(any(mark.startswith(t) for t in said), (name, mark))

    def test_the_screens_fit_a_640_by_480_console(self):
        for name in self.NAMES:
            c = self.check(name)
            crops = [s["crop"] for s in c["screen"]] + [c["begin_logon"]["crop"]]
            for x, y, w, h in crops:
                self.assertTrue(x + w <= 640 and y + h <= 480, (name, (x, y, w, h)))


class Ip35SetupDiskCheckFilesTest(unittest.TestCase):
    """origin350-mp-prom-desktop-server, origin350-prom-boot and origin300-mp-logon boot Setup-made disks, whose stock VGA is 640 x 480."""
    NAMES = ("origin350-mp-prom-desktop-server", "origin350-prom-boot", "origin300-mp-logon")
    # ioc4ser loads before ioc4kbd (2026-12-18 run of the Server disk)
    IOC4_LOG = """4 System Processors [256 MB Memory] MultiProcessor Kernel
ioc4ser: IOC4 at bus address 10000000
ioc4ser: loopback at 9600 bytes ok 00000100
ioc4ser: loopback at 115200 bytes ok 00000100
ioc4ser: received by interrupt 00000001
ioc4ser: received by poll 00000000
ioc4ser: COM1 is the IOC4's UART 1
ioc4kbd: IOC4 at bus address 10000000
ioc4kbd: keyboard reset replies 00aafa02
ioc4kbd: keyboard enable replies 0000fa01
ioc4kbd: mouse reset replies 00aafa03
ioc4kbd: mouse enable replies 0000fa01
ioc4kbd: ready
"""

    def check(self, name):
        return tomllib.loads((CHECKS / f"{name}.toml").read_text())

    def test_every_crop_lies_inside_the_640_by_480_screen(self):
        for name in self.NAMES:
            c = self.check(name)
            crops = [s["crop"] for s in c.get("screen", []) + c.get("proof", []) + ([c["begin_logon"]] if "begin_logon" in c else [])]
            self.assertTrue(crops, name)
            for x, y, w, h in crops:
                self.assertTrue(x >= 0 and y >= 0 and x + w <= 640 and y + h <= 480, (name, (x, y, w, h)))

    def test_the_server_markers_follow_the_order_the_log_prints_the_ioc4_drivers_in(self):
        marks = [m for m in self.check("origin350-mp-prom-desktop-server")["marker"] if m["re"].startswith(("ioc4ser:", "ioc4kbd:"))]
        self.assertNotIn("ioc4ser: UART clock Hz", [m["re"] for m in marks])
        with tempfile.TemporaryDirectory() as d:
            log = pathlib.Path(d) / "serial.log"
            log.write_text(self.IOC4_LOG)
            self.assertEqual(bc.verify({"name": "t", "marker": marks}, log, {}), [])

    def test_the_server_check_takes_the_origin_350_dialog_and_desktop_of_the_same_stock_vga(self):
        # the Server's own Setup run (origin350-server-setup) hashes to these at 640 x 480 x 4
        self.assertEqual(self.check("origin350-mp-prom-desktop-server")["screen"], self.check("origin350-prom-desktop")["screen"])

    def test_both_origin_350_logon_gates_are_the_begin_logon_prompt_text_at_the_box_s_first_position(self):
        # NT moves the box after a while without input, and its hand is animated: only the prompt text is the same in every frame
        gate = self.check("origin350-mp-prom-desktop-server")["begin_logon"]
        self.assertEqual(gate["crop"], [257, 171, 172, 22])
        boot = self.check("origin350-prom-boot")["screen"]
        self.assertEqual([(s["shot"], s["crop"], s["sha256"]) for s in boot], [("logon", gate["crop"], gate["sha256"])])

    def test_the_origin_300_logon_check_expects_the_usb_controller_with_no_device_on_it_and_no_ioc3_keyboard(self):
        c = self.check("origin300-mp-logon")
        res = [m["re"] for m in c["marker"]]
        self.assertFalse([r for r in res if r.startswith("ioc3kbd")])
        src = (HERE.parent.parent / "drivers/usbohci/src/lib.rs").read_text()
        said = re.findall(r'say(?:_hex)?\(NAME, "([^"]*)"', src) + ["ready"]
        marks = [r[len("usbohci: "):] for r in res if r.startswith("usbohci: ")]
        self.assertEqual(len(marks), 5)
        for mark in marks:
            self.assertTrue(any(mark.startswith(t) for t in said), mark)
        # boot fits no usb-kbd or usb-mouse to this check, so the driver finds no device
        self.assertIn("usbohci: devices on the bus 00000000", res)
        line = re.search(r"(?m)^origin300-mp-logon\) .*\n.*$", (HERE / "boot").read_text()).group(0)
        self.assertNotIn("usb-kbd", line)

    def test_the_origin_300_logon_crops_leave_out_the_animated_hand(self):
        # the shot is taken at a fixed time, so a crop over the hand (x 188 to 230, y 155 to 215) flips between two frames
        for s in self.check("origin300-mp-logon")["screen"]:
            x, y, w, h = s["crop"]
            self.assertTrue(x + w <= 188 or x >= 230 or y + h <= 155 or y >= 215, s["crop"])


class Screen640LintTest(unittest.TestCase):
    """The IP35 family's Setup disks boot the stock VGA at 640 x 480 and the Indy's Newport frame is 1280 x 1024; a check recorded on another screen or against another run's markers fails lint."""
    GATE = '[begin_logon]\ncrop = {crop}\nsha256 = "{sha}"\n'
    TEXT_GATE = ([257, 171, 172, 22], "3dbe3b8b159e87b80c73bffe2b015bbf9bc9100cf7fb90c28a7338c0625d78cd")
    LOG = "2 System Processors [256 MB Memory] MultiProcessor Kernel\nioc4ser: IOC4 at bus address 10000000\nioc4ser: COM1 is the IOC4's UART 1\nioc4kbd: ready\n"

    def lint(self, name, text, logs=None):
        return bc.lint_problems({f"checks/{name}.toml": text}, "", logs)

    def test_a_crop_outside_the_640_by_480_screen_fails(self):
        got = self.lint("tezro-x", '[[screen]]\nshot = "desktop"\ncrop = [0, 572, 58, 28]\nsha256 = "00"\n')
        self.assertEqual(len(got), 1)
        self.assertIn("outside the 640 x 480 screen", got[0])
        self.assertEqual(self.lint("tezro-x", '[[screen]]\ncrop = [0, 452, 58, 28]\n'), [])

    def test_a_logon_gate_hash_not_recorded_on_a_640_by_480_screen_fails(self):
        # fuel-head-e-isp, origin350-mp-prom-desktop and tezro-audio held this one: an 800 x 600 position, inside the frame but never matching
        got = self.lint("fuel-x", self.GATE.format(crop=[236, 160, 326, 120], sha="ade5cf00b09a91860c14dadae0c317e16b86ff715ce7bb2289f8392a8ec369d2"))
        self.assertEqual(len(got), 1)
        self.assertIn("begin_logon", got[0])
        self.assertEqual(self.lint("fuel-x", self.GATE.format(crop=self.TEXT_GATE[0], sha=self.TEXT_GATE[1])), [])

    def test_graphics_board_checks_and_other_families_are_not_held_to_640_by_480(self):
        big = '[[screen]]\ncrop = [0, 996, 58, 28]\n'
        for name in ("fuel-vpro-desktop", "onyx350-kona-desktop", "octane-desktop"):
            self.assertEqual(self.lint(name, big), [], name)

    def test_the_stop_screen_is_the_720_by_400_text_mode(self):
        self.assertEqual(self.lint("tezro-stop", '[[screen]]\nshot = "stop"\ncrop = [0, 0, 720, 144]\n'), [])
        self.assertEqual(len(self.lint("tezro-stop", '[[screen]]\nshot = "stop"\ncrop = [0, 300, 720, 144]\n')), 1)

    def test_markers_that_contradict_the_committed_serial_log_fail(self):
        ok = "".join(f'[[marker]]\nre = {r!r}\n' for r in ("ioc4ser: IOC4 at bus address", "ioc4ser: COM1 is the IOC4's UART 1", "ioc4kbd: ready"))
        self.assertEqual(self.lint("tezro-x", ok, {"tezro-x": self.LOG}), [])
        swapped = "".join(f'[[marker]]\nre = {r!r}\n' for r in ("ioc4kbd: ready", "ioc4ser: IOC4 at bus address"))
        got = self.lint("tezro-x", swapped, {"tezro-x": self.LOG})
        self.assertEqual(len(got), 1)
        self.assertIn("ioc4ser: IOC4 at bus address", got[0])
        stale = ok + "[[marker]]\nre = 'ioc4ser: UART clock Hz'\n"
        self.assertEqual(len(self.lint("tezro-x", stale, {"tezro-x": self.LOG})), 1)

    def test_the_repository_passes(self):
        files = sorted((HERE / "checks").glob("*.toml"))
        self.assertEqual(bc.lint_problems({str(f): f.read_text() for f in files}, "", bc.serial_logs(files)), [])
        self.assertTrue({"origin350-mp-prom-desktop", "fuel-head-e-isp", "tezro-audio"} <= set(bc.serial_logs(files)))

    def test_the_indys_newport_screen_is_1280_by_1024_and_a_crop_beyond_it_fails(self):
        self.assertEqual(self.lint("indy-blank-iso-setup", '[[screen]]\ncrop = [0, 997, 58, 27]\n'), [])
        got = self.lint("indy-blank-iso-setup", '[[answer]]\ncrop = [1000, 0, 400, 60]\n')
        self.assertEqual(len(got), 1)
        self.assertIn("outside the 1280 x 1024 screen", got[0])

    def test_the_indys_stop_screen_is_its_desktops_frame_not_vga_text_mode(self):
        self.assertEqual(self.lint("indy-stop", '[[screen]]\nshot = "stop"\ncrop = [0, 990, 1280, 34]\n'), [])

    def test_the_indy_is_not_held_to_the_ip35_logon_gates_and_the_express_board_to_no_screen(self):
        gate = self.GATE.format(crop=[560, 300, 244, 76], sha="b2" * 32)
        self.assertEqual(self.lint("indy-desktop", gate), [])
        self.assertEqual(self.lint("indigo2-express-gdi", '[[screen]]\ncrop = [0, 0, 1600, 1200]\n'), [])

    def test_tezro_audio_names_the_wav_audiodev_on_the_tezro_s_own_dm8(self):
        # QEMU's Tezro builds the DM8 itself, so it takes the backend by a global; with no audiodev it warns "no default audio driver" and records nothing
        line = next(l for l in (HERE / "boot").read_text().splitlines() if "sgi-dm8.audiodev=snd0" in l)
        self.assertIn("tezro-audio", line)


class IndyBlankCheckTest(unittest.TestCase):
    """indy-blank-iso-setup is indy-iso-setup's machine on an empty disk: arcinst's menus are typed on the stage's console, then Setup is answered by key."""
    BOOT = (HERE / "boot").read_text()
    BRANCH = BOOT[BOOT.index("if [ $check = indy-setup ] ||"):BOOT.index("case $check in\norigin200-*|origin2000-*|onyx2-*) ip27_setup_for")]
    CHECK = tomllib.loads((CHECKS / "indy-blank-iso-setup.toml").read_text())

    def test_it_makes_no_setup_disk_and_types_arcinsts_menus_and_the_answers(self):
        self.assertIn('[ -n "${SETUP_INNER:-}" ] || [ -n "$blank" ] || {', self.BRANCH)
        self.assertIn("export DEVARC_PRELUDE=$arcinst_prelude", self.BRANCH)
        self.assertIn('"$here/bootcheck" answers "$here/checks/$toml.toml" "$out" png', self.BRANCH)
        self.assertIn("installed/$toml.toml", self.BRANCH)

    def test_every_screen_it_claims_is_one_its_answers_save(self):
        saved = {a["name"] for a in self.CHECK["answer"]}
        self.assertLessEqual({s["shot"] for s in self.CHECK["screen"]}, saved)

    def test_the_answers_end_at_the_desktop_after_the_logon(self):
        names = [a["name"] for a in self.CHECK["answer"]]
        self.assertEqual(names[-3:], ["begin-logon", "logon-dialog", "desktop"])
        self.assertEqual(len(names), len(set(names)))

    def test_the_hashes_of_neighbouring_answers_differ_so_no_screen_answers_for_the_next(self):
        hashes = [a["sha256"] for a in self.CHECK["answer"]]
        self.assertEqual(len(hashes), len(set(hashes)))

    def test_the_manifest_of_what_an_attended_install_leaves_is_beside_the_check(self):
        self.assertTrue((HERE / "installed/indy-blank-iso-setup.toml").is_file())


class Indigo2BlankChecksTest(unittest.TestCase):
    """The Indigo2's blank-disk checks are indy-blank-iso-setup's route on the Indigo2's own machine and flash, one per graphics board."""
    BOOT = IndyBlankCheckTest.BOOT
    NAMES = ["indigo2-newport-blank-iso-setup", "indigo2-express-blank-iso-setup", "indigo2-impact-blank-iso-setup"]

    def test_each_check_is_answered_to_the_desktop_and_claims_only_screens_it_saves(self):
        for name in self.NAMES:
            with self.subTest(check=name):
                check = tomllib.loads((CHECKS / f"{name}.toml").read_text())
                names = [a["name"] for a in check["answer"]]
                self.assertEqual(names[-3:], ["begin-logon", "logon-dialog", "desktop"])
                self.assertLessEqual({s["shot"] for s in check["screen"]}, set(names))
                self.assertEqual(len(names), len({a["sha256"] for a in check["answer"]}))
                self.assertTrue((HERE / f"installed/{name}.toml").is_file())

    def test_boot_runs_the_newport_check_as_the_indigo2s_family_cd_setup(self):
        self.assertIn("indigo2-newport-iso-setup) check=indigo2-iso-setup", self.BOOT)

    def test_the_impact_check_runs_the_cd_setup_on_the_impact_model_with_the_impact_layer(self):
        self.assertIn('[[ $check != indigo2-impact-*setup ]] || { display=mgras; export DEVARC_GRAPHICS=solidimpact; }', self.BOOT)
        self.assertIn('nfeatures=",impact-gio,indigo2"', self.BOOT)

    def test_the_express_checks_flash_carries_the_users_files_for_the_prom_to_stage(self):
        flash = self.BOOT[self.BOOT.index("indigo2_le_flash() {"):]
        flash = flash[:flash.index("\n}\n")]
        self.assertEqual(flash.count('${express_dir:+--express "$express_dir"}'), 2, "the image and its check")
        self.assertIn("express_dir=$EXPRESS_FILES", IndyBlankCheckTest.BRANCH)


class PicBlankChecksTest(unittest.TestCase):
    """The Origin 350, Tezro and Onyx 350 install from the SGI CD on a blank disk, on the bench card and on each display board they take."""
    NAMES = [f"{m}-blank-iso-setup" for m in ("origin350", "tezro", "tezro-vpro", "onyx350", "onyx350-vpro", "onyx350-kona")]

    def test_each_check_is_answered_to_the_desktop_and_wants_the_bcm5701_installed(self):
        for name in self.NAMES:
            with self.subTest(check=name):
                check = tomllib.loads((CHECKS / f"{name}.toml").read_text())
                names = [a["name"] for a in check["answer"]]
                self.assertEqual(names[-3:], ["begin-logon", "logon-dialog", "desktop"])
                self.assertLessEqual({s["shot"] for s in check["screen"]}, set(names))
                self.assertEqual(len(names), len({a["sha256"] for a in check["answer"]}))
                installed = tomllib.loads((HERE / f"installed/{name}.toml").read_text())
                self.assertIn("bcm570x", [s["name"] for s in installed["service"]])


class EngineRunTest(unittest.TestCase):
    """origamirun against a stand-in `origami` that records its arguments and whose screenshot is a 2 x 1 PPM."""

    def setUp(self):
        self.d = tempfile.TemporaryDirectory()
        self.p = pathlib.Path(self.d.name)
        fake = self.p / "origami"
        fake.write_text(f"""#!{sys.executable}
import pathlib, sys
a = sys.argv[1:]
open({str(self.p / "calls")!r}, "a").write(" ".join(a) + "\\n")
if a[:2] == ["screen", "shot"]:
    pathlib.Path(a[3]).write_bytes(b"P6 2 1 255 abcdef")
if a[:1] == ["run"]:  # origami's own connection to IOC3 port A
    logs = pathlib.Path({str(self.p / "machine" / "logs")!r})
    logs.mkdir(parents=True)
    (logs / "serial-ioc3_a.log").write_text("from port A")
sys.exit(1 if a[:1] == ["resume"] and pathlib.Path({str(self.p / "fail")!r}).exists() else 0)
""")
        fake.chmod(0o755)
        loader = importlib.machinery.SourceFileLoader("origamirun", str(HERE / "origamirun"))
        self.run_mod = importlib.util.module_from_spec(importlib.util.spec_from_loader("origamirun", loader))
        loader.exec_module(self.run_mod)
        (self.p / "flash.bin").write_bytes(b"stage")

    def tearDown(self):
        self.d.cleanup()

    def drive(self, **env):
        drv = self.run_mod.Machine(str(self.p / "origami"), self.p / "machine")
        with unittest.mock.patch.dict(os.environ, env, clear=True):
            # a clock that ticks, so the script's wait for the screen to change ends
            self.run_mod.run(drv, bc, self.p / "flash.bin", self.p / "serial.log", 100, sleep=lambda s: None, clock=itertools.count().__next__)

    def calls(self):
        return [c.replace(f" -m {self.p / 'machine'} --json", "") for c in (self.p / "calls").read_text().splitlines()]

    def test_one_call_per_step(self):
        gate = "0+0+2+1+" + hashlib.sha256(b"abcdef").hexdigest()
        self.drive(DEVARC_QEMU_ARGS="-device usb-kbd", DEVARC_INPUT=f"5@{gate}:sendkey ctrl-alt-delete|6:sendkey ret",
                   DEVARC_SCRIPT="move -600 10 5|click", DEVARC_STOP_AFTER="1")
        calls = self.calls()
        self.assertTrue(calls[0].startswith(f"create {self.p / 'machine'} --preset origin300-2 --prom"), calls[0])
        self.assertIn("run -d --hold --display shm --engine-arg=-device --engine-arg=usb-kbd", calls[1])
        self.assertNotIn("chardev", calls[1])
        self.assertEqual((self.p / "serial.log").read_text(), "from port A")
        self.assertEqual(calls[2:4], ["debug raw --hmp qom-set /machine x-cpu-byte-order little", "resume"])
        for want in ("input key ctrl+alt+delete", "input key enter", "debug raw --hmp mouse_move -600 10"):
            self.assertIn(want, calls)
        self.assertEqual(calls[-1], "stop")
        self.assertEqual((self.p / "origami-flash.bin").stat().st_size, self.run_mod.PROM_BYTES)

    def test_a_failed_step_still_stops_the_machine(self):
        (self.p / "fail").touch()
        with self.assertRaises(SystemExit):
            self.drive()
        self.assertEqual(self.calls()[-1], "stop")


if __name__ == "__main__":
    unittest.main()
