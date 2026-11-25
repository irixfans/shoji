# hpc3

The HPC3 I/O chip of the Indy and Indigo2. `Regs` is the register layer the devices behind it use: one SCSI
channel's DMA registers, the WD33C93A, the Ethernet channels and the GIO_MISC register. `dma` builds DMA
descriptor chains. `enet` holds the Ethernet channel registers and bits.

The crate is little-endian. Word registers are not byte-swapped (`WORD_SWAP` is false). The 8-bit devices sit in
bits 7:0 and are reached at byte offset 0. GIO_MISC's descriptor-endian bit is set for a little-endian CPU, so
descriptor words are plain `u32`.

**Hardware.** HPC3 in the Indy (IP24) and Indigo2 (IP22). The crate does not state a chip revision. Unsure:
which revision the boot tests ran against.

**Sources.** The HPC3 specification (the Ethernet section, the SCSI section and the descriptor format, cited in
the code). Linux `sgiseeq` for the reserved-bit and Ethernet register values, a software expectation.

Chips reading repository: the commit the windy design pins (`07d75a13`). The pages were not re-read for this README.

**Build and test.** The crate has no tests of its own. Its code runs under the host tests of `ip22hw`:

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p ip22hw
```

Run it after `tools/build image`, in a new empty directory for `WORK`.

**Design and notebook.** [windy-nt-platform.md](../../docs/designs/windy-nt-platform.md) (sections 5.1 and 5.2).
[shared.md](../../docs/notebooks/shared.md) (2026-11-24) records the move out of `ip22hw`.
