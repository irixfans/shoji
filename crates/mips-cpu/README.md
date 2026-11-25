# mips-cpu

What the HALs ask of the CPU besides device registers. `Cp0` reads and writes the coprocessor 0
registers a HAL uses, `Cache` issues CACHE operations, and `Tlb64` writes a TLB entry with 64-bit
EntryLo values and a PageMask. Built on those:

- `quiet` runs a closure with Status at CU1 and interrupts off, then restores Status.
- `sweep` and `hit_range` run one CACHE operation per line.
- `r4000::decode` reads an R4000-class PRId and Config into primary and secondary cache sizes and
  line lengths for R4000PC/SC, R4400PC/SC, R4600, R4700 and R5000.
- `wired` owns the HAL's TLB entries. `with_temp_entry` raises Wired for one page operation.
  `install` writes the permanent 16 MiB pairs that map a Bridge window, `reserve` takes their
  virtual range from `MmMapIoSpace`, and `wired_for` gives the Wired budget.

## Hardware

- R4000 class: the Indy and Indigo2 (the `windy` HAL) and the O2 (the `windo2` HAL).
- R10000 family: the Origin 200 and 2000 and the Origin 300 (the `origint` and `ip35` HALs), for the
  wired pairs and cache loops. The crate does not decode R10000 parts.

## Sources

The CACHE operation codes and coprocessor 0 numbers follow the R4000 and R10000 manuals, as the code
comments cite them. The Wired value of 5 and the HAL's entries from 4 up are observed on the IP27
kernel (build 1381, per the code comment).

## Build and test

`tools/build host-tests`. The tests use a fake CPU, so they check the loops and the entry choice, not
the instruction sequences. Nothing has run on a physical machine.

Design: [windy section 4.4](../../docs/designs/windy-nt-platform.md#4-4-caches) for the R4000 class;
[origint section 4.3](../../docs/designs/origint-nt-platform.md#4-3-reaching-devices) for the wired
pairs. Notebook: [shared, 2026-11-24](../../docs/notebooks/shared.md#2026-11-24).
