# Origin PROMs from the decompile-to-Rust pipeline

## 2027-01-01: our IO6 and IP27 monitors boot IRIX

All images here are diagnostic: failing units taken as passing, missing routines as traps. No proof of a working PROM.
Both monitors are started by SGI's flash program 6.156. QEMU `bd78d032e02e`, two processors, 256 MB, serial only, so
no screenshots. The disk is the published IRIX 6.5.30 disk for the IP27, opened as a snapshot.

| Image | Machine | Gets to |
|---|---|---|
| `build-image io6 --diagnostic` (`ee35fad1633c...`; sgi-retools `41f5503`, chips `47e37f9e2251`) | `origin2000-deskside,nodes=1,baseio-preset=io6g` | IRIX console login |
| the IP27's monitor in SGI's flash (`66aae1334fc4...`; sgi-retools `caf07c4`, chips `2368d677e407`) | `origin200` | IRIX console login |
| the IP27's own flash program, same units | none | does not link: 17,832 bytes too long |
| the IP35, units of sgi-retools `fe1b4b4` with chips `510c8a86ca04`, this entry's hand-written routines and the `%s` replacement of the entry below (`1899a673b4e9...`) | `origin300` | the menu, `hinv`, `exit` back to the menu. Start System stays silent, as below |

Units of the IO6 made at the second row's pins, the ones in the repository now, are the same and link to the same image.
All three images that link reach the menu with the diagnostics passed, and on the first two Start System does this:

```
Option? 1


                           Starting up the system...

IRIX Release 6.5 IP27 Version 07202013 System V - 64 Bit
...
The system is coming up.
...
ip27-6530 console login:
```

A second run of the IP27 image, with a breakpoint in our monitor's entry code at an address where SGI's has none, stopped
there.

### The checks

| Image | Units | Pass | Match as far as the original runs | Differ | Not checkable |
|---|---|---|---|---|---|
| IO6, at the first row's pins | 1735 | 1628 | 18 | 49 | 40 |
| IP27, both programs | 3124 | 2883 | 26 | 148 | 67 |

No run used calls recorded from SGI's PROM, so routines that only those had checked count as not checkable now. That is
all 11 the IO6 loses against an earlier check, which passed 1641 of 1773, and it gains 23. The IP27 loses two that way
against sgi-retools `8a8a882` with chips `85a1c075d6d6` (2904 of 3173), and a third, 0xc00000001fc38fe0, whose `printf`
has lost its second argument. Its text is the same as before, so the fault is older than the check that finds it. It
gains 26. The facts folded 27 passing switch cases of the IP27 and 9 of the IO6 into the routines they belong to.

### What was wrong on the way

The first IO6 image with the newer facts took a TLB refill at address 0x22 after `NVRAM checksum is incorrect:
reinitializing.` The facts had split the routine at 0xc000000011c6f5c8 at its switch cases, so the cases lost its
registers. chips `47e37f9e2251` keeps them together.

Review of the hand-written routines found two more, which no boot here had shown:

- SGI's monitor sends ARCS exits to its command loop if a magic number matches. The comparison is between a
  zero-extended and a sign-extended word and never does, so they restart into the menu. Ours went to the command loop.
- The routine that sets another node's module number maps the memory of the node that launched it. Ours mapped the
  processor's own. With one node the two are the same.

Start System had failed [before](#2026-12-31-our-io6-monitor-reaches-the-menu-irix-does-not-start-yet) with an address
error on a second stack. The call that switches stacks was the first suspect, and is
[written by hand](../research/specs/spec-fw-recomp-entry-io6.md) now. It was not the cause: a control image with the
translated routine in its place also boots IRIX. Which of the newer facts, the newer translator and the other
hand-written routines fixed it was not isolated.

### Open

- The IP27's flash program does not fit. Older units were 5,204 bytes over, without the gzip decoder
  (0xc00000001fc2a220) and 0xc00000001fc28290, which had no units then.
- A launch from another node, a little-endian image and real hardware are untested.
- IRIX from the IP35 image is still silent.

## 2027-01-01: our IP35 PROM reaches the menu, with one lost argument worked around

All images here are diagnostic: failing units taken as passing, missing routines as traps. No proof of a working PROM.
QEMU `bd78d032e02e`, `-M origin300 -smp 2 -m 512M`, serial only, so no screenshots.

`build-image ip35 --diagnostic` completes now, per-routine check included (sgi-retools `61adca0`, chips `e3d12ee900ee`,
80 minutes). Of 4520 units 4125 pass, 259 differ, 97 cannot be checked and 39 match as far as the original runs. Nine
missing routines trap in the flash program and eight in the second. The second program's stream takes 566,147 of the
656,023 bytes SGI's has. Against the check of sgi-retools `7e04a4c` with the old facts, 53 units are gained and two
lost: 0xc0000000130211d4 (a return value) and 0xc00000001fc43194 (an argument of a failure message). The flash probe at
0xc00000001fc132f0, which read its registers in another order, passes.

### What each boot does

| Image | Gets to |
|---|---|
| `build-image`'s (`500e4ac57fc4...`) | `becoming partition master`. In an earlier link the second processor faulted there in `strlen`, on the lost argument |
| the same, with the `%s` of `Local %s entering slave loop` replaced in the image (`3958e9f4fd9d...`) | the System Maintenance Menu, all diagnostics passed, both processors, the disk found. The command monitor answers `hinv`; the first disk read faults |
| that, linked with the routine pointers the facts call unsure taken as sure (`2d83c4e9a849...`) | Start System loads the IRIX kernel from disk and both processors run it. It prints nothing and waits in a loop. SGI's PROM on the same machine and disk reaches the login prompt |

Review then changed the second processor's wait loop and the resets' FrameMask. A relink from the same units with the
same replacement (`a2b99a5ab7ad...`), booted without a disk, still reaches the menu with both processors. The IRIX start
was not repeated with it.

The second one's serial console:

```
No other nodes present; becoming partition master
\Local LL entering slave loop
Loading BASEIO prom .......................		DONE

BASEIO PROM Monitor SGI Version 6.210  built 02:30:38 PM Aug 26, 2004 (BE64)
2 CPUs on 1 nodes found.
...
Walking SCSI Adapter 0, (pci id 1)
1+ Device Vendor Product: QEMU QEMU HARDDISK
...
DIAG RESULTS:
         ALL DIAGS PASSED.
**** End System Configuration and Diagnostics Summary ****


System Maintenance Menu

1) Start System
...
Option? 5
Command Monitor.  Type "exit" to return to the menu.
>> hinv
System  SGI-IP35
2 500 MHz IP35 Processors
```

### What stopped it, in order

1. The monitor's stack top was 64 KB too high, in data, on the IP35 and the IP27: the constant was read from a
   load-and-add pair without the borrow. This was not what failed the SCSI tests, as first guessed.
2. The monitor's ARCS exits had no unit that could work. They are [written by
   hand](../research/specs/spec-fw-recomp-entry-io6.md#the-arcs-ways-out), and our monitor under SGI's CPU PROM got to the
   menu, with the SCSI memory and DMA tests failing.
3. The second processor trapped in vector slot 0x10. Its [wait for a
   launch](../research/specs/spec-fw-recomp-reset-ip35.md#waiting-for-a-launch-vector-slot-0x10-at-0x14b4-and-0x4474) is
   written by hand. At the size setting the image is built with, a first version with a Rust loop around the whole wait
   saved registers on the stack it must not have; it now starts again by a jump.
4. The QLogic register write at 0xc000000013092d1c had lost its fourth argument and wrote 0 to every register, because
   its switch cases were listed as another routine. Putting the argument back by hand in a scratch image passed the
   tests; the pinned sgi-retools does it.

### Open

- `printf` at 0xc00000001fc61aec loses its second argument, a translation fault. It is all that keeps the image
  `build-image` prints from the menu.
- The pointer at 0xc00000001313aa50, the disk driver's strategy routine, is marked unsure in the facts, so the link
  leaves SGI's address in it.
- IRIX is silent after it loads. What it waits for is not known.
- The debug monitor's entry and eight other flash routines still trap.

## 2026-12-31: the IP35 flash program loads the monitor as far as gunzip's tables

Diagnostic boots, no proof of a working PROM. Units of sgi-retools `1e96b3c` with chips `fd9fbe2ff09a`, every unit taken
as passing. `build-image ip35` has not completed end to end with the real per-routine check at these pins. A link of
those units traps 20 missing routines in the flash program, `huft_build` among them, and 15 in the second program.
QEMU `bd78d032e02e`, `-M origin300`, serial only, so no screenshots.

Our flash program (an earlier link, whose trap list was not kept) breaks at `Loading BASEIO prom`, read as the trap for
`huft_build` (no unit):

```
No other nodes present; becoming partition master
\Local (null) entering slave loop
Loading BASEIO prom .......................
```

Our monitor (the link with 15 traps) under SGI's CPU PROM reaches the diagnostics summary, with the SCSI memory and DMA
tests failing, and traps in `fn_c000000013000390` (not written yet):

```
Loading BASEIO prom .......................		DONE

BASEIO PROM Monitor SGI Version 6.210  built 02:30:38 PM Aug 26, 2004 (BE64)
2 CPUs on 1 nodes found.
...
**** System Configuration and Diagnostics Summary ****
...
DIAG RESULTS:
         /hw/module/001c01/xtalk/15: SCSI failed diag
                 Reason: pci id 1 Failed SCSI memory test.
                 Reason: pci id 1 Failed SCSI DMA test.
**** End System Configuration and Diagnostics Summary ****
A 000 001c01:
A 000 001c01: *** General Exception on node 0
A 000 001c01: *** EPC: 0xc000000013a947d0 (0xc000000013a947d0)
A 000 001c01: *** Press ENTER to continue.
```

## 2026-12-31: our IO6 monitor reaches the menu; IRIX does not start yet

IO6 6.156 built by `build-image io6 --diagnostic` (sgi-retools `c01da36`, chips `416f2efda`, 163 of 1783 units taken
as passing, four missing routines as traps), image `5de24db50873...`, started by SGI's CPU PROM 6.156 on QEMU
`bd78d032e02e`, `-M origin2000-deskside,nodes=1,baseio-preset=io6g -smp 2 -m 256M`, serial only, so no screenshots.

The trap every earlier boot ended in was EnterInteractiveMode: a breakpoint on it showed the return address 0x5c into
the translated routine, whose reads of its return address, stack pointer and Status the translator drops. The
[ARCS ways out](../research/specs/spec-fw-recomp-entry-io6.md#the-arcs-ways-out) are written by hand now. Serial, after
the diagnostics pass:

```
System Maintenance Menu

1) Start System
2) Install System Software
3) Run Diagnostics
4) Recover System
5) Enter Command Monitor

Option? 5
Command Monitor.  Type "exit" to return to the menu.
>> version
BASEIO PROM Monitor SGI Version 6.156  built 11:26:28 AM Nov 18, 2003 (BE64)
>> hinv
System  SGI-IP27
2 180 MHz IP27 Processors
Main memory size: 256 Mbytes
Integral SCSI controller 0
Integral SCSI controller 1
Integral Fast Ethernet
IOC3 serial port
Integral Fast Ethernet
IOC3 serial port
    CDROM: unit 2 on SCSI Controller 0, (cdrom(0,2,7))
>> exit
```

and the menu again. Halt, PowerDown, Restart and Reboot have run only under Unicorn.

Start System with the published IP27 IRIX disk (SCSI id 1) does not get to IRIX; SGI's IO6 reaches
`console login:` with the same disk and command. Ours ends in

```
                           Starting up the system...
1A 000: *** General Exception on node 0
```

QEMU's trace: Invoke is entered twice, first on the monitor's stack, where the load list's head (0xc000000011ec7b80)
reads 0xc000000011cebb70, then on a stack at 0xa8000000012ff220 with the head reading 0xc000000011ca63e8, and the
second takes an address error at 0xc000000011ca65fc walking it. Read after the crash, the head is 0xc000000011cebb70
again. Not explained.

## 2026-12-31: the IP35 flash program stops at the cache tests; our monitor reaches the inventory

Units of sgi-retools `0700831` with their check results (3926 of 4672 pass), linked with chips `4bb02eb7550c`
(units built from `0379ecc13`, which lacks the two entries below), QEMU 11.1.90-24 (`bd78d032e02e`), `-bios` alone,
`-M origin300 -smp 2 -m 512M` and `-M origin3200 -m 1G`, serial only, so no screenshots. No check run of IRIX or NT:
there is no menu yet. SGI's image on `origin300` passes all diagnostics and reaches the System Maintenance Menu.

The chips entries 0x33dc and 0x3400 are in [`recomp/hand/ip35`](../../recomp/hand/ip35) now
([spec](../research/specs/spec-fw-recomp-reset-ip35.md#secondary-cache-tag-stores-0x33dc-0x3400)): without them the data
words kept SGI's addresses and the first boot took a TLB load exception at our 0x3410, in the middle of
`cache_test_sdata`. So are the second program's copies of `setjmp`, `longjmp`, `setfault` and `restorefault`; the
monitor stopped in the trap for its `setfault` without them.

### Boot results

Passing units only (162 traps in the flash program, 500 in the second): the L1 prints `entering console mode`, nothing
follows, and both processors break in the trap for `run_prom_main` (0x698dc, "differs").

Every unit taken as passing (24 and 24 traps; 7 flash routines do not compile):

```
IP35 PROM SGI Version 6.210  built 02:33:51 PM Aug 26, 2004
no BaseIO, using random value
Testing/Initializing memory ...............		DONE
Copying PROM code to memory ...............		DONE
```

then an address error at the secondary tag read (0x3424), BadVAddr 0x680000001fc32030. That is the fault of
2026-12-30: `cache_test_stag` (0x36f28) calls the table entry at 0x167d08 with no arguments, where SGI's sets `a0` = 0,
`a1` and `a2` (0x37034 to 0x37040), and the callee passes its own address on.

### What comes after (diagnostic only, not boot results)

Routines emptied to `return 0` in a scratch copy of the units, one at a time:

| Stop | Cause | Stood in |
|---|---|---|
| address error at 0x3424, then in 0x3654 | dropped or wrong arguments in `cache_test_stag` (0x36f28) and `cache_test_sdata` (0x36824) | 0x36f28, 0x36824 |
| `SECONDARY CACHE TAG FAILURE`, TagHi read `ffffffff`, expected `0000000a` | the unit of 0x3464 reads TagLo with `dmfc0` and keeps the sign extension; SGI's reads `mfc0` and zero-extends (0x3520 to 0x3538). The unit of 0x3424 does the same. Both "pass" | 0x3464 |
| `Loading BASEIO prom`, traps for `gunzip` (0x2f974) and `pod_mode_prep_tail` (0x14b4) | no units | |

Without `gunzip` our flash program cannot unpack the monitor, so the monitor was booted under SGI's CPU PROM
(`OUT/second/segment.bin`), with the same units:

| Stop | Cause | Stood in |
|---|---|---|
| address error in `bcopy` (0xc0000000130e5e74), BadVAddr 0xa8000000020e04a2 | plain `ld` from an unaligned source ("differs"; seen 2026-12-28) | `core::ptr::copy` |
| caught by the diagnostics: `enet_phy_reg` takes an exception | `diag_enet_loop` has no unit | |
| `scsi_ram` mailbox and `scsi_dma` "semaphore locked" failures; SGI's passes | not traced | |
| `General Exception`, in the trap for `sn0_dump_diag` | no unit | returned from it with gdb |
| trap for `EnterInteractiveMode`, the menu | no unit | |

```
BASEIO PROM Monitor SGI Version 6.210  built 02:30:38 PM Aug 26, 2004 (BE64)
2 CPUs on 1 nodes found.

NVRAM checksum is incorrect: reinitializing.
Automatic update of PROM environment disabled
Installing PROM Device drivers ............
...
Base I/O Ethernet set to /dev/ethernet/ef0
...
Initializing PROM Device drivers ..........             DONE
Checking hardware inventory ...............
WARNING: hardware inventory is invalid.  Reinitializing...
Writing 3 records... DONE
Updated new configuration. Wrote 3 records.
```

Returning from the last trap leaves the console silent, so nothing past the menu was reached.

Why the missing routines have no unit:

| Routine | Offset or address | Why |
|---|---|---|
| `gunzip` | 0x2f974 | rustc E0512, a transmute between types of different sizes |
| `pod_mode_prep_tail` | 0x14b4 | not in the decompiler's list |
| `diag_enet_loop` | 0xc0000000130bccf4 | the C uses an undeclared `_local_a08` |
| `sn0_dump_diag` | 0xc0000000130d6af0 | the decompiler fails on overlapping instructions at 0xc0000000130d6edc |
| `EnterInteractiveMode` | 0xc000000013000290 | the C calls `func_0xc000000013000390`, which the facts give no routine |

On `origin3200` the stand-in run also took a reserved instruction exception at 0xc00000001fcd0004, in data; not traced.

## 2026-12-30: facts that list pointers into routines

Facts of chips `4bb02eb7550c`: words that aim inside a routine are now "label" pointer rows, and the delay slots at
0x33dc and 0x3400 are entries. Units from sgi-retools `357f239`, every one taken as passing (diagnostic only),
`recomp-link --trap-missing`, QEMU 11.1.90-24 (`bd78d032e02e`), `-M origin3200 -m 1G -bios`, serial only.

The link keeps SGI's address in a label word: 1266 in the flash program and 1694 in the second. A translated routine has
no address for a point in its middle, so the link only counts them. The sure ones lie in 88 routines. In 84 of them the
decompiler made a `switch`, which does not read the table. The formatter at 0x3ee40 has no `switch` (368 words from
0xc00000001fc6d830): its unit calls the word as a function and would land in other code. 0x194cc and 0x3ded4 have no
decompiled C, and one more routine has no unit. The boots below did not reach a failure traced to any of them.

The pipeline cannot take these facts as they are: its map reader and the Ghidra export both refuse the two new entries,
which overlap the delay slot of the routine before. These units were built from a scratch copy of the facts without the
two entries; the link used the real ones.

So the two words at 0xc00000001fd67d00 and 0xc00000001fd67d70 now go to the traps, and the boot stops in the trap for
0x3400 after `Copying PROM code to memory ... DONE`. With empty stand-ins for 0x33dc and 0x3400 it faults in 0x3424, on
the arguments dropped at `cache_test_stag`'s call through the table. With 0x36f28, 0x36824, 0x3464 and 0x36b0 stood in
too (diagnostic only), it reaches `Loading BASEIO prom` and the traps for `gunzip` and `pod_mode_prep_tail`, as before.
The wait for peers is silent for longer than a minute, so a shorter idle limit cuts the boot off there.

`recomp-data --image ip24` with these facts finds no untyped object (73260 bytes swapped).

## 2026-12-30: the flash program fits again; two more faults of the translation

Units built from sgi-retools `bdb0dbc` (the call cast above is fixed), every one taken as passing (diagnostic only), link
facts at its chips pin `62906f8b0`, QEMU 11.1.90-24 (`bd78d032e02e`), `-M origin3200 -m 1G -bios`, serial only.

With the calls through data words compiling, the cache tests among them,, the flash program no longer fitted: 3872 bytes over. Link time
optimization takes that to 2640 over, and compressing our second program with zlib level 9 instead of `gzip -6` leaves it
574783 -> 570477 bytes, 4306 more for the flash program. It links with 1216 bytes to spare, so the next units that start
compiling can overflow it again.

The boot prints the banner and runs on to `Copying PROM code to memory ... DONE`, then all
eight processors loop in the exception handler after a jump to address 0. Two causes, in the order met:

1. Two entries are missing from the facts. 0x33dc and 0x3400 are each the delay slot of the `jr ra` before them, and each
   is a `TagLo` write that falls into the next routine. The data words at 0xc00000001fd67d70 and 0xc00000001fd67d00 point
   at them, the code map has no routine there and the pointer list has neither word, so the link keeps SGI's address. In
   our image 0x3400 is in the middle of `cache_test_sdata`; its epilogue then returns through a stack it never filled.
2. With both entries added to a scratch copy of the facts as empty stand-ins, `cache_test_stag` (0x36f28) calls table
   entry 0 at 0xc00000001fd67d08 with no arguments. SGI's sets `a0` = 0 and `a1` before that `jalr` (0x37030 to 0x3703c).
   The callee gets its own address in `a0` and takes an address error on a `cache` instruction in 0x3424.

Behind empty stand-ins for 0x36f28, 0x36824, 0x3464 and 0x36b0 as well (diagnostic only), the boot runs IO discovery,
reports `bridge_sanity` and `io_config_space` failures that SGI's PROM was not compared for, and stops on the traps for
`pod_mode_prep_tail` and `gunzip`. `gunzip` has no unit: c2rust transmutes a code pointer to `int` at
`(int)pcVar7 + 1` (E0512). Dropped stack arguments (`no BaseIO`) and `TagLo` read with `dmfc0` (0x3424) are still there.

The per-routine check was not completed on these units. It does not build against today's `recomp/rt` ("instruction
requires a CPU feature not currently enabled"), and the run against the runtime of `dbc4768b` was cut off at 50 minutes.

## 2026-12-29: the IP35 stops on three faults of the translation

The thirtieth set of units, every one taken as passing (diagnostic only), link facts as for the twenty-sixth set,
`recomp-link --trap-missing`, QEMU 11.1.90-24 (`bd78d032e02e`), `-M origin3200 -m 1G -bios`, serial only. SGI's image
under the same command reaches the System Maintenance Menu.

```
IP35 PROM SGI Version 6.210  built 02:33:51 PM Aug 26, 2004
no BaseIO, using random value
Testing/Initializing memory ...............		DONE
Copying PROM code to memory ...............		DONE
```

Then the processors break in the trap for `cache_test_stag`. SGI's prints `using BaseIO nic` at the second line. One of
three runs also printed `xbow_sanity`, `pcibus_sanity` and `serial_pio` failures, which were not followed up.

Three faults, none of them in a routine to write by hand. All are also in the thirty-second set.

1. A call through a data word keeps its type when Ghidra breaks the line between the callee and its arguments, so
   `(*data_c00000001fd67c60[0xe])\n    (...)` does not compile. The pipeline adds `(code *)` only where `)(` is
   adjacent (`called_data` in `tools/recomp/pipeline/src/unit.rs` of sgi-retools). 86 IP35 routines fail with `called
   object type`, at least 79 of them at such a break, among them `cache_test_stag` (0x36f28), the other cache tests and
   `gunzip` (0x2f974). With the cast added at those places, a copy of the `cache_test_stag` unit's C passes `gcc -fsyntax-only`.
2. Arguments on the stack are dropped. The L1 message builder at 0x63e78 takes eight in registers and more on the
   stack, and the facts give it only the eight. SGI's routine at 0x1ce6c stores its third and fourth arguments at `4($sp)`
   and `0x14($sp)` before the call; our unit passes neither. Its EEPROM reads fail where SGI's succeed, so the board's
   serial number stays empty and the PROM prints `no BaseIO`. 28 routines call the builder.
3. `TagLo` is read with `dmfc0`. The unit's C declares it 64 bits wide, so a tag with bit 31 set reads sign-extended.
   In the secondary cache tag test at 0x3464 the pattern read back `0xffffffffaaaa88aa` for `0xaaaaa88aa`. SGI reads it
   with `mfc0` and zero-extends. 0x36b0 does the same.

To see what comes next, stand-ins returning 0 replaced the cache tests, 0x3464 and 0x36b0 in a copy of the units
(diagnostic only). The boot then reached:

```
Discovering local IO ......................		DONE
DIAG hub_local_link HUB on Nodeboard in SLOT 001c04 failed test run by CPU 0.
Discovering NUMAlink connectivity .........		discover_object: vector read 0x0 LRI failed: Hardware error
...
Loading BASEIO prom .......................
```

and broke in the trap for `gunzip` (fault 1). The hub link failures, a `Local (null) entering slave loop` line and two
instruction fetches from data at 0xc00000001fc9c800 are not explained; they were seen only behind the stand-ins.

`report_cpu_mhz` and `exec_im` still do not compile, for want of a prototype for `set_cop0` in the facts.

## 2026-12-28: the monitors get their entry by hand; IP35 flash fits with everything linked

The translated map routine returned through `ra`, which it reads as zero, so both second programs fetched from
0xc000000010000000 under SGI's CPU PROM. With the entry written by hand, and every unit of the twenty-fifth set
linked (`--trap-missing`), on QEMU:

| | IP27 | IP35 |
|---|---|---|
| Our monitor under SGI's CPU PROM | banner `6.156`, `1 CPUs on 1 nodes found`, driver installation; trap at 0xc000000011c59b1c (no unit) | entered; unaligned load of 0xa8000000020e04a2 at 0xc0000000130cd464, then the handler traps |
| Our second stream / SGI's | 306901 / 344599 bytes | 567437 / 656023 bytes |
| Our flash program | does not link: 51200 bytes over, the free stream bytes included | links; prints the `6.210` banner, then nothing for 300 s |

Five IP35 units do not compile and are left out. The IP35 boots are `origin3200`, the IP27's `origin200`.

Where the flash program's bytes go, measured on the previous build's objects: translated routines are 98.5% of it,
strings 1.2 KB, the runtime under 1 KB. About 46 KB (IP27) and 52 KB (IP35) are 6-instruction addresses of SGI's data.
Build options on the IP27's: LTO saves 2 KB, GVN hoisting and sinking 7 KB, filling more delay slots 8.5 KB, merging
identical functions nothing; `-Os` and `-O2` are larger than `-Oz`. `+sym32` does not build. The flash program now runs
on into the bytes our shorter stream leaves, which is enough for the IP35 and not for the IP27.

## 2026-12-26: the second program links; SGI's CPU PROM enters ours and stops at its entry

The facts now split both CPU PROMs' second programs into code, data and `.bss`, so `recomp-link --trap-missing` links
them and compresses them into the flash. IP27 used the twentieth set of units, IP35 the fourteenth.

| Second program | Routines linked | Trap stubs | Compressed, ours / SGI's |
|---|---|---|---|
| IP27 | 1575 | 353 | 168054 / 344599 bytes |
| IP35 | 2521 | 645 | 369764 / 656023 bytes |

The flash programs have 127 and 326 trap stubs. With the fourteenth set, 15 IP35 routines do not compile and are left
out; 12 declare `setfault` as the older units did.

`origin200` with no `io-prom`, IP27:

- SGI's CPU PROM code with our second program in it prints `Loading BASEIO prom .......`, inflates our program and
  enters it. It stops on a break at `a800000001c35e78`, the trap for our program's entry routine.
- Our CPU PROM does not get that far: it enters `main()` and stops on the trap for `run_prom_main`.

The entry routine at 0x140 does not translate and is not written by hand yet.

`origin300` (IP35), `-bios` alone and 512 MiB: SGI's image and ours both repeat `Starting PROM Boot process` and never
load the base I/O monitor, so the IP35 second program has not run.

## 2026-12-26: both CPU PROM programs translated; the passing build still stops at the main routine

IP27 only, the fourteenth set of units, checked 2026-12-26 07:12: 2722 of 3275 routines pass, in full, recorded or as a
prefix (flash program 1106 of 1278, the program it unpacks to RAM 1616 of 1997). Big-endian, `recomp-link
--trap-missing`, `origin200` with no `io-prom`, `-d int,guest_errors,unimp`.

The crate now holds both programs and every routine compiles, but the image holds only the flash one: `recomp-link`
links one segment, and copies SGI's gzip'd second program with the data round it. The facts give that program's ELF
one 0x140-byte data region and call the rest code, so it cannot be linked from them as they are.

| Build | Flash routines linked | Trap stubs | First stop | Console |
|---|---|---|---|---|
| passing only | 1119 | 127 | trap for the main routine, 58c3c (differs: a `db_printf` argument) | none |
| everything that compiles | 1280 | 12 | TLB load from address 0 in 26310 (differs) | none |

Passing only, the same place as the fourth set:

```
sgi_hub_led CPU 0: 0x2b (progress: entering main())
do_raise_exception_err: 18 (break) 0
mips_cpu_do_interrupt: PC ffffffffbfc00380 EPC c00000001fc3f1c8 cause 9
sgi_hub_led CPU 0: 0xc9
```

Everything linked, which is unchecked code:

```
sgi_hub_led CPU 0: 0x4d (progress: I2C bus initialization complete)
do_raise_exception_err: 26 (TLB load) 1
mips_cpu_do_interrupt: PC ffffffffbfc00200 EPC c00000001fc2ae30 cause 2
sgi_hub_led CPU 0: 0xc2
```

Everything linked is about 140 KiB over the flash. For this diagnosis only, a copy of the facts called 0x75e00 to
0xc4000 of the segment code, so our code overwrote SGI's second program.

Two faults of ours, fixed: five callers of SGI's reset routine bound to our `recomp_reset`, which takes the runtime's
arguments, and did not compile; and units that write `setfault_<address>` or `setjmp_<address>`, because both programs
have the name, trapped instead of reaching the hand-written routine.

The translation's: ten routines of the facts that units call have no unit (among them `build_huffman_table`,
`gzip_decode_stream` and `lex_next_token`), and two units call `halt_baddata`, the decompiler's marker for bytes it
could not read.

## 2026-12-24: variadic callers no longer drop 327 routines; still no console

A fourth set of units, IP27 and IO6, big-endian, `recomp-link --trap-missing`, under QEMU with `-d int` (serial only, so
no screenshots). The IP35's units arrived during the session and were not booted: the job queue was full.

Newer units write `printf` and `db_printf` with the argument registers as named parameters, while callers declare them
with `...`. The crate generator made rustc check one against the other, so 327 IP27 routines did not compile, the main
routine among them. Such a caller now keeps its declaration and links by symbol (1 left out on IP27, 0 on the IO6).

| Image | Units | First trap | Console from our code |
|---|---|---|---|
| IP27, `origin200` | passing | main routine, 58c3c (differs) | none |
| IO6, `origin2000` deskside | passing | main routine, 82814 (differs) | none, after SGI's CPU PROM up to "Loading BASEIO prom" |

Forcing each trapping unit in (unchecked code, so only an order of work): IP27 58c3c, 5435c, 3978c, 26310; IO6 82814,
2abc4, 18df4, and the build for the next step failed to get the toolchain image. What follows was not run.

- An IP27 run with the previous set's variadic 26310 (a formatting routine) instead loaded from address 0: that unit
  reads its format from a register variable it sets to zero. This set's 26310 declares seven stack locals outside its
  frame block; booting past it was not tried.
- Linking every unit, passing or not, does not fit either image's flash (IP27 over by about 98 KiB, IO6 by 123 KiB).
  No valid all-units boot was made.

## 2026-12-23: all three reach the main routine; how far swapping in failing units gets

All three PROMs from a newer set of units, big-endian, `recomp-link --trap-missing`, under QEMU with `-d int` (serial
only, so no screenshots). Passing units and hand-written routines only. No passing unit failed to compile, in either
byte order (IP27 1112 routines, IO6 1481, IP35 1163). Every uncached-alias jump the engine lists is in a routine we
write by hand.

| Image | Machine | First trap | Console |
|---|---|---|---|
| IP27 | `origin200` | main routine, 58c3c (differs) | nothing from our code |
| IO6 | `origin2000` deskside, after SGI's CPU PROM | main routine, 82814 (differs) | SGI's CPU PROM up to "Loading BASEIO prom" |
| IP35 | `origin300` | main routine, 698dc (differs) | the L1's lines only |

Then each routine a boot stopped in was swapped in, though it fails its check, at most 15 per image (a scratch
experiment). What runs after the first swap is unchecked code, so this is an order of work.

| Image | Swapped in, in order | Then |
|---|---|---|
| IP27 | 58c3c, 5435c, 3978c, 26310 | TLB load from address 0 in 26310 |
| IO6 | 82814, 2abc4, 18df4, 82450, 7f69c, 84c90, 7d860, 43fcc, 45d54, 8236c, 84728, 83420, 7a32c, 0a894, 7a09c | the limit; trap for 819ec |
| IP35 | 698dc, 12e70, 24cc8, 63e78, 0d160, 0ded0, 63b24 | TLB store to address 0 in `memcpy` |

The IP35's null store fits the last swap: the check reports 63b24 passing `memcpy` a null destination. No image printed
anything of its own. SGI's CPU PROM reports the IO6's last trap as a General Exception.

The new units also showed two faults of ours, now fixed. The O2's `memset` (8101d198) returns nothing, which rustc
refuses under that name, so it is exported as `sgi_memset`; and the hand-written `icache_fill_block` took a signed
address where the units pass `u32`.

## 2026-12-23: the same three traps with a third translation; fault buffers by hand

The three PROMs from a newer set of units, big-endian, `recomp-link --trap-missing`, under QEMU with `-d int` (serial
only, so no screenshots). Units that pass the per-routine check, in full, recorded or as a prefix, and the
hand-written ones. These units predate the fixes for indirect call arguments and the list of uncached-alias jumps.

| Image | Machine | First trap | Verdict | Console from our code |
|---|---|---|---|---|
| IP27 | `origin200` | `rtc_init`, 0x5ac50, called by the reset routine | differs: device accesses | none |
| IO6 | `origin2000` deskside, after SGI's CPU PROM | `sysinit`, 0x82814, called by the monitor entry | differs: call arguments | none |
| IP35 | `origin300` | the timer setup, 0x6b600, called by the reset routine | differs: device accesses | none |

Each stops before anything sets up a console; the lines on the serial port are SGI's CPU PROM (IO6) or the L1.

To see further, the routine each boot stopped in was forced into the crate (a scratch experiment, not in the tree).
Forced routines are unchecked code, so this is only an order of work. Scratch stand-ins replaced `prf` (no unit: its
decompiled C calls a void value), the IP35's `delay_by_hub_counter` (its translation waits on the wrong address) and the
IO6's `send_byte_when_ready` (it polls a UART address the forced routines get wrong), so none of these boots printed.

- IP27, 24 forced or replaced: `rtc_init`, `main`, `primary_lock`, `i2c_master_xmit_recv`, `i2c_arb`, `get_elsc`,
  `prf`, the ELSC queries, `setfault`, the error-register snapshots, `vector_read_node`, `wait_timer_ticks`; it then
  loops reading a register in `vector_read_node`.
- IO6, 5: `sysinit`, `send_byte_when_ready`, `rtc_sleep`, `do_hub_errsts_war`, `init_local_dir`; it then loops in
  `synchronize_clocks` (passed as recorded).
- IP35, 9: the timer setup, `prom_boot_main`, four L1 and formatting routines, `rtc_time`, `delay_by_hub_counter`;
  then a TLB store fault in `memcpy` through a null pointer.

`setfault` had no unit anywhere, so it, `setjmp`, `longjmp` and `restorefault` are now written by hand, and our
exception handlers return from an armed buffer ([spec](../research/specs/spec-fw-recomp-exceptions-origin.md)). No
boot has yet been seen to fault under a buffer.

## 2026-12-23: the IP35 starts, and all three images report their faults

A hand-written IP35 [reset entry](../research/specs/spec-fw-recomp-reset-ip35.md) and
[exception handlers](../research/specs/spec-fw-recomp-exceptions-origin.md) for the three images, big-endian,
`recomp-link --trap-missing`, QEMU with `-d int,guest_errors,unimp` (IP27 and IO6 units and verdicts of the run below;
the IP35's with the floating-point accessors no longer passing). Serial only, so no screenshots.

| Image | Machine | Reaches | Reported by our handler | Next blocker |
|---|---|---|---|---|
| IP27 | `origin200` | lamps 0x5d, 0x03, 0x35 | Cause 0x24, EPC in the timer setup's trap, lamps 0xc9 | the timer setup (0x5ac50), which differs |
| IO6 | `origin2000` deskside, after SGI's CPU PROM | maps itself, lamps 0x55, 0xaa | Cause 0x24, EPC in the main routine's trap, lamps 0xc9 | the main routine (0x82814), which differs |
| IP35 | `origin300` | the timer setup | Cause 0x24, EPC in the trap, twice (two processors) | the timer setup (0x6b600), which differs |

Before this, the first trap of each looped in a vector with no handler, or went to SGI's CPU PROM's diagnostics monitor
(IO6). Two failures on the way. The handler first printed on the Hub's junk-bus UART too: the deskside has none, the
status read took a bus error and the IO6 faulted for ever. The first IP35 entry had no stack: its writes to the claimed
lines went to a disabled memory bank until it set bit 1 of $f0, which QEMU keys its cache-as-RAM on.

Forcing the reported routine into the crate and booting again (the scratch experiment described below, so unchecked
code and only an order of work) gives, after the routines in the table:

- IO6: 82814, 18df4, 84688, all differing, then no report within 120 s.
- IP35: 6b600, 698dc, 12e70, 03a2c, 03a38, 6b73c, all differing; stopped there.
- IP27, on newer units whose floating-point accessors work: 5ac50, then the main routine (58c3c), which differs and
  whose unit does not compile (type errors), so the boot stops at its trap.

## 2026-12-23: a new translation; the IO6 monitor gets through its entry

All three 6.156/6.210 PROMs from a new set of translated units, big-endian, `recomp-link --trap-missing`, under QEMU
with `-d int` (serial only, so no screenshots). A routine is linked when the per-routine check passes it, in full or as
far as it got, or when it is written by hand.

| Image | Translated units | Routines in the crate | Unresolved, stubbed with a trap | Vector slots without a routine |
|---|---|---|---|---|
| IP27 | 1274 | 1077 | 162 | 106 of 108 |
| IO6 | 1734 | 1451 | 280 | |
| IP35 | 1406 | 1149 | 215 | 108 of 108 |

Addresses below are the last five hex digits of a routine's address. "Differs" and "unchecked" are the check's
verdicts.

IP27, on `origin200`: the chain starts where it did. The reset entry runs and calls the timer setup, 5ac50.

IO6, on the `origin2000` deskside, started by SGI's CPU PROM: the entry is now
[written by hand](../research/specs/spec-fw-recomp-entry-io6.md). The monitor maps itself, clears its RAM, runs at its
own addresses and stops in the trap for its main routine, 82814, which differs. It prints nothing. Two failures on the
way: QEMU refused the rebuilt card image whenever its compressed monitor left more than 7 bytes of padding, and the
first entry took a TLB fault because the CPU PROM's stack is mapped under an ASID that the entry's first TLB write
drops.

IP35, on `origin300`: the reset vector goes to the trap for the reset routine, 00400, which never returns and has no
hand-written entry.

To see further, each routine a boot stopped in was forced into the crate and the image booted again (a scratch
experiment, not in the tree). What runs after the first step is therefore unchecked code, and the order is only a list
of what to fix.

| IP27 | What stopped it | Cause |
|---|---|---|
| 5ac50 | trap | differs: the first of two writes to a timer register pair is gone |
| 58c3c (main) | trap | unchecked, "unit defines no routine": the unit exports `main` |
| in 58c3c | TLB store fault, `memset` of a null pointer | the floating-point register accessors, 03f74 to 04010, translate to empty bodies or a constant 0 and pass; SGI keeps data pointers in those registers. With stand-ins the boot goes on |
| 05f40, 5435c, 3978c, 5820c | trap, one after another | each differs |
| 26310 | trap | no unit |

With those forced the LEDs go past the I2C bus setup; there is still no console output.

| IO6 | What stopped it | Cause |
|---|---|---|
| 82814 (main) | trap | differs: call arguments |
| 18df4 | trap | differs: the translation reads through a null pointer |
| 84688 | trap | differs: device accesses |
| in 18df4 | loops reading a register | the forced translation; nothing further tried |

Not run: little-endian images and hardware.

## 2026-12-23: first boots, neither reaches a console (earlier the same day)

IP27 CPU PROM and IO6 monitor 6.156, big-endian, linked by `recomp-link --trap-missing` from the translated routines that
pass the per-routine check, under QEMU with `-d int` (serial only, so no screenshots).

CPU PROM, on `origin200` as `-bios`. SGI's prints its banner and runs on; ours prints nothing:

1. The translated reset routine was wrong (a mistranslated CP0 write), so the reset entry is now
   [written by hand](../research/specs/spec-fw-recomp-reset-ip27.md). It resets the node once, then reports 0x5d, 0x03
   and 0x35.
2. It breaks in the trap for `start_node_timer` (0x5ac50), whose translation does not build. The trap then loops through
   the exception vector, whose handler is missing too.
3. With an empty stand-in for that routine (a scratch experiment, not in the tree) it reports 0x36 and 0x2b, runs through
   the TLB mapping and breaks in the trap for the main routine (0x58c3c), which has no translation.

IO6 monitor, put on the card image with `baseio.py card-embed` and started by SGI's CPU PROM on an `origin2000`
deskside. The first attempts failed because QEMU refused the rebuilt card image: the header still held the old file
length. SGI's monitor reaches the System Maintenance Menu this way; ours breaks in the trap for its entry routine
(0x140). The entry's translation is unchecked, because the original never returns.

Not yet run on either: a little-endian image, IP35 (which has no reset entry) and any hardware.

## 2026-12-27: every IO6 routine in one monitor

With 1768 routines (the r21 units, every one taken as passing; diagnostic only) the monitor's code did not fit SGI's code
regions. Built for size it was 0x1d194 bytes over. `recomp-link` now puts the rest above `.bss` and the entry copies it
up; the monitor's ELF is 841424 bytes, under the 1 MiB QEMU accepts for the decoded card image. That link also showed
`.bss` had been linked right after the entry slot, over the monitor's own code and data.

Behind SGI's CPU PROM on QEMU `ba676a4f71b0` (`origin2000-deskside,nodes=1,baseio-preset=io6g`) it prints what the image
with 55 routines dropped printed: the monitor's banner, `NVRAM checksum is incorrect: reinitializing.`, then an XTLB
refill exception at 0xc00000001fc158c8, reported by the CPU PROM.

The CPU PROMs run from flash. Built for size with every unit, the IP35's fits; the IP27's is 82200 bytes over.

## 2026-12-28: the linked IP35 flash program gets past its banner

The r25 units, every one taken as passing (diagnostic only), printed the 6.210 banner on `origin3200` and nothing more. A
breakpoint showed why: the translated `get_cop0` jumps into SGI's table of `dmfc0` stubs by SGI's address, where our image
has read-only data, so asking for PRId ran data and took a TLB load exception. `get_cop0` is now written by hand.

With it and the r26 units (five do not compile; 102 traps in the flash program, 35 in the second), on QEMU `ba676a4f71b0`,
serial only:

```
IP35 PROM SGI Version 6.210  built 02:33:51 PM Aug 26, 2004
no BaseIO, using random value
Testing/Initializing memory ...............		DONE
Copying PROM code to memory ...............
```

Next stop: `mdir_copy_prom` calls the routine at 0x4980 (the copy loop, which has no translation), and both nodes' first
processors break in its trap. Its argument is another SGI code address, 0xc00000001fc059c4. The log also has two
instruction fetch TLB faults at 0xc00000001fe00000, not yet explained. `set_cop0`, `read_fpr_by_index` and
`set_fp_reg_by_index` jump into SGI's code the same way and are still translated, without their value arguments and
results.
