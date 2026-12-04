# os_type: choosing the byte-order mode on SGI machines

Status: binding design, confirmed by the owner on 2026-12-03 ([D-0039](../decisions/D-0039-os-type.md)). Nothing in it is built. It replaces every `osmode` passage in the boot UX draft (`docs/designs/boot-ux-draft.md` on branch `branch`), [setup-media-and-disks section 5.1](setup-media-and-disks.md#51-the-os-choice-one-variable-sticky-set-with-setenv) and [authentic-firmware sections 11.6 and 12.4](authentic-firmware.md#116-decisions), and the `boot ... nt` and Return to IRIX controls of [D-0031](../decisions/D-0031-two-firmwares-alpha-style.md). The walkthrough and comparison page on branch `branch` show it as screens.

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
| Origin 200, 2000, Onyx2 (IP27) and Origin 300, 350, Fuel, Tezro, Onyx 350 (IP35) | One new row in the shared Timekeeper NVRAM table, at the same offset on both families. Proposed offset `0x7c00`: inside the checksummed range (`0x0e` to `0x7fd0`), in a region the stock PROM left zero, away from IRIX's cell at `0x3883`, and inside the top 2 KiB of the window in case the Fuel's part is 2 KiB. The table's revision byte stays 4 | Bit 15 of the node flash mode word at `+0x64`, then a cold reset. IRIX to NT clears the bit (program only). NT to IRIX sets it, which erases flash sector 0 ([D-0032](../decisions/D-0032-flash-erase-safety.md)) | Both families run the same table, revision 4 at `0x0e`, checksum at `0x4bc`, rows from `console` at `0x0f` to `tg0mode` at `0x3905`: **observed** on the IP35 model, row for row against shoji's IP27 table. The range `0x3928` to `0x7e45` stayed zero through three boots: **observed** on the IP35 model only. The IP27's zero regions: **unknown**, checkable. IRIX's leap-cycle cell at `0x3883`: **software expectation** (QEMU's timekeeper page). The Fuel's part is a DS1742W, 2 KiB: **observed** in one board photograph; how the PROM's table lives on it: **unknown**. Replay of the mode word at cold reset: **inferred** ([D-0025](../decisions/D-0025-origin-latch-modelled-as-replay.md)) |
| O2 (IP32) | A row in the flash `env` defaults table, `os_type`, default `irix` | Nothing. The byte order comes from the CPU module's mode PROM, which firmware cannot write. `os_type` records the choice, and the firmware tells the user to set the module, until the planned mode-PROM emulator ([authentic-firmware 11.8](authentic-firmware.md#118-o2-choosing-the-byte-order-from-the-running-machine)) exists | No firmware write path to the module PROM: **established** (CRIME 1.5 has no pin for it) |
| Indy (IP24) | A row in the 256-byte table in DS1386 battery RAM, for example the spare bytes at offset 242 if IRIX does not use them | CPU-board EEPROM word 0 (mask `0x8400`, with a timeout added to the stock write loop), then a `WR_ST` restart | The table lives in DS1386 battery RAM: **observed** (iris, Linux `ip22-nvram.c` reads it through HPC3 `bbram`). The 8 bytes at 242 labelled free inside the checksummed area: **observed** in the table; whether IRIX uses them: **unknown**. The EEPROM write path: **established**. That `WR_ST` re-reads the EEPROM: **software expectation**; whether it reloads the `LITTLE` bit: **unknown** |
| Indigo2 (IP22) | One byte in the 256-byte 93CS56 EEPROM, if the table has a free one. If not, the Indigo2 has no `os_type` | As the Indy | The EEPROM and its size: **established** (Linux `ip22-nvram.c`). A free byte: **unknown** |
| Octane (IP30) | None | None. `setenv os_type` is refused with one line: there is no firmware path | No firmware route changes the Octane's byte order: **inferred**, and the Octane is emulator-only ([D-0013](../decisions/D-0013-octane-emulator-only.md)) |

How the IP27 and IP35 row behaves under SGI's own code (inferred, checkable):

- The stock PROM's checksum covers every byte from `0x0e` up to `0x7fd1` except `0x4bc` and `0x46f` (observed on the IP35 model; the same rule as `Ip27Nvram::checksum`). A byte we write with the checksum updated is valid to a stock PROM and to IRIX, which therefore do not reinitialise.
- The revision byte stays 4, so a stock PROM sees its own layout.
- Whether the stock PROM rewrites bytes outside its rows when it saves a variable, reinitialises, or answers a changed node-board serial is **unknown** (section 10).

## 5. The early check

Design.

Each half runs the check once per start, at the first point the store can be read, before the menu and before autoboot:

| Machine | Earliest point |
|---|---|
| IP27, IP35 | after I/O discovery: the Timekeeper sits on the I/O board's byte bus (IOC3 or IOC4 at `+0x80000`, **established** for the IP27 window, **approximation** for the IP35 parts in QEMU), so the check runs ahead of the menu, not at the reset vector |
| Indy, Indigo2 | early in POST: the DS1386 and EEPROM hang off HPC3 (**inferred**) |
| O2 | after `env_init`, which runs before the display chain (**established**, spec-fw-env) |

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

The attempt mark and the override mark must survive the restart the firmware issues and clear at power-off. Candidates: on the IP27, the processor-interface flag the stock PROM uses across its own Hub reset (**inferred** to survive); on the Indy, RAM, which `WR_ST` keeps (**observed** in iris); on the IP35, unknown. Which reset re-latches the IP35's byte order is **unknown** (RE-7), so a first attempt there may land in the stop row and ask for a power cycle.

## 6. Controls

Design.

- **`setenv os_type irix|nt`**, then a reset. Works in every ship build. It is also the recovery path.
- **Menu shortcuts.** The big-endian half's System Maintenance Menu gains `Restart in Windows NT mode`, the little-endian half's gains `Restart in IRIX mode`. Each sets `os_type`, flips the hardware setting itself and restarts once. On the Origins, `Restart in IRIX mode` asks for Enter before the flash erase. NT's own tool (section 8) asks first, so the firmware does not ask again after it.
- **One-time override.** A command in each half's command monitor boots the other side once and leaves `os_type` as it is. Proposed names: `nt` in the big-endian half and `irix` in the little-endian half, short like Alpha's `alphabios`. The command flips the hardware setting, sets the override mark and restarts. At the next start after that visit the check sees the disagreement and switches back. On the Origins a one-time NT visit therefore costs the flash erase on the way back, a cost Alpha never paid because its byte order never changed. The return warns but cannot ask, since nobody may be at the console. No key can be held at power-on instead: the console comes up after I/O discovery on the Origins and after POST on the Indy and O2 (authentic-firmware 12.2).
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
| IRIX | `nvram os_type nt` if IRIX's kernel lets `nvram` reach the row; otherwise a small IRIX tool that writes the byte and the checksum. That tool would be the project's first IRIX-side code and needs the owner's ruling | possibly the tool | nvram(1M) sets only names already defined: **established**. Whether IRIX's kernel asks the PROM or keeps its own table: **unknown**; one run per family on the model settles it. How an IRIX program would reach the NVRAM window: **unknown** |
| NetBSD | as Linux, if wanted | the driver or tool | NetBSD runs on the Indy, Indigo2 and O2 only (NetBSD's sgimips port page) |

## 9. Order of work

- **First: the Origins.** Their CPU PROM rebuilds are complete, so the ship-build row, the early check, the shortcuts and the override go into the IP27 and IP35 rebuilds, with the HAL's row writes.
- **The O2.** Its rebuild is complete too. There the row only records the choice and prints the module instruction.
- **The Indy and Indigo2** wait for their PROM rebuilds.
- **The Octane** gets the one-line refusal.

## 10. Open, and checkable on the model

Each is a question a model run or a reading answers; none needs hardware.

1. Whether a changed node-board serial, `resetenv` or the PROM's NVRAM erase (`erasenvram`) touches the chosen bytes. The IP35 PROM writes an inventory with board serials at `0x14c0` to `0x155a`, and QEMU says it starts the NVRAM afresh when the node board's serial changes (unrated there): what it clears is **unknown**.
2. Whether the IP27's stock PROM leaves the proposed offset zero, as the IP35's did.
3. Whether IRIX writes any byte near the proposed offset on either family.
4. The real Timekeeper parts and sizes on the Origin 300's IO8, the Fuel and the IO9 machines, and how a 2 KiB part decodes the window.
5. NVRAM data bytes read and written through the little-endian lanes from the stage and the HAL.
6. Whether IRIX's `nvram` reaches a row its kernel does not define.
7. Whether the Indy's spare bytes at 242 and an Indigo2 EEPROM byte are free of IRIX use.

Acceptance, per machine with a writable latch: set `os_type` from the PROM, from the menu shortcut, from NT and from each supported OS; reset; the other half runs; a stock-build PROM then boots without reinitialising its store; a power cycle keeps the mode; a lost flip stops at the menu and does not loop.

## 11. Corrections found by the IP35 NVRAM check

- **Shoji, corrected in this change.** [ip35-nt-platform](ip35-nt-platform.md) said the IP35 PROM keeps its settings in boot flash. The command monitor's variables are in the Timekeeper NVRAM, the same table as the IP27's (revision 4). The flash records at `0x9e0100` are the CPU PROM's own log: `0x40`-byte, log-structured records such as `NASID`, `CpuMask` and `MemorySize` (**observed** on the Origin 300 model).
- **QEMU, to send upstream.** `docs/system/mips/sgi/ip35.rst` on `sgi-origami` says the PROM "keeps its console choice in the boot flash". On the model, `console` is the NVRAM row at `0x0f`. We do not edit QEMU from here; the correction goes to that repository's maintainers with the run above as evidence.

## Sources

- The IP35 NVRAM check: `docs/research/boot-ux/ip35-nvram.md` in the Launcher checkout, three boots of QEMU `origin300` with SGI's PROM 6.210, stores diffed after each.
- The Alpha and Visual Workstation precedents: `docs/research/boot-ux/other-platforms.md` in the Launcher checkout (Compaq EK-DS10S-CR.B01 and the ES40 user interface guide for `os_type`, `alphabios` and Halt).
- prom(1M) and nvram(1M), IRIX 6.5.30.
- [spec-fw-env](../research/specs/spec-fw-env.md) and [spec-fw-env-commands](../research/specs/spec-fw-env-commands.md) for the O2's store.
- `crates/arcfw/src/env.rs` (the IP27 table, revision 4), `ip27/hal/src/bootvars.rs`, `ip35/hal/src/rtc.rs`, the [ip35 notebook](../notebooks/ip35.md) for `origin300-return`.
- Linux mainline `db2ddb87`: `arch/mips/Kconfig`, `arch/mips/sgi-ip22/ip22-nvram.c`, `drivers/rtc/rtc-m48t35.c`, `arch/mips/fw/arc/env.c`. OpenBSD `sgi-is-alive-at-7.9` `2df91d80`: `sys/arch/sgi/dev/dsrtc.c`.
- The boot UX draft (`docs/designs/boot-ux-draft.md` on branch `branch`) for the layers, the personas and the earlier reasoning.
