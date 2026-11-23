# Independent review: Windy NT platform design

Reviewed: `docs/designs/windy-nt-platform.md` (574 lines, 49 KB), last changed in Launcher
`91c977c60b8`; checked out at `290e1e1a0aa` on the Launcher branch that first held these documents. Reviewer did not
write it. Model: Sonnet (broad platform design review). Nothing was built or booted.

Severity: **blocker** stops a milestone as written; **should-fix** is a wrong or missing fact or
a test that cannot decide its milestone; **nit** is wording or a cheap correction.

## Counts

| Severity | Count |
|---|---|
| blocker | 1 |
| should-fix | 11 |
| nit | 8 |

Verdict: the byte-order thesis is mostly right and well sourced, and the firmware chain matches
what both iris spikes did. One concrete contract is wrong (the `i8042prt` port layout), the
interrupt-controller registers are mis-filed as word registers, the hand-off leans on a
sentence the MC spec does not support, and four acceptance tests cannot fail on iris as it
stands. The document is about a quarter longer than it needs to be.

## What I checked, and how

- Specs, text-extracted from the Library cache `graphics/indy/`: MC (sections 1.3, 4, 5.1,
  5.6, 5.12, register map), HPC3 (1.4, 2.1, 2.3.1, 2.4, 2.5.2, 2.5.3, 3.0 map, SCSI, Ethernet and
  PBUS register definitions), IOC (4.1 to 4.6 register and bit tables, 2.5 levels), REX3 (4.1,
  HOSTRW table), plus `datasheets/sgi/indy/Dallas_1386_Indy.pdf` and
  `WD33C93A_Data_Sheet_and_Application_Notes_Nov1990.pdf` (skimmed only).
- chips `platforms/ip22/prom-software.md` at origin/main `b6b9bf88`: the page is byte-identical
  to the `07d75a13` the design cites.
- `spike-indy-endian-iris.md`, `spike-indy-nt-path.md` against the two spike branches, fetched
  into a scratch bare repo (`spike/indy-le-endian` `6032ad369`, `spike/indy-nt-path`
  `9123b407e95`; both exist on the forge, neither is in the local iris clone). Read
  `mips_exec.rs` (lane mirror, unaligned forms) and `mc.rs` hooks.
- iris `main` `d4fea4a20`, read only: `hpc3.rs` (DMA endian, SCSI control, RTC lane, EOX),
  `ioc.rs` (INT3, 8-bit register decode, command list), `mc.rs` (`read32`), `sgi_nvram.rs`,
  `z85c30.rs` (clock).
- `I8042PRT.SYS` from `NTWKS40A.iso` (`MIPS/I8042PRT.SYS`, sha256 `3e9a01e8...479f`) with the
  Library `i8042prt.dbg` symbols (function RVAs). Disassembled with the `re-toolchain`
  container's `mips64-linux-gnuabi64-objdump -m mips:4000 -EL`. Import table parsed by hand.
- Cross-read: `ip22-ip28-feasibility.md` (sections 3, 4), `arcs-vs-nt-arc.md` (6.3, 7, 10),
  `nt4-mips-requirements.md` (section map), windo2 section numbers the design cites (all exist).
  All relative links in the design resolve.

Not verified: Linux `sgi-ip22`, `sgiwd93`, `sgiseeq`, `newport_con` claims (the Library `linux`
root returned no hits for `sgiseeq`, and I did not fetch kernel trees), so every "software
expectation (Linux)" row is unchecked here. `framebuf.dll` was not disassembled. The Seeq 8003
register layout was not checked. Anything about the Indy MC, EEPROM or CPU module on hardware.

## Blocker

### B1. The `i8042prt` port contract is wrong: one range gives command = data + 1, not + 4 (5.3, 5.6, 9, risk 4)

Design 5.3 says the stock driver "derives the command register from the data base", that the
PC layout is "4 apart" and that "both point at an offset of 4, which is the IOC's layout", and
5.6 gives the keyboard node one Port range at `0x1fbd9840`, length 8, accessed at `+0`
and `+4`.

The binary says otherwise. The configuration callout `I8xKeyboardPeripheralCallout` (RVA
`0x5d10`) copies each type-1 (Port) descriptor from the tree into `PortList[count++]`. After
the walk (`0x5f20` to `0x5fb8`):

- count 0: fills defaults;
- **count 1: it sets `PortList[0].Length = 1`, copies the descriptor to `PortList[1]` and does
  `PortList[1].Start.low += 1`** (`0x5f84`, `0x5fa8`, `0x5fb0`). One range means data at
  `base`, command at `base + 1`. This is the Jazz layout, which is why the magnum trace's single
  `0x80005000` length `0x1000` range works;
- count 2: sorts ascending (`0x5fc0` to `0x6038`), so the lower address is data and the higher
  is command.

The accessors use byte loads and stores at `+0` of each mapped base (`I8xGetBytePolled`,
`0x16b0`: `lbu 0(DataAddress)`, `lbu 0(CommandAddress)`). `HalTranslateBusAddress` then
`MmMapIoSpace(translated, Length, FALSE)` runs per port (`0x3f44` to `0x3fe4`), with a port
Flags bit 0 (`CM_RESOURCE_PORT_IO`) set selecting "I/O port" instead of a map. So the as-written
tree would put the command register at `0x1fbd9841`, and on an LE CPU a byte at `+1` reaches
bits 15:8, not the 8042.

Effect: milestone 6's "scripted key passes the licence" fails with the tree as specified, and
the "one test per unknown" entry for the `i8042prt` command offset tests the wrong thing.

Fix: give `pckbd` and `pcms` **two** Port descriptors, `0x1fbd9840` and `0x1fbd9844`, length 1
each, Flags 0 (memory), and state that data must be the lower address. Change 5.3's verdict
from "inferred" to "observed in the shipped binary" for the register layout. Keep the
fallback port driver for the shared-interrupt question below, which the disassembly does not
settle.

Related, same function: the callout forces the interrupt descriptor's Share disposition to 1
(exclusive) for non-MCA buses and then passes the raw byte as `IoConnectInterrupt`'s
`ShareVector` (`0x4524`, `0x45f4`), so any non-zero value shares. The design says its tree marks
both interrupts "shared"; the driver ignores that. Two ISRs on one vector then depend on the
kernel's chained dispatch and on each ISR returning FALSE for the other device's byte (the
keyboard ISR tests status `& 0x21 == 1`, `0x222c`). Plausible, untested; milestone 6 should
assert it with a mouse byte.

## Should-fix

### S1. INT3 and the other IOC registers are 8-bit, not "word registers" (3, 4.2)

Section 3 lists "HPC3, INT3, REX3 word register: `read32`/`write32`, value as is" and the
bullet says "HPC3, REX3, INT3 and DMA descriptors are 32-bit words". INT3 is inside the IOC
(0x1fbd9880..0xac); the IOC spec gives every register as bits 7:0. HPC3 2.1 says PBUS external
registers are "replicated to fill the word, e.g. four copies of the same 8 bits", so a
`read32` of Local0 status returns `0x0b0b0b0b`, not `0x0b`. The feasibility note (section 3
table) says exactly this: "8-bit registers on 32-bit boundaries ... Word access is wrong". The
demultiplexer ("read local status, AND with the mask shadow, serve the highest set bit") would
find bit 31 on hardware.

iris hides it: `Ioc::read32` returns the byte zero-extended (`ioc.rs` `read32`), so every
emulated test passes. Fix: INT3, the 8254, SCC, 8042, panel, system ID and the reset registers
use `dev8`; reserve `read32`/`write32` for HPC3 and REX3. Add to section 8: IOC `read32` must
replicate.

### S2. "`WR_ST` leaves RAM and MC untouched (established, MC 5.1)" is not what the spec says (4.8, 7.2, 8.3)

MC 5.1 says `WR_ST` resets the R4000 "without resetting any of the other chips and **most of
MC**". The design reads that as the whole MC. The restart path depends on it three ways:
`MEMCFG` must still map the base-0 bank so the marker page is reachable; the reset hook runs
before any PROM code can re-establish memory; and the spike's iris model clears nothing, so it
cannot show a difference. If `MEMCFG` is among the "most of MC" that is reset, restart
(milestones 7 and 8) loses all RAM at the reset vector.

Fix: downgrade to **unknown**, list it in section 10 beside risk 2, and have the hook rewrite
`MEMCFG` from constants held in the patch area before it reads the marker (so it holds either
way). Note: `SIN` (bit 9, "same effect as cycling power") has the same question for "Return to
PROM"; there the PROM re-sizes memory, so it is safe.

### S3. The single-bank remap hazard is bigger than code placement (7.2)

The design handles the stub's code vanishing by running the remap from the patch area (1.5 KiB
on IP24). On a one-bank machine (an Indy with one group of four SIMMs; how common that is I did not check) more disappears at the `MEMCFG` write:

- the stack and data the stub and the PROM's flip routine are using (all at `0x08xxxxxx`/
  `0x88xxxxxx`) become unmapped, so the patch code needs its own stack at the new address before
  the write, not just its own text;
- dirty primary-cache lines for the old addresses write back to nothing (the stub flushes
  first, but anything the PROM's EEPROM routines touch afterwards is a new line);
- `0xbfc01ff4` and `0xbfc02070` are called from the flip routine; neither was read for stack
  use (the chips page shows the flip routine keeping `ra` in `k1`, which suggests it avoids the
  stack, but the callees were not read for stack use).

None of this is exercised by either spike (both used four banks and moved one that held
no stack). Fix: add a one-bank run to milestone 2 (iris `banks = [64, 0, 0, 0]`), expected to
reach the layer, and list the stack as an explicit requirement of the patch code.

### S4. Four acceptance tests cannot fail on iris as it stands (3, 9, 8)

| Test (milestone) | Why it cannot fail on iris `d4fea4a20` |
|---|---|
| MC even-word addressing: system ID at `+0x18` against `+0x1c` (9, "one test per unknown") | `Mc::read32` does `offset & !4`, so both words answer. Section 8 item 3 calls this "done"; it means accepted, which is the opposite of a discriminating model |
| Final-EOX rule (milestone 5) | `hpc3.rs` has no model of the HPC3 last-byte erratum (HPC3 2.5.2); a chain without the extra descriptor passes |
| DMA endian bit (milestone 5, section 3 table) | iris swaps only 16-bit transfers; 8-bit SCSI and Ethernet ignore the bit; the design admits this (risk 13) but milestone 5's pass line still lists the DMA pattern as proof |
| Byte lane `+0` vs `+3` on IOC, SCC, SCSI (section 3 test) | the IOC, SCC and SCSI decoders drop the low two address bits, so `+0` and `+3` both work; only HPC3 battery RAM and EEPROM decode the lane (`offset & 3 == 3` after the CPU mirror) |

Fix: say per test which are host-only (recording backend: EOX rule, descriptor split, lane
choice per primitive) and which need an iris change, and put the iris changes in section 8
before the milestone that cites them. The battery-RAM lane test is fine; keep it as the sole
lane test on iris.

### S5. Milestone 4 has no way to "force local 0 and local 1 sources" (9, 8)

The `ioc` monitor command is `status | ticks` only; there is no injection. Local 0 can be
reached through a real source (`sendkey` raises keyboard on map bit 4 then local 0 bit 7);
local 1 has no real source I could find that an acceptance run can drive (I did not search
iris exhaustively for panel, AC fail or GP0 event hooks). Name the mechanism (a small `ioc raise <group> <bit>` command, listed in section 8)
or restrict the test to local 0 and defer local 1 to a driver that has one. Also: iris reports
the two 8254 timers as map-status bits 0 and 1 (`ioc.rs` `map_names`, `map_stat |= 1 << 0`),
which the IOC spec does not do (map status 3:0 are mappable inputs; the timers are separate
latched levels cleared by the Timer Clear register). Harmless for the HAL as designed;
record it as an iris deviation so a mappable 0/1 demux is not written against it.

### S6. Several acceptance numbers need the run harness the design lists last (9, 8 item 9)

Milestone 3 ("Count rate within 1 percent of iris's configured clock"), milestone 4 ("100
`tick` lines per RTC second within 1"), milestones 6 to 8 (golden crop and frame hashes) all
depend on deterministic runs, which section 8 item 9 lists as an iris need with no owner. The
RTC second and Count/Compare may run from different time sources in iris (the PIT and DS1x86 are
cycle-counted under `ci_clock`, commit `a9f651e66`; I did not check Count/Compare); without a shared
cycle-count clock the 100-ticks test will flake. State that these tests wait for the harness, or restate
them against iris's `ci_clock` cycle-counted timers.

### S7. Ethernet interrupts clear by writing `clrint`, not by reading the control register (4.2, 5.2)

4.2 says "HPC3 SCSI and Ethernet interrupts clear when their channel control register is
read". True for SCSI (`control` bit 0, HPC3 2.5.3 and the register text). The Ethernet reset
register (`0x1fb95014`) has `clrint` at bit 1: "writing a 1 clears all Ethernet interrupts
except rbo; reading gives the current status" (HPC3 3.2). `rbo` clears by a read of the
control register, which is the only part the sentence gets right. Later work, but the 4.2 table
is a contract: fix the sentence and add `clrint` to 5.2.

### S8. The SCSI start sequence omits `ch_reset` and `ch_active_mask` (5.1)

"Start: endian, direction, descriptor pointer, then active" leaves out two bits the spec makes
mandatory: `ch_reset` (bit 6) "is active upon power-on reset ... must be programmed to a 0
before the ch_active bit becomes active", and `ch_active` (bit 4) is writable only when
`ch_active_mask` (bit 5) is 0. A miniport that follows the design text writes active into a
channel still in reset. Add both. The citation "chip interrupts for itself (HPC3 2.3)" is also
loose: 2.5.3 lists only parity and XIE as HPC3 sources, and HPC3 has no SCSI interrupt input
pin (4.3 pin list), so the chip INT reaching INT3 local 0 bit 1 is board wiring, a software
expectation from Linux, not HPC3 text.

### S9. The design says two datasheets were not read, but both are in the Library cache (11)

"Not read: the WD33C93A and Z85C30 datasheets" while
`datasheets/sgi/indy/WD33C93A_Data_Sheet_and_Application_Notes_Nov1990.pdf` and `z85c30.pdf`
are present, and the IOC spec carries the VTI 82C42 and 8254 excerpts. The WD33C93A sheet has
the control-register burst-enable bit the design takes from Linux, and the SCC sheet settles
the time-constant formula that 5.4 marks unknown. Read both before milestone 5; cite them in
5.1 and 5.4; strike the sentence.

### S10. The byte-lane rating is stronger than the sources (3, risk 3)

Section 3 rates "a little-endian byte access at word offset `+0` reaches bits 7:0" as
**established** (HPC3 bit numbering and section 2.1). Those sections establish that external
devices sit in bits 7:0, that word accesses are endian-neutral, and that byte/halfword code is
endian-sensitive. They do not say which byte address maps to bits 7:0 for an LE CPU; that is
derived from the GIO64 endian bit and the MC's 1.3 byte-address figure, and the MC figure does
show LE byte 0 at bits 7:0. I agree with the conclusion (it matches the MC even-word rule and
the figure) but it is **inferred, strongly**, and risk 3 already says so. Regrade the sentence.
The REX3 support is only "supports both little-endian and big-endian addressing conventions";
REX3 registers are 64-bit pairs with the most significant word at the lower address (`HOSTRW0`
at `0x230`, `HOSTRW1` at `0x234`), so add: no doubleword stores to REX3, word stores only.

### S11. Length and over-engineering (whole document)

49 KB / 574 lines for a design whose first milestone is a banner. Cuts, in order of savings:

1. **4.4 classes B and C** (about 2.6 KB): the secondary cache, board-level cache and R4600
   errata matter only after IP24/R4400 works. Keep a 3-line pointer ("later: classes B, C").
2. **5.2 Ethernet and 5.4 serial driver detail** (about 2 KB): "after the desktop", not on the
   install path. One paragraph each. Keep only the serial text the HAL's `KdPort*` needs.
3. **Section 6 `nt-bindings` feature table** (2.3 KB): shared with windo2 and OrigiNT; link
   windo2 1.2 and state only what Windy adds (`scsiport`, `ndis`, `videoport`).
4. **4.6 EISA paragraph and the `ip22hw` `LANE`/`WORD_SWAP` constants** (section 3, "Two
   constants keep the choice one line each"): EISA is deferred, and a switch for a rule the
   design says is settled is a knob nobody should turn. Delete both; `Backend` with three
   implementations (MMIO, recording, iris trace) is enough machinery.
5. **Section 10**: 14 rows, 8 of which restate an "unknown" already in the text. Keep 1, 2, 3,
   4, 8 and add the new ones above; drop the rest.
6. **4.8 RTC paragraph and 7.3 "TXTSETUP identifiers"** (1.5 KB): the RTC year-pivot detail
   and the grammar belong in the milestones that touch them.

That removes about 8 to 10 KB without losing a decision.

## Nits

- **N1.** The volume-header directory names are 8 characters (public `sgivol`/`sgilabel`
  convention; not re-checked here), and `windy.cfg` is 9. Name it `windy.cf` or similar, and
  note the 15-entry directory limit when listing the stub, layer, loaders, RAM disk image and
  config (7.1).
- **N2.** 4.1 step 1: the IOC System ID bit 0 text says "'0' is Sapphire, '1' is Full House".
  The design reads "clear means Indy"; state the Sapphire = Indy mapping or cite where it is
  made.
- **N3.** The PROM page covers the 5.3 Rev E IP22 image; the IP24 flip routine at
  `0xbfc0a810` rests on the feasibility note and the spike trace, and the page itself says the
  IP24 code "was not compared here" (line 267). 7.2 cites both boards as "observed"; fine for
  the spike, but add which source each address comes from.
- **N4.** 5.6 tree entries should state the Port descriptor Flags (0 = memory), since
  `i8042prt` branches on it (see B1).
- **N5.** 2: the EISA I/O alias at `0x90000` to `0x9ffff` is in the MC map; the design table
  jumps from `0x80000` to `0xa0000`.
- **N6.** 7.3 Disks: the NT loader scans every SCSI disk's sector 0 for a signature; the
  volume-header disk will report as unsigned. Harmless; say so, because a reader will worry.
- **N7.** `windy.cfg` seeds only the boot variables the builder knew; setup's own
  `SetEnvironmentVariable` for `SystemPartition` is lost on a power cycle (arcs-vs-nt-arc 6.3
  says NT only makes that one call). State that the builder must pre-seed the final layout.
- **N8.** 8 item 4 says document base 0 as an "approximation" with a discriminating test
  "failing under the stock map". Good. Note the current spike value `0x7f207f00`/`0x7f402f60`
  also overlaps the Indigo2 EISA memory window (bank 1, 128 MiB at base 0), so the IP22 run
  must not use it.

## Answers to the six questions asked

1. **Byte order.** Backed for MC (even-word rule, established, MC 5), for HPC3 word registers
   and DMA steering bits (established, HPC3 1.4, 2.1, 2.3.1, 3), and the bit positions (SCSI
   control bit 1, Ethernet control bit 8, PBUS control bit 1, `des_endian` in misc bit 1) all
   check against the register text. Byte-lane `+0` is inferred, not established (S10). INT3 is
   misclassified (S1). iris does **not** implement the DMA half; it does the CPU-side lane
   mirror (byte `a ^ 3`, halfword `a ^ 2`, doubleword halves rotated, applied to RAM as well as
   devices), which is equivalent for software and which the design describes correctly.
2. **Interrupts.** Group and bit assignments match the IOC tables (local 0 bits 0 to 7, local 1
   bits 0 to 7, map bits 3 and 4 to 7), including keyboard map bit 4 and serial map bit 5, and
   polarity "always low" for both. The five levels match IOC 2.5. The vector numbers are the
   design's own choice and consistent between 4.2 and 5.6. The `read32` mistake in S1 and the
   Ethernet clear in S7 are the findings.
3. **`i8042prt`.** Not with one range of length 8 (B1). Yes, in all likelihood, with two Port
   descriptors; the byte accessors and the mapping path are compatible with `LANE = 0`.
4. **SCSI and Seeq.** Offsets in 5.1 and 5.2 check against the HPC3 map (SCSI at `0x1fb90000`,
   chips at `0x1fbc4000` and `0x1fbcc000`, Ethernet at `0x1fb94000`, `0x1fb96000`, reset
   `0x1fb95014`, Seeq `0x1fbd4000`, battery RAM `0x1fbe0000`). The EOX erratum is correct and
   correctly cited (HPC3 2.5.2, "tack on an extra DMA descriptor ... zero byte count"). The
   descriptor rules (three words, quadword aligned, no page crossing, byte count 13:0) and the
   Ethernet buffer rules (multiple of 8, 16-byte header, residual `RBC - (n + 3)`) match. Gaps:
   S7, S8. Seeq register-level detail unchecked.
5. **Firmware.** Two disks is the right call and consistent with arcs-vs-nt-arc 7. The NT
   variables outside the PROM block is right (18/28/12 byte fields). The single-bank hazard is
   real and under-specified (S3), and the `WR_ST` claim needs rating down (S2).
6. **Acceptance.** Milestones 1, 2 and 5's host half are concrete and passable. Milestone 2's
   "13 of 13" rests on the hive swap, which the spike did not test (its cause for the failure
   is "inferred, untested"); that is the largest single schedule risk and the design says so.
   Milestones 3, 4, 6 to 8 need S4 to S6 first.
