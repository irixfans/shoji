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

HERE = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("run_iris", str(HERE / "run-iris.py"))
run_iris = importlib.util.module_from_spec(importlib.util.spec_from_loader("run_iris", loader))
loader.exec_module(run_iris)


def config_text(env):
    return run_iris.config_text(env, "/o", "/w/vh.img", "/w/serial.log", "/w/ser", "/w/ci")


def config(**env):
    env.setdefault("DEVARC_LE_FLASH", "/f/flash.bin")
    return tomllib.loads(config_text(env))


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
