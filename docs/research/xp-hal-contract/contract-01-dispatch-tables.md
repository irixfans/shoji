# Contract 01: HalDispatchTable and HalPrivateDispatchTable (x86, NT 5.1 and 5.2)

Writer: quarantined WRK reader; Reviewer: independent reviewer who has not read the WRK (agent), date 2026-11-27, status: cleared with the changes listed in review.md

Ratings and evidence keys are defined in [contract-00-index.md](contract-00-index.md). In short: VXP = verified for XP SP3, V52 = verified for 5.2 only, SEB = software expectation from a shipped XP SP3 binary, UNV = unverified, WO = writer only (kept with a warning). 5.2 means Server 2003 as a family; the public layout sources (Vergilius, Chappell) are for SP2, not SP1.

## 1. How the tables reach a HAL

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 01.1 | Both tables are data exported by the kernel (`HalDispatchTable`, `HalPrivateDispatchTable`). | VXP | BIN: both exported by ntoskrnl.exe and ntkrnlmp.exe; GC dispatch/private pages |
| 01.2 | All seven shipped XP SP3 HALs import both tables as data and write routine pointers into them during start-up. | SEB | BIN: `measurements/hal-stores-into-dispatch-tables.txt` |
| 01.3 | The kernel image carries both tables pre-filled: the Version dword plus a kernel default routine in most slots. A HAL overwrites only what it implements. Slots with no default hold NULL: dispatch +0x10 (Spare1) and +0x3C (HalGetDmaAdapter); private +0x28 (HalFindBusAddressTranslation) and +0x2C (HalResetDisplay). | VXP | BIN: `measurements/dispatch-table-kernel-image.txt`; GC dispatch page ("initially has the kernel's built-in implementations of most (but not all)") and private page ("no default") |
| 01.4 | The draft guessed that HalGetDmaAdapter also has a kernel default routine. It does not on XP SP3: the slot is NULL until a HAL or bus driver fills it. | VXP | BIN; GC dispatch page ("no default") |
| 01.5 | No shipped HAL fills every slot, so no slot is mandatory for every HAL. | SEB | BIN: store sets differ per HAL (see 4) |
| 01.6 | HalDispatchTable is 0x58 bytes on 5.1 through 6.0. HalPrivateDispatchTable is 0x4C bytes on 5.1 (19 slots) and 0x50 bytes on 5.2 (20 slots). | VXP (0x58, 0x4C); V52 (0x50) | BIN: next kernel data starts 0x58 and 0x4C after the tables; GC both pages |

## 2. Version numbers

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 01.7 | HalDispatchTable.Version is 3 in the kernel image on XP SP3 (UP and MP kernels). It is 3 for every release from 5.1 to 6.0, so 5.2 also uses 3. | VXP; V52 | BIN: first dword of the table; GC dispatch page version table; RO sdk/include/xdk/haltypes.h (HAL_DISPATCH_VERSION 3 from XP up to before Windows 7) |
| 01.8 | HalPrivateDispatchTable.Version is 2 in the kernel image on XP SP3, and is also 2 on 5.2. The number did not change when 5.2 inserted a slot, so Version cannot tell the 0x4C XP layout from the 0x50 5.2 layout. | VXP; V52 | BIN; GC private page version table (5.1 size 0x4C and 5.2 size 0x50 both Version 2) |
| 01.9 | The kernel image supplies the Version values statically. A HAL reads the dispatch Version; it does not set it. | VXP | BIN: values present in image data; no HAL stores to offset 0 of either table |
| 01.10 | Four shipped XP SP3 HALs (halmps, halapic, halaacpi, halmacpi) compare the dispatch Version with 3 before storing the newer slots (InitPnpDriver +0x34, GetDmaAdapter +0x3C, GetInterruptTranslator +0x40; halmps also stores private +0x0C and +0x2C inside the same gate). If Version is below 3 they skip those stores. | SEB | BIN: halmps code path read; compare seen in the other three by scan. The scan found no compare in hal, halacpi or halsp, and none against the private Version in any HAL (lower bound) |

## 3. HalDispatchTable (size 0x58; layout the same on 5.1 and 5.2)

Prototypes: GC dispatch page and RO xdk/haltypes.h agree with each other. Default behaviour in the last column was read from the XP SP3 kernel image; "pageable routine" means a default exists in pageable kernel code and its body was not examined.

| Off | Member | Prototype | Kernel default (XP SP3 image) | Direct references in the XP SP3 MP kernel | Rating |
|---|---|---|---|---|---|
| 00 | Version | ULONG | 3 | n/a | VXP |
| 04 | HalQuerySystemInformation | NTSTATUS(HAL_QUERY_INFORMATION_CLASS, ULONG size, PVOID buffer, PULONG returned) | pageable routine | one call site | VXP |
| 08 | HalSetSystemInformation | NTSTATUS(HAL_SET_INFORMATION_CLASS, ULONG size, PVOID buffer) | pageable routine | none found | VXP |
| 0C | HalQueryBusSlots | NTSTATUS(PBUS_HANDLER, ULONG, PULONG, PULONG) | pageable routine | none found | VXP |
| 10 | Spare1 | ULONG | 0 | none | VXP |
| 14 | HalExamineMBR | FASTCALL VOID(PDEVICE_OBJECT, ULONG sector size, ULONG MBR type, PVOID *buffer) | the kernel's exported HalExamineMBR | none found | VXP |
| 18 | HalIoAssignDriveLetters | FASTCALL VOID(PLOADER_PARAMETER_BLOCK, PSTRING NtDeviceName, PUCHAR NtSystemPath, PSTRING NtSystemPathString) | the kernel's exported IoAssignDriveLetters | none found | VXP |
| 1C | HalIoReadPartitionTable | FASTCALL NTSTATUS(PDEVICE_OBJECT, ULONG sector size, BOOLEAN return recognised, PDRIVE_LAYOUT_INFORMATION *) | the kernel's exported IoReadPartitionTable | none found | VXP |
| 20 | HalIoSetPartitionInformation | FASTCALL NTSTATUS(PDEVICE_OBJECT, ULONG, ULONG, ULONG) | the kernel's exported IoSetPartitionInformation | none found | VXP |
| 24 | HalIoWritePartitionTable | FASTCALL NTSTATUS(PDEVICE_OBJECT, ULONG, ULONG, ULONG, PDRIVE_LAYOUT_INFORMATION) | the kernel's exported IoWritePartitionTable | none found | VXP |
| 28 | HalReferenceHandlerForBus | FASTCALL PBUS_HANDLER(INTERFACE_TYPE, ULONG bus) | returns NULL | none found | VXP |
| 2C | HalReferenceBusHandler | FASTCALL VOID(PBUS_HANDLER) | bare return | none found | VXP |
| 30 | HalDereferenceBusHandler | FASTCALL VOID(PBUS_HANDLER) | same code as +2C | none found | VXP |
| 34 | HalInitPnpDriver | NTSTATUS(VOID) | returns STATUS_NOT_SUPPORTED (0xC00000BB), no arguments | one call site | VXP |
| 38 | HalInitPowerManagement | NTSTATUS(PPM_DISPATCH_TABLE driver, PPM_DISPATCH_TABLE *hal) | returns STATUS_NOT_SUPPORTED, pops 8 bytes | none found | VXP |
| 3C | HalGetDmaAdapter | PDMA_ADAPTER(PVOID context, PDEVICE_DESCRIPTION, PULONG map registers) | NULL, no default | none found | VXP |
| 40 | HalGetInterruptTranslator | NTSTATUS(INTERFACE_TYPE parent, ULONG parent bus, INTERFACE_TYPE bridge, USHORT size, USHORT version, PTRANSLATOR_INTERFACE, PULONG bridge bus) | pageable routine | none found | VXP |
| 44 | HalStartMirroring | NTSTATUS(VOID) | pageable routine | one call site | VXP |
| 48 | HalEndMirroring | NTSTATUS(ULONG pass) | returns STATUS_NOT_SUPPORTED, pops 4 bytes | two call sites | VXP |
| 4C | HalMirrorPhysicalMemory | NTSTATUS(PHYSICAL_ADDRESS, LARGE_INTEGER) | returns STATUS_NOT_SUPPORTED, pops 16 bytes | two call sites | VXP |
| 50 | HalEndOfBoot | VOID(VOID) | bare return | one call site | VXP |
| 54 | HalMirrorVerify | NTSTATUS(PHYSICAL_ADDRESS, LARGE_INTEGER) | same code as +4C | one call site | VXP |

Notes on this table:

- 01.11 (VXP; BIN, GC) The memory-mirroring slots are referenced by the XP SP3 kernel, so the draft's "no caller" for them held only for the reviewed source subset. All shipped XP HALs leave them at the kernel default.
- 01.12 (VXP; BIN) The four partition and drive-letter slots default to the kernel's own exported Io routines. The HALs also export Io routines of the same names. These are stdcall wrappers that load the first two arguments into ecx and edx and call the kernel's FASTCALL entry through an import slot. A HAL does not have to implement partition logic.
- 01.13 (WO; warning) Draft claims about when particular slots are called, and by which kernel component: HalQuerySystemInformation is used for NUMA topology after HalInitSystem phase 0, for frame-buffer caching during CPU set-up (a FALSE answer disables PAT/MTRR use), for the maximum hot-plug address during memory-manager phase 0, for profile-source information and for error information classes; HalSetSystemInformation sets the profile interval and registers a kernel error handler; HalInitPnpDriver runs from I/O-manager start-up after power-driver set-up and its status is ignored; HalEndOfBoot runs when the boot is accepted into the last-known-good set. The kernel tests only for success. Only the existence of the call sites is corroborated (column 5); the when and why are writer only.
- 01.14 (WO; warning) Callers of the other slots (PnP, power, DMA, debugger) live in components outside the reviewed source and are not identified.

## 4. HalPrivateDispatchTable

Two offset columns: XP (5.1, size 0x4C) and 5.2 (size 0x50). The 5.2 layout inserts HalAllocateMapRegisters at +0x30 and so moves every later member up by 4. This is the largest XP-versus-5.2 difference in this note. Prototypes follow GC private page (types for pHal... and pKd... also appear in the public WDK header in RO xdk/haltypes.h and xdk/kdtypes.h).

| XP | 5.2 | Member | Prototype | Kernel default (XP SP3 image) | HALs that store it (XP SP3 scan, lower bound) | Rating |
|---|---|---|---|---|---|---|
| 00 | 00 | Version | ULONG | 2 | none | VXP, V52 |
| 04 | 04 | HalHandlerForBus | FASTCALL PBUS_HANDLER(INTERFACE_TYPE, ULONG) | returns NULL | hal, halapic, halmps, halsp | VXP, V52 |
| 08 | 08 | HalHandlerForConfigSpace | FASTCALL PBUS_HANDLER(BUS_DATA_TYPE, ULONG) | returns NULL | same four | VXP, V52 |
| 0C | 0C | HalLocateHiberRanges | VOID(PVOID memory map) | pageable routine | all except halsp | VXP, V52 |
| 10 | 10 | HalRegisterBusHandler | NTSTATUS(INTERFACE_TYPE, BUS_DATA_TYPE, ULONG, INTERFACE_TYPE, ULONG, ULONG, PINSTALL_BUS_HANDLER, PBUS_HANDLER *) | pageable routine | hal, halapic, halmps, halsp | VXP, V52 |
| 14 | 14 | HalSetWakeEnable | VOID(BOOLEAN) | default present | halacpi, halaacpi, halmacpi | VXP, V52 |
| 18 | 18 | HalSetWakeAlarm | NTSTATUS(ULONGLONG, PTIME_FIELDS) (the draft said VOID; GC lists NTSTATUS) | default present | the three ACPI HALs | VXP, V52 |
| 1C | 1C | HalPciTranslateBusAddress | BOOLEAN(INTERFACE_TYPE, ULONG, PHYSICAL_ADDRESS, PULONG, PPHYSICAL_ADDRESS) | short kernel routine (shared with +20) | all seven | VXP, V52 |
| 20 | 20 | HalPciAssignSlotResources | NTSTATUS(PUNICODE_STRING, PUNICODE_STRING, PDRIVER_OBJECT, PDEVICE_OBJECT, INTERFACE_TYPE, ULONG, ULONG, PCM_RESOURCE_LIST *) | short kernel routine (shared with +1C) | all seven | VXP, V52 |
| 24 | 24 | HalHaltSystem | VOID(VOID) | an endless loop | hal, halacpi, halaacpi, halmacpi, halsp; not seen in halapic or halmps | VXP, V52 |
| 28 | 28 | HalFindBusAddressTranslation | BOOLEAN(PHYSICAL_ADDRESS, PULONG, PPHYSICAL_ADDRESS, PULONG_PTR, BOOLEAN) | NULL | all seven; halmps and halapic also store a second value only if the slot is still NULL | VXP, V52 |
| 2C | 2C | HalResetDisplay | BOOLEAN(VOID) | NULL | all seven | VXP, V52 |
| absent | 30 | HalAllocateMapRegisters | NTSTATUS(PADAPTER_OBJECT, ULONG, ULONG, PMAP_REGISTER_ENTRY) | n/a on XP | n/a | V52 only (XP has no such slot) |
| 30 | 34 | KdSetupPciDeviceForDebugging | NTSTATUS(PVOID loader block OPTIONAL, PDEBUG_DEVICE_DESCRIPTOR) | default present | all except halsp | VXP, V52 |
| 34 | 38 | KdReleasePciDeviceForDebugging | NTSTATUS(PDEBUG_DEVICE_DESCRIPTOR) | default present | all except halsp | VXP, V52 |
| 38 | 3C | KdGetAcpiTablePhase0 | PVOID(PLOADER_PARAMETER_BLOCK, ULONG signature) | default present | the three ACPI HALs | VXP, V52 |
| 3C | 40 | KdCheckPowerButton | VOID(VOID) | bare return | all except halsp | VXP, V52 |
| 40 | 44 | HalVectorToIDTEntry | UCHAR(ULONG vector) | default present | none stored; the HALs call it through the table and use the result in al | VXP, V52 |
| 44 | 48 | KdMapPhysicalMemory64 | PVOID(PHYSICAL_ADDRESS, ULONG pages) | returns 0, pops 12 bytes | all seven except halsp | VXP, V52 |
| 48 | 4C | KdUnmapVirtualAddress | VOID(PVOID, ULONG pages) | bare return, pops 8 bytes | all seven except halsp | VXP, V52 |

(For the XP column the Kd and vector rows are VXP by binary; the 5.2 column is V52 by GC only. The 5.2 offsets were not read from a 5.2 binary.)

- 01.15 (SEB; BIN) A HAL that wants a non-default HalVectorToIDTEntry would have to store it; none of the seven shipped XP HALs does.
- 01.16 (VXP; BIN, GC) The draft's table gave the 5.2 offsets, so every private-table offset from +0x30 up, and the whole Kd and vector section, is off by 4 on XP. An XP HAL must use the XP column.
- 01.17 (WO; warning) The draft said the private table "implies" ACPI table lookup must work before HalInitSystem phase 0 completes. That is an inference with no evidence; it is removed from the contract.

## 5. Open items

- 5.2 binaries were not available, so every 5.2 column rests on public documentation, not on the 5.2 kernel image.
- Kernel callers in PnP, power, DMA and debugger components and their timing: not identified.
- Bodies of the pageable default routines: not examined.
