# ntglue

The NT 4.0 glue that the IOC3 drivers share. It builds no `.sys`; `ioc3ser` and `ioc3net` link it into their images.

What it holds: `say` and `say_hex` for console lines on the HAL's display string (for drivers that load before Win32: the HAL takes the display back from a video driver for the first line), `dbg` and `dbg_hex` for the same lines through `DbgPrint` (`macenet` and `ioc3net`, which load after Win32; NT shows them only to an attached kernel debugger), the NTSTATUS codes the drivers return,
the offsets of the device object, driver object and IRP fields (MIPS o32, probed from the DDK headers with clang, as the
header says), `complete` for finishing an IRP, and `find_ioc3` and `map_ioc3`. `find_ioc3` scans buses 0 and 1, slots 0
to 7, for the IOC3's PCI ID, which the `ioc3` crate holds, and returns the bus with the BAR. `map_ioc3` translates that
BAR through the HAL; address space 1 means the HAL's pointer is used as it is, and anything else is mapped with
`MmMapIoSpace`.

`ioc3kbd` and `ps2port` keep their own copies of the field offsets, and `ioc3kbd` its own bus scan, so this crate is not
the only copy.

It has no host tests of its own. Its users' boot checks exercise it: `origin200-serial` for `ioc3ser`, and
`origin200-net` for `ioc3net`.

See the [Origin design](../../docs/designs/origint-nt-platform.md) for the drivers it serves.
