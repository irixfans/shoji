import importlib.util
import os
import pathlib
import re
import socket
import subprocess
import tempfile
import time
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("run_qemu", HERE / "run-qemu.py")
run_qemu = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run_qemu)


class ConsoleArgsTests(unittest.TestCase):
    def test_the_prom_boards_log_the_ioc3s_transmit_record_not_a_socket_logfile(self):
        args = run_qemu.console_args("ip27prom", "/d", "/l/serial.log")
        self.assertNotIn("logfile=", " ".join(args))
        self.assertIn("file,id=rec,path=/l/serial.log", args)
        # the machine's -serial lines: port A, port B, the L1, the junk UART, then port A's record
        serials = [args[i + 1] for i, a in enumerate(args) if a == "-serial"]
        self.assertEqual(serials, ["chardev:u", "null", "null", "null", "chardev:rec"])

    def test_the_other_boards_keep_their_console_options(self):
        self.assertEqual(run_qemu.console_args("ip27", "/d", "/l"), ["-chardev", "file,id=u,path=/l", "-serial", "chardev:u"])
        self.assertEqual(run_qemu.console_args("ip35", "/d", "/l"), ["-chardev", "file,id=u,path=/l", "-serial", "null", "-serial", "chardev:u"])


def thr_bytes(trace, port="A"):
    """What the guest stored in a port's transmit register, from QEMU's trace."""
    lines = open(trace).read().splitlines()
    out = bytearray()
    for i, line in enumerate(lines):
        if re.search(rf"sgi_ioc3_serial_data_write .* serial {port} reg 0", line):
            out.append(int(re.search(r"<- 0x([0-9a-f]+)", lines[i + 1]).group(1), 16))
    return bytes(out)


@unittest.skipUnless(os.environ.get("QEMU") and os.environ.get("IP27PROM_PAYLOAD"), "needs QEMU and IP27PROM_PAYLOAD")
class StalledPeerTests(unittest.TestCase):
    def test_a_peer_that_stops_reading_leaves_each_byte_the_guest_wrote_in_the_log_once(self):
        with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR")) as d:
            log, trace = f"{d}/serial.log", f"{d}/trace.txt"
            cmd = [os.environ["QEMU"], "-M", "origin200", "-m", "128M", "-smp", "1", "-bios", os.environ["IP27PROM_PAYLOAD"],
                   "-nodefaults", "-display", "none", "-monitor", "none", *run_qemu.console_args("ip27prom", d, log),
                   "-D", trace, "-trace", "enable=serial_write", "-trace", "enable=sgi_ioc3_serial_data_write"]
            p = subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            try:
                for _ in range(100):
                    if os.path.exists(f"{d}/ser"):
                        break
                    time.sleep(0.1)
                peer = socket.socket(socket.AF_UNIX)
                peer.connect(f"{d}/ser")
                time.sleep(12)  # connected and not reading: the PROM's banner is more than the 300 or so bytes the socket takes
            finally:
                p.terminate()
                p.wait()
            peer.close()
            got = open(log, "rb").read()
            wrote = thr_bytes(trace)
            self.assertGreater(len(got), 400)
            # the loopback self-test's bytes come first in the trace and never reach a wire
            wrote = wrote[wrote.find(got[:16]):]
            at = next((i for i, (a, b) in enumerate(zip(got, wrote)) if a != b), None)
            self.assertIsNone(at, f"the log differs from the guest's writes at byte {at}")
            self.assertLessEqual(len(wrote) - len(got), 2, "the log stops short of what the guest wrote")


if __name__ == "__main__":
    unittest.main()
