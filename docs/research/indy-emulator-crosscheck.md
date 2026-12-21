# Indy emulator cross-check: which iris changes other emulators share

[Research index](../README.md) · [iris changes the Indy NT route depends on](../status/iris-dependencies.md)

2026-12-20. Question: of the iris changes our Indy NT route relies on, which reflect real Indy behaviour and which are iris-specific? Method: ask other Indy emulators, written independently of iris, what they do for each behaviour, by reading their source and by running a small bare-metal probe and our images where the emulator would boot them. Nothing here ran on real hardware. Agreement between emulators is weak evidence: they are all written from the same public manuals and Linux and NetBSD drivers. It counts only where an emulator's author had to decide the behaviour for a guest we do not run. The emulators' source was read for facts only; nothing was copied.

## Result

- No emulator models a little-endian Indy CPU. Five were checked: MAME, SiliconGhost, geoffroyvergne/irix-emu, dsheffie/indysim and SGIEmu. The EEROM byte-order switch, the little-endian CPU, the GIO byte steering and the snapshot change therefore stay unconfirmed by any emulator. They rest on the MC specification and the R4000 manual (the ratings in the dependency table stand). They are also not contradicted.
- Two changes are corroborated by an independent emulator: `cpu-unaligned-badvaddr` (SiliconGhost and SGIEmu store the effective address, as the R4000 manual says) and `mc-register-word-address` (SiliconGhost makes the register word odd for a big-endian CPU and even once CPUCTRL0 LITTLE is set, and faults on the other word).
- `hpc3-dma-endian` is real in kind: three emulators have a SCSI channel endian bit that changes byte packing. They disagree on the pattern, so the rating stays inferred. Nobody implements the descriptor endian bit.
- `ppmem-low-alias`: all five have the low alias. They split on a bank configured at physical 0 (two let the alias win, one lets the bank win, two do not decide it), so the emulators cannot settle the open question. The change is a consistency fix, as the dependency table says.
- `ps2-keyboard-reset`: the four emulators that implement the keyboard in software all leave scanning enabled after Reset. MAME runs the keyboard's own firmware, whose dump we do not hold, so it could not be observed.
- MAME's Indy is not usable as a referee on this bench until the keyboard-controller and keyboard ROM dumps are supplied (below). SiliconGhost booted IRIX 6.5.22 to its login prompt and is the only one that could run our images.

## What ran and what did not

| Emulator (revision) | IRIX 6.5.22 baseline | Our routes | Bare-metal probe | Source reviewed |
|---|---|---|---|---|
| MAME 0.289 (`f34f025`), built for the four SGI drivers only | Did not boot: SGI's PROM stops at "PC keyboard/mouse controller diagnostic FAILED" and loops on "Cannot connect to keyboard". MAME needs three firmware dumps (the 8042 controller ROM, the keyboard MCU ROM and one alternative); none is on the bench and I did not fetch third-party firmware. With zero-filled stand-ins the PROM never reaches the boot menu | Not run: every route starts in SGI's PROM, which never gets past that diagnostic | Ran, interpreter and DRC identical | Read |
| SiliconGhost (`6d55f8a`) | Booted to the login prompt, serial console, 128 MB, our stock PROM, one raw disk | Stage route: ran to the CPU flip and stopped there (below). Little-endian PROM image: SGI's big-endian half runs, as it must with a big-endian CPU. IRIX-to-NT switch: not run | Ran | Read |
| irix-emu (`e74062d`) | Not run: its build fetches SDL3 over the network and has no SDL-free binary | Not run | Not run | Read |
| indysim (`d6f4a44`) | Not run: needs clang 20 and the author's own PROM image | Not run | Not run | Read |
| SGIEmu (`478eb7c`) | Not run: Windows only | Not run | Not run | Read |

Also not run on any emulator: NT Setup from the chain loader, the little-endian PROM route to the desktop, and the IRIX-to-NT switch. All three need a little-endian CPU after the flip, which no emulator provides, so a run could only repeat the stop shown for SiliconGhost.

### The SiliconGhost runs

- IRIX: the prompt comes up with the stock PROM, no hooks. The serial log is in the evidence folder.
- Stage route (SGI's PROM plus our stub): with 128 MB the stub's staging write hit unmapped memory and the PROM panicked on a bus error; it expects two 128 MB banks, so the run below used 256 MB. The PROM boots the stub from our volume-header disk, the stub reads the layer and prints `MEMCFG, then the PROM flip to little-endian`. SiliconGhost then logs `bank 1 configured outside the memory windows (00000000 + 128 MiB); ignored` (the stub moving a bank to physical 0) and restarts the CPU, which stays big-endian. SGI's PROM runs again and prints nothing further in the 110 seconds allowed; when the window closed the CPU was in the PROM's serial status wait. The layer never starts.
- Little-endian PROM image (`ip24-dual.bin`): with no disk the SGI half shows its System Maintenance menu. With our stub disk it follows the same path as the stage route. Config.BE stays set, so the little-endian half is never entered.

## Behaviour by emulator

"Agrees", "disagrees" and "not modelled" are against the iris behaviour in the dependency table. File and line cites are in the next section.

| Behaviour (iris change) | iris with our changes | MAME | SiliconGhost | irix-emu | indysim | SGIEmu |
|---|---|---|---|---|---|---|
| Little-endian CPU through the EEROM word and `WR_ST` (`mc-eerom-byte-order`, `cpu-little-endian`) | Implemented | Not modelled: CPU byte order is fixed when the device is built; `WR_ST` does nothing (probe: execution continued) | Not modelled: `WR_ST` restarts the CPU only and it stays big-endian (probe: restarted at the reset vector). The EEPROM is modelled but not read at reset | Not modelled: bits 16 and 18 only log a warning once | Not modelled: latch only | Not modelled: latch only |
| MC register word follows CPUCTRL0 LITTLE, wrong word faults (`mc-register-word-address`) | Wrong-word access is an error | Disagrees: both words reach the same register | Agrees: odd word for big-endian, even for LITTLE, the other is a bus error (probe: odd-word read after LITTLE took a data bus error). Defect: its even-word read then returned 0, not CPUCTRL0 | Not modelled | Not modelled | Not modelled |
| GIO and CPU bus byte steering by LITTLE (`gio-byte-order-steering`, `snapshot-little-endian`) | Steers sub-doubleword cycles | Not modelled (probe: RAM and PROM bytes unchanged with the bit set) | Not modelled (probe: RAM bytes unchanged) | Not modelled | Not modelled; lane steering is per device, Newport only | Not modelled |
| HPC3 SCSI channel endian bit (`hpc3-dma-endian`) | Bit governs byte packing | Models it; on a little-endian host the bit set gives byte address XOR 3, and the pattern follows the host's byte order | Models it: bit set gives byte address XOR 7; Ethernet bit 8 likewise | Models it: bit set gives byte address XOR 3 | Not modelled | Not modelled |
| HPC3 descriptor endian bit (MISC) | Implemented | Stored and logged only | Stored only | Not interpreted | Not modelled | Not modelled |
| Keyboard after Reset (`ps2-keyboard-reset`) | Scanning stays enabled | Firmware-driven; not observed (ROM dumps missing) | Agrees; F5 and F4 do nothing | Agrees (Reset and F6) | Agrees (Reset and F6) | Agrees |
| Unaligned access fault address (`cpu-unaligned-badvaddr`) | Effective address | Disagrees: LWL, LWR, LDL, LDR, SWL, SWR, SDL, SDR report the aligned address (probe); misaligned LW and SW raise no address error at all | Agrees in every case (probe), including AdEL and AdES for misaligned LW and SW | Partly: partial loads and SWR, SDR use the aligned address, SWL and SDL and ordinary misaligned accesses are exact | Partly: TLB faults exact; misaligned LW and SW raise AdEL and AdES without writing BadVAddr | Agrees |
| Low alias of the first 512 KiB (`ppmem-low-alias`) | One memory at both addresses | Agrees (probe: a write at 0x08000000 reads back at 0 and the reverse) | Agrees (probe) | Agrees | Agrees (fixed) | Agrees |
| Bank configured at physical 0 against the alias | Unknown, rated approximation | The bank wins and is separate memory (probe, with a second bank fitted); order-dependent in the code | The bank is ignored, the alias stays (probe and the stage-route log) | Decided by bank order | Not modelled | The alias wins |
| Z85C30 local loopback (`z85c30-local-loopback`) | Implemented | Agrees (source); the other four were not read for this | Not read | Not read | Not read | Not read |

`prom-patch` and `monitor-ps2-key-ioc-raise` are tooling and have no emulator counterpart.

## Verdict per iris change

- **Corroborated by an independent emulator, so not iris-specific:** `cpu-unaligned-badvaddr`, `mc-register-word-address`, and the existence (not the pattern) of the HPC3 SCSI endian bit. MAME's aligned BadVAddr is the same behaviour iris had before the fix; the manual and two emulators say the effective address.
- **Not modelled anywhere, so unconfirmed and uncontradicted:** `mc-eerom-byte-order`, `cpu-little-endian`, `gio-byte-order-steering`, `snapshot-little-endian`, the descriptor endian bit. Only NT's little-endian mode needs them, so no other guest or emulator tests them. They are model features, not model quirks, and the existing ratings stand.
- **Consistent with the emulators that model it, but not evidence:** `ps2-keyboard-reset` (four software keyboards stay enabled after Reset and F6; SiliconGhost also ignores F5 and F4), `z85c30-local-loopback` (MAME also models the mode).
- **No independent answer:** a bank at physical 0 against the alias. The five emulators split, which agrees with the dependency table's "unknown". It also means the stage route's trick of moving a bank to physical 0 only works on an emulator that accepts it (iris and MAME would; SiliconGhost ignores the bank, so the route cannot run there). The little-endian PROM route needs no such bank move.

## Probe results

A small big-endian MIPS program, run as the boot ROM on MAME and as a bare-metal ELF on SiliconGhost. It writes the bank registers, tests the alias, takes seven faults (five unaligned partial accesses on an unmapped page, then misaligned LW and SW), sets CPUCTRL0 LITTLE, reads the register at both words, checks RAM byte order, and sets `WR_ST`. Observed:

| Check | MAME (interpreter and DRC) | SiliconGhost |
|---|---|---|
| Alias write at 0x08000000 read at 0 | seen | seen |
| Write through the alias seen in the main bank | yes | yes |
| LDL at 0x400003, BadVAddr | 0x400000 | 0x400003 |
| LWL at 0x400001, BadVAddr | 0x400000 | 0x400001 |
| LWR at 0x400002, BadVAddr | 0x400000 | 0x400002 |
| SDL at 0x400005, BadVAddr | 0x400000 | 0x400005 |
| SWR at 0x400006, BadVAddr | 0x400004 | 0x400006 |
| Misaligned LW and SW | no exception | AdEL and AdES, exact address |
| CPUCTRL0 after reset (before PROM) | 0 | 0x00100012 |
| Read at the odd word after LITTLE | value | data bus error |
| Read at the even word after LITTLE | value | 0, no fault |
| Bytes of 0x01020304 after LITTLE | 1 and 4, big-endian | 1 and 4, big-endian |
| `WR_ST` | execution continued | CPU restarted, stayed big-endian |
| Bank at 0 against alias | bank wins (second bank fitted) | alias stays, bank ignored |

The probe, its build script and the logs are in the evidence folder.

## Where the emulators cite

Revisions as in the first table. Paths are inside each project's `src`. Line numbers are for those revisions.

**MAME** (`devices/cpu/mips`, `mame/sgi`)
- CPU byte order fixed at construction: `mips3.h:690` (`R4400BE` built with `ENDIANNESS_BIG`), `mips3com.cpp:276-280` (Config.BE from the build). `SR_RE` is defined and unused: `mips3com.h:142`. The Indy drivers use only the big-endian types: `indy_indigo2.cpp:385,396,407,417`.
- MC registers: CPUCTRL0 stored whole and nothing reads LITTLE: `mc.cpp:125-126` (reset 0), `335-342` (read), `512-519` (write); both register words alias because the switch is on `offset & ~1`. The EEPROM read masks the data bit and says why: `mc.cpp:354-358`; one EEPROM device serves the MC and the HPC3: `indy_indigo2.cpp:301,342-345,355`.
- HPC3: SCSI endian bit `hpc3.cpp:428`, byte addressing `1015-1017` (the `BYTE4_XOR_BE` and `_LE` helpers, so the result depends on the host); MISC stored with the log text "DMA descriptors are little endian" `1055-1059`; Ethernet `RXC_LE`, `TXC_LE` defined and unused `hpc3.h:232,250`.
- Alias: `mc.cpp:746-813`; installed only for a bank whose base is 0x08000000 (`771`, `811`); a later install at 0 covers it.
- Partial accesses align the address before the access: `mips3drc.cpp:1736-1795` (`~3` and `~7`), interpreter `mips3.cpp:5646-5655`. No misalignment check in the memory accessors.
- Keyboard: `mame/sgi/ioc2.cpp:94-114`, `devices/machine/at_keybc.cpp:112-118`, `devices/bus/pc_kbd/msnat.cpp:202-205`, all ROM-backed. Loopback: `devices/machine/z80scc.cpp:1205,2251`.

**SiliconGhost** (`machine/ip22`, `devices`, `cpu/r4000`)
- Register word: `mc.h:132`; faults on the wrong word `mc.cpp:184-186,200-202`. The register table is keyed by the odd offset, so the even-word read after LITTLE finds no register and returns 0 (`mc.cpp:251-257`).
- `WR_ST`: `mc.cpp:272-279` raises a CPU-only restart, `indy.cpp:473-477` applies it, `r4000.cpp:203,294`. The EEPROM: `mc.cpp:228,293`.
- HPC3: SCSI bit `hpc3.cpp:38,640-647`; Ethernet `76,257,283,296`; MISC `923`; PBUS audio only `56,470`.
- Bank ignored outside the windows `mc.cpp:415-424`; alias `445-452`.
- Keyboard: `devices/kbc8042.cpp:187-199,260-268`. BadVAddr: `cpu/r4000/r4000.cpp:1055-1068,1413-1433,1448-1476`.

**irix-emu**: CPUCTRL0 `MemoryController.cpp:24,239-244`; Config.BE read-only `R5000.cpp:54-64`; SCSI endian `Hpc3.hpp:71`, `Hpc3.cpp:83-122`; keyboard `Kbc8042.cpp:243-252`; partial loads `R5000Execute.cpp:219-225,267`, ordinary accesses `157-180`, `R5000.cpp:517`; alias `MemoryController.cpp:527-561`.

**indysim**: `sgi_mc.cc:88-92,156-182,283-286`; `interpret.hh:14`; keyboard `sgi_ps2.cc:194-208`; faults `interpret.cc:469-477,803-804,2034`; alias `sparse_mem.hh:141-144`; Newport steering `sgi_newport.cc:565-599`.

**SGIEmu**: `mc.c:169-199,206,248-255`; `r4k_cp0.c:136-138,293-296`; `hpc3.c:41-65`; keyboard `kbc8042.c:72-111`; faults `r4k.c:63-76`, `r4k_mmu.c:95-125,192-216`.

The cites for irix-emu, indysim and SGIEmu, and the SiliconGhost cites not in `mc.cpp`, `hpc3.cpp:38-76,640-647` or `kbc8042.cpp`, come from a read-only source review. I spot-checked them and did not re-read every one.

## Faults in the other emulators

Reported, not fixed.

- MAME: BadVAddr is the aligned address for partial loads and stores; misaligned LW and SW raise no address error; both MC register words reach one register; the MC and HPC3 share one EEPROM device; the HPC3 descriptor and Ethernet endian bits do nothing; the SCSI endian handling depends on the host's byte order; `WR_ST` is ignored.
- SiliconGhost: the even-word register read after LITTLE returns 0 for CPUCTRL0 because the table is keyed by the odd word; a bank configured at physical 0 is dropped.
- irix-emu: partial loads and SWR, SDR use the aligned address; CPUCTRL0 bits 16 and 18 only warn.
- indysim: misaligned LW and SW raise the exception without writing BadVAddr.

## Corrections to earlier notes

- The emulator survey gives the MC little-endian bit as bit 17 (0x20000, "Linux LENDIAN"). `crates/mc/src/lib.rs` has `LITTLE = 1 << 18` (0x40000), citing the MC specification and NetBSD, and SiliconGhost tests bit 18. `WR_ST` is bit 16 and `WRST` bit 19. I did not check Linux; do not reuse the survey's bit number.
- The survey says no emulator models the MC little-endian bit. Verified for byte order against MAME's source and the others. Not true of the register word: SiliconGhost uses the bit to pick it.

## Method and limits

- Containers only; MAME built with `SOURCES=src/mame/sgi/indy_indigo2.cpp`, SiliconGhost with CMake, SDL and the network stack off. MAME's keyboard ROM stand-ins were zero-filled, which is why its PROM stops.
- IRIX disk, PROM and the volume-header disk (built with `tools/vhdisk` from this tree's stub and layer) came from the test bench and are not committed.
- SiliconGhost ran with `--timing free` and each run was cut at 110 seconds, so the stage-route stop is a stop within that window, not a proven hang.
- The probe stands in for a guest test. It checks what each emulator does, not what the hardware does.
