# Release assets

`tools/release/release build` makes the files of a preview release from one shoji commit: an archive for each IP family, an archive of
the iris emulator the Indy needs, a source archive and `SHA256SUMS`. It never reads a Microsoft file. It does read SGI's PROM images, to
join the rebuilt PROMs a user would otherwise have to build (see [Build a release](#build-a-release)).

## Build a release

Inputs come from small scripts, and SGI's PROM images from you. Each takes minutes to hours, so run them under `tools/bootslot/bootslot` and keep the output.

```
tools/release/build-sgimkiso WORK OUT            # OUT/sgimkiso, a static Linux x86-64 binary (needs the network once, for the musl target)
tools/release/build-iris build --out IRIS_OUT    # IRIS_OUT/iris, mkvh, IRIS-SOURCE and licence files
tools/release/build-firmware WORK FW_OUT         # the firmware parts every family archive draws on
tools/bootcheck/stage-build WORK BUILD_OUT       # the HALs and drivers (BUILD_OUT/hals, BUILD_OUT/drivers)
tools/release/release build --version 0.1.0 --out OUT --sgimkiso SGIMKISO_OUT/sgimkiso --iris-dir IRIS_OUT \
    --sgi-prom-dir PROMS [--build-dir BUILD_OUT] [--firmware-dir FW_OUT] [--work WORK]
```

`PROMS` holds the three images `release.toml` pins under `[sgi-prom]`, with the names they are published under at
<https://origami-dist.irix.fans/prom/>. They stay outside the repository.

`build` makes the HALs and drivers and the firmware itself when `--build-dir` and `--firmware-dir` are not given. It refuses a checkout with
uncommitted changes to tracked files, and it needs `--iris-dir` or, on purpose, `--no-iris`. Nothing in the scripts names a host or a
directory: inputs are arguments, `CONTAINER_ENGINE` (default `tools/toolchain/engine`), `IRIS_REPO` (a different iris repository or a local path) and
`RELEASE_TMP` (where scratch directories are made).

```
tools/release/release plan --version 0.1.0      # list the assets
tools/release/release scan PATH...              # check a directory or archive against denied.toml on its own
```

## Assets

| File | Holds |
|---|---|
| `shoji-V-FAMILY.tar.gz` | `FAMILY` is `ip22`, `ip27`, `ip32` or `ip35`. `bin/sgimkiso`; `built/` (our HAL and drivers, in the layout `sgimkiso --drivers` reads); `firmware/` (one directory for each install route: `devarc`, `chain-loader`, `rebuilt-prom`, all ready to use); `README.md` (where to start and what is inside), `install.md`, the four machine pages, `what-works.md`, `known-issues.md`, `LICENSE`, `NOTICES/`, `SOURCE-COMMIT` and `SHA256SUMS` |
| `shoji-V-iris-linux-x86_64.tar.gz` | `iris` and `mkvh`, built by `build-iris`, with `IRIS-SOURCE` (repository, pinned commits, built commit and tree, toolchain, features) and licence files |
| `shoji-V-source.tar.gz` | `git archive` of the commit |
| `SHA256SUMS` | sums of every file above |

`release.toml` lists the families and the firmware parts of each. Its `[contents]` table describes every top-level entry of a
family archive, and the builder refuses an archive with an entry that has no line there.

Archives are deterministic: the same commit and inputs give the same bytes.

## What works, and the checks behind it

`docs/release/claims.toml` has one row for each claim: the machine, what works, the route, the check
(`tools/bootcheck/checks/NAME.toml`), the result and the document that records the run. Each family archive carries its rows as
`what-works.md`. The tests check that every claim names a check that exists and a record that mentions it, and that no user page names a
check.

The archives hold no Microsoft files. The ready-made disks do, and are made apart from them.

## The installed disks

```
tools/release/release disk MACHINE --version V --nt-cd NTWKS40A.iso --out OUT --work WORK [--build-dir BUILD_OUT]
tools/release/release check-disk MACHINE OUT/shoji-V-nt4-MACHINE.chd --version V --out CHECK --firmware-dir FW_OUT \
    [--qemu QEMU_DIR] [--iris-dir IRIS_OUT]
```

`MACHINE` is `indy`, `o2`, `origin200`, `origin2000`, `origin300`, `fuel`, `origin350`, `tezro` or `onyx350`. `disk` runs
`tools/bootcheck/boot MACHINE-iso-setup` with your CD: `sgimkiso` makes the install CD and the disk, Setup runs unattended, NT is shut
down, and `chdman`, in a container (`Containerfile.chdman`), turns the disk into `OUT/shoji-V-nt4-MACHINE.chd` beside its
`.sha256`. It leaves the boot checks' extras off the disk. It needs that check's environment ([the test bench](../bench/README.md)) and
runs under `tools/bootslot/bootslot`. The disk has NT's blank Administrator password and the computer name the family's `winnt.sif` sets.

`check-disk` boots a copy of the CHD with the command `docs/release/install.md` gives for the machine (`release.toml` holds it, and the tests compare
the two), logs on and records the screens against `tools/release/checks/MACHINE-chd.toml`. Neither command writes into the repository.

## What it refuses

`denied.toml` lists the names, hashes and name patterns of Microsoft and SGI files (NT system files, compressed `_` names, SGI PROM
images and tools) and the strings by which a binary names its maker. Every staged tree and every finished archive is scanned. One hit
raises an error that names the file, and no asset is written. The `[[allow]]` entry covers one case: iris embeds the public CA list, which
names Microsoft's root certificates. The list is a net, not a proof: the inputs are what keep the release clean, so a new input never
comes from a Microsoft or SGI tree. The exception is the SGI PROMs that `release.toml` pins.

`build` also counts source files that embed SGI instruction sequences and prints a warning. It does not refuse them.

## The iris recipe

`iris.toml` pins a tagged commit of the iris fork (the little-endian Indy, open upstream as a pull request) by tag and full commit.
`build-iris` fetches it and builds in a container with a pinned toolchain and `cargo build --locked`, without iris's `embedded-proms`
feature: that one compiles SGI's PROM images into the binary, and `release` refuses an iris built with it. It stops if the tag or branch
no longer holds the pinned commit. With more than one pin it merges them with a fixed author and date, so the merged commit and tree are
the same on every run, and stops on a conflict with no listed resolution. To take a newer build, move the pin in `iris.toml`.

## Tests

```
cd tools/release && python3 -m unittest test_release test_build_iris test_disks
```

They run on fixture inputs (a fake build directory, fake firmware, a fake `sgimkiso` and iris) and check the archive contents, the
links in each README, the sums, byte-for-byte repeatability, the refusals and the iris merge on a local fixture repository. CI runs them
with the other tool tests in `tools/toolchain/build-all.sh`.
