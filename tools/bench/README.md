# The test bench

The inputs a boot check, a landing build's PROM differentials and the PROM captures need but the repository cannot hold: QEMU and iris builds, SGI's PROM images, the unpacked O2 PROM, an installed IRIX disk, the NT CD mirror and the Setup disks the checks keep. They live in one directory, the bench, outside the repository, one subdirectory per family (`ip22` Indy and Indigo2, `ip27` Origin 200 and 2000, `ip30` Octane, `ip32` O2, `ip35` Origin 300 family and Fuel). Each family has an env file, `FAMILY/FAMILY.env`, that exports the variables below. Its comments say how each input was made and which QEMU commit it pins.

```sh
. "$SHOJI_BENCH/ip32/ip32.env"      # or the env file's path; one family at a time
tools/bench/check ip32             # every path exists, every binary runs; or: tools/bench/check path/to/ip32.env
```

`tools/bench/check FAMILY-or-ENV...` sources each env in a clean environment (a variable left over from another family does not count), then prints one line per variable the env exports: `ok`, `MISSING` (the check fails) or `absent` (a run-tool-only input, not needed to land). It runs each QEMU with `--version` and the iris binary with `--machine help`, and exits 1 when anything is missing. A family name is looked up as `$SHOJI_BENCH/FAMILY/FAMILY.env`, so set `SHOJI_BENCH` to the bench directory. [`example.env`](example.env) is a commented template with placeholders.

An env file is lab state, not source: it names this host's paths and pins QEMU builds, so it stays out of the repository and only the person who refreshes the bench edits it. A new person copies `example.env` and fills in what they have.

## Variables

| Variable | What it is | Read by | Set by |
|---|---|---|---|
| `SHOJI_BENCH` | the bench directory | `tools/build` (defaults each `*PROM_PAYLOAD` to the bench's image of that name when it is unset), `boot` (the Indigo2 Express files). Unset, no payload is defaulted and the PROM differentials skip and say so | every env |
| `QEMU` | `qemu-system-mips64` of the `sgi-origami` branch, built for the machines the family has | `tools/bootcheck/boot` for the Origin, Fuel and Octane checks, `devarc/run-qemu.py` | every env but `ip22` |
| `QEMU_O2` | the O2 checks' `qemu-system-mips64` (the same binary as `QEMU` since the O2 reached trunk) | `boot` for the `o2-*` checks, `o2play`, `ip32/prom/tools/run/dialog.sh` and the dialogue scripts | `ip32` |
| `IRIS` | a directory holding the `iris` emulator and its `mkvh` tool, as `tools/release/build-iris` makes them from the release's pin (`tools/release/iris.toml`); the byte-order switch checks need `v2026.12.28` or later | `boot` for the Indy and Indigo2 checks, `devarc/run-iris.py`, `ip22/run-iris.sh` | `ip22` |
| `NT_KITS` | the software mirror; the NT 4.0 Workstation CD is `ftp.zx.net.nz/Media/Microsoft/NTWKS40A.iso` under it (the Server CD `NTSVR40C.iso` beside it for the server checks) | `boot` and `tools/build images`, which unpack the DDK kits from it | every env |
| `SETUP_DISKS` | where the Setup checks keep the disks they make, one directory per check and input key, each with `disk.raw`, `provenance.toml` and the Setup log. The first desktop run on new inputs makes its disk (about 20 minutes on a busy host), so it may start empty | `boot` (`setup_disk`) | every env |
| `INSTALLED` | a net-installed IRIX disk image, raw | the checks that still boot an IRIX install (see the [bootcheck table](../bootcheck/README.md)) | `ip27`, `ip30`, `ip32`, `ip35` |
| `IRIX_DISKS` | a directory of published IRIX images (`NAME.chd`) the return checks boot back into. `tools/bootcheck/fetch-irix-disk DIR FAMILY` downloads and verifies one; the directory can be a link to scratch that has since expired | the `*-return` and `o2-prom-irix` checks | `ip35` so far |
| `EXPRESS_KERNEL_FILES` | the same four files with the IRIX kernel's console pair. Unset, `boot` uses `SHOJI_BENCH/ip22/express-files-kernel` | `indigo2-express-gdi-kernel` | `ip22` |
| `EXPRESS_FILES` | a directory holding `gr2hq2`, `gr2ge7`, `gr2t60` and `gr2t72`, the Express board's console files cut by `tools/ntsetup/irixfw`. Unset, `boot` uses `SHOJI_BENCH/ip22/express-files` | `indigo2-express-*` checks | `ip22` |
| `PROM_UNPACK` | promkit's unpack of the O2's 4.18 PROM image (`ip32prom.image.prom.json` and `segments/`) | the stock side of the O2 comparisons: `tools/pack`'s checks, the `ip32/prom/tools/run` capture scripts, `tools/build` (the `ip32prom` differential, as `IP32PROM_PAYLOAD`); also the switch that picks the PROM route in `boot`'s audio, serial and network checks. The image build does not read it | `ip32` |
| `SHOJI_PROM_FIRMWARE` | no longer read: the firmware's fonts and bitmaps are the committed files in `ip32/prom/data`. A bench env file may still export it | nothing | `ip32` |
| `IP22PROM_PAYLOAD`, `IP24PROM_PAYLOAD`, `IP27PROM_PAYLOAD`, `IP30PROM_PAYLOAD`, `IP35PROM_PAYLOAD`, `IO6_PROM` | SGI's PROM images, one file each (the 6.156 CPU payload and the base I/O image for the Origin 2000, 6.210 for the Origin 300 family, 5.3 revisions for the Indy and Indigo2) | the PROM differentials of the landing build, the chain checks | the family's own env |
| `QEMU_SRC` | a QEMU source-tree stand-in for the captures: `build-fast/qemu-system-mips64`, the machine catalogue and the plugin header, from one commit | `tools/compare/scenario.py --qemu` | `ip32` |
| `SHOJI_RUNS_DIR` | the directory the run tool keeps its runs in | the captures that need the run tool | every env |
| `SHOJI_RUN_TOOL` | the run tool's executable | the captures that need the run tool | the person's shell |
| `SHOJI_SCRATCH` | a directory for bulk data: it holds `tmp` (the default work directory of `tools/build`) and `cache` (the shared build cache, in `cache/shoji`) | `tools/build`, `tools/buildcache`, `tools/o2play` (its image cache) | every env |
| `IP24_TRANSLATED_IMAGE` | the Indy PROM translated from SGI's, the flash image [`tools/recomp-image/build-image`](../../recomp/README.md#the-translated-indy-prom-in-one-command) writes from your stock image (`DIR/ip24-translated.bin`). It holds SGI data | `indy-translated-desktop` | `ip22` |
| `IRIX_DIST_URL` | the base URL the published IRIX images are downloaded from (`BASE/RELEASE/NAME.chd`) | `tools/bootcheck/fetch-irix-disk` | every env |
| `BOOTSLOT_PARTITION`, `BOOTSLOT_QOS` | the Slurm partition and QOS `tools/bootslot/bootslot` submits to; unset, the cluster's defaults apply | `tools/bootslot/bootslot` | every env |

The tools name a variable they need and stop when it is unset; none falls back to a path of its own.

## What still needs the run tool

The run tool (a launcher for the emulators that makes runs, scratch directories and traces) is not part of this repository and nothing here replaces it.
`SHOJI_RUN_TOOL` names its executable.

| What | Why it stays | In a landing? |
|---|---|---|
| PROM captures: `tools/compare/scenario.py` for the QEMU machines (o2, octane, origin200, origin300), the `ip32/prom/tools/run/run-*.sh` capture scripts, `ip27/prom/tools/trial.sh`, `ip27/baseio/tools/trial.sh`, `ip32/prom/firmware/tests/record/ip32_alt_copy_qemu.py`, `ip32/prom/tools/run/stop_at_end.py` | they trace every guest instruction and bus access with the pc-trace plugin through the run tool's `run prom`, and attach its debugger container to a paused guest. QEMU has no equivalent; they need `SHOJI_RUN_TOOL`, `SHOJI_RUNS_DIR` and `QEMU_SRC` | no: no landing step runs them. The Indy and Indigo2 captures run on iris and need none of it |

The PROM dialogue scripts (`dialog.sh`, `dlg.sh` and the boot, monitor and memory dialogue scripts under `ip32/prom/tools/run`) and every boot check run the bench's QEMU directly, with no run tool. `ip32/prom/tools/run/o2dialog.py --gdb SOCKET` serves QEMU's gdbstub for a debugger to attach to.
