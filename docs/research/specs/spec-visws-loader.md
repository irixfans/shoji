# Visual Workstation x86 ARC loader: SGI's two loader parts and the interface a replacement loader reproduces

Independently reviewed in two rounds, 2026-11-27. Emulator results are model behaviour, not hardware. The supporting
tables are in [spec-visws-loader-tables.md](spec-visws-loader-tables.md).

**What this is.** A spec in our words of two things, and only two. First, SGI's own contribution to the loaders that
the Visual Workstation PROM runs for Windows 2000: a PROM-revision check in the text-mode Setup loader, and a
hard-coded SGI USB keyboard driver name in an older Setup loader. Second, the interface a replacement loader must
reproduce so that the PROM, the Windows kernel and Windows Setup see what they expect: the layout of the loader
parameter block, its extension, the Setup loader block and the disk-signature and configuration-tree nodes, plus
the ARC call order and the firmware vector slots the shipped loaders use. It is not a description of Microsoft's
loader internals, and a replacement loader is written from public ARC and Windows loader behaviour, not translated
from Microsoft's code.

**How it was read.** The shipped images (`ARCLDR.EXE`, `ARCSETUP.EXE` and an older Setup pair) were opened in a
disassembler and decompiler and cross-checked with a linear disassembly. Offsets, sizes, call order and the two SGI
parts come from that reading and carry grade **O** with an address. Names do not: they come from public sources named
at each use (the ARC specification, ReactOS headers, the cobalt and chips pages), or are descriptive. No function names
from Microsoft symbol files are used; the only Microsoft names are the loader's own exports, which are visible in the
image. No Microsoft or SGI source, no Windows Research Kernel, no leaked or restricted material and no IRIX source
was opened.

**Grades.** **O** observed in the shipped image (address given), **S** software expectation (what shipped software
assumes of the PROM or the kernel, or what a public reimplementation assumes), **I** inferred, **U** unknown. A grade
**O** for an offset says nothing about its name; the name's source is given separately. Each section starts with an
`Origin:` line saying whether the part is SGI's or Microsoft's.

## Public sources used

Origin: public documents and source, neither SGI's nor Microsoft's.

| Short name | Source | Revision read | Used for |
|---|---|---|---|
| ARC spec | Advanced RISC Computing Specification 1.2 (public), held in the project's document library | printed pages 51, 52, 98 | system parameter block, firmware vector table |
| ReactOS arc.h | `sdk/include/reactos/arc/arc.h` in github.com/reactos/reactos | commit `3e6033a613fb` | loader block, extension, memory, disk-signature and tree-node names |
| ReactOS setupblk.h | `sdk/include/reactos/arc/setupblk.h`, same repository | commit `3e6033a613fb` | Setup loader block names (XP shape) |
| ReactOS arcname.c, disk.c | `ntoskrnl/io/iomgr/arcname.c`, `boot/freeldr/freeldr/disk/disk.c` | commit `3e6033a613fb` | disk-signature checksum and boot-device match |
| ReactOS ketypes.h | `sdk/include/ndk/i386/ketypes.h` | commit `3e6033a613fb` | GDT selector names |
| cobalt page | cobalt repository, `software/windows/xp-setup-loader-block.md` | commit `93b52736e2cd` | Windows 2000 and XP Setup block layouts |
| chips page | chips repository, `software/visws/boot-path.md` | last change to the page: commit `a6508d5ec13c` | PROM side of every contract below |

ReactOS is a reimplementation: it is public and its field order and sizes were checked against the offsets observed
in the shipped loaders (they agree everywhere noted), but it is not evidence of what Microsoft's code does.

## Answer in brief

Origin: summary; each point names the section that holds it.

1. **The loaders are, as far as can be shown, Microsoft's own x86-ARC build of the NT boot loader and Setup loader,
   not SGI programs (I).** The version resources, internal names (`osloader.exe`, `setupldr.exe`), the banner
   "ARCx86 OS Loader V5.00" and the loader's assertion strings, which name Microsoft source files, are Microsoft's.
   SGI's contribution that can be shown is small: the PROM-revision check and its message text in the Setup loader,
   and, in an older Setup loader, a hard-coded SGI USB keyboard driver name (O). Caveat: an SGI change that leaves no
   string cannot be excluded, and there is no Microsoft x86-ARC reference image to diff against. The cobalt
   repository's file list calls these files "SGI files added to" the Windows 2000 CD, so the packaging is SGI's even
   where the code is not.
2. **The ARC glue is the plain ARC calling pattern, with no thunks and no mode switch** (O): the loader reads the
   vector pointer from `0x1020` before every call and calls `stdcall` through it. It uses 13 vector entries (OS
   loader) and 15 (Setup). It never calls FlushAllCaches and never copies the system parameter block.
3. **It is entered flat, with the PROM's paging, GDT, IDT and stack, and keeps all of them** (O/S). What it leaves
   for the kernel is in section 5.
4. **It reads its disks itself:** file systems are parsed in the loader over ARC Seek then Read on whole-partition
   or whole-disk handles; the PROM never serves files by name to it (O).
5. **The kernel is entered by an ordinary call** to its entry point, one argument, the address of the loader block;
   no control-register or segment change at the jump (O).
6. **The loader block is the Windows 2000 shape: `0x68` bytes, extension `0x28` bytes** (O). The Windows XP SP3
   loader allocates the same `0x68` but a `0x40`-byte extension (O).
7. **The PROM reports memory types in the loader's numbering already;** the loader's conversion of ARC types 7 and 8
   exists but this PROM does not trigger it (O for the code, S for the PROM).

## 1. Image facts

Origin: Microsoft (the images); packaging SGI (see answer 1). Details and section tables are in the tables file.
All grade O:

| | `ARCLDR.EXE` (OS start) | `ARCSETUP.EXE` (Setup) |
|---|---|---|
| size, SHA-256 | 148,992 bytes, `eeb09e05dc10e1e5aecf55946bcf0059ff8830972d2f0b6fba0e5b2e64731150` | 162,816 bytes, `db3d882a8abb04115c64c608a1edfadd5bd6adde21ffb744a1927a8d75f02c88` |
| version | 5.00.2172.1, "Boot Loader", `osloader.exe` | 5.00.2186.1, "Setup Loader", `setupldr.exe` |
| format | COFF file header at offset 0, then a 224-byte optional header; no DOS header, no `PE` signature; machine `0x14c`, characteristics `0x10f` | same |
| base, entry | `0x300000`, entry `0x30063e` | `0x300000`, entry `0x300c0f` |
| layout | first section (`.text`) at RVA 0, over the headers; image size `0x52000` | image size `0x56000` |
| imports, exports | no imports; 55 exports under the name `osloader.EXE` | no imports; 54 exports |
| link time | 1999-11-04 | 1999-11-20 |

The images import nothing: every ARC service is reached through the firmware vector. The exports are nine `Bl*`
routines (`BlAllocateAlignedDescriptor`, `BlClose`, `BlGetFileInformation`, `BlLoadImage`, `BlOpen`, `BlRead`,
`BlSetFileInformation`, `BlWrite`, `BlpBindImportName`), `RtlAssert`, `ScsiDebugPrint` and the `ScsiPort*` family. They
exist so that SCSI miniports the loader links itself bind to the loader's copies; no use was found on the PROM path (I).
A replacement loader does not need to export them.

**The PROM's own checks on the image** (S, chips page): machine `0x14c`, executable bit, magic `0x10b`, every section
inside type-2 memory, each section read to base plus its address, entry at base plus entry RVA; with or without a DOS
header.

## 2. Entry, arguments and the ARC calling interface

Origin: Microsoft (the loader's use of ARC); the vector and system parameter block are the ARC specification's.

**Entry.** The image entry is a `stdcall` function of three arguments (it returns with `ret 0xc`, O at `0x300f8b`):
argument count, argument strings, environment strings. The PROM calls it as a plain call with the argument block built
on its own stack (S; the chips page says cdecl; a callee that pops its own arguments is harmless there because the
loader does not return in normal operation). There is no C start-up code. **The third argument is never read.**
Everything comes from the argument strings, in the form `name=value`, found case-insensitively and, if a name repeats,
by the **last** occurrence (O, `0x306754`). The names the PROM supplies are in tables section 8.

**Finding the vector.** The system parameter block is at physical `0x1000`; its fields are ARC spec Definition 4-1
(version `0x1008`, revision `0x100a`, firmware vector length `0x101c`, firmware vector pointer `0x1020`). Every ARC
call re-reads the dword at `0x1020` and calls `[pointer + 4 * slot]` (O, about 110 sites). Slot numbers are the ARC
spec's vector offsets divided by four (ARC spec Table 4-4, whose "Vector Index" column counts from one). The loader does
not check the block's signature or length (O, negative) and copies nothing from page 1. The Setup loader additionally
reads the version, revision and length words (O, `0x3049b7`): only when the version is above 1.1, the length above
`0x90` and slot 36 is non-null does it call GetDisplayStatus (file id 1). This PROM reports version 1, revision 10
and length `0x8c` (S, chips page), so the call is not made.

**Calling convention.** Arguments pushed right to left; the caller never adjusts the stack; the result is in EAX (O).
The PROM's thunks pop their own arguments (S, chips page), and the argument counts in the loader match the PROM's
`ret N` values entry by entry. Open takes (path, mode, &id) and returns the id through the pointer; Read takes (id,
buffer, count, &got) and the pointer is never NULL (the PROM stores through it unconditionally, S); Seek takes (id,
&64-bit position, mode 0) and a Read always follows an explicit absolute Seek (O, `0x30b4c8`). GetMemoryDescriptor
takes the previous descriptor or NULL; GetChild(NULL) returns the root. The slots used, with arguments, are in tables
section 2. FlushAllCaches, GetFileInformation, Mount, Load, Execute and the other unused slots are never called (O,
negative, by a pattern search of every `vector + offset` form).

**No thunks, no hooks on the OS-start path.** The only code that writes into the PROM's vector is a network-boot
helper that replaces Open and Close and talks to a PXE-style entry; it runs only when a network flag is set (O at
`0x30fc64`, I for the purpose). A disk boot never reaches it.

**Console file ids.** The OS loader opens the console twice (consoleout mode 1, consolein mode 0) and writes through the
ids it gets, but its key polls and the Setup loader's writes use the fixed ids 0 and 1 (O, `0x3028c4`, `0x3049b7`).
On the model the Opens return 3 and 4, and ids 0 and 1 are accepted without any Open (section 7).

## 3. ARC calls in order, OS start

Origin: Microsoft. Grade O except where marked; this is what the PROM sees from the loader.

1. Open(consoleout value, write), Open(consolein value, read); about 50 Writes to clear the screen.
2. GetMemoryDescriptor walks (four in all) to find the type-4 (loaded program) descriptor and the free block that
   ends where the loader image begins, and then the whole list, for conversion. Result at entry unused.
3. Argument lookups (no ARC call): `systempartition`, `x86systempartition`, `osloader`, `osloadpartition`,
   `osloadfilename`, `osloadoptions`.
4. Configuration tree copy: GetChild(NULL), then for every component GetConfigurationData, GetChild, GetPeer, depth
   first.
5. Disk list: for each rigid-disk peripheral in the tree, the first sector (the MBR) is read through the disk's
   handle: Open, Seek 0, Read 512, Close (I for the exact path form).
6. Open(OSLoadPartition, mode 2) and Open(SystemPartition, mode 2); every file is then read by Seek/Read pairs on those
   handles.
7. `signature(...)` names, when used, are resolved by trying `scsi(n)...partition(0)` for each adapter: Open, Seek 0,
   Read 512 bytes, compare the dword at MBR offset `0x1b8`, Close (`0x300331`).
8. Reads of `pagefile.sys`, `hiberfil.sys`, `ntoskrnl.exe`, the HAL, the SYSTEM hive, NLS tables, font, boot drivers
   (all Seek then Read).
9. GetRelativeTime in the last-known-good key wait; GetReadStatus and Read on id 0 for the key; GetEnvironmentVariable
   once (`0x302069`).
10. Close of both partition handles just before the kernel call. **No call follows.**

The Setup loader's sequence differs only by Restart (after a fatal error), GetTime, GetDisplayStatus (not reached on
this PROM) and the GetEnvironmentVariable("CONSOLEOUT") lookup that selects the display (tables section 2).
The loader's Reads are not all sector multiples; the PROM accepts unaligned offsets and counts (section 7; the chips
page agrees, S).

## 4. The blocks the loader builds

Origin: Microsoft. Names are from the ReactOS arc.h and setupblk.h named above; offsets and sizes are observed (O) in
the shipped loaders and agree with the ReactOS field order. The full tables are in the tables file (sections 3 to 7).

**Loader parameter block** (`0x68` bytes). Lists at `+0x00` (load order), `+0x08` (memory), `+0x10` (boot drivers);
`+0x18` to `+0x24` (kernel stack, PCB, process, thread) never written; `+0x28`, `+0x2c` registry length and base;
`+0x30` configuration root; `+0x34` to `+0x40` the four names; `+0x44` load options; `+0x48` NLS data; `+0x4c`
disk-signature list; `+0x50` OEM font; `+0x54` setup block (zero for an OS start); `+0x58` extension; `+0x5c`, `+0x60`,
`+0x64` the x86 part (common data area, machine type, virtual bias).

**Configuration tree.** A heap copy, depth first, one node per component. A node is three links (parent, child,
sibling; `0x0c` bytes), the `0x24`-byte component record copied from the PROM (which itself ends with the identifier
pointer), then a configuration-data pointer: a `0x34`-byte header, followed in the heap by the configuration data and
the identifier string. Node size is `0x34` plus data length plus identifier length (O). The PROM's records are copied
untouched, so the PROM's nodes ("SGI REV INFO" and the rest, chips page) reach the HAL as the PROM wrote them (S).

**Disk signatures and boot path.** The list at `+0x4c` holds one `0x18`-byte node per rigid-disk peripheral: list
links, signature (dword at MBR offset `0x1b8`), name pointer, checksum, flag bytes. The checksum is the two's
complement of the sum of the 128 dwords of the first sector (S: the ReactOS loader stores it and the ReactOS kernel
checks that it plus the sum is zero; the shipped loader's own computation at `0x3080c7` was not read to the end).
`ArcBootDeviceName` (`+0x34`) and `ArcHalDeviceName` (`+0x38`) are the PROM's own `scsi(...)` names. Observed on the
emulator (O-model, Appendix E of the tables file): `+0x34` is `scsi(0)disk(0)rdisk(0)partition(1)` and `+0x38`
`scsi(0)disk(0)rdisk(0)partition(2)`, each equal to the PROM's `OSLoadPartition` and system partition values, and the
disk-signature node's name is `scsi(0)disk(0)rdisk(0)`. In a Setup run `+0x34` is `scsi(0)cdrom(1)fdisk(0)`. Whether the
loader rewrites names given in other forms (such as `signature(...)`) was not exercised (U). The kernel matches the
boot-device name against the names in the disk list (S, ReactOS `arcname.c`).

**Extension.** `0x28` bytes for Windows 2000, version 5.0 stored in two dwords; the XP SP3 loader's `0x40` bytes add
the fields listed in tables section 5.

**Setup loader block.** Built only by `ARCSETUP.EXE`: `0x32c` bytes, flags dword at `+0x218` with flag value 2 (bit 1, text-mode
Setup; value 1, bit 0, is remote boot, in the kernel's reading) set, `+0x58` low six bits cleared, list heads and first scalar zeroed (O, `0x300c45`). The rest of both shapes, and
the XP shape (`0x388` bytes, flags at `+0x22c`, an OEM source list, a boot font pair at `+0x88`/`+0x8c`, `0x28`-byte
device nodes), are in the cobalt page at commit `93b52736e2cd`; this spec adds nothing to it except that the observed
`ARCSETUP.EXE` stores agree with it.

**SGI-specific fields (graphics, mode, font).** None in the loader block or the extension (O, negative). In Setup the
display is chosen by the PROM's `CONSOLEOUT` value turned into the path of the matching `video` component, whose
identifier is looked up in the SIF section `Map.Display` (default: the last video component found) (O, `0x306f70`); the
font is the OEM font file at loader block `+0x50`. Video mode is not set by the loader.

## 5. State at the kernel jump, and what the kernel inherits

Origin: Microsoft. All O unless marked; the same moment observed on the model is in section 7.

| Item | State |
|---|---|
| call | ordinary call to the kernel's entry point (`ImageBase + AddressOfEntryPoint`), one argument pushed: the loader block |
| the argument | KSEG0 address of the loader block (heap alias), not a physical address |
| CR0, CR4 | not written by the loader on this path (PROM values; S: PROM CR0 `0x80000011`, CR4 0) |
| CR3 | the PROM's directory; only the zeroed page table behind directory entry `0x3ff` and the KSEG0 aliases of memory not handed to the kernel change; the identity map: no store found (I) |
| GDTR, IDTR | PROM's tables, base moved to the KSEG0 alias, limits unchanged; entries `0x28` (task state) and `0x30` (PCR) get new bases (selector names: ReactOS `ketypes.h`, `KGDT_TSS`, `KGDT_R0_PCR`) |
| segments, TR | untouched: TR `0x28`, CS `0x08`, others `0x10` (S, chips page) |
| EFLAGS, stack, caches | IF clear as the PROM left it; the PROM's stack; no cache flush instruction |
| pages added | PCR page at VA `0xffdff000` and shared-data page at `0xffdf0000` (two contiguous pages, type `0x11`), three pages for the task-state segment (type `0x14`) |
| return | if the kernel returns, status 4 is reported through the loader's fatal-error path |

The loader's heap, holding the block and the module list, must stay mapped and untouched by the PROM after the jump;
the kernel owns the loader-heap and loader-stack descriptors afterwards. Neither loader reads the processor table at
`0x1e00` or the mailbox bytes at `0x504` to `0x506` (O, negative); the HAL reads the table, so page 1 must stay mapped.
Memory descriptors, including the type conversions, are in tables section 4.

## 6. SGI's two parts

Origin: SGI. These two parts are taken from the shipped binaries by this spec.

### 6.1 PROM-revision check in the Setup loader

Where: `ARCSETUP.EXE` (Windows 2000, 5.00.2186.1), a tree-walk callback at `0x306d3f` started from `0x306d06`, called
from the entry routine (`0x300c0f`) right after the setup information file has been read. Grades below were
re-verified for this revision of the spec by re-reading the code.

- The walk is depth first over the loader's copy of the firmware tree (children before the node itself) and visits every
  component of class adapter (3) and type multifunction adapter (12), any key; a zero return from the callback ends the
  walk (O; class and type names: ARC spec section 4.2.5, ReactOS `CONFIGURATION_TYPE`).
- For each, the component's identifier string is looked up in the setup information file's `[Map.PROM]` section; a hit
  gives a name. That name is looked up in `[PROM.Version]`, giving a version string. In the SIF shipped with the SGI
  files each section holds one row for the machine type, `sgiborg_mp`: `"ARC PROM"` in `[Map.PROM]` and `1000` in
  `[PROM.Version]` (O for the SIF text as read earlier; the SIF was not re-opened for this revision).
- If the component's configuration data is no longer than `0x7f` bytes, the walk goes on. Otherwise the loader compares
  4 bytes at offset `0x4c` of the data with the first 4 characters of the version string (a byte-wise
  string compare, whose result is negative, zero or positive), records "PROM acceptable" when the SIF string is not
  greater than the PROM's bytes (result less than or equal to zero), and stops the walk (O).
- If the flag was not set by the end (no matching component, short data, or the PROM's bytes sort below the SIF
  string), the entry routine shows message `0x2381` through the loader's fatal-error path (O). That message tells the
  user that the PROM firmware is below the required revision, to contact SGI customer support or visit SGI's web
  site for update instructions, and that earlier installations can still be booted from the startup menu (paraphrase;
  the text is in the image's message table and is not copied here).

What the bytes are: the chips page gives the `ARC PROM` node's configuration data as the `0x18`-byte header, flash bytes
`0x79fc0` to `0x79fff`, then flash `0x7ffd8` to `0x7ffef`; the whole-image trailer lands at configuration offset `0x40`
and the four ASCII version digits at `0x4c`, so the check reads the running firmware's version digits (chips page, S;
`1005` for the 1.1005 image). With the SIF's `1000`, the 1.1005 image passes (S for the layout, O for the compare);
which earlier images pass was not determined, because their digit strings were not read. A replacement Setup loader
that wants this check keeps those two SIF sections and this compare; the check is optional for a replacement.

### 6.2 `SGIUSB00.sys` in the older Setup loader

Where: the Setup loader on the SGI Recovery CD (version resource 5.00.1727.1, SHA-256
`61db71136e174de28e1c1724df4d3aacfe1d55036ce14d84e423728ea17b5c4f`; its OS version fields say 4.0, so it is the NT
4.0-era Setup loader of the SGI disc). The
Windows 2000 `ARCSETUP.EXE`, and the older pair's OS loader, do not contain the name (O, negative by string search).

When the older Setup loader fills in the machine's detected-hardware record, it names the keyboard driver file
`SGIUSB00.sys` unconditionally, checks that file against the setup source exactly as it checks `kbdclass.sys` (a failure
is reported), and then names `kbdclass.sys` (O). The id string of the keyboard record is `Keyboard`. Nothing in the
PROM tree decides this. A replacement loader targeting Windows XP does not need the name unless it wants to carry
SGI's USB keyboard driver; no evidence here says XP uses it.

### 6.3 What else was looked for

The type conversion, vector use, ARC names, display and keyboard selection are in the Microsoft loader as shipped (I).
The Visual Workstation machine identity (`sgiborg_mp`, firmware ids `*SGI-3` to `*SGI-6`) is in `TXTSETUP.SIF`, not in
the loader (O for the SIF, S for the rest). The origin table is tables section 11.

## 7. PROM boundary facts

Origin: SGI (the PROM and the board model). Source: observations of SGI's own loaders running under PROM 1.1005 on the
`visws540` machine model, recorded as values in the Appendix of the tables file. Every fact here is **observed on the
emulator** (grade O-model): model behaviour, not a hardware result, on one disk model and one CD model. Slot numbers are
the ones used throughout (ARC spec Table 4-4 offset divided by four; checked against the table for Close at 24 and
GetMemoryDescriptor at 18).

- **Entry state.** Flat protected mode with paging on, CR0 `0x80000011`, CR3 `0xd00000`, CR4 0, interrupts off, CS `0x08`,
  other segments `0x10`, TR `0x28`; the stack is in firmware-temporary memory and the call frame holds a PROM return
  address, argc 9, argv and envp. argv[0] is the loader's ARC path, followed by eight `NAME=value` strings; envp is the
  whole environment (36 strings). Registers hold PROM leftovers. Values in Appendix A. Settles open item 1 for the model.
- **Console file ids.** The two console opens returned ids 3 and 4 and the OS loader writes through 3. The loader's key
  polls and the Setup loader's writes use the fixed ids 0 and 1, which the PROM accepted without any Open: ids 0 and 1
  are pre-open console ids on this PROM. Settles item 2.
- **Read granularity.** Unaligned offsets and counts are accepted and exact on raw disk and CD handles; a read past the
  end of a file returns the short count with status 0; a read running past the end of a raw device returns status 17 with
  count 0 even though bytes were copied. Counts in Appendix D. Settles item 3.
- **Memory.** The loader passes every non-free descriptor on unchanged and splits only free memory; placements of heap,
  stack, kernel and HAL are in Appendix C. Settles item 4 for the model.
- **Kernel jump and loader block.** State and every field of the block are in Appendices B and E; the extension dwords
  at `+4` and `+8` are non-zero, which the static reading of the loader missed (tables section 5). Settles item 5 for
  the model.
- **Setup block.** `0x32c` bytes, flags value 2 at `+0x218`, computer node id `sgiborg_mp`, video node id `sglfb`
  (Appendix F), matching the cobalt page's Windows 2000 column.
- **PROM-revision check.** The Setup path ran with the Windows 2000 RTM CD under PROM 1.1005 and reached the kernel
  jump, so the check of section 6.1 passed there (O-model; the SIF rows were the CD's own). The failure message was
  not provoked.

## 8. Open items for measurement

Origin: questions about the PROM (SGI) and about the loaders (Microsoft).

Items 1 to 5 were measured once on the model (section 7 and the Appendix); they stay open for any other machine or PROM
revision and for a replacement loader's own run, where the same measurements are the acceptance check.

| # | Question | Status | Settle by |
|---|---|---|---|
| 1 | Entry state: CR0, CR3, GDT, TR, ESP, the argument block's address and values | O-model, Appendix A; interrupt controller, timer and PCI state at entry not captured (U) | dump the missing state at entry |
| 2 | File ids returned by the PROM for the two console opens; whether 0 and 1 are those ids | O-model: 3 and 4 returned; 0 and 1 accepted as pre-open | repeat on the replacement loader |
| 3 | Read granularity: sector multiples or not, byte counts | O-model: byte-granular accepted, EOF behaviour known | none on the model; hardware unknown |
| 4 | Where heap, stack, kernel and HAL land | O-model, Appendix C | compare the replacement loader's list |
| 5 | Final loader block bytes at the jump | O-model for the OS-start and Setup paths (Appendix E, F); XP-shaped blocks not observed (U) | the same dump from the replacement loader |
| 6 | Whether the PROM accepts an XP-style PE (MZ header, base `0x400000`) as a client | U; the chips page says yes (S) | one run with a stub image |
| 7 | Which SIF rows a Setup loader needs for this machine beyond `Map.PROM`, `PROM.Version` and `Map.Computer` | U | a Setup run |
| 8 | What flags and fields the XP kernel and `setupdd.sys` read from the extension and Setup block | U | list the reads in the XP images using public symbols |

## 9. What a replacement loader must reproduce

Origin: Microsoft (interface); the choices are the loader author's.

1. **Build the XP block shapes.** Loader block `0x68` bytes as now; extension `0x40` bytes (tables section 5); Setup
   block `0x388` bytes with flags at `+0x22c` (cobalt page).
2. **Keep the PROM contract the same:** vector use (stdcall through `[0x1020]`), non-NULL Read counts, Seek before Read,
   console opens, `OSLoadOptions` pass-through, KSEG0 pointers in the block, descriptor conversion 7 to 2 and 8 to `0x16`,
   a type-4 descriptor for the loader image.
3. **Use the PROM's page tables and GDT** rather than new ones: patch entries `0x28` and `0x30`, add the PCR and
   shared-data pages behind directory entry `0x3ff`, unmap the KSEG0 alias of free and temporary memory. The Windows 2000
   kernel starts from exactly that state; whether XP's does is an experiment.
4. **Do not rely on the XP `osloader.exe`:** it is the BIOS-start flavour and asks for services this PROM does not
   provide; an earlier emulator run of it stopped with the PROM's "Unexpected exception" message (I for the cause; that run is not
reproduced in this spec).
5. **Pass `OSLoadOptions` through unchanged** (`/DEBUG`, `/BASEVIDEO`, `/SOS` and the rest are parsed by the kernel);
   `HAL=` and `KERNEL=` are loader-side only.
6. **No FlushAllCaches and no system-parameter-block copy are needed.** Calling FlushAllCaches is harmless (S, the PROM
   implements it).
7. **Setup variant for XP:** the OEM source list, boot font and hardware-id database fields and the flag at `+0x22c`;
   keep SGI's `Map.PROM` and `PROM.Version` rows in `TXTSETUP.SIF` if the check of section 6.1 is carried over.

## 10. Not read, and unverified

Origin: SGI and Microsoft parts alike.

- **Names not cross-checked against Microsoft's.** The extension field names (tables section 5) and the XP Setup-block
  field names were cross-checked against ReactOS and the cobalt page only, not against Vergilius Project or Microsoft
  symbol files. Offsets and sizes are observed; the names are public-reimplementation names and may differ from
  Microsoft's.
- Not decoded: the shipped loader's own checksum code for the disk list; the Setup loader's per-phase SIF reads; the
  keyboard and escape handling; the TFTP and PXE path; the condition that turns PAE on; whether the loader rewrites
  boot-device names given in a form other than the PROM's `scsi(...)` partition names.
- Sections 1 to 6 and 9 are derived statically and from the chips page; only section 7 and the Appendix are dynamic
  observations, on the emulator, of SGI's loaders (not of a replacement loader).
- The Windows 2000 CD image these files come from: its provenance was not re-verified, and the cobalt file list
  describes the SGI loader files as added to that CD.
- The SIF rows in section 6.1 are as read earlier; the SIF was not re-opened for this revision.
