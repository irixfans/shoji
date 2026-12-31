#!/usr/bin/env python3
"""boot's case arms against the check files (python3 -m unittest test_boot_cases). bash prints the script back
(`declare -f`), so comments and quoting are gone and each arm's patterns are one line."""
import fnmatch
import os
import pathlib
import re
import subprocess
import tempfile
import tomllib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
BOOT = (HERE / "boot").read_text()
CHECKS = {p.stem: tomllib.loads(p.read_text()) for p in (HERE / "checks").glob("*.toml")}
# names boot takes that have no check file of their own
ALIASES = {"indy-rom-desktop", "indy-rom-blank-iso-setup", "indy-le-prom-setup"}
# o2-prom-dualboot's other runs: boot reads their check files itself
HALVES = {f"o2-prom-dualboot-{h}" for h in re.search(r"for half in (.+); do", BOOT)[1].split()}
BY_BOOT = {n for n, c in CHECKS.items() if "tools/bootcheck/boot " in c["run"]} - HALVES
# has a check file, and boot refuses it with the reason
REFUSED = {"origin2000-mp2-return"}


def printed():
    out = subprocess.run(["bash"], input="f() {\n" + BOOT + "\n}\ndeclare -f f\n", capture_output=True, text=True, check=True)
    return out.stdout.splitlines()


def arms():
    """(case subject, enclosing function or None, at the top level, patterns, body) for every case arm."""
    out, stack, expect, function = [], [], False, None
    for line in printed():
        s, indent = line.strip(), len(line) - len(line.lstrip())
        if indent == 4 and (m := re.match(r"(?:function )?(\w+) \(\)", s)):
            function = m[1]
        elif indent == 4 and s.startswith("}"):
            function = None
        if expect and not s.startswith("esac"):
            out.append((stack[-1][0], function, stack[-1][1], s.removesuffix(")").split(" | "), []))
            expect = False
        elif m := re.search(r"\bcase (.+) in$", s):
            stack.append((m[1], indent == 4))
            expect = True
        elif s.startswith("esac"):
            stack.pop()
            expect = False
        elif s in (";;", ";&", ";;&"):
            expect = True
        elif stack and out:
            out[-1][4].append(s)
    return out


ARMS = arms()


def names():
    """Every name a case on a check's name can be asked about: a blank-disk check becomes its iso check, and that its Setup."""
    out = set(CHECKS) | ALIASES
    out |= {n.replace("-blank-iso", "-iso") for n in out}
    return out | {n.replace("-iso-setup", "-setup") for n in out}


class Arms(unittest.TestCase):
    def test_every_pattern_matches_a_check(self):
        known = names()
        iso = {n.removesuffix("-iso-setup") for n in known if n.endswith("-iso-setup")}
        universes = {"$check": known, "$1": known, "$toml": known, "${1/-iso-setup/-setup}": known, "${1%-iso-setup}": iso}
        dead = sorted({(subject, p.strip('"')) for subject, _, _, patterns, _ in ARMS if subject in universes
                       for p in patterns if p != "*" and not p.startswith("--")
                       if not fnmatch.filter(universes[subject], p.strip('"'))})
        self.assertEqual(dead, [])

    def test_the_family_arms_are_the_families_iso_family_gives(self):
        given = {m for _, f, _, _, body in ARMS if f == "iso_family" for line in body for m in re.findall(r"^echo (ip\d+)", line)}
        taken = {p for subject, _, _, patterns, _ in ARMS if subject == '$(iso_family "$1")' for p in patterns}
        self.assertEqual(taken - given, set())

    def test_a_rewritten_alias_is_named_once(self):
        self.assertEqual(sum("indy-le-prom-setup" in patterns for _, _, _, patterns, _ in ARMS), 1)

    def test_every_installed_manifest_belongs_to_a_check(self):
        self.assertEqual({p.stem for p in (HERE / "installed").glob("*.toml")} - set(CHECKS), set())


class Checks(unittest.TestCase):
    def routed(self):
        """{check: the name boot's later cases see, after the aliases are rewritten}, by running boot's own rewrites."""
        region = BOOT[BOOT.index("\ntoml=$check\n"):BOOT.index("\n# OSTYPE.BAT, the Run value")]
        with tempfile.TemporaryDirectory() as work:
            script = f'set -eu\nhere={HERE} WORK={work} print_res=1\nfor n; do (check=$n\n{region}\necho "$n $check"); done\n'
            out = subprocess.run(["bash", "-c", script, "-", *sorted(BY_BOOT)], capture_output=True, text=True, check=True)
        return dict(line.split() for line in out.stdout.splitlines())

    def test_a_check_runs_itself(self):
        wrong = {n: c["run"] for n, c in CHECKS.items() if n in BY_BOOT and c["run"].split()[-1] != n}
        self.assertEqual(wrong, {})

    def test_every_check_is_named_by_the_cases_that_run_it(self):
        routed = self.routed()
        self.assertEqual(set(routed), BY_BOOT)
        early = {p for s, _, top, patterns, body in ARMS if top and s == "$check" and any(re.match(r"exit\b", x) for x in body) for p in patterns}
        dispatch = next(s for s, _, top, patterns, body in ARMS if top and patterns == ["*"] and "unknown check" in " ".join(body))
        listed = {p for s, _, top, patterns, _ in ARMS if top and s == dispatch for p in patterns} | early
        listed |= {n for line in printed() if line.startswith("    if [ $check =") for n in re.findall(r"\$check = ([\w-]+)", line)}
        self.assertEqual({n for n, final in routed.items() if final not in listed}, REFUSED)
        # each platform's Setup-disk table refuses a check it does not name
        for function, prefixes in (("ip27_setup_for", ("origin200-", "origin2000-", "onyx2-")), ("ip22_ip32_setup_for", ("o2-", "indy-", "indigo2-")),
                                   ("ip35_ip30_setup_for", ("origin300-", "origin350-", "onyx350-", "tezro-", "fuel-", "octane-", "octane2-"))):
            table = {p for s, f, _, patterns, _ in ARMS if f == function and s == "$1" for p in patterns}
            missing = sorted(n for n, final in routed.items() if final.startswith(prefixes) and final not in table | listed)
            self.assertEqual(missing, [], function)


class HugePages(unittest.TestCase):
    def test_boot_turns_them_off_for_qemu_on_every_machine_but_the_origin_300(self):
        env = {k: v for k, v in os.environ.items() if k != "DEVARC_NO_THP"}
        for check, off in (("o2-desktop", True), ("origin200-desktop", True), ("tezro-setup", True), ("octane-desktop", True), ("origin300-desktop", False)):
            trace = subprocess.run(["bash", "-x", str(HERE / "boot"), "--print-resources", check], env=env, capture_output=True, text=True, check=True).stderr
            self.assertEqual("export DEVARC_NO_THP=1" in trace, off, check)


if __name__ == "__main__":
    unittest.main()
