# Contract 00: index, rating key and XP-versus-5.2 summary

Writer: quarantined WRK reader; Reviewer: independent reviewer who has not read the WRK (agent), date 2026-11-27, status: cleared with the changes listed in review.md

These notes describe the kernel-to-HAL contract of 32-bit Windows XP (NT 5.1) and Server 2003 (NT 5.2) in our own words, for people who write a HAL. They contain facts only: names, numbers, layouts, ordering, calling conventions. The drafts they came from were written by a reader of the Windows Research Kernel; the drafts are not for implementers. Every statement here carries a rating and a source that is not the WRK.

## Rating key

| Tag | Meaning |
|---|---|
| VXP | Verified for XP SP3 (5.1.2600.5512): reproduced from the shipped XP SP3 files or from a public XP-specific source. |
| V52 | Verified for 5.2 only: public documentation or a public type viewer for Server 2003; not seen on XP and may differ there. |
| SEB | Software expectation from a shipped binary: an observation of what shipped XP SP3 files do (export and import tables, constants, code behaviour). It says what Microsoft's own HALs and kernel expect, not what hardware requires. |
| UNV | Unverified: plausible, no independent source found. Kept with a warning. |
| WO | Writer only: only the quarantined writer asserts it. Kept with a warning because an implementer may need the fact; treat it as a lead to test, not as a contract. |

"5.2" means Server 2003 as a family. The public layout sources below are for Server 2003 SP2; the draft claimed SP1. Where the two could differ this is called out.

## Evidence keys

| Key | Source |
|---|---|
| BIN | Microsoft files read as data, from `/I386` of the XP SP3 install image: ntoskrnl.exe, ntkrnlmp.exe, hal.dll, halacpi.dll, halaacpi.dll, halapic.dll, halmacpi.dll, halmps.dll, halsp.dll, kdcom.dll, bootvid.dll, all 5.1.2600.5512 (xpsp.080413-2111) except kdcom and bootvid (5.1.2600.0). Hashes: `measurements/binaries-sha256.txt`. Tables: `measurements/`. Scripts: `repro/`. No binary is stored. No product key was read. |
| VG-XP, VG-03 | Vergilius Project public type pages: `https://www.vergiliusproject.com/kernels/x86/windows-xp/sp3/<type>` and `.../x86/server-2003/sp2/<type>`, fetched 2026-11-27. Types read: _KPCR, _KPRCB, _KINTERRUPT, _KLOCK_QUEUE_HANDLE, _KSPIN_LOCK_QUEUE_NUMBER, _BUS_HANDLER, _KPROCESSOR_STATE. Server 2003 SP1 is not on the site. |
| GC | Geoff Chappell's public pages, fetched 2026-11-27: `https://www.geoffchappell.com/studies/windows/km/ntoskrnl/inc/ntos/hal/hal_dispatch.htm`, `.../hal/hal_private_dispatch.htm`, `.../ntoskrnl/inc/api/arc/loader_parameter_block.htm`, `.../arc/type_of_memory.htm`, `.../arc/memory_allocation_descriptor.htm`, `.../ntos/i386_x/kpcr.htm`. |
| RO | ReactOS public source at commit 3e6033a613fbf7c5bd58aaeaa05af42514af59d5 (2026-11-25), by path: `sdk/include/xdk/haltypes.h`, `sdk/include/xdk/kdtypes.h`, `sdk/include/xdk/x86/ke.h`, `sdk/include/ndk/haltypes.h`, `sdk/include/ndk/halfuncs.h`, `sdk/include/ndk/i386/ketypes.h`, `sdk/include/ndk/inbvfuncs.h`, `sdk/include/reactos/arc/arc.h`, `sdk/include/reactos/windbgkd.h`, `sdk/include/reactos/kddll.h`. Public WDK-derived headers; names and layouts only. |
| MS | Microsoft documentation: bug check pages in `MicrosoftDocs/windows-driver-docs` (`windows-driver-docs-pr/debugger/bug-check-0x*.md`, revision 7fd40adfd95e9728b95fa7df5230267157509d88) and WDK DDI pages in `MicrosoftDocs/windows-driver-docs-ddi` (`wdk-ddi-src/content/wdm/nf-wdm-ke*.md`, revision 7515063cea4c9e98db6a92986c5b4ddb0463fd16). |

## Notes in this set

| File | Subject |
|---|---|
| [contract-01-dispatch-tables.md](contract-01-dispatch-tables.md) | The two kernel-exported dispatch tables: layout, versions, defaults, who fills what |
| [contract-02-hal-exports.md](contract-02-hal-exports.md) | HAL exports, calling conventions, kernel entry points a HAL calls, spin locks, bus handler layout |
| [contract-03-halinitsystem-phases.md](contract-03-halinitsystem-phases.md) | Start-up order, HalInitSystem phases, secondary processors, mismatch bug checks |
| [contract-04-loader-block.md](contract-04-loader-block.md) | Loader parameter block and extension, memory descriptor types, configuration tree |
| [contract-05-pcr-prcb.md](contract-05-pcr-prcb.md) | KPCR, KPRCB, KINTERRUPT, lock-queue numbers, IRQL numbers |
| [contract-06-boot-video-display-kd.md](contract-06-boot-video-display-kd.md) | Inbv interface, HAL display routines, debugger transport DLL |
| [contract-07-misc.md](contract-07-misc.md) | Address-space use, IDT, clock/IPI/profile entry contracts, NMI, resource reporting, query classes |

## Differences between XP SP3 and Server 2003 found in review

The drafts described 5.2 only. These are the places where XP differs. Every one is also marked in its own note.

| Item | XP SP3 (5.1) | 5.2 | Where |
|---|---|---|---|
| Private dispatch table | 19 slots, size 0x4C; no HalAllocateMapRegisters; Kd and vector slots at +0x30 to +0x48 | 20 slots, size 0x50; HalAllocateMapRegisters at +0x30; Kd and vector slots at +0x34 to +0x4C | 01 |
| Private dispatch Version | 2 | 2 (same number, different layout) | 01 |
| Queued-lock array in the processor block | 16 entries at PRCB+0x418; numbered locks 0 to 14 | 33 entries at PRCB+0x418; numbered locks 0 to 16, timer-table locks from 17 | 05 |
| Processor-block offsets after the lock array | NpxThread 0x4A0, InterruptCount 0x4A4, RequestSummary 0x820, SignalDone 0x824, ChainedInterruptList 0x8E0, PowerState 0xB30, total size 0xC50 | NpxThread 0x520, InterruptCount 0x524, RequestSummary 0x8E0, SignalDone 0x8E4, ChainedInterruptList 0xB20, PowerState 0xDA0, total size 0xEC0 | 05 |
| Control-region offset 0x50 | DebugActive | SpareUnused | 05 |
| Loader extension | 0x3C bytes on XP RTM, 0x40 from SP1 (adds the network block); no HalpIRQLToTPR, HalpVectorToIRQL, FirmwareDescriptorListHead, ACPI override table | 0x58 on 5.2 SP1 | 04 |
| SYNCH_LEVEL on MP | 28 | 27 | 05 |
| RELOCATEPHYSICAL load option | string not present in the XP SP3 kernel | present in 5.2 SP1 | 03, 04 |
| Kernel image header | subsystem and OS version 5.1, stack commit 0x1000 | native 5.02, commit 0x2000 (WRK build, not corroborated) | 03 |
| KiEnableTimerWatchdog | exported by the kernel and read by four shipped XP HALs | kept only as a dummy on SP1 (writer, not corroborated) | 07 |
| Mm64BitPhysicalAddress | not imported by any shipped XP HAL | draft said shipped HALs import it | 07 |

## Combined open items

See [README.md](README.md).
