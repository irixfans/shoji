# Visual Workstation x86 ARC loader: supporting tables

Companion to the loader specification ([spec-visws-loader.md](spec-visws-loader.md)). Independently reviewed in two
rounds, 2026-11-27. Emulator results are model behaviour,
not hardware. No decompiler output is reproduced here: every row is a fact in our own words with the address in the
image where it was read.

Grades: **O** observed in the binary (read in the shipped image, by decompiler and a linear disassembly as a check),
**S** software expectation (what shipped software assumes of the PROM or the kernel, or what a public reimplementation
assumes; the PROM side is only as good as the chips page), **I** inferred, **U** unknown. Addresses are run-time
addresses: image base `0x300000` plus the image's own RVA. Every section carries an `Origin:` line.

Public name sources, as in the main file: ARC spec (Advanced RISC Computing Specification 1.2, the project's document library
held in the project's document library); ReactOS `arc.h`, `setupblk.h`, `arcname.c`, `disk.c`, `ketypes.h`
(github.com/reactos/reactos, commit `3e6033a613fb`); cobalt repository `software/windows/xp-setup-loader-block.md` at
commit `93b52736e2cd`; chips repository `software/visws/boot-path.md` (last change to the page: commit `a6508d5ec13c`).

## 1. Images read

Origin: Microsoft (the images); packaging SGI. The cobalt repository's file list (`references/windows-files.md`, commit
`1a8102eaa68c`) calls these "SGI files added to" the Windows 2000 CD; the code itself is Microsoft's by the strings (I).

| Short name | File | Size | SHA-256 | Where it comes from |
|---|---|---|---|---|
| ARCLDR | `ARCLDR.EXE` | 148,992 | `eeb09e05dc10e1e5aecf55946bcf0059ff8830972d2f0b6fba0e5b2e64731150` | Windows 2000 RTM CD image (provenance not re-verified) |
| ARCSETUP | `ARCSETUP.EXE` | 162,816 | `db3d882a8abb04115c64c608a1edfadd5bd6adde21ffb744a1927a8d75f02c88` | same |
| ARCLDR-old | `arcldr.exe` | 166,912 | `2097d3be6419b3e9f797b346090f9dcc1033b6b9554cb7017223163301d66ee9` | SGI Recovery CD-1 v1.1 |
| ARCSETUP-old | `arcsetup.exe` | 173,056 | `61db71136e174de28e1c1724df4d3aacfe1d55036ce14d84e423728ea17b5c4f` | same disc |
| XP osloader | `osloader.exe` | 230,400 | `5fde60cec5a07b286ed8cca53f2f06de8d8c00b96242af3c7d7b6f2a09315f61` | Windows XP SP3 CD; used only to confirm the block and extension sizes in sections 3 and 5 |

Header facts (O). The four SGI-side images start with a COFF file header at file offset 0: no DOS header, no `PE\0\0`
signature, then a 224-byte optional header (magic `0x10b`). Machine `0x14c`; characteristics `0x10f`; no data
directory other than export and resource.

| Field | ARCLDR | ARCSETUP | ARCLDR-old | ARCSETUP-old |
|---|---|---|---|---|
| link time stamp | 1999-11-04 01:23:41 | 1999-11-20 23:34:44 | 1999-01-23 04:11:35 | not read |
| linker version | 5.12 | 5.12 | 5.11 | 5.11 |
| image base | `0x300000` | `0x300000` | `0x400000` | `0x400000` |
| entry RVA (address) | `0x63e` (`0x30063e`) | `0xc0f` (`0x300c0f`) | `0x35a` | not read |
| subsystem; section/file alignment | 1 (native); `0x1000` / `0x200` | same | same | same |
| size of image | `0x52000` | `0x56000` | `0x55000` | not read |
| headers | `0x400`, overlapping the first section (RVA 0) | same | same | not read |
| stack reserve / commit | `0x100000` / `0x1000` (unused: the PROM's stack is kept) | same | same | same |
| version resource | 5.00.2172.1, "Boot Loader", `osloader.exe` | 5.00.2186.1, "Setup Loader", `setupldr.exe` | 5.00.1727.1 | 5.00.1727.1 |
| banner | "ARCx86 OS Loader V5.00" | none seen | not read | none seen |

The loader's assertion strings name Microsoft source files; no path or file name is reproduced here. The XP SP3
`osloader.exe` has a normal MZ and PE header, base `0x400000` and is the BIOS-start flavour, not an ARC client.

Imports (O): none. Exports (O): ARCLDR 55, ARCSETUP 54, under the module name `osloader.EXE`: nine `Bl*` routines
(`BlAllocateAlignedDescriptor`, `BlClose`, `BlGetFileInformation`, `BlLoadImage`, `BlOpen`, `BlRead`,
`BlSetFileInformation`, `BlWrite`, `BlpBindImportName`), `RtlAssert`, `ScsiDebugPrint` and the `ScsiPort*` family (44 in
ARCLDR, 43 in ARCSETUP; `ScsiPortValidateRange` is the difference). They let SCSI miniports linked by the loader bind to
its copies (I; no use was found on the ARC read path, which goes through the PROM).

## 2. ARC firmware vector slots used

Origin: Microsoft (which slots the loader uses). Slot names, offsets and the vector's address in the system parameter
block are the ARC spec's (Table 4-4 and Definition 4-1, printed pages 98 and 51); the slot number here is the byte
offset divided by four (the spec's "Vector Index" counts from one). The spec table lists GetReadStatus at offset `0x64`,
the same as Read; the vector order puts it at `0x68`, which is also what the loader calls (O).

Every call site reloads the dword at `0x1020` and calls through `[vector + 4 * slot]` (O). Arguments are pushed right to
left; nothing is cleaned up by the caller: the PROM's entries are `stdcall` thunks (O here; S for the PROM side).

| Slot (byte offset) | Entry | Args | Used by | What for |
|---|---|---|---|---|
| 5 (`0x14`) | Restart | 0 | Setup only (3 sites) | restart prompt (restarts on a key press) after a fatal Setup error (I) |
| 9 (`0x24`) | GetPeer | 1 | both | walk the configuration tree |
| 10 (`0x28`) | GetChild | 1 (NULL gives the root) | both | same |
| 12 (`0x30`) | GetConfigurationData | 2 (buffer, component) | both | copy each component's data |
| 18 (`0x48`) | GetMemoryDescriptor | 1 (NULL starts) | both | memory list |
| 20 (`0x50`) | GetTime | 0 | both | file time stamps (FAT writes) |
| 21 (`0x54`) | GetRelativeTime | 0 | both | seconds counter for menu time-outs and key waits |
| 23 (`0x5c`) | Open | 3 (path, mode, &id) | both | consoles, partitions, disks |
| 24 (`0x60`) | Close | 1 | both | |
| 25 (`0x64`) | Read | 4 (id, buffer, count, &got) | both | all file data; the count pointer is never NULL |
| 26 (`0x68`) | GetReadStatus | 1 | both | key polls on id 0 |
| 27 (`0x6c`) | Write | 4 | both | text output; ids from the console open, and a fixed id 1 in the Setup loader |
| 28 (`0x70`) | Seek | 3 (id, &int64, mode 0) | both | absolute seek always precedes a Read |
| 30 (`0x78`) | GetEnvironmentVariable | 1 | OS loader: once, boot-profile choice; Setup: console device (`CONSOLEOUT`) | |
| 36 (`0x90`) | GetDisplayStatus | 1 | Setup only, when the system parameter block version is above 1.1 and the vector length above `0x90` | screen size; this PROM's vector is `0x8c` bytes, so the call is not made |

Open modes seen: 0 (read, disks and Setup), 1 (write, console out) and 2 (read/write, the two partitions); the names of
the modes are the ARC spec's `OPENMODE` (ReactOS `arc.h` order).

Slots never called by either loader (O, by pattern search of every `vector + offset` form): Load, Invoke, Execute, Halt,
PowerDown, Reboot, EnterInteractiveMode, GetParent, AddChild, DeleteComponent, GetComponent, SaveConfiguration,
GetSystemId, GetDirectoryEntry, Mount, SetEnvironmentVariable, GetFileInformation, SetFileInformation,
**FlushAllCaches**, TestUnicodeCharacter. The system parameter block's signature, length and restart-block fields are
not read by ARCLDR; ARCSETUP reads the version word at `0x1008`, the revision word at `0x100a` and the vector length at
`0x101c`.

## 3. Loader parameter block

Origin: Microsoft. Size `0x68` bytes, allocated in the loader heap (O; the XP SP3 loader allocates the same `0x68`).
Every pointer is a KSEG0 address, because the heap is addressed through its KSEG0 alias.

Names: `LOADER_PARAMETER_BLOCK` in ReactOS `arc.h` as it is declared for Windows 2000 (the layout used when the target
version is at least Windows 2000 and below Windows 7), with `I386_LOADER_BLOCK` for the processor part. Offsets and
sizes were computed from that declaration and match every observation below. `Setup block` is ReactOS's
`SetupLdrBlock`.

| Offset | Size | Field (ReactOS name) | Written by the loader | Grade |
|---|---|---|---|---|
| `0x00` | 8 | LoadOrderListHead | emptied, then entries for the kernel, the HAL, then every image loaded for their imports | O |
| `0x08` | 8 | MemoryDescriptorListHead | filled from the ARC list, section 4 | O |
| `0x10` | 8 | BootDriverListHead | filled from the registry scan | O |
| `0x18` | 4 | KernelStack | never written | O (negative) |
| `0x1c` | 4 | Prcb | never written | O (negative) |
| `0x20` | 4 | Process | never written | O (negative) |
| `0x24` | 4 | Thread | never written | O (negative) |
| `0x28` | 4 | RegistryLength | set when the SYSTEM hive is read | O |
| `0x2c` | 4 | RegistryBase | same | O |
| `0x30` | 4 | ConfigurationRoot | root of the heap copy of the ARC tree | O |
| `0x34` | 4 | ArcBootDeviceName | the `OSLoadPartition` value as the PROM supplied it (`scsi(0)disk(0)rdisk(0)partition(1)` in the observed run, Appendix E); rewriting of other forms not exercised (U) | O-model |
| `0x38` | 4 | ArcHalDeviceName | copy of the `x86systempartition` value, unchanged | O |
| `0x3c` | 4 | NtBootPathName | `OSLoadFilename` plus a trailing backslash | O |
| `0x40` | 4 | NtHalPathName | the string `\` | O |
| `0x44` | 4 | LoadOptions | heap copy of `OSLoadOptions`; NULL when absent | O |
| `0x48` | 4 | NlsData | one block pointing at the three NLS tables (ANSI, OEM, case) | O |
| `0x4c` | 4 | ArcDiskInformation | list head of the disk-signature nodes, section 6 | O |
| `0x50` | 4 | OemFontFile | the OEM font file read into memory | O |
| `0x54` | 4 | SetupLdrBlock | stored as 0 at entry; the Setup loader sets it | O |
| `0x58` | 4 | Extension | `0x28`-byte block, section 5 | O |
| `0x5c` | 4 | u.I386.CommonDataArea | stored from a loader variable (zero unless set earlier) | O (store), U (value) |
| `0x60` | 4 | u.I386.MachineType | stored from a loader variable | O (store), U (value) |
| `0x64` | 4 | u.I386.VirtualBias | the loader's virtual-bias variable, used as an addend to KSEG0 addresses | O |

Where each pointer's value comes from, in outline (O): the kernel image and the HAL are the first two load-order
entries; the hive is read whole into memory typed as registry data; `NlsData` points at one `0xc`-byte block
addressing the three NLS tables; the font and the INF image are read into allocated memory.

## 4. Memory descriptors

Origin: Microsoft. Names: ReactOS `arc.h`, `MEMORY_ALLOCATION_DESCRIPTOR` (list links, type, base page, page count; `0x14`
bytes, O) and `TYPE_OF_MEMORY`; the ARC-side numbering is ReactOS's `MEMORY_TYPE`.

| ARC type from the PROM | NT loader type written | Grade |
|---|---|---|
| any value other than 7 and 8 | unchanged: the PROM already reports the loader's numbers (2 free, 5 firmware temporary, 6 firmware permanent, 1 system block, `0x14` memory data, `0x16` special memory) | O (code), S (chips page) |
| 7 (free contiguous) | 2 (free) | O |
| 8 (special memory) | `0x16` (special memory) | O |

The descriptor whose type is 4 (loaded program, the loader's own image) must exist or memory set-up fails with status 16
(O). The PROM reports its graphics banks directly as `0x16` (S, chips page) and the loader passes them through. Pages
the loader allocates for the kernel's use carry these types (ReactOS `TYPE_OF_MEMORY` numbers): `7` loader heap, `8`
loader stack, `9` system code (the kernel), `0xa` HAL code, `0x11` PCR page, `0x14` memory data (observed for the three
task-state pages), `0x16` special.

Heap and stack: the last `0x18` pages of the free block that ends where the loaded program begins, else of the first
free block (list order) with at least `0x18` pages, become the loader heap (16 pages) followed by the loader stack (8
pages). The heap is zeroed and addressed as `0x80000000 | physical`. With the PROM's static list (`0x62000` to `0x9f000`
free in the first megabyte), the placement is heap `0x87000` to `0x97000` and stack `0x97000` to `0x9f000` (predicted
from the chips page's list; observed on the emulator, Appendix C).

## 5. Loader parameter block extension

Origin: Microsoft. Names: `LOADER_PARAMETER_EXTENSION` in ReactOS `arc.h` (including `PROFILE_PARAMETER_BLOCK`, `0x10`
bytes), Windows 2000 layout for the left column and the Windows XP SP1-and-later layout for the right. Sizes and stores
are observed (O); the field names are ReactOS's and agree with every offset.

| Offset | Field (ReactOS name) | W2K ARCLDR (observed) | XP SP3 own loader (observed in its image) |
|---|---|---|---|
| `0x00` | Size | `0x28` | `0x40` |
| `0x04`..`0x13` | Profile | the static reading found no store; the emulator shows dwords 2 at `+4` and 3 at `+8` (Appendix E), so something writes them (U which code) | status, docking state, capabilities written |
| `0x14` | MajorVersion | 5, parsed from the image's own version string "5.00.2172.1" | 5, from "5.1.2600.5512" |
| `0x18` | MinorVersion | 0 | 1 |
| `0x1c`, `0x20` | EmInfFileImage, EmInfFileSize | zero, then the BIOS INF if the registry names one | same |
| `0x24` | TriageDumpBlock | set when the page file carries a dump header, else zero | same |
| `0x28` | LoaderPagesSpanned | absent | written (not decoded) |
| `0x2c` | HeadlessLoaderBlock | absent | allocated and filled when headless |
| `0x30` | SMBiosEPSHeader | absent | not decoded |
| `0x34`, `0x38` | DrvDBImage, DrvDBSize | absent | file read into memory, pointer and size stored |
| `0x3c` | NetworkLoaderBlock | absent | allocated for network boot |

## 6. Configuration-tree nodes and disk-signature nodes

Origin: Microsoft. Names: ReactOS `arc.h`, `CONFIGURATION_COMPONENT_DATA`, `CONFIGURATION_COMPONENT`,
`ARC_DISK_SIGNATURE`, `ARC_DISK_INFORMATION`.

**Tree node** (O): Parent `+0x00`, Child `+0x04`, Sibling `+0x08`, then the component record at `+0x0c` (`0x24`
bytes: Class, Type, Flags, Version and Revision, Key, AffinityMask, ConfigurationDataLength, IdentifierLength and the
Identifier pointer last, at node `+0x2c`), then ConfigurationData at `+0x30`; header `0x34` bytes. Heap size of a node
is `0x34` plus the data length plus the identifier length. The PROM's records are copied untouched.

**Disk-signature node** (`0x18` bytes, O): list links (8), Signature (4, the dword at MBR offset `0x1b8`), ArcName
pointer (4), CheckSum (4), then four flag bytes: valid partition table, int 13 extension, and two reserved bytes in the W2K loader (ReactOS's later struct names the third `IsGpt`). The
boot-sector signature `0xaa55` is checked and a message is shown if it is missing. CheckSum: the two's complement of the
sum of the 128 dwords of the first sector (S: ReactOS `disk.c` stores `~sum + 1`; ReactOS `arcname.c` accepts a disk when
CheckSum plus its own sum is zero and compares `ArcBootDeviceName` with each node's ArcName). The shipped loader's own
computation (`0x3080c7`) was not read to the end (U for the identical definition).

## 7. Setup loader block as built by ARCSETUP

Origin: Microsoft. Layouts and field names: cobalt repository, `software/windows/xp-setup-loader-block.md` at commit
`93b52736e2cd` (both the Windows 2000 and the Windows XP shape), and ReactOS `setupblk.h` for the XP names, whose
field order, sizes and node size (`0x28`) agree with the XP offsets of the cobalt page. ReactOS's two flag values are
the reverse of what the kernel tests (text-mode Setup is flag value 2, bit 1; remote boot is value 1, bit 0); the cobalt
page records that the binaries decide.

Observed here (O, `0x300c45` to `0x300c9f`): `0x32c` bytes allocated from the loader heap at the start of the Setup
loader's entry, pointer stored at loader block `+0x54`; flags dword at `+0x218` OR flag value 2 (bit 1); `+0x58` low six bits cleared;
`+0x50` (SCSI device list), `+0x54` (first scalar), `+0x84`, `+0x88`, `+0x8c` (three list heads) zeroed; the rest relies
on zeroed heap memory (I). This agrees with the cobalt page's Windows 2000 column. Differences to carry into XP: size
`0x388`, flags at `+0x22c`, an OEM source device list and a boot font pair added, device nodes `0x28` bytes.

Files the Setup loader hands to Setup (O, strings): `txtsetup.sif`, `winnt.sif`, `migrate.inf`, `unsupdrv.inf`, the OEM
font `vgaoem.fon`, the registry hive `setupreg.hiv`, and the OEM-disk files named by `txtsetup.oem`.

## 8. Arguments and boot options

Origin: Microsoft (how the loader uses them). The variable names the PROM exports are the ARC spec's software-loading
variables (section 4.2.4) plus `X86SystemPartition` from the chips page.

Arguments (O, `0x30063e`; matched case-insensitively, last occurrence wins): `consoleout`, `consolein`, `systempartition`
(required), `x86systempartition` (no NULL test found before its use), `osloader` (required), `osloadpartition`
(required), `osloadfilename` (required), `osloadoptions` (optional). A missing required one ends in a fatal message with
status 13 or 14. The third argument of the entry (the environment) is never read.

| Variable | Use (O) |
|---|---|
| `OSLoadPartition` | device of the system root, opened mode 2; its value is what `ArcBootDeviceName` holds in the observed run (Appendix E) |
| `OSLoadFilename` | system root directory; becomes `NtBootPathName` with a trailing backslash |
| `OSLoader` | its directory part is where `hal.dll` is read from |
| `SystemPartition` | device from which the HAL is read, opened mode 2 |
| `X86SystemPartition` | copied unchanged into `ArcHalDeviceName` |
| `OSLoadOptions` | copied into `LoadOptions` unchanged |
| `ConsoleIn`, `ConsoleOut` | console opens |

Options in `OSLoadOptions` that act inside the loader (O, only parsed when the string is present): `SOS` (turns the
loader's file-name echo off), `HAL=name` and `KERNEL=name` (replace `hal.dll` and `ntoskrnl.exe`, at most 12 characters,
ended by a space), `DEBUG`, `NODEBUG`, `DEBUGPORT=`, `BAUDRATE=`, `DEBUGSTOP` (read by the boot debugger set-up);
`SAFEBOOT`, `PAE` and `NOPAE` are matched with results unused. The whole string is passed on in `+0x44`; the kernel
parses `BASEVIDEO`, `BOOTLOG`, `/debug` and the others.

## 9. What the loader needs from the CPU state it is entered in

Origin: Microsoft. O unless marked.

| Need | Why |
|---|---|
| paging on, CR3 pointing at a directory whose entry `0x3ff` names a zeroed page table | the loader reads CR3 and that entry, clears the table and installs the PCR and shared-data pages at `0xffdff000` and `0xffdf0000` |
| identity map of low memory and the loader image, and a KSEG0 alias (`0x80000000` or-ed with the physical address) of the memory it uses | heap, loaded images, GDT and IDT are addressed through the alias |
| an NT-shaped GDT: selector `0x28` a task-state descriptor, `0x30` the PCR descriptor, `0x08`/`0x10` kernel code and data, `0x18`/`0x20` user | the loader rewrites the base of entries `0x28` and `0x30` in place and reloads GDTR and IDTR with their KSEG0 aliases; it creates no tables of its own |
| interrupts off, flat segments | the loader never changes them (no `sti`, no segment loads on the OS-start path) |
| ARC system parameter block at `0x1000`, vector pointer at `0x1020`, page 1 mapped | every ARC call re-reads `0x1020` |
| NOT needed | the processor table at `0x1e00`, the mailbox bytes at `0x504` to `0x506`, the restart block, FlushAllCaches |

Selector names are ReactOS `ketypes.h` (`KGDT_R0_CODE` `0x08`, `KGDT_R0_DATA` `0x10`, `KGDT_R3_CODE` `0x18`,
`KGDT_R3_DATA` `0x20`, `KGDT_TSS` `0x28`, `KGDT_R0_PCR` `0x30`). Page 1's descriptor type decides whether the loader
unmaps its KSEG0 alias (types 2, 4, 5 below `0x1000`, and 8 do; types 6 and `0x16` do not); in the PROM's static list
page 1 is type 1, so the alias stays (S, chips page). Whether the PAE-enable code in the image is reachable on this
PROM is unknown and of low value (U).

## 10. SGI's two parts, detail

Origin: SGI. Narrative in the main file, section 6.

- **Setup information file side (O, SIF text as read earlier; not re-opened for this revision).** `TXTSETUP.SIF` sections
  `[Map.PROM]` and `[PROM.Version]`, one row each for the machine type `sgiborg_mp`: `"ARC PROM"` and `1000`.
- **Loader side (O).** `ARCSETUP.EXE` `0x306d06` (starts the walk), `0x306d3f` (the callback); the error is shown from
  the entry routine. The walk covers adapter-class, multifunction-type components. The component's identifier is looked
  up in `[Map.PROM]`, and the name found in `[PROM.Version]`. The configuration data must be longer than `0x7f` bytes.
  The compare is byte-wise over 4 bytes at data offset `0x4c` against the first 4 characters of the SIF string, and the
  check passes when the SIF string does not sort above the PROM's bytes. Otherwise message `0x2381` is shown (PROM below
  the required revision, contact SGI customer support; paraphrased, not copied).
- **What the PROM puts at `0x4c` (S).** The four ASCII version digits of the running firmware, in the `ARC PROM` node
  (chips page).
- **`SGIUSB00.sys` (O).** In the older Setup loader on the SGI Recovery CD (`arcsetup.exe`, 5.00.1727.1) the keyboard
  driver file is hard-coded by name, checked against the setup source like `kbdclass.sys`, and followed by
  `kbdclass.sys`. The Windows 2000 Setup loader and the older OS loader lack the name.

## 11. Origin of each part

Origin: stated per item.

- **Whole OS loader image (ARCLDR): Microsoft (I).** The version resource names Microsoft and `osloader.exe`; the banner
  is "ARCx86 OS Loader V5.00"; the assertion strings name Microsoft source files; the boot path has the same structure
  as the XP loader's.
- **Setup loader skeleton (SIF parsing, screens, detection, block builder): Microsoft (I).** The version resource names
  `setupldr.exe`, with the same assertion strings.
- **Boot library, file systems, registry scan, image load: Microsoft (I).** The strings are the same as in the XP loader.
- **ARC glue (calls through the vector, no thunks): Microsoft (I).** It is the standard ARC call pattern; no SGI-specific
  glue layer was found.
- **PROM-revision check, its two SIF sections and its message text: SGI (O).** The strings are absent from the XP
  loaders and from the older Setup loader; the code and message were read, and the compare sense re-verified for this
  revision.
- **`SGIUSB00.sys` in the older Setup loader: SGI-requested change in Microsoft's loader (O).** It is hard-coded between
  the `Keyboard` record and `kbdclass.sys` and absent from the Windows 2000 loader.
- **Image layout (COFF header at offset 0, base `0x300000`, first section at RVA 0): Microsoft (inferred).** The linker
  version field (5.12, and 5.11 in the older pair) is a Microsoft linker's and the older pair has the same layout at base
  `0x400000`. An SGI-chosen link option cannot be excluded.
- **File names `ARCLDR.EXE`, `ARCSETUP.EXE`: Microsoft (inferred).** The resources keep Microsoft's internal names
  (`osloader.exe`, `setupldr.exe`); who chose the external names is not shown.

Caveat for the whole list: an SGI change that leaves no string cannot be excluded, and there is no Microsoft x86-ARC
reference image to diff against.

## Appendix: observed values at the jump (visws540, PROM 1.1005, emulator)

Origin: SGI (the PROM and the board model) and Microsoft (what its loaders did with it). **Every value in this appendix
was observed on the emulator, not hardware** (grade O-model): SGI's own Windows 2000 loaders (`ARCLDR.EXE` from a
Windows 2000 SP4 disk that keeps the RTM loader, `ARCSETUP.EXE` from the Windows 2000 RTM CD) run under PROM 1.1005 on the
`visws540` machine model with one CPU, 128 MB, one IDE disk model and one ATAPI CD model. The values came from reading
registers, memory and the loader block at the loader's first instruction and at the kernel's first instruction; the
vector calls in between were logged. The tracing delays the guest, so counts of timer and key-poll calls are not
meaningful. No raw memory or file contents are reproduced.

### A. Entry state and the ARC calling interface

| Item | Observed |
|---|---|
| CR0, CR3, CR4 | `0x80000011` (paging, protected mode, extension type), `0xd00000`, 0 (4 KB pages, no PSE, PAE or PGE) |
| EFLAGS | `0x6`: interrupts off, direction flag clear; stayed so across all 24,646 traced vector calls |
| segments | CS `0x08`; SS, DS, ES, FS, GS `0x10`; all flat, base 0, limit 4 GB; LDT null; TR `0x28` (32-bit TSS, base `0xff0000`) |
| GDT, IDT | GDT at `0xd5f000` limit `0x3ff` (NT-style selectors `0x08` to `0x30`, then PROM selectors); IDT at `0xd5f400` limit `0x7ff`, 256 gates, selector `0x08`, all pointing into the PROM |
| stack | ESP `0x61fdc` inside the firmware-temporary descriptor (`0x2000` to `0x62000`); `[esp]` a return address inside the PROM, `[esp+4]` argc = 9, `[esp+8]` argv, `[esp+0xc]` envp |
| other registers | PROM leftovers (EAX 1, ECX 1, EDX `0x16`, EBX, EBP, ESI nonzero), not an interface; FPU and debug registers at reset values |
| argv, envp | argv[0] is the loader's ARC path (`scsi(0)disk(0)rdisk(0)partition(2)\os\winnt50\arcldr.exe`, or `scsi(0)cdrom(1)fdisk(0)\i386\arcsetup.exe`), then `ConsoleIn`, `ConsoleOut`, `SystemPartition`, `OSLoader`, `OSLoadPartition`, `OSLoadFilename`, `OSLoadOptions`, `X86SystemPartition` as `NAME=value` without the trailing `;`; envp is the whole environment, 36 strings |
| not captured (U) | interrupt controller masks, timer, real-time clock and PCI configuration state at entry |

ARC calling interface facts: the system parameter block at `0x1000` reads signature `ARCS`, length `0x48`, version 1,
revision 10, firmware vector length `0x8c` (35 entries) and vector pointer `0x1200`, private vector length `0x3c` at
`0x1300`, no adapter vectors. Each vector slot is a small `stdcall` thunk in the PROM that pops its own arguments; in 126
hand-made and 24,646 traced calls every call returned with EBX, EBP, ESI, EDI, the direction flag, interrupt flag and
segment registers unchanged. The loader never receives the vector in a register: it reads `0x1020` before each call. OS
start made 2,793 vector calls and Setup 21,853; neither called FlushAllCaches, Load, Invoke, Execute or Halt, and the
last two calls before the kernel jump were Close. Environment lookups are case-insensitive, keep the `;` of multi-valued
variables and return NULL for an absent name. Console file ids: `Open("video()", mode 1)` returned 3 and
`Open("keyboard()", mode 0)` returned 4; ids 0 and 1 were accepted for key polls and writes with no Open.

### B. State at the kernel jump

| Item | OS start | Setup |
|---|---|---|
| kernel entry | `0x8040ac60`, kernel at physical `0x400000` | `0x8040a990` |
| CR0, CR3, EFLAGS | `0x80000011`, `0xd00000` (the PROM's directory, with entries added), interrupts off (EFLAGS `0x46`) | same |
| GDT, IDT bases | `0x80d5f000`, `0x80d5f400` (KSEG0 aliases; limits unchanged; OS start: IDT bytes unchanged) | same |
| GDT descriptor `0x28` base, `0x30` base | `0x803fc000`, `0xffdff000` | `0x802e1000`, `0xffdff000` |
| TR | selector `0x28`, cached base still `0xff0000` | same |
| ESP, `[esp]`, `[esp+4]` | `0x61718`, return address in the loader (`0x300f5d`), loader block `0x80087000` | `0x61968`, `0x302d2c`, `0x80087000` |
| EBX | `0xffffffff` | `0x800872d0` (the Setup block) |

### C. Memory descriptors

At the loader's first instruction the PROM listed 22 descriptors, sorted by address, 128 MB: page 0 firmware permanent
(type 6); the parameter block page (1); `0x2000` to `0x62000` firmware temporary (5); free (2) ranges; `0x9f000` to
`0x100000` firmware permanent; the loaded program (4) at `0x300000` for `SizeOfImage` (`0x52000`, Setup `0x56000`);
`0xd00000` to `0xf50000` type `0x14`; the PROM itself (6) at `0x1100000`; and four type-`0x16` ranges of 4, 8, 12 and 12
MB at `0x1c00000`, `0x2000000`, `0x4000000` and `0x6000000`. A walk is GetMemoryDescriptor(NULL), then each returned
pointer, NULL at the end.

At the kernel jump the loader's list held 50 descriptors (OS start) or 92 (Setup), `0x8000` pages. Every non-free PROM
descriptor (types 6, 1, 5, 4, `0x14` and all four `0x16` ranges) was passed on unchanged, with no differences; only free
memory was split and retyped. Placements, OS start: loader heap `0x87000` to `0x97000` (type 7), stack `0x97000` to
`0x9f000` (type 8), kernel at `0x400000` (type 9), HAL at `0x80352000` (type 10), boot video at `0x80062000`, PCR pages at
`0x3fa000` (type `0x11`), task-state pages at `0x3fc000` (type `0x14`), registry hive `0x100000` to `0x2f9000` (type
`0x13`), NLS tables at `0x377000` (type `0x15`).

### D. Reads through the PROM

Unaligned offsets and counts were accepted and exact on raw disk handles (512-byte sectors) and the CD (2,048-byte
sectors). Of 1,083 OS-start reads, 189 had both offset and count unaligned; every read returned status 0 with the full
count. In Setup 730 of 9,498 seeked CD reads had both unaligned; all returned status 0 with full counts. The largest read
was 32,768 bytes; reads of 128 KiB and 1 MiB made by hand also succeeded. Position advances by the bytes read. A read
past the end of a file opened by name returned status 0 with the short count; a read running past the end of a raw
device returned status 17 with count 0 although the available bytes were copied into the buffer; a seek past the end
returned status 0 and the error came on the next read. A by-name open of a FAT file worked read-only (a read-write open
returned status 21); the loaders never use it. Opening a missing floppy name returned status 8. A disk handle opened
write-only returned status 4 on Read.

### E. Loader block, extension and tree at the OS-start jump

Block at `0x80087000`, extension at `0x80087068`, directly after it.

| Offset | Field | Value |
|---|---|---|
| `+0x00` | load-order list | 21 modules: kernel `0x80400000` (size `0x19dd00`), HAL `0x80352000` (size `0x245e0`, read from the directory of `OSLoader`), boot video, then the boot drivers and their imports |
| `+0x08` | memory list | 50 descriptors |
| `+0x10` | boot-driver list | 15 drivers (Setup: 37, first `setupdd.sys`) |
| `+0x18` to `+0x24` | kernel stack, PCB, process, thread | all 0 |
| `+0x28`, `+0x2c` | registry length, base | `0x1f9000`, `0x80100000` |
| `+0x30` | configuration root | `0x80088530`; 30 nodes, every field and every byte of configuration data identical to the PROM's own tree (0 differences) |
| `+0x34` | ArcBootDeviceName | `scsi(0)disk(0)rdisk(0)partition(1)` (Setup: `scsi(0)cdrom(1)fdisk(0)`) |
| `+0x38` | ArcHalDeviceName | `scsi(0)disk(0)rdisk(0)partition(2)` (Setup: NULL) |
| `+0x3c`, `+0x40` | NtBootPathName, NtHalPathName | `\WINNT\`, `\` |
| `+0x44` | LoadOptions | `/fastdetect`, verbatim `OSLoadOptions` (Setup: empty) |
| `+0x48` | NlsData | three tables at `0x80377000`, `0x80388000`, `0x80399000` |
| `+0x4c` | disk list | one disk, name `scsi(0)disk(0)rdisk(0)`, signature `0x386b6daa`, checksum `0xc5640295`, valid 1 (Setup adds the CD: name `scsi(0)cdrom(1)fdisk(0)`, signature `0x20202020`, valid 0) |
| `+0x50` | OEM font | `0x80067ef0` (Setup: `0x81054590`, a version-2 bitmap font) |
| `+0x54` | Setup block | 0 (Setup: `0x800872d0`) |
| `+0x58` | extension | `0x80087068` |
| `+0x5c` to `+0x64` | x86 part | 0, 0, 0 |

Extension dwords, OS start: `0x28, 2, 3, 0, 0, 5, 0, 0, 0, 0` (the meaning of the 2 and 3 is unknown, U). On the Setup
path the dwords at `+0x1c` and `+0x20` are a pointer and a length (`0x51d5`) of an INF file image; elsewhere the
extension is the same. The configuration tree's root identifier is `SGI-540_ARCx86_mp`; the tree holds a CPU and FPU,
memory, ISA, internal graphics (`Cobalt Graphics`, a `1024x 768` monitor), two PCI adapters, the IDE controller with
the disk (and, with a CD attached, the CD controller), `SGI REV INFO` with its children (`SYS TYPE`, `BOARD REV`,
`COBALT`, `COBALT I/O`, `DISPLAY ENGINE`, `ARC PROM`) and `ACPI-BIOS`.

### F. Setup block as observed (Windows 2000 shape)

`0x32c` bytes at `0x800872d0`, directly after the loader block and its extension. Fields observed: device name
`scsi(0)cdrom(1)fdisk(0)` at `+0x000`; video node id `sglfb`, base driver `sglfb.sys`, no file list; keyboard list
`kbdhid` then `STANDARD` (`i8042prt.sys`); **computer node id `sgiborg_mp`** (the `[Computer]` key of `TXTSETUP.SIF`,
not a `*SGI-n` hardware id); SCSI list `atapi`; flags scalar at `+0x058` `0x3e`; the `txtsetup.sif` image pointer at
`+0x5c` and its length `0x5723d`; `winnt.sif`, `migrate.inf`, `unsupdrv.inf` all absent on the RTM CD; monitor
identifier `1024x 768`; **flags dword at `+0x218` = 2** (text-mode Setup); everything from `+0x094` to `+0x20f` and
`+0x21c` onward zero. Nothing was run against an XP CD, so the XP-shaped block (`0x388` bytes, flags at `+0x22c`) was
not observed (U).
