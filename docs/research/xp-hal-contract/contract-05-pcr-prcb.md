# Contract 05: KPCR, KPRCB, KINTERRUPT, lock numbers and IRQL numbers (x86, NT 5.1 and 5.2)

Writer: quarantined WRK reader; Reviewer: independent reviewer who has not read the WRK (agent), date 2026-11-27, status: cleared with the changes listed in review.md

Ratings and evidence keys: [contract-00-index.md](contract-00-index.md). Layouts below were checked against the Vergilius type viewer for XP SP3 (VG-XP) and Server 2003 SP2 (VG-03). The drafts described 5.2 only; the processor block differs materially on XP, and the XP column here is the one an XP HAL must use. Server 2003 SP1 is not on Vergilius, so the 5.2 column is verified for SP2; the draft's claim for SP1 is not separately confirmed.

## 1. Processor control region (KPCR, reached through FS selector 0x30)

Offsets 0x00 to 0x11F are identical on XP SP3 and 5.2 SP2 apart from the names noted. Size: 0xD70 on XP SP3, 0xFE0 on 5.2 SP2 (the difference is the larger processor block).

| Off | Field | Size | Notes | Rating |
|---|---|---|---|---|
| 00 | NtTib.ExceptionList; on 5.2 SP2 also seen as Used_ExceptionList | 4 | | VXP; V52 |
| 04 | StackBase (5.2: Used_StackBase) | 4 | | VXP; V52 |
| 08 | StackLimit (5.2: PerfGlobalGroupMask) | 4 | 5.2 names from VG-03; the draft says it is non-NULL tested in interrupt paths (WO) | V52; WO |
| 0C | SubSystemTib (5.2: TssCopy) | 4 | | V52 |
| 10 | FiberData (5.2: ContextSwitches) | 4 | | V52 |
| 14 | ArbitraryUserPointer (5.2: SetMemberCopy) | 4 | | V52 |
| 18 | Self of NtTib (5.2: Used_Self) | 4 | | VXP; V52 |
| 1C | SelfPcr | 4 | flat address of this region; read by the shipped MP HALs through FS | VXP; V52 |
| 20 | Prcb | 4 | points at the embedded processor block at +0x120; used by the HAL's queued-lock code | VXP; V52 |
| 24 | Irql | 1 | current IRQL. The shipped UP HAL writes it as a whole dword with the upper three bytes zero, so those three bytes are expected to stay zero. | VXP, SEB; V52 |
| 28 | IRR | 4 | HAL storage: the shipped UP HAL sets one bit per pending software interrupt level here | SEB |
| 2C | IrrActive | 4 | HAL storage by name; use not seen | VXP (name); UNV (use) |
| 30 | IDR | 4 | HAL storage: the shipped UP HAL ORs it into the interrupt-controller mask it writes to the two mask ports | SEB |
| 34 | KdVersionBlock | 4 | debugger data block pointer (WO) | VXP; V52 |
| 38 | IDT | 4 | per-CPU IDT linear address; read by shipped MP HALs through FS | VXP, SEB; V52 |
| 3C | GDT | 4 | read by shipped MP HALs through FS | VXP, SEB; V52 |
| 40 | TSS | 4 | | VXP; V52 |
| 44 | MajorVersion (USHORT) | 2 | the draft's "kernel sets 1/1, HAL checks": values 1 and 1 per RO `xdk/x86/ke.h`; "HAL checks" is WO | VXP; V52 |
| 46 | MinorVersion (USHORT) | 2 | | VXP; V52 |
| 48 | SetMember | 4 | this processor's affinity bit; set by the kernel before HalInitializeProcessor (contract 03) | VXP; V52 |
| 4C | StallScaleFactor | 4 | read by the shipped MP HAL's microsecond stall routine as the multiplier | SEB; VXP; V52 |
| 50 | XP: DebugActive; 5.2: SpareUnused | 1 | | VXP; V52 |
| 51 | Number | 1 | CPU number; read by shipped MP HALs through FS | VXP, SEB; V52 |
| 52, 53 | Spare0, SecondLevelCacheAssociativity | 1 + 1 | | VXP; V52 |
| 54 | VdmAlert | 4 | | VXP; V52 |
| 58 | KernelReserved[14] | 56 | kernel only | VXP; V52 |
| 90 | SecondLevelCacheSize | 4 | | VXP; V52 |
| 94 | HalReserved[16] | 64 | HAL private storage; the shipped MP HALs use words in 0x98 to 0xB0 | VXP, SEB; V52 |
| D4 | InterruptMode | 4 | | VXP; V52 |
| D8 | Spare1 | 1 | | VXP; V52 |
| DC | KernelReserved2[17] | 68 | | VXP; V52 |
| 120 | PrcbData (embedded KPRCB) | | | VXP; V52 |

- 05.1 (SEB) The shipped uniprocessor HAL addresses the boot-processor control region at the fixed address 0xFFDFF000 (it reads Irql at 0xFFDFF024, IRR at 0xFFDFF028, IDR at 0xFFDFF030). `measurements/hal-fs-segment-offsets-used.txt` lists the FS-relative offsets the shipped MP HALs touch (lower bound: the scan of halaacpi and halapic found none, which is almost certainly a limitation of the linear scan).
- 05.2 (WO; this replaces three draft passages that paraphrased header comments: that the front part of the region is addressable by HALs and promised stable, that the bytes after Irql must not be used, and that 0xFFDF0000 to 0xFFDFFFFF is off limits to the HAL) A HAL should treat offsets 0x00 to 0xD3 as the fixed, shared part of the control region, leave the bytes after Irql zero, and keep out of the page that holds the control region and shared user data.
- 05.3 (VXP-binary; RO `ndk/i386/ketypes.h`) The boot-processor control region is at 0xFFDFF000 (KIP0PCRADDRESS). The shared user data page at 0xFFDF0000 is widely documented; not separately re-verified here (WO).
- 05.4 (VXP; V52; RO `ndk/i386/ketypes.h`) GDT selectors: KGDT_R0_CODE 0x08, R0_DATA 0x10, R3_CODE 0x18, R3_DATA 0x20, TSS 0x28, R0_PCR 0x30, R3_TEB 0x38, VDM_TILE 0x40, LDT 0x48, DF_TSS 0x50, NMI_TSS 0x58.

## 2. Processor block (KPRCB, embedded at PCR+0x120)

Offsets are PRCB-relative; add 0x120 for PCR-relative. Rows without a split are the same on XP SP3 and 5.2 SP2.

| Off | Field | Rating |
|---|---|---|
| 00 | MinorVersion (USHORT) | VXP; V52 |
| 02 | MajorVersion (USHORT). The order is minor first, then major. | VXP; V52 |
| 04, 08, 0C | CurrentThread, NextThread, IdleThread | VXP; V52 |
| 10 | Number (CHAR) | VXP; V52 |
| 12 | BuildType (USHORT): bit 0 checked build, bit 1 uniprocessor (RO `ndk/i386/ketypes.h`) | VXP; V52 |
| 14 | SetMember | VXP; V52 |
| 18, 19, 1A | CpuType (CHAR), CpuID (CHAR), CpuStep (USHORT at 0x1A); filled by the kernel before HalInitSystem (WO) | VXP; V52 (WO for timing) |
| 1C | ProcessorState (KPROCESSOR_STATE, 0x320 bytes) | VXP; V52 |
| 33C | KernelReserved[16] | VXP; V52 |
| 37C | HalReserved[16], 64 bytes of HAL storage | VXP; V52 |
| 3BC | PrcbPad0[92] | VXP; V52 |
| 418 | LockQueue: XP 16 entries of 8 bytes (to 0x498); 5.2 33 entries (to 0x520) | VXP (16); V52 (33) |
| XP 498 / 5.2 n/a | PrcbPad1[8] then NpxThread at 0x4A0 | VXP |
| XP 4A0, 4A4 / 5.2 520, 524 | NpxThread, InterruptCount (incremented by the kernel's interrupt paths, WO) | VXP; V52 |
| XP 820, 824 / 5.2 8E0, 8E4 | RequestSummary, SignalDone: IPI request flags and acknowledgement. The kernel fills them before HalRequestIpi and the IPI service routine consumes them (WO for the flow) | VXP; V52 |
| XP 860 DpcListHead, 874 DpcRoutineActive (ULONG), 878 DpcInterruptRequested (ULONG) / 5.2 920 DpcData[2], 958 DpcInterruptRequested (UCHAR), 95A DpcRoutineActive (UCHAR) | DPC state; the HAL's software-interrupt path ends in the kernel's dispatch-interrupt routine (WO) | VXP; V52 |
| XP 8E0 / 5.2 B20 | ChainedInterruptList | VXP; V52 |
| XP B30 / 5.2 DA0 | PowerState (PROCESSOR_POWER_STATE). The idle loop calls its idle function with a pointer to this block in ecx, interrupts disabled; the function returns with interrupts enabled; the power manager installs the function. | VXP; V52 (offset); WO (idle-loop contract) |
| size | XP 0xC50; 5.2 0xEC0 | VXP; V52 |

- 05.5 (dropped) The draft's explanation that PrcbPad0 exists "so the first lock entry falls in the last 8 bytes of a cache line" and the remark that 0x120 modulo 64 is 32 "by design (asserted)" read as paraphrased source comments and are not interface facts.
- 05.6 (SEB) The shipped HALs reach lock number n of the current processor as: load the processor-block pointer from FS:0x20, then use the address at that pointer plus 0x418 plus 8 times n. The draft's PCR-relative form (0x538 plus 8n) is the same address.

## 3. Queued spin locks

- 05.7 (VXP; V52; VG) KSPIN_LOCK_QUEUE is 8 bytes: Next 0, Lock 4. KLOCK_QUEUE_HANDLE is in contract 02.
- 05.8 (VXP; VG-XP `_KSPIN_LOCK_QUEUE_NUMBER`) XP SP3 lock numbers: 0 Dispatcher, 1 ContextSwap, 2 Pfn, 3 SystemSpace, 4 Vacb, 5 Master, 6 NonPagedPool, 7 IoCancel, 8 WorkQueue, 9 IoVpb, 10 IoDatabase, 11 IoCompletion, 12 NtfsStruct, 13 AfdWorkQueue, 14 Bcb; the maximum is 15. The array has 16 entries.
- 05.9 (V52; VG-03 `_KSPIN_LOCK_QUEUE_NUMBER`) 5.2 SP2 lock numbers: as XP except index 1 is an unused spare and 15 is MmNonPagedPool; 16 is an unused spare; 17 onward are timer-table locks; the maximum is 33. The draft's list agrees. The draft's statement that there are 16 timer-table locks follows from 33 minus 17 and is consistent.
- 05.10 (WO; warning) The kernel initialises each processor's array, before HalInitSystem runs, so each used entry has Next NULL and Lock pointing at one global lock word shared by every processor, and unused entries have Lock NULL. Consequently a HAL does not initialise the array. What is observed: the shipped HAL acquire code loads the lock-word address from the entry's second dword on first use, so the array must be initialised by the time the first numbered lock is taken. That the kernel does it, and when, is writer only. Note that on XP the array is smaller than on 5.2: an XP HAL must not touch entries 16 and above.

## 4. KINTERRUPT (size 0x1E4 on XP SP3 and 5.2 SP2)

- 05.11 (VXP; V52; VG-XP and VG-03 `_KINTERRUPT`, identical on both) Type 0 (SHORT), Size 2 (SHORT), InterruptListEntry 4, ServiceRoutine 0xC, ServiceContext 0x10, SpinLock 0x14, TickCount 0x18, ActualLock 0x1C, DispatchAddress 0x20, Vector 0x24, Irql 0x28, SynchronizeIrql 0x29, FloatingSave 0x2A, Connected 0x2B, Number 0x2C, ShareVector 0x2D, Mode 0x30 (0 = LevelSensitive, 1 = Latched), ServiceCount 0x34, DispatchCount 0x38, DispatchCode 0x3C (106 dwords, 0x1A8 bytes).
- 05.12 (VXP-binary) The kernel's three interrupt-dispatch stub variants read Vector at +0x24 and pass the object's Irql (+0x28) in one variant and SynchronizeIrql (+0x29) in the other two as the IRQL argument of HalBeginSystemInterrupt (contract 02).
- 05.13 (WO) The kernel patches the object address and dispatch routine address into the dispatch code, copied from a template. KeConnectInterrupt refuses (returns FALSE) when the object is already connected, Irql is above HIGH_LEVEL, the processor number is not below the number of processors, SynchronizeIrql is below Irql, or FloatingSave is set; the connect runs on the target processor under the dispatcher lock; sharing needs both objects sharable and the same mode.
- 05.14 (WO) The vector the kernel puts in the object is passed to the HAL unchanged; HalVectorToIDTEntry converts to an IDT slot (contract 01).

## 5. IRQL numbers (x86)

- 05.15 (VXP; RO `xdk/x86/ke.h`) PASSIVE (LOW) 0, APC 1, DISPATCH 2, PROFILE 27, CLOCK1 and CLOCK2 28 (CLOCK1 not used on x86), IPI 29, POWER 30, HIGH 31. KIRQL is a UCHAR. The kernel's unexpected-interrupt stub passes 0x1F (HIGH) to HalBeginSystemInterrupt (BIN).
- 05.16 (V52 for 27; UNV-leaning for XP; SEB consistent) SYNCH_LEVEL on a multiprocessor build is IPI_LEVEL minus 1, 28, on XP, and IPI_LEVEL minus 2, 27, on 5.2 (RO `ndk/i386/ketypes.h`). On a uniprocessor build it equals DISPATCH_LEVEL (VXP-binary: the shipped UP HAL raises the synch routines to level 2). The shipped XP halmps raises to the same task-priority value for synch level as for the clock vector 0xD1, which fits 28 and not 27; this was not confirmed against the kernel. The draft said 27 for both releases; for XP use 28 until a guest shows otherwise.

## 6. Open items

- Who initialises PCR IRR, IrrActive and IDR on MP HALs (the UP HAL uses them directly, 05.1).
- Initialisation of the timer-table lock entries on 5.2.
- Confirm 5.2 SP1 layouts against a 5.2 SP1 HAL or kernel (only SP2 is on a public viewer).
- Confirm SYNCH_LEVEL on XP in a guest.
