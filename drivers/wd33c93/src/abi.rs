//! Physical address plumbing: `SCSI_PHYSICAL_ADDRESS` is a 64-bit
//! LARGE_INTEGER; the HPC3 takes 32-bit addresses.

use nt_bindings::scsiport as sp;

pub fn phys(lo: u32) -> sp::SCSI_PHYSICAL_ADDRESS {
    let mut p: sp::SCSI_PHYSICAL_ADDRESS = unsafe { core::mem::zeroed() };
    p.QuadPart = lo as i64;
    p
}

pub fn low(p: sp::SCSI_PHYSICAL_ADDRESS) -> u32 {
    unsafe { p.QuadPart as u32 }
}

pub fn high(p: sp::SCSI_PHYSICAL_ADDRESS) -> u32 {
    unsafe { (p.QuadPart >> 32) as u32 }
}
