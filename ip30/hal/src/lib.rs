//! OrigiNT: the NT 4.0 HAL for the SGI Octane and Octane2 (IP30, R10000 and R12000), emulator only. Logic modules are
//! generic over [`mmio::Backend`] and run on the host against a recording backend; `exports`
//! (target only) wraps them in the 69 names the kernel imports.
#![no_std]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

#[cfg(test)]
extern crate std;

pub mod cache;
pub mod platform;
pub mod buses;
pub mod bigbar;
pub mod irq;
pub mod clock;
pub mod dma;
pub mod rtc;
pub mod bootvars;
pub mod nic;
pub mod pds;
pub mod fault;
pub mod console;
pub mod serial;
pub mod reset;
pub mod banner;
pub mod init;

#[cfg(target_os = "none")]
mod entry;
#[cfg(target_os = "none")]
mod exports;
#[cfg(target_os = "none")]
mod nt;

pub use hal_common::EXPORT_NAMES;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_export_has_a_definition() {
        let src = include_str!("exports.rs");
        for n in EXPORT_NAMES {
            let defined = src.contains(&std::format!("fn {n}(")) || src.contains(&std::format!("static mut {n}:")) || src.contains(&std::format!("    {n} = "));
            assert!(defined, "{n} is not defined in exports.rs");
        }
    }
}
