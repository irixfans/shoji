//! Offsets of the driver's records, the chip's registers and the fixed addresses it touches.
//!
//! The chip is an Adaptec AIC-7880 on the MACE PCI bus, a little-endian device behind a
//! big-endian bus: the driver reaches register `r` at byte offset `r ^ 3`, which `bus` computes.
//! Registers are named for the AIC-7xxx family's public register map; an offset in a comment is
//! the register number before that swap.

/// The byte offset a register number is reached at.
pub const fn bus(reg: u32) -> u32 {
    reg ^ 3
}

// The PCI error latch the polling loop reads: status word, then the address it latched.
pub const PCI_ERROR_ADDRESS: u32 = 0xbf08_0000;
pub const PCI_ERROR_STATUS: u32 = 0xbf08_0004;
/// Bits of the status word that mean a PCI error.
pub const PCI_ERROR_MASK: u32 = 0xfd00_0000;
/// What the PCI layer writes into the chip's command register to enable it, and the value the
/// latch error recovery restores.
pub const PCI_COMMAND_ENABLE: u32 = 0xe900;
pub const PCI_COMMAND_REG: u32 = 6;
/// Physical offset between the PCI window and the device base the attach routine is given.
pub const PCI_WINDOW_BASE: u32 = 0x1a00_0000;
pub const KSEG1: u32 = 0xa000_0000;
pub const PHYS_MASK: u32 = 0x1fff_ffff;
/// The window the chip's registers are placed in after reset (config register 0x10).
pub const PCI_WINDOW_RESET: u32 = 0xe600_0000;
/// Bit 30 of a bus address: the chip fetches it from memory, not another device.
pub const BUS_MEMORY: u32 = 0x4000_0000;

// Adaptec's PCI identifiers (config registers 0 and 2), and the driver record the PCI layer keeps.
pub const VENDOR_ADAPTEC: u32 = 0x9004;
pub const DEVICE_INTEGRAL: u32 = 0x8078;
pub const DEVICE_OPTIONAL: u32 = 0x8178;
pub const REC_ATTACH: u32 = 0x00;
pub const REC_DETACH: u32 = 0x04;
pub const REC_ERROR: u32 = 0x08;
pub const REC_VENDOR: u32 = 0x0c;
pub const REC_DEVICE: u32 = 0x10;
pub const REC_WILDCARD: u32 = 0x14;
pub const REC_HALF_18: u32 = 0x18;
pub const REC_WORD_1C: u32 = 0x1c;
pub const REC_WORD_20: u32 = 0x20;
pub const REC_SIZE: u32 = 0x28;
/// The PCI layer's description of the device handed to attach.
pub const PCIDEV_OFFSET: u32 = 0x24;
pub const PCIDEV_HANDLE: u32 = 0x44;

pub const MAX_ADAPTERS: u32 = 10;
pub const MAX_TARGETS: u32 = 16;
pub const MAX_LUNS: u32 = 8;

// The adapter record (0x638 bytes), one per controller number.
pub const A_NUMBER: u32 = 0x00;
pub const A_HOST_ID: u32 = 0x01;
pub const A_REVISION: u32 = 0x02;
pub const A_ZERO: u32 = 0x03;
pub const A_SLOT: u32 = 0x04;
pub const A_FLAGS: u32 = 0x08;
pub const A_SEQ_BUFFER: u32 = 0x0c;
pub const A_AUX: u32 = 0x10;
pub const A_CONFIG: u32 = 0x14;
pub const A_BASE: u32 = 0x18;
pub const A_PCI_HANDLE: u32 = 0x1c;
pub const A_TIMEOUT: u32 = 0x20;
pub const A_ACTIVE: u32 = 0x24;
/// Per (target, lun) request pointers at `+ (target << 5) + (lun << 2)`, then the same for the SCB blocks, then
/// the inquiry buffers.
pub const A_REQUESTS: u32 = 0x28;
pub const A_BLOCKS: u32 = 0x228;
pub const A_INQUIRY: u32 = 0x428;
pub const A_SIZE: u32 = 0x638;
pub const A_FLAG_OPTIONAL: u32 = 1;

// The request record (0x4c bytes): what the SCSI layer fills and reads back.
pub const R_CDB: u32 = 0x00;
pub const R_CDB_LENGTH: u32 = 0x04;
pub const R_DATA: u32 = 0x08;
pub const R_DONE: u32 = 0x0c;
pub const R_TIMEOUT_MS: u32 = 0x10;
pub const R_RESERVED: u32 = 0x14;
pub const R_STATUS: u32 = 0x18;
pub const R_SCSI_STATUS: u32 = 0x1c;
pub const R_ADAPTER: u32 = 0x1d;
pub const R_TARGET: u32 = 0x1e;
pub const R_LUN: u32 = 0x1f;
pub const R_SIZE: u32 = 0x4c;
/// Transfer descriptor the request's `R_DATA` names.
pub const X_FLAGS: u32 = 0x08;
pub const X_LENGTH: u32 = 0x24;
pub const X_BUFFER: u32 = 0x28;
pub const X_FLAGS_DIRECTION: u32 = 0xc000;
pub const X_FLAGS_BUFFER_POINTER: u32 = 0x4000;
pub const X_SIZE: u32 = 0x58;

// The command block (0x58 bytes) the chip's sequencer works from.
pub const B_TARGET: u32 = 0x00;
pub const B_CONFIG: u32 = 0x04;
pub const B_KIND: u32 = 0x08;
pub const B_STATE: u32 = 0x09;
pub const B_FLAGS_A: u32 = 0x0a;
pub const B_FLAGS_B: u32 = 0x0b;
pub const B_HW_SCB: u32 = 0x0c;
pub const B_COUNT: u32 = 0x0c;
pub const B_CDB_LEN: u32 = 0x0d;
pub const B_FLAGS_E: u32 = 0x0e;
pub const B_CDB_PHYS: u32 = 0x14;
pub const B_TARGET_LUN: u32 = 0x0f;
pub const B_DATA_BUS: u32 = 0x10;
pub const B_STATUS_A: u32 = 0x1b;
pub const B_DONE_WORD: u32 = 0x1c;
pub const B_SCB_STATUS: u32 = 0x28;
pub const B_SG_COUNT: u32 = 0x2c;
pub const B_SG_LIST: u32 = 0x30;
pub const B_SG_BUS: u32 = 0x34;
pub const B_SENSE_AREA: u32 = 0x38;
pub const B_CDB_COPY: u32 = 0x3c;
pub const B_REQUEST: u32 = 0x54;
pub const B_SIZE: u32 = 0x58;
/// Bytes of the CDB the block carries a copy of.
pub const B_CDB_COPY_MAX: u32 = 0xc;

/// The sequencer program in the assets copy of the stock segment, and its length.
pub const SEQUENCER_BASE: u32 = 0x8105_96c0;
pub const SEQUENCER_LENGTH: u32 = 0x6a0;

/// The negotiation message the block carries: the first byte, the length, the code (1 and 3 are
/// the synchronous and wide requests) and the two parameter bytes.
pub const B_MSG: u32 = 0x48;
pub const B_MSG_LENGTH: u32 = 0x49;
pub const B_NEGO_STATE: u32 = 0x4a;
pub const B_MSG_PARAM_0: u32 = 0x4b;
pub const B_MSG_PARAM_1: u32 = 0x4c;
/// The block's second status byte.
pub const B_STATUS_B: u32 = 0x1a;

pub const PCI_REVISION_REG: u32 = 8;
pub const KSEG0_START: u32 = 0x8000_0000;
pub const KSEG1_START: u32 = 0xa000_0000;
pub const KSEG2_START: u32 = 0xc000_0000;
pub const KSEG2_END: u32 = 0xff60_0000;
pub const HIT_WB_INV_D: u32 = 0x15;
pub const HIT_WB_INV_S: u32 = 0x17;

// Component classes and types of the nodes the scan adds, and the version word every template carries.
pub const CLASS_ADAPTER: u32 = 4;
pub const CLASS_CONTROLLER: u32 = 5;
pub const CLASS_PERIPHERAL: u32 = 6;
pub const TYPE_SCSI_ADAPTER: u32 = 0xc;
pub const VERSION_REVISION: u32 = 1 << 16 | 10;

// The controller's configuration record (0x6c bytes).
pub const C_DEVICE: u32 = 0x00;
pub const C_ZERO_COPY: u32 = 0x02;
pub const C_SLOT: u32 = 0x03;
pub const C_BASE: u32 = 0x04;
pub const C_FLAGS_0: u32 = 0x10;
pub const C_FLAGS_1: u32 = 0x11;
pub const C_FLAGS_2: u32 = 0x12;
pub const C_HALF_14: u32 = 0x14;
pub const C_BYTE_17: u32 = 0x17;
pub const C_BYTE_19: u32 = 0x19;
pub const C_HOST_ID: u32 = 0x22;
pub const C_MAX_TARGETS: u32 = 0x23;
pub const C_OPTIONS: u32 = 0x24;
pub const C_WIDE_MASK: u32 = 0x34;
pub const C_SYNC_MASK: u32 = 0x36;
pub const C_QUEUE: u32 = 0x38;
pub const C_QUEUE_PHYS: u32 = 0x3c;
pub const C_HALF_42: u32 = 0x42;
pub const C_HALF_44: u32 = 0x44;
pub const C_HALF_46: u32 = 0x46;
pub const C_REVISION: u32 = C_ZERO_COPY;
pub const C_BYTE_23: u32 = C_MAX_TARGETS;
pub const C_HALF_36: u32 = C_SYNC_MASK;
pub const CFG_SIZE: u32 = 0x6c;

// The queue block (0xe8 bytes) the configuration record points at.
pub const Q_SCB_ARRAY: u32 = 0x00;
pub const Q_QOUT: u32 = 0x04;
pub const Q_QOUT_RAW: u32 = 0x08;
pub const Q_WORD_0C: u32 = 0x0c;
pub const Q_WORD_10: u32 = 0x10;
pub const Q_BYTE_16: u32 = 0x16;
pub const Q_BYTE_17: u32 = 0x17;
pub const Q_BYTE_18: u32 = 0x18;
pub const Q_BYTE_19: u32 = 0x19;
pub const Q_COUNT_1A: u32 = 0x1a;
pub const Q_SCB_COUNT: u32 = 0x1b;
pub const Q_BLOCKS: u32 = 0x1c;
pub const Q_FREE_LIST: u32 = 0x5c;
pub const Q_DONE_LIST: u32 = 0x6c;
pub const Q_HOOK_C4: u32 = 0xc4;
pub const Q_HOOK_C8: u32 = 0xc8;
pub const Q_HOOK_CC: u32 = 0xcc;
pub const Q_HOOK_D0: u32 = 0xd0;
pub const Q_HOOK_D4: u32 = 0xd4;
pub const Q_HOOK_D8: u32 = 0xd8;
pub const Q_HOOK_DC: u32 = 0xdc;
pub const Q_HOOK_ENQUE: u32 = 0xe0;
pub const Q_HOOK_E4: u32 = 0xe4;
pub const Q_SIZE: u32 = 0xe8;

// The chip's registers, as the byte offset the driver reaches them at. The comment is the register number.
pub const SCSISEQ: u32 = bus(0x00);
pub const SXFRCTL0: u32 = bus(0x01);
pub const SXFRCTL1: u32 = bus(0x02);
pub const SCSIID: u32 = bus(0x05);
pub const CLRSINT0: u32 = bus(0x0b);
pub const CLRSINT1: u32 = bus(0x0c);
pub const SSTAT1: u32 = bus(0x0c);
pub const SIMODE0: u32 = bus(0x10);
pub const SIMODE1: u32 = bus(0x11);
pub const SBLKCTL: u32 = bus(0x1f);
pub const SBLKCTL_B: u32 = bus(0x1e);
pub const SBLKCTL_A: u32 = bus(0x1d);
pub const SEQCTL: u32 = bus(0x60);
pub const SEQRAM: u32 = bus(0x61);
pub const SEQADDR0: u32 = bus(0x62);
pub const SEQADDR1: u32 = bus(0x63);
pub const HCNTRL: u32 = bus(0x87);
pub const SCBPTR: u32 = bus(0x90);
pub const INTSTAT: u32 = bus(0x91);
pub const CLRINT: u32 = bus(0x92);
pub const INTSTAT_CLEAR: u32 = CLRINT;
pub const DFCNTRL: u32 = bus(0x93);
pub const QINFIFO: u32 = bus(0x9b);
pub const SCB_BASE_1F: u32 = bus(0xbf);
pub const REG_68: u32 = bus(0x68);
pub const REG_86: u32 = bus(0x86);
pub const SCB_SAVE_B3: u32 = bus(0xb0);
pub const SCB_SAVE_B2: u32 = bus(0xb1);
pub const SXFRCTL_7: u32 = bus(0x04);
pub const SELECTED_TARGET: u32 = bus(0x3a);
pub const SELECTING_TARGET: u32 = bus(0x3b);
pub const NEGO_MASK_LOW: u32 = bus(0x30);
pub const NEGO_MASK_HIGH: u32 = bus(0x31);
pub const NEGO_MASK_MID: u32 = bus(0x32);
pub const SCB_COUNT_REG: u32 = bus(0x41);
pub const QOUT_SEL_A: u32 = bus(0x3a);
pub const QOUT_SEL_B: u32 = bus(0x3b);

// More registers the message and queue handlers reach, by the register number before the swap.
pub const SCSISIG: u32 = bus(0x03);
pub const SCSIRATE: u32 = bus(0x04);
pub const SCSIDATL: u32 = bus(0x06);
pub const STCNT0: u32 = bus(0x08);
pub const STCNT1: u32 = bus(0x09);
pub const STCNT2: u32 = bus(0x0a);
pub const SCSIBUSL: u32 = bus(0x12);
pub const SEQ_ARG: u32 = bus(0x3c);
/// The four bytes the sequencer leaves the residual count in, at consecutive byte offsets.
pub const RESIDUAL_BYTES: u32 = 0xb0;
pub const REG_AD: u32 = bus(0xad);
pub const REG_A1: u32 = bus(0xa1);
pub const DFSTATUS_97: u32 = bus(0x94);
pub const SCBCNT: u32 = bus(0x9a);
pub const QINCNT: u32 = bus(0x9c);

// Scratch RAM slots the pointer arrays go to, and the markers the sequencer finds there.
pub const SCRATCH_SCB_ARRAY: u32 = 0x3e;
pub const SCRATCH_QOUT_ARRAY: u32 = 0x55;
pub const SCRATCH_MARK_A: u32 = 0x41;
pub const SCRATCH_MARK_B: u32 = 0x59;
pub const MARK_A: u32 = 0x0bad_0001;
pub const MARK_B: u32 = 0x0bad_0003;
pub const SCRATCH_FILL: [u32; 4] = [0x45, 0x49, 0x4d, 0x51];
pub const FILL_WORD: u32 = 0x7f7f_7f7f;

/// Bit 31 of a scatter-gather entry's length: the last entry. Of the residual word: it is valid.
pub const SG_LAST: u32 = 0x8000_0000;
pub const RESIDUAL_VALID: u32 = 0x8000_0000;
pub const RESIDUAL_MASK: u32 = 0x7fff_ffff;
/// The queue-out array sits on a 256-byte boundary.
pub const QOUT_ALIGN_MASK: u32 = 0xffff_ff00;
