//! The tape directory filesystem `tpd`. A tape's first block lists up to 20 files; a file is read
//! forward from its first block. The directory format is the network boot module's, which checks a
//! directory block and finds a name in it. The path code registers `tpd_entry` and calls it with
//! the address of the file entry's request block (`FS_*`).

mod sys;
#[cfg(all(test, not(target_arch = "mips")))]
mod sim;
#[cfg(all(test, not(target_arch = "mips")))]
mod tests;

use crate::arcs_io::{
    E_BLOCK, E_BUFFER, E_COUNT, E_ERROR, E_MODE, E_POSITION, E_POSITION_LOW, EINVAL, EIO, EISDIR, ENOTDIR, ENXIO,
    FS_OP_CLOSE, FS_OP_DIRECTORY_ENTRY, FS_OP_FILE_INFORMATION, FS_OP_OPEN, FS_OP_PROBE, FS_OP_READ,
    FS_OP_READ_STATUS, FS_OP_WRITE, MODE_DIRECTORY, MODE_WRITE, OP_READ,
};
use crate::config_tree_core::TYPE;
use crate::fs_tpd_regs::*;
use sys::*;

// 0x810519a0, 0x810519a4
const NAME_TPD: &[u8] = b"tpd\0";
const MSG_TAPE_READ: &[u8] = b"error on tape read\n\0";

/// Register the filesystem for tape components.
pub extern "C" fn tpd_init() {
    register_name(code_addr1(tpd_entry), NAME_TPD, TYPE_MASK_TAPE);
}

/// Ask the tape driver to read what the entry describes: the count it left, or all ones when the
/// driver failed.
fn driver_read(fs: u32) -> u32 {
    w32(r32(fs + FS_ENTRY), OP_READ);
    if call2(r32(fs + FS_DRIVER), r32(fs + FS_COMPONENT), r32(fs + FS_ENTRY)) == 0 {
        r32(r32(fs + FS_ENTRY) + E_COUNT)
    } else {
        u32::MAX
    }
}

/// Leave `code` in the entry's error word and return what is there.
fn fail(fs: u32, code: u32) -> u32 {
    w32(r32(fs + FS_ENTRY) + E_ERROR, code);
    r32(r32(fs + FS_ENTRY) + E_ERROR)
}

/// The entry point: one routine per operation. A file position past 4 GiB is refused.
pub extern "C" fn tpd_entry(fs: u32) -> u32 {
    if r32(r32(fs + FS_ENTRY) + E_POSITION) != 0 {
        return fail(fs, EINVAL);
    }
    match r32(fs + FS_OP) {
        FS_OP_PROBE => probe(fs),
        FS_OP_OPEN => open_file(fs),
        FS_OP_CLOSE => close_file(fs),
        FS_OP_READ => read_file(fs),
        FS_OP_WRITE => fail(fs, EROFS),
        FS_OP_DIRECTORY_ENTRY => read_directory(fs),
        FS_OP_READ_STATUS => read_status(fs),
        FS_OP_FILE_INFORMATION => file_information(fs),
        _ => fail(fs, ENXIO),
    }
}

/// The context of an open file, or 0 when memory ran out.
pub fn new_context() -> u32 {
    let context = malloc(CONTEXT_BYTES);
    if context == 0 {
        return 0;
    }
    let info = malloc(INFO_BYTES);
    w32(context + CONTEXT_INFO, info);
    if info == 0 {
        free(context);
        return 0;
    }
    let sector = malloc_aligned_dma(SECTOR);
    w32(context + CONTEXT_SECTOR, sector);
    if sector == 0 {
        free(r32(context + CONTEXT_INFO));
        free(context);
        return 0;
    }
    context
}

pub fn free_context(context: u32) {
    free(r32(context + CONTEXT_INFO));
    free_dma(r32(context + CONTEXT_SECTOR));
    free(context);
}

/// Accept a tape whose first block is a directory.
pub fn probe(fs: u32) -> u32 {
    let entry = r32(fs + FS_ENTRY);
    let context = new_context();
    w32(fs + FS_CONTEXT, context);
    if context == 0 {
        w32(entry + E_ERROR, ENOMEM);
        return ENOMEM;
    }
    w32(entry + E_COUNT, SECTOR);
    w32(entry + E_BLOCK, 0);
    w32(entry + E_BUFFER, r32(context + CONTEXT_SECTOR));
    if driver_read(fs) != SECTOR {
        free_context(r32(fs + FS_CONTEXT));
        w32(entry + E_ERROR, EIO);
        return EIO;
    }
    if directory_check(r32(r32(fs + FS_CONTEXT) + CONTEXT_SECTOR)) {
        return 0;
    }
    free_context(r32(fs + FS_CONTEXT));
    w32(entry + E_ERROR, EINVAL);
    EINVAL
}

/// Open a file for reading, or the directory itself when the entry says so.
pub fn open_file(fs: u32) -> u32 {
    let entry = r32(fs + FS_ENTRY);
    if r32(entry + E_MODE) & MODE_WRITE != 0 {
        w32(entry + E_ERROR, EROFS);
        return EROFS;
    }
    let context = r32(fs + FS_CONTEXT);
    if context == 0 {
        w32(entry + E_ERROR, EIO);
        return EIO;
    }
    if strlen(r32(fs + FS_PATH)) >= PATH_LIMIT {
        w32(entry + E_ERROR, ENAMETOOLONG);
        return ENAMETOOLONG;
    }
    w32(r32(context + CONTEXT_INFO) + INFO_SIZE, 0);
    w32(entry + E_BLOCK, NO_BLOCK);
    let (path, sector, info) = (r32(fs + FS_PATH), r32(context + CONTEXT_SECTOR), r32(context + CONTEXT_INFO));
    if !directory_find(path, sector, info) {
        w32(entry + E_ERROR, EIO);
        return EIO;
    }
    let info = r32(r32(fs + FS_CONTEXT) + CONTEXT_INFO);
    let wants_directory = r32(entry + E_MODE) & MODE_DIRECTORY != 0;
    if r32(info + INFO_BLOCK) == NO_BLOCK && r32(info + INFO_SIZE) == 0 {
        if !wants_directory {
            w32(entry + E_ERROR, EISDIR);
            return EISDIR;
        }
    } else if wants_directory {
        w32(entry + E_ERROR, ENOTDIR);
        return ENOTDIR;
    }
    w32(fs + FS_BUFFER, crate::arcs_io::alloc_io_buffers());
    0
}

/// List the directory: a record for each file, from the entry number the entry's position names.
pub fn read_directory(fs: u32) -> u32 {
    let entry = r32(fs + FS_ENTRY);
    let buffer = r32(fs + FS_BUFFER);
    let wanted = r32(entry + E_COUNT);
    let mut out = r32(entry + E_BUFFER);
    let mut left = wanted;
    if wanted == 0 {
        w32(entry + E_ERROR, EINVAL);
        return EINVAL;
    }
    if r32(entry + E_POSITION_LOW) == 0 {
        w32(entry + E_BUFFER, buffer);
        w32(entry + E_COUNT, SECTOR);
        w32(entry + E_BLOCK, 0);
        if driver_read(fs) != SECTOR {
            w32(entry + E_ERROR, EIO);
            return EIO;
        }
    }
    while left != 0 && r32(entry + E_POSITION_LOW) < DIRECTORY_ENTRIES {
        let index = r32(entry + E_POSITION_LOW);
        let record = buffer + index * INFO_BYTES + DIRECTORY_FIRST;
        if r32(record + INFO_SIZE) != 0 {
            w8(out + LISTING_ATTRIBUTE, ATTRIBUTE_FILE);
            w32(out, NAME_BYTES);
            w32(entry + E_POSITION_LOW, index + 1);
            memmove(record, out + LISTING_NAME, NAME_BYTES);
            w8(out + LISTING_NAME_END, 0);
            out += LISTING_BYTES;
            left -= 1;
        } else {
            w32(entry + E_POSITION_LOW, index + 1);
        }
    }
    if left == wanted {
        w32(entry + E_ERROR, ENOTDIR);
        return ENOTDIR;
    }
    w32(entry + E_COUNT, wanted - left);
    0
}

/// Read from the file's position. Whole blocks go straight to a word-aligned caller buffer; the
/// rest passes through the sector buffer. The count returned stops at the end of the file.
pub fn read_file(fs: u32) -> u32 {
    let entry = r32(fs + FS_ENTRY);
    let mut left = r32(entry + E_COUNT);
    let mut dest = r32(entry + E_BUFFER);
    let mut failed = false;
    let info = r32(r32(fs + FS_CONTEXT) + CONTEXT_INFO);
    let size = r32(info + INFO_SIZE);
    let position = r32(entry + E_POSITION_LOW);
    if size < position.wrapping_add(left) {
        left = size.wrapping_sub(position);
        if (left as i32) < 0 {
            left = 0;
        }
    }
    let total = left;
    while (left as i32) > 0 {
        let position = r32(entry + E_POSITION_LOW);
        let whole = (left as i32) >= SECTOR as i32 && position & (SECTOR - 1) == 0 && dest & 3 == 0;
        if !whole {
            let offset = position & (SECTOR - 1);
            let n = crate::libc_stdio::min_signed((SECTOR - offset) as i32, left as i32) as u32;
            let block = (r32(entry + E_POSITION_LOW) >> 9).wrapping_add(r32(info + INFO_BLOCK));
            if block != r32(entry + E_BLOCK) || offset == 0 {
                w32(entry + E_BLOCK, block);
                w32(entry + E_BUFFER, r32(fs + FS_BUFFER));
                w32(entry + E_COUNT, SECTOR);
                if driver_read(fs) != r32(entry + E_COUNT) {
                    failed = true;
                    break;
                }
            }
            memmove(r32(fs + FS_BUFFER) + (r32(entry + E_POSITION_LOW) & (SECTOR - 1)), dest, n);
            w32(entry + E_POSITION_LOW, r32(entry + E_POSITION_LOW).wrapping_add(n));
            dest = dest.wrapping_add(n);
            left = left.wrapping_sub(n);
        }
        if (left as i32) >= SECTOR as i32 && dest & 3 == 0 {
            let block = (r32(entry + E_POSITION_LOW) >> 9).wrapping_add(r32(info + INFO_BLOCK));
            w32(entry + E_BUFFER, dest);
            w32(entry + E_BLOCK, block);
            let blocks = left >> 9;
            w32(entry + E_COUNT, blocks << 9);
            let got = driver_read(fs);
            let count = r32(entry + E_COUNT);
            left = left.wrapping_sub(count);
            if got != count {
                failed = true;
                break;
            }
            dest = dest.wrapping_add(count);
            w32(entry + E_POSITION_LOW, r32(entry + E_POSITION_LOW).wrapping_add(count));
            w32(entry + E_BLOCK, r32(entry + E_BLOCK).wrapping_add(blocks));
        }
    }
    if failed {
        printf0(MSG_TAPE_READ);
        let mut error = r32(entry + E_ERROR);
        if error == 0 {
            error = EIO;
            w32(entry + E_ERROR, error);
        }
        return error;
    }
    w32(entry + E_COUNT, total);
    0
}

/// How many bytes are left in the file.
pub fn read_status(fs: u32) -> u32 {
    let entry = r32(fs + FS_ENTRY);
    let size = r32(r32(r32(fs + FS_CONTEXT) + CONTEXT_INFO) + INFO_SIZE);
    let position = r32(entry + E_POSITION_LOW);
    if size < position {
        w32(entry + E_ERROR, EAGAIN);
        return EAGAIN;
    }
    w32(entry + E_COUNT, size - position);
    0
}

pub fn close_file(fs: u32) -> u32 {
    crate::arcs_io::free_io_buffer(r32(fs + FS_BUFFER));
    free_context(r32(fs + FS_CONTEXT));
    w32(fs + FS_CONTEXT, 0);
    0
}

/// An ARCS FILE_INFORMATION for the open file, written to the entry's buffer.
pub fn file_information(fs: u32) -> u32 {
    with_stack_words::<FILE_INFORMATION_WORDS, _>(|info| {
        let entry = r32(fs + FS_ENTRY);
        memset_zero(info, FILE_INFORMATION_BYTES);
        let file = r32(r32(fs + FS_CONTEXT) + CONTEXT_INFO);
        w32(info + FI_END_LOW, r32(file + INFO_SIZE));
        w32(info + FI_POSITION_LOW, r32(entry + E_POSITION_LOW));
        strncpy(info + FI_NAME, file, FI_NAME_COPY);
        w32(info + FI_NAME_LENGTH, strlen(info + FI_NAME));
        w32(info + FI_TYPE, r32(r32(fs + FS_COMPONENT) + TYPE));
        w8(info + FI_ATTRIBUTES, ATTRIBUTE_FILE);
        if r32(entry + E_MODE) & MODE_DIRECTORY != 0 {
            w8(info + FI_ATTRIBUTES, ATTRIBUTE_DIRECTORY);
        }
        memmove(info, r32(entry + E_BUFFER), FILE_INFORMATION_BYTES);
        0
    })
}
