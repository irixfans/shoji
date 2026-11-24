//! The ARC memory descriptor list, with ARC 1.2 type numbers.
use crate::board::{PERMANENT_PAGES, RAMDISK_PHYS, RAM_BYTES, SHADOW_RESERVE};
use crate::cpu::Global;
use crate::disk;

pub const EXCEPTION_BLOCK: u32 = 0;
pub const SYSTEM_PARAMETER_BLOCK: u32 = 1;
pub const FREE_MEMORY: u32 = 2;
pub const LOADED_PROGRAM: u32 = 4;
pub const FIRMWARE_TEMPORARY: u32 = 5;
pub const FIRMWARE_PERMANENT: u32 = 6;

/// NT uses only the first 256 MiB (the KSEG0 view) of RAM.
const RAM_CAP: u32 = 256 << 20;
/// Firmware code, data and stack live below the first free page.
pub const FIRMWARE_END_PAGE: u32 = 0x60;

/// MEMORY_DESCRIPTOR: type, base page, page count, then this loader's padding
/// (the 4 KiB pages are the ARC unit).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Desc {
    pub typ: u32,
    pub base: u32,
    pub pages: u32,
    pad: [u32; 2],
}

const EMPTY: Desc = Desc { typ: 0, base: 0, pages: 0, pad: [0; 2] };
const MAX: usize = 13;
static LIST: Global<[Desc; MAX]> = Global::new([EMPTY; MAX]);
static COUNT: Global<usize> = Global::new(0);

fn list() -> &'static mut [Desc] {
    &mut LIST.m()[..*COUNT.m()]
}

fn push(typ: u32, base: u32, end: u32) {
    if end > base {
        let n = COUNT.m();
        LIST.m()[*n] = Desc { typ, base, pages: end - base, pad: [0; 2] };
        *n += 1;
    }
}

/// Rebuild the list; `loaded` is the page range of a program Load put in RAM.
pub fn rebuild(loaded: Option<(u32, u32)>) {
    *COUNT.m() = 0;
    let ram_end = RAM_BYTES.min(RAM_CAP) >> 12;
    let (disk_lo, disk_hi) = if disk::size() != 0 {
        // the MBR's partitions can run past the RAM the image was loaded into
        (RAMDISK_PHYS >> 12, (RAMDISK_PHYS + disk::size()).div_ceil(4096).min(ram_end))
    } else {
        (ram_end, ram_end)
    };
    push(EXCEPTION_BLOCK, 0, 1);
    push(SYSTEM_PARAMETER_BLOCK, 1, 2);
    let (perm_lo, perm_hi) = PERMANENT_PAGES;
    let mut at = FIRMWARE_END_PAGE;
    if perm_hi > perm_lo {
        // Restart code and the pages the HAL reads stay out of NT's free memory.
        push(FIRMWARE_TEMPORARY, 2, perm_lo);
        push(FIRMWARE_PERMANENT, perm_lo, perm_hi);
        // the loader puts the kernel at the first free page, which the HAL's patch sites assume is 0x60
        at = FIRMWARE_END_PAGE.max(perm_hi);
        push(FIRMWARE_TEMPORARY, perm_hi, at);
    } else {
        push(FIRMWARE_TEMPORARY, 2, FIRMWARE_END_PAGE);
    }
    if let Some((lo, hi)) = loaded {
        push(FREE_MEMORY, at, lo);
        push(LOADED_PROGRAM, lo, hi);
        at = hi;
    }
    push(FREE_MEMORY, at, disk_lo);
    push(FIRMWARE_PERMANENT, disk_lo, disk_hi);
    let shadow_lo = ram_end - (SHADOW_RESERVE >> 12);
    push(FREE_MEMORY, disk_hi, shadow_lo);
    push(FIRMWARE_PERMANENT, shadow_lo, ram_end);
}

pub fn next(cur: u32) -> u32 {
    let l = list();
    let base = l.as_ptr() as u32;
    let size = core::mem::size_of::<Desc>() as u32;
    let i = if cur == 0 {
        0
    } else if cur >= base && (cur - base) % size == 0 {
        (cur - base) / size + 1
    } else {
        return 0;
    };
    if (i as usize) < l.len() { base + i * size } else { 0 }
}

pub fn dump() {
    let names = ["ExceptionBlock", "SystemParameterBlock", "FreeMemory", "BadMemory",
        "LoadedProgram", "FirmwareTemporary", "FirmwarePermanent", "FreeContiguous"];
    for d in list().iter() {
        crate::p!("  type {} {:<20} base {:#010x} size {:#x} ({} KiB)\n",
            d.typ, names[d.typ as usize], d.base << 12, d.pages << 12, d.pages * 4);
    }
}
