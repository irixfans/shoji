"""Run: python3 -m unittest test_vector_read_cells (from this directory).

A callee that fills a cell through `wr64`, `wr16` or the like leaves SGI's byte order in it, which is the reverse of the little-endian
build's; the caller must read it back through `rd64`/`rd16`.

`discover_hub` passes cells to `hub_block_read_local`, which fills them through `wr64`, so they hold SGI's order. A plain volatile
load of one sees the register byte-reversed on the little-endian build: the neighbour Hub's NIC and its version, slot and module
(NI scratch register 1) came out reversed, so a two-node boot printed a PROM version mismatch. The function must read them with `rd64`.

The main routine passes `F_NIC` to `read_module_ident`, which fills it through `wr64`; it must read the cell back with `rd64` before
it uses it. Read plain, every node's NIC came out byte-reversed, lost its letter and node digit to the 48-bit mask, and two nodes
shared one, so the second node was taken for the first and discovery found one object.

`wait_link_partner` hands `reg` to `vector_read_register`, which fills it in SGI's order. Read plain, bit 53 of the neighbour's
NI scratch register 1 was a different bit and the barrier tag compared byte-reversed: the PROM warned of a barrier mismatch.

`l1_exchange` reads the record's node number, an SGI-order halfword, to address the controller's I2C bus. Read plain it was 0x100 for
node 1, the PROM read the Hub of a node that does not exist, and node 1 took an exception (node 0 reads 0 either way).

The same mistake sat in more callers of the same callees: each read back a cell the callee had filled in SGI's order with a plain
load. `SITES` lists the functions and the plain read each must no longer make."""
import re
import unittest
from pathlib import Path

SRC = Path(__file__).resolve().parent.parent / "src" / "router.rs"


def body(name):
    text = SRC.read_text()
    start = text.index(f"pub unsafe extern \"C\" fn {name}(")
    return text[start:text.index("\n}\n", start)]


def fn_body(path, name):
    text = (SRC.parent / path).read_text()
    start = re.search(rf"fn {name}\(", text).start()
    return text[start:text.index("\n}\n", start)]


# (file, function, a plain read of a cell its callee filled in SGI's order)
SITES = [
    ("router.rs", "read_code", r"\(r, v\)"),
    ("monitor.rs", "read_code", r"\(r, v\)"),
    ("router.rs", "router_vector_write_poll", r"\bp\.(?:read|write)_volatile\("),
    ("router.rs", "set_router_port_leds", r"\bs\.read_volatile\("),
    ("router.rs", "fence_router_ports", r"\bw\.(?:read|write_volatile)\("),
    ("router.rs", "discover_hub", r"\*const i32\)\.read_volatile"),
    ("router.rs", "discover_router", r"\b(?:idp|regp)\.read_volatile\("),
    ("router.rs", "cache_router_nic", r"\bnic\.assume_init_read\("),
    ("router.rs", "set_chip_id_field", r"\bs\.assume_init_read\("),
    ("router.rs", "has_several_meta_ports", r"\bmask\.assume_init_read\("),
    ("router.rs", "identify_neighbour", r"\bchip\.assume_init_read\("),
    ("nic.rs", "read_router_nic_impl", r"\bkind\.assume_init\(|\*out"),
    ("nic.rs", "show_module_nic", r"\bv\.assume_init\("),
    ("nic.rs", "router_nic_command", r"\bv\.assume_init\("),
    ("nic.rs", "nic_command", r"\bv\.assume_init\("),
    ("nic.rs", "read_serial", r"read_volatile\(&crc\)"),
    ("monitor.rs", "vector_read_command", r"read_volatile\(&t\[0\]\)"),
    ("monitor.rs", "cpu_disable_command", r"read_volatile\(&state\)"),
    ("monitor.rs", "module_command", r"sx32\(w\)"),
    ("monitor.rs", "describe_io_address", r"\blist\.assume_init\("),
    ("environment.rs", "unset_prom_variable", r"read_volatile\(&st\)"),
    ("environment.rs", "set_prom_variable", r"read_volatile\(&st\)"),
    ("environment.rs", "clear_all_prom_logs", r"read_volatile\(&st\)"),
    ("environment.rs", "clear_prom_log", r"read_volatile\(&st\)"),
    ("diag.rs", "router_link_vector_body", r"read_volatile\(addr_of!\(out\)\)"),
    ("diag.rs", "hub_link_vector_diag", r"read_volatile\(addr_of!\(out\)\)"),
    ("diag.rs", "router_send_data_error_test", r"read_volatile\(addr_of!\(out\)\)"),
    ("diag.rs", "hub_send_data_error_test", r"read_volatile\(addr_of!\((?:kind|word)\)\)"),
    ("diag.rs", "wait_scan_ready", r"read_volatile\(status\.as_ptr\(\)\)"),
    ("diag.rs", "read_scan_chain", r"(?:read|write)_volatile\(io(?:\.add\(\d\))?"),
    ("unknown.rs", "nic_transfer_remote", r"read_volatile\(&word\)"),
    ("unknown.rs", "update_hub_nasids", r"read_volatile\(word\.as_ptr\(\)"),
    ("unknown.rs", "queue_string_pushes", r"read_volatile\(word\.as_ptr\(\)\)"),
    ("memory.rs", "file_memory_shape", r"read_volatile\(p"),
    ("memory.rs", "probe_bank_class", r"\bflag\.(?:read|write)_volatile\("),
    ("xtalk.rs", "probe_bridge_console", r"read_volatile\(\(?pair"),
    ("xtalk.rs", "xtalk_probe_widget", r"\ba as i16|\bb as i32"),
]


class VectorReadCells(unittest.TestCase):
    def test_callers_read_filled_cells_in_sgis_order(self):
        for path, name, plain in SITES:
            with self.subTest(f"{path} {name}"):
                self.assertIsNone(re.search(plain, fn_body(path, name)))

    def test_set_handler_old_handler_is_read_in_sgis_order(self):
        # fn_5aee4 stores the old handler through `sd`, which the little-endian build reverses.
        plain = re.compile(r"set_handler_plain\((?:core::ptr::)?read_volatile\(|set_handler_plain\(\w+\.assume_init\(|"
                           r"set_handler_plain\(\(\*nf\)\.saved\)|set_handler_plain\(saved\)")
        for f in sorted(SRC.parent.glob("*.rs")):
            with self.subTest(f.name):
                self.assertEqual(plain.findall(f.read_text()), [])

    def test_routing_table_programming_reads_back_the_register_cell(self):
        text = fn_body("router.rs", "program_routing_tables_along_path")
        self.assertEqual(text.count("st = rd64(sp);"), 3)

    def test_hub_clock_ratio_reads_back_the_register_cells(self):
        text = fn_body("hub.rs", "check_hub_clock_ratio")
        for cell in ("word", "readback"):
            self.assertIn(f"{cell} = rd64(&raw mut {cell} as u64);", text)

    def test_main_reads_the_memory_status_cell_through_rd16(self):
        self.assertNotIn("ld16!(F_STATUS)", (SRC.parent / "boot.rs").read_text())

    def test_discover_hub_reads_its_out_cells_through_rd64(self):
        plain = re.findall(r"\b(?:bp|cp)\.read_volatile\(\)", body("discover_hub"))
        self.assertEqual(plain, [])

    def test_main_reads_the_nic_cell_back_through_rd64(self):
        text = (SRC.parent / "boot.rs").read_text()
        call = text.index("names::read_module_ident, nasid, 0, fr!(F_NIC)")
        after = text[call:text.index("let v = ld64!(F_NIC);", call)]
        self.assertIn("st64!(F_NIC, rd64(fr!(F_NIC)));", after)

    def test_wait_link_partner_reads_the_link_register_cell_through_rd64(self):
        text = body("wait_link_partner")
        read = text.index("vector_read_register(blk, idx")
        self.assertIn("reg = rd64(&raw mut reg as u64);", text[read:text.index("let up = ", read)])

    def test_l1_exchange_reads_the_node_number_in_sgis_order(self):
        text = (SRC.parent / "l1.rs").read_text()
        exchange = text[text.index("fn l1_exchange("):]
        exchange = exchange[:exchange.index("\n}\n")]
        self.assertNotIn("read_volatile(rec as *const i16)", exchange)


if __name__ == "__main__":
    unittest.main()
