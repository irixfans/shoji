//! The ARCS I/O entries of the firmware vector, the table of twenty open files and the device
//! control entry. A file entry is 100 bytes of words. A device has one driver routine, called
//! with the node and the entry; `E_OP` says what to do and the driver answers 0 or sets
//! `E_ERROR`. A filesystem driver is called with the address of the `E_FS_OP` word.

use crate::arcs_path_resolve::{path_name_helper, resolve_path_and_driver};
use crate::config_tree_core::ext::*;
use crate::config_tree_core::{FLAGS, TYPE};
use crate::rt::Global;

// File entry word offsets.
/// What the driver is asked to do: an `OP_*`.
pub const E_OP: u32 = 0x00;
/// The key of the node (or of its multi-function parent's child) and the partition number.
pub const E_KEY: u32 = 0x04;
pub const E_PARTITION: u32 = 0x08;
pub const E_BUFFER: u32 = 0x0c;
pub const E_COUNT: u32 = 0x10;
/// The file position: high and low words, and the block it names in 512-byte blocks.
pub const E_POSITION: u32 = 0x14;
pub const E_POSITION_LOW: u32 = 0x18;
pub const E_BLOCK: u32 = 0x1c;
pub const E_ERROR: u32 = 0x20;
/// The unit number: the key of the parent adapter.
pub const E_UNIT: u32 = 0x24;
pub const E_MODE: u32 = 0x2c;
pub const E_DRIVER: u32 = 0x30;
pub const E_COMPONENT: u32 = 0x34;
/// The operation word a filesystem driver is given the address of (`FS_OP_*`).
pub const E_FS_OP: u32 = 0x38;
pub const E_COMPONENT_COPY: u32 = 0x3c;
pub const E_DRIVER_COPY: u32 = 0x40;
pub const E_SELF: u32 = 0x44;
pub const E_FS_PATH_COPY: u32 = 0x48;
pub const E_FS_DRIVER: u32 = 0x58;
/// The file name after the device, in memory of its own (0 when there is none).
pub const E_FS_PATH: u32 = 0x5c;
/// The entry's number in the file table.
pub const E_SLOT: u32 = 0x60;
pub const FILE_ENTRY_SIZE: u32 = 0x64;
pub const FILE_TABLE_SIZE: usize = 20;

// Driver operations (`E_OP`).
pub const OP_INIT: u32 = 0;
pub const OP_OPEN: u32 = 1;
pub const OP_CLOSE: u32 = 2;
pub const OP_READ: u32 = 3;
pub const OP_WRITE: u32 = 4;
pub const OP_DIRECTORY_ENTRY: u32 = 5;
pub const OP_READ_STATUS: u32 = 6;
/// Run by every wait loop for drivers that asked to be polled.
pub const OP_POLL: u32 = 7;
pub const OP_MOUNT: u32 = 10;
pub const OP_IOCTL: u32 = 0x10;
pub const OP_FILE_INFORMATION: u32 = 0x11;

// Filesystem operations (`E_FS_OP`).
pub const FS_OP_PROBE: u32 = 0;
pub const FS_OP_OPEN: u32 = 1;
pub const FS_OP_CLOSE: u32 = 2;
pub const FS_OP_READ: u32 = 3;
pub const FS_OP_WRITE: u32 = 4;
pub const FS_OP_DIRECTORY_ENTRY: u32 = 5;
pub const FS_OP_READ_STATUS: u32 = 6;
pub const FS_OP_FILE_INFORMATION: u32 = 7;

// Mode bits (`E_MODE`).
pub const MODE_READ: u32 = 0x1;
pub const MODE_WRITE: u32 = 0x2;
/// Set with ioctl 0x6601: reads do not wait for input.
pub const MODE_NO_WAIT: u32 = 0x4;
/// The driver wants `OP_POLL` from the wait loops.
pub const MODE_POLLED: u32 = 0x8;
/// A device with 512-byte blocks.
pub const MODE_BLOCKS: u32 = 0x20;
pub const MODE_OUTPUT_DEVICE: u32 = 0x40;
pub const MODE_TERMINAL: u32 = 0x80;
pub const MODE_CREATE: u32 = 0x100;
pub const MODE_SUPERSEDE: u32 = 0x200;
pub const MODE_DIRECTORY: u32 = 0x400;
pub const MODE_CREATE_OR_DIRECTORY: u32 = 0x700;
/// The path named the console input or output (`console(0)`, `console(1)`).
pub const MODE_CONSOLE_IN: u32 = 0x800;
pub const MODE_CONSOLE_OUT: u32 = 0x1000;

// Node flags the open checks.
const FLAG_FAILED: u32 = 0x01;
const FLAG_CONSOLE: u32 = 0x18;
const FLAG_INPUT: u32 = 0x20;
const FLAG_OUTPUT: u32 = 0x40;

// ARCS error codes.
pub const ESUCCESS: u32 = 0;
pub const EACCES: u32 = 2;
pub const EBADF: u32 = 4;
pub const EINVAL: u32 = 7;
pub const EIO: u32 = 8;
pub const EISDIR: u32 = 9;
pub const EMFILE: u32 = 10;
pub const ENODEV: u32 = 13;
pub const ENOTDIR: u32 = 18;
pub const ENXIO: u32 = 20;

// Device control requests.
const IOCTL_NO_WAIT: u32 = 0x6601;
const IOCTL_IS_DISPLAY: u32 = 0x7409;
const IOCTL_SET_740A: u32 = 0x740a;
const IOCTL_SET_740B: u32 = 0x740b;
const IOCTL_IS_TERMINAL: u32 = 0x740c;

/// Type of the display controller node.
const TYPE_DISPLAY: u32 = 0x15;
/// Component types that count as a terminal: serial, line, display, keyboard, pointer.
const TERMINAL_TYPES: [u32; 5] = [0x13, 0x24, 0x15, 0x22, 0x21];

const IO_BUFFER_SIZE: u32 = 0x400;
// 0x8104afa0, 0x8104c85c
const MSG_NOT_ON_BLOCK: &[u8] = b"offset not on block boundry\n\0";
const MSG_NO_IO_BUFFERS: &[u8] = b"out of io buffers\0";
// 0x8104afc0, 0x8104afc4
const VENDOR_ID: [u8; 4] = *b"SGI\0";
const NAME_EADDR: &[u8] = b"eaddr\0";

/// Block size of the devices that read and write by blocks.
const BLOCK_BYTES: u32 = 0x200;

/// The open files, by number.
pub static FILE_TABLE: Global<[u32; FILE_TABLE_SIZE]> = Global::new([0; FILE_TABLE_SIZE]);
/// Times `idle_poll` has run.
pub static POLL_COUNT: Global<u32> = Global::new(0);
/// What ioctl 0x740a stored and ioctl 0x740b's flag; other code reads them.
pub static IOCTL_740A_VALUE: Global<u32> = Global::new(0);
pub static IOCTL_740B_FLAG: Global<u32> = Global::new(0);
/// The answer to GetTime and to GetSystemId: the two structures programs read.
pub static TIME_INFO: Global<[u32; 4]> = Global::new([0; 4]);
pub static SYSTEM_ID: Global<[u32; 4]> = Global::new([0; 4]);
const SYSTEM_ID_PRODUCT: u32 = 8;

/// The entry for open file `fd`, or 0.
pub fn get_file_entry(fd: u32) -> u32 {
    FILE_TABLE.get().get(fd as usize).copied().unwrap_or(0)
}

/// Make the file table empty.
pub fn clear_file_table() {
    *FILE_TABLE.get() = [0; FILE_TABLE_SIZE];
}

/// A zeroed entry in the first free slot, with the slot number in it; 0 when the table is full
/// or out of memory.
pub fn alloc_file_entry() -> u32 {
    let Some(slot) = FILE_TABLE.get().iter().position(|e| *e == 0) else {
        return 0;
    };
    let entry = malloc(FILE_ENTRY_SIZE);
    FILE_TABLE.get()[slot] = entry;
    if entry == 0 {
        return 0;
    }
    memset_zero(entry, FILE_ENTRY_SIZE);
    w32(entry + E_SLOT, slot as u32);
    entry
}

/// Free an entry, its file name and its table slot.
pub fn free_file_entry(entry: u32) {
    let name = r32(entry + E_FS_PATH);
    if name != 0 {
        free(name);
    }
    FILE_TABLE.get()[r32(entry + E_SLOT) as usize] = 0;
    free(entry);
}

/// Allocate a 1 KiB buffer for device transfers, stopping with a message when there is none.
pub fn alloc_io_buffers() -> u32 {
    let buffer = malloc_aligned_dma(IO_BUFFER_SIZE);
    if buffer == 0 {
        panic(MSG_NO_IO_BUFFERS);
    }
    buffer
}

pub fn free_io_buffer(buffer: u32) {
    free_dma(buffer);
}

/// Whether the file is on a device that behaves as a terminal: serial, line, display, keyboard
/// or pointer.
pub fn fd_is_terminal(fd: u32) -> u32 {
    let entry = get_file_entry(fd);
    if entry == 0 {
        return 0;
    }
    u32::from(TERMINAL_TYPES.contains(&r32(r32(entry + E_COMPONENT) + TYPE)))
}

/// Run by every wait loop: count the call, check timeouts every 16th time and the power
/// request every time, give each polled driver a turn, and run pending signal handlers.
pub fn idle_poll() {
    *POLL_COUNT.get() += 1;
    if (*POLL_COUNT.get() & 0xf) == 0 {
        timeout_check();
    }
    poll_power_request();
    for slot in 0..FILE_TABLE_SIZE {
        let entry = FILE_TABLE.get()[slot];
        if entry != 0 && (r32(entry + E_MODE) & MODE_POLLED) != 0 {
            w32(entry + E_OP, OP_POLL);
            call2(r32(entry + E_DRIVER), r32(entry + E_COMPONENT), entry);
        }
    }
    loop {
        let signal = signal_next_pending();
        if signal == 0 {
            break;
        }
        signal_dispatch(signal);
    }
}

/// The error the driver left in the entry, or `fallback` when it left none.
fn driver_error(entry: u32, fallback: u32) -> u32 {
    let error = r32(entry + E_ERROR);
    if error != 0 { error } else { fallback }
}

/// Call the file's driver with the entry.
fn call_driver(entry: u32) -> u32 {
    call2(r32(entry + E_DRIVER), r32(entry + E_COMPONENT), entry)
}

/// Close what a failed open started: tell the driver, free the entry, give back `code`.
fn abandon_open(entry: u32, code: u32) -> u32 {
    w32(entry + E_OP, OP_CLOSE);
    call_driver(entry);
    free_file_entry(entry);
    code
}

fn fail_open(entry: u32, code: u32) -> u32 {
    free_file_entry(entry);
    code
}

/// What an ARCS open mode (0 to 8) adds to the entry's mode, and the node flags it needs.
fn open_mode(mode: u32, node_flags: u32) -> Result<u32, u32> {
    let (needs, adds) = match mode {
        0 => (FLAG_INPUT, 0x001),
        1 => (FLAG_OUTPUT, 0x002),
        2 => (FLAG_INPUT | FLAG_OUTPUT, 0x003),
        3 => (FLAG_OUTPUT, 0x102),
        4 => (FLAG_INPUT | FLAG_OUTPUT, 0x103),
        5 => (FLAG_OUTPUT, 0x202),
        6 => (FLAG_INPUT | FLAG_OUTPUT, 0x203),
        7 => (FLAG_INPUT, 0x401),
        8 => (FLAG_OUTPUT, 0x502),
        _ => return Err(EINVAL),
    };
    if (node_flags & needs) == needs { Ok(adds) } else { Err(EACCES) }
}

/// What the kind of device adds to the entry's mode: disks and tapes are block and output
/// devices, network and some others output only, terminals say so.
fn type_mode(component_type: u32) -> u32 {
    match component_type {
        15..=18 | 27..=29 => MODE_BLOCKS | MODE_OUTPUT_DEVICE,
        20 | 37 => MODE_OUTPUT_DEVICE,
        33 => MODE_TERMINAL,
        _ => 0,
    }
}

/// A word the caller of an ARCS call supplies or collects (a file number, a count, a position). The cell is
/// the caller's own memory, so it is in the CPU's order; the tables the PROM keeps for itself are big-endian.
#[cfg(target_arch = "mips")]
fn cell_r(a: u32) -> u32 {
    unsafe { (a as usize as *const u32).read() }
}

#[cfg(target_arch = "mips")]
fn cell_w(a: u32, v: u32) {
    unsafe { (a as usize as *mut u32).write(v) }
}

#[cfg(not(target_arch = "mips"))]
fn cell_r(a: u32) -> u32 {
    r32(a)
}

#[cfg(not(target_arch = "mips"))]
fn cell_w(a: u32, v: u32) {
    w32(a, v)
}

/// ARCS Open: the file number in `*out` (-1 when it fails) and 0, or an error code.
#[allow(non_snake_case)]
pub extern "C" fn Open(path: *const u8, mode: u32, out: *mut u32) -> u32 {
    open(path as usize as u32, mode, out as usize as u32)
}

pub fn open(path: u32, mode: u32, out: u32) -> u32 {
    cell_w(out, u32::MAX);
    if path == 0 {
        return EINVAL;
    }
    let entry = alloc_file_entry();
    if entry == 0 {
        return EMFILE;
    }
    w32(entry + E_FS_DRIVER, 0);
    w32(entry + E_MODE, 0);
    let rc = resolve_path_and_driver(path, entry);
    if rc != 0 {
        return fail_open(entry, rc);
    }
    let component = r32(entry + E_COMPONENT);
    let node_flags = r32(component + FLAGS);
    if (r32(entry + E_MODE) & (MODE_CONSOLE_IN | MODE_CONSOLE_OUT)) != 0 && (node_flags & FLAG_CONSOLE) == 0 {
        return fail_open(entry, EINVAL);
    }
    if r32(entry + E_DRIVER) == 0 || (node_flags & FLAG_FAILED) != 0 {
        return fail_open(entry, ENODEV);
    }
    match open_mode(mode, node_flags) {
        Ok(adds) => w32(entry + E_MODE, r32(entry + E_MODE) | adds),
        Err(code) => return fail_open(entry, code),
    }
    if r32(entry + E_FS_PATH) == 0 && (r32(entry + E_MODE) & MODE_CREATE_OR_DIRECTORY) != 0 {
        return fail_open(entry, ENOTDIR);
    }
    let adds = type_mode(r32(component + TYPE));
    if adds != 0 {
        w32(entry + E_MODE, r32(entry + E_MODE) | adds);
    }
    w32(entry + E_OP, OP_OPEN);
    if call_driver(entry) != 0 {
        return fail_open(entry, driver_error(entry, EIO));
    }
    let fs_path = r32(entry + E_FS_PATH);
    w32(entry + E_SELF, entry);
    w32(entry + E_COMPONENT_COPY, component);
    w32(entry + E_DRIVER_COPY, r32(entry + E_DRIVER));
    w32(entry + E_FS_PATH_COPY, fs_path);
    if r32(entry + E_FS_DRIVER) == 0 {
        if fs_path != 0 {
            if (r32(entry + E_MODE) & MODE_OUTPUT_DEVICE) == 0 {
                return abandon_open(entry, EINVAL);
            }
            path_name_helper(entry);
            if r32(entry + E_FS_PATH) != 0 && r32(entry + E_FS_DRIVER) == 0 {
                return abandon_open(entry, ENXIO);
            }
        }
    } else {
        if fs_path == 0 {
            return abandon_open(entry, EINVAL);
        }
        w32(entry + E_FS_OP, FS_OP_PROBE);
        let rc = call1(r32(entry + E_FS_DRIVER), entry + E_FS_OP);
        if rc != 0 {
            return abandon_open(entry, rc);
        }
    }
    let fs_driver = r32(entry + E_FS_DRIVER);
    if fs_driver != 0 {
        w32(entry + E_FS_OP, FS_OP_OPEN);
        if call1(fs_driver, entry + E_FS_OP) != 0 {
            return abandon_open(entry, r32(entry + E_ERROR));
        }
    }
    w32(entry + E_POSITION, 0);
    w32(entry + E_POSITION_LOW, 0);
    cell_w(out, r32(entry + E_SLOT));
    0
}

/// The entry for `fd` if it was opened for `needs` and is not a directory; else the error.
fn usable_entry(fd: u32, needs: u32) -> Result<u32, u32> {
    let entry = get_file_entry(fd);
    if entry == 0 || (r32(entry + E_MODE) & needs) == 0 {
        return Err(EBADF);
    }
    if (r32(entry + E_MODE) & MODE_DIRECTORY) != 0 {
        return Err(EISDIR);
    }
    Ok(entry)
}

/// The block number the position names.
fn set_block(entry: u32) {
    w32(entry + E_BLOCK, (r32(entry + E_POSITION_LOW) >> 9).wrapping_add(r32(entry + E_POSITION) << 23));
}

/// ARCS Read: up to `count` bytes into `buf`, the number read in `*out`.
#[allow(non_snake_case)]
pub extern "C" fn Read(fd: u32, buf: *mut u8, count: u32, out: *mut u32) -> u32 {
    read(fd, buf as usize as u32, count, out as usize as u32)
}

pub fn read(fd: u32, buf: u32, count: u32, out: u32) -> u32 {
    let entry = match usable_entry(fd, MODE_READ) {
        Ok(entry) => entry,
        Err(code) => return code,
    };
    idle_poll();
    let fs_driver = r32(entry + E_FS_DRIVER);
    if fs_driver != 0 {
        w32(entry + E_BUFFER, buf);
        w32(entry + E_FS_OP, FS_OP_READ);
        w32(entry + E_COUNT, count);
        if call1(fs_driver, entry + E_FS_OP) == 0 {
            cell_w(out, r32(entry + E_COUNT));
            return 0;
        }
        cell_w(out, 0);
        return driver_error(entry, EIO);
    }
    if count != 0 && read_blocks(entry, buf, count) != 0 {
        cell_w(out, 0);
        return driver_error(entry, EIO);
    }
    cell_w(out, count);
    0
}

/// The transfer loop of a Read with no filesystem: a device that reads by blocks gets whole
/// blocks straight into the buffer and a partial block through a bounce buffer.
fn read_blocks(entry: u32, mut buf: u32, mut remaining: u32) -> u32 {
    loop {
        w32(entry + E_OP, OP_READ);
        let blocks = (r32(entry + E_MODE) & MODE_BLOCKS) != 0;
        let low = r32(entry + E_POSITION_LOW);
        let offset = low & (BLOCK_BYTES - 1);
        if blocks && (offset != 0 || (remaining as i32) < BLOCK_BYTES as i32) {
            let chunk = if ((offset + remaining) as i32) < BLOCK_BYTES as i32 { remaining } else { BLOCK_BYTES - offset };
            let rc = with_stack_words::<128, _>(|bounce| {
                w32(entry + E_BUFFER, bounce);
                w32(entry + E_COUNT, BLOCK_BYTES);
                set_block(entry);
                let rc = call_driver(entry);
                if rc == 0 {
                    memmove(bounce + offset, buf, chunk);
                }
                rc
            });
            if rc != 0 {
                return rc;
            }
            buf = buf.wrapping_add(chunk);
            remaining = remaining.wrapping_sub(chunk);
            add_32_to_64(chunk, entry + E_POSITION);
        } else {
            if !blocks {
                w32(entry + E_COUNT, remaining);
            } else {
                set_block(entry);
                let rest = (remaining & (BLOCK_BYTES - 1)) as i32;
                let rest = if (remaining as i32) < 0 && rest != 0 { rest - BLOCK_BYTES as i32 } else { rest };
                w32(entry + E_COUNT, if rest == 0 { remaining } else { remaining.wrapping_sub(rest as u32) });
            }
            w32(entry + E_BUFFER, buf);
            let rc = call_driver(entry);
            if rc != 0 {
                return rc;
            }
            add_32_to_64(r32(entry + E_COUNT), entry + E_POSITION);
            let done = r32(entry + E_COUNT);
            buf = buf.wrapping_add(done);
            remaining = remaining.wrapping_sub(done);
        }
        if remaining == 0 {
            return 0;
        }
    }
}

/// ARCS Write: `count` bytes from `buf`, the number written in `*out`.
#[allow(non_snake_case)]
pub extern "C" fn Write(fd: u32, buf: *const u8, count: u32, out: *mut u32) -> u32 {
    write(fd, buf as usize as u32, count, out as usize as u32)
}

pub fn write(fd: u32, buf: u32, count: u32, out: u32) -> u32 {
    let entry = match usable_entry(fd, MODE_WRITE) {
        Ok(entry) => entry,
        Err(code) => return code,
    };
    idle_poll();
    w32(entry + E_BUFFER, buf);
    w32(entry + E_COUNT, count);
    let fs_driver = r32(entry + E_FS_DRIVER);
    let rc = if fs_driver != 0 {
        w32(entry + E_FS_OP, FS_OP_WRITE);
        call1(fs_driver, entry + E_FS_OP)
    } else {
        if (r32(entry + E_MODE) & MODE_BLOCKS) != 0 && (r32(entry + E_POSITION_LOW) & (BLOCK_BYTES - 1)) != 0 {
            printf0(MSG_NOT_ON_BLOCK);
            return EIO;
        }
        set_block(entry);
        w32(entry + E_OP, OP_WRITE);
        let rc = call_driver(entry);
        if rc == 0 {
            add_32_to_64(r32(entry + E_COUNT), entry + E_POSITION);
        }
        rc
    };
    if rc != 0 {
        cell_w(out, 0);
        return driver_error(entry, EIO);
    }
    cell_w(out, r32(entry + E_COUNT));
    0
}

/// ARCS Close: tell the filesystem and the driver, then free the entry.
#[allow(non_snake_case)]
pub extern "C" fn Close(fd: u32) -> u32 {
    let entry = get_file_entry(fd);
    if entry == 0 || r32(entry + E_MODE) == 0 {
        return EBADF;
    }
    let mut failed = 0;
    let fs_driver = r32(entry + E_FS_DRIVER);
    if fs_driver != 0 {
        w32(entry + E_FS_OP, FS_OP_CLOSE);
        failed = call1(fs_driver, entry + E_FS_OP);
    }
    w32(entry + E_OP, OP_CLOSE);
    failed |= call_driver(entry);
    let code = if failed != 0 { driver_error(entry, EIO) } else { 0 };
    free_file_entry(entry);
    code
}

/// ARCS Seek: set the position to `*pos` (mode 0) or add it to the current one (mode 1). A
/// negative result is ignored. `*pos` gets the position.
#[allow(non_snake_case)]
pub extern "C" fn Seek(fd: u32, pos: *mut u32, mode: u32) -> u32 {
    seek(fd, pos as usize as u32, mode)
}

pub fn seek(fd: u32, pos: u32, mode: u32) -> u32 {
    let entry = get_file_entry(fd);
    if entry == 0 || r32(entry + E_MODE) == 0 {
        return EBADF;
    }
    let (high, low) = match mode {
        0 => (cell_r(pos), cell_r(pos + 4)),
        1 => with_stack_words::<4, _>(|sum| {
            // add_64 reads big-endian words; the caller's pair is in the CPU's order.
            let pair = if cfg!(target_endian = "little") {
                w32(sum + 8, cell_r(pos));
                w32(sum + 12, cell_r(pos + 4));
                sum + 8
            } else {
                pos
            };
            add_64(entry + E_POSITION, pair, sum);
            (r32(sum), r32(sum + 4))
        }),
        _ => return EINVAL,
    };
    if (high as i32) >= 0 {
        w32(entry + E_POSITION, high);
        w32(entry + E_POSITION_LOW, low);
    }
    cell_w(pos, r32(entry + E_POSITION));
    cell_w(pos + 4, r32(entry + E_POSITION_LOW));
    0
}

/// ARCS GetReadStatus: 0 when input is waiting, else the driver's error (3 for none).
#[allow(non_snake_case)]
pub extern "C" fn GetReadStatus(fd: u32) -> u32 {
    let entry = match usable_entry(fd, MODE_READ) {
        Ok(entry) => entry,
        Err(code) => return code,
    };
    idle_poll();
    let fs_driver = r32(entry + E_FS_DRIVER);
    let rc = if fs_driver != 0 {
        w32(entry + E_FS_OP, FS_OP_READ_STATUS);
        call1(fs_driver, entry + E_FS_OP)
    } else {
        w32(entry + E_OP, OP_READ_STATUS);
        set_block(entry);
        call_driver(entry)
    };
    if rc != 0 { r32(entry + E_ERROR) } else { 0 }
}

/// ARCS GetDirectoryEntry: the next directory entry of an open directory into `buf`.
#[allow(non_snake_case)]
pub extern "C" fn GetDirectoryEntry(fd: u32, buf: *mut u8, count: u32, out: *mut u32) -> u32 {
    get_directory_entry(fd, buf as usize as u32, count, out as usize as u32)
}

pub fn get_directory_entry(fd: u32, buf: u32, count: u32, out: u32) -> u32 {
    let entry = get_file_entry(fd);
    if entry == 0 || (r32(entry + E_MODE) & MODE_READ) == 0 || r32(entry + E_FS_DRIVER) == 0 {
        return EBADF;
    }
    if (r32(entry + E_MODE) & MODE_DIRECTORY) == 0 {
        return ENOTDIR;
    }
    idle_poll();
    w32(entry + E_BUFFER, buf);
    w32(entry + E_ERROR, 0);
    w32(entry + E_FS_OP, FS_OP_DIRECTORY_ENTRY);
    w32(entry + E_COUNT, count);
    let rc = call1(r32(entry + E_FS_DRIVER), entry + E_FS_OP);
    cell_w(out, r32(entry + E_COUNT));
    if rc != 0 { r32(entry + E_ERROR) } else { 0 }
}

/// ARCS Mount: ask the driver of the device a path names to mount (or unmount) with `arg`.
#[allow(non_snake_case)]
pub extern "C" fn Mount(path: *const u8, arg: u32) -> u32 {
    mount(path as usize as u32, arg)
}

pub fn mount(path: u32, arg: u32) -> u32 {
    let entry = alloc_file_entry();
    if entry == 0 {
        return EMFILE;
    }
    if resolve_path_and_driver(path, entry) != 0 {
        free_file_entry(entry);
        return EINVAL;
    }
    w32(entry + E_OP, OP_MOUNT);
    w32(entry + E_COUNT, arg);
    let code = if call_driver(entry) != 0 { r32(entry + E_ERROR) } else { 0 };
    free_file_entry(entry);
    code
}

/// ARCS GetFileInformation: the driver or filesystem fills the 68 bytes at `info`.
#[allow(non_snake_case)]
pub extern "C" fn GetFileInformation(fd: u32, info: *mut u8) -> u32 {
    get_file_information(fd, info as usize as u32)
}

pub fn get_file_information(fd: u32, info: u32) -> u32 {
    let entry = get_file_entry(fd);
    if entry == 0 {
        return EBADF;
    }
    idle_poll();
    w32(entry + E_COUNT, 0x44);
    w32(entry + E_ERROR, 0);
    w32(entry + E_BUFFER, info);
    let fs_driver = r32(entry + E_FS_DRIVER);
    let rc = if fs_driver != 0 {
        w32(entry + E_FS_OP, FS_OP_FILE_INFORMATION);
        call1(fs_driver, entry + E_FS_OP)
    } else {
        w32(entry + E_OP, OP_FILE_INFORMATION);
        call_driver(entry)
    };
    if rc != 0 { r32(entry + E_ERROR) } else { 0 }
}

/// ARCS SetFileInformation: not supported.
#[allow(non_snake_case)]
pub extern "C" fn SetFileInformation(_fd: u32, _a: u32, _b: u32) -> u32 {
    idle_poll();
    EINVAL
}

/// ARCS GetEnvironmentVariable.
#[allow(non_snake_case)]
pub extern "C" fn GetEnvironmentVariable(name: *const u8) -> *const u8 {
    get_environment_variable(name as usize as u32) as usize as *const u8
}

pub fn get_environment_variable(name: u32) -> u32 {
    getenv_addr(name)
}

/// ARCS SetEnvironmentVariable.
#[allow(non_snake_case)]
pub extern "C" fn SetEnvironmentVariable(name: *const u8, value: *const u8) -> u32 {
    set_environment_variable(name as usize as u32, value as usize as u32)
}

pub fn set_environment_variable(name: u32, value: u32) -> u32 {
    env_set(name, value)
}

/// ARCS GetTime: read the clock into the time structure and return its address.
#[allow(non_snake_case)]
pub extern "C" fn GetTime() -> u32 {
    let time = addr_of_static(&TIME_INFO);
    rtc_get_time(time);
    time
}

/// Set up the system id: vendor "SGI", and the product id from the Ethernet address.
pub fn init_system_id() {
    let id = addr_of_static(&SYSTEM_ID);
    w32(id, u32::from_be_bytes(VENDOR_ID));
    memset_zero(id + SYSTEM_ID_PRODUCT, 8);
    let eaddr = getenv(NAME_EADDR);
    if eaddr != 0 {
        // The firmware stores each of these characters at the same byte.
        for i in [6, 7, 9, 10, 12, 13, 15, 16] {
            w8(id + SYSTEM_ID_PRODUCT, r8(eaddr + i));
        }
    }
}

/// ARCS GetSystemId: the address of the system id.
#[allow(non_snake_case)]
pub extern "C" fn GetSystemId() -> u32 {
    addr_of_static(&SYSTEM_ID)
}

/// Private vector 0: device control. -1 for a file that is not open. 0x6601 sets or clears
/// no-wait mode, 0x7409 asks whether the device is a display, 0x740c whether it is a terminal;
/// 0x740a and 0x740b store a value and a flag and return the old one. Anything else goes to the
/// driver with the request in the buffer word and `arg` in the count word.
pub extern "C" fn device_ioctl(fd: u32, request: u32, arg: u32) -> u32 {
    let entry = get_file_entry(fd);
    if entry == 0 || r32(entry + E_MODE) == 0 {
        return u32::MAX;
    }
    match request {
        IOCTL_NO_WAIT => {
            let mode = r32(entry + E_MODE);
            w32(entry + E_MODE, if arg == 0 { mode & !MODE_NO_WAIT } else { mode | MODE_NO_WAIT });
            0
        }
        IOCTL_IS_DISPLAY => {
            w32(arg, u32::from(r32(r32(entry + E_COMPONENT) + TYPE) == TYPE_DISPLAY));
            0
        }
        #[cfg(target_arch = "mips")]
        IOCTL_SET_740A => crate::console_input_ring::swap_interrupt_chars(arg),
        #[cfg(not(target_arch = "mips"))]
        IOCTL_SET_740A => core::mem::replace(IOCTL_740A_VALUE.get(), arg),
        IOCTL_SET_740B => core::mem::replace(IOCTL_740B_FLAG.get(), u32::from(arg == 0)),
        IOCTL_IS_TERMINAL => {
            w32(arg, fd_is_terminal(fd));
            0
        }
        _ => {
            w32(entry + E_OP, OP_IOCTL);
            w32(entry + E_BUFFER, request);
            w32(entry + E_COUNT, arg);
            call_driver(entry)
        }
    }
}

/// Whether file `fd` is a terminal (an answer from ioctl 0x7409's neighbour).
pub fn console_query_ioctl(fd: u32) -> u32 {
    with_stack_words::<1, _>(|answer| {
        w32(answer, 0);
        device_ioctl(fd, IOCTL_IS_DISPLAY, answer);
        r32(answer)
    })
}

/// Close every open file that is not a terminal.
pub fn close_stale_descriptors() {
    for fd in 0..FILE_TABLE_SIZE as u32 {
        if fd_is_terminal(fd) == 0 {
            Close(fd);
        }
    }
}

/// Host tests: forget every open file.
#[cfg(test)]
pub fn reset_for_test() {
    *FILE_TABLE.get() = [0; FILE_TABLE_SIZE];
    *POLL_COUNT.get() = 0;
    *IOCTL_740A_VALUE.get() = 0;
    *IOCTL_740B_FLAG.get() = 0;
}
