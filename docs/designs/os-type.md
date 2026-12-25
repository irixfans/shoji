# os_type: choosing the byte-order mode on SGI machines

Status: binding design, confirmed by the owner on 2026-12-03 ([D-0039](../decisions/D-0039-os-type.md)), with the command names and the start after a switch settled on 2026-12-04 ([program plan](../plans/program.md#decisions-of-2026-12-04)). Built so far: NT's side on the Origin 200 and Origin 300 (the HALs' `os_type` byte and the `osmode.exe` tool, model runs of 2026-12-04, ip27 and ip35 notebooks) and the CPU PROMs' early check behind the `os-type` cargo feature; the PROM rows and the other checks are not. It replaces every `osmode` passage in the boot UX draft (`docs/designs/boot-ux-draft.md` on branch `boot-ux`), [setup-media-and-disks section 5.1](setup-media-and-disks.md#51-the-os-choice-one-variable-sticky-set-with-setenv) and [authentic-firmware sections 11.6 and 12.4](authentic-firmware.md#116-decisions), and the `boot ... nt` and Return to IRIX controls of [D-0031](../decisions/D-0031-two-firmwares-alpha-style.md). The walkthrough and comparison page on branch `boot-ux-walk` show it as screens.

Each fact carries one of the six ratings of QEMU's SGI manual pages: **established** (read in a primary source), **observed** (seen in an emulator run or a read of a shipped binary; an emulator run shows what the model did, not the hardware), **software expectation** (what the software is written to rely on), **inferred**, **approximation**, **unknown**. Sections say which of their statements are facts, which are the design, and which are open.

## 1. What the user sees

IRIX, Linux and the BSDs run big-endian on these machines, and Windows NT runs little-endian (established: Linux `arch/mips/Kconfig` selects only `SYS_SUPPORTS_BIG_ENDIAN` for every SGI board). The processor takes its byte order at reset from a hardware setting, so a change of mode costs one restart. Our firmware holds both halves: SGI's PROM rebuilt big-endian, and the same source built little-endian with the ARC layer NT needs ([D-0031](../decisions/D-0031-two-firmwares-alpha-style.md)).

One stored setting, `os_type`, names the mode the machine should run. Both halves read it early in each start and, if it disagrees with the running byte order, flip the hardware setting and restart once. As on DEC's Alpha, where SRM's `os_type` decides whether AlphaBIOS starts (Compaq EK-DS10S-CR.B01, section 2.19.11), either side can change it:

```
>> printenv os_type
os_type=irix
>> setenv os_type nt
>> (reset)
os_type is "nt" and this machine started in IRIX mode.
Switching to Windows NT mode and restarting...
```

Menu shortcuts set it in one key. A one-time override boots the other side once and leaves it unchanged, as Alpha's `alphabios` command and Halt button did. NT, IRIX, Linux and OpenBSD can set it from inside the running system (section 8).

## 2. The rule for our PROMs: stock build and ship build

Design.

- Every rebuilt PROM builds twice. The **stock build** is identical to SGI's PROM in behaviour, and CI proves it by comparing its run with SGI's ([D-0026](../decisions/D-0026-one-to-one-means-behavioural.md)). The **ship build** is the stock build plus declared features, each behind a build switch.
- `os_type` is the first ship-build feature: its table row, the early check, the menu shortcuts and the override command. The boot art of [D-0027](../decisions/D-0027-boot-badge-variant-7.md) is another.
- So the big-endian half may carry `os_type` in the ship build. The stock build never does.

## 3. The variable

Design, except where rated.

| Property | Value |
|---|---|
| Name | `os_type`, matched without regard to case, as the PROM matches every name (observed for the O2's lookup, spec-fw-env) |
| What you type | `irix` or `nt` |
| What is stored | one byte: `0` means irix, `1` means nt. One byte fits every store, the Indigo2's 256-byte EEPROM included |
| Kind | a static variable the ship-build PROM knows: a new row in each machine's own variable table, next to `AutoLoad` and `TimeZone` |
| Commands | the PROM's normal `setenv`, `printenv` and `resetenv`. No `-p`, no special `setenv` path, no area for dynamic names |
| Default | `irix` (`0`). `resetenv` returns it to `irix` |
| Other values | `setenv` refuses any text but `irix` or `nt` and leaves the byte unchanged. A stored byte other than `0` or `1` reads as `irix` |

Why a row is needed (facts):

- prom(1M), IRIX 6.5.30: the PROM stores only "some environment variables (those that are important and unlikely to change frequently)" in NVRAM. **Established.**
- On QEMU's Origin 300 with SGI's PROM 6.210, `setenv -p testvar 1` was gone after a reset, and no store held the string. `setenv -p TimeZone EST5EDT` changed exactly the three differing bytes at `0x31d` to `0x321` and the checksum byte at `0x4bc`. **Observed** ([ip35-nvram](#sources)).
- On the O2, `setenv -p` stores an unknown name only until the next save of any other variable drops it (spec-fw-env, `env_save`). **Established** by reading the stock code and replaying it.
- nvram(1M): `nvram` "can not be used to define new variables". **Established.**

The byte with a translation to and from `irix` and `nt` is a new kind of row. The IP27 table holds only text rows today (`crates/arcfw/src/env.rs`), so each machine's table code gains one small enumerated-row case. That is part of the feature, not a change to `setenv`'s logic.

## 4. Per machine

| Machine | Store and slot (design) | What the firmware flips | Facts and ratings |
|---|---|---|---|
| Origin 200, 2000, Onyx2 (IP27) and Origin 300, 350, Fuel, Tezro, Onyx 350 (IP35) | One new row in the shared Timekeeper NVRAM table, at the same offset on both families. Proposed offset `0x7c00`: inside the checksummed range (`0x0e` to `0x7fd0`), in a region the stock PROM left zero, away from IRIX's cell at `0x3883`, and inside the top 2 KiB of the window in case the Fuel's part is 2 KiB. The table's revision byte stays 4 | Bit 15 of the node flash mode word at `+0x64`, then a cold reset. IRIX to NT clears the bit (program only). NT to IRIX sets it, which erases flash sector 0 ([D-0032](../decisions/D-0032-flash-erase-safety.md)) | Both families run the same table, revision 4 at `0x0e`, checksum at `0x4bc`, rows from `console` at `0x0f` to `tg0mode` at `0x3905`: **observed** on the IP35 model, row for row against shoji's IP27 table. The range `0x3928` to `0x7e45` stayed zero through three boots, and the Fuel's store has the same run: **observed** on the Origin 300 and Fuel models. The Origin 200 model's run, `0x3925` to `0x7e46`, after three boots: **observed**. Neither PROM's `init`, `resetenv`, `erasenvram` or reinitialise touched `0x7c00` in a marker run (section 10): **observed**. IRIX's leap-cycle cell at `0x3883`: **software expectation** (QEMU's timekeeper page). The Fuel's part is a DS1742W, 2 KiB: **observed** in one board photograph; how the PROM's table lives on it: **unknown**. Replay of the mode word at cold reset: **inferred** ([D-0025](../decisions/D-0025-origin-latch-modelled-as-replay.md)) |
| O2 (IP32) | A row in the flash `env` defaults table, `os_type`, default `irix` | Nothing. The byte order comes from the CPU module's mode PROM, which firmware cannot write. `os_type` records the choice, and the firmware tells the user to set the module, until the planned mode-PROM emulator ([authentic-firmware 11.8](authentic-firmware.md#118-o2-choosing-the-byte-order-from-the-running-machine)) exists | No firmware write path to the module PROM: **established** (CRIME 1.5 has no pin for it) |
| Indy (IP24) | A row in the 256-byte table in DS1386 battery RAM, for example the spare bytes at offset 242 if IRIX does not use them | CPU-board EEPROM word 0 (mask `0x8400`, with a timeout added to the stock write loop), then a `WR_ST` restart | The table lives in DS1386 battery RAM: **observed** (iris, Linux `ip22-nvram.c` reads it through HPC3 `bbram`). The 8 bytes at 242 labelled free inside the checksummed area: **observed** in the table; whether IRIX uses them: **unknown**. The EEPROM write path: **established**. That `WR_ST` re-reads the EEPROM: **software expectation**; whether it reloads the `LITTLE` bit: **unknown** |
| Indigo2 (IP22) | Byte 242 of the 256-byte settings table in the HPC3's 93CS56 (128 words, high byte first; bytes 242 to 249 are free on both boards) | As the Indy | The EEPROM and its size: **established** (Linux `ip22-nvram.c`). The free bytes and the write order (EWEN, WRITE, ready poll, EWDS): **established** (chips `platforms/ip22/prom-environment.md`). That IRIX never uses byte 242: **unknown** |
| Octane (IP30) | None | None. `setenv os_type` is refused with one line: there is no firmware path | No firmware route changes the Octane's byte order: **inferred**, and the Octane is emulator-only ([D-0013](../decisions/D-0013-octane-emulator-only.md)) |

How the IP27 and IP35 row behaves under SGI's own code (inferred, checkable):

- The stock PROM's checksum covers every byte from `0x0e` up to `0x7fd1` except `0x4bc` and `0x46f` (observed on the IP35 model; the same rule as `Ip27Nvram::checksum`). A byte we write with the checksum updated is valid to a stock PROM and to IRIX, which therefore do not reinitialise.
- The revision byte stays 4, so a stock PROM sees its own layout.
- The stock PROMs do not reset the byte. On the models, `resetenv`, a reinitialise (bad checksum or revision 0) and `erasenvram` wrote nothing past `0x3924` on the IP27 or `0x3938` on the IP35 (`erasenvram` reached `0x3925` and `0x3939`) and left `0x7c00` as it was (**observed**, section 10). So the ship build's own reset and reinitialise paths must set the row to irix, or `resetenv` would leave `nt` behind.
- What a changed node-board serial does to the store is still **unknown**: no input I tried made the PROM see one (section 10).

## 5. The early check

Design.

Each half runs the check once per start, at the first point the store can be read, before the menu and before autoboot:

| Machine | Earliest point |
|---|---|
| IP27, IP35 | after I/O discovery: the Timekeeper sits on the I/O board's byte bus (IOC3 or IOC4 at `+0x80000`, **established** for the IP27 window, **approximation** for the IP35 parts in QEMU), so the check runs ahead of the menu, not at the reset vector |
| Indy, Indigo2 | early in POST: the DS1386 and EEPROM hang off HPC3 (**inferred**) |
| O2 | after `env_init` and the init chain (display, services, memory map) and the power-on message, just before autoboot (as built, `ip32/prom/firmware/src/start.rs`; the environment is readable from `env_init` on, **established**, spec-fw-env) |

What it does:

| State | Action | What the user sees |
|---|---|---|
| `os_type` matches the running byte order | nothing | the normal start |
| differs, first attempt this power-on | flip the hardware setting, mark the attempt, restart | `Switching to Windows NT mode and restarting...` |
| differs, attempt already marked | stop at the menu, no restart | why, and two ways out: power off and on, or `setenv os_type` to the running mode |
| the PROM reinitialised its store this start | set `os_type` to the running mode, carry on | a warning that the stored type was lost |
| a one-time override is marked | skip the check once, clear the mark | nothing extra |
| the machine cannot flip (O2) | carry on in the running mode | what to change on the CPU module |
| the flash write's safety checks refuse ([D-0032](../decisions/D-0032-flash-erase-safety.md)) | stop at the menu, write nothing | the refusal's reason |

The start that follows a flip the firmware made itself skips the full memory test and keeps the five-second Esc wait, so the menu stays reachable for recovery (owner, 2026-12-04). The attempt mark tells the PROM which start that is. A power-on start and every other reset run the full test, as stock does.

The attempt mark and the override mark must survive the restart the firmware issues and clear at power-off. Candidates: on the IP27, the processor-interface flag the stock PROM uses across its own Hub reset (**inferred** to survive); on the Indy, RAM, which `WR_ST` keeps (**observed** in iris); on the IP35, unknown. Which reset re-latches the IP35's byte order is **unknown** (RE-7), so a first attempt there may land in the stop row and ask for a power cycle.

## 6. Controls

Design.

- **`setenv os_type irix|nt`**, then a reset. Works in every ship build. It is also the recovery path.
- **Menu shortcuts.** The big-endian half's System Maintenance Menu gains `Restart in Windows NT mode`, the little-endian half's gains `Restart in IRIX mode`. Each sets `os_type`, flips the hardware setting itself and restarts once. On the Origins, `Restart in IRIX mode` asks for Enter before the flash erase. NT's own tool (section 8) asks first, so the firmware does not ask again after it.
- **One-time override.** A command in each half's command monitor boots the other side once and leaves `os_type` as it is. The commands are `nt` in the big-endian (SGI) half and `irix` in the little-endian half (owner, 2026-12-04), short like Alpha's `alphabios`. The command flips the hardware setting, sets the override mark and restarts. At the next start after that visit the check sees the disagreement and switches back. On the Origins a one-time NT visit therefore costs the flash erase on the way back, a cost Alpha never paid because its byte order never changed. The return warns but cannot ask, since nobody may be at the console. No key can be held at power-on instead: the console comes up after I/O discovery on the Origins and after POST on the Indy and O2 (authentic-firmware 12.2).
- `nt` was also the name of the interim volume-header program that commits the switch from SGI's stock PROM ([chain-load 3.1](chain-load.md#31-what-the-shim-does-in-order)). That program stays only while a machine's big-endian slot still holds SGI's binary, which has no `os_type`.

## 7. Named entries in big-endian mode

Design, optional ship-build feature.

SGI's Visual Workstation PROM kept one named section per OS, each with its own `OSLoader`, `OSLoadFilename`, `OSLoadPartition` and `OSLoadOptions`, chosen at the start-up menu (**observed**, one community tutorial; SGI's firmware guide 007-4225-001 not read). The big-endian half may do the same: `Start System` lists the entries and boots the default after a countdown, so IRIX, Linux and OpenBSD can share a machine without retyping `OSLoader`. The entries are new rows too, so they go only where the store has room: the IP27 and IP35 NVRAM and the O2's flash `env` segment, not the Indy's or Indigo2's 256 bytes. NT is never an entry: the mode is a separate choice. `OSLoader` alone stays the stock behaviour.

## 8. Switching from inside each OS

Design, with the facts each route rests on. Every route writes `os_type` in NVRAM directly; there are no request files on disk.

| OS | Route | What we build | Facts |
|---|---|---|---|
| Windows NT | A `Restart in IRIX mode` tool calls `NtSetSystemEnvironmentValue("os_type", "irix")` and restarts. Our HAL's `HalSetEnvironmentVariable` writes the row itself and does not call the firmware | Grow today's `osmode.exe` into the tool. Origin 200/2000: a row in `ip27/hal/src/bootvars.rs`, which already writes table rows through `Ip27Nvram` with the PROM's checksum. Origin 300 family: a Timekeeper store in the IP35 HAL, byte accesses at offset XOR 3, which the HAL lacks today | The NT tool, the HAL and the round trip ran once on the Origin 300 model, with a RAM page as the store (`origin300-return`, 2026-11-29): **observed**. `bootvars.rs` writing IP27 rows: **observed** in code and its host tests. The IP35 HAL reads the clock through `m48t35::Lanes(b, 3)`: **observed** on the model for clock bytes; data bytes through the same lanes: **inferred**, on silicon **unknown**. Shipped HALs write NVRAM themselves rather than calling the ARC vector: **observed** (Jazz trace, arcs-vs-nt-arc 6.2) |
| Linux | A small NVRAM driver or tool of ours that writes the byte and the checksum | the driver or tool | Mainline Linux exposes none of these bytes: `ip22-nvram.c` only reads, `rtc-m48t35.c` has no NVRAM interface, and there is no ARC set call (only `ArcGetEnvironmentVariable`, on IP22 and IP32): **established** at `db2ddb87` |
| OpenBSD | The same, for OpenBSD | the driver or tool | `dsrtc.c` maps only the clock subregion: **established** on the `sgi-is-alive-at-7.9` branch |
| IRIX | `nvram os_type nt` if IRIX's kernel lets `nvram` reach the row; otherwise a small IRIX tool named `os_type` that writes the byte and the checksum (name: owner, 2026-12-04). IRIX-side code is allowed where a feature needs it (owner, 2026-12-03) | possibly the `os_type` tool | nvram(1M) sets only names already defined: **established**. Whether IRIX's kernel asks the PROM or keeps its own table: **unknown**; one run per family on the model settles it. How an IRIX program would reach the NVRAM window: **unknown** |
| NetBSD | as Linux, if wanted | the driver or tool | NetBSD runs on the Indy, Indigo2 and O2 only (NetBSD's sgimips port page) |

## 9. Order of work

- **First: the Origins.** Their CPU PROM rebuilds are complete, so the ship-build row, the early check, the shortcuts and the override go into the IP27 and IP35 rebuilds, with the HAL's row writes.
- **The O2.** Its rebuild is complete too. There the row only records the choice and prints the module instruction. Built 2026-12-06 in the ship build of both byte orders and run on the model by `o2-prom-dualboot` ([windo2 notebook](../notebooks/windo2.md)). `o2-prom-irix` boots the big-endian half into IRIX 6.5.30 from the published disk, with the byte order chosen by the harness (an approximation); the switch from IRIX back to NT is `o2-prom-dualboot`'s NT half, a fresh start, because nothing in IRIX writes `os_type` here yet.
- **The Indy and Indigo2.** `os_type` is SGI's own OSLoader field (offset 52, 18 bytes) in the 256-byte settings table: `nt` means NT, anything else IRIX, and NT's write of `irix` stores `sash`. The table, checksum (data first, checksum last), EEPROM write and restart are in `ip22/prom/src/ostype.rs` and the HAL's `ip22/hal/src/ostype.rs`, which agree on one block (host tests). SGI's half is unpatched: its automatic boot loads what SystemPartition and OSLoader name, so with OSLoader `nt` it loads the program `nt` from the volume header (`chainload/ip22/src/nt.rs`), which calls SGI's own flip routine and restarts little-endian; with `sash` it boots IRIX as it always did. The little-endian half runs the check from `le.rs` and flips back to big-endian when OSLoader is not `nt`. The Indy's checks `indy-os-type` and `indy-return` boot each direction on iris, which models the EEROM and `WR_ST`; a real CPU board has not been tried. The Indigo2 keeps the same table in the HPC3's 93CS56 (`indigo2-os-type` and `indigo2-return`). Byte 242 is no longer used.
- **The Octane** gets the one-line refusal.

## 10. Open, and checkable on the model

Each is a question a model run or a reading answers; none needs hardware.

1. Whether a changed node-board serial, `resetenv` or the PROM's NVRAM erase (`erasenvram`) touches the chosen bytes. The IP35 PROM writes an inventory with board serials at `0x14c0` to `0x155a`, and QEMU says it starts the NVRAM afresh when the node board's serial changes (unrated there). **Settled on the model for `resetenv`, `init`, `erasenvram` and a bad checksum or revision 0; not settled for the serial.** With SGI's PROM 6.156 (Origin 200) and 6.210 (Origin 300, and the Fuel for the serial runs), a marker at `0x7c00` and 28 canary bytes through the zero region survived all four unchanged; `resetenv` and the reinitialise wrote nothing past `0x3924` on the IP27 or `0x3938` on the IP35, and `erasenvram` zeroes `0x0e` through `0x3925` (IP27) or `0x3939` (IP35), sets revision and checksum to `0` and leaves `0x7c00`. The IP27 repairs a wrong checksum silently, the IP35 prints a message and rewrites its rows. For the serial: the model's `brick-serial` setting (`-global sgi-l1.brick-serial`) does not change what the PROM stores, and rewriting the stored board serials (`0x1513`, `0x1533`, `0x1553`) did not trigger a wipe on either family, so the PROM's serial check was not exercised. What it clears stays **unknown**; the next try is the identity inputs that build the board record (`board-eeprom`, or the `node-board-*` inputs). **Observed** on the model; evidence in the [IP35 notebook](../notebooks/ip35.md) and the [IP27 notebook](../notebooks/origint.md), 2026-12-04.
2. Whether the IP27's stock PROM leaves the proposed offset zero, as the IP35's did. **Settled: it does.** Three boots of PROM 6.156 on the Origin 200 model from a fresh store: `0x7c00` to `0x7c03` zero, the zero run `0x3925` to `0x7e46`; the Origin 300 repeated `0x3928` to `0x7e45`, and the Fuel's store has the same run. **Observed** on the model.
3. Whether IRIX writes any byte near the proposed offset on either family. **Not run: no bench holds an IRIX disk for these machines** (the bench disks are Windows NT disks). Still **unknown**; it needs an installed IRIX 6.5 disk for the Origin 200 and the Origin 300.
4. The real Timekeeper parts and sizes on the Origin 300's IO8, the Fuel and the IO9 machines, and how a 2 KiB part decodes the window.
5. NVRAM data bytes read and written through the little-endian lanes from the stage and the HAL.
6. Whether IRIX's `nvram` reaches a row its kernel does not define.
7. Whether the Indy's spare byte 242 and the Indigo2's are free of IRIX use, and the real 93CS56's write time (the chips page rates the worst case at about 10 ms).

Acceptance, per machine with a writable latch: set `os_type` from the PROM, from the menu shortcut, from NT and from each supported OS; reset; the other half runs; a stock-build PROM then boots without reinitialising its store; a power cycle keeps the mode; a lost flip stops at the menu and does not loop.

## 11. Corrections found by the IP35 NVRAM check

- **Shoji, corrected in this change.** [ip35-nt-platform](ip35-nt-platform.md) said the IP35 PROM keeps its settings in boot flash. The command monitor's variables are in the Timekeeper NVRAM, the same table as the IP27's (revision 4). The flash records at `0x9e0100` are the CPU PROM's own log: `0x40`-byte, log-structured records such as `NASID`, `CpuMask` and `MemorySize` (**observed** on the Origin 300 model).
- **QEMU, to send upstream.** `docs/system/mips/sgi/ip35.rst` on `sgi-origami` says the PROM "keeps its console choice in the boot flash". On the model, `console` is the NVRAM row at `0x0f`. We do not edit QEMU from here; the correction goes to that repository's maintainers with the run above as evidence.

## 12. The Origins' CPU PROM side, as built (2026-12-04)

Facts carry the ratings of the top of this page. Everything here is behind the ship-build switch `os-type` (`ip27/prom` and `ip35/prom`, `build.sh --features os-type`); without it the images are SGI's, and the default ELF of `ip27/prom` is byte-identical to the one built before this change (sha256 `50518a93...`).

**Where the table code is.** In the base I/O PROM, which is still SGI's code. The names `resetenv`, `erasenvram`, `AutoLoad` and `TimeZone` and the text "NVRAM checksum is incorrect: reinitializing" occur in the 6.156 and 6.210 base I/O images and in neither CPU PROM. The CPU PROM's own `setenv`, `unsetenv` and `printenv` take `[n:NODE]` and act on the PROM log in the node's boot flash (`ip27/prom/src/environment.rs`), a different store. **Observed**, by string search of both images and by reading the CPU PROM's command table (159 entries, 24 bytes each, at flash `0xd0d60` on 6.156). So the table row is not added: there is no row to add in code we own, `setenv os_type` on the big-endian side waits for the base I/O rebuild ([ip27/baseio](../../ip27/baseio/README.md)), and SGI's binary is not patched. Counted in the 6.156 base I/O monitor image (2026-12-18, no guest run): its variable table is 42 rows of 48 bytes (name, default pointer, NVRAM offset, length) at monitor offset `0xa1d50`, and its command table 50 entries of 24 bytes at `0x9cd88`, each followed by data or zero fill with no spare entry. The image has no free bytes: the one large zero run (16,389 bytes at `0x9d3ae`) is a buffer the code at `0x7c8` addresses. So the monitor needs an extension region before either table can grow, and the `nt` command's home (this monitor's table or the POD table above) is still to be settled. Until then the byte is set by whatever else writes the NVRAM (the little-endian half, NT's HAL, a tool).

**The early check.** One text in both ports, `ostype.rs`, with host tests (`ip27/prom/tools/test_ostype.py`). It runs once per start, after I/O discovery and before the base I/O PROM loads (IP27: in the start-up sequence, in the branch that loads it; IP35: first thing in the segment loader). It reads revision byte `0x0e` and `os_type` at `0x7c00` through the base I/O board's IOC3 (`+0x80000`), believes the byte only in a revision 4 table, and reads anything but `1` as irix. If the byte says nt, the CPU started big-endian and the flash mode word still says big-endian, it prints `Switching to Windows NT mode and restarting...`, halts the node's other processor (IP27; the model run had one processor, so that step is untested), clears mode-word bit 15 and the credit byte's top bit in the node flash, and cold-resets the node. The two clears are program-only, as `nodeflash::install::commit` does them, and cancel in the PROM's byte sum, so no erase is needed. The credit is a byte the ship build carries itself (the stock image has none; `tools/pack/overlay.py` balances the sum for it).

**It cannot loop.** The only state is the flash mode word: a switch is written only while it says big-endian, so a restart that left the CPU big-endian finds it already clear and stops with a line (`the last restart did not change the byte order: power off and on, or setenv os_type irix`). A missing credit, a failed flash cycle or an unreadable table also stop, with a line or silently, and never reset. A little-endian start that wants irix takes the way back only when the flash holds a big-endian PROM, known by the start-up block of `tools/pack/startblock.py` at the reset vector. A flash with only the little-endian image, such as `ip35le.py`'s, stays in Windows NT mode with one line and keeps booting: a blank settings memory reads as irix, and setting bit 15 there would leave the processor running code of the wrong byte order.

**How far it gets on the model.** IP27: on QEMU's `origin200` (QEMU `a6d4df441a5`) with byte `0x7c00` set to 1 in a valid revision 4 table, the console shows the switch line, the node flash's mode word goes from `1211a785` to `12112785` and the CPU's Config0 from `6c11a785` to `6c112785` (bit 15 clear: little-endian), and the machine restarts. It stops there, because this image has no little-endian half: the little-endian CPU takes the big-endian PROM's first instructions and faults. With the byte at 0, or with the default build and the byte at 1, nothing changes and the menu appears ([notebook](../notebooks/prom.md#2026-12-04-the-ship-build-of-the-ip27-and-ip35-cpu-proms-checks-os_type-early)). IP35: the first build found the NVRAM through the console UART's IOC3 window, and on the Origin 300 model the console UART is the L1's (`0x9000000010000080`, observed), so it failed closed and never read a table. It now finds the base I/O chip in the node's board records as the base I/O monitor does (the IOC3's slot, else the IOC4's) and reads the Timekeeper 0x80000 into its registers. SGI's lookup also wants bit 5 of the slot's flags, which is clear when this check runs (the slot's flags are `0x11` before the base I/O PROM loads, **observed** on the model), so the check's own lookup does not ask for it. On QEMU's `origin300` (QEMU `cf00f64c5de`, PROM 6.210 with our build laid over it, table byte 1) the console shows the switch line, the node flash's mode word goes from `549aa985` to `549a2985` and the CPU's Config0 from `6c9aa985` to `6c9a2985` (bit 15 clear), and it stops there, as on the IP27, for want of a little-endian half. With byte 0 the menu appears. The way back to IRIX from a little-endian start is the IP27's text (`ostype_le.rs`) with its RAM image at `0x411000` in the chain loader's staging area (a **software expectation** that it is free), rewritten without slice indexing because this PROM has no panic helpers. It is host-tested only: no little-endian IP35 image boots yet, so `origin300-return` through the PROM cannot run. The little-endian byte lane (`a ^ 3`) is **inferred**.

**The one-time override `nt` is not built.** POD is ours and has commands, but the table is SGI's data: 159 entries end at `0xd1c48` with the next data right after, so a row needs the table moved, and `help_command` (`0x2fdd8`) and the lookup (`0x33078`) read it by one global-pointer offset. The command also needs the override mark of section 5, which has no verified store: the Hub flag that survives the stock PROM's own reset is **inferred**, and nothing on the model shows it survives the restart this check issues. Both are open.

## Sources

- The IP35 NVRAM check: `docs/research/boot-ux/ip35-nvram.md` in the run-tool checkout, three boots of QEMU `origin300` with SGI's PROM 6.210, stores diffed after each. The 2026-12-04 runs of section 10: the [ip35](../notebooks/ip35.md) and [origint](../notebooks/origint.md) notebooks.
- The Alpha and Visual Workstation precedents: `docs/research/boot-ux/other-platforms.md` in the run-tool checkout (Compaq EK-DS10S-CR.B01 and the ES40 user interface guide for `os_type`, `alphabios` and Halt).
- prom(1M) and nvram(1M), IRIX 6.5.30.
- [spec-fw-env](../research/specs/spec-fw-env.md) and [spec-fw-env-commands](../research/specs/spec-fw-env-commands.md) for the O2's store.
- `crates/arcfw/src/env.rs` (the IP27 table, revision 4), `ip27/hal/src/bootvars.rs`, `ip35/hal/src/rtc.rs`, the [ip35 notebook](../notebooks/ip35.md) for `origin300-return`.
- Linux mainline `db2ddb87`: `arch/mips/Kconfig`, `arch/mips/sgi-ip22/ip22-nvram.c`, `drivers/rtc/rtc-m48t35.c`, `arch/mips/fw/arc/env.c`. OpenBSD `sgi-is-alive-at-7.9` `2df91d80`: `sys/arch/sgi/dev/dsrtc.c`.
- The boot UX draft (`docs/designs/boot-ux-draft.md` on branch `boot-ux`) for the layers, the personas and the earlier reasoning.
