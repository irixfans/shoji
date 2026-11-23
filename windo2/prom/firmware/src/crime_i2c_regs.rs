//! The two i2c line registers of the graphics engine and the devices on them.

/// Offsets from the base address the caller passes: the monitor's DDC bus and the flat panel's bus.
pub const DDC_BUS: u32 = 0x08;
pub const PANEL_BUS: u32 = 0x10;

/// A write pulls a line low (open drain). A read returns the same two bits, 1 meaning low.
pub const SDA_LOW: u32 = 1;
pub const SCL_LOW: u32 = 2;

/// Eight-bit device addresses: the monitor's EEPROM (write, read), the panel's port expander and
/// register chip, and the device probed once the panel is known.
pub const DDC_EEPROM_WRITE: u32 = 0xa0;
pub const DDC_EEPROM_READ: u32 = 0xa1;
pub const PANEL_EXPANDER: u32 = 0x70;
pub const PANEL_REGS: u32 = 0x82;
pub const PANEL_PROBE: u32 = 0x7e;

/// Registers of the panel's register chip.
pub const PANEL_REG_CONTROL: u32 = 8;
