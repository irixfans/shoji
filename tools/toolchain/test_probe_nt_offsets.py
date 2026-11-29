"""The drivers' hard-coded NT 4.0 offsets against the DDK headers, as clang lays them out.

Run in the kits image: python3 -I tools/toolchain/test_probe_nt_offsets.py. mipsel is the positive
control (the constants came from a MIPS probe); an i386 difference fails and names the field.
"""
import pathlib
import re
import subprocess
import unittest

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
NTGLUE = (ROOT / "drivers/ntglue/src/lib.rs").read_text()
RAD1 = (ROOT / "drivers/rad1/src/lib.rs").read_text()
RESOURCES = (ROOT / "crates/rad1/src/resources.rs").read_text()

_probes = {}


def probe(arch):
    if arch not in _probes:
        r = subprocess.run([str(HERE / "probe-nt-offsets.sh"), arch], capture_output=True, text=True)
        if r.returncode == 2:
            raise unittest.SkipTest("no kits or clang here: " + r.stderr.strip())
        if r.returncode:
            raise AssertionError("probe %s failed:\n%s" % (arch, r.stderr))
        _probes[arch] = {k: int(v) for k, v in (line.split() for line in r.stdout.splitlines())}
    return _probes[arch]


def rust_const(text, name):
    m = re.search(r"^(?:pub )?const %s: (?:usize|u32) = (\d+);" % name, text, re.M)
    assert m, "no const " + name
    return int(m.group(1))


def device_description():
    """Field offsets and size of rad1's repr(C) DeviceDescription (u32, u8 and [u8; N] only)."""
    body = re.search(r"struct DeviceDescription \{(.*?)\n\}", RAD1, re.S).group(1)
    off, offsets = 0, {}
    for name, ty in re.findall(r"(\w+): ([^,]+),", body):
        m = re.fullmatch(r"\[u8; (\d+)\]", ty)
        size, align = (int(m.group(1)), 1) if m else ({"u32": (4, 4), "u8": (1, 1)}[ty])
        off = -(-off // align) * align
        offsets[name] = off
        off += size
    return offsets, -(-off // 4) * 4


def expected():
    """Probe name -> the value the Rust source uses."""
    want = {}
    for name in ("DRV_MAJOR_FUNCTION", "DEV_EXTENSION", "DEV_FLAGS", "IRP_SYSTEM_BUFFER", "IRP_STATUS",
                 "IRP_INFORMATION", "IRP_STACK", "SL_IN_LEN", "SL_CODE"):
        want[name] = rust_const(NTGLUE, name)
    for name in ("SL_LENGTH_READ", "SL_LENGTH_WRITE", "SL_LENGTH_IOCTL_OUT"):
        want[name] = rust_const(NTGLUE, "SL_LENGTH")
    for name in ("SL_CONTROL", "SL_FILE_OBJECT", "SL_SECURITY_CONTEXT", "SC_DESIRED_ACCESS"):
        want[name] = rust_const(RAD1, name)
    fields, size = device_description()
    assert re.search(r"size_of::<DeviceDescription>\(\) == (\d+)", RAD1).group(1) == str(size)
    want["DD_SIZE"] = size
    for rust, probe_name in (
        ("version", "VERSION"), ("master", "MASTER"), ("scatter_gather", "SCATTER_GATHER"),
        ("demand_mode", "DEMAND_MODE"), ("auto_initialize", "AUTO_INITIALIZE"), ("dma_32bit", "DMA_32_BIT"),
        ("ignore_count", "IGNORE_COUNT"), ("bus_number", "BUS_NUMBER"), ("dma_channel", "DMA_CHANNEL"),
        ("interface_type", "INTERFACE_TYPE"), ("dma_width", "DMA_WIDTH"), ("dma_speed", "DMA_SPEED"),
        ("maximum_length", "MAXIMUM_LENGTH"), ("dma_port", "DMA_PORT"),
    ):
        want["DD_" + probe_name] = fields[rust]
    # resources.rs indexes a CM_RESOURCE_LIST as u32 words
    word = lambda pat: int(re.search(pat, RESOURCES).group(1)) * 4
    want["CM_PARTIAL_COUNT"] = word(r"words\.get\((\d+)\)\?")
    want["CM_FIRST_DESCRIPTOR"] = word(r"words\.get\((\d+)\.\.\)")
    want["CM_DESCRIPTOR_SIZE"] = word(r"chunks_exact\((\d+)\)")
    want["CM_DESC_TYPE"] = 0
    want["CM_DESC_MEM_START"] = word(r"\.map\(\|d\| d\[(\d+)\]\)")
    want["CM_DESC_MEM_LENGTH"] = word(r"d\[(\d+)\] >= min_len")
    want["CM_TYPE_MEMORY"] = int(re.search(r"d\[0\] & 0xff == (\d+)", RESOURCES).group(1))
    return want


class ProbeNtOffsets(unittest.TestCase):
    def differences(self, arch):
        got = probe(arch)
        return ["%s: source %d, %s headers %d" % (k, v, arch, got[k]) for k, v in sorted(expected().items())
                if got[k] != v]

    def test_probe_ran_for_the_right_target(self):
        self.assertEqual((probe("mipsel")["ARCH_I386"], probe("i386")["ARCH_I386"]), (0, 1))

    def test_mipsel_matches_the_source(self):
        self.assertEqual(self.differences("mipsel"), [])

    def test_i386_matches_the_source(self):
        diff = self.differences("i386")
        self.assertEqual(diff, [], "i386 offsets differ from the MIPS constants:\n" + "\n".join(diff))


if __name__ == "__main__":
    unittest.main()
