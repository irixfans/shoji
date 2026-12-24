#!/usr/bin/env python3
"""A Wine command that follows another must not meet its server still shutting down (tools/toolchain/wine-session.sh)."""
import fcntl
import os
import pathlib
import shutil
import subprocess
import tempfile
import time
import unittest

SESSION = pathlib.Path(__file__).resolve().parent / "wine-session.sh"


def until(condition):
    while not condition():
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


@unittest.skipUnless(shutil.which("wine") and shutil.which("wineserver"), "no wine")
class WineSession(unittest.TestCase):
    def test_commands_share_a_server_that_holds_none_of_the_callers_locks(self):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = pathlib.Path(tmp)
            prefix, lock = tmp / "prefix", tmp / "lock"
            prefix.mkdir()
            env = {**os.environ, "WINEPREFIX": str(prefix), "WINEDEBUG": "-all"}
            # as in a driver's build.sh, which takes a lock and then runs one Wine command after another
            script = r"""
                . "$0"; wine_session
                exec 9>"$1"; flock 9
                wine cmd /c 'reg add HKCU\Software\shoji /f >nul & echo up & set /p x='; echo one; read x
                v=$(winepath -w /); exec 9>&-; echo "two $v"; read x
            """
            build = subprocess.Popen(["bash", "-ec", script, str(SESSION), str(lock)], env=env, stdin=subprocess.PIPE,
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
