# macekbd

`macekbd.sys`, a keyboard and mouse port driver for the O2's MACE PS/2 ports, in place of `i8042prt.sys`. The port logic is
the shared [`ps2port`](../ps2port) core; this crate supplies the MACE access. The register map is
[`crates/mace`](../../crates/mace) (`mace::ps2`) and the scan-code table is [`crates/ps2`](../../crates/ps2), both
host-tested.

Serves the O2 (IP32). The two PS/2 ports are MACE's: keyboard on port 0 and mouse on port 1. The O2 has no 8042, so
`i8042prt.sys` cannot drive them.

Access: MACE's PS/2 registers are 64-bit, so the driver reads and writes them with `ld` and `sd`, assembled in MIPS III
mode. That is why the build passes `--allow-sd`. Mouse input is three-byte packets; the keyboard's set 2 codes become set
1 through the shared translator.

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/macekbd/build.sh
```

Run: `STAGE=ntarc QEMU_O2=... tools/bootcheck/boot o2-desktop`. The console prints `macekbd: ready`, and a
Ctrl+Alt+Delete sent through the MACE keyboard reaches the Logon Information dialog.

Sources: the MACE 2.0 specification (register offsets, the PS/2 block's Table 70, established in the O2 design); the
sequence the shipped PROM uses to bring the ports up and the keyboard's replies, which the notebook records as the PROM's
and Linux's expectation (software expectation). The QEMU model is the test bench, not a source.

Unsure: scan code set 3, LED control and key repeat are unverified; there is no wheel mouse support; no real O2 has run
this driver.

See [the O2 design, 4.2](../../docs/designs/windo2-nt-platform.md#4-2-keyboard-and-mouse-new-port-driver) and the
[O2 notebook](../../docs/notebooks/windo2.md) (2026-11-24, the NT ARC stage run).
