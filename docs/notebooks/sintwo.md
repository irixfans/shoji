# sintwo notebook: Windows on SGI's Itanium machines

## 2026-11-28: paused before the second LocateHandle was explained

The IA-64 work is paused at the owner's request. This run ran no guest and changed no code. The question stands as the
[previous entry](#2026-11-28-the-loop-is-sgis-timer-interrupt-handler-and-a-shim-gets-setupldr-past-it) left it: with the shim,
`setupldr.efi` calls `LocateHandle(ByProtocol, BlockIo)`, gets `EFI_BUFFER_TOO_SMALL` with size 16, and makes no second call.

What was set up and learned, for whoever resumes:

- **Static facts about the SP1 `setupldr.efi`** (disassembled with `/opt/ia64/bin/ia64-linux-gnu-objdump -D -b pei-ia64` inside
  `localhost/shoji-ia64`; the host's objdump has no IA-64 target). Image base `0x0c040000`, `gp` set to `0x0c2dc000` by the first
  routine. `.text` starts at `0x0c042000`. `.srdata` at `0x0c0dc000` (`gp` minus 2 MB) is a table of 8-byte pointers, each reached
  with `addl rN = imm, r1` and an `ld8`. The strings are UTF-16 inside `.text`: `BlGetDriveId: BlGetEfiProtocolHandles failed`
  at `0x0c0cd020`, `BlGetDriveId: BlAllocateAlignedDescriptor failed` at `0x0c0ccfa0`, `Failed to reclaim 32MB to 192MB!!!` at
  `0x0c0cce20`. The first message's pointer is the `.srdata` slot at `0x0c0dc600` (`r1 - 2095616`). Eight instructions in four
  routines (`0x0c053600`, `0x0c054480`, `0x0c056800`, `0x0c057320`, found from `.pdata`) load that slot and then call through an
  interface table; I read only the first routine, so it is **not established** which of them, if any, is the `BlGetDriveId` path,
  or that the message has one user. Following the callers of that slot back to the `LocateHandle` call is the first job.
- **Inference, not checked:** the loader's helper that returns handle lists very likely allocates its buffer between the two
  `LocateHandle` calls. The earlier observation that no second call follows would then mean that allocation failed or was never
  attempted, which is the allocator guess in the previous entry. Nothing here confirms it.
- **The one-disk workaround's recipe.** The DVD's El Torito image (`xorriso -indev ISO -report_el_torito plain`) is at 2048-byte
  block 948, 9,831 blocks (20,133,888 bytes), a FAT image with `SETUPLDR.EFI` (904,192 bytes) and `EFI\boot\BOOTIA64.EFI` (115,712
  bytes) and 436,736 bytes free, enough for `sintwo.efi`. `dd` the edited image back over the same blocks of an ISO copy.
- **Not run:** the QEMU build. I started `<run-tool> build qemu --src <worktree> --build build-fast-ia64 --targets ia64-softmmu
  --no-debug` on `sgi-origami` `d4369c1ca81` (a newer model than the `f5eb33971f4` of the earlier runs) and stopped it while it was
  still configuring, so no binary exists and the newer model was not tried. The the previous run's scratch directory with its ISO
  copy was already released. No new boot log was captured, so none is saved; the earlier ones are linked in the previous entry.

Next step, and the evidence that settles it: rebuild the model and the ISO copy as above, boot to the EFI shell, run `sintwo.efi` and
`setupldr.efi`, and with `rsp.py calls` (one address at a time) trace `BootServices->AllocatePool`, `AllocatePages` and `GetMemoryMap`
between the two points where the first `LocateHandle` returns and the loader prints its message, reading each call's size, memory
type and status. If an allocation fails, the memory type it asks for and the map's available ranges (none below 4 GB) decide what
`sintwo.efi` should present. Then add an SMBIOS table (BIOS version 103 or higher) and go on to the kernel. Model gaps go to the
ia64-qemu session with exact evidence. No code was written, so nothing is left unlanded.

## 2026-11-28: the loop is SGI's timer interrupt handler, and a shim gets setupldr past it

Follows [the first three proofs](#2026-11-28-the-tables-sgis-firmware-publishes-and-server-2003s-loader-at-the-efi-shell).
QEMU `sgi-origami` `f5eb33971f4` (`build-fast-ia64`, `-M altix350 -cpu madison-1600-3m -smp 1 -m 2048`), SGI snprom 10.54
`shub1snprom.bin` sha256 `51ccf9ad830b85ee6c88d6d73d2512322a86454e63db51c57454679283a34617`, Server 2003 SP1 Enterprise
for Itanium (the mirror's SP2 IA-64 disc holds only the service pack installer, `WindowsServer2003-KB914961-SP2-ia64-ENU.exe`, with no El Torito image and no `setupldr.efi`, so it cannot be booted).
Logs: [probe](sintwo/p2b-probe-20261128.boot.txt), [tables, translation state and the SAL call](sintwo/p2b-tables-vm-sal-20261128.boot.txt),
[the loader with the shim](sintwo/p2b-setupldr-timer-masked-20261128.boot.txt),
[the model's state in the loop](sintwo/p2b-setupldr-loop-model-state-20261128.txt).

### Answer: neither the PROM's pinned slot nor the model's ptr, itr or key handling

- **The PROM pins nothing at EFI time.** The model's TLB at the EFI shell holds one entry, `itr[0]` (16 MB at `0x01000000`, rid
  `0x1000`). At power-on the PROM inserts `dtr` 0 to 5 (a 256 KB page at `0x01000000`, 16 MB at `0xff000000` and four region 4
  windows, one of them 256 MB at `0x8000003000000000` over the node's memory) and has dropped them by the shell. At EFI time
  rr0 is `0x100060` (rid `0x1000`, 16 MB pages), rr1 to rr7 are `0x30`, every protection key register is zero, `cr.pta.ve` is 0 and
  `cr.iva` is `0x01f00000`. The loader's `dtr` 1, 2, 4, 5 and 7 overwrite nothing.
- **The loader's writes do not break the firmware.** The [probe](../../tools/toolchain/ia64/README.md) (`tools/build ia64-probe`)
  repeats them one at a time: `rr7 = 0x135`, `pkr0` to `pkr15 = 0`, `ptr.d`/`ptr.i` of the three region 7 windows
  (`0xe000000082000000` 16 MB, `0xe000000084000000` and `0xe000000088000000` 64 MB), of `0x307a000000` (4 MB) and of
  `0xe0000000f0000000` (64 MB), then `dtr`/`itr` 7 (the probe's own 4 MB), 2, 1 and 4 and `dtr` 5, and `dcr = 0x7f00`.
  After each, a loop with `psr.dt` and `psr.rt` on and interrupts off loads from a region 0 buffer, which SGI's alternate data
  TLB handler (vector `0x1000`) has to map. All pass.
- **The hang is the timer.** With interrupts on and data translation on, the CPU takes SGI's external interrupt vector
  (`0x3000`, the in-service SAPIC bit is `0xef`, the `cr.itv` vector). SGI's common save routine at
  `0x01f08000` then faults at `0x01f080f0`. It saves `psr`, clears `dt` and `i` to read its per-CPU table pointer from physical memory, restores `psr`
  and, because the interrupted context has `dt` on, reads the table through the interrupted context's translation. The address is
  `0x3002483400`, region 0 under rid `0x1000`, which nothing maps, and with `psr.ic` off the miss is a data nested TLB fault.
  Vector `0x1400` enters the same routine, so it loops at `0x01f080f0`. An interrupt in a virtual-mode context therefore cannot
  be survived unless everything the handler touches is mapped by a register. The probe's last two steps show it with no loader
  involved beyond the writes above: a 256 MB identity register over `0x3000000000` lets a 400 M-tick loop with interrupts on
  return (`ar.itc` read 156,829 ticks lower at its end, unexplained), and purging it hangs the CPU in the identical state (`ip 0x01f080f0`, `r26 = 0x3002483400`, `r27 = 0x3002001100`, in-service
  vector `0xef`).
- **The model is right about `psr`.** The SDM (Itanium Architecture Software Developer's Manual rev 2.3, vol 2, section 5.5, printed
  p. 2:101 to 2:102, step 3) leaves `psr.dt`, `psr.rt`, `psr.it` and `psr.pk` unchanged on an IVA-based interruption, which is what
  makes the handler's slow path reachable. `ia64_exception_deliver` traces vector `0x1400` at `ip 0x01f080f0` with `iva 0x01f00000`, and
  the original alternate data TLB miss (`0x1000`, `ifa 0x307a424218`) was serviced. `ar.k3` is not involved: the probe writes none
  and reproduces the loop.
- **Open on the model:** `PAL_VM_TR_READ` (procedure 261, stacked, physical mode) returns status 0 for every slot with the same
  words (`0x0 0x30 0xfffffffffffff001 0x100` after the probe inserted `dtr` 0, 5 and 7, and an empty slot before), so the insertions do not show
  in it and it is not an independent read. The model has no built-in PAL, so this is the PROM's own PAL code reading a processor array the model does not provide.
  Also, after the loader's insertions the model holds a 16 MB translation cache entry at `0x307a000000` over the loader's 4 MB
  register at the same address (`DTLB[3]` and `DTLB[7]` in the state log). Overlapping entries are architecturally undefined and the
  model raises nothing.

### What the loader writes, for the ia64-qemu session

The SP1 `setupldr.efi` first routines (RVAs from a disassembly of the shipped file, image base `0x0c040000`): `mov rr` at `0x36c0`, the key
register clear loop at `0x36d0`, `ptr.d`/`ptr.i` at `0x3720`, `0x3750`, `0x3780` and `0x37e0`, `itr.d`/`itr.i` at `0x3846` to `0x3940`, a
`ptr.d` at `0x39a0` and `itr.d` at `0x39f0`; a second copy of the sequence sits at `0x3ae0` to `0x3d20`. QEMU's `-d mmu` log of the
inserts and `-trace ia64_mmu_purge` of the purges are in the model-state log. Insert values, with the rid in force at insert time:

| slot | kind | va | pa | page | rid |
|---|---|---|---|---|---|
| 7 | d and i | image 4 MB window (`0x307a000000` in one run) | same | 4 MB | `0x1000` |
| 2 | d and i | `0xe000000088000000` | `0x08000000` | 64 MB | `0x1` |
| 1 | d and i | `0xe000000084000000` | `0x04000000` | 64 MB | `0x1` |
| 4 | d and i | `0xe000000082000000` | `0x02000000` | 16 MB | `0x1` |
| 5 | d only | `0xe0000000f0000000` | `0x3fffffc000000` | 64 MB | `0x1` |

### The shim, and how far setupldr gets

`sintwo.efi` (`tools/build ia64-sintwo`) is a plain EFI application that masks the interval timer (`cr.itv.m`) and drains a pending
tick before the loader starts, and makes `SAL_SET_OS_FEATURE_SET` with feature 2. The model allows one disk, so the shim went into the
DVD's El Torito FAT image (`dd` over the boot image in a copy of the ISO, `EFI\boot\BOOTIA64.EFI` deleted for room) and was run from
the shell as `fs0:`, `sintwo.efi`, `setupldr.efi`.

- **Two of two runs get past the loop** (`linux-20261128T162006-0ad4d5` and `linux-20261128T163141-74c17b`). `setupldr.efi` then
  prints `BlGetDriveId: BlGetEfiProtocolHandles failed` and the PROM enters its POD on an unaligned data reference (`iva+0x5a00`).
  That is the first text the loader has printed, and it is the loader's own.
- **A translation register over the node's memory, instead of masking the timer, is not enough.** It got to the same message in three
  runs and hung in two, with the CPU on the `flushrs` at `0x01f08c10` in the same handler, which would be the interrupted context's
  register backing store missing the same way. It is not in the shim.
- **What `BlGetEfiProtocolHandles` saw.** A breakpoint on `BootServices->LocateHandle` (`rsp.py calls`) showed the loader's call,
  `ByProtocol` with the block I/O GUID, `SearchKey` and `Buffer` null, return `EFI_BUFFER_TOO_SMALL` (`0x8000000000000005`) with a
  size of 16 bytes, which is correct for two block devices (`dh -b -p DiskIo` lists two handles with block I/O, `blk0` and `blk1`). No second `LocateHandle` follows, so
  the loader fails between the two calls. Unverified guess: its own allocator. The firmware's memory map (`memmap`) has 477,454 pages
  of "available" memory, the largest range `0x3006000000` to `0x307a451fff` and none below 4 GB, and the loader carries the message
  `Failed to reclaim 32MB to 192MB!!!`. Boot services `AllocatePool` and `GetMemoryMap` were seen called by the loader before; their
  results were not read.
- **The firmware-version check and the kernel were not reached.** The loader printed nothing before `BlGetDriveId`, so the SMBIOS
  check, which is skipped without an SMBIOS table, has not run. There is no P3 stop code.
- **The ACPI namespace appears.** After the SAL call the model's XSDT is `0x5c` bytes with three SSDTs (length `0x95`, OEM revision
  `0x20101`) and the DSDT is `0x370` bytes with `\_SB_` holding `SGIHUB`, two PCI root bridges and the SSDTs' `CRES` buffers. This
  agrees with chips `software/firmware/snprom/os-handoff-tables.md` on feature 2 (restamps the lengths) and creator revision
  `0x370` (the DSDT's size). The `kexec` event hides the tables again. So `sintwo.efi` need not supply a DSDT of its own to start; whether
  Windows accepts SGI's AML is open.

### What did not run

The shim is untested with two CPUs (the timer mask and the SAL call are per-CPU or global respectively, unchecked), with the RTM
disc, and on a build of the model newer than `f5eb33971f4`. The probe was run once, before `probe.S` was split from `sys.S`. `rsp.py calls` with
many addresses at once printed nothing; one address worked. QEMU's `-trace ia64_indirect_call` stalled the guest. Nothing was run on
silicon.

## 2026-11-28: rustc gets an `ia64` architecture

The target spec no longer names `mips64`: `"arch": "ia64"`, and the IA-64 image builds rustc with three
patches ([study](../research/ia64-rust-toolchain.md#rustcs-ia64-architecture)). An EFI application
(`tools/build ia64-abi`) calls C compiled by GCC and is called by it with 22 struct and HFA types, spill
past the eight argument slots and a variadic call: 177 checks, 0 failed, on QEMU `altix350`
([boot log](sintwo/abi-20261128.boot.txt)).

What went wrong first:

1. The variadic call crashed in the C callee with a floating-point fault. rustc_codegen_gcc built the
   callee's function-pointer type from all of a call's arguments, so GCC treated `f64`s that
   should go in integer slots as named, and passed them in `f8` and `f9`. The third patch fixes it.
2. The same test built the old way (stock rustc, `mips64` stand-in, unpatched backend) crashes with a
   floating-point fault too, with or without the variadic call, so it can fail.
3. SGI's console on QEMU lost output: a crash printed nothing, only the PROM's POD prompt, and even
   in a run that returned, early lines, line ends after numbers and the tail of a line written whole
   were missing. Finding which call crashed meant reading the registers at the POD prompt and matching
   the instruction pointer to the disassembly. I first suspected the firmware's floating-point status
   register and added code to reset it; the test passes without it. Two deliberately wrong checks
   print as `failed check 91failed check 92ia64 abi: 179 checks, 2 failed`.
4. Building rustc without LLVM looked possible, and bootstrap supports it, but cargo needs a host
   backend for build scripts; the image keeps LLVM for x86-64 only.

## 2026-11-28: Rust prints at SGI's EFI shell

A `no_std` Rust crate, compiled by rustc through rustc_codegen_gcc and a libgccjit built for IA-64,
ran as an EFI application at SGI's EFI shell (snprom 10.54, SAL 5.04) on QEMU `altix350` and printed
`hello from Rust on IA-64`. The route, its versions and its gaps are in
[the IA-64 Rust toolchain study](../research/ia64-rust-toolchain.md); `tools/build ia64-efi` builds the
image and its disk.

- Boot log (the L1 console): [efi-hello-20261128.boot.txt](sintwo/efi-hello-20261128.boot.txt).
- Screenshot of that console: [efi-hello-20261128.png](sintwo/efi-hello-20261128.png).

What went wrong first:

1. `"arch": "ia64"` in the target spec: rustc panics on the first `extern "C"` function ("no lowering
   implemented"). `powerpc64` as a stand-in: the backend has no PowerPC `f128` type and stops in
   `core`. `mips64` (n64) works.
2. A 32 MiB disk formatted FAT32 by `mformat -F`: SGI's EFI mapped the partition (`blk1`) but gave
   `fs0:` "No mapping". The same disk at 64 MiB with FAT16 mounts.
3. `objcopy --target=efi-app-ia64`, as gnu-efi's makefile writes it, sets the input format too and
   refuses the ELF; `-O efi-app-ia64` works.
4. `<run-tool> run prom` refuses a disk on the Altix 350; `run linux --disk` with `--boot-command`
   lines is the way to type at the EFI shell.

The kernel-mode image (`tools/build ia64-drv`, `hello.sys`) links and passes its image check; no Windows
has loaded it.

## 2026-11-28: the tables SGI's firmware publishes, and Server 2003's loader at the EFI shell

Three proofs from [the design's order of work](../designs/sintwo-nt-platform.md#7-the-first-proofs-and-the-order-of-work),
all on QEMU `sgi-origami` `4683c780cff` (target ia64, `altix350`, `-smp 1`, `-m 2G`), SGI snprom 10.54 (SAL 5.04)
`shub1snprom.bin` (sha256 `51ccf9ad...34617`). The machine has no display, so each PNG is the captured console text
drawn in a terminal font by a throwaway script, not a screen capture.

### P1: `tables.efi` dumps the ACPI and SAL tables

`tools/build ia64-tables` builds `tables.efi` (Rust, [tables-efi](../../tools/toolchain/ia64/tables-efi/)) and a FAT16 disk.
It prints the EFI configuration tables, the RSDP, XSDT, every table behind it, and the SAL system table.

- Boot logs: [p1-tables-20261128.boot.txt](sintwo/p1-tables-20261128.boot.txt) (stock),
  [p1-tables-noacpiio-20261128.boot.txt](sintwo/p1-tables-noacpiio-20261128.boot.txt) (`NoACPIIO` set to 1 at the POD prompt in an
  earlier run on the same `--state` directory).
- Screenshots: [tables](sintwo/p1-tables-20261128.png), [DSDT and SAL](sintwo/p1-tables-dsdt-sal-20261128.png).

What the shell sees, checked against chips' `os-handoff-tables.md`:

| Item | Observed | chips |
|---|---|---|
| EFI | system table 1.10, vendor `INTEL`; three configuration tables: SAL system table, debug image info, ACPI 2.0 RSDP. No ACPI 1.0, MPS, SMBIOS or HCDP (no VGA device on the IO9) | matches |
| Processor state at entry | `psr` `0x1006018`: `dt`, `it`, `rt` all 0, `ic` 1, `db` 1 | not stated |
| RSDP | revision 2, OEM `SGI`, RSDT 0, XSDT set | matches |
| XSDT | four entries in order: `APIC`, `SRAT`, `SLIT`, `FACP`; creator revision `0x5c` | matches, except creator revision (chips says the table length, `0x44`) |
| MADT | length 0x38, local APIC address 0, flags 0; one local SAPIC entry (ACPI id 0, SAPIC id 0, EID 0, flags 5). No I/O SAPIC, interrupt override, NMI or local APIC entries | matches |
| SRAT | one memory range, domain 0, base `0x30_0000_0000`, length `0x10_0000_0000`; one processor, domain 0, flags 1 | matches |
| SLIT | 1 locality, value 10 | matches |
| FADT | revision 3; 32-bit `DSDT` and `FIRMWARE_CTRL` 0, `X_FIRMWARE_CTRL` set; PM profile 4, SCI `0x34`, flags `0x1041`, C2 and C3 latencies 101 and 1001; the four extended PM blocks are memory-space generic addresses with zero widths pointing into RAM; `RESET_REG` zero | matches, except `X_DSDT` (below) |
| SAL system table | revision `0x0302`, SAL_A and SAL_B `0x0504`, OEM `SGI`, product `SN2`; entry point `PAL_PROC` `0x01ff_f800`, `SAL_PROC` and gp `0x01ff_fc00`; platform features `0x08`; translation register at `0x0100_0000`, 2^24; one PTC domain with processor id 0; AP wake-up mechanism 0, vector `0x12` | matches |

**A DSDT exists at EFI time, and chips' account of when is wrong.** The FADT's `X_DSDT` is `0x3002a0c2f0`, not 0, with and without
`NoACPIIO`. The PROM prints `SAL ACPI: generating DSDT...DONE.` and `generating SSDTs...DONE.` before the EFI boot manager appears
(stock run only; the `NoACPIIO` run prints neither). But the table is a bare header: length 0x24, revision 2, OEM revision
`0x20001`, a good checksum over those 36 bytes, and the XSDT does not list it. Behind the header the same pool holds about 0x35c
bytes of AML that the length does not cover (read raw from memory): a `\_SB_` scope with a device `C4H000` whose `_HID` is
`"SGIHUB"` and a `_CRS` buffer, two PCI root bridge devices `P000` and `P001` (`_HID` `PNP0A03`, `_SEG` 2 and 1, `_BBN` 0) with
`_CRS` buffers of QWORD address-space descriptors, and then a table header `SSDTSN2`, length 0x95. The header's creator revision
is `0x370`, about the size of that AML (inferred), against `0x24` in the `NoACPIIO` run. So the namespace is built before EFI starts; what
is missing is the final length and the XSDT entries. **Inferred:** SGI's SAL fills those in when the OS makes its first SN I/O
call or sets the OS feature bits, as chips says. Windows makes neither, so it would see the header-only DSDT, an empty
namespace. The `NoACPIIO` run's AML bytes were not dumped (that build printed the header only).

The model's answer is one run on one PROM; real silicon is not shown.

What went wrong first:

1. `tables.efi` printed nothing and the PROM's POD prompt appeared: the EFI image's function descriptors all held code address 0.
   `objcopy -O efi-app-ia64` was given `-j .sdata` but not `-j .dynsym`, so the start-up code read symbol values from memory the
   image did not contain (found with [rsp.py](../../tools/toolchain/ia64/rsp.py): the descriptor area held the image base).
   hello.efi has no function-pointer relocations, so it had never shown it.
2. With that fixed, `&str` values printed blank or as junk and decimal numbers were missing. GCC puts small constants in
   `.sdata.*` and `.srodata.*`, which gnu-efi's linker script leaves as orphan sections that `objcopy -j` drops. A probe
   program of 14 formatting and loop cases found it; arithmetic, loops and calls into the firmware were fine.
3. A probe run gave nonsense after I replaced `probe2.efi` on the disk image with `mcopy` while the guest was running. The
   PROM's FAT driver had the old directory entry cached. Disk images are rebuilt between boots now.
4. The terminal rendering of the L1 log overprints the line after the shell prompt. The logs here are the raw capture with
   escape sequences removed.

### P2: `setupldr.efi` at SGI's EFI shell

Boot logs: [Server 2003 SP1](sintwo/p2-setupldr-sp1-20261128.boot.txt),
[RTM](sintwo/p2-setupldr-rtm-20261128.boot.txt). Screenshot: [SP1](sintwo/p2-setupldr-20261128.png).

The CD goes on the ISP12160 as target 2 (`--disk ISO,type=cd,target=2`). The shell maps it as `fs0:`
(`.../Scsi(Pun2,Lun0)/CDROM(Entry0)`), the El Torito image: `SETUPLDR.EFI` (904,192 bytes) and `EFI\boot\BOOTIA64.EFI`.
Typing `setupldr.efi` starts the loader and nothing more: **no console text, no return to the prompt**, with SP1 Enterprise
(the SP1 DVD image in the mirror is 718,471,168 bytes, 27 MB short of what its volume descriptor claims, but the directory
and the loader read fine) and with the Enterprise RTM CD. It never reaches the firmware-version check.

Where it stops, read through QEMU's gdb stub and `info registers` (SP1 and RTM alike):

- The CPU is in SGI's firmware at `0x01f080f0`, in a loop `0x01f01400` (the data nested TLB vector), `0x01f08000` ..
  `0x01f080f0`, back. A QEMU trace of exception deliveries shows one alternate data TLB miss, then 53,793 nested data TLB faults at the same address before it was stopped.
- The interrupted instruction is the loader's own, in a memset-like routine at `0x307a340930` (a store to
  `0x307a402448`, loader memory in the node's cacheable window), under `psr.dt` and `psr.rt` set and `psr.it` clear.
- The loader sets that state itself. Its first routine (disassembly of the shipped file) clears `psr.i` and `psr.ic`, writes
  `rr7`, zeroes all 16 protection key registers, purges TRs at three region 7 addresses and one address held in a loader variable,
  inserts its own TRs into `dtr` slots 1, 2, 4, 5 and 7 (and `itr` slots 1, 2, 4 and 7), sets `dcr`, and `rfi`s into virtual data mode.
  It keeps SGI's vector table (`iva` `0x01f00000`) and so leaves every later TLB miss to the PROM.
- The first miss is a region 0 alternate data TLB miss (vector `0x1000`, `ifa` `0x307a402448`). The PROM's handler then
  reads its per-CPU record at `0x3002483400` with `psr.dt` restored to 1, which is not mapped any more, so it faults inside
  itself, and the nested handler returns to the same load. Writing that mapping down for the next step: the firmware's alt
  DTLB handling of region 0 works for a program that leaves the TRs alone (a probe that set `psr.dt` and `psr.rt` and read
  an unmapped region 0 address got the right value); it does not survive the loader's TR and key register rewrite.
- Settled in [the next entry](#2026-11-28-the-loop-is-sgis-timer-interrupt-handler-and-a-shim-gets-setupldr-past-it): the PROM pins nothing at EFI time and the model is right. Original question: whether SGI's PROM pins any of dtr slots 1, 2, 4, 5 or 7 for its own use (a loader that overwrites them would
  break the same way on silicon, and the failure is then the PROM's), or whether the model's `ptr.d`, `itr.d` or key
  register handling removes more than the architecture says (the failure is then the model's). A probe that wrote the loader's
  `rr7`, key registers and five `dtr` slots from `tables.efi`-style code also dropped into POD, which is consistent with
  either. QEMU has no command to list the TRs; the next step is a TR dump (`PAL_VM_TR_READ` from an EFI program, or an HMP
  command from the ia64-qemu session) before and after.

What the firmware-version check compares, from the SP1 loader's code (shipped binary, no source): it is an SMBIOS check. The
routine at `0x0c04ca00` finds the SMBIOS entry point's structure table (length at +0x16, address at +0x18), the caller at
`0x0c04cc40` takes the BIOS Information structure (type 0), skips to its BIOS Version string (index at +5), scans it for the character codes of `.` and a newline and compares a number from it with 71 or 103 (which depends on a helper's
result on the string; the parse was read only as far as the compare), printing
`Your system's firmware version is less than %d.` and spinning in a one-instruction loop when it is smaller. With no SMBIOS table
the routine returns 0 and the check is skipped, as SGI's PROM presents it. A separate routine tests bits 39:32 of a value against `0x22` and prints `Your Itanium system's PAL version is less than 0x%x.`
(argument 0x23); which PAL call supplies the value was not traced. Another routine rejects pre-B3 steppings. **Consequence for `sintwo.efi`:** when it adds an SMBIOS table, its type 0 BIOS Version string has to carry a
version number of at least 103 to be safe. This loader also carries a message that says the PROM is below the required revision level and
names SGI customer support; which condition selects it is not read. The RTM loader was not disassembled.

Server 2003 RTM is the design's fallback only if SP1 refuses on that check. It does not get that far, and RTM stops in the same
loop, so RTM changes nothing.

### P3: not reached

The kernel starts after `setupldr.efi` has loaded and run its menu, which it does not do. No stop code was read. Stock Windows
cannot run on this PROM and model until the loop above is explained. Gaps for the ia64-qemu session: a TLB/TR dump command, and
a check of `ptr.d`, `itr.d` and protection key register behaviour against the SDM.

### Housekeeping

The throwaway root's disk quota was full for about an hour from about 23:50 to 00:06 (MST) while other sessions ran: every write
into the scratch directory failed with "No space left on device" and no run could start until space came back. The same host
was at load average 190 to 340 throughout, so a launch took 6 to 25 minutes.
