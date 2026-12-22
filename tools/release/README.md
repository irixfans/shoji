# Release assets

`tools/release/release build` makes the files of a preview release from one shoji commit:
one OEM driver set per IP family, the chain loader, the Indy firmware parts, a source tarball
and `SHA256SUMS`. It never reads a Microsoft or SGI file. A user adds their own NT 4.0 CD
and their own SGI PROM image afterwards (see [the release guide](../../docs/release/README.md)).

```
tools/release/release plan --version 0.1.0          # list the assets
tools/release/release build --version 0.1.0 --out OUT --work WORK
tools/release/release scan PATH...                  # check a directory or archive on its own
```

`build` refuses a checkout with uncommitted changes to tracked files. Without `--build-dir`
and `--firmware-dir` it makes the HALs and drivers with `tools/bootcheck/stage-build` and the
firmware parts with `tools/release/build-firmware`, both in the toolchain container. Both take
minutes to hours, so run them through `tools/bootslot/bootslot` and pass their output
directories on a later run.

## Assets

| File | Holds |
|---|---|
| `shoji-V-oem-FAMILY.tar.gz` | `FAMILY` is `ip22`, `ip27`, `ip32` or `ip35`; for each variant of the family (one: `default`, the family's answer set `ipNN/family`): `cd/` (laid over the root of the user's CD), `oem-disk/` (the driver disk with `txtsetup.oem`, the tag file, the HAL and the drivers) and `manifest.toml` with SHA-256 sums. Built by `tools/ntsetup/mkoem` from the answer set named in `release.toml` |
| `shoji-V-chainload.tar.gz` | the Origin 200/2000 and IP35 shims and layers, volume-header boot disks made with `tools/vhdisk`, and `vhdisk` itself |
| `shoji-V-indy-firmware.tar.gz` | the Indy's little-endian PROM parts and `ip22dual.py`, which joins them with the user's own PROM image |
| `shoji-V-source.tar.gz` | `git archive` of the commit |
| `SHA256SUMS` | sums of every file above |

Archives are deterministic: the same commit and inputs give the same bytes. Every archive also
carries `LICENSE` and a `NOTICES` directory with the notices that binary redistribution of
third-party code requires.

There is no O2 firmware asset. The O2 flash image packs the SGI PROM's own modules at build
time, so the user builds it from source with their own PROM.

## What it refuses

`denied.toml` lists the names, hashes and name patterns of Microsoft and SGI files (NT system
files, compressed `_` names, SGI PROM images and tools) and the strings by which a binary
names its maker. Every staged tree and every finished archive is scanned. One hit raises an
error that names the file, and no asset is written. The list is a net, not a proof: the
inputs are what keep the release clean, so a new input never comes from a Microsoft or SGI
tree.

`build` also counts source files that embed SGI instruction sequences and prints a warning.
It does not refuse them. `[source].exclude` in `release.toml` drops paths from the source tarball.

## Adding a family

Add a `[[family]]` entry (with its answer-set directory, HAL and the Setup checks of its machines)
in `release.toml`. `test_release.py` lints every answer set with `mkoem` and
checks that `stage-build` makes the HAL and every driver the set names.

```
cd tools/release && python3 -m unittest test_release
```
