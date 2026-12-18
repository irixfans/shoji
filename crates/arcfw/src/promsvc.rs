//! What the O2 PROM image gives the ARC layer behind its build option: the PROM's own console, disks, environment and
//! cache routines, as a table of C functions the PROM passes in. Both sides include this file, so they agree on the layout.

/// `"NTAS"`, checked by the layer before it uses the table.
pub const MAGIC: u32 = 0x4e54_4153;
pub const VERSION: u32 = 2;
/// Where the PROM copies the layer's code and read-only data to run it (uncached RAM above the PROM's heap);
/// its data follows in the pages below, from 0x01400000.
pub const LOAD_ADDRESS: u32 = 0xa148_0000;
/// The layer's entry answers this when it has nothing to start, and the PROM goes on with its own boot.
pub const DECLINED: u32 = 0xffff_ffff;

use crate::memdesc::Desc;

/// A SCSI disk or CD-ROM the PROM's own scan found. `unit` names it to `Services::disk_read`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DiskInfo {
    pub controller: u32,
    pub target: u32,
    /// The SCSI device type: 0 for a disk, 5 for a CD-ROM.
    pub kind: u32,
    pub unit: u32,
    pub block_size: u32,
    pub blocks: u32,
    /// The INQUIRY vendor and product, as the PROM's configuration tree names the device, NUL-ended.
    pub id: [u8; 40],
}

/// The display as the PROM left it, in the units the NT display node carries.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DisplayInfo {
    pub width: u32,
    pub height: u32,
    /// Physical address of the tile list the GBE scans.
    pub list_phys: u32,
}

#[repr(C)]
pub struct Services {
    pub magic: u32,
    pub version: u32,
    /// The PROM's exception vectors as its parameter block names them (kept for NT's).
    pub general_vector: u32,
    pub utlb_vector: u32,
    /// The PROM's memory descriptor list, one node at a time in the PROM's own type numbers (`memdesc::PROM_FIRMWARE_*`); nonzero
    /// past the last.
    pub memory_region: extern "C" fn(index: u32, out: *mut Desc) -> u32,
    /// The ARC console the PROM opened: bytes to ConsoleOut, one byte from ConsoleIn (-1 for none).
    pub console_write: extern "C" fn(buf: *const u8, n: u32),
    pub console_read: extern "C" fn() -> i32,
    pub console_is_display: extern "C" fn() -> u32,
    /// The value of an environment variable of the PROM's store, or null.
    pub getenv: extern "C" fn(name: *const u8) -> *const u8,
    /// The PROM's variables as `NAME=value` strings.
    pub env_count: extern "C" fn() -> u32,
    pub env_entry: extern "C" fn(i: u32) -> *const u8,
    /// Set a variable and keep it in the flash `env` segment; 0 on success.
    pub setenv: extern "C" fn(name: *const u8, value: *const u8) -> u32,
    /// The disks the PROM found, by number; 0 on success.
    pub disk_count: extern "C" fn() -> u32,
    pub disk_info: extern "C" fn(i: u32, out: *mut DiskInfo) -> u32,
    /// `blocks` blocks from `lba` into `buf` (at least 8-byte aligned), through the PROM's SCSI layer; 0 on success.
    pub disk_read: extern "C" fn(unit: u32, lba: u32, buf: *mut u8, blocks: u32) -> u32,
    /// The display, brought up first when the console is not on it; 0 on success.
    pub display: extern "C" fn(out: *mut DisplayInfo) -> u32,
    /// Put each SCSI controller back in the reset state it comes up in at power on, which NT's driver waits for.
    pub quiesce_scsi: extern "C" fn(),
    pub flush_caches: extern "C" fn(),
    /// Leave through the PROM: 0 halt, 1 power down, 2 restart, 3 reboot, 4 interactive mode.
    pub exit: extern "C" fn(why: u32) -> !,
}
