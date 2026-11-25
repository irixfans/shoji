# wd33c93

The WD33C93A SCSI controller behind the Indy's HPC3. The crate has the register numbers, command codes and
status decoding (`lib.rs`). `controller` is the state machine that runs one request at a time: it starts with
Select-with-ATN-and-Transfer and finishes from the interrupt. It does not disconnect, reselect or negotiate
synchronous transfers. The Identify message it sends has the disconnect bit clear, so a target holds the bus for
the whole command. The controller reaches the chip through a `WdRegs` trait, which the HPC3 register layer
implements.

**Hardware.** WD33C93A, as used on the HPC3's SCSI channels in the Indy (IP24) and Indigo2 (IP22). The data sheet
is dated November 1990. Unsure: the 20 MHz chip clock is a software expectation from Linux, per the design.

**Consumer.** `drivers/wd33c93`, which builds `wd33c93.sys`, a ScsiPort miniport.

**Sources.** The WD33C93A data sheet, read as a published manual.

Chips reading repository: the commit the windy design pins (`07d75a13`). The pages were not re-read for this README.

**Build and test.** The crate has no tests of its own. Its code runs under the host tests of `ip22hw`:

```sh
tools/toolchain/ctr WORK sh /src/tools/toolchain/test-host.sh . -p ip22hw
```

Run it after `tools/build image`, in a new empty directory for `WORK`.

**Design and notebook.** [windy-nt-platform.md](../../docs/designs/windy-nt-platform.md) (section 5.1).
[windy.md](../../docs/notebooks/windy.md) records NT boots that read the disk through this controller.
