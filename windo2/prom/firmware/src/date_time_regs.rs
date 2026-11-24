//! The clock's registers as the date code uses them. Each register is one byte at `regs::ISA_WINDOW`
//! plus `index * ISA_REG_STRIDE`. The control byte the power-request poll uses is another register
//! (`regs::ISA_REG_B`); the date code reads and writes index 0x0b.

pub const REG_SECONDS: u32 = 0x00;
pub const REG_MINUTES: u32 = 0x02;
pub const REG_HOURS: u32 = 0x04;
pub const REG_DAY_OF_WEEK: u32 = 0x06;
pub const REG_DAY: u32 = 0x07;
pub const REG_MONTH: u32 = 0x08;
pub const REG_YEAR: u32 = 0x09;
pub const REG_A: u32 = 0x0a;
pub const REG_B: u32 = 0x0b;
pub const REG_CENTURY: u32 = 0x48;

/// Register A: the divider field, the bank select and the update-in-progress flag.
pub const A_DIVIDER_MASK: u8 = 0x60;
pub const A_DIVIDER_RUNNING: u8 = 0x20;
pub const A_BANK_SELECT: u8 = 0x10;
pub const A_UPDATE_IN_PROGRESS: u8 = 0x80;
pub const A_SET_DIVIDER: u8 = 0x20;
pub const A_CLEAR_BIT_6: u8 = 0x40;
/// Register B: the bits the reset sets (0x82), the binary-mode bit it clears and the freeze bit it clears.
pub const B_SET_BITS: u8 = 0x82;
pub const B_BINARY_MODE: u8 = 0x04;
pub const B_FREEZE: u8 = 0x80;
