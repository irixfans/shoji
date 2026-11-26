//! The `dksc` driver, the ARCS driver for `scsi(..)disk(..)`: one routine called with the node and an
//! open file's entry. It opens a disk (making its unit, probing it, reading its volume header),
//! transfers blocks through the unit's queue, answers device controls and frees the unit on the last close.
//! The routines at 0x8102714c, 0x81027154 and 0x81027280 are the ARP cache's, kept here under their names.

use crate::arcs_io::{E_BLOCK, E_BUFFER, E_COUNT, E_ERROR, E_KEY, E_MODE, E_PARTITION, E_UNIT, EINVAL, EIO, ENODEV, ENXIO};
use crate::print_lock::{empty_lock_release, lock_stub_b, lock_stub_c, lock_stub_d};
use crate::rt::Global;
use crate::scsi_command_layer::*;
use crate::scsi_command_layer_regs::*;
use crate::scsi_ext::*;
use crate::scsi_glue::{
    scsi_glue_fn_022a74, scsi_glue_fn_022a98, scsi_glue_fn_022abc, scsi_glue_fn_022b00, scsi_glue_fn_022b5c, DISK_ERROR,
};

/// The word the PCI bridge set-up stores its SCSI controller limit in (stock reads and writes one word).
pub use crate::pci::SCSI_CONTROLLER_LIMIT as CONTROLLER_COUNT;
/// Set once the lock table has been initialised.
pub static LOCKS_READY: Global<u32> = Global::new(0);
/// Which entry of a full address-resolution bucket goes next.
pub static ARP_NEXT: Global<u32> = Global::new(0);

pub const STATE_WORDS: usize = (STATE_SIZE / 4) as usize;
/// The unit table (controller, target), the lock table, the unit-attention flags and the request
/// block `dkscstrategy` hands to the queue.
#[unsafe(link_section = ".bss.late")]
pub static STATE: Global<[u32; STATE_WORDS]> = Global::new([0; STATE_WORDS]);
pub const ARP_CACHE_WORDS: usize = ARP_CACHE_SIZE as usize / 4;
/// The address-resolution cache: 19 buckets of five 12-byte entries.
#[unsafe(link_section = ".bss.late")]
pub static ARP_CACHE: Global<[u32; ARP_CACHE_WORDS]> = Global::new([0; ARP_CACHE_WORDS]);

/// The unit-attention flags, one byte per controller and target.
pub fn media_flags() -> u32 {
    state_addr() + STATE_MEDIA
}

pub(crate) fn unit_slot(controller: u32, target: u32) -> u32 {
    state_addr() + STATE_UNITS + (controller << 6) + (target << 2)
}

fn lock_addr(controller: u32, target: u32) -> u32 {
    state_addr() + STATE_LOCKS + (controller << 7) + (target << 3)
}

fn request_block() -> u32 {
    state_addr() + STATE_REQUEST
}

// 0x81050210
static MSG_STRATEGY: &[u8] = b"dkscstrategy: func 0x%x address 0x%x count 0x%x blk 0x%x\n\0";
// 0x8105024c
static MSG_EMPTY: &[u8] = b"\0";
// 0x81050250
static MSG_STRATEGY_DONE: &[u8] = b"dkscstrategy: return code 0x%x\n\0";
// 0x8105027c
static MSG_BAD_HEADER: &[u8] = b"volume header not valid\n\0";
// 0x81050298
static MSG_BAD_PARTITION: &[u8] = b"invalid partition\n\0";

// ARCS error codes the ARCS I/O entries do not name.
const EAGAIN: u32 = 3;
const EBUSY: u32 = 5;
const EFAULT: u32 = 6;
const ENOMEM: u32 = 16;

/// Look an address up in the address-resolution cache; claim an entry for it when it has none,
/// taking the next one of a full bucket in turn.
pub fn disk_dksc_fn_027154(key: u32) -> u32 {
    let address = r32(key);
    let bucket = (((address >> 16) ^ address) & 0x7fff) % 19;
    let base = arp_cache_addr() + bucket * 5 * 12;
    let mut entry = base;
    let mut seen = 0;
    loop {
        let used = r8(entry + 0xa);
        seen += 1;
        if used == 0 {
            break;
        }
        entry += 12;
        if seen == 5 {
            let next = *ARP_NEXT.get();
            entry = base + next * 12;
            *ARP_NEXT.get() = (next + 1) % 5;
            disk_dksc_fn_02714c(entry);
            break;
        }
    }
    w8(entry + 0xa, 1);
    w32(entry, r32(key));
    entry
}

/// Clear the address of a cache entry.
pub fn disk_dksc_fn_02714c(entry: u32) {
    w32(entry, 0);
}

/// Answers 1; a table of routines in the data names it.
pub extern "C" fn unlisted_return_stub_027280() -> u32 {
    1
}

/// Wait `ms` milliseconds and call `routine(first, second)`.
pub fn disk_dksc_fn_027288(routine: extern "C" fn(u32, u32) -> u32, first: u32, ms: u32, second: u32) {
    delay_ms(ms);
    routine(first, second);
}

/// The driver: what the entry's first word asks for. Open and close answer the new error code,
/// read and write the transfer's, and operations the disk does not have set error 7.
pub extern "C" fn disk_dksc_fn_0272c8(_node: u32, entry: u32) -> u32 {
    match r32(entry) {
        0 => 0,
        1 => disk_dksc_fn_0273a4(entry),
        2 => disk_dksc_fn_027404(entry),
        3 => dkscstrategy(entry, 1),
        4 => dkscstrategy(entry, 2),
        6 => disk_dksc_fn_0275c8(entry),
        0x10 => disk_dksc_fn_027578(entry),
        _ => {
            w32(entry + E_ERROR, EINVAL);
            EINVAL
        }
    }
}

/// The device number of an open entry: partition, the key's low four bits (target) and the unit
/// (controller) number.
pub fn disk_dksc_fn_027380(entry: u32) -> u32 {
    r32(entry + E_PARTITION) | (r32(entry + E_KEY) & 0xf) << 5 | r32(entry + E_UNIT) << 9
}

/// Open: bring the unit up; the error, with a busy unit reported as 13.
pub fn disk_dksc_fn_0273a4(entry: u32) -> u32 {
    *DISK_ERROR.get() = 0;
    disk_dksc_fn_0278fc(disk_dksc_fn_027380(entry), r32(entry + E_MODE), 4);
    let mut error = *DISK_ERROR.get();
    w32(entry + E_ERROR, error);
    if error == EBUSY {
        error = ENODEV;
        w32(entry + E_ERROR, error);
    }
    error
}

/// Close.
pub fn disk_dksc_fn_027404(entry: u32) -> u32 {
    *DISK_ERROR.get() = 0;
    disk_dksc_fn_027cb0(disk_dksc_fn_027380(entry), r32(entry + E_MODE), 4);
    let error = *DISK_ERROR.get();
    w32(entry + E_ERROR, error);
    error
}

/// Read (`func` 1) or write: hand the transfer to the queue and wait for it. The count the entry
/// is left with is what was not transferred.
pub fn dkscstrategy(entry: u32, func: u32) -> u32 {
    if debug_enabled() {
        printf4(MSG_STRATEGY, func, r32(entry + E_BUFFER), r32(entry + E_COUNT), r32(entry + E_BLOCK));
    }
    let request = request_block();
    w32(request + R_DEVICE, disk_dksc_fn_027380(entry));
    w32(request + R_FLAGS, if func == 1 { 9 } else { 8 });
    w32(request + R_COUNT, r32(entry + E_COUNT));
    w32(request + R_BUFFER, r32(entry + E_BUFFER));
    printf0(MSG_EMPTY);
    w32(request + R_BLOCK, r32(entry + E_BLOCK));
    w8(request + R_STATUS, 0);
    *DISK_ERROR.get() = 0;
    disk_dksc_fn_0283ac(request);
    let error = *DISK_ERROR.get();
    w32(entry + E_ERROR, error);
    let result = if error != 0 {
        error
    } else {
        w32(entry + E_COUNT, r32(entry + E_COUNT).wrapping_sub(r32(request + R_RESIDUAL)));
        0
    };
    if debug_enabled() {
        printf1(MSG_STRATEGY_DONE, result);
    }
    result
}

/// Device control: the command is the entry's buffer word, its argument the count word.
pub fn disk_dksc_fn_027578(entry: u32) -> u32 {
    *DISK_ERROR.get() = 0;
    let device = disk_dksc_fn_027380(entry);
    disk_dksc_fn_027de4(device, r32(entry + E_BUFFER), r32(entry + E_COUNT), 0);
    let error = *DISK_ERROR.get();
    w32(entry + E_ERROR, error);
    error
}

/// Read status: the bytes left in the partition from the entry's block. None left sets error 3
/// (and answers it); the count word is set either way.
pub fn disk_dksc_fn_0275c8(entry: u32) -> u32 {
    let device = disk_dksc_fn_027380(entry);
    let unit = r32(unit_slot((device >> 9) & 0xff, (device >> 5) & 0xf));
    let partition = unit + U_PARTITIONS + (device & 0xf) * PARTITION_SIZE;
    let left = r32(partition).wrapping_sub(r32(entry + E_BLOCK)).wrapping_mul(r32(unit + U_BLOCK_SIZE));
    w32(entry + E_COUNT, left);
    if left == 0 {
        w32(entry + E_ERROR, EAGAIN);
        EAGAIN
    } else {
        0
    }
}

/// Ask the Adaptec driver to do its per-unit work (stock does so for every kind of disk but a CD-ROM).
pub fn disk_dksc_fn_027664(unit: u32, flag: u32) {
    let sub = r32(unit + U_SUBCHANNEL);
    if sub == 0 {
        return;
    }
    if r8(r32(unit + U_INQUIRY)) & 0x3f == 5 {
        return;
    }
    scsi_command_layer_fn_029414(unit);
    adaptec_019914(sub, flag);
    scsi_command_layer_fn_0294c4(unit);
}

/// Make the lock table, once: stock names each lock ("dko") and initialises it, which does nothing here.
/// Its loop over luns runs once: the counter it tests is never 0 after the first step.
pub fn disk_dksc_fn_0276c8() {
    if *LOCKS_READY.get() != 0 {
        return;
    }
    *LOCKS_READY.get() += 1;
    let controllers = *CONTROLLER_COUNT.get() as i32;
    for controller in 0..controllers.max(0) as u32 {
        for target in 0..0x10 {
            empty_lock_release(scratch() + SCRATCH_NAME);
            empty_lock_release(lock_addr(controller, target));
        }
    }
}

/// A new unit: its record with the three buffers it needs (sense, device type byte, capacity).
pub fn disk_dksc_fn_0277ec() -> u32 {
    let unit = calloc(UNIT_SIZE, 1);
    w32(unit + U_SENSE, malloc_aligned_dma(0x18));
    w32(unit + U_INQUIRY, malloc_aligned_dma(1));
    w32(unit + U_CAPACITY, malloc_aligned_dma(0x20));
    unit
}

/// Free a unit's buffers and the unit.
pub fn disk_dksc_fn_027840(unit: u32) {
    free_dma(r32(unit + U_SENSE));
    free_dma(r32(unit + U_INQUIRY));
    free_dma(r32(unit + U_CAPACITY));
    scsi_glue_fn_022b5c(unit);
}

/// Take a unit out of the table, give its sub-channel back and free it.
pub fn disk_dksc_fn_027884(unit: u32) {
    let sub = r32(unit + U_SUBCHANNEL);
    if sub != 0 {
        let slot = state_addr() + STATE_UNITS + (r8(sub + S_CONTROLLER) << 6) + (r8(sub + S_TARGET) << 2) + (r8(sub + S_LUN) << 2);
        w32(slot, 0);
        free_subchannel(sub);
    }
    lock_stub_c(unit + U_LOCK_HANDLE);
    empty_lock_release(unit + U_LOCK);
    disk_dksc_fn_027840(unit);
}

/// Open device `device` for `kind` (4 is a file open): find or make its unit, probe the disk,
/// read the volume header, and record the open. Sets the shared error word.
pub fn disk_dksc_fn_0278fc(device: u32, _mode: u32, kind: u32) {
    let controller = (device >> 9) & 0xff;
    let target = (device >> 5) & 0xf;
    if controller >= *CONTROLLER_COUNT.get() {
        *DISK_ERROR.get() = ENXIO;
        return;
    }
    let lock = lock_addr(controller, target);
    empty_lock_release(lock);
    let slot = unit_slot(controller, target);
    let mut unit = r32(slot);
    if unit == 0 {
        unit = disk_dksc_fn_0277ec();
        if unit == 0 {
            *DISK_ERROR.get() = ENOMEM;
        } else {
            probe_new_unit(unit, slot, device, controller, target);
        }
    } else if scsi_command_layer_fn_029550(unit, 1) != 0 {
        *DISK_ERROR.get() = EIO;
    } else if r32(unit + U_HEADER) != 0 && r32(unit + U_PARTITIONS + (device & 0xf) * PARTITION_SIZE) == 0 {
        scsi_command_layer_fn_0297e8(device, static_addr(MSG_BAD_PARTITION), 0, 0);
        *DISK_ERROR.get() = ENXIO;
    }
    if *DISK_ERROR.get() == 0 {
        disk_dksc_fn_027664(unit, 1);
        let masks = unit + U_OPEN_MASKS + kind * 2;
        w16(masks, r16(masks) | 1 << (device & 0xf));
        if kind == 4 {
            let count = unit + U_OPEN_COUNTS + (device & 0xf) * 2;
            w16(count, r16(count) + 1);
        }
    } else if unit != 0 && scsi_command_layer_fn_02989c(unit) != 0 {
        disk_dksc_fn_027664(unit, 0);
        disk_dksc_fn_027884(unit);
    }
    empty_lock_release(lock);
}

/// The first open of a disk: sub-channel, INQUIRY, wait for ready, block size and the volume header.
fn probe_new_unit(unit: u32, slot: u32, device: u32, controller: u32, target: u32) {
    let name = empty_lock_release(scratch() + SCRATCH_NAME);
    lock_stub_b(unit + U_LOCK_HANDLE, name);
    let sub = alloc_subchannel(controller, target, 0);
    if sub == 0 {
        *DISK_ERROR.get() = EBUSY;
        return;
    }
    w32(unit + U_SUBCHANNEL, sub);
    w32(slot, unit);
    w32(sub + S_UNIT, unit);
    w32(unit + U_DEVICE, device);
    empty_lock_release(scratch() + SCRATCH_NAME);
    empty_lock_release(unit + U_LOCK);
    if scsi_command_layer_fn_028d58(unit, static_addr(&CDB_INQUIRY), 6, 6000, r32(unit + U_INQUIRY), 1, 1) != 0 {
        *DISK_ERROR.get() = EIO;
        return;
    }
    let kind = r8(r32(unit + U_INQUIRY)) & 0x3f;
    if kind != 0 && kind != 4 && kind != 5 && kind != 7 {
        *DISK_ERROR.get() = ENODEV;
        return;
    }
    let ready = scsi_command_layer_fn_029550(unit, 0) & 0xff;
    if ready == 0xff {
        *DISK_ERROR.get() = EIO;
        return;
    }
    if ready != 0 {
        *DISK_ERROR.get() = ENXIO;
        return;
    }
    scsi_command_layer_fn_0299b0(unit);
    let sector = malloc_aligned_dma(r32(unit + U_BLOCK_SIZE));
    if scsi_command_layer_fn_028c0c(unit, sector, 0, 1, static_addr(&CDB_READ10)) != 0 {
        if volume_header_valid(sector) != 0 {
            memmove(sector, unit + U_HEADER, 0x200);
        } else {
            scsi_command_layer_fn_0297e8(device, static_addr(MSG_BAD_HEADER), 0, 0);
            w32(unit + U_HEADER, 0);
        }
    }
    free_dma(sector);
    w8(unit + U_MODE_BYTE, 0x11);
}

/// Close one open of device `device`; the last close of a disk frees its unit.
pub fn disk_dksc_fn_027cb0(device: u32, _mode: u32, kind: u32) {
    let controller = (device >> 9) & 0xff;
    let target = (device >> 5) & 0xf;
    let unit = r32(unit_slot(controller, target));
    if unit == 0 {
        *DISK_ERROR.get() = ENXIO;
        return;
    }
    let lock = lock_addr(controller, target);
    empty_lock_release(lock);
    let bit = 1 << (device & 0xf);
    let masks = unit + U_OPEN_MASKS + kind * 2;
    let count = unit + U_OPEN_COUNTS + (device & 0xf) * 2;
    if kind == 4 && r16(count) != 0 {
        w16(count, r16(count) - 1);
        if r16(count) == 0 {
            w16(masks, r16(masks) & !bit);
        }
    } else {
        w16(masks, r16(masks) & !bit);
    }
    if scsi_command_layer_fn_02989c(unit) != 0 {
        disk_dksc_fn_027664(unit, 0);
        disk_dksc_fn_027884(unit);
    }
    empty_lock_release(lock);
}

/// Device controls: the volume header, pass-through SCSI commands, block size and mode byte. Sets the
/// error word: 6 failed copy (stock's copies cannot fail), 7 bad command or argument, 8 command failed.
pub fn disk_dksc_fn_027de4(device: u32, command: u32, arg: u32, _unused: u32) {
    let unit = r32(unit_slot((device >> 9) & 0xff, (device >> 5) & 0xf));
    let mut buffer = 0;
    match command.wrapping_sub(0x6407) {
        0 | 4 => buffer = malloc_aligned_dma(0x1000),
        3 => {
            if lock_stub_d() == 0 {
                return;
            }
        }
        5 | 8 => {
            if lock_stub_d() == 0 {
                return;
            }
            buffer = malloc_aligned_dma(0x1000);
        }
        _ => {}
    }
    ioctl_command(unit, command, arg, buffer);
    if buffer != 0 {
        free_dma(buffer);
    }
}

fn ioctl_command(unit: u32, command: u32, arg: u32, buffer: u32) {
    let user = scratch() + SCRATCH_IOCTL;
    let cdb = user + 0x10;
    let result = user + 0x20;
    let fail = |code: u32| *DISK_ERROR.get() = code;
    let copy_failed = |bad: u32| if bad != 0 { fail(EFAULT) };
    let run = |template: &'static [u8], len: u32, timeout: u32, data: u32, count: u32, direction: u32| {
        scsi_command_layer_fn_028d58(unit, static_addr(template), len, timeout, data, count, direction)
    };
    match command.wrapping_sub(0x6406) {
        0 => copy_failed(scsi_glue_fn_022a98(unit, arg, 0x200)),
        1 => {
            if scsi_glue_fn_022a74(arg, buffer, 0x200) != 0 {
                fail(EFAULT);
            } else if volume_header_valid(buffer) != 0 {
                memmove(buffer, unit, 0x200);
            } else {
                fail(EINVAL);
            }
        }
        3 => {
            if run(&CDB_SEND_DIAGNOSTIC, 6, 12000, 0, 0, 0) != 0 {
                fail(EIO);
            }
        }
        4 => {
            if run(&CDB_FORMAT, 6, 1_440_000, 0, 0, 0) != 0 {
                fail(EIO);
            }
        }
        5 => {
            if scsi_glue_fn_022a74(arg, user, 12) != 0 {
                fail(EFAULT);
            } else if r32(user + 4) > 0x1000 {
                fail(EINVAL);
            } else {
                let len = r32(user + 4);
                memmove(static_addr(&CDB_MODE_SENSE), cdb, 6);
                w8(cdb + 4, len);
                w8(cdb + 2, r8(user + 8));
                if scsi_command_layer_fn_028d58(unit, cdb, 6, 6000, buffer, len, 1) != 0 {
                    fail(EIO);
                } else {
                    copy_failed(scsi_glue_fn_022a98(buffer, r32(user), len));
                }
            }
        }
        6 => {
            if scsi_glue_fn_022a74(arg, user, 12) != 0 {
                fail(EFAULT);
            } else if r32(user + 4) > 0x1000 {
                fail(EINVAL);
            } else {
                let len = r32(user + 4);
                memmove(static_addr(&CDB_MODE_SELECT), cdb, 6);
                w8(cdb + 4, len);
                w8(cdb + 1, r8(unit + U_MODE_BYTE));
                if scsi_glue_fn_022a74(r32(user), buffer, len) != 0 {
                    fail(EFAULT);
                } else if scsi_command_layer_fn_028d58(unit, cdb, 6, 6000, buffer, len, 0) != 0 {
                    fail(EIO);
                } else {
                    let ready = run(&CDB_TEST_UNIT_READY, 6, 6000, 0, 0, 1);
                    scsi_command_layer_fn_0299b0(unit);
                    if ready != 0 && ready != RESULT_RETRY {
                        fail(EIO);
                    }
                }
            }
        }
        7 => {
            let blocks = scsi_command_layer_fn_02992c(unit);
            w32(result, blocks);
            copy_failed(scsi_glue_fn_022a98(result, arg, 4));
        }
        8 => {
            if scsi_glue_fn_022a74(arg, user, 12) != 0 {
                fail(EFAULT);
            } else if r32(user + 4) >= 0x64001 {
                fail(EINVAL);
            } else {
                let len = r32(user + 4);
                let data = malloc_aligned_dma(len);
                memmove(static_addr(&CDB_READ_DEFECT10), cdb, 10);
                w8(cdb + 2, r8(cdb + 2) | r8(user + 8));
                w8(cdb + 7, len >> 8);
                w8(cdb + 8, len);
                if scsi_command_layer_fn_028d58(unit, cdb, 10, 6000, data, len, 1) != 0 {
                    fail(EIO);
                } else {
                    copy_failed(scsi_glue_fn_022a98(data, r32(user), len));
                }
                if data != 0 {
                    free_dma(data);
                }
            }
        }
        9 => {
            memset_zero(buffer, 4);
            w8(buffer + 3, 4);
            w8(buffer + 4, arg >> 24);
            w8(buffer + 5, arg >> 16);
            w8(buffer + 6, arg >> 8);
            w8(buffer + 7, arg);
            if run(&CDB_REASSIGN, 6, 6000, buffer, 8, 0) != 0 {
                fail(EIO);
            }
        }
        18 => {
            let data = malloc_aligned_dma(0x24);
            memset_zero(data, 0x24);
            memmove(static_addr(&CDB_INQUIRY), cdb, 6);
            w8(cdb + 4, 0x24);
            if scsi_command_layer_fn_028d58(unit, cdb, 6, 6000, data, 0x24, 1) != 0 {
                fail(EIO);
            } else {
                copy_failed(scsi_glue_fn_022a98(data + 8, arg, 0x24 - 8));
            }
            if data != 0 {
                free_dma(data);
            }
        }
        20 => {
            let mode = arg & 0xff;
            if mode & 0xe0 != 0 {
                fail(EINVAL);
            }
            w8(unit + U_MODE_BYTE, mode);
        }
        23 => {
            if scsi_glue_fn_022a74(arg, result, 4) != 0 {
                fail(EFAULT);
            } else {
                let old = scsi_command_layer_fn_029b4c(unit, r32(result));
                w32(result, old);
                if old == 0 {
                    fail(EIO);
                } else {
                    scsi_glue_fn_022a98(result, arg, 4);
                }
            }
        }
        _ => fail(EINVAL),
    }
}

/// Start a request on its unit: check it, count it, queue it behind the ones already there and
/// start the first when the unit is idle. A bad request ends at once with its error.
pub fn disk_dksc_fn_0283ac(request: u32) {
    let device = r32(request + R_DEVICE);
    let controller = (device >> 9) & 0xff;
    let target = (device >> 5) & 0xf;
    let unit = r32(unit_slot(controller, target));
    if unit != 0 && r32(unit + U_HEADER) != 0 {
        let count = r32(request + R_COUNT);
        let block_size = r32(unit + U_BLOCK_SIZE);
        if count % block_size == 0 {
            let blocks = count / block_size;
            if blocks == 0 {
                w32(request + R_RESIDUAL, count);
                scsi_glue_fn_022b00(request);
                return;
            }
            let block = r32(request + R_BLOCK);
            let partition = unit + U_PARTITIONS + (device & 0xf) * PARTITION_SIZE;
            if (block as i32) < 0 || (r32(partition) as i32) < block.wrapping_add(blocks) as i32 {
                w8(request + R_STATUS, 0x11);
            } else if r32(request + R_FLAGS) & RF_READ == 0 && r16(unit + U_FLAGS) & U_FLAG_WRITE_PROTECTED != 0 {
                w8(request + R_STATUS, 0x15);
            } else {
                start_transfer(unit, request, partition, controller, target, blocks);
                return;
            }
        }
    }
    w32(request + R_FLAGS, r32(request + R_FLAGS) | RF_ERROR);
    if r8(request + R_STATUS) == 0 {
        w8(request + R_STATUS, 8);
    }
    scsi_glue_fn_022b00(request);
}

fn start_transfer(unit: u32, request: u32, partition: u32, controller: u32, target: u32, blocks: u32) {
    let media = media_flags() + controller * 16 + target;
    if r8(media) != 0 {
        w8(media, 0);
        scsi_command_layer_fn_029704(unit, 1);
    }
    w32(request + R_NEXT, 0);
    w32(request + R_QUEUED_BYTES, 0);
    w32(request + R_ABSOLUTE_BLOCK, r32(request + R_BLOCK).wrapping_add(r32(partition + 4)));
    let saved = crate::print_lock::call_with_lock(r32(unit + U_LOCK_HANDLE), empty_lock_release);
    w32(unit + U_STAT_COMMANDS, r32(unit + U_STAT_COMMANDS) + 1);
    w32(unit + U_STAT_BLOCKS, r32(unit + U_STAT_BLOCKS).wrapping_add(blocks));
    let read = r32(request + R_FLAGS) & RF_READ;
    if read == 0 {
        w32(unit + U_STAT_WRITES, r32(unit + U_STAT_WRITES) + 1);
        w32(unit + U_STAT_WRITE_BLOCKS, r32(unit + U_STAT_WRITE_BLOCKS).wrapping_add(blocks));
    }
    // Which power of two the size reaches, up to 2^7 and over, counted per direction.
    let (mut left, mut size_class) = (blocks as i32, 0);
    loop {
        left = left / 2;
        if left == 0 {
            break;
        }
        size_class += 1;
        if size_class == 7 {
            break;
        }
    }
    let histogram = if read == 0 { U_HISTOGRAM_WRITE } else { U_HISTOGRAM_READ } + size_class * 4;
    w32(unit + histogram, r32(unit + histogram) + 1);
    let queue = unit + U_QUEUE;
    w32(queue + Q_DEPTH, r32(queue + Q_DEPTH) + 1);
    scsi_glue_fn_022abc(queue, request);
    if r8(queue + Q_BUSY) == 0 {
        w8(queue + Q_BUSY, 1);
        w32(queue + Q_QUEUE_TIME, 0);
        w8(unit + U_RETRIES, 0);
        crate::print_lock::unlock_stub(r32(unit + U_LOCK_HANDLE), saved);
        scsi_command_layer_fn_028690(unit, r32(queue + Q_HEAD));
    } else {
        crate::print_lock::unlock_stub(r32(unit + U_LOCK_HANDLE), saved);
    }
}
