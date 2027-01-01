# IO6 monitor 6.156: the entry of the decompile-to-Rust pipeline

What `recomp_rt::monitor_entry` and the hand-written Rust routines in [`recomp/hand/io6`](../../../recomp/hand/io6)
implement, from reading the 6.156 monitor's entry (offset 0x140) and the routines it calls at 0x650, 0x7b4, 0x854 and 0x843ac.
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
- 0x854, also called by the routines launched on other processors, returns where it was called from: the jump to the
  mapped alias is the entry's.

## The ARCS ways out

The firmware vector's Halt, PowerDown, Restart, Reboot and EnterInteractiveMode slots are at 0x358, 0x364, 0x370,
0x37c and 0x388. None returns. From reading 0x358 to 0x650.

EnterInteractiveMode first looks for a short way. When the address it would return to is the monitor's own code, the
restart magic (0xc000000011f54a70) is 0xfeeddead and the word at 0xc000000011ec7b78 is zero, it sets sp to the stack's
top, keeps that at 0xc000000011ec75f8 and calls the menu (0x74fd0). If the menu returns, or any condition fails, it goes
on as the other four do, with the menu as its action.

| Step | What |
|---|---|
| 1 | Status = 0x24400080 |
| 2 | 0x650, the entry's step 7: clear, keep the magic and the stack pointer, sp = top less 4128 |
| 3 | soft initialisation (0x819ec) with argument 0 |
| 4 | the action: Halt 0x75380, PowerDown 0x75300, Restart 0x7520c, Reboot 0x81284, EnterInteractiveMode the menu |
| 5 | if the action returns: Status as step 1, Cause = 0 |
| 6 | sp = top, then steps 1 to 3, the menu, and EnterInteractiveMode as from the monitor's own code |

Before step 6 SGI's compares the magic, loaded sign-extended, with 0xfeeddead zero-extended. They never match, so the
command loop it would run on a match (sizes of the caches, a flush, 0x75174) is never reached.

Where ours differs:

- "The monitor's own code" is the six megabytes it is mapped at, since some of ours is linked above `.bss`.
- Finding the stack pushes a frame on the caller's stack.
- Step 2 also disarms the fault buffer and takes the exception vectors, as the entry does. Those vectors hold only
  until soft initialisation, step 3, sets Status.BEV again.
- Step 2 in SGI's clears on the stack the way out was called on, except for EnterInteractiveMode. Ours moves to the
  monitor's stack first for all five.
- SGI's `init` command enters at 0x614, step 6, at the stack's top; ours starts step 6 at top less 4128.

## Starting a program on its own stack (0x83a30)

What Execute ends in, for the program it loaded. Five arguments: three for the program, its entry, and a stack top (0:
the current stack). It calls 0x83c6c to write back and invalidate the secondary cache, keeps its stack pointer 32 bytes
under the top, and calls the entry with the stack 64 bytes under the top and the entry's own address as the fourth
argument. Then it takes its stack pointer back from there and returns the program's value. Ours does the same.

The IP27's is at 0x7df50 and the IP35's at 0xe51e0, each with its own flush routine.

## Setting another node's module number (0x9d0)

0x7ce24 launches it through the CPU PROM, which enters it at its physical address on the launch's stack. Its first
argument is the launching node's number, and the global pointer is the module number. It maps the monitor in the
launching node's memory (0x854), zeroes the global pointer, calls 0x754a0 with the module number and jumps to the
PROM's uncached vector slot 0x10 (0xffffffffbfc00010), where the processor waits for the next launch. Ours leaves the
global pointer alone, since our code never reads it, and stays at the physical address after the mapping. The IP27's,
also at 0x9d0, calls 0x6f9c0. The command that changes a module number and the renumbering at start use it; the first
prints an error about the module number if it fails.

## The IP27's and IP35's second programs

The base I/O monitor a CPU PROM carries has the same entry, from reading the offsets below in 6.156's and 6.210's
second programs. The same `monitor_entry` runs it, over `recomp/hand/ip27` and `recomp/hand/ip35`.

| | IP27 6.156 | IP35 6.210 |
|---|---|---|
| Entry, stack top, map | 0x140, 0x7b4, 0x854 | 0x140, 0x6bc, 0x754 |
| Node | offset 0x600000, bits 16:8, shifted to bit 32 | offset 0x600000, bits 39:32, shifted to bit 33 |
| Lamps | as the IO6's | 0x55 to 0x90000000300000c0 plus the node and 8 times the CPU number (offset 0x20) |
| TLB entries 59 to 57 | three of 2 MB, 0xc000000011c00000 onto 0x01c00000 | three of 8 MB (PageMask 0x7fffff), 0xc000000013000000 onto 0x03000000 |
| Stack top | 0xc000000011ca13a0 | 0xc00000001311f068 |
| Performance registers | 0x2b0 | 0x200, at offsets 0x790000 up |
| Cleared | 0xc000000011cb506e to 0xc000000011f5cbe0 | 0xc000000013166a3e to 0xc000000013a8a510 |
| 0xfeeddead, saved stack | 0xc000000011f4cb30, 0xc000000011ebf948 | 0xc000000013a7a460, 0xc000000013970b80 |
| Main routine | 0x7cd2c | 0xe40d4 |

The offset 0x28 write is 2 in both.

Both have the [ARCS ways out](#the-arcs-ways-out) too, from reading 0x358 to 0x760 in the IP27's and 0x260 to 0x668 in
the IP35's: the same steps, and the same differences in ours.

| | IP27 6.156 | IP35 6.210 |
|---|---|---|
| Halt, PowerDown, Restart, Reboot, EnterInteractiveMode slots | as the IO6's | 0x260, 0x26c, 0x278, 0x284, 0x290 |
| Shared tail, its second half | 0x488, 0x54c | 0x390, 0x454 |
| The word that has to be zero for the short way | 0xc000000011ebfec8 | 0xc000000013971d00 |
| The monitor's own code, for ours | six megabytes, as the IO6's | the 24 megabytes it is mapped at |
| Soft initialisation | 0x7bf04 | 0xe21a8 |
| Actions: Halt, PowerDown, Restart, Reboot, menu | 0x6f8a0, 0x6f824, 0x6f72c, 0x7b79c, 0x6f4f0 | 0xd4f68, 0xd4eec, 0xd4df4, 0xe1cc0, 0xd4b5c |
| Secondary cache flush | 0x7e18c | 0xe541c |
| The `init` command's entry, step 6 | 0x614 | 0x51c |
