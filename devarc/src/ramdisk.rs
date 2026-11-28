//! The RAM-disk mode's one disk, for the boards built with `ramdisk`: an MBR image the emulator put in RAM,
//! read instead of probing a controller, for a machine whose disk the stage has no driver for yet.
use arcfw::fw::Global;
use arcfw::memdesc::FIRMWARE_PERMANENT;
use arcfw::ramdisk::RamDisk;
use arcfw::stage::Layout;

/// What the disk answers to INQUIRY, as a probed controller's would.
pub const ID: [u8; 28] = *b"DEVARC  RAM DISK        0001";

static DISK: Global<Option<RamDisk>> = Global::new(None);

/// The image at physical `phys`, in a machine with `ram_bytes` of RAM; `None` without an MBR signature there.
pub fn init(phys: u32, ram_bytes: u32) -> Option<&'static mut RamDisk> {
    let mem = unsafe { core::slice::from_raw_parts_mut((0xa000_0000 | phys) as *mut u8, (ram_bytes - phys) as usize) };
    *DISK.m() = RamDisk::probe(mem);
    DISK.m().as_mut()
}

/// The disk `init` found; the platform's only disk.
pub fn disk() -> &'static mut RamDisk {
    DISK.m().as_mut().expect("a RAM disk")
}

/// Keeps the image out of NT's free memory: a firmware-permanent region in the layout's sorted list.
pub fn reserve(l: &mut Layout, phys: u32) {
    let (lo, hi) = (phys >> 12, (phys + disk().len() as u32).div_ceil(4096).min(l.ram_pages));
    let mut at = l.nfixed;
    while at > 0 && l.fixed[at - 1].0 > lo {
        l.fixed[at] = l.fixed[at - 1];
        at -= 1;
    }
    l.fixed[at] = (lo, hi, FIRMWARE_PERMANENT);
    l.nfixed += 1;
}
