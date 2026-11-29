# The SN2 port (`sintwo`): 64-bit Windows on SGI's Itanium Altix and Prism machines

Status: design; the IA-64 work is paused as of 2026-11-28 ([where it stands](../notebooks/sintwo.md#2026-11-28-paused-before-the-second-locatehandle-was-explained)). The first three proofs ran on 2026-11-28 ([section 7](#7-the-first-proofs-and-the-order-of-work)): the tables dump works, and the Windows loader runs only after a shim and then stops at its own error. Written 2026-11-27 against chips `92a0517c`, QEMU `sgi-origami` `26d07c743ec` and Launcher `main` `1021a44fc9e`. No Windows code has run on any SN2 machine, real or emulated. The port name `sintwo` (nickname shubby or shrub) is the maintainer's. Every crate, driver and file name below is a proposal until the owner names it. Amended 2026-11-28 with the owner's decisions of 2026-11-27 and the IA-64 Rust toolchain spike ([section 11](#11-owner-decisions-of-2026-11-27-and-the-rust-route)).

Ratings are the six of QEMU's SGI manual pages: **established** (a published specification, SGI's own Linux platform code or a shipped binary read in full says so), **observed** (a run or capture shows it, here always an emulator or a third party), **software expectation** (a public driver, loader or manual assumes it), **inferred**, **approximation**, **unknown**. Choices carry no rating. Under the SN2 evidence order SGI's Linux platform code (`arch/ia64/sn`, `include/asm-ia64/sn`) ranks as vendor source, so a fact it defines is established ([chips `platforms/sn2/README.md`](https://forge.example/owner/chips/src/commit/92a0517c/platforms/sn2/README.md)). Chips pages below are cited by path at `92a0517c`.

## 1. Answer first

- **Target Windows Server 2003 SP2 for Itanium-based systems** (NT 5.2), Enterprise Edition, on the Altix 350 first. It is the last NT 5.x release for IA-64, the kernel generation the Visual Workstation's XP and 5.2 contract work already describes, and it has a desktop with System Properties and winmsd. XP 64-Bit Edition Version 2003 is the workstation alternative for the Prism.
- **The firmware needs no byte-order work and no second firmware.** IA-64 runs little-endian, Windows and SGI's Linux both run that way, and SGI's own PROM already puts the PIC in little-endian mode. SGI's PROM ends in an EFI 1.10 firmware with a boot manager, the interface every IA-64 Windows loader expects. Microsoft's `setupldr.efi` and `ia64ldr.efi` run unedited from it, so there is no chain loader, no flash write and no latch.
- **What SGI's firmware lacks for Windows is tables, not code paths.** At hand-off it publishes no usable DSDT (a header-only one, observed in P1), no I/O SAPIC and no SMBIOS (section 3). A small EFI driver of ours, loaded from the disk by SGI's own boot manager, fills that gap. A PROM rebuild is not needed for Windows.
- **A custom HAL is unavoidable.** SN2 has no I/O SAPIC and no processor interrupt block (inferred from the tables and Linux, section 4). Device interrupts are PIC stores into SHub registers, IPIs go through a SHub register, PCI DMA needs PIC address attributes and I/O ports need SN2 translation. A stock ACPI HAL can do none of these.
- **The HAL, the EFI driver and the drivers can be Rust.** rustc and LLVM have no IA-64 target, but rustc's GCC backend on a libgccjit built for IA-64 compiles `no_std` Rust to IA-64 code: a Rust EFI application printed at SGI's EFI shell on QEMU, and a Rust kernel driver links with Microsoft's IA-64 linker (observed, [section 11](#11-owner-decisions-of-2026-11-27-and-the-rust-route)). Our Rust chip crates can then link in, not only serve as specifications.
- **The emulator is further along than anything else here.** QEMU's `altix350` runs SGI's unmodified SAL 5.04 PROM to its EFI shell and boots Linux to a login on one or two processors (observed, Launcher `docs/NOW.md`). The first Windows proofs need no new emulator work.

## 2. Which Windows, and which machines

### 2.1 Windows for IA-64

| Release | Kernel | What it runs on | Rating and source |
|---|---|---|---|
| Windows Advanced Server, Limited Edition (and Datacenter LE) | 5.1 pre-release | Itanium, OEM-only | as reported by Wikipedia's UEFI article, not re-read; not held |
| Windows XP 64-Bit Edition (Version 2002) | 5.1 | Itanium only; released 2001-10-25 | established as published history (Wikipedia, "Windows XP 64-Bit Edition"). Itanium 2 support came with Version 2003, so a Madison CPU rules this release out (inferred) |
| Windows XP 64-Bit Edition Version 2003 | 5.2 | Itanium and Itanium 2; released 2003-03-28, discontinued January 2005 | same source. No service pack for it is recorded there (unknown) |
| Windows Server 2003 for Itanium-based systems, Enterprise and Datacenter | 5.2, RTM, SP1, SP2 | Itanium 2; Web and Standard editions have no IA-64 build; R2 has none | established as published history (Wikipedia, "Windows Server 2003"); that SP1 and SP2 shipped for IA-64 is software expectation from HP's Integrity driver notes, not re-read |
| Windows Server 2008 and 2008 R2 for Itanium-based systems | 6.0, 6.1 | Itanium 2; 2008 R2 is the last Windows for IA-64 | established as published history (Wikipedia, "IA-64") |

Server 2003 and later IA-64 builds require ACPI (Wikipedia, "Windows Server 2003", software expectation). Microsoft's "Designed for Windows" requirements for Itanium systems ask for ACPI 2.0 SAPIC support and a Multiple SAPIC Description Table, Itanium machine-check support, EFI boot from USB input devices, a legacy serial port with console redirection described by the EFI console device path, and El Torito no-emulation CD boot ([Microsoft, "Additional issues for 64-bit systems"](https://learn.microsoft.com/en-us/previous-versions/windows/hardware/design/dn613876(v=vs.85)), now in the Library at `windows-ia64/ms-additional-issues-64-bit-systems.html`). DIG64 2.2, which the platform rules follow, is held at `standards/dig64/`. These are logo requirements, a software expectation, not the kernel's minimum.

Booting works like this on every IA-64 Windows system (software expectation from HP's Integrity guides, Library `windows-ia64/hp-configuring-windows-server-2003-integrity-c00090141.pdf` and `windows-ia64/hp-kernel-debug-windows-server-2003-integrity-c00273369.pdf`, and Microsoft's GPT FAQ, `windows-ia64/ms-windows-and-gpt-faq.html`):

- Setup starts as `setupldr.efi`, run from the CD at the EFI shell.
- The boot disk is GPT with an EFI system partition (FAT, 100 MB to 1 GB) and a Microsoft reserved partition. IA-64 Windows boots only from GPT.
- The installed loader is `\EFI\Microsoft\WINNT50\ia64ldr.efi` on the system partition. A firmware `Boot####` variable carries its path and the Windows options (`OsLoadOptions`, for example `/redirect`). HP says it must be started by the boot manager, not typed at the shell. HP's `nvrboot.efi` edits these entries.
- HP's firmware had a Windows mode (`acpiconfig windows`) without which Windows "will display a blue screen". IA-64 firmware publishing different ACPI tables for Windows has precedent.

Server 2008 replaced `ia64ldr.efi` with the Vista boot manager and `winload.efi`. It is not this design's target.

Microsoft shipped one HAL for IA-64: the Server 2003 RTM and SP1 and XP media list only `hal.dll`, as `acpipic_up` and `acpipic_mp`, and Server 2003 installs only the multiprocessor kernel (observed in each CD's `txtsetup.sif`; XP Version 2002 also lists `halaacpi.dll`). [The toolchain study](../research/ia64-rust-toolchain.md#which-ia-64-windows-to-run) has the per-release table. Nothing found says Microsoft licensed OEM HALs for IA-64 as it did for x86 Datacenter machines. Technically the loader takes whatever `hal.dll` it is given, as on MIPS, and Setup's OEM HAL route applies (software expectation from 5.x Setup; untested on IA-64).

### 2.2 Did any SGI Altix run Windows?

No. No SGI statement, Windows catalogue entry or press report found says an Itanium Altix or Prism was supported on Windows.

Launch coverage (ESJ and HPCwire, January 2003) and a 2004-era third-party Oracle-on-Altix page say SGI supported Linux only on IA-64. SGI certified Windows Server 2008 R2 in 2011 on the Xeon-based Altix UV (The Register, 2011-02-03), a different CPU and chipset. Rating: inferred, from the absence of any claim and SGI's own Linux-only statements. HP, Bull, NEC, Unisys and Fujitsu did ship Windows on their own Itanium chipsets. The HP Integrity cell machines are the nearest analogue: ccNUMA, but with I/O SAPICs.

### 2.3 Which SGI machines

Board names follow chips `references/sgi-codenames.md` (last changed at `cadf4a72`, after `cf5a54b6`). The brief's "Prism (IP41/IP57)" is half right: IP41 is the Altix 3000 C-brick board, and the Prism uses IP57.

| Machine | Node board, SHub | I/O | Windows relevance | Rating and source |
|---|---|---|---|---|
| Altix 350 | IP57, SHub 1; one or two Itanium 2 per node; up to 16 modules over NUMAlink 4 | PIC on a riser, IO9 card (IOC4, ISP12160, Ethernet) or the later IO10 (IOC4, Vitesse VSC7174 SATA) | the first target: QEMU models one node | established: chips `platforms/sn2/README.md`, `altix-350.md`, `altix-350-base-io.md`; SHub 1 from SGI's `README.snprom` |
| Altix 3300, 3700 | IP41 C-brick, two nodes of two processors, SHub 1 | IX-brick and PX-brick, three PICs each; 3700 has R-brick routers | second: same chips, more nodes | established for the SHub 1 assignment (`README.snprom`), IX-brick PICs from 007-4604-001 p.4 |
| Altix 3700 Bx2 | IP57 in a CR-brick, four nodes, "SHUB 1.2" | IX- and PX-bricks | as the 3700 | established: 007-4377-002 Figure 3-3 |
| Prism (deskside, Power, Team, Extreme) | IP57 (inferred for the 2U modules; printed in the Extreme figure), SHub generation unknown except Extreme (SHub 1.2) | TIOCA AGP bridge with ATI FireGL boards; base I/O card with IDE, SATA and Ethernet; USB on a daughter card | the graphics target: a desktop on a real head | chips `platforms/sn2/prism.md`, `prism-deskside.md`, `graphics-attachment.md` |
| Altix 330, 450, 4700 | SHub 1 (330), SHub 2 (450, 4700) | PIC (330); TIO family (4700) | later; SHub 2 and TIO have no model | chips `platforms/sn2/README.md` |

Partitions (several OS instances on one NUMAlink fabric, Linux's `sgi-xp`) are out of scope: Windows runs inside one partition.

## 3. Firmware

### 3.1 What SGI's PROM provides

The image read is `shub1snprom.bin`, snprom 10.54, SAL 5.04, the one SGI's README names for the Altix 350 and the one QEMU runs. Everything in this table is established by reading that image (chips `software/firmware/snprom/os-handoff-tables.md`, `efi.md`, `software/sal/runtime-services.md`) unless the row says otherwise.

| Layer | What it gives an OS |
|---|---|
| PAL | Intel's PAL_A and PAL_B, the processor-specific parts byte-identical to Intel's own; `PAL_PROC` at `0x01ff_f800` |
| SAL | SAL system table, spec revision 3.2, OEM `SGI`, product `SN2`: entry point, platform features (ITC drift only), a translation register entry, PTC domains, AP wake-up by external interrupt vector `0x12`. Generic SAL calls: `SET_VECTORS`, the machine-check state calls, `CACHE_FLUSH`, `PCI_CONFIG_READ` and `WRITE`, `FREQ_BASE`, `PHYSICAL_ID_INFO`. SN calls from `0x02000000` upward for console, klconfig, I/O discovery and interrupt allocation |
| EFI | EFI 1.10, Intel's sample implementation with SGI drivers: `AltixPciRootBridge`, PCI bus, IOC4 ATAPI, QLogic and Silicon Image pass-through, SATA, SCSI bus and disk, partition and FAT, OHCI USB with keyboard, mouse and mass storage, PXE, `PciVgaMiniPort` with an x86 BIOS emulator for VGA option ROMs, the shell (about 40 commands, `bcfg` among them) and the boot manager with `Boot####`, `BootOrder`, `BootNext`, `Driver####` and `DriverOrder`. A FIT archive adds `drv_fpswa.efi`, the floating-point software assist IA-64 operating systems need, plus LSI SAS and Broadcom UNDI drivers |
| EFI runtime | real `GetTime` and `SetTime` (SHub RTC plus a base time), real variable services over a flash store, real `ResetSystem` (warm and cold reach the L1's reset command), real `SetVirtualAddressMap`; wake-up time unsupported |
| Console | EFI's console is SAL console calls to the L1 system controller. No IOC4 UART is touched before the OS |
| Configuration tables | SAL system table, ACPI 2.0 RSDP, an HCDP/PCDP table (revision 3) whose entries are PCI VGA devices only, the debug image table, and an option-ROM table when present. No SMBIOS, no MPS, no ACPI 1.0 |
| ACPI at hand-off | XSDT with MADT, SRAT, SLIT and FADT only. The MADT has one local SAPIC per CPU, local APIC address 0, and no I/O SAPIC, override or NMI entries. The SRAT gives each node 64 GiB of cacheable window. The FADT (revision 3) has a zero 32-bit `DSDT` but, observed at the EFI shell, an `X_DSDT` naming a header-only DSDT (see the next row), SCI vector `0x34`, the headless flag, and PM blocks that point at zeroed RAM |
| DSDT | observed (P1, 2026-11-28, QEMU): the PROM prints `SAL ACPI: generating DSDT...` before EFI starts, and at the shell `X_DSDT` is set. The table is header-only (length 0x24) and the XSDT does not list it, but the pool behind it holds about 0x35c bytes of AML (`\_SB_`, a `C4H000` device with `_HID` `SGIHUB`, PCI root bridges `P000` and `P001` with `_HID` `PNP0A03`, `_SEG` 2 and 1) and an SSDT header. `NoACPIIO` stops the generation but leaves the header-only DSDT. Inferred: SAL completes the length and the XSDT entries when the OS's first SN I/O call or `SET_OS_FEATURE_SET` features 2 and 3 ask. [Notebook](../notebooks/sintwo.md#2026-11-28-the-tables-sgis-firmware-publishes-and-server-2003s-loader-at-the-efi-shell) |

### 3.2 What the Windows loader and HAL need, and the gaps

| Windows needs | SGI gives | Gap | Rating |
|---|---|---|---|
| EFI 1.10 boot services, block I/O on the boot disk, FAT system partition, CD boot | all present; the EFI shell lists disks and a CD-ROM on the ISP12160 on QEMU | none expected | established (image); observed on QEMU |
| GPT partition support in EFI | the EDK `Partition` driver is linked in | whether this build reads GPT is unknown; EFI 1.10 defines GPT | unknown |
| boot manager that starts `ia64ldr.efi` with its load options | Intel's sample boot manager | none expected | software expectation |
| EFI variables Windows reads and writes for its boot entries | real variable store in node flash | its size: 16 banks of 64 KiB; what survives power loss is unknown | established for the store |
| FPSWA protocol | `drv_fpswa.efi` loaded by the PROM | none | established |
| SAL entry, PAL entry, `SAL_FREQ_BASE`, `PAL_FREQ_RATIOS`, machine-check SAL calls | present | none expected | established |
| PCI configuration access through SAL | `PCI_CONFIG_READ`/`WRITE` present; returns status 0 and no data for a missing device | a missing device may not read all-ones | established (handler); the effect on Windows unknown |
| MADT with I/O SAPICs and a processor interrupt block address | none, address 0 | **no hardware to describe**: the HAL must route interrupts and IPIs itself (section 4) | established (tables); inferred that SN2 has neither unit |
| DSDT with PCI root bridges at boot | a header-only DSDT at `X_DSDT`; its AML (root bridges `P000`, `P001`) sits behind the header, outside the declared length, and no SSDT is in the XSDT | Windows makes no SN SAL call, so it would see an empty namespace | observed on QEMU (P1); the finalising step is inferred |
| SMBIOS for winmsd's manufacturer and model | none | winmsd would show no SGI details, which the acceptance needs | established (no installer in the image) |
| a serial console port in the PCDP for headless operation | PCDP lists VGA devices only; the console is the L1 through SAL | Windows' headless console and its kernel debugger need a UART it can drive | established (PCDP builder); a usable IOC4 UART is unknown |
| a display for Setup and the desktop | none on the Altix 350's IO9; FireGL AGP on the Prism | a PCI VGA card behind the PIC, or the Prism | established for the IO9 contents |

### 3.3 The firmware route

The owner's principle is that the authentic route runs SGI's real firmware, rebuilt one-for-one where it is rebuilt, and changed only where behaviour stays identical. On SN2 it gives:

- **Working route: SGI's stock PROM plus an EFI table driver of ours.** The driver (proposed name `sintwo.efi`, alternative `sn2boot.efi`; the owner's pick) lives on the system partition and is loaded by SGI's boot manager through `Driver####` before any boot option. That is the EFI mechanism for exactly this job, so no flash is written and no reset is added. It does three things, each a declared divergence from SGI's tables, not a change to SGI's code:
  1. makes the DSDT exist before `ExitBootServices`, first by calling SGI's own SAL routines the way Linux does (`SET_OS_FEATURE_SET` 2 and 3, then `IOIF_INIT`), and only if that fails by publishing our own SSDT with `PNP0A03` root bridges for the PIC heads;
  2. installs an SMBIOS table (type 0, 1 and 4 at least) naming SGI and the product, from the PROM's own klconfig and serial-number SAL calls;
  3. adds a PCDP UART entry for an IOC4 port if section 5 shows Windows can drive it.
- **Final route, optional: the rebuilt SN PROM with those builders inside.** One firmware boots Linux and Windows through boot manager entries, as HP's Integrity firmware does. D-0031's two firmwares exist to change byte order and do not apply. A rebuild could use the Rust route of section 11, and SGI's PROM is about 6 MiB with a 2.5 MB EFI. It earns nothing Windows needs, and the owner chose the stock PROM (section 11), so this design does not plan it.

**Byte order does not apply.** The IA-64 processor runs little-endian unless `PSR.be` is set (Intel SDM rev 2.3 vol 2, held at `cpu/itanium/`; established), Windows and Linux both run that way, and SGI's SN2 PROM clears the PIC's `sys_end` bit (SAL_B `0xffab0d2c`, established as code). The latch work, the dual-order boot block, the lane-reading question and rule R's open points (ip35 design section 2.3) do not arise. The PIC's little-endian mode here is the configuration SGI shipped with SGI's own little-endian Linux on top, so rule R moves from an approximation to a software expectation for this machine. Its lane-level effects stay inferred.

## 4. HAL and buses

### 4.1 The IA-64 HAL model

On MIPS NT 4.0 the HAL owns the buses. On 5.2 `pci.sys` enumerates PCI and `acpi.sys` reads the namespace, and the HAL supplies translators, interrupt vectors, DMA adapters, port access and the processor-level services (software expectation from the 5.x driver model and the XP contract notes, [contract 02](../research/xp-hal-contract/contract-02-hal-exports.md) and [contract 07](../research/xp-hal-contract/contract-07-misc.md)). Those notes describe 32-bit XP and 5.2. The IA-64 kernel's processor block, control region, IRQL encoding (on IA-64 the IRQL is carried in `cr.tpr`), loader block extension (EFI system table, memory map, ACPI pointer) and HAL export list differ and are unknown here.

The IA-64 contract is new work. Its sources are the shipped IA-64 `hal.dll` and `ntoskrnl.exe` read as data (export and import tables, constants), the public Server 2003 SP1 DDK and WDK 7.1 IA-64 headers and libraries, and Microsoft's public symbols. Never the WRK or leaked source, whatever they may hold for IA-64. The quarantine of ruling 26 governs only the existing x86 notes.

### 4.2 Why the stock HAL cannot run SN2

| HAL job | Standard IA-64 platform (DIG64) | SN2 | Rating |
|---|---|---|---|
| Device interrupts | I/O SAPIC redirection entries, described in the MADT, GSIs from `_PRT` | the PIC stores a message into a SHub interrupt register (`SH_II_INT0` or `INT1`) of the target node, which the SHub turns into an interrupt message to a processor; the firmware allocates it through SAL `IOIF_INTERRUPT` (`0x0200004a`) | established: chips `devices/shub/interrupts.md`, Linux v5.3 `arch/ia64/sn/kernel/irq.c`; no I/O SAPIC: inferred from the MADT and Linux's SN2 interrupt code |
| IPIs | stores to the processor interrupt block named by the MADT | stores to the SHub's `ipi_int` register (`0x1_1000_0380`) with the target processor id | established: same sources |
| PCI DMA | bus address = physical address | PIC direct 64-bit addresses carry attribute bits (bit 55 swap among them); the 32-bit direct window exists only in PCI mode | established for the PIC registers (chips `devices/pic/README.md`); the attribute set Windows needs is inferred |
| I/O port space | the memory-mapped port space in the EFI map | SN2 Linux overrides every port accessor with its own translation through the PIC windows | established: Linux v5.3 SN2 machine vector |
| TLB shootdown | `ptc.g` | Linux on SHub 1 avoids it in places and uses the SHub's PTC registers (`ptc_deadlock.S`, the ProPack `dont-use-ptcga-for-shub1` patch) | established as Linux behaviour; what Windows' kernel does is unknown (risk 4) |

A stock HAL might reach kernel phase 1 on one processor with only processor-local timer interrupts. The first device interrupt, DMA transfer or port read fails. P3 measures how far it gets.

### 4.3 The `sintwo` HAL

One HAL for the SHub 1 machines, in Rust by the route of section 11: rustc's GCC backend for the code, Microsoft's WDK 7.1 IA-64 linker under Wine for the image. The held WDK 7.1 carries the x86-hosted IA-64 compiler, linker and import libraries, and they run under Wine (observed), so C stays possible for any part that needs it. What it owns:

- **Interrupts.** An interrupt translator that gives each PCI device a vector. Allocation goes through SGI's `IOIF_INTERRUPT` SAL call, as Linux does, so the firmware picks the SHub register and Crosstalk address. Programming the PIC directly with the `pic` crate's routing logic is the fallback if the SAL call needs PROM state Windows never builds. Vectors follow Linux's map: `0x3c` to `0xe6` for devices, `0xe9` for the L1 console (established, v5.3 `intr.h`).
- **IPIs** through `ipi_int`, with the processor id layout of chips `devices/shub/interrupts.md`.
- **DMA adapters** that translate physical addresses to PIC direct addresses, reading each head's PCI or PCI-X mode from widget status bit 33 (established for the PIC, ip35 design section 2.3).
- **Port and register access** through the PIC device windows. PCI configuration goes through SAL `PCI_CONFIG_READ`/`WRITE`, as DIG64 HALs do.
- **Clock and profile** on the processor's ITC and ITM, frequency from `SAL_FREQ_BASE` and `PAL_FREQ_RATIOS` (standard IA-64; established as SGI's SAL answer).
- **RTC, variables and restart** through EFI runtime services, which SGI implements with real code.
- **Machine checks** through the SAL calls SGI implements.
- **NUMA** from SGI's SRAT and SLIT, which Windows reads itself (software expectation for 5.2). Remote nodes, remote interrupts and NUMAlink routing come after one node works.

### 4.4 Buses and what reuses

| Part | SN2 role | What carries over from shoji |
|---|---|---|
| SHub 1 | node controller: memory, interrupts, IPIs, RTC, junk-bus UART to the L1 | nothing: the `bedrock` crate is a different chip. New C register headers come from chips `generated/c-clean/shub.h` (D-0035) |
| NUMAlink 4, routers | multi-module machines | nothing; the PROM programs the routers before the OS |
| PIC | PCI-X bridge, two heads, behind XIO widget 0x0f | `crates/pic`'s register map, device windows, interrupt routing and direct DMA window, as the specification and host tests a C port is checked against. Its little-endian head bring-up is not needed: SGI's PROM does it |
| TIO, TIOCA, TIOCE, TIOCP | Prism AGP and Altix 4700 I/O | nothing; chips has partial pages only |
| IOC4 | UARTs, IDE (ATAPI DVD), clock on IO9 and IO10 | `crates/ioc4`'s UART offsets and byte-lane rule |
| ISP12160 | IO9 SCSI | nothing first: the IA-64 media carry `ql12160.sys`; `crates/qlogic-isp` and `drivers/ql12160` if that driver fails behind the PIC |
| BCM5701 | Ethernet | chips `devices/bcm5701` |

## 5. Drivers

| Device | Machines | Shipped IA-64 Windows driver | Plan | Rating |
|---|---|---|---|---|
| QLogic ISP12160 (IO9) | Altix 350, 3000 IX-brick | in-box `ql12160.sys`, "QLogic QLA12160, 64 bit PCI DUAL 160M SCSI HBA", on the XP 2002, Server 2003 RTM and SP1 IA-64 media | the stock driver first; our miniport only if it fails behind the PIC | established that it ships (each CD's `txtsetup.sif`); that it works on SN2 unknown |
| Vitesse VSC7174 SATA (IO10, Prism base I/O) | later Altix 350, Prism | none known; no chips page | later | unknown |
| IOC4 IDE (DVD-ROM) | all IO9 and IO10 machines | none (SGI part) | later; the ISP12160 carries the CD on QEMU | established that only SGI and Linux drivers exist |
| IOC4 UARTs | all | stock `serial.sys` and `kdcom.dll` expect a 16550 at plain offsets; the IOC4's lanes from a little-endian host are xor 3 unless the PIC's per-window swap is used | settle the lanes, then either the stock drivers with a swapped window or a small port driver | inferred |
| Broadcom BCM5701 | IO9 Ethernet (inferred), option card on QEMU | Broadcom shipped NetXtreme drivers widely; an IA-64 Windows build is unknown | read the IA-64 CD and Broadcom's archives first | unknown |
| OHCI USB | Prism daughter card; QEMU models none | stock `usbohci.sys` on 5.2 | later | software expectation |
| VGA (PCI card in a PIC slot) | Altix 350, our addition | stock `vga.sys` and boot video through the HAL's port translation | first display | inferred; the owner chose a PCI VGA card first (section 11) |
| ATI FireGL X2-256t, X3-256 (AGP behind TIOCA) | Prism | none known for IA-64 Windows. A third party published an open-source XPDM ATI driver for IA-64 Windows (`syunnPC/qemu-system-ia64-ati-xpdm`, deprecated, licence unread) | after TIOCA has a model | unknown |

## 6. Emulation

### 6.1 What exists

- **QEMU `altix350`** on `sgi-origami`: one IP57 node, SHub 1, one or two Madison processors, exactly 2 GiB, the IO9 with the PIC under its SHub profile, the IOC4 at head 0 device 1 and the ISP12160 at device 3, an optional BCM5701, the L1 on the first serial port, an 8 MiB PROM flash that can persist ([manual page](https://forge.example/owner/qemu/src/branch/sgi-origami/docs/system/ia64/altix350.rst)). The unmodified SAL 5.04 PROM reaches `Shell>`. ELILO boots SLES 9 SP3 with ProPack 4 SP3, RHEL 5.11 and Debian 7 to a root login and a ping at `-smp 1` and `-smp 2` (observed, Launcher `docs/NOW.md`, boot logs of 2026-11-19 to 2026-11-21). `tools/launcher run prom --machine altix350` stops at the EFI shell.
- **The CPU** is imported from `syunnPC/qemu-system-ia64` at `cf190a5b` (`target/ia64/README.rst`). The donor's own README shows screenshots captioned Windows Server 2008 R2, Longhorn build 4051 and Whistler Advanced Server 64-bit on its synthetic HP-style machines with its own firmware. That is a third-party report of the instruction set running IA-64 Windows kernels, not ours and not on SN2 (observed by a third party, unverified).
- **iris** has no IA-64 machine. It is not part of this port.

### 6.2 What is missing to boot Windows

| Missing | Needed for | Rating |
|---|---|---|
| IA-32 execution (the target checkstops on `br.ia` outside the PAL service and on `rfi` to IA-32) | 32-bit programs under WOW64 if the release uses hardware IA-32; Server 2003 SP1 and later run them through the IA-32 Execution Layer in software (inferred). The kernel and Setup's native parts need none | established for the model |
| PAL-based INIT, MCA and PMI delivery (checkstops) | Windows' machine-check paths; a clean boot does not take them | established for the model |
| The SHub PTC purge registers (refused) | only if Windows or our HAL uses them | established for the model |
| A display: a PCI VGA device accepted in an empty PIC slot, and SGI's BIOS emulator running its option ROM | Setup's screens and the desktop on the Altix 350 | unknown; a QEMU change if the machine refuses the card |
| Any USB controller | input on the Prism; the Altix 350's IO9 has IOC4 PS/2 ports (007-4520-006 p.18) that no Windows driver drives | established absent |
| Timer rate: guest time runs slow without `-icount`; the ITC, `PAL_FREQ_RATIOS`, `SAL_FREQ_BASE` and the SHub clock do not yet agree | Windows' clock calibration and timeouts | established as listed in the manual page |
| TIO, TIOCA, SHub 2, NUMAlink 4 routers | the Prism, the 4700 and multi-module machines | established absent |

The model is a test bench, not the hardware specification. Where Windows and the model disagree, the chips pages decide.

## 7. The first proofs and the order of work

Each step names what it measures. A step's check joins `tools/bootcheck` when it first passes.

| # | Proof | Measured by | Needs |
|---|---|---|---|
| P0 | Media and toolchain: the owner's Windows Server 2003 SP2 IA-64 CD held outside the repository (D-0014); its `txtsetup.sif` and `hal.inf` read for the HAL list and the in-box SCSI, network and display drivers; the IA-64 compiler found in the held WDK 7.1 or Server 2003 SP1 DDK and a do-nothing IA-64 PE built under Wine; an IA-64 GCC with gnu-efi building an EFI application | `tools/build check` builds both images and checks their PE machine type (`0x200`); a short note lists the HALs and drivers on the CD | done 2026-11-28 except the SP2 slipstream: media held, the HAL and SCSI lists read, the WDK's IA-64 tools run under Wine, and `tools/build ia64-efi` and `ia64-drv` build and check IA-64 images, outside `check` because the IA-64 image takes about 30 minutes to build ([study](../research/ia64-rust-toolchain.md)) |
| P1 | Our table dump at SGI's EFI shell on QEMU `altix350`: a small EFI application prints every configuration table and the bytes of the DSDT, with and without `NoACPIIO` | the dump matches chips' `os-handoff-tables.md` field by field, and says whether a DSDT exists at EFI time | P0 |
| P2 | `setupldr.efi` from the CD on the ISP12160 CD-ROM (target 2), started at the shell | its first text on the serial console through EFI's console | P0, the CD |
| P3 | The kernel starting under Microsoft's own HAL, one processor | the bugcheck code and parameters, read at `KeBugCheckEx` through QEMU's gdb stub (no display needed) | P2 |
| P4 | `sintwo.efi` loaded through `Driver####`: DSDT present, SMBIOS installed | P1's dump shows the new tables; P3's stop code moves past ACPI | P1 |
| P5 | The `sintwo` HAL, slice 1: one processor, interrupts through `IOIF_INTERRUPT`, DMA through the PIC, ports through PIC windows | text-mode Setup reads the disk: Setup's partition screen over the headless console, or on VGA with P6 | P3, P4, the IA-64 contract notes |
| P6 | A display: a PCI VGA device in an empty PIC slot | the HAL's boot screen hashed by `tools/bootcheck` | QEMU change if needed |
| P7 | Setup to completion and a logged-in desktop | System Properties and winmsd showing SGI and Altix 350 (the shoji acceptance) | the SCSI driver, P5, P6 |
| P8 | Two processors | both in Task Manager; a 64-boot loop without hangs | IPIs, the `ptc.g` question |
| P9 | Network | BCM5701 ping both ways | a driver |
| P10 | Prism, then multi-node | each its own machine, after QEMU models TIO, TIOCA and NUMAlink 4 routers | QEMU and chips work |

P1 to P3 need only the stock PROM, the CD and the landed QEMU model.

Paused 2026-11-28: next is tracing the loader's allocator calls between its two `LocateHandle` calls ([notebook](../notebooks/sintwo.md#2026-11-28-paused-before-the-second-locatehandle-was-explained)).

Status, 2026-11-28 ([notebook](../notebooks/sintwo.md#2026-11-28-the-tables-sgis-firmware-publishes-and-server-2003s-loader-at-the-efi-shell)):

- **P1 done**, with `tools/build ia64-tables` (outside `check`, like the other IA-64 steps). A DSDT exists at EFI time as a header-only table whose AML sits behind it, with and without `NoACPIIO`; the MADT holds one local SAPIC per CPU and nothing else. Not yet run: a second CPU, or a machine with a VGA card (which adds the PCDP table).
- **P2 passes only with a shim, and stops at the loader's own error.** Left alone, `setupldr.efi` from the Server 2003 SP1 and RTM CDs
  prints nothing and never returns: SGI's firmware handler for the timer interrupt reads its per-CPU tables through the loader's
  translation and faults inside itself forever. It is not the loader's translation register, key register or purge writes, and the
  model matches the SDM (`psr.dt` is unchanged on interruption). `sintwo.efi` (`tools/build ia64-sintwo`), run at the EFI shell before the
  loader, masks the timer and makes the `SAL_SET_OS_FEATURE_SET` call that unhides the DSDT and SSDTs. With it the loader prints
  `BlGetDriveId: BlGetEfiProtocolHandles failed` and the PROM enters its POD on an unaligned reference, in two of two runs. Cause of that
  failure not found. The firmware-version check it carries (an SMBIOS BIOS version compare, skipped without an SMBIOS table) has not run.
  See [the notebook](../notebooks/sintwo.md#2026-11-28-the-loop-is-sgis-timer-interrupt-handler-and-a-shim-gets-setupldr-past-it).
- **P3 not reached**, so no stop code. It waits on the loader's `BlGetDriveId` failure. `sintwo.efi` is an application for now: the
  `Driver####` packaging and the SMBIOS and PCDP tables of P4 are not built, and masking the timer stops EFI timer events, which a
  real driver should replace by handling the interrupt itself.

## 8. What reuses and what is new, against the SN1 MIPS port

| | Reused from the IP35 (SN1) port | New for SN2 |
|---|---|---|
| CPU | nothing: `mips-cpu` is MIPS | IA-64 PAL and SAL use, IRQL through `cr.tpr`, RSE and unwind data in our C |
| Byte order | nothing is needed | none |
| Firmware | the principle: real SGI firmware, our additions declared | an EFI driver instead of a chain loader and the ARC library; no flash writes, no latch, no two firmwares |
| Node | nothing: Bedrock and SHub differ | SHub 1 headers from chips, SHub IPIs and interrupt registers |
| PIC | `crates/pic` logic and tests as the specification; ip35 section 4.9's windows and routing | a C port; SGI's PROM already does bring-up and little-endian mode |
| IOC4 | `crates/ioc4` UART layout and byte lanes | its use under 5.2's serial and debugger drivers |
| SCSI | `qlogic-isp` and `ql12160.sys` as fallback | Microsoft's in-box IA-64 `ql12160.sys` first |
| OS contract | the XP and 5.2 notes' structure and the parts that are not processor-specific (dispatch-table shapes, Setup and driver model), to be checked against IA-64 binaries | the IA-64 5.2 kernel-HAL contract |
| Toolchain | Wine, the held Microsoft kits, Rust | GCC and libgccjit for IA-64 with rustc's GCC backend, gnu-efi's start-up files, `elf2coff-ia64.py` and the WDK's IA-64 linker |
| Install | D-0014's media policy and unattended Setup | GPT disks, a system partition, `Boot####` entries instead of ARC variables |
| Checks | `tools/bootcheck` | an IA-64 QEMU launch, gdb-read stop codes |

The Visual Workstation is the better model of the 5.x side and the poorer one of the firmware side. `vixnt` writes its own OS loader because SGI's PROM there is not a PC BIOS. SGI's SN2 firmware is the EFI that IA-64 Windows expects, so this port writes no loader.

## 9. Risks and unknowns

1. **Windows may need more than tables.** acpi.sys may stop on the FADT's RAM-backed PM blocks, the SCI vector without an I/O SAPIC, or a local SAPIC address of 0 before our HAL runs. P3 and P4 show it. A Windows-only table set is the remedy, in the same EFI driver.
2. **The in-box `ql12160.sys` may not work behind the PIC** (DMA attributes, interrupts through our HAL). Then P7 waits on our miniport.
3. **The IA-64 contract from binaries alone may not be enough** for interrupt, machine-check and processor-start details. Microsoft's public IA-64 symbols and DDK headers are the next source.
4. **`ptc.g` on SHub 1.** Linux avoids it in places. If Windows' kernel issues it unconditionally, two-processor runs may deadlock on hardware; the model may not show it.
5. **The IOC4 UART** may not be drivable by stock drivers, leaving no headless console and no debugger port.
6. **Media and rights.** The IA-64 CDs are on archive.org; using them follows D-0014 (the owner's own media), and SGI's PROM image rights are unknown as for every held SN2 image.
7. **GCC's IA-64 port** is live on GCC master (2026-11-28) with one volunteer maintainer and was argued over again for GCC 16. The IA-64 image pins one `rust-lang/gcc` commit.
8. **Server 2003 SP1's `setupldr.efi` enforces minimum PAL and firmware versions.** Its firmware-version check reads the SMBIOS BIOS version and is skipped without an SMBIOS table; `sintwo.efi`'s SMBIOS table must then carry a high enough version (103 to be safe). The loader never reached the check in P2 (it stops in a firmware TLB loop first), and the RTM loader behaves the same, so RTM is not a fallback for this.
9. **The loader's translation register rewrite** may collide with the PROM's own mappings (P2). If it is the PROM's, a different loader route or a PROM change is needed.

## 10. Questions for the owner

The first draft's questions on the Windows release and media, the HAL's language, the firmware route, the EFI driver's tables, the Altix 350's display, interrupt allocation and the order of machines were answered on 2026-11-27 ([section 11](#11-owner-decisions-of-2026-11-27-and-the-rust-route)). Open:

1. Names: the port (`sintwo`), its directory and the HAL file. The EFI driver is `sintwo.efi` (section 11).

## 11. Owner decisions of 2026-11-27 and the Rust route

The owner decided, on 2026-11-27:

- **Windows Server 2003 SP2 for Itanium-based systems first**, from IA-64 media acquired from archive.org under D-0014. The software mirror already holds the Server 2003 SP1 Enterprise and Datacenter DVDs, the RTM retail and evaluation CDs, the SP2 IA-64 CD, XP 64-Bit Edition 2002 and Version 2003, and Server 2008 and 2008 R2 with their service packs, all from archive.org; nothing needed fetching. [The toolchain study](../research/ia64-rust-toolchain.md#which-ia-64-windows-to-run) ranks them for SN2.
- **SGI's stock PROM plus our EFI table driver**, which may add an SMBIOS naming SGI, a serial console entry in the PCDP and a DSDT supplement. The owner named the driver `sintwo.efi`.
- **A PCI VGA card first** on the Altix 350, with the Prism's ATI graphics as the goal.
- **Interrupts allocated through SGI's firmware call** (`IOIF_INTERRUPT`), as Linux does.
- **The Prism after the Altix 350, then every Altix**, the 4700 included.
- **Rust over C** for the HAL, the EFI driver and the drivers.
- **rustc gets a real `ia64` architecture.** The IA-64 image builds rustc from the nightly's source with our patches ([the study](../research/ia64-rust-toolchain.md#rustcs-ia64-architecture)), and the target spec says `ia64`. Offering the patches upstream is still open.
- **Microsoft's WDK 7.1 IA-64 linker under Wine is the permanent linker**, as LINK32 is on MIPS. We do not write a PE writer around GNU `ld`.
- **Pre-release IA-64 Windows builds** (Whistler, XP 64-Bit RC, Longhorn and the Longhorn Server betas) are acquired into the Library too. They are not public releases, so they stay out of the repository as the held media do (D-0014).
- **The first proofs P1 to P3 start now** (section 7). P0 is done except the SP2 slipstream.

The Rust route, from [the toolchain study](../research/ia64-rust-toolchain.md):

| Image | Route | State |
|---|---|---|
| EFI application or driver (`sintwo.efi`) | rustc with rustc_codegen_gcc on a libgccjit for `ia64-linux-gnu`, linked with gnu-efi's IA-64 start-up files by GNU `ld`, converted by `objcopy -O efi-app-ia64` | observed: `tools/build ia64-efi`'s `hello.efi` prints at SGI's EFI shell on QEMU `altix350` |
| HAL and drivers | the same compiler; `ld -r`, then `elf2coff-ia64.py` to Microsoft IA-64 COFF, linked by the WDK 7.1's IA-64 `LINK` under Wine against its IA-64 `ntoskrnl.lib` and `hal.lib` | observed: `tools/build ia64-drv`'s `hello.sys` links and passes the image check; not yet loaded by Windows |

Gaps before the HAL is written, each bounded: the converter drops unwind data, so the images have no `.pdata` yet; EFI code needs GCC's `-mfixed-range=f32-f127`, which the backend cannot pass yet; and IA-64 assembly (PAL and SAL calls, control registers) goes in `.S` files, not `asm!`.

## Sources and exposure

- Chips at `92a0517c`: `platforms/sn2/{README,altix-350,altix-350-base-io,altix-3000,altix-3700-bx2,prism,prism-deskside,graphics-attachment,boot-path,klconfig}.md`, `software/firmware/snprom/{efi,os-handoff-tables,efi-boot}.md`, `software/sal/{README,runtime-services,sn2-runtime}.md`, `devices/{shub,pic,ioc4,isp12160,bcm5701,tioca}/`, `references/sgi-codenames.md` (`cadf4a72`).
- QEMU `sgi-origami` `26d07c743ec`: `docs/system/ia64/altix350.rst`, `docs/system/ia64/shub.rst`, `target/ia64/README.rst`. Launcher `1021a44fc9e`: `docs/NOW.md` (Altix 350 section), `docs/plans/ia64-sgi-family.md`.
- Library: Intel Itanium SDM rev 2.3 and SAL specification 3.4 (`cpu/itanium/`), EFI 1.10 (`standards/efi/`), ACPI 2.0 (`standards/acpi/`), DIG64 2.2 and PCDP 2.0 (`standards/dig64/`). Added for this design: the two HP Integrity Windows guides and the two Microsoft pages under `windows-ia64/`.
- Web, public: Wikipedia articles "Windows XP 64-Bit Edition", "Windows Server 2003", "IA-64", "SGI Altix"; The Register 2011-02-03 on Windows on Altix UV; the `syunnPC/qemu-system-ia64` README at `e9acca32`; Rust's platform support list and LLVM's target list on 2026-11-27 (no IA-64); press on GCC's IA-64 port.
- Exposure: no IRIX source, leaked Windows source or WRK was opened. One web-search summary quoted a site derived from leaked Windows Server 2003 source naming an IA-64 HAL directory; the page was not opened and nothing from it is used. Two Library result lists showed IRIX-source file paths; none was opened. The Library's mail service was down, so no list archives were searched.
