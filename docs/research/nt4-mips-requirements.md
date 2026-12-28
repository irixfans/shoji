# Windows NT 4.0 for MIPS: what the shipped boot chain asks of a machine

Feasibility spike. Question: what do the shipped NT 4.0 MIPS osloader, setup
loader, kernel and HAL interface require of a machine, so that a custom HAL on
an SGI MIPS machine (O2, Octane, Origin) can be judged. Nothing here is a
design; it is a requirements list with evidence.

## Method and sources

Ratings: **E** established (a published document says it), **O** observed
(read in a shipped binary, address given), **I** inferred (deduced from
observations), **U** unknown.

| Tag | Source |
|---|---|
| ISO | `NTWKS40A.iso` (NT 4.0 Workstation, build 1381, English) from the zx.net.nz mirror, `MIPS\` directory. Files: `NTOSKRNL.EXE` (sha256 `538c47cc8173a109...`), `NTKRNLMP.EXE`, 15 HAL DLLs, `OSLOADER.EX_` (MS cabinet, unpacked: `b906a56cdaf1c535...`), `SETUPLDR` (`2b0b64ea87d69090...`), `TXTSETUP.SIF`. |
| DDK4 | Windows NT 4.0 DDK, MSDN 94396, January 1997: `ddk\inc\NTDDK.H`, `ddk\bin`. |
| VC | Visual C++ 4.0 RISC Edition for MIPS and Visual C++ 2.0 for MIPS (winworldpc ISOs). |
| ARC | ARC specification 1.2, Library `library/cache/arc/arc-specification-1.2.pdf` (page numbers are PDF pages, equal to printed pages). |
| R10K | MIPS R10000 User's Manual v2.0, Library `library/cache/mips/r10000-users-manual-v2.0.pdf`. |
| NEC10K | NEC VR10000/VR12000 User's Manual R3 (May 1998), `library/cache/mips/nec-vr10000-um-r3-199805.pdf`. |
| VR5K | NEC VR5000 User's Manual, `library/cache/mips/nec-vr5000-user-manual-200104.pdf`. |
| QEMU | QEMU system documentation, MIPS targets page (lists `pica61` and `magnum`, R4000, G364). |

Binaries were disassembled in Ghidra 12.1.3 (language `MIPS:LE:64:64-32addr`,
PE images flattened by RVA and OSLOADER/SETUPLDR sections flattened at their
link addresses, functions seeded from `.pdata` and exports, COFF symbols for
the loaders) and cross-checked with `mips64-linux-gnuabi64-objdump -m mips:4000`.
Addresses below are link-time virtual addresses: kernel image base `0x10000`,
HAL base `0x80010000`, osloader and setupldr base `0x80600000`.
OSLOADER and SETUPLDR still carry COFF symbol names; the kernel and HALs are
stripped and only exports are named. No leaked source and no Windows Research
Kernel was opened. The R4000 and R4400 manuals were not found in the Library
(search returned nothing), so R4000 facts rest on binaries and on the
NEC VR10000 and VR5000 manuals.

Not covered: the user-mode subsystem, `win32k`, `setupdd.sys`, the multiprocessor
kernel beyond its import list, networking, and anything needing a running guest.
One instruction in HALFXS (`0x800166f4`) did not decode in Ghidra; not examined.

## Bottom line

* The kernel does not reject any processor by PRId. It reads PRId once and
  branches only for implementation `0x09` (R10000) and for R4000 revision 2.x.
  Every other part, R4600, R5000, RM7000 and R12000 included, takes the
  generic R4000/R4400 path. Whether that path is correct on a given part is a
  hardware question the binaries cannot answer (section 1).
* All cache maintenance is in the HAL. The kernel contains no `cache`
  instruction. The shipped NEC R98B HAL ("RISCServer 10000") is the one worked
  example of an R10000 HAL.
* The hard constraints are memory and bus shape, not the CPU: the kernel is
  little-endian with 32-bit addresses, loader-allocated structures must lie in
  the first 512 MiB of physical memory, RAM must exist at physical page 0, the
  physical address in a PTE is 36 bits, and every device register access is a
  plain load or store with no HAL hook (sections 2 and 3).
* The firmware contract is small: 14 ARC entry points for an NT boot (16 for
  text-mode setup), a configuration tree with a few mandatory cache entries, and a memory map. After the HAL
  starts, the shipped HALs do not call the firmware (section 4).
* The toolchain on the media is MIPS-hosted only (section 6).

## 1. Processors

### 1.1 What the kernel checks

| Fact | Evidence | Rating |
|---|---|---|
| The kernel entry point is a jump to the startup routine at `0x122638`, which takes the loader block in `a0`. Its first act writes Status `0x20000000` (CU1 only; BEV, KX, SX, UX, IE, ERL, EXL clear). | `NTOSKRNL.EXE` entry `0xa0764`, `j 0x122638`; `0x12264c`-`0x122650` | O |
| It is the only place that reads PRId and Config. One `mfc0 PRId` (`0x122688`) and one `mfc0 Config` (`0x122684`) exist in the whole image, text and INIT sections. | objdump of `0x102c0`-`0xfeb00` and `0x11c900`-`0x131450` | O |
| PRId implementation `0x09` (R10000) selects: a write of `0xf000` to CP0 register 21 (`0x1226b8`); a TLB size of 64 instead of 48 (`0x1226cc`-`0x1226d4`); an R10000 TLB-refill template; a different slot 2 in the exception-code table (`0xf76dc` instead of `0xf76d0`); `ImageNumberHigh` `0x168` instead of `0x166` (`0x120c64`-`0x120c7c`). | listing `0x1226a8`-`0x1226bc`, `0x1228a0`-`0x1228ac`, `0x120c38`-`0x120c80` | O |
| `(PRId & 0xfff0) == 0x420` (implementation 4, revision 2.x, an early R4000) selects a refill template with five extra instructions (a Status toggle workaround) copied to `0x80000000`. | copy loop in `0x122638`; template `0xb1900`-`0xb194c` | O; the reading as "R4000 rev 2.x" is I |
| All other PRId values copy the plain R4000 refill template `0xb1914`-`0xb194c`. The R10000 template differs by one thing: PTEs are loaded with `lwu` instead of `lw` (zero extension, so bit 31 of the PTE does not spread into EntryLo bits 63:32). | objdump of `0xb1900`-`0xb1984`: `lw` at `0xb1924`, `lwu` at `0xb195c` | O |
| PRId is stored in the PCR (`0xfffff4bc`); `KeProcessorLevel` and revision are its two bytes; the shared user data page gets two 16-bit values (`0x162`, then `0x166` or `0x168`) at `0xffffe038` and `0xffffe03a`. These look like the lowest and highest accepted image machine numbers (R3000, R4000, R10000). | `0x120c38`-`0x120c80`; PCR use at `0x123b24`-`0x123b7c`, `0xccab0` | O; meaning I |
| Config is used only as `Config & 7` (the K0 cache algorithm). It becomes `PCR.CachePolicy` (`0xfffff4dc`) and, shifted left 3, the cache field of every PTE the kernel builds (`0xfffff518`). The kernel runs with whatever K0 the firmware left. Uncached pages use cache field 2 (`0x10`). | `0x1226a4`, `0x1226b4`, `0x122770`; `MmMapIoSpace` at `0xf1b14`; `MmAllocateNonCachedMemory` at `0x89f3c` | O |
| The general-exception entry at `0x80000180` (code at `0xeb358`) saves `k1` in CP0 LLAddr (`mtc0 k1,LLAddr` at `0xeb35c`, restored at `0xeb3e4`) and uses TagLo as scratch (`0xeb3ac`, `0xeb3c8`). | objdump `0xeb358`-`0xeb3f0` | O |
| The kernel needs 64-bit integer instructions in kernel mode. The text contains 1,675 `ld`, 1,505 `sd`, 119 `daddu`, 253 `dsll`, 10 `lld`, 6 `scd`; the trap frame saves 64-bit GPRs (`sd` at `0xf5064`-`0xf511c`); `dmfc0` reads BadVAddr, EPC and XContext. It never leaves 32-bit addressing: startup clears Status.KX. | objdump counts; `0xf4fe8`-`0xf511c` | O |
| The kernel and osloader expect a usable FPU: Status.CU1 is set at startup (FR clear); osloader executes `cfc1 FIR` (`0x8060ee78`). | `0x12264c`; osloader `BlQueryImplementationAndRevision` | O |
| There is no instruction-set or PRId rejection path in the loaders. Their only PRId use formats the CPU identifier text ("%s - Pr %d/%d, Fp %d/%d") when the SPB RestartBlock is NULL. | osloader `0x8060ee78`, `BlSetupForNt` at `0x80605b60` | O |

### 1.2 What this means per part

| Part (PRId implementation) | Kernel path | Remaining questions |
|---|---|---|
| R4000/R4400 (`0x04`) | generic, or early-rev template | none from the kernel; this is the design target. |
| R4600 (`0x20`), R4700 (`0x21`) | generic | NT shipped an R4600 HAL (`HALFXSPC`, "MIPS R4600-based", computer type `*Orion`; TXTSETUP.SIF `[Map.Computer]` and `[Hal]`). Its D-cache sweep has two `cache 0x1` sites where `HALFXS` has one, which suggests a two-way index loop (I). E for "NT supported it", O for the HAL. |
| R5000 (`0x23`) | generic | LLAddr is read/write on the VR5000 (VR5K p.132), so the scratch use is safe. No NT HAL for it on the media. Cache ops would be the HAL's job (U: not examined). |
| RM7000 (`0x27`) | generic | Not examined. The Library holds `nec-rm7000-ds-7000-rev1.2.pdf`; LLAddr behaviour, tertiary cache and Config differences unread. U. |
| R10000 (`0x09`) | R10000 path | NEC's manual calls LLAddr "a read/write scratch register used for NT compatibility" (NEC10K p.263). E. The R98B HAL is the worked example. |
| R12000 (`0x0e`) | **generic R4000 path**, TLB count default 48, `ImageNumberHigh` 0x166, no register-21 write, `lw` refill | All five R10000-only behaviours above are skipped because the test is `imp == 0x09`. The HAL can set `KeNumberTbEntries` to 64 itself (HALFXS does so, section 1.3), but the `lw` sign-extension and the missing CP0 register-21 write on an R12000 are unverified. U; see unknowns. |

The CP0 register 21 write (`mtc0 ...,$21` with `0xf000`, encoding `0x408aa800`)
is not described in the R10K or NEC10K register chapters I read (NEC10K
pp.244-269 only partly read; CP0 register 22 is the Diagnostic register, p.269). U.

### 1.3 Processor-specific code: where it lives

| Area | Location | Evidence |
|---|---|---|
| TLB size | the HAL, through the data import `KeNumberTbEntries`. HALFXS stores 48 in phase 0 of `HalInitSystem` (`*DAT_80010394 = 0x30`, slot is `KeNumberTbEntries` in its import table) and `KeNumberProcessIds` 0x100. HALR98B stores 64 or 48 by testing bit 7 of a chipset register (`0x8004997c`). The kernel also seeds 48 or 64 for processor 0 (`0x1226d0`-`0x1226dc`). | O |
| Fixed TLB entries | The kernel wires five: Wired is 5 (`0x1226a0`); it uses entry 0 (PCR pair at `0xffffe000`), 1 (user mirror pair at `0x7fffe000`) and 2 (page directory pair at `0xc0300000`). Entries 3 and 4 remain for the HAL via `KeFillFixedEntryTb(&entry, va, index)`; HALFXS uses index 4 for `0xffffc000`. 4 KiB pages only (PageMask 0). | O |
| Cache control | **Entirely in the HAL.** Zero `cache` instructions in `NTOSKRNL.EXE` and `NTKRNLMP.EXE` text and INIT. Every HAL implements `HalSweepIcache`, `HalSweepDcache`, `HalSweepIcacheRange`, `HalSweepDcacheRange`, `HalFlushDcachePage`, `HalPurgeDcachePage`, `HalPurgeIcachePage`, `HalZeroPage` (R4000 family: `cache 0xd`/`0xf` create-dirty-exclusive), `HalFlushIoBuffers`, `HalChangeColorPage`, `KeFlushWriteBuffer`. The sweeps read cache size and fill size from PCR (`0xfffff484`-`0xfffff4a0`), which the kernel copies from the loader block. | O |
| R10000 cache handling | HALR98B only. `HalSweepDcache` (`0x80020274`) and `HalSweepIcache` (`0x80020424`) read PRId and, when the implementation is `0x09`, repeat every index op at way 1 (`cache 0x1,0x1(a0)`, `cache 0x3,0x1`, `cache 0x2,0x1`, `cache 0x0,0x1`); `HalZeroPage` has no create-dirty-exclusive; `FUN_8001f6d4` probes cache sizes with index load/store tag ops. | O |
| FPU | The kernel saves FP state in the trap frame and uses `cfc1`/`ctc1` and `ldc1`/`sdc1` with FR clear. No PRId-dependent FPU code found. | O (limited) |
| HAL checks of PRId | Only HALR98B (10 reads), HALNTP (6) and HALSNIP/HALSNI4X (1 each); all are cache or board identification, none a rejection. | O |

### 1.4 HALs on the disc

All 15 HALs have the same 69 exports (identical set, checked) and machine type
`0x166`. Computer-to-HAL mapping from `TXTSETUP.SIF` `[Map.Computer]`/`[Hal]`:

| HAL | Computer text(s) the loader matches | Notes |
|---|---|---|
| `HALFXS` | `*Jazz` (MIPS R4000/R4400 Jazz) | smallest HAL, 63 kernel imports; best reference for a minimal one |
| `HALFXSPC` | `*Orion` (MIPS R4600) | two-way caches |
| `HALACR` | `PICA-61` | QEMU `pica61` target |
| `HALR98B` | `NEC-RA98`, `NEC-RB98` (display name "NEC RISCServer 10000, P-Series/250/S-Series/200") | the R10000 HAL; 79 kernel imports; calls `HalCallBios` (an x86 BIOS call) from `HalReturnToFirmware` |
| `HALR98MP`, `HALR94A`, `HALR96B`, `HALNECMP`, `HALDUOMP` | NEC and Duo | R4400, some MP |
| `HALSNIP`, `HALSNI4X` | RM200/300/400 PCI, RM200/RM400-MT | Siemens; `HALSNIP` calls the SPB private vector at `HalReturnToFirmware` (`_DAT_80001028`) |
| `HALNTP` | NeTpower Falcon | |
| `HALDTI`, `HALTYNE`, `HALFLEX` | DeskStation | |

E for the table (`TXTSETUP.SIF` lines 3017-3092 and 4253-4270); O for the HAL
properties. Which parts R98B was meant for beyond "NEC RISCServer 10000" is not
stated by the disc. The name "10000" is the NEC model number; the HAL contains
R10000 handling (section 1.3), so the part is the R10000. I.

## 2. Physical memory model

| Question | Finding | Evidence | Rating |
|---|---|---|---|
| Is RAM assumed in KSEG0? | Everything the loader hands the kernel is addressed as `page << 12 \| 0x80000000`: loader heap, kernel and HAL images, kernel stack, interrupt stack, panic stack, PCR and PDR pages, initial process/thread/PRCB page. There is no bound check. The loader's allocator is first-fit over the firmware's free descriptors, in ascending order. So all of these must come from physical memory below 512 MiB, and the firmware must leave enough free memory there. | `BlMemoryInitialize` `0x806029cc`; `BlSetupForNt` `0x80605b60`; `BlLoadImage` `0x806049f4` (`iStack_530 << 12 \| 0x80000000`) | O (I for "must", since an allocator choosing a higher block would break) |
| Must the kernel or osloader start at physical 0? | No. Kernel and HAL are loaded at their preferred page `ImageBase & 0x1fffffff` if that range is free (kernel `0x10000`, HAL `0x80010000`, both prefer physical `0x10000`) and relocated otherwise (`LdrRelocateImage`). The HAL therefore always relocates. OSLOADER and SETUPLDR are linked at `0x80600000` (ECOFF text start), so the firmware must load them at physical 6 MiB and describe the range as `LoadedProgram`. | `BlLoadImage`; OSLOADER ECOFF header | O |
| Must descriptors start at physical 0? | The kernel copies exception code to physical `0x0`, `0x80`, `0x100` (through KSEG1) and `0x180` and writes `0xbfc00300` at physical `0x400`. RAM must exist at page 0. The ARC spec says the same (ARC p.51: "memory exist for all of page 0"). | copy loops at `0x1229f8`-`0x122ae8`; ARC p.51 | O, E |
| Minimum memory | `KeBugCheckEx(0x7d, ...)` if the free total is below `0x400` pages (4 MiB). | `FUN_000c7864` (the loop over loader descriptors, `KeBugCheckEx(0x7d,...)`) | O |
| Highest page the PFN database supports | PFN database entries are `0x18` bytes each and sized from the *highest* physical page, not the amount of RAM; it is allocated from the largest free block that ends below page `0x20000` (512 MiB). Memory above 512 MiB is accepted but its page frames cost low memory. | `FUN_000c7864` descriptor loop (`0x1ffff < last page` excludes a block from PFN placement); `MmHighestPhysicalPage * 0x18` sizing | O; I for the cost |
| Adjoining free descriptors | The loader hands the kernel one block for two adjoining free ARC descriptors, so a list cut at 512 MiB must keep a page between them, or the PFN database finds no large block below page `0x20000`. | loader and firmware lists in the RAM image of a stop, IP35, 2026-12-27 | O |
| PTE physical width | 24-bit page frame number at PTE bit 6 (EntryLo layout): `MmMapIoSpace` masks `0xffffff` then shifts left 6 (`0xf1b14`); fixed entries use `pfn << 6 \| 7 \| cache << 3`. That is 36 physical bits (64 GiB). | `MmMapIoSpace`, startup `0x1226f0`-`0x122768` | O |
| Can the HAL map devices anywhere? | Anywhere in 36 bits, via `MmMapIoSpace(PhysicalAddress /*64-bit*/, length, CacheType)` (cached or uncached only) or by `KeFillFixedEntryTb` with entries 3 and 4. | HAL imports; `MmMapIoSpace` | O |
| 36 bits against wider parts | The R10000 EntryLo PFN field is 28 bits, bits 33:6 (NEC10K p.245). NT's PTE software bits sit above bit 29: a write to a protected page tests PTE bit 31 as a copy-on-write style flag (`0xca674` region: `iVar3 < 0` returns an access failure, bit 2 tests Dirty). On an R10000 those bits are page-frame bits. The R10000 refill template zero-extends but does not clear bits 31:30. So valid PTEs with bit 31 or 30 set would address physical bit 37 or 36 on a part that decodes them. | `0xb195c`; `0xca674`; NEC10K p.245 | O for the code, I for the collision; **U** whether NT ever sets 31:30 in a *valid* PTE (not traced) |
| KX or 64-bit addressing | Startup clears KX and the kernel runs with 32-bit sign-extended addresses (KSEG0 `0x80000000`, KSEG1 `0xa0000000`, KSEG2/3 `0xc0000000`+). I found no code that sets KX or UX; not exhaustively proven (338 `mtc0 ...,Status` sites, mostly save/restore). Page table is the 4-byte-PTE linear array at `0xc0000000`; Context register starts at `0x80000000`. | `0x12264c`; refill at `0xb1914`; Context at `0x12268c` | O (startup), U (exhaustive) |
| User and system layout | User space `0x00010000`-`0x7ffeffff`; system space starts `0xc0800000`; PCR at `0xfffff000`; kernel stack 12 KiB; 9 IRQLs (HIGH_LEVEL 8). | DDK4 `NTDDK.H` lines 4503-4540, 4761-4793, 6535 | E |

The loader also restricts itself to the first descriptor ordering the firmware
supplies: ARC types are mapped `FreeContiguous (7)` to Free, `SpecialMemory (8)`
to a special-memory type, and anything else is copied as is
(`BlMemoryInitialize`). It requires exactly one `LoadedProgram (4)` descriptor
to exist, otherwise it fails with status `0x10`. Its heap is the top `0x18`
pages (96 KiB) of the free block that ends where the loaded program begins, or
else of the first free block of at least that size. O.

## 3. Byte order

* The shipped OSLOADER, SETUPLDR, kernel and HAL are little-endian (`MIPSEL`
  ECOFF, PE machine `0x166`). O.
* Nothing in the kernel or HAL interface changes endianness. The kernel never
  writes Config and never uses Status.RE. The DDK defines `READ_REGISTER_ULONG`,
  `WRITE_REGISTER_ULONG` and the port forms for MIPS as plain `volatile`
  loads and stores through the mapped pointer followed by `KeFlushWriteBuffer`
  (DDK4 `NTDDK.H` lines 4606-4760). A driver accesses registers directly, so no
  HAL hook can swap bytes. E.
* So byte lanes are a property of the CPU mode and the bus, not something NT
  offers. Host endianness is a reset-time mode bit on the R10000 (`MemEnd`,
  SysAD bit 15; R10K p.165, Table 8-1), loaded during power-on or cold reset.
  I did not find a documented runtime way for the R10000 to flip it. E for the
  mode bit, U for how the SGI CPU modules wire it.
* The R10000's `Kseg0CA` mode bits (R10K p.164) are what NT will read as K0
  and use as the page cache algorithm (section 1.1).
* Consequence for a HAL: either the machine's bridge swaps bytes for device
  registers (a bridge feature, per device), or every register is swapped in the
  HAL's own code; the latter cannot cover third-party drivers, which would need
  rebuilding with swapping macros. I.

## 4. Firmware contract

### 4.1 What the loaders call

SPB at physical `0x1000` (ARC p.51): the loaders read `FirmwareVectorLength` at
`0x8000101c` and `FirmwareVector` at `0x80001020` (cached view, so firmware must
make physical `0x1000` readable through KSEG0) and the Restart block pointer at
`0x8000100c`. The vector length decides whether optional entries are called (`0x88 <
length` before `FlushAllCaches`, `0x90 < length` before `GetDisplayStatus`).

Offsets and indices below are the ARC vector (ARC Table 4-4, p.98). The table
there lists `GetReadStatus` at `0x64`, the same as `Read`; the loaders use
`0x68` for `GetReadStatus` and `0x64` for `Read`, matching the spec's index
order.

| Entry (offset) | OSLOADER | SETUPLDR | Use |
|---|---|---|---|
| GetPeer (0x24), GetChild (0x28), GetConfigurationData (0x30) | yes | yes | copies the whole configuration tree into the loader block (`BlConfigurationInitialize`) |
| GetMemoryDescriptor (0x48) | yes | yes | `BlMemoryInitialize` |
| GetTime (0x50) | yes | yes | FAT directory timestamps |
| GetRelativeTime (0x54) | yes | yes | boot-menu timeouts |
| Open (0x5c), Close (0x60), Read (0x64), Seek (0x70) | yes | yes | disk, CD, console |
| GetReadStatus (0x68) | yes | yes | keypress poll in the configuration prompt |
| Write (0x6c) | yes | yes | console output and ANSI escape sequences |
| GetEnvironmentVariable (0x78) | yes (`LastKnownGood`) | yes | |
| FlushAllCaches (0x88) | yes (`BlSetupForNt`, before jumping to the kernel) | yes | |
| Restart (0x14) | no | yes (3 sites) | setup's "ENTER=Restart Computer" |
| GetDisplayStatus (0x90) | no | yes | text size for setup |
| Load, Invoke, Execute, Halt, PowerDown, Reboot, EnterInteractiveMode, GetParent, AddChild, DeleteComponent, GetComponent, SaveConfiguration, GetSystemId, GetDirectoryEntry, Mount, SetEnvironmentVariable, GetFileInformation, SetFileInformation, TestUnicodeCharacter | not referenced | not referenced | O (decompiled references to `*(0x80001020 + off)`; filesystem calls are done by the loader's own FAT, HPFS, NTFS and CDFS code over Read/Seek) |

O for the table (scan of the decompilation of both loaders for
`_DAT_80001020 + offset`).

### 4.2 Start-up arguments, environment, files

* Entry: the loader receives `argc`, `argv` (ARC `Load` convention); only `argv`
  is parsed. Variables looked up by `name=` prefix: `consolein`, `consoleout`,
  `systempartition`, `osloadpartition`, `osloadfilename`, `osloadoptions`,
  `osloader` (OSLOADER); `osloadfilename`, `osloadpartition`, `osloadoptions`
  (SETUPLDR). Banner "OS Loader V4.00" goes to `consoleout`. Environment
  variable: `LastKnownGood`. O (`BlOsLoader`, `BlGetArgumentValue` callers, string
  addresses `0x80600870`-`0x80600910`).
* OSLOADER parses `osloadoptions` for `HAL=` and `KERNEL=` (names of the HAL and
  kernel files, defaults `hal.dll`, `ntoskrnl.exe`) and `SOS` (verbose load
  list). It loads `\System32\ntoskrnl.exe` and `\System32\hal.dll` from the OS
  partition, `\System32\config\system` (the registry hive), the NLS tables,
  the OEM HAL font and every boot-start driver. O.
* Machine image: both loaders are little-endian MIPS **ECOFF**
  (`MIPSEL MIPS-II ECOFF`, magic `0x166`, text start `0x80600000`). The firmware
  loader must accept that and honour the link address. O.
* The firmware must read files from the system partition and the OS partition
  (FAT in practice; the loaders then read NTFS, HPFS and CDFS themselves through
  raw Read/Seek on `...partition(n)` and the whole-disk `partition(0)` path). O.

### 4.3 Configuration tree

Class and type numbers are the ARC enumerations (ARC p.59-62). Lookups the
loaders and HALs perform (`KeFindConfigurationEntry`, `BlSearchConfigTree`):

| Class, type | Who | Effect | Required? |
|---|---|---|---|
| System (0), ARC (0) | OSLOADER `BlSetupForNt`, SETUPLDR `SlDetectHal` | SETUPLDR matches the component *Identifier* string against `TXTSETUP.SIF [Map.Computer]` (case-insensitive exact, or a leading `*` means substring) to pick the HAL; unmatched becomes "Other (requires an OEM driver diskette)", which reads `txtsetup.oem` | for setup: yes |
| Processor (1), CentralProcessor (1) | OSLOADER | rewrites the identifier text with PRId and FIR | no |
| Cache (2), PrimaryIcache (3) and PrimaryDcache (4) | OSLOADER `BlSetupForNt` | size and line size into the loader block; **missing returns status 7 and the boot fails** | **yes** |
| Cache (2), SecondaryCache (7), else SecondaryDcache (6) + SecondaryIcache (5) | OSLOADER | optional second-level sizes; none present is accepted (zeroed) | no |
| Adapter (3), ScsiAdapter (10) | SETUPLDR | SCSI detection | for setup |
| Controller (4), DisplayController (19) | SETUPLDR; every HAL's display and `HalDisplayString` setup | video detection | for setup, display |
| Controller (4), SerialController (17) | every HAL (`HalInitSystem`) | kernel debugger port | no |
| Peripheral (5), DiskPeripheral (25) | OSLOADER `BlGetArcDiskInformation` | for each disk, the loader forms its ARC path from the tree, opens `<path>partition(0)`, reads sector 0 (2048 bytes for a CD), checksums it, records the MBR signature (offset `0x1b8`) | boot disk: yes |
| Adapter (3), EisaAdapter (8) | OSLOADER | tree is reorganized for EISA bus data | no |

The cache component Key is read as: bits 0-15 log2 of the size in 4 KiB units,
bits 16-23 log2 of the line size, bits 24-31 lines per block; the loader
computes size and fill size from them (the decoding is O in `BlSetupForNt`; the spec's Component Key section, listed
at ARC p.64 in the table of contents, was not re-read). The node layout is the ARC component structure
(ARC p.59) with the loader's tree-node header in front (parent, child, sibling).

ARC disk paths understood by the name generator (`BlGenerateDeviceNames`,
`BlGetPathMnemonicKey`): `multi(n)disk(n)rdisk(n)partition(n)`,
`scsi(n)disk(n)rdisk(n)partition(n)`, `cdrom(n)`, `fdisk(n)`, `eisa(...)`,
`net`. The strings `multi(0)disk(0)fdisk(%d)`, `cdrom` and `rdisk` appear in
SETUPLDR. O.

### 4.4 Memory descriptors

The firmware must supply, in ARC types: ExceptionBlock (0), SystemBlock (1),
Free (2) or FreeContiguous (7), LoadedProgram (4), and may supply Bad (3),
FirmwareTemporary (5), FirmwarePermanent (6), SpecialMemory (8). The loader
converts 7 to Free and 8 to its special-memory type; `GetMemoryDescriptor` must
iterate until NULL. Details in section 2. O.

### 4.5 What the loader hands the kernel

`BlOsLoader` ends by calling the kernel entry with one argument, a pointer to the
loader block in KSEG0 (`0x80641208` heap object). Fields consumed by the kernel
startup at `0x122638` and by the HAL (offsets from the loader block): `+0x18`
kernel stack top, `+0x1c`/`+0x20`/`+0x24` initial PRCB, process and thread
(in the third page of a 3-page descriptor), `+0x30` configuration tree root
(HALs read it as `param_2 + 0x30`), `+0x34`-`+0x44` ARC and NT device/path
names and the load options string, `+0x4c` the ARC disk information list,
`+0x5c` interrupt stack, `+0x60`-`+0x6c` first-level data and instruction cache
size and fill size, `+0x70` GP value (from PE data directory 8 of the kernel),
`+0x74` panic stack, `+0x78`/`+0x90` PCR pages, `+0x7c` PDR pages,
`+0x80`-`+0x8c` second-level cache sizes. O. These are not a documented
contract; they come from reading two functions.

### 4.6 What happens after the kernel starts

The kernel never calls the firmware vector. Its only contact with firmware
state is copying the SPB restart-block pointer (`0x8000100c`) into a PRCB field
on processor 0 (`+0xc`, in the per-processor init routine `0x123a44`) and
writing `0xbfc00300` at physical `0x400` (startup `0x122ad8`-`0x122ae8`; purpose
unknown). The shipped
HALs implement `HalReturnToFirmware`, `HalGetEnvironmentVariable`,
`HalSetEnvironmentVariable`, `HalQueryRealTimeClock` and `HalDisplayString` by
programming the machine's own NVRAM, RTC, reset and video hardware directly
(HALFXS: `0x800153dc`, `0x80010a38`; HALR98B: `HalReturnToFirmware` at
`0x800181e0`; HALNTP and HALACR the same). Only HALSNIP and HALSNI4X call the SPB
*private* vector from `HalReturnToFirmware`. So an ARC firmware is needed to
boot and then goes away, and the HAL owns the console, RTC, NVRAM and reset. O.

### 4.7 Text-mode setup, beyond the loader

SETUPLDR names these files: `txtsetup.sif`, `winnt.sif`, `setupreg.hiv`,
`setupdd.sys`, `ntdll.dll`, `hal.dll`, `ntoskrnl.exe`, `fastfat.sys`,
`kbdclass.sys`, `i8042prt.sys`, `floppy.sys`, `vga.sys`, `videoprt.sys`,
`scsiport.sys`, `vgaoem.fon` and `txtsetup.oem` (strings in the image). The
computer type picks the HAL, which is copied under the name `hal.dll`
(`txtsetup.sif` `[hal]`, lines 3048-3069). An unlisted machine can take the OEM
path ("Other (requires an OEM driver diskette)"), with `txtsetup.oem` on a
floppy found as `multi(0)disk(0)fdisk(n)`. O.

Inferred consequences: text-mode keyboard input goes through `i8042prt` (an
i8042-compatible keyboard controller, found through the configuration tree's
keyboard controller) unless the OEM disk supplies another driver; video falls
back to `vga.sys` over `videoprt.sys` unless a display driver is matched, and
`HalDisplayString` (the HAL's own text output, using the loader-supplied font)
carries the boot-time text. What `setupdd.sys` needs beyond that was not read. U.

## 5. HAL interface

### 5.1 Exports the kernel imports from `HAL.dll` (43, uniprocessor kernel)

`HalInitSystem`, `HalInitializeProcessor`, `HalAllProcessorsStarted`,
`HalReportResourceUsage`, `HalTranslateBusAddress`, `HalGetInterruptVector`,
`HalEnableSystemInterrupt`, `HalDisableSystemInterrupt`, `HalAdjustResourceList`,
`HalAllocateAdapterChannel`, `HalAllocateCommonBuffer`,
`HalGetDmaAlignmentRequirement`, `HalFlushIoBuffers`, `HalSweepIcache`,
`HalSweepDcache`, `HalSweepIcacheRange`, `HalSweepDcacheRange`,
`HalChangeColorPage`, `HalZeroPage`, `KeFlushWriteBuffer`, `HalProcessorIdle`,
`HalSetTimeIncrement`, `HalSetProfileInterval`, `HalStartProfileInterrupt`,
`HalStopProfileInterrupt`, `HalQueryRealTimeClock`, `HalSetRealTimeClock`,
`HalReturnToFirmware`, `HalGetEnvironmentVariable`, `HalSetEnvironmentVariable`,
`HalDisplayString`, `HalQueryDisplayParameters`, `HalSetDisplayParameters`,
`IoAssignDriveLetters`, `IoReadPartitionTable`, `KeQueryPerformanceCounter`,
`KeStallExecutionProcessor`, `KdPortInitialize`, `KdPortSave`,
`KdPortRestore`, `KdPortPollByte`, `KdPortPutByte`, `KdPortGetByte`.
The multiprocessor kernel adds `HalCalibratePerformanceCounter`,
`HalStartNextProcessor` and `HalRequestIpi` (3 extra). O (import tables of
`NTOSKRNL.EXE` and `NTKRNLMP.EXE`).

Every HAL on the disc exports the same 69 names; the extra 26 beyond the
kernel's 43 are used by drivers, notably `HalGetBusData`, `HalSetBusData`,
`HalGetBusDataByOffset`, `HalSetBusDataByOffset`, `HalAssignSlotResources`,
`HalGetAdapter`, `IoMapTransfer`, `IoFlushAdapterBuffers`, `IoFreeAdapterChannel`,
`IoFreeMapRegisters`, `HalFlushCommonBuffer`, `HalFreeCommonBuffer`,
`HalReadDmaCounter`, `HalAllocateCrashDumpRegisters`, `HalAcquireDisplayOwnership`,
`HalMakeBeep`, `HalCallBios`, `HalFlushDcachePage`, `HalPurgeDcachePage`,
`HalPurgeIcachePage`, `IoSetPartitionInformation`, `IoWritePartitionTable`,
`KdComPortInUse`, and the three MP names. O (export tables of all 15 HALs).

### 5.2 What the HAL imports

HALFXS imports 63 kernel symbols and HALR98B 79, including: `HalDispatchTable`
(and `HalPrivateDispatchTable` in R98B), `KeConnectInterrupt`,
`KeInitializeInterrupt`, `KeFindConfigurationEntry`, `KeSetCacheErrorRoutine`,
`KeRegisterBugCheckCallback`, `KeSetTimeIncrement`, `KeUpdateSystemTime`,
`KeUpdateRunTime`, `KeProfileInterrupt`, `KeFillFixedEntryTb`, `KeFlushCurrentTb`,
`KeChangeColorPage`, `KeNumberProcessors`, `KeNumberTbEntries`,
`KeNumberProcessIds`, `MmMapIoSpace`, `MmAllocateNonCachedMemory`,
`ExMipsInterlockedDecrementLong`, the spin lock and Rtl bit-map routines. The
HAL is a DLL (characteristics `0x2302`, native subsystem) with base
`0x80010000`, `.reloc`, and `PAGE`, `PAGELK`, `INIT` sections. O.

### 5.3 MIPS-specific parts of the interface

The MIPS Processor Control Region is public (DDK4 `NTDDK.H` lines 6590-6735, E)
and fixed at `0xfffff000`. Offsets confirmed against the kernel and HALs:

| PCR field | Offset | Who writes it | Evidence |
|---|---|---|---|
| `InterruptRoutine[256]` | `0x004` | the per-processor init routine `0x123a44` fills the first 256 words with a default handler (`0x10686c`) and sets entries 0-2 (software levels); the HAL sets the device-level entries (HALFXS PCR offsets `0x14`, `0x18`, `0x20`, `0x24`; HALR98B `0xb8`, `0x110`, `0x144`-`0x150`, `0x164`-`0x168`) | `0x123a44`; HAL listings |
| `XcodeDispatch[32]` | `0x404` | kernel: code 0 (interrupt) `0xb0978`, code 1 `0xf76e8`, code 2 `0xf76d0` or `0xf76dc` (R10000) and the rest; no HAL store found | startup `0x122878`-`0x122990` |
| Cache sizes and fill sizes | `0x484`-`0x4a0` | kernel, from the loader block | startup `0x122770`-`0x1227bc`; HAL cache sweeps read them |
| `Prcb` | `0x4a4` | kernel | |
| `DcacheFillSize`, `IcacheAlignment/FillSize`, `DcacheAlignment` | `0x4b0`, `0x4b4`, `0x4b8`, `0x55c` | kernel (the larger of first and second level) | |
| `ProcessorId` (PRId) | `0x4bc` | kernel | |
| `StallExecutionCount`, `StallScaleFactor` | `0x4c8`, `0x4cc` | HAL (set in `HalInitializeProcessor`) | HALFXS, R98B, SNIP stores |
| `Number` | `0x4d0` | kernel | |
| `DataBusError`, `InstructionBusError` | `0x4d4`, `0x4d8` | HAL (a bus-error routine in every HAL) | stores at `0xfffff4d4` |
| `CachePolicy`, `AlignedCachePolicy` | `0x4dc`, `0x518` | kernel, from Config.K0 | |
| `IrqlMask[32]` | `0x4e0` | kernel path indexes it with Cause IP bits; HAL initializes | `0xb0998` |
| `IrqlTable[9]`, `CurrentIrql` | `0x500`, `0x509` | HAL fills the table (HALFXS store `0x500`); kernel sets `CurrentIrql = 8` at start | |
| `SetMember`, `ReservedVectors`, `CurrentThread`, `NotMember` | `0x50c`, `0x510`, `0x514`, `0x51c` | kernel; HAL reads and ORs `ReservedVectors` | |
| `HalReserved[16]` | `0x560`-`0x59f` | the HAL's own | DDK4 |

Interrupt dispatch (O, `0xb0978`-`0xb0a4c`): on a general exception with code 0
the kernel takes Cause IP bits 15:12 if non-zero, otherwise bits 11:8 plus 16,
indexes `PCR.IrqlMask[]` for the IRQL, compares it with `CurrentIrql`, writes a
new Status interrupt mask from `PCR.IrqlTable[irql]`, then calls
`InterruptRoutine[irql]` (for IRQL 3 and above first switching to an interrupt stack, `0xa66f4`). So the machine's interrupts must arrive on CPU
Cause lines, the HAL decides which line maps to which IRQL (IRQLs 3-7 are device
levels, IPI/power 7, profile and clock 8, per the DDK) and installs the
second-level demultiplexing handlers itself (`KeInitializeInterrupt` builds a
4-instruction dispatch stub, `DISPATCH_LENGTH 4`, DDK4 line 4508). The clock
normally uses Count/Compare or a board timer at the HAL's choice; the kernel
zeroes Count and Compare in startup. Software interrupts (APC, DPC) use Cause
bits 8 and 9 (`0xb0a7c`, `0xb0aa8`). O.

Other MIPS-specific interface items: `KeNumberTbEntries` and
`KeNumberProcessIds` are data imports the HAL writes; `KeSetCacheErrorRoutine`
lets the HAL install a cache-error routine (the vector itself is copied by the
kernel to `0xa0000100`); `ExMipsInterlockedDecrementLong` is imported by HALs. O.

## 6. Toolchain

Machine types read from the PE and ECOFF headers (all files in each directory
classified; script output kept in scratch):

| Package | Programs | Host |
|---|---|---|
| VC++ 4.0 RISC Edition for MIPS, `MSDEV\BIN` | `CL`, `C1`, `C1XX`, `C2`, `LINK`, `LIB`, `NMAKE`, `RC`, `MC`, `MIDL`, `DUMPBIN`, `EDITBIN`, `CVTRES`, `BSCMAKE`, `MSDEV`, ... | whole tree: **all 223 PE files are machine `0x166` (MIPS R4000)**; 11 are 16-bit NE, 2 DOS and 1 compressed. None is i386. |
| VC++ 2.0 for MIPS, `MSVC20\BIN` | same set, plus `MSAS0`, `MSAS1`, `MSDIS`, `MSU*` (assembler, disassembler, optimizer) | whole tree: 134 PE files, all MIPS R4000 except one i386 sample DLL under `SAMPLES`. |
| NT 4.0 DDK `ddk\bin\i386\free` | `BUILD`, `MIPSKD` (MIPS kernel debugger on an x86 host), `ALPHAKD`, `I386KD`, `PPCKD`, `REGINI`, `POOLMON`, `ML` | i386; contains **no MIPS compiler**. |
| NT 4.0 DDK `ddk\bin\mips\free` | the same tools built for MIPS | MIPS. |

So on the media the MIPS C compiler, linker and resource tools run only on MIPS
NT. The DDK ships headers, import libraries (`ddk\lib\mips`) and the x86-hosted
`MIPSKD` debugger but no cross compiler. E for what is on the media. I found no
x86-hosted MIPS cross compiler in the software mirror by file name, but the
search was names only (`visual*c*`, `vc*risc*`, `msvc*`, `*mips*compil*`). U.
A HAL is an ordinary PE DLL (native subsystem, relocations, imports from
`ntoskrnl.exe`); another toolchain would have to emit that format. I.

QEMU's `pica61` and `magnum` (R4000, G364) targets exist (QEMU docs), which makes
an emulated place to run MIPS NT binaries; whether they boot NT 4.0 was not
checked here.

## 7. Reading it per machine (inferences, not tests)

Only two rows have machine evidence from this repository's datasheets; every
other cell is a question this spike did not answer.

| Constraint from NT | O2 (R5000, R10000, R12000) | Octane (R10000, R12000) | Origin (R10000, R12000) |
|---|---|---|---|
| CPU accepted by the kernel | R5000 and R10000 take generic and R10000 paths; R12000 takes the generic path (U) | as O2 for R10000/R12000 | as Octane |
| RAM at physical page 0 and loader structures below 512 MiB | CRIME maps the full RAM aperture at `0x40000000` and a first-256-MiB alias at zero; fits if the alias is writable and cached | not checked here (U; public sources only) | the IP35 address map lists an alias of the node's own memory at physical `0x0` (public Linux headers); cacheability not checked |
| Sparse or wide physical memory | not checked | not checked | node-addressed memory is sparse, so PFN database cost (section 2) and the PTE-width question (3) apply; not quantified |
| Little-endian CPU | boards run the CPU big-endian; whether a little-endian reset mode exists is U | U | U |
| ARC firmware: loads little-endian ECOFF, SPB at `0x1000`, vector, tree, descriptors | each is a separate test against the machine's PROM (U) | U | U |
| Interrupts on Cause lines, Count/Compare | R5000 and R10000 have Count/Compare; routing is HAL work | same | same |

I could not rank the three machines from NT's side alone. Endianness and the
firmware load path are the two items that decide it; both are board facts this
spike did not establish. Under emulation (a little-endian CPU model and a
purpose-built ARC shim) neither is a constraint.

## 8. Unknowns and what would settle them

1. **CP0 register 21 write on R10000 (`0xf000`).** What the register is and
   whether R12000 needs it. Settle: read the VR10000/VR12000 CP0 chapters in
   full (NEC10K Ch. 13, plus Appendix B differences R10000/R12000, p.365) and the
   R12000 manual; confirm in QEMU or iris whether writes to register 21 are
   accepted.
2. **R12000 on the generic path.** Whether the `lw` refill and 48-entry default
   break an R12000 (EntryLo bits 63:32; entries 48-63 not flushed unless the HAL
   sets 64). Settle: compare R12000 EntryLo reserved-bit rules with the `lw` sign
   extension; make the HAL set `KeNumberTbEntries = 64` and test TLB flush on
   iris/QEMU R12000.
3. **PTE software bits 31:30 against a wide PFN.** Whether NT sets them in
   *valid* PTEs. Settle: trace `MmProtectToPteMask` and `MiMakeValidPte`
   equivalents in the kernel (data table near `.data`, protection routines
   around `0xca674`); or dump a valid COW PTE from a running guest.
4. **RM7000 and R5000 LLAddr, TagLo and Config behaviour.** Settle: read the
   RM7000 datasheet in the Library and the R5000 manual's CP0 pages; the
   VR5000 side is already E for LLAddr (VR5K p.132).
5. **SGI ARCS PROM compatibility.** Does it load little-endian ECOFF `0x166`
   images, honour the link address, expose SPB at `0x1000` with a firmware
   vector of at least `0x88`/`0x90` bytes, return `LoadedProgram`/`Free`
   descriptors and the cache components NT demands? Settle: boot capture or
   emulator trace of a PROM `boot`/`Load` of `OSLOADER` on each machine model;
   the project holds PROM captures.
6. **CPU endianness on the SGI CPU modules.** Settle: board documentation or
   a PROM reading of the mode-bit setup (Octane/O2 module, Origin node board).
   Without a little-endian mode the bridge byte-swap route in section 3 is the
   only one.
7. **Octane low physical memory and node memory above 512 MiB.** Settle: public
   sources only (OpenBSD/Linux IP30 headers).
8. **Whether any x86-hosted MIPS cross compiler exists.** Settle: a name and
   content search of other holdings (Win32 SDK, MSDN Platform SDK discs) for
   MIPS-targeting PE files hosted on i386.
9. **What `setupdd.sys` and the registry hive require** beyond kernel, HAL
   display, keyboard and disk. Settle: disassemble `SETUPDD.SYS`; boot
   setup on `pica61`/`magnum` in QEMU and read the console.
10. **Whether the kernel needs more of the PRCB/loader block than the fields in
    section 4.5.** The list comes from two functions; a full read of
    `KiInitializeKernel` would complete it.
11. **R4000-family revision reading of `PRId & 0xfff0 == 0x420`.** Settle: R4000
    manual (not in the Library).
12. **MP kernel and HAL pairs** (`NTKRNLMP.EXE`, `HALR98MP`, `HALNTP`): only
    imports compared. Settle: read `HalStartNextProcessor` and the IPI path if MP
    matters.
