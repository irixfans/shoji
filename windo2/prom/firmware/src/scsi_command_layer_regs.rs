//! Field offsets of the records the SCSI modules share, the SCSI codes they test and, for host
//! tests, where the model keeps the firmware's tables. All of it is what the stock routines
//! read and write; names are ours.

// A unit: the record the disk driver keeps for each disk (0x368 bytes, zeroed when made).
/// The first 512 bytes hold a copy of the volume header; its first word is 0 when there is none.
pub const U_HEADER: u32 = 0x000;
/// The partition table inside that copy: 16 entries of block count, first block and type.
pub const U_PARTITIONS: u32 = 0x138;
pub const PARTITION_SIZE: u32 = 12;
/// The unit's own request block, used for the commands the driver issues itself.
pub const U_REQUEST: u32 = 0x200;
pub const U_REQUEST_FLAGS: u32 = U_REQUEST + R_FLAGS;
pub const U_REQUEST_STATUS: u32 = U_REQUEST + R_STATUS;
pub const U_REQUEST_COUNT: u32 = U_REQUEST + R_COUNT;
pub const U_REQUEST_BUFFER: u32 = U_REQUEST + R_BUFFER;
/// The device number the unit was opened for (the same word as the request block's).
pub const U_DEVICE: u32 = U_REQUEST + R_DEVICE;
/// A lock the single-CPU firmware never takes; the routines still call its lock routines.
pub const U_LOCK: u32 = 0x258;
pub const U_QUEUE: u32 = 0x260;
pub const U_QUEUE_BUSY: u32 = 0x280;
/// Request in progress (the queue's head).
pub const U_CURRENT: u32 = 0x274;
/// Statistics: commands, blocks, writes and their blocks, and the size histograms (reads, then writes). The
/// two counters between are only ever lowered by the code here.
pub const U_STAT_COMMANDS: u32 = 0x2b0;
pub const U_STAT_BLOCKS: u32 = 0x2c0;
pub const U_STAT_DEPTH_A: u32 = 0x2c4;
pub const U_STAT_DEPTH_B: u32 = 0x2c8;
pub const U_STAT_WRITES: u32 = 0x2cc;
pub const U_STAT_WRITE_BLOCKS: u32 = 0x2d0;
pub const U_HISTOGRAM_READ: u32 = 0x2d4;
pub const U_HISTOGRAM_WRITE: u32 = 0x2f4;
/// The sub-channel the Adaptec driver gave the unit.
pub const U_SUBCHANNEL: u32 = 0x314;
/// The capacity answer (8 bytes), the block size, a sense buffer (24 bytes) and the 6 halfwords
/// of open masks (one bit per partition, per kind of open) with the open counts after them.
pub const U_CAPACITY: u32 = 0x318;
pub const U_BLOCK_SIZE: u32 = 0x31c;
pub const U_SENSE: u32 = 0x320;
pub const U_OPEN_MASKS: u32 = 0x324;
pub const U_OPEN_COUNTS: u32 = 0x330;
/// Bit 0: the disk is write protected. Bit 1: the readiness check is running.
pub const U_FLAGS: u32 = 0x350;
pub const U_FLAG_WRITE_PROTECTED: u32 = 0x1;
pub const U_FLAG_READY_CHECK: u32 = 0x2;
pub const U_LOCK_HANDLE: u32 = 0x354;
/// The command block the unit builds before it issues a command.
pub const U_CDB: u32 = 0x358;
pub const U_CDB_BYTE_2: u32 = U_CDB + 2;
pub const U_CDB_BYTE_3: u32 = U_CDB + 3;
pub const U_CDB_BYTE_4: u32 = U_CDB + 4;
pub const U_CDB_BYTE_5: u32 = U_CDB + 5;
pub const U_CDB_BYTE_7: u32 = U_CDB + 7;
pub const U_CDB_BYTE_8: u32 = U_CDB + 8;
pub const U_MODE_BYTE: u32 = 0x362;
pub const U_RETRIES: u32 = 0x363;
/// The device type byte of the first INQUIRY answer (one byte of memory).
pub const U_INQUIRY: u32 = 0x364;
pub const UNIT_SIZE: u32 = 0x368;

// A request block, 0x48 bytes, queued on a unit.
pub const R_FLAGS: u32 = 0x08;
pub const R_NEXT: u32 = 0x14;
pub const R_DEVICE: u32 = 0x1c;
pub const R_STATUS: u32 = 0x20;
pub const R_COUNT: u32 = 0x24;
pub const R_BUFFER: u32 = 0x28;
pub const R_BLOCK: u32 = 0x2c;
pub const R_RESIDUAL: u32 = 0x30;
pub const R_QUEUED_BYTES: u32 = 0x34;
pub const R_ABSOLUTE_BLOCK: u32 = 0x44;
/// Request flags.
pub const RF_READ: u32 = 0x1;
pub const RF_DONE: u32 = 0x2;
pub const RF_ERROR: u32 = 0x4;
pub const RF_DATA: u32 = 0x8;

// The queue block at U_QUEUE: the head of the request list, the busy byte and the depth.
pub const Q_HEAD: u32 = 0x14;
pub const Q_BUSY: u32 = 0x20;
pub const Q_QUEUE_TIME: u32 = 0x3c;
pub const Q_DEPTH: u32 = 0x44;

// A sub-channel: what the Adaptec driver is handed to run one command.
pub const S_CDB: u32 = 0x00;
pub const S_CDB_LENGTH: u32 = 0x04;
pub const S_REQUEST: u32 = 0x08;
pub const S_CALLBACK: u32 = 0x0c;
pub const S_TIMEOUT: u32 = 0x10;
pub const S_UNIT: u32 = 0x14;
/// Result of the host adapter, a word whose low byte the polled callers read.
pub const S_HOST_STATUS: u32 = 0x18;
pub const S_HOST_STATUS_LOW: u32 = 0x1b;
pub const S_SCSI_STATUS: u32 = 0x1c;
pub const S_CONTROLLER: u32 = 0x1d;
pub const S_TARGET: u32 = 0x1e;
pub const S_LUN: u32 = 0x1f;

// A request-sense answer.
pub const SENSE_VALID_AND_CODE: u32 = 0;
pub const SENSE_KEY: u32 = 2;
pub const SENSE_INFO_0: u32 = 3;
pub const SENSE_INFO_1: u32 = 4;
pub const SENSE_INFO_2: u32 = 5;
pub const SENSE_INFO_3: u32 = 6;
pub const SENSE_ASC: u32 = 0xc;
pub const SENSE_ASCQ: u32 = 0xd;
pub const SENSE_KEY_SPECIFIC: u32 = 0xf;
pub const SENSE_FIELD_HIGH: u32 = 0x10;
pub const SENSE_FIELD_LOW: u32 = 0x11;

/// SCSI status bytes the layer acts on.
pub const STATUS_CHECK: u32 = 2;
pub const STATUS_BUSY: u32 = 8;
/// The answer of the status routine for a command that must be tried again.
pub const RESULT_RETRY: u32 = 0x29;

// The driver's table block: the unit table (controller and target), the lock table, the
// unit-attention flags and the request block `dkscstrategy` uses.
pub const STATE_UNITS: u32 = 0x000;
pub const STATE_LOCKS: u32 = 0x280;
pub const STATE_MEDIA: u32 = 0x780;
pub const STATE_REQUEST: u32 = 0x820;
pub const STATE_SIZE: u32 = 0x870;
/// The address-resolution cache: 19 buckets of five 12-byte entries.
pub const ARP_CACHE_SIZE: u32 = 19 * 5 * 12 + 4;

/// Scratch memory the routines build names, text and command blocks in (stock uses its stack).
pub const SCRATCH_NAME: u32 = 0x00;
pub const SCRATCH_TEXT: u32 = 0x10;
pub const SCRATCH_CDB: u32 = 0x20;
pub const SCRATCH_IOCTL: u32 = 0x40;
pub const SCRATCH_SIZE: u32 = 0x100;

// Host tests: where the model keeps the tables the stock firmware keeps in its data.
pub const SIM_DISK_STATE: u32 = 0x8106_ef00;
pub const SIM_ARP_CACHE: u32 = 0x8106_ea10;
pub const SIM_SCRATCH: u32 = 0x81a2_1000;
/// The address the model gives the completion routines a sub-channel names.
pub const SIM_COMPLETION: u32 = 0x8102_8774;
pub const SIM_REQUEST_SENSE_DONE: u32 = 0x8102_8948;
