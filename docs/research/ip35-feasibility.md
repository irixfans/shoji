# Windows NT 4.0 for MIPS on the IP35 platform: feasibility

Question: can a little-endian, 32-bit Windows NT 4.0 MIPS kernel, started by a
little-endian ARC firmware environment, run on IP35 (Origin 300, Origin 350,
Origin 3000, Onyx 350, Tezro; Bedrock node controller; R12000, R14000 and
R16000 processors), in emulation and on the owner's real Origin 350, with SGI's
own PROM booting first and a small big-endian shim doing the hand-over?

This is a bounded study. Nothing was built, run or flashed. The NT kernel's
own demands (which PRId values it accepts, which constants it writes into
Config and into page-table entries) are the sibling kernel study's; section 7
lists what this study needs from it.

Ratings follow the project scale: **established**, **observed**, **software
expectation**, **inferred**, **unknown**. A rating names how the claim is
known, not how confident the author is.

## Bottom line

- Byte order is the hard part. Kernel-mode byte order on an R10000-family part
  is a mode bit latched at cold reset. Software cannot change it, and a soft
  reset keeps it. What drives that bit on IP35 is **unknown**, and no source
  shows a software-visible control. On the real Origin 350 the preferred chain
  (stock PROM, big-endian shim, switch to little-endian) has no known
  mechanism for the switch.
- In emulation byte order is not a blocker. It is a harness-driven start, plus
  work to make the big-endian-only device models behave for a little-endian
  CPU. A faithful "big-endian PROM hands over to little-endian shim" cannot be
  emulated without inventing a hardware control.
- Memory is reachable (node 0 RAM at physical zero, KSEG0 for the first
  512 MiB). Every device is not: classic NT idioms (KSEG1 for I/O) hit the
  wrong address space on IP35, and a HAL needs TLB or 64-bit mappings.
- NT 4.0 MIPS has no drivers for any storage or network part on these boards.
  That cost exists regardless of byte order.
- A port of SGI's PROM to little-endian is not something this project can do:
  its source is not held (and must not be read), and a binary-only
  transformation is not mechanical.

Verdict, blockers and the smallest settling experiments are at the end.

## Scope, sources and exposure

No restricted material was opened: no `refs/irix-source/`, no `assets/`, no
the restricted software store, no Windows Research Kernel or NT source, and
no Library result carrying an exposure warning. Several unpublished datasheet notes
cite work by readers of vendor binaries and source; I read the datasheets, not
what they were derived from, and say so where a rating rests on one.

| Tag | Source | Revision |
|---|---|---|
| R1 | MIPS R10000 Microprocessor User's Manual v2.0 (Library `docs/library/cache/mips/r10000-users-manual-v2.0.pdf`) | printed pages cited |
| R2 | NEC VR10000/VR12000 User's Manual U10278EJ4V0UM00 (`nec-vr10000-vr12000-um-r4-200103.pdf`) | PDF pages cited |
| Q | QEMU manual pages `docs/system/mips/sgi/{ip35,ip53,prom-image}.rst`, `hardware/{bedrock,r10000,pic,xbridge,bridge,ioc4,qlogic-isp}.rst`, read with `git show` | `origin/sgi-origami` `31bd5b20a136` |
| D | unpublished datasheet notes and research records under `docs/datasheets/`, `docs/research/` | worktree base `fc14e9c57f6` |
| L | Linux IP35 port `refs/linux-ip35` (big-endian, public) | `9f613a321ea0` |
| A | SGI Origin 3000 System Architecture 108-0240-002 (published, `docs/library/cache/arch/`) | n/a |
| P | Stock IP35 PROM 6.210 payload, SHA-256 `554924380189a03a512156af2faa38344902f251b49fd5c80c253c23ecaff27b` | read through the retained generated listing `refs/ip35prom/ip35prom-6.5.30.dis` for addresses `0x1fc00400` to `0x1fc00720` only; no fresh Ghidra session was run, and the repo's committed Ghidra pass lists 1113 functions |
| G | Real Fuel `flash` session transcript, `docs/library/cache/boot-logs/graphica-sgi-o350-chimera-notes.html` lines 721 to 781 | n/a |

The reverse-engineering repositories (sysco, chips) were not consulted: the
named re-roots directory holds no git checkout to cite by commit, and the
datasheets and QEMU pages answer these questions at lower cost.

The Windows Research Kernel and NT sources were not opened. Statements about
NT in this document are limited to the task brief's and are marked as such.

## 1. Byte order at reset

### 1.1 What fixes the CPU's byte order

| Claim | Rating | Source |
|---|---|---|
| Kernel-mode byte order is the `MemEnd` mode bit (SysAD bit 15), sampled into Config bit 15 at power-on or cold reset while SysGnt is asserted during SysReset. 0 is little-endian, 1 is big-endian. | established (R10000, R12000) | R1 p.160 to 165 (Table 8-1, "MemEnd"), R1 p.256 (Config), R2 PDF p.180, 230 |
| The Status register RE bit reverses byte order in User mode only; Kernel and Supervisor byte order stay as latched. R1's prose on RE is internally muddled ("available in Kernel and Supervisor modes, and in the User mode when the RE bit is 0") but its field table says "valid in User mode", which is the R4000-lineage behaviour. | established for User-mode effect; software expectation that kernel mode is not reversible | R1 p.247 (prose) and p.248 (Status field list), R2 PDF p.221 to 222 |
| A soft reset preserves the mode bits; only a cold reset reloads them. | established (R10000) | R1 p.160 to 165, quoted in D `origin2000-cpu-reset-mode.md` (P1) |
| Config bit 24 (R12000) is read-only and boot-only. The manuals give no complete Config write mask; whether the BE bit (bit 15) is software-writable is not stated. | established for bit 24; **unknown** for bit 15 | R2 PDF p.182; D `r14000.md` lines 264 to 266, 440 |
| R14000 and R16000 follow the R10000-family mode-bit scheme. No R14000 or R16000 manual is held. | inferred | D `r14000.md`, `r16000.md`, `r10000-family-identity.md` |
| QEMU's model lets software change only Config K0 (`CP0_Config0_preserve_bitmask 0xfffffff8`) and logs Status RE as unimplemented. Both are model choices, not hardware evidence. | observed (model) | D `r14000.md` line 440; Q `hardware/r10000.rst` lines 721, 758 |

### 1.2 Where the IP35 mode bits come from: unknown

| Observation | Rating | Source |
|---|---|---|
| Every IP35 processor board in the catalogue carries BE = 1 in its mode word (`0x...a785`, `0x...a985`, `0x...ad85`, `0x...b385`: bit 15 set). | observed (stock images, catalogue) | D `cbrick.md` 779 to 802; `ip59.md` 440 to 446; `ip5x-prom-cpu-boot.md` (image word `0x5219a785`) |
| The PROM's first act on a processor, in the span `0x1fc00400` to `0x1fc00720`, is a Status write, a read of the CPU number, progress-code stores, then reading the flash word at offset `0x64`, writing it to Config, reading Config back and comparing bits 15:0 and bits 24:16. Nothing in that span probes byte order. The reset vector word at `0x1fc00000` is a big-endian-encoded jump. | established (bounded to those addresses) | P; D `ip5x-prom-cpu-boot.md`, `cbrick.md` 818 to 829 |
| The PROM's stored configuration word comes from flash, else the node-board EEPROM (`CpuCfg0Reg`), else a table chosen by the board-identification word. | established (parser and table), software expectation (precedence) | D `ip5x-prom-cpu-boot.md`; `ip59.md` 355, 515 |
| The node EEPROM's multirecord area carries `HubModeBits`, `CpuCfg0Reg` to `CpuCfg3Reg`, `HubSpeed`, `CpuSpeed` and three minimum-version fields. The PROM parses and prints them. No real board's values were retained (a real Onyx 350 capture shows only part, name, serial and revision). | established (field names); unknown (real values) | D `ip59.md` 515; `ip53-node-board-record-experiment.md` 80 to 200 |
| The IRIX `flash` utility builds the word from operator-entered CPU MHz, Hub MHz, cache size and machine type (`flash -o -f`), for example `mode 549baf85` for an 800 MHz part. The default `flash -f` reads the installed hardware and finds nothing to change. | observed (real Fuel) | G lines 721 to 781; D `origin300-flash-cpu-identity.md` |
| The L1 firmware has no path that reads a CPU's PRId or Config0. The L1 drives per-node reset, soft reset and NMI lines, not mode bits. | established, bounded to strings, tables and routines read | D `ip59.md` 6.6 (table "tap, cache clock and processor identity"), `l1-cbrick-node-reset-and-disable.md` |
| The public Bedrock headers (`hubpi.h`, `hublb.h`, `hubmd.h`, `hubio.h` and the `_next` variants in linux-ip35) name no mode, endian or boot-configuration register. | observed (grep of the named headers, not a Library-wide negative) | L `arch/mips/include/asm/sn/sn1/` |
| An SGI `flash` run killed midway leaves the machine frozen after reset. | observed | G lines 726 to 727 |

Three hypotheses fit these facts. None is established.

| Hypothesis | What it predicts | Evidence for | Evidence against |
|---|---|---|---|
| A. The processor board latches its own mode bits (a coded part on the processor module). The flash and EEPROM words are SGI software's record of what the board does. | The PROM's Config comparison detects a stale record; reflashing the flash word cannot change the CPU. | The PROM compares Config with the flash word after writing it, which has a purpose only if the two can differ. | `flash -o -f` would then only edit an expectation. |
| B. Bedrock (or the board) reads the flash word or EEPROM word at cold reset and drives it on SysAD. | A reflash with BE = 0 changes the next cold reset; the PROM comparison always passes. | Mode word sits at a fixed flash offset in a block that `flash -f` edits; EEPROM carries `HubModeBits` and `CpuCfg0Reg`. | The comparison would be vacuous. No Bedrock register or L1 path was found. |
| C. Config bit 15 is software-writable on R14000 and R16000. | A big-endian program can flip byte order in place, no reset. | The PROM writes a full word to Config. | R10000-family text and R4000 lineage say mode bits are reset-latched; Config bit 24 is documented read-only; the PROM's write could be effective for K0 alone. |

The brief's premise (mode bits delivered by the node hardware and recorded in
the node EEPROM) holds in its second half only: the EEPROM record is what the
PROM reads and parses. The electrical delivery is not documented anywhere I
could reach (inferred: the system-interface agent, which
on IP35 is the Bedrock processor interface, drives SysAD during reset, since
R1 p.160 says an external agent does).

### 1.3 Can a running big-endian program restart a CPU little-endian?

| Route | Result | Rating |
|---|---|---|
| Flip Status RE | Affects User mode only. A user-mode little-endian guest cannot run NT's kernel code, which needs privileged instructions and KSEG0 addresses. | established (RE scope), inferred (consequence) |
| Write Config bit 15 (hypothesis C) | Would take effect with no reset. Unknown whether it sticks. Instructions fetched after the write would be little-endian, so the code around the write must survive either interpretation. | unknown |
| L1 `reset` or `softreset` | Re-runs whatever the hardware latches. The reset vector at `0x1fc00000` holds big-endian PROM code; a CPU that came up little-endian would execute it as different instructions. Without a flash change, a little-endian restart cannot reach the shim even if a latch changed. | inferred |
| Reflash the CPU PROM with BE = 0 word plus a reset vector that works in either order (hypothesis B) | The only route that fits a documented mechanism, but it replaces SGI's PROM, which the owner does not want, and needs a little-endian path for everything the PROM does. | inferred |
| Rewrite the node EEPROM record (hypotheses A or B via EEPROM) | No write path from PROM or IRIX was found; the L1 validates serial numbers held in the brick EEPROM and NVRAM before powering a brick (stated for R bricks; C bricks not stated). | unknown; A section 3.3 |

**Answer.** On the evidence held, no. There is no software-visible control for
kernel byte order, and a restart cannot reach a big-endian shim without a flash
change unless hypothesis C holds.

**Risk on real hardware if any route is tried.** Highest: reflashing the CPU
PROM (observed warning that an interrupted flash leaves the node frozen; no
recovery path documented here). High: editing the node EEPROM. Moderate and
irreversible-in-effect: writing Config bit 15 from a program, since a
successful flip puts the BE PROM and shim into the wrong byte order mid-stream.
All three are proposals only and need the owner's explicit agreement
(`CLAUDE.md`, hardware-fidelity section).

## 2. Memory and I/O map

All addresses are for node 0 (node field zero) in M mode, the mode every
reviewed source and the PROM's own tables use for the products here.

### 2.1 Address spaces and how a 32-bit kernel reaches them

IP35 selects a space with the two uncached-attribute bits, which an
R10000-family part drives from virtual-address bits 58:57 on an unmapped
access, or from EntryLo bits 63:62 on a mapped one (R1 p.153, 239 to 240:
established; Q `ip35.rst` "Processor-side spaces": software expectation for the
meanings).

| Attribute | Space | xkphys base | Reached from a 32-bit kernel by |
|---|---|---|---|
| none (cached) | node memory | `0xa800_0000_0000_0000` (CCA 5) | KSEG0 for physical 0 to 512 MiB, using Config K0; TLB with C = 5 elsewhere |
| 0 | Hub special | `0x9000_0000_0000_0000` | mapped page with UC = 0, or 64-bit address |
| 1 | I/O (Hub registers, crosstalk windows) | `0x9200_0000_0000_0000` | mapped page with UC = 1, or 64-bit address |
| 2 | memory special | `0x9400_0000_0000_0000` | mapped page with UC = 2, or 64-bit address |
| 3 | uncached memory | `0x9600_0000_0000_0000` | **KSEG1**, and mapped page with UC = 3 |

KSEG1 is the point most likely to bite. A 32-bit KSEG1 address is the
sign-extended 64-bit address `0xffff_ffff_a000_0000`, whose bits 58:57 are 11.
It therefore selects attribute 3, uncached *memory*, not I/O or Hub special
(inferred from R1 p.153 and the xkphys table above; L `mach-ip35/spaces.h`
states "attribute 3 selects uncached memory addressing"). The classic NT
`KSEG1 | physical` idiom for device registers does not reach any device on
IP35. The PROM's reset-vector fetch at `0xbfc00000` uses attribute 3 and is
intercepted by the Bedrock before chip identity is set (Q, D
`origin300-reset-alias-evidence.md`; the physical decoder is unknown).

Two ways round it, both from the processor manual:

| Route | Evidence | Rating |
|---|---|---|
| Map pages with UC set. In 32-bit kernel mode MIPS III is enabled, so `dmtc0` can write EntryLo bits 63:62 even with KX clear. HAL-owned wired TLB entries fit. | R1 p.240: "In 32-bit Kernel mode, MIPS III is enabled and 64-bit operations are always available to program the UC bits" | established |
| Briefly set Status KX, access an xkphys address with `ld` and `sd`, clear KX, with interrupts off. In Kernel mode "all instructions are always valid". While KX is set, a TLB miss would use the extended refill vector, so the window must touch only KSEG0 and xkphys. | R1 p.317 (addressing modes), p.323 | established (KX semantics); inferred (window discipline) |

Both are HAL work. Neither is a blocker.

### 2.2 Node 0 RAM

| Item | Value | Rating | Source |
|---|---|---|---|
| RAM base | node 0 physical 0 | software expectation | Q `ip35.rst` "Node memory and the low-memory map"; L `kernel-entry-init.h` |
| Bank layout | software bank `n` at node offset `n` GB, eight banks of up to 1 GB per node; the Origin 300 model places two 256 MiB banks at banks 0 and 1, so RAM is `0` to `0x1000_0000` and `0x4000_0000` to `0x5000_0000` | software expectation (Linux SN1 headers), approximation (the 256 MiB split) | Q `hardware/bedrock.rst` "Memory banks"; `ip35.rst` "Memory" |
| KSEG0 reach | first 512 MiB of physical space, so bank 0 only; later banks need TLB mappings with coherent cache attribute | established (KSEG0 extent), inferred (consequence) | R1 p.323 |
| Low memory | `0x0000` exception handlers, `0x1000` ARCS system parameter block (1 KB), `0x2000` directory, `0x30000` KLCONFIG, `0x40000` first free memory | software expectation | Q `ip35.rst` low-memory table |
| PROM copy | the PROM copies itself from `0x9000000018000000` to node memory offset `0x1a00000`, length `0x1686a8` | observed (Tezro verbose trace) | D `ip35-address-map.md` |
| Reset alias | `0x1fc00000` onward is the PROM's reset window; the model overlays it on RAM from `0x1fc00000` to `0x1fd686a7` | approximation (model carrier); hardware decoder unknown | Q; D `ip53-reset-carrier.md` |
| Cache attribute of KSEG0 after PROM | Config K0 is 5, coherent exclusive on write; the Linux port treats IP27 non-coherent mode as unsupported | observed (flash words), software expectation (support) | D `cbrick.md` 802; L `mach-ip35/dma-coherence.h` |
| Boot node number | a single-node system with NASID 0 sees RAM at physical 0. Another NASID relies on the processor interface's cached-alias registers (`0x28`) | inferred | D `bedrock-processor-interface.md` line 84 |

NT's use of memory beyond KSEG0, and its cache-policy constant for ordinary
pages, are for the sibling study. If NT writes cache policy 3 (cacheable,
non-coherent) into PTEs, whether the Bedrock accepts non-coherent block reads
is **unknown** (R10000 sends them as a distinct request, D `r10000-cca5.md`
lines 70 to 74; no source shows the Bedrock's answer).

### 2.3 I/O and register windows

All of node 0's windows sit below 4 GiB physical, so a 32-bit physical frame
number suffices; only the two attribute bits need 64-bit transfers.

| Window | Physical (node 0) | Attribute | Rating | Source |
|---|---|---|---|---|
| Hub registers, local form | `0x0100_0000 + r`, 8 MB | 1 | software expectation | Q `ip35.rst` "Hub register space" |
| Hub unit bases inside it | PI0 `0x000000`, PI1 `0x200000`, I/O `0x400000`, local block `0x600000`, network `0x680000`, crossbar `0x700000`, memory/directory `0x780000` | 1 | software expectation | same |
| Hub special, local register window | `0x1000_0000`, 128 MB; L1 UART eight 64-bit registers at `+0x80`, per-processor LEDs at `+0xc0`, board-identification word at `+0x0400_0000` | 0 | established (UART), software expectation (rest) | D `ip35-address-map.md`; `l1-controller.md` |
| Hub special, boot window | `0x1800_0000`, 128 MB | 0 | software expectation | Q |
| Crosstalk small window | widget `w` at `w << 24`, 16 MB each; devices are widgets 8 to 15 | 1 | software expectation | Q "Crosstalk windows" |
| Crosstalk big window | window `k` at `(k + 1) << 29`, 512 MB each, seven translation entries | 1 | software expectation | same |
| PCI behind the bridge | I/O space plus widget window plus device window (two 2 MB then six 1 MB windows from `0x200000`) plus register offset | 1 | software expectation | Q `hardware/xbridge.rst` |

Access width: the model accepts only aligned 64-bit accesses to Bedrock
registers (a model policy; the headers declare 64-bit registers and do not
state the chip's accepted widths, Q `hardware/bedrock.rst` line 179). A 32-bit
NT kernel keeps only 32-bit register halves across interrupts, so every Hub
register access must be a 64-bit load or store inside an interrupts-off
sequence (inferred; NT's context-save size is for the sibling study).

### 2.4 Devices NT would need

| Need | IP35 hardware | NT 4.0 MIPS status | Rating |
|---|---|---|---|
| Interrupts | Bedrock processor interface: pending banks at hub `+0x98` and `+0xa0`, mask registers `+0xa8` to `+0xc0`; delivered on Cause IP2 (bank 0) and IP3 (bank 1); the real-time-compare interrupt on IP4 | A HAL must be written; whether NT's interrupt model fits is for the kernel study | software expectation (Linux, OpenBSD); L `ip35-irq.c` 179 to 187 |
| Clock tick | CP0 Count/Compare on IP7, or the Bedrock real-time counter (hub `+0x30100`, 1.25 MHz, compare A and B at `+0x108`, `+0x110`) | CP0 timer needs its rate measured against the real-time counter; which NT uses is for the kernel study | established (CP0 timer, R1); software expectation (hub counter); D `r10000-cp0-timer.md`, `bedrock-processor-interface.md` 240 to 256 |
| Time of day | DS1742 or DS1744 compatible clock on the IOC4 byte bus (`0x80000`, clock registers at `0x87ff8`); Origin 300 IO8 clock part unknown | needs a HAL read routine; trivial once mapped | software expectation, unknown (IO8) | D `ds1742-ioc4.md`, `ip35.rst` |
| Serial console | L1 UART through the Hub-special window (system console), IOC4 or IOC3 16550-compatible ports with ring DMA (UART window accepts byte accesses only) | NT's serial driver expects PC-style register spacing and port I/O; a HAL console and kernel-debugger path is custom code | established (L1 UART), software expectation (IOC4) | D `l1-controller.md`; Q `hardware/ioc4.rst` |
| Bridge | Origin 300, Fuel: XBridge, heads at widgets 14 and 15, IO8 on head F (ISP12160 at PCI device 1, IOC3 at 4, OHCI at 5). Origin 350, Onyx 350, Tezro: PIC at widget 15, IO9 (IOC4 at device 1, ISP12160 at 3, BCM5701 at 4) | custom HAL bus code | observed (OpenBSD captures, inventories); Q `ip35.rst` "Components", `ip53.rst` "IO9" |
| Boot disk | QLogic ISP12160 on both IO8 and IO9; IOC4's one ATA channel is an IOC4-specific task-file and DMA interface | No NT 4.0 MIPS miniport is known for the ISP12160, and the part postdates NT 4.0 for MIPS. IOC4 ATA is not the PC register layout `atapi.sys` drives. | inferred (dates, layout); drivers unknown; Q `hardware/ioc4.rst` ATA section |
| Ethernet | Origin 300: IOC3 MAC with DP83843 PHY. Origin 350 family: BCM5701 | No known NT 4.0 MIPS driver for either | inferred |
| Console path when no display | PROM and IRIX use the L1 console; NT's `HalDisplayString` needs a serial or L1 back end | custom | inferred |

What single-node, single-processor NT loses: other Bedrock nodes and NUMAlink
(NASID and routing never used), the other processors (they stay parked in
PROM code in the same byte order they started in; if one reset restarts all of
them, they come up in the same new byte order and run the PROM's slave loop
as whatever instructions it decodes to, a real hazard under hypothesis B),
graphics (VPro and InfiniteReality need drivers from nowhere), NUMA memory
placement, the L1 environmental and power-off path unless the HAL talks to the
L1, and NMI and cache-error handling unless the shim installs its own
vectors. None blocks a text-console boot; each is a user-visible loss.

## 3. Device byte order and bridge swap features

| Item | Finding | Rating | Source |
|---|---|---|---|
| Bedrock registers | 64-bit values, byte numbering big-endian. A doubleword load or store carries the whole SysAD word regardless of CPU byte order, because byte order only changes which address selects which byte position inside the word. A little-endian CPU therefore sees the same 64-bit register value, consistent with the same header set carrying both big- and little-endian bit-field declarations for the Itanium port. | inferred | R1 p.104 (a one-byte access uses SysAD[15:8] with MemEnd negated and SysAD[55:48] with it asserted, so only narrow accesses depend on byte order); L headers' `#ifdef LITTLE_ENDIAN` unions |
| Bedrock narrow accesses and flash | Byte-granular reads (PROM flash, narrow fields) put bytes at positions the Bedrock chose for a big-endian CPU. How a little-endian CPU's byte-position mapping meets that is not documented. | unknown | Q `hardware/bedrock.rst` |
| Bridge, XBridge, PIC DMA | Per-path swap controls: device-register bit 19 (32-bit direct), address bit 55 (64-bit direct), page-table entry bit 5 or PCI bit 29 (mapped). With swap set the transfer is a byte stream; with swap clear each aligned 32-bit word (32-bit slot) or doubleword (64-bit slot) is reversed. OpenBSD and mainline Linux clear both swap bits; the linux-ip35 port sets them (commit `f7ba467de043`, "XBridge needs PCI64_ATTR_SWAP for DMA addresses"), and each tree treats IOC3 differently. | established (controls); inferred (width-dependent placement) | Q `hardware/xbridge.rst` "Byte placement"; D `xbridge-rev2-public-driver-swap-controls-20261008.md` |
| Bridge system endianness | The Bridge family control register has a "system big-endian" bit, reset value 1. The model "always places bytes for a big-endian system". XBridge reset value agrees. Whether XBridge and PIC honour it is **unknown**; it is the one documented switch for a little-endian host. | established (Bridge, rev A spec cited by the page); unknown (XBridge, PIC) | Q `hardware/bridge.rst` control table; D `xbridge.md` 490 |
| PIC with a little-endian host | SGI's Linux 2.4 SN2 IOC4 drivers run on a little-endian Itanium and "enable byte swapping in the PIC" with the endian setter told "little-endian device, big-endian desired". PIC therefore supports little-endian hosts, but behind the SHub, not the Bedrock; captures transfer across matching components, not topologies. | software expectation | D `pic.md` 451 to 457 |
| Processor PIO to PCI | A big-endian CPU needs address XOR 3 (byte) and XOR 2 (halfword) for ordinary PCI devices, with the value kept; IOC3, IOC4 and RAD1 use the address unchanged. Linux IP35 also byte-swaps PCI memory-window data in software (`cpu_to_le`) and uses XOR 3 and XOR 2 for port I/O. A little-endian CPU's byte positions are the reverse inside each doubleword, so the whole set of rules must be re-derived. | software expectation (big-endian rules); unknown (little-endian) | Q `hardware/pic.rst` "Processor byte lanes" (the page's own heading); L `mach-ip35/mangle-port.h` |
| IOC4, IOC3 | Registers are 32-bit words, big-endian as the host sees them; IOC4 numbers DMA bytes big-endian internally. The chip's own bus byte order is unknown. | software expectation; unknown | Q `hardware/ioc4.rst` lines 121, 478 to 518; D `pic.md` 451 |
| ISP12160 | Little-endian registers and plain little-endian DMA; byte placement is the bridge's job. IRIX keeps big-endian queue entries and swaps in software. | software expectation | Q `hardware/qlogic-isp.rst` "Byte order and DMA" |
| BCM5701 | Big-endian internally with a 64-bit memory; swap bits in `MODE_CTL` choose descriptor and frame order. | software expectation; single-swap cases inferred | Q `hardware/bcm570x.rst` "DMA byte order" |

Net: a HAL-visible rule set for a little-endian CPU is derivable for the
Bedrock's 64-bit registers and for DMA (use byte-stream swap on every path),
but processor PIO to PCI and the narrow-access placement have no little-endian
evidence at all. Only a measurement can settle those.

## 4. Interrupts, timers, DMA coherence, caches

| Topic | Finding | Rating | Source |
|---|---|---|---|
| Interrupt delivery | Bedrock processor interface raises the CPU's Cause bits IP2 and IP3 from two pending banks (masks per CPU slot), IP4 for the real-time compare; devices interrupt by writing to the Bedrock's interrupt-pending-modify register through the crosstalk fabric, with the bridge's destination registers naming the Bedrock widget (default `0xa`; IO9 entry widget `0xb` on the Onyx 350 profile). | software expectation | L `ip35-irq.c` 179 to 187; Q `ip35.rst` "Interrupt send" |
| CP0 timer | Count and Compare exist on R10000-family parts and raise IP7. IRIX 6.5.30 runs with them under QEMU (model observation, D). The Linux IP35 port uses the Hub real-time compare instead. A HAL would calibrate Count against a reference; the real-time counter is one. | established (register behaviour); observed (model, IRIX use) | D `r10000-cp0-timer.md` |
| DMA coherence | Bedrock DMA is coherent with processor caches, so no explicit cache maintenance for DMA. Linux says non-coherent mode is unsupported on IP27 and IP35. | software expectation | L `mach-ip35/dma-coherence.h` line 63 |
| Primary and secondary caches | 32 KiB primary I and D, two-way; secondary 2 to 16 MiB (R14000, R16000 products), 128-byte blocks on the R14000 and R16000 parts; index-type cache operations on R10000 differ from the R4000's. NT's cache-sweep routines live in the HAL, so a HAL for these parts must implement them. | established (R10000 geometry), inferred (NT split) | D `r10000-cache-index-ops.md`, `r10000-cca5.md`, `cbrick.md` 795 to 800 |
| Speculation | R10000-family speculative loads can touch I/O regions through cached or unmapped paths. R1 recommends mapping I/O uncached through the TLB and disabling xkphys cached access by clearing KX and setting SX and UX. | established | R1 p.23 ("Make references to appropriate I/O spaces uncached") |
| PRId, to check against NT | See the table below. | see below | D `r10000-family-identity.md` |

PRId values reported by the parts used on IP35 (low 16 bits; bits 31:16 read
zero everywhere seen):

| Part | PRId | Used on |
|---|---|---|
| R12000 2.3, 2.5, 3.3, 3.5 | `0x0e23`, `0x0e25`, `0x0e33`, `0x0e35` | Origin 3000 launch parts (R12000A 3.5 at 400 MHz, E) |
| R14000 1.4 | `0x0f14` | Origin 3000, 500 MHz (printed on all 24 CPUs of one listing; raw read from an Origin-class Linux boot, E) |
| R14000 2.3, 2.4 | `0x0f23`, `0x0f24` | Origin 300, Fuel, Origin 3000 (printed; 2.3 inferred raw) |
| R16000 2.1, 2.2 | `0x0f41`, `0x0f42` | Origin 350, Onyx 350, Tezro (E by the printing rule, not a raw read) |
| R16000 3.0 | `0x0f50` | Onyx 350, Tezro 1.0 GHz (PROM prints it; inferred raw) |

Implementation `0x09` is R10000, `0x0e` R12000, `0x0f` both R14000 and R16000.
No held source shows an R10000 (`0x09`) on IP35, so an NT 4.0 HAL that tests
for implementation `0x09` would not recognise any of these parts (the kernel
study decides). FIR `0x0900` is established only on Octane parts and is
unknown on IP35 and for R16000. Source: D `r10000-family-identity.md`
per-part table, lines 143 to 166 and 213 to 223; no raw R16000 PRId or Config
word is held.

## 5. Emulator side

QEMU `sgi-origami` `31bd5b20a136`. The IP35 machines (`origin300`, `fuel`,
`origin350` and the IP53 profiles in `sn1-node.c`) hard-set every CPU
big-endian, and the CPU model refuses a reset-mode word whose BE bit differs
from the CPU's `big-endian` property.

| Item | State | What a little-endian guest needs | Rating |
|---|---|---|---|
| CPU property `big-endian` | settable; `sn1-node.c` line 2377 forces it true; `target/mips/r10k_cpu.c` lines 310, 358 reject a word with a different BE bit | a machine-level choice (property or catalogue field), and mode words with bit 15 clear for the profile | observed (source) |
| TCG data and instruction byte order | derived from Config0 BE per CPU (`translate.h` line 325) | expected to work in a big-endian-target binary; not run | inferred |
| Status RE | unimplemented, logs | not needed for the route here | observed |
| Config write mask | K0 only | consistent with "mode bits latched at reset" | observed (model), unknown (hardware) |
| Bedrock, bridge, IOC3 and IOC4 device models | declared `DEVICE_BIG_ENDIAN` (Bedrock units, XBridge, PIC, `sn1-node.c`, `sn1-fabric.c`) | QEMU's memory API byte-swaps a little-endian 64-bit access to a big-endian device, which is not what the hardware does (section 3: a doubleword carries its value through). Each Bedrock unit needs its 64-bit access to pass the value through for a little-endian CPU, and every narrow-access and PIO byte-placement rule needs a little-endian derivation that has no evidence. | inferred |
| DMA placement | `hw/pci-host/sgi-dma-placement.c`, the XBridge and PIC byte-placement rule and the Bridge system-endian bit all assume a big-endian system | a host-endianness input, honoured by each | observed (docs), inferred (need) |
| `-kernel` | refused on every SGI machine | use a loader device or qtest fixture to place LE code and set the PC | observed (Q `ip35.rst` "Machines") |
| Stock PROM only | the launcher checks the stock payload's digest | an LE guest cannot arrive through the stock PROM at reset | observed (D `ip35-boot-flash.md`) |
| Faithful BE-PROM-to-LE-shim hand-over | impossible without a hardware control that no source describes | a harness-driven cold start of the CPU in the new byte order, with the shim already in RAM, labelled as test harness, not a guest-visible control | inferred |

The smallest emulator experiment is in section 8 (E1, E2).

## 6. The PROM, and what a little-endian port would involve

### 6.1 What the shim depends on the PROM for

| Dependency | Evidence | Rating |
|---|---|---|
| Loads a 64-bit big-endian ELF program named at the prompt (`sash64`, or a boot loader) from the network or a volume header and enters it. Third-party big-endian code runs under it: OpenBSD has been run on real Origin 300 and Origin 350 machines (captures cited by Q `hardware/ioc4.rst`, `ip35.rst`); how its loader was started was not examined. | `boot -f bootp()/sash64` observed on the model (D `notebooks/fuel-bringup.md`); OpenBSD captures observed | observed |
| Provides ARCS services (a big-endian, 64-bit-pointer variant) through the system parameter block at physical `0x1000`: disk open and read, console, environment, memory-descriptor list | software expectation (low-memory map) | Q `ip35.rst` |
| Initialises DIMMs (bank-select register), caches and TLB, the L1 console link, the XBridge or PIC and the SCSI controller | established that it runs; PROM listing path | D; Q `hardware/bedrock.rst` |
| Builds KLCONFIG at `0x30000` (hardware graph: nodes, memory, I/O) reachable through the directory at `0x2000` | software expectation | Q `ip35.rst` |
| Leaves itself resident (copied to `0x1a00000`) and its exception handlers in low memory | observed | D `ip35-address-map.md` |
| Starts the other processors parked in a launch loop | software expectation | Q |

A shim therefore does its PROM-dependent work first (read the NT boot payload
into RAM through ARCS disk calls, capture the memory-descriptor list and
KLCONFIG facts), and only then switches. After a switch no PROM service is
callable: the PROM is big-endian code and data. The shim's ARC environment
for `osloader` must serve files from memory or carry its own SCSI and console
drivers.

### 6.2 What a little-endian PROM port would take

The PROM is the 1,476,264-byte payload above. No source is held by this
project (D `docs/library/ip35prom-symbol-map.md`), and the working rules
forbid reading the IRIX tree that may contain it. A port is therefore either
a binary transformation or a rebuild from source the project cannot use.

| Approach | What it needs | Rating |
|---|---|---|
| Byte-swap the image mechanically | Instruction words can be re-encoded, but every initialised data item (tables, structures, strings with embedded words, flash-resident configuration block fields, the `ip27conf` block at offset `0x60`, KLCONFIG records, the ARCS vector) needs its width and layout, which a stripped binary does not give. Code that masks or XORs addresses to fix a byte position (the XOR 3 and XOR 2 PIO rules) bakes in the wrong convention. | inferred |
| Rebuild from SGI source for little-endian | SGI source (restricted here). The firmware libraries assume big-endian throughout; the work is a port of SGI's boot libraries, ARCS, the L1 protocol, flash, BCM and SCSI diagnostics, not a recompile. | inferred; effort unknown |
| Both | A flash image whose reset vector decodes in either byte order, then dispatches to a big-endian or little-endian body. A reset vector whose first instruction words decode harmlessly in either byte order is a known technique on other MIPS boards, but it needs the flash read path to deliver instruction bytes consistently to a little-endian fetch, which for the Bedrock's flash interface is undocumented. | inferred; unknown |
| ARC for NT | NT's `osloader` expects an ARC firmware vector with 32-bit pointers at the architecture's fixed parameter block address. SGI's 64-bit ARCS is a different call convention; a translation layer is new code, not a port. | inferred (NT side unverified here) |

Constraints on the owner's wish for "a port of SGI's own PROM": the project's
hard rule is that non-public SGI source and vendor-derived code stay out of the
repositories, so any such port is private work outside this project's
workflow. I did not look for a legitimate source. An unchecked lead from
memory: SGI may have shipped little-endian firmware for another workstation
to run NT. Two Library searches found nothing; nothing here relies on it.

## 7. What this study needs from the NT kernel study

| Question | Why |
|---|---|
| Which PRId implementation and revision values does the kernel and its R10000 HAL accept, and what does it do on an unknown one? | decides whether `0x0e`, `0x0f` parts boot at all |
| Which cache policy value does the kernel put in PTEs and write to Config K0? | IP35 needs coherent (CCA 5) for ordinary pages; non-coherent acceptance by the Bedrock is unknown |
| How does the memory manager handle physical pages above 512 MiB, and the first 64 MiB the PROM leaves unmanaged elsewhere? | RAM above bank 0 lies at 1 GiB and beyond |
| Does any kernel or HAL path use KSEG1 or `READ_REGISTER_*` on 32-bit accesses to Hub or PCI space? | those hit the wrong space or the wrong width on IP35 |
| Width of GPR save across interrupts and exceptions | decides how 64-bit Hub accesses must be fenced |

## 8. Verdict

**Emulation: plausible with named conditions.**
**Real Origin 350 with the stock PROM and a big-endian shim: not plausible as
specified, on the evidence held; it becomes an open question only if the
node's mode-bit source turns out to be software-reachable.**

Conditions for emulation:

1. A harness-driven little-endian cold start of one CPU with the NT boot payload
   already in RAM, not a modelled hardware switch.
2. Bedrock, bridge and PCI device models made correct for a little-endian CPU's
   doubleword values and narrow-access placement, with a rule for each that
   is evidenced or labelled an approximation.
3. A HAL and ARC layer written for IP35 (mapped I/O, 64-bit register access,
   interrupt controller, timer calibration, serial console).
4. NT-compatible storage and network drivers written, or a RAM-resident boot
   that avoids them (a RAM disk driver would also be new).

### Hard blockers

| Blocker | Where it bites | Rating |
|---|---|---|
| Kernel byte order is a reset-latched hardware mode bit; no software-visible control is documented | real hardware, any route | established (mechanism); unknown (source on IP35) |
| A reset restart reaches big-endian PROM code at the reset vector | real hardware, shim route | inferred |
| No NT 4.0 MIPS drivers for ISP12160, IOC3, IOC4 ATA, BCM5701 | any platform | inferred (dates, layouts); needs the sibling check |
| PROM source unavailable and off limits | a PROM port | established (project rules) |
| The CPU's PRId (`0x0e`, `0x0f`) may be refused by NT's R10000 HAL | any platform | unknown; sibling study |

### Smallest experiments to settle each

Emulator experiments need no hardware. Any real-hardware step is a
proposal under the project's hardware rules and is read-only.

| # | Question | Experiment | Prediction that would settle it |
|---|---|---|---|
| E1 | Does a little-endian CPU run on an IP35 machine model at all, and do the device models misbehave as section 5 predicts? | A qtest-style fixture: `-cpu R14000` with `big-endian=false`, a reset-mode word with BE clear, a tiny little-endian program placed by a loader device with the PC set. The program reads PRId and Config0, loads a Bedrock processor-interface CPU-number register with `ld`, then tries `lw` on the same register (the model refuses narrow accesses, so a bus error is the expected answer). | `ld` returns the byte-swapped value (QEMU swaps a little-endian access to a big-endian device). Hardware would not. This pins the device-model change. |
| E2 | Can the harness start the CPU little-endian after the stock PROM has loaded the shim? | Boot the stock PROM, load a big-endian shim that copies an NT payload and a little-endian trampoline into RAM, then from QMP set `big-endian` false, load the new reset mode word and reset only the CPU to the trampoline's address. | The trampoline runs and reports PRId. Settles that the emulator side is a harness problem, not a hardware-control problem. It says nothing about hardware. |
| E3 | What addresses can a 32-bit kernel mapping reach on IP35? | A big-endian test program (as under the PROM) maps a page with `dmtc0` EntryLo UC set to 1 and 0, and reads Hub CPU-number and the L1 UART status through each, with KSEG1 as control. | UC=1 reaches Hub registers, UC=0 reaches the UART window, KSEG1 reaches uncached memory. All inside the model; real behaviour is by the manuals. |
| H1 | Is Config bit 15 writable on a real R14000 or R16000? | Not a read-only test: a successful write flips instruction fetch order. **Do not run without an explicit proposal and agreement.** A document route is safer: find the R14000 or R16000 manual or an SGI service guide that states the Config field access. | A statement that BE is read-only closes hypothesis C. |
| H2 | Which hypothesis (A, B) holds for the mode-bit source? | Read-only: from a big-endian probe under the stock PROM on the Origin 350, read PRId, Config0 and the PROM's printed stored word; dump the node EEPROM text the PROM builds (`HubModeBits`, `CpuCfg0Reg`) through the PROM's existing inventory output. Compare Config0 bits 24:0 with `CpuCfg0Reg` and the flash word. This cannot discriminate B from A alone because the PROM has already written Config; a second board of a different clock speed would show whether the three words always agree. | Agreement everywhere is consistent with both A and B. Disagreement on any board refutes B. |
| H3 | Does a node cold reset re-latch a mode bit from the flash word? | Only by changing a flash word, which is the dangerous route in section 1.3. Proposal only; try nothing on the owner's only Origin 350 before E1 to E3 and the manual search. | A little-endian CPU after a reset with a flipped word would answer, and could also brick the node. |

Counts for this document: production code lines added 0, test lines 0,
comment lines 0 (one research document, no code).

## Sources not opened, and why

- `refs/irix-source/`, `assets/`, restricted storage: forbidden by the brief.
- NT source and the Windows Research Kernel: forbidden by the brief.
- The XBridge internal ASIC specification (rev 0.5): cited by the QEMU pages;
  one prior reader excluded it as restricted; I used the pages' ratings only.
- R14000 and R16000 manuals: not held.
