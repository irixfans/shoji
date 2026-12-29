#!/usr/bin/env python3
"""The cargo workspaces against the tree: members, lock files and drivers/test.sh
(python3 -I tools/toolchain/test_workspaces.py). Reads manifests only, so it needs no cargo and no network."""
import os
import pathlib
import re
import subprocess
import tomllib
import unittest

REPO = pathlib.Path(__file__).resolve().parents[2]
KINDS = ("dependencies", "build-dependencies", "dev-dependencies")


def tracked(pattern):
    out = subprocess.run(["git", "-C", str(REPO), "ls-files", "-z", "--", pattern], capture_output=True, text=True, check=True)
    return [f for f in out.stdout.split("\0") if f]


def load(rel):
    return tomllib.loads((REPO / rel / "Cargo.toml").read_text())


PACKAGES = {os.path.dirname(f) or ".": load(os.path.dirname(f)) for f in tracked("*Cargo.toml")}


def members(root):
    """The package directories ROOT's workspace lists, with its own package."""
    out = [root] if "package" in PACKAGES[root] else []
    for m in PACKAGES[root].get("workspace", {}).get("members", []):
        out.append(os.path.normpath(os.path.join(root, m)))
    return out


def dependencies(pkg, dev):
    """(kind, name in the manifest, spec) for every dependency of PKG's manifest."""
    manifest = PACKAGES[pkg]
    for table in [manifest, *manifest.get("target", {}).values()]:
        for kind in KINDS:
            if dev or kind != "dev-dependencies":
                for name, spec in table.get(kind, {}).items():
                    yield kind, name, spec if isinstance(spec, dict) else {"version": spec}


def resolve(root):
    """What Cargo.lock holds for ROOT: {path package dir: names of the packages it depends on}. Members get every feature."""
    roots = members(root)
    wanted = {m: {"default", *PACKAGES[m].get("features", {})} for m in roots}
    work, deps = list(roots), {}
    while work:
        pkg = work.pop()
        table = PACKAGES[pkg].get("features", {})
        enabled, extra, seen, todo = set(), {}, set(), list(wanted[pkg])
        while todo:
            f = todo.pop()
            if f in seen:
                continue
            seen.add(f)
            if f.startswith("dep:"):
                enabled.add(f[4:])
            elif "/" in f:
                dep, feature = f.split("/")
                if not dep.endswith("?"):
                    enabled.add(dep)
                extra.setdefault(dep.rstrip("?"), set()).add(feature)
            elif f in table:
                todo += table[f]
            else:
                enabled.add(f)
        deps[pkg] = set()
        for _, name, spec in dependencies(pkg, pkg in roots):
            if spec.get("optional") and pkg not in roots and name not in enabled:
                continue
            deps[pkg].add(spec.get("package", name))
            if "path" not in spec:
                continue
            to = os.path.normpath(os.path.join(pkg, spec["path"]))
            features = set(spec.get("features", [])) | extra.get(name, set())
            if spec.get("default-features", True):
                features.add("default")
            if to not in wanted or not features <= wanted[to]:
                wanted[to] = wanted.get(to, set()) | features
                work.append(to)
    return deps


class Members(unittest.TestCase):
    def test_every_package_is_in_a_workspace_and_every_member_exists(self):
        listed = set()
        for root, manifest in PACKAGES.items():
            if "workspace" in manifest:
                for m in members(root):
                    self.assertIn(m, PACKAGES, f"{root}/Cargo.toml lists a member with no manifest")
                    listed.add(m)
        # the spike crate the root manifest excludes, built by its own script
        alone = {d for d, m in PACKAGES.items() if "package" in m and d not in listed}
        self.assertEqual(alone, {"tools/toolchain/rust-driver"})

    def test_every_crate_and_driver_directory_is_a_member(self):
        for root, parent in ((".", "crates"), ("drivers", "drivers")):
            dirs = {f"{parent}/{p.name}" for p in (REPO / parent).iterdir() if p.is_dir() and tracked(f"{parent}/{p.name}")}
            self.assertEqual(dirs - set(members(root)), set(), f"not in {root}/Cargo.toml")

    def test_every_chip_crate_is_host_tested(self):
        # nt-mem defines memcpy and nt-bindings needs the kit headers, so a plain host test takes neither
        ws = PACKAGES["."]["workspace"]
        self.assertEqual(set(ws["members"]) - set(ws["default-members"]), {"crates/nt-mem", "crates/nt-bindings"})


class LockFiles(unittest.TestCase):
    def test_every_lock_file_matches_its_manifests(self):
        for lock in tracked("*Cargo.lock"):
            with self.subTest(lock):
                locked = tomllib.loads((REPO / lock).read_text())["package"]
                got = {p["name"]: {d.split()[0] for d in p.get("dependencies", [])} for p in locked if "source" not in p}
                want = {PACKAGES[d]["package"]["name"]: names for d, names in resolve(os.path.dirname(lock) or ".").items()}
                self.assertEqual(got, want)


class DriverTests(unittest.TestCase):
    def test_every_driver_with_host_tests_is_run(self):
        named = set(re.findall(r"-p (\S+)", (REPO / "drivers/test.sh").read_text()))
        have = {PACKAGES[os.path.dirname(os.path.dirname(f))]["package"]["name"] for f in tracked("drivers/*.rs")
                if re.search(r"^\s*#\[test\]", (REPO / f).read_text(), re.M)}
        # newport-drv's tests need the DDK headers: port-core's parity test includes them, run by the driver's own build
        self.assertIn("-p port-core --features nt", (REPO / "drivers/newport/build.sh").read_text())
        self.assertIn('#[path = "../../../drivers/newport/src/modes.rs"]', (REPO / "crates/port-core/tests/newport_parity.rs").read_text())
        self.assertEqual(have - named, {"newport-drv"})


if __name__ == "__main__":
    unittest.main()
