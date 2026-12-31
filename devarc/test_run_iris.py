import contextlib
import importlib.machinery
import importlib.util
import io
import os
import pathlib
import socket
import subprocess
import sys
import tempfile
import threading
import time
import tomllib
import unittest
import unittest.mock

HERE = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("run_iris", str(HERE / "run-iris.py"))
run_iris = importlib.util.module_from_spec(importlib.util.spec_from_loader("run_iris", loader))
loader.exec_module(run_iris)


def config_text(env):
    return run_iris.config_text(env, "/o", "/w/vh.img", "/w/serial.log", "/w/ser", "/w/ci")


def config(**env):
    env.setdefault("DEVARC_LE_FLASH", "/f/flash.bin")
    return tomllib.loads(config_text(env))


# Binds the sockets the configuration names, as iris does, and answers the CI requests.
FAKE_IRIS = f"""#!{sys.executable}
import json, pathlib, socket, sys, threading, time, tomllib
cfg = tomllib.load(open(sys.argv[sys.argv.index("--config") + 1], "rb"))
def serve(path, reply):
    s = socket.socket(socket.AF_UNIX)
    s.bind(path)
    s.listen()
    def run():
        held = []
        while True:
            c = s.accept()[0]
            held.append(c)
            if reply:
                path = json.loads(c.recv(4096)).get("args", {{}}).get("path")
                if path:
                    pathlib.Path(path).write_bytes(b"P6 1 1 255 rgb")
                c.sendall(reply)
    threading.Thread(target=run, daemon=True).start()
serve(cfg["serial_socket_a"], b"")
serve(cfg["serial_socket_b"], b"")
serve(cfg["ci_socket"], b"ok\\n")
monitor = socket.create_server(("127.0.0.1", int(sys.argv[sys.argv.index("--monitor-port") + 1])))
time.sleep(60)
"""


class LongWorkPath(unittest.TestCase):
    def test_a_work_directory_past_the_socket_path_limit_still_runs(self):
        with tempfile.TemporaryDirectory() as base:
            work = pathlib.Path(base) / ("w" * 120)
            work.mkdir()
            fake = work / "iris"
            fake.write_text(FAKE_IRIS)
            fake.chmod(0o755)
            env = {"PATH": os.environ["PATH"], "TMPDIR": str(work), "DEVARC_LE_FLASH": "/f/flash.bin",
                   "DEVARC_SHOT": str(work / "s.png"), "DEVARC_SERIAL_A": str(work / "a.sock"),
                   "DEVARC_MON": "wait 0", "DEVARC_SCRIPT": f"shot {work}/t.png"}
            run = subprocess.run([sys.executable, str(HERE / "run-iris.py"), str(fake), "o", "vh", str(work / "serial.log"), "1"],
                                 env=env, capture_output=True, text=True, timeout=50)
        self.assertEqual((run.returncode, run.stdout.split()), (0, ["ok"]), run.stderr)


class MonitorPort(unittest.TestCase):
    def test_a_port_someone_else_listens_on_is_never_chosen(self):
        # iris runs on with no monitor when the port is taken, and the keys then go to the other listener
        with socket.socket() as s:
            try:
                s.bind(("127.0.0.1", 18000 + os.getpid() % 1000))
                s.listen()
            except OSError:
                pass  # already held, which serves as well
            port = run_iris.monitor_port()
        self.assertNotEqual(port, 18000 + os.getpid() % 1000)
        with socket.socket() as free:
            free.bind(("127.0.0.1", port))


class IrixDisk(unittest.TestCase):
    def test_each_run_gives_iris_its_own_path_to_the_irix_image_so_no_run_sees_anothers_writes(self):
        # iris keeps a CHD's writes in <path>.diff.chd and reuses it, so the path must not outlive the run
        with tempfile.TemporaryDirectory() as d:
            env = run_iris.own_irix_disk({"DEVARC_IRIX_DISK": "/disks/uber.chd"}, d)
            link = pathlib.Path(env["DEVARC_IRIX_DISK"])
            self.assertEqual((link.parent, link.suffix, os.readlink(link)), (pathlib.Path(d), ".chd", "/disks/uber.chd"))
        self.assertEqual(run_iris.own_irix_disk({}, "/unused"), {})

    def test_the_link_keeps_the_disks_suffix_so_a_raw_image_is_not_read_as_a_chd(self):
        # the os_type checks boot the raw volume-header disk they built from this slot
        with tempfile.TemporaryDirectory() as d:
            env = run_iris.own_irix_disk({"DEVARC_IRIX_DISK": "/w/nt.img"}, d)
            self.assertEqual(pathlib.Path(env["DEVARC_IRIX_DISK"]).suffix, ".img")


class Config(unittest.TestCase):
    def test_the_default_run_has_the_console_socket_and_no_other_board_or_channel(self):
        c = config()
        self.assertEqual(c["serial_socket_b"], "/w/ser")
        self.assertNotIn("serial_socket_a", c)
        self.assertNotIn("graphics", c)
        self.assertTrue(c["headless"])

    def test_the_ram_is_two_128_mib_banks_unless_asked_for_more(self):
        self.assertEqual(config()["banks"], [128, 128])
        self.assertEqual(config(DEVARC_BANKS="128,128,128,64")["banks"], [128, 128, 128, 64])

    def test_an_express_board_is_the_graphics_table_and_a_screen_turns_headless_off(self):
        c = config(DEVARC_GRAPHICS="xz", DEVARC_SHOT="/w/s.png", DEVARC_DISK="/d/big.img")
        self.assertEqual(c["graphics"], {"board": "xz"})
        self.assertFalse(c["headless"])
        self.assertEqual(c["scsi"]["2"]["path"], "/d/big.img")

    def test_an_impact_board_is_the_graphics_table_with_the_resolution_left_to_the_guest(self):
        for board in ("solidimpact", "highimpact", "maximpact"):
            c = config(DEVARC_GRAPHICS=board)
            self.assertEqual(c["graphics"], {"board": board})
            # iris refuses a resolution preset on any board but Newport
            self.assertNotIn("resolution", c["graphics"])

    def test_a_disk_on_the_second_scsi_port_is_controller_1_id_2_and_copy_on_write(self):
        c = config(DEVARC_DISK="/d/big.img", DEVARC_DISK_PORT1="/d/port1.raw")
        self.assertEqual(c["scsi"]["18"], {"path": "/d/port1.raw", "overlay": True})
        self.assertEqual(c["scsi"]["2"]["path"], "/d/big.img")

    def test_no_second_port_disk_means_no_second_port_table(self):
        self.assertNotIn("18", config(DEVARC_DISK="/d/big.img")["scsi"])

    def test_channel_a_is_served_on_its_own_socket_beside_the_console(self):
        c = config(DEVARC_SERIAL_A="/w/a.sock")
        self.assertEqual((c["serial_socket_a"], c["serial_socket_b"]), ("/w/a.sock", "/w/ser"))

    def test_the_little_endian_prom_is_the_chip_image_with_no_patch_or_volume_header(self):
        c = config(DEVARC_LE_FLASH="/f/flash.bin", DEVARC_DISK="/d/big.img")
        self.assertEqual((c["prom"], c["nvram"]), ("/f/flash.bin", "/w/nvram.bin"))
        self.assertNotIn("prom_patch", c)
        self.assertEqual(list(c["scsi"]), ["2"])

    def test_a_run_without_the_little_endian_flash_is_refused_not_given_a_patched_prom(self):
        with self.assertRaises(SystemExit) as e:
            config_text({})
        self.assertIn("one-image flash", str(e.exception))
        self.assertFalse(hasattr(run_iris, "stock_chip"))

    def test_the_cpu_config_eerom_file_starts_little_endian_and_is_256_bytes(self):
        import tempfile
        with tempfile.TemporaryDirectory() as d:
            run_iris.write_le_eerom(f"{d}/e")
            b = pathlib.Path(d, "e").read_bytes()
        self.assertEqual((len(b), b[:2], set(b[2:])), (256, b"\xfb\xff", {0xFF}))


    def test_the_eerom_word_and_the_battery_ram_file_are_the_runs_to_choose(self):
        import tempfile
        with tempfile.TemporaryDirectory() as d:
            run_iris.write_le_eerom(f"{d}/e", 0x7FFF)
            self.assertEqual(pathlib.Path(d, "e").read_bytes()[:4], b"\x7f\xff\xff\xff")

    def test_an_irix_disk_is_the_copy_on_write_disk_at_scsi_id_1_beside_the_nt_disk_at_2(self):
        c = config(DEVARC_LE_FLASH="/f/flash.bin", DEVARC_DISK="/d/big.img", DEVARC_IRIX_DISK="/i/indy.chd")
        self.assertEqual(c["scsi"]["1"], {"path": "/i/indy.chd", "overlay": True})
        self.assertEqual(c["scsi"]["2"]["path"], "/d/big.img")


class Argv(unittest.TestCase):
    def test_the_machines_settings_files_are_kept_for_the_next_run_to_start_from(self):
        import tempfile
        with tempfile.TemporaryDirectory() as d:
            run, out = pathlib.Path(d, "run"), pathlib.Path(d, "out")
            run.mkdir()
            (run / "nvram.bin").write_bytes(b"ram")
            run_iris.keep_state(str(run), str(out))
            self.assertEqual(sorted(p.name for p in out.iterdir()), ["nvram.bin"])
            (run / "nveeprom.bin").write_bytes(b"eep")
            run_iris.keep_state(str(run), str(out))
            self.assertEqual((out / "nveeprom.bin").read_bytes(), b"eep")

    def test_the_default_run_names_no_processor_and_pins_no_clock(self):
        a = run_iris.iris_argv("/i/iris", "/w/c.toml", {}, 18001)
        self.assertEqual(a, ["/i/iris", "--config", "/w/c.toml", "--machine", "indy_ip24", "--monitor-port", "18001"])

    def test_a_named_processor_is_iris_cpu_option_and_keeps_its_own_clock(self):
        a = run_iris.iris_argv("/i/iris", "/w/c.toml", {"DEVARC_CPU": "r5000", "DEVARC_IRIS_MACHINE": "indigo2_ip22"}, 18001)
        self.assertEqual(a[a.index("--cpu") : a.index("--cpu") + 2], ["--cpu", "r5000"])
        self.assertEqual(a[a.index("--machine") + 1], "indigo2_ip22")
        self.assertNotIn("--clock-fixed-mhz", a)


class PowerOff(unittest.TestCase):
    def watch(self, code, secs=5):
        p = subprocess.Popen([sys.executable, "-c", code], stdout=subprocess.PIPE, text=True)
        seen = threading.Event()
        t = threading.Thread(target=run_iris.watch_power_off, args=(p, seen, "/dev/null"), daemon=True)
        t.start()
        try:
            return run_iris.wait_power_off(p, seen, t, time.time() + secs)
        finally:
            p.kill()
            p.wait()

    def test_iris_noting_the_guests_power_off_is_what_the_run_waits_for(self):
        self.assertTrue(self.watch("print('Machine: soft power-off', flush=True)"))
        self.assertTrue(self.watch("print('Machine: soft power-off', flush=True); import time; time.sleep(30)"))

    def test_an_iris_that_ends_or_runs_on_without_the_note_fails(self):
        self.assertFalse(self.watch("print('iris: something else')"))
        self.assertFalse(self.watch("import time; time.sleep(30)", secs=1))


class MonitorConnect(unittest.TestCase):
    def closed_port(self):
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            return s.getsockname()[1]

    def test_an_iris_that_already_exited_is_reported_not_a_refused_connection(self):
        p = subprocess.Popen([sys.executable, "-c", "print('Machine: soft power-off')"], stdout=subprocess.DEVNULL)
        with self.assertRaises(SystemExit) as e:
            run_iris.connect_monitor(p, self.closed_port(), wait=10)
        self.assertIn("already exited", str(e.exception))
        self.assertIn("status 0", str(e.exception))

    def test_a_refusal_from_an_iris_still_running_stays_an_error(self):
        p = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(30)"])
        try:
            with self.assertRaises(ConnectionRefusedError):
                run_iris.connect_monitor(p, self.closed_port(), wait=0.5)
        finally:
            p.kill()
            p.wait()

    def test_a_listening_monitor_is_connected(self):
        with socket.socket() as srv:
            srv.bind(("127.0.0.1", 0))
            srv.listen(1)
            p = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(30)"])
            try:
                run_iris.connect_monitor(p, srv.getsockname()[1]).close()
            finally:
                p.kill()
                p.wait()


class Prelude(unittest.TestCase):
    """The menu keys a blank-disk run types at the console, each after the text that asks for them."""

    class Conn:
        def __init__(self):
            self.sent = b""

        def sendall(self, b):
            self.sent += b

    def run_steps(self, steps, shown=b"Configure Partitions\n", wait=600):
        conn = self.Conn()
        with tempfile.NamedTemporaryFile() as log:
            log.write(shown)
            log.flush()
            run_iris.prelude(conn, log.name, steps, lambda: time.sleep(0.01), wait)
        return conn.sent

    def test_raw_steps_send_their_escapes_as_bytes_and_add_no_enter(self):
        self.assertEqual(self.run_steps("expect:Configure Partitions;raw:\\r;raw:6\\r;sleep:0.05;raw:\\x1b"), b"\r6\r\x1b")

    def test_a_send_step_types_its_text_and_enter(self):
        self.assertEqual(self.run_steps("send:5"), b"5\r")

    def test_the_second_occurrence_of_the_text_is_waited_for_with_a_count(self):
        with self.assertRaises(SystemExit):
            self.run_steps("expect:Configure Partitions#2;raw:x", wait=0.2)
        self.assertEqual(self.run_steps("expect:Configure Partitions#2;raw:x", shown=b"Configure Partitions Configure Partitions"), b"x")

    def test_text_that_never_shows_stops_the_run_before_any_later_key_is_typed(self):
        conn = self.Conn()
        with tempfile.NamedTemporaryFile() as log, self.assertRaises(SystemExit) as e:
            run_iris.prelude(conn, log.name, "expect:Create System Partition;raw:\\r", lambda: time.sleep(0.01), 0.2)
        self.assertIn("Create System Partition", str(e.exception))
        self.assertEqual(conn.sent, b"")

    def test_an_unknown_step_is_refused(self):
        with self.assertRaises(SystemExit):
            self.run_steps("gate:1+2+3+4+ab")


class ConsoleKeys(unittest.TestCase):
    """The script runner's key names, as monitor commands: the Setup screens need Page Down, F8, the arrows, Tab and capitals."""

    class Monitor:
        def __init__(self):
            self.sent = []

        def sendall(self, b):
            self.sent.append(b.decode().strip())

        def recv(self, n):
            return b""

    def keys(self, *names):
        m = self.Monitor()
        console = run_iris.Console(m, "/d")
        with unittest.mock.patch.object(run_iris.time, "sleep"):
            for n in names:
                console.key(n)
        return m.sent

    def test_the_names_setup_needs_are_chords_of_the_monitors_key_command(self):
        self.assertEqual(self.keys("pgdn", "f8", "down", "up", "tab", "shift-p"), ["key pgdn", "key f8", "key down", "key up", "key tab", "key shift+p"])

    def test_the_keys_it_always_sent_are_unchanged(self):
        self.assertEqual(self.keys("ret", "esc", "r", "1"), ["ps2 enter", "ps2 esc", "ps2 type r", "ps2 type 1"])
        self.assertEqual(self.keys("ctrl-alt-delete")[0], "ps2 key ctrl down")

    def test_a_click_moves_and_presses_the_monitors_ps2_mouse(self):
        m = self.Monitor()
        console = run_iris.Console(m, "/d")
        with unittest.mock.patch.object(run_iris.time, "sleep"):
            console.mouse(-5, 2)
            console.button(1)
            console.button(0)
        self.assertEqual(m.sent, ["ps2 mouse -5 2", "ps2 mouse 0 0 1", "ps2 mouse 0 0 0"])


class CiCall(unittest.TestCase):
    def test_an_iris_that_takes_the_request_and_never_answers_is_reported_with_what_its_threads_wait_in(self):
        with tempfile.TemporaryDirectory() as d, socket.socket(socket.AF_UNIX) as srv:
            path = f"{d}/ci"
            srv.bind(path)
            srv.listen(1)
            run_iris.CI_TIMEOUT, run_iris.iris_pid = 0.3, os.getpid()
            try:
                with contextlib.redirect_stderr(io.StringIO()) as err, self.assertRaises(TimeoutError):
                    run_iris.ci_call(path, {"cmd": "screenshot"})
            finally:
                run_iris.CI_TIMEOUT, run_iris.iris_pid = 30, None
        self.assertIn("no answer to screenshot", err.getvalue())
        self.assertRegex(err.getvalue(), r"(?m)^  \S+ [RSDZT] ")
        self.assertIn("  load ", err.getvalue())


if __name__ == "__main__":
    unittest.main()
