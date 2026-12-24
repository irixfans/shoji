#!/usr/bin/env python3
"""A Wine command that follows another must not meet its server still shutting down (tools/toolchain/wine-session.sh)."""
import fcntl
import os
import pathlib
import shutil
import signal
import subprocess
import tempfile
import time
import unittest

SESSION = pathlib.Path(__file__).resolve().parent / "wine-session.sh"


def until(condition):
    end = time.monotonic() + 120
    while not condition():
        if time.monotonic() > end:
            raise TimeoutError
        time.sleep(0.05)


def servers(prefix):
    """(pid, command line, wait channel) of the wineservers on this prefix; each works in its server directory, or in the
    prefix itself while it saves the registry."""
    name = f"server-{prefix.stat().st_dev:x}-{prefix.stat().st_ino:x}"
    for proc in pathlib.Path("/proc").glob("[0-9]*"):
        try:
            args = (proc / "cmdline").read_bytes().split(b"\0")
            if b"wineserver" in args[0] and os.readlink(proc / "cwd").endswith((name, str(prefix))):
                yield proc.name, args, (proc / "wchan").read_text()
        except OSError:
            continue


# build-all.sh starts its session at once; ctr's command starts it with its first Wine command
SESSIONS = {"build-all": ("bash", '. "$0"; wine_session'), "ctr": ("sh", '. "$0"; wine_session_lazy "${0%/*}/shim-wine"')}


@unittest.skipUnless(shutil.which("wine") and shutil.which("wineserver"), "no wine")
class WineSession(unittest.TestCase):
    def test_a_command_without_wine_starts_no_server(self):
        with tempfile.TemporaryDirectory() as tmp:
            prefix = pathlib.Path(tmp) / "prefix"
            prefix.mkdir()
            env = {**os.environ, "WINEPREFIX": str(prefix), "WINEDEBUG": "-all"}
            shell, start = SESSIONS["ctr"]
            build = subprocess.Popen([shell, "-c", start + "; echo up; read x", str(SESSION)], env=env,
                                     stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
            self.assertEqual(build.stdout.readline(), "up\n")
            self.assertEqual(list(servers(prefix)), [])
            build.communicate("\n")
            self.assertEqual((build.returncode, list(prefix.iterdir())), (0, []))

    def test_commands_share_a_server_that_holds_none_of_the_callers_locks(self):
        for name, (shell, start) in SESSIONS.items():
            with self.subTest(name):
                self.share_a_server(shell, start)

    def test_a_signalled_build_leaves_no_server(self):
        for sig in (signal.SIGTERM, signal.SIGINT):
            with self.subTest(sig.name), tempfile.TemporaryDirectory() as tmp:
                prefix = pathlib.Path(tmp) / "prefix"
                prefix.mkdir()
                env = {**os.environ, "WINEPREFIX": str(prefix), "WINEDEBUG": "-all"}
                # build-all.sh's shape: the session and the steps in a subshell; the signal reaches the process group
                script = '( . "$0"; wine_session; wine cmd /c "echo up & set /p x=" ); true'
                build = subprocess.Popen(["bash", "-c", script, str(SESSION)], env=env, stdin=subprocess.PIPE,
                                         stdout=subprocess.PIPE, text=True, start_new_session=True)
                try:
                    self.assertEqual(build.stdout.readline().strip(), "up")
                    self.assertNotEqual(list(servers(prefix)), [])
                    os.killpg(build.pid, sig)
                    build.wait(timeout=120)
                    until(lambda: not list(servers(prefix)))
                finally:
                    build.kill()
                    subprocess.run(["wineserver", "-k9"], env=env, check=False, capture_output=True)

    def share_a_server(self, shell, start):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = pathlib.Path(tmp)
            prefix, lock = tmp / "prefix", tmp / "lock"
            prefix.mkdir()
            env = {**os.environ, "WINEPREFIX": str(prefix), "WINEDEBUG": "-all"}
            # as in a driver's build.sh, which takes a lock and then runs one Wine command after another
            script = start + r"""
                exec 9>"$1"; flock 9
                wine cmd /c 'reg add HKCU\Software\shoji /f >nul & echo up & set /p x='; echo one; read x
                v=$(winepath -w /); exec 9>&-; echo "two $v"; read x
            """
            build = subprocess.Popen([shell, "-ec", script, str(SESSION), str(lock)], env=env, stdin=subprocess.PIPE,
                                     stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, bufsize=1)
            try:
                self.assertEqual(build.stdout.readline().strip(), "up")
                first = {pid for pid, _, _ in servers(prefix)}
                # a server that exits now saves the registry into a pipe nobody reads yet, and stays there
                registry = prefix / "user.reg"
                registry.unlink(missing_ok=True)
                os.mkfifo(registry)
                build.stdin.write("\n")
                self.assertEqual(build.stdout.readline().strip(), "one")
                # the server has begun to exit, or was started to stay
                until(lambda: any(wchan == "wait_for_partner" or args[-2] == b"-p" for _, args, wchan in servers(prefix)))
                build.stdin.write("\n")
                self.assertEqual(build.stdout.readline().strip(), "two Z:\\")
                self.assertEqual({pid for pid, _, _ in servers(prefix)}, first)
                with open(lock) as f:  # raises while the server or a Windows service still holds it
                    fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
                registry.unlink()
                out = build.communicate("\n")[0]
                self.assertEqual(build.returncode, 0, out)
                self.assertEqual(list(servers(prefix)), [])
            finally:
                build.kill()
                subprocess.run(["wineserver", "-k9"], env=env, check=False, capture_output=True)

if __name__ == "__main__":
    unittest.main()
