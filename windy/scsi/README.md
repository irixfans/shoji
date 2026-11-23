# windy/scsi

`wdhpc3.sys`, a ScsiPort miniport for the WD33C93A behind the Indy's HPC3
(`[Map.SCSI] wdhpc3 = *WD33C93`). The controller logic is in
[`crates/ip22hw`](../../crates/ip22hw) and runs on the host; this crate is the
NT glue.

Build and check the image (kits unpacked in `$W/kits` by
`tools/toolchain/extract.sh`, this checkout at `$W/shoji`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /w/shoji/windy/scsi/build.sh
```

It ends with `check-image.py`: machine `0x166`, native subsystem, relocations,
and imports from `scsiport.sys` only, from a fixed list of names.

Scope: one request at a time, asynchronous transfers, no disconnect or
reselection, no tagged queueing. The chip runs each request as one
Select-with-ATN-and-Transfer command; a target that goes to Status early
(short data) is finished by hand.

Not yet run under NT. Running it needs the Windy HAL (interrupt vector for
level 0, vector 1; `HalGetAdapter`; `HalFlushIoBuffers`; GIO_MISC bit 1 set
with `ip22hw::hpc3::set_descriptor_endian_little`), the boot chain and an
ARC tree with a `WD33C93` controller node, and an NT install image whose
`TXTSETUP.SIF` and `Services\wdhpc3` entry load the driver at boot.
