# Contract 02: HAL exports, conventions and the kernel routines a HAL calls (x86, NT 5.1 and 5.2)

Writer: quarantined WRK reader; Reviewer: independent reviewer who has not read the WRK (agent), date 2026-11-27, status: cleared with the changes listed in review.md

Ratings and evidence keys: [contract-00-index.md](contract-00-index.md).

## 1. What the shipped XP SP3 HALs export and import

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 02.1 | All seven shipped XP SP3 HALs (hal, halacpi, halaacpi, halapic, halmacpi, halmps, halsp) export the same 92 names. 91 are code, one (`KdComPortInUse`) is data. The list is in `measurements/hal-exports-imports.txt`. | VXP | BIN |
| 02.2 | The XP SP3 uniprocessor kernel imports 64 HAL names and the multiprocessor kernel imports 69. The multiprocessor kernel adds HalRequestIpi, HalStartNextProcessor, KeAcquireQueuedSpinLock, KeAcquireQueuedSpinLockRaiseToSynch, KeReleaseQueuedSpinLock and KeTryToAcquireQueuedSpinLock; the uniprocessor kernel alone imports HalProcessorIdle. The three in-stack queued-lock routines are imported by both. | VXP | BIN: `measurements/kernel-hal-imports.txt` |
| 02.3 | Exports no XP SP3 kernel imports (so only drivers or HAL-adjacent components use them): HalAcquireDisplayOwnership, HalAdjustResourceList, HalAssignSlotResources, HalDisplayString, HalFlushCommonBuffer, HalGetBusData, HalMakeBeep, HalQueryDisplayParameters, HalSetBusData, HalSetDisplayParameters, IoAssignDriveLetters, IoReadPartitionTable, IoSetPartitionInformation, IoWritePartitionTable, KeTryToAcquireQueuedSpinLockRaiseToSynch, the six READ/WRITE_PORT_BUFFER_* routines, and KdComPortInUse. | VXP | BIN |
| 02.4 | The kernel calls HAL routines through its import table (indirect call through an import slot), not through a table the HAL registers. | VXP | BIN: `call [IAT]` sites in ntkrnlmp |
| 02.5 | Only the HAL-to-kernel half of the contract is visible in the HAL files: the XP SP3 HALs import from ntoskrnl the data symbols HalDispatchTable, HalPrivateDispatchTable, KdDebuggerEnabled, KdDebuggerNotPresent and (all but halsp) KdEnteredDebugger; the ACPI HALs also import KiBugCheckData. | VXP | BIN: `measurements/hal-exports-imports.txt` |

## 2. Calling conventions

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 02.6 | FASTCALL routines take the first argument in ecx, the second in edx, the rest on the stack, and the callee pops the stack arguments. The HAL's own FASTCALL routines show exactly this: queued-lock number in ecx, in-stack lock in ecx and handle in edx, IRQL in cl. | VXP | BIN |
| 02.7 | Every other exported routine is stdcall: arguments pushed right to left, callee pops. The byte count the shipped HALs pop on return equals the argument size in the prototypes below for every routine checked (table `measurements/hal-export-ret-bytes.txt`). Routines for which the scan could not see a return (jump thunks: HalInitSystem, HalDisplayString, HalGetAdapter, HalHandleNMI) are not confirmed this way. | VXP | BIN, plus public prototypes in RO `sdk/include/ndk/halfuncs.h` |
| 02.8 | The draft's remark that the kernel build defaults to stdcall because of a compiler flag is removed. The calling conventions above come from the shipped files and public headers, not from a build option. | n/a | review |

## 3. Initialisation and processors

Prototype sources: RO `ndk/halfuncs.h` for names and types. "Pop" is the byte count the XP SP3 HAL pops (stdcall) from `measurements/hal-export-ret-bytes.txt`.

| ID | Routine | Prototype | Notes | Rating |
|---|---|---|---|---|
| 02.9 | HalInitSystem | BOOLEAN(ULONG Phase, PLOADER_PARAMETER_BLOCK) | Called by the kernel in phase 0 on the boot processor, in phase 1 on every processor. FALSE makes the kernel bugcheck (contract 03). Argument order Phase, then loader block: seen in the kernel's call sites. | VXP |
| 02.10 | HalInitializeProcessor | VOID(ULONG ProcessorNumber, PLOADER_PARAMETER_BLOCK) | pop 8; called by the kernel on every processor, number first. | VXP |
| 02.11 | HalStartNextProcessor | BOOLEAN(PLOADER_PARAMETER_BLOCK, PKPROCESSOR_STATE) | pop 8; the MP kernel imports it and has a call site. | VXP |
| 02.12 | HalAllProcessorsStarted | BOOLEAN(VOID) | called once from phase 1; FALSE leads to a bugcheck (contract 03). | VXP for the call and FALSE test; WO for the bugcheck code |
| 02.13 | HalReportResourceUsage | VOID(VOID) | called once from phase 1 (contract 07). | VXP for call; WO for placement |
| 02.14 | HalProcessorIdle | VOID(VOID) | imported only by the uniprocessor kernel. The draft said the idle loop does not call it; that holds for the multiprocessor kernel but not for the uniprocessor one. | VXP (import); UNV (use) |
| 02.15 | HalReturnToFirmware | VOID(FIRMWARE_REENTRY) | pop 4; enum values Halt 0, PowerDown 1, Restart 2, Reboot 3, InteractiveMode 4. | VXP; RO `ndk/haltypes.h` |
| 02.16 | HalGetEnvironmentVariable / HalSetEnvironmentVariable | ARC_STATUS(PCH name, USHORT length, PCH buffer) / ARC_STATUS(PCH name, PCH value) | pops 12 / 8. The kernel imports both. Writer says the configuration manager sets "LastKnownGood" and reboots. | VXP (prototypes); WO (use) |
| 02.17 | HalHandleNMI | VOID(PVOID NmiInformation) | The kernel imports it. Writer says the kernel passes NULL. | VXP (import, argument type); WO (NULL) |

## 4. Interrupts and IRQL

| ID | Routine | Prototype | Notes | Rating |
|---|---|---|---|---|
| 02.18 | KfRaiseIrql | FASTCALL KIRQL(KIRQL New) | returns the old IRQL; new level in cl | VXP |
| 02.19 | KfLowerIrql | FASTCALL VOID(KIRQL New) | | VXP |
| 02.20 | KeGetCurrentIrql | stdcall KIRQL(VOID) | | VXP |
| 02.21 | KeRaiseIrqlToDpcLevel, KeRaiseIrqlToSynchLevel | KIRQL(VOID) | return old IRQL | VXP |
| 02.22 | KeRaiseIrql / KeLowerIrql | stdcall VOID(KIRQL New, PKIRQL Old) / VOID(KIRQL New) | The draft left these unverified. The HAL pops 8 and 4 bytes, matching the documented signatures. | VXP; MS (`nf-wdm-keraiseirql`) |
| 02.23 | HalEnableSystemInterrupt | BOOLEAN(ULONG Vector, KIRQL, KINTERRUPT_MODE) | pop 12; FALSE makes the connect fail. | VXP (prototype); WO (failure handling) |
| 02.24 | HalDisableSystemInterrupt | VOID(ULONG Vector, KIRQL) | pop 8 | VXP |
| 02.25 | HalBeginSystemInterrupt | stdcall BOOLEAN(KIRQL Irql, ULONG Vector, PKIRQL OldIrql) | pop 12. The kernel's dispatch stubs call it first; the call pushes the three values in that order and tests the result; FALSE (zero) means spurious, the stub skips the service routine. | VXP |
| 02.26 | HalEndSystemInterrupt | stdcall VOID(KIRQL OldIrql, ULONG Vector) | pop 8. The two arguments are the two dwords the kernel stub already left on the stack (old IRQL and vector). The stub then jumps to the kernel's end-of-interrupt helper (Kei386EoiHelper). | VXP |
| 02.27 | HalRequestSoftwareInterrupt | FASTCALL VOID(KIRQL) | level APC_LEVEL or DISPATCH_LEVEL in cl | VXP |
| 02.28 | HalClearSoftwareInterrupt | FASTCALL VOID(KIRQL) | level in cl | VXP |
| 02.29 | HalSystemVectorDispatchEntry | FASTCALL UCHAR(ULONG Vector, PKINTERRUPT_ROUTINE **FlatDispatch, PKINTERRUPT_ROUTINE *NoConnection) | pop 4 (third argument on the stack). RO gives the return type as UCHAR; the draft said ULONG. Return 0 means the vector uses the primary (IDT) dispatch; 1 means flat secondary dispatch; any other value makes the kernel bugcheck with MISMATCHED_HAL (WO). | VXP (prototype, UCHAR per RO); WO (return values) |
| 02.30 | HalRequestIpi | stdcall VOID(KAFFINITY) | pop 4 | VXP |
| 02.31 | HalSetProfileInterval | stdcall ULONG_PTR(ULONG_PTR) | pop 4; interval in 100 ns units (WO) | VXP; WO |
| 02.32 | HalStartProfileInterrupt, HalStopProfileInterrupt | VOID(KPROFILE_SOURCE) | pop 4 | VXP |
| 02.33 | HalCalibratePerformanceCounter | stdcall VOID(volatile LONG *Number, ULONGLONG NewCount) | pop 12. Writer: each processor calls it once with interrupts off from an IPI broadcast, `*Number` starts at the processor count and the HAL decrements it as a rendezvous before loading the counter. The kernel import and the pop match; the semantics are the writer's reading. | VXP (prototype); WO (semantics) |
| 02.34 | Kernel routines the HAL imports for interrupt handling | See the matrix in 02.35 | | VXP |

02.35 Kernel entry points imported by the shipped XP SP3 HALs (Y = imported). Data symbols are marked D.

| Name | hal | halacpi | halaacpi | halapic | halmacpi | halmps | halsp |
|---|---|---|---|---|---|---|---|
| KeUpdateSystemTime | Y | Y | Y | Y | Y | Y | Y |
| KeUpdateRunTime | | | Y | Y | Y | Y | Y |
| KeProfileInterrupt | Y | Y | Y | Y | Y | Y | Y |
| KiIpiServiceRoutine | | | Y | Y | Y | Y | Y |
| KiDispatchInterrupt | Y | Y | Y | Y | Y | Y | Y |
| KiDeliverApc | Y | Y | Y | Y | Y | Y | Y |
| Kei386EoiHelper | Y | Y | Y | Y | Y | Y | Y |
| KeSetTimeIncrement | Y | Y | Y | Y | Y | Y | Y |
| KeSetProfileIrql | | | Y | Y | Y | Y | |
| KiCoprocessorError | Y | Y | | | | | Y |
| KiUnexpectedInterrupt | Y | Y | | | | | Y |
| KeBugCheckEx | Y | Y | Y | Y | Y | Y | Y |
| KeSaveStateForHibernate | | Y | Y | Y | Y | Y | |
| KeFindConfigurationNextEntry | | Y | Y | | Y | | |
| IoReportHalResourceUsage | Y | Y | Y | Y | Y | Y | Y |
| KiEnableTimerWatchdog (D) | | | Y | Y | Y | Y | |
| HalDispatchTable, HalPrivateDispatchTable (D) | Y | Y | Y | Y | Y | Y | Y |

Rating VXP for every cell. The draft's claim that a HAL "must call" these is stronger than the evidence: which ones a given HAL needs depends on its clock, IPI and profile hardware. Kernel pop counts: KeUpdateRunTime 4, KiDeliverApc 12, KiIpiServiceRoutine 8, KeSetProfileIrql 4, KeSetTimeIncrement 8, KeBugCheckEx 20, KeFindConfigurationNextEntry 20 (`measurements/kernel-export-ret-bytes.txt`).

## 5. Spin locks and queued locks

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 02.36 | KfAcquireSpinLock FASTCALL KIRQL(PKSPIN_LOCK), KfReleaseSpinLock FASTCALL VOID(PKSPIN_LOCK, KIRQL), KeAcquireSpinLockRaiseToSynch FASTCALL KIRQL(PKSPIN_LOCK). KeAcquireSpinLock stdcall VOID(PKSPIN_LOCK, PKIRQL) pops 8 and KeReleaseSpinLock stdcall VOID(PKSPIN_LOCK, KIRQL) pops 8; the draft left these two unverified. | VXP | BIN |
| 02.37 | KeAcquireQueuedSpinLock and the RaiseToSynch form: FASTCALL KIRQL(KSPIN_LOCK_QUEUE_NUMBER in ecx), return the old IRQL. KeReleaseQueuedSpinLock: FASTCALL VOID(Number in ecx, old IRQL in dl). KeTryToAcquireQueuedSpinLock: FASTCALL LOGICAL(Number in ecx, PKIRQL old in edx); it writes the old IRQL through edx and returns 1 on success, 0 on failure. KeTryToAcquireQueuedSpinLockRaiseToSynch is exported by every shipped HAL but is not imported by the XP SP3 kernel. | VXP | BIN: halmps code |
| 02.38 | KeAcquireInStackQueuedSpinLock: FASTCALL VOID(PKSPIN_LOCK in ecx, PKLOCK_QUEUE_HANDLE in edx). KeAcquireInStackQueuedSpinLockRaiseToSynch is the same at SYNCH level. KeReleaseInStackQueuedSpinLock: FASTCALL VOID(PKLOCK_QUEUE_HANDLE in ecx). The acquire form raises to DISPATCH_LEVEL; the release form restores the IRQL saved in the handle and must be called at DISPATCH_LEVEL. Both exist from Windows XP. | VXP | MS `nf-wdm-keacquireinstackqueuedspinlock`, `nf-wdm-kereleaseinstackqueuedspinlock`; BIN |
| 02.39 | KLOCK_QUEUE_HANDLE is 12 bytes: a KSPIN_LOCK_QUEUE (Next at 0, Lock at 4) followed by a one-byte OldIrql at 8. | VXP; V52 | VG-XP and VG-03 `_KLOCK_QUEUE_HANDLE`, `_KSPIN_LOCK_QUEUE` (8 bytes) |
| 02.40 | In-stack acquire as the shipped halmps does it: store 0 in the handle's Next, the lock address in the handle's Lock field, the pre-raise IRQL in OldIrql; then queue the handle's own entry. | SEB | BIN: halmps code |
| 02.41 | Queue protocol: the spin-lock word holds the address of the newest waiter's entry, 0 when free. An acquirer atomically swaps its own entry address into the word. If the old value was 0 it ORs the owner flag (value 2) into its entry's Lock field and proceeds. Otherwise it ORs the wait flag (value 1) into its Lock field, stores its entry address into the predecessor's Next, and spins until its wait flag clears. Release clears the owner flag in the entry; with no successor it compare-exchanges the lock word from its own entry address back to 0; if that fails it waits for Next to become non-zero; with a successor it toggles both low flag bits of the successor's Lock field (wait off, owner on) and clears its own Next. The two flag bits are the low bits of the stored lock pointer. | SEB | BIN: halmps routines read instruction by instruction; the draft's protocol matches |
| 02.42 | Numbered locks index the queue array in the current processor's processor block (the array offset and size are in contract 05; XP and 5.2 differ). The shipped HAL reaches the array through the processor-block pointer at control-region offset 0x20 plus index times 8 plus 0x418. | SEB | BIN |
| 02.43 | The draft said the kernel probes at x86 start-up whether the HAL's spin locks are real (takes a lock, checks the word changed) and patches its own queued-lock routines to do nothing on a uniprocessor HAL. What can be confirmed: the shipped uniprocessor HAL's KfAcquireSpinLock only raises IRQL and never writes the lock word, so a probe of that form would see an unchanged word. The probe itself is not confirmed. | WO (probe); SEB (UP HAL behaviour) | BIN: hal.dll code |
| 02.44 | The draft listed kernel-side AtDpcLevel, FromDpcLevel, ForDpc and AtRaisedIrql lock routines and KeTestSpinLock as kernel-implemented. On XP SP3 the kernel exports KeAcquireSpinLockAtDpcLevel, KefAcquireSpinLockAtDpcLevel, KeAcquireInStackQueuedSpinLockAtDpcLevel and KeReleaseInStackQueuedSpinLockFromDpcLevel; the other draft names are not exported by the XP SP3 kernel. HAL and kernel variants must still interoperate on the same lock words (WO). | VXP (exports); UNV (others); WO (interop) | BIN |

## 6. Clocks, timers, time

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 02.45 | KeQueryPerformanceCounter: stdcall LARGE_INTEGER(PLARGE_INTEGER Frequency OPTIONAL), pop 4. KeStallExecutionProcessor: stdcall VOID(ULONG microseconds), pop 4. | VXP | BIN; MS `nf-wdm-kequeryperformancecounter`, `nf-wdm-kestallexecutionprocessor` |
| 02.46 | The shipped halmps implements the stall by scaling the requested microseconds with a per-processor factor at control-region offset 0x4C and a time-stamp counter loop. | SEB | BIN: halmps code |
| 02.47 | Whether KeStallExecutionProcessor must work at HIGH_LEVEL from the first bugcheck, because bugcheck waits in 1 s and 1 ms steps. | WO | |
| 02.48 | HalQueryRealTimeClock / HalSetRealTimeClock: BOOLEAN(PTIME_FIELDS), pop 4. HalSetTimeIncrement: ULONG(ULONG), pop 4, imported by the kernel but no use known. | VXP (prototypes) | BIN |
| 02.49 | The HAL tells the kernel the clock increment by calling KeSetTimeIncrement(Maximum, Minimum), in 100 ns units. The XP SP3 kernel stores Maximum into several time-keeping variables and raises Minimum to at least 0x2710 (10,000, which is 1 ms). | VXP | BIN: disassembly of the kernel's KeSetTimeIncrement (stdcall, pops 8) |
| 02.50 | KeFlushWriteBuffer: VOID(VOID). | VXP | BIN |

## 7. Bus, PCI, resources, DMA, display, ports

| ID | Statement | Rating | Evidence |
|---|---|---|---|
| 02.51 | HalGetBusData(BUS_DATA_TYPE, ULONG bus, ULONG slot, PVOID, ULONG length) pops 20; HalGetBusDataByOffset and HalSetBusDataByOffset add an offset and pop 24; HalSetBusData pops 20. HalGetInterruptVector(INTERFACE_TYPE, bus, level, vector, PKIRQL, PKAFFINITY) pops 24. HalTranslateBusAddress(INTERFACE_TYPE, bus, PHYSICAL_ADDRESS, PULONG space, PPHYSICAL_ADDRESS) pops 24; space 0 is memory and 1 is I/O port. HalAssignSlotResources takes 8 arguments (pop 32). HalAdjustResourceList pops 4. HalMakeBeep(ULONG) pops 4. HalAllocateCrashDumpRegisters(PADAPTER_OBJECT, PULONG) pops 8. | VXP (pops, argument counts); WO (space values) | BIN |
| 02.52 | BUS_HANDLER is 0x6C bytes: Version 0, InterfaceType 4, ConfigurationType 8, BusNumber 0xC, DeviceObject 0x10, ParentHandler 0x14, BusData 0x18, DeviceControlExtensionSize 0x1C, BusAddresses 0x20, Reserved[4] 0x24, GetBusData 0x34, SetBusData 0x38, AdjustResourceList 0x3C, AssignSlotResources 0x40, GetInterruptVector 0x44, TranslateBusAddress 0x48, Spare1 to Spare8 0x4C to 0x68. Identical on XP SP3 and 5.2 SP2. The Version value 1 is a writer-only statement. | VXP; V52 | VG-XP and VG-03 `_BUS_HANDLER` |
| 02.53 | DMA exports: HalGetAdapter (HAL export; the XP SP3 HAL's version is a jump thunk), HalAllocateAdapterChannel(PADAPTER_OBJECT, PWAIT_CONTEXT_BLOCK, ULONG, PDRIVER_CONTROL) pops 16, HalAllocateCommonBuffer pops 16, HalFreeCommonBuffer pops 24, HalFlushCommonBuffer pops 20, HalReadDmaCounter pops 4, IoMapTransfer pops 24, IoFlushAdapterBuffers pops 24, IoFreeAdapterChannel pops 4, IoFreeMapRegisters pops 12. | VXP | BIN |
| 02.54 | The modern DMA table is DMA_OPERATIONS, 16 pointers with Size first, returned inside a DMA_ADAPTER (USHORT Version, USHORT Size, PDMA_OPERATIONS). | UNV | public WDK header not re-read; writer only |
| 02.55 | Display routines and the READ/WRITE port families: see contract 06. READ_PORT_* and WRITE_PORT_* (UCHAR, USHORT, ULONG and BUFFER forms) are stdcall HAL exports: single forms pop 4 (read) and 8 (write), buffer forms pop 12. READ/WRITE_REGISTER_* are kernel exports, not HAL exports. | VXP | BIN |
| 02.56 | The older in-HAL debugger port routines (KdPortInitialize, KdPortGetByte and so on) are not exported by any shipped XP SP3 HAL. The HALs export the data symbol KdComPortInUse; the three ACPI HALs import KdRestore from the debugger transport DLL; hal, halapic, halmps and halsp import nothing from it. | VXP | BIN |

## 8. Open items

- Whether the kernel really probes the spin-lock word (02.43).
- Meaning of the HalCalibratePerformanceCounter rendezvous counter on a real MP HAL (02.33).
- Whether HalProcessorIdle has a role in the multiprocessor kernel (02.14).
- 5.2 import list (no 5.2 binaries).
