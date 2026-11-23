# Spike: a little-endian CPU and an NT-style I/O path on QEMU's Origin 200

Status: throwaway spike, not reviewed, not for landing. It answers the emulator
questions the [IP27 feasibility note](ip27-feasibility.md) left open (its
experiments E1 to E4, parts of E5 and E6). It says nothing about real hardware.

Ratings: **observed** means a command in this note produced it; **inferred**
follows from observations or cited material; **unknown** is open. "The model"
is QEMU's `origin200` machine (IP29 board, R10000, one node, one CPU).

Revisions: Launcher `eb2fdd01179`; QEMU base `31bd5b20a13` (`origin/sgi-origami`),
spike branch `spike/o200-nt-path` at `4293215f4a7`. No pull request.

## Result

The path works in the emulator, with one hard finding.

1. **E1.** The `origin200` CPU runs little-endian from a little-endian flash
   image, KX clear, with a two-line machine switch. Flash fetch, RAM at physical
   0 and 6 MiB, and a console line on the IOC3 UART all work. Observed.
2. **E2/E3.** A TLB entry with cache algorithm 2 and EntryLo bits 63:62 = 1
   (I/O), written with `dmtc0` in kernel mode with KX clear, reaches the Hub and
   the Bridge, and returns exactly what an xkphys read returns. KSEG1 cannot
   reach either. Observed.
3. **E4.** The Bridge stores `SYS_END` and ignores it. PCI configuration reads
   are identical before and after clearing it. Under the address-invariance rule
   the model follows, a little-endian CPU sees every register byte-reversed and
   on the big-endian lane addresses (for example `lhu` at ISP offset 0x70 returns
   0x5349, the mailbox-1 signature byte-swapped, where a stock little-endian
   driver expects mailbox 0 at 0x70). **Stock NT PCI miniports such as
   `ql10wnt.sys` cannot work under that rule**, because NT drivers touch device
   registers with plain loads and stores and no HAL hook. The Bridge model needs
   the specification's little-endian tables behind `SYS_END` (section 4).
4. **Handover.** A big-endian shim can hand over to a little-endian stage with
   an emulator-only, CPU-only restart; Bridge, IOC3 and RAM state survive. It
   needs a translated-block flush, shown by an A/B run (section 5).

## What was built

Branch `spike/o200-nt-path`, one commit, **+75 / -4 production lines** in
`hw/mips/sgi/{sn-machine.c,sn0.c,sn0.h}`, one meson line, and a **646-line**
qtest `tests/qtest/sn0-little-endian-test.c` (38 comment lines). No core QEMU
file changed; `o2.c` and `mace*.c` were not touched.

| Switch | Effect |
|---|---|
| machine `x-little-endian=on` | CPUs reset with `big-endian` off and mode bit 15 cleared in the catalogue's reset word. Not hardware. |
| machine `x-restart-little-endian` (write at run time, `qom-set /machine`) | CPU-only cold reset: each CPU is reset with `is_big_endian` cleared, then translated blocks are flushed. Hub, Bridge, IOC3 and RAM keep state. Not hardware. |

Limits: the R12000 path is not supported (`sgi_cpu_apply_r12000` rewrites the
reset word, inferred from code, not run). Only R10000 (PRId 0x926) was run.

Run (from the Launcher worktree):

```
tools/launcher worktree new o200-nt-path
tools/launcher build qemu --src <scratch> --build build
tools/qtest --src <scratch> sn0-little-endian-test
  ... qemu:qtest-mips64/sn0-little-endian-test OK   1.66s   2 subtests passed
```

Probe values below come from the binary in the build container with `--verbose`
(`./tests/qtest/sn0-little-endian-test --verbose`); the test prints, it asserts
only that the stub ran, Config0 bit 15 is clear, and the UART text arrived.

The fixture is one 64 KiB flash image. Word 0 holds bytes `10 21 00 10`: read
big-endian it is `beq $1,$1,+0x10` (to a big-endian shim at 0x4000, via 0x44),
read little-endian it is `beq $0,$0,+0x2110` (to a little-endian stage at 0x400,
via 0x8444). Each byte order therefore takes its own branch with no wrong-order
instruction executed. Both orders were observed taking their branch (section 5).
This answers the feasibility note's open question about a reset stub that runs
under either order (its condition 2): inferred sound for any image, observed for
this one.

## E1: the CPU, little-endian

All observed (`PROBE` lines of the first test).

| Probe | Value | Reading |
|---|---|---|
| Config0 | `0x6c112785` | BE bit 15 clear; K0 = 5 as the stock word. The big-endian run reads `0x6c11a785`. |
| PRId | `0x926` | R10000 rev 2.6 as before |
| Status after stub sets 0x00400000 | `0x00400000` | KX, SX, UX clear, kernel mode |
| `lw` / `ld` at KSEG1 0xbfc00400 | `0x3c16a020` / `0x36d600003c16a020` | the stub's own first instruction read back as a little-endian word and doubleword |

Flash is byte-invariant (as on the O2 spike): the file is the instruction stream
the CPU fetches. The exception handler (BEV vectors at 0xbfc00200/280/380, all
branching to one body) caught exactly one fault in the run, the deliberate KSEG1
bus error below.

## E2/E3: RAM and device reach with KX clear

All observed, first test.

RAM:

| Access | Result |
|---|---|
| `sd` 0x1122334455667788 at KSEG0 0x80600000 (6 MiB), `ld` at KSEG1 0xa0600000 | `0x1122334455667788` |
| `lw` at +0 / +4, `lbu` at +0 | `0x55667788` / `0x11223344` / `0x88` |
| host raw bytes at 6 MiB | `88 77 66 55 44 33 22 11` |
| same at physical 0x100 (`0xdeadbeefcafef00d`) through KSEG0 and KSEG1 | identical, raw `0d f0 fe ca ef be ad de` |

So RAM is a plain byte array under a little-endian CPU, and RAM exists at
physical 0 and at 6 MiB, both reached by KSEG0 and KSEG1. The model has no
caches, so this says nothing about cache aliasing between the two segments.

Devices. A stub writes two 16 MiB pairs with `tlbwi`: PageMask `0x01ffe000`
(read back), EntryHi 0xc0000000 and 0xc2000000, EntryLo0 =
`(1<<62) | (pa>>6) | 0x17` (UC = 1, C = 2, D, V, G). Readback of EntryLo0 after
the second write: `0x4000000000200017`, so UC survives `dmtc0`/`tlbwi` with KX
clear. `dmtc0` was legal in kernel mode with KX = 0 (the feasibility note's
reading of manual p. 240 holds in the model).

| Read | Through TLB (UC=1) | Through xkphys 0x92... (KX set) | Through KSEG1 |
|---|---|---|---|
| Hub `PI_CPU_NUM` (+0x20), `ld` | 0 | 0 | 0xa1000020: reads node RAM, 0 |
| Hub NI status (+0x600000), `ld` | `0x3000021000000000` | same | 0xa1600000: RAM, 0 |
| Bridge ID (+4), `lw` | `0x6d20004c` | `0x6d20004c` | 0xa8000004: bus error (DBE, ExcCode 7, BadVAddr 0xa8000004) |

KSEG1 carries attribute 3 (memory), so it never reaches a widget; 0x08000004 is
past 128 MiB of RAM, hence the bus error. Observed. This matches the feasibility
note's reading; the contested real-hardware Linux observation is not touched.

Plain `mtc0` of a 64-bit register with bit 62 set, read back by `dmfc0`:
`0x4000000000040017`. **The model keeps UC for a 32-bit `mtc0`.** The manual does
not say what a 32-bit `mtc0` gives (feasibility note, section 2.2); do not rely
on this. NT's own refill cannot supply UC either way: its PTE is 32 bits and the
R10000 refill template loads it with `lwu` (requirements note, section 1.1), so
UC is 0 for any page NT maps (inferred). Device pages need HAL-written entries.

Byte order of what comes back (observed, hub `ld` vs a host big-endian read of
the same address): `0x3000021000000000` against `0x0000000010020030`, a full
`bswap64`. `lw` at +0 returns 0 and `lw` at +4 returns `0x30000210`, the
byte-swapped low half. **The little-endian low half is at +4, not +0**, which
contradicts the feasibility note's section 3 inference ("a little-endian CPU's
32-bit access to the low half is at offset 0"). That inference was about
hardware lanes; the model follows the address-invariance rule of the
[little-endian O2 design](../designs/o2-little-endian.md) instead.

## E4: Bridge `SYS_END` and PIO to PCI

Setup done by the stub through the mapped Bridge face, with every 32-bit store
byte-swapped so the device sees the intended value (observed to work: the host
reads BAR0 back as `0x10000000` after the stub stored `0x00000010`):

- IOC3 (device 2): config BAR0 = 0x10000000, command = 6, Bridge device(2)
  window = 0x1100, direct map = 0, IOC3 chip control = 0x0007ae5e, then bytes to
  the UART at IOC3 + 0x20178. Console capture (`-chardev file`):
  `"NT-LE O200 stub alive\r\nE"`. UART scratch round trip 0x5a, LSR 0x60.
- ISP1040 (device 0): BAR1 = 0x11000000, command = 2, window = 0x1110.

Configuration reads of the IOC3 (dword at CFG0(2) is `0x000310a9` read
big-endian by the host) taken **before** and **after** clearing `SYS_END`:

| Probe | Value, both before and after |
|---|---|
| `lw` +0 | `0xa9100300` (the byte-reversed dword) |
| `lhu` +0 / +2 | `0x0300` / `0xa910` |
| `lbu` +0..+3 | `00 03 10 a9` (big-endian byte order at the addresses) |
| `lw` +0x10 (BAR0) | `0x00000010` |

Bridge Control: the stub reads `0xff33007f` (a little-endian `lw` of the reset
word 0x7f0033ff), clears device bit 9 by clearing bit 17 of the swapped word and
stores it back. The host then reads `0x7f0031ff`. Bit 9 cleared, nothing else
moved. **The model stores `SYS_END`, and no PIO result changed.** Observed.

ISP1040, with `SYS_END` already clear (halfwords at raw offsets, host reference
read big-endian at the same addresses in brackets):

| Offset | `lhu` | Host ref |
|---|---|---|
| 0x70 | `0x5349` | `0x4953` |
| 0x72 | `0x0000` | `0x0000` |
| 0x74 | `0x2020` | `0x2020` |
| 0x76 | `0x2050` | `0x5020` |

Every value is the host's `bswap16`: the byte-array invariance rule, observed on
every width tried (8, 16, 32, 64 bit). Byte reads of the signature bytes at 0x70
and 0x71 return 0 in both views, a model fact about the ISP window I did not chase.

### What the model does, and what the specification's tables ask for

Where the model places bytes (read from `hw/pci-host/sgi-bridge.c`):

- Device windows and the inbound translated window (`sgi_bridge_pio_cycle`,
  `sgi_bridge_window_pio`, `sgi_bridge_pio_xlate_pio`): host byte k goes to PCI
  byte `k ^ (width - size)` with the bytes reversed when `DEV_SWAP` (device
  windows) or `CONTROL_MEM_SWAP` is clear; identity when it is set. That is the
  big-endian-system table (Appendix A, Tables 65 to 80).
- Configuration space applies `offset ^ (4 - size)` unconditionally
  (`sgi_bridge_config_address`).
- `CONTROL_BIG_ENDIAN` is defined and reset to 1; nothing reads it.

What the specification's little-endian tables say (Appendix A.2, Tables 81 to 96;
read from the Library OCR text, Tables 82 to 89 looked at, the rest by the O2
design's summary): with the swap bit clear a little-endian system has identity
lanes (Table 89, byte k to PCI lane k; 32-bit and 64-bit tables likewise), and
with swap set the lanes are reversed within the transfer (Tables 83, 84, 86, 87).
Together with `SYS_END` = 0, a stock little-endian PCI driver reads its registers
at natural offsets with natural values. Table lanes are OCR-read, not
cross-checked against the page images: **inferred**.

Changes the model would need to follow them (none made):

1. In the three PIO placement paths, make "identity" mean `swap bit == SYS_END`
   instead of `swap bit set`: for `SYS_END` = 0 and swap clear, no xor, no
   reversal.
2. In `sgi_bridge_config_address`, drop the `offset ^ (4 - size)` correction
   when `SYS_END` = 0. Whether configuration cycles follow `SYS_END` or the
   device swap bit is **unknown**; the specification text read does not say.
3. DMA (the swap-bit decision for direct and translated windows, around
   `sgi-bridge.c` line 1994): the same inversion, and the 64-bit word order of spec p. 99 ("if
   Crosstalk is little endian, bit[31:0] is the low addressed word"). Not run
   here; DMA to a little-endian CPU was not exercised at all.
4. The Bridge's own 32-bit registers sit at +4 in an 8-byte slot today. Where
   they sit for a little-endian system is **unknown**; leaving them at +4 is
   consistent with the rule and costs the HAL one swap per access.
5. Hub, IOC3 and ISP regions stay `DEVICE_BIG_ENDIAN` byte arrays under the
   invariance rule; the HAL swaps 64-bit Hub reads itself (a `bswap64` costs
   about ten R10000 instructions with no byte-swap opcode; inferred). A
   lane-based Hub (value-preserving 64-bit access, as the feasibility note
   argues for hardware) would remove that from the interrupt path; the spike
   did not try it.

Which option is right for NT: keeping the rule for Bridge breaks every stock PCI
miniport (inferred: requirements note, section 3, every device register access is
a plain load or store); implementing Appendix A.2 behind `SYS_END` is what the
chip is documented to do. This is the one place the little-endian O2 design's
"keep every client as it is" rule should not be copied.

## Handover and the stock PROM

### Where the stock IP27 PROM leaves the machine (observed)

The stock 6.156 payload was run on this build (`tools/launcher run prom --src ...
--machine origin200 --debug-build`, firmware `ip27prom.payload.bin`, run
stopped afterwards) to its System Maintenance Menu, then read with HMP:

| Item | Read |
|---|---|
| CPU | KX set, 64-bit: Status `0x24600080`, Config0 `0x6c11a785` (BE), PC in xkseg `0xc000000011c2954c`, console UART address in a register `0x9200000008620178` |
| Bridge ID / Control | `0x4c00206d` / `0x7f0043f8` (bit 9 set: big-endian system, clock and credit fields programmed away from reset `0x7f0033ff`) |
| Bridge device regs 0 to 3 | `0x18001082 0x18001084 0x18001086 0x18001005`, others as reset; the two ISP1040 and the IOC3 have PCI addresses assigned |
| ISP1040 dev 0 config | ID `0x10201077`, command `0x0006`, BAR0 `0x08200001`, BAR1 `0x08200000` |
| IOC3 dev 2 config | ID `0x000310a9`, command `0x0006`, BAR0 `0x08600000` |
| Low RAM at 0x1000 | `0x00000000 0x53435241 0x00000000 0x00000090 ...`: the ARCS signature in the second word, the 64-bit ARCS block the feasibility note describes |

The PROM needs no help from the HAL here: PCI is enumerated, console works,
RAM is mapped; the HAL inherits the Bridge programming and writes only what it
wants changed. The PROM's PCI memory addresses (0x08200000, 0x08600000) differ
from the spike's stub values; any HAL must read them from config space rather
than assume the PROM's. The observation was taken with a -O0 debug build, 64 MiB
RAM, at the menu; I did not read Hub registers or KLCONFIG.

### Big-endian shim handing over (observed in the model)

Second test, `be-to-le-handover`, no PROM: the image's big-endian side attaches
the console (config, window, UART), clears `SYS_END` with a big-endian
read-modify-write, writes `sd 0x1122334455667788` and `sw 0x0a0b0c0d` to RAM and
parks. The host then sets `x-restart-little-endian`; the CPU restarts at the
reset vector, takes the little-endian branch and, with no re-attach, prints on
the UART.

| Fact | Value |
|---|---|
| big-endian phase Config0 | `0x6c11a785` |
| Bridge control read from the big-endian phase, before / after the clear | `0x7f0033ff` / `0x7f0031ff` |
| little-endian phase Config0 | `0x6c112785` |
| same control word, read by the little-endian CPU (`lw`) | `0xff31007f` (the word `0x7f0031ff`, so the clear survived the restart) |
| IOC3 BAR0 | `0x00000010` (swapped `0x10000000`, so the assignment survived) |
| `ld` of the big-endian `sd` / `lw` +0x10 / `lw` +4 | `0x8877665544332211` / `0x0d0c0b0a` / `0x88776655` |
| UART capture | `"BE shim: console attached\r\nLE shim: took over, no re-attach\r\n"` |

So Bridge and IOC3 state, RAM bytes and console setup carry across a CPU-only
restart, and the little-endian stage sees RAM as the same bytes read with its
own order, each access reversed by its size. That is the byte-array view the
model gives; the feasibility note's hardware reading (every aligned 8-byte group
reversed, section 1.5) predicts a different thing for word accesses at +4, and
the model is not evidence for it.

**Translated-block flush, A/B observed.** Without `tb_flush__exclusive_or_serial()`
after the CPU reset the second stage never ran (its done slot stayed zero over a
120 s wait); with it the test passes in 4.9 s. That confirms the feasibility
note's hazard (section 5): blocks are not keyed on Config0.BE, so any model-side
mode switch must flush. Only this toggle was changed between the two runs.

On hardware the CPU-only restart has no known counterpart. A Hub reset clears
the Hub, memory configuration and Bridge state, so a shim using it would redo
the PROM's work (feasibility note, sections 1.2 and 1.4); that is unchanged and
unrun.

## Gap list for the Origin 200 under NT

"Stock" means a shipped NT 4.0 MIPS component used as is. "Adapted" means a shipped
component or a published design with a change. "New" means written for this
platform. Ratings are inferred unless a command is named; the driver inventory
is `nt4-mips-symbols-inventory.tsv` (debug-symbol names on the media, observed
there; the driver binaries themselves were not opened).

| Area | Need | Class | Notes |
|---|---|---|---|
| Kernel | R10000 path exists (PRId 9 template, 64 TLB entries) | stock | requirements note section 1; unrun on the model |
| ARC firmware layer | little-endian 32-bit SPB and calls | new | the PROM's is 64-bit; observed `ARCS` at 0x1004; unusable after the switch |
| Cache code | index sweeps, page hit operations | adapted | design from the R98B reading; no cache in the model, so unexercised |
| I/O mapping | wired TLB entries with UC from `dmtc0` | new | works with KX clear (E2); NEC's HAL uses KSEG1 and xkphys, which cannot reach a widget here; whether NT's TLB flush spares HAL entries is open (E7) |
| Interrupts | Hub `PI_INT_PEND` banks, Cause IP2 to IP5, IRQL tables | new | **not exercised in this spike**; IM7 (CP0 timer) handling as the R98B reading |
| Clock | CP0 Count/Compare, Hub RT counter as reference | new | not exercised |
| Calendar clock | M48T35 on the IOC3 byte bus | new | not exercised |
| PCI bus handler | Bridge config via type-0 windows, resource assignment | new | config PIO observed; the HAL must follow the PROM's addresses (above) |
| Bridge model | little-endian tables behind `SYS_END` | new (emulator) | section 4; required for any stock PCI miniport |
| Console | IOC3 16550, byte-wide stride 1 | adapted | byte access is order-neutral (observed); `serial.sys` with a memory-mapped resource is the stock option, `HalDisplayString` is new HAL code |
| SCSI | ISP1040 | stock driver, new bridge mode | `ql10wnt` symbols are on the media, so the driver exists for MIPS (binary unverified); registers need natural lanes, so section 4 changes first; DMA queue entries are little-endian in memory under a little-endian CPU, untested |
| Ethernet | IOC3 MAC | new | no NT driver exists; or a PCI NIC in an option slot (devices 5 to 7) with a stock driver (`dc21x4`, `amdpcn`, `ne2000` symbols on the media) subject to the same bridge change; model availability of such a card on `origin200` not tried |
| Keyboard, mouse | IOC3 PS/2 controller | new | not an i8042 register file (feasibility note), so `i8042prt` does not match |
| Graphics | none on the Origin 200 | adapted or none | a PCI VGA card in an option slot with `vga.sys` or a card driver needs BIOS-less init on a non-x86 host, **unknown**; the R98B HAL's x86 BIOS emulator is NEC-specific; serial-only is the fallback |
| Reset, power | Hub reset, L1 | new | not exercised |
| Multi-CPU | the second CPU parked by the PROM | not needed | single CPU assumed |

## Surprises worth keeping

- The model accepts a 64-bit read at the Bridge ID doubleword; the upper half
  returns all ones (`0x6d20004cffffffff` after swap). A reserved half answering
  is a model fact.
- Hub `PI_CPU_NUM` reads 0 for CPU A.
- KSEG1 reads beyond RAM take a DBE, so a HAL probe through KSEG1 faults rather
  than reading zeros.

## Not done

- No interrupt, timer or DMA path was exercised, in either byte order.
- E5 only in part (read-only `ld` and `lw` at both halves of NI status; no store).
- E6 not run (no shim loaded through the PROM); the PROM state above was read at
  its menu, not from a loaded shim.
- E7 needs the kernel study.
- R12000, multi-CPU, multi-node and product-profile (full 1.5.x) variants not tried.
- Stock `ql10wnt.sys` was not obtained or run; "exists" rests on its symbol entry.
- `checkpatch` was not run on the spike.
- Everything here is the model. No physical system was touched.

## Housekeeping

Sources: this repository's research notes and designs named in the task,
the R10000 manual references they cite, the Bridge ASIC specification rev 4.0
(OCR through the Library, tables 82 to 89), and the shipped stock PROM run as
a black box. No restricted source, leaked source or research kernel was opened.
Scratch was the ambient `tmp` under the throwaway root; the PROM run was stopped
and the worktree released.
