# Prior art: NT on MIPS, HALs, ARC/ARCS firmware, NT on SGI

Research pass, 2026-11-22. Search-result summaries only. No page was fetched and nothing was
downloaded, so every licence, date and activity field is "as shown in the snippet" or "not shown".
Items already in prior-art-rust-nt.md are left out unless a new fact changes them.

Excluded on provenance grounds: the Nekonomicon thread's claim about SGI HAL files in leaked NT
sources, the Neowin NT 3.5 leak story, and a malwarewatch NT5 `mips.h` doxygen page. Each was seen
only as a search snippet and none was opened.

## 1. NT on SGI MIPS (history and attempts)

| Name | URL | Licence | Date / activity | What it is | How it could help | Rating |
|---|---|---|---|---|---|---|
| comp.sys.sgi.hardware "Indigo 2 with Windows NT??" | https://groups.google.com/g/comp.sys.sgi.hardware/c/Rkz72u7dwDQ | n/a | Aug 1998 | Posters say an experimental NT on R4000 Indigo existed, never shipped or kept. Also says NeTpower (ex-SGI founders) built MIPS/NT boxes, then moved to Intel | Only public statement of an SGI NT attempt. Hearsay, not evidence | Useful reference (hearsay) |
| John Mashey, "SGI and Windows NT" (yarchive) | https://yarchive.net/comp/sgi_nt.html | n/a | Usenet, 1990s; date not in snippet | Mashey, an SGI engineer, says he played with an Indigo running NT and that SGI sent engineers to Redmond for OpenGL. Also says most SGI machines have the hardware for little-endian mode | First-hand insider remark that an Indigo NT demo existed. Endian claim is worth checking against the R4000 Indigo PROM | Useful reference |
| comp.sys.sgi.hardware "Maya on the SGI Visual Workstation" | https://groups.google.com/d/topic/comp.sys.sgi.hardware/kwfNXXetQqk | n/a | Not dated in snippet | Visual Workstation is x86. Says NT 4.0 CD carries SGI's HAL layer and arcloader | x86 only. Confirms SGI shipped NT on Intel, not MIPS | Not relevant (MIPS) |
| Wikipedia, Advanced Computing Environment | https://en.wikipedia.org/wiki/Advanced_Computing_Environment | CC BY-SA | Article | ACE membership incl. SGI, Compaq, DEC, MIPS, Microsoft, NEC, Olivetti, Siemens. Says Magnum cancelled as SGI pushed Indy; NT MIPS support ended after 4.0 | Background and dates | Useful reference |
| Hobbyist SGI NT (Indy, Octane, O2) 2024-2026 | none found | n/a | n/a | Searches turned up no project | Gap: shoji would be first on this path, as far as search shows | Not relevant (gap) |

## 2. ARC / ARCS firmware, specs and boot environments

| Name | URL | Licence | Date / activity | What it is | How it could help | Rating |
|---|---|---|---|---|---|---|
| ARC 1.2 specification (ACE) | https://www.bitsavers.org/pdf/mips/ARC_1.2_Specification_1992.pdf ; mirror https://www.netbsd.org/docs/Hardware/Machines/ARC/riscspec.pdf | Not shown. NetBSD hosts it "with MIPS's permission" as a historical document | 1992 | The ARC spec. Drafted by Compaq, MIPS, DEC and Microsoft, then reviewed by ACE members. Covers MIPS I/II, FPU, and the firmware service set | Primary spec for shoji's little-endian firmware services. Cite it by revision | Directly useful |
| Linux `arch/mips/include/asm/sgiarcs.h` | https://elixir.bootlin.com/linux/v6.16/source/arch/mips/include/asm/sgiarcs.h (mirror: https://fossd.anu.edu.au/linux/v6.16/source/arch/mips/include/asm/sgiarcs.h) | GPL-2.0 kernel; SGI copyright lines in the header | v6.16 snippet; 1998 version also exists | ARCS error codes, device classes, romvec table, parameter block (magic 0x53435241) | Shows the ARCS call table layout. The file carries SGI copyright. Read it for the shape of the call table, but treat SGI-originated headers under the repo's SGI-code rule. Settle that before use | Useful reference (licence and SGI-provenance check first) |
| Linux `arch/mips/fw/arc/identify.c` | https://elixir.bootlin.com/linux/v6.10.6/source/arch/mips/fw/arc/identify.c | GPL-2.0 kernel | v6.10.6 snippet | Machine table mapping ARC system IDs to names: SGI-IP22/28/30/32, Jazz, PICA-61, RM200PCI | Board-name table for our machine catalogue, and how an ARC firmware names its machines | Useful reference |
| SGI PROM Command Monitor manuals (TechPubs mirror) | https://techpubs.jurassic.nl/library/manuals/2000/007-2859-021/sgi_html/ch09.html ; .../007-2859-001/sgi_html/ch10.html | SGI published manual. Check for a confidentiality banner before citing | 2000 | ARCS monitor commands, OSLoader / SystemPartition / AutoLoad variables, bootp() syntax | Env-var contract that an ARCS boot path expects. Published-manual route, so citable under the repo's rule | Useful reference |
| NetBSD sgimips boot(8) and INSTALL | https://man.netbsd.org/sgimips/boot.8 ; https://cdn.netbsd.org/pub/NetBSD/NetBSD-11.0/sgimips/INSTALL.html | BSD-style (not checked) | NetBSD 11.0 | Disk-boot ARCS vars (systempartition, osloadpartition, osloadfilename, osloadoptions, osloader). Bootloader per machine: ip2xboot (IP22/24), ip3xboot (O2/IP32) | Working example of a non-IRIX OS handed off by ARCS. Useful for what a loader expects from firmware | Useful reference |
| NetBSD sgimips boot code under `sys/arch/sgimips/stand/` | path from memory, not confirmed | BSD-style (not checked) | n/a | ARCS boot loader source | Read for the PROM call sequence. Path unverified | Useful reference (unverified path) |
| agx/arcboot | https://github.com/agx/arcboot | not shown | not shown | Linux bootloader for IP22 and IP32 that reads OSLoadPartition | Example of a loader reading ARCS env vars | Useful reference |
| dsheffie/indysim | https://github.com/dsheffie/indysim | not shown | Snippet only | IP22 simulator that boots IRIX 6.5 and IP22 Linux with its own ARCS blob (henry_arcs.bin) and a synthesized argv/envp. Split from interp_mips | Second independent ARCS implementation. Compare its handoff with the spec. Not an NT path | Useful reference |
| dsheffie/C16H10N2O2 | https://github.com/dsheffie/C16H10N2O2 | not shown | Snippet only | IP28 (Indigo2, R10000) on FPGA, a fork of henry-the-wannabe-ip22-soc. Ships an ARCS shim and boot/console contract | Hardware-side view of the same firmware contract | Useful reference |
| ReactOS port list (wiki) | https://reactos.org/wiki/PC-98 (port table) | GPL (ReactOS) | Page changed about 49 days before the snippet | Port status table lists x86, x64, ARM, PC-98, Xbox and SGI 320/540 (x86). MIPS is not listed | No ReactOS MIPS port to reuse. Freeldr's ARC code is x86 and ARM | Not relevant |

## 3. Microsoft HAL and OEM material for MIPS

| Name | URL | Licence | Date / activity | What it is | How it could help | Rating |
|---|---|---|---|---|---|---|
| NT 4.0 DDK (WinWorld listing) | https://winworldpc.com/product/windows-sdk-ddk/nt-40 | Proprietary Microsoft. Listing shows x86 only | 1996 | DDK. Microsoft's description says it covers x86, Alpha, MIPS, PPC | Public driver headers and docs. Whether it includes HAL sources or HAL build tools is unknown. Check the DDK licence before copying any header | Useful reference (contents unverified) |
| Microsoft resource kit announcement | https://news.microsoft.com/source/1996/10/29/microsoft-announces-resource-kits-for-microsoft-windows-nt-4-0/ | n/a | 1996-10-29 | Press release for resource kits | None for HAL work | Not relevant |
| Windows NT 4.0 Embedded (WinWorld listing) | https://winworldpc.com/product/windows-nt-40/40 | Proprietary Microsoft | Listing undated | Listing reportedly includes Embedded 4.00.1381.204 for Alpha, MIPS, PPC and x86 | Embedded kits were OEM-facing. Could hold OEM tooling. Contents unverified | Useful reference (unverified) |
| HAL development kit / OEM adaptation kit for NT 4 MIPS | none found | n/a | n/a | No public HAL kit or OAK for MIPS turned up | Gap. Assume restricted OEM kits only, until a source says otherwise | Not relevant (gap) |

Microsoft's own HAL names (halmagnum-style, Jazz HAL) were not found in search results.

## 4. Emulators, tools and debugging

| Name | URL | Licence | Date / activity | What it is | How it could help | Rating |
|---|---|---|---|---|---|---|
| tenox7/lemu | https://github.com/tenox7/lemu | GPL-2.0 expected for a QEMU fork (not checked) | 2026. Posts 2026-10-13 and 2026-11-07 | QEMU fork. Machines: Siemens Nixdorf RM200/RM300 (NT 4, RM300 4x R4400 SMP), Magnum Jazz NT 3.1, DEC Jensen, others. Built for AI agents, per its README | Most active NT-on-MIPS work found. Jazz NT 3.1 fixes and RM300 SMP are both relevant. Its README says QEMU does not take AI-written code, so check provenance rules before lifting code | Directly useful (provenance check first) |
| tenox7/qemu branch `jazz` | https://github.com/tenox7/qemu/tree/jazz | QEMU (GPL-2.0) | Oct 2026 per the blog | Jazz/Magnum NT 3.1 branch, the predecessor of LEMU | Diff against upstream magnum/jazz for the Jazz fixes | Useful reference |
| hwinther/lemu | https://github.com/hwinther/lemu | not shown | not dated | LEMU fork: Magnum/Jazz fixes for NT 3.1, RM200C, IBM 40P with S3 for NT 4, DEC Jensen fixes | Second set of Jazz fixes to compare | Useful reference |
| QEMU bug 1884425, "MIPS64EL emu hangs at reboot" | https://bugs.launchpad.net/qemu/+bug/1884425 | n/a | Filed against QEMU 5.0.50 (2020) | Magnum hangs when Setup exits, because QEMU cannot reset the MIPS system. No fix in the snippet. BetaWiki still lists it as open about late 2025 | Our reset path needs this. Status after 2025 is unverified | Useful reference (status unknown) |
| MAME Jazz/Magnum driver (commit 806590e5) | https://git.redump.net/mame/commit/?id=806590e55a6d5bd5a881db21c5587a8dbcf0f94a | MAME (BSD-3-Clause) | Commit date not in snippet | Driver promoted little-endian Magnum to working and checked NT boot. Still-open list includes big-endian RISC/os, EISA and graphics | Second Magnum model to cross-check firmware and NT behaviour. Driver path has moved; the snippet's `src/mame/drivers/jazz.cpp` may be stale | Useful reference |
| BetaWiki "Guide: Installing Windows NT on MIPS" | https://betawiki.net/wiki/Draft:Installing_Windows_NT_on_MIPS | n/a | Draft | Install recipes for QEMU and MAME, MIPSKD use, and known QEMU quirks. Notes the QEMU 8.2 to 10.1 INACCESSIBLE_BOOT_DEVICE window | Test-baseline recipes. Already noted in the prior survey | Useful reference |
| Microsoft KB Q118887, "Remote Debugging of MIPS-Based Computers" (BetaArchive copy) | https://www.betaarchive.com/wiki/index.php/Microsoft_KB_Archive/118887 | Public Microsoft KB | NT 3.1 era | Serial setup for MIPSKD: target enables the debugger, host runs `mipskd`. KERNBASE.DAT stores the kernel base | Serial bring-up procedure for our emulator and later the O2. MIPSKD binary ships on NT media and is not ours to redistribute | Directly useful |
| Supermicro "NT Debugging Overview" | https://www.supermicro.com/wdl/utility/H9.5/hct/docs/ntdebug.htm | not shown | Undated | Text of kd/mipskd options: `_NT_DEBUG_PORT`, `_NT_SYMBOL_PATH`, `-k mips <port> <speed>` | Command syntax for kd on MIPS | Useful reference |
| BetaWiki "Windows NT 3.1 April 1991 build" | https://betawiki.net/wiki/Windows_NT_3.1_April_1991_build | n/a | Build dated early April 1991 | Early Jazz R3000 build. Needs a breakpoint and MIPSKD over a serial link. Runs in a MAME fork (hyenasky, `r3kjazz.cpp`) | Earliest NT MIPS bring-up milestone and debug procedure | Useful reference |
| BetaWiki "Windows NT 3.1 build 239" | https://betawiki.net/wiki/Windows_NT_3.1_build_239 | n/a | Build dated 1991-12-21 | First R4000 NT build found. Needs a custom ARC ROM. Hangs in QEMU, installs in MAME | Early R4000 firmware requirements | Useful reference |

## 5. Reverse engineering and internals write-ups

| Name | URL | Licence | Date / activity | What it is | How it could help | Rating |
|---|---|---|---|---|---|---|
| Virtually Fun (Neozeed) posts | https://virtuallyfun.com/2026/10/13/windows-nt-3-1-mips-on-qemu/ ; https://virtuallyfun.com/2026/11/07/the-ultimate-windows-nt-mips-vm/ | Blog, licence not shown | Oct and Nov 2026 | Jazz NT 3.1 in QEMU. RM300-C NT 4 Server with 4x R4400 SMP. The author says real R4400 boards had at most 2 CPUs and that NT Workstation caps at 2 | SMP expectations and NT 4 boot logs. Author claims are secondary, not hardware evidence | Useful reference |
| BetaWiki NT 4.0 beta pages (builds 1234, 1314) | https://betawiki.net/wiki/Windows_NT_4.0_build_1234 ; https://betawiki.net/wiki/Windows_NT_4.0_build_1314 | n/a | Beta builds in 1996 | Build 1234 saves and restores the full 64-bit register state on exceptions and context switches. Build 1314 is one of the few NT 4 betas for MIPS | Context-switch and FP save contract for a MIPS HAL. Build-level detail | Useful reference |
| PCR layout (KPCR/KIPCR) for NT 4 MIPS | none found in an acceptable source | n/a | n/a | Search turned up only NT5-era or x86 and ARM headers. The mips.h hit above is NT5-era and has unclear provenance | Gap. The PCR offsets must come from our own SDK headers or from measurement | Not relevant (gap) |
| Rairii write-ups on NT MIPS | none found | n/a | n/a | No posts surfaced | Gap | Not relevant (gap) |

## 6. Jazz / Magnum hardware references

| Name | URL | Licence | Date / activity | What it is | How it could help | Rating |
|---|---|---|---|---|---|---|
| Wikipedia, Jazz (computer) | https://en.wikipedia.org/wiki/Jazz_(computer) | CC BY-SA | Article | Jazz is Microsoft-developed for NT. R4000/R4400 with NCR 53C9x SCSI and 16-bit sound. M700 and PICA variants. Links NetBSD/arc and an archived linux-mips Jazz wiki | Starting point and link list | Useful reference |
| linux-mips Jazz wiki (Wayback, 2005) | link given by the Wikipedia article; exact URL not confirmed | n/a | 2005 snapshot | Jazz hardware notes | Unverified. Try the Wayback link from the Wikipedia article | Useful reference (unverified) |
| Acer PICA-61 notes (sensi.org) | https://www.sensi.org/~alecv/mips/acer_pica.html | not shown | Undated | PICA-61 ARC firmware on Jazz. Has an ARC BIOS signature dump. Lists NT install paths (setupldr on the CD) | Firmware observation from a third party. Cite as observation only | Useful reference |
| MIPS R4000 Microprocessor User's Manual, 2nd ed. (Heinrich) | https://techpubs.jurassic.nl/library/manuals/2000/007-2489-001/pdf/007-2489-001.pdf ; https://www.eecg.toronto.edu/~moshovos/ACA/R4000.pdf | SGI/MIPS manual. Check the banner | 2nd ed. | R4000 CPU reference | The CPU contract for our R4000 model | Directly useful |
| Smithsonian, Microsoft Jazz Rev 1 board | https://www.si.edu/object/microsoft-windows-nt-development-board-jazz-rev-1-mips-r4000-processor:nmah_742557 | n/a | Catalogue 2001.0116.01 | Museum record for a physical Jazz rev 1 board | Photos or measurements, if the museum has them. Not checked | Useful reference (unverified contents) |
| Jazz system or chipset hardware reference | none found | n/a | n/a | No Microsoft or MIPS Jazz hardware manual turned up | Gap | Not relevant (gap) |

## 7. Other NT HAL and port work (non-PowerPC)

| Name | URL | Licence | Date / activity | What it is | How it could help | Rating |
|---|---|---|---|---|---|---|
| BetaWiki "Installing Windows NT on DEC Alpha" (draft) | https://betawiki.net/wiki/Draft:Installing_Windows_NT_on_DEC_Alpha | n/a | Draft | QEMU ES40 recipes. Needs Tsunami HAL and drivers for builds before 1855. Says the NT 4 kernel runs past official Alpha coverage by build 1381.1 | A second non-x86 bring-up with a HAL that comes from media, not us | Useful reference |
| ReactOS `halxbox` (Xbox HAL) | https://reactos.org/wiki/Xbox_Port | GPL (ReactOS) | Wiki page; activity not dated | ReactOS HAL for Xbox (x86) | HAL structure for a clean-room ReactOS-style HAL. Not MIPS | Useful reference (x86) |
| Windows on ARM internal history | https://betawiki.net/wiki/Windows_RT | n/a | Background | Microsoft ARM ports from 2003. In Windows 8 on ARM the HAL gained extensions for interrupt controllers and similar parts | HAL extension model, background only. No public NT ARM source | Not relevant |
| Alpha NT HAL reimplementation | none found | n/a | n/a | No open Alpha HAL found | Gap | Not relevant (gap) |
| Xbox and NT 3.5 source leak stories | Neowin news item | n/a | 2020 | Leak news | Excluded (leaked source) | Not relevant (excluded) |

## 8. ARCS vs ARC

Covered in section 2. The points that matter:

- SGI's ARCS is big-endian and is not the ARC spec's little-endian firmware (Nekonomicon and ARC Wikipedia both say so).
- Usable ARCS references are the Linux `sgiarcs.h` header, the NetBSD sgimips loader docs, arcboot, and the SGI PROM manuals.
- No tool found boots non-IRIX NT through SGI ARCS. indysim and C16H10N2O2 boot Linux and IRIX.

## Also seen (already in prior survey; new facts only)

- mmoeller86/SiemensNixdorfMIPSQemu (https://github.com/mmoeller86/SiemensNixdorfMIPSQemu): a QEMU fork titled "An Attempt to Emulate the various Siemens-Nixdorf MIPS Computers to run Microsoft Windows NT". No README or dates in the snippet. Same author has qemu-win-ppc64 and qemu-win-ia64 forks.
- gamozolabs NT4 MIPS post: the blog confirms the NT 4 MIPS ISO has MIPSKD and ntsd/cdb under SUPPORT/DEBUG/MIPS. Source is the 2021 post, not verified here.

## Most useful

1. ARC 1.2 spec (bitsavers, NetBSD mirror): the primary spec for our firmware services.
2. tenox7/lemu: most active NT-MIPS work, Jazz NT 3.1 and RM300 SMP. Check its licence and provenance first.
3. Microsoft KB Q118887 (BetaArchive): the serial MIPSKD bring-up procedure.
4. MAME Jazz/Magnum commit: a second Magnum model to cross-check firmware and NT boot.
5. Linux `arch/mips/fw/arc/identify.c`: the ARC machine-name table for Jazz, PICA and RM200.
6. NetBSD sgimips boot docs and the SGI PROM manuals: a working ARCS env-var contract for a non-IRIX loader.
7. R4000 user manual, 2nd ed.: the CPU contract for our model.
8. BetaWiki NT 3.1 build 239 and April 1991 build: early R4000 bring-up milestones and failure modes.
9. QEMU bug 1884425: the warm-reset hang on the magnum path. Check its current status before relying on it.
10. NetBSD arc source (`sys/arch/arc/arc`: c_magnum.c, c_jazz_eisa.c, p_ms_jazz.c): Jazz machine init to read. Check file licences.

## Gaps

- No public HAL kit or OEM adaptation kit for MIPS found.
- No NT 4 MIPS PCR or KPCR offsets found from an acceptable source.
- No Jazz chipset hardware manual found.
- No hobbyist SGI NT work found for 2024 to 2026.
- Rairii write-ups were not found.
