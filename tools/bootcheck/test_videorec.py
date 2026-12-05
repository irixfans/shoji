import contextlib
import importlib.machinery
import importlib.util
import io
import json
import os
import pathlib
import socket
import tempfile
import threading
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
vr = importlib.util.module_from_spec(importlib.util.spec_from_loader("videorec", importlib.machinery.SourceFileLoader("videorec", str(HERE / "videorec"))))
vr.__spec__.loader.exec_module(vr)
bc = importlib.util.module_from_spec(importlib.util.spec_from_loader("bootcheck", importlib.machinery.SourceFileLoader("bootcheck", str(HERE / "bootcheck"))))
bc.__spec__.loader.exec_module(bc)


def ppm(w, h, fill):
    return b"P6\n%d %d\n255\n" % (w, h) + bytes([fill]) * (w * h * 3)


class Clock:
    """A clock the fake sleeper and grabber advance."""

    def __init__(self):
        self.now = 100.0

    def __call__(self):
        return self.now


class ScheduleTest(unittest.TestCase):
    def test_ticks_are_a_steady_rate_from_the_start(self):
        s = vr.Schedule(4)
        self.assertEqual([s.due(n) for n in range(4)], [0, 0.25, 0.5, 0.75])

    def test_a_grab_inside_its_period_takes_the_next_tick(self):
        self.assertEqual(vr.Schedule(2).next_tick(3, 1.62), (4, 0))

    def test_a_late_grab_skips_the_ticks_it_missed(self):
        # tick 3 is due at 1.5 s and ends at 2.8 s; ticks 4 and 5 (2.0, 2.5) passed, so the next is 6 at 3.0 s
        self.assertEqual(vr.Schedule(2).next_tick(3, 2.8), (6, 2))

    def test_finishing_exactly_on_a_tick_does_not_repeat_it(self):
        self.assertEqual(vr.Schedule(2).next_tick(1, 1.0), (2, 0))

    def test_a_rate_of_zero_is_refused(self):
        with self.assertRaises(ValueError):
            vr.Schedule(0)


class FrameTest(unittest.TestCase):
    def test_a_ppm_becomes_a_png_with_the_same_pixels(self):
        w, h = 5, 4
        rgb = bytes((x * 7 + y * 13 + c) & 255 for y in range(h) for x in range(w) for c in range(3))
        png = vr.to_png(b"P6\n# comment\n5 4\n255\n" + rgb)
        self.assertEqual(vr.png_size(png), (5, 4))
        with tempfile.TemporaryDirectory() as d:
            p = pathlib.Path(d) / "f.png"
            p.write_bytes(png)
            self.assertEqual(bc.read_image(p), (w, h, rgb))

    def test_a_png_passes_through(self):
        png = vr.rgb_to_png(2, 2, bytes(12))
        self.assertIs(vr.to_png(png), png)

    def test_a_short_ppm_is_a_failed_grab(self):
        with self.assertRaises(vr.GrabError):
            vr.to_png(ppm(4, 4, 1)[:-5])


class SerialTest(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.TemporaryDirectory()
        self.log = os.path.join(self.d.name, "serial.log")

    def tearDown(self):
        self.d.cleanup()

    def append(self, data):
        with open(self.log, "ab") as f:
            f.write(data)

    def test_only_complete_lines_are_returned_and_the_rest_waits(self):
        t = vr.SerialTail(self.log)
        self.assertEqual(t.poll(), [])  # no file yet
        self.append(b"one\r\ntwo\nthr")
        self.assertEqual(t.poll(), ["one", "two"])
        self.append(b"ee\n\n\n")
        self.assertEqual(t.poll(), ["three"])
        self.append(b"tail")
        self.assertEqual(t.poll(), [])
        self.assertEqual(t.flush(), ["tail"])

    def test_a_cursor_move_ends_a_line_and_a_repeated_line_is_dropped(self):
        t = vr.SerialTail(self.log)
        self.append(b"\x1b[25;1H  Copying a.dll\x1b[25;1H  Copying a.dll\x1b[6;1HSindows HAL\x1b[25;1")
        self.assertEqual(t.poll(), ["  Copying a.dll"])  # "Sindows HAL" waits with the cut escape after it
        self.append(b"H  Copying b.dll\n")
        self.assertEqual(t.poll(), ["Sindows HAL", "  Copying b.dll"])

    def test_what_an_earlier_run_left_in_the_log_is_skipped(self):
        self.append(b"stale\nlines\n")
        t = vr.SerialTail(self.log)
        self.assertEqual(t.poll(), [])
        self.append(b"fresh\n")
        self.assertEqual(t.poll(), ["fresh"])

    def test_a_restarted_log_is_read_again(self):
        t = vr.SerialTail(self.log)
        self.append(b"aaaa\nbbbb\n")
        t.poll()
        with open(self.log, "wb") as f:
            f.write(b"c\n")
        self.assertEqual(t.poll(), ["c"])

    def test_clean_line_drops_escapes_and_control_bytes(self):
        self.assertEqual(vr.clean_line(b"\x1b[31mred\x1b[0m\x00\tx\xff"), "red    x")
        self.assertEqual(len(vr.clean_line(b"x" * 500)), 300)


class CaptureTest(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.TemporaryDirectory()
        self.out = os.path.join(self.d.name, "v.frames")
        self.clock = Clock()

    def tearDown(self):
        self.d.cleanup()

    def capture(self, shots, fps=2, serial=None):
        it = iter(shots)

        def grab():
            self.clock.now += 0.01
            s = next(it)
            if s is None:
                raise vr.GrabError("no display")
            return s

        return vr.Capture(self.out, grab, fps, serial, clock=self.clock)

    def stats(self):
        with open(os.path.join(self.out, "stats.json")) as f:
            return json.load(f)

    def run_ticks(self, cap, n):
        """Runs n ticks, then stops at the (n+1)th wait, as SIGTERM would."""
        stop = threading.Event()
        waits = []

        def wait(s):
            waits.append(s)
            self.clock.now += s
            if len(waits) >= n:
                stop.set()

        cap.run(stop, wait)

    def test_only_frames_that_change_are_kept_with_their_times(self):
        cap = self.capture([ppm(2, 2, 1), ppm(2, 2, 1), ppm(2, 2, 9), ppm(2, 2, 9), ppm(2, 2, 1), ppm(2, 2, 1)])
        self.run_ticks(cap, 4)
        frames, end = vr.load_index(self.out)
        self.assertEqual([t for t, _ in frames], [0.0, 1.0, 2.0])
        self.assertEqual(sorted(os.listdir(self.out)), ["f000001.png", "f000002.png", "f000003.png", "index.tsv", "serial.tsv", "stats.json"])
        self.assertAlmostEqual(end, 2.51, places=2)  # the final grab at 2.0 takes 10 ms, and its frame stays up one more tick

    def test_a_failed_grab_is_counted_and_costs_no_frame(self):
        cap = self.capture([None, ppm(2, 2, 1), None, ppm(2, 2, 1), ppm(2, 2, 1)])
        self.run_ticks(cap, 3)
        stats = self.stats()
        self.assertEqual((stats["errors"], stats["stored_frames"]), (2, 1))
        self.assertEqual(vr.load_index(self.out)[0][0][0], 0.5)

    def test_the_console_is_timed_by_the_tick_that_saw_it(self):
        log = os.path.join(self.d.name, "serial.log")
        cap = self.capture([ppm(2, 2, 1)] * 6, serial=log)
        steps = iter([b"boot\nok\n", b"", b"half"])
        stop = threading.Event()
        waits = []

        def wait(s):
            waits.append(s)
            self.clock.now += s
            with open(log, "ab") as f:
                f.write(next(steps, b""))
            if len(waits) >= 3:
                stop.set()

        cap.run(stop, wait)
        # "half" has no newline: it is flushed when the run ends
        self.assertEqual(vr.load_serial(self.out), [(0.5, "boot"), (0.5, "ok"), (1.51, "half")])

    def test_a_capture_whose_runner_died_ends_and_keeps_its_frames(self):
        cap = self.capture([ppm(2, 2, 1)] * 10)
        cap.alive = iter([True, True, True, False] + [True] * 10).__next__
        stop = threading.Event()
        cap.run(stop, lambda s: setattr(self.clock, "now", self.clock.now + s))
        self.assertEqual(self.stats()["ticks"], 3)  # two ticks before the runner went, and the last screen
        self.assertEqual(vr.load_index(self.out)[0][0][1], "f000001.png")
        self.assertIsNotNone(vr.load_index(self.out)[1])

    def test_a_slow_grab_skips_ticks_and_says_so(self):
        cap = self.capture([ppm(2, 2, 1)] * 6)
        cap.sched = vr.Schedule(2)

        def slow():
            self.clock.now += 1.3
            return ppm(2, 2, 1)

        cap.grab = slow
        self.run_ticks(cap, 2)
        stats = self.stats()
        self.assertGreater(stats["skipped_ticks"], 0)


class SubtitleTest(unittest.TestCase):
    ROWS = [(1.0, "a"), (1.0, "b"), (1.5, "c"), (20.0, "d")]

    def test_lines_of_one_tick_share_a_cue(self):
        self.assertEqual(vr.group_lines(self.ROWS), [(1.0, ["a", "b"]), (1.5, ["c"]), (20.0, ["d"])])

    def test_a_cue_runs_to_the_next_line_or_the_hold_time(self):
        cues = vr.subtitle_cues(vr.group_lines(self.ROWS), 30.0)
        self.assertEqual(cues, [(1.0, 1.5, "a\nb"), (1.5, 7.5, "c"), (20.0, 26.0, "d")])

    def test_a_cue_never_outlasts_the_video(self):
        self.assertEqual(vr.subtitle_cues([(9.0, ["x"])], 10.0), [(9.0, 10.0, "x")])

    def test_srt_and_vtt_timing_forms(self):
        cues = [(61.5, 62.0, "x<y")]
        self.assertEqual(vr.srt_text(cues), "1\n00:01:01,500 --> 00:01:02,000\nx<y\n\n")
        self.assertEqual(vr.vtt_text(cues), "WEBVTT\n\n00:01:01.500 --> 00:01:02.000\nx&lt;y\n\n")

    def test_the_overlay_shows_the_last_lines_and_keeps_a_path_literal(self):
        groups = vr.group_lines([(1.0, "a"), (2.0, "scsi(0)\\os\\nt"), (3.0, "c")])
        cues = vr.window_cues(groups, 5.0, 2, 80)
        self.assertEqual([(a, b) for a, b, _ in cues], [(1.0, 2.0), (2.0, 3.0), (3.0, 5.0)])
        self.assertEqual(cues[0][2], "a")
        self.assertEqual(cues[2][2].count("\\N"), 1)  # two lines, one break
        self.assertNotIn("\\os", cues[1][2])  # no raw backslash for libass to read as an override
        self.assertIn("scsi(0)∖os∖nt", cues[1][2])

    def test_long_lines_are_cut_to_the_columns(self):
        cues = vr.window_cues([(1.0, ["x" * 100])], 2.0, 1, 40)
        self.assertEqual(len(cues[0][2]), 40)

    def test_ass_times_are_centiseconds(self):
        self.assertEqual(vr.ass_time(3725.456), "1:02:05.46")
        doc = vr.ass_document([(1.0, 2.5, "hi")], 800, 700)
        self.assertIn("PlayResX: 800\nPlayResY: 700", doc)
        self.assertIn("Dialogue: 0,0:00:01.00,0:00:02.50,Serial,,0,0,0,,hi", doc)


class EncodeTest(unittest.TestCase):
    def test_the_canvas_is_the_largest_frame_with_even_sides(self):
        self.assertEqual(vr.canvas_size([(640, 480), (801, 600), (800, 601)]), (802, 602))

    def test_the_concat_list_holds_each_frame_for_its_time_and_the_last_twice(self):
        text = vr.concat_list([(2.0, "f1.png"), (5.5, "f2.png")], 9.0, "black.png")
        self.assertEqual(text, "ffconcat version 1.0\nfile 'black.png'\nduration 2.000000\nfile 'f1.png'\nduration 3.500000\n"
                               "file 'f2.png'\nduration 3.500000\nfile 'f2.png'\n")

    def test_a_first_frame_at_zero_needs_no_black_lead(self):
        self.assertNotIn("black", vr.concat_list([(0.0, "f1.png")], 3.0, "black.png"))

    def test_h264_command_with_the_serial_strip_and_track(self):
        a, out = vr.ffmpeg_args("h264", 2, 800, 600, 150, "serial.srt", 9.5)
        self.assertEqual(out, "out.mp4")
        self.assertEqual(a[0], "ffmpeg")
        self.assertIn("-nostdin", a)
        self.assertEqual(a[a.index("-c:v") + 1], "libx264")
        self.assertEqual(a[a.index("-c:s") + 1], "mov_text")
        self.assertEqual([a[i + 1] for i, x in enumerate(a) if x == "-i"], ["/v/list.ffconcat", "/v/serial.srt"])
        vf = a[a.index("-vf") + 1]
        self.assertTrue(vf.startswith("fps=2,scale=800:600:force_original_aspect_ratio=decrease"))
        self.assertIn("pad=800:750:", vf)
        self.assertIn("%{pts\\:hms}", vf)
        self.assertIn("subtitles=/v/overlay.ass", vf)
        self.assertTrue(vf.endswith("format=yuv420p"))
        self.assertEqual(a[a.index("-t") + 1], "9.500")  # the concat demuxer repeats the last frame's time; -t cuts the run at its end
        self.assertEqual(a[-1], "/v/out.mp4")

    def test_vp9_command_without_a_console(self):
        a, out = vr.ffmpeg_args("vp9", 4, 640, 480, 0, None, 3.0)
        self.assertEqual(out, "out.webm")
        self.assertEqual(a[a.index("-c:v") + 1], "libvpx-vp9")
        self.assertNotIn("-c:s", a)
        self.assertEqual(a.count("-i"), 1)
        vf = a[a.index("-vf") + 1]
        self.assertNotIn("subtitles", vf)
        self.assertIn("pad=640:480:", vf)
        self.assertIn("boxcolor", vf)  # no strip: the clock gets a box over the screen's corner

    def test_an_unknown_codec_is_refused(self):
        with self.assertRaises(ValueError):
            vr.ffmpeg_args("av1", 2, 640, 480, 0, None, 3.0)

    def test_the_container_has_no_network_and_the_frames_at_v(self):
        argv = vr.container_argv("podman", "localhost/shoji-video", "/s/x.frames", ["ffmpeg", "-version"])
        self.assertEqual(argv[:3], ["podman", "run", "--rm"])
        self.assertIn("--network=none", argv)
        self.assertEqual(argv[argv.index("-v") + 1], "/s/x.frames:/v")
        self.assertEqual(argv[-3:], ["localhost/shoji-video", "ffmpeg", "-version"])

    def test_no_strip_without_console_lines(self):
        self.assertEqual(vr.strip_height(0), 0)
        self.assertEqual(vr.strip_height(8), 150)

    def test_dry_run_prints_the_command_and_makes_no_video(self):
        with tempfile.TemporaryDirectory() as d:
            prefix = os.path.join(d, "run")
            os.makedirs(prefix + ".frames")
            fr = pathlib.Path(prefix + ".frames")
            (fr / "f000001.png").write_bytes(vr.rgb_to_png(8, 6, bytes(8 * 6 * 3)))
            (fr / "index.tsv").write_text("0.000\tf000001.png\nend\t4.000\n")
            (fr / "serial.tsv").write_text("1.000\thello\n")
            with contextlib.redirect_stdout(io.StringIO()) as printed:
                self.assertIsNone(vr.encode(prefix, dry=True))
            self.assertIn("-v " + os.path.abspath(prefix + ".frames") + ":/v", printed.getvalue())
            self.assertTrue((fr / "list.ffconcat").read_text().startswith("ffconcat version 1.0\nfile 'f000001.png'\nduration 4.000000"))
            self.assertIn("hello", (fr / "serial.srt").read_text())
            self.assertTrue((fr / "overlay.ass").exists())

    def test_no_frames_is_an_error(self):
        with tempfile.TemporaryDirectory() as d:
            prefix = os.path.join(d, "run")
            os.makedirs(prefix + ".frames")
            pathlib.Path(prefix + ".frames", "index.tsv").write_text("end\t3.0\n")
            with self.assertRaises(SystemExit):
                vr.encode(prefix, dry=True)


class GrabberTest(unittest.TestCase):
    def serve(self, sock, handler):
        s = socket.socket(socket.AF_UNIX)
        s.bind(sock)
        s.listen(1)

        def run():
            c, _ = s.accept()
            with c:
                handler(c, c.makefile("rwb"))
            s.close()

        t = threading.Thread(target=run, daemon=True)
        t.start()
        return t

    def test_qmp_negotiates_then_dumps_a_ppm(self):
        with tempfile.TemporaryDirectory() as d:
            sock, dump = f"{d}/qmp", f"{d}/dump.ppm"
            seen = []

            def handler(c, f):
                f.write(b'{"QMP": {"version": {}}}\n')
                f.flush()
                for line in f:
                    req = json.loads(line)
                    seen.append(req)
                    if req["execute"] == "screendump":
                        with open(req["arguments"]["filename"], "wb") as out:
                            out.write(ppm(2, 2, 7))
                    f.write(b'{"event": "RESET"}\n{"return": {}}\n')
                    f.flush()
                    if req["execute"] == "screendump":
                        return

            t = self.serve(sock, handler)
            grab = vr.QmpGrabber(sock, dump)
            self.addCleanup(grab.close)
            data = grab()
            t.join(5)
            self.assertEqual(data, ppm(2, 2, 7))
            self.assertEqual([r["execute"] for r in seen], ["qmp_capabilities", "screendump"])
            self.assertEqual(seen[1]["arguments"]["format"], "ppm")

    def test_qmp_error_is_a_failed_grab(self):
        with tempfile.TemporaryDirectory() as d:
            def handler(c, f):
                f.write(b'{"QMP": {}}\n')
                f.flush()
                for line in f:
                    f.write(b'{"return": {}}\n' if b"capabilities" in line else b'{"error": {"class": "GenericError", "desc": "no console"}}\n')
                    f.flush()

            self.serve(f"{d}/qmp", handler)
            grab = vr.QmpGrabber(f"{d}/qmp", f"{d}/dump.ppm")
            self.addCleanup(grab.close)
            with self.assertRaises(vr.GrabError):
                grab()

    def test_a_missing_socket_is_a_failed_grab(self):
        with self.assertRaises(vr.GrabError):
            vr.QmpGrabber("/nonexistent/qmp", "/nonexistent/x")()
        with self.assertRaises(vr.GrabError):
            vr.CiGrabber("/nonexistent/ci", "/nonexistent/x")()

    def test_ci_asks_for_a_screenshot_and_reads_the_png(self):
        with tempfile.TemporaryDirectory() as d:
            png = vr.rgb_to_png(2, 2, bytes(12))

            def handler(c, f):
                req = json.loads(f.readline())
                with open(req["args"]["path"], "wb") as out:
                    out.write(png)
                f.write(b'{"ok": true, "data": {}}\n')
                f.flush()
                self.assertEqual(req["cmd"], "screenshot")

            self.serve(f"{d}/ci", handler)
            self.assertEqual(vr.CiGrabber(f"{d}/ci", f"{d}/shot.png")(), png)

    def test_ci_error_reply_is_a_failed_grab(self):
        with tempfile.TemporaryDirectory() as d:
            def handler(c, f):
                f.readline()
                f.write(b'{"ok": false, "error": "screenshot: the display has no video mode yet"}\n')
                f.flush()

            self.serve(f"{d}/ci", handler)
            with self.assertRaises(vr.GrabError):
                vr.CiGrabber(f"{d}/ci", f"{d}/shot.png")()


class DumpPathTest(unittest.TestCase):
    def test_the_dump_goes_to_ram_not_the_scratch_disk(self):
        with tempfile.TemporaryDirectory() as d, mock.patch.dict(os.environ, {"XDG_RUNTIME_DIR": d}):
            self.assertEqual(vr.dump_path("ppm", "/path/to/x"), os.path.join(d, f"videorec-{os.getpid()}.ppm"))

    def test_without_a_ram_directory_the_fallback_is_used(self):
        with mock.patch.dict(os.environ, {"XDG_RUNTIME_DIR": "/nonexistent"}), mock.patch("os.path.isdir", return_value=False):
            self.assertEqual(vr.dump_path("png", "/path/to/x"), "/path/to/x")


class StartTest(unittest.TestCase):
    def test_no_prefix_means_no_recording(self):
        os.environ.pop("DEVARC_VIDEO", None)
        self.assertIsNone(vr.start("qmp", "/s", "/log"))


if __name__ == "__main__":
    unittest.main()
