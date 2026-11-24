//! Layouts of the volume header filesystem: the block a filesystem entry is called with, the
//! volume header on the disk and the small node kept for an open file.

// The block a filesystem entry is called with, the tail of the file entry from its filesystem
// operation word: what to do, the device node and driver, the entry, the name, the buffers.
pub const FS_OP: u32 = 0x00;
pub const FS_COMPONENT: u32 = 0x04;
pub const FS_DRIVER: u32 = 0x08;
pub const FS_ENTRY: u32 = 0x0c;
pub const FS_PATH: u32 = 0x10;
pub const FS_BUFFER: u32 = 0x14;
pub const FS_FILE: u32 = 0x1c;

// Control requests the device driver is given.
pub const IOCTL_GET_VOLUME_HEADER: u32 = 0x6406;
pub const IOCTL_SET_RETRIES: u32 = 0x641d;
/// What the retry request is given the address of a word holding: the number of retries.
pub const RETRIES: u32 = 0x200;

// ARCS error codes beyond the ones arcs_io names.
pub const EAGAIN: u32 = 3;
pub const ENAMETOOLONG: u32 = 12;
pub const ENOENT: u32 = 14;
pub const ENOMEM: u32 = 16;

/// The word at the start of a volume header.
pub const VOLUME_HEADER_MAGIC: u32 = 0x0be5_a941;

// The volume header: 0x200 bytes, a directory of 15 files at 0x48, the partition table at 0x138
// and the checksum word at 0x1f8.
pub const HEADER_BYTES: u32 = 0x200;
pub const FILES: u32 = 15;
pub const FILE_LIST: u32 = 0x48;
pub const FILE_ENTRY_BYTES: u32 = 0x10;
pub const FILE_NAME_BYTES: u32 = 8;
pub const FILE_BLOCK: u32 = 8;
pub const FILE_BYTES: u32 = 12;
pub const PARTITIONS: u32 = 0x138;
pub const PARTITION_BYTES: u32 = 12;
pub const PARTITION_BLOCKS: u32 = 0;
pub const PARTITION_FIRST: u32 = 4;
pub const PARTITION_TYPE: u32 = 8;
pub const CHECKSUM: u32 = 0x1f8;
/// A free directory slot's block number, and the block of an open directory.
pub const NO_BLOCK: u32 = u32::MAX;

/// The longest name, with its brackets, an open takes.
pub const PATH_LIMIT: u32 = 0x3f;
/// The node of an open file: a copy of its directory entry (name, block, size).
pub const NODE_BYTES: u32 = 0x10;
pub const NODE_BLOCK: u32 = 8;
pub const NODE_SIZE: u32 = 12;
pub const SECTOR: u32 = 0x200;

// The directory entry a listing writes, 0x28 bytes: a length word, an attribute byte, the name.
pub const LISTING_BYTES: u32 = 0x28;
pub const LISTING_NAME_LENGTH: u32 = 8;
pub const ATTRIBUTE_FILE: u32 = 1;
pub const ATTRIBUTE_DIRECTORY: u32 = 0x11;

// The file information answer, 0x44 bytes.
pub const INFO_BYTES: u32 = 0x44;
pub const INFO_SIZE: u32 = 0x0c;
pub const INFO_POSITION: u32 = 0x14;
pub const INFO_KEY: u32 = 0x18;
pub const INFO_ATTRIBUTE: u32 = 0x20;
pub const INFO_NAME: u32 = 0x21;
pub const INFO_NAME_LENGTH: u32 = 0x1f;

// Host-test memory: where the model puts what a test scripts. The headers sit where the stock
// statics do, so the addresses a driver is given read the same in a recording.
pub const SIM_ENTRY: u32 = 0x81a6_0000;
/// The filesystem block is the tail of the file entry, from its filesystem operation word.
pub const SIM_FS: u32 = SIM_ENTRY + 0x38;
pub const SIM_COMPONENT: u32 = 0x81a6_0200;
pub const SIM_PATH: u32 = 0x81a6_0300;
pub const SIM_NODE: u32 = 0x81a6_0400;
pub const SIM_TRANSFER: u32 = 0x81a6_1000;
pub const SIM_PROBE_HEADER: u32 = 0x8106_f950;
pub const SIM_OPEN_HEADER: u32 = 0x8106_fb50;
pub const SIM_BUFFER: u32 = 0x81a7_0000;
pub const SIM_DRIVER: u32 = 0x8190_0000;
