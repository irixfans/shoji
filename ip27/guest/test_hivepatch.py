import struct
import unittest

import hivepatch


def cell(body):
    body += b"\0" * (-(len(body) + 4) % 8)
    return struct.pack("<i", -(len(body) + 4)) + body


def nk(name, subkeys=0, list_off=0xFFFFFFFF, nvals=0, vals_off=0xFFFFFFFF):
    b = struct.pack("<2sH8s4sI", b"nk", 0x20, b"", b"", 0xFFFFFFFF)
    b += struct.pack("<13I", subkeys, 0, list_off, 0xFFFFFFFF, nvals, vals_off, 0, 0, 0, 0, 0, 0, 0)
    return cell(b + struct.pack("<HH", len(name), 0) + name)


def hive(size=4, kind=4):
    """A root with one key, Svc, holding Start = 2: root, its lf list, Svc, its value list, the vk."""
    vk = cell(struct.pack("<2sHIII", b"vk", 5, 0x80000000 | size, 2, kind) + struct.pack("<HH", 1, 0) + b"Start")
    offs, pos = [], 0x20
    cells = [nk(b"ROOT"), cell(b"lf\1\0\0\0\0\0\0\0\0\0"), nk(b"Svc"), cell(b"\0\0\0\0"), vk]
    for c in cells:
        offs.append(pos)
        pos += len(c)
    cells[0] = nk(b"ROOT", 1, offs[1])
    cells[1] = cell(struct.pack("<2sHII", b"lf", 1, offs[2], 0))
    cells[2] = nk(b"Svc", 0, 0xFFFFFFFF, 1, offs[3])
    cells[3] = cell(struct.pack("<I", offs[4]))
    body = b"hbin" + struct.pack("<II", 0, 0x1000) + b"\0" * 20 + b"".join(cells)
    body += struct.pack("<i", 0x1000 - len(body)) + b"\0" * (0x1000 - len(body) - 4)
    head = bytearray(0x1000)
    head[0:4] = b"regf"
    struct.pack_into("<I", head, 0x24, offs[0])
    struct.pack_into("<I", head, 0x28, 0x1000)
    return bytearray(head) + body


class SetDword(unittest.TestCase):
    def test_changes_only_the_value_bytes(self):
        d, before = hive(), bytes(hive())
        hivepatch.set_dword(d, "\\Svc", "start", 4)
        diff = [i for i in range(len(d)) if d[i] != before[i]]
        self.assertEqual(len(diff), 1)
        self.assertEqual(d[diff[0]], 4)

    def test_missing_names_raise(self):
        with self.assertRaises(KeyError):
            hivepatch.set_dword(hive(), "Nope", "Start", 4)
        with self.assertRaises(KeyError):
            hivepatch.set_dword(hive(), "Svc", "Type", 4)


class SetBinary(unittest.TestCase):
    def test_changes_only_the_value_bytes(self):
        d, before = hive(2, 3), bytes(hive(2, 3))
        hivepatch.set_binary(d, "\\Svc", "start", b"\0\0")
        diff = [i for i in range(len(d)) if d[i] != before[i]]
        self.assertEqual(len(diff), 1)
        self.assertEqual(d[diff[0]], 0)

    def test_other_shapes_raise(self):
        for size, kind in ((2, 4), (4, 3)):
            with self.assertRaises(ValueError):
                hivepatch.set_binary(hive(size, kind), "Svc", "Start", b"\0\0")
        with self.assertRaises(ValueError):
            hivepatch.set_binary(hive(2, 3), "Svc", "Start", b"\0\0\0")


class LhToLf(unittest.TestCase):
    def test_a_hash_leaf_becomes_a_leaf_keyed_by_the_name(self):
        d = hive()
        at = bytes(d).index(b"lf\1\0")
        d[at:at + 2], d[at + 8:at + 12] = b"lh", b"\xde\xad\xbe\xef"
        hivepatch.lh_to_lf(d)
        self.assertEqual(bytes(d[at:at + 12]), b"lf\1\0" + struct.pack("<I", struct.unpack_from("<I", hive(), at + 4)[0]) + b"Svc\0")


if __name__ == "__main__":
    unittest.main()
