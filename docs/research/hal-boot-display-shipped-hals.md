# Display paths in the NT 4.0 MIPS HALs on the shipped CD

Purpose: record how the MIPS HALs and display miniports on the NT 4.0
Workstation CD find and drive the boot and STOP display. The sibling note
`halr98b-reading.md` covers the NEC R10000 HAL in depth. This note covers all
display-related HALs on the disc, from the shipped binaries only. No Windows
source, WRK or web HAL source was read. No disassembly is reproduced here.

## Source and method

| Item | Detail |
|---|---|
| Media | Microsoft NT 4.0 Workstation CD image, `\MIPS` directory (2,426 entries, extracted read-only with xorriso). |
| Machine type | Every HAL and miniport below is a PE32 image with machine `0x0166` (MIPS R4000). The `ALPHA` and `PPC` trees are not examined. |
| Image bases | HALs `0x80010000`; miniports `0x10000`. In all 19 files cited, each section's raw offset equals its RVA (checked from the section tables), so file offsets and RVAs match. RVAs below are relative to the image base. |
| Imports and exports | A small stdlib PE reader (not `objdump`, which has no PE-MIPS target on this host). |
| Strings | `strings -n 4`, ASCII and UTF-16LE. |
| Disassembly | `mips-linux-gnu-objdump -D -b binary -m mips:4000 -EL` run in the `shoji-toolchain` image with no network, on the raw file (raw offset equals VA). |
| Constant tracking | A linear sweep over each display export and its direct internal callees. It follows `lui`, `ori`, `addiu`, `li`, `move`, and IAT loads. It ignores branches, so a value set on one path carries into the next, and it does not resolve indirect calls through data. |
| Miniport calls | A call is counted when `jal` reaches the one-instruction IAT thunk (`lui t0,0x1` / `lw t0,<slot>(t0)` / `jr t0`) for the import. The arguments were not checked. |

Ratings follow `halr98b-reading.md`: **established** means read directly in
the binary, **inferred** means it fits the code but a fact is missing, and
**unknown** means not determined.

## Shipped HAL and miniport set

HAL DLLs (`\MIPS`): `HALACR`, `HALDTI`, `HALDUOMP`, `HALFLEX`, `HALFXS`,
`HALFXSPC`, `HALNECMP`, `HALNTP`, `HALR94A`, `HALR96B`, `HALR98B`,
`HALR98MP`, `HALSNI4X`, `HALSNIP`, `HALTYNE`. All are `.DLL` on the disc.

Not on the disc: a base `hal.dll` for MIPS. `HALFTONE.HL_` and `HALLOF~2.RM_`
are not HALs.

Display miniports: `JAZZG300.SYS`, `JAZZG364.SYS`, `JZVXL484.SYS` (plus
`JZVXL484.DL_`, which is compressed and was not decompressed), `VGA.SYS`
and `VIDEOPRT.SYS` (the port driver they import). `VGA.DL_` and
`VIDEOSIM.SY_` are compressed.

Vendor names found in the HALs: DeskStation (`HALFLEX`), NEC (`HALNECMP`,
`HALR94A`, `HALR96B`, `HALR98B`, `HALR98MP`), Siemens Nixdorf (`HALSNI4X`,
`HALSNIP`), Olivetti and Jazz identifier strings (`HALDUOMP`, `HALFXS`,
`HALFXSPC`, `HALNECMP`, `HALR98MP`). The vendor of `HALACR`, `HALDTI`,
`HALNTP` and `HALTYNE` is not stated in any string we found.

## Per-HAL findings

Columns: `HalDisplayString` export RVA; the `KeFindConfigurationEntry` import
slot (IAT RVA) and, where traced, the internal callee of `HalInitSystem` that
calls it (callee RVA, call-site RVA); the display identifier strings (RVA) and
where the code loads them; and what the display routine does with device
memory.

| HAL | HalDisplayString | KeFindConfigurationEntry | Display identifier strings | Device access in display routines |
|---|---|---|---|---|
| HALACR | 0x1a68 | import 0x2cc; callee 0x7d94, site 0x7e28 | none found | calls `KeFlushCurrentTb`; no device constant found |
| HALDTI | 0x0d54 | import 0x354; no call traced from `HalInitSystem` | none found | reads kseg0 word `0x80001020` (first at 0x0dc4); no device constant found |
| HALDUOMP | 0x1eec | import 0x2dc; callee 0x7624, site 0x76b4 | `OLIVETTI_G364` 0x75e8, `Mips G364` 0x75f8, `Jazz G364` 0x7608, `Jazz G300` 0x7618; loaded in the callee (0x76d0 to 0x77d8) | writes KSEG2 `0xc0300400` (first at 0x1f28), with `KeFlushCurrentTb` around it; callee writes `0xc0100000` to `0xc010001c` |
| HALFLEX | 0x4420 | import 0x3cc; no call traced | DeskStation strings 0x0e38, 0x0e70, 0x0eb0, 0xf978; no display identifier | reads kseg0 `0x80001020` (first at 0x44f8); no device constant found |
| HALFXS | 0x1edc | import 0x2d8; callee 0x7904, site 0x7994 | `OLIVETTI_G364` 0x78c8, `Mips G364` 0x78d8, `Jazz G364` 0x78e8, `Jazz G300` 0x78f8; loaded in the callee (0x79b0, 0x7a00, 0x7a5c, 0x7ab8) | writes KSEG2 `0xc0300400` (0x1f04 read, 0x1f38 and 0x1fa0 write), with `KeFlushCurrentTb`; callee writes `0xc0100000` to `0xc010001c` (first at 0x7d40) |
| HALFXSPC | 0x1edc | import 0x2d8; callee 0x7984, site 0x7a14 | same four strings at 0x7948 to 0x7978; loaded in the callee (0x7a30 to 0x7b38) | same `0xc0300400` accesses as HALFXS, at the same RVAs |
| HALNECMP | 0x25a8 | import 0x2dc; callee 0x87ec, site 0x887c | `necvdfrb` 0x87a0; the Olivetti/Jazz set at 0x87b0 to 0x87e0; loaded in the callee (0x8898 to 0x8a78) | writes KSEG2 `0xc0300400` (first at 0x25e4), with `KeFlushCurrentTb` |
| HALNTP | 0x48f8 | import 0x31c; callee 0x1aab0, site 0x1ab58 | none found | none found in display routines |
| HALR94A | 0x25c4 | import 0x308; callee 0x298e8, sites 0x29984 and 0x299b4 | `necvdfrb` 0x298c0; `NEC MIPS HAL` 0x140c8; loaded in the callee (0x29a5c) | writes KSEG2 `0xc0300400` (first at 0x2608), with `KeFlushCurrentTb` |
| HALR96B | 0x2598 | import 0x30c; callee 0x29b08, sites 0x29ba4 and 0x29bd4 | `necvdfrb` 0x29ae0; loaded in the callee (0x29c7c) | writes KSEG2 `0xc0300400` (first at 0x25dc) |
| HALR98B | 0x9410 | import 0x398; callee 0x3b8c0, sites 0x3b9c8 and 0x3b9f8 | `necvdfrb` 0x3b8a8; `NEC Mips HAL Frontier 3.00` 0x18d18; loaded in the callee (0x3ba8c) | accesses KSEG2 `0xc0300400` and `0xc0100000`/`0xc0100004` (first device access at 0x94b8) |
| HALR98MP | 0x30a8 | import 0x2f8; callee 0x11e9c, sites 0x11f2c and 0x11f5c | `necvdfrb` 0x11e50; the Olivetti/Jazz set at 0x11e60 to 0x11e90; loaded in the callee (0x11f78 to 0x12158) | writes KSEG2 `0xc0300400` (first at 0x30e4); callee writes `0xc0100000` to `0xc0100010` |
| HALSNI4X | 0x3b48 | import 0x2ec; callee 0x148e0, site 0x14910 | `VGA ON ATBUS` 0x11398, `VGA ON VLBUS` 0x113f0; no code reference found | reads kseg0 `0x80001028` (first at 0x3bb8); no device constant found |
| HALSNIP | 0x39a4 | import 0x2e0; callee 0x17e04, site 0x17e34 | `VGA ON PCIBUS` 0x14388; no code reference found | none found in display routines |
| HALTYNE | 0x0c3c | import 0x348; no call traced | `ConsoleOut` 0x0c30 only; no display identifier | reads kseg0 `0x80001020` (first at 0x0cac); no device constant found |

Notes on the table:

- All 15 import `KeFindConfigurationEntry`, `MmMapIoSpace` and `HalDispatchTable`
  (established, from the import tables). All 15 export `HalDisplayString`,
  `HalQueryDisplayParameters`, `HalSetDisplayParameters` and
  `HalAcquireDisplayOwnership`.
- Eight HALs (`HALDUOMP`, `HALFXS`, `HALFXSPC`, `HALNECMP`, `HALR94A`,
  `HALR96B`, `HALR98B`, `HALR98MP`) load display identifier strings in the same
  `HalInitSystem` callee that calls `KeFindConfigurationEntry`. That is an
  established co-location. Whether the strings are compared against the ARC
  tree is inferred: the tracker found no `memcmp` or `strcmp` call in those
  callees, so the use of the strings is not confirmed.
- The four KSEG0 reads (`0x80001020` or `0x80001028`, in `HALDTI`, `HALFLEX`,
  `HALTYNE`, `HALSNI4X`) sit in the firmware-reserved low page. We did not
  confirm whether they are ARC firmware vector slots, a parameter block field,
  or something else. Unknown.
- `0xc0300400` is a KSEG2 (mapped) address. The access depends on a TLB entry
  set up outside the traced code. The HALs import `KeFillFixedEntryTb` and
  `KeFlushCurrentTb`, which fits a wired entry, but we did not trace the setup.
  Inferred.

## Miniports and the port driver

| Miniport | Identifier strings (UTF-16, RVA) | `VideoPortGetDeviceData` import slot | Thunk RVA | `jal` call sites |
|---|---|---|---|---|
| `JAZZG300.SYS` | `Jazz G300` 0x380; `JAZZ G300 Miniport Driver` 0x158c | 0x248 | 0x10b0 | 2 |
| `JAZZG364.SYS` | `Mips G364` 0x488; `Jazz G364` 0x4a0; `OLIVETTI_G364` 0x4b8; `JAZZ G364 Miniport Driver` 0x1d6c | 0x248 | 0x1840 | 2 |
| `JZVXL484.SYS` | `JAZZ VXL 484 Miniport Driver` 0x29cc only; no G364 or G300 identifier | 0x288 | 0x1a38 | 2 |
| `VGA.SYS` | not examined | 0x2a4 | 0x3a88 | 1 |

All four import `VideoPortGetDeviceData` from `VIDEOPRT.SYS`, and each calls
it through its import thunk (established, from the import table and the
thunk pattern). The miniports also import the other port calls for register
access, for example `VideoPortReadRegisterUlong`, `VideoPortWriteRegisterUlong`
and `VideoPortMapMemory`. The miniport's own device-register addresses were not traced.

## What this says about the question

Did each HAL discover the display from the ARC configuration tree, or hardcode it?

- Eight HALs (the identifier group above) call `KeFindConfigurationEntry` in a
  `HalInitSystem` callee that also loads built-in identifier strings. The
  co-location is established; that the lookup finds the display and matches
  those strings is inferred.
- In the same eight HALs, the display routines and the init callee use fixed
  KSEG2 addresses (`0xc0300400`, and the `0xc0100000` block in the init callee).
  That is a hardcoded register base. Whether it is the same chip on every board
  is unknown.
- `HALACR`, `HALNTP`, `HALSNIP` and `HALSNI4X` call `KeFindConfigurationEntry`
  from an init callee, but no display identifier is in that callee, so the
  call may serve another device. Unknown.
- `HALDTI`, `HALFLEX` and `HALTYNE` import `KeFindConfigurationEntry` and no
  call was traced from `HalInitSystem` or the display routines. Their display
  method is unknown.
- No call into a known firmware routine was found in any display routine. `HALFXS`
  `HalDisplayString` has one indirect call through a `.data` pointer at RVA
  0x6694, gated by a byte at RVA 0x6930, so its target is unknown. The
  other HALs' display routines call only internal helpers and the kernel.

## Unsure or not done

1. No PE-aware MIPS disassembler on this host. The tracker is linear and ignores
   branches, so values can carry across paths. Results are approximate.
2. What the `0xc0300400` and `0xc0100000` blocks are on real hardware is unknown.
   Their use as the display's register window is inferred from the identifier
   pairing.
3. How the identifier strings are compared is unknown. We saw no string
   compare call in the callees.
4. The `VGA ON ...` strings in `HALSNI4X` and `HALSNIP` have no code reference
   that the tracker found. We did not search for other references (for example
   via a table).
5. `HALDTI`, `HALFLEX` and `HALTYNE` have no traced `KeFindConfigurationEntry`
   call on the display path. Their display discovery is unknown.
6. The miniport call sites were found by the thunk pattern. The arguments
   passed to `VideoPortGetDeviceData` were not checked.
7. Compressed members (`JZVXL484.DL_`, `VGA.DL_`, `VIDEOSIM.SY_`) were not
   decompressed. The host has no Microsoft `EXPAND`, and `/usr/bin/expand` is
   the text tool.
8. The disassembly and extraction outputs are scratch files and are not in this
   repository.
