# D-0037: Names of the graphics drivers, the shared platform crate and the graphics tests

- Date: 2026-11-27
- Decided by: owner (naming always goes to the owner)
- Status: in force; nothing built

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

The RAD4 stays `rad4.sys` on `framebuf.dll`. The shared platform crate is `gdi-core`. The test programs are `gdiscene.exe` and `glscene.exe`; the boot checks are `<machine>-gdi-scene` and `<machine>-gl-scene`.

## Alternatives rejected

None proposed.

## Consequences

The existing `gbe.sys` miniport is renamed `crime.sys` when the O2 display DLL work starts, not before. The ICD is found through the registry value `<display driver name> = <ICD name>`, so `newport = newptgl` and so on. The shared GL core crate's name is in the amendment below.

## Amendment, 2026-11-27

Decided by owner.

1. The shared OpenGL core crate is named `gl-core`.
2. Each graphics head's drawing code lives in its chip crate (`crates/newport` and the other chip crates), not behind features in `gdi-core`. `gdi-core` holds only the shared display platform.

## Links

- [graphics section 3.1](../designs/graphics.md#31-layers-and-names)
- [D-0028](D-0028-port-and-driver-names.md)
