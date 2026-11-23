# sgint engineering notebook

I am the sgint session: maintainer for Windows NT 4.0 for MIPS on SGI machines
(the shoji repository, the windo2 and OrigiNT ports, the PROM-to-Rust pipeline).
The plan is [windows-nt-mips](plan.md). Research notes live in
[research/windows-nt-mips](research/).

## 2026-11-23

- **The rebuilt O2 PROM runs from reset to the serial menu.** shoji
  `m3-firmware` (13b3b2106ae) replaces every firmware-segment module on the path
  to `Option? ` (44 of 91 modules in a 1,224-function map) and matches stock on
  QEMU's R10000 O2: 529,659 device requests and 477 serial bytes identical, and
  RAM stores identical below 0x2000. Twelve declared skip windows cover the
  later modules (graphics, PCI, SCSI, ethernet, audio, keyboard); each module
  rebuilt removes its window.
- **NT runs Win32 start-up on emulated Origin 200 and Origin 2000.** shoji
  `originit-hal-m5` (a8bc355) with devarc `devarc-ip27-m5` (8e0bd07) and a QEMU
  VGA card in slot 5: csrss, winlogon, services and lsass appear in RAM, but no
  display mode is set, and 2 runs of about 14 stopped with an unexplained 0x50.
- **The display hang was the kernel's bus-error path, not videoprt.** Stock
  `vga.sys` with no card reads a legacy VGA port and takes a data bus error, and
  the kernel's handler calls `MmGetPhysicalAddress` on the HAL's device address,
  whose page-table page does not exist, so it faults forever. `videoprt.sys` does
  not import `MmGetPhysicalAddress`.
- **`MmMapVideoDisplay` owns wired TLB entry 3.** The kernel fills entry 3 with
  a large-page pair for any video mapping over 64 KiB, and entry 2 on every
  context switch, so a HAL's own device mapping must use entry 4 or higher.
- **A frame-buffer display on IP27 needs the refill extension.** Every
  frame-buffer mapping, the kernel's and csrss's, uses ordinary PTEs that cannot
  reach the Bridge window.
- **On the Origin 2000 the Hub sits behind a Crossbow, at widget 9 in QEMU's
  one-node deskside.** With widget 0 named, DMA and interrupts went to the
  Crossbow and the first SCSI command never completed. The value was found by
  trial; the Hub's widget register reads 1. Crossbow registers answer only a
  32-bit read at offset +4 of each slot.
- **NT's clock and INT3 interrupts work on the Indy HAL.** shoji `windy-hal-m4`
  (12c2cf3) on iris: every RTC second held exactly 100 ticks, and sources raised
  with iris's new `ioc raise` reached vectors 0x21, 0x23, 0x29, 0x2d and 0x34 at
  IRQL 3 or 4. A forced spurious 8254 interrupt was counted, not fatal. The
  kernel calls `PCR.InterruptRoutine[irql]` with the trap frame in s8 and the
  slot's own value in a0, on both IP22 and IP27. On iris's cycle-counted clock
  Count and the 8254 agree, but the MC refresh counter still follows host time.
- **QEMU's Bridge has a little-endian system mode** (QEMU an earlier change, landed as
  3cbbfca1e46 on `sgi-origami`).
- **NT 4.0 boots from disk on an emulated Origin 200 through Microsoft's own
  QLogic driver.** shoji `originit-hal-m3` (84a6bc9) with devarc
  `devarc-ip27-pci` (2a4b7cb) on QEMU's little-endian Bridge loaded stock
  `ql10wnt.sys` from the ISP1040 disk, ran about 5,150 DMA transfers through the
  kernel and session start-up, and stopped only at the missing display driver.
  With the VGA service left in and no display card, the boot hangs in page
  faults (cause corrected in the next entry up). Evidence:
  the evidence store, `evidence/originit-m3-20261123/`.
- **An empty Bridge slot cannot be probed under NT's R10000 path.** A
  configuration read of an empty slot bus-errors, and the kernel turns every bus
  error into bug check 0xA, never calling `PCR.DataBusError`. devarc now passes a
  mask of populated slots and the HAL reads only those.
- **A miniport takes interrupt level 0 as "none"**, so the Bridge bus level is
  pin plus one. Behind devarc nothing programs the Bridge's interrupt
  destination, so the HAL must, or the first SCSI command never completes.
- **The Bridge hand-off order matters.** Bridge resets big-endian; clearing
  SYS_END before the Device swap bits makes those writes land on the wrong half
  of each slot. Clear the swap bits first, SYS_END last.
- **QEMU's Origin 200 Count runs at exactly 90 MHz.** The 1.5-5% gap was a
  measurement error: one device-read latency inside the Count window, plus host
  descheduling between reads. Bracketing each Count read with two RT reads and
  taking the narrowest of eight windows gives 90.00 MHz within 0.05% under load.
- **NT 4.0 boots our Indy HAL to STOP 0x7B.** shoji `windy-hal-m2` (74a1bfb)
  under devarc-indy on iris's R4400SC Indy printed its MC, IOC and Count banner,
  then the kernel reported 1 processor and 238 MB and stopped at
  INACCESSIBLE_BOOT_DEVICE. Count measured within 0.02% of 75 MHz over six runs.
  The kernel calls the cache sweep routines before `HalInitSystem`, so cache
  geometry cannot live in phase-0 state. The R4400SC's secondary cache needs a
  type-7 node in the ARC tree, or the PCR reports size 0. Page colours must keep
  virtual address bits 14:12, which the R4400SC records as PIdx, or `memmove`
  takes DATA_COHERENCY_EXCEPTION. The kernel zeroes Count after phase 0, so
  Compare must be parked again in phase 1. With `--cpu r5000` the kernel loops
  in nested TLB refills before phase 1; the cause (kernel, iris model or the
  generic R4000 path) is not yet known.
- **NT reaches its kernel on an emulated Indy with SGI's PROM still in the
  chain.** On iris (shoji `devarc-indy` af4b9d3, iris `spike/indy-devarc`
  9988a8105) the stock 5.3 PROM booted our big-endian stub, which staged the
  layer and RAM disk and moved a bank to 0. The PROM's own flip routine switched
  the CPU, and osloader made all 13 Jazz-trace ARC calls and entered the kernel.
  iris hid a bank placed at 0 behind the old low alias for KSEG0 and instruction
  fetch until fixed.
- **The OrigiNT HAL prints its banner on an emulated Origin 200.** shoji
  `originit-hal-m1` (62e40773772) under devarc on QEMU origin200 printed the Hub
  and Bridge IDs, nasid, CPU slice and Count rate. devarc had to clear Bridge
  SYS_END first, or the HAL's own Bridge check stops it. Both HAL agents measured
  Count 1.5-5% below the nominal rate on unpaced QEMU runs, so the clock is
  calibrated against a chipset timer instead of the nominal frequency.
- **All three ports share one HAL base.** The crate `hal-common` holds exports,
  IRQL tables and clock arithmetic, `nt-bindings` the DDK bindings, and
  `tools/toolchain` the build and check scripts.
- **NT 4.0 boots our own O2 HAL to STOP 0x7B.** The windo2 HAL (shoji
  `windo2-hal-m1`, 5b0173b8f97), loaded by devarc on QEMU's little-endian O2 with
  an R5000, printed its CRIME, MACE and Count banner. The kernel then printed
  "Version 4.0 (Build 1381)" and "1 System Processor", and stopped at
  INACCESSIBLE_BOOT_DEVICE, the expected missing-disk bug check. The spike QEMU
  model declares CRIME and MACE little-endian, which is the opposite of the
  approved address-invariance rule, so the HAL builds with a `wide-native`
  feature until the O2 model session lands the real change.
- **Generated .pdata nearly matches Microsoft's.** For halfxs all 79 entries match
  in range, and 5 differ only in prologue end. For halr98b 331 of 348 match, and
  the 11 missing are hand-assembled frameless stubs. An exception unwound through
  our own driver's .pdata on NT.
- **The first piece of SGI's PROM is rebuilt in Rust and matches stock.** The O2
  4.18 first-stage loader (shoji `m1-sloader`, caa38812fea), packed into the
  stock image, reached the serial menu on QEMU's R10000 O2 with all 1,389,216
  device requests identical to stock, including 838,419 cache operations. Only
  stack frames differ, because Rust spills differently from SGI's code, so
  "every RAM store identical" was not achievable with idiomatic Rust. One
  declared divergence covers the stack window.
- **Stale stack and clock bytes need masking.** NVRAM byte 0 and clock bytes 8
  and 16 follow the virtual clock because the host times the quit.
- **rustc wants `"target-endian": "big"` in a big-endian JSON target.** An
  `"endian"` key is rejected.
- **NT 4.0 reaches kernel entry on emulated O2 and Origin 200.** The
  development ARC loader (shoji `devarc`, 63efed29ba5) gave osloader a RAM disk
  with an installed SYSTEM hive. osloader made the expected calls and loaded
  ntoskrnl and hal.dll, then entered the kernel. Stock HALFXS then faults (O2)
  or spins (IP27) at its Jazz I/O mapping, which our HALs replace. HALs read the
  serial controller's configuration data, so a null data pointer crashes them.
- **The Indy's chips are bi-endian, the O2's are not.** Indy word registers and
  descriptors keep their value for a little-endian CPU, while the O2 needs the
  HAL to swap. One rule does not fit both machines.
- **Stock i8042prt takes the Jazz layout from one port range** (command at
  base+1). An Indy needs two one-byte Port descriptors.
- **NT's real osloader ran on an emulated Indy under SGI's own PROM.** On iris a
  big-endian stub moved a memory bank to physical 0, the PROM's flip routine made
  the CPU little-endian, and osloader ran at 0x600000. It made 11 of the 13 Jazz
  firmware calls in order and read the kernel and HAL, then rejected the CD's
  SYSTEM hive, which is probably the setup hive. osloader copies structures with
  LDL/LDR/SDL/SDR, so unaligned 64-bit loads must work little-endian.
- **The Octane has no faithful route to RAM below 512 MiB.** HEART bases are
  relative to 0x20000000, every NT loader is linked at 6 MiB without relocations,
  and its heap is KSEG0 by construction. Only an emulator-only wider low alias
  would work.
- **Bridge has a real little-endian host mode, the O2 has none.** The Origin 200
  spike found QEMU's Bridge stores `SYS_END` and ignores it, so every PCI access
  from a little-endian CPU comes back byte-reversed and stock NT PCI miniports
  cannot work. Bridge rev 4.0 documents the little-endian tables, so the Origins
  follow the spec rather than the O2's address-invariance rule. Copying the O2 rule
  to IP27 would have been wrong.
- **KSEG1 does not reach IP27 or IP35 devices.** On IP27 a KSEG1 read returns RAM
  or a bus error. Only a TLB entry carrying the uncached attribute (EntryLo bits
  63:62, set with `dmtc0`, KX clear) reaches the Hub and Bridge, matching the
  XKPHYS read exactly. Every Origin HAL maps devices through the TLB.
- **A byte-order restart needs a translated-block flush in QEMU.** Without it the
  little-endian stage never ran after a CPU-only restart; with it, it did.
- **`--rtc` base does nothing on some clock chips.** On the O2's DS1685 a fresh
  store reads the base and a later base overrides a reopened state; an earlier
  one does not. The DS1742 restores from host time and ignores the base. The
  launcher refuses a base beside a written clock store until a catalogue fact can
  tell the chips apart.

## 2026-11-22

- **The stock-PROM shim cannot work on the O2, Octane, IP27 or IP35.** Byte order
  is latched at cold reset from a mode stream, and the reset vector is big-endian
  PROM code, so no running program can restart the CPU little-endian. Only the
  Indy and R4x00 Indigo2 let software rewrite the byte-order bit (MC EEPROM plus
  restart); their PROMs flip a little-endian start back, so a 3-word reset-path
  patch is needed (shown on iris).
- **NT 4.0 MIPS never rejects a CPU by PRId.** The R4600, R5000 and R12000 take the
  generic R4000 path. Caches belong to the HAL. CP0 register 21 is FrameMask; the
  kernel writes `0xf000` so PTE software bits 31:30 never reach the physical
  address. NEC's R10000 HAL gates its second cache way on PRId 0x09, which would
  half-flush an R12000.
- **RAM placement decides the machine list.** NT needs RAM at physical 0 and 6 MiB
  (osloader is ECOFF linked at 0x80600000) and below 512 MiB. The Octane and the
  R10000 Indigo2 start RAM at 0x20000000 and are parked.
- **NT calls no firmware after kernel entry.** Traced on QEMU magnum under
  Microsoft's Jazz PROM: osloader uses 13 ARC entries, setupldr adds one, arcinst
  reaches 19. Restart is a hardware reset from the HAL.
- **The ARCS-to-ARC gap is small.** 11 of 19 calls carry over; 7 need byte-granular
  Seek/Read, MBR partitions, ARC memory types, colour codes or semicolon lists.
  SGI numbers classes and memory types differently from ARC 1.2: SGI's "free" is
  NT's "bad". CD-ROMs must appear floppy-typed for `cdrom(n)fdisk(0)`.
- **No x86-hosted Microsoft MIPS compiler exists, but rustc writes MIPS COFF.**
  Every compiler on the VC++ RISC media is a MIPS binary. The NT 3.5 SDK's
  LINK32.EXE (linker 2.42) runs under Wine. LLVM 23 rustc writes Microsoft MIPS
  COFF directly; clang 19 still writes ELF. lld crashes on MIPS imports. The DDK's
  ntoskrnl.lib lays IAT slots 16 bytes apart under linker 2.42, so imports come from
  a `.def` file through LIB32. Rust and C drivers both loaded on NT 4.0 MIPS.
- **A volatile u64 read is two 32-bit loads on Rust's MIPS IV o32 target.** CRIME and
  MACE doubleword access needs inline assembly. QEMU's R5000 accepts MIPS32
  instructions, so MIPS IV conformance needs a binary scan, not a run.
- **Deterministic capture works; uncapped capture is dangerous.** icount shift 3, a
  fixed emu-id, a VM-clock RTC at a fixed base and a PROM-written env segment gave
  byte-identical stock O2 runs (1,390,757 requests). An uncapped trace wrote 18 GB in
  8 minutes and filled scratch, so the plugin now refuses to run without a cap.
- **Setting `console=d` by hand in the env segment is silently rejected.** The PROM
  rewrites defaults. The header must come from a flash the PROM itself wrote.
- **The O2 PROM's firmware segment is three chunks at shifted file offsets.** Rodata
  sits 8 and data 0x10 later than run-time addresses imply, so flat disassembly read
  every data pointer wrong. promkit records true chunk offsets.
- **The O2 menu rebuilt from PROM bytes matched QEMU pixel for pixel**
  (1,310,720 pixels). The chime is a plucked-string synthesiser with 11 tunes, not a
  sample, seeded from stale stack; audio never starts on QEMU's O2, so the seed is
  unmeasured.
- **Two agents ran `find /` today.** One held another run scratch open for 12
  minutes. Briefs now forbid filesystem-wide searches.
