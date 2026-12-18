"""Chained behind the PROM, the Octane2's layer finds the V12 started and starts nothing; the bench stage starts it itself.

devarc is a no_std binary with no host test harness, so this reads the source: `python3 -m unittest test_ip30_vpro` in this directory."""
import pathlib
import re
import unittest

SRC = (pathlib.Path(__file__).resolve().parent / "src" / "ip30.rs").read_text()


def start_vpro(cfg):
    """The body of the `start_vpro` that sits under `#[cfg(...)]` containing `cfg`."""
    found = re.findall(r'#\[cfg\(all\(feature = "vpro", ([^\n]*)\)\)\]\nfn start_vpro\(\)[^\n]*\n(.*?)\n}\n', SRC, re.S)
    assert len(found) == 2, found
    return next(body for c, body in found if c == cfg)


class StartVpro(unittest.TestCase):
    def test_the_chained_layer_only_looks_for_what_the_prom_started(self):
        body = start_vpro('feature = "chain"')
        self.assertIn("microcode_ready", body)
        for write in ("startup::start", "wr(", "write32", "write64"):
            self.assertNotIn(write, body)

    def test_the_bench_stage_starts_the_board_itself(self):
        self.assertIn("startup::start", start_vpro('not(feature = "chain")'))


if __name__ == "__main__":
    unittest.main()
