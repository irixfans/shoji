//! Layouts for the network loaders: the filesystem call block, the TFTP record kept for each
//! controller, the BOOTP packet and the tape directory.

// The block a filesystem driver is called with (it lies inside the file entry, see `arcs_io`).
pub const FS_OP: u32 = 0x00;
pub const FS_COMPONENT: u32 = 0x04;
/// The device driver routine the filesystem sends its requests through, and the file entry.
pub const FS_DRIVER: u32 = 0x08;
pub const FS_ENTRY: u32 = 0x0c;
/// The file name after the device, as the open was given it.
pub const FS_PATH: u32 = 0x10;
/// The 1 KiB buffer the open allocated for packets; 0 when there is none.
pub const FS_BUFFER: u32 = 0x14;

// Filesystem operations.
pub const FS_OP_PROBE: u32 = 0;
pub const FS_OP_OPEN: u32 = 1;
pub const FS_OP_CLOSE: u32 = 2;
pub const FS_OP_READ: u32 = 3;
pub const FS_OP_WRITE: u32 = 4;
pub const FS_OP_DIRECTORY_ENTRY: u32 = 5;
pub const FS_OP_READ_STATUS: u32 = 6;
pub const FS_OP_FILE_INFORMATION: u32 = 7;

// Words of the file entry the loaders use.
pub const E_OP: u32 = 0x00;
pub const E_BUFFER: u32 = 0x0c;
pub const E_COUNT: u32 = 0x10;
/// The file position: the high word must be zero, the low word is the byte offset.
pub const E_POSITION_HIGH: u32 = 0x14;
pub const E_POSITION_LOW: u32 = 0x18;
pub const MODE_WRITE: u32 = 0x2;
pub const MODE_DIRECTORY: u32 = 0x400;

// The component type of a network device.
pub const TYPE_NETWORK: u32 = 0x25;
pub const COMPONENT_TYPE: u32 = 0x04;

// Errors the loaders give (the ARCS codes).
pub const EINVAL: u32 = 7;
pub const EIO: u32 = 8;
pub const ENAMETOOLONG: u32 = 0xc;
pub const ENOENT: u32 = 0xe;
pub const ENXIO: u32 = 0x14;
pub const EROFS: u32 = 0x15;
pub const EBADF: u32 = 4;
pub const EBUSY: u32 = 5;
pub const EADDRNOTAVAIL: u32 = 0x1f;
pub const ETIMEDOUT: u32 = 0x20;
pub const EPROTO: u32 = 0x21;
pub const ENOSERVER: u32 = 0x22;

// Device requests the entry carries to the network device: a command and an argument.
pub const DEV_OP_WRITE: u32 = 4;
pub const DEV_OP_READ: u32 = 3;
pub const DEV_OP_CONTROL: u32 = 0x10;
pub const DEV_CMD: u32 = 0x0c;
pub const DEV_ARG: u32 = 0x10;

// The TFTP record of each controller, 0x30 bytes, four of them.
pub const REC_SIZE: u32 = 0x30;
pub const REC_COUNT: u32 = 4;
/// The number of the last block received (-1 before the server first answers, 0 until block 1).
pub const R_BLOCK: u32 = 0x00;
/// Set when the last block was short: the transfer is complete.
pub const R_DONE: u32 = 0x04;
/// The block's data (a pointer into the packet buffer), the read position in it and what is left.
pub const R_DATA: u32 = 0x08;
pub const R_POSITION: u32 = 0x0c;
pub const R_LEFT: u32 = 0x10;
/// The server's port (halfword) and ours (halfword).
pub const R_SERVER_PORT: u32 = 0x14;
pub const R_LOCAL_PORT: u32 = 0x16;
/// The tape directory entry of the member being read, copied: name, then first block and size.
pub const R_MEMBER: u32 = 0x18;
pub const R_MEMBER_BLOCK: u32 = 0x28;
pub const R_MEMBER_SIZE: u32 = 0x2c;

// A TFTP packet: opcode (halfword) then block number (halfword) or the error number.
pub const TFTP_RRQ: u32 = 1;
pub const TFTP_DATA: u32 = 3;
pub const TFTP_ACK: u32 = 4;
pub const TFTP_ERROR: u32 = 5;
pub const TFTP_BLOCK_BYTES: i32 = 0x200;
/// The bytes a packet read asks for: a block and its four-byte header, and a little more.
pub const TFTP_READ_BYTES: u32 = 0x206;
/// Bytes sent for an acknowledgement and an error packet: two more than the packet holds.
pub const TFTP_ACK_BYTES: u32 = 6;
pub const TFTP_SERVER_PORT: u32 = 0x45;
pub const TFTP_TRIES: i32 = 5;
pub const TFTP_WAIT_SECONDS: u32 = 0x1e;

// The BOOTP packet, 0x12c bytes: operation, hardware type and length, transaction number, seconds,
// the addresses, the hardware address, the server's name and the boot file's.
pub const BOOTP_BYTES: u32 = 0x12c;
pub const B_OP: u32 = 0x00;
pub const B_HTYPE: u32 = 0x01;
pub const B_HLEN: u32 = 0x02;
pub const B_XID: u32 = 0x04;
pub const B_SECS: u32 = 0x08;
pub const B_CIADDR: u32 = 0x0c;
pub const B_YIADDR: u32 = 0x10;
pub const B_SIADDR: u32 = 0x14;
pub const B_GIADDR: u32 = 0x18;
pub const B_CHADDR: u32 = 0x1c;
pub const B_SNAME: u32 = 0x2c;
pub const B_FILE: u32 = 0x6c;
pub const B_VENDOR_BYTE: u32 = 0xf4;
pub const BOOTP_REQUEST: u32 = 1;
pub const BOOTP_REPLY: u32 = 2;
pub const BOOTP_SERVER_PORT: u32 = 0x43;
pub const BOOTP_CLIENT_PORT: u32 = 0x44;
pub const BOOTP_TRIES: i32 = 9;
pub const BOOTP_WAIT_SECONDS: u32 = 5;
/// Seconds added to the packet's seconds field after each timeout.
pub const BOOTP_SECS_STEP: u32 = 5;
/// The longest the host and file parts of the name may be, with the room for the name.
pub const HOST_NAME_LIMIT: u32 = 0x40;
pub const FILE_NAME_LIMIT: u32 = 0x80;
pub const PATH_LIMIT: u32 = 0x1ff;

// The tape directory: a block of 0x200 bytes; a magic number and checksum, then at 0x20 twenty
// entries of 0x18 bytes: a 16-byte name, a first block and a size.
pub const TPD_BLOCK_BYTES: u32 = 0x200;
pub const TPD_MAGIC: u32 = 0xaced_1234;
pub const TPD_MAGIC_SWAPPED: u32 = 0x3412_edac;
pub const TPD_FIRST_ENTRY: u32 = 0x20;
pub const TPD_ENTRY_BYTES: u32 = 0x18;
pub const TPD_NAME_BYTES: u32 = 0x10;
pub const TPD_ENTRY_BLOCK: u32 = 0x10;
pub const TPD_ENTRY_SIZE: u32 = 0x14;

/// A file information record: ending address (low word), position (low word), the type and the
/// attribute byte, then the name; 0x44 bytes.
pub const FI_BYTES: u32 = 0x44;
pub const FI_END_LOW: u32 = 0x0c;
pub const FI_POSITION_LOW: u32 = 0x14;
pub const FI_TYPE: u32 = 0x18;
pub const FI_ATTRIBUTES: u32 = 0x20;
pub const FI_NAME: u32 = 0x21;
pub const FI_NAME_BYTES: u32 = 0x1f;
pub const FI_ATTR_FILE: u32 = 0x01;
pub const FI_ATTR_DIRECTORY: u32 = 0x11;

/// Spinner interval for the progress display while a file is read.
pub const SPINNER_INTERVAL: u32 = 0x1e;
