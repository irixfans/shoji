# ip22hw

The platform crate for the Indy (IP24) and Indigo2 (IP22). It holds the `Hw` trait, which is every CPU and
device operation the HAL needs: CACHE operations, coprocessor 0 and the TLB, and device registers by physical
address. Two backends implement it. The hardware backend uses KSEG1 accesses and MIPS assembly and builds for
MIPS targets only. The recording backend (feature `rec`) runs under host tests and enforces the byte-lane rules.

The crate also has `lanes`, how doubleword-invariant main memory looks to little-endian code for the big-endian stub that
writes what that code reads (it is also compiled into the stub), the memory map, the timer calibration against the IOC's 8254, and window adapters that let
the chip crates (`hpc3`, `newport`, `mc`, `ioc2`, `ds1386`) see a `mmio::Block`.

**Hardware.** Indy (IP24) and Indigo2 (IP22), R4000-class CPU. The crate does not state chip revisions.
Unsure: which chip revisions were checked.

**Sources.** The SGI MC, HPC3, IOC and REX3 specifications, and the DS1386 and WD33C93A data sheets, read as
published manuals (listed in the design's sources section). Linux `sc-ip22.c` for the board cache, a software
expectation.

Chips reading repository: the commit the windy design pins (`07d75a13`). The pages were not re-read for this README.

**Build and test.** After `tools/build image` has built the toolchain image, run the host tests in a new empty
directory:

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p ip22hw
```

These tests also cover `mc`, `ioc2`, `hpc3`, `seeq8003`, `newport` and `wd33c93`. Those crates have no tests of
their own.

**Design and notebook.** [windy-nt-platform.md](../../docs/designs/windy-nt-platform.md) (sections 3 and 6). The
Indy chip split is in [shared.md](../../docs/notebooks/shared.md) (2026-11-24) and [windy.md](../../docs/notebooks/windy.md)
(2026-11-24).

Unsure: the design's section 6 still says `ip22hw` holds the MC, HPC3 and IOC blocks. Those now live in their own
crates, so that section is out of date.
