"""test-host.sh copies the port into /w/t without the checkout's .git (python3 -I tools/toolchain/test_test_host.py)."""
import os
import pathlib
import subprocess
import tempfile
import time
import unittest

HERE = pathlib.Path(__file__).resolve().parent


class CopyLeavesOutGit(unittest.TestCase):
    def run_script(self, port):
        with tempfile.TemporaryDirectory() as tmp:
            tmp = pathlib.Path(tmp)
            src, w, bin_ = tmp / "src", tmp / "w", tmp / "bin"
            for d in (src / "crates", src / "tools", w, bin_):
                d.mkdir(parents=True, exist_ok=True)
            (src / "tools/toolchain").symlink_to(HERE)
            (src / "Cargo.lock").write_text("")
            (src / "Cargo.toml").write_text("")
            (src / ".git").write_text("gitdir: /nonexistent/worktrees/x\n")
            (bin_ / "cargo").write_text('#!/bin/sh\nls -A > "$SHOJI_W/seen"\n')
            (bin_ / "cargo").chmod(0o755)
            env = dict(os.environ, SHOJI_SRC=str(src), SHOJI_W=str(w), PATH="%s:%s" % (bin_, os.environ["PATH"]))
            env.pop("SHOJI_CACHE", None)
            subprocess.run(["sh", str(HERE / "test-host.sh"), port, "test"], env=env, check=True)
            return (w / "seen").read_text().split()

    def test_the_port_is_copied_after_the_target_lock_is_taken(self):
        """A copy made while waiting for the lock would be older than the output of the build holding it."""
        with tempfile.TemporaryDirectory() as tmp:
            tmp = pathlib.Path(tmp)
            src, w, bin_ = tmp / "src", tmp / "w", tmp / "bin"
            for d in (src / "crates", src / "tools/buildcache", w, bin_):
                d.mkdir(parents=True, exist_ok=True)
            (src / "tools/toolchain").symlink_to(HERE)
            (src / "Cargo.lock").write_text("")
            (src / "Cargo.toml").write_text("")
            (src / "tools/buildcache/buildcache").write_text(
                "import sys, time\ntime.sleep(1)  # the lock is held by another build\n"
                "print(sys.argv[2] + '-shared')\nprint(sys.argv[2] + '.lock')\n")
            (bin_ / "cargo").write_text("#!/bin/sh\n")
            (bin_ / "cargo").chmod(0o755)
            env = dict(os.environ, SHOJI_SRC=str(src), SHOJI_W=str(w), SHOJI_CACHE=str(tmp / "cache"),
                       PATH="%s:%s" % (bin_, os.environ["PATH"]))
            started = time.time()
            subprocess.run(["sh", str(HERE / "test-host.sh"), ".", "test"], env=env, check=True)
            self.assertGreaterEqual((w / "t/Cargo.toml").stat().st_mtime, started + 1)

    def test_root_port_has_no_git(self):
        seen = self.run_script(".")
        self.assertIn("Cargo.toml", seen)
        self.assertNotIn(".git", seen)


if __name__ == "__main__":
    unittest.main()
