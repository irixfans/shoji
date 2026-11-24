//! Register access and device logic for the Indy (IP24) and Indigo2 (IP22). Everything the HAL
//! does to hardware goes through [`hw::Hw`] (CPU, caches, device registers by physical address)
//! or, for the SCSI, Ethernet and display paths, [`backend::Backend`], a window onto the HPC3 block
//! or Newport. The same code runs on the host under a recording backend and in a driver over real
//! MMIO.
#![no_std]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

#[cfg(any(test, feature = "rec"))]
extern crate std;

pub mod backend;
pub mod cmap;
pub mod cpu;
pub mod dma;
pub mod eeprom;
pub mod enet;
pub mod enet_cfg;
pub mod enet_info;
pub mod hpc3;
pub mod hpc3_enet;
pub mod hw;
pub mod map;
pub mod newport;
pub mod newport_cfg;
pub mod rex3;
pub mod scsi;
pub mod seeq;
pub mod timer;
pub mod vc2;
pub mod wd33c93;
pub mod xmap9;

#[cfg(target_arch = "mips")]
mod asm;
#[cfg(target_arch = "mips")]
pub mod mmio;
#[cfg(any(test, feature = "rec"))]
pub mod rec;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_ds1386;
#[cfg(test)]
mod tests_ioc2;
#[cfg(test)]
mod tests_mc;
#[cfg(test)]
mod tests_enet;
#[cfg(test)]
mod tests_enet_info;
#[cfg(test)]
mod tests_newport;
