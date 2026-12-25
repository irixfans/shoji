# About shoji

shoji runs Windows NT 4.0 for MIPS on emulated SGI machines. It adds what Microsoft never shipped for them: firmware, HALs and drivers. This first
release is a tech preview and has only run in emulators.

The source is at [github.com/irixfans/shoji](https://github.com/irixfans/shoji). To report a problem, open an issue there with the machine,
the release, the emulator version, the PROM image and the serial log. Results from real hardware are the most useful of all.

## Licence

Our code is under the BSD 3-Clause [licence](../../LICENSE). Each release archive has the third-party notices in `NOTICES`. The Broadcom
Ethernet driver adapts OpenBSD's `bge` driver: this product includes software developed by Bill Paul. `ql12160.sys` carries QLogic's firmware,
and the Adaptec AIC-7880 sequencer code is Adaptec's and Justin Gibbs's.

- The source and the release archives contain no Microsoft files. The ready-made disks contain Microsoft's Windows NT 4.0.
- The rebuilt PROMs for the Indy and the Origins contain SGI's PROM code. The O2's contains SGI's art, sound and data files.
