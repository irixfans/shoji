# Spike: little-endian start on the Indy and Indigo2 in iris

Status: throwaway spike, unreviewed. Emulator only; no SGI hardware was touched.
Companion to [the IP22/IP28 feasibility note](ip22-ip28-feasibility.md), which
this spike tests (its experiments E1 to E4 and the RAM-at-zero question).

Ratings: **observed** (seen in a run or in a shipped image during this spike),
**established** (a published specification states it), **inferred** (follows
from cited facts), **unknown**. Every "observed" run result is a result of the
iris model, not of hardware.

## Headline

- E1, E2, E3 and E4 all work in iris on both IP24 (Indy) and IP22 (Indigo2).
  The stock 5.3 PROMs flip a little-endian start back to big-endian exactly as
  the static read said (E1). A PROM whose reset path is patched in 3 words plus
  a stub area hands off from a big-endian stub to a little-endian program that
  prints over the serial console (E4).
- The mechanism is therefore sound at the level the emulator can show. Whether
  the real MC and CPU board behave the same is not shown by this spike (see
  "What this does not show").
- CPUCTRL0 endian bit, 17 versus 18: **not settled** by anything that
  executes (see below). WR_ST at bit 16 is settled.
- RAM at physical 0: iris accepts it, the MC spec does not rule it in or out.
  **Unknown on hardware** (see below). This decides whether NT's loader at
  0x80600000 can ever have RAM under it.

## What was changed

Branch `spike/indy-le-endian` on origin (the iris repository),
local worktree branch `indy-le-spike`, based on upstream/main `6b6c8cea2`.
Head `6032ad369`. No pull request. Three commits, +220 lines in 7 files
(166 of them the patch generator):

| Change | Where |
|---|---|
| CPU boots with `Config.BE` taken from CPU-config EEPROM word 0 bit 10 (0 = little-endian); `Config.BE` is also rewritten on every soft reset | `src/cpu/mips_core.rs` (`apply_reset_endian`, two process-wide statics), `src/machine.rs` |
| Writing CPUCTRL0 with WR_ST (bit 16) reads EEPROM word 0 again before the CPU is reset; WRST (bit 19) does not | `src/dev/mc.rs` |
| Optional lane mirror when little-endian: byte accesses use address ^ 3, halfwords ^ 2, doublewords swap halves. Word accesses unchanged. Sub-word only: LB/LBU/LH/LHU/SB/SH/LD/SD through `read_data`/`write_data` | `src/cpu/mips_exec.rs` |
| `IRIS_SPIKE_PROM_PATCH=FILE` patches the in-memory PROM image from "offset word" lines; the stored image is untouched | `src/dev/prom.rs` |
| `IRIS_SPIKE_EEPROM_LE=1` seeds EEPROM word 0 to 0x7bff (0xffff with bits 15 and 10 cleared); `IRIS_SPIKE_LE_LANES=1` turns the lane mirror on | `src/machine.rs` |
| `spike:` lines on stderr for EEPROM word writes, WR_ST/WRST, CPU resets and MEMCFG0 writes | `eeprom_93c56.rs`, `mc.rs`, `mips_core.rs` |
| Patch generator: tiny assembler plus the two stubs and a RAM probe. It contains only words written for this spike, no PROM bytes | `examples/indy-le-spike/mkpatch.py` |

No PROM bytes are committed. The PROMs are iris's embedded images (hashes
equal the registry: IP22 `7b3eb338...b08b6cd8a`, IP24 `333a0b2e...b86ae`).

Not done: instruction-level little-endian beyond the eight sub-word handlers
(LWL/LWR/SWL/SWR, LDL/LDR/SDL/SDR, LDC1/SDC1, LL/SC and friends are not
mirrored, so this is not a usable little-endian CPU); the JIT (the build has no
`jitv2`, so everything below ran in the interpreter; the JIT's inline memory
fast paths would need the same mirror); snapshots; the MC's own LITTLE bit;
HPC3 and DMA byte order.

## Build and run

```
tools/build-env/iris-build --src <iris worktree>   # loop profile, release
```

Run directory had a 64 MB empty `scsi1.raw`, an empty `cdrom4.iso` (iris
refuses to start without the configured disks) and a config of `headless`,
`no_audio`, `banks = [128, 128, 0, 0]` and private ports. The PROM then uses
the serial console on its own when no Newport is fitted, so the serial log is
the console. Common prefix below:

```
B=.../targets/indy-le-spike/release/iris
$B --config min.toml --machine indy_ip24 --serial-log X.log      # or indigo2_ip22
```

## E1: does the stock PROM flip a little-endian start back (observed: yes)

```
IRIS_SPIKE_EEPROM_LE=1 $B --config min.toml --machine indy_ip24 --serial-log e1.log
spike: cold start, EEPROM word0=0x7bff, CPU little-endian
spike: CPU reset, Config=0xc00483 (BE bit 0), lane mirror false
spike: CPU EEPROM write word 0x00 = 0xffff
spike: MC CPUCTRL0 write 0x10000: WR_ST, EEPROM word0=0xffff, restarting big-endian
spike: CPU reset, Config=0xc08482 (BE bit 1), lane mirror false
```

Console after the restart (90 s run): "Running power-on diagnostics...", "System
Maintenance Menu", options 1 to 5, "Option?". Same trace and console on
`--machine indigo2_ip22` (built-in 5.3 Rev E). The unseeded baseline reaches
the same menu with `Config=0xc08483` and no EEPROM write. So the PROM's own
routine XORed word 0 (0x7bff to 0xffff, mask 0x8400), wrote 0x10000 to MC offset 0
(in this PROM through the even word address) and the CPU came back big-endian.
This confirms feasibility note section 1.4 and blocker B1 in the model.
The Config write the PROM does early (K0 field only) cannot change bit 15: iris
masks Config writes to the low 4 bits, and the PROM's value has bit 15 clear.

Limit: this tests the PROM against iris's EEPROM, not against hardware.

## E2: a big-endian program restarts the CPU little-endian (observed: yes)

The restart is triggered by the PROM's own flip routine called from a
big-endian stub, so E2 and E4 share one run (below). The EEPROM write appears
in the trace as `CPU EEPROM write word 0x00 = 0x7bff` (the value is the same
XOR run in the other direction), followed by WR_ST and a reset with `Config`
bit 15 clear.

## E3: minimal little-endian CPU mode (observed: works for the test program)

The lane mirror is what lets sub-word accesses behave little-endian. The test
program writes the bytes 'O' then 'K' at consecutive addresses in RAM, loads
the word, and prints `lanes=LE` if the low halfword equals 0x4b4f. With the
mirror on it does; with it off (`IRIS_SPIKE_LE_LANES` unset) the same program
prints `lanes=BAD`, so the check discriminates. Serial registers are reached
through byte stores; iris's IOC masks the low two address bits, so the mirror
is invisible to it (inferred: devices that decode byte lanes would see the
mirrored address, which is the intent).

```
== no mirror ==
spike: CPU reset, Config=0xc00482 (BE bit 0), lane mirror false
LE program: Config.BE=0 marker=kept lanes=BAD
```

## E4: end-to-end hand-off with a patched PROM (observed: works, both boards)

Patch, described in words (IP24 and IP22 share the reset-path layout; the
instruction word offsets below are the same in both images):

1. The reset vector jumps to the common start at image offset 0x3c0. After it
   sets Config, it tests Config bit 15 at offsets 0x3e8 to 0x3ec. Patched:
   - offset 0x3f4 (the call to the flip routine on the little-endian branch)
     becomes a jump to a little-endian entry in free image space;
   - offset 0x3fc (first word of the big-endian continuation) becomes a jump
     to a big-endian stub there, and offset 0x400 (its delay-slot partner) a
     no-op. The stock PROM never runs.
2. Free space: IP24 0x7fa00 (1536 bytes of 0xff), IP22 0x7c000 (about 17 KB of
   zeros). The stub plus program is 363 words (1452 bytes) and fits IP24's gap.
3. Big-endian stub: writes MEMCFG0 = 0x7f207f40 (the value the stock PROM ends
   with, taken from a trace of its writes, see below), stores a marker word in
   RAM at physical 0x08000000, calls the PROM's own flip routine (IP24
   0xbfc0a810, IP22 0xbfc01f00), then spins.
4. Little-endian entry: initialises serial channel B (WR5 transmit enable),
   reads Config bit 15, checks the RAM marker, runs the lane test, prints one
   line, spins.

```
IRIS_SPIKE_PROM_PATCH=patch.txt IRIS_SPIKE_LE_LANES=1 $B --config min.toml --machine indy_ip24
spike: PROM image patched from .../patchip24.txt
spike: cold start, EEPROM word0=0xffff, CPU big-endian
spike: CPU reset, Config=0xc08483 (BE bit 1), lane mirror false
spike: MC MEMCFG0 write 0x7f207f40
spike: CPU EEPROM write word 0x00 = 0x7bff
spike: MC CPUCTRL0 write 0x10000: WR_ST, EEPROM word0=0x7bff, restarting little-endian
spike: CPU reset, Config=0xc00482 (BE bit 0), lane mirror true
LE program: Config.BE=0 marker=kept lanes=LE          <- serial console
```

`--machine indigo2_ip22` with the IP22 patch gives the identical trace and
line. Without the patch the same EEPROM state is flipped back (E1), so the
patch is what lets the little-endian start survive. `marker=kept` shows RAM and
MEMCFG survive WR_ST in the model (the model does not clear RAM on WR_ST; the
MC spec says refresh continues during WR_ST, established).

What a real hand-off patch needs beyond the spike: keep the stock boot as the
default and branch to the hand-off only when a marker is present (the spike
replaces the whole big-endian path, which is fine for a test and not for a
product); and because the stock PROM would otherwise overwrite CPUCTRL0 with a
constant (0x3c002014 plus a field in bits 20 to 24) at offset 0x47c (observed), a hand-off must not run that code
or must preserve the endian bit across it.

## CPUCTRL0 bit position (WR_ST settled; endian bit not settled)

| Source | Bit 16 | Bit 17 | Bit 18 | Bit 19 |
|---|---|---|---|---|
| MC spec, section 5.1 (held in iris `docs/datasheets/indy/mc.pdf`) | WR_ST | reserved | LITTLE | WRST ("does not reread the EEROM") |
| Linux `arch/mips/include/asm/sgi/mc.h` | WRESETPMEM | LENDIAN | WRESETDMEM | not named |
| Stock PROM, both boards | writes 0x10000 to restart | never touches | never touches | never touches |

- Bit 16 is WR_ST: spec, Linux and the PROM's own restart write agree
  (established, observed).
- The PROM never sets or tests bits 17 to 19. The routine that writes
  CPUCTRL0 early in boot (offset 0x47c) assigns the constant 0x3c002014 or'd with
  a field in bits 20 to 24, so bits 17 to 19 are written clear; I found no other store of those
  bits in either image by scanning for the relevant immediates near MC
  addresses (observed; linear scan, not a proof of absence).
- Linux defines LENDIAN but never uses it (a Library search of the `linux`
  roots found only the header definitions); the Linux definitions of bit 18 and
  19 differ in meaning from the spec's. So no executing software settles it.
- Ranking (inferred): the spec is the only source that documents the function in
  prose (the BIG/LITTLE pin, "automatically set by the boot time initialization
  EEROM", and WRST's contrast with WR_ST on whether the EEPROM is re-read), so
  18 is the better-supported reading. This is not a verdict. The spike did not
  model the bit, so it neither confirms nor refutes either.
- Practical consequence: the spec says hardware sets the bit from the
  EEPROM's first bit. A little-endian shim should therefore not write a
  constant to CPUCTRL0 and should read-modify-write it, which is correct under
  either numbering. Only a capture of CPUCTRL0 on a real little-endian start,
  or a second MC document, settles the number.
- WR_ST re-reading the EEPROM: the spec describes WRST as the one that does
  not re-read, which implies WR_ST does, and the PROM relies on it (established
  by implication, software expectation). Not measured.

## RAM at physical 0 or covering 0x600000 (answer for the NT loader)

NT's boot loaders link at 0x80600000, which is physical 0x600000 through KSEG0.

- Spec (established): a MEMCFG bank's 8-bit BASE field is compared with
  physical address bits 29:22, so the field can name 0 (and bits 31:30 must be
  zero for main memory). The spec's CPU map, however, gives 0 to 0x7ffff to
  "System Memory Alias" (a mirror of 0x08000000), 0x80000 to 0x9ffff to EISA
  I/O space, and 0xa0000 to 0x07ffffff to EISA memory (about 128 MB). It does
  not say whether a bank whose base lies there is decoded before or after the
  map. Overlapping banks raise a bus error. Rating: **unknown**; documents do
  not settle it.
- What the stock PROM does (observed in a write trace): it sizes memory by
  moving banks around bases 0x80 (high memory at 0x20000000) and finishes with
  `MEMCFG0 = 0x7f207f40`, i.e. bases 0x20 and 0x40 (physical 0x08000000 and
  0x10000000) with 128 MB two-subbank parts. It never uses a base below 0x20.
  The Indy has no EISA; the Indigo2 has it (so the 0xa0000 to 0x07ffffff range
  is occupied on Indigo2 if fitted).
- What iris does (observed, a model): it takes the base as written. With a
  patched PROM that writes `MEMCFG0 = 0x7f000000` (bank 0, base 0, 128 MB), a
  write and read-back succeeds at physical 0x0, 0x80000 and 0x600000 on both
  IP24 and IP22, and fails at 0x08600000. With bank 0 at base 0 and bank 1 at
  base 0x20 (`0x7f007f20`) all four probe addresses read back. With the stock
  value `0x7f207f40` physical 0x600000 and 0x80000 fail and the 512 KB alias works.
  This shows only that iris's model is permissive; it is not hardware evidence
  (iris builds the mapping from the register without an EISA-memory decode).
- Consequence: on a stock memory map there is no RAM at 0x600000 (RAM is at
  0x08000000 and the first 512 KB mirror at 0). NT's non-relocatable loader
  would therefore need either the MC to honour a low base (unknown on real
  hardware; a hardware test would be a store/load at 0x600000 after writing a
  base-0 MEMCFG, which can be done from the same stub on an Indy) or the shim
  to rebase the loader, which is not mechanical. Until that test, treat "NT
  loads on an Indy" as blocked by RAM placement, not by byte order.

## What a real implementation needs

(inferred unless marked)

1. A byte-order hand-off that keeps SGI's PROM as the default: patch the same
   branch point as the spike, but go to the stock big-endian boot unless the
   shim's marker is present. The flip routine already exists in the PROM and
   is reusable (observed). Needs one PROM patch per image revision, applied at
   load time; no firmware gets redistributed.
2. A little-endian CPU in iris: the spike's sub-word mirror plus the unaligned
   (LWL/LWR/SWL/SWR, LDL/LDR/SDL/SDR), 64-bit atomics and FP load/store
   handlers, the matching inline paths in the JIT, user-mode `Status.RE` XOR,
   and save/restore of the mode. The process-wide statics in the spike should
   become per-CPU state fed by the MC's reset hook.
3. MC model: EEPROM bits drive the CPU's reset mode, a LITTLE bit that follows
   them (position pending the question above), WR_ST re-read versus WRST no
   re-read (spike has both), and the second endian bit (EEPROM bit 15 versus
   bit 10) kept consistent.
4. Devices under a little-endian CPU: HPC3 and DMA descriptor endian bits
   (HPC3's per-channel flag exists; the GIO_MISC descriptor bit is stored but
   unused), MC dual-address decode of registers (iris already accepts either
   word), IOC byte lanes. The spike exercised only the SCC and RAM.
5. A shim (big-endian) that loads the NT loader into RAM through the PROM's own
   services before the restart, and an ARC-style firmware layer after it (the
   feasibility note sections 7 and 8).
6. Resolution of the RAM-at-0x600000 question above.

## What this does not show

- Real MC, CPU module and EEPROM behaviour: EEPROM bit-banging is instant in
  iris; the real part has write cycles and the PROM's timing loops. WR_ST
  restart timing and whether the CPU module really re-reads bit 10 are not
  tested.
- That the Indy's R4600 or R5000 modules take their byte order from this EEPROM
  (the model gives every CPU the same rule).
- A usable little-endian CPU (see "Not done").
- The EEPROM bit-10 mapping: taken from the feasibility note's reading of the
  PROM's mask (0x8400); the EEPROM is the only model input, and the PROM never
  distinguishes which of the two bits mattered to it. Only bit 10 drives the
  model's CPU, and bit 15 is not checked anywhere.
- Hardware safety of the write: not evaluated.

## Sources and exposure

iris at `6b6c8cea2` plus the spike commits; the iris copy of the MC
specification (banner-marked published manual); Linux `asm/sgi/mc.h` via the
Library; the embedded PROMs, read with a MIPS disassembler on a linear scan
(no decompiled output is quoted). No restricted vendor source was opened. The
Library searches used the public `linux` roots only. NetBSD and MAME roots
could not be selected in the Library and were not read.
