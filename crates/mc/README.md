# mc

The memory controller of the Indy and Indigo2. The register block is the same on both machines. Each 64-bit
register answers at two word addresses, and a little-endian CPU uses the even one.

The crate covers CPU control (CPUCTRL0), the bus-error latches (CPU and GIO address and status), the SYSID
revision, and the refresh-period counter (RPSS, 100 ns per tick). CPUCTRL0 has five bits the code names:
interrupt enable, `WR_ST` (resets the CPU and keeps refresh running, so RAM stays), `SIN` (same effect as
cycling power), `WRST` (warm reset of the CPU alone) and `LITTLE` (bit 18, the little-endian register view).
`with_little` and `set_little` set `LITTLE` without writing a reset request back.

**Hardware.** MC on the Indy (IP24) and Indigo2 (IP22). The code reads the revision from SYSID's low nibble.

**Sources.** The SGI MC specification, sections 4 and 5, read as a published manual; the `LITTLE` position is also NetBSD's `IMC_CPUCTRL0_LITTLE`. Clearing the error status
registers by writing zero is a software expectation from Linux.

Unsure: whether `WR_ST` keeps the MEMCFG registers on hardware. The windy notebook (2026-11-24) and the design's
risks list say this is unknown.

Chips reading repository: the commit the windy design pins (`07d75a13`). The pages were not re-read for this README.

**Build and test.** The crate has no tests of its own. Its code runs under the host tests of `ip22hw`
(`tests_mc.rs`):

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p ip22hw
```

Run it after `tools/build image`, in a new empty directory for `WORK`.

**Design and notebook.** [windy-nt-platform.md](../../docs/designs/windy-nt-platform.md) (sections 3 and 4.8).
[windy.md](../../docs/notebooks/windy.md) (2026-11-24) records the move into this crate.
