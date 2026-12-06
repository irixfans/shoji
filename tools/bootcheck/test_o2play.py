import os
import subprocess
import tempfile
import unittest

O2PLAY = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "o2play")


def write(path, data, mode="w"):
    with open(path, mode) as f:
        f.write(data)


class O2PlayArgsTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        d = self.tmp.name
        self.qemu = os.path.join(d, "qemu")
        write(self.qemu, "")
        os.chmod(self.qemu, 0o755)
        self.unpack = os.path.join(d, "unpack")
        os.mkdir(self.unpack)
        write(os.path.join(self.unpack, "ip32prom.image.prom.json"), "{}")
        self.setup = os.path.join(d, "setup-disks")
        for name, data in (("o2-setup-aaaa", b"old"), ("o2-setup-bbbb", b"new")):
            os.makedirs(os.path.join(self.setup, name))
            write(os.path.join(self.setup, name, "disk.raw"), data, "wb")
        # the newest kept disk is the one chosen
        os.utime(os.path.join(self.setup, "o2-setup-aaaa", "disk.raw"), (1, 1))
        self.env = dict(os.environ, QEMU_O2=self.qemu, PROM_UNPACK=self.unpack, SETUP_DISKS=self.setup,
                        O2PLAY_CACHE=os.path.join(d, "cache"))

    def tearDown(self):
        self.tmp.cleanup()

    def run_o2play(self, *args, env=None):
        return subprocess.run([O2PLAY, "--dry-run", *args], env=env or self.env, capture_output=True, text=True)

    def test_defaults_are_ship_r5000_single_and_the_newest_kept_disk(self):
        r = self.run_o2play()
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("variant=ship module=r5000 order=single", r.stdout)
        self.assertIn("disk=" + os.path.join(self.setup, "o2-setup-bbbb", "disk.raw"), r.stdout)
        self.assertIn("display=gtk", r.stdout)

    def test_options_reach_the_plan(self):
        r = self.run_o2play("--variant", "proof", "--module", "r10000", "--dual", "--no-disk", "--vnc", ":3")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("variant=proof module=r10000 order=dual", r.stdout)
        self.assertIn("disk=none", r.stdout)
        self.assertIn("display=vnc :3", r.stdout)

    def test_bad_arguments_are_refused(self):
        for args in (["--variant", "stock"], ["--module", "r4400"], ["--vnc", "5900"], ["--disk"], ["--bogus"],
                     ["--no-disk", "--disk", "x"], ["--disk", "/nonexistent/disk.raw"]):
            with self.subTest(args=args):
                r = self.run_o2play(*args)
                self.assertEqual(r.returncode, 2, r.stdout)
                self.assertIn("o2play:", r.stderr)

    def test_missing_environment_is_named(self):
        env = {k: v for k, v in self.env.items() if k != "PROM_UNPACK"}
        r = self.run_o2play(env=env)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("PROM_UNPACK", r.stderr)

    def test_no_kept_disk_is_an_error_unless_none_is_asked_for(self):
        env = dict(self.env, SETUP_DISKS=os.path.join(self.tmp.name, "empty"))
        self.assertEqual(self.run_o2play(env=env).returncode, 2)
        self.assertEqual(self.run_o2play("--no-disk", env=env).returncode, 0)


if __name__ == "__main__":
    unittest.main()


class R5000StrapNamesTest(unittest.TestCase):
    def test_launchers_use_the_experimental_strap_property_names(self):
        # QEMU renamed r5000-ec and r5000-ep to x-r5000-ec and x-r5000-ep; the old names abort the start
        here = os.path.dirname(os.path.abspath(__file__))
        for rel in ("../o2play", "../../devarc/run-qemu.py", "../../ip32/hello/run-qemu.py"):
            with open(os.path.join(here, rel)) as f:
                text = f.read()
            self.assertIn("x-r5000-ec=", text, rel)
            self.assertNotRegex(text, r"(?<!x-)r5000-e[cp]=", rel)
