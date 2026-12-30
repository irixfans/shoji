# chainload

The big-endian programs of the chain loader, one directory per board family. Each is a small part over the shared crate
[`crates/chainload`](../crates/chainload); the design is [chain-load](../docs/designs/chain-load.md).

| Directory | Machine | What it is | How it is started |
|---|---|---|---|
| `ip22` | Indy (IP24), Indigo2 (IP22) | `nt`: switches the CPU to little-endian with the PROM's own byte-order flip (feature `indigo2`: the IP22 5.3 Rev E PROM's routine) | the one-image flash's big-endian half boots `nt` from the volume header when `OSLoader` names it |
| `ip27` | Origin 200 and 2000 (IP27 software platform) | `shim`: writes the dual-order boot block into the node flash, clears mode-word bit 15 and cold-resets the node | the stock PROM boots `shim` from the volume header with a mode: `status`, `install`, `commit` or `restore` |
| `ip35` | Origin 300, 350, Fuel and Tezro (IP35 software platform) | `shim`: writes the dual-order boot block and a stub into the node flash, the record and layer into its tail, clears mode-word bit 15 and resets the node | as `ip27` |

`ip27/build.sh OUTDIR` and `ip35/build.sh OUTDIR` build the shims, `devarc/build.sh ip27chain` and `ip35chain` their layers; `ip22/build.sh OUTDIR` builds the Indy's `nt`. The boot disk is made by
[`tools/vhdisk`](../tools/vhdisk), and `tools/bootcheck/boot origin200-desktop` with `STAGE=chain` runs the Origin 200 route end to end on QEMU, and `tools/bootcheck/boot origin300-prom-desktop` the Origin 300's.
