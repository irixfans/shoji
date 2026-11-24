//! The SCSI tape driver: open, read, write, close, the commands it builds and the decoding of
//! the drives' sense data. Layouts are in `scsi_tape_regs`; memory is addressed by 32-bit address.

use crate::arcs_io::{E_BLOCK, E_BUFFER, E_COUNT, E_ERROR, E_KEY, E_MODE, E_OP, E_PARTITION, E_UNIT};
use crate::arcs_io::{OP_CLOSE, OP_INIT, OP_OPEN, OP_READ, OP_READ_STATUS, OP_WRITE};
use crate::config_tree_core::ext::{
    addr_of_static, memmove, memset_zero, r16, r32, r8, static_addr, w16, w32, w8, with_stack_words,
};
use crate::rt::Global;
use crate::scsi_tape_regs::*;

/// The last error (0 for none): the completion routine and the disk code write it too.
pub static SCSI_ERROR: Global<u32> = Global::new(0);
/// The highest adapter number the PCI bridge set-up found; the open check admits it.
pub static MAX_ADAPTER: Global<u32> = Global::new(0);
/// The tape's position in blocks since the last rewind, or -1 when it is not known.
static POSITION: Global<u32> = Global::new(0);
/// The units, by adapter row and target.
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
static UNIT_TABLE: Global<[u32; ADAPTER_ROWS * TARGETS]> = Global::new([0; ADAPTER_ROWS * TARGETS]);
/// The request block a read or write fills and hands to `scsi_tape_fn_03699c`.
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
static IO_REQUEST: Global<[u32; (REQUEST_SIZE / 4) as usize]> = Global::new([0; (REQUEST_SIZE / 4) as usize]);

const INVALID: u32 = u32::MAX;

// 0x8105f170 is a flag word nothing in the firmware ever writes; the code that tests it stays
// out of reach.
const FLAG_NEVER_SET: bool = false;

// The messages. NOTICE puts "NOTICE: SCSI tape #adapter,target " in front of each.
// 0x810526f4
const NOTICE_PREFIX: &[u8] = b"NOTICE: SCSI tape #%d,%d \0";
// 0x81052410, 0x8105242c, 0x8105244c, 0x8105246c, 0x81052478
const MSG_RECOVERED: &[u8] = b"had %d recoverable errors\n\0";
const MSG_BLOCK_ZERO: &[u8] = b"Error, internal blksize is 0\n\0";
const MSG_INCOMPATIBLE: &[u8] = b"Incompatible %s when reading\n\0";
const MSG_TAPE_MODE: &[u8] = b"tape mode\0";
const MSG_MEDIA: &[u8] = b"media\0";
// 0x81052480, 0x8105249c, 0x810524b4, 0x810524d4, 0x81052508
const MSG_MEDIA_ERROR: &[u8] = b"Uncorrectable media error\n\0";
const MSG_SERVO: &[u8] = b"Exabyte servo failure\n\0";
const MSG_FORMATTER: &[u8] = b"Exabyte data formatter failure\n\0";
const MSG_DRIVE_ERROR: &[u8] = b"Unrecoverable drive error cl=%x,cd=%x, exercd %x\n\0";
const MSG_WRITE_ERRORS: &[u8] = b"Excessive write errors\n\0";
// 0x81052520, 0x81052540, 0x81052560, 0x81052580, 0x8105259c
const MSG_CLEANING: &[u8] = b"Cleaning cartridge in drive\n\0";
const MSG_UNKNOWN_FORMAT: &[u8] = b"Unknown physical tape format\n\0";
const MSG_INCOMPATIBLE_MEDIA: &[u8] = b"Incompatible media in drive\n\0";
const MSG_CORRUPT: &[u8] = b"Media format is corrupted\n\0";
const MSG_DIAGNOSTIC: &[u8] = b"Drive diagnostic failure: code 0x%x\n\0";
// 0x810525c4, 0x810525e8, 0x81052604, 0x8105261c, 0x81052640
const MSG_HARDWARE: &[u8] = b"Hardware error, Non-recoverable\n\0";
const MSG_ABORTED: &[u8] = b"Command aborted by target\n\0";
const MSG_UNRECOVERABLE: &[u8] = b"Unrecoverable error\n\0";
const MSG_UNKNOWN_CAUSE: &[u8] = b"Check Condition with unknown cause\n\0";
const MSG_UNEXPECTED_KEY: &[u8] = b"Unexpected sense key %s (%x)\n\0";
// 0x81052660, 0x810526c0
const MSG_BLOCK_LARGER: &[u8] =
    b"blocksize on tape larger than request of %d bytes\nBut actual blocksize couldn't be determined\n\0";
const MSG_BLOCK_MISMATCH: &[u8] = b"blocksize mismatch; blocksize on tape is %d bytes\n\0";

// 0x8104e580 to 0x8104e68c: the sense key names.
const SENSE_KEY_NAMES: [&[u8]; 16] = [
    b"No sense\0",
    b"Recovered Error\0",
    b"Drive not ready\0",
    b"Media error\0",
    b"Unrecoverable device error\0",
    b"Illegal request\0",
    b"Unit Attention\0",
    b"Data protect error\0",
    b"Unexpected blank media\0",
    b"Vendor Unique error\0",
    b"Copy Aborted\0",
    b"Aborted command\0",
    b"Search data successful\0",
    b"Volume overflow\0",
    b"Reserved (0xE)\0",
    b"Reserved (0xF)\0",
];

/// The commands the driver builds. `run_command` calls `builder` for the one it was given with
/// phase 0 to fill in the descriptor block, 1 after a failure and 2 after success.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Command {
    TestUnitReady,
    Rewind,
    ReadBlockLimits,
    ReadWrite,
    WriteFilemarks,
    Space,
    Inquiry,
    ModeSelect,
    ModeSense,
    LoadUnload,
    PreventAllow,
}

/// Stock's `break 7` for a division by zero.
fn divide_by_zero() -> ! {
    #[cfg(target_arch = "mips")]
    unsafe {
        core::arch::asm!("break 7, 0", options(noreturn))
    }
    #[cfg(not(target_arch = "mips"))]
    panic!("divide by zero");
}

fn div(a: u32, b: u32) -> u32 {
    a.checked_div(b).unwrap_or_else(|| divide_by_zero())
}

fn rem(a: u32, b: u32) -> u32 {
    a.checked_rem(b).unwrap_or_else(|| divide_by_zero())
}

fn state(unit: u32) -> u32 {
    r32(unit + U_STATE)
}

fn set_state(unit: u32, v: u32) {
    w32(unit + U_STATE, v);
}

fn state_or(unit: u32, bits: u32) {
    set_state(unit, state(unit) | bits);
}

fn state_and(unit: u32, mask: u32) {
    set_state(unit, state(unit) & mask);
}

fn set_cdb_lun_bits(unit: u32, v: u32) {
    w8(unit + U_CDB_FLAGS, (r8(unit + U_CDB_FLAGS) & 0xe0) | v);
}

/// The unit for an adapter row and target.
fn unit_slot(adapter: u32, target: u32) -> usize {
    (adapter * 16 + target) as usize
}

fn unit_at(adapter: u32, target: u32) -> u32 {
    UNIT_TABLE.get()[unit_slot(adapter, target)]
}

/// Fail the request: mark it failed and, if it has no error yet, call it EIO.
fn fail_request(req: u32) {
    w32(req + R_FLAGS, r32(req + R_FLAGS) | RF_FAILED);
    if r8(req + R_STATUS) == 0 {
        w8(req + R_STATUS, ERR_IO);
    }
}

#[cfg(not(test))]
mod ext {
    pub fn doscsi(sub: u32) {
        crate::scsi_adaptec::doscsi(sub);
    }
    pub fn alloc_subchannel(adapter: u32, target: u32) -> u32 {
        crate::scsi_adaptec::allocsubchannel(adapter, target, 0)
    }
    pub fn free_subchannel(sub: u32) {
        crate::scsi_adaptec::freesubchannel(sub);
    }
    pub fn set_sub_flag(sub: u32, on: u32) {
        crate::scsi_adaptec::scsi_adaptec_fn_019914(sub, on);
    }
    pub fn request_done(req: u32) {
        crate::scsi_glue::scsi_glue_fn_022b00(req);
    }
    pub fn delay_ms(ms: u32) {
        crate::hw_primitives::delay_ms(ms);
    }
    pub fn cache_flush(buf: u32, len: u32) {
        crate::audio_chime::play_tune_sequence(buf, len);
    }
    pub fn calloc(n: u32) -> u32 {
        crate::malloc_heap::calloc(1, n) as usize as u32
    }
    pub fn malloc(n: u32) -> u32 {
        crate::malloc_heap::malloc(n) as usize as u32
    }
    pub fn free(a: u32) {
        crate::malloc_heap::free(a as usize as *mut u8);
    }
    pub fn malloc_aligned_dma(n: u32) -> u32 {
        crate::malloc_heap::malloc_aligned_dma(n) as usize as u32
    }
    /// Print `fmt` with the words as its arguments (stock's message printer at level 6).
    pub fn print_words(fmt: u32, words: &[u32]) {
        crate::libc_stdio::printf_console_buffered(fmt as usize as *const u8, words.as_ptr());
    }
    pub fn address_of(words: &[u32]) -> u32 {
        words.as_ptr() as usize as u32
    }
    pub fn const_addr(s: &'static [u8]) -> u32 {
        s.as_ptr() as usize as u32
    }
}

#[cfg(test)]
#[path = "ext_tests.rs"]
pub(crate) mod ext;

use ext::*;

/// The id word of a file entry: target in bits 5 to 7, adapter from bit 9 and bit 0 set.
pub fn scsi_tape_fn_035818(entry: u32) -> u32 {
    ((r32(entry + E_KEY) & 7) << 5) | (r32(entry + E_UNIT) << 9) | 1
}

/// Position the tape at `block` of the file: rewind first when it is behind the position. 0 or
/// the request's error.
pub fn scsi_tape_fn_035838(unit: u32, block: u32) -> u32 {
    if block < *POSITION.get() {
        scsi_tape_fn_037034(unit, Command::Rewind, 0, r32(unit + U_TIMEOUT_REWIND), 0);
        if state(unit) & ST_BOM == 0 {
            return 1;
        }
    }
    let req = r32(unit + U_REQUEST);
    w32(r32(unit + U_SUB) + S_REQUEST, req);
    w32(req + R_LENGTH, block.wrapping_sub(*POSITION.get()));
    let time = div(r32(unit + U_SEEN_MAX).wrapping_mul(block), r32(unit + U_RATE));
    let timeout = time.max(r32(unit + U_TIMEOUT_SHORT));
    scsi_tape_fn_037034(unit, Command::Space, 0, timeout, 0);
    let status = r8(r32(unit + U_REQUEST) + R_STATUS);
    if status == 0 {
        *POSITION.get() = block;
    }
    r8(r32(unit + U_REQUEST) + R_STATUS)
}

/// The driver's open: the unit for the file's adapter and target, positioned at the file the
/// partition word names. 0, -1 (and the error in the entry) or the error code itself.
pub fn scsi_tape_fn_035950(entry: u32) -> u32 {
    *SCSI_ERROR.get() = 0;
    let adapter = r32(entry + E_UNIT);
    let target = r32(entry + E_KEY);
    if adapter >= 10 || target >= 16 {
        w32(entry + E_ERROR, ERR_NO_DEVICE);
        return ERR_NO_DEVICE;
    }
    let unit = unit_at(adapter, target);
    if unit != 0 && state(unit) & ST_OPEN != 0 {
        scsi_tape_fn_035ad4(entry);
    }
    scsi_tape_fn_0363f0(scsi_tape_fn_035818(entry), r32(entry + E_MODE));
    let error = *SCSI_ERROR.get();
    w32(entry + E_ERROR, error);
    if error != 0 {
        return error;
    }
    let unit = unit_at(r32(entry + E_UNIT), r32(entry + E_KEY));
    w32(entry + E_ERROR, *SCSI_ERROR.get());
    scsi_tape_fn_037034(unit, Command::Rewind, 0, r32(unit + U_TIMEOUT_REWIND), 0);
    let mut status = r32(entry + E_ERROR);
    if status == 0 {
        let files = r32(entry + E_PARTITION);
        if files != 0 {
            w32(r32(unit + U_REQUEST) + R_LENGTH, files);
            scsi_tape_fn_037034(unit, Command::Space, 1, r32(unit + U_TIMEOUT_LONG), 0);
            status = r8(r32(unit + U_REQUEST) + R_STATUS);
            w32(entry + E_ERROR, status);
        }
    }
    if status != 0 {
        scsi_tape_fn_035ad4(entry);
        return INVALID;
    }
    0
}

/// The driver's close: 0, or -1 with the error in the entry.
pub fn scsi_tape_fn_035ad4(entry: u32) -> u32 {
    *SCSI_ERROR.get() = 0;
    scsi_tape_fn_0365f8(scsi_tape_fn_035818(entry), r32(entry + E_MODE));
    *POSITION.get() = INVALID;
    let error = *SCSI_ERROR.get();
    w32(entry + E_ERROR, error);
    if error != 0 { INVALID } else { 0 }
}

/// The driver's read (`op` 1) and write (2): fill the request block from the entry and hand it
/// to the transfer routine, then take what it moved off the entry's count.
pub fn scsi_tape_fn_035b3c(entry: u32, op: u32) -> u32 {
    *SCSI_ERROR.get() = 0;
    let req = addr_of_static(&IO_REQUEST);
    let id = scsi_tape_fn_035818(entry);
    w32(req + 0x1c, id);
    w32(req + R_FLAGS, u32::from(op == 1));
    w32(req + R_LENGTH, r32(entry + E_COUNT));
    // Stock stores the block number over the buffer address and never sets the request's block
    // word, which the test below then reads as 0.
    w32(req + R_BUFFER, r32(entry + E_BUFFER));
    w32(req + R_BUFFER, r32(entry + E_BLOCK));
    if r32(req + R_BLOCK) != *POSITION.get() {
        let unit = unit_at(r32(entry + E_UNIT), r32(entry + E_KEY));
        if scsi_tape_fn_035838(unit, r32(entry + E_BLOCK)) != 0 {
            w32(entry + E_ERROR, ERR_IO);
            return ERR_IO;
        }
    }
    scsi_tape_fn_03699c(req);
    let error = *SCSI_ERROR.get();
    w32(entry + E_ERROR, error);
    if error != 0 {
        *POSITION.get() = INVALID;
    } else {
        w32(entry + E_COUNT, r32(entry + E_COUNT).wrapping_sub(r32(req + R_RESIDUAL)));
    }
    error
}

/// The driver's read status (op 6): try a read of one block into a scratch buffer, to say whether
/// the tape holds data. 0, or the error.
pub fn scsi_tape_fn_035c54(entry: u32) -> u32 {
    let id = scsi_tape_fn_035818(entry);
    let conv = scsi_tape_fn_038c78(id);
    let unit = unit_at((id >> 9) & 0xff, conv & 7);
    if state(unit) & (ST_EOM | ST_EOD | ST_FILEMARK) != 0 {
        w32(entry + E_ERROR, ERR_AGAIN);
        return ERR_AGAIN;
    }
    let size = if id & 0x40 != 0 && r32(unit + U_DRIVE_FLAGS) & DF_FIXED_BLOCKS != 0 {
        r32(unit + U_BLOCK_MIN)
    } else {
        r32(unit + U_BLOCK)
    };
    let buffer = malloc(size);
    if buffer == 0 {
        w32(entry + E_ERROR, ERR_NO_MEMORY);
        return ERR_NO_MEMORY;
    }
    w32(entry + E_BUFFER, buffer);
    w32(entry + E_COUNT, size);
    if scsi_tape_fn_035b3c(entry, 1) != 0 || r32(entry + E_COUNT) == 0 {
        free(buffer);
        w32(entry + E_ERROR, ERR_AGAIN);
        return ERR_AGAIN;
    }
    free(buffer);
    w32(entry + E_COUNT, size);
    0
}

/// The driver entry the device tree holds: the file entry's operation word picks what to do.
pub extern "C" fn scsi_tape_fn_035d6c(_node: u32, entry: u32) -> u32 {
    match r32(entry + E_OP) {
        OP_INIT => {
            scsi_tape_fn_035f0c();
            0
        }
        OP_OPEN => scsi_tape_fn_035950(entry),
        OP_READ => scsi_tape_fn_035b3c(entry, 1),
        OP_WRITE => scsi_tape_fn_035b3c(entry, 2),
        OP_CLOSE => scsi_tape_fn_035ad4(entry),
        OP_READ_STATUS => scsi_tape_fn_035c54(entry),
        _ => {
            w32(entry + E_ERROR, ERR_INVALID);
            ERR_INVALID
        }
    }
}

/// The table row's bytes, as they lie in memory.
fn row_bytes(row: &TapeType) -> [u8; TYPE_ROW_BYTES as usize] {
    let mut out = [0u8; TYPE_ROW_BYTES as usize];
    for (i, w) in row.words.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&w.to_be_bytes());
    }
    out
}

/// Whether `n` bytes of `text` equal the ones at `mem`, ending together at a zero byte.
fn text_matches(text: &[u8], mem: u32, n: u32) -> bool {
    for i in 0..n as usize {
        let (a, b) = (u32::from(text[i]), r8(mem + i as u32));
        if a != b {
            return false;
        }
        if a == 0 {
            break;
        }
    }
    true
}

/// Write a row at `dest`, with the address of its mode bytes in the pointer word.
fn write_row(dest: u32, row: &TapeType) {
    for (i, w) in row.words.iter().enumerate() {
        let w = if i == 8 { row.modes.map_or(0, const_addr) } else { *w };
        w32(dest + 4 * i as u32, w);
    }
}

/// The drive table row for the inquiry answer at `inq` (first prefix match, else the default),
/// copied to `dest` unless 0. Returns the row's sense style.
pub fn scsi_tape_fn_035e1c(inq: u32, dest: u32) -> u32 {
    let (vendor, product) = if r8(inq + 4) == 0 {
        (static_addr(DEFAULT_VENDOR), static_addr(DEFAULT_PRODUCT))
    } else {
        (inq + 8, inq + 0x10)
    };
    let mut found = &DEFAULT_TYPE;
    for row in &TYPE_TABLE {
        let bytes = row_bytes(row);
        let (vlen, plen) = (u32::from(bytes[2]), u32::from(bytes[3]));
        if text_matches(&bytes[4..], vendor, vlen) && text_matches(&bytes[0xc..], product, plen) {
            found = row;
            break;
        }
    }
    if dest != 0 {
        write_row(dest, found);
    }
    (found.words[0] >> 16) & 0xff
}

/// Forget every unit.
pub fn scsi_tape_fn_035f0c() {
    *UNIT_TABLE.get() = [0; ADAPTER_ROWS * TARGETS];
    *POSITION.get() = INVALID;
}

fn scale_timeouts(unit: u32) {
    for off in [U_TIMEOUT_REWIND, U_TIMEOUT_LONG, U_TIMEOUT_SHORT] {
        w32(unit + off, r32(unit + off).wrapping_mul(100));
    }
}

/// The unit for the adapter and target `raw` names, made and asked what it is the first time.
/// Returned even when the drive did not answer (the reason is in its request); 0 when none.
pub fn scsi_tape_fn_035f3c(id: u32, raw: u32) -> u32 {
    let adapter = (raw >> 9) & 0xff;
    let target = id & 7;
    let slot = unit_slot(adapter, target);
    let mut unit = UNIT_TABLE.get()[slot];
    let first = unit == 0;
    if first {
        unit = calloc(UNIT_SIZE);
        if unit == 0 {
            return 0;
        }
        UNIT_TABLE.get()[slot] = unit;
        w32(unit + U_REQUEST, calloc(REQUEST_SIZE));
        w32(unit + U_REQUEST_SENSE, calloc(REQUEST_SIZE));
        w32(unit + U_BUFFER, malloc_aligned_dma(0x28));
        w32(unit + U_OWNER, INVALID);
        w32(unit + U_SEEN_MIN, INVALID);
        w32(unit + U_SEEN_MAX, 0);
        write_row(unit + U_TYPE, &DEFAULT_TYPE);
        scale_timeouts(unit);
    } else if state(unit) & ST_OPEN != 0 {
        *SCSI_ERROR.get() = ERR_BUSY;
        return 0;
    }
    let req = r32(unit + U_REQUEST);
    w32(req + R_ID, id);
    w32(r32(unit + U_REQUEST_SENSE) + R_ID, id);
    let sub = alloc_subchannel(adapter, target);
    w32(unit + U_SUB, sub);
    if sub == 0 {
        w8(req + R_STATUS, ERR_NO_DEVICE);
        return unit;
    }
    w32(sub + S_UNIT, unit);
    w32(sub + S_REQUEST, req);
    scsi_tape_fn_037034(unit, Command::Inquiry, 0x28, r32(unit + U_TIMEOUT_SHORT), 0);
    if r8(req + R_STATUS) != 0 {
        w8(req + R_STATUS, ERR_NO_DEVICE);
        return unit;
    }
    let inq = r32(unit + U_BUFFER);
    w8(unit + U_ANSI_LEVEL, r8(inq + 2) & 7);
    // Stock reads these two as words, so the tests land on bytes 3 and 7 of the answer.
    let flag = r32(inq) & 0xf == 2 && (r32(inq + 4) >> 4) & 1 != 0;
    w8(unit + U_SYNC_FLAG, u32::from(flag));
    scsi_tape_fn_035e1c(inq, unit + U_TYPE);
    w32(unit + U_ALIGN, r32(unit + U_ALIGN_DEFAULT));
    if first {
        w32(unit + U_BLOCK_DEFAULT_COPY, r32(unit + U_BLOCK_DEFAULT));
    }
    scale_timeouts(unit);
    scsi_tape_fn_037034(unit, Command::TestUnitReady, 0, r32(unit + U_TIMEOUT_SHORT), 0);
    let status = r8(req + R_STATUS);
    if status != 0 && status != 3 {
        return unit;
    }
    if state(unit) & ST_UNIT_ATTENTION != 0 || state(unit) & ST_ONLINE == 0 {
        w32(unit + U_READS + 4, 0);
        w32(unit + U_READS, 0);
        w32(unit + U_SEEN_MIN, INVALID);
        w32(unit + U_BLOCK_LAST, 0);
        w32(unit + U_SEEN_MAX, 0);
        if r32(unit + U_DRIVE_FLAGS) & DF_CLEAR_MODE_BIT != 0 {
            w8(unit + U_MODE_BITS, r8(unit + U_MODE_BITS) & 0x7f);
        }
        state_and(unit, !ST_UNIT_ATTENTION);
    }
    if first {
        if r8(unit + U_KIND) == 1 {
            w8(unit + U_MODE_BITS, r8(unit + U_MODE_BITS) | 0x40);
        }
        if r32(unit + U_DRIVE_FLAGS) & DF_COMPRESS_BIT != 0 {
            w8(unit + U_MODE_BITS, r8(unit + U_MODE_BITS) | 0x20);
        }
    }
    if id & 0x40 != 0 && r32(unit + U_DRIVE_FLAGS) & DF_FIXED_BLOCKS != 0 {
        w32(unit + U_BLOCK, 1);
    } else {
        w32(unit + U_BLOCK, r32(unit + U_BLOCK_DEFAULT_COPY));
    }
    if r32(unit + U_DRIVE_FLAGS) & DF_DENSITY_SELECT != 0 {
        let code = r8(unit + U_DENSITY_CODES + ((raw & 0x18) >> 3));
        w16(unit + U_MODE_BITS, ((code << 5) & 0x1fe0) | (r16(unit + U_MODE_BITS) & 0xe01f));
    }
    scsi_tape_fn_037034(unit, Command::ModeSense, 0x1c, r32(unit + U_TIMEOUT_SHORT), 0);
    w8(req + R_STATUS, 0);
    scsi_tape_fn_037034(unit, Command::ModeSelect, 0, r32(unit + U_TIMEOUT_SHORT), 0);
    w8(req + R_STATUS, 0);
    unit
}

/// A mode sense, then: 1 when it failed. A unit open for writing forgets the media bits.
pub fn scsi_tape_fn_03636c(unit: u32) -> u32 {
    let req = r32(unit + U_REQUEST);
    scsi_tape_fn_037034(unit, Command::ModeSense, 0x1c, r32(unit + U_TIMEOUT_SHORT), 0);
    if r8(req + R_STATUS) != 0 {
        return 1;
    }
    if r8(unit + U_OPEN_MODE) & 2 != 0 && state(unit) & (ST_MEDIA_A | ST_MEDIA_B) != 0 {
        state_and(unit, !(ST_MEDIA_A | ST_MEDIA_B));
    }
    0
}

/// Open the unit for the id word: make it, check the drive, lock the medium in and note the
/// owner. The outcome is in `SCSI_ERROR`.
pub fn scsi_tape_fn_0363f0(id: u32, mode: u32) {
    let adapter = (id >> 9) & 0xff;
    let conv = scsi_tape_fn_038c78(id);
    let target = conv & 7;
    if (*MAX_ADAPTER.get() as i32) < adapter as i32 || target >= 0x11 {
        *SCSI_ERROR.get() = ERR_NO_DEVICE;
        return;
    }
    let unit = scsi_tape_fn_035f3c(conv, id);
    let mut req = 0;
    let mut failed = unit == 0;
    if unit == 0 {
        if *SCSI_ERROR.get() == 0 {
            *SCSI_ERROR.get() = ERR_NO_MEMORY;
        }
    } else {
        req = r32(unit + U_REQUEST);
        if r8(req + R_STATUS) != 0 {
            failed = true;
        } else {
            w8(unit + U_OPEN_MODE, mode);
            if state(unit) & ST_ONLINE != 0 && scsi_tape_fn_03636c(unit) != 0 {
                failed = true;
            }
        }
    }
    if failed {
        if *SCSI_ERROR.get() == 0 && unit != 0 {
            *SCSI_ERROR.get() = r8(req + R_STATUS);
        }
        if unit != 0 && state(unit) & ST_OPEN == 0 {
            set_state(unit, state(unit) & ST_KEEP_ON_CLOSE);
            let sub = r32(unit + U_SUB);
            if sub != 0 {
                free_subchannel(sub);
            }
        }
        return;
    }
    if r32(unit + U_DRIVE_FLAGS) & DF_LOCKABLE != 0 {
        scsi_tape_fn_037034(unit, Command::PreventAllow, 1, r32(unit + U_TIMEOUT_SHORT), 0);
    }
    scsi_tape_fn_037034(unit, Command::ReadBlockLimits, 0, r32(unit + U_TIMEOUT_SHORT), 0);
    state_or(unit, ST_OPEN);
    w32(unit + U_OWNER, id);
    if r32(unit + U_DRIVE_FLAGS) & DF_SYNC_SIGNAL != 0 || r8(unit + U_SYNC_FLAG) != 0 {
        set_sub_flag(r32(unit + U_SUB), 1);
    }
}

/// Close the unit: file marks after a write, a rewind unless the id word says no, then report
/// recovered errors and free the sub-channel. The outcome is in `SCSI_ERROR`.
pub fn scsi_tape_fn_0365f8(id: u32, _mode: u32) {
    let adapter = (id >> 9) & 0xff;
    let conv = scsi_tape_fn_038c78(id);
    let unit = unit_at(adapter, conv & 7);
    let req = r32(unit + U_REQUEST);
    w32(r32(unit + U_SUB) + S_REQUEST, req);
    w8(req + R_STATUS, 0);
    let st = state(unit);
    let flags = r32(unit + U_DRIVE_FLAGS);
    if st & ST_ONLINE == 0 {
        if st & ST_LOADED != 0 {
            w8(req + R_STATUS, ERR_IO);
        }
    } else {
        if st & 0x30_0884 == ST_WRITING {
            let single = if st & 0x4_0008 == 8 && scsi_tape_fn_038478(unit) == 0 { 0 } else { 1 };
            if single != 0 && flags & DF_TWO_FILEMARKS != 0 {
                scsi_tape_fn_037034(unit, Command::WriteFilemarks, 1, r32(unit + U_TIMEOUT_SHORT), 0);
                scsi_tape_fn_037034(unit, Command::WriteFilemarks, 1, r32(unit + U_TIMEOUT_SHORT), 0);
                if conv & 0x10 != 0 && r8(req + R_STATUS) == 0 {
                    w32(r32(unit + U_SUB) + S_REQUEST, req);
                    w32(req + R_LENGTH, INVALID);
                    scsi_tape_fn_037034(unit, Command::Space, 1, r32(unit + U_TIMEOUT_LONG), 0);
                }
            } else {
                scsi_tape_fn_037034(unit, Command::WriteFilemarks, single, r32(unit + U_TIMEOUT_SHORT), 0);
                if conv & 0x10 != 0 && matches!(r8(unit + U_KIND), 5 | 8) {
                    w32(req + R_LENGTH, INVALID);
                    let seen = div(r32(unit + U_SEEN_MAX), r32(unit + U_RATE));
                    scsi_tape_fn_037034(unit, Command::Space, 0, seen.max(r32(unit + U_TIMEOUT_SHORT)), 0);
                    w32(req + R_LENGTH, 1);
                    let seen = div(r32(unit + U_SEEN_MAX), r32(unit + U_RATE));
                    scsi_tape_fn_037034(unit, Command::Space, 0, seen.max(r32(unit + U_TIMEOUT_SHORT)), 0);
                }
            }
        }
        if conv & 0x10 == 0 {
            if FLAG_NEVER_SET && flags & DF_LOCKABLE != 0 {
                scsi_tape_fn_037034(unit, Command::PreventAllow, 0, r32(unit + U_TIMEOUT_SHORT), 0);
            }
            scsi_tape_fn_037034(unit, Command::Rewind, 0, r32(unit + U_TIMEOUT_REWIND), 0);
        }
    }
    if r32(unit + U_DRIVE_FLAGS) & DF_LOCKABLE != 0 {
        scsi_tape_fn_037034(unit, Command::PreventAllow, 0, r32(unit + U_TIMEOUT_SHORT), 0);
    }
    let recovered = r32(unit + U_RECOVERED);
    if recovered != 0 && st & ST_LOADED != 0 {
        notice(unit, MSG_RECOVERED, recovered, 0, 0);
        w32(unit + U_RECOVERED, 0);
    }
    set_state(unit, state(unit) & ST_KEEP_ON_CLOSE);
    if r32(unit + U_DRIVE_FLAGS) & DF_SYNC_SIGNAL != 0 || r8(unit + U_SYNC_FLAG) != 0 {
        set_sub_flag(r32(unit + U_SUB), 0);
    }
    free_subchannel(r32(unit + U_SUB));
    *SCSI_ERROR.get() = r8(req + R_STATUS);
}

/// Build and run `build`'s command, then call its builder with 2 (done) or 1 (failed). Busy is
/// retried every 200 ms while the budget lasts, a check condition up to three times.
pub fn scsi_tape_fn_037034(unit: u32, build: Command, arg: u32, timeout: u32, extra: u32) {
    let saved_state = state(unit);
    let sub = r32(unit + U_SUB);
    let mut retries = 3i32;
    let (mut budget, sub_timeout) = if (timeout as i32) >= 0 {
        ((r32(unit + U_BUSY_BUDGET) as i32).wrapping_add(0x258), timeout)
    } else {
        (0, timeout.wrapping_neg())
    };
    if budget < 0 {
        return;
    }
    let original = r32(sub + S_REQUEST);
    loop {
        w32(sub + S_TIMEOUT, sub_timeout);
        memset_zero(unit, 0xa);
        builder(build, unit, 0, arg, extra);
        let op = r8(unit + U_CDB);
        w8(unit + U_COMMAND_SAVED, op);
        let long = matches!(op & 0x60, 0x20 | 0x40);
        w32(sub + S_COMMAND_LEN, if long { 10 } else { 6 });
        let current = r32(sub + S_REQUEST);
        w8(current + R_STATUS, 0);
        let st = state(unit);
        if st & STATE_FOR_COMMAND_TABLE != 0 && COMMAND_TABLE.get(r8(unit + U_COMMAND_SAVED) as usize) == Some(&true) {
            set_state(unit, (st & 0xfcf7_3ff4) | 0x20);
        }
        doscsi(sub);
        if r32(sub + S_ADAPTER_ERROR) != 0 {
            w8(current + R_STATUS, ERR_IO);
            w32(current + R_FLAGS, r32(current + R_FLAGS) | RF_FAILED);
            builder(build, unit, 1, arg, extra);
            return;
        }
        match r8(sub + S_STATUS) {
            0 => {
                if build == Command::ReadWrite && saved_state & 0x30_0402 == 2 {
                    w32(r32(unit + U_SUB) + S_REQUEST, r32(unit + U_REQUEST));
                    scsi_tape_fn_037034(unit, Command::WriteFilemarks, 0, r32(unit + U_TIMEOUT_SHORT), 0);
                    let status = r8(r32(unit + U_REQUEST) + R_STATUS);
                    if status != 0 {
                        w8(original + R_STATUS, status);
                        w32(original + R_FLAGS, r32(original + R_FLAGS) | RF_FAILED);
                        builder(build, unit, 1, arg, extra);
                        return;
                    }
                }
                builder(build, unit, 2, arg, extra);
                return;
            }
            8 => {
                w32(unit + U_BUSY_BUDGET, 0);
                if budget == 0 {
                    w8(original + R_STATUS, ERR_BUSY);
                    builder(build, unit, 1, arg, extra);
                    return;
                }
                delay_ms(0xc8);
                budget -= 0xc8;
                w32(sub + S_REQUEST, original);
            }
            2 => {
                w32(sub + S_REQUEST, original);
                let how = scsi_tape_fn_0384b4(unit);
                if how == 6 || how == 1 {
                    retries -= 1;
                    if retries <= 0 {
                        w8(current + R_STATUS, ERR_IO);
                        w32(current + R_FLAGS, r32(current + R_FLAGS) | RF_FAILED);
                        builder(build, unit, 1, arg, extra);
                        return;
                    }
                } else {
                    builder(build, unit, if how != 0 { 1 } else { 2 }, arg, extra);
                    return;
                }
            }
            _ => {
                builder(build, unit, 1, arg, extra);
                return;
            }
        }
        if budget < 0 {
            return;
        }
    }
}

/// Call the builder for `build`.
fn builder(build: Command, unit: u32, phase: u32, arg: u32, extra: u32) {
    match build {
        Command::TestUnitReady => unlisted_code_0375d4(unit, phase, arg, extra),
        Command::Rewind => scsi_tape_fn_0377a8(unit, phase, arg, extra),
        Command::ReadBlockLimits => scsi_tape_fn_037ce8(unit, phase, arg, extra),
        Command::ReadWrite => scsi_tape_fn_03794c(unit, phase, arg, extra),
        Command::WriteFilemarks => scsi_tape_fn_037abc(unit, phase, arg, extra),
        Command::Space => unlisted_code_037868(unit, phase, arg, extra),
        Command::Inquiry => unlisted_code_037348(unit, phase, arg, extra),
        Command::ModeSelect => scsi_tape_fn_0373e8(unit, phase, arg, extra),
        Command::ModeSense => scsi_tape_fn_037660(unit, phase, arg, extra),
        Command::LoadUnload => scsi_tape_fn_037b54(unit, phase, arg, extra),
        Command::PreventAllow => unlisted_code_037cac(unit, phase, arg, extra),
    }
}

/// Point the adapter's request at the unit's own, with `length` bytes and `flags`.
fn start_request(unit: u32, length: u32, flags: u32, buffer: Option<u32>) -> u32 {
    let req = r32(unit + U_REQUEST);
    w32(req + R_LENGTH, length);
    w32(req + R_FLAGS, flags);
    if let Some(b) = buffer {
        w32(req + R_BUFFER, b);
    }
    w32(r32(unit + U_SUB) + S_REQUEST, req);
    req
}

/// Inquiry (0x12) for `arg` bytes into the unit's buffer. After success the answer must be a
/// sequential-access device (type 1) with removable medium and an ANSI version; else ENODEV.
pub fn unlisted_code_037348(unit: u32, phase: u32, arg: u32, _extra: u32) {
    let req = r32(unit + U_REQUEST);
    let buf = r32(unit + U_BUFFER);
    if phase == 0 {
        w8(unit + U_CDB, CMD_INQUIRY);
        w8(unit + U_CDB + 4, arg);
        w32(req + R_BUFFER, buf);
        w32(req + R_LENGTH, arg);
        w32(req + R_FLAGS, 9);
        w32(r32(unit + U_SUB) + S_REQUEST, req);
        return;
    }
    if r8(req + R_STATUS) != 0 || phase == 1 {
        return;
    }
    if r8(buf) & 0x1f != 1 || (r8(buf + 1) as u8 as i8) >= 0 || r8(buf + 2) & 7 == 0 {
        w8(req + R_STATUS, ERR_NO_DEVICE);
    }
}

/// Mode select (0x15): the parameter header, the block descriptor with the density and block
/// size, then the drive's extra bytes. `arg` is the extra length, or 0 to use the drive row's.
pub fn scsi_tape_fn_0373e8(unit: u32, phase: u32, arg: u32, _extra: u32) {
    if phase != 0 {
        return;
    }
    let buf = r32(unit + U_BUFFER);
    memset_zero(buf, 0xc);
    let mut length = arg;
    if arg == 0 {
        let n = r8(unit + U_EXTRA_MODE_LEN);
        if n != 0 {
            memmove(r32(unit + U_EXTRA_MODE_PTR), buf + 0xc, n);
        }
        length = r8(unit + U_EXTRA_MODE_LEN);
    }
    let total = length + 0xc;
    if r8(unit + U_KIND) == 1 {
        w8(buf + 0xc, (r32(unit + U_MODE_BITS) << 1) >> 31);
    }
    if r32(unit + U_DRIVE_FLAGS) & DF_DENSITY_SELECT != 0 {
        w8(buf + 4, (r32(unit + U_MODE_BITS) << 3) >> 24);
    }
    if r8(unit + U_KIND) == 7 && state(unit) & ST_COMPRESS != 0 {
        w8(buf + 4, 0x80);
    }
    if r32(unit + U_DRIVE_FLAGS) & DF_COMPRESS_BIT != 0 {
        let low = if (r32(unit + U_MODE_BITS) << 2) >> 31 != 0 { 2 } else { 1 };
        w8(buf + 2, (r8(buf + 2) & 0xf0) | low);
    }
    if r8(unit + U_ANSI_LEVEL) >= 2 {
        set_cdb_lun_bits(unit, 0x10);
    }
    w8(unit + U_CDB, CMD_MODE_SELECT);
    w8(unit + U_CDB + 4, total);
    let req = r32(unit + U_REQUEST);
    w32(req + R_LENGTH, total & 0xff);
    w32(req + R_BUFFER, buf);
    w32(req + R_FLAGS, 8);
    w32(r32(unit + U_SUB) + S_REQUEST, req);
    w8(buf + 3, 8);
    w8(buf + 2, r8(buf + 2) | 0x10);
    if state(unit) & ST_PENDING_MODE == 0 {
        let id = r32(r32(unit + U_REQUEST) + R_ID);
        if id & 0x40 == 0 || r32(unit + U_DRIVE_FLAGS) & DF_FIXED_BLOCKS == 0 {
            let block = r32(unit + U_BLOCK);
            w8(buf + 0xb, block);
            w8(buf + 0xa, block >> 8);
            w8(buf + 9, block >> 16);
        }
    }
}

/// Test unit ready (0x00). After success the unit is online when its drive flags say it
/// reports that; after failure it is offline unless the drive is becoming ready (5).
pub fn unlisted_code_0375d4(unit: u32, phase: u32, _arg: u32, _extra: u32) {
    match phase {
        0 => {
            w8(unit + U_CDB, CMD_TEST_UNIT_READY);
            start_request(unit, 0, 8, None);
        }
        2 => {
            if r32(unit + U_DRIVE_FLAGS) & DF_REPORTS_READY != 0 {
                state_or(unit, ST_ONLINE);
            }
        }
        _ => {
            if r8(r32(unit + U_REQUEST) + R_STATUS) != 5 {
                state_and(unit, !ST_ONLINE);
            }
        }
    }
}

/// Mode sense (0x1a) of page `extra` for `arg` bytes into the unit's buffer. After success the
/// write-protect bit, the medium type and the compression bit are taken from the answer.
pub fn scsi_tape_fn_037660(unit: u32, phase: u32, arg: u32, extra: u32) {
    let buf = r32(unit + U_BUFFER);
    if phase == 0 {
        w8(unit + U_CDB, CMD_MODE_SENSE);
        w8(unit + U_CDB + 4, arg);
        w8(unit + U_CDB + 2, extra);
        start_request(unit, arg, 9, Some(buf));
        return;
    }
    if phase == 1 {
        return;
    }
    if (r8(buf + 2) as u8 as i8) < 0 {
        state_or(unit, ST_WRITE_PROTECT);
    } else {
        state_and(unit, !ST_WRITE_PROTECT);
    }
    let kind = r8(unit + U_KIND);
    if (kind == 3 || kind == 2) && r8(buf + 4) != 0 {
        state_and(unit, !(ST_MEDIA_A | ST_MEDIA_B));
        match r8(buf + 4) {
            5 => state_or(unit, ST_MEDIA_A),
            0xf => state_or(unit, ST_MEDIA_B),
            _ => {}
        }
    }
    if r8(unit + U_KIND) == 7 && r8(buf + 4) == 0x80 {
        state_or(unit, ST_COMPRESS);
    } else {
        state_and(unit, !ST_COMPRESS);
    }
}

/// Rewind (0x01). After success the unit is at the beginning of the tape.
pub fn scsi_tape_fn_0377a8(unit: u32, phase: u32, _arg: u32, _extra: u32) {
    match phase {
        0 => {
            w8(unit + U_CDB, CMD_REWIND);
            start_request(unit, 0, 8, None);
            if state(unit) & ST_COMPRESS_WANT != 0 || FLAG_NEVER_SET {
                set_cdb_lun_bits(unit, 1);
                w32(unit + U_BUSY_BUDGET, r32(r32(unit + U_SUB) + S_TIMEOUT));
            }
        }
        2 => {
            set_state(unit, (state(unit) & 0xfcf6_13f4) | 0x42);
            scsi_tape_fn_039020(unit);
            *POSITION.get() = 0;
        }
        _ => {}
    }
}

/// Space (0x11) by `arg` (0 blocks, 1 file marks, 3 end of data, 4 set marks); the count is the
/// current request's length, possibly negative.
pub fn unlisted_code_037868(unit: u32, phase: u32, arg: u32, _extra: u32) {
    let req = r32(r32(unit + U_SUB) + S_REQUEST);
    match phase {
        0 => {
            w8(unit + U_CDB, CMD_SPACE);
            set_cdb_lun_bits(unit, arg & 0x1f);
            let count = r32(req + R_LENGTH);
            w8(unit + U_CDB + 2, count >> 16);
            w8(unit + U_CDB + 3, count >> 8);
            w8(unit + U_CDB + 4, count);
            w32(req + R_LENGTH, 0);
            w32(req + R_FLAGS, 8);
            state_and(unit, !0x2c00);
        }
        1 => {}
        _ => match arg {
            1 => {
                state_or(unit, ST_FILEMARK);
                if (r32(req + R_LENGTH) as i32) < 0 {
                    state_or(unit, ST_SHORT_TRANSFER);
                }
            }
            3 => state_or(unit, ST_EOD),
            4 => state_or(unit, ST_SETMARK),
            _ => {}
        },
    }
}

/// Read (0x08) or write (0x0a) of `arg` bytes: in fixed-block mode a count of blocks, else
/// bytes. After the transfer the block counters move.
pub fn scsi_tape_fn_03794c(unit: u32, phase: u32, arg: u32, _extra: u32) {
    let req = r32(r32(unit + U_SUB) + S_REQUEST);
    match phase {
        0 => {
            let read = r32(req + R_FLAGS) & RF_READ != 0;
            w8(unit + U_CDB, if read { CMD_READ } else { CMD_WRITE });
            let mut count = arg;
            if state(unit) & ST_PENDING_MODE == 0 {
                if r32(unit + U_MODE_BITS) >> 31 != 0 {
                    w8(unit + U_CDB_FLAGS, r8(unit + U_CDB_FLAGS) | 2);
                }
                let fixed = r32(req + R_ID) & 0x40 != 0 && r32(unit + U_DRIVE_FLAGS) & DF_FIXED_BLOCKS != 0;
                if !fixed {
                    if !read {
                        w32(unit + U_BLOCK_LAST, r32(unit + U_BLOCK));
                    }
                    set_cdb_lun_bits(unit, 1);
                    count = div(arg, r32(unit + U_BLOCK));
                }
            }
            w8(unit + U_CDB + 2, count >> 16);
            w8(unit + U_CDB + 3, count >> 8);
            w8(unit + U_CDB + 4, count);
        }
        2 => {
            if r32(req + R_ID) & 0x40 != 0 && r32(unit + U_DRIVE_FLAGS) & DF_FIXED_BLOCKS != 0 {
                w32(unit + U_BLOCK_LAST, r32(req + R_LENGTH).wrapping_sub(r32(req + R_RESIDUAL)));
            } else {
                w32(unit + U_BLOCK_LAST, r32(unit + U_BLOCK));
            }
            if r32(req + R_FLAGS) & RF_READ != 0 {
                w32(unit + U_READS, r32(unit + U_READS) + 1);
            } else {
                w32(unit + U_WRITES, r32(unit + U_WRITES) + 1);
            }
        }
        _ => w32(unit + U_BLOCK_LAST, 0),
    }
}

/// Write filemarks (0x10): `arg` of them, `extra` in the low bits of byte 1 (the immediate
/// bit). After success the unit has just written one or the other kind of mark.
pub fn scsi_tape_fn_037abc(unit: u32, phase: u32, arg: u32, extra: u32) {
    match phase {
        0 => {
            set_cdb_lun_bits(unit, extra & 0x1f);
            w8(unit + U_CDB, CMD_WRITE_FILEMARKS);
            w8(unit + U_CDB + 2, arg >> 16);
            w8(unit + U_CDB + 3, arg >> 8);
            w8(unit + U_CDB + 4, arg);
            start_request(unit, 0, 8, None);
        }
        2 => {
            state_and(unit, !ST_SHORT_TRANSFER);
            state_or(unit, if extra == 0 { ST_FILEMARK } else { ST_SETMARK });
        }
        _ => {}
    }
}

/// Load or unload (0x1b) by `arg & 3`. After success of a load the position is 0.
pub fn scsi_tape_fn_037b54(unit: u32, phase: u32, arg: u32, _extra: u32) {
    match phase {
        0 => {
            w8(unit + U_CDB, CMD_LOAD_UNLOAD);
            w8(unit + U_CDB + 4, arg & 3);
            start_request(unit, 0, 8, None);
            if arg & 1 == 0 && FLAG_NEVER_SET {
                set_cdb_lun_bits(unit, 1);
                w32(unit + U_BUSY_BUDGET, r32(r32(unit + U_SUB) + S_TIMEOUT));
            }
        }
        2 => {
            state_and(unit, 0xfcf6_13b4);
            if arg & 1 != 0 {
                state_or(unit, 0x2_0042);
                *POSITION.get() = 0;
            }
        }
        _ => {}
    }
}

/// Prevent or allow medium removal (0x1e) by `arg`.
pub fn unlisted_code_037cac(unit: u32, phase: u32, arg: u32, _extra: u32) {
    if phase == 0 {
        w8(unit + U_CDB, CMD_PREVENT_ALLOW);
        w8(unit + U_CDB + 4, arg);
        start_request(unit, 0, 8, None);
    }
}

/// Read block limits (0x05): the answer is six bytes; after success the fixed and largest block
/// sizes are taken from it and the smallest and largest seen are widened.
pub fn scsi_tape_fn_037ce8(unit: u32, phase: u32, _arg: u32, _extra: u32) {
    let buf = r32(unit + U_BUFFER);
    match phase {
        0 => {
            w8(unit + U_CDB, CMD_READ_BLOCK_LIMITS);
            start_request(unit, 6, 9, Some(buf));
        }
        2 => {
            let mut fixed = (r8(buf + 4) << 8) | r8(buf + 5);
            w32(unit + U_BLOCK_MIN, fixed);
            let max = (r8(buf + 1) << 16) | (r8(buf + 2) << 8) | r8(buf + 3);
            w32(unit + U_BLOCK_MAX, max);
            if fixed == 0 {
                w32(unit + U_BLOCK_MIN, max);
                fixed = max;
            }
            if fixed < r32(unit + U_SEEN_MIN) {
                w32(unit + U_SEEN_MIN, fixed);
            }
            if r32(unit + U_SEEN_MAX) < max {
                w32(unit + U_SEEN_MAX, max);
            }
        }
        _ => {}
    }
}

/// Request sense (0x03) into the unit's sense area through its second request block. 0, or -1
/// when the adapter or the target failed it.
pub fn scsi_tape_fn_037c08(unit: u32) -> u32 {
    let req = r32(unit + U_REQUEST_SENSE);
    let sub = r32(unit + U_SUB);
    memset_zero(unit, 6);
    w8(req + R_STATUS, 0);
    w32(sub + S_TIMEOUT, r32(unit + U_TIMEOUT_SHORT));
    w8(unit + U_CDB, CMD_REQUEST_SENSE);
    w8(unit + U_CDB + 4, 0x1a);
    w32(req + R_BUFFER, unit + U_SENSE);
    w32(req + R_LENGTH, 0x1a);
    w32(req + R_FLAGS, 9);
    w32(sub + S_REQUEST, req);
    doscsi(sub);
    if r32(sub + S_ADAPTER_ERROR) != 0 || r8(sub + S_STATUS) != 0 { INVALID } else { 0 }
}

/// Decode the unit's sense data by its drive row's sense style (0 to 6): state bits, notices,
/// and the information bytes added to the recovered-error count while open.
pub fn scsi_tape_fn_037da8(unit: u32) {
    let sense = unit + U_SENSE;
    let b = |i: u32| r8(sense + i);
    let mut info = 0u32;
    let mut done = false;
    match r8(unit + U_SENSE_STYLE) {
        5 | 6 => {
            info = (b(0x10) << 16) | (b(0x11) << 8) | b(0x12);
            if b(0x13) & 1 != 0 {
                set_state(unit, (state(unit) & 0xfcf6_1ff4) | 2);
            }
            if b(0x14) & 0x20 != 0 {
                state_or(unit, ST_WRITE_PROTECT);
            }
            if b(0x13) & 2 != 0 {
                state_and(unit, !ST_ONLINE);
            }
            if b(0x13) & 0x10 != 0 {
                notice(unit, MSG_MEDIA_ERROR, 0, 0, 0);
            }
            if b(0x14) & 2 != 0 {
                notice(unit, MSG_SERVO, 0, 0, 0);
            }
            if b(0x14) & 1 != 0 {
                notice(unit, MSG_FORMATTER, 0, 0, 0);
            }
            done = true;
        }
        4 => {
            let (asc, ascq) = (b(0xc), b(0xd));
            if asc == 0 {
                match ascq {
                    1 => state_or(unit, ST_FILEMARK),
                    2 => set_state(unit, (state(unit) & 0xfcf7_3ff4) | 8),
                    4 => set_state(unit, (state(unit) & 0xfcf6_1ff4) | 2),
                    5 => set_state(unit, (state(unit) & 0xfcf7_3ff4) | ST_EOD),
                    _ => {}
                }
            } else if asc == 0x11 && ascq == 1 && state(unit) & 8 != 0 {
                state_or(unit, 1);
            } else if asc == 0x27 {
                state_or(unit, ST_WRITE_PROTECT);
            } else if asc == 0x2e {
                state_or(unit, ST_EOD);
            }
            done = true;
        }
        1 => {
            match r8(unit + U_KIND) {
                1 => {
                    if b(7) != 0 {
                        let asc = b(8);
                        if asc == 0x17 {
                            state_or(unit, ST_WRITE_PROTECT);
                        }
                        if asc == 0x34 {
                            state_or(unit, ST_EOD);
                        }
                        info = (b(9) << 8) | b(0xa);
                    }
                }
                6 => info = (b(0xc) << 8) | b(0xd),
                _ => {}
            }
            done = true;
        }
        3 => {
            match r8(unit + U_KIND) {
                2 => {
                    info = (b(0xc) << 8) | b(0xd);
                    let (class, code) = (b(0xe) >> 4, b(0xe) & 0xf);
                    // Stock's table covers classes 0xc to 0x3f; a nibble only reaches 0xc to 0xf,
                    // and of those only 0xc names anything.
                    if class == 0xc {
                        notice(unit, MSG_DRIVE_ERROR, class, code, b(0xf));
                    }
                }
                3 => info = (b(0xc) << 8) | b(0xd),
                _ => {}
            }
            done = true;
        }
        0 => {
            if r8(unit + U_ANSI_LEVEL) < 2 {
                done = true;
            }
        }
        2 => {
            if r8(unit + U_ANSI_LEVEL) < 2 {
                info = (b(0xc) << 8) | b(0xd);
                done = true;
            }
        }
        _ => done = true,
    }
    if !done {
        let (asc, ascq) = (b(0xc), b(0xd));
        match asc {
            0 => match ascq {
                1 => state_or(unit, ST_FILEMARK),
                2 => state_or(unit, 1),
                3 => state_or(unit, ST_SETMARK),
                4 => state_or(unit, 2),
                5 => state_or(unit, ST_EOD),
                _ => {}
            },
            3 => {
                if ascq == 2 {
                    notice(unit, MSG_WRITE_ERRORS, 0, 0, 0);
                }
            }
            0x27 => state_or(unit, ST_WRITE_PROTECT),
            0x30 => {
                if ascq == 3 {
                    notice(unit, MSG_CLEANING, 0, 0, 0);
                }
                if ascq == 1 {
                    notice(unit, MSG_UNKNOWN_FORMAT, 0, 0, 0);
                } else {
                    notice(unit, MSG_INCOMPATIBLE_MEDIA, 0, 0, 0);
                }
            }
            0x31 => notice(unit, MSG_CORRUPT, 0, 0, 0),
            0x3a => state_and(unit, !ST_ONLINE),
            0x40 => notice(unit, MSG_DIAGNOSTIC, ascq, 0, 0),
            _ => {}
        }
        if matches!(b(2) & 0xf, 1 | 3 | 4) {
            info = (b(0x10) << 8) | b(0x11);
        }
    }
    if state(unit) & ST_OPEN != 0 {
        w32(unit + U_RECOVERED, r32(unit + U_RECOVERED).wrapping_add(info));
    }
}

/// 0 when the drive's sense style is 1, 3, 5 or 6, else 1; the callers take 0 to mean the
/// information bytes cannot be trusted as a block count.
pub fn scsi_tape_fn_038478(unit: u32) -> u32 {
    u32::from(!matches!(r8(unit + U_SENSE_STYLE), 1 | 3 | 5 | 6))
}

/// The second form of an id word from `scsi_tape_fn_035818`: the same adapter, the target in
/// the low bits, and bit 4 from bit 0, bit 5 when bit 1 is clear and bit 6 from bit 2.
pub fn scsi_tape_fn_038c78(id: u32) -> u32 {
    let mut v = (id & 0xffff_ff00) | ((id >> 5) & 0xf);
    if id & 1 != 0 {
        v |= 0x10;
    }
    if id & 2 == 0 {
        v |= 0x20;
    }
    if id & 4 != 0 {
        v |= 0x40;
    }
    v
}

/// Probe the length of the block the tape is at (block size 1, a 4-byte read, then the old mode
/// and a reposition). Returns 4 minus the first word of the answer, or -1.
pub fn scsi_tape_fn_038cc0(unit: u32, id: u32) -> u32 {
    let mut result = 0u32;
    let flags = state(unit);
    if flags & 0x4809 != 0 || r8(unit + U_OPEN_MODE) & 1 == 0 || r32(unit + U_DRIVE_FLAGS) & DF_FIXED_BLOCKS == 0 {
        return INVALID;
    }
    if scsi_tape_fn_039020(unit) == 0 {
        return INVALID;
    }
    let flags = state(unit);
    if flags & ST_ONLINE == 0 {
        return INVALID;
    }
    let req = r32(unit + U_REQUEST);
    let kept = flags & 0xfcf7_3ff4;
    let fixed = r32(req + R_ID) & 0x40 != 0 && r32(unit + U_DRIVE_FLAGS) & DF_FIXED_BLOCKS != 0;
    let wanted = if !fixed && r32(unit + U_DRIVE_FLAGS) & DF_REWIND_AFTER_READ == 0 { 2 } else { 0x8002 };
    if flags & wanted == 0 {
        return INVALID;
    }
    let touched = flags & 0x8002;
    let saved_block = r32(unit + U_BLOCK);
    let mut new_block = saved_block;
    set_state(unit, flags | ST_PENDING_MODE);
    w32(unit + U_BLOCK, 1);
    scsi_tape_fn_037034(unit, Command::ModeSelect, 0, r32(unit + U_TIMEOUT_SHORT), 0);
    if r8(req + R_STATUS) != 0 {
        state_and(unit, !ST_PENDING_MODE);
    } else {
        let saved_id = r32(req + R_ID);
        let saved_fixed = r32(unit + U_BLOCK_MIN);
        w32(req + R_LENGTH, 4);
        w32(req + R_FLAGS, 9);
        w32(req + R_BUFFER, r32(unit + U_BUFFER));
        w32(unit + U_BLOCK_MIN, 4);
        w32(req + R_ID, id | 4);
        scsi_tape_fn_03699c(req);
        w32(req + R_ID, saved_id);
        state_and(unit, !ST_PENDING_MODE);
        w32(unit + U_BLOCK_MIN, saved_fixed);
        let sense_failed = r8(req + R_STATUS) != 0;
        let bad = if sense_failed {
            (r32(unit + U_SENSE) << 18) >> 31 == 0 || r8(unit + U_SENSE + 2) & 0xf != 0
        } else {
            false
        };
        if bad {
            result = INVALID;
        } else {
            let left = 4u32.wrapping_sub(r32(r32(unit + U_BUFFER)));
            if (left as i32) <= 0 {
                result = INVALID;
            } else {
                result = left;
                if fixed {
                    w32(unit + U_ALIGN, left);
                } else {
                    new_block = left;
                    w32(unit + U_ALIGN, div(r32(unit + U_ALIGN), left).wrapping_mul(left));
                }
                w32(unit + U_BLOCK_LAST, left);
            }
        }
        if touched & 2 != 0 {
            scsi_tape_fn_037034(unit, Command::Rewind, 0, r32(unit + U_TIMEOUT_REWIND), 0);
        } else {
            let cur = r32(r32(unit + U_SUB) + S_REQUEST);
            w32(cur + R_LENGTH, INVALID);
            scsi_tape_fn_037034(unit, Command::Space, 1, r32(unit + U_TIMEOUT_LONG), 0);
            let cur = r32(r32(unit + U_SUB) + S_REQUEST);
            w32(cur + R_LENGTH, 1);
            scsi_tape_fn_037034(unit, Command::Space, 1, r32(unit + U_TIMEOUT_LONG), 0);
        }
    }
    w32(unit + U_BLOCK, new_block);
    scsi_tape_fn_037034(unit, Command::ModeSelect, 0, r32(unit + U_TIMEOUT_SHORT), 0);
    set_state(unit, (state(unit) & !ST_READING) | kept);
    if r8(req + R_STATUS) != 0 { INVALID } else { result }
}

/// Make the unit ready: load the tape unless it is, then mode sense and mode select. 1 when the
/// unit is ready, 0 when the load or the mode select failed.
pub fn scsi_tape_fn_039020(unit: u32) -> u32 {
    if state(unit) & 0x60 == 0x60 {
        return 1;
    }
    scsi_tape_fn_037034(unit, Command::LoadUnload, 1, r32(unit + U_TIMEOUT_REWIND), 0);
    let req = r32(unit + U_REQUEST);
    if r8(req + R_STATUS) != 0 {
        return 0;
    }
    scsi_tape_fn_037034(unit, Command::ModeSense, 0x1c, r32(unit + U_TIMEOUT_SHORT), 0);
    scsi_tape_fn_037034(unit, Command::ModeSelect, 0, r32(unit + U_TIMEOUT_SHORT), 0);
    if r8(r32(unit + U_REQUEST) + R_STATUS) != 0 {
        return 0;
    }
    if r32(unit + U_DRIVE_FLAGS) & DF_EXTRA_PAGE != 0 {
        scsi_tape_fn_037034(unit, Command::ModeSense, 0x16, r32(unit + U_TIMEOUT_SHORT), 0x11);
        state_and(unit, 0xffbf_ffff);
        if r8(r32(unit + U_REQUEST) + R_STATUS) == 0 && r8(r32(unit + U_BUFFER) + 0xf) != 0 {
            state_or(unit, 0x40_0000);
        }
    }
    state_or(unit, 0x62);
    1
}

/// Notice that a read asked for more than the block that came: `count` blocks of the unit's
/// block size.
pub fn scsi_tape_fn_039150(unit: u32, count: u32) {
    if r8(unit + U_COMMAND_SAVED) != 8 || state(unit) & ST_PENDING_MODE != 0 {
        return;
    }
    notice(unit, MSG_BLOCK_LARGER, count.wrapping_mul(r32(unit + U_BLOCK)), 0, 0);
}

/// Notice that the block was not the size asked for: the difference in blocks times the size.
pub fn scsi_tape_fn_0391a8(unit: u32, asked: u32, got: u32) {
    if r8(unit + U_COMMAND_SAVED) != 8 || state(unit) & ST_PENDING_MODE != 0 {
        return;
    }
    notice(unit, MSG_BLOCK_MISMATCH, asked.wrapping_sub(got).wrapping_mul(r32(unit + U_BLOCK)), 0, 0);
}

/// Print "NOTICE: SCSI tape #adapter,target " and `fmt`. Stock passes the second print the address
/// of the argument words, so the numbers it shows are that address and stack leftovers.
pub fn notice(unit: u32, fmt: &'static [u8], a2: u32, a3: u32, a4: u32) {
    let id = r32(r32(unit + U_REQUEST) + R_ID);
    print_words(const_addr(NOTICE_PREFIX), &[(id >> 9) & 0xff, id & 7, 0, 0]);
    let words = [a2, a3, a4];
    print_words(const_addr(fmt), &[address_of(&words), 0, 0, 0]);
}

enum Prepared {
    /// Go on to run the command.
    Run,
    /// Skip the command: the transfer is accounted for.
    Skip,
    /// The request failed with its status set.
    Failed,
    /// The request failed; give it status EINVAL if it has none.
    FailedInvalid,
}

/// Check a fixed-block request against the drive's block limits, cutting it to the largest
/// block (the rest goes to `tail`) when it may be short. False is stock's "invalid" exit.
fn check_fixed(req: u32, unit: u32, tail: &mut u32) -> bool {
    let len = r32(req + R_LENGTH);
    let min = r32(unit + U_BLOCK_MIN);
    if len < min {
        return false;
    }
    if min != 0 && r32(unit + U_BLOCK_MAX) == min && rem(len, min) != 0 {
        return false;
    }
    let max = r32(unit + U_BLOCK_MAX);
    if max < len {
        if r32(req + R_FLAGS) & RF_READ == 0 {
            return false;
        }
        *tail = len - max;
        w32(req + R_LENGTH, max);
    }
    true
}

/// What a transfer checks before its command: unit ready, length and block size, read and write
/// not mixed, compression mode matching.
fn prepare_transfer(req: u32, unit: u32, id: u32, raw_id: u32, tail: &mut u32) -> Prepared {
    if scsi_tape_fn_039020(unit) == 0 {
        w8(req + R_STATUS, ERR_IO);
        return Prepared::Failed;
    }
    let st = state(unit);
    if st & ST_ONLINE == 0 {
        w8(req + R_STATUS, ERR_IO);
        return Prepared::Failed;
    }
    if st & ST_EOM != 0 || st & 0x4400 == 0x4400 || st & 0x4_0808 == 0x808 {
        w8(req + R_STATUS, ERR_NO_SPACE);
        return Prepared::Failed;
    }
    let block = r32(unit + U_BLOCK);
    if block == 0 {
        notice(unit, MSG_BLOCK_ZERO, 0, 0, 0);
        return Prepared::FailedInvalid;
    }
    let fixed = id & 0x40 != 0 && r32(unit + U_DRIVE_FLAGS) & DF_FIXED_BLOCKS != 0;
    if fixed {
        if !check_fixed(req, unit, tail) {
            return Prepared::FailedInvalid;
        }
    } else if rem(r32(req + R_LENGTH), block) != 0 {
        return Prepared::FailedInvalid;
    }
    if r32(req + R_FLAGS) & RF_READ != 0 {
        if st & 0x10_0800 == ST_WRITING {
            w8(req + R_STATUS, ERR_INVALID);
            return Prepared::Failed;
        }
        if st & ST_LEFTOVER != 0 {
            w32(req + R_RESIDUAL, r32(req + R_LENGTH));
            state_and(unit, !ST_LEFTOVER);
            return Prepared::Skip;
        }
        set_state(unit, st | ST_READING);
    } else {
        if st & 0x10_0400 == ST_READING {
            w8(req + R_STATUS, ERR_INVALID);
            return Prepared::Failed;
        }
        if st & ST_WRITE_PROTECT != 0 {
            w8(req + R_STATUS, ERR_READ_ONLY);
            return Prepared::Failed;
        }
        if st & ST_MEDIA_A != 0 {
            w8(req + R_STATUS, ERR_INVALID);
            return Prepared::Failed;
        }
        set_state(unit, st | ST_WRITING);
    }
    let id = r32(req + R_ID);
    if id & 0x40 != 0 && r32(unit + U_DRIVE_FLAGS) & DF_FIXED_BLOCKS != 0 {
        if !check_fixed(req, unit, tail) {
            return Prepared::FailedInvalid;
        }
    } else {
        let block = r32(unit + U_BLOCK);
        if rem(r32(req + R_LENGTH), block) != 0 {
            if r32(req + R_FLAGS) & RF_READ != 0 {
                return Prepared::FailedInvalid;
            }
            if state(unit) & ST_BOM != 0 && block == r32(unit + U_BLOCK_LAST) {
                scsi_tape_fn_038cc0(unit, raw_id);
                w8(req + R_STATUS, 0);
            }
            let last = r32(unit + U_BLOCK_LAST);
            if last == 0 || rem(r32(req + R_LENGTH), last) != 0 {
                return Prepared::FailedInvalid;
            }
        }
    }
    if id & 0x20 != 0 && state(unit) & ST_PENDING_MODE == 0 && r32(req + R_FLAGS) & RF_READ == 0 {
        cache_flush(r32(req + R_BUFFER), r32(req + R_LENGTH));
    }
    let st = state(unit);
    let modes = st & 0x30_0000;
    if modes != 0 && modes != 0x30_0000 {
        if st & ST_READING != 0 {
            let what = if st & ST_COMPRESS_WANT != 0 { MSG_TAPE_MODE } else { MSG_MEDIA };
            notice(unit, MSG_INCOMPATIBLE, const_addr(what), 0, 0);
            w8(req + R_STATUS, ERR_INVALID);
            return Prepared::Failed;
        }
        if st & ST_COMPRESS_WANT != 0 {
            set_state(unit, st | ST_COMPRESS);
        } else {
            set_state(unit, st & !ST_COMPRESS);
        }
        scsi_tape_fn_037034(unit, Command::ModeSelect, 0, r32(unit + U_TIMEOUT_SHORT), 0);
        w32(req + R_FLAGS, r32(req + R_FLAGS) & !RF_FAILED);
        w8(req + R_STATUS, 0);
    }
    Prepared::Run
}

/// One read or write request: check, run (twice after a short read that left buffered data),
/// move the position on and tell the SCSI layer. The request's status says how it went.
pub fn scsi_tape_fn_03699c(req: u32) {
    let raw_id = r32(req + R_ID);
    let adapter = (raw_id >> 9) & 0xff;
    let mut tail = 0u32;
    let mut second = false;
    let id = scsi_tape_fn_038c78(raw_id);
    w32(req + R_ID, id);
    let unit = unit_at(adapter, id & 7);
    let mut run = false;
    if r32(req + R_LENGTH) != 0 {
        match prepare_transfer(req, unit, id, raw_id, &mut tail) {
            Prepared::Run => run = true,
            Prepared::Skip => {}
            Prepared::Failed => return fail_transfer(req),
            Prepared::FailedInvalid => {
                if r8(req + R_STATUS) == 0 {
                    w8(req + R_STATUS, ERR_INVALID);
                }
                return fail_transfer(req);
            }
        }
    }
    loop {
        if run {
            w32(r32(unit + U_SUB) + S_REQUEST, req);
            let len = r32(req + R_LENGTH);
            let by_rate = div(len, r32(unit + U_RATE));
            let timeout = by_rate.max(r32(unit + U_TIMEOUT_SHORT));
            scsi_tape_fn_037034(unit, Command::ReadWrite, len, timeout, 0);
        }
        w32(req + R_RESIDUAL, r32(req + R_RESIDUAL).wrapping_add(tail));
        if !second
            && r8(req + R_STATUS) == 0
            && r32(req + R_RESIDUAL) == r32(req + R_LENGTH)
            && state(unit) & 0xa400 == 0x8400
        {
            second = true;
            run = true;
            continue;
        }
        break;
    }
    if r8(req + R_STATUS) == 0 && r32(req + R_RESIDUAL) != r32(req + R_LENGTH) {
        state_or(unit, ST_SHORT_TRANSFER);
        if r32(req + R_RESIDUAL) != 0
            && (r32(req + R_ID) & 0x40 == 0 || r32(unit + U_DRIVE_FLAGS) & DF_FIXED_BLOCKS == 0)
            && state(unit) & ST_FILEMARK != 0
        {
            state_or(unit, ST_LEFTOVER);
        }
    }
    request_done(req);
    if r32(req + R_ID) & 0x20 != 0 && state(unit) & ST_PENDING_MODE == 0 {
        cache_flush(r32(req + R_BUFFER), r32(req + R_LENGTH));
    }
    let moved = r32(req + R_LENGTH).wrapping_sub(r32(req + R_RESIDUAL));
    let mut position = (*POSITION.get()).wrapping_add(div(moved, r32(unit + U_BLOCK)));
    let last = r32(unit + U_BLOCK_LAST);
    if last != 0 && rem(moved, last) != 0 {
        position = position.wrapping_add(1);
    }
    *POSITION.get() = position;
}

fn fail_transfer(req: u32) {
    w32(req + R_FLAGS, r32(req + R_FLAGS) | RF_FAILED);
    request_done(req);
}

/// Settle a check condition: request sense, the style decoder, then the sense key. 0 to go on,
/// 1 or 6 to retry the command, -1 when the request failed.
pub fn scsi_tape_fn_0384b4(unit: u32) -> u32 {
    let command = r8(unit + U_COMMAND_SAVED);
    let req = r32(r32(unit + U_SUB) + S_REQUEST);
    let lun_bits = r8(unit + U_CDB_FLAGS) & 0x1f;
    // The count of the failed command: its three count bytes, sign-extended.
    let count = (if r8(unit + U_CDB + 2) & 0x80 != 0 { 0xff00_0000 } else { 0 })
        | (r8(unit + U_CDB + 2) << 16)
        | (r8(unit + U_CDB + 3) << 8)
        | r8(unit + U_CDB + 4);
    let sense = unit + U_SENSE;
    let got = scsi_tape_fn_037c08(unit);
    if got == INVALID || (r8(sense) >> 4) & 7 != 7 {
        return fail_request_tail(req);
    }
    let valid = r8(sense) >> 7 != 0;
    let information = if valid {
        (r8(sense + 3) << 24)
            .wrapping_add(r8(sense + 6))
            .wrapping_add(r8(sense + 4) << 16)
            .wrapping_add(r8(sense + 5) << 8)
    } else {
        0
    };
    if state(unit) & ST_PENDING_MODE != 0 {
        w32(r32(unit + U_BUFFER), information);
    }
    let mut expected = 0u32;
    if information != 0 {
        let id = r32(req + R_ID);
        if id & 0x40 == 0 || r32(unit + U_DRIVE_FLAGS) & DF_FIXED_BLOCKS == 0 {
            let size = match r32(unit + U_BLOCK_LAST) {
                0 => r32(unit + U_BLOCK),
                n => n,
            };
            expected = size.wrapping_mul(information);
        } else {
            expected = information;
        }
    }
    scsi_tape_fn_037da8(unit);
    let b2 = r8(sense + 2);
    let key = b2 & 0xf;
    if b2 & 0x40 != 0 || (r8(unit + U_KIND) == 1 && key == 0xd) {
        state_or(unit, ST_EOM_WARNING);
    }
    if r8(sense + 2) >> 7 != 0 {
        state_or(unit, ST_FILEMARK);
    }
    if matches!(command, 8 | 0xa) && (r32(req + R_LENGTH) as i32) < (expected as i32) {
        return fail_request_tail(req);
    }
    let eom = r8(sense + 2) & 0x40 != 0;
    let ili = r8(sense + 2) & 0x20 != 0;
    let filemark = r8(sense + 2) >> 7 != 0;
    let flags = |bits: u32, keep: u32| set_state(unit, (state(unit) & keep) | bits);
    match key {
        5 => {
            if r8(unit + U_KIND) == 2 && command == 0xa && r8(sense + 0xe) >> 4 == 0x10 {
                state_or(unit, ST_MEDIA_A);
                w8(req + R_STATUS, ERR_INVALID);
            }
            if state(unit) & ST_OPEN == 0 {
                w8(req + R_STATUS, ERR_NO_DEVICE);
            }
            fail_request_tail(req)
        }
        4 => {
            notice(unit, MSG_HARDWARE, 0, 0, 0);
            fail_request_tail(req)
        }
        11 => {
            notice(unit, MSG_ABORTED, 0, 0, 0);
            fail_request_tail(req)
        }
        3 => {
            notice(unit, MSG_UNRECOVERABLE, 0, 0, 0);
            fail_request_tail(req)
        }
        1 => {
            w32(unit + U_RECOVERED, r32(unit + U_RECOVERED).wrapping_add(1));
            if r8(sense) & 1 != 0 { key } else { finish(req) }
        }
        7 => {
            if matches!(r8(unit + U_KIND), 6 | 3 | 2) {
                if state(unit) & 0x84 == 0 {
                    with_stack_words::<{ (REQUEST_SIZE / 4) as usize }, _>(|saved| {
                        memmove(req, saved, REQUEST_SIZE);
                        scsi_tape_fn_037034(unit, Command::ModeSense, 0x1c, r32(unit + U_TIMEOUT_SHORT), 0);
                        if r8(r32(unit + U_REQUEST) + R_STATUS) == 0 && state(unit) & ST_WRITE_PROTECT == 0 {
                            state_or(unit, ST_MEDIA_A);
                        }
                        memmove(saved, req, REQUEST_SIZE);
                    });
                }
                if state(unit) & ST_WRITE_PROTECT == 0 {
                    state_or(unit, ST_MEDIA_A);
                }
                w8(req + R_STATUS, if state(unit) & ST_MEDIA_A != 0 { ERR_INVALID } else { ERR_READ_ONLY });
            } else {
                w8(req + R_STATUS, ERR_READ_ONLY);
            }
            finish(req)
        }
        2 => {
            flags(0, 0xfc94_3e10);
            w8(req + R_STATUS, ERR_AGAIN);
            finish(req)
        }
        6 => {
            flags(ST_UNIT_ATTENTION, 0xfc94_3e10);
            if matches!(command, 0x11 | 0xa | 8 | 0x10) {
                w8(req + R_STATUS, ERR_IO);
                fail_request_tail(req)
            } else {
                6
            }
        }
        8 => {
            if state(unit) & ST_FILEMARK == 0 {
                if (count as i32) < 0 {
                    flags(2, 0xfcf6_1ff4);
                } else {
                    state_or(unit, ST_EOD);
                }
            }
            if command == 0x11 && lun_bits == 3 && state(unit) & ST_EOD != 0 {
                return finish(req);
            }
            if expected == 0 {
                return finish(req);
            }
            if command == 8 {
                if r32(req + R_LENGTH) >= expected && scsi_tape_fn_038478(unit) != 0 {
                    w32(req + R_RESIDUAL, expected);
                    return finish(req);
                }
            }
            w8(req + R_STATUS, ERR_NO_SPACE);
            fail_request_tail(req)
        }
        13 => {
            if !eom && r8(unit + U_KIND) != 1 {
                return finish(req);
            }
            if (count as i32) < 0 {
                flags(2, 0xfcf6_1ff4);
            } else if matches!(r8(unit + U_SENSE_STYLE), 1 | 3 | 5 | 6) {
                state_or(unit, 1);
            }
            if expected == 0 {
                if r8(sense) & 1 == 0 {
                    return finish(req);
                }
                w8(req + R_STATUS, ERR_NO_SPACE);
                return fail_request_tail(req);
            }
            if command == 0xa && r32(req + R_LENGTH) >= expected && scsi_tape_fn_038478(unit) != 0 {
                w32(req + R_RESIDUAL, expected);
                return finish(req);
            }
            w8(req + R_STATUS, ERR_NO_SPACE);
            fail_request_tail(req)
        }
        0 => {
            if eom {
                if (count as i32) < 0 {
                    flags(2, 0xfcf6_1ff4);
                } else if command == 0x11 && lun_bits == 3 && state(unit) & ST_EOD != 0 {
                    return finish(req);
                }
                if expected == 0 {
                    if r8(sense) & 1 == 0 {
                        return finish(req);
                    }
                    w8(req + R_STATUS, ERR_NO_SPACE);
                    return fail_request_tail(req);
                }
                if (command == 0xa || command == 8) && r32(req + R_LENGTH) >= expected && scsi_tape_fn_038478(unit) != 0 {
                    w32(req + R_RESIDUAL, expected);
                    return finish(req);
                }
                w8(req + R_STATUS, ERR_NO_SPACE);
                fail_request_tail(req)
            } else if filemark {
                w32(req + R_RESIDUAL, expected);
                finish(req)
            } else if !ili {
                notice(unit, MSG_UNKNOWN_CAUSE, 0, 0, 0);
                finish(req)
            } else if r8(sense) & 0x80 == 0 {
                scsi_tape_fn_039150(unit, count);
                finish(req)
            } else if (expected as i32) >= 0 {
                w32(req + R_RESIDUAL, expected);
                finish(req)
            } else {
                w8(req + R_STATUS, ERR_NO_MEMORY);
                scsi_tape_fn_0391a8(unit, count, expected);
                fail_request_tail(req)
            }
        }
        9 => fail_request_tail(req),
        _ => {
            notice(unit, MSG_UNEXPECTED_KEY, const_addr(SENSE_KEY_NAMES[key as usize]), key, 0);
            fail_request_tail(req)
        }
    }
}

/// The end of a sense decode that leaves the request's status as it is: -1 when it has one.
fn finish(req: u32) -> u32 {
    if r8(req + R_STATUS) != 0 { INVALID } else { 0 }
}

/// The failure tail: mark the request failed, EIO when it has no status.
fn fail_request_tail(req: u32) -> u32 {
    fail_request(req);
    INVALID
}

#[cfg(test)]
mod tests;
