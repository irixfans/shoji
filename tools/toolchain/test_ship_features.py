"""A HAL's debug features (tick-log, trace, selftest, stop-test) are off in every ship build: no HAL makes one a default feature, and
nothing that builds the HALs for a check or a Setup disk turns one on (python3 -I tools/toolchain/test_ship_features.py)."""
import pathlib
import re
import tomllib
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
DEBUG = ("tick-log", "trace", "selftest", "stop-test")
PORTS = ("ip22", "ip27", "ip30", "ip32", "ip35")


def features(port):
    return tomllib.loads((ROOT / port / "hal/Cargo.toml").read_text()).get("features", {})


class ShipFeatures(unittest.TestCase):
    def test_no_hal_enables_a_debug_feature_by_default(self):
        for port in PORTS:
            f = features(port)
            on = set()
            todo = list(f.get("default", []))
            while todo:
                n = todo.pop()
                if n not in on:
                    on.add(n)
                    todo += f.get(n, [])
            self.assertEqual(on & set(DEBUG), set(), port)

    def test_no_hal_dependency_asks_for_a_debug_feature_of_another_crate_by_default(self):
        for port in PORTS:
            text = (ROOT / port / "hal/Cargo.toml").read_text()
            self.assertNotRegex(text, r'features\s*=\s*\[[^\]]*"(%s)"' % "|".join(DEBUG), port)

    def test_every_hal_debug_feature_is_one_the_test_build_names(self):
        # a debug feature outside the list would escape the checks above
        for port in PORTS:
            extra = {k for k in features(port) if re.search(r"(^|-)(log|test|trace)$", k)} - set(DEBUG) - {"spike-model"}
            self.assertEqual(extra, set(), port)

    def test_nothing_that_builds_the_hals_for_the_boot_checks_turns_one_on(self):
        for rel in [f"{p}/{n}" for p in PORTS for n in ("build.sh", "prebuild.sh")] + ["tools/bootcheck/stage-build", "tools/toolchain/build-hal.sh"]:
            path = ROOT / rel
            if not path.is_file():
                continue
            for n, line in enumerate(path.read_text().splitlines(), 1):
                if re.search(r"FEATURES|--features", line) and not line.lstrip().startswith("#"):
                    self.assertFalse([d for d in DEBUG if d in line], f"{rel}:{n}: {line.strip()}")

    def test_the_hal_step_of_build_all_passes_no_features(self):
        text = (ROOT / "tools/toolchain/build-all.sh").read_text()
        step = re.search(r"^in_hals\(\) \{\n.*?^\}\n", text, re.S | re.M).group(0)
        self.assertNotIn("FEATURES", step)

    def test_build_hal_adds_features_only_when_asked_for_by_name(self):
        text = (ROOT / "tools/toolchain/build-hal.sh").read_text()
        self.assertIn('${FEATURES:+--features "$FEATURES"}', text)
        self.assertNotIn("FEATURES=", text.replace("[FEATURES=a,b]", ""))


if __name__ == "__main__":
    unittest.main()
