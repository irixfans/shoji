# Spike: a little-endian CPU on QEMU's O2

Status: throwaway spike, not reviewed, not for landing. It answers the
emulator questions the [feasibility note](o2-feasibility.md) left open
(blockers B3 and B7, experiment B7). It says nothing about real hardware.

Ratings as in the feasibility note. **observed** here means a command in this
note produced it; **inferred** means it follows from observations or cited
specs; **unknown** is open.

## Result

Yes. QEMU's `o2` machine runs a little-endian CPU (R10000 or R5000) from a
little-endian flash image with a small, labelled change. The CPU core needed
no change. The device models are where it breaks: every CRIME and MACE
register region is declared `DEVICE_BIG_ENDIAN`, and a little-endian CPU
sees those as byte-invariant memory. That returns 64-bit registers
byte-swapped, and it sends a swapped PCI configuration address, so the guest
cannot even select a PCI device. Re-declaring the regions little-endian when
the CPU is little-endian fixes the 64-bit registers. For anything narrower
than 64 bits, what hardware does is still unknown, so the spike's choice is
an approximation.

## What changed

Branch `sgi-origami-o2-le-spike` on `origin` (the QEMU repository),
off `origin/sgi-origami` at `31bd5b20a13`. Head `ce31f398f2a`. No pull request.

| Commit | What |
|---|---|
| `72ed42e7d05` | `sgi-crime` and `sgi-mace` get `x-cpu-little-endian`. New header `include/hw/mips/sgi/sgi-le-regions.h` walks a region tree and replaces each `DEVICE_BIG_ENDIAN` ops table with a little-endian copy. MACE also flips its PCI config lane rule, and CRIME reads control bit 8 as 0. |
| `d88125aca81` | `o2` gets `x-little-endian` (CPU `big-endian=off`, R10000 reset-mode bit 15 cleared) and `x-le-regions` (default on; off keeps the regions big-endian, for A/B). `-cpu R5000,r5000-ec=N,r5000-ep=N` is admitted when `x-little-endian` is on. |
| `ce31f398f2a` | `tests/qtest/o2-little-endian-test.c`, registered in `tests/qtest/meson.build`. |

Size (`git diff --stat 31bd5b20a13..HEAD`): production 112 lines added, 7 removed
(new header 30, o2.c 68 changed lines, mace.c 11, crime.c 9, crime.h 1); test 387
lines plus one meson line. Comments added: the header block (7 lines)
and a few one-liners.

Core QEMU: nothing changed. One shortcut to flag: the header writes
`mr->ops` and reads `mr->subregions` of `MemoryRegion` directly, because
there is no API to change a region's ops after init. A real change would pick
the ops table when the region is created (see the last section).

The fixture is built in the test itself (`build_image()`), assembled with the
existing Origin 200 qtest emitters and then word-swapped to little-endian for
the little-endian cases. It is padded with 0xee to the 512 KiB part and
loaded as the flash image. The vector offsets match the existing R10000 tests.
It runs from `0xbfc00000`, clears Status.ERL, stores Config0, PRId and Status,
then does the probe list below and stores each result and a running bus-error
count (exception handler at `0xbfc00380` skips the faulting instruction) to
RAM. The test reads RAM with `qtest_memread` and decodes by hand.

## What ran

Build and test, from the Launcher worktree:

```
tools/launcher worktree new o2-le-spike
tools/qtest --src <qemu worktree> o2-little-endian-test
  ... qemu:qtest-mips64/o2-little-endian-test OK   25.29s   2 subtests passed
```

Verbose output came from running the built binary in the build container
(`tools/container-engine run ... ./tests/qtest/o2-little-endian-test --verbose
-p /mips64/o2/little-endian/r10000`, and `.../r5000`). Both subtests print
three runs: a big-endian reference, the little-endian machine, and the
little-endian CPU with `x-le-regions=off`. The machine options were
`-M o2,register-test-profile=on,password-clear-input=0,rom-image=...,
rom-size=524288,rom-offset=0,rom-pad-byte=238[,x-little-endian=on[,x-le-regions=off]]
-cpu R10000 -m 64M`.

Header lines, as printed:

```
== big-endian reference (R10000): Config0=0x6c19a603 PRId=0x00000926 UART="OKDCBAFELKJIHGFE"
== little-endian, regions little-endian: Config0=0x6c192603 PRId=0x00000926 UART="OKABCDEFEFGHIJKL"
== little-endian, regions as before (big-endian): Config0=0x6c192603 PRId=0x00000926 UART="OKABCDEFEFGHIJKL"
```

R5000 (`-cpu R5000,r5000-ec=3,r5000-ep=5`), both little-endian runs:
`Config0=0x355166f2 PRId=0x00002321`. Every probe value is identical to the
R10000 little-endian run except stores that hit a rejecting register, which
fault on the R5000 and not on the R10000 (below).

Regression, same build, run directly in the container with long caps because
meson's 60 s limit timed out under host load (load average 200 to 776):

| Test | Result |
|---|---|
| `sgi-o2-test` | 142 ok, 0 not ok, 225 s |
| `sgi-o2-rom-test` | 31 ok, 113 s |
| `sgi-mace-eth-test` | 93 ok, 71 s |
| `sgi-crime-test` | 35 ok, 21 s |
| `o2-r10k-scache-reset-test` | 2 ok, 19 s |
| `sgi-crime-legacy-test` | incomplete: 67 ok, 0 not ok when my 560 s cap killed it |

The new properties default off, so the changes should be inert for these
tests; that is **inferred** from the passes, and the legacy suite did not
finish.

## Per-region findings

All values from the verbose runs. Columns: big-endian CPU (reference),
little-endian CPU with the spike's regions, little-endian CPU with the
regions as they were. `fault` = bus error taken (DBE). Access letters:
ld 64-bit, lwu 32, lhu 16, lbu 8.

### What the unchanged declaration does (observed)

A `DEVICE_BIG_ENDIAN` region read by a little-endian CPU is byte-invariant:
QEMU swaps the device's numeric value when the region's order differs from
the access's, and the access order comes from Config0.BE. So the guest sees
the same bytes at the same addresses, which is right for memory and for byte
devices and wrong for a register that is one 64-bit bus pattern.

| Probe | big-endian CPU | LE, regions LE | LE, unchanged |
|---|---|---|---|
| CRIME ID `ld` | 0xb1 | 0xb1 | 0xb100000000000000 |
| CRIME control `ld` | 0x120 | 0x20 | 0x2001000000000000 |
| CRIME irq-enable: `sd 0x12345678`, then `ld` | 0x12345678 | 0x12345678 | 0 (inferred: the device saw a swapped value) |
| MACE ID `ld` | 0x20 | 0x20 | 0x2000000000000000 |
| MACE imask: `sd 0x0123456789abcdef`, then `ld` | 0x89abcdef | 0x89abcdef | 0x0123456700000000 |
| MACE PCI: `sw 0x800` to CONFIG_ADDR, then `lwu` CONFIG_DATA | 0x80789004 | 0x80789004 | 0xffffffff (master abort: the swapped address named bus 8) |

CRIME control bit 8 is the controller's own idea of byte order; the spike
reads it as 0 for a little-endian CPU. That follows the spec's wording
(0 little-endian, 1 big-endian) and nothing else: **inferred**.

### CRIME (`0xb4000000`)

- `ld` returns the register value in both CPU modes once the region is
  little-endian. **observed.** On hardware a 64-bit transfer carries one
  64-bit pattern in either mode (feasibility note, section 3, NEC Table
  15-14), so this is what a little-endian CPU should see: **inferred**.
- `lwu`, `lhu` and `lbu` at the ID register fault in all three runs. The
  model accepts only aligned 64-bit reads on the 1.5 profile, which matches
  the spec's "aligned 64-bit only" (feasibility note, section 3). Byte order
  does not matter for CRIME in the model. **observed.**
- `sw` to the irq-enable register is accepted (`ok`) on the R10000 and
  faults on the R5000 in the little-endian runs. Cause: a failed store is
  swallowed on the R10000 as a posted write and raised as a bus error on
  other CPUs (comment and code in `mips_cpu_do_transaction_failed`,
  `target/mips/tcg/op_helper.c`). **observed** (probe) and read from code.
- The legacy CRIME profile has 32-bit compatibility reads that pick the
  high or low half by big-endian lane rule (`crime.c`, offsets `0x208` to
  `0x244`). Those were not run and would need the same lane flip.
  **inferred** from the code.

### MACE peripheral block (`0xbf310000`...)

- 64-bit registers (ring base, imask, ID) behave as CRIME's do: correct once
  little-endian, swapped otherwise. **observed.**
- `lwu`, `lhu`, `lbu` at imask log "unimplemented" and return 0 in all runs:
  the model decodes 64-bit accesses only. **observed.** The spec says the
  same (feasibility note, section 3).
- The header walk also re-declared every BE sub-region of the MACE aperture
  (audio, PS/2, I2C, Ethernet, serial DMA, identity). Only the identity
  register and two PS/2 reads were probed; the rest are untested.
  **unknown** for correctness; **inferred** right for the 64-bit-only ones.

### MACE PCI configuration window (`0xbf080cf8`, `0xbf080cfc`)

- The big-endian model puts config byte 3 at address +0 (`lane ^ (4 - size)`),
  the classic big-endian view of a little-endian PCI dword. **observed**:
  `lbu` +0..+3 read 0x80 0x78 0x90 0x04 for the AIC-7880 ID dword 0x80789004.
- Fixed for a little-endian CPU by using the byte address as the lane:
  `lbu` +0..+3 read 0x04 0x90 0x78 0x80 and `lhu` reads 0x9004 then 0x8078.
  **observed.** This is an approximation: it assumes MACE or CRIME steers
  the 32-bit register onto whichever lane the CPU samples. CONFIG_DATA is at
  address 4 modulo 8, so a little-endian `lw` samples SysAD bits 63:32, while
  the big-endian design puts a 32-bit register on 31:0. Whether the hardware
  steers: **unknown** (blocker B3). A driver that does `ld` at the 8-byte
  boundary and uses the low half would avoid the question; nothing shows
  that either works.
- A 64-bit `ld` at CONFIG_ADDR faults in all runs (the model rejects width 8
  there). **observed.**

### UART A (`0xbf390000`, registers 256 bytes apart)

- The UART region was already `DEVICE_LITTLE_ENDIAN` with one-byte accesses
  only, so a wide access is split into byte accesses at consecutive
  addresses, and all of them hit the same register because the model ignores
  address bits below 8. The byte order of the split follows the CPU.
  **observed:**
  - `sw 0x44434241` to the THR prints `DCBA` on the big-endian CPU and
    `ABCD` on the little-endian CPU; `sh 0x4645` prints `FE` and `EF`;
    `sd 0x4c4b4a4948474645` prints `LKJIHGFE` and `EFGHIJKL`.
  - Byte reads and writes are identical in all runs (`sb` THR `O`, `K`;
    LCR round trip 0x03; SCR round trip 0xa5; LSR 0x60).
  - `lhu`/`lwu`/`ld` of SCR repeat the byte (0xa5a5...). After `sh 0x1234`
    to SCR a byte read returns 0x34 on the big-endian CPU and 0x12 on the
    little-endian CPU: the last byte written wins.
- So the UART needs no model change for byte accesses, which is the only
  width an NT HAL would use. What the hardware does with wider accesses,
  and which data lane a byte uses, is **unknown**.

### Flash (`0xbfc00000`, ROM device)

- Reads go straight to the stored bytes (ROMD), so flash is byte-invariant:
  bytes 01..08 read as `ld` 0x0807060504030201 on the little-endian CPU and
  0x0102030405060708 on the big-endian CPU; `lwu`, `lhu`, `lbu` agree.
  Instruction fetch from the little-endian image worked. **observed.** A
  little-endian firmware image is therefore the byte-for-byte file the CPU
  expects.
- The non-ROMD read callback assembles bytes big-endian under a
  `DEVICE_BIG_ENDIAN` region, which is also byte-invariant for a
  little-endian CPU. **inferred** from code, not exercised (no program cycle
  was run).
- Whether the real part's lanes behave this way for a little-endian CPU:
  **unknown**.

### Not exercised

GBE (not instantiated in the test profile), the PCI memory and I/O windows
(`mace_cpu_pci_ops` flips the low address bits for byte access with a
big-endian rule), the AIC-7880 DMA views (`pci-native-word-swap`, tuned for a
big-endian CPU), the private window and CRIME renderer, the Ethernet and
serial DMA descriptors in main memory, the real-time clock (already
byte-wide, little-endian declared), and every interrupt path. All
**unknown**; the feasibility note's section 3 questions about them stand.

## Product profile

I tried the product configuration (1 GiB, AT29C040A states, full 512 KiB
image) with the same fixture. The big-endian reference did not finish within
about 100 s and I stopped it, so the little-endian product run never
happened. I did not diagnose why. Likely causes (**inferred**, unverified):
the product arms the PROM private window and the legacy CRIME error
handling, which the test profile does not. The spike's results are
register-test-profile results only.

## R5000

Status: **works as a spike option**. A functional R5000 CPU model already
exists (`target/mips/r5000.c`, PRId 0x2321). Admitting it took a cpu-type
list entry, one admission branch in `o2_init` and skipping the R10000
reset-mode write (the R5000 has no such property). It runs the same fixture
with the same device results, Config0 bit 15 clear, and PRId 0x00002321, and
`r5000-ec`/`r5000-ep` must be supplied on `-cpu`.

Left open, and not touched: the module's EC and EP inputs (unresolved), CRIME
revision (the model wires CRIME 1.5's five CPU interrupt lines, while an R5000
O2 most likely has CRIME 1.1's single line; **inferred**), the secondary
cache operations the stock PROM uses, and the bus-error behaviour for failed
stores, which differs from the R10000 (probe above). So an R5000 option is
easy; an R5000 O2 that matches hardware is the held module work.

## Memory size

Selectable already in the register-test profile: 64 MiB or 128 MiB
(`o2_init` checks it; only 64 MiB was run here). The product profile
requires exactly 1 GiB, and CRIME accepts only 64/128 MiB (unbanked) or
1 GiB (eight synthetic 128 MiB banks). Other sizes need CRIME's bank model
extended, not a flag, so I did not change it. Verified from code
(`crime_realize`), not run.

## What a real implementation would need

1. **CPU:** nothing in `target/mips`; the runtime `big-endian` property
   works. Take the byte order from the machine configuration and keep the
   R10000 mode word's bit 15 consistent (the validator already rejects a
   mismatch). Label the option as non-hardware.
2. **Region byte order, decided per region class**, not by a blanket flip:
   - 64-bit-pattern registers (CRIME, MACE peripheral, audio, PS/2, I2C,
     Ethernet, identity, serial DMA): declare in the CPU's byte order, so a
     64-bit access returns the register value. Done in the spike for the
     ones probed; the rest need qtests.
   - Byte devices (UART, RTC, flash): keep byte-invariant. Decide and test
     what wide accesses should do.
   - 32-bit registers on the 64-bit bus (PCI bridge registers, GBE):
     needs the lane decision for a little-endian CPU, which only hardware
     or CRIME's little-endian protocol description can give. Until then
     each is a labelled approximation with a discriminating test.
   - DMA and in-memory structures (PCI views, Ethernet and serial
     descriptors, GBE tile lists and pixel order): separate decisions, each
     with its own evidence.
3. **Mechanism:** QEMU's memory API has no "follow the CPU's byte order"
   region. Choose the ops table at region creation (the device needs the
   CPU order before it initialises, so create regions in `realize` or pass
   the order through the machine), or add a core flag. The spike's
   `mr->ops` rewrite is a stand-in; do not land it.
4. **CRIME state:** control bit 8 and the legacy 32-bit lane reads follow
   the CPU order.
5. **Firmware:** a little-endian ARC firmware (feasibility note, section 7).
   The fixture shows only that the CPU, flash fetch, CRIME ID read and UART
   output work in the model.
6. **Product profile:** first find out why the product big-endian run does
   not reach the fixture, then repeat the matrix there. The product CRIME
   is the legacy profile, whose reads differ from the 1.5 profile used here.
7. **Review:** it changes address-map behaviour and adds approximations, so
   per this repository's rules it needs independent evidence review and
   per-approximation discriminating tests before anything lands. Nothing
   here is hardware evidence.

## Housekeeping

Commits are on the branch above and pushed. No pull request.
