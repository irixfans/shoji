"""o2dialog.py boots an O2 PROM image on the given QEMU and plays serial steps, with no Launcher involved (python3 -I ip32/prom/tools/run/test_o2dialog.py)."""
import importlib.util
import os
import pathlib
import socket
import stat
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
SCRIPT = HERE / "o2dialog.py"


def load():
    spec = importlib.util.spec_from_file_location("o2dialog", SCRIPT)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


# A QEMU that serves the first serial port on the socket its command line names and talks like the PROM menu.
FAKE_QEMU = r'''#!/usr/bin/env python3
import os, socket, sys
args = sys.argv[1:]
open(os.environ["FAKE_ARGS"], "w").write("\n".join(args) + "\n")
spec = next(a for a in args if a.startswith("socket,id=mace_a"))
kv = dict(p.split("=", 1) for p in spec.split(",")[1:] if "=" in p)
srv = socket.socket(socket.AF_UNIX)
srv.bind(kv["path"])
srv.listen(1)
log = open(kv["logfile"], "ab")
c, _ = srv.accept()
def say(b):
    log.write(b); log.flush(); c.sendall(b)
say(b"Option? ")
got = b""
while b"\r" not in got:
    d = c.recv(64)
    if not d:
        break
    got += d
say(b"5\r\n> ")
c.close()
'''


class Command(unittest.TestCase):
    def test_the_o2_gets_the_bench_launch_without_origami(self):
        mod = load()
        a = mod.parse(["--qemu", "q", "img", "out"])
        cmd = mod.command(a, "/d/flash.bin", "/d")
        self.assertEqual(cmd[0], "q")
        machine = cmd[cmd.index("-M") + 1]
        self.assertTrue(machine.startswith("o2,rom-image=/d/flash.bin,rom-size=524288,rom-offset=0,rom-pad-byte=255"))
        self.assertIn("password-clear-input=0", machine)
        self.assertEqual(cmd[cmd.index("-cpu") + 1], "R10000")
        self.assertEqual(cmd[cmd.index("-icount") + 1], "shift=3,align=off,sleep=off")
        self.assertIn("clock=vm", cmd[cmd.index("-rtc") + 1])
        self.assertFalse(any("origami" in x.lower() for x in cmd))

    def test_cpu_clear_input_and_gdb_are_options(self):
        mod = load()
        a = mod.parse(["--qemu", "q", "--cpu", "R5000", "--clear-input", "--gdb", "/d/gdb.sock", "img", "out"])
        cmd = mod.command(a, "/d/f", "/d")
        self.assertEqual(cmd[cmd.index("-cpu") + 1], "R5000")
        self.assertIn("password-clear-input=1", cmd[cmd.index("-M") + 1])
        self.assertIn("unix:/d/gdb.sock,server=on,wait=off", cmd)


class Steps(unittest.TestCase):
    def test_steps_keep_their_order_and_text(self):
        mod = load()
        self.assertEqual(mod.steps(["expect:Option? ", "sendcr:5", "send:\x1b"]),
                         [("expect", b"Option? "), ("send", b"5\r"), ("send", b"\x1b")])
        with self.assertRaises(SystemExit):
            mod.steps(["wait:x"])

    def test_a_step_that_never_comes_times_out(self):
        mod = load()
        a, b = socket.socketpair()
        self.addCleanup(a.close)
        self.addCleanup(b.close)
        b.sendall(b"hello")
        self.assertEqual(mod.play(a, [("expect", b"hello")], 5), 0)
        self.assertEqual(mod.play(a, [("expect", b"never")], 0.3), 1)


class Run(unittest.TestCase):
    def test_a_whole_dialogue_against_a_fake_qemu(self):
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            fake = d / "qemu"
            fake.write_text(FAKE_QEMU)
            fake.chmod(fake.stat().st_mode | stat.S_IXUSR)
            img = d / "img.bin"
            img.write_bytes(b"\x01" * 1024)
            out = d / "out"
            env = {**os.environ, "FAKE_ARGS": str(d / "args"), "XDG_RUNTIME_DIR": str(d)}
            env.pop("SHOJI_RUN_TOOL", None)
            r = subprocess.run([sys.executable, "-I", str(SCRIPT), "--qemu", str(fake), "--settle", "0", str(img), str(out), "--",
                                "expect:Option? ", "sendcr:5", "expect:> "], env=env, capture_output=True, text=True, timeout=60)
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
            self.assertEqual((out / "mace-a.log").read_bytes(), b"Option? 5\r\n> ")
            flash = [a for a in (d / "args").read_text().split() if a.startswith("o2,rom-image=")][0]
            self.assertIn("rom-image=", flash)


if __name__ == "__main__":
    unittest.main()
