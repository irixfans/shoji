import os, subprocess, tempfile, time, unittest

HERE = os.path.dirname(os.path.abspath(__file__))


class BootslotTest(unittest.TestCase):
    def test_more_commands_than_slots_wait_their_turn(self):
        with tempfile.TemporaryDirectory() as d:
            env = dict(os.environ, BOOTSLOTS="2", BOOTSLOT_DIR=d)
            start = time.monotonic()
            procs = [subprocess.Popen([os.path.join(HERE, "bootslot"), "sleep", "1"], env=env) for _ in range(3)]
            self.assertEqual([p.wait() for p in procs], [0, 0, 0])
            # Two run at once; the third waits for a slot (it polls every few seconds).
            self.assertGreaterEqual(time.monotonic() - start, 2)

    def test_exit_status_is_the_commands(self):
        with tempfile.TemporaryDirectory() as d:
            env = dict(os.environ, BOOTSLOT_DIR=d)
            self.assertEqual(subprocess.run([os.path.join(HERE, "bootslot"), "sh", "-c", "exit 7"], env=env).returncode, 7)

    def test_slots_go_in_arrival_order(self):
        with tempfile.TemporaryDirectory() as d:
            env = dict(os.environ, BOOTSLOTS="1", BOOTSLOT_DIR=d)
            log = os.path.join(d, "order")
            procs = []
            for i in range(5):
                cmd = ["sh", "-c", 'echo "$0" >> "$1"; sleep 0.5', str(i), log]
                procs.append(subprocess.Popen([os.path.join(HERE, "bootslot")] + cmd, env=env))
                time.sleep(0.3)
            self.assertEqual([p.wait() for p in procs], [0] * 5)
            with open(log) as f:
                self.assertEqual(f.read().split(), ["0", "1", "2", "3", "4"])

    def test_killed_waiter_does_not_stall_those_behind(self):
        with tempfile.TemporaryDirectory() as d:
            env = dict(os.environ, BOOTSLOTS="1", BOOTSLOT_DIR=d)
            bs = os.path.join(HERE, "bootslot")
            holder = subprocess.Popen([bs, "sleep", "3"], env=env)
            time.sleep(0.5)
            doomed = subprocess.Popen([bs, "true"], env=env)
            time.sleep(0.5)
            behind = subprocess.Popen([bs, "true"], env=env)
            time.sleep(0.5)
            doomed.kill()
            doomed.wait()
            self.assertEqual(holder.wait(), 0)
            self.assertEqual(behind.wait(timeout=15), 0)


if __name__ == "__main__":
    unittest.main()
