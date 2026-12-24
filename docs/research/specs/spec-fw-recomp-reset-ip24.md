# Indy (IP24) PROM 5.3 Rev B10: the reset entry and exception report of the decompile-to-Rust pipeline

What `recomp_rt::reset_entry`, [`recomp_reset`](../../../recomp/hand/ip24/r_bfc01070.rs) and
[`recomp_exception`](../../../recomp/hand/ip24/r_bfc00e40.rs) implement. The stock sequence is the one in the chips
repository's `platforms/ip22/prom-memory-bringup.md` and `software/firmware/ip22/prom-software.md`; addresses are the
flash window at 0xbfc00000.

## SGI's cold path

| Step | What |
|---|---|
| 1 | Status = 0x30410000; Cause, PageMask, WatchLo and WatchHi cleared; Config = 2 |
| 2 | with Config.BE clear, flip the CPU and memory controller to big-endian and restart |
| 3 | clear the controller's error registers, set its control and timing registers, wait one refresh interval |
| 4 | set up the peripheral bus (0xbfc00a3c), audio transmit (0xbfc00bd0), SCSI (0xbfc00dcc), interrupts (0xbfc00d58) and the serial console (0xbfc039e0) |
| 5 | two bus path tests, which print only on failure (0xbfc03de0, 0xbfc03eb0) |
| 6 | size, test, place and clear the memory (0xbfc01070) |
| 7 | store 0xfeeddead at 0xa87c7ad0, set the stack near 0xa87ffff0 and jump to the main routine (0xbfc02000) |

## Ours

- Steps 1 and 3. Step 2 is left out: each byte order's image is started on a CPU already in that order.
- Then step 6, before step 4, because Rust needs a stack. The memory controller code is the little-endian Indy PROM's
  (`ip22/prom/src/mcinit.rs`, its registers moved 4 bytes and the `little` bit cleared for a big-endian CPU). Until the
  memory is up only leaf functions run, called from the reset entry. A refusal prints its reason and stops.
- sp = 0xa87fefd0, and `recomp_reset`: it clears `.bss` (0xa8720000 up), calls SGI's translated set-up routines of step 4
  as taking no arguments, stores the marker of step 7 and calls the main routine.
- The path tests are left out.

## Exceptions

Status.BEV stays set until the main routine changes it, so the vectors are the flash's: offsets 0x200, 0x280, 0x300 and
0x380. The linked image jumps from each to the runtime's `exception_entry`, which calls `recomp_exception`. Ours, not
SGI's: it prints `shoji: exception` and then Cause, EPC and BadVAddr in hex on serial channel B, and loops. The saved
registers and the handler's stack are in `.bss`, so a fault before the memory is up is lost.
