# Architecture

How shoji gets Windows NT 4.0 for MIPS to boot on SGI machines, in one place. This page maps the pieces and says which design owns each detail. It repeats none of them. The plan, status and decisions are in [plans/program.md](plans/program.md); the rulings are in [decisions/](decisions/README.md).

Ratings follow the designs: established (a published specification says so), observed (a shipped binary, capture or run shows it), software expectation, inferred, approximation, unknown. Every "observed" below is a result on an emulator. Nothing has run on real hardware.

## 1. Goal

NT 4.0 (Service Pack 1, build 1381, the last MIPS release) reaches a logged-in desktop on SGI machines it never shipped for, and the route there is as close to the real machine as we can make it:

- real SGI PROMs, with chain loaders, and a real hardware mechanism for every byte-order flip, with no emulator property on the product route;
- PROM rebuilds in Rust that behave 1:1 with SGI's own, built big-endian for IRIX and little-endian for NT, with the ARC services linked in as a library;
- **Alpha-style firmware, the target on every machine whose PROM can be reflashed in place** (the Origins and the IP35 family): two firmwares in one flash, as a DEC Alpha has SRM and AlphaBIOS. A small start-up block runs in either byte order. The big-endian firmware is our rebuilt PROM built big-endian (SGI's stock PROM until the rebuild is complete). The little-endian firmware is the same PROM built little-endian with the ARC library linked in: every SGI feature, with NT as one more thing it boots, and the "powered" badge on that side only. The stored byte-order setting picks which one runs after a cold reset. The chain-load shim is the installer, run once from disk. SGI's prompt takes `boot ... nt` and the little-endian PROM has a command back, each flipping the setting and resetting once; ordinary boots never write flash ([D-0031](decisions/D-0031-two-firmwares-alpha-style.md) as amended on 2026-11-27, [D-0032](decisions/D-0032-flash-erase-safety.md) for the erase risk). Both builds fit the Origin 200 and 2000 only if stored compressed and only by estimate, with no second base I/O monitor ([ip27-compressed-prom](designs/ip27-compressed-prom.md)). The IP35 family probably needs both compressed too. The Indy and O2 are unchanged: a socketed chip and a CPU module, one image holding two builds. Until a machine's rebuild is complete its working route is the stock PROM, a chain loader and the ARC stage;
- the best boot experience: one reset only when the OS changes, the decision in the first instructions, and a period "powered" badge on the rebuilt PROM's screen ([authentic-firmware section 12](designs/authentic-firmware.md#12-boot-experience), [D-0027](decisions/D-0027-boot-badge-variant-7.md)).

The proof for a machine is a logged-in desktop with System Properties and winmsd showing the SGI system details ([AGENTS.md](../AGENTS.md)). Work starts on emulators: QEMU's `sgi-origami` branch and iris. They are test benches, not specifications ([D-0016](decisions/D-0016-driver-sources-ruling-24.md)).

## 2. The layers

```mermaid
flowchart TB
  subgraph fw["Firmware"]
    direction LR
    P1["stock SGI PROM"] --> P2["chain loader<br/>and flash boot block"]
    P3["rebuilt PROM in Rust<br/>little-endian build"] --> P4["ARC library<br/>(the ARC stage until then)"]
    P2 --> P4
  end
  subgraph os["NT 4.0"]
    direction LR
    L1["osloader and setupldr<br/>Microsoft, unedited"] --> K["ntoskrnl, win32k<br/>Microsoft, unedited"]
    K --> H["machine HAL<br/>ours"]
    K --> D["drivers<br/>stock and ours"]
  end
  subgraph lib["Shared code, tested on the host"]
    direction LR
    C["chip crates"] --> HC["hal-common, mips-cpu,<br/>hal-display, mmio"]
  end
  P4 --> L1
  H --> C
  D --> C
```

| Layer | What it is | Owning design or README |
|---|---|---|
| Stock SGI PROM | SGI's own firmware, big-endian, doing its own hardware set-up and menu. It is the big-endian firmware until our rebuild is complete, and stays in the boot chain on the Indy and the Origins until then | [authentic-firmware](designs/authentic-firmware.md) |
| Chain loader and flash boot block | On the Origins, a big-endian shim the stock PROM boots from a volume header as it boots `sash`. It is the installer of the two-firmware flash: it writes a dual-order boot block and the little-endian firmware into free PROM flash (today the ARC stage, in the target the rebuilt little-endian PROM), and later clears bit 15 of the mode word at `+0x64` to switch to NT. On the Indy the equivalent is the 25-word hook on a modified PROM chip plus a big-endian stub | [chain-load](designs/chain-load.md), [authentic-firmware section 1.2](designs/authentic-firmware.md), [indy-firmware-handoff](designs/indy-firmware-handoff.md) |
| Rebuilt PROMs | SGI's PROM behaviour rebuilt function by function in Rust, shipped binary then a spec in our words then Rust, compared with the stock run by device-request traces. The final route on every machine: built big-endian (identical to stock) and built little-endian with the ARC library linked in, which boots NT beside everything SGI's PROM does. The O2's little-endian build is its route today. The IP27 CPU PROM matches stock to its last console line, the IP35 PROM is a scaffold, the Octane's slice 1 is complete, the Indy's slice 1 is started and the Indigo's is not | [prom-rust-pipeline](designs/prom-rust-pipeline.md), [prom-rebuilds](plans/prom-rebuilds.md), [prom notebook](notebooks/prom.md) |
| The ARC library | The ARC interface NT's `osloader`, `setupldr` and `arcinst` call (19 vector entries), a byte-granular disk layer with MBR, FAT and ISO 9660, an ARC 1.2 configuration tree and memory list, the environment store, and the ECOFF loader. One library (`crates/arcfw`, renamed from `ntarc`), linked into each little-endian rebuilt PROM and into the bring-up tool. The Visual Workstation loader takes its disk readers and the Indy and Origin HALs its environment store | [authentic-firmware section 4](designs/authentic-firmware.md#4-the-arc-library-and-the-bring-up-tool), [devarc README](../devarc/README.md), [arcs-vs-nt-arc](research/arcs-vs-nt-arc.md) |
| Bring-up tool (`devarc`) | The per-machine front-ends over the ARC library, run at the reset vector with an emulator property, behind the chain loader or behind the Indy's stub, with a RAM-disk mode for the O2, Origin and Indy boards. Kept for bring-up on new machines and for diagnosis, never a route. The desktop checks, their QEMU launcher and the CI build depend on it | [authentic-firmware section 4](designs/authentic-firmware.md#4-the-arc-library-and-the-bring-up-tool), [devarc README](../devarc/README.md), [D-0002](decisions/D-0002-emulator-first-and-devarc.md) |
| Two firmwares in one flash | The Origins and IP35 family: the start-up block, the big-endian PROM and the same PROM built little-endian with the ARC library, the choice made by the mode word. The Origin 200 and 2000 store both compressed. The Indy and O2 keep one image holding two builds | [authentic-firmware section 11](designs/authentic-firmware.md#11-two-firmwares-in-one-flash), [ip27-compressed-prom](designs/ip27-compressed-prom.md), [D-0031](decisions/D-0031-two-firmwares-alpha-style.md), [D-0021](decisions/D-0021-one-image-dual-boot.md) for the Indy and O2 |
| HALs | One per board: `ip32` (O2, windo2), `ip22` (Indy and Indigo2, windy), `ip27` (Origin 200, 2000, Onyx2, origint), `ip35`, `ip30`; `windigo` (Indigo) and `sherpa` (Everest) are designs. Each names its chips, maps interrupt lines to IRQLs, picks the clock, reads the firmware's platform block and implements restart. No HAL patches NT code | [windo2](designs/windo2-nt-platform.md), [windy](designs/windy-nt-platform.md), [origint](designs/origint-nt-platform.md), [ip35](designs/ip35-nt-platform.md), [octane](designs/octane-nt-platform.md), [windigo](designs/windigo-nt-platform.md) |
| Boot display | The HAL's blue text screen over a per-head trait: `Newport`, the generic linear 32-bit head (RAD4), and the GBE's tiles | [hal-boot-display](designs/hal-boot-display.md) |
| Drivers | One `.sys` per chip family, named for the device. Stock Microsoft drivers stay where they work | section 5 below; [drivers README](../drivers/README.md) |
| Chip crates | Pure register logic over a backend trait with a recording backend, so each chip is tested on the host | [root README](../README.md#layout) |
| Tools | `tools/build`, `tools/bootcheck`, `tools/compare`, `tools/pack`, `tools/ntdisk`, `tools/ntsetup`, `tools/status-site` (section 8) | [running.md](running.md) |

The chip crates are `mc`, `ioc2`, `hpc3`, `wd33c93`, `seeq8003`, `newport`, `hal2` (audio), `ds1386`, `eeprom` (Indy and Indigo2); `crime`, `mace`, `mace-eth`, `mace-audio`, `gbe` (O2); `hub`, `bridge`, `xbow`, `ioc3`, `ioc3-eth`, `m48t35`, `rad4` (Origin); `bedrock` (IP35); `heart`, `ds1687` (Octane); `usb`, `usbhid`, `ohci`, `ps2`. The register layer is `mmio`; the R4000-class and R10000 CPU code is `mips-cpu`. `tools/lint-mmio` fails a HAL that issues raw MMIO.

## 3. How one boot flows

The owner's order of 2026-11-26 ([D-0020](decisions/D-0020-firmware-order-ruling-27.md), replan ruling 27) is that every route uses a real hardware mechanism and no byte-order flip is an emulator property. Each machine has three chains, and each diagram shows them:

- **Bring-up tool.** The ARC stage runs at the reset vector in place of the PROM, and an emulator property makes the CPU little-endian. It proved the layer and every HAL and keeps the desktop checks green. It stays as the bring-up and diagnostics tool; it is not a route.
- **Working route.** The stock PROM and a chain loader, or a little-endian module and our rebuilt PROM, depending on the machine. It stays each machine's route until its rebuild is complete. The design is [chain-load](designs/chain-load.md).
- **Final route.** The rebuilt PROM built big-endian and little-endian with the ARC library linked in. On the reflashable machines the two builds are two firmwares in one flash. On the Indy and O2 they are one image.

In every chain NT's loaders and kernel are Microsoft's unedited files and the machine's HAL replaces the stock one ([setup-media-and-disks](designs/setup-media-and-disks.md)). After the ARC library or the ARC stage, `osloader.exe` reads the boot variables and the `SYSTEM` hive, loads `ntoskrnl.exe`, our HAL and the boot-start drivers, and the kernel runs to Win32 start-up and logon.

### 3.1 Indy (IP24) and Indigo2 (IP22)

```mermaid
flowchart TB
  subgraph primary["Working route, built, on iris"]
    direction LR
    a1["stock IP24 PROM on a modified chip<br/>25-word hook, iris loads the chip image"] --> a2["big-endian stub<br/>from the volume-header disk"]
    a2 --> a3["PROM flip routine<br/>EEROM word 0, WR_ST"]
    a3 --> a4["hook sends the little-endian<br/>restart to devarc ip22"]
    a4 --> a5["osloader from the NT disk<br/>WD33C93A, MBR, FAT"]
    a5 --> a6["windy.dll, wd33c93,<br/>newport, i8042prt"]
  end
  subgraph later["Final route, not started"]
    direction LR
    b1["rebuilt IP24 PROM<br/>neutral entry, EEROM is the latch"] --> b2{"OSBOOT<br/>live view of the EEROM bit"}
    b2 -->|irix| b3["big-endian build<br/>SGI-identical"]
    b2 -->|nt| b4["little-endian build<br/>with the ARC layer"]
  end
```

The Indy has no separate bring-up path: its working route is the one that runs. It needs two disks (a volume-header disk at SCSI 1, NT's MBR disk at SCSI 2). It is the one machine with a real software route to little-endian, the CPU-board EEPROM and the MC's `WR_ST`. The stock PROM tests Config bit 15 first and flips back, so the hook stays until a rebuilt PROM replaces the chip image. The modified chip is a socketed part swap, which ruling 11 as amended allows ([D-0010](decisions/D-0010-no-hardware-modification-amended.md)). Only iris runs it; QEMU has no Indy. Details: [windy section 7](designs/windy-nt-platform.md), [indy-firmware-handoff](designs/indy-firmware-handoff.md), [authentic-firmware 1.2, 3.1 and 11.2.1](designs/authentic-firmware.md).

### 3.2 O2 (IP32)

```mermaid
flowchart TB
  subgraph proving["Bring-up tool, today"]
    direction LR
    a1["CPU big-endian=off"] --> a2["devarc o2 as the whole flash image<br/>at the reset vector"]
    a2 --> a3["osloader from disk<br/>AIC-7880, MBR, FAT"]
    a3 --> a4["windo2.dll, gbe, macekbd,<br/>aic78xx, macenet"]
  end
  subgraph primary["Working route, built on the R5000"]
    direction LR
    b1["module whose mode PROM says little-endian<br/>QEMU models it with big-endian=off"] --> b2["our little-endian PROM rebuild 4.18<br/>menu, Start System"]
    b2 --> b3["arcfw o2prom segment<br/>inside the PROM image"]
    b3 --> b4["osloader, windo2.dll"]
  end
  subgraph later["Final route, not built"]
    direction LR
    c1["sdz-mods emulator with two profiles<br/>serial link from setenv"] --> c2["CRIME latches the order"]
    c2 --> c3["dual-boot image<br/>both builds, neutral entry"]
  end
```

The stock big-endian PROM cannot run on a little-endian CPU, so the O2's working route is a little-endian module and our rebuilt PROM with the layer inside (`o2-prom-desktop`, R5000 module, the primary check; `o2-r10000-prom-desktop` on the R10000). The rebuild is 91 of 91 modules Rust (the 91st, a dead copy of the platform file, is not in the image and is checked under Unicorn only) and equal to stock to the first `Option?` on the R10000 offering. The latch is a serial mode ROM that software cannot rewrite, so changing order means changing the module (a socketed or plug-in part, [D-0010](decisions/D-0010-no-hardware-modification-amended.md)), and `setenv` asks the sdz-mods emulator to switch ([D-0024](decisions/D-0024-sdz-mods-leveraged.md)). Details: [windo2](designs/windo2-nt-platform.md), [o2-little-endian](designs/o2-little-endian.md), [authentic-firmware 3.2, 11.2.2 and 11.8](designs/authentic-firmware.md).

### 3.3 Origin 200 and Origin 2000 (IP27)

```mermaid
flowchart TB
  subgraph proving["Bring-up tool, today, on QEMU sgi-origami"]
    direction LR
    a1["x-cpu-byte-order little<br/>before the first instruction"] --> a2["devarc ip27 as the flash image<br/>Bridge, PCI probe, ISP1040"]
    a2 --> a3["osloader from disk<br/>ISP1040, MBR, FAT"]
    a3 --> a4["origint.dll, ql10wnt,<br/>rad4, ioc3kbd, ioc3net"]
  end
  subgraph primary["Working route: chain loader, runs on QEMU"]
    direction LR
    b1["stock IP27 PROM<br/>its own set-up and menu"] --> b2["big-endian shim<br/>from a volume header, as sash"]
    b2 --> b3["shim writes a dual-order boot block<br/>and our entry to flash, clears bit 15 at +0x64"]
    b3 --> b4["cold reset, Hub 0x81<br/>node replays the word: inferred, QEMU an earlier change"]
    b4 --> b5["our little-endian entry<br/>devarc front-end, then the layer"]
    b5 --> b6["osloader, origint.dll"]
  end
  subgraph later["Final route"]
    direction LR
    c1["rebuilt IP27 CPU PROM<br/>identical to its last console line"] --> c2["both builds compressed: start-up block,<br/>big-endian PROM, little-endian PROM<br/>with the ARC library"]
  end
```

Setting bit 15 again and resetting returns to IRIX, an erase of the sector with the reset code. The shim does what SGI's flash tools do, so the flash write is software and only the replay is inferred. In the target the shim runs once as the installer and each firmware has a switch ([D-0031](decisions/D-0031-two-firmwares-alpha-style.md)); the Origin 200 and 2000 wait for the compressed PROM because their flash has 8,752 free bytes. A one-node machine cannot use SGI's own flash writers (they refuse the local node, unverified), which is why the shim carries its own routine. The rebuilt CPU PROM matches stock through slice 5 and to the last CPU PROM console line in slice 6, with 30 of the executed routines still SGI's instructions in assembly. Details: [chain-load](designs/chain-load.md), [origint](designs/origint-nt-platform.md) (two-node boot, wired entries, the PCI carrier), [authentic-firmware 1.2, 3.3 and 11.2.3](designs/authentic-firmware.md), [ip27-compressed-prom](designs/ip27-compressed-prom.md), [prom-rebuilds](plans/prom-rebuilds.md).

### 3.4 Origin 300, Origin 350, Fuel and Tezro (IP35 family)

```mermaid
flowchart TB
  subgraph proving["Bring-up tool, Origin 300 on QEMU"]
    direction LR
    a1["x-cpu-byte-order little"] --> a2["devarc ip35<br/>writes the Bedrock memory config"]
    a2 --> a3["osloader from an ISP1040<br/>in head E"]
    a3 --> a4["ip35 HAL, ql10wnt, VGA fixture,<br/>Cad Duo ioc3kbd or usbohci"]
  end
  subgraph primary["Working route: as the Origin, built for the Origin 300"]
    direction LR
    b1["stock IP35 PROM"] --> b2["shim: dual-order boot block,<br/>clear bit 15 at +0x64, cold reset"]
    b2 --> b3["our entry, ntarc, osloader,<br/>ip35 HAL"]
  end
  subgraph later["Final route"]
    direction LR
    c1["rebuilt IP35 CPU PROM 6.210<br/>155 functions so far"] --> c2["both builds, as the Origin"]
  end
```

Only the Origin 300 is built. `setmodebits` refuses the local node and the Fuel's board class, so the shim needs its own flash routine and the Fuel may not follow. QEMU overwrites bytes `0x60` to `0xaf` of the image with its own configuration record, so the stage sits in `.text` and not at the reset vector. The PIC machines (Origin 350, Onyx 350, Tezro) are designed and emulator-only until their little-endian behaviour is shown. Details: [ip35 design](designs/ip35-nt-platform.md), [ip35 notebook](notebooks/ip35.md), [nt4-usb](designs/nt4-usb.md).

### 3.5 Octane and Octane2 (IP30)

```mermaid
flowchart TB
  subgraph proving["Bring-up tool, today, emulator only"]
    direction LR
    a1["x-cpu-byte-order little<br/>x-heart-bank-wrap"] --> a2["devarc ip30<br/>rebases HEART bank descriptors"]
    a2 --> a3["osloader from an ISP1040"]
    a3 --> a4["ip30 HAL, ql10wnt,<br/>VGA fixture, ioc3kbd"]
  end
  subgraph primary["Working route, not started"]
    direction LR
    b1["little-endian module variant"] --> b2["our little-endian IP30 PROM rebuild<br/>with the ARC layer inside"]
  end
```

No real Octane can run NT: RAM starts at `0x20000000` and the byte-order source is unknown. The low-RAM alias stays declared whatever the route ([D-0013](decisions/D-0013-octane-emulator-only.md)). Details: [octane design](designs/octane-nt-platform.md).

The Indigo (IP20) follows the Indy and has a QEMU model on a held draft pull request ([windigo](designs/windigo-nt-platform.md)). The Everest machines (Challenge, Onyx) and the Crimson have no emulator model ([sherpa](designs/sherpa-nt-platform.md), [crimson](designs/crimson-nt-platform.md)). The Visual Workstation (`visws`, x86; the project is named vixnt) is a separate effort with its own plans; its rulings are [D-0017](decisions/D-0017-visws-translation-ruling-25.md) and [D-0018](decisions/D-0018-wrk-quarantine-ruling-26.md).

## 4. Byte order per machine

NT drivers use plain loads and stores and no HAL hook can swap bytes, so swapping comes from bridge hardware or our own code. The CPU's order is latched at reset and the running kernel cannot change it. That fact decides most of the design ([authentic-firmware section 1](designs/authentic-firmware.md) for the ladder, [section 5](designs/authentic-firmware.md) for the emulator model).

| Machine | Where the latch is | Software can change it? | What the chipset does for a little-endian CPU | Emulator today |
|---|---|---|---|---|
| Indy, Indigo2 | CPU-board serial EEPROM word 0 (MC bit 15, R4000 EndBit bit 10), read by the MC | Yes: the stock flip routine XORs `0x8400` and writes `WR_ST` (established, six images read). That `WR_ST` re-reads the EEPROM is a software expectation; that it reloads the MC's `LITTLE` bit is unknown | The chips follow the CPU's endian bit (established). Sub-word lane positions are inferred | iris decodes the EEPROM latch and loads the modified-chip image; its lane mirror (byte at `a^3`) is an approximation that conflicts with a doubleword-invariant memory (see [open inconsistencies](plans/program.md#open-inconsistencies)) |
| O2 | A serial mode ROM on the CPU module, read by CRIME at power-on and CRIME cold reset (bit 11) | No (established for the R10000, inferred for the R5000). R5000: the mode stream plus a `BigEndian` pin; module wiring unknown | Unknown. CRIME's revision history lists "Remove Support for Little Endian". The model uses address invariance, an approximation, and the platform layer swaps wide registers | `big-endian=off` on the CPU, an emulator property |
| Origin 200, 2000 | The flash word at `+0x64` in the record at `0x60` to `0xaf` | Only by reflashing, then a cold reset. Replay by the node is inferred; a board strap is disfavoured, not excluded | The Bridge has a documented little-endian system mode (established; the model observed). Hub and Crossbow 64-bit register view is an approximation | `x-cpu-byte-order` restart on the bring-up path; the chain loader needs the flash-word replay, modelled by QEMU an earlier change (landed as `9da262fdc5c`) and rated inferred ([D-0025](decisions/D-0025-origin-latch-modelled-as-replay.md)) |
| Origin 300, 350, Fuel, Tezro | The same flash word; `setmodebits` writes it and says "reset required" | Same as Origin; Fuel refuses `setmodebits` | XBridge little-endian in the model; PIC behaviour is inferred (rule R of the design, an approximation) | restart property on the bring-up path (`x-cpu-byte-order` reaches IP35 since QEMU an earlier change); the replay of an earlier change covers IP35 too |
| Octane, Octane2 | Unknown. HEART is inferred to send the word over SysAD; no HEART field controls it | No known route | Unknown | `x-cpu-byte-order` and `x-heart-bank-wrap`, both non-hardware, on the bring-up path |
| Indigo | As the Indy; HPC1 DMA byte order is unknown | As the Indy | Unknown | QEMU `indigo-r4000` (draft an earlier change, on hold); the latch there is the model's own |
| Crimson (IP17), Challenge and Onyx (IP19, IP25) | Crimson: a CPU-board byte, `e2endian`, probably a serial EEPROM like the IP19's (inferred). IP19: bit 2 of byte 0 of each slice's own EAROM, clocked into the R4000 at reset (established from firmware source; the strap path inferred). IP25: the R10000 mode word at `0x1fc00400` in the CPU board's reset PROM (established from source) | Crimson: the stock command sets a bit, a reset applies it (inferred). IP19: yes, the stock `big N` command and start-up convert every slice. IP25: no, only by a different PROM chip | IP19 and IP25: the IO4 has a one-bit endian register whose polarity is unsettled. Crimson: unknown | none |

Rules that follow, owned by the HAL designs: the Indy swaps nothing and uses byte accesses for every 8-bit register ([windy section 3](designs/windy-nt-platform.md)); the O2 swaps wide registers and writes descriptors big-endian by byte address ([windo2 section 3.1](designs/windo2-nt-platform.md)); the Origin leaves the Bridge's swap bits clear and sets the IOC3's DMA swap bits ([origint section 2](designs/origint-nt-platform.md)). The reset questions asked of graphics-arch are numbered RE-1 to RE-9 in [authentic-firmware section 7](designs/authentic-firmware.md).

## 5. Display, input, disk and network per machine

Stock drivers are in plain type, ours in code style where they are new. "Fixture" is an emulator-only device that stands in for hardware we do not drive yet.

| Machine | Disk | Display | Keyboard and mouse | Network |
|---|---|---|---|---|
| Indy (IP24) | WD33C93A behind HPC3, `wd33c93.sys` | Newport, `newport.sys`, 1280x1024x8 | stock `i8042prt` on the real 8042 | Seeq 8003, `seeq8003.sys` (never run under NT) |
| O2 (IP32) | AIC-7880, stock `aic78xx.sys` | GBE and CRIME's rendering engine, `crime.sys` with `crime.dll`, 8, 16 and 32 bits | MACE PS/2, `macekbd.sys` | MACE Ethernet, `macenet.sys` (ping 10 of 10 both ways) |
| Origin 200 | ISP1040, stock `ql10wnt.sys` | PsiTech RAD4 in PCI, `rad4.sys`, 1280x1024x32 through a Hub big window | IOC3 PS/2, `ioc3kbd.sys` | IOC3 Ethernet, `ioc3net.sys` (ping 10 of 10 both ways); `ioc3ser.sys` for COM1 |
| Origin 2000 | ISP1040 on the BaseIO, stock `ql10wnt.sys` | RAD4-KM in the XIO PCI carrier (PCI bus 1), `rad4.sys` | IOC3 PS/2 | IOC3 Ethernet |
| Origin 300 | ISP1040 option card in head E, stock `ql10wnt.sys` (onboard ISP12160 needs `ql12160.sys`, not built) | VGA fixture (`originfb`) in head E | a Cad Duo (an IOC3 card) in head E's option slot, or the board's USB keyboard and mouse via `usbohci.sys` (the IO-8 has no PS/2) | none yet |
| Octane, Octane2 | ISP1040, stock `ql10wnt.sys` | VGA fixture; RAD1 and IMPACT later | IOC3 PS/2, `ioc3kbd.sys` | none |

Every SGI head except the RAD4 is to get our own accelerated display DLL in place of `framebuf.dll`, with a full OpenGL ICD ([D-0033](decisions/D-0033-own-display-dll-per-head.md), [D-0036](decisions/D-0036-full-opengl-icd-on-every-head.md); nothing built), and later heads (IMPACT, VPro, InfiniteReality) draw their boot text through the `Head` trait ([graphics](designs/graphics.md), facts in [big-iron-graphics](designs/big-iron-graphics.md)). The Origin 350 needs a BCM5701 network driver; NT 4.0 MIPS ships none.

Boot variables live in one store per machine that both the ARC layer and the HAL read and write through the same chip-crate code: the Origin's M48T35 NVRAM, the O2's flash `env` segment, the Indy's NT block in a firmware-permanent page ([replan section 4.2](plans/replan.md)). For dual-boot each build keeps its own set ([setup-media-and-disks section 5](designs/setup-media-and-disks.md)).

## 6. Install

NT Setup runs unattended on one machine, the Origin 200, from the user's own NT CD through the ARC stage (`origin200-setup`). It uses Microsoft's OEM preinstall: an answer file, an OEM set under `$OEM$\TEXTMODE` and a local source staged on the target disk. We publish only our HALs, drivers and answer files, never Microsoft's files ([D-0014](decisions/D-0014-setup-and-test-policy.md)). Every other machine boots a Jazz-made disk patched by `tools/ntdisk`, a development shortcut that retires per machine once Setup runs there. Dual-boot disks: two disks first, an NT window inside the SGI volume header as the stretch goal ([D-0023](decisions/D-0023-two-disks-baseline.md)). Details: [setup-media-and-disks](designs/setup-media-and-disks.md), [setup-unattended-probe](research/setup-unattended-probe.md).

## 7. Source rules

| Rule | What it says | Owner record |
|---|---|---|
| Driver sources (ruling 24) | Our reverse-engineering repositories first (chips, kona, odsy, crime, gr2, gr4 and the others coordinated by graphics-arch), then BSD drivers (adaptable with attribution), Linux (facts only), shipped IRIX drivers (behaviour only), datasheets and PROM behaviour. QEMU and iris are test benches. A disagreement is settled by fixing the model | [D-0016](decisions/D-0016-driver-sources-ruling-24.md) |
| Clean-room firmware | Shipped binary, then a spec in our words under [docs/research/specs](research/specs/), then Rust. Raw decompiler output is never committed. Implementers may read our RE repositories and cite them by commit | [prom-rust-pipeline](designs/prom-rust-pipeline.md), [exposure](research/exposure.md) |
| Never opened | IRIX source, leaked Windows source, the Windows Research Kernel. The one exception is the quarantined XP contract-note writer; nobody else opens `docs/research/wrk-drafts/` | [D-0018](decisions/D-0018-wrk-quarantine-ruling-26.md), [AGENTS.md](../AGENTS.md) |
| Visual Workstation | SGI's `halborg` HAL and its display and OpenGL drivers are translated by the spec route | [D-0017](decisions/D-0017-visws-translation-ruling-25.md) |
| GPL references | PowerPC NT ports and similar GPL work are read for structure only and no code from them enters firmware or HAL | [plan.md](plan.md) |
| Not in the repository | NT kits, installed disk images, Microsoft's files, SGI PROM images. Only our HALs, drivers and answer files are published | [replan section 5.1](plans/replan.md) |
| Homelab names | No homelab host names, paths or addresses; the `denylist` check fails on them | [AGENTS.md](../AGENTS.md) |

## 8. Tools

| Tool | What it does |
|---|---|
| `tools/build` | Runs every host suite and builds and checks every image in the toolchain container; exits non-zero if anything fails. `check` needs no kits; `images` needs the NT kits |
| `tools/toolchain` | Builds MIPS PE images on x86: rustc writes Microsoft MIPS COFF and the NT 3.5 SDK's `LINK32.EXE` links it under Wine |
| `tools/bootcheck` | Boots a machine and compares the serial console and screenshots with a check file (marker lines in order, pixel-crop hashes). Every desktop check stays green on `main` ([running.md](running.md)) |
| `tools/compare`, `tools/ip27prom-diff`, `tools/pack` | PROM rebuild proof: capture and compare device-request traces, run single functions differentially, lay a rebuilt PROM over a flash image |
| `tools/ntdisk`, `tools/ntsetup` | Put our files into a Jazz-made disk (a shortcut that retires), and prepare the Setup CD, local source and disk |
| `tools/lint-mmio` | Fails a machine HAL that issues raw MMIO |
| `tools/status-site` | Builds a static page of each machine's latest notebook headline and screenshot from `origin/main` |

## 9. Where to read next

[plans/program.md](plans/program.md) for goals, status, dependencies and open items. [running.md](running.md) to build and boot a machine. The designs listed in [README.md](README.md) for any detail on this page. [notebooks/](notebooks/README.md) for evidence and failed attempts.
