"""build-all.sh defaults the PROM payloads from the test bench only when SHOJI_BENCH names one (python3 -I tools/toolchain/test_bench_payloads.py)."""
import os
import pathlib
import re
import subprocess
import tempfile
import unittest

SCRIPT = (pathlib.Path(__file__).resolve().parent / "build-all.sh").read_text()


def defaults(**env):
    """The payload variables the script's defaulting leaves set, and what it printed."""
    bench = re.search(r"^bench=.*$", SCRIPT, re.M).group(0)
    fns = re.search(r"^default_payload\(\).*?^\}\n", SCRIPT, re.S | re.M).group(0)
    names = re.findall(r"default_payload (\w+) ", fns)
    base = {k: v for k, v in os.environ.items() if k != "SHOJI_BENCH" and not k.endswith("PROM_PAYLOAD")}
    r = subprocess.run(["bash", "-c", f'{bench}\n{fns}\ndefault_payloads\nfor n in {" ".join(names)}; do echo "$n=${{!n-}}"; done'],
                       env={**base, **env}, capture_output=True, text=True, check=True)
    return r.stdout


class BenchPayloads(unittest.TestCase):
    def test_without_a_proof_bench_nothing_is_defaulted(self):
        out = defaults()
        self.assertNotIn("/", out)
        self.assertNotIn("nvme", SCRIPT)

    def test_a_named_bench_supplies_the_images_that_are_there(self):
        with tempfile.TemporaryDirectory() as d:
            (pathlib.Path(d) / "ip30").mkdir()
            (pathlib.Path(d) / "ip30" / "ip30prom.payload.bin").write_bytes(b"x")
            out = defaults(SHOJI_BENCH=d)
        self.assertIn(f"IP30PROM_PAYLOAD={d}/ip30/ip30prom.payload.bin", out)
        self.assertIn("IP27PROM_PAYLOAD=\n", out)


if __name__ == "__main__":
    unittest.main()
