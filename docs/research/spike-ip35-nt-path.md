# Spike: a little-endian CPU and an NT-style I/O path on QEMU's Origin 300 and 350

Status: throwaway spike, not reviewed, not for landing. It repeats the
[Origin 200 spike](spike-origin200-nt-path.md) on the IP35 machines and answers
the emulator questions the [IP35 feasibility note](ip35-feasibility.md) left
open (its experiments E1 to E3). It says nothing about real hardware.

Ratings: **observed** means a command in this note produced it; **inferred**
follows from observations or cited material; **unknown** is open. "The model"
is QEMU's `origin350` machine (Bedrock node, PIC bridge, IO9 board with IOC4,
ISP12160 and BCM5701; R16000 part) and `origin300` (Bedrock node, XBridge, IO8
board with IOC3 and ISP12160; R14000 part). Both ran with one node.

Revisions: Launcher `dc3df46ecbd` (worktree base); QEMU base `31bd5b20a13` (`origin/sgi-origami`),
spike branch `spike/ip35-nt-path` at `8e4c3084f1f`. No pull request.

## Result

The path works in the emulator, with the same one hard finding as on the
Origin 200, and with three IP35-specific costs.

1. **Little-endian CPU.** Both machines run a little-endian stub from flash with
   KX clear. Config0 bit 15 reads clear (`0x6c9b2d85` on the R16000,
   `0x6c9a2985` on the R14000; the big-endian runs read `0x6c9bad85`). Observed.
2. **RAM.** RAM at physical 0 and at 6 MiB is reached through KSEG0 and KSEG1,
   but only after the stub writes the Bedrock memory configuration register;
   the register resets to zero and the model then answers no bank (the model's
   manual page says so; the stub always wrote it first, so I did not run the
   negative case). Observed with the write; the zero-reset is documented, not
   re-run.
3. **Device reach.** TLB entries written with `dmtc0` carrying uncached
   attribute 1 reach the Bedrock registers and the bridge; attribute 0 reaches
   the Hub special space and the L1 UART. KSEG1 reaches RAM, not I/O.
   Observed.
4. **PCI byte order is the blocker, again.** The PIC and XBridge models give a
   little-endian CPU byte-reversed values (and, on the PIC, mis-placed
   halfwords and bytes). Clearing bit 9 of the bridge control word, the
   documented system-endianness bit, changes nothing. A stock NT PCI miniport
   reads the ISP12160 identity as `0x77101612` instead of `0x12161077`.
   Observed. The XBridge specification does document a little-endian host
   mode behind that bit (section 4); no PIC specification is held.
5. **Interrupts, timers, console.** The CP0 timer, the Bedrock pending banks,
   the Bedrock real-time compare and a PIC-routed IOC4 interrupt all reach the
   CPU's Cause register under a little-endian CPU. IOC4 and IOC3 UARTs print.
   Observed. The L1 console is a framed protocol and printed nothing from raw
   stores (section 6).
6. **Handover.** A big-endian shim can hand over to a little-endian stage with
   a CPU-only restart; Bedrock memory configuration, PIC state, IOC4 state and
   RAM survive. This needed one fix beyond the Origin 200 spike (section 5).
7. **Drivers.** `ql10wnt.sys` matches PCI device `1020` only, not the ISP12160's
   `1216` (section 7). There is still no NT MIPS driver for any IP35 storage or
   network part (inferred; section 7).

## What was built

Branch `spike/ip35-nt-path`, one commit on the base above.

| File | Added | What |
|---|---|---|
| `hw/mips/sgi/sn-machine.c` | +44 | machine properties `x-little-endian` and `x-restart-little-endian` |
| `hw/mips/sgi/sn1-node.c` | +36 / -5 | CPU creation with BE clear; CPU-only restart |
| `hw/mips/sgi/sn1-node.h` | +3 | field and prototype |
| `tests/qtest/meson.build` | +1 / -1 | registers the test |
| `tests/qtest/sn1-little-endian-test.c` | +1031 | the stub and three cases (about 60 comment lines) |

Production lines +83 / -5, of which 5 are comments. No core QEMU file changed;
`o2.c`, `mace*.c` and `hw/pci-host/sgi-bridge.c` were not touched.
`checkpatch` was not run.

| Switch | Effect |
|---|---|
| machine `x-little-endian=on` | every node's CPUs reset with `big-endian` off and mode bit 15 cleared in the catalogue's mode word, on both the R14000 and R16000 paths. Not hardware. |
| machine `x-restart-little-endian` (`qom-set /machine`) | CPU-only cold reset of every CPU: clears the BE flag, resets, clears the halt that `start-powered-off` re-applies, flushes translated blocks. Bedrock, bridge, IOC and RAM keep state. Not hardware. |

Run (Launcher worktree; on the committed revision the qtest printed
`3 subtests passed` in 3.44 s):

```
tools/launcher worktree new ip35-nt-path
tools/qtest --src <qemu worktree> sn1-little-endian-test
  ... qemu:qtest-mips64/sn1-little-endian-test OK   3.44s   3 subtests passed
```

The test prints probes to the meson log
(`build/meson-logs/testlog-qemu_thorough.txt`) and asserts only that the stub
finished, Config0 bit 15 is clear, and the handover strings arrived.

The fixture is one 1,476,264-byte flash image (the size the machines insist
on; the launcher's digest check is not in the qtest path). Word 0 is the same
two-way branch as in the Origin 200 spike: `beq $1,$1,+0x10` read big-endian,
`beq $0,$0,+0x2110` read little-endian, so each order takes its own branch.
Machine options: `origin350` needs at least 4 CPUs and `origin300` at least 2
(observed refusals: "min CPUs supported ... is 4" and "... is 2"). With no
PROM, every CPU starts at the reset vector; the stub parks CPUs 1 to 3 after
reading the Bedrock CPU number. A single-CPU NT therefore needs something to
park the others, which the stock PROM normally does (inferred).

## 1. The CPU, little-endian

| Probe | origin350 | origin300 | Reading |
|---|---|---|---|
| Config0 | `0x6c9b2d85` | `0x6c9a2985` | BE bit 15 clear. Observed. |
| PRId | `0x0f41` | `0x0f24` | R16000 2.1 and R14000 2.4. Both are implementation `0x0f`, so NT's kernel takes its generic R4000 path, not the R10000 one (inferred from the [requirements note](nt4-mips-requirements.md), section 1). |
| Status after the stub sets `0x00400000` | `0x00400000` | same | KX, SX, UX clear. Observed. |
| `lw` / `ld` at KSEG1 `0xbfc00400` | `0x3c16a020` / `0x36d600003c16a020` | same | the stub's own first instruction, read back as a little-endian word. Flash is an instruction stream, byte-invariant. Observed. |

The reset vector at `0xbfc00000` is reachable through KSEG1 on IP35 (the stub
runs from it), so the model's reset window works for a little-endian fetch.
Observed.

## 2. RAM and device reach with KX clear

### RAM

The Bedrock memory configuration register is at Hub register `+0x780008`. The
stub writes `0x53` (origin350: bank enables 3, size code 5, 1 GB) or
`0x33` (origin300: size code 3, 256 MB) through the I/O-attribute window, byte-swapped. Read back
by a little-endian `ld`: `0x5300000000000000`; a big-endian reference read
returns `0x53`. Observed.

| Access | Result (both machines) |
|---|---|
| `sd` `0x1122334455667788` at KSEG0 `0x80600000`, `ld` at KSEG1 `0xa0600000` | `0x1122334455667788` |
| `lw` at +0 / +4, `lbu` at +0 | `0x55667788` / `0x11223344` / `0x88` |
| host raw bytes at 6 MiB | `88 77 66 55 44 33 22 11` |
| same at physical `0x100` (`0xdeadbeefcafef00d`) through KSEG0 and KSEG1 | identical; raw `0d f0 fe ca ef be ad de` |

RAM is a plain byte array under a little-endian CPU, exists at physical 0 and
at 6 MiB, and both views agree. Observed. The model has no caches, so nothing
here tests aliasing between KSEG0 and KSEG1. RAM above 512 MiB was not probed.

### Devices

The stub writes 16 MiB TLB pairs with `tlbwi` (`PageMask 0x01ffe000`,
EntryLo0 = `(uc << 62) | (pa >> 6) | 0x17`). `EntryLo0` reads back as
`0x4000000000040017`, so the uncached attribute survives `dmtc0` and `tlbwi`
with KX clear. Observed.

| Space | Physical | Attribute | Probe | Result |
|---|---|---|---|---|
| Bedrock PI | `0x01000000` | 1 | `ld` CPU present (+0x40) | `0x0100000000000000` (the value 1, swapped) |
| Bedrock II | same | 1 | `ld` widget ID (+0x400000) | `0x6c00112c00000000`; big-endian reference `0x2c11006c` |
| Bedrock LB | same | 1 | `ld` (+0x600000) | `0x6c20012300000000`; reference `0x2301206c` |
| same, through xkphys with KX set | | | `ld` widget ID | same as the TLB read |
| same, through KSEG1 `0xa1400000` | | | `ld` | `0`: RAM at physical 20 MiB, no bus error |
| bridge widget 15 | `0x0f000000` | 1 | see section 3 | |
| Hub special, remote | `0x30000000` | 0 | L1 UART status (+0x80 + 5*8) | `0x6000000000000000` |
| Hub special, local | `0x10000000` | 0 | same offset | same: the model decodes both forms |

All observed. Two conclusions, both **inferred** and unchanged from the
feasibility note: a 32-bit KSEG1 address never selects I/O on IP35, and no page
NT's refill builds can carry the uncached attribute (its PTE is 32 bits and the
refill uses `lwu`), so every device page needs a HAL-written entry.

**Byte order of Bedrock registers.** Every doubleword read returns the byte
reversal of a big-endian reference read (`0x6c00112c00000000` against
`0x000000002c11006c`). The model puts the register into the little-endian value
as bytes in address order, as in the Origin 200 spike. The feasibility note
argues hardware carries the doubleword value through instead; the model is not
evidence for that. The HAL swaps through one accessor either way. Observed for
the model.

**Narrow Hub accesses.** An `lw` at `+0x400004` took a data bus error (ExcCode
7). The model accepts only aligned 64-bit accesses and, as a documented
exception, 32-bit reads of the real-time counter halves. `lw` at `+0x30100` and
`+0x30104` returned `0` and a byte-swapped count, so the HAL may read the
counter as two words. Observed.

**Two mappings agree.** A read through a TLB entry (attribute 1) and the same
read through xkphys with KX briefly set return the same value, so the two
mechanisms in the [OrigiNT design](../designs/origint-nt-platform.md)
(section 4.3: a KX window, and HAL-written wired entries 3 and 4) both work on
IP35 with the same code as on the Origin 200. The attribute is the only thing
that differs between the Bedrock (1) and the Hub special space (0). A PIC head
spans 8 MiB with windows from `0x200000`, so the wired entries need large pages
or several entries. Whether NT's TLB flush spares them is the open question
(E7) the Origin 200 note already named. Inferred.

## 3. PCI configuration and device access in little-endian

### What the PIC model does (origin350)

Identity words, read through the I/O-attribute mapping at widget 15:

| Probe | Little-endian `lw` | Big-endian reference | Reading |
|---|---|---|---|
| bridge ID, `lw` at +4 | `0x4920103d` | `0x3d102049` | PIC part `0xd102`, revision 3 (the word is manufacturer `0x024`, part, revision 3). Observed. |
| bridge ID, `ld` at +0 | `0x4920103d00000000` | `0x3d102049` | the PIC answers a 64-bit read; the 32-bit register sits at +4. Observed. |
| widget control, `lw` at +0x24 | `0x0f32000f` | `0x0f00320f` | reset value; bit 9 (system endianness) set. Observed. |
| config device 1, `lw` | `0xa9100a10` | `0x100a10a9` | IOC4, vendor `10a9`, device `100a`. Observed. |
| config device 3, `lw` | `0x77101612` | `0x12161077` | ISP12160. Observed. |
| config device 4, `lw` | `0xe4144516` | `0x164514e4` | BCM5701. Observed. |

Every value is the byte reversal of the register's number. A stock driver reads
its configuration words with natural byte positions and would see these reversed.

Narrow configuration reads of the IOC4 header (register `0x100a10a9`), taken
before and after clearing widget-control bit 9:

| Probe | Value, before and after |
|---|---|
| `lhu` at +0 / +2 | `0x0a10` / `0xa910` |
| `lbu` at +0 .. +3 | `10 0a 10 a9` |

A little-endian host with natural placement would read `lhu` `0x10a9` /
`0x100a` and `lbu` `a9 10 0a 10`. The model applies its big-endian rule
(address XOR `4 - size`) because it does not know the CPU is little-endian,
and QEMU's memory core then reverses the value as well. Both are the model's
placement; neither is a statement about hardware. Observed.

**Clearing the system-endianness bit does nothing.** The stub reads the control
word, clears bit 9 with a swapped read-modify-write and writes it back. The word
reads `0x0f30000f` afterwards (bit 9 clear, nothing else moved) and every
configuration probe above is identical. The same holds on the XBridge machine
(`0x0f32000f` to `0x0f30000f`; its configuration probes are identical). Observed.
Neither model reads the bit.

**Empty configuration slots.** A CPU configuration read of PIC devices 0, 2 and
5 (nothing fitted there) took a data bus error (ExcCode 7), not all ones. NT's
PCI bus handling probes empty slots, so a HAL must catch that exception. The
XBridge manual page says an empty device returns all ones; a qtest read of
empty XBridge devices 0, 2 and 3 returned `0xffffffff`, but the stub did not
read an empty slot on that machine. Observed for the PIC.

### IOC4 (origin350, config device 1)

The stub assigns BAR0 `0x04000000`, enables memory and master (command 6) and
points device window 0 at it. Readback: BAR0 `0x04000000`, command register
`0x0220_0006` (status `0x0220`). Observed, with every store byte-swapped so the
device receives the intended value.

| Probe | Result |
|---|---|
| UART 0 scratch round trip (store `0x5a`, `lbu`) | `0x5a` |
| UART 0 line status | `0x60` |
| console capture on the first IOC4 serial line | `NT-LE O350 IOC4 stub alive` |
| timekeeper bytes `+0x80000 + 0x7ff8` .. `+7` | `20 36 55 07 82 23 11 58` (control, seconds, minutes, hours, day, date, month, year; the date was the host's, 23 November 2026, and minutes and seconds differed between runs) |

Byte accesses to the UART window are order-neutral, so a stock 16550 driver
(or `HalDisplayString`) works over the IOC4 byte for byte. The clock bytes read
as the DS1744's registers and carry the host's date; that is the model's clock,
not hardware. Observed.

### ISP12160 (origin350, config device 3; origin300, XBridge device 1)

Window reads after assigning BAR1 and the device window:

| Probe | origin350 | origin300 | Big-endian reference |
|---|---|---|---|
| `lw` at +0 (id words) | `0x77101612` | n/a | `0x12161077` |
| `lhu` at +0x70 / +0x72 / +0x74 / +0x76 | `0x5349` `0` `0x2020` `0x2050` | same | `0x4953` `0` `0x2020` `0x5020` |
| `lw` at +0x70 | `0x5349` | `0x5349` | `0x49530000` |

The mailbox signature (`0x4953`, ASCII "IS") that a natural little-endian driver
finds in mailbox 1 at `+0x72` appears at `+0x70` byte-swapped. A stock miniport
reading mailbox 0 and mailbox 1 sees the wrong halves with the wrong bytes.
Same result as the Origin 200 spike on the ISP1040. An unaligned `lw` at `+0x72`
raised an address error (ExcCode 4), as the CPU requires; that was a bad probe,
not a device result. Observed.

### BCM5701 (origin350, config device 4)

BAR0 `+0` (the configuration-space alias) reads `0xe4144516`, the same
reversal as the config word. The miscellaneous host control word at `+0x68`
reads `0x00000501` where the big-endian reference is `0x01050000`; the chip
identification `0x0105` lands in the wrong half. Observed. Registers were not
exercised further.

### XBridge (origin300)

Identity `lw` at +4: `0x4920002d` (part `0xd002`, revision 2). A 64-bit `ld`
at +0 and +0x20 returned `0` in both the little-endian stub and a big-endian
reference read, so only the +4 half of each 8-byte register answers a read on
the XBridge model. IOC3 device 4 reads `0xa9100300` (reference `0x000310a9`);
its UART at `+0x20178` printed `NT-LE O300 IOC3 stub alive`, scratch `0x5a`,
line status `0x60`. The ISP12160 signature reads as above. Observed.

### What the XBridge specification says for a little-endian host

Read from the Library page images of the XBridge ASIC specification rev 0.5
(`sgi-xbridge-asic-spec-rev0.5.pdf`, pages 237, 240, 241, 249 and 250; the OCR
text was used to find them).

- The control register at offset `0x24` has a field `SYS_END`, bit 9, "System
  Endianess 1 = Big, 0 = Little", reset value 1 (Table 42, OCR line 6906; the
  register's own address is Table 134 on p. 250). Established.
- Appendix A has separate tables for a big-endian and a little-endian system,
  each for byte, halfword, word and doubleword data, to a 32-bit and a 64-bit
  PCI bus, with and without byte swapping (Tables 101 to 132). Established.
- The little-endian tables I read: with swapping off, the byte at processor
  address `a` goes to PCI byte position `a mod 4` and halfword and word values
  keep their bit order (Tables 125 to 127, p. 240 to 241); with swapping on the
  bytes of the transfer are exchanged (Table 118, 119, p. 237; Table 124,
  p. 240). Established for those tables. I did not read Tables 117, 120 to 123 or
  128 to 132 as images.
- The text on p. 201: if Crosstalk is little endian, bits 31:0 are the low
  addressed word and bits 63:32 the high one, the reverse of the big-endian
  rule. Established for the XBridge.
- Whether configuration cycles follow `SYS_END` or the device swap bit is not
  stated in the text I read. Unknown.

So the XBridge documents what NT needs: with `SYS_END` clear and swapping off,
a little-endian host sees natural byte positions. **No PIC specification is held.**
The PIC model's own page says so. Public Linux headers name a system-endianness
field in the common widget control word (the PIC model reuses it, bit 9, reset
`0x0f00320f`, and stores it), and SGI's Linux 2.4 IOC4 drivers run on a
little-endian Itanium behind the PIC and "enable byte swapping in the PIC" there
(Launcher `docs/datasheets/pic.md`, lines 451 to 457). That is
**inferred** evidence that PIC hardware supports a little-endian host. Whether
its mechanism is the same bit and the same tables as the XBridge is
**unknown**. The Origin 350 is the platform this project owns, so this is a
real hole.

Changes the models would need for a stock miniport (none made; the
[Origin 200 note](spike-origin200-nt-path.md) lists the same for the Bridge):

1. In the PIC's CPU access path, skip the XOR and the value reversal when
   widget-control bit 9 is clear and the CPU is little-endian. The model's byte
   placement is declared at region level as big-endian, so a little-endian
   view of those regions needs its own region or a value-preserving access;
   that is a modelling decision for whoever owns the PIC, not a spike edit.
2. The same for the XBridge, honouring `SYS_END` and the swap bits per
   Tables 117 to 132.
3. IOC4, IOC3, ISP12160 and BCM5701 are `DEVICE_BIG_ENDIAN` regions; each
   follows the bridge change. The IOC4 model already declares itself
   self-ordered (no address correction), which is the case a UART driver sees.
4. DMA: not run in either order. The PIC's direct-32 swap control has the
   opposite sense to the XBridge's in the model (its manual page flags this as
   an approximation), so a little-endian descriptor ring needs its own check.

## 4. Interrupts and timers

All on origin350 with Status.IE clear; the stub polls Cause. The same Bedrock
probes on origin300 gave the same results. Observed.

| Probe | Result |
|---|---|
| CP0 Count, 100 instructions apart | `0x0121e484` then `0x0121ff8a` (includes block translation time; no rate claimed) |
| Compare set 0x4000 ahead | Cause bit 15 (IP7) sets after about 4,900 of the 3,000,000 allowed loop iterations (Cause `0x801c`) |
| Bedrock mask 0 A bit 10 set, pending-modify set bit 10 | pending 0 reads bit 10; Cause `0x41c`, IP2 (bit 10) set |
| pending-modify clear bit 10 | pending 0 reads 0; Cause `0x1c`, IP2 clear |
| real-time counter 1.25 MHz: compare A at 1250, enable A | counter 202 then 1650 ticks around the pending; real-time pending A set; Cause `0x101c`, IP4 (bit 12) set |
| CP0 Count across that span | `0x00c75b73` to `0x00cd3eb1`, about 385,900 counts for 1,448 real-time ticks |

The Bedrock lines are the Cause bits for hardware interrupts 0 to 4 (IP2 to
IP6, bits 10 to 14): line 0 (pending bank 0) is bit 10 and line 2 (real-time
compare) is bit 12, as the Bedrock manual page says. The ratio above is about
270 counts per real-time tick; it comes from the model's virtual clock and
varies by run, so a HAL must measure it, and the model is not evidence for the
hardware ratio.

**A device interrupt end to end (origin350).** The stub programs PIC pin
destination 0 with level 11 and the Bedrock pending-modify address, sets the
pin's mode bit and enable, unmasks bit 11 in the Bedrock, enables the IOC4
serial interrupt source and sets UART 0's transmitter-empty enable. Result:
Bedrock pending 0 bit 11 sets (`0x0008000000000000` as the little-endian `ld`),
PIC interrupt status bit 0 and IOC4 serial pending bit 6 are set, Cause gets
IP2 (`0x410`). Acknowledging at the IOC4 and the PIC clears the pending bit;
writing the PIC force register sets it again without the device. So a
little-endian HAL can run the whole Bedrock, PIC, IOC4 interrupt chain; only
the values it writes need swapping. The XBridge interrupt path was not
exercised. Observed.

## 5. Handover and the stock PROM

I did not run the stock PROM in this spike (the Origin 200 note already shows
where it leaves the machine; the IP35 PROM's PCI and memory setup was not read
here). The handover is the same experiment as before, on the origin350.

The big-endian phase (a shim, as the PROM's loader would leave it) writes the
Bedrock memory configuration, assigns BAR0 of the IOC4, points the window at it
and prints `BE shim: console attached`. The harness then sets
`x-restart-little-endian`; the CPUs restart at the reset vector, take the
little-endian branch and, with no re-attach, print
`LE shim: took over, no re-attach`.

| Fact | Value |
|---|---|
| big-endian phase Config0 / little-endian phase Config0 | `0x6c9bad85` / `0x6c9b2d85` |
| memory configuration written by the shim | `0x53`, still in force (RAM readable by the little-endian stage with no write) |
| `ld` of the big-endian `sd` at 6 MiB / `lw` +0x10 / `lw` +4 | `0x8877665544332211` / `0x0d0c0b0a` / `0x88776655` |
| IOC4 BAR0 read by the little-endian stage | `0x00000004`, i.e. `0x04000000` swapped, so the assignment survived |
| UART line status after the restart | `0x60` |

Observed. One fix beyond the Origin 200 spike: **the first restart never ran**
(the test hit its 60 s limit). The CPUs are created with `start-powered-off`,
which re-halts a CPU on every reset, so the restart had to clear the halt as
well as reset. After adding that, the test passed. Between the two runs the only
handover change was that one; an unrelated qtest edit for the XBridge case went
in at the same time. The translated-block flush from the Origin 200 spike is
included and was not A/B-tested again.

On hardware a CPU-only restart has no known counterpart, as before. The
feasibility note's hard blocker (what drives the mode bit at reset) is
untouched by any of this.

## 6. Gap list for IP35 under NT

"Stock" means a shipped NT 4.0 MIPS component used as is; "adapted" means a
shipped component or published design with a change; "new" means written for
this platform. Ratings are inferred unless a command is named.

| Area | Need | Class | Notes |
|---|---|---|---|
| Kernel | generic R4000 path (PRId `0x0f`, not `0x09`) | stock, risk | R16000 has 64 TLB entries; the kernel seeds 48 and the HAL sets 64 as the R98B HAL does. R14000 and R16000 cache index operations are the HAL's. Unrun. |
| ARC layer | 32-bit little-endian SPB and calls | new | the PROM's ARCS is 64-bit big-endian and unusable after the switch |
| I/O mapping | HAL-written TLB entries with attribute 1 (Bedrock, bridge) and 0 (Hub special), or the KX window | new | both work with KX clear (section 2). How miniports get a mapped address for their registers without a PTE that can carry the attribute is the design's open item; not examined here. |
| Memory | write the Bedrock memory configuration, or inherit the PROM's | new or inherited | the model answers no bank until it is written (documented) |
| Interrupts | Bedrock pending banks to Cause IP2/IP3, masks per CPU | new | delivery and acknowledgement observed under a little-endian CPU (section 4) |
| Clock | CP0 Count/Compare on IP7 and the Bedrock real-time counter as reference | new | both observed working; the Count rate must be measured against the 1.25 MHz counter |
| Calendar clock | DS1744-compatible bytes at IOC4 `+0x80000` | new | byte reads work (section 3) |
| PCI bus handler | configuration through type-0 windows; empty slots take a bus error on the PIC | new | the HAL must guard every probe |
| Bridge model | little-endian placement behind widget-control bit 9 | new (emulator) | required for any stock PCI miniport; XBridge spec documents the tables, PIC spec not held |
| Serial console | IOC4 or IOC3 16550 UART, byte-wide | adapted | works now; serial.sys with a memory resource or `HalDisplayString` code |
| L1 console | L1 UART in Hub special space (64-bit accesses, low byte carries data) | new, expensive | raw character stores printed nothing; output must be framed requests. Do not use it for NT. `lw` on it takes a bus error. |
| SCSI | ISP12160 (both boards) | none | `ql10wnt.sys` matches PCI device `1020` only. See section 7. |
| IDE | IOC4 ATA | none | not modelled (the model implements only an optional task-file latch), and no NT driver |
| Ethernet | BCM5701 (IO9) or IOC3 MAC (IO8) | none | no NT MIPS driver for either; the media carries `dc21x4`, `ne2000` and `sonic` |
| Keyboard, mouse | IOC3/IOC4 PS/2 controller | new | not an i8042 |
| Graphics | none on these boards in the model's NT path | none | serial only |
| Reset, power | Hub reset, L1 | new | not exercised |
| Multi-CPU | parked CPUs | n/a | `origin350` needs 4 CPUs and `origin300` 2; without a PROM they all start at the reset vector, so the stub (or a shim) parks them by CPU number |

## 7. Storage and network drivers

I opened the shipped `ql10wnt.sys` from the Library cache
(`docs/library/cache/drivers/nt4-mips/ql10wnt.sys`, 35,056 bytes) as bytes only
(strings and a hex search; no disassembly). Observed:

- Its strings are `QLogic Corporation`, a driver version `2.13`, a copyright
  line "1994-1995", the PCI identifier string `10771020`, and the import
  `ScsiPortStallExecution`. No `1216` identifier and no `1077` followed by
  `1216` as a binary pair.
- So it claims vendor `1077`, device `1020` (ISP1020/1040) and not the
  ISP12160 (`1216`). It is a SCSI miniport (imports from `scsiport`).

Inferred: the ISP12160 is a newer dual-channel Ultra2 part with its own
firmware and command set, so even with a matching ID the driver would need
the 12160's microcode and mailbox set. The model presents `1216`, so
`ql10wnt` would not even attach. A stock NT 4.0 MIPS storage path on IP35
therefore needs either a new SCSI miniport for the ISP12160, or an emulator-only
labelled option that presents an ISP1040 identity (the model has
`qlogic-isp1040`); I tried adding a second one on the PIC head and QEMU
refused ("PCI: slot 5 function 0 not available ... reserved"), so that needs
model work, and I did not pursue it. The same applies to the BCM5701 and IOC3
network parts. No NT MIPS driver exists for IP35's other parts on the media
(`ncr53c9x`, `ncrc700`, `ncrc710`, `symc810`, `aic78xx` are for other SCSI chips).

## What did not run

- The stock IP35 PROM was not run; the PROM's own PCI assignment on IP35 was
  not observed.
- No DMA in either byte order; no queue or ring entry was built.
- No XBridge interrupt chain; no multi-node or other-than-node-0 address; no
  RAM above 512 MiB or above the first bank.
- No disk, SCSI command or network frame; the L1 framed protocol was not
  attempted; `ql10wnt.sys` was not disassembled or run.
- `checkpatch` was not run on the spike.
- Everything here is the model. No physical system was touched.

## Housekeeping

Sources: the research notes and QEMU manual pages named in the task; the
XBridge ASIC specification rev 0.5 (Library page images and OCR); the shipped
NT 4.0 MIPS driver `ql10wnt.sys` read as strings only; QEMU source for the
models' behaviour. No restricted source, leaked source or research kernel was
opened. Scratch lived under the throwaway root and is released with
`tools/launcher release`.
