"""A command the ISP1040 or the AIC-7880 has taken is waited for until the chip answers it: a command's timeout is not the stage's, and QEMU
answers when the host's read does, so a deadline of the stage's own turns a stalled host into a failed disk read.

devarc is a no_std binary with no host test harness, so this reads the source: `python3 -m unittest test_isp_wait` in this directory."""
import pathlib
import unittest

SRC = (pathlib.Path(__file__).resolve().parent / "src" / "isp.rs").read_text()


class CommandWait(unittest.TestCase):
    def test_the_wait_for_the_response_has_no_deadline(self):
        body = SRC[SRC.index("fn command_dir("):]
        body = body[: body.index("\n    }\n")]
        self.assertIn("while self.r(RESPONSE_IN) as usize % RING == want {}", body)
        self.assertNotIn(".wait(", body)

    def test_the_aic7880s_completion_has_no_deadline(self):
        src = (pathlib.Path(__file__).resolve().parent / "src" / "aic.rs").read_text()
        body = src[src.index("fn complete("):]
        body = body[: body.index("\n    }\n")]
        self.assertNotIn("self.expired(", body)


if __name__ == "__main__":
    unittest.main()
