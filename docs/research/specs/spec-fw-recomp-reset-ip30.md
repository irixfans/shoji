# Octane (IP30) PROM 4.17: the reset entry of the decompile-to-Rust pipeline

What `recomp_rt::reset_entry`, its memory bring-up and [`recomp_reset`](../../../recomp/hand/ip30/r_ffffffff9fc304e8.rs)
implement. The sources are the shipped 4.17 image and the chips repository's `platforms/ip30/memory-setup.md`, which
has the memory sequence and the bank sizing. SGI's boot stage carries one copy of the reset path and its main PROM
another; ours stands for both and goes straight to the main PROM's start-up (0x9fc327ec).

## What it does

| Step | What |
|---|---|
| 1 | Status = 0x34410080; the FPU control register, WatchHi, WatchLo and Cause cleared; Config = 2 (kseg0 uncached) |
| 2 | the processor number is HEART's register 0x50000. A processor with a lower-numbered one present (HEART status bits 7:4) is secondary: it waits for interrupt status bit 46 + number, then goes to step 5 |
| 3 | the first processor sets HEART's disable bits (mode bits 63:60) for the others |
| 4 | memory, with no stack: the Bridge's IOC3 window (0x1f000214 = 0x1004, IOC3 command bit 1, BAR 0x400000), the memory sequence and bank sizing of `memory-setup.md`, then 0x20f00000 to 0x21000000 cleared |
| 5 | sp = 0x90000000_20fff000 less 32 KB a processor, and `recomp_reset` |
| 6 | first processor only: SGI's console bring-up; IOC3 0x34 = 3, 0x44 = 0, 0x40 = 1 and the byte 0x30 at 0x1f680000; SGI's clock set-up; in the PROM's RAM 0xdeadbed at 0x20fb8440, 0 at 0x20fb8430, the top address 0x90000000_21000000 at 0x20f254f8 and the memory's bytes at 0x20f25198 |
| 7 | SGI's main start-up, which clears the rest of RAM, sets up the caches and lets the other processors go |

## Left out

- The NMI and soft-reset entry: every reset takes the cold path.
- SGI zeroes the general and floating point registers and the R10000's performance counters; we leave them.
- The walking-one tests of HEART, Bridge and clock registers, the address test over all of memory, and the
  diagnostics' messages. A machine with no good bank stops silently.
- The boot stage's recovery checks: the flash's main PROM is taken to be good.
