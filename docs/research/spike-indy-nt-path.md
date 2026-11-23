# Spike: NT 4.0 osloader on a little-endian Indy under the stock PROM, in iris

Status: throwaway spike, unreviewed. Emulator only; no SGI hardware was touched.
Follows [the little-endian start spike](spike-indy-endian-iris.md) and tests the
Indy half of [the IP22/IP28 feasibility note](ip22-ip28-feasibility.md) against
[the NT requirements](nt4-mips-requirements.md) and
[the Jazz trace](spike-magnum-arc-trace.md).

Ratings: **observed** (seen in a run or file during this spike), **inferred**
(follows from cited facts), **unknown**. Every run result is a result of the
iris model, not of hardware. "Stand-in" means the host-side ARC emulation in the
spike code: it is emulator behaviour, not firmware, and is labelled wherever it
supplies something.

## Headline

- **RAM at physical 0 and 0x600000 works** in iris once a stub moves a bank
  there through MEMCFG, started by the *stock* IP24 5.3 PROM from a volume
  header. Byte, halfword, word, doubleword, unaligned word and unaligned
  doubleword stores and loads, plus a KSEG0 re-read, all pass at 14 addresses
  from physical 0 to 0x1bfffff0, in little-endian mode, on both R4400 and R5000
  models (observed). This shows the model is permissive, not that the MC is
  (unknown on hardware, as before).
- **NT's real osloader runs.** The ECOFF image loaded at its link address
  (physical 0x600000) in little-endian mode, printed "OS Loader V4.00", walked
  memory descriptors and the configuration tree, read the kernel, the HAL, one
  more file of NLS-table size and a 188 KB SYSTEM hive from FAT images, and sat
  through its "Press spacebar NOW" countdown (observed). It then stopped with a
  "missing or corrupt: \WINNT\system32\config\SYSTEM" report. Cause not found.
  It never reached `GetConfigurationData` or `FlushAllCaches`, so the kernel
  was not entered.
- **Everything the loader is given is a host-side stand-in.** No real firmware
  services, disk driver or console exist after the flip (inferred from the
  earlier spike; unchanged here).
- Driver and HAL gaps: nothing stock fits the Indy's SCSI, Ethernet, serial,
  display, timer or interrupt hardware; the keyboard is the one plausible reuse
  (table below).

## What was built

Iris branch `spike/indy-nt-path`, on current upstream main (`0303cde86`); the
previous spike's three commits rebased with no conflicts (observed). One new
commit on top, +1010 lines in 9 files: 577 in the ARC stand-in
(`src/spike_nt.rs`), 294 in the RAM test, the rest small. No PROM bytes and no
Microsoft files are committed.

| Piece | What it does |
|---|---|
| `examples/indy-nt-path/be_stub.s` | Big-endian ELF, loaded by the stock PROM (`boot -f dksc(0,1,8)stub` from the Command Monitor, typed over serial). Writes MEMCFG0 = `0x7f207f00` and MEMCFG1 = `0x7f402f60` (bank 0 stays at 0x08000000, bank 1 moves to 0, banks 2 and 3 at 0x10000000 and 0x18000000), executes `BREAK 1` to stage images, then calls the PROM's flip routine at `0xbfc0a810`. |
| `examples/indy-nt-path/le_hook.s` | Placed in the image's free area (0xbfc7fa00). One patched word at image offset 0x3f4 (the reset path's call to the flip routine) jumps to it. With the hand-off marker in RAM it loads registers from the block and jumps to the staged program; without it, it calls the flip routine and continues as the stock code did. |
| `examples/indy-nt-path/le_ramtest.s` | Little-endian RAM test, run from KSEG1. Prints Y or N per check per address over serial B. |
| `src/spike_nt.rs` | With `IRIS_SPIKE_NT=1`, `BREAK 1` stages the images and writes the hand-off block; `BREAK 0x40+n` is ARC vector slot n and is answered on the host, logging every call. |
| `src/cpu/mips_exec.rs` | Adds little-endian LWL/LWR/SWL/SWR and LDL/LDR/SDL/SDR to the previous spike's lane mirror, and the BREAK hook. |

Differences from the earlier spike: the stock PROM's boot menu and boot command
run, rather than its reset path being replaced for the big-endian side (the
reset-path patch is now 1 word plus a hook that falls back to stock behaviour;
the fallback was not exercised, because every run used the marker).
Interpreter only (no `jitv2` in this build).

Build and run used `tools/build-env/iris-build` (loop profile) and a Debian
image with clang and lld for the guest programs. The stub and test were
assembled with clang (mips3, o32) and linked with lld; `mkvh` from the iris
tree built the volume-header disk.

## 1. RAM per address and width (observed)

R4400 (default) and R5000 (`--cpu r5000`; Config 0x00c206f2) gave identical
results. Memory: banks 128, 128, 128 and 64 MB. Column letters are the test's
check names: b byte, h halfword, w word, d doubleword, u unaligned word
(SWR/SWL then LWR/LWL), U unaligned doubleword (SDR/SDL then LDR/LDL), k
KSEG1 store re-read through KSEG0.

| Physical address | b | h | w | d | u | U | k |
|---|---|---|---|---|---|---|---|
| 0x00000000 | Y | Y | Y | Y | Y | Y | Y |
| 0x00000400 | Y | Y | Y | Y | Y | Y | Y |
| 0x0007fff0 | Y | Y | Y | Y | Y | Y | Y |
| 0x00080000 | Y | Y | Y | Y | Y | Y | Y |
| 0x00600000 (osloader link address) | Y | Y | Y | Y | Y | Y | Y |
| 0x007ffff0 | Y | Y | Y | Y | Y | Y | Y |
| 0x00800000 | Y | Y | Y | Y | Y | Y | Y |
| 0x07fffff0 | Y | Y | Y | Y | Y | Y | Y |
| 0x08000100 | Y | Y | Y | Y | Y | Y | Y |
| 0x0ffffff0 | Y | Y | Y | Y | Y | Y | Y |
| 0x10000000 | Y | Y | Y | Y | Y | Y | Y |
| 0x17fffff0 | Y | Y | Y | Y | Y | Y | Y |
| 0x18000000 | Y | Y | Y | Y | Y | Y | Y |
| 0x1bfffff0 | Y | Y | Y | Y | Y | Y | Y |

Also observed:

- Physical 0 and 0x08000000 are independent in this configuration (a final
  check writes different words to both and reads each back correctly). With
  bank 1 at base 0 the model no longer shows the 512 KB alias there.
- A store at 0x1c000000 (past the 64 MB bank 3) is a GIO timeout bus error,
  as expected.
- With the lane mirror off, the same program fails b, h, w and d at every
  address (the discriminating run), so the test does detect big-endian lanes.
- The first attempt used MEMCFG1 `0x7f407f60` (bank 3 as 128 MB at 0x18000000).
  The run never reached the RAM test: after the stub's MEMCFG write the PROM's
  own instructions at 0xbfc0a810 read back as no-ops. Inferred cause: the bank
  spans 0x18000000 to 0x1fffffff and iris let it cover the device space and
  boot PROM. A 64 MB encoding for bank 3 fixed it.

"Up to the 512 MiB limit" cannot be tested on an Indy as asked: devices occupy
0x1f000000 and up (feasibility note section 2), so the highest RAM reachable
below KSEG0's 512 MiB is under 0x1f000000, and 0x1bfffff0 is the highest
address tested (observed; the ceiling is inferred).

Not shown: whether the real MC decodes a bank at base 0 (unknown, see the
earlier spike); FP loads and stores, LL/SC and 64-bit atomics in little-endian
mode (not mirrored, not tested); user-mode `Status.RE`; the JIT.

## 2. osloader (observed)

Source: `NTWKS40A.iso`, `MIPS\OSLOADER.EX_`, a Microsoft cabinet; unpacked with
cabextract to `osloader.exe`, sha256 `b906a56c...d963f` (the same file the
requirements note names). It is MIPS little-endian ECOFF: text at 0x80600000,
entry 0x8060091c, six sections ending at 0x80645800 (284 672 bytes, 70 pages).
A 30-line script flattened the sections into one image; the stub copied that
into RAM at physical 0x600000 as little-endian words.

Start-up convention followed the Jazz trace: `a0 = 8`, `a1 = argv`
(`0x80004800`), `a2 = envp` (`0x80004900`), `sp = 0x805ffff0`; the same eight
`argv` strings and eleven environment variables the Jazz firmware passed, with
the boot partition paths pointed at two FAT16 images the stand-in serves (inferred
from the trace; the stand-in invented the disks).

The ARC data the stand-in supplied: an SPB at 0x1000 with vector length 0x8c
and a 35-slot vector of `BREAK; jr ra` stubs at 0x1800, private vector at
0x1c00, a memory list in NT's descriptor numbering (exception block, system
block, firmware permanent, free, loaded program 0x600000/70 pages, free to
128 MB), and a tree of system, processor, two caches, FPU, a SCSI adapter, a
controller and a disk. Disks: `partition(1)` holds `\os\winnt40\osloader.exe`
and `hal.dll` (HALFXS from the CD); `partition(2)` holds `\WINNT\system32\`
with `ntoskrnl.exe`, `config\SYSTEM` (the CD's `SYSTEM` file), and three NLS
tables. These are Jazz files from the CD; nothing here is an Indy kernel or HAL.

Calls made, in order (R4400; the R5000 run was identical call for call):

| Phase | Calls | Result |
|---|---|---|
| Console | `Open` video (mode 1, id 1), `Open` keyboard (mode 0, id 0), `Write` "OS Loader V4.00\r\n" | ok |
| Memory | `GetMemoryDescriptor` x 16 in three walks (5, 4 and 7 calls, the same three-walk shape as the Jazz trace) | ok; the loader accepted an unsorted list |
| Boot disk | `Open partition(1)`, 20 `Seek`+`Read` pairs, `Close` | ok; reads included lengths of 62, 704, 1440, 5792 and 24 812 bytes (byte-granular, as in the Jazz trace) |
| Config tree | `GetChild` x 10, `GetPeer` x 8 | ok; `GetConfigurationData` never called because no stand-in component carried data |
| Boot options | `Open partition(2)`, `Open partition(1)`; `Write` "Press spacebar NOW to invoke Hardware Profile/Last Known Good menu" | ok |
| Kernel, HAL, tables | about 64 `Seek`+`Read` pairs in 32 KB chunks, on partition 2 then 1 then 2 | ok; the first image read from partition 2 went to `0x80010000` (the kernel's preferred base), the one from partition 1 (the HAL, whose preferred base was taken) to `0x80005000` |
| Countdown | `GetEnvironmentVariable("LastKnownGood")` (returned "False"), then 1 409 400 `GetRelativeTime`/`GetReadStatus` polls | `GetReadStatus` returned EAGAIN; `GetRelativeTime` returned the seconds counter |
| Failure | `Write` "Windows NT could not start because the following file is missing or corrupt: \WINNT\system32\config\SYSTEM", then a return to the caller with status 4 | stopped |

Totals: 85 `Seek`, 85 `Read`, 5 `Open`, 14 `Write`, 16 `GetMemoryDescriptor`, 10
`GetChild`, 8 `GetPeer`, 1 `Close`, 1 `GetEnvironmentVariable`, then the poll
loop. That is 11 of the 13 distinct vector entries the Jazz trace shows for
osloader. The two not reached are `GetConfigurationData` (no stand-in component
carried data) and `FlushAllCaches` (loader never got that far). The poll pair and the
console, memory, disk and tree calls match the Jazz trace in order and
arguments, including the `Open` console ids 1 and 0 and the 62-byte first read.

What the failure is, not established. Facts: the whole 188 416-byte SYSTEM file
was read (observed, six reads ending at 24 576 bytes) and the loader reported it
as missing or corrupt after the countdown, with no further `Open`. A suspect is
that the CD's `SYSTEM` is the text-mode setup hive, not an installed one with a
control-set `Select` key the loader scans for; that was not tested. The
console id 0/1 modes, SPB layout and `Seek` handling are correct enough to pass
everything before it.

Stop status 4 reads as `EBADF` in ARC numbering (inferred, not checked against
the loader's source or binary).

Two corrections the run forced on the stand-in, useful for any real ARC layer:

- The 64-bit unaligned loads and stores (`LDL`/`LDR`/`SDL`/`SDR`) are used for
  ordinary structure copies; without them the very first banner printed with
  length 0. So a firmware layer, or the CPU model, must support them in
  little-endian mode, not only the word forms.
- A loader that returns instead of calling an ARC exit needs a return address:
  the first run executed garbage at the stack after the loader's error path.
  The stand-in now supplies one, so "the loader returned with status N" is
  visible.

## 3. Driver and HAL gaps for the Indy

"Stock" means a shipped NT 4.0 MIPS binary works as is; "adapted" means a stock
driver plus a HAL or configuration change; "new" means no shipped driver covers
it. The shipped inventory is the `MIPS\` directory of `NTWKS40A.iso` (2769
files) and its `TXTSETUP.SIF` lists (observed). iris model sources are the
`src/dev` files named.

| Device | Indy part (iris model) | NT 4.0 MIPS media has | Verdict | Evidence |
|---|---|---|---|---|
| SCSI | WD33C93A behind HPC3 DMA (`wd33c93a.rs`, `hpc3.rs`) | `[SCSI]` lists ncr53c9x (ESP, Jazz), ncrc700, ncrc710, symc810, aic78xx, buslogic, others; no WD33C93 or HPC3 entry; `scsiport.sys` is the class driver | **new**: a ScsiPort miniport for the WD33C93A plus HPC3 descriptor DMA | `TXTSETUP.SIF` `[SCSI]` and `[SCSI.Load]` (observed). `ncr53c9x` drives the NCR 53C9X; the WD33C93A is a different register file (inferred from the part names; register maps not compared here). |
| Ethernet | Seeq 8003 behind HPC3 (`seeq8003.rs`) | `sonic.sys` (Jazz), `lance.sys` (AMD), ne2000, elnk*, dc21x4, ee16, ibmtok, pcnet, others | **new**: an NDIS miniport | `MIPS\` file list (observed); no Seeq or HPC entry. Jazz's SONIC and AMD LANCE are different chips (inferred). |
| Keyboard | 8042-compatible controller in the IOC at 0x1fbd9840/44 (`ioc.rs`, `ps2.rs`) | `i8042prt.sys` and `kbdclass.sys` (the `STANDARD` keyboard entry selects them); Jazz firmware reports its controller as an I8742 keyboard and pointer pair | **adapted, plausible**: `i8042prt` reads its port addresses from the configuration tree, so the HAL and firmware layer must supply a keyboard controller component with data and command ports and an interrupt line; whether the driver's data and command register stride (4 apart on the IOC) can be expressed there is unknown | Magnum trace section 4.4 and `TXTSETUP.SIF` `[Keyboard]` (observed); stride question unknown, would be settled by reading `i8042prt.sys`'s port handling. Linux treats the IOC part as 8042-compatible (feasibility note section 2). |
| Mouse | same controller (`ps2.rs`) | `mouclass.sys`; `i8042prt` handles PS/2 pointers | **adapted, plausible** (same caveat as the keyboard) | Same sources. Linux and iris both put the mouse on the same IOC register pair. |
| Serial | Z85C30 SCC, two channels (`z85c30.rs`) | `serial.sys`, `sermouse.sys`; NT's driver is for 16550-class UARTs | **new**: Z85C30 driver, or a HAL port of the debugger and serial access path | `TXTSETUP.SIF` `files.sermouse` and the media list (observed); that `serial.sys` is 16550-only is inferred from NT's usual hardware, not read here. |
| Display | Newport REX3 (VC2, XMAP9) (`ng1`) | `framebuf.dll` (works on a linear frame buffer), `jazzg364.sys`, `jazzg300.sys`, `vga.sys`, `videoprt.sys`, `cirrus`/`s3`/`tga` miniports and display DLLs | **new miniport**; stock `framebuf.dll` is reusable only if the miniport presents a linear shadow buffer and flushes it to REX3 | `TXTSETUP.SIF` `[Display]` lists g364 and g300 with no DLL (observed, so they use `framebuf.dll`); the review of the windo2 design makes the same point (observed). Newport has no host-addressable linear frame buffer (feasibility note section 5). |
| Timer and interrupts | INT2/INT3 on the IOC, routed through the MC; 8254 counters; CP0 Count/Compare | HALFXS, HALSNIP, HALR98B and others, each for its own chipset | **new HAL** (the interface is the kernel's 43-export set); clock from Count/Compare as Linux does, interrupt demux from INT2/INT3 into IRQLs | Requirements note section 5; R98B reading; feasibility note section 4. No shipped HAL names SGI hardware (observed in `TXTSETUP.SIF` `[Hal]`). |
| Disk class and file systems | n/a | `disk.sys`, `cdrom.sys`, `fastfat.sys`, `scsiport.sys`, `classpnp` equivalents | **stock**, once a miniport exists | Media list (observed). |

Also needed and not in the table: an ARC firmware layer with a disk driver for
WD33C93A through the HPC3 and a console (the stand-in's role), a configuration
tree with ARC class numbering, and the HAL-side reset path.

Two items in the verdicts rest on reading, not on a run, and should be treated
as unknown until checked: the `i8042prt` register stride and the `serial.sys`
16550 assumption.

## 4. What a real Indy port needs

(inferred unless marked)

1. **Hand-off.** Observed here: a big-endian stub under the stock PROM, a
   one-word reset-path patch plus a hook with a stock fallback. For a product
   the patch is applied at load time to the user's PROM image; the fallback and
   the hook's marker check should be tested on their own. The stock PROM
   rewrites CPUCTRL0 at image offset 0x47c in its normal path; the hook skips
   that code, so the MC's endian bit state at the hand-off is unmodelled in
   iris and unexamined (the CPUCTRL0 bit position, 17 or 18, is still open per
   the earlier note).
2. **A real little-endian ARC layer in RAM** (Rust, per the toolchain plans)
   replacing the stand-in: SPB and vector, a memory list in ARC numbering with a
   `LoadedProgram`, a tree with ARC class numbers (SGI's differ, see
   [the ARCS comparison](arcs-vs-nt-arc.md)), console with 8-bit CSI, byte-granular
   `Read`/`Seek`, environment variables, and its own disk reads (WD33C93A and
   HPC3 under a little-endian CPU), since the PROM is unreachable after the flip.
3. **RAM placement.** Needs the MC to decode a bank at base 0 (unknown on
   hardware; the stub's first instruction pair after the flip could test it, as
   the earlier note said) and the loader's 0x600000 region plus heap below
   512 MiB. In iris this works; on an Indy, RAM is capped well under 0x1f000000
   by device space.
4. **A little-endian CPU model**, not only the sub-word mirror: the unaligned
   forms are required (they were hit on the first instructions), and so are FP
   loads and stores, LL/SC and the doubleword atomics, the JIT's inline paths,
   and saved state (see the earlier note, section "What a real implementation needs").
5. **The drivers and HAL in section 3**: five new (SCSI miniport, NDIS miniport,
   serial, display miniport, HAL with interrupt and clock handling) and one
   adaptation (keyboard and mouse through `i8042prt`). The toolchain note says
   the kernel-mode build path is not Microsoft's compiler (see
   [the toolchain spike](spike-toolchain.md)).
6. **A failing-loader diagnosis**: the osloader stopped on the SYSTEM hive.
   Resolving that (try a hive from an installed NT, or read the loader's scan)
   is the next cheap step before the kernel can be entered and `FlushAllCaches`
   observed.

## What this does not show

- Any hardware behaviour of the Indy MC, EEPROM, CPU module or SCSI.
- That NT's kernel or HAL run: the kernel was never entered.
- That the stand-in's disks, tree and memory list are what a real layer must
  return; they are copied from the Jazz trace and the Indy PROM's own
  numbering was not used, so SGI's class and type renumbering is untested here.
- Behaviour with the JIT, with a second CPU, or on the Indigo2 board.
- The MC's LITTLE bit, HPC3 and DMA byte order (the run used only the SCC for
  console and RAM).

## Sources and exposure

iris branch `spike/indy-nt-path` (rebased on upstream main `0303cde86`), the
repository's embedded IP24 PROM (hash as in the earlier note), the chips page
`platforms/ip22/prom-software.md` (origin/main), the research notes linked above,
and the NT 4.0 Workstation CD (`MIPS\` files, `TXTSETUP.SIF`). The NT binaries
were not disassembled except to flatten the loader's ECOFF sections and read
its strings and call sites for the loader's behaviour. No restricted vendor
source, leaked Windows source or the Windows Research Kernel was opened. No
Microsoft file is committed; the loader and CD files lived in scratch.
