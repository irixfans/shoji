//! Layouts and tables of the SCSI tape driver: the unit, the request block, the adapter's
//! sub-channel and the drive table. Names say what the code does with a field.

// A unit is 0xC0 bytes, made on the first open of an adapter and target.
/// The command descriptor block the command builders fill (byte 0 the command, byte 1 flags,
/// bytes 2 to 4 a count or length).
pub const U_CDB: u32 = 0x00;
pub const U_CDB_FLAGS: u32 = 0x01;
/// The command code of the last command run, kept after the builder has run.
pub const U_COMMAND_SAVED: u32 = 0x0a;
/// The open mode byte: bit 0 read, bit 1 write.
pub const U_OPEN_MODE: u32 = 0x0b;
/// The drive's ANSI version (inquiry byte 2, low three bits) and whether it answered as SCSI-2
/// with the sync bit.
pub const U_ANSI_LEVEL: u32 = 0x0d;
pub const U_SYNC_FLAG: u32 = 0x0e;
/// The id word of the file that has the unit open, -1 when none does.
pub const U_OWNER: u32 = 0x10;
/// Halfword of mode bits: 0x80 and 0x40 and 0x20 of its first byte, and the density code in
/// bits 5 to 12.
pub const U_MODE_BITS: u32 = 0x14;
/// The sub-channel the adapter driver gave the unit.
pub const U_SUB: u32 = 0x18;
/// A copy of the drive's table row (`TYPE_ROW_BYTES` bytes from here).
pub const U_TYPE: u32 = 0x1c;
pub const U_KIND: u32 = 0x1c;
pub const U_SENSE_STYLE: u32 = 0x1d;
pub const U_EXTRA_MODE_LEN: u32 = 0x38;
pub const U_EXTRA_MODE_PTR: u32 = 0x3c;
pub const U_DENSITY_CODES: u32 = 0x40;
pub const U_DRIVE_FLAGS: u32 = 0x44;
/// Bytes per tick the drive moves, and three timeouts in ticks (the row holds them in
/// hundredths of the unit the code uses; the unit scales them by 100).
pub const U_RATE: u32 = 0x48;
pub const U_TIMEOUT_SHORT: u32 = 0x4c;
pub const U_TIMEOUT_LONG: u32 = 0x50;
pub const U_TIMEOUT_REWIND: u32 = 0x54;
pub const U_BLOCK_DEFAULT: u32 = 0x58;
pub const U_ALIGN_DEFAULT: u32 = 0x5c;
/// The unit's request block and the one request sense uses.
pub const U_REQUEST: u32 = 0x60;
pub const U_REQUEST_SENSE: u32 = 0x64;
/// State flags (`ST_*`).
pub const U_STATE: u32 = 0x68;
/// Sense information bytes added up since the last report.
pub const U_RECOVERED: u32 = 0x70;
/// The block size in force, the default, and the smallest and largest block the drive says
/// it takes.
pub const U_BLOCK: u32 = 0x74;
pub const U_BLOCK_DEFAULT_COPY: u32 = 0x78;
pub const U_BLOCK_MIN: u32 = 0x7c;
pub const U_BLOCK_MAX: u32 = 0x80;
/// Reads and writes that finished.
pub const U_READS: u32 = 0x84;
pub const U_WRITES: u32 = 0x88;
/// The time the adapter was given when a rewind or load was started with the immediate bit.
pub const U_BUSY_BUDGET: u32 = 0x8c;
/// The sense data of the last request sense, 0x1a bytes.
pub const U_SENSE: u32 = 0x90;
/// The 0x28-byte buffer for inquiry, mode and block limits answers.
pub const U_BUFFER: u32 = 0xac;
/// The smallest and largest block size seen.
pub const U_SEEN_MIN: u32 = 0xb0;
pub const U_SEEN_MAX: u32 = 0xb4;
/// The size of the block the last transfer moved.
pub const U_BLOCK_LAST: u32 = 0xb8;
pub const U_ALIGN: u32 = 0xbc;
pub const UNIT_SIZE: u32 = 0xc0;

// State flags (`U_STATE`).
pub const ST_EOM: u32 = 0x0000_0001;
pub const ST_BOM: u32 = 0x0000_0002;
pub const ST_WRITE_PROTECT: u32 = 0x0000_0004;
pub const ST_EOM_WARNING: u32 = 0x0000_0008;
/// A mode select with a block size of 1 is in progress.
pub const ST_PENDING_MODE: u32 = 0x0000_0010;
pub const ST_LOADED: u32 = 0x0000_0020;
pub const ST_ONLINE: u32 = 0x0000_0040;
pub const ST_MEDIA_A: u32 = 0x0000_0080;
pub const ST_MEDIA_B: u32 = 0x0000_0100;
pub const ST_OPEN: u32 = 0x0000_0200;
pub const ST_READING: u32 = 0x0000_0400;
pub const ST_WRITING: u32 = 0x0000_0800;
pub const ST_UNIT_ATTENTION: u32 = 0x0000_1000;
pub const ST_SHORT_TRANSFER: u32 = 0x0000_2000;
pub const ST_EOD: u32 = 0x0000_4000;
pub const ST_FILEMARK: u32 = 0x0000_8000;
pub const ST_SETMARK: u32 = 0x0008_0000;
pub const ST_COMPRESS_WANT: u32 = 0x0010_0000;
pub const ST_COMPRESS: u32 = 0x0020_0000;
pub const ST_LEFTOVER: u32 = 0x0100_0000;
/// What a close or a failed open keeps of the state.
pub const ST_KEEP_ON_CLOSE: u32 = 0x035a_c1ef;

// Drive flags (`U_DRIVE_FLAGS`), from the table row.
pub const DF_LOCKABLE: u32 = 0x0000_0020;
pub const DF_SYNC_SIGNAL: u32 = 0x0000_0040;
pub const DF_TWO_FILEMARKS: u32 = 0x0000_0080;
pub const DF_REPORTS_READY: u32 = 0x0000_0200;
pub const DF_FIXED_BLOCKS: u32 = 0x0000_0400;
pub const DF_EXTRA_PAGE: u32 = 0x0000_0010;
pub const DF_COMPRESS_BIT: u32 = 0x0000_1000;
pub const DF_DENSITY_SELECT: u32 = 0x0000_2000;
pub const DF_CLEAR_MODE_BIT: u32 = 0x0000_4000;
pub const DF_REWIND_AFTER_READ: u32 = 0x0004_0000;

// A request block is 0x58 bytes.
pub const R_FLAGS: u32 = 0x08;
pub const R_ID: u32 = 0x1c;
pub const R_STATUS: u32 = 0x20;
pub const R_LENGTH: u32 = 0x24;
pub const R_BUFFER: u32 = 0x28;
pub const R_BLOCK: u32 = 0x2c;
pub const R_RESIDUAL: u32 = 0x30;
pub const REQUEST_SIZE: u32 = 0x58;
pub const RF_READ: u32 = 1;
pub const RF_FAILED: u32 = 4;

// A sub-channel, the adapter driver's side of a unit.
pub const S_UNIT: u32 = 0x00;
pub const S_COMMAND_LEN: u32 = 0x04;
pub const S_REQUEST: u32 = 0x08;
pub const S_TIMEOUT: u32 = 0x10;
pub const S_ADAPTER_ERROR: u32 = 0x18;
pub const S_STATUS: u32 = 0x1c;

// SCSI commands the driver builds.
pub const CMD_TEST_UNIT_READY: u32 = 0x00;
pub const CMD_REWIND: u32 = 0x01;
pub const CMD_REQUEST_SENSE: u32 = 0x03;
pub const CMD_READ_BLOCK_LIMITS: u32 = 0x05;
pub const CMD_READ: u32 = 0x08;
pub const CMD_WRITE: u32 = 0x0a;
pub const CMD_WRITE_FILEMARKS: u32 = 0x10;
pub const CMD_SPACE: u32 = 0x11;
pub const CMD_INQUIRY: u32 = 0x12;
pub const CMD_MODE_SELECT: u32 = 0x15;
pub const CMD_MODE_SENSE: u32 = 0x1a;
pub const CMD_LOAD_UNLOAD: u32 = 0x1b;
pub const CMD_PREVENT_ALLOW: u32 = 0x1e;

// ARCS error numbers the driver stores in a request block's status.
pub const ERR_AGAIN: u32 = 0x03;
pub const ERR_BUSY: u32 = 0x05;
pub const ERR_INVALID: u32 = 0x07;
pub const ERR_IO: u32 = 0x08;
pub const ERR_NO_DEVICE: u32 = 0x0d;
pub const ERR_NO_MEMORY: u32 = 0x10;
pub const ERR_NO_SPACE: u32 = 0x11;
pub const ERR_READ_ONLY: u32 = 0x15;

/// The unit table has one row per adapter (ten) and 16 target slots. The open check admits
/// adapter number 10 as well, whose row lies after the table.
pub const ADAPTER_ROWS: usize = 11;
pub const TABLE_ADAPTERS: usize = 10;
pub const TARGETS: usize = 16;

/// The commands for which `run_command` clears most state bits and sets `ST_LOADED` when the
/// state has one of the bits in `STATE_FOR_COMMAND_TABLE`: stock's table of command codes.
pub const STATE_FOR_COMMAND_TABLE: u32 = 0x0308_c00b;
pub const COMMAND_TABLE: [bool; 0x2c] = {
    let mut t = [false; 0x2c];
    let set = [1, 8, 10, 12, 15, 16, 17, 19, 24, 25, 27, 29, 43];
    let mut i = 0;
    while i < set.len() {
        t[set[i]] = true;
        i += 1;
    }
    t
};

/// A drive table row as stock lays it out in big-endian words (the unit copies it to 0x1c);
/// `words[8]` is filled with the address of `modes`.
pub struct TapeType {
    pub words: [u32; 17],
    pub modes: Option<&'static [u8]>,
}

pub const TYPE_ROW_BYTES: u32 = 0x44;
/// What `find_type` compares with when the drive reports no vendor text.
pub const DEFAULT_VENDOR: &[u8] = b"CIPHER\0";
pub const DEFAULT_PRODUCT: &[u8] = b"540S\0";

// The bytes mode select sends after the block descriptor, per drive.
const MODES_CIPHER: &[u8] = &[0x00];
const MODES_TANDBERG: &[u8] = &[0x00, 0x10, 0x10, 0x80, 0x00, 0x00, 0x08, 0x08, 0x00, 0x04, 0x00, 0x00];
const MODES_EXB8200: &[u8] = &[0x0e];
const MODES_EXB8500: &[u8] = &[0x20, 0x04, 0x0e, 0x00, 0x80, 0x07];

pub const TYPE_TABLE: [TapeType; 8] = [
    TapeType { words: [0x01010604, 0x43495048, 0x45520000, 0x35343053, 0, 0, 0, 0x01000000, 0, 0, 0x00000120, 0x14, 0x3c, 0x438, 0x12c, 0x200, 0x32000], modes: Some(MODES_CIPHER) },
    TapeType { words: [0x02030808, 0x54414e44, 0x42455247, 0x20544443, 0x20333636, 0x30000000, 0, 0x0c000000, 0, 0, 0x00020323, 0x14, 0x3c, 0x438, 0x12c, 0x200, 0x32000], modes: Some(MODES_TANDBERG) },
    TapeType { words: [0x03030709, 0x41524348, 0x49564500, 0x56495045, 0x52203135, 0x30000000, 0, 0, 0, 0, 0x00020323, 0x28, 0x3c, 0x654, 0x12c, 0x200, 0x32000], modes: None },
    TapeType { words: [0x06010708, 0x41524348, 0x49564500, 0x56495045, 0x52203630, 0, 0, 0, 0, 0, 0x00020323, 0x28, 0x3c, 0x654, 0x12c, 0x200, 0x32000], modes: None },
    TapeType { words: [0x07020706, 0x41524348, 0x49564500, 0x50797468, 0x6f6e0000, 0, 0, 0, 0, 0, 0x00074f7f, 0x28, 0xf0, 0xf0, 0x12c, 0x200, 0x40000], modes: None },
    TapeType { words: [0x05050708, 0x45584142, 0x59544500, 0x4558422d, 0x38323030, 0, 0, 0x01000000, 0, 0, 0x00044e23, 0x50, 0xf0, 0x5dc, 0x12c, 0x200, 0x20000], modes: Some(MODES_EXB8200) },
    TapeType { words: [0x08060708, 0x45584142, 0x59544500, 0x4558422d, 0x38353030, 0, 0, 0x06000000, 0, 0x00140000, 0x00066f63, 0x50, 0xf0, 0x5dc, 0x12c, 0x400, 0x20000], modes: Some(MODES_EXB8500) },
    TapeType { words: [0x04040709, 0x4b454e4e, 0x45445900, 0x39365832, 0x20544150, 0x45000000, 0, 0, 0, 0x03060201, 0x00003e87, 0x14, 0x3c, 0x4b0, 0x12c, 0x200, 0x7800], modes: None },
];

/// The row used when no row of the table matches.
pub const DEFAULT_TYPE: TapeType = TapeType {
    words: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x00000100, 0x14, 0x3c, 0x438, 0x12c, 0x200, 0x32000],
    modes: None,
};
