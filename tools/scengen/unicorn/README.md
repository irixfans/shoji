# A Unicorn that reaches the Origin and Onyx 3000 hubs

`ip27` and `ip35` reach hub registers through xkphys uncached addresses such as `0x9200000001000020`, where physical address
bits 58:56 select the hub, I/O or node register space and bits 39:32 and up the node. Stock Unicorn 2.1.4 cannot run that code, and
none of its MIPS64 models can (measured, below). This directory builds a patched Unicorn for the scenario generator and the
lifted-build checks. It is a test tool, never shipped; the patch is under Unicorn's own licence, GPL-2.0-only.

## Why no stock model does

Unicorn takes a physical address mask of 36 bits for every MIPS64 model, unless the core's `PageGrain.ELPA` bit is set. The
per-model `PABITS` is read only then. One `ld` from xkphys address `0x9000000000000000 | 1 << k`, with an MMIO region mapped at the
physical address it names, reaches the region for k up to 35 and raises an address error from k = 36 on, on every selectable MIPS64
model (R4000, VR5432, 5Kc, 5Kf, 5KEc, 5KEf, 20Kc, MIPS64R2-generic, MIPS64DSPR2, Loongson-2E, Loongson-2F, I6400, I6500):

- Loongson-2E and 2F list `PABITS` 40, but have no `PageGrain.ELPA`, so the 40 never applies;
- only I6400 and I6500 (`PABITS` 48, with `ELPA`) can widen the mask, and both are MIPS R6, which changes the encodings the PROMs use
  (no branch-likely, no `lwl`/`lwr`, other `jalr`). 48 bits would not reach bit 56 and up either.

The second gap is coprocessor 0. Both PROMs read and write registers 7 (sel 0, 64-bit), and the Onyx 3000 PROM also 4 sel 2,
7 sel 1, 12 sel 1, 25 sel 1 to 7 and 31 sel 7. The VR5432 core raises a reserved-instruction exception on them (register 7 is
`HWREna`, MIPS32 release 2 only, and a nonzero select needs MIPS32).

## What the patch changes

`mips64-r10k.patch`, on the commit tagged 2.1.4:

- the physical address mask of MIPS64 cores is 59 bits, so xkphys addresses with bits 58:56 set are valid physical addresses;
- coprocessor 0 registers 7 (any select), 4 sel 2, 12 sel 1, 25 sel 1 to 7 and 31 sel 7 are latches: a write is read back, with no
  other effect. This is an approximation. What the registers do on an R10000 or R12000 is not modelled, and a routine that reads one
  gets back what it wrote (zero at reset). The lifted-build comparison already leaves out routines that read coprocessor 0.
- the generator behind the Random register (`mfc0 Random`, `tlbwr`) keeps its state in the core, not in a static of the process, so
  what a routine reads there depends on its own core's history only, not on every routine a worker ran before it.

## Build and use

```
tools/bootslot/bootslot tools/scengen/unicorn/build WORKDIR      # clones the pinned commit, patches, builds in the toolchain container
LIBUNICORN_PATH=WORKDIR/lib tools/scengen/scengen ...             # the Python binding loads the library from there
```

`scengen` refuses an n64 image from the test bench when the stock library is loaded. The o2 and indy indexes were generated with the stock library, and
are checked with it.
