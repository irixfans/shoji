"""Run: python3 -m unittest test_overlay (from this directory)."""
import os
import struct
import tempfile
import unittest

import overlay


def elf(secs, o=">"):
    """A big-endian (o "<": little-endian) ELF64 with the given (name, addr, data) PROGBITS sections and nothing else."""
    names = b"\0" + b"".join(n.encode() + b"\0" for n, _, _ in secs) + b".shstrtab\0"
    body = b"".join(d for _, _, d in secs)
    hdr = 0x40
    data_off = hdr
    str_off = data_off + len(body)
    sh_off = (str_off + len(names) + 7) & ~7
    shs = [bytes(64)]
    pos, noff = data_off, 1
    for n, a, d in secs:
        shs.append(struct.pack(o + "IIQQQQIIQQ", noff, 1, 6, a, pos, len(d), 0, 0, 4, 0))
        pos += len(d)
        noff += len(n) + 1
    shs.append(struct.pack(o + "IIQQQQIIQQ", noff, 3, 0, 0, str_off, len(names), 0, 0, 1, 0))
    head = b"\x7fELF" + bytes([2, 2 if o == ">" else 1, 1]) + bytes(9) + struct.pack(o + "HHIQQQIHHHHHH", 2, 8, 1, 0, 0, sh_off, 0, 64, 0, 0, 64, len(shs), len(shs) - 1)
    return head + body + names + bytes(sh_off - str_off - len(names)) + b"".join(shs)


def elf32(secs):
    """A big-endian ELF32 with the given (name, addr, data) PROGBITS sections, as the 32-bit Indy PROM links."""
    names = b"\0" + b"".join(n.encode() + b"\0" for n, _, _ in secs) + b".shstrtab\0"
    body = b"".join(d for _, _, d in secs)
    hdr = 0x34
    str_off = hdr + len(body)
    sh_off = (str_off + len(names) + 3) & ~3
    shs = [bytes(40)]
    pos, noff = hdr, 1
    for n, a, d in secs:
        shs.append(struct.pack(">IIIIIIIIII", noff, 1, 6, a, pos, len(d), 0, 0, 4, 0))
        pos += len(d)
        noff += len(n) + 1
    shs.append(struct.pack(">IIIIIIIIII", noff, 3, 0, 0, str_off, len(names), 0, 0, 1, 0))
    head = b"\x7fELF" + bytes([1, 2, 1]) + bytes(9) + struct.pack(">HHIIIIIHHHHHH", 2, 8, 1, 0, 0, sh_off, 0, 0x34, 0, 0, 40, len(shs), len(shs) - 1)
    return head + body + names + bytes(sh_off - str_off - len(names)) + b"".join(shs)


class Fixture:
    """The overlay run shared by the profiles' tests."""
    profile = []

    def run_overlay(self, secs, stock=bytes([0xaa]) * 0x40, fns="0x10 0x10 fn_00010\n0x20 0x8 fn_00020\n"):
        with tempfile.TemporaryDirectory() as d:
            paths = [os.path.join(d, n) for n in ("stock", "elf", "fns", "out")]
            open(paths[0], "wb").write(stock)
            open(paths[1], "wb").write(elf(secs))
            open(paths[2], "w").write("# c\n" + fns)
            rc = overlay.main(["overlay", *self.profile, *paths])
            return rc, open(paths[3], "rb").read() if rc == 0 else None



class Ip24Profile(Fixture, unittest.TestCase):
    """The Indy and Indigo2 PROM: a 32-bit ELF, sections at the reset-vector alias, a 512 KiB flash and no sum."""
    profile = ["--profile", "ip24"]

    def run_elf32(self, secs, stock):
        with tempfile.TemporaryDirectory() as d:
            paths = [os.path.join(d, n) for n in ("stock", "elf", "fns", "out")]
            open(paths[0], "wb").write(stock)
            open(paths[1], "wb").write(elf32(secs))
            open(paths[2], "w").write("# c\n0x10 0x10 fn_00010\n0x20 0x8 fn_00020\n")
            rc = overlay.main(["overlay", *self.profile, *paths])
            return rc, open(paths[3], "rb").read() if rc == 0 else None

    def test_a_32_bit_function_lands_at_its_flash_offset_through_the_reset_alias(self):
        rc, out = self.run_elf32([(".text.fn_00010", 0xbfc00010, b"\x11" * 8)], bytes([0xaa]) * 0x40)
        self.assertEqual(rc, 0)
        self.assertEqual(out[0x10:0x20], b"\x11" * 8 + bytes(8))
        self.assertEqual(out[0x20:], bytes([0xaa]) * 0x20)

    def test_a_function_larger_than_sgis_is_refused(self):
        rc, _ = self.run_elf32([(".text.fn_00020", 0xbfc00020, b"\x22" * 12)], bytes([0xaa]) * 0x40)
        self.assertEqual(rc, 1)

    def test_a_function_at_the_wrong_address_is_refused(self):
        rc, _ = self.run_elf32([(".text.fn_00010", 0xbfc00014, b"\x22" * 8)], bytes([0xaa]) * 0x40)
        self.assertEqual(rc, 1)


class LittleEndianElf(unittest.TestCase):
    SECS = [(".text.fn_10", 0xC00000001FC00010, b"\x01\x02\x03\x04"), (".text.fn_20", 0xC00000001FC00020, b"\x05\x06")]

    def test_read_only_for_sizes(self):
        le = elf(self.SECS, "<")
        self.assertEqual(overlay.sections(le, any_order=True), overlay.sections(elf(self.SECS)))
        with self.assertRaises(SystemExit):
            overlay.sections(le)        # the overlay itself takes big-endian code only


class Overlay(Fixture, unittest.TestCase):
    def test_a_function_replaces_its_range_and_the_rest_of_the_range_is_cleared(self):
        rc, out = self.run_overlay([(".text.fn_00010", 0xc00000001fc00010, b"\x11" * 8)])
        self.assertEqual(rc, 0)
        self.assertEqual(out[0x10:0x20], b"\x11" * 8 + bytes(8))
        self.assertEqual(out[0x20:], bytes([0xaa]) * 0x20)

    def test_the_reset_alias_lands_at_the_same_flash_offset(self):
        rc, out = self.run_overlay([(".text.k1.fn_00020", 0xffffffffbfc00020, b"\x22" * 8)])
        self.assertEqual((rc, out[0x20:0x28]), (0, b"\x22" * 8))

    def test_an_overflow_function_sits_in_the_tail_behind_a_jump(self):
        stock = bytes([0xaa]) * 0xdddd0
        rc, out = self.run_overlay([(".text.ovf.fn_00020", 0xc00000001fcdde00, b"\x44" * 12)], stock)
        self.assertEqual(rc, 0)
        self.assertEqual(out[0xdddd0:0xdde00], b"\xff" * 0x30)
        self.assertEqual(out[0x20:0x24], struct.pack(">I", 2 << 26 | 0xfcdde00 >> 2))
        self.assertEqual(out[0x24:0x28], bytes(4))
        self.assertEqual(out[0xdde00:0xdde0c], b"\x44" * 12)

    def test_a_second_piece_is_written_with_no_jump_of_its_own(self):
        stock = bytes([0xaa]) * 0xdddd0
        rc, out = self.run_overlay([(".text.ovf.fn_00020", 0xc00000001fcdde00, b"\x44" * 12),
                                    (".text.ovf.fn_00020.post", 0xc00000001fc00030, b"\x55" * 8)], stock)
        self.assertEqual(rc, 0)
        self.assertEqual(out[0x20:0x24], struct.pack(">I", 2 << 26 | 0xfcdde00 >> 2))
        self.assertEqual(out[0x30:0x38], b"\x55" * 8)

    def test_a_second_piece_without_a_first_is_refused(self):
        rc, _ = self.run_overlay([(".text.ovf.fn_00020.post", 0xc00000001fc00030, b"\x55" * 8)])
        self.assertEqual(rc, 1)

    def test_a_function_that_does_not_fit_is_refused(self):
        rc, _ = self.run_overlay([(".text.fn_00020", 0xc00000001fc00020, b"\x33" * 12)])
        self.assertEqual(rc, 1)

    def test_a_function_at_the_wrong_address_is_refused(self):
        rc, _ = self.run_overlay([(".text.fn_00010", 0xc00000001fc00014, b"\x33" * 4)])
        self.assertEqual(rc, 1)

    def payload(self, zero_sum=True):
        """0xdd710 bytes whose first 0x400 sum to zero modulo 256 (or to one), as the PROM's checks expect."""
        stock = bytearray([0xAA]) * 0xDD710
        stock[0xDD700:0xDD710] = struct.pack(">QQ", 0xC00000001FC00400, 0xC00000001FC00000)
        stock[0x100] = (-(sum(stock[:0x400]) - 0xAA) + (0 if zero_sum else 1)) & 0xFF
        return bytes(stock)

    def test_the_byte_sum_stays_zero_through_an_unused_cleared_word(self):
        rc, out = self.run_overlay([(".text.fn_00010", 0xc00000001fc00010, b"\x11" * 8)], stock=self.payload())
        self.assertEqual(rc, 0)
        self.assertEqual(sum(out[:0x400]) & 0xFF, 0)
        self.assertEqual(out[0x10:0x18], b"\x11" * 8)
        self.assertEqual(out[0x18:0x1C], bytes(4))      # the cleared words after our code: the fix goes in the last
        self.assertNotEqual(out[0x1F], 0)

    def test_a_payload_that_does_not_sum_to_zero_is_left_alone(self):
        stock = self.payload(zero_sum=False)
        rc, out = self.run_overlay([(".text.fn_00010", 0xc00000001fc00010, b"\x11" * 8)], stock=stock)
        self.assertEqual(out[0x18:0x20], bytes(8))


class Ip35Profile(Fixture, unittest.TestCase):
    """The IP35 PROM image is 1.4 MB with a 16 MiB flash window and no sum of its own."""
    profile = ["--profile", "ip35"]

    def test_a_function_above_one_megabyte_keeps_its_offset(self):
        stock = bytes([0xaa]) * 0x1686a8
        rc, out = self.run_overlay([(".text.ovf.fn_00020", 0xc00000001fd68700, b"\x44" * 12)], stock)
        self.assertEqual(rc, 0)
        self.assertEqual(out[0x20:0x24], struct.pack(">I", 2 << 26 | 0xfd68700 >> 2))
        self.assertEqual(out[0x168700:0x16870c], b"\x44" * 12)

    def test_the_compiler_made_functions_sit_in_the_tail_where_the_link_put_them(self):
        stock = bytes([0xaa]) * 0x1686a8
        rc, out = self.run_overlay([(".text.helpers", 0xc00000001fd686c0, b"\x55" * 16)], stock)
        self.assertEqual((rc, out[0x1686c0:0x1686d0]), (0, b"\x55" * 16))
        rc, _ = self.run_overlay([(".text.helpers", 0xc00000001ffffffa, b"\x55" * 16)], stock)
        self.assertEqual(rc, 1)
        rc, _ = self.run_overlay([(".text.helpers", 0xc00000001fc10000, b"\x55" * 16)], stock)
        self.assertEqual(rc, 1)        # over SGI's own bytes

    def test_the_tail_ends_at_the_boot_windows_end(self):
        stock = bytes([0xaa]) * 0x1686a8
        rc, _ = self.run_overlay([(".text.ovf.fn_00020", 0xc00000001ffffffa, b"\x44" * 12)], stock)
        self.assertEqual(rc, 1)

    def payload(self, zero_sum=True):
        """0x1686a8 bytes of 0xaa with the zero padding at 0xfc-0xff, summing to zero modulo 256 (or to one)."""
        stock = bytearray([0xAA]) * 0x1686a8
        stock[0xFC:0x100] = bytes(4)
        stock[0x100] = (-(sum(stock) - 0xAA) + (0 if zero_sum else 1)) & 0xFF
        return bytes(stock)

    def test_the_byte_sum_of_the_whole_payload_stays_zero_through_the_padding_byte_at_0xff(self):
        rc, out = self.run_overlay([(".text.fn_00010", 0xc00000001fc00010, b"\x11" * 16)], stock=self.payload())
        self.assertEqual(rc, 0)
        self.assertEqual(sum(out) & 0xFF, 0)
        self.assertNotEqual(out[0xFF], 0)
        self.assertEqual(out[0xFC:0xFF], bytes(3))

    def test_a_payload_that_does_not_sum_to_zero_is_left_alone(self):
        rc, out = self.run_overlay([(".text.fn_00010", 0xc00000001fc00010, b"\x11" * 8)], stock=self.payload(zero_sum=False))
        self.assertEqual(out[0xFF], 0)

    def test_a_rebuilt_zero_pad_over_0xff_still_holds_the_checksum_byte(self):
        pad = "0xb0 0x50 fn_000b0\n"
        rc, out = self.run_overlay([(".text.fn_000b0", 0xc00000001fc000b0, bytes(80))], stock=self.payload(), fns=pad)
        self.assertEqual(rc, 0)
        self.assertEqual(sum(out) & 0xFF, 0)

    def test_code_over_0xff_is_refused(self):
        pad = "0xb0 0x50 fn_000b0\n"
        with self.assertRaises(SystemExit):
            self.run_overlay([(".text.fn_000b0", 0xc00000001fc000b0, b"\x11" * 80)], stock=self.payload(), fns=pad)


class Ip30Profile(Fixture, unittest.TestCase):
    """The Octane PROM runs from the cached alias 0x9fc00000 and sums nothing; its 1 MiB flash is the model's."""
    profile = ["--profile", "ip30"]

    def test_a_function_at_the_cached_alias_replaces_the_function_at_its_offset(self):
        rc, out = self.run_overlay([(".text.fn_00010", 0xffffffff9fc00010, b"\x11" * 8)], stock=bytes([0xaa]) * 0xd6ad0)
        self.assertEqual(rc, 0)
        self.assertEqual(out[0x10:0x18], b"\x11" * 8)
        self.assertEqual(out[0x18:0x20], bytes(8))

    def test_the_tail_ends_at_the_flash_end(self):
        stock = bytes([0xaa]) * 0xd6ad0
        rc, _ = self.run_overlay([(".text.ovf.fn_00020", 0xffffffff9fcffffa, b"\x44" * 12)], stock)
        self.assertEqual(rc, 1)


class Io6Profile(Fixture, unittest.TestCase):
    """The base I/O PROM's image loads at 0xc000000011c00000 with file offsets from there; it has no sum, and room for a function that does not fit only past its bss."""
    profile = ["--profile", "io6"]

    def test_a_function_is_replaced_at_its_offset_from_the_load_address(self):
        rc, out = self.run_overlay([(".text.fn_00010", 0xc000000011c00010, b"\x11" * 8)])
        self.assertEqual(rc, 0)
        self.assertEqual(out[0x10:0x18], b"\x11" * 8)
        self.assertEqual(out[0x18:0x20], bytes(8))

    def test_a_function_at_the_flash_alias_is_not_in_this_image(self):
        rc, _ = self.run_overlay([(".text.fn_00010", 0xc00000001fc00010, b"\x11" * 8)])
        self.assertEqual(rc, 1)

    def test_an_overflow_function_sits_past_the_bss_behind_a_jump_and_the_gap_reads_as_the_bss_does(self):
        rc, out = self.run_overlay([(".text.ovf.fn_00020", 0xc000000011f5d000, b"\x44" * 12)])
        self.assertEqual(rc, 0)
        self.assertEqual(out[0x20:0x24], struct.pack(">I", 2 << 26 | 0x1f5d000 >> 2))
        self.assertEqual(out[0x24:0x28], bytes(4))
        self.assertEqual(out[0x40:0x35d000], bytes(0x35d000 - 0x40))
        self.assertEqual(out[0x35d000:0x35d00c], b"\x44" * 12)

    def test_an_overflow_function_past_the_window_is_refused(self):
        rc, _ = self.run_overlay([(".text.ovf.fn_00020", 0xc000000011ffffff, b"\x44" * 12)])
        self.assertEqual(rc, 1)


class Ip35BaseioProfile(Fixture, unittest.TestCase):
    """The IP35 base I/O monitor loads at 0xc000000013000000 with file offsets from there; like io6's it has no tail and no sum."""
    profile = ["--profile", "ip35baseio"]

    def test_a_function_is_replaced_at_its_offset_from_the_load_address(self):
        rc, out = self.run_overlay([(".text.fn_00010", 0xc000000013000010, b"\x11" * 8)])
        self.assertEqual(rc, 0)
        self.assertEqual(out[0x10:0x18], b"\x11" * 8)
        self.assertEqual(out[0x18:0x20], bytes(8))

    def test_a_function_at_the_other_monitors_load_address_is_not_in_this_image(self):
        rc, _ = self.run_overlay([(".text.fn_00010", 0xc000000011c00010, b"\x11" * 8)])
        self.assertEqual(rc, 1)


if __name__ == "__main__":
    unittest.main()
