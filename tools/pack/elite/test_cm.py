import gzip
import importlib.util
import pathlib
import random
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import inputs  # noqa: E402


def program(seed, words=6000):
    """Words shaped like compiled MIPS: functions from a small vocabulary of instruction patterns, called over and over."""
    rng = random.Random(seed)
    regs = [4, 5, 6, 29, 31]
    funcs = []
    for _ in range(24):
        body = []
        for _ in range(rng.randrange(12, 40)):
            op = rng.choice([0x23, 0x2B, 0x09, 0x0F, 0x05, 0x00])
            rs, rt = rng.choice(regs), rng.choice(regs)
            body.append(op << 26 | rs << 21 | rt << 16 | rng.choice([0, 4, 8, 16, 0xFFF0, 0x1234]))
        funcs.append(body)
    out = []
    while len(out) < words:
        out += rng.choice(funcs)
    return out[:words]


def to_bytes(words, little=False):
    return b"".join(w.to_bytes(4, "little" if little else "big") for w in words)


class Cm(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.exe = {}
        cc = shutil.which("cc") or shutil.which("gcc")
        if not cc:
            raise unittest.SkipTest("no host C compiler")
        for p in (0, 1):
            exe = pathlib.Path(cls.tmp.name) / f"cm{p}"
            subprocess.run([cc, "-O2", f"-DPRESET={p}", "-o", exe, HERE / "cm.c", "-lm"], check=True)
            cls.exe[p] = exe

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def encode(self, p, *datas):
        d = pathlib.Path(self.tmp.name)
        files = []
        for i, data in enumerate(datas):
            f = d / f"in{i}"
            f.write_bytes(data)
            files.append(f)
        out = d / "out.cm"
        subprocess.run([self.exe[p], "enc", *files, out], check=True, capture_output=True)
        back = d / "back"
        total = sum(len(x) for x in datas)
        subprocess.run([self.exe[p], "dec", out, str(total), back], check=True)
        self.assertEqual(back.read_bytes(), b"".join(datas))
        return out.read_bytes()

    def test_round_trip_both_presets(self):
        data = to_bytes(program(1)) + b"The monitor prints this string.\0" * 50 + bytes(range(256))
        for p in (0, 1):
            stream = self.encode(p, data)
            self.assertLess(len(stream), len(data) // 4, f"preset {p}")

    def test_empty_and_tiny(self):
        for data in (b"", b"\x00", b"abc"):
            self.encode(1, data)

    def test_second_half_shares_the_first(self):
        be = program(2)
        le = [w ^ (0x10000 if i % 9 == 0 else 0) for i, w in enumerate(be)]   # one register field changed now and then
        alone = len(self.encode(1, to_bytes(be)))
        both = len(self.encode(1, to_bytes(be), to_bytes(le)))
        self.assertLess(both - alone, alone * 0.7)

    def test_inputs_splits_the_nested_gzip(self):
        elf = b"\x7fELF" + bytes(range(200)) * 3
        image = b"head" * 10 + gzip.compress(elf, 6, mtime=0) + b"tail" * 5
        body, got = inputs.split_gzip(image)
        self.assertEqual(got, elf)
        self.assertEqual(body, b"head" * 10 + b"tail" * 5)


@unittest.skipUnless(shutil.which("clang") and importlib.util.find_spec("unicorn"), "needs clang and unicorn (the toolchain image)")
class MipsDecoder(unittest.TestCase):
    """The decoder as MIPS: built freestanding in both byte orders, run under Unicorn on a stream the host encoded."""

    def test_both_orders(self):
        import mipsrun
        data = to_bytes(program(3, 1500)) + b"hello world\0" * 20
        with tempfile.TemporaryDirectory() as d:
            d = pathlib.Path(d)
            cc = shutil.which("cc") or shutil.which("gcc")
            subprocess.run([cc, "-O2", "-DPRESET=0", "-o", d / "cm", HERE / "cm.c", "-lm"], check=True)
            (d / "in").write_bytes(data)
            subprocess.run([d / "cm", "enc", d / "in", d / "stream"], check=True, capture_output=True)
            stream = (d / "stream").read_bytes() + bytes(16)
            for little, target in ((False, "mips"), (True, "mipsel")):
                obj, elf, binf = d / f"{target}.o", d / f"{target}.elf", d / f"{target}.bin"
                subprocess.run(["clang", f"--target={target}-unknown-none", "-march=mips4", "-mabi=32", "-msoft-float", "-mno-abicalls",
                                "-fno-pic", "-fno-builtin", "-ffreestanding", "-Os", "-DCM_DECODER", "-DPRESET=0", "-c", HERE / "cm.c", "-o", obj], check=True)
                subprocess.run(["ld.lld", "-static", "-nostdlib", "-Ttext=0x81000000", "-e", "cm_decode", "-z", "norelro", "--no-rosegment", "-o", elf, obj], check=True)
                subprocess.run(["llvm-objcopy", "-O", "binary", elf, binf], check=True)
                syms = subprocess.run(["nm", elf], check=True, capture_output=True, text=True).stdout
                entry = int([line.split()[0] for line in syms.splitlines() if line.endswith(" cm_decode")][0], 16)
                total, out = mipsrun.run(binf.read_bytes(), entry, little, stream, len(data), fast=True)
                self.assertEqual(out, data, target)
                self.assertTrue(1000 < total / len(data) < 40000, total / len(data))


if __name__ == "__main__":
    unittest.main()
