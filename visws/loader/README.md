# vixnt loader

The OS loader for the Visual Workstation 320 and 540 (x86), written to start XP, which the Windows 2000
loaders on the machine's media (`arcldr.exe`, `arcsetup.exe`) cannot. It is a Rust `no_std` 32-bit PE that the PROM (1.1005) starts as an
ARC client. Milestone 1 is a stub: it prints through the ARC console and a log on COM2, waits five seconds and
returns to the PROM. It proves the toolchain, the image form the PROM accepts and the boot path from a disk. The
design, with the milestones to come, is the evidence note `visws-vixnt-loader-design-20261127`.

Milestone 2 adds file reading: the loader reads a file from the boot disk (FAT) by name through the PROM, reads the same file
with ntarc's FAT reader over the raw partition, reads a file from an ISO 9660 CD with ntarc's reader over the raw CD (the
CD is `scsi(0)cdrom(1)fdisk(0)`), and prints the size and CRC-32 of each, with unaligned and short reads. `boot-check` computes
the same numbers on the host and compares.

Milestone 3 loads the boot images and stops short of the kernel. From the boot variables it finds `system32\ntoskrnl.exe` on
`OSLoadPartition`, the HAL beside the loader on the system partition (else in `system32`), and every other DLL the loaded images import
(the boot video, and the debugger transport on XP) in `system32`. It maps each as a PE image in KSEG0, applies base relocations, snaps
the imports of every image against the others, and prints for each its file size and CRC-32, base, entry, export and import counts,
the imports it could not resolve, and the CRC-32 of the image as mapped. An unresolved import is fatal for the kernel path: the loader
lists it and returns status 15. It does not build the loader block and does not jump. `/KERNEL=name` and `/HAL=name` in `OSLoadOptions`
pick other files (`ntkrnlmp.exe`); `/SELFTEST` runs milestone 2's file-layer check instead, and `/M3` milestone 3 (the default path is
milestone 4, below).

Milestone 4 builds the Windows 2000 loader parameter block from the PROM's state and the boot disk: it reads the SYSTEM hive whole,
lists the boot-start drivers from it in load order, loads them and what they import, loads the NLS tables and the OEM font, copies the
PROM's configuration tree, reads the disk signatures, converts the memory list and builds the block, its extension and the module and
driver lists in a heap the kernel keeps. It then prepares the page table and descriptors the kernel starts from and calls the kernel with
the block as the only argument; `/NOJUMP` in `OSLoadOptions` stops after the summary and returns instead. `/BOOTDEVICE=name` replaces the
boot device name in the block (a test hook: the kernel then stops with INACCESSIBLE_BOOT_DEVICE).

Every result here is a run on the `visws540` model in QEMU with the real PROM, not on hardware.

## Sources

The ARC client interface is the public ARC specification 1.2 (Library `arc/arc-specification-1.2.pdf`) and the
measurements of what the PROM does in `visws-vixnt-loader-m0-20261127`. The FAT and ISO 9660 readers are [`crates/arcfw`](../../crates/arcfw/README.md),
used unchanged (`default-features = false`: no MIPS firmware entry). The PE reader is written from Microsoft's published PE/COFF
format; the Windows images' headers, export, import and relocation tables were read as data. No Microsoft loader code, Windows
source, Windows Research Kernel, leaked or SGI source was read. `tools/toolchain/hal-x86/` and `build-hal-x86.sh` set the pattern for linking with
clang's `lld-link`.

## Build and test

```sh
tools/build -w DIR loader-x86      # part of `tools/build check`; builds in the toolchain image and checks the image
```

Run directly, `visws/loader/build.sh OUTDIR [WORKDIR]` keeps the container's home and cargo cache in `OUTDIR/work` unless given one.

The step fails, never skips, when `cargo` or `lld-link` are missing. It builds `DIR/out/loader-x86/arcldrxp.exe` and runs
`tools/toolchain/check-loader-x86.py` on it. The build downloads the crates `-Zbuild-std` needs, as the `ntarc` step does.

`boot-check` boots the image on the model (QEMU with the `visws540` machine; python3, mtools and xorriso on the host). It needs a
flash image whose ARC environment names the file, made with the run tool's `tools/visws-prom-env`:

```sh
tools/visws-prom-env make --prom prom1005.bin --out flash.bin --console g --boot \
  'w2k-disk,LoadIdentifier=arcldrxp,SystemPartition=scsi(0)disk(0)rdisk(0)partition(1),OSLoadPartition=scsi(0)disk(0)rdisk(0)partition(1),OSLoader=\os\visws\arcldrxp.exe,OSLoadFilename=\VISWS,OSLoadOptions=/fastdetect /selftest'
visws/loader/boot-check --qemu qemu-system-i386 --flash flash.bin --loader DIR/out/loader-x86/arcldrxp.exe --out RUNDIR
```

It writes a FAT disk (FAT16; `--fat32` for FAT32) with `\os\visws\arcldrxp.exe` and a 9,973-byte data file `m2test.bin` beside
it, and an ISO 9660 disc (ISO level 1, 7,001-byte `\i386\m2iso.bin`) on IDE 0's second device, presses the PROM's keys (Esc,
`1`, Enter) and checks: the loader's first line on COM2 and on the PROM's console (a hash of a screendump crop); every
`m2` line the loader prints on COM2 against the size, CRC-32, spot-read CRCs and status codes the host computes from the
images; the same lines on the console (a hash of the block); and the PROM showing its Welcome menu again. The loader's own last
COM2 line, `arcldrxp: exit status 0`, is required: the PROM's "Client program exits with a status of 0" text shows in some runs and
not others (probably the Enter key's release answers the "press any key" prompt; not tested), so the check accepts that text or the
Welcome menu on the PROM side and takes the return code from the loader's line (a self-test failure returns the ARC status, nonzero). `--corrupt fat|iso` flips one byte of a data file after the expected values are taken, and the
check then fails (exit 1); `--nocd` boots without the CD, so the loader's own check fails, and the check shows its exit line as `exit status 8`. The keys are timed, not looked for, and the PROM's start-up is known to vary (see
`docs/visws-prom-environment.md` in the run tool); a failed run is worth one rerun.

Milestone 3 has its own mode, which boots the loader from a copy of a Windows disk (any image `qemu-img` reads; the source is
never written) and compares what the loader prints with what the host works out from the same files:

```sh
tools/visws-prom-env make --prom prom1005.bin --out flash.bin --console g --boot \
  'w2k-disk,LoadIdentifier=arcldrxp,OSLoader=scsi(0)disk(0)rdisk(0)partition(2)\os\winnt50\arcldrxp.exe,OSLoadOptions=/fastdetect /m3'
visws/loader/boot-check --m3 --disk w2k-visws540.qcow2 --qemu qemu-system-i386 --flash flash.bin \
  --loader DIR/out/loader-x86/arcldrxp.exe --out RUNDIR
```

It converts the disk to a raw copy in `RUNDIR`, puts the loader beside the HAL as `\os\winnt50\arcldrxp.exe` on the system partition
(`--sys-part`, `--sys-dir`) and boots it. The host reads the kernel, HAL and every imported DLL out of the copy with mtools, parses them
with `hostpe.py` (a second PE reader, `struct` only), predicts the placement from the memory list the loader printed, maps each image
and snaps its imports, and compares every `m3` line the loader prints (file size and CRC-32, base, entry, relocation, export and import
counts, unresolved imports, CRC-32 of the mapped image) and its exit status. `--put NAME=FILE` copies a file into the copy's
`system32` (`--put-sys` into the loader's directory); `--kernel` and `--hal` name the files the flash's `/KERNEL=` and `/HAL=` options
use; `--unresolved NAME,...` states the imports that must be unresolved (none by default); `--corrupt-file kernel|hal` flips a byte of
that file on the copy after the expected values are taken, and the check fails. The loader and `hostpe.py` apply one set of mapping
rules (a section takes the smaller of its raw and virtual size), so agreement shows the two implementations match, and the PE format
decides what is right.

## Layout

| File | Holds |
|---|---|
| `src/main.rs` | the entry, `arc_main`: a stdcall function, so the compiler's `ret $0xc` is the return the PROM expects, the choice between milestone 4 (the default), `/M3` and `/SELFTEST`, the exit line, and the panic handler |
| `src/modules.rs` | the image loader: finds the files, loads them in order, snaps the imports (`Ctx`), and milestone 3's run that prints the `m3` lines |
| `src/boot.rs` | milestone 4: the hive, boot drivers, NLS tables and font; the loader block, module and driver lists and memory list; the jump |
| `src/hive.rs`, `src/bootreg.rs` | a read-only registry hive reader, and what the loader asks of it: boot-start drivers in order, the NLS and font names |
| `src/tree.rs` | the ARC configuration tree copied into the heap, and the disk-signature list |
| `src/heap.rs` | the loader heap the block lives in |
| `src/enter.rs` | the page-table, GDT and IDT changes and the call into the kernel |
| `src/pe.rs` | PE32 headers, mapping, base relocations, exports (by name and ordinal, forwarders) and imports; no allocation, malformed tables are errors |
| `src/place.rs` | free memory from the PROM's descriptor list, first-fit placement, and the check that the KSEG0 alias is mapped |
| `src/arc.rs` | the firmware vector: `Open`, `Close`, `Read`, `Seek`, `GetFileInformation`, `Write`, `GetEnvironmentVariable`, `GetRelativeTime`, `GetChild`, `GetPeer`, `GetConfigurationData` and `GetMemoryDescriptor` as stdcall calls through the pointer at `0x1020` |
| `src/disk.rs` | a raw PROM handle (partition or CD) as ntarc's `Disk` |
| `src/file.rs` | the file layer: a file opened by name through the PROM, ntarc's FAT and ISO volumes on raw handles, and CRC-32 |
| `hostpe.py`, `hosthive.py` | the host's PE reader (`--m3`, `--m4`) and registry hive reader (`--m4`) |
| `m4.py`, `m4kdump.py` | `boot-check --m4`: stopping a guest at the kernel's first instruction, decoding the block and diffing two |
| `src/selftest.rs` | milestone 2's check, run with `/SELFTEST`: the reads, printed as `m2` lines |
| `src/rt.rs` | `_alloca`, which the code generator calls for frames over 4 KiB |
| `src/log.rs` | a writer to the PROM console and the second 16550 |
| `i586-nt-none.json`, `.cargo/config.toml` | the target and the `lld-link` options |
| `build.sh`, `boot-check` | the build step and the boot check |

Memory: no heap until milestone 4's block, which has its own (below). Files are streamed through a 4 KiB stack buffer (a section is read straight into its image, in 256 KiB
pieces), ntarc's volumes take caller-supplied sector buffers (2 KiB each), and the loader's own tables (up to 40 modules, 32 free runs, 64
allocations, 48 boot drivers) live on the stack; the PROM's stack is about 380 KiB (spec appendix A) and the loader's largest frame is roughly 20 KiB (an
estimate, not measured). The images live in the memory the PROM calls free.

Placement (milestone 3): `place.rs` reads the PROM's descriptor list (`GetMemoryDescriptor`), keeps the free descriptors (type 2, or 7
for ARC's own number), merges neighbours and cuts them at 32 MB. It never changes the list: every other descriptor stays as the PROM
gave it, which the spec requires for the graphics banks (type 0x16). An image goes where it was linked, in KSEG0 (an image linked below
2 GB, as both kernels are at 0x400000, at 0x80000000 plus its base, so physical 0x400000), if those pages are free; otherwise at the first
free place at or above physical 0x300000 (the loader's own base). Each image is then written through its KSEG0 alias, so before using
the pages `alloc` reads CR3 and walks the PROM's page tables to confirm that every page's alias is mapped, writable and points at that
frame; the PROM maps 0x80000000 to physical 0..32 MB (observed), so nothing has to change to load. Every allocation records its
descriptor type, and milestone 4 turns them into the kernel's memory list (below). Memory above 32 MB is still not used.

First fit skips the free memory from the kernel's base (page 0x400) to 16 MB while any other place is free, and the kernel is placed
before the SYSTEM hive. XP builds its initial pool (inferred, see the commit) at the 4 MB boundary above the highest page the loader used and needs
about 1.5 MB free from there; with the loader's images up to 12 MB that pool ran over the PROM's GDT and IDT at 13.4 MB and the guest triple-faulted.
SGI's loader leaves that range alone as well: the images that do not fit below the kernel are above 16 MB, and a hive too big for 1 MB
(the free run at page 0x100) is right after the kernel image, where this loader now puts it too (observed on the model with a 2.3 MB
hive). `boot-check --m5 --grow-hive BYTES` pads the disk copy's hive to test this, and the diff requires the kernel at its link base.

The target is i586 because the PROM enters with CR4 clear: SSE would fault. It is a custom target with MinGW-flavoured
code generation (`i586-pc-windows-gnu`) so that LLVM's 64-bit division calls the `compiler_builtins` helpers, not the MSVC
runtime's `__aulldiv`, which the link has no way to find.

## What the PROM did (observed on the model, PROM 1.1005)

| Question | Answer |
|---|---|
| Image form | A normal MZ PE from `lld-link` starts at `ImageBase` plus the entry RVA. So do two headerless forms (the COFF header at offset 0, as the shipped loaders have: first section at RVA 0x1000 or at RVA 0). The loader ships as the plain PE |
| Image base | 0x300000 (the base the shipped loaders use) and 0x500000 both ran |
| Console | `Write` to file id 1 works with no `Open`. `Write` to ids 0, 2 and 7 returns status 4 (EBADF). `Open("video()", 1)` gives id 3, which also writes. `Write` returns the full count |
| Line endings | A bare LF moves to the next line at column 0. A bare CR returns to column 0. The loader writes CR LF anyway |
| Variables | `GetEnvironmentVariable` is case-insensitive and keeps the `;` of a multi-valued variable (`OSLoadOptions` reads `/fastdetect;`). `argv[1..]` has the variables without it |
| Return | `ret $0xc` with status 0: the PROM prints "Client program exits with a status of 0 / Press any key to continue" and goes back to its Welcome menu after a key. A loader that returns at once showed only the Welcome menu on a screendump taken a second later, as if the Enter key's release had answered the prompt (a guess, not tested); hence the five seconds |
| Clock | `GetRelativeTime` ticks in seconds on the model, so the wait ends |
| COM2 | The loader's 16550 writes at 0x2f8 reach QEMU's second serial port, with the PROM on the display |

Not done: the PROM's behaviour for images above 0x400000, `Open` modes other than 0 and 1, and anything on
real hardware.

## What the PROM did on file reads (observed on the model, PROM 1.1005; milestone 2)

| Question | Answer |
|---|---|
| Open by name on FAT | `scsi(0)disk(0)rdisk(0)partition(1)\os\visws\m2test.bin`, mode 0, works; `GetFileInformation` gives start 0 and end = the file size, so the size is `end - start` |
| Raw handles | `Open` of a `partition(n)` and of `scsi(0)cdrom(1)fdisk(0)` in mode 0 works; `GetFileInformation` gives start 0 and end = the device's size in bytes (the partition's 512-byte sectors times the count; the CD's image size) |
| Unaligned reads | `Seek` plus `Read` at byte 1001 for 3,333 bytes through the PROM by name, through ntarc's FAT reader on the raw partition, and through ntarc's ISO reader on the raw CD all return the exact bytes (CRC-32 equals the host's); so do raw reads of 77 bytes at 1,001 on the partition and 3,001 at 40,965 on the CD |
| Short read at the end of a file | 300 bytes asked at 100 from the end: status 0, count 100 |
| Raw read past the end of the device | 300 bytes asked at 100 from the end: status 17 and count 0, on the partition and on the CD |
| Missing file | status 14 |
| Read-write open of a FAT file (mode 2) | **status 0** on both the FAT16 and the FAT32 disk made here, which differs from status 21 recorded in the milestone 0 survey on the Windows 2000 disk (not explained; the loader never writes) |
| FAT32 | ntarc's FAT32 reader and the PROM's by-name open agree with the host on the 64 MiB FAT32 disk (`--fat32`; the console-block hash is skipped there, as it holds the FAT16 disk's raw-read CRC) |

Not done: directory opens and `GetDirectoryEntry`, the PROM serving files by name on the CD (not tried), partitions beyond the first,
NTFS, long names, large files (the biggest read is 4 KiB at a time), and anything on real hardware.

## Milestone 3 results (observed on the model, PROM 1.1005)

Windows 2000 SP4 stand-alone upgrade disk for the `visws540` (C: FAT16 `\WINNT`, D: FAT `\os\winnt50`, the layout of the milestone 0
survey), and XP SP3's kernel and debugger transport placed in its `system32`. Both file systems are FAT, so the file layer needed no
NTFS reader.

| Run | Module | File bytes | Base | Exports (named) | Imports resolved / unresolved |
|---|---|---|---|---|---|
| W2K | `ntoskrnl.exe` (linked 0x400000, 25,813 relocations) | 1,694,976 | 0x80400000 | 1,224 | 74 / 0 |
| | `hal.dll` (SGI's, linked 0x80010000, 2,442) | 148,960 | 0x8030c000 | 98 | 112 / 0 |
| | `BOOTVID.dll` (148) | 10,176 | 0x80331000 | 11 | 8 / 0 |
| XP kernel | `ntoskrnl.exe` (XP SP3, 29,989) | 2,188,928 | 0x80400000 | 1,487 | 79 / 3 |
| | `hal.dll`, `BOOTVID.dll` | as above | as above | | 112 / 0, 8 / 0 |
| | `KDCOM.dll` (XP's, 141) | 7,040 | 0x80334000 | 8 | 15 / 0 |

The W2K kernel imports the HAL and the boot video only; XP's also imports `KDCOM.dll`, which the loader finds from the import table. The
three XP kernel imports that SGI's HAL does not export are `KeAcquireInStackQueuedSpinLock`,
`KeAcquireInStackQueuedSpinLockRaiseToSynch` and `KeReleaseInStackQueuedSpinLock`, the three the earlier experiments found by static
reading; the loader and the host both list exactly those, and the loader returns status 15. With XP's `ntkrnlmp.exe` (`/KERNEL=`) and the HAL
under another name in `system32` (`/HAL=`, so the beside-the-loader lookup fails and falls back) the same three are missing (84 resolved, 3 not). No
export of any of these images is a forwarder. A missing `KDCOM.dll` gives status 14, with its eight imports listed as unresolved.

All four modules land low: the kernel at physical 0x400000, the rest first-fit from the end of the loader's own range (the PROM lists
0x300000 to 0x30c000 as the loaded program). The PROM's list at entry is 22 descriptors with 5,936 free pages below 32 MB in five runs
(printed on COM2 as `m3 mdl` lines), the same types and ranges the milestone 0 capture names.

Not done: NTFS; image sections' protection and discardable-section handling; delay-load and bound imports (a bound import table is
overwritten by the snap); a placement above 32 MB; the Setup path from the
CD; anything on real hardware.

## Milestone 4: the loader block

Everything below was observed on the `visws540` model in QEMU with PROM 1.1005 and the Windows 2000 SP4 disk (the archived
stand-alone upgrade disk of the milestone 3 results), and compared with what SGI's own `arcldr.exe` builds on the same disk and PROM,
stopped at the kernel's first instruction. Nothing was read from Microsoft's loader code: the layouts are the public ones, the
rules below are what SGI's block shows.

What the loader builds, and the rule behind each part:

| Part | What it does |
|---|---|
| Hive | `OSLoadPartition` + `OSLoadFilename` + `\system32\config\system`, read whole into pages typed 19 (registry data) at 1 MB if free. A hive whose two sequence numbers differ (a log to replay) is refused. Each key node's volatile subkey count is zeroed and its list set to nil, as SGI's block shows; the word at node `+0x44` (a scratch field of the format) is left alone: SGI changes it, and the kernel started without that |
| Boot drivers | The current control set's services with `Start` 0, plus the boot volume's file system driver (`Fastfat` for FAT) whatever its `Start` says, with no tag and error control 3. Sorted by the group's place in `ServiceGroupOrder`, then the tag's 1-based place in the group's `GroupOrderList`, then hive order. The file path is the `ImagePath` value (its length includes the NUL, as SGI's) or `System32\Drivers\NAME.sys`; the registry path is `\Registry\Machine\System\CurrentControlSet\Services\NAME`. This gives the 15 drivers of SGI's list in its order |
| Images | Kernel, HAL (beside the loader), boot video, then each boot driver followed by the images it imports (found in the importer's directory, else `System32`, else `System32\Drivers`). Pages are typed 9 (kernel), 10 (HAL and imported images) and 11 (drivers). The entry is the 0x48-byte `LDR_DATA_TABLE_ENTRY` with flags `0x4000` (plus `0x4000000` when a boot driver imports the image), the optional header's checksum, and a load count of one per importer plus one for the kernel, HAL and boot drivers. A boot driver is listed by its file name, any other image by its NT path |
| NLS and font | The ANSI and OEM code pages and the case table named by `CodePage\ACP`, `OEMCP` and `Language\Default`, as one run of pages (type 21); `CodePage\OEMHAL`'s `vgaoem.fon` from `\Fonts` into the heap, with `OemFontFile` pointing at the first RT_FONT resource of the NE file |
| Tree | Copied node by node from the PROM (`GetChild`, `GetPeer`, `GetConfigurationData`); the record, data and identifier are the PROM's bytes |
| Disks | For each rigid disk in the tree (`scsi(a)disk(c)rdisk(d)`) the first sector of `...partition(0)`: the signature at `0x1b8`, the checksum (the two's complement of the sum of the 128 dwords) and a flag for the boot signature |
| Memory list | The PROM's descriptors pass on unchanged; type 8 becomes `0x16` and 7 becomes free (never seen on this PROM); free memory is split around what the loader took, which keeps its type. The heap (32 pages, type 7) is at physical 0x62000, the stack (8, type 8) after it, the PCR and shared-data pages (2, type `0x11`) and the task-state pages (3, type `0x14`) just below the kernel |
| Block | `0x68` bytes and a `0x28`-byte extension (size, profile status 2 and docking state 3 as SGI's block has them, the kernel's own major and minor OS version), names from the boot variables (`OSLoadPartition` as `ArcBootDeviceName`, `X86SystemPartition` as `ArcHalDeviceName`, `\WINNT\`, `\`), `OSLoadOptions` verbatim |
| Entry | The PROM's page directory stays; the table behind entry `0x3ff` is cleared and given the PCR page at `0xffdff000` and the shared-data page at `0xffdf0000`; the KSEG0 alias of free memory, the loader's image and stack, and the PROM's temporary memory below 16 MB is unmapped; GDT entries `0x28` and `0x30` are rebased and GDTR and IDTR reloaded with their KSEG0 aliases; then `call` with the block as the one argument |

`boot-check --m4` boots SGI's loader and ours on copies of the same disk (each on its own qcow2 overlay of one raw copy, which holds
`arcldrxp.exe` for ours), holds each at the kernel's first instruction with a gdb hardware breakpoint (`m4kdump.py`), saves registers and
the first 32 MB of memory through QMP, decodes both (`m4.py`: the block and everything it reaches), and prints one row per field:
offset or name, ours, SGI's, and a verdict. `equal` and `expected` (a difference with the rule named in the row) pass; `DIFFERENT`
fails the check. Some checks are against the files rather than SGI's block: the hive, NLS tables and font in memory against the disk
files, every image against the host's own mapping at its own base (`hostpe.py`, the relocations applied and imports snapped), and
the boot-driver list against the host's reading of the hive (`hosthive.py`).

```sh
tools/visws-prom-env make --prom prom1005.bin --out flash-sgi.bin --console g --boot w2k-disk
tools/visws-prom-env make --prom prom1005.bin --out flash-ours.bin --console g --boot \
  'w2k-disk,LoadIdentifier=arcldrxp,OSLoader=scsi(0)disk(0)rdisk(0)partition(2)\os\winnt50\arcldrxp.exe,OSLoadOptions=/fastdetect'
visws/loader/boot-check --m4 --disk w2k-visws540.qcow2 --qemu qemu-system-i386 --flash flash-ours.bin --flash-sgi flash-sgi.bin \
  --loader DIR/out/loader-x86/arcldrxp.exe --out RUNDIR           # the field-by-field diff; --tamper must exit 1
visws/loader/boot-check --m4-boot --disk ... --flash flash-ours.bin --loader ... --out RUNDIR      # the desktop is reached
# the same with a flash whose OSLoadOptions add /bootdevice=scsi(0)disk(0)rdisk(7)partition(1): the kernel must stop
visws/loader/boot-check --m4-boot --expect-stop --disk ... --flash flash-bad.bin --loader ... --out RUNDIR
```

Results (2026-11-27, the `visws-gfx-rebase` QEMU build of 2026-11-26 (tip `f509a76d732` in the milestone 0 notes, not re-checked), PROM 1.1005, SP4 disk): the diff has 176 rows, 140 equal, 36
expected-difference, 0 `DIFFERENT`. The 36 are: ESP (stack depth) and EBX (leftover); the six list-head links and the five block
pointers to heap objects (the heap is elsewhere); the page counts of free memory, of the type-4 loader image (ours is smaller than SGI's)
and of the heap; and the 20 module bases other than the kernel's (placement). `--tamper` (one bit flipped in our `ArcBootDeviceName`
before the diff) gives one `DIFFERENT` row and exit 1. `--m4-boot` reaches the Windows 2000 desktop with the Getting Started dialog
and the taskbar, and `winmsd` there (run by keystrokes, not part of the check) shows `System Model SG540`, `BIOS Version PROM Version
1.1005.SGI` and Windows 2000 SP4 build 2195, the same as under SGI's loader (284 pixels of 307,200 differ, the numbers that vary).
With `/bootdevice=` naming a disk that is not there the kernel stops with `STOP: 0x0000007B INACCESSIBLE_BOOT_DEVICE`, and `--expect-stop`
requires that screen.

Not done: the XP shape (the extension is 0x28 bytes; XP's is 0x40), the Setup block, NTFS (the boot file system driver is Fastfat
only), a hive with a pending log (refused), the hardware profile and last-known-good choices (the current control set is used), a
boot device given as `signature(...)`, partitions the loader cannot read (a second disk's names are not tried), memory above 32 MB, the
identity map's removal (SGI's block keeps it too), and anything on real hardware. The kernel's first instruction is the diff's
stop: nothing after it was compared with SGI's boot except that both reach the same desktop.

## Milestone 5: the Windows XP loader block

XP SP3's kernel starts through the same loader. The kernel's release picks the block's layout (`boot.rs` `Layout`, `xp.rs`): a
kernel whose image says 5.1 gets XP's 0x40-byte extension, any other the Windows 2000 one. The rest of the block, the module
and driver lists and the memory list are built as for Windows 2000, and SGI's loader builds the same for XP's kernel, which the diff shows.

What the XP kernel reads from the extension, from its own code (read as data with `objdump`; nothing from Microsoft's loader):
it tests the extension's size against 0x40 before using the words from `+0x3c` (the network boot block) and, on another path, `+0x24`;
it reads `LoaderPagesSpanned` at `+0x28` and the headless block pointer at `+0x2c` with no size test, so the Windows 2000 extension
of 0x28 bytes leaves them to whatever follows it in the heap. XP rounds `LoaderPagesSpanned` up to 4 MB as the boot image's size.
Our extension is 0x40 bytes, with `+0x28` the end page of the highest page the loader placed (0x6b0 here) and every other new word zero.
SGI's loader, given the XP kernel, writes the Windows 2000 shape: `Size` 0x28, version 5.0 (not the kernel's 5.1), and the words
after it are the next heap objects (`+0x28` held 0x800870a8, `+0x2c` a heap address, so the kernel saw a headless block and
a boot image of 116 MB). Not built: XP's Setup loader block (0x388 bytes against Windows 2000's 0x32c, its flags at `+0x22c`
against `+0x218`), the XP loaded-image entry beyond 0x48 bytes, SP1-and-later fields other than `LoaderPagesSpanned`.

**The three imports.** XP's kernel imports three routines SGI's `halborg.dll` does not export (`KeAcquireInStackQueuedSpinLock`,
`KeAcquireInStackQueuedSpinLockRaiseToSynch`, `KeReleaseInStackQueuedSpinLock`). With the stock HAL our loader lists exactly those three
unresolved and returns status 15 before it builds anything (`boot-check --m3` with `--unresolved`), as SGI's returns status 7. The
loader does not make the imports up: the boot below uses a copy of the HAL with the three routines added and the queued-lock slot at
the control block offset XP uses (0x418, not 0x3bc), made with the earlier experiment's patch scripts
(`visws-xp-hal-reference-20261125`), with the new section on its own page (see the stop below). That HAL is an experiment artifact, in
scratch only; the HAL that vixnt builds exports them itself.

**The disk.** No installed XP disk exists, so the check uses the Windows 2000 SP4 `visws540` disk with the XP SP3 kernel as
`ntoskrnl.exe`, XP's `kdcom.dll`, `ntdll.dll`, `smss.exe`, the storage drivers (`disk`, `classpnp`, `partmgr`, `mountmgr`, `ftdisk`,
`dmio`, `dmload`, `fastfat`, `wmilib`), the patched HAL beside the loader and the earlier experiment's boot video patch (XP's
`VidResetDisplay` takes an argument). The registry is Windows 2000's. XP's files come from the XP SP3 CD's `I386` (compressed
files expanded with the earlier experiment's `lzxcab.py`); nothing from the CD's setup data was read.

`boot-check --m5` is `--m4` with the extension row replaced; `--m5-boot` boots the disk, stops the guest at the kernel's bug check
routine with gdb (`m5kdump.py`; the call target inside `KeBugCheckEx`, which a double fault calls directly), reads the code and
parameters off the stack, lets the stop screen draw, and takes a screendump. With `--flash-sgi` it does the same under SGI's loader and
requires the same code and parameters (addresses aside); `--expect-bugcheck` names the code a negative boot must stop with.

```sh
tools/visws-prom-env make --prom prom1005.bin --out flash-sgi.bin --console g --boot w2k-disk
tools/visws-prom-env make --prom prom1005.bin --out flash-ours.bin --console g --boot \
  'w2k-disk,LoadIdentifier=arcldrxp,OSLoader=scsi(0)disk(0)rdisk(0)partition(2)\os\winnt50\arcldrxp.exe,OSLoadOptions=/fastdetect'
visws/loader/boot-check --m5 --disk xp-hybrid.raw --qemu qemu-system-i386 --flash flash-ours.bin --flash-sgi flash-sgi.bin \
  --loader DIR/out/loader-x86/arcldrxp.exe --out RUNDIR --kernel ntoskrnl.exe       # --tamper must exit 1
visws/loader/boot-check --m5-boot --disk ... --flash flash-ours.bin --flash-sgi flash-sgi.bin --loader ... --out RUNDIR --kernel ntoskrnl.exe
# a flash whose OSLoadOptions add /bootdevice=scsi(0)disk(0)rdisk(7)partition(1)
visws/loader/boot-check --m5-boot --expect-bugcheck 0x7b --disk ... --flash flash-bad.bin --loader ... --out RUNDIR --kernel ntoskrnl.exe
```

Results (2026-11-27, the `visws-gfx-rebase` QEMU build of 2026-11-26 20:58, PROM 1.1005, the XP test disk above with the experiment's
patched HAL):

| Check | Result |
|---|---|
| `--m5`, SGI's loader against ours, at the kernel's first instruction (0x805eaabf) | 189 rows: 146 equal, 43 expected-difference, 0 `DIFFERENT`, exit 0 ([the diff](../../docs/notebooks/visws/xp-block-diff-20261127.txt)) |
| `--m5 --tamper` (one bit of our boot device name) | 145 equal, 43 expected, 1 `DIFFERENT`, exit 1 |
| `--m5-boot --flash-sgi`, both loaders | both stop with `STOP: c000021a` (bug check 0x4C), the session manager ended with 0xc0000005, the same parameters under both ([ours](../../docs/notebooks/visws/xp-our-loader-stop-c000021a-20261127.png), [SGI's](../../docs/notebooks/visws/xp-sgi-loader-stop-c000021a-20261127.png)); exit 0 |
| `--m5-boot --expect-bugcheck 0x7b` with `/bootdevice=` naming a disk that is not there | `STOP: 0x0000007B (0xFD6E2524, 0xC0000034, 0, 0)` INACCESSIBLE_BOOT_DEVICE ([screen](../../docs/notebooks/visws/xp-our-loader-stop-7b-20261127.png)); exit 0 |
| `--m3` with the stock `halborg.dll` and the XP kernel | the three queued-lock imports unresolved, status 15, as the host predicts |
| Milestone 4 on the Windows 2000 disk with this build | `--m4` 176 rows, 140 equal, 36 expected, 0 `DIFFERENT`, as before; `--m4-boot` reaches the desktop |

The 43 expected rows: ESP and EBX; the GDT's task-state base; the six list-head links and five block pointers to heap objects; the free,
loader-image and heap page counts; the 20 module bases other than the kernel's; the two frames of the PCR and shared-data pages (all
as for Windows 2000); and three rows of the extension. The extension rows: `Size` (ours 0x40, SGI's 0x28, because XP's kernel tests
for 0x40); `MinorVersion` (ours 1, the kernel image's, SGI's 0 for any kernel); `LoaderPagesSpanned` (ours the end page of the highest
page the loader placed, SGI's a heap address, the next object after its short extension). Every other word, the block, all 22
modules with their flags and load counts (the kernel 21, the HAL 18; the rules of milestone 4 hold for XP unchanged, with `KDCOM.dll` imported by the
kernel alone), the 15 drivers, the configuration tree, the hive, NLS tables and font are equal.

**Where XP stops.** On this Windows 2000 disk the XP kernel ends in the session manager with `0xC000021A` under both loaders, XP's
`smss.exe` on a Windows 2000 registry. That is the limit of this test disk, not of the loader: a real XP SP3 install transplanted onto
a visws540 disk (`visws-xp-transplant-20261127`, HAL and boot video as above) reaches its desktop through this loader with its own
SYSTEM hive (format 1.5, lh leaves, a big-data value; 2.9 MB), see "A real install" below.

The first runs double-faulted (0x7F) before the session manager, under both loaders. The cause was the test HAL: the patch added its
stub section on the page that holds the end of the HAL's last discardable section, and XP freed that page with the HAL's start-up
code, so the next spin lock took a page fault on the stub, the fault took a lock again, and the stack ran out. With the section on a
page of its own the fault is gone. The evidence's `patch_hal_pagealigned.py` makes that change.

The patch appends its `.xpstub` section at RVA 0x244c0, four bytes after the end of the HAL's last discardable section, `.reloc` (RVA 0x244bc).
Observed in a dump at the stop: the HAL's pages from `0x80371000` unmapped and about 49 nested page-fault frames of 0xEC bytes, the lowest
one's EIP the stub's entry `0x803764C0`, until the 12 KB kernel stack ran out. Observed with a write watch on the page table entry of
`0x80376000`: the kernel's routine that frees initialisation pages zeroed it. That the free routine takes a partly used last page is read from
the observation, not from its code. The earlier experiment (`visws-xp-desktop-20261126`) did not fault on the same disk with unaligned stubs.
That disk and this one both double-fault on today's QEMU build and on one of 2026-11-26 12:16; the build that experiment used (of 2026-11-26 00:14) is gone, so why
it survived is not known.

Not done or not verified: any measurement with a different `LoaderPagesSpanned`; the
Setup path and the XP CD; a real XP install's registry and drivers; NTFS; more than 32 MB of memory; uniprocessor `ntoskrnl.exe` (the
multiprocessor kernel is the one tested, as in the earlier experiment); and everything on hardware.

### A real install (placement of a stock hive)

An XP SP3 installed on a PC machine (`-M pc`) from the CD, then given the visws540 disk layout, SGI's HAL with the three exports and the
experiment's boot video, XP's multiprocessor kernel as `ntoskrnl.exe` and four registry edits (the recipe is in the evidence note
`visws-xp-transplant-20261127`; no disk is archived). Its SYSTEM hive is 2.9 MB, format 1.5, with `lh` subkey lists and a big-data value.

| What | Result |
|---|---|
| Hive through this loader before the placement change | 0x80313000, the kernel's base; the kernel relocated to 0x805cf000 and the processor shut down in its start-up |
| After | kernel at 0x80400000, hive at 0x80628000, modules from 16 MB up: the XP desktop (Bliss, taskbar), `System`, `smss`, `csrss`, `winlogon`, `services`, `lsass`, five `svchost`, `Explorer` and others running in a memory dump |
| The reader | `lh` leaves were read already (`sub_offsets`); big-data values are never asked for (the loader reads a few small values), so it needed no change |
| SGI's loader on the same hive | status 14 ("SYSTEM is missing or corrupt"): it reads format 1.3 only. Its side of the diff uses the compact 1.3 version of the same registry |

`--m5` with the compact hive on the real install (both loaders): 195 rows. The three rows the Windows 2000 disk does not have are SGI's
`biosinfo.inf` (48,044 bytes, the extension's INF image at `+0x1c` and its size at `+0x20`, and the registry-type pages that hold it,
12 pages): this loader does not pass it and the desktop is reached without it. Nothing was compared beyond the kernel's first instruction.

