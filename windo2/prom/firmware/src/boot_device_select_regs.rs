//! Numbers of the install device search: the component types it tells apart, the table and line sizes, and where the
//! host model places the buffers its stand-ins use.

/// A node of this type, or one whose parent has it, is a CD-ROM.
pub const TYPE_CD_ROM: u32 = 0x11;
/// A node of this type is a network adapter, booted over `bootp()`.
pub const TYPE_NETWORK: u32 = 0x14;
/// The drives the class search keeps; the search warns when it reaches this many.
pub const MAX_DRIVES: i32 = 16;
/// The line buffer, and the word buffer after it: 128 bytes each.
pub const LINE_BYTES: u32 = 0x80;
/// Words of stack the two buffers take.
pub const BUFFER_WORDS: usize = 64;

/// The path routine's buffer in the host model.
pub const SIM_PATH_BUF: u32 = 0x81a3_0000;
/// Where the model puts environment values, 0x100 apiece.
pub const SIM_ENV_VALUES: u32 = 0x81a3_1000;
