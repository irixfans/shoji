"""Package ip27-monitor-h8: the POD monitor loop (0x3866c) rebuilt in Rust; these add the branches package h7's scenarios leave out."""
from fuzz import FZ
from scenarios_ip27_monitor_h7 import BANG, be, scenario

BASE = FZ + 0x2000               # a register list the parser hands back through the record's last word


def set_base(m, a):
    """0x37e54: on its first call stores a list base into the record's last word, which the next prompt and parse use."""
    rec = int.from_bytes(m.model.read(a[0] + 8, 8), "big")
    if not int.from_bytes(m.model.read(rec + 32, 8), "big"):
        m.model.write(rec + 32, be(BASE))
    return 0


H8 = dict(prefix="ip27_monitor_h8")
scenario("list_base_from_parser", (3, 0x20, 0x55AA, 0x77), [b"a", b"b"], parse=set_base, note="a list base the parser leaves in the record: the prompt shows it and the next parse starts from it", **H8)
scenario("code_0xf7", (3, 0xF7, 0x55AA, 0x77), [b"a"], note="the lowest code of the exception range prints the register line", **H8)
scenario("code_0xfe", (3, 0xFE, 0x55AA, 0x77), [b"a"], errors=2, note="the code above the exception range is ordinary", **H8)
scenario("substitute_too_long", (3, 0x20, 0x55AA, 0x77), [b"a" * 150, b"^a^" + b"b" * 60], note="^old^new whose result would not fit in 192 bytes changes nothing", **H8)
scenario("repeat_into_full_line", (3, 0x20, 0x55AA, 0x77), [b"", b"x", lambda m: b"y" * 189 + BANG(m)], note="an empty first line, then a repeat that fits exactly", **H8)
