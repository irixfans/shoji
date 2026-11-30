# IP35 CPU PROM 6.210, work package new-06: coprocessor 0 write routines at 0x3dd0 to 0x3e68

Written from the shipped 6.210 payload (segment sha256 `55492438...`) and the executed-block lists of slices 1 to 4 (`ip35/prom/executed.d`). Grades as in
[package a](spec-ip35prom-a.md): established (the instructions were read), observed (the stock run executed the routine on the model), inferred.

The range holds 20 routines of two instructions each, 8 bytes apart, one per coprocessor 0 register: 8 to 24 and 25 to 27. The first 17 (`0x3dd0` to
`0x3e50`) were rebuilt earlier as part of [package x05](spec-ip35prom-x05.md), which describes them and holds their scenarios; this package moves them
into the CPU subsystem module and adds the last three.

Every routine is the same: `(unused, value)`. It returns, and `value` (the second argument register, `$a1`) is written as a doubleword (`dmtc0`, select 0)
to coprocessor 0 register N in the delay slot of the return. The first argument is not read. Nothing else is touched: no result, no memory, no device.
Established for all 20; the register numbers are the `rd` fields of the instruction words (`0x40a5xx00`, the number in bits 15 to 11).

| Address | Register N | Name in the R10000 numbering (inferred) | Rust name |
|---|---|---|---|
| 0x03dd0 to 0x03e50 | 8 to 24 | as in package x05 | `unknown_03dd0` to `unknown_03e50` (the names `subsystems.tsv` gives) |
| 0x03e58 | 25 | PerfCnt, select 0 | `write_perfcnt` |
| 0x03e60 | 26 | ECC | `write_ecc` |
| 0x03e68 | 27 | CacheErr | `write_cacheerr` |

The three new routines are the entries 25 to 27 of the write table at `0x3d90` that the dispatcher at `0x3d68` ([package x04](spec-ip35prom-x04.md)) jumps
into, and each is a call target of its own. None is in the executed lists of slices 1 to 4, so no caller is read and what the PROM writes through them is
unknown. The read side of the same registers is `0x3d30` to `0x3d40` (package x04).

**Rebuild.** [cpu.rs](../../../ip35/prom/src/cpu.rs) writes all 20 from one macro, each with the export name `rb_fn_<offset>` and the section
`.text.fn_<offset>`. They stay assembly because Rust cannot write coprocessor 0: the macro emits `jr $ra` then `dmtc0 $a1, $N`, which assembles to the
shipped bytes and retires the shipped two instructions. The overlay's output for the same payload is byte-identical (`cmp`) before and after the move and the three new routines: the overlay replaces 569 functions
instead of 566, with the bytes SGI's image already had.

**Harness.** `tools/ip27prom-diff/scenarios_ip35_new06.py` runs seven scenarios per new routine (21), with the value set of package x05: 0, 1, `0x12345678`,
`0x80000000`, `0xffffffff`, a value with bit 32 set and all ones, and the first argument zero, small or all ones to show it is ignored. The harness logs each
move as a coprocessor 0 request, so a wrong register, source register or width diverges. The dispatcher's scenarios in package x04 for entries 25 to 27 now
reach rebuilt code. The routines have no immediate for the mutation check to change. Unverified: what the PROM's callers write through them, and what the
R14000 does with a doubleword write to registers 26 and 27 (the harness models the register file, not the chip).
