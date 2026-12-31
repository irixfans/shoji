import importlib.util
import pathlib
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("run_qemu", HERE / "run-qemu.py")
run_qemu = importlib.util.module_from_spec(spec)
spec.loader.exec_module(run_qemu)


class StopDump(unittest.TestCase):
    def setUp(self):
        self.sent = []
        run_qemu.monitor = lambda mon, cmd: self.sent.append(cmd) or ""
        self.log = tempfile.NamedTemporaryFile()
        self.addCleanup(self.log.close)
        self.addCleanup(run_qemu.STOP_WATCH.clear)

    def watch(self, size=1 << 27):
        run_qemu.STOP_WATCH.update(log=self.log.name, pos=0, dump="/o/stop-ram.raw", size=size)

    def write(self, data):
        self.log.write(data)
        self.log.flush()

    def test_a_run_without_the_variable_never_looks_at_the_console(self):
        self.write(b"*** STOP: 0x0000000A (0x0,0x2,0x0,0x804F96CC)\n")
        run_qemu.check_stop("mon")
        self.assertEqual(self.sent, [])

    def test_a_bug_check_saves_the_ram_and_ends_the_run(self):
        self.watch()
        self.write(b"CHKDSK is verifying files\n")
        run_qemu.check_stop("mon")
        self.assertEqual(self.sent, [])
        self.write(b"*** STOP: 0x0000000A (0x00000000,0x00000002,0x00000000,0x804F96CC)\n")
        with self.assertRaises(run_qemu.GuestStopped):
            run_qemu.check_stop("mon")
        self.assertEqual(self.sent, ['pmemsave 0 134217728 "/o/stop-ram.raw"'])

    def test_a_two_node_machine_saves_the_second_nodes_ram_too(self):
        self.watch(size=1 << 28)
        run_qemu.STOP_WATCH["machine"] = "origin2000-deskside,nodes=2"
        self.write(b"*** STOP: 0x0000001E\n")
        with self.assertRaises(run_qemu.GuestStopped):
            run_qemu.check_stop("mon")
        self.assertEqual(self.sent, ['pmemsave 0 268435456 "/o/stop-ram.raw"',
                                     'pmemsave 4294967296 134217728 "/o/stop-ram.raw.node1"'])

    def test_a_screen_that_never_shows_saves_both_nodes_ram_once(self):
        self.watch(size=1 << 28)
        run_qemu.STOP_WATCH["machine"] = "origin2000-deskside,nodes=2"
        self.addCleanup(setattr, run_qemu, "wait_screen", run_qemu.wait_screen)
        run_qemu.wait_screen = lambda *a: False
        run_qemu.wait_gate("mon", "ip27", "0+0+1+1+x", 0, "/o/gate.ppm")
        run_qemu.wait_gate("mon", "ip27", "0+0+1+1+x", 0, "/o/gate.ppm")
        self.assertEqual(self.sent, ['pmemsave 0 268435456 "/o/stop-ram.raw"',
                                     'pmemsave 4294967296 134217728 "/o/stop-ram.raw.node1"'])

    def test_a_stop_line_split_across_two_reads_is_still_seen(self):
        self.watch()
        self.write(b"..*** ST")
        run_qemu.check_stop("mon")
        self.write(b"OP: 0x0000003B\n")
        with self.assertRaises(run_qemu.GuestStopped):
            run_qemu.check_stop("mon")

    def test_idle_checks_the_console_every_poll(self):
        self.watch()
        self.write(b"*** STOP: 0x0000000A\n")
        with self.assertRaises(run_qemu.GuestStopped):
            run_qemu.idle("mon", "o2", 5)

    def test_the_ram_size_is_the_machines_up_to_the_cap(self):
        self.assertEqual(run_qemu.ram_bytes("128M"), 128 << 20)
        self.assertEqual(run_qemu.ram_bytes("1G"), 512 << 20)
        self.assertEqual(run_qemu.ram_bytes("2G"), 512 << 20)
        with self.assertRaises(SystemExit):
            run_qemu.ram_bytes("lots")


if __name__ == "__main__":
    unittest.main()
