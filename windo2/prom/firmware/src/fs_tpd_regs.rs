//! Layouts of the tape directory filesystem: the request block it is called with, the context of
//! an open file and the directory block of a tape.

// The request block is the file entry from `E_FS_OP` on; offsets are from its start.
pub const FS_OP: u32 = 0x00;
pub const FS_COMPONENT: u32 = 0x04;
pub const FS_DRIVER: u32 = 0x08;
pub const FS_ENTRY: u32 = 0x0c;
pub const FS_PATH: u32 = 0x10;
/// The 1 KiB transfer buffer an open file holds.
pub const FS_BUFFER: u32 = 0x14;
/// The context of the open file, 0 when none.
pub const FS_CONTEXT: u32 = 0x1c;

/// The context: the directory information of the file and a 512-byte sector buffer.
pub const CONTEXT_BYTES: u32 = 8;
pub const CONTEXT_INFO: u32 = 0;
pub const CONTEXT_SECTOR: u32 = 4;

/// The directory information of a file: 16 name bytes, the first block, the size in bytes.
pub const INFO_BYTES: u32 = 0x18;
pub const INFO_BLOCK: u32 = 0x10;
pub const INFO_SIZE: u32 = 0x14;

/// The directory block: a header, then 20 entries of the same shape as the information.
pub const DIRECTORY_FIRST: u32 = 0x20;
pub const DIRECTORY_ENTRIES: u32 = 20;
pub const NAME_BYTES: u32 = 16;

/// A name the filesystem accepts is shorter than this.
pub const PATH_LIMIT: u32 = 63;
pub const SECTOR: u32 = 0x200;
pub const NO_BLOCK: u32 = u32::MAX;

/// What a directory listing returns for each file: the name length, the attribute and the name.
pub const LISTING_BYTES: u32 = 40;
pub const LISTING_ATTRIBUTE: u32 = 4;
pub const LISTING_NAME: u32 = 5;
pub const LISTING_NAME_END: u32 = 21;

/// An ARCS FILE_INFORMATION, as written for a file.
pub const FILE_INFORMATION_BYTES: u32 = 0x44;
pub const FILE_INFORMATION_WORDS: usize = 17;
pub const FI_END_LOW: u32 = 0x0c;
pub const FI_POSITION_LOW: u32 = 0x14;
pub const FI_TYPE: u32 = 0x18;
pub const FI_NAME_LENGTH: u32 = 0x1c;
pub const FI_ATTRIBUTES: u32 = 0x20;
pub const FI_NAME: u32 = 0x21;
pub const FI_NAME_COPY: u32 = 31;
pub const ATTRIBUTE_FILE: u32 = 1;
pub const ATTRIBUTE_DIRECTORY: u32 = 0x11;

// ARCS error codes this module returns besides the ones arcs_io names.
pub const EAGAIN: u32 = 3;
pub const ENAMETOOLONG: u32 = 12;
pub const ENOMEM: u32 = 16;
pub const EROFS: u32 = 21;

/// Registered for the components whose type mask has this bit: tape controllers and units.
pub const TYPE_MASK_TAPE: u32 = 4;

// Host tests: the file entry (the request block is inside it), the tape component, the path, and
// the caller's buffer.
pub const SIM_ENTRY: u32 = 0x81a7_0000;
pub const SIM_COMPONENT: u32 = 0x81a7_1000;
pub const SIM_PATH: u32 = 0x81a7_2000;
pub const SIM_DEST: u32 = 0x81a8_0000;
pub const SIM_DRIVER: u32 = 0x8190_0000;
/// Host tests: the FNV-1a constants of the hash the fixture keeps for long regions.
pub const SIM_FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
pub const SIM_FNV_PRIME: u64 = 0x0100_0000_01b3;
