# Contract 06: boot video, display ownership and the debugger transport (x86, NT 5.1 and 5.2)

Writer: quarantined WRK reader; Reviewer: independent reviewer who has not read the WRK (agent), date 2026-11-27, status: cleared with the changes listed in review.md

Ratings and evidence keys: [contract-00-index.md](contract-00-index.md). The writer had no source or header for the boot-video library and so declined to state its interface; the shipped XP SP3 bootvid.dll and kdcom.dll were read as data here and fill that gap.

## 1. Boot video library (bootvid.dll)

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 06.1 | The XP SP3 bootvid.dll exports 11 names: VidInitialize, VidResetDisplay, VidCleanUp, VidDisplayString, VidDisplayStringXY, VidSetScrollRegion, VidSetTextColor, VidBitBlt, VidBufferToScreenBlt, VidScreenToBufferBlt, VidSolidColorFill. The XP SP3 kernels import 10 of them (all but VidDisplayStringXY). | VXP | BIN: `measurements/kdcom-bootvid-imports-exports.txt`, `measurements/kernel-hal-imports.txt` |
| 06.2 | Argument counts, from the bytes the routines pop: VidInitialize 1, VidResetDisplay 1, VidCleanUp 0, VidDisplayString 1, VidDisplayStringXY 4, VidSetScrollRegion 4, VidSetTextColor 1, VidBitBlt 3, VidBufferToScreenBlt 6, VidScreenToBufferBlt 6, VidSolidColorFill 5. All stdcall. | SEB | BIN: `measurements/kdcom-bootvid-export-ret-bytes.txt` |
| 06.3 | The stock XP bootvid imports from the HAL: HalInitSystem, READ_PORT_UCHAR, READ_PORT_USHORT, WRITE_PORT_UCHAR, WRITE_PORT_USHORT, WRITE_PORT_BUFFER_USHORT; from the kernel: HalPrivateDispatchTable, MmMapIoSpace, MmUnmapIoSpace, READ_REGISTER_UCHAR, WRITE_REGISTER_UCHAR, WRITE_REGISTER_USHORT, WRITE_REGISTER_ULONG. | VXP | BIN |
| 06.4 | The stock bootvid's start-up routine tests the private dispatch table's HalFindBusAddressTranslation slot (XP offset 0x28). If it is NULL the routine returns FALSE. If it is set, the routine calls it with bus address 0, receives an address space, translated address and context, and proceeds. So a stock XP bootvid on a HAL that does not set that slot gets no boot video. (The draft listed this slot as "no default" and unused by the reviewed source.) | SEB | BIN: bootvid.dll start-up code; kernel image slot has no default (contract 01) |
| 06.5 | A replacement boot video library must export the 10 names the kernel imports and can leave out VidDisplayStringXY. It does not have to import anything from the HAL. | SEB | BIN (kernel import set) |

## 2. Inbv interface (kernel side of boot video)

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 06.6 | The XP SP3 kernel exports these 12 Inbv routines: InbvAcquireDisplayOwnership, InbvCheckDisplayOwnership, InbvDisplayString, InbvEnableBootDriver, InbvEnableDisplayString, InbvInstallDisplayStringFilter, InbvIsBootDriverInstalled, InbvNotifyDisplayOwnershipLost, InbvResetDisplay, InbvSetScrollRegion, InbvSetTextColor, InbvSolidColorFill. The draft's list is complete. InbvDriverInitialize is not exported. | VXP | BIN |
| 06.7 | Argument counts from the bytes popped by the exports (stdcall): InbvAcquireDisplayOwnership 0, InbvCheckDisplayOwnership 0, InbvDisplayString 1 (PCSTR), InbvEnableBootDriver 1 (BOOLEAN), InbvEnableDisplayString 1 (BOOLEAN), InbvInstallDisplayStringFilter 1 (callback), InbvIsBootDriverInstalled 0, InbvNotifyDisplayOwnershipLost 1 (callback), InbvResetDisplay 0, InbvSetScrollRegion 4, InbvSetTextColor 1, InbvSolidColorFill 5 (four coordinates and a colour). For InbvSetScrollRegion (the export is a jump) and where the scan saw two return forms (InbvEnableDisplayString, InbvNotifyDisplayOwnershipLost) the count follows the public prototype. | VXP; RO `ndk/inbvfuncs.h` |
| 06.8 | Return types per the public prototypes (RO): InbvCheckDisplayOwnership BOOLEAN; InbvDisplayString BOOLEAN; InbvEnableDisplayString BOOLEAN (the XP SP3 export returns the previous setting, read in code); InbvResetDisplay BOOLEAN; InbvIsBootDriverInstalled BOOLEAN; the others VOID. The draft gave InbvSetTextColor a ULONG return (previous colour); the public header says VOID and the XP code was not decoded far enough to decide, so the return type of InbvSetTextColor is UNV. The reset callback type is BOOLEAN(ULONG columns, ULONG rows); the string filter takes a pointer to the string pointer. | V52; XP not separately checked |
| 06.9 | The kernel-internal helpers the draft listed as declared but not exported (InbvDriverInitialize, InbvBitBlt, buffer blits, progress-bar routines, InbvSetBootDriverBehavior, InbvGetResourceAddress, InbvSetDisplayOwnership, InbvGetDisplayState, lock helpers, serial helpers for the headless path) are not part of the HAL contract and are dropped. | n/a | review |
| 06.10 | Writer's call order in phase 1, right after HalInitSystem(1): enable the boot driver unless the NOGUIBOOT load option is present; initialise the boot video driver with the loader block (the draft passed the number 18 as a second argument); with NOGUIBOOT give up graphics ownership and disable display strings, otherwise enable display strings only when SOS is present and draw the boot bitmap; progress-bar updates at fixed points; after the session manager starts, finalise the logo and re-enable text so check-disk output is visible. | WO | The strings NOGUIBOOT and SOS are in the XP SP3 kernel; the sequence is not observed |
| 06.11 | The draft's remark that the kernel "judges the system far enough along for the boot video driver to start" was a paraphrase of a comment and carries no fact beyond the order in 06.10. Dropped. | n/a | review |
| 06.12 | Bug-check text is displayed through InbvDisplayString and not through the HAL's own display routine. | WO | |

## 3. What the HAL does about display

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 06.13 | All seven shipped XP SP3 HALs import these Inbv routines: InbvAcquireDisplayOwnership, InbvDisplayString, InbvEnableDisplayString, InbvInstallDisplayStringFilter, InbvIsBootDriverInstalled, InbvResetDisplay, InbvSetScrollRegion, InbvSetTextColor, InbvSolidColorFill. halacpi, halaacpi and halmacpi also import InbvCheckDisplayOwnership. None imports InbvNotifyDisplayOwnershipLost. | VXP | BIN: `measurements/hal-exports-imports.txt` |
| 06.14 | The HALs export HalDisplayString(PUCHAR) (one argument), HalQueryDisplayParameters (four pointers; pops 16), HalSetDisplayParameters(ULONG column, ULONG row) (pops 8) and HalAcquireDisplayOwnership(callback) (pops 4; deprecated, the callback type is BOOLEAN(ULONG columns, ULONG rows)). The XP kernel imports none of the four. The HAL display routines are thin front ends to Inbv, so a new HAL has no VGA text-mode code to write. | VXP (exports, pops); WO (front-end claim; HAL internals not read) | BIN |
| 06.15 | HalResetDisplay (private dispatch table, XP offset 0x2C, 5.2 offset 0x2C) is BOOLEAN(VOID), "put the display back in a state the HAL can write text to". The kernel image has no default (NULL). All seven shipped XP SP3 HALs store it. What it does to hardware is not determinable here. | VXP (slot, NULL default, stored by all seven); UNV (hardware action) | BIN: contract 01 |
| 06.16 | The HAL_DISPLAY_BIOS_INFORMATION values are HalDisplayInt10Bios 0, HalDisplayEmulatedBios 1, HalDisplayNoBios 2, returned for query class 9. | V52; XP not separately checked | RO `xdk/haltypes.h` |
| 06.17 | Ownership hand-off summary (writer's inference from import sets, not observed): the kernel owns the screen from the boot video driver's initialisation; a display driver taking over calls InbvNotifyDisplayOwnershipLost with its reset callback; later InbvAcquireDisplayOwnership (bug check, HAL display string) reclaims the display by calling HalResetDisplay and/or the callback. The sequence lives inside the kernel's Inbv code, which was not available. | UNV | |

## 4. Debugger transport (kdcom-class DLL)

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 06.18 | The XP SP3 kdcom.dll exports 8 routines and the XP SP3 kernels import exactly those 8: KdDebuggerInitialize0, KdDebuggerInitialize1, KdSendPacket, KdReceivePacket, KdSave, KdRestore, KdD0Transition, KdD3Transition. | VXP | BIN |
| 06.19 | Prototypes: KdDebuggerInitialize0 and 1 take the loader block (pop 4; NTSTATUS); KdSendPacket(ULONG type, PSTRING header, PSTRING data OPTIONAL, PKD_CONTEXT) pops 16; KdReceivePacket(ULONG type, PSTRING header, PSTRING data, PULONG length, PKD_CONTEXT) takes 5 (the XP export is a tail jump, so the pop was not read; the public header gives five); KdSave(BOOLEAN) and KdRestore(BOOLEAN) pop 4; KdD0Transition and KdD3Transition take none. | VXP (counts where read); V52 (RO `reactos/kddll.h`) | BIN; RO |
| 06.20 | KD_CONTEXT is 8 bytes: ULONG KdpDefaultRetries, BOOLEAN KdpControlCPending. | V52; XP not separately checked | RO `reactos/windbgkd.h` |
| 06.21 | The receive status values 0 received, 1 timeout, 2 resend, and the port read status values 0 success, 1 no data, 2 error. | WO | The public header I checked did not carry these |
| 06.22 | The shipped XP SP3 kdcom imports from the HAL: HalInitSystem, HalQueryRealTimeClock, KdComPortInUse (data), READ_PORT_UCHAR, WRITE_PORT_UCHAR; from the kernel: HalPrivateDispatchTable, InbvDisplayString, KdDebuggerNotPresent, KeFindConfigurationEntry, MmMapIoSpace, READ_REGISTER_UCHAR, WRITE_REGISTER_UCHAR, _strupr, atol, strstr. | VXP | BIN |
| 06.23 | kdcom calls private dispatch slot XP 0x3C (KdCheckPowerButton) and reads slot XP 0x38 (KdGetAcpiTablePhase0), confirming the XP offsets of contract 01. A HAL must leave a callable default in place at 0x3C. | SEB | BIN |
| 06.24 | The three ACPI HALs (halacpi, halaacpi, halmacpi) import KdRestore from kdcom.dll, so a replacement transport DLL must export that name for them. hal, halapic, halmps and halsp import nothing from kdcom.dll. | VXP | BIN |
| 06.25 | The HALs export the data symbol KdComPortInUse (initial value 0 in halmps) so the transport and HAL agree on a claimed serial port. The older KdPort* routines are no longer exported. The agreement purpose is the writer's inference. | VXP (export, kdcom imports it); WO (purpose) | BIN |
| 06.26 | The debugger transport phase 0 runs on the boot processor right after HalInitializeProcessor; phase 1 runs after HalReportResourceUsage in executive phase 1. | WO | contract 03 |
| 06.27 | DEBUG_DEVICE_DESCRIPTOR (XP layout, 0x78 bytes): Bus 0, Slot 4, VendorID 8, DeviceID 0xA, BaseClass 0xC, SubClass 0xD, ProgIf 0xE, Initialized 0xF, BaseAddress[6] 0x10 (each 0xC bytes: Type 0, Valid 1, Reserved[2] 2, TranslatedAddress 4, Length 8), Memory 0x58 (0x20 bytes: Start 0, MaxEnd 8, VirtualAddress 0x10, Length 0x14, Cached 0x18, Aligned 0x19). The Vista and later layouts insert fields, so this is XP and 5.2 only. | V52; XP layout by construction (public header with the later fields excluded) | RO `xdk/kdtypes.h`, arithmetic by the reviewer |

## 5. Open items

- Whether the stock XP bootvid's use of HalFindBusAddressTranslation (06.4) is the only HAL slot it needs; the rest of its routines were not decoded.
- Exact use of HalResetDisplay and the screen state it must leave.
- Kernel-internal Inbv to bootvid mapping and call order (06.10).
