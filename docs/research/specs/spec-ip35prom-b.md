# IP35 CPU PROM 6.210, work package b: leaf routines of the first slice

Written from the shipped 6.210 payload (segment sha256 `55492438...`) and the first-slice stock trace. Grades and addresses as in
[package a](spec-ip35prom-a.md). "Node window" is `0x9200000000000000` plus the register offset. Each routine here is a leaf that the stock run
executes between reset and the first console line.

| Address | Behaviour | Grade |
|---|---|---|
| 0x03a2c | `(value)`: moves `value` to floating-point register 3 (`dmtc1`) | established |
| 0x03a38 | returns floating-point register 3 | established |
| 0x03a70 | returns bit 16 of floating-point register 0 | established |
| 0x03a80 | `(value)`: moves `value` to floating-point register 4 | established |
| 0x040e0 | `(count)`: loops, decrementing `count`, until it is zero; two instructions a pass. The callers use it as a calibrated pause | established |
| 0x066dc | stores zero to the local block's scratch register 3 (node window `+0x1608018`) | established; observed (a store of 0 to `0x20001608018` in every processor's early start) |
| 0x0b4d8 | `(node, rec)`: copies the doublewords at `node + 0x400220` and `node + 0x400228` to `rec + 184` and `rec + 192` | established |
| 0x0fa38 | `(rec)`: clears bit 1 of the word at `rec + 732` | established |
| 0x128f4 | `(table, index, value)`: stores `value` as a doubleword at `*table + 4 * index` | established |
| 0x6b530 | returns the processor interface's CPU number register (node window `+0x1000020`): 0 for the first slice, 2 observed for the second | established; observed |
| 0x6b890 | `(value)`: moves `value` to coprocessor 0 register 17 (LLAddr) | established |

Which floating-point registers hold what, and why LLAddr is written, is not read here: the first-slice code that calls these only moves values. The rebuild
([pk_b.rs](../../../ip35/prom/src/pk_b.rs)) writes the register moves, the counted loop and the two address-building routines as SGI's own instructions (the
Rust compiler's code for them is longer than the function or changes the loop's length) and the three small stores in Rust (`0x0fa38`'s assembles to SGI's bytes).

The differential harness (`tools/ip27prom-diff/scenarios_ip35.py`, 62 scenarios of this package) compares SGI's bytes and the rebuild's on each; 58 of them are of functions
whose bytes equal SGI's, so they show only that the scenario reaches its path.
