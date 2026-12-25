#!/usr/bin/env python3
"""A signal to ctr's first process must stop the command it runs (tools/toolchain/ctr-run)."""
import os
import pathlib
import signal
import subprocess
import unittest

RUN = pathlib.Path(__file__).resolve().parent / "ctr-run"


class CtrRun(unittest.TestCase):
    def test_a_signal_stops_the_command_and_its_children(self):
        for sig in (signal.SIGTERM, signal.SIGINT):
            for session in ("0", "1"):
                with self.subTest(sig.name, session=session):
                    # only ctr-run is signalled, as podman signals only the container's first process
                    run = subprocess.Popen([RUN, "sh", "-c", "sleep 60 & echo $!; wait"], stdout=subprocess.PIPE,
                                           env={**os.environ, "CTR_WINE_SESSION": session}, text=True)
                    child = int(run.stdout.readline())
                    try:
                        os.kill(run.pid, sig)
                        # the pipe closes only when every process of the command has gone
                        run.communicate(timeout=20)
                        self.assertEqual(run.returncode, 128 + sig)
                    finally:
                        if run.poll() is None:
                            run.kill()
                        try:
                            os.kill(child, signal.SIGKILL)
                        except ProcessLookupError:
                            pass


if __name__ == "__main__":
    unittest.main()
