# macekbd

`macekbd.sys`, a keyboard and mouse port driver for the O2's MACE PS/2 ports. Setup installs it under its own file and service name: the stage's `SGI-MACE-KEYB` and `SGI-MACEM` nodes map to it, and Microsoft's `i8042prt.sys` stays untouched. The port logic is
the shared [`ps2port`](../ps2port) core; this crate supplies the MACE access. The register map is
[`crates/mace`](../../crates/mace) (`mace::ps2`) and the scan-code table is [`crates/ps2`](../../crates/ps2), both
host-tested.

Serves the O2 (IP32). The two PS/2 ports are MACE's: keyboard on port 0 and mouse on port 1. The O2 has no 8042, so
`i8042prt.sys` cannot drive them.

Access: MACE's PS/2 registers are 64-bit, so the driver reads and writes them with `ld` and `sd`, assembled in MIPS III
mode. That is why the build passes `--allow-sd`. Mouse input is three-byte packets, or four when the mouse answers the wheel handshake; the
keyboard's set 2 codes become set 1 through the shared translator. The driver sets `HOST_COMMANDS`, so the class driver's lock LEDs and
typematic rate go to the keyboard and the mouse is asked for its wheel ([`ps2port`](../ps2port)).

Build and check the image (kits unpacked in `$W/kits` by `tools/toolchain/extract.sh`, this checkout mounted at `/src`):

```sh
NT_KITS=/path/to/mirror tools/toolchain/ctr $W sh /src/drivers/macekbd/build.sh
```

Run: `QEMU_O2=... tools/bootcheck/boot o2-desktop`. The console prints `macekbd: ready`, and a
Ctrl+Alt+Delete sent through the MACE keyboard reaches the Logon Information dialog. `o2-input` traces QEMU's PS/2 model through the same boot and
reads the lock LED commands, NT's typematic setting and the wheel handshake and packets from it.

Sources: the MACE 2.0 specification (register offsets, the PS/2 block's Table 70, established in the O2 design); the
sequence the shipped PROM uses to bring the ports up and the keyboard's replies, which the notebook records as the PROM's
and Linux's expectation (software expectation). The QEMU model is the test bench, not a source.

Unsure: the LED, typematic and wheel exchanges have run in a guest only against QEMU's keyboard and mouse model (`o2-input`, 2026-12-18), and no real O2 has run this driver. The driver
never selects a scan code set, so the keyboard stays in set 2, which the translator reads; no source in chips `devices/mace_ps2` says which set IRIX asks for.

See [the O2 design, 4.2](../../docs/designs/windo2-nt-platform.md#4-2-keyboard-and-mouse-new-port-driver) and the
[O2 notebook](../../docs/notebooks/windo2.md) (2026-11-24, the NT ARC stage run).
