# IO6 monitor 6.156: the entry of the decompile-to-Rust pipeline

What `recomp_rt::monitor_entry` and the three Rust routines in [`recomp/hand/io6`](../../../recomp/hand/io6) implement, from
reading the 6.156 monitor's entry (offset 0x140) and the routines it calls at 0x650, 0x7b4, 0x854 and 0x843ac.
Checked under Unicorn in both byte orders; see the notebook for what has run on QEMU. Hub registers are offsets from
0x9200000001000000, plus the node number in bits 32 up.

## SGI's entry

The CPU PROM calls it with one argument. Its stack is mapped under an ASID that the monitor's first TLB write drops
(EntryHi), so the entry uses no stack before its own. It may run at any alias of the node memory it was
copied to; its own addresses are 0xc000000011c00000 up, which only its mapping answers.

| Step | What |
|---|---|
| 1 | node = offset 0x600000, bits 16:8 (0x843ac) |
| 2 | two bytes to the node's lamps, 0x55 and 0xaa: offsets 0xa20050 and 0xa20058, or 0xa200a0 and 0xa200c0 when the flash word at 0x9000000030000090 (plus the node) is not zero |
| 3 | 0x854: PageMask 0x1fffff, FrameMask 0, TLB entries 59, 58 and 57 map 0xc000000011c00000, +2 MB and +4 MB, each as two 1 MB pages onto node memory 0x01c00000 up, consecutive, EntryLo flags 0x2f (cacheable, dirty, valid, global); EntryHi 0; return to the mapped alias of the caller |
| 4 | offset 0x28 = 2 (the local alias size) |
| 5 | sp = 0xc000000011ca7478, a stack inside the image (0x7b4) |
| 6 | zero the eight memory performance registers, offsets 0x210000 to 0x210038 (0x2b0) |
| 7 | 0x650: zero from the image's end, 0xc000000011cbcd1e, to 0xc000000011f64b20; keep 0xfeeddead at 0xc000000011f54a70 and the stack pointer (the top less 32) at 0xc000000011ec75f8; sp = top less 4128 |
| 8 | jump to the main routine (0x82814) with the CPU PROM's argument |

## Where ours differs

- Before step 1, what our code adds to the file after SGI's data is copied to where it is linked, above our `.bss`, and
  written back from the data cache. The source is in the area step 7 clears, so a second entry finds zero there and
  copies nothing.
- Steps 1 to 4 run first, on the stack's node-memory alias (0xa800000001ca7470 plus the node), then the jump to the
  mapped addresses, then steps 5 to 8.
- The zeroing runs through the mapping, not the cacheable physical alias, and reaches the end of our `.bss`, which the
  link puts above SGI's.
- Entry 0x854 called again (from the paths that reload the monitor) is our routine too, and returns where it was
  called from: the jump to the mapped alias is the entry's.

## The IP27's and IP35's second programs

The base I/O monitor a CPU PROM carries has the same entry, from reading the offsets below in 6.156's and 6.210's
second programs. The same `monitor_entry` runs it, over `recomp/hand/ip27` and `recomp/hand/ip35`.

| | IP27 6.156 | IP35 6.210 |
|---|---|---|
| Entry, stack top, map | 0x140, 0x7b4, 0x854 | 0x140, 0x6bc, 0x754 |
| Node | offset 0x600000, bits 16:8, shifted to bit 32 | offset 0x600000, bits 39:32, shifted to bit 33 |
| Lamps | as the IO6's | 0x55 to 0x90000000300000c0 plus the node and 8 times the CPU number (offset 0x20) |
| TLB entries 59 to 57 | three of 2 MB, 0xc000000011c00000 onto 0x01c00000 | three of 8 MB (PageMask 0x7fffff), 0xc000000013000000 onto 0x03000000 |
| Stack top | 0xc000000011cb13a0 | 0xc00000001312f068 |
| Performance registers | 0x2b0 | 0x200, at offsets 0x790000 up |
| Cleared | 0xc000000011cb506e to 0xc000000011f5cbe0 | 0xc000000013166a3e to 0xc000000013a8a510 |
| 0xfeeddead, saved stack | 0xc000000011f5cb30, 0xc000000011ebf948 | 0xc000000013a7a460, 0xc000000013970b80 |
| Main routine | 0x7cd2c | 0xe40d4 |

The offset 0x28 write is 2 in both.
