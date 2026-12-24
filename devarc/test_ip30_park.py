"""Host test for the Octane stage's parked processor: `python3 -m unittest test_ip30_park` in this directory.

Runs the reset section of src/ip30.rs (its `global_asm!` text, from `_start` to the `jr $9` that leaves the park loop) in the
interpreter of test_ip27_park.py: which restart block the second processor takes, that it never reaches the bank-descriptor
write the boot processor makes once, and that a READY written before a restart's .bss clear is written again. HEART's processor
ID register is read as a little-endian processor reads it (byte-reversed).

Also checks the tree's two IOC3 serial nodes against crates/ioc3, as source text: the stage is not a host crate."""
import pathlib
import re
import unittest

import test_ip27_park as base

SRC = pathlib.Path(__file__).resolve().parent / "src" / "ip30.rs"
PRID = 0xAFF50000
CONFIG_RESET = 0x6C192603


def program(src=SRC):
    text = src.read_text()
    body = text[text.index("global_asm!(") :]
    lines = []
    chained = False  # the PROM-chained entry is a different reset path, not the one under test
    for s in re.findall(r'"((?:[^"\\]|\\.)*)"', body):
        s = s.replace("{status}", "0x2040").replace("{prid_hi}", "0xaff5").strip()
        if s.startswith(".if {chain}"):
            chained = True
        elif s == ".else":
            chained = False
        if chained or s.startswith((".if", ".else", ".endif")):
            continue
        if not s.startswith((".set", ".section", ".globl")):
            lines.append(s)
        if s.startswith("jr $9") and "secondary:" in lines:
            lines.append("nop")
            break
    # what follows boot_processor is the boot processor's own work: the interpreter stops there
    cut = lines.index("bnez $24, secondary") + 2
    end = lines.index("secondary:")
    lines[cut:end] = ["lui $29, 0xa006"]
    code, labels = [], {}
    for ln in lines:
        m = re.match(r"^(\d+|\w+):\s*(.*)$", ln)
        if m:
            labels.setdefault(m.group(1), []).append(len(code))
            ln = m.group(2)
        if ln:
            code.append(ln)
    return code, labels


class Cpu(base.Cpu):
    """One processor, with CP0 Config as QEMU's R10000 and R12000 reset it (K0 = 3)."""

    def __init__(self, number, mem, events=(), src=SRC):
        self.code, self.labels = program(src)
        self.hub, self.mem, self.events = {PRID: base.swap(number)}, mem, list(events)
        self.r = [0] * 32
        self.steps = 0
        self.config = CONFIG_RESET

    def exec(self, op, a):
        if op in ("mfc0", "mtc0") and a[1] == "$16":
            if op == "mfc0":
                self.r[base.reg(a[0])] = self.config
            else:
                self.config = self.r[base.reg(a[0])] & 0xFFFFFFFF
            return
        super().exec(op, a)


class Park(unittest.TestCase):
    def test_the_boot_processor_goes_on_to_the_stage(self):
        mem = {}
        base.spb(mem, 2)
        self.assertEqual(Cpu(0, mem).run(), "boot")
        self.assertEqual(base.ready_block(mem, 2), [], "it marks no block ready")

    def test_the_second_processor_takes_block_1_and_never_reaches_the_boot_path(self):
        mem = {}
        base.spb(mem, 2)
        start = lambda m: m.__setitem__(base.BLOCKS + 64 + 28, m[base.BLOCKS + 64 + 28] | 0x100)
        cpu = Cpu(1, mem, [(3000, start)])
        self.assertEqual(cpu.run(), "released")
        self.assertEqual(base.ready_block(mem, 2), [1])

    def test_a_processor_waits_while_the_boot_processor_has_built_no_blocks(self):
        mem = {}
        self.assertEqual(Cpu(1, mem).run(limit=500), "timeout")
        self.assertEqual(mem, {}, "it writes nothing")

    def test_a_ready_set_before_the_restart_clears_the_blocks_is_set_again(self):
        blocks, mem = 2, {}
        base.spb(mem, blocks)

        def clear(m):
            for i in range(blocks):
                for w in range(16):
                    m[base.BLOCKS + 64 * i + 4 * w] = 0

        def rebuild(m):
            fresh = {}
            base.spb(fresh, blocks)
            m.update({k: v for k, v in fresh.items() if k >= base.BLOCKS})

        def hal(m):
            if base.ready_block(m, blocks):
                m[base.BLOCKS + 64 + 28] |= 0x100

        cpu = Cpu(1, mem, [(200, clear), (400, rebuild)] + [(n, hal) for n in range(1000, 4000, 7)])
        self.assertEqual(cpu.run(), "released")
        self.assertEqual(base.ready_block(mem, blocks), [1])


PROM = SRC.parents[2] / "ip30" / "prom" / "src" / "le.rs"


class KernelCacheAlgorithm(unittest.TestCase):
    """NT puts Config.K0 in every PTE it builds, so each processor leaves the reset path with the coherent algorithm of the Origins."""

    def test_both_processors_of_both_reset_paths_hand_over_coherent(self):
        hal = (SRC.parents[2] / "ip27" / "hal" / "src" / "cache.rs").read_text()
        origin = int(re.search(r"pte_cache: (\d) << 3 \}", hal).group(1)) << 3
        for src in (SRC, PROM):
            for number in (0, 1):
                with self.subTest(source=src.name, processor=number):
                    mem = {}
                    base.spb(mem, 2)
                    start = lambda m: m.__setitem__(base.BLOCKS + 64 + 28, m[base.BLOCKS + 64 + 28] | 0x100)
                    cpu = Cpu(number, mem, [(3000, start)], src)
                    self.assertEqual(cpu.run(), "released" if number else "boot")
                    self.assertEqual((cpu.config & 7) << 3, origin, "the PTE cache field")
                    self.assertEqual(cpu.config >> 3, CONFIG_RESET >> 3, "the rest of Config is as it was")


IOC3 = pathlib.Path(__file__).resolve().parent.parent / "crates" / "ioc3" / "src" / "lib.rs"


def const(text, name):
    return int(re.search(rf"const {name}: u\d+ = ([0-9a-fx_]+);", text).group(1).replace("_", ""), 0)


class SerialNodes(unittest.TestCase):
    """What `ioc3ser` compares and claims is the IOC3's BAR0 plus the port's offset, so the tree must say exactly that."""

    src = SRC.read_text()

    def test_the_offsets_and_length_are_the_ioc3_crates(self):
        chip = IOC3.read_text()
        self.assertEqual(const(self.src, "UART_A_OFF"), const(chip, "UART_A"))
        self.assertEqual(const(self.src, "UART_B_OFF"), const(chip, "UART_B"))
        self.assertEqual(const(self.src, "UART_LEN"), const(chip, "PORT_LEN"))

    def test_the_bar_in_the_nodes_is_the_one_the_stage_programs(self):
        bar = const(self.src, "IOC3_BAR")
        self.assertIn("bridge32(cfg(IOC3_DEV, 0x10), IOC3_BAR);", self.src)
        self.assertEqual(bar >> 20, 0x100, "the device window the stage sets (0x1100) serves this megabyte")
        self.assertIn("0x1100", self.src)

    def test_both_ports_are_listed_by_bar_relative_address_and_only_a_is_the_console(self):
        loop = re.search(r"for \(key, off, flags\) in \[(.*?)\] \{(.*?)\n    \}", self.src, re.S)
        self.assertIsNotNone(loop, "one loop lists the serial nodes")
        ports = re.findall(r"\((\d), (UART_[AB]_OFF), ([^)]*)\)", loop.group(1))
        self.assertEqual([(k, o) for k, o, _ in ports], [("0", "UART_A_OFF"), ("1", "UART_B_OFF")])
        self.assertIn("CONSOLE_IN | CONSOLE_OUT", ports[0][2])
        self.assertNotIn("CONSOLE", ports[1][2])
        self.assertIn("[IOC3_BAR + off, 0, UART_LEN]", loop.group(2), "not a KSEG1 address")
        self.assertIn("SERIAL_CONTROLLER", loop.group(2))


class SetupFromTheCd(unittest.TestCase):
    """A disk with no NT system boots Setup from the CD, as the other stages do: without it the Octane's Setup checks stop at "nothing to boot"."""

    def test_the_stage_falls_back_to_setup_after_derive_boot(self):
        text = SRC.read_text()
        self.assertRegex(text, r"if st\.derive_boot\(fw::plat\(\), STORE\.m\(\)\) \{[^}]*\} else if fw::start_setup\(STORE\.m\(\), ci, co\) \{")


class NvramFormat(unittest.TestCase):
    """A blank NVRAM would make the HAL refuse Setup's AUTOLOAD write (EIO) and Setup stop at "cannot add a selection"."""

    def test_a_store_the_prom_would_reject_is_formatted_before_the_variables_are_read(self):
        text = SRC.read_text()
        self.assertRegex(text, r"if !STORE\.m\(\)\.nvram\.valid\(\) \{\s*STORE\.m\(\)\.nvram\.format\(\);[^}]*\}\s*let env = STORE\.m\(\)\.read\(")

    def test_the_checksum_is_written_after_every_data_byte(self):
        body = SRC.read_text().split("fn format(&mut self)")[1].split("\n    }\n")[0]
        self.assertLess(body.index("for off in 2..DS_EXT_FROM"), body.index("for off in DS_EXT_FROM.."))
        self.assertLess(body.index("for off in DS_EXT_FROM.."), body.index("img[1]"))


if __name__ == "__main__":
    unittest.main()
