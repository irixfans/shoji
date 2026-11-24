//! The layer that sends SCSI commands for a disk unit: queued reads and writes with a completion
//! routine, polled commands with retries, status and sense decoding, capacity and block size.
//! A command goes to the Adaptec driver through the unit's sub-channel.

use crate::disk_dksc::{disk_dksc_fn_027288, media_flags};
use crate::print_lock::{call_with_lock, empty_lock_release, lock_stub_e, unlock_stub};
use crate::scsi_command_layer_regs::*;
use crate::scsi_ext::*;
use crate::scsi_glue::{scsi_glue_fn_022a20, scsi_glue_fn_022b00};

// Command block templates, 0x8105b5b0 to 0x8105b630, 12 bytes apart in stock.
pub static CDB_INQUIRY: [u8; 6] = [0x12, 0, 0, 0, 1, 0];
pub static CDB_READ10: [u8; 10] = [0x28, 0, 0, 0, 0, 0, 0, 0, 0, 0];
pub static CDB_WRITE10: [u8; 10] = [0x2a, 0, 0, 0, 0, 0, 0, 0, 0, 0];
static CDB_READ_CAPACITY: [u8; 10] = [0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0];
pub static CDB_READ_DEFECT10: [u8; 10] = [0x37, 0, 0, 0, 0, 0, 0, 0, 0, 0];
pub static CDB_REASSIGN: [u8; 6] = [0x07, 0, 0, 0, 0, 0];
static CDB_REQUEST_SENSE: [u8; 6] = [0x03, 0, 0, 0, 0x16, 0];
pub static CDB_TEST_UNIT_READY: [u8; 6] = [0, 0, 0, 0, 0, 0];
pub static CDB_SEND_DIAGNOSTIC: [u8; 6] = [0x1d, 0x04, 0, 0, 0, 0];
pub static CDB_MODE_SENSE: [u8; 6] = [0x1a, 0, 0, 0, 0, 0];
pub static CDB_MODE_SELECT: [u8; 6] = [0x15, 0, 0, 0, 0, 0];
pub static CDB_FORMAT: [u8; 6] = [0x04, 0, 0, 0, 0, 0];
static CDB_START_UNIT: [u8; 6] = [0x1b, 0, 0, 0, 1, 0];
static CDB_MODE_SELECT_BLOCK_SIZE: [u8; 6] = [0x15, 0x10, 0, 0, 0x0c, 0];

// 0x810502ac
static MSG_UNEXPECTED_STATUS: &[u8] = b"Unexpected status %d from scsi driver\n\0";
// 0x810502d4
static MSG_DRIVER_ERROR: &[u8] = b"SCSI driver error %d\n\0";
// 0x810502ec
static MSG_RETRYING: &[u8] = b"retrying\n\0";
// 0x810502f8
static MSG_BUSY: &[u8] = b"device busy\0";
// 0x81050304
static MSG_PREVIOUS_FAILED: &[u8] = b"previous failed\0";
// 0x81050314
static MSG_RETRYING_SENSE: &[u8] = b"retrying request sense (%s)\n\0";
// 0x81050334
static MSG_SENSE_ERROR: &[u8] = b"reqsense: SCSI error %d status %d; original cmd not retried\n\0";
// 0x81050374
static MSG_EXHAUSTED: &[u8] = b"Exhausted retries, i/o failed\n\0";
// 0x81050394
static MSG_BAD_STATUS: &[u8] = b"Bad status return. Status=%d\n\0";
// 0x810503b4
static MSG_STATUS_CHECK: &[u8] = b"error %d status %d on disk status check\n\0";
// 0x810503e0
static MSG_INVALID_SENSE: &[u8] = b"invalid sense data %x, can't determine cause of error\n\0";
// 0x81050418
static MSG_BLOCK_SIZE: &[u8] = b"unsupported block size requested\n\0";
// 0x8105043c
static MSG_AUDIO_TRACK: &[u8] = b"Tried to read audio track as data\0";
// 0x81050460
static MSG_ASC: &[u8] = b"ASC=0x%x\0";
// 0x8105046c
static MSG_TEXT: &[u8] = b"%s\0";
// 0x81050470
static MSG_EXTRA: &[u8] = b": %s\0";
// 0x81050478
static MSG_ASCQ: &[u8] = b", ASQ=0x%x\0";
// 0x81050484
static MSG_DEFERRED: &[u8] = b" (deferred error) \0";
// 0x81050498
static MSG_FIELD: &[u8] = b", (%s byte %d)\0";
// 0x810504a8
static MSG_COMMAND: &[u8] = b"cmd\0";
// 0x810504ac
static MSG_DATA: &[u8] = b"data\0";
// 0x810504b4
static MSG_BIT: &[u8] = b" (bit %d)\0";
// 0x810504c0
static MSG_BLOCK: &[u8] = b", block #%d\0";
// 0x810504cc
static MSG_BLOCK_TAIL: &[u8] = b" (%d)\n\0";
// 0x810504d4 and 0x810504d8
static MSG_NEWLINE: &[u8] = b"\n\0";
// 0x810504dc
static MSG_NOT_READY: &[u8] = b"drive is not ready\n\0";
// 0x810504f0
static MSG_NAME: &[u8] = b"%s \0";
// 0x810504f4
static MSG_PREFIX: &[u8] = b"dks\0";

/// The texts the decoded sense data names.
// Sense key texts, 0x81059d70 (16 entries).
static SENSE_KEY_TEXT: [&[u8]; 16] = [
    b"No sense\0", // 0x8104e580
    b"Recovered Error\0", // 0x8104e58c
    b"Drive not ready\0", // 0x8104e59c
    b"Media error\0", // 0x8104e5ac
    b"Unrecoverable device error\0", // 0x8104e5b8
    b"Illegal request\0", // 0x8104e5d4
    b"Unit Attention\0", // 0x8104e5e4
    b"Data protect error\0", // 0x8104e5f4
    b"Unexpected blank media\0", // 0x8104e608
    b"Vendor Unique error\0", // 0x8104e620
    b"Copy Aborted\0", // 0x8104e634
    b"Aborted command\0", // 0x8104e644
    b"Search data successful\0", // 0x8104e654
    b"Volume overflow\0", // 0x8104e66c
    b"Reserved (0xE)\0", // 0x8104e67c
    b"Reserved (0xF)\0", // 0x8104e68c
];
// Additional sense code texts, 0x81059db0: codes 0 to 0x64, with no text for some.
static ASC_TEXT: [Option<&[u8]>; 101] = [
    None,
    Some(b"No index/sector signal\0"), // 0x8104e69c
    Some(b"No seek complete\0"), // 0x8104e6b4
    Some(b"Write fault\0"), // 0x8104e6c8
    Some(b"Driver not ready\0"), // 0x8104e6d4
    Some(b"Drive not selected\0"), // 0x8104e6e8
    Some(b"No track 0\0"), // 0x8104e6fc
    Some(b"Multiple drives selected\0"), // 0x8104e708
    Some(b"LUN communication error\0"), // 0x8104e724
    Some(b"Track error\0"), // 0x8104e73c
    Some(b"Error log overflow\0"), // 0x8104e748
    None,
    Some(b"Write error\0"), // 0x8104e75c
    None,
    None,
    None,
    Some(b"ID CRC or ECC error\0"), // 0x8104e768
    Some(b"Unrecovered data block read error\0"), // 0x8104e77c
    Some(b"No addr mark found in ID field\0"), // 0x8104e7a0
    Some(b"No addr mark found in Data field\0"), // 0x8104e7c0
    Some(b"No record found\0"), // 0x8104e7e4
    Some(b"Seek position error\0"), // 0x8104e7f4
    Some(b"Data sync mark error\0"), // 0x8104e808
    Some(b"Read data recovered with retries\0"), // 0x8104e820
    Some(b"Read data recovered with ECC\0"), // 0x8104e844
    Some(b"Defect list error\0"), // 0x8104e864
    Some(b"Parameter overrun\0"), // 0x8104e878
    Some(b"Synchronous transfer error\0"), // 0x8104e88c
    Some(b"Defect list not found\0"), // 0x8104e8a8
    Some(b"Compare error\0"), // 0x8104e8c0
    Some(b"Recovered ID with ECC\0"), // 0x8104e8d0
    None,
    Some(b"Invalid command code\0"), // 0x8104e8e8
    Some(b"Illegal logical block address\0"), // 0x8104e900
    Some(b"Illegal function\0"), // 0x8104e920
    None,
    Some(b"Illegal field in CDB\0"), // 0x8104e934
    Some(b"Invalid LUN\0"), // 0x8104e94c
    Some(b"Invalid field in parameter list\0"), // 0x8104e958
    Some(b"Media write protected\0"), // 0x8104e978
    Some(b"Media change\0"), // 0x8104e990
    Some(b"Device reset\0"), // 0x8104e9a0
    Some(b"Log parameters changed\0"), // 0x8104e9b0
    Some(b"Copy requires disconnect\0"), // 0x8104e9c8
    Some(b"Command sequence error\0"), // 0x8104e9e4
    Some(b"Update in place error\0"), // 0x8104e9fc
    None,
    Some(b"Tagged commands cleared\0"), // 0x8104ea14
    Some(b"Incompatible media\0"), // 0x8104ea2c
    Some(b"Media format corrupted\0"), // 0x8104ea40
    Some(b"No defect spare location available\0"), // 0x8104ea58
    Some(b"Media length error\0"), // 0x8104ea7c
    None,
    None,
    Some(b"Toner/ink error\0"), // 0x8104ea90
    Some(b"Parameter rounded\0"), // 0x8104eaa0
    None,
    Some(b"Saved parameters not supported\0"), // 0x8104eab4
    Some(b"Medium not present\0"), // 0x8104ead4
    Some(b"Forms error\0"), // 0x8104eae8
    None,
    Some(b"Invalid ID msg\0"), // 0x8104eaf4
    Some(b"Self config in progress\0"), // 0x8104eb04
    Some(b"Device config has changed\0"), // 0x8104eb1c
    Some(b"RAM failure\0"), // 0x8104eb38
    Some(b"Data path diagnostic failure\0"), // 0x8104eb44
    Some(b"Power on diagnostic failure\0"), // 0x8104eb64
    Some(b"Message reject error\0"), // 0x8104eb80
    Some(b"Internal controller error\0"), // 0x8104eb98
    Some(b"Select/Reselect failed\0"), // 0x8104ebb4
    Some(b"Soft reset failure\0"), // 0x8104ebcc
    Some(b"SCSI interface parity error\0"), // 0x8104ebe0
    Some(b"Initiator detected error\0"), // 0x8104ebfc
    Some(b"Inappropriate/Illegal message\0"), // 0x8104ec18
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
];

/// Start the head request of a unit: the read or write command for its blocks, sent through the
/// unit's sub-channel with the queue's completion routine.
pub fn scsi_command_layer_fn_028690(unit: u32, request: u32) {
    let sub = r32(unit + U_SUBCHANNEL);
    let template = if r32(request + R_FLAGS) & RF_READ != 0 { &CDB_READ10 } else { &CDB_WRITE10 };
    memmove(static_addr(template), unit + U_CDB, 10);
    w8(request + R_STATUS, 0);
    let blocks = r32(request + R_COUNT) / r32(unit + U_BLOCK_SIZE);
    set_block_and_count(unit, r32(request + R_ABSOLUTE_BLOCK), blocks);
    w32(sub + S_CDB_LENGTH, 10);
    w32(sub + S_REQUEST, request);
    w32(sub + S_CALLBACK, completion_addr());
    w32(sub + S_TIMEOUT, 6000);
    w32(sub + S_CDB, unit + U_CDB);
    doscsi(sub);
}

/// The block address and the block count in a read or write command block.
fn set_block_and_count(unit: u32, block: u32, blocks: u32) {
    w8(unit + U_CDB_BYTE_2, block >> 24);
    w8(unit + U_CDB_BYTE_3, block >> 16);
    w8(unit + U_CDB_BYTE_4, block >> 8);
    w8(unit + U_CDB_BYTE_7, blocks >> 8);
    w8(unit + U_CDB_BYTE_8, blocks);
    w8(unit + U_CDB_BYTE_5, block);
}

/// Count a try of the unit's command; true when there is one left.
fn count_try(unit: u32) -> bool {
    let tries = r8(unit + U_RETRIES);
    w8(unit + U_RETRIES, tries + 1);
    (tries as i32) < 4
}

/// The Adaptec driver calls this when a queued command ends. Busy, check condition and the
/// adapter's errors are retried up to four times; then the request ends with its error.
pub extern "C" fn scsi_command_layer_fn_028774(sub: u32) -> u32 {
    let host = r32(sub + S_HOST_STATUS);
    let request = r32(sub + S_REQUEST);
    let unit = r32(sub + S_UNIT);
    let mut error = 0;
    match host {
        0 => {
            let status = r8(sub + S_SCSI_STATUS);
            if status == STATUS_BUSY {
                if count_try(unit) {
                    disk_dksc_fn_027288(scsi_command_layer_fn_02985c, unit, 0x190, request);
                    return 0;
                }
                error = 8;
            } else if status == STATUS_CHECK {
                w32(unit + U_REQUEST_COUNT, 0x18);
                w32(unit + U_REQUEST_FLAGS, 1);
                w8(unit + U_REQUEST_STATUS, 0);
                w32(unit + U_REQUEST_BUFFER, r32(unit + U_SENSE));
                memmove(static_addr(&CDB_REQUEST_SENSE), unit + U_CDB, 6);
                w32(sub + S_CDB_LENGTH, 6);
                w32(sub + S_REQUEST, unit + U_REQUEST);
                w32(sub + S_CALLBACK, request_sense_addr());
                w32(sub + S_TIMEOUT, 6000);
                w32(sub + S_CDB, unit + U_CDB);
                doscsi(sub);
                return 0;
            } else if status != 0 {
                scsi_command_layer_fn_0297e8(r32(request + R_DEVICE), static_addr(MSG_UNEXPECTED_STATUS), status, sub);
                if count_try(unit) {
                    scsi_command_layer_fn_028690(unit, request);
                    return 0;
                }
                error = 8;
            }
        }
        6 => error = 6,
        2 | 5 => {
            if count_try(unit) {
                scsi_command_layer_fn_028690(unit, request);
                return 0;
            }
            scsi_command_layer_fn_0297e8(r32(request + R_DEVICE), static_addr(MSG_DRIVER_ERROR), r32(sub + S_HOST_STATUS), sub);
            error = 8;
        }
        _ => {
            scsi_command_layer_fn_0297e8(r32(request + R_DEVICE), static_addr(MSG_DRIVER_ERROR), host, sub);
            error = 8;
        }
    }
    if error != 0 {
        w8(request + R_STATUS, error);
        w32(request + R_FLAGS, r32(request + R_FLAGS) | RF_ERROR);
    }
    scsi_command_layer_fn_028adc(unit, request);
    0
}

/// The Adaptec driver calls this when the request sense that follows a check condition ends: decode
/// the sense and try the original command again, or give up with the error it had.
pub extern "C" fn reqsense(sub: u32) -> u32 {
    let unit = r32(sub + S_UNIT);
    let request = r32(unit + U_CURRENT);
    let device = r32(request + R_DEVICE);
    let mut error = 0;
    let clean = r32(sub + S_HOST_STATUS) == 0 && r8(sub + S_SCSI_STATUS) == 0;
    if clean {
        scsi_command_layer_fn_02904c(unit, r32(unit + U_SENSE), device);
        if count_try(unit) {
            scsi_command_layer_fn_0297e8(device, static_addr(MSG_RETRYING), 0, 0);
            let tries = r8(unit + U_RETRIES);
            if tries >= 3 {
                disk_dksc_fn_027288(scsi_command_layer_fn_02985c, unit, tries * 100, request);
            } else {
                scsi_command_layer_fn_028690(unit, request);
            }
            return 0;
        }
        error = 8;
    } else if count_try(unit) {
        let why = if r8(sub + S_SCSI_STATUS) == STATUS_BUSY { MSG_BUSY } else { MSG_PREVIOUS_FAILED };
        scsi_command_layer_fn_0297e8(device, static_addr(MSG_RETRYING_SENSE), static_addr(why), 0);
        disk_dksc_fn_027288(scsi_command_layer_fn_02987c, sub, u32::from(r8(unit + U_RETRIES)) * 100, 0);
        return 0;
    } else {
        scsi_command_layer_fn_0297e8(device, static_addr(MSG_SENSE_ERROR), r32(sub + S_HOST_STATUS), u32::from(r8(sub + S_SCSI_STATUS)));
    }
    w8(request + R_STATUS, error);
    w32(request + R_FLAGS, r32(request + R_FLAGS) | RF_ERROR);
    scsi_command_layer_fn_028adc(unit, request);
    0
}

/// A request is finished: take it off the unit's queue, say so if it ran out of retries, start the
/// next one, and complete it for its owner.
pub fn scsi_command_layer_fn_028adc(unit: u32, request: u32) {
    let saved = call_with_lock(r32(unit + U_LOCK_HANDLE), empty_lock_release);
    let queue = unit + U_QUEUE;
    let next = r32(request + R_NEXT);
    w32(queue + Q_DEPTH, r32(queue + Q_DEPTH).wrapping_sub(1));
    w32(queue + Q_HEAD, next);
    w32(unit + U_STAT_DEPTH_A, r32(unit + U_STAT_DEPTH_A).wrapping_sub(r32(request + R_QUEUED_BYTES)));
    w32(unit + U_STAT_DEPTH_B, r32(unit + U_STAT_DEPTH_B).wrapping_sub(r32(queue + Q_QUEUE_TIME)));
    if r8(unit + U_RETRIES) != 0 && (r8(request + R_STATUS) != 0 || r32(request + R_FLAGS) & RF_ERROR != 0) {
        scsi_command_layer_fn_0297e8(r32(request + R_DEVICE), static_addr(MSG_EXHAUSTED), next, saved);
    }
    if lock_stub_e() != 0 || next == 0 {
        w8(queue + Q_BUSY, 0);
        unlock_stub(r32(unit + U_LOCK_HANDLE), saved);
    } else {
        w8(unit + U_RETRIES, 0);
        w32(queue + Q_QUEUE_TIME, 0);
        unlock_stub(r32(unit + U_LOCK_HANDLE), saved);
        scsi_command_layer_fn_028690(unit, next);
    }
    scsi_glue_fn_022b00(request);
}

/// Read or write `blocks` blocks at `block` through the unit's own request and wait. True on success;
/// a write to a write-protected disk answers true and keeps the unit held, as stock does.
pub fn scsi_command_layer_fn_028c0c(unit: u32, buffer: u32, block: u32, blocks: u32, template: u32) -> u32 {
    let sub = r32(unit + U_SUBCHANNEL);
    scsi_command_layer_fn_029414(unit);
    let request = unit + U_REQUEST;
    w32(request + R_BUFFER, buffer);
    w32(request + R_COUNT, blocks.wrapping_mul(r32(unit + U_BLOCK_SIZE)));
    if template == static_addr(&CDB_READ10) {
        w32(request + R_FLAGS, 9);
    } else {
        if r16(unit + U_FLAGS) & U_FLAG_WRITE_PROTECTED != 0 {
            return 1;
        }
        w32(request + R_FLAGS, 8);
    }
    w8(request + R_STATUS, 0);
    memmove(template, unit + U_CDB, 10);
    set_block_and_count(unit, block, blocks);
    w32(sub + S_CDB_LENGTH, 10);
    w32(sub + S_CALLBACK, 0);
    w32(sub + S_TIMEOUT, 6000);
    w32(sub + S_REQUEST, request);
    w32(sub + S_CDB, unit + U_CDB);
    doscsi(sub);
    let host = r32(sub + S_HOST_STATUS) & 0xff;
    let status = r8(sub + S_SCSI_STATUS);
    scsi_command_layer_fn_0294c4(unit);
    if host == 0 {
        u32::from(scsi_command_layer_fn_028ed8(unit, status, 1) == 0)
    } else {
        0
    }
}

/// Send the `len` command bytes at `cdb` and wait, with `count` bytes of data at `buffer`. 0 on success,
/// else 0xffffffff or the adapter's error byte; busy and unit attention are tried again.
pub fn scsi_command_layer_fn_028d58(unit: u32, cdb: u32, len: u32, timeout: u32, buffer: u32, count: u32, flags: u32) -> u32 {
    w8(unit + U_RETRIES, 0);
    let sub = r32(unit + U_SUBCHANNEL);
    let request = unit + U_REQUEST;
    loop {
        scsi_command_layer_fn_029414(unit);
        w32(request + R_COUNT, count);
        w32(request + R_BUFFER, buffer);
        w8(request + R_STATUS, 0);
        w32(request + R_FLAGS, flags | RF_DATA);
        memmove(cdb, unit + U_CDB, len);
        w32(sub + S_CDB, unit + U_CDB);
        w32(sub + S_CDB_LENGTH, len);
        w32(sub + S_REQUEST, request);
        w32(sub + S_CALLBACK, 0);
        w32(sub + S_TIMEOUT, timeout);
        doscsi(sub);
        w32(request + R_FLAGS, 0);
        let host = r8(sub + S_HOST_STATUS_LOW);
        let status = r8(sub + S_SCSI_STATUS);
        scsi_command_layer_fn_0294c4(unit);
        if host == 0 {
            let result = scsi_command_layer_fn_028ed8(unit, status, 1);
            if result == 0 {
                return 0;
            }
            if result == RESULT_RETRY {
                continue;
            }
            return u32::MAX;
        }
        if matches!(host, 6 | 5 | 1) || !count_try(unit) {
            return host;
        }
    }
}

/// What a SCSI status byte means: 0 good, 0x29 try again (busy, after a pause), 0xffffffff bad
/// status, or, for a check condition, the result of fetching and decoding the sense data.
pub fn scsi_command_layer_fn_028ed8(unit: u32, status: u32, take_unit: u32) -> u32 {
    let sub = r32(unit + U_SUBCHANNEL);
    let status = status & 0xff;
    if status == 0 {
        return 0;
    }
    if status == STATUS_BUSY {
        delay_ms(0x190);
        return RESULT_RETRY;
    }
    if status != STATUS_CHECK {
        scsi_command_layer_fn_0297e8(r32(unit + U_DEVICE), static_addr(MSG_BAD_STATUS), status, status);
        return u32::MAX;
    }
    if take_unit != 0 {
        scsi_command_layer_fn_029414(unit);
    }
    w32(unit + U_REQUEST_COUNT, 0x18);
    w32(unit + U_REQUEST_FLAGS, 9);
    w32(unit + U_REQUEST_BUFFER, r32(unit + U_SENSE));
    memmove(static_addr(&CDB_REQUEST_SENSE), unit + U_CDB, 6);
    let request = unit + U_REQUEST;
    w32(sub + S_CDB_LENGTH, 6);
    w32(sub + S_REQUEST, request);
    w32(sub + S_CALLBACK, 0);
    w32(sub + S_TIMEOUT, 6000);
    w32(sub + S_CDB, unit + U_CDB);
    w8(request + R_STATUS, 0);
    doscsi(sub);
    w32(request + R_FLAGS, 0);
    let host = r32(sub + S_HOST_STATUS);
    if host != 0 || r8(sub + S_SCSI_STATUS) != 0 {
        scsi_command_layer_fn_0297e8(r32(request + R_DEVICE), static_addr(MSG_STATUS_CHECK), host, u32::from(r8(sub + S_SCSI_STATUS)));
        if take_unit != 0 {
            scsi_command_layer_fn_0294c4(unit);
        }
        return u32::MAX;
    }
    if take_unit != 0 {
        scsi_command_layer_fn_0294c4(unit);
    }
    scsi_command_layer_fn_02904c(unit, r32(unit + U_SENSE), r32(request + R_DEVICE))
}

/// Say what a sense block (`sense`, the unit's buffer) reports about device `device`, print it and
/// answer 0 (nothing to do), 0x29 (try again), 0xff or the additional sense code.
pub fn scsi_command_layer_fn_02904c(unit: u32, sense: u32, device: u32) -> u32 {
    decode_sense(unit, sense, device, scratch() + SCRATCH_TEXT)
}

fn decode_sense(unit: u32, sense: u32, device: u32, text: u32) -> u32 {
    let first = r8(sense + SENSE_VALID_AND_CODE);
    if first & 0x70 != 0x70 {
        scsi_command_layer_fn_0297e8(device, static_addr(MSG_INVALID_SENSE), first, first);
        return RESULT_RETRY;
    }
    let flags = r8(sense + SENSE_KEY);
    let key = flags & 0xf;
    if key == 0 {
        return 0;
    }
    let mut asc = r8(sense + SENSE_ASC);
    if flags & 0x20 != 0 {
        scsi_command_layer_fn_0297e8(device, static_addr(MSG_BLOCK_SIZE), 0, 0);
    }
    if asc == 4 {
        w8(media_flags() + ((device >> 9) & 0xff) * 16 + ((device >> 5) & 0xf), 1);
    }
    let mut extra = 0;
    let mut name;
    if key == 6 {
        asc = RESULT_RETRY;
        name = 0;
    } else {
        name = static_addr(SENSE_KEY_TEXT[key as usize]);
        if asc < 0x65 {
            if asc == 0x29 || (asc == 0x19 && key == 1) {
                name = 0;
            } else if asc == 0 {
                asc = 0xff;
            } else {
                extra = ASC_TEXT[asc as usize].map_or(0, static_addr);
            }
        } else if r8(r32(unit + U_INQUIRY)) == 5 && asc == 0x89 {
            extra = static_addr(MSG_AUDIO_TRACK);
        } else {
            extra = text;
            sprintf3(text, MSG_ASC, asc, name, 0);
        }
    }
    if asc == 4 && r16(unit + U_FLAGS) & U_FLAG_READY_CHECK != 0 {
        name = 0;
    }
    if name != 0 {
        scsi_command_layer_fn_0297e8(device, static_addr(MSG_TEXT), name, name);
        if extra != 0 {
            print_buffered(static_addr(MSG_EXTRA), extra, 0);
            let qualifier = r8(sense + SENSE_ASCQ);
            if qualifier != 0 {
                print_buffered(static_addr(MSG_ASCQ), qualifier, 0);
            }
        }
        if first & 1 != 0 {
            print_buffered(static_addr(MSG_DEFERRED), 0, 0);
        }
        let specific = r8(sense + SENSE_KEY_SPECIFIC);
        if specific & 0x80 != 0 {
            let kind = if specific & 0x40 != 0 { MSG_COMMAND } else { MSG_DATA };
            let field = r8(sense + SENSE_FIELD_LOW) | r8(sense + SENSE_FIELD_HIGH) << 8;
            print_buffered(static_addr(MSG_FIELD), static_addr(kind), field);
            let specific = r8(sense + SENSE_KEY_SPECIFIC);
            if specific & 8 != 0 {
                print_buffered(static_addr(MSG_BIT), specific & 7, 0);
            }
        }
        if first & 0x80 != 0 {
            let block = r8(sense + SENSE_INFO_3)
                | r8(sense + SENSE_INFO_0) << 24
                | r8(sense + SENSE_INFO_1) << 16
                | r8(sense + SENSE_INFO_2) << 8;
            let partition = unit + U_PARTITIONS + (device & 0xf) * PARTITION_SIZE;
            let relative = block.wrapping_sub(r32(partition + 4));
            print_buffered(static_addr(MSG_BLOCK), relative, block);
            if relative == block {
                print_buffered(static_addr(MSG_NEWLINE), relative, block);
            } else {
                print_buffered(static_addr(MSG_BLOCK_TAIL), block, block);
            }
        } else {
            print_buffered(static_addr(MSG_NEWLINE), 0, 0);
        }
        if key == 1 {
            asc = 0;
        }
    }
    asc
}

/// Take the unit for a polled command: wait while another command holds it, then hold it.
pub fn scsi_command_layer_fn_029414(unit: u32) {
    let saved = call_with_lock(r32(unit + U_LOCK_HANDLE), empty_lock_release);
    while r8(unit + U_QUEUE_BUSY) != 0 {
        empty_lock_release(r32(unit + U_LOCK_HANDLE));
        call_with_lock(r32(unit + U_LOCK_HANDLE), empty_lock_release);
    }
    w8(unit + U_QUEUE_BUSY, 1);
    unlock_stub(r32(unit + U_LOCK_HANDLE), saved);
}

/// Give the unit back after a polled command and start the next queued request, if any.
pub fn scsi_command_layer_fn_0294c4(unit: u32) {
    let saved = call_with_lock(r32(unit + U_LOCK_HANDLE), empty_lock_release);
    let next = r32(unit + U_QUEUE + Q_HEAD);
    if lock_stub_e() != 0 || next == 0 {
        w8(unit + U_QUEUE_BUSY, 0);
        unlock_stub(r32(unit + U_LOCK_HANDLE), saved);
        return;
    }
    w8(unit + U_RETRIES, 0);
    w32(unit + U_QUEUE + Q_QUEUE_TIME, 0);
    unlock_stub(r32(unit + U_LOCK_HANDLE), saved);
    scsi_command_layer_fn_028690(unit, next);
}

/// Test the unit until it is ready, starting it when it asks to be; the result is 0 (ready), 0xff
/// (no answer) or the last non-zero result. `take_unit` says whether to hold the unit around each command.
pub fn scsi_command_layer_fn_029550(unit: u32, take_unit: u32) -> u32 {
    let sub = r32(unit + U_SUBCHANNEL);
    w16(unit + U_FLAGS, r16(unit + U_FLAGS) | U_FLAG_READY_CHECK);
    let mut tries: i32 = 0x28;
    let mut result = 0xff;
    let request = unit + U_REQUEST;
    loop {
        if take_unit != 0 {
            scsi_command_layer_fn_029414(unit);
        }
        w32(request + R_COUNT, 0);
        w32(request + R_FLAGS, 8);
        w8(request + R_STATUS, 0);
        memmove(static_addr(&CDB_TEST_UNIT_READY), unit + U_CDB, 6);
        w32(sub + S_CDB_LENGTH, 6);
        w32(sub + S_REQUEST, request);
        w32(sub + S_CALLBACK, 0);
        w32(sub + S_TIMEOUT, 2000);
        w32(sub + S_CDB, unit + U_CDB);
        doscsi(sub);
        let host = r8(sub + S_HOST_STATUS_LOW);
        let status = r8(sub + S_SCSI_STATUS);
        if take_unit != 0 {
            scsi_command_layer_fn_0294c4(unit);
        }
        if host != 0 {
            let more = tries > 0;
            tries -= 1;
            if more {
                continue;
            }
            break;
        }
        result = scsi_command_layer_fn_028ed8(unit, status, 1) & 0xff;
        if result == 0 {
            break;
        }
        let more = tries != 0;
        tries -= 1;
        if !more {
            break;
        }
        if result == RESULT_RETRY {
            result = 0xff;
            continue;
        }
        if result == 5 || result == 4 {
            result = scsi_command_layer_fn_029704(unit, take_unit) & 0xff;
            if result == 0 || result == RESULT_RETRY || result == 4 {
                result = 0xff;
                continue;
            }
        }
        break;
    }
    w16(unit + U_FLAGS, r16(unit + U_FLAGS) & 0xfffd);
    if result != 0 {
        scsi_command_layer_fn_0297e8(r32(unit + U_DEVICE), static_addr(MSG_NOT_READY), 0, 0);
    }
    result
}

/// Start the unit (a START STOP UNIT command that waits up to 24 s); the status as 028ed8 reads it.
pub fn scsi_command_layer_fn_029704(unit: u32, take_unit: u32) -> u32 {
    let sub = r32(unit + U_SUBCHANNEL);
    if take_unit != 0 {
        scsi_command_layer_fn_029414(unit);
    }
    let request = unit + U_REQUEST;
    w32(request + R_COUNT, 0);
    w32(request + R_FLAGS, 8);
    w8(request + R_STATUS, 0);
    memmove(static_addr(&CDB_START_UNIT), unit + U_CDB, 6);
    w32(sub + S_CDB_LENGTH, 6);
    w32(sub + S_CALLBACK, 0);
    w32(sub + S_TIMEOUT, 0x5dc0);
    w32(sub + S_REQUEST, request);
    w32(sub + S_CDB, unit + U_CDB);
    doscsi(sub);
    let status = r8(sub + S_SCSI_STATUS);
    let host = r8(sub + S_HOST_STATUS_LOW);
    if take_unit != 0 {
        scsi_command_layer_fn_0294c4(unit);
    }
    if host != 0 {
        RESULT_RETRY
    } else {
        scsi_command_layer_fn_028ed8(unit, status, take_unit) & 0xff
    }
}

/// Print a message about device `device`: its name, "dks0d1s2:", then the format with up to two arguments.
pub fn scsi_command_layer_fn_0297e8(device: u32, fmt: u32, a: u32, b: u32) {
    let name = scsi_glue_fn_022a20(
        static_addr(MSG_PREFIX),
        scratch() + SCRATCH_NAME,
        (device >> 9) & 0xff,
        (device >> 5) & 0xf,
        device & 0xf,
    );
    print_buffered(static_addr(MSG_NAME), name, 0);
    print_buffered(fmt, a, b);
}

/// Start a request after a pause: stock hands the unit's request to 028690.
pub extern "C" fn scsi_command_layer_fn_02985c(unit: u32, request: u32) -> u32 {
    scsi_command_layer_fn_028690(unit, request);
    0
}

/// Run a sub-channel's command again after a pause.
pub extern "C" fn scsi_command_layer_fn_02987c(sub: u32, _unused: u32) -> u32 {
    doscsi(sub);
    0
}

/// True when no kind of open holds the unit.
pub fn scsi_command_layer_fn_02989c(unit: u32) -> u32 {
    let free = (0..6).all(|i| r16(unit + U_OPEN_MASKS + 2 * i) == 0);
    u32::from(free)
}

/// The unit's capacity in blocks (READ CAPACITY's last block plus one), or 0xffffffff.
pub fn scsi_command_layer_fn_02992c(unit: u32) -> u32 {
    let buffer = r32(unit + U_CAPACITY);
    let saved = r32(buffer);
    if scsi_command_layer_fn_028d58(unit, static_addr(&CDB_READ_CAPACITY), 10, 6000, buffer, 8, 1) != 0 {
        w32(r32(unit + U_CAPACITY), saved);
        return u32::MAX;
    }
    let buffer = r32(unit + U_CAPACITY);
    w32(buffer, r32(buffer) + 1);
    r32(r32(unit + U_CAPACITY))
}

/// Find the unit's block size and write protection with MODE SENSE; 512 when it does not say.
pub fn scsi_command_layer_fn_0299b0(unit: u32) {
    w32(unit + U_BLOCK_SIZE, 0);
    let data = malloc_aligned_dma(0x10c);
    if data != 0 {
        memset_zero(data, 0x10c);
        let cdb = scratch() + SCRATCH_CDB;
        memmove(static_addr(&CDB_MODE_SENSE), cdb, 6);
        w8(data + 0xc, 0x3f);
        w8(cdb + 2, 0x3f);
        w8(data + 0xd, 0xfe);
        w8(cdb + 4, 0xfe);
        if scsi_command_layer_fn_028d58(unit, cdb, 6, 6000, data, 0xfe, 1) == 0 {
            read_mode_data(unit, data);
        }
    }
    if r32(unit + U_BLOCK_SIZE) == 0 {
        w32(unit + U_BLOCK_SIZE, 0x200);
    }
    if data != 0 {
        free_dma(data);
    }
}

/// Take the write-protect bit and the block length out of MODE SENSE data: the block descriptor's
/// when there is one, else the format page's.
fn read_mode_data(unit: u32, data: u32) {
    let flags = r16(unit + U_FLAGS);
    if r16(data + 2) & 0x8000 != 0 {
        w16(unit + U_FLAGS, flags | U_FLAG_WRITE_PROTECTED);
    } else {
        w16(unit + U_FLAGS, flags & 0xfffe);
    }
    let descriptor_bytes = r8(data + 3);
    if descriptor_bytes != 0 && (r8(data + 9) != 0 || r8(data + 0xa) != 0 || r8(data + 0xb) != 0) {
        w32(unit + U_BLOCK_SIZE, r8(data + 0xb) + (r8(data + 9) << 16) + (r8(data + 0xa) << 8));
        return;
    }
    let end = r8(data) + data;
    let mut page = data + descriptor_bytes + 4;
    while page < end {
        if r8(page) & 0x3f == 3 {
            w32(unit + U_BLOCK_SIZE, r8(page + 0xd) + (r8(page + 0xc) << 8));
            return;
        }
        page += r8(page + 1) + 2;
    }
}

/// Set the block size with MODE SELECT; answers the old size when it now reads back as asked, 0 when not.
pub fn scsi_command_layer_fn_029b4c(unit: u32, size: u32) -> u32 {
    let old = r32(unit + U_BLOCK_SIZE);
    if old == size {
        return size;
    }
    let data = malloc_aligned_dma(0x10c);
    if data == 0 {
        return 0;
    }
    memset_zero(data, 0x10c);
    w8(data + 3, 8);
    w8(data + 9, size >> 16);
    w8(data + 0xa, size >> 8);
    w8(data + 0xb, size);
    let cdb = scratch() + SCRATCH_CDB;
    memmove(static_addr(&CDB_MODE_SELECT_BLOCK_SIZE), cdb, 6);
    scsi_command_layer_fn_028d58(unit, cdb, 6, 6000, data, r8(cdb + 4), 0);
    free_dma(data);
    scsi_command_layer_fn_0299b0(unit);
    if size == r32(unit + U_BLOCK_SIZE) { old } else { 0 }
}
