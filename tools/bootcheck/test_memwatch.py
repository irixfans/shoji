import importlib.machinery
import importlib.util
import pathlib
import unittest

HERE = pathlib.Path(__file__).resolve().parent
loader = importlib.machinery.SourceFileLoader("memwatch", str(HERE / "memwatch"))
mw = importlib.util.module_from_spec(importlib.util.spec_from_loader("memwatch", loader))
loader.exec_module(mw)


class Memwatch(unittest.TestCase):
    def test_a_kseg1_address_is_sign_extended_and_has_every_alias_of_its_physical_word(self):
        self.assertEqual(mw.sext(0xA00090C8), 0xFFFFFFFFA00090C8)
        al = mw.aliases(0xA00090C8)
        self.assertIn(0xFFFFFFFF800090C8, al)
        self.assertIn(0xFFFFFFFFA00090C8, al)
        self.assertIn(0x90000000000090C8, al)
        self.assertEqual(len(set(al)), len(al))

    def test_the_stop_reply_names_the_thread_the_stub_stopped(self):
        self.assertEqual(mw.thread_of("T05thread:03;watch:ffffffffa00090c8;"), "03")
        self.assertEqual(mw.thread_of("T05core:01;"), "2")

    def test_registers_are_read_in_whichever_order_puts_the_pc_in_kernel_space(self):
        pc = 0xFFFFFFFFA041198C
        for order in ("big", "little"):
            raw = b"".join((pc if i == 37 else 0).to_bytes(8, order) for i in range(38))
            self.assertEqual(mw.reg_values(raw.hex())[37], pc)

    def test_a_packet_carries_the_modulo_256_checksum(self):
        self.assertEqual(mw.checksum(b"c"), b"63")


if __name__ == "__main__":
    unittest.main()
