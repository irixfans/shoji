# chainload

The shared parts of the chain loader: a big-endian program that SGI's stock PROM boots from a volume header, stages what the
little-endian ARC stage needs, and restarts the CPU little-endian. The design and the per-machine mechanisms are in
[chain-load](../../docs/designs/chain-load.md). The board programs that use this crate are [`chainload/ip22`](../../chainload/ip22)
(the Indy's stub and PROM hook) [`chainload/ip27`](../../chainload/ip27) (the Origin 200 and 2000 shim) and [`chainload/ip35`](../../chainload/ip35) (the Origin 300 family's).

## What is in it

- `arcs`: the `Arcs` trait (console, open, read, close, environment) a board implements over the PROM's call convention, and the
  staging logic over it: `load` reads a whole file in chunks, `sibling_path` names a file beside the program on the same device,
  `swap_words` turns a staged image around for a word-invariant little-endian memory view.
- `ip22`: where the Indy's stub stages the layer, the nine-word hand-off block the modified PROM's hook reads, and the MC values that
  move a RAM bank to physical 0.
- `ip27`: where the Origin shim stages the layer and its saved-data record in RAM, the Hub registers it saves, and the Hub's reset store.
- `ip35`: where the Origin 300 family's record and layer sit in the flash tail and are copied to RAM, the Bedrock's memory configuration register and how its bank codes decode, and the network interface's reset stores.
- `saved`: the saved-data record the shim leaves for the little-endian side: the entry, a few Hub register values to put back after the
  cold reset, the memory ranges the PROM configured and an environment. It is bytes with big-endian fields and a byte sum of zero, so a
  reader of either order accepts it and a damaged one is refused.

## Sources

The SPB and firmware vector of the Origin PROM are what a run of 6.156 on QEMU shows at physical `0x1000` (observed). The memory
configuration word's bank codes are chips `devices/hub_md`. The Indy values are the ones the stub and hook already used. Nothing here
reads SGI source.

## Build and test

`tools/build host-tests` runs `cargo test -p chainload`. The programs are built by `ntarc/build.sh ip22` and
`chainload/ip27/build.sh` and `chainload/ip35/build.sh`.
