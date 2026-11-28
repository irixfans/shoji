# Contract 07: address space, IDT, entry contracts, NMI, resources, versions, query classes (x86, NT 5.1 and 5.2)

Writer: quarantined WRK reader; Reviewer: independent reviewer who has not read the WRK (agent), date 2026-11-27, status: cleared with the changes listed in review.md

Ratings and evidence keys: [contract-00-index.md](contract-00-index.md). This note is the most writer-dependent of the set: most rows describe kernel behaviour the HAL only observes, and many are rated WO. Treat WO rows as leads to test on a guest. Internal kernel routine names the draft used are replaced by descriptions.

## 1. Memory and address space

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 07.1 | KSEG0_BASE is 0x80000000. The kernel and HAL images are mapped from there by the loader; the shipped XP HALs prefer base 0x80010000. | VXP (HAL base); VXP (KSEG0_BASE, RO `ndk/i386/ketypes.h`) | BIN: `measurements/pe-headers.txt` |
| 07.2 | With the 3 GB option, loader-loaded images descend from 0xE1000000, an alternate base 0xE0000000 is used, and the loader block's VirtualBias is non-zero. | WO | contract 04 for the VirtualBias field |
| 07.3 | On a large enough machine the memory manager maps the kernel and HAL with large pages, using the first two load-order entries, only if the large-page-sized physical ranges holding them contain nothing but those images and LoaderFirmwareTemporary spans; otherwise it falls back to 4 KB pages. The special-IRQL verifier turns large pages off. Consequence (writer's inference): keep other memory types out of the large-page frames that hold the HAL image. HAL alignment requirements: unknown. | WO | |
| 07.4 | After HalInitSystem(0) returns, the memory manager's phase-0 initialisation unmaps the whole low 2 GB of virtual space, including the loader's identity mapping of low memory. A HAL must not keep using virtual addresses in the low 4 MB after phase 0; it should use MmMapIoSpace, MmGetPhysicalAddress or its own mappings in the top of the address space. | WO | |
| 07.5 | The HAL's own virtual range is the top 4 MB, 0xFFC00000 to 0xFFFFFFFF. At phase 0 the memory manager walks the page tables of that range, skips invalid and large-page entries, and records every valid 4 KB entry whose frame is not in the page-frame database as an I/O mapping, with its cache attribute (uncached; write-combined recognised in one of two encodings depending on PAT use). So a HAL's device mappings in that range must exist when HalInitSystem(0) returns, must use 4 KB pages, and should use cache attributes consistent with the PAT set-up, or later MmMapIoSpace calls on the same frames can conflict. | WO | |
| 07.6 | Shipped XP HALs do use fixed addresses in that range: the MPS and APIC-based HALs access the local APIC through 0xFFFE0000 (the task-priority register at 0xFFFE0080), and the uniprocessor HALs use the fixed boot-processor control region at 0xFFDFF000. | SEB | BIN: halmps, halaacpi (task-priority access), hal.dll (control region) |
| 07.7 | 0xFFDF0000 to 0xFFDFFFFF is kernel-owned: the shared user data page at 0xFFDF0000 and the boot-processor control region at 0xFFDFF000. | VXP-binary (control region); WO (shared data page) | BIN; contract 05 |
| 07.8 | Who allocates the page-table page for the top-4 MB region (loader, kernel or HAL) and the size of any HAL heap are not known; the writer suggests treating the existing page-directory entry as a loader obligation. | UNV | |
| 07.9 | PAE is a separate kernel variant. The kernel sets the processor-feature flag for PAE before its first HAL call, so a HAL can read it from the shared user data page; it expects the PAE directory-pointer table to be reachable at KSEG0_BASE or'ed with CR3 (so below 512 MB physically). PHYSICAL_ADDRESS is 64 bits in both variants. Page-directory base 0xC0300000 (non-PAE) and 0xC0600000 (PAE), page-table base 0xC0000000. | WO | |
| 07.10 | The draft said shipped HALs import Mm64BitPhysicalAddress. The seven XP SP3 HALs do not; the kernel exports it. Dropped for XP. | VXP (absence) | BIN |
| 07.11 | The draft said the kernel keeps a dummy exported variable KiEnableTimerWatchdog on SP1 only so that RTM HALs still link, and that a new HAL should not import it. On XP SP3 the kernel exports it and four shipped HALs (halaacpi, halapic, halmacpi, halmps) import it and read it as a flag in start-up code. For XP, the symbol is a real kernel flag whose value (initially zero, uninitialised data) the HAL tests before enabling a timer watchdog. | VXP | BIN: `measurements/hal-exports-imports.txt`; halmps start-up code |

## 2. Interrupt vectors and the kernel's IDT

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 07.12 | The kernel replaces the loader's IDT with its own: vectors 0x00 to 0x1F are CPU traps (NMI at vector 2 and double fault at vector 8 stay task gates with a private TSS and stack; 0x21 reserved for VDM; 0x1F and 0x2F marked as reserved for the APIC); 0x2A (tick count), 0x2B (callback return), 0x2C (assertion), 0x2D (debug service) and 0x2E (system service) are user-callable gates; 0x30 to 0xFF is the hardware vector range, pre-filled with unexpected-interrupt stubs. | WO | The 0x2E system-service gate and the 0x30 base are widely documented; not separately re-verified |
| 07.13 | An unexpected-interrupt stub pushes the vector, calls HalBeginSystemInterrupt with level HIGH (0x1F), the vector and a place for the old IRQL, and then runs the normal end-of-interrupt path. So HalBeginSystemInterrupt must tolerate vectors nobody claimed and return FALSE for spurious ones. The HALs hal, halacpi and halsp also import the kernel's KiUnexpectedInterrupt. | VXP-binary (level 0x1F, argument order); VXP (imports) | BIN |
| 07.14 | The HAL decides which vectors carry the APC, DPC, clock, profile and IPI interrupts; the kernel only defines the IRQLs. A HAL can make a vector second-level dispatched by returning 1 from HalSystemVectorDispatchEntry and supplying a flat table; otherwise (0) the kernel installs stubs in the IDT, converting vectors with HalVectorToIDTEntry. | WO | contracts 01, 02 |
| 07.15 | Dispatch stub (kernel interrupt object): read the object's Vector and IRQL, call HalBeginSystemInterrupt, call the object's service routine (under the object's spin lock in the shared-vector variants, WO), then disable interrupts, call HalEndSystemInterrupt with the two dwords already on the stack, and jump to the kernel's end-of-interrupt helper. | VXP-binary (sequence); WO (spin lock) | BIN |

## 3. Entry contracts: software interrupts, clock, profile, IPI

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 07.16 | Software interrupts are entirely HAL-implemented: the kernel calls HalRequestSoftwareInterrupt (level in cl) and HalClearSoftwareInterrupt. All seven shipped HALs import the kernel's dispatch-interrupt routine (KiDispatchInterrupt, no arguments) and APC delivery routine (KiDeliverApc(PreviousMode, ExceptionFrame, TrapFrame), pops 12). The writer says the HAL calls the dispatch routine at DISPATCH_LEVEL with ecx = trap frame or NULL, that the routine disables interrupts itself and that IRQL is unchanged on return. | VXP (imports, pop count); WO (register contract) | BIN |
| 07.17 | Clock interrupt (CLOCK2 level, one processor on MP): the HAL's handler performs its own begin-interrupt step, then jumps (not calls) to KeUpdateSystemTime with eax = the time increment in 100 ns units and ebp = the trap frame, the stack as the begin step left it; the routine does not return and ends through the kernel's interrupt-exit sequence. Other processors, and every processor if the HAL wants per-CPU accounting, call KeUpdateRunTime(KIRQL OldIrql) (stdcall, pops 4) with ebp = trap frame. KeSetTimeIncrement(Max, Min) must have been called first. The kernel counts a tick complete when the accumulated increments reach the maximum. | SEB (the shipped UP HAL has a tail-jump thunk to KeUpdateSystemTime); VXP (KeUpdateRunTime pop 4, KeSetTimeIncrement); WO (register contract, tick rule) | BIN |
| 07.18 | Profile interrupt (the draft said jump; the shipped XP UP HAL calls): the HAL passes the trap frame (it pushes ebp) to KeProfileInterrupt. Imported by all seven HALs. KeProfileInterruptWithSource(TrapFrame, ProfileSource) is exported by the kernel (pops 8) but imported by none of the shipped XP HALs. KeSetProfileIrql(KIRQL) is imported by halaacpi, halapic, halmacpi and halmps. | SEB; VXP | BIN |
| 07.19 | IPI (IPI level): the HAL's handler calls KiIpiServiceRoutine(TrapFrame, ExceptionFrame) (stdcall, pops 8; imported by halaacpi, halapic, halmacpi, halmps and halsp), which exchanges the processor block's RequestSummary and SignalDone fields; senders place work in the target's processor block first and then call HalRequestIpi(KAFFINITY). Freeze requests for bug check and debugger use the same path. | VXP (import, pops, HalRequestIpi pops 4); WO (field flow) | BIN; contract 05 |
| 07.20 | System-call entry (int 0x2E and the fast-call instructions) is kernel-owned; the only link to the HAL is IRQL: the checked kernel verifies the control region's Irql is 0 when returning to user mode. | WO | |

## 4. NMI, bug check, firmware, resources

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 07.21 | NMI is taken through a task gate with its own TSS and stack. The kernel runs its registered NMI callback list; if none handled it, on MP it takes a global NMI lock (polling for freeze requests so crash dumps cover every CPU), then calls HalHandleNMI(NULL) once. If the HAL returns, the kernel treats the NMI as handled and resumes the interrupted context; a nested NMI during that time is fatal. A HAL that wants a hard stop must itself bugcheck (NMI_HARDWARE_FAILURE, 0x80) or halt. | WO (behaviour); MS (bug check 0x80); VXP (HalHandleNMI is imported by the kernel) | MS `bug-check-0x80--nmi-hardware-failure.md` |
| 07.22 | KeBugCheckEx (pops 20) is imported by all seven HALs. The writer says bug-check reboot calls HalReturnToFirmware(HalRebootRoutine), the debugger-break fallback calls the private dispatch HalHaltSystem under an exception guard, and bug check polls KeStallExecutionProcessor in 1 ms and 1 s steps while other CPUs freeze, so the stall routine must work at HIGH_LEVEL. The kernel image's default HalHaltSystem is an endless loop (contract 01). | VXP (import, pop, default); WO (behaviour) | BIN |
| 07.23 | HalReportResourceUsage runs in phase 1, after the range-list package is initialised and before the debugger transport's second initialisation and the PnP manager's phase 1. It is expected to build raw and translated resource lists for the legacy resources the HAL owns (interrupt controller, timer, DMA, keyboard controller, CMOS and similar) and report them with IoReportHalResourceUsage(PUNICODE_STRING HalName, PCM_RESOURCE_LIST Raw, PCM_RESOURCE_LIST Translated, ULONG ListSize), so PnP does not hand them to others. The contents of the lists are not known. | VXP (call exists; all HALs import IoReportHalResourceUsage); WO (placement, argument types); UNV (contents) | BIN |
| 07.24 | HalInitPnpDriver (dispatch slot) runs from I/O-manager start-up so the HAL can create its own bus driver; the kernel then marks the HAL's device node. | WO | contract 01 |

## 5. Versioned structures

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 07.25 | PCR_MAJOR_VERSION and PCR_MINOR_VERSION 1 and 1; PRCB_MAJOR_VERSION and PRCB_MINOR_VERSION 1 and 1 with build-type bits 1 and 2; HAL_DISPATCH_VERSION 3 and HAL_PRIVATE_DISPATCH_VERSION 2 (contract 01); HAL_BUS_HANDLER_VERSION 1; DEVICE_DESCRIPTION_VERSION 0, VERSION1 1, VERSION2 2 (the public header also has a 3, a later addition); PM_DISPATCH_TABLE is Signature, Version, then a function array. | VXP/V52 for the first four; V52 for the rest (RO `xdk/x86/ke.h`, `ndk/i386/ketypes.h`, `ndk/haltypes.h`, `xdk/haltypes.h`, `xdk/iotypes.h`) | |
| 07.26 | BUS_SUPPORTED_RANGE_VERSION 1, KERNEL_ERROR_HANDLER_VERSION 2, HAL_ERROR_INFO_VERSION 2. | WO | |
| 07.27 | MISMATCHED_HAL (0x79) type 1 = PRCB level mismatch, type 2 = build-type mismatch, type 3 = loader/HAL version mismatch, with the parameters listed in contract 03. Public text matches the draft. | VXP; V52 | MS `bug-check-0x79--mismatched-hal.md` |

## 6. HalQuerySystemInformation and HalSetSystemInformation classes

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 07.28 | Query class values: installed bus info 0, profile source 1, (2 unused), power 3, processor speed 4, callbacks 5, map registers 6, MCA log 7, frame-buffer caching 8, display BIOS 9, processor feature 10, NUMA topology 11, error info 12, CMC log 13, CPE log 14, MCA interface 15, illegal AML I/O ports 16, max hot-plug address 17, partition IPI 18, platform info 19, profile source list 20, init log 21. OEM values start at 0x8000000. Which of these exist on XP, as against 5.2, was not checked. | V52 (RO `xdk/haltypes.h`); UNV (XP subset); WO (OEM base) | |
| 07.29 | Set class values: profile interval 0, profile interrupt handler 1, MCA register 2, kernel error handler 3, CMC register 4, CPE register 5, MCA log 6, CMC log 7, CPE log 8, generate CMC 9, profile timer handler 10. | V52 (RO); UNV (XP subset) | |
| 07.30 | The kernel (in the reviewed source) uses frame-buffer caching (a FALSE answer disables PAT and MTRR use), NUMA topology, profile source and interval, max hot-plug address and error info; failures are tolerated. | WO | |

## 7. Open items

- Loader obligations for the HAL page-table region and heap size.
- Contents of the resource lists a HAL reports.
- Where shipped HALs set the stall factor and the per-processor IRQL state on MP.
- Which query and set classes XP implements.
