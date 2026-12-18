# wd33c93

`wd33c93.sys`, a ScsiPort miniport for the WD33C93A behind the Indy's and Indigo2's HPC3
(`[Map.SCSI] wd33c93 = *WD33C93`). The controller logic is in
[`crates/wd33c93`](../../crates/wd33c93) over [`crates/hpc3`](../../crates/hpc3) and runs on the host; this crate is the
NT glue.

Build and check the image (kits unpacked in `$W/kits` by
`tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/wd33c93/build.sh
```

It ends with `tools/toolchain/check-scsiport.py`: machine `0x166`, native subsystem, relocations,
and imports from `scsiport.sys` only, from a fixed list of names.

Channels: `HwFindAdapter` takes the channel from the chip range the configuration tree gives (`hpc3::scsi_channel_for`):
the Indy's tree lists one, the Indigo2's two (the second at HPC3 + 0x48000, interrupt vector 2), and a call with no channel
left returns not-found. With no range at all the first call is the first channel.

Scope: one request at a time, asynchronous transfers, no disconnect or
reselection, no tagged queueing. The chip runs each request as one
Select-with-ATN-and-Transfer command; a target that goes to Status early
(short data) is finished by hand. A read whose buffer is not aligned to the
128-byte secondary-cache line goes through a bounce buffer in the uncached
extension and is copied out on completion.
The crash dump's copy of ScsiPort gives the miniport under 8 KiB of uncached extension, so when the 64 KiB bounce buffer is
refused the miniport asks again with 4 KiB, and a longer read that needs bouncing then fails (the dump reads only sense data).

Run under NT on iris (spike/indy-nt-disk, which puts a little-endian channel's byte stream at
the CPU's lane): loaded as a boot-start miniport by `originit`'s `bigdisk.sh` with `MINIPORT=wdhpc3` (the file is `wd33c93.sys`; a seven-character service name stopped the Indy with STOP 0x1E, a six-character one did not, cause not found), it
scanned targets 1 and 2 and the boot read 777 READ(10) and 167 WRITE(10) commands from the NT disk before
Win32 start-up stopped at the missing display driver. Needs the Windy HAL (interrupt vector for level
0, vector 1; `HalGetAdapter`; `IoMapTransfer`; GIO_MISC bit 1 set with
`hpc3::set_descriptor_endian_little`), the boot chain and an ARC tree with a `WD33C93`
controller node. The layer still reads its files from the RAM disk, not through this driver.
