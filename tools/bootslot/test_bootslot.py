import os, subprocess, tempfile, time, unittest

HERE = os.path.dirname(os.path.abspath(__file__))


class BootslotTest(unittest.TestCase):
    def test_more_commands_than_slots_wait_their_turn(self):
        with tempfile.TemporaryDirectory() as d:
            env = dict(os.environ, BOOTSLOTS="2", BOOTSLOT_DIR=d)
            start = time.monotonic()
            procs = [subprocess.Popen([os.path.join(HERE, "bootslot"), "sleep", "1"], env=env) for _ in range(3)]
            self.assertEqual([p.wait() for p in procs], [0, 0, 0])
            # Two run at once; the third waits for a slot (it polls every 5 s).
            self.assertGreaterEqual(time.monotonic() - start, 2)

    def test_exit_status_is_the_commands(self):
        with tempfile.TemporaryDirectory() as d:
            env = dict(os.environ, BOOTSLOT_DIR=d)
            self.assertEqual(subprocess.run([os.path.join(HERE, "bootslot"), "sh", "-c", "exit 7"], env=env).returncode, 7)


if __name__ == "__main__":
    unittest.main()
