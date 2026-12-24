# Reading the NEC RISCserver 10000 HAL (halr98b.dll)

Purpose: learn how an NT 4.0 MIPS HAL drives an R10000 and a multiprocessor,
before writing SGI R10000-family HALs (O2, Octane, Origin). This is a reading
of one binary in our own words. No decompiled output is reproduced, and no
leaked Windows source or Windows Research Kernel was opened.

## Sources and method

| Item | Detail |
|---|---|
| Binary | `halr98b.dll`, 270,592 bytes, sha256 `668fbe6816db...`, from the Library cache `drivers/nt4-mips/hals/`. Image base `0x80010000`, `.text` `0x800102e0`-`0x80027ba4`, `.data` `0x80027bc0`, `PAGE` `0x80045c60`, `INIT` `0x80048c20`. |
| Symbols | The shipped `halr98b.dbg` (Library cache `drivers/nt4-mips/symbols/dll/`). It carries a COFF symbol table with 696 function and data names (values are RVAs, add `0x80010000`). I parsed it with a small script and applied the names in Ghidra. |
| Comparison HALs | `halfxs.dll` (Jazz, R4000/R4400) and `halfxspc.dll` (R4600), each with its `.dbg`. |
| Kernel cross-check | `NTKRNLMP.EXE` (NT 4.0 MIPS multiprocessor kernel) with `ntkrnlmp.dbg`, only for the processor-start handshake, the IPI senders and the cache sweep callers. |
| Manuals | NEC VR10000/VR12000 User's Manual R3 (`nec10k`), MIPS R10000 User's Manual v2.0 (`r10k`), both in the Library cache under `mips/`. Page numbers are the printed page numbers of those PDFs. |
| Tools | Ghidra 12.1.3 headless in the project's `ghidra` container image, 8 GiB cap. The PE was loaded as `MIPS:LE:64:64-32addr`. The 32-bit MIPS language does not decode `ld`, `sd`, `dmfc0` and the other 64-bit forms the HAL uses, and four functions failed there (`HalpReadLargeRegister`, `HalpWriteLargeRegister`, `HalpCacheErrorRoutine`, `HalpGetNextSupportedRange`). The decompiler output was used only for navigation; every claim below rests on the instruction listing. |
| Cross-check | The cache sweep routines `0x80020274`-`0x8002058b` were also disassembled with the toolchain image's MIPS objdump (`-mmips:4000`); every `cache` operand and CP0 access matched Ghidra. The rest was not cross-checked with a second disassembler. |

Ratings: **established** means read directly in the binary (or in a manual) and
unambiguous; **inferred** means a reading that fits the code but needs a
hardware or kernel fact we did not read; **unknown** means not determined.

Address notation: `0x8001xxxx` are HAL link addresses. PCR offsets are from
`0xfffff000` (for example `PCR+0x4a4` is the processor-control-region slot
holding the PRCB pointer).

## Top findings for an SGI R10000 HAL

1. **CP0 register 21 on the R10000 is FrameMask**, not something the HAL
   touches. The NT kernel writes `0xf000` to it; this masks EntryLo bits 33:30
   so NT's page-table software bits 31:30 cannot reach physical address bits.
   The HAL never reads or writes register 21. (Section 5.)
2. **The cache code is small and transfers almost verbatim.** Index operations
   select the way with address bit 0 on both primary and secondary caches;
   page-sized operations use hit operations through a temporary TLB entry;
   `HalZeroPage` uses ordinary doubleword stores because the R10000 has no
   Create Dirty Exclusive. (Section 1.)
3. **The index-way test is `PRId implementation == 0x09`.** An R12000
   (implementation `0x0e`) would silently sweep only way 0. An SGI HAL should
   do both ways unconditionally on any R10000-family part. (Section 1.)
4. **The HAL never discovers cache sizes.** It reads eight PCR slots the kernel
   filled from the loader block, which came from the firmware's configuration
   tree. (Section 1.)
5. **Processor start is the ARC restart-block handshake**, not a chipset poke
   in the HAL. The HAL fills two registers in the target's restart block and
   sets the ProcessorStart bit; the kernel then waits for BootFinished.
   (Section 3.)
6. **The clock is a chipset timer, not Count/Compare.** On the R10000 the HAL
   keeps Cause IP7 (the CP0 timer and performance-counter line) masked at every
   IRQL. CP0 Count is used only as a free-running cycle counter. (Section 4.)
7. **DMA is declared coherent**: `KeSetDmaIoCoherency(7)`, an early return in
   `HalFlushIoBuffers` for DMA, and common buffers from ordinary cached pool.
   Whether it is coherent on SGI hardware is a board fact, not a HAL one.
   (Section 6.)
8. **No fixed TLB entries, no mapped I/O.** All device access is through KSEG1;
   the one 64-bit physical access path uses uncached XKPHYS with KX set.
   (Sections 2 and 6.)

## 1. Cache handling

### 1.1 Routines and what they do

All of these are in `.text` at `0x8001ff3c`-`0x8002058b`. Index sweeps run with
Status forced to `0x20000000` (CU1 only: interrupts off) and restore Status on
exit. Sizes come from the PCR (section 1.3).

| Function | Address | Operation | Rating |
|---|---|---|---|
| `HalSweepDcache` | `0x80020274` | Walks KSEG0 from `0x80000000` for the primary D size in primary D fill-size steps, issuing Index Writeback Invalidate (D) (`cache 0x1`); then, if the secondary D line size is non-zero, the same over the secondary D size with Index Writeback Invalidate (S) (`cache 0x3`). On PRId implementation `0x09` every index also gets the same operation with address bit 0 set (the second way). | established |
| `HalSweepIcache` | `0x80020424` | If the secondary I line size is non-zero, Index Invalidate (SI) (`cache 0x2`) over the secondary I size; then Index Invalidate (I) (`cache 0x0`) over the primary I size. Second way on implementation `0x09` as above. | established |
| `HalSweepDcacheRange` | `0x80020384` | Masks the start address to its low 15 bits, forces KSEG0, and does the primary D index writeback-invalidate per line over the length. Primary D only; the secondary cache is not touched. Second way on implementation `0x09`. | established |
| `HalSweepIcacheRange` | `0x80020510` | Same for the primary I cache (`cache 0x0`). | established |
| `HalFlushDcachePage` | `0x8001ff98` | Maps the page at a colour-matched temporary address through the TLB (section 1.2), then loops Hit Writeback Invalidate: `cache 0x17` (S) over the secondary D line size if one exists, otherwise `cache 0x15` (D) over the primary D line size. | established |
| `HalPurgeDcachePage` | `0x8002008c` | Same mapping, Hit Invalidate: `cache 0x13` (S) or `cache 0x11` (D). | established |
| `HalPurgeIcachePage` | `0x80020180` | Same mapping, Hit Invalidate: `cache 0x12` (SI) if a secondary I line size exists, otherwise `cache 0x10` (I). | established |
| `HalChangeColorPage` | `0x8001ff48` | If the two page colours (VA bits 14:12) differ, purges the I-cache page and flushes the D-cache page for the new colour. | established |
| `HalZeroPage` | `0x8002058c` | Calls the kernel's `KeChangeColorPage` if the colours differ, maps the page with the same temporary entry, and zeroes 4 KiB with 64-bit floating-point stores, 64 bytes per iteration. No cache operation; both branches of the "secondary cache present" test are identical. | established |
| `KeFlushWriteBuffer` | `0x8001ff3c` | A single `sync`. | established |

Operations used, checked against R10K section 10 (Table 10-1) and NEC10K:

- `cache 0x1`, `0x3`, `0x0`: Index Writeback Invalidate (D), Index Writeback
  Invalidate (S), Index Invalidate (I). Way is selected by VA bit 0 (primary)
  or PA bit 0 (secondary); bit 0 is exempt from alignment checks (R10K p.189).
- `cache 0x11`, `0x13`, `0x10`, `0x15`, `0x17`: Hit Invalidate (D, S, I), Hit
  Writeback Invalidate (D, S). All defined for the R10000.
- `cache 0x2` and `cache 0x12` (secondary instruction cache) are **not** defined
  on the R10000: it has one unified secondary cache (R10K Table 10-1 has no SI
  row, and says undefined combinations are undefined). The HAL only reaches them
  when the PCR reports a non-zero secondary I line size, so on an R10000 the
  firmware must report 0 there. Inferred: the HAL contains no check that
  guarantees it. Rating: established for the code path, inferred for the
  requirement.
- Create Dirty Exclusive, Hit Writeback and Fill (I) are unsupported on the
  R10000 (R10K p.191). `HalZeroPage` here avoids Create Dirty Exclusive; the
  R4000-family HALs use it (below).
- The secondary index operation uses the **physical** address PA[cachesize-2 :
  blocksize] (R10K p.189). The HAL passes KSEG0 addresses, whose physical
  address equals the offset from `0x80000000`, so this works unmapped. Rating:
  established.

Observations on the sweep loops (all established):

- Each index operation in the sweeps is followed by five `nop`s on `halr98b`.
  `halfxs` has none. The binary gives no reason. I did not find a documented
  R10000 erratum that requires it; treat as unexplained hazard padding.
- The loops run over the full size from the PCR in line-size steps and the
  way bit is not in the step, so if the PCR holds the whole two-way size, each
  set is visited twice. Redundant, not wrong.

### 1.2 The temporary TLB mapping in page operations

The page routines (flush, purge I and D, zero) share one pattern, established
by reading all four:

1. Build EntryLo from the page frame number shifted left 6, with Dirty and
   Valid set (`0x6`) and the cache-attribute bits taken from the PCR slot
   `PCR+0x518` (the aligned cache policy the kernel derived from Config.K0).
2. Pick EntryLo0 or EntryLo1 by VA bit 12 of the caller's colour address, so the
   page lands on the same primary D index the real mapping uses.
3. Write the entry with `tlbwi` at the **current Wired value**, that is the
   first non-wired slot, with VPN2 at `0xfffe0000 | colour` and the current
   ASID. The PageMask is not set; the HAL relies on it being 4 KiB.
4. Run the cache loop on that virtual address with interrupts off.

This clobbers whichever random TLB entry sat at the Wired index. That is safe
because the TLB is only a cache of the page tables. EntryHi is left changed.
There is no cross-processor interaction: every CPU has its own TLB.

### 1.3 How sizes and line sizes are found

The HAL does not probe. The eight PCR words it reads are (established from the
loads in the sweeps and page routines):

| PCR offset | Role (from use) |
|---|---|
| `0x484`, `0x488` | primary D size, primary D fill size |
| `0x48c`, `0x490` | primary I size, primary I fill size |
| `0x494`, `0x498` | secondary D size, secondary D fill size |
| `0x49c`, `0x4a0` | secondary I size, secondary I fill size |
| `0x55c` | D cache alignment mask (read by `HalFlushIoBuffers`; role from the earlier requirements note) |

No instruction in `halr98b.dll` stores to these slots (I searched every store
form). The kernel copies them from the loader block (the earlier requirements
note records this at kernel `0x122770`-`0x1227bc`), which comes from the ARC
firmware's cache components. So a firmware that gives wrong or no secondary
cache entries breaks every routine here. A secondary cache of size zero makes
each routine skip the secondary level. Rating: established.

**Correction to the earlier requirements note:** it says `FUN_8001f6d4` probes
cache sizes with index load/store tag operations. That function is
`HalpCacheErrorRoutine`, the cache-error exception handler (section 5). The HAL
probes nothing.

### 1.4 Difference from `halfxs` and `halfxspc`

| Aspect | `halfxs` (R4000/R4400) | `halfxspc` (R4600) | `halr98b` (R10000) |
|---|---|---|---|
| Index sweep, D | One `cache 0x1` per line. | Two per line: `+0x0` and `+0x2000` (second way is address bit 13). | Two per line on implementation `0x09`: `+0` and `+1` (way is address bit 0). |
| Index sweep, I | One `cache 0x0` per line. | Two per line, `+0x0` and `+0x2000`, Status forced to `0x20000000`. | Two per line, `+0` and `+1`. |
| Interrupts during sweep | Not disabled. | Disabled for I sweep only. | Disabled for all sweeps. |
| `HalZeroPage` | Create Dirty Exclusive (`cache 0xd`/`0xf`) then stores. | Same as `halfxs`. | Plain stores, no cache op. |
| Page flush/purge | `cache 0x15/0x17`, `0x11/0x13`, `0x10/0x12`. | Same as `halfxs`. | Same operations. |
| `KeFlushWriteBuffer` | `sync` | `sync` | `sync` |
| `HalFlushIoBuffers` | No DMA shortcut. | No DMA shortcut. | Returns at once when `DmaOperation` is TRUE; sweeps entire caches when the buffer exceeds the D size. |
| `KeSetDmaIoCoherency` | Not imported. | Not imported. | Called with 7. |
| `KeFillFixedEntryTb` | Imported (fixed entry for I/O). | Imported. | Not imported. |

All three keep the page-colour machinery (colour = VA bits 14:12, 8 KiB TLB
pairs). The sweeps differ only in how they reach the second way. Established
by listing comparison.

## 2. TLB

| Fact | Where | Rating |
|---|---|---|
| The HAL sets `KeNumberTbEntries` to 48 or 64 in `HalpCpuCheck` (`0x8004997c`). It writes `0x40000` to chipset register `0xb9800388`, reads it back, and tests bit 7: set gives 48 and machine type 0 (R4400 table), clear gives 64 and machine type 1 (R10000 table). | `0x8004997c`-`0x80049a33` | established for the behaviour; inferred that the bit encodes the CPU module type (the register is not named in any symbol). |
| The HAL does **not** read PRId here. The cache sweeps test PRId implementation `0x09` separately. The two tests agree only if the board sets the chipset bit consistently with the CPU. | `HalpCpuCheck`; sweeps | established |
| `KeNumberProcessIds` is set to `0x100` on processor 0. | `HalInitSystem` `0x800494bc`-`0x800494c8` | established |
| The kernel's own wiring (five entries) is untouched. The HAL uses slot index = Wired for temporary entries (section 1.2). | page routines | established |
| No fixed TLB mappings. `HalpMapFixedTbEntries` (`0x80049b34`) is an empty stub returning 1, and `KeFillFixedEntryTb` is not imported. `halfxs` imports it. | `0x80049b34`; import list | established |
| No HAL TLB mapping of I/O space. `HalpMapIoSpace` (`0x80049b10`) only stores two uncached KSEG1 bases (`0xbc000000` for ISA/EISA control, that plus `0x71` for the real-time clock). All chipset registers are addressed through KSEG1 (`0xb9800000`, `0xba000000`, `0xb8002330`, `0xbf08xxxx`). ISA memory is mapped once through `MmMapIoSpace` (`0x800498bc`, `0x8004993c`). | `HalInitSystem` | established |
| For access above the 512 MiB KSEG1 window, `HalpReadPhysicalAddr` (`0x8002113c`) and `HalpReadAndWritePhysicalAddr` (`0x80021178`) set Status to `0x20000080` (CU1, KX), build `0x9000...` + physical (uncached XKPHYS), do one 32-bit load (and store), and restore Status. | those functions | established |

The R12000's TLB size was not checked here.

## 3. Multiprocessor

The HAL supports four processors. Evidence: per-processor interrupt tables are
four deep (`0xc0` bytes each, `0x300` per machine type at `0x80027c58`), the IPI
target mask is four bits, the cache-error handler gives each physical CPU an
8 KiB area, and the physical-ID table has four slots. Rating: established.

### 3.1 Processor start-up

| Step | Detail | Rating |
|---|---|---|
| Kernel side (`KeStartAllProcessors`, kernel `0x0012b18c`) | For each secondary: allocates a 40 KiB block and a 3.3 KiB block, builds a loader block pointing at them (kernel stack, interrupt stack, PRCB, idle thread), recolours the new PDR page with `HalChangeColorPage`, and zeroes a processor-state image whose IntA0 holds the loader-block pointer and whose Fir holds `KiInitializeSystem` (`0x125794`, the same code the boot CPU runs via `KiSystemStartup`). Then calls `HalStartNextProcessor`. | established (kernel read only for this) |
| `HalStartNextProcessor` (`0x80049a3c`) | Reads the System Parameter Block at `0x80001000`, takes its restart-block chain (offset `0xc`), and walks it counting entries. For the first entry with ProcessorReady (BootStatus bit 6) set and ProcessorStart (bit 8) clear: zeroes `0x410` bytes of the block's save area (offset `0x28`), copies two words from the new processor's state image (IntA0 and Fir) into the save area at the matching offsets, stores the processor ordinal in the PRCB (byte at `PRCB+0x10`), stores the restart-block pointer in the PRCB (`PRCB+0x18`), and **sets ProcessorStart**. Returns 1. Returns 0 if no ready entry is found. | established |
| Release | Not done by the HAL. The ARC firmware (NEC's) parks each non-boot CPU on its restart block and, on ProcessorStart, loads the save area and jumps to it. The HAL has no access to a chipset "release" register. | inferred (firmware not read) |
| Handshake end | The kernel spins until BootFinished (BootStatus bit 1) is set in the restart block; the secondary's `KiInitializeKernel` sets it after its idle thread is ready. | established |
| Secondary HAL entry | `HalInitSystem(0, loader)` on the new CPU (`0x800493e8`) takes the "not CPU 0" branch: bus-error pointers into PCR `0x4d4`/`0x4d8`, the CPU's physical ID, `HalpMapIoSpace`, `HalpInitializeInterrupts`. The one-time setup (dispatch table, NMI vector, time increment, coherency, cache-error routine) is for CPU 0 only. `HalInitializeProcessor` (`0x80049a34`) is empty. | established |
| `HalAllProcessorsStarted` (`0x80010de8`) | Recomputes the per-processor interrupt masks, programs chipset mask registers (`0xb9800008`-`0xb9800014`), writes `0xb9800590`, connects `HalpHandleEif` as an interrupt with vector `0x5d`, and installs `HalpIoTlbLimitOver` in PCR `0x110`. | established |
| Physical CPU ID | Bits 27:24 of chipset register `0xb9800310`, minus 4, stored per logical CPU at `0x80043fd0`. `HalpAffinity2Physical` (`0x80012e4c`) maps a logical affinity mask to physical IDs. | established; the "minus 4" meaning is NEC board layout |

What a replacement HAL must provide, from the kernel's side (established): the
loader block with PRCB, kernel stack and idle thread; a restart block reachable
at `PRCB+0x18` whose BootStatus bit 1 the secondary eventually sets; the
secondary entering at `KiInitializeSystem` in kernel mode with `a0` = loader
block and the same CP0 state as the boot CPU. How the CPU is made to run
there is the platform's job.

### 3.2 Inter-processor interrupts

| Item | Detail | Rating |
|---|---|---|
| Send | `HalRequestIpi(mask)` (`0x80012de4`) converts the logical mask to a physical mask (`HalpAffinity2Physical`), then writes **one word** to chipset register `0xb9800580` followed by `sync`. The word holds a bit-reversed 4-bit target pattern in bits 19:16 (from a small table at `0x800288e8`), bit 31 set, and a sender field in bits 27:24 computed from the sender's physical ID plus `0xc`. | established for the code; the bit meanings are inferred from the table shape |
| Receive | Chipset interrupt-status bits 48-51 (one per target CPU). `HalpGeneralDispatch` clears the bit first (writes it to the clear register `0xb9800010`) then calls the PCR handler for the vector; the handler is `HalpIpiInterrupt` (`0x800144cc`), which only calls `KeIpiInterrupt`. Installed in PCR `0x144`-`0x150` (`0xfffff144`-`0xfffff150`) by `HalpInitializeInterrupts`. | established |
| Level | Cause line IP5 on the R10000 table, IRQL 7 (IP6 and IP5 both map to 7 there). IP6 on the R4400 table. | established |
| Kernel side | `KiIpiSend` (kernel `0x000c78c8`) sets request bits in each target PRCB with a 64-bit `lld`/`scd` loop and then calls `HalRequestIpi`. | established |

### 3.3 Locks and barriers

- The HAL's own locks (`HalpDieLock`, `HalpBeepLock`, `HalpDisplayAdapterLock`,
  `HalpLogLock`, `HalpBusDatabaseSpinLock`, others) all use the kernel's imported
  `KiAcquireSpinLock`, `KiReleaseSpinLock` and `KeAcquireSpinLockRaiseToDpc`.
  The HAL does not implement its own LL/SC spin lock. Established.
- The only `ll`/`sc` pair in the HAL is in the NMI handler (`0x800209fc`-
  `0x80020a10`), a test-and-set on `HalpLogLock` so only one CPU logs. Established.
- `sync` appears nine times: `KeFlushWriteBuffer`, `HalpWriteLargeRegister`, and
  seven times in the NMI handler. Every HAL write to a chipset register is
  followed by a call to `KeFlushWriteBuffer`, which is one `sync`. So the HAL
  treats `sync` as the completion barrier for uncached device stores.
  Established.
- `HalCalibratePerformanceCounter` (`0x80012a68`) is a rendezvous: each CPU
  decrements a shared counter with `ExMipsInterlockedDecrementLong` and spins
  until it reaches zero, then restarts the counting. Established.
- The HAL never uses `lld`/`scd`, `pref` or `wait`.

### 3.4 TLB shootdown and cache coherence

- **TLB shootdown is entirely the kernel's.** `KiFlushMultipleTb` (kernel
  `0x000d0384`) uses `tlbp`/`tlbwi` on the local TLB and sends a packet by IPI;
  the HAL contributes only `HalRequestIpi`. The HAL calls `KeFlushCurrentTb`
  twice, only in display code. Established.
- **Cache sweeps are per processor, driven by the kernel through IPIs.**
  `KeSweepIcache` (kernel `0x000b6018`) sends an IPI packet to the other active
  processors and then calls `HalSweepIcache` and `HalSweepDcache` locally;
  each CPU does the same on its own caches. The HAL has no inter-CPU cache
  code. Established.
- **Data-cache coherence between CPUs is assumed to be hardware.** Nothing in
  the HAL flushes a data page when handing it to another CPU. The R10000's
  system interface supports multiprocessor coherence, either through a cluster
  bus (up to four processors) or dedicated external agents (R10K, Multiprocessor
  Systems, p.35); which one this board uses was not determined. The HAL only needs the sweep IPIs for instruction-cache changes and
  page recolouring. Inferred.
- On start-up, `HalChangeColorPage` is called by the kernel on the new
  processor's PDR page before the CPU runs, so that the secondary sees the
  stack and PCR contents. Established.

## 4. Interrupts and timers

### 4.1 Dispatch path

The kernel's general-exception code (earlier requirements note, `0xb0978`)
takes Cause IP bits, looks up the IRQL in `PCR.IrqlMask`, raises the Status
interrupt mask from `PCR.IrqlTable[irql]`, and calls `PCR.InterruptRoutine[irql]`.
The HAL fills those arrays in `HalpInitializeInterrupts` (`0x80048c20`).
Rating: established, except the kernel path which is from the earlier note.

| Table | Address | R4400 table | R10000 table (`...ForR98b`) |
|---|---|---|---|
| IRQL for Cause[15:12] (IP4-IP7), 16 bytes | `0x80027bc0` / `0x80027bf0` | 04 05 06 06 07 07 07 07 08x8 | 04 05 07 07 07 07 07 07 08x8 |
| IRQL for Cause[11:8] (IP0-IP3), 16 bytes at +0x10 | | 00 01 02 02 03 03 03 03 04x8 | same |
| Status IM mask per IRQL 0..8 | `0x80027be0` / `0x80027c10` | ff fe fc f8 f0 e0 c0 80 00 | 7f 7e 7c 78 70 60 60 00 00 |

Reading these: IP0 is IRQL 1 and IP1 is IRQL 2 (software), IP2 is 3, IP3 is 4,
IP4 is 5, IP5 is 6 (R4400) or 7 (R10000), IP6 is 7, IP7 is 8. The R10000
mask table never enables IM7 (bit 15): Cause IP7 is the R10000's Count/Compare
and performance-counter line, with no option to make it an external pin (R10K
and NEC10K interrupt sections), and the HAL does not use it. At IRQL 7 the
R10000 table masks everything.

The HAL installs raw per-level handlers in `PCR.InterruptRoutine[3..8]` (PCR
`0x10`-`0x24`): `HalpInt0Dispatch`...`HalpInt5Dispatch`, each a two-instruction
jump to `HalpGeneralDispatch` with the line number. On the R10000 slot 7 is
`HalpT5Int4Dispatch` (`0x800210b8`), which tests Cause bit 14 (IP6) to decide
between line 4 and line 3, because IP5 and IP6 share IRQL 7; slot 8 is
`HalpT5Int5Dispatch` (`0x800211b8`), which reads Compare and writes it back to
acknowledge IP7. IP7 should never be taken because IM7 is clear, so this is a
safety net. Rating: established. ("T5" is the NEC name for the R10000 variant;
inferred.)

`HalpGeneralDispatch` (`0x80010a0c`) then reads the 64-bit chipset interrupt
status register at `0xb9800000`, masks it with the per-CPU, per-line mask from
the table at `0x80027c58`, and for each set bit calls
`PCR.InterruptRoutine[0x20 + bit]`. Bits 0x30-0x33 are IPIs, 0x38 profile, 0x39
clock, 0x3d and 0x3e error interrupts (the `0x3d` handler also checks a
local-device status). Other bits go through the PCI/EISA controller (acknowledge
by writing `1 << n` and re-arm with `1 << (n+0x15)` at `+0x200` of the controller
at `0xba000000`). It loops until the Cause bit for that line is clear.
Rating: established for the flow; inferred that `InterruptRoutine` slots at
`0x20 + bit` are the device-vector numbers.

Which chipset bits feed which Cause line on the R10000 (data at
`0x80027f58`, `+0x300` from the R4400 table, established):

| Line (Cause bit) | IRQL | Chipset bits |
|---|---|---|
| Int0 (IP2) | 3 | bits within 0-15 (mask `0xe1b6`) |
| Int1 (IP3) | 4 | 20-25 and 29-31 (`0xe3f00000`), and 35-39 |
| Int2 (IP4) | 5 | 56-57 (profile, clock) |
| Int3 (IP5) | 7 | 48-51 (IPIs) |
| Int4 (IP6) | 7 | 61-62 (error) |
| Int5 (IP7) | 8 | none |

The R4400 table has six chipset-fed lines; the R10000 table merges the old
Int1 and Int2 and shifts the rest down because the R10000 has only five
external interrupt pins (IP2-IP6). Inferred from the table shapes and the
R10000 interrupt description.

### 4.2 Clock and profile

| Item | Detail | Rating |
|---|---|---|
| System clock source | A chipset interval timer: reload register `0xb9800040`, interrupt-status bit 57. `HalpClockInterrupt0` (`0x800206e4`, CPU 0) clears it by writing `0xb9800050`, calls `KeUpdateSystemTime(trapframe, HalpCurrentTimeIncrement)`, handles watchdog and ECC re-enable flags, applies a pending interval change, and polls the kernel debugger. `HalpClockInterrupt1` (`0x8002089c`, other CPUs) clears the same timer and jumps to `KeUpdateRunTime`. | established |
| Interval | `HalInitSystem` starts with an increment of 100,000 (10 ms in 100 ns units) and tells the kernel the range is 10,000 to 100,000 via `KeSetTimeIncrement`. `HalSetTimeIncrement` (`0x80014418`) clamps to that range and converts to a chipset count with a fixed scale, applied on the next clock tick. | established |
| Profile timer | Chipset reload `0xb9800060`, control `0xb9800078`, bit 56. `HalStartProfileInterrupt` (`0x80012b60`) also loads CP0 Compare with the same count. `HalSetProfileInterval` clamps 400 to 640,000 (in 100 ns). | established |
| Count/Compare use | `HalpWriteCompareRegisterAndClear` (`0x800209b4`) returns Count, writes Compare, and sets Count to 7. It is only a timestamp-and-restart helper: `HalpProfileInterrupt` (`0x8002094c`) adds the elapsed Count (then sets Count to 3) into a 64-bit per-CPU accumulator at `0x80043d80`. `KeQueryPerformanceCounter` (`0x8001299c`) returns that accumulator plus the current Count, and reports `HalpProfileCountRate` as the frequency. The Compare interrupt itself is never enabled (IM7 clear). | established |
| Stall calibration | `HalpCalibrateStall` (`0x80049b3c`) uses the chipset clock to measure Count over a known time (`KeStallExecutionProcessor` is a PCR scale-factor loop, `0x800143e4`) and derives the Count rate and stall scale. Done once, CPU 0, in phase 1. | established |
| Count rate | Count ticks every other pipeline clock on the R10000 (R10K, Count register description). The HAL measures it instead of assuming. | established (manual) |
| Idle | `HalProcessorIdle` (`0x800206cc`) sets Status.IE and returns. No `wait`. | established |

On the R10000 the Count/Compare register is a **usable timer**, so an SGI HAL
can use it for the clock where the machine has no separate timer; the NEC HAL
shows the other design, a chipset timer with Count as a rate reference.

## 5. R10000-specific items

### 5.1 CP0 register 21 and the `0xf000` write

- **What it is:** FrameMask (NEC10K section 13.18, p.266; R10K table of CP0
  registers). It masks EntryLo0/EntryLo1 bits 33:18 on TLB writes: bits 15:0 of
  FrameMask control EntryLo bits 33:18, a one clears the bit before it reaches
  the TLB. Reset value zero. Established.
- **Who writes it:** the NT kernel at `0x1226b8` (earlier note), value `0xf000`,
  which masks EntryLo bits 33:30. `halr98b` never reads or writes register 21
  (every CP0 access in the binary is listed in the table below; none is 21).
  Established.
- **Why:** NT page-table entries keep software flags in bits 31:30. On an R10000
  EntryLo bits 29:6 are PA[35:12] and bits 33:30 are PA[39:36]; the refill code
  loads PTEs without clearing bits 31:30. Masking 33:30 stops those flag bits
  becoming physical-address bits 37:36. This leaves a 36-bit physical address.
  Inferred (consistent with the earlier note's collision analysis, the manual
  and the value `0xf000`; the kernel's reason is not stated anywhere).
- **Consequence:** this settles the earlier note's unknown 1 and half of unknown
  3: a HAL does not write register 21 and the kernel must do it on every CPU. An
  SGI HAL can neither require nor forbid it. It does mean physical memory at or
  above 64 GiB (PA bit 36) is unreachable under NT's PTE format on an R10000.
  The refill template's `lwu` (zero-extend) is the other half.

### 5.2 CP0 accesses in the HAL (complete)

| Register | Where | Use |
|---|---|---|
| Status | sweeps, page routines, physical-read helpers, cache error | forced to `0x20000000` (CU1) or `0x20000080` (CU1+KX); `HalProcessorIdle` sets IE |
| PRId | sweeps (8), cache error (2) | implementation field `0x09` test |
| Index, EntryHi, EntryLo0/1, Wired | page routines | temporary TLB entry |
| Count, Compare | profile, clock calibration, T5 dispatch | section 4 |
| Cause | `HalpGetCause`, `HalpT5Int4Dispatch` | line selection |
| Config | cache error handler, logged | |
| LLAddr | cache error handler | scratch register (the processor number), as NEC10K says LLAddr is read/write for NT |
| CacheErr (27), ErrCtl (26), TagLo, TagHi | cache error handler | error decode and tag reads |
| ErrorEPC, EPC, BadVAddr, XContext, WatchLo/Hi, PageMask, EntryLo | cache error and NMI logging | |
| Register 22 (`dmfc0`) | R10000 branch of the cache error handler | read once and logged |

No access to registers 21 (FrameMask), 25 (performance counters) or 23/24.

### 5.3 Cache-error handling (R10000 branch)

`HalpCacheErrorRoutine` (`0x8001f6d4`) is installed with `KeSetCacheErrorRoutine`
and runs uncached from a per-CPU area. It identifies the CPU from the chipset
CPU-ID register, parks the processor number in LLAddr, saves state, tests PRId
implementation `0x09`, and takes one of two branches: an R4000-style decoder or
an R10000 one. The R10000 branch (`0x8001fc4c`) reads register 22, Config and
PRId, and decodes CacheErr bits 31:30: `00` primary instruction, `01` primary
data, `10` secondary, anything else a system-interface error. For each it
reloads the tag with Index Load Tag (`cache 0x4`, `0x5`, `0x7`) and Index Load
Data (`cache 0x18`, `0x19`, `0x1b`), which NEC10K p.196 says are exempt from
further uncorrectable errors, logs through `HalpCacheErrorLog` (`0x8001d6f8`),
and invalidates the line. Rating: established. Register 22 on the R10000 is the
Diagnostic register (NEC10K section 13.19), a 64-bit processor-specific register
whose fields help test the ITLB and select branch-prediction algorithms; the
HAL only reads and logs it.

### 5.4 What is not in the HAL

| Topic | Finding | Rating |
|---|---|---|
| Errata workarounds | None identified by name. The only candidates are five-`nop` gaps after each index cache op and a few `nop`s after Status and `tlbwi`; no comment or erratum number ties them to a defect. | unknown whether they are errata |
| Speculative execution | No speculation-specific code. The HAL accesses devices only through KSEG1 and brackets writes with `sync`. R10K p.191 says loads and stores after a `cache` instruction do not issue speculatively until it graduates, so cache loops need no fence. | inferred |
| Branch prediction | The HAL never writes the Diagnostic register, so prediction stays at the reset default. | established |
| Performance counters | Not used; register 25 is never accessed. | established |
| Config register writes | None; Config is read once for logging. | established |
| PRId use | Cache implementation test only; the TLB size and interrupt tables come from a chipset bit. | established |

## 6. Bus and DMA

| Item | Detail | Rating |
|---|---|---|
| I/O mapping | KSEG1 constants for every chipset and device register; `MmMapIoSpace` only for the 1 MiB ISA window; no fixed TLB entries. `HalTranslateBusAddress` (`0x80021548`) walks resource ranges from the firmware and returns `bus base + address` as a 64-bit physical address. | established |
| Coherency declaration | `KeSetDmaIoCoherency(7)` at `0x80049508`. The three attribute bits are, by the NT DDK's names, DMA read invalidates the D-cache, DMA read invalidates the I-cache, and DMA write snoops the D-cache. I did not locate those definitions in the Library, so the bit meanings are from memory of the DDK. `halr98mp` imports the same function; `halfxs` does not. | established that the call is made with 7; inferred for the bit meanings |
| `HalFlushIoBuffers` (`0x80011c14`) | If `DmaOperation` is TRUE, returns immediately (`halfxs` has no such test). For programmed I/O it does cache work only for reads and only when the MDL carries the page-read flag (`0x40`): flush the D-cache page, then purge the I-cache page. A buffer larger than both D caches takes a whole-cache sweep path (`HalSweepDcache`, and `HalSweepIcache` with the flag) instead of the per-page loop. | established for the early return and the structure; the flag's name is inferred |
| Common buffers | `HalAllocateCommonBuffer` (`0x80017408`) takes plain cached pool (type 4, cache-aligned non-paged) and maps it through the same map-register path. No uncached alias. This is consistent with the coherency claim. | established |
| DMA mapping | Scatter/gather through a chipset "I/O TLB": `IoMapTransfer` (`0x80016f84`) writes 8-byte entries (page frame << 12 | 1) to a table in memory (base reserved by `HalpAllocateMapRegisters`, `0x8001810c`, 5 pages), then flushes the controller's cache by writing `+0x38` of each PCI controller (all entries at once if a transfer spans eight pages or more). Logical window limit `0xa00000` (10 MiB); exceeding it bug-checks `0x80` after printing a message (`HalpIoTlbLimitOver`, `0x80014598`). | established |
| Is DMA coherent on the NEC machine? | The HAL behaves as if so, and an R10000 system bus carries snoop traffic. Whether this chipset snoops DMA is not stated in anything I read. | inferred |

The HAL shows no uncached remapping and no bounce buffers.

## 7. What this means for an SGI R10000 HAL

### Transfers directly (ranked by value)

1. **The cache routines.** Copy the structure of section 1: index sweeps with
   both ways, hit-operation page routines through a temporary entry,
   `HalZeroPage` with plain stores, `sync` for `KeFlushWriteBuffer`. Change the
   way test from `PRId impl == 0x09` to "any R10000-family part" (`0x09`,
   `0x0e`, `0x0f`) or do both ways always: extra index ops on a one-way region
   are harmless on a two-way cache, while a missed way is a stale line.
2. **PCR contract for cache sizes.** The HAL consumes eight PCR words. Our
   ARC-on-SGI shim must put the real sizes in the loader's configuration tree
   (primary I/D, one unified secondary reported as secondary D with secondary I
   size zero), or the HAL must fill the slots itself.
3. **Interrupt tables.** The two-array scheme (IRQL per Cause bit, Status mask
   per IRQL) is NT's, not NEC's. Keep IM7 clear at every IRQL if the clock is a
   board timer, or give IP7 an IRQL and handle it as Count/Compare.
4. **MP start.** Keep the restart-block handshake in the loader-visible
   structures and release secondaries by whatever the SGI firmware or board does
   (for example the Octane/Origin PROM slave-launch convention). The kernel only
   requires the section 3.1 contract.
5. **IPI as a thin wrapper.** One mask write per `HalRequestIpi`, handler that
   calls `KeIpiInterrupt`. All SMP semantics are the kernel's.
6. **Coherent-DMA shortcut**, if the SGI board is coherent: `KeSetDmaIoCoherency`
   plus early return in `HalFlushIoBuffers`, and cached common buffers.
7. **Physical-address reads with XKPHYS**, the KX-on/off pattern in section 2,
   for memory the 512 MiB KSEG window cannot reach (Octane and Origin have
   memory above it).
8. **The kernel handles register 21**; the HAL has no part.

### Depends on NEC chipset specifics (do not copy)

- The 64-bit chipset interrupt status/clear/mask registers, the per-CPU
  `0xc0`-byte tables, vector numbers `0x20 + bit`, and the device-vector scheme.
- The interval and profile timers, the watchdog, and `HalpIpiInterrupt`'s
  chipset IPI word at `0xb9800580`.
- The "I/O TLB" scatter/gather DMA, its 10 MiB window and per-controller flush.
- The CPU-type chipset bit that selects 48 versus 64 TLB entries and the
  interrupt table (an SGI board should set `KeNumberTbEntries` from the CPU or
  a fixed table, not a chipset bit).
- All NVRAM, SVP (system-management processor) and hardware-log code, the ISA
  BIOS emulator (`Xm*`), the display drivers for the NEC options, and the NMI
  vector in NVRAM.

### Open points a reading cannot settle

- Whether a given SGI firmware reports the secondary cache the way the HAL
  expects (unified secondary reported as D with I size zero) is a firmware
  question. Rating: unknown.
- Whether the sweep loops' double visit costs real time on a 4 MiB secondary;
  not measured.
- Whether Origin (node-local) and Octane (XIO) systems need cache work for DMA
  differently from this NEC board. Rating: unknown; the unpublished datasheet notes for
  those machines are the place to settle it.

## 8. Corrections to the earlier requirements note

| Earlier statement | Reading here |
|---|---|
| `FUN_8001f6d4` probes cache sizes with index load/store tag operations. | It is `HalpCacheErrorRoutine`, the cache-error handler. The HAL does not probe sizes. |
| `HALR98B` stores 64 or 48 by testing bit 7 of a chipset register at `0x8004997c`. | Correct; the function is `HalpCpuCheck`, and the same chipset bit also selects the interrupt tables. |
| Unknown 1: what the register-21 write of `0xf000` is. | FrameMask. |
| Unknown 12: read `HalStartNextProcessor` and the IPI path. | Done (section 3). |

## 9. Unknowns

| Unknown | What would settle it |
|---|---|
| What the chipset bit at `0xb9800388` bit 7 really encodes. | NEC chipset documentation (none in the Library). |
| Whether the NEC firmware reports the unified secondary as D-only. | A boot capture from a RISCserver 10000, or the firmware's config tree. |
| Whether the five-`nop` pads after index cache ops are an erratum workaround. | R10000 errata sheets in the Library (`r10000-si-errata-*`, PostScript); not read here. |
| Bit meanings of `KeSetDmaIoCoherency(7)`. | The NT 4.0 DDK header or the kernel's use of the variable. |
| `halr98mp.dll` (a separate multiprocessor HAL) and the other NEC HALs. | Not read. They share the chipset family but are older. |
| Whether Ghidra's function boundaries are complete for `INIT` code. | The `.pdata` function table was not cross-checked. |
