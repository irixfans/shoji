# chainload

The big-endian programs of the chain loader, one directory per board family. Each is a small part over the shared crate
[`crates/chainload`](../crates/chainload); the design is [chain-load](../docs/designs/chain-load.md).

| Directory | Machine | What it is | How it is started |
|---|---|---|---|
| `ip22` | Indy (IP24), Indigo2 (IP22) | `stub`: stages the layer and the environment seed, moves a RAM bank to physical 0 and calls the PROM's own byte-order flip (feature `indigo2`: the IP22 5.3 Rev E PROM's routine). `hook`: the 24 words the modified PROM chip's reset path jumps to | the stock PROM boots `stub` from the volume header (`boot -f dksc(0,1,8)stub`); iris loads the chip image with the hook patched in |
| `ip27` | Origin 200 and 2000 (IP27 software platform) | `shim`: writes the dual-order boot block into the node flash, clears mode-word bit 15 and cold-resets the node | the stock PROM boots `shim` from the volume header with a mode: `status`, `install`, `commit` or `restore` |
| `ip35` | Origin 300, 350, Fuel and Tezro (IP35 software platform) | `shim`: writes the dual-order boot block and a stub into the node flash, the record and layer into its tail, clears mode-word bit 15 and resets the node | as `ip27` |

`ip27/build.sh OUTDIR` and `ip35/build.sh OUTDIR` build the shims, `devarc/build.sh ip27chain` and `ip35chain` their layers; `devarc/build.sh ip22 OUTDIR` builds the Indy stub with the layer. The boot disk is made by
[`tools/vhdisk`](../tools/vhdisk), and `tools/bootcheck/boot origin200-desktop` with `STAGE=chain` runs the Origin 200 route end to end on QEMU, and `tools/bootcheck/boot origin300-prom-desktop` the Origin 300's.
