//! The volume header filesystem `dvh`: the files kept in a disk's volume header partition (a boot
//! program for the PROM to start, say), at block numbers the header lists. The header is read with
//! the disk driver's own control request, the files with ordinary block reads.

mod sys;
#[cfg(all(test, not(target_arch = "mips")))]
mod sim;
#[cfg(all(test, not(target_arch = "mips")))]
mod tests;

use crate::arcs_io::{
    E_BLOCK, E_BUFFER, E_COUNT, E_ERROR, E_MODE, E_OP, E_PARTITION, E_POSITION, E_POSITION_LOW, E_UNIT, EINVAL, EIO,
    ENOTDIR,
    FS_OP_CLOSE, FS_OP_DIRECTORY_ENTRY, FS_OP_FILE_INFORMATION, FS_OP_OPEN, FS_OP_PROBE, FS_OP_READ,
    FS_OP_READ_STATUS, FS_OP_WRITE, MODE_DIRECTORY, OP_IOCTL, OP_READ, OP_WRITE,
};
use crate::fs_dvh_regs::*;
use crate::rt::Global;
use sys::*;

// Messages, with the stock address of the first.
// 0x81051780, 0x81051784, 0x810517b0
const NAME_DVH: &[u8] = b"dvh\0";
const MSG_NO_SPACE: &[u8] = b"dvh: couldn't allocate space for volume\n\0";
const ROOT: &[u8] = b"/\0";
// 0x810517b4, 0x810517d8, 0x81051818, 0x8105184c, 0x81051860
const MSG_READ: &[u8] = b"dvhread: ctlr %d, buf %x, count %d\n\0";
const MSG_READ_RANGE: &[u8] = b"dvhread: Offset.lo 0x%x StartBlock 0x%x vd_bytes 0x%x cnt 0x%x\n\0";
const MSG_DEVREAD: &[u8] = b"dvhread: DEVREAD bn 0x%x dmaaddr 0x%x, count 0x%x\n\0";
const MSG_READ_ERROR: &[u8] = b"error on vh read\n\0";
const MSG_NO_DEVREAD: &[u8] = b"dvhread: NO DEVREAD bn 0x%x iob_count 0x%x i 0x%x\n\0";
// 0x81051894, 0x810518bc, 0x810518f4, 0x81051930, 0x81051968
const MSG_WRITE: &[u8] = b"dvhwrite: ctlr %d, buf %x, count %d\n\0";
const MSG_NO_EXTEND: &[u8] = b"vhwrite can't be used to extend files, only to rewrite\n\0";
const MSG_ALIGNMENT: &[u8] = b"vhwrite at offset 0x%x for 0x%x bytes illegal alignment\n\0";
const MSG_DEVWRITE: &[u8] = b"dvhwrite: DEVWRITE bn 0x%x dmaaddr 0x%x, count 0x%x\n\0";
const MSG_WRITE_ERROR: &[u8] = b"error on vh write\n\0";

/// The two copies of a volume header the filesystem keeps: the one a probe reads, and the one
/// an open reads the file's directory entry from.
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
pub static PROBE_HEADER: Global<[u32; (HEADER_BYTES / 4) as usize]> = Global::new([0; (HEADER_BYTES / 4) as usize]);
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
pub static OPEN_HEADER: Global<[u32; (HEADER_BYTES / 4) as usize]> = Global::new([0; (HEADER_BYTES / 4) as usize]);

/// Register the filesystem's entry for partition-type components under the name `dvh`.
pub extern "C" fn dvh_init() {
    crate::arcs_path_resolve::register_device_name(code_addr1(dvh_entry), static_addr(NAME_DVH), 2);
}

/// Call the device driver with the file entry's component and the entry.
fn device(fs: u32) -> u32 {
    call2(r32(fs + FS_DRIVER), r32(fs + FS_COMPONENT), r32(fs + FS_ENTRY))
}

/// A control request to the driver: `arg` is its operand, the entry's count word.
fn control(fs: u32, entry: u32, request: u32, arg: u32) -> u32 {
    w32(entry + E_OP, OP_IOCTL);
    w32(entry + E_BUFFER, request);
    w32(entry + E_COUNT, arg);
    device(fs)
}

/// Fail with an ARCS error: stored in the entry and returned.
fn fail(entry: u32, code: u32) -> u32 {
    w32(entry + E_ERROR, code);
    code
}

/// The entry point: the filesystem operation word says what to do. A position past 4 GiB is
/// refused, and so is an operation this filesystem has no routine for.
pub extern "C" fn dvh_entry(fs: u32) -> u32 {
    let entry = r32(fs + FS_ENTRY);
    if r32(entry + E_POSITION) != 0 {
        w32(entry + E_ERROR, EINVAL);
        return r32(r32(fs + FS_ENTRY) + E_ERROR);
    }
    match r32(fs + FS_OP) {
        FS_OP_PROBE => dvh_probe(fs),
        FS_OP_OPEN => dvh_open(fs),
        FS_OP_CLOSE => dvh_close(fs),
        FS_OP_READ => dvhread(fs),
        FS_OP_WRITE => dvhwrite(fs),
        FS_OP_DIRECTORY_ENTRY => dvh_directory_entry(fs),
        FS_OP_READ_STATUS => dvh_read_status(fs),
        FS_OP_FILE_INFORMATION => dvh_file_information(fs),
        _ => {
            w32(entry + E_ERROR, EINVAL);
            r32(r32(fs + FS_ENTRY) + E_ERROR)
        }
    }
}

/// Probe: the disk answers with its header, and the partition the path names must be a volume
/// header partition with blocks. The driver's own answer is not looked at, only the error it set.
fn dvh_probe(fs: u32) -> u32 {
    let entry = r32(fs + FS_ENTRY);
    let header = probe_header();
    control(fs, entry, IOCTL_GET_VOLUME_HEADER, header);
    let error = r32(entry + E_ERROR);
    if error != 0 {
        return error;
    }
    let partition = header + PARTITIONS + r32(entry + E_PARTITION) * PARTITION_BYTES;
    if r32(partition + PARTITION_TYPE) == 0
        && (r32(partition + PARTITION_BLOCKS) as i32) > 0
        && (r32(partition + PARTITION_FIRST) as i32) >= 0
    {
        0
    } else {
        EINVAL
    }
}

/// Open: read the header, strip `(...)` and a leading `/` from the name, then find the file in
/// the directory. Opening the directory itself takes the name `/`.
fn dvh_open(fs: u32) -> u32 {
    let entry = r32(fs + FS_ENTRY);
    let mut name = r32(fs + FS_PATH);
    let header = open_header();
    if control(fs, entry, IOCTL_GET_VOLUME_HEADER, header) != 0 {
        return r32(entry + E_ERROR);
    }
    if strlen(name) >= PATH_LIMIT {
        return fail(entry, ENAMETOOLONG);
    }
    with_stack_words::<16, _>(|copy| {
        if r8(name) == u32::from(b'(') {
            // The name goes into a copy cut at the closing bracket.
            strcpy(copy, name + 1);
            name = copy;
            let mut at = name;
            while r8(at) != 0 && r8(at) != u32::from(b')') {
                at += 1;
            }
            w8(at, 0);
        }
        if r8(name) == u32::from(b'/') && r8(name + 1) != 0 {
            // Slide the rest of the name, and its end, one place down over the slash.
            let mut at = name + 1;
            loop {
                let c = r8(at);
                w8(at - 1, c);
                if c == 0 {
                    break;
                }
                at += 1;
            }
        }
        let node = malloc(NODE_BYTES);
        w32(fs + FS_FILE, node);
        if node == 0 {
            printf0(MSG_NO_SPACE);
            return ENOMEM;
        }
        if r32(entry + E_MODE) & MODE_DIRECTORY != 0 {
            if strcmp(name, static_addr(ROOT)) != 0 {
                return fail(entry, ENOTDIR);
            }
            w8(node, u32::from(b'/'));
            w8(node + 1, 0);
            w32(node + NODE_BLOCK, NO_BLOCK);
            w32(node + NODE_SIZE, 0);
            w32(fs + FS_BUFFER, crate::arcs_io::alloc_io_buffers());
            return 0;
        }
        w32(node + NODE_SIZE, 0);
        w32(entry + E_BLOCK, NO_BLOCK);
        let mut file = header + FILE_LIST;
        while file < header + FILE_LIST + FILES * FILE_ENTRY_BYTES {
            if strncmp(name, file, FILE_NAME_BYTES) == 0 && r32(file + FILE_BLOCK) != NO_BLOCK {
                for word in 0..NODE_BYTES / 4 {
                    w32(r32(fs + FS_FILE) + 4 * word, r32(file + 4 * word));
                }
                w32(fs + FS_BUFFER, crate::arcs_io::alloc_io_buffers());
                return 0;
            }
            file += FILE_ENTRY_BYTES;
        }
        free(r32(fs + FS_FILE));
        fail(entry, ENOENT)
    })
}

/// Directory listing: the files that have a block and a size, as directory entries, as many as
/// the caller's count allows. The first call reads the header into the transfer buffer.
fn dvh_directory_entry(fs: u32) -> u32 {
    let entry = r32(fs + FS_ENTRY);
    let buffer = r32(fs + FS_BUFFER);
    let wanted = r32(entry + E_COUNT);
    let mut out = r32(entry + E_BUFFER);
    let mut left = wanted;
    if wanted == 0 {
        return fail(entry, EINVAL);
    }
    if r32(entry + E_POSITION_LOW) == 0 && control(fs, entry, IOCTL_GET_VOLUME_HEADER, buffer) != 0 {
        return r32(entry + E_ERROR);
    }
    w32(entry + E_COUNT, wanted);
    while left != 0 && r32(entry + E_POSITION_LOW) < FILES {
        let index = r32(entry + E_POSITION_LOW);
        let file = buffer + index * FILE_ENTRY_BYTES + FILE_LIST;
        w32(entry + E_POSITION_LOW, index + 1);
        if (r32(file + FILE_BYTES) as i32) > 0 && r32(file + FILE_BLOCK) != NO_BLOCK {
            w8(out + 4, ATTRIBUTE_FILE);
            w32(out, LISTING_NAME_LENGTH);
            memmove(file, out + 5, LISTING_NAME_LENGTH);
            w8(out + 5 + LISTING_NAME_LENGTH, 0);
            out += LISTING_BYTES;
            left -= 1;
        }
    }
    if left == r32(entry + E_COUNT) {
        return fail(entry, ENOTDIR);
    }
    w32(entry + E_COUNT, r32(entry + E_COUNT) - left);
    0
}

/// Read: bytes up to the end of the file, a sector at a time through the transfer buffer, or
/// straight into the caller's buffer for whole sectors when it is word aligned.
pub fn dvhread(fs: u32) -> u32 {
    let entry = r32(fs + FS_ENTRY);
    let node = r32(fs + FS_FILE);
    let debug = debug_level();
    let mut dest = r32(entry + E_BUFFER);
    let mut count = r32(entry + E_COUNT);
    if debug != 0 {
        printf4(MSG_READ, r32(entry + E_UNIT), dest, count, 0);
    }
    let size = r32(node + NODE_SIZE);
    let position = r32(entry + E_POSITION_LOW);
    if size < position.wrapping_add(count) {
        count = size.wrapping_sub(position);
        if (count as i32) < 0 {
            count = 0;
        }
    }
    let total = count;
    if debug != 0 {
        printf4(MSG_READ_RANGE, position, r32(entry + E_BLOCK), size, count);
    }
    with_stack_words::<1, _>(|retries| {
        let mut left = count;
        while left != 0 {
            let position = r32(entry + E_POSITION_LOW);
            let (target, chunk) = if (left as i32) >= 0x201 && dest & 3 == 0 && position & 0x1ff == 0 {
                (dest, (left >> 9) << 9)
            } else {
                (r32(fs + FS_BUFFER), SECTOR)
            };
            let block = (position >> 9).wrapping_add(r32(node + NODE_BLOCK));
            loop {
                // A sector already in the transfer buffer is not read again.
                if block == r32(entry + E_BLOCK) && chunk == SECTOR {
                    if debug_level() != 0 {
                        printf4(MSG_NO_DEVREAD, block, r32(entry + E_COUNT), chunk, 0);
                    }
                    break;
                }
                w32(entry + E_BLOCK, block);
                w32(entry + E_BUFFER, target);
                w32(entry + E_COUNT, chunk);
                if debug_level() != 0 {
                    printf4(MSG_DEVREAD, block, target, chunk, 0);
                }
                w32(entry + E_OP, OP_READ);
                let got = if device(fs) == 0 { r32(entry + E_COUNT) } else { u32::MAX };
                if got == chunk {
                    break;
                }
                // A short or failed read is retried once with the driver's retries turned up.
                if r32(retries) != 0 {
                    return read_failed(entry);
                }
                w32(retries, RETRIES);
                if control(fs, entry, IOCTL_SET_RETRIES, retries) != 0 {
                    return read_failed(entry);
                }
            }
            let step = if target != dest {
                let offset = r32(entry + E_POSITION_LOW) & 0x1ff;
                let n = ((SECTOR - offset) as i32).min(left as i32) as u32;
                memmove(target + offset, dest, n);
                n
            } else {
                w32(entry + E_BLOCK, NO_BLOCK);
                chunk
            };
            w32(entry + E_POSITION_LOW, r32(entry + E_POSITION_LOW).wrapping_add(step));
            dest = dest.wrapping_add(step);
            left = left.wrapping_sub(step);
        }
        w32(entry + E_COUNT, total);
        0
    })
}

fn read_failed(entry: u32) -> u32 {
    printf0(MSG_READ_ERROR);
    fail(entry, EIO)
}

/// Write whole sectors of an existing file back; a write that would extend it is refused.
pub fn dvhwrite(fs: u32) -> u32 {
    let entry = r32(fs + FS_ENTRY);
    let node = r32(fs + FS_FILE);
    let mut source = r32(entry + E_BUFFER);
    let mut left = r32(entry + E_COUNT);
    if debug_level() != 0 {
        printf4(MSG_WRITE, r32(entry + E_UNIT), source, left, 0);
    }
    let size = r32(node + NODE_SIZE);
    let position = r32(entry + E_POSITION_LOW);
    if size < position.wrapping_add(left) {
        left = size.wrapping_sub(position);
        if (left as i32) <= 0 {
            printf1(MSG_NO_EXTEND, position);
            return fail(entry, EINVAL);
        }
    }
    if left == 0 || position & 0x1ff != 0 || left & 0x1ff != 0 {
        printf4(MSG_ALIGNMENT, position, r32(entry + E_COUNT), 0, 0);
        return fail(entry, EINVAL);
    }
    let total = left;
    with_stack_words::<1, _>(|retries| {
        while left != 0 {
            let chunk = (left >> 9) << 9;
            w32(entry + E_BLOCK, (r32(entry + E_POSITION_LOW) >> 9).wrapping_add(r32(node + NODE_BLOCK)));
            loop {
                w32(entry + E_BUFFER, source);
                w32(entry + E_COUNT, chunk);
                if debug_level() != 0 {
                    // Stock prints a stack word it never set where the block number belongs.
                    printf4(MSG_DEVWRITE, 0, source, chunk, 0);
                }
                w32(entry + E_OP, OP_WRITE);
                let got = if device(fs) == 0 { r32(entry + E_COUNT) } else { u32::MAX };
                if got == chunk {
                    break;
                }
                if r32(retries) != 0 {
                    return write_failed(entry);
                }
                w32(retries, RETRIES);
                if control(fs, entry, IOCTL_SET_RETRIES, retries) != 0 {
                    return write_failed(entry);
                }
            }
            w32(entry + E_POSITION_LOW, r32(entry + E_POSITION_LOW).wrapping_add(chunk));
            source = source.wrapping_add(chunk);
            left -= chunk;
        }
        w32(entry + E_BLOCK, NO_BLOCK);
        w32(entry + E_COUNT, total);
        0
    })
}

fn write_failed(entry: u32) -> u32 {
    w32(entry + E_BLOCK, NO_BLOCK);
    printf0(MSG_WRITE_ERROR);
    fail(entry, EIO)
}

/// Read status: how many bytes are left in the file, or EAGAIN at its end.
fn dvh_read_status(fs: u32) -> u32 {
    let entry = r32(fs + FS_ENTRY);
    let position = r32(entry + E_POSITION_LOW);
    let size = r32(r32(fs + FS_FILE) + NODE_SIZE);
    if position >= size {
        return fail(entry, EAGAIN);
    }
    w32(entry + E_COUNT, size - position);
    0
}

/// Close: give back the transfer buffer and the file node.
fn dvh_close(fs: u32) -> u32 {
    crate::arcs_io::free_io_buffer(r32(fs + FS_BUFFER));
    free(r32(fs + FS_FILE));
    0
}

/// File information: an ARCS `FILE_INFORMATION` of 0x44 bytes into the caller's buffer.
fn dvh_file_information(fs: u32) -> u32 {
    with_stack_words::<0x14, _>(|info| {
        let entry = r32(fs + FS_ENTRY);
        let node = r32(fs + FS_FILE);
        memset_zero(info, INFO_BYTES);
        strncpy(info + INFO_NAME, node, INFO_NAME_LENGTH);
        w32(info + INFO_SIZE, r32(node + NODE_SIZE));
        w8(info + INFO_ATTRIBUTE, ATTRIBUTE_FILE);
        w32(info + INFO_POSITION, r32(entry + E_POSITION_LOW));
        w32(info + INFO_KEY, r32(r32(fs + FS_COMPONENT) + 4));
        if r32(entry + E_MODE) & MODE_DIRECTORY != 0 {
            w8(info + INFO_ATTRIBUTE, ATTRIBUTE_DIRECTORY);
        }
        memmove(info, r32(entry + E_BUFFER), INFO_BYTES);
        0
    })
}

/// The sum of the 128 words of a volume header; zero for a valid one.
pub fn volume_header_checksum(header: u32) -> u32 {
    let mut sum = 0u32;
    let mut at = header;
    while at < header + HEADER_BYTES {
        sum = sum.wrapping_add(r32(at));
        at += 4;
    }
    sum
}

/// Turn the fields of a header written in the other byte order around, and set its checksum
/// word so the words add up to zero.
pub fn volume_header_swap_fields(header: u32) {
    swap_halfwords(header + 0x1c, 8);
    swap_words(header + 0x2c, 4);
    swap_halfwords(header + 0x3c, 6);
    swap_words(header, 1);
    swap_halfwords(header + 4, 2);
    swap_words(header + PARTITIONS, 0x30);
    for i in 0..FILES {
        swap_words(header + FILE_LIST + 8 + i * FILE_ENTRY_BYTES, 2);
    }
    w32(header + CHECKSUM, 0);
    w32(header + CHECKSUM, volume_header_checksum(header).wrapping_neg());
}

/// A header is valid when its magic word is right, after swapping the fields if the word reads
/// right the other way round, and its words add up to zero.
pub fn volume_header_valid(header: u32) -> u32 {
    if r32(header) != VOLUME_HEADER_MAGIC {
        let swapped = with_stack_words::<1, _>(|word| {
            w32(word, r32(header));
            swap_words(word, 1);
            r32(word)
        });
        if swapped != VOLUME_HEADER_MAGIC {
            return 0;
        }
        volume_header_swap_fields(header);
    }
    u32::from(volume_header_checksum(header) == 0)
}
