//! The MACE PCI bridge's registers and the values the scan writes to them.

/// The bridge's registers, uncached: the error flags, the control word and the configuration
/// address and data pair.
pub const MACE_PCI_BASE: u32 = 0xbf08_0000;
pub const ERROR_FLAGS: u32 = MACE_PCI_BASE + 0x04;
pub const CONTROL: u32 = MACE_PCI_BASE + 0x08;
pub const CONFIG_ADDRESS: u32 = MACE_PCI_BASE + 0xcf8;
pub const CONFIG_DATA: u32 = MACE_PCI_BASE + 0xcfc;

/// Set in the error flags when a configuration access finds no device; the access clears it.
pub const MASTER_ABORT: u32 = 0x8000_0000;
/// What start-up writes to the control word after clearing the error flags.
pub const CONTROL_START: u32 = 0xff00_0500;

/// A configuration address is the enable bit, the device select at 0x800 per slot, and the
/// register. The scan starts at slot 1 and steps one slot at a time; there are three.
pub const CONFIG_ENABLE: u32 = 0x8000_0000;
pub const FIRST_SLOT_ADDRESS: u32 = 0x8000_0800;
pub const SLOT_STRIDE: u32 = 0x800;
pub const SLOT_LIMIT: u32 = 4;

/// Configuration registers by byte offset.
pub const REG_VENDOR: u32 = 0x00;
pub const REG_DEVICE: u32 = 0x02;
pub const REG_COMMAND: u32 = 0x04;
pub const REG_REVISION: u32 = 0x08;
pub const REG_FIRST_BAR: u32 = 0x10;
pub const REG_BAR_END: u32 = 0x28;
pub const BAR_STEP: u32 = 4;

/// Vendor and device the scan leaves alone: a PCI-to-PCI bridge by IBM, whose base address
/// registers the scan does not size.
pub const SKIP_VENDOR: u32 = 0x1014;
pub const SKIP_DEVICE: u32 = 0x22;

/// No device answers with a vendor of all ones; a vendor of zero is taken the same way.
pub const NO_VENDOR: u32 = 0xffff;
/// A base address register with bit 0 set maps I/O ports, which the scan does not assign.
pub const BAR_IO: u32 = 1;
pub const BAR_ADDRESS_MASK: u32 = 0xffff_fff0;
/// The first assignable address, and the bit that marks an assigned one.
pub const FIRST_WINDOW: u32 = 0x1000;
pub const WINDOW_BIT: u32 = 0x8000_0000;
pub const WINDOW_ALIGN: u32 = 0x1000;
pub const WINDOW_SIZE_LIMIT: u32 = 1 << 20;

/// The most SCSI controllers the disk and tape routines accept; start-up sets it.
pub const SCSI_CONTROLLER_COUNT: u32 = 10;

/// The tree component for the bridge: class 4, type 0x26, flags 0, version 1 revision 10.
pub const BRIDGE_CLASS: u32 = 4;
pub const BRIDGE_TYPE: u32 = 0x26;
pub const BRIDGE_VERSION_REVISION: u32 = 1 << 16 | 10;
