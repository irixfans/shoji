# SGI ARCS against what NT 4.0 MIPS uses: interface specification for a little-endian PROM

Analysis, no code. Question: for a clean-room little-endian rewrite of the O2 (IP32) and Indy
(IP22/IP24) PROMs that behaves like SGI's PROM but boots Windows NT 4.0 for MIPS, where does SGI's
ARCS differ from the ARC interface NT's loaders use, and what must the rewrite do about each
difference. Nothing is implemented.

**Status: independently reviewed twice** ([review-arcs-vs-nt-arc.md](review-arcs-vs-nt-arc.md)). Neither
reviewer wrote the document. The first review re-derived the call set, descriptor, console, restart and
byte-order claims from the shipped images and its corrections are folded in. The second review rechecked
those corrections and the call counts, and corrected the errors listed at the end of that file. Its
evidence: the NT side from `SETUPLDR`, `ARCINST.EXE`, `NTOSKRNL.EXE` and the unpacked `OSLOADER.EXE` on
`NTWKS40A.iso` (the `SETUPLDR`, `NTOSKRNL.EXE` and `OSLOADER.EXE` hashes match REQ), the SGI side from the O2 PROM 4.18 (`11230c35...`) and, for the type
names, the Indigo2 5.3 Rev E image, the 13, 14 and 13 distinct calls and the read and seek statistics from
the raw magnum trace logs rather than the trace note, and the spec numbers from ARC 1.2. Claims that rest
only on the chips pages, the REQ note's Ghidra reading, hardware or bus behaviour, and the experiments in
section 12 keep their grades and were not re-derived.

The comparison is call by call (section 3), structure by structure (sections 2, 4, 5, 6), then the
environment, loading, console, restart and byte-order consequences (sections 7 to 11). Section 12
ranks what is still open and names the smallest experiment for each.

## Grades and sources

**E** established: read in a listing, a published specification or a trace, with the place named.
**I** inferred: a reading built from names, call shapes or a sibling. **U** unknown. "E (Jazz)" means
observed in the NT 4.0 boot trace on QEMU `magnum` under Microsoft's own PROM.

| Tag | Source |
|---|---|
| ARC | ARC specification 1.2, Library `cache/arc/arc-specification-1.2.pdf` (printed page equals PDF page) |
| TRACE | [magnum trace](spike-magnum-arc-trace.md), with [excerpts](magnum-trace/) |
| REQ | [NT requirements note](nt4-mips-requirements.md) (Ghidra reading of the shipped NT binaries) |
| P32 | chips `e979bc51`, `platforms/ip32/prom-software.md` (O2 PROM 4.18); questions page `questions/ip32-prom-software.md` same commit |
| P22 | chips `b15b82d8`, `platforms/ip22/prom-software.md` (Indigo2 5.3 Rev E) |
| P20 | chips `d4953ad9`, `platforms/ip20/prom-software.md` (Indigo 4.0.5D) |
| ENV32, ENV22, IN32, IN22 | chips `a263b014`, `platforms/ip32/prom-environment.md`, `platforms/ip22/prom-environment.md`, and the two `prom-console-input.md` pages (facts graded from IRIX source on these pages are owner-cleared; used here only for layouts and defaults) |
| BO | chips `a3382059`, `software/firmware/byte-order.md` |
| VW | chips `37965329`, `software/visws/boot-path.md` (SGI's own LE ARC firmware for NT on x86; also `firmware.md` `b0c0f1a8`) |
| K27 | chips `3eaf066d`, `software/kernel/ip27/readings/IP27-unix.md` (only for the 64-bit block) |
| B-P32 | my own disassembly of the shipped O2 PROM 4.18 image (sha256 `11230c35...`, the one P32 describes); addresses are the run-time addresses P32 uses (text is file offset plus `0x80ff6d00`, read-only data `0x80ff6cf8`; first-stage code at `0xbfc...` flash addresses; section 13) |
| B-P22 | same method on the Indigo2 5.3 Rev E image (sha256 `7b3eb338...`) |
| B-SL | my disassembly of NT's `SETUPLDR` (MIPS LE ECOFF, sha256 `2b0b64ea...`, the file the trace used) |

chips was fetched before reading; `origin/main` was `d4953ad9`. The cited pages are at the commits
shown. P32, P22, P20 and BO are reviewed readings per the plan; the new facts marked B-... are from the
disassembly listed in section 13 and were checked against the images by both reviews, except the items the
review lists as not verified.

Names of nodes or identifiers proposed here are placeholders for the owner to decide.

## 1. Summary

Eleven findings drive the rewrite. Each is expanded below.

1. **The block and vector shape already match what NT reads.** SGI's SPB is at `0x1000` with the
   same field offsets as ARC; vector length `0x8c` (35 slots) covers every call the NT 4 loaders
   make except `GetDisplayStatus`, which `SETUPLDR` skips when the vector is that short and then
   uses 80 by 25 (section 2, 3.3). VisWS's own NT 4 and Windows 2000 loaders (x86 builds) read a block of the same
   shape, with the vector at `0x1200`, not `0x1800` (E, BO).
2. **Component class and type numbers differ.** SGI inserts a Memory class at 3, so Adapter,
   Controller and Peripheral are each one higher than ARC; the SGI type numbers shift as well, and the
   O2 PROM adds a ternary-cache type, so IP22 and IP32 disagree with each other too. NT matches on
   ARC's numbers. The rewrite builds the tree with ARC 1.2 numbers and keeps SGI's strings (section 4). A CD-ROM's peripheral must be the ARC floppy-disk type under the CDROM controller (section 4.2).
3. **Memory descriptor type numbers differ.** SGI orders FreeContiguous before FreeMemory, so its
   free type (3) is NT's "bad" and its loaded-program type (5) is NT's firmware-temporary. The rewrite
   emits ARC 1.2 numbers. NT needs at least one `LoadedProgram`, not exactly one, and does not need the list sorted (section 5).
4. **SGI's PROM shows no sign of reading FAT, ISO 9660 or MBR (I).** Its only on-disk format is the SGI volume header
   (and network boot). NT's loaders need `Open`, `Seek`, `Read` on `partition(n)` of an MBR disk and
   the PROM itself must load `osloader.exe` from a FAT system partition and `setupldr` from an ISO 9660
   CD. This is the largest new component (sections 3.2, 7, 8).
5. **`partition(0)` and numbering differ.** by the document's reading (I), SGI's `partition(0)` is the root slice and `partition(8)`
   the volume header; ARC's `partition(0)` is the whole disk and `partition(n)` the nth MBR entry.
   The rewrite chooses by what is on the disk (section 7).
6. **Console: SGI's parser already accepts 8-bit CSI (`0x9b`) and 7-bit `ESC [`, but ignores SGR
   colours 30 to 47** (E, B-P32). NT's loaders send colours through 8-bit CSI. Add colour or
   reverse-video mapping. Pre-open console FileIDs 0 and 1 before every `Execute`, since setupldr and arcinst use them as literals, and deliver `0x9b` input, since setupldr's key reader tests for that byte (section 9).
7. **Boot variables.** SGI's lookup is case-insensitive like ARC's (E, B-P32), so `CONSOLEOUT` finds
   `ConsoleOut`. NT wants `OSLOADER` to be a full device path whose directory becomes the HAL path;
   SGI's convention is a bare file name appended to `SystemPartition` (I); the Indy's fixed-size NVRAM
   fields cannot hold an NT path (section 6).
8. **Loader acceptance flips.** SGI loads little-endian ECOFF and refuses to run it ("opposite
   endian"); the rewrite must run little-endian and refuse big-endian instead (section 8).
9. **Four structures are built with byte-order-dependent code** in SGI's PROM: the cache key,
   the component version word, the `LARGEINTEGER` pair and the flash segment checksums (section 11).
10. **The trace shows no firmware call after `FlushAllCaches`,** observed only with HALFXS on Jazz. The shipped HALSNIP and HALSNI4X call the private vector from `HalReturnToFirmware`, so restart is a design choice for the planned HAL. SGI patched the five termination vector entries to flash routines, so the HAL can
    still call them (section 10).
11. **The Indy cannot meet NT's RAM rule with the stock memory map** (RAM at 6 MiB); that is a
    hardware question the PROM cannot answer (section 12, item 2).

Call counts (section 3): In the trace NT calls **19** distinct vector entries across `osloader`, `setupldr` and
`arcinst`. Against SGI's implementation: **11 carry over unchanged**, **7 need a semantic change**,
**1 is new**. For `osloader` alone (13 entries): 8 unchanged, 5 changed, 0 new. The three
program-start entries (`Load`, `Invoke`, `Execute`) are called by the firmware, not by NT, and all
three change.

## 2. System Parameter Block

ARC layout: ARC p.51-52. Jazz values: TRACE 4.1. SGI values: P32 "ARCS vectors and the system
parameter block", P22 same heading, P20 same, BO "ARC parameter block and vectors", VW "hand-off
block".

| Offset | Field | ARC 1.2 | SGI IP32 / IP22 / IP24 (32-bit) | SGI IP20 | Jazz (NT works) | VisWS 1.1005 | What NT reads | Rewrite |
|---|---|---|---|---|---|---|---|---|
| 0x00 | Signature | `0x53435241` | same | same | same | same | not tested by `SETUPLDR`, `OSLOADER` or `ARCINST`: no use of the constant, and no read at `+0` through `0x80001000` (E, B-SL and the same scan of the other two) | store the same integer, so little-endian memory holds the bytes `ARCS` |
| 0x04 | Length | bytes in the block | `0x48` | `0x48` | `0x3c` (1 adapter) | `0x48` | not read by any of the three (E, same scan) | keep `0x48` |
| 0x08 | Version | 1 | 1 | 1 | 1 | 1 | `SETUPLDR` reads it as a halfword and passes when it is above 1, or 1 with revision at least 2 (E, B-SL `0x806062c4`-`0x806062e4`); `OSLOADER` and `ARCINST` never read it | keep 1; halfword store |
| 0x0a | Revision | 2 | 10 | 10 | 2 | 10 | read by `SETUPLDR` with the version; SGI's 10 passes (E, B-SL) | keep 10; halfword store (section 11) |
| 0x0c | RestartBlock | pointer or 0 | 0 | 0 | 0 | later non-zero (VW) | `OSLOADER` formats the CPU identifier "Pr x/y, Fp x/y" when it is 0; kernel copies it into the PRCB (E, REQ 1.1, 4.6) | 0 (restart not supported), as SGI |
| 0x10 | DebugBlock | pointer or 0 | 0 | 0 | 0 | 0 | not read | 0 |
| 0x14 | GEVector | handler | PROM RAM handler (`0x810175c0`) | `0xbfc06ab0` | `0x8000fa30` | not written | not read (E, TRACE 4.1; kernel installs its own) | point at the PROM's handler |
| 0x18 | UTLBMissVector | handler | `0x810176b8` | `0xbfc06b84` | `0x8000fa30` | not written | not read | same |
| 0x1c | FirmwareVectorLength | bytes | **`0x8c`** (35) | **`0x88`** (34) | `0x94` (37) | `0x8c` | loaders call `FlushAllCaches` only if length is above `0x88`; `GetDisplayStatus` only if the version test above passes and the length is above `0x90` (E, REQ 4.1; B-SL `0x806062b4`-`0x80606308`) | `0x8c` (see 3.3) |
| 0x20 | FirmwareVector | pointer | `0xa0001800` | `0xa0001800` | `0x8000103c` | `0x1200` | read, then every call indexes it (E) | `0xa0001800`, inside the SPB page |
| 0x24 | PrivateVectorLength | bytes | `0x34` (13) | `0x28` (10) | `0x18` (6) | `0x3c` (15) | not read by NT 4 loaders or the shipped MIPS HALs; HALSNIP calls it (REQ 4.6) | `0x34`, keep SGI's 13 |
| 0x28 | PrivateVector | pointer | `0xa0001c00` | `0xa0001c00` | `0x8000128c` | `0x1300` | not read | `0xa0001c00` |
| 0x2c | AdapterCount | count | 0 | 0 | 1 (EISA, vector of 19) | 0 | not read | 0 |
| 0x30.. | adapter descriptors | 12 bytes each | none; `0x48` leaves room for two (I) | none | one at `0x30` | none | not read | none |

Notes.

* **Where it must be readable.** The loaders read it through KSEG0 at `0x80001000` (REQ 4.1). SGI
  builds it through the uncached alias `0xa0001000`; both name physical `0x1000`. Writing through the uncached alias means cached readers need no
  flush; a rewrite that builds it through KSEG0 must write the lines back (I).
* **The block sits in memory page 1**, which the descriptor list types as SPB (type 1, same number in
  both schemes). The vectors (`0x1800`, `0x1c00`) are in that same page, so NT preserves them.
* **Vector contents are in RAM** (copied from ROM tables at start, only when a ROM word is non-zero,
  E, P32/P22). Only the five termination entries are replaced by flash routines (section 10).
* **64-bit variant.** The IP30 PROM's block code has the length value 144 (`0x90`) next to a doubleword signature store
  (I, BO "ARC parameter block"; the rest of the block was not read). The IP27 kernel reads the signature and the vector pointer at `+0x00`
  and `+0x20` as words, and indexes the vector in 8-byte entries (offset `0x50` for slot 10) (I, K27).
  NT 4 loaders index 4-byte entries, so Origin-family firmware needs a 32-bit block for NT; the layout
  of the 64-bit block was not read (U). Not needed for IP32 or IP22/IP24.
* **Private vector.** Roles are unknown for most entries (P32: roles of 1, 5, 6, 7, 8, 10, 11
  unknown; entry 9 returns 3). `hinv -b` and the MHz readout call entries 11 and 12 directly (E, P32).
  The rewrite keeps the table and slots because the PROM's own commands use them; NT never reads them.

## 3. Firmware calls

### 3.1 The vector, slot by slot

Slots are the ARC order (ARC Table 4-4 p.98; the table there prints `GetReadStatus` at `0x64` like
`Read`, a typo, the real slot is `0x68`, E, REQ 4.1). SGI's slot-to-role mapping is inferred from ARC
order plus call-site behaviour (P32: "index-to-role mapping is inferred", with behaviour agreeing).
Where entries point: on the O2 the vector is a RAM copy and the entries point into the PROM's RAM image
(`0x81...`), except the five termination entries (section 10); on the Indigo2 and Indigo the table is in
RAM and the routines are in the ROM (`0xbfc...`) (E P32, P22, P20).

| Slot (offset) | Call | SGI (IP32, IP22/24, IP20) | Jazz | NT 4 calls it |
|---|---|---|---|---|
| 0-2 (0x00-0x08) | Load, Invoke, Execute | present | present | firmware only |
| 3-6 (0x0c-0x18) | Halt, PowerDown, Restart, Reboot | present | present | not reached in the trace (`setupldr` calls Restart at three sites, after a message and a key wait on error paths, E REQ 4.1 and the second review's scan of the image) |
| 7 (0x1c) | EnterInteractiveMode | present | present | never |
| 8 (0x20) | reserved | 0 | 0 | never |
| 9-11 | GetPeer, GetChild, GetParent | present | present | GetPeer, GetChild: all three programs; GetParent: `arcinst` |
| 12 | GetConfigurationData | present | present | loaders |
| 13-14, 16 | AddChild, DeleteComponent, SaveConfiguration | present | present | never |
| 15 | GetComponent | present | present | `arcinst` |
| 17 | GetSystemId | present | present | never |
| 18 | GetMemoryDescriptor | present | NULL at the menu, set during `Load` | loaders |
| 19 | reserved | 0 | 0 | never |
| 20-21 | GetTime, GetRelativeTime | present | present | GetTime: `arcinst`; GetRelativeTime: loaders |
| 22 | GetDirectoryEntry | present | present | never |
| 23-28 | Open, Close, Read, GetReadStatus, Write, Seek | present | present | all |
| 29 | Mount | present | present | never |
| 30-31 | Get, SetEnvironmentVariable | present | present | Get: loaders; Set: `arcinst` |
| 32-33 | Get, SetFileInformation | present (IP22 Set returns 7) | present | Get: `arcinst` |
| 34 (0x88) | FlushAllCaches | IP32 present, IP22/24 present (I), **IP20 absent** | present | loaders |
| 35 (0x8c) | TestUnicodeCharacter | absent | present | never |
| 36 (0x90) | GetDisplayStatus | absent | present | `setupldr` |

(E for the vector tables: P32, P22, P20, except the IP20 vector length and its missing FlushAllCaches entry, which are I because the IP20 image was not disassembled; E for slots 8 and 19 being 0 on SGI; the NT column is TRACE 3
and REQ 4.1. IP22 and IP20 routines for slots other than Load, Invoke, Execute, GetMemoryDescriptor
were named from slot order, I.)

### 3.2 The 19 calls NT makes in the trace

Class: **U** carries over from SGI unchanged (the rewrite may reuse the logic, rebuilt little-endian),
**C** needs a semantic change, **N** is new (no SGI slot or no SGI equivalent). Arguments and
results are TRACE 3 and 3.1 (E, Jazz) unless noted. "osl" is `osloader`, "sl" is `setupldr`, "ai" is
`arcinst`.

| Call | Caller | NT's use and expectation | SGI behaviour | Class | What the rewrite does |
|---|---|---|---|---|---|
| GetChild | osl sl ai | `NULL` returns the root; walks the whole tree once before anything else | entry at `0x8100bfc0` (E P32); root on `NULL` is ARC's rule (p.82), SGI's behaviour not read (I) | U | keep; the data it returns changes (section 4) |
| GetPeer | osl sl ai | next sibling or `NULL` | as above (E P32 `0x8100bfb8`) | U | keep |
| GetParent | ai | arcinst builds device paths walking up | node link (E P32 `0x8100bfdc`) | U | keep |
| GetComponent | ai | path to component; ignores everything after the peripheral | present (E P32 `0x8100fb40`); path mnemonics are ARC's (P20 name table) | U | keep; accept empty keys as a hedge. The empty-key form (`scsi()disk(0)rdisk()partition(1)`) appears only in NT's `SystemPartition` and `FWSEARCHPATH` values (TRACE 4.3); every `GetComponent` argument in the trace is a full key (I: P20 notes the SGI parser requires the key text to end at `)`, empty untested) |
| GetConfigurationData | osl sl | `(buffer, component)`, copies `ConfigurationDataSize` bytes; one call per component whose size is non-zero (13 in the trace) | present (E P32 `0x8100bfe4`); ARC says return EINVAL when size is 0 (p.83) | U | keep; resource lists must be little-endian `CM_PARTIAL_RESOURCE_LIST` (ARC p.67) |
| GetMemoryDescriptor | osl sl | three walks per boot; `NULL` starts, previous pointer continues, `NULL` ends; at least one `LoadedProgram` (the first is used); no ordering requirement | 20-byte node `{type, base page, page count, magic 0x4b45565e, next}`, sorted by base; `NULL` returns the head, other pointers must carry the magic (E P32/P22/P20) | C | emit ARC 1.2 type numbers (section 5); otherwise the same node shape works (Jazz and VisWS use the identical 20-byte shape, E TRACE 4.5, VW) |
| GetTime | ai | pointer to a time record; the loaders use the time for FAT stamps (REQ 4.1) | returns a pointer (E P32 `0x8100f2fc`); content not read | U | keep; return NT's 16-byte `TIME_FIELDS` (the trace shows an 8th halfword, weekday), year as a full year (I for SGI's year basis; U) |
| GetRelativeTime | osl sl | seconds counter, polled in the boot-menu countdown with `GetReadStatus` | present (E P32 `0x81003360`) | U | keep; must tick at 1 Hz in real time |
| Open | osl sl ai | `(path, mode, &id)`; modes 0 read, 1 write (console out), 2 read/write (arcinst). Paths seen: console, `scsi(0)disk(0)rdisk(0)partition(0/1/2)`, `scsi(0)cdrom(2)fdisk(0)` and `...partition(0)`. Returns the smallest free id | nine ARC open modes (E P32 `0x8100e900`); console ids 0 and 1 pre-opened and kept open; path vocabulary `scsi disk rdisk partition serial video keyboard pointer network multi eisa cdrom fdisk` (E P20); `partition(n)` numbers DVH slices (I, section 7) | C | resolve MBR `partition(n)` and ARC `partition(0)`; resolve FAT and ISO paths for `Execute`; accept the console path forms NT may build; ids per ARC (smallest free, so a second console `Open` returns 2 and 3; setupldr and arcinst assume 0 and 1, section 9) |
| Close | all | after each file system pass | present (E P32 `0x8100f0b8`) | U | keep |
| Read | all | all file data: FAT, NTFS, CDFS are parsed by the loader over raw reads. **Byte granular**: 84 of 417 reads in an installed boot have lengths that are not multiples of 512 (2, 12, 50, 62, 288, ... 29528); the CD is read mostly in 2048-byte units | `Read` exists (E P32 `0x8100ecc0`); behaviour for unaligned byte counts on raw devices not read (U) | C | serve any offset and length on a partition or the whole disk, as ARC p.87 requires ("all read operations are treated as byte reads"); bounce through a sector buffer |
| Seek | all | before every read; `(id, LARGEINTEGER*, mode)`; **mode is always 0** (absolute); 92 of 417 seeks are off a 512-byte boundary | modes 0 and 1 only, others return EINVAL (7); position is a 64-bit pair whose **first word is the high half** on the big-endian PROM (E B-P32 `0x8100f180`-`0x8100f208`: the sign test is on the first word) | C | byte granular, 64-bit; read the pair as a native little-endian `{LowPart, HighPart}` (ARC p.89), which also fixes the word order trap in section 11 |
| GetReadStatus | osl sl | key poll on the console input id; the "spacebar" prompt only ever polls | present (E P32 `0x8100f3d0`) | U | keep; return EAGAIN (3) with no key, ESUCCESS (0) with one (ARC p.87) |
| Write | all | console out id 1 with 8-bit CSI (`0x9b`) sequences, plain text, `\r\n`; arcinst also writes raw partitions, but only 3 of its 343 `Write`s (two of 512 bytes, one of 22016) go to a disk, the other 340 are console output | console parser accepts `0x9b` and `ESC [`; SGR handles 0, 1, 4, 7 only (section 9); writes to raw devices exist (P22 opcode 4) | C | add SGR 30-37 and 40-47; keep everything else; raw writes unchanged |
| GetEnvironmentVariable | osl (`LastKnownGood`), sl (`CONSOLEOUT`), ai (`SystemPartition`) | pointer to a NUL-terminated string in firmware memory; `NULL` if absent; names are case-insensitive in ARC (p.94) | case-insensitive lowercase compare, returns pointer past the `=` (E B-P32 `0x8100f550`, `0x81040850`, `0x810408b4`) | U | keep |
| SetEnvironmentVariable | ai | `SystemPartition=scsi()disk(0)rdisk()partition(1);scsi(0)disk(0)rdisk(0)partition(1)` (semicolon list, 67-character value) | known names persist; a name not in the default table or the stored list is kept only with the `-p` option; in IP22/24 values must fit fixed NVRAM fields (SystemPartition 48 bytes) (persistence I, ENV32 and ENV22; field sizes E, ENV22) | C | persist the variable names NT sets (section 6); accept lists |
| GetFileInformation | ai | `FILEINFORMATION` for a partition: start, end, current, type, attributes. Returned end `2 GiB`, type `0x19` = disk peripheral (TRACE 3) | present (E P32 `0x8100f570`); request packet opcode `0x11` on IP22 (I, from the P22 page) | C | return the MBR partition's byte range; DVH range on SGI-labelled disks |
| FlushAllCaches | osl sl | last firmware call before the kernel entry | present (E P32 `0x81004d18`); absent on IP20 | U | keep; must handle the CPU the module holds (R5000, RM7000, R10000: PRId table at `0x810040c0`, E P32) |
| GetDisplayStatus | sl | once, to size the setup screens: returns a pointer to cursor x, y, max x, max y, colours, flags (ARC p.92) | no slot (vector ends at 34) | N | optional: `SETUPLDR` skips the call when the vector length is not above `0x90` and uses 80 by 25 (E, B-SL `0x806062f0`-`0x8060632c`; the two globals it would overwrite are initialised to 80 and 25 in `.data` `0x80640b34` and `0x80640b38`). Implement only if a larger screen is wanted |

Totals: 11 U (GetChild, GetPeer, GetParent, GetComponent, GetConfigurationData, GetTime,
GetRelativeTime, Close, GetReadStatus, GetEnvironmentVariable, FlushAllCaches); 7 C
(GetMemoryDescriptor, Open, Read, Seek, Write, SetEnvironmentVariable, GetFileInformation); 1 N
(GetDisplayStatus). The U label for GetReadStatus, GetRelativeTime, Close and GetTime means the slot exists; SGI's behaviour for them was not checked (I). The `osloader` subset has 8 U (GetChild, GetPeer, GetConfigurationData,
GetRelativeTime, Close, GetReadStatus, GetEnvironmentVariable, FlushAllCaches) and 5 C
(GetMemoryDescriptor, Open, Read, Seek, Write).

Entries NT never calls need no work beyond staying as they are: GetSystemId, GetDirectoryEntry,
Mount, AddChild, DeleteComponent, SaveConfiguration, SetFileInformation, TestUnicodeCharacter (new,
absent on SGI), and Halt, PowerDown, Restart, Reboot, EnterInteractiveMode (section 10).

### 3.3 Vector length: keep 0x8c

Adding slots 35 and 36 would make `GetDisplayStatus` live but moves the length to `0x94` away from every
SGI PROM (`0x8c`) and from VisWS. Nothing NT 4 does needs it. The recommendation is to keep `0x8c`.
Whether any SGI client compares the length is U (none of the held readings does); the rewrite's own
menu code does not.

### 3.4 Program start: Load, Invoke, Execute

The firmware, not NT, calls these when it starts `osloader` or `setupldr`. The convention NT's
loaders depend on (E, Jazz, TRACE 4.2):

* `Execute(path, argc, argv, envp)` then `Load(path, TopAddress, &entry, &low)` then
  `Invoke(entry, stack, argc, argv, envp)`.
* Loaded at the image's link address (physical `0x600000`, `LoadedProgram` descriptor), stack pointer
  at the load address minus 16 (`0xffffffff805ffff0`), `a0 = argc`, `a1 = argv`, `a2 = envp`, argv
  strings in KSEG0 above the program (Jazz: `0x807f2004`; envp was an array in firmware low memory,
  `0x8000ba78`), registers otherwise not meaningful. The Jazz firmware passed `osloader` eight arguments
  (its own path and seven `NAME=value` strings) and `setupldr` and `arcinst` only their own path (`argc = 1`).
* `OSLOADER` builds its heap and stack from the top `0x18` pages of a free block (E, REQ 2). It
  prefers a free block (type 2 or 7) that ends where the loaded program begins. If that block is absent
  or has fewer than `0x18` pages, it takes the first free block of at least `0x18` pages (E, osloader
  `0x80602a68`-`0x80602b3c`). No adjacency is required.

SGI side: `Execute` loads the program into a free descriptor and invokes it with the caller's
arguments (`0x81014c6c` calls Load at `0x81014858` with a top address taken from the descriptor a free-region helper (`0x8103f830`) returns, then Invoke at `0x8101499c` with a zero stack argument, E B-P32). `Load` converts the link
address to physical with `0x1fffffff` and verifies that region is free before reading (E B-P32,
`0x81015374`-`0x810153e0`; message "section would overwrite an already loaded program"). It reads
text and data by the a.out header fields (text start, size; data start, size) in the file order of an
OMAGIC image (E B-P32 `0x810154c4`-`0x81015700`). The unmodified build honours the link address, which
is what NT needs (I; the alternative relocation path at `0x81015818` was not read).

## 4. Configuration tree

### 4.1 Class and type numbering

ARC p.59-62 gives the numbers NT uses; TRACE 4.4 shows NT matching them (disk peripheral `0x19`).

| Class | ARC 1.2 / NT | SGI IP22/IP24 (P22) | SGI IP32 (P32) |
|---|---|---|---|
| System 0, Processor 1, Cache 2 | same | same | same |
| 3 | Adapter | **Memory** | **Memory** |
| 4 | Controller | Adapter | Adapter |
| 5 | Peripheral | Controller | Controller |
| 6 | Memory | Peripheral | Peripheral |

Types, same ARC numbers where SGI agrees: ARC 0 ARC, 1 CPU, 2 FPU, 3 PrimaryIcache, 4 PrimaryDcache,
5 SecondaryIcache, 6 SecondaryDcache, 7 SecondaryCache (E, ARC p.60, P32/P22 agree on 0-7). They
diverge after that:

| Component | ARC 1.2 / NT | SGI IP22 | SGI IP32 |
|---|---|---|---|
| Ternary cache | no type | no type | 8 |
| Memory unit | 37 (Memory class 6) | 8 (Memory class 3) | 9 (Memory class 3) |
| EISA adapter | 8 | 9 | 10 |
| SCSI adapter | 10 | 11 (`WD33C93`) | 12 |
| MultiFunction adapter | 12 | 13 | 14 |
| Disk controller | 13 | 14 | 15 |
| CDROM controller | 15 | 16 | 17 |
| Serial controller | 17 | 18 | 19 |
| Network controller | 18 | 19 | 20 |
| Display controller | 19 | 20 | 21 |
| Pointer controller | 21 | 22 (`pcms`) | 23 |
| Keyboard controller | 22 | 23 (`pckbd`) | 24 |
| Audio controller | 23 | 24 (`HAL2`) | 25 |
| Disk peripheral | 25 | 26 | 27 |
| Floppy disk peripheral | 26 | 27 | 28 |
| Monitor peripheral | 29 | 30 | 31 |
| Network peripheral | 36 | 36 | 37 |

(E for the listed SGI numbers where P22 and P32 give them: P22 "Configuration tree"; P32 type-name
table at `0x8105f62c` and the hinv summary codes `0x05000014` network, `0x05000015` display,
`0x05000019` audio. The rest of the SGI column follows from the P32 name list order; I.) The type
names SGI uses for the `hinv -t` printer are therefore keyed to its own numbers.

**Rewrite rule.** Build the tree with ARC 1.2 numbers. Keep SGI's identifier strings, keys, flags and
ordering. Give `hinv` and its raw tree printer (`hinv -t [-v] [-p]`) a name table indexed by the ARC
numbers that prints SGI's strings, so output is unchanged. The ternary cache (RM7000 only) takes a
vendor type beyond 37: ARC p.62 reserves 38 and up for additions, and NT looks cache nodes up by exact
type so an unknown one is ignored (I). An unrenumbered tree would show NT a memory node as a TC adapter on IP32
(class 3, type 9) or an EISA adapter on IP22 (class 3, type 8, which `OSLOADER` special-cases), and a CD-ROM controller as a peripheral with a serial-controller type number (class 5, type 17), so this is mandatory, not cosmetic.
The tail of the peripheral list is not a uniform shift: ARC puts `OtherPeripheral` at 34, before `LinePeripheral` 35 and `NetworkPeripheral` 36, while SGI lists terminal, line, network and then other last (IP22: 34, 35, 36, 37; IP32: 35, 36, 37, 40), so the name table needs per-type entries there, not one offset (E, B-P32 name table `0x8105f62c`, B-P22 name list, ARC p.62).

### 4.2 What NT's loaders and setup read

REQ 4.3 (E from the binaries) with the confirming trace in TRACE 4.4.

| Lookup | Who | Needs | SGI tree today | Rewrite |
|---|---|---|---|---|
| System/ARC identifier | `SETUPLDR` `SlDetectHal`; no loader match elsewhere | matched against `TXTSETUP.SIF [Map.Computer]`: exact (case-insensitive) or a leading `*` for substring; no match gives "Other (requires an OEM driver diskette)" | root `SGI-IP32` (O2, E P32), `SGI-IP22` (Indigo2, E P22), `SGI-IP20` (Indigo, E P20); the Indy's own root string is U (the machine test at `0xbfc0b738` was not read) | keep SGI's identifier; ship our own `[Map.Computer]` entry (see 4.3) |
| PrimaryIcache and PrimaryDcache | `OSLOADER` `BlSetupForNt` | **both required; absent returns status 7 and the boot fails**; key read as bits 0-15 log2 of size in 4 KiB pages, 16-23 log2 of line size, 24-31 lines per refill (E REQ 4.3; ARC p.65) | both built before any secondary level (E P32 `0x81003a54`-`0x81003cc4`); key is ARC's layout (E B-P32, composed at `0x81003870`-`0x810039e0`) | keep; the key must be composed arithmetically in LE (section 11). Secondary cache types 5, 6, 7 optional (E REQ) |
| Processor | `OSLOADER` | rewrites the identifier text with PRId and FIR; not required | `MIPS-R5000` etc. by PRId (E P32 `0x81003660`) | keep; ARC lists only R3000/R4000/R4400 as allowed values (ARC p.66), NT does not enforce (E TRACE: `Mips-R4000PC`) |
| Adapter/Scsi, Controller/Display | `SETUPLDR` | SCSI detect and display detect; identifiers matched against `[Map.Scsi]` (`*ESP216`, `NCR53C710`, ...) and `[Map.Display]` (`*G364`, ...) to pick a driver | SCSI adapter identifier not recorded for the O2 (U); the windo2 design (section 6.2) fixes `AIC-7880` as a placeholder; display identifier `SGI-CRM, Rev B/C` (E P32) | keep; add `[Map.Display]` and `[Map.Scsi]` lines in our `txtsetup.oem` matching these strings |
| Peripheral/Keyboard, Pointer | `SETUPLDR` | `[Map.Keyboard] STANDARD = PCAT_ENHANCED`, `[Map.Mouse] ps2 = "PS2 MOUSE"` select `i8042prt` | SGI keyboard controller `pckbd`, mouse `pcms`; peripheral identifiers not recorded (U); the windo2 design (section 6.2) fixes placeholders. The O2 MACE PS/2 ports are not an i8042 (E IN32) | our own driver and `[Map.*]` lines; identifiers are the owner's call |
| Peripheral/DiskPeripheral | `OSLOADER` `BlGetArcDiskInformation` | per disk, forms the ARC path from the tree, opens `<path>partition(0)`, reads sector 0 (2048 for a CD), checksums it, records the MBR signature at `0x1b8` (REQ 4.3) | peripheral type disk is present; SGI's `partition(0)` is not the whole disk (section 7) | `partition(0)` must return the whole disk on MBR disks |
| CD-ROM path | `SETUPLDR` | `scsi(%d)cdrom(%d)fdisk(0)`: the CD's peripheral is the **floppy-disk type under a CDROM controller** (E TRACE 4.4, `flags 0x707a6`) | SGI's builder gives a CD-ROM a CDROM controller (type 17) and a disk peripheral (type 27, flags `0x26`: read-only, removable, input), not the floppy type (E, B-P32 SCSI node builder `0x8101e810`-`0x8101ea58`). hinv labels type 28 "SCSI CDROM" (E P32 hinv list), but the builder does not assign it to a CD | emit FloppyDiskPeripheral (ARC 26) under the CDROM controller, or make the path resolver accept `fdisk(0)` on a disk peripheral. NT's kernel handling of the result is untested (experiment 5) |
| Tree integrity | everyone | `GetConfigurationData` must succeed for every non-zero size; sizes must match | not verified for SGI nodes (U) | experiment 5 in section 12 |

SGI's memory node: key encodes the size (hinv prints key `>> 8` as Mbytes, E P32), ARC says key is the
module number and identifier length zero (p.65-66). NT does not read memory nodes. Keep SGI's key for
`hinv`; a conflict with ARC that only matters if a future HAL wants it.

### 4.3 System identifier and HAL selection (proposal)

NT picks the HAL at setup time from `[Map.Computer]` and `[Hal]` in `TXTSETUP.SIF`; the installed
system then simply loads `hal.dll` (REQ 4.3, 4.7; the stock Jazz entry is `msjazz_up = *Jazz` mapped to
`halfxs.dll` copied as `hal.dll`, E, shipped `TXTSETUP.SIF` lines 3017-3092 and 4253-4270).

Proposal, nothing renamed:

* Leave the root identifier exactly as SGI's (`SGI-IP32`, `SGI-IP22`). `hinv` prints `System: IP32`
  by dropping the first four characters (E P32), so changing it would change `hinv`.
* Add one line per machine to our setup media: `sgi_o2_up = "SGI-IP32"` under `[Map.Computer]` and the
  matching `[Hal]` and `[Computer]` lines. An exact quoted string cannot collide with the existing
  substring patterns (`*Jazz`, `*Duo`, `*R94`, `*R96`, `*R98`, `*TYNE`, `*Orion`, `*RM400`), none of
  which occurs in `SGI-IP32` or `SGI-IP22` (E, shipped `TXTSETUP.SIF`). Key names are the owner's call.
* Edited `TXTSETUP.SIF` needs a repacked CD. The alternative without repacking is the OEM path
  (`txtsetup.oem` on a floppy found as `multi(0)disk(0)fdisk(n)`, E REQ 4.7).
* If the HAL wants board information (CRIME and MACE revisions, the model), VisWS shows the shape:
  adapter nodes under the system node whose configuration data carries bytes, read by the HAL
  through the loader block tree (E VW "configuration tree"). Adding nodes should not disturb `hinv`
  (its summary printer switches on class and type and ignores unknown ones, I; `hinv -t` would list
  them). Node names are the owner's call.

## 5. Memory descriptors

ARC p.49-50, 95. SGI: P32 "Memory descriptors", P22, P20. NT: REQ 2 and 4.4, TRACE 4.5.

| ARC 1.2 / NT number | Name | SGI number | SGI name |
|---|---|---|---|
| 0 | ExceptionBlock | 0 | ExceptionBlock |
| 1 | SystemParameterBlock | 1 | SystemParameterBlock |
| 2 | FreeMemory | **2** | **FreeContiguous** |
| 3 | BadMemory | **3** | **FreeMemory** |
| 4 | LoadedProgram | **4** | **BadMemory** |
| 5 | FirmwareTemporary | **5** | **LoadedProgram** |
| 6 | FirmwarePermanent | **6** | **FirmwareTemporary** |
| 7 | FreeContiguous | **7** | **FirmwarePermanent** |

E for the SGI order (P32 string table at `0x81052da4`; P22 and P20 use the same values: free memory is
3, the SPB retype goes to 1, the exception retype to 0). If the SGI numbers went to NT unchanged: the
free RAM would be read as bad, the loaded program as firmware-temporary, and `OSLOADER` would fail with
status `0x10` because it finds no `LoadedProgram` (the first walk is at `0x80602a10`-`0x80602a40`). **Rewrite: renumber when the
node is created**, so the first three words of the node are already the ARC values NT reads. NT maps
type 7 to Free itself (REQ 2), so FreeContiguous can stay as SGI uses it.

What NT needs the list to say (E, REQ 2 and 4.4; E Jazz, TRACE 4.5):

| Need | SGI state | Action |
|---|---|---|
| RAM at physical page 0 (kernel copies exception code to `0x0`-`0x1ff` and writes `0xbfc00300` at physical `0x400`) | O2: pages 0-1 listed, then retyped to ExceptionBlock and SPB (E P32 `0x81016568`); Indy: same, RAM only described at `0x08000000` plus pages 0-1 | O2 fine if the 256 MiB alias at zero is real RAM (I, plan); Indy open (section 12, item 2) |
| A free block of at least `0x18` pages for the loader heap and stack, preferably one that ends at the load address (6 MiB) | O2: one FreeMemory from `0x2000` for up to 256 MiB; the PROM's own code is permanent at `0x1000000` (16 MiB), temporary at `0xd50000` and `0x1100000` (E P32) | fine; keep the PROM's RAM above 8 MiB |
| At least one `LoadedProgram` after the load (the first is used; a second is accepted); Execute resets stale ones | not verified for SGI | experiment 8 |
| Everything NT allocates is below 512 MiB | the O2 list ends at 256 MiB (cap `0x10000000` in the descriptor builder, helper at `0x81045484` unread, I) | fine for first boot; RAM above is simply not offered |
| 4 MiB free in KSEG0 (ARC p.50) | yes | keep |
| Firmware-temporary versus permanent | SGI marks code at 16 MiB permanent, heap temporary | keep; NT frees temporary after start. Permanent also keeps the vector reachable (section 10) |
| Order and node shape | sorted by base on SGI; 20-byte nodes; the pointer argument must carry the magic | keep the shape; sorting is not required (Jazz returns the loaded program last and `OSLOADER` accepts it, E TRACE 4.5); the magic is an integer, not a byte string |

## 6. Environment and boot path

### 6.1 SGI's variables against NT's

| Variable | ARC 1.2 (p.55-57) | SGI IP32 | SGI IP22/24 | What NT's loaders do |
|---|---|---|---|---|
| ConsoleIn, ConsoleOut | default console paths | set at start from `console` (`g` gives `keyboard()` and `video()`; `d` gives `serial(0)`); runtime only, never stored (E ENV32; I, IN32) | same (I, IN22) | `OSLOADER` takes them from argv, opens them; `SETUPLDR` also reads `CONSOLEOUT` by name (E TRACE 4.3) |
| SystemPartition | system partition path | empty default | `@4/48` | argv; also the HAL partition, and the HAL path is the directory part of `OSLOADER` (I from TRACE 4.6: HAL device `partition(1)`, HAL path `\os\winnt40\` against the loader's own path) |
| OSLoader | full path of the loader | empty default | `@0x34/18` | argv `OSLOADER=`; Jazz value is a full path with the directory |
| OSLoadPartition | partition holding the OS | empty | `@0x82/48` | argv; root device of the system |
| OSLoadFilename | ARC p.56 defines it as the program to load; NT uses it as **the root directory of the tree** (`\WINNT`), not the kernel | empty | `@0x46/28` | argv; `OSLOADER` appends `\System32\ntoskrnl.exe` (E REQ 4.2) |
| OSLoadOptions | options string | empty | `@0x62/12` | argv; `HAL=`, `KERNEL=`, `SOS`, `/nodebug` (E REQ 4.2) |
| LoadIdentifier | label of a load set | **absent** | absent | not read by `OSLOADER` (E REQ 4.2); menu text only |
| AutoLoad | `Yes` starts the load | `Yes` | `Yes` | n/a |
| FWSearchPath, CountDown, LastKnownGood | search path, menu timeout, boot-ok flag | absent | absent | `LastKnownGood` read by `OSLOADER`; absent gives `NULL`, accepted (E TRACE 3). Others are menu or setup text |
| TimeZone | POSIX string | `PST8PDT` | `PST8PDT` | not read by the loaders |

(E for SGI names and defaults: P32 default table and ENV32; P22 record table and ENV22. E for the NT
column: REQ 4.2 and TRACE 4.3.)

A contiguous string block in the O2 image (file offset `0x552c8`-`0x55320`) names `ConsoleIn`, `ConsoleOut`,
`SystemPartition`, `OSLoader`, `OSLoadPartition`, `OSLoadFilename`, `OSLoadOptions`, in that order (E B-P32 for the strings;
that it is the list handed to a loaded program as `argv` is I: no code reference to it was resolved).
There is no `LoadIdentifier` or `FWSearchPath`. NT's `OSLOADER` parses
exactly: `consolein consoleout systempartition osloadpartition osloadfilename osloadoptions osloader`
(E REQ 4.2), so SGI's seven names are sufficient. `SETUPLDR` parses the OS-load three; both match by
the `NAME=` prefix, so the rewrite must pass them as `NAME=value` strings in `argv` after the program
path, as ARC p.100 sets out, when it starts `OSLOADER`. The Jazz firmware passed `SETUPLDR` and `ARCINST`
only their own path (`argc = 1`, E TRACE 4.3) and setup ran, so for those two the strings are optional
(the loader block `SETUPLDR` built still carried `/nodebug` as its load options, E TRACE 4.6, so it supplies its own defaults).

### 6.2 How NT forms its boot path

* NT keeps no `boot.ini` on ARC machines. The boot path is the environment: `OSLOADER`,
  `SYSTEMPARTITION`, `OSLOADFILENAME`, `OSLOADPARTITION`, `OSLOADOPTIONS` (E TRACE 4.3). Jazz passed:
  `OSLOADER=scsi(0)disk(0)rdisk(0)partition(1)\os\winnt40\osloader.exe`,
  `SYSTEMPARTITION=scsi(0)disk(0)rdisk(0)partition(1)`, `OSLOADFILENAME=\WINNT`,
  `OSLOADPARTITION=scsi(0)disk(0)rdisk(0)partition(2)`, `OSLOADOPTIONS=`.
* Text-mode setup and `arcinst` write them. `arcinst` calls `SetEnvironmentVariable('SystemPartition',
  ...)`; setup writes the rest without an ARC call, so the HAL (or `setupdd`) wrote NVRAM itself and
  the PROM read it back at the next cold start (E TRACE 4.3). The shipped HALs implement
  `HalGetEnvironmentVariable` and `HalSetEnvironmentVariable` against NVRAM (E REQ 4.6).
  **Consequence for windo2 and windy:** the HAL writes the PROM's own store, so the store format is a
  contract between our PROM and our HAL. The O2 store is the flash `env` segment (E ENV32): `NAME=VALUE`
  strings, checksummed, rewritten whole by 256-byte pages. The Indigo2 store is a 256-byte serial EEPROM (93CS56)
  with fixed offsets (E ENV22). The same page says the image also holds a DS1386 path that the Indy PROM takes, and that its write path is not decoded (U). The two are not compatible, so the HAL needs a writer per machine.
* NT's loader derives the HAL path from the directory of `OSLOADER` (loader block `+0x40`, E TRACE 4.6),
  so `OSLOADER` must carry the directory.

### 6.3 What SGI's convention does to this

* **SGI composes the loader path from two variables.** IRIX's `OSLoader` is a bare file name (default
  `sash`), `SystemPartition` the device (I, per P22 "the loader reads ... formatting
  `%spartition(%d)` paths" and prom(1M) usage; the composition code was not traced, U). NT's value is
  already a full path. **Rewrite:** if `OSLoader` contains `(` use it whole, else prefix
  `SystemPartition`; hand the loader the whole path in `OSLOADER=`.
* **Field sizes on the Indy.** `OSLoader` holds 18 bytes, `OSLoadFilename` 28, `OSLoadOptions` 12,
  `SystemPartition` and `OSLoadPartition` 48 each (E ENV22). `scsi(0)disk(0)rdisk(0)partition(1)\os\winnt40\osloader.exe`
  is 58 bytes and NT options can exceed 12. Either keep NT's loader in a short path (`\osloader.exe` with
  the HAL beside it, directory `\`), change the layout (breaks `eaddr` at 250 and every other tool that
  reads the store), or use the revision byte (layout revision `8`) for a new layout. The O2 has room
  (940-byte body, E ENV32). This is an owner decision for the Indy.
* **Unknown names are not persisted.** `setenv` of a name not in the default table or in the stored
  list needs `-p` (I, ENV32). The names NT sets are all SGI names, except `LoadIdentifier`,
  `CountDown`, `LastKnownGood`, `FWSearchPath`; the HAL writes its own store directly, so this only
  matters for the ARC `SetEnvironmentVariable` call, which NT 4 only makes for `SystemPartition`.
  Recommendation: leave the set unchanged and add nothing, 1:1.
* **First-boot defaults.** The O2 derives `SystemPartition` and `OSLoadPartition` from the first disk
  carrying an SGI volume header when they are unset (it asks the disk driver for label information, compares the first word of the answer with the label magic
  `0x0be5a941`, and formats `%spartition(%d)`, E B-P32 `0x810172d8`-`0x810174b4`). An MBR disk does not match, so on
  an NT disk the variables stay empty until NT's installer sets them. Recommendation: keep this as is and
  add a parallel derivation for MBR disks only if the owner wants an NT disk to boot with no setup step
  (not required by NT).
* **The Indigo's NT defaults are not usable literally.** The 4.0.5D PROM replaces five defaults when it
  runs little-endian: `SystemPartition` and `OSLoadPartition` `scsi()disk(1)rdisk()partition(1)`, `OSLoader`
  `osloader.exe`, `OSLoadFilename` `\nt\system\ntoskrnl.exe`, `scsihostid` `6` (E P20 "Windows NT boot
  defaults", table `0xbfc45c40`). NT 4's `OSLOADER` wants a directory in `OSLoadFilename`, a path
  with a directory in `OSLoader`, and an explicit key in `scsi(n)`, so the strings are a pointer to SGI's
  NT work, not a table to copy (I). The flag is set only when a runtime test finds a little-endian CPU,
  which the stock reset path prevents (E P20).

## 7. Disks, partitions, file systems

This is the part with no SGI equivalent. Sources: P32/P22 for the SGI side, TRACE 3.1 for NT's.

| Need (NT) | SGI today | Rewrite |
|---|---|---|
| `scsi(a)disk(b)rdisk(0)partition(n)` and `...partition(0)` | SGI path vocabulary matches ARC's; `partition(n)` indexes the SGI volume header slice table; `partition(8)` is the header, `0` the root slice (E for the strings `partition(8)` and `%spartition(%d)` in B-P32; the meanings are I) | open by ARC rules on a disk without an SGI label: `partition(0)` is the whole disk, `partition(n)` the nth MBR entry (ARC p.75). On a disk with a volume header (magic `0x0be5a941` at sector 0, E B-P32 `0x810173b0`) keep SGI's slice meaning. A single detection at `Open` time decides |
| Read a file from FAT (the system partition) for `Load`, so `osloader.exe` can run | **no sign of FAT, ISO 9660 or EFS in the image**: the only label magic the code compares is the volume header's (`0x0be5a941` at three sites, E B-P32 `0x810173b0`, `0x810480f8`, `0x81048118`); the string `CD001`, the EFS magics and the MBR signature test `0xaa55` are absent from a byte and immediate scan (I: computed constants are not excluded). Network boot and the volume header are the file sources (E strings: bootp, tftp, "no volume header on device") | **new**: a FAT reader (12/16 at least, long names not needed for `\os\winnt40\osloader.exe`; NT's installer creates 8.3 names, I) |
| Read `\mips\setupldr` and `arcinst` from the NT CD | same absence of ISO 9660 | **new**: ISO 9660 reader with the `cdrom(n)fdisk(0)` path form (E TRACE 3.1). SGI's own CDs are volume-header CDs (the PROM menu loads `sashARCS` from `partition(8)`, E P32 "Boot menu"), unaffected |
| NTFS and NT disk layout reads | the loaders parse FAT, NTFS, CDFS themselves over raw reads (E TRACE 3.1) | nothing, as long as raw byte access works |
| Byte-granular raw I/O | request packets and a driver call; granularity of `Read` not read (U) | Section 3.2 `Read`/`Seek` |
| 512-byte and 2048-byte sectors | SCSI driver handles both disk and CD (I: SGI installs from CD) | keep |
| Mixed disks | n/a | the rule above; document that an SGI-labelled disk and an MBR disk can both be present |

`Execute`'s path argument is resolved by the same code, so `boot -f scsi(0)disk(0)rdisk(0)partition(1)\os\winnt40\osloader.exe`
and `boot -f scsi(0)cdrom(4)fdisk(0)\mips\setupldr` both work if the above exists. The command
monitor's `boot` and `ls` already pass whole paths to `Execute` and `Open` (E P32 command table).

## 8. Program loading

| Item | ARC (p.50, 77) | SGI | NT's images | Rewrite must |
|---|---|---|---|---|
| File type | MIPS COFF, `MIPSELMAGIC 0x162`, optional header `OMAGIC` (0407), no gp, no shared libraries, local relocations only | accepts ECOFF; message "Illegal f_magic number ... expected MIPSELMAGIC or MIPSEBMAGIC" and "Illegal a_magic number ..., expected OMAGIC" (E B-P32 strings at `0x55524`, `0x5572c`); also ELF ("binary is ELF", unknown class errors, E strings); IP20 accepts big-endian `0x160 0x163 0x140` and little-endian swapped `0x162 0x166 0x142` (E P20) | little-endian ECOFF, magic `0x166` (R4000), `OMAGIC`, link address `0x80600000` (`ARCINST` is linked in KSEG1 at `0xa0600000`, the same physical `0x600000`); `SETUPLDR` sections: `.text`, `.bss` (flagged as data, with file contents), `.rdata`, `.data`, `.rsrc` (E B-SL header dump) | accept `0x166` and `0x162` as native; run the image whose byte order equals the PROM's |
| PE images (`MZ`) | not ARC | rejected; no PE check exists (E P20) | not needed for the loaders, which are ECOFF; the kernel and HAL are PE but are loaded by `OSLOADER`, not the PROM | nothing |
| Opposite endian | n/a | "WARNING: file loaded but not executed: opposite endian"; IP20 sets the flag for any little-endian magic without comparing the CPU (E P20); the same string is in the O2 image (E strings) | `Execute` of a little-endian image must run | **invert**: LE PROM executes LE images, prints the same warning for BE ones (sash and IRIX are BE) |
| Where it loads | at its link address when it carries no relocation; stack in the FreeContiguous region below it | by the link address masked to physical (E B-P32 `0x81015374`) and a free-region check | loads at `0x600000` (`0x80600000` is KSEG0), expects free memory below | keep; descriptor split as in section 5 |
| Reading the image | headers in file order | by the a.out header's text and data fields (E B-P32 `0x810154c4`) | `SETUPLDR` header has text `0x1b600` bytes and data `0x28c00` contiguous, bss size 0 (E B-SL) | read headers natively; the loader no longer needs the swap helpers SGI uses for the opposite order |
| bss | zeroed by the loader | not read (U) | bss size 0 | zero it per ARC |
| Entry and args | `Main(argc, argv, envp)` | as ARC | as section 3.4 | as section 3.4 |

Nothing in NT's loaders needs the PROM to load the kernel, HAL or drivers; those are `OSLOADER`'s job
through `Open`/`Read`/`Seek`.

## 9. Console and display

| Item | NT loaders | SGI PROM | Class | Action |
|---|---|---|---|---|
| Ids | `Open` of the console strings, mode 1 out, mode 0 in; the Jazz PROM happened to give 1 and 0 (E TRACE 3) | ids 0 and 1 pre-opened and kept open, so a second `Open` returns 2 and 3 (E ARC p.85, 110; P32 console open at `0x81016b84`) | I | Settled: setupldr never opens the console and passes literal FileID 1 to console `Write` and 0 to `GetReadStatus` and `Read`; arcinst uses literal 0 and 1; osloader opens both and stores the ids, but still passes literal 0 to `GetReadStatus` (E, disassembly). So FileIDs 0 and 1 must be open on the console before any of the three programs runs (ARC p.110) |
| Path forms | the strings passed in `CONSOLEIN`/`CONSOLEOUT` are opened as given; `SETUPLDR` parses `CONSOLEOUT` into a video device path (E B-SL `0x80608248`-`0x80608320`) | `keyboard()` and `video()`, or `serial(0)` | U | with `video()` the parse may produce a different path from Jazz's `multi()video()monitor()console()`; effect on setup U. Accept the long ARC form in `Open` as well |
| Output | 8-bit CSI (`0x9b`), clear `2J`, `row;colH`, `K`, `J`, `2K`, SGR `0m`, `37m`, `44m`, `30m`, `47m` (E TRACE 3.2) | the console parser enters its CSI state on `0x9b` and on `ESC [` equally; handles A-M by table, `h`, `l`, `m` (E B-P32 `0x81032ac8`-`0x81032b40`, `0x81031ea4`-`0x81031f2c`); the same ESC and `0x9b` test pair exists in the Indigo2 image (`0xbfc35828`-`0xbfc35854`, E B-P22) | C | add SGR 30-37 and 40-47. `SGR` today handles parameters 0, 1, 4, 7 only and ignores the rest (E B-P32 `0x81031f58`-`0x81031fd0`). Mapping colour pairs the loaders use (white on blue `37;44`, black on white `30;47`) to normal and reverse video is enough; the setup menus' selection bar depends on it (I) |
| Screen size | `SETUPLDR` 80 by 25 default; asks `GetDisplayStatus` only if the vector is longer than `0x90` (E B-SL) | SGI textport is larger (unknown geometry, U) | I | keep vector length `0x8c`; the loaders then stay at 80 by 25 |
| Serial console | NT loader escape handling applies to whatever console is open | `console=d` selects `serial(0)` at `dbaud` (E P32) and sends bytes straight to the port | U | a VT100 terminal wants `ESC [`, not `0x9b`. Translate on the serial path (new, owner decision); the graphics path needs no change |
| Input | `osloader` polls `GetReadStatus`. `setupldr` also has a key reader that calls `Read(0, buf, 1)` and tests for the single byte `0x9b`, then reads the next byte (a third for `O`), decoding function keys (E, B-SL `0x80606588`; not exercised, since no key was pressed in the trace). `arcinst` reads keys. NT expects function keys as ARC's `CSI O x` sequences (ARC p.105-106) and `Page Down` as `CSI /` | the PS/2 driver maps scan codes through a layout table keyed by `keybd` (E P32); the byte sequences it returns for function keys and Page Down are not recorded (U) | U | deliver the 8-bit `0x9b` CSI forms from ARC Table 5-1 (ARC p.105), not `ESC [`; verify what the PS/2 path returns (open question 4) |
| Missing keyboard | loader never reaches this | no keyboard peripheral: console falls back to serial and sets `NoAutoLoad` to `CONSOLE OPEN FAILED.` (I, IN32) | | unchanged; keep as SGI |
| Kernel-time display | none from the firmware: HAL's own text output (E REQ 4.6) | GBE tiled framebuffer (plan) | | HAL work, not the PROM's |

## 10. Restart, reboot and the warm hand-off

NT side (E TRACE 1, 5, 6; REQ 4.6): the trace never reaches a `Restart` or `Reboot` call, and `setupldr` references `Restart` on an error path (not reached). "Restart" and "Shut down then
Restart" leave the CPU at the reset vector with registers zero, which means the HAL resets the
machine by hardware. Setup's "ENTER=Restart" is also that reset, not the loader's `Restart` call (the
loader's call sites were not on the traced path). In the trace, setup and the kernel never call the vector again after `FlushAllCaches` (HALFXS on Jazz). The requirements note records HALSNIP and HALSNI4X calling the private vector from `HalReturnToFirmware`, so that is a design choice for our HAL.

SGI side:

* **Vector entries 3-7.** The O2 PROM replaces Halt, PowerDown, Restart, Reboot and EnterInteractiveMode
  with flash routines at `0xbfc0161c`, `0xbfc01648`, `0xbfc01674`, `0xbfc016a0`, `0xbfc015f0` (E P32
  "ARCS vectors"). Each is a stub that calls the first-stage entry at `0xbfc00100` with a reason code:
  EnterInteractiveMode 2, Halt 3, PowerDown 4, Restart 5, Reboot 6, second argument 0 (E B-P32
  `0xbfc015f0`-`0xbfc016c4`). The firmware's main dispatch uses the same codes (E P32 "Boot menu": reasons
  0/1 normal start, 2 straight to the menu, 3-6 halt, power off, restart, reboot messages). Because these
  entries live in flash, a HAL can call them after NT has reclaimed the firmware's temporary RAM
  (I: that is why they are patched; the vector table itself is in the SPB page which NT keeps).
* **Warm hand-off ("XFER").** The first-stage soft-reset path (taken when Status bits 20:19 are both
  set, or CRIME word `0x14000008` bits 13:12 equal `0x3000`) waits `0x7f28008` ticks of the CRIME timer
  at `0x14000038`, then if the word at `0x80000400` is `0x58464552` (the ASCII bytes `XFER`) jumps through
  the word at `0x80000408`; otherwise it blinks forever at `0xbfc00754`. It also saves ErrorEPC at
  `0x8000040c` and Status at `0x80000404` (E P32 "Flash layout"). Nothing in the held images writes
  `XFER` (U, P32 questions page).
* **Clash with NT.** NT's startup writes `0xbfc00300` at physical `0x400` (REQ 4.6), exactly the
  `XFER` word. A soft reset after NT starts therefore finds no marker and ends in the blink loop (I:
  the byte pattern differs, the path was not run). A HAL restart should be a cold reset or use the
  vector stubs.
* **Rewrite.** Keep the flash stubs and reason codes. Keep `XFER` as the four ASCII bytes in memory
  (compare bytes, not a word, so LE and BE agree) and the pointer word as native. Which reset NT's HAL
  asserts on the O2 and where the first stage lands is U; the first-stage code must therefore handle:
  cold reset (normal), soft reset with `XFER`, soft reset without it (as SGI).
* **RestartBlock** stays 0 on SGI and NT never sets one, so ARC power-fail restart is unused.

## 11. Staying SGI and going little-endian

### 11.1 Stays exactly as SGI's

| Item | What | Source |
|---|---|---|
| Flash layout (O2) | five checksummed segments (sloader, env, post1, firmware, version), header `SHDR`, both checksum rules | E P32, ENV32 |
| Start-up | reset path, memory sizing text ("Bank%d = %dM"), POST1 messages, A/V and volume init, autoboot with "To perform system maintenance instead, press <Esc>" | E P32 |
| Maintenance menu | Start System, Install System Software, Run Diagnostics, Recover System, Enter Command Monitor, Select Keyboard Layout; "System Maintenance Menu", "Option?" | E P32, P22 |
| Command monitor | 19 visible (`auto boot date exit get put help hinv init ls passwd printenv off resetenv resetpw setenv single unsetenv version`) and 9 hidden commands, prompt `> ` (O2); the Indy's table has 24 entries (no `get`, `put`, `off`) and prompt `>> ` | E P32, P22 |
| `hinv` | every line; `-v -t -p -b` | E P32 "hinv" |
| Environment | 26 default entries, `resetenv` keeping the two password keys, `setenv -p`, case-insensitive lookup, read-only `gfx cpufreq eaddr`, runtime-only `DEBUG VERBOSE _udpcksum` | E P32, ENV32 |
| Console selection and fallback | `console=g/d`, the three open attempts, keyboard probe, `nogfxkbd`, the two error strings | I, IN32, IN22 |
| Config data of components | kept where it describes SGI hardware | I |

### 11.2 Changes forced by little-endian operation

| # | What | Why | Source |
|---|---|---|---|
| 1 | **Cache key** (`0x81003870`-`0x810039e0`): stores a byte, a byte and a halfword to a stack word, then loads the word | on a big-endian CPU that gives refill, line, size; little-endian gives a swapped word, so compose with shifts | E B-P32 |
| 2 | **Component version/revision**: SGI templates carry `0x0001000a` as one word (E P32 "Component entries follow the ARC layout (... version/revision `0x0001000a` ...)") | big-endian layout is version 1, revision 10; the little-endian memory word that yields the same pair is `0x000a0001` | E P32 for the word; I for the swap |
| 3 | **SPB Version and Revision** | halfword stores at `+8`, `+0xa` in the SGI code (E BO); keep halfword stores | E |
| 4 | **LARGEINTEGER** | first word is the high half on SGI (sign test at `0x8100f208`); ARC's structure is low then high, which is native little-endian | E B-P32, ARC p.89 |
| 5 | **Flash `env` and other segments** | header and body checksums are sums of **big-endian** 32-bit words (E ENV32); flash contents written by the PROM or by IRIX tools are big-endian. Keep the stored format; read with explicit byte order | E |
| 6 | **Indigo2 EEPROM store** | 128 big-endian 16-bit words, checksum over bytes, byte 0 last (E ENV22) | E |
| 7 | **Volume header** | on-disk big-endian (SGI labelling) | I |
| 8 | **Device registers** | CRIME and MACE register spaces are declared big-endian in QEMU; a little-endian CPU reads 64-bit registers swapped and narrower accesses fault (CRIME) or read 0 (MACE) (plan, spike note). The MC on IP20/22/24: the 32-bit registers sit on one half of the 64-bit bus, so a little-endian CPU finds at `+0` the register big-endian code finds at `+4` (the P22 and P20 pages describe it, I; not re-derived). Whether real silicon swaps is U | plan |
| 9 | **Network protocol data** (BOOTP, TFTP) | network byte order, independent of CPU | I |
| 10 | **Banner** | `version` prints "PROM Monitor (BE)" (E P32); a little-endian build changes it, which is the one deliberate visible difference (the `IP17` PROM has `endian` and `e2endian` commands, BO) | E |
| 11 | **"XFER"** | keep as bytes (section 10) | E |
| 12 | **Opposite-endian rule** | inverted (section 8) | E |
| 13 | **MBR, FAT, ISO structures** | all little-endian by definition, no swap | E |

## 12. Open questions, in priority order

Each has the smallest experiment that settles it. None needs physical hardware except where noted
and then only as a proposal.

1. **Does a PROM that implements this specification boot `osloader` to the kernel hand-off?** The whole
   comparison rests on Jazz behaviour. Experiment: build the minimum (SPB, tree with ARC numbers, ARC
   descriptors, FAT `Open`/`Read`/`Seek`, console with SGR, `Execute` of an LE ECOFF) on QEMU `o2` with
   the LE CPU option, and replay the trace: the `Seek`/`Read` sequence the [trace scripts](magnum-trace/) record
   (417 seeks, 417 reads in an installed boot) against an NT disk image. Pass: `osloader` reaches `FlushAllCaches` and the
   kernel entry with the loader block of TRACE 4.6.
2. **Can the Indy MC map RAM at physical `0x600000`?** NT's loader links at 6 MiB. P20 and P22 record
   RAM at `0x08000000` and an 8 KiB alias at zero only; no bank is programmed at 0. This is plan open
   question 1. Smallest experiment: store and load at `0x600000` after writing a bank base of 0 into
   MEMCFG (a hardware proposal that needs owner agreement; iris answers only for the model).
3. **Does SGI's raw disk path serve unaligned byte reads and seeks?** Only needed if the rewrite reuses
   the SGI driver; the contract is to serve them regardless. Experiment: small big-endian test program
   under the stock PROM: `Open` a disk `partition(0)`, `Seek` to 100, `Read` 62 bytes, compare to the
   same read at offset 0.
4. **What byte sequences does SGI's PS/2 console input return for F-keys, Page Down, arrows, Esc?**
   `SETUPLDR` tests for the single byte `0x9b`, and both loaders need ARC's `CSI` forms. Experiment: the same test program reads `ConsoleIn`
   and prints bytes for each key; or read the layout table at `0x8101ffb8`.
5. **Do all non-zero-size components return data from `GetConfigurationData`?** `OSLOADER` fails on a
   status error. Experiment: `hinv -t -v` on the stock PROM (QEMU `o2`) and check each node with size
   against the data line.
6. **Does `SETUPLDR` cope with `video()` as `CONSOLEOUT`?** It parses it (`0x80608248`-`0x80608320`). Experiment: run
   `SETUPLDR` on the rewrite and the Jazz firmware, compare the loader block's video path, or change
   the value on the Jazz run under gdb to `video()`.
7. **Do the loaders assume console ids 0 and 1?** Yes: `setupldr` and `arcinst` use them as literals (section 9), so the rewrite must pre-open them. Experiment, if still wanted: on `magnum`, make `Open` return 2 and 3
   (gdb breakpoint) and watch for failure.
8. **Does SGI's `Execute` leave a stale `LoadedProgram` after a failed attempt?** `OSLOADER` takes the first
   one it finds and fails with status `0x10` only when there is none. Experiment: call `Execute` twice from a test program and dump the
   descriptor list (an SGI `sash` command monitor or the tree dump).
9. **Which reset does the HAL assert on the O2, and where does the first stage land?** Needs the
   CRIME or MACE reset source; the first stage's soft-reset test is Status bits 20:19 or CRIME word
   `0x14000008` bits 13:12 (E P32). Experiment: on QEMU `o2`, trigger each reset source from a test
   program and observe the first stage's path (blink loop, `XFER`, or cold start).
10. **SGI's `GetTime` year basis and the eighth halfword.** Experiment: call it from the test program
    and print the record against `date`.
11. **Does the HAL need the SPB version/revision, the private vector or a larger vector?** The shipped
    MIPS HALs do not (E REQ 4.6); our HAL decides. No experiment needed unless it uses the vector.
12. **Memory above 256 MiB on the O2.** NT's allocator and PFN database accept it (REQ 2) but the SGI
    descriptor builder lists only the first 256 MiB (I). Experiment: boot with 1 GiB and read the
    descriptor list.
13. **Indy root identifier and the SCSI, keyboard identifiers.** Experiment: `hinv -t -v` on the stock
    PROM under iris (IP24) and QEMU `o2` (IP32); record the strings.
14. **Does the SGI ECOFF loader accept the NT section flags?** It reads by the a.out header, so it
    probably does (E B-P32). Experiment: `Load` `SETUPLDR` on the stock PROM (the header says it
    will be refused as "opposite endian" after loading, which still shows the section handling).
15. **IP27 and IP35 SPB layout and 8-byte vector entries** (K27). Only matters for the later Origin
    work; reading the IP35 PROM's block builder settles it.

## 13. How the new binary facts were obtained

Method: Capstone (MIPS64, big-endian for the PROMs, little-endian for `SETUPLDR`) over the held
images, with the address mapping P32 and IN32 use (O2: text is image offset plus `0x80ff6d00`, read-only data `0x80ff6cf8`, initialised data `0x80ff6cf0`, after the 4.18 image's `0x100`-byte header, with an 8-byte `{address, length}` record before each chunk; flash code at `0xbfc00000 + flash offset`, image offset minus `0x100`). The text base was
checked against P32's entry function: the branch at file `0x9300` reaches file `0x9348`, which is `0x81000048` under this base. The first review corrected the instruction addresses that had been quoted 8 bytes low, and the second spot-checked the cited ones: the vector table at `0x81058840` (data base `0x80ff6cf0`, not the read-only base) lists every vector entry address quoted in section 3. Scripts and output stayed in scratch; no decompiler output is reproduced here.

| Fact | Address, image |
|---|---|
| Console parser enters CSI state on `0x9b` and `ESC [` | `0x81032a88` (state 2 register), `0x81032b10`, `0x81032b34`; B-P32 |
| SGR handles 0, 1, 4, 7 only | `0x81031f58`-`0x81031fd0`; parameter fetch `0x81031dfc`; B-P32 |
| Environment lookup is case-insensitive | `0x81040850` -> `0x810408b4`, per-character lower-case helper `0x81045fe0`; B-P32 |
| Cache key composed by byte/halfword stores then a word load | `0x81003870`-`0x810039e0`; B-P32 |
| Seek: modes 0 and 1, first word is high | `0x8100f180`-`0x8100f224`; B-P32 |
| Volume header magic is the only label magic; no `CD001`, EFS, `0xaa55` | scan of code immediates and image bytes; B-P32 |
| `ls` error "no recognizable file system on device" | `0x81047d3c`; B-P32 |
| Load honours the link address, loads by a.out header | `0x81015374`-`0x810153e0`, `0x810154c4`-`0x81015700`; B-P32 |
| Vector entries 3-7 call `0xbfc00100` with reasons 3, 4, 5, 6, 2 | `0xbfc015f0`-`0xbfc016c4`; B-P32 |
| `SETUPLDR` skips `GetDisplayStatus` unless the version test passes and length is above `0x90`; defaults 80 by 25 | `0x806062b4`-`0x8060632c`; `.data` `0x80640b34`, `0x80640b38`; B-SL |
| `SETUPLDR` does not reference the `ARCS` signature | search of code and data; B-SL |
| Same ESC / `0x9b` test pair in the Indigo2 image | `0xbfc35828`-`0xbfc35854`; B-P22 |

The NT `OSLOADER` image was unpacked from its cabinet for the reviews (`b906a56c...`, as in REQ); the `OSLOADER`
addresses quoted above are from it. No physical machine was touched. No restricted source, the Windows Research Kernel or leaked NT source
was read.
