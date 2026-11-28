# Contract 03: start-up order, HalInitSystem phases, processor start (x86, NT 5.1 and 5.2)

Writer: quarantined WRK reader; Reviewer: independent reviewer who has not read the WRK (agent), date 2026-11-27, status: cleared with the changes listed in review.md

Ratings and evidence keys: [contract-00-index.md](contract-00-index.md). Most of this note describes kernel internals the HAL only observes. Where only the writer vouches for an ordering fact it is rated WO and should be treated as a lead to test on a guest, not as a contract. The drafts' lists of source files and internal function names are removed. Internal kernel routine names appear only where a public project uses the same name.

## 1. Kernel image facts

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 03.1 | The XP SP3 kernels (ntoskrnl.exe uniprocessor, ntkrnlmp.exe multiprocessor) are native-subsystem images with subsystem and OS version 5.1, stack reserve 0x40000 and stack commit 0x1000. The draft's 5.02 and commit 0x2000 describe the writer's 5.2 build and are not corroborated. | VXP | BIN: `measurements/pe-headers.txt` |
| 03.2 | Besides itself the kernel imports only from hal.dll (64 names UP, 69 MP), bootvid.dll (10 names) and kdcom.dll (8 names). | VXP | BIN |
| 03.3 | The kernel entry point (KiSystemStartup) takes one stack argument, the loader parameter block pointer. On the boot processor it points the loader block's kernel-stack field and thread field (offsets 0x18 and 0x24, contract 04) at static storage and loads FS with selector 0x30 early. | VXP | BIN: disassembly of the entry point |
| 03.4 | The draft's remarks on image alignment and on the reference build configuration (multiprocessor, non-PAE, the TPR-inlined IRQL variant disabled) described the writer's build, not a contract. Removed. | n/a | review |

## 2. Sequence on the boot processor

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 03.5 | Machine state at kernel entry (the draft's passage was removed as a close paraphrase of a source comment; this is a rewrite): paging is on, interrupts are off, segment selectors are flat, and the loader's GDT, IDT and TSS are in place, with FS selector 0x30 based on the processor control region. The kernel takes the control region, GDT, IDT and TSS from the machine, not from the loader block. | WO | |
| 03.6 | Each processor sets its control-region SetMember (PCR+0x48) and its processor-block SetMember (PRCB+0x14, PCR+0x134) and then calls HalInitializeProcessor(Number, LoaderBlock). The order of the two arguments is number then loader block. | VXP | BIN: boot-processor start code and call site |
| 03.7 | At the time of that call the control region, IDT, GDT, FS and the Irql field are valid and interrupts are off; the number-of-processors counter is not yet incremented. | WO | |
| 03.8 | Before HalInitSystem(0) the kernel already raises and lowers IRQL and takes spin locks through the HAL (KfRaiseIrql, KfLowerIrql, KfAcquireSpinLock) and may call KeStallExecutionProcessor. These must work after HalInitializeProcessor alone. KeQueryPerformanceCounter is used later. | WO | |
| 03.9 | The boot processor calls HalInitSystem(0, LoaderBlock) from the executive's phase-0 initialisation, tests the result, bugchecks with HAL_INITIALIZATION_FAILED (0x5C) on FALSE and executes STI immediately after a TRUE return. So at phase-0 return the interrupt controller, IRQL bookkeeping and clock must tolerate interrupts. | VXP (call, argument order Phase then loader block, test, bug check value 0x5C pushed on the failure path, STI); MS (bug check 0x5C) | BIN: kernel code at the phase-0 call site; MS `bug-check-0x5c--hal-initialization-failed.md` |
| 03.10 | The draft's "the kernel does not state whether the clock must already run" and "a tick is tolerated because timer tables are initialised earlier" are inferences. | UNV | |
| 03.11 | Work after phase 0 that depends on the HAL: querying the NUMA topology interface (more than one node switches the kernel to NUMA; failure means one node); querying the maximum hot-plug memory address; scanning the top 4 MB of virtual space for HAL-made I/O mappings (so those must exist by the time phase 0 returns); computing the tick multiplier from the time increment, so the HAL must have called KeSetTimeIncrement in phase 0. | WO | The kernel does import and call KeSetTimeIncrement-related data paths (contract 02.49); the ordering is writer only |
| 03.12 | After kernel initialisation on the boot processor finishes, the loader block's Prcb field is cleared, interrupts are enabled, IRQL drops to DISPATCH_LEVEL and the boot thread becomes the idle thread. | WO | |
| 03.13 | Phase 1 runs in a system thread whose priority is raised to 31 right before the HAL call; its first HAL action is HalInitSystem(1, LoaderBlock) with the phase variable set to 1. FALSE bugchecks with HAL1_INITIALIZATION_FAILED (0x61). | VXP (priority, argument order, bug check value 0x61 on the failure path); MS (0x61) | BIN: kernel call site; MS `bug-check-0x61--hal1-initialization-failed.md` |
| 03.14 | In phase 1 the kernel calls HalAllProcessorsStarted() and bugchecks with 0x61 on FALSE (the same failure path as the phase-1 HalInitSystem); HalReportResourceUsage() is also called in phase 1. | VXP (call sites exist, FALSE test); WO (relative order) | BIN |
| 03.15 | Writer's order for the rest of phase 1: boot-video init, power manager init, first real-time-clock read (valid only after HAL phase 1) with KeSetSystemTime, start of the other processors on MP kernels, a second clock read and time reset because starting processors disturbs time, then HalAllProcessorsStarted; later HalReportResourceUsage after the range-list package starts and before the debugger transport's second initialisation, then the PnP manager's phase 1, and later still HalInitPnpDriver from I/O-manager start-up. | WO | |
| 03.16 | HalInitSystem accepts Phase 0 and 1 only; phase 1 is also called on every secondary processor; phase 0 on the boot processor only. | WO | The XP kernel's three call sites (phase 0 boot processor, phase 1 boot processor, secondary processor) match |

## 3. Secondary processors

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 03.17 | Gate conditions: none are started if the RELOCATEPHYSICAL load option is present or the boot CPU lacks the working-PTE feature; at most 32 processors. The string RELOCATEPHYSICAL does not occur in the XP SP3 kernel, so that gate is a 5.2 SP1 fact at most. The limit of 32 is MAXIMUM_PROCESSORS in public headers. | WO; XP: the string is absent (VXP) | BIN; RO `ndk/ketypes.h` (MAXIMUM_PROCESSORS) |
| 03.18 | The kernel prepares, per additional processor, one block holding control region and processor block, a TSS, an idle thread, NMI and double-fault TSS and stack, copies of the GDT and IDT, a kernel stack and a DPC stack; it fills a KPROCESSOR_STATE with CR0 (alignment-mask and write-protect cleared), CR3 of the boot CPU, EFLAGS with IF clear, GDTR and IDTR of the new copies, TR = 0x28, CS = 0x08, DS and ES = 0x20, FS = 0x30, SS = 0x10, EIP = the kernel entry point, ESP = stack top minus 8 with the loader block pointer as the first argument slot; and sets the loader block's KernelStack, Thread and Prcb to this processor's values. | WO | Selector values: RO `ndk/i386/ketypes.h` (KGDT_R0_CODE 0x08, KGDT_R0_DATA 0x10, KGDT_R3_DATA 0x20, KGDT_TSS 0x28, KGDT_R0_PCR 0x30); the rest writer only |
| 03.19 | KPROCESSOR_STATE is 0x320 bytes: a CONTEXT frame (0x2CC bytes) then special registers. The boot CPU's copy sits in its processor block at PRCB+0x1C. | VXP; V52 | VG-XP and VG-03 `_KPROCESSOR_STATE`; contract 05 |
| 03.20 | HalStartNextProcessor(LoaderBlock, ProcessorState) returns FALSE when there are no more processors (the kernel frees that CPU's block and stops) and TRUE when a processor was started in the given state; the kernel then waits until the loader block's Prcb field reads 0 before preparing the next. The loader block is one shared structure, so the HAL must not start two processors at the same time. | WO | The writer read this from the AMD64 loop; the x86 call site was missing from the reviewed source. The XP SP3 MP kernel does import and call the routine |
| 03.21 | On the new processor: kernel entry, a handshake with the boot processor (which may skip it), freeze lock, HalInitializeProcessor(N, LB), kernel initialisation (IRQL to DISPATCH_LEVEL, feature check against the boot CPU), phase-0 executive init, HalInitSystem(phase variable = 1, LB), then clear the loader block's Prcb. Interrupts stay off through that HalInitSystem call and are enabled afterwards by the entry code. A FALSE from that call bugchecks with 0x5C, not 0x61. | VXP (the call to HalInitSystem on this path is not followed immediately by STI; failure value 0x5C); WO (rest) | BIN |
| 03.22 | Features that must match across processors or the kernel bugchecks with MULTIPROCESSOR_CONFIGURATION_NOT_SUPPORTED (0x3E): FXSR, XMMI, NPX, CMPXCHG8B, global pages, PAT, MTRR, NX, fast system call. | WO (list); MS (bug check 0x3E exists) | MS `bug-check-0x3e--multiprocessor-configuration-not-supported.md` |

## 4. Mismatch bug checks that involve the HAL

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 03.23 | MISMATCHED_HAL (0x79): type 1 = processor-block major level of the kernel and the HAL differ (parameters: kernel level, HAL level); type 2 = build types differ (kernel build type, HAL build type); type 3 = loader and HAL versions disagree (parameters: size, major version, minor version of the loader parameter extension). | VXP; V52 | MS `bug-check-0x79--mismatched-hal.md` |
| 03.24 | PRCB_MAJOR_VERSION and PRCB_MINOR_VERSION are 1 and 1; PCR_MAJOR_VERSION and PCR_MINOR_VERSION are 1 and 1; PRCB build-type bit 0 means checked (debug) and bit 1 means uniprocessor. | VXP; V52 | RO `ndk/i386/ketypes.h`, `xdk/x86/ke.h`; VG for field offsets (contract 05) |
| 03.25 | The check that raises type 3 is made by the kernel against the loader parameter extension; its body is not known. | UNV | open item |
| 03.26 | UP_DRIVER_ON_MP_SYSTEM (0x92): the kernel checks the first two entries of the load-order list (kernel, then HAL) and every later image for multiprocessor suitability; the HAL is taken to be the second entry. | WO (second-entry rule); MS (bug check exists) | MS `bug-check-0x92--up-driver-on-mp-system.md` |
| 03.27 | HalDispatchTable.Version: see contract 01. | | |

## 5. Open items

- x86 call site of HalStartNextProcessor and the exact KPROCESSOR_STATE the real kernel passes (the XP SP3 call site exists in the MP kernel but was not decoded).
- Whether real HALs start the clock in phase 0 or phase 1.
- Body of the loader-extension validity check.
- Everything in this note rated WO should be settled by a guest run before it is relied on.
