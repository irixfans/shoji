# Windows NT 4.0 for MIPS on SGI machines

> The first plan, kept as history. [plans/program.md](plans/program.md) is the current plan and [architecture.md](architecture.md) the current architecture. The text below is from 2026-11-22: "nothing here is implemented" and "plans stay in the emulator tooling's repository" are no longer true.

Started 2026-11-22. This is the working plan for running Windows NT 4.0 for
MIPS on emulated SGI machines. It records the owner's decisions, what the
discovery work has established, and what is still open. Nothing here is
implemented, and none of the research notes it cites has had independent
review. It lived in the emulator tooling's repository until the project had its own repository.

## Goal

The first goal is an NT 4.0 desktop on emulated SGI MIPS hardware. The
long-term goal is NT booting on the owner's real R5000 O2. Real hardware does
not drive design choices until the emulated system works.

NT 4.0 Service Pack 1 is the last MIPS release. No Windows 2000 build exists
for MIPS. NT 3.51 is the fallback if NT 4.0 hits a hard limit.

## Decisions

- **Emulator first.** QEMU's SGI machines (`sgi-origami` branch) and iris are
  both targets. QEMU's O2 model may gain an R5000 module and other memory
  sizes as needed.
- **Firmware.** Keep SGI's own PROM in the boot chain where the hardware
  allows it, with a shim loaded from disk. Where firmware must be replaced,
  the replacement is our Rust rebuild of SGI's PROM, built from its
  decompilation and checked 1:1 by difference against the stock PROM on the
  same emulated machine: the
  same start-up, menus, `hinv`, environment and configuration tree. The
  little-endian NT variant follows as declared divergences. An invented ARC
  firmware is the last resort for the product. A development-only ARC loader
  in shoji (`devarc`, never shipped) lets the HALs and drivers come up in
  parallel with the PROM rebuild, on the O2 and IP27 (owner, 2026-11-23). The
  [pipeline design](designs/prom-rust-pipeline.md) sets out how.
- **Sources.** Shipped binaries (SGI PROMs, IRIX binaries, NT 4.0 MIPS
  kernels, loaders and HALs) may be disassembled. Our reverse-engineering
  repositories may be read, including pages that carry facts graded from
  IRIX source, under the rule that implementers may read them
  (the run tool's decision D-0038).
  IRIX source itself, the restricted software store and leaked Windows
  source stay out. The leaked Windows source is the owner's private
  archive and is never a reference. The Windows Research Kernel stays out
  of every QEMU, iris and run tool read path.
- **GPL references.** Rairii's PowerPC NT ports (maciNTosh,
  entii-for-workcubes) and the powermac-nt-hal forks are GPL-2.0, and
  dingusppc-nt is GPL-3.0. They are read for structure only, and no code
  from them enters our firmware or HAL.
- **Split of work.** This effort owns NT on MIPS. The VisWS work owns
  everything x86 (VisWS 320/540, the XP HALs and drivers). Windows XP on
  Itanium gets its own agent. The VisWS cross-architecture plan
  (`windows-hal-program.md`, on the VisWS branch) points here for MIPS.
- **Repository.** The Windows-side repository is named **shoji**, the
  Japanese paper window (owner's decision, 2026-11-22). Machine ports inside it take Win-plus-SGI
  names: **windigo** for the Indigo family, **windy** for the Indy and
  **windo2** for the O2. Collision checks are in
  [the naming note](research/naming-collisions.md).
  The repository exists (private, on a private forge,
  mirrored to a private GitHub repository) and holds the BSD-3 licence, the
  build toolchain and a denylist check. Plans and research stay in the emulator tooling's repository.
  Shared tooling such as an NT install-image builder extends `<run-tool>`.

## What NT needs from a machine

From the shipped NT 4.0 kernels, loaders and HALs
([requirements note](research/nt4-mips-requirements.md)):

- **CPU.** The kernel never rejects a processor by PRId. It has special
  cases only for the R10000 and an early R4000 revision, so the R4600,
  R5000 and RM7000 take the generic R4000 path. The R12000 also takes that
  path and misses five R10000-specific settings. Whether it needs them is
  unknown.
- **Caches and TLB size belong to the HAL.** The kernel contains no `cache`
  instructions. NEC's RISCServer 10000 HAL (`halr98b.dll`) is the worked
  R10000 example.
- **Memory.** RAM must exist at physical page 0, because the kernel copies
  its exception vectors there. Loader structures must lie below 512 MiB.
  OSLOADER and SETUPLDR are ECOFF images linked at 0x80600000, so the
  firmware must load them at physical 6 MiB. The kernel and HAL relocate.
- **Byte order.** NT drivers access device registers with plain loads and
  stores, and the HAL has no hook to swap bytes. Swapping must come from
  bridge hardware or from our own drivers.
- **Firmware.** Traced on QEMU `magnum` under Microsoft's own Jazz PROM
  ([trace note](research/spike-magnum-arc-trace.md)),
  osloader calls 13 ARC entry points, setupldr adds `GetDisplayStatus`, and
  the arcinst partitioning tool reaches 19. The loaders read the System
  Parameter Block at physical 0x1000, boot variables from NVRAM, and the
  configuration tree, which must include PrimaryIcache and PrimaryDcache
  entries. They read FAT, NTFS and CDFS themselves through byte-granular
  `Open`, `Seek` and `Read`. Setup picks the HAL by matching the system
  identifier against TXTSETUP.SIF. Nothing calls the firmware after kernel
  entry, and restart is a hardware reset from the HAL.
- **R10000 reference.** NEC's RISCserver 10000 HAL (`halr98b.dll`) is NT 4.0
  only. NT 3.51's TXTSETUP.SIF has no entry for it.
- **Toolchain.** Every Microsoft MIPS compiler is itself a MIPS program.
  The one x86-hosted MIPS tool is the NT 3.5 SDK's `LINK32.EXE` (linker
  2.42), which runs under Wine. clang can compile for mipsel, and a small
  converter wraps its ELF output as Microsoft MIPS COFF for that linker.
  That route builds a valid MIPS PE driver and HAL-shaped DLL today
  ([toolchain note](research/spike-toolchain.md)).

## Machines

Byte order on these CPUs is latched at reset and cannot be changed by the
running kernel. That single fact decides most of the table.

| Machine | NT memory rules | Byte-order switch with SGI's PROM | Emulator verdict | Status on 2026-11-23 |
|---|---|---|---|---|
| O2 (IP32) | met: low 256 MiB alias at physical 0 | no: latched from the CPU module's mode PROM | **first target**, using our PROM rewrite | Kernel entry, clock and interrupts work under the windo2 HAL. Stock `aic78xx.sys` scans both empty SCSI buses and stops at 0x7B. It waits on the QEMU O2 model's disk and CD support and its little-endian lane mode ([windo2 notebook](notebooks/windo2.md)) |
| Indy, Indigo2 R4x00 (IP24, IP22) | open: only a 512 KiB alias at 0, RAM from 128 MiB | yes: shown on iris with a 3-word reset-path patch | second, if RAM can be placed at 6 MiB | Desktop at 1280x1024 with 256 colours on iris ([windy notebook](notebooks/windy.md)) |
| Origin 200/2000, Onyx2 (IP27) | met: node 0 RAM at 0 | no | plausible, single node | Origin 200: logon with one CPU on trunk QEMU (bee53b3eb8f), and the desktop with the IOC3 keyboard driver. NTKRNLMP runs on two CPUs to logon and desktop. One-node Origin 2000: logon with `baseio-preset=io6g`. Two-node Origin 2000: logon on one CPU; the second node's CPU is not yet used, because it needs a boot-master choice and node numbering ([origint notebook](notebooks/origint.md)) |
| Origin 300/350, Tezro (IP35) | met: node 0 RAM at 0 | no | plausible, single node | Design written, unreviewed ([IP35 design](designs/ip35-nt-platform.md)) |
| Octane (IP30), Indigo2 R10000 (IP28) | not met: RAM starts at 0x20000000 | no | out, unless an emulator-only wider low alias is accepted ([Octane study](research/octane-memory-escape.md)) | Design written, unreviewed. It needs an owner decision on the emulator-only alias ([Octane design](designs/octane-nt-platform.md)) |
| Indigo2 R8000 (IP26) | ARC needs an R3000- or R4000-class CPU | n/a | out | n/a |

### O2

The O2 passes every NT check. The R5000 takes NT's generic CPU path, and
every boot device is reachable through KSEG1. SGI's PROM cannot hand over
to a little-endian shim, so the O2 runs our PROM rewrite.

The O2 note ([feasibility](research/o2-feasibility.md))
names what the emulator needs. These are the items to settle:

- a little-endian CPU option and an R5000 module for QEMU's `o2` machine
- correct byte placement in the CRIME, MACE and UART models for a
  little-endian CPU
- a display driver that understands GBE's tiled frame buffer
- NT's 256 MiB view of RAM through KSEG0

The QEMU spike (branch `sgi-origami-o2-le-spike`, `ce31f398f2a`, not for
landing) boots a little-endian flash image on the `o2` machine with both
the R10000 and an R5000 option, and the CPU core needed no change
([spike note](research/spike-o2-little-endian-qemu.md)).
The CRIME and MACE register regions are declared big-endian, so a
little-endian CPU reads 64-bit registers byte-swapped. Redeclaring them
little-endian fixes 64-bit access. Narrower accesses fault on CRIME and
read 0 on MACE. The product profile and its fixed 1 GiB of memory were not
exercised.

How CRIME, MACE and GBE behave toward a little-endian CPU on real hardware
is unknown, and emulation cannot answer it. A CRIME revision list names
"remove support for little endian" as an open item.

### Indy and Indigo2 (IP24, IP22)

The Indy family is the only place SGI's own PROM stays in the chain. The MC
reads the CPU board EEPROM at reset, and software can rewrite its
byte-order bit and restart the CPU. The stock PROM tests Config.BE at reset
and flips a little-endian start back to big-endian.

On iris (branch `spike/indy-le-endian`, 6032ad369) a big-endian stub calls
the PROM's own flip routine. A load-time patch of 3 reset-path words then
lets a little-endian program run, with RAM intact
([spike note](research/spike-indy-endian-iris.md)).

RAM placement is still open on hardware. NT's loader must sit at physical
6 MiB. On iris a big-endian stub moves a bank to physical 0 and osloader runs
at 0x600000 ([windy notebook](notebooks/windy.md)), but that is model
behaviour. The MC's address map gives the low region to the 512 KiB alias and
EISA memory, and no source says which decode wins. The stock PROM never
places a bank there.

### Origin families (IP27, IP35)

The first VisWS pass called IP27 "not plausible" because devices sit far
above a 32-bit kernel's fixed segments. That is wrong. Node 0 sits below
4 GiB. A TLB entry can carry the uncached attribute bits the I/O space
needs, and the R10000 manual says a 32-bit kernel may set them
([IP27 note](research/ip27-feasibility.md),
[IP35 note](research/ip35-feasibility.md)).

What remains is the usual list: byte order, a HAL that maps devices through
the TLB, chip models that handle a little-endian CPU, and drivers. No NT
MIPS drivers exist for the IOC3, IOC4, ISP12160 or BCM5701. The Bridge chip
has a documented little-endian mode. QEMU models it (landed as 3cbbfca1e46
on `sgi-origami`), and NT boots from disk through it
([origint notebook](notebooks/origint.md)). NT would run on node 0 only.

### Octane and R10000 Indigo2 (IP30, IP28)

All RAM starts at physical 0x20000000. Below 512 MiB the Octane has only a
16 KiB alias at 0 ([Octane note](research/octane-feasibility.md)).
NT finds no RAM where it must load, and a HAL cannot fix that. Both
machines are out unless NT's loader and kernel are patched.

## Firmware

SGI's PROMs already speak ARCS, SGI's big-endian variant of the ARC
standard that NT's loader uses. Clean readings of the shipped PROMs map
their software side:

- Indy 5.3 Rev E: chips `b15b82d8` (reviewed), `platforms/ip22/prom-software.md`
- O2 4.18: chips `e979bc51` (reviewed), `platforms/ip32/prom-software.md`, with open
  questions in `questions/ip32-prom-software.md`
- the VisWS PROM 1.1005, SGI's own little-endian ARC firmware for NT on
  x86: chips `software/visws/`

Both MIPS PROMs place an ARCS block at 0xa0001000, with a 35-entry firmware
vector and a 13-entry private vector. The O2 flash holds five checksummed
segments: first-stage loader, environment, power-on tests, firmware and
version. The rewrite can follow that layout and checksum scheme exactly.
Both readings have been reviewed and corrected. The O2 PROM also has a warm restart path that jumps to a RAM address when 0x80000400 holds "XFER". It cannot change byte order, which is latched at reset, but it is the PROM's own way to hand control to loaded code.

A reading of the IRIX PROM source we hold found evidence that SGI built a
byte-order-switchable or little-endian PROM, and did NT or ARC compatibility
work. Its detail sits in a private datasheet stub in an unmerged change.
This plan does not use it, and implementers do not read it.

The clean pass over shipped binaries (chips `a3382059`, reviewed,
`software/firmware/byte-order.md`) covers 170 PROM images and
the IRIX 6.5 and 6.5.30 binaries:

- No shipped PROM is a little-endian build.
- The Indigo R4000 PROM 4.0.5D (IP20) carries NT boot defaults
  (`osloader.exe`, `\nt\system\ntoskrnl.exe`). SGI shipped NT-aware
  firmware for at least one MIPS machine. Its "Setting endianness." string
  has no code reference found, so what it did is unknown.
- The IP20, IP22 and IP24 PROMs all carry the flip-back routine. IRIX's
  `ide.IP22` diagnostic holds an uncalled copy.
- The Crimson PROM (IP17) has a real little-endian path. It has register
  tables for both byte orders and monitor commands `endian` and
  `e2endian [big|little]`. Whether it completes a little-endian boot is
  unknown.
- The IP27 and IP35 PROMs load the CPU mode word from flash and compare it
  with Config. Their "raw mode bits" and `setmodebits` prompts can set any
  bit, including byte order. If that word is what the node drives at reset,
  the Origin families can switch byte order by rewriting one flash word.
  The writer code is not yet read.
- The ARC block is identical in the IP20 and IP32 PROMs.

The rewrite is SGI's PROM behaviour, rebuilt little-endian. It keeps the
same menus, `hinv`, environment and configuration tree, and presents the
ARC interface NT expects. The comparison of SGI's ARCS with what NT uses
([comparison note](research/arcs-vs-nt-arc.md),
reviewed twice) is its specification:

- Of the 19 vector entries NT calls, 11 carry over unchanged. Seven need a
  semantic change: byte-granular `Read` and `Seek`, MBR partitions in
  `Open` and `GetFileInformation`, ARC memory descriptor numbers, colour
  codes in `Write`, and persistent semicolon lists in
  `SetEnvironmentVariable`. `GetDisplayStatus` is new and optional.
- SGI numbers configuration classes and memory types differently from ARC
  1.2. The rewrite emits ARC numbers and keeps SGI's identifier strings,
  including the `SGI-IP32` root, so `hinv` is unchanged. Our own
  TXTSETUP.SIF entry maps that identifier to our HAL.
- The O2 PROM reads no FAT, ISO 9660 or MBR. Those readers are the largest
  new components.
- SGI's loader refuses little-endian images to run. The rewrite inverts
  that.
- NT's startup overwrites the word at physical 0x400 that SGI's "XFER" warm
  hand-off uses, so a soft reset after NT starts finds no marker.

### Clone rules

- The firmware, HALs and drivers are written in Rust. Build tooling follows
  each repository's own convention.
- The firmware clones SGI's O2 PROM 4.18 and 4.8, selectable at build, and
  must look and behave 1:1 with SGI's, boot screen and menus included.
  Diagnostics come last unless they help bring-up.
- SGI's logo, fonts, icons and sounds are extracted at build time from a
  PROM image the user supplies. They are never committed.
- PROM extraction and decompilation tooling is one shared Python toolkit,
  promkit, in sgi-retools `tools/prom/` (the reverse-engineering effort's design, branch
  `design/prom-toolkit`, `5b2348b7`). Its outputs follow the
  `prom-manifest/1`, `prom-facts/1` and `prom-assets/1` schemas. It replaces four separate decoders of the same container
  format and five PROM image lists. shoji consumes its output files through
  a submodule.
- All toolchains run in containers.

## Open questions

1. Can the IP22/IP24 MC place RAM at physical 6 MiB? A store and load at
   0x600000 after writing a base-0 MEMCFG settles it on hardware. iris
   allows it today, but that is model behaviour, not evidence.
2. Does the R12000 need the R10000-specific kernel settings? CP0 register
   21 is FrameMask: the kernel writes 0xf000 so NT's page-table software
   bits 31:30 never reach the physical address
   ([NEC HAL reading](research/halr98b-reading.md)).
   The HAL sweeps' second-way test checks for the R10000's implementation
   number, so a copied test would miss way 1 on an R12000.
3. How do CRIME, MACE and GBE behave toward a little-endian CPU?
4. Does a HAL built this way load? A Rust driver and a C driver built on x86
   both load and run on NT 4.0 MIPS
   ([driver note](research/spike-rust-nt-driver.md)).
   rustc writes Microsoft MIPS COFF directly and LINK32 2.42 links it. Still
   open: `.pdata`, the NT 4.0 `hal.lib` being too new for linker 2.42, and
   lld crashing on MIPS imports.
5. What does `setupdd.sys` need beyond a kernel, HAL display, keyboard and
   disk?
6. Does an IP27 or IP35 node drive the CPU's mode bits from the flash mode
   word, so that `setmodebits` can select little-endian? Reading the
   writer code and the reset path settles it.
7. Did the Indigo R4000 PROM 4.0.5D ever boot NT? Its reading (chips
   `3cf3387c`, reviewed, `platforms/ip20/prom-software.md`) says no.
   NT boot defaults are applied only when an in-memory probe finds a
   little-endian CPU. Reset flips such a CPU back to big-endian before
   the probe runs, and the loader rejects PE files. Its byte-order step
   sets the HPC1's byte-swap bits, and its `.go` command starts a
   little-endian image without the endian check. Neither QEMU nor iris models the IP20
   today.

## Later scope

The Indigo R4000 (IP20) is in scope for a later plan, not a current
target. the reverse-engineering effort is reverse engineering the Indigo, Crimson, Challenge
and Onyx families (IP12, IP17, IP19, IP20, IP21, IP25) so that work is
ready when it starts. It begins with the IP20 PROM's NT path.

The Crimson (IP17) is the one SGI machine whose stock PROM runs
little-endian (chips `83f7111f`, reviewed, `platforms/ip17/prom-software.md`).
Whether a little-endian boot completes is unknown; no Crimson has been
observed. Its PROM never flips the CPU back. It selects register tables by
byte order and loads little-endian ECOFF, including type 0x166, the R4000
type NT's osloader uses. Its `e2endian` command sets a configuration bit
the hardware appears to sample at the next reset (inferred). RAM is
contiguous from physical 0, so NT's memory rules are met. It has no ARC
interface, so NT would need an ARC layer loaded by that PROM. Neither QEMU
nor iris models it.

The Challenge and Onyx monitors (IP19, IP21, IP25; chips `45942260`, reviewed,
`platforms/everest/prom-software.md`) build ARCS with the SPB
at 0x1000 and leave free memory from 0x4000 to 0x15fffff, which covers
NT's loader at 6 MiB. They never write Config. The CPU boards' own reset
PROM is not held as an image, but chips (`8017530c`, reviewed) now reads its
source: on IP19 byte order is bit 2 of each slice's own EAROM, written by the
stock `big N` command, and on IP25 it is a mode word inside the reset PROM, so
it changes only with a different PROM chip.

## Discovery work

Done, with notes in [the research directory](research/):

- feasibility of O2, Octane, IP27, IP35 and IP22/IP28
- NT 4.0 MIPS requirements from the shipped binaries, and a reading of NEC's
  R10000 HAL
- NT 4.0 boot trace on QEMU `magnum`. An installed NT 4.0 MIPS disk is kept
  in local scratch. The launcher cannot yet run `magnum`: it needs the
  mips64el target and a non-SGI run command.
- SGI ARCS compared with what NT uses, independently reviewed and corrected
- clean PROM readings for the O2, Indy, Indigo, Crimson and Challenge/Onyx
  (the reverse-engineering effort, in chips), and the O2 asset formats, reviewed and
  reproduced pixel-exact
- the toolchain: Rust and C drivers built on x86 load on NT 4.0 MIPS
- Rust firmware booting on a little-endian R5000 O2 in QEMU
- little-endian O2 and R5000 options in QEMU (spike branch only)
- iris as a verification target: it runs the R5000 O2 and the Indy PROMs,
  but is not yet deterministic
- prior art for Rust, NT drivers and ARC firmware
- promkit on sgi-retools main: identify, unpack, validate and, from 022bbbc9,
  `promkit assets IMAGE --out DIR` for O2 4.18 and 4.8 (palette, gradient,
  layout, four fonts, icons, logo and chime tunes)

## Work in flight

Status on 2026-11-23:

- **PROM rebuild.** The O2 PROM rewrite has 53 of 91 modules. Its serial
  transcript and device requests match stock's, and its graphical menu's
  screendump is identical ([prom notebook](notebooks/prom.md)).
- **Designs.** Eight designs are written and indexed in
  [docs/README.md](README.md). The IP35, Octane and Indigo (IP20) designs
  are unreviewed. The Octane design needs an owner decision on an
  emulator-only low-memory alias.
- **CI is parked.** Builds go through `tools/build`.

| Work | Owner | Blocks |
|---|---|---|
| shoji's GitHub mirror | owner | the mirror only |
| Windy (Indy/Indigo2): desktop reached; Seeq Ethernet remains | the Indy and Indigo2 agents | the third port |
| R5000 in QEMU's `o2` machine, on the O2 completion branch (QEMU commit `f55a3cfcce1`, with a run-tool change) | O2 model session | the primary verification target |
| deterministic runs, access trace and frame hash in iris | onyx2-iris | the second target and Indy work |
| renewed review of the rewritten pipeline design | the reverse-engineering effort and an independent reviewer | milestone 1 starting |

## Not yet owned

1. Little-endian O2 support in QEMU, landed properly on `sgi-origami` with a
   manual page, qtests and review.
2. Building windo2: the HAL, drivers and install path designed in
   [the windo2 platform design](designs/windo2-nt-platform.md)
   (unreviewed). The HAL reaches STOP 0x7B on the O2 model. Stock
   `aic78xx.sys` is the first SCSI choice. PS/2, serial, GBE display and
   Ethernet drivers are new. Install is from an OEM floppy.
3. QEMU's O2 accepts one SCSI device, and NT setup needs a disk and a CD
   at once. The O2 model session has it in its standard-options work, with
   the MACE audio status-bit question. Nobody else patches `o2.c` or
   `mace*.c` while that branch is in flight.

## Holdings

The Library holds the NT 4.0 MIPS media's HALs, TXTSETUP.SIF and OEM
drivers under `drivers/nt4-mips/`. Those include `aic78xx.sys` for the O2's
Adaptec SCSI and `ql10wnt.sys` for the QLogic ISP1040. The media's full
debug symbol set is there too, listed in
[the symbol inventory](research/nt4-mips-symbols-inventory.tsv).
Microsoft's Jazz ARC PROM for QEMU `magnum` is at
`firmware/mips-jazz/NTPROM.RAW`. The NT DDKs and Visual C++ RISC editions
are in the software mirror. The Indy MC, HPC3 and REX3 specifications are
under `graphics/indy/` and the O2 CRIME, GBE, MACE and VICE specifications
under `datasheets/sgi/o2/`.
