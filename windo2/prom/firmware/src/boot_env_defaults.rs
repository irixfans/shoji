//! The boot variables the start-up fills in when they are unset: SystemPartition, OSLoadPartition, OSLoadFilename and
//! OSLoader. Unless the first three are all set, the first raw disk in the configuration tree is read, and its volume
//! header supplies the values that are missing; OSLoader defaults to `sash` whenever it is unset.

mod sys;
#[cfg(all(test, not(target_arch = "mips")))]
mod sim;
#[cfg(all(test, not(target_arch = "mips")))]
mod tests;

use crate::boot_env_defaults_regs::*;
use crate::config_tree_core::{find_component_by_type, GetChild};
use crate::fs_dvh_regs::{
    IOCTL_GET_VOLUME_HEADER, PARTITIONS, PARTITION_BLOCKS, PARTITION_BYTES, PARTITION_TYPE, VOLUME_HEADER_MAGIC,
};
use sys::*;

// Names and messages, with the stock address of the first copy.
const SYSTEM_PARTITION: &[u8] = b"SystemPartition\0"; // 0x8104c878
const OSLOAD_PARTITION: &[u8] = b"OSLoadPartition\0"; // 0x8104c888
const OSLOADER: &[u8] = b"OSLoader\0"; // 0x8104c898
const OSLOAD_FILENAME: &[u8] = b"OSLoadFilename\0"; // 0x8104c8a4
const PARTITION_NAME: &[u8] = b"%spartition(%d)\0"; // 0x8104c8b4
const BAD_HEADER: &[u8] = b"Warning: unrecognized volume header type.\n\0"; // 0x8104c904
const DEFAULT_LOADER: &[u8] = b"sash\0"; // 0x8104c93c

/// Set each boot variable that is unset. The start-up calls it after the network state is cleared and before the
/// console opens.
#[inline(never)]
pub fn check_boot_variables() {
    let system = getenv(SYSTEM_PARTITION);
    let partition = getenv(OSLOAD_PARTITION);
    let loader = getenv(OSLOADER);
    let filename = getenv(OSLOAD_FILENAME);
    if system != 0 && partition != 0 && filename != 0 {
        return default_loader(loader);
    }
    with_stack_words::<FRAME_WORDS, _>(|frame| derive_from_disk(frame, system, partition, filename, loader));
}

/// Read the volume header of the first raw disk and derive the missing variables from it. Without a disk, or when
/// it does not open or its header read fails, the loader default is not written.
fn derive_from_disk(frame: u32, system: u32, partition: u32, filename: u32, loader: u32) {
    let disk = find_component_by_type(GetChild(0), TYPE_RDISK);
    if disk == 0 {
        return;
    }
    let (path, header) = (frame + FRAME_PATH, frame + FRAME_HEADER);
    let (value, fd) = (frame + FRAME_VALUE, frame + FRAME_DESCRIPTOR);
    strcpy(path, hinv_path(disk));
    if open(path, 0, fd) != 0 {
        return;
    }
    let descriptor = r32(fd);
    if ioctl(descriptor, IOCTL_GET_VOLUME_HEADER, header) == u32::MAX {
        close(descriptor);
        return;
    }
    if r32(header) != VOLUME_HEADER_MAGIC {
        printf0(BAD_HEADER);
    } else {
        if system == 0 {
            if let Some(index) = first_partition(header) {
                sprintf3(value, PARTITION_NAME, path, index, 0);
                set_env(SYSTEM_PARTITION, value);
            }
        }
        if partition == 0 {
            // Stock passes the header's root partition here: a signed halfword, loaded in the call's delay slot.
            let root = r16(header + ROOT_PARTITION) as i16 as i32 as u32;
            sprintf3(value, PARTITION_NAME, path, root, 0);
            set_env(OSLOAD_PARTITION, value);
        }
        if filename == 0 {
            set_env(OSLOAD_FILENAME, header + BOOT_FILE);
        }
    }
    close(r32(fd));
    default_loader(loader);
}

/// The first partition entry with blocks and type 0, by index; none when no entry qualifies.
fn first_partition(header: u32) -> Option<u32> {
    (0..PARTITION_COUNT).find(|&i| {
        let entry = header + PARTITIONS + PARTITION_BYTES * i;
        r32(entry + PARTITION_BLOCKS) != 0 && r32(entry + PARTITION_TYPE) == 0
    })
}

fn default_loader(loader: u32) {
    if loader == 0 {
        set_env(OSLOADER, static_addr(DEFAULT_LOADER));
    }
}
