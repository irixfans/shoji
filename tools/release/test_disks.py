"""Host tests for `release disk` and `release check-disk`: python3 -m unittest test_disks."""
import contextlib
import io
import pathlib
import re
import os
import shlex
import socket
import tempfile
import unittest

from test_release import REPO, release

disks = release.disks


def flat(text):
    """A shell command as one line: continuations joined, runs of blanks collapsed."""
    return " ".join(text.replace("\\\n", " ").split())


class IrisPort(unittest.TestCase):
    def test_a_port_someone_else_listens_on_is_never_chosen(self):
        # iris only warns when it cannot bind, and check-disk would then type into the other listener
        with socket.socket() as s:
            try:
                s.bind(("127.0.0.1", 18000 + os.getpid() % 1000))
                s.listen()
            except OSError:
                pass  # already held, which serves as well
            port = disks.iris_port()
        self.assertNotEqual(port, 18000 + os.getpid() % 1000)
        with socket.socket() as free:
            free.bind(("127.0.0.1", port))


class Names(unittest.TestCase):
    def test_every_machine_the_guides_offer_has_one_disk_name(self):
        cfg = release.load_config()
        guide = (REPO / "docs/release/install.md").read_text()
        offered = set(re.findall(r"shoji-VERSION-nt4-([a-z0-9]+)\.chd", guide)) | set(re.findall(r"`-([a-z0-9]+)\.chd`", guide))
        self.assertEqual(offered, {d["id"] for d in cfg["disk"]})

    def test_name(self):
        self.assertEqual(disks.disk_name("1.0", "onyx350"), "shoji-1.0-nt4-onyx350.chd")

    def test_setup_check_and_boot_check_exist_for_each_machine(self):
        for d in release.load_config()["disk"]:
            with self.subTest(d["id"]):
                self.assertTrue((REPO / f"tools/bootcheck/checks/{d.get('setup', d['id'])}-iso-setup.toml").is_file(), d["id"])
                self.assertTrue((REPO / f"tools/release/checks/{d['id']}-chd.toml").is_file(), d["id"])


class Guides(unittest.TestCase):
    """The boot check types what the guide prints, so the two cannot differ."""

    def guide(self, d):
        return (REPO / "docs/release/install.md").read_text()

    def disk(self, id):
        return next(d for d in release.load_config()["disk"] if d["id"] == id)

    def test_the_commands_the_guides_print_in_full(self):
        for id in ("indy", "o2", "origin200", "origin300"):
            d = self.disk(id)
            with self.subTest(id):
                guide = flat(self.guide(d))
                self.assertIn(flat(d["command"].format(chd=disks.disk_name("VERSION", id))), guide)
                for line in [*d.get("prep", []), *d.get("monitor", [])]:
                    self.assertIn(flat(line), guide)

    def test_origin2000_is_the_origin200_command_with_the_guides_changes(self):
        d, guide = self.disk("origin2000"), self.guide(self.disk("origin2000"))
        for word in ("flash-origin2000.bin", "origin2000-deskside,nodes=1,baseio-preset=io6g"):
            self.assertIn(word, d["command"])
            self.assertIn(word, guide)

    def test_the_other_ip35_machines_follow_the_guides_table(self):
        guide = self.guide(self.disk("fuel"))
        for id, title in (("fuel", "Fuel"), ("origin350", "Origin 350"), ("tezro", "Tezro"), ("onyx350", "Onyx 350")):
            with self.subTest(id):
                row = next(l for l in guide.splitlines() if l.startswith(f"| {title} | `"))
                _, machine, cpus, memory, firmware, display = [c.strip().strip("`") for c in row.strip("|").split("|")]
                command = self.disk(id)["command"]
                argv = shlex.split(command.format(chd="x.chd"))
                self.assertEqual(argv[argv.index("-M") + 1].split(",nvram0=")[0], machine)
                for word in ("-cpu " + argv[argv.index("-cpu") + 1], "-smp " + argv[argv.index("-smp") + 1]):
                    self.assertIn(word, cpus)
                self.assertIn(f",size={memory} ", command)
                self.assertIn(f"-bios firmware/devarc/{firmware}", command)
                self.assertIn(display, command)


class GuestMemory(unittest.TestCase):
    """QEMU asks for huge pages on the memory `-m` gives it, and NT on two processors then stops more often; a memfd takes none."""

    def test_every_qemu_command_takes_guest_memory_from_a_memfd(self):
        cfg = release.load_config()
        commands = [d["command"] for d in cfg["disk"]]
        for name in release.user_pages(cfg):
            commands += re.findall(r"```(?:sh)?\n(.*?)```", (REPO / "docs/release" / name).read_text(), re.S)
        commands = [c for c in commands if "qemu-system-mips64" in c]
        self.assertGreater(len(commands), 8)
        for command in commands:
            with self.subTest(command=command):
                self.assertNotIn(" -m ", flat(command))
                self.assertRegex(flat(command), r"-object memory-backend-memfd,id=ram,size=\d+[MG] -machine memory-backend=ram ")


class Arguments(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self.tmp.name)
        (self.root / "nt.iso").write_bytes(b"x")

    def tearDown(self):
        self.tmp.cleanup()

    def fails(self, *argv):
        err = io.StringIO()
        with contextlib.redirect_stderr(err), self.assertRaises(SystemExit) as e:
            release.main(["release", *argv])
        self.assertNotEqual(e.exception.code, 0)
        return str(e.exception.code) + err.getvalue()

    def argv(self, **kw):
        a = {"--version": "1.0", "--nt-cd": self.root / "nt.iso", "--out": self.root / "out", "--work": self.root / "work", **kw}
        return [str(x) for kv in a.items() for x in kv]

    def test_an_unknown_machine_is_refused(self):
        self.assertIn("octane", self.fails("disk", "octane", *self.argv()))

    def test_a_missing_cd_is_refused_before_anything_runs(self):
        self.assertIn("nope.iso", self.fails("disk", "indy", *self.argv(**{"--nt-cd": self.root / "nope.iso"})))
        self.assertFalse((self.root / "work").exists())

    def test_output_inside_the_repository_is_refused(self):
        self.assertIn("repository", self.fails("disk", "indy", *self.argv(**{"--out": REPO / "x"})))

    def test_the_setup_run_is_told_where_the_cd_is_and_to_leave_the_bench_out(self):
        env = disks.setup_env({"id": "o2", "build_env": {"BOOT_QEMU_EXTRA": "-icount shift=4,sleep=on"}}, pathlib.Path("/w"), pathlib.Path("/cd.iso"), pathlib.Path("/b"), {"PATH": "p"})
        self.assertEqual((env["WORK"], env["BUILD"], env["NT_CD_ISO"], env["RELEASE_DISK"], env["SETUP_DISKS"]), ("/w", "/b", "/cd.iso", "1", "/w/setup-disks"))
        self.assertEqual(env["BOOT_QEMU_EXTRA"], "-icount shift=4,sleep=on")


if __name__ == "__main__":
    unittest.main()
