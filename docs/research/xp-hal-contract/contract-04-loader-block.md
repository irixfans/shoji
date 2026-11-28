# Contract 04: loader parameter block and extension (x86, NT 5.1 and 5.2)

Writer: quarantined WRK reader; Reviewer: independent reviewer who has not read the WRK (agent), date 2026-11-27, status: cleared with the changes listed in review.md

Ratings and evidence keys: [contract-00-index.md](contract-00-index.md). Layouts are for 32-bit x86, 4-byte pointers, default packing. The drafts' offsets were hand-computed; this note re-derives them from public layouts and rates them accordingly. Descriptions of what the kernel does with each field (column "kernel use") are writer only unless marked.

## 1. LOADER_PARAMETER_BLOCK (size 0x68 on 4.0 SP3-late through 5.2)

Layout evidence for every row: GC `loader_parameter_block.htm` (size 0x68 "late 4.0 to 5.2"; offsets in the x86 column for versions 3.10 to 6.0) and RO `reactos/arc/arc.h` (member order). Both agree with the draft. Rating of the offsets and names: VXP and V52 (the Chappell table spans XP and 5.2). The two XP-binary spot checks (offsets 0x18 and 0x24) are marked VXP-binary.

| Off | Field | Size | Kernel use (all WO unless noted) |
|---|---|---|---|
| 00 | LoadOrderListHead (list of loaded-image entries) | 8 | The first entry is the kernel, the second the HAL; later entries are boot drivers. The kernel takes this for granted. |
| 08 | MemoryDescriptorListHead (list of memory descriptors) | 8 | Memory manager; list assumed in ascending base-page order. |
| 10 | BootDriverListHead (boot driver entries: Link, FilePath, RegistryPath, pointer to the loaded-image entry) | 8 | Boot-driver handling. Entry layout: RO `arc.h` (BOOT_DRIVER_LIST_ENTRY). |
| 18 | KernelStack | 4 | Per-processor idle stack; on the boot processor the kernel overwrites it with static storage (VXP-binary). |
| 1C | Prcb | 4 | Per-processor hand-shake value; the kernel clears it when a processor finishes its start-up (contract 03). |
| 20 | Process | 4 | Not seen used. |
| 24 | Thread | 4 | Per-processor idle thread; boot processor overwritten (VXP-binary). |
| 28 | RegistryLength | 4 | System hive size. |
| 2C | RegistryBase | 4 | System hive image; NULL means create the hive from scratch. |
| 30 | ConfigurationRoot (PCONFIGURATION_COMPONENT_DATA) | 4 | Hardware tree copied into the registry; also searched by KeFindConfigurationEntry and KeFindConfigurationNextEntry. A NULL root is accepted. |
| 34 | ArcBootDeviceName | 4 | I/O manager, ARC-name links. |
| 38 | ArcHalDeviceName | 4 | Same. |
| 3C | NtBootPathName | 4 | Used to build the system root. |
| 40 | NtHalPathName | 4 | I/O manager. |
| 44 | LoadOptions | 4 | See 04.1. |
| 48 | NlsData | 4 | Pointers to the ANSI, OEM and case tables (contiguous); copied early. |
| 4C | ArcDiskInformation (list of ARC_DISK_SIGNATURE) | 4 | Drive-letter assignment. |
| 50 | OemFontFile | 4 | Boot video. |
| 54 | SetupLoaderBlock | 4 | NULL unless Setup runs. |
| 58 | Extension | 4 | Section 2. |
| 5C | u.I386.CommonDataArea | 4 | ABIOS area, processor 0 only (WO). |
| 60 | u.I386.MachineType | 4 | Low byte is the ISA/EISA/MCA family; kept as the kernel's machine-type variable. |
| 64 | u.I386.VirtualBias | 4 | Non-zero when booted with the 3 GB option. |

- 04.1 (VXP for the names; WO for the semantics) The kernel does substring searches of LoadOptions. The strings PERFMEM, BURNMEMORY, NOGUIBOOT, SOS, MININT, INRAM, YEAR, NOEXECUTE and NUMPROC occur in the XP SP3 kernel image. RELOCATEPHYSICAL does not; it is a 5.2 SP1 fact at most. That the loader upper-cases the string is writer only. (BIN)
- 04.2 (SEB) The HAL images in the XP SP3 set load at base 0x80010000 in the high-half kernel address space. (BIN: `measurements/pe-headers.txt`)
- 04.3 (WO; warning) The draft's layout of the loaded-image entry (0x4C bytes: InLoadOrderLinks 0, ExceptionTable 8, ExceptionTableSize 0xC, GpValue 0x10, NonPagedDebugInfo 0x14, DllBase 0x18, EntryPoint 0x1C, SizeOfImage 0x20, FullDllName 0x24, BaseDllName 0x2C, Flags 0x34, LoadCount 0x38, SectionPointer 0x3C, CheckSum 0x40, LoadedImports 0x44, PatchInformation 0x48) is not corroborated by any public source found; the public header shows only a pointer to the entry. Do not build on it without a debugger check.
- 04.4 (V52; XP not separately checked) ARC_DISK_SIGNATURE is 0x28 bytes: ListEntry 0, Signature 8, ArcName 0xC, CheckSum 0x10, ValidPartitionTable 0x14, xInt13 0x15, IsGpt 0x16, Reserved 0x17, GptSignature[16] 0x18. The GPT fields are an XP SP1/5.2 addition per the public header; their presence on XP RTM is UNV. (RO `reactos/arc/arc.h`)

## 2. LOADER_PARAMETER_EXTENSION

The extension grew with each release, and its Size field says how much the loader supplied. The draft gave the 5.2 SP1 layout (size 0x58). Public layout source for all columns: RO `reactos/arc/arc.h` (conditional by release, itself derived from Chappell's study). None of these sizes was checked in a binary. Rating of the table below: V52 for the 5.2 SP1 column; UNV for the XP columns (public secondary source only).

| Off | Field | XP RTM | XP SP1 and later | 5.2 SP1 |
|---|---|---|---|---|
| 00 | Size | yes | yes | yes |
| 04 | Profile (PROFILE_PARAMETER_BLOCK, 16 bytes: Status, Reserved, DockingState, Capabilities as USHORT; DockID, SerialNumber as ULONG) | yes | yes | yes |
| 14 | MajorVersion | yes | yes | yes |
| 18 | MinorVersion | yes | yes | yes |
| 1C, 20 | InfFileImage, InfFileSize | yes | yes | yes |
| 24 | TriageDumpBlock | yes | yes | yes |
| 28 | LoaderPagesSpanned | yes | yes | yes |
| 2C | HeadlessLoaderBlock | yes | yes | yes |
| 30 | SMBiosEPSHeader | yes | yes | yes |
| 34, 38 | DrvDBImage, DrvDBSize | yes | yes | yes |
| 3C | NetworkLoaderBlock | absent | yes | yes |
| 40, 44 | HalpIRQLToTPR, HalpVectorToIRQL | absent | absent | yes |
| 48 | FirmwareDescriptorListHead (8 bytes) | absent | absent | yes |
| 50, 54 | AcpiTable, AcpiTableSize | absent | absent | yes |
| total | | 0x3C | 0x40 | 0x58 |

- 04.5 (V52 for names and offsets of the MajorVersion and MinorVersion pair; WO for the rest) The kernel checks the extension Size before reading newer fields (the network block and a full-size test before headless set-up). The Major and Minor versions are the numbers reported in MISMATCHED_HAL type 3 (MS `bug-check-0x79--mismatched-hal.md`, rated in contract 03).
- 04.6 (WO; warning) LoaderPagesSpanned is rounded up by the memory manager to a 4 MB multiple (non-PAE) as the boot-image size.
- 04.7 (dropped) The draft said a HAL that wants an inline-TPR kernel must export two tables with the names of fields 0x40 and 0x44 and that the loader fills the fields from the HAL. No shipped XP SP3 HAL exports such symbols (`measurements/hal-exports-imports.txt`), the fields do not exist before 5.2, and the kernel flavour concerned is a non-default build. Removed from the contract.
- 04.8 (UNV) Whether any shipped HAL reads other extension fields (ACPI override tables, SMBIOS header, profile block) is not determined.

## 3. Memory descriptors and types

MEMORY_ALLOCATION_DESCRIPTOR is 0x14 bytes: ListEntry 0, MemoryType 8, BasePage 0xC, PageCount 0x10 (pages of 4 KB). VXP; V52 (GC `memory_allocation_descriptor.htm`: stable in 32-bit builds; RO `arc.h`).

TYPE_OF_MEMORY values (VXP; V52; GC `type_of_memory.htm` and RO `arc.h`, values and names identical to the draft; the XP-and-later additions are noted): 0 LoaderExceptionBlock, 1 LoaderSystemBlock, 2 LoaderFree, 3 LoaderBad, 4 LoaderLoadedProgram, 5 LoaderFirmwareTemporary, 6 LoaderFirmwarePermanent, 7 LoaderOsloaderHeap, 8 LoaderOsloaderStack, 9 LoaderSystemCode, 0xA LoaderHalCode, 0xB LoaderBootDriver, 0xC LoaderConsoleInDriver, 0xD LoaderConsoleOutDriver, 0xE LoaderStartupDpcStack, 0xF LoaderStartupKernelStack, 0x10 LoaderStartupPanicStack, 0x11 LoaderStartupPcrPage, 0x12 LoaderStartupPdrPage, 0x13 LoaderRegistryData, 0x14 LoaderMemoryData, 0x15 LoaderNlsData, 0x16 LoaderSpecialMemory, 0x17 LoaderBBTMemory (5.0 and later), 0x18 LoaderReserve (5.0 and later), 0x19 LoaderXIPRom, 0x1A LoaderHALCachedMemory, 0x1B LoaderLargePageFiller (these last three from 5.1).

What the kernel does with each type (WO for every row; warning: the writer read the memory manager, no public source describes this):

| Type | Kernel behaviour |
|---|---|
| 0, 1, 9, 0xA, 0xB to 0x12, 0x14, 0x18, 0x1B | treated as in use; page-frame entries marked active |
| 2 | free memory; also a candidate for the largest free run used as a boot-time page source |
| 3 | pages go to the bad-page list; not counted as physical memory; used by the BURNMEMORY option |
| 4, 5, 8 | treated like free (reclaimed) and eligible for the largest-free-run search |
| 6 | no frame entries, excluded from the page count, skipped |
| 7 | in use at start, reclaimed later; also holds page tables mapping the registry |
| 0x13 | reclaimed after the hive is copied unless the keep-boot-registry option is on |
| 0x15 | reclaimed after the NLS tables are copied |
| 0x16 | no frame entries; excluded from the count |
| 0x17 | no frame entries; excluded |
| 0x19 | marked ROM-backed; never freed |
| 0x1A | excluded from the memory count and from the largest-free search; otherwise in use |

- 04.9 (WO) Memory counted as OS-visible: everything except types 3, 6, 0x16 and 0x17. How a HAL uses the descriptor list is not visible in the reviewed source (UNV). Warning for SGI Visual Workstation work: type 0x16 reaches the kernel with no frame entries, which is the documented property relied on elsewhere in this project, but this note only has the writer's word on it.
- 04.10 (dropped) The draft's parenthetical about the loader's own routine having to stay in step with the kernel's counting rules is a close paraphrase of a source comment, not a fact about the interface.

## 4. ARC configuration tree

- 04.11 (V52; XP not separately checked; ARC types are fixed by the firmware specification) CONFIGURATION_COMPONENT_DATA is 0x34 bytes: Parent 0, Child 4, Sibling 8, ComponentEntry 0xC (0x24 bytes), ConfigurationData 0x30. CONFIGURATION_COMPONENT: Class 0, Type 4, Flags 8 (bit-field: Failed, ReadOnly, Removable, ConsoleIn, ConsoleOut, Input, Output), Version 0xC (USHORT), Revision 0xE, Key 0x10, AffinityMask 0x14, ConfigurationDataLength 0x18, IdentifierLength 0x1C, Identifier 0x20. Classes: System, Processor, Cache, Adapter, Controller, Peripheral, Memory. The type enumeration runs from 0 to 0x28 and includes the x86 types DockingInformation (0x26), RealModeIrqRoutingTable (0x27) and RealModePCIEnumeration (0x28). (RO `arc.h`)
- 04.12 (VXP for the names; WO for the rules) The kernel copies the tree into the registry hardware description and derives bus numbers from adapters directly under the system node: EISA, TurboChannel, SCSI (as Internal) and MultiFunctionAdapter nodes whose identifier is matched case-insensitively against ISA, MCA, PCI, VME, PCMCIA, CBUS, MPIPI and MPSA (anything else is Internal); a component of class System is forced to type ArcSystem. The identifier strings ISA, MCA, PCI, VME, PCMCIA, CBUS, MPIPI and MPSA occur in the XP SP3 kernel image; the matching rule is writer only. (BIN)
- 04.13 (VXP) The three ACPI HALs (halacpi, halaacpi, halmacpi) import KeFindConfigurationNextEntry; the other four do not; its prototype is PCONFIGURATION_COMPONENT_DATA(PCONFIGURATION_COMPONENT_DATA Child, CONFIGURATION_CLASS, CONFIGURATION_TYPE, PULONG Key OPTIONAL, PCONFIGURATION_COMPONENT_DATA *Resume), five arguments, pop 20. (BIN)
- 04.14 (UNV) Which components a HAL needs from the tree (processor and bus entries from detection) is not determinable from the kernel side.

## 5. Setup loader block

- 04.15 (WO; warning) SetupLoaderBlock is non-NULL during Setup. The kernel reads only its Flags: 1 = remote boot, 2 = text-mode setup. Other flags (console 0x80, remote install 0x200, sysprep 0x400, xInt13 0x800, rollback 0x1000) and the remaining fields are loader and Setup only; offsets not computed.

## 6. Open items

- Extension validity check and expected Major/Minor values.
- Which loader fields the real HAL reads (the shipped HALs read the configuration tree, 04.13; others not determined).
- Layout of the loaded-image entry (04.3).
