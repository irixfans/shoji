"""A stage that can have several processors names its system node through Tree::add_system, so the identifier says `_mp` only for more than one.

devarc is a no_std binary with no host test harness, so this reads the sources: `python3 -m unittest test_system_id` in this directory."""
import pathlib
import re
import unittest

SRC = pathlib.Path(__file__).resolve().parent / "src"


def tree_fn(port):
    text = (SRC / f"{port}.rs").read_text()
    return text[text.index("fn build_tree("):]


class SystemId(unittest.TestCase):
    def test_the_boards_with_several_processors_name_their_system_with_the_count(self):
        for port, board in (("ip27", '"SGI-IP27"'), ("ip35", '"SGI-IP35"'), ("ip30", "ID_ROOT")):
            body = tree_fn(port)
            self.assertRegex(body, rf"add_system\({re.escape(board)}, cpus, ", port)
            self.assertRegex(body, r"add_cpus\(sys, cpus, ", port)
            self.assertNotRegex(body, r"t\.add\(None, SYSTEM", port)

    def test_the_one_processor_boards_keep_one_identifier(self):
        for port in ("ip22", "o2tree"):
            self.assertNotIn("add_system", (SRC / f"{port}.rs").read_text(), port)
            self.assertNotIn("cpu_count", (SRC / f"{port}.rs").read_text(), port)


if __name__ == "__main__":
    unittest.main()
