import contextlib
import hashlib
import importlib.machinery
import importlib.util
import io
import json
import pathlib
import tempfile
import tomllib
import unittest
from unittest import mock

from test_devrefresh import get, make_disk, mt, put

HERE = pathlib.Path(__file__).resolve().parent


def load(name):
    loader = importlib.machinery.SourceFileLoader(name, str(HERE / name))
    mod = importlib.util.module_from_spec(importlib.util.spec_from_loader(name, loader))
    loader.exec_module(mod)
    return mod


update, sc = load("update"), load("setupcache")
INPUTS = "recipe 1\ncd abc\n"
KEY = sc.key_of(INPUTS)
DRV = "/WINNT/system32/drivers/ioc3ser.sys"


def sha(b):
    return hashlib.sha256(b).hexdigest()


class UpdateTest(unittest.TestCase):
    def setUp(self):
        t = tempfile.TemporaryDirectory()
        self.addCleanup(t.cleanup)
        self.root = pathlib.Path(t.name)
        self.base = self.root / "base"
        self.base.mkdir()
        self.p1, self.d = make_disk(str(self.base / "disk.raw"), ext=12288)
        for name in ("WINNT", "WINNT/system32", "WINNT/system32/drivers"):
            mt("mmd", self.d, "::/" + name)
        put(self.d, DRV[1:], b"old driver")
        (self.root / "inputs").write_text(INPUTS)
        ins = self.root / "ins"
        ins.mkdir()
        (ins / "checkinstall.json").write_text(json.dumps({"assertions": 3, "failed": 0}))
        sc.record(self.base, KEY, "origin200-setup", self.root / "inputs", ins)
        self.out = self.root / "derived"
        self.recipe = self.root / "oemsetup.inf"
        self.recipe.write_text("[Install]\n")
        self.checks = []
        patcher = mock.patch.object(update, "inspect_disk", self.fake_inspect)
        patcher.start()
        self.addCleanup(patcher.stop)

    def fake_inspect(self, disk, outdir, manifests):
        failed = self.checks.pop(0) if self.checks else 0
        pathlib.Path(outdir, "checkinstall.json").write_text(json.dumps({"assertions": 4, "failed": failed}))
        pathlib.Path(outdir, "checkinstall.log").write_text("checkinstall: fake\n")
        return 1 if failed else 0

    def run_tool(self, *argv):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            rc = update.main(["update", *argv])
        return rc, out.getvalue()

    def begin(self):
        self.run_tool("begin", str(self.base), str(self.out), "--key", KEY)

    def step(self, new=b"new driver", form="guest", extra=()):
        self.run_tool("before", str(self.out), "--driver", "ioc3ser", "--form", form, "--recipe", str(self.recipe), "--file", "D:" + DRV, *extra)
        self.write(new)
        return self.run_tool("after", str(self.out), "m.toml")

    def write(self, data):
        vol = f"{self.out / 'disk.raw'}@@{12320 * 512}"
        mt("mdel", vol, "::" + DRV)
        put(vol, DRV[1:], data)

    def prov(self):
        return tomllib.loads((self.out / "provenance.toml").read_text())


class BeginTest(UpdateTest):
    def test_the_derived_disk_is_a_copy_that_names_its_base_and_is_not_yet_recorded(self):
        self.begin()
        self.assertEqual((self.out / "disk.raw").read_bytes(), (self.base / "disk.raw").read_bytes())
        p = self.prov()
        self.assertEqual((p["recorded"], p["derived"], p["base_key"], p["base_check"], p["inputs"]), (False, True, KEY, "origin200-setup", INPUTS))
        self.assertEqual(p["base_provenance_sha256"], sha((self.base / "provenance.toml").read_bytes()))
        self.assertNotIn("key", p)
        self.assertNotIn("update", p)

    def test_a_base_the_cache_would_refuse_is_refused(self):
        (self.base / "provenance.toml").write_text("recorded = false\n")
        with self.assertRaisesRegex(SystemExit, "refused: .*not recorded"):
            self.begin()
        self.assertFalse(self.out.exists())

    def test_another_key_is_refused(self):
        with self.assertRaisesRegex(SystemExit, "is for key"):
            self.run_tool("begin", str(self.base), str(self.out), "--key", "0" * 16)

    def test_a_derived_disk_is_never_a_base(self):
        self.begin()
        self.step()
        with self.assertRaisesRegex(SystemExit, "derived disk, which is never a base"):
            self.run_tool("begin", str(self.out), str(self.root / "again"), "--key", KEY)
        self.assertIn("never a base", sc.refusal(self.out, KEY))

    def test_a_directory_with_something_in_it_is_not_overwritten(self):
        self.out.mkdir()
        (self.out / "x").write_text("x")
        with self.assertRaisesRegex(SystemExit, "is not empty"):
            self.begin()

    def test_the_base_disk_is_not_written(self):
        before = sha((self.base / "disk.raw").read_bytes())
        self.begin()
        self.step()
        self.assertEqual(sha((self.base / "disk.raw").read_bytes()), before)


class StepTest(UpdateTest):
    def test_a_passing_step_names_the_driver_the_form_the_recipe_and_the_hashes_before_and_after(self):
        self.begin()
        rc, out = self.step()
        self.assertEqual(rc, 0)
        self.assertIn("1 of 1 files changed, checkinstall passed; recorded", out)
        p = self.prov()
        self.assertIs(p["recorded"], True)
        (s,) = p["update"]
        self.assertEqual((s["driver"], s["form"], s["recipe"], s["recipe_sha256"], s["checkinstall"], s["checkinstall_assertions"]),
                         ("ioc3ser", "guest", "oemsetup.inf", sha(b"[Install]\n"), "passed", 4))
        self.assertEqual(s["files"], [{"spec": "D:" + DRV, "before": sha(b"old driver"), "after": sha(b"new driver")}])
        self.assertEqual(get(f"{self.out / 'disk.raw'}@@{12320 * 512}", DRV[1:]), b"new driver")
        self.assertFalse((self.out / "update-pending.toml").exists())
        self.assertEqual((self.out / "checkinstall.log").read_text(), "checkinstall: fake\n")

    def test_the_derived_disk_passes_the_cache_only_as_derived_and_for_its_base_key(self):
        self.begin()
        self.step()
        self.assertIsNone(sc.refusal(self.out, KEY, derived=True))
        self.assertIn("derived disk, which is never a base", sc.refusal(self.out, KEY))
        self.assertIn("is for key", sc.refusal(self.out, "0" * 16, derived=True))
        self.assertIn("not a derived one", sc.refusal(self.base, KEY, derived=True))

    def test_the_verify_command_takes_derived_and_refuses_the_disk_without_it(self):
        self.begin()
        self.step()
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(sc.main(["setupcache", "verify", str(self.out), "--key", KEY, "--derived"]), 0)
            self.assertEqual(sc.main(["setupcache", "verify", str(self.out), "--key", KEY]), 1)
        self.assertIn("never a base", out.getvalue())

    def test_a_failing_checkinstall_leaves_the_disk_unrecorded_and_refused(self):
        self.begin()
        self.checks = [2]
        rc, out = self.step()
        self.assertEqual(rc, 1)
        self.assertIn("NOT recorded", out)
        p = self.prov()
        self.assertIs(p["recorded"], False)
        self.assertIn("2 of 4 assertions failed", p["unrecorded_reason"])
        self.assertEqual(p["update"][0]["checkinstall"], "failed")
        self.assertIn("not recorded", sc.refusal(self.out, KEY, derived=True))

    def test_every_step_is_named_and_the_last_one_decides(self):
        self.begin()
        self.checks = [0, 1, 0]
        self.step(b"one")
        self.assertEqual(self.step(b"two")[0], 1)
        self.assertEqual(self.step(b"three")[0], 0)
        p = self.prov()
        self.assertEqual([s["checkinstall"] for s in p["update"]], ["passed", "failed", "passed"])
        self.assertEqual([s["files"][0]["after"] for s in p["update"]], [sha(b"one"), sha(b"two"), sha(b"three")])
        self.assertEqual(p["update"][2]["files"][0]["before"], sha(b"two"))
        self.assertIs(p["recorded"], True)
        self.assertNotIn("unrecorded_reason", p)
        self.assertIsNone(sc.refusal(self.out, KEY, derived=True))

    def test_a_derived_disk_with_no_step_is_refused(self):
        self.begin()
        self.assertIn("not recorded", sc.refusal(self.out, KEY, derived=True))
        text = self.prov_text().replace("recorded = false", "recorded = true")
        (self.out / "provenance.toml").write_text(text)
        self.assertIn("names no update step", sc.refusal(self.out, KEY, derived=True))

    def prov_text(self):
        return (self.out / "provenance.toml").read_text()

    def test_a_step_with_a_field_missing_is_refused(self):
        self.begin()
        self.step()
        (self.out / "provenance.toml").write_text(self.prov_text().replace("recipe_sha256", "recipe_sha"))
        self.assertIn("lacks recipe_sha256", sc.refusal(self.out, KEY, derived=True))

    def test_a_step_before_a_disk_is_begun_or_after_no_before_is_an_error(self):
        with self.assertRaisesRegex(SystemExit, "not a derived disk made by"):
            self.run_tool("before", str(self.base), "--driver", "x", "--form", "guest", "--recipe", str(self.recipe), "--file", "D:" + DRV)
        self.begin()
        with self.assertRaisesRegex(SystemExit, "no step begun"):
            self.run_tool("after", str(self.out))

    def test_a_step_cannot_begin_over_one_that_is_not_finished(self):
        self.begin()
        args = ("before", str(self.out), "--driver", "x", "--form", "guest", "--recipe", str(self.recipe), "--file", "D:" + DRV)
        self.run_tool(*args)
        with self.assertRaisesRegex(SystemExit, "has not been finished"):
            self.run_tool(*args)

    def test_a_step_names_files_on_c_or_d_and_at_least_one(self):
        self.begin()
        base = ("before", str(self.out), "--driver", "x", "--form", "guest", "--recipe", str(self.recipe))
        with self.assertRaisesRegex(SystemExit, "names no file"):
            self.run_tool(*base)
        with self.assertRaisesRegex(SystemExit, "wants C:/PATH or D:/PATH"):
            self.run_tool(*base, "--file", "E:/x")

    def test_a_file_the_disk_does_not_hold_yet_has_an_empty_hash_before(self):
        self.begin()
        self.run_tool("before", str(self.out), "--driver", "x", "--form", "guest", "--recipe", str(self.recipe), "--file", "D:/WINNT/system32/new.dll")
        self.assertEqual(tomllib.loads((self.out / "update-pending.toml").read_text())["file"][0]["before"], "")


class LayoutTest(UpdateTest):
    def test_an_update_by_layout_is_refused_for_every_class_until_one_has_an_equivalence_test(self):
        self.begin()
        for cls in (None, "serial", "keyboard"):
            with self.subTest(cls):
                extra = ("--class", cls) if cls else ()
                with self.assertRaisesRegex(SystemExit, "refused: no update by layout.*equivalence test"):
                    self.run_tool("before", str(self.out), "--driver", "ioc3ser", "--form", "layout", "--recipe", str(self.recipe), "--file", "D:" + DRV, *extra)
        self.assertFalse((self.out / "update-pending.toml").exists())
        self.assertEqual(update.LAYOUT_CLASSES, {})

    def test_a_class_with_an_equivalence_record_is_the_only_one_allowed_and_is_recorded_as_layout(self):
        self.begin()
        with mock.patch.dict(update.LAYOUT_CLASSES, {"serial": "dumps identical"}):
            self.assertEqual(self.step(form="layout", extra=("--class", "serial"))[0], 0)
            self.assertEqual(self.prov()["update"][0]["class"], "serial")
            self.assertIsNone(sc.refusal(self.out, KEY, derived=True, layout=update.LAYOUT_CLASSES))
        self.assertIn("by layout for class 'serial', which has no passing equivalence test", sc.refusal(self.out, KEY, derived=True))


if __name__ == "__main__":
    unittest.main()
