# Review of arcs-vs-nt-arc.md

Independent evidence review of [arcs-vs-nt-arc.md](arcs-vs-nt-arc.md) at Launcher commit `0aa843fd64f`
(the file is unchanged between that commit and branch tip `a6ef74c003f`). The reviewer did not write the
document and edited nothing but this file.

Verdicts: **Confirmed** (re-derived from the source named), **Corrected** (the document is wrong or
overstated; evidence given), **Not verified** (not re-derived, with the reason). Corrected rows say what the
right statement is.

## Sources and method

| Source | Used for |
|---|---|
| ARC specification 1.2 (`docs/library/cache/arc/arc-specification-1.2.pdf`, read directly from the cache path with `pdftotext`; `tools/library-search` was not used) | class, type, memory-type numbers, Table 4-4, status codes, console rules. Printed page equals PDF page (checked). |
| `docs/research/windows-nt-mips/spike-magnum-arc-trace.md`, `magnum-trace/excerpt-*.txt` | what NT does on a working ARC machine |
| `nt4-mips-requirements.md` | cross-checked against the binaries below |
| chips `origin/main` (`69cd67eb`): `platforms/ip32/prom-software.md`, `platforms/ip22/prom-software.md`, `platforms/ip22/prom-environment.md`, `platforms/ip32/prom-environment.md`, `software/firmware/byte-order.md`, `platforms/ip20/prom-software.md` | the SGI side as other readers recorded it |
| O2 PROM 4.18 `ip32prom.image` (sha256 `11230c35...`) and Indigo2 5.3 Rev E (sha256 `7b3eb338...`) from `assets/firmware`, disassembled with Capstone | the SGI side re-derived |
| NT 4.0 ISO `NTWKS40A.iso`, `MIPS\SETUPLDR` (`2b0b64ea...`), `OSLOADER.EX_` unpacked (`b906a56c...`, matches the requirements note), `ARCINST.EXE`, `NTOSKRNL.EXE` (`538c47cc...`), `TXTSETUP.SIF`, disassembled with Capstone | the NT side re-derived |

Ghidra was not used; Capstone listings were read by hand. Not read: `refs/irix-source/`,
the restricted software store, leaked or Windows Research Kernel source. No physical machine was touched.

chips drift: the pages for IP32 (`e979bc51`) and IP22 (`b15b82d8`) are unchanged on `origin/main`. The IP20
page (`d4953ad9`) and `byte-order.md` (`a3382059`) have moved since; the IP20 page now describes a 4.0.5G
image with a 35th vector slot (see row 27).

## Address convention (affects every B-P32 address)

Corrected (row 76). Section 13 gives the mapping as "file offset plus `0x80ff6cf8`" for the O2 firmware
segment. That holds only for the read-only data chunk. In the 4.18 image (with its `0x100`-byte container
header), text is file offset plus `0x80ff6d00`, read-only data plus `0x80ff6cf8`, initialised data plus
`0x80ff6cf0`; each chunk is preceded by an 8-byte `{address, length}` record. Evidence: the branch
`0x10000011` at file `0x9300` jumps to `0x9348`, which is the entry function at `0x81000048` that P32
describes; 26 of 33 non-null firmware-vector targets begin with a stack-frame prologue under the
`+0x80ff6d00` text mapping, 3 under `+0x80ff6cf8`; and the `0x81052e70` switch table's case targets land on
case starts only under `+0x80ff6d00`. Several instruction addresses the document cites inside functions are
therefore 8 bytes low (console parser `0x81032a80`/`b08`/`b2c` are true `0x81032a88`/`b10`/`b34`; cache-key
code `0x81003868` to `0x810039d8` is true `0x81003870` to `0x810039e0`; the Seek sign test `0x8100f200` is
true `0x8100f208`). Function entry addresses taken from P32's vector table are right. This is cosmetic for
the conclusions but a reader checking addresses against a listing will be off by 8.

## Results by claim

| # | Claim (section) | Verdict | Evidence |
|---|---|---|---|
| 1 | NT calls 19 distinct vector entries across `osloader`, `setupldr`, `arcinst` (1, 3.2) | Confirmed, with a qualifier | Trace tables give 13 / 14 / +5 and the setupldr excerpt count line lists 14 non-start entries. Static call-site scan (`jalr` through the vector, offsets `lw` from `0x20(SPB)`): osloader 14 entries (the 13 plus `GetTime`), setupldr 16 (adds `GetTime` and `Restart`, 3 sites), arcinst 15. Union is 20: the 19 plus `Restart`, which is on a setupldr error path (call at `0x80602b3c`, reached after a call that reports an error with a source line number, `0x57a`). So 19 is the count seen executing; `Restart` is a 20th referenced entry. The document says so ("references Restart; not reached") but item 10 and the 3.1 table say "never". Keep `Restart` working. |
| 2 | osloader 13, setupldr 14, arcinst 13 (+`GetTime` in the 5 extra) | Confirmed | Trace section 3, 5; excerpt-setupldr call counts. Static scan agrees for every entry that executes. |
| 3 | 11 unchanged + 7 changed + 1 new = 19; osloader 8 + 5 + 0 = 13 | Confirmed | Lists in 3.2 re-counted: unchanged = GetChild, GetPeer, GetParent, GetComponent, GetConfigurationData, GetTime, GetRelativeTime, Close, GetReadStatus, GetEnvironmentVariable, FlushAllCaches (11); changed = GetMemoryDescriptor, Open, Read, Seek, Write, SetEnvironmentVariable, GetFileInformation (7); new = GetDisplayStatus. osloader subset: 8 unchanged, 5 changed. Arithmetic is right. The classes themselves are graded in rows 4 to 18. |
| 4 | GetChild, GetPeer, GetParent unchanged; `GetChild(NULL)` returns root | Confirmed | `0x8100bfb8` (peer = node `+0x28`), `0x8100bfc0` (NULL returns list head at `0x81060a70`, else `+0x2c`), `0x8100bfdc` (parent `+0x24`). Upgrades the document's "I" for GetChild to E. |
| 5 | GetConfigurationData unchanged; size 0 returns EINVAL | Confirmed | `0x8100bfe4`: returns 7 when size (`+0x18`) or data pointer (`+0x34`) is zero, else copies. ARC p.83 says the same. The data it returns (resource lists) is a content change, not a call change; the document says so. |
| 6 | GetComponent unchanged; "accept empty keys" because `scsi()disk(0)rdisk()partition(1)` appears in NT's variables (3.2) | Corrected | The empty-key form appears only in `SystemPartition`/`FWSEARCHPATH` values. Every `GetComponent` argument in the trace is a full-key path (`scsi(0)disk(0)rdisk(0)partition(0)`, twice, excerpt-arcinst lines 472 and 499). No evidence NT passes an empty-key path to it. The hedge is harmless but its stated basis is wrong. |
| 7 | GetMemoryDescriptor changed (type numbers only); 20-byte node with magic `0x4b45565e`, head on NULL | Confirmed | O2 builder `0x81003e4c`/`0x81003ebc`/`0x81016568`; node fields `+4` base, `+8` count, `+0xc` magic, `+0x10` next (`0x8101656c` to `0x81016610`). NT reads only the first 12 bytes. |
| 8 | Open changed: nine modes, console ids pre-opened, `partition(n)` means DVH slices | Confirmed for modes and ids; Not verified for partition semantics | `0x8100e900`: mode jump table of 9 (modes above 8 return 7), id search starts at 2, NULL path returns 7. DVH meaning of `partition(n)` is not in the code read (only the volume-header magic and `%spartition(%d)`); the document grades it I. |
| 9 | Read changed: byte-granular unaligned reads | Not verified | NT side confirmed (trace: 84 of 417 reads not multiples of 512; sizes listed). The SGI driver was not read, as the document admits (U). |
| 10 | Seek changed: modes 0 and 1 only; first word of the pair is the high half | Confirmed | `0x8100f180`: mode 0 loads `v1=[a1]`, `a0=[a1+4]`; mode 1 calls `0x8103e620`; other modes return 7; sign test is `bltzl v1` at `0x8100f208` and the pair is stored `{v1,a0}` at `+0x14/+0x18`. ARC p.89 defines `{LowPart, HighPart}`. |
| 11 | Write changed: SGR handles only 0, 1, 4, 7; accepts `0x9b` and `ESC [` | Confirmed | State machine `0x81032a88` to `0x81032b50`: `0x1b` goes to state 1, `0x9b` to state 2, state 1 takes `[`. Final-byte dispatch `0x81031ea4`: `A` to `M` by table, `h`, `l`, `m`. SGR loop `0x81031f50` to `0x81031fe8`: 0 resets, 1 sets `0x800`, 4 sets `0x100`, 7 sets `0x200`, anything else ignored. The Indigo2 image has the same pair (`0xbfc35840`, `0xbfc35854`). |
| 12 | GetEnvironmentVariable unchanged; case-insensitive; returns pointer past `=` | Confirmed | `0x81040850` -> `0x810408b4`, lower-case helper `0x81045fe0`. ARC p.94 requires case-insensitive names. NT-side `BlGetArgumentValue` (`0x8060344c`) folds both sides with a case-folding helper (`0x806123dc`), scans argv from the last entry to the first, and requires `=` after the name: so SGI's mixed-case names such as `OSLoader=` match NT's lower-case literals (row 52). |
| 13 | SetEnvironmentVariable changed: persistence rules, 48-byte field, 70-character value | Corrected (length); Not verified (rules) | The value in the trace, `scsi()disk(0)rdisk()partition(1);scsi(0)disk(0)rdisk(0)partition(1)`, is **67** characters, not 70 (counted). The conclusion (it does not fit a 48-byte field) stands. The persist-only-known-names behaviour comes from the ENV pages and was not re-derived. |
| 14 | GetFileInformation changed: end 2 GiB, type `0x19` | Confirmed (NT side); Not verified (SGI side) | Trace excerpt line 497: end low word `0x80000000`, type `0x19`. The SGI routine `0x8100f570` was not read; "request opcode `0x11`" is from the IP22 page. |
| 15 | FlushAllCaches unchanged; called only if length is above `0x88` | Confirmed | osloader `0x80605fe0` (`sltiu 0x89`, then call through offset `0x88`) and setupldr `0x8060d1b8`. IP32 and IP22 length `0x8c` covers it. |
| 16 | GetDisplayStatus new; setupldr skips it when vector length is not above `0x90` and keeps 80 by 25 | Confirmed | See row 47. |
| 17 | GetReadStatus, GetRelativeTime, Close, GetTime unchanged on SGI | Not verified | SGI `GetReadStatus` (`0x8100f3d0`) dispatches to a driver and returns the packet's status; whether the console driver returns EAGAIN (3) with no key was not read. `GetRelativeTime` rate and `GetTime` year basis are U in the document too. Their "unchanged" label rests on slots existing, not on behaviour. |
| 18 | GetTime caller is arcinst only | Confirmed at run time, qualified statically | Trace: one call, arcinst. Static: osloader has a site at `0x8060988c` and setupldr at `0x8060f954`, both in FAT directory-entry stamping (seconds field read at `+0xa`, consistent with `TIME_FIELDS`). Not exercised in a boot. |
| 19 | SGI SPB values: length `0x48`, version 1, revision 10, vector `0xa0001800` length `0x8c`, private `0xa0001c00` length `0x34`, adapters 0, restart/debug 0 | Confirmed | Builder `0x810174d8`: `sw 0x53435241`, `sw 0x48`, `sh 1` at `+8`, `sh 10` at `+0xa`; copies `0x8c` bytes to `0xa0001800` and `0x34` to `0xa0001c00` (`0x81017514`); slots 8 and 19 are zero in the `0x81058840` table; private entries match P32's list (slot 9 is `0x810174d0`). |
| 20 | Jazz SPB values (length `0x3c`, version/revision 1/2, vector length `0x94`, one EISA adapter) | Confirmed | excerpt-osloader-boot raw SPB dump. |
| 21 | setupldr SPB version check: halfword version at `+8`, revision at `+0xa`; passes if version above 1 or version 1 with revision at least 2 | Confirmed | `0x806062c4` `lhu +8`; `slti 2`; if not below 2 pass; else `bne 1` skip; `lhu +0xa`; `slti 2` skip; pass falls to the length test. The check guards only the `GetDisplayStatus` call. |
| 22 | setupldr does not test the `ARCS` signature; osloader "not rechecked (I)" | Confirmed, and upgraded | No `ARCS`/`0x53435241` literal or `lui 0x5343`/`ori 0x4152` pair in setupldr, osloader or arcinst. |
| 23 | Loaders read little of the SPB; length, DebugBlock, vectors "not read" | Confirmed | Scan of every `lui 0x8000; ori 0x1000` use: osloader reads `+0xc`, `+0x1c`, `+0x20` only; setupldr `+8`, `+0xa`, `+0xc`, `+0x1c`, `+0x20`. Osloader never reads version or revision (the document said "not rechecked"). |
| 24 | Keep vector length `0x8c` | Confirmed | Row 47. Extra fact: setupldr also tests that the slot at `+0x90` is non-NULL before calling it (`0x80606300`), so even a longer length with a NULL slot is safe. |
| 25 | Slot order, and Table 4-4 prints `GetReadStatus` at `0x64` (typo; real `0x68`) | Confirmed | ARC p.98 table printed; its "Vector Index" column is 1-based; `Read` and `GetReadStatus` both show `0x64`. NT uses `0x64` and `0x68` (setupldr `0x80606518`/`0x80606540`). |
| 26 | O2 replaces entries 3 to 7 with flash routines; reason codes 3, 4, 5, 6, 2 | Confirmed | Table `0x81058840` then patcher; stubs `0xbfc0161c`, `0xbfc01648`, `0xbfc01674`, `0xbfc016a0`, `0xbfc015f0` each `a0 = reason`, `a1 = 0`, call `0xbfc00100`. `0xbfc00100` writes `a0` to LLAddr and CRIME `0xb4000270`, zeroes `0xb4000200`, branches to `0xbfc00520` (the cold-start path); it does not go through the `XFER` check. |
| 27 | IP20 vector has no FlushAllCaches (length `0x88`) | Not verified | IP20 image not disassembled. Current chips IP20 page (`origin/main`, after the cited commit) describes a 4.0.5G image with "a 35th firmware-vector slot", so the statement holds for 4.0.5D at most. |
| 28 | IP30 PROM writes length 144 (`0x90`) with a doubleword signature store (E, BO) | Corrected | `byte-order.md` says the length value 144 sits "next to" the store and "the rest was not read". Grade is I, not E. |
| 29 | VisWS NT 4 and Windows 2000 loaders run against "exactly this block" (1) | Corrected | `byte-order.md`: same length `0x48`, vector length `0x8c`, version 1, revision 10, but vector at `0x1200` (not `0x1800`), private vector length `0x3c` at `0x1300`, no exception-vector fields. The shape matches; the block is not identical. The document's own section 2 table shows the differences. |
| 30 | SGI class order: Memory at 3; Adapter, Controller, Peripheral one higher than ARC | Confirmed | ARC p.59: System 0, Processor 1, Cache 2, Adapter 3, Controller 4, Peripheral 5, Memory 6. O2 name table at `0x8105f610`: system, processor, cache, memory, adapter, controller, peripheral; Indigo2 image has the same list. hinv switch constants `0x03000009` (memory), `0x05000014` (network), `0x05000015` (display), `0x05000019` (audio), `0x0600001b` to `1d` match the shifted numbering. |
| 31 | SGI IP32 type numbers (table in 4.1) | Confirmed | Type name table at `0x8105f62c`, 41 names: ARC 0, CPU 1, FPU 2, caches 3 to 7, ternary 8, main 9, EISA 10, TC 11, SCSI 12, DTI 13, multi 14, disk 15, tape 16, CDROM 17, WORM 18, serial 19, network 20, display 21, parallel 22, pointer 23, keyboard 24, audio 25, other 26, disk 27, floppy 28, tape 29, modem 30, monitor 31, printer 32, pointer 33, keyboard 34, terminal 35, line 36, network 37, PCI 38, bridge 39, other 40. Every row of the document's IP32 column matches (including network peripheral 37). The document graded the unlisted rows I; they are now E for the name table. The name table order is not proof that the tree builder uses the same numbers for every type, but the hinv codes and the SCSI builder (row 36) agree where checked. |
| 32 | SGI IP22 type numbers | Confirmed | Indigo2 image name list: main 8, EISA 9, TC 10, SCSI 11, DTI 12, multi 13, disk 14, tape 15, CDROM 16, WORM 17, serial 18, network 19, display 20, parallel 21, pointer 22, keyboard 23, audio 24, other 25, disk 26, floppy 27, tape 28, modem 29, monitor 30, printer 31, pointer 32, keyboard 33, terminal 34, line 35, network 36, other 37. Matches every IP22 cell, including network peripheral 36. |
| 33 | ARC 1.2 numbers (EISA 8, SCSI 10, multi 12, disk ctrl 13, CDROM 15, serial 17, network 18, display 19, pointer 21, keyboard 22, audio 23, disk 25, floppy 26, monitor 29, network 36, MemoryUnit 37) | Confirmed | ARC pp.60 to 62. Page 62: new types begin at 38. |
| 34 | Ternary cache needs a vendor type of 38 or above | Confirmed | ARC p.62 note. |
| 35 | "An unrenumbered tree would show NT a memory node as a TC adapter, and a CD-ROM as an other-controller" (4.1) | Corrected | Memory node on IP32 is SGI (3, 9) which NT reads as Adapter (3) / TCAdapter (9): right. On IP22 it is (3, 8), which NT reads as an **EISA adapter**, and osloader special-cases exactly that: `0x80605c4c` to `0x80605c70` calls `0x80606018` for class 3 type 8 (the EISA reorganisation). A CD-ROM controller is SGI (5, 17), which NT reads as class 5 = **Peripheral**, type 17 (a peripheral with a serial-controller number), not an "other controller" (that would be class 4, type 24). The conclusion (renumbering is mandatory) holds; the two examples need these corrections. |
| 36 | The CD-ROM peripheral is "already a floppy-typed peripheral" under SGI numbering, so keep it (4.2) | Corrected | Reading the O2 SCSI node builder (`0x8101e810` to `0x8101ea58`): inquiry type 0 gives controller type 15 and peripheral type 27 (28 if removable); inquiry type 5 (CD-ROM) gives controller type **17** (CDROM controller) and peripheral type **27** (disk, flags `0x26` = read-only, removable, input), not 28. After ARC renumbering that is `cdrom(n)` + DiskPeripheral, which prints as `rdisk(0)`. NT's setupldr is started from `scsi(0)cdrom(2)fdisk(0)` and the working tree has the CD as a FloppyDiskPeripheral (trace 4.4). The rewrite must emit FloppyDiskPeripheral (ARC 26) for CD-ROMs, or make the path resolver accept `fdisk(0)` for them. The hinv label for type 28 is "SCSI CDROM" but the builder does not assign 28 to a CD. Whether NT itself (kernel ARC-name generation) cares was not tested; experiment 5 should check it. |
| 37 | SGI memory-type numbers: 2 FreeContiguous, 3 FreeMemory, 4 Bad, 5 LoadedProgram, 6 FirmwareTemporary, 7 FirmwarePermanent | Confirmed | Strings in the dump routine order and the switch at `0x8103fa14` (case 2 prints FreeContiguous). Stronger evidence from constants: `0x81003e90` and `0x81003ea8` add free ranges with type 3; `0x81003ed0` adds the permanent range with 7; `0x81003ee0` and `0x81003ef0` add temporary ranges with 6; Indigo2 page lists the same. |
| 38 | ARC / NT memory-type numbers: 2 Free, 3 Bad, 4 LoadedProgram, 5 Temporary, 6 Permanent, 7 FreeContiguous | Confirmed | ARC p.95 `MEMORYTYPE`; osloader `BlMemoryInitialize` (`0x806029cc`) tests 4, 2, 7, maps 7 to 2 and 8 to `0x16` (`0x80602c3c` to `0x80602c54`). The document's consequence analysis (SGI free reads as bad, SGI loaded program reads as temporary, status `0x10` because no type 4 exists) is right: loop ends with `a0 == 0` and returns `0x10` at `0x80602a40`. |
| 39 | OSLOADER requires exactly one LoadedProgram (3.2, 5, requirements note) | Corrected | The first walk (`0x80602a10` to `0x80602a40`) stops at the first type-4 descriptor and returns `0x10` only when none is found. A second type-4 descriptor is not rejected (it is copied as is in the conversion loop at `0x80602c28`). The requirement is "at least one; the first is used". |
| 40 | "The free block directly below the load address must exist and the stack must grow down into it" (3.4) | Corrected | `0x80602a68` to `0x80602b3c`: osloader first looks for a free (2 or 7) block whose end equals the loaded program's base; if that block is smaller than `0x18` pages or absent, it takes the first free block of at least `0x18` pages. Heap is its top `0x18` pages (`0x80602b78`). The Jazz trace already shows a hole of 5760 KiB below 6 MiB, but no such adjacency is required. |
| 41 | NT needs the descriptor list ascending / sorted by base (3.2 row, 5 last row) | Corrected | Jazz returns the loaded program last, out of order, and the loader accepts it (trace 4.5, walks 1 to 3). The loader inserts each descriptor into its own list in base-page order and merges adjacent free blocks (`0x80602894`). Sorted output is harmless but not required. |
| 42 | O2 initial memory: FreeMemory from `0x2000` up to 256 MiB, firmware ranges at `0x1000000` (permanent), `0x1100000` and `0xd50000` (temporary), pages 0 and 1 retyped to ExceptionBlock and SPB | Confirmed | `0x81003e4c` to `0x81003ef0`. The helper at `0x81045484` that the document left unread is signed `min(a0, a1)` (`slt`, return the smaller), so the cap is `min(size, 0x10000000)`: upgrades "I" to E. |
| 43 | The O2 PROM has no FAT, ISO 9660 or MBR reader; the only on-disk format is the SGI volume header (1, 7) | Confirmed | Scans of the whole 4.18 image: no `CD001`, `XFSB`, `MSDOS`, `FAT`, `NTFS` strings; no `0x72959`/`0x7295a` (EFS) or `XFSB` immediates; no `0xaa55`/`0x55aa` compare; no load at sector offsets `0x1fe`, `0x1ff`, `0x1be`, `0x1b8`, `0x1c2`. The two `55 aa` byte hits (`0x31b`, `0x61b09`) are a memory-test pattern and a data table. The label magic `0x0be5a941` is compared at three code sites (true `lui` at `0x810173b0`, `0x810480f8`, `0x81048118`; the document's addresses are a few bytes low). The only file sources are DVH ("No volume header on device") and BOOTP/TFTP. Limits: computed constants are not excluded (the document says so); only 4.18 was scanned here, not IP24 or older O2 images. |
| 44 | Same absence on the Indigo2 5.3 Rev E image | Confirmed for strings only | No `CD001`, `XFSB`, `MSDOS`, `FAT` strings; code immediates were not scanned in this image. |
| 45 | NT needs the PROM itself to read FAT (system partition) and ISO 9660 (CD) to start `osloader`/`setupldr` (1, 7) | Confirmed | Trace: `Execute('...partition(1)\os\winnt40\osloader.exe')` and `Execute('scsi(0)cdrom(2)fdisk(0)\mips\setupldr')` are served by the firmware; the loaders then do their own file systems over raw reads. ARC p.73: "ARC firmware supports file structured access to FAT volumes or partitions, and to ISO9660 volumes", so the SGI PROM is non-conformant here, which the document could cite. |
| 46 | SPB version rule (4, section 2) | Confirmed | Row 21. |
| 47 | setupldr `GetDisplayStatus`: skipped unless the version test passes and the length is above `0x90`; sets 80 by 25 otherwise | Confirmed | `0x806062b4` to `0x80606328`: after the version test, `lw len,0x1c; sltiu 0x91` skips when length is `0x90` or less; slot `+0x90` NULL also skips; call has `a0 = 1` (literal FileID 1); result halfwords `+4`, `+6` go to globals `0x80640b34`, `0x80640b38`, whose initial values are `0x50` and `0x19` (80, 25). Trace result `06 00 04 00 64 00 25 00` matches the ARC `DISPLAY_STATUS` layout (ARC p.92). |
| 48 | Console ids: "whether anything hard-codes 0/1 is U"; "NT stores the returned ids" (9, 12 item 7) | Corrected | setupldr never opens the console (no `consolein`/`consoleout` handling; only `CONSOLEOUT` is read, for video detection) and hard-codes FileID 1 for every console `Write` (for example `0x80605868`, `0x806058a0`, `0x80606298`) and FileID 0 for `GetReadStatus` and `Read` (`0x80606518`, `0x80606540`, `0x8060654c`, `0x806065b0`). arcinst also uses literal 0 and 1. osloader opens both and stores the ids in globals (`0x80642128`, `0x8064212c`), but its `GetReadStatus` still passes literal 0. So the firmware must have FileIDs 0 and 1 pre-opened on ConsoleIn and ConsoleOut when it starts any of the three programs (ARC p.110 requires it). SGI's pre-opened ids already do this; the open question is answered, and a firmware that closes them before `Execute` would break setupldr. |
| 49 | "osloader and setupldr only poll GetReadStatus"; arcinst reads keys (9) | Corrected | setupldr has a key reader at `0x80606588` that does `Read(0, buf, 1)`, checks for the single byte `0x9b`, reads the next byte, and for `O` reads a third, decoding `P`, `t`, `u`, `w` and similar into F1/F5/F6/F3 codes through a jump table. The trace did not exercise it because no key was pressed in the loader. Input must therefore deliver ARC's 8-bit CSI (`0x9b`) sequences from Table 5-1 (ARC p.105), not `ESC [`; the document's input row says "CSI forms" but does not say the loader tests for the single byte `0x9b`. |
| 50 | setupldr parses `CONSOLEOUT` into a video path (9, experiment 6) | Confirmed (parse exists); Not verified (effect of `video()`) | `0x80608244` to `0x80608380`: `GetEnvironmentVariable("CONSOLEOUT")`, then string searches for `)video(` (literal at `0x80608200`) and rewrites keys using `()` and `(0)` fragments, then compares against a table. What it does with a bare `video()` form was not traced. |
| 51 | `[Map.Computer]` patterns (`*Jazz`, `*Duo`, `*R94`, `*R96`, `*R98`, `*TYNE`, `*Orion`, `*RM400`) cannot match `SGI-IP32`/`SGI-IP22`; `msjazz_up` maps to `halfxs.dll` as `hal.dll` | Confirmed | Shipped `TXTSETUP.SIF`: `[Map.Computer]` at line 3017, `[hal]` at 3047, `[Computer]` at 4250; none of the patterns occurs in either identifier. The exact/`*` matching rule itself comes from the requirements note and was not re-derived. |
| 52 | Pass boot variables as `NAME=value` strings in argv after the program path; SGI's seven names suffice (6.1) | Confirmed | `BlGetArgumentValue` at `0x8060344c` as in row 12. osloader's name literals (`consolein`, `consoleout`, `systempartition`, `osloadpartition`, `osloadfilename`, `osloadoptions`, `osloader`) are at `0x80600860` to `0x80600910`; the SGI string block at file `0x552c0` lists `ConsoleIn`, `ConsoleOut`, `SystemPartition`, `OSLoader`, `OSLoadPartition`, `OSLoadFilename`, `OSLoadOptions` in that order. Matching is case-insensitive. |
| 53 | Byte-order trap 1: cache key built from byte, byte, halfword stores into a stack word, then a word load | Confirmed | `0x81003870` to `0x810039e0`: `sb` at `0x1c(sp)`, `sb` at `0x1d(sp)`, `sh` at `0x1e(sp)`, `lwu 0x1c(sp)`. On big-endian this is refill, line, size (ARC layout); on little-endian it is the word with those bytes reversed. NT's decode (osloader `0x80605ca4` to `0x80605cdc`: size `1 << (key & 0xffff) << 12`, line `(key >> 16) & 0xff`, fill `(key >> 24) * line`) matches the document's reading, and a missing primary I or D cache returns 7 (`0x80605c9c`, `0x80605d00`). |
| 54 | Trap 2: component version/revision template word `0x0001000a`; LE equivalent `0x000a0001` | Confirmed (by reasoning) | ARC `COMPONENT` has `USHORT Version` then `USHORT Revision` (offsets `0x0c`, `0x0e`; ARC p.58 figure); a word store of `0x0001000a` puts version first only on big-endian. The word in the template was not re-read from the image; P32 states it. |
| 55 | Trap 3: SPB Version and Revision | Confirmed | `sh` stores at `+8`, `+0xa` (`0x810174fc`, `0x81017500`); setupldr reads them with `lhu`. |
| 56 | Trap 3 (summary item 9): `LARGEINTEGER` | Confirmed | Row 10. |
| 57 | Trap 4: flash segment header and body checksums are sums of big-endian words | Confirmed | Computed over all five segments in the image: big-endian word sums of header and body are zero for sloader, env, post1, firmware, version. Little-endian sums are nonzero for every header and for the body of sloader, post1, firmware and version. The `env` body sums to zero either way (empty-body coincidence), so the trap shows in the env header, not its body. |
| 58 | Section 11.2 row 6 and 6.2: "The Indy store is a 256-byte serial EEPROM" | Corrected | `platforms/ip22/prom-environment.md` is titled "Indigo2 (IP22) PROM environment store": the 93CS56 serial EEPROM. It says the same image "also holds the DS1386 path ... which the Indy PROM takes" and "its write path is not decoded here"; the record table (offsets, field lengths) is the same. So the field sizes in 6.3 apply to both, but the medium and its checksum and write routine are known only for the Indigo2. |
| 59 | SPB signature stored as the integer `0x53435241`, so little-endian memory holds `ARCS` | Confirmed | `0x810174e0` to `0x810174f4` stores it with `sw`; Jazz dump `41 52 43 53`; ARC p.51. |
| 60 | "XFER" first-stage path: soft-reset test by Status bits 20:19 or CRIME word bits 13:12; `0x7f28008` ticks; compare `0x80000400` with `0x58464552`; jump through `0x80000408`; else blink loop | Confirmed | `0xbfc003a8` to `0xbfc003d4`: `Status >> 16 & 0x18 == 0x18`, or `ld 0xb4000008 & 0x3000 == 0x3000`, both to `0xbfc007e8`. `0xbfc00884` to `0xbfc008dc`: timer `0xb4000038` plus `0x07f28008`; `lw 0x80000400` against `lui 0x5846; ori 0x4552`; on equal `lw 8(0x80000400)` and `jr`; on unequal branch to `0xbfc00754`. |
| 61 | The path saves ErrorEPC at `0x8000040c` and Status at `0x80000404`, with an LLAddr marker `0x7d83` | Confirmed | `0xbfc007e8` to `0xbfc00858`: LLAddr compared with and set to `0x7d83`; ErrorEPC (reg 30) to `+0xc`; Status to `+4`. |
| 62 | NT's startup writes `0xbfc00300` at physical `0x400`, the same word | Confirmed | `NTOSKRNL.EXE` RVA `0x112ad8` (VA `0x122ad8`): `lui t0,0xbfc0; addiu t0,0x300; lui t1,0xa000; addiu t1,0x400; sw t0,(t1)`. A `lw` at `0x80000400` then reads `0xbfc00300`, not `0x58464552`, so a soft reset after NT starts reaches the blink loop. |
| 63 | "Nothing in the held images writes `XFER`" | Not verified | Not searched; the document cites the P32 question page. |
| 64 | Rewrite: store `XFER` as four ASCII bytes and compare bytes, pointer word native | Confirmed (reasoning) | The check is a word `lw` of a constant that is the big-endian packing of `XFER`; a little-endian rebuild that keeps the word compare would need the byte-swapped constant. Byte comparison is the safe form. |
| 65 | NT never calls the firmware after `FlushAllCaches`; restart is the HAL's business (summary item 10) | Corrected, qualified | Observed only for HALFXS on Jazz. The requirements note records that `HALSNIP` and `HALSNI4X` call the SPB private vector from `HalReturnToFirmware` and that `HALR98B` makes an x86 BIOS call. For the planned HAL it is a design choice. The summary should say "observed with HALFXS". |
| 66 | Program loader accepts both byte orders but refuses to run the opposite order; the flag is set from the magic alone, without comparing the CPU | Confirmed | `0x810150dc` to `0x81015148`: accepts `0x160`, `0x163`, `0x140` directly and `0x162`, `0x166`, `0x142` after a 16-bit byte swap, and sets the flag at `0x81060d20` for the swapped forms; `Execute` prints "WARNING: file loaded but not executed: opposite endian" (string at `0x8104c108`) and returns without `Invoke` when the flag is set (`0x81014d38` to `0x81014d58`). `Load` masks the link address with `0x1fffffff` and checks the range is free (`0x81015374` to `0x810153e0`), so it honours link addresses. `Execute` passes `Invoke` a zero stack argument (`0x81014d60` to `0x81014d6c`), whereas the Jazz firmware passed the load base as stack; which stack SGI's `Invoke` picks for a zero argument was not read, so the rewrite must supply one as the document says in 3.4. |
| 67 | ARC requires little-endian programs (8) | Confirmed | ARC p.50: file header magic must be `MIPSELMAGIC 0x162`; optional header magic `OMAGIC`. NT's loaders use `0x166` and the Jazz PROM accepts it. |
| 68 | ARC page citations | Corrected (one) | Checked pages: 48 (status codes), 50, 51 to 52, 59 to 62, 65 to 66, 83, 87, 89, 92, 94, 95, 98, 100, 105 to 106, 110 are right. "partition(0) is the whole disk ... (ARC p.74)" in section 7 is on page **75**; page 74 holds the mnemonic table. |
| 69 | Environment defaults and field sizes (6.1, 6.3): 26-entry table with no `LoadIdentifier`, `CountDown`, `FWSearchPath`, `LastKnownGood`; `OSLoader` 18 bytes, `OSLoadFilename` 28, `OSLoadOptions` 12, SystemPartition and OSLoadPartition 48; O2 body 940 bytes | Confirmed against the chips pages; not re-derived from the image | ENV32 lists ten defaults plus sixteen names without defaults (26) and none of the four NT-only names; ENV22 field table matches (offsets `0x34`, `0x46`, `0x62`, `4`, `0x82`); body is `0x3f0 - 0x40 - 4 = 940`. |
| 70 | VisWS uses ARC (NT-style) memory-type numbers and 20-byte sorted nodes | Confirmed against `byte-order.md` | "types 0 exception block, 1 system block, 2 free, 3 bad, 4 loaded program, 5 temporary, 6 permanent", nodes with the same magic. Supports the document's choice to renumber. Not re-derived from the VisWS image. |
| 71 | hinv's summary printer ignores unknown class/type codes (4.3) | Not verified | Marked I in the document; the printer `0x810401b8` was not read to its default case. |
| 72 | Hardware and bus claims: Indy RAM at `0x08000000` and 8 KiB alias, CRIME/MACE endianness, MC lane swap, K27 64-bit block, console and keyboard path details (IN32/IN22), experiments 1 to 15 | Not verified | Outside what the binaries in scope can settle, or taken from the chips pages without re-reading. The Indy RAM statement matches the current IP20 page ("Nothing here programs RAM at physical 0 or 6 MiB"). |
| 73 | `GetRelativeTime` must tick at 1 Hz | Confirmed from the spec; not from the trace | ARC p.96 defines seconds; the trace counter rate is I. |
| 74 | Document status and scope statements (not independently reviewed; no restricted source read) | Confirmed | No restricted source was needed to re-derive the above; the document's sources are the ones named. |
| 75 | Section 13 "OSLOADER ... was not re-read" | Superseded | The reviewer unpacked and read the osloader (cabinet unpacked with a Python cabinet reader; sha256 matches the requirements note); rows 12, 15, 23, 38 to 41, 48, 53 rest on it. |
| 76 | Address constant in 1 and 13 (`0x80ff6cf8`) | Corrected | Section "Address convention" above. |

## Counts

76 rows. 54 Confirmed (6 of them, rows 8, 14, 44, 50, 69 and 73, also carry a part that was not
re-derived), 15 Corrected (rows 6, 13, 28, 29, 35, 36, 39, 40, 41, 48, 49, 58, 65, 68, 76), 6 Not verified
(rows 9, 17, 27, 63, 71, 72), and 1 note (row 75, which records that the document's "osloader was not re-read" no longer applies).
Of the corrections, rows 36, 39, 40, 41, 48 and 49 change what the rewrite must do; the others fix citations,
grades, counts or examples.

## What the rewrite author should change

1. CD-ROM peripherals: emit FloppyDiskPeripheral under the CDROM controller (row 36).
2. Do not require a sorted descriptor list, exactly one LoadedProgram, or a free block adjacent to the load address; do keep a 4 MiB free block and one LoadedProgram (rows 39 to 41).
3. Pre-open console FileIDs 0 and 1 before every `Execute`; setupldr and arcinst never open them (row 48).
4. Console input must send `0x9b` (8-bit CSI) function-key sequences; setupldr tests the single byte (row 49).
5. Keep a working `Restart` slot: setupldr calls it on an error path (row 1).
6. Fix the document: address constant, `GetComponent` hedge, SetEnvironmentVariable value length (67), Indy NVRAM medium, CD-ROM row, CSI/"CD-ROM as other-controller" examples, ARC p.75, IP30 grade, VisWS "exactly" (rows 6, 13, 28, 29, 35, 36, 58, 68, 76).

## Second review

A second independent evidence review of [arcs-vs-nt-arc.md](arcs-vs-nt-arc.md) after the corrections above
were folded in, requested because the NT ARC stage work waits on it. The reviewer wrote neither the document
nor the first review, edited the document, the plan's section 4.1 and this file, and touched no physical machine.
No restricted source, leaked Windows source or Windows Research Kernel was read.

Evidence, all read-only: `SETUPLDR` (`2b0b64ea...`), `ARCINST.EXE`, `NTOSKRNL.EXE` (`538c47cc...`) and
`OSLOADER.EXE` unpacked from `OSLOADER.EX_` (`b906a56c...`), all from `NTWKS40A.iso`, disassembled with
Capstone (little-endian MIPS64); the O2 PROM 4.18 `ip32prom.image` (`11230c35...`) and the Indigo2 5.3 Rev E
image, disassembled big-endian with the address mapping of the section above (data `+0x80ff6cf0`, read-only data
`+0x80ff6cf8`, text `+0x80ff6d00`, flash `+0xbfbfff00`); the raw magnum trace logs `01-arcinst`, `08-setupldr`
and `09-installed-boot-final` (counted with a script, not read from the trace note); `TXTSETUP.SIF`; ARC 1.2
pages 50, 56, 60 to 62, 75, 85, 95, 98, 100, 105 and 110.

### Confirmed by re-derivation

* **The 19 and the 11 / 7 / 1 split.** The logs show 13 distinct entries in the installed boot (`osloader`),
  14 in `setupldr` (adds `GetDisplayStatus`) and 13 in `arcinst` (adds `GetParent`, `GetComponent`,
  `GetFileInformation`, `SetEnvironmentVariable`, `GetTime` over the loaders): 19 in all. The 19 rows of
  section 3.2 are exactly those; 11 U, 7 C and 1 N sum to 19, and the `osloader` subset is 8 U and 5 C.
  Load, Invoke and Execute are not among the 19.
* **Static call sites.** A scan of `jalr` through the vector gives `osloader` 14 entries (the 13 plus `GetTime`),
  `setupldr` 16 (adds `GetTime`, `Restart` at `0x80602b3c`, `0x8060539c`, `0x806067b8`, each after a message and
  a key wait, and `GetDisplayStatus`) and `arcinst` 15; the union is 20 with `Restart`. Row 1 above stands.
* **SPB reads.** The loaders read only `+0x0c`, `+0x1c`, `+0x20` (`osloader`), `+0x08`, `+0x0a`, `+0x0c`, `+0x1c`,
  `+0x20` (`setupldr`) and `+0x20` (`arcinst`), so signature and length are never read by any of them.
* **Rows 13 to 16, 19, 21, 24, 26, 30 (name table), 31, 32, 35 (the `osloader` side), 36 to 40, 47 to 49, 53, 60 to 62,
  66 and 76** were re-derived from the images and agree with the first review, including the address mapping, the vector table at
  `0x81058840` (every entry the document names), the five flash stubs and which vector slot each patches
  (slot 7 gets reason 2, slots 3 to 6 get 3 to 6), the `osloader` descriptor walk (one `LoadedProgram` needed,
  adjacency to the load address preferred, not required), the EISA special case for class 3 type 8, the
  `setupldr` key reader testing for the single byte `0x9b`, the CD-ROM node builder (controller 17, peripheral 27),
  the `0xbfc00300` store at physical `0x400` in the kernel start-up, and the opposite-endian flag.
* The IP22 type-name table, found at file `0x7b138` (indexed from 3), has the numbers in section 4.1.
* The 67-character `SystemPartition` value, `GetFileInformation` returning end 2 GiB for the disk and 6 MiB for
  the system partition, type `0x19`, and `partition(0)` meaning "unpartitioned" (ARC p.75).

### Corrected by the second review

| # | Claim | Correction |
|---|---|---|
| 77 | 3.2 `Write`: "raw partition writes by arcinst (343 in one run)" | 343 is all of arcinst's `Write` calls; 340 go to FileID 1 (console), 3 go to a disk (512, 512 and 22016 bytes). |
| 78 | 3.4: argv and envp strings "in KSEG0 above the program" | argv is (`0x807f2004`); envp was an array in firmware low memory (`0x8000ba78`, osloader entry registers). |
| 79 | 6.1: the `NAME=value` strings must be passed in argv | Needed for `osloader` (argc 8). The Jazz firmware passed `setupldr` and `arcinst` only their own path (argc 1) and both ran; the setup loader block still carried `/nodebug`. |
| 80 | 3.2 `Read`: sizes "62, 288, 640, ... 25032" in an installed boot | 640 never occurs in the installed boot (it occurs in `setupldr` runs); the unaligned lengths there are 2, 12, 50, 62, 288 up to 29528. The 417 / 92 / 84 counts are right. |
| 81 | Addresses still quoted low after row 76 | Label-magic compares are at `0x810173b0`, `0x810480f8`, `0x81048118` (the document had `0x810173a8` or `ac`, `0x810480f4`, `0x81048114`); the link-address mask in `Load` starts at `0x81015374`, not `0x81015364`. |
| 82 | Signature and length "not rechecked" or "not read (I)" | Both are never read by `osloader`, `setupldr` or `arcinst` (E, scan); version and revision are read by `setupldr` only. |
| 83 | 4.1: renumbering by name table | The tail of the peripheral list is not a uniform shift: ARC has `OtherPeripheral` 34 before `LinePeripheral` 35 and `NetworkPeripheral` 36; SGI lists terminal, line, network, other (IP22 34 to 37, IP32 35, 36, 37, 40). The name table needs per-type entries. |
| 84 | 3.1 cites "E TRACE 3" for `setupldr` referencing `Restart` | The trace note does not establish it; REQ 4.1 does and the scan confirms three sites. |
| 85 | 6.1: `OSLoadFilename` "for NT the root directory ... (ARC p.56)" | ARC p.56 defines it as the program to load; the root-directory use is NT's. |
| 86 | Section 8: NT images link at `0x80600000` | `ARCINST` links at KSEG1 `0xa0600000` (same physical `0x600000`). |
| 87 | Status lines: "nothing is reviewed independently", "B-... facts not reviewed", "OSLOADER was not re-read" | Stale after the first review; replaced with the review status and evidence. |
| 88 | Plan 4.1: "7 changed (including Load, Invoke and Execute)" | The 7 changed entries are `GetMemoryDescriptor`, `Open`, `Read`, `Seek`, `Write`, `SetEnvironmentVariable` and `GetFileInformation`; the plan sentence is fixed, and `docs/plan.md` no longer calls the note unreviewed. |

Two slips in [the trace note](spike-magnum-arc-trace.md) were found and left alone: it lists 640 among the sizes
of the installed boot's reads (row 80), and its "126 / 1247" `GetRelativeTime` call counts are 129 for `osloader`
(126 is its `GetReadStatus` count) and 1247 for `setupldr`.

### Not re-derived

Everything that rests only on the chips pages (IP20, IP22 environment store, console-input pages, VisWS,
IP27 kernel), the REQ note's Ghidra reading of the HALs, the ENV persistence rules, the flash checksum rows
(57), the first-boot defaults routine, `hinv` behaviour (71), hardware and bus claims (72), `GetTime`'s year basis
and the 15 experiments in section 12. Their grades in the document stand as the first review left them.
