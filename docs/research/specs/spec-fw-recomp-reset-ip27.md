# IP27 CPU PROM 6.156: the reset entry of the decompile-to-Rust pipeline

What `recomp_rt::reset_entry` and [`recomp_reset`](../../../recomp/hand/ip27/r_c00000001fc01cd8.rs) implement, from
reading the 6.156 PROM's reset routine (offset 0x800) and the routines it calls at 0x1cd8, 0x230c, 0x57f0 and 0x5914.
SGI's runs with no stack and keeps its state in registers. Ours makes a stack in the data cache first and does the rest
in Rust. Checked under Unicorn; see the notebook for what has run on QEMU.

Hub registers below are offsets from 0x9200000001000000. Progress codes go to the offset 0x108 + 8 x slice (the slice is
read from offset 0x20) and to the node's lamps at 0x220050 + 8 x slice, or 0x220080 + 32 x slice when the flash word at
0x9000000010000090 is not zero.

## SGI's cold path

| Step | What |
|---|---|
| 1 | keep Status in LLAddr; Status = 0x24400080 |
| 2 | the NMI and soft-reset bits of the old Status (0x180000, 0x100000) take other paths |
| 3 | Config = the flash word at 0x9000000010000064; its bits 24:0 must read back, else stop with 0xb4 |
| 4 | offsets 0x220000 = 0x1c and 0x220008 = 0xc0; offset 0x600100 = all ones |
| 5 | unless offset 0x420 holds 0x52737430: write it, sync, write 0x81 to offset 0x600008 (the node resets) and stop with 0xa6 |
| 6 | clear every register and the TLB (0x1cd8); code 0x5d; set up the I2C controller (0x230c); code 3 |
| 7 | map 0xc00000001fc00000 (TLB entry 62, two uncached 1 MB pages at physical 0x1fc00000 and 0x1fd00000, ASID 1) and run from there (0x5914) |
| 8 | offset 0x28 = 1; code 0x35; set the node timer's period (0x5ac50); code 0x36 |
| 9 | unless offset 0x418 reads 0x0ead.... with bit 8: test the primary caches, stopping with 0x83 or 0x84 |
| 10 | clear the instruction, data and secondary caches; give 32 KB of data cache lines physical 0x100000 (0x3b10) |
| 11 | sp = 0xa800000000104000; code 0x2b; call the main routine (0x58c3c); code 0x97 and stop |

## Where ours differs

- The caches are cleared and the stack claimed before steps 3 to 8, and again after the cache tests, which destroy it.
- The TLB is cleared and mapped before step 3, so translated routines can reach SGI's data. Ours runs through the
  mapping from step 9 on; before that it runs at the reset vector's alias.
- The soft-reset and NMI paths are not written: they stop with 0xb4.
- From step 6 only the TLB clear is kept. The registers, the floating-point unit's test and `$gp` are not set up, and
  the flags SGI keeps in the floating-point registers ($f0 to $f2, $f31) are not written.
- The stagger delays between the two processors of a node are left out.
- The progress codes before step 6 are left out.
