# D-0037: Names of the graphics drivers, the shared platform crate and the graphics tests

- Date: 2026-11-27
- Decided by: owner (naming always goes to the owner)
- Status: in force; nothing built. The RAD4 names changed on 2026-12-17: see the last amendment

## Context

[D-0033](D-0033-own-display-dll-per-head.md) and [D-0036](D-0036-full-opengl-icd-on-every-head.md) add two images per head to the miniport that exists.

## Decision

Plain names, no prefix. Each head uses its reverse-engineering repository's name for all three images, within 8.3:

| Head | Miniport | Display DLL | OpenGL ICD |
|---|---|---|---|
| Newport | `newport.sys` | `newport.dll` | `newptgl.dll` |
| CRM (O2; `crime`) | `crime.sys` | `crime.dll` | `crimegl.dll` |
| Express (`gr2`) | `gr2.sys` | `gr2.dll` | `gr2gl.dll` |
| IMPACT | `mgras.sys` | `mgras.dll` | `mgrasgl.dll` |
| VPro (`odsy`) | `odsy.sys` | `odsy.dll` | `odsygl.dll` |
| InfiniteReality (`kona`) | `kona.sys` | `kona.dll` | `konagl.dll` |

The RAD4 stays `rad4.sys` on `framebuf.dll` (superseded: see the amendment of 2026-12-17). The shared platform crate is `gdi-core`. The test programs are `gdiscene.exe` and `glscene.exe`; the boot checks are `<machine>-gdi-scene` and `<machine>-gl-scene`.

## Alternatives rejected

None proposed.

## Consequences

The existing `gbe.sys` miniport is renamed `crime.sys` when the O2 display DLL work starts, not before. The ICD is found through the registry value `<display driver name> = <ICD name>`, so `newport = newptgl` and so on. The shared GL core crate's name is in the amendment below.

## Amendment, 2026-11-27

Decided by owner.

1. The shared OpenGL core crate is named `gl-core`.
2. Each graphics head's drawing code lives in its chip crate (`crates/newport` and the other chip crates), not behind features in `gdi-core`. `gdi-core` holds only the shared display platform.

## Amendment, 2026-11-27: shared crates and check names

Decided by owner.

1. The shared crates are `cmd-core` (command writer, rings and validation), `port-core` (miniport helpers) and `file-core` (data-file reader).
2. The defs crates are `gr2-defs`, `mgras-defs`, `odsy-defs`, `kona-defs` and `newport-defs`, one per repository, pinned.
3. The two back ends of `gl-core` are the geometry back end and the raster back end ([graphics-shared section 6.2](../designs/graphics-shared.md#62-the-two-back-end-traits)).
4. Check names are `<machine>[-<head>]-<check>`, with the head part only on machines that carry more than one graphics option.

## Amendment, 2026-12-17: the RAD4's names

Decided by owner (the display DLL's name on 2026-12-10, the OpenGL ruling on 2026-12-17).

The sentence above about the RAD4 no longer holds. [D-0033](D-0033-own-display-dll-per-head.md)'s amendment of 2026-11-29 moved the RAD4 onto our own display DLL, and the owner then settled its names:

| Head | Miniport | Display DLL | OpenGL ICD |
|---|---|---|---|
| RAD4 (`psitech`) | `rad4.sys` | `rad4disp.dll` | none |

The display DLL is registered as `InstalledDisplayDrivers = rad4disp`. There is no `rad4gl.dll`: the RAD4 has no engine for an ICD to drive, so its OpenGL is NT's own software OpenGL and the registry holds no `<display driver name> = <ICD name>` value for it. Stock `framebuf.dll` stays only as the reference build.

## Links

- [graphics section 3.1](../designs/graphics.md#31-layers-and-names)
- [D-0028](D-0028-port-and-driver-names.md)
