//! The NT ARC stage: what NT 4.0 MIPS's `osloader`, `setupldr` and `arcinst` need from firmware,
//! as host-testable logic. A machine front-end supplies the disks, console and memory behind the
//! [`Platform`] trait and builds the configuration tree; this crate holds the rest.
#![cfg_attr(not(test), no_std)]
#![cfg_attr(all(target_arch = "mips", feature = "fw"), feature(asm_experimental_arch))]

pub mod crimeram;
pub mod devsvc;
pub mod ds1685;
pub mod disk;
pub mod fat;
pub mod iso;
pub mod status;
pub mod coff;
pub mod env;
pub mod env_ip30;
pub mod flashlog;
pub mod memdesc;
pub mod o2cpu;
pub mod o2scsi;
pub mod ostype;
pub mod promsvc;
pub mod ramdisk;
pub mod restart;
pub mod stage;
pub mod tree;
pub mod vectors;

#[cfg(all(target_arch = "mips", feature = "fw"))]
pub mod fw;

#[cfg(test)]
mod testutil;
#[cfg(test)]
mod tests;
