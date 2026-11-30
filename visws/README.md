# vixnt

The directory is `visws`; vixnt is the name of the project only, and no file, crate or image carries it.
The Visual Workstation 320 and 540 port (x86): NT 4.0, Windows 2000, then XP and XP x64. It is
the home of the HAL and drivers for those machines. No HAL source lives here yet; this
directory holds the loader and what the HAL build needs so far.

`surface/` lists the exports of the stock HAL of each target OS, one row per export:
name, ordinal, decorated name from the kit's `hal.lib` (`-` if absent), `code` or `data`.
They are export-table facts read from Microsoft's shipped `hal.dll`, with no code in them.

| File | Stock HAL it describes |
|---|---|
| `surface/xp-sp3.tsv` | XP SP3 x86 `halacpi.dll` (92 exports) |
| `surface/w2k-sp4.tsv` | Windows 2000 SP4 `halacpi.dll` (95) |
| `surface/xp64-sp2.tsv` | XP x64 SP2 `hal.dll` (63) |

`tools/build hals-x86` (part of `check`) reads each surface back from the kits' stock
HAL, fails if it differs from the file here, links a do-nothing `HAL.dll` that exports it
(clang and `lld-link` over the WDK 7.1 or Server 2003 SP1 DDK import libraries), and
runs `tools/toolchain/check-hal-x86.py` on the image. Without the kits it prints
`skipped: kits missing` and passes. The kits come from the `NT_KITS` mirror or the kits image;
`tools/toolchain/extract.sh` names the media (`wdk71 ddk03 xpsp3 w2ksp4 xp64sp2`).

`loader/` is the OS loader that will start XP on these machines: a Rust PE the PROM runs as an ARC client
([README](loader/README.md)). It starts Windows 2000 today (milestone 4) and builds the block XP SP3's kernel reads (milestone 5), which stops on a test disk in the session manager, as under SGI's loader. `tools/build loader-x86` builds and checks it, and `check` includes it.

The checks cover structure, not behaviour: whether NT loads a built image is untested.
Known kit gaps: the Windows 2000 release DDK is not held (only the RC1 and RC2 betas), so
Windows 2000 builds use the Server 2003 SP1 DDK's `w2k` libraries; 7-Zip 25.01 cannot read
the XP DDK, and nothing here needs it.
